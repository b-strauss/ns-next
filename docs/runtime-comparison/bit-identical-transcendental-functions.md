# Transcendental functions that answer the same bits on every platform

`sin`, `cos`, `tan`, their inverses, `exp`, `ln`, `log:` and
`raisedTo:` on a `Float` would answer the same result on Windows, Linux
and macOS, on x64 and AArch64, by computing them with one implementation
the binary carries instead of each platform's C library. It serves
robustness: a program's output, a golden and an image's behaviour stop
depending on where they run.

## What it would bring

IEEE 754 fixes the result of `+`, `-`, `*`, `/` and `sqrt` to the last
bit; it does not fix the transcendental functions, and the system
libraries differ in the last bit for some arguments. A program that
prints `x sin`, or branches on a comparison of two such results, can
therefore answer differently on two platforms at exit status 0. For
ns-next that touches three things: the goldens, which the CI runs on
three platforms against one recorded output
(`goldens/library/number/float/float_sine_cosine_and_truncation.ns`,
`float_mathematics_and_rounding.ns`); the benchmark programs, held to
recorded results; and an image built on one platform and loaded on
another, which the format allows. With one implementation, "the same
program gives the same output" holds across platforms as it holds
across tiers.

No divergence has been observed in ns-next's suite; the goldens that
exist pass on all three platforms, which says their arguments are ones
the libraries agree on.

## What it would cost the running system

Speed of the functions themselves: a portable Rust implementation of
`sin` or `exp` is typically within a small factor of a tuned system
library's, sometimes slower, since system libraries use
processor-specific code paths. No benchmark of ns-next's set spends its
time there -- NBody and Mandelbrot use `sqrt` and arithmetic, which are
exact and stay in machine code (`jit/floats.rs`) -- so the estimate is
"nothing measurable on the benchmark set, a constant factor on a
program that is a loop of `sin`", unmeasured. The binary grows by the
implementation, some tens of kilobytes. No cost to sends, the heap or
an image.

It also adds an external dependency if the implementation is a crate,
which `CLAUDE.md` asks a reason for that survives review; the reason
would be this guarantee.

## Where ns-next stands

- The leaves call Rust's `f64` methods, which call the platform's C
  library: `receiver_float.sin()`, `.cos()`, `.tan()`, `.asin()`,
  `.acos()`, `.atan()`, `f64::atan2`, `.exp()`, `.ln()`, `.log10()`,
  `f64::powf` (`crates/ns-runtime/src/builtins/numbers/float.rs:146-160`).
  The comment there records the reasoning so far: "Primordial Soup's are
  the C library's `sin` and `cos`; Rust's call the same functions. No
  benchmark result depends on their last bit (CD was checked against
  correctly rounded values)."
- `Float`'s arithmetic, orderings, `sqrt`, roundings and conversions
  are computed in machine code bit for bit as their leaves compute them
  (`docs/design/execution.md`, "Floats in machine code"); the
  transcendental rows are leaves, so one implementation serves every
  tier.
- A NaN equals a NaN and a `Float` prints as the shortest text that
  reads back (`docs/design/core-library.md`, "The numeric tower"), so
  printing adds no platform dependence of its own.

## What other systems do

Bracha's operations document decides that float results are
bit-identical across hosts, with a canonical NaN and the transcendental
functions from one bundled implementation rather than the host's
library or JavaScript's `Math`
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:195-198`,
`:639`). Eurasia depends on the `libm` crate, a port of musl's
implementation (`prior-art/eurasia/crates/eurasia-core/Cargo.toml:10`),
and lists the consequence among its differences from Primordial Soup:
"bit-identical on every host. Results may differ from psoup in the last
bit" (`prior-art/eurasia/docs/EXPECTED_DIFFERENCES.md:67`). For Eurasia
the motive is replay across a browser and a native host; the property
is the same one ns-next's cross-platform goldens ask for.

## How ns-next could build it

1. A probe: the transcendental rows evaluated over a sweep of arguments
   on the three CI platforms, the results compared, to learn whether
   and where the platforms differ today.
2. The implementation: a pure-Rust one as a dependency of `ns-runtime`,
   or the functions written in the repository, each constant sourced.
3. `builtins/numbers/float.rs` calls it for the eleven functions; the
   rule for `Float`'s functions in the book states that their results
   are the same on every platform, and a `vm.*` rule that no leaf's
   result depends on the platform's C library, detected by the CI's
   three platforms running a golden of the sweep's hard cases.
4. Every golden and benchmark result that changes in the last bit is
   established right against a correctly rounded reference before its
   `.toml` changes ("Program outcomes are pinned, not re-derived").

No invariant of the heap, the JIT or the image is touched; the image
format carries a `Float`'s bits.

## Open questions

- Is cross-platform bit identity of these functions a guarantee ns-next
  makes, or is the last bit left to the platform as in C?
- A dependency, or the functions in the repository?
- Correctly rounded results (one answer by definition, slower) or one
  fixed faithful implementation (one answer by convention)?
