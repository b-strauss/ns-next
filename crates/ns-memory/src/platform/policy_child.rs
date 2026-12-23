//! A child process created under an exploit mitigation policy, for tests:
//! `std` creates a process without one, and a shadow stack that was not
//! asked for at the creation cannot be switched on later.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Output};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, InitializeProcThreadAttributeList,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows_sys::core::BOOL;

/// `PROCESS_CREATION_MITIGATION_POLICY2_CET_USER_SHADOW_STACKS_...` of
/// winbase.h, bits of the second of a policy's two words: always on, in the
/// mode in which a mismatch is fatal only in code marked compatible, and
/// the strict mode, in which every one is
/// (https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute).
pub const SHADOW_STACK_ALWAYS_ON: u64 = 1 << 28;
pub const SHADOW_STACK_STRICT: u64 = 3 << 28;

/// `USER_CET_ENVIRONMENT_WIN32_PROCESS`, an ordinary process
/// (https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-isusercetavailableinenvironment).
const ORDINARY_PROCESS: u32 = 0;

/// Whether the processor and this Windows give a process a shadow stack.
/// `IsUserCetAvailableInEnvironment` is looked up at run time, since
/// `kernel32.dll` exports it from build 20348 on only.
pub fn a_process_can_have_a_shadow_stack() -> bool {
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

/// Every byte `pipe` brings until its end, read on a thread of its own, so
/// that whoever waits for them can stop waiting: a process the child
/// started may hold the pipe open after the child.
fn read_apart(mut pipe: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).expect("read");
        // The receiver is gone when the child took too long.
        let _ = sender.send(bytes);
    });
    receiver
}

/// Runs `command` -- its program, a path, its arguments and its changes to
/// the environment -- in a process whose mitigation policy is `policy`, the
/// second word of the two a policy has, and answers what it wrote and how
/// it ended; `None` when it, or what it writes, takes longer than `limit`,
/// at which it is ended.
pub fn output_under_a_policy(command: &Command, policy: u64, limit: Duration) -> Option<Output> {
    let started = Instant::now();
    let (output, output_end) = std::io::pipe().expect("a pipe");
    let (errors, errors_end) = std::io::pipe().expect("a pipe");
    let handles: [HANDLE; 2] = [output_end.as_raw_handle(), errors_end.as_raw_handle()];
    for handle in handles {
        // SAFETY: the handle is a pipe's of this function's, open here.
        let inherited =
            unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
        assert!(inherited != 0, "{}", std::io::Error::last_os_error());
    }
    let process = create(command, policy, &handles);
    // The child's copies are the only ones left, so the pipes end with it.
    drop((output_end, errors_end));
    let (output, errors) = (read_apart(output), read_apart(errors));
    let milliseconds = u32::try_from(limit.as_millis()).expect("a limit of days at most");
    let ends_within = || {
        // SAFETY: the handle is the child's, open until the end of the call.
        unsafe { WaitForSingleObject(process.as_raw_handle(), milliseconds) == WAIT_OBJECT_0 }
    };
    if !ends_within() {
        // SAFETY: the handle is the child's, which is ours to end.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        assert!(ends_within(), "a child that cannot be ended");
        return None;
    }
    let mut code = 0;
    // SAFETY: the handle is the child's, and the code is written into a
    // local.
    let answered = unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) };
    assert!(answered != 0, "{}", std::io::Error::last_os_error());
    let written = |pipe: Receiver<Vec<u8>>| {
        pipe.recv_timeout(limit.saturating_sub(started.elapsed()))
            .ok()
    };
    Some(Output {
        status: ExitStatus::from_raw(code),
        stdout: written(output)?,
        stderr: written(errors)?,
    })
}

/// Creates the process of `command` under `policy`, `handles` its
/// standard output and standard error and the only ones it inherits.
fn create(command: &Command, policy: u64, handles: &[HANDLE; 2]) -> OwnedHandle {
    let program = wide(command.get_program());
    let mut line = command_line(command);
    let environment = environment(command);
    let policies = [0u64, policy];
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

#[cfg(test)]
mod tests {
    use super::output_under_a_policy;
    use std::process::Command;
    use std::time::{Duration, Instant};

    /// The variable that makes the test below the child it starts, by how
    /// long it takes.
    const MILLISECONDS: &str = "NS_MEMORY_CHILD_MILLISECONDS";

    #[test]
    fn a_child_that_does_not_end_is_ended_at_the_limit() {
        if let Ok(milliseconds) = std::env::var(MILLISECONDS) {
            println!("the child runs");
            let milliseconds = milliseconds.parse().expect("a number");
            std::thread::sleep(Duration::from_millis(milliseconds));
            std::process::exit(7);
        }
        let run = |milliseconds: &str, limit| {
            let mut command = Command::new(std::env::current_exe().expect("this binary"));
            command
                .args([
                    "--exact",
                    "platform::policy_child::tests::a_child_that_does_not_end_is_ended_at_the_limit",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(MILLISECONDS, milliseconds);
            output_under_a_policy(&command, 0, limit)
        };
        let ended = run("0", Duration::from_secs(30)).expect("it ends at once");
        assert_eq!(ended.status.code(), Some(7));
        assert!(String::from_utf8_lossy(&ended.stdout).contains("the child runs"));
        // Far longer than the limit, and an end all the same, should the
        // limit fail.
        let started = Instant::now();
        let ended = run("20000", Duration::from_millis(500));
        println!("answered after {:?}", started.elapsed());
        assert!(ended.is_none(), "{ended:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
