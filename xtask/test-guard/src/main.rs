//! Runs one test for `cargo-nextest` and ends it once nextest is gone.
//!
//! nextest ends a test that takes too long, but nothing ends one whose nextest
//! was killed itself: a test that hangs then runs until someone finds it. So
//! nextest starts every test through this program (`.config/nextest.toml`,
//! `[scripts.wrapper.test-guard]`), which waits for the test, answers its exit
//! status, and beside that watches its own parent.
//!
//! The test inherits the standard streams and stays in the process group or
//! the job nextest made for this program, so that nextest's own ways to end a
//! test reach it and all it started. It depends on nothing, so that a run
//! builds it in a second, and has no `unsafe`: on Windows, whose standard
//! library names no parent, a PowerShell waits for it, started only for a test
//! that has run for `FIRST_LOOK`, as few do.

#![forbid(unsafe_code)]

use std::env;
use std::process::{Command, ExitStatus, exit};
use std::thread;
use std::time::Duration;

/// How long a test runs before anything looks for its parent.
#[cfg(windows)]
const FIRST_LOOK: Duration = Duration::from_secs(5);

/// How often the parent is looked for.
#[cfg(unix)]
const LOOK_EVERY: Duration = Duration::from_secs(1);

fn main() {
    #[cfg(unix)]
    let parent = std::os::unix::process::parent_id();
    let mut arguments = env::args_os().skip(1);
    let Some(program) = arguments.next() else {
        eprintln!("test-guard: no test to run was named");
        exit(2);
    };
    let started = Command::new(&program).args(arguments).spawn();
    let mut test = match started {
        Ok(test) => test,
        Err(error) => {
            eprintln!("test-guard: start {}: {error}", program.display());
            exit(2);
        }
    };
    let id = test.id();
    #[cfg(unix)]
    thread::spawn(move || watch(parent, id));
    #[cfg(windows)]
    thread::spawn(move || watch(id));
    let ended = test.wait();
    #[cfg(windows)]
    waiting::end();
    match ended {
        Ok(status) => end_as(status),
        Err(error) => {
            eprintln!("test-guard: wait for {}: {error}", program.display());
            exit(2);
        }
    }
}

/// Ends as the test did: with its exit code, or of the signal it died of.
fn end_as(status: ExitStatus) -> ! {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        use std::os::unix::process::CommandExt;
        // The shell takes this process's place, so nextest sees the signal.
        let error = Command::new("sh")
            .args(["-c", &format!("kill -{signal} $$")])
            .exec();
        eprintln!("test-guard: the test died of signal {signal}; {error}");
    }
    exit(status.code().unwrap_or(2));
}

/// Ends the test `test` and all of its process group, this process too, once
/// the parent is another than `parent`.
#[cfg(unix)]
fn watch(parent: u32, test: u32) {
    while std::os::unix::process::parent_id() == parent {
        thread::sleep(LOOK_EVERY);
    }
    // nextest makes each test's process the leader of a group. Where something
    // else started this, there is no such group, and the test alone is ended.
    let group = std::process::id();
    let script = format!("kill -KILL -{group} || kill -KILL {test}");
    let _ = Command::new("sh").args(["-c", &script]).status();
}

/// Ends the test `test` and the processes it started, once the parent is gone.
#[cfg(windows)]
fn watch(test: u32) {
    loop {
        thread::sleep(FIRST_LOOK);
        if waiting::for_the_parent() {
            let _ = Command::new("taskkill.exe")
                .args(["/T", "/F", "/PID", &test.to_string()])
                .output();
        }
    }
}

#[cfg(windows)]
mod waiting {
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, PoisonError};

    /// The PowerShell that waits, or that none is to be started any more. It has
    /// the test's output open, as whatever a process starts on Windows, so
    /// nextest would call a test leaky that it outlived.
    enum Waiter {
        None,
        Runs(Child),
        Over,
    }

    static WAITER: Mutex<Waiter> = Mutex::new(Waiter::None);

    /// Waits for the end of this process's parent. `false` where that could not
    /// be waited for.
    pub(super) fn for_the_parent() -> bool {
        let own = std::process::id();
        // A process that started after this one has only taken the parent's id.
        let script = format!(
            "$ErrorActionPreference = 'Stop'
            $own = Get-Process -Id {own}
            $id = (Get-CimInstance Win32_Process -Filter 'ProcessId={own}').ParentProcessId
            $parent = Get-Process -Id $id -ErrorAction SilentlyContinue
            if ($parent -and $parent.StartTime -le $own.StartTime) {{ $parent.WaitForExit() }}
            'ended'"
        );
        let mut said = String::new();
        let output = {
            let mut waiter = WAITER.lock().unwrap_or_else(PoisonError::into_inner);
            if matches!(*waiter, Waiter::Over) {
                return false;
            }
            let started = Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut started) = started else {
                return false;
            };
            let output = started.stdout.take();
            *waiter = Waiter::Runs(started);
            output
        };
        output.is_some_and(|mut output| output.read_to_string(&mut said).is_ok())
            && said.starts_with("ended")
    }

    /// Ends the waiting: the test is over.
    pub(super) fn end() {
        let mut waiter = WAITER.lock().unwrap_or_else(PoisonError::into_inner);
        if let Waiter::Runs(mut child) = std::mem::replace(&mut *waiter, Waiter::Over) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
