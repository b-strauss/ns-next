//! The one writer of the bodies' optimization budgets, but for the
//! clears: each body's row (`heap/optimization_budgets.rs`) and what its
//! slot records beside it (`BudgetSlot`), written together or not at all
//! (`docs/design/execution.md`, "On-stack replacement into optimized
//! code").
//!
//! A row may stand armed at 0 for the switch of a frame into a copy, by an
//! install's arming that another frame, held out of its copy, withheld and
//! that was made again (`SwitchArming::MadeAgain`), the body's own wait kept
//! beside it. The budget is one per body, so that whoever arms or parks it for
//! another frame, another key or a compile knows nothing of that frame: every
//! write here therefore leaves the row armed for the switch and changes
//! the kept wait alone. A pending switch ends in two ways only: the
//! row's run-out takes it (`run_out`) -- but one by a frame held out of
//! its copy, which may not switch and leaves it pending
//! (`BudgetSlot::withhold`, `end_withholding`) --, or a caller says that it
//! ends --
//! `end_switch_arming`, `start_afresh`, `rearm_all`, and
//! `BudgetSlot::row_cleared`, where the row itself is cleared. The slot's
//! fields are private and the heap's row writers take a `RowWrite`, which
//! only this module makes, so that no other code writes either -- but for
//! the clears, the heap's own: with its body's machine code
//! (`Heap::forget_machine_entry`, `Heap::forget_optimization_budget`) or
//! every row at once (`Heap::forget_machine_entries`), each telling the
//! slots of the bodies whose rows it clears, after which the body's next
//! spend or compile arms its row afresh; and with its code id
//! (`heap/reclaim.rs`), which tells none: the body is dead, or
//! `carry_over` arms the row of its new id with what the slot goes on
//! saying.

use std::cell::Cell;
use std::rc::Rc;

use crate::bytecode::CompiledCode;
use crate::heap::{CodeId, Heap, OPTIMIZATION_BUDGET_PARKED};
use crate::interpreter::Mutator;

/// The leave to write a budget row, which only this module gives
/// (`Heap::arm_optimization_budget` and its neighbours).
pub(crate) struct RowWrite(());

/// What armed a body's budget row to run out at once, so that a frame
/// running its baseline code leaves it at its next backward jump for the
/// switch into a copy.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum SwitchArming {
    /// Nothing: the row holds the body's own wait.
    #[default]
    None,
    /// The install of a copy (`arm_for_install`): the run-out is answered
    /// by the switch for a frame the copy is for, and by the plain wait
    /// for any other, which asks for nothing (`super::budget_spent`).
    Install,
    /// An arming a frame held out of its copy withheld, made again once that
    /// frame ran the body's baseline code no longer (`end_withholding`).
    /// `wait` is what was left in the row, which the run-out puts back: the
    /// budget is one per body, so that forgetting it would let a held frame
    /// put off the copy of another key for ever.
    MadeAgain { wait: i64 },
}

/// A budget row's last arming afresh: what it was armed with, and the
/// plain budget then.
#[derive(Clone, Copy, Default)]
pub(super) struct BudgetArming {
    pub(super) armed: i64,
    pub(super) plain: i64,
}

/// What a body's slot records of its budget row (`JitSlot::budget`).
#[derive(Default)]
pub(crate) struct BudgetSlot {
    /// What the row was last armed with afresh -- the plain budget, or a
    /// retired copy's longer wait -- and the plain budget at that arming:
    /// what the row holds against the first says how many instructions
    /// the body spent since, which the second measures
    /// (`super::budget_share_of`). Kept on the body rather than the row,
    /// which a full collection renumbers and arms with what was left of
    /// it.
    arming: Cell<BudgetArming>,
    /// Whether the row was armed to run out at once for a switch into a
    /// copy, and by what.
    armed_for_switch: Cell<SwitchArming>,
    /// Whether an arming for a switch was taken from the row while a frame
    /// that may not switch runs the body's baseline code (`withhold`), to
    /// be made again once it runs it no longer (`end_withholding`). Whatever
    /// ends an arming ends one withheld, and a new arming stands for it.
    withheld: Cell<bool>,
    /// How often the body's budget ran out of its own wait, never of an
    /// arming's 0: what a frame a trap threw out waits for
    /// (`super::held_out_of`).
    run_outs: Cell<u64>,
}

impl BudgetSlot {
    /// The row's last arming afresh.
    pub(super) fn arming(&self) -> BudgetArming {
        self.arming.get()
    }

