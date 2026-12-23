//! `ns-next` where a strict shadow stack is in force, which machine code
//! does not run under, and that the executable asks for none
//! (`docs/design/execution.md`, "Standing optimized frames",
//! "Conditions").

mod common;

#[cfg(any(windows, debug_assertions))]
use std::process::Command;
#[cfg(any(windows, debug_assertions))]
use std::process::Output;

/// `ns-next run` of a golden whose loop the JIT compiles, the JIT wanted
/// whatever the environment of the suite's run says.
#[cfg(any(windows, debug_assertions))]
fn run_of_a_loop() -> Command {
    let mut command = common::target_command(env!("CARGO_BIN_EXE_ns-next"));
    command
        .env_remove("NS_NEXT_NO_JIT")
        .arg("run")
        .arg(common::golden("language/control-flow/while_loop"));
    command
}

/// Holds the outcomes of `run_of_a_loop`, alone and with
/// `--jit-statistics`, to the program's own output, one line that names the
/// shadow stack and no compile.
#[cfg(any(windows, debug_assertions))]
fn assert_interpreted_under_a_shadow_stack(plain: &Output, counted: &Output) {
    let as_usual = run_of_a_loop().output().expect("ns-next runs");
    assert!(!as_usual.stdout.is_empty());
    for output in [plain, counted] {
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{errors}");
        assert_eq!(output.stdout, as_usual.stdout, "{errors}");
    }
    let errors = String::from_utf8_lossy(&plain.stderr);
    assert_eq!(errors.lines().count(), 1, "{errors}");
    assert!(errors.contains("shadow stack"), "{errors}");
    let errors = String::from_utf8_lossy(&counted.stderr);
    let lines: Vec<&str> = errors.lines().collect();
    assert_eq!(lines.len(), 2, "{errors}");
    assert!(lines[0].contains("shadow stack"), "{errors}");
    assert!(
        lines[1].starts_with("jit: 0 bodies, 0 twins compiled"),
        "{errors}"
    );
}

/// Under the strict mode of Windows' shadow stack, which ends a process at
/// the first return to a rewritten address.
#[cfg(windows)]
// spec: vm.machine.no-strict-shadow-stack
#[test]
fn under_a_strict_shadow_stack_a_program_runs_interpreted() {
    use ns_memory::shadow_stack::{
        SHADOW_STACK_STRICT, a_process_can_have_a_shadow_stack, output_under_a_policy,
    };
    /// How long a child may take, which takes milliseconds.
    const CHILD_TIME: std::time::Duration = std::time::Duration::from_secs(30);
    if !a_process_can_have_a_shadow_stack() {
        println!("skipped: this processor or this Windows has no shadow stack");
        return;
    }
    let run = |command: &Command| {
        output_under_a_policy(command, SHADOW_STACK_STRICT, CHILD_TIME)
            .expect("ns-next ends within 30 s")
    };
    let plain = run(&run_of_a_loop());
    let counted = run(run_of_a_loop().arg("--jit-statistics"));
    assert_interpreted_under_a_shadow_stack(&plain, &counted);
    println!("ran under a strict shadow stack");
}

/// `command` in a process that takes itself to be under a strict shadow
/// stack, as a debug build does when it is told to.
#[cfg(debug_assertions)]
fn simulated(command: &mut Command) -> Output {
    command
        .env("NS_NEXT_SIMULATE_STRICT_SHADOW_STACK", "1")
        .output()
        .expect("ns-next runs")
}

/// The same with the shadow stack simulated, on every system, whether its
/// processor has one or not.
#[cfg(debug_assertions)]
// spec: vm.machine.no-strict-shadow-stack
#[test]
fn a_refused_jit_is_named_once_and_the_program_runs() {
    if !ns_runtime::HAS_A_JIT {
        println!("skipped: this build has no JIT to refuse");
        return;
    }
    assert_interpreted_under_a_shadow_stack(
        &simulated(&mut run_of_a_loop()),
        &simulated(run_of_a_loop().arg("--jit-statistics")),
    );
    // A JIT nobody wanted is not reported missing. The stress modes want
    // one whatever this variable says.
    let mut unwanted = run_of_a_loop();
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("NS_NEXT_STRESS_") {
            unwanted.env_remove(name);
        }
    }
    let unwanted = simulated(unwanted.env("NS_NEXT_NO_JIT", "1"));
    assert_eq!(String::from_utf8_lossy(&unwanted.stderr), "");
}

