//! `ns-next-analyzer bench-parse`: its sets, its JSON and its refusal of a
//! build with debug assertions (`docs/design/frontend.md`, "Benchmarks").

mod common;
use common::ScratchDirectory;

use indoc::indoc;

/// The switch under which a debug build runs the command, the command's
/// `DEBUG_SWITCH`.
const DEBUG_SWITCH: &str = "NS_NEXT_BENCH_PARSE_DEBUG";

const NEWSPEAK3_MODULE: &str = indoc! {"
    class A = () (
      m = ( ^1 + 2 )
    )
"};

const NEWSPEAKNEXT_MODULE: &str = indoc! {"
    NewspeakNext
    class B {} {
      method m { return 1 + 2 }
    }
"};

/// A module `parse` refuses, which no set times: the benchmark times
/// correct files only.
const REFUSED_MODULE: &str = indoc! {"
    class C = () (
      m = ( ^1 +
"};

/// Over a directory of a module of each dialect and a refused one, one
/// run a set writes a record for every set, each with the files and
/// bytes it timed and a positive median within its minimum and maximum:
/// the lexer and the editor's parse both accepted files, `parse` each
/// dialect's, and the refused file none of them, said on stderr.
#[test]
fn one_run_writes_a_record_a_set_with_its_counts_and_a_positive_median() {
    let directory = ScratchDirectory::new("bench-parse-records");
    let sources = directory.join("sources");
    std::fs::create_dir_all(&sources).expect("create the sources");
    for (name, text) in [
        ("A.ns", NEWSPEAK3_MODULE),
        ("B.ns", NEWSPEAKNEXT_MODULE),
        ("C.ns", REFUSED_MODULE),
    ] {
        std::fs::write(sources.join(name), text).expect("write a module");
    }
    let json = directory.join("figures.json");
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next-analyzer"))
        .env(DEBUG_SWITCH, "1")
        .arg("bench-parse")
        .args(["--runs", "1", "--json"])
        .arg(&json)
        .arg(&sources)
        .output()
        .expect("run ns-next-analyzer");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("1 files parse refuses are left out"),
        "{stderr}"
    );
    let document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&json).expect("the JSON is written"))
            .expect("the JSON parses");
    assert_eq!(document["runs"], 1);
    let length = |text: &str| text.len() as u64;
    let accepted = length(NEWSPEAK3_MODULE) + length(NEWSPEAKNEXT_MODULE);
    let expected_counts: [(&str, u64, u64); 4] = [
        ("lex", 2, accepted),
        ("parse", 1, length(NEWSPEAK3_MODULE)),
        ("parse-next", 1, length(NEWSPEAKNEXT_MODULE)),
        ("editor-clean", 2, accepted),
    ];
    let sets = document["sets"].as_array().expect("the sets");
    assert_eq!(sets.len(), expected_counts.len());
    for (record, (name, files, bytes)) in sets.iter().zip(expected_counts) {
        assert_eq!(record["name"], name);
        assert_eq!(record["files"], files, "{name}");
        assert_eq!(record["bytes"], bytes, "{name}");
        let median = record["median_seconds"].as_f64().expect("a median");
        let minimum = record["minimum_seconds"].as_f64().expect("a minimum");
        let maximum = record["maximum_seconds"].as_f64().expect("a maximum");
        assert!(median > 0.0, "{name}");
        assert!(minimum <= median && median <= maximum, "{name}");
        assert!(record["bytes_per_second"].as_f64().expect("a rate") > 0.0);
        assert!(record["passes_per_run"].as_u64().expect("passes") >= 1);
        assert!(
            stdout
                .lines()
                .any(|line| line.starts_with(name) && line.contains(&format!(" {files} files"))),
            "{name}: {stdout}"
        );
    }
}

/// A build with debug assertions is refused with exit status 2 and no
/// figures, since a debug build's figures would be read as a release
/// build's; only the test switch lets it run.
// A test of a debug build: without debug assertions the command runs.
#[cfg(debug_assertions)]
#[test]
fn a_debug_build_is_refused_with_exit_status_two() {
    let directory = ScratchDirectory::new("bench-parse-debug");
    let json = directory.join("figures.json");
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next-analyzer"))
        .env_remove(DEBUG_SWITCH)
        .arg("bench-parse")
        .arg("--json")
        .arg(&json)
        .arg(directory.path())
        .output()
        .expect("run ns-next-analyzer");
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--release"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!json.exists());
}

/// `--per-file` over a directory of a module of each dialect, a larger
/// one and a refused one writes a CSV row for each accepted file, named
/// below the directory, with its bytes and positive medians for the
/// lexer, `parse` and the editor's parse; the refused file has no row.
#[test]
fn per_file_writes_a_csv_row_a_file_with_positive_medians() {
    let directory = ScratchDirectory::new("bench-parse-per-file");
    let sources = directory.join("sources");
    std::fs::create_dir_all(sources.join("nested")).expect("create the sources");
    // Two hundred methods, so that even a release build's lexer takes
    // well over the clock's resolution on it.
    let larger = format!("class D = () (\n{})\n", "  m = ( ^1 + 2 )\n".repeat(200));
    for (name, text) in [
        ("A.ns", NEWSPEAK3_MODULE),
        ("nested/B.ns", NEWSPEAKNEXT_MODULE),
        ("C.ns", REFUSED_MODULE),
        ("D.ns", larger.as_str()),
    ] {
        std::fs::write(sources.join(name), text).expect("write a module");
    }
    let csv = directory.join("medians.csv");
    let output = common::target_command(env!("CARGO_BIN_EXE_ns-next-analyzer"))
        .env(DEBUG_SWITCH, "1")
        .arg("bench-parse")
        .args(["--per-file", "--rounds", "3", "--sort", "name", "--csv"])
        .arg(&csv)
        .arg(&sources)
        .output()
        .expect("run ns-next-analyzer");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("total over 3 files"), "{stdout}");
    let written = std::fs::read_to_string(&csv).expect("the CSV is written");
    let mut lines = written.lines();
    assert_eq!(
        lines.next(),
        Some("file,bytes,tokens,lex_ns,parse_ns,editor_ns")
    );
    let rows: Vec<Vec<&str>> = lines.map(|line| line.split(',').collect()).collect();
    let expected = [
        ("A.ns", NEWSPEAK3_MODULE.len()),
        ("D.ns", larger.len()),
        ("nested/B.ns", NEWSPEAKNEXT_MODULE.len()),
    ];
    assert_eq!(rows.len(), expected.len(), "{written}");
    for (row, (name, bytes)) in rows.iter().zip(expected) {
        assert_eq!(row[0], name, "{written}");
        assert_eq!(row[1], bytes.to_string(), "{name}");
        assert!(row[2].parse::<u64>().expect("tokens") > 0, "{name}");
        for median in &row[3..] {
            assert!(
                median.parse::<u64>().expect("a median") > 0,
                "{name}: {written}"
            );
        }
    }
}
