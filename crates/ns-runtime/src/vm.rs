//! The register VM's run loop -- and nothing else. `run` executes one
//! activation and everything it activates, on the `Heap`'s activation stack,
//! without recursing on the Rust stack: a send asks `interpreter/` what it
//! means (`inline_cache::send_public`, `send_lexical` and `send_super`, which
//! answer from the call site's cache or fall back on `Mutator::decide_send`,
//! `sends::decide_lexical_send` and `sends::decide_super_send`, and
//! `decide_send` itself for the reference lowering's `SendInlinable`) and,
//! when the answer is an activation, pushes
//! it and runs it here; a return pops it and resumes the caller. No dispatch
//! logic, no `doesNotUnderstand:`, no native dispatch and no error text of its
//! own live here -- dispatch lives in one place, which the reference lowering
//! and a JIT share. See `docs/design/execution.md`, "The VM".

use crate::interpreter::Arguments;
use std::rc::Rc;

use crate::Symbol;
use crate::builtins::primitive::MirrorPrimitive;
use crate::bytecode::{
    CallSite, CompactInstruction, CompiledCode, Instruction, IntegerOperation, Literal,
};
use crate::heap::walk::StackPosition;
use crate::heap::{ActivationReference, ArgumentSlots, RegisterBase, register_number};
use crate::interpreter::breakpoint::{self, BreakpointDecision};
use crate::interpreter::checked;
use crate::interpreter::counting;
use crate::interpreter::future::{Resolution, not_a_closure, value_for_a_value_slot};
use crate::interpreter::inline_cache::{send_lexical, send_public, send_super};
use crate::interpreter::instantiate::{
    FeedbackSlot, initialize_checked_slot, non_value_slot_error,
};
use crate::interpreter::literals::{
    body_too_large_error, literal_object, made_once, make_literal, unbuilt_error,
    unresolved_identifier_error,
};
use crate::interpreter::locals::{
    check_own_slots, filled_own_slot, load_own_slot, load_vector, read_local, read_outer_local,
    receiver_keeps_entered_level, store_instance_field, store_vector, write_local,
    write_outer_local,
};
use crate::interpreter::safepoint::SafepointOutcome;
use crate::interpreter::unwind::{UnwindOutcome, non_boolean_condition};
use crate::interpreter::{
    EvaluationResult, FeedbackBase, HostResult, Interpreter, Mutator, Sent, Signal, Step,
};
use crate::jit::{ArrivedAbove, Resumption};
use crate::trace_events::SendOutcome;
use crate::types::*;

/// The running frame's state, which the loop holds in locals while it runs
/// and in this struct between two stretches: nothing here is branded, so it
/// survives the safepoint between them (`docs/design/execution.md`, "The
/// loop over locals").
struct FrameRegisters {
    activation: ActivationReference,
    code: Rc<CompiledCode>,
    program_counter: usize,
    feedback_base: FeedbackBase,
    register_base: RegisterBase,
}

impl FrameRegisters {
    /// The state of `activation`, to run from `program_counter`.
    #[inline]
    fn of_activation(
        mutator: &Mutator<'_>,
        activation: ActivationReference,
        program_counter: usize,
    ) -> FrameRegisters {
        FrameRegisters {
            activation,
            code: mutator.heap.activation_code(activation),
            program_counter,
            feedback_base: mutator.heap.activation_feedback_base(activation),
            register_base: mutator.heap.activation_register_base(activation),
        }
    }

    /// The state of `activation` while the frames of a stretch entered at it
    /// stand, which goes on in none of its words before that code does.
    fn of_standing(
        mutator: &Mutator<'_>,
        activation: ActivationReference,
        program_counter: usize,
    ) -> FrameRegisters {
        let code = mutator.heap.code(mutator.heap.walked_code_id(activation));
        FrameRegisters {
            activation,
            code: code.expect("internal: a running activation's code row is never freed"),
            program_counter,
            feedback_base: mutator.heap.walked_feedback_base(activation),
            register_base: mutator.heap.walked_register_base(activation),
        }
    }
}

/// Why a stretch ended.
enum Leave {
    /// A safepoint is requested; the frame is written back.
    Safepoint,
    /// `Safepoint`, at a backward jump -- an interpreted one, or a
    /// machine-code poll's exit, every poll being a backward jump's -- so
    /// that the frame stands at its loop's head, where it may go back into
    /// machine code once the safepoint is served (`run`).
    SafepointAtLoopHead,
    /// A backward jump whose frame switches into machine code at its
    /// target (`jit::back_edge_ready`); the frame is written back there,
    /// where the next stretch comes into machine code as it does at the
    /// run's base activation (`jit::at_back_edge`).
    BackEdge,
    /// The run's base activation is done.
    Exit(HostResult),
}

/// How the loop comes into machine code at a frame
/// (`machine_code_switch`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Arrival {
    /// A push: the JIT counts the body's entry and runs its machine code,
    /// if any (`jit::entered`).
    Pushed,
    /// A frame returned to that stopped in machine code (`jit::resumed`).
    ReturnedTo,
    /// An interpreted backward jump to the frame's program counter, the
    /// loop's head: on-stack replacement (`jit::at_back_edge`).
    BackEdge,
    /// The frames above this one stood in machine code through a safepoint,
    /// or this one and they, and go on there (`jit::standing::resumed`).
    Standing,
}

/// Where control goes after a send, a return, an unwind or a forcing: one
/// byte, answered in a register. The frame a `Switched` names and the
/// result an `Exited` carries are in the `Handoff`.
#[derive(Clone, Copy)]
enum Transfer {
    /// Resume after the instruction: its value, if any, is written.
    Next,
    /// Run the frame the handoff names, from its program counter.
    Switched,
    /// The run is over; the handoff holds its result.
    Exited,
    /// Run the frame the handoff names, from its program counter, in the
    /// interpreter: the innermost frame an exit of machine code an
    /// interpreter's send called materialized, which goes on at the
    /// instruction the exit handed it rather than enter machine code
    /// again there (`stopped`).
    Stopped,
    /// `Stopped`, at the first instruction of a callee the machine code pushed
    /// whose entry is not counted: a push takes a safepoint requested.
    StoppedAtPush,
    /// `Stopped`, at a poll that found a safepoint requested: the loop
    /// takes it before the frame's instruction runs.
    StoppedAtSafepoint,
}

/// What a `Transfer::Switched` or `Transfer::Exited` carries. Its
/// `activation` is the running one from the stretch's start and every
/// switch on, and its `program_counter` carries a raising instruction's
/// index to `raise_from_handoff` too.
struct Handoff {
    activation: ActivationReference,
    code: Option<Rc<CompiledCode>>,
    program_counter: usize,
    feedback_base: FeedbackBase,
    exit: Option<HostResult>,
    /// Whether the frame switched to stopped in machine code, which an
    /// exit above it materialized, so that the loop resumes its machine
    /// code (`resume_caller`).
    resume_in_machine_code: bool,
}

impl Handoff {
    /// The frame of `activation`, from `program_counter`.
    #[inline(always)]
    fn switch_to(
        &mut self,
        mutator: &Mutator<'_>,
        activation: ActivationReference,
        program_counter: usize,
    ) -> Transfer {
        let code = mutator.heap.activation_code(activation);
        self.switch_with_code(mutator, activation, code, program_counter)
    }

    /// `switch_to`, for a caller that already holds `activation`'s code.
    #[inline(always)]
    fn switch_with_code(
        &mut self,
        mutator: &Mutator<'_>,
        activation: ActivationReference,
        code: Rc<CompiledCode>,
        program_counter: usize,
    ) -> Transfer {
        self.activation = activation;
        self.code = Some(code);
        self.program_counter = program_counter;
        self.feedback_base = mutator.heap.activation_feedback_base(activation);
        Transfer::Switched
    }

    /// The frame `running` describes, by `transfer`.
    #[inline(always)]
    fn go_on(&mut self, running: FrameRegisters, transfer: Transfer) -> Transfer {
        self.activation = running.activation;
        self.code = Some(running.code);
        self.program_counter = running.program_counter;
        self.feedback_base = running.feedback_base;
        transfer
    }

    fn exit(&mut self, result: HostResult) -> Transfer {
        self.exit = Some(result);
        Transfer::Exited
    }
}

/// An instantiation of the run loop's stretch (`run_stretch`) and of the
/// send path it inlines: what it does beside running the program's
/// instructions, decided at compile time, so that an instantiation pays
/// nothing for another's work. A mode is a type rather than a constant
/// of an enum, which a const generic parameter cannot be in stable Rust.
pub(crate) trait RunMode {
    /// Whether the stretch runs a checked evaluation (`run_checked`):
    /// interpreted, never coming into machine code, every effect it may
    /// not have refused (`interpreter/checked.rs`).
    const CHECKED: bool;
    /// Whether the stretch counts the interpreter's sends and pushes in
    /// the trace's profile (`run_counting`).
    const COUNTING: bool;
}

/// The program's run loop, which only runs it (`run`).
pub(crate) struct Plain;

impl RunMode for Plain {
    const CHECKED: bool = false;
    const COUNTING: bool = false;
}

/// A checked evaluation's run loop (`run_checked`), which counts nothing
/// even inside a run the profile counts: an evaluation the editor's hover
/// makes is no part of the program's run.
pub(crate) struct Checked;

impl RunMode for Checked {
    const CHECKED: bool = true;
    const COUNTING: bool = false;
}

/// The program's run loop while the trace's `profile` category is on
/// (`run_counting`), which counts each send the interpreter makes and
/// each body it pushes.
pub(crate) struct Counting;

impl RunMode for Counting {
    const CHECKED: bool = false;
    const COUNTING: bool = true;
}

/// Runs `base` -- the top of the activation stack, pushed by the caller --
/// and every activation it pushes, until `base` is done, and pops them all,
/// `base` included, on every path out: a return, an error, or a non-local
/// return aimed below `base`. The stack is exactly as deep afterwards as it
/// was before `base` was pushed.
///
/// Its safepoints are every switch to another activation -- a push, or a
/// caller resumed -- and every backward jump. Each stretch between two
/// safepoints the loop takes, or a safepoint and a backward jump that comes
/// into machine code (`Leave::BackEdge`), is one entry
/// (`Interpreter::enter`), and the safepoint is outside every one: what the
/// loop carries from one stretch to the next is `FrameRegisters` -- the
/// running `ActivationReference`, its code, its `program_counter`, its
/// `FeedbackBase` and its `RegisterBase`, none of which a move changes, and
/// only the `FeedbackBase` a full collection's slide of the inline caches'
/// ranges does, which the loop reads again from the frame after the
/// safepoint -- so a collection may run there and nowhere else
/// (`docs/design/memory.md`, "Where a collection can happen"), and a run
/// ends inside its last entry, its answer rooted (`docs/design/memory.md`,
/// "The brand"). Each safepoint is one compare of a flag the heap owns; what
/// happens when it is set is `interpreter/`'s (`Interpreter::safepoint`).
///
/// An activation's `program_counter` is stored only by the instructions that
/// can hand it to an observer: every send (a callee runs above it, and the loop
/// resumes it from that `program_counter`), `MakeClosure` (it reifies the
/// activation, so the frame starts from the `program_counter` stored just
/// before), `NonLocalReturn` (control leaves with a signal), and
/// `ResolveFuture` when it meets a future that is not resolved (it pushes
/// the future's `resolve` above it, whose value it takes as a send takes
/// its callee's), `InitializeSlot` when it meets one in a value's slot
/// (`force_and_reexecute` pushes the forcing above it, and the loop must
/// come back to this same instruction once the future resolves),
/// and every instruction that raises an error -- `SignalNonBoolean`,
/// `LoadLiteral`'s error path, a refused slot or vector access (`raise`).
/// Nothing resumes a raising activation, since an `Error` is not resumable
/// and a handler's `retry` or `return:` pops it, but it stays on the stack
/// below the error's `signal` while the handler runs, and a collection
/// meanwhile drops its registers as of the instruction its header stores
/// (`Heap::trace_stack`): as of an earlier send, the registers that send's
/// callee covered and the frame wrote before it would be kept as live,
/// and whatever the callee left in them with them. Nothing reads
/// `program_counter` while a straight-line instruction executes.
///
/// The loop has three instantiations of its stretch (`run_stretch`,
/// `RunMode`): the program's, here; the counting one, which runs the
/// program as this one does and counts each send it makes and each body
/// it pushes in the trace's profile (`run_counting`); and the checked
/// one, which runs a checked evaluation the debugger pushed --
/// interpreted, never entering machine code, its sends through their own
/// copies of the send path (`docs/design/debugger.md`, "Evaluation"). An
/// evaluation begins and ends at a safepoint, so the checked loop is
/// entered from the safepoint that pushed one and left at the one that
/// ends it (`take_safepoint`, `run_checked`); whether the run counts is
/// tested once, before the loop, and the whole run handed to the
/// counting loop: this loop pays nothing for either.
pub(crate) fn run(interpreter: &mut Interpreter, base: ActivationReference) -> HostResult {
    let (floor, frame, counting) = interpreter.enter_in_run(|mutator| {
        let frame = FrameRegisters::of_activation(mutator, base, 0);
        (
            mutator.heap.position_of(base),
            frame,
            mutator.jit.profile.is_some(),
        )
    });
    // The switch into optimized code after an exit looks no further down
    // than the run's base (`jit::switch_candidate`), as the switch itself
    // (`jit::at_back_edge`), which is handed it.
    #[cfg(ns_jit)]
    let outer_floor = interpreter.enter_in_run(|mutator| mutator.jit.replace_run_floor(floor));
    // The base is on the stack already.
    let outer_depth = interpreter.enter_in_run(|mutator| {
        let below = mutator.heap.counted_depth() - 1;
        mutator.breakpoints.replace_depth_below_run(below)
    });
    let result = if counting {
        run_counting(interpreter, frame, floor)
    } else {
        run_from::<Plain>(interpreter, frame, floor)
    };
    #[cfg(ns_jit)]
    interpreter.enter_in_run(|mutator| mutator.jit.replace_run_floor(outer_floor));
    interpreter.enter_in_run(|mutator| mutator.breakpoints.replace_depth_below_run(outer_depth));
    result
}

/// `run` while the trace's `profile` category is on: the same loop over
/// the counting instantiation of the stretch, its safepoints -- and the
/// checked evaluations they enter, which count nothing -- `run`'s. The
/// category is tested once a host run, when it begins, so that a host
/// that switches it on during a run -- between two of the debugger's
/// stops, say -- has the interpreter's sends counted from its next run
/// on, and one that switches it off has none counted past the run's end.
/// Out of line and cold: only a profiled run runs it.
#[cold]
#[inline(never)]
fn run_counting(
    interpreter: &mut Interpreter,
    frame: FrameRegisters,
    floor: StackPosition,
) -> HostResult {
    run_from::<Counting>(interpreter, frame, floor)
}

/// `run`'s loop over `Mode`'s instantiation of the stretch, from `frame`,
/// the run's base activation, to the run's end.
#[inline(always)]
fn run_from<Mode: RunMode>(
    interpreter: &mut Interpreter,
    mut frame: FrameRegisters,
    floor: StackPosition,
) -> HostResult {
    // The base activation is a push too, the host's, so the JIT counts its
    // entry and runs its machine code as the stretch does for a push of
    // its own: a host's entry send would otherwise never run compiled. The
    // first stretch makes it, since the machine code may return the base
    // activation, which only a stretch can finish; and a stretch after a
    // backward jump that left for machine code comes in there the same way.
    let mut arrival = Some(Arrival::Pushed);
    loop {
        // The stretch is forced into the loop rather than left to the
        // inliner. It is large -- every cached send inlines its hit path --
        // and past LLVM's threshold the step it holds became a function of
        // its own when each instruction was one entry, so that every
        // instruction, not only every send, paid a call and an answer
        // returned through memory: 6.6-13.6% on every benchmark when
        // splitting resolve from act first did that. Forcing it buys no speed
        // of its own: on the code before the caches, where the inliner took
        // the step anyway, it moved no benchmark beyond noise (at most 2.1%).
        // What it keeps is the caches' gain, 4.3-11.3% against that code,
        // from being paid back in a call per instruction
        // (`docs/design/execution.md`, "What the inline caches moved"). The
        // step sits near the threshold: anything added to a send's hit path
        // lands here.
        let leave = interpreter.enter_in_run(
            #[inline(always)]
            |mutator| run_stretch::<Mode>(mutator, &mut frame, floor, &mut arrival),
        );
        match leave {
            leave @ (Leave::Safepoint | Leave::SafepointAtLoopHead) => {
                let at_loop_head = matches!(leave, Leave::SafepointAtLoopHead);
                match take_safepoint(interpreter, &mut frame, floor, at_loop_head) {
                    AfterSafepoint::Run(next) => arrival = next,
                    AfterSafepoint::Exit(result) => return result,
                }
            }
            Leave::BackEdge => arrival = Some(Arrival::BackEdge),
            Leave::Exit(result) => return result,
        }
    }
}

