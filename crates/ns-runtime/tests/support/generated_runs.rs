//! Runs a check over the programs of many seeds (`generated_programs.rs`),
//! several at once, and says of each that fails how it is repeated alone.
//!
//! `NS_NEXT_GENERATED_PROGRAMS` is how many programs, `NS_NEXT_GENERATED_SEED`
//! the first one's seed; without the first, the few seeds each check holds.
//! `NS_NEXT_GENERATED_LEFT_OUT` names what they are made without
//! (`LeftOut`) and `NS_NEXT_GENERATED_THREADS` how many run at once. A
//! failure goes with its program into `target/generated-programs/`, as it was
//! first and made smaller where that keeps it failing alike, and so does the name of each program
//! that runs, taken away when it ends: a process that dies leaves it.

use super::generated_programs::{CONSTRUCTS, ENDED, FOOT, LeftOut, program};
use ns_runtime::trace_events::{TraceEvent, TraceEventKind};
use std::backtrace::{Backtrace, BacktraceStatus};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How many programs make a run that has to have run every construct. Of 3,000
/// programs the rarest runs in 83, so that a sound run of this many misses it five
/// times in a hundred million, and one of all of them less than once in a million
/// (the sum of `(1 - share)^600`). A run says which ran in the fewest programs:
/// one that ran in far fewer than 27 of 1,000 is to be made likelier.
const LARGE_RUN: u64 = 600;

/// How long one program may take in all its runs, past which one does not end:
/// ten times the longest there is on a runner of GitHub's, which is 20 seconds on
/// the development machine, whose threads are twice as fast (2026-12-30). A test
/// of it sets another, in seconds.
const LONGEST: Duration = Duration::from_secs(400);
const LONGEST_VARIABLE: &str = "NS_NEXT_GENERATED_LONGEST";

pub(crate) fn longest() -> Duration {
    (std::env::var(LONGEST_VARIABLE).ok()).map_or(LONGEST, |text| {
        Duration::from_secs(text.parse().expect("whole seconds"))
    })
}

/// The file the gate that started this process keeps locked while it runs, if
/// one did: the lock goes with the gate however it ends, and this process with
/// the lock. Whoever stops a gate stops it alone.
const GATE_VARIABLE: &str = "NS_NEXT_GENERATED_GATE";

/// Whether the gate that started this process has ended.
fn gate_has_ended() -> bool {
    std::env::var_os(GATE_VARIABLE).is_some_and(|path| {
        std::fs::File::open(path).is_ok_and(|file| file.try_lock_shared().is_ok())
    })
}

/// How long a failure is made smaller, and how many are.
const SHRINKING: Duration = Duration::from_secs(90);
const MOST_SHRUNK: usize = 4;

/// How many failures end a run.
const MOST_FAILURES: usize = 20;

/// What every variable the runtime or its tests read begins with.
const VARIABLES: &str = "NS_NEXT_";

/// The variables a repeating line spells itself or leaves out: how many threads
/// share the programs, how long one may take, who started it and where a test's
/// reach is recorded change no run.
const NOT_CARRIED: [&str; 7] = [
    "NS_NEXT_GENERATED_PROGRAMS",
    "NS_NEXT_GENERATED_SEED",
    "NS_NEXT_GENERATED_LEFT_OUT",
    "NS_NEXT_GENERATED_THREADS",
    LONGEST_VARIABLE,
    GATE_VARIABLE,
    "NS_NEXT_RECORD_REACH",
];

