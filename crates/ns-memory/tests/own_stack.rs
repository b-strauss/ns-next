//! Machine code whose frames lie on a stack of its own while every call
//! into Rust runs on the thread's: what a processor and an operating system
//! make of it
//! (docs/design/execution.md, "Standing optimized frames", decision 3 and
//! "Conditions"). ns-next's own machine code runs on the thread's stack;
//! these tests hold what a stack of its own may rely on.
//!
//! On x64 the processor's stack pointer moves onto the own stack
//! (`own_stack/x64.rs`); on AArch64 it stays on the thread's, and the
//! frames are addressed through a register (`own_stack/aarch64.rs`). The
//! tests here run on both, those of what one system does in `windows.rs`
//! and `posix.rs`.
//!
//! On Windows most tests run twice: with the thread's stack limits in its
//! thread environment block (TEB) left at the thread's stack, and with the
//! limits naming the own stack while the code runs on it, as a fiber's do.

#![cfg(any(target_arch = "x86_64", all(target_arch = "aarch64", unix)))]

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::time::Duration;

use ns_assembler::{Assembler, Condition, Label, Memory, Register, Width};
use ns_memory::native_stack::lowest_usable_address;
use ns_memory::{CodeOffset, CodeWriter, CodeZone, EntryBlock, Leaf, Reservation};

#[cfg(target_arch = "aarch64")]
#[path = "own_stack/aarch64.rs"]
mod machine;
#[cfg(target_arch = "x86_64")]
#[path = "own_stack/x64.rs"]
mod machine;
#[cfg(unix)]
#[path = "own_stack/posix.rs"]
mod posix;
#[cfg(windows)]
#[path = "own_stack/windows.rs"]
mod windows;

use machine::{ANSWER, BLOCK, KEPT, Machine, SCRATCH};