/// The run loop of a checked evaluation, from the safepoint that pushed it
/// (`take_safepoint`) to the one that ends it -- its return, the error
/// that ends it, its abort -- or the run's end: `run`'s loop over the
/// checked instantiation of the stretch, whose backward jumps and pushes
/// never come into machine code, nor its safepoints back into it
/// (`after_safepoint`). Answers what `run` goes on with once the
/// evaluation ended, as `take_safepoint` does. Out of line and cold:
/// only a checked evaluation runs it.
#[cold]
#[inline(never)]
fn run_checked(
    interpreter: &mut Interpreter,
    frame: &mut FrameRegisters,
    floor: StackPosition,
) -> AfterSafepoint {
    let mut arrival = None;
    loop {
        let leave = interpreter.enter_in_run(
            #[inline(always)]
            |mutator| run_stretch::<Checked>(mutator, frame, floor, &mut arrival),
        );
        match leave {
            leave @ (Leave::Safepoint | Leave::SafepointAtLoopHead) => {
                let at_loop_head = matches!(leave, Leave::SafepointAtLoopHead);
                match served_safepoint(interpreter, frame, floor, at_loop_head) {
                    (AfterSafepoint::Run(next), true) => arrival = next,
                    (after, _) => return after,
                }
            }
            Leave::BackEdge => {
                unreachable!("internal: a checked evaluation's backward jump stays interpreted")
            }
            Leave::Exit(result) => return AfterSafepoint::Exit(result),
        }
    }
}

/// What `run` goes on with after `take_safepoint`.
enum AfterSafepoint {
    /// The frame `take_safepoint` left in `frame`, come into as `Run`
    /// says (`after_safepoint`).
    Run(Option<Arrival>),
    /// The debugger's termination popped the run's floor: its result.
    Exit(HostResult),
}

/// The run loop's safepoint (`Interpreter::safepoint`) and what the loop
/// goes on with after it, out of line: only a safepoint pays for it, and
/// the run loop, whose size is held to a budget (`cargo xtask gates
/// codegen`), keeps one call.
///
/// A debugger's abort of an evaluation unwinds to the evaluation's base,
/// whose end leaves the frame below stopped at the slot it stood at and
/// asks for the safepoint that serves the stop kept for it: that
/// safepoint is taken here at once, before the frame runs another
/// instruction -- as `evaluated` and an error's unwind switch to it with
/// the request armed -- or the frame would fetch its patched slot again
/// while no token lets it past, and request a stop that the kept stop's
/// serving leaves pending for a later safepoint, in another frame.
///
/// Where compiled frames stand through it, all the safepoint does is
/// collect or move objects, move code or give copies up, and the frames go
/// on in their code or leave it (`jit::standing`).
///
/// A safepoint that leaves a checked evaluation running -- one it pushed --
/// runs it here, in its own loop (`run_checked`), until it ended.
#[cold]
#[inline(never)]
fn take_safepoint(
    interpreter: &mut Interpreter,
    frame: &mut FrameRegisters,
    floor: StackPosition,
    at_loop_head: bool,
) -> AfterSafepoint {
    match served_safepoint(interpreter, frame, floor, at_loop_head) {
        (AfterSafepoint::Run(_), true) => run_checked(interpreter, frame, floor),
        (after, _) => after,
    }
}

/// `take_safepoint`'s safepoint, and each that serving the last one left owed
/// (`ServedOnce::Owes`), and whether a checked evaluation runs once they were
/// served, which the checked loop runs.
fn served_safepoint(
    interpreter: &mut Interpreter,
    frame: &mut FrameRegisters,
    floor: StackPosition,
    mut at_loop_head: bool,
) -> (AfterSafepoint, bool) {
    loop {
        if interpreter.serve_under_standing_frames() {
            return (AfterSafepoint::Run(Some(Arrival::Standing)), false);
        }
        match safepoint_once(interpreter, frame, floor, at_loop_head) {
            ServedOnce::GoesOn(after) => return (after, checked_evaluation_runs(interpreter)),
            ServedOnce::Owes { at_loop_head: next } => at_loop_head = next,
        }
    }
}

/// What one safepoint comes to.
enum ServedOnce {
    /// The loop goes on.
    GoesOn(AfterSafepoint),
    /// The unwind the safepoint started came to a frame, now the loop's, before
    /// whose next instruction another is taken: the frame an evaluation left
    /// stopped, whose stop is served again, or one that machine code stopped at.
    /// `at_loop_head` says whether that code's poll stopped it at a loop's
    /// head, whose frames may stand there still. Of a stopped frame it is never
    /// true: the backward jump that made the first safepoint was the
    /// evaluation's, and counting it against the stopped body could switch the
    /// frame into machine code mid-body.
    Owes { at_loop_head: bool },
}

/// One safepoint of `take_safepoint`.
fn safepoint_once(
    interpreter: &mut Interpreter,
    frame: &mut FrameRegisters,
    floor: StackPosition,
    at_loop_head: bool,
) -> ServedOnce {
    let after = match interpreter.safepoint(floor) {
        // A different frame is on top -- the running activation,
        // suspended and resumed by the stress mode `SUSPEND_FRAMES`, the
        // factory below it, whose initializer's push the debugger undid, or an
        // expression the debugger pushed to evaluate above it -- whose
        // state the stretch wrote back before it left; it goes on
        // interpreted, as a frame resumed does.
        SafepointOutcome::Rebuilt => {
            read_top_frame(interpreter, frame);
            AfterSafepoint::Run(None)
        }
        SafepointOutcome::Unchanged => {
            let checked = checked_evaluation_runs(interpreter);
            AfterSafepoint::Run(
                interpreter
                    .enter_in_run(|mutator| after_safepoint(mutator, frame, at_loop_head, checked)),
            )
        }
        // The debugger's termination or abort, or a checked evaluation
        // the safepoint would have collected under, which ends as a
        // refused write ends it: unwound from the top frame, and the
        // stop of an evaluation that ended taken next.
        outcome @ (SafepointOutcome::Terminate | SafepointOutcome::Refused { .. }) => {
            let refused = matches!(outcome, SafepointOutcome::Refused { .. });
            if outcome == (SafepointOutcome::Refused { rebuilt: true }) {
                read_top_frame(interpreter, frame);
            }
            return interpreter.enter_in_run(|mutator| {
                let signal = if refused {
                    crate::interpreter::checked::refused_to_collect(mutator)
                } else {
                    crate::debugger::termination(mutator)
                };
                unwind_at_safepoint(mutator, frame, floor, signal)
            });
        }
        SafepointOutcome::Unwind => {
            let started = interpreter.take_started_unwind();
            return interpreter.enter_in_run(|mutator| {
                let signal = started.signal(mutator);
                unwind_at_safepoint(mutator, frame, floor, signal)
            });
        }
    };
    ServedOnce::GoesOn(after)
}

/// Reads the top activation into `frame`, the safepoint having rebuilt
/// the stack: the stretch wrote its frame's state back before it left.
fn read_top_frame(interpreter: &mut Interpreter, frame: &mut FrameRegisters) {
    *frame = interpreter.enter_in_run(|mutator| {
        let top = mutator
            .heap
            .top_activation()
            .expect("internal: the safepoint resumed the running activation");
        FrameRegisters::of_activation(mutator, top, mutator.heap.activation_program_counter(top))
    });
}

/// Whether a checked evaluation runs, which `run_checked` runs.
fn checked_evaluation_runs(interpreter: &mut Interpreter) -> bool {
    interpreter.enter_in_run(|mutator| mutator.breakpoints.checked_marks().is_some())
}

/// The frame `run` goes on with once the safepoint is served, `frame` still
/// the one the stretch left: its feedback base read again -- a full
/// collection may have slid the inline caches' ranges, rewriting it in the
/// frame's header (`InlineCaches::plan_slide`), while every other word the
/// loop carries stays as it was -- and, for a frame a backward jump stopped
/// at its loop's head, the way back into machine code there when the jump
/// would have taken it had no safepoint been requested
/// (`jit::back_edge_ready`, which counts the jump the safepoint skipped).
/// Without it a loop that allocates would leave its machine code at the
/// poll of its first scavenge and run interpreted until a later backward
/// jump switched it back. A frame whose copy stands for it at that head, its
/// callers among those the copy inlined, goes on in the copy
/// (`jit::at_back_edge`). Out of line, so that the run loop pays for it only
/// at a safepoint. A frame the `checked` instantiation goes on with never goes
/// into machine code, and none does while the debugger waits for the next push
/// (`debugger::needs_the_interpreters_frames`): what a copy inlined is pushed by
/// nothing, and baseline code would leave for the safepoint at every turn.
#[cold]
#[inline(never)]
fn after_safepoint(
    mutator: &mut Mutator<'_>,
    frame: &mut FrameRegisters,
    at_loop_head: bool,
    checked: bool,
) -> Option<Arrival> {
    #[cfg(all(test, ns_jit))]
    crate::jit::inlining_tests::look_at_the_poll_s_frame(mutator);
    frame.feedback_base = mutator.heap.activation_feedback_base(frame.activation);
    let switches = !checked
        && at_loop_head
        && !crate::debugger::needs_the_interpreters_frames(mutator)
        && frame.code.jit.back_edge_is_armed()
        && crate::jit::back_edge_ready(
            mutator,
            frame.activation,
            &frame.code,
            frame.program_counter,
        );
    switches.then(|| {
        mutator.jit.note_safepoint_resumption();
        Arrival::BackEdge
    })
}

/// The debugger started an unwind at the safepoint the stretch left
/// `frame` for, `signal` raised in the top activation and handed to the
/// one unwinder, as a leaf's is, so that every pending `ensure:` block
/// runs on its way: it terminated the run, which ends at the floor; it
/// aborted an evaluation, whose base ends the unwind and leaves the frame
/// it stood above stopped where it was; or it restarts a frame or forces
/// it to return (`debugger::Served::Unwind`), which ends at that frame.
/// Answers the run's result once the unwind popped the floor, or else leaves in
/// `frame` the one the loop goes on with, interpreted: the block the unwind
/// runs next, the stopped frame, the restarted one, or the one a forced return
/// went on in. That return may go on in the machine code of the frames that
/// stand below, whose exit, or poll, is then where the loop goes on: as at a
/// send's (`run_stretch`), a safepoint requested meanwhile is owed.
#[cold]
#[inline(never)]
fn unwind_at_safepoint<'gc>(
    mutator: &mut Mutator<'gc>,
    frame: &mut FrameRegisters,
    floor: StackPosition,
    signal: Signal<'gc>,
) -> ServedOnce {
    let mut handoff = Handoff {
        activation: frame.activation,
        code: None,
        program_counter: frame.program_counter,
        feedback_base: frame.feedback_base,
        exit: None,
        resume_in_machine_code: false,
    };
    let owes = match unwind(mutator, signal, floor, &mut handoff) {
        Transfer::Exited => {
            let result = handoff.exit.take();
            return ServedOnce::GoesOn(AfterSafepoint::Exit(
                result.expect("internal: an exit carries its result"),
            ));
        }
        Transfer::Switched => {
            // A block the unwind pushed starts interpreted, and so do the
            // stopped and the restarted frame; a caller a forced return
            // resumed may have stopped in machine code, whose words are the
            // interpreter's at the call, and goes on interpreted too, as a
            // caller resumed for a safepoint does.
            if handoff.resume_in_machine_code {
                mutator.heap.clear_compiled(handoff.activation);
            }
            crate::debugger::evaluation::has_ended(mutator).then_some(false)
        }
        Transfer::Stopped | Transfer::StoppedAtPush => {
            mutator.heap.safepoint_requested().then_some(false)
        }
        Transfer::StoppedAtSafepoint => Some(true),
        Transfer::Next => unreachable!("internal: an unwind switches frames or exits"),
    };
    let (activation, program_counter) = (handoff.activation, handoff.program_counter);
    *frame = FrameRegisters::of_standing(mutator, activation, program_counter);
    match owes {
        Some(at_loop_head) => {
            // Where the safepoint finds it, as a stretch leaves it.
            mutator
                .heap
                .set_walked_program_counter(activation, program_counter);
            ServedOnce::Owes { at_loop_head }
        }
        None => ServedOnce::GoesOn(AfterSafepoint::Run(None)),
    }
}

