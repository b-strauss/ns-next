//! The entry stub, which crosses from the platform's C calling convention
//! into machine code and takes the return of the frame it called, the
//! call stub, which crosses the same way into a compiled callee an
//! interpreter's send calls, the exit stub, through which machine code leaves once every compiled frame
//! is materialized (`docs/design/execution.md`, "The return addresses lie in
//! the frames", "The exit materializes"), and the stubs a send's
//! cell names for a target without machine code of its own; the entry
//! block they share with `CodeZone::enter`; and the one decoding of an
//! exit.

use ns_assembler::{Assembled, Condition, Memory, Width};
use ns_memory::{ENTRY_BLOCK_WORDS, EntryBlock};

use super::leaves::Leaf;
use super::macro_assembler::{Abi, LeafArgument, MacroAssembler, NO_VALUE_IMMEDIATE};
use crate::heap::machine_words::MachineWord;

/// The words of the entry block, by index. `CodeZone::enter` writes the
/// first four on every entry; the caller of `enter` writes the inputs
/// before it -- `RegisterBase`, `MachineEntry`, `EnteredStackPointer`,
/// `EnteredReturnAddress` and, while counting, the
/// counters' zero at every entry, and `ObjectSpaceBase`, `StackOrigin`,
/// `MachineWords`, `ExitStub`, `Cells`, `PolymorphicStub`,
/// `PolymorphicBlocks` … `EdenCursor`, `MachineEntries` and `CutStub`, which name what lasts from one
/// entry to the next, only when the block is stale
/// (`JitState::mark_block_stale`) -- the exit stub the
/// outputs (`ExitProgramCounter`, `ExitKind`, and `ExitRegister` for a
/// dead register's exit, `ExitTrapSite` for a trap's, `RefusedReturnAddress`
/// for a refused push's), a leaf call `LeafStackPointer` or
/// `StubReturnAddress`, the cut its answer (`CutFrameRegister`, `CutValue`)
/// and `StubReturnAddress`, and code
/// that counts its back edges `BackEdges`; the entry and the call stub
/// each write `EnteredByCall`, `SavedStackPointer` and `LeafFrame`.
///
/// Code that counts writes `DispatchedCalls`, word 23, as it writes
/// `CompiledCalls` and `BackEdges`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BlockWord {
    /// The leaf shim's address, which `call_leaf` calls. Words 0, 2 and 3,
    /// the context, the leaf table and its length, only the shim reads.
    Shim = 1,
    /// The object space's base address, every handle's origin.
    ObjectSpaceBase = 4,
    /// The address of the activation stack's word at position 0, its
    /// highest, which a position counts down from
    /// (`Heap::activation_stack_origin_address`).
    StackOrigin = 5,
    /// The position of the frame's register 0, in words from the stack's
    /// outermost end.
    RegisterBase = 6,
    /// The address of the body to call.
    MachineEntry = 7,
    /// The program counter the interpreter resumes at.
    ExitProgramCounter = 8,
    /// Why the code left: an `ExitKind`, also `enter`'s answer.
    ExitKind = 9,
    /// The stack pointer of the thread's stack the entry stub called the
    /// body with, which a return and the exit stub go back to.
    SavedStackPointer = 10,
    /// The address of the heap's machine words (`heap/machine_words.rs`),
    /// the words machine code reads and writes between leaf calls, among
    /// them the safepoint request a poll reads.
    MachineWords = 11,
    /// The exit stub's address. A body reaches the stub through this word
    /// rather than an address of its own, so its code holds no absolute
    /// address and can be moved within the zone.
    ExitStub = 12,
    /// 1 when the call stub entered the body, 0 when the entry stub did:
    /// a body the call stub called is a callee no frame of the
    /// interpreter's stands for, which the exit materializes even when no
    /// compiled frame lies above it (`assemble_exit_stub`).
    EnteredByCall = 13,
    /// Machine code's own stack pointer while a leaf runs on the thread's
    /// stack, on an architecture whose calls push: a word rather than a
    /// register, since it is needed only across the call, and a
    /// callee-saved register is worth more to the register cache. A leaf that
    /// pushed a frame where the code stood writes another one here
    /// (`interpreted_calls::RowCall`).
    LeafStackPointer = 14,
    /// The address of the site cells (`Cells::site_address` of site 0): a
    /// send's cell lies its site's index cells past it.
    Cells = 15,
    /// The address of the stub a send whose guard is not its cell's calls
    /// (`JitState::polymorphic_stub_address`), which a polymorphic site's
    /// cell names as its entry too.
    PolymorphicStub = 16,
    /// How many of the frames the exit's walk found are left to
    /// materialize, and one (`assemble_exit_stub`).
    WalkCursor = 17,
    /// An address inside the code an exit left, which names the body of
    /// the innermost frame (`Roles::exit_code_address`).
    ExitCodeAddress = 18,
    /// The address of polymorphic block 0's cells
    /// (`InlineCaches::block_cells_address`): a block lies its number of
    /// blocks past it.
    PolymorphicBlocks = 19,
    /// The address of the global cache's mirror
    /// (`InlineCaches::global_rows_address`), which the megamorphic stub
    /// probes.
    GlobalRows = 20,
    /// The global cache's group mask (`InlineCaches::global_mask`), which
    /// the megamorphic stub picks a group with: a word of the block rather
    /// than a constant of the code, since a test may resize the cache
    /// between two entries, which marks the block stale
    /// (`JitState::mark_block_stale`).
    GlobalMask = 21,
    /// The address of eden's bump cursor, its top word then its limit
    /// word (`Heap::eden_cursor_address`), which an allocation in machine
    /// code bumps in place (`MacroAssembler::bump_allocate`).
    EdenCursor = 22,
    /// The calls through a body's dispatching entry that entered a copy,
    /// counted by the tail a body compiled to count jumps to
    /// (`JitStatistics::dispatched_calls`).
    DispatchedCalls = 23,
    /// The address of the machine entry table's row 0
    /// (`Heap::machine_entries_address`), where a closure stub finds the
    /// machine entry of the block a closure's code id names
    /// (`targets::assemble_accessor_stubs`).
    MachineEntries = 24,
    /// The cut stub's address (`assemble_cut_stub`), which a
    /// `NonLocalReturn`'s template jumps to.
    CutStub = 25,
    /// Where on the thread's stack a leaf call lays its arguments, aligned
    /// once at the entry (`MacroAssembler::fix_leaf_frame`).
    LeafFrame = 26,
    /// The frame register the cut resumes machine code with: the home's
    /// register 0, as the home's caller left it for its callee.
    CutFrameRegister = 27,
    /// The value the cut's `^` returns, which machine code resumes with in
    /// the leaf result's register, as a return leaves it.
    CutValue = 28,
    /// The sends code compiled to count them called compiled code through
    /// (`JitStatistics::compiled_calls`).
    CompiledCalls = 29,
    /// The register a dead register's exit read, in a debug build.
    ExitRegister = 30,
    /// The backward jumps code compiled to count them took since the entry
    /// (`JitStatistics::machine_back_edges`).
    BackEdges = 31,
    /// The call site a trap's speculation rested on, which the trap
    /// writes before its exit (`MacroAssembler::trap`) and the run loop
    /// reads for an exit of kind `ExitKind::Trap` alone.
    ExitTrapSite = 32,
    /// The address of the literal table's row 0
    /// (`Heap::literal_rows_address`): a `LoadLiteral`'s template reads its
    /// literal's row its row's number of words past it.
    LiteralRows = 33,
    /// Machine code's own stack pointer where the entry begins, on an
    /// architecture whose calls push: at the end of the frame the run loop
    /// pushed, or at the last argument of the callee a send calls
    /// (`MacroAssembler::stand_at_extent`, `MacroAssembler::stand_at_call`).
    EnteredStackPointer = 34,
    /// The address of the entered frame's word for its return address, into
    /// which the entry stub puts its own
    /// (`Heap::machine_return_address_place`).
    EnteredReturnAddress = 35,
    /// The return address of the call a `PushRefused` exit refused, which
    /// no frame holds (`MacroAssembler::take_refused_return_address`).
    RefusedReturnAddress = 36,
    /// The return address a stub was called with while a leaf runs, on an
    /// architecture whose calls leave it in a register
    /// (`MacroAssembler::begin_called_stub`); and, while the cut runs, where
    /// in the template it was asked from it goes back to when it declines.
    StubReturnAddress = 37,
    /// The cell, or the global row, a send refused for a callee without machine
    /// code went through, as `Roles::send_cells` names it: 0 where it was no
    /// cell's hit (`emit_refusal_without_machine_code`). The interpreter takes
    /// the callee from its entry (`interpreted_calls`).
    RefusedCell = 38,
    /// The address of the stub a `SendMirror` calls whose row runs with the
    /// frames standing (`assemble_operation_stub`). Past the saved registers,
    /// whose places every compiled body names.
    OperationStub = 103,
}

impl BlockWord {
    /// The word's index into the block.
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// The word's byte offset from the block's start.
    pub(crate) fn displacement(self) -> i32 {
        self as i32 * 8
    }

    /// The word's name, as a machine-code listing names a call or jump
    /// through it: kebab case.
    pub(crate) fn name(self) -> &'static str {
        match self {
            BlockWord::Shim => "shim",
            BlockWord::ObjectSpaceBase => "object-space-base",
            BlockWord::StackOrigin => "stack-origin",
            BlockWord::RegisterBase => "register-base",
            BlockWord::MachineEntry => "machine-entry",
            BlockWord::ExitProgramCounter => "exit-program-counter",
            BlockWord::ExitKind => "exit-kind",
            BlockWord::SavedStackPointer => "saved-stack-pointer",
            BlockWord::MachineWords => "machine-words",
            BlockWord::ExitStub => "exit-stub",
            BlockWord::EnteredByCall => "entered-by-call",
            BlockWord::LeafStackPointer => "leaf-stack-pointer",
            BlockWord::Cells => "cells",
            BlockWord::PolymorphicStub => "polymorphic-stub",
            BlockWord::WalkCursor => "walk-cursor",
            BlockWord::ExitCodeAddress => "exit-code-address",
            BlockWord::PolymorphicBlocks => "polymorphic-blocks",
            BlockWord::GlobalRows => "global-rows",
            BlockWord::GlobalMask => "global-mask",
            BlockWord::EdenCursor => "eden-cursor",
            BlockWord::DispatchedCalls => "dispatched-calls",
            BlockWord::MachineEntries => "machine-entries",
            BlockWord::CutStub => "cut-stub",
            BlockWord::LeafFrame => "leaf-frame",
            BlockWord::CutFrameRegister => "cut-frame-register",
            BlockWord::CutValue => "cut-value",
            BlockWord::CompiledCalls => "compiled-calls",
            BlockWord::ExitRegister => "exit-register",
            BlockWord::BackEdges => "back-edges",
            BlockWord::ExitTrapSite => "exit-trap-site",
            BlockWord::LiteralRows => "literal-rows",
            BlockWord::EnteredStackPointer => "entered-stack-pointer",
            BlockWord::EnteredReturnAddress => "entered-return-address",
            BlockWord::RefusedReturnAddress => "refused-return-address",
            BlockWord::StubReturnAddress => "stub-return-address",
            BlockWord::RefusedCell => "refused-cell",
            BlockWord::OperationStub => "operation-stub",
        }
    }
}

/// Where the exit stub leaves the registers the exiting code held values in,
/// past the block's named words but the last: a word for each general-purpose
/// register, by its number, then one for each float register, by its. The exit
/// that rebuilds the frames reads a place a description says to be a register
/// from there (`SavedRegisters`) before anything can collect. Frames that stand
/// through a collection go on with all of them, which the resume stub loads
/// again, and those that hold a tagged value are roots of it
/// (`standing::describe`). They are of the last exit alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SavedRegisters;

/// The most registers of a kind an architecture the JIT has numbers.
const REGISTER_NUMBERS: usize = 32;

const SAVED_REGISTERS: usize = BlockWord::RefusedCell as usize + 1;
const SAVED_FLOAT_REGISTERS: usize = SAVED_REGISTERS + REGISTER_NUMBERS;
const _: () = {
    let past_them = SAVED_FLOAT_REGISTERS + REGISTER_NUMBERS;
    assert!(past_them == BlockWord::OperationStub as usize);
    assert!(past_them + 1 == ENTRY_BLOCK_WORDS);
};

impl SavedRegisters {
    /// The index in the block of the word the general-purpose register of
    /// this number is saved in.
    pub(crate) fn word_of(number: u8) -> usize {
        debug_assert!(usize::from(number) < REGISTER_NUMBERS);
        SAVED_REGISTERS + usize::from(number)
    }

    /// The index in the block of the word the float register of this
    /// number is saved in.
    pub(crate) fn word_of_float(number: u8) -> usize {
        debug_assert!(usize::from(number) < REGISTER_NUMBERS);
        SAVED_FLOAT_REGISTERS + usize::from(number)
    }
}

