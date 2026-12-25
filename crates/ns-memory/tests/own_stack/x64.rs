//! The code under test on x64: the processor's stack pointer moves onto the
//! own stack, and every call into Rust loads the thread's.

pub use ns_assembler::x64::X64 as Machine;
use ns_assembler::x64::{R8, R10, R11, R12, R13, R14, R15, RAX, RBP, RBX, RCX, RDI, RDX, RSI, RSP};

use super::*;

/// The registers a C function keeps for its caller.
#[cfg(windows)]
const CALLEE_SAVED: &[Register] = &[RBX, RBP, RDI, RSI, R12, R13, R14, R15];
#[cfg(not(windows))]
const CALLEE_SAVED: &[Register] = &[RBX, RBP, R12, R13, R14, R15];

/// The registers a C function takes its first four arguments in.
#[cfg(windows)]
const ARGUMENTS: [Register; 4] = [RCX, RDX, R8, ns_assembler::x64::R9];
#[cfg(not(windows))]
const ARGUMENTS: [Register; 4] = [RDI, RSI, RDX, RCX];

/// The register a C function answers in.
pub const ANSWER: Register = RAX;

/// The block's address while the code runs: a register every call keeps.
pub const BLOCK: Register = R12;

/// Registers of the code's own that every call keeps.
pub const KEPT: [Register; 3] = [RBX, R13, R14];

/// Registers no call keeps. `Code`'s operations clobber the first.
pub const SCRATCH: [Register; 2] = [R11, R10];

/// The registers a signal's test fills and compares: all but `rsp`,
/// `BLOCK`, the first of `KEPT`, which holds an address there, and the
/// first of `SCRATCH`.
#[cfg(unix)]
pub const FILLED: &[Register] = &[
    R14,
    R13,
    R15,
    RBP,
    RAX,
    RCX,
    RDX,
    RSI,
    RDI,
    R8,
    ns_assembler::x64::R9,
    R10,
];

/// The registers it compares without having written them: none.
#[cfg(unix)]
pub const KEPT_BY_HOST: &[Register] = &[];

/// The bytes a leaf call reserves below the aligned stack pointer: on
/// Windows the 32 bytes of shadow space and the fifth argument, rounded up
/// to the alignment; nothing where all five arguments are in registers.
#[cfg(windows)]
const LEAF_FRAME_BYTES: i32 = 48;
#[cfg(not(windows))]
const LEAF_FRAME_BYTES: i32 = 0;

/// Where the fifth argument lies above the shadow space.
#[cfg(windows)]
const FIFTH_ARGUMENT: i32 = 32;

/// The word on top of the code's stack.
const TOP_WORD: Memory = Memory {
    base: RSP,
    displacement: 0,
};

impl Code {
    /// The entry: saves the registers of its caller and the thread's stack
    /// pointer, and goes to the code's stack.
    pub fn enter(&mut self) {
        for register in CALLEE_SAVED {
            self.assembler.push(*register);
        }
        self.assembler.move_register(BLOCK, ARGUMENTS[0]);
        self.store(word::THREAD_STACK_POINTER, RSP);
        self.assembler.move_register(R11, RSP);
        self.assembler.and_immediate(R11, -16);
        self.assembler.add_immediate(R11, -LEAF_FRAME_BYTES);
        self.store(word::LEAF_FRAME, R11);
        #[cfg(windows)]
        if self.stack == Stack::OwnWithLimits {
            self.raw(windows::LOAD_R11_FROM_STACK_BASE);
            self.store(word::THREAD_STACK_BASE, R11);
            self.raw(windows::LOAD_R11_FROM_STACK_LIMIT);
            self.store(word::THREAD_STACK_LIMIT, R11);
        }
        if self.stack != Stack::Thread {
            self.load(RSP, word::OWN_TOP);
            self.name_own_limits();
        }
    }

    /// The TEB's limits := the own stack's. Clobbers `r11`.
    fn name_own_limits(&mut self) {
        #[cfg(windows)]
        self.name_limits(word::OWN_HIGH, word::OWN_LOW);
    }

    /// The TEB's limits := the thread's stack's. Clobbers `r11`.
    fn name_thread_limits(&mut self) {
        #[cfg(windows)]
        self.name_limits(word::THREAD_STACK_BASE, word::THREAD_STACK_LIMIT);
    }

    #[cfg(windows)]
    fn name_limits(&mut self, base: usize, limit: usize) {
        if self.stack == Stack::OwnWithLimits {
            self.load(R11, base);
            self.raw(windows::STORE_R11_INTO_STACK_BASE);
            self.load(R11, limit);
            self.raw(windows::STORE_R11_INTO_STACK_LIMIT);
        }
    }

    /// The register that points at the code's last word on its stack.
    pub fn stack_pointer(&self) -> Register {
        RSP
    }

    pub fn push(&mut self, source: Register) {
        self.assembler.push(source);
    }

    pub fn pop(&mut self, target: Register) {
        self.assembler.pop(target);
    }

    /// Begins a routine: its return address is on top of the code's stack,
    /// where `call` wrote it.
    pub fn enter_routine(&mut self) {
        self.assembler.enter_called(TOP_WORD);
    }

    /// Returns to the address on top of the code's stack, taking it off.
    pub fn return_from_routine(&mut self) {
        self.assembler.return_();
    }

    /// `ANSWER :=` what leaf `index` answers to `first`, 0 and `third`,
    /// called on the thread's stack. Both are in registers a call keeps.
    ///
    /// On the thread's stack it saves and realigns the stack pointer as
    /// `MacroAssembler::call_leaf` does; on the own one it loads the
    /// thread's, which the entry aligned.
    pub fn call_leaf(&mut self, index: u64, first: Register, third: Register) {
        self.store(word::OWN_STACK_POINTER, RSP);
        if self.stack == Stack::Thread {
            self.assembler.and_immediate(RSP, -16);
            self.assembler.add_stack(-LEAF_FRAME_BYTES);
        } else {
            self.name_thread_limits();
            self.load(RSP, word::LEAF_FRAME);
        }
        self.assembler.move_register(ARGUMENTS[0], BLOCK);
        self.assembler.move_immediate(ARGUMENTS[1], index);
        self.assembler.move_register(ARGUMENTS[2], first);
        self.assembler.move_immediate(ARGUMENTS[3], 0);
        #[cfg(windows)]
        self.assembler.store(
            Width::Word64,
            Memory {
                base: RSP,
                displacement: FIFTH_ARGUMENT,
            },
            third,
        );
        #[cfg(not(windows))]
        self.assembler.move_register(R8, third);
        self.load(RAX, word::SHIM);
        self.assembler.call_register(RAX);
        self.load(RSP, word::OWN_STACK_POINTER);
        self.name_own_limits();
    }

    /// Goes back to the thread's stack and answers `ANSWER`.
    pub fn leave(&mut self) {
        self.name_thread_limits();
        self.load(RSP, word::THREAD_STACK_POINTER);
        for register in CALLEE_SAVED.iter().rev() {
            self.assembler.pop(*register);
        }
        self.assembler.return_();
    }
}
