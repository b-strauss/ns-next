---
title: "A `Float`'s transcendental functions answer the platform's last bit"
kind: bug
areas: [library]
priority: P2
status: open
opened: 2026-12-09
origin: "CI of pull request 25 (feature/numbers-unboxed), 2026-12-09: a golden summing `sin` printed another last digit on Linux than on Windows; the user decided the same day that the functions answer alike everywhere"
---

### What happens

`Float>>sin`, `cos`, `tan`, `arcSin`, `arcCos`, `arcTan`, `atan:`, `exp`,
`ln`, `log` and `raisedTo:` answer what the operating system's C library
answers. Their leaves in `builtins/numbers/float.rs` call Rust's `f64`
methods (`sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `exp`,
`ln`, `log10`, `powf`), and the standard library hands each to the
platform's `libm`: the C runtime on Windows, glibc on Linux, Apple's
`libm` on macOS. Their results differ in the last bit for some arguments,
so one program prints different digits on different platforms.

Within one platform the result is the same in every tier: the
interpreter, baseline code and optimized code all call the same leaf, and
no tier computes these functions itself (`jit/float_operations.rs` lists
them among the primitives it never lowers). Only the platforms differ.

The functions that are already exact stay so: `sqrt` (the hardware's
correctly rounded square root), `floor`, `ceiling`, `rounded`,
`truncated`, `abs`, `negated`, the four arithmetic operations and the
conversions, every one of them correctly rounded or exact by IEEE 754.

### What should happen

Every platform answers the same `Float` for the same arguments, decided
with the user on 2026-12-09. The book's rule for these functions states
which value that is. Two ways to make it so:

- **One implementation everywhere**, such as the Rust project's `libm`
  crate, a port of musl's `libm` to Rust: the same code computes on every
  platform, so every platform answers alike. The values are fixed, but
  not correctly rounded, and the rule can only name the implementation.
  Java's `StrictMath`, which prescribes fdlibm's results, is this way.
- **Correctly rounded functions**, as the CORE-MATH project computes
  them: each answer is the double nearest the exact mathematical value,
  so every platform answers alike, and the rule says so without naming
  any implementation. Which Rust implementation would serve has not been
  examined yet.

Either way is a new external dependency or code adapted from one, a
licensing decision (`CLAUDE.md`, "Design decisions"), which needs a
reason that survives review. The recommendation given on 2026-12-09 is
the correctly rounded way, since the rule can then say what the answer
is.

### Program that shows it

```newspeak
class Sines = Object new () (
  public main: platform args: arguments = (
    | sum ::= 0.0. |
    1 to: 2000 do: [:index | sum:: sum + (index asFloat * 0.5) sin].
    platform transcript show: sum printString; newLine.
  )
)
```

On Windows it prints `1.2703709815935595`, on Linux (glibc)
`1.2703709815935613`, interpreted or optimized alike. The golden
`goldens/runtime/optimizer/a_float_lives_across_a_send.ns` held this sum
until the same day, when its send became `printString size`, since its
subject is a `Float` living across a send.

### Where

- `crates/ns-runtime/src/builtins/numbers/float.rs`, the leaves of
  `FloatPrimitive::Sine` through `FloatPrimitive::RaisedTo`; the comment
  beside `Sine` says Primordial Soup's are the C library's functions
  too.
- `crates/ns-runtime/core-library/Kernel.ns`, `Float`'s and `Number`'s
  documentation of these methods, which says nothing of their precision.
- `docs/design/core-library.md`, "The numeric tower".
- The book: no rule states these functions' results yet.
