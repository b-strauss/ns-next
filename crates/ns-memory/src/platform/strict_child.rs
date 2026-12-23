//! A child process created under Windows' strict shadow stack, for tests:
//! `std` creates a process without a mitigation policy, and a policy that
//! was not asked for at the creation cannot be switched on later.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Output};

use windows_sys::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
    WaitForSingleObject,
};
use windows_sys::core::BOOL;

/// `PROCESS_CREATION_MITIGATION_POLICY2_CET_USER_SHADOW_STACKS_STRICT_MODE`,
/// a bit pattern of the second of a policy's two words
/// (https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute).
const SHADOW_STACKS_STRICT_MODE: u64 = 3 << 28;

/// `USER_CET_ENVIRONMENT_WIN32_PROCESS`, an ordinary process
/// (https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-isusercetavailableinenvironment).
const ORDINARY_PROCESS: u32 = 0;

/// Whether the processor and this Windows give a process a shadow stack.
/// `IsUserCetAvailableInEnvironment` is looked up at run time, since
/// `kernel32.dll` exports it from build 20348 on only.
fn a_process_can_have_a_shadow_stack() -> bool {
    let module = wide("kernel32.dll".as_ref());
    // SAFETY: the name is a terminated UTF-16 string; the module is loaded
    // into every Win32 process, and the handle is not freed.
    let module = unsafe { GetModuleHandleW(module.as_ptr()) };
    if module.is_null() {
        return false;
    }
    // SAFETY: the name is a terminated C string, the module is live.
    let function =
        unsafe { GetProcAddress(module, c"IsUserCetAvailableInEnvironment".as_ptr().cast()) };
    let Some(function) = function else {
        return false;
    };
    // SAFETY: the address is the export of that name, whose signature the
    // Windows SDK declares as this type.
    let is_available = unsafe {
        std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(u32) -> BOOL,
        >(function)
    };
    // SAFETY: the call takes a number and reads nothing else.
    unsafe { is_available(ORDINARY_PROCESS) != 0 }
}

/// `text` as the system's calls take it: UTF-16, ended by a zero.
fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// The command line of `command`, every word in quotes.
fn command_line(command: &Command) -> Vec<u16> {
    let mut line = OsString::new();
    for word in std::iter::once(command.get_program()).chain(command.get_args()) {
        let text = word.to_string_lossy();
        // Either would need the escapes `CommandLineToArgvW` undoes.
        assert!(
            !text.contains('"') && !text.ends_with('\\'),
            "a word this helper does not quote: {text}"
        );
        line.push("\"");
        line.push(word);
        line.push("\" ");
    }
    wide(&line)
}

/// This process's environment with the changes `command` makes to it.
fn environment(command: &Command) -> Vec<u16> {
    let changes: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    let kept = std::env::vars_os().filter(|(name, _)| {
        !changes
            .iter()
            .any(|(changed, _)| changed.eq_ignore_ascii_case(name))
    });
    let set = changes
        .iter()
        .filter_map(|(name, value)| Some((name.to_os_string(), (*value)?.to_os_string())));
    let mut block = Vec::new();
    for (mut entry, value) in kept.chain(set) {
        entry.push("=");
        entry.push(value);
        block.extend(wide(&entry));
    }
    block.push(0);
    block
}

/// Runs `command` -- its program, a path, its arguments and its changes to
/// the environment -- in a process under a strict shadow stack, and answers
/// what it wrote and how it ended; `None` where no process can have a
/// shadow stack.
pub fn output_under_a_strict_shadow_stack(command: &Command) -> Option<Output> {
    if !a_process_can_have_a_shadow_stack() {
        return None;
    }
    let (mut output, output_end) = std::io::pipe().expect("a pipe");
    let (mut errors, errors_end) = std::io::pipe().expect("a pipe");
    let handles: [HANDLE; 2] = [output_end.as_raw_handle(), errors_end.as_raw_handle()];
    for handle in handles {
        // SAFETY: the handle is a pipe's of this function's, open here.
        let inherited =
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
        assert!(inherited != 0, "{}", std::io::Error::last_os_error());
    }
    let process = create(command, &handles);
    // The child's copies are the only ones left, so the pipes end with it.
    drop((output_end, errors_end));
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        errors.read_to_end(&mut bytes).expect("read");
        bytes
    });
    let mut written = Vec::new();
    output.read_to_end(&mut written).expect("read");
    let mut code = 0;
    // SAFETY: the handle is the child's, open until the end of this call,
    // and the code is written into a local.
    let ended = unsafe {
        WaitForSingleObject(process.as_raw_handle(), INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(process.as_raw_handle(), &mut code) != 0
    };
    assert!(ended, "{}", std::io::Error::last_os_error());
    Some(Output {
        status: ExitStatus::from_raw(code),
        stdout: written,
        stderr: reader.join().expect("the reader"),
    })
}

/// Creates the process of `command` under the strict policy, `handles` its
/// standard output and standard error and the only ones it inherits.
fn create(command: &Command, handles: &[HANDLE; 2]) -> OwnedHandle {
    let program = wide(command.get_program());
    let mut line = command_line(command);
    let environment = environment(command);
    let policies = [0u64, SHADOW_STACKS_STRICT_MODE];
    // SAFETY: plain data, for which all-zero is a valid value.
    let mut startup: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    startup.StartupInfo.cb = u32::try_from(size_of::<STARTUPINFOEXW>()).expect("small");
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdOutput = handles[0];
    startup.StartupInfo.hStdError = handles[1];
    let mut bytes = 0;
    // SAFETY: without a list the call only writes the size it needs.
    unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), 2, 0, &mut bytes) };
    let mut attributes = vec![0u64; bytes.div_ceil(8)];
    startup.lpAttributeList = attributes.as_mut_ptr().cast();
    // SAFETY: plain data, for which all-zero is a valid value.
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the list is `bytes` long, and it, the policies, the handles
    // and every string, each ending in a zero, outlive the calls that read
    // them.
    let created = unsafe {
        InitializeProcThreadAttributeList(startup.lpAttributeList, 2, 0, &mut bytes) != 0
            && UpdateProcThreadAttribute(
                startup.lpAttributeList,
                0,
                PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY as usize,
                policies.as_ptr().cast(),
                size_of_val(&policies),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) != 0
            && UpdateProcThreadAttribute(
                startup.lpAttributeList,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                handles.as_ptr().cast(),
                size_of_val(handles),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) != 0
            && CreateProcessW(
                program.as_ptr(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                environment.as_ptr().cast(),
                std::ptr::null(),
                std::ptr::addr_of!(startup.StartupInfo),
                &mut process,
            ) != 0
    };
    assert!(created, "{}", std::io::Error::last_os_error());
    // SAFETY: the list was initialized above and is not used again; both
    // handles are this process's own, answered just now.
    unsafe {
        DeleteProcThreadAttributeList(startup.lpAttributeList);
        drop(OwnedHandle::from_raw_handle(process.hThread));
        OwnedHandle::from_raw_handle(process.hProcess)
    }
}