/// Instructions of the running frame and every frame it switches to, inside
/// one entry, until a safepoint is requested at a switch or a backward jump,
/// or the run's base activation is done. The frame's state lives in locals
/// here -- Cog's `localIP`/`localFP` -- and is written back to `frame` only
/// when the stretch leaves for a safepoint. Each arm advances the program
/// counter itself; a send, a return, an unwind and a forcing answer a
/// `Transfer`, the frame they switch to written into `handoff`.
///
/// The loop matches the eight-byte slot (`bytecode::CompactInstruction`),
/// copied out, so the match runs on a value in registers. Each
/// instruction's effect is one function over `u16` operands, called by the
/// narrow arm and by `run_wide` alike. A send arm only gathers a
/// `PendingSend` and breaks out of its kind's labelled block; the one path
/// per kind follows that block, so each kind's cache hit path is inlined
/// here once, not once per form.
#[inline(always)]
fn run_stretch<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    frame: &mut FrameRegisters,
    floor: StackPosition,
    arrival: &mut Option<Arrival>,
) -> Leave {
    let mut activation = frame.activation;
    let mut code = Rc::clone(&frame.code);
    let mut program_counter = frame.program_counter;
    let mut feedback_base = frame.feedback_base;
    let mut register_base = frame.register_base;
    let mut handoff = Handoff {
        activation,
        code: None,
        program_counter: 0,
        feedback_base,
        exit: None,
        resume_in_machine_code: false,
    };
    // The run's base activation, entered as a push is, or the target of a
    // backward jump that left the last stretch for machine code (`run`),
    // whose test of the slot the jump made. The checked instantiation
    // never comes into machine code, and is never asked to.
    let switching = match arrival.take() {
        Some(Arrival::Pushed) => code.jit.push_is_armed().then_some(Arrival::Pushed),
        other => other,
    };
    debug_assert!(
        !Mode::CHECKED || switching.is_none(),
        "internal: a checked evaluation's run loop comes into no machine code"
    );
    if !Mode::CHECKED
        && let Some(way) = switching
    {
        let switched = machine_code_switch(
            mutator,
            &mut handoff,
            floor,
            activation,
            Rc::clone(&code),
            program_counter,
            way,
        );
        let running = match switched {
            Switched::Run(running) => running,
            // The machine code left at a poll that found a safepoint
            // requested, or returned to a frame while one is: it is taken
            // before the first instruction runs, as a stretch leaves for
            // one. An evaluation's return above all asks for the stop it was
            // made at, which the stopped frame would run away from.
            Switched::Safepoint {
                running,
                at_loop_head,
            } => {
                mutator
                    .heap
                    .set_walked_program_counter(running.activation, running.program_counter);
                *frame = running;
                return if at_loop_head {
                    Leave::SafepointAtLoopHead
                } else {
                    Leave::Safepoint
                };
            }
            Switched::Exited => {
                return Leave::Exit(
                    handoff
                        .exit
                        .take()
                        .expect("internal: an exit carries its result"),
                );
            }
        };
        activation = running.activation;
        code = running.code;
        program_counter = running.program_counter;
        feedback_base = running.feedback_base;
        register_base = running.register_base;
        handoff.activation = activation;
        handoff.feedback_base = feedback_base;
    }
    // A backward jump in a body the JIT counts or has compiled breaks out
    // of the instruction loop to the one call below, rather than calling
    // at each of the jumps' sites, and the loop goes on where it was unless
    // the frame switches into machine code there.
    let leave = 'stretch: loop {
        let leave = 'run: loop {
            // A jump to `target`, from every instruction that jumps -- written
            // once, so that the set of jumps that test the safepoint when they
            // go backward is exactly the set of jumps. A backward jump closes a
            // loop, so that a loop that makes no send still passes a safepoint;
            // and in a body the JIT counts or has compiled, the JIT counts the
            // jump out of line, and the stretch leaves only when the frame
            // switches into machine code at the loop's head, on-stack
            // replacement (`jit::back_edge_ready`), so that the interpreted
            // loop of a body that cannot switch pays the slot's load and
            // compare and the call, never a stretch's end, at every turn.
            // `Leave::BackEdge` here is that call's to decide.
            // Leaving breaks out of the loop to the one write-back below it,
            // which every safepoint shares. Defined inside the labelled loop so
            // that its label is in scope where the macro is written.
            macro_rules! jump_to {
                ($target:expr) => {{
                    let target = $target as usize;
                    let backward = target <= program_counter;
                    program_counter = target;
                    if backward {
                        if mutator.heap.safepoint_requested() {
                            break 'run Leave::SafepointAtLoopHead;
                        }
                        if !Mode::CHECKED && code.jit.back_edge_is_armed() {
                            break 'run Leave::BackEdge;
                        }
                    }
                    continue 'run;
                }};
            }
            macro_rules! next {
                () => {{
                    program_counter += 1;
                    continue 'run;
                }};
            }
            // One opcode per operation, so no arm dispatches on the operation
            // again: `integer_into` is inlined with it fixed.
            macro_rules! integer {
                ($operation:expr, $destination:expr, $left:expr, $right:expr, $target:expr) => {{
                    if integer_into(
                        mutator,
                        register_base,
                        $operation,
                        u16::from($destination),
                        u16::from($left),
                        u16::from($right),
                    ) {
                        next!()
                    }
                    jump_to!($target)
                }};
            }

            // The one send path per kind. Each kind joins its own path, so the
            // kind is never stored and dispatched on a second time, and no
            // aggregate shared by all four kinds is built.
            macro_rules! send_path {
                ($pending:ident, Public) => {{
                    let site = code.body().send_site($pending.site as usize);
                    let selector = site.selector();
                    let call_site = site.call_site();
                    let family_size = code.family_size;
                    let receiver = mutator.heap.register(register_base, $pending.receiver);
                    let window = ArgumentSlots::new(register_base, $pending.window, $pending.count);
                    send::<Mode>(
                        mutator,
                        Sender {
                            activation,
                            register_base,
                            destination: $pending.destination,
                            inlinable: false,
                        },
                        program_counter,
                        window,
                        Some($pending.slots),
                        floor,
                        &mut handoff,
                        |mutator, arguments| {
                            send_public::<Mode>(
                                mutator,
                                feedback_base,
                                family_size,
                                call_site,
                                receiver,
                                selector,
                                arguments,
                            )
                        },
                    )
                }};
                ($pending:ident, Inlinable) => {{
                    let site = code.body().send_site($pending.site as usize);
                    let selector = site.selector();
                    let receiver = mutator.heap.register(register_base, $pending.receiver);
                    let window = ArgumentSlots::new(register_base, $pending.window, $pending.count);
                    send::<Mode>(
                        mutator,
                        Sender {
                            activation,
                            register_base,
                            destination: $pending.destination,
                            inlinable: true,
                        },
                        program_counter,
                        window,
                        Some($pending.slots),
                        floor,
                        &mut handoff,
                        |mutator, arguments| {
                            mutator.decide_send_in::<Mode>(receiver, selector, arguments)
                        },
                    )
                }};
                ($pending:ident, Lexical) => {{
                    let site = code.body().send_site($pending.site as usize);
                    let selector = site.selector();
                    let call_site = site.call_site();
                    let depth = site.depth();
                    let declaration_code = code.is_declaration_code();
                    let family_size = code.family_size;
                    let window = ArgumentSlots::new(register_base, $pending.window, $pending.count);
                    send::<Mode>(
                        mutator,
                        Sender {
                            activation,
                            register_base,
                            destination: $pending.destination,
                            inlinable: false,
                        },
                        program_counter,
                        window,
                        Some($pending.slots),
                        floor,
                        &mut handoff,
                        |mutator, arguments| {
                            send_lexical::<Mode>(
                                mutator,
                                activation,
                                feedback_base,
                                family_size,
                                call_site,
                                depth,
                                declaration_code,
                                selector,
                                arguments,
                            )
                        },
                    )
                }};
                ($pending:ident, Super) => {{
                    let site = code.body().send_site($pending.site as usize);
                    let selector = site.selector();
                    let call_site = site.call_site();
                    let family_size = code.family_size;
                    let window = ArgumentSlots::new(register_base, $pending.window, $pending.count);
                    send::<Mode>(
                        mutator,
                        Sender {
                            activation,
                            register_base,
                            destination: $pending.destination,
                            inlinable: false,
                        },
                        program_counter,
                        window,
                        Some($pending.slots),
                        floor,
                        &mut handoff,
                        |mutator, arguments| {
                            send_super::<Mode>(
                                mutator,
                                activation,
                                feedback_base,
                                family_size,
                                call_site,
                                selector,
                                arguments,
                            )
                        },
                    )
                }};
            }
            debug_assert!(
                program_counter < code.instruction_count(),
                "internal: program counter ran past the end of a CompiledCode with no terminating return"
            );
            let transfer = 'decided: {
                let lexical = 'lexical: {
                    let public = 'public: {
                        let super_send = 'super_send: {
                            let inlinable = 'inlinable: {
                                // A slot a breakpoint patched hands its
                                // original back to this match, which runs it
                                // through its ordinary arm; every other arm
                                // leaves the loop, so it costs no other
                                // instruction a compare.
                                let mut slot = code.slot(program_counter);
                                // The match keeps the indentation it had
                                // outside this loop: rustfmt gives up on
                                // a block this deep and leaves it as it
                                // is, and re-indenting it by hand would
                                // make every later diff of an arm a diff
                                // of the whole match.
                                loop {
                                    match slot {
                                    CompactInstruction::LoadNil { destination } => {
                                        mutator.heap.set_register(
                                            register_base,
                                            u16::from(destination),
                                            Value::nil(),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadTrue { destination } => {
                                        mutator.heap.set_register(
                                            register_base,
                                            u16::from(destination),
                                            Value::boolean(true),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadFalse { destination } => {
                                        mutator.heap.set_register(
                                            register_base,
                                            u16::from(destination),
                                            Value::boolean(false),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadSmallInteger { destination, value } => {
                                        mutator.heap.set_register(
                                            register_base,
                                            u16::from(destination),
                                            Value::small_integer(i64::from(value)),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadConstant {
                                        destination,
                                        constant,
                                    } => {
                                        let value = Value::from_immediate(
                                            code.body().constant(usize::from(constant)),
                                        );
                                        mutator.heap.set_register(
                                            register_base,
                                            u16::from(destination),
                                            value,
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadLiteral {
                                        destination,
                                        literal,
                                    } => match load_literal_into(
                                        mutator,
                                        activation,
                                        register_base,
                                        u16::from(destination),
                                        &code,
                                        usize::from(literal),
                                        Mode::CHECKED,
                                    ) {
                                        Ok(()) => next!(),
                                        Err(signal) => {
                                            break 'decided raise(
                                                mutator,
                                                program_counter,
                                                signal,
                                                floor,
                                                &mut handoff,
                                            )
                                        }
                                    },
                                    CompactInstruction::LoadSelf { destination } => {
                                        load_self_into(
                                            mutator,
                                            activation,
                                            register_base,
                                            u16::from(destination),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadEnclosingObject {
                                        destination,
                                        depth,
                                    } => {
                                        load_enclosing_object_into(
                                            mutator,
                                            activation,
                                            register_base,
                                            u16::from(destination),
                                            depth,
                                            code.is_declaration_code(),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::Move {
                                        destination,
                                        source,
                                    }
                                    | CompactInstruction::StoreLocal {
                                        source,
                                        slot: destination,
                                    } => {
                                        copy_register(
                                            mutator,
                                            register_base,
                                            u16::from(destination),
                                            u16::from(source),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadOuterLocal {
                                        destination,
                                        index,
                                        depth,
                                    } => {
                                        load_outer_local_into(
                                            mutator,
                                            activation,
                                            register_base,
                                            u16::from(destination),
                                            depth,
                                            u16::from(index),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::StoreOuterLocal {
                                        source,
                                        index,
                                        depth,
                                    } => {
                                        // A checked evaluation writes only
                                        // its own frames' variables.
                                        if Mode::CHECKED
                                            && let Err(signal) =
                                                checked::allows_outer_store(mutator, activation, depth)
                                        {
                                            break 'decided raise(
                                                mutator,
                                                program_counter,
                                                signal,
                                                floor,
                                                &mut handoff,
                                            );
                                        }
                                        store_outer_local_from(
                                            mutator,
                                            activation,
                                            register_base,
                                            u16::from(source),
                                            depth,
                                            u16::from(index),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::SendPublic0 {
                                        destination,
                                        receiver,
                                        argument_base,
                                        site,
                                    } => {
                                        break 'public PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            receiver,
                                            argument_base,
                                            site,
                                            &[],
                                        )
                                    }
                                    CompactInstruction::SendPublic1 {
                                        destination,
                                        receiver,
                                        argument_base,
                                        source,
                                        site,
                                    } => {
                                        break 'public PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            receiver,
                                            argument_base,
                                            site,
                                            &[source],
                                        )
                                    }
                                    CompactInstruction::SendPublic2 {
                                        destination,
                                        receiver,
                                        argument_base,
                                        sources,
                                        site,
                                    } => {
                                        break 'public PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            receiver,
                                            argument_base,
                                            site,
                                            &sources,
                                        )
                                    }
                                    CompactInstruction::SendPublicWide { site } => {
                                        break 'public PendingSend::wide(
                                            mutator,
                                            register_base,
                                            &code,
                                            site,
                                        )
                                    }
                                    // Decided as `SendPublic` is, but uncached: only the
                                    // reference lowering emits it. Only the depth count treats a
                                    // control-flow step's block activated for it differently
                                    // (`Mutator::push_step`).
                                    CompactInstruction::SendInlinable0 {
                                        destination,
                                        receiver,
                                        argument_base,
                                        site,
                                    } => {
                                        break 'inlinable PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            receiver,
                                            argument_base,
                                            site,
                                            &[],
                                        )
                                    }
                                    CompactInstruction::SendInlinable1 {
                                        destination,
                                        receiver,
                                        argument_base,
                                        source,
                                        site,
                                    } => {
                                        break 'inlinable PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            receiver,
                                            argument_base,
                                            site,
                                            &[source],
                                        )
                                    }
                                    CompactInstruction::SendInlinable2 {
                                        destination,
                                        receiver,
                                        argument_base,
                                        sources,
                                        site,
                                    } => {
                                        break 'inlinable PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            receiver,
                                            argument_base,
                                            site,
                                            &sources,
                                        )
                                    }
                                    CompactInstruction::SendInlinableWide { site } => {
                                        break 'inlinable PendingSend::wide(
                                            mutator,
                                            register_base,
                                            &code,
                                            site,
                                        )
                                    }
                                    CompactInstruction::SendLexical0 {
                                        destination,
                                        argument_base,
                                        site,
                                    } => {
                                        break 'lexical PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            0,
                                            argument_base,
                                            site,
                                            &[],
                                        )
                                    }
                                    CompactInstruction::SendLexical1 {
                                        destination,
                                        argument_base,
                                        source,
                                        site,
                                    } => {
                                        break 'lexical PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            0,
                                            argument_base,
                                            site,
                                            &[source],
                                        )
                                    }
                                    CompactInstruction::SendLexical2 {
                                        destination,
                                        argument_base,
                                        sources,
                                        site,
                                    } => {
                                        break 'lexical PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            0,
                                            argument_base,
                                            site,
                                            &sources,
                                        )
                                    }
                                    CompactInstruction::SendLexicalWide { site } => {
                                        break 'lexical PendingSend::wide(
                                            mutator,
                                            register_base,
                                            &code,
                                            site,
                                        )
                                    }
                                    CompactInstruction::SendSuper0 {
                                        destination,
                                        argument_base,
                                        site,
                                    } => {
                                        break 'super_send PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            0,
                                            argument_base,
                                            site,
                                            &[],
                                        )
                                    }
                                    CompactInstruction::SendSuper1 {
                                        destination,
                                        argument_base,
                                        source,
                                        site,
                                    } => {
                                        break 'super_send PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            0,
                                            argument_base,
                                            site,
                                            &[source],
                                        )
                                    }
                                    CompactInstruction::SendSuper2 {
                                        destination,
                                        argument_base,
                                        sources,
                                        site,
                                    } => {
                                        break 'super_send PendingSend::inline(
                                            mutator,
                                            register_base,
                                            destination,
                                            0,
                                            argument_base,
                                            site,
                                            &sources,
                                        )
                                    }
                                    CompactInstruction::SendSuperWide { site } => {
                                        break 'super_send PendingSend::wide(
                                            mutator,
                                            register_base,
                                            &code,
                                            site,
                                        )
                                    }
                                    CompactInstruction::SendMirror {
                                        destination,
                                        mirror,
                                        subject,
                                        primitive,
                                        site,
                                    } => {
                                        let site = code.body().mirror_site(usize::from(site));
                                        match send_mirror::<Mode>(
                                            mutator,
                                            activation,
                                            register_base,
                                            program_counter,
                                            primitive,
                                            u16::from(mirror),
                                            u16::from(subject),
                                            site.argument_base(),
                                            site.arguments(),
                                            u16::from(destination),
                                            floor,
                                            &mut handoff,
                                        ) {
                                            Some(transfer) => break 'decided transfer,
                                            None => jump_to!(site.failure()),
                                        }
                                    }
                                    CompactInstruction::MakeClosure { destination, block } => {
                                        let block = code.body().block(usize::from(block));
                                        make_closure_into(
                                            mutator,
                                            activation,
                                            register_base,
                                            program_counter,
                                            feedback_base,
                                            u16::from(destination),
                                            block.code(),
                                            block.copied(),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::MakeArray {
                                        destination,
                                        elements,
                                    } => {
                                        make_array_into(
                                            mutator,
                                            register_base,
                                            u16::from(destination),
                                            code.body().register_list(usize::from(elements)),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::MakeVector { destination, size } => {
                                        make_vector_into(
                                            mutator,
                                            register_base,
                                            u16::from(destination),
                                            size,
                                        );
                                        next!()
                                    }
                                    CompactInstruction::LoadVector {
                                        destination,
                                        vector,
                                        index,
                                    } => match load_vector_into(
                                        mutator,
                                        register_base,
                                        u16::from(destination),
                                        u16::from(vector),
                                        index,
                                    ) {
                                        Ok(()) => next!(),
                                        Err(signal) => {
                                            break 'decided raise(
                                                mutator,
                                                program_counter,
                                                signal,
                                                floor,
                                                &mut handoff,
                                            )
                                        }
                                    },
                                    CompactInstruction::StoreVector {
                                        vector,
                                        source,
                                        index,
                                    } => {
                                        // A checked evaluation writes only
                                        // its own frames' shared variables.
                                        if Mode::CHECKED
                                            && let Err(signal) = checked::allows_vector_store(
                                                mutator,
                                                mutator.heap.register(
                                                    register_base,
                                                    u16::from(vector),
                                                ),
                                            )
                                        {
                                            break 'decided raise(
                                                mutator,
                                                program_counter,
                                                signal,
                                                floor,
                                                &mut handoff,
                                            );
                                        }
                                        match store_vector(
                                            &mut mutator.heap,
                                            register_base,
                                            u16::from(vector),
                                            index,
                                            u16::from(source),
                                        ) {
                                            Ok(()) => next!(),
                                            Err(signal) => {
                                                break 'decided raise(
                                                    mutator,
                                                    program_counter,
                                                    signal,
                                                    floor,
                                                    &mut handoff,
                                                )
                                            }
                                        }
                                    }
                                    CompactInstruction::InitializeSlot { source, own_index } => {
                                        let source = u16::from(source);
                                        // A checked evaluation initializes
                                        // only the slots of objects it made.
                                        if Mode::CHECKED
                                            && let Err(signal) =
                                                checked::allows_own_slot_store(mutator, activation)
                                        {
                                            break 'decided raise(
                                                mutator,
                                                program_counter,
                                                signal,
                                                floor,
                                                &mut handoff,
                                            );
                                        }
                                        match initialize_slot(
                                            mutator,
                                            activation,
                                            register_base,
                                            source,
                                            own_index,
                                        ) {
                                            Ok(()) => next!(),
                                            // A future can reach a value's slot from outside any
                                            // simultaneous clause's own resolution -- passed in
                                            // as an ordinary argument, since a future is
                                            // indistinguishable from its value (§6.3.2, rule 3).
                                            // What belongs in the slot is what it stands for:
                                            // forced first if it is not resolved yet
                                            // (`value_for_a_value_slot`), then checked again
                                            // with the same accepted path. A refusal that is not
                                            // about a future stands.
                                            Err(signal) => {
                                                break 'decided initialize_slot_refused(
                                                    mutator,
                                                    activation,
                                                    program_counter,
                                                    source,
                                                    own_index,
                                                    signal,
                                                    floor,
                                                    &mut handoff,
                                                )
                                            }
                                        }
                                    }
                                    // A lazy slot's getter answers its field once it is filled;
                                    // the field's address is `InitializeSlot`'s, and reading it
                                    // is a `locals` helper's.
                                    CompactInstruction::ReturnSlotIfFilled { own_index } => {
                                        match filled_own_slot(mutator, activation, own_index) {
                                            Ok(Some(value)) => {
                                                break 'decided finish(
                                                    mutator,
                                                    activation,
                                                    value,
                                                    floor,
                                                    &mut handoff,
                                                )
                                            }
                                            Ok(None) => next!(),
                                            Err(signal) => {
                                                break 'decided raise(
                                                    mutator,
                                                    program_counter,
                                                    signal,
                                                    floor,
                                                    &mut handoff,
                                                )
                                            }
                                        }
                                    }
                                    // §6.3.2's simultaneous slot clauses: one arm and one call,
                                    // out of line (`simultaneous_clause_instruction`). A
                                    // breakpoint's slot shares the arm: an arm of its own,
                                    // one more target of the match's jump table, grew the
                                    // loop's code in every other arm past the `codegen`
                                    // gate's budget, where sharing this one costs nothing.
                                    out_of_line @ (CompactInstruction::MakeFuture { .. }
                                    | CompactInstruction::ResolveFuture { .. }
                                    | CompactInstruction::LoadOwnSlot { .. }
                                    | CompactInstruction::InitializeSlotProvisionally {
                                        ..
                                    }
                                    | CompactInstruction::Breakpoint) => {
                                        match simultaneous_clause_instruction::<Mode>(
                                            mutator,
                                            activation,
                                            program_counter,
                                            out_of_line,
                                            floor,
                                            &mut handoff,
                                        ) {
                                            OutOfLine::Transfer(transfer) => {
                                                break 'decided transfer
                                            }
                                            OutOfLine::Execute(original) => slot = original,
                                            OutOfLine::Stop => break 'run Leave::Safepoint,
                                        }
                                    }
                                    // The instructions of a compiled `new`: each
                                    // one call, out of line; what each decides is
                                    // `interpreter::instantiate`'s.
                                    CompactInstruction::AllocateInstance { destination } => {
                                        match allocate_instance_into(
                                            mutator,
                                            activation,
                                            register_base,
                                            u16::from(destination),
                                        ) {
                                            Ok(()) => next!(),
                                            Err(signal) => {
                                                break 'decided raise(
                                                    mutator,
                                                    program_counter,
                                                    signal,
                                                    floor,
                                                    &mut handoff,
                                                )
                                            }
                                        }
                                    }
                                    CompactInstruction::InitializeInstance {
                                        destination,
                                        instance,
                                        site,
                                    } => {
                                        let call_site = code
                                            .body()
                                            .initializer_site(usize::from(site))
                                            .call_site();
                                        break 'decided initialize_instance::<Mode>(
                                            mutator,
                                            Sender {
                                                activation,
                                                register_base,
                                                destination: u16::from(destination),
                                                inlinable: false,
                                            },
                                            program_counter,
                                            code.argument_count,
                                            u16::from(instance),
                                            call_site,
                                            floor,
                                            &mut handoff,
                                        )
                                    }
                                    CompactInstruction::CompleteInstance { instance } => {
                                        complete_instance(
                                            mutator,
                                            register_base,
                                            u16::from(instance),
                                        );
                                        next!()
                                    }
                                    CompactInstruction::CheckAppliedClause { steps, selector } => {
                                        match mutator
                                            .check_applied_clause(activation, steps, selector)
                                        {
                                            Ok(()) => next!(),
                                            Err(signal) => {
                                                break 'decided raise(
                                                    mutator,
                                                    program_counter,
                                                    signal,
                                                    floor,
                                                    &mut handoff,
                                                )
                                            }
                                        }
                                    }
                                    CompactInstruction::InitializeSuperclass {
                                        destination,
                                        site,
                                    } => {
                                        let site = code.body().superclass_site(usize::from(site));
                                        break 'decided initialize_superclass::<Mode>(
                                            mutator,
                                            Sender {
                                                activation,
                                                register_base,
                                                destination: u16::from(destination),
                                                inlinable: false,
                                            },
                                            program_counter,
                                            site.steps(),
                                            site.selector(),
                                            site.argument_base(),
                                            site.arguments(),
                                            site.call_site(),
                                            floor,
                                            &mut handoff,
                                        );
                                    }
                                    CompactInstruction::InitializeAppliedLevel {
                                        destination,
                                        argument_base,
                                        arguments,
                                        site,
                                    } => {
                                        let site = code.body().initializer_site(usize::from(site));
                                        break 'decided initialize_applied_level::<Mode>(
                                            mutator,
                                            Sender {
                                                activation,
                                                register_base,
                                                destination: u16::from(destination),
                                                inlinable: false,
                                            },
                                            program_counter,
                                            site.steps(),
                                            u16::from(argument_base),
                                            code.body().register_list(usize::from(arguments)),
                                            site.call_site(),
                                            floor,
                                            &mut handoff,
                                        )
                                    }
                                    CompactInstruction::Return { register }
                                    | CompactInstruction::ImplicitReturn { register } => {
                                        break 'decided return_from(
                                            mutator,
                                            activation,
                                            register_base,
                                            u16::from(register),
                                            floor,
                                            &mut handoff,
                                        )
                                    }
                                    // An inlined loop's condition answered no Boolean: the error
                                    // is `unwind`'s to build.
                                    CompactInstruction::SignalNonBoolean { register } => {
                                        let value = mutator
                                            .heap
                                            .register(register_base, u16::from(register));
                                        let error = non_boolean_condition(&mutator.heap, value);
                                        break 'decided raise(
                                            mutator,
                                            program_counter,
                                            Signal::Error(error),
                                            floor,
                                            &mut handoff,
                                        );
                                    }
                                    CompactInstruction::NonLocalReturn { register } => {
                                        break 'decided non_local_return(
                                            mutator,
                                            activation,
                                            register_base,
                                            program_counter,
                                            u16::from(register),
                                            floor,
                                            &mut handoff,
                                        )
                                    }
                                    CompactInstruction::Jump { target } => jump_to!(target),
                                    CompactInstruction::JumpIfNotBoolean { register, target } => {
                                        if boolean_in(mutator, register_base, u16::from(register))
                                            .is_some()
                                        {
                                            next!()
                                        }
                                        jump_to!(target)
                                    }
                                    CompactInstruction::BranchIfFalse { register, target } => {
                                        if boolean_in(mutator, register_base, u16::from(register))
                                            == Some(false)
                                        {
                                            jump_to!(target)
                                        }
                                        next!()
                                    }
                                    CompactInstruction::BranchIfTrue { register, target } => {
                                        if boolean_in(mutator, register_base, u16::from(register))
                                            == Some(true)
                                        {
                                            jump_to!(target)
                                        }
                                        next!()
                                    }
                                    CompactInstruction::IntegerAdd {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::Add,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerSubtract {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::Subtract,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerMultiply {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::Multiply,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerFloorDivide {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::FloorDivide,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerLess {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::Less,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerGreater {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::Greater,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerLessOrEqual {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::LessOrEqual,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerGreaterOrEqual {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::GreaterOrEqual,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::IntegerEqual {
                                        destination,
                                        left,
                                        right,
                                        target,
                                    } => integer!(
                                        IntegerOperation::Equal,
                                        destination,
                                        left,
                                        right,
                                        target
                                    ),
                                    CompactInstruction::Wide { index } => match run_wide::<Mode>(
                                        mutator,
                                        code.body().wide(index as usize),
                                        code.is_declaration_code(),
                                        activation,
                                        register_base,
                                        program_counter,
                                        feedback_base,
                                        floor,
                                        &mut handoff,
                                    ) {
                                        WideOutcome::Next => next!(),
                                        WideOutcome::Jump(target) => jump_to!(target),
                                        WideOutcome::Transfer(transfer) => break 'decided transfer,
                                    },
                                }
                                }
                            };
                            break 'decided send_path!(inlinable, Inlinable);
                        };
                        break 'decided send_path!(super_send, Super);
                    };
                    break 'decided send_path!(public, Public);
                };
                send_path!(lexical, Lexical)
            };
            match transfer {
                Transfer::Next => program_counter += 1,
                Transfer::Switched => {
                    activation = handoff.activation;
                    code = handoff
                        .code
                        .take()
                        .expect("internal: a switch names its code");
                    program_counter = handoff.program_counter;
                    feedback_base = handoff.feedback_base;
                    register_base = mutator.heap.activation_register_base(activation);
                    // A push: the JIT counts the body's entry and runs its
                    // machine code, if any (`jit::entered`). A returned-to
                    // caller resumes past 0, and pays the one compare -- and
                    // the test of whether it stopped in machine code, whose
                    // machine code it resumes (`jit::resumed`).
                    let resume = std::mem::take(&mut handoff.resume_in_machine_code);
                    // The checked instantiation goes on interpreted in a
                    // frame that stopped in machine code too, as a frame
                    // resumed for a safepoint does.
                    if Mode::CHECKED && resume {
                        mutator.heap.clear_compiled(activation);
                    }
                    if !Mode::CHECKED
                        && (resume || (program_counter == 0 && code.jit.push_is_armed()))
                    {
                        // A switch is a safepoint: a real request made meanwhile
                        // -- the collection `garbageCollect` asks for before its
                        // method returns -- is taken before machine code runs
                        // again, which polls only at its loops and pushes, as it
                        // is taken before the interpreter's next instruction.
                        if mutator.heap.real_safepoint_requested() {
                            if resume {
                                #[cfg(all(test, ns_jit))]
                                crate::jit::inlining_tests::record_left_interpreted(
                                    mutator,
                                    activation,
                                    program_counter,
                                );
                                mutator.heap.clear_compiled(activation);
                            }
                            break 'run Leave::Safepoint;
                        }
                        let switched = machine_code_switch(
                            mutator,
                            &mut handoff,
                            floor,
                            activation,
                            code,
                            program_counter,
                            if resume {
                                Arrival::ReturnedTo
                            } else {
                                Arrival::Pushed
                            },
                        );
                        let (running, safepoint) = match switched {
                            Switched::Run(running) => (running, false),
                            // One at no loop's head is taken just below.
                            Switched::Safepoint {
                                running,
                                at_loop_head,
                            } => (running, at_loop_head),
                            Switched::Exited => {
                                return Leave::Exit(
                                    handoff
                                        .exit
                                        .take()
                                        .expect("internal: an exit carries its result"),
                                );
                            }
                        };
                        activation = running.activation;
                        code = running.code;
                        program_counter = running.program_counter;
                        feedback_base = running.feedback_base;
                        register_base = running.register_base;
                        handoff.activation = activation;
                        handoff.feedback_base = feedback_base;
                        // Machine code's poll: at a loop's head.
                        if safepoint {
                            break 'run Leave::SafepointAtLoopHead;
                        }
                    }
                    if mutator.heap.safepoint_requested() {
                        break 'run Leave::Safepoint;
                    }
                }
                Transfer::Exited => {
                    return Leave::Exit(
                        handoff
                            .exit
                            .take()
                            .expect("internal: an exit carries its result"),
                    );
                }
                transfer @ (Transfer::Stopped
                | Transfer::StoppedAtPush
                | Transfer::StoppedAtSafepoint) => {
                    activation = handoff.activation;
                    code = handoff
                        .code
                        .take()
                        .expect("internal: a switch names its code");
                    program_counter = handoff.program_counter;
                    feedback_base = handoff.feedback_base;
                    register_base = mutator.heap.walked_register_base(activation);
                    // A called body's poll stopped at a loop's head; any
                    // other stop at the instruction an exit handed over.
                    if matches!(transfer, Transfer::StoppedAtSafepoint) {
                        break 'run Leave::SafepointAtLoopHead;
                    }
                    if mutator.heap.safepoint_requested() {
                        break 'run Leave::Safepoint;
                    }
                }
            }
        };
        if !Mode::CHECKED
            && matches!(leave, Leave::BackEdge)
            && !crate::jit::back_edge_ready(mutator, activation, &code, program_counter)
        {
            continue 'stretch;
        }
        break leave;
    };
    // A safepoint is requested, at a switch or a backward jump, or a
    // backward jump leaves for machine code: the frame the stretch stands
    // at, written back for the next one -- its program counter into its
    // stack frame too, where the safepoint finds it when it suspends the
    // activation into its frame.
    if !Mode::CHECKED && matches!(leave, Leave::BackEdge) {
        mutator.jit.note_back_edge_stretch_exit();
    }
    mutator
        .heap
        .set_walked_program_counter(activation, program_counter);
    *frame = FrameRegisters {
        activation,
        code,
        program_counter,
        feedback_base,
        register_base,
    };
    leave
}