/// Why machine code left, as the exit stub answers it in `ExitKind`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ExitKind {
    /// The interpreter re-executes the instruction at the exit's program
    /// counter: an instruction without a template or leaf, or a template's
    /// decline.
    Reexecute = 0,
    /// A poll found a safepoint requested; the interpreter takes it before
    /// the instruction at the exit's program counter.
    Safepoint = 1,
    /// A debug build's read of a dead register: the interpreter refuses it
    /// as its own read is refused.
    DeadRegister = 2,
    /// A compiled call was refused before its callee was pushed -- by the
    /// callee's prologue, at the depth limit, past the stack's room or
    /// with a safepoint requested, or by a stub, for a target machine
    /// code does not run -- so the caller re-executes the send and the
    /// interpreter decides it.
    PushRefused = 3,
    /// The frame the entry stub called returned: its value is in the
    /// block's `ExitProgramCounter`.
    Returned = 4,
    /// A speculation failed (`MacroAssembler::trap`): the interpreter
    /// re-executes the instruction at the exit's program counter, as for
    /// `Reexecute`, and the run loop counts the trap of the site in the
    /// block's `ExitTrapSite` against no exit budget.
    Trap = 5,
    /// A spend ran the body's optimization budget out and the budget leaf
    /// found an optimization due (`MacroAssembler::spend_budget`): the
    /// interpreter goes on at the exit's program counter -- the
    /// instruction a prologue's spend comes before, or the loop's head a
    /// backward jump's spend jumps to -- once the run loop has walked up
    /// the stack for the frame whose optimization it requests
    /// (`jit::find_recompilee`), which no leaf may, since a leaf reads no
    /// other activation. Counted against no exit budget: it says the body
    /// ran long, not that its code exits where it must.
    BudgetSpent = 6,
    /// An allocation of optimized code found eden without room under its
    /// limit (`Node::NewArray`, a `Float` result's box): the interpreter
    /// re-executes the instruction at the exit's program counter, as for
    /// `Reexecute`, and its leaf allocates where the interpreter does and
    /// requests the scavenge. No speculation failed, so the run loop
    /// counts no trap, sets no site's trapped bit and counts it against no
    /// exit budget: the copy is entered again as it was.
    EdenFull = 7,
    /// The callee returned of a frame that is to leave its code
    /// (`jit::leaving`), into the return stub its return address was swapped
    /// for (`assemble_return_stub`): the value is in the block's
    /// `ExitProgramCounter`, as for `Returned`, and the run loop hands it to
    /// the frame's send, once the exit wrote the frame as one that waits for
    /// its callee. No code of the frame's failed, so it counts against no
    /// exit budget.
    LeftAtReturn = 8,
    /// A compiled call of a callee without machine code, whose frame the leaf
    /// the exit stub asked pushed for the interpreter (`interpreted_calls`):
    /// no exit of the caller's, whose frame stands. No code names it, since
    /// the leaf makes a `PushRefused` exit one of this kind.
    CallInterpreted = 9,
    /// A row the code called, its frames standing, ended in an unwind to an
    /// activation, which the run loop carries on (`operations`): no exit of the
    /// caller's, which nothing returns to. No code names it, since the leaf the
    /// exit stub asks makes a `PushRefused` exit one of this kind.
    Unwinds = 10,
}

impl ExitKind {
    /// The kind's name, as a machine-code listing names an exit of it:
    /// kebab case.
    pub(crate) fn name(self) -> &'static str {
        match self {
            ExitKind::Reexecute => "reexecute",
            ExitKind::Safepoint => "safepoint",
            ExitKind::DeadRegister => "dead-register",
            ExitKind::PushRefused => "push-refused",
            ExitKind::Returned => "returned",
            ExitKind::Trap => "trap",
            ExitKind::BudgetSpent => "budget-spent",
            ExitKind::EdenFull => "eden-full",
            ExitKind::LeftAtReturn => "left-at-return",
            ExitKind::CallInterpreted => "call-interpreted",
            ExitKind::Unwinds => "unwinds",
        }
    }
}

/// An exit, decoded from the block and the kind `enter` answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MachineExit {
    Reexecute {
        program_counter: u32,
    },
    Safepoint {
        program_counter: u32,
    },
    DeadRegister {
        program_counter: u32,
        register: u16,
    },
    /// `at_the_bound` when the callee's prologue refused it at the depth
    /// limit word (`REFUSED_AT_THE_BOUND`), which a real safepoint request
    /// lowers to 0; `for_its_inlining` when optimized code's prologue
    /// refused it within its deepest chain of inlined scopes of the word
    /// (`REFUSED_WITHIN_THE_INLINED_DEPTH`).
    PushRefused {
        at_the_bound: bool,
        for_its_inlining: bool,
    },
    Returned {
        value: u64,
    },
    Trap {
        program_counter: u32,
        site: u32,
    },
    BudgetSpent {
        program_counter: u32,
    },
    EdenFull {
        program_counter: u32,
    },
    /// The value the innermost frame's callee returned.
    LeftAtReturn {
        value: u64,
    },
}

/// What a `PushRefused` exit's program-counter word holds when a callee's
/// prologue refused the call at the depth limit word
/// (`jit::sends::prologue`): every other refusal -- past the stack's
/// room, or a stub's -- writes 0. The word names the exit's cause, not
/// its program counter, which a refused push takes from the caller's
/// frame.
pub(crate) const REFUSED_AT_THE_BOUND: u32 = 1;

/// What a `PushRefused` exit's program-counter word holds when optimized
/// code's prologue refused the call because its deepest chain of inlined
/// scopes would pass the depth limit word, while the frame itself would
/// not (`jit::sends::prologue`): no overflow the interpreter would raise,
/// so it counts against no budget.
pub(crate) const REFUSED_WITHIN_THE_INLINED_DEPTH: u32 = 2;

/// What a `PushRefused` exit's program-counter word holds when a stub refused
/// the call for a callee it found no machine code of, the call's receiver
/// handed over in the machine words (`MachineWord::CalleeReceiver`) and the
/// frame register at the call's slots: the interpreter runs the callee above
/// its caller where it can (`interpreted_calls::call`). Where it cannot the
/// exit is as for 0.
pub(crate) const REFUSED_WITHOUT_MACHINE_CODE: u32 = 3;

/// The exit `kind` and the block an entry left behind describe.
///
/// # Panics
///
/// On a kind, program counter or register no exit writes: the stubs and
/// the macro assembler write only those, so any other is a defect of the
/// JIT.
pub(crate) fn decode_exit(block: &EntryBlock, kind: u64) -> MachineExit {
    let word = block.get(BlockWord::ExitProgramCounter.index());
    if kind == ExitKind::Returned as u64 {
        return MachineExit::Returned { value: word };
    }
    if kind == ExitKind::LeftAtReturn as u64 {
        return MachineExit::LeftAtReturn { value: word };
    }
    if kind == ExitKind::PushRefused as u64 {
        return MachineExit::PushRefused {
            at_the_bound: word == u64::from(REFUSED_AT_THE_BOUND),
            for_its_inlining: word == u64::from(REFUSED_WITHIN_THE_INLINED_DEPTH),
        };
    }
    let Ok(program_counter) = u32::try_from(word) else {
        panic!("internal: machine code exited at program counter {word}");
    };
    if kind == ExitKind::Reexecute as u64 {
        MachineExit::Reexecute { program_counter }
    } else if kind == ExitKind::Trap as u64 {
        let word = block.get(BlockWord::ExitTrapSite.index());
        let Ok(site) = u32::try_from(word) else {
            panic!("internal: machine code trapped at site {word}");
        };
        MachineExit::Trap {
            program_counter,
            site,
        }
    } else if kind == ExitKind::Safepoint as u64 {
        MachineExit::Safepoint { program_counter }
    } else if kind == ExitKind::BudgetSpent as u64 {
        MachineExit::BudgetSpent { program_counter }
    } else if kind == ExitKind::EdenFull as u64 {
        MachineExit::EdenFull { program_counter }
    } else if kind == ExitKind::DeadRegister as u64 {
        let word = block.get(BlockWord::ExitRegister.index());
        let Ok(register) = u16::try_from(word) else {
            panic!("internal: machine code exited reading register {word}");
        };
        MachineExit::DeadRegister {
            program_counter,
            register,
        }
    } else {
        panic!("internal: machine code exited with kind {kind}")
    }
}

/// The entry stub: a function of `abi`'s C calling convention taking the
/// block's address, as `CodeZone::enter` calls it. It saves every
/// general-purpose and every float register the convention has its callee
/// preserve (`Roles::host_preserved_floats`: Win64's `xmm6`
/// to `xmm15` whole, AAPCS64's `d8` to `d15`), so a body may use them all
/// (`r[vm.machine.host-float-registers-preserved]`); pins the roles from
/// the block; saves the stack
/// pointer for the body's return and the exit stub; and calls the body,
/// whose frame keeps the return address. The body leaves either
/// through the exit stub, which goes back to the saved
/// pointer, or by returning the frame it was entered at, by `ret` with its
/// value in `rax`: the stub then answers `ExitKind::Returned` with the
/// value in the block's `ExitProgramCounter`, so that the run loop pops
/// the frame and applies its continuation (`vm::finish`). That frame's
/// `Return` took one off the depth count, as every compiled frame's does,
/// but the run loop's pop takes it off too, so the stub adds it back.
pub(crate) fn assemble_entry_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    let roles = macro_assembler.roles();
    emit_entry(&mut macro_assembler, abi, Entered::AtPush);
    macro_assembler.load_machine_words(roles.idiom_scratch);
    let depth = MacroAssembler::machine_word(roles.idiom_scratch, MachineWord::DepthCount);
    let assembler = macro_assembler.assembler();
    let count = roles.depth_count;
    assembler.load(Width::Word64, count, depth);
    assembler.add_immediate(count, 1);
    assembler.store(Width::Word64, depth, count);
    emit_returned(&mut macro_assembler, abi);
    finish_stub(macro_assembler)
}

/// The call stub, through which an interpreter's send calls a compiled
/// callee (`jit::called`; `docs/design/execution.md`, "The entry at a
/// send"): entered as the entry stub is, the frame register at the
/// callee's register 0 on the send's slots, it hands the callee the
/// receiver and the current class the interpreter left in the machine
/// words (`MachineWord::CalleeReceiver`, `MachineWord::CalleeClass`) and 0
/// in `send_cells`, as the miss stub hands a callee over, and calls the
/// body's machine entry, its prologue, which checks and counts the push
/// and writes the header places a compiled call leaves to it. A `ret`
/// answers `ExitKind::Returned` with the value in `ExitProgramCounter`;
/// unlike the entry stub's, nothing pops the callee, whose `Return` took
/// its count off, so nothing is added back. An exit inside leaves through
/// the exit stub, which materializes the callee as well
/// (`BlockWord::EnteredByCall`).
pub(crate) fn assemble_call_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    emit_entry(&mut macro_assembler, abi, Entered::ByCall);
    emit_returned(&mut macro_assembler, abi);
    finish_stub(macro_assembler)
}

/// The closure call stub, through which an interpreter's send calls a
/// block's compiled body (`jit::called_closure`): the call stub, which
/// also hands the block's prologue the closure and whether its activation
/// counts, from the machine words the interpreter left them in
/// (`MachineWord::CalleeClosure`, `MachineWord::CalleeCounted`).
pub(crate) fn assemble_closure_call_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    emit_entry(&mut macro_assembler, abi, Entered::ByClosureCall);
    emit_returned(&mut macro_assembler, abi);
    finish_stub(macro_assembler)
}

/// How the entry and the call stubs enter a body.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entered {
    /// The run loop's push, past the body's prologue.
    AtPush,
    /// An interpreter's send of a method, a factory or an initializer, at
    /// its prologue.
    ByCall,
    /// An interpreter's send of a block, at its prologue.
    ByClosureCall,
}

