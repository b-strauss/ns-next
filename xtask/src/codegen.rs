//! `cargo xtask gates codegen`: holds the machine code of the functions on
//! the send, push and return path to a budget. Twice an LLVM codegen change
//! cost 10-28% on the benchmarks and was found only after hours of
//! measuring: a 16-byte `Arguments` and later a 72-byte `ActivationHeader`
//! were written onto the stack in narrow stores and read back with 16-byte
//! loads, which the processor cannot forward from the stores and so stalls
//! on, and `Mutator::push_sent` grew from 276 to 7,265 instructions when a
//! push chain was inlined into it. Both show in the listing of the
//! release build long before a measurement finds them, so this gate reads
//! the listing at commit time: for each function of `BUDGETS`, the count of
//! its instructions and the count of its wide loads over narrower stack
//! stores, each against a budget.
//!
//! The listing is `cargo asm`'s (`cargo-show-asm`) of `ns-runtime`'s lib in
//! the `release` profile, for `x86_64-pc-windows-msvc` whatever the host,
//! so that the budgets mean the same machine code everywhere; the build
//! lives in a target directory of its own, `target/codegen`, so that it
//! never invalidates the other builds' artifacts. It is the rlib's code,
//! before the binary's fat LTO: what `ns-next` runs can differ where LTO
//! inlines across crates (`ns-runtime` calls into `ns-memory` and the
//! standard library), so the gate holds the shape of the code the crate
//! itself decides, not the shipped binary's bytes.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

/// The target the budgets were measured for: the listing is target code.
const TARGET: &str = "x86_64-pc-windows-msvc";

/// Where the build and its listing go, relative to the checked tree.
const TARGET_DIRECTORY: &str = "target/codegen";

/// The install command a missing `cargo asm` is answered with.
const INSTALL: &str = "cargo install cargo-show-asm --locked";

/// One function held to a budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Budget {
    /// The function's demangled name as the listing writes it: a free
    /// function's Rust path, a method's `<Type>::method`.
    function: &'static str,
    /// The most instructions its code may have, the cleanup funclets
    /// included.
    instructions: usize,
    /// The most 16- or 32-byte loads from the stack over an earlier,
    /// narrower store to the same bytes (`wide_loads_over_narrower_stores`).
    wide_loads: usize,
    /// Names no `call` of its code may name, each a part of the callee's
    /// symbol: a callee whose answer, returned through memory, the
    /// function reads back as wider loads than the callee's stores, a stall
    /// the wide-load count cannot see across the call.
    never_calls: &'static [&'static str],
    /// How many functions the name names: one, but for the leaves'
    /// wrappers, which share their name (`jit::leaves::table`'s
    /// `counted`), held together.
    functions: usize,
}

