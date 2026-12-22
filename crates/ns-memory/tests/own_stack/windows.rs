//! What Windows makes of machine code on a stack of its own: faults,
//! debuggers, sampling profilers and the hardware's shadow stack.

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ops::Range;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use windows_sys::Win32::Foundation::{
    DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, ERROR_ACCESS_DENIED, EXCEPTION_ACCESS_VIOLATION,
    EXCEPTION_BREAKPOINT, EXCEPTION_SINGLE_STEP, EXCEPTION_STACK_OVERFLOW, HANDLE,
    STATUS_GUARD_PAGE_VIOLATION, STATUS_STACK_BUFFER_OVERRUN, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, CONTEXT_FULL_AMD64, CREATE_PROCESS_DEBUG_EVENT,
    ContinueDebugEvent, DEBUG_EVENT, EXCEPTION_DEBUG_EVENT, EXCEPTION_POINTERS,
    EXIT_PROCESS_DEBUG_EVENT, GetThreadContext, LOAD_DLL_DEBUG_EVENT, ReadProcessMemory,
    RemoveVectoredExceptionHandler, RtlLookupFunctionEntry, RtlVirtualUnwind,
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode, SetThreadContext,
    SetUnhandledExceptionFilter, UNW_FLAG_NHANDLER, WaitForDebugEvent,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::SystemServices::{
    DYNAMIC_EH_CONTINUATION_TARGET_ADD, DYNAMIC_ENFORCED_ADDRESS_RANGE_ADD,
    PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DEBUG_ONLY_THIS_PROCESS,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
    GetCurrentThreadStackLimits, GetExitCodeProcess, GetProcessMitigationPolicy,
    InitializeProcThreadAttributeList, OpenThread, PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
    PROCESS_DYNAMIC_EH_CONTINUATION_TARGET, PROCESS_DYNAMIC_ENFORCED_ADDRESS_RANGE,
    PROCESS_INFORMATION, ProcessUserShadowStackPolicy, ResumeThread, STARTUPINFOEXW, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_SET_CONTEXT, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use super::*;

/// The offsets of `StackBase` and `StackLimit` in the 64-bit thread
/// information block at `gs:[0]`, `NT_TIB` of winnt.h. Windows documents
/// neither the offsets nor what may be written there: the page of the block
/// says not to access it directly
/// (https://learn.microsoft.com/en-us/windows/win32/api/winternl/ns-winternl-teb).
/// `mov r11, gs:[0x08]`.
pub const LOAD_R11_FROM_STACK_BASE: &[u8] = &[0x65, 0x4C, 0x8B, 0x1C, 0x25, 0x08, 0, 0, 0];
/// `mov r11, gs:[0x10]`.
pub const LOAD_R11_FROM_STACK_LIMIT: &[u8] = &[0x65, 0x4C, 0x8B, 0x1C, 0x25, 0x10, 0, 0, 0];
/// `mov gs:[0x08], r11`.
pub const STORE_R11_INTO_STACK_BASE: &[u8] = &[0x65, 0x4C, 0x89, 0x1C, 0x25, 0x08, 0, 0, 0];
/// `mov gs:[0x10], r11`.
pub const STORE_R11_INTO_STACK_LIMIT: &[u8] = &[0x65, 0x4C, 0x89, 0x1C, 0x25, 0x10, 0, 0, 0];
/// `int3`.
const BREAKPOINT: &[u8] = &[0xCC];

/// The stack limits the running thread's block names now.
pub fn stack_limits_in_the_teb() -> Range<u64> {
    let (base, limit): (u64, u64);
    // SAFETY: both words lie in the running thread's information block,
    // which `gs` addresses in every 64-bit process, and are only read.
    unsafe {
        std::arch::asm!(
            "mov {base}, gs:[0x08]",
            "mov {limit}, gs:[0x10]",
            base = out(reg) base,
            limit = out(reg) limit,
            options(nostack, readonly, preserves_flags)
        );
    }
    limit..base
}

/// The running thread's whole stack, the part not yet committed included.
pub fn thread_stack() -> Range<u64> {
    let (mut low, mut high) = (0, 0);
    // SAFETY: the call writes the two words it is given.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    low as u64..high as u64
}

/// Ends a crash of this process without a dialog and without Windows Error
/// Reporting, which would hold it
/// (https://learn.microsoft.com/en-us/windows/win32/api/errhandlingapi/nf-errhandlingapi-seterrormode).
pub fn show_no_error_dialog() {
    // SAFETY: the call takes flags alone.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
}

/// A thread's context, aligned as the processor's state in it needs, which
/// `windows-sys`'s declaration leaves out.
#[repr(C, align(16))]
struct Context(CONTEXT);

impl Context {
    /// A context to be filled with a thread's integer and control
    /// registers.
    fn to_read() -> Context {
        // SAFETY: plain data, for which all-zero is a valid value.
        let mut context = Context(unsafe { zeroed() });
        context.0.ContextFlags = CONTEXT_FULL_AMD64;
        context
    }

    /// The value of integer register `number`, as the unwind data numbers
    /// them.
    fn register(&self, number: usize) -> u64 {
        let context = &self.0;
        [
            context.Rax,
            context.Rcx,
            context.Rdx,
            context.Rbx,
            context.Rsp,
            context.Rbp,
            context.Rsi,
            context.Rdi,
            context.R8,
            context.R9,
            context.R10,
            context.R11,
            context.R12,
            context.R13,
            context.R14,
            context.R15,
        ][number]
    }
}

/// The addresses a program's code lies at.
fn code_range(program: &Program) -> Range<u64> {
    let zone = program.writer.zone();
    let start = zone.executable_address(CodeOffset(0)) as u64;
    start..start + zone.size() as u64
}

/// The address `label` of `program` was bound at.
fn address_of_label(program: &Program, label: Label) -> u64 {
    let offset = program.label_offsets[label.index()].expect("bound");
    program.writer.zone().executable_address(CodeOffset(offset)) as u64
}

/// The exit code `last_filter` ends its process with.
const FILTERED: u32 = 77;

/// The process's last handler, a crash reporter's place.
unsafe extern "system" fn last_filter(_: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: a process may end itself.
    unsafe { TerminateProcess(GetCurrentProcess(), FILTERED) };
    0
}

/// Runs the fault a case names, `<fault> <stack> <filter>`: a read of
/// address 0 in the code (`read`) or in a leaf (`leaf`), or pushes without
/// end (`push`). Answers only if nothing faulted.
fn fault(case: &str) {
    fn leaf(_: &mut (), _: [u64; 3]) -> u64 {
        // SAFETY: the load reads no memory of the program's: Windows never
        // maps address 0, so it faults, and the thread does not go on after
        // it, since no handler here resumes it. The process is a child
        // started to end this way.
        unsafe { std::arch::asm!("mov rax, [rax]", inout("rax") 0u64 => _) };
        0
    }
    let mut parts = case.split(' ');
    let mut part = || parts.next().expect("a case of three parts");
    let (kind, stack) = (part(), Stack::named(part()));
    if part() == "filter" {
        // SAFETY: the filter is a function of the type asked for.
        unsafe { SetUnhandledExceptionFilter(Some(last_filter)) };
    }
    let mut code = Code::entered(stack);
    code.push_word();
    match kind {
        "read" => {
            code.assembler.move_immediate(RAX, 0);
            code.assembler.load(
                Width::Word64,
                RAX,
                Memory {
                    base: RAX,
                    displacement: 0,
                },
            );
        }
        "push" => {
            let head = code.assembler.label();
            code.assembler.bind(head);
            code.push_word();
            code.assembler.jump(head);
        }
        _ => code.call_leaf(0, RBX, RBX),
    }
    code.assembler.pop(RAX);
    code.leave();
    let own = OwnStack::new();
    code.finish().enter(&own.block(), &mut (), &[leaf]);
}

#[test]
fn a_fault_on_the_own_stack_ends_the_process() {
    if let Some(case) = child_case() {
        fault(&case);
        return;
    }
    let ended = |kind: &str, stack: &Stack, filter: &str| {
        let case = format!("{kind} {stack:?} {filter}");
        let (status, errors) =
            run_child("windows::a_fault_on_the_own_stack_ends_the_process", &case);
        println!("{case}: {status} {errors:?}");
        (status.code().expect("a Windows exit code"), errors)
    };
    for stack in Stack::ALL {
        for kind in ["read", "leaf"] {
            let (code, _) = ended(kind, stack, "none");
            assert_eq!(code, EXCEPTION_ACCESS_VIOLATION, "{kind} {stack:?}");
        }
        let (code, errors) = ended("push", stack, "none");
        let reported = errors.contains("has overflowed its stack");
        if *stack == Stack::Thread {
            assert_eq!((code, reported), (EXCEPTION_STACK_OVERFLOW, true));
        } else {
            // Nothing is left to deliver the exception on, so no handler
            // runs, Rust's report of an overflow among them.
            assert_eq!((code, reported), (EXCEPTION_ACCESS_VIOLATION, false));
        }
    }
    // Windows comes to the last filter by walking to the thread's outermost
    // frame. From the own stack no walk gets there. On the thread's stack
    // one may, though the code has no unwind data: each word above the
    // stack pointer is taken for a return address in turn, until one is.
    // So it depends on what lies there, and is printed only, as is a leaf's
    // fault, whose walk goes on from the call's shadow space.
    ended("read", &Stack::Thread, "filter");
    for stack in Stack::ALL {
        ended("leaf", stack, "filter");
    }
    for stack in Stack::OWN {
        let (code, _) = ended("read", stack, "filter");
        assert_eq!(code, EXCEPTION_ACCESS_VIOLATION, "{stack:?}");
    }
}

/// Where `resume_past_the_fault` resumes, and what it saw.
static FAULTING: AtomicU64 = AtomicU64::new(0);
/// 0 for the faulting instruction again, its address mended.
static RESUMED: AtomicU64 = AtomicU64::new(0);
static HANDLER_LOCAL: AtomicU64 = AtomicU64::new(0);
/// The end of the stack the TEB named while the handler ran.
static HANDLER_STACK_END: AtomicU64 = AtomicU64::new(0);

/// A vectored handler, as a JIT that turns faults into checks installs one:
/// goes on at `RESUMED` after a fault at `FAULTING`, or runs the faulting
/// load again from a word that is there.
unsafe extern "system" fn resume_past_the_fault(exception: *mut EXCEPTION_POINTERS) -> i32 {
    const EXCEPTION_CONTINUE_EXECUTION: i32 = -1;
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
    // SAFETY: Windows hands a handler valid pointers to the record and the
    // context, which nothing else uses while the handler runs
    // (https://learn.microsoft.com/en-us/windows/win32/api/winnt/nc-winnt-pvectored_exception_handler).
    // That the thread goes on with the context as the handler leaves it is
    // what the test shows.
    let (record, context) = unsafe {
        (
            &*(*exception).ExceptionRecord,
            &mut *(*exception).ContextRecord,
        )
    };
    if record.ExceptionCode != EXCEPTION_ACCESS_VIOLATION
        || context.Rip != FAULTING.load(Ordering::Relaxed)
    {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let local = 0u8;
    HANDLER_LOCAL.store(address_of(&local), Ordering::Relaxed);
    HANDLER_STACK_END.store(stack_limits_in_the_teb().end, Ordering::Relaxed);
    match RESUMED.load(Ordering::Relaxed) {
        0 => context.Rax = context.R12,
        address => context.Rip = address,
    }
    EXCEPTION_CONTINUE_EXECUTION
}

/// How the handler lets the code go on.
#[derive(Clone, Copy, Debug)]
enum Resumption {
    /// The faulting instruction runs again.
    Again,
    /// The code goes on at another address.
    Elsewhere,
    /// The same, the address named to Windows as one a handler may resume
    /// at.
    ElsewhereNamed,
}

/// Faults in code on `stack` and goes on there; answers the bytes Windows
/// and the handler wrote on the own stack below the code's stack pointer.
fn resume_after_a_fault(stack: Stack, resumption: Resumption) -> usize {
    const PAINT: u64 = 0xA5A5_A5A5_A5A5_A5A5;
    let mut code = Code::entered(stack);
    let (faulting, resumed) = (code.assembler.label(), code.assembler.label());
    code.push_word();
    code.assembler.move_immediate(RAX, 0);
    code.assembler.bind(faulting);
    code.assembler.load(
        Width::Word64,
        RAX,
        Memory {
            base: RAX,
            displacement: 0,
        },
    );
    code.assembler.bind(resumed);
    code.assembler.pop(RAX);
    code.leave();
    let program = code.finish();
    FAULTING.store(address_of_label(&program, faulting), Ordering::Relaxed);
    let address = match resumption {
        Resumption::Again => 0,
        Resumption::Elsewhere | Resumption::ElsewhereNamed => address_of_label(&program, resumed),
    };
    RESUMED.store(address, Ordering::Relaxed);
    if matches!(resumption, Resumption::ElsewhereNamed) {
        name_as_a_continuation_target(address).expect("the policy lets it");
    }
    let mut own = OwnStack::new();
    let committed = OwnStack::UNCOMMITTED..own.reservation.size();
    own.reservation
        .words_mut(committed.clone())
        .expect("committed")
        .fill(PAINT);
    // SAFETY: the handler is a function of the type asked for, and is
    // removed before this function ends.
    let handler = unsafe { AddVectoredExceptionHandler(1, Some(resume_past_the_fault)) };
    let answer = program.enter(&own.block(), &mut (), &[]);
    // SAFETY: the handle is the one just answered.
    unsafe { RemoveVectoredExceptionHandler(handler) };
    assert_eq!(answer, PUSHED_WORD, "{stack:?}, {resumption:?}");
    assert_eq!(
        own.contains(HANDLER_LOCAL.load(Ordering::Relaxed)),
        stack != Stack::Thread,
        "{stack:?}: the handler ran on the stack that faulted"
    );
    assert_eq!(
        HANDLER_STACK_END.load(Ordering::Relaxed) == own.high(),
        stack == Stack::OwnWithLimits,
        "{stack:?}: the limits the code ran with"
    );
    let words = own.reservation.words(committed).expect("committed");
    let untouched = words.iter().take_while(|word| **word == PAINT).count();
    ((words.len() - untouched) * 8).saturating_sub(OwnStack::ABOVE_TOP + 8)
}

/// Windows writes the exception's record and context below the faulting
/// stack pointer and runs the handlers there -- all memory below `rsp` is
/// the system's to overwrite
/// (https://learn.microsoft.com/en-us/cpp/build/stack-usage) -- so a stack
/// of our own keeps room below its deepest frame: the test prints how much
/// was written.
#[test]
fn a_vectored_handler_resumes_the_code_on_its_own_stack() {
    for stack in Stack::OWN {
        for resumption in [Resumption::Again, Resumption::Elsewhere] {
            let used = resume_after_a_fault(*stack, resumption);
            assert!(used > size_of::<CONTEXT>(), "the context lies there");
            println!("{stack:?}, {resumption:?}: {used} bytes written below the stack pointer");
        }
    }
}

/// Whether the hardware checks this thread's return addresses against its
/// shadow stack, and whether every mismatch is fatal
/// (https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-process_mitigation_user_shadow_stack_policy).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShadowStack {
    /// The policy asks for it.
    enabled: bool,
    /// The processor does it: a policy may ask in vain.
    in_force: bool,
    strict: bool,
    /// Only another process may mark this one's code compatible or name
    /// addresses in it.
    set_from_outside_only: bool,
}

/// `None` on a Windows that knows no such policy, before 10 version 2004,
/// and so has no shadow stack.
pub fn shadow_stack() -> Option<ShadowStack> {
    // SAFETY: plain data, for which all-zero is a valid value.
    let mut policy: PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY = unsafe { zeroed() };
    // SAFETY: the call writes the structure it is given, whose size it is
    // told.
    let answered = unsafe {
        GetProcessMitigationPolicy(
            GetCurrentProcess(),
            ProcessUserShadowStackPolicy,
            std::ptr::addr_of_mut!(policy).cast::<c_void>(),
            size_of::<PROCESS_MITIGATION_USER_SHADOW_STACK_POLICY>(),
        )
    };
    if answered == 0 {
        return None;
    }
    // SAFETY: every bit pattern is a valid `Flags`.
    let flags = unsafe { policy.Anonymous.Flags };
    let mut pointer = 0u64;
    // SAFETY: `rdsspq rax` answers the shadow stack's pointer and does
    // nothing, `rax` staying 0, where there is none.
    unsafe {
        std::arch::asm!(
            ".byte 0xF3, 0x48, 0x0F, 0x1E, 0xC8",
            inout("rax") pointer,
            options(nomem, nostack, preserves_flags)
        );
    }
    Some(ShadowStack {
        enabled: flags & 1 != 0,
        in_force: pointer != 0,
        strict: flags & (1 << 4) != 0,
        set_from_outside_only: flags & (1 << 8) != 0,
    })
}

/// `test` run again as `case` in a child whose exploit mitigation policy is
/// `policy`, the second word of the two a policy has: its exit code. A
/// child that takes longer than `CHILD_TIME` is ended and fails the test.
fn run_child_with_policy(test: &str, case: &str, policy: u64) -> i32 {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let program = std::env::current_exe().expect("the test binary");
    let program = wide(program.to_str().expect("a path of Unicode"));
    let mut command = wide(&format!("own_stack {}", arguments_of(test).join(" ")));
    let mut environment: Vec<u16> = std::env::vars()
        .chain([(CASE.to_owned(), case.to_owned())])
        .flat_map(|(name, value)| wide(&format!("{name}={value}")))
        .collect();
    environment.push(0);
    let policies = [0u64, policy];
    // SAFETY: plain data, for which all-zero is a valid value.
    let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
    startup.StartupInfo.cb = u32::try_from(size_of::<STARTUPINFOEXW>()).expect("small");
    let mut bytes = 0;
    // SAFETY: without a list the call only writes the size it needs.
    unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut bytes) };
    let mut attributes = vec![0u64; bytes.div_ceil(8)];
    startup.lpAttributeList = attributes.as_mut_ptr().cast();
    // SAFETY: plain data, for which all-zero is a valid value.
    let mut process: PROCESS_INFORMATION = unsafe { zeroed() };
    // SAFETY: the list is `bytes` long, and it, the policies and every
    // string, each ending in a zero, outlive the calls that read them.
    let created = unsafe {
        InitializeProcThreadAttributeList(startup.lpAttributeList, 1, 0, &mut bytes) != 0
            && UpdateProcThreadAttribute(
                startup.lpAttributeList,
                0,
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY as usize,
                policies.as_ptr().cast(),
                size_of_val(&policies),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) != 0
            && CreateProcessW(
                program.as_ptr(),
                command.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                environment.as_ptr().cast(),
                std::ptr::null(),
                std::ptr::addr_of!(startup.StartupInfo),
                &mut process,
            ) != 0
    };
    assert!(created, "{}", std::io::Error::last_os_error());
    // SAFETY: the list was initialized above and is not used again.
    unsafe { DeleteProcThreadAttributeList(startup.lpAttributeList) };
    // SAFETY: both handles are this process's own, answered just now.
    let (child, _thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(process.hProcess),
            OwnedHandle::from_raw_handle(process.hThread),
        )
    };
    let milliseconds = u32::try_from(CHILD_TIME.as_millis()).expect("small");
    let mut code = 0;
    // SAFETY: the handle is the child's, open until the end of this call,
    // and the child is ours to end.
    let ended = unsafe {
        let ended = WaitForSingleObject(child.as_raw_handle(), milliseconds) == WAIT_OBJECT_0;
        if !ended {
            TerminateProcess(child.as_raw_handle(), 1);
        }
        GetExitCodeProcess(child.as_raw_handle(), &mut code);
        ended
    };
    assert!(ended, "{test}, {case}: still ran after 30 s");
    code.cast_signed()
}

