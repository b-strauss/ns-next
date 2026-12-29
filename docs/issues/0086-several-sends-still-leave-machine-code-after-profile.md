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

The activation mirror rows (`currentActivation:`, `activationNextHandler:`,
`activationHandlerClass:`, `activation:handlerActive:`,
`exceptionCaught:at:`), each an exit, would run without one only if they read
the activation stack from machine code; `object:inheritsMixinOf:` could become a
leaf independently of them. Since a callee without machine code leaves its
caller standing
([issue 82](0082-call-from-machine-code-into-callee-without-machine.md),
2026-12-29), these rows are what still abandons bodies in `bench_signal`: 14 in
one run, `Exception>>signal`, `isHandledAt:`, `invokeNextHandler`, `return:` and
the blocks of `invokeHandlerAt:disabling:`, whose calls make 34,090 entries of
abandoned bodies.
