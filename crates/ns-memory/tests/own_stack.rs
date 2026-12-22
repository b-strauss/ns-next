//! Machine code that runs on a stack of its own and switches to the
//! thread's stack for every call into Rust: what an operating system makes
//! of a stack pointer outside the thread's stack
//! (docs/design/execution.md, "Standing optimized frames", decision 3 and
//! "Conditions"). ns-next's own machine code runs on the thread's stack;
//! these tests hold what a stack of its own may rely on.
//!
//! On Windows most tests run twice: with the thread's stack limits in its
//! thread environment block (TEB) left at the thread's stack, and with the
//! limits naming the own stack while the code runs on it, as a fiber's do.

#![cfg(target_arch = "x86_64")]

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::time::Duration;

use ns_assembler::x64::{
    R8, R10, R11, R12, R13, R14, R15, RAX, RBP, RBX, RCX, RDI, RDX, RSI, RSP, X64,
};
use ns_assembler::{Assembler, Condition, Label, Memory, Register, Width};
use ns_memory::native_stack::lowest_usable_address;
use ns_memory::{CodeOffset, CodeWriter, CodeZone, EntryBlock, Leaf, Reservation};

#[cfg(windows)]
#[path = "own_stack/windows.rs"]
mod windows;

/// The words of the entry block the code under test uses. The stack
/// pointer of a leaf call is not stored in the block's own word for it,
/// `LEAF_STACK_POINTER_WORD`: `native_stack::machine_word` takes that word
/// for an address on the thread's stack.
mod word {
    /// The shim's address, which `CodeZone::enter` writes.
    pub const SHIM: usize = 1;
    /// Where the code's own stack begins, its highest address: written by
    /// the test, read at the entry.
    pub const OWN_TOP: usize = 4;
    /// The code's stack pointer while a leaf runs.
    pub const OWN_STACK_POINTER: usize = 5;
    /// The thread's stack pointer the entry was called with, its saved
    /// registers pushed.
    pub const THREAD_STACK_POINTER: usize = 6;
    /// The thread's stack pointer at a leaf call: the one above, aligned,
    /// below it the frame of the call's stack arguments.
    pub const LEAF_FRAME: usize = 7;
    /// The own stack's lowest committed address, for the TEB's limits.
    pub const OWN_LOW: usize = 8;
    /// The own stack's end, for the TEB's limits.
    pub const OWN_HIGH: usize = 9;
    /// The thread's `StackBase` and `StackLimit`, kept while the TEB names
    /// the own stack.
    #[cfg(windows)]
    pub const THREAD_STACK_BASE: usize = 10;
    #[cfg(windows)]
    pub const THREAD_STACK_LIMIT: usize = 11;
    /// The word the code pushes on its stack and answers.
    pub const PUSHED: usize = 12;
    /// What a test hands its code or takes from it besides.
    pub const EXTRA: usize = 13;
}

/// A word no address and no small number is.
const PUSHED_WORD: u64 = 0x5EED_0F0A_57AC_C0DE;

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

/// The stack the code runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stack {
    /// The thread's, as ns-next's machine code runs today.
    Thread,
    /// The own one, the TEB's limits left naming the thread's.
    Own,
    /// The own one, the TEB's limits naming it while the code runs.
    #[cfg(windows)]
    OwnWithLimits,
}

impl Stack {
    /// The ways to run on an own stack.
    #[cfg(windows)]
    const OWN: &[Stack] = &[Stack::Own, Stack::OwnWithLimits];
    #[cfg(not(windows))]
    const OWN: &[Stack] = &[Stack::Own];

    /// The own stack's ways and the thread's stack beside them.
    #[cfg(windows)]
    const ALL: &[Stack] = &[Stack::Thread, Stack::Own, Stack::OwnWithLimits];
    #[cfg(not(windows))]
    const ALL: &[Stack] = &[Stack::Thread, Stack::Own];

