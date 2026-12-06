---
title: "Research directions for the JIT are options, none designed or measured"
kind: research
areas: [jit, image]
priority: P3
status: open
opened: 2026-11-10
origin: "Noted with the user on 2026-11-10 as options, none decided"
related: [90, 91, 240]
---

### The direction

**Research directions for the JIT, options** (noted with the user on
2026-11-10 as options, none decided; each to be designed and measured
before it is taken up). Four rest on Newspeak's own semantics, where
other VMs would have to speculate:

### Options and prior art

- **Specializing optimized code to the values of a module's immutable
  slots**: every import and class reference a literal, one copy shared
  by every instance made with the same arguments ([issue 91](0091-nothing-uses-that-a-slot-is-immutable.md), point 3).
- **Capabilities as a proof of a closed world.** Only a holder of a
  mirror can edit or reflect on a class, and a mirror is a
  capability; a module never handed one cannot change its classes.
  For such modules class-hierarchy assumptions, static resolution of
  sends and even ahead-of-time compilation need no invalidation.
  Optimization grounded in capability safety appears to be unexplored;
  Smalltalk and JavaScript cannot offer it. Three things bound it:
  - **It holds per program, not per module.** A mirror reflects on
    every object its holder reaches, so a module handed none can still
    have its classes changed by one that holds a mirror. What proves
    the closed world is a platform handed to the program at its start
    without the mirrors facet, a fact of the run checked once --
    unlike GraalVM Native Image's closed world, an assumption of the
    build with configuration files for reflection.
  - **Changing code is not the only way code arrives.** A program that
    loads modules through the manifest (`at:`) adds classes and
    applications, which breaks whole-hierarchy assumptions without a
    mirror; the closed world needs that capability withheld too, or
    the loading invalidates as an install does.
  - **The host stays outside the program.** The debugger patches
    breakpoints, evaluates and writes variables, and hot swap would
    change code, none of it through the platform object; the
    invalidation that exists (`CopyDependencies`,
    `jit::free_for_patch`) stays for these, so that a program runs
    under the debugger as it runs without one.
  Withholding the mirror removes more than edits: no bulk forward
  (`become:`), whose precautions end every frame's optimized code
  today, and no reflective read of slots and frames, so escape
  analysis assumes no observer but the debugger; and an image of a
  closed world may leave out what nothing reaches. The gain over the
  JIT's speculation with dependencies is small; it is large for
  ahead-of-time compilation and for images saved warm, which have no
  way back.
- **Value objects passed without a box.** A value object (§3.1.1) is
  deeply immutable and has no observable identity, so it may be
  passed across calls in registers (the scalarized calling convention
  of Java's Valhalla), duplicated freely, and inlined into the fields
  of its holder (Wimmer and Mössenböck, "Automatic Feedback-Directed
  Object Inlining in the Java HotSpot VM", VEE 2007, never in
  production for lack of immutability). CD lives on small vector
  objects ([issue 240](0240-cd-runs-20-6-times-behind-java.md)).
- **An image that carries profiles and optimized code**, so that a
  program starts warm: HHVM's Jump-Start (Ottoni and Liu, CGO 2021)
  shares profiles across a server fleet and Java's Leyden works
  towards it; the invalidation per application already says when such
  code no longer holds. [image-format.md](../design/image-format.md).
And from recent research, rarely in production:
- **Deoptless** (Flückiger, Ječmen, Krynski and Vitek, PLDI 2022): a
  failed assumption continues in a continuation compiled for the case
  that failed, not in baseline code, sparing the round trip of a trap
  and a recompilation.
- **Contextual dispatch** (Flückiger et al., OOPSLA 2020, the Ř VM):
  several versions of a body chosen by the calling context --
  argument types and constants -- the generalization of customizing
  by the receiver.
- **Equality saturation in the mid-end**: Cranelift's acyclic
  e-graphs (2023) apply rewrite rules without an order to get wrong;
  the tag, untag and range rules of stage 5 could be stated that way.
- **Learned heuristics**: inlining limits chosen by a model trained on
  the corpus and the benchmarks (LLVM's MLGO, Trofin et al., 2021)
  instead of Strongtalk's fixed limits.
- **Copy-and-patch templates** (Xu and Kjolstad, OOPSLA 2021; CPython
  3.13's JIT): baseline templates stitched from code LLVM compiled
  ahead of time instead of written by hand.
- **Intel APX**: 32 general-purpose registers on coming x64 processors,
  which the macro assembler's roles and the linear scan could use.

### Where

- [execution.md](../design/execution.md), "Planned: the optimizing JIT"
- [image-format.md](../design/image-format.md)
- `CopyDependencies`, `jit::free_for_patch`
- Further JIT techniques: [issue 90](0090-five-families-of-jit-techniques-beyond-the-stages.md)
