//! What Linux and macOS make of machine code on a stack of its own: where a
//! signal's frame lies, and how a fault ends the process.

use std::mem::zeroed;
use std::os::unix::process::ExitStatusExt;
use std::sync::atomic::{AtomicU64, Ordering};

use super::machine::{FILLED, KEPT_BY_HOST};
use super::*;

/// The words the looping code and the signal's handler share, at the
/// indices below.
static SHARED: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// 1 once the code loops: written by the code.
const LOOPING: usize = 0;
/// 1 once the handler ran, which ends the loop: written by the handler.
const HANDLED: usize = 1;

/// The address of a local of the handler.
static HANDLER_LOCAL: AtomicU64 = AtomicU64::new(0);

/// The signal the tests send, which nothing else in the process uses.
const SIGNAL: libc::c_int = libc::SIGUSR1;

/// Stores to atomics are all it does, as a handler may interrupt anything
/// (https://man7.org/linux/man-pages/man7/signal-safety.7.html).
extern "C" fn record_the_stack(_: libc::c_int) {
    let local = 0u8;
    HANDLER_LOCAL.store(address_of(&local), Ordering::Relaxed);
    SHARED[HANDLED].store(1, Ordering::Relaxed);
}

/// Code that fills its registers and pushes words, loops until the handler
/// ran, and answers `PUSHED_WORD` if every register and word it compares is
/// as it left them.
///
/// It compares the registers of `machine::FILLED` and `machine::KEPT_BY_HOST`
/// and the one that holds `SHARED`'s address. Not compared are:
///
/// - the block's register and the stack pointers, through which it reads
///   what it compares and returns, so that a wrong one ends the child;
/// - the first of `SCRATCH`, which the loop writes in every round, and the
///   condition flags, which it sets in every round;
/// - on AArch64 `x16`, `x17` and `x30`, which `ns-assembler` keeps for
///   itself, and `x18`, which it keeps out of use as Apple's;
/// - the floating-point registers, which this code never uses.
fn code_looping_until_a_signal() -> Program {
    const WORDS: u64 = 16;
    let shared = |index: usize| Memory {
        base: KEPT[0],
        displacement: i32::try_from(index * 8).expect("small"),
    };
    // Each register and word has a value of its own, so that one restored
    // from another's place shows.
    let word_value = |index: u64| PUSHED_WORD + index;
    let register_value = |index: usize| !PUSHED_WORD - index as u64;
    let loaded = SCRATCH[0];
    let mut code = Code::entered(Stack::Own);
    for register in KEPT_BY_HOST {
        code.push(*register);
    }
    for index in 0..WORDS {
        code.assembler.move_immediate(loaded, word_value(index));
        code.push(loaded);
    }
    code.load(KEPT[0], word::EXTRA);
    for (index, register) in FILLED.iter().enumerate() {
        code.assembler
            .move_immediate(*register, register_value(index));
    }
    let stack_pointer = code.stack_pointer();
    code.store(word::OWN_STACK_POINTER, stack_pointer);
    code.assembler.move_immediate(loaded, 1);
    code.assembler.store(Width::Word64, shared(LOOPING), loaded);
    let head = code.assembler.label();
    code.assembler.bind(head);
    code.assembler.load(Width::Word64, loaded, shared(HANDLED));
    code.assembler.compare_immediate(loaded, 0);
    code.assembler.jump_if(Condition::Equal, head);
    // The first register, once compared, gathers the bits in which anything
    // differs.
    let differences = FILLED[0];
    for (index, register) in FILLED.iter().enumerate() {
        code.assembler.move_immediate(loaded, register_value(index));
        if *register == differences {
            code.assembler.xor(differences, loaded);
        } else {
            code.assembler.xor(*register, loaded);
            code.assembler.or_register(differences, *register);
        }
    }
    let expected = FILLED[1];
    code.load(loaded, word::EXTRA);
    code.assembler.xor(loaded, KEPT[0]);
    code.assembler.or_register(differences, loaded);
    for index in (0..WORDS).rev() {
        code.pop(loaded);
        code.assembler.move_immediate(expected, word_value(index));
        code.assembler.xor(loaded, expected);
        code.assembler.or_register(differences, loaded);
    }
    for register in KEPT_BY_HOST.iter().rev() {
        code.pop(loaded);
        code.assembler.xor(loaded, *register);
        code.assembler.or_register(differences, loaded);
    }
    code.load(loaded, word::PUSHED);
    code.assembler.xor(loaded, differences);
    code.assembler.move_register(ANSWER, loaded);
    code.leave();
    code.finish()
}