    /// The variant a child's case names, spelled as `Debug` writes it.
    fn named(name: &str) -> Stack {
        *Stack::ALL
            .iter()
            .find(|stack| format!("{stack:?}") == name)
            .expect("a case names its stack")
    }
}

/// The code under test while it is written: a complete C function that
/// `CodeZone::enter` enters with the block's address.
struct Code {
    assembler: Assembler<X64>,
    stack: Stack,
    /// Instructions `ns-assembler` has no operation for, by the label they
    /// stand at.
    raw: Vec<(Label, &'static [u8])>,
}

/// The block's address while the code runs: a register every call keeps.
const BLOCK: Register = R12;

/// The block's word `index`.
fn block_word(index: usize) -> Memory {
    Memory {
        base: BLOCK,
        displacement: i32::try_from(index * 8).expect("a block word"),
    }
}

impl Code {
    /// The entry: saves the registers of its caller and the thread's stack
    /// pointer, and goes to the code's stack.
    fn entered(stack: Stack) -> Code {
        let mut code = Code {
            assembler: Assembler::new(),
            stack,
            raw: Vec::new(),
        };
        code.assembler.enter_called();
        for register in CALLEE_SAVED {
            code.assembler.push(*register);
        }
        code.assembler.move_register(BLOCK, ARGUMENTS[0]);
        code.store(word::THREAD_STACK_POINTER, RSP);
        code.assembler.move_register(R11, RSP);
        code.assembler.and_immediate(R11, -16);
        code.assembler.add_immediate(R11, -LEAF_FRAME_BYTES);
        code.store(word::LEAF_FRAME, R11);
        #[cfg(windows)]
        if stack == Stack::OwnWithLimits {
            code.raw(windows::LOAD_R11_FROM_STACK_BASE);
            code.store(word::THREAD_STACK_BASE, R11);
            code.raw(windows::LOAD_R11_FROM_STACK_LIMIT);
            code.store(word::THREAD_STACK_LIMIT, R11);
        }
        if stack != Stack::Thread {
            code.load(RSP, word::OWN_TOP);
            code.name_own_limits();
        }
        code
    }

    fn load(&mut self, target: Register, index: usize) {
        self.assembler
            .load(Width::Word64, target, block_word(index));
    }

    fn store(&mut self, index: usize, source: Register) {
        self.assembler
            .store(Width::Word64, block_word(index), source);
    }

