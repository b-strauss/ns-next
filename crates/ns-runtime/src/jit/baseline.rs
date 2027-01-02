//! The baseline compiler: a body's instructions, one after another, each
//! lowered on its own through the one exhaustive `match` over
//! `Instruction` (`lower`), the extension point every instruction is
//! added through (`docs/design/execution.md`, "The foundation and the one
//! extension point"). A baseline frame's registers are the interpreter's
//! frame words, so each instruction's code starts and ends with every
//! value in its slot, and any instruction can hand the frame to the
//! interpreter at its own program counter.

use ns_assembler::{Condition, Label, Register};

use crate::builtins::primitive::{MachineCall, mirror_entry};
use crate::bytecode::{CodeKind, CompiledCode, Instruction, IntegerOperation, Literal, successors};
use crate::heap::Immediate;
use crate::heap::machine_words::LEAF_OPERAND_COUNT;
use crate::interpreter::FeedbackBase;

use super::closures;
use super::leaves::Leaf;
use super::macro_assembler::{
    HandedOperand, InstructionLeaf, IntegerRegisters, KnownSmallIntegers, LeafAnswer, LeafArgument,
    LeafIndex, MacroAssembler, ObjectSize, Operand, Operands, Spend,
};
use super::optimizing::snapshot::BodyFacts;
use super::sends;
use super::site_places::SitePlace;
use super::stubs::ExitKind;
use super::{CallReturn, FrameLayout, ProgramCounterMap, Refusal};
use crate::trace_events::{Annotation, Position};

/// A compiled body: its machine code, and where each instruction's code
/// starts in it.
pub(crate) struct BaselineBody {
    pub(crate) code: ns_assembler::Assembled,
    pub(crate) map: ProgramCounterMap,
    /// Whether the code exits before it reaches a return, a compiled send
    /// or a backward jump: every path from the first instruction reaches an
    /// exit first, so the code runs at most a few straight-line
    /// instructions the interpreter would have run for less than the entry
    /// and the exit cost; such a body is neither installed nor entered
    /// (`jit::note_entry`).
    pub(crate) exits_at_once: bool,
    /// Whether the code is a body's twin, which reifies its frame
    /// (`BodyCopy::Twin`).
    pub(crate) reifies: bool,
    /// The offsets in the code of its first data word -- past the
    /// alignment padding that follows `instructions_end` -- and of the
    /// byte past its last, if it has any
    /// (`MacroAssembler::take_body_words`): the alignment padding after
    /// them is no word's.
    pub(crate) words: Option<std::ops::Range<u32>>,
    /// The places of the code that name its feedback sites
    /// (`macro_assembler::Finished::site_places`).
    pub(crate) site_places: Vec<SitePlace>,
    /// The offset past the code's last instruction
    /// (`macro_assembler::Finished::instructions_end`).
    pub(crate) instructions_end: u32,
    /// A lean body's transfers into its twin, one per `MakeClosure`: the instruction's
    /// program counter and the index of the data word that holds the
    /// address of its code in the twin (`closures::transfer_to_twin`). None in a
    /// twin.
    pub(crate) twin_transfers: Vec<TwinTransfer>,
    /// The index of the data word holding the address the code spends its
    /// optimization budget from (`MacroAssembler::spend_budget`), if it
    /// spends any: it names the unpointed budget
    /// (`MachineWord::UnpointedBudget`) until the JIT points it at the
    /// body's row.
    pub(crate) budget_word: Option<usize>,
    /// A method's lean body's dispatching entry
    /// (`targets::emit_dispatching_entry`); `None` for every other code.
    pub(crate) dispatching: Option<DispatchingEntry>,
    /// What each call or jump out of the code reaches, by its offset
    /// (`MacroAssembler::annotate`); empty unless the code was assembled
    /// annotating, for a listing of it.
    pub(crate) annotations: Vec<(u32, Annotation)>,
    /// Where each instruction's code starts and where code out of the
    /// straight line does, ascending by offset; empty unless the code was
    /// assembled annotating.
    pub(crate) positions: Vec<(u32, Position)>,
}

/// Where a method's lean body's dispatching entry lies and which of its
/// data words it reads (`targets::emit_dispatching_entry`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DispatchingEntry {
    /// The entry's offset from the body's start.
    pub(crate) entry: u32,
    /// The index of the data word holding the address of the body's
    /// dispatching rows.
    pub(crate) rows_word: usize,
    /// The index of the data word holding the shared tail's address.
    pub(crate) tail_word: usize,
}

/// A lean body's `MakeClosure`, which goes on in the twin at the same
/// program counter: the instruction's program counter, and the index of
/// the body's data word that holds the twin's address of it, 0 until the
/// twin is compiled (`closures::transfer_to_twin`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TwinTransfer {
    pub(crate) program_counter: u32,
    pub(crate) word: usize,
}

/// Which of a body's two compiles is being made (`docs/design/execution.md`,
/// "A frame reifies only in its body's twin").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BodyCopy {
    /// The body as cells, machine entry rows and every entry name it: its
    /// frame is never reified while it runs, so its prologue writes no
    /// reified word, its sends store no program counter and its returns
    /// test nothing; each `MakeClosure` transfers the frame into the twin
    /// at the same program counter.
    Lean,
    /// The same instructions compiled to reify the frame: its
    /// `MakeClosure`s reify it, its sends store their program counter
    /// where the interpreter stores it, and its returns divorce a reified
    /// frame (`MachineFrame::reifies`). It has no prologue, since only a
    /// transfer and the resumption of a reified frame enter it.
    Twin,
}

/// What a body runs as when a compiled call enters it, which its
/// prologue writes into its frame (`sends::prologue`): decided by whom it
/// was compiled for (`jit::compile`), since a body is one method's body,
/// one class's factory or one mixin's initializer for its life.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BodyRole {
    /// A method's body: its frame's kind and selector are its method's.
    Method,
    /// A factory's body (`compiler::factory_body`): its current class is
    /// the class object it runs on, its receiver.
    Factory,
    /// An initializer's body: its frame's kind is the body the initializer
    /// leaf decided, which the call hands over (`MachineWord::CalleeKind`).
    Initializer,
    /// A block's body: its receiver and its current class are those of the
    /// frame its closure captured, which the call hands over as a method's
    /// are, and the call hands the closure and whether the activation
    /// counts besides (`Roles::callee_closure`, `Roles::callee_counted`).
    Block,
    /// A superclass clause's body, which only the run loop's push enters,
    /// past its prologue.
    EnteredOnly,
}

impl BodyRole {
    /// The role of `code`, compiled as the body of `method` when it is
    /// one's.
    pub(crate) fn of_code(code: &CompiledCode, is_method: bool) -> BodyRole {
        match (is_method, code.kind) {
            (true, _) => BodyRole::Method,
            (false, CodeKind::Method) => BodyRole::Factory,
            (false, CodeKind::Initializer) => BodyRole::Initializer,
            (false, CodeKind::Block) => BodyRole::Block,
            (false, CodeKind::SuperclassClause) => BodyRole::EnteredOnly,
        }
    }
}

/// What `lower` did with one instruction, and what `compile` still emits
/// for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lowering {
    /// The arm emitted the instruction's template itself.
    Template,
    /// The arm emitted the template of a return or of a compiled send: a
    /// template like `Template`, but one that does the work of a call, which
    /// pays for entering the body
    /// (`reaches_before_an_exit`).
    Transfer,
    /// A call of `leaf` with `arguments`, the instruction's own
    /// interpreter step, which answers 0 when it ran the instruction and
    /// anything else, having changed nothing, to have the interpreter run
    /// it instead.
    Leaf {
        leaf: LeafIndex,
        arguments: [LeafArgument; 3],
    },
    /// An exit that hands the frame to the interpreter, which runs the
    /// instruction.
    Exit,
}

/// How far a word count is shifted to be a byte count.
const WORD_SHIFT: u8 = 3;

/// The body being compiled, as the arms of `lower` emit into it: the
/// macro assembler, every instruction's label -- all made before the first
/// instruction is emitted, so that a forward jump names its target -- and
/// the instruction being lowered.
pub(super) struct BodyAssembler {
    pub(super) macro_assembler: MacroAssembler,
    /// Each instruction's label, by program counter.
    starts: Vec<Label>,
    /// The body's argument count, which places its receiver in the frame.
    pub(super) argument_count: u16,
    /// The instruction being lowered.
    pub(super) program_counter: u32,
    /// Whether the body is a body-less declaration's own code
    /// (`CompiledCode::is_declaration_code`), whose lexical walk starts at
    /// its declaration's scope.
    pub(super) declaration_code: bool,
    /// The backward jumps taken out of a conditional, each a label bound
    /// after the last instruction, the target it polls before and jumps
    /// to, and the budget it spends, so that the branch not taken falls
    /// straight through.
    backward_branches: Vec<(Label, u32, u32)>,
    /// Each call's return address, a label bound right after the call,
    /// and the program counter of the send it is the call of, in the order
    /// the calls are emitted (`call_send`).
    call_returns: Vec<(Label, u32)>,
    /// The feedback base the body's sends' cells are found from, embedded
    /// in the code: its machine code is entered only by an activation with
    /// this base (`JitState::interpreter_entry`).
    pub(super) feedback_base: FeedbackBase,
    /// The body's family's size, past which a site is uncached.
    pub(super) family_size: u32,
    /// One past the frame's last register: its window's end, above which
    /// `InitializeInstance`'s callee lies.
    pub(super) window_end: u16,
    /// What the body runs as when a compiled call enters it.
    pub(super) role: BodyRole,
    /// Whether the code may reify its frame: a body's twin
    /// (`BodyCopy::Twin`), and optimized code that makes a block over it
    /// (`graph::Graph::reifying`).
    pub(super) reifies: bool,
    /// The lean body's transfers into its twin, as `closures::transfer_to_twin` takes them.
    pub(super) twin_transfers: Vec<TwinTransfer>,
    /// How many register fields a frame object made for an activation of
    /// the body that keeps its registers has
    /// (`CompiledCode::frame_register_count`).
    pub(super) frame_register_count: usize,
    /// The displacement, from its closure's offset, of the variables frame
    /// of a fallback closure's body (`Heap::closure_variables_frame`);
    /// `None` for every other body.
    pub(super) variables_frame: Option<i32>,
    /// Which of the values a block's closure copied its prologue brings into
    /// the frame's registers, by their positions: every one for baseline code,
    /// whose frame is the interpreter's, and for optimized code those in
    /// registers blocks share, whose words the code reads.
    pub(super) copied_into_the_frame: Vec<u16>,
    /// The named locals its prologue writes `nil` into, past the values its
    /// closure copied: every one for baseline code, and for optimized code
    /// those blocks share.
    pub(super) entered_nil: Vec<u16>,
    /// Whether the body is a block of an evaluated expression
    /// (`EvaluationPart::Block`), whose outer locals the interpreter finds.
    pub(super) evaluated_block: bool,
    /// Whether `MakeFuture` lowers to an exit, as it does only for a test
    /// that needs a body exiting at once (`JitState::set_futures_exit`).
    futures_exit: bool,
    /// The data word the body's budget is spent through, taken at the
    /// first spend (`spend_budget`).
    budget_word: Option<usize>,
    /// Whether the body is optimized code (`optimizing::emit`), which
    /// spends no budget -- a body that has its optimized code asks for
    /// none again -- and whose templates take no backward jump: the graph
    /// gives every way back a block of its own, which polls.
    pub(super) optimized: bool,
    /// How many inlined scopes deep the instruction being lowered lies in
    /// optimized code, 0 in its body's own scope: what a real send there
    /// adds to the depth count around its call (`call_send`).
    pub(super) inlined_depth: u16,
    /// For optimized code, the most scopes its inlining nests below the
    /// body's own: what its prologue holds the depth limit to
    /// (`sends::prologue`); 0 for a body that inlines nothing.
    pub(super) deepest_chain: u16,
    /// The row of the literal table the `LoadLiteral` being lowered reads
    /// its literal's one object from (`heap/literal_rows.rs`), when its
    /// body has a range; `None` for any other instruction, and for a
    /// literal of a body the table has no room for, which the step leaf
    /// makes at every evaluation. Set before each instruction is lowered,
    /// by the baseline from its body's range and by optimized code from the
    /// scope's snapshot (`Snapshot::literal_rows`).
    pub(super) literal_row: Option<u32>,
    /// For optimized code, where the instruction being lowered finds the
    /// values of the registers it reads, and where the one it writes goes:
    /// numbered as the physical frame's registers, not as the inlined scope's
    /// the instruction may belong to. Set by the emitter for each frame node;
    /// empty for baseline code, which finds every one in the register's own
    /// word (`operand`).
    pub(super) operands: Vec<(u16, Operand)>,
    pub(super) result: Option<(u16, Operand)>,
    /// Where a test has the instruction find its operands instead
    /// (`operand_tests`).
    #[cfg(test)]
    pub(super) displaced: Option<super::operand_tests::Displaced>,
    /// Whether a debug build's `transfer_to_twin` writes the flags word as
    /// a release build's does, for the test that runs the transfer.
    #[cfg(all(test, debug_assertions))]
    pub(super) transfers_as_released: bool,
}

