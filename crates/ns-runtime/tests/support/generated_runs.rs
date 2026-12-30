//! Runs a check over the programs of many seeds (`generated_programs.rs`),
//! several at once, and says of each that fails how it is repeated alone.
//!
//! `NS_NEXT_GENERATED_PROGRAMS` is how many programs, `NS_NEXT_GENERATED_SEED`
//! the first one's seed; without the first, the few seeds each check holds.
//! `NS_NEXT_GENERATED_LEFT_OUT` names what they are made without
//! (`LeftOut`) and `NS_NEXT_GENERATED_THREADS` how many run at once. A
//! failure, made smaller where that keeps it failing, goes with its program
//! into `target/generated-programs/`, and so does the name of each program
//! that runs, taken away when it ends: a process that dies leaves it.

use super::generated_programs::{CONSTRUCTS, ENDED, FOOT, LeftOut, program};
use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How many programs make a run that has to have run every construct.
const LARGE_RUN: u64 = 300;

/// How long one program may take in all its runs: many times the longest, so
/// that past it a run does not end.
const LONGEST: Duration = Duration::from_secs(400);

/// How long a failure is made smaller, and how many are.
const SHRINKING: Duration = Duration::from_secs(90);
const MOST_SHRUNK: usize = 4;

/// How many failures end a run.
const MOST_FAILURES: usize = 20;

/// What a run is told by its environment.
pub(crate) struct Seeds {
    first: u64,
    count: u64,
    left_out: LeftOut,
    threads: usize,
    /// Whether it names the seeds itself, rather than taking the check's own.
    pub(crate) is_asked_for: bool,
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
}

/// What a check says of a program that passed.
#[derive(Default)]
pub(crate) struct Passed {
    /// How often each of `CONSTRUCTS` was run, or nothing from a check that
    /// does not read it.
    pub(crate) constructs: Vec<u64>,
    /// How many times what the check is about happened, as frames opened.
    pub(crate) reached: u64,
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

struct Run<'check, Check> {
    /// The test, as nextest filters by it.
    test: &'static str,
    check: &'check Check,
    /// What each thread runs, and since when.
    running: Vec<Mutex<Option<(u64, Instant)>>>,
}

