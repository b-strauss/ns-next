//! What a run relies on: a test ends with its nextest, and is otherwise what it
//! is without the guard. They run natively only, as the guard does whatever
//! target a run's tests are built for: `cargo xtask gates commit`, the step
//! "guard tests". `cargo-nextest` has to be on the `PATH`.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const GUARD: &str = env!("CARGO_BIN_EXE_test-guard");

/// Names the directory of the marks the processes below hold.
const MARKS: &str = "TEST_GUARD_MARKS";

/// Names the mark `hangs` holds.
const MARK: &str = "TEST_GUARD_MARK";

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

/// The process of the role `hangs` that holds `mark`.
fn hanging(mark: &str) -> Command {
    let [program, arguments @ ..] = role("hangs");
    let mut command = Command::new(program);
    command.args(arguments).env(MARK, mark);
    command
}

#[test]
#[ignore = "a part of the tests below"]
fn hangs_with_children() {
    let _held = mark("test");
    let [program, arguments @ ..] = role("leaves_an_orphan");
    let left = Command::new(program).args(arguments).status();
    assert!(left.expect("started").success());
    let _ = hanging("child").status();
    thread::sleep(PATIENCE * 4);
}

#[test]
#[ignore = "a part of the tests below"]
fn leaves_an_orphan() {
    // Never waited for: it is to outlive this process.
    #[expect(clippy::zombie_processes, reason = "an orphan is what is asked for")]
    let _ = hanging("orphan").spawn().expect("started");
}

#[test]
#[ignore = "a part of the tests below"]
fn hangs() {
    let _held = mark(&std::env::var(MARK).expect("its parent names it"));
    thread::sleep(PATIENCE * 4);
}

#[test]
#[ignore = "a part of the tests below"]
fn ends_with_a_code() {
    println!("on standard output");
    eprintln!("on standard error");
    std::process::exit(7);
}

/// Longer than the guard's first look and what its waiting declares after it.
#[cfg(windows)]
#[test]
#[ignore = "a part of the tests below"]
fn takes_long() {
    thread::sleep(Duration::from_secs(8));
}

#[test]
#[ignore = "a part of the tests below"]
fn aborts() {
    std::process::abort();
}

/// A nextest that starts `hangs_with_children` through the guard, killed alone
/// after `later` leaves nothing of the test, of what it started, nor of a process
/// whose own parent has ended.
fn a_killed_nextest_leaves_nothing(name: &str, later: Duration) {
    let marks = std::env::temp_dir().join(format!("test-guard-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&marks).expect("created");
    let configuration = marks.join("nextest.toml");
    let text = format!(
        "experimental = [\"wrapper-scripts\"]\n\
         [scripts.wrapper.guard]\n\
         command = ['{GUARD}']\n\
         [[profile.default.scripts]]\n\
         filter = 'all()'\n\
         run-wrapper = 'guard'\n"
    );
    std::fs::write(&configuration, text).expect("written");
    // The binary's directory is `<target>/debug`, and it is built already.
    let target = Path::new(GUARD).ancestors().nth(2).expect("a target");
    let mut nextest = Command::new("cargo-nextest")
        .args(["nextest", "run", "--offline", "--run-ignored", "only"])
        .args(["-E", "test(=hangs_with_children)", "--manifest-path"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target)
        .arg("--config-file")
        .arg(&configuration)
        .env(MARKS, &marks)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("cargo-nextest starts");
    let all = ["test", "child", "orphan"];
    wait_until("running", || all.iter().all(|name| is_held(&marks, name)));
    thread::sleep(later);
    assert!(
        all.iter().all(|name| is_held(&marks, name)),
        "all still run"
    );
    nextest.kill().expect("killed");
    nextest.wait().expect("ended");
    for name in all {
        wait_until(&format!("{name}: ended"), || !is_held(&marks, name));
    }
    std::fs::remove_dir_all(&marks).expect("removed");
}

/// Before the guard first looks for its parent.
#[test]
fn a_test_that_hangs_ends_with_its_nextest() {
    a_killed_nextest_leaves_nothing("soon", Duration::ZERO);
}

/// While the guard waits for it.
#[test]
fn a_test_that_hangs_ends_with_a_nextest_killed_later() {
    a_killed_nextest_leaves_nothing("later", Duration::from_secs(9));
}

/// A test long enough that the guard waits for its parent leaves no file or
/// directory behind for that, though the waiting is killed with it.
#[cfg(windows)]
#[test]
fn a_long_test_leaves_nothing_in_the_temporary_directory() {
    let own = std::env::temp_dir().join(format!("test-guard-long-{}", std::process::id()));
    std::fs::create_dir_all(&own).expect("created");
    let guarded = guarded("takes_long")
        .env("NEXTEST", "1")
        .env("TEMP", &own)
        .env("TMP", &own)
        .output()
        .expect("it runs");
    assert!(guarded.status.success());
    let left: Vec<_> = (std::fs::read_dir(&own).expect("read"))
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
    std::fs::remove_dir(&own).expect("removed");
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