/// A little-endian number of `BYTES` bytes at `offset`.
#[cfg(any(windows, target_os = "linux"))]
fn number<const BYTES: usize>(file: &[u8], offset: usize) -> usize {
    let mut wide = [0; 8];
    wide[..BYTES].copy_from_slice(&file[offset..offset + BYTES]);
    usize::try_from(u64::from_le_bytes(wide)).expect("an offset of a file")
}

/// Whether the PE32+ image `file` is marked compatible with the shadow
/// stack, as `/CETCOMPAT` marks one: an entry of its debug directory holds
/// the extended DLL characteristics, and their bit is set. Every offset and
/// number is the format's
/// (https://learn.microsoft.com/en-us/windows/win32/debug/pe-format).
#[cfg(windows)]
fn is_marked(file: &[u8]) -> bool {
    // What a build marks is its platform's, so no gate leaves this out.
    ns_runtime::reach::record(ns_runtime::reach::Reach::Platform);
    /// `IMAGE_DEBUG_TYPE_EX_DLLCHARACTERISTICS`.
    const EXTENDED_CHARACTERISTICS: usize = 20;
    /// `IMAGE_DLLCHARACTERISTICS_EX_CET_COMPAT`.
    const COMPATIBLE: usize = 0x0001;
    const DEBUG_ENTRY_BYTES: usize = 28;
    const SECTION_BYTES: usize = 40;
    let signature = number::<4>(file, 0x3C);
    assert_eq!(&file[signature..signature + 4], b"PE\0\0");
    let header = signature + 4;
    let optional = header + 20;
    assert_eq!(number::<2>(file, optional), 0x20B, "a PE32+ image");
    // The debug directory is the seventh data directory.
    assert!(number::<4>(file, optional + 108) > 6);
    let directory = number::<4>(file, optional + 160);
    let bytes = number::<4>(file, optional + 164);
    let sections = optional + number::<2>(file, header + 16);
    let Some(directory) = (0..number::<2>(file, header + 2))
        .map(|index| sections + index * SECTION_BYTES)
        .find_map(|section| {
            let start = number::<4>(file, section + 12);
            let within = directory.checked_sub(start)?;
            (within < number::<4>(file, section + 8))
                .then(|| number::<4>(file, section + 20) + within)
        })
    else {
        assert_eq!(bytes, 0, "a debug directory outside every section");
        return false;
    };
    (0..bytes / DEBUG_ENTRY_BYTES)
        .map(|index| directory + index * DEBUG_ENTRY_BYTES)
        .filter(|entry| number::<4>(file, entry + 12) == EXTENDED_CHARACTERISTICS)
        .any(|entry| number::<4>(file, number::<4>(file, entry + 24)) & COMPATIBLE != 0)
}