/// The settings of `variables` that may change what a run does, as a shell's
/// line begins with them, by name: each of the runtime's own, whoever set it --
/// a gate, a workflow or a hand --, so that a new one is in the line without
/// being named here.
fn settings(variables: impl Iterator<Item = (String, String)>) -> String {
    let mut carried: Vec<_> = variables
        .filter(|(name, _)| name.starts_with(VARIABLES) && !NOT_CARRIED.contains(&name.as_str()))
        .collect();
    carried.sort();
    let mut line = String::new();
    for (name, value) in carried {
        let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "_-+.,/:".contains(letter);
        if !value.is_empty() && value.chars().all(is_plain) {
            write!(line, "{name}={value} ").expect("a string takes it");
        } else {
            let quoted = value.replace('\'', r"'\''");
            write!(line, "{name}='{quoted}' ").expect("a string takes it");
        }
    }
    line
}

/// A failure is repeated under what it failed under: a check of the optimizing
/// compiler's that fails is a refusal, and no failure, without its variable.
#[test]
fn a_repeating_line_names_every_variable_that_changes_a_run() {
    let set = [
        ("PATH", "/bin"),
        ("NS_NEXT_NO_JIT", "1"),
        ("NS_NEXT_INTERNAL_FAILURES_PANIC", "1"),
        ("NS_NEXT_GENERATED_PROGRAMS", "4"),
        ("NS_NEXT_GENERATED_THREADS", "2"),
        ("NS_NEXT_NEWER_THAN_THIS_TEST", "it's new"),
    ];
    let set = set.map(|(name, value)| (name.to_owned(), value.to_owned()));
    assert_eq!(
        settings(set.into_iter()),
        "NS_NEXT_INTERNAL_FAILURES_PANIC=1 NS_NEXT_NEWER_THAN_THIS_TEST='it'\\''s new' \
         NS_NEXT_NO_JIT=1 "
    );
}

/// What tells one failure from another while a program is made smaller: that it
/// panicked, and with what, or that a run said something else than the
/// interpreter's. The numbers in it are the program's.
fn kind_of(failure: &str) -> String {
    if failure.contains("\n  expected ") || failure.contains(", expected ") {
        return "differs".to_owned();
    }
    let message = failure.rsplit("panicked: ").next().unwrap_or(failure);
    let first = message.lines().next().unwrap_or_default();
    first
        .chars()
        .filter(|letter| !letter.is_ascii_digit())
        .collect()
}

#[test]
fn a_failure_is_told_from_another_but_for_its_numbers() {
    let panicked = "Optimized, [CollectHeap]: panicked: internal: word 6 is read there a.rs:12:9";
    let elsewhere = "Baseline, []: panicked: internal: word 11 is read there a.rs:12:9";
    let differs = "Optimized, [], line 3\n  got      Some(\"panicked: no\")\n  expected None";
    assert_eq!(kind_of(panicked), kind_of(elsewhere));
    assert_ne!(
        kind_of(panicked),
        kind_of("Baseline, []: panicked: another a.rs:1:9")
    );
    assert_ne!(kind_of(panicked), kind_of(differs));
    assert_eq!(
        kind_of(differs),
        kind_of("Baseline: answered [1], expected [2]")
    );
}

/// What a run is told by its environment.
pub(crate) struct Seeds {
    first: u64,
    count: u64,
    left_out: LeftOut,
    threads: usize,
    /// Whether it names the seeds itself, rather than taking the check's own.
    is_asked_for: bool,
}

impl Seeds {
    /// The seeds the environment names, or else `held`.
    pub(crate) fn chosen_or(held: std::ops::Range<u64>) -> Seeds {
        let set = |name: &str| std::env::var(name).ok().filter(|text| !text.is_empty());
        let number = |name: &str| {
            set(name).map(|text| {
                (text.parse::<u64>()).unwrap_or_else(|_| panic!("{name}: `{text}` is no number"))
            })
        };
        let count = number("NS_NEXT_GENERATED_PROGRAMS");
        let threads = number("NS_NEXT_GENERATED_THREADS").map_or_else(
            || match count {
                Some(_) => std::thread::available_parallelism().map_or(1, usize::from),
                None => 1,
            },
            |threads| usize::try_from(threads).expect("few threads"),
        );
        let left_out = set("NS_NEXT_GENERATED_LEFT_OUT").map_or_else(LeftOut::default, |text| {
            LeftOut::parse(&text).unwrap_or_else(|refusal| panic!("{refusal}"))
        });
        Seeds {
            first: number("NS_NEXT_GENERATED_SEED").unwrap_or(held.start),
            count: count.unwrap_or(held.end - held.start),
            left_out,
            threads: threads.max(1),
            is_asked_for: count.is_some(),
        }
    }

