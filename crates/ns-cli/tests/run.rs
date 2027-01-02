mod common;

use common::{ScratchDirectory, repository_root};
use indoc::{formatdoc, indoc};
#[cfg(debug_assertions)]
use ns_runtime::StressMode;
use std::path::Path;
use std::process::{Command, Output};

fn ns_next() -> Command {
    common::target_command(env!("CARGO_BIN_EXE_ns-next"))
}

fn run(file: &Path) -> Output {
    ns_next().arg("run").arg(file).output().unwrap()
}

/// A project's root: `packageUsing:` its manifest, reaching the module
/// `Greeter` through it.
const APP: &str = indoc! {"
    class App packageUsing: manifest = Object new (
        | Greeter = manifest at: 'Greeter'. |
    ) (
        public main: platform args: arguments = (
            platform transcript show: Greeter new greeting; newLine
        )
    ) : ()
"};

const GREETER: &str = indoc! {"
    class Greeter = Object new () (
        public greeting = ( ^'hello from a module' )
    ) : ()
"};

/// A source file's root, started with `new`; its `main:args:` prints `hi`.
const HELLO: &str = indoc! {"
    class Hello = Object new (
    ) (
        public main: platform args: arguments = (
            platform transcript show: 'hi'; newLine
        )
    ) : ()
"};

/// A root that prints each of `main:args:`'s arguments on its own line.
const ECHO: &str = indoc! {"
    class Echo packageUsing: manifest = Object new () (
        public main: platform args: arguments = (
            arguments do: [:argument | platform transcript show: argument; newLine]
        )
    ) : ()
"};

fn echo_project(name: &str) -> ScratchDirectory {
    let directory = ScratchDirectory::new(name);
    std::fs::write(directory.join("Echo.ns"), ECHO).unwrap();
    std::fs::write(
        directory.join("newspeak.json"),
        r#"{ "main": "Echo.ns", "scripts": { "two": "first 'second word'", "none": "" } }"#,
    )
    .unwrap();
    directory
}

/// The script `first 'second word'` is split as a command line, so its
/// quoted words are one argument.
#[test]
fn a_script_hands_its_arguments_to_main_and_the_command_line_follows() {
    let directory = echo_project("script-arguments");
    let out = ns_next()
        .args(["run", "--script", "two"])
        .arg(directory.path())
        .args(["--", "third"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "first\nsecond word\nthird\n"
    );
}

/// `--script=<name>` is one token, as the JetBrains plugin passes it, so a
/// name starting with `-` is not read as an option. An empty name is no
/// script a project can hold, so `--script=` is refused as any unknown name
/// is.
#[test]
fn a_script_named_in_one_token_may_start_with_a_dash_and_not_be_empty() {
    let directory = ScratchDirectory::new("script-one-token");
    std::fs::write(directory.join("Echo.ns"), ECHO).unwrap();
    std::fs::write(
        directory.join("newspeak.json"),
        r#"{ "main": "Echo.ns", "scripts": { "-x": "dash" } }"#,
    )
    .unwrap();
    let out = ns_next()
        .args(["run", "--script=-x"])
        .arg(directory.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "dash\n");

    let empty = ns_next()
        .args(["run", "--script="])
        .arg(directory.path())
        .output()
        .unwrap();
    assert_eq!(empty.status.code(), Some(1));
    assert!(empty.stdout.is_empty(), "nothing runs");
    let stderr = String::from_utf8_lossy(&empty.stderr);
    assert!(stderr.contains("has no script ``"), "stderr: {stderr}");
}

#[test]
fn an_unknown_script_is_refused_naming_the_scripts_there_are() {
    let directory = echo_project("script-unknown");
    let out = ns_next()
        .args(["run", "--script", "three"])
        .arg(directory.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "nothing runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("three") && stderr.contains("none, two"),
        "stderr: {stderr}"
    );
}

#[test]
fn a_script_with_a_source_file_is_refused() {
    let directory = ScratchDirectory::new("script-source");
    std::fs::write(directory.join("Hello.ns"), HELLO).unwrap();
    let out = ns_next()
        .args(["run", "--script", "two"])
        .arg(directory.join("Hello.ns"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "nothing runs");
    assert!(String::from_utf8_lossy(&out.stderr).contains(
            "--script names a script of a project's newspeak.json, and the program given is a source file"
        )
    );
}

#[test]
fn run_sends_main_arguments_and_prints_via_platform_transcript() {
    let directory = ScratchDirectory::new("hello");
    let file = directory.join("Hello.ns");
    std::fs::write(&file, HELLO).unwrap();

    let out = run(&file);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout, "hi\n", "unexpected stdout: {stdout:?}");
}

#[test]
fn run_reports_a_parse_error_and_exits_nonzero() {
    let directory = ScratchDirectory::new("bad-parse");
    let file = directory.join("Bad.ns");
    std::fs::write(
        &file,
        indoc! {"
            class C = (
        "},
    )
    .unwrap();

    let out = run(&file);
    assert_eq!(out.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&out.stderr).is_empty());
}

#[test]
fn a_source_file_whose_root_takes_the_platform_is_refused_before_anything_runs() {
    let directory = ScratchDirectory::new("old-root");
    let file = directory.join("Old.ns");
    std::fs::write(
        &file,
        indoc! {"
            class Old usingPlatform: platform = Object new () (
                public main: platform args: arguments = ( platform transcript show: 'ran' )
            ) : ()
        "},
    )
    .unwrap();

    let out = run(&file);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cannot start `Old`: its primary factory is `usingPlatform:`"),
        "stderr: {stderr}"
    );
    assert!(stderr.contains("new"), "stderr: {stderr}");
}

#[test]
fn a_project_assembles_its_root_with_the_manifest() {
    let directory = ScratchDirectory::new("project");
    std::fs::write(directory.join("App.ns"), APP).unwrap();
    std::fs::write(directory.join("Greeter.ns"), GREETER).unwrap();
    let project = directory.join("newspeak.json");
    std::fs::write(
        &project,
        r#"{ "main": "App.ns", "modules": ["Greeter.ns"] }"#,
    )
    .unwrap();

    let out = run(&project);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "hello from a module\n"
    );
}

/// A project is its directory: `run` takes the directory, its
/// `newspeak.json`, or nothing at all in it, and answers alike.
#[test]
fn a_project_runs_from_its_directory_its_file_or_no_argument() {
    let directory = ScratchDirectory::new("project-directory");
    std::fs::write(directory.join("App.ns"), APP).unwrap();
    std::fs::write(directory.join("Greeter.ns"), GREETER).unwrap();
    std::fs::write(
        directory.join("newspeak.json"),
        r#"{ "main": "App.ns", "modules": ["Greeter.ns"] }"#,
    )
    .unwrap();

    let from_directory = run(directory.path());
    let from_file = run(&directory.join("newspeak.json"));
    let from_nothing = ns_next()
        .arg("run")
        .current_dir(directory.path())
        .output()
        .unwrap();
    for out in [from_directory, from_file, from_nothing] {
        assert!(
            out.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "hello from a module\n"
        );
    }
}

/// Only `newspeak.json` is a project file: a directory without one, and a
/// JSON file of another name, are refused naming the file a project needs
/// rather than run as something else.
#[test]
fn a_project_file_of_another_name_or_a_directory_without_one_is_refused() {
    let directory = ScratchDirectory::new("project-misnamed");
    std::fs::write(directory.join("App.ns"), APP).unwrap();
    let misnamed = directory.join("app.json");
    std::fs::write(&misnamed, r#"{ "main": "App.ns" }"#).unwrap();

    for out in [run(&misnamed), run(directory.path())] {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty(), "nothing runs");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("newspeak.json"), "stderr: {stderr}");
    }
}

#[test]
fn a_project_module_is_reached_through_a_backslash_path() {
    let directory = ScratchDirectory::new("project-backslash");
    std::fs::create_dir_all(directory.join("lib")).unwrap();
    std::fs::write(directory.join("App.ns"), APP).unwrap();
    std::fs::write(directory.join("lib").join("Greeter.ns"), GREETER).unwrap();
    let project = directory.join("newspeak.json");
    std::fs::write(
        &project,
        r#"{ "main": "App.ns", "modules": ["lib\\Greeter.ns"] }"#,
    )
    .unwrap();

    let out = run(&project);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "hello from a module\n"
    );
}

#[test]
fn a_projects_root_must_take_the_manifest() {
    let directory = ScratchDirectory::new("project-new-root");
    std::fs::write(
        directory.join("App.ns"),
        indoc! {"
            class App = Object new () (
                public main: platform args: arguments = ( platform transcript show: 'ran' )
            ) : ()
        "},
    )
    .unwrap();
    std::fs::write(directory.join("Greeter.ns"), GREETER).unwrap();
    let project = directory.join("newspeak.json");
    std::fs::write(
        &project,
        r#"{ "main": "App.ns", "modules": ["Greeter.ns"] }"#,
    )
    .unwrap();

    let out = run(&project);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cannot start `App`: its primary factory is `new`"),
        "stderr: {stderr}"
    );
    assert!(stderr.contains("packageUsing:"), "stderr: {stderr}");
}

#[test]
fn a_missing_module_file_is_refused() {
    let directory = ScratchDirectory::new("project-missing");
    std::fs::write(directory.join("App.ns"), APP).unwrap();
    let project = directory.join("newspeak.json");
    std::fs::write(
        &project,
        r#"{ "main": "App.ns", "modules": ["Nowhere.ns"] }"#,
    )
    .unwrap();

    let out = run(&project);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Nowhere.ns"), "stderr: {stderr}");
}

/// A module named like a class accessor of `Object` is asked for by its
/// id, as any other.
#[test]
fn a_module_named_like_a_class_accessor_is_reached_through_the_manifest() {
    let directory = ScratchDirectory::new("project-named-like-an-accessor");
    std::fs::write(
        directory.join("App.ns"),
        indoc! {"
            class App packageUsing: manifest = Object new (
                | module = manifest at: 'Array'. |
            ) (
                public main: platform args: arguments = (
                    platform transcript show: module greeting; newLine
                )
            ) : ()
        "},
    )
    .unwrap();
    std::fs::write(
        directory.join("Array.ns"),
        indoc! {"
            class Array = Object new () () : (
                public greeting = ( ^'from the module' )
            )
        "},
    )
    .unwrap();
    let project = directory.join("newspeak.json");
    std::fs::write(&project, r#"{ "main": "App.ns", "modules": ["Array.ns"] }"#).unwrap();

    let out = run(&project);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "from the module\n");
}

/// The root rule is a resolve error for every module root, so a project
/// module that breaks it is refused even though nothing ever instantiates
/// it: `run` refuses what `build` could never write, with the same text.
#[test]
fn a_never_used_module_breaking_the_root_rule_is_refused_by_run_and_build_alike() {
    let directory = ScratchDirectory::new("project-unused-defective-root");
    std::fs::write(directory.join("App.ns"), APP).unwrap();
    std::fs::write(directory.join("Greeter.ns"), GREETER).unwrap();
    std::fs::write(
        directory.join("Unused.ns"),
        indoc! {"
            class Unused = Array new () () : ()
        "},
    )
    .unwrap();
    let project = directory.join("newspeak.json");
    std::fs::write(
        &project,
        r#"{ "main": "App.ns", "modules": ["Greeter.ns", "Unused.ns"] }"#,
    )
    .unwrap();
    let expected = "resolve error: a module's root class may inherit only Object or Value, \
                    or write Object <: Value, and its superclass clause names Array\n";

    let ran = run(&project);
    let built = ns_next()
        .arg("build")
        .arg(&project)
        .arg(directory.join("app.nsi"))
        .output()
        .unwrap();
    for (command, out) in [("run", &ran), ("build", &built)] {
        assert_eq!(out.status.code(), Some(1), "{command}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "", "{command}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), expected, "{command}");
    }
    assert!(!directory.join("app.nsi").exists());
}

#[test]
fn a_program_without_main_is_an_uncaught_does_not_understand() {
    let directory = ScratchDirectory::new("no-main");
    let file = directory.join("Quiet.ns");
    std::fs::write(
        &file,
        indoc! {"
            class Quiet = Object new () () : ()
        "},
    )
    .unwrap();

    let out = run(&file);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.starts_with("Uncaught Newspeak error: "),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains("does not understand #main:args:"),
        "stderr: {stderr}"
    );
}

/// The Are We Fast Yet harness's project directory.
fn harness_project() -> std::path::PathBuf {
    repository_root().join("benchmarks/are-we-fast-yet/newspeak")
}

/// `ns-next bench` times the untimed harness on one benchmark.
#[test]
fn bench_times_one_benchmark_of_the_project() {
    let output = ns_next()
        .arg("bench")
        .arg(harness_project())
        .args(["--iterations", "1", "--", "Sieve"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Sieve: ok"), "{stdout}");
    assert!(stdout.contains("median"), "{stdout}");
}

/// Writes `files`, each a path relative to the project and its text, and
/// the project file `project` into `directory`, creating the directories
/// the paths name.
fn write_project(directory: &ScratchDirectory, files: &[(&str, &str)], project: &str) {
    for (path, text) in files {
        let file = directory.join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(file, text).unwrap();
    }
    std::fs::write(directory.join("newspeak.json"), project).unwrap();
}

/// A module `Util` of the version `version` (none for `None`) whose
/// instances answer `answer` to `answer`.
fn util(version: Option<&str>, answer: &str) -> String {
    let metadata = match version {
        Some(version) => format!("(* :module: com.acme.util.Util@{version} *)\n"),
        None => String::new(),
    };
    formatdoc! {"
        {metadata}class Util = Object new () (
          public answer = ( ^'{answer}' )
        ) : ()
    "}
}

/// A root that asks its manifest with each of `requests`, a Newspeak
/// expression over `manifest` each, while it is assembled, and prints what
/// each answer's instance answers to `answer`, a line each.
fn asking_app(requests: &[&str]) -> String {
    let slots: String = requests
        .iter()
        .enumerate()
        .map(|(index, request)| format!("    private module{index} = {request}.\n"))
        .collect();
    let prints: String = (0..requests.len())
        .map(|index| format!("    platform transcript show: module{index} new answer; newLine.\n"))
        .collect();
    formatdoc! {"
        class App packageUsing: manifest = Object new (
          |
        {slots}  |
        ) (
          public main: platform args: arguments = (
        {prints}  )
        ) : ()
    "}
}

/// The stdout of a run that succeeded.
fn succeeded(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "stderr: {stderr}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The stderr of a program refused before anything ran: exit status 1 and
/// nothing on stdout.
fn refused(out: &Output) -> String {
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "", "nothing runs");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn two_versions_run_side_by_side() {
    let directory = ScratchDirectory::new("project-two-versions");
    let app = asking_app(&[
        "manifest at: 'com.acme.util.Util' version: '1'",
        "manifest at: 'com.acme.util.Util' version: '2'",
    ]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            ("libs/v1/Util.ns", &util(Some("1.0.0"), "one")),
            ("libs/v2/Util.ns", &util(Some("2.0.0"), "two")),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/v2/Util.ns", "libs/v1/Util.ns"] }"#,
    );
    let out = run(directory.path());
    assert_eq!(succeeded(&out), "one\ntwo\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

/// Two modules no request could pick between are refused before
/// anything runs, naming both by their paths in the project.
#[test]
fn two_unannotated_modules_of_one_name_are_refused() {
    let directory = ScratchDirectory::new("project-twins");
    let app = asking_app(&["manifest at: 'Util'"]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            ("libs/a/Util.ns", &util(None, "a")),
            ("libs/b/Util.ns", &util(None, "b")),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/a/Util.ns", "libs\\b\\Util.ns"] }"#,
    );
    let stderr = refused(&run(directory.path()));
    assert_eq!(
        stderr,
        "error: two modules are `Util` and one of them has no version: libs/a/Util.ns and \
         libs/b/Util.ns\n"
    );
}

#[test]
fn two_modules_of_one_id_and_version_are_refused() {
    let directory = ScratchDirectory::new("project-same-version");
    let app = asking_app(&["manifest at: 'com.acme.util.Util' version: '1'"]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            ("libs/a/Util.ns", &util(Some("1.0.0"), "a")),
            ("libs/b/Util.ns", &util(Some("1.0.0"), "b")),
            (
                "libs/c/Util.ns",
                indoc! {"
                    (* :module: com.acme.util.Util *)
                    class Util = Object new () () : ()
                "},
            ),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/a/Util.ns", "libs/b/Util.ns"] }"#,
    );
    let stderr = refused(&run(directory.path()));
    assert_eq!(
        stderr,
        "error: two modules are `com.acme.util.Util@1.0.0`: libs/a/Util.ns and libs/b/Util.ns\n"
    );
    std::fs::write(
        directory.join("newspeak.json"),
        r#"{ "main": "App.ns", "modules": ["libs/a/Util.ns", "libs/c/Util.ns"] }"#,
    )
    .unwrap();
    let stderr = refused(&run(directory.path()));
    assert_eq!(
        stderr,
        "error: two modules are `com.acme.util.Util` and one of them has no version: \
         libs/a/Util.ns and libs/c/Util.ns\n"
    );
}

/// `main`'s module is in no manifest, but tools name it by its id as any
/// module, so it shares none with a module of the project.
#[test]
fn main_shares_no_id_with_a_module() {
    let directory = ScratchDirectory::new("project-main-twin");
    write_project(
        &directory,
        &[("App.ns", APP), ("libs/App.ns", APP)],
        r#"{ "main": "App.ns", "modules": ["libs/App.ns"] }"#,
    );
    let stderr = refused(&run(directory.path()));
    assert_eq!(
        stderr,
        "error: two modules are `App` and one of them has no version: App.ns and libs/App.ns\n"
    );
}

/// `as` gives a module an id other than its class's name, so two modules
/// of one name both stay reachable.
#[test]
fn as_renames_an_unannotated_module() {
    let directory = ScratchDirectory::new("project-as");
    let app = asking_app(&["manifest at: 'Util'", "manifest at: 'legacy.Util'"]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            ("libs/a/Util.ns", &util(None, "a")),
            ("libs/b/Util.ns", &util(None, "b")),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/a/Util.ns", { "path": "libs/b/Util.ns", "as": "legacy.Util" }] }"#,
    );
    assert_eq!(succeeded(&run(directory.path())), "a\nb\n");
}

/// An `as` is an id like any: its last part is the class's name.
#[test]
fn an_as_not_ending_in_the_class_is_refused() {
    let directory = ScratchDirectory::new("project-as-mismatch");
    let app = asking_app(&["manifest at: 'legacy.Other'"]);
    write_project(
        &directory,
        &[("App.ns", &app), ("libs/Util.ns", &util(None, "a"))],
        r#"{ "main": "App.ns", "modules": [{ "path": "libs/Util.ns", "as": "legacy.Other" }] }"#,
    );
    let stderr = refused(&run(directory.path()));
    assert!(
        stderr.contains("`legacy.Other` does not end in the class's name `Util`"),
        "stderr: {stderr}"
    );
}

/// A module's path names a file, as an image's module record must: a file
/// named only `.ns` is refused before anything runs, as `build` could not
/// write it.
#[test]
fn a_module_file_named_only_the_extension_is_refused() {
    let directory = ScratchDirectory::new("project-bare-extension");
    let app = asking_app(&["manifest at: 'Util'"]);
    write_project(
        &directory,
        &[("App.ns", &app), ("libs/.ns", &util(None, "a"))],
        r#"{ "main": "App.ns", "modules": ["libs/.ns"] }"#,
    );
    let stderr = refused(&run(directory.path()));
    assert!(
        stderr.contains("`libs/.ns` names no file: its name is only `.ns`"),
        "stderr: {stderr}"
    );
}

/// `newspeak.` belongs to the modules the binary ships: a program's module
/// may neither declare an id there nor be given one by `as`, nor may a
/// program that is one source file.
#[test]
fn an_id_in_newspeak_is_refused() {
    let refusal = "lies in the namespace `newspeak.`, which belongs to the modules ns-next ships";
    let directory = ScratchDirectory::new("project-reserved");
    let app = asking_app(&["manifest at: 'newspeak.json.Json'"]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            (
                "Json.ns",
                indoc! {"
                    (* :module: newspeak.json.Json *)
                    class Json = Object new () () : ()
                "},
            ),
            ("Util.ns", &util(None, "a")),
        ],
        r#"{ "main": "App.ns", "modules": ["Json.ns"] }"#,
    );
    let stderr = refused(&run(directory.path()));
    assert!(
        stderr.contains(&format!("`newspeak.json.Json` {refusal}")),
        "stderr: {stderr}"
    );
    // An `as` outside the namespace does not excuse a declaration inside it.
    std::fs::write(
        directory.join("newspeak.json"),
        r#"{ "main": "App.ns", "modules": [{ "path": "Json.ns", "as": "legacy.Json" }] }"#,
    )
    .unwrap();
    let stderr = refused(&run(directory.path()));
    assert!(
        stderr.contains(&format!("`newspeak.json.Json` {refusal}")),
        "stderr: {stderr}"
    );
    std::fs::write(
        directory.join("newspeak.json"),
        r#"{ "main": "App.ns", "modules": [{ "path": "Util.ns", "as": "newspeak.Util" }] }"#,
    )
    .unwrap();
    let stderr = refused(&run(directory.path()));
    assert!(
        stderr.contains(&format!("`newspeak.Util` {refusal}")),
        "stderr: {stderr}"
    );
    std::fs::write(
        directory.join("Hello.ns"),
        format!("(* :module: newspeak.Hello *)\n{HELLO}"),
    )
    .unwrap();
    let stderr = refused(&run(&directory.join("Hello.ns")));
    assert!(
        stderr.contains(&format!("`newspeak.Hello` {refusal}")),
        "stderr: {stderr}"
    );
}

/// Several versions match: the highest is taken, and a warning on stderr
/// names the ones matched and the one taken -- after the application's
/// assembly for the requests it made, and after `main:args:` for those
/// made since, never twice for one request.
#[test]
fn the_highest_matching_version_is_taken_and_warned() {
    let directory = ScratchDirectory::new("project-highest");
    let app = indoc! {"
        class App packageUsing: manifest = Object new (
          |
            private modules = manifest.
            private Util = manifest at: 'com.acme.util.Util' version: '2'.
          |
        ) (
          public main: platform args: arguments = (
            platform transcript
                show: Util new answer;
                newLine;
                show: (modules at: 'com.acme.util.Util' version: '2.1') new answer;
                newLine;
                show: (modules at: 'com.acme.util.Util' version: '2') new answer;
                newLine.
          )
        ) : ()
    "};
    write_project(
        &directory,
        &[
            ("App.ns", app),
            ("libs/a/Util.ns", &util(Some("2.3.1"), "two three one")),
            ("libs/b/Util.ns", &util(Some("2.1.0"), "two one zero")),
            ("libs/c/Util.ns", &util(Some("3.0.0"), "three")),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/a/Util.ns", "libs/b/Util.ns", "libs/c/Util.ns"] }"#,
    );
    let out = run(directory.path());
    assert_eq!(
        succeeded(&out),
        "two three one\ntwo one zero\ntwo three one\n"
    );
    let warning = "warning: `com.acme.util.Util` version 2 matched 2.1.0, 2.3.1; took 2.3.1\n";
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("{warning}{warning}")
    );
    // `build` runs the assembly and warns of its request; `load` warns of
    // the one `main:args:` makes, and not again of the assembly's, which
    // the kept manifest still records.
    let image = directory.join("app.img");
    let built = ns_next()
        .arg("build")
        .arg(directory.path())
        .arg(&image)
        .output()
        .unwrap();
    succeeded(&built);
    assert_eq!(String::from_utf8_lossy(&built.stderr), warning);
    let loaded = ns_next().arg("load").arg(&image).output().unwrap();
    assert_eq!(
        succeeded(&loaded),
        "two three one\ntwo one zero\ntwo three one\n"
    );
    assert_eq!(String::from_utf8_lossy(&loaded.stderr), warning);
}

/// The only stderr a run writes beside the trace before it ends is the
/// host's warning of an ambiguous request, between the assembly's run and
/// `main:args:`'s -- a program has no stream of its own to stderr, its
/// transcript writing stdout -- and each of its lines stays whole among
/// the trace's lines of both runs, each written in one write.
#[test]
fn a_warning_between_runs_stays_whole_among_the_trace_lines() {
    let directory = ScratchDirectory::new("project-warning-traced");
    let app = indoc! {"
        class App packageUsing: manifest = Object new (
          |
            private modules = manifest.
            private Util = manifest at: 'com.acme.util.Util' version: '2'.
          |
        ) (
          public main: platform args: arguments = (
            platform transcript
                show: (modules at: 'com.acme.util.Util' version: '2') new answer;
                newLine.
          )
        ) : ()
    "};
    write_project(
        &directory,
        &[
            ("App.ns", app),
            ("libs/a/Util.ns", &util(Some("2.3.1"), "two three one")),
            ("libs/b/Util.ns", &util(Some("2.1.0"), "two one zero")),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/a/Util.ns", "libs/b/Util.ns"] }"#,
    );
    let out = ns_next()
        .arg("run")
        .arg("--trace=all")
        .arg(directory.path())
        .output()
        .unwrap();
    assert_eq!(succeeded(&out), "two three one\n");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let warning = "warning: `com.acme.util.Util` version 2 matched 2.1.0, 2.3.1; took 2.3.1";
    assert!(
        stderr
            .lines()
            .all(|line| line == warning || line.starts_with('[')),
        "stderr: {stderr}"
    );
    assert_eq!(
        stderr.lines().filter(|line| *line == warning).count(),
        2,
        "stderr: {stderr}"
    );
    assert!(
        stderr.lines().any(|line| line.starts_with("[caches] ")),
        "stderr: {stderr}"
    );
}

/// A program that is one source file is named by its file, which ends in
/// `.ns` as every module's does, so that `build` can write its path; any
/// other is refused before anything runs.
#[test]
fn a_source_file_not_ending_in_the_extension_is_refused() {
    let directory = ScratchDirectory::new("source-file-extension");
    let file = directory.join("Solo.txt");
    std::fs::write(&file, HELLO).unwrap();
    let stderr = refused(&run(&file));
    assert!(
        stderr.contains("`Solo.txt` does not end in `.ns`"),
        "stderr: {stderr}"
    );
}

/// A range that names no pre-release matches none, so `2` takes `2.0.0`
/// beside `2.1.0-beta.1`, and only the beta's own version takes the beta.
#[test]
fn the_manifest_takes_no_beta_for_a_major_range() {
    let directory = ScratchDirectory::new("project-beta");
    let app = asking_app(&[
        "manifest at: 'com.acme.util.Util' version: '2'",
        "manifest at: 'com.acme.util.Util' version: '2.1.0-beta.1'",
    ]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            ("libs/beta/Util.ns", &util(Some("2.1.0-beta.1"), "beta")),
            ("libs/release/Util.ns", &util(Some("2.0.0"), "release")),
        ],
        r#"{ "main": "App.ns", "modules": ["libs/beta/Util.ns", "libs/release/Util.ns"] }"#,
    );
    let out = run(directory.path());
    assert_eq!(succeeded(&out), "release\nbeta\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

/// The manifest is asked with a string, so a module named like a public
/// member of every object is no different from any other.
#[test]
fn a_module_named_like_an_object_member_is_reachable() {
    let directory = ScratchDirectory::new("project-named-like-a-member");
    let app = asking_app(&["manifest at: 'printString'"]);
    write_project(
        &directory,
        &[
            ("App.ns", &app),
            (
                "printString.ns",
                indoc! {"
                    class printString = Object new () (
                      public answer = ( ^'from the module' )
                    ) : ()
                "},
            ),
        ],
        r#"{ "main": "App.ns", "modules": ["printString.ns"] }"#,
    );
    assert_eq!(succeeded(&run(directory.path())), "from the module\n");
}

/// `WeakMap>>at:put:` holds its key until the value is stored, under a key
/// it has as under a new one: here a collection at every safepoint falls
/// between the two, the methods of `Ephemeron` pushed as any other's and
/// the program interpreted, since a primitive method's leaf and machine
/// code pass no safepoint there. An entry cleared there would hold the
/// value stored after for good.
#[cfg(debug_assertions)]
// spec: runtime.memory.variable-lifetime
// spec: runtime.memory.ephemeron
#[test]
fn a_weak_map_holds_its_key_until_the_value_is_stored() {
    let golden =
        common::golden("library/weak/a_weak_map_keeps_no_value_whose_key_dies_in_the_call");
    let output = ns_next()
        .env("NS_NEXT_NO_JIT", "1")
        .env("NS_NEXT_NO_PRIMITIVE_METHODS", "1")
        .env(StressMode::CollectHeap.variable(), "1")
        .arg("run")
        .arg(&golden)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        common::normalize_newlines(&String::from_utf8_lossy(&output.stdout)),
        "0\n0\n0\n"
    );
}