/// The entry and the call stubs up to the body's return: the registers the
/// convention has its callee preserve saved, the float ones in room below
/// the pushed ones (`MacroAssembler::save_host_preserved_floats`), which
/// the saved stack pointer lies at, so that the exit stub's reset finds
/// them as the return does; the roles pinned from the
/// block and the leaf frame fixed below the saved room
/// (`MacroAssembler::fix_leaf_frame`), for a call the callee's receiver,
/// current class and `send_cells` handed over -- and for a block's the closure
/// and whether it counts -- `EnteredByCall` written, the stack pointer saved,
/// the body called on the activation stack where the architecture's calls push
/// -- its return address in its frame either way --, the thread's stack taken
/// up again, and the body's value stored into `ExitProgramCounter`.
fn emit_entry(macro_assembler: &mut MacroAssembler, abi: Abi, entered: Entered) {
    let by_call = entered != Entered::AtPush;
    let roles = macro_assembler.roles();
    let stack_origin = macro_assembler.block_word(BlockWord::StackOrigin);
    let register_base = macro_assembler.block_word(BlockWord::RegisterBase);
    let object_space_base = macro_assembler.block_word(BlockWord::ObjectSpaceBase);
    let machine_entry = macro_assembler.block_word(BlockWord::MachineEntry);
    let saved_stack_pointer = macro_assembler.block_word(BlockWord::SavedStackPointer);
    let entered_by_call = macro_assembler.block_word(BlockWord::EnteredByCall);
    let entered_stack_pointer = macro_assembler.block_word(BlockWord::EnteredStackPointer);
    let entered_return_address = macro_assembler.block_word(BlockWord::EnteredReturnAddress);
    macro_assembler.enter_from_rust();
    let assembler = macro_assembler.assembler();
    for register in abi.callee_saved() {
        assembler.push(*register);
    }
    macro_assembler.save_host_preserved_floats();
    let assembler = macro_assembler.assembler();
    // First: under the System V convention the block's address arrives in
    // the register the callee's current class is handed in.
    assembler.move_register(roles.context, abi.first_argument());
    assembler.store_immediate32(entered_by_call, i32::from(by_call));
    assembler.load(Width::Word64, roles.frame, stack_origin);
    assembler.load(Width::Word64, roles.idiom_scratch, register_base);
    assembler.shift_left(roles.idiom_scratch, 3);
    assembler.subtract(roles.frame, roles.idiom_scratch);
    assembler.load(Width::Word64, roles.object_space, object_space_base);
    assembler.store(Width::Word64, saved_stack_pointer, roles.stack_pointer);
    macro_assembler.fix_leaf_frame();
    if by_call {
        let machine_words = roles.idiom_scratch;
        macro_assembler.load_machine_words(machine_words);
        let receiver = MacroAssembler::machine_word(machine_words, MachineWord::CalleeReceiver);
        let class = MacroAssembler::machine_word(machine_words, MachineWord::CalleeClass);
        let assembler = macro_assembler.assembler();
        assembler.load(Width::Word64, roles.callee_receiver(), receiver);
        assembler.load(Width::Word64, roles.callee_class(), class);
        assembler.move_immediate(roles.send_cells, 0);
        if entered == Entered::ByClosureCall {
            let closure = MacroAssembler::machine_word(machine_words, MachineWord::CalleeClosure);
            let counted = MacroAssembler::machine_word(machine_words, MachineWord::CalleeCounted);
            assembler.load(Width::Word64, roles.callee_closure(), closure);
            assembler.load(Width::Word64, roles.callee_counted(), counted);
        }
    }
    let assembler = macro_assembler.assembler();
    if abi.calls_push() {
        assembler.load(Width::Word64, roles.stack_pointer, entered_stack_pointer);
    }
    assembler.load(Width::Word64, roles.idiom_scratch, machine_entry);
    if by_call {
        assembler.call_register(roles.idiom_scratch);
    } else {
        // The run loop's push enters at an instruction -- the first past
        // the prologue, a loop's head, the one after a send or a served
        // safepoint -- which fall-through and branches reach too, so it
        // cannot keep its return address itself: the call does.
        let place = roles.send_entry;
        assembler.load(Width::Word64, place, entered_return_address);
        assembler.call_unentered(
            roles.idiom_scratch,
            Memory {
                base: place,
                displacement: 0,
            },
        );
    }
    let returned_value = macro_assembler.block_word(BlockWord::ExitProgramCounter);
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, roles.stack_pointer, saved_stack_pointer);
    assembler.store(Width::Word64, returned_value, roles.leaf_result);
}

/// The entry and the call stub after the body's return: `ExitKind::Returned`
/// written and answered, the saved registers restored, the float ones
/// first. A non-local return the cut carries to the entry's body returns
/// here too, through the code after the stub's call.
fn emit_returned(macro_assembler: &mut MacroAssembler, abi: Abi) {
    let roles = macro_assembler.roles();
    let exit_kind = macro_assembler.block_word(BlockWord::ExitKind);
    let assembler = macro_assembler.assembler();
    assembler.move_immediate(roles.leaf_result, ExitKind::Returned as u64);
    assembler.store(Width::Word64, exit_kind, roles.leaf_result);
    macro_assembler.restore_host_preserved_floats();
    let assembler = macro_assembler.assembler();
    for register in abi.callee_saved().iter().rev() {
        assembler.pop(*register);
    }
    macro_assembler.return_to_rust();
}

/// A stub's code, whose few short branches always lay out.
pub(super) fn finish_stub(macro_assembler: MacroAssembler) -> Assembled {
    match macro_assembler.finish() {
        Ok(assembled) => assembled,
        Err(error) => panic!("internal: a stub failed to lay out: {error}"),
    }
}

/// The exit stub, which a body jumps to with the exit's kind, program counter
/// and an address inside it in the roles' `exit_kind`, `exit_program_counter`
/// and `exit_code_address`: it writes the three into the block, and first of
/// all every register the exiting code may hold a value in
/// (`MacroAssembler::save_registers`), since a description may say that a value
/// lies there; takes a refused call's return address, which no frame holds
/// (`MacroAssembler::take_refused_return_address`); when the exiting frame is
/// not the one the stretch began at
/// (`MacroAssembler::branch_on_stretch_entry`), it has the frames the exit
/// writes found from the innermost down (`Leaf::WalkExit`), each frame's caller
/// from its place and its call -- the topmost alone, or at a poll every one of
/// the stretch --, then materializes each frame, outermost first
/// (`Leaf::MaterializeFrame`), then the innermost
/// (`Leaf::MaterializeInnermost`), so that each reads as an interpreted one
/// before the run loop or any observer runs. Before all that, once what the
/// exit left is in the block, an exit a collection may be behind asks whether
/// the frames stand through it instead (`Leaf::Stands`): then nothing is walked
/// or written, and the frames go on in the same code through the resume stub
/// (`assemble_resume_stub`). Every leaf here runs once the stub has left the
/// activation stack, since what some write there reaches past where the code
/// stood (`MacroAssembler::leave_the_activation_stack`). The callee the call
/// stub called is a compiled frame too, whose walk `jit::called` seeded: the
/// walk ends at its frame, and with none above it the stub materializes it as
/// the innermost. Then it resets the stack pointer to the one the entry stub
/// saved, restores the registers the entry stub saved, the float ones among
/// them, and returns the kind to `enter`'s caller.
///
/// Answers beside the stub where in it an exit goes on once it has been asked
/// whether the frames stand: there frames that stood and are to leave after all
/// come in (`jit::standing::resumed`), past everything that writes the exit
/// into the block. The block has kept it, brought up to date by whatever the
/// safepoint moved, and the registers hold it no more.
pub(crate) fn assemble_exit_stub(abi: Abi) -> (Assembled, u32) {
    let mut macro_assembler = MacroAssembler::new(abi);
    let roles = macro_assembler.roles();
    let exit_kind = macro_assembler.block_word(BlockWord::ExitKind);
    let exit_program_counter = macro_assembler.block_word(BlockWord::ExitProgramCounter);
    let exit_code_address = macro_assembler.block_word(BlockWord::ExitCodeAddress);
    let saved_stack_pointer = macro_assembler.block_word(BlockWord::SavedStackPointer);
    let cursor = macro_assembler.block_word(BlockWord::WalkCursor);
    let scratch = roles.idiom_scratch;
    // Jumped to, never called: no return address of its own to save.
    macro_assembler.save_registers();
    let assembler = macro_assembler.assembler();
    let (left, asks, leaves, walk, next, innermost, done) = (
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
        assembler.label(),
    );
    assembler.store(Width::Word64, exit_kind, roles.exit_kind());
    assembler.store(
        Width::Word64,
        exit_program_counter,
        roles.exit_program_counter(),
    );
    assembler.store(Width::Word64, exit_code_address, roles.exit_code_address());
    assembler.compare_immediate(roles.exit_kind(), ExitKind::PushRefused as i32);
    assembler.jump_if(Condition::NotEqual, left);
    macro_assembler.take_refused_return_address(scratch);
    let assembler = macro_assembler.assembler();
    assembler.jump(asks);
    assembler.bind(left);
    assembler.compare_immediate(roles.exit_kind(), ExitKind::Safepoint as i32);
    assembler.jump_if(Condition::Equal, asks);
    assembler.compare_immediate(roles.exit_kind(), ExitKind::EdenFull as i32);
    assembler.jump_if(Condition::NotEqual, leaves);
    assembler.bind(asks);
    // Before the leaf pushes a frame past where the code stood.
    macro_assembler.leave_the_activation_stack();
    macro_assembler.call_leaf(
        Leaf::Stands.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Block(BlockWord::ExitKind),
            LeafArgument::Block(BlockWord::ExitCodeAddress),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(roles.leaf_result, 0);
    assembler.jump_if(Condition::NotEqual, done);
    assembler.bind(leaves);
    // Nothing above the body the stub called: the entry stub's is the
    // frame the run loop entered, interpreted already, while the call
    // stub's is a callee no frame stands for yet, which is the innermost.
    macro_assembler.branch_on_stretch_entry(scratch, walk, done);
    // Here too, before the leaves write the interpreter's frames, which may end
    // past where the code stood: an exit that was not asked comes from there,
    // and frames that stood have been put back there.
    macro_assembler.leave_the_activation_stack();
    let assembler = macro_assembler.assembler();
    assembler.jump(innermost);
    assembler.bind(walk);
    macro_assembler.leave_the_activation_stack();
    // The walk, handed the exiting frame's register 0, steps from that
    // frame down and answers how many frames it materializes, and one.
    macro_assembler.call_leaf(
        Leaf::WalkExit.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Immediate(0),
            LeafArgument::Immediate(0),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.store(Width::Word64, cursor, roles.leaf_result);
    assembler.bind(next);
    assembler.load(Width::Word64, scratch, cursor);
    assembler.compare_immediate(scratch, 1);
    assembler.jump_if(Condition::Equal, innermost);
    // Each frame the walk found, outermost first.
    macro_assembler.call_leaf(
        Leaf::MaterializeFrame.index(),
        [
            LeafArgument::Immediate(0),
            LeafArgument::Immediate(0),
            LeafArgument::Immediate(0),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, scratch, cursor);
    assembler.add_immediate(scratch, -1);
    assembler.store(Width::Word64, cursor, scratch);
    assembler.jump(next);
    assembler.bind(innermost);
    macro_assembler.call_leaf(
        Leaf::MaterializeInnermost.index(),
        [
            LeafArgument::Block(BlockWord::ExitCodeAddress),
            LeafArgument::Block(BlockWord::ExitKind),
            LeafArgument::Block(BlockWord::ExitProgramCounter),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.bind(done);
    assembler.load(Width::Word64, roles.exit_kind(), exit_kind);
    assembler.load(Width::Word64, roles.stack_pointer, saved_stack_pointer);
    macro_assembler.restore_host_preserved_floats();
    let assembler = macro_assembler.assembler();
    for register in abi.callee_saved().iter().rev() {
        assembler.pop(*register);
    }
    macro_assembler.return_to_rust();
    let stub = finish_stub(macro_assembler);
    let past_standing = stub.label_offsets[leaves.index()].expect("internal: a bound label");
    (stub, past_standing)
}

/// The resume stub, through which frames that stood through a collection go
/// on (`jit::standing`): entered as the entry stub is, it saves what the
/// convention has its callee preserve in the same places, so that the exit
/// stub and the code after the entry's call find them where they look; then
/// it loads every register from the word the exit stub saved it in, which the
/// collector has kept current, and jumps to the address in `MachineEntry`,
/// where the code goes on, or into the exit stub, past where it asked whether
/// the frames stand. No call of its own: the frames keep the return
/// addresses they hold, the entry's among them, the one of the stub it was
/// entered through.
pub(crate) fn assemble_resume_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    let roles = macro_assembler.roles();
    let machine_entry = macro_assembler.block_word(BlockWord::MachineEntry);
    let saved_stack_pointer = macro_assembler.block_word(BlockWord::SavedStackPointer);
    macro_assembler.enter_from_rust();
    let assembler = macro_assembler.assembler();
    for register in abi.callee_saved() {
        assembler.push(*register);
    }
    macro_assembler.save_host_preserved_floats();
    let assembler = macro_assembler.assembler();
    assembler.move_register(roles.context, abi.first_argument());
    assembler.store(Width::Word64, saved_stack_pointer, roles.stack_pointer);
    macro_assembler.fix_leaf_frame();
    macro_assembler.load_registers();
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, roles.idiom_scratch, machine_entry);
    assembler.jump_register(roles.idiom_scratch);
    finish_stub(macro_assembler)
}

/// The return stub, which a frame that is to leave its code returns into in
/// that code's place (`jit::leaving`), its callee's value in the leaf
/// result's register: an exit of a kind of its own
/// (`ExitKind::LeftAtReturn`), which hands the exit stub the value where any
/// other hands its program counter, and in place of an address of a body
/// none, since the walk begins at the frame's record. Entered by a return,
/// never by a call, as the code after a call is, and by the cut's jump in
/// place of its home's return: it has no return address of its own to save,
/// so nothing of `enter_called` begins it
/// (`r[vm.machine.return-address-slot]`).
pub(crate) fn assemble_return_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    let roles = macro_assembler.roles();
    let exit_stub = macro_assembler.block_word(BlockWord::ExitStub);
    let assembler = macro_assembler.assembler();
    // First: the kind may go into the register the value came in.
    assembler.move_register(roles.exit_program_counter(), roles.leaf_result);
    assembler.move_immediate(roles.exit_kind(), ExitKind::LeftAtReturn as u64);
    assembler.move_immediate(roles.exit_code_address(), 0);
    assembler.load(Width::Word64, roles.idiom_scratch, exit_stub);
    assembler.jump_register(roles.idiom_scratch);
    finish_stub(macro_assembler)
}

/// The cut stub, which a `NonLocalReturn`'s template jumps to with the
/// program counter in the leaf result's register, the block's register 0
/// in the frame register, and in the return address's the address in its
/// own code it goes on at when the cut declines, which names the block's
/// body (`jit::cut`). It is no call, so that nothing is pushed past the
/// block's frame. It hands the cut the three (`Leaf::Cut`), then has it step
/// from frame to frame (`Leaf::CutFrame`), whose return addresses the cut
/// reads where the frames keep them, until it answers. On `cut::EXIT` it
/// goes back, nothing changed, and the template exits at the
/// `NonLocalReturn`; on an address -- the home's own return address, the
/// frames above the home and the home popped -- it never goes back, but
/// loads the frame register and the value the cut wrote into the block, and
/// jumps there, as the home's `ret` would have: into the code after the call
/// of the home's caller's send, which stores the value and puts the stack
/// pointer at its own frame's end, or into the entry or the call stub, which
/// takes up the thread's.
pub(crate) fn assemble_cut_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    let roles = macro_assembler.roles();
    let declined = macro_assembler.block_word(BlockWord::StubReturnAddress);
    let frame_register = macro_assembler.block_word(BlockWord::CutFrameRegister);
    let value = macro_assembler.block_word(BlockWord::CutValue);
    let answer = roles.leaf_result;
    let next = roles.send_entry;
    let assembler = macro_assembler.assembler();
    let (walk, decided, refused) = (assembler.label(), assembler.label(), assembler.label());
    assembler.store(Width::Word64, declined, roles.return_address);
    macro_assembler.call_leaf(
        Leaf::Cut.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Register(answer),
            LeafArgument::Register(roles.return_address),
        ],
    );
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(answer, i32::from(super::cut::EXIT));
    assembler.jump_if(Condition::Equal, refused);
    assembler.bind(walk);
    macro_assembler.call_leaf(Leaf::CutFrame.index(), [LeafArgument::Immediate(0); 3]);
    let assembler = macro_assembler.assembler();
    assembler.compare_immediate(answer, i32::from(super::cut::CONTINUE));
    assembler.jump_if(Condition::NotEqual, decided);
    assembler.jump(walk);
    assembler.bind(decided);
    assembler.compare_immediate(answer, i32::from(super::cut::EXIT));
    assembler.jump_if(Condition::Equal, refused);
    assembler.move_register(next, answer);
    assembler.load(Width::Word64, roles.frame, frame_register);
    assembler.load(Width::Word64, answer, value);
    assembler.jump_register(next);
    assembler.bind(refused);
    assembler.load(Width::Word64, next, declined);
    assembler.jump_register(next);
    finish_stub(macro_assembler)
}

