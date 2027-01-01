---
title: "`ArbitraryInteger::gcd` is quadratic, and the image decoder runs it on every fraction"
kind: performance
areas: [library, image]
priority: P2
status: open
opened: 2026-10-11
origin: "From `image-format.md`, \"A `Fraction` is a value on the wire too\". In `docs/OPEN-WORK.md` at the latest since `fdd7a263` (2026-10-11)."
related: [470]
---

### What is slow or unexplained

**A subquadratic gcd.** `ArbitraryInteger::gcd` is Euclid's algorithm with a
full division per step, quadratic or worse in the digit count, and the image
decoder runs it on every `VALUE_FRACTION` to check the normal form
(`decode::read_fraction`): an image carrying a fraction of millions of digits
keeps the loader busy for a long time, though its memory stays inside the bound
`decode_value` derives. Lehmer's gcd, or a binary one on words, would bound it;
not taken. [image-format.md](../design/image-format.md), "A `Fraction` is a
value on the wire too".

### Where

- [image-format.md](../design/image-format.md), "A `Fraction` is a value on the
  wire too"
- `ArbitraryInteger::gcd`
- `decode::read_fraction`