/// Where a signal met the code and what it left.
struct Signalled {
    /// Painted before the code ran.
    own: OwnStack,
    /// The own stack's pointer while the code looped.
    stack_pointer: u64,
    /// The address of the handler's local.
    local: u64,
}

impl Signalled {
    /// How far below the code's stack pointer the own stack was written.
    fn written_below(&self) -> u64 {
        self.own.written_below(self.stack_pointer)
    }
}

/// Runs the looping code and has another thread send this one the signal,
/// its handler installed with `flags`; the code answers right. It changes
/// the process's handler and so runs in a child.
fn send_a_signal_to_the_code(flags: libc::c_int) -> Signalled {
    // SAFETY: plain data, for which all-zero is a valid value; the calls
    // read the action, whose handler has the type an action without
    // `SA_SIGINFO` takes.
    let installed = unsafe {
        let mut action: libc::sigaction = zeroed();
        let handler: extern "C" fn(libc::c_int) = record_the_stack;
        action.sa_sigaction = handler as libc::sighandler_t;
        action.sa_flags = flags;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(SIGNAL, &action, std::ptr::null_mut())
    };
    assert_eq!(installed, 0, "{}", std::io::Error::last_os_error());
    let program = code_looping_until_a_signal();
    let mut own = OwnStack::new();
    own.paint();
    let block = own.block();
    block.set(word::EXTRA, SHARED.as_ptr().expose_provenance() as u64);
    // SAFETY: the call takes nothing and only answers.
    let looping_thread = unsafe { libc::pthread_self() };
    let sender = std::thread::spawn(move || {
        // Sent earlier, the signal would meet Rust and not the code.
        while SHARED[LOOPING].load(Ordering::Relaxed) == 0 {
            std::thread::yield_now();
        }
        // SAFETY: the thread lives, since its code loops until it has
        // handled the signal.
        unsafe { libc::pthread_kill(looping_thread, SIGNAL) }
    });
    let answer = program.enter(&block, &mut (), &[]);
    assert_eq!(sender.join().expect("the sender ends"), 0);
    assert_eq!(answer, PUSHED_WORD, "the registers and words it compares");
    Signalled {
        own,
        stack_pointer: block.get(word::OWN_STACK_POINTER),
        local: HANDLER_LOCAL.load(Ordering::Relaxed),
    }
}

/// With `SA_ONSTACK` the kernel lays the signal's frame on the thread's
/// alternate stack, wherever the stack pointer is, as for Rust's own
/// handlers.
#[cfg(target_arch = "x86_64")]
#[test]
fn a_signal_on_an_alternate_stack_leaves_the_own_stack_alone() {
    /// More than any processor's saved state takes.
    const ALTERNATE_BYTES: usize = 256 << 10;
    if child_case().is_none() {
        succeed_in_a_child(
            "posix::a_signal_on_an_alternate_stack_leaves_the_own_stack_alone",
            "signal",
        );
        return;
    }
    // Never freed: the thread keeps it as its alternate stack.
    let alternate = vec![0u8; ALTERNATE_BYTES].leak().as_mut_ptr_range();
    // SAFETY: plain data, for which all-zero is a valid value; the memory is
    // used for nothing else and outlives the thread.
    let installed = unsafe {
        let mut stack: libc::stack_t = zeroed();
        stack.ss_sp = alternate.start.cast();
        stack.ss_size = ALTERNATE_BYTES;
        libc::sigaltstack(&stack, std::ptr::null_mut())
    };
    assert_eq!(installed, 0, "{}", std::io::Error::last_os_error());
    let signalled = send_a_signal_to_the_code(libc::SA_ONSTACK);
    let alternate = alternate.start.addr() as u64..alternate.end.addr() as u64;
    assert!(alternate.contains(&signalled.local), "the handler's stack");
    assert_eq!(signalled.written_below(), 0, "bytes on the own stack");
    eprintln!("{CHILD_ENDED}");
}

