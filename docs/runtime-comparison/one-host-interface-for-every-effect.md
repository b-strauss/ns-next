# One host interface for every effect of the runtime

Everything `ns-runtime` takes from or gives to the operating system on a
program's behalf -- the clock, entropy, the transcript's output, files
-- would go through one interface a host implements, instead of calls
to `std` from where each is needed. It serves robustness and tooling (a
host can record, replay, redirect or refuse each effect) and embedding
(a host other than a process with standard streams).

## What it would bring

- **An embedder decides.** A language server, a test harness, a GUI or
  a second interpreter in one process gives a program its own
  transcript, its own clock and its own files, without the program's
  output landing on the process's standard output.
- **Tests control time and input.** A golden that reads the clock can
  be given one, so its output is pinned.
- **Recording and replay have a place to stand**
  ([record-and-replay-at-the-host-boundary.md](record-and-replay-at-the-host-boundary.md)):
  a recorder is a host that wraps another.
- **A target without an operating system's services** -- a browser, an
  embedded host -- needs every such call in one place before it can be
  considered at all.

No source measured a gain; this is structure.

## What it would cost the running system

One indirect call where a leaf reaches the host, in place of a direct
call into `std`: on the transcript's write and the clock's read. The
write is dominated by the system call behind it; the clock's read is
tens of nanoseconds either way, and the benchmark harness reads it once
per measured iteration. No cost on sends, allocation, the barrier or the
collector, none in memory or in an image; the interpreter gains one
field holding the host.

## Where ns-next stands

- The host is reached directly: `crates/ns-runtime/src/platform.rs`
  locks `std::io::stdout()` for the transcript (`:110`) and reads
  `std::time::Instant` for the clock (`:153`); the debugger's token
  takes entropy from `ns-memory`'s `random.rs`.
- Program arguments enter through `main: platform args:`, which the
  host builds (`crates/ns-cli/src/entry.rs`).
- A host installs some things already: a trace sink
  (`Interpreter::set_trace`), the debugger's remote
  (`Interpreter::attach_debugger`). Those are the model: a typed
  interface the embedding binary implements.
- `ns-runtime` uses `std` freely beyond effects -- thread-locals for the shipped
  modules' tables (`crates/ns-runtime/src/interpreter/core_library.rs:135`,
  `interpreter/kernel.rs:24`), paths in module identities, and `ns-memory`'s
  reservations -- so a host interface covers a program's effects, not the
  runtime's dependence on an operating system.

## What other systems do

Eurasia's core is `no_std` and takes every effect through a `Host`
trait: `print`, `monotonic_nanos`, `utc_nanos`, `random_bytes`,
`wait_until`, `host_operation`, `checkpoint`, `save_image`,
`read_file`, `write_file`, and the installation of compiled code
(`prior-art/eurasia/crates/eurasia-core/src/host.rs:91-206`). A native
host, a web host, a recorder and a replayer each implement it
(`prior-art/eurasia/crates/eurasia-host/src/lib.rs`;
`prior-art/eurasia/crates/eurasia-core/src/replay.rs:221`, `:444`).
Bracha's contract makes the rule general: file input and output and
operating system services are libraries over the foreign function
interface, not kernel operations
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:504`, section
10).

## How ns-next could build it

1. A trait in `ns-runtime` with one method per effect a mirror row of
   class input or output needs today (write to the transcript, read the
   monotonic clock), a default implementation over `std`, and
   `Interpreter` holding a boxed host a caller may replace before a run.
2. `platform.rs`'s functions become calls on it; the leaves that reach
   them stay leaves (`r[vm.machine.leaf-contract]`): a host method runs
   no Newspeak code and gets no handle, only bytes and numbers, so
   `r[vm.handle.host-holds-only-roots]` holds unchanged.
3. A test with a host that captures the transcript and fixes the clock;
   the analyzer's interpreters, which run no program, take a host that
   refuses output.
4. Every later effect -- files, sockets, a random source for programs
   -- is added as a method here and a row of the mirror, never as a
   direct call; a test greps `ns-runtime` for `std::fs`, `std::net` and
   the clock outside the default host, as `jit_architecture_split.rs`
   holds the JIT's files to the macro assembler.

No rule of the specification changes: a program sees the same platform.

## Open questions

- Is the host one trait object, or a type parameter of the interpreter,
  which costs nothing per call and changes every signature?
- Does the interface cover standard error and the process's exit, which
  `ns-cli` handles today?
- Is running without an operating system a goal, which would turn the
  thread-locals and `ns-memory`'s reservations into questions too?
