//! The cut (`docs/design/execution.md`, "Stage 4: closures, non-local
//! return, allocation and the barrier"): a non-local return machine code
//! carries out itself, as Cog's `ceNonLocalReturn` does, when its home
//! lies in the current stretch of compiled frames and no activation with
//! an unwind marker lies between -- and an exit at the `NonLocalReturn`
//! otherwise, so that the interpreter's one unwinder carries the return
//! on (`interpreter::unwind`).
//!
//! The cut stub (`stubs::assemble_cut_stub`) has Rust walk the frames from
//! the innermost down, a step at a time: `cut` takes the block's home as
//! `Mutator::raise_return` takes it, then `cut_frame` finds the caller of
//! one frame after another, its code by the return address the frame keeps
//! (`materialize::return_address_place`) and its place by the callee's
//! (`materialize::caller_of`), as the exit's walk does, until it reaches
//! the home. Nothing is changed before the home is found: every answer of
//! `EXIT` leaves the frames as machine code left them. Once it is found,
//! every frame above it and the home itself are popped as their returns
//! pop them -- a reified one divorced, each one's count taken off the depth
//! count -- and machine code resumes at the home's own return address with
//! the value, as though the home had returned it.
//!
//! The cut runs no Newspeak code, never collects, never pushes, and reads
//! and pops only the compiled frames of the current stretch: the one
//! routine that reads and pops activations other than the one it runs in,
//! which no leaf may.

use crate::bytecode::CodeKind;
use crate::heap::Heap;
use crate::heap::walk::{PhysicalFrame, StackPosition};
use crate::interpreter::Mutator;

use super::Installed;
use super::materialize::{caller_of, divorce_machine_frame, return_address_place};
use super::stubs::BlockWord;

/// What `cut` and `cut_frame` answer when the cut cannot carry the return
/// out exactly: no frame changed, the template exits at the
/// `NonLocalReturn` (`stubs::ExitKind::Reexecute`), and the interpreter's
/// `non_local_return` raises it.
pub(crate) const EXIT: u8 = 0;

/// What `cut` and `cut_frame` answer while the home is still to be found:
/// the stub asks for the next step.
pub(crate) const CONTINUE: u8 = 1;

/// Where machine code resumes once the cut popped the home: the home's own
/// return address -- after the call of the send that called it, in its
/// caller's code, or in the entry or the call stub for the frame the
/// stretch began at -- and the frame register as the home's caller left it for
/// the home, at the home's register 0, from which the code after the call
/// takes the send's argument base off again.
pub(crate) struct CutAnswer {
    pub(crate) resume_address: u64,
    pub(crate) frame_register: u64,
}

/// A frame the walk passed, or the home: the frame by its header, its
/// body, and the program counter it stopped at -- the `NonLocalReturn` for
/// the innermost, a send for every other.
struct PassedFrame {
    header: PhysicalFrame,
    installed: Installed,
    program_counter: u32,
}

/// The cut's walk while the stub has it step, from `cut` to
/// the `cut_frame` that answers. Rust's alone; machine code never reads it.
#[derive(Default)]
pub(crate) struct CutWalk {
    /// Where register 0 of the frame the walk stands at lies, the last of
    /// `passed`, whose return address the next step reads.
    current: Option<StackPosition>,
    /// Every frame above the home passed so far, innermost first, and once the
    /// walk is through, the home where it is a compiled frame.
    passed: Vec<PassedFrame>,
    /// The frame of the home's activation, set where the walk is set out.
    home: PhysicalFrame,
    /// The stretch's entry frame, which the run loop pushed or resumed --
    /// or, for a stretch an interpreter's send began, that send's sender:
    /// its register 0's position, and the frame.
    entry_base: StackPosition,
    entry: PhysicalFrame,
    /// The value the `^` returns, as a frame register holds it.
    value: u64,
    /// The outermost frame the walk stepped to that is to leave its code once
    /// its callee returns, which its record names (`jit::leaving`).
    leaving: Option<StackPosition>,
    /// How often the return addresses' table had been asked before the
    /// walk (`JitState::return_lookups`).
    #[cfg(test)]
    lookups_before: u64,
}

impl CutWalk {
    /// Forgets the walk, keeping the room of its list.
    fn reset(&mut self) {
        self.current = None;
        self.passed.clear();
        self.leaving = None;
    }
}