/// The miss stub, which a send's cell names for a method whose body has no
/// machine code yet, and which the polymorphic and megamorphic stubs end
/// in where they find no entry for the send (`emit_miss`).
pub(crate) fn assemble_miss_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    emit_miss(&mut macro_assembler);
    finish_stub(macro_assembler)
}

/// The miss: code entered as the callee is, the frame register at the
/// callee's register 0 and the send's return address where the call left it
/// (`MacroAssembler::begin_called_stub`), which names the send. The miss leaf
/// decides it (`Leaf::Miss`), its receiver, in the role `callee_receiver`
/// until then, handed over in the machine words, and answers the callee's
/// machine entry, which the code jumps to as though the send had called it,
/// the callee's receiver and current class the leaf handed over in the roles'
/// `callee_receiver` and `callee_class`, or 0, at which it refuses the call
/// so that the caller re-executes the send.
pub(super) fn emit_miss(macro_assembler: &mut MacroAssembler) {
    let roles = macro_assembler.roles();
    let machine_words = roles.idiom_scratch;
    macro_assembler.load_machine_words(machine_words);
    let receiver = MacroAssembler::machine_word(machine_words, MachineWord::CalleeReceiver);
    // First: the return address takes the receiver's register.
    macro_assembler
        .assembler()
        .store(Width::Word64, receiver, roles.callee_receiver());
    macro_assembler.load_return_address(roles.return_address);
    macro_assembler.call_leaf(
        Leaf::Miss.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Register(roles.return_address),
            LeafArgument::Immediate(0),
        ],
    );
    let answer = roles.leaf_result;
    macro_assembler.assembler().compare_immediate(answer, 0);
    macro_assembler.exit_if(
        Condition::Equal,
        ExitKind::PushRefused,
        REFUSED_WITHOUT_MACHINE_CODE,
    );
    // No cell: after a miss the site's own entry need not be the decision
    // for this receiver, so the leaf stub, if that is what is entered,
    // decides the send rather than run the entry.
    macro_assembler
        .assembler()
        .move_immediate(roles.send_cells, 0);
    macro_assembler.load_machine_words(machine_words);
    let class = MacroAssembler::machine_word(machine_words, MachineWord::CalleeClass);
    let assembler = macro_assembler.assembler();
    assembler.load(Width::Word64, roles.callee_receiver(), receiver);
    assembler.load(Width::Word64, roles.callee_class(), class);
    assembler.jump_register(answer);
}

/// The stub a `SendMirror` calls whose row runs with the compiled frames
/// standing (`MachineCall::Standing`): called as any callee is, so that the
/// sender is found and described by the address the call returns to, it has
/// Rust run the row (`Leaf::Operation`) and returns what that answers: the
/// row's value, or the word a declined row answers, which the sender tells
/// apart. Where the row did not run it refuses the call, so that the
/// interpreter runs the send from its start.
pub(crate) fn assemble_operation_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    let roles = macro_assembler.roles();
    macro_assembler.load_return_address(roles.return_address);
    macro_assembler.call_leaf(
        Leaf::Operation.index(),
        [
            LeafArgument::Register(roles.frame),
            LeafArgument::Register(roles.return_address),
            LeafArgument::Immediate(0),
        ],
    );
    macro_assembler
        .assembler()
        .compare_immediate(roles.leaf_result, NO_VALUE_IMMEDIATE);
    macro_assembler.exit_if(Condition::Equal, ExitKind::PushRefused, 0);
    macro_assembler.assembler().return_();
    finish_stub(macro_assembler)
}

/// The stub a send's cell names for a target machine code does not run: a
/// method with a fast path, a handler, a body the JIT left out or refused,
/// every target that is no method. It refuses the call, so that the
/// interpreter runs the callee above the caller, or the caller's send where it
/// cannot.
pub(crate) fn assemble_refusing_stub(abi: Abi) -> Assembled {
    let mut macro_assembler = MacroAssembler::new(abi);
    macro_assembler.begin_called_stub();
    emit_refusal_without_machine_code(&mut macro_assembler);
    finish_stub(macro_assembler)
}

/// Refuses the call a stub was called with, its receiver, its callee's current
/// class and the cell it went through still in the roles `callee_receiver`,
/// `callee_class` and `send_cells`, for a callee without machine code
/// (`REFUSED_WITHOUT_MACHINE_CODE`): what the send was decided to is handed
/// over with it.
pub(super) fn emit_refusal_without_machine_code(macro_assembler: &mut MacroAssembler) {
    let roles = macro_assembler.roles();
    macro_assembler.load_machine_words(roles.idiom_scratch);
    let receiver = MacroAssembler::machine_word(roles.idiom_scratch, MachineWord::CalleeReceiver);
    let class = MacroAssembler::machine_word(roles.idiom_scratch, MachineWord::CalleeClass);
    let cell = macro_assembler.block_word(BlockWord::RefusedCell);
    let assembler = macro_assembler.assembler();
    assembler.store(Width::Word64, receiver, roles.callee_receiver());
    assembler.store(Width::Word64, class, roles.callee_class());
    assembler.store(Width::Word64, cell, roles.send_cells);
    macro_assembler.exit(ExitKind::PushRefused, REFUSED_WITHOUT_MACHINE_CODE);
}

/// Running machine code on a fake frame, for the tests of the stubs and
/// the idioms: a zone holding both stubs, bodies installed after them.
#[cfg(test)]
pub(super) mod testing {
    use ns_assembler::Assembled;
    use ns_memory::{CodeOffset, CodeWriter, CodeZone, ENTRY_BLOCK_WORDS, EntryBlock, Leaf};

    use super::{
        BlockWord, Entered, MachineExit, assemble_call_stub, assemble_closure_call_stub,
        assemble_entry_stub, assemble_exit_stub, decode_exit,
    };
    use crate::heap::machine_words::{MachineWord, MachineWords};
    use crate::heap::{Heap, Immediate};
    use crate::jit::macro_assembler::{Abi, MacroAssembler};

    /// Every piece of code starts at a multiple of this.
    const ALIGNMENT: u32 = 64;

    /// The words of the entry block and the machine words a run is given.
    type GivenWords<'run> = (&'run [(BlockWord, u64)], &'run [(MachineWord, u64)]);

    pub(crate) struct Machine {
        zone: CodeWriter,
        entry: CodeOffset,
        call: CodeOffset,
        closure_call: CodeOffset,
        exit: CodeOffset,
        next: u32,
        /// Block words every run sets besides the frame's and the stubs'.
        block_words: Vec<(BlockWord, u64)>,
        /// Machine words every run sets besides the safepoint request.
        machine_words: Vec<(MachineWord, u64)>,
        /// The layout of the frames the bodies return from
        /// (`Machine::lay_frames`).
        laid_out: Option<(u16, u32)>,
    }

    impl Machine {
        pub(crate) fn new() -> Machine {
            let zone = CodeZone::reserve(1 << 16).expect("a zone");
            let mut machine = Machine {
                zone,
                entry: CodeOffset(0),
                call: CodeOffset(0),
                closure_call: CodeOffset(0),
                exit: CodeOffset(0),
                next: 0,
                block_words: Vec::new(),
                machine_words: Vec::new(),
                laid_out: None,
            };
            machine.entry = machine.install(&assemble_entry_stub(Abi::host()));
            machine.call = machine.install(&assemble_call_stub(Abi::host()));
            machine.closure_call = machine.install(&assemble_closure_call_stub(Abi::host()));
            machine.exit = machine.install(&assemble_exit_stub(Abi::host()).0);
            machine
        }

        pub(crate) fn install(&mut self, assembled: &Assembled) -> CodeOffset {
            let offset = CodeOffset(self.next);
            self.zone.write(offset, &assembled.bytes).expect("written");
            let length = u32::try_from(assembled.bytes.len()).expect("small");
            self.next = (self.next + length).next_multiple_of(ALIGNMENT);
            offset
        }

        /// Makes every later run set the block's `word` to `value`, as
        /// the JIT sets a lasting word: an address a body under test
        /// reaches through the block.
        pub(crate) fn set_block_word(&mut self, word: BlockWord, value: u64) {
            self.block_words.push((word, value));
        }

        /// Makes every later run set the machine word `word` to `value`:
        /// what a body under test reads of the heap there.
        pub(crate) fn set_machine_word(&mut self, word: MachineWord, value: u64) {
            self.machine_words.push((word, value));
        }

        /// Makes every later run enter its body as one whose frame keeps
        /// its return address past `arguments` arguments and ends before
        /// register `extent`, as a body that returns is to be entered.
        /// Without it the address lies past the frame's words, where no body
        /// that only exits looks for it.
        pub(crate) fn lay_frames(&mut self, arguments: u16, extent: u32) {
            self.laid_out = Some((arguments, extent));
        }

        /// The executable address of the code installed at `offset`.
        pub(crate) fn executable_address(&self, offset: CodeOffset) -> u64 {
            self.zone.zone().executable_address(offset) as u64
        }

        /// Installs the body `build` writes and finishes.
        pub(crate) fn body(&mut self, build: impl FnOnce(&mut MacroAssembler)) -> CodeOffset {
            let mut macro_assembler = MacroAssembler::new(Abi::host());
            build(&mut macro_assembler);
            let assembled = macro_assembler.finish().expect("assembled");
            self.install(&assembled)
        }