const WIDE_SEND: &str = "internal: a wide send's site holds its registers";

/// A send an arm gathered: what to send, the window its arguments are read
/// from and where its value goes. The arms of one kind differ only in where
/// their argument registers are; they break out of the kind's labelled
/// block to its one path, so that each kind's cache hit path is inlined
/// into `vm::run` once. It carries no kind: a single join for all four
/// would need one, and compiles to a stack aggregate and a second jump
/// table on it.
struct PendingSend {
    destination: u16,
    /// `SendPublic`'s and `SendInlinable`'s receiver register.
    receiver: u16,
    site: u32,
    /// The first register of the arguments' window (`argument_window`).
    window: u16,
    /// The first of the send's argument slots, which its callee is laid
    /// on.
    slots: u16,
    /// How many arguments.
    count: u16,
}

impl PendingSend {
    /// A send whose registers are all in its slot. A second argument whose
    /// source does not follow the first's is the one case that places
    /// anything, out of line.
    #[inline(always)]
    fn inline(
        mutator: &mut Mutator<'_>,
        register_base: RegisterBase,
        destination: u8,
        receiver: u8,
        argument_base: u8,
        site: u16,
        sources: &[u8],
    ) -> PendingSend {
        let window = match *sources {
            [] => u16::from(argument_base),
            [only] => u16::from(only),
            [first, second] if u16::from(second) == u16::from(first) + 1 => u16::from(first),
            [first, second] => place_arguments(
                mutator,
                register_base,
                u16::from(argument_base),
                &[u16::from(first), u16::from(second)],
            ),
            _ => unreachable!("internal: an eight-byte send holds at most two sources"),
        };
        PendingSend {
            destination: u16::from(destination),
            receiver: u16::from(receiver),
            site: u32::from(site),
            window,
            slots: u16::from(argument_base),
            count: argument_count(sources),
        }
    }

    /// A send whose registers are in its site's `WideSend`.
    #[inline(always)]
    fn wide(
        mutator: &mut Mutator<'_>,
        register_base: RegisterBase,
        code: &CompiledCode,
        site: u32,
    ) -> PendingSend {
        let wide = code
            .body()
            .send_site(site as usize)
            .wide()
            .expect(WIDE_SEND);
        PendingSend {
            destination: wide.destination(),
            receiver: wide.receiver(),
            site,
            window: argument_window(
                mutator,
                register_base,
                wide.argument_base(),
                wide.arguments(),
            ),
            slots: wide.argument_base(),
            count: argument_count(wide.arguments()),
        }
    }
}

/// How the loop goes on after `run_wide`.
enum WideOutcome {
    Next,
    Jump(u32),
    Transfer(Transfer),
}

