---
title: "Several sends still leave machine code after the profile's findings, none looked into"
kind: investigation
areas: [jit, library, memory]
priority: P3
status: open
opened: 2026-12-05
origin: "2026-12-05, one iteration's `--trace=profile` reading of each program on a release build of `8642a576`."
related: [15, 82]
---

### What is slow or unexplained

**What else still leaves machine code after the profile's findings**
(2026-12-05, one iteration's `--trace=profile` reading of each program on a
release build of `8642a576`): `Float`'s `sin` and `cos` through their mirror
method leaves, CD's `Simulator>>simulate:` 25,000 calls each an iteration;
`Object>>=` through `object:equals:ifFail:`, DeltaBlueTon80's `Direction`
comparisons 31,371; `Array>>do:`'s `collectionSize:` sent to the mirror in the
kernel's own body, through the leaf shim, NBody 250,001; Json's `endCapture`,
`string:copyFrom:to:ifFail:` and `string:equals:ifFail:` 2,660 each; and the
remembered-set leaf, the Splay driver 196,477 and Havlak 57,265. None was looked
into.

Since 2027-01-02 the operations of the VM mirror are no longer among them as
such: a row is called from machine code, or run by the run loop and come back
from ([execution.md](../design/execution.md), "A row called with the frames
standing"). What still leaves machine code there is a row that declines:
`Object>>=` and `Value>>=` only make a mirror send, and where its row declines,
for an object whose class defines an `=` of its own, the interpreter makes the
send and runs the method's failure block. So the Ton80 comparisons above are
still to be looked into, and so are the leaf calls and the remembered-set leaf,
which leave nothing but cost a call each.