        /// Runs `body` on `frame`, its registers starting `register_base`
        /// words into it, and answers the exit and the block.
        pub(crate) fn run<C>(
            &self,
            body: CodeOffset,
            frame: &mut [u64],
            register_base: u64,
            safepoint_requested: bool,
            context: &mut C,
            leaves: &[Leaf<C>],
        ) -> (MachineExit, [u64; ENTRY_BLOCK_WORDS]) {
            run_with(
                self.zone.zone(),
                [self.entry, self.exit],
                (body, false),
                (frame, register_base, self.laid_out),
                safepoint_requested,
                context,
                leaves,
                (&self.block_words, &self.machine_words),
            )
        }

        /// `run`, but entering `body` through the call stub, as an
        /// interpreter's send calls a compiled callee: `body` begins with
        /// `begin_frame`, as a prologue does, where `run`'s body, which
        /// the entry stub calls as an instruction inside a body, does not.
        pub(crate) fn run_called<C>(
            &self,
            body: CodeOffset,
            frame: &mut [u64],
            context: &mut C,
            leaves: &[Leaf<C>],
        ) -> (MachineExit, [u64; ENTRY_BLOCK_WORDS]) {
            self.run_entered(Entered::ByCall, body, frame, 0, context, leaves)
        }

        /// Runs `body`, entered as `entered` says -- a call's through its
        /// `begin_frame`, a push's past it --, on `frame`, its registers
        /// starting `register_base` words into it.
        pub(crate) fn run_entered<C>(
            &self,
            entered: Entered,
            body: CodeOffset,
            frame: &mut [u64],
            register_base: u64,
            context: &mut C,
            leaves: &[Leaf<C>],
        ) -> (MachineExit, [u64; ENTRY_BLOCK_WORDS]) {
            let stub = match entered {
                Entered::AtPush => self.entry,
                Entered::ByCall => self.call,
                Entered::ByClosureCall => self.closure_call,
            };
            run_with(
                self.zone.zone(),
                [stub, self.exit],
                (body, entered != Entered::AtPush),
                (frame, register_base, self.laid_out),
                false,
                context,
                leaves,
                (&self.block_words, &self.machine_words),
            )
        }
    }

    /// Runs `body` of `zone`, whose entry and exit stubs are `stubs`, on
    /// `frame`, its registers starting `register_base` words into it and
    /// laid out as `laid_out` says (`Machine::lay_frames`), and answers the
    /// exit and the block, its words `block_words` set too.
    #[expect(
        clippy::too_many_arguments,
        reason = "a test's one way to run code; each argument is a part of the fake frame"
    )]
    pub(crate) fn run_in<C>(
        zone: &CodeZone,
        stubs: [CodeOffset; 2],
        body: CodeOffset,
        (frame, register_base, laid_out): (&mut [u64], u64, Option<(u16, u32)>),
        safepoint_requested: bool,
        context: &mut C,
        leaves: &[Leaf<C>],
        block_words: &[(BlockWord, u64)],
    ) -> (MachineExit, [u64; ENTRY_BLOCK_WORDS]) {
        run_with(
            zone,
            stubs,
            (body, false),
            (frame, register_base, laid_out),
            safepoint_requested,
            context,
            leaves,
            (block_words, &[]),
        )
    }

    /// `run_in`, the machine words `machine_word_values` set as well, the
    /// ordinary end among them given as a position, 0 when not given. The
    /// code runs on the words of `frame` laid out as the activation stack
    /// lays them, word 0 at the highest address, so that a test names a
    /// register by its index, with room past them for the calls the code
    /// makes and for what the operating system writes there; the entered
    /// frame's return address lies as `Machine::lay_frames` says, and its
    /// word in `frame` stays as it was, but for a zero in its reified word's
    /// place, which comes back as the `nil` it ran with.
    #[expect(
        clippy::too_many_arguments,
        reason = "a test's one way to run code; each argument is a part of the fake frame"
    )]
    fn run_with<C>(
        zone: &CodeZone,
        stubs: [CodeOffset; 2],
        (body, by_call): (CodeOffset, bool),
        (frame, register_base, laid_out): (&mut [u64], u64, Option<(u16, u32)>),
        safepoint_requested: bool,
        context: &mut C,
        leaves: &[Leaf<C>],
        (block_words, machine_word_values): GivenWords<'_>,
    ) -> (MachineExit, [u64; ENTRY_BLOCK_WORDS]) {
        const ROOM_PAST_THE_FRAME: usize = 1024;
        // The exit stub asks whether the frames stand, which none here does.
        let mut every_leaf: Vec<Leaf<C>> = leaves.to_vec();
        let stands = crate::jit::leaves::Leaf::Stands.index().0 as usize;
        every_leaf.resize(every_leaf.len().max(stands + 1), |_, _| {
            panic!("a leaf the test gives none for")
        });
        every_leaf[stands] = |_, _| 0;
        let [entry, exit] = stubs;
        let block = EntryBlock::new();
        let set = |word: BlockWord, value: u64| block.set(word.index(), value);
        let mut stack = vec![0; ROOM_PAST_THE_FRAME];
        stack.extend(frame.iter().rev());
        let lowest = stack.as_mut_ptr().expose_provenance() as u64;
        // Wrapping: a test may name an end past its frame's words.
        let origin = lowest.wrapping_add(stack.len() as u64 * 8).wrapping_sub(8);
        let address_of = |position: u64| origin.wrapping_sub(position.wrapping_mul(8));
        set(BlockWord::StackOrigin, origin);
        set(BlockWord::RegisterBase, register_base);
        // A frame a test leaves zero is not reified all the same, which a
        // debug build's return holds it to.
        if let Some((arguments, _)) = laid_out {
            let reified = u64::from(Heap::machine_divorce(arguments).reified_register);
            let position = usize::try_from(register_base + reified).expect("a small frame");
            let word = &mut stack[ROOM_PAST_THE_FRAME + frame.len() - 1 - position];
            if *word == 0 {
                *word = Immediate::NIL.bits();
            }
        }
        let past_the_frame = frame.len() as u64;
        let (return_address, end) = laid_out.map_or(
            (past_the_frame, past_the_frame + 1),
            |(arguments, extent)| {
                (
                    register_base + u64::from(arguments),
                    register_base + u64::from(extent),
                )
            },
        );
        // A call pushes it, right below the last argument.
        let first = if by_call { return_address } else { end };
        set(BlockWord::EnteredReturnAddress, address_of(return_address));
        set(
            BlockWord::EnteredStackPointer,
            address_of(first.wrapping_sub(1)),
        );
        set(
            BlockWord::MachineEntry,
            zone.executable_address(body) as u64,
        );
        set(BlockWord::ExitStub, zone.executable_address(exit) as u64);
        let machine_words = MachineWords::new();
        machine_words.set(
            MachineWord::SafepointRequested,
            u64::from(safepoint_requested),
        );
        machine_words.set(MachineWord::OrdinaryStackEnd, origin);
        for (word, value) in machine_word_values {
            let value = match word {
                MachineWord::OrdinaryStackEnd => address_of(*value),
                _ => *value,
            };
            machine_words.set(*word, value);
        }
        set(BlockWord::MachineWords, machine_words.address() as u64);
        for (word, value) in block_words {
            set(*word, *value);
        }
        let kind = zone.enter(entry, &block, context, &every_leaf);
        assert_eq!(kind, block.get(BlockWord::ExitKind.index()));
        let written = stack[ROOM_PAST_THE_FRAME..].iter().rev();
        for (position, (word, written)) in (0..).zip(frame.iter_mut().zip(written)) {
            if position != return_address {
                *word = *written;
            }
        }
        let words = std::array::from_fn(|index| block.get(index));
        (decode_exit(&block, kind), words)
    }
}

/// The entry stubs' saves of the host's float registers, read back by the
/// decoders `ns-assembler`'s encodings are held to, under every
/// convention on every host.
#[cfg(test)]
mod host_float_tests {
    use ns_assembler::{Assembled, FloatRegister};

    use super::{
        SavedRegisters, assemble_call_stub, assemble_closure_call_stub, assemble_entry_stub,
        assemble_exit_stub, assemble_resume_stub,
    };
    use crate::jit::macro_assembler::{Abi, Roles};

    /// The stores and the loads of float registers through the stack
    /// pointer in `assembled`, each with its displacement, in order; and,
    /// on x64, the stack pointer's depth below the stub's caller's at the
    /// first store, so that the save's room can be checked aligned; and
    /// apart from those the stores of whole registers into the entry block,
    /// each register's number with its displacement.
    #[derive(Default)]
    struct Accesses {
        stores: Vec<(FloatRegister, i64)>,
        loads: Vec<(FloatRegister, i64)>,
        depth_at_first_store: Option<i64>,
        general_into_the_block: Vec<(u8, i64)>,
        floats_into_the_block: Vec<(u8, i64)>,
        /// The general registers loaded from the entry block, by number, and
        /// from which displacement, and the float ones.
        general_from_the_block: Vec<(u8, i64)>,
        floats_from_the_block: Vec<(u8, i64)>,
    }

    fn x64_accesses(assembled: &Assembled) -> Accesses {
        use iced_x86::{Decoder, DecoderOptions, Mnemonic, OpKind, Register};

        let mut accesses = Accesses::default();
        // The return address the caller's `call` pushed.
        let mut depth = 8_i64;
        let float = |register: Register| {
            let number = (register as u32)
                .checked_sub(Register::XMM0 as u32)
                .and_then(|number| u8::try_from(number).ok())
                .filter(|number| *number < 16);
            FloatRegister(number.expect("an xmm register"))
        };
        for instruction in Decoder::new(64, &assembled.bytes, DecoderOptions::NONE) {
            match instruction.mnemonic() {
                Mnemonic::Push => depth += 8,
                Mnemonic::Lea if instruction.op0_register() == Register::RSP => {
                    depth -= instruction.memory_displacement64().cast_signed();
                }
                Mnemonic::Movups => {
                    let (memory, register) = if instruction.op0_kind() == OpKind::Memory {
                        (&mut accesses.stores, instruction.op1_register())
                    } else {
                        (&mut accesses.loads, instruction.op0_register())
                    };
                    assert_eq!(instruction.memory_base(), Register::RSP);
                    if memory.is_empty() && instruction.op0_kind() == OpKind::Memory {
                        accesses.depth_at_first_store = Some(depth);
                    }
                    memory.push((
                        float(register),
                        instruction.memory_displacement64().cast_signed(),
                    ));
                }
                Mnemonic::Mov
                    if instruction.op0_kind() == OpKind::Memory
                        && instruction.op1_kind() == OpKind::Register
                        && instruction.memory_base() == Register::R14 =>
                {
                    let register = instruction.op1_register();
                    let number = (register as u32)
                        .checked_sub(Register::RAX as u32)
                        .and_then(|number| u8::try_from(number).ok())
                        .filter(|number| *number < 16);
                    accesses.general_into_the_block.push((
                        number.expect("a whole register"),
                        instruction.memory_displacement64().cast_signed(),
                    ));
                }
                Mnemonic::Mov
                    if instruction.op1_kind() == OpKind::Memory
                        && instruction.memory_base() == Register::R14 =>
                {
                    let number = instruction.op0_register() as u32 - Register::RAX as u32;
                    accesses.general_from_the_block.push((
                        u8::try_from(number).expect("a whole register"),
                        instruction.memory_displacement64().cast_signed(),
                    ));
                }
                Mnemonic::Movsd if instruction.memory_base() == Register::R14 => {
                    let (floats, register) = if instruction.op0_kind() == OpKind::Memory {
                        (
                            &mut accesses.floats_into_the_block,
                            instruction.op1_register(),
                        )
                    } else {
                        (
                            &mut accesses.floats_from_the_block,
                            instruction.op0_register(),
                        )
                    };
                    floats.push((
                        float(register).0,
                        instruction.memory_displacement64().cast_signed(),
                    ));
                }
                Mnemonic::Movsd | Mnemonic::Movaps | Mnemonic::Movdqu | Mnemonic::Movdqa => {
                    panic!("a float register saved otherwise: {instruction}");
                }
                _ => {}
            }
        }
        accesses
    }