/// What the templates read of the body whose instruction is being
/// lowered, apart from the instruction: optimized code lowers each
/// inlined scope's frame nodes with its scope's (`BodyAssembler::enter_scope`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScopeFacts {
    pub(super) argument_count: u16,
    pub(super) declaration_code: bool,
    pub(super) feedback_base: FeedbackBase,
    pub(super) family_size: u32,
    pub(super) window_end: u16,
    pub(super) role: BodyRole,
    pub(super) frame_register_count: usize,
    pub(super) instruction_count: u32,
    pub(super) inlined_depth: u16,
    /// Whether the scope's frame may be reified while it runs: the body's
    /// own scope in optimized code that makes a block over it
    /// (`graph::Graph::reifying`), whose templates store their program
    /// counter, divorce a reified frame at their return and make a closure
    /// over the frame, as the baseline twin's do. An inlined scope's never
    /// is: the exit lays its frame, unreified.
    pub(super) reifies: bool,
    /// `BodyAssembler::variables_frame`.
    pub(super) variables_frame: Option<i32>,
    /// `BodyAssembler::evaluated_block`.
    pub(super) evaluated_block: bool,
}

impl ScopeFacts {
    /// The facts of a body of `facts` whose sends' cells are found from
    /// `feedback_base`, lowered as `role`, `inlined_depth` scopes deep.
    pub(crate) fn of_body(
        facts: &BodyFacts,
        feedback_base: FeedbackBase,
        role: BodyRole,
        inlined_depth: u16,
    ) -> ScopeFacts {
        ScopeFacts {
            argument_count: facts.argument_count,
            declaration_code: facts.declaration_code,
            feedback_base,
            family_size: facts.family_size,
            window_end: facts.window_end(),
            role,
            frame_register_count: facts.frame_register_count,
            instruction_count: facts.instruction_count,
            inlined_depth,
            reifies: false,
            variables_frame: facts.variables_frame(),
            evaluated_block: facts.evaluated_block,
        }
    }
}

/// The scratch registers a template uses, by role.
#[derive(Clone, Copy)]
pub(super) struct TemplateRegisters {
    dividend: Register,
    remainder: Register,
    pub(super) first: Register,
    pub(super) second: Register,
    third: Register,
}

/// What a conditional jump of the instruction being lowered reads of the
/// body (`BodyAssembler::jump_to_if`), apart from the macro assembler, so
/// that an idiom that declines through a callback can take it.
struct Branches<'body> {
    starts: &'body [Label],
    backward_branches: &'body mut Vec<(Label, u32, u32)>,
    program_counter: u32,
    optimized: bool,
}

impl Branches<'_> {
    /// A jump to the instruction at `target` when `condition` holds, a
    /// backward one set aside to poll (`BodyAssembler::jump_to_if`).
    fn jump_if(&mut self, macro_assembler: &mut MacroAssembler, condition: Condition, target: u32) {
        // Optimized code's graph gives every way back a block that polls
        // of its own (`optimizing::emit`).
        if target <= self.program_counter && !self.optimized {
            let label = macro_assembler.assembler().label();
            macro_assembler.assembler().jump_if(condition, label);
            self.backward_branches.push((
                label,
                target,
                back_jump_distance(self.program_counter, target),
            ));
        } else {
            let label = self.starts[target as usize];
            macro_assembler.assembler().jump_if(condition, label);
        }
    }
}

/// The instructions a backward jump from the instruction at
/// `program_counter` to `target` spends: the loop's, the jump's own
/// included.
fn back_jump_distance(program_counter: u32, target: u32) -> u32 {
    program_counter + 1 - target
}

impl BodyAssembler {
    /// The assembler of optimized code for a body of `facts` that runs as
    /// `role`, its sends' cells found from `feedback_base`
    /// (`optimizing::emit`), which spends no budget and takes no backward
    /// jump of its own. Whether it may reify its frame its graph says,
    /// before anything is emitted (`BodyAssembler::reifies`). A body past
    /// the program counters a map holds is refused as the baseline refuses
    /// it. `MakeFuture` lowers as `futures_exit` says, the setting the
    /// body's baseline code was compiled under.
    pub(super) fn for_optimized(
        mut macro_assembler: MacroAssembler,
        facts: &BodyFacts,
        feedback_base: FeedbackBase,
        role: BodyRole,
        futures_exit: bool,
    ) -> Result<BodyAssembler, Refusal> {
        let count =
            u16::try_from(facts.instruction_count).map_err(|_| Refusal::TooManyInstructions)?;
        let starts = (0..count)
            .map(|_| macro_assembler.assembler().label())
            .collect();
        macro_assembler.set_frame_layout(FrameLayout::of_registers(facts.window_end().into()));
        Ok(BodyAssembler {
            macro_assembler,
            starts,
            argument_count: facts.argument_count,
            program_counter: 0,
            declaration_code: facts.declaration_code,
            backward_branches: Vec::new(),
            call_returns: Vec::new(),
            feedback_base,
            family_size: facts.family_size,
            window_end: facts.window_end(),
            role,
            reifies: false,
            twin_transfers: Vec::new(),
            frame_register_count: facts.frame_register_count,
            variables_frame: facts.variables_frame(),
            copied_into_the_frame: Vec::new(),
            entered_nil: Vec::new(),
            evaluated_block: facts.evaluated_block,
            futures_exit,
            budget_word: None,
            optimized: true,
            inlined_depth: 0,
            deepest_chain: 0,
            literal_row: None,
            operands: Vec::new(),
            result: None,
            #[cfg(test)]
            displaced: None,
            #[cfg(all(test, debug_assertions))]
            transfers_as_released: false,
        })
    }

    /// Lowers the instructions to come as those of the scope `scope`
    /// describes -- an inlined scope of optimized code, or the body's own
    /// again -- and answers the facts it lowered with before. Every
    /// template reads its scope's argument count, cells and window, with
    /// its registers numbered in the scope (`MacroAssembler::set_scope_offset`).
    pub(super) fn enter_scope(&mut self, scope: &ScopeFacts) -> ScopeFacts {
        let before = ScopeFacts {
            argument_count: self.argument_count,
            declaration_code: self.declaration_code,
            feedback_base: self.feedback_base,
            family_size: self.family_size,
            window_end: self.window_end,
            role: self.role,
            frame_register_count: self.frame_register_count,
            instruction_count: u32::try_from(self.starts.len())
                .expect("internal: a body's instructions are numbered in 32 bits"),
            inlined_depth: self.inlined_depth,
            reifies: self.reifies,
            variables_frame: self.variables_frame,
            evaluated_block: self.evaluated_block,
        };
        self.argument_count = scope.argument_count;
        self.declaration_code = scope.declaration_code;
        self.feedback_base = scope.feedback_base;
        self.family_size = scope.family_size;
        self.window_end = scope.window_end;
        self.role = scope.role;
        self.frame_register_count = scope.frame_register_count;
        self.inlined_depth = scope.inlined_depth;
        self.reifies = scope.reifies;
        self.variables_frame = scope.variables_frame;
        self.evaluated_block = scope.evaluated_block;
        // Optimized code points each jump's label at the block it enters
        // before the template that jumps (`set_start`), so a scope longer
        // than the body only needs the room.
        let count = scope.instruction_count as usize;
        while self.starts.len() < count {
            let label = self.macro_assembler.assembler().label();
            self.starts.push(label);
        }
        before
    }

    /// Makes `label` the place a template's jump to the instruction at
    /// `program_counter` goes: optimized code, whose blocks are not laid
    /// out by program counter, points it at the block the jump enters
    /// before it emits the template that jumps.
    pub(super) fn set_start(&mut self, program_counter: u32, label: Label) {
        self.starts[program_counter as usize] = label;
    }

    /// Each call's return address and the program counter of its send, as
    /// `call_send` recorded them.
    pub(super) fn take_call_returns(&mut self) -> Vec<(Label, u32)> {
        std::mem::take(&mut self.call_returns)
    }

    /// Spends `amount` instructions of the body's optimization budget
    /// (`MacroAssembler::spend_budget`), through the one data word every
    /// spend of this copy shares, before the instruction at
    /// `program_counter`, where the run-out's exit goes on, `spend` saying
    /// whether at the body's entry or at a backward jump. Clobbers the
    /// flags and the idiom scratch register.
    pub(super) fn spend_budget(&mut self, amount: u32, program_counter: u32, spend: Spend) {
        if self.optimized {
            return;
        }
        let word = match self.budget_word {
            Some(word) => word,
            None => {
                let word = self.macro_assembler.take_body_words(1);
                self.budget_word = Some(word);
                word
            }
        };
        self.macro_assembler
            .spend_budget(word, amount, program_counter, spend);
    }

    /// The instructions a backward jump from the instruction being lowered
    /// to `target` spends: the loop's, the jump's own included.
    fn back_jump_distance(&self, target: u32) -> u32 {
        back_jump_distance(self.program_counter, target)
    }

    /// A jump to the instruction at `target`. A backward one closes a
    /// loop, so it polls first, as the interpreter's backward jump tests
    /// the safepoint, so that a loop that makes no send still reaches one;
    /// its poll exits at `target`, where the interpreter takes the
    /// safepoint (`vm::run_stretch`'s `jump_to!`).
    pub(super) fn jump_to(&mut self, target: u32) {
        if target <= self.program_counter {
            self.macro_assembler.count_back_edge();
            self.spend_budget(self.back_jump_distance(target), target, Spend::BackJump);
            self.macro_assembler.poll(target);
        }
        let label = self.starts[target as usize];
        self.macro_assembler.assembler().jump(label);
    }

    /// A jump to the instruction at `target` when `condition` holds, a
    /// backward one polling as `jump_to`'s does; the code falls through
    /// when it does not hold. A backward jump's poll lies after the last
    /// instruction (`emit_backward_branches`), so that the branch not
    /// taken costs what a forward one's does.
    pub(super) fn jump_to_if(&mut self, condition: Condition, target: u32) {
        let mut branches = Branches {
            starts: &self.starts,
            backward_branches: &mut self.backward_branches,
            program_counter: self.program_counter,
            optimized: self.optimized,
        };
        branches.jump_if(&mut self.macro_assembler, condition, target);
    }

    /// The backward jumps `jump_to_if` set aside, each bound and taken.
    fn emit_backward_branches(&mut self) {
        if !self.backward_branches.is_empty() {
            self.macro_assembler.mark_out_of_line();
        }
        for (label, target, distance) in std::mem::take(&mut self.backward_branches) {
            self.macro_assembler.assembler().bind(label);
            self.macro_assembler.count_back_edge();
            // The jump's own instruction, the one the code after it
            // stands at.
            self.program_counter = target + distance - 1;
            self.spend_budget(distance, target, Spend::BackJump);
            self.macro_assembler.poll(target);
            let start = self.starts[target as usize];
            self.macro_assembler.assembler().jump(start);
        }
    }

    /// The scratch registers a template takes: the two a division fixes,
    /// then three others in the roles' order.
    pub(super) fn registers(&self) -> TemplateRegisters {
        let [dividend, remainder, first, second, third] =
            self.macro_assembler.roles().template_registers();
        TemplateRegisters {
            dividend,
            remainder,
            first,
            second,
            third,
        }
    }

    /// Where the instruction being lowered finds the value of the frame's
    /// register `register`: where optimized code keeps it (`operands`), or
    /// the register's own word -- which optimized code reads of the frame's
    /// header and of its own arguments alone.
    pub(super) fn operand(&self, register: u16) -> Operand {
        #[cfg(test)]
        if let Some(displaced) = &self.displaced {
            return displaced.operand(register);
        }
        let slot = self.macro_assembler.frame_operand_slot(register);
        let held = self.operands.iter().find(|(held, _)| *held == slot.0);
        let Some((_, operand)) = held else {
            debug_assert!(
                !self.optimized || slot.0 < self.argument_count + crate::bytecode::HEADER_REGISTERS,
                "internal: optimized code reads register {} where no operand names it",
                slot.0
            );
            return Operand::Slot(slot);
        };
        #[cfg(test)]
        if slot.0 != register && matches!(operand, Operand::Register(_)) {
            super::operand_tests::note_inlined_register_operand();
        }
        *operand
    }

    /// Where the instruction being lowered puts its result, the frame's
    /// register `register`: where optimized code keeps the value (`result`),
    /// or the register's own word.
    pub(super) fn result_operand(&self, register: u16) -> Operand {
        #[cfg(test)]
        if let Some(displaced) = &self.displaced {
            return displaced.operand(register);
        }
        let slot = self.macro_assembler.frame_operand_slot(register);
        match self.result {
            Some((written, place)) if written == slot.0 => place,
            _ => {
                debug_assert!(
                    !self.optimized,
                    "internal: optimized code writes register {} where no result names it",
                    slot.0
                );
                Operand::Slot(slot)
            }
        }
    }

    /// The receiver of the code being lowered: its frame's header word.
    pub(super) fn receiver_operand(&self) -> Operand {
        self.operand(crate::heap::Heap::receiver_register(self.argument_count))
    }