/// `PROCESS_CREATION_MITIGATION_POLICY2_CET_USER_SHADOW_STACKS_...` of
/// winbase.h: always on, in the mode in which a mismatch is fatal only in
/// code marked compatible, and the strict mode, in which every one is
/// (https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute).
const SHADOW_STACK_ALWAYS_ON: u64 = 1 << 28;
const SHADOW_STACK_STRICT: u64 = 3 << 28;
/// `PROCESS_CREATION_MITIGATION_POLICY2_CET_DYNAMIC_APIS_OUT_OF_PROC_ONLY_ALWAYS_OFF`:
/// the process may mark its own code compatible and name addresses a
/// handler may resume at, whatever the default is.
const SETTING_ITS_OWN_CODE: u64 = 2 << 48;

/// The exit codes of a child of the shadow stack's test that ran to its
/// end, by whether its policy was in force.
const ENDED_WITHOUT: i32 = 40;
const ENDED_WITH: i32 = 41;
const ENDED_WITH_STRICT: i32 = 42;
/// Those of the child that names an address without a policy that lets it.
const NAMING_REFUSED: i32 = 43;
const NAMING_GRANTED: i32 = 44;

/// One child of the shadow stack's test: `<kind> <stack>`.
fn run_under_the_shadow_stack(case: &str) {
    let (kind, stack) = case.rsplit_once(' ').expect("a case of two parts");
    let stack = Stack::named(stack);
    match kind {
        "calls" => {
            call_a_leaf(stack);
            catch_a_panic(stack);
            enter_again(stack);
        }
        "again" => {
            resume_after_a_fault(stack, Resumption::Again);
        }
        "elsewhere" => {
            resume_after_a_fault(stack, Resumption::Elsewhere);
        }
        "elsewhere named" => {
            resume_after_a_fault(stack, Resumption::ElsewhereNamed);
        }
        "naming by default" => {
            let program = code_calling_a_leaf(stack);
            let start = program.writer.zone().executable_address(CodeOffset(0));
            let named = name_as_a_continuation_target(start as u64);
            let outside_only = shadow_stack().expect("asked for").set_from_outside_only;
            match named {
                Ok(()) => assert!(!outside_only, "granted against the policy"),
                Err(error) => {
                    assert_eq!(
                        error.raw_os_error(),
                        Some(ERROR_ACCESS_DENIED.cast_signed())
                    );
                    assert!(outside_only, "refused against the policy");
                }
            }
            std::process::exit(if outside_only {
                NAMING_REFUSED
            } else {
                NAMING_GRANTED
            });
        }
        "marked calls" => {
            let own = OwnStack::new();
            let program = code_calling_a_leaf(stack);
            mark_compatible(&program);
            let mut caught = 0;
            program.enter(&own.block(), &mut caught, &[panicking_and_catching]);
            assert_eq!(caught, 1);
        }
        "marked rewritten" => {
            let own = OwnStack::new();
            let program = code_rewriting_a_return_address(stack);
            mark_compatible(&program);
            assert_eq!(program.enter(&own.block(), &mut (), &[]), REWRITTEN);
        }
        _ => assert_eq!(rewrite_a_return_address(stack), REWRITTEN),
    }
}