/// The words of the entry block the code under test uses. The stack
/// pointer of a leaf call is not stored in the block's own word for it,
/// `LEAF_STACK_POINTER_WORD`: `native_stack::machine_word` takes that word
/// for an address on the thread's stack.
mod word {
    /// The shim's address, which `CodeZone::enter` writes.
    pub const SHIM: usize = 1;
    /// Where the code begins on its own stack: written by the test, read
    /// at the entry.
    pub const OWN_TOP: usize = 4;
    /// The code's own stack pointer while a leaf runs, and where an entry
    /// left it when frames stay on the own stack.
    pub const OWN_STACK_POINTER: usize = 5;
    /// The thread's stack pointer the entry was called with, its saved
    /// registers pushed.
    pub const THREAD_STACK_POINTER: usize = 6;
    /// The thread's stack pointer at a leaf call: the one above, aligned,
    /// below it the frame of the call's stack arguments.
    #[cfg(target_arch = "x86_64")]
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

/// The stack the code's frames lie on.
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
    assembler: Assembler<Machine>,
    stack: Stack,
    /// Instructions `ns-assembler` has no operation for, by the label they
    /// stand at.
    raw: Vec<(Label, &'static [u8])>,
}

/// The block's word `index`.
fn block_word(index: usize) -> Memory {
    Memory {
        base: BLOCK,
        displacement: i32::try_from(index * 8).expect("a block word"),
    }
}

impl Code {
    /// Code that begins with its entry.
    fn entered(stack: Stack) -> Code {
        let mut code = Code {
            assembler: Assembler::new(),
            stack,
            raw: Vec::new(),
        };
        code.enter();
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
    #[cfg(any(windows, target_arch = "aarch64"))]
    fn raw(&mut self, bytes: &'static [u8]) {
        let label = self.assembler.label();
        self.assembler.bind(label);
        self.assembler
            .zeroed_data(u32::try_from(bytes.len()).expect("an instruction"));
        self.raw.push((label, bytes));
    }

    /// Pushes the block's word `PUSHED`. Clobbers the first of `SCRATCH`.
    fn push_word(&mut self) {
        self.load(SCRATCH[0], word::PUSHED);
        self.push(SCRATCH[0]);
    }

    /// Calls the routine at `routine`, which begins with `enter_routine`.
    /// Clobbers the second of `SCRATCH`.
    fn call_routine(&mut self, routine: Label) {
        self.assembler.load_label_address(SCRATCH[1], routine, 0);
        self.assembler.call_register(SCRATCH[1]);
    }

    /// The word on top of the code's stack.
    fn top_word(&self) -> Memory {
        Memory {
            base: self.stack_pointer(),
            displacement: 0,
        }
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
    label_offsets: Vec<Option<u32>>,
}

impl Program {
    fn enter<C>(&self, block: &EntryBlock, context: &mut C, leaves: &[Leaf<C>]) -> u64 {
        self.enter_at(CodeOffset(0), block, context, leaves)
    }

    fn enter_at<C>(
        &self,
        entry: CodeOffset,
        block: &EntryBlock,
        context: &mut C,
        leaves: &[Leaf<C>],
    ) -> u64 {
        self.writer.zone().enter(entry, block, context, leaves)
    }

    /// Where `label` was bound.
    fn offset_of(&self, label: Label) -> CodeOffset {
        CodeOffset(self.label_offsets[label.index()].expect("bound"))
    }
}

/// Code that pushes a word, calls leaf 0 with it and with the stack
/// pointer, and answers the word it pops.
fn code_calling_a_leaf(stack: Stack) -> Program {
    let mut code = Code::entered(stack);
    code.push_word();
    code.load(KEPT[0], word::PUSHED);
    let stack_pointer = code.stack_pointer();
    code.assembler.move_register(KEPT[1], stack_pointer);
    code.call_leaf(0, KEPT[0], KEPT[1]);
    code.pop(ANSWER);
    code.leave();
    code.finish()
}

/// Code that reads address 0.
fn code_reading_address_0(stack: Stack) -> Program {
    let mut code = Code::entered(stack);
    code.push_word();
    code.assembler.move_immediate(ANSWER, 0);
    code.assembler.load(
        Width::Word64,
        ANSWER,
        Memory {
            base: ANSWER,
            displacement: 0,
        },
    );
    code.pop(ANSWER);
    code.leave();
    code.finish()
}

/// Code that pushes without end.
fn code_pushing_without_end(stack: Stack) -> Program {
    let mut code = Code::entered(stack);
    let head = code.assembler.label();
    code.assembler.bind(head);
    code.push_word();
    code.assembler.jump(head);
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

    /// Where the outermost frame begins.
    fn top(&self) -> u64 {
        self.high() - Self::ABOVE_TOP as u64
    }

    /// What `paint` fills the stack with.
    const PAINT: u64 = 0xA5A5_A5A5_A5A5_A5A5;

    /// Fills the committed part, so that `written_below` can tell what was
    /// written since.
    fn paint(&mut self) {
        let committed = Self::UNCOMMITTED..self.reservation.size();
        self.reservation
            .words_mut(committed)
            .expect("committed")
            .fill(Self::PAINT);
    }

    /// How far below `stack_pointer` a word was written since `paint`.
    fn written_below(&self, stack_pointer: u64) -> u64 {
        let committed = Self::UNCOMMITTED..self.reservation.size();
        let words = self.reservation.words(committed).expect("committed");
        let untouched = words.iter().take_while(|word| **word == Self::PAINT);
        let lowest = self.low() + 8 * untouched.count() as u64;
        stack_pointer.saturating_sub(lowest)
    }

    /// A block for code that begins at the stack's top.
    fn block(&self) -> EntryBlock {
        self.block_from(self.top(), PUSHED_WORD)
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

/// The variable that names the runner cargo and nextest start this binary
/// through where it is built for AArch64 Linux: the emulator, in the gate
/// `aarch64`. This crate has no build script to learn its target from, and
/// no other target of its tests has a runner.
const RUNNER: &str = "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER";

/// A command that starts this test binary as it was started itself: through
/// its target's runner where one is set, since the kernel would hand an
/// emulated program's child to whatever handler it has registered. The
/// variable is read and split as `ns-cli`'s `src/target_runner.rs` does,
/// which this crate cannot depend on.
fn this_test_binary() -> Command {
    let binary = std::env::current_exe().expect("the test binary");
    let runner = if cfg!(all(
        target_arch = "aarch64",
        target_os = "linux",
        target_env = "gnu"
    )) {
        std::env::var(RUNNER).unwrap_or_default()
    } else {
        String::new()
    };
    let mut words = runner.split_whitespace();
    let Some(program) = words.next() else {
        return Command::new(binary);
    };
    let mut command = Command::new(program);
    command.args(words).arg(binary);
    command
}

/// `test` run again in a process of its own as `case`: how it ended and
/// what it wrote to standard error. A child that takes longer than
/// `CHILD_TIME` is ended and fails the test.
fn run_child(test: &str, case: &str) -> (ExitStatus, String) {
    let mut child = this_test_binary()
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

/// What a child writes at its end, so that one that ran no test at all does
/// not pass for one that succeeded.
const CHILD_ENDED: &str = "the child ran to its end";

/// Runs `test` as `case` in a child, which has to run to its end, and
/// prints what it wrote.
fn succeed_in_a_child(test: &str, case: &str) {
    let (status, errors) = run_child(test, case);
    println!("{case}: {errors}");
    assert!(status.success(), "{case}: {status}, {errors}");
    assert!(errors.contains(CHILD_ENDED), "{case}: {errors}");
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
    nested.enter_from(nested.own.top());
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
    code.call_routine(routine);
    code.assembler.move_immediate(ANSWER, NOT_REWRITTEN);
    code.assembler.jump(end);
    code.assembler.bind(new_place);
    code.assembler.move_immediate(ANSWER, REWRITTEN);
    code.assembler.bind(end);
    code.pop(SCRATCH[0]);
    code.leave();
    code.assembler.bind(routine);
    code.enter_routine();
    code.assembler.load_label_address(SCRATCH[1], new_place, 0);
    let return_address = code.top_word();
    code.assembler
        .store(Width::Word64, return_address, SCRATCH[1]);
    code.return_from_routine();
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
    println!(
        "the shadow stack's policy: {:?}",
        ns_memory::shadow_stack::shadow_stack()
    );
    for stack in Stack::ALL {
        assert_eq!(rewrite_a_return_address(*stack), REWRITTEN, "{stack:?}");
    }
}

/// What an entry answers that ended with its frame standing.
const LEFT_STANDING: u64 = 3;

/// Code that lays a frame and leaves for Rust from the routine it calls, so
/// that the frame stands with its return address on top of it, and the
/// second entry, at the label, that returns into it. The frame then answers
/// its own word, after a call of leaf 0 with it where `calls_a_leaf` says
/// so. Every exit stores the own stack's pointer in the block.
///
/// This is what a compiled body does that calls one without machine code
/// (docs/design/execution.md, "Standing optimized frames", decision 3): the
/// run loop interprets the callee and enters again at the address the frame
/// holds.
fn code_leaving_a_frame(stack: Stack, calls_a_leaf: bool) -> (Program, Label) {
    let mut code = Code::entered(stack);
    let leaving = code.assembler.label();
    let returning = code.assembler.label();
    let stack_pointer = code.stack_pointer();
    code.push_word();
    code.call_routine(leaving);
    // Only the second entry comes here: the first one's registers and its
    // frame on the thread's stack are gone.
    if calls_a_leaf {
        let word = code.top_word();
        code.assembler.load(Width::Word64, KEPT[0], word);
        code.call_leaf(0, KEPT[0], KEPT[0]);
    }
    code.pop(ANSWER);
    code.store(word::OWN_STACK_POINTER, stack_pointer);
    code.leave();
    code.assembler.bind(leaving);
    code.enter_routine();
    code.store(word::OWN_STACK_POINTER, stack_pointer);
    code.assembler.move_immediate(ANSWER, LEFT_STANDING);
    code.leave();
    code.assembler.bind(returning);
    code.enter();
    code.pop(SCRATCH[1]);
    code.assembler.jump_register(SCRATCH[1]);
    (code.finish(), returning)
}

/// Writes over 64 KiB of the thread's stack below the caller's frame.
#[inline(never)]
fn write_over_the_thread_s_stack() {
    std::hint::black_box(&mut [0xA5u8; 64 << 10]);
}

/// Runs `body` 16 KiB further down the thread's stack.
#[inline(never)]
fn further_down<T>(body: impl FnOnce() -> T) -> T {
    let room = std::hint::black_box([0u8; 16 << 10]);
    let answer = body();
    std::hint::black_box(&room);
    answer
}

/// Leaves `count` frames standing, each by an entry of its own, and returns
/// into one after another, the last one first. Meanwhile the thread's stack
/// where those entries ran is written over: by Rust alone, or
/// `with_leaves` by leaves too, of code entered below the standing frames
/// and of the frames themselves.
fn return_into_standing_frames(stack: Stack, count: u64, with_leaves: bool) {
    fn leaf(words: &mut Vec<u64>, arguments: [u64; 3]) -> u64 {
        write_over_the_thread_s_stack();
        words.push(arguments[0]);
        0
    }
    let case = format!("{stack:?}, {count} frames, leaves: {with_leaves}");
    let own = OwnStack::new();
    let (program, returning) = code_leaving_a_frame(stack, with_leaves);
    let calling = code_calling_a_leaf(stack);
    let mut words = Vec::new();
    // One block for every entry, as the VM has one: each entry writes what
    // it needs of it.
    let block = own.block();
    for frame in 0..count {
        block.set(word::PUSHED, PUSHED_WORD + frame);
        let answer = further_down(|| program.enter(&block, &mut words, &[leaf]));
        assert_eq!(answer, LEFT_STANDING, "{case}");
        let stack_pointer = block.get(word::OWN_STACK_POINTER);
        assert!(
            own.contains(stack_pointer) && stack_pointer < block.get(word::OWN_TOP),
            "{case}: frame {frame} stands on the own stack"
        );
        block.set(word::OWN_TOP, stack_pointer);
    }
    // No frame may answer with what the block holds.
    block.set(word::PUSHED, 0);
    for frame in (0..count).rev() {
        write_over_the_thread_s_stack();
        if with_leaves {
            let below = own.block_from(block.get(word::OWN_TOP), 0);
            assert_eq!(calling.enter(&below, &mut words, &[leaf]), 0, "{case}");
            assert_eq!(words.pop(), Some(0), "{case}");
        }
        let entry = program.offset_of(returning);
        let answer = program.enter_at(entry, &block, &mut words, &[leaf]);
        assert_eq!(answer, PUSHED_WORD + frame, "{case}: frame {frame}");
        assert_eq!(words.pop(), with_leaves.then_some(answer), "{case}");
        block.set(word::OWN_TOP, block.get(word::OWN_STACK_POINTER));
    }
    assert_eq!(block.get(word::OWN_TOP), own.top(), "{case}: none is left");
}

/// A frame outlives the entry that laid it, so the run loop can run while
/// it stands and go back into it.
#[test]
fn a_frame_is_returned_into_after_its_entry_ended() {
    for stack in Stack::OWN {
        for count in [1, 8] {
            for with_leaves in [false, true] {
                return_into_standing_frames(*stack, count, with_leaves);
            }
        }
    }
}

/// A backtrace walks from the leaf to the code, which has no unwind data.
/// In a child, whose time is limited: a walk that does not end would hold
/// the whole run.
#[test]
fn a_backtrace_in_a_leaf_ends() {
    fn leaf(captured: &mut bool, _: [u64; 3]) -> u64 {
        let backtrace = std::backtrace::Backtrace::force_capture();
        *captured = backtrace.status() == std::backtrace::BacktraceStatus::Captured;
        0
    }
    if let Some(case) = child_case() {
        let own = OwnStack::new();
        let mut captured = false;
        let answer =
            code_calling_a_leaf(Stack::named(&case)).enter(&own.block(), &mut captured, &[leaf]);
        assert_eq!((answer, captured), (PUSHED_WORD, true), "{case}");
        eprintln!("{CHILD_ENDED}");
        return;
    }
    for stack in Stack::OWN {
        succeed_in_a_child("a_backtrace_in_a_leaf_ends", &format!("{stack:?}"));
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
            code.load(KEPT[0], word::EXTRA);
            let head = code.assembler.label();
            code.assembler.bind(head);
            code.call_leaf(0, KEPT[0], KEPT[0]);
            code.assembler.add_immediate(KEPT[0], -1);
            code.assembler.compare_immediate(KEPT[0], 0);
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
