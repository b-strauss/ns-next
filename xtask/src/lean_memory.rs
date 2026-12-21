//! The `lean` group's memory check (`docs/design/formal-model.md`, "The
//! project and its gate"): every module of the formal model elaborates in
//! at most `BUDGET`, and the gate fails naming each module over it. The CI
//! job "formal model" runs on a runner of 16 GB, where Lake elaborates up
//! to four modules at once, so a module of more than 3 GB can take the
//! runner down; a runner out of memory names no module and ends the job
//! with a shutdown signal, and the development machine, with far more
//! memory, passes the same build. The budget is the user's decision of
//! 2026-12-21 (the skill `lean-memory-budget`).
//!
//! What is measured is a process's private memory, never the pages of
//! the files it maps: Lean maps every imported `.olean`, which a resident
//! figure counts -- 250 to 500 MB even for a module of a few lines on
//! Linux -- though those pages are shared between the four `lean`s at
//! once and reclaimable, and are not what takes a runner down.
//!
//! The check measures the gate's own `lake build` rather than building
//! every module a second time: a sampler polls the process table while
//! the build runs and keeps, for each `lean` process whose command line
//! names a source of the model, the largest private resident memory it
//! saw: on Linux `RssAnon` and `RssShmem` in `/proc/<pid>/status`, on
//! Windows the private working set of the process performance counters,
//! which one long-lived PowerShell reads through CIM. Neither system
//! keeps a peak of it, so the figure is the largest of the samples: a
//! peak shorter than a poll's interval -- 50 milliseconds on Linux, about
//! 150 on Windows, whose two queries take about 100 -- can fall between
//! two of them, and a poll misses the growth in a process's last
//! interval before it exits and a process whose whole life falls between
//! two polls. Lean's memory grows over a module's elaboration and seldom
//! falls, so the largest sample lies within one interval's growth of the
//! peak. The peaks Windows does keep count the mapped files: the peak
//! working set their touched pages, the peak private commit,
//! `PeakPageFileUsage`, every copy-on-write view Lean maps an `.olean`
//! by, touched or not -- 3,891 MB for the lexical model's examples, whose
//! private working set peaked at 1,769 MB and whose `RssAnon` on Linux
//! at 1,625 MB. The other routes were
//! weighed and refused: Lake runs the `lean` beside it in the toolchain,
//! and a wrapper in its place needs a sysroot of its own (`LEAN_SYSROOT`,
//! `LAKE_OVERRIDE_LEAN`) whose Lean, githash and libraries Lake hashes
//! into every trace, rebuilding the world; Lean's own `-M` refuses
//! beyond a limit but reports no figure; and a child's peak read after
//! it exits needs `getrusage` or `GetProcessMemoryInfo`, a platform call
//! xtask, which forbids `unsafe`, cannot make.
//!
//! Lake rebuilds only what changed, so the modules the build rebuilt are
//! told by their `.olean`s, whose time or size changed, and each must
//! have been measured: one the sampler did not see -- a module elaborated
//! between two polls -- is measured again alone, and one never measured
//! fails the check, so that it cannot pass by seeing nothing. A module
//! taken unchanged from Lake's directory was measured by the build that
//! wrote it: Lake rebuilds a module whenever its source, an import's
//! trace or the toolchain changed, so every module a pull request changes,
//! and every module that imports one, is rebuilt and measured by its
//! run, whatever the CI's restored Lake directory holds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

/// The most private memory one module's `lean` may reach: Lake
/// elaborates up to four modules at once on the runner's 16 GB.
pub const BUDGET: u64 = 3 * MEBIBYTES_PER_GIBIBYTE * BYTES_PER_MEBIBYTE;

const BYTES_PER_KIBIBYTE: u64 = 1024;
const BYTES_PER_MEBIBYTE: u64 = 1024 * BYTES_PER_KIBIBYTE;
const MEBIBYTES_PER_GIBIBYTE: u64 = 1024;

