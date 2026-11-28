# A program's own number class as the right operand of kernel arithmetic

`3 + q` would reach `q` when `q` is an instance of a class a program
wrote -- a complex number, an interval, a quantity with a unit --
instead of signalling an `ArgumentError`. It serves specification
conformance in the sense of the principles (no valid construct is left
out for being rare) and agreement with the kernel API ns-next adopted.

## What it would bring

A class under `Number`, or any class that defines arithmetic, can be a
receiver today: `q + 3` runs the program's `+`. It cannot be an
argument of the kernel's numbers: `3 + q` asks `Integer`'s leaf, which
declines, and the failure path ends in "+ requires a numeric argument".
So a program's number is not interchangeable with the kernel's, and
generic code -- a sum over a collection that starts at `0`, a matrix
product, `Som.ns`-style reductions -- fails on the first element. With
a defined hand-over to the argument, the kernel's arithmetic and
orderings become open to new kinds of number with no change to the
kernel for each.

Nothing was measured; this is a capability, not a speed.

## What it would cost the running system

Nothing on the path of two kernel numbers: the leaf answers and the
failure block does not run. The inlined integer fast path
(`IntegerBinary`), the row stubs and the optimizing tier's nodes fall
back to the send exactly where they do today. The failure path gains
one send to the argument where it now signals; a wrong argument that is
no number at all (`3 + nil`) then signals from `Object`'s default
method rather than from the leaf's failure block -- the same
`ArgumentError`, one activation deeper, or a `doesNotUnderstand:`,
depending on the decision below. The shipped kernel grows by the
default methods on `Object` or `Number`, a few bodies of compiled code
in the embedded shipped code and in every image's shipped-names table
only if a program names them.

## Where ns-next stands

- A kernel arithmetic method is a mirror send with a failure block that
  sends to `super`: `^vmMirror integer: self add: other ifFail: [^super
  + other]` (`crates/ns-runtime/core-library/Kernel.ns:3206-3208`); the
  chain ends in `Number`, which signals the `ArgumentError`.
- The leaves compute every combination of `SmallInteger`,
  `LargeInteger`, `Float` and `Fraction`, so no selector hands over
  between the kernel's own classes.
- `docs/design/core-library.md`, "No double-dispatch selectors", records
  the decision: Primordial Soup's sixteen `addFromNumber:`-style
  selectors "are its mechanism for mixed operands, public only for
  being that; here the leaves compute every combination, so the
  selectors are left out", and an argument that is no number signals an
  `ArgumentError` where Primordial Soup's arithmetic ends in
  `doesNotUnderstand: #addFromNumber:`. The decision weighed the
  kernel's own tower; a program's class as an operand is not among its
  reasons.
- `CLAUDE.md` says `Kernel.ns` takes "Primordial Soup's whole core API
  ... its selectors and behaviour adopted"; these selectors are a
  recorded exception to it.

## What other systems do

In Primordial Soup the hand-over is the kernel's ordinary code:
`Integer>>+` is a primitive whose body is `^other addFromNumber: self`
(`prior-art/primordialsoup/newspeak/KernelForPrimordialSoup.ns:1942-1945`),
`Fraction>>+` sends `other addFromFraction: self` for a non-fraction
(`:1178`), and each number class implements the receiving side
(`:1039`, `:1236`, `:1608`). A program's class that implements
`addFromNumber:` therefore takes part.

Bracha's kernel contract keeps this as part of a native's contract: on
an argument kind it does not handle, the native "answers the result of
a defined send (`x addFromInteger: self`). This is a tail send, not
arbitrary code"
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:85`), and
the operations table lists the selector for each arithmetic native
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:177`). Eurasia
implements it as the native outcome `TailSend`
(`prior-art/eurasia/crates/eurasia-core/src/natives.rs:617-625`) and
also hands an ordering with a non-number to the argument, reversed.

## How ns-next could build it

1. Decide the protocol: Primordial Soup's selectors by operation and
   receiver kind, or one generic hand-over (the receiver, the selector)
   that a program's class implements once.
2. In `Kernel.ns`, the last failure block of each arithmetic and
   ordering method -- `Number`'s, where the `super` chain ends -- sends
   that message to the argument instead of signalling; `Object` or
   `Number` declares the default, which signals today's
   `ArgumentError` with today's text, so `3 + nil` prints what it
   prints now.
3. No leaf changes and no Rust: the leaves decline as before
   (`r[vm.dispatch.declining-leaf-changes-nothing]`), and the failure
   block is Newspeak the JIT already compiles.
4. Every new member documented to the core library's standard; the
   golden image fixture regenerated, since the shipped source changes.
5. Goldens under `goldens/library/number/`: a program's number on the
   right of each operator and ordering for each kernel class on the
   left, the default's error for a non-number, a `Proxy` as the
   argument. The rule for arithmetic in the run-time part of the book
   gains the hand-over.

The numeric tower's rule that any two kernel numbers compare by exact
value is untouched; `=` keeps answering `false` for a non-number.

## Open questions

- Reopen the decision "No double-dispatch selectors", now for the
  program's sake rather than the tower's?
- Primordial Soup's selectors, for programs written against that API,
  or one generic message?
- Is the default on `Object`, so that any object may be asked, or does
  a non-number end in `doesNotUnderstand:` as in Primordial Soup?
- Do the orderings hand over too (`3 < q` as `q > 3`), as Eurasia's do?