    /// The closure the block being lowered runs: its frame's header word.
    pub(super) fn closure_operand(&self) -> Operand {
        self.operand(crate::heap::Heap::operand_register(self.argument_count))
    }

    /// The current class of the code being lowered: its frame's header
    /// word.
    pub(super) fn current_class_operand(&self) -> Operand {
        self.operand(crate::heap::Heap::current_class_register(
            self.argument_count,
        ))
    }

    /// `IntegerBinary`: `integer_into`'s `SmallInteger` fast path
    /// (`MacroAssembler::small_integer_operation`) on the frame's `left`
    /// and `right`. Every case it declines jumps to `target` before the
    /// destination is written, so the send there runs on the operands as
    /// they were.
    fn integer_binary(
        &mut self,
        operation: IntegerOperation,
        destination: u16,
        left: u16,
        right: u16,
        target: u32,
    ) {
        let registers = self.registers();
        // The left operand sits where a division wants its dividend.
        let integer_registers = IntegerRegisters {
            left: registers.dividend,
            right: registers.first,
            remainder: registers.remainder,
            first_spare: registers.second,
            second_spare: registers.third,
        };
        let (left, right) = (self.operand(left), self.operand(right));
        let destination = self.result_operand(destination);
        self.macro_assembler
            .load_operand(integer_registers.left, left);
        self.macro_assembler
            .load_operand(integer_registers.right, right);
        let BodyAssembler {
            macro_assembler,
            starts,
            backward_branches,
            program_counter,
            optimized,
            ..
        } = self;
        let mut branches = Branches {
            starts,
            backward_branches,
            program_counter: *program_counter,
            optimized: *optimized,
        };
        let result = macro_assembler.small_integer_operation(
            operation.into(),
            integer_registers,
            KnownSmallIntegers::default(),
            &mut |macro_assembler, condition| branches.jump_if(macro_assembler, condition, target),
        );
        self.macro_assembler.store_operand(destination, result);
    }

    /// `BranchIfFalse` and `BranchIfTrue`: to `target` when the frame's
    /// `register` holds `boolean`, on otherwise -- a non-Boolean included,
    /// which the instruction before has sent elsewhere
    /// (`vm::run_stretch`'s arms over `boolean_in`).
    fn branch_if(&mut self, register: u16, boolean: bool, target: u32) {
        let value = self.registers().first;
        let register = self.operand(register);
        self.macro_assembler.load_operand(value, register);
        self.macro_assembler
            .assembler()
            .compare_immediate(value, boolean_word(boolean));
        self.jump_to_if(Condition::Equal, target);
    }

    /// `JumpIfNotBoolean`: on when the frame's `register` holds either
    /// Boolean, to `target` otherwise, where the non-Boolean is
    /// signalled.
    fn jump_if_not_boolean(&mut self, register: u16, target: u32) {
        let value = self.registers().first;
        let register = self.operand(register);
        self.macro_assembler.load_operand(value, register);
        let assembler = self.macro_assembler.assembler();
        let boolean = assembler.label();
        assembler.compare_immediate(value, boolean_word(true));
        assembler.jump_if(Condition::Equal, boolean);
        assembler.compare_immediate(value, boolean_word(false));
        self.jump_to_if(Condition::NotEqual, target);
        self.macro_assembler.assembler().bind(boolean);
    }

    /// The frame's `destination :=` its `source`: `copy_register`.
    fn copy(&mut self, destination: u16, source: u16) {
        let value = self.registers().first;
        let (source, destination) = (self.operand(source), self.result_operand(destination));
        self.macro_assembler.load_operand(value, source);
        self.macro_assembler.store_operand(destination, value);
    }

    /// The frame's `destination :=` `immediate`: `load_literal_into` for a
    /// literal whose value is the word itself.
    fn load_immediate(&mut self, destination: u16, immediate: Immediate) {
        let value = self.registers().first;
        self.macro_assembler
            .load_immediate_word(value, immediate.bits());
        let destination = self.result_operand(destination);
        self.macro_assembler.store_operand(destination, value);
    }

    /// The frame's `destination :=` its receiver: `load_self_into`.
    fn load_self(&mut self, destination: u16) {
        let value = self.registers().first;
        let (receiver, destination) = (self.receiver_operand(), self.result_operand(destination));
        self.macro_assembler.load_operand(value, receiver);
        self.macro_assembler.store_operand(destination, value);
    }

    /// `MakeVector`: `make_vector_into`'s `Array` of `size` nils, bumped
    /// inline in eden or, past the bump's limit, placed by the allocation
    /// leaf as the interpreter's cold path places it, then filled, its
    /// word the result. Nothing declines or exits, so the store comes last
    /// only by the order of the work.
    fn make_vector(&mut self, operands: Operands<'_>, size: u16) {
        let registers = self.registers();
        let (object, header, class_word) = (registers.first, registers.second, registers.third);
        let word_count = usize::from(size) + 1;
        let macro_assembler = &mut self.macro_assembler;
        let (slow, filled) = (
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
        );
        macro_assembler.load_array_header_and_class(header, class_word, word_count);
        macro_assembler.bump_allocate(
            object,
            ObjectSize::Constant(word_count),
            header,
            class_word,
            slow,
        );
        macro_assembler.assembler().bind(filled);
        macro_assembler.nil_fill(object, 0, usize::from(size));
        macro_assembler.store_operand(operands.destination(), object);
        macro_assembler.call_leaf_out_of_line(
            slow,
            Leaf::Allocate.index(),
            [
                LeafArgument::Immediate(word_count as u64),
                LeafArgument::Register(header),
                LeafArgument::Register(class_word),
            ],
            object,
            filled,
        );
    }

    /// `MakeArray`: `make_array_into`'s `Array` of the operands read, in
    /// order, allocated as `make_vector`'s, its word the result. The
    /// elements are loaded one by one, every template register in use, and
    /// stored with no barrier, as `Heap::allocate_array_from_registers`
    /// stores them: the object is new, young, or old and born remembered.
    /// Nothing declines or exits.
    fn make_array(&mut self, operands: Operands<'_>) {
        let registers = self.registers();
        let (object, header, class_word) = (registers.first, registers.second, registers.third);
        let (address, element) = (registers.dividend, registers.remainder);
        let word_count = operands.reads.len() + 1;
        let fields = crate::heap::Heap::machine_layout().fields_displacement;
        let macro_assembler = &mut self.macro_assembler;
        let (slow, placed) = (
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
        );
        macro_assembler.load_array_header_and_class(header, class_word, word_count);
        macro_assembler.bump_allocate(
            object,
            ObjectSize::Constant(word_count),
            header,
            class_word,
            slow,
        );
        macro_assembler.assembler().bind(placed);
        if !operands.reads.is_empty() {
            let object_space = macro_assembler.roles().object_space;
            macro_assembler.assembler().move_register(address, object);
            macro_assembler.assembler().add(address, object_space);
        }
        for (position, operand) in operands.reads.iter().enumerate() {
            let displacement = i32::try_from(position)
                .ok()
                .and_then(|position| position.checked_mul(8))
                .and_then(|bytes| bytes.checked_add(fields))
                .expect("internal: an array literal's elements lie within 2 GiB of its start");
            macro_assembler.load_operand(element, *operand);
            macro_assembler.assembler().store(
                ns_assembler::Width::Word64,
                ns_assembler::Memory {
                    base: address,
                    displacement,
                },
                element,
            );
        }
        macro_assembler.store_operand(operands.destination(), object);
        macro_assembler.call_leaf_out_of_line(
            slow,
            Leaf::Allocate.index(),
            [
                LeafArgument::Immediate(word_count as u64),
                LeafArgument::Register(header),
                LeafArgument::Register(class_word),
            ],
            object,
            placed,
        );
    }

    /// `CompleteInstance`: `vm::complete_instance`'s clearing of the
    /// under-construction mark of the instance read, inline
    /// (`MacroAssembler::complete_instance`), on a copy of its word, which
    /// the idiom clobbers. It has no result and neither declines nor exits.
    fn complete_instance(&mut self, operands: Operands<'_>) -> Lowering {
        let [instance] = operands.read();
        let registers = self.registers();
        let (value, header) = (registers.first, registers.second);
        let macro_assembler = &mut self.macro_assembler;
        macro_assembler.load_operand(value, instance);
        macro_assembler.complete_instance(value, header);
        Lowering::Template
    }

    /// `AllocateInstance`: `allocate_instance_into`'s fresh instance of the
    /// class object the factory runs on, the receiver read, bumped inline
    /// in eden and every field nil, its word the result, where
    /// `allocate_for_factory` would make it with
    /// `Heap::allocate_instance_with`: the receiver a class object whose
    /// builtin field and value class refusal are nil, read afresh at every
    /// instantiation, and whose application's row records a header word
    /// (`MacroAssembler::load_instance_header`). Everything else -- a
    /// builtin's own instances, a refusal, an overflowing count, a bump
    /// past eden's limit -- is the generic leaf's, which runs the
    /// interpreter's `allocate_instance` on the receiver and answers the
    /// instance, or refuses, at which the template exits with nothing
    /// written, so that the interpreter raises the error. The VM mirror's
    /// class is a builtin, so it never takes the inline path.
    fn allocate_instance(&mut self, operands: Operands<'_>) -> Lowering {
        let [receiver] = operands.read();
        let layout = crate::heap::Heap::machine_layout();
        // The header's count is below the overflow mark, so the block lies
        // below the large-object threshold, which the inline bump of a
        // size in a register requires.
        let largest = usize::try_from(layout.word_count_overflow - 1)
            .expect("internal: the overflow mark is a small count");
        assert!(
            crate::heap::Heap::machine_block(largest).inline,
            "internal: an instance whose header holds its count is bumped inline"
        );
        let registers = self.registers();
        let (object, header, class_word) = (registers.first, registers.second, registers.third);
        let (bytes, end) = (registers.dividend, registers.remainder);
        let program_counter = self.program_counter;
        let macro_assembler = &mut self.macro_assembler;
        let (slow, allocated) = (
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
        );
        macro_assembler.load_operand(class_word, receiver);
        macro_assembler.jump_unless_object(class_word, slow);
        macro_assembler.load_instance_header(class_word, header, slow);
        // The block's bytes: the header's count of the words after it, and
        // the header itself.
        let assembler = macro_assembler.assembler();
        assembler.move_register(bytes, header);
        assembler.shift_right_logical(bytes, layout.word_count_shift);
        assembler.add_immediate(bytes, 1);
        assembler.shift_left(bytes, WORD_SHIFT);
        macro_assembler.bump_allocate(
            object,
            ObjectSize::Register(bytes),
            header,
            class_word,
            slow,
        );
        macro_assembler.nil_fill_block(object, bytes, end);
        macro_assembler.assembler().bind(allocated);
        macro_assembler.store_operand(operands.destination(), object);
        macro_assembler.call_instruction_leaf_out_of_line(
            slow,
            instruction_leaf(Leaf::Step, class_word, program_counter),
            LeafAnswer::Register(object),
            program_counter,
            allocated,
        );
        Lowering::Template
    }

    /// `LoadEnclosingObject`: the result §3.3's enclosing object at lexical
    /// `depth` of the receiver and the current class read, in that order
    /// (`MacroAssembler::load_enclosing_object`), as
    /// `load_enclosing_object_into` finds it. A body-less declaration's own
    /// code walks out from its declaration's scope, which the generic leaf
    /// does from the same two values
    /// (`interpreter::sends::declaration_enclosing_object`) and never
    /// refuses.
    fn load_enclosing_object(&mut self, operands: Operands<'_>, depth: u16) -> Lowering {
        let [receiver, current_class] = operands.read();
        let registers = self.registers();
        let value = registers.first;
        let declaration_code = self.declaration_code;
        let program_counter = self.program_counter;
        let macro_assembler = &mut self.macro_assembler;
        if !declaration_code {
            macro_assembler.load_enclosing_object(value, receiver, current_class, depth);
            macro_assembler.store_operand(operands.destination(), value);
            return Lowering::Template;
        }
        let class = macro_assembler.operand_in_register(current_class, registers.second);
        let receiver = macro_assembler.operand_in_register(receiver, value);
        macro_assembler.call_instruction_leaf(InstructionLeaf {
            handed: [Some(HandedOperand::Register(class)), None],
            ..instruction_leaf(Leaf::Step, receiver, program_counter)
        });
        let answer = macro_assembler.roles().leaf_result;
        macro_assembler.store_operand(operands.destination(), answer);
        Lowering::Template
    }