type MarkCompatible = unsafe extern "system" fn(
    HANDLE,
    u16,
    *mut PROCESS_DYNAMIC_ENFORCED_ADDRESS_RANGE,
) -> windows_sys::core::BOOL;
type NameTargets = unsafe extern "system" fn(
    HANDLE,
    u16,
    *mut PROCESS_DYNAMIC_EH_CONTINUATION_TARGET,
) -> windows_sys::core::BOOL;

/// A function of kernel32.dll that Windows 10 got after its first version
/// 2004, `None` before: looked up, since an import would keep the whole
/// test binary from starting there. `name` ends with a zero.
fn late_function(name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: both names end with a zero, and kernel32.dll is loaded in
    // every process and never unloaded.
    unsafe {
        let library = GetModuleHandleW(windows_sys::core::w!("kernel32.dll"));
        GetProcAddress(library, name.as_ptr().cast())
    }
}

/// `SetProcessDynamicEnforcedCetCompatibleRanges`
/// (https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessdynamicenforcedcetcompatibleranges).
fn marking_function() -> Option<MarkCompatible> {
    let function = late_function(c"SetProcessDynamicEnforcedCetCompatibleRanges")?;
    // SAFETY: the function has the type its page gives.
    Some(unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, MarkCompatible>(function)
    })
}