/// An instruction with no eight-byte form, run out of line so that the rare
/// wide operands cost `vm::run` one call, not a second copy of every arm. It
/// calls the same effect functions the narrow arms do.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn run_wide<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    instruction: &Instruction,
    declaration_code: bool,
    activation: ActivationReference,
    register_base: RegisterBase,
    program_counter: usize,
    feedback_base: FeedbackBase,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> WideOutcome {
    let transfer = match instruction {
        Instruction::LoadLiteral {
            destination,
            literal,
        } => match load_wide_literal_into(
            mutator,
            activation,
            register_base,
            *destination,
            literal,
            program_counter,
            Mode::CHECKED,
        ) {
            Ok(()) => return WideOutcome::Next,
            Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
        },
        Instruction::LoadSelf { destination } => {
            load_self_into(mutator, activation, register_base, *destination);
            return WideOutcome::Next;
        }
        Instruction::LoadEnclosingObject { destination, depth } => {
            load_enclosing_object_into(
                mutator,
                activation,
                register_base,
                *destination,
                *depth,
                declaration_code,
            );
            return WideOutcome::Next;
        }
        Instruction::Move {
            destination,
            source,
        }
        | Instruction::StoreLocal {
            source,
            slot: destination,
        } => {
            copy_register(mutator, register_base, *destination, *source);
            return WideOutcome::Next;
        }
        Instruction::LoadOuterLocal {
            destination,
            depth,
            index,
        } => {
            load_outer_local_into(
                mutator,
                activation,
                register_base,
                *destination,
                *depth,
                *index,
            );
            return WideOutcome::Next;
        }
        Instruction::StoreOuterLocal {
            source,
            depth,
            index,
        } => {
            if Mode::CHECKED
                && let Err(signal) = checked::allows_outer_store(mutator, activation, *depth)
            {
                raise(mutator, program_counter, signal, floor, handoff)
            } else {
                store_outer_local_from(mutator, activation, register_base, *source, *depth, *index);
                return WideOutcome::Next;
            }
        }
        Instruction::SendPublic { .. }
        | Instruction::SendInlinable { .. }
        | Instruction::SendLexical { .. }
        | Instruction::SendSuper { .. } => {
            unreachable!("internal: a send is never encoded through Wide")
        }
        Instruction::SendMirror {
            primitive,
            mirror_register,
            subject_register,
            argument_base,
            argument_sources,
            destination,
            failure,
        } => match send_mirror::<Mode>(
            mutator,
            activation,
            register_base,
            program_counter,
            *primitive,
            *mirror_register,
            *subject_register,
            *argument_base,
            argument_sources,
            *destination,
            floor,
            handoff,
        ) {
            Some(transfer) => transfer,
            None => return WideOutcome::Jump(*failure),
        },
        Instruction::MakeClosure {
            destination,
            code: block,
            copied,
            ..
        } => {
            make_closure_into(
                mutator,
                activation,
                register_base,
                program_counter,
                feedback_base,
                *destination,
                block,
                copied,
            );
            return WideOutcome::Next;
        }
        Instruction::MakeArray {
            destination,
            element_registers,
        } => {
            make_array_into(mutator, register_base, *destination, element_registers);
            return WideOutcome::Next;
        }
        Instruction::MakeVector { destination, size } => {
            make_vector_into(mutator, register_base, *destination, *size);
            return WideOutcome::Next;
        }
        Instruction::LoadVector {
            destination,
            vector,
            index,
        } => match load_vector_into(mutator, register_base, *destination, *vector, *index) {
            Ok(()) => return WideOutcome::Next,
            Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
        },
        Instruction::StoreVector {
            vector,
            index,
            source,
        } => {
            let checked = if Mode::CHECKED {
                checked::allows_vector_store(mutator, mutator.heap.register(register_base, *vector))
            } else {
                Ok(())
            };
            match checked.and_then(|()| {
                store_vector(&mut mutator.heap, register_base, *vector, *index, *source)
            }) {
                Ok(()) => return WideOutcome::Next,
                Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
            }
        }
        Instruction::InitializeSlot { source, own_index } => {
            // Raised as it is: `initialize_slot_refused` takes only the
            // instruction's own refusal, which a future's value may undo.
            if Mode::CHECKED
                && let Err(signal) = checked::allows_own_slot_store(mutator, activation)
            {
                return WideOutcome::Transfer(raise(
                    mutator,
                    program_counter,
                    signal,
                    floor,
                    handoff,
                ));
            }
            match initialize_slot(mutator, activation, register_base, *source, *own_index) {
                Ok(()) => return WideOutcome::Next,
                Err(signal) => initialize_slot_refused(
                    mutator,
                    activation,
                    program_counter,
                    *source,
                    *own_index,
                    signal,
                    floor,
                    handoff,
                ),
            }
        }
        Instruction::ReturnSlotIfFilled { own_index } => {
            match filled_own_slot(mutator, activation, *own_index) {
                Ok(Some(value)) => finish(mutator, activation, value, floor, handoff),
                Ok(None) => return WideOutcome::Next,
                Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
            }
        }
        Instruction::MakeFuture {
            destination,
            closure,
        } => make_future(
            mutator,
            activation,
            program_counter,
            *destination,
            *closure,
            floor,
            handoff,
        ),
        Instruction::ResolveFuture {
            destination,
            source,
        } => resolve_future::<Mode>(
            mutator,
            activation,
            program_counter,
            *destination,
            *source,
            floor,
            handoff,
        ),
        Instruction::LoadOwnSlot {
            destination,
            own_index,
        } => load_own_slot_into(
            mutator,
            activation,
            program_counter,
            *destination,
            *own_index,
            floor,
            handoff,
        ),
        Instruction::InitializeSlotProvisionally { source, own_index } => {
            initialize_slot_provisionally::<Mode>(
                mutator,
                activation,
                program_counter,
                *source,
                *own_index,
                floor,
                handoff,
            )
        }
        Instruction::Return { register } | Instruction::ImplicitReturn { register } => return_from(
            mutator,
            activation,
            register_base,
            *register,
            floor,
            handoff,
        ),
        Instruction::NonLocalReturn { register } => non_local_return(
            mutator,
            activation,
            register_base,
            program_counter,
            *register,
            floor,
            handoff,
        ),
        Instruction::SignalNonBoolean { register } => {
            let value = mutator.heap.register(register_base, *register);
            let error = non_boolean_condition(&mutator.heap, value);
            raise(
                mutator,
                program_counter,
                Signal::Error(error),
                floor,
                handoff,
            )
        }
        Instruction::Jump { target } => return WideOutcome::Jump(*target),
        Instruction::JumpIfNotBoolean { register, target } => {
            return match boolean_in(mutator, register_base, *register) {
                Some(_) => WideOutcome::Next,
                None => WideOutcome::Jump(*target),
            };
        }
        Instruction::BranchIfFalse { register, target } => {
            return match boolean_in(mutator, register_base, *register) {
                Some(false) => WideOutcome::Jump(*target),
                _ => WideOutcome::Next,
            };
        }
        Instruction::BranchIfTrue { register, target } => {
            return match boolean_in(mutator, register_base, *register) {
                Some(true) => WideOutcome::Jump(*target),
                _ => WideOutcome::Next,
            };
        }
        Instruction::IntegerBinary {
            operation,
            destination,
            left,
            right,
            target,
        } => {
            return if integer_into(
                mutator,
                register_base,
                *operation,
                *destination,
                *left,
                *right,
            ) {
                WideOutcome::Next
            } else {
                WideOutcome::Jump(*target)
            };
        }
        Instruction::AllocateInstance { destination } => {
            match allocate_instance_into(mutator, activation, register_base, *destination) {
                Ok(()) => return WideOutcome::Next,
                Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
            }
        }
        Instruction::InitializeInstance {
            instance,
            destination,
            call_site,
        } => {
            let argument_count = mutator.heap.activation_code(activation).argument_count;
            initialize_instance::<Mode>(
                mutator,
                Sender {
                    activation,
                    register_base,
                    destination: *destination,
                    inlinable: false,
                },
                program_counter,
                argument_count,
                *instance,
                *call_site,
                floor,
                handoff,
            )
        }
        Instruction::CompleteInstance { instance } => {
            complete_instance(mutator, register_base, *instance);
            return WideOutcome::Next;
        }
        Instruction::CheckAppliedClause { steps, selector } => {
            match mutator.check_applied_clause(activation, *steps, *selector) {
                Ok(()) => return WideOutcome::Next,
                Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
            }
        }
        Instruction::InitializeSuperclass {
            steps,
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => initialize_superclass::<Mode>(
            mutator,
            Sender {
                activation,
                register_base,
                destination: *destination,
                inlinable: false,
            },
            program_counter,
            *steps,
            *selector,
            *argument_base,
            argument_sources,
            *call_site,
            floor,
            handoff,
        ),
        Instruction::InitializeAppliedLevel {
            steps,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => initialize_applied_level::<Mode>(
            mutator,
            Sender {
                activation,
                register_base,
                destination: *destination,
                inlinable: false,
            },
            program_counter,
            *steps,
            *argument_base,
            argument_sources,
            *call_site,
            floor,
            handoff,
        ),
    };
    WideOutcome::Transfer(transfer)
}

// The effect of each instruction, written once over `u16` operands: the
// narrow arm widens its bytes and calls it, and `run_wide` calls it with the
// `Instruction`'s own.

/// `LoadLiteral` of the literal in row `row` of `code`
/// (`EncodedBody::literal_row`): a literal made once read from its row of
/// the literal table, made and kept there at its first evaluation
/// (`interpreter::literals::literal_object`), but in a checked
/// evaluation, which makes it afresh and fills no row; every other literal
/// made by `make_value`.
#[inline(always)]
fn load_literal_into<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
    code: &Rc<CompiledCode>,
    row: usize,
    checked: bool,
) -> Result<(), Signal<'gc>> {
    let literal = code.body().literal_of_row(row);
    let value = if !checked && made_once(literal) {
        literal_object(mutator, code, row)
    } else {
        make_value(mutator, activation, literal)?
    };
    mutator.heap.set_register(register_base, destination, value);
    Ok(())
}

/// A wide `LoadLiteral`, `literal`, at `program_counter` of the running
/// body: its row is past the narrow literals' (`EncodedBody::literal_row`),
/// and a literal no row holds -- one an opcode of its own loads, for a
/// destination past a narrow register -- is made by `make_value`.
fn load_wide_literal_into<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
    literal: &Literal,
    program_counter: usize,
    checked: bool,
) -> Result<(), Signal<'gc>> {
    let code = mutator.heap.activation_code(activation);
    match code.body().literal_row(program_counter) {
        Some(row) => load_literal_into(
            mutator,
            activation,
            register_base,
            destination,
            &code,
            row,
            checked,
        ),
        None => {
            let value = make_value(mutator, activation, literal)?;
            mutator.heap.set_register(register_base, destination, value);
            Ok(())
        }
    }
}

#[inline(always)]
fn load_self_into(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
) {
    let value = mutator.heap.activation_receiver(activation);
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
fn load_enclosing_object_into(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
    depth: u16,
    declaration_code: bool,
) {
    let value =
        crate::interpreter::sends::enclosing_object(mutator, activation, depth, declaration_code);
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
fn copy_register(
    mutator: &mut Mutator<'_>,
    register_base: RegisterBase,
    destination: u16,
    source: u16,
) {
    let value = mutator.heap.register(register_base, source);
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
fn load_outer_local_into(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
    depth: u16,
    index: u16,
) {
    let value = read_outer_local(&mutator.heap, activation, depth, index);
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
fn store_outer_local_from(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    source: u16,
    depth: u16,
    index: u16,
) {
    let value = mutator.heap.register(register_base, source);
    write_outer_local(&mut mutator.heap, activation, depth, index, value);
}

/// A send to the VM mirror with its failure block inline: the leaf runs, or
/// declines and the block runs at the failure target, which the caller
/// jumps to when this answers `None`. What the leaf decided is delivered as
/// any send's decision is. Which leaf, and whether the receiver is the
/// mirror, is `interpreter::mirror`'s.
#[inline(always)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn send_mirror<Mode: RunMode>(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    program_counter: usize,
    primitive: MirrorPrimitive,
    mirror_register: u16,
    subject_register: u16,
    argument_base: u16,
    argument_sources: &[u16],
    destination: u16,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Option<Transfer> {
    let mirror = mutator.heap.register(register_base, mirror_register);
    let subject = mutator.heap.register(register_base, subject_register);
    // A checked evaluation runs only the rows that change nothing the
    // program can see (`interpreter::checked`).
    if Mode::CHECKED
        && let Err(signal) = checked::allows_mirror_send(mutator, primitive, subject)
    {
        return Some(raise(mutator, program_counter, signal, floor, handoff));
    }
    let window = argument_window(mutator, register_base, argument_base, argument_sources);
    let arguments = Arguments::Slots(ArgumentSlots::new(
        register_base,
        window,
        argument_count(argument_sources),
    ));
    mutator
        .heap
        .activation_set_program_counter(activation, program_counter);
    // Counted as the row's leaf whatever its decision runs, the push of a
    // body it decides counted by the subject's application.
    let counted_at = if Mode::COUNTING {
        counting::begin_send(mutator);
        counting::note_send_receiver(mutator, subject);
        Some(mutator.heap.activation_code(activation))
    } else {
        None
    };
    // `None`, the leaf declined, and the caller jumps to the failure
    // target. The closure is forced inline: once the arm moved into this
    // function, LLVM left it out of line, a call on every mirror send that
    // the arm written in `vm::run` did not pay.
    let transfer =
        crate::interpreter::mirror::send_inlined(mutator, primitive, mirror, subject, arguments)
            .map(
                #[inline(always)]
                |decided| {
                    deliver::<Mode>(
                        mutator,
                        Sender {
                            activation,
                            register_base,
                            destination,
                            inlinable: false,
                        },
                        decided,
                        arguments,
                        // A leaf's step takes the leaf's arguments, not the mirror
                        // send's, which carry the subject and the failure block
                        // too: its activation lands above the sender's window.
                        None,
                        floor,
                        handoff,
                    )
                },
            );
    if let Some(code) = counted_at {
        counting::note_send_outcome(mutator, SendOutcome::MirrorLeaf);
        counting::count_send(mutator, (code, program_counter));
    }
    transfer
}

#[inline(always)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn make_closure_into(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    program_counter: usize,
    feedback_base: FeedbackBase,
    destination: u16,
    block: &Rc<CompiledCode>,
    copied: &[u16],
) {
    // Stored before reifying, so the frame `reify` builds starts from this
    // program counter.
    mutator
        .heap
        .activation_set_program_counter(activation, program_counter);
    // A closure that reads this activation's registers by reference -- the
    // reference lowering's, and an optimized fallback closure -- is what
    // makes them outlive it (`CompiledCode::retains_for`). Marked before
    // reifying, so that the frame object has room for them (`Heap::reify`).
    if block.outer_reach > 0 {
        mutator.heap.retain_registers_for(activation, block);
    }
    let captured_frame = mutator.heap.reify(activation);
    let value = Value::object(mutator.new_closure_from_registers(
        block,
        captured_frame,
        // A block belongs to its enclosing method's family: the running
        // activation's own base, already in hand here, so this costs no
        // extra load.
        feedback_base,
        register_base,
        copied,
    ));
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
pub(crate) fn make_array_into(
    mutator: &mut Mutator<'_>,
    register_base: RegisterBase,
    destination: u16,
    element_registers: &[u16],
) {
    let value = Value::object(mutator.new_array_from_registers(register_base, element_registers));
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
pub(crate) fn make_vector_into(
    mutator: &mut Mutator<'_>,
    register_base: RegisterBase,
    destination: u16,
    size: u16,
) {
    let value = Value::object(mutator.new_nil_array(usize::from(size)));
    mutator.heap.set_register(register_base, destination, value);
}

#[inline(always)]
pub(crate) fn load_vector_into<'gc>(
    mutator: &mut Mutator<'gc>,
    register_base: RegisterBase,
    destination: u16,
    vector: u16,
    index: u16,
) -> Result<(), Signal<'gc>> {
    let value = load_vector(&mutator.heap, register_base, vector, index)?;
    mutator.heap.set_register(register_base, destination, value);
    Ok(())
}

/// `own_index` is relative to the executing mixin's own slots; the
/// activation's slot base, that of the application it was entered at
/// (`Heap::activation_slot_base`), turns it into this instance's absolute
/// field index.
#[inline(always)]
fn initialize_slot<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    register_base: RegisterBase,
    source: u16,
    own_index: u32,
) -> Result<(), Signal<'gc>> {
    check_own_slots(mutator, activation)?;
    let value = mutator.heap.register(register_base, source);
    store_initial_value(mutator, activation, own_index, value)
}

/// `initialize_slot` of `value` once the receiver is known to have the
/// slot. §3.1.1's rule about what a value's slot may hold is decided in
/// `interpreter/`, as every error is; this only calls it.
#[inline(always)]
fn store_initial_value<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    own_index: u32,
    value: Value<'gc>,
) -> Result<(), Signal<'gc>> {
    let receiver = mutator.heap.activation_receiver(activation);
    let base = mutator.heap.activation_slot_base(activation);
    let own_index = own_index as usize;
    initialize_checked_slot(mutator, receiver, base + own_index, value).map_err(|class| {
        Signal::Error(non_value_slot_error(
            mutator, activation, class, receiver, own_index, value,
        ))
    })
}

#[inline(always)]
fn return_from(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    register: u16,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let value = mutator.heap.register(register_base, register);
    finish(mutator, activation, value, floor, handoff)
}

#[inline(always)]
fn non_local_return(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    program_counter: usize,
    register: u16,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let value = mutator.heap.register(register_base, register);
    mutator
        .heap
        .activation_set_program_counter(activation, program_counter);
    let signal = mutator.raise_return(activation, value);
    unwind(mutator, signal, floor, handoff)
}

#[inline(always)]
fn boolean_in(mutator: &Mutator<'_>, register_base: RegisterBase, register: u16) -> Option<bool> {
    mutator.heap.register(register_base, register).as_boolean()
}

/// The inlined fast path for an integer leaf: whether it wrote its result
/// to `destination`. Not dispatch: it either computes the one answer the
/// primitive would have computed, or declines and the caller jumps to the
/// ordinary send standing at the instruction's target. Every case it
/// declines -- a non-integer operand, a result that does not fit, a zero
/// divisor -- is that send's primitive to decide, so nothing is promoted
/// and no error or error text is raised here. It cannot fail for any
/// operand, which is what lets a decoded image reach it safely.
#[inline(always)]
fn integer_into(
    mutator: &mut Mutator<'_>,
    register_base: RegisterBase,
    operation: IntegerOperation,
    destination: u16,
    left: u16,
    right: u16,
) -> bool {
    let left_value = mutator.heap.register(register_base, left);
    let right_value = mutator.heap.register(register_base, right);
    // Each `small_integer_*` answers `None` for a non-integer operand too,
    // so the one `match` below declines every case. A zero divisor and
    // `SMALL_INTEGER_MIN // -1` decline in `small_integer_floor_quotient`.
    let result = match operation {
        IntegerOperation::Add => left_value.small_integer_sum(right_value),
        IntegerOperation::Subtract => left_value.small_integer_difference(right_value),
        IntegerOperation::Multiply => left_value.small_integer_product(right_value),
        IntegerOperation::FloorDivide => left_value.small_integer_floor_quotient(right_value),
        IntegerOperation::Less => left_value
            .small_integer_order(right_value)
            .map(|order| Value::boolean(order.is_lt())),
        IntegerOperation::Greater => left_value
            .small_integer_order(right_value)
            .map(|order| Value::boolean(order.is_gt())),
        IntegerOperation::LessOrEqual => left_value
            .small_integer_order(right_value)
            .map(|order| Value::boolean(order.is_le())),
        IntegerOperation::GreaterOrEqual => left_value
            .small_integer_order(right_value)
            .map(|order| Value::boolean(order.is_ge())),
        IntegerOperation::Equal => left_value
            .small_integer_order(right_value)
            .map(|order| Value::boolean(order.is_eq())),
    };
    match result {
        Some(value) => {
            mutator.heap.set_register(register_base, destination, value);
            true
        }
        None => false,
    }
}