    fn aarch64_accesses(assembled: &Assembled) -> Accesses {
        use yaxpeax_arch::{Decoder, U8Reader};
        use yaxpeax_arm::armv8::a64::{
            InstDecoder, Instruction, Opcode, Operand, SIMDSizeCode, SizeCode,
        };

        /// The stack pointer's number as a memory operand's base.
        const STACK_POINTER: u16 = 31;
        /// `x20`'s, the entry block's register (`Roles::context`).
        const CONTEXT: u16 = 20;

        let mut accesses = Accesses::default();
        let decoder = InstDecoder::default();
        for word in assembled.bytes.chunks(4) {
            let mut instruction = Instruction::default();
            decoder
                .decode_into(&mut instruction, &mut U8Reader::new(word))
                .expect("every word decodes");
            if let (
                Opcode::STR | Opcode::STUR,
                Operand::RegPreIndex(CONTEXT, displacement, false),
            ) = (instruction.opcode, instruction.operands[1])
            {
                let displacement = i64::from(displacement);
                match instruction.operands[0] {
                    Operand::Register(SizeCode::X, number) => {
                        let number = u8::try_from(number).expect("a register");
                        accesses.general_into_the_block.push((number, displacement));
                    }
                    Operand::SIMDRegister(SIMDSizeCode::D, number) => {
                        let number = u8::try_from(number).expect("a float register");
                        accesses.floats_into_the_block.push((number, displacement));
                    }
                    _ => panic!("a part of a register saved: {instruction}"),
                }
                continue;
            }
            if let (
                Opcode::LDR | Opcode::LDUR,
                Operand::RegPreIndex(CONTEXT, displacement, false),
            ) = (instruction.opcode, instruction.operands[1])
            {
                let displacement = i64::from(displacement);
                let (loads, number) = match instruction.operands[0] {
                    Operand::Register(_, number) => (&mut accesses.general_from_the_block, number),
                    Operand::SIMDRegister(_, number) => {
                        (&mut accesses.floats_from_the_block, number)
                    }
                    _ => panic!("no register loaded: {instruction}"),
                };
                loads.push((u8::try_from(number).expect("a register"), displacement));
                continue;
            }
            // Only a memory access of a float register is a save or a
            // restore; any other float instruction is no concern here.
            let accessed = match instruction.opcode {
                Opcode::STR | Opcode::STUR => &mut accesses.stores,
                Opcode::LDR | Opcode::LDUR => &mut accesses.loads,
                Opcode::STP | Opcode::LDP => {
                    assert!(
                        !matches!(instruction.operands[0], Operand::SIMDRegister(..)),
                        "a float register saved in pairs: {instruction}"
                    );
                    continue;
                }
                _ => continue,
            };
            let Operand::SIMDRegister(size, number) = instruction.operands[0] else {
                continue;
            };
            assert_eq!(size, SIMDSizeCode::D, "the d view saved: {instruction}");
            let register = FloatRegister(u8::try_from(number).expect("a float register"));
            let Operand::RegPreIndex(STACK_POINTER, displacement, false) = instruction.operands[1]
            else {
                panic!("a float register accessed other than at the stack pointer: {instruction}");
            };
            accessed.push((register, i64::from(displacement)));
        }
        accesses
    }

    fn accesses(abi: Abi, assembled: &Assembled) -> Accesses {
        match abi {
            Abi::Windows64 | Abi::SystemV => x64_accesses(assembled),
            Abi::Aapcs64 => aarch64_accesses(assembled),
        }
    }

    /// Each entry stub stores every register the host convention has its
    /// callee preserve once, at its own place in a room aligned to 16
    /// bytes, and loads each from there once on its return; the exit
    /// stub, through which every exit leaves, loads each once and stores
    /// none. Under System V nothing is saved.
    // spec: vm.machine.host-float-registers-preserved
    #[test]
    fn the_entry_stubs_save_and_restore_every_host_preserved_float_register() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let preserved = Roles::of_abi(abi).host_preserved_floats;
            assert_eq!(preserved.is_empty(), abi == Abi::SystemV);
            let each = if abi == Abi::Aapcs64 { 8 } else { 16 };
            for (name, stub) in [
                ("entry", assemble_entry_stub(abi)),
                ("call", assemble_call_stub(abi)),
                ("closure call", assemble_closure_call_stub(abi)),
            ] {
                let found = accesses(abi, &stub);
                let saved: Vec<FloatRegister> =
                    found.stores.iter().map(|(register, _)| *register).collect();
                let restored: Vec<FloatRegister> =
                    found.loads.iter().map(|(register, _)| *register).collect();
                assert_eq!(saved, preserved, "{abi:?} {name} stub saves");
                assert_eq!(restored, preserved, "{abi:?} {name} stub restores");
                assert_eq!(
                    found.stores, found.loads,
                    "{abi:?} {name}: from where saved"
                );
                for (index, (_, displacement)) in found.stores.iter().enumerate() {
                    let index = i64::try_from(index).expect("few");
                    assert_eq!(*displacement, index * each, "{abi:?} {name}");
                }
                if let Some(depth) = found.depth_at_first_store {
                    assert_eq!(depth % 16, 0, "{abi:?} {name}: the room aligned");
                }
            }
            let exit = accesses(abi, &assemble_exit_stub(abi).0);
            assert!(
                exit.stores.is_empty(),
                "{abi:?}: the exit stub saves nothing for the host"
            );
            let restored: Vec<FloatRegister> =
                exit.loads.iter().map(|(register, _)| *register).collect();
            assert_eq!(restored, preserved, "{abi:?}: the exit stub restores");
        }
    }

    /// The resume stub saves what the host preserves where the entry stubs
    /// do, for the exit stub or the code after the entry's call to restore,
    /// and loads from the entry block every register the exit stub stored,
    /// but the block's own address and the scratch register it jumps
    /// through.
    // spec: vm.machine.host-float-registers-preserved
    // spec: vm.machine.standing-frames
    #[test]
    fn the_resume_stub_loads_what_the_exit_stub_stored() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let resume = accesses(abi, &assemble_resume_stub(abi));
            let entry = accesses(abi, &assemble_entry_stub(abi));
            assert_eq!(resume.stores, entry.stores, "{abi:?}");
            assert!(resume.loads.is_empty(), "{abi:?}");
            let exit = accesses(abi, &assemble_exit_stub(abi).0);
            let first = i64::try_from(SavedRegisters::word_of(0) * 8).expect("small");
            let sorted = |accesses: &[(u8, i64)]| {
                let mut sorted: Vec<(u8, i64)> = accesses
                    .iter()
                    .filter(|(number, place)| {
                        *place >= first
                            && ![roles.context.0, roles.idiom_scratch.0].contains(number)
                    })
                    .copied()
                    .collect();
                sorted.sort_unstable();
                sorted
            };
            assert_eq!(
                sorted(&resume.general_from_the_block),
                sorted(&exit.general_into_the_block),
                "{abi:?}"
            );
            assert_eq!(
                resume.floats_from_the_block, exit.floats_into_the_block,
                "{abi:?}"
            );
        }
    }

    /// The exit stub stores every register a value may be allocated to, and
    /// every other but the ones no code holds a value in, whole, each into
    /// the entry block's word for its number.
    // spec: vm.machine.exit-writes-every-scope
    #[test]
    fn the_exit_stub_saves_every_register_a_value_may_be_in() {
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            let roles = Roles::of_abi(abi);
            let exit = accesses(abi, &assemble_exit_stub(abi).0);
            let displacement = |word: usize| i64::try_from(word * 8).expect("small");
            let first = displacement(SavedRegisters::word_of(0));
            let general: Vec<(u8, i64)> = exit
                .general_into_the_block
                .into_iter()
                .filter(|(_, into)| *into >= first)
                .collect();
            for (number, into) in &general {
                assert_eq!(*into, displacement(SavedRegisters::word_of(*number)));
            }
            for (number, into) in &exit.floats_into_the_block {
                assert_eq!(*into, displacement(SavedRegisters::word_of_float(*number)));
            }
            let named = |saved: &[(u8, i64)], number| saved.iter().any(|(each, _)| *each == number);
            for register in roles.allocatable.iter().chain(roles.scratch) {
                assert!(named(&general, register.0), "{abi:?}: {register:?}");
            }
            for register in roles.float_allocatable.iter().chain(&roles.float_scratch) {
                assert!(
                    named(&exit.floats_into_the_block, register.0),
                    "{abi:?}: {register:?}"
                );
            }
        }
    }
}

/// The stubs run as machine code, on every architecture with an encoder:
/// each register a test names is a role, a scratch register or a free
/// survivor of the host's.
#[cfg(all(test, ns_jit))]
mod tests {
    use ns_assembler::Register;
    use ns_memory::Leaf;

    use super::testing::Machine;
    use super::{BlockWord, Entered, ExitKind, MachineExit, SavedRegisters};
    use crate::jit::FrameLayout;
    use crate::jit::macro_assembler::{
        Abi, LeafArgument, LeafIndex, MacroAssembler, Roles, leaf_call_argument_registers,
    };

    /// How many arguments the frames of these tests' bodies that return
    /// take, the fewest of a frame that holds nothing a test writes past
    /// them, and one past the word the frame keeps its return address in,
    /// where it ends.
    const ARGUMENTS: u16 = 13;
    const EXTENT: u32 = 14;

    /// A machine whose bodies return from such frames.
    fn machine() -> Machine {
        let mut machine = Machine::new();
        machine.lay_frames(ARGUMENTS, EXTENT);
        machine
    }

    /// Lays out the frame of a body `machine` runs, entered past its
    /// prologue.
    fn lays_its_frame(macro_assembler: &mut MacroAssembler) {
        macro_assembler.set_frame_layout(FrameLayout::of_registers(EXTENT));
    }

    /// Begins a body a call reaches, as its prologue does.
    fn is_called(macro_assembler: &mut MacroAssembler) {
        lays_its_frame(macro_assembler);
        let scratch = macro_assembler.roles().idiom_scratch;
        macro_assembler.begin_frame(ARGUMENTS, false, scratch);
    }

    /// Returns from such a frame, the value in the leaf result's register.
    fn returns(macro_assembler: &mut MacroAssembler) {
        macro_assembler.restore_return_address(ARGUMENTS);
        macro_assembler.assembler().return_();
    }

    /// The host's first `COUNT` scratch registers, in the roles' order:
    /// x64's `rax` and `rcx`, AAPCS64's `x0` and `x1`.
    fn scratch<const COUNT: usize>() -> [Register; COUNT] {
        let roles = Roles::of_abi(Abi::host());
        std::array::from_fn(|index| roles.scratch[index])
    }