    /// Whether there are enough whole programs that what a check is about has to
    /// have happened in one: the check's own, and as many as make a large run.
    pub(crate) fn have_to_reach(&self) -> bool {
        self.left_out.is_empty() && (!self.is_asked_for || self.count >= LARGE_RUN)
    }
}

/// What a check says of a program that passed.
#[derive(Default)]
pub(crate) struct Passed {
    /// How often each of `CONSTRUCTS` was run, or nothing from a check that
    /// does not read it.
    pub(crate) constructs: Vec<u64>,
    /// How many of the program's methods with each of `CONSTRUCTS` had
    /// optimized code, or nothing likewise.
    pub(crate) optimized: Vec<u64>,
    /// How many times what the check is about happened, as frames opened.
    pub(crate) reached: u64,
    /// How many times each other thing it is to reach happened, by name.
    pub(crate) happened: Vec<(&'static str, u64)>,
}

/// How often optimized code kept the ways of a scope it had inlined apart, past
/// the making of a block that names the scope's variables, and how often that was
/// more than a compile lays out: heard from its trace.
#[derive(Clone, Default)]
pub(crate) struct Splits(Rc<Cell<(u64, u64)>>);

impl Splits {
    pub(crate) fn hear(&self, event: &TraceEvent) {
        if let TraceEventKind::Split { in_body, apart, .. } = &event.kind {
            let (mut inlined, mut over_limit) = self.0.get();
            let is_inlined = (event.body.as_ref()).is_some_and(|body| body.name != in_body.name);
            inlined += u64::from(*apart && is_inlined);
            over_limit += u64::from(!*apart);
            self.0.set((inlined, over_limit));
        }
    }

    /// How many inlined scopes were split, by the name a run prints.
    pub(crate) fn inlined(&self) -> (&'static str, u64) {
        ("inlined scopes split", self.0.get().0)
    }

    /// How many scopes were not, being over the limit.
    #[allow(dead_code, reason = "only a unit test sets the limit")]
    pub(crate) fn over_limit(&self) -> (&'static str, u64) {
        ("scopes over the split's limit", self.0.get().1)
    }
}

/// What a check of a program without `LeftOut` says: how it failed otherwise.
type Checked = Result<Passed, String>;

fn directory() -> PathBuf {
    let manifest = std::env::var("CARGO_MANIFEST_DIR")
        .unwrap_or_else(|_| env!("CARGO_MANIFEST_DIR").to_owned());
    let repository = Path::new(&manifest).ancestors().nth(2);
    (repository.expect("a crate lies two levels down")).join("target/generated-programs")
}

fn message(panicked: &(dyn std::any::Any + Send)) -> String {
    let text = (panicked.downcast_ref::<String>().cloned())
        .or_else(|| panicked.downcast_ref::<&str>().map(ToString::to_string));
    text.unwrap_or_else(|| "a panic without a message".to_owned())
}

thread_local! {
    /// Where this thread's last panic was, which a caught one does not say.
    static PANICKED_AT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Has a panic remembered rather than printed: a run that makes failures
/// smaller has hundreds, and says itself what each program came to.
fn remember_panics() {
    panic::set_hook(Box::new(|panicked| {
        let mut place = panicked
            .location()
            .map(ToString::to_string)
            .unwrap_or_default();
        // Where `RUST_BACKTRACE` asks for one.
        let trace = Backtrace::capture();
        if trace.status() == BacktraceStatus::Captured {
            write!(place, "\n{trace}").expect("a string takes it");
        }
        PANICKED_AT.set(place);
    }));
}

/// What a thread runs, made without what, and since when.
type Running = Mutex<Option<(u64, LeftOut, Instant)>>;

struct Run<'check, Check> {
    /// The test, as nextest filters by it.
    test: &'static str,
    check: &'check Check,
    running: Vec<Running>,
}

impl<Check: Fn(u64, &LeftOut) -> Checked + Sync> Run<'_, Check> {
    fn checked(&self, seed: u64, left_out: &LeftOut) -> Checked {
        panic::catch_unwind(AssertUnwindSafe(|| (self.check)(seed, left_out))).unwrap_or_else(
            |panicked| Err(format!("{} {}", message(&*panicked), PANICKED_AT.take())),
        )
    }