/// How often the sampler reads the process table: short against the
/// shortest module's elaboration, a few hundred milliseconds, and cheap
/// against a build that keeps four threads busy.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Where Lake writes the model's own `.olean`s, relative to the model's
/// directory; the dependencies' lie under `.lake/packages/`.
const LIBRARY: &str = ".lake/build/lib/lean";

/// Each module's peak private memory in bytes, by module name.
pub type Peaks = BTreeMap<String, u64>;

/// What the check found once nothing failed.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Lake rebuilt nothing, so nothing was measured.
    NothingRebuilt,
    /// Every module rebuilt was measured within the budget.
    Measured,
}

/// `lake build`, run by `build`, measured: the build's own outcome first,
/// then the figures, then the judgement.
pub fn build_and_measure(model: &Path, build: Command) -> Result<(), String> {
    let before = oleans(model)?;
    let mut peaks = sample_while(model, build)?;
    let after = oleans(model)?;
    let rebuilt = rebuilt_modules(&before, &after);
    let unseen: Vec<String> = rebuilt
        .iter()
        .filter(|module| !peaks.contains_key(*module))
        .cloned()
        .collect();
    if !unseen.is_empty() {
        println!(
            "\nnot seen during the build, measured again alone: {}",
            unseen.join(", ")
        );
        for module in &unseen {
            let mut alone = Command::new("lake");
            alone
                .args(["env", "lean"])
                .arg(model.join(source_of(module)))
                .current_dir(model)
                .stdout(Stdio::null());
            let measured = sample_while(model, alone)?;
            if let Some(peak) = measured.get(module) {
                peaks.insert(module.clone(), *peak);
            }
        }
    }
    print_peaks(&peaks);
    match judge(&peaks, &rebuilt, BUDGET)? {
        Verdict::NothingRebuilt => {
            println!("Lake rebuilt no module of the model; nothing to measure");
        }
        Verdict::Measured => println!(
            "modules rebuilt and measured: {}, every one within {} MB",
            rebuilt.len(),
            mebibytes(BUDGET)
        ),
    }
    Ok(())
}

/// Runs `command` while the sampler watches, and answers what it saw.
/// A command that fails fails the measurement, after the figures are
/// printed, so that a build that ran out of memory still shows them.
fn sample_while(model: &Path, mut command: Command) -> Result<Peaks, String> {
    let sampler = Sampler::start(model)?;
    let status = command.status();
    let peaks = sampler.stop()?;
    let status = status.map_err(|error| format!("could not start: {error}"))?;
    if !status.success() {
        print_peaks(&peaks);
        return Err(format!("{status}"));
    }
    Ok(peaks)
}

/// The decision: every module Lake rebuilt measured, and every measured
/// module within `budget`.
pub fn judge(peaks: &Peaks, rebuilt: &BTreeSet<String>, budget: u64) -> Result<Verdict, String> {
    let mut failures = Vec::new();
    let unmeasured: Vec<&str> = rebuilt
        .iter()
        .filter(|module| !peaks.contains_key(*module))
        .map(String::as_str)
        .collect();
    if !unmeasured.is_empty() {
        failures.push(format!(
            "modules Lake rebuilt that no measurement saw: {}",
            unmeasured.join(", ")
        ));
    }
    let mut over: Vec<(&String, &u64)> = peaks.iter().filter(|(_, peak)| **peak > budget).collect();
    over.sort_by(|left, right| right.1.cmp(left.1));
    if !over.is_empty() {
        let named: Vec<String> = over
            .iter()
            .map(|(module, peak)| format!("{module} ({} MB)", mebibytes(**peak)))
            .collect();
        failures.push(format!(
            "modules over the memory budget of {} MB: {}",
            mebibytes(budget),
            named.join(", ")
        ));
    }
    if !failures.is_empty() {
        return Err(failures.join("\nand "));
    }
    if rebuilt.is_empty() && peaks.is_empty() {
        Ok(Verdict::NothingRebuilt)
    } else {
        Ok(Verdict::Measured)
    }
}

fn print_peaks(peaks: &Peaks) {
    if peaks.is_empty() {
        return;
    }
    let mut sorted: Vec<(&String, &u64)> = peaks.iter().collect();
    sorted.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
    println!(
        "\npeak private memory of each module elaborated (budget {} MB):",
        mebibytes(BUDGET)
    );
    for (module, peak) in sorted {
        println!("{:>8} MB  {module}", mebibytes(*peak));
    }
}