    /// Records that the row is armed for the switch `armed_for`. The one way
    /// a slot becomes armed: every other write ends an arming or changes the
    /// wait kept beside one.
    fn arm(&self, armed_for: SwitchArming) {
        self.armed_for_switch.set(armed_for);
        self.withheld.set(false);
    }

    /// Whether the row is armed to run out at once, an arming withheld from it
    /// included.
    #[cfg(all(test, debug_assertions))]
    pub(super) fn is_armed_for_a_switch(&self) -> bool {
        self.armed_for_switch.get() != SwitchArming::None || self.withheld.get()
    }

    /// How often the body's budget ran out of its own wait.
    pub(super) fn run_outs(&self) -> u64 {
        self.run_outs.get()
    }

    /// Counts a run-out of the body's own wait.
    pub(super) fn count_run_out(&self) {
        self.run_outs.set(self.run_outs.get() + 1);
    }

    /// Keeps the arming the last run-out took for the frame it was made
    /// for, once the frame that took it runs the body's baseline code no
    /// longer (`end_withholding`): the taker may not switch, and the row
    /// left at 0 would call the budget leaf at each of its backward jumps.
    pub(super) fn withhold(&self) {
        self.withheld.set(true);
    }

    /// The wait an arming made again replaced, while it is pending.
    pub(super) fn replaced_wait(&self) -> Option<i64> {
        match self.armed_for_switch.get() {
            SwitchArming::MadeAgain { wait } => Some(wait),
            SwitchArming::None | SwitchArming::Install => None,
        }
    }

    /// Raises the wait an arming made again replaced to `at_least`, as a
    /// cache fill raises the row otherwise (`raise_running`), so that the
    /// fill holds back the next copy and not the switch the row is armed
    /// for. Answers whether such an arming is pending.
    pub(super) fn raise_replaced_wait(&self, at_least: i64) -> bool {
        let Some(wait) = self.replaced_wait() else {
            return false;
        };
        if wait < at_least {
            self.armed_for_switch
                .set(SwitchArming::MadeAgain { wait: at_least });
            self.record_raise(at_least - wait);
        }
        true
    }

    /// Records that a cache fill raised the body's row by `raised`
    /// (`raise_running`): the raise makes the body wait for its feedback
    /// to settle and forgets nothing it spent, so that the arming grows by
    /// as much.
    fn record_raise(&self, raised: i64) {
        let arming = self.arming.get();
        self.arming.set(BudgetArming {
            armed: arming.armed.saturating_add(raised),
            ..arming
        });
    }

    /// Ends what the row was armed for, since the heap clears the row: the
    /// body's machine code is gone. A frame thrown out goes on
    /// interpreted, where every backward jump into machine code tries the
    /// switch first (`super::at_back_edge`), so that nothing has to send
    /// it there, and the row's next arming is a new compile's.
    pub(crate) fn row_cleared(&self) {
        self.armed_for_switch.set(SwitchArming::None);
        self.withheld.set(false);
    }
}

/// Writes `wait`, what the body of `code` may still run before its next
/// copy, where it belongs: into the row, or beside it while an arming made
/// again is pending, whose 0 the row keeps. An install's arming ends. Answers
/// what the row holds.
fn write_wait(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>, wait: i64) -> i64 {
    let slot = &code.jit.budget;
    let held = if slot.replaced_wait().is_some() {
        slot.armed_for_switch.set(SwitchArming::MadeAgain { wait });
        0
    } else {
        slot.armed_for_switch.set(SwitchArming::None);
        wait
    };
    write_row(mutator, code, held);
    held
}

/// Arms the row of `code` with `held`, whatever the slot says.
fn write_row(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>, held: i64) {
    let budget = mutator.heap.optimization_budget_of(code);
    mutator
        .heap
        .arm_optimization_budget(budget.id, held, RowWrite(()));
}

/// Arms the budget of `code` afresh at the wait `armed`, the plain budget
/// being `plain`: for a compile that is not to come, or not yet, a copy
/// retired or freed, a run-out answered otherwise. Answers what the row
/// holds, 0 while an arming made again is pending.
pub(super) fn arm_wait(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    armed: i64,
    plain: i64,
) -> i64 {
    code.jit.budget.arming.set(BudgetArming { armed, plain });
    write_wait(mutator, code, armed)
}

/// Puts back what a run-out left of the wait the arming `recorded` gave,
/// `wait`: the run-out was no request, so that what the body spent goes
/// on counting against that arming.
pub(super) fn put_back(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    recorded: BudgetArming,
    wait: i64,
) {
    code.jit.budget.arming.set(recorded);
    write_wait(mutator, code, wait);
}