/// The sending frame, and where and how its send's decision is delivered.
#[derive(Clone, Copy)]
struct Sender {
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
    /// Whether the instruction was a `SendInlinable`, which `push_step`
    /// hands to the depth count along with the sender, `activation`.
    inlinable: bool,
}

/// The first register of the window a send's arguments are read from:
/// their sources themselves where those are consecutive registers -- none
/// or one always are -- or else the slots, the sources placed there
/// (`place_arguments`).
///
/// A window that names the sources leaves the slots unwritten while the
/// send is decided, so that a decision answering without a push -- a
/// primitive, a slot accessor -- reads the arguments in place and writes
/// nothing. A push of the send's own callee copies the sources into the
/// slots first, since the callee is laid on them and its header goes over
/// every register above (`Mutator::push_on_slots`); any other push copies
/// the window from wherever it is. It is sound because nothing reads a
/// slot after its send but the send itself and a setter assignment, whose
/// value is the slot only where it was produced or copied there, and
/// otherwise the named local it came from, below the slots
/// (`compiler::lower`'s `lower_setter_assign`; `docs/design/execution.md`,
/// "Overlapping register windows").
#[inline(always)]
pub(crate) fn argument_window(
    mutator: &mut Mutator<'_>,
    register_base: RegisterBase,
    argument_base: u16,
    argument_sources: &[u16],
) -> u16 {
    match argument_sources {
        [] => argument_base,
        [only] => *only,
        _ => place_arguments(mutator, register_base, argument_base, argument_sources),
    }
}

/// How many arguments `argument_sources` names: within the body's
/// registers, a `u16` count, as the decoder verifies of every send.
#[inline(always)]
fn argument_count<Source>(argument_sources: &[Source]) -> u16 {
    register_number(argument_sources.len())
}

/// `argument_window` for sources no test inline found consecutive: out of
/// line, so that the send paths `vm::run` inlines carry no loop. Answers
/// the first source when the sources are consecutive after all, and
/// otherwise copies every source that is not already its slot into it, in
/// order, and answers the first slot. A named local passed as an argument
/// is copied here, by the send itself, rather than by a `Move` before it
/// (`docs/design/execution.md`, "Overlapping register windows").
/// Running it again, as a send re-run after forcing a future is, reads the
/// sources afresh, as the send read its arguments before; neither lowering
/// makes a source another argument's slot, so the order of the copies
/// never matters.
#[inline(never)]
fn place_arguments(
    mutator: &mut Mutator<'_>,
    register_base: RegisterBase,
    argument_base: u16,
    argument_sources: &[u16],
) -> u16 {
    if let Some(first) = argument_sources.first().copied() {
        let consecutive = argument_sources
            .iter()
            .enumerate()
            .all(|(offset, source)| usize::from(*source) == usize::from(first) + offset);
        if consecutive {
            return first;
        }
    }
    for (offset, source) in argument_sources.iter().enumerate() {
        let slot = argument_base + register_number(offset);
        if *source != slot {
            copy_register(mutator, register_base, slot, *source);
        }
    }
    argument_base
}

/// A send of one of the four send instructions -- public, inlinable,
/// lexical, `super` -- invoked (`invoke`), and counted, in the counting
/// instantiation, at its instruction (`interpreter::counting`).
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn send<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    sender: Sender,
    program_counter: usize,
    window: ArgumentSlots,
    slots: Option<u16>,
    floor: StackPosition,
    handoff: &mut Handoff,
    decide: impl FnOnce(&mut Mutator<'gc>, Arguments<'_, 'gc>) -> Result<Step<'gc>, Signal<'gc>>,
) -> Transfer {
    // The sender's body, read before the send runs: an unwind may pop the
    // sender before the send is counted.
    let counted_at = Mode::COUNTING.then(|| mutator.heap.activation_code(sender.activation));
    let transfer = invoke::<Mode>(
        mutator,
        sender,
        program_counter,
        window,
        slots,
        floor,
        handoff,
        decide,
    );
    if let Some(code) = counted_at {
        counting::count_send(mutator, (code, program_counter));
    }
    transfer
}

/// A send's invocation: its arguments read where `window` names them
/// (`argument_window`), `program_counter` stored, the decision asked for,
/// and what was decided run -- a value written to the sender's
/// `destination`, or an activation pushed and switched to, its window
/// filled straight from the sender's registers. Nothing is gathered in
/// between (`interpreter::Arguments`). The instructions that invoke a
/// factory's or an initializer's initializer, and a future's forcing, go
/// the same way -- their decision is the body to run on the instance, or
/// the instance itself when nothing runs. The profile counts the sends a
/// program writes (`send`); an initializer's invocation and a future's
/// forcing are the run's own steps, uncounted as sends, whose pushes it
/// counts as entries (`deliver`).
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn invoke<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    sender: Sender,
    program_counter: usize,
    window: ArgumentSlots,
    slots: Option<u16>,
    floor: StackPosition,
    handoff: &mut Handoff,
    decide: impl FnOnce(&mut Mutator<'gc>, Arguments<'_, 'gc>) -> Result<Step<'gc>, Signal<'gc>>,
) -> Transfer {
    let arguments = Arguments::Slots(window);
    mutator
        .heap
        .activation_set_program_counter(sender.activation, program_counter);
    // What an earlier send noted is no part of this one, nor of the push
    // it may make.
    if Mode::COUNTING {
        counting::begin_send(mutator);
    }
    let decided = decide(mutator, arguments);
    deliver::<Mode>(mutator, sender, decided, arguments, slots, floor, handoff)
}

/// What a send decided, run: a value written to the sender's `destination`,
/// or an activation pushed and switched to, laid on the send's argument
/// slots from register `slots` when it takes the send's own arguments, or
/// above the sender's window, filled from `send_arguments`, the send's
/// window (`Mutator::push_sent`). Shared by `send` and `SendMirror`, so a
/// mirror leaf's decision is delivered exactly as any send's is.
#[inline(always)]
fn deliver<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    sender: Sender,
    decided: Result<Step<'gc>, Signal<'gc>>,
    send_arguments: Arguments<'_, 'gc>,
    slots: Option<u16>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    match decided {
        Ok(Step::Value(value)) => {
            // A value owns nothing, so forgetting the step is dropping it.
            // Written out because `Value` is `Copy`: the binding moves
            // nothing out of `decided`, which would otherwise be dropped
            // through `Step`'s out-of-line drop glue -- a call on every
            // send a primitive or an accessor answers.
            std::mem::forget(decided);
            mutator
                .heap
                .set_register(sender.register_base, sender.destination, value);
            Transfer::Next
        }
        Ok(step) => match mutator.enter_sent::<Mode>(
            step,
            send_arguments,
            Some(sender.activation),
            sender.inlinable,
            slots,
        ) {
            Ok(Sent::Pushed(callee, program_counter)) => {
                if Mode::COUNTING {
                    counting::count_interpreted_entry(mutator, callee, program_counter);
                }
                handoff.switch_to(mutator, callee, program_counter)
            }
            // A compiled callee's value, delivered as a decided one is.
            Ok(Sent::Value(value)) => {
                mutator
                    .heap
                    .set_register(sender.register_base, sender.destination, value);
                Transfer::Next
            }
            Ok(Sent::Stopped(resumption)) => stopped(mutator, resumption, floor, handoff),
            Err(signal) => unwind(mutator, signal, floor, handoff),
        },
        Err(signal) => unwind(mutator, signal, floor, handoff),
    }
}

/// Where an exit of a called body's machine code left the run loop
/// (`Mutator::enter_sent`): the innermost frame it materialized, which the
/// loop goes on running interpreted, or takes a safepoint at first; or a frame
/// that left its code at its callee's return, as one does a row called by
/// machine code gave an object (`jit::operations`), whose send has its value.
#[cold]
#[inline(never)]
fn stopped(
    mutator: &mut Mutator<'_>,
    resumption: Resumption,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let (activation, program_counter, transfer) = match resumption {
        // A callee the exit pushed, whose header is its own.
        Resumption::Pushed {
            activation,
            counts_entry,
        } => {
            // A push, whose switch counts the entry of the body.
            let transfer = if counts_entry {
                Transfer::Switched
            } else {
                Transfer::StoppedAtPush
            };
            let running = FrameRegisters::of_activation(mutator, activation, 0);
            return handoff.go_on(running, transfer);
        }
        Resumption::Interpreted {
            activation,
            program_counter,
        } => (activation, program_counter, Transfer::Stopped),
        Resumption::Safepoint {
            activation,
            program_counter,
        } => (activation, program_counter, Transfer::StoppedAtSafepoint),
        Resumption::ReturnedToSend { sender, value } => {
            let value = mutator.heap.machine_value(value);
            return resume_caller(mutator, sender, value, handoff);
        }
        Resumption::AtARow {
            activation,
            program_counter,
        } => return run_a_row(mutator, (activation, program_counter), floor, handoff),
        Resumption::Unwinds => return unwind_of_a_row(mutator, floor, handoff),
        Resumption::Returned { .. } => {
            unreachable!("internal: a called body's return is its send's value")
        }
    };
    let running = FrameRegisters::of_standing(mutator, activation, program_counter as usize);
    handoff.go_on(running, transfer)
}

/// `activation` has returned `value`: pop it and do what its continuation says.
/// A value -- the usual case -- goes to the send in the caller, which resumes,
/// or out of `run` when there is no caller in this run; a continuation may
/// instead decide another activation -- a nested class's next step --
/// which runs in the popped activation's place. `Mutator::resume` applies
/// the continuation and `Mutator::push_continuation` pushes what it
/// decided, depth count included; the loop only forwards the popped
/// frame's flag. A future's `resolve` pushed for an instruction that could
/// not take its value (`Continuation::Reexecute`) runs the caller's
/// stopped instruction again (`reexecute`) rather than resume after it. A
/// caller suspended into its frame is resumed first
/// (`return_to_suspended`).
fn finish<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    value: Value<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let popped = mutator.heap.pop_activation(activation);
    apply_continuation(mutator, popped.then, popped.counted, value, floor, handoff)
}

/// What `finish` does once the frame is popped: `then`, the popped frame's
/// continuation, applied to `value`, and `counted`, its flag, handed on to
/// whatever the continuation pushes. Every way on but `Deliver`'s, and a
/// superclass clause's class delivered as a send's value, reports the
/// popped frame to a step in progress (`breakpoint::frame_left`), which
/// goes on from wherever the program does.
#[inline(always)]
fn apply_continuation<'gc>(
    mutator: &mut Mutator<'gc>,
    then: Continuation<'gc>,
    counted: bool,
    value: Value<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let value = match then {
        // `Deliver` owns nothing, so forgetting it is dropping it. Written
        // out because otherwise the continuation is dropped at the end of
        // the function through `Continuation`'s drop
        // glue, which the boxed variants made large enough to stay out of
        // line: a call on every return, where the tag check used to be
        // inline. Forgetting it here measured about 1% faster on the
        // benchmarks that return most.
        deliver @ Continuation::Deliver => {
            std::mem::forget(deliver);
            value
        }
        // The caller is suspended into its frame: out of line, since only
        // a run that was suspended ever returns this way.
        Continuation::ReturnToSuspended(suspended) => {
            return return_to_suspended(mutator, *suspended, counted, value, floor, handoff);
        }
        // A future's `resolve` returned to an instruction that could not
        // take its value: the instruction runs again and finds it resolved.
        Continuation::Reexecute => {
            breakpoint::frame_left(mutator, None);
            return reexecute(mutator, floor, handoff);
        }
        // An expression the debugger evaluated answered: out of line, as
        // only a debugged program's evaluation returns this way.
        Continuation::Evaluated => return evaluated(mutator, value, handoff),
        // A frame that withheld another's arming returned from its machine
        // code: out of line, since hardly one ever does.
        Continuation::ArmingWithheld(withheld) => {
            return arming_withheld(mutator, *withheld, counted, value, floor, handoff);
        }
        // A frame an exit rebuilt returned to a compiled one that stands: out
        // of line, as the way back into machine code is.
        standing @ Continuation::IntoStanding => {
            // Owns nothing, as `deliver` does.
            std::mem::forget(standing);
            return into_standing(mutator, value, floor, handoff);
        }
        then => match mutator.resume(then, value) {
            // Forgotten rather than dropped, as `deliver` forgets a value's
            // step. Only a superclass clause's class is a value here, handed
            // to the accessor's send as a callee's value is.
            resumed @ Ok(Step::Value(value)) => {
                std::mem::forget(resumed);
                value
            }
            Ok(step) => {
                breakpoint::frame_left(mutator, None);
                return match mutator.push_continuation(step, counted) {
                    Ok(next) => handoff.switch_to(mutator, next, 0),
                    Err(signal) => unwind(mutator, signal, floor, handoff),
                };
            }
            Err(signal) => {
                breakpoint::frame_left(mutator, Some(&signal));
                return unwind(mutator, signal, floor, handoff);
            }
        },
    };
    if mutator.heap.activation_stack_top() == floor {
        return handoff.exit(mutator.to_host(Ok(value)));
    }
    let caller = mutator
        .heap
        .top_activation()
        .expect("internal: an activation above the run's floor has a caller");
    resume_caller(mutator, caller, value, handoff)
}

/// The popped activation returns to a sender suspended into its frame
/// (`Heap::suspend_activations`): the sender is resumed onto the stack,
/// and the continuation the popped frame carried inside the wrapper is
/// applied as any popped one is, so that from here on everything proceeds
/// as if the sender had been on the stack all along -- the caller a value
/// is delivered to, the activation a continuation pushes above, the
/// instruction `reexecute` runs again. A step in progress forgets the
/// popped frame before the sender is resumed, which may take its offset
/// (`breakpoint::returning_to_suspended`).
#[cold]
#[inline(never)]
fn return_to_suspended<'gc>(
    mutator: &mut Mutator<'gc>,
    suspended: ReturnToSuspended<'gc>,
    counted: bool,
    value: Value<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let ReturnToSuspended { sender, then } = suspended;
    breakpoint::returning_to_suspended(mutator);
    mutator.resume_frame(sender);
    apply_continuation(mutator, then, counted, value, floor, handoff)
}

/// The popped activation returned from a stretch of machine code it
/// withheld an arming in: the arming is made again, for the activation it
/// was made for, which may be the very caller that goes on now, and the
/// popped frame's own continuation is applied as any is.
#[cold]
#[inline(never)]
fn arming_withheld<'gc>(
    mutator: &mut Mutator<'gc>,
    withheld: ArmingWithheld<'gc>,
    counted: bool,
    value: Value<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let ArmingWithheld { code, then } = withheld;
    crate::jit::returned_withholding(mutator, &code);
    apply_continuation(mutator, then, counted, value, floor, handoff)
}

/// Without a JIT no compiled frame stands.
#[cfg(not(ns_jit))]
fn into_standing<'gc>(
    _mutator: &mut Mutator<'gc>,
    _value: Value<'gc>,
    _floor: StackPosition,
    _handoff: &mut Handoff,
) -> Transfer {
    unreachable!("internal: no frame stands without a JIT")
}

/// The popped frame, which an exit rebuilt, returned `value` to the compiled
/// frame that called it, which stood below: that one goes on in its code
/// (`jit::held::returned_into`), and what the stretch it belongs to comes to is
/// the loop's again -- another exit, or the return of the frame the loop
/// entered it at, whose continuation is applied here. That one may be a frame
/// above others that stand in turn: a loop, never a recursion, however many
/// stretches lie below one another.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn into_standing<'gc>(
    mutator: &mut Mutator<'gc>,
    mut value: Value<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    loop {
        let word = mutator.heap.machine_word_of(value);
        match crate::jit::returned_into_standing(mutator, word) {
            Resumption::ReturnedToSend { sender, value } => {
                let value = mutator.heap.machine_value(value);
                return resume_caller(mutator, sender, value, handoff);
            }
            Resumption::Returned { value: word } => {
                mutator
                    .jit
                    .count_returned(|counts| &mut counts.after_standing);
                value = mutator.heap.machine_value(word);
                let popped = mutator.heap.pop_returned();
                let (mut then, counted) = (popped.then, popped.counted);
                if let Continuation::ArmingWithheld(withheld) = then {
                    let ArmingWithheld { code, then: own } = *withheld;
                    crate::jit::returned_withholding(mutator, &code);
                    then = own;
                }
                if !matches!(then, Continuation::IntoStanding) {
                    return apply_continuation(mutator, then, counted, value, floor, handoff);
                }
            }
            resumption @ (Resumption::Interpreted { .. }
            | Resumption::AtARow { .. }
            | Resumption::Pushed { .. }
            | Resumption::Unwinds
            | Resumption::Safepoint { .. }) => {
                return stopped(mutator, resumption, floor, handoff);
            }
        }
    }
}

