//! What a run relies on: a test ends with its nextest, and is otherwise what it
//! is without the guard.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const GUARD: &str = env!("CARGO_BIN_EXE_test-guard");

/// Names the directory of the marks the processes below hold.
const MARKS: &str = "TEST_GUARD_MARKS";

/// How long a wait may take on a busy machine; none is this long otherwise.
const PATIENCE: Duration = Duration::from_secs(25);

/// This binary running its ignored test `role` alone.
fn role(role: &str) -> [String; 4] {
    let own = std::env::current_exe().expect("a test has an executable");
    [
        own.to_string_lossy().into_owned(),
        role.to_owned(),
        "--exact".to_owned(),
        "--ignored".to_owned(),
    ]
}

/// `role` run by the guard, as nextest starts a test: leading a process group
/// where there are any.
fn guarded(name: &str) -> Command {
    let mut command = Command::new(GUARD);
    command.args(role(name));
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

fn marks() -> PathBuf {
    std::env::var_os(MARKS).expect("the test names it").into()
}

/// The file `name`, locked as long as this process lives.
fn mark(name: &str) -> File {
    let file = File::create(marks().join(name)).expect("created");
    file.lock().expect("locked");
    file
}

/// Whether a process holds the mark `name`.
fn is_held(marks: &Path, name: &str) -> bool {
    File::open(marks.join(name)).is_ok_and(|file| file.try_lock().is_err())
}

fn wait_until(what: &str, reached: impl Fn() -> bool) {
    let since = Instant::now();
    while !reached() {
        assert!(since.elapsed() < PATIENCE, "not {what} in {PATIENCE:?}");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "a part of the tests below"]
fn stands_for_nextest() {
    let _ = guarded("hangs_with_a_child").status();
}

#[test]
#[ignore = "a part of the tests below"]
fn hangs_with_a_child() {
    let _held = mark("test");
    let [program, arguments @ ..] = role("hangs");
    let _ = Command::new(program).args(arguments).status();
    thread::sleep(PATIENCE * 4);
}

#[test]
#[ignore = "a part of the tests below"]
fn hangs() {
    let _held = mark("child");
    thread::sleep(PATIENCE * 4);
}

#[test]
#[ignore = "a part of the tests below"]
fn ends_with_a_code() {
    println!("on standard output");
    eprintln!("on standard error");
    std::process::exit(7);
}

#[test]
#[ignore = "a part of the tests below"]
fn aborts() {
    std::process::abort();
}

/// A nextest killed alone leaves nothing of a test that hangs, nor of what the
/// test started.
#[test]
fn a_test_that_hangs_ends_with_its_nextest() {
    let marks = std::env::temp_dir().join(format!("test-guard-{}", std::process::id()));
    std::fs::create_dir_all(&marks).expect("created");
    let [program, arguments @ ..] = role("stands_for_nextest");
    let mut nextest = Command::new(program)
        .args(arguments)
        .env(MARKS, &marks)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("started");
    wait_until("running", || {
        is_held(&marks, "test") && is_held(&marks, "child")
    });
    nextest.kill().expect("killed");
    nextest.wait().expect("ended");
    wait_until("ended", || {
        !is_held(&marks, "test") && !is_held(&marks, "child")
    });
    std::fs::remove_dir_all(&marks).expect("removed");
}

/// How a test ends and what it says is what it is without the guard.
#[test]
fn the_guard_changes_neither_status_nor_output() {
    for name in ["ends_with_a_code", "aborts"] {
        let [program, arguments @ ..] = role(name);
        let run = |command: &mut Command| -> Output {
            command.arg("--nocapture").output().expect("it runs")
        };
        let plain = run(Command::new(program).args(arguments));
        let guarded = run(&mut guarded(name));
        assert!(!plain.status.success(), "{name}");
        assert_eq!(plain.status, guarded.status, "{name}");
        assert_eq!(plain.stdout, guarded.stdout, "{name}");
        assert_eq!(plain.stderr.is_empty(), guarded.stderr.is_empty(), "{name}");
    }
}