    /// `bytes` in the code's line: `finish` writes them over the zeros the
    /// assembler lays out here.
    #[cfg(windows)]
    fn raw(&mut self, bytes: &'static [u8]) {
        let label = self.assembler.label();
        self.assembler.bind(label);
        self.assembler
            .zeroed_data(u32::try_from(bytes.len()).expect("an instruction"));
        self.raw.push((label, bytes));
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

    /// Pushes the block's word `PUSHED`. Clobbers `r11`.
    fn push_word(&mut self) {
        self.load(R11, word::PUSHED);
        self.assembler.push(R11);
    }

    /// `rax :=` what leaf `index` answers to `first`, 0 and `third`, called
    /// on the thread's stack. Both are in registers a call keeps.
    ///
    /// On the thread's stack it saves and realigns the stack pointer as
    /// `MacroAssembler::call_leaf` does; on the own one it loads the
    /// thread's, which the entry aligned.
    fn call_leaf(&mut self, index: u64, first: Register, third: Register) {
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

    /// Goes back to the thread's stack and answers `rax`.
    fn leave(&mut self) {
        self.name_thread_limits();
        self.load(RSP, word::THREAD_STACK_POINTER);
        for register in CALLEE_SAVED.iter().rev() {
            self.assembler.pop(*register);
        }
        self.assembler.return_();
    }

    /// The code in a zone of its own, ready to enter.
    fn finish(self) -> Program {
        let assembled = self.assembler.finish().expect("short code lays out");
        let mut bytes = assembled.bytes;
        for (label, instruction) in self.raw {
            let start = assembled.label_offsets[label.index()].expect("bound") as usize;
            bytes[start..start + instruction.len()].copy_from_slice(instruction);
        }
        let mut writer = CodeZone::reserve(1 << 16).expect("a zone");
        writer.write(CodeOffset(0), &bytes).expect("written");
        Program {
            writer,
            label_offsets: assembled.label_offsets,
        }
    }
}

/// Finished code and the zone it lies in.
struct Program {
    writer: CodeWriter,
    #[cfg_attr(
        not(windows),
        allow(
            dead_code,
            reason = "only the fault tests, Windows' own, ask for a label"
        )
    )]
    label_offsets: Vec<Option<u32>>,
}

impl Program {
    fn enter<C>(&self, block: &EntryBlock, context: &mut C, leaves: &[Leaf<C>]) -> u64 {
        self.writer
            .zone()
            .enter(CodeOffset(0), block, context, leaves)
    }
}

/// Code that pushes a word, calls leaf 0 with it and with the stack
/// pointer, and answers the word it pops.
fn code_calling_a_leaf(stack: Stack) -> Program {
    let mut code = Code::entered(stack);
    code.push_word();
    code.load(RBX, word::PUSHED);
    code.assembler.move_register(R13, RSP);
    code.call_leaf(0, RBX, R13);
    code.assembler.pop(RAX);
    code.leave();
    code.finish()
}

/// A stack for machine code: a reservation whose lowest part stays
/// uncommitted, so that a push past the stack's end faults there and
/// never reaches a neighbour's memory.
struct OwnStack {
    reservation: Reservation,
}

impl OwnStack {
    const BYTES: usize = 1 << 20;
    const UNCOMMITTED: usize = 1 << 16;
    /// The bytes above the first push, which are zero: a walk of the stack
    /// that reads past the outermost frame reads them.
    const ABOVE_TOP: usize = 64;

    fn new() -> OwnStack {
        let mut reservation = Reservation::reserve(Self::BYTES).expect("a reservation");
        let size = reservation.size();
        reservation
            .commit(Self::UNCOMMITTED..size)
            .expect("committed");
        OwnStack { reservation }
    }

    /// The lowest committed address.
    fn low(&self) -> u64 {
        (self.reservation.base_address() + Self::UNCOMMITTED) as u64
    }

    /// The end of the reservation.
    fn high(&self) -> u64 {
        (self.reservation.base_address() + self.reservation.size()) as u64
    }

    fn contains(&self, address: u64) -> bool {
        (self.low()..self.high()).contains(&address)
    }

    /// A block for code that begins at the stack's top.
    fn block(&self) -> EntryBlock {
        self.block_from(self.high() - Self::ABOVE_TOP as u64, PUSHED_WORD)
    }

    /// A block for code that begins at `top` and pushes `pushed`.
    fn block_from(&self, top: u64, pushed: u64) -> EntryBlock {
        let block = EntryBlock::new();
        block.set(word::OWN_TOP, top);
        block.set(word::OWN_LOW, self.low());
        block.set(word::OWN_HIGH, self.high());
        block.set(word::PUSHED, pushed);
        block
    }
}

/// The address of `value`, a local of a live frame.
fn address_of<T>(value: &T) -> u64 {
    std::ptr::from_ref(std::hint::black_box(value)).addr() as u64
}

/// The environment variable that names a child's case.
const CASE: &str = "NS_NEXT_OWN_STACK_CASE";

/// How long a child may take.
const CHILD_TIME: Duration = Duration::from_secs(30);

/// The case this process is the child for, `None` in a test's own process.
/// A child shows no crash dialog.
fn child_case() -> Option<String> {
    let case = std::env::var(CASE).ok()?;
    #[cfg(windows)]
    windows::show_no_error_dialog();
    Some(case)
}

/// The arguments that make this test binary run `test` alone.
fn arguments_of(test: &str) -> [&str; 4] {
    ["--exact", test, "--nocapture", "--test-threads=1"]
}

/// `test` run again in a process of its own as `case`: how it ended and
/// what it wrote to standard error. A child that takes longer than
/// `CHILD_TIME` is ended and fails the test.
fn run_child(test: &str, case: &str) -> (ExitStatus, String) {
    let mut child = Command::new(std::env::current_exe().expect("the test binary"))
        .args(arguments_of(test))
        .env(CASE, case)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("a child");
    // The pipe ends when the child does, which is waited on with a limit,
    // as the child itself cannot be.
    let mut errors = child.stderr.take().expect("piped");
    let (sender, receiver) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        errors.read_to_end(&mut text).expect("read");
        // The receiver is gone when the child took too long.
        let _ = sender.send(());
        String::from_utf8_lossy(&text).into_owned()
    });
    let ended = receiver.recv_timeout(CHILD_TIME);
    if ended.is_err() {
        child.kill().expect("our own child");
    }
    let status = child.wait().expect("our own child");
    let text = reader.join().expect("the reader");
    assert!(ended.is_ok(), "{test}, {case}: still ran after 30 s");
    (status, text)
}

