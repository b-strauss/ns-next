//! The code under test on AArch64: `sp` stays on the thread's stack, and
//! the frames on the own stack are addressed through `x19`. A routine
//! stores `x30` as its frame's return address and loads it before `ret`.
//! So a call into Rust switches nothing, and the own stack's words are
//! eight bytes apart, as on x64, where `sp` would need sixteen.
//!
//! `x18`, which Apple reserves, and `x29`, which has to name a frame
//! record of the thread's stack there
//! (https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms),
//! are left alone.

pub use ns_assembler::aarch64::Aarch64 as Machine;
use ns_assembler::aarch64::{
    SP, X0, X1, X2, X3, X4, X5, X6, X7, X8, X9, X10, X11, X12, X13, X14, X15, X19, X20, X21, X22,
    X23, X24, X25, X26, X27, X28, X29,
};

use super::*;

/// The general registers a C function keeps for its caller, but for the
/// frame pointer `x29`, which this code never writes
/// (https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst#general-purpose-registers).
const CALLEE_SAVED: &[Register] = &[X19, X20, X21, X22, X23, X24, X25, X26, X27, X28];

/// The registers a C function takes its first five arguments in.
const ARGUMENTS: [Register; 5] = [X0, X1, X2, X3, X4];

/// The register a C function answers in.
pub const ANSWER: Register = X0;

/// Points at the code's last word on the own stack.
const FRAME: Register = X19;

/// The block's address while the code runs: a register every call keeps.
pub const BLOCK: Register = X20;

/// Registers of the code's own that every call keeps.
pub const KEPT: [Register; 3] = [X21, X22, X23];

/// Registers no call keeps. `Code`'s operations clobber the first.
pub const SCRATCH: [Register; 2] = [X9, X10];

/// The registers a signal's test fills and compares: all but `FRAME`,
/// `BLOCK`, the first of `KEPT`, which holds an address there, the first of
/// `SCRATCH`, `x29` below, and `x16`, `x17`, `x18` and `x30`, which
/// `ns-assembler` takes in no operand.
pub const FILLED: &[Register] = &[
    X23, X22, X24, X25, X26, X27, X28, X0, X1, X2, X3, X4, X5, X6, X7, X8, X10, X11, X12, X13, X14,
    X15,
];

/// The registers it compares without having written them: Apple lets no
/// code put anything but a frame record's address into `x29`.
pub const KEPT_BY_HOST: &[Register] = &[X29];

/// A word of the own stack.
const WORD_BYTES: i32 = 8;

// `ns-assembler` keeps `x30` out of every operand, so the three
// instructions that name it on the own stack are written out here, each as
// the four little-endian bytes of its word.

/// `str x30, [x19]`, `STR Xt, [Xn|SP, #pimm]` (immediate, unsigned offset,
/// 64-bit), `0xF9000000`, with `Rn` 19 at bit 5 and `Rt` 30 at bit 0.
///
/// <https://support.arm.com/documentation/ddi0602/latest/Base-Instructions/STR--immediate---Store-register--immediate-->
const STORE_RETURN_ADDRESS: &[u8] = &0xF900_027E_u32.to_le_bytes();

/// `ldr x30, [x19]`, `LDR Xt, [Xn|SP, #pimm]` (immediate, unsigned offset,
/// 64-bit), `0xF9400000`, with the same two registers.
///
/// <https://support.arm.com/documentation/ddi0602/latest/Base-Instructions/LDR--immediate---Load-register--immediate-->
const LOAD_RETURN_ADDRESS: &[u8] = &0xF940_027E_u32.to_le_bytes();

/// `ret`, to the address in `x30`. `Assembler::return_` pops `x30` from
/// `sp` first.
///
/// <https://support.arm.com/documentation/ddi0602/latest/Base-Instructions/RET--Return-from-subroutine->
const RETURN: &[u8] = &0xD65F_03C0_u32.to_le_bytes();

/// The word `FRAME` points at.
const TOP_WORD: Memory = Memory {
    base: FRAME,
    displacement: 0,
};

impl Code {
    /// The entry: saves the registers of its caller and points `FRAME` into
    /// the own stack. On the thread's stack the code pushes through `sp`,
    /// as ns-next's machine code does today.
    pub fn enter(&mut self) {
        self.assembler.enter_called();
        for register in CALLEE_SAVED {
            self.assembler.push(*register);
        }
        self.assembler.move_register(BLOCK, ARGUMENTS[0]);
        self.store(word::THREAD_STACK_POINTER, SP);
        if self.stack != Stack::Thread {
            self.load(FRAME, word::OWN_TOP);
        }
    }

    /// The register that points at the code's last word on its stack.
    pub fn stack_pointer(&self) -> Register {
        match self.stack {
            Stack::Thread => SP,
            Stack::Own => FRAME,
        }
    }

    pub fn push(&mut self, source: Register) {
        if self.stack == Stack::Thread {
            self.assembler.push(source);
            return;
        }
        self.assembler.add_immediate(FRAME, -WORD_BYTES);
        self.assembler.store(Width::Word64, TOP_WORD, source);
    }

    pub fn pop(&mut self, target: Register) {
        if self.stack == Stack::Thread {
            self.assembler.pop(target);
            return;
        }
        self.assembler.load(Width::Word64, target, TOP_WORD);
        self.assembler.add_immediate(FRAME, WORD_BYTES);
    }

    /// Begins a routine: stores its return address, which the call left in
    /// `x30`, on top of the code's stack.
    pub fn enter_routine(&mut self) {
        if self.stack == Stack::Thread {
            self.assembler.enter_called();
            return;
        }
        self.assembler.add_immediate(FRAME, -WORD_BYTES);
        self.raw(STORE_RETURN_ADDRESS);
    }

    /// Returns to the address on top of the code's stack, taking it off.
    pub fn return_from_routine(&mut self) {
        if self.stack == Stack::Thread {
            self.assembler.return_();
            return;
        }
        self.raw(LOAD_RETURN_ADDRESS);
        self.assembler.add_immediate(FRAME, WORD_BYTES);
        self.raw(RETURN);
    }

    /// `ANSWER :=` what leaf `index` answers to `first`, 0 and `third`.
    /// Both are in registers a call keeps. `sp` is on the thread's stack
    /// and aligned whichever stack the code's frames are on.
    pub fn call_leaf(&mut self, index: u64, first: Register, third: Register) {
        let stack_pointer = self.stack_pointer();
        self.store(word::OWN_STACK_POINTER, stack_pointer);
        self.assembler.move_register(ARGUMENTS[0], BLOCK);
        self.assembler.move_immediate(ARGUMENTS[1], index);
        self.assembler.move_register(ARGUMENTS[2], first);
        self.assembler.move_immediate(ARGUMENTS[3], 0);
        self.assembler.move_register(ARGUMENTS[4], third);
        self.load(SCRATCH[0], word::SHIM);
        self.assembler.call_register(SCRATCH[0]);
    }

    /// Goes back to where `sp` was at the entry and answers `ANSWER`.
    pub fn leave(&mut self) {
        self.load(SP, word::THREAD_STACK_POINTER);
        for register in CALLEE_SAVED.iter().rev() {
            self.assembler.pop(*register);
        }
        self.assembler.return_();
    }
}