    /// The command that runs this check over the program of `seed` alone.
    fn repeated(&self, seed: u64, left_out: &LeftOut) -> String {
        let mut line = settings(std::env::vars());
        write!(
            line,
            "NS_NEXT_GENERATED_PROGRAMS=1 NS_NEXT_GENERATED_SEED={seed} "
        )
        .expect("a string takes it");
        if !left_out.is_empty() {
            write!(line, "NS_NEXT_GENERATED_LEFT_OUT={left_out} ").expect("a string takes it");
        }
        line += "cargo nextest run -p ns-runtime ";
        if !cfg!(debug_assertions) {
            line += "--cargo-profile release-checks ";
        }
        line + &format!("-E 'test({})'", self.test)
    }

    /// `left_out` with as much more left out as leaves the program failing alike
    /// (`kind_of`), halves first and then ever smaller pieces, and how it fails
    /// then.
    fn smaller(
        &self,
        seed: u64,
        left_out: &LeftOut,
        failure: String,
        running: &Running,
    ) -> (LeftOut, String) {
        let started = Instant::now();
        let kind = kind_of(&failure);
        let (mut left_out, mut failure) = (left_out.clone(), failure);
        let parts = program(seed, &left_out).parts;
        // A failed check says no number of commands; a debugger gives fewer.
        let commands = if self.test.contains("debugged") {
            200
        } else {
            0
        };
        let total = parts + commands;
        let mut piece = total.div_ceil(2);
        loop {
            let mut left_out_some = false;
            for start in (0..total).step_by(piece) {
                if started.elapsed() > SHRINKING {
                    return (left_out, failure);
                }
                let mut fewer = left_out.clone();
                for number in start..(start + piece).min(total) {
                    if number < parts {
                        fewer.parts.insert(number);
                    } else {
                        fewer.commands.insert(number - parts);
                    }
                }
                if fewer == left_out {
                    continue;
                }
                *running.lock().expect("no thread panics with it") =
                    Some((seed, fewer.clone(), Instant::now()));
                if let Err(still) = self.checked(seed, &fewer)
                    && kind_of(&still) == kind
                {
                    (left_out, failure) = (fewer, still);
                    left_out_some = true;
                }
            }
            if piece == 1 && !left_out_some {
                return (left_out, failure);
            }
            piece = piece.div_ceil(2);
        }
    }

    /// The file a failure of the program of `seed` goes into.
    fn file(&self, seed: u64) -> PathBuf {
        directory().join(format!("{}-{seed}.txt", self.test.replace("::", "-")))
    }