/// `Leaf::Cut`: the start of the cut of the `NonLocalReturn` at
/// `arguments[1]`, the program counter, of the block whose register 0
/// machine code holds at `arguments[0]` and whose body `arguments[2]`, an
/// address inside it, names. The closure the block runs and the value it
/// returns are handed over in the machine words. Takes the home as
/// `raise_return` does, from the closure: `EXIT` for a body
/// that is no block's -- an initializer's or a clause's `^` from an
/// inlined block, which the interpreter returns from the activation
/// itself -- for a block that is the stretch's entry frame, whose home
/// lies below the stretch, and for a home that is not running, whose
/// `cannotReturn` the interpreter raises, suspended, or below the
/// stretch's entry frame; `CONTINUE` otherwise, the walk set out from the
/// block.
pub(crate) fn cut(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, program_counter, code_address] = arguments;
    mutator.jit.cut.reset();
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let Some(installed) = usize::try_from(code_address)
        .ok()
        .and_then(|address| mutator.jit.body_of(address))
    else {
        unreachable!("internal: the cut is called from an installed body");
    };
    // No inlined scope's `NonLocalReturn` is a template: an inlined
    // block's is a jump to its home's return, and the plan inlines no
    // method that holds one.
    debug_assert!(
        !installed.optimized
            || usize::try_from(code_address)
                .ok()
                .and_then(|address| mutator.jit.inlined_at(address))
                .is_none_or(|inlined| !inlined.inlines()),
        "internal: the cut is called from no inlined scope"
    );
    let code = &installed.code;
    if code.kind != CodeKind::Block {
        return u64::from(EXIT);
    }
    // The markers the walk below exits at are its frames'; only a method
    // of the kernel's `Closure` carries one (`compiler::unwind_marker`).
    debug_assert!(
        code.unwind_marker.is_none(),
        "internal: no block's body carries an unwind marker"
    );
    let heap = &mutator.heap;
    let Some(register_base) = heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a frame's registers lie in the activation stack");
    };
    let Some(entry) = heap.top_activation() else {
        unreachable!("internal: machine code runs above its entry's frame");
    };
    let entry_base = Heap::register_base_position(heap.activation_register_base(entry));
    let entry = Heap::physical_frame_of(entry);
    if register_base == entry_base {
        return u64::from(EXIT);
    }
    let closure = mutator
        .heap
        .machine_leaf_operand(0)
        .as_object()
        .filter(|object| heap.is_closure(*object));
    let Some(home) = closure.and_then(|closure| heap.closure_home(closure)) else {
        return u64::from(EXIT);
    };
    if !heap.frame_is_running(home) {
        return u64::from(EXIT);
    }
    let Some(home) = heap.married_physical_frame(home) else {
        return u64::from(EXIT);
    };
    if entry.is_above(home) {
        return u64::from(EXIT);
    }
    let value = heap.machine_word_of(heap.machine_leaf_operand(1));
    let header = register_base.header(code.argument_count);
    #[cfg(test)]
    let lookups_before = mutator.jit.return_lookups.get();
    let walk = &mut mutator.jit.cut;
    #[cfg(test)]
    {
        walk.lookups_before = lookups_before;
    }
    walk.home = home;
    walk.entry_base = entry_base;
    walk.entry = entry;
    walk.value = value;
    walk.passed.push(PassedFrame {
        header,
        installed,
        program_counter,
    });
    walk.current = Some(register_base);
    u64::from(CONTINUE)
}