/// Without `SA_ONSTACK` the kernel lays the signal's frame below the stack
/// pointer, past the red zone of 128 bytes, and the handler runs there: so
/// the own stack keeps room below its deepest frame. The frame's size
/// depends on the processor's registers; the test prints it.
#[cfg(target_arch = "x86_64")]
#[test]
fn a_signal_on_the_own_stack_returns_to_the_code() {
    /// The room the own stack keeps (docs/design/execution.md, "Standing
    /// optimized frames", "Conditions").
    const ROOM: u64 = 64 << 10;
    if child_case().is_none() {
        succeed_in_a_child(
            "posix::a_signal_on_the_own_stack_returns_to_the_code",
            "signal",
        );
        return;
    }
    let signalled = send_a_signal_to_the_code(0);
    let distance = signalled
        .stack_pointer
        .checked_sub(signalled.local)
        .expect("the handler runs below the code's stack pointer");
    eprintln!(
        "the handler's local lay {distance} bytes below the stack pointer, \
         the lowest byte written {}",
        signalled.written_below()
    );
    assert!(
        distance <= signalled.written_below(),
        "it lay on the own stack"
    );
    assert!(signalled.written_below() < ROOM);
    eprintln!("{CHILD_ENDED}");
}

/// `sp` is on the thread's stack while the code runs, so a signal's frame
/// lies there without `SA_ONSTACK` too.
#[cfg(target_arch = "aarch64")]
#[test]
fn a_signal_leaves_the_own_stack_alone() {
    if child_case().is_none() {
        succeed_in_a_child("posix::a_signal_leaves_the_own_stack_alone", "signal");
        return;
    }
    let marker = 0u8;
    let signalled = send_a_signal_to_the_code(0);
    let lowest = lowest_usable_address().expect("known") as u64;
    assert!(
        (lowest..address_of(&marker)).contains(&signalled.local),
        "the handler ran on the thread's stack"
    );
    assert_eq!(signalled.written_below(), 0, "bytes on the own stack");
    eprintln!("{CHILD_ENDED}");
}

/// Rust's handler for a fault runs on its alternate stack, takes only a
/// fault next to the thread's stack for an overflow, and lets any other end
/// the process by the signal: SIGSEGV, or SIGBUS, which macOS sends where a
/// page is mapped but may not be touched.
#[test]
fn a_fault_on_the_own_stack_ends_the_process() {
    if let Some(case) = child_case() {
        let program = match case.as_str() {
            "read" => code_reading_address_0(Stack::Own),
            _ => code_pushing_without_end(Stack::Own),
        };
        let own = OwnStack::new();
        program.enter(&own.block(), &mut (), &[]);
        return;
    }
    for case in ["read", "push"] {
        let (status, errors) = run_child("posix::a_fault_on_the_own_stack_ends_the_process", case);
        println!("{case}: {status} {errors:?}");
        assert!(
            [Some(libc::SIGSEGV), Some(libc::SIGBUS)].contains(&status.signal()),
            "{case}: {status}, {errors}"
        );
        assert!(!errors.contains("has overflowed its stack"), "{errors}");
    }
}