/// `bytes` in whole mebibytes, rounded to the nearest.
fn mebibytes(bytes: u64) -> u64 {
    (bytes + BYTES_PER_MEBIBYTE / 2) / BYTES_PER_MEBIBYTE
}

/// The source file of `module`, relative to the model's directory; the
/// measurement alone names it absolute, since Windows' sampler reads no
/// process's working directory.
fn source_of(module: &str) -> PathBuf {
    PathBuf::from(format!("{}.lean", module.replace('.', "/")))
}

/// The model's `.olean`s with their time and size, by module.
fn oleans(model: &Path) -> Result<BTreeMap<String, (SystemTime, u64)>, String> {
    let library = model.join(LIBRARY);
    let mut found = BTreeMap::new();
    if !library.exists() {
        return Ok(found);
    }
    let mut pending = vec![library.clone()];
    while let Some(directory) = pending.pop() {
        let entries = std::fs::read_dir(&directory)
            .map_err(|error| format!("read {}: {error}", directory.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("read {}: {error}", directory.display()))?;
            let path = entry.path();
            let metadata = entry
                .metadata()
                .map_err(|error| format!("read {}: {error}", path.display()))?;
            if metadata.is_dir() {
                pending.push(path);
                continue;
            }
            let Ok(relative) = path.strip_prefix(&library) else {
                continue;
            };
            let relative = relative.to_string_lossy().replace('\\', "/");
            if let Some(module) = module_of_olean(&relative) {
                let modified = metadata
                    .modified()
                    .map_err(|error| format!("read {}: {error}", path.display()))?;
                found.insert(module, (modified, metadata.len()));
            }
        }
    }
    Ok(found)
}

/// The module whose `.olean` lies at `relative`, a path below the
/// library with `/` between its parts.
pub fn module_of_olean(relative: &str) -> Option<String> {
    relative
        .strip_suffix(".olean")
        .map(|stem| stem.replace('/', "."))
}

/// The modules whose `.olean` is new or changed in time or size.
pub fn rebuilt_modules<Stamp: PartialEq>(
    before: &BTreeMap<String, Stamp>,
    after: &BTreeMap<String, Stamp>,
) -> BTreeSet<String> {
    after
        .iter()
        .filter(|(module, stamp)| before.get(*module) != Some(*stamp))
        .map(|(module, _)| module.clone())
        .collect()
}

/// The module a `lean` process elaborates, from its arguments: the first
/// that names a `.lean` file of the model, outside Lake's directory, whose
/// dependencies' modules are not the model's. A relative source is read
/// against the process's `working_directory`, and without one names no
/// module: a `lean` run by hand elsewhere -- a copy of a module bisected
/// under `.temp/` -- names a path that only looks like the model's. A
/// language server or one of its workers is no build and is skipped.
pub fn module_of_arguments(
    arguments: &[String],
    model: &str,
    working_directory: Option<&str>,
) -> Option<String> {
    if arguments
        .iter()
        .any(|argument| argument == "--server" || argument == "--worker")
    {
        return None;
    }
    arguments
        .iter()
        .find(|argument| argument.ends_with(".lean"))
        .and_then(|source| {
            let source = source.replace('\\', "/");
            if is_absolute(&source) {
                module_of_source(&source, model)
            } else {
                let directory = working_directory?.replace('\\', "/");
                let source = source.trim_start_matches("./");
                module_of_source(
                    &format!("{}/{source}", directory.trim_end_matches('/')),
                    model,
                )
            }
        })
}