/// Parks the budget of `code` for a requested compile no run-out of its
/// own asked for: only the wait is parked while an arming made again is pending,
/// since the compile, for another key or put off or refused, may not be
/// what the frame thrown out waits for. A row not armed, and the sink,
/// are left as they are.
pub(super) fn park(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let budget = mutator.heap.optimization_budget_of(code);
    if budget.armed && !budget.sink {
        write_wait(mutator, code, OPTIMIZATION_BUDGET_PARKED);
    }
}

/// A row's run-out (`run_out`).
pub(super) struct RunOut {
    /// What the row had been armed to run out for.
    pub(super) armed_for: SwitchArming,
    /// The row's last arming afresh.
    pub(super) recorded: BudgetArming,
    /// What the run-out left in the row, below zero: what the spend took
    /// past it.
    pub(super) left: i64,
}

/// Takes the run-out of the row of `code`: parks it, and answers what it
/// was armed for, which ends here -- the caller answers a pending switch
/// back by the exit that makes it, or, where the spending frame can make
/// none, by the kept wait (`super::budget_spent`).
pub(super) fn run_out(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) -> RunOut {
    let left = mutator.heap.armed_optimization_budget(code).unwrap_or(0);
    let slot = &code.jit.budget;
    let answer = RunOut {
        armed_for: slot.armed_for_switch.replace(SwitchArming::None),
        recorded: slot.arming.get(),
        left,
    };
    park(mutator, code);
    answer
}

/// Arms the budget of `code`, whose copy was just installed, to run out
/// at once: a frame still running its baseline code -- the one whose
/// run-out asked for the copy, mid-loop -- leaves it at its next spend,
/// and the interpreter's next backward jump switches it into the copy,
/// rather than wait for its next push. A pending arming made again has the row
/// run out at once already, and its run-out leaves for the exit for a
/// frame of any key, the installed copy's among them, where an install's
/// asks nothing for a frame whose own key has no copy, which a caller's
/// copy may have been left by: it stays, the plain wait beside it.
pub(super) fn arm_for_install(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let plain = mutator.jit.optimization_budget;
    let slot = &code.jit.budget;
    if slot.replaced_wait().is_some() {
        arm_wait(mutator, code, plain, plain);
        return;
    }
    slot.arming.set(BudgetArming { armed: 0, plain });
    slot.arm(SwitchArming::Install);
    write_row(mutator, code, 0);
}

/// Makes the arming withheld from the row of `code`, if one is
/// (`BudgetSlot::withhold`), again: the frame that may not switch runs the
/// body's baseline code no longer, and the next frame to spend the row may
/// be the one the arming was made for. It keeps what is left of the wait, so
/// that the frames that take it by turns run that wait out in the end: the
/// plain wait where the row stood armed by an install, whose run-out arms that
/// wait for every other key, and the wait kept already where the last arming
/// was not spent yet, never the 0 that arming wrote. A row not armed is spent
/// by no machine code until a compile arms it, and stays so.
pub(super) fn end_withholding(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    if !code.jit.budget.withheld.take() {
        return;
    }
    let budget = mutator.heap.optimization_budget_of(code);
    if !budget.armed || budget.sink {
        return;
    }
    let slot = &code.jit.budget;
    let wait = match slot.armed_for_switch.get() {
        SwitchArming::MadeAgain { .. } => return,
        SwitchArming::Install => {
            let plain = mutator.jit.optimization_budget;
            slot.arming.set(BudgetArming {
                armed: plain,
                plain,
            });
            plain
        }
        SwitchArming::None => mutator
            .heap
            .armed_optimization_budget(code)
            .expect("internal: the row is armed"),
    };
    slot.arm(SwitchArming::MadeAgain { wait });
    write_row(mutator, code, 0);
}

/// Has the row of `code` run out at once as `end_withholding` leaves it, the
/// wait it held kept beside it; whether it does so from here on.
#[cfg(test)]
pub(super) fn arm_again(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) -> bool {
    let armed = code.jit.budget.replaced_wait().is_some();
    code.jit.budget.withhold();
    end_withholding(mutator, code);
    !armed && code.jit.budget.replaced_wait().is_some()
}

/// Ends what the row of `code` was armed to run out at once for, withheld or
/// not: the row holds the
/// wait that arming replaced again, the plain one for an install's, whose
/// run-out arms it.
pub(super) fn end_switch_arming(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let slot = &code.jit.budget;
    slot.withheld.set(false);
    match slot.armed_for_switch.replace(SwitchArming::None) {
        SwitchArming::None => {}
        SwitchArming::Install => {
            let plain = mutator.jit.optimization_budget;
            arm_wait(mutator, code, plain, plain);
        }
        SwitchArming::MadeAgain { wait } => write_row(mutator, code, wait),
    }
}