    /// `LoadVector`: `load_vector_into`, the result element `index` of the
    /// indirection vector read. An operand that is no `Array` with that
    /// element exits before anything is written, and the interpreter
    /// raises the error (`interpreter::locals::load_vector`).
    fn load_vector(&mut self, operands: Operands<'_>, index: u16) {
        let [vector] = operands.read();
        let registers = self.registers();
        let (object, element) = (registers.first, registers.second);
        let displacement = element_displacement(index);
        let program_counter = self.program_counter;
        let macro_assembler = &mut self.macro_assembler;
        let failed = macro_assembler.assembler().label();
        macro_assembler.load_operand(object, vector);
        macro_assembler.check_array_index(object, index, element, failed);
        let object_space = macro_assembler.roles().object_space;
        let assembler = macro_assembler.assembler();
        assembler.add(object, object_space);
        assembler.load(
            ns_assembler::Width::Word64,
            element,
            ns_assembler::Memory {
                base: object,
                displacement,
            },
        );
        macro_assembler.store_operand(operands.destination(), element);
        macro_assembler.exit_at(failed, ExitKind::Reexecute, program_counter);
    }

    /// `StoreVector`: `store_vector`, element `index` of the indirection
    /// vector read first `:=` the source read second, through the write
    /// barrier, since the vector may be old and the value young. An
    /// operand that is no `Array` with that element exits before anything
    /// is written -- the source is read only after the check, as the
    /// interpreter reads it -- and the interpreter raises the error.
    fn store_vector(&mut self, operands: Operands<'_>, index: u16) {
        let [vector, source] = operands.read();
        let registers = self.registers();
        let scratch = registers.third;
        let displacement = element_displacement(index);
        let program_counter = self.program_counter;
        let macro_assembler = &mut self.macro_assembler;
        let failed = macro_assembler.assembler().label();
        let object = macro_assembler.operand_in_register(vector, registers.first);
        macro_assembler.check_array_index(object, index, scratch, failed);
        let value = macro_assembler.operand_in_register(source, registers.second);
        macro_assembler.store_with_barrier(object, displacement, value, scratch);
        macro_assembler.exit_at(failed, ExitKind::Reexecute, program_counter);
    }

    /// The start of every own-slot instruction's template -- `InitializeSlot`,
    /// `InitializeSlotProvisionally`, `LoadOwnSlot` and
    /// `ReturnSlotIfFilled` -- which address `own_index`, mixin-relative,
    /// in `receiver` with no send: `interpreter::locals::check_own_slots`,
    /// then the field's address (`MacroAssembler::load_own_slot_address`).
    /// The hot path compares the receiver's guard with the frame's
    /// (`MacroAssembler::check_own_slot_guard`); any other receiver goes to
    /// `Leaf::OwnSlots` out of line with the level the frame was entered
    /// at, which runs the cold check and answers the receiver's guard. The
    /// template records it, after which the compare is made again and
    /// holds, or exits where the leaf refused, so that the interpreter
    /// raises the error. Answers the receiver's and the address's
    /// registers and the label a field the receiver lacks jumps to, which
    /// the caller binds to an exit that re-executes the instruction, and
    /// `registers.second` is free again; `None`, nothing emitted, for an
    /// index no displacement holds, which only a crafted image's code has.
    fn own_slot(
        &mut self,
        receiver: Operand,
        own_index: u32,
        registers: TemplateRegisters,
    ) -> Option<(Register, Register, Label)> {
        let own_index = i32::try_from(own_index).ok()?;
        let (spare, address) = (registers.second, registers.third);
        let program_counter = self.program_counter;
        let argument_count = self.argument_count;
        let macro_assembler = &mut self.macro_assembler;
        let words = macro_assembler.own_slot_words(argument_count);
        let assembler = macro_assembler.assembler();
        let (start, cold, failed) = (assembler.label(), assembler.label(), assembler.label());
        assembler.bind(start);
        let receiver = macro_assembler.operand_in_register(receiver, registers.first);
        macro_assembler.check_own_slot_guard(words, receiver, spare, cold);
        macro_assembler.load_own_slot_address(words, own_index, receiver, address, spare, failed);
        macro_assembler.call_instruction_leaf_out_of_line(
            cold,
            InstructionLeaf {
                handed: [
                    Some(HandedOperand::EnteredLevel {
                        word: words.entered_level,
                        through: spare,
                    }),
                    None,
                ],
                ..instruction_leaf(Leaf::OwnSlots, receiver, program_counter)
            },
            LeafAnswer::RecordedGuard(words.guard),
            program_counter,
            start,
        );
        Some((receiver, address, failed))
    }

    /// `InitializeSlot` and `InitializeSlotProvisionally`: the source read
    /// second stored into the own slot `own_index` of the receiver read
    /// first
    /// (`vm::initialize_slot`, `vm::initialize_slot_provisionally`),
    /// through the write barrier, since the receiver may be old and the
    /// value young. `InitializeSlot` first asks §3.1.1's check of a
    /// value's slot (`value_check`), which only an object stored into a
    /// slot of a value class's instance can fail (`check_value_slot`):
    /// such a store is the generic leaf's, which runs the interpreter's own
    /// `initialize_checked_slot` on the two and the level the frame was
    /// entered at and, where that refuses -- a value that is no value, or a
    /// future, which the interpreter forces first -- has the template exit,
    /// nothing written, so that the interpreter takes its error or future
    /// path (`vm::initialize_slot_refused`). A future stored into any
    /// other slot is stored as it is, as the interpreter stores it.
    fn initialize_slot(
        &mut self,
        operands: Operands<'_>,
        own_index: u32,
        value_check: bool,
    ) -> Lowering {
        let [receiver, source] = operands.read();
        let registers = self.registers();
        let Some((receiver, address, failed)) = self.own_slot(receiver, own_index, registers)
        else {
            return Lowering::Exit;
        };
        let scratch = registers.second;
        let program_counter = self.program_counter;
        let layout = crate::heap::Heap::machine_layout();
        let words = self.macro_assembler.own_slot_words(self.argument_count);
        let macro_assembler = &mut self.macro_assembler;
        let (store, done, checked) = (
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
        );
        let value = macro_assembler.operand_in_register(source, registers.dividend);
        if value_check {
            let assembler = macro_assembler.assembler();
            assembler.test_immediate(value, layout.tag_mask);
            assembler.jump_if(Condition::NotEqual, store);
            macro_assembler.jump_if_value_slots(receiver, scratch, checked);
        }
        macro_assembler.assembler().bind(store);
        macro_assembler.store_with_barrier_at(
            receiver,
            ns_assembler::Memory {
                base: address,
                displacement: layout.fields_displacement,
            },
            value,
            scratch,
        );
        macro_assembler.assembler().bind(done);
        macro_assembler.exit_at(failed, ExitKind::Reexecute, program_counter);
        if value_check {
            macro_assembler.call_checking_leaf_out_of_line(
                checked,
                InstructionLeaf {
                    handed: [
                        Some(HandedOperand::Register(receiver)),
                        Some(HandedOperand::EnteredLevel {
                            word: words.entered_level,
                            through: scratch,
                        }),
                    ],
                    ..instruction_leaf(Leaf::Step, value, program_counter)
                },
                program_counter,
                done,
            );
        }
        Lowering::Template
    }

    /// `LoadOwnSlot`: the result the own slot `own_index` of the receiver
    /// read (`interpreter::locals::load_own_slot`).
    fn load_own_slot(&mut self, operands: Operands<'_>, own_index: u32) -> Lowering {
        let [receiver] = operands.read();
        let registers = self.registers();
        let Some((_, address, failed)) = self.own_slot(receiver, own_index, registers) else {
            return Lowering::Exit;
        };
        let value = registers.second;
        let program_counter = self.program_counter;
        let fields = crate::heap::Heap::machine_layout().fields_displacement;
        let macro_assembler = &mut self.macro_assembler;
        macro_assembler.assembler().load(
            ns_assembler::Width::Word64,
            value,
            ns_assembler::Memory {
                base: address,
                displacement: fields,
            },
        );
        macro_assembler.store_operand(operands.destination(), value);
        macro_assembler.exit_at(failed, ExitKind::Reexecute, program_counter);
        Lowering::Template
    }

    /// `ReturnSlotIfFilled`: a lazy slot's getter returns the own slot
    /// `own_index` of the receiver read as `Return` returns a value once the
    /// slot is filled, anything but `nil`
    /// (`interpreter::locals::filled_own_slot`), and goes on to compute it
    /// otherwise. Code that may reify its frame leaves a filled slot's return
    /// from a reified frame to the interpreter, whose pop divorces it, having
    /// stored nothing: a getter's first instruction runs on a reified frame
    /// only once a stop reified it there, so that every return machine code
    /// makes leaves its frame unreified, whatever frame it is
    /// (`r[vm.machine.reify-only-in-twin]`).
    fn return_slot_if_filled(&mut self, operands: Operands<'_>, own_index: u32) -> Lowering {
        let [receiver] = operands.read();
        let registers = self.registers();
        let Some((_, address, failed)) = self.own_slot(receiver, own_index, registers) else {
            return Lowering::Exit;
        };
        let program_counter = self.program_counter;
        let layout = crate::heap::Heap::machine_layout();
        let macro_assembler = &mut self.macro_assembler;
        let value = macro_assembler.roles().leaf_result;
        let assembler = macro_assembler.assembler();
        let unfilled = assembler.label();
        assembler.load(
            ns_assembler::Width::Word64,
            value,
            ns_assembler::Memory {
                base: address,
                displacement: layout.fields_displacement,
            },
        );
        assembler.compare_immediate(value, layout.nil_word);
        assembler.jump_if(Condition::Equal, unfilled);
        if self.reifies {
            sends::exit_if_reified(&mut self.macro_assembler, self.argument_count, failed);
        }
        sends::return_loaded(self);
        let macro_assembler = &mut self.macro_assembler;
        macro_assembler.assembler().bind(unfilled);
        macro_assembler.exit_at(failed, ExitKind::Reexecute, program_counter);
        Lowering::Transfer
    }

    /// `NonLocalReturn`: a jump to the cut stub
    /// (`stubs::assemble_cut_stub`), handed the program counter and where it
    /// comes back to, which it does only when the cut cannot carry the
    /// return out, having changed nothing, and then an exit that re-executes
    /// the instruction, so that the interpreter's unwinder carries it. In a
    /// block the operands are the closure the frame runs and the value
    /// returned, both handed over in the machine words, so that the cut reads
    /// neither from the frame. Nothing is stored into the frame: the cut
    /// records the program counter of a frame it divorces. A jump, since a
    /// call would push past the frame; the address it comes back to is
    /// recorded nowhere: the stub hands its leaves this frame in a register
    /// and they walk from its own return address outwards, no leaf of
    /// it runs Newspeak code or can collect, and it comes back only for
    /// the exit, which hands over an address of its own.
    fn non_local_return(&mut self, operands: Operands<'_>) -> Lowering {
        let program_counter = self.program_counter;
        let TemplateRegisters { first, second, .. } = self.registers();
        let macro_assembler = &mut self.macro_assembler;
        let roles = macro_assembler.roles();
        // The operand of any other body's frame is no closure and may never
        // have been written; the cut answers its exit by the body alone.
        if self.role == BodyRole::Block {
            let [closure, value] = operands.read();
            let handed = [
                macro_assembler.operand_in_register(closure, first),
                macro_assembler.operand_in_register(value, second),
            ];
            macro_assembler.hand_leaf_operands(handed);
        }
        let stub = macro_assembler.block_word(super::stubs::BlockWord::CutStub);
        let assembler = macro_assembler.assembler();
        let declined = assembler.label();
        assembler.move_immediate(roles.leaf_result, u64::from(program_counter));
        assembler.load_label_address(roles.return_address, declined, 0);
        assembler.load(ns_assembler::Width::Word64, roles.idiom_scratch, stub);
        macro_assembler.annotate(Annotation::Stub(super::stubs::BlockWord::CutStub.name()));
        let assembler = macro_assembler.assembler();
        assembler.jump_register(roles.idiom_scratch);
        assembler.bind(declined);
        macro_assembler.exit(ExitKind::Reexecute, program_counter);
        Lowering::Transfer
    }

    /// A send's call of the code at the address in `target`, recorded so
    /// that its return address -- the address right after the `call`,
    /// which the callee's frame keeps and the exit's walk finds there --
    /// maps back to the send being lowered
    /// (`ProgramCounterMap::program_counter_of_return`). Every call a
    /// send's template emits goes through here, so none is left unmapped.
    /// A send in an inlined scope of optimized code adds its depth to the
    /// depth count for the call's length, so that the callee's push
    /// compares and counts as the interpreter's would with every scope an
    /// activation (`docs/design/execution.md`, "Safepoints and the depth
    /// limit"): an exit above the call materializes them, counted already,
    /// and the call's return takes them off. Clobbers the flags and the
    /// idiom scratch register when it adds anything.
    pub(super) fn call_send(&mut self, target: Register, annotation: Option<Annotation>) {
        let depth = i32::from(self.inlined_depth);
        self.macro_assembler.adjust_depth_count(depth);
        let return_address = self.macro_assembler.call_returning(target, annotation);
        self.call_returns
            .push((return_address, self.program_counter));
        self.macro_assembler.adjust_depth_count(-depth);
    }