/// The out-of-line functions of the send, push and return path, with their
/// budgets: those the profiles of the two incidents named, and the rest of
/// the path the compiler keeps out of line (`place_arguments`, a native
/// loop's `resume`).
///
/// Each budget is the count measured at `152eee66`, or where a comment
/// names a later change that shrank it, at that change, with a headroom:
/// 10% on the instructions, rounded up to a multiple of ten, and 10% but at least
/// two on the wide loads. An ordinary change moves a function's size by a
/// few percent (`push_sent` grew 2% over the four commits after
/// `786f2bd6`; a change to the switch sites, reverted, grew `vm::run` 1%)
/// and its wide loads by one or two, which the headroom absorbs. The
/// incidents went far past it: `push_sent` grew from 276 to 7,265
/// instructions when a push chain was inlined into it, and at `ff139fb3`
/// it had 6,588 instructions and 79 wide loads against 4,793 and 12 once
/// fixed. A change that passes a budget for a reason is a decision:
/// measure it (the `measuring-performance` skill), then raise the budget
/// with the reason in the same commit. A toolchain update changes LLVM and
/// so the counts: it re-measures every budget by the same rule, in the
/// commit that bumps the toolchain.
///
/// `builtins::execute`'s wide loads include the stall
/// `docs/issues/0096-builtins-execute-result-comes-back-through-store-forwarding.md`
/// keeps open (its result comes back through memory, and `vm::run` copies
/// it out); the budgets keep their number from growing. The cold refusals
/// (`push_refused`, `push_past_the_limit`) are not on the path and are not
/// held.
const BUDGETS: &[Budget] = &[
    // Measured 9,699 instructions and 47 wide loads, 91 and 7 under the
    // budget; 9,354 before the activation stack grew downwards, since a
    // register's place is its base's less its number, a subtraction out of
    // place where the sum the upward stack took was made in place
    // (`Reservation::suffix_word_at`). The form with fewer instructions,
    // 9,507, the index complemented after its check, ran slower: the
    // interpreter's programs 1% to 6% behind the upward stack, within
    // about 2% of it as it is (`docs/design/execution.md`, "The register
    // base"). Of the rest, 9,192 and 47 before the profile's counting instantiation,
    // which added 42 instructions; the send path's changes after it, 66
    // more, to 9,300 before the run's floor, which added the last 42 and
    // two wide loads. The counting instantiation's 42 are layout, not
    // counting: no count is made on this copy's path -- every test of
    // `RunMode::COUNTING` folds away and its calls are the same as before
    // -- and about 15 of them are `run`'s one test of the flag, its cold
    // call of `run_counting` and the frame it copies for it. The act's
    // notes stand out of line (`interpreter::counting::act_counted`):
    // inline, folded away all the same, they cost 366. The floor's 42 are
    // the run's floor set and set back around the run
    // (`JitState::replace_run_floor`), once a host run and outside its
    // loop, which the switch's search after an exit reads
    // (`jit::switch_candidate`).
    Budget {
        function: "ns_runtime::vm::run",
        instructions: 9_790,
        wide_loads: 54,
        never_calls: &[],
        functions: 1,
    },
    // Measured 1,139 and 6. The program's instantiation: the checked
    // one, `run_wide::<Checked>`, runs only a checked evaluation, and
    // the counting one, `run_wide::<Counting>`, only a run the trace's
    // profile counts; like `run_checked` and `run_counting`, they are
    // held to no budget.
    Budget {
        function: "ns_runtime::vm::run_wide::<ns_runtime::vm::Plain>",
        instructions: 1_200,
        wide_loads: 10,
        never_calls: &[],
        functions: 1,
    },
    // Measured 4,633 and 11.
    Budget {
        function: "<ns_runtime::interpreter::Mutator>::push_sent",
        instructions: 5_390,
        wide_loads: 14,
        never_calls: &[],
        functions: 1,
    },
    // Measured 2,815 and 8.
    Budget {
        function: "<ns_runtime::interpreter::Mutator>::push_step",
        instructions: 3_380,
        wide_loads: 10,
        never_calls: &[],
        functions: 1,
    },
    // Measured 1,068 and 0, once a push stopped filling its scratch.
    Budget {
        function: "<ns_runtime::interpreter::Mutator>::push_initializer_placed",
        instructions: 1_110,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 510 and 0: the way of a call whose cell names its callee. The
    // way by a step stands out of line (`call_by_a_step`); inline, it made
    // 2,881 and 14.
    Budget {
        function: "ns_runtime::jit::interpreted_calls::call",
        instructions: 570,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 167 and 6. Out of line, so that the record is made in its
    // place in the list; the name is missing from the listing once it is
    // inlined, and the gate fails.
    Budget {
        function: "ns_runtime::jit::held::hold_below_a_call",
        instructions: 190,
        wide_loads: 8,
        never_calls: &[],
        functions: 1,
    },
    // Measured 481 and 0, out of line so that the run loop's own pushes do
    // not carry it.
    Budget {
        function: "<ns_runtime::interpreter::Mutator>::push_above_standing",
        instructions: 530,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 251 and 0, with the copy of the registers a frame retains
    // out of line (`Heap::copy_retained_registers`): inline, what decides
    // which of them are kept made it 573.
    Budget {
        function: "<ns_runtime::heap::Heap>::pop_activation",
        instructions: 280,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 381 and 0.
    Budget {
        function: "ns_runtime::vm::finish",
        instructions: 580,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 286 and 0.
    Budget {
        function: "ns_runtime::vm::resume_caller",
        instructions: 300,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // A native loop's return: measured 200 and 0.
    Budget {
        function: "<ns_runtime::interpreter::Mutator>::resume",
        instructions: 350,
        wide_loads: 3,
        never_calls: &[],
        functions: 1,
    },
    // Measured 55 and 0.
    Budget {
        function: "ns_runtime::vm::place_arguments",
        instructions: 70,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 852 and 5.
    Budget {
        function: "ns_runtime::vm::unwind",
        instructions: 1_860,
        wide_loads: 5,
        never_calls: &[],
        functions: 1,
    },
    // Measured 160 and 0.
    Budget {
        function: "core::ptr::drop_glue::<ns_runtime::interpreter::Step>",
        instructions: 180,
        wide_loads: 2,
        never_calls: &[],
        functions: 1,
    },
    // Measured 13,899 and 92.
    Budget {
        function: "ns_runtime::builtins::execute",
        instructions: 18_690,
        wide_loads: 106,
        never_calls: &[],
        functions: 1,
    },
    // The plain leaves machine code calls while the profile is off, the
    // twenty-five wrappers of `jit::leaves::table` held together. Each is the
    // one caller of what it runs, which the compiler therefore keeps
    // inline; a second caller -- a counting copy sharing its inner
    // functions -- outlined them and cost DeltaBlue 1% to 2%
    // (`docs/design/developer-tool.md`, "The profile"). Measured
    // 8,399 and 21, the exit walk's leaf (`walk_exit`) and the exit's
    // writes of raw `Float64`s among them, and the leaf that runs a mirror row
    // above standing frames (`jit::operations`), which has none of the loads.
    Budget {
        function: "ns_runtime::jit::leaves::table::counted",
        instructions: 8_780,
        wide_loads: 22,
        never_calls: &[
            "leaves::step",
            "leaves::forcing",
            "leaves::mirror",
            "leaves::make_future",
            "decide_at",
            "decided_at",
            "act_at",
            "act_on_a_site_slot",
            "sending",
            "running_at_return",
            "PlacedArguments",
            "send_inlined_for_machine_code",
            "execute_method_for_machine_code",
            "trace_events",
        ],
        functions: 25,
    },
];

/// What the listing says about one function.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Measured {
    instructions: usize,
    wide_loads: usize,
    /// The operand of every `call` of its code.
    calls: Vec<String>,
    /// The `unique` numbers of the sections the function's code lies in:
    /// one, unless two functions share the demangled name.
    sections: HashSet<u32>,
}

/// Builds the listing of the tree at `tree` and holds every function of
/// `BUDGETS` to its budget; the error names what failed.
pub(crate) fn check(tree: &Path) -> Result<(), String> {
    let installed = Command::new(super::cargo())
        .args(["asm", "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !installed {
        return Err(format!(
            "`cargo asm` is not installed: install it with `{INSTALL}`"
        ));
    }
    let target_directory = tree.join(TARGET_DIRECTORY);
    std::fs::create_dir_all(&target_directory)
        .map_err(|error| format!("create {}: {error}", target_directory.display()))?;
    let listing_path = target_directory.join("ns-runtime.s");
    let listing = std::fs::File::create(&listing_path)
        .map_err(|error| format!("create {}: {error}", listing_path.display()))?;
    println!("building the release listing of ns-runtime for {TARGET}");
    let output = Command::new(super::cargo())
        .args(["asm", "--package", "ns-runtime", "--lib", "--release"])
        .args(["--target", TARGET, "--target-dir"])
        .arg(&target_directory)
        .args(["--intel", "--everything"])
        .current_dir(tree)
        .stdout(Stdio::from(listing))
        .output()
        .map_err(|error| format!("cargo asm: could not start: {error}"))?;
    let messages = String::from_utf8_lossy(&output.stderr);
    eprint!("{messages}");
    if !output.status.success() {
        // Only a target whose standard library is not installed fails
        // this way; any other failure is the build's own.
        let missing_target = messages.contains("target may not be installed")
            || messages.contains("can't find crate for `core`")
            || messages.contains("can't find crate for `std`");
        let hint = if missing_target {
            format!(": the target is not installed, run `rustup target add {TARGET}`")
        } else {
            String::new()
        };
        return Err(format!("cargo asm ({}){hint}", output.status));
    }
    let listing = std::fs::File::open(&listing_path)
        .map_err(|error| format!("open {}: {error}", listing_path.display()))?;
    let names: Vec<&str> = BUDGETS.iter().map(|budget| budget.function).collect();
    let measured = measure(BufReader::new(listing), &names)
        .map_err(|error| format!("read {}: {error}", listing_path.display()))?;
    let failures = judge(&measured);
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("codegen: {}", failures.join("; ")))
    }
}

/// Prints every function's counts against its budget and answers what is
/// over budget, missing or ambiguous.
fn judge(measured: &HashMap<String, Measured>) -> Vec<String> {
    println!("{:>15} {:>12}  function", "instructions", "wide loads");
    let mut failures = Vec::new();
    for budget in BUDGETS {
        let Some(function) = measured.get(budget.function) else {
            println!("{:>15} {:>12}  {}", "-", "-", budget.function);
            failures.push(format!(
                "{} is not in the listing: inlined everywhere or renamed",
                budget.function
            ));
            continue;
        };
        let over_instructions = function.instructions > budget.instructions;
        let over_wide_loads = function.wide_loads > budget.wide_loads;
        let mark = |over: bool| if over { "!" } else { " " };
        println!(
            "{:>6} / {:>5}{} {:>4} / {:>4}{}  {}",
            function.instructions,
            budget.instructions,
            mark(over_instructions),
            function.wide_loads,
            budget.wide_loads,
            mark(over_wide_loads),
            budget.function
        );
        if function.sections.len() != budget.functions {
            failures.push(format!(
                "{} names {} functions, not {}",
                budget.function,
                function.sections.len(),
                budget.functions
            ));
        }
        if over_instructions {
            failures.push(format!(
                "{}: {} instructions, budget {}",
                budget.function, function.instructions, budget.instructions
            ));
        }
        if over_wide_loads {
            failures.push(format!(
                "{}: {} wide loads over narrower stores, budget {}",
                budget.function, function.wide_loads, budget.wide_loads
            ));
        }
        for callee in budget.never_calls {
            if function.calls.iter().any(|call| call.contains(callee)) {
                failures.push(format!(
                    "{} calls {callee}, which it must inline",
                    budget.function
                ));
            }
        }
    }
    failures
}

/// Measures the functions `names` in `listing`, an Intel-syntax COFF
/// listing as `cargo asm --everything` writes it. A function's code is
/// every instruction in the sections of its COMDAT symbol -- its body and
/// the cleanup funclets that follow it -- so it is what
/// `cargo asm <function>` shows. Each section is a stretch of its own for
/// the wide loads: a funclet runs on a stack of its own, its `rsp` another
/// frame's, so a store in the body says nothing about a load there. Its
/// `rbp` is the body's frame, but a funclet is a cleanup path, cold, so
/// what it reads back from the body through `rbp` is left out with it.
fn measure(listing: impl BufRead, names: &[&str]) -> std::io::Result<HashMap<String, Measured>> {
    let wanted: HashSet<&str> = names.iter().copied().collect();
    let mut stretches: HashMap<String, Vec<Vec<String>>> = HashMap::new();
    let mut sections: HashMap<String, HashSet<u32>> = HashMap::new();
    let mut current: Option<String> = None;
    for line in listing.lines() {
        let line = line?;
        if line.starts_with(".section") {
            current = comdat_of(&line).and_then(|(symbol, unique)| {
                wanted.contains(symbol).then(|| {
                    sections
                        .entry(symbol.to_string())
                        .or_default()
                        .insert(unique);
                    stretches
                        .entry(symbol.to_string())
                        .or_default()
                        .push(Vec::new());
                    symbol.to_string()
                })
            });
            continue;
        }
        if let Some(function) = &current
            && is_instruction(&line)
            && let Some(stretch) = stretches
                .get_mut(function)
                .and_then(|stretches| stretches.last_mut())
        {
            stretch.push(line);
        }
    }
    Ok(stretches
        .into_iter()
        .filter(|(_, stretches)| stretches.iter().any(|stretch| !stretch.is_empty()))
        .map(|(function, stretches)| {
            let measured = Measured {
                instructions: stretches.iter().map(Vec::len).sum(),
                wide_loads: stretches
                    .iter()
                    .map(|stretch| wide_loads_over_narrower_stores(stretch))
                    .sum(),
                sections: sections.remove(&function).unwrap_or_default(),
                calls: stretches
                    .iter()
                    .flatten()
                    .filter_map(|line| called(line))
                    .collect(),
            };
            (function, measured)
        })
        .collect())
}

/// The COMDAT symbol and the `unique` number of a `.section` line, as in
/// `.section .text,"xr",one_only,<ns_runtime::heap::Heap>::pop_activation,unique,935`;
/// `None` for a section of no symbol's.
fn comdat_of(line: &str) -> Option<(&str, u32)> {
    let (_, rest) = line.split_once(",one_only,")?;
    let (symbol, unique) = rest.rsplit_once(",unique,")?;
    Some((symbol, unique.trim().parse().ok()?))
}

/// The operand of a listing line that is a `call`, as in
/// `\tcall\t<ns_runtime::jit::JitState>::body_of`.
fn called(line: &str) -> Option<String> {
    let rest = line.strip_prefix('\t')?;
    let (mnemonic, operand) = rest.split_once(char::is_whitespace)?;
    (mnemonic == "call").then(|| operand.trim().to_string())
}

/// Whether a listing line is an instruction: indented, and neither a
/// directive (`.seh_pushreg`) nor a label, which start at the margin.
fn is_instruction(line: &str) -> bool {
    line.strip_prefix('\t')
        .and_then(|rest| rest.chars().next())
        .is_some_and(|first| first.is_ascii_lowercase())
}

/// One access to the stack: its base register, its offset from it and its
/// width in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StackAccess<'a> {
    base: &'a str,
    offset: i64,
    width: i64,
}

impl StackAccess<'_> {
    fn overlaps(&self, other: &StackAccess<'_>) -> bool {
        self.base == other.base
            && self.offset < other.offset + other.width
            && other.offset < self.offset + self.width
    }
}

/// The instructions whose first operand, when it is memory, they only
/// read, jump through or ignore: every other instruction with a memory
/// destination writes it -- a `mov`, a `movq`/`movsd`/`movhps` from a
/// vector register, a `setcc`, an arithmetic update -- at the operand's
/// width. A one-operand `mul`, `imul`, `div` or `idiv` reads its memory
/// operand, as do the x87 loads and the control-word loads.
const READS_ITS_FIRST_OPERAND: [&str; 14] = [
    "cmp", "test", "bt", "call", "nop", "push", "mul", "imul", "div", "idiv", "fld", "fild",
    "ldmxcsr", "fldcw",
];

/// The moves that load 16 or 32 bytes into a vector register.
const WIDE_LOADS: [&str; 14] = [
    "movups", "movaps", "movupd", "movapd", "movdqu", "movdqa", "lddqu", "vmovups", "vmovaps",
    "vmovupd", "vmovapd", "vmovdqu", "vmovdqa", "vlddqu",
];

/// Whether `mnemonic` with a memory first operand writes it.
fn writes_its_first_operand(mnemonic: &str) -> bool {
    !READS_ITS_FIRST_OPERAND.contains(&mnemonic)
        && !mnemonic.starts_with('j')
        && !mnemonic.starts_with("prefetch")
}

/// How far `rsp` lies below where it was at the start of the stretch, kept
/// so that `rsp`-relative accesses compare in one frame: a `push` and a
/// `sub rsp` move it down, a `pop` and an `add rsp` up. After a `ret` or
/// an unconditional `jmp` (a tail call's epilogue) the next instruction is
/// reached from elsewhere in the body, where `rsp` is where the prologue
/// left it. A `sub rsp` by a register (the `__chkstk` prologue of a large
/// frame) and a `lea rsp` or `mov rsp` are not followed; none of the
/// budgeted functions has one, and a function that gains one counts its
/// `rsp`-relative accesses against a shifted frame.
#[derive(Debug, Default)]
struct StackDepth {
    current: i64,
    /// The depth at the first instruction after the prologue's pushes and
    /// its `sub rsp`.
    body: Option<i64>,
}

impl StackDepth {
    /// Follows `mnemonic` with `operands`; answers whether it only moved
    /// `rsp`.
    fn follow(&mut self, mnemonic: &str, operands: &str) -> bool {
        let adjustment = |operands: &str| {
            operands
                .strip_prefix("rsp, ")
                .and_then(|amount| amount.parse::<i64>().ok())
        };
        match mnemonic {
            "push" => self.current += 8,
            "pop" => self.current -= 8,
            "sub" if adjustment(operands).is_some() => {
                self.current += adjustment(operands).unwrap_or(0);
            }
            "add" if adjustment(operands).is_some() => {
                self.current -= adjustment(operands).unwrap_or(0);
            }
            _ => {
                let body = *self.body.get_or_insert(self.current);
                if mnemonic == "ret" || mnemonic == "jmp" {
                    self.current = body;
                }
                return false;
            }
        }
        true
    }

    /// `access` with an `rsp`-relative offset taken from the start of the
    /// stretch.
    fn normalized<'a>(&self, access: StackAccess<'a>) -> StackAccess<'a> {
        if access.base == "rsp" {
            StackAccess {
                offset: access.offset - self.current,
                ..access
            }
        } else {
            access
        }
    }
}

/// How many of `instructions`' 16- or 32-byte loads from the stack read
/// bytes an earlier instruction of the listing stored narrower -- the
/// pattern of both incidents, an aggregate built field by field and moved
/// as a whole. When the store is still in flight the load cannot be
/// forwarded from it and waits for it to retire. A store is any write to
/// the stack (`writes_its_first_operand`, and a `push`'s), at its
/// operand's width. The count is static: it follows the listing's order,
/// not the control flow, and never forgets a store, so it counts candidate
/// sites, some on cold paths; what the budget holds is that their number
/// does not jump.
fn wide_loads_over_narrower_stores(instructions: &[String]) -> usize {
    let mut stores: Vec<StackAccess<'_>> = Vec::new();
    let mut depth = StackDepth::default();
    let mut count = 0;
    for instruction in instructions {
        let instruction = instruction.trim();
        let (mnemonic, operands) = instruction
            .split_once([' ', '\t'])
            .map_or((instruction, ""), |(mnemonic, operands)| {
                (mnemonic, operands.trim())
            });
        if depth.follow(mnemonic, operands) {
            if mnemonic == "push" {
                stores.push(StackAccess {
                    base: "rsp",
                    offset: -depth.current,
                    width: 8,
                });
            }
            continue;
        }
        let (destination, source) = operands.split_once(", ").unwrap_or((operands, ""));
        if writes_its_first_operand(mnemonic)
            && let Some(store) = stack_operand(destination)
        {
            stores.push(depth.normalized(store));
            continue;
        }
        if WIDE_LOADS.contains(&mnemonic)
            && (destination.starts_with("xmm") || destination.starts_with("ymm"))
            && let Some(load) = stack_operand(source).map(|load| depth.normalized(load))
            && load.width >= 16
            && stores
                .iter()
                .any(|store| store.width < load.width && store.overlaps(&load))
        {
            count += 1;
        }
    }
    count
}

/// The stack access a memory operand such as `qword ptr [rbp + 608]`
/// writes, or `None` for an operand that is no access relative to `rsp` or
/// `rbp` (a register, an immediate, an indexed or `rip`-relative address).
fn stack_operand(operand: &str) -> Option<StackAccess<'_>> {
    let (width, address) = operand.split_once(" ptr [")?;
    let width = match width {
        "byte" => 1,
        "word" => 2,
        "dword" => 4,
        "qword" => 8,
        "xmmword" => 16,
        "ymmword" => 32,
        _ => return None,
    };
    let address = address.strip_suffix(']')?;
    let (base, offset) = match address.split_once(' ') {
        None => (address, 0),
        Some((base, displacement)) => {
            let (sign, number) = displacement.split_once(' ')?;
            let number: i64 = number.parse().ok()?;
            match sign {
                "+" => (base, number),
                "-" => (base, -number),
                _ => return None,
            }
        }
    };
    matches!(base, "rsp" | "rbp").then_some(StackAccess {
        base,
        offset,
        width,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(listing: &str) -> Vec<String> {
        listing.lines().map(str::to_string).collect()
    }

    /// A `call` line answers its callee, which `never_calls` is matched
    /// against; any other instruction answers none.
    #[test]
    fn a_call_names_its_callee() {
        assert_eq!(
            called("\tcall <ns_runtime::jit::JitState>::body_of").as_deref(),
            Some("<ns_runtime::jit::JitState>::body_of")
        );
        assert_eq!(called("\tmov rax, qword ptr [rbp - 80]"), None);
        assert_eq!(called("ns_runtime::jit::cut::cut:"), None);
    }

    /// The header of stage 2's push: built on the stack by a qword, a byte
    /// and a dword store and more qwords, then moved with 16-byte loads, of
    /// which the ones over the narrow stores cannot be forwarded.
    #[test]
    fn a_wide_load_over_narrow_stores_is_counted() {
        let instructions = lines(
            "\tmov qword ptr [rbp + 40], 0\n\
             \tmov byte ptr [rbp + 56], 0\n\
             \tmov dword ptr [rbp + 60], r9d\n\
             \tmov qword ptr [rbp + 72], rax\n\
             \tmov qword ptr [rbp + 80], rcx\n\
             \tjbe .LBB12_7\n\
             \tmovdqu xmm0, xmmword ptr [rbp + 40]\n\
             \tmovdqu xmm1, xmmword ptr [rbp + 56]\n\
             \tmovups xmm2, xmmword ptr [rbp + 72]\n\
             \tmovups xmm3, xmmword ptr [rbp + 96]",
        );
        // `[rbp + 40]` spans the qword at 40, `[rbp + 56]` the byte and the
        // dword, `[rbp + 72]` the two qwords; `[rbp + 96]` nothing stored.
        assert_eq!(wide_loads_over_narrower_stores(&instructions), 3);
    }

    /// A narrow store from a vector register, a `setcc` and an arithmetic
    /// update are stores too, and so is a `push`, at the depth it moved
    /// `rsp` to.
    #[test]
    fn every_narrow_write_to_the_stack_is_a_store() {
        let instructions = lines(
            "\tmovq qword ptr [rsp + 32], xmm0\n\
             \tmovups xmm1, xmmword ptr [rsp + 32]\n\
             \tsete byte ptr [rbp + 8]\n\
             \tadd dword ptr [rbp + 20], 1\n\
             \tmovdqa xmm2, xmmword ptr [rbp + 8]\n\
             \tmovhps qword ptr [rbp + 40], xmm3\n\
             \tlddqu xmm4, xmmword ptr [rbp + 32]",
        );
        assert_eq!(wide_loads_over_narrower_stores(&instructions), 3);
        let pushed = lines(
            "\tpush rax\n\
             \tpush rcx\n\
             \tmovups xmm0, xmmword ptr [rsp]\n\
             \tsub rsp, 32\n\
             \tmovups xmm1, xmmword ptr [rsp]\n\
             \tmovups xmm2, xmmword ptr [rsp + 32]",
        );
        // The two pushes are the sixteen bytes at `[rsp]` after them, and
        // at `[rsp + 32]` once 32 more are taken; `[rsp]` then is new.
        assert_eq!(wide_loads_over_narrower_stores(&pushed), 2);
    }

    /// A comparison and a call through the stack read it: not stores.
    #[test]
    fn a_read_of_the_stack_is_no_store() {
        let instructions = lines(
            "\tcmp qword ptr [rbp + 8], 0\n\
             \tcall qword ptr [rbp + 16]\n\
             \tmovups xmm0, xmmword ptr [rbp + 8]",
        );
        assert_eq!(wide_loads_over_narrower_stores(&instructions), 0);
    }

    /// A 16-byte store read back by a 16-byte load forwards: not counted,
    /// nor are a load relative to another base and a load into a general
    /// register.
    #[test]
    fn a_wide_load_over_a_store_as_wide_is_not_counted() {
        let instructions = lines(
            "\tmovups xmmword ptr [rsp + 32], xmm6\n\
             \tmov qword ptr [rbp - 16], rax\n\
             \tmovups xmm0, xmmword ptr [rsp + 32]\n\
             \tmovups xmm1, xmmword ptr [rcx - 16]\n\
             \tmov rax, qword ptr [rbp - 16]",
        );
        assert_eq!(wide_loads_over_narrower_stores(&instructions), 0);
    }

    #[test]
    fn a_stack_operand_reads_its_width_base_and_offset() {
        assert_eq!(
            stack_operand("dword ptr [rbp - 60]"),
            Some(StackAccess {
                base: "rbp",
                offset: -60,
                width: 4
            })
        );
        assert_eq!(
            stack_operand("xmmword ptr [rsp]"),
            Some(StackAccess {
                base: "rsp",
                offset: 0,
                width: 16
            })
        );
        assert_eq!(stack_operand("qword ptr [rip + .Lconstant]"), None);
        assert_eq!(stack_operand("qword ptr [rbp + 8*rax + 16]"), None);
        assert_eq!(stack_operand("rax"), None);
    }

    /// A function is its sections' instructions, its funclets' included;
    /// directives, labels and other functions' code are not counted.
    #[test]
    fn the_listing_gives_each_function_its_size() {
        let listing = "\
\t.def\tns_runtime::vm::run;
.section .text,\"xr\",one_only,ns_runtime::vm::run,unique,7
\t.p2align\t4
ns_runtime::vm::run:
.seh_proc _RNvNtCs1_10ns_runtime2vm3run
\tpush rbp
\t.seh_pushreg rbp
\tmov qword ptr [rbp + 8], rcx
.LBB7_1:
\tmovups xmm0, xmmword ptr [rbp]
\tret
\t.seh_handlerdata
.section .text,\"xr\",one_only,ns_runtime::vm::run,unique,7
\t.seh_endproc
\"?dtor$3@?0?ns_runtime::vm::run@4HA\":
\tpush rbp
\tret
.section .text,\"xr\",one_only,<ns_runtime::heap::Heap>::pop_activation,unique,9
<ns_runtime::heap::Heap>::pop_activation:
\tmov eax, 1
\tret
.section .xdata,\"dr\",associative,<ns_runtime::heap::Heap>::pop_activation,unique,9
\t.long\t0
.section .text,\"xr\",one_only,ns_runtime::other,unique,10
\tnop
\tret
";
        let measured = measure(
            listing.as_bytes(),
            &[
                "ns_runtime::vm::run",
                "<ns_runtime::heap::Heap>::pop_activation",
            ],
        )
        .expect("a listing in memory reads");
        let run = &measured["ns_runtime::vm::run"];
        assert_eq!(run.instructions, 6);
        assert_eq!(run.wide_loads, 1);
        assert_eq!(run.sections, HashSet::from([7]));
        assert_eq!(
            measured["<ns_runtime::heap::Heap>::pop_activation"].instructions,
            2
        );
        assert_eq!(measured.len(), 2, "only the functions asked for");
    }

    #[test]
    fn every_budget_names_a_function_once() {
        let names: HashSet<&str> = BUDGETS.iter().map(|budget| budget.function).collect();
        assert_eq!(names.len(), BUDGETS.len());
    }
}