/// The module of the source file at the absolute path `source`, or
/// `None` for a file outside the model's directory `model` or inside
/// Lake's directory. Paths compare with `/` between their parts and
/// without regard to ASCII case, as Windows names files; a path through
/// `..` is no module, since it may lead out of the model.
pub fn module_of_source(source: &str, model: &str) -> Option<String> {
    let source = source.replace('\\', "/");
    let model = model.replace('\\', "/");
    let model = model.trim_end_matches('/');
    let prefix = source.get(..model.len())?;
    if !prefix.eq_ignore_ascii_case(model) {
        return None;
    }
    let relative = source[model.len()..].strip_prefix('/')?;
    if relative.starts_with(".lake/") || relative.split('/').any(|part| part == "..") {
        return None;
    }
    relative
        .strip_suffix(".lean")
        .map(|stem| stem.replace('/', "."))
}

/// Whether `path`, with `/` between its parts, is absolute on Linux or
/// on Windows, drive letter or share.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/') || (bytes.len() > 2 && bytes[1] == b':' && bytes[2] == b'/')
}

/// The private resident memory in `/proc/<pid>/status`'s text, in
/// bytes: its anonymous pages, `RssAnon`, and its shared memory,
/// `RssShmem`, which no file backs either; `RssFile`, the mapped files'
/// pages, is left out. `None` without an `RssAnon` line.
pub fn private_of_status(status: &str) -> Option<u64> {
    let field = |name: &str| -> Option<u64> {
        let line = status.lines().find(|line| line.starts_with(name))?;
        let mut words = line[name.len()..].split_whitespace();
        let kibibytes: u64 = words.next()?.parse().ok()?;
        (words.next() == Some("kB")).then_some(kibibytes * BYTES_PER_KIBIBYTE)
    };
    Some(field("RssAnon:")? + field("RssShmem:").unwrap_or(0))
}

/// A Windows command line split into its arguments: a double quote
/// toggles quoting, whitespace outside quotes separates. Lake quotes
/// every argument and writes no escaped quote, so the full rules of
/// `CommandLineToArgvW` are not needed.
pub fn split_command_line(line: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in line.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            _ if character.is_whitespace() && !quoted => {
                if started {
                    arguments.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            _ => {
                current.push(character);
                started = true;
            }
        }
    }
    if started {
        arguments.push(current);
    }
    arguments
}

/// One line of the Windows sampler, `<pid>\t<private bytes>\t<command
/// line>`: the private working set in bytes and the arguments.
pub fn parse_windows_sample(line: &str) -> Option<(u64, Vec<String>)> {
    let mut fields = line.splitn(3, '\t');
    let _process: u32 = fields.next()?.trim().parse().ok()?;
    let bytes: u64 = fields.next()?.trim().parse().ok()?;
    let command_line = fields.next()?;
    Some((bytes, split_command_line(command_line)))
}

/// Raises `module`'s peak in `peaks` to `peak` where it is higher.
fn record(peaks: &mut Peaks, module: String, peak: u64) {
    let entry = peaks.entry(module).or_insert(0);
    *entry = (*entry).max(peak);
}

/// The process table watched on a thread of its own until `stop`.
struct Sampler {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Result<Peaks, String>>,
    /// The PowerShell that polls on Windows, killed at `stop`.
    child: Option<Child>,
}

impl Sampler {
    /// The sampler of this platform. Chosen by `cfg!` rather than
    /// `#[cfg]`, so that every platform compiles, lints and tests both
    /// samplers' code.
    fn start(model: &Path) -> Result<Sampler, String> {
        if cfg!(target_os = "linux") {
            Sampler::reading_proc(model)
        } else if cfg!(windows) {
            Sampler::polling_cim(model)
        } else {
            Err(
                "the formal model's memory check reads the process table on Linux and \
                 Windows only; this platform's build is unmeasured"
                    .to_string(),
            )
        }
    }