/// `Leaf::CutFrame`: one step of the walk `cut` set out on: the return
/// address of the frame the walk stands at names its caller and the
/// send it is stopped at (`JitState::return_call`), from which the
/// caller's frame is found (`materialize::caller_of`). A caller that is the
/// home and catches a return -- a method's activation, or a superclass
/// clause's -- is where the walk ends: the cut reads the home's own return
/// address, pops every frame above it and the home, and answers it
/// (`CutAnswer`).
/// `EXIT` for a home that catches none -- an initializer's, whose `^`
/// escapes -- for a return address into a stub,
/// whose caller is the interpreter's, for the entry's frame reached
/// without finding the home, and for a caller whose code carries an unwind
/// marker -- `ensure:`, `ifCurtailed:`, `on:do:` -- whose pending block or
/// handler the interpreter's unwinder decides; `CONTINUE` for any other
/// caller, which the walk passes.
pub(crate) fn cut_frame(mutator: &mut Mutator<'_>) -> u64 {
    let walk = &mut mutator.jit.cut;
    let (Some(current_base), Some(current)) = (walk.current.take(), walk.passed.last()) else {
        unreachable!("internal: the cut's walk stands at a frame");
    };
    let current = &current.installed.code;
    let current_is_block = current.kind == CodeKind::Block;
    let place = return_address_place(current_base, current.argument_count);
    let mut return_address = mutator.heap.walked_word(place);
    let mut leaving = mutator.jit.leaving_frames_below(mutator.jit.cut.leaving);
    if let Some((original, registers)) = leaving.named_by(return_address) {
        return_address = original;
        mutator.jit.cut.leaving = Some(registers);
    }
    let Some((address, call)) = usize::try_from(return_address)
        .ok()
        .and_then(|address| Some((address, mutator.jit.return_call(address)?)))
    else {
        mutator.jit.cut.reset();
        return u64::from(EXIT);
    };
    let Some(caller) = mutator.jit.returned_into(&call) else {
        unreachable!("internal: a body a compiled frame returns into lives");
    };
    let program_counter = call.program_counter;
    // A caller that called inside an inlined scope stands for several
    // activations, which the exit's walk materializes and the unwinder
    // pops one by one; one that called where a block its code eliminated
    // is live is left to the exit too, which makes the block.
    if caller.optimized && mutator.jit.inlined_in(caller.index, address).is_some() {
        mutator.jit.cut.reset();
        return u64::from(EXIT);
    }
    // A method a method breakpoint names reports its exit by an unwind,
    // which only the interpreter's unwinder makes. Its entry's patch makes
    // its body exit at once, but the stress mode `COMPILE_EARLY` installs such
    // a body all the same, and an on-stack replacement at a loop's head runs it
    // as the stretch's entry frame, the home this walk would return from
    // when its own block returns non-locally.
    if mutator.breakpoints.reports_exits_of(&caller.code) {
        mutator.jit.cut.reset();
        mutator.jit.cut_declined_for_a_method_exit = true;
        return u64::from(EXIT);
    }
    let caller_base = caller_of(current_base, current_is_block, &call);
    let walk = &mut mutator.jit.cut;
    let (home, entry) = (walk.home, walk.entry);
    let at_entry = caller_base == walk.entry_base;
    let caller_frame = if at_entry {
        entry
    } else {
        caller_base.header(caller.code.argument_count)
    };
    if caller_frame == home {
        let catches = if at_entry {
            let Some(entry) = mutator.heap.top_activation() else {
                unreachable!("internal: machine code runs above its entry's frame");
            };
            mutator.catches_return(entry)
        } else {
            caller.method.is_some() || caller.code.kind == CodeKind::SuperclassClause
        };
        if !catches {
            mutator.jit.cut.reset();
            return u64::from(EXIT);
        }
        // One that has an object made while it stood, which neither its code
        // nor the cut ends, is the unwinder's to pop.
        if let Some(outermost) = mutator.jit.cut.leaving
            && (mutator.jit.leaving.from(outermost)).any(|record| !record.objects.is_empty())
        {
            mutator.jit.cut.reset();
            return u64::from(EXIT);
        }
        // Read before the frame that keeps it is popped. Where the home's
        // caller is to leave its code it is the return stub's, which takes
        // the value there as from the home's own return.
        let home_place = return_address_place(caller_base, caller.code.argument_count);
        let answer = CutAnswer {
            resume_address: mutator.heap.walked_word(home_place),
            frame_register: mutator.heap.machine_address_of(caller_base),
        };
        if !at_entry {
            mutator.jit.cut.passed.push(PassedFrame {
                header: caller_frame,
                installed: caller,
                program_counter,
            });
        }
        return pop_to_the_home(mutator, (!at_entry).then_some(caller_base), answer);
    }
    if !caller_frame.is_above(entry) || caller.code.unwind_marker.is_some() {
        walk.reset();
        return u64::from(EXIT);
    }
    walk.passed.push(PassedFrame {
        header: caller_frame,
        installed: caller,
        program_counter,
    });
    walk.current = Some(caller_base);
    u64::from(CONTINUE)
}