    /// Ends the process, naming the program, where one runs past `longest`:
    /// what runs it cannot be stopped from here. The gate goes on with the
    /// programs after it (`xtask/src/runtime_programs.rs`). Ends it too where the
    /// gate that started it has ended.
    fn watch(&self, ended: &std::sync::mpsc::Receiver<()>) {
        while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            ended.recv_timeout(Duration::from_secs(1))
        {
            if gate_has_ended() {
                eprintln!("the gate that started this process has ended");
                std::process::abort();
            }
            for running in &self.running {
                let running = running.lock().expect("no thread panics with it");
                if let Some((seed, left_out, since)) = &*running
                    && since.elapsed() > longest()
                {
                    let said = format!(
                        "seed {seed} runs for more than {:?}\n  repeat: {}",
                        longest(),
                        self.repeated(*seed, left_out)
                    );
                    eprintln!("{said}");
                    let source = program(*seed, left_out).source;
                    let _ = std::fs::write(self.file(*seed), format!("{said}\n\n{source}"));
                    std::process::abort();
                }
            }
        }
    }
}

/// Runs `check` over the program of each of `seeds`, prints how often each
/// construct was run where the check says it, and fails naming each program
/// that failed. Answers how often what the check is about happened.
pub(crate) fn check_each(
    test: &'static str,
    seeds: &Seeds,
    check: impl Fn(u64, &LeftOut) -> Checked + Sync,
) -> u64 {
    if seeds.is_asked_for {
        remember_panics();
    }
    let directory = directory();
    std::fs::create_dir_all(&directory).expect("the target directory takes it");
    let label = test.replace("::", "-");
    let run = Run {
        test,
        check: &check,
        running: (0..seeds.threads).map(|_| Mutex::new(None)).collect(),
    };
    let next = AtomicU64::new(0);
    let shrunk = AtomicUsize::new(0);
    let reached = AtomicU64::new(0);
    let happened = Mutex::new(BTreeMap::new());
    let counts = Mutex::new(vec![0; CONSTRUCTS.len()]);
    let optimized = Mutex::new(vec![0; CONSTRUCTS.len()]);
    // How many of the programs ran it at all.
    let programs_with: Vec<AtomicU64> = CONSTRUCTS.iter().map(|_| AtomicU64::new(0)).collect();
    let failures = Mutex::new(Vec::new());
    let lengths = Mutex::new(Vec::new());
    let work = |running: &Running| {
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let failed = failures.lock().expect("no thread panics with it").len();
            if index >= seeds.count || failed >= MOST_FAILURES {
                return;
            }
            let seed = seeds.first.wrapping_add(index);
            let marker = directory.join(format!("running-{label}-{seed}-{}", std::process::id()));
            std::fs::write(&marker, run.repeated(seed, &seeds.left_out)).expect("it is written");
            *running.lock().expect("no thread panics with it") =
                Some((seed, seeds.left_out.clone(), Instant::now()));
            let began = Instant::now();
            let checked = run.checked(seed, &seeds.left_out);
            (lengths.lock().expect("no thread panics with it")).push((began.elapsed(), seed));
            match checked {
                Ok(passed) => {
                    reached.fetch_add(passed.reached, Ordering::Relaxed);
                    for (name, count) in passed.happened {
                        let mut happened = happened.lock().expect("no thread panics with it");
                        let (total, programs) = happened.entry(name).or_insert((0, 0));
                        *total += count;
                        *programs += u64::from(count > 0);
                    }
                    for (programs, count) in programs_with.iter().zip(&passed.constructs) {
                        programs.fetch_add(u64::from(*count > 0), Ordering::Relaxed);
                    }
                    for (counts, more) in [
                        (&counts, &passed.constructs),
                        (&optimized, &passed.optimized),
                    ] {
                        let mut counts = counts.lock().expect("no thread panics with it");
                        for (count, more) in counts.iter_mut().zip(more) {
                            *count += more;
                        }
                    }
                }
                Err(failure) => {
                    // Said before it is made smaller, which may end the process.
                    println!("seed {seed}: {failure}");
                    let first = failure.clone();
                    let (left_out, failure) = if seeds.is_asked_for
                        && seeds.left_out.is_empty()
                        && shrunk.fetch_add(1, Ordering::Relaxed) < MOST_SHRUNK
                    {
                        run.smaller(seed, &seeds.left_out, failure, running)
                    } else {
                        (seeds.left_out.clone(), failure)
                    };
                    let file = run.file(seed);
                    let said = format!(
                        "seed {seed}: {failure}\n  repeat: {}\n  whole:  {}",
                        run.repeated(seed, &left_out),
                        run.repeated(seed, &seeds.left_out)
                    );
                    let source = program(seed, &left_out).source;
                    let mut text = format!("{said}\n\n{source}");
                    if left_out != seeds.left_out {
                        let source = program(seed, &seeds.left_out).source;
                        write!(text, "\n\nbefore it was made smaller: {first}\n\n{source}")
                            .expect("a string takes it");
                    }
                    std::fs::write(&file, text).expect("it is written");
                    println!("{said}\n  program: {}", file.display());
                    (failures.lock().expect("no thread panics with it")).push(seed);
                }
            }
            *running.lock().expect("no thread panics with it") = None;
            // One that is left says the process died; one that stays by
            // accident says nothing worse.
            let _ = std::fs::remove_file(&marker);
        }
    };
    std::thread::scope(|scope| {
        let (end, ended) = std::sync::mpsc::channel();
        let watched = &run;
        scope.spawn(move || watched.watch(&ended));
        let threads: Vec<_> = (run.running.iter())
            .map(|running| scope.spawn(|| work(running)))
            .collect();
        for thread in threads {
            thread.join().expect("a check's panic is caught");
        }
        drop(end);
    });
    // What the whole run came to is said as any test says it.
    if seeds.is_asked_for {
        drop(panic::take_hook());
    }
    let counts = counts.into_inner().expect("no thread panics with it");
    let optimized = optimized.into_inner().expect("no thread panics with it");
    let failures = failures.into_inner().expect("no thread panics with it");
    let mut lengths = lengths.into_inner().expect("no thread panics with it");
    lengths.sort_unstable();
    println!("the longest took, with their seeds:");
    for (length, seed) in lengths.iter().rev().take(5) {
        println!("{length:>9.1?} {seed}");
    }
    let mut never = Vec::new();
    let happened = happened.into_inner().expect("no thread panics with it");
    for (name, (count, programs)) in happened {
        println!("{count:>9} {name}, in {programs} programs");
        if count == 0 {
            never.push(name);
        }
    }
    if counts.iter().any(|count| *count > 0) {
        println!(
            "constructs run by {} programs, and how many methods with each had optimized code:",
            seeds.count
        );
        for ((construct, count), optimized) in CONSTRUCTS.iter().zip(&counts).zip(&optimized) {
            println!("{count:>9} {optimized:>7} {}", construct.name);
            if *count == 0 && construct.name != CONSTRUCTS[ENDED].name {
                never.push(construct.name);
            }
        }
    }
    assert!(
        failures.is_empty(),
        "the programs of the seeds {failures:?} failed, as is said above"
    );
    assert!(
        seeds.count < LARGE_RUN || !seeds.left_out.is_empty() || never.is_empty(),
        "never reached by {} programs: {never:?}",
        seeds.count
    );
    if counts.iter().any(|count| *count > 0) {
        let programs_with: Vec<u64> = (programs_with.into_iter())
            .map(AtomicU64::into_inner)
            .collect();
        let (foot, ended) = (programs_with[FOOT], programs_with[ENDED]);
        let fewest = (programs_with[..ENDED].iter().zip(CONSTRUCTS)).min_by_key(|(ran, _)| **ran);
        let (fewest, rarest) = fewest.expect("there are constructs");
        println!(
            "{fewest} programs ran the rarest construct, {}",
            rarest.name
        );
        println!("{foot} programs signalled below every method, {ended} were ended by an error");
        assert!(
            seeds.count < LARGE_RUN || (foot * 2 > seeds.count && ended * 5 < seeds.count),
            "most programs end too early to find anything"
        );
    }
    reached.into_inner()
}