/// What the leaf of `code_calling_a_leaf` saw.
#[derive(Default)]
struct Seen {
    arguments: [u64; 3],
    local: u64,
    lowest_usable: u64,
}

/// Calls a leaf from code on `stack` and checks where each of them ran.
fn call_a_leaf(stack: Stack) {
    fn leaf(seen: &mut Seen, arguments: [u64; 3]) -> u64 {
        let local = 0u8;
        seen.arguments = arguments;
        seen.local = address_of(&local);
        seen.lowest_usable = lowest_usable_address().expect("known") as u64;
        0
    }
    let own = OwnStack::new();
    let program = code_calling_a_leaf(stack);
    let mut seen = Seen::default();
    let block = own.block();
    let marker = 0u8;
    assert_eq!(program.enter(&block, &mut seen, &[leaf]), PUSHED_WORD);
    assert_eq!(seen.arguments[0], PUSHED_WORD, "{stack:?}");
    assert_eq!(
        own.contains(seen.arguments[2]),
        stack != Stack::Thread,
        "{stack:?}: the code's stack pointer"
    );
    assert_eq!(seen.arguments[2], block.get(word::OWN_STACK_POINTER));
    assert!(
        seen.lowest_usable <= seen.local && seen.local < address_of(&marker),
        "{stack:?}: the leaf's frame lies below this one on the thread's stack"
    );
    #[cfg(windows)]
    {
        let limits = windows::thread_stack();
        assert!(limits.contains(&seen.local), "{stack:?}");
        assert_eq!(
            windows::stack_limits_in_the_teb().end,
            limits.end,
            "{stack:?}: the entry put the thread's limits back"
        );
    }
}

#[test]
fn code_on_its_own_stack_calls_rust_on_the_thread_s() {
    for stack in Stack::OWN {
        call_a_leaf(*stack);
    }
}

/// On Windows the thread's stack grows by a guard page that the frame of a
/// large function has to touch page by page, which its stack probe does by
/// the TEB's limit (`__chkstk`).
#[test]
fn a_leaf_uses_a_deep_thread_stack() {
    const DEEP: usize = 4 << 20;
    #[inline(never)]
    fn leaf(_: &mut (), arguments: [u64; 3]) -> u64 {
        let mut locals = [0u8; DEEP];
        for byte in std::hint::black_box(&mut locals).iter_mut().step_by(4096) {
            *byte = 1;
        }
        let touched: usize = std::hint::black_box(&locals)
            .iter()
            .map(|byte| usize::from(*byte))
            .sum();
        assert_eq!(touched, DEEP / 4096);
        arguments[0]
    }
    for stack in Stack::OWN {
        let answer = std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                let own = OwnStack::new();
                code_calling_a_leaf(*stack).enter(&own.block(), &mut (), &[leaf])
            })
            .expect("a thread")
            .join()
            .expect("joined");
        assert_eq!(answer, PUSHED_WORD, "{stack:?}");
    }
}