/// `SetProcessDynamicEHContinuationTargets`
/// (https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setprocessdynamicehcontinuationtargets).
fn naming_function() -> Option<NameTargets> {
    let function = late_function(c"SetProcessDynamicEHContinuationTargets")?;
    // SAFETY: the function has the type its page gives.
    Some(unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, NameTargets>(function)
    })
}

/// Names `address` as one at which a handler may resume a thread.
fn name_as_a_continuation_target(address: u64) -> std::io::Result<()> {
    let name = naming_function().expect("the parent asked for it");
    let mut target = PROCESS_DYNAMIC_EH_CONTINUATION_TARGET {
        TargetAddress: usize::try_from(address).expect("64 bits"),
        Flags: usize::try_from(DYNAMIC_EH_CONTINUATION_TARGET_ADD).expect("small"),
    };
    // SAFETY: the call reads and writes the one target it is given.
    let named = unsafe { name(GetCurrentProcess(), 1, &mut target) };
    if named == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Marks the program's zone as code compatible with the shadow stack.
fn mark_compatible(program: &Program) {
    let mark = marking_function().expect("the parent asked for it");
    let zone = program.writer.zone();
    let mut range = PROCESS_DYNAMIC_ENFORCED_ADDRESS_RANGE {
        BaseAddress: zone.executable_address(CodeOffset(0)),
        Size: program.writer.committed(),
        Flags: DYNAMIC_ENFORCED_ADDRESS_RANGE_ADD,
    };
    // SAFETY: the call reads and writes the one range it is given, whose
    // addresses are the zone's own.
    let marked = unsafe { mark(GetCurrentProcess(), 1, &mut range) };
    assert!(marked != 0, "{}", std::io::Error::last_os_error());
}

/// The hardware's shadow stack (CET) holds a copy of every return address
/// in memory of its own.
#[test]
fn the_shadow_stack_accepts_the_own_stack() {
    if let Some(case) = child_case() {
        let policy = shadow_stack().expect("the parent asked for a policy it knows");
        run_under_the_shadow_stack(&case);
        std::process::exit(match (policy.in_force, policy.strict) {
            (false, _) => ENDED_WITHOUT,
            (true, false) => ENDED_WITH,
            (true, true) => ENDED_WITH_STRICT,
        });
    }
    if shadow_stack().is_none() {
        println!("skipped: this Windows knows no policy of the shadow stack");
        return;
    }
    for (policy, ended_with) in [
        (SHADOW_STACK_ALWAYS_ON, ENDED_WITH),
        (SHADOW_STACK_STRICT, ENDED_WITH_STRICT),
    ] {
        let ended = |kind: &str, stack: &Stack, policy: u64| {
            let case = format!("{kind} {stack:?}");
            let code = run_child_with_policy(
                "windows::the_shadow_stack_accepts_the_own_stack",
                &case,
                policy,
            );
            println!("policy {policy:#x}, {case}: {code:#x}");
            code
        };
        let calls: Vec<i32> = Stack::ALL
            .iter()
            .map(|stack| ended("calls", stack, policy))
            .collect();
        // A processor without it runs every child without.
        let in_force = calls[0] != ENDED_WITHOUT;
        let ran = if in_force { ended_with } else { ENDED_WITHOUT };
        let fatal = if in_force {
            STATUS_STACK_BUFFER_OVERRUN
        } else {
            ran
        };
        assert!(calls.iter().all(|code| *code == ran), "{calls:x?}");
        if in_force && naming_function().is_some() {
            // Windows' pages give no default, so another build's may
            // differ: the child holds the answer to its policy's flag, and
            // the line above says which it met.
            let answer = ended("naming by default", &Stack::Thread, policy);
            assert!(
                [NAMING_REFUSED, NAMING_GRANTED].contains(&answer),
                "{answer:#x}"
            );
        } else {
            println!("skipped: naming an address by default");
        }
        for stack in Stack::ALL {
            assert_eq!(ended("again", stack, policy), ran, "{stack:?}");
            // Windows checks the address a handler sends the thread to, in
            // either mode, unless it was named (below).
            assert_eq!(ended("elsewhere", stack, policy), fatal, "{stack:?}");
            // The default mode ends the process for a rewritten address in
            // code marked compatible only.
            let rewritten = if policy == SHADOW_STACK_STRICT {
                fatal
            } else {
                ran
            };
            assert_eq!(ended("rewritten", stack, policy), rewritten, "{stack:?}");
            // Windows' pages do not say what these calls answer where no
            // shadow stack is in force.
            let own_settings = policy | SETTING_ITS_OWN_CODE;
            if in_force && marking_function().is_some() {
                let marked = |kind| ended(kind, stack, own_settings);
                assert_eq!(marked("marked calls"), ran, "{stack:?}");
                assert_eq!(marked("marked rewritten"), fatal, "{stack:?}");
            } else {
                println!("skipped for {stack:?}: code marked compatible");
            }
            if in_force && naming_function().is_some() {
                let named = ended("elsewhere named", stack, own_settings);
                assert_eq!(named, ran, "{stack:?}");
            } else {
                println!("skipped for {stack:?}: a named address to resume at");
            }
        }
    }
}

/// The debugged child: code that stops at a breakpoint with its zone's and
/// its stack's addresses in registers.
fn stop_at_a_breakpoint(stack: Stack) {
    let own = OwnStack::new();
    let mut code = Code::entered(stack);
    code.push_word();
    code.load(RBX, word::PUSHED);
    code.load(RSI, word::OWN_LOW);
    code.load(RDI, word::OWN_HIGH);
    code.assembler.load_code_address(R13);
    code.raw(BREAKPOINT);
    code.assembler.pop(RAX);
    code.assembler.add_immediate(RAX, 1);
    code.leave();
    let program = code.finish();
    let answer = program.enter(&own.block(), &mut (), &[]);
    assert_eq!(answer, PUSHED_WORD + 1);
}

/// What the debugger saw of its child.
#[derive(Default, Debug)]
struct Debugged {
    breakpoints: usize,
    steps: usize,
    exit_code: Option<u32>,
}

/// The context of the thread `thread` of a stopped child, and its handle.
fn stopped_context(thread: u32) -> (OwnedHandle, Context) {
    let mut context = Context::to_read();
    // SAFETY: the debugger may open its child's threads; the handle is
    // owned from here on, and the call fills the context it is given.
    let handle = unsafe {
        let handle = OpenThread(THREAD_GET_CONTEXT | THREAD_SET_CONTEXT, 0, thread);
        assert!(!handle.is_null(), "{}", std::io::Error::last_os_error());
        assert!(GetThreadContext(handle, &mut context.0) != 0);
        OwnedHandle::from_raw_handle(handle)
    };
    (handle, context)
}

/// The word at `address` of the process `process`.
fn word_of_process(process: HANDLE, address: u64) -> u64 {
    let mut read = 0u64;
    // SAFETY: the call writes the eight bytes it is given, and refuses an
    // address the process has nothing at.
    let answered = unsafe {
        ReadProcessMemory(
            process,
            std::ptr::without_provenance(usize::try_from(address).expect("64 bits")),
            std::ptr::addr_of_mut!(read).cast(),
            size_of::<u64>(),
            std::ptr::null_mut(),
        )
    };
    assert!(answered != 0, "{}", std::io::Error::last_os_error());
    read
}

/// A debugger's main loop
/// (https://learn.microsoft.com/en-us/windows/win32/debug/writing-the-debugger-s-main-loop):
/// at the child's own breakpoint it reads the stopped code's registers and
/// stack, steps one instruction and lets the child go on.
#[test]
fn a_debugger_stops_the_code_and_lets_it_go_on() {
    const TRAP_FLAG: u32 = 1 << 8;
    let test = "windows::a_debugger_stops_the_code_and_lets_it_go_on";
    if let Some(case) = child_case() {
        stop_at_a_breakpoint(Stack::named(&case));
        return;
    }
    for stack in Stack::ALL {
        let mut child = Command::new(std::env::current_exe().expect("the test binary"))
            .args(arguments_of(test))
            .env(CASE, format!("{stack:?}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(DEBUG_ONLY_THIS_PROCESS)
            .spawn()
            .expect("a child");
        let started = Instant::now();
        let mut seen = Debugged::default();
        while seen.exit_code.is_none() {
            let left = CHILD_TIME.saturating_sub(started.elapsed());
            // SAFETY: plain data, for which all-zero is a valid value.
            let mut event: DEBUG_EVENT = unsafe { zeroed() };
            let milliseconds = u32::try_from(left.as_millis()).expect("small");
            // SAFETY: the call fills the event it is given; this thread
            // started the child, as it has to.
            if unsafe { WaitForDebugEvent(&mut event, milliseconds) } == 0 {
                child.kill().expect("our own child");
                panic!("{stack:?}: no debug event within 30 s, {seen:?}");
            }
            let mut answer = DBG_CONTINUE;
            match event.dwDebugEventCode {
                CREATE_PROCESS_DEBUG_EVENT => {
                    // SAFETY: the event is of this kind, and its file is
                    // the debugger's to close.
                    drop(unsafe { OwnedHandle::from_raw_handle(event.u.CreateProcessInfo.hFile) });
                }
                LOAD_DLL_DEBUG_EVENT => {
                    // SAFETY: as above.
                    let file = unsafe { event.u.LoadDll.hFile };
                    if !file.is_null() {
                        // SAFETY: as above.
                        drop(unsafe { OwnedHandle::from_raw_handle(file) });
                    }
                }
                EXIT_PROCESS_DEBUG_EVENT => {
                    // SAFETY: the event is of this kind.
                    seen.exit_code = Some(unsafe { event.u.ExitProcess.dwExitCode });
                }
                EXCEPTION_DEBUG_EVENT => {
                    // SAFETY: the event is of this kind.
                    let record = unsafe { event.u.Exception.ExceptionRecord };
                    let (thread, mut context) = stopped_context(event.dwThreadId);
                    let registers = context.0;
                    let own = registers.Rsi..registers.Rdi;
                    let code = registers.R13..registers.R13 + (1 << 16);
                    match record.ExceptionCode {
                        // The loader's breakpoint comes first, with other
                        // registers.
                        EXCEPTION_BREAKPOINT if registers.Rbx == PUSHED_WORD => {
                            seen.breakpoints += 1;
                            assert!(code.contains(&registers.Rip), "{stack:?}");
                            assert_eq!(own.contains(&registers.Rsp), *stack != Stack::Thread);
                            assert_eq!(
                                word_of_process(child.as_raw_handle(), registers.Rsp),
                                PUSHED_WORD,
                                "{stack:?}"
                            );
                            context.0.EFlags |= TRAP_FLAG;
                            // SAFETY: the thread is stopped, and the
                            // context is its own but for the trap flag.
                            let set =
                                unsafe { SetThreadContext(thread.as_raw_handle(), &context.0) };
                            assert!(set != 0, "{}", std::io::Error::last_os_error());
                        }
                        EXCEPTION_BREAKPOINT => {}
                        EXCEPTION_SINGLE_STEP => {
                            seen.steps += 1;
                            assert!(code.contains(&registers.Rip), "{stack:?}");
                            assert_eq!(registers.Rax, PUSHED_WORD, "{stack:?}: the pop ran");
                        }
                        _ => answer = DBG_EXCEPTION_NOT_HANDLED,
                    }
                }
                _ => {}
            }
            // SAFETY: the event is the one just waited for.
            let went_on =
                unsafe { ContinueDebugEvent(event.dwProcessId, event.dwThreadId, answer) };
            assert!(went_on != 0, "{}", std::io::Error::last_os_error());
        }
        child.wait().expect("our own child");
        assert_eq!(
            (seen.breakpoints, seen.steps, seen.exit_code),
            (1, 1, Some(0)),
            "{stack:?}"
        );
    }
}

/// What the sampled thread shares with its sampler.
struct Sampled {
    calls: u64,
}

static STOP: AtomicBool = AtomicBool::new(false);
/// The leaf calls the sampled thread made so far.
static CALLS: AtomicU64 = AtomicU64::new(0);

/// The bytes the sampled thread keeps above its code's frames, and how far
/// below its stack's end a walk stops: no function between them has a
/// larger frame, so an unwind started from a wrong return address reads
/// nothing past the stack.
const PADDING: usize = 256 << 10;
const WALK_MARGIN: u64 = 128 << 10;

/// How one sample was found.
#[derive(Default, Debug)]
struct Samples {
    /// Stopped in the zone's code.
    in_code: usize,
    /// Stopped in Rust, on the thread's stack.
    in_leaf: usize,
    /// Stopped with the stack pointer in the own stack.
    on_own_stack: usize,
    /// Of those in Rust, the walks that came to the zone's code.
    reached_code: usize,
    /// The walks that went on past the code to a function that has unwind
    /// data.
    passed_code: usize,
    /// The walks from the own stack that went on past its end.
    past_own_stack: usize,
    deepest: usize,
}

/// The word the sampled code pushes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pushed {
    /// One that is no address.
    Word,
    /// An address in a function whose frame is larger than what lies above
    /// the own stack's outermost frame, as a stale return address is one.
    Address,
}

/// How far a sampler walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Walker {
    /// Takes the innermost function alone for a leaf function, ends at any
    /// other without unwind data, and reads only within the thread's two
    /// stacks, which it knows.
    Knowing,
    /// Knows nothing of the stacks and takes every function without unwind
    /// data for a leaf function; ends at the return address 0, which a
    /// thread's outermost frame has.
    ToZero,
    /// The same without an end but the bound on its frames.
    Bounded,
}

/// Walks a suspended thread as a sampling profiler does: by the functions'
/// unwind data, a function without any taken for a leaf function whose
/// return address is on top of the stack
/// (https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64,
/// "Unwind procedure"), as far as `walker` goes. A walker other than
/// `Knowing` may read where nothing is mapped: it runs in a child.
fn walk(
    walker: Walker,
    context: &mut Context,
    stacks: &[Range<u64>; 2],
    code: &Range<u64>,
    seen: &mut Samples,
) {
    const FRAMES: usize = 64;
    let readable = |address: u64, margin: u64| {
        walker != Walker::Knowing
            || stacks
                .iter()
                .any(|stack| stack.start <= address && address + margin <= stack.end)
    };
    let mut came_to_code = false;
    let mut on_own_stack = stacks[0].contains(&context.0.Rsp);
    BEGAN_ON_OWN_STACK.store(on_own_stack, Ordering::Relaxed);
    for frame in 0..FRAMES {
        if on_own_stack && context.0.Rsp > stacks[0].end {
            seen.past_own_stack += 1;
            on_own_stack = false;
        }
        seen.deepest = seen.deepest.max(frame);
        let address = context.0.Rip;
        if walker == Walker::ToZero && address == 0 {
            return;
        }
        let mut image = 0;
        // SAFETY: the call reads the tables of the loaded images; the
        // suspended thread holds no lock of theirs, as neither its code nor
        // its leaf loads or unwinds anything.
        let entry = unsafe { RtlLookupFunctionEntry(address, &mut image, std::ptr::null_mut()) };
        if code.contains(&address) {
            came_to_code = true;
            seen.reached_code += usize::from(frame > 0);
        } else if came_to_code && !entry.is_null() {
            seen.passed_code += 1;
            came_to_code = false;
        }
        if entry.is_null() {
            if (walker == Walker::Knowing && frame > 0) || !readable(context.0.Rsp, 8) {
                return;
            }
            // SAFETY: for `Knowing` the word lies within one of the two
            // stacks, both mapped, and the thread that writes them is
            // suspended. For the others it may not: the volatile read then
            // answers what lies there or faults, which ends the child.
            context.0.Rip = unsafe {
                std::ptr::with_exposed_provenance::<u64>(
                    usize::try_from(context.0.Rsp).expect("64 bits"),
                )
                .read_volatile()
            };
            context.0.Rsp += 8;
            continue;
        }
        // SAFETY: the entry is one of a loaded image, whose unwind data
        // lies at the address it names in that image; its fourth byte's low
        // half is the frame register's number, 0 for none.
        let frame_register = unsafe {
            let unwind = image + u64::from((*entry).Anonymous.UnwindInfoAddress);
            std::ptr::with_exposed_provenance::<u8>(usize::try_from(unwind).expect("64 bits") + 3)
                .read()
                & 0xF
        };
        let frame_pointer = match frame_register {
            0 => context.0.Rsp,
            number => context.register(usize::from(number)),
        };
        if !readable(context.0.Rsp, WALK_MARGIN) || !readable(frame_pointer, WALK_MARGIN) {
            return;
        }
        let (mut handler_data, mut establisher) = (std::ptr::null_mut(), 0);
        // SAFETY: the entry is the function's at `address`, the context is
        // this walk's own copy, and what the unwind reads lies within the
        // stacks (the checks above) or, for a walker without them, is read
        // or faults in a child as above.
        unsafe {
            RtlVirtualUnwind(
                UNW_FLAG_NHANDLER,
                image,
                address,
                entry,
                &mut context.0,
                &mut handler_data,
                &mut establisher,
                std::ptr::null_mut(),
            );
        }
    }
}

/// Code that alternates between the stacks until its leaf says to stop: on
/// its own it pushes and pops, and it answers how often a word it popped
/// was not the one it pushed.
fn code_alternating(stack: Stack) -> Program {
    let mut code = Code::entered(stack);
    code.assembler.move_immediate(RBX, 0);
    code.assembler.move_immediate(R14, 0);
    code.load(R15, word::PUSHED);
    let head = code.assembler.label();
    code.assembler.bind(head);
    code.push_word();
    code.assembler.move_immediate(R10, 16);
    let inner = code.assembler.label();
    code.assembler.bind(inner);
    code.assembler.push(R10);
    code.assembler.pop(R11);
    code.assembler.add_immediate(R10, -1);
    code.assembler.compare_immediate(R10, 0);
    code.assembler.jump_if(Condition::NotEqual, inner);
    code.call_leaf(0, RBX, RBX);
    code.assembler.pop(R13);
    code.assembler.xor(R13, R15);
    code.assembler.or_register(R14, R13);
    code.assembler.add_immediate(RBX, 1);
    code.assembler.compare_immediate(RAX, 0);
    code.assembler.jump_if(Condition::NotEqual, head);
    code.store(word::EXTRA, RBX);
    code.assembler.move_register(RAX, R14);
    code.leave();
    code.finish()
}

const SAMPLES: usize = 1_000;
/// How long a sampler goes on for `SAMPLES` samples: on a busy machine the
/// sampled thread may run too seldom for them all.
const SAMPLING_TIME: Duration = Duration::from_secs(5);
/// How long it goes on until it has met the thread everywhere it runs.
const MEETING_TIME: Duration = Duration::from_secs(20);
/// How long it waits for the sampled thread to run once.
const SAMPLE_TIME: Duration = Duration::from_secs(10);

/// Runs `body` below `PADDING` bytes of zeros on the thread's stack.
#[inline(never)]
fn below_zeros<T>(body: impl FnOnce() -> T) -> T {
    let padding = std::hint::black_box([0u8; PADDING]);
    let answer = body();
    std::hint::black_box(&padding);
    answer
}

/// A function whose frame is 4 KiB large at least.
#[inline(never)]
fn with_a_large_frame() -> u64 {
    std::hint::black_box([1u64; 512]).iter().sum()
}

/// The address in `with_a_large_frame` where its frame stands: past the
/// prologue, whose size its unwind data give.
fn address_past_a_large_frame() -> u64 {
    std::hint::black_box(with_a_large_frame());
    let start = (with_a_large_frame as fn() -> u64) as usize as u64;
    let mut image = 0;
    // SAFETY: the entry of a function of this image, whose unwind data lie
    // at the address it names in the image; the second byte is the
    // prologue's size.
    unsafe {
        let entry = RtlLookupFunctionEntry(start, &mut image, std::ptr::null_mut());
        assert!(!entry.is_null(), "it has a frame and so unwind data");
        let unwind = image + u64::from((*entry).Anonymous.UnwindInfoAddress);
        let prologue =
            std::ptr::with_exposed_provenance::<u8>(usize::try_from(unwind).expect("64 bits") + 1)
                .read();
        image + u64::from((*entry).BeginAddress) + u64::from(prologue)
    }
}

/// Samples a thread that alternates between `stack` and its leaf, and
/// checks that its code computed right.
fn sample(stack: Stack, walker: Walker, pushed: Pushed) {
    fn leaf(sampled: &mut Sampled, _: [u64; 3]) -> u64 {
        sampled.calls += 1;
        CALLS.store(sampled.calls, Ordering::Relaxed);
        u64::from(!STOP.load(Ordering::Relaxed))
    }
    STOP.store(false, Ordering::Relaxed);
    CALLS.store(0, Ordering::Relaxed);
    let (addresses, given) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            below_zeros(|| {
                let own = OwnStack::new();
                let program = code_alternating(stack);
                addresses
                    .send((
                        [own.low()..own.high(), thread_stack()],
                        code_range(&program),
                    ))
                    .expect("the sampler waits");
                let word = match pushed {
                    Pushed::Word => PUSHED_WORD,
                    Pushed::Address => address_past_a_large_frame(),
                };
                let block = own.block_from(own.high() - OwnStack::ABOVE_TOP as u64, word);
                let mut sampled = Sampled { calls: 0 };
                let wrong = program.enter(&block, &mut sampled, &[leaf]);
                (wrong, block.get(word::EXTRA), sampled.calls)
            })
        })
        .expect("a thread");
    let (stacks, code) = given.recv().expect("the thread starts");
    if walker != Walker::Knowing {
        end_at_a_fault_of_the_walk(&stacks);
    }
    let mut seen = Samples::default();
    let started = Instant::now();
    let mut taken = 0;
    // As many as it takes to meet the thread in its code, in its leaf and
    // on its own stack, where it has one -- an address pushed there leading
    // the walk past its end --, even on a machine so busy that this takes
    // longer.
    let met = |seen: &Samples| {
        seen.in_code > 0
            && seen.reached_code > 0
            && (stack == Stack::Thread
                || seen.on_own_stack > 0 && (pushed == Pushed::Word || seen.past_own_stack > 0))
    };
    while (taken < SAMPLES && started.elapsed() < SAMPLING_TIME)
        || (!met(&seen) && started.elapsed() < MEETING_TIME)
    {
        // A thread suspended again before it ran would answer the same
        // sample: it goes on to its next leaf call first, and then for
        // a while that differs from sample to sample.
        let calls = CALLS.load(Ordering::Relaxed);
        let waiting = Instant::now();
        while CALLS.load(Ordering::Relaxed) == calls {
            assert!(waiting.elapsed() < SAMPLE_TIME, "{stack:?}: {seen:?}");
            std::thread::yield_now();
        }
        for _ in 0..taken % 61 {
            std::hint::spin_loop();
        }
        let mut context = Context::to_read();
        // SAFETY: the handle is the running thread's, which only this
        // one suspends. Until it is resumed nothing here allocates or
        // takes a lock the thread could hold: its code and its leaf
        // take none. The context asks for the thread's registers, whose
        // answer also waits for the suspension to be complete.
        unsafe {
            assert!(SuspendThread(thread.as_raw_handle()) != u32::MAX);
            let read = GetThreadContext(thread.as_raw_handle(), &mut context.0);
            if read != 0 {
                if code.contains(&context.0.Rip) {
                    seen.in_code += 1;
                } else {
                    seen.in_leaf += 1;
                }
                seen.on_own_stack += usize::from(stacks[0].contains(&context.0.Rsp));
                walk(walker, &mut context, &stacks, &code, &mut seen);
            }
            assert!(ResumeThread(thread.as_raw_handle()) != u32::MAX);
            assert!(read != 0);
        }
        taken += 1;
    }
    STOP.store(true, Ordering::Relaxed);
    let (wrong, rounds, calls) = thread.join().expect("the sampled thread ends");
    println!("{stack:?}, {walker:?}: {taken} samples, {seen:?}, {calls} calls");
    assert_eq!((wrong, rounds), (0, calls), "{stack:?}");
    assert!(met(&seen), "{stack:?}: {seen:?}");
    assert!(stack != Stack::Thread || seen.on_own_stack == 0);
}