/// Drops the records of the frames popped, `passed` in the walk's list, down to
/// `outermost`, the outermost that has one. `home_base` is `pop_to_the_home`'s.
/// Answers where code resumes (`held::cut_past`): at `resume_address` or in
/// the return stub. Out of line of the leaf, which passes such a frame seldom.
#[cold]
#[inline(never)]
fn drop_records(
    mutator: &mut Mutator<'_>,
    outermost: StackPosition,
    home_base: Option<StackPosition>,
    resume_address: u64,
) -> u64 {
    mutator.jit.leaving.drop_from(outermost);
    let passed = std::mem::take(&mut mutator.jit.cut.passed);
    let popped = (passed.iter()).map(|frame| (frame.header, frame.installed.index));
    let last = home_base.zip(passed.last().map(|home| home.header));
    let address = super::held::cut_past(mutator, popped, last, resume_address);
    mutator.jit.cut.passed = passed;
    address
}

/// Pops every frame the walk passed and the home -- a compiled frame, the last
/// of the walk's list, whose register 0 lies at `home_base`, or the stretch's
/// entry frame for `None` -- as their returns pop them: each reified one
/// divorced, recording the program counter its frame stopped at, as the
/// interpreter's unwind and the home's return divorce it, and each one's
/// count taken off the depth count, which every compiled frame's prologue
/// took and the home's own return takes, whatever the stub it returns into
/// does next. Writes the answer into the entry block for the stub and
/// answers the address it resumes at, the return stub's where the caller of
/// the home turns out to stand in a copy given up (`held::cut_past`).
fn pop_to_the_home(
    mutator: &mut Mutator<'_>,
    home_base: Option<StackPosition>,
    mut answer: CutAnswer,
) -> u64 {
    #[cfg(test)]
    {
        let lookups = mutator.jit.return_lookups.get() - mutator.jit.cut.lookups_before;
        // The home is popped, never passed.
        let passed = &mutator.jit.cut.passed;
        let passed = &passed[..passed.len() - usize::from(home_base.is_some())];
        let optimized = passed.iter().filter(|frame| frame.installed.optimized);
        let optimized = optimized.count();
        let counts = (passed.len(), optimized);
        super::inlining_tests::record_cut(mutator, counts, lookups);
    }
    for frame in &mutator.jit.cut.passed {
        if frame.installed.reifies {
            divorce_machine_frame(
                &mut mutator.heap,
                frame.header,
                &frame.installed,
                frame.program_counter,
                true,
            );
        }
    }
    if home_base.is_none() {
        let Some(entry) = mutator.heap.top_activation() else {
            unreachable!("internal: machine code runs above its entry's frame");
        };
        // The entry's frame has its header, whose return divorces it
        // inline: the run loop's pop after it reads nothing of the frame.
        if mutator.heap.activation_reified(entry).is_some() {
            mutator.heap.divorce_at_machine_return(entry);
            mutator.heap.forget_entered_object();
        }
        debug_assert!(
            mutator.heap.activation_reified(entry).is_none(),
            "internal: the run loop's pop of a returned frame divorces nothing"
        );
    }
    // The frames are bounded by the depth limit and its reserve.
    let Ok(popped) = i64::try_from(mutator.jit.cut.passed.len()) else {
        unreachable!("internal: a stretch holds fewer frames than the depth limit allows");
    };
    let entry = i64::from(home_base.is_none());
    mutator.heap.adjust_counted_depth(-(popped + entry));
    // The records of the popped frames go with them, the home's among them.
    // Its caller's stays: the home's own return address names it, by which
    // the walk took no step.
    if let Some(outermost) = mutator.jit.cut.leaving {
        answer.resume_address = drop_records(mutator, outermost, home_base, answer.resume_address);
    }
    let walk = &mut mutator.jit.cut;
    let value = walk.value;
    walk.reset();
    let block = &mutator.jit.block;
    block.set(BlockWord::CutFrameRegister.index(), answer.frame_register);
    block.set(BlockWord::CutValue.index(), value);
    mutator.jit.statistics.cuts += 1;
    answer.resume_address
}