/// Whether the 64-bit ELF image `file` is marked for a shadow stack: its
/// note `.note.gnu.property` holds `SHSTK` on x86_64 or `GCS` on AArch64,
/// by which glibc's loader switches one on. The notes are found by their
/// segments, as the loader finds them. The file's layout is the System V
/// ABI's (https://gabi.xinuos.com/elf/07-pheader.html), the property's
/// numbers are glibc's `elf.h`
/// (https://sourceware.org/git/?p=glibc.git;a=blob;f=elf/elf.h).
#[cfg(target_os = "linux")]
fn is_marked(file: &[u8]) -> bool {
    // What a build marks is its platform's, so no gate leaves this out.
    ns_runtime::reach::record(ns_runtime::reach::Reach::Platform);
    /// `PT_NOTE` and `PT_GNU_PROPERTY`.
    const NOTES: [usize; 2] = [4, 0x6474_E553];
    /// `NT_GNU_PROPERTY_TYPE_0`.
    const PROPERTIES: usize = 5;
    /// `GNU_PROPERTY_X86_FEATURE_1_AND` with
    /// `GNU_PROPERTY_X86_FEATURE_1_SHSTK`, and
    /// `GNU_PROPERTY_AARCH64_FEATURE_1_AND` with
    /// `GNU_PROPERTY_AARCH64_FEATURE_1_GCS`.
    const FEATURES: (usize, usize) = if cfg!(target_arch = "x86_64") {
        (0xC000_0002, 1 << 1)
    } else {
        (0xC000_0000, 1 << 2)
    };
    assert_eq!(&file[..5], b"\x7FELF\x02", "a 64-bit ELF image");
    let segments = number::<8>(file, 0x20);
    let segment_bytes = number::<2>(file, 0x36);
    (0..number::<2>(file, 0x38))
        .map(|index| segments + index * segment_bytes)
        .filter(|segment| NOTES.contains(&number::<4>(file, *segment)))
        .any(|segment| {
            let mut note = number::<8>(file, segment + 8);
            let end = note + number::<8>(file, segment + 32);
            let alignment = number::<8>(file, segment + 48).max(4);
            while note + 12 <= end {
                let name = note + 12;
                let name_bytes = number::<4>(file, note);
                let contents = (name + name_bytes).next_multiple_of(alignment);
                let contents_end = contents + number::<4>(file, note + 4);
                if number::<4>(file, note + 8) == PROPERTIES
                    && &file[name..name + name_bytes] == b"GNU\0"
                {
                    let mut property = contents;
                    while property + 8 <= contents_end {
                        let bytes = number::<4>(file, property + 4);
                        if number::<4>(file, property) == FEATURES.0
                            && number::<4>(file, property + 8) & FEATURES.1 != 0
                        {
                            return true;
                        }
                        property = (property + 8 + bytes).next_multiple_of(8);
                    }
                }
                note = contents_end.next_multiple_of(alignment);
            }
            false
        })
}

/// `ns-next` asks for no shadow stack, so that none is in force by default
/// and machine code runs.
#[cfg(any(windows, target_os = "linux"))]
// spec: vm.machine.no-strict-shadow-stack
#[test]
fn the_executables_are_not_marked_for_a_shadow_stack() {
    let file = std::fs::read(env!("CARGO_BIN_EXE_ns-next")).expect("the built ns-next");
    assert!(!is_marked(&file));
}

/// The reader of the mark finds it where it is: Windows' own libraries are
/// built with `/CETCOMPAT` on x64.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn a_marked_image_is_read_as_marked() {
    let system = std::env::var("SystemRoot").expect("the Windows directory");
    let file = std::fs::read(format!("{system}\\System32\\ntdll.dll")).expect("ntdll");
    assert!(is_marked(&file));
}

/// The reader of the mark finds it where it is: an image of nothing but its
/// header, one segment of notes, and in it a note of another kind before
/// the properties.
#[cfg(target_os = "linux")]
#[test]
fn a_marked_image_is_read_as_marked() {
    let image = |feature: (u32, u32)| {
        let mut file = vec![0u8; 0x40 + 56];
        file[..5].copy_from_slice(b"\x7FELF\x02");
        file[0x20..0x28].copy_from_slice(&0x40u64.to_le_bytes());
        file[0x36..0x38].copy_from_slice(&56u16.to_le_bytes());
        file[0x38..0x3A].copy_from_slice(&1u16.to_le_bytes());
        let start = file.len() as u64;
        // Another note, then the properties: the ISA the image uses, then
        // the features.
        for word in [4, 8, 1, u32::from_le_bytes(*b"GNU\0"), 0, 0] {
            file.extend(u32::to_le_bytes(word));
        }
        for word in [4, 32, 5, u32::from_le_bytes(*b"GNU\0")] {
            file.extend(u32::to_le_bytes(word));
        }
        for word in [0xC001_0002, 4, 1, 0, feature.0, 4, feature.1, 0] {
            file.extend(u32::to_le_bytes(word));
        }
        let bytes = file.len() as u64 - start;
        file[0x40..0x44].copy_from_slice(&4u32.to_le_bytes());
        file[0x48..0x50].copy_from_slice(&start.to_le_bytes());
        file[0x60..0x68].copy_from_slice(&bytes.to_le_bytes());
        file[0x70..0x78].copy_from_slice(&8u64.to_le_bytes());
        file
    };
    let (kind, marked, others) = if cfg!(target_arch = "x86_64") {
        (0xC000_0002, 0b010, 0b101)
    } else {
        (0xC000_0000, 0b100, 0b011)
    };
    assert!(is_marked(&image((kind, marked))));
    assert!(!is_marked(&image((kind, others))));
}