/// The block of an expression the debugger evaluated returned `value`:
/// the value is recorded as the evaluation's answer and a stop asked for
/// (`debugger::evaluation::returned`), and the loop switches to the frame
/// below at the program counter it stopped at, without delivering
/// anything to it -- it stands at no send -- so that the safepoint the
/// switch takes, before that frame runs another instruction, re-enters
/// the stop the evaluation was asked at. The frame goes on interpreted,
/// as a frame whose instruction runs again does (`reexecute`).
#[cold]
#[inline(never)]
fn evaluated<'gc>(
    mutator: &mut Mutator<'gc>,
    value: Value<'gc>,
    handoff: &mut Handoff,
) -> Transfer {
    let stopped = crate::debugger::evaluation::returned(mutator, value);
    let program_counter = mutator.heap.activation_program_counter(stopped);
    handoff.switch_to(mutator, stopped, program_counter)
}

/// Writes a callee's value into the send `caller` is stopped at, and resumes
/// `caller` after it: in its machine code when an exit above it left it
/// stopped there (`Heap::activation_is_compiled`).
fn resume_caller<'gc>(
    mutator: &mut Mutator<'gc>,
    caller: ActivationReference,
    value: Value<'gc>,
    handoff: &mut Handoff,
) -> Transfer {
    let code = mutator.heap.activation_code(caller);
    let program_counter = mutator.heap.activation_program_counter(caller);
    write_local(
        &mut mutator.heap,
        caller,
        send_destination(&code, program_counter),
        value,
    );
    handoff.resume_in_machine_code = mutator.heap.activation_is_compiled(caller);
    handoff.switch_with_code(mutator, caller, code, program_counter + 1)
}

/// Where the loop goes on once machine code ran (`machine_code_switch`):
/// the frame to run, the frame to take a safepoint at, or nowhere, the
/// run being over.
enum Switched {
    Run(FrameRegisters),
    /// At a loop's head where machine code's poll left, and otherwise at a
    /// frame returned to while a safepoint is requested, which is taken
    /// before the frame runs on: a switch is a safepoint.
    Safepoint {
        running: FrameRegisters,
        at_loop_head: bool,
    },
    Exited,
}

/// The loop goes on in `running`, a frame switched to, once it has taken the
/// safepoint a request asks for.
fn safepoint_or_run(mutator: &Mutator<'_>, running: FrameRegisters) -> Switched {
    if mutator.heap.real_safepoint_requested() {
        Switched::Safepoint {
            running,
            at_loop_head: false,
        }
    } else {
        Switched::Run(running)
    }
}

/// The loop's way into machine code at a switch to `activation`, which runs
/// `code` from `program_counter`, as it `arrives` there: a push -- the JIT
/// counts the body's entry and runs its machine code, if any (`jit::entered`)
/// -- a frame returned to that stopped in machine code (`jit::resumed`), or
/// an interpreted backward jump to the loop's head (`jit::at_back_edge`),
/// which goes on interpreted there when the body has no machine code to
/// switch to. When the machine code returns the frame it was entered at, the
/// frame is popped here by what was taken of it before the entry
/// (`Heap::pop_returned`) and its continuation applied
/// (`apply_continuation`), and the frame that switches to, if it is one
/// machine code takes again, is entered in turn: a loop, never a recursion,
/// however many frames an exit materialized. Out of line, so that a switch to
/// a frame without machine code pays only the tests before the call.
#[cold]
#[inline(never)]
fn machine_code_switch<'gc>(
    mutator: &mut Mutator<'gc>,
    handoff: &mut Handoff,
    floor: StackPosition,
    mut activation: ActivationReference,
    mut code: Rc<CompiledCode>,
    mut program_counter: usize,
    mut arrives: Arrival,
) -> Switched {
    loop {
        let register_base = mutator.heap.walked_register_base(activation);
        let Ok(arrived_at) = u32::try_from(program_counter) else {
            unreachable!("internal: a program counter fits 32 bits");
        };
        let resumption = match arrives {
            Arrival::Pushed => crate::jit::entered(mutator, activation, &code, register_base),
            Arrival::ReturnedTo => {
                crate::jit::resumed(mutator, activation, &code, register_base, arrived_at)
            }
            Arrival::BackEdge => {
                match crate::jit::at_back_edge(
                    mutator,
                    activation,
                    &code,
                    register_base,
                    arrived_at,
                    floor,
                ) {
                    Some(resumption) => resumption,
                    None => Resumption::Interpreted {
                        activation,
                        program_counter: arrived_at,
                    },
                }
            }
            Arrival::Standing => crate::jit::frames_go_on(mutator),
        };
        let transfer = match resumption {
            Resumption::Interpreted {
                activation,
                program_counter,
            } => {
                return Switched::Run(FrameRegisters::of_activation(
                    mutator,
                    activation,
                    program_counter as usize,
                ));
            }
            Resumption::Safepoint {
                activation,
                program_counter,
            } => {
                return Switched::Safepoint {
                    running: FrameRegisters::of_standing(
                        mutator,
                        activation,
                        program_counter as usize,
                    ),
                    at_loop_head: true,
                };
            }
            Resumption::Pushed {
                activation,
                counts_entry: true,
            } => handoff.switch_to(mutator, activation, 0),
            // A callee that is not counted runs interpreted, but it was pushed
            // like any other: a debugger's stop is due before its first
            // instruction, not after it ran.
            Resumption::Pushed {
                activation,
                counts_entry: false,
            } => {
                return safepoint_or_run(
                    mutator,
                    FrameRegisters::of_activation(mutator, activation, 0),
                );
            }
            Resumption::AtARow {
                activation,
                program_counter,
            } => run_a_row(mutator, (activation, program_counter), floor, handoff),
            Resumption::Unwinds => unwind_of_a_row(mutator, floor, handoff),
            Resumption::Returned { value } => {
                mutator.jit.count_returned(|counts| match arrives {
                    Arrival::Pushed => &mut counts.at_a_push,
                    Arrival::ReturnedTo => &mut counts.after_a_send,
                    Arrival::BackEdge => &mut counts.at_a_loop_head,
                    Arrival::Standing => &mut counts.after_standing,
                });
                let value = mutator.heap.machine_value(value);
                let popped = mutator.heap.pop_returned();
                let (then, counted) = (popped.then, popped.counted);
                apply_continuation(mutator, then, counted, value, floor, handoff)
            }
            // The send of a frame that is the interpreter's -- its own, or
            // one that left its code at the return --, whose callee's frame
            // no one pushed, so that none is popped.
            Resumption::ReturnedToSend { sender, value } => {
                let value = mutator.heap.machine_value(value);
                resume_caller(mutator, sender, value, handoff)
            }
        };
        match transfer {
            Transfer::Switched => {
                activation = handoff.activation;
                code = handoff
                    .code
                    .take()
                    .expect("internal: a switch names its code");
                program_counter = handoff.program_counter;
                let resume = std::mem::take(&mut handoff.resume_in_machine_code);
                arrives = if resume {
                    Arrival::ReturnedTo
                } else {
                    Arrival::Pushed
                };
                // A switch is a safepoint: one requested meanwhile is
                // taken before machine code runs again. A push is counted
                // all the same where a stress mode alone holds the request, as
                // the loop's own switch counts it, or a callee every call of
                // machine code pushes from here would never be compiled.
                let requested = if resume {
                    mutator.heap.safepoint_requested()
                } else {
                    mutator.heap.real_safepoint_requested()
                };
                if requested || !(resume || (program_counter == 0 && code.jit.push_is_armed())) {
                    // Interpreted from here, even the frame that stopped
                    // in machine code: its bit goes.
                    if resume {
                        #[cfg(all(test, ns_jit))]
                        crate::jit::inlining_tests::record_left_interpreted(
                            mutator,
                            activation,
                            program_counter,
                        );
                        mutator.heap.clear_compiled(activation);
                    }
                    let running = FrameRegisters {
                        activation,
                        code,
                        program_counter,
                        feedback_base: handoff.feedback_base,
                        register_base: mutator.heap.activation_register_base(activation),
                    };
                    return safepoint_or_run(mutator, running);
                }
            }
            Transfer::Exited => return Switched::Exited,
            // Frames that stood below the one that returned went on, and an
            // exit left them again.
            Transfer::Stopped | Transfer::StoppedAtPush | Transfer::StoppedAtSafepoint => {
                let frame = FrameRegisters::of_standing(
                    mutator,
                    handoff.activation,
                    handoff.program_counter,
                );
                handoff.code = None;
                return match transfer {
                    Transfer::StoppedAtSafepoint => Switched::Safepoint {
                        running: frame,
                        at_loop_head: true,
                    },
                    Transfer::StoppedAtPush => safepoint_or_run(mutator, frame),
                    _ => Switched::Run(frame),
                };
            }
            Transfer::Next => {
                unreachable!("internal: a return switches or exits")
            }
        }
    }
}

/// The instruction the popped activation's caller is stopped at, run again
/// rather than resumed after: it met a future that was not resolved, and
/// the future's `resolve` has now resolved it (`Continuation::Reexecute`).
/// It wrote nothing before it forced the future, so running it again is
/// running it once. A host's send has no instruction to run again; a
/// future it passes in straight to a leaf ends the run. Only the
/// interpreter forces a future this way, so the caller runs the
/// instruction again interpreted, as it met the future. A breakpoint at
/// the instruction lets it past again, since it went past it once
/// (`interpreter::breakpoint::reexecuting`).
fn reexecute<'gc>(
    mutator: &mut Mutator<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    if mutator.heap.activation_stack_top() == floor {
        let error = crate::interpreter::future::host_passed_a_future();
        return handoff.exit(mutator.to_host(Err(error)));
    }
    let caller = mutator
        .heap
        .top_activation()
        .expect("internal: an activation above the run's floor has a caller");
    let program_counter = mutator.heap.activation_program_counter(caller);
    breakpoint::reexecuting(mutator, caller, program_counter);
    handoff.switch_to(mutator, caller, program_counter)
}

// The instructions of a compiled `new` (`docs/design/object-model.md`,
// "Instantiation"): the factory's allocation and its initializer, and an
// initializer's checks and invocations. Out of line, each a call the arm
// makes and nothing more; the three that may run a body go through `send`,
// so that what they decide is pushed, and its value delivered to
// `destination`, as a send's is.

/// `AllocateInstance`: a fresh instance of the factory's receiver.
#[inline(never)]
fn allocate_instance_into<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    register_base: RegisterBase,
    destination: u16,
) -> Result<(), Signal<'gc>> {
    let receiver = mutator.heap.activation_receiver(activation);
    let instance = mutator.allocate_instance(receiver)?;
    mutator
        .heap
        .set_register(register_base, destination, instance);
    Ok(())
}

/// `CompleteInstance`: the instance in `instance` is no longer under
/// construction. A register holding no object -- only a crafted body puts
/// one there -- completes nothing.
#[inline(never)]
fn complete_instance(mutator: &mut Mutator<'_>, register_base: RegisterBase, instance: u16) {
    if let Some(object) = mutator.heap.register(register_base, instance).as_object() {
        mutator.heap.complete_instance(object);
    }
}

/// `InitializeInstance`: the receiver's initializer on the instance in
/// `instance`, with the running body's own arguments, registers
/// `0..argument_count`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn initialize_instance<Mode: RunMode>(
    mutator: &mut Mutator<'_>,
    sender: Sender,
    program_counter: usize,
    argument_count: u16,
    instance: u16,
    call_site: CallSite,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let instance = mutator.heap.register(sender.register_base, instance);
    invoke::<Mode>(
        mutator,
        sender,
        program_counter,
        ArgumentSlots::new(sender.register_base, 0, argument_count),
        // The factory's own arguments, below its header: the initializer
        // lands above the factory's window.
        None,
        floor,
        handoff,
        |mutator, arguments| {
            let slot = FeedbackSlot::of_activation(&mutator.heap, sender.activation, call_site);
            let receiver = mutator.heap.activation_receiver(sender.activation);
            mutator.initialize_instance(receiver, instance, arguments.len(), slot)
        },
    )
}

/// `InitializeSuperclass`: the superclass's initializer on `self`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn initialize_superclass<Mode: RunMode>(
    mutator: &mut Mutator<'_>,
    sender: Sender,
    program_counter: usize,
    steps: u16,
    selector: Symbol,
    argument_base: u16,
    argument_sources: &[u16],
    call_site: CallSite,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let window = ArgumentSlots::new(
        sender.register_base,
        argument_window(
            mutator,
            sender.register_base,
            argument_base,
            argument_sources,
        ),
        argument_count(argument_sources),
    );
    invoke::<Mode>(
        mutator,
        sender,
        program_counter,
        window,
        Some(argument_base),
        floor,
        handoff,
        |mutator, arguments| {
            let slot = FeedbackSlot::of_activation(&mutator.heap, sender.activation, call_site);
            mutator.decide_superclass_initializer_cached(
                mutator
                    .heap
                    .activation_receiver_and_current_class(sender.activation),
                steps,
                selector,
                arguments.len(),
                slot,
            )
        },
    )
}

/// `InitializeAppliedLevel`: an applied level's own part on `self`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn initialize_applied_level<Mode: RunMode>(
    mutator: &mut Mutator<'_>,
    sender: Sender,
    program_counter: usize,
    steps: u16,
    argument_base: u16,
    argument_sources: &[u16],
    call_site: CallSite,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let window = ArgumentSlots::new(
        sender.register_base,
        argument_window(
            mutator,
            sender.register_base,
            argument_base,
            argument_sources,
        ),
        argument_count(argument_sources),
    );
    invoke::<Mode>(
        mutator,
        sender,
        program_counter,
        window,
        Some(argument_base),
        floor,
        handoff,
        |mutator, arguments| {
            let slot = FeedbackSlot::of_activation(&mutator.heap, sender.activation, call_site);
            mutator.decide_applied_level_initializer_cached(
                mutator
                    .heap
                    .activation_receiver_and_current_class(sender.activation),
                steps,
                arguments.len(),
                slot,
            )
        },
    )
}

// The arms of §6.3.2's simultaneous slot clauses -- `InitializeSlot`'s
// refusal branch and the four instructions only such a clause emits -- run
// out of line, each arm a single call that passes no more than an unwind
// does: inlined into `vm::run` they grew the loop every instruction runs
// through. They are not marked `#[cold]`, which measured slower still on
// the sending benchmarks (`docs/design/execution.md`, "What simultaneous
// slots cost").

/// `InitializeSlot` refused a value's slot: if the value is a future, what
/// it stands for belongs there, stored and checked again when the future
/// is resolved, or forced first and the instruction run again
/// (`future::value_for_a_value_slot`).
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "the run loop's effect functions take the instruction's operands as they are, so a hit builds no argument struct"
)]
fn initialize_slot_refused<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    source: u16,
    own_index: u32,
    signal: Signal<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    // A receiver that no longer has the slot is refused whatever the
    // value -- `signal` is that refusal, built once -- and only a refusal
    // of the value itself can be about a future.
    let receiver = mutator.heap.activation_receiver(activation);
    if !receiver_keeps_entered_level(mutator, activation, receiver) {
        return raise(mutator, program_counter, signal, floor, handoff);
    }
    let value = read_local(&mutator.heap, activation, source);
    match value_for_a_value_slot(mutator, value) {
        None => raise(mutator, program_counter, signal, floor, handoff),
        Some(Resolution::Value(resolved)) => {
            match store_initial_value(mutator, activation, own_index, resolved) {
                Ok(()) => Transfer::Next,
                Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
            }
        }
        Some(Resolution::Force(step)) => {
            force_and_reexecute(mutator, activation, program_counter, step, floor, handoff)
        }
    }
}

/// The four instructions only a simultaneous slot clause emits, in their
/// narrow form; the slot, one word, carries their operands. Their wide
/// forms call the same functions from `run_wide`. And a slot a breakpoint
/// patched, whose decision is `interpreter::breakpoint`'s: it shares the
/// run loop's arm and this call so that it costs the loop no arm of its
/// own.
#[inline(never)]
fn simultaneous_clause_instruction<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    slot: CompactInstruction,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> OutOfLine {
    let transfer = match slot {
        // A crafted image can put anything in `closure`'s register (an
        // image must never panic, `CLAUDE.md`, "An image is untrusted
        // input"), so an operand that is not a closure is an ordinary error,
        // not the `unreachable!` a compiler-emitted `MakeFuture` -- whose
        // operand is always the block `MakeClosure` just made -- would
        // never trigger.
        CompactInstruction::MakeFuture {
            destination,
            closure,
        } => make_future(
            mutator,
            activation,
            program_counter,
            u16::from(destination),
            u16::from(closure),
            floor,
            handoff,
        ),
        CompactInstruction::ResolveFuture {
            destination,
            source,
        } => resolve_future::<Mode>(
            mutator,
            activation,
            program_counter,
            u16::from(destination),
            u16::from(source),
            floor,
            handoff,
        ),
        CompactInstruction::LoadOwnSlot {
            destination,
            own_index,
        } => load_own_slot_into(
            mutator,
            activation,
            program_counter,
            u16::from(destination),
            own_index,
            floor,
            handoff,
        ),
        CompactInstruction::InitializeSlotProvisionally { source, own_index } => {
            initialize_slot_provisionally::<Mode>(
                mutator,
                activation,
                program_counter,
                u16::from(source),
                own_index,
                floor,
                handoff,
            )
        }
        CompactInstruction::Breakpoint => {
            return match breakpoint::reached(mutator, activation, program_counter) {
                BreakpointDecision::Execute(original) => OutOfLine::Execute(original),
                BreakpointDecision::Stop => OutOfLine::Stop,
            };
        }
        _ => unreachable!("internal: only a simultaneous clause's instructions come here"),
    };
    OutOfLine::Transfer(transfer)
}