/// A leaf that panics and catches it.
fn panicking_and_catching(caught: &mut u64, _: [u64; 3]) -> u64 {
    let panic = std::panic::catch_unwind(|| panic!("a panic inside a leaf"));
    *caught += u64::from(panic.is_err());
    0
}

/// Calls a leaf that catches its panic from code on `stack`.
fn catch_a_panic(stack: Stack) {
    let own = OwnStack::new();
    let mut caught = 0;
    let answer =
        code_calling_a_leaf(stack).enter(&own.block(), &mut caught, &[panicking_and_catching]);
    assert_eq!((answer, caught), (PUSHED_WORD, 1), "{stack:?}");
}

#[test]
fn a_panic_caught_inside_a_leaf_goes_on() {
    for stack in Stack::OWN {
        catch_a_panic(*stack);
    }
}

#[test]
fn a_panic_that_leaves_a_leaf_aborts() {
    fn leaf(_: &mut (), _: [u64; 3]) -> u64 {
        panic!("a panic that leaves its leaf")
    }
    if let Some(case) = child_case() {
        let own = OwnStack::new();
        code_calling_a_leaf(Stack::named(&case)).enter(&own.block(), &mut (), &[leaf]);
        return;
    }
    let ended =
        |stack: &Stack| run_child("a_panic_that_leaves_a_leaf_aborts", &format!("{stack:?}"));
    let (on_the_thread_s, _) = ended(&Stack::Thread);
    assert!(!on_the_thread_s.success());
    for stack in Stack::OWN {
        let (status, errors) = ended(stack);
        assert_eq!(status, on_the_thread_s, "{stack:?}");
        assert!(
            errors.contains("a panic that leaves its leaf") && errors.contains("cannot unwind"),
            "{stack:?}: {errors}"
        );
    }
}

/// Entries nested in one another, each from a leaf of the one before.
struct Nested {
    program: Rc<Program>,
    own: OwnStack,
    /// The blocks of the running entries, the innermost last.
    blocks: Vec<EntryBlock>,
    /// What each entry answered, the innermost first.
    answers: Vec<u64>,
    /// The stack pointers the code called its leaves at, the outermost
    /// first.
    stack_pointers: Vec<u64>,
}

impl Nested {
    const DEPTH: usize = 8;

    fn new(stack: Stack) -> Nested {
        Nested {
            program: Rc::new(code_calling_a_leaf(stack)),
            own: OwnStack::new(),
            blocks: Vec::new(),
            answers: Vec::new(),
            stack_pointers: Vec::new(),
        }
    }

    /// Enters the code with a block of its own, its frames from `top` down.
    fn enter_from(&mut self, top: u64) {
        let pushed = PUSHED_WORD + self.blocks.len() as u64;
        let block = self.own.block_from(top, pushed);
        self.blocks.push(block.clone());
        let program = Rc::clone(&self.program);
        let answer = program.enter(&block, self, &[Nested::leaf]);
        self.blocks.pop();
        self.answers.push(answer);
    }

    /// What C does when it calls Newspeak back: enters the code again, its
    /// frames below those of the entry that called this leaf.
    fn leaf(&mut self, arguments: [u64; 3]) -> u64 {
        self.stack_pointers.push(arguments[2]);
        if self.blocks.len() < Nested::DEPTH {
            self.enter_from(arguments[2]);
        }
        0
    }
}