    /// What every lowering of the instruction being lowered ends with, as
    /// `lower`'s arm decided it: nothing more for a template, the leaf's
    /// call and an exit that re-executes the instruction on any answer but
    /// 0 for a leaf, the exit for an exit.
    pub(super) fn finish_lowering(&mut self, lowering: Lowering) {
        let program_counter = self.program_counter;
        match lowering {
            Lowering::Template | Lowering::Transfer => {}
            Lowering::Leaf { leaf, arguments } => {
                let macro_assembler = &mut self.macro_assembler;
                macro_assembler.call_leaf(leaf, arguments);
                let answer = macro_assembler.roles().leaf_result;
                macro_assembler.assembler().compare_immediate(answer, 0);
                macro_assembler.exit_if(Condition::NotEqual, ExitKind::Reexecute, program_counter);
            }
            Lowering::Exit => {
                self.macro_assembler
                    .exit(ExitKind::Reexecute, program_counter);
            }
        }
    }

    /// `LoadLiteral` of a literal made once: the result the object of its
    /// row of the literal table, as `vm::load_literal_into` reads it. A row
    /// not filled calls the step leaf out of line, the template's miss,
    /// which makes the literal and fills its row as the interpreter does
    /// (`interpreter::literals::literal_object`) and answers the object,
    /// never refusing; a body the table has no room for (`literal_row`
    /// `None`) calls it at every evaluation.
    fn load_literal(&mut self, operands: Operands<'_>) {
        let word = self.registers().first;
        let program_counter = self.program_counter;
        let row = self.literal_row;
        let macro_assembler = &mut self.macro_assembler;
        let arguments = leaf_arguments(LeafArgument::Immediate(0), program_counter);
        let Some(row) = row else {
            macro_assembler.call_leaf(Leaf::Step.index(), arguments);
            let answer = macro_assembler.roles().leaf_result;
            macro_assembler.store_operand(operands.destination(), answer);
            return;
        };
        let (empty, loaded) = (
            macro_assembler.assembler().label(),
            macro_assembler.assembler().label(),
        );
        macro_assembler.load_literal_row(word, row, empty);
        macro_assembler.assembler().bind(loaded);
        macro_assembler.store_operand(operands.destination(), word);
        macro_assembler.call_leaf_out_of_line(empty, Leaf::Step.index(), arguments, word, loaded);
    }

    /// `CheckAppliedClause`: the generic leaf's, which asks the class read,
    /// the current class, whether the check holds
    /// (`Mutator::clause_verified`); where it does not, the exit after the
    /// call has the interpreter raise the error.
    fn check_applied_clause(&mut self, operands: Operands<'_>) -> Lowering {
        let [current_class] = operands.read();
        let class = self.registers().first;
        let class = self
            .macro_assembler
            .operand_in_register(current_class, class);
        Lowering::Leaf {
            leaf: Leaf::Step.index(),
            arguments: leaf_arguments(LeafArgument::Register(class), self.program_counter),
        }
    }
}

/// The call of the instruction at `program_counter`'s own leaf `leaf` with
/// the operand `operand` holds and no further one.
pub(super) fn instruction_leaf(
    leaf: Leaf,
    operand: Register,
    program_counter: u32,
) -> InstructionLeaf {
    InstructionLeaf {
        leaf: leaf.index(),
        arguments: leaf_arguments(LeafArgument::Register(operand), program_counter),
        handed: [None; LEAF_OPERAND_COUNT],
    }
}

/// The arguments of an instruction's own leaf: the operand it takes first,
/// and the program counter and an address in the code, which name the
/// instruction and its body to the leaf and to the profile
/// (`leaves::counting`).
pub(super) fn leaf_arguments(operand: LeafArgument, program_counter: u32) -> [LeafArgument; 3] {
    [
        operand,
        LeafArgument::Immediate(u64::from(program_counter)),
        LeafArgument::CodeAddress,
    ]
}

/// The displacement of an `Array`'s element `index` from its offset.
fn element_displacement(index: u16) -> i32 {
    crate::heap::Heap::machine_layout().fields_displacement + i32::from(index) * 8
}

/// The word of `true` or `false`, as an immediate operand.
fn boolean_word(boolean: bool) -> i32 {
    i32::try_from(Immediate::boolean(boolean).bits())
        .expect("internal: a Boolean's word is a small constant")
}

/// Whether the generic leaf may load `literal`, one made once for its row
/// of the literal table (`interpreter::literals::made_once`) and that
/// cannot fail. A literal that raises an error, and a
/// `SmallInteger` literal outside 61 bits, which no lowering makes and
/// `Value::small_integer` refuses with a panic a leaf could not unwind
/// from, are left to the interpreter.
fn allocated_literal(literal: &Literal) -> bool {
    match literal {
        Literal::String(_) | Literal::Symbol(_) | Literal::LargeInteger(_) | Literal::Float(_) => {
            true
        }
        Literal::Nil
        | Literal::Boolean(_)
        | Literal::SmallInteger(_)
        | Literal::UnresolvedIdentifier(_)
        | Literal::BodyTooLarge(_)
        | Literal::Unbuilt(_) => false,
    }
}

/// Compiles `code` with `macro_assembler`, its sends' cells found from
/// `feedback_base`, as the `copy` of the body it is: for the lean body,
/// the prologue a compiled call enters at; then each instruction in turn,
/// at a label whose offset the program-counter map records, and after the
/// code the body's data words -- the lean body's transfers, the twin's
/// closure sites (`MacroAssembler::take_body_words`).
pub(crate) fn compile(
    code: &CompiledCode,
    mut macro_assembler: MacroAssembler,
    feedback_base: FeedbackBase,
    literal_base: Option<u32>,
    role: BodyRole,
    futures_exit: bool,
    copy: BodyCopy,
) -> Result<BaselineBody, Refusal> {
    // A program counter of the map, and an exit's, is a `u32`; the bound
    // is the zone's layout's, which a later stage's tables index by
    // `u16`.
    let count =
        u16::try_from(code.instruction_count()).map_err(|_| Refusal::TooManyInstructions)?;
    let annotating = macro_assembler.is_annotating();
    let layout = FrameLayout::of_registers(sends::window_end(code).into());
    macro_assembler.set_frame_layout(layout);
    let starts = (0..count)
        .map(|_| macro_assembler.assembler().label())
        .collect();
    let facts = BodyFacts::of_code(code);
    let mut body = BodyAssembler {
        macro_assembler,
        starts,
        argument_count: code.argument_count,
        program_counter: 0,
        declaration_code: code.is_declaration_code(),
        backward_branches: Vec::new(),
        call_returns: Vec::new(),
        feedback_base,
        family_size: code.family_size,
        window_end: sends::window_end(code),
        role,
        reifies: copy == BodyCopy::Twin,
        twin_transfers: Vec::new(),
        frame_register_count: code.frame_register_count(),
        variables_frame: facts.variables_frame(),
        copied_into_the_frame: (0..facts.copied_count).collect(),
        entered_nil: sends::named_past_copied(&facts, role).collect(),
        evaluated_block: facts.evaluated_block,
        futures_exit,
        budget_word: None,
        optimized: false,
        inlined_depth: 0,
        deepest_chain: 0,
        literal_row: None,
        operands: Vec::new(),
        result: None,
        #[cfg(test)]
        displaced: None,
        #[cfg(all(test, debug_assertions))]
        transfers_as_released: false,
    };
    // A method's lean body is entered by a `super` or private lexical
    // send through its dispatching entry once it has copies
    // (`targets::emit_dispatching_entry`), which goes on at its start
    // when no copy matches.
    let dispatching = (copy == BodyCopy::Lean && role == BodyRole::Method).then(|| {
        let start = body.macro_assembler.assembler().label();
        body.macro_assembler.assembler().bind(start);
        let rows_word = body.macro_assembler.take_body_words(2);
        (start, rows_word)
    });
    if copy == BodyCopy::Lean {
        // A verified entry goes on at the instruction past the run of
        // `CheckAppliedClause`, whose start every body has, a return at
        // least following the run.
        let past_checks = body.starts.get(facts.clause_checks as usize).copied();
        sends::prologue(&mut body, &facts, past_checks, None);
    }
    let mut exits = Vec::with_capacity(usize::from(count));
    let mut transfers = Vec::with_capacity(usize::from(count));
    for program_counter in 0..u32::from(count) {
        let start = body.starts[program_counter as usize];
        body.macro_assembler.assembler().bind(start);
        body.program_counter = program_counter;
        body.macro_assembler.set_program_counter(program_counter);
        // A slot a breakpoint patched hands its frame to the interpreter,
        // whose `Breakpoint` arm stops there: its template would run the
        // original past the breakpoint. Lowered as an exit before `lower`
        // sees it, since `instruction` answers the original.
        let lowering = if code.is_patched(program_counter as usize) {
            Lowering::Exit
        } else {
            body.literal_row = literal_base.and_then(|base| {
                let row = code.body().literal_row(program_counter as usize)?;
                base.checked_add(u32::try_from(row).ok()?)
            });
            let instruction = code.instruction(program_counter as usize);
            // What every lowering ends with, not a second dispatch on
            // the instruction: the instruction was decided by `lower`'s
            // arm.
            lower(&instruction, &mut body)
        };
        exits.push(lowering == Lowering::Exit);
        transfers.push(lowering == Lowering::Transfer);
        body.finish_lowering(lowering);
    }
    let exits_at_once = !reaches_before_an_exit(code, &exits, &transfers);
    body.emit_backward_branches();
    let dispatching_entry = dispatching.map(|(start, rows_word)| {
        body.macro_assembler.mark_out_of_line();
        let entry = body.macro_assembler.assembler().label();
        super::targets::emit_dispatching_entry(
            &mut body.macro_assembler,
            entry,
            start,
            rows_word,
            rows_word + 1,
        );
        (entry, rows_word)
    });
    let words = body.macro_assembler.body_words_label();
    let word_bytes =
        u32::try_from(body.macro_assembler.body_word_count() * 8).map_err(|_| Refusal::ZoneFull)?;
    let finished = body
        .macro_assembler
        .finish_annotated()
        .map_err(|error| Refusal::Unassembled(Some(error)))?;
    let assembled = finished.assembled;
    let words = words
        .and_then(|label| assembled.label_offsets[label.index()])
        .map(|start| start..start + word_bytes);
    let map = program_counter_map(&assembled, &body.starts, &body.call_returns);
    let positions = if annotating {
        positions(&map, &finished.out_of_line)
    } else {
        Vec::new()
    };
    let dispatching = dispatching_entry.map(|(entry, rows_word)| DispatchingEntry {
        entry: assembled.label_offsets[entry.index()]
            .expect("internal: the dispatching entry is bound"),
        rows_word,
        tail_word: rows_word + 1,
    });
    Ok(BaselineBody {
        code: assembled,
        map,
        exits_at_once,
        reifies: body.reifies,
        words,
        site_places: finished.site_places,
        instructions_end: finished.instructions_end,
        twin_transfers: body.twin_transfers,
        budget_word: body.budget_word,
        dispatching,
        annotations: finished.annotations,
        positions,
    })
}

/// The machine code of `code`'s first instruction alone, its operands where
/// `displaced` has them, in an inlined scope of optimized code whose
/// register 0 lies `shift` words up, or, at 0, as baseline code; then the
/// code of every other instruction, an exit at its program counter. `role`
/// is the body's. Entered at its first instruction, in a
/// frame whose slots hold the operands: those `displaced` has in machine
/// registers are loaded first.
#[cfg(test)]
pub(super) fn compile_displaced(
    code: &CompiledCode,
    macro_assembler: MacroAssembler,
    feedback_base: FeedbackBase,
    literal_base: Option<u32>,
    displaced: &super::operand_tests::Displaced,
    shift: u16,
    role: BodyRole,
) -> Result<BaselineBody, Refusal> {
    let mut body = BodyAssembler::for_optimized(
        macro_assembler,
        &BodyFacts::of_code(code),
        feedback_base,
        role,
        false,
    )?;
    body.optimized = shift > 0;
    body.macro_assembler
        .set_frame_layout(super::operand_tests::layout_of(code, shift));
    body.displaced = Some(displaced.clone());
    body.literal_row = literal_base.and_then(|base| {
        let row = code.body().literal_row(0)?;
        base.checked_add(u32::try_from(row).ok()?)
    });
    let start = body.starts[0];
    body.macro_assembler.assembler().bind(start);
    for (slot, register) in displaced.in_registers() {
        body.macro_assembler
            .load_operand(register, Operand::Slot(slot));
    }
    body.macro_assembler.set_scope_offset(shift);
    let lowering = lower(&code.instruction(0), &mut body);
    body.finish_lowering(lowering);
    // Each instruction after it is an exit, wherever the first goes on or
    // jumps to.
    for (next, program_counter) in body.starts.clone().into_iter().zip(0..).skip(1) {
        body.macro_assembler.assembler().bind(next);
        body.macro_assembler
            .exit(ExitKind::Reexecute, program_counter);
    }
    let words = body.macro_assembler.body_words_label();
    let word_bytes =
        u32::try_from(body.macro_assembler.body_word_count() * 8).map_err(|_| Refusal::ZoneFull)?;
    let finished = body
        .macro_assembler
        .finish_annotated()
        .map_err(|error| Refusal::Unassembled(Some(error)))?;
    let words = words
        .and_then(|label| finished.assembled.label_offsets[label.index()])
        .map(|start| start..start + word_bytes);
    Ok(BaselineBody {
        map: program_counter_map(&finished.assembled, &body.starts, &body.call_returns),
        code: finished.assembled,
        exits_at_once: false,
        reifies: false,
        words,
        site_places: finished.site_places,
        instructions_end: finished.instructions_end,
        twin_transfers: Vec::new(),
        budget_word: None,
        dispatching: None,
        annotations: Vec::new(),
        positions: Vec::new(),
    })
}