/// What `simultaneous_clause_instruction` answers the run loop.
enum OutOfLine {
    /// Where control goes after a simultaneous clause's instruction.
    Transfer(Transfer),
    /// A breakpoint's slot goes past: its original, which the loop runs
    /// through its ordinary arm.
    Execute(CompactInstruction),
    /// A breakpoint's slot stops: the loop leaves for the safepoint, the
    /// frame standing at the slot.
    Stop,
}

/// `MakeFuture`: a new unresolved future of the closure in `closure`.
fn make_future<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    destination: u16,
    closure: u16,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    match make_future_into(mutator, activation, destination, closure) {
        Ok(()) => Transfer::Next,
        Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
    }
}

/// `MakeFuture`'s effect: the future of the closure in `closure` into
/// `destination`, or the error of an operand that is no closure, before
/// anything is written.
fn make_future_into<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    destination: u16,
    closure: u16,
) -> Result<(), Signal<'gc>> {
    let operand = read_local(&mutator.heap, activation, closure);
    let future = future_of(mutator, operand)?;
    write_local(&mut mutator.heap, activation, destination, future);
    Ok(())
}

/// The future `MakeFuture` makes of its operand, or the error of one that
/// is no closure: shared with machine code's generic leaf (`jit::leaves`),
/// which makes a future the inline bump does not.
pub(crate) fn future_of<'gc>(
    mutator: &mut Mutator<'gc>,
    operand: Value<'gc>,
) -> Result<Value<'gc>, Signal<'gc>> {
    match operand.as_object() {
        Some(object) if mutator.heap.is_closure(object) => {
            Ok(Value::object(mutator.new_future(object)))
        }
        _ => Err(not_a_closure(operand)),
    }
}

/// `ResolveFuture`: the value `source` holds, seen through a future:
/// itself when it is none, a resolved future's value, and for any other
/// future what its `resolve` answers -- the push of that method, above the
/// frame's window, delivers its value to `destination` as a send's callee
/// does (`Mutator::forcing`, `send_destination`), or signals the error of
/// a future being computed or malformed.
fn resolve_future<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    destination: u16,
    source: u16,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let value = read_local(&mutator.heap, activation, source);
    let Some(future) = mutator.as_future(value) else {
        write_local(&mut mutator.heap, activation, destination, value);
        return Transfer::Next;
    };
    let register_base = mutator.heap.activation_register_base(activation);
    invoke::<Mode>(
        mutator,
        Sender {
            activation,
            register_base,
            destination,
            inlinable: false,
        },
        program_counter,
        ArgumentSlots::new(register_base, 0, 0),
        None,
        floor,
        handoff,
        |mutator, _| Ok(mutator.forcing(future)),
    )
}

/// `LoadOwnSlot`: `self`'s field at the slot base plus `own_index`.
fn load_own_slot_into<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    destination: u16,
    own_index: u32,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    match load_own_slot(mutator, activation, own_index) {
        Ok(value) => {
            write_local(&mut mutator.heap, activation, destination, value);
            Transfer::Next
        }
        Err(signal) => raise(mutator, program_counter, signal, floor, handoff),
    }
}

/// `InitializeSlotProvisionally`: `InitializeSlot` without §3.1.1's check,
/// and, in a checked evaluation, with `InitializeSlot`'s check of its
/// receiver (`checked::allows_own_slot_store`).
fn initialize_slot_provisionally<'gc, Mode: RunMode>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    source: u16,
    own_index: u32,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    if Mode::CHECKED
        && let Err(signal) = checked::allows_own_slot_store(mutator, activation)
    {
        return raise(mutator, program_counter, signal, floor, handoff);
    }
    if let Err(signal) = check_own_slots(mutator, activation) {
        return raise(mutator, program_counter, signal, floor, handoff);
    }
    let value = read_local(&mutator.heap, activation, source);
    let receiver = mutator.heap.activation_receiver(activation);
    let base = mutator.heap.activation_slot_base(activation);
    store_instance_field(
        &mut mutator.heap,
        receiver,
        base + own_index as usize,
        value,
    );
    Transfer::Next
}

/// `InitializeSlot` met a future that is not resolved: store where it
/// stands, push the future's `resolve`, and switch to it;
/// `Continuation::Reexecute` brings the loop back to this same instruction
/// once the future is resolved (`reexecute`). One of the instructions
/// whose `program_counter` must be stored before it hands control
/// elsewhere (`run`'s doc comment).
#[inline(never)]
fn force_and_reexecute<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    program_counter: usize,
    step: Step<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    mutator
        .heap
        .activation_set_program_counter(activation, program_counter);
    match mutator.push_step(step, Arguments::NONE, Some(activation), false) {
        Ok(callee) => handoff.switch_to(mutator, callee, 0),
        Err(signal) => unwind(mutator, signal, floor, handoff),
    }
}

/// An error the instruction at `program_counter` of the running activation
/// raised, unwound with its index stored first (`run`'s doc comment). The
/// running activation is the handoff's, which names it from the stretch's
/// start and every switch on, and the index goes through the handoff too,
/// so that a raising arm adds to the loop one store and a call with
/// `unwind`'s own arguments. Passed as two more arguments to a cold
/// function, the activation and the index measured nine of the 24
/// programs 0.6-2.4% slower, builds separated; this way none is.
#[inline(always)]
fn raise<'gc>(
    mutator: &mut Mutator<'gc>,
    program_counter: usize,
    signal: Signal<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    handoff.program_counter = program_counter;
    raise_from_handoff(mutator, signal, floor, handoff)
}

/// `raise`'s store and unwind, out of line.
#[inline(never)]
fn raise_from_handoff<'gc>(
    mutator: &mut Mutator<'gc>,
    signal: Signal<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    mutator
        .heap
        .activation_set_program_counter(handoff.activation, handoff.program_counter);
    unwind(mutator, signal, floor, handoff)
}

/// A signal leaving the running activation, handed to the one unwinder
/// (`interpreter::unwind`), whose outcome the loop only carries out: the
/// target returns its value, a block the unwind runs on its way -- or the
/// `signal` an error became -- is pushed and switched to, or the run ends.
/// Deciding which is `interpreter/`'s, so a JIT reaches the same unwinding
/// (`docs/design/execution.md`, "Unwinding").
///
/// A block's push the depth limit refuses raises a signal that is unwound in
/// turn, hence the loop rather than a recursion. It ends: the unwinder marks
/// each block run before answering it, so no block is answered twice and
/// every refusal leaves one pending block fewer on the stack.
fn unwind<'gc>(
    mutator: &mut Mutator<'gc>,
    mut signal: Signal<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    loop {
        let next = match crate::interpreter::unwind::unwind_signal(mutator, signal, floor) {
            UnwindOutcome::Returned { target, value } => {
                return finish(mutator, target, value, floor, handoff);
            }
            UnwindOutcome::Arrived { above, value } => {
                return arrived(mutator, above, value, floor, handoff);
            }
            // Where the target starts again is the unwinder's to decide, and
            // it stored it; the loop resumes the target there. A frame an
            // evaluation's error left stopped is resumed where it stopped,
            // the safepoint it asked for taken first.
            UnwindOutcome::Restarted { target }
            | UnwindOutcome::EvaluationEnded { stopped: target } => {
                let program_counter = mutator.heap.activation_program_counter(target);
                return handoff.switch_to(mutator, target, program_counter);
            }
            UnwindOutcome::Signalling(next) => next,
            UnwindOutcome::RunBlock { block, then } => {
                match mutator.start_unwind_block(block, then) {
                    Ok(next) => next,
                    Err(refused) => {
                        signal = refused;
                        continue;
                    }
                }
            }
            UnwindOutcome::Exit(result) => return handoff.exit(mutator.to_host(result)),
        };
        return handoff.switch_to(mutator, next, 0);
    }
}

/// An unwind popped the frame it ends in where that one stood: `value` goes to
/// the frame `above` names, now on top, as `finish` hands on a popped frame's.
#[cold]
#[inline(never)]
fn arrived<'gc>(
    mutator: &mut Mutator<'gc>,
    above: ArrivedAbove,
    value: Value<'gc>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    match above {
        ArrivedAbove::Standing => into_standing(mutator, value, floor, handoff),
        ArrivedAbove::Interpreted => {
            let caller = mutator
                .heap
                .top_activation()
                .expect("internal: a compiled frame that stood was called by another");
            resume_caller(mutator, caller, value, handoff)
        }
    }
}

/// Runs the mirror send at `program_counter` of `activation`, which machine code
/// left at for the loop to run its row (`MachineCall::ByTheLoop`), and goes on
/// behind it, or at its failure block, in the frame's machine code: an exit's
/// frame would run interpreted to its end. The switch there is a safepoint: a
/// collection the row asked for runs first, and the frame then goes on
/// interpreted, as every caller does that a safepoint stops behind its send.
#[cold]
#[inline(never)]
fn run_a_row(
    mutator: &mut Mutator<'_>,
    (activation, program_counter): (ActivationReference, u32),
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    let program_counter = program_counter as usize;
    let code = mutator.heap.activation_code(activation);
    let Instruction::SendMirror {
        primitive,
        mirror_register,
        subject_register,
        argument_base,
        argument_sources,
        destination,
        failure,
    } = code.instruction(program_counter)
    else {
        unreachable!("internal: a row is run at a mirror send");
    };
    let register_base = mutator.heap.walked_register_base(activation);
    let next = match send_mirror::<Plain>(
        mutator,
        activation,
        register_base,
        program_counter,
        primitive,
        mirror_register,
        subject_register,
        argument_base,
        &argument_sources,
        destination,
        floor,
        handoff,
    ) {
        Some(Transfer::Next) => program_counter + 1,
        Some(transfer) => return transfer,
        None => failure as usize,
    };
    handoff.resume_in_machine_code = mutator.heap.activation_is_compiled(activation);
    handoff.switch_with_code(mutator, activation, code, next)
}

/// The unwind a row ended in that machine code called, its frames standing
/// (`jit::operations`): carried on as the interpreter's row's.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn unwind_of_a_row(
    mutator: &mut Mutator<'_>,
    floor: StackPosition,
    handoff: &mut Handoff,
) -> Transfer {
    use crate::interpreter::mirror::RowUnwind;

    let signal = match crate::jit::take_unwind(mutator) {
        RowUnwind::Return(target, value) => {
            if let Some(above) = mutator.uncover_for_unwind(Some(target), true) {
                return arrived(mutator, above, value, floor, handoff);
            }
            Signal::Return(target, value)
        }
        RowUnwind::Restart(target) => {
            mutator.uncover_for_unwind(Some(target), false);
            Signal::Restart(target)
        }
        RowUnwind::Terminate(error) => {
            mutator.uncover_for_unwind(None, false);
            Signal::Terminate(error)
        }
    };
    unwind(mutator, signal, floor, handoff)
}

/// Without a JIT no machine code calls a row.
#[cfg(not(ns_jit))]
fn unwind_of_a_row(
    _mutator: &mut Mutator<'_>,
    _floor: StackPosition,
    _handoff: &mut Handoff,
) -> Transfer {
    unreachable!("internal: no row is called without a JIT")
}

/// The register a send writes its value to: where a callee's value goes when
/// the loop resumes the caller.
fn send_destination(code: &CompiledCode, program_counter: usize) -> u16 {
    send_destination_in(code, code.slot(program_counter), program_counter)
}

/// The register the send in `slot`, at `program_counter`, writes its value
/// to.
#[inline(always)]
fn send_destination_in(
    code: &CompiledCode,
    slot: CompactInstruction,
    program_counter: usize,
) -> u16 {
    match slot {
        CompactInstruction::SendPublic0 { destination, .. }
        | CompactInstruction::SendPublic1 { destination, .. }
        | CompactInstruction::SendPublic2 { destination, .. }
        | CompactInstruction::SendInlinable0 { destination, .. }
        | CompactInstruction::SendInlinable1 { destination, .. }
        | CompactInstruction::SendInlinable2 { destination, .. }
        | CompactInstruction::SendLexical0 { destination, .. }
        | CompactInstruction::SendLexical1 { destination, .. }
        | CompactInstruction::SendLexical2 { destination, .. }
        | CompactInstruction::SendSuper0 { destination, .. }
        | CompactInstruction::SendSuper1 { destination, .. }
        | CompactInstruction::SendSuper2 { destination, .. }
        // A leaf that activates a block (`value:`, `do:`) resumes its
        // caller here.
        | CompactInstruction::SendMirror { destination, .. }
        // A factory's or an initializer's initializer returns here, and
        // the `resolve` of a future `ResolveFuture` met.
        | CompactInstruction::ResolveFuture { destination, .. }
        | CompactInstruction::InitializeInstance { destination, .. }
        | CompactInstruction::InitializeSuperclass { destination, .. }
        | CompactInstruction::InitializeAppliedLevel { destination, .. } => u16::from(destination),
        CompactInstruction::SendPublicWide { site }
        | CompactInstruction::SendInlinableWide { site }
        | CompactInstruction::SendLexicalWide { site }
        | CompactInstruction::SendSuperWide { site } => {
            code.body()
                .send_site(site as usize)
                .wide()
                .expect(WIDE_SEND)
                .destination()
        }
        CompactInstruction::Wide { index } => match code.body().wide(index as usize) {
            Instruction::SendMirror { destination, .. }
            | Instruction::ResolveFuture { destination, .. }
            | Instruction::InitializeInstance { destination, .. }
            | Instruction::InitializeSuperclass { destination, .. }
            | Instruction::InitializeAppliedLevel { destination, .. } => *destination,
            other => unreachable!(
                "internal: a caller resumed at an instruction that is not a send: {other:?}"
            ),
        },
        other => destination_behind(code, other, program_counter),
    }
}

/// The destination of a send a caller resumes at whose slot holds no send:
/// a breakpoint replaced it, and the destination is the original's. Taken
/// in the match's fallback arm, out of line, so that the breakpoint adds no
/// arm to the match a resumption runs: one more arm turned its bit test
/// into a jump table.
#[cold]
#[inline(never)]
fn destination_behind(
    code: &CompiledCode,
    slot: CompactInstruction,
    program_counter: usize,
) -> u16 {
    match slot {
        CompactInstruction::Breakpoint => {
            send_destination_in(code, code.original(program_counter), program_counter)
        }
        other => unreachable!(
            "internal: a caller resumed at an instruction that is not a send: {other:?}"
        ),
    }
}

/// Materializes a literal -- including the three deferred error cases,
/// `UnresolvedIdentifier`, `BodyTooLarge` and `Unbuilt`, which raise through
/// `literals.rs`'s own constructors rather than rebuilding the error here:
/// error text lives in `interpreter/`, never in the VM. A literal made once
/// is a fresh object here: the run loop's `LoadLiteral` reads it from its
/// row instead (`load_literal_into`), and only a checked evaluation, or a
/// body the literal table has no room for, makes it afresh.
fn make_value<'gc>(
    mutator: &mut Mutator<'gc>,
    activation: ActivationReference,
    literal: &Literal,
) -> EvaluationResult<'gc> {
    Ok(match literal {
        Literal::Nil => Value::nil(),
        Literal::Boolean(boolean) => Value::boolean(*boolean),
        Literal::SmallInteger(integer) => Value::small_integer(*integer),
        Literal::Float(_) | Literal::String(_) | Literal::Symbol(_) | Literal::LargeInteger(_) => {
            make_literal(mutator, literal)
        }
        Literal::UnresolvedIdentifier(name) => {
            let receiver = mutator.heap.activation_receiver(activation);
            return Err(unresolved_identifier_error(name, receiver));
        }
        Literal::BodyTooLarge(limit) => {
            let receiver = mutator.heap.activation_receiver(activation);
            let kind = mutator.heap.activation_kind(activation);
            return Err(body_too_large_error(kind, receiver, *limit));
        }
        Literal::Unbuilt(unbuilt) => {
            let receiver = mutator.heap.activation_receiver(activation);
            return Err(unbuilt_error(unbuilt, receiver));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bytecode::{CallSite, CodeKind};
    use ns_syntax::Span;

    /// A caller resumed at a send a breakpoint replaced writes the value
    /// where the send would have: the destination is the original's.
    #[test]
    fn a_caller_resumed_at_a_patched_send_takes_the_original_s_destination() {
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![
                Instruction::SendPublic {
                    selector: Symbol::intern("value"),
                    receiver_register: 0,
                    argument_base: 20,
                    argument_sources: vec![],
                    destination: 17,
                    call_site: CallSite { number: 0 },
                },
                Instruction::Return { register: 17 },
            ],
            1,
            40,
            0,
            vec![(0, 0..2)],
            Span::new(0, 10),
        );
        assert_eq!(send_destination(&code, 0), 17);
        code.patch(0);
        assert_eq!(code.slot(0), CompactInstruction::Breakpoint);
        assert_eq!(send_destination(&code, 0), 17);
    }
}
