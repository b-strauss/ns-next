//! The allocator of every integration test binary, declared by each as
//! `mod support;`.

/// mimalloc, as the shipped binaries use (`crates/ns-cli/src/main.rs`),
/// rather than the platform's heap: the system heap was a third of the
/// debugger's stop reader's time under the stress modes `PAUSE_DEBUGGER` and
/// `STEP_DEBUGGER`. The Newspeak heap is `ns-memory`'s own reservation and
/// never comes through it. Only on x86_64, as `Cargo.toml` says.
#[cfg(target_arch = "x86_64")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
