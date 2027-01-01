---
title: "No design says how the finished ns-next becomes faster than Java"
kind: design-question
areas: [jit, memory, image]
priority: P2
status: open
opened: 2027-01-01
origin: "The user's goal of 2027-01-01, on branch feature/standing-frames: the finished system is to be faster than Java, with methods of its own where the known ones do not reach it"
related: [76, 90, 91, 92, 240, 471]
---

### The question

The goal is a finished system faster than Java (the user, 2027-01-01). The
designed stages of the optimizing JIT follow HotSpot and V8 and say how to come
close to them, not how to pass them. Which properties of Newspeak let machine
code do less work than HotSpot's for the same program, and what has to be built
to use them?

No proof is known that it cannot be done: once types and targets are settled, a
loop can compile to the same machine code whatever language it came from. A
design has to say for each program where the work saved comes from.

**Where it stands.** In the nightly run of `master` of 2026-12-29 (commit
a8463699, a shared Linux runner, one run) Java is ahead by 9.3 times on the
geometric mean of the sixteen programs: the least on Mandelbrot (2.2 times),
Storage (3.4) and List (5.0), the most on NBody (23), Json (20) and
DeltaBlueTon80 (20).

### Options

Parts of one answer rather than alternatives. The first four rest on what
Newspeak guarantees and Java does not; each is described in its issue.

- **Value objects without identity** ([issue
  92](0092-research-directions-for-the-jit.md)): passed in registers, copied
  freely, and laid into the object that holds them. An ordinary Java object has
  an identity that HotSpot must keep wherever it cannot prove that nothing sees
  it.
- **Immutable slots as constants** ([issue
  91](0091-nothing-uses-that-a-slot-is-immutable.md)): there is no global
  state, so a module's imports and classes depend on its factory's arguments
  alone and can be literals in optimized code.
- **A closed world that is proved, not assumed** ([issue
  92](0092-research-directions-for-the-jit.md)): a program handed no mirrors
  and no way to load modules cannot change its classes. No system is known that
  optimizes on such a proof. The issue names its bounds and expects its gain
  ahead of time and in images, and little over speculation in a warm JIT.
- **An image that carries profiles and machine code** ([issue
  92](0092-research-directions-for-the-jit.md)), so that a program starts warm.
- **The known optimizations** ([issue
  90](0090-five-families-of-jit-techniques-beyond-the-stages.md)): loops, a
  better register allocator, allocation in step with the collector. HotSpot has
  them, so they close the distance and do not pass it.

Two things stand against the goal, and the design has to answer both:

- **Memory.** Every field takes eight bytes where a Java `int` takes four and a
  compressed reference four, so the same data fill more cache lines, which no
  better machine code repairs. [Issue
  76](0076-whether-pointer-compression-pays-is-unmeasured.md) asks it of
  pointers; fields of a narrower form are asked nowhere.
- **Checks.** Type guards, overflow checks and the tagging of numbers have to
  leave hot loops, not only become cheap.

### What decides it

- the steady state of every program of "Against Java and CPython", by its
  protocol on a quiet machine, and programs larger than these sixteen: a goal
  met on benchmarks alone is not met;
- for each program, an account of where its time goes against the machine code
  HotSpot makes of its Java counterpart: instructions, cache misses,
  allocation;
- that no program's meaning, liveness or debugging is given up for it.

The design is made once the work already planned is built: standing optimized
frames, the placement of machine code, fast ordinary blocks with escape
analysis, and the stages left of road step 9. The account of the time then shows
what really separates the two.

### Where

- [ROADMAP.md](../ROADMAP.md), "The goal", "After step 9: passing Java"
- [execution.md](../design/execution.md), "The optimizing JIT", "Against Java
  and CPython"
- [memory.md](../design/memory.md)