impl<Check: Fn(u64, &LeftOut) -> Checked + Sync> Run<'_, Check> {
    fn checked(&self, seed: u64, left_out: &LeftOut) -> Checked {
        panic::catch_unwind(AssertUnwindSafe(|| (self.check)(seed, left_out))).unwrap_or_else(
            |panicked| Err(format!("{} {}", message(&*panicked), PANICKED_AT.take())),
        )
    }

    /// The command that runs this check over the program of `seed` alone.
    fn repeated(&self, seed: u64, left_out: &LeftOut) -> String {
        let mut line = format!("NS_NEXT_GENERATED_PROGRAMS=1 NS_NEXT_GENERATED_SEED={seed} ");
        if !left_out.is_empty() {
            write!(line, "NS_NEXT_GENERATED_LEFT_OUT={left_out} ").expect("a string takes it");
        }
        line += "cargo nextest run -p ns-runtime ";
        if !cfg!(debug_assertions) {
            line += "--cargo-profile release-checks ";
        }
        line + &format!("-E 'test({})'", self.test)
    }

    /// `left_out` with as much more left out as leaves the program failing,
    /// halves first and then ever smaller pieces, and how it fails then.
    fn smaller(
        &self,
        seed: u64,
        left_out: &LeftOut,
        failure: String,
        running: &Mutex<Option<(u64, Instant)>>,
    ) -> (LeftOut, String) {
        let started = Instant::now();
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
                *running.lock().expect("no thread panics with it") = Some((seed, Instant::now()));
                if let Err(still) = self.checked(seed, &fewer) {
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

    /// Ends the process, naming the program, where one runs past `LONGEST`:
    /// what runs it cannot be stopped from here.
    fn watch(&self, ended: &std::sync::mpsc::Receiver<()>) {
        while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            ended.recv_timeout(Duration::from_secs(1))
        {
            for running in &self.running {
                let Some((seed, since)) = *running.lock().expect("no thread panics with it") else {
                    continue;
                };
                if since.elapsed() > LONGEST {
                    eprintln!(
                        "seed {seed} runs for more than {LONGEST:?}\n  repeat: {}",
                        self.repeated(seed, &LeftOut::default())
                    );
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
    let counts = Mutex::new(vec![0; CONSTRUCTS.len()]);
    // How many of the programs ran it at all.
    let programs_with = [FOOT, ENDED].map(|index| (index, AtomicU64::new(0)));
    let failures = Mutex::new(Vec::new());
    let lengths = Mutex::new(Vec::new());
    let work = |running: &Mutex<Option<(u64, Instant)>>| {
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let failed = failures.lock().expect("no thread panics with it").len();
            if index >= seeds.count || failed >= MOST_FAILURES {
                return;
            }
            let seed = seeds.first.wrapping_add(index);
            let marker = directory.join(format!("running-{label}-{seed}-{}", std::process::id()));
            std::fs::write(&marker, run.repeated(seed, &seeds.left_out)).expect("it is written");
            *running.lock().expect("no thread panics with it") = Some((seed, Instant::now()));
            let began = Instant::now();
            let checked = run.checked(seed, &seeds.left_out);
            (lengths.lock().expect("no thread panics with it")).push((began.elapsed(), seed));
            match checked {
                Ok(passed) => {
                    reached.fetch_add(passed.reached, Ordering::Relaxed);
                    for (index, programs) in &programs_with {
                        let ran = passed
                            .constructs
                            .get(*index)
                            .is_some_and(|count| *count > 0);
                        programs.fetch_add(u64::from(ran), Ordering::Relaxed);
                    }
                    let mut counts = counts.lock().expect("no thread panics with it");
                    for (count, more) in counts.iter_mut().zip(&passed.constructs) {
                        *count += more;
                    }
                }
                Err(failure) => {
                    // Said before it is made smaller, which may end the process.
                    println!("seed {seed}: {failure}");
                    let (left_out, failure) = if seeds.is_asked_for
                        && seeds.left_out.is_empty()
                        && shrunk.fetch_add(1, Ordering::Relaxed) < MOST_SHRUNK
                    {
                        run.smaller(seed, &seeds.left_out, failure, running)
                    } else {
                        (seeds.left_out.clone(), failure)
                    };
                    let file = directory.join(format!("{label}-{seed}.txt"));
                    let said = format!(
                        "seed {seed}: {failure}\n  repeat: {}\n  whole:  {}",
                        run.repeated(seed, &left_out),
                        run.repeated(seed, &seeds.left_out)
                    );
                    let source = program(seed, &left_out).source;
                    std::fs::write(&file, format!("{said}\n\n{source}")).expect("it is written");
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
    let counts = counts.into_inner().expect("no thread panics with it");
    let failures = failures.into_inner().expect("no thread panics with it");
    let mut lengths = lengths.into_inner().expect("no thread panics with it");
    lengths.sort_unstable();
    println!("the longest took, with their seeds:");
    for (length, seed) in lengths.iter().rev().take(5) {
        println!("{length:>9.1?} {seed}");
    }
    let mut never = Vec::new();
    if counts.iter().any(|count| *count > 0) {
        println!("constructs run by {} programs:", seeds.count);
        for (construct, count) in CONSTRUCTS.iter().zip(&counts) {
            println!("{count:>9} {}", construct.name);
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
        "never run by {} programs: {never:?}",
        seeds.count
    );
    if counts.iter().any(|count| *count > 0) {
        let [foot, ended] = programs_with.map(|(_, programs)| programs.into_inner());
        println!("{foot} programs signalled below every method, {ended} were ended by an error");
        assert!(
            seeds.count < LARGE_RUN || (foot * 2 > seeds.count && ended * 5 < seeds.count),
            "most programs end too early to find anything"
        );
    }
    reached.into_inner()
}