/// A listing's positions of a body laid out as `map` says, its code out
/// of the straight line starting at each of `out_of_line`: each
/// instruction's start in the body's own scope, `s0`, and each start of
/// code out of line, in the order of their offsets -- an instruction
/// before code out of line at the same offset, which it precedes.
fn positions(map: &ProgramCounterMap, out_of_line: &[u32]) -> Vec<(u32, Position)> {
    let mut positions: Vec<(u32, Position)> = map
        .starts()
        .iter()
        .zip(0u32..)
        .map(|(offset, program_counter)| {
            (
                *offset,
                Position::Instruction {
                    scope: 0,
                    program_counter,
                },
            )
        })
        .collect();
    positions.extend(
        out_of_line
            .iter()
            .map(|offset| (*offset, Position::OutOfLine)),
    );
    // Stable: the map's starts are ascending, and every start of code out
    // of line lies past them.
    positions.sort_by_key(|(offset, _)| *offset);
    positions
}

/// The map of a body laid out as `assembled`: each instruction's start,
/// the label of `starts` by program counter, and each call's return
/// address, a label of `call_returns` with its send's program counter.
fn program_counter_map(
    assembled: &ns_assembler::Assembled,
    starts: &[Label],
    call_returns: &[(Label, u32)],
) -> ProgramCounterMap {
    let offset_of = |label: Label| {
        assembled.label_offsets[label.index()].expect("internal: every recorded label is bound")
    };
    ProgramCounterMap::new(
        starts.iter().map(|label| offset_of(*label)).collect(),
        call_returns
            .iter()
            .map(|(label, program_counter)| CallReturn {
                machine_offset: offset_of(*label),
                program_counter: *program_counter,
            })
            .collect(),
    )
}

/// Whether the code of `code`, whose instructions at the program counters
/// `exits` marks lower to exits and `transfers` marks lower to a return or
/// a compiled send, can reach a transfer or take a backward jump before
/// its first exit: whether some instruction reachable from the first
/// through templates and leaves is a transfer or jumps back. Only such
/// code does work in machine code that pays for an entry; a body that
/// exits after a few straight-line instructions costs an entry and an
/// exit on every push. A leaf that declines exits, but is counted as
/// falling through, since it declines only what the interpreter must run.
fn reaches_before_an_exit(code: &CompiledCode, exits: &[bool], transfers: &[bool]) -> bool {
    let mut reached = vec![false; exits.len()];
    let mut pending = Vec::new();
    if let Some(first) = reached.first_mut() {
        *first = true;
        pending.push(0_u32);
    }
    while let Some(program_counter) = pending.pop() {
        if exits[program_counter as usize] {
            continue;
        }
        if transfers[program_counter as usize] {
            return true;
        }
        let instruction = code.instruction(program_counter as usize);
        for successor in successors(program_counter, &instruction) {
            if successor <= program_counter {
                return true;
            }
            if let Some(seen) = reached.get_mut(successor as usize)
                && !*seen
            {
                *seen = true;
                pending.push(successor);
            }
        }
    }
    false
}