#[test]
fn a_sampler_walks_a_thread_on_its_own_stack() {
    for stack in Stack::ALL {
        sample(*stack, Walker::Knowing, Pushed::Word);
    }
}

/// The ends of the own and of the thread's stack, for `end_the_child`.
static STACK_ENDS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

/// The exit code of a child whose walk read where nothing is mapped.
const WALK_FAULTED: i32 = 78;
/// The same for a walk that began on the own stack.
const WALK_FAULTED_FROM_OWN_STACK: i32 = 79;

/// Whether the walk now under way began on the own stack.
static BEGAN_ON_OWN_STACK: AtomicBool = AtomicBool::new(false);

/// Has a fault of the walk end this child with one of the codes above.
fn end_at_a_fault_of_the_walk(stacks: &[Range<u64>; 2]) {
    for (end, stack) in STACK_ENDS.iter().zip(stacks) {
        end.store(stack.end, Ordering::Relaxed);
    }
    // SAFETY: the handler is a function of the type asked for.
    unsafe { AddVectoredExceptionHandler(1, Some(end_the_child)) };
}

/// Says where the walk read, and ends the process.
unsafe extern "system" fn end_the_child(exception: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows hands a handler a valid pointer to the record.
    let record = unsafe { &*(*exception).ExceptionRecord };
    // A guard page is what lies behind where another thread's stack does.
    if ![EXCEPTION_ACCESS_VIOLATION, STATUS_GUARD_PAGE_VIOLATION].contains(&record.ExceptionCode) {
        return 0;
    }
    let read = record.ExceptionInformation[1] as u64;
    let past = |end: &AtomicU64| read.wrapping_sub(end.load(Ordering::Relaxed)).cast_signed();
    let [own, thread] = &STACK_ENDS;
    eprintln!(
        "the walk faulted {} bytes past the own stack's end, {} past the thread's",
        past(own),
        past(thread)
    );
    std::process::exit(if BEGAN_ON_OWN_STACK.load(Ordering::Relaxed) {
        WALK_FAULTED_FROM_OWN_STACK
    } else {
        WALK_FAULTED
    })
}