    /// What every allocatable register holds where a body leaves through
    /// the exit stub is what the block holds for it once the entry has
    /// returned, whatever the leaves the stub called did to the registers.
    // spec: vm.machine.exit-writes-every-scope
    #[test]
    fn an_exit_leaves_what_every_register_held_in_the_block() {
        fn materializes_nothing(_: &mut u64, _: [u64; 3]) -> u64 {
            0
        }
        let roles = Roles::of_abi(Abi::host());
        let general = |register: Register| 0x5A5A_0000_0000_0000 | u64::from(register.0);
        let double = |number: u8| f64::from(number) + 0.5;
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.set_frame_layout(FrameLayout {
                extent: 4,
                raw_start: 2,
                raw_words: 2,
                ..FrameLayout::default()
            });
            for register in roles.float_allocatable {
                macro_assembler
                    .assembler()
                    .move_immediate(roles.idiom_scratch, double(register.0).to_bits());
                macro_assembler.store_physical_register(2, roles.idiom_scratch);
                macro_assembler.load_float_raw(*register, 0);
            }
            for register in roles.allocatable {
                macro_assembler
                    .assembler()
                    .move_immediate(*register, general(*register));
            }
            macro_assembler.exit(ExitKind::Reexecute, 5);
        });
        let leaves: Vec<Leaf<u64>> =
            vec![materializes_nothing; crate::jit::leaves::Leaf::WalkExit as usize + 1];
        // Called, so that the stub calls the leaf that materializes the
        // callee.
        let (exit, block) = machine.run_called(body, &mut [0; 4], &mut 0, &leaves);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 5 });
        for register in roles.allocatable {
            assert_eq!(
                block[SavedRegisters::word_of(register.0)],
                general(*register),
                "{register:?}"
            );
        }
        for register in roles.float_allocatable {
            assert_eq!(
                block[SavedRegisters::word_of_float(register.0)],
                double(register.0).to_bits(),
                "{register:?}"
            );
        }
    }

    #[test]
    fn the_entry_stub_runs_a_body_that_exits_at_once() {
        let mut machine = Machine::new();
        // The body overwrites every register the entry stub saves and the
        // roles do not pin, so a register the stubs failed to restore
        // shows in the locals Rust keeps across the calls.
        let abi = Abi::host();
        let roles = Roles::of_abi(abi);
        let pinned = [roles.frame, roles.context, roles.object_space];
        let overwritten: Vec<Register> = abi
            .callee_saved()
            .iter()
            .copied()
            .filter(|register| !pinned.contains(register))
            .collect();
        let body = machine.body(|macro_assembler| {
            for register in overwritten {
                macro_assembler.load_immediate_word(register, 0xDEAD_BEEF_0000_0000);
            }
            macro_assembler.exit(ExitKind::Reexecute, 7);
        });
        let mut frame = [0u64; 8];
        let mut live = std::hint::black_box(0u64);
        let mut other = std::hint::black_box(1u64);
        for iteration in 0..1000u64 {
            for _ in 0..2 {
                let (exit, block) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
                assert_eq!(exit, MachineExit::Reexecute { program_counter: 7 });
                assert_eq!(block[BlockWord::ExitProgramCounter.index()], 7);
                assert_eq!(
                    block[BlockWord::ExitKind.index()],
                    ExitKind::Reexecute as u64
                );
            }
            live += iteration;
            other = other.wrapping_mul(3);
        }
        assert_eq!(std::hint::black_box(live), 499_500);
        assert_eq!(std::hint::black_box(other), 3u64.wrapping_pow(1000));
    }

    /// A body that overwrites every float register, then exits or
    /// returns, leaves Rust's floats as they were: whatever the compiler
    /// keeps in a register the host convention preserves across the
    /// entry, the stubs saved and restored.
    // spec: vm.machine.host-float-registers-preserved
    #[test]
    fn a_body_that_clobbers_every_float_register_leaves_the_host_s_floats() {
        use ns_assembler::FloatRegister;

        let abi = Abi::host();
        let float_registers: u8 = if abi == Abi::Aapcs64 { 32 } else { 16 };
        let [garbage] = scratch();
        let mut machine = machine();
        let clobber = |macro_assembler: &mut MacroAssembler| {
            macro_assembler.load_immediate_word(garbage, 0x7FF4_DEAD_BEEF_0001);
            for register in 0..float_registers {
                macro_assembler
                    .assembler()
                    .move_to_float(FloatRegister(register), garbage);
            }
        };
        let exits = machine.body(|macro_assembler| {
            clobber(macro_assembler);
            macro_assembler.exit(ExitKind::Reexecute, 7);
        });
        let returns = machine.body(|macro_assembler| {
            clobber(macro_assembler);
            let roles = macro_assembler.roles();
            macro_assembler.load_immediate_word(roles.leaf_result, 5);
            returns(macro_assembler);
        });
        let mut frame = [0u64; 8];
        let mut values: [f64; 12] = std::array::from_fn(|index| {
            std::hint::black_box(1.5 + f64::from(u32::try_from(index).expect("few")))
        });
        for _ in 0..100 {
            let (exit, _) = machine.run(exits, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(exit, MachineExit::Reexecute { program_counter: 7 });
            for value in &mut values {
                *value = *value * 1.000_001 + 0.25;
            }
            let (exit, _) = machine.run(returns, &mut frame, 0, false, &mut (), &[]);
            assert_eq!(exit, MachineExit::Returned { value: 5 });
            for value in &mut values {
                *value = *value * 0.999_999 - 0.25;
            }
        }
        let mut expected: [f64; 12] =
            std::array::from_fn(|index| 1.5 + f64::from(u32::try_from(index).expect("few")));
        for _ in 0..100 {
            for value in &mut expected {
                *value = *value * 1.000_001 + 0.25;
            }
            for value in &mut expected {
                *value = *value * 0.999_999 - 0.25;
            }
        }
        assert_eq!(std::hint::black_box(values), expected);
    }

    /// The exit stub's other leaves, which an exit with no compiled frame
    /// above the body must not call: recorded as a call of none of the
    /// innermost's arguments, since no panic may unwind through machine
    /// code.
    fn unexpected(recorded: &mut Vec<[u64; 3]>, _arguments: [u64; 3]) -> u64 {
        recorded.push([u64::MAX; 3]);
        0
    }

    fn record_innermost(recorded: &mut Vec<[u64; 3]>, arguments: [u64; 3]) -> u64 {
        recorded.push(arguments);
        0
    }

    /// A callee the call stub called is a frame no interpreted one stands
    /// for, so an exit with no compiled frame above it materializes it as
    /// the innermost; the entry stub's body is the frame the run loop
    /// entered, interpreted already, which the exit leaves alone. The run
    /// loop enters past the prologue a call enters at, as it enters a
    /// compiled body.
    #[test]
    fn an_exit_at_once_materializes_the_callee_the_call_stub_called() {
        let mut machine = Machine::new();
        let mut macro_assembler = MacroAssembler::new(Abi::host());
        // Called through the call stub, as a prologue is.
        is_called(&mut macro_assembler);
        let past_the_prologue = macro_assembler.assembler().label();
        macro_assembler.assembler().bind(past_the_prologue);
        macro_assembler.exit(ExitKind::Reexecute, 7);
        let assembled = macro_assembler.finish().expect("assembled");
        let body = machine.install(&assembled);
        let entered = ns_memory::CodeOffset(
            body.0
                + assembled.label_offsets[past_the_prologue.index()].expect("the label is bound"),
        );
        let leaves: [Leaf<Vec<[u64; 3]>>; 4] =
            [unexpected, unexpected, unexpected, record_innermost];
        assert_eq!(
            crate::jit::leaves::Leaf::MaterializeInnermost.index().0,
            3,
            "the leaf the table records at"
        );
        let mut frame = [0u64; 8];
        let mut recorded = Vec::new();
        let (exit, block) = machine.run_called(body, &mut frame, &mut recorded, &leaves);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 7 });
        assert_eq!(block[BlockWord::EnteredByCall.index()], 1);
        assert_eq!(recorded.len(), 1, "the callee is materialized once");
        let [code_address, kind, program_counter] = recorded[0];
        assert_eq!(code_address, block[BlockWord::ExitCodeAddress.index()]);
        assert_eq!(kind, ExitKind::Reexecute as u64);
        assert_eq!(program_counter, 7);
        recorded.clear();
        let (exit, block) = machine.run(entered, &mut frame, 0, false, &mut recorded, &leaves);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 7 });
        assert_eq!(block[BlockWord::EnteredByCall.index()], 0);
        assert!(recorded.is_empty(), "the entry's frame is the run loop's");
    }

    fn add_arguments(counter: &mut u64, arguments: [u64; 3]) -> u64 {
        *counter += arguments[0] + arguments[1] + arguments[2];
        *counter
    }

    #[test]
    fn a_leaf_call_from_a_body_reaches_the_context() {
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.call_leaf(
                LeafIndex(0),
                [
                    LeafArgument::Immediate(5),
                    LeafArgument::Immediate(6),
                    LeafArgument::Immediate(7),
                ],
            );
            let result = macro_assembler.roles().leaf_result;
            macro_assembler.store_frame_register(0, result);
            macro_assembler.exit(ExitKind::Reexecute, 1);
        });
        let mut frame = [0u64; 8];
        let mut counter = 100u64;
        let leaves: [Leaf<u64>; 1] = [add_arguments];
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut counter, &leaves);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 1 });
        assert_eq!(counter, 118);
        assert_eq!(frame[0], 118, "the leaf's answer");
    }

    fn record_first_call(recorded: &mut [[u64; 3]; 2], arguments: [u64; 3]) -> u64 {
        recorded[0] = arguments;
        0
    }

    fn record_second_call(recorded: &mut [[u64; 3]; 2], arguments: [u64; 3]) -> u64 {
        recorded[1] = arguments;
        0
    }

    #[test]
    fn a_leaf_call_takes_its_operands_from_the_argument_registers_themselves() {
        // Each operand sits in a scratch register another argument is
        // passed in, so moving the arguments one by one would overwrite one
        // before it is read: under Win64 `rcx`, `rdx` and `r8`, under
        // System V `rcx`, `rdx` and `rsi`, under AAPCS64 `x0`, `x1` and
        // `x2`.
        let abi = Abi::host();
        let arguments = leaf_call_argument_registers(abi);
        let passing: Vec<Register> = Roles::of_abi(abi)
            .scratch
            .iter()
            .copied()
            .filter(|register| arguments.contains(register))
            .collect();
        let [first, second, third] = [passing[0], passing[1], passing[2]];
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.load_frame_register(first, 0);
            macro_assembler.load_frame_register(second, 1);
            macro_assembler.load_frame_register(third, 2);
            macro_assembler.call_leaf(
                LeafIndex(0),
                [
                    LeafArgument::Register(third),
                    LeafArgument::Register(first),
                    LeafArgument::Register(second),
                ],
            );
            // Immediates beside a register, the third one too wide for a
            // sign-extended store.
            macro_assembler.load_frame_register(second, 1);
            macro_assembler.call_leaf(
                LeafIndex(1),
                [
                    LeafArgument::Immediate(1 << 40),
                    LeafArgument::Register(second),
                    LeafArgument::Immediate(u64::MAX - (1 << 40)),
                ],
            );
            macro_assembler.exit(ExitKind::Reexecute, 2);
        });
        let mut frame = [11, 22, 33, 0, 0, 0, 0, 0];
        let mut recorded = [[0u64; 3]; 2];
        let leaves: [Leaf<[[u64; 3]; 2]>; 2] = [record_first_call, record_second_call];
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut recorded, &leaves);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 2 });
        assert_eq!(recorded[0], [33, 11, 22]);
        assert_eq!(recorded[1], [1 << 40, 22, u64::MAX - (1 << 40)]);
    }

    /// Answers the misalignment of a local the compiler placed at a 16-byte
    /// boundary of its frame, which is 16-byte aligned only when the stack
    /// pointer was at the call.
    fn stack_misalignment(_context: &mut (), _arguments: [u64; 3]) -> u64 {
        #[repr(align(16))]
        struct Aligned([u8; 16]);
        let local = Aligned([0; 16]);
        let address = std::ptr::from_ref(std::hint::black_box(&local.0)).addr();
        (address % 16) as u64
    }

    /// Wherever a frame ends, and so machine code's own stack pointer
    /// stands, a leaf call aligns the thread's.
    // spec: vm.machine.native-stack-room
    #[test]
    fn a_leaf_call_aligns_the_native_stack_wherever_the_frame_ends() {
        let mut machine = Machine::new();
        let bodies: Vec<_> = (1..5)
            .map(|extent| {
                machine.body(|macro_assembler| {
                    macro_assembler.set_frame_layout(FrameLayout::of_registers(extent));
                    macro_assembler.stand_at_extent();
                    macro_assembler.call_leaf(LeafIndex(0), [LeafArgument::Immediate(0); 3]);
                    let result = macro_assembler.roles().leaf_result;
                    macro_assembler.store_frame_register(0, result);
                    macro_assembler.exit(ExitKind::Reexecute, 0);
                })
            })
            .collect();
        for body in bodies {
            let mut frame = [u64::MAX; 8];
            let leaves: [Leaf<()>; 1] = [stack_misalignment];
            machine.run(body, &mut frame, 0, false, &mut (), &leaves);
            assert_eq!(frame[0], 0);
        }
    }

    #[test]
    fn a_value_in_the_free_callee_saved_register_survives_a_leaf_call() {
        // A free survivor (`r13` under x64, `x22` under AAPCS64) plays no
        // role, so a leaf call keeps it, as the register cache is to rely
        // on: the call saves the stack pointer in the block, not in a
        // register.
        let [survivor, ..] = Roles::free_survivors(Abi::host());
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.load_immediate_word(survivor, 0x1234_5678_9ABC);
            macro_assembler.call_leaf(LeafIndex(0), [LeafArgument::Immediate(0); 3]);
            macro_assembler.store_frame_register(0, survivor);
            macro_assembler.exit(ExitKind::Reexecute, 0);
        });
        let mut frame = [0u64; 8];
        let leaves: [Leaf<()>; 1] = [stack_misalignment];
        machine.run(body, &mut frame, 0, false, &mut (), &leaves);
        assert_eq!(frame[0], 0x1234_5678_9ABC);
    }

    #[test]
    fn a_poll_exits_only_when_a_safepoint_is_requested() {
        let [value] = scratch();
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.set_exit_at_every_poll(false);
            macro_assembler.poll(3);
            macro_assembler.load_immediate_word(value, 42);
            macro_assembler.store_frame_register(0, value);
            macro_assembler.exit(ExitKind::Reexecute, 4);
        });
        let mut frame = [0u64; 8];
        let (exit, _) = machine.run(body, &mut frame, 0, true, &mut (), &[]);
        assert_eq!(exit, MachineExit::Safepoint { program_counter: 3 });
        assert_eq!(frame[0], 0, "nothing after the poll ran");
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(exit, MachineExit::Reexecute { program_counter: 4 });
        assert_eq!(frame[0], 42);
    }

    #[test]
    fn a_poll_under_the_stress_mode_exit_loops_exits_whatever_is_requested() {
        let [value] = scratch();
        let mut machine = Machine::new();
        let body = machine.body(|macro_assembler| {
            macro_assembler.set_exit_at_every_poll(true);
            macro_assembler.poll(3);
            macro_assembler.load_immediate_word(value, 42);
            macro_assembler.store_frame_register(0, value);
            macro_assembler.exit(ExitKind::Reexecute, 4);
        });
        let mut frame = [0u64; 8];
        let (exit, _) = machine.run(body, &mut frame, 0, false, &mut (), &[]);
        assert_eq!(exit, MachineExit::Safepoint { program_counter: 3 });
        assert_eq!(frame[0], 0, "nothing after the poll ran");
    }

    /// What `branch_on_stretch_entry` finds: a compiled frame above, or the
    /// frame the stretch began at, entered at a push or by a call.
    const ABOVE: u64 = 1;
    const AT_PUSH: u64 = 2;
    const BY_CALL: u64 = 3;

    /// Emits the test and returns what it found.
    fn classify(macro_assembler: &mut MacroAssembler) {
        let roles = macro_assembler.roles();
        let assembler = macro_assembler.assembler();
        let (above, at_push, found) = (assembler.label(), assembler.label(), assembler.label());
        macro_assembler.branch_on_stretch_entry(roles.idiom_scratch, above, at_push);
        let assembler = macro_assembler.assembler();
        assembler.move_immediate(roles.leaf_result, BY_CALL);
        assembler.jump(found);
        assembler.bind(above);
        assembler.move_immediate(roles.leaf_result, ABOVE);
        assembler.jump(found);
        assembler.bind(at_push);
        assembler.move_immediate(roles.leaf_result, AT_PUSH);
        assembler.bind(found);
    }

    /// Emits a send's call of the body at `callee`, which takes `arguments`
    /// arguments, laid on the slots from register `slots` on.
    fn call_laid_at(macro_assembler: &mut MacroAssembler, callee: u64, slots: i32, arguments: u16) {
        let roles = macro_assembler.roles();
        let displacement = crate::jit::macro_assembler::register_displacement(slots);
        let assembler = macro_assembler.assembler();
        assembler.add_immediate(roles.frame, displacement);
        macro_assembler.stand_at_call(arguments);
        let assembler = macro_assembler.assembler();
        assembler.move_immediate(roles.idiom_scratch, callee);
        assembler.call_register(roles.idiom_scratch);
        assembler.add_immediate(roles.frame, -displacement);
        macro_assembler.stand_at_extent();
    }

    /// The address of a body a push enters, or with `called` one a call
    /// does, that only calls the body at `inner` and returns what it does.
    fn only_calls(machine: &mut Machine, inner: u64, called: bool) -> ns_memory::CodeOffset {
        machine.body(|macro_assembler| {
            if called {
                is_called(macro_assembler);
            } else {
                lays_its_frame(macro_assembler);
            }
            call_laid_at(macro_assembler, inner, fewest_slots(), ARGUMENTS);
            returns(macro_assembler);
        })
    }

    /// The fewest registers a callee's register 0 lies from its caller's: a
    /// send's slots lie past the header.
    fn fewest_slots() -> i32 {
        i32::from(crate::bytecode::HEADER_REGISTERS)
    }

    /// Where a test's entry frame lies: at the stack's outermost end, and
    /// where a block a closure stub shifted by one to three slots or a scope
    /// an exit rebuilt from an inlined one lies, past others' registers.
    const ENTRY_BASES: [u64; 5] = [0, 1, 2, 3, 29];

    /// The one test of which frame began the stretch tells an entry at a
    /// push, by a call and by a closure call apart, and each from a frame
    /// machine code pushed above it, by the frame alone: wherever the entry's
    /// frame lies.
    // spec: vm.machine.observers-after-exit
    #[test]
    fn the_frame_a_stretch_began_at_is_told_from_every_one_above() {
        let mut machine = machine();
        let called = machine.body(|macro_assembler| {
            is_called(macro_assembler);
            classify(macro_assembler);
            returns(macro_assembler);
        });
        let inner = machine.executable_address(called);
        // Entered at a push, past the prologue.
        let pushed = machine.body(|macro_assembler| {
            classify(macro_assembler);
            returns(macro_assembler);
        });
        let pushed_calls = only_calls(&mut machine, inner, false);
        let called_calls = only_calls(&mut machine, inner, true);
        let mut frame = [0u64; 64];
        for base in ENTRY_BASES {
            for (entered, body, found) in [
                (Entered::AtPush, pushed, AT_PUSH),
                (Entered::AtPush, pushed_calls, ABOVE),
                (Entered::ByCall, called, BY_CALL),
                (Entered::ByCall, called_calls, ABOVE),
                (Entered::ByClosureCall, called, BY_CALL),
                (Entered::ByClosureCall, called_calls, ABOVE),
            ] {
                let (exit, _) = machine.run_entered(entered, body, &mut frame, base, &mut (), &[]);
                assert_eq!(exit, MachineExit::Returned { value: found }, "at {base}");
            }
        }
    }

    /// The exit stub walks for a frame above the one the stretch began at,
    /// handing the walk the exiting frame's register 0 -- an inlined scope's
    /// exit its physical frame's --, materializes the callee alone that an
    /// interpreter's send or closure call began the stretch at, and nothing
    /// for the run loop's frame.
    // spec: vm.machine.observers-after-exit
    #[test]
    fn the_exit_stub_walks_for_a_frame_above_the_entry_s_alone() {
        /// Each call of a leaf: the walk's with its frame register, the
        /// innermost's materialization with 0.
        fn walk(recorded: &mut Vec<(&'static str, u64)>, arguments: [u64; 3]) -> u64 {
            recorded.push(("walk", arguments[0]));
            // No frame to materialize but the innermost.
            1
        }
        fn innermost(recorded: &mut Vec<(&'static str, u64)>, _: [u64; 3]) -> u64 {
            recorded.push(("innermost", 0));
            0
        }
        fn other(recorded: &mut Vec<(&'static str, u64)>, _: [u64; 3]) -> u64 {
            recorded.push(("other", 0));
            0
        }
        use crate::jit::leaves::Leaf as Named;
        let mut leaves: Vec<Leaf<Vec<(&'static str, u64)>>> =
            vec![other; Named::WalkExit as usize + 1];
        leaves[Named::WalkExit as usize] = walk;
        leaves[Named::MaterializeInnermost as usize] = innermost;

        let mut machine = machine();
        // In an inlined scope, its check's failure out of line.
        let in_a_scope = |macro_assembler: &mut MacroAssembler, out_of_line: bool| {
            macro_assembler.set_scope_offset(crate::bytecode::HEADER_REGISTERS);
            if out_of_line {
                let failed = macro_assembler.assembler().label();
                macro_assembler.assembler().jump(failed);
                macro_assembler.exit_at(failed, ExitKind::Reexecute, 7);
                macro_assembler.set_scope_offset(0);
                returns(macro_assembler);
            } else {
                macro_assembler.exit(ExitKind::Reexecute, 7);
            }
        };
        for out_of_line in [false, true] {
            let pushed = machine.body(|macro_assembler| in_a_scope(macro_assembler, out_of_line));
            let called = machine.body(|macro_assembler| {
                is_called(macro_assembler);
                in_a_scope(macro_assembler, out_of_line);
            });
            let inner = machine.executable_address(called);
            let pushed_calls = only_calls(&mut machine, inner, false);
            let called_calls = only_calls(&mut machine, inner, true);
            let mut frame = [0u64; 64];
            for base in ENTRY_BASES {
                for (entered, body, above) in [
                    (Entered::AtPush, pushed, false),
                    (Entered::AtPush, pushed_calls, true),
                    (Entered::ByCall, called, false),
                    (Entered::ByCall, called_calls, true),
                    (Entered::ByClosureCall, called, false),
                    (Entered::ByClosureCall, called_calls, true),
                ] {
                    let mut recorded = Vec::new();
                    let (exit, block) = machine.run_entered(
                        entered,
                        body,
                        &mut frame,
                        base,
                        &mut recorded,
                        &leaves,
                    );
                    assert_eq!(exit, MachineExit::Reexecute { program_counter: 7 });
                    let expected = match (above, entered) {
                        (true, _) => {
                            let register = base + u64::from(crate::bytecode::HEADER_REGISTERS);
                            let address = block[BlockWord::StackOrigin.index()] - 8 * register;
                            vec![("walk", address), ("innermost", 0)]
                        }
                        (false, Entered::AtPush) => Vec::new(),
                        (false, _) => vec![("innermost", 0)],
                    };
                    assert_eq!(recorded, expected, "at {base}, above {above}");
                }
            }
        }
    }

    /// A lean body's transfer into its twin (`closures::transfer_to_twin`,
    /// emitted as a release build does) writes a called frame's flags word
    /// and leaves the one the run loop's push wrote, whichever entry began
    /// the stretch and wherever its frame lies, machine code's stack pointer
    /// standing where the frame ends, as the twin has it.
    // spec: vm.machine.reify-only-in-twin
    #[test]
    fn a_transfer_writes_every_called_frame_s_flags() {
        use crate::bytecode::{CodeKind, CompiledCode, Instruction};
        use crate::jit::baseline::{BodyAssembler, BodyRole};
        use crate::jit::optimizing::snapshot::BodyFacts;

        const PUSHED: u64 = 0x5A;
        const NO_ARGUMENTS: u16 = 0;
        let roles = Roles::of_abi(Abi::host());
        // The frame of a body without arguments and registers of its own is
        // its header.
        let header = u32::from(crate::bytecode::HEADER_REGISTERS);
        let layout = FrameLayout::of_registers(header);
        let mut machine = Machine::new();
        machine.lay_frames(NO_ARGUMENTS, layout.extent);
        // Answers how far past the frame register its stack pointer stands,
        // the header's words but one, or where it stands on the thread's
        // stack the same number.
        let stands_at = u64::from(header - 1) * 8;
        let twin = machine.body(|macro_assembler| {
            let assembler = macro_assembler.assembler();
            if Abi::host().calls_push() {
                assembler.move_register(roles.leaf_result, roles.frame);
                assembler.subtract(roles.leaf_result, roles.stack_pointer);
            } else {
                assembler.move_immediate(roles.leaf_result, stands_at);
            }
            macro_assembler.restore_return_address(NO_ARGUMENTS);
            macro_assembler.assembler().return_();
        });
        let twin = machine.executable_address(twin);
        // A body nothing runs, its one register a number of its header.
        let code = CompiledCode::new(
            CodeKind::Method,
            vec![Instruction::Return { register: 0 }],
            0,
            1,
            0,
            Vec::new(),
            ns_syntax::Span::new(0, 0),
        );
        let mut transfer = |called: bool| {
            let mut macro_assembler = MacroAssembler::new(Abi::host());
            macro_assembler.set_frame_layout(layout);
            if called {
                macro_assembler.begin_frame(NO_ARGUMENTS, false, roles.idiom_scratch);
            }
            let mut body = BodyAssembler::for_optimized(
                macro_assembler,
                &BodyFacts::of_code(&code),
                crate::interpreter::FeedbackBase::NOT_ASSIGNED,
                BodyRole::Method,
                false,
            )
            .unwrap_or_else(|_| panic!("the body is small"));
            body.macro_assembler.set_frame_layout(layout);
            #[cfg(debug_assertions)]
            {
                body.transfers_as_released = true;
            }
            crate::jit::closures::transfer_to_twin(&mut body);
            let word = body.twin_transfers[0].word;
            let words = body.macro_assembler.body_words_label().expect("one word");
            let mut assembled = body.macro_assembler.finish().expect("assembled");
            let start = assembled.label_offsets[words.index()].expect("bound") as usize + word * 8;
            assembled.bytes[start..start + 8].copy_from_slice(&twin.to_le_bytes());
            machine.install(&assembled)
        };
        let (pushed, called) = (transfer(false), transfer(true));
        let inner = machine.executable_address(called);
        let mut calls = |called: bool| {
            machine.body(|macro_assembler| {
                macro_assembler.set_frame_layout(layout);
                if called {
                    macro_assembler.begin_frame(NO_ARGUMENTS, false, roles.idiom_scratch);
                }
                call_laid_at(macro_assembler, inner, fewest_slots(), NO_ARGUMENTS);
                macro_assembler.restore_return_address(NO_ARGUMENTS);
                macro_assembler.assembler().return_();
            })
        };
        let (pushed_calls, called_calls) = (calls(false), calls(true));
        let written = crate::heap::Heap::machine_flags_word(0);
        let divorce = crate::heap::Heap::machine_divorce(0);
        let (flags, reified) = (
            usize::from(divorce.flags_register),
            usize::from(divorce.reified_register),
        );
        let nil = i64::from(crate::heap::Heap::machine_layout().nil_word).cast_unsigned();
        let callee = usize::try_from(fewest_slots()).expect("few");
        for base in ENTRY_BASES {
            let base_index = usize::try_from(base).expect("few");
            for (entered, body, entry_s, above_s) in [
                (Entered::AtPush, pushed, PUSHED, PUSHED),
                (Entered::AtPush, pushed_calls, PUSHED, written),
                (Entered::ByCall, called, written, PUSHED),
                (Entered::ByCall, called_calls, PUSHED, written),
                (Entered::ByClosureCall, called, written, PUSHED),
                (Entered::ByClosureCall, called_calls, PUSHED, written),
            ] {
                let mut frame = [PUSHED; 64];
                // A lean frame is unreified, which a debug build checks.
                frame[base_index + reified] = nil;
                frame[base_index + callee + reified] = nil;
                let (exit, _) = machine.run_entered(entered, body, &mut frame, base, &mut (), &[]);
                assert_eq!(
                    exit,
                    MachineExit::Returned { value: stands_at },
                    "at {base}"
                );
                assert_eq!(frame[base_index + flags], entry_s, "the entry's, at {base}");
                let above = frame[base_index + callee + flags];
                assert_eq!(above, above_s, "above it, at {base}");
            }
        }
    }
}