/// The lowering of `instruction`. One of three, by what the instruction
/// may do (`docs/design/execution.md`, "The foundation and the one
/// extension point"):
///
/// 1. **A template** -- machine code written against the macro
///    assembler's idioms, never against an encoder -- for an
///    instruction whose work machine code does itself.
/// 2. **A leaf call** -- the instruction's own interpreter step, a Rust
///    function shared with `vm::run`, called through the leaf stub --
///    only for an instruction that runs
///    no Newspeak code, cannot collect and reads no other activation's
///    frame, but for the outer local of one that has registers off the stack
///    (`r[vm.machine.leaf-contract]`).
/// 3. **An exit that re-executes it** -- the frame handed to the
///    interpreter at that instruction -- for every other one. Always
///    correct, so every instruction has a lowering from the day it is
///    added.
///
/// The match has an arm per instruction and no `_` arm, so a new
/// instruction cannot compile until it chooses one, and it is the only
/// dispatch on the instruction: a template's arm emits the template
/// through `body` and answers `Lowering::Template`, a leaf's answers the
/// leaf and its operands, an exit's emits nothing.
///
/// A template leaves the frame as the interpreter's arm does, and writes
/// it only once nothing can decline or exit any more: an exit or a
/// decline hands the interpreter an instruction no part of which ran, so
/// it never applies the instruction's effect twice.
pub(super) fn lower(instruction: &Instruction, body: &mut BodyAssembler) -> Lowering {
    match instruction {
        Instruction::LoadLiteral {
            destination,
            literal,
        } => match super::immediate_literal(literal) {
            Some(immediate) => {
                body.load_immediate(*destination, immediate);
                Lowering::Template
            }
            None if allocated_literal(literal) => {
                body.load_literal(Operands {
                    reads: &[],
                    result: Some(body.result_operand(*destination)),
                });
                Lowering::Template
            }
            None => Lowering::Exit,
        },
        Instruction::LoadSelf { destination } => {
            body.load_self(*destination);
            Lowering::Template
        }
        Instruction::Move {
            destination,
            source,
        }
        | Instruction::StoreLocal {
            source,
            slot: destination,
        } => {
            body.copy(*destination, *source);
            Lowering::Template
        }
        Instruction::MakeVector { destination, size } => {
            body.make_vector(
                Operands {
                    reads: &[],
                    result: Some(body.result_operand(*destination)),
                },
                *size,
            );
            Lowering::Template
        }
        Instruction::MakeArray {
            destination,
            element_registers,
        } => {
            let elements: Vec<Operand> = element_registers
                .iter()
                .map(|register| body.operand(*register))
                .collect();
            body.make_array(Operands {
                reads: &elements,
                result: Some(body.result_operand(*destination)),
            });
            Lowering::Template
        }
        Instruction::LoadVector {
            destination,
            vector,
            index,
        } => {
            body.load_vector(
                Operands {
                    reads: &[body.operand(*vector)],
                    result: Some(body.result_operand(*destination)),
                },
                *index,
            );
            Lowering::Template
        }
        Instruction::StoreVector {
            vector,
            index,
            source,
        } => {
            body.store_vector(
                Operands {
                    reads: &[body.operand(*vector), body.operand(*source)],
                    result: None,
                },
                *index,
            );
            Lowering::Template
        }
        Instruction::Jump { target } => {
            body.jump_to(*target);
            Lowering::Template
        }
        Instruction::JumpIfNotBoolean { register, target } => {
            body.jump_if_not_boolean(*register, *target);
            Lowering::Template
        }
        Instruction::BranchIfFalse { register, target } => {
            body.branch_if(*register, false, *target);
            Lowering::Template
        }
        Instruction::BranchIfTrue { register, target } => {
            body.branch_if(*register, true, *target);
            Lowering::Template
        }
        Instruction::IntegerBinary {
            operation,
            destination,
            left,
            right,
            target,
        } => {
            body.integer_binary(*operation, *destination, *left, *right, *target);
            Lowering::Template
        }
        Instruction::SendPublic {
            selector,
            receiver_register,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => sends::send_public(
            body,
            *selector,
            *receiver_register,
            *argument_base,
            argument_sources,
            *destination,
            *call_site,
        ),
        // Only the reference lowering emits it, always uncached: an exit,
        // so that the oracle stays interpreted at its sends.
        Instruction::SendInlinable { .. } => Lowering::Exit,
        Instruction::Return { register } | Instruction::ImplicitReturn { register } => {
            sends::return_from(body, body.operand(*register))
        }
        Instruction::SendLexical {
            selector,
            depth,
            argument_base,
            argument_sources,
            destination,
            call_site,
            ..
        } => sends::send_lexical(
            body,
            *selector,
            *depth,
            *argument_base,
            argument_sources,
            *destination,
            *call_site,
        ),
        Instruction::SendSuper {
            selector,
            argument_base,
            argument_sources,
            destination,
            call_site,
            ..
        } => sends::send_super(
            body,
            *selector,
            *argument_base,
            argument_sources,
            *destination,
            *call_site,
        ),
        // A leaf-safe row's leaf through the shim -- a row's own stub
        // serves only a method whose fast path it is; a row that reads
        // frames by a call; the one that gives the frame its object in the
        // twin, which divorces it; and one the run loop runs, by an exit.
        Instruction::SendMirror {
            primitive,
            mirror_register,
            subject_register,
            argument_base,
            argument_sources,
            destination,
            failure,
        } => match mirror_entry(*primitive).machine_call {
            MachineCall::Leaf | MachineCall::Stub(_) => sends::send_mirror(
                body,
                [*mirror_register, *subject_register],
                (*argument_base, argument_sources),
                *destination,
                *failure,
            ),
            MachineCall::Standing | MachineCall::Unwinding | MachineCall::Pushing => {
                sends::call_operation(
                    body,
                    [*mirror_register, *subject_register],
                    (*argument_base, argument_sources),
                    *destination,
                    *failure,
                )
            }
            MachineCall::OwnActivation => {
                if body.reifies {
                    closures::own_activation(body, *destination)
                } else {
                    closures::transfer_to_twin(body)
                }
            }
            MachineCall::ByTheLoop => Lowering::Exit,
        },
        // The initializers' invocations, each a compiled call of the body
        // the initializer leaf decides (`sends::initialize`), the check of
        // a `<:` clause, and the lexical walk an implicit receiver makes.
        Instruction::InitializeInstance {
            instance,
            destination,
            call_site,
        } => sends::initialize(
            body,
            sends::InitializerStart::Receiver {
                instance: body.operand(*instance),
                class: body.receiver_operand(),
            },
            None,
            *destination,
            *call_site,
        ),
        Instruction::InitializeSuperclass {
            steps,
            argument_base,
            argument_sources,
            destination,
            call_site,
            ..
        } => sends::initialize(
            body,
            sends::InitializerStart::Superclass {
                steps: *steps,
                instance: body.receiver_operand(),
                current_class: body.current_class_operand(),
            },
            Some((*argument_base, argument_sources)),
            *destination,
            *call_site,
        ),
        Instruction::InitializeAppliedLevel {
            steps,
            argument_base,
            argument_sources,
            destination,
            call_site,
        } => sends::initialize(
            body,
            sends::InitializerStart::AppliedLevel {
                steps: *steps,
                instance: body.receiver_operand(),
                current_class: body.current_class_operand(),
            },
            Some((*argument_base, argument_sources)),
            *destination,
            *call_site,
        ),
        Instruction::CheckAppliedClause { .. } => body.check_applied_clause(Operands {
            reads: &[body.current_class_operand()],
            result: None,
        }),
        Instruction::LoadEnclosingObject { destination, depth } => body.load_enclosing_object(
            Operands {
                reads: &[body.receiver_operand(), body.current_class_operand()],
                result: Some(body.result_operand(*destination)),
            },
            *depth,
        ),
        // A closure, its frame reified inline (`closures::make_closure`), in
        // the twin -- and in optimized code, which hands the block's facts over
        // itself (`optimizing::emit`); the lean body transfers the frame there
        // (`closures::transfer_to_twin`).
        Instruction::MakeClosure {
            destination,
            code,
            copied,
            ..
        } => {
            if body.reifies {
                closures::make_closure(
                    body,
                    *destination,
                    closures::MadeClosure {
                        // `CompiledCode::retains_for`.
                        retains: code.outer_reach > 0 && body.variables_frame.is_none(),
                        reads_by_reference: code.reads_by_reference(),
                        copied,
                        stands_in: code.stands_in(),
                    },
                )
            } else {
                closures::transfer_to_twin(body)
            }
        }
        // A register of the frame `depth` closure hops out, on the
        // activation stack or in its divorced frame object
        // (`closures::outer_local`).
        Instruction::LoadOuterLocal {
            destination,
            depth,
            index,
        } => closures::outer_local(
            body,
            *depth,
            *index,
            closures::OuterAccess::Load {
                destination: body.result_operand(*destination),
            },
        ),
        Instruction::StoreOuterLocal {
            source,
            depth,
            index,
        } => closures::outer_local(
            body,
            *depth,
            *index,
            closures::OuterAccess::Store {
                source: body.operand(*source),
            },
        ),
        // Non-local return, cut by machine code where it can be
        // (`jit::cut`).
        Instruction::NonLocalReturn { register } => {
            let reads = [body.closure_operand(), body.operand(*register)];
            body.non_local_return(Operands {
                reads: if body.role == BodyRole::Block {
                    &reads
                } else {
                    &[]
                },
                result: None,
            })
        }
        // The own-slot instructions, each through the recorded guard
        // (`BodyAssembler::own_slot`).
        Instruction::InitializeSlot { source, own_index }
        | Instruction::InitializeSlotProvisionally { source, own_index } => body.initialize_slot(
            Operands {
                reads: &[body.receiver_operand(), body.operand(*source)],
                result: None,
            },
            *own_index,
            matches!(instruction, Instruction::InitializeSlot { .. }),
        ),
        Instruction::LoadOwnSlot {
            destination,
            own_index,
        } => body.load_own_slot(
            Operands {
                reads: &[body.receiver_operand()],
                result: Some(body.result_operand(*destination)),
            },
            *own_index,
        ),
        Instruction::ReturnSlotIfFilled { own_index } => body.return_slot_if_filled(
            Operands {
                reads: &[body.receiver_operand()],
                result: None,
            },
            *own_index,
        ),
        Instruction::AllocateInstance { destination } => body.allocate_instance(Operands {
            reads: &[body.receiver_operand()],
            result: Some(body.result_operand(*destination)),
        }),
        Instruction::CompleteInstance { instance } => body.complete_instance(Operands {
            reads: &[body.operand(*instance)],
            result: None,
        }),
        // The futures (`closures::make_future`, `closures::resolve_future`).
        Instruction::MakeFuture { .. } if body.futures_exit => Lowering::Exit,
        Instruction::MakeFuture {
            destination,
            closure,
        } => closures::make_future(
            body,
            Operands {
                reads: &[body.operand(*closure)],
                result: Some(body.result_operand(*destination)),
            },
        ),
        Instruction::ResolveFuture {
            destination,
            source,
        } => closures::resolve_future(
            body,
            Operands {
                reads: &[body.operand(*source)],
                result: Some(body.result_operand(*destination)),
            },
        ),
        // An error, which the interpreter raises: an exit in every stage.
        Instruction::SignalNonBoolean { .. } => Lowering::Exit,
    }
}

#[cfg(test)]
mod tests {
    use crate::builtins::numbers::checked_floor_divide;
    use crate::bytecode::{CodeKind, CompiledCode, Instruction, IntegerOperation, Literal};
    use crate::heap::{Immediate, SMALL_INTEGER_MAX, SMALL_INTEGER_MIN, fits_small_integer};
    use crate::interpreter::FeedbackBase;
    use crate::jit::macro_assembler::{Abi, MacroAssembler};
    use crate::jit::stubs::MachineExit;
    use crate::jit::stubs::testing::Machine;

    /// A method of `instructions` with registers to spare. The tests run it
    /// over words of their own and not a frame, so a template's register may
    /// be one of the header's numbers.
    fn method(instructions: Vec<Instruction>, argument_count: u16) -> CompiledCode {
        CompiledCode::new(
            CodeKind::Method,
            instructions,
            argument_count,
            argument_count + 20,
            0,
            Vec::new(),
            ns_syntax::Span::new(0, 0),
        )
    }

    fn three_instructions() -> CompiledCode {
        method(
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: Literal::SmallInteger(3),
                },
                Instruction::Move {
                    destination: 15,
                    source: 14,
                },
                Instruction::SignalNonBoolean { register: 15 },
            ],
            0,
        )
    }

    /// Compiles `code`, polls exiting only on a requested safepoint
    /// whatever `NS_NEXT_STRESS_EXIT_LOOPS` says, and runs it on `frame` with
    /// `safepoint_requested`.
    fn run(code: &CompiledCode, frame: &mut [u64], safepoint_requested: bool) -> MachineExit {
        run_spending(code, frame, safepoint_requested).0
    }

    /// The budget `run_spending` points a body's spends at: more than any
    /// test spends, so that no spend calls the budget leaf.
    const TEST_BUDGET: i64 = 1 << 40;

    /// `run`, and what is left of `TEST_BUDGET` once the code spent from
    /// it.
    fn run_spending(
        code: &CompiledCode,
        frame: &mut [u64],
        safepoint_requested: bool,
    ) -> (MachineExit, i64) {
        let mut macro_assembler = MacroAssembler::new(Abi::host());
        macro_assembler.set_exit_at_every_poll(false);
        let mut body = compiled(code, macro_assembler);
        let mut budget = [TEST_BUDGET];
        point_budget(&mut body, &mut budget);
        let mut machine = Machine::new();
        let entry = interpreter_entry(&body, machine.install(&body.code));
        let exit = machine
            .run(entry, frame, 0, safepoint_requested, &mut (), &[])
            .0;
        (exit, budget[0])
    }

    /// Points `body`'s budget word at `budget`, which its spends subtract
    /// from, as the JIT points it at the body's row
    /// (`jit::point_budget_words`).
    fn point_budget(body: &mut super::BaselineBody, budget: &mut [i64; 1]) {
        let (Some(word), Some(words)) = (body.budget_word, body.words.clone()) else {
            return;
        };
        let offset = words.start as usize + word * 8;
        let address = budget.as_mut_ptr().expose_provenance() as u64;
        body.code.bytes[offset..offset + 8].copy_from_slice(&address.to_le_bytes());
    }

    /// `code` compiled with `macro_assembler`, its sends uncached.
    fn compiled(code: &CompiledCode, macro_assembler: MacroAssembler) -> super::BaselineBody {
        super::compile(
            code,
            macro_assembler,
            FeedbackBase::NOT_ASSIGNED,
            None,
            super::BodyRole::Method,
            false,
            super::BodyCopy::Lean,
        )
        .expect("compiled")
    }

    /// Where the run loop enters `body`, installed at `start`: its first
    /// instruction, past the prologue a compiled call enters at.
    fn interpreter_entry(
        body: &super::BaselineBody,
        start: ns_memory::CodeOffset,
    ) -> ns_memory::CodeOffset {
        ns_memory::CodeOffset(start.0 + body.map.machine_offset(0).expect("mapped"))
    }

    /// The bytes of `call rax` and `call rcx`: `FF /2` with the register
    /// in the ModRM byte's r/m field and mode 3 (Intel SDM, Volume 2A,
    /// "CALL -- Call Procedure"), neither needing a REX prefix.
    const CALL_RAX: [u8; 2] = [0xFF, 0xD0];
    const CALL_RCX: [u8; 2] = [0xFF, 0xD1];

    /// The bytes of `blr x9` and `blr x10`, little-endian: `0xD63F0000`
    /// with the register in bits 5 to 9
    /// (https://support.arm.com/documentation/ddi0602/latest/Base-Instructions/BLR--Branch-with-link-to-register-).
    const BLR_X9: [u8; 4] = [0x20, 0x01, 0x3F, 0xD6];
    const BLR_X10: [u8; 4] = [0x40, 0x01, 0x3F, 0xD6];

    /// Where a call whose encoding is `call` ends in `bytes`, the one place
    /// it occurs.
    fn end_of_the_one(bytes: &[u8], call: &[u8]) -> u32 {
        let ends: Vec<usize> = bytes
            .windows(call.len())
            .enumerate()
            .filter(|(_, window)| *window == call)
            .map(|(start, _)| start + call.len())
            .collect();
        assert_eq!(ends.len(), 1, "the call occurs once");
        u32::try_from(ends[0]).expect("small")
    }

    /// Under each encoding, whatever the host: the test assembles and
    /// runs nothing.
    #[test]
    fn a_sends_call_maps_its_return_address_to_the_send() {
        use ns_assembler::aarch64::{X9, X10};
        use ns_assembler::x64::{RAX, RCX};

        a_sends_call_maps_its_return_address_under(
            Abi::SystemV,
            [RAX, RCX],
            [&CALL_RAX, &CALL_RCX],
        );
        a_sends_call_maps_its_return_address_under(
            Abi::Windows64,
            [RAX, RCX],
            [&CALL_RAX, &CALL_RCX],
        );
        a_sends_call_maps_its_return_address_under(Abi::Aapcs64, [X9, X10], [&BLR_X9, &BLR_X10]);
    }

    /// Two sends calling through `targets`, whose calls encode as `calls`.
    fn a_sends_call_maps_its_return_address_under(
        abi: Abi,
        targets: [ns_assembler::Register; 2],
        calls: [&[u8]; 2],
    ) {
        use crate::jit::stubs::ExitKind;

        let mut macro_assembler = MacroAssembler::new(abi);
        let starts = (0..2)
            .map(|_| macro_assembler.assembler().label())
            .collect();
        let mut body = super::BodyAssembler {
            macro_assembler,
            starts,
            argument_count: 0,
            program_counter: 0,
            declaration_code: false,
            backward_branches: Vec::new(),
            call_returns: Vec::new(),
            feedback_base: FeedbackBase::NOT_ASSIGNED,
            family_size: 0,
            window_end: 0,
            role: super::BodyRole::Method,
            reifies: false,
            twin_transfers: Vec::new(),
            frame_register_count: 0,
            variables_frame: None,
            copied_into_the_frame: Vec::new(),
            entered_nil: Vec::new(),
            evaluated_block: false,
            futures_exit: false,
            budget_word: None,
            optimized: false,
            inlined_depth: 0,
            deepest_chain: 0,
            literal_row: None,
            operands: Vec::new(),
            result: None,
            displaced: None,
            #[cfg(debug_assertions)]
            transfers_as_released: false,
        };
        // Each call is followed by more code of its instruction, so that a
        // label bound anywhere but right after the call would show.
        for (program_counter, target) in [(0u32, targets[0]), (1, targets[1])] {
            body.program_counter = program_counter;
            let start = body.starts[program_counter as usize];
            body.macro_assembler.assembler().bind(start);
            body.call_send(target, None);
            body.macro_assembler.store_frame_register(3, target);
        }
        body.macro_assembler.exit(ExitKind::Reexecute, 1);
        let assembled = body.macro_assembler.finish().expect("assembled");
        let map = super::program_counter_map(&assembled, &body.starts, &body.call_returns);
        let first = end_of_the_one(&assembled.bytes, calls[0]);
        let second = end_of_the_one(&assembled.bytes, calls[1]);
        assert_eq!(map.program_counter_of_return(first), Some(0));
        assert_eq!(map.program_counter_of_return(second), Some(1));
        assert_eq!(map.program_counter_of_return(first + 1), None, "past it");
        assert_eq!(
            map.program_counter_of_return(first - 1),
            None,
            "inside the call"
        );
        assert_eq!(map.program_counter_of_return(0), None);
    }

    fn integer(value: i64) -> u64 {
        Immediate::small_integer(value)
            .expect("a SmallInteger")
            .bits()
    }

    fn boolean(value: bool) -> u64 {
        Immediate::boolean(value).bits()
    }

    #[test]
    fn every_instruction_starts_at_its_own_offset_in_order() {
        let body = compiled(&three_instructions(), MacroAssembler::new(Abi::host()));
        let starts: Vec<u32> = (0..3)
            .map(|program_counter| body.map.machine_offset(program_counter).expect("mapped"))
            .collect();
        assert!(starts[0] > 0, "the prologue comes first");
        assert!(starts[0] < starts[1] && starts[1] < starts[2]);
        assert!(starts[2] < u32::try_from(body.code.bytes.len()).expect("small"));
        for (program_counter, start) in (0..).zip(&starts) {
            assert_eq!(body.map.program_counter_at(*start), Some(program_counter));
        }
    }

    #[test]
    fn a_compiled_body_runs_its_templates_and_exits_at_the_first_without_one() {
        let mut frame = [0u64; 16];
        let exit = run(&three_instructions(), &mut frame, false);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 2 });
        let mut expected = [0u64; 16];
        expected[14] = integer(3);
        expected[15] = integer(3);
        assert_eq!(frame, expected);
    }

    #[test]
    fn every_immediate_literal_is_its_word() {
        let literals = [
            (Literal::Nil, Immediate::NIL),
            (Literal::Boolean(true), Immediate::boolean(true)),
            (Literal::Boolean(false), Immediate::boolean(false)),
            (
                Literal::SmallInteger(SMALL_INTEGER_MIN),
                Immediate::small_integer(SMALL_INTEGER_MIN).expect("fits"),
            ),
            (
                Literal::Float(2.5),
                Immediate::small_float(2.5).expect("immediate"),
            ),
        ];
        let mut instructions: Vec<Instruction> = (0u16..)
            .zip(&literals)
            .map(|(destination, (literal, _))| Instruction::LoadLiteral {
                destination,
                literal: literal.clone(),
            })
            .collect();
        instructions.push(Instruction::SignalNonBoolean { register: 0 });
        let mut frame = [0u64; 24];
        let exit = run(&method(instructions, 0), &mut frame, false);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 5 });
        for (index, (_, immediate)) in literals.iter().enumerate() {
            assert_eq!(frame[index], immediate.bits());
        }
    }

    #[test]
    fn a_literal_that_raises_exits_before_it_writes() {
        let code = method(
            vec![Instruction::LoadLiteral {
                destination: 3,
                literal: Literal::UnresolvedIdentifier("missing".into()),
            }],
            0,
        );
        let mut frame = [0u64; 24];
        assert_eq!(
            run(&code, &mut frame, false),
            MachineExit::Reexecute { program_counter: 0 }
        );
        assert_eq!(frame, [0u64; 24]);
    }

    #[test]
    fn load_self_reads_the_receiver_above_the_arguments() {
        let code = method(
            vec![
                Instruction::LoadSelf { destination: 16 },
                Instruction::SignalNonBoolean { register: 16 },
            ],
            2,
        );
        let mut frame = [0u64; 24];
        let receiver = crate::heap::Heap::receiver_register(2);
        frame[usize::from(receiver)] = 0x1230;
        assert_eq!(
            run(&code, &mut frame, false),
            MachineExit::Reexecute { program_counter: 1 }
        );
        assert_eq!(frame[16], 0x1230);
    }

    /// A body that runs `instruction` at 0 and exits at 1 when it falls
    /// through and at 2 when it jumps to its target, 2: at an instruction
    /// that always exits.
    fn branching(instruction: Instruction) -> CompiledCode {
        method(
            vec![
                instruction,
                Instruction::SignalNonBoolean { register: 0 },
                Instruction::SignalNonBoolean { register: 0 },
            ],
            0,
        )
    }

    /// Where `instruction` went with `word` in register 0: 1 on, 2 to its
    /// target.
    fn branch_taken(instruction: Instruction, word: u64) -> u32 {
        let mut frame = [0u64; 24];
        frame[0] = word;
        match run(&branching(instruction), &mut frame, false) {
            MachineExit::Reexecute { program_counter } => program_counter,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn the_conditional_jumps_test_their_register_as_the_interpreter_does() {
        let words = [
            boolean(true),
            boolean(false),
            Immediate::NIL.bits(),
            integer(1),
            0x40,
        ];
        for word in words {
            let as_boolean = (word == boolean(true))
                .then_some(true)
                .or((word == boolean(false)).then_some(false));
            let target = 2;
            let jump_if_not_boolean = Instruction::JumpIfNotBoolean {
                register: 0,
                target,
            };
            assert_eq!(
                branch_taken(jump_if_not_boolean, word),
                if as_boolean.is_some() { 1 } else { 2 }
            );
            let branch_if_false = Instruction::BranchIfFalse {
                register: 0,
                target,
            };
            assert_eq!(
                branch_taken(branch_if_false, word),
                if as_boolean == Some(false) { 2 } else { 1 }
            );
            let branch_if_true = Instruction::BranchIfTrue {
                register: 0,
                target,
            };
            assert_eq!(
                branch_taken(branch_if_true, word),
                if as_boolean == Some(true) { 2 } else { 1 }
            );
        }
    }

    #[test]
    fn a_backward_jump_polls_and_exits_at_its_target() {
        let code = method(
            vec![
                Instruction::LoadLiteral {
                    destination: 1,
                    literal: Literal::SmallInteger(7),
                },
                Instruction::Jump { target: 0 },
            ],
            0,
        );
        let mut frame = [0u64; 24];
        let (exit, budget) = run_spending(&code, &mut frame, true);
        assert_eq!(exit, MachineExit::Safepoint { program_counter: 0 });
        assert_eq!(
            frame[1],
            integer(7),
            "the loop's body ran before its back edge"
        );
        assert_eq!(
            budget,
            TEST_BUDGET - 2,
            "the back jump spent the loop's two instructions before its poll"
        );
    }

    /// On x64 a spend of a body's budget costs the hot path a memory
    /// subtract and one branch, after the load of its row's address from
    /// the body's data word: the prologue's spend of the body's length and
    /// the back jump's of the loop's, each branching out of line to the
    /// leaf's call.
    #[test]
    fn a_spend_on_x64_is_a_subtract_from_memory_and_one_branch() {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic, OpKind};

        let code = method(
            vec![
                Instruction::LoadLiteral {
                    destination: 1,
                    literal: Literal::SmallInteger(7),
                },
                Instruction::Jump { target: 0 },
            ],
            0,
        );
        for abi in [Abi::Windows64, Abi::SystemV] {
            let body = compiled(&code, MacroAssembler::new(abi));
            let words = body.words.clone().expect("the budget word");
            let instructions: Vec<iced_x86::Instruction> = Decoder::with_ip(
                64,
                &body.code.bytes[..words.start as usize],
                0,
                DecoderOptions::NONE,
            )
            .into_iter()
            .collect();
            let spends: Vec<usize> = (0..instructions.len())
                .filter(|index| {
                    let instruction = &instructions[*index];
                    instruction.mnemonic() == Mnemonic::Sub
                        && instruction.op0_kind() == OpKind::Memory
                })
                .collect();
            assert_eq!(spends.len(), 2, "the prologue's spend and the back jump's");
            for index in spends {
                let [load, subtract, ran_out] =
                    std::array::from_fn(|offset| instructions[index + offset - 1]);
                assert_eq!(subtract.immediate(1), 2, "both spend two instructions");
                assert_eq!(subtract.memory_displacement64(), 0);
                assert!(load.mnemonic() == Mnemonic::Mov && load.is_ip_rel_memory_operand());
                assert_eq!(
                    subtract.memory_base(),
                    load.op0_register(),
                    "the row the data word names, right after its load"
                );
                assert_eq!(
                    ran_out.mnemonic(),
                    Mnemonic::Jl,
                    "the hot path's one branch"
                );
                assert!(
                    ran_out.near_branch_target() > ran_out.ip(),
                    "out of line, past the straight line"
                );
            }
        }
    }

    #[test]
    fn a_backward_branch_taken_polls_and_one_not_taken_falls_through() {
        let code = method(
            vec![
                Instruction::SignalNonBoolean { register: 0 },
                Instruction::BranchIfTrue {
                    register: 0,
                    target: 0,
                },
                Instruction::SignalNonBoolean { register: 0 },
            ],
            0,
        );
        let compiled = |word: u64| {
            let mut macro_assembler = MacroAssembler::new(Abi::host());
            macro_assembler.set_exit_at_every_poll(false);
            let mut body = compiled(&code, macro_assembler);
            let mut budget = [TEST_BUDGET];
            point_budget(&mut body, &mut budget);
            let start = body.map.machine_offset(1).expect("mapped");
            let mut machine = Machine::new();
            let entry = machine.install(&body.code);
            let mut frame = [0u64; 24];
            frame[0] = word;
            machine
                .run(
                    ns_memory::CodeOffset(entry.0 + start),
                    &mut frame,
                    0,
                    true,
                    &mut (),
                    &[],
                )
                .0
        };
        assert_eq!(
            compiled(boolean(true)),
            MachineExit::Safepoint { program_counter: 0 }
        );
        assert_eq!(
            compiled(boolean(false)),
            MachineExit::Reexecute { program_counter: 2 }
        );
    }

    /// The operands at the edges of every `SmallInteger` operation, and
    /// words that are no `SmallInteger`.
    fn operands() -> Vec<u64> {
        let integers = [
            0,
            1,
            -1,
            2,
            -2,
            3,
            -3,
            7,
            -7,
            8,
            1 << 30,
            -(1 << 30),
            (1 << 31) + 5,
            1 << 40,
            -(1 << 40) - 3,
            SMALL_INTEGER_MAX,
            SMALL_INTEGER_MIN,
            SMALL_INTEGER_MAX - 1,
            SMALL_INTEGER_MIN + 1,
            SMALL_INTEGER_MAX / 2,
            SMALL_INTEGER_MIN / 2,
        ];
        let mut words: Vec<u64> = integers.into_iter().map(integer).collect();
        words.extend([Immediate::NIL.bits(), boolean(true), 0x40]);
        words
    }

    /// What `integer_into` answers for `operation` on two words: the word
    /// it writes, or `None` where it declines.
    fn expected(operation: IntegerOperation, left: u64, right: u64) -> Option<u64> {
        let payload = |word: u64| {
            (word & 1 == 1).then(|| word.cast_signed() >> crate::heap::value_bits::TAG_BITS)
        };
        let (left, right) = (payload(left)?, payload(right)?);
        let integer_word = |value: Option<i64>| {
            value
                .filter(|value| fits_small_integer(*value))
                .map(integer)
        };
        match operation {
            IntegerOperation::Add => integer_word(left.checked_add(right)),
            IntegerOperation::Subtract => integer_word(left.checked_sub(right)),
            IntegerOperation::Multiply => integer_word(left.checked_mul(right)),
            IntegerOperation::FloorDivide => integer_word(checked_floor_divide(left, right)),
            IntegerOperation::Less => Some(boolean(left < right)),
            IntegerOperation::Greater => Some(boolean(left > right)),
            IntegerOperation::LessOrEqual => Some(boolean(left <= right)),
            IntegerOperation::GreaterOrEqual => Some(boolean(left >= right)),
            IntegerOperation::Equal => Some(boolean(left == right)),
        }
    }

    #[test]
    fn integer_arithmetic_answers_what_the_interpreter_answers_or_declines() {
        let operations = [
            IntegerOperation::Add,
            IntegerOperation::Subtract,
            IntegerOperation::Multiply,
            IntegerOperation::FloorDivide,
            IntegerOperation::Less,
            IntegerOperation::Greater,
            IntegerOperation::LessOrEqual,
            IntegerOperation::GreaterOrEqual,
            IntegerOperation::Equal,
        ];
        let operands = operands();
        for operation in operations {
            let code = branching(Instruction::IntegerBinary {
                operation,
                destination: 2,
                left: 0,
                right: 1,
                target: 2,
            });
            let mut macro_assembler = MacroAssembler::new(Abi::host());
            macro_assembler.set_exit_at_every_poll(false);
            let body = compiled(&code, macro_assembler);
            let mut machine = Machine::new();
            let entry = interpreter_entry(&body, machine.install(&body.code));
            for &left in &operands {
                for &right in &operands {
                    let mut frame = [0u64; 24];
                    frame[0] = left;
                    frame[1] = right;
                    frame[2] = 0x5A5A;
                    let (exit, _) = machine.run(entry, &mut frame, 0, false, &mut (), &[]);
                    let what = format!("{operation:?} {left:#x} {right:#x}");
                    match expected(operation, left, right) {
                        Some(word) => {
                            assert_eq!(
                                exit,
                                MachineExit::Reexecute { program_counter: 1 },
                                "{what}"
                            );
                            assert_eq!(frame[2], word, "{what}");
                        }
                        None => {
                            assert_eq!(
                                exit,
                                MachineExit::Reexecute { program_counter: 2 },
                                "{what}"
                            );
                            assert_eq!(frame[2], 0x5A5A, "{what}: a decline writes nothing");
                        }
                    }
                    assert_eq!((frame[0], frame[1]), (left, right), "{what}: operands kept");
                }
            }
        }
    }

    /// A loop whose head lies past an instruction that exits: its back edge
    /// is reached only by the interpreter, after the exit.
    fn loop_past_an_instruction(exiting: bool) -> (CompiledCode, Vec<bool>) {
        let code = method(
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: Literal::Boolean(false),
                },
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: Literal::SmallInteger(1),
                },
                Instruction::BranchIfTrue {
                    register: 14,
                    target: 1,
                },
                Instruction::Return { register: 15 },
            ],
            0,
        );
        (code, vec![false, exiting, false, true])
    }

    #[test]
    fn a_loop_reachable_only_past_an_exit_is_no_reason_to_enter() {
        let (code, exits) = loop_past_an_instruction(true);
        assert!(!super::reaches_before_an_exit(&code, &exits, &[false; 6]));
        let (code, exits) = loop_past_an_instruction(false);
        assert!(
            super::reaches_before_an_exit(&code, &exits, &[false; 6]),
            "the same loop through a template is"
        );
    }

    #[test]
    fn a_forward_diamond_without_a_loop_is_no_reason_to_enter() {
        let code = method(
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: Literal::Boolean(true),
                },
                Instruction::BranchIfTrue {
                    register: 14,
                    target: 4,
                },
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: Literal::SmallInteger(1),
                },
                Instruction::Jump { target: 5 },
                Instruction::LoadLiteral {
                    destination: 15,
                    literal: Literal::SmallInteger(2),
                },
                Instruction::Return { register: 15 },
            ],
            0,
        );
        let exits = [false, false, false, false, false, true];
        assert!(!super::reaches_before_an_exit(&code, &exits, &[false; 6]));
    }

    /// A body that runs straight to its return reaches a transfer, which
    /// pays for its entry at a send, a push or a frame returned to as a
    /// loop does.
    #[test]
    fn a_return_is_a_reason_to_enter() {
        let (code, _) = loop_past_an_instruction(true);
        let transfers = [false, false, false, true];
        let exits_but_the_return = [false, false, false, false];
        assert!(super::reaches_before_an_exit(
            &code,
            &exits_but_the_return,
            &transfers
        ));
        let straight = method(
            vec![
                Instruction::LoadLiteral {
                    destination: 14,
                    literal: Literal::SmallInteger(1),
                },
                Instruction::Return { register: 14 },
            ],
            0,
        );
        assert!(super::reaches_before_an_exit(
            &straight,
            &[false, false],
            &[false, true]
        ));
        assert!(
            !super::reaches_before_an_exit(&straight, &[false, true], &[false, true]),
            "a return the interpreter runs is no reason"
        );
    }
}