    /// On Linux, a thread reading `/proc`.
    fn reading_proc(model: &Path) -> Result<Sampler, String> {
        let model = model.display().to_string();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let mut peaks = Peaks::new();
            // Each process's module, read from its command line once;
            // dropped when the process is gone, so that a reused id is
            // read afresh.
            let mut modules: std::collections::HashMap<u32, Option<String>> =
                std::collections::HashMap::new();
            loop {
                let finished = stopped.load(Ordering::Acquire);
                let mut seen = Vec::new();
                let entries =
                    std::fs::read_dir("/proc").map_err(|error| format!("read /proc: {error}"))?;
                for entry in entries.flatten() {
                    let Some(process) = entry
                        .file_name()
                        .to_str()
                        .and_then(|name| name.parse::<u32>().ok())
                    else {
                        continue;
                    };
                    let directory = entry.path();
                    let is_lean = std::fs::read_to_string(directory.join("comm"))
                        .is_ok_and(|name| name.trim_end() == "lean");
                    if !is_lean {
                        continue;
                    }
                    seen.push(process);
                    let module = modules.entry(process).or_insert_with(|| {
                        let command_line =
                            std::fs::read(directory.join("cmdline")).unwrap_or_default();
                        let arguments: Vec<String> = command_line
                            .split(|byte| *byte == 0)
                            .map(|argument| String::from_utf8_lossy(argument).into_owned())
                            .collect();
                        let working_directory = std::fs::read_link(directory.join("cwd"))
                            .ok()
                            .map(|path| path.display().to_string());
                        module_of_arguments(&arguments, &model, working_directory.as_deref())
                    });
                    let Some(module) = module.clone() else {
                        continue;
                    };
                    if let Some(peak) = std::fs::read_to_string(directory.join("status"))
                        .ok()
                        .as_deref()
                        .and_then(private_of_status)
                    {
                        record(&mut peaks, module, peak);
                    }
                }
                modules.retain(|process, _| seen.contains(process));
                if finished {
                    return Ok(peaks);
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        });
        Ok(Sampler {
            stop,
            thread,
            child: None,
        })
    }

