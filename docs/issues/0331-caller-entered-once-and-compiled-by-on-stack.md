---
title: "A caller entered once and compiled by on-stack replacement can be abandoned for good in practice"
kind: bug
areas: [jit]
priority: P2
status: open
opened: 2026-11-02
origin: "Noted 2026-11-02."
related: [12]
---

### What happens

A loop whose own instructions leave machine code once in many turns -- a send
no leaf answers, a message a slot handles -- switches back in at its next
backward jump and spends its body's exit budget over the run, so that the body
is abandoned. Its revival waits for its interpreted entries or for collections,
and a body entered once in a run that allocates nothing gets neither, so its
loop runs interpreted to its end.

A callee without machine code causes none of this: the interpreter runs it above
its caller's standing frame, and the call spends none of the caller's budget
([issue
82](0082-call-from-machine-code-into-callee-without-machine.md)).

### Program that shows it

```
class Subject = Object new (
  | doesNotUnderstand ::= nil. |
) (
  public run: count exitEvery: period = (
    | index ::= 0. next ::= period. |
    [index < count] whileTrue: [
      index:: index + 1.
      index = next ifTrue: [
        next:: next + period.
        self missing
      ]
    ].
    ^index
  )
) : ()
```

`run: 10000000 exitEvery: 1000` leaves at `self missing`, which the setter of
the slot answers, 64 times and is abandoned.

### Where

`jit/mod.rs` (abandonment, revival); [execution.md](../design/execution.md),
"When a body is compiled".
