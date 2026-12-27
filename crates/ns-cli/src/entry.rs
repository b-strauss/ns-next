//! The CLI's own conventions for starting a program: the one entry send and
//! its arguments, and how to report a failed instantiation or send.

use std::process::ExitCode;

/// Writes `text`, the command's own output, on standard output in one
/// write. A closed standard output ends the command as it ends a program's
/// run: one report line on standard error and status 1, so that
/// `set -o pipefail` sees a cut-short producer and `println!` never panics.
/// Any other write error ends it as well, because output that was not
/// written is a failed command.
pub(crate) fn print_output(text: &str) -> Result<(), ExitCode> {
    use std::io::Write as _;
    let mut output = std::io::stdout().lock();
    match output
        .write_all(text.as_bytes())
        .and_then(|()| output.flush())
    {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
            report_line!("error: the standard output is closed");
            Err(ExitCode::FAILURE)
        }
        Err(error) => {
            report_line!("error: writing the standard output: {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// `--cache-statistics`'s one line, shared by `run` and `bench` -- always to
/// stderr, so it never lands where a fixture or a golden reads stdout.
pub(crate) fn print_cache_statistics(statistics: &ns_runtime::CacheStatistics) {
    report_line!(
        "cache: {} site entries ({} filled, {} megamorphic), {}/{} polymorphic blocks, {}/{} \
         global entries; entry {} bytes, global entry {} bytes",
        statistics.site_entries,
        statistics.filled_sites,
        statistics.megamorphic_sites,
        statistics.polymorphic_blocks_in_use,
        statistics.polymorphic_blocks,
        statistics.filled_global_entries,
        statistics.global_entries,
        statistics.entry_bytes,
        statistics.global_entry_bytes,
    );
}

/// One line to stderr when the JIT was wanted and is off
/// (`Interpreter::jit_unavailable`): the program runs interpreted, several
/// times slower, and says so rather than unawares. Nothing when the JIT
/// runs, or when nothing asked for it (`NS_NEXT_NO_JIT=1`).
pub(crate) fn report_jit_unavailable(interpreter: &ns_runtime::Interpreter) {
    if let Some(reason) = interpreter.jit_unavailable() {
        report_line!("{JIT_OFF_WARNING}{reason}");
    }
}

/// The start of `report_jit_unavailable`'s line, the reason after it,
/// which `run-corpus` takes off its children's stderr and prints once
/// itself.
pub(crate) const JIT_OFF_WARNING: &str =
    "warning: the JIT is off, so the program runs interpreted: ";

/// `--collector-statistics`'s one line, always to stderr so that a golden's
/// recorded stdout is untouched.
pub(crate) fn print_collector_statistics(statistics: &ns_runtime::CollectorStatistics) {
    report_line!(
        "collector: {} scavenges, {:.3} ms total pause, {:.3} ms longest; \
         {} collections, {:.3} ms total pause, {:.3} ms longest; {} live objects; \
         {} table collections",
        statistics.scavenges,
        statistics.scavenge_pause.as_secs_f64() * 1000.0,
        statistics.longest_scavenge_pause.as_secs_f64() * 1000.0,
        statistics.collections,
        statistics.total_pause.as_secs_f64() * 1000.0,
        statistics.longest_pause.as_secs_f64() * 1000.0,
        statistics.live_objects,
        statistics.table_collections,
    );
}

/// `--jit-statistics`'s one line, always to stderr: the baseline's counts,
/// then the optimizing tier's, then what its copies inlined and what
/// became of the scopes and blocks they inlined. Both compile times are what a compiler
/// thread of its own would take off the mutator.
pub(crate) fn print_jit_statistics(statistics: &ns_runtime::JitStatistics) {
    report_line!(
        "jit: {} bodies, {} twins compiled in {:.3} ms; {} back-edge switches, \
         {} resumptions after a safepoint, {} exits; optimizer: {} requests, \
         {} bodies optimized ({} customized copies) in {:.3} ms, \
         {} optimized exits ({} forced, {} traps, {} for a full eden), {} abandoned, \
         {} made not entrant, {} refused for good, {} internal refusals, \
         {} invalidated copies, {} dispatched calls; inlining: {} sites inlined, {} scopes inlined, \
         {} type-case arms, \
         {} blocks eliminated, {} blocks materialized, \
         {} inlined frames materialized, {} budget exits \
         ({} recompilees above), {} poll re-entries, \
         {} poll deoptimizations, {} polls without an entry, \
         {} stretches left standing, \
         {} optimized switches ({} of reified frames, {} folding scopes, {} refused), \
         {} switch-back armings",
        statistics.compiled_bodies,
        statistics.compiled_twins,
        statistics.compile_nanoseconds as f64 / 1_000_000.0,
        statistics.back_edge_switches,
        statistics.safepoint_resumptions,
        statistics.exits,
        statistics.optimization_requests,
        statistics.optimized_bodies,
        statistics.customized_copies,
        statistics.optimize_nanoseconds as f64 / 1_000_000.0,
        statistics.optimized_exits,
        statistics.forced_exits,
        statistics.traps,
        statistics.eden_full_exits,
        statistics.abandoned_optimized_bodies,
        statistics.made_not_entrant,
        statistics.refused_for_good,
        statistics.internal_refusals,
        statistics.invalidated_copies,
        statistics.dispatched_calls,
        statistics.inlined_sites,
        statistics.inlined_scopes,
        statistics.type_case_arms,
        statistics.eliminated_blocks,
        statistics.materialized_blocks,
        statistics.inlined_frames_materialized,
        statistics.budget_exits,
        statistics.recompilees_above,
        statistics.poll_reentries,
        statistics.poll_deoptimizations,
        statistics.polls_without_an_entry,
        statistics.stands,
        statistics.optimized_switches,
        statistics.optimized_switches_reified,
        statistics.optimized_switches_folding,
        statistics.optimized_switch_refusals,
        statistics.switch_back_armings,
    );
}

/// What `--stress-statistics`'s line begins with, after `stress: `, where no
/// machine code can run.
#[cfg(debug_assertions)]
const WITHOUT_MACHINE_CODE: &str = "without machine code, ";

/// `--stress-statistics`'s one line, always to stderr: how often each stress
/// mode the environment switches on acted since the boot ended
/// (`Interpreter::stress_count`), by which a golden's run under a mode shows
/// that the mode did something. The line begins `stress: without machine code, `
/// where the process has no JIT, whether the build has none or
/// `Interpreter::jit_unavailable` says why: a mode of machine code has nothing
/// to act on there. Nothing in a build without debug assertions, whose `run`
/// refuses the option.
pub(crate) fn print_stress_statistics(interpreter: &ns_runtime::Interpreter) {
    #[cfg(debug_assertions)]
    {
        let counts: Vec<String> = ns_runtime::StressMode::ALL
            .into_iter()
            .filter(|mode| mode.is_on_in_environment())
            .map(|mode| {
                format!(
                    "{} acted {} times",
                    mode.name(),
                    interpreter.stress_count(mode)
                )
            })
            .collect();
        let without = if ns_runtime::HAS_A_JIT && interpreter.jit_unavailable().is_none() {
            ""
        } else {
            WITHOUT_MACHINE_CODE
        };
        report_line!("stress: {without}{}", counts.join(", "));
    }
    #[cfg(not(debug_assertions))]
    let _ = interpreter;
}

/// Makes machine code count what it leaves uncounted unless asked -- the
/// calls through a dispatching entry among it
/// (`JitStatistics::dispatched_calls`) -- when `--jit-statistics` asked
/// for the counts. Counting changes the code compiled from here on, so a
/// run that times passes no `--jit-statistics`.
pub(crate) fn count_jit_if(interpreter: &mut ns_runtime::Interpreter, jit_statistics: bool) {
    if jit_statistics {
        interpreter.set_jit_counting(true);
    }
}

/// Renders the entry send's outcome -- the goldens' recorded `stderr` pins
/// these strings byte for byte, so they live here once and are never
/// duplicated.
pub(crate) fn report_entry_send(result: ns_runtime::HostResult) -> ExitCode {
    match result {
        Ok(_) => ExitCode::SUCCESS,
        Err(ns_runtime::HostSignal::Error(error)) => {
            report_line!("Uncaught Newspeak error: {}", error.message);
            ExitCode::FAILURE
        }
        Err(ns_runtime::HostSignal::Return) => {
            report_line!("internal: non-local return escaped the entry send");
            ExitCode::FAILURE
        }
    }
}

/// Renders a failed instantiation -- the root's or the manifest's -- with
/// the texts the goldens pin.
pub(crate) fn report_instantiation(signal: ns_runtime::HostSignal) -> ExitCode {
    match signal {
        ns_runtime::HostSignal::Error(error) => {
            report_line!(
                "Uncaught Newspeak error during instantiation: {}",
                error.message
            );
        }
        ns_runtime::HostSignal::Return => {
            report_line!("internal: non-local return escaped instantiation");
        }
    }
    ExitCode::FAILURE
}

/// `main:args:`'s arguments (§8.4): the platform, and the program's
/// arguments -- the words after `--` -- as an `Array` of `String`s, empty
/// when there are none.
pub(crate) fn main_arguments(
    interpreter: &mut ns_runtime::Interpreter,
    program_arguments: &[String],
) -> Vec<ns_runtime::Root> {
    let platform = interpreter.platform();
    let arguments = interpreter.enter(|mutator| {
        let strings = program_arguments
            .iter()
            .map(|argument| ns_runtime::Value::object(mutator.new_string(argument.clone())))
            .collect();
        let array = mutator.new_array(strings);
        mutator.stash(ns_runtime::Value::object(array))
    });
    vec![platform, arguments]
}

/// The one entry send every started program receives: `main: platform
/// args: arguments`, the only way the platform reaches a program. Under a
/// debugger, `link` hears of it just before the send, once its arguments
/// are made, so that a stop on entry stops in `main:args:` itself.
pub(crate) fn send_main(
    interpreter: &mut ns_runtime::Interpreter,
    application: &ns_runtime::Root,
    program_arguments: &[String],
    link: Option<&crate::debug::HostLink>,
) -> ns_runtime::HostResult {
    let arguments = main_arguments(interpreter, program_arguments);
    if let Some(link) = link {
        link.about_to_run_main();
    }
    interpreter.send(application, ns_runtime::Symbol::MAIN_ARGUMENTS, &arguments)
}

/// The class object a module's root-class `Root` holds: `load_module` and
/// `image::load` only ever root a class object there.
pub(crate) fn class_reference<'gc>(
    mutator: &ns_runtime::Mutator<'gc>,
    class: &ns_runtime::Root,
) -> ns_runtime::ClassReference<'gc> {
    match mutator.fetch(class).as_object() {
        Some(class) => class,
        None => unreachable!("internal: a module's root class is a class object"),
    }
}