    /// On Windows, one PowerShell that queries CIM in a loop and prints,
    /// a line each, every `lean.exe`'s private working set, from the
    /// process performance counters, with its command line, from
    /// `Win32_Process`, joined by the process id: a PowerShell started for
    /// every poll would take longer to start than a poll's interval. The
    /// first query of the counters takes seconds, so it is made before
    /// the first line, `ready`, which the build waits for, so that no
    /// module elaborates unwatched.
    fn polling_cim(model: &Path) -> Result<Sampler, String> {
        use std::io::BufRead;
        let script = format!(
            "$out = [Console]::Out; \
             $null = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter \"Name like 'lean%'\"; \
             $out.WriteLine('ready'); $out.Flush(); \
             while ($true) {{ \
               $commands = @{{}}; \
               Get-CimInstance Win32_Process -Filter \"Name='lean.exe'\" | ForEach-Object {{ \
                 $commands[[uint32]$_.ProcessId] = $_.CommandLine }}; \
               if ($commands.Count -gt 0) {{ \
                 Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter \"Name like 'lean%'\" | \
                 ForEach-Object {{ \
                   $command = $commands[[uint32]$_.IDProcess]; \
                   if ($command) {{ \
                     $out.WriteLine(\"$($_.IDProcess)`t$($_.WorkingSetPrivate)`t$command\") }} }} }}; \
               $out.Flush(); Start-Sleep -Milliseconds {} }}",
            POLL_INTERVAL.as_millis()
        );
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdout(Stdio::piped())
            .stdin(Stdio::null())
            .spawn()
            .map_err(|error| format!("start the memory sampler, powershell.exe: {error}"))?;
        let output = child.stdout.take().expect("the sampler's output is piped");
        let model = model.display().to_string();
        let (ready, started) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut peaks = Peaks::new();
            let mut lines = std::io::BufReader::new(output).lines();
            match lines.next() {
                Some(Ok(line)) if line.trim() == "ready" => {
                    let _ = ready.send(());
                }
                _ => return Err("the memory sampler did not start".to_string()),
            }
            for line in lines {
                let line = line.map_err(|error| format!("read the memory sampler: {error}"))?;
                if let Some((peak, arguments)) = parse_windows_sample(&line)
                    && let Some(module) = module_of_arguments(&arguments, &model, None)
                {
                    record(&mut peaks, module, peak);
                }
            }
            Ok(peaks)
        });
        let sampler = Sampler {
            stop: Arc::new(AtomicBool::new(false)),
            thread,
            child: Some(child),
        };
        if started.recv().is_err() {
            return Err(sampler
                .stop()
                .err()
                .unwrap_or_else(|| "the memory sampler did not start".to_string()));
        }
        Ok(sampler)
    }

    /// Stops the sampler after one last poll, and answers what it saw.
    fn stop(mut self) -> Result<Peaks, String> {
        self.stop.store(true, Ordering::Release);
        if let Some(child) = &mut self.child {
            // A last sample would show no process that ran: the build has
            // ended, and a process gone takes its peak with it.
            let _ = child.kill();
            let _ = child.wait();
        }
        self.thread
            .join()
            .map_err(|_| "the memory sampler panicked".to_string())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "D:\\Workspace\\ns-next\\formal-model";

    fn strings(arguments: &[&str]) -> Vec<String> {
        arguments
            .iter()
            .map(|argument| argument.to_string())
            .collect()
    }

    /// Lake on Windows names the source by its absolute path, quoted; the
    /// module is its path below the model.
    #[test]
    fn a_windows_command_line_names_its_module() {
        let line = "1234\t281493504\t\"c:\\Users\\me\\.elan\\toolchains\\leanprover--lean4---v4.36.0\\bin\\lean.exe\" \
                    \"D:\\Workspace\\ns-next\\formal-model\\FormalModel\\Grammar\\Examples.lean\" \
                    \"-o\" \"D:\\Workspace\\ns-next\\formal-model\\.lake\\build\\lib\\lean\\FormalModel\\Grammar\\Examples.olean\" \
                    \"--json\"";
        let (peak, arguments) = parse_windows_sample(line).expect("a sample");
        assert_eq!(peak, 281_493_504);
        assert_eq!(arguments.len(), 5);
        assert_eq!(
            module_of_arguments(&arguments, MODEL, None).as_deref(),
            Some("FormalModel.Grammar.Examples")
        );
        assert_eq!(
            module_of_arguments(&arguments, &MODEL.to_lowercase(), None).as_deref(),
            Some("FormalModel.Grammar.Examples")
        );
        assert_eq!(parse_windows_sample("ready"), None);
        assert_eq!(parse_windows_sample("12\t\t"), None);
    }

    /// On Linux the arguments come apart at their NULs; a relative source
    /// is relative to the model, where Lake runs.
    #[test]
    fn a_linux_command_line_names_its_module() {
        let model = "/home/runner/work/ns-next/ns-next/formal-model";
        let absolute = strings(&[
            "/home/runner/.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean",
            "/home/runner/work/ns-next/ns-next/formal-model/Differential/Lexer.lean",
            "-o",
            "x.olean",
        ]);
        assert_eq!(
            module_of_arguments(&absolute, model, None).as_deref(),
            Some("Differential.Lexer")
        );
        let relative = strings(&["lean", "./CheckAxioms.lean"]);
        assert_eq!(
            module_of_arguments(&relative, model, Some(model)).as_deref(),
            Some("CheckAxioms")
        );
        let below = strings(&["lean", "Lexer.lean"]);
        assert_eq!(
            module_of_arguments(&below, model, Some(&format!("{model}/Differential"))).as_deref(),
            Some("Differential.Lexer")
        );
        // A copy run by hand under `.temp/` names a relative path that
        // looks like a module's, but is no module of the model.
        let elsewhere = strings(&["lean", "FormalModel/Lexical/Examples.lean"]);
        assert_eq!(
            module_of_arguments(&elsewhere, model, Some("/home/runner/.temp/memory")),
            None
        );
        assert_eq!(module_of_arguments(&elsewhere, model, None), None);
    }

    /// A dependency's module, a file outside the model and a language
    /// server are no module of the model.
    #[test]
    fn only_the_models_own_sources_are_its_modules() {
        let dependency = format!("{MODEL}\\.lake\\packages\\batteries\\Batteries\\Data\\List.lean");
        assert_eq!(module_of_source(&dependency, MODEL), None);
        assert_eq!(module_of_source("C:\\elsewhere\\Other.lean", MODEL), None);
        assert_eq!(module_of_source("/elsewhere/Other.lean", MODEL), None);
        let outside = format!("{MODEL}\\..\\Other.lean");
        assert_eq!(module_of_source(&outside, MODEL), None);
        let server = strings(&["lean", "--worker", "FormalModel.lean"]);
        assert_eq!(module_of_arguments(&server, MODEL, Some(MODEL)), None);
        assert_eq!(
            module_of_arguments(&strings(&["lean", "--githash"]), MODEL, None),
            None
        );
    }

    #[test]
    fn the_status_file_gives_the_private_resident_memory() {
        let status = "Name:\tlean\nVmHWM:\t 2621440 kB\nVmRSS:\t 2600000 kB\n\
                      RssAnon:\t 2000000 kB\nRssFile:\t 500000 kB\nRssShmem:\t 100000 kB\n";
        assert_eq!(private_of_status(status), Some(2_100_000 * 1024));
        let without_shared = "RssAnon:\t 2000000 kB\nRssFile:\t 500000 kB\n";
        assert_eq!(private_of_status(without_shared), Some(2_000_000 * 1024));
        assert_eq!(
            private_of_status("Name:\tlean\nVmHWM:\t 2621440 kB\n"),
            None
        );
        assert_eq!(private_of_status("RssAnon:\t12 MB\n"), None);
    }

    #[test]
    fn quotes_hold_an_argument_together() {
        assert_eq!(
            split_command_line("\"a b\" c  \"\" d"),
            strings(&["a b", "c", "", "d"])
        );
    }

    #[test]
    fn an_olean_names_its_module() {
        assert_eq!(
            module_of_olean("FormalModel/Lexical/Lexer.olean").as_deref(),
            Some("FormalModel.Lexical.Lexer")
        );
        assert_eq!(module_of_olean("FormalModel/Lexical/Lexer.ilean"), None);
    }

    #[test]
    fn a_new_or_changed_olean_is_a_rebuilt_module() {
        let before = BTreeMap::from([("A".to_string(), 1), ("B".to_string(), 2)]);
        let after = BTreeMap::from([
            ("A".to_string(), 1),
            ("B".to_string(), 3),
            ("C".to_string(), 1),
        ]);
        assert_eq!(
            rebuilt_modules(&before, &after),
            BTreeSet::from(["B".to_string(), "C".to_string()])
        );
    }

    /// Every module over the budget is named with its figure, the largest
    /// first, and a module rebuilt but never measured fails as well, so
    /// that a sampler that saw nothing cannot pass.
    #[test]
    fn the_judgement_names_every_module_over_the_budget_and_every_unmeasured_one() {
        let gibibyte = 1024 * 1024 * 1024;
        let peaks = Peaks::from([
            ("Small".to_string(), gibibyte),
            ("Large".to_string(), 5 * gibibyte),
            ("Larger".to_string(), 6 * gibibyte),
        ]);
        let rebuilt = BTreeSet::from(["Small".to_string(), "Large".to_string()]);
        let failure = judge(&peaks, &rebuilt, BUDGET).expect_err("over the budget");
        assert!(
            failure
                .contains("over the memory budget of 3072 MB: Larger (6144 MB), Large (5120 MB)"),
            "{failure}"
        );
        assert!(!failure.contains("Small"), "{failure}");
        let unseen = BTreeSet::from(["Small".to_string(), "Unseen".to_string()]);
        let failure = judge(&Peaks::new(), &unseen, BUDGET).expect_err("unmeasured");
        assert!(
            failure.contains("no measurement saw: Small, Unseen"),
            "{failure}"
        );
        assert_eq!(
            judge(&Peaks::new(), &BTreeSet::new(), BUDGET),
            Ok(Verdict::NothingRebuilt)
        );
        let within = Peaks::from([("Small".to_string(), gibibyte)]);
        let small = BTreeSet::from(["Small".to_string()]);
        assert_eq!(judge(&within, &small, BUDGET), Ok(Verdict::Measured));
        assert_eq!(judge(&within, &small, gibibyte), Ok(Verdict::Measured));
        assert!(judge(&within, &small, gibibyte - 1).is_err());
    }
}