/// Enters code on `stack` from its leaves, `Nested::DEPTH` deep.
fn enter_again(stack: Stack) {
    let mut nested = Nested::new(stack);
    nested.enter_from(nested.own.high() - OwnStack::ABOVE_TOP as u64);
    let expected: Vec<u64> = (0..Nested::DEPTH as u64)
        .rev()
        .map(|depth| PUSHED_WORD + depth)
        .collect();
    assert_eq!(nested.answers, expected, "{stack:?}");
    assert!(
        nested
            .stack_pointers
            .is_sorted_by(|outer, inner| outer > inner),
        "{stack:?}: each entry's frames lie below the one before"
    );
    assert!(
        nested
            .stack_pointers
            .iter()
            .all(|address| nested.own.contains(*address) == (stack != Stack::Thread)),
        "{stack:?}"
    );
}

#[test]
fn a_leaf_enters_code_again() {
    for stack in Stack::OWN {
        enter_again(*stack);
    }
}

/// Code that calls a routine which writes another return address over its
/// own and returns: it answers `REWRITTEN` when the processor took the new
/// address and `NOT_REWRITTEN` when it went back to the call.
fn code_rewriting_a_return_address(stack: Stack) -> Program {
    let mut code = Code::entered(stack);
    let routine = code.assembler.label();
    let new_place = code.assembler.label();
    let end = code.assembler.label();
    code.push_word();
    code.assembler.load_label_address(RAX, routine, 0);
    code.assembler.call_register(RAX);
    code.assembler.move_immediate(RAX, NOT_REWRITTEN);
    code.assembler.jump(end);
    code.assembler.bind(new_place);
    code.assembler.move_immediate(RAX, REWRITTEN);
    code.assembler.bind(end);
    code.assembler.pop(R11);
    code.leave();
    code.assembler.bind(routine);
    code.assembler.load_label_address(R10, new_place, 0);
    code.assembler.store(
        Width::Word64,
        Memory {
            base: RSP,
            displacement: 0,
        },
        R10,
    );
    code.assembler.return_();
    code.finish()
}

const NOT_REWRITTEN: u64 = 1;
const REWRITTEN: u64 = 2;

fn rewrite_a_return_address(stack: Stack) -> u64 {
    let own = OwnStack::new();
    code_rewriting_a_return_address(stack).enter(&own.block(), &mut (), &[])
}

/// Without the hardware's shadow stack (CET), which the test prints on
/// Windows and `windows::the_shadow_stack_...` turns on.
#[test]
fn a_rewritten_return_address_is_taken() {
    #[cfg(windows)]
    println!("the shadow stack's policy: {:?}", windows::shadow_stack());
    for stack in Stack::ALL {
        assert_eq!(rewrite_a_return_address(*stack), REWRITTEN, "{stack:?}");
    }
}

/// What a leaf call costs on each stack: a measurement, for a release build
/// on a quiet machine, its process pinned to one kind of core.
#[test]
#[ignore = "a measurement of 100,000,000 calls a round"]
fn the_switch_s_cost() {
    const CALLS: u64 = 100_000_000;
    const ROUNDS: usize = 5;
    fn leaf(_: &mut (), arguments: [u64; 3]) -> u64 {
        arguments[0]
    }
    let programs: Vec<(Stack, Program)> = Stack::ALL
        .iter()
        .map(|stack| {
            let mut code = Code::entered(*stack);
            code.load(RBX, word::EXTRA);
            let head = code.assembler.label();
            code.assembler.bind(head);
            code.call_leaf(0, RBX, RBX);
            code.assembler.add_immediate(RBX, -1);
            code.assembler.compare_immediate(RBX, 0);
            code.assembler.jump_if(Condition::NotEqual, head);
            code.leave();
            (*stack, code.finish())
        })
        .collect();
    let own = OwnStack::new();
    let block = own.block();
    block.set(word::EXTRA, CALLS);
    for round in 1..=ROUNDS {
        for (stack, program) in &programs {
            let start = std::time::Instant::now();
            let answer = program.enter(&block, &mut (), &[leaf]);
            let time = start.elapsed();
            assert_eq!(answer, 1, "the last call's argument");
            println!(
                "round {round}, {stack:?}: {:.3} ns a call",
                time.as_secs_f64() * 1e9 / CALLS as f64
            );
        }
    }
}