/// Raises the wait of the body the innermost activation runs to
/// `at_least`, if its row is armed: a send of it filled its site's cache
/// after a miss, so that its compile waits for the feedback to settle
/// (`interpreter::inline_cache`'s `fill`). A row armed for a switch
/// keeps its wait beside it, which is the one to raise. The activation's
/// code id names its body: a running activation's row is never freed.
pub(crate) fn raise_running(heap: &mut Heap<'_>, at_least: i64) {
    let Some(running) = heap.innermost_frame() else {
        return;
    };
    let id = heap.walked_code_id_of(running);
    let code = |heap: &Heap<'_>| {
        let code = heap.code(id);
        code.unwrap_or_else(|| unreachable!("internal: a running body's code row is never freed"))
    };
    raise_wait(heap, id, code, at_least);
}

/// `raise_running` for `code`, the body of a send machine code makes, an
/// inlined scope's own among them: the miss leaf decides the send in no
/// activation. Code without an id has no row.
pub(crate) fn raise_wait_of(heap: &mut Heap<'_>, code: &Rc<CompiledCode>, at_least: i64) {
    if let Some(id) = heap.minted_code_id(code) {
        raise_wait(heap, id, |_| Rc::clone(code), at_least);
    }
}

/// Raises the wait of the body `code` answers, whose id is `id`, to
/// `at_least`, if its row is armed.
fn raise_wait<'gc>(
    heap: &mut Heap<'gc>,
    id: CodeId,
    code: impl FnOnce(&Heap<'gc>) -> Rc<CompiledCode>,
    at_least: i64,
) {
    // A row armed for a switch holds no more than 0, so that one at or above
    // `at_least`, or not armed at all, leaves nothing to raise beside it
    // either: most fills find that, and ask the body nothing.
    if heap
        .budget_of_armed_row(id)
        .is_none_or(|held| held >= at_least)
    {
        return;
    }
    let code = code(heap);
    let slot = &code.jit.budget;
    if slot.raise_replaced_wait(at_least) {
        return;
    }
    let raised = heap.raise_optimization_budget(id, at_least, RowWrite(()));
    if raised > 0 {
        slot.record_raise(raised);
    }
}

/// Arms the row of `code`, which was cleared or never armed, at the plain
/// wait for machine code compiled since, ending whatever the row was
/// armed for before, as `BudgetSlot::row_cleared` says.
pub(super) fn start_afresh(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    code.jit.budget.row_cleared();
    let plain = mutator.jit.optimization_budget;
    arm_wait(mutator, code, plain, plain);
}

/// Arms the row of the id `code` has after a full collection with `held`,
/// what its row held before (`super::budgets_before_collection`), 0 while
/// an arming made again is pending: the slot, which stays with the body, says
/// what that is.
pub(super) fn carry_over(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>, held: i64) {
    write_row(mutator, code, held);
}

/// Arms every armed row afresh with `budget` and records it on every live
/// body, so that what a row holds is measured against it: what the test
/// hooks that set the budget or a stress mode do, between runs, where no
/// frame is left to switch, so that every pending one ends.
pub(super) fn rearm_all(mutator: &mut Mutator<'_>, budget: i64) {
    mutator
        .heap
        .rearm_optimization_budgets(budget, RowWrite(()));
    for body in mutator
        .jit
        .bodies
        .iter()
        .filter(|body| !body.is_reclaimed())
    {
        if let Some(code) = body.code.upgrade() {
            code.jit.budget.arming.set(BudgetArming {
                armed: budget,
                plain: budget,
            });
            code.jit.budget.row_cleared();
        }
    }
}

/// What is left of the wait `code`'s armed budget row holds, `None` for
/// a row not armed: the wait an arming made again replaced while it is
/// pending, whose 0 says nothing of what the body spent.
pub(super) fn budget_left(heap: &Heap<'_>, code: &Rc<CompiledCode>) -> Option<i64> {
    let held = heap.armed_optimization_budget(code)?;
    Some(code.jit.budget.replaced_wait().unwrap_or(held))
}

/// Has the row of `code` hold `held`, as machine code's spends would leave
/// it, the slot untouched.
#[cfg(test)]
pub(super) fn spend_down_to(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>, held: i64) {
    write_row(mutator, code, held);
}
