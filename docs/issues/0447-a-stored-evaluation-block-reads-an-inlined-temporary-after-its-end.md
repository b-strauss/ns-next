---
title: "A block an evaluation stores reads an inlined block's temporary after its end"
kind: bug
wrong-output: true
areas: [debugger, compiler]
priority: P1
status: open
opened: 2026-12-23
origin: "The analysis of what a frame still needs, branch feature/standing-frames, 2026-12-23; older than the branch; the user sent it here"
---

### What happens

At a stop, an expression can store a block that names a temporary of the
stopped frame, `holder:: [count]`. Where `count` is the temporary of a
block the compiler inlined, the stored block reads the frame's register
by reference. That register belongs to `count` only while the inlined
block runs (`r[bytecode.register.inlined-lifetimes]`). A block run later,
once the program goes on, reads whatever stands there by then:

- after another turn of the loop, the later turn's temporary, so that the
  first program below answers 42 instead of 41;
- after a collection, a register the collector dropped. A debug build
  panics ("the frame at stack word 0 reads r14, which nothing wrote since
  its push or its callee's return", from `heap.rs`). A release build was
  not run; it has no such check and would read what the collector left.

Both were seen under the optimized lowering. The reference lowering
answers 41 for both programs.

That a debugger keeps every variable of a frame does not help: what it
keeps are variables past their last read, never an inlined block's
register outside its lifetime (`docs/design/debugger.md`, "Every variable
is kept"). A block the program itself makes is not affected, since the
compiler puts an inlined block's captured temporary into a vector made
afresh at each evaluation, and the image decoder refuses a body that names
such a register by reference (`r[bytecode.verify.outer-locals]`).

### What should happen

The stored block answers the value of the temporary it was made over, 41,
whenever it is run, as a block written in the program there does
(`r[vm.compiler.inlined-temporaries-fresh]`).

### Program that shows it

Each is stopped at the line `self sink: count`, evaluates
`holder:: [count]`, `holder` a slot of the module, and is then continued.
The first answers 42 under the optimized lowering:

```
run = ( | turn ::= 0. |
  [turn < 2] whileTrue: [ | count ::= 41 + turn. |
    turn:: turn + 1.
    self sink: count ].
  ^holder value )
```

The second panics a debug build under the optimized lowering:

```
run = ( | turn ::= 0. |
  turn = 0 ifTrue: [ | count ::= 41. |
    turn:: turn + 1.
    self sink: count ].
  [turn < 200000] whileTrue: [ Array new: 100. turn:: turn + 1 ].
  ^holder value )
```

### Where

- `crates/ns-runtime/src/compiler/evaluation.rs`, which compiles the
  expression as a block standing at the frame's program counter and names
  the frame's registers with `LoadOuterLocal` and `StoreOuterLocal`
- `crates/ns-runtime/src/debugger/evaluation.rs`, which pushes it above
  the stopped frame
- `docs/design/debugger.md`, "Evaluation"
