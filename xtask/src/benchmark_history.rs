//! The tests of the script that keeps the nightly benchmarks' history and
//! writes its page (`.github/scripts/benchmark_history.py`), run here so
//! that the suite runs them: the script itself runs only on GitHub, after
//! a merge, where a defect would first show as a publication that failed.

use std::path::Path;
use std::process::Command;

/// `python` as the nightly workflow calls it: `-E` ignores every `PYTHON*`
/// variable, `-S` imports no `site`, `-B` writes no bytecode beside the
/// sources. A macOS runner may name it `python3` alone.
#[test]
fn the_benchmark_history_scripts_tests_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lies inside the repository");
    let run = |program: &str| {
        Command::new(program)
            .current_dir(root)
            .args([
                "-E",
                "-S",
                "-B",
                ".github/scripts/test_benchmark_history.py",
            ])
            .output()
    };
    let output = run("python")
        .or_else(|_| run("python3"))
        .unwrap_or_else(|error| {
            panic!("the scripts under .github/scripts need a `python` on PATH: {error}")
        });
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
