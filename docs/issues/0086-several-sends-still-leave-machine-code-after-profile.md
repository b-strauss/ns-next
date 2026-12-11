---
title: "Several sends still leave machine code after the profile's findings, none looked into"
kind: investigation
areas: [jit, library, memory]
priority: P3
status: open
opened: 2026-12-05
origin: "2026-12-05, one iteration's `--trace=profile` reading of each program on a release build of `8642a576`."
related: [15]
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