/// A walk by the documented rule alone takes the own stack's words for
/// return addresses. Begun there, it ends well by construction where none
/// is an address and zeros lie above the outermost frame. The zeros do not
/// end one that meets an address in a function with a frame: it adds the
/// frame's size and goes on past them, here past the stack's end, where it
/// faults or not by what is mapped. A walk begun on the thread's stack
/// depends on what the callers left there, and one without an end runs past
/// whichever stack it is on: neither is pinned.
#[test]
fn a_sampler_that_knows_no_stack_of_ours() {
    const CASES: [(Walker, Pushed); 3] = [
        (Walker::ToZero, Pushed::Word),
        (Walker::ToZero, Pushed::Address),
        (Walker::Bounded, Pushed::Word),
    ];
    let named = |(walker, pushed): (Walker, Pushed)| format!("{walker:?} {pushed:?}");
    if let Some(case) = child_case() {
        let (set_up, stack) = case.rsplit_once(' ').expect("a set-up and a stack");
        let (walker, pushed) = CASES
            .into_iter()
            .find(|case| named(*case) == set_up)
            .expect("one of the cases");
        sample(Stack::named(stack), walker, pushed);
        return;
    }
    for stack in Stack::ALL {
        for case in CASES {
            let set_up = named(case);
            let (status, errors) = run_child(
                "windows::a_sampler_that_knows_no_stack_of_ours",
                &format!("{set_up} {stack:?}"),
            );
            println!("{set_up} {stack:?}: {status}, {errors}");
            let faulted = status.code();
            assert!(
                status.success()
                    || faulted == Some(WALK_FAULTED)
                    || faulted == Some(WALK_FAULTED_FROM_OWN_STACK)
                        && case != (Walker::ToZero, Pushed::Word),
                "{set_up} {stack:?}: {status}, {errors}"
            );
        }
    }
}
