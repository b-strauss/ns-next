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
    use std::io::{BufRead, BufReader, Read};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, PoisonError};

    /// The PowerShell that waits, or that none is to be started any more. It has
    /// the test's output open, as whatever a process starts on Windows, so
    /// nextest would call a test leaky that it outlived.
    enum Waiter {
        None,
        Runs(Child),
        /// The parent is gone, and it ends what the test left.
        Ends(Child),
        Over,
    }

    static WAITER: Mutex<Waiter> = Mutex::new(Waiter::None);

    /// Waits for the parent of the process `OWN`, says so, then ends what the test
    /// left.
    ///
    /// A process that started after `OWN` has only taken the parent's id. A program
    /// whose own parent ended hangs from no process any more that leads to the test,
    /// but it stays in the job nextest made for `OWN`, whose members the system
    /// lists to a process in it, the PowerShell itself. Only nextest makes one, so
    /// without `NEXTEST`, which it sets for a test, the job is left alone, and so is
    /// one with a process in it that is older than `OWN`. What remains is a nextest
    /// that failed to give the test a job, inside a job of someone else's of which
    /// everything older has ended.
    ///
    /// The function that lists them is declared without `Add-Type`, which starts a
    /// compiler and leaves a directory behind where the PowerShell is killed, as it
    /// is after every test. An id can be taken anew once its process ended, so each
    /// process is ended by the handle held since before the second listing. The
    /// pause lets the guard read the line before the first process ends; the
    /// console's own host is left to end with the last.
    const SCRIPT: &str = r#"
        $ErrorActionPreference = 'Stop'
        $own = Get-Process -Id OWN
        $id = (Get-CimInstance Win32_Process -Filter 'ProcessId=OWN').ParentProcessId
        $parent = Get-Process -Id $id -ErrorAction SilentlyContinue
        if ($parent -and $parent.StartTime -gt $own.StartTime) { $parent = $null }
        function Get-MemberId {
            $list = New-Object IntPtr[] 4096
            $size = $list.Length * [IntPtr]::Size
            # 3: JobObjectBasicProcessIdList, two counts of 32 bits and the ids.
            $null = $job::QueryInformationJobObject([IntPtr]::Zero, 3, $list, $size, [IntPtr]::Zero)
            $count = [int]($list[0].ToInt64() -shr 32)
            if ($count) { $list[1..$count] | ForEach-Object { $_.ToInt64() } }
        }
        function Get-MemberProcess {
            Get-MemberId | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
        }
        $jobs = $false
        if ($env:NEXTEST) {
            try {
                $name = New-Object Reflection.AssemblyName 'TestGuard'
                $assembly = [AppDomain]::CurrentDomain.DefineDynamicAssembly($name, 'Run')
                $type = $assembly.DefineDynamicModule('TestGuard').DefineType('Job', 'Public')
                $function = $type.DefinePInvokeMethod(
                    'QueryInformationJobObject', 'kernel32.dll', 'Public, Static, PinvokeImpl',
                    'Standard', [bool], @([IntPtr], [int], [IntPtr[]], [int], [IntPtr]),
                    'Winapi', 'Auto')
                $function.SetImplementationFlags('PreserveSig')
                $null = $function.DefineParameter(3, 'Out', 'list')
                $job = $type.CreateType()
                $members = @(Get-MemberProcess)
                $older = @($members | Where-Object { $_.StartTime -lt $own.StartTime })
                $jobs = $members.Id -contains OWN -and -not $older
            } catch { }
        }
        if ($parent) { $parent.WaitForExit() }
        [Console]::Out.WriteLine('gone')
        Start-Sleep -Milliseconds 200
        for ($round = 0; $jobs -and $round -lt 10; $round++) {
            $left = @(Get-MemberProcess | Where-Object {
                $_.Id -ne $PID -and $_.Id -ne OWN -and $_.ProcessName -ne 'conhost'
            })
            if (-not $left) { break }
            $held = @($left | Where-Object { try { $_.Handle } catch { } })
            $listed = @(Get-MemberId)
            foreach ($process in $held) {
                if ($listed -contains $process.Id) { try { $process.Kill() } catch { } }
            }
        }
    "#;

    fn waiter() -> std::sync::MutexGuard<'static, Waiter> {
        WAITER.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for the end of this process's parent, and then ends what is left in
    /// the test's job. `false` where the parent could not be waited for.
    pub(super) fn for_the_parent() -> bool {
        let script = SCRIPT.replace("OWN", &std::process::id().to_string());
        let output = {
            let mut waiter = waiter();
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
        let Some(output) = output else {
            return false;
        };
        let mut output = BufReader::new(output);
        let mut said = String::new();
        if output.read_line(&mut said).is_err() || !said.starts_with("gone") {
            return false;
        }
        {
            let mut waiter = waiter();
            *waiter = match std::mem::replace(&mut *waiter, Waiter::Over) {
                Waiter::Runs(child) => Waiter::Ends(child),
                other => other,
            };
        }
        // It closes its output as it ends.
        let _ = output.read_to_string(&mut said);
        true
    }

    /// Ends the waiting, since the test is over; what is ending the rest of it is
    /// let finish.
    pub(super) fn end() {
        let ended = std::mem::replace(&mut *waiter(), Waiter::Over);
        match ended {
            Waiter::Runs(mut child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            Waiter::Ends(mut child) => {
                let _ = child.wait();
            }
            Waiter::None | Waiter::Over => {}
        }
    }
}
