# ns-next Progress

Milestone chronology: what was completed and when. **How the system is designed,
and how much of each aspect exists, is in `docs/design/` — start at its
[README](design/README.md).** This file is the schedule, not the design. What
comes next is [OPEN-WORK.md](OPEN-WORK.md)'s "Next", everything still to be
done is in [the issues](issues/README.md), and the road's order is
[ROADMAP.md](ROADMAP.md). The sections after the table record the milestones, oldest
first.

| Milestone | Status | Completed | Plan |
|---|---|---|---|
| M1 — Frontend | Complete | 2026-09-01 | [frontend](superpowers/plans/2026-09-01-2308-ns-next-frontend.md) |
| M1 — Runtime | Complete | 2026-09-04 | [runtime](superpowers/plans/2026-09-04-1351-ns-next-runtime.md) |
| M2 — Bytecode + VM | Complete | 2026-09-05 | [bytecode-vm](superpowers/plans/2026-09-04-2353-ns-next-bytecode-vm.md) |
| M3 — Nested classes + source-free images | Complete | 2026-09-07 | [nesting/mixins/source-free-images](superpowers/plans/2026-09-06-1720-ns-next-nesting-mixins-source-free-images.md) |
| Artifact inspection and the stateless binary, finishing M3's image work | Complete | 2026-09-08 | [artifact-inspection-and-stateless-binary](superpowers/plans/2026-09-08-0044-ns-next-artifact-inspection-and-stateless-binary.md) |
| M4 — Representation: arena, checked roots, stack activations, a moving collector | Complete | 2026-09-20 | [heap-seam](superpowers/plans/2026-09-08-2034-ns-next-heap-seam.md), [object-and-frame-arena](superpowers/plans/2026-09-09-1952-ns-next-object-and-frame-arena.md), [activation-stack](superpowers/plans/2026-09-10-2145-ns-next-activation-stack.md), [retire-tree-walker](superpowers/plans/2026-09-11-1848-ns-next-retire-tree-walker.md), [clean-up-with-one-engine](superpowers/plans/2026-09-11-2315-ns-next-clean-up-with-one-engine.md), [reference-lowering](superpowers/plans/2026-09-12-1157-ns-next-reference-lowering.md), [tag-named-identity-hashes](superpowers/plans/2026-09-12-1604-ns-next-tag-named-identity-hashes.md), [trampoline](superpowers/plans/2026-09-12-1619-ns-next-trampoline.md), [no-reentry](superpowers/plans/2026-09-13-0149-ns-next-no-reentry.md), [checked-roots-2b](superpowers/plans/2026-09-13-1748-ns-next-checked-roots-2b.md), [lifetime-brand-2c](superpowers/plans/2026-09-13-2348-ns-next-lifetime-brand-2c.md), [spec-conformant-lookup](superpowers/plans/2026-09-15-0108-ns-next-spec-conformant-lookup.md), [primitive-method-entries-3a](superpowers/plans/2026-09-15-2345-ns-next-primitive-method-entries-3a.md), [inline-caches-3b](superpowers/plans/2026-09-16-0950-ns-next-inline-caches-3b.md), [flat-metaclasses-factory-and-cache-refinements](superpowers/plans/2026-09-18-0211-ns-next-flat-metaclasses-factory-and-cache-refinements.md), [goldens](superpowers/plans/2026-09-18-1355-ns-next-goldens.md), [dispatch-id-place-3c](superpowers/plans/2026-09-18-2215-ns-next-dispatch-id-place-3c.md), [specification-gaps](superpowers/plans/2026-09-19-0300-ns-next-specification-gaps.md), [remove-assign](superpowers/plans/2026-09-19-2125-ns-next-remove-assign.md), [closure-conversion](superpowers/plans/2026-09-19-2344-ns-next-closure-conversion.md), [moving-collector](superpowers/plans/2026-09-20-1746-ns-next-moving-collector.md) |
| The core library in Newspeak: leaf inlining, the core library over a VM mirror, `Top`, `Value` and the value semantics, mixin application, the value conditions, the predefined classes as accessors on `Object`, `True` and `False`, `UndefinedObject`, double-quoted strings, the reserved words, the platform and its transcript and namespace as values, `Behavior`, `Class` and `Metaclass`, exceptions | Complete | 2026-09-25 | [leaf-inlining](superpowers/plans/2026-09-21-2107-ns-next-leaf-inlining.md), [kernel-over-vm-mirror](superpowers/plans/2026-09-22-0107-ns-next-kernel-over-vm-mirror.md), [value-and-top](superpowers/plans/2026-09-22-2112-ns-next-value-and-top.md), [mixin-application](superpowers/plans/2026-09-23-0936-ns-next-mixin-application.md), [value-conditions](superpowers/plans/2026-09-23-2252-ns-next-value-conditions.md), [object-class-accessors](superpowers/plans/2026-09-24-2058-ns-next-object-class-accessors.md), [boolean-quick-methods](superpowers/plans/2026-09-24-2320-ns-next-boolean-quick-methods.md), [class-behavior-metaclass](superpowers/plans/2026-09-25-1331-ns-next-class-behavior-metaclass.md), [exceptions](superpowers/plans/2026-09-25-2244-ns-next-exceptions.md) |
| Editor support: the language server and the JetBrains plugin | Complete | 2026-09-26 | [editor-support-language-server](superpowers/plans/2026-09-26-0030-editor-support-language-server.md), [editor-support-jetbrains-plugin](superpowers/plans/2026-09-26-0031-editor-support-jetbrains-plugin.md) |
| The platform and collections modules, the transcript, the test harness, the unreserved words as names, the specification's grammar and compile-time errors, `main:args:`'s arguments, simultaneous slots, the loop over locals | Complete | 2026-09-28 | [platform-module](superpowers/plans/2026-09-26-1950-ns-next-platform-module.md), [collections-module](superpowers/plans/2026-09-28-0102-ns-next-collections-module.md), [simultaneous-slots](superpowers/plans/2026-09-28-1152-ns-next-simultaneous-slots.md), [loop-over-locals](superpowers/plans/2026-09-28-1808-ns-next-loop-over-locals.md), [decision-sink](superpowers/plans/2026-09-28-2106-ns-next-decision-sink.md) (tried and halted) |
| Road step 1 — the memory layer | Complete | 2026-09-29 | [memory-layer](superpowers/plans/2026-09-29-0327-ns-next-memory-layer.md) |
| Road step 2, first plan — large integers | Complete | 2026-09-29 | [large-integers](superpowers/plans/2026-09-29-0911-ns-next-large-integers.md) |
| One artifact, packaged before `main:args:`; the root rule a resolve error | Complete | 2026-09-30 | [packaged-artifact](superpowers/plans/2026-09-29-2341-ns-next-packaged-artifact.md) |
| Before road step 2's second plan — the Are We Fast Yet benchmarks, stages 1 to 3, and the baseline over all sixteen programs | Complete | 2026-10-02 | [are-we-fast-yet-stage-1](superpowers/plans/2026-09-30-1353-ns-next-are-we-fast-yet-stage-1.md), [are-we-fast-yet-stage-2](superpowers/plans/2026-09-30-2156-ns-next-are-we-fast-yet-stage-2.md), [are-we-fast-yet-stage-3](superpowers/plans/2026-10-01-1855-ns-next-are-we-fast-yet-stage-3.md) |
| Road step 2, second plan — the eight-byte value | Complete | 2026-10-02 | [eight-byte-value](superpowers/plans/2026-10-02-1310-ns-next-eight-byte-value.md) |
| After road step 2 — the compact instruction encoding | Complete | 2026-10-02 | [compact-instruction-encoding](superpowers/plans/2026-10-02-1910-ns-next-compact-instruction-encoding.md) |
| Road step 3a — the object representation | Complete | 2026-10-03 | [object-representation](superpowers/plans/2026-10-03-1338-ns-next-object-representation.md) |
| Road step 3b — the object space | Complete | 2026-10-03 | [object-space](superpowers/plans/2026-10-03-1934-ns-next-object-space.md) |
| Editor support: code folding, the structure view with breadcrumbs and sticky lines, and the fault-tolerant editor parse | Complete | 2026-10-04 | [editor-folding](superpowers/plans/2026-10-03-2341-editor-folding.md), [editor-structure-view](superpowers/plans/2026-10-04-0134-editor-structure-view.md) |
| One binary for looking at Newspeak without running it: `ns-next-analyzer`, the crate `ns-tooling`, one test suite | Complete | 2026-10-04 | [ns-analyzer](superpowers/plans/2026-10-04-1406-ns-analyzer.md) |
| Road step 4 — generations | Complete | 2026-10-04 | [generations](superpowers/plans/2026-10-04-2030-ns-next-generations.md) |
| The project file `newspeak.json`, its schema and scripts, and running projects from the JetBrains plugin | Complete | 2026-10-05 | [project-file-schema](superpowers/plans/2026-10-05-0013-ns-next-project-file-schema.md) |
| Running a module from the play button beside its `main:args:` in the JetBrains plugin | Complete | 2026-10-05 | [module-play-button](superpowers/plans/2026-10-05-1225-module-play-button.md) |
| The kernel completed to Primordial Soup's core API, in six sub-projects | In progress | 2026-10-10 | [kernel-aligning](superpowers/plans/2026-10-06-0311-ns-next-kernel-aligning.md), [kernel-foundations](superpowers/plans/2026-10-06-2036-ns-next-kernel-foundations.md) (the first two of six) |
| `///` line comments | Complete | 2026-10-11 | [line-comments](superpowers/plans/2026-10-11-1750-ns-next-line-comments.md) |
| The lossless AST and the formatter: `ns-next-analyzer fmt`, Reformat Code, the repository formatted | Complete | 2026-10-12 | [ns-next-formatter](superpowers/plans/2026-10-12-0112-ns-next-formatter.md) |
| Editing in the JetBrains plugin: Reformat Code reaching the server, one-line methods, the formatter's indentation and width, Enter, a message bundle | Complete | 2026-10-12 | — |
| Shipped names in the image: every object the binary owns named by its declaration, under a rule of what may be named where, and the shipped world's fingerprint in the header | Complete | 2026-10-13 | [shipped-names-in-the-image](superpowers/plans/2026-10-12-2224-shipped-names-in-the-image.md) |
| `class` and `Object`'s class accessors protected | Complete | 2026-10-13 | [protected-class](superpowers/plans/2026-10-13-1158-protected-class.md) |
| The platform's modules: no class of theirs handed out, the transcript and the clock modules of their own under `core-library/platform/`, the factories keeping only the kernel classes they use, `build` in every factory, every root `= Value` | Complete | 2026-10-13 | — |
| Editor support: hints for initializing a local in its declaration and for a read-only local, with their quick fixes and "Apply all hints in this file" | Complete | 2026-10-14 | [editor-hints](superpowers/plans/2026-10-14-1204-ns-next-editor-hints.md) |
| The gates: the suite's longest loops split into parallel trials, the round trips, the two-entry cache, the hints' oracle and the benchmark programs in nextest profiles of their own, the benchmarks out of the goldens, one table of which gate runs when, run as `cargo xtask gates <group>` | Complete | 2026-10-14 | — |
| The boot: the shipped modules' compiled code embedded in the binary, and four of the six built on their first demand | Complete | 2026-10-15 | [precompiled-shipped-code](superpowers/plans/2026-10-14-2207-precompiled-shipped-code.md), [shipped-modules-on-first-demand](superpowers/plans/2026-10-15-0900-shipped-modules-on-first-demand.md) |
| The front end's cost: a corpus benchmark of the syntax crate, the comment attachment on demand, mimalloc in both binaries | Complete | 2026-10-17 | [attach-on-demand](superpowers/plans/2026-10-17-1049-attach-on-demand.md) |
| Road step 5a — mirrors that read | Complete | 2026-10-18 | [mirrors-that-read](superpowers/plans/2026-10-17-2355-mirrors-that-read.md) |
| Road step 5b1 — the VM's half of live editing: one id for every version of a mixin, `become:` as an eager bulk forward, recorded guards | Complete | 2026-10-18 | [become-and-recorded-guards](superpowers/plans/2026-10-18-1236-become-and-recorded-guards.md) |
| Road step 5b2a — MirrorBuilder and atomic installation: a `ClassDeclarationBuilder` over source, run-time compilation from the module's current text, an atomic install that migrates instances by their fields' level and name | Complete | 2026-10-18 | [mirror-builder-and-atomic-install](superpowers/plans/2026-10-18-2138-mirror-builder-and-atomic-install.md) |
| Road step 5b2b — edited programs in images: every declaration's own text, an edited program written to an image through the ids with the code an older version runs, source in every image unless stripped, a loaded program editable | Complete | 2026-10-19 | [edited-programs-in-images](superpowers/plans/2026-10-19-1702-edited-programs-in-images.md) |
| Road step 5b2c — reclaiming ids: the weak application cache and the ids' reuse rules, enforced by a full collection; nested declarations by id; a serial per nested-class creation | Complete | 2026-10-20 | [reclaiming-ids](superpowers/plans/2026-10-20-1318-reclaiming-ids.md) |
| Road step 6 — inline allocation in the interpreter: a bump cursor in the reservation, one comparison before the cold `allocate_block`, precomputed headers, a code-id cache per body, arrays without a `Vec`, and `new` of a class that runs no code as a bump | Complete | 2026-10-22 | [inline-allocation](superpowers/plans/2026-10-22-0008-inline-allocation.md) |
| Java counterparts of the Are We Fast Yet benchmarks, verified in the `benchmarks` gate; `--warm-up` and `--measure` in both harnesses | Complete | 2026-10-22 | [java-benchmarks](superpowers/plans/2026-10-22-1522-java-benchmarks.md) |
| After road step 6 — `new` as compiled code: a synthesized factory body, three initializer bodies per mixin with the clause messages lowered inline, a level reached through a mirror an ordinary class of its mixin, a declaration without a body the mixin application it writes, and a nested-class accessor's hit one field load | Complete | 2026-10-23 | [compiled-new](superpowers/plans/2026-10-22-2051-compiled-new.md) |
| Road step 7b — resuming an activation from its frame: suspended frames and a side table, the lazy resume, unwinding and the sender walks through suspended frames, a sixth stress mode, the decoder refusing a continuable frame | Complete | 2026-10-24 | [resuming-frames](superpowers/plans/2026-10-24-0140-resuming-frames.md) |
| Road step 7a — frames as words in one reservation: the code an id, the kind a copyable view, the continuation a side-table row, every activation a frame of tagged words with a fixed header in one `ns-memory` reservation, the reservation a net beneath the depth limit; the measuring protocol varying the block layout inside `vm::run` | Complete | 2026-10-24 | [frames-as-words](superpowers/plans/2026-10-24-1147-frames-as-words.md) |
| Road step 7a′ — overlapping register windows: a send's arguments in contiguous slots read in place, its own callee laid on its slots, the header 13 words in every build and out of the register numbering, the leftover analysis that lets neither a push nor a pop write a scratch register, stated construct limits, the codegen gate | Complete | 2026-10-26 | [register-windows](superpowers/plans/2026-10-24-2054-register-windows.md), [leftover-analysis](superpowers/plans/2026-10-25-1248-leftover-analysis.md) (superseded from its Task 1 on), [leftover-bitsets](superpowers/plans/2026-10-25-1635-leftover-bitsets.md) |
| Four clippy lints: every lint exception states its reason, every unsafe block its safety, and every narrowing cast outside tests the bound that makes it exact | Complete | 2026-10-26 | [clippy-lints](superpowers/plans/2026-10-26-1227-clippy-lints.md) |
| Road step 7c — the deoptimization contract and the protocol between interpreted and compiled frames, written into `execution.md` for road steps 8 and 9 to build to | Complete | 2026-10-27 | — |
| The handler search as a leaf: `activationNextHandler:` walks the frames and reifies only the `on:do:` activation it answers | Complete | 2026-10-27 | [handler-search-leaf](superpowers/plans/2026-10-27-0126-handler-search-leaf.md) |
| Between road steps 7 and 8 — real Newspeak bodies for `whileTrue:`, `whileFalse:` and `Array>>do:`, and a loop in the reference lowering | Complete | 2026-10-27 | [loop-bodies](superpowers/plans/2026-10-27-1529-loop-bodies.md) |
| Road step 8 (M5) — a baseline JIT: its foundation, stages 1 and 2 -- the doubly mapped code zone and the entry into machine code, `ns-assembler` and its x64 encoder, the macro assembler and the stubs, the baseline compiler's one exhaustive `match` with templates for moves, literals, jumps and `SmallInteger` arithmetic, two stress modes; stage 3, sends and the caches in machine code; the entry into machine code at its cost; stage 4, closures, non-local return, allocation and the write barrier in machine code, and the reclamation of everything that grows; stage 5, on-stack replacement at an interpreted backward jump, the return into machine code after a poll's safepoint, one compare at a compiled push for the depth and a safepoint request, the compile time counted (`--jit-statistics`), and the depth count measured in `rbp` and left in its machine word; a register cache measured before it was built and left to road step 9; stage 6, the AArch64 encoder, the JIT on AArch64 Linux and Apple, its suite under QEMU, and the gate groups `linux` and `aarch64` | Complete | 2026-11-04 | [baseline-jit-foundation](superpowers/plans/2026-10-27-2047-baseline-jit-foundation.md), [jit-sends](superpowers/plans/2026-10-28-1928-jit-sends.md), [jit-entry-cost](superpowers/plans/2026-10-29-2030-jit-entry-cost.md), [jit-closures](superpowers/plans/2026-10-30-0103-jit-closures.md), [jit-osr](superpowers/plans/2026-11-02-2051-jit-osr.md), [jit-aarch64](superpowers/plans/2026-11-03-2047-jit-aarch64.md) |
| A one-line method in the JetBrains plugin folded as Java's one-liners: brackets and their spaces in the folds, the server's method fold containing them | Complete | 2026-11-01 | — |
| Doc comments: a block of `///` lines coloured and rendered in place as Markdown, a hover with a declaration's signature and doc comment, Java-style tags (`@param`, `@answers`, `@signals`, `@see`, `@factory`, `{@summary}`) as sections with the server's warnings, and the whole core library documented with them | Complete | 2026-11-01 | [doc-comment-tags](superpowers/plans/2026-11-01-1608-doc-comment-tags.md) |
| Identity and equality documented: the contract of `==`, `=`, `hash` and `identityHash` at `Object`, what a value's identity is, and every class's own | Complete | 2026-11-01 | — |
| `Float nan`, `Float infinity` and `Float negativeInfinity`, and why a NaN equals a NaN written out with the options weighed | Complete | 2026-11-01 | — |
| Road step 9 (M6) — an optimizing JIT: designed in ten stages; stage 1, the foundation without speculation -- the budget baseline code spends, the snapshot, the SSA graph, linear scan between interrupt points with every value written back before each, the code through the baseline's templates, installed beside baseline code at a safepoint, abandonment, the stress modes `OPTIMIZE_EARLY` and `FORCE_DEOPTS`; stage 2, speculation -- copies per receiver and entered application, the dispatching entry, own slots at fixed offsets, guards and traps, versions and the refusal for good, the invalidation of stale copies, the stress mode `DISCARD_OPTIMIZED`; stage 3, inlining -- the snapshot tree and the plan, type-cases, callees always inlined, inlined scopes at the interpreter's positions, blocks with their home and their elimination, the exit that writes the scopes, the recompilee walk, the way back in at a poll, the copies' dependencies | In progress | 2026-11-06 (stage 1), 2026-11-07 (stage 2), 2026-11-09 (stage 3) | [optimizing-jit-foundation](superpowers/plans/2026-11-05-1026-optimizing-jit-foundation.md), [optimizing-jit-speculation](superpowers/plans/2026-11-06-1151-optimizing-jit-speculation.md), [optimizing-jit-inlining](superpowers/plans/2026-11-07-1457-optimizing-jit-inlining.md) |
| Python counterparts of the Are We Fast Yet benchmarks, the three ports aligned on the SOM class library, Python in the `benchmarks` gate and the gate image, and ns-next measured against Java and CPython as the baseline | Complete | 2026-11-10 | — |
| The debugger: designed in seventeen decisions and six stages; stage 1, the debugging API at the safepoint -- a remote that pauses the program from another thread wherever it runs, the poll words as atomics and the request word as a set of bits, one arming lock per interpreter, the commands served while running, the stop that deoptimizes an optimized poll, the stack and values read at it, continue and terminate, the stress mode `PAUSE_DEBUGGER`; stage 2, the metadata -- selector spans in the syntax tree, both lowerers collecting statement starts, sends and variables over a block's whole lexical chain, a declaration's level compiled again and paired by its code, the weak per-body cache, frames named and placed with named variables, the oracle over every golden and shipped body; stage 3, breakpoints and stepping -- slots patched in place with their originals beside them, line breakpoints pending until their module is built and set again at an install, the machine code a patch frees and the fast path it switches off, step over, into and out by one-shot breakpoints and a held request, the step filters, a step whose frame leaves otherwise going on as a step into, the value of the last call, named by its call, run to cursor, method breakpoints, exception breakpoints and `halt`, the stress modes `PATCH_STATEMENTS` and `STEP_DEBUGGER`; stage 4, the debugger in the IDE -- `ns-next run` and `load` with `--debug` behind a token and `--debug-connect`, the DAP agent in `ns-cli` over the remote's two halves, hit counts counted by the VM, a module's text by revision, the language server's breakable lines, the agent's writes through a writer thread of each connection's, every write and frame bounded, and the plugin's DAP client, `XDebugProcess`, which trusts only the process it started, by its PID and a one-time secret, and line, method and exception breakpoints; then four bugs the user met in the IDE fixed -- Debug at the play button, an instance's fields named by their slots, a step out of a block leaving the send that took it, a step passing over the factory and going on in the program's next host run; then the header stops and the core library in the IDE; then the returned value named by its call and the step filters chosen per project; stage 5, evaluation and what rests on it -- an expression compiled as a block standing at a stopped frame's program counter and pushed above it, its depth reserve and its abort, setting a variable and the refusal of one a block may have copied, conditions and logpoints decided where the hit is counted, restart frame and force return through the one unwinder, smart step into, marks, the memory view and the shipped frames folded, in the VM, the DAP agent and the plugin, and `ns-next mcp`, through which an agent debugs a program | In progress | 2026-11-11 (stage 1), 2026-11-12 (stage 2), 2026-11-13 (stage 3), 2026-11-14 (stage 4), 2026-11-15 (the IDE fixes, the header stops, the returned value's name), 2026-11-17 (stage 5) | [debugger-stage-1](superpowers/plans/2026-11-10-2318-debugger-stage-1.md), [debugger-stage-2](superpowers/plans/2026-11-12-0030-debugger-stage-2.md), [debugger-stage-3](superpowers/plans/2026-11-12-2359-debugger-stage-3.md), [debugger-stage-4](superpowers/plans/2026-11-14-1235-debugger-stage-4.md), [debugger-header-stops](superpowers/plans/2026-11-15-1326-debugger-header-stops.md), [debugger-stage-5](superpowers/plans/2026-11-16-2110-debugger-stage-5.md) |
| Rust 1.100.0 and edition 2024 -- the toolchain, the edition and resolver 3, the migration on every target, the formatting in style edition 2024, let chains and the APIs 1.99 and 1.100 added, the leaf dispatcher kept free of heavy leaves under LLVM 23 | Complete | 2026-11-16 | [toolchain-and-edition](superpowers/plans/2026-11-16-0025-toolchain-and-edition.md) |

| The developer tool: designed in thirty-five decisions and four stages; stage 1, tracing -- typed events with their reasons in seven categories (`ns_runtime::trace_events`), delivered to a sink the host installs, `ns-next run --trace` and `--trace-filter`, one line each on standard error, the tools' one name grammar in `ns-runtime` (`tool_names`), `debug_start`'s `trace`; stage 2, printing code -- listings in the trace's queue of every body's bytecode when its mixin is made, every install's machine code annotated by the macro assembler on request, its bytes unchanged, and every optimizing compile's inlining plan with its outcome, `ns-next run --print-bytecode`, `--print-code`, `--print-inlining` and `--print-filter`, machine code decoded by `iced-x86` and `yaxpeax-arm` in `ns-cli`, a stopped frame's code through `Command::FrameCode`, `nsNext/frameCode` and `debug_code`; stage 3, the IDE -- bodies numbered and described with their source positions, `ns-next run --trace-file`'s typed JSON lines, the analyzer's `newspeak/methodNames` and `newspeak/moduleIdentity`, and in the plugin the "Developer Tool" tab, watched methods, the "Newspeak JIT" tool window (Methods, Events, Code, Inlining), gutter state icons, inlay hints at the sends, code editor tabs linked to the source and Show Frame Code; then what the user met in the IDE -- closable run tabs that drop their data, the Code tab shown at once, its chooser's labels whole, its scroll with the editor in both directions on request, the frame's line coloured as the execution point, and a restored line breakpoint that keeps its properties; then what a run keeps -- its machine-code listings and plans as places in the trace file, read back when a view shows one, and a rerun replacing its configuration's ended, unpinned tab under the same executor, as the Run window does | Partial (stages 1 to 3 of 4) | 2026-11-21 | [developer-tool-stage-1-tracing](superpowers/plans/2026-11-18-2153-developer-tool-stage-1-tracing.md), [developer-tool-stage-2-printing-code](superpowers/plans/2026-11-20-1634-developer-tool-stage-2-printing-code.md), [developer-tool-stage-3-the-ide](superpowers/plans/2026-11-21-0145-developer-tool-stage-3-the-ide.md) |
| The MCP server's sessions and trace tools -- numbered sessions served concurrently, each by a worker thread a pause, a stop, a cancellation and the server's end reach during a wait; a traced session's `--trace-file` written into a file the server owns in the user's own directory, claimed by a held lock, and indexed as it grows; the `trace:` line and four bounded tools, `debug_trace`, `debug_trace_method`, `debug_trace_listing` and `debug_trace_events`, every cut answer ending in its exact next call, and `debug_code`, `debug_stack` and `debug_variables` paged alike; a class's three initializer bodies named apart; every body the compiler synthesizes described; and a closed standard output ending the run with status 1 | Complete | 2026-11-22 | [mcp-trace](superpowers/plans/2026-11-22-0310-mcp-trace.md) |
| The JIT tool window's filters and grouping -- the Methods tab filtered by name as the Events tab is, both in a search field with a clear button; both tabs grouped by nothing, the method or the class; the Events tab's categories in a popup | Complete | 2026-11-22 | -- |
| The specification's foundation and syntax -- ns-next specified in a book of its own under `docs/spec/`, Markdown rendered by mdBook, each rule named and listing the tests that name it, checked and built at every commit by `cargo xtask spec`; the language's lexical structure and grammar written, five syntax decisions adopted as rules, the appendix of the differences from Bracha; the complete install's decisions recorded before it | Complete | 2026-11-23 | [specification-foundation-and-syntax](superpowers/plans/2026-11-23-0137-specification-foundation-and-syntax.md) |
| The specification's semantics -- the language's semantics and the run-time semantics as abstract operations written into `docs/spec/`, their rules named by the goldens and tests; every deviation of the design documents decided with the user and carried into the book as an adopted rule or a gap; an asynchronous send and a pattern literal that run signal their gap | Complete | 2026-11-24 | [specification-semantics](superpowers/plans/2026-11-24-0200-specification-semantics.md) |
| The specification's bytecode -- every instruction on a page of its own, the register effects, the wire encoding and the eight-byte form, both normative, and the rules the image decoder checks on a body, written into `docs/spec/bytecode.md`, four tables held to the code by tests; the decoder refuses a statement map leaving its body | Complete | 2026-11-24 | [specification-bytecode](superpowers/plans/2026-11-24-1601-specification-bytecode.md) |
| The repository ready to publish -- the seven reference papers under their publishers' copyrights no longer carried but downloaded by `cargo xtask references`, each held to its SHA-256; the Newspeak corpus in `THIRD-PARTY-NOTICES.md`; the acknowledgements in the README | Complete | 2026-11-24 | -- |
| The commit gate on GitHub Actions -- `.github/workflows/tests.yml` on Linux x64, Windows x64 and macOS on Apple silicon, at every push to `master` and every pull request, a step a check (`cargo xtask gates <group> --only <step>`), every step run past a failure, the suite in the nextest profile `ci`, the cargo build and the shipped code cached; the defects the three platforms found fixed: an editor's file and a trace's matched across links and Windows short names, a temporary breakpoint removed before the run goes on, the gate's test list read without colour, the list of unreached tests held to the tests that ran on Windows alone, and tests that assumed Windows' pages, paths, socket buffers or tab panes | Complete | 2026-11-25 | -- |
| The stress modes on GitHub Actions -- `.github/workflows/stress.yml` on Linux x64 and macOS on Apple silicon, nightly when `master` changed and by hand: a job for each stress mode and the run without the JIT (`cargo xtask gates stress --only "stress <mode>"`, one run alone on every thread, past a failure), then `run-corpus` under its mode, restoring the commit gate's cargo build and never saving its own | Complete | 2026-11-25 | -- |
| An implicit-receiver send of one keyword, `x: e`, writes the innermost mutable local `x` as `x:: e` does and answers `e`, as the canonical compiler's local write does, a parameter and an immutable local passed by (`resolver/local_writes.rs`, which makes each such send the assignment it is before anything compiles the module; the spec's `semantics.send.local-setter`, and the appendix's difference from §6.3.2); the language server colours its keyword as the local and the hints count it as a write; `Som.ns` sends `self hash: key` where its local `hash` would take the write | Complete | 2026-11-25 | -- |
| The rest of Primordial Soup's core API, by a second inventory of every public selector: `Closure`'s `repeat`, `whileTrue`, `whileFalse`, `cull:cull:`, `cull:cull:cull:` and `valueWithArguments:`, a mirror row whose step activates the block with an Array's elements, and `True`'s and `False`'s `asString` | Complete | 2026-11-26 | -- |
| The unary `whileTrue` and `whileFalse` and `repeat` on a block literal inlined by both lowerings as `whileTrue:` is (`control_flow::recognize`, `lower_while`, `Body::while_loop`), `repeat` a loop without a condition, so that a `^` in its block is the method's own return, as the canonical compiler's `isInlineableLoop:` inlines them | Complete | 2026-11-26 | -- |
| The specification's image format -- the encodings, the header, the sections, the tags of fourteen spaces and the structure, the rules the decoder checks on an image, the bounds of a load and the operations *LoadImage* and *WriteImage*, all normative, written into `docs/spec/image-format.md`, the tags and the structure held to the code by tests and every refusal of the writer stated with its text; the decoder refuses a send and a method record whose argument count is not their selector's | Complete | 2026-11-26 | [specification-image-format](superpowers/plans/2026-11-26-1643-specification-image-format.md) |
| The specification's VM invariants -- 227 `vm.*` rules in eight sections after the terms they are stated in, written into `docs/spec/vm-invariants.md`, each with a `Protects:` line reaching a rule of the first four parts and named by tests, by a detector of the chapter's table or by an `Undetected:` line; `cargo xtask spec` checks them, the table of detectors against the stress gate's modes and the pointers of `CLAUDE.md`, of the documents of `docs/` and of the design documents, which point at a rule by its rule line in a code span | Complete | 2026-11-27 | [specification-vm-invariants](superpowers/plans/2026-11-27-0004-specification-vm-invariants.md) |
| The complete install, batch A of hot swap -- several builders installed as one (`installAtomically:`) through three VM-mirror leaves, prepare, evaluate a clause and commit, an install epoch and a prepared install cached without a handle; a superclass change evaluating its new clauses for every class object the program reaches, in the order of their creation stamps, and re-parenting each in place; every class object of one layout of twelve fields, so that a declaration gains or loses its body in place; nested classes added, replaced and removed, a removed one living on obsolete, freed on its own and carried by an image as an obsolete tree; renames, access changes and a module's identity changed in place; `ClassDeclarationBuilder fromSource:` declaring a module without a path (`ORIGIN_NONE`); the invalidation scoped to the entries and optimized copies naming a re-applied application, checked by the sixteenth stress mode, `VERIFY_CACHES` | Complete | 2026-11-27 | [complete-install](superpowers/plans/2026-11-27-1554-complete-install.md) |
| Values under construction -- an instance of a value class marked under construction in its header until its factory's new `CompleteInstance` clears the mark, every question whose answer depends on its state refused, a construction cut short leaving it marked for good; the mark carried by an image as object-body tag 17 and kept or cleared by an install's migration; `nil`, `true` and `false` answering `Value>>=` by identity before the walk; the equality and hash walks of `builtins/value.rs` answering exactly as `valueEquals:`, `behaviorEquals:` and `valueHashOfSlots` would, declining every node whose `=` or `hash` they do not compute themselves, held to the methods by a differential test; a value's hash defined over the first 4096 nodes of its breadth-first unfolding, in the leaf and the method alike | Complete | 2026-11-28 | [half-built-values](superpowers/plans/2026-11-28-1043-half-built-values.md) |
| The install's value check -- an install predicting every chain it re-applies, asserted against its commit in a debug build, and refusing, atomically, when an object the program reaches would pass as a value without being one, by five routes (a mutable slot, a re-parenting over a non-value slot, an `==` below `Value`, an enclosing object that is no value, a held object that loses value status), a refusal holding only for what the program reaches through a collection and a second commit | Complete | 2026-11-29 | [install-value-check](superpowers/plans/2026-11-29-0123-install-value-check.md) |
| Faster stress runs -- the runtime's test binaries on mimalloc, a stop laying out and naming each application, class and body once and no layout for an empty range, a step patching and restoring each body once, the stress mode `MOVE_OBJECTS` realigning byte objects as it forwards, a full collection reusing its reclamation buffers and rewriting no object when it slides nothing, and mimalloc taken from its own repository at v3.7.1 | Complete | 2026-11-29 | [faster-stress-runs](superpowers/plans/2026-11-29-1615-faster-stress-runs.md) |
| Faster stress runs, round 2 -- the golden harness finding its goldens in one walk and building only the trials a filter selects, vacating the caches writing only the entries that hold something, a stop's tables hashing with the identity hasher, the optimizer's liveness iterating set bits and reaching its fixed point a word at a time with its intervals found once per compile, the resolver finding duplicate names in one pass, the remembered set's and the cells' verifications at a fraction of their cost, a mixin keeping only its declaration's header, and the unreached list measured afresh | Complete | 2026-11-30 | [faster-stress-runs-2](superpowers/plans/2026-11-30-1000-faster-stress-runs-2.md) |
| The gates in the pull request's CI -- the end-of-batch gates moved from the development machine to the pull request, the suites built once per platform into a nextest archive every stress, image, cache and benchmark job runs from, the stress modes under the optimized lowering at a pull request and under both nightly on Linux, macOS and Windows, one runtime path filter, line tables only in the CI's debug builds, and the plugin's tests building the binaries as the suite does | Complete | 2026-11-30 | [ci-gates](superpowers/plans/2026-11-30-1341-ci-gates.md) |
| `Message` to Primordial Soup's protocol, from a trial run of its test suites -- `Message` immutable with the primary factory `selector:arguments:`, a String selector its Symbol, arguments in a Collection a new Array and nil `{}`, `Message selector:`; `MessageNotUnderstood receiver:message:`; a message sent with the wrong number of arguments not understood, where a leaf or a slot accessor read or dropped one at exit status 0 (`runtime.message-send`); `IndexedCollection` handed out by `platform kernel` and `platform collections`; no class over a metaclass (`semantics.class.metaclass-not-subclassed`) | Complete | 2026-12-01 | -- |
| An effect class on every row of the VM mirror, and the editor's hover evaluated checked -- each of the 278 rows pure, heap read, heap write (of what it allocates, its subject or an identity hash), control, reflective, input, output or resource, by one exhaustive match (`builtins/effect.rs`, `vm.mirror.effect-classified`); a checked evaluation, interpreted in the run loop's second instantiation, writing only what it made since its allocation marks, running a leaf by its class, drawing identity hashes from a counter of its own, moving no object, and refused with the change it would make (`interpreter/checked.rs`, `vm.activation.evaluation-checked`); the DAP agent checking an `evaluate` of the context `hover`, the plugin's value hint sending it over the expression the language server's `newspeak/expressionAt` answers | Complete | 2026-12-02 | [mirror-effect-classes](superpowers/plans/2026-12-02-0127-mirror-effect-classes.md) |
| The profile of what leaves machine code -- the trace's eighth category, `profile`, counting every leaf call, exit and refused push by kind, call site and receiver application, the miss leaf's refusals and the stub that declined told apart, through a second table of counting leaves an entry hands machine code while the category is on, the plain leaves holding nothing of it; every send the interpreter makes counted by what decided it, and every push by its body's state, in a third instantiation of the run loop entered once per host run (`vm::RunMode`: `Plain`, `Checked`, `Counting`); the sums delivered at a host run's end and at every debugger stop, as lines, trace-file records, the MCP server's `profile` and `profile-sites` lists and a method's `profile` part, and the plugin's Profile tab, `counted` send hints and "Show in Profile"; a run without it within noise of one before it, Json within about 1% on a spread across sittings and Richards within about 0.5% on a spread across layouts, each straddling zero, on leaves that are `master`'s instruction for instruction | Complete | 2026-12-03 | [exit-profile](superpowers/plans/2026-12-02-2231-exit-profile.md) |
| The profile's findings -- the guarded nested-class stub for private and `super` chains; row stubs and optimized nodes for `nil`, `true` and `false`'s `=`, `==`, a Symbol's `=`, the sizes, a String's `at:` and the `SmallInteger` bit operations, `\` and `abs`; the initializer cell, polymorphic up to four records and megamorphic beyond, a record walking the irregular levels it read and verifying the clauses; each String, Symbol, `LargeInteger` and boxed `Float` literal made once in the literal table; blocks with temporaries inlined and split at their fallback paths; the supertype display inline in the application id table's rows; the cage, every region machine code reads at a fixed offset of one aligned reservation at a random base; on-stack replacement into the normal optimized copy at a loop's head; and an inlined block's temporaries dead outside the stretches each body records, its inlined lifetimes, which the collector's pre-pass nils and the decoder holds every image's reads to -- CD 8.1 times, DeltaBlue 3.6 times and Richards 3.1 times faster, -48.6% on the geometric mean of the Are We Fast Yet programs, nothing slower | Complete | 2026-12-06 | [profile-findings](superpowers/plans/2026-12-03-1000-profile-findings.md) |
| The open work as issue files -- 408 issue files under `docs/issues/`, each an item of the former open-work list or, issues 404 to 408, one the design documents left open beside it, checked and indexed by `cargo xtask issues`; the road in `docs/ROADMAP.md`; the design documents' planned sections moved into their issues, a design decided with the user but not built staying in its document and naming its issue, each mechanism naming its issues in an `Open:` paragraph; the skills that file, work on and close an issue | Complete | 2026-12-06 | [open-work-as-issue-files](superpowers/plans/2026-12-06-1830-open-work-as-issue-files.md) |
| The allocating row stubs -- `Array new:` of a size from 0 to 253 and `String`'s `,` of a result of at most 253 words allocated in eden by row stubs, `Array new:` an optimized node too, a builtin class's accessor its class's machine word, a full eden an exit and no trap, and a decline of `Array new:` recorded at its site -- Storage 66.6%, Havlak 13.4%, DeltaBlue 12.9% and CD 6.3% faster | Complete | 2026-12-07 | [allocating-row-stubs](superpowers/plans/2026-12-07-0900-allocating-row-stubs.md) |
| Copies across a reclamation, and a trap's repeat per copy -- a full collection keeping every application a live optimized copy relied on once the copy's key lives without it, so that a nested class's application, made per enclosing object, keeps its id and the copies that tested it; a trap counted as a repeat only where its own copy trapped before -- Havlak 8.8% faster | Complete | 2026-12-07 | — |
| Unboxed floats, road step 9's fifth stage -- every optimized value tagged or a raw `Float64`, a float operation's `Float`, a constant and a phi whose every input is one unboxed and a loop's entry checked once; `Float64` values in float registers between interrupt points and across them in the frame's raw area below its return address, each keeping its tagged word as its shadow in its frame words; the host's float registers saved at the entry into machine code; every NaN the canonical NaN -- Mandelbrot 74.6%, NBody 51.3% and CD 23.2% faster, the geometric mean 8.82% faster | Complete | 2026-12-10 | [unboxed-floats](superpowers/plans/2026-12-07-2322-unboxed-floats.md) |
| The formal model's first batch, the lexer -- a Lean 4 project, `formal-model/`, of Lean's core, Batteries and Plausible; the book's lexical structure as a declarative segmentation proved deterministic, and a lexer proved to compute its one solution, every theorem on the standard axioms only; every lexer diagnostic naming its rule; `ns-syntax`'s lexer and the plugin's held to the proved one over every source, fixtures and every text a run generates by `cargo xtask gates lean` and a CI job; four departures of the Rust and Kotlin lexers from the book found, three fixed in the lexers, and `#||`, a symbol in both lexers that the book refused, decided with the user for Bracha's `binSel`, so that the book now reads `#||` as a symbol | Complete | 2026-12-10 | [lean-lexer](superpowers/plans/2026-12-09-0858-lean-lexer.md) |
| The formal model's second batch, the grammar -- the book's grammar over the model's tokens as a declarative relation with side conditions, the book's PEG with labeled failures as data, and its interpreter, the reference parser, proved sound and strongly complete for the relation, the grammar unambiguous, the labels changing no derivation, its refusals sound, and the lexer composed with it, 13,669 constants of the model, 6,824 of them theorems, on the standard axioms only; `ns-syntax` reading the decided grammar -- types by the canonical type grammar, the class header's two readings, structured pattern literals, vertical bars as Bracha's, a `||` selector, the dialect the language id selects -- every parser diagnostic naming its rule; `dump-syntax` and the grammar's differential run over every source, fixtures, long inputs and generated programs proved to read back as themselves; the book's grammar blocks generated from the model, each premise's predicate proved to read the same declaratively and as the PEG; a superclass clause's message without `<-:` decided with the user | Complete | 2026-12-14 | [lean-grammar](superpowers/plans/2026-12-11-1608-lean-grammar.md) |
## Notes

**Milestone renumbering (2026-09-06).** Language completeness was pulled ahead of
the performance work, so M3 became nested classes and source-free images, inline
caches and the GC became M4, and the JIT tiers became M5–M6. Plans written before
that date use the old numbering.

## M1 — Frontend (2026-09-01)

`ns-syntax`: hand-written lexer, recursive-descent and Pratt parser, and AST for
the official Newspeak3 textual syntax, plus the `parse` and `parse-corpus` commands.
Validated against the vendored corpus at 210 of 211 files; the last one
parses since "The syntax is the specification's grammar" (2026-09-27).

## M1 — Runtime (2026-09-04)

`ns-runtime`: name resolver implementing Newspeak's real lexical, `outer` and
`super` scoping; the object model; the three access-control-aware dispatch
algorithms; a tree-walking interpreter with reified heap-reachable activations;
class instantiation; a small Rust-native core library; and `ns-next run`.
57 commits.

## M2 — Bytecode + VM (2026-09-05)

A register-based bytecode compiler and VM, with the M1 tree-walker kept
permanently as `--engine=tree-walk` — a byte-for-byte differential oracle over
stdout, stderr and exit status. Adds baseline control-flow inlining, each
occurrence guarded at run time with a fallback to a real virtual send;
a `disasm` command; and the first image format, exposed as `snapshot` and `load`.
Carries the statement→program-counter safepoint table and a reserved inert inline-cache slot
per send from the start, so Milestone 4 needs no bytecode format break.

A whole-branch review before the merge found two engine divergences the per-task
reviews had missed — a local's register aliased as an expression's value, and a
bare `super` panicking the compiler where the tree-walker raises a Newspeak
error. Both were fixed on the branch.

## M3 — Nested classes + source-free images (2026-09-07)

Replaces the Milestone 1 class model with the three-layer model §6 requires — a
shared mixin per declaration, an application cached per (mixin, superclass
application), and a class object per enclosing instance — and makes the image
format source-free: a symbol table and a mixin table replace the embedded source
text and the re-parse on load. Class sides become metaclass behaviour, the
superclass clause is evaluated, and each inheritance level's initializer runs in
its own activation.

Adds the `run-corpus` gate over `corpus/runnable.toml`: real corpus modules run
end to end under both engines and checked against recorded output — **ran 6,
failed 0, skipped 205**, with `parse-corpus` unchanged at **210/0/1/0**. Adds
`ns-next bench`: on a release build, over a 50,000-iteration loop, bytecode
median ~19.6 ms against tree-walk ~37.4 ms — not a pure dispatch comparison,
since the compiler inlines `whileTrue:`, but the bytecode number is Milestone 4's
before-figure.

Six silent defects were found by review that the green suite never showed; four
of them were identically wrong under both engines, where the differential harness
is structurally blind.

## Artifact inspection and the stateless binary (2026-09-08)

Plan: [artifact-inspection-and-stateless-binary](superpowers/plans/2026-09-08-0044-ns-next-artifact-inspection-and-stateless-binary.md).

Finishes the deployment-artifact half of M3's image-format work rather than
opening a milestone of its own. `ns-next build` compiles a module into a
stateless binary — code and structure, no instance state — which `load` starts
by instantiating against its own loading platform and sending the entry the
artifact recorded. `load` now also refuses trailing bytes after an artifact's
last section, closing the confusion vector two artifact shapes sharing one
format would otherwise open.

An artifact is also readable as text, which it was not before. `disasm` accepts
one in place of a `.ns` file, decoding rather than compiling — the path a
deployed binary needs, since it ships no source. An `inspect` command prints the
file: header flags, section offsets, the symbol table, the code table with
every body attributed to the declaration that owns it, and the mixin table.
`--full` prints everything, in the sense `javap -v` does — mixin rows expanded
and every body disassembled — and for an image it walks the object graph record
by record rather than rebuilding it, so a viewer never bootstraps an
interpreter. The graph section's five wire-tag families moved into
`image/opcodes.rs` first, under the same assigned-once rule as the instruction
tags, so that third reader cannot disagree with the loader about what a byte
means.

Gates: `build` then `load` reproduces `run --engine=bytecode`'s stdout,
stderr and exit status byte for byte over every fixture; `build` and
`snapshot` agree on their shared sections' bytes; `run-corpus`'s six entries
now also run a third way, built and loaded — **ran 6, failed 0, skipped
205**, with `parse-corpus` unchanged at **210/0/1/0**; and mutation and
truncation tests cover the new header flag, the entry field, and the
trailing-byte check.

## M4 — The heap seam (2026-09-09)

Plan: [ns-next-heap-seam](superpowers/plans/2026-09-08-2034-ns-next-heap-seam.md).

The first piece of M4's representation change, done ahead of the arena
itself: every read and write of an `Object` or a `Frame` across the workspace
now goes through one `Heap` (`crates/ns-runtime/src/heap.rs`), replacing the
193 call sites (109 under `src`, 84 in the integration tests) that used to
reach `Rc<RefCell<_>>` directly. `ObjectReference` and `FrameReference` became opaque
newtypes with a `pub(crate)` inner field: the crate boundary was
compiler-enforced (`ns-cli` and the integration-test crates under
`crates/ns-runtime/tests/` could not reach it at all), while containment
inside `ns-runtime`'s own `src/` was the grep gate this migration ran
throughout, since `pub(crate)` is visible from every module in the crate.
The arena below closed that half too, by moving the handles into `heap.rs`
with a private field. Each handle also gained a hand-written, non-recursive
`Debug` that prints identity only.

It did not come free. Migrating `interpreter/eval.rs` turned
`dispatch_lexical_send`'s single borrow yielding both the receiver and the
current class into two separate accessor calls, and at roughly 250,000
lexical sends per benchmark run that measured as a real 13% regression —
`bench_loop.ns` from 20.07 ms to 22.77 ms. A batched accessor
(`receiver_and_current_class`) recovered it in full. The companion result —
the identical extra-borrow shape in `dispatch::walk`'s per-inheritance-level
lookup cost nothing measurable — is what turned the incident into a lesson
rather than a scare: the cost is executions per run, not borrows being
expensive. See [execution.md](design/execution.md)'s measurements section.

Confirmed by measurement, not assumption: three fresh release-build runs of
`bench_loop.ns` after the full migration gave bytecode medians of 19.71,
19.59 and 19.72 ms, against the pre-plan session baseline of 19.91 ms (min
19.80, max 20.07) — within noise, so the seam costs nothing once the one
regression it introduced was found and fixed.

## M4 — The object and frame arena (2026-09-09)

Plan: [ns-next-object-and-frame-arena](superpowers/plans/2026-09-09-1952-ns-next-object-and-frame-arena.md).

`Rc<RefCell<_>>` is gone. One `Heap` owns `objects: Vec<Object>` and
`frames: Vec<Frame>`; an `ObjectReference`, a `FrameReference` and the `ClassReference` alias are
32-bit indices into them, declared in `crates/ns-runtime/src/heap.rs` with a
**private** field — so the compiler, not a grep gate, refuses every read of a
handle from anywhere else. The grep gate `CLAUDE.md` used to carry is removed.
`ObjectReference`, `FrameReference` and `Value` are now `Copy`. Converted in two steps —
activations first, then objects — so that each landed against a green suite and
a measurable benchmark rather than as one unreviewable change.

The seam paid for itself exactly as designed: **no call site outside `heap.rs`
and `types.rs` changed**, for the frame conversion or the object one.

What it deleted rather than moved:

- `types.rs`'s ~176-line iterative-teardown section — `Dying`, the four `push_*`
  helpers, `drain_object_data`, `drain_frame`, `take_object_data`,
  `run_teardown`, and `impl Drop` for both `Object` and `Frame`. An arena entry
  holds indices, so there is no reference chain to unwind.
  `mixin.rs`'s `impl Drop for MixinApplication` remains, and is now the only
  hand-written iterative `Drop` in the crate — not the only recursive graph:
  `Mixin`'s `nested`/`class_side` links still drop recursively, bounded by
  `image/mixins.rs`'s `MAX_MIXIN_DEPTH` rather than by iteration.
- `bootstrap_self_referential_object`'s `Rc::new_uninit`/`Rc::from_raw`
  construction, then the crate's only `unsafe`. An arena knows a slot's index
  before it fills the slot, so an object can name itself in safe Rust.
  `grep -rn "unsafe" crates/ns-runtime/src/heap.rs` is empty, and since 2c
  the whole crate forbids `unsafe` code.

What it added: a `debug_assertions`-only origin guard. Each `Heap` carries an id,
each handle records the id of the heap that minted it, and all 46 accessor sites
assert the two match. This exists because reading a handle through the wrong heap
is the one new failure mode the arena introduces and it is *silent* — an index
from another heap is in range and names a different, perfectly valid object. In a
release build neither the field nor the check exists, so a handle is exactly its
32-bit index. The same reasoning retired a proof `interpreter/nested.rs` had been
relying on: `cache_slot` used `0` as the sentinel for a non-object receiver,
justified by "0 is an address no live `Rc` has", and under the arena index 0 is
the first object allocated. It now returns `Option<(ObjectReference, usize)>`, so the case
cannot be expressed rather than being commented differently.

Measured before and after in one sitting, on a release build, alternating three
runs of each binary — the "before" built from this branch's merge-base in a
throwaway worktree, because a figure carried across sessions measures the
machine's load rather than the code:

| | bytecode medians | tree-walk medians |
|---|---|---|
| Before | 19.38, 19.54, 19.60 ms | 37.04, 37.50, 37.13 ms |
| After | 16.45, 16.82, 16.53 ms | 36.78, 37.23, 37.12 ms |

**About 15% off the bytecode engine**, with the two groups not overlapping. What
moved is the `Rc` box, its reference-count traffic, and the `RefCell` borrow on
every register read and write. What did **not** move is the rest of the
activation cost — `arguments` and `temporaries` were still a `Vec` allocation
apiece per activation, which the activation stack took next. The tree-walker was
unchanged within noise, as expected.

Until the moving collector (2026-09-20) nothing reclaimed a slot, so Windows
peak working set over `bench_loop.ns` went
from 4.6 MB to 25.4 MB for one tree-walk run, and from 4.6 MB to 340.7 MB for
`bench`'s twenty-two entry sends. Retention is proportional to every activation
ever created, not to what is live. The tree-walk maximum in the same ten timed
runs also went from ~38 ms to ~117 ms, which the arena's `Vec` doubling would
explain — an inference from the shape of the growth curve rather than a measured
cause, and one the next step contradicted for this benchmark (below). The
conditions the peak figures were taken under are in [memory.md](design/memory.md),
"The interim cost, and the one question still open"; the tree-walk figures,
retired with the engine, are recorded only here.

## M4 — The activation stack (2026-09-10)

Plan: [ns-next-activation-stack](superpowers/plans/2026-09-10-2145-ns-next-activation-stack.md).

Step 1a of M4. Every Newspeak activation runs on one activation stack the `Heap`
owns — `ActivationStack` in `crates/ns-runtime/src/heap.rs`, one contiguous
`Vec<Value>` of registers and one `Vec<StackEntry>` — addressed by a new handle,
`ActivationReference`, which is 4 bytes in a release build. A `Frame` exists only when
a block is created: `Heap::reify` builds one *married* to its stack entry, so a
block reads its method's variables through the live stack slot, and
`Heap::pop_activation` *divorces* it when the activation returns, copying the
registers out, because ns-next's blocks read those variables by reference. The
frame arena holds `FrameSlot`s — a `Frame` plus the entry it is married to,
private to `heap.rs`. The four sites that build an activation (`invoke_method`,
`invoke_closure`, `run_initializer_level`, `run_clause_body`) push and pop under
both engines, and `Interpreter::send` and `instantiate` debug-assert that they
leave the stack balanced. Every function that means *the running activation*
takes an `ActivationReference`; closures, frames and image records take only a
`FrameReference`, so storing a stack handle is a compile error. Accessors are
`activation_*` for a live activation and `frame_*` for a reified frame. The
design is in [execution.md](design/execution.md), "Activations".

What it deleted rather than moved:

- The `sender` parameter of `Interpreter::send`, `invoke_method`,
  `invoke_closure`, `builtins::dispatch_native`, `builtins::call_block` and the
  `builtins/` modules. The design had it retyped to an `ActivationReference`; it was
  removed instead, because its only use was to fill `Frame.sender`, and once a
  live activation's sender is the entry below it, nothing read it.
- `FrameReference`'s `receiver_and_current_class`, `local`, `set_local`,
  `frame_slot_base` and `frame_is_method`, replaced by their `activation_*`
  counterparts, and `mark_uncontinuable`, whose job is now part of
  `pop_activation`'s divorce; `receiver` and `grow_temps` became
  `frame_receiver` and `frame_grow_temporaries`. Outside tests, `Heap::allocate_frame`
  has two callers left, `reify` and the image decoder.
- An arena entry and two register vectors per activation. An activation that
  nothing captures allocates nothing once the stack has grown to the program's
  depth, and leaves nothing behind when it returns.

Two observable changes, both identical under both engines:

1. A frame whose activation has returned has no sender — Smalltalk's rule, and
   Cog's and Primordial Soup's — so a snapshot no longer carries its closures'
   callers.
2. A block created during initialization whose `^` runs after initialization has
   finished raises `cannotReturn`, as `newspeak-spec.pdf` §7.2 requires,
   instead of escaping as "internal: non-local return escaped the entry send". A
   `^` into an initializer that is still running still escapes.

`tests-fixtures/closure_variables.ns` landed ahead of the change as its guard —
blocks sharing, and outliving, their method's variables, under both engines —
and `bench_send.ns` and `bench_block.ns` after it. 604 tests pass, with one
ignored; `parse-corpus` stays at **210/0/1/0** and `run-corpus` at
**6/0/205**.

Measured before and after in one sitting on a release build, the "before" built
from the branch's merge-base — the arena — in a throwaway worktree: three rounds
of `ns-next bench` over five sources, alternating the two binaries within each
round. Rows one and two of the send decomposition are scratch sources that
differ from `bench_send.ns` by one statement each. Medians in ms, rounds 1–3:

| Source | Bytecode, before | Bytecode, after | Tree-walk, before | Tree-walk, after |
|---|---|---|---|---|
| `bench_loop.ns` | 16.27, 16.50, 16.43 | 16.07, 16.22, 16.57 | 37.83, 37.12, 38.29 | 31.85, 32.24, 32.53 |
| `bench_send.ns` | 23.49, 23.46, 23.58 | 20.68, 20.51, 20.51 | 40.64, 40.96, 41.14 | 37.41, 37.51, 37.49 |
| `bench_block.ns` | 38.83, 38.99, 39.16 | 38.46, 40.84, 39.24 | 75.16, 74.81, 75.74 | 75.32, 74.98, 74.74 |
| send row one | 16.16, 16.18, 16.24 | 15.97, 15.98, 16.26 | 34.85, 35.52, 34.63 | 31.87, 32.14, 32.14 |
| send row two | 19.18, 20.07, 19.28 | 17.84, 17.83, 17.90 | 37.00, 37.24, 38.29 | 33.64, 34.02, 33.67 |

**A user-method send under the bytecode engine fell from ~146 ns to ~91 ns,
about 38%** (`bench_send.ns` minus row one, per iteration, from the middle
medians), and what it costs beyond a native send from ~62 ns to ~37 ns.
`bench_send.ns` itself went from 23.5 ms to 20.5 ms. **The tree-walker's
`bench_loop.ns` fell about 15%**, from 37.8 ms to 32.2 ms, because it does not
inline `whileTrue:` and each iteration's two block activations are now pushes
rather than arena entries. The table with ns per iteration, the re-taken
decomposition and one caveat it turned up — under the arena, row two's method
had no temporaries and so skipped an allocation row three paid — are in
[execution.md](design/execution.md), "What the activation stack moved".

Peak working set, Windows 11, release build, read through
`psapi!GetProcessMemoryInfo` on the still-open process handle:

| Command | Before | After |
|---|---|---|
| `run --engine=bytecode`, `bench_loop.ns` | 4.6 MB | 4.6 MB |
| `run --engine=tree-walk`, `bench_loop.ns` | 25.4 MB | 4.6 MB |
| `bench --iterations 10`, `bench_loop.ns` | 340.7 MB | 4.6 MB |
| `bench --iterations 10`, `bench_send.ns` | 324.9 MB | 4.6 MB |
| `bench --iterations 10`, `bench_block.ns` | 966.9 MB | 446.0 MB |

The tree-walk and `bench` figures fell all the way to the 4.6 MB baseline, as the
design predicted: an activation nothing reified leaves nothing behind.
`bench_block.ns` still grows, as expected — every iteration reifies one frame
and allocates one closure, and nothing reclaims an arena slot — but by less than
half as much, since the block's own activation no longer takes an arena entry.

What did **not** move: the bytecode engine's `bench_loop.ns`, whose inlined
loop builds no activation; `bench_block.ns`'s time under either engine — the
stack took the block's own activation out of the arena, and what offsets that
saving was attributed later ("M4 — The trampoline"); and three costs the design
assigned to later steps — the argument vector `collect` built for every send
and recursion on the Rust stack with no depth limit, both taken by the
trampoline, and the `HashMap` lookup per invocation that found a compiled body,
taken by the inline caches. And the tree-walker's ~112 ms maximum on `bench_loop.ns`, which
the arena's `Vec` doubling was thought to explain, survived under a binary that
retains nothing for that benchmark — 4.6 MB across all twenty-two entry sends —
so that explanation does not hold for it; its cause was never found. What the
bytecode maxima do and do not show is in [memory.md](design/memory.md), "The
interim cost, and the one question still open".

## M4 — Retiring the tree-walker (2026-09-11)

Plan: [ns-next-retire-tree-walker](superpowers/plans/2026-09-11-1848-ns-next-retire-tree-walker.md).

Step A of the three inserted ahead of 1b. The bytecode VM is the only engine;
why the tree-walker went, and what protects behaviour until the reference
lowering exists, is in [execution.md](design/execution.md), "One engine".

**What was harvested first.** Loading a module now compiles and installs its
code (`load_module`; a second load adds to the first's), which moved every
runtime test that never installed an engine — and so had run under the
tree-walker by default — onto the VM. Exactly four tests failed, all four as
predicted and none a VM divergence: two image tests that deliberately built
tree-walker closures, one `vm.rs` test asserting the tree-walker was the
default, and `instantiate.rs`'s two-module test, which needed the second load's
code added rather than replacing the first's. Tests whose point is a
control-flow native now also pass blocks through variables, which the compiler
does not inline, so the native path stays covered. Helpers that took a
`bytecode: bool` ran the VM for both halves from then on; their agreement had
been established before, when each half ran its own engine.

Then `differential.rs`'s inline cases became thirteen golden outcomes in
`crates/ns-cli/tests/program_outcomes.rs` — exit status, stdout and stderr,
captured from both engines, which agreed on every one — and
`run_fixtures.rs` now also pins each fixture's empty stderr. **No divergence
was found anywhere in the harvest.** A review probe on the pre-deletion code,
with the tree-walker switched on explicitly, found that a `super`-prefixed
superclass clause answers a class object under both engines: the test doc that
claimed it was an error was wrong, and was corrected.

**What was deleted.**

- From the CLI: `--engine`, the tree-walk line of `bench`, and
  `crates/ns-cli/tests/differential.rs`. `run-corpus` runs each row from
  source and as a built binary.
- From the image format: the frame record's program-counter-kind byte, so the minimum frame
  record is 18 bytes rather than 19. `PROGRAM_COUNTER_KIND_*` retired its two numbers,
  which stay pinned. A one-frame record in the old layout is refused
  (`crates/ns-runtime/tests/image.rs`,
  `a_frame_record_in_the_old_layout_is_refused`); in a multi-frame image the
  misaligned stream is very likely, but not provably, refused.
- From the runtime: `Engine`, `set_engine`, `EngineUnavailable`,
  `decoded_from_image`, the AST evaluator, the tree-walk halves of the three
  body-execution hooks, `ClosureBody`, `PcKind`, `run_own_slots` and
  `run_own_init_exprs`, and `Heap::activation_is_method`. The `Interpreter`
  holds one code table. `crates/ns-runtime/tests/interpreter.rs`'s tests,
  which built their classes by hand, now load real modules, and 18
  `_under_bytecode` duplicates in `nested_classes.rs` folded into the tests
  they duplicated.
- The resolver's bindings map from every run-time signature: `send(receiver,
  selector, arguments)`, `instantiate(class, arguments)`,
  `invoke_closure(interpreter, closure, arguments)`,
  `run_code(interpreter, activation, code)`. `ClosureData`,
  `CompiledModule` and `LoadedImage` no longer carry one.

**What replaced the differential** was recorded answers: every fixture
against its `.expected` stdout and an empty stderr, the golden outcomes, and
`run-corpus` — `CLAUDE.md`'s "Program outcomes are pinned, not re-derived".
Step C's reference lowering became the differential oracle; see "M4 — The
reference lowering" below.

Measured before and after in one sitting on a release build, the "before" built
from the branch's merge-base in a throwaway worktree: three rounds of
`ns-next bench` over the three fixtures, alternating the two binaries within
each round. Bytecode medians in ms, rounds 1–3:

| Source | Before | After |
|---|---|---|
| `bench_loop.ns` | 16.58, 16.53, 16.43 | 16.57, 16.38, 16.51 |
| `bench_send.ns` | 20.75, 20.68, 20.83 | 20.67, 20.48, 20.44 |
| `bench_block.ns` | 39.40, 39.91, 39.04 | 37.65, 37.61, 38.48 |

Nothing got slower. `bench_loop.ns` did not move and `bench_send.ns` moved
about 1%, at the edge of noise. `bench_block.ns`, which creates and invokes a
block every iteration, got about 4% faster: a closure no longer carries a
bindings `Rc` or a body enum, and an `Object` shrank from 64 to 56 bytes in a
release build (80 in a debug one, from 88) — an inference from what was
removed, not a profile. The smaller `Object` and the one-byte-shorter frame
record also lower the image decoder's worst-case amplification, from ~17.8x to
~16.9x in a release build and from ~22.2x to ~21.3x in a debug one
([memory.md](design/memory.md)).

583 tests pass, with one ignored; `parse-corpus` stays at **210/0/1/0** and
`run-corpus` at **6/0/205**. Step B cleared what the retirement left.

## M4 — Cleaning up with one engine (2026-09-12)

Plan: [ns-next-clean-up-with-one-engine](superpowers/plans/2026-09-11-2315-ns-next-clean-up-with-one-engine.md).

Step B of the three inserted ahead of 1b: behaviour-preserving cleanup now that
no code serves a second engine, three measured hot-path changes, and one design
change. No `.expected` fixture, golden outcome, `corpus/runnable.toml` row or
snapshot changed.

**Two decisions**, settled with the user on 2026-09-11 and grounded in
`prior-art/`:

1. **Compiled code lives on the declaration it belongs to** — a method's on its
   `MixinMethod`, an initializer's and a superclass clause's on the `Mixin` —
   instead of in the interpreter's `HashMap`s keyed by `Rc` address. Every
   system in `prior-art/` keeps a method's code on the method: Primordial Soup's
   `Method::bytecode()`, SOMns's `SInvokable.invokable`, Squeak's
   `CompiledMethod` in the method dictionary. It removed a hashed lookup from
   every user-method send and every initializing level of an instantiation,
   the collector hazard of a table keyed by `Rc` address, and the possibility
   of a method with no compiled body. This one is a design change, made with
   its documents ([compiler.md](design/compiler.md), "Compiled code").
2. **A native is bound as an enumerated primitive, not a function pointer** —
   decided here, built with the inline caches. Native dispatch keeps its
   `match selector.as_str()` until then; a lookup that reaches a native will
   bind a Rust enum naming the operation, a native inline-cache entry will
   carry it, and the JIT can emit it inline, where a function pointer could
   only be called — the ceiling a Rust callback imposes. That is Cog's and
   Primordial Soup's model: a method's primitive number indexes the
   interpreter's primitive table and Cog's `primitiveGeneratorTable`, whose
   generators (`genPrimitiveAdd`) emit machine code, and
   `genSpecialSelectorArithmetic` emits SmallInteger arithmetic inline at the
   send site. So B pre-interned only the symbols the runtime names in its own
   code. Recorded in [dispatch.md](design/dispatch.md), "Inline
   caches", and [core-library.md](design/core-library.md).

**What changed**, in the plan's order:

1. **Tests pin exact output.** Each fixture's stdout is compared byte for byte,
   not after `trim_end()`; the retirement's leftover `_under_bytecode` names,
   dead code and one-caller helpers are gone, and the malformed-integer test
   pins its error's selector again.
2. **`interpreter/` without the tree-walker's leftovers.** `eval.rs` is split
   by what it held into `sends.rs` (lexical and super sends), `locals.rs`
   (local and outer-local access) and `literals.rs` (the errors a deferred
   literal raises); `invoke_closure` is an `Interpreter` method.
3. **Builtin classes by index.** A `Vec` indexed by `BuiltinClass`
   replaces a hashed map; measured faster on all three benchmarks.
4. **The runtime's own symbols interned once**, as `Symbol` constants seeded
   into the interner, instead of an intern at every call site; measured
   unchanged, since no benchmark reaches those sites in its timed send.
5. **A closure behind an `Rc`.** `ObjectData::Closure` holds an
   `Rc<ClosureData>`, and its parameter names are shared with the instruction
   that made it, so invoking a block bumps a reference count instead of
   copying the closure; `bench_block.ns` about 17% faster. Two encoders that
   could never fail, `encode_closure_record` and `encode_frame`, lost their
   `Result`. `Object` stayed 56 bytes in a release build (80 in a debug one),
   so the image decoder's amplification figures stand.
6. **Compiled code on the declaration** (decision 1). Decoding an image
   attaches each body a mixin-table row names, and `image::decode::verify_mixins`
   refuses a declaration whose body is missing or the wrong shape before
   anything is built on the code. Its review found a panic reachable from a
   crafted artifact: `disasm --initializer` on an artifact whose root row names
   no initializer now refuses with an error, pinned by a CLI test.
7. **Handles by value.** Every function taking an `ObjectReference`, `ClassReference`,
   `FrameReference` or `ActivationReference` takes it by value — 143 sites — and
   `clippy::trivially_copy_pass_by_ref`, sized by a new `clippy.toml` to see
   the debug-build `ActivationReference` and `pub` functions too, keeps it so. Four
   `Option<&_>` parameters remain by reference, outside the lint's reach
   (`dispatch.rs`, `decode.rs`, `encode.rs` ×2).
8. **One module per CLI command.** `ns-cli/src/main.rs` keeps the argument
   parser; each command is a module under `commands/`, shared loading is
   `source.rs`, and the entry send is `entry.rs`, whose `instantiate_root`
   replaces three copies of the same instantiation.
9. **Comments state decisions, not history.** A sweep over `ns-runtime`,
   `ns-cli` and `Cargo.toml` took 127 lines that narrated milestones, reviews
   or what code used to do down to 8 deliberate keeps (two error strings a
   program observes, a
   retired tag's name and its pins, a citation, a Newspeak slot name, and one
   "used to" meaning "used in order to"). `Cargo.toml`'s release-profile
   comment now gives LTO's real reason: `ns-cli` calls into two other crates.

**What was deleted:** `interpreter/eval.rs`, `raise_return_pub`,
`Interpreter::new` (and `Default`), `CompiledModule`, `method_key`,
`compile_module`, `compile_initializer`, `install_code`, `build_module`, and
three tests whose property is now structural — two image tests of a method
without a body and `bytecode.rs`'s test of the `Rc`-address key.

Measured against `master` in one sitting on a release build, the "before"
built from the branch's merge-base in a throwaway worktree: three rounds of
`ns-next bench` over the three fixtures, alternating the two binaries within
each round. Bytecode medians in ms, rounds 1–3:

| Source | Before | After |
|---|---|---|
| `bench_loop.ns` | 16.08, 16.17, 16.12 | 15.31, 15.32, 15.49 |
| `bench_send.ns` | 20.55, 20.28, 19.95 | 18.65, 19.06, 19.15 |
| `bench_block.ns` | 37.38, 38.29, 38.68 | 29.94, 29.74, 30.02 |

On every source the after-group lies entirely below the before-group:
`bench_loop.ns` about 5% faster, `bench_send.ns` about 6%, **`bench_block.ns`
about 22%**, from ~38.3 ms to ~29.9 ms. Each hot-path change was also measured
on its own against its parent commit, in its own sitting (middle medians,
`bench_loop.ns` / `bench_send.ns` / `bench_block.ns`, in ms):

- Builtin classes by index: 16.59 / 20.70 / 38.93 → 16.04 / 19.90 / 37.44 —
  3–4% faster on all three.
- Symbols interned once: 15.95 / 20.16 / 37.46 → 16.03 / 20.07 / 37.71 —
  nothing moved.
- A closure behind an `Rc`: 16.06 / 19.96 / 37.47 → 15.71 / 19.89 / 31.26 —
  `bench_block.ns` about 17% faster, `bench_loop.ns` about 2%.
- Compiled code on the declaration: 15.86 / 19.81 / 31.26 → 16.14 / 19.56 /
  30.59 — `bench_send.ns` and `bench_block.ns` 1–2% faster; `bench_loop.ns`'s
  first three rounds did not separate the groups, and three extra rounds put
  the after-binary lower each time, not slower.
- Handles by value: 15.58 / 18.75 / 29.67 → 15.41 / 19.13 / 29.93 —
  `bench_loop.ns` about 1% faster, the groups just failing to overlap;
  `bench_send.ns` and `bench_block.ns` did not move (three extra
  `bench_send.ns` rounds narrowed its gap to 0.17 ms, inside the
  before-group's own spread).

The per-change figures come from different sittings and are not compared with
each other; [execution.md](design/execution.md), "What step B moved", has
them with what each change removed.

**Byte identity.** The two binaries of that sitting build and snapshot every
fixture to identical bytes: `compared 44 artifacts, 0 differing`. The closure
change and the code-on-declaration change, which alter what the encoder and
decoder read, were each checked the same way against their parent commit, with
the same result.

581 tests pass, with one ignored; `parse-corpus` stays at **210/0/1/0** and
`run-corpus` at **6/0/205**.

## M4 — The reference lowering (2026-09-12)

Plan: [ns-next-reference-lowering](superpowers/plans/2026-09-12-1157-ns-next-reference-lowering.md).

Step C, the last of the three inserted ahead of 1b. The compiler has a second,
deliberately naive lowering, `compiler/reference.rs`, and every program must
behave byte for byte the same under both: the differential oracle the retired
tree-walker used to be, meant to stay, so that every later optimization — and
eventually a JIT — is checked against a baseline that does not move
([compiler.md](design/compiler.md), "The reference lowering"). The design was
written and committed before the plan.

**The harness found no divergence; the final review, probing with the
oracle, found one.** Every fixture, every golden outcome, every build/load
round trip and every `run-corpus` row produces its recorded answer under both
lowerings, and every corpus module the resolver accepts compiles under both
with the reference lowering's shape check passing; no recorded answer changed.
The whole-branch review then ran programs written to probe where the two
lowerings differ, and one answered differently: `^x := y`, with a setter `x:`
that assigns `y` through a closure built earlier, answered `y`'s new value
under the optimized lowering and the value `y` had under the reference one. The
rule decided which was right — `x := e` answers the value of `e`
([dispatch.md](design/dispatch.md), "Setter sends") — so the defect was the
optimized lowering's, and it predates this step. It skipped the copy that
protects an assignment's value from its setter send wherever the value was
consumed by the next instruction — a `^`, a slot initializer, a block's last
statement, an inlined block's result — on the reasoning that nothing runs in
between; but the setter send itself runs user code before that instruction
reads. The fix has every position state whether anything reads its value, and
skips the copy only where nothing does, so the common case keeps its cheap form:
every fixture and every corpus module that builds compiles to the same bytes as
before, and the three benchmarks moved within noise. A new golden outcome in
`program_outcomes.rs` pins seven positions under both lowerings
([compiler.md](design/compiler.md), "The value-register invariant").

**Three decisions**, settled with the user on 2026-09-12 and recorded in the
design:

1. **An independent module, not a mode of `Lowerer`.** It shares with
   `lower.rs` only what must have one definition or is purely mechanical — the
   bytecode types, `lower_literal`, `selector_of`, the parameter counting, the
   span helpers, `builtin_kind_from_name` and the two superclass-clause
   expression builders in `interpreter/nested.rs` — because whatever the two
   share, the comparison cannot check. A flag inside `Lowerer` would have
   checked only the four things the lowerings do differently (register reuse,
   inlining, the lexical-depth rewrite, `^` inside an inlined block), and every
   later optimization would have needed a "not in reference mode" guard whose
   omission silently compares the optimized lowering with itself. The price is
   that every new construct is lowered twice.
2. **The recursion-depth limit exempts exactly the activations inlining
   removes.** It counts every activation except a block activation that a
   builtin control-flow native performs for a `SendInlinable` — an ordinary
   public send only the reference lowering emits, for exactly the sends the
   optimized one inlines. So the count agrees at every point of every program,
   depth stays bounded (every recursive cycle contains a counted activation),
   the optimized lowering pays nothing beyond the counter, and the oracle
   compares even an overflow byte for byte. Counting every activation would
   trip at different depths under the two lowerings; counting only method-like
   activations would leave a recursion through blocks to a memory bound that
   does not agree. The Smalltalk lineage bounds depth by memory and Nova by a
   fixed count of contexts ([execution.md](design/execution.md), "How other
   systems bound recursion depth"); none has two lowerings that must agree, so
   the rule is ns-next's own. `SendInlinable` and the counter were built
   together in 1b, the counter being its only consumer
   ([compiler.md](design/compiler.md), "How the limit counts").
3. **Identity hashes are assigned lazily**, the first time `hash` asks, as in
   Cog/Spur (`hashBitsOf:`, which calls `newHashBitsOf:` when the bits are 0)
   and Primordial Soup (`Object_identityHash`, which sets `header_hash` when it
   is 0). A hash drawn at allocation made every allocation observable, and the
   reference lowering allocates a closure for every block the optimized one
   inlines; closure conversion and a JIT's escape analysis will add and remove
   allocations the same way ([object-model.md](design/object-model.md)).

**What changed**, in the plan's order:

1. **Lazy identity hashes** — a behaviour change of its own. An object carries
   0 until `Object>>hash` asks, through `Heap::object_ensure_identity_hash`; the
   encoder writes what is stored without assigning one, and the decoder keeps
   every value, 0 included. `hash` values change, which the specification
   leaves open and no recorded outcome pinned. A new fixture,
   `tests-fixtures/identity_hash.ns`, pins the rule — its answers (1, 2, 1,
   `false`) were derived from the rule, not recorded from a run.
   `crates/ns-runtime/tests/fixtures/golden-image.bin` was regenerated and
   differs from before in exactly one byte, checked byte by byte: the
   snapshotted instance's identity-hash field, now 0 because nothing asks for
   it.
2. **The reference lowering.** `compiler/reference.rs`, `Lowering { Optimized,
   Reference }` and `Interpreter::bootstrap_with`: an interpreter compiles
   every module it loads with the lowering it was bootstrapped with, so one
   never mixes the two, and a decoded artifact runs the code it carries.
   Nothing is inlined, every scratch register is written by exactly one
   instruction, every read of a local is a copy, and `check_shape` asserts
   that in a debug build. Eight unit tests, and
   `crates/ns-runtime/tests/reference_lowering.rs`: programs answer alike, the
   initializer's shape, and every corpus module the resolver accepts — at
   least 189 of 211, a floor that is never lowered — compiles under both.
3. **`--lowering <optimized|reference>`** on `run`, `snapshot`, `build` and
   `disasm`, defaulting to optimized. `disasm` refuses it for an artifact,
   which carries the code it was built with; `bench` keeps the optimized
   lowering, since timing the oracle means nothing. Two new `disasm` snapshots
   pin the loop and the fallback shapes under the reference lowering.
4. **The harness.** Every fixture, golden outcome and build/load round trip
   runs under both lowerings against the same recorded answer, and
   `run-corpus` runs every row four ways — from source and as a built binary,
   under each lowering — with no switch, naming the lane that disagrees. A
   review finding followed: `corpus/runnable.toml`'s header now describes the
   four lanes.
5. **The final review's fixes.** The setter-value fix above, in a commit of
   its own. `check_shape` now also asserts that a named local is read only by
   `Move` and written only by `StoreLocal` — the property that kept the
   reference lowering immune to that defect — and the reference lowering's
   ceilings on temporaries, block parameters and named locals are checked in
   every build; four more unit tests pin the shape check itself.
   `crates/ns-cli/tests/lowering.rs` checks that `build` and
   `snapshot` compile with the lowering they are given, by reading the code
   the artifact carries, since no program's output would show a dropped
   `--lowering`.

**A known regression: identity hashes of tag-named objects across a
snapshot.** Lazy hashes lose the hash of an object an image names by tag
rather than by record — a builtin class, the module's root class, the
`platform` singleton. Nothing records it, so a hash one of them was asked for
before a snapshot is replaced by a fresh one after the load. Before this step
those hashes survived only because the bootstrap allocated the same objects in
the same order every time. Fixing it needs a design decision — a new wire tag
that records those hashes, or a deterministic hash rule for tag-named
objects. The user decided on 2026-09-12 to record them
([image-format.md](design/image-format.md), "Identity hashes are preserved
verbatim"). Fixed; see "M4 — Tag-named identity hashes" below.

**What was deleted:** `Heap::alloc_placeholder_object`, whose callers now use
`allocate_object`, since every object starts at hash 0;
`Interpreter::allocate_identity_hash` (the `Heap`'s own `allocate_identity_hash` is
now private, with `object_ensure_identity_hash` its only caller outside tests); and
the discarded `Object` allocation in
`build_builtin_classes`, kept by step B only because removing it shifted every
later hash.

Measured in two sittings on a release build, each with three rounds of
`ns-next bench` over the three fixtures, alternating the two binaries within
each round, the "before" built in a throwaway worktree. Bytecode medians in ms,
rounds 1–3.

Lazy identity hashes, against their parent commit, because they touch
allocation:

| Source | Before | After |
|---|---|---|
| `bench_loop.ns` | 16.34, 15.57, 15.42 | 15.58, 15.49, 15.76 |
| `bench_send.ns` | 18.79, 19.08, 19.33 | 18.98, 18.83, 19.04 |
| `bench_block.ns` | 29.94, 29.74, 30.85 | 29.83, 30.20, 30.99 |

The whole step, against `master`:

| Source | Before | After |
|---|---|---|
| `bench_loop.ns` | 15.58, 15.29, 15.32 | 15.48, 15.68, 15.48 |
| `bench_send.ns` | 18.97, 19.03, 19.00 | 18.96, 18.87, 19.03 |
| `bench_block.ns` | 29.89, 30.61, 29.92 | 30.60, 29.95, 30.49 |

Nothing moved beyond noise in either sitting: on every source the two groups
overlap, and no "after" median is slower than its "before" by more than the
spread within either group. Three extra whole-step rounds of the two sources
whose "after" sat higher settled `bench_loop.ns` — 15.82, 15.38, 15.62 before
against 15.57, 15.55, 15.66 after, no direction — and left `bench_block.ns`'s
"after" higher in five rounds of six — 29.83, 29.95, 29.81 against 29.93,
30.15, 30.01 — by about 0.5% on the six-round medians (29.92 against
30.08 ms), inside both groups' spread (0.79 and 0.67 ms). Not attributed; no
profile was taken. The optimized lowering's output is unchanged (below), so
the timed code is the same bytecode, and the one change on its path is that
an allocation no longer draws from the counter.

**Byte identity.** Lazy identity hashes build every fixture into a stateless
binary identical to their parent commit's: `compared 23 artifacts, 0
differing` (a snapshot changes on purpose, so only binaries were compared).
The reference lowering and the CLI switch each left every `build` and
`snapshot` artifact of the optimized lowering identical to their parent
commit's: `compared 46 artifacts, 0 differing`, twice. Against `master`, all
23 stateless binaries are identical, and all 23 snapshots differ in one to
three bytes at the same length — in each, `inspect --full` shows nothing but
the identity-hash fields of objects nothing asked for their hash, now 0.

Suite running time (`cargo test --workspace`, debug build) went from 6.43 s to
9.09 s with the harness: every fixture, golden outcome and build/load pair runs
twice, and `run-corpus`'s rows four ways instead of two — more process spawns
and compiles, not a slower lowering.

609 tests pass after the final review's fixes (600 before them), with one
ignored; `parse-corpus` reports **parsed 210, failed
0, expected-fail 1, stale 0** and `run-corpus` **ran 6, failed 0, skipped
205**.

## M4 — Tag-named identity hashes (2026-09-12)

Plan: [ns-next-tag-named-identity-hashes](superpowers/plans/2026-09-12-1604-ns-next-tag-named-identity-hashes.md).

The small fix ahead of 1b, closing the regression left by step C above: a
builtin class, the module's root class and the `platform` singleton are named
by tag rather than by record, so nothing about a record carried a hash one of
them was given, and a hash asked for before a snapshot came back as a fresh
one after the load ([image-format.md](design/image-format.md), "Identity
hashes are preserved verbatim").

The graph section now closes, after its roots, with a table of exactly the
tag-named objects whose stored hash is not 0, each entry a tag from a new
family — `HASHED_BUILTIN_CLASS` / `HASHED_ROOT_CLASS` / `HASHED_PLATFORM`
(0/1/2) in `crates/ns-runtime/src/image/opcodes.rs`. `load` restores each
hash onto the object the bootstrap built, refuses a 0, a duplicate entry or
`u32::MAX` like any other malformed hash, and advances the identity-hash
counter past the larger of this table's maximum and the object table's.
`inspect` reads it as part of the graph section.
`crates/ns-runtime/tests/fixtures/golden-image.bin` grew by four bytes (1219
to 1223) — the empty table's own zero count, since none of that fixture's
tag-named objects had a hash recorded when it was built.

`a_hash_given_to_a_tag_named_object_survives_a_snapshot`
(`crates/ns-cli/tests/snapshot_load.rs`) pins the fix end to end: a module
asks a builtin class, its own class and the platform for their hash while
being instantiated, snapshots, reloads, and asks the same three questions
again. Checked against the pre-fix parent commit (`e032e95`, Task 1's own
parent) in a throwaway worktree: the task brief's literal program passed
there too, unchanged — its three hash requests happen to be the very first
the process ever makes, both while snapshotting and again after the load, so
the stale counter restarts at the same value both times and coincidentally
redraws the same three numbers, the same accident this document already
named for the pre-lazy hashes, surviving into this one minimal case even with
laziness. A fourth, unchecked slot, `selfHash = self hash`, requested last,
gives the counter an ordinary record to land on after the three tag-named
draws and turns the coincidence into a real test: with it, the test prints
`false` three times against the parent commit and `true` three times against
this fix.

617 tests pass, with one ignored; `parse-corpus` stays at **210/0/1/0** and
`run-corpus` at **6/0/205**.

## M4 — The trampoline (2026-09-12)

Plan: [ns-next-trampoline](superpowers/plans/2026-09-12-1619-ns-next-trampoline.md).

Step 1b. Sends no longer recurse on the Rust stack: one run loop, `vm::run`,
pushes, pops and resumes every activation a send makes, and the activation
stack is the only place a running computation lives, apart from three paths
that re-entered the loop from Rust until 2a — `do:`, instantiation and the
nested-class accessor. Recursion depth is an ordinary Newspeak error under two
counted bounds, the same under both lowerings
([execution.md](design/execution.md), "The trampoline"). The design was settled
and recorded in the design documents before the plan.

**Four decisions**, settled with the user on 2026-09-12:

1. **The control-flow natives are trampoline steps.** `value` and the four
   `ifTrue:` forms return the block to activate; `and:` and `or:` return it
   with a continuation that coerces its value; `whileTrue:` and `whileFalse:`
   return the condition with a continuation that activates the body or ends
   the loop. No control-flow native calls back into Newspeak, so no Rust
   re-entry happens under one lowering and not the other. `do:` stays a
   callback until it moves to Newspeak.
2. **Two bounds**, the way Lua and CPython bound depth once their calls left
   the native stack: L = 100,000 activations, counted by
   [compiler.md](design/compiler.md)'s rule, and N = 1,000 re-entries of the
   loop from Rust. The error texts, `stack overflow: recursion too deep` and
   `stack overflow: too many nested native calls`, name no number.
3. **The `SendInlinable` exemption also requires the block's
   `captured_frame` to be the sending activation's reified frame**, so a
   crafted artifact cannot use the exemption to recurse uncounted.
4. **The CLI runs every command on a thread it spawns**, with an explicit,
   measured stack — the whole command, not only the send, because the symbol
   interner is thread-local.

**What changed**, in the plan's order. The plan's first task, the profile of
`bench_block.ns`, was taken last, with the user, on a binary built from
`96e6d43` ([execution.md](design/execution.md), "What the profiles
show").

1. **`SendInlinable`**, wire tag 20, pinned in `opcode_tags.rs`. The reference
   lowering emits it for exactly the sends `control_flow::recognize` accepts,
   and the VM decides it exactly as `SendPublic`. Two reference-lowering
   `disasm` snapshots changed, in exactly the marked sends; no
   optimized-lowering snapshot changed.
2. **Deciding before running.** Every send is split into a decision —
   `Interpreter::decide_send`, `sends::decide_lexical_send` and
   `sends::decide_super_send`, answering a `Step` — and running what was
   decided. On its own, still recursive, the split measured 6–11% slower;
   answering a `Step::Value` in place recovered part of that, and the rest was
   accepted as the cost of a shape the loop was about to consume.
3. **The loop.** `vm::run` runs an activation and everything it pushes, and
   pops all of it on every path out. `Interpreter::push_step` pushes what a
   send decided; `Interpreter::reenter` is the one way Rust enters the loop; a
   stack entry carries its own code, so a return resumes its caller from the
   `program_counter` its send stored; a send's arguments go through one reusable buffer
   instead of a vector per send. `Signal::Return` is an unwind of the
   activation stack (`vm::unwind`, `Interpreter::catches_return`). The plan's
   unwind had a defect the task found: a `^` into a running initializer made it
   read a target an inner run had already popped — a panic where the parent
   commit reported the known gap. `Heap::activation_is_live` is the one
   question a popped handle may be asked, and the gap is reported as before,
   pinned under both lowerings.
4. **Blocks as steps.** `Step::Block` carried a `Continuation` — `Deliver`,
   `Truthy`, `WhileCondition` or `WhileBody` — that rode on the block's stack
   entry and was applied, through `Interpreter::resume`, when the loop popped the
   block, so a native loop's condition and body replaced each other on the
   stack. `value` and the control-flow natives answered steps;
   `invoke_closure` remained only for `do:`. A non-Boolean loop condition's
   error was raised by the loop's continuation instead of re-entering it.
   Three golden outcomes were added first and passed before the change, pinning
   the behaviour it had to keep.
5. **The two bounds.** `MAX_ACTIVATION_DEPTH` and `MAX_NATIVE_DEPTH`;
   `Interpreter::push` is the one checked push, the heap keeps the counted
   depth, `push_step` decides the exemption — through `push_continuation` for
   a native loop's next block — and `reenter` counts N. **A
   deviation:** the mark of a control-flow native's block is
   `StepArguments::ControlFlow`, not a `bool` field on `Step::Block` as the plan had
   it — the field measured 4–8% slower on every benchmark even with nothing
   reading it. `&` and `|`, which share `and:`'s and `or:`'s native, carry the
   mark too, harmlessly: nothing emits a `SendInlinable` for them. The
   superclass chain is walked iteratively (`run_initializer_levels`, with
   `run_own_initializer` per level). The CLI's thread has 32 MiB, from
   measured debug-build re-entry costs of 9,280 bytes through `do:`, 8,256
   through instantiation and 6,816 through the nested-class accessor.
   `crates/ns-runtime/tests/trampoline.rs`, eight tests over the branch, pins
   deep recursion on the stack, the unwind, the exact boundary under both
   lowerings, the crafted artifact and the continuations at the floor of a
   run; five golden outcomes pin a thousand-deep recursion, an unbounded one,
   and recursion to N through `do:`, through instantiation and through the
   nested-class accessor. Every new answer was derived from the rule, not
   recorded from a run.
6. **Caching the running activation's register base in the loop** — measured
   over six rounds, no source faster and none slower, so it was reverted by its
   keep rule and not committed ([execution.md](design/execution.md), "What the
   trampoline moved").
7. **The documents**, and a sweep of the comments that still named functions
   the branch removed or renamed.
8. **The whole-branch review's fixes.** The decoder caps how deeply a code
   table's blocks nest at the parser's own ceiling of 128
   (`DecodeError::BlockNestingTooDeep`): the exempt activations above a
   counted one are bounded by that nesting, which nothing capped in an
   artifact, and dropping a deep chain of decoded bodies overflowed the stack
   ([image-format.md](design/image-format.md), "Verification"). The run loop
   stopped deciding a native loop's exemption itself
   (`Interpreter::push_continuation`). New tests pin the iterative superclass
   walk under instantiation, the crafted artifact with a reified sender, and
   the continuations at a run's floor.

**What was deleted:** `vm::run_code` and its `collect`, `Interpreter::run_step`
and `invoke_method`, `Heap::grow_activation_temps` (every activation is pushed
with its whole register file), `builtins::block::run_while`, and
`builtins::boolean::truthy_arg` (now `truthy`). `dispatch_send`,
`dispatch_lexical_send`, `dispatch_super_send` and `does_not_understand` are
`decide_send`, `decide_lexical_send`, `decide_super_send` and
`decide_does_not_understand`.

Measured whole against `96e6d43` in one sitting on a release build, three
rounds of `ns-next bench` over the three fixtures, alternating the binaries
within each round, the "before" built in a throwaway worktree. Bytecode medians
in ms, rounds 1–3:

| Source | Before | After |
|---|---|---|
| `bench_loop.ns` | 16.96, 16.40, 16.53 | 11.23, 11.27, 11.28 |
| `bench_send.ns` | 20.48, 20.33, 20.20 | 14.13, 13.95, 13.87 |
| `bench_block.ns` | 30.77, 30.17, 31.14 | 23.66, 24.38, 23.97 |

On every source the after-group lies entirely below the before-group:
**`bench_loop.ns` about 32% faster, `bench_send.ns` about 31%, `bench_block.ns`
about 22%.** Each task on the hot path was also measured against its parent;
those tables, and what each attributes, are in
[execution.md](design/execution.md), "What the trampoline moved".

**Byte identity.** Every `build` and `snapshot` artifact of the optimized
lowering is identical between `96e6d43` and this step: `compared 46 artifacts,
0 differing`. A reference-lowering artifact differs by construction, since it
carries `SendInlinable`.

Suite running time (`cargo test --workspace`, debug build) went from 9.36 s to
12.82 s, 3.1 s of it `crates/ns-runtime/tests/trampoline.rs`, whose boundary
test runs three recursions to 100,000 counted activations under each lowering.

644 tests pass, with one ignored (617 before); `parse-corpus` stays at
**210/0/1/0** and `run-corpus` at **6/0/205**.

## M4 — No re-entry from Rust (2026-09-13)

Plan: [ns-next-no-reentry](superpowers/plans/2026-09-13-0149-ns-next-no-reentry.md).

Step 2a, the first part of the root discipline. Rust enters the run loop only
as the host, its outermost caller: `do:`, instantiation and the nested-class
accessor, the three paths that ran Newspeak code in nested runs of the loop,
became trampoline steps, so no Rust frame is live below a safepoint — the ground
2b and 2c stand on ([execution.md](design/execution.md), "No re-entry from
Rust"; [memory.md](design/memory.md), "No Rust frame is live below a
safepoint"). The design was settled and recorded in the design documents
(`d804eaf`) before the plan (`d5d08df`); the step's commits follow the plan on
`feature/root-discipline-2a`, from `fd344f5`.

**Four decisions**, settled with the user on 2026-09-13:

1. **The root discipline removes the re-entries rather than rooting them.**
   Step 2 is split into 2a, 2b (safepoint, tracing, host roots, stress mode)
   and 2c (the lifetime brand), each planned once the one before it has
   merged.
2. **`do:` becomes a continuation step now**, like `whileTrue:`; it moves to
   Newspeak only after the inline caches.
3. **N goes**, and the three goldens that ended at it end at L.
4. **`INTERPRETER_STACK_BYTES` is re-derived** from what still recurses on the
   Rust stack. The thread stays, because the symbol interner is thread-local.

**What changed**, in the plan's order:

1. **`do:` as a step.** `do:` answered its block for the first element with
   `Continuation::DoElement`, whose `DoLoop` carried the snapshot and the next
   index, and `builtins::collections::after_element` activated the block for
   each next element. **A deviation:** the plan routed `do:` through a guarded
   arm in `dispatch_native`; `collections::dispatch_array` and
   `dispatch_ordered_collection` check for `do:` themselves and answer its step,
   so `dispatch_native` keeps one arm per class. It measured no worse, and it
   keeps that match uniform. An `#[inline(never)]` on `do_step`, tried while
   chasing the shift below, helped nowhere and was dropped.
2. **The nested-class accessor as a step.** The accessor answers its clause as
   a `Step::SuperclassClause` with `Continuation::NestedClass`, and
   `nested::after_clause` builds, caches and answers the class when the clause
   returns. The new `Interpreter::abandon`, to which `vm::unwind` hands every
   continuation it pops, is `resume`'s counterpart.
3. **Instantiation as a state machine, and one host entry.**
   `decide_instantiation`, `climb_levels`, `descend_levels` and
   `advance_instantiation` behind `Continuation::Instantiate`;
   `try_factory_send` is an ordinary decision, and `Interpreter::send` and
   `instantiate` both enter the loop through `Interpreter::run_from_host`,
   which debug-checks that the loop is never entered while it runs.
   `reenter`, `invoke_closure`, `builtins::call_block`, the native-depth count,
   `MAX_NATIVE_DEPTH` and its error went. **A deviation:** the walk's last
   initializer delivers its own value, since an instance initializer always
   answers `self` under both lowerings
   (`new_answers_the_instance_its_initializers_ran_on` pins that), so it needs
   no continuation.
4. **The interpreter thread's stack**, 32 MiB → 8 MiB: four times the 2 MiB
   libtest threads on which the suite runs the deepest nesting the parser
   accepts through every stage in a debug build.
5. **The documents**, and a sweep of the comments that still named functions
   the step removed or described re-entry.
6. **The final review's fixes**, which the whole-step measurement below
   includes:
   - **Every instantiation body inline.** The plan boxed a description of
     every body that is neither a method nor a block (`Step::Body`), and the
     walk's state per body with work after it; a chain of two levels with code
     came out 15–18% slower than `d804eaf`. Each body is now a variant of its
     own — `Step::Initializer`, `Step::InitializerThen`, `Step::ClauseMessage`,
     `Step::SuperclassClause` — each smaller than `Step::Method`, because an
     `Initializer` as large as `Method` measured 4–6% slower on every source
     that instantiates nothing, with `Result<Step, Signal>` still 56 bytes.
   - **The walk's box reused.** The walk runs in a box taken from the
     interpreter's spares and handed back emptied, so an instantiation
     allocates only its instance's fields once one has run; worth 3–13% on the
     instantiation sources.
   - **The in-progress marker.** The cyclic-definition check scanned a list of
     every creation underway, which a recursion through the accessor to the
     activation limit made quadratic — it doubled the suite's time. The class's
     own cache slot now holds a marker while its clause runs, so the check is
     one read and the list, with its object handles, is gone.
   - **`Continuation`'s drop glue** is no longer called on every return
     (`vm::finish` forgets the `Deliver` it takes), about 1%.
   - **Four tests** for unwinding through clause and initializer activations,
     one that a redeclared nested class built on its inherited one is no
     cycle, and one that a finished walk leaves its box empty; `do_step` made
     private, an empty `do:` answered without a loop state, and the review's
     comment and document corrections.

**Three golden outcomes changed**, each in the task that removed its re-entry:
`do-recursion`, `instantiation-recursion` and `accessor-recursion`
(`crates/ns-cli/tests/program_outcomes.rs`) ended in `stack overflow: too many
nested native calls` and end in `stack overflow: recursion too deep`. Each of
those recursions is made only of counted activations now, so it ends at L like
any other; the limit the old text reported no longer exists. That is why each
change is right — none was recorded because the code produced it. Every other
fixture, golden and `run-corpus` row keeps its answer under both lowerings.

**Measurement findings on the way.** Every change on the hot path was measured
against its parent over the three fixtures and throwaway sources —
`bench_do.ns` and `bench_new.ns` from the start, `bench_new2.ns` and
`bench_newarg.ns` (two levels with code, and a clause message with an
argument) from the final review on
([execution.md](design/execution.md), "What removing the re-entries moved"):

- **`do:` as a step moved every source by a uniform 2–4%**, `bench_loop.ns`
  included, which runs no `do:`. A control — the parent plus only the new
  `Continuation` variant — did not reproduce it; `vm::finish` is out of line in
  every build, and in the changed one `object_class::dispatch` was inlined
  into `dispatch_native` and `run`'s register allocation differed. Accepted as
  an LLVM inlining and layout artifact on unchanged executed code, not
  bisected further, with this whole-step measurement to re-check the net.
- **Instantiation first measured about 15.6% slower on `bench_new.ns`.**
  Counting allocations found two more boxes per instantiation, the walk's state
  and the body step. Delivering the last initializer's value, and carrying that
  initializer inline, restored the count on that shape (2 allocations, 144
  bytes, per `Cell new`) and left about +1.8%. The final review found the same
  two boxes still paid per body on a chain of two levels with code, which no
  source measured until then; carrying every body inline (−5.2% and −8.0% on
  `bench_new2.ns` and `bench_newarg.ns`) and reusing the walk's box (−3.0%,
  −8.8%, −12.8% on the three instantiation sources) took them out.
- **Two changes were measured and not kept.** An `Initializer` step with an
  optional continuation, as large as `Step::Method`, cost 4–6% on every source
  that instantiates nothing; and comparing `do:` as a well-known symbol rather
  than through the interner cost 1.7–2.1% on three sources that send to no
  collection in their loops.

Measured whole against `d804eaf` in two sittings on a release build, five
rounds of `ns-next bench <source> --iterations 30`, alternating the binaries
within each round, the "before" built in a throwaway worktree. Means of the
five medians in ms, and the change in each sitting:

| Source | Before | After | Change, sitting 1 / 2 |
|---|---|---|---|
| `bench_loop.ns` | 11.00 | 11.20 | **+1.9% / +1.4%**, after entirely above in both |
| `bench_send.ns` | 13.90 | 13.93 | +0.2% / +0.8%, overlapping |
| `bench_block.ns` | 23.04 | 23.41 | **+1.6% / +1.4%**, after entirely above in the first |
| `bench_do.ns` | 7.89 | 7.79 | −1.3% / −1.3%, overlapping |
| `bench_new.ns` | 7.28 | 7.19 | −1.2% / −2.7%, after entirely below in the second |
| `bench_new2.ns` | 8.20 | 8.13 | −0.9% / −1.2%, after entirely below in both |
| `bench_newarg.ns` | 10.51 | 10.11 | −3.8% / −3.2%, after entirely below in both |

**Instantiation is faster than it was with the re-entries, and two sources
are slightly slower.** The instantiation sources gained what
the boxes and the drop glue had cost, and running an initializer in the same
loop, once the walk allocates nothing, is cheaper than a nested run. `do:` as
a step came out −1.3%, overlapping — not clearly faster, although the design
expected it to be. `bench_loop.ns` and `bench_block.ns`, which run none of the
changed paths in their loops, are 1.4–1.9% slower: the uniform codegen shift
the step's first change showed ([the issues](issues/README.md)).

The suite (`cargo test --workspace`, debug build, test binaries already
built) takes 12.5 s in two runs alike, as before the step. Before the marker
it took 25 s: the two tests that recurse through the nested-class accessor to
the activation limit made the old list-scanning cyclic-definition check
quadratic, 7.8 s each.

662 tests pass, with one ignored (644 before); `parse-corpus` stays at
**210/0/1/0** and `run-corpus` at **6/0/205**.

## M4 — The safepoint, tracing, host roots and the stress mode (2026-09-13)

Plan: [ns-next-checked-roots-2b](superpowers/plans/2026-09-13-1748-ns-next-checked-roots-2b.md).

Step 2b, the second part of the root discipline. Every handle the runtime
keeps is somewhere a tracer can find and rewrite it, and a debug-build stress
mode proves it by moving every object and every reified frame at the run
loop's safepoints under the whole suite, where a handle the tracer missed
panics at its first read ([memory.md](design/memory.md), "Checked roots and a
collector"). The step's commits follow the plan (`03a3847`) on
`feature/root-discipline-2b`, from `4df2561`.

**Decisions**, settled with the user on 2026-09-13 or following from the design:

1. **The stress mode moves on a budget, not at literally every safepoint.**
   A move costs work proportional to the heap and the stack, so every
   safepoint is quadratic in the recursions to 100,000 activations — hours
   per suite run. Every safepoint moves while the traced size is within a
   floor, and above it once per traced size over a budget of safepoints
   (`Pacing::HEAP_WALK`, a floor of 2,000 and a budget of 250 since
   2026-11-14): the pacing a collector's allocation-driven trigger has, where
   the prior art's fixed intervals would take coverage from small tests.
2. **`ClosureData` is inline in the closure object**, and everything else that
   needs a closure names the object; the native loops' state was a
   `Box<WhileLoop>` owned by one stack entry. A closure frame record names its
   closure object: `FRAME_CLOSURE` (1) is retired for `FRAME_CLOSURE_OBJECT`
   (6), and a record naming a non-closure is `NotAClosureReference`.
3. **The host API takes and answers `Root`s**; `Signal` and `EvaluationResult`
   become crate-private; `heap_reference()` and `heap_mut()` stay until 2c;
   `image::snapshot` and `image::build` took plain values, fetched just
   before the call.
4. **The root table lives in `Heap` behind a `RefCell`**, so `stash` and
   `fetch` take `&self`, and it is swept at every move and whenever it has
   doubled, so it stays bounded in a release build too.
5. **A release build keeps the root table, `Root`, `HostResult` and the
   flag-clearing slow path**; the checking machinery — `trace.rs`, the move
   epoch, the move, the stress schedule and its test hooks — is
   `#[cfg(debug_assertions)]`.

**What changed**, in the plan's order:

1. **The closure split** (`64fb313`). `FrameKind::Closure`,
   `WhileLoop.condition`, `DoLoop.block` and `Step::Block` named the closure
   object; the image format's closure frame names it by object id.
2. **The root table and the rooted host API** (`7147160`, `7c5660c`,
   `2351612`). `Root`, `Interpreter::stash`/`fetch`, and `send`,
   `instantiate`, `load_module` and `platform` on roots, answering a
   `HostResult`; a Newspeak error reaches the host as a `HostError` with its
   receiver rooted, and `instantiate` refuses a root that holds no class. The
   CLI converted first, the tests under transitional names.
3. **The epoch, the tracing and the move** (`19c563b`). `trace.rs`, with
   every impl naming every field and matching every variant; a move epoch on
   every `ObjectReference` and `FrameReference` in a debug build; `Heap::move_everything`,
   rotating both arenas with no fixed point and forwarding through a
   `Forwarder` that checks origin and epoch; `Interpreter::move_now` and
   `moves` for tests. The argument buffer is cleared when it is given back, so
   it is empty at every safepoint. A debug `Object` grew to 96 bytes and a
   frame-arena entry to 160, which puts a crafted image's debug amplification
   at about 24.9x; the release sizes, 56 and 136, did not change.
4. **The safepoint and the stress mode** (`1911f17`, `4404949`). The poll in
   `vm::run` at every switch and backward jump, `Interpreter::safepoint` in
   `interpreter/safepoint.rs`, and `NS_NEXT_STRESS_MOVE_OBJECTS`.
5. **The runtime's tests on roots** (`d6c628b`, `fdfd41d`), every assertion
   unchanged, each file passing with and without the variable.
6. **`image::load` on roots** (`1ba7fcd`): `LoadedImage` carries the root class
   and the image's roots as `Root`s.
7. **Only roots leave the crate** (`964e0e6`): the transitional entries went,
   `Signal`, `EvaluationResult`, `platform_value` and `vm::run` became
   crate-private, and `CLAUDE.md` gained the two stress runs as gates and the
   rule that a host keeps a value across a run only as a `Root`.
8. **The documents**, and the whole-step measurement below.

No golden, no `.expected` file and no `run-corpus` row changed.

**What reviews found**, each fixed before its task closed:

- **The release poll was compiled out.** With an empty release slow path, fat
  LTO proved `Interpreter::safepoint` free of side effects and deleted the
  call, the branch and the flag's load, so the first measurement of the poll
  measured a binary without one. The slow path now serves the request by
  clearing the flag, the release assembly shows the compare at both poll
  sites and the cold call, and the re-measurement found no source slower than
  its parent ([memory.md](design/memory.md), "Where a collection can happen").
- **The sweep's test did not test that the sweep keeps live roots**: `fetch`
  reads through the root's own `Rc`, so a sweep that dropped every slot would
  have passed. It now holds 100 roots across 10,000 dropped ones and checks
  the table's count; a sweep changed to drop everything fails it.
- **An exact move count across runs** in `a_world_reached_from_roots_survives_moves`
  cannot hold under the stress mode, whose runs move too; the count is taken
  across each `move_now` alone.

**Measurement findings on the way.** Each change on the hot path was measured
against its parent and against `d804eaf` with the protocol and the seven
sources of "What removing the re-entries moved"
([execution.md](design/execution.md), "What 2b moved"):

- **The closure split made `bench_block.ns` 4.4% faster** and `bench_newarg.ns`
  0.8%, both entirely below, the rest level: `MakeClosure` allocates no `Rc`
  any more, and a popped block activation drops none.
- **The poll, once it was in the binary, made no source slower**: −3.0% to
  +0.9%, every group overlapping its parent's. Cog's fallback, folding the
  request into the depth check, was not needed.
- **`bench_send.ns` read +1.0% to +1.7% against `d804eaf`** in those sittings,
  where 2a had measured it level; each task's own parent sat about as high,
  +0.9% to +2.3%, so the whole-step measurement was asked to look again.

Measured whole against `4df2561` and `d804eaf` in two sittings on a release
build, five rounds of `ns-next bench <source> --iterations 30`, alternating
the three binaries within each round, the two before-binaries built in
throwaway worktrees. Means of the five medians in ms from the first sitting,
and the change in each sitting:

| Source | `d804eaf` | `4df2561` | After | Against `4df2561`, sitting 1 / 2 | Against `d804eaf`, sitting 1 / 2 |
|---|---|---|---|---|---|
| `bench_loop.ns` | 11.21 | 11.38 | 11.33 | −0.4% / −0.9% | +1.1% / +1.1% |
| `bench_send.ns` | 14.03 | 14.12 | 14.16 | +0.3% / −0.5% | +0.9% / +1.4% |
| `bench_block.ns` | 23.34 | 23.75 | 22.76 | **−4.2% / −3.9%**, after entirely below in both | **−2.5% / −2.6%**, after entirely below in both |
| `bench_do.ns` | 8.02 | 8.02 | 7.91 | −1.4% / −1.1% | −1.4% / −1.3% |
| `bench_new.ns` | 7.44 | 7.34 | 7.41 | +1.0% / +0.7% | −0.4% / −1.4% |
| `bench_new2.ns` | 8.42 | 8.32 | 8.35 | +0.4% / +0.8%, after entirely above in the second, by 0.01 ms | −0.8% / −0.6% |
| `bench_newarg.ns` | 10.57 | 10.24 | 10.22 | −0.3% / −0.4% | −3.4% / −3.2% |

**No source is slower than before the step beyond the sittings' noise, and
`bench_block.ns` is about 4% faster.** `bench_new2.ns`'s after-group lay
entirely above its parent's in the second sitting, 8.37–8.44 against
8.30–8.36 ms; a third sitting, run to settle it, put it level (−0.2%,
overlapping). Against `d804eaf` nothing is slower beyond the groups' spread:
`bench_loop.ns` is +1.1%, where 2a left it +1.4–1.9% with the groups apart,
and `bench_block.ns` is 2.5% faster. `bench_send.ns`, +0.9% / +1.4%
overlapping, is level with `4df2561`, which itself sat +0.6% / +1.9% above
`d804eaf` in the same sittings — 2a's figure read in other sittings.

The suite (`cargo test --workspace`, debug build, test binaries already
built) takes 12.7 s, against 12.5 s before the step. Under
`NS_NEXT_STRESS_MOVE_OBJECTS=1` it takes 190.2 s:
`crates/ns-runtime/tests/trampoline.rs` 91.5 s against 3.0 s, nearly all of it
`the_depth_limit_is_exact_and_counts_alike_under_both_lowerings`, and
`ns-cli`'s tests, which spawn `ns-next` per fixture or golden, about 96 s
against 7.6 s.

685 tests pass, with one ignored (662 before); `parse-corpus` stays at
**210/0/1/0** and `run-corpus` at **6/0/205**, plain and under the stress mode.

Two stale handles from the same old epoch compared in `same()` without a
panic, since `same` has no heap to check them against; 2c's brand closed that
([memory.md](design/memory.md), "The brand").

## M4 — The lifetime brand (2026-09-14)

Plan: [ns-next-lifetime-brand-2c](superpowers/plans/2026-09-13-2348-ns-next-lifetime-brand-2c.md).

Step 2c, the third and last part of the root discipline. Every movable
handle — `ObjectReference`, `ClassReference`, `FrameReference`, and so
`Value` and every type that holds one — carries an invariant lifetime `'gc`
obtainable only inside `Interpreter::enter`, so holding a handle across a
safepoint, keeping one outside an entry, and a native re-entering the run
loop are compile errors rather than mistakes the stress mode finds at run
time ([memory.md](design/memory.md), "The brand, checked by the compiler
rather than by convention"). The step's commits follow the plan (`2010c56`)
on `feature/lifetime-brand-2c`, from `4999d05`.

**Decisions**, settled with the user on 2026-09-13 or following from the
design, and one revised on the way:

1. **Nothing is converted at a push, a pop or an allocation.** A safe
   conversion per payload would reallocate every boxed continuation at every
   push and pop and lose the spare instantiation boxes' reuse; the whole step
   state rests as `Mutator<'static>` instead and is handed over as it is.
   The plan made that one audited cast; Task 4's review found it
   unnecessary — `body(&mut self.mutator)` gives the same guarantee in safe
   Rust, since the closure is checked for every `'gc` — so the crate has
   `#![forbid(unsafe_code)]` and no `unsafe` at all. Both alternatives are
   recorded as considered and rejected in memory.md.
2. **The brand is phantom**: `'gc` appears in a field only through the
   `PhantomData` in a handle, which is why no conversion of the state is
   needed.
3. **No public `unbind`**: `at_rest` and `branded`, private to the `heap`
   module (`pub(super)` in `heap/value.rs`) and one per direction, convert a
   value for the host root table, and nothing else changes a brand.
4. **`Mutator` never reaches the `Interpreter`**: `vm::run`, the safepoint
   and the host entries take `&mut Interpreter`, and a decision, a native or
   a continuation only a `&mut Mutator`.
5. **`World` lives in `heap/world.rs`**, a child of the heap module, so
   `Heap::new` and `Heap::move_everything` are private to it.
6. **Each instruction is one entry**, and `vm::run` answers roots.
7. **The host API**: `Interpreter::enter` is public; `send`, `instantiate`,
   `load_module` and `platform` take and answer roots; `Interpreter::stash`
   takes a `Value<'static>`, an immediate; heap access, `fetch` and every
   step method are on `Mutator`.
8. **The codec runs inside an entry**: `image::snapshot` takes a
   `&Mutator<'gc>`, `image::build` a `&Heap<'gc>`, and `image::load` decodes
   in one entry and roots what it answers.
9. **`ActivationReference` stays unbranded**: nothing moves a stack entry.
10. **Two stages**: Tasks 1–3 moved the code into its final shape with no
    lifetime, and Task 4 added `'gc` and nothing else.
11. **Three `compile_fail` doctests on `Interpreter::enter`**, each beside a
    passing twin that differs from it in the one line that matters.
12. **The finding "two stale handles from the same old epoch compare in
    `same()` without a panic" closes**: within one entry nothing moves, and
    no handle survives from one entry to the next.

**What changed**, in the plan's order:

1. **The step state becomes a `Mutator` the run loop enters per
   instruction** (`118b672`): `World`, `Interpreter::enter`, and every step
   method moved from `Interpreter` onto `Mutator`; `vm::run` makes one entry
   per instruction and roots its answer in the last.
2. **Hosts and tests read through `enter`** (`16af05a`, `6893a78`), the CLI
   first, and nothing that holds a handle leaves an entry.
3. **Only `enter` reaches the step state** (`2d46d15`, `c6ca120`): the
   transitional `Deref` from `Interpreter` to `Mutator` and the old heap
   accessors and `Interpreter::fetch` went, and the image tests' graph
   fixture keeps roots and inspects a decoded graph inside its entry.
4. **The brand** (`f11be51`, `7cbe79b`): `'gc` on every movable handle and
   every type that holds one, `Heap::new` and `Heap::move_everything`
   private, the three doctests, and then the cast replaced by the plain call
   and the crate's `#![forbid(unsafe_code)]`. Two runtime tests that kept a
   value across a run on purpose went with it, since that mistake no longer
   compiles and the doctests pin it; the stress mode still checks what the
   tracer knows.
5. **The documents**, and the whole-step measurement below.

**Names are written out.** Between Tasks 2 and 3, the user decided on
2026-09-14 that no identifier in the workspace is one or two characters long
or a truncated word — `interpreter`, not `interp`; `program_counter`, not
`pc`; `ObjectReference`, not `ObjRef` — `ns-syntax` included (`1ca6631`,
`551845b`, `fdcee51`, `acea6f8`). Clippy's `min_ident_chars`, configured in
`clippy.toml`, refuses the short names, so the warning-free clippy gate
enforces it; the rule and its exceptions are in `CLAUDE.md`, "Conventions".
The one snapshot that changed, `ns-syntax`'s parse snapshot, is a dump of
the AST's type and field names and differs from before in names only.

No golden, no `.expected` file and no `run-corpus` row changed.

**What reviews found**, each fixed before its task closed: values and a class
handle answered out of one entry and used in the next, at about thirty test
sites, and the image tests' graph fixture keeping a class and a decoded
graph across entries — each the shape the brand would reject, found by
review before Task 4 made it a compile error; closure parameters the rename
had named `mutator` though they bound something else; and the unnecessary
cast.

Measured whole against `4999d05` and `d804eaf` in two sittings on a release
build, five rounds of `ns-next bench <source> --iterations 30`, alternating
the binaries within each round, the before-binaries built in throwaway
worktrees, every binary built with `+crt-static` and every function start
pinned to a 64-byte boundary (below). Means of the five medians in ms from
the first sitting, and the change in each sitting:

| Source | `d804eaf` | `4999d05` | After | Against `4999d05`, sitting 1 / 2 | Against `d804eaf`, sitting 1 / 2 |
|---|---|---|---|---|---|
| `bench_loop.ns` | 11.07 | 11.20 | 11.26 | +0.5% / −0.3% | +1.7% / +1.7%, after entirely above in the second |
| `bench_send.ns` | 13.77 | 14.12 | 14.20 | +0.6% / −0.4% | +3.1% / +2.2%, after entirely above in both |
| `bench_block.ns` | 23.16 | 22.68 | 22.66 | −0.1% / −1.4% | −2.2% / −3.2%, after entirely below in both |
| `bench_do.ns` | 8.04 | 7.74 | 7.76 | +0.2% / +0.4% | −3.5% / −2.5%, after entirely below in both |
| `bench_new.ns` | 7.38 | 7.40 | 7.32 | −1.1% / +0.0% | −0.8% / −0.5% |
| `bench_new2.ns` | 8.39 | 8.36 | 8.32 | −0.5% / +0.2% | −0.8% / −0.4% |
| `bench_newarg.ns` | 10.51 | 10.26 | 10.20 | −0.5% / −0.8% | −2.9% / −2.1%, after entirely below in the second |

**Every source is level with `4999d05`**, every group overlapping its
parent's in both sittings, and against `d804eaf` the after-binary sits where
its parent sits: `4999d05` itself is +2.5% to +2.7% above `d804eaf` on the
send and +1.1% to +2.0% on the loop in these sittings.

**The pin.** A first measurement of the step, with the binaries as their
configurations built them, read 1–2.5% slower on the block and
instantiation benchmarks, `bench_new2.ns` entirely above its parent's group
in both sittings, and a bisection placed it on the brand commit, `f11be51`.
Diffing the post-LTO assembly function by function showed its hot code
instruction for instruction identical to its parent's — the whole run loop,
`dispatch_native`, `finish`, the pushes and pops — and only cold host code
smaller, ahead of the hot functions, which moved every hot function by 224
or 240 bytes into a different 64-byte phase; rebuilt with function starts
pinned to 64 bytes (`-C llvm-args=-align-all-functions=6`), the two commits
measured level. The tables above are the step re-measured with every
binary pinned, with a fourth binary — the unpinned `4999d05` — in the same
rounds: it reads −0.1% to −1.8% against the pinned one, overlapping on all
but one group, so the pin buys repeatability, not speed, at about 110 KB of
padding (2,091,520 against 1,979,904 bytes, 5.6%). On 2026-09-14 the user
decided that the pin belongs to the measurement protocol only: the shipped build
stays unpinned, `.cargo/config.toml` carries `+crt-static` and nothing
else, and every binary a measurement compares — the current tree included
— gets the whole flag set through `RUSTFLAGS`.
[execution.md](design/execution.md), "What 2c moved", has every sitting's
figures, the bisection and the evidence; "What removing the re-entries
moved" there has the protocol and the flags.

The suite (`cargo test --workspace`, debug build, test binaries already
built) takes 13.1 s, where 2b left 12.7 s. Under
`NS_NEXT_STRESS_MOVE_OBJECTS=1` it takes 190.3 s:
`crates/ns-runtime/tests/trampoline.rs` 90.8 s against 3.1 s, and `ns-cli`'s
tests, which spawn `ns-next` per fixture or golden, about 97 s against 7.5 s.

690 tests pass, with one ignored (685 when 2b closed); `parse-corpus` stays at
**210/0/1/0** and `run-corpus` at **6/0/205**, plain and under the stress mode.

## M4 — Spec-conformant lookup (2026-09-15)

Plan: [ns-next-spec-conformant-lookup](superpowers/plans/2026-09-15-0108-ns-next-spec-conformant-lookup.md).

A step inserted ahead of the inline caches, because a cache records what a
lookup answers and the lookups did not answer what `newspeak-spec.pdf`
specifies. Twelve deviations were found by probe programs against `b41897d`,
each pinned by a fixture or a program outcome whose expectation comes from the
specification text, which it cites, written before the fix. The step's
commits follow the plan (`52e08c9`) on `feature/spec-conformant-lookup`, from
`b41897d`.

**Decisions**, settled with the user on 2026-09-15:

1. **Spec conformance is not optional.** Every rule follows the specification
   PDF; the older paper it cites for the rationale is background only. Where
   the specification is silent, the canonical compiler decides
   (`prior-art/newspeak/`), and the test says so.
2. **Slot accessors are methods** (§6.3.2): entries of the mixin's method
   table with the slot's accessibility, overridable like any method, answered
   without an activation. SOMns and the canonical compilers hold them the same
   way ([dispatch.md](design/dispatch.md), "Slot accessors").
3. **Only declared members are lexically visible** (§5.7, §2.3.1): an
   enclosing class's inherited member is reached only through an explicit
   `outer N m`.
4. **A declaration may not declare one member twice** — a method, a slot's
   getter, a mutable slot's setter, a nested class. The specification states
   no rule; the canonical compiler's `checkForDuplicateNames:` refuses them,
   and a method table cannot hold both.
5. **An identity hasher** for the tables keyed by identities the runtime
   assigned, written here rather than taken as a dependency.
6. **Lazy slots stay out of scope** (§6.3.3); they came with the platform
   module.
7. **The megamorphic fallback and an application id in the object header
   belong to step 3**, not to this step.

**What changed**, in the plan's order:

1. **The design documents** (`acbc3ad`): [dispatch.md](design/dispatch.md)'s
   resolution rule, the three lookups with a verdict per access modifier,
   the lexical private rule, super sends and slot accessors;
   [object-model.md](design/object-model.md) and
   [image-format.md](design/image-format.md) for the method table and the
   slot record.
2. **Public lookup passes a private declaration over, and super sends follow
   §5.10** (`5156687`): `dispatch::walk` decides per level whether to accept,
   skip or stop; a super send finds only public and protected methods, and
   when it finds none, the `doesNotUnderstand:` defined for the superclass
   answers, where the send used to recurse without bound.
3. **A lexical send's private rule asks only N** (`2e4f3df`), the lexically
   enclosing class at the resolver's depth, as Primordial Soup's
   `LexicalSend` does.
4. **The resolver sees only declared members under their full selectors**
   (`49fd36d`): `foo:bar:` no longer captures `foo:`, an immutable slot
   declares no setter, and a superclass clause's bare receiver is a lexical
   send in its enclosing class (§6.1).
5. **Parenthesized self sends and private nested classes pinned**
   (`b1b5609`), both already right.
6. **Slot accessors are method-table entries** (`10cf73b`): the lexical-send
   slot pre-check and the per-application slot map are gone; an accessor
   names its slot by its position among its mixin's own slots, resolved
   through `own_slot_base` as `InitializeSlot` is. The resolver refuses a
   duplicate member, the image's slot record carries mutability and access
   so the decoder derives the same accessors and refuses a row whose members
   collide, and the golden image is regenerated for the two new bytes per
   slot and one renamed slot of its source.
7. **The identity hasher** (`7a7ca3e`): `hash::IdentityMap` for the method
   tables, the nested-class slot maps and the application caches.
8. **The documents**, and the whole-step measurement below.

Eleven fixtures and six program outcomes pin the twelve deviations and the
cases around them, among them §2.3's two nested-class examples verbatim. Six
existing test sources declared a slot and a getter method of one name, which
is now a resolve error; their slots are renamed and nothing they assert
changed. No other golden, `.expected` file or `run-corpus` row changed.

Measured whole against `b41897d` and `d804eaf` in two sittings on a release
build, by the protocol with every function start pinned, three of the four
throwaway sources with their slots renamed for the same reason. Means of the
five medians in ms from the first sitting, and the change in each sitting:

| Source | `d804eaf` | `b41897d` | After | Against `b41897d`, sitting 1 / 2 | Against `d804eaf`, sitting 1 / 2 |
|---|---|---|---|---|---|
| `bench_loop.ns` | 11.21 | 11.41 | 11.24 | −1.5% / −0.5% | +0.3% / +0.8% |
| `bench_send.ns` | 13.92 | 14.24 | 12.47 | −12.5% / −12.4%, after entirely below in both | −10.4% / −10.1%, after entirely below in both |
| `bench_block.ns` | 23.50 | 22.86 | 21.20 | −7.3% / −7.8%, after entirely below in both | −9.8% / −9.7%, after entirely below in both |
| `bench_do.ns` | 8.07 | 7.84 | 7.54 | −3.8% / −5.1%, after entirely below in the second | −6.5% / −6.8%, after entirely below in both |
| `bench_new.ns` | 7.46 | 7.41 | 6.81 | −8.1% / −8.2%, after entirely below in both | −8.7% / −9.9%, after entirely below in both |
| `bench_new2.ns` | 8.37 | 8.39 | 7.85 | −6.4% / −6.3%, after entirely below in both | −6.2% / −6.4%, after entirely below in both |
| `bench_newarg.ns` | 10.63 | 10.36 | 9.91 | −4.3% / −4.7%, after entirely below in both | −6.8% / −7.9%, after entirely below in both |

**No source is slower, and six are faster than both commits.** A sitting of
its own separated the two code changes that decide it: the accessors alone
made every source 3.1–18.1% slower, since every lexical send then probed a
SipHash table twice where a slot send had probed once, and the hasher made
every source 11.8–19.7% faster than that. Sparing the second probe measured
level once the hasher was in; [execution.md](design/execution.md), "What
spec-conformant lookup moved", has every sitting's figures and the two
variants of that reuse.

The suite (`cargo test --workspace`, debug build, test binaries already
built) takes 12.7 s, and 189.9 s under `NS_NEXT_STRESS_MOVE_OBJECTS=1`.

710 tests pass, with one ignored (690 when 2c closed); `parse-corpus` stays at
**210/0/1/0** and `run-corpus` at **6/0/205**, plain and under the stress mode.

## M4 — Primitives as method-table entries (2026-09-16)

Plan: [ns-next-primitive-method-entries-3a](superpowers/plans/2026-09-15-2345-ns-next-primitive-method-entries-3a.md).

3a of the inline caches ([dispatch.md](design/dispatch.md), "Inline
caches"), ahead of 3b and 3c. Every builtin class's natives are now entries of
its mixin's method table, found by the ordinary lookups instead of matched by
`selector.as_str()` after the lookup found a native leaf — the model Cog and
Primordial Soup hold their primitives in, and SOMns its dispatchables.

**What changed.** `enum Primitive` (`builtins/primitive.rs`) names every
native operation, one variant each, grouped by the builtin family whose
module executes it; `builtins::execute` matches on it once, in place of
every `match selector.as_str()` that `builtins/` and `platform.rs` used to
carry.
The bootstrap fills each builtin mixin's method table from a static list per
`BuiltinClass` of (selector, access, primitive), as `MethodEntry::Primitive`.
A lookup that reaches one answers `Lookup::Primitive(primitive, level)`; a
primitive that fails on a receiver of the wrong shape passes its level over,
and the lookup continues from the superclass through `dispatch::lookup_above`
— the same outcome the `None` a native answered before this step gave, now
carried by the lookup instead of by a hand-written fallback. `dispatch::walk`'s
early return at a builtin level, `Mutator::dispatch_native_inheriting_object`
and the fallbacks that used to turn a native's `None` into a public send are
gone. See [dispatch.md](design/dispatch.md), "Primitives".

**The one behaviour change.** Every primitive is `public`, except `Object`'s
`doesNotUnderstand:`, which §5.5 requires to be `protected` — a native used to
have no access at all and answered any explicit-receiver send, so an explicit
`x doesNotUnderstand: m` sent from outside the receiver now itself ends in
`doesNotUnderstand:`. No recorded outcome needed updating for it.

**Measurement.** Measured whole against the commit the step started from,
`87da203`, and against `d804eaf`, in two sittings, by the protocol of
"What removing the re-entries moved" ([execution.md](design/execution.md)):
the gate passes in both sittings, and the step is level with its start on all
seven sources (within ±2.2%, every group overlapping except `bench_newarg.ns`,
which is entirely below start in the second sitting — faster, not merely
level). Against `d804eaf`, six of seven sources are 7–10% faster and
`bench_loop.ns` is level (+1.15%/+1.56%, overlapping). See
[execution.md](design/execution.md), "What primitives as method-table entries
moved", which also records what the step's first shape cost — a 64-byte
settled enum on every send's return path measured 5.5–22.4% slower than start
in the first, blocked measurement — and the five `perf:` commits that
recovered it, the largest by having each of the five callers that can reach a
`Lookup::Primitive` match it directly instead (`53c0e9d`).

Gates: `cargo fmt --all` clean; `cargo clippy --workspace --all-targets`
warning-free; `cargo test --workspace`, 722 tests passing with one ignored;
`NS_NEXT_STRESS_MOVE_OBJECTS=1 cargo test
--workspace`, the same tests passing; `parse-corpus` at **210/0/1/0** and
`run-corpus` at **6/0/205**, plain and under the stress mode. No recorded
outcome moved.

## M4 — Inline caches (2026-09-16)

Plan: [ns-next-inline-caches-3b](superpowers/plans/2026-09-16-0950-ns-next-inline-caches-3b.md).

3b of the inline caches ([dispatch.md](design/dispatch.md), "3b — The
caches"), after 3a and ahead of 3c. Every send the optimized lowering
compiles consults a cache at its own call site, then a global cache, before
it runs a lookup — the per-site caches of Strongtalk and V8, with Primordial
Soup's two-probe global cache behind them — and a cache records what the
lookup decided and never decides.

**What changed**, in the order it landed:

1. **The profile** (`1435ea4`): 3a's head profiled over the seven sources,
   so the lookup a cache can remove was measured before anything was built —
   13.5–22.4% of the timed samples ([execution.md](design/execution.md),
   "3a's head, before the caches").
2. **The outcomes a cache could change, pinned first** (`049dac4`): six
   fixtures (`tests-fixtures/cache_*.ns`) and two golden outcomes — nested
   classes sharing behaviour, polymorphic sites, a slot under two
   applications, a private lexical site, class objects and instances at one
   site, a `super` send reaching the factory check, three kinds of
   `doesNotUnderstand:` handler, and a primitive that fails — all checked
   against the uncached code under both lowerings.
3. **Dispatch ids** (`2225332`, `bd9d21d`): a dense per-heap pair per mixin
   application, minted by `apply_mixin`, for its instances and for its class
   objects, and `Heap::dispatch_id`, the one reader. A class object stores
   only the instances id and derives the class side's as the next, so a
   release `Object` stays 56 bytes and `CLAUDE.md`'s 16.9x figure stands; a
   release-build test now pins the 56.
4. **Call sites per code family** (`477b9ad`): a send's `CallSite` is its
   `u32` number among the sends of its root body and every block in it, each
   body records its `family_size`, and the reference lowering emits
   `CallSite::UNCACHED`. The four send tags 7–10 are retired and the sends are
   21–24; the code record's call-site list is written empty, and the decoder
   refuses a non-empty one and a family numbered other than densely
   (`CallSiteListNotEmpty`, `CallSitesNotDense`). The golden image stayed
   1235 bytes: each send's site grew by 2 bytes, and each send's entry in
   the list, 2 bytes, went.
5. **`feedback_base` on every activation** (`e944afc`): a stack entry, a
   closure, `Step::Method` and `vm::run` carry where the running family's
   range starts in the heap's cache table, which a family is given the first
   time its root runs. Measured on its own, level with its parent.
6. **Resolve, then act** (`3463173`, `4d14cba`): every send's decision split
   into its lookup (`interpreter/resolve.rs`, answering a `Resolved` and the
   `Chain` it was found on) and `act`, the one place that runs it, with every
   error text moved word for word. The split pushed `vm::run`'s step out of
   line and cost every source 6.6–13.6%; keeping `decide_super_send` out of
   the step brought it back in line and left `bench_loop.ns` 3.8–4.3% above
   its parent, a miss accepted and carried into the caches.
7. **The caches** (`1a15792`, `6c38016`): per-site entries (24 bytes) going
   monomorphic, polymorphic in blocks of 4 (96 bytes) and megamorphic; the
   global cache (1024 entries of 32 bytes) keyed by id, selector and rule;
   `inline_cache::send_public`, `send_lexical` and `send_super`, which
   `vm.rs` calls with the base, the family size and the site. The caches
   pushed the step out of line again, and `#[inline(always)]` on it is what
   kept their gain; every source then came out 7.5–13.8% below its parent,
   entirely below it, 3a's head and `d804eaf` in both sittings.
8. **Invalidation and the stress mode** (`100a293`, `6ad5d4f`, `706981a`):
   `Interpreter::invalidate_caches`; `NS_NEXT_STRESS_CLEAR_CACHES=1`, a new
   gate, invalidating at every safepoint, under which the tests that observe
   cache states turn the mode off for their own interpreter and still run;
   `NS_NEXT_GLOBAL_CACHE_ENTRIES` (debug builds) and a run of every fixture
   with a one-entry global cache; `Interpreter::cache_statistics` and
   `ns-next run|bench --cache-statistics`.
9. **The measurement of the whole step, and of a 16-byte entry**, on no
   commit of this branch; the 16-byte entry was an experiment and was not
   merged.
10. **The documents.**

The plan sharpened five points of the design and three more were ruled on
during execution; the user went through all eight on 2026-09-17
([dispatch.md](design/dispatch.md), "Decisions"). Confirmed as built: a
private lexical site guarded on N's application, a block's `family_size`
being its own subtree's, one stored dispatch id, and the forced step
inlining. Replaced by decisions built in the next step: a vacant lexical site
skipping the global cache (the lexical global key takes N's application
instead), the factory re-checks (the primary factory becomes a class-side
method, §6.3, which also corrects a non-conforming fixture), the decoder's
density check (call-site numbers are no longer serialized), and the global
cache's one-probe insert (a two-slot least-recently-used group instead).

**Measurement.** Whole, against 3a's head (`98b4041`) and `d804eaf`, in two
sittings by the protocol: every source is 4.3–11.3% faster than 3a's head
and 9.4–19.7% faster than `d804eaf`, every group entirely below both. An
attribution binary — 3a's head with only the forced step inlining — is level
with 3a's head on every source (within ±2.1%), so the caches account for the
whole gain and the forcing only keeps it. After the benchmarks the table
holds 12–16 sites and the global cache 9–13 entries; after each
`run-corpus` module, at most 2 of each; no site went polymorphic. The
16-byte entry measured no faster, `bench_send.ns` entirely slower in one
sitting, and carries an unbounded growth risk; the user kept the 24-byte
entry. See [execution.md](design/execution.md), "What the inline
caches moved".

**A lexical send's decision is no longer sensitive to codegen.** Spec-conformant lookup had measured a variant that changed only
how the lexical decision's result travelled at 3.4–14.7% slower. With the
caches, `bench_send.ns`'s two sittings are 0.14% apart and `bench_block.ns`'s
1.3%, and the attribution binary, a codegen-only change, moved both by less
than 1%, every group overlapping start's.

Gates: `cargo fmt --all` clean; `cargo clippy --workspace --all-targets`
warning-free; `cargo test --workspace`, 760 tests passing with one ignored,
in about 12 s with the test binaries built; the same tests passing under
`NS_NEXT_STRESS_MOVE_OBJECTS=1` (about 3 min 9 s) and under
`NS_NEXT_STRESS_CLEAR_CACHES=1` (about 1 min 5 s); `parse-corpus` at
**210/0/1/0** and `run-corpus` at **6/0/205**, plain and under both stress
modes. No recorded outcome moved.

## M4 — The goldens directory (2026-09-18)

Plan: [ns-next-goldens](superpowers/plans/2026-09-18-1355-ns-next-goldens.md).

Test infrastructure rather than runtime work, but it changed a gate
`CLAUDE.md` names, so it belongs here. `tests-fixtures/` became `goldens/`:
a `.ns` program and a `.toml` beside it recording `status`, `stdout` and
`stderr`, filed under eight category directories and found by walking rather
than from any list, with anything at another depth refused by name instead of
skipped. `crates/ns-cli/tests/program_outcomes.rs` was dissolved into it --
its 33 tests existed only because the old `.expected` sidecar could not record
a non-zero exit -- and the hardcoded floor of 42 gave way to a two-way pairing
check, which catches the half-move the floor was there for and cannot catch a
whole-pair deletion, the trade for having no count.

A `skipped` key records why the runtime does not answer a golden yet, with the
other keys still holding what it should. That turned the deviations table from
a description into a work list: nine goldens were skipped then, six for gaps
the table already recorded and three for rules nothing had pinned; none is
skipped today.

Two specification-coverage audits ran over the whole document, section by
section, and found more than the gaps: §6.3's five-step instantiation order
and §5.4.4's cascade receiver were both unpinned, the second one relied on by
nearly every golden. The cascade rule is where the specification's own prose
and its grammar disagree; canonical Newspeak settles it
(`corpus/modules/NewspeakASTs.ns:170`, `CascadedSendAST>>receiver` is
`^self previousSend receiver`), and ns-next agrees. Thirteen goldens and five
deviation rows came out of the two audits.

88 goldens, 79 running. No recorded answer changed in the move, which was
checked mechanically at each step rather than by eye.

## M4 — Flat metaclasses, the factory and the cache refinements (2026-09-18)

Plan: [ns-next-flat-metaclasses-factory-and-cache-refinements](superpowers/plans/2026-09-18-0211-ns-next-flat-metaclasses-factory-and-cache-refinements.md).

The step between 3b and 3c: five changes the user decided on 2026-09-17 and
2026-09-18, three of them conformance corrections and two cache refinements
([dispatch.md](design/dispatch.md), "Decisions"). Designing the factory
change is what produced the first two — §3.2 settles, in a passage about
metaclasses rather than about instantiation, that a class side is not
inherited at all, and an inherited class side is exactly what made an
inherited factory reachable.

**What changed**, in the order it landed:

1. **Metaclasses are flat** (`f398a49`, `95ac0fc`). A metaclass's application
   has no superclass application, so a class-side chain finds a member on the
   receiver's own metaclass or not at all; the class object's superclass link
   pointed at `Object`'s behaviour, standing in for the `Class` §3.2 makes a
   metaclass's superclass until `Behavior`, `Class` and `Metaclass` reified
   it, so a class-side `super` reached `Object` and a class-side `super new`
   no longer instantiates. Two recorded outcomes
   were re-cut: `tests-fixtures/class_side.ns`, whose subclass now declares
   its own `describe`, and `cache_super_send_reaches_the_factory_check.ns`,
   which rested on an inherited class-side `doesNotUnderstand:` and is
   replaced by `tests-fixtures/class_side_super_reaches_object.ns`.
2. **The primary factory is an entry of the metaclass mixin's method table**
   (`9d77d74`, `fc0a1bc`), `MethodEntry::Factory(FactoryMethod { selector,
   argument_count, access })`, found by the ordinary lookups. 3b's three
   special cases went with nothing in their place: the factory check ahead of
   lookup, the `Factory` target's re-check, and the re-check ahead of a
   `super` send's `doesNotUnderstand:` target. `decide_factory` still reads
   `ClassData.builtin` off the receiver on every send, because `Array` and
   `OrderedCollection` need an `ObjectData::Array` payload, so that read stays
   on the list of reads a cache key does not cover.
3. **A class side may not declare the primary factory's selector**
   (`1d31fee`, `03319ac`, `bb15df0`): the resolver refuses it in the check
   that already reports a name declared twice on one side, as Primordial
   Soup's `checkNameConflictsForFactory:` does.
4. **The global cache's lexical key carries N's application** (`47b35a6`,
   `88dbdf0`, `43e32c4`), as a fourth component beside the guard, the
   selector and the rule, so a still-vacant lexical site may read the global
   cache — which 3b's rule forbade — by probing N's `LexicalPrivate` row and
   then the `Lexical` row keyed by `(o, N)`. The component became
   `CacheRule::Lexical(DispatchId)` at step 6 below, which gave `GlobalEntry`
   its separate field back.
5. **Call-site numbers are off the wire** (`788cc0a`, `8d24e67`, `dd2035e`,
   `5b71c5c`): the decoder assigns every family's numbers in the compiler's
   emission order once the whole code table is read, so a number is a
   property of the code and never read from an artifact. The send tags 21–24
   retired for 25–28, `RETIRED_OPCODES` is `[7, 8, 9, 10, 21, 22, 23, 24]`,
   and the code record's call-site list and the `CallSitesNotDense` check went
   with them; a code record carries a flag for a family the reference
   lowering compiled uncached. The golden image shrank from 1235 to 1154
   bytes.
6. **The global cache is 512 two-slot least-recently-used groups**
   (`3c02e6f`, `7928289`), Strongtalk's `lookupCache` rule: one hash picks a
   group, a hit at the second slot swaps the two, and a miss moves the first
   slot's entry to the second. `tests-fixtures/bench_megamorphic.ns` was
   added for the comparison.
7. **The measurement of the step, the control binary that bisected its one
   regression, and the documents** — this section, and
   [execution.md](design/execution.md), "What the step before 3c moved" and
   "Which half of the lexical key costs the send benchmarks". The control
   binary was a throwaway, on no commit of this branch.

**Measurement.** Whole and one change at a time, against the commit the step
started from (`dffb875`) and against `d804eaf`, in two sittings by the
protocol, with `tests-fixtures/bench_megamorphic.ns` as an eighth source. The
three instantiation sources are 2.1–4.1% faster — `X new` is an ordinary
cached send now — entirely below in both sittings for `bench_new.ns` and
`bench_newarg.ns` and in the second for `bench_new2.ns`; and the other five
are 0.2–3.6% slower, `bench_loop.ns` and `bench_send.ns` entirely above in
both.
Every source is 6.7–18.2% below `d804eaf`, entirely below in both sittings.
Attributed: the conformance changes bought instantiation 3.3–4.6% and cost
`bench_do.ns` 2.8–3.3%; the lexical key cost `bench_loop.ns` and
`bench_send.ns` 2.1–3.3%, which a control binary put on the widened key
rather than on the two probes it adds; call-site numbering and the cache
groups moved nothing beyond noise.
`vm::run` is still one function with no `vm::run::closure` out of line, 4,926
instructions against 4,910 before the step, checked with `dumpbin /disasm`
at every checkpoint.

**The control binary.** The lexical key's commit does two separable things:
it widens the global key by a fourth component, N's application, which
`vm::run`'s step inlines, and it has `send_lexical_first` probe two
global-cache rows, which the wider key makes safe. A throwaway binary with
the probes cut out and everything else kept — `vm::run` instruction for
instruction the commit's, since `send_lexical_first` is `#[inline(never)]` —
separates them across two sittings: the control alone carries the loss
(`bench_send.ns` +2.25% / +1.66% and `bench_megamorphic.ns` +1.00% / +1.54%
against the parent, entirely above in both sittings), and adding the probes
moves no source beyond the noise. **The widened key costs it; the probes cost
nothing**, which is what the site counts had only argued. The binary was not
merged ([execution.md](design/execution.md), "Which half of the lexical key
costs the send benchmarks").

**What the benchmark for the cache groups settles, and what it does not.**
`bench_megamorphic.ns` fills 27 of 1024 global slots, five of them at the one
megamorphic site it drives; 27 keys over 512 groups collide less than once on
average and eviction needs three in a group, so on the hot path every read
almost certainly answers at the first slot and the replacement rule almost
certainly never runs. It measures
the probe path and cannot measure the replacement rule, which therefore
stands on Strongtalk's precedent rather than on numbers of this runtime's own
([the issues](issues/README.md)).

Gates: `cargo fmt --all` clean; `cargo clippy --workspace --all-targets`
warning-free; `cargo test --workspace`, 777 tests passing with one ignored;
the same under `NS_NEXT_STRESS_MOVE_OBJECTS=1` and
`NS_NEXT_STRESS_CLEAR_CACHES=1`; `parse-corpus` at **210/0/1/0** and
`run-corpus` at **6/0/205**, plain and under both stress modes. Two recorded
outcomes moved, both deliberately: `class_side.ns`, and
`cache_super_send_reaches_the_factory_check.ns`, which pinned a class-side
inheritance §3.2 forbids and was replaced.

## M4 — The dispatch id's place (2026-09-19)

Plan: [ns-next-dispatch-id-place-3c](superpowers/plans/2026-09-18-2215-ns-next-dispatch-id-place-3c.md).

The last part of step 3. **A guard reads the dispatch id from the object
header** (`Object.dispatch_id`), one load and one compare, and a class
object's data is boxed (`ObjectData::Class(Box<ClassData>)`) to pay for the
four bytes, so an `Object` is still 56 bytes in a release build and 80, down
from 96, in a debug one ([dispatch.md](design/dispatch.md), "3c — The
dispatch id in the object header").

**What changed:** two tests pinning the ids of a reapplied class and of a
decoded graph (`9050ea9`); the id in the header, stamped at allocation,
restamped for every live instance when `Heap::class_set_application` changes
a class's application, and stamped once for every decoded object after
`rebuild_applications`, with a debug-build check in `Heap::dispatch_id` that
the header agrees with the class (`7d2298f`); `ClassData` boxed (`b94d515`).

**Measurement.** Both header variants against `7928289` and `d804eaf`, two
sittings by the protocol, eight sources. Neither is faster than `7928289` by
the protocol's gate: the kept variant's means moved −0.4% to −2.8% in 14 of
16 cells, never entirely below in both sittings. The header alone grows an
`Object` to 64 bytes, the release amplification to 18.2x and
`bench_block.ns`'s peak working set by 2.6%; the boxed variant keeps 56 bytes
and 16.9x, and takes the debug amplification from 24.9x to 22.2x. Every
source is 8.3–19.4% below `d804eaf`. `vm::run` is still one function, 4,878
instructions against 4,926 at `7928289` ([execution.md](design/execution.md),
"What 3c moved").

**The decision departs from the proposed rule**, which would have kept the id
on the class object since neither variant beat `7928289`. The user kept the
header with the box, on architectural grounds: a JIT tier's guard is one
compare at a fixed offset instead of two dependent loads, a class check and a
class-side branch, as in V8, HotSpot, Cog and Primordial Soup; step 6's
reified metaclasses make the stamping uniform; and of the two header variants
the boxed one is the smaller for the same speed. Accepted: a further
indirection on every read of a class's data, measured level on the
instantiation and block sources; an allocation per class object; and a copy
to restamp wherever a class's application changes, which `become:` will have
to exchange as well ([liveness-and-reflection.md](design/liveness-and-reflection.md)).
If closure conversion shrinks `ClosureData` to 24 bytes or less, `Object`
reaches 48.

Gates: `cargo fmt --all` clean; `cargo clippy --workspace --all-targets`
warning-free; `cargo test --workspace`, 750 tests passing with one ignored,
and the release suite with the size test; the same under
`NS_NEXT_STRESS_MOVE_OBJECTS=1` and `NS_NEXT_STRESS_CLEAR_CACHES=1`;
`parse-corpus` at **210/0/1/0** and `run-corpus` at **6/0/205**, plain and under
both stress modes. No recorded outcome moved.

## M4 — The specification gaps (2026-09-19)

Plan: [ns-next-specification-gaps](superpowers/plans/2026-09-19-0300-ns-next-specification-gaps.md),
committed on the branch ahead of Task 1 (`cd35daa`), over the design decided
with the user on 2026-09-19 (`52a23ee`). Branch `feature/specification-gaps`,
started from `5fa8241`, on the checked-out tree throughout — no worktree for
the work itself.

**Decisions**, each taken with the user on 2026-09-19:

- **A canonical symbol table per heap, over an immediate symbol.** Each
  `Heap` keeps one, indexed by `Symbol::index` and filled lazily by
  `Mutator::new_symbol`, so a symbol literal, `asSymbol` and a
  `doesNotUnderstand:` handler's selector all reach the same object for the
  same text (§5.1.6, §3.1.1).
- **A duplicate symbol record is refused, not merged.** Decoding an image
  that already carries two records for the same text is a decode error
  rather than a silent merge into one object.
- **The canonical compiler's reading of a setter send, over SOMns's.** Only
  a local that declares a setter answers `id:` — the canonical compiler's
  rule (`prior-art/newspeak/NewspeakCompilation.ns`), not SOMns's
  compile-time refusal of an assignment to an argument, which its own `TODO`
  doubts and which also lets an immutable local be written freely
  ([dispatch.md](design/dispatch.md), "Setter sends").
- **The local-slot declaration taken into this step** (option A): a code
  body's `| x = e. |` and `| x ::= e. |` keep their initializer and run it,
  rather than being left for a later step, although nothing under
  `ns-syntax` was expected to change for runtime work.
- **The operand-copy elision taken into this step**, riding on the
  setter-send fix: a parameter's or an immutable local's register is never
  copied, since the resolver now guarantees nothing but its own
  initialization ever writes one.

**What changed**, commit by commit:

- `6bfe3d5` — a §5.7 member set is keyed by a real class identity
  (`EnclosingClass`) instead of a class's simple name, closing the worst
  deviation the specification audits found: two same-named classes in one
  module no longer share one member set.
- `3aa3cd4` — self-review correction to the member-set change's design text.
- `b02f84d` — a code body's local-slot declaration is kept and its
  initializer runs in declaration order, instead of the parser discarding
  everything but the name.
- `299d63e` — a setter send is passed by a parameter or an immutable local
  (§3.6): only a local that declares a setter answers `id:`.
- `d340fd6` — a parameter's or an immutable local's register is never
  copied, since nothing lowered after its initialization can write it.
- `af49169` — pins that a block parameter, not only a method parameter,
  needs no copy; corrects `CLAUDE.md` and `compiler.md`'s description of
  `lower_assign`'s `debug_assert!` scope.
- `4f71201` — equal symbol literals are one object per heap (§5.1.6), through
  the canonical symbol table.
- `a46f0fb` — fixes a garbled test doc comment from the symbol-identity task.
- `8541fa6` — `Heap::record_canonical_symbol` checks the stored object's
  handle origin, matching every other write accessor.
- `006afb4` — a decoded image enters its symbols into the heap's table and
  refuses a repeat record, instead of decoding one object per occurrence.
- `33b28a2` — records the step as built and measured: "What the
  specification gaps moved" in [execution.md](design/execution.md), this
  section, "Where the next session starts" rewritten to say the gaps are
  done, and the `:=` deviation documented in
  [README.md](design/README.md) and [frontend.md](design/frontend.md).
- `13ef9b5` — rewords [README.md](design/README.md)'s status-cell setter-send
  clause, found reading as a cut-off sentence on review, although
  grammatical.

**The final whole-branch review** (on Fable) found nothing Critical or
Important and agreed with both rulings below; four more commits close what
its minors and recommendations found:

- `674affd` — [dispatch.md](design/dispatch.md)'s member-set paragraph
  reworded to drop `resolver::build_member_sets`, a function that no longer
  exists in the codebase — docs describe the current state, and the history
  belongs in git.
- `dc0c5ee` — `resolve_class`'s chain built via `EnclosingClass`'s `Copy`
  impl (`.copied()`) instead of rebuilding each field by hand.
- `9171e19` — `lower_assign`'s `StoreOuterLocal` branch (a write from a
  nested block into an enclosing frame's local) now `debug_assert!`s the
  value-register invariant too, so every write into a named local is
  asserted, not only the two `StoreLocal` branches; `CLAUDE.md` and
  [compiler.md](design/compiler.md) updated to say so.
- `662ab64` — the decoder refuses a decoded symbol record whose class is not
  the builtin `Symbol` class (`DecodeError::SymbolOfWrongClass`), since the
  canonical table would otherwise hand that object to every later literal of
  its text.

**Two rulings**, both recorded in the SDD ledger as the controller's:

1. `goldens/language/evaluation-order/assignment_through_a_setter_answers_the_value_before_the_setter_ran`
   lost its `Init` case: the program wrote a factory parameter through a
   closure built in a slot initializer, which §3.6 now forbids outright (it
   raises `doesNotUnderstand: #n:`), and an initializer activation's only
   named locals are its factory parameters, which nothing can write any
   more — the hazard that case pinned, a slot initializer's value clobbered
   by its own setter, can no longer arise at all. The program relied on the
   bug the fix closed.
2. The new local-slot golden checks nil-ness with `== nil` rather than
   `printString`, because `nil printString` answered `'an Object'` and
   `nil isNil` was a skipped gap then; both were fixed by "`UndefinedObject`
   and the nil protocol".

**Measurement.** The head (`006afb4`) against `e9f97f9`, the merge of 3c,
with `d804eaf` carried as the reference, two sittings by the protocol, eight
sources. **Level with `e9f97f9` on every source** — no source entirely above
in both sittings — and 7.6–18.2% below `d804eaf`. `vm::run` stayed one
function, 4,878 instructions in both `e9f97f9` and the head, no
`vm::run::closure` split out. The copy elision measured no gain on these
eight sources: none of them declares a local slot with an initializer or
writes a parameter, so it never fires on any of them. See
[execution.md](design/execution.md), "What the specification gaps moved".

Gates: `cargo fmt --all` clean; `cargo clippy --workspace --all-targets`
warning-free; `cargo test --workspace`, 764 tests passing with one ignored;
the same under `NS_NEXT_STRESS_MOVE_OBJECTS=1` and
`NS_NEXT_STRESS_CLEAR_CACHES=1`; `parse-corpus` at **210/0/1/0** and
`run-corpus` at **6/0/205**, plain and under both stress modes. One recorded
outcome moved, deliberately (the first ruling above): the `Init` case of
`assignment_through_a_setter_answers_the_value_before_the_setter_ran`.

## M4 — Removing `:=` (2026-09-19)

Plan: [ns-next-remove-assign](superpowers/plans/2026-09-19-2125-ns-next-remove-assign.md),
committed on the branch ahead of Task 1 (`d43b7ee`). Branch
`feature/remove-assign`, started from `6b9081c`, on the checked-out tree.
Decided with the user on 2026-09-19, while closing the specification gaps,
as its own small step ahead of closure conversion.

- `798eb8d` — every golden and runtime test that spelled `:=` is written as a
  setter send, while `:=` was still accepted, so the whole suite under both
  lowerings proved the two spellings answered the same: no `.toml` moved.
  The image wire-format fixture was regenerated in the same commit: its
  source spelled `:=` three times, so the source spans it records shifted by
  one to three bytes, and nothing else in the image differs.
- `5de9d2a` — the lexer refuses `:=` with a diagnostic naming the setter
  send, `TokenKind::Assign` is gone, and so are the parser's `:=` arm and the
  two guards that kept a unary loop off an assignment's target.
- The record, in the commit after it: frontend.md's deviation retired, the
  README row dropped, every design-document example respelled, and
  `bench_do.ns` written out in execution.md beside the other three throwaway
  sources, since the 2c plan's copy, an execution record, keeps its `:=`.

Not measured: nothing on the run loop's path changed, and the measurement
sources changed spelling only; all four throwaway sources were run from the
text in execution.md and print their recorded answers. `parse-corpus`
stayed at **210/0/1/0** and `run-corpus` at **6/0/205**, plain and under
both stress modes.

## M4 — Closure conversion (2026-09-20)

Plan: [ns-next-closure-conversion](superpowers/plans/2026-09-19-2344-ns-next-closure-conversion.md),
committed on the branch ahead of Task 1 (`2354182`), over the design decided
with the user on 2026-09-19 (`d31d40b`, refined by `4c323c7`). Branch
`feature/closure-conversion`, started from `7aaaf04`, on the checked-out tree
throughout — no worktree for the work itself, only throwaway ones for the
comparison binaries. Step 4 of M4; the design is
[execution.md](design/execution.md), "Closure conversion".

**Decisions**, all taken with the user on 2026-09-19 and unchanged by the
build ([execution.md](design/execution.md), "Decisions"):

- **A closure keeps its defining activation.** Only variable access moves to
  copies and vectors, because Newspeak's `enclosingActivation` and the
  debugger's "`[] in Foo bar`" need the link. Dropping it for blocks without
  `^`, as the JVM does, was rejected, as was keeping it behind a debugging
  flag, which a closure created without it could never recover.
- **A captured mutable variable is copied unless it is written after
  capture** — Primordial Soup's rule, plus a rule of ns-next's own for a write
  inside an inlined loop that also contains the capturing block, since an
  inlined loop's next iteration writes after this iteration's block was made.
- **One indirection vector per scope, as an ordinary `Array`**, as in Cog and
  Primordial Soup, rather than a box per variable; no inline small-vector
  representation for now.
- **The capture analysis is the optimized lowering's**, not the resolver's:
  only the compiler knows which blocks `control_flow::recognize` inlines.
- **A fallback closure keeps the by-reference model**, so that inlining stays
  unobservable and the common path pays nothing.
- **The reference lowering keeps the by-reference model as an interim
  oracle**, to be removed at some point, after which the recorded golden
  outcomes are how this is tested.

**What changed**, commit by commit:

- `17e92f8` — the capture goldens, now in `goldens/language/block/`, recorded on the unconverted tree,
  before any code changed, so that every outcome the conversion must preserve
  was pinned by a hand-derived answer first.
- `32b197f` — `compiler/capture.rs`: the analysis that classifies every local
  as a register, a copied value or a vector slot, and lists each real block's
  copied values. Nothing consumed it yet.
- `cef7851` — `ClosureData` carries `copied` and loses `parameters` and
  `home`; `CompiledCode` gains `copied_count` and `outer_reach`; a returning
  activation copies its registers into its reified frame only when its entry
  was marked; the wire format follows (`MakeClosure` retires tag 11 for 29,
  the closure record retires body tag 4 for 6, `copied_count` on a code
  record, and the decode checks for all of it).
- `cebbe84` — `fill_copied_values` writes straight from the object arena into
  the register window, so a block activation allocates nothing for it.
- `3e543e3` — `MakeVector`, `LoadVector` and `StoreVector` end to end, wire
  tags 30–32; nothing emitted them yet.
- `62d0c16` — the optimized lowering converts: `Layout` places a body's
  parameters, copied values, temporaries and vector register; `resolve_variable`
  is the one place a `Binding` becomes an access; `lower_fallback_send` keeps
  a fallback closure and everything nested in it by reference.
- `b10f38d` — the protective register copies are asked per register
  (`a_send_can_write`, `writes_register`) instead of per expression class,
  with a golden for the transitive write-only shape.
- `9c0fdc2` — regression coverage for the `inlined_depth` arithmetic two
  levels deep, as a golden and as two lowering tests, both checked against
  two mutations of the shipped code.

**One defect found while building, fixed at its source.** The capture
analysis recorded a *read* across a frame boundary as a need but not a
*write*, so a block that only assigns an enclosing scope's variable — and
every real block between it and the declaring scope — was handed no vector to
write through, and the shapes failed to compile
(`internal: a variable the capture analysis did not hand this block`). The
bookkeeping was extracted into `Walker::note_need` and the write path now
calls it too; `goldens/language/block/a_nested_block_that_only_writes.ns` pins all
three shapes. No recorded outcome moved, because the affected programs did
not compile before the fix.

**Measurement.** Four binaries — `7aaaf04`, `d804eaf`, `62d0c16` (the
conversion alone) and `9c0fdc2` (the head) — two sittings by the protocol,
eight sources, 320 timed data lines. **The head is level with `7aaaf04` on
every source**, no source entirely above in both sittings, and 6–19% below
`d804eaf`, entirely below in both. The conversion on its own is level with
`7aaaf04`, and the copy-narrowing is level with the conversion,
`bench_block.ns` included. `vm::run` stayed one inlined function and grew
from 4,878 to 5,700 instructions; no `vm::run::closure` split out on either
side, and no source paid for the growth in time. **`bench_block.ns`'s peak
working set rose about 2.6%** — 454.72–454.75 MB to 466.41–467.60 MB — and a
three-way measurement puts the whole rise on the conversion, with the
copy-narrowing neither adding nor removing any of it. The explanation, an
indirection-vector `Array` per activation of a block that writes a captured
local in an arena that reclaims nothing, is an inference from what changed
and not a measured attribution: no allocation profile was taken. See
[execution.md](design/execution.md), "What closure conversion moved".

Gates: `cargo fmt --all` clean; `cargo clippy --workspace --all-targets`
warning-free; `cargo test --workspace` green, and the same under
`NS_NEXT_STRESS_MOVE_OBJECTS=1` and `NS_NEXT_STRESS_CLEAR_CACHES=1`;
`parse-corpus` at **210/0/1/0** and `run-corpus` at **6/0/205**, plain and under
both stress modes. **No recorded outcome moved**: no golden `.toml`, no
`corpus/runnable.toml` row and no `tests/fixtures` outcome. Two artifacts did
change by design — the wire-format fixture `golden-image.bin` (1154 to 1176
bytes, the new closure record and `copied_count`) and the `disasm` snapshot
of `find:in:`, whose block now takes the sought value as a copied register
instead of a `LoadOuterLocal`.

## M4 — The moving collector (2026-09-20)

Plan: [ns-next-moving-collector](superpowers/plans/2026-09-20-1746-ns-next-moving-collector.md),
nine tasks over the design decided with the user on 2026-09-20
([memory.md](design/memory.md), "The shape: mark, compact, forward" onward).
Branch `feature/moving-collector`, started from `baf524d`, the merge of
closure conversion into `master`, on the checked-out tree throughout. Step 5,
the last numbered step of M4.

**What changed, task by task:**

- Task 1 (`89af88d`) — `Forwarder`'s mapping becomes a parameter (a
  `Rotation` for the stress mode `MOVE_OBJECTS`, a forwarding table for the
  collector), and `trace.rs` stops being debug-only, since the collector
  needs the same edge enumeration in every build.
- Task 2 (`f2d7ff7`, `4ea5375`) — mark bits (`heap/mark.rs`, one `Vec<u64>`
  per arena, one bit per slot) and a marker: a second `Tracer` beside
  `Forwarder` that sets the bit and pushes onto an explicit work list where
  it was clear, iterative because the graph's depth is the program's to
  choose.
- Task 3 (`b55249a`, `42720a0`) — compaction and forwarding: one pass over
  the mark bits builds the forwarding table as a running destination index,
  one slides the live slots forward and truncates, one rewrites every handle
  through it; both arenas and one forwarding pass per collection, since a
  closure holds a frame and a frame holds objects. `World::collect` is the
  one entry point, called by `Interpreter::collect_now`, the trigger's
  request path and the stress mode `COLLECT_HEAP`.
- Task 4 (`83168c0`) — the canonical symbol table becomes weak: after
  marking and before compaction, an entry whose object is unmarked becomes
  `None`, and the rest are forwarded like everything else.
- Task 5 (`1b6b39f`) — the retention gate: `heap_statistics` answers live
  and occupied slots per arena, so a program that discards `n` closures is
  pinned back at its starting size and one that keeps `n` closures is pinned
  keeping `n` frames — false retention, which no other gate can see.
- Task 6 (`9b82810`, `60485d5`) — the trigger: `push_object` and `reify`
  already hold the arena's length, so each compares it against a limit and
  sets the safepoint request when it is reached, rather than counting
  allocations. After a collection each arena's limit becomes
  `max(4096, live * 2)`, so a small program — under the 4,096-slot floor —
  never collects at all.
- Task 7 (`e4b7744`, `0bc28c8`) — `NS_NEXT_STRESS_COLLECT_HEAP`, the third
  stress mode and third gate: collects at every safepoint, paced by heap size
  like the stress mode `MOVE_OBJECTS`, so a missed root is killed at the
  earliest possible moment and the recorded outcomes catch the difference.
  `run-corpus` already ran every listed module from source and as a built
  binary, under both lowerings (`CLAUDE.md`, "Working in this repository"); that
  existing built-binary path now also runs under this gate.
- Task 8 (`16be8e8`) — `bench --collector-statistics`, printed the way
  `--cache-statistics` already is: collections, total pause and longest
  pause, then live objects and live frames.
- Task 9 (this entry) — the measurement, against `baf524d` and `d804eaf`,
  and the documents.

**Measurement.** Two sittings by the protocol, eight sources, every binary
built through `RUSTFLAGS` with `+crt-static` and the function-alignment pin.
`vm::run` stayed one function, 5,732 instructions against 5,700 at closure
conversion. **Peak working set is the point of the step**: `bench
--iterations 10` on `bench_block.ns` falls from 228.8 MB at `baf524d` to
5.6 MB at the head, level with `bench_loop.ns` and `bench_send.ns`, which do
not move. **Seven of the eight sources are level with `baf524d`** (means spanning
−2.1% to +2.9%) **and 5.3–18.0% below `d804eaf`.** Six of the seven overlap
the baseline's group in both sittings; `bench_newarg.ns`, the narrowest at
+2.9% pooled, is entirely above `baf524d` in the second sitting and
overlaps it by only 0.01 ms in the first, and collects second most often of
the eight, 107 times.
`bench_loop.ns`, `bench_send.ns` and `bench_megamorphic.ns` report zero
collections and are exactly the three whose throughput does not move — the
recorded expectation named the first two in advance, and `bench_megamorphic.ns`
fits the same pattern. **`bench_block.ns` is not
level: +12.2% against `baf524d`, the one source whose pooled groups do not
overlap in either sitting and the only one beyond a couple of percent**,
still 5.3% below `d804eaf`. It is the only source that allocates
a closure per iteration, so the only one that collects enough to show: 269
collections, 15.479 ms total pause, 0.202 ms longest, over
`bench --iterations 10`. Pause accounts for roughly 1.4 ms of the 2.46 ms
the head adds per round; the rest is unexplained ([the issues](issues/README.md)).
See [execution.md](design/execution.md), "What the moving
collector moved", and [memory.md](design/memory.md), "How the collector is
measured", for the full tables.

Gates: `cargo test --workspace` green (813 tests passing, one ignored);
`parse-corpus` at **210/0/1/0** and `run-corpus` at **6/0/205**. The full
stress-mode and clippy gates were run task by task as each was committed
(tasks 1–8); this entry is documentation only, over code none of it changes.
No recorded outcome moved.

## Leaf inlining (2026-09-21)

Plan:
[ns-next-leaf-inlining](superpowers/plans/2026-09-21-2107-ns-next-leaf-inlining.md),
six tasks. Branch `feature/leaf-inlining`, started from `a44f155` on
`master`, on the checked-out tree throughout. The first part of step 6, the
core library in Newspeak over a VM mirror, and sequenced ahead of the rest of it
([core-library.md](design/core-library.md)): once the library is Newspeak
over a VM mirror, every arithmetic operation in it is a send, so the fast
path has to exist before the rewrite rather than after.

**What changed, commit by commit:**

- `a9f96ce` — `recognize_integer_binary` (`compiler/control_flow.rs`), the
  arithmetic counterpart to `recognize`, answering an `IntegerOperation` for
  the nine binary integer selectors behind the same `is_ordinary_send` gate.
  `/` was left out because an integer had no `/` primitive then; it stays
  out, since an integer's `/` can answer a `Fraction`.
- `af806d7`, `aab58eb` — `Instruction::IntegerBinary`, wire tag 33, and a
  round trip over every `IntegerOperation` through the image format.
- `0a39616`, `12d98a2`, `8e4c1e6` — the VM arm and the lowering. The arm
  computes or declines and raises nothing; the lowering emits the
  instruction, an unconditional `Jump` past the fallback, and the ordinary
  `SendPublic` as the fallback, which carries a call site of its own.
- `1e236a4`, `f1485ab` — the goldens: `goldens/library/number/integer/` for the fast
  path beside the two ways the guard declines on ordinary values and floor
  division on the fast path, and `goldens/library/number/integer/` pinning that a zero
  divisor still carries the primitive's own message.
- This entry — the measurement and the documents.

**Measurement.** Two sittings by the protocol, eight sources, both binaries
built through `RUSTFLAGS` with `+crt-static` and the function-alignment pin,
the baseline `a44f155` in a throwaway worktree. `vm::run` stayed one
function: 5,732 instructions at the baseline — the same figure recorded at
the moving collector — and 5,866 at the head, the `IntegerBinary` arm's 134.
**Every one of the eight sources is faster, by 11.5% to 31.0%, and every
after-group lies entirely below its before-group in both sittings**:
`bench_loop.ns` −31.0%, `bench_megamorphic.ns` −30.0%, `bench_send.ns`
−26.3%, `bench_new.ns` −20.1%, `bench_do.ns` −17.8%, `bench_new2.ns`
−16.9%, `bench_newarg.ns` −14.1%, `bench_block.ns` −11.5%. The expectation
was recorded before any binary was built, and it was right at its ends and
wrong in its middle: it named `bench_loop.ns` as the largest gain and
`bench_block.ns` as the smallest, both of which held, but it predicted
3–5x smaller magnitudes throughout and put the whole "small" group — which
landed at 11.5–20.1% — below a "moderate" group that came out at 17.8–30.0%. Its premise was the error —
it assumed an instantiation dwarfs three arithmetic sends, and the numbers
say the two are of the same order. What the ordering does track is the share
of a source's per-iteration sends the step removed, discounted by how
expensive the ones left behind are; `bench_block.ns`, which keeps a method
activation, a closure allocation and a block activation, is the extreme.
See [execution.md](design/execution.md), "What leaf inlining moved", for the
tables and for what is left unexplained.

**A known cost.** A successful operation also executes the unconditional
`Jump` past the fallback, so the hot path is two dispatches where one would
do. It does not show above the noise — `bench_loop.ns` removed 33% of its
per-iteration sends and gained 31.0%, which is the tightest the suite gets;
dropping the `Jump` is in [the issues](issues/README.md).

Gates: run task by task as each code commit landed, and green at `f1485ab`,
the branch's last code commit — `cargo test --workspace`, `cargo clippy
--workspace --all-targets` clean, `parse-corpus` at **210/0/1/0** and
`run-corpus` at **6/0/205**, the stress modes included. This entry changes
Markdown only, so none of them was re-run for it. No recorded outcome
moved.

**Carried forward, reviewed and deliberately not fixed.** The whole-branch
review triaged each of these and judged none of them worth holding the merge
for; they are recorded because a reviewed decision to leave something is worth
more to a later reader than the silence that usually replaces it.

- **`lower_cascade` does not route through `lower_send`**, so a cascade such as
  `x + 1; + 2` keeps ordinary sends for its integer leaves. Behaviour is
  identical; only the optimization is missed. Widening it means reworking the
  cascade's shared receiver register, which is why it was not done here.
- **The aliasing test hardcodes register 0** for the local it watches, with a
  comment saying why that is the register. Deriving it from the emitted
  `StoreLocal` would make the test self-describing; as written it fails loudly
  rather than silently if the layout ever changes.
- **No unit test pins the two patched jump targets.** The four `insta`
  disassembly snapshots pin them exactly, and `patch_target`'s `unreachable!`
  makes a missing arm loud rather than silent, so this is coverage breadth.
- **The image round-trip fixture exercises `Add` only.** The tag mapping itself
  is covered for all nine operations by `every_integer_operation_tag_round_trips`;
  the instruction's other fields do not vary per operation.
- **The standalone opcode-tag test duplicates the line added to
  `instruction_tags_are_fixed`**, and reaches for a fully-qualified path where
  the file glob-imports the module.
- **`bench_megamorphic.ns` removed the largest send share (42%) and did not gain
  the most.** The discount model in "What leaf inlining moved" accommodates it —
  the sends it keeps are megamorphic and so dearer — but that discount has no
  independent measurement, which leaves the model as stated unfalsifiable on this
  row.
- **"The only earlier step to clear it across its whole suite was 3b"** is true
  for a step measured against its own baseline; several cumulative comparisons
  against `d804eaf` also show every source entirely below in both sittings.

## The core library over a VM mirror (2026-09-22)

Plan:
[ns-next-kernel-over-vm-mirror](superpowers/plans/2026-09-22-0107-ns-next-kernel-over-vm-mirror.md),
sixteen tasks over nine decisions taken with the user on 2026-09-21 and
2026-09-22 ([core-library.md](design/core-library.md), "The core library as
Newspeak source over a VM mirror"). Branch `feature/kernel-over-vm-mirror`,
started from `3b20a63` on `master`, on the checked-out tree throughout. The
first of step 6's three remaining plans.

**What changed, commit by commit:**

- `ad4fb25` — `VmMirror`, a builtin class with builtin class tag 14, whose
  method table carries every leaf as one row of `builtins/primitive.rs`'s
  `MIRROR`, and its one instance, created at bootstrap.
- `0e5f7bd` — `crates/ns-runtime/core-library/Kernel.ns`, resolved by
  `resolver::resolve_kernel`, the only resolver that records
  `Binding::MirrorSend`; the bootstrap fills the builtin class objects it
  built as placeholders from the kernel's nested classes and instantiates
  `Kernel vmMirror:` with the mirror.
- `0d793b0`, `16404d2` — `Instruction::SendMirror`: a mirror send's literal
  `ifFail:` block lowered inline, with no fallback send and no wire tag
  ([compiler.md](design/compiler.md), "Mirror sends").
- `61ffd15` — primitive methods: a kernel method whose body only forwards
  runs its row's leaf in `act` without an activation, under both lowerings,
  and `NS_NEXT_NO_PRIMITIVE_METHODS=1` to measure without them
  ([dispatch.md](design/dispatch.md), "Primitive methods").
- `8624e4d` to `da8cbe6` — one family per commit: `Object`; `Boolean`, with
  `True` and `False` now under it; `Integer`; `Float`; the text classes; the
  collections; `Block`; `Platform`.
- `8f82a30` — the per-class primitive lists and the pass-over a failing
  primitive took are gone, and the one observable difference is pinned.
- `5e13ebd` — `build` refuses an entry only the core library answers, since
  its entry check now stops at the first builtin level.
- `97bf398`, `6be9b8b` — the measurement and the documents; `7c50de3` — the
  whole-branch review's fixes, among them a test that every kernel method is
  a recognized primitive method named after its row.

**Measurement.** Two sittings by the protocol, eight sources, against
`404ece6`, the merge of leaf inlining, and `d804eaf`, every binary built
through `RUSTFLAGS` with `+crt-static` and the function-alignment pin.
**With primitive methods the move cost nothing measurable: −4.5% to +2.1%
against `404ece6`, no group entirely above in either sitting**, and 24.7% to
40.2% faster than `d804eaf`. Without them, on the same binary, the three
sources named in advance were clearly slower — `bench_megamorphic.ns`
+23.6%, `bench_block.ns` +21.3%, `bench_do.ns` +5.5% — which is what the
primitive methods recover. Start-up is 0.5 ms slower, the kernel's parse,
resolution, compilation and instantiation. `vm::run` grew from 5,866 to
6,385 instructions and stayed one function. See
[execution.md](design/execution.md), "What the core library's move cost",
for the tables and what is left unexplained.

**One observable difference, decided (Decision 9).** A builtin subclass's
own `doesNotUnderstand:` is now passed by, as §5.10 says: a declining leaf's
failure block sends `super …`, which ends in `Object`'s handler rather than
continuing the receiver's lookup. No golden had pinned the old behaviour;
`goldens/library/builtin-subclass/a_builtin_subclass_handler_is_passed_by_as_section_5_10_says`
pins the new one ([core-library.md](design/core-library.md), "The one
observable difference"). No other recorded outcome moved.

Gates, at `7c50de3`: `cargo test --workspace` green (868 tests passing, one
ignored), also under each of the three stress modes; `cargo clippy
--workspace --all-targets` clean; `parse-corpus` at **210/0/1/0** and
`run-corpus` at **6/0/205**, under each stress mode too.

## `Top`, `Value` and the value semantics (2026-09-23)

Plan:
[ns-next-value-and-top](superpowers/plans/2026-09-22-2112-ns-next-value-and-top.md),
eight tasks over the decisions taken with the user on 2026-09-22, the central
one being that a value object has no observable identity: a value may be
copied across an actor boundary, so its equality and hash are derived from
its state and its identity method is a send of `=`. Branch
`feature/kernel-over-vm-mirror`, on the checked-out tree throughout. Step 6's
first plan gave the core library the specification's *dispatch*; this one
gives it the specification's *object model*
([core-library.md](design/core-library.md), "What exists";
[object-model.md](design/object-model.md), "The builtin classes").

**What changed, commit by commit:**

- `0443ab9` — `crates/ns-runtime/kernel/` is `crates/ns-runtime/core-library/`,
  since `kernel` named only the bootstrap phase that installs it, and every
  nested class of `Kernel.ns` says `public`: §6.3.1 defaults a member to
  protected, which would leave a kernel class unreachable from any other
  module.
- `df2573e` — `Top`, `Value` and `Number`, and with them §3.2's and §3.1.1's
  hierarchy. `BuiltinClass::ALL` is a wire-tag order and no longer a
  superclass order, so the bootstrap fills the placeholders in `fill_order`,
  sorted by depth below `Top`.
- `7e28e3f` — `Top` is refused wherever an artifact names a class, as the
  mirror's tag is: §3.2 lets only `Object` name it, so no source module can
  and no image may either ([image-format.md](design/image-format.md)).
- `1292937` — the builtin value classes hash by their value rather than by
  identity, which §3.1.1 requires of anything a copy must hash like.
- `51db735`, `9360623`, `f08254b` — the derivation: `builtins/value.rs`
  answers a value's equality and hash from its state without ever sending,
  four new `MIRROR` rows carry it, and `Value` declares `=`, `hash` and
  `==` over them with a Newspeak fallback for what the leaf declines.
- `b7ea3f7`, `7609458` — §3.1.1's two conditions, refused where an instance
  comes into being: a mutable slot below `Value` means no instance, and a
  slot of a value may hold only a value
  ([object-model.md](design/object-model.md), "A value object's two
  conditions").
- `cd486b0` — the measurement below.
- The fix below: a value's state is the slots its classes declare, so a
  nested class's hidden cache slot is no longer compared or hashed.

**Measurement.** Two sittings by the protocol, eight sources, `7609458`
against `7da04cb` -- the last commit of the work against this branch's head
before it started, which is documentation only, so its tree is the code as it
stood before. The value-state fix below came after the figures were taken and
touches no path any of the eight sources runs, so they stand for the head.
**Seven of the eight are
level: −0.7% to +1.9%, inside the scatter those sources show between builds
of the same tree.** `bench_new2.ns` is **3.6% slower**, all three head builds
above both baseline builds in both sittings; it was one of the three sources
the expectation named, but the two others that run the same initializers are
level, so the per-store check alone does not explain it. `vm::run` grew from
6,389 to 6,506 instructions and stayed one function, with
`instantiate::check_value_slot` inlined into its `InitializeSlot` arm.
Start-up did not move measurably. See
[execution.md](design/execution.md), "What `Top`, `Value` and `Number` cost",
for the tables and what would recover the 3.6%.

**A protocol finding.** `bench_block.ns` spreads 16% between builds of the
same tree, with the function-alignment pin in place and each build stable to
about 1% -- found because the first pairing put it 13.4% *faster* at the head,
which nothing the change touches could explain. Five builds, two of the
baseline and three of the head, land at five separate levels that straddle the
commit boundary. On that source one build per commit measures the build, not
the commit; the protocol paragraph in
[execution.md](design/execution.md), "What removing the re-entries moved",
now says so.

**What is enforced.** The slot half of §3.1.1's second bullet — no mutable
slot, and no slot holding a non-value — is refused where an instance comes
into being, which is every instance of every class, whether its class came
from source, from a nested declaration or from an image. The other half —
a value's enclosing objects are values, and its class defines no `==` —
came with mixin application and "The value conditions" below. What is
still unchecked is listed in [the issues](issues/README.md).

**One defect, found while writing that section up and fixed the same day.**
A value class that declares a nested class compared wrongly
once the nested-class accessor had run: the hidden cache slot is a field
like any other, both the derivation's walk and `valueSlotCount:` counted it,
and each instance's own class object lands there — so `valueEquals:` sent
`=` to two different class objects and answered false for two values built
from the same arguments, at exit status 0. **The rule now is that a value's
state is the slots its classes declare and nothing else**, computed once per
application (`MixinApplication::declared_slots`, beside `nested_slot` and
`inherits_value`) and read by both Rust walks and both reflective leaves
through one wrapper, so the leaf and the Newspeak fallback cannot disagree
about which slots exist or in what order.
`goldens/library/value/a_values_nested_class_is_not_part_of_its_state.ns` and two
unit tests beside the walks pin it, the one-sided and the inherited case
included ([core-library.md](design/core-library.md), "A value's state is the
slots its classes *declare*").

**The final whole-branch review found five things, all fixed on
2026-09-23** (`7acba07`, `7cf2e60`, `35fa443`, `c8999e4`, `aca24f7`,
`9955fc1`). `Float>>=` is class-tight, so `1.0 = 1` and `1 = 1.0` both
answer `false` and the leaf's class-first rule and `Float`'s own `=` are
one rule again — the ruling that made the numeric tower needed, built
by the kernel's numbers sub-project ("The kernel's numbers sub-project"
below). `Value`'s own application carries `inherits_value`, since §3.2's
"subclass of" is inclusive, so `Value new = Value new` and a slot holding
a `Value new` no longer disagree. Both value walks charge their node
budget when a node is *pushed*, which bounds the work vector by the budget
rather than by the heap. The documents no longer claim more of §3.1.1 than
is enforced. And both refusals name the factory the program sent. Two
goldens moved, both recorded by this branch:
`a_value_has_no_identity.ns`'s `Float/Integer` line from `true true` to
`false false`, and `value_hashes_follow_value_equality.ns` gained a
`Float/Integer` and an `Integer/Float` `cross:` line, each `false false`.

**Gates, at this branch's head** — not at `7609458`, since the value-state
fix above is code and tests: `cargo test --workspace` green, **892 tests
passing and one ignored**, also under each of the three stress modes;
`cargo clippy --workspace --all-targets` clean; `parse-corpus` at
**210/0/1/0**; `run-corpus` at **6/0/205** in all four lanes. Every commit
from `7609458` on has seen the per-commit group, and the end-of-batch group
was re-run at the head.

## Mixin application (2026-09-23)

Plan:
[ns-next-mixin-application](superpowers/plans/2026-09-23-0936-ns-next-mixin-application.md),
eight tasks. Branch `feature/mixin-application`, off `master` at `b8586d5`,
on the checked-out tree throughout. The user asked for §3.1.1's conditions
to be enforced strictly, and one of them is that a value's enclosing objects
are values; a module can be a value only if it can be declared one, which
SOMns writes as a mixin application (`class Kernel vmMirror: vmMirror =
Object <: Value (`). So `<:`, a recorded deviation since Milestone 1, came
first, as a language feature in its own right, and **what it unlocks is
§3.1.1's enclosing-object condition, which the value conditions enforce**
("The value conditions" below). The design is
[object-model.md](design/object-model.md), "Mixin application".

**What changed, commit by commit:**

- `79ff94d` — the parser: `<:` is one lexer token, and
  `class C = S ms <: M1 m1 <: … ( … )`, or the same ending in `.`, parses into
  `ClassDeclaration::mixin_applications`, each clause by the superclass
  clause's own parser ([frontend.md](design/frontend.md), "Grammar").
- `3072338`, `2bac054` — the resolver resolves each clause's message in the
  declaration's factory scope, the compiler compiles one message body per
  clause, and `nested::build_applied_levels` builds one class level per
  clause, for a root class and a nested one alike: the named class's mixin
  over the level below, with the named class's enclosing object and
  declaring class (§6.2). A nested declaration's `<:` receivers are evaluated
  in its superclass clause's activation, which answers
  `{superclass. mixin…}`, so no step, frame kind or opcode was added for them.
- `b653ab1`, `76e6dc8` — initialization: every clause message is evaluated
  with the applying class's factory arguments, its selector checked against
  the named class's primary factory, and each `mk` just before `Mk`'s
  initializer runs, following §6.2's text and matching SOMns: `ms`, `S`'s
  initializers, `m1`, `M1`'s, …, then `C`'s own. The first version evaluated
  every message on the way up; the review caught the order against §6.2's
  "Then, *m* is evaluated", and the fix defers each message to the descent
  (`Instantiation::deferred`).
- `b7fbdcd` — the image format: a mixin row carries its clauses, a class
  record names its mixin by a tagged reference (`MIXIN_ROW`,
  `MIXIN_BUILTIN`), so the class-record tag 5 is retired for 7, a root
  class's levels are rebuilt from the root-class section and named by
  `CLASS_ROOT_LEVEL` (class tag 3), and a clause message's frame is
  `FRAME_MIXIN_APPLICATION_MESSAGE` (6). A level whose clause named a builtin
  carries no enclosing object or declaring class, which keeps `Kernel` and
  the VM mirror out of every image ([image-format.md](design/image-format.md),
  "Sections", "Verification").
- `fc08231`, `816f635`, `d89e503` — `goldens/language/class/mixin/`, a new category of ten
  goldens, each derived from §6.2 before it was run, and
  `goldens/language/class/mixin/spec_6_2_a_mixin_application_derives_a_class` is no longer
  `skipped`.
- `0178c2a`, `3089766` and the documentation after them — the whole-branch
  review's fix pass: three more goldens for configurations the review probed
  and found right (a class nested in an applied mixin reaching two `outer`
  hops out, one mixin applied twice in one chain, and a mixin whose own
  declaration has `<:` clauses), and `verify_mixins` refuses a clause without
  arguments that carries a message body
  (`UnexpectedMixinApplicationMessage`).
- the fourteenth golden, `mixin_module_declares_itself_a_value`, pins the
  rule the user made explicit afterwards: a module declares itself a value
  with `= Object <: Value`, and a second instance of its class is `=` and
  `==` to it and hashes alike.
- `6e6483d`, `5cc96e8`, `33849e1`, `11c25c3` — the measurement, the
  regression it found and its fix, below.

**Measurement.** The first measurement found a program with no `<:` paying
for it: instantiation 2.1–5.6% slower and nested-class creation 9.3%, every
head build above every base build, because the grown walk functions had
pushed `check_factory_arity`, `clause_message_body` and `argument_list` out of
line and the unboxed applied clause had moved `ClassData.application`. The
controller ruled it fixed before the documentation, since performance comes
first and the plan had promised that a declaration without `<:` takes the
path it took before. `5cc96e8` restored the ordinary paths plus one test per
level, moved the `<:` machinery into cold helpers and boxed the clause.
Measured again against `b8586d5`, three builds a tree and three sittings,
all ten sources are within the protocol's noise, −2.2% to +1.4%; four
instantiating sources sat 0.5–1.4% above the base in every build and
sitting, a difference whose cause is not isolated ([the issues](issues/README.md)). `vm::run` is 6,508 instructions in both trees and one function. See
[execution.md](design/execution.md), "What mixin application cost".

**Gates.** Every commit that changed code or tests saw the per-commit group.
At the branch's final state the whole end-of-batch group ran at `cf09d95`, the last commit that changed code or tests:
`cargo test --workspace` had all 39 test results ok plain and under each of
`NS_NEXT_STRESS_MOVE_OBJECTS=1`, `NS_NEXT_STRESS_CLEAR_CACHES=1` and
`NS_NEXT_STRESS_COLLECT_HEAP=1`; `run-corpus` reported "ran 6, failed 0, skipped
205" plain and under each of the three; and `parse-corpus` reported "parsed
210, failed 0, expected-fail 1, stale 0".

## The value conditions (2026-09-24)

Plan:
[ns-next-value-conditions](superpowers/plans/2026-09-23-2252-ns-next-value-conditions.md),
eight tasks. Branch `feature/value-conditions`, off `master` at `4fa3036`,
on the checked-out tree throughout. It enforces all four conditions of
§3.1.1's second bullet strictly — a value's slots are immutable, they hold
values, its enclosing objects are values, and its class inherits `Value` and
does not define `==` — where the `Top`/`Value` plan had refused only the
slot half, and it adds the root rule, which closes the root-clause gap the
mixin-application branch recorded. The design is
[object-model.md](design/object-model.md), "A value object's four
conditions" and "Mixin application", "The root rule".

**Decisions, each taken with the user:**

- **Strict enforcement of every condition** (2026-09-23), in the order the
  design gives, each step leaving the suite green.
- **`Kernel` and the VM mirror are values, as in SOMns** (2026-09-23):
  `Kernel.ns` is `= Object <: Value` and the mirror's class sits below
  `Value`, so every builtin value class passes the enclosing-object condition
  by construction and the mirror is a value by the ordinary rule.
- **The root rule** (2026-09-23): a module's root may name only `Object` or
  `Value`, or write `Object <: Value`; every other root clause is a defect.
  The encoder refuses such a root, and the decoder a root section the rule
  forbids. Since 2026-09-30 the resolver refuses it ("The root rule is a
  resolve error" below).
- **Every golden declaring a value class inside an ordinary module becomes a
  value module and keeps its outcome** (2026-09-23), the rule decided for the
  two `class Text = String new` goldens, extended to every such module.
- **The two class conditions are decided cold and refused at instantiation**
  (2026-09-24), changed from the plan's refusal at creation because §2.3's
  own example creates a `String` subclass enclosed by a mutable object and
  never instantiates it (`goldens/language/class/nesting/spec_2_3_superclass_of_a_nested_class.ns`,
  which passes as transcribed). Decided where, though, differs between the
  two: the enclosing-object condition at class-object creation, from
  `nested::after_clause`; the identity-method condition, moved by Task 6b's
  follow-up fix, once per application, from `Mutator::apply_mixin` -- which
  is what let it cover a module's root, since `apply_mixin` builds the
  root's application too, while `after_clause` never runs for one.

**What changed, commit by commit:**

- `ccbade3` — the root rule: the resolver binds no root clause receiver,
  `build_root_mixin` records a `RootClauseDefect`, `apply_mixin` folds it and
  the mutable-slot refusal into one `instantiation_refusal`, and
  `decide_instantiation` refuses it; the encoder and the root-section reader
  refuse it too. Ten goldens under `goldens/language/module/root_*`.
- `f764090` — `Kernel` is `= Object <: Value`, its `Value` level built with
  `build_applied_levels` like a user root's, and its root mixin with
  `build_root_mixin`; the mirror's class moves below `Value`.
- `4d27244` — every golden and inline test module declaring a value class
  declares itself a value, the transcript read where it is used or the
  module's methods moved into a nested `Script` class that is no value; no
  recorded outcome moved.
- `16f9658`, `52f5f1b` — the mutable-slot check covers the whole chain,
  since a `<:` clause can put `Value`'s level below a class with slots
  (`first_mutable_slot`).
- `82aebc7` — a value class that defines `==` below `Value` is refused
  (`MixinApplication::identity_method`), a level a `<:` clause adds
  included.
- `24027e3`, `b4bcf61` — the enclosing-object condition, over every level of
  the class chain with an early stop at a class already checked, decided in
  `interpreter/value_class.rs` from `after_clause`, recorded on the class
  object (`ClassData::value_class_refusal`) and refused, with the identity
  method, at instantiation. `goldens/language/class/nesting/nested_override.ns`, which
  instantiated a `String` subclass enclosed by a mutable object, starts its
  overriding slot at `OrderedCollection` instead; its recorded outcome did
  not change.
- `b998e3a`, `2d9c089` — the review's fix: the early stop reads the
  stopped-at class's own recorded refusal and inherits it, since a refused
  class still exists; and a decoded class object's verdict is recomputed on
  load, in a pass of its own after every application is installed, so a
  snapshot of a refused value class decodes refused.
- this entry's commit — the documents.
- **Task 6b, follow-up fix** — the no-identity-method condition moves from
  `ClassData::value_class_refusal` (decided at class-object creation, which a
  module's root never reaches) to `MixinApplication::instantiation_refusal`
  (decided once per application by `Mutator::apply_mixin`, which the root's
  application goes through like any other), closing the root gap this
  milestone entry used to record as a known gap. A golden and an image
  round-trip test pin a value module whose root defines `==`; every other
  recorded outcome held.
- **The final review's fixes.** `df2e5f8`: a refusal inherited through the
  early stop keeps the level its own verdict names, rather than renaming it
  after the class the walk stopped at, so a fault passed on over two levels
  still names the faulty level
  (`goldens/library/value/a_value_two_levels_below_a_refused_value_class_names_the_faulty_level.ns`,
  new; no recorded outcome moved). `946d45f`: the root-section reader
  refuses a section naming no superclass (`DecodeError::RootWithoutSuperclass`),
  and the encoder refuses to write one. `7a7d537`: comment corrections.
  `fbf7a2f`: `decide_instantiation` tests for a class's refusal instead of
  cloning it, and both refusal errors are out of line and cold. The commit
  after it records the re-measurement.

**Measurement.** Against `4fa3036`, over three sittings and three layouts per
tree (varied with `-C metadata`, because three plain builds of one tree were
the same binary), six of nine sources are level (−0.6% to +0.6%),
`bench_newvalue.ns` is 3.3% faster, start-up did not move, and `vm::run` is
6,507 instructions against 6,508. `bench_block.ns` measured 4.5% slower and
`bench_new.ns` 2.2% slower, every head layout above every base layout in
every sitting. See
[execution.md](design/execution.md), "What the value conditions cost".

**Re-measured after the review's fix** (`fbf7a2f`, six sittings, the base,
the head before the fix and the head after it in three layouts each):
`decide_instantiation` is 371 instructions, below the base's 441 (503 before
the fix). `bench_new.ns` is level, +0.2% pooled, and the head before the fix
measured the same, so the earlier +2.2% did not reproduce in this session and
the fix is not what closed it. `bench_block.ns` is still slower and the fix
did not touch it: +4.4% against the base's two `-C metadata` layouts, +6.9%
pooled with the base's plain build, a fast layout outlier in this session.
A control for the seeded `==` symbol was run and refuted it: a base seeded
with `==` measures like the base, and the head stays 4.3% above it. What is
left of the 4.4% is in [the issues](issues/README.md).

## The predefined classes as accessors on `Object` (2026-09-24)

Plan:
[ns-next-object-class-accessors](superpowers/plans/2026-09-24-2058-ns-next-object-class-accessors.md),
five tasks. Branch `feature/object-class-accessors`, off `master` at
`2825ec9`, on the checked-out tree throughout. §3.2 has `Object` provide
"accessors for predefined classes and objects, such as the classes of the
built-in literals (5.1) e.g., `String`", so a bare `String` no enclosing
declaration declares is §5.7's `self String`; ns-next loaded it as a
constant instead (`LoadBuiltinClass`), which a class inheriting a member of
that name could not override. The design is
[core-library.md](design/core-library.md), "The predefined classes are
accessors on `Object`", and [dispatch.md](design/dispatch.md), "Binding
variants" and "Primitive methods".

**Decisions, each taken with the user on 2026-09-24:**

- **An accessor for every name a program could reach**, `Object` to
  `Block`, fifteen in all, wider than both references; `Top`, the mirror's
  class and `Platform` get none.
- **`public String = ( ^outer Kernel String )`**: the `outer Kernel` is
  required, since inside `Object` a bare `String` would find `Object`'s own
  accessor and recurse.
- **A fast path answers the accessor without an activation**:
  `MixinMethod.primitive` became `fast_path: Option<MethodFastPath>`, with
  `Mirror(row)` as before and `BuiltinClass(kind)` new, recognized only in
  `Kernel.ns` and read by `act` on every send.
- **`LoadBuiltinClass` and its wire tag 2 are retired**, never reused.
- **The mirror's capability lock moves** from "no bare name resolves to it"
  to "`Object` declares no accessor for it or for `Top`", pinned by a test.

**What changed, commit by commit:**

- `c7af140`, `405aa58` — the design, and the correction that the accessor
  reaches the kernel through `outer Kernel`.
- `f585fd3` — the plan.
- `0190230` — `Kernel.ns`'s `Object` gets its fifteen accessors;
  `MixinMethod.fast_path` and `MethodFastPath` replace `primitive`;
  `ResolvedModule.kernel` confines recognition to the kernel; the recognizer
  refuses `Top` and the mirror's class; `act` answers `BuiltinClass` without
  an activation. `interpreter/kernel.rs`'s
  `objects_class_accessors_are_exactly_the_nameable_builtins` pins the set,
  and `crates/ns-runtime/tests/object_class_accessors.rs` the recognizer.
- `2255b4b` — a `super`-prefixed inheritance-clause receiver lowers to a
  real super send in both lowerings (§6.1), which the next commit needed:
  `super Object` had reached the builtin through the fallback it removes.
  Accepted by the controller; it closes the known gap `dispatch.md`
  recorded. One new golden.
- `8a2ca74` — the resolver binds a name no enclosing declaration declares
  `LexicalSend { depth: 0 }`, in method bodies and nested clauses alike;
  both lowerings emit `UnresolvedIdentifier` for an unbound name; the
  recognizer refuses `Platform` too. Six new goldens; no existing recorded
  outcome moved, and `run-corpus` stayed at ran 6 / failed 0 / skipped 205.
  `tests/fixtures/golden-image.bin` is regenerated: its nested class's
  `Object new` clause now sends `Object`, which adds that symbol.
- `697b94f` — `Instruction::LoadBuiltinClass` and
  `instantiate::builtin_kind_from_name` are deleted, and opcode 2 joins
  `RETIRED_OPCODES`.
- this entry's commit — the documents.

**Measurement.** No fixture under `benchmarks/micro/` names a builtin in its
loop, and all of them are level against `2825ec9` within layout noise
(`bench_block.ns` and `bench_do.ns` read 2–4% faster only because the base's
two `-C metadata` layouts are slow); start-up is level. A throwaway loop that
names `Array` and `OrderedCollection` each iteration is 1.5% slower, about
1.4 ns per class-accessor send against the old constant load, and `vm::run`
grew from 6,507 to 6,626 instructions, still one function
([execution.md](design/execution.md), "What the class accessors cost").

## `True` and `False` in Newspeak (2026-09-24)

`True` and `False` implement their whole protocol as ordinary `Kernel.ns`
methods, one per branch, as SOMns's, Primordial Soup's and Newspeak on
Squeak's kernels do, and no longer reach the VM mirror: the ten Boolean
rows of `MIRROR`, `BooleanPrimitive`, `builtins/boolean.rs` and
`Continuation::Truthy` are gone ([core-library.md](design/core-library.md),
"`True` and `False` are quick methods";
[plan](superpowers/plans/2026-09-24-2320-ns-next-boolean-quick-methods.md)).
This is the Boolean half of "Real bodies for control flow and `do:`"
([core-library.md](design/core-library.md)), built ahead of the rest;
`whileTrue:`, `whileFalse:` and `do:` stayed leaves until those bodies
were built (2026-10-27), and `value` is one still.

Four decisions, taken with the user on 2026-09-24:

- **The Boolean family moves now**, the loops later, as decision 7 of the
  kernel move said for them.
- **Quick methods keep the depth count agreeing.** The kernel compiler runs
  a body that is `^true`, `^false`, `^nil`, `^<parameter>` or
  `^<parameter> value` without an activation (`MethodFastPath::Constant`,
  `Parameter`, `ValueOfParameter`), as Squeak's and Cog's quick methods,
  so the reference lowering's `SendInlinable` of `ifTrue:` still counts
  none where the optimized lowering inlines it.
- **`and:`, `or:`, `&` and `|` do not coerce**, as in every prior-art
  kernel: `true and: [3]` answers `3`, under both lowerings.
- **An argument that is no block is sent `value`**, with no `Object>>value`
  to answer it, as in Primordial Soup: `true ifTrue: 3` ends in
  `doesNotUnderstand:`, `false ifTrue: 3` answers `nil`.

**Goldens.** Two changed, both because of the coercion decision:
`language/control-flow/and_or_short_circuit` (was `and_or_short_circuit_and_coerce`),
whose `true and: [3]` answers `3` where it answered `false`, and
`language/control-flow/and_or_answer_their_arguments_value` (was
`variable_and_block_coerces_its_value_to_a_boolean`), likewise, and which
now also covers `&` and `|` with a non-block argument. Four are new:
`runtime/depth-limit/recursion_through_and_or_counts_alike_under_both_lowerings`, which
passed before the move too and fails if any `True`/`False` method is not
recognized as quick; `language/control-flow/a_short_circuited_conditional_ignores_its_argument`;
`language/control-flow/a_conditional_sends_value_to_its_argument`; and
`library/builtin-subclass/a_subclass_of_true_inherits_its_methods` — a user subclass of
`True` now runs its branches, where the leaves used to decline for want of
a payload.

**Measured** against `cf632a3` ([execution.md](design/execution.md), "What
`True` and `False` as quick methods cost"): a throwaway source sending
Boolean methods in its loop is 21.5% faster; the four fixtures are level.
`vm::run` grew from 6,626 to 6,818 instructions and is still one function.

## `UndefinedObject` and the nil protocol (2026-09-25)

`nil`'s class is `UndefinedObject`, as §5.1.3 names it; it was `Nil`
(`BuiltinClass::UndefinedObject`, `Object`'s accessor renamed with it; the
image tag stays 11). `Object` declares `isNil`, `notNil`, `ifNil:`,
`ifNotNil:`, `ifNil:ifNotNil:` and `ifNotNil:ifNil:`, and `UndefinedObject`
the same six the other way round, as SOMns's and Newspeak's JS kernel do
([core-library.md](design/core-library.md), "The nil protocol").

- **A not-nil block is culled with the receiver** — handed it when it takes
  an argument, nothing when it takes none — because the Newspeak sources
  under `corpus/` pass both shapes (386 against 126) and the prior art
  splits. `Closure>>cull:` is an ordinary kernel method stating the rule.
- **Every one of the twelve is a quick method.** Two shapes joined the
  quick methods for them, `^self` (`MethodFastPath::Receiver`), which also
  made `Integer>>hash` quick, and `^<parameter> cull: self`
  (`MethodFastPath::CullParameter`). The compiler inlines none of these
  sends, so no block they activate is exempt from the depth count, and
  both lowerings count alike. A culled block with an argument is handed a
  one-element `Vec` per send, the one allocation on these paths.

`nil printString` answers `'nil'`, as Primordial Soup's does, instead of
`Object`'s generic `an Object`.

**Goldens.** `library/object/spec_5_1_3_nil_answers_is_nil` is no longer skipped. New:
`library/object/nil_is_the_undefined_object`, `library/object/the_nil_protocol`,
`language/control-flow/if_not_nil_culls_its_argument` and
`language/control-flow/if_not_nil_with_a_two_argument_block_is_a_wrong_arity_error`. One
changed, because of the new `printString`: `runtime/cache/cache_polymorphic_sites`
prints `nil` for `nil` where it printed `an Object`.

## Double-quoted strings replace characters (2026-09-25)

`"..."` is a string literal, beside `'...'` (§5.1.5), and character literals
and the `Character` class are gone, as §5.1.4 announces (decided with the
user on 2026-09-25; [frontend.md](design/frontend.md), "Lexer"). A
double-quoted string has no escape and ends at the next `"`, so each kind of
string holds the other's quote freely; any single character between two
quotes is a one-character string, `"` included, so the corpus's `"""` still
reads as a quote and `parse-corpus` stays at 210/0/1/0. The
specification's appendix, "Differences from Bracha's Newspeak", records
the difference from §5.1.4's `""""`.

The `Character` class, its three mirror rows (65 remain), `Object`'s
accessor for it and `Mutator::new_character` are gone. Its literal tag 6
(`RETIRED_LITERALS`) and builtin class tag 8 are retired and never reused.
`String` gained `asString`, a `^self` quick method.

**Goldens.** Three changed, each by losing its character lines:
`library/value/a_value_has_no_identity`, `library/value/value_hashes_follow_value_equality`
and `library/builtin-subclass/a_subclass_of_a_builtin_falls_to_objects_methods`. New:
`library/string/double_quoted_string_literals`, `language/builtin-names/character_is_not_a_name`
and `library/string/a_string_s_as_string_is_itself`.

## The reserved words are refused (2026-09-25)

§4.1's six reserved words — `self`, `super`, `outer`, `true`, `false`,
`nil` — can no longer name a parameter, block parameter, slot, temporary,
class or method, be assigned with a setter send, or be sent as a unary
selector; the parser reports each with what it may not be
([frontend.md](design/frontend.md), "The six reserved words"). The lexer
still reads them as identifiers, as the canonical grammar does. The
deviation row in `README.md` is gone. Before, such programs ran, and
`foo: nil = ( ^nil )` answered the literal whatever it was sent.

`parse-corpus` stays at 210/0/1/0. `goldens/language/block/nested_blocks_carry_variables`
named a temporary `outer` and one image test a method `outer`; both were
renamed, with no recorded outcome moving.

## The platform's class accessors are gone (2026-09-25)

`Platform` no longer declares `Object`, `Array`, `OrderedCollection`,
`String` and `Symbol`: since the predefined classes became accessors on
`Object` (§3.2), `platform Array` answers the same class through the
inherited one. Their five mirror rows are gone (60 remain), and the
platform keeps `transcript`, `collections`, `List`, `show:` and `newLine`
([core-library.md](design/core-library.md), "The on-demand rule").
`interpreter::kernel`'s `the_platform_declares_no_class_accessor_of_its_own`
pins the absence, and `tests/platform.rs` that all five still answer.
Nothing recorded changed.

## The platform, its transcript and its namespace are values (2026-09-25)

`Platform`, `Transcript` and `Collections` are three `Kernel.ns` classes
below `Value` (decided with the user on 2026-09-25;
[core-library.md](design/core-library.md), "The platform"). The platform
holds the other two in immutable slots, `Collections>>List` is
`^outer Kernel OrderedCollection` answered without a leaf, and only
`Transcript`'s `show:` and `newLine` reach Rust (57 mirror rows remain).
Until then the three shared the class `Platform` and were told apart by how
many empty fields they had, every leaf checking that it had the right one;
that tagging is gone, and each class declares only its own protocol.

The host builds the one platform in the state `Platform new` would give it
(`Mutator::platform_value`), so asking for it runs no Newspeak and fills no
cache; `Platform` alone of the builtins may declare slots. `Transcript` and
`Collections` took builtin class tags 18 and 19.

**Goldens.** `language/send/native_that_fails_on_its_receiver_falls_to_objects`
changed one line: `p transcript = p transcript` is now `true`, two
transcripts being equal values. New:
`library/platform/the_platform_and_its_parts_are_values`. `tests/inline_caches.rs`'s
`a_failing_primitive_keeps_its_entry` relied on the shared class and now
shows the same thing through `Value>>=`, whose leaf declines on a receiver of
its own class when a slot's class brings its own `=`.

## `Behavior`, `Class` and `Metaclass` (2026-09-25)

§3.2's reified class hierarchy, step 6's third plan
([ns-next-class-behavior-metaclass](superpowers/plans/2026-09-25-1331-ns-next-class-behavior-metaclass.md);
[object-model.md](design/object-model.md), "Class sides and metaclasses").
`Kernel.ns` declares `Behavior` below `Object`, and `Class` and `Metaclass`
below `Behavior` (builtin class tags 20, 21 and 22). Every class object's
class is its own metaclass — its class side, with its primary factory,
applied to `Class` — built eagerly with the class object
(`Mutator::attach_metaclass`), and every metaclass's class is `Metaclass`,
whose own metaclass is again an instance of `Metaclass`. A class object's
dispatch id is its metaclass's instances id: the class-side id, the
class-side chains and the class-side resolution are gone, a factory is
honoured only on the receiver's own metaclass (`resolve::resolved_for`), and
a class side's `doesNotUnderstand:` now handles its class object's
unhandled sends, which removes the §5.5 deviation row. `Class>>name`,
`Class>>printString`, `Metaclass>>name` (`Foo class`) and
`Metaclass>>printString` answer through two new leaves
(`builtins/behavior.rs`), nothing below `Behavior` can be instantiated
(`InstantiationRefusal::ClassObject`), and a class object is a value exactly
when its enclosing object is, with `=`, `==` and `hash` derived from its
state — which removes the §3.2 deviation row and the §3.1.1 row's "a module
definition is not one". The image format carries a class record's metaclass
as a record of its own (`OBJECT_METACLASS`) and a prebuilt class's by tag
(`CLASS_METACLASS`, `HASHED_METACLASS`), holds each class record and its
metaclass record to each other (`MetaclassPairing`), and retires
`ClassOfAClassIsARecord`; the decode amplification does not move.

**The nine decisions** (the user, 2026-09-25; the plan's "Decisions this
plan implements"): a class object is a value exactly when its enclosing
object is (SOMns's `SClass.isValue`), a metaclass when its class is; the
state stays in `ClassData`, the kernel classes carry behaviour only;
metaclasses are eager, `ClassData.metaclass` is gone and `this_class` links
a metaclass back to its class; the hierarchy is Primordial Soup's, `Object`
→ `Behavior` → {`Class`, `Metaclass`}, none of them below `Value`; the
protocol is Primordial Soup's minimal one, `name` and `printString`; `Object`
declares no accessor for the three, and instantiating anything below
`Behavior` is refused; a value class object's equality is derived from its
application, enclosing object and superclass — a metaclass's from its class
— by extending `builtins::value`'s walk with class objects as a node kind;
its hash is derived from its mixin's name alone; and in the image a class
record's metaclass is a record of its own, a prebuilt class's is named by
tag, and the amplification bound does not move. Two more were settled while
building it: `Behavior>>==` and `Metaclass>>==` are the same forwarder as
`=`, to the same leaf, so comparing two class objects costs no activation;
and the hash of a value class object is taken from its mixin's name, which
survives a copy and a round trip where a dispatch id does not.

**Goldens.** Two recorded outcomes changed, each justified line by line in
its commit. `class-side/class_side_super_reaches_object` became
`language/class/class-side/class_side_super_reaches_class`: a class-side `super printString`
reaches `Class>>printString` and answers the class's name, `Simple`, instead
of `Object`'s `an Object`, since a metaclass's superclass is now `Class`.
`runtime/cache/cache_class_objects_and_instances_at_one_site` changed three lines:
the class objects `Plain`, `Maker` and `Plain` again declare no class-side
`printString` and now answer `Class`'s, their names, instead of `Object`'s
default. New: `language/class/class-side/the_class_of_a_class_is_its_metaclass`,
`a_class_object_cannot_be_made_by_instantiation` (a golden then, a test of
`crates/ns-runtime/tests/representation.rs` since `class` is protected),
`language/class/class-side/a_metaclass_does_not_understand_new`,
`language/class/class-side/a_class_and_its_metaclass_print_their_names`,
`language/class/class-side/a_class_side_does_not_understand_handles_its_class_objects_sends`,
`library/value/a_value_modules_nested_class_is_a_value` and
`library/value/a_values_slot_refuses_a_class_that_is_no_value`.

**Measured** against `faa39b0`, the `master` it started from
([execution.md](design/execution.md), "What `Behavior`, `Class` and
`Metaclass` cost"), three layouts of each tree, four sittings pooled, at
`8003a9d`: **the fixtures are level.** `bench_send.ns` is within 0.5% (8.59
→ 8.64 ms), `bench_loop.ns` 1.4% faster (7.35 → 7.24) and
`bench_megamorphic.ns` 2.1% faster (11.70 → 11.45), each in every sitting;
`bench_block.ns` is the known bimodal source, and fast layout against fast
layout it is within 0.4% (16.00 → 16.07). The throwaway `bench_metaclass.ns`,
100,000 × `Outer new Inner make`, is **14.5% slower** (38.68 → 44.29 ms),
about 56 ns an iteration for the eager metaclass of each nested class object.
Before `8003a9d` the fixtures were not level: `bench_send.ns` 6.0% slower,
`bench_loop.ns` and `bench_megamorphic.ns` 3.4% of the pooled medians before
rounding, and `bench_metaclass.ns` 17.3% slower (against the 14.5% above),
the step of the two send sources all on `d66f852`. **Its cause** was code
generation: with `chain_start`'s class-side arm gone, LLVM's SROA split the
`SendKey`'s copy of the receiver into five pieces and stored them back one
by one wherever a whole `Value` was needed, so the next 16-byte load of
it -- building `Step::Method` on a hit, the key a megamorphic send hands
`miss` -- failed
store-to-load forwarding (a sampling profile put 3,000 of 75,000 samples of
`bench_send.ns` on that one load). `8003a9d` holds the key's receiver by
reference to the send's own local, which keeps it one object in memory.
`vm::run` is still one function, with no `vm::run::closure`, and shrank from
7,055 instructions at the base to 6,741. The same profile shows the same
kind of stall on every tree costing far more -- a quarter of `bench_send.ns`'s
samples on `Value`s a callee writes through its out-parameter in pieces that
do not line up with the load that reads them; the eight-byte value is its
answer ("The eight-byte value" below).

## Exceptions (2026-09-25)

§8.6's exceptions as a library
([ns-next-exceptions](superpowers/plans/2026-09-25-2244-ns-next-exceptions.md);
[core-library.md](design/core-library.md), "Exceptions"; built 2026-09-25 to
2026-09-26). `Kernel.ns` declares `Exception`, `Error`,
`MessageNotUnderstood`, `Halt`, `Message`, the private `Activation` and
`KernelNamespace` (builtin class tags 23 to 29), and the platform gains a
`kernel` slot through which programs name the first five. `signal`, the
handler search, `return:`, `retry`, `resume:`, `pass` and `defaultAction`
are Newspeak over ten activation leaves (`builtins/activation.rs`);
`on:do:`, `ensure:` and `ifCurtailed:` are `Block` methods whose compiled
code carries an unwind marker (`bytecode::UnwindMarker`,
`compiler::unwind_marker`). Activations are objects of their own kind,
`ObjectData::Activation(FrameReference)`, written to an image as
`OBJECT_ACTIVATION` (body tag 9). One unwinder, `interpreter::unwind`,
carries every non-local return, `return:`, `resume:`, `retry` and
termination, running `ensure:` and `ifCurtailed:` blocks as trampoline
steps, and aims at a `FrameReference` (`Signal::Return` no longer carries an
`ActivationReference`; `Heap::activation_is_live` is gone). Every VM error
becomes a signalled `Error` pushed above the activation it arose in, and
`Object>>doesNotUnderstand:` signals a `MessageNotUnderstood` with a real
`Message` and re-sends it with the public `sendTo:` when the default
handler resumed it; the mirror row that answered it in Rust retired, which
removes the §3.4 deviation row. An uncaught exception ends the run with the
`HostError` and the line the host received before, once the pending
`ensure:` blocks have run. The depth limit keeps a reserve of 1,000
(`DEPTH_RESERVE`) for signalling an error raised near it.

**The nine decisions** (the user, 2026-09-25; the plan's "Decisions this
plan implements"): Newspeak over activation leaves, as Primordial Soup, not
native as SOMns; the scope — the five classes and `Activation`, ANSI's
protocol, and `ExceptionSet`, `Notification`, `outer`, `retryUsing:`,
`signalerContext`, `Object>>error:` and the finer `Error` subclasses left
out; `doesNotUnderstand:` is Squeak's; every VM error is a signalled `Error`
with today's text; the reserve of 1,000; one unwinder in `interpreter/`,
aimed at a `FrameReference`; `Activation` reachable only through mirror
leaves; `halt` terminates in the CLI; and `platform kernel`. **Settled while
building it:** class sides are not inherited (§3.2's flat metaclasses), so
the default `handles:` is on `Class` and `signal` and `signal:` are declared
on each kernel exception class's class side — a program's own subclass is
signalled as `MyError new signal: 'text'` unless its class side declares
them; the handler environment is ANSI's and Squeak's rather than Primordial
Soup's one flag — every `on:do:` the search passed is disabled while a
handler runs and enabled again under an `ensure:`, at the cost of a second
walk over the passed range and a collection of the handlers per handler
invocation; an `Activation` record's header is the one place an image may
name tag 23; a fresh `Activation` object per leaf call, compared only
within one call's answers; `Exception`'s `hostSelector` and `hostReceiver`
key on the recorded origin, so a VM error whose receiver is nil keeps it,
and `MessageNotUnderstood`'s fall back to them when its `message` is nil;
the `terminate…` leaf is total, rendering a description that is no String;
and the reserve is taken by any VM error and by the kernel's
`doesNotUnderstand:` near the limit, never by a program's own `signal`, is
held by the frame of the activation the error arose in rather than by a
stack index, is released when a host's run ends, and an overrun ends the
run uncatchably — with the error still being searched for, the outermost
one, when the signalling machinery overran, and with "stack overflow:
recursion too deep" when a handler did. The stack's bound is 129 × (L +
`DEPTH_RESERVE`) entries.

**Goldens.** No recorded outcome changed. Twenty-nine new goldens, now in
`goldens/library/exception/`, `goldens/runtime/depth-limit/`, `goldens/library/collection/` and `goldens/library/string/`. Two golden sources that read the old two-element
`doesNotUnderstand:` argument with `at:` —
`runtime/cache/does_not_understand_site_with_three_kinds_of_handler` and
`language/class/class-side/a_class_side_does_not_understand_handles_its_class_objects_sends`
— now send `selector` and `arguments`, with their `.toml`s untouched. New
Rust tests: `crates/ns-runtime/tests/exceptions.rs` (the re-send after a
resumed `MessageNotUnderstood`, a resumed VM error still ending the run,
uncaught errors and `doesNotUnderstand:`s at L − 3, L − 1, L and L + 1, and
overruns of the reserve by the search and by a `pass`), and
`interpreter::unwind`'s, `tests/image.rs`'s and `interpreter::kernel`'s
tests for the unwind target, the reserve, the activation record and the
markers.

**Measured** against `0d05a27`, the `master` it started from
([execution.md](design/execution.md), "What exceptions cost"), three
layouts of each tree, four sittings pooled. At `1ce5aee` the branch was
slower on paths that use no exception -- `bench_block.ns` 5.0% slow layout
against slow layout, a throwaway `bench_value.ns` (three block `value`s an
iteration) 4.6%, `bench_deep.ns` (twenty sends deep and back) 6.4% -- and
bisecting located two causes, each fixed: `Signal` had grown from 48 to 56
bytes, and every `Result<Step, Signal>` a send decides from 56 to 64, once
`Terminate` held a second `NewspeakError` in place (boxed, `5be5293`); and
compaction shrank an arena to twice its live set while the next collection
waits for `max(floor, 2 x live)`, so under the floor every collection cut
the object arena to 144 slots and the next cycle grew it back through five
reallocations -- older than the branch, exposed when the exception classes
moved the live set from 57 objects to 72 (`0a87d21`, which now shrinks
against the limit). Profiling what was left found a third,
`decide_slot_accessor` formatting its error in place and so spilling every
slot read through a stack frame (`a0c127b`, the error out of line). **At
`a0c127b` every source is faster than the base in every sitting**:
`bench_loop.ns` 24.3% (7.27 → 5.50 ms), `bench_send.ns` 18.6% (8.70 → 7.08),
`bench_block.ns` 18.7% against the three base layouts' mean (18.21 → 14.80;
no head layout draws the slow mode), `bench_megamorphic.ns` 12.0%
(11.61 → 10.22), `bench_value.ns` 13.1% (43.82 → 38.09), `bench_deep.ns`
2.5% (16.27 → 15.86). Only the `Signal` boxing repairs a cost the branch introduced; the arena shrink and the slot accessor repair defects `master` has too, so being faster than the base is not a property of the exceptions branch, and its net cost against a `master` carrying the same two fixes was not measured -- the per-commit attribution suggests about zero. With nothing signalled, measured at `1ce5aee`,
`bench_ensure.ns` (one `ensure:` and one `on:do:` an iteration) costs
about 145 ns an iteration over the same blocks sent `value`
(60.47 against 46.01 ms); `bench_signal.ns`, an `Error` signalled twenty
activations down and caught, about 6.4 µs a signal (81.38 against 17.29
ms for the same recursion answering). `vm::run` is still one function,
with no `vm::run::closure`: 6,741 instructions on the base, 6,486 at
`f0fd6ba`; `push` is inlined into `push_step` and `push_initializer` as
before, with `push_past_the_limit` out of line.

## Editor support: the language server and the JetBrains plugin (2026-09-26)

**Built:** the language server, a crate of its own with a binary of its own
([editor-support-language-server](superpowers/plans/2026-09-26-0030-editor-support-language-server.md))
and `editors/jetbrains/` (the JetBrains plugin), across seven tasks
([editor-support-jetbrains-plugin](superpowers/plans/2026-09-26-0031-editor-support-jetbrains-plugin.md));
[editor-support.md](design/editor-support.md) is the living design document,
now marked **Built**.

`ns_runtime::resolve_for_editor` answers a file's bindings and errors together,
so one resolver pass serves both diagnostics and semantic tokens even when the
module has an error; it never records `Binding::MirrorSend`, so the VM
mirror's capability invariant (`CLAUDE.md`, "The VM mirror is a capability")
is untouched. The server speaks `initialize`, `didOpen`, `didChange`,
`didClose`, `publishDiagnostics`, `semanticTokens/full`, `shutdown` and `exit`
over `lsp-server`, synchronously on one thread, and runs every analysis under
`catch_unwind` so a panic becomes one diagnostic rather than taking the
server down. Its `dump-tokens` subcommand prints a file's tokens as JSON, in
UTF-16 offsets, for the plugin's lexer comparison.

`editors/jetbrains/` is a Gradle project (Kotlin, the IntelliJ Platform
Gradle Plugin, the wrapper committed) building a plugin whose Kotlin lexer
mirrors `crates/ns-syntax/src/lexer.rs` function by function — reviewed side
by side rather than generated, so `LexerComparisonTest` can hold the two to
the same tokens, kind and span, over `corpus/modules`, `goldens/` and
`Kernel.ns` (the server binary's `dump-tokens`, batched at 100 files for Windows'
command-line length limit, over the repository's close to 400 `.ns` files).
Highlighting and the editor features (brace matching, commenting, quote
handling, TODO markers via `NewspeakIndexPatternBuilder` — no dedicated
`todoIndexer` was needed) run off that lexer alone, with no server involved;
semantic tokens from the language server, reached through the platform's native LSP
API (`LspIntegrationProvider`, `ProjectWideLspClientDescriptor`,
`LspCustomization.semanticTokensCustomizer`), are layered over them once the
server answers. Spell checking is an optional dependency
(`<depends optional="true" config-file="newspeak-spellchecker.xml">
com.intellij.modules.spellchecker</depends>`), so an IDE built without that
module still loads the plugin.

The plugin bundles the server's binary, built `--release` from the same commit as
the Kotlin lexer, for Windows x64; `THIRD-PARTY-NOTICES.txt` covers the
crates linked into that binary (`cargo tree` of the server crate, `-e normal,no-proc-macro`),
excluding build-time-only proc macros. `verifyPlugin` checked the plugin
against the lowest supported and the current release of four commercial
IDEs — IntelliJ IDEA 2026.1.4 and 2026.2.3, RustRover 2026.1.4 and 2026.2.3,
PyCharm 2026.1.5, CLion 2026.2.3 — all `Compatible`, with no deprecated or
internal API usage, targeting the LSP API JetBrains reworked in 2026.1.4
alone. Every sandbox task (tests, `runIde`) disables the bundled
`com.intellij.modules.ultimate` marker plugin, whose startup activity cannot
run headless; the shipped plugin never references it.

The first `verifyPlugin` run found one real defect: `NewspeakLspIntegrationProvider`
read its own installation directory with
`PluginManagerCore.getPlugin(PluginId.getId(PLUGIN_ID))?.pluginPath`, and
every overload of that lookup is `@ApiStatus.Internal` in this platform
version, which fails `verifyPlugin` outright rather than merely warning. The
fix implements `com.intellij.openapi.extensions.PluginAware`, the platform's
own way to hand an extension its plugin descriptor: `XmlExtensionAdapter`
calls `setPluginDescriptor` right after constructing an instance that
implements it, with no internal call needed. `verifyPluginProjectConfiguration`
(not part of `check` on this platform, run on its own) reports two findings
that both stand, as `editor-support.md` records: `sinceBuild`'s major version
sits below the target platform's on purpose (2026.1.4 is the deliberate
floor), and Java bytecode stays at 21 rather than the 2026.2.x platform's
JBR 25 for the same reason — 2026.1.x still bundles JBR 21, which cannot run
Java 25 bytecode, and `verifyPlugin`'s own six `Compatible` results are the
evidence that Java 21 bytecode runs fine on the newer JBR too.

`CLAUDE.md`, `docs/design/README.md` and this file now name
`editors/jetbrains/` and its gates: `./gradlew -p editors/jetbrains check`
before every commit that touches it, the server crate or
`crates/ns-syntax/`, and `./gradlew -p editors/jetbrains verifyPlugin
buildPlugin` once at the end of a batch.

Tried by hand under `runIde` afterwards, which found one more defect: `runIde`
starts from its own sandbox (`prepareSandbox_runIde`, `plugins_runIde/`), and
only `prepareSandbox` had copied the server into a sandbox, so the plugin under
`runIde` found none. Every sandbox an IDE starts from now gets it. With that,
the server starts, the semantic colours land and a resolver error is
underlined. The settings page's server path gained a file picker.

The hand check also surfaced a runtime deviation from the specification, not
an editor defect: the resolver recognizes `outer N m` only when `N` starts
with an uppercase letter (`resolver/sends.rs`, `outer_class_name`), where
§5.9's outer send takes any identifier and makes a non-enclosing one a
compile-time error. `^outer missing foo` therefore resolves as the chain
`(outer missing) foo` and fails only at run time. The resolver was fixed
the next day ("The unreserved words are names").

## The platform module (2026-09-26 to 2026-09-27)

Plan: [ns-next-platform-module](superpowers/plans/2026-09-26-1950-ns-next-platform-module.md);
[core-library.md](design/core-library.md), "The platform".

§6.3.3's lazy slots: a lazy getter is a compiled method that opens with
`ReturnSlotIfFilled` (instruction tag 34), and a value's `=` and `hash` skip
lazy slots. The table of shipped modules (`interpreter/core_library.rs`'s
`SHIPPED_MODULES`) boots a shipped `PlatformFactory.ns` beside `Kernel.ns`.
Its root holds the mirror and the kernel and is never handed out; the host
instantiates it through the ordinary `Interpreter::instantiate`, checks its
`vmMirror`, and hands every program what the factory's one public member,
`build`, answers: an instance of the private nested `Platform`, whose
factory is `new` and whose class accessors (`public Transcript = ( ^outer
PlatformFactory Transcript )`, lexical sends that reach the root's private
classes) hand out the module's classes -- the factory pattern, plain
Newspeak rather than a runtime refusal (decided with the user, 2026-09-27).
Builtin class tags 13, 18, 19 and 29 (`Platform`, `Transcript`,
`Collections`, `KernelNamespace`) are retired.

An image names the platform and everything shipped it reaches by platform
path (`VALUE_PLATFORM_PATH`, `CLASS_PLATFORM_PATH`, `HASHED_PLATFORM_PATH`),
each step a public slot getter, a nested-class accessor or a pure class
accessor, recognized by the compiler in shipped source
(`MixinMethod::class_accessor`, read only by the image code, no fast path),
resolved before the rest of a graph decodes; a second platform is an
ordinary record of the class the path `Platform` names. The boot runs
`build` and `Platform`'s superclass clause, so a freshly bootstrapped
interpreter's caches are not empty (four sites, three global entries, pinned
by a test).

New goldens pin the lazy-slot rules (`goldens/language/slot/accessor/spec_6_3_3_*`,
`goldens/library/value/a_values_lazy_slot_*`) and the platform as a value
(`goldens/library/platform/the_platform_and_its_parts_are_values`; a second
platform, which only a host makes, equal to the first in `tests/platform.rs`'s
test of that name), and
`spec_6_3_3_a_lazy_slot_is_initialized_on_first_use` runs, unskipped.

**Measured** ([execution.md](design/execution.md), "What the platform module
cost"): start-up is unchanged, +0.2%, inside the protocol's own spread. The
lazy getter's first mechanism, a `MethodFastPath::LazySlot` arm in
`act_with_base`, inlined into every send site of `vm::run`, cost
`bench_send.ns` 4.6% and `bench_block.ns` 2.6%; moving the arm out of line,
and then taking the slot base off the activation, did not recover it, and
dropping the fast path did: a getter answers a filled slot from its own
activation, and the activation derives its slot base from its
`current_class`. All four `benchmarks/micro/` fixtures are level with `fd4a5af`
(pooled over three builds a side and two sittings, -0.7% to +0.4%, every
comparison overlapping); `vm::run` is 6,691 instructions against 6,561, the
difference an arm no ordinary send runs.

## The transcript's `show:` and `print:` (2026-09-27)

Decided with the user ([core-library.md](design/core-library.md), "The
platform"): `show:` writes a string and refuses anything else as an ordinary
error, where `show: 42` wrote nothing; `print:` writes any object's
`printString`, in Newspeak, as canonical Newspeak's transcript does.
`goldens/library/platform/the_transcript_prints_any_object` and
`goldens/library/platform/show_of_something_that_is_no_string_is_an_error` pin both.

## The test harness (2026-09-27)

Decided with the user (`CLAUDE.md`, "Working in this repository";
[README.md](design/README.md), "The goldens" and "Gates";
[compiler.md](design/compiler.md), "The harness"): the suites run under
`cargo-nextest`, with `cargo test --doc` beside it for the doctests; every
golden is a test of its own, and so is each of its build/load and
snapshot/load round trips (`crates/ns-cli/tests/run_goldens.rs`,
`golden_round_trips.rs`, on `libtest-mimic`); a test whose two lowerings are
independent is written once with `ns_runtime::for_each_lowering!` and runs
as one test per lowering; debug builds compile at `opt-level = 1`; and the
end-of-batch gate runs the three stress modes at once. The normal suite went
from about 47 s to 16 s, the three stress modes from about 48 minutes to
under 4.

## The unreserved words are names (2026-09-27)

§4.1 reserves six words, and the syntax now follows the specification
strictly for the rest ([frontend.md](design/frontend.md), "Words that are
not reserved"): `class`, `public`, `protected`, `private` and `lazy` are
names wherever the grammar takes an identifier, and where one could also
begin a declaration the grammar decides as the PEG it is -- an access
modifier standing first is the modifier, and a lazy slot is one only if
§6.3.3's whole production matches, so `private lazy = ( ... )` is a method
named `lazy`. One deviation was decided with the user: the modifiers need
no whitespace after them. A slot's or a lazy slot's initializer now needs
its mandatory dot. The resolver's `outer N` no longer requires an uppercase
`N` (the deviation the editor entry above found), so `outer missing foo` is
the compile-time error §5.9 makes it. The language server colours `lazy` as
a keyword and a send named like one of these words as a send.

`parse-corpus` stays at 210/0/1/0 and `run-corpus` at 6/0/205. Six new
goldens, `goldens/language/syntax/spec_4_1_*` and
`goldens/language/syntax/spec_6_3_3_the_unreserved_words_name_lazy_slots`, run every accepted form, and
`unreserved_word_tests` in `parser::declaration` pins the refused ones.

## The syntax is the specification's grammar (2026-09-27)

Every production of `newspeak-spec.pdf` §4.2 to §8.1 was checked against the
lexer and the parser, and the parser now accepts exactly what the grammar
derives, read as a PEG over tokens ([frontend.md](design/frontend.md),
"Grammar"). Where the specification contradicts itself its prose decides --
setter sends chain, a simultaneous slot clause is tried before an empty
sequential one -- and otherwise the canonical grammar.

What changed, each decided with the user where it was a choice:

- A `-` before a digit is a sign only where a literal stands (`3 -4`
  subtracts), a `-` continues no binary selector, a radix or fraction is
  taken only when complete, a symbol's keywords each end in their colon, and
  `<-:` is one token. `NewspeakColorizationForSqueak.ns`, blacklisted for
  `sd start -1`, parses: `parse-corpus` is at 211/0/0/0 and the blacklist is
  empty.
- `#( ... )` is gone -- neither the specification nor the canonical grammar
  has it -- with its AST, bytecode and VM paths, and image literal tag 7 is
  retired; six goldens now write tuples, their outputs unchanged.
- Refused now: a setter keyword after a receiver or in a message pattern, a
  cascade after an implicit-receiver keyword send or a primary alone, a dot
  that ends no statement or stands between members, a second message in a
  superclass clause, a class without its instance side, an access modifier on
  a module's class, a bare `super` (its two goldens became parser tests) and
  an `outer` with no class name after it, a name position holding no name.
- Accepted now: a module without a category, `class Map <[K, V]> ...`, a
  binary factory named `=`, `||` as an empty section and simultaneous
  temporaries in a code body, every binary selector in a cascade and in a
  method pattern, pattern literals by their grammar.
- `outer N` with no message answers the enclosing object, as in canonical
  Newspeak, through `Binding::EnclosingObject` and the new instruction
  `LoadEnclosingObject`, tag 35.

A pattern literal still evaluates to `nil`, now a row in the deviations
table; chains and object literals, which the specification marks
unimplemented, are recorded as possible future extensions.

## The compile-time errors the specification names (2026-09-28)

§3.6's one compile-time error the resolver did not report is reported now:
an activation -- a method, a block or a factory -- declares each name once
among its parameters and locals (`Resolver::check_activation_names`), and
`goldens/language/method/spec_3_6_a_parameter_and_a_local_of_the_same_name_is_an_error`,
skipped since it was written, holds. §5.9's other one, `outer N` naming no
enclosing class, was already a resolver error.

A radix number is checked while it parses: a radix outside 2 to 36 or a digit
at or above it is a parse error, as in the canonical parser, not an error the
program raised when it ran. A radix number with a fraction or an exponent is a
float with the canonical value (`16r1.8` is 1.5, `2r1e3` is 1000); `16r1Fe2`
had read `e2` as hex digits and answered 8162 at exit status 0. A superclass
clause's receiver and `outer`'s class must be names, and §6's
`typeParameterDecl` is checked rather than skipped.

## `main:args:` receives the program's arguments (2026-09-28)

§8.4's second argument to `main:args:` is "a list of any
environment-specific (e.g., command line) arguments"; the CLI passed `nil`.
`run`, `load`, `snapshot` and `bench` now take the program's arguments after
`--` and pass them as an `Array` of `String`s, empty when there are none
(`entry::entry_arguments`), and the deviations-table row is gone. A golden's
`.toml` may list `arguments`, which the runners pass to `run` and to `load`
in both round trips
(`goldens/language/module/spec_8_4_main_args_receives_the_program_arguments`,
`spec_8_4_main_args_without_arguments_is_an_empty_list`).

## The collections module (2026-09-28)

Plan: [ns-next-collections-module](superpowers/plans/2026-09-28-0102-ns-next-collections-module.md);
[core-library.md](design/core-library.md), "The collections module (plan 2)".

In the factory pattern, decided with the user: a shipped
`CollectionsFactory.ns`, whose root holds the kernel and is never handed
out, and whose private nested `Collections` is the facet `platform
collections` answers. The facet hands out the module's classes but not
its own, as the platform hands out none of its module's. `List` is a
private class of the factory,
Newspeak over arrays it replaces when full, handed out by the facet's class
accessor. The mirror's `moduleNamed:` leaf builds a shipped module's root
class on every request and keeps nothing in Rust; `PlatformFactory`'s lazy
`collectionsModule` keeps the one instance, so every platform shares one
`List` class and the module is compiled on the first `platform collections`.
`Array new:` answers a sized array of nils (a class-side mirror forwarder),
and the exception handler search collects its handlers into an `Array` in
two walks. Every program uses `List`; `OrderedCollection`, its `add:` leaf
and `Heap::array_push` are removed, builtin class tag 10 retired, so no
payload grows in place any more. Three semantics were confirmed with the
user: `moduleNamed:` keeps nothing, `List>>at:put:` answers the value, and
`List>>do:` never visits an element its block adds, which since the
collections and strings sub-project signals `ConcurrentModification`.
Image tests cover a `List` record, a second facet and the refusal of the
factory. The one golden whose output changed is
`goldens/library/builtin-subclass/a_subclass_of_a_builtin_falls_to_objects_methods`, seven
lines to six: there is no builtin `OrderedCollection` left to subclass.

**Measured** ([execution.md](design/execution.md), "What the collections
module cost"), three builds a side against `da103f5`: all four
`benchmarks/micro/` fixtures are level (-0.2% to +0.5%, every comparison
overlapping); a start that never sends `platform collections` is level too
(+0.03 ms, +0.2%), since each shipped module is resolved on its first
request, not at boot, and the first `platform collections` costs about
0.28 ms (+2.1%): resolving, compiling and instantiating the module.

## Simultaneous slots (2026-09-28)

Plan: [ns-next-simultaneous-slots](superpowers/plans/2026-09-28-1152-ns-next-simultaneous-slots.md);
[object-model.md](design/object-model.md), "Simultaneous slots".

Through pull futures, decided with the user: a `|| ... ||` clause, in a
class header or as a code body's temporaries, initializes its slots
simultaneously, so well-founded mutual recursion between them resolves. Four
rules: once the clause is done no slot of it holds a future (its end forces
each and writes the value back); every future it made is resolved then,
escaped ones included; a resolved future is observable by no program --
messages are forwarded, identity, equality and every leaf see through it,
and the collector replaces it with its value in object fields; and a value
never holds one. The mechanism: the parser keeps the `simultaneous` flag;
one desugaring before both lowerings (`compiler/simultaneous.rs`) emits
`MakeFuture`, `InitializeSlotProvisionally` or a store, then `LoadOwnSlot`
or a read, `ResolveFuture` and a checked write at the clause's end
(instruction tags 36 to 39); `Kernel.ns`'s private `FutureImplementation`
(builtin class tag 30), after Primordial Soup's `Proxy`, forwards through
`doesNotUnderstand:`; forcing is its private `resolve`, a Newspeak
method the runtime pushes where it meets a future that is not resolved,
and an `InitializeSlot` or a leaf that meets one forces it and runs again
(`vm::reexecute`), which rests on
a leaf that declines or raises having changed nothing, and a leaf's callers
look for a future only on its failure path; ill-founded recursion is an
ordinary error; an abandoned clause leaves its futures unresolved, to be
computed on the next touch; an image writes a resolved future as its value
and an unresolved one as a record. Fourteen new goldens under
`goldens/language/slot/simultaneous/` and `goldens/language/method/` pin it, and
`spec_6_3_2_simultaneous_slots_resolve_mutual_recursion` answers `3`,
unskipped.

**Measured** ([execution.md](design/execution.md), "What simultaneous slots
cost"), three builds a side against `df2ab76`, two sittings: `bench_loop.ns`,
`bench_send.ns` and `bench_block.ns` level (+0.86%, -0.27%, +0.23%,
medians); `bench_megamorphic.ns` 4.2% slower, separated in both sittings. A
first version, which wrapped every leaf and inlined the four arms, cost all
three sending fixtures 1–2%; the leaf search moved to the callers' failure
paths and the arms out of line recovered two. The rest bisected to the one
calling arm the four instructions add to `vm::run`'s dispatch: a build whose
arm calls nothing is level on all four, and one whose arm calls and discards
the answer is not; aligning every jump target does not help; it reorders
every block of `vm::run` and the `Flow` test after a send with it. The loop
over locals (below) removed the `Flow` and recovered it.

## The loop over locals (2026-09-28)

Plan: [ns-next-loop-over-locals](superpowers/plans/2026-09-28-1808-ns-next-loop-over-locals.md);
[execution.md](design/execution.md), "The loop over locals".

Designed with the user after the 4% `bench_megamorphic.ns` lost to
simultaneous slots was traced to where LLVM placed the test of a send's
`Flow`. `vm::run` enters once per stretch between two safepoints;
`run_stretch`, forced inline, keeps the running frame's activation, code,
program counter, feedback base and a `RegisterBase` (`heap.rs`: a register
access is one index and one bounds check, a debug build checks its
activation's generation) in locals, each arm advances the program counter
itself, and a send, a return, an unwind or a forcing answers a one-byte
`Transfer` with the next frame in a `Handoff`; `Flow` and `vm::poll` are
gone, and the frame is written back to `FrameRegisters` only when a
safepoint is requested. The safepoints are where they were, and no golden
changed.

**Measured** ([execution.md](design/execution.md), "What the loop over
locals moved"), three builds a side against `9900212`, two sittings: every
fixture faster -- `bench_loop.ns` -29.7%, `bench_send.ns` -23.3%,
`bench_block.ns` -13.6%, `bench_megamorphic.ns` -19.9% (medians), separated
in every sitting but one of `bench_loop.ns`'s, which two outlying rounds
overlap; `vm::run` is one function of 7,143 instructions against 7,083. A
scratch build with one more calling instruction arm, not committed, left
`bench_megamorphic.ns` and `bench_block.ns` level but cost `bench_loop.ns`
and `bench_send.ns` about 3% (+3.0%, +3.3%, means): an arm is not free. A
profile places the loss at a store-forwarding stall: every send's
`Result<Step, Signal>` passes through one stack slot where the inline
cache's hit paths and its `miss` join, the 16-byte `Value` read back from
narrower stores holds 28% of `vm::run`'s samples, and `Step`'s drop glue
runs for every send (4.7%) ([execution.md](design/execution.md), "Where the
3% goes").

A sink that delivers a send's value where it is decided was planned and
tried as an experiment ([execution.md](design/execution.md), "A send's value
delivered where it is decided: tried and halted"): inlined all the way to the
register write it made `bench_loop.ns` 17% faster but doubled `vm::run`, and
it showed that any 16-byte `Value` passing through memory stalls. The user
halted it in favour of the eight-byte value ([the issues](issues/README.md)).

## The memory layer (2026-09-29)

Plan: [ns-next-memory-layer](superpowers/plans/2026-09-29-0327-ns-next-memory-layer.md).

Road step 1 ([ROADMAP.md](ROADMAP.md)): `crates/ns-memory` reserves one contiguous address range, commits,
decommits and protects page ranges, and lends committed read-write ranges as
word slices, on Windows through `windows-sys` and on POSIX through `libc`
([memory.md](design/memory.md), "The memory layer"). It is the only crate with
`unsafe`, and every `unsafe` block states why it holds; `ns-runtime` keeps
`#![forbid(unsafe_code)]`. A failure the operating system reports, and a
malformed range, is a value, never a panic. Nothing uses the crate yet: road
step 3, the object space, is its first user. The POSIX half is checked with
clippy for Linux and macOS targets, since nothing here runs either.

## Large integers (2026-09-29)

Plan: [ns-next-large-integers](superpowers/plans/2026-09-29-0911-ns-next-large-integers.md);
[core-library.md](design/core-library.md), "Large integers".

Road step 2's first plan ([ROADMAP.md](ROADMAP.md)): §5.1.1's integers "are not limited in size". An
integer that fits `i64` is a `SmallInteger` (61 bits since the eight-byte
value, below), any other a `LargeInteger`, a
kernel subclass of `Integer`, and `Mutator::new_integer` decides which, so
each integer has one representation; an immediate's class stays `Integer`. The
arithmetic in `crates/ns-runtime/src/arbitrary_integer/` is adapted under MIT
from `num-bigint` and `num-integer`, now submodules under `prior-art/` beside
`num-rational`, with the licence texts in `THIRD-PARTY-NOTICES.md` and a
header in every adapted file. The recorded deviation "Integers are `i64`" is
gone, and with it the golden that recorded an overflow error; ten new
goldens pin the new behaviour. Literal tag 8 (`MalformedInteger`) is
retired; value tag 9, literal tag 10 and builtin class tag 31 are new.

- `ef485d0` — `//` rounds toward negative infinity, as Primordial Soup's
  `Integer>>//` does, where it had rounded as Euclidean division; `7 // -2`
  answers `-4`.
- `7b95b77` — `ArbitraryInteger`: addition, subtraction, long,
  half-Karatsuba, Karatsuba and Toom-3 multiplication, algorithm D, floor
  division and the radix and `f64` conversions, with
  `THIRD-PARTY-NOTICES.md` and the three submodules.
- `45bdf47` — multiplication by the number-theoretic transform above 512
  digits and Burnikel-Ziegler division above 64, decided with the user the
  same day.
- `c8c8c9a` — the `LargeInteger` class and the promotion of an `Integer`
  result that does not fit `i64`, which retired the overflow error.
- `d99bf90` — `LargeInteger`'s own arithmetic and ordering, and every
  integer and float leaf accepting an argument of either integer class.
- `f1206a2` — every integer literal is representable, as
  `Literal::LargeInteger`, and an image carries a `LargeInteger` inline as a
  value, only in its canonical encoding.
- `d818b78` — the decoder's comment states that decoded `LargeInteger`
  values add to a failed load's peak ([memory.md](design/memory.md), "The
  interim cost, and the one question still open").

**Measured** against `master` (`852e671`) in one sitting on a release build
with the pinned `RUSTFLAGS`: three builds of each tree from clean target
directories, five alternating rounds of `bench --iterations 30`, so fifteen
medians per tree and benchmark, pooled. No change beyond the builds' own
spread:

| Benchmark | `master` | branch | Change | Spread between builds (`master` / branch) |
|---|---|---|---|---|
| `bench_send.ns` | 4.945 ms | 4.933 ms | -0.23% | 1.88% / 0.93% |
| `bench_loop.ns` | 3.540 ms | 3.538 ms | -0.06% | 1.46% / 1.02% |
| `bench_megamorphic.ns` | 7.571 ms | 7.540 ms | -0.41% | 2.36% / 0.27% |
| `bench_block.ns` | 11.988 ms | 12.145 ms | +1.31% | 1.53% / 3.53% |

`bench_block.ns`'s +1.31% lies inside both trees' spread, and most of it is one
branch build. `dumpbin /disasm` of a release build with debug information shows
`checked_floor_divide` inlined into `vm::run`, and no `vm::run::closure` or
`run_stretch` became a function of its own.

## One artifact, packaged before `main:args:` (2026-09-30)

Plan: [ns-next-packaged-artifact](superpowers/plans/2026-09-29-2341-ns-next-packaged-artifact.md);
[image-format.md](design/image-format.md), "The artifact" and "Packaging".
Commits: `b6842c6..4651a80`, `b6842c6` being the plan's, and the commit of this entry.

A program is one `.ns` file, whose root is instantiated with `new`, or a
JSON project file of several modules, whose root is instantiated with
`packageUsing:` a manifest -- `core-library/Manifest.ns`, an unprivileged
class compiled into the program, whose `doesNotUnderstand:` answers each
module by the name its source declares. Either way the platform reaches the
program only as `main:args:`'s first argument (§8.4). `build` assembles the
application exactly as `run` does and writes it just before `main:args:`, as
Newspeak on Squeak and Primordial Soup package theirs; `load` starts it. The
stateless binary, the `snapshot` command and `--send` and `--entry` are
gone, and `bench` and `run-corpus` assemble the way `run` does, the latter
through a generated wrapper application per corpus row. An image carries
several modules: the mixin table is a forest, a module section records each
module's origin, source and root section, and a module's root class and
levels are named by index. New wire numbers: class tags 6 and 7, hash tags 5
and 6, origin tags 0 and 1, header flag 4 (`FLAG_START`); retired: class
tags 1 and 3, hash tag 1, header flag 2 (`FLAG_STATELESS`). Every golden
reaches the platform only through `main:args:` with its `status`, `stdout`
and `stderr` unchanged, and `goldens/tool/manifest/` pins the manifest.

- `9d9536e`, `d4ccd18` — every golden's root is `new`-instantiated and
  reaches the platform only through `main:args:`, with its recorded outcome
  unchanged; a loaded world's initializer re-run shows in a printed
  identity hash.
- `c500989` — an image names an embedded module's origin (`ORIGIN_EMBEDDED`).
- `96f494c`, `d7b2b00` — the code and mixin tables describe a forest of
  modules, and `CodeIds::id_of` answers an error instead of panicking.
- `8d33ad1` — the module section, and a module's root class and levels
  named by index (`CLASS_MODULE`, `CLASS_MODULE_LEVEL`,
  `HASHED_MODULE_CLASS`, `HASHED_MODULE_LEVEL`), which gave a module's
  `<:` levels the identity-hash entry a root level lacked.
- `e919615`, `4be9530` — `image::package` writes an application to be
  started, under `FLAG_START`, and a started image must carry exactly one
  root.
- `e650e8c`, `4b767c2` — `ns-cli` reads a JSON project file, with either
  separator in every path and UNC and verbatim prefixes kept.
- `8251c17`, `22b05a4` — `run` assembles an application with `new` or a
  project's manifest, and `--send` is gone from `run`.
- `db18b3f` — project goldens pin the manifest (`goldens/tool/manifest/`).
- `ceb2d68` — `build` packages the application just before `main:args:`,
  `load` starts it, and the `snapshot` command is gone.
- `981912e` — `bench` times `main:args:` of an application assembled like
  `run`'s.
- `6a9e593` — `run-corpus` starts each corpus module through a generated
  application, in all four lanes.
- `52e216c` — the stateless binary, its header flag and its entry field
  retire.
- `7c98d95` — the documentation describes the built state.
- `4651a80` — comments that cited retired headings of `image-format.md`, the
  host-send callers of `check_method_arity` and the commands sharing the source
  pipeline match the tree; `run-corpus` names its lanes "image" and
  "reference image".
- This commit — the whole-branch review's text findings in the documentation.

All thirteen tasks were reviewed, with fix rounds until each review was
clean. The end-of-batch gates passed: the three stress modes, 2625 of 2625
each; the language server's tests, 40 of 40; `run-corpus` "ran 6, failed 0, skipped 205" plain and
under each stress mode; the release suite, 2364 passed. The review of the whole
branch found no code defect; its text findings were fixed in the two commits
after `7c98d95`. What the batch leaves open is in [the issues](issues/README.md).

## The root rule is a resolve error (2026-09-30)

A module root whose clauses break the root rule is refused by the resolver,
for every module root, at the offending clause, before anything runs
([object-model.md](design/object-model.md), "The root rule"). Decided with
the user as a deviation from §6.1 ([README.md](design/README.md),
"Deviations from the language specification"): refused only at
instantiation, a project module nothing instantiated ran under `run` while
`build` refused it. The rule allows exactly the seven combinations of
`Object` and `Value` that work -- none, `Object`, `Object new`, `Value`,
`Value new`, `Object <: Value` and `Object new <: Value` -- and now also
refuses a superclass clause that sends anything but `new`
(`goldens/language/module/root_superclass_sending_other_than_new_is_refused.ns`) and a
`<:` clause that sends anything; `Value <: Value` stays refused. The instantiation
refusal and the image encoder's and decoder's refusals stay for what does not
come through the resolver: a `ResolvedModule` a host assembles by hand, and
an image. The ten `goldens/language/module/root_*` goldens now end with the resolve
error; the editor underlines the clause.

## Are We Fast Yet, stage 1 (2026-09-30)

Plan: [ns-next-are-we-fast-yet-stage-1](superpowers/plans/2026-09-30-1353-ns-next-are-we-fast-yet-stage-1.md);
[execution.md](design/execution.md), "The Are We Fast Yet benchmarks";
[core-library.md](design/core-library.md), "What exists", "The platform"
and "Large integers".
Commits: `e63f2b3` (the plan's) to the commit of this entry.

Seven of the Are We Fast Yet benchmarks -- Sieve, Permute, Queens, Towers,
Bounce, Storage and List -- are runnable programs in
`benchmarks/are-we-fast-yet/newspeak/`, ported from SOMns into Primordial Soup's
module shape and protocol (decided with the user on 2026-09-30, for stage
1), under a harness adapted from Primordial Soup's `BenchmarkRunner.ns`:
the root of the project in that directory, which reaches each
benchmark as `manifest at: 'Sieve'`. Without `--timed` the harness runs each
benchmark once and prints `<Name>: ok`, which `goldens/tool/awfy/` pins under
both lowerings and `ns-next bench` times; with `--timed` it prints each
benchmark's runs per second, measured with `platform time Stopwatch`.
The kernel gained, in Primordial Soup's protocol, `Number`'s `to:do:` and
`to:by:do:` as Newspeak, and ten `MIRROR` rows: `Integer`'s and
`LargeInteger`'s `\\`, `bitAnd:` and `asFloat`, `Float`'s `<=`, `>=` and
`asStringFixed:`, and the clock; the platform gained `time`, whose
`Stopwatch` is the one class of `PlatformFactory.ns` that is an object
rather than a value. No wire tag changed, and no existing golden's outcome.
`THIRD-PARTY-NOTICES.md` carries SOMns's MIT notice and Primordial Soup's
Apache 2.0 licence.

- `d0f747b` — `Number` iterates with `to:do:` and `to:by:do:`, and `Float`
  orders with `<=` and `>=`.
- `4ac53b2` — `Integer` and `LargeInteger` answer `\\`, the remainder of
  floor division.
- `1fa98d5` — `Integer` and `LargeInteger` answer `bitAnd:` over two's
  complement.
- `1cb21b0` — integers answer `asFloat`, and `Float` answers
  `asStringFixed:` rounding as Primordial Soup does.
- `617e365` — `platform time` answers Primordial Soup's `Stopwatch` over a
  monotonic clock.
- `692cf4f` — a loaded stopwatch's test pins its start, and the clock's
  comments say what holds: the origin is per process.
- `f908034` — the harness and Sieve, verified by goldens, with
  `THIRD-PARTY-NOTICES.md`'s SOMns and Primordial Soup entries.
- `e27f026` — the notices introduce all four upstreams, and the harness's
  usage line names the command.
- `d5eeccb` — Permute, Queens and Towers in Primordial Soup's protocol.
- `9d051b3` — Bounce, Storage and List complete stage 1.
- `d462664` — a timed run's scores, and `bench` over the project, are
  checked by shape.
- This commit — the documentation describes the built state.

What the batch left open is in [the issues](issues/README.md): a program's
exit status, and whether to inline `to:do:` and `to:by:do:`. Stages 2 and 3
are built (below).

## Are We Fast Yet, stage 2 (2026-09-30)

Plan: [ns-next-are-we-fast-yet-stage-2](superpowers/plans/2026-09-30-2156-ns-next-are-we-fast-yet-stage-2.md);
[execution.md](design/execution.md), "The Are We Fast Yet benchmarks";
[core-library.md](design/core-library.md), "What exists", "Large integers"
and "The numeric tower".
Commits: `79327d3` (the plan's) to the commit of this entry.

Mandelbrot, NBody and Richards join the seven benchmarks of stage 1 in
`benchmarks/are-we-fast-yet/newspeak/`, ported from SOMns into Primordial Soup's
module shape, and Primordial Soup's own Richards, the Ton80 version, comes
in beside them as `RichardsTon80`: eleven programs under the one harness.
Mandelbrot runs at SOMns's verified 750 and NBody at Are We Fast Yet's
250000 steps (decision 3). The kernel
gained, in Primordial Soup's protocol: an integer's `+ - * < > <= >=`
meeting a `Float` argument, as a `Float`'s meet an integer one; `bitOr:`,
`bitXor:` and `<<` for `Integer` and `LargeInteger`, over two's complement,
and `Integer>>bitInvert` in Newspeak; and `Float>>sqrt`. The platform did
not change. No wire tag changed. One golden's outcome changed on purpose,
`goldens/library/number/large-integer/a_large_integer_meets_a_float` becoming
`a_large_integer_meets_nil`, because a `LargeInteger` receiver now answers a
`Float` argument.

The decisions, each the user's (2026-09-30):

1. Stage 2 follows Primordial Soup's protocol, as stage 1 does; the ports
   translate SOMns's division selectors (`//` is float division there, `/`
   in Primordial Soup) and leave out Richards's tracing, so no `platform
   system` protocol is needed.
2. Both Richards versions come in, as `Richards` and `RichardsTon80`.
3. Mandelbrot at SOMns's verified 750, which answers 50 (Are We Fast Yet's
   `rebench.conf` runs 500), and NBody at Are We Fast Yet's 250000 steps,
   knowing a run takes seconds in a release build.
4. `Mandelbrot.ns` keeps the Computer Language Benchmarks Game's BSD-3 header
   as SOMns carries it; `THIRD-PARTY-NOTICES.md` gets no entry for it.

Mixed arithmetic, a proposal the user had not confirmed when the plan was
written, is built as proposed: `=` stays class-tight and `//` and `\\` take
integers only. Cross-class `=` (with the numeric tower) and `//` with a
`Float` operand were recorded as open, and the kernel's numbers
sub-project built both (below); `\\`
with a `Float` is a refusal Primordial Soup makes too.

- `7e43b4e` — an integer's arithmetic and ordering meet a `Float` argument.
- `3d8db1e` — comments name the modulo selector and describe an integer
  meeting a `Float`.
- `8d8cdc2` — a test's doc comment names the mismatches it really drives.
- `9bf7aa6` — `Integer` and `LargeInteger` answer `bitOr:`, `bitXor:` and
  `bitInvert` over two's complement.
- `d1c5b7f` — `Integer` and `LargeInteger` shift left with `<<`, refusing a
  result that cannot be allocated.
- `5fe6284` — `Float` answers `sqrt`.
- `5977eaf` — Mandelbrot and NBody in Primordial Soup's protocol, at the
  sizes of decision 3.
- `9376304` — the Are We Fast Yet Richards and Primordial Soup's Ton80
  Richards.
- `0cce74c`, `8b61b0a` — the documentation describes the built state, and
  the task review's corrections to it.
- `3409071`, `965f2a4`, `d112046` — what the final review found: the open
  items reconciled, the suite's cost recorded, a shift by a huge count,
  `bitOr:` with `nil` and a `LargeInteger` against NaN pinned, the
  `floatSquareRoot:ifFail:` row appended at the end of `MIRROR`.
- `da2cf64` — the Are We Fast Yet benchmarks leave the suite and run only on
  demand, in nextest's `benchmarks` profile, once at the end of a branch and
  never under a stress mode (decided with the user on 2026-10-01); the three
  stress runs drop from 2227 s to 277 s.

What the batch leaves open is in [the issues](issues/README.md): `//` with a
`Float` operand, and a program-chosen size that a system which overcommits
accepts and then kills the process for. Stage 3 is built (below).

## Are We Fast Yet, stage 3 (2026-10-01)

Plan: [ns-next-are-we-fast-yet-stage-3](superpowers/plans/2026-10-01-1855-ns-next-are-we-fast-yet-stage-3.md);
[execution.md](design/execution.md), "The Are We Fast Yet benchmarks";
[core-library.md](design/core-library.md), "Strings are code points in two
widths", "The collections module (plan 2)" and "A NaN equals a NaN".
Commits: `62cc2c6` (the plan's) to the commit of this entry.

DeltaBlue, Havlak, CD and Json, the last four Are We Fast Yet benchmarks,
join the eleven programs of stages 1 and 2 in
`benchmarks/are-we-fast-yet/newspeak/`, ported from SOMns into Primordial Soup's
module shape, and Primordial Soup's own DeltaBlue comes in beside them as
`DeltaBlueTon80`: sixteen programs under the one harness. A `String` is now
its code points, one byte or four each, so `size` and `at:` are one access.
The kernel gained six `MIRROR` rows, 111 in all -- `String`'s `at:` and
`copyFrom:to:`, `String with:`, and `Float`'s `sin`, `cos` and `asInteger`
-- and `Integer>>timesRepeat:` and `Number>>max:` in Newspeak; `Float>>=`
makes a NaN equal to a NaN. The collections module's `List` gained a first
index, and `Map` and `Set`, insertion-ordered hash tables, joined it; all
three are written here since the collections and strings sub-project. Every
public member of the three shipped modules is documented in place, and
`CLAUDE.md`'s "Conventions" holds the rule. No wire tag changed. Of the
existing goldens, only `goldens/tool/awfy/all_benchmarks_verify.toml`
records a different outcome, a `<Name>: ok` line for each of the five new
programs, and the four `goldens/tool/awfy/*/newspeak.json` project files
list the five new modules. Four other existing goldens' sources changed,
their outcomes not: the comments of
`goldens/library/collection/a_list_grows_past_its_first_array` and
`a_list_index_error_is_caught_as_an_error` name the new growth;
`a_user_subclass_of_list_inherits_its_protocol`'s superclass clause sends
`new: 3`, `List`'s primary factory; and
`goldens/language/class/nesting/nested_override`'s slot starts at
`Stopwatch` rather than `List`, whose primary factory, `new:`, is not the
`new` that `Nested`'s superclass clause sends.

The decisions, each the user's (2026-10-01):

1. Stage 3 follows Primordial Soup's protocol, as stages 1 and 2 do: every
   selector a port sends to a kernel or collections object exists in
   Primordial Soup's `KernelForPrimordialSoup.ns` or `Collections.ns` with
   the same meaning.
2. Primordial Soup's own DeltaBlue joins as `DeltaBlueTon80`, beside the
   Are We Fast Yet `DeltaBlue`, as `RichardsTon80` sits beside `Richards`.
3. `List` is used canonically and made fast: SOMns's `Vector` is
   Primordial Soup's `List`, a queue is `add:` and `removeFirst`, no port
   rewrites an algorithm around a slow operation, and `removeFirst` runs in
   amortized constant time.
4. `Map` and `Set` keep their entries in insertion order and their hash
   table in a `lazy` slot, as Primordial Soup's keep it in a `transient`
   one; that an image carries a lazy slot's value is recorded in
   [the issues](issues/README.md).
5. Strings are optimized now: the two widths come forward onto today's
   arena.
6. CD is a module like all the others: `RedBlackTree.ns` becomes nested
   classes of `CD`.
7. The sizes are Are We Fast Yet's `rebench.conf`'s: DeltaBlue 12000,
   Havlak 1500 (6102 loops, 5213 nodes), CD 250 (10830 collisions), and
   Json parsing once, its 100 being a repetition count; `DeltaBlueTon80`
   keeps Primordial Soup's 100 and 100.
8. Mandelbrot stays at 750, SOMns's verified size, and the documentation
   is corrected: Are We Fast Yet's `rebench.conf` runs 500.
9. The licences go into the files: `Havlak.ns` carries Google's Apache 2.0
   text and `CD.ns` Purdue's and Apple's BSD-3 text, as SOMns's files do,
   with no `THIRD-PARTY-NOTICES.md` entry of their own; the notices'
   introduction is corrected.
10. The collections' representation is private, where Primordial Soup's is
    protected; only `List`'s `size_` stays protected, and the three hooks
    through which `IdentityMap` changes `Map`'s comparison.
11. A NaN equals a NaN, and every NaN hashes alike, so that a `Float`'s
    equality is an equivalence (§3.1.1); the ordering and the arithmetic
    stay IEEE's.
12. The public API of the shipped modules is documented: every `public`
    member of `Kernel.ns`, `PlatformFactory.ns` and `CollectionsFactory.ns`
    has a comment saying what it answers, takes and signals, and
    `CLAUDE.md` holds the rule.

- `62cc2c6` — the plan, and whether an image carries a lazy slot's value
  recorded in [the issues](issues/README.md).
- `b88a8df` — a `String` is its code points, one byte or four each.
- `aded6a5` — a `String` answers `at:` and `copyFrom:to:`, and `String
  with:` a one-character string.
- `08058e2` — restores the space the previous task dropped from `Symbol`'s
  class header.
- `1b4a172` — `Float` answers `sin`, `cos` and `asInteger`; `Integer`
  `timesRepeat:` and `Number` `max:`.
- `d2d58d0` — `List` keeps a first index so that `removeFirst` moves
  nothing.
- `44e8507` — its golden pins a queue moving its elements to the front, and
  a sort from an offset.
- `62c987c` — `Map` and `Set`, insertion-ordered hash tables.
- `cd84f5f` — a NaN equals a NaN, so a `Float`'s equality is an
  equivalence.
- `0b1b051` — a unit test pins NaNs of different bit patterns equal and
  hashing alike.
- `0636fed` — DeltaBlue and `DeltaBlueTon80` join the harness.
- `d2c642f` — Havlak joins the harness.
- `e2bb0f5` — CD, with its red-black tree folded in, joins the harness.
- `03e6d0a` — Json joins the harness.
- `1c59050` — the project file separates Json and List as it does every
  other module.
- `eb089c1` — every public member of the shipped modules says what it does,
  and `CLAUDE.md` holds the rule.
- `dcb3e51` — the descriptions come before their reasons, and say what
  each refuses.
- This commit — the documentation describes the built state.

What the batch leaves open is in [the issues](issues/README.md): the baseline
over all sixteen programs, whether an image carries a lazy slot's value,
`ns-next run` ending in a panic when its output pipe closes early,
`Object>>printString` answering `an Object` for every class that does not
override it, and `to:by:do:` with a step of 0, which never ends from a
receiver at most `stop`.

## The baseline over all sixteen programs (2026-10-02)

The fourteen Are We Fast Yet benchmarks and Primordial Soup's Richards and
DeltaBlue, measured at `7afe9a6` as [execution.md](design/execution.md)'s
protocol asks, before road step 2's second plan (decided with the user on
2026-09-30): three pinned release builds told apart by `-C metadata`, three
rounds with the builds' order rotated, `bench --iterations 10` per
benchmark and the harness's `--timed` in each round. The pooled figures,
their ranges and what the measurement does not cover are in
[execution.md](design/execution.md), "The Are We Fast Yet benchmarks",
under "The baseline". The builds' medians lie within 3.1% of each other on
every benchmark; the slowest programs, Havlak and CD, take about 5.2 s and
4.9 s a run, Mandelbrot 4.0 s and NBody 2.6 s.

- This commit — the baseline recorded, and the next step named.

## The eight-byte value (2026-10-02)

Plan: [ns-next-eight-byte-value](superpowers/plans/2026-10-02-1310-ns-next-eight-byte-value.md);
[object-model.md](design/object-model.md), "Values and objects".

Road step 2's second plan ([ROADMAP.md](ROADMAP.md)), built in stages each green, as decided with the user
the same day. A `Value` is one tagged 64-bit word with Spur's tags: a
handle, a `SmallInteger` of 61 bits, `nil`, `false` and `true` under one
constant tag, and a `SmallFloat64`; every integer beyond 61 bits is a
`LargeInteger` and every float outside the `SmallFloat64` range a boxed
`Float`, so each number keeps one representation. `Value` is opaque, in
`crates/ns-runtime/src/heap/value.rs`, made by constructors and read
through accessors and `ValueKind`. A heap object, a register and a copied
closure value store a bare eight-byte `Word`; `Heap::store` checks in a
debug build that the value it stores carries the heap's id and current
epoch, so a stale handle is caught where it is stored. `SmallInteger`
arithmetic works on the tagged words, shared by `IntegerBinary` and the
leaves. A release `Value` is 8 bytes (16 before), `Signal` and
`EvaluationResult` 40 (48 before); `Result<Step, Signal>` stays 56 and
`Object` 56. The wire gained no tag: an integer that fits `i64` travels as
an `i64` and the decoder decides by the 61-bit range, and a float, boxed or
not, travels as an `f64` ([image-format.md](design/image-format.md),
"Integers and floats on the wire"). The worst case of a rejected load is
now about 23.1x the graph section's bytes in a release build, an `i64`
beyond 61 bits decoding to a `LargeInteger` ([memory.md](design/memory.md),
"The interim cost, and the one question still open").

- `c9f4818` — the design: the value is built in seven stages, each green.
- `e530708` — the implementation plan, and why floor division untags both
  operands.
- `8a7b8b3` — `Value` answers through constructors, accessors and the
  `ValueKind` view.
- `0145094` — the runtime's and the CLI's sources read and make values
  through the API.
- `f21b0a0` — the tests read and make values through the API.
- `0e230fe` — `Value` is opaque and lives under `heap`, beside the handles
  it takes apart.
- `87e33ea` — an index, size or count beyond every `SmallInteger` is refused
  as out of range, not as a type mismatch
  (`goldens/library/collection/an_index_or_size_past_every_small_integer_is_out_of_range.ns`).
- `e5887f7` — a `SmallInteger` has 61 bits, and every integer beyond them is
  a `LargeInteger`, in the leaves, the compiler's literals and the decoder;
  five goldens' outcomes moved where an integer crosses 2^60.
- `90c9681` — a float outside the `SmallFloat64` range is a boxed `Float`
  (`goldens/library/number/float/a_float_beyond_the_immediate_range_behaves_as_any_float.ns`).
- `0d8c4b4` — a value is one tagged word, Spur's tags, in a release build.
- `34c37c8` — a heap object stores bare words, and a store checks the value
  it stores.
- `9e300b4` — `SmallInteger` arithmetic works on the tagged words, one test
  for both operands.
- `7f52e8b` — a value passes by value, now that it is one word.
- `b4d76e2`, `2c67bac` — the documentation describes the built state; a
  handle's index is private to the `heap` module, `heap.rs` and its
  submodules.
- `f9df7fc` — what the eight-byte value moved, measured on all sixteen
  programs and the microbenchmarks.

**The final whole-branch review** (on Fable) found nothing Critical and two
Important findings, closed in one commit with its minors:

- `b3d5d1b` — `Heap::load` and `Heap::store` are `pub(crate)`, since a stored
  `Word` carries no brand and a public pair would carry a value from one
  brand to another; `Value::small_integer` refuses an integer outside 61 bits
  with an `assert!` in every build rather than wrapping it in a release
  build; `push_activation` extends the register file in one step; a crafted
  `LITERAL_SMALL_INTEGER` beyond 61 bits is pinned to load as a
  `LargeInteger`; a release-build test pins `Frame` at 112 bytes and its
  arena entry at 120; stale comments and figures corrected.
- This commit — the milestone lists the branch's last commits.

**Measured** by the protocol of the baseline over all sixteen programs
([execution.md](design/execution.md), "The Are We Fast Yet benchmarks"), in
one sitting against the tree the branch started from: every
source got faster, the sixteen programs by 12% (NBody) to 27% (Bounce),
the microbenchmarks by 12% to 37% (`bench_loop.ns`), the two trees' ranges
disjoint on every one; `vm::run` is 6,978 instructions. The figures are in
[execution.md](design/execution.md), "What the eight-byte value moved".

What the branch leaves open is in [the issues](issues/README.md): whether
`Object>>==` should compare two `LargeInteger`s by state, as it does two
boxed floats; a float literal outside the immediate range allocating a
`Float` each time it runs; a `Word` crossing heaps through the public
payload fields; and `Float>>printString` printing 1.0e303 without an
exponent.

## The compact instruction encoding (2026-10-02)

Plan: [ns-next-compact-instruction-encoding](superpowers/plans/2026-10-02-1910-ns-next-compact-instruction-encoding.md);
[execution.md](design/execution.md), "The compact instruction encoding".

The step the road puts after road step 2 ([ROADMAP.md](ROADMAP.md)), designed with the user and built the
same day, in stages each green. A compiled body is stored and run as
fixed eight-byte instructions, `CompactInstruction`, a `#[repr(u8)]` enum
with no heap field (`crates/ns-runtime/src/bytecode/compact.rs`), and
everything that does not fit eight bytes sits in side tables of its
`EncodedBody`: the constants, the allocated literals, a `SendSite` per
send, a block per `MakeClosure`, the mirror sites, the array element
registers, and the full `Instruction` of anything with no eight-byte form.
`Instruction` stays the vocabulary: both lowerings and the image decoder
emit into a `CodeBuilder`, which encodes at once, and every tool reads a
body back through an exact decoded view. One instruction is one slot, so
the program counter stays an instruction index and the wire format gained
no tag. `nil`, the Booleans and a 32-bit integer load from the slot, any
other immediate from a table of `Immediate` words, which hold no handle;
each send kind has forms for no, one and two arguments and a wide form,
and each of the nine integer operations an opcode of its own. Each
instruction's effect is one function its narrow arm and the out-of-line
`run_wide` share. `NS_NEXT_STRESS_WIDEN_INSTRUCTIONS`, a fourth stress mode,
encodes every instruction in its wide form, and goldens and tests pin the forms
no measured program reaches.

- `de1a227` — an `Immediate` is a value that holds no handle, for code to
  carry its constants.
- `a11726b` — the compact encoding, eight bytes an instruction, and its
  exact round trip.
- `d433061` — a compiled body is stored and run as eight-byte
  instructions, read back through a decoded view.
- `9db6097` — each send kind joins its own path, so the loop builds no
  shared pending send.
- `ac35d48` — every wide form runs, under `NS_NEXT_STRESS_WIDEN_INSTRUCTIONS`
  and in goldens past every narrow limit (`goldens/runtime/encoding/`,
  `crates/ns-runtime/tests/compact_encoding.rs`).
- `784fda7` — what the compact instruction encoding moved, on all sixteen
  programs and the microbenchmarks.
- This commit — the documentation describes the built state.
- "a body past the register ceiling compiles, and raises when it runs" —
  under both lowerings, a body that needs more than `u16::MAX` registers
  compiles to one that raises `Literal::BodyTooLarge`'s error (literal tag
  11) when it runs, where the optimized lowering's counts wrapped silently
  in a release build and the reference lowering panicked.
- "an image too large for its fields is refused, and a too-large clause
  message raises" — `image::snapshot` answers an error where a count a
  program decides passes its 16- or 32-bit field, rather than aborting, and
  a factory of more than 65,535 parameters raises the too-large error from
  its `<:` clause message rather than an arity mismatch.
- The follow-ups closed (`b4fcb2a`, `ff63ad5`, `2f84e1f`, `a4910ce`,
  `2ec4c22`, and this commit) — every patched target, the visit's first
  error and the wide form past each table are pinned; an encoded body's
  tables and sites are private to `bytecode::compact`, read through inlined
  accessors, with `vm::run` unchanged by them (the figures are in
  [execution.md](design/execution.md));
  two `CompiledCode`s are equal when they mean the same, a float literal
  by its bits; loading decodes each body once; and a source of more than
  `u32::MAX` bytes is refused by `ns_syntax::lex`, which `parse` and
  the language server's analysis go through, before it is lexed.

**The gate.** Before anything was built, a throwaway copy ran `vm::run` on
the eight-byte slots and was measured against `master` by the protocol of
"What the eight-byte value moved": thirteen of the sixteen programs got
faster by 0.3% to 6.5%, but `bench_loop.ns` got 3.9% slower, separated.
The user decided on those numbers to build the slots and to profile the
loss, so the 32-bit stream the plan held in reserve was never measured.

**The join.** The branch's first loop kept the loss (+3.5% on
`bench_loop.ns`). An `xperf` profile traced it to the one join after the
match where the four send kinds met: LLVM built their pending send as a
stack aggregate with narrow stores, read it back as a byte and dispatched a
second jump table on the kind. One send path per kind, each arm breaking
out of its own kind's labelled block, removed it (`9db6097`).

**Measured** in one sitting against the tree the branch started from,
`227e5c1`, three pinned release builds a side: twenty-one of the
twenty-four sources are faster, by 1.2% to 5.4%, seven of them with
separated ranges (CD -4.8%, `bench_megamorphic.ns` -5.4%, `bench_loop.ns`
-1.9%); List, Permute and `bench_send.ns` move by +0.1% to +0.3%, inside
their ranges. `vm::run` was 8,525 instructions with a stack frame of 0x3A8
bytes at `9db6097`, against 7,000 and 0x358; its size now is in
[execution.md](design/execution.md), "What the compact instruction
encoding moved".

What the branch leaves open is in [the issues](issues/README.md): the
threaded loop through `become`, measured on a throwaway copy; an
`IntegerBinary` form with an immediate operand; the memory the encoding
saves, counted but not measured; and the task reviews' minor findings under
"Missing tests" and "Code quality follow-ups".

## The object representation (2026-10-03)

Plan: [ns-next-object-representation](superpowers/plans/2026-10-03-1338-ns-next-object-representation.md);
[object-model.md](design/object-model.md), "The object layout".

Road step 3a ([ROADMAP.md](ROADMAP.md)), the first of road step 3's two plans, designed with
the user on 2026-09-29 and 2026-10-03 and built in thirteen stages, each
green. Every object in the arena is one `Box<[u64]>` in road step 3's final
layout: a header word -- the dispatch guard in bits 0-21, the format, a
`LargeInteger`'s negative bit, a 22-bit identity hash and the word count --
then the class word, then the fields. The handle stayed the arena index
until road step 3b put the objects in the space ("The object space"
below).

- `5e4d12c` -- the reserved guard values are the three lowest ids (`NONE`
  0, `VACANT` 1, `FORWARDED` 2), and minting stops below 2^22.
- `015c359` -- mixins, applications and compiled code have per-heap ids
  (`MixinId`, `ApplicationIndex`, `CodeId`, `heap/tables.rs`), and the
  application cache is keyed by them.
- `f8eec8d` -- the applied clause packs into one `SmallInteger` (mixin id,
  clause index, builtin tag: 32, 23 and 6 bits), and more than 2^23 clauses
  is a resolve and a decode error.
- `e860e36` -- nothing outside the heap module names an object's or a
  frame's Rust payload; callers build through typed allocations and the
  value types of `heap/records.rs`.
- `f68925a` -- `Symbol` is a subclass of `String`; `Symbol new` is refused
  and `String new` answers an empty string, each pinned by a golden.
- `92789ed` -- every object has a header word, and the identity hash is 22
  bits wide, wrapping and skipping 0; the decoder refuses a wider one
  (`IdentityHashTooWide`).
- `8d9b2d0`, `c210b40` -- instances, arrays, large integers, boxed floats,
  strings and symbols are words read by format; a `LargeInteger`'s digits
  are lent in place to `=`, `hash`, the comparisons and the sign tests.
- `9381ef9`, `465c184` -- reified frames are objects of the frame format,
  ten fixed fields and the whole register file, and the frame arena goes;
  the kernel's `Activation` object is the frame object itself. A married
  frame is pinned across a move and a collection.
- `88a046e` -- closures are words: code id, captured frame, feedback base,
  copied values.
- `92b13f1` -- class objects are eight words, `Format::Class` a format of
  its own, and a value-class refusal is heap data rendered when `new`
  refuses.
- `f4067d1` -- each arena slot is one block of words, traced by format
  (`trace_block`).
- `c5bd218`, `f7b8382`, `5d8af37` -- frames are object records on the wire
  (`OBJECT_FRAME`, 10; the activation record's 9 retired), and the decoder
  sizes every record in a first pass before it allocates, then fills each
  placeholder in place; a rejected load's transient peak is about 12.0x of
  the graph section's bytes in a release build and 16x in a debug one, plus
  at most 4x of the symbol section's ([memory.md](design/memory.md), "The
  amplification bound of a rejected load"), where it was 23.1x and 28.9x.
- `efc1854` -- a symbol object's `Symbol` is one probe of a per-heap inverse
  map kept in step with the canonical symbol table, where it rebuilt the
  text and looked it up in the interner on every call; a closure is built
  without a temporary list of its copied values.
- `c1b07d7`, `235f7e4` -- the documentation describes the built state and
  records the measurement.
- `a6df1aa` -- the final review's fixes: `Heap::fill_frame`, the one public
  way to rebuild a frame object at another size, gives way to a one-field
  `frame_set_uncontinuable`; `symbol_value` and `fill_placeholder_class`
  debug-assert what they rely on.

Measured against `5fc230b`, nineteen of the twenty-four sources are slower
with separated ranges, by 3.6% to 30.5% ([execution.md](design/execution.md),
"What the object representation moved").

What the branch leaves open is in [the issues](issues/README.md): lending a
`LargeInteger`'s digits to its arithmetic; `reserve_for`'s cap in elements;
the recorded guard and the slot-access check, with road step 5; the ids'
reclamation and a weak application cache, with live editing; and the task
reviews' minor findings under "Missing tests" and "Code quality follow-ups".

## The object space (2026-10-03)

Plan: [ns-next-object-space](superpowers/plans/2026-10-03-1934-ns-next-object-space.md);
[memory.md](design/memory.md), "The object space".

Road step 3b ([ROADMAP.md](ROADMAP.md)), the second of road step 3's two plans, designed with
the user on 2026-09-29 and 2026-10-03 and built in six stages, each green.
The arena of boxed blocks gives way to one object space in `ns-memory`'s
reservation, the memory layer's first user: every object lies end to end in
it, its header word, class word and fields as road step 3a laid them out,
an overflow word before the header past 254 words; a handle is the 64-bit
byte offset of the header; allocation bumps the top and writes the object in
place; and the collector marks in the header and slides the survivors down,
forwarding every handle through a live-word bitmap. Three decisions were
taken with the user while planning: the live-word bitmap with a prefix count
per 64 words as the forwarding table; no debug no-access protection of
vacated pages until generated code dereferences addresses; and running out
of memory aborts, as a failed `Vec` push does.

- `bd88e422` -- the memory layer lends its committed read-write prefix in
  O(1) (`Reservation::prefix`), the end of the prefix kept as a field.
- `6d267ed6` -- marking sets the header's mark bit, and marking and
  forwarding read an object's pointer words through one enumeration,
  `pointer_ranges`; the mark-bit side table goes.
- `bf97b794` -- a handle is a 64-bit byte offset, a `NonZeroU64`, still
  backed by arena slots; `Resolved` grows from 16 to 24 bytes in a release
  build.
- `f92a1e1a` -- the object space (`heap/space.rs`): a 64 GiB reservation,
  a 256 KiB first commit that at least doubles as it grows, a bump of the
  top, the overflow word and the walk, built and tested on its own.
- `3f720bac` -- objects live in the space; a collection slides the
  survivors down through a live-word bitmap (`heap/compaction.rs`) and
  gives back committed memory past twice its next limit; the trigger
  counts bytes, with a 512 KiB floor; the stress mode `MOVE_OBJECTS` shifts
  every object by a distance that varies with the epoch.
- `14b6aaab` -- every allocation writes its object in place in the space,
  and the per-object Rust allocations go; the decoder refuses a class
  record whose placeholder has another size, where it rebuilt the object.
- `0260344e` -- the object access path inlines again: `pointer_words`,
  `pointer_words_mut` and `pointer_word` are `#[inline(always)]`, after a
  profile found `pointer_words` outlined and holding 5.3% to 8.2% of three
  programs' samples.
- `644c9609` and the documentation commit after it -- the decoder's
  amplification bound recomputed for the space: a rejected load's transient
  peak is about 10.7x of the graph section's bytes in a release build and
  16x in a debug one, plus at most 4x of the symbol section's
  ([memory.md](design/memory.md), "The amplification bound of a rejected
  load"), where it was 12.0x and 16x; the documentation describes the built
  state and records the measurement.

Measured against `9507d02`, the tree the branch started from, seventeen of
the twenty-four sources are faster, ten with separated ranges, by 3.8% to
22.1% (`bench_block.ns`); Mandelbrot, `bench_loop.ns` and NBody are 1.5% to
2.5% slower, separated; Havlak's peak working set falls from 41.9 MB to
30.2 MB ([execution.md](design/execution.md), "What the object space
moved").

What the branch leaves open is in [the issues](issues/README.md): a
Newspeak-level out-of-memory error; the debug no-access protection of
vacated pages, for road step 8's generated code; the encoder's 32-bit
object ids, which abort past about four billion objects; and the three
slower programs, not profiled.

## Code folding, the structure view and the fault-tolerant editor parse (2026-10-04)

Plans: [editor-folding](superpowers/plans/2026-10-03-2341-editor-folding.md)
and [editor-structure-view](superpowers/plans/2026-10-04-0134-editor-structure-view.md);
[editor-support.md](design/editor-support.md), "Folding" and "Structure",
and [frontend.md](design/frontend.md), "Recovery".

Code folding in the JetBrains plugin -- comments, class bodies, class sides,
method bodies, closures and slot sections -- from fold ranges the language
server computes from the AST, and, to keep them while a file is typed, a
parse that answers a module for every source. One parser serves both
entries: `parse` still refuses any error, so nothing compiled sees a
recovered module, and `parse_for_editor` answers the recovered module, the
tokens, the comments' spans and every diagnostic.

- `b9eb15fe` -- the AST records the brackets an editor folds between,
  `Delimiters` on five fields.
- `eb81de21` -- `ns-syntax` answers comment spans and a module for every
  source, `parse_for_editor`.
- `0055b5d1` -- setter chains and nested pattern literals are depth-guarded.
- `a6e7ec77`, `87b54e89` -- a method body, a statement or a class side with
  an error no longer takes the class with it: an erroneous statement is
  parsed again, bounded at the member start that holds its first error.
- `3c9d93b4` -- an unclosed bracket, slot section or type annotation stops
  before its owner's close.
- `f53ed264`, `830d56a6` -- recovery leaves a declaration without a name
  out instead of naming it empty; a member inside a block, or inside a
  parenthesis in one, is the block's content.
- `299ed394` -- the language server analyses a file with syntax errors as
  recovered: colours and resolver errors survive, and the findings are the
  lexer's, the parser's and the resolver's together.
- `d03bea53` -- the server announces `foldingRangeProvider` and answers
  `textDocument/foldingRange`; `54482605` and `931bbcfd` -- its design and
  the recovery cases left as they are, pinned.
- `318e2f84`, `6fe7299f` -- the recovery's work has one budget per token of
  the source, since the speculative member parses nested exponentially
  without one; the folds' remaining cases pinned.
- `7b723070`, `b8d096e1` -- the member-start lookahead is paid for from the
  budget and walking the class to an owner's closer no longer is, so the
  parse stays linear and ordinary edits keep their members.
- `d289c340`, `986774ac` -- a chain of messages is dropped and walked link
  by link (`Send`'s `Drop`, `Send::receiver_chain`, the resolver's
  `resolve_send`), so no source length overflows the stack of the parser,
  the resolver or the server.

The plugin needed no code for folding: the platform's `LspFoldingBuilder`
serves every language, which `runIde` confirmed by hand.

The structure view, breadcrumbs and sticky lines
([editor-support.md](design/editor-support.md), "Structure"):

- `1aaad782` -- the server answers `textDocument/documentSymbol` from the
  recovered AST: each class with its factory and its members in source
  order, the temporaries under their methods, each member with its
  effective access.
- `cbd75587`, `528cb33f` -- the platform's structure view for a language
  server shows one icon per symbol kind and so cannot show access, so the
  plugin has a structure view of its own that draws the access icon beside
  the kind's, as Java's does, and switches the platform's off for its
  client; breadcrumbs and IntelliJ's sticky lines stay the platform's, from
  the same symbols. The view asks again while the server has not opened the
  file, and keeps asking for a server that starts late.
- `d64b1c02` -- the design and the plugin's description. Checked by hand
  under `runIde`.
- `89a52830`, `191ea7d2` -- the tree is flat: under each class its factory,
  then its instance-side members, then its class-side methods, each in
  source order, with no node for a side, so breadcrumbs and sticky lines go
  from a class straight to its member. A class-side method carries `class`
  in its `detail` (`public class`), and the plugin lays IntelliJ's static
  mark over its kind's icon, as Java marks a static member; the icon the
  plugin gave a side's symbol kind is gone with the sides.
- `d10d8ae8` -- each element of the plugin's structure view has a base
  icon and a hover text: the root class `Root class`, a
  nested class the class icon (`Public class`), a factory the function icon
  (`Factory method`), a slot with a getter only or a temporary declared
  with `=` the constant icon, a slot with a setter or any other temporary
  the variable icon, a method `Protected method` or, on the class side,
  `Public class method`. The server sends an immutable temporary as
  `Constant`, a mutable one as `Variable`.
- `78690ce4` -- the root class has an icon of its own, a blue `N`, and a
  nested value class an orange `V`, drawn as the platform's new-UI node
  icons, with hovers `Root class`, `Root value class` and `Public value
  class`; the server adds `value` to a value class's `detail`. For the root
  the answer is exact, the root rule's (`ns_runtime::root_class_is_value`,
  which `load_root_class` now builds from too); for a nested class it
  follows the resolver's binding of each clause's receiver, an
  approximation.
- `9d8f9a76`, `5c87d414`, `db10f9a5` -- hovering a row's icon says what
  hovering its text says, the row icon carrying the hover as its own
  tooltip; only the module's class is the root; a nested class's
  value-ness is decided in linear time and in any order; `load_root_class`
  reads the root's shape once; fold placeholders are three ASCII dots, in
  the editor's own font.
- `a148c499` -- a file selected in the Project view and not open in an
  editor shows its structure: the server answers `documentSymbol` for a
  `file` URI it never opened by reading the file from disk (an open
  document still wins), and the structure view starts the client when none
  is running, which the platform does only for a file opened in an editor.
  The last answer is kept on the file per document stamp, so the tool
  window's new model on every rebuild shows the tree at once rather than
  empty first.

What the branch leaves open is in [the issues](issues/README.md): under
"Defects that change a correct program's output", the compiler's recursion
along a long chain of messages, which aborts `ns-next run` on a valid
program, and the AST's derived `Clone`, `PartialEq` and `Debug`, which
recurse the same way; under "Known defects and gaps", four limits of the
recovery, the structure view's stale tree after a timeout and duplicate
requests, and the agreement test's assumption that no warning exists.

## ns-next-analyzer: one binary for looking at Newspeak without running it (2026-10-04)

Plan: [ns-analyzer](superpowers/plans/2026-10-04-1406-ns-analyzer.md);
[editor-support.md](design/editor-support.md), "The editor tooling, `crates/ns-analyzer`" and
"Testing".

`ns-next` runs programs -- `run`, `run-corpus`, `load`, `bench`, `build` --
and `ns-next-analyzer` looks at them without running any: `lsp`,
`dump-tokens`, `parse`, `parse-corpus`, `disasm` and `inspect`. The crate
The editor tooling is the crate `ns-analyzer`, and it holds the commands that
only read (`parse`, `parse-corpus`, `disasm`, `inspect`), with the arguments,
output and exit statuses they always had. What both binaries need --
loading and resolving a source file, collecting `.ns` files, printing
diagnostics -- is the library crate `ns-tooling`, which depends on `ns-syntax`
and `ns-runtime` only, so the language server's dependencies never reach
`ns-next`.

There is one test suite for every commit and every stress mode:
`ns-analyzer`'s tests, the disassembly snapshots and the image tests among
them, run with the workspace's, where the language server's had been a group
of their own. The JetBrains plugin starts `ns-next-analyzer lsp`, and its
third-party notices cover `clap`, its dependencies and `windows-sys`.

Commits: `b3b50791` the rename, `67d13ea9` `ns-tooling`, `5a5746a3` and
`2b462bd7` the moved commands and one suite, `4b3f34af`, `b6faa3dc` the
documents.

## Generations (2026-10-04)

Plan: [ns-next-generations](superpowers/plans/2026-10-04-2030-ns-next-generations.md);
[memory.md](design/memory.md), "Generations";
[image-format.md](design/image-format.md), "The image under generations".

Road step 4 ([ROADMAP.md](ROADMAP.md)), built in six stages, each green. The object space gains a young
generation at the low end of its reservation: two survivor spaces of
1 MiB and an eden of 8 MiB below the old space, young being one comparison
against the nursery's end. A Cheney scavenger copies the nursery's
survivors into a survivor space, or the old space once their age reaches a
threshold that adapts by Strongtalk's age table under HotSpot's rule; a
write barrier in `heap.rs`'s store accessors keeps a remembered set of old
objects naming young ones; objects of 32 KiB and more, and those that find
eden spent, are allocated old and born remembered; the full collection
marks both generations and compacts them into the old space; an image load
tenures once before the graph pass, which allocates old; and a fifth stress
mode, `NS_NEXT_STRESS_COLLECT_NURSERY`, scavenges at the safepoints its schedule
picks and verifies the remembered set before each of those scavenges, while
every debug-build scavenge poisons the nursery it vacated.
Four decisions were taken with the user while planning: verification and
poisoning, not page protection, to find a missed barrier; the full
collection compacting both generations into the old space; the nursery's
sizes after HotSpot's ratio, with Primordial Soup's large-object and
remembered-set limits; and one tenure per load, between the platform paths
and the graph pass.

- `b0c75d4e` -- the object space is two survivor spaces, eden and the old
  space; every allocation still goes old.
- `031c8063` -- the header's age and remembered bits are written; a write
  barrier and a remembered set behind the store accessors; large objects
  and born-remembered allocations.
- `3ecf595d` -- the copying scavenger with age-based tenuring, built and
  tested on bare heaps; `ba12a6b3` -- the stress mode `MOVE_OBJECTS` relocates
  the remembered set; `0e204a7c` -- the scavenge checks a canonical symbol's
  heap and epoch before it rebrands it.
- `2fb40892` -- the full collection compacts both generations into the old
  space.
- `4120cd53` -- the run loop's safepoint scavenges, an image load tenures,
  and every heap allocates young; `547831f0` -- a release build expects the
  past survivor space to go unnamed.
- `2b238e00` -- the stress mode `COLLECT_NURSERY`, which verifies the remembered
  set, and the poison over vacated nursery memory.
- The documentation commit after them -- the design documents describe the
  built state and record the measurement.

Measured against `f7d8efdb`, the tree the branch started from: six of the
twenty-four sources are faster with separated ranges, by 5.1% to 9.9%
(`bench_block.ns`), CD by 8.3% and Havlak by 7.7% among them; every
source's full collections fell, Havlak's from 780 to 85 and CD's from
18,844 to none; the barrier holds 0.1% to 0.3% of the samples. Sieve is
6.8% slower, separated, and Permute, RichardsTon80 and the allocating
microbenchmarks 1.5% to 4.5%, from the first touch of eden's pages in a
short process ([execution.md](design/execution.md), "What generations
moved").

What the branch leaves open is in [the issues](issues/README.md): eden's
first-touch cost and the sizes that would trade it; statistics that cannot
show why Havlak still collects in full; the constants the plan chose for
the user to confirm; and the tests and comments its reviews deferred. The
next work is the kernel completed to Primordial Soup's core API, then
road step 5 ([ROADMAP.md](ROADMAP.md)).

## `newspeak.json`, its schema and running projects (2026-10-05)

Plan: [ns-next-project-file-schema](superpowers/plans/2026-10-05-0013-ns-next-project-file-schema.md);
[image-format.md](design/image-format.md), "Packaging";
[editor-support.md](design/editor-support.md), "The project file and
running projects".

A project is the directory its `newspeak.json` describes. The application
module's key is `main`; `modules` is optional, `scripts` names command
lines whose arguments `ns-next run --script <name>` and `ns-next bench
--script <name>` hand to `main:args:`, before any given after `--`, and
every other key is ignored. A script name written twice is refused, as a
key written twice is. The rules are in `crates/ns-cli/src/project.rs`, each
with a message of its own, and `schemas/newspeak.schema.json` states them
for editors; no validator crate was added, and
`crates/ns-cli/tests/project_schema.rs` holds the reader and the schema to
one another over a table of files. The JetBrains plugin bundles the schema
for every `newspeak.json`, takes an "ns-next path" in its settings, and
runs or benchmarks a project from a "Newspeak" run configuration, created
by a play button beside `main` and each script.

- `b44d6a2d` -- a project is the directory its `newspeak.json` describes;
  `1edfaac5` -- its key is `main`, other keys are ignored.
- `df4d0583`, `1b33f4db` -- the schema, and a reader held to it.
- `cbfea8da`, `047efd99` -- `scripts` and `--script` for `run` and `bench`.
- `edfa86ec` -- the plugin gives every `newspeak.json` the schema.
- `896103ae`, `1b823f8e`, `2fd6ddc1`, `fe598325` -- the ns-next path setting
  and the "Newspeak" run configuration.
- `276e8e1f`, `34e8e22e`, `fb5d8ee5`, `d7d0b74d` -- the play buttons.
- `8ff9e7ef` -- a script name written twice is refused.
- `7f6c8bf3`, `14fd772b`, `5ee14b2e` -- the documentation, and the
  plugin's description and change notes.
- `d5aa2f68` -- the repository's own `.ns` files are indented with spaces,
  not tabs; `crates/ns-cli/tests/source_formatting.rs` checks every tracked
  one outside `corpus/`, and CLAUDE.md states the convention.
- `c942d4b9`, `7723df40`, `8d0aaab4` and the documentation after them --
  the final review's fixes: a script name that is empty or begins or ends
  with whitespace is refused by the reader and the schema; the plugin
  passes a script as one token, `--script=<name>`, so a name may start
  with `-`; a relative project file is the IDE project's, to run it and to
  recognise its configuration; configurations from the play button get
  unique names; the tests delete their temporary directories.
- `f6c36362` -- a script is one string, split into arguments as a POSIX
  shell splits a command line, the same on every platform and with nothing
  expanded (`crates/ns-cli/src/command_line.rs`); the array form is
  refused, and so, when the file is read, is a script with an unterminated
  quote or a backslash at its end.

What the branch leaves open is in [the issues](issues/README.md): a script
recorded into an image, so that `load` could start one with it.

## A module runs from the play button beside its `main:args:` (2026-10-05)

Plan: [module-play-button](superpowers/plans/2026-10-05-1225-module-play-button.md);
[editor-support.md](design/editor-support.md), "The project file and
running projects", "Structure".

A module `ns-next run <file>.ns` can start -- its root class built with
`new`, written or omitted, and a public instance-side `main:args:` -- gets
a play button beside `main:args:` opening Run, Debug and Benchmark, and "Run" in
its context menu. The plugin reads that from the analyzer's document
symbols, not from a parser of its own; the last answer per file and
document stamp is kept by a project service, `DocumentSymbolCache`, which
the structure view and the run markers share. The line marker never waits
for the server: it asks on a pooled thread and restarts the file's daemon
once the answer is kept. The "Newspeak" run configuration's program is a
project's `newspeak.json` or a `.ns` module; a module takes no script, as
the CLI refuses `--script` with a source file.

- `ba51fceb` -- an analyzer test pins the document symbols the button is
  read from: `new` written or omitted, a public instance-side `main:args:`
  named by its pattern.
- `db57cb1d` -- the document symbols are kept in a project cache the run
  markers can share.
- `9c95ce5b` -- a Newspeak run configuration runs a `.ns` module as well as
  a project.
- `719b7465` -- the play button beside `main:args:`.
- `25e82962` -- "Run" in the context menu of a runnable module.
- `2231aebc`, `f17815c2` -- the design document, the plugin's description
  and change notes, and the check under `runIde`.

What the branch leaves open is in [editor-support.md](design/editor-support.md),
"Known gaps": no automated test reaches the play button through a running
server.

## The kernel's aligning sub-project (2026-10-06)

Plan: [ns-next-kernel-aligning](superpowers/plans/2026-10-06-0311-ns-next-kernel-aligning.md);
[core-library.md](design/core-library.md), "The kernel completed to
Primordial Soup's core API", "Decisions".

The first of the six sub-projects that complete the kernel to Primordial
Soup's core API. The closure class is `Closure`, as §5.1.8 names it, and
`Message>>sendTo:` replaces `sentTo:`. `Array>>at:put:` answers the value it
stored, and `Array>>do:` reads each element as it goes and sends `value:` to
whatever it is given. `whileTrue:` and `whileFalse:` send `value` to a body
that is no block. The step did both in the native loops, through the
trampoline step `Step::MethodThen` and `Closure>>valueOf:` and
`valueOf:with:`, so the send ran under both lowerings with the same depth
count; the loops' Newspeak bodies (2026-10-27) keep the behaviour.

- `ace87e27` -- the closure class is `Closure`.
- `1341bfd9` -- `Message>>sentTo:` becomes `sendTo:`.
- `35322bb7` -- `Array>>at:put:` answers the value it stored.
- `b830857b` -- `Array>>do:` reads each element as it goes and sends
  `value:` to a non-block.
- `019e1514` -- `whileTrue:` and `whileFalse:` send `value` to a body that is
  no block.

What the branch left open, the foundations sub-project, is built
("The kernel's foundations sub-project" below).

## The kernel's foundations sub-project (2026-10-10)

Plan: [ns-next-kernel-foundations](superpowers/plans/2026-10-06-2036-ns-next-kernel-foundations.md);
[core-library.md](design/core-library.md), "Exceptions", "The pull future",
"The kernel completed to Primordial Soup's core API", "Decisions".

The second of the six sub-projects. Primordial Soup's error classes exist
under `Error` -- `ArgumentError`, `CannotReturn` and the kernel-private
`NonBooleanReceiver` in `Kernel.ns`, `NotFound` in `CollectionsFactory.ns`
-- with ns-next's own `CannotInstantiate` beside them, each carrying what
it was signalled for in a public slot and keeping today's text as its
`messageText`. The Rust site that finds an error names its class through
`ErrorClass`, and `Mutator::signal_vm_error` builds it; a loop's condition
that answers no Boolean signals `NonBooleanReceiver` through the new
instruction `SignalNonBoolean` (tag 40) -- and, while the loops were
leaves, through the native loop's continuation --, and `mustBeBoolean` is
gone. `Object` gains `yourself` and `identityHash`,
an `isKindOf…` question nobody declared answers `false`, and every core
class answers its own. `Proxy` is public; the runtime's future is the
private `FutureImplementation` below it (tag 30), and the public `Future`'s
class-side `computing:` makes one through `FutureImplementation`'s factory,
which stores the computation untouched, so a future handed to it is forced
only with the new one, as in the canonical implementation. `platform
kernel` answers `ArgumentError`,
`CannotReturn`, `CannotInstantiate`, `Closure`, `Future` and `Proxy`, and
`platform collections` `NotFound`; the new builtins take tags 32 to 37.

- `dd341bb5`, `afa694c8` -- the error classes, and the class a VM error is
  signalled as.
- `1171d0c6` -- the leaves and the VM signal `ArgumentError`,
  `CannotReturn` and `CannotInstantiate`.
- `7de9709e` -- a loop's non-Boolean condition signals
  `NonBooleanReceiver`.
- `426f907c` -- the collections signal `NotFound` and `ArgumentError`.
- `05ed6b12` -- `yourself`, `identityHash` and the `isKindOf…` rule.
- `13584ccb` -- `Proxy`, and a public `Future` whose `computing:` makes the
  runtime's future.

Recorded outcomes changed in three ways, each established as right
first: the two loop-condition goldens report a `NonBooleanReceiver` where
a missing `#mustBeBoolean` was (the one that catches it, since `class` is
protected, by its description); the three index-error goldens that print
the class of the caught error print `ArgumentError` (since `class` is
protected, by catching that class and answering its name); and the
divergent-future text names a future rather than a simultaneous slot,
since a program's own future can diverge too. The kernel-namespace golden
gained the six classes `platform kernel` now answers.

What the branch left open, the collections and strings sub-project, is
built ("The kernel's collections and strings sub-project" below).

## The kernel's collections and strings sub-project (2026-10-10)

Plan: [ns-next-kernel-collections-and-strings](superpowers/plans/2026-10-10-1800-ns-next-kernel-collections-and-strings.md);
[core-library.md](design/core-library.md), "What exists", "The collections
module (plan 2)", "What is measured", "The kernel completed to
Primordial Soup's core API", "Decisions".

The third of the six sub-projects. An abstract `Collection` is a kernel
builtin under `Object` (builtin class tag 38), its protocol Newspeak over
an abstract `do:`, and `Array` moves under it; `Object>>subclassResponsibility`,
protected, signals an `Error` naming the abstract method, read off the
sending activation through a new activation leaf. `Array` has its whole
protocol, `copyFrom:to:` and `replaceFrom:to:with:startingAt:` as leaves;
`String` has its protocol in code points, its elements Integers, with
`stringAt:` for the String of one, and `indexOf:startingAt:`,
`lastIndexOf:startingAt:` and `String withAll:` as leaves; the `MIRROR`
table has 118 rows. `List`, `Map` and `Set` are written here, under
`Collection`, each with its whole protocol and removal, `NotFound` for
what is absent; `IdentityMap` is a subclass of `Map` that finds keys by
`identityHash` and `==`; and a `List`, `Map` or `Set` changed while it is
iterated signals the new `ConcurrentModification`. `CollectionsFactory.ns`
lost its licence header and `THIRD-PARTY-NOTICES.md` its entry for it.
Every member of `Kernel.ns`, `PlatformFactory.ns` and
`CollectionsFactory.ns`, public, protected and private, is documented to
the standard of Javadoc, and `CLAUDE.md`'s "Conventions" holds the rule.
`platform kernel` answers `Collection`, and `platform collections`
`Collection`, `IdentityMap` and `ConcurrentModification`. No wire tag
changed.

The decisions, each the user's (2026-10-10): a String's element is a code
point and `stringAt:` answers the String of one; a String is no
`Collection`; `Collection` is a kernel builtin because `Array` is;
`IdentityMap` is a subclass of `Map`, so that it inherits insertion order
and removal; `NotFound` stays in the collections module; no
`ReadOnlyTuple` and no value collections yet; leaves where Primordial
Soup has primitives, Newspeak elsewhere; every body written here from the
protocol's description; `ConcurrentModification` on a structural change
during an iteration, checked after every block that does not end it,
and by `List>>sort:` once its copy is sorted; and the documentation
rule ([core-library.md](design/core-library.md), "Decisions",
"Collections and strings").

Recorded outcomes changed in four ways, each established as right first:
`goldens/library/collection/do_visits_the_elements_a_list_held_when_it_started`
is gone, since an element added during `do:` now signals, and
`a_list_changed_while_iterated_signals` pins that; in
`a_subclass_of_a_builtin_falls_to_objects_methods` an Array subclass's
`size` reaches `Collection`'s, which ends in `subclassResponsibility`'s
`Error` rather than a missing `#size`; in
`a_builtin_subclass_handler_is_passed_by_as_section_5_10_says` the
program sends `at:` rather than `size`, which `Collection` now defines
over `do:`, so the uncaught selector is `#at:`; and the kernel-namespace
golden gained `Collection`.

**Measured** ([core-library.md](design/core-library.md), "What is
measured"), the Are We Fast Yet benchmarks, release builds, three builds
by three rounds a side against `eed93663`: Havlak 6.3% slower (3,491 ms
to 3,711 ms) and DeltaBlue 4.7% (670.5 ms to 702.3 ms), the other fourteen
within noise, -1.7% to +2.3%. Havlak was 23.4% slower until `Map`'s probes
sent `hash` and `=` inline, the tables were filled by `whileTrue:` and the
data array became the removed mark. The remainder -- a private slot's
getter send per element, and the modification check after every block
that does not end the iteration, all of DeltaBlue's loss -- was accepted
with the user.

- `78669c81`, `b9c210b5`, `1a92ff7d` -- the design and the plan.
- `cadab303`, `1c5110c1` -- every member of the kernel and the platform
  documented.
- `495e6c61` -- an abstract `Collection` in the kernel, with `Array` under
  it, and `subclassResponsibility`.
- `1bcacff0` -- `Array`'s whole protocol, with its two range leaves.
- `3d901b6c` -- `String`'s protocol in code points, with `stringAt:` and
  the search leaves.
- `71caad82`, `469d8fa3` -- `List` under `Collection` with its whole
  protocol, and `ConcurrentModification`.
- `7505fdad` -- `Map` under `Collection` with removal, and `IdentityMap`.
- `56c24bb4`, `8ca9644a` -- `Set` under `Collection` with removal; the
  collections module is written here.
- `0922de2b`, `119b1fc1` -- `Map`'s probes inline, the tables filled by
  `whileTrue:`, the data array as the removed mark.
- `189884e4`, `15b30ee0`, `5e5eca32` -- the documentation describes the
  built state.
- `4cb6a0ee` -- `List>>sort:` signals `ConcurrentModification` when its
  block adds or removes an element, and writes nothing back; the final
  review's comment and test findings; a cascade on `self` pinned as an
  ordinary send (§5.4.4).
- This commit -- the review's deferred findings in `OPEN-WORK.md`.

What the branch leaves open is in [the issues](issues/README.md): the
numbers sub-project, which is built ("The kernel's numbers sub-project"
below);
`String`'s `ByteArray` forms, built with `ByteArray` ("The kernel's
`ByteArray`, `StringBuilder` and views sub-project" below); `ReadOnlyTuple`
and value collections are not built; the collections' remaining cost on Havlak
and DeltaBlue; and `Message>>sendTo:`, which answers nil for a
native-backed method given too few arguments.

## The kernel's numbers sub-project (2026-10-11)

Plan: [ns-next-kernel-numbers](superpowers/plans/2026-10-11-1500-ns-next-kernel-numbers.md);
[core-library.md](design/core-library.md), "The numeric tower", "A Float's
text", "A NaN equals a NaN", "Large integers", "Planned: the kernel
completed to Primordial Soup's core API", "Decisions".

The fourth of the six sub-projects. `builtins/numbers.rs` is split into
`builtins/numbers/`, one file per representation and `tower.rs` for the
rules they share. A `Float` prints as its shortest text, as Primordial
Soup's does (`3.0`, `1e+21`, `NaN`), writes exponential and precision
texts, and is read back by `Float parse:`; it has the mathematics, the
rounding selectors answering a `Float`, `isNaN`, `isFinite` and
`isInfinite`. `Integer` gains `gcd:`, `>>`, `&`, `|`, `digitAt:`,
`digitLength`, `asStringRadix:`, `Integer parse:` and `parse:radix:`,
`raisedTo:modulo:` and `reciprocalModulo:`, the representation-agnostic
leaves in a family of their own, `AnyIntegerPrimitive`. `Number` gains `/`,
`quo:`, `rem:`, `raisedTo:`, `min:`, `between:and:` and the mathematics
through `asFloat`. Exact rationals and the numeric hash are plain Rust in
`numeric/`. `Fraction` is a builtin (tag 39, an accessor on `Object`), an
object of two hidden fields made only by the runtime in normal form,
carried inline in an image (value tag 10). And the tower is symmetric: any
two numbers compare by exact value and hash by Python's numeric hash
modulo 2^61 - 1, so `1 = 1.0` and `(1/2) = 0.5`; arithmetic without a
`Float` is exact, so `7 / 2` is `(7/2)`; `//`, `\\`, `quo:` and `rem:`
take every pair; and a value's derived equality compares numbers by the
tower. The sub-project brought the `MIRROR` table to 164 rows.

The decisions, each the user's (2026-10-11): exact comparison; Python's
numeric hash; `Fraction` a builtin with a Rust representation; an integer
`isKindOfFraction`; arithmetic's result types, a rational rounded to a
`Float` once; an exact division by zero signalling, a `Float`'s staying
IEEE's; `//` and its kin over every pair; exact `raisedTo:`; no
double-dispatch selectors; Primordial Soup's float texts; and the two
additions, `truncated` on every number and `isNaN`, `isFinite` and
`isInfinite` on `Number` ([core-library.md](design/core-library.md),
"Decisions", "The kernel's numbers"). `num-rational` was the model and no
code of it was taken.

Recorded outcomes changed in three ways, each established as right first:
a `Float` that looks integral prints with `.0` (`2.0`, `14.0`, `-0.0`,
`9007199254740992.0`), as Primordial Soup's `printString` does, in the
float, control-flow and radix-literal goldens; `1 = 1.0` answers `true`,
in `an_integer_meets_a_float` and the two value goldens whose `Float` and
`Integer` slots now compare and hash alike; and `3 isKindOfFraction`
answers `true` in the `isKindOf…` golden. New goldens pin the rest under
`goldens/library/number/` (`float/`, `integer/`, `fraction/`, `tower/`).

**Measured** ([core-library.md](design/core-library.md), "The numeric
tower"), the Are We Fast Yet benchmarks, release builds, three builds by
three rounds a side against `afb8eb9b`: the first build of the tower was
7.5% slower on Richards, 6.3% on Mandelbrot and 2.8% on CD. Profiling found
`nil == anObject` asking the heap of both sides whether each was a
number, and `Float`'s comparison and arithmetic calling their operation
through a function pointer; with both fixed, and a `Float` taking a
`SmallInteger` on its fast path, no benchmark is slower, the largest ratio
Json's 1.005 within the noise, and Mandelbrot and NBody run about 4%
faster.

- `94034085`, `8e98c7e0` -- the design and the plan.
- `55f2226c` -- `builtins/numbers` split into one file per
  representation.
- `cf25bd95`, `6f0f1c89` -- a `Float`'s shortest text, its exponential and
  precision texts, and `Float parse:`; the image inspector writes a
  `Float` as `printString` does.
- `8688339e` -- `Float`'s mathematics, rounding and questions, and
  `Number`'s share of them.
- `30de0df9`, `3fa3332a` -- `Integer`'s `gcd:`, shifts, digits, radix
  texts, parsing and modular arithmetic; `AnyIntegerPrimitive`.
- `0cac4250` -- exact rationals and the numeric hash.
- `fdd7a263` -- `Fraction`, made in normal form and carried inline in an
  image.
- `25dbe9d7`, `0802f9fd` -- exact comparison and the numeric hash across
  the four classes, and in a value's derived equality.
- `2470f860` -- exact arithmetic across the tower, `Integer>>/`, and
  `Fraction`'s protocol.
- `bf486ce0`, `2d08c474` -- the tower's cost recovered, and measured.
- This commit -- the documentation describes the built state.

What the branch leaves open is in [the issues](issues/README.md): the fifth
sub-project, `ByteArray`, `StringBuilder` and the typed arrays, which is
built ("The kernel's `ByteArray`, `StringBuilder` and views sub-project"
below); two corners of a `Float`'s
rounding divisions; the tower's slow paths, unmeasured on their own; a
subquadratic gcd for a huge decoded fraction; and the review's missing
tests and leftovers.

## Line comments (2026-10-11)

Plan: [line-comments](superpowers/plans/2026-10-11-1750-ns-next-line-comments.md);
[frontend.md](design/frontend.md), "Comments"; [README.md](design/README.md),
"Deviations from the language specification"; [editor-support.md](design/editor-support.md).

`///` is a line comment beside `(* ... *)`: it starts wherever it stands
outside a string or a comment and runs to the end of its line, and a binary
selector ends before it. That deviates from §4.2, whose `binSel` admits
`///`; the deviation is recorded in the README's table. Consecutive `///`
lines are one comment, a block, and `ns_syntax::Comment::text` answers a
comment's content without its markers, for either form, and either form can
be the class comment. The JetBrains plugin's lexer mirrors it (`LINE_COMMENT`)
and its commenter toggles `///` lines and `(* *)` blocks. The repository's
sources are rewritten to `///`: the core library, the goldens and the
benchmarks. Where a member's documentation and the comment explaining a
decision had been two comments, they stay two paragraphs of one `///` block,
a bare `///` line between them. Two checks hold it:
`core_library_documentation.rs` requires a `///` block above every
core-library member, and `source_formatting.rs` refuses `(* ... *)` in any
`.ns` outside `corpus/` but `goldens/language/syntax/line_comment.ns`, the
golden that pins both forms.

- `fa6c41ed` -- the plan.
- `3962618b` -- the lexer's `///`, one comment per block, `Comment::text`,
  the plugin's lexer and commenter.
- `3f35e12d`, `cc9c63ad` -- the core library documents every member with
  `///`, separate comments staying separate paragraphs.
- `22a7c2f1` -- the goldens and benchmarks comment with `///`.
- This commit -- the conventions and the documents.

What the branch leaves open is in [the issues](issues/README.md): a hover
showing the comment above a declaration.

## The lossless AST and the formatter (2026-10-12)

Plan: [ns-next-formatter](superpowers/plans/2026-10-12-0112-ns-next-formatter.md);
[formatting.md](design/formatting.md); [frontend.md](design/frontend.md),
"AST", "Comments", "What is kept but ignored, and what a reprint drops";
[editor-support.md](design/editor-support.md), "Formatting".

The syntax tree is lossless except for layout: an expression is an envelope
around its shape (`ExpressionKind`) that records its parentheses, its type
arguments, whether the parser made it up and its comments; statements keep
their spans, members their source order, literals their spelling, the
prologue its parts, a send its `<-:`, every type annotation its tokens, and
a lazy slot its modifier order; every comment is attached to the node it
belongs to (`attach.rs`), and `Module::without_positions` compares two
trees with their layout erased. On it, a printer in `ns-syntax`
(`print_module`, `format`) writes a module in one layout of twenty-five
fixed rules, without options: 100 columns, two spaces, breaking outside in
and all or nothing, block arguments hugged, comments kept with their
owners, the file's line ending kept. It lowers the module to a document of
groups and alternatives and lays that out in one linear pass on an
explicit stack. `ns-next-analyzer fmt [--check]` and the server's
`textDocument/formatting` run it, and the JetBrains plugin's Reformat Code
reaches it (below, "Editing in the JetBrains plugin"). Every Newspeak source of the
repository outside `corpus/` and `prior-art/` is reformatted to the two-space
layout, every golden keeping its outcome, and `formatting_gate.rs` holds
each to be the formatter's fixed point; `format_properties.rs` holds the
printer idempotent and preserving over more than 590 sources, the corpus
included.

- `6c5fa5d7` -- the plan.
- `ee32a86b`, `5c2afefc`, `fe1780bf`, `f7cadbf4` -- the expression
  envelope, statements' spans and members in source order, literal
  spellings, the prologue and eventual sends, type annotations.
- `e492b419`, `859e9e9b` -- every comment attached to its node, and the
  comparison without positions.
- `a4a4c2fa`, `03cbdf38` -- the document and its layout, measured again
  after a line break in flat content.
- `582bd1cc`, `2f05da78` -- declarations: class headers broken outside in,
  the lazy modifier order kept.
- `ba07cfcb`, `7143c259` -- expressions: chains, keyword messages hugging
  their blocks, cascades, blocks, tuples.
- `d1d6aa01`, `dc9e8774` -- comments, and the printer held to every source.
- `453f1d21`, `57468e34` -- `ns-next-analyzer fmt`.
- `b75e57b3` -- `textDocument/formatting`.
- `9eeea5de`, `38a1d478` -- the repository formatted, and the gate.
- `1100dbec`, `10282da3`, `1b4d2617`, `f8265bfe` -- where a message
  continues after a broken receiver, and the repository reformatted with it.
- `ceeeec91`, `9dfba786` -- the documents.
- `84d289e2` -- the formatting request guarded against a printer panic,
  as the analysis is.
- This commit -- the rules' reasons and the exact continuation rule.

What the branch leaves open is in [the issues](issues/README.md): range
formatting and formatting on type; a long tail on a hugged block's `]` line
and a group breaking where that does not shorten its line; `fmt`'s rename
over a file's permissions and symlinks; `ClassDeclaration::class_comment`
on a tree without spans.

## Editing in the JetBrains plugin (2026-10-12)

No plan: five small changes, each decided with the user in conversation;
[editor-support.md](design/editor-support.md), "Formatting", "Folding",
"Indentation and width".

Reformat Code now reaches the server: the platform hands a file to a
server's `textDocument/formatting` only when the server registered
formatting dynamically, which ns-next's does not, so the plugin's
`NewspeakFormatting` sends every Newspeak file to it. A method whose body
is one line shows on its header's line, as Java's one-line methods do,
folded by default and switched off under Code Folding's Newspeak section.
The editor takes the formatter's style, fixed rather than offered as
settings: two spaces, the margin at 100 columns (through the platform's
experimental `CodeStyleSettingsModifier`, which also keeps an
`.editorconfig` off `.ns` files), Enter indenting after an opener and
opening a bracket pair onto three lines, a typed closer moved to its
opener's indentation, and Enter in a `///` comment continuing it. Every
text the plugin shows is in `messages/NewspeakBundle.properties`, with no
translation.

- `467ef7ec` -- Reformat Code sent to the language server.
- `b2a0a94a` -- one-line methods.
- `0a53dcf4` -- the message bundle.
- `2a2dd968` -- the formatter's indentation, width and Enter.
- `a59179ee` -- Enter continuing a `///` comment.

## Shipped names in the image (2026-10-13)

Plan: [shipped-names-in-the-image](superpowers/plans/2026-10-12-2224-shipped-names-in-the-image.md);
[image-format.md](design/image-format.md), "Shipped names", "Module
section", "Verification", "The image under generations";
[core-library.md](design/core-library.md), "The module table and the
boot", "Shipped names in the image".

Built before the kernel's fifth sub-project, whose private kernel classes
no builtin class tag or platform path could name. Every boot now
instantiates every shipped module -- `PlatformFactory` with the mirror and
the kernel, `CollectionsFactory` with the kernel alone -- and builds every
class the three roots declare, metaclasses and levels included
(`interpreter/shipped_world.rs`, `complete_shipped_world`); the mirror's
`moduleInstanceNamed:` answers the one instance, replacing `moduleNamed:`.
An image names every one of these objects by module, declaration and kind
in a section of its own before the graph, which the loader resolves by
table lookup and without a send (`image/shipped_names.rs`), and holds each
to a static rule of what may be named where, which the encoder and the
decoder share and which is now locks (3) and (4) of the VM mirror. `Top` is
no record's class, and a record of a shipped class that is no builtin is an
instance record of its class's slot count. The header carries a
fingerprint of the shipped world (`image/fingerprint.rs`), so an image
another binary wrote is refused before anything is read. The platform and
its facets are ordinary records, and a module's root class and its levels
are class records the module section names by object id, held to the root
rule by one check the encoder and decoder share
(`modules::root_record_defect`). Retired: class tags 0, 1, 3 to 7, mixin
reference 1, value tags 7 and 8, hash tags 0 to 6, the builtin class tag
numbering as a whole and `image/platform_paths.rs`; new: `CLASS_SHIPPED`
(8), `MIXIN_SHIPPED` (2), `VALUE_SHIPPED_MODULE` (11), `HASHED_SHIPPED` (7).
No golden's outcome changed. Building `CollectionsFactory` at every boot
costs about 3.7 ms a process start (a hello program's median 12.3 ms to
16.0 ms, release, Windows 11); building the classes and naming the world
add nothing measurable.

- `77dec01c` -- the plan.
- `c0e6bf54` -- every shipped module built once at boot, and
  `moduleInstanceNamed:`.
- `0041c92e` -- the whole shipped world built at boot, and what an image
  may name where.
- `7d21f43f` -- the shipped world's fingerprint in the header.
- `33135153` -- the shipped-name section, its tags, and the retirement of
  the builtin class tags and the platform paths.
- `99f378d0` -- `Top` kept out of records, and shipped classes held to
  instance records.
- `dfc7a089` -- the program's module roots written as class records.
- This commit -- the documents.

What the branch leaves open is in [the issues](issues/README.md): the cost
of building the shipped world at boot and the two ways back; a second class
record applying a module's root row; `accessed_classes`' match by class
name across a whole module; the trust a running world's image needs.

## `class` and the class accessors protected (2026-10-13)

Plan: [protected-class](superpowers/plans/2026-10-13-1158-protected-class.md);
[core-library.md](design/core-library.md), "`class` and the class
accessors are protected", "The predefined classes are accessors on
`Object`", "Decisions"; [image-format.md](design/image-format.md),
"Verification", "Shipped names".

Built before the kernel's fifth sub-project. `Object>>class` and every
class accessor of `Object` (sixteen then; `ByteArray`'s, added since, is
too) are `protected`, so that holding an instance does
not hand out its class, its factory and its class side: `self class`,
`super class` and a bare `Integer` still reach them, `other class` and
`other Integer` fall to `doesNotUnderstand:`. The core library's three
sends of `class` to another object are rewritten: `Value>>valueEquals:`
reads the other object's class through the mirror, and the two index
checks of `CollectionsFactory.ns` ask `isKindOfInteger`. `Proxy` no longer
overrides the members `Object` now protects. No program reaches the
private `NonBooleanReceiver` as a value any more, so the shipped world's
value clause for a class the VM signals goes, with
`ErrorClass::is_signalled` and `ErrorClass::ALL`; a caught instance stays a
record of that class. A project module may now be named like one of
`Object`'s accessors, `Array` say, and is reached through the manifest.

**Goldens.** About 44 goldens and 33 Rust tests sent `class` to another
object; each now checks what it checked through the public protocol
(`isKindOf…`, the class a handler catches, a class-side `metaclass`
answering `self class`, a second platform the host makes), every
recorded line kept byte for byte or translated by one rule -- a class
name printed for a kind became `true`, and
`a_non_boolean_receiver_is_caught_as_an_error` prints the error's
description in place of the private class's name. What only the
representation shows -- the boundary between `Integer` and `LargeInteger`,
chains of metaclasses, the identity of class objects -- left the goldens
for `crates/ns-runtime/tests/representation.rs`, which reads classes on
the host side, and so did two goldens whole:
`language/class/class-side/a_class_object_cannot_be_made_by_instantiation`
and `library/builtin-subclass/a_subclass_of_large_integer_is_no_number`,
now tests of the same names there. New:
`language/send/an_outside_class_send_is_not_understood`,
`language/send/an_outside_class_accessor_send_is_not_understood`,
`language/send/a_bare_class_name_still_answers_its_class_everywhere`,
`language/class/class-side/self_class_on_the_class_side_is_the_metaclass`
and `library/object/a_proxy_forwards_an_outside_class_send_to_its_target`.
The golden image fixture was regenerated with each change to the shipped
modules; only its fingerprint bytes changed.

- `062f0ee0`, `bcc6fbcb` -- the design and the plan.
- `d9b6e4db` -- the core library sends `class` to no other object.
- `d72db8ee`, `2ae5c815` -- the language and number goldens, and
  `representation.rs`.
- `439cd09e` -- the library goldens.
- `1e07c91f`, `1c86ce99`, `905b3e05` -- the Rust tests read classes on the
  host side, the depth limit's error class among them.
- `2c43ae69` -- `class` and the class accessors protected, the value
  clause for `NonBooleanReceiver` gone, and the new goldens.
- `0990824c` -- `Proxy`'s overrides of the protected members dropped.
- This commit -- the documents.

What the branch leaves open is in [the issues](issues/README.md): the
reflective checks return as goldens with road step 5's mirrors.

## The platform's modules (2026-10-13)

`Platform`'s class accessors -- `Platform`, `Transcript`,
`KernelNamespace`, `Time` and `Stopwatch` -- and the collections facet's
`Collections` existed so that an image could name those classes by a path
from the platform. Shipped names name them by declaration, and with
`class` protected no program reaches them otherwise, so they are gone
([core-library.md](design/core-library.md), "The platform"): a program
holds the facets it is handed and makes no second platform, transcript or
facet. `Time`'s `Stopwatch` stays, for the Are We Fast Yet harness.
`goldens/library/platform/a_second_platform_writes_like_the_first` and
`goldens/library/collection/every_platform_shares_one_collections_module`
are gone, and `the_platform_and_its_parts_are_values` keeps its identity
line; what they checked of second ones, which only a host makes, is
`tests/platform.rs`'s `the_platform_and_its_parts_are_values` and
`a_second_platform_writes_too`.

The two factories keep of the kernel only the classes they use, one
private slot each (`private Collection = kernel Collection`), not the
kernel instance (decided with the user; the mirror stays whole), and
`CollectionsFactory`'s two Errors name `Error` bare. The boot runs
`PlatformFactory`'s twelve new slot initializers, which raise the inline
cache sites it leaves from 18 to 31 (`tests/inline_caches.rs`).

The transcript and the clock are shipped modules of their own,
`core-library/platform/TranscriptFactory.ns` and `TimeFactory.ns` beside
`CollectionsFactory.ns`, each given the mirror alone
(`ShippedFactory::Mirror`), and `PlatformFactory`'s root reaches them as it
reaches the collections module; every shipped factory's one public member
is `build`. Every module root is `= Value` and every superclass clause that
sends only `new` omits it (§6.1); the kernel's root is built by the root
rule like any module's, so no module root applies a mixin; the image's
shipped levels got their live example with the levels `IndexedCollection`
adds ("The kernel's `ByteArray`, `StringBuilder` and views sub-project"
below). The factories' mirror parameter is `mirror`. This branch left the
boot with 31 inline-cache sites and 22 global entries, where it found 18
and 10.

## The kernel's `ByteArray`, `StringBuilder` and views sub-project (2026-10-13)

Plan: [byte-array-and-views](superpowers/plans/2026-10-13-1614-byte-array-and-views.md);
[core-library.md](design/core-library.md), "`ByteArray`, `StringBuilder`
and the views"; [memory.md](design/memory.md), "Every mover realigns a
`ByteArray`'s data"; [image-format.md](design/image-format.md), "A
`ByteArray` is a record of its own", "Shipped names".

The fifth of the six sub-projects. `ByteArray` is a builtin of the new
format `AlignedBytes` (codes 24 to 31): three reserve words, then the
bytes, which begin at the first 32-byte address in the block, an offset
computed from the address and never stored, so the scavenger's copy, the
compaction's slide and the stress mode `MOVE_OBJECTS` each move the data to the
new block's alignment -- a new invariant in `CLAUDE.md`. `ByteArray new:`
refuses a size the reservation or the operating system cannot hold with an
`ArgumentError` rather than aborting. An image carries one as
`OBJECT_BYTE_ARRAY` (body tag 11), its bytes without the reserve, held to
the `ByteArray` header both ways. `Array`'s sequence protocol moved into
the kernel mixin `IndexedCollection`, which `Array`, `ByteArray` and
`TypedArray` apply with `<:` -- the bootstrap builds a builtin over a mixin
application, and the levels it adds are the shipped world's first live
levels. `ByteArray` has Primordial Soup's byte protocol, a `String`
argument counting as its UTF-8 bytes; `String` has `asUtf8`, `utf8Size`
and a strict `String fromUtf8:`; `StringBuilder` builds a `String` over a
`ByteArray` of UTF-8, counting code points; ten typed arrays view a whole
`ByteArray` by element, little-endian, and `DataView` at 1-based byte
positions in a byte order chosen at creation, through two private
classes, all ordinary classes, with `Object>>ByteArray` the one new class
accessor. `StringBuilder` and `DataView` are classes of `Kernel.ns`, reached
through `platform kernel`; the typed arrays are the shipped module
`TypedArraysFactory.ns`, booted with the mirror and the kernel, whose
private classes the facet `platform typedArrays` hands out, and
`IndexedCollection` is public so that the module applies it, an image
naming it still only as a record's class or a frame's. A view's and a
typed array's size refusals are their own `ArgumentError`s under their own
selector, an allocation decided beforehand by the mirror leaf
`byteArrayClass:fits:ifFail:`. A view or a builder
whose slots an image crafted is refused with an `ArgumentError`. The
`MIRROR` table has 234 rows: 16 for `ByteArray` and UTF-8, 18 for the
typed arrays' elements and 36 for `DataView`'s, the last two families one
leaf, `ElementAccess`, so `Primitive` stays two bytes.

Settled during the work, where the design was silent (each recorded in
[core-library.md](design/core-library.md), "Decisions"): `startsWith:` and
`endsWith:` refuse an argument that is no `Integer`, `ByteArray` or
`String`; the leaf behind `addCodePoint:` reports `at:putCodePoint:`, and
`StringBuilder` checks the code point itself; a refusal written in
Newspeak renders its argument with `printString`, a leaf's with
`describe`; a view's missing `ByteArray` and a builder's crafted state are
named by the selector sent.

No existing golden's outcome changed. New goldens under
`goldens/library/byte-array/`, `string/`, `string-builder/`,
`typed-array/`, `data-view/` and `builtin-subclass/`; host tests in
`tests/byte_array_leaves.rs`, `tests/element_access.rs` and
`tests/image.rs`. The golden image fixture was regenerated with each change
to the shipped modules; only its fingerprint bytes changed. **Measured**:
a hello program's median start went from about 15.4 ms to about 20.1 ms at
`3d6c6c4c` (release, Windows 11), +4.6 ms for compiling the larger
`Kernel.ns`, 4,089 lines to 6,586.

- `64c8af6c` -- the plan.
- `423481d2` -- the `AlignedBytes` format, realigned by every mover.
- `2d689db2` -- the image record `OBJECT_BYTE_ARRAY`.
- `bc5fb2d2`, `961d0537` -- `Array`'s sequence protocol through the
  kernel mixin `IndexedCollection`, and the mixin's range checks.
- `cda0159a`, `e38e7044` -- `ByteArray`, a builtin of aligned bytes, and
  its refusal of a size the heap cannot commit.
- `57b3f1ae`, `6c436bd7` -- `ByteArray`'s protocol, and the refusal of
  what `startsWith:` cannot compare.
- `e6720b80`, `39151d60` -- the UTF-8 conversions, and `at:putCodePoint:`
  reported under its own selector.
- `08dc2055` -- `StringBuilder`.
- `2d391e21` -- the typed arrays.
- `c4eeda29`, `f21aba31` -- `DataView`, and every one of its rows pinned
  by a round trip.
- `3d6c6c4c`, `faa9447a` -- views and builders through an image, crafted
  ones refused.
- `b81cc4ea`, `d7a4d07a` -- `IndexedCollection` public, and the typed
  arrays moved into the shipped module `TypedArraysFactory`.
- `ac78e869`, `23ea6a5c`, `2bbcccb6` -- a view's and a typed array's size
  refusals with their own texts, and the leaf `byteArrayClass:fits:ifFail:`.
- This commit -- the documents.

What the branch left open is in [the issues](issues/README.md) where it
is still open: weak references, the sixth sub-project, came next ("The
kernel's weak references sub-project" below); the boot's cost of
building the shipped world, which it raised; byte-by-byte bulk paths and a `String` needle encoded at every candidate; `printString`'s
"an Object" in Newspeak-built refusals; `IndexedCollection`'s receiver for
a non-Integer bound; the amplification figures counted with two-byte class
tags; and the reviews' missing tests and leftovers.

## The editor hints (2026-10-14)

Plan: [editor-hints](superpowers/plans/2026-10-14-1204-ns-next-editor-hints.md);
the design is in [editor-support.md](design/editor-support.md), "Hints".

The language server points at two things in a `.ns` file, as hints with
quick fixes. Hint A: a local declared bare whose first value a statement
assigns can take that value in its declaration. Hint B: a local declared
`::=` that nothing assigns after its declaration can be read-only (`=`).
Both are given for the locals of methods and closures; a class's header
slots get none (decided with the user, an issue now). Every fix is
behaviour-preserving, and each rule's reason is in editor-support.md. The
code is `crates/ns-analyzer/src/hints/` (byte-offset text edits and
`apply_all`; `ns-syntax` is unchanged), and `code_actions.rs` and the
server publish the hints as `HINT` diagnostics and answer their code
actions, with "Apply all hints in this file" beside them. The JetBrains
plugin shows them as weak warnings; the batch was checked by hand under
`runIde` on 2026-10-14.

**Verified**: the behaviour oracle,
`crates/ns-analyzer/tests/hinted_goldens.rs`, applies every hint to every
golden's sources, runs each changed program under both lowerings and holds
it to the recorded outcome, and requires the result to parse and a second
"apply all" to change nothing. It runs every golden twice more, so it runs
in its own nextest profile, `hints`, its runs of the benchmark programs in
the profile `benchmarks-verify`. Four new
goldens under `goldens/language/slot/local/` were written for it. The
core-library gate `crates/ns-analyzer/tests/hint_gate.rs` holds the shipped
core library free of hints: two locals of `Kernel.ns` were initialized in
their declarations (`valueEquals:`'s `index`, `raisedTo:modulo:`'s
`remaining`), and the golden image fixture was regenerated, only its
fingerprint bytes changing. The reviews found and closed several unsound
fixes: a value object's mutable slots, a header slot's setter sends, a
closure's value, closures in initializers, comments, multi-line literals,
and an `=` local captured before its initializer. The last exposed a
compiler defect, recorded as an issue: a read-only local a closure
captures before its initializer runs reads nil under the optimized
lowering.

- `ee2e1e56`, `bb46a59a` -- the design and the plan.
- `879bde3b`, `eae89ebd`, `24401d0d`, `c43cfcca`, `a4f9b90d` -- the
  first rules: the locals that can be read-only, a slot's `::=` found with
  the lexer, the header-slot rules, and hint A's bare slots.
- `dff42656`, `330fa855`, `4e5b5475` -- hint A's fixes kept behaviour- and
  comment-preserving, moving settled values after a guard into their
  declarations, and keeping a statement after others out of headers.
- `fc82a14b`, `23408a2a`, `525c0d14` -- `apply_all` and the core-library
  gate; every golden held with every hint applied, idempotence, and the
  sources a project golden names outside its directory.
- `e12a57d3`, `ff16688b` -- the hints and their quick fixes in the
  language server, and a guarded, cached whole-file edit.
- `09cb6deb`, `e359a41f`, `a7b85ec0`, `125f75a0`, `c043a90f` -- hints for
  the locals of methods and closures only, moved into `ns-analyzer`, the
  oracle in a profile of its own and kept out of the benchmarks profile,
  the comments naming locals.
- `8e2825ba`, `c0d28358`, `31a278a7`, `43454278` -- the reviews' fixes: no
  read-only hint for a local a closure can read before its initializer, a
  multi-line literal kept as written, no unparsable "apply all" and its
  panic reported, a reordered declaration's column.
- `2b80bada`, `fbe32153` -- the goldens the oracle depends on, and the
  lowerings' disagreement recorded as an issue.
- `b73f85a6`, `6ffafd6c` -- the documents, and the check in the IDE.
- This commit -- the batch's end-of-batch documents.

What the branch leaves open is in [the issues](issues/README.md): hints for a
class's header slots, and the compiler defect above ("Defects that change
a correct program's output").

## The gates (2026-10-14)

No plan; done in conversation with the user. The per-commit suite took
104 s in a debug build on 24 cores, most of it waiting at its end for a few
tests that each ran one check over many inputs while the other cores idled;
and which gate ran when stood in five places that had drifted apart.

- **The longest loops split into parallel trials.** The analysis over every
  cut of every module (`crates/ns-analyzer/tests/corpus.rs`; 90, 31 and
  27 s as three tests, the kernel most of it), every truncation of three
  images (`crates/ns-runtime/tests/image_truncations.rs`, 19.5 s) and the
  corruption sweep of a built image (`crates/ns-cli/tests/image_corruptions.rs`,
  12.8 s) are `libtest-mimic` binaries: the kernel in windows of its bytes,
  the other modules in groups, the images and the sweep in parts. The
  checks are the same; the sweep's guard against passing vacuously now
  holds for each part. The suite went to 40 s.
- **Profiles of their own.** Every golden through `build` and `load`
  (`images`) and with a two-entry global cache (`caches`) left the default
  profile, as had the hints' oracle (`hints`); the suite went to 26 s.
- **The benchmarks out of the goldens.** The microbenchmarks moved from
  `goldens/tool/bench/` to `benchmarks/micro/`, the Are We Fast Yet
  verification to `benchmarks/are-we-fast-yet/newspeak.toml`, and the three other
  `awfy` goldens, which tested the harness's argument handling, are gone. A
  runner, `crates/ns-cli/tests/run_benchmarks.rs`, holds every benchmark
  program to its outcome, each Are We Fast Yet benchmark on its own, and
  times each, in the profile `benchmarks-verify`, which verifies them and
  measures nothing: 47 s against 146 s run as one process each. The hints'
  oracle builds its `ns-next` into a target directory of its own, since a
  build of `ns-cli` alone relinked the binary `ns-cli`'s own tests were
  running, which Windows refuses.
- **The plugin's tests.** Gradle reruns them only for a `.ns` the lexer
  comparison reads, not for a golden's `.toml`, and the comparison now
  reads the whole core library and `benchmarks/` too, 630 sources; up to
  date, `gradlew check` takes about a second.
- **One table, one runner.** `CLAUDE.md`'s table "The gates" says which
  group runs when; `cargo xtask gates <group>` (`xtask/`, behind the alias
  in `.cargo/config.toml`) runs it: `commit`, `analyzer`, `images`,
  `caches`, `memory`, `benchmarks`, `stress` (the five stress suites at
  once), `plugin-verification` and `end-of-batch`. The design notes and
  the batch skill point at the table. Every profile runs on 18 of the 24
  cores.

**Measured** (debug, 24 cores, 18 test threads): `cargo xtask gates commit`
takes about 55 s, the suite 31 s of it; `hints` about 20 s, `images` 11 s,
`caches` 3 s.

- `47e89bdb` -- the longest loops split into parallel trials.
- `b9a0ec21` -- the round trips, the two-entry cache and the oracle's
  benchmarks in profiles of their own.
- `57c1aba7` -- the benchmarks out of the goldens, `run_benchmarks`.
- `826cf43f`, `a68a70b6` -- the plugin's tests rerun only for a source the
  lexer comparison reads, and the comparison over the whole core library
  and the benchmarks.
- `024ca64a` -- each benchmark verified on its own, the profile
  `benchmarks-verify`.
- `d05e314d` -- the table of the gates and `cargo xtask gates`.
- This commit -- the documents.

What it leaves open: choosing the gates from what a change touched, which
`xtask` is the place for; the longest single tests the suite cannot split,
the compilations of a body past the register ceiling, now bound its wall
time.

## The boot (2026-10-15)

Plans: [precompiled-shipped-code](superpowers/plans/2026-10-14-2207-precompiled-shipped-code.md)
and [shipped-modules-on-first-demand](superpowers/plans/2026-10-15-0900-shipped-modules-on-first-demand.md).
Every boot parsed, resolved and compiled all six shipped modules from
source, 13.6 ms of a hello program's 20.8 ms process (release, the
measuring workstation, Windows 11), the kernel 8.8 ms of it, whether the
program used a module or not.

- **The compiled code embedded.** `crates/ns-runtime/src/shipped_code/`
  encodes the shipped modules' compiled root mixins, optimized lowering
  only, in a codec of its own, not an image dialect, so no wire tag
  carries a mirror send; `cargo xtask shipped-code` writes the artifact
  (`core-library/shipped-code.bin`, gitignored, written atomically and
  refused under `NS_NEXT_NO_PRIMITIVE_METHODS`), `build.rs` embeds it with
  a fingerprint of the sources that compile to it, and an optimized boot
  decodes it; the reference lowering, a boot without primitive methods and
  a stale or missing artifact compile from source. Every `cargo xtask
  gates` call regenerates it. The boot went to 1.6 ms, the process to
  5.2 ms. The image fingerprint hashes the shipped sources only, no longer
  `Manifest.ns`.
- **Four modules on first demand.** The boot builds `Kernel` and
  `PlatformFactory`; `TranscriptFactory`, `TimeFactory`,
  `CollectionsFactory` and `TypedArraysFactory` are built when a program
  first asks for them, by `PlatformFactory.ns`'s lazy private slots
  through two new mirror leaves, `shippedModuleClassNamed:` and
  `recordShippedModule:`, which checks the mirror slot before it records
  (lock (2)); a module's classes are named as their accessors build them
  (`nested::after_clause`), and a demand an unwind interrupts leaves its
  root class pending for the next. The root imports the kernel into a
  private slot, and no slot sends the mirror or the kernel instance to a
  receiver that may not understand it. `image::load` refuses every unknown
  shipped name, then builds the binary's own modules and classes the image
  names before the tenure. The boot went from 1.77 to 1.22 ms, the hello
  process from 5.24 to 4.74 ms; a first `platform collections` costs
  0.31 ms ([execution.md](design/execution.md), "What the precompiled
  shipped code moved").

## The kernel's weak references sub-project (2026-10-16)

Plan: [weak-references](superpowers/plans/2026-10-16-1645-weak-references.md);
[core-library.md](design/core-library.md), "Weak references";
[memory.md](design/memory.md), "Weak references";
[image-format.md](design/image-format.md), "A `WeakArray` and an
`Ephemeron` are records of their own".

The sixth and last of the six sub-projects, which completes the kernel to
Primordial Soup's core API. Two heap formats, `WeakPointers` (code 10) and
`Ephemeron` (11), whose words forwarding reads through `pointer_ranges` as
any pointer object's, while marking and the scavenger trace
`strong_pointer_ranges`, which leaves out a weak array's slots and the
fields of an ephemeron whose key is not yet known to survive. Both
collectors then settle them in Primordial Soup's order: an ephemeron
fixpoint, the ephemerons whose key nothing else reaches mourned -- every
field `nil` -- and every weak word naming a dead object cleared, before
compaction and before the nursery is vacated. The fixpoint scans its
pending ephemerons in its first two checks and indexes the rest by key
(`heap/pending.rs`), so a chain of ephemerons costs its length and a weak
map's fixpoint indexes nothing; a traced object's format is decoded
once, so a program without ephemerons pauses as long as on `master`. The kernel has `WeakArray`, a
builtin whose factory `withoutSlots` keeps `WeakArray new` not understood,
made by its class side's `new:`, which refuses a size it cannot allocate;
`Ephemeron`, a builtin of three private slots, the key first, its finalizer
held and never run, whose accessors reach its fields through mirror
leaves of their own, so that the slot accessors take an ordinary object
alone, as on `master`; and `WeakMap`, Newspeak over an `Array` of ephemerons
probed linearly. `Ephemeron>>key:` and `WeakMap>>at:put:` refuse a value as
a key with an `ArgumentError` signalled in Newspeak, through the mirror
leaf `objectIsValue:ifFail:`, which sees through a future. `platform
kernel` hands out the three and `garbageCollect`, an ordinary method whose
return is the safepoint that serves the collection the leaf requested;
`platform collections` hands out `WeakArray` too, as the corpus asks, and
`WeakMap`. An
image carries `OBJECT_WEAK_ARRAY` (body tag 12) and `OBJECT_EPHEMERON`
(13), written as a collection would leave them but for what takes no
record -- an immediate, a shipped name, a value written by value -- which is
kept; the decoder holds each body to its class. The sub-project brought the `MIRROR` table to 248
rows, and a fresh boot leaves 27 inline-cache sites and 22 global entries
(the platform's eager slots for the three classes), where it left 23 and
19.

No existing golden's outcome changed. New goldens under
`goldens/library/weak/`; heap tests in `heap.rs` and `heap/object.rs`;
host tests in `tests/image.rs`, `tests/image_truncations.rs`,
`tests/platform.rs` and `tests/opcode_tags.rs`. The golden image fixture
was regenerated for the changed shipped modules, its size unchanged.

- `984e1fe7` -- the design and the plan.
- `46951cfd` -- weak arrays and ephemerons in the full collection.
- `d89ba60a`, `ed28ab72` -- in the scavenge, and the tests that reach its
  ephemeron fixpoint and an object promoted by age.
- `97360e7d`, `922d5ed6` -- `WeakArray` and `garbageCollect` in the
  kernel, the timing of `garbageCollect` pinned and the refusals widened.
- `6c3248b9`, `14dcbd6d` -- `Ephemeron` in the kernel, and a future
  standing for a value refused as its key.
- `20ef31b3` -- `WeakMap`.
- `84559287` -- weak arrays and ephemerons in the image.
- `e8824504` -- the documents.
- `97efe13a`, `36bc8a67`, `fd2e57e7`, `bfa1d93a` and this commit -- the
  format decoded once, the fixpoint's index, recorded only while a key is
  pending, and entered only after two scans.

What the branch leaves open is in [the issues](issues/README.md): running
the finalizer, which comes with the actors' event loop; the image encoder's
ephemeron fixpoint, which still rescans per round; and
`Interpreter::instantiate` bypassing `decide_factory`. Road step 5,
mirrors and atomic installation, is next.

## The front end's cost (2026-10-17)

Plan: [attach-on-demand](superpowers/plans/2026-10-17-1049-attach-on-demand.md);
[frontend.md](design/frontend.md), "Comments" and "The corpus as a parser gate";
[memory.md](design/memory.md), "The allocator of the Rust side".

- **A corpus benchmark.** A benchmark of the syntax crate's, which
  `ns-next-analyzer bench-parse --per-file` has since replaced, timed
  `lex`, `parse` and `parse_for_editor` over every corpus module, per
  module and in total, with tokens and time per token. It showed the
  comment attachment at 38 % of a parse.
- **The comment attachment on demand.** The tree of every commentable
  node is gone: a prepass records each node once, one loop over the
  records writes a 12-byte entry per node, and a descent opens only the
  nodes a comment lies in. The first algorithm stays, test-only, as the
  reference in `attach/reference.rs`, and oracle tests hold the descent to
  it over every source and fifteen prefixes of each. `parse` over the
  corpus went from 114 ms to 94.8 ms on Windows' heap, and the
  super-linear corner with many comments among many children is gone.
- **Equality allocates nothing for a pair its first step decides.**
  `derived_equality` allocated its work stack for every `=` it reached;
  Richards went from 83.9 to 71.7 ms.
- **mimalloc in `ns-next` and `ns-next-analyzer`.** `parse-corpus` went
  from 164 to 77 ms, a boot from source from 14.9 to 11.8 ms, several
  benchmarks 3 % to 11 % faster; a boot from the embedded shipped code
  measured 3 % slower, and each process keeps about 1.2 MB more resident
  (9 MB more under `parse-corpus`).
- **Comment text crossed a word at a time.** The lexer jumps through
  comments and whitespace to the next byte that can end them, eight bytes
  at a time, instead of storing its position at every byte; under
  mimalloc `Kernel.ns` lexes in 0.18 ms instead of 0.30 ms and parses in
  1.01 ms instead of 1.15 ms (branch `perf/comment-scanning`, no plan).
- **The attachment's clean path.** On a parse without an error the
  descent reads each child's extent from the child, without the prepass
  and the loop over every node, and the parser records the empty parts
  and pattern literals; a debug build checks every such attachment
  against the walk. Under mimalloc `parse` over the corpus went from 53
  to 44.2 ms, `Kernel.ns` from 1.0 to 0.83 ms (plan
  [local-extents](superpowers/plans/2026-10-17-1930-local-extents.md)).

What the batch leaves open is in [the issues](issues/README.md): the runtime
still pays for the attachment and discards the comments, fewer allocations
in the syntax tree, and parsing files in parallel. Road step 5, mirrors and
atomic installation, is still next.

## Mirrors that read, road step 5a (2026-10-18)

Plan: [mirrors-that-read](superpowers/plans/2026-10-17-2355-mirrors-that-read.md);
[liveness-and-reflection.md](design/liveness-and-reflection.md), "Mirrors
that read"; [image-format.md](design/image-format.md), "A reified mixin is
a record of its own"; [core-library.md](design/core-library.md), "The
platform".

The read half of road step 5, split from the MirrorBuilder and the atomic
install (decided with the user on 2026-10-17). A seventh shipped module,
`platform/MirrorsFactory.ns`, built on first demand over the VM mirror and
the kernel's `Error` and `ArgumentError`, is the facet `platform mirrors`,
which hands out `ObjectMirror` and `ClassMirror`; from them a program
navigates to mixin, class declaration, method and slot mirrors and mirror
groups, in Primordial Soup's protocol with the canonical `ClassMirror`
split -- a class mirror answers every level's members, superclass first,
a mixin mirror only its own. A mirror sends its reflectee nothing, forces
no future -- a mirror on a future reflects the future object -- reads
private and protected members alike, and reads only the slot a name names,
never a farther one it shadows. No mirror hands out a value it reached
through a shipped level: a core-library level's slots are neither read nor
listed, a core-library class's enclosing object is not reflected, and a
class mirror reached by navigation holds the way to its class -- an anchor
the program gave and the steps from it -- and does not hand a core-library
class out, so a program holding one on `Top` can be written to an image
without loosening lock (4); behind that rule the leaves refuse the VM
mirror and every shipped module instance whatever the level. The mirrors
read through nineteen leaves of a new family,
`Primitive::Reflection` (`builtins/reflection.rs`), appended to `MIRROR`,
which now has 267 rows, `MirrorPrimitive` a `u16` and `Primitive` four
bytes in the padding every holder had. A mixin is reified as one
kernel-private `Mixin` object per mixin per heap, kept in a strong table
the collectors trace (`Heap`'s `mixin_objects`), and written to an image as
`OBJECT_MIXIN` (body tag 14), which names its mixin by row or by the
shipped declaration, built or not, and whose second record for one mixin
is refused before anything is allocated. Every mixin knows its enclosing
mixin (`Mixin::enclosing`, a `Weak` link) and holds its declaration's own
text, its nested declarations cut out (`Mixin::text`, a `DeclarationText`,
since road step 5b2b), so `source` answers a method's or a declaration's
text, and a slice that does not fit answers `nil`, never a panic.

No existing golden's outcome changed. New goldens under
`goldens/library/mirror/`; leaf tests in `builtins/reflection.rs`; host
tests in `tests/platform.rs`, `tests/image.rs`,
`tests/image_truncations.rs` and `tests/opcode_tags.rs`. The golden image
fixture was regenerated for the changed shipped world, its size unchanged.

- `d72dde18`, `68724fa5` -- the design and the plan.
- `38d02acf` -- the mirror table indexed with sixteen bits.
- `62a8d532`, `8a9f6f46` -- every mixin's enclosing mixin and its module's
  text, held once on a load.
- `1d3b6ec6`, `82a69ac1` -- the reified mixin, and its image record.
- `d79c2b56` -- the reflection leaves.
- `90eaa397`, `5671c56e` -- `platform mirrors`, `ObjectMirror` and
  `ClassMirror`, and the slot a name names.
- `ab751b2d`, `c7f36791` -- the mixin, declaration, method and slot
  mirrors, and program source held in a host test.
- `f4a92c72`, `e1f925f2` -- the shipped boundary, walked from the platform.
- `85a4f5d4`, `92cf5e88`, `22e47ce7`, `96fbb0c8` -- a navigated class mirror
  holding the way to its class, a shipped mixin named by its declaration
  before its class is built, and a program holding mirrors through a
  snapshot.
- `9204d749`, `e1c3a02f` -- the documents.
- `7878722a`, `55958c9b`, `9aaf742f`, `8319559f` and this commit -- the
  final review's fixes: no mirror forces a future, a synthesized class
  side keyed by an interned mixin, every kind of mirror through a
  snapshot, `ObjectMirror` and `ClassMirror` private classes of the root,
  and the documents.

What the batch leaves open is in [the issues](issues/README.md): the
activation and thread mirrors, `evaluate:` and `perform:`, `instances` and
`referringObjects`, metadata through mirrors, `getSlot:` of a lazy slot,
the indexed elements in `slots`, a mirror on a future the program resolves,
a mirror's repeated walks, and the reflective checks back in goldens.

## The VM's half of live editing, road step 5b1 (2026-10-18)

Plan: [become-and-recorded-guards](superpowers/plans/2026-10-18-1236-become-and-recorded-guards.md);
[object-model.md](design/object-model.md), "`become:` is an eager bulk
forward", "What a slot access checks";
[liveness-and-reflection.md](design/liveness-and-reflection.md), "An edit
replaces the mixin under its id".

The first of road step 5b's two plans (decided with the user on
2026-10-18), the second the MirrorBuilder, the atomic install, the weak
application cache, the image's edited mixins and run-time compilation.
Every version of a mixin answers the one id it was first registered
under: the mixin table's row holds the current version, the id of the
mixin it is declared in and its module's text, `Heap::replace_mixin`
installs a fresh mixin under an old id and keeps the version it
supersedes, and `Mutator::replace_mixin` forgets the applications and the
synthesized class side built from the old one. The hidden nested-class
slot, the shipped world's two maps and the reflection leaves' enclosing
link and text are keyed by the id. A body says whether it addresses its
own slots (`CompiledCode::addresses_own_slots`), derived as `outer_reach`
is. `become:` is one bulk, one-way forward inside the VM-mirror leaf
`elementsOf:forwardIdentityToElementsOf:ifFail:`, the `MIRROR` table's new
last row: it validates every pair, copies the identity hash, turns each old
object into a forwarder, rewrites every reference by the walk the
compaction runs, through a fourth `Relocation`, remembers every old holder
that names a young object afterwards and flushes every inline cache, in
the middle of a step and with no move epoch changed; its lock refuses
anything but an ordinary instance of a class that is no builtin and whose
mixin is not shipped, and every withheld value, since the VM mirror's
class is a builtin whose mixin is not marked shipped. An activation whose
code addresses its own slots records the application it was entered at,
from which its own-slot instructions take their slot base, and its
receiver's guard when the receiver's chain contains that application; a private or super slot accessor's cache entry records
its level and the receiver's guard; each access compares the guard, and a
mismatch walks the receiver's chain for the level and raises an ordinary
Newspeak error when it is gone. A nested class's hidden cache slot is
looked up again after its superclass clause ran, and an enclosing object
the clause forwarded to one without the declaring level gets no class but
the same error. Every program measured within noise of
master but `bench_megamorphic.ns`, +1.3-2.1%, at the edge of noise.

No existing golden's outcome changed. New tests in `heap.rs`,
`heap/world.rs`, `interpreter/mod.rs`, `interpreter/shipped_world.rs`,
`interpreter/inline_cache.rs`, `bytecode.rs`, `compiler/lower.rs`,
`shipped_code/mod.rs` and `builtins/reflection.rs`. The golden image
fixture was regenerated for the changed shipped world, only its
fingerprint changed.

- `2d28912f` -- the plan.
- `e4e5ca62` -- every version of a mixin answers the one id it was
  registered under.
- `8e406b4d` -- a body says whether it addresses its own slots.
- `e70aaed4` -- the bulk forward in the heap.
- `b69f7937` -- the forward behind one mirror leaf.
- `f0c89054`, `85919b4d` -- the own-slot instructions check a recorded
  guard, and take their slot base from the entered level.
- `14441e6b`, `66ec6450` -- private and super slot accessors check a
  recorded guard, with one verified pair per heap; a super send's slot
  handler checked too.
- `07248e23`, `8633ade8` -- comments that gave lazy forwarding or the
  current class as their reason.
- `3fd56182`, `5d9e97a6` -- the documents.
- `20f8e5f0`, `f5e467a2`, `1d925235`, `f650eaee`, `1c3ac13a` -- the final
  review's fixes: a push records the receiver's guard only for a receiver
  that has the entered level, the nested-class cache slot is looked up
  again after the clause and read before the class is stored there, and
  the documents.

What the batch left open -- the places still keyed by a mixin's address,
the question whether an edit of methods alone keeps a class's
applications, and a test not written -- road step 5b2a closed below, and
the image encoder's row ids, the last place keyed by address, road step
5b2b ("Edited programs in images, road step 5b2b" below);
`bench_megamorphic.ns`'s undiagnosed 1.3-2.1% is still open
([issue 99](issues/0099-bench-megamorphic-ns-is-1-3-to-3.md)).

## A MirrorBuilder and an atomic install, road step 5b2a (2026-10-18)

Plan: [mirror-builder-and-atomic-install](superpowers/plans/2026-10-18-2138-mirror-builder-and-atomic-install.md);
[liveness-and-reflection.md](design/liveness-and-reflection.md), "A
MirrorBuilder and an atomic install"; [object-model.md](design/object-model.md),
"What a slot access checks", "Everything stays editable";
[image-format.md](design/image-format.md), "Edited programs in the
image".

The first of road step 5b2's two plans (decided with the user on
2026-10-18), the second edited programs in images, editing a loaded
program and the reclaiming of ids. `ClassDeclarationMirror>>asBuilder`
answers a `ClassDeclarationBuilder` in `MirrorsFactory.ns`, which stages,
as strings and symbols only, a new header -- slots, factory, initializer,
never a new name, superclass or `<:` clause -- and the addition,
replacement and removal of methods on either side and of lazy slots on
the instance side; each edit is checked as it is staged by the leaf
`reflectionMixin:checkEdit:ifFail:`, and `install` sends
`reflectionMixin:installEdit:ifFail:`, the `MIRROR` table's two new last
rows, both answering `{true. declarationText. headerText}` or `{false.
diagnostic}`. An edit is spliced into its module's current text, kept per
module by its root mixin's id, the whole module parsed and resolved
again and the edited declaration's subtree compiled fresh, so every
implicit send it rebinds comes from one text; every failure is a
diagnostic before anything changes. The install, one leaf with no
safepoint in its commit, replaces every fresh mixin under its old id, a
synthesized class side's included, finds every class object over a
replaced id and their instances in one walk of the space, re-applies the
class objects in place, superclasses first, records a successor for
every level whose slots stayed -- which the slot check's cold path
accepts, so an initializer entered before an edit that kept its slots
runs on -- copies each instance whose layout changed into the new one by
its fields' declaring level, that level's occurrence in the chain and
name (`FieldName`), restamps the rest, and forwards the copies in one
bulk forward. A shipped mixin is refused; `inherits_mixin_of` and
`Heap::with_level_applying_mixin_of` match applications of one id. An
edited program is written to an image, and a program loaded from one is
edited, since road step 5b2b ("Edited programs in images, road step 5b2b"
below).

No existing golden's outcome changed. New goldens under
`goldens/library/mirror-builder/`, which go through `build` then `load`
like every golden since road step 5b2b; new tests in
`interpreter/edit.rs`, `interpreter/install.rs`, `interpreter/mod.rs`,
`builtins/reflection.rs` and `builtins/activation.rs`. The golden image
fixture was regenerated for the changed shipped world, only its
fingerprint changed.

- `d1fbee4c`, `164148a9`, `c17954af` -- the design and the plan.
- `b5024034`, `43923447` -- preparing an edit from its module's current
  text, every synthesized class side of the edited subtree paired.
- `b1bfdd6e` -- a level's successor passes the slot check, and
  applications of one id match.
- `d5197aa3` -- the atomic install, migrating the instances whose layout
  changed.
- `f3774ed8` -- the encoder refusing an edited program.
- `55bf04d7` -- the VM-mirror leaves that check and install an edit.
- `de62dd30`, `909a139d` -- the MirrorBuilder for a class's header,
  methods and lazy slots, its header text answered from the parse.
- `3c494c27`, `a46fd59d`, `0d081e05` -- the goldens, and a slot migrated
  by its declaring level and its occurrence in the chain, not by its name
  alone.
- This commit -- the documents.

What the batch left open, edited programs in images, road step 5b2b
closed below, and the reclaiming of ids, road step 5b2c, closed after it;
the hash lookup `Heap::same_mixin` adds
per non-matching level is still there, unmeasured.

## Edited programs in images, road step 5b2b (2026-10-19)

Plan: [edited-programs-in-images](superpowers/plans/2026-10-19-1702-edited-programs-in-images.md);
[liveness-and-reflection.md](design/liveness-and-reflection.md), "Edited
programs in images", "Compiling: the module's text is what an edit
edits"; [image-format.md](design/image-format.md), "Source", "Edited
programs in the image", "A frame names its body";
[object-model.md](design/object-model.md), "Source retention and
provenance".

The second of road step 5b2's plans, road step 5b2b split once more on
2026-10-19 (decided with the user), the reclaiming of ids becoming road
step 5b2c. Every declaration holds its own text, its nested declarations
cut out as holes (`DeclarationText`), a shipped module's declarations
sharing its one text per thread; a module's text is assembled from its
declarations' current versions, so an edit's preparation needs no table
of current texts and no re-parse for a declaration's source, and no
version keeps another's text alive. An image with source carries those
texts in a text table of its own, each mixin row naming its text, the
decoder refusing a text not named by exactly one declaration, so a few
megabytes cannot assemble into a hundred gigabytes; the source flag took
8 and 1 is retired. The encoder plans its rows through the ids, so an
edited program is written as it now is and loads back edited; the graph
is walked before the code table is written, which takes every body a
closure or a frame runs that some version of a row's declaration
compiled; a frame record, now body tag 15 with 10 retired, names its
body by code id, or, for shipped code, by its declaration. `ns-next build`
writes the source unless `--strip-source`, which replaced
`--debug-source`, and a program loaded from an image with source is
edited from the text the image carries, so every golden, the
MirrorBuilder's included, goes through `build` then `load` again and
`skipped_in_images` is gone. Exporting an image back to `.ns` rests on
the carried source; the decompiler is dropped (decided with the user on
2026-10-19). The bound of a rejected load counts the text table, at most
6x of its bytes ([memory.md](design/memory.md), "The amplification bound
of a rejected load").

No golden's outcome changed. New tests in `mixin.rs`,
`interpreter/install.rs`, `interpreter/core_library.rs`,
`tests/image.rs`, `tests/opcode_tags.rs` and `crates/ns-cli/tests/build_load.rs`.
The golden image fixture was regenerated for the changed shipped world,
only its fingerprint changed.

- `14cffa4e`, `5c6cfdce` -- the plan.
- `0154acbe` -- every declaration holds its own text, its nested
  declarations cut out.
- `91cc8a88`, `206c8fdc` -- the image's text table, each text owned by
  exactly one declaration.
- `b98e2560` -- an edited program written to an image, every mixin named
  by its id.
- `70d86752`, `d8b330d9` -- the code an older version runs in the code
  table, a frame naming its body by code id, a shipped frame's by its
  declaration.
- `87ea6e1e` -- a program loaded from an image edited from the text the
  image carries.
- `a2b5b635` -- the source in every image unless `--strip-source`, and
  every golden through images.
- This commit -- the documents.

What the batch leaves open is in [the issues](issues/README.md): a body's
link to its declaration text, which comes with the activation mirror. Road
step 5b2c, closed below, reclaims the ids.

## Reclaiming ids, road step 5b2c (2026-10-20)

Plan: [reclaiming-ids](superpowers/plans/2026-10-20-1318-reclaiming-ids.md);
[object-model.md](design/object-model.md), "An application has two ids",
"What a slot access checks"; [memory.md](design/memory.md), "Marking",
"Weak references"; [dispatch.md](design/dispatch.md), "The dispatch id",
"Code families", "Invalidation";
[liveness-and-reflection.md](design/liveness-and-reflection.md), "What
the id has to carry".

The last of road step 5's plans (decided with the user on 2026-10-20).
Every per-heap table live editing grows gives its rows back: a full
collection gathers, in one arm of the marking loop, the applications,
applied clauses, code ids and feedback ranges the marked class objects,
closures and frames name, reads the entered levels, recorded guards and
feedback bases of the activation stack, and `Mutator::reclaim_ids` then
frees, in order, every application nothing names with its index, its
guard id and its successor entry; exactly the cache entries and the
verified pair that named a freed guard or index, every other entry
staying warm; every module's tree of mixin ids that no live application,
class object, surviving reified mixin object or Rust holder names, and
every superseded version only the table holds whose code nothing runs;
every code id no marked closure or frame names; and the range of every
family nothing runs. Every table mints its smallest free row first and is
truncated by its trailing free rows; the guard ids likewise, and running
out of them requests a full collection. The table of reified mixins and
the application cache are weak. A registered mixin's nested declarations
are named by id in its row (`Heap::nested_of`), so a mixin holds no other
mixin's `Rc` once a heap names it. A nested class's cache slot holds a
serial per creation, so a forward to an object with a creation of its own
underway at the same index no longer loses that creation's
cyclic-definition diagnosis. A hundred edit-install-call-collect rounds
grow no table past its size after the second round. The ids are per heap
and never on the wire, so no tag and no image layout changed.

No golden's outcome changed. New tests in `heap/ids.rs`,
`interpreter/inline_cache.rs`, `interpreter/reclaim.rs`,
`interpreter/install.rs` and `builtins/reflection.rs`, and the golden `goldens/library/mirror/a_reachable_reified_mixin_keeps_its_identity.ns`.

- `24f80cc9`, `47dac690` -- the design and the plan.
- `57257d5f` -- the smallest free id minted first, and a full collection
  requested when the guard ids run out.
- `6a4b5df0` -- a serial per nested-class creation.
- `fee520aa` -- a registered mixin's nested declarations named by id.
- `e871069f`, `2f70d825` -- dead applications and their guard ids
  reclaimed, the caches scrubbed selectively, the reified mixins weak.
- `eacb8e3d` -- dead mixin trees, superseded versions and code ids.
- `c38034f8` -- the feedback ranges of families nothing runs.
- This commit -- the documents.

What the batch leaves open is in [the issues](issues/README.md): what the
reclamation costs a full collection, unmeasured in a release build; the
feedback range of a decoded closure, which no family holds and nothing
frees; and the name a superseded class side answers once its instance
side is dropped.

## Inline allocation, road step 6 (2026-10-22)

Plan: [inline-allocation](superpowers/plans/2026-10-22-0008-inline-allocation.md);
[memory.md](design/memory.md), "The memory layer", "Inline allocation";
[object-model.md](design/object-model.md), "Instantiation";
[execution.md](design/execution.md), "What inline allocation moved".

Decided with the user on 2026-10-22. A young object whose header holds
its word count is allocated by one comparison: the reservation of
`ns-memory` holds a bump cursor, eden's top is that cursor, and its limit
lies 8 bytes below eden's scavenge threshold, so the fast bump never
requests a scavenge and an allocation reaching the threshold takes the
cold path, `Heap::allocate_block`, `#[cold]` and unchanged in what it
decides; while the image decoder allocates old, no fast bump succeeds.
An ordinary instance's header is precomputed on its application, and the
guards of a closure, a frame and a boxed `Float` are kept on the heap, so
those allocations look nothing up; a closure, a frame and a float store
every field explicitly, checked in a debug build against the scavenge's
poison. A body caches its code id with its heap's code-table epoch,
unique per heap and renewed whenever a full collection frees a code row,
so `MakeClosure` and a frame's first reify skip the map. `Array new:`,
`MakeArray` and `MakeVector` build no `Vec`, and `Array new:` asks
`Heap::array_fits`, which probes only a large array. `new` of a class
whose application runs no code -- no initializer code at any level, every
clause naming its superclass's factory with no arguments, no `<:` level
among the class objects of its chain -- is one lookup of the application,
a bump and a nil fill, with no walk, checked against the walk in a debug
build; the walk reads per-level facts copied out of each application
instead of cloning it. `vm.rs` changes only in the two helpers behind
`MakeArray` and `MakeVector`. Every source of the 24 measured is faster
than at `master`, by 2.2% to 12.8%; small residual slowdowns of the last
two parts on NBody, Richards, DeltaBlue and Havlak stay inside the
ranges, and all five parts were kept.

No golden's outcome changed. New tests in `ns-memory` (the cursor),
`heap/space.rs`, `heap.rs` (a fast and a cold allocation write the same
words, for every kind; the bump's edges; the code-id cache),
`interpreter/instantiate.rs` (the fast `new` and its conditions) and
`tests/array_leaves.rs`; the tests that collect by hand run in debug
builds only, so the release suite compiles.

- `173e46a6`, `4aa6d6c5`, `49f85f86` -- the design and the plan.
- `52953e5f` -- the bump cursor in the reservation.
- `db933a60` -- the fast bump before the cold `allocate_block`.
- `f43afaa2` -- the code-id cache.
- `207d13ab`, `97622c91` -- closures, frames and boxed floats with a
  precomputed header, and the tests that prove the fast bump ran.
- `efda979c` -- arrays without a `Vec`.
- `91c1d424` -- `new` of a class with no initializer code.
- `59e3c997` -- the hand-collecting tests gated to debug builds.
- This commit -- the documents.

What the batch leaves open is in [the issues](issues/README.md): `new` as
compiled code, next; the residual slowdowns, measured again after it;
clean blocks; the array probe against the old space's size rather than
its free room; and the two sites that still build a `Vec` before they
allocate.

## Java counterparts of the Are We Fast Yet benchmarks (2026-10-22)

Plan: [java-benchmarks](superpowers/plans/2026-10-22-1522-java-benchmarks.md);
[execution.md](design/execution.md), "The Are We Fast Yet benchmarks";
`THIRD-PARTY-NOTICES.md`, "Are We Fast Yet"; `prior-art/PROVENANCE.md`.

Decided with the user on 2026-10-22. Every program of
`benchmarks/are-we-fast-yet/newspeak/` has a Java counterpart under `benchmarks/are-we-fast-yet/java/` that
does the same work, so ns-next's scores can be put beside a JVM's under one
protocol. Are We Fast Yet is a submodule at `prior-art/are-we-fast-yet`,
pinned at `74306fec`; its Java versions of the fourteen benchmarks and of
the harness are adapted as the `.ns` ports were -- one `bench()` that runs
once at the port's size and throws the port's `Error` text, the ports'
sizes and results, names written out, upstream's algorithm and `som`
collections kept, `Vector.removeLast()` their one addition -- and
`RichardsTon80` and `DeltaBlueTon80` are translated from our ports. Each
file keeps its upstream notice, and `THIRD-PARTY-NOTICES.md` carries the
texts. `AreWeFastYet.java` takes the `.ns` harness's command line and
prints its lines, and both harnesses take `--warm-up <milliseconds>` and
`--measure <milliseconds>` after `--timed`, 3 and 20 by default, so a peak
comparison can give a JIT time on both sides. The microbenchmarks get no
Java counterpart.

The `benchmarks` gate compiles the Java sources with `javac --release 21`
once per content, from `JAVA_HOME` or `PATH`, and holds each Java
benchmark to its line of `benchmarks/are-we-fast-yet/newspeak.toml`
(`java::<Name>`), its timed score to the harness's shape
(`java-timed::<Name>`), and both harnesses' flags to a score and to the
usage error (`flags::{ns-next,java}::*`); the default profile needs no JDK.
No golden's outcome changed.

- `17f5b946`, `153c6639` -- the design and the plan.
- `3c56183b`, `220c728b` -- the submodule, the notices, the harness, the
  `som` collections and seven benchmarks, verified in the gate, and its
  review.
- `046e2500` -- Mandelbrot, NBody, Richards and Json.
- `33fa4aba` -- DeltaBlue, Havlak and CD.
- `1f7cf02e` -- the Ton80 translations.
- `fe965209` -- `--warm-up` and `--measure` in both harnesses.
- `53345eb9`, `32555711` -- the documents.
- This commit -- the final review's fixes: the trials run `java` and
  `javac` without the JVM option variables, an empty `JAVA_HOME` counts as
  unset, older compilations are removed, the three score trials are one
  function, and the CD files carry CDx's BSD-3 notice.

## `new` as compiled code, after road step 6 (2026-10-23)

Plan: [compiled-new](superpowers/plans/2026-10-22-2051-compiled-new.md);
[object-model.md](design/object-model.md), "Instantiation", "Mixin
application", "The nested-class accessor", "Decisions";
[compiler.md](design/compiler.md), "The three initializer bodies";
[execution.md](design/execution.md), "A superclass chain nests one
activation per level".

Decided with the user on 2026-10-22, in eight decisions, for performance
first and uniformity with the references second. Instantiation was the one
piece of ordinary Newspeak semantics still run by a Rust state machine, the
walk in `interpreter/instantiate.rs`; it is now code the compiler emits, as
Squeak-Newspeak, SOMns and Primordial Soup compile it. A factory entry
carries `compiler::factory_body` of its arity -- `AllocateInstance`, which
makes every refusal and builtin case the walk made, `InitializeInstance`
and a return of the instance -- synthesized from the arity alone by both
lowerings and the image decoder, so no image carries one; `Foo new` is an
ordinary send that the inline caches answer, the entry's body riding the
cache. Each mixin carries three initializer bodies, the full one, its own
part and, for a declaration with `<:` clauses, a standalone one, outside
the method table so that no message reaches them; the clause messages'
arguments are lowered inline, and their bodies, code kind 4 and frame kinds
5 and 6 are retired. Five instructions (41 to 45) check the `<:` clauses,
initialize the superclass from inside the running initializer after its
arguments ran, and run each applied level's own part; levels whose bodies
would only check are passed in a loop, so `Array new` is one activation.
Initializers of levels with code nest, so a chain deeper than the depth
limit overflows. A level a `<:` clause added that a program reaches through
a mirror is an ordinary class of its mixin. A declaration without a body is
the mixin application it writes -- a deviation from §6 and §6.2 fixed --
its class object the level its last clause adds, named for the declaration
and carrying its factory through its metaclass; amended with the user while
building it, that class object also records the declaration's enclosing
object and declaring class, where its own code starts its lexical walk, as
SOMns decides it, while the applied mixin's code walks its own, and its own
`super` starts at the class object's superclass, as §5.10 says; reflection
reports the declaration's name and enclosing object, the
value conditions and equality hold to both, and a new mirror leaf,
`behaviorLevelEnclosing:ifFail:`, gives `Behavior>>=`'s fallback the
level's. A nested-class accessor stays bodiless, and its cache entry holds
the hidden slot's absolute index, so a hit is a guard and one load; a
`super` send's cache key is S's application. Measured against `master`, after a performance round that
took the lexical origin from the code and did the factory's first two
instructions at its push, all seven micro sources and fifteen of the sixteen
Are We Fast Yet programs are faster (`bench_newarg.ns` -20%, the other micro
sources -2% to -7%, Sieve level): execution.md, "What `new` as compiled code
moved".

No existing golden's outcome changed. New goldens pin a clause argument's
effect before §6.1's mismatch, a chain deeper than the depth limit, a level
reached through a mirror, the body-less declaration and the scope, `super`
and reflection of its own code, a body-less root and three value cases; new
tests in `tests/compiler.rs`, `tests/reference_lowering.rs`,
`tests/image.rs`, `tests/instantiate.rs`, `tests/vm_initializer.rs`,
`tests/inline_caches.rs`, `tests/factory_send.rs`, `tests/opcode_tags.rs`
and `builtins/value.rs`.

- `963b7019`, `da2eca3a`, `2c75eddc`, `2e28a99b` -- the design and the plan.
- `2523c775` -- the five instructions and their encodings.
- `0b388776`, `7cf04df0` -- the three initializer bodies and the factory
  body, and a factory body of constant size.
- `99c27b58`, `88a9baf5` -- `new` runs the compiled factory and
  initializers, and the walk goes; the factory's body rides the cache, and
  levels whose clauses run nothing are passed.
- `273eac3b`, `c0db1bde`, `2a2b2b15` -- the clause-message bodies and their
  frame kinds go, and code kind 4 is retired.
- `85c8d232` -- a nested-class accessor hit reads the cached field.
- `b76598b9`, `55fc92b5`, `d562c422`, `a371f1bb`, `a0b0af45` -- a
  declaration without a body is the mixin application it writes, and its
  own code resolves, sends `super` and is reflected in its own scope.
- This commit -- the documents.

What the batch leaves open is in [the issues](issues/README.md): road step
7, next; the futures of simultaneous slots, which stay in Rust; the
scalar replacement of values, at road step 9; instantiation's `u16`
ceilings; a private nested class's cached field for a subclass instance;
`SendKey`'s word for the running class; and the reviews' leftovers.

## Resuming an activation from its frame, road step 7b (2026-10-24)

Plan: [resuming-frames](superpowers/plans/2026-10-24-0140-resuming-frames.md);
[execution.md](design/execution.md), "Suspending and resuming",
"Unwinding", "JIT tiers"; [memory.md](design/memory.md), "Frames,
the activation stack and the marriage", "What the collector traces";
[image-format.md](design/image-format.md), "Suspend and resume".

Decided with the user on 2026-10-24: road step 7 is cut into four parts,
7b, 7a, 7a′ and 7c, in that order, 7a (frames as words in one contiguous
reservation of `ns-memory`, the depth limit kept and a byte bound added as
a net) taken only if the interpreter measures no slower and otherwise
moved to road step 8. 7b is the landing point of every later
deoptimization, built after Primordial Soup's `CreateBaseFrame` and Cog's
`makeBaseFrameFor`: `Heap::suspend_activations` turns every activation of
the run into its frame object, each holding all its registers and naming
its sender's frame, and `Heap::resume_activation` puts one back on the
stack, lazily -- only the top comes back, and each sender when something
returns or unwinds into it, through `Continuation::ReturnToSuspended`, so a
resume costs what is returned into. A frame's `MARRIED` word tells its
three states: a stack index while it runs, a negative row of the heap's
side table while it is suspended, nil once it has returned. The side table
holds what a frame object cannot -- the continuation, whether it counts
against the depth limit, the entered level -- so a reified frame grows by
nothing; it is a root of every collector, the reclaim gathers its entered
levels, and the depth count is one running total that suspension leaves
alone. The unwinder decides its destination before every pop, `^` reaches
a suspended home, and the activation leaves, `sender` among them, and the
depth reserve's walks go on into suspended frames; `retry` keeps popping to
its `on:do:` activation, which is never skipped.
`NS_NEXT_STRESS_SUSPEND_FRAMES`, the sixth stress mode, suspends every
activation at the safepoints its schedule picks and runs on from the frames, so
every golden passes through the path. The decoder refuses a frame not marked
uncontinuable, in both passes, and cross-checks `home` against `kind`; the image
carries nothing of the side table, which suspend and resume will.

No golden's outcome changed. Measured against `master`, every one of the
seven micro sources and sixteen Are We Fast Yet programs is within -1.4%
to +1.0%, List and `bench_loop.ns` faster: execution.md, "What suspending
and resuming moved". The end-of-batch gates passed, the suite under all six
stress modes and `run-corpus` under each. New tests in `heap.rs`,
`interpreter/unwind.rs`, `tests/stress.rs`, `tests/exceptions.rs` and
`tests/image.rs`.

- `3fac36da`, `6df4e89d`, `994493a0` -- the decisions and the plan.
- `024b4bac`, `d55ca113` -- suspended frames and the side table in the
  heap, and one running depth count.
- `82c3cec3` -- the stress mode and the return into a suspended sender.
- `8322a749`, `586b6555` -- unwinding and the sender walks through
  suspended frames, and every reader and writer of an entry's continuation
  looking through its sender's link.
- `091e94c3`, `1deace7d` -- the decoder refuses a frame that could be
  resumed.
- `eb8d6138`, `663dc98b` -- the sixth stress mode in the gate, and the
  documents.
- `c3835aeb` -- the release guard of `image::package` refuses a suspended
  run.
- This commit -- the measurement and this entry.

What the batch leaves open is in [the issues](issues/README.md): road step
7a, next, then 7a′ and 7c; suspend and resume of images, which has to
carry the side table and lift the decoder's refusal; a top-level frame,
which cannot be resumed.

## Frames as words in one reservation, road step 7a (2026-10-24)

Plan: [frames-as-words](superpowers/plans/2026-10-24-1147-frames-as-words.md);
[execution.md](design/execution.md), "Representation", "The depth limit",
"What frames as words moved"; [memory.md](design/memory.md), "Frames, the
activation stack and the marriage", "What the collector traces", "The
memory layer".

Decided with the user on 2026-10-24, as the second part of road step 7:
every running activation is a frame of tagged words -- a fixed header of
thirteen words in every build, a debug build's generation in the flags
word, and its registers -- in one reservation of `ns-memory` per heap,
16 GiB on a 64-bit target, committed from its base as the stack deepens,
in place of the two vectors of values and entries; taken only if the
interpreter measures no slower, and otherwise moved to road step 8.
Staged so that each part removed one field that was not a word while the
vectors still existed: a
frame names its code by its `CodeId`, its kind is a copyable view whose
tag and argument count a flags word packs, and a continuation other than
`Deliver` is a row of a side table of the heap's, the native loops of the
time keeping theirs. Every word of a frame is a valid tagged value, so the collector
traces every word of the stack with no stack map, as Primordial Soup
scans its stack; an `ActivationReference` is the frame's word offset,
and a register access one bounds check against the committed end. The
reservation is a net beneath the depth limit, which stays the bound the
goldens pin: a push it cannot hold is refused with the limit's error, and
its last sixteenth is kept for the pushes made while the depth reserve is
held, so the handler of the overflow runs.

The first full measurement found `bench_loop.ns` 3.8% slower; a bisection
and profiles traced it to `ns-memory`'s `accessible`, which divided its byte
end by eight on every stack word, and to header reads that made three
bounds checks where one does, both fixed. What remained, +1.3% with the
builds separated, was the block layout of `vm::run`, whose hot path was
then instruction for instruction what it was before: `-C metadata` reorders
functions but leaves the run loop's layout unchanged, so three such builds
sample one layout. Decided with the user on 2026-10-24: the measuring
protocol's three builds a side vary it, the second and third aligning every
block not reached by fall-through to 16 and 32 bytes (the
`measuring-performance` skill; execution.md, "What removing the re-entries
moved"). Measured so against `master`, no program is slower and nineteen of
the twenty-four are faster, Towers -7.9%, `bench_new.ns` -6.9%,
`bench_megamorphic.ns` -5.7%, Richards -4.9%; `bench_loop.ns` +0.4%, its
builds overlapping (execution.md, "What frames as words moved", with the
`-C metadata` protocol's figures beside them). Part of the gain is
`ns-memory`'s cheaper `prefix` and `accessible`, which every object access
uses too.

No golden's outcome changed. The end-of-batch gates passed, the suite under
all six stress modes and `run-corpus` under each. New tests in `heap.rs`,
`heap/frames.rs`, `interpreter/mod.rs` and `ns-memory`.

- `102df20f`, `f749baed` -- the design and the plan.
- `ce7147cd` -- a stack entry names its code by id.
- `e7a17137` -- an activation's kind is a copyable view.
- `4e1412e4`, `f226c234` -- a continuation other than `Deliver` lives in a
  side table, and native loops keep their row.
- `062a0864`, `51ea1f25` -- the frame stack over a reservation, and every
  activation a frame of tagged words in it.
- `474b2993`, `da80a4ff` -- `ns-memory` lends its committed prefix with one
  comparison, and one bounds check per stack word.
- `4fdfe309`, `910488c2` -- the reservation refuses a push as the depth
  limit does, its overflow told from the limit's in a test.
- `73ed6d01` -- the documents.
- `1e8bffeb` -- the stack lends its words and frame headers without a
  shift.
- `8257e7d9` -- the reservation's overflow test runs without the stress mode
  `SUSPEND_FRAMES`, which empties the stack.
- This commit -- the measurement, the protocol that varies the block
  layout, and this entry.

What the batch leaves open is in [the issues](issues/README.md): road step
7a′, next, then 7c.

## Overlapping register windows, road step 7a′ (2026-10-26)

Plans: [register-windows](superpowers/plans/2026-10-24-2054-register-windows.md),
[leftover-analysis](superpowers/plans/2026-10-25-1248-leftover-analysis.md)
(superseded from its Task 1 on),
[leftover-bitsets](superpowers/plans/2026-10-25-1635-leftover-bitsets.md);
[execution.md](design/execution.md), "Overlapping register windows",
"What contiguous arguments moved", "What overlapping windows moved", "What
the leftover analysis moved", "Keeping the hot path in registers";
[compiler.md](design/compiler.md), "Registers", "What a callee leaves",
"Limits"; [memory.md](design/memory.md), "What the collector traces";
[image-format.md](design/image-format.md), "Verification".

Decided with the user on 2026-10-24, as the third part of road step 7: the
register windows overlap in Cog's layout -- a frame's arguments, then its
header, then its other registers -- so that a caller's outgoing arguments
are its callee's first registers; built in two stages, each measured
against the tree before it with three builds a side.

The first stage makes a send's arguments contiguous slots, allocated after
its receiver and lowered into directly, or consecutive sources read in
place; decisions, primitives and builtins read them through an argument
window, and the argument buffer is gone. As first built it made every
program slower, Mandelbrot by 28%. A bisection found a sixteen-byte window
built by narrow stores and read back wide, a store-forwarding stall on
every read, and a placement loop inlined into every send path, which cost
`vm::run` its registers. With the window travelling in registers as a tag
and one word, the placement out of line and a push writing through the
slices the frame stack answers, no program is slower than `master` with
its builds separated and twelve of twenty-four are faster, Mandelbrot
-4.7% and NBody -4.1%.

The second stage lays a send's own callee on its sender's slots: the
header 13 words in every build, a debug build's generation in the flags
word, its numbers left out of the register numbering, of frame objects and
of image records; the pop restoring the top the callee was pushed at,
which its caller word records; and the decoder refusing a register that
names a header word, a write to an argument register and an outer load or
store into another frame's scratch. As first built it made every program
but `bench_loop.ns` slower, by up to 19.2%: the 72-byte header, moved by
value through the push's inlined layers, was copied into each and read
back wide. With the header lent, the push's small helpers inlined and a
value-answered send's step forgotten -- which speeds the first stage too,
so the second is judged against the first with it -- fourteen programs
were still 1.1-2.3% slower, mostly through the pop's nil fill of the words
its callee gave back. Decided with the user on 2026-10-25: the fill goes.
The leftover analysis, one pass over bitsets, finds the scratch registers
a body may read before it writes them; the decoder refuses image code that
reads one, both lowerings check every body in a debug build, and every
trace of the stack drops them, so neither a push nor a pop writes a scratch
register, and a debug build writes a poison word into them and refuses an
instruction's read of it. Stated construct limits bound the analysis: 2^20
instructions a body, 255 parameters or arguments, 1,024 `<:` clauses, each
past which a body compiles to one that raises. Against the tree with the
fills, no program is slower with its builds separated and the geometric
mean is -1.34%; against the first stage, -0.09%, DeltaBlueTon80 +1.6% and
Mandelbrot +0.5% slower with their builds separated. A 99,000-frame stack
under about 30 scavenges cost 7.9% while the dropping was a pre-pass of its
own that walked the stack twice, and is level since the stack's trace drops
them frame by frame as it walks.

Twice in the step the machine code, not the algorithm, cost 10-28%, found
only after hours of measuring. `cargo xtask gates codegen`, a gate group
run at the end of every batch that changes the runtime, holds each hot
function of the send, push and return path to a budget of instructions
and of wide stack loads over narrower stores, and release-only size tests
pin what the path passes by value.

The sends naming their slots retired six wire tags and the code kinds four,
and each limit a body can pass has a literal tag of its own. No golden's
outcome changed. Three new goldens under
`goldens/language/evaluation-order/` pin a setter's value across its
send's callee and a push that is not its sender's callee leaving the
sender's window. The end-of-batch gates passed, the suite under all six
stress modes and `run-corpus` under each. New tests in
`bytecode/leftovers/tests.rs`, `heap.rs`, `heap/frames.rs`,
`interpreter/mod.rs`,
`tests/image.rs`, `tests/compact_encoding.rs`, `tests/compiler.rs`,
`tests/vm.rs` and `tests/opcode_tags.rs`.

- `09a351f6`, `85a6e5a0`, `da1a1527` -- the design and the plan.
- `a28144d8`, `e26b9234`, `39dac5d9`, `4e1a4e40`, `73fc2d33` -- a send
  names its contiguous slots, its arguments and an inlined integer
  operation's result are lowered into them, and decisions read them where
  they are.
- `53111f9c`, `87a65f87`, `f4506e60`, `4817af80`, `4e1e0f13`, `d961093a`
  -- the first stage's regression recovered: the window in registers, a
  setter's value in its slot, placement only where a send cannot read in
  place, a push writing through the frame stack's slices.
- `9e3b85fc` -- the first stage measured.
- `a5c8c137`, `892e592b` -- the header 13 words in every build.
- `a27cc465`, `8124725c` -- a callee's frame on its caller's slots.
- `ea9f5153`, `8f85b9c7` -- frame objects without the header's numbers.
- `440e1caf`, `ff139fb3` -- the decoder's refusals, and the code kinds'
  tags pinned.
- `a7ec0b01`, `9ca7d018`, `d8a3dbbc`, `c6216401`, `3f39ad70`, `786f2bd6`,
  `43685fc7`, `9abb02a1` -- the second stage's regression narrowed: the
  header lent, a vector read through the register base, helpers inline, a
  value-answered send's step forgotten, the caller word recording the top.
  `549adf13`, a return writing through the switch's register base, was
  measured slower and reverted in `152eee66`.
- `2e3a4206`, `0a6d1cef`, `813e1789`, `5c619956`, `fb641472`, `7000b2da`,
  `1e533895`, `9db37f96`, `d48d46e4` -- the codegen gate and the hot
  path's size tests.
- `78a17506`, `fd30d0d4` -- the leftover analysis planned, and the README
  running every xtask goal.
- `2091ed43`, `1f1e3033`, `8b1b6f2a` -- the register effects of an
  instruction in `bytecode.rs`, and a first analysis over undo logs,
  replaced by the bitsets.
- `f84186bb` -- the plan over bitsets, with construct limits.
- `dab835b1`, `a6882c9e`, `b9e4adfb` -- the construct limits.
- `65b7f01d`, `d8e9d90d`, `6f3631fc` -- the analysis over bitsets, and both
  lowerings checking it.
- `a4f6a6a9` -- the decoder refuses code that reads what it did not write.
- `a37984e1`, `c9e6fdfc`, `3c151532` -- the collector drops the tainted
  registers, and neither a push nor a pop fills them.
- `b098927f`, `7d7f415d`, `64ca6176`, `11f47914`, `1b0d53de` -- a deep
  stack walked once, the dropping folded into the stack's trace, the trace
  out of line.
- `9171957f` -- a tail-call interpreter as the first measurement of fixed
  registers.
- `e18b5488` -- what the leftover analysis measured.
- This commit -- the second stage measured, and this entry.

What the batch leaves open is in [the issues](issues/README.md): road step 7c,
next; DeltaBlueTon80 and
Mandelbrot slower after the overlap; the send and return functions'
placement moving with the collector's code size.

## Four clippy lints (2026-10-26)

Plan: [clippy-lints](superpowers/plans/2026-10-26-1227-clippy-lints.md);
[design/README.md](design/README.md), "Gates"; `Cargo.toml`,
`[workspace.lints.clippy]`.

Decided with the user on 2026-10-26, after road step 7a′: the workspace
enables `undocumented_unsafe_blocks` (`ns-memory`, the one crate with
`unsafe`, had no hit), `allow_attributes_without_reason`,
`cast_possible_truncation` and `cast_sign_loss`. Every `#[allow]` became
an `#[expect(.., reason = ..)]`, or stays an `allow` where an `expect`
would be unfulfilled in some build. Every narrowing cast outside tests
now takes one of five forms: a deliberate sign reinterpretation through
`cast_unsigned()` / `cast_signed()`; a checked `try_from` with an
invariant panic where an invariant bounds it off the hot path; a helper
beside the bound's owner where it is on the hot path
(`heap/frames.rs`'s `number_as_u32`, `number_as_usize`, `stack_offset`);
a named helper for a deliberate truncation to low bits
(`arbitrary_integer/`'s `low_digit` and `high_digit`); and, for a value a
program, an image or an editor decides, an answer of the error or `None`
the surrounding code already gives an out-of-range value. Test code is
exempt, each test module or file naming the lints that fire there. The
codegen budgets were not touched. No golden, `run-corpus` output or
benchmark outcome changed.

The audit found two defects, each fixed with a test that failed before
it: an LSP position past `u32` was wrapped and is clamped
(`d992b0bb`); an index past `usize` was wrapped on a 32-bit target and is
refused (`a99df2fe`). `whole_file_edit_guarded` (part of `9aa018aa`) is
a guard, not a fix: `changed_span` now runs only when the hints changed
the text, which they never do to a text `parse` refused, so
`Span::from_offsets` cannot panic there. Nothing else was found unbounded: `compact.rs`'s side
tables, the typed-array stores, the symbol interner (which aborts with a
stated message) and the numerics were all bounded.

- `4e32fd73` -- the plan.
- `66f135d7` -- every lint exception states its reason, and every unsafe
  block its safety.
- `e13dff36`, `d992b0bb`, `9aa018aa` -- the frontend and the analyzer
  narrow through the bounds the source keeps.
- `e06e582b`, `a99df2fe`, `32801e13`, `183d6109` -- the heap, the run
  loop, the encoding, the compiler, the builtins and the numerics.
- The commit that enables the cast lints and exempts test code.

What the batch leaves open is in [the issues](issues/README.md): road step
7c, next.

## The deoptimization contract, road step 7c (2026-10-27)

Decided with the user on 2026-10-27, the last part of road step 7, and
written, not built: [execution.md](design/execution.md), "The
deoptimization contract", which road steps 8 and 9 build to. Every
observer of an activation runs only after machine code's exit to the run
loop, and the exit materializes every compiled frame as interpreted
ones, so the hot path writes nothing only an observer needs: compiled
frames lie at the interpreter's positions on the activation stack and a
call writes no header word, the return addresses lie on the native
stack of the thread that runs the interpreter and are mapped to program
counters at the exit, a frame
pushed by compiled code returns by a bare `ret`, a poll spills only when
it is taken, and the depth count stays exact with an inlined scope's
depth folded in as a constant. A baseline frame becomes interpreted, and
an interpreted one baseline at a backward jump, in place; an optimized
frame is deoptimized lazily, into the suspended frames of road step 7b,
resuming either by delivering a send's value or by running an
instruction again; optimized code has metadata only at interrupt points
and may declare a raw area per code; observed kernel methods are never
inlined, and a walk over activations reifies only what it answers.
Grounded in Cog, Strongtalk and Primordial Soup, with HotSpot and V8 as
background. Only Markdown changed.

What it leaves open is in [the issues](issues/README.md): real Newspeak
bodies for the loops and `do:`, next.

## The handler search as a leaf (2026-10-27)

Decided with the user on 2026-10-27, after road step 7c, which asked for
it ([execution.md](design/execution.md), "The deoptimization
contract", "Observers"). `Exception>>invokeNextHandler` walked the
senders through `activationSender:`, which reified every activation it
passed -- a frame object each; it now steps with one leaf,
`activationNextHandler:ifFail:`, which walks the frames along
`heap/walk.rs`'s `ScopeCursor` -- live, then suspended -- and
reifies only the next enabled `on:do:` activation it answers, as Cog's
`primitiveFindHandlerContext` marries only the context it finds.
`activationIsActiveHandler:ifFail:` lost its only caller and is gone. A
signal allocates the same however deep below its handler it is raised
(`a_handler_search_reifies_no_frame_it_passes`, under both lowerings).
The search for unwind markers needed no leaf: the Rust unwinder reads
them where they lie and reifies nothing, so the contract's sentence that
named two leaves was corrected. Measured against `master`,
`benchmarks/micro/bench_signal.ns`, a new microbenchmark, takes 58% less
time and every other source is level ([execution.md](design/execution.md),
"What the handler-search leaf moved"). No golden, `run-corpus` output or
benchmark outcome changed; the golden image fixture was regenerated, its
fingerprint alone moving with the changed core library.

- `357aa1e0` -- the plan.
- `3342fd39` -- `bench_signal.ns`.
- `9d550f6b` -- the leaf and the search over it.
- The commit that records the measurement and closes the documents.

What the batch leaves open is in [the issues](issues/README.md): real
Newspeak bodies for the loops and `do:`, next.

## Real Newspeak bodies for the loops and `do:` (2026-10-27)

Decided with the user on 2026-10-27, the step between road steps 7 and 8
([core-library.md](design/core-library.md), "Real bodies for control flow
and `do:`"). `Closure>>whileTrue:` and `whileFalse:` are
`^[self value] whileTrue: [body value]` and its twin, the loop the
compiler inlines, and `Array>>do:` reads its size through the
`collectionSize:` leaf -- so an instance of a user subclass of `Array`
with no elements goes on to `Collection>>do:` -- and walks it with an
inlined `whileTrue:` sending `at:` and `value:`, one activation per
element. The mirror rows `block:whileTrue:ifFail:`,
`block:whileFalse:ifFail:` and `collection:do:ifFail:`, the native loops
`WhileLoop` and `DoLoop`, `LoopAction`, the continuations
`WhileCondition`, `WhileBody` and `DoElement`, and `Closure>>valueOf:with:`
are gone, and so is `Closure>>valueOf:`, since a future's `resolve`
sends its computation `value` itself. The reference
lowering, which inlined nothing, sent `Closure>>whileTrue:`'s own loop to
itself until the depth limit, so it now lowers a `whileTrue:` or
`whileFalse:` over two block literals as a naive loop -- real closures,
made once, a `SendInlinable` of `value` to each per turn, the guard and a
back edge -- whose block activations are exempt from the depth count as a
control-flow step's are, so both lowerings still overflow at the same
level ([compiler.md](design/compiler.md), "What it emits", "How the limit
counts"). A loop over blocks held in variables now takes one counted
`Closure>>whileTrue:` activation under both lowerings, so
`tests/trampoline.rs`'s recursion through the natives runs 30,000 levels
instead of 40,000. No golden, `run-corpus` output or benchmark outcome
changed; five goldens were added -- a loop receiver that takes a
parameter, a `whileFalse:` condition that goes non-Boolean, a payload-less
`Array` subclass sent `do:`, `do:` on an empty array, and a recursion
through a literal loop under both lowerings -- and the golden image
fixture was regenerated, its fingerprint alone moving with the changed
core library. Before a JIT the loops cost: `bench_do.ns` is 61% slower,
Bounce 17%, CD 3.3%, the geometric mean over twenty-three sources 4.8%,
and the two leaf-based alternatives measured slower still. The
measurement is [execution.md](design/execution.md),
"What Newspeak loop bodies moved".

- `4993673a` -- the plan.
- `d171328f` -- `whileTrue:` and `whileFalse:` in Newspeak, and the
  reference lowering's loop.
- `1b0bec1f` -- `Array>>do:` in Newspeak.
- `f193f905` -- the documents.
- `08a68945` -- `benchmarks/micro/bench_while.ns`.
- `87cf2280` -- the measurement.
- `ce515ed5` -- the final review's findings.

What the batch leaves open is in [the issues](issues/README.md): the depth
flag a continuation's push still takes, dead now, to be removed and
measured; road step 8, the baseline JIT, next.

## The baseline JIT's foundation (2026-10-28)

Road step 8, designed with the user on 2026-10-27
([execution.md](design/execution.md), "The baseline JIT"), its
first two stages built ("The baseline JIT's foundation"). `ns-memory`
gained the code zone: one reservation of at most 128 MiB mapped twice,
an executable view and a writable one its one writer stores through,
the entry into machine code and the shim through which machine code
calls a Rust leaf. The new crate `ns-assembler` holds the abstract
operations, with a stated contract on the condition flags, and the x64
encoder, every encoding constant named and cited from the Intel SDM --
a rule `tests/encoding_sources.rs` holds every encoder file to, asked for
by the user -- and every encoding checked against `iced-x86`.
`crates/ns-runtime/src/jit/` holds the macro assembler of the VM's
idioms, the entry and exit stubs (an exit jumps to its stub), the
baseline compiler's one exhaustive `match` over `Instruction`, the
generic leaf that runs a straight-line instruction through the
interpreter's own function, and the trigger: a body is compiled at its
second entry, a run's base activation included, and runs as machine code
up to its first instruction without a template -- moves, immediate
literals, jumps with a poll on every back edge and `IntegerBinary`'s
`SmallInteger` arithmetic have one. Two stress modes, the seventh and
eighth, compile and enter every body at its first entry and take the
exit at every poll. Entering every body whose first instruction had a
template measured `bench_block` 31.5% and `bench_send` 21.7% slower, so a body is
entered only when its code can loop before its first exit; after that,
measured with three builds a side, no program is slower than `master`
with its builds separated and the geometric mean over twenty-two sources
is -0.34% ([execution.md](design/execution.md), "What the baseline JIT's
foundation moved"). No golden, `run-corpus` output or benchmark outcome
changed; two goldens were added under `goldens/runtime/jit/`, a counting
loop and an overflow in machine code.

- `741f053b` -- the design.
- `144b0823` -- the plan.
- `522699e4`, `efa0f081` -- the code zone.
- `c00fb084` -- the entry into machine code and the leaf shim.
- `3cb95b08`, `378e4c41` -- `ns-assembler` and its flag contract.
- `8556c5b7`, `00a28f85` -- the macro assembler and the stubs.
- `09901e5b`, `11dfb8f6`, `9ef5d31f` -- the compile trigger and the
  exhaustive `match`.
- `316d2192`, `af3b5ae4` -- named, sourced encodings, held by a test.
- `f75dcab0`, `82cac2c5` -- the two stress modes.
- `c5018cec` -- the templates and the generic leaf.
- `f5d30c2b` -- a body leaving before a loop is never entered.
- `749bcb1f`, `b4320910`, `84db4374` -- the measurement, the test that
  the default trigger enters a loop, and the documents.
- `51e7c90a`, `4a8429df`, `ab0a4165`, `5ce8a0fa`, `583baf66`, `cc96fe57`,
  `a517a39d` and the documents' commit after them, which records their
  measurement (no program slower than `84db4374`, the geometric mean
  -0.60%) -- the whole-branch review's
  fixes: one `cfg(ns_jit)` for where the JIT is built, an entry block of
  thirty-two words with the leaf call's stack pointer in it and `r13`
  free, the safepoint request moved into the machine words apart from
  the mutator, the code zone entered by exposed provenance, AArch64's
  overflow after a multiply stated, and the stress gate's run of the
  suite with the JIT off, which the JIT's own tests now pass.

What the batch leaves open is in [the issues](issues/README.md): road step
8's third stage, sends and the caches in machine code, next, and what the
foundation's reviews left to the stages after it.

## Sends and the caches in machine code, road step 8's third stage (2026-10-29)

Road step 8's third stage ([execution.md](design/execution.md), "The
baseline JIT's foundation", "Sends, returns and the exit that
materializes"; [its plan](superpowers/plans/2026-10-28-1928-jit-sends.md)).
Every inline cache entry has a machine-readable cell beside it, in a
reservation of its own, written in the same function as the entry, and
the global cache a mirror of rows; a cached `SendPublic`, `SendLexical`
or `SendSuper` compares its guard with its cell's and calls through the
cell into the callee's machine code or a stub -- polymorphic,
megamorphic, a getter, a setter, a quick method, a leaf-safe mirror
method, the leaf stub, the refusing stub -- each doing what
`act_with_base` does for its target; the callee writes its own header
places after its checks and returns by `ret`; the miss leaf decides the
send as the interpreter's miss does, compiles a callee at its second
entry from inside machine code and heals the cells it went through; an
exit at any depth of compiled frames walks their return addresses and
materializes them; the depth count, the stack's end, the callee
hand-over and the application id table's address are machine words.
Every register the sends and the stubs use is a named role of the macro
assembler, held by a source scan. A body that could not loop was entered
only by compiled calls until the next milestone made the entry cheap, and
one that keeps leaving its machine code is abandoned. Measured with three builds a side against `master`
([execution.md](design/execution.md), "What sends in machine code
moved"): the geometric mean over twenty-two sources -14.84% with the JIT
on, `bench_send` -75.8%, `bench_loop` -60.6%, List -56.5%, Mandelbrot
-29.8%, Json -21.6% and Havlak -3.3%, Richards level; eleven sources
slower by 0.9% to 3.7% with their builds separated, all programs whose
hot code makes blocks or allocates and so runs interpreted, at the
interpreter's speed -- which,
with the JIT off, is 1.35% slower than `master`'s on the geometric mean,
a cost of the stage's additions to the run loop and the push that is
left open. The batch as first built ran Richards 2.6 times as long as
`master`; four causes found by profiling were fixed before the
measurement. No golden, `run-corpus` output or benchmark
outcome changed; eight goldens were added under `goldens/runtime/jit/`.

- `320cc4e3` -- the design and the plan.
- `a7e09fad` -- an uncached send, the reference lowering's, exits.
- `167010df`, `67ec2409` -- the depth count, its limit and the stack's
  end as machine words, the limit exact when a VM error's reserve ends.
- `e5042170` -- a machine-readable cell beside every cache entry.
- `d9c2d431`, `163c56f4` -- the native stack's room, installing while
  machine code runs, and the zone's map of bodies and returns.
- `69d29f57`, `9e61be47`, `2f923a90` -- compiled sends and returns, the
  exit that materializes, the callee writing its own header places.
- `0e52689a`, `02fe335e`, `d5f75a83` -- lexical and `super` sends, the
  register roles and the architecture scan, one decision for a send
  and its miss.
- `29c7e35d` -- the polymorphic and megamorphic stubs and the
  application id table.
- `83386841` -- the accessor, constant and leaf stubs and `SendMirror`.
- `1dd767ba` -- which bodies are entered.
- `67e1e9ac`, `7d707f7e`, `86cda47a`, `bfa935c4`, `c7d206bd` -- the
  measurement's fixes: bodies called only, the setter stub, the leaf
  stub's lookup, `Value`'s leaf-safe rows, the mirror method stub, the
  abandoned body, the miss path's stall and the interpreter's accessors.
- `c27ded5e` -- the tests under `release-checks` and every stress mode.
- `7f8ebdee` -- the leaf stub's slot path reads its own send's site,
  which it had not: Havlak -6.1% and Richards -2.1% afterwards.
- The documents' commit after them.

What the batch leaves open is in [the issues](issues/README.md): road step
8's fourth stage, closures, non-local return, allocation and the write
barrier in machine code, next, and what stage 3's measurement and reviews
left. The cost of an entry into machine code, which kept a body that
could not loop to compiled calls, the next milestone closed.

## The entry into machine code at its cost (2026-10-29)

An interpreter's send whose decided step is a compiled method's
activation on the send's own slots calls the body's machine code
through a call stub, as a compiled send calls it, and the callee's
`ret` delivers its value into the send's destination: no frame is
pushed or popped by the interpreter, the run loop goes on at the next
instruction, a refusal of the callee's prologue is the interpreter's
push, and an exit materializes the callee above its interpreted sender
from a walk the call seeds ([execution.md](design/execution.md), "The
entry at a send"). Every other entry crosses a bridge whose entry block
lasts from one entry to the next, its lasting words written only when
what they name changes ([memory.md](design/memory.md), "The memory
layer"). With both, every compiled body is entered at a send, a push and
a frame returned to, and `CALLED_ONLY` is gone; a body whose code exits
at once is still never installed. Measured with three builds a side
against `master` ([execution.md](design/execution.md), "What the entry
at a send moved"): the geometric mean over twenty-three sources -24.2%,
fifteen faster with their builds separated -- a recursion rooted in an
interpreted frame (`bench_recursion`, new) fourteen times as fast, List
-52.2%, Bounce -38.4%, Towers -36.1%, DeltaBlueTon80 -33.5%, Richards
-27.1%, Json -26.5%; `bench_block` 10.3% slower, a short block an
interpreted `value:` pushes paying the bridge, accepted with the user
until stage 4 makes a closure's activation a compiled call. The first
run of the measurement found Sieve 5.3% slower, the interpreter's push
of a method copying the decided step; the call is lent the step's parts
since, and Sieve is level. The measurement protocol was shortened: a
final measurement takes three builds a side over three rounds in one
sitting. No golden, `run-corpus` output or benchmark outcome changed;
two goldens were added under `goldens/runtime/jit/` and the
microbenchmark `bench_recursion`.

- `e2a2bcc6` -- the design and the plan.
- `391c8a34` -- the entry block prepared once, not at every entry.
- `5fc8d04b` -- an interpreter's send calls a compiled callee's machine
  code.
- `c6686955` -- every compiled body entered, `CALLED_ONLY` gone,
  `bench_recursion`.
- `fc06b350`, `370a5c74`, `cde3fc4b` -- the JIT tests' debug output
  removed, the shorter measurement protocol.
- `f9f77574` -- the interpreter's push of a method costs what it did.
- The documents' commit after them.

What the batch leaves open is in [the issues](issues/README.md): road step
8's fourth stage next, which also removes the block's cost at the
bridge, and a call refused at the depth bound that nothing counts.

## Closures, non-local return, allocation, the barrier and reclamation in machine code, road step 8's fourth stage (2026-11-01)

Road step 8's fourth stage ([execution.md](design/execution.md), "Stage
4: closures, non-local return, allocation and the barrier", "The code
zone"; [its plan](superpowers/plans/2026-10-30-0103-jit-closures.md)), in
four parts, each measured against the tree before it. **4a, allocation
and the barrier**: eden's bump cursor moved where machine code bumps it,
the write barrier inline with Cog's four early outs, `MakeVector`,
`MakeArray`, `LoadVector`, `StoreVector`, setters, `at:put:` and the
private and `super` accessors inline, the own-slot instructions with the
recorded guard's compare inline, and a factory send and every
initializer invocation compiled calls; the application id table's row
widened to four words, an instance header among them. **4b, closures**:
`MakeClosure` reifies its frame inline, a closure's activation is a
compiled call through the closure stubs and, from the interpreter, the
closure call stub, which find a block's machine code in a machine entry
table by code id; a `MakeClosure`'s code ids are read from a site of
data words beside its body's code; the outer locals and the futures run
in machine code, and a future is forced by `FutureImplementation`'s own
`resolve`, which takes a chain of futures over at constant depth. **4c,
non-local return**: the cut pops the compiled frames to the home and
resumes at the home's return address, leaving to the interpreter's one
unwinder every return it cannot carry exactly. And a frame reifies only
in its body's twin: every body compiles lean, and its `MakeClosure`
transfers the frame into a reifying copy the twin leaf compiles on
demand. **4d, everything that grows is reclaimed** (decided with the
user on 2026-10-30): the code zone is compacted when a compile finds no
room and a full collection frees the code of dead bodies, Cog's policy;
the exit budget decays at every scavenge and an abandoned body is revived
by the decay or by its interpreted entries, counted inline; a symbol a
program makes takes no number and dies with its object; every table
beside the object space has a growth limit that requests a full
collection, with no time-based watchdog; the site ranges slide at a full
collection; and the reservations beside the space give back what a peak
committed by a band and a damping, the Windows code zone in sections of
its own so that its commit charge goes back too. A ninth stress mode
compacts the code zone at the safepoints a schedule picks. Each measured
build lays the code zone out at a padding of its own, so that a
measurement samples the zone's placement.

Measured with three builds a side ([execution.md](design/execution.md),
"What allocation and the barrier in machine code moved", "What closures
in machine code moved", "What non-local return in machine code moved",
"What reclamation moved"): the geometric mean over twenty-three sources
54.6% faster than `master` -- `bench_block` -89.0%, `bench_while`
-86.6%, Permute -81.2%, Queens -79.9%, Towers -75.7%, Sieve -72.2%,
Bounce -69.0%, Richards -61.9%, Havlak -59.1%, DeltaBlueTon80 -58.3%,
DeltaBlue -54.4% -- and 5.7% faster than the stage's tree before the
reclamation; slower than `master`, `bench_megamorphic` +2.8%, which that
tree was already, and `bench_recursion` +0.7%, what the twin left of a
fallback closure's cost; slower than that tree, `bench_signal` +0.9%, the
inline count of an abandoned body's entries. The first final measurement
found `bench_signal` 29.5% and DeltaBlue 1.9% slower than that tree:
every interpreted push of an abandoned body called `jit::entered` out of
line, and the twins lengthened the search the leaves make for their
calling body by a code address; the count moved into the slot's state
and the lookup remembers its answers, which made DeltaBlue 12.6% faster
than that tree. No benchmark collects for a table, and simulated long
runs keep every table at its floor or limit. No golden, `run-corpus`
output or benchmark outcome changed; thirteen goldens were added under
`goldens/runtime/jit/` and two under `goldens/runtime/symbols/`, and one
golden's `.toml` says why it keeps live rows past a table's floor
(`reaches_a_table_limit`).

- `33ce7dea`, `0f10daf2`, `41879416`, `c62970aa` -- the design and the
  plan, and part 4d's design.
- `d30343d1`, `3932684f`, `2608953a`, `1539c848` -- eden's cursor, the
  barrier, the vectors and arrays, setters, indexing stores and the
  private and `super` accessors inline.
- `41152962`, `c13fac3e`, `6f43504a`, `8b80ee3a` -- own slots,
  instantiation and the initializers, the nested-class accessor's stub.
- `ac680b5e` -- what allocation and the barrier moved.
- `9917786d`, `de8c2a2e`, `a811dcf9`, `02d663e1` -- compiled frames of
  every kind materialized, `MakeClosure`, a closure's activation as a
  compiled call, every block a quick method activates.
- `166e0a3b`, `cc8de226`, `f3b35527`, `1467f27d` -- closure sites beside
  their body's code, a closure stub's block past the send's slots and
  its room check.
- `00e02d81`, `8e183af0` -- outer locals.
- `4ea52bda`, `eae35897`, `1e03d850`, `b509f203`, `5457677e` -- futures
  in machine code, forced by `resolve`, a chain taken over.
- `d2c4ad2f`, `82ecd54c`, `6675bf44`, `3b81969d`, `43592c5b`, `64041dd1`,
  `966b0184`, `01efb76a`, `ab10563d`, `a9cfda98`, `824d6b2a` -- the
  closures' measurement, its fixes and what closures in machine code
  moved.
- `174210ba`, `233d4db6`, `1c7d1d49`, `aed12e0c`, `2e7b3fa3`, `ba56c34d`
  -- the cut, and what non-local return moved.
- `99233b4f`, `96ed307d` -- the tables' growth limits.
- `4f619d3c`, `f88f2a0c`, `2e53f3ea`, `7a963e15`, `011b1a2d`, `5cb38168`
  -- the zone's compaction, the freeing of dead bodies' code, the
  exhaustion and its backoff.
- `457c9f90`, `678c9624`, `f1a4277b`, `e3875ccb` -- the decaying exit
  budget and the revival.
- `c1443d83`, `3feb971b`, `29a6b40c` -- program-made symbols.
- `6e95a700`, `53ded6c1`, `db075992` -- the site ranges' slide.
- `cd6fd3bd`, `eb5da758`, `88ed5353`, `b0870f21`, `926e7696`, `f8103d8e`
  -- committed memory given back, the Windows zone's sections, the
  growth leaf, a JIT that is off says so.
- `4f5abeb6`, `d758350e`, `e2ac4329`, `86c8004b` -- a frame reified only
  in its body's twin.
- `88ee95ba`, `6cdde04f`, `591e0698` -- each measured build's zone
  padding.
- `e93a70cf`, `5136aa26` -- the tests under `release-checks`.
- `c8cc5abe`, `5ba66627`, `5c081206` -- the final measurement's fixes:
  the inline count, the remembered lookup, the JIT switched off refusing
  an abandoned body.
- The documents' commit after them.

What the batch leaves open is in [the issues](issues/README.md): road step
8's fifth stage, on-stack replacement, the polls and the depth count's
measurement, next; a nested class's accessor on a private chain, which
costs CD 3% in churn; a symbol literal's leaf call, about a seventh of
DeltaBlue's run; and what stage 4's reviews and measurement left.

## A one-line method folded as Java's one-liners (2026-11-01)

A one-line method's two folds in the JetBrains plugin are laid out as
Java's: the first hides the spaces before the `(`, the `(` and the line
break after it, shown as ` ( `; the second the line break and the `)`,
shown as ` )`; a click on either bracket opens the method. The platform
refuses a fold that partly overlaps one already in the editor, so the
server's fold of a method body now starts at the same spaces, collapsed to
` (...)`, and contains both in either order (`editor-support.md`,
"One-line methods" and the table of fold ranges). With the setting off
there are no one-line folds, as in Java.

- `6ad256c9` -- the folds laid out as Java's.
- `9a3fbfef` -- the server's method fold containing them.

## Doc comments, the hover and doc tags (2026-11-01)

A block of two or more `///` lines is a doc comment. The JetBrains plugin
colours it as Java colours its doc comments -- the highlighting lexer merges
the block into one token, so the colour is there as a file opens -- and
renders it in place as Markdown through the platform's inline documentation,
its owner the server's document symbol on the line after it. The language
server answers `textDocument/hover` over a name the classifier places at a
declaration of the file: the signature in a `newspeak` fence, which the
platform shows as the definition, the doc comment and the class it is a
member of; a class's factory has a hover of its own.

A doc comment carries Java-style tags -- `@param`, `@answers`, `@signals`,
`@see`, `@factory` for a class's factory -- and an inline `{@summary}`, its
first sentence otherwise. One grammar, parsed in `ns_syntax::doc_comment`
and in the plugin's `NewspeakDocTags`; the hover and the rendered view show
the tags as the platform's section table, the server warns about an unknown
tag and a `@param` naming no parameter, and the structure view's tooltip
shows the summary. Every member of the shipped core library is documented
with the tags, which `core_library_documentation.rs` enforces
(`editor-support.md`, "Doc comments", "Hover"; `CLAUDE.md`, "Conventions").

A review found a likely defect in `Exception>>pass`, recorded in
[the issues](issues/README.md) with what else the batch left open.

- `e66416cc`, `729ad712` -- the doc-comment colour and the rendered view.
- `6121e44a` -- the hover.
- `1a4909e8` -- the plan.
- `d4489634`, `ba57dea3`, `19a5a62d`, `f27ea072`, `fa779f06` -- the tag
  grammar, the hover's sections and the factory's hover, the warnings, the
  plugin's sections and summary.
- `780cd2e8`, `4105d32a`, `ca7384cb` -- the documentation test.
- `53b10a7e` to `6fa13b2d` -- the core library documented module by module.
- `2123d4d8` to `d64480be`, `3577c782` -- the modules made consistent.
- `4f25fa1a`, `5c7bf9e2` -- the highlighting lexer.
- `b01bccd3`, `e1738e96` -- the documents.

## Identity and equality documented (2026-11-01)

`Object`'s `==`, `=`, `hash` and `identityHash` state the contract every
class keeps -- `=` an equivalence relation agreeing with `hash`, `==`
identity, the identity hash lazily drawn, 22 bits wide and kept across
collections, migrations and images -- and where `==` and `=` differ: for a
value (§3.1.1) identity is equality, so `'abc' == 'abc' copy`, `1 == 1.0`
and two equal instances of a value class are identical. `Value`, `Behavior`,
`Metaclass`, `Proxy`, the numbers, `String`, `Symbol`, the mirrors and the
collections say how each keeps the contract, every claim probed. A
forwarding `Proxy` breaks it from outside, recorded in
[the issues](issues/README.md).

- `60110493`, `8a32c017`, `23666d47`, `f98de7ab` -- the comments.
- `af1fc592`, `f0e6055c` -- the forwarding `Proxy` in the open work.

## Float's constants and the NaN decision written out (2026-11-01)

`Float nan`, `Float infinity` and `Float negativeInfinity` answer the three
values a program otherwise parses or divides for, on `Float`'s class side
alone, beyond Primordial Soup's API; there is no literal for them and no
subclass for the NaN. The decision that a NaN equals a NaN, confirmed with
the user, now records the options weighed against §3.1.1 and the prior art
([core-library.md](design/core-library.md), "A NaN equals a NaN").

- `6d13b6e1` -- the decision written out.
- `30c7b7fd` -- the constants and their golden.

## On-stack replacement, road step 8's fifth stage (2026-11-03)

Road step 8's fifth stage ([execution.md](design/execution.md), "When a
body is compiled", "Polls and the depth check", "Between the tiers",
"Safepoints and the depth limit"; [its
plan](superpowers/plans/2026-11-02-2051-jit-osr.md)). An interpreted
backward jump in a body with machine code switches its frame into the
code at the loop's head, in place, through the program-counter map a
frame returned to takes; a body without counts its back jumps, and the
40th compiles it, Cog's `MinBackwardJumpCountForCompile`, the counter the
body's, in its `JitSlot` (`jit::back_edge_ready`, out of line behind one
load and compare, and `jit::at_back_edge`). A frame that left its
machine code for a poll's safepoint, or that an interpreted backward
jump stopped at one, goes back into the code at the loop's head once the
safepoint is served (`vm::Leave::SafepointAtLoopHead`,
`vm::after_safepoint`). A safepoint request lowers the depth limit word
to 0, so a compiled push makes one compare for the depth and the request
alike. `--jit-statistics` prints the time spent compiling. The depth
count kept in `rbp` while machine code runs was built and measured: the
mean -0.9%, within the builds' spread, and `bench_megamorphic` +3.7%
beyond it, so it was reverted, and `r13` and `rbp` play no role.

Measured with three builds a side ([execution.md](design/execution.md),
"What on-stack replacement moved"): the geometric mean over twenty-three
sources 8.6% faster than `master`, over all twenty-seven 11.3% --
`bench_megamorphic` -85.1%, `bench_new` -38.3%, `bench_newarg` -31.0%,
`bench_new2` -30.9%, DeltaBlue -4.5%, Havlak -2.9%, each a loop that ran
interpreted to its frame's return at `master` -- with Queens +2.6%, its
builds separated, the code's placement by a sweep of four more zone
paddings. The baseline compiler takes 0.01% to 4.2% of a whole run. No
golden, `run-corpus` output or benchmark outcome changed.

- `0b3256a8`, `8cf5011d` -- the design and the plan, the depth register
  `rbp`.
- `99139abd` -- Linux x86-64 run under WSL, on demand.
- `1c5fe05c`, `bc892aea`, `79b2c7e3` -- on-stack replacement, the
  stretch ended only for a switch, the exhausted zone's test in a build
  without debug assertions.
- `9c7de155` -- the return into machine code after a poll's safepoint.
- `8ff58e22` -- one compare at a compiled push.
- `568acbe8`, `8fefc2bc` -- the compile time and `--jit-statistics`.
- `314d9a44` -- what on-stack replacement moved.
- `96069f0d`, `437f740d`, `d73361b7`, `00b27cff` -- the depth count in
  `rbp`, measured and reverted.
- `6350f671` -- every way back into machine code after a loop head's
  safepoint pinned.
- `bbb9bc51` -- Cog's backward jump count cited from one tree.
- The documents' commit after them.

What the batch leaves open is in [the issues](issues/README.md): a caller
compiled by on-stack replacement that its abandoned callee abandons too; and whether the
baseline compiler joins road step 9's compiler thread.

## No register cache in the baseline, measured (2026-11-03)

Road step 8's planned sixth stage, a register cache in the baseline
([execution.md](design/execution.md), "The register cache", "What a
register cache would move"), was measured before it was built. A
throwaway counter in the interpreter found that a cache would serve 27%
to 75% of the frame loads, and a fused compare-and-branch would apply
at most 0.08 times per instruction run. Two timed variants of
`load_frame_register` showed what loads cost: doubling every load moved
the geometric mean +1.8%, and adding a store-to-load forwarding to every
load +2.4%. A cache would therefore move it by about 1%, inside the noise.
Decided with the user: the baseline keeps reading and writing the
slots, as V8's Sparkplug does, and register allocation, with the fused
comparison, goes to road step 9, which made the AArch64 encoder the
baseline's last stage. Neither measurement was committed; no code changed
but two comments.

- The documents' commit.

## The AArch64 encoder, road step 8's sixth stage (2026-11-04)

Road step 8 is complete ([its plan](superpowers/plans/2026-11-03-2047-jit-aarch64.md);
[execution.md](design/execution.md), "The foundation and the one
extension point", "The native stack carries the return addresses",
"Fixed registers and the calling convention", "Tests", "Stages"). The
baseline JIT is compiled for AArch64 on Linux and Apple's platforms
(`cfg(ns_jit)`, `crates/ns-runtime/build.rs`); Windows on ARM stays
interpreted. `ns-assembler` gained a second encoder, `Aarch64`, every
encoding checked against `yaxpeax-arm`, a dev-dependency only, and
every constant citing its support.arm.com page; it keeps `x16` and
`x17` as its scratch registers, never uses `x18`, leaves `x30` to the
call convention, and lays a conditional branch out as one `b.cond`,
a body whose branch reaches farther staying interpreted. Decided with
the user on 2026-11-03: a compiled frame's return address lies in a
16-byte slot on `sp`, as V8's and HotSpot's do, rather than on a second
stack pointer, as Cog's; three operations of the call convention carry
it -- `enter_called` at every address a call reaches, `jump_into_called`
for a stub's tail jump into one, and `call_unentered` for a call into a
body's middle, the entry at a push -- which encode on x64 as nothing,
`jmp` and `call`. The macro assembler assembles through one `Encoding`
the `Abi` chooses (`Windows64`, `SystemV`, `Aapcs64`), its stack slot
from the encoder, and `Roles::of_abi(Abi::Aapcs64)` maps every role one to
one from x64's; the native stack an entry needs is about 1.68 MB on
AArch64. Every stub and every golden body is assembled for AAPCS64 on
every host, and the tests that run machine code take the host's roles.

Two gate groups run in Docker at the end of a batch, never at a commit:
`linux`, the suite, clippy, the doctests and the benchmark programs
for `x86_64-unknown-linux-gnu`, and `aarch64`, the suite cross-compiled
for `aarch64-unknown-linux-gnu` and run through the image's own
`qemu-aarch64` as the target's runner, about 8.5 minutes, which needs
QEMU 8.1 or newer; the image, pinned, is the repository's,
`xtask/docker/Dockerfile`. `release-checks` lints `ns-runtime`
for `aarch64-pc-windows-msvc`, the build without a JIT, and for
`aarch64-apple-darwin`, Apple's JIT. Both groups passed, 4,603 tests
each, and `linux` the 139 benchmark programs. x64's machine code is byte for byte what it was, an FNV hash of
every stub and of every body compiled over the benchmarks, the corpus
and the goldens identical before and after, so x64 was not measured
again; AArch64 is unmeasured, since QEMU times nothing. No golden,
`run-corpus` output or benchmark outcome changed.

- `0be1f8ec` -- the plan.
- `1f6d6fd6` -- the call convention's operations and the encoder's
  stack slot and instruction alignment.
- `f735e4f0`, `d5bd58b0` -- the AArch64 encoder.
- `b6b6484d` -- the stack model and the encoder from the ABI.
- `96cfd024` -- a call into a body's middle saves its own return
  address.
- `46f9a907` -- the AAPCS64 roles, the JIT switched on for AArch64 Linux
  and Apple.
- `67bdd971` -- the machine-code tests on every architecture with an
  encoder.
- `ec3d330d`, `b865a7ce` -- the tests that assumed x64's stub sizes and
  its empty call prologue.
- `58a7707e` -- the gate groups `linux` and `aarch64`.
- The documents' commit after them.

What the batch leaves open is in [the issues](issues/README.md): AArch64's
speed, unmeasured; Windows on ARM's JIT; the paths no gate runs; and
road step 9, the optimizing JIT, next.

## The optimizing JIT designed, road step 9 (2026-11-05)

Designed with the user on 2026-11-04 and 2026-11-05 in fourteen
decisions, and written first, its first stage built the next day
(below): [execution.md](design/execution.md), "The optimizing
JIT". One optimizing tier above the baseline, an SSA control-flow graph
in Maglev's shape built in one pass over the register bytecode, its
nodes emitting through the repository's own
macro assembler, a linear scan that writes the deoptimization metadata
as it allocates. The compiler runs on a thread of its own from a
snapshot the mutator builds -- Strongtalk's `RScope` tree, no handle --
and its code is installed at a safepoint once the epochs of the
applications it rests on are checked; the baseline compiler stays
synchronous. A budget per body, weighted by bytecode as V8's, triggers
it; Strongtalk's walk up the stack picks the body to compile, a block
going to its home; on-stack replacement enters optimized code at the
loop's head of the frame that runs the loop. The feedback is the caches'
entries, sticky bits written on slow paths, and counts at polymorphic
and megamorphic sites only, gathered in windows by a counting stub the
cell switches off. Code is customized per receiver application, guards
trap by default, and Strongtalk's and HotSpot's measures together rule
out deoptimization loops. Inlining is planned on the snapshot by
estimated frequency, with a set always inlined and a bonus for a block
created in the same compile. Numbers live as Int64 and Float64, the
61-bit range checked only where a value is tagged again. A frame object
in a new state stands for an activation the optimizer inlined; partial
escape analysis removes allocations; an install invalidates the code of
the applications it rebuilds. Four stress modes, verifiers after every
pass and differential number tests check it, and it is built in ten
stages. Grounded in Strongtalk, HotSpot, V8, Cog's Sista and SOMns. Only
Markdown changed.

What it leaves open is in [the issues](issues/README.md), its first stage
built below.

## The optimizing tier's foundation, road step 9's first stage (2026-11-06)

A second kind of machine code per body, compiled without speculation
([execution.md](design/execution.md), "The optimizing tier's
foundation"). Every body has a budget, a row per code id in a
reservation of its own (`heap/optimization_budgets.rs`), which its
baseline code spends at its prologue and at each back jump through a
data word of each copy's, pointed at the row once the code is installed
and afresh after every full collection, which carries what was left of
it over; a cache fill after a miss raises it, so a compile waits for its
feedback. A budget that runs out calls a leaf that records the request,
and the run loop's next safepoint snapshots the body -- its
instructions, its facts, the leftover analysis's tainted registers and
which float-fed sites to send alone, no handle -- and compiles it
synchronously in `jit/optimizing/`: an SSA graph built in one pass, a
loop's head leaving a register its frame word where every way in brings
it so; liveness and a linear scan that keeps values in
`Roles::allocatable` between interrupt points and writes every value
back into its frame word before each, leaving no store out; metadata per
interrupt point, verified against the allocation in debug builds; and
the code through the macro assembler, every frame node by the
baseline's own template. It is installed beside the baseline code,
entered at a push and through compiled calls and the closure stubs,
while a frame returned to, switched at a back edge or resumed after a
safepoint goes on in the baseline code; optimized code that keeps
exiting is abandoned alone, its body's budget backed off, and the code
zone frees, slides and judges it with its baseline body. Two stress
modes, `NS_NEXT_STRESS_OPTIMIZE_EARLY` and `NS_NEXT_STRESS_FORCE_DEOPTS`, join
the `stress` group, and ten goldens under `goldens/runtime/optimizer/` run plain
and under `OPTIMIZE_EARLY`. Measured against `master` at `55b4124c`: -1.45% on
the geometric mean of the twenty-seven sources, `bench_new`, `bench_new2` and
`bench_newarg` 10% to 13% faster, DeltaBlue 6.6%, Havlak 4.3%, Mandelbrot and
NBody about 3%, the integer loops within about 1.7%, as the register cache's
forecast said; Json and RichardsTon80 pay the synchronous compile inside their
timed runs, and `bench_recursion` is +0.9%, its depth count's chain, accepted
for this stage (decided with the user on 2026-11-05). The caches' feedback
is read as layout only, an `IntegerBinary` whose fallback site saw only
`Float`s sent alone (decided with the user on 2026-11-05).

Every end-of-batch group passed: `images` (1,030 tests), `caches` (515),
`benchmarks` (139), `release-checks` (4,584, and both lints), `codegen`,
`stress` -- the suite under each of the eleven modes and without the
JIT, 4,739 tests each, and `run-corpus` "ran 6, failed 0, skipped 205"
plain and under each mode -- `linux` (4,738 tests, the 139 benchmark
programs) and `aarch64` (4,738 tests under QEMU). The `stress` group's first run
found six of the optimizer's tests assuming what another mode takes
away -- the narrow encoding under `WIDEN_INSTRUCTIONS`, the caches' feedback
under `CLEAR_CACHES`, long optimized activations under the modes that hold the
safepoint request, optimized code run under `COMPACT_CODE`, whose compaction
frees a callee's optimized code before the next call enters it -- which
`81a89f73` fixes in the tests. `88b08743` makes every other compaction of
`COMPACT_CODE` keep and slide every body that has optimized code, so that a
callee's optimized code is moved and then run under the mode (6,667 forced exits
where there were none). `a242539c` counts a push refused for a pending safepoint
request against no caller, since it says nothing of the caller's code: a caller
of callees optimized one after another paid one exit per request and could be
abandoned, which also kept a long caller's optimized code from running under
`COMPACT_CODE`; the optimizer's counters over the twenty-seven sources,
abandonments included, are unchanged by it.

- `da57af42` -- the plan.
- `78ac2fb0`, `0f116c43` -- the snapshot and `BodyFacts`.
- `490773dd`, `8b830181` -- the budget per body and its word per copy.
- `22d8727c`, `17f652d8` -- the SSA graph and its builder.
- `5770b82c`, `f8948658` -- liveness, linear scan and the metadata.
- `9c4f751c` -- emitting optimized code through the baseline's
  templates.
- `14237505`, `a23b12bc` -- the install at a safepoint and the entries.
- `75b40e58`, `916fe284` -- exits, abandonment and the code zone.
- `7359f755`, `19f249da`, `338d4015` -- the stress modes `OPTIMIZE_EARLY` and
  `FORCE_DEOPTS`.
- `77f53489` -- the optimizer's goldens.
- `12e2b753`, `22bef704`, `8cc6f266`, `e7cc386c`, `0e58dd4f`,
  `55b4124c`, `2ab6feea`, `5b2769a5`, `d00e233a`, `c51b836c`,
  `ae11c70d`, `2744cae8`, `7bdaaa90` -- the measurement, the float-fed
  sends, the loop head's rule, the budgets chosen, the leaf's frame
  lookup, and the fixes its reviews found.
- `81a89f73` -- the optimizer's tests under the other stress modes.
- `d033161e`, `88b08743` -- `COMPACT_CODE`'s sparing of optimized code, first
  tried as a list of the code installed at a safepoint (`d033161e`, replaced),
  then alternated: every other compaction slides optimized code instead of
  freeing it (`88b08743`).
- `a242539c` -- a push refused for a pending safepoint request counts
  against no caller.
- The documents' commit after them.

What the batch leaves open is in [the issues](issues/README.md): the
fallback-merge phis, the back-off the decay can hold at twice the
budget,
`bench_recursion`'s depth-count chain, DeltaBlueTon80's mispredicting
stubs, the budget a compaction forgets, the reviews' smaller items, and
road step 9's second stage, speculation, next.

## Speculation, road step 9's second stage (2026-11-07)

Optimized code that speculates ([execution.md](design/execution.md),
"Speculation"). A method body's optimized code is a copy per key, the
receiver's application and the application the body is entered at --
two, so that a mixin applied twice in one chain runs a copy per level
-- requested by the frame whose spend ran the body's one budget out and
installed beside its baseline code and its other copies; a block's,
an initializer's, a factory's and a clause's body keeps one copy
(decided with the user on 2026-11-06). A receiver-guarded cell, a
polymorphic entry and a global row name the copy for their guard at
their target's level, the push looks the key up, and a `super` or
private lexical send, whose guard says nothing of the receiver, enters
the body's dispatching entry, a shared stub over eight rows per body in a
reservation of its own (`heap/optimized_copies.rs`; decided with the
user on 2026-11-06), which an interpreted send into a body with one to
eight copies enters too. A copy reads its own slots at the fixed field
its entered application's slot base gives, with no guard, since its
entry verified the receiver and any forward ends its frame's optimized
code, and the decoder now holds every instance of a program class to
its layout. The caches keep an executed and a trapped bit per site; a
site neither set is a guard -- an integer fast path with no fallback, a
conditional with no third way, a send never executed -- whose failure
writes the frame back and exits to run the instruction again, a trap,
counted against its copy and never an exit budget. A second trap at a
site or the fifth trap makes the copy not entrant, and an abandonment
retires it alike (decided with the user on 2026-11-06): its version is
raised, the next copy waits four times longer, the version past the
third compiles without traps, and one more failure refuses the pair for
good, the budget kept armed for the body's other pairs. An install
frees the copies of the applications it rebuilds, the bulk forward
every copy, and a full collection the rows of the ids it reclaims, all
at once, since each runs after an exit or at a safepoint.
`NS_NEXT_STRESS_DISCARD_OPTIMIZED` frees every body's copies every tenth
interrupt point, backing off per body, and joins the `stress` group,
twelve modes now; eight goldens under `goldens/runtime/optimizer/` pin
a speculation's failure. Measured against `master` at `5741eb70`, every
process held to the performance cores: -3.17% on the geometric mean of
the twenty-seven sources, each of the branch's builds below each of
`master`'s, `bench_recursion`'s `fib:` 24.4% faster, Bounce, Queens,
Richards, RichardsTon80, Json, Havlak and five microbenchmarks 1.7% to
8.1% faster with their builds apart, and none slower; the limits, 5
traps and 3 versions, measured and kept ("What speculation moved").

Every end-of-batch group passed: `images` (1,046 tests), `caches` (523),
`benchmarks` (139), `release-checks` (4,682, and both lints), `codegen`,
`stress` -- the suite under each of the twelve modes and without the
JIT, 4,849 tests each, and `run-corpus` "ran 6, failed 0, skipped 205"
plain and under each mode -- `linux` (4,848 tests, the 139 benchmark
programs) and `aarch64` (4,848 tests under QEMU). The first runs found
three tests of this batch wrong in a gate's configuration, none in the
runtime, which `96d8722e` fixes: one turned on the stress mode `COMPACT_CODE`,
which only a debug build has, in the release-checks build; one's
`cfg(ns_jit)` inside `for_each_lowering!` left an import unused on a
target without a JIT; and one held a run to no refused body, where under
`NS_NEXT_NO_JIT=1` the bootstrap refuses the bodies it enters.

- `aa0c0f21`, `db1c5091` -- the stage's three questions, decided with
  the user, and the plan, with the key and the dispatching entry.
- `9954d2ca` -- the executed and trapped bits.
- `21897850` -- copies per receiver and entered application.
- `1828c1e0`, `f2efa72c` -- the dispatching entry and its rows' pages.
- `254a045e`, `265155b7` -- own slots at fixed offsets, and the
  decoder's check they rest on.
- `41a5c4fa` -- guards and traps.
- `adee1774`, `ea54cc96` -- versions, the refusal for good and the
  budget it leaves armed for the other pairs.
- `5036514a`, `22304b4b` -- the invalidation and its stress mode.
- `168f4403`, `729b4eac`, `fbc56be0`, `32b15383` -- what the stress
  modes' pairs found: the allocation's verification cubic in a body's
  size, a refused call to a callee not compiled yet counted against its
  caller, the deopt countdown's rotation locked in step with a long
  activation, and the exemption narrowed to a callee the zone has room
  for.
- `f3e5ede3` -- the speculation's goldens.
- `72fc2b73`, `700c0bc1` -- the measurement, and the interpreted send
  through the dispatching entry it led to, past the rows by the lookup.
- `96d8722e` -- the speculation's tests in every gate's configuration.
- The documents' commits after them.
- `02cf3745`, `e7a29fe8` -- what the whole branch's review found: a
  dropped pending request re-arms its body's budget, and a block of
  dispatching rows is vacated when its lean body is freed and when a
  collection frees its body's code id, which the stricter verification
  of the rows found under `OPTIMIZE_EARLY`, `FORCE_DEOPTS` and
  `DISCARD_OPTIMIZED`. The end-of-batch groups passed again after them:
  `release-checks` 4,685 tests, `linux` and `aarch64` 4,851 each, every stress
  mode.

What the stage leaves open is in [the issues](issues/README.md): what the second stage left: the table from dispatch id to application and
the budget leaf's program counter, for stages 3 and 6; a copy past the
dispatching rows; the inlined loop condition's non-Boolean exit; the
budget and the trapped bit shared by a body's keys; the linear search
of keys; and the stress modes' pairs, which no gate runs. Road step 9's
third stage, inlining, is next.

## Inlining, road step 9's third stage (2026-11-09)

Optimized code that inlines ([execution.md](design/execution.md),
"Inlining"). Before a copy's graph is built, a tree of snapshots of the
body and its callees is taken, each callee's receiver read through a
new table from dispatch id back to application, and a plan made over
it: candidates by estimated frequency -- loop depth times the callee's
spent budget share -- under Strongtalk's cost model and limits, the
block limit raised to 140 by measurement. A cached send is a type-case
of up to four inlined callees in the cache's order, each customized to
its receiver's application, whose fall-through traps where the site
never trapped and every cached type has an arm and sends otherwise;
accessors, quick methods, a lazy getter, `==`, `class`, the
`SmallInteger` operations and an `Array`'s or a `ByteArray`'s indexed
access are nodes. Every inlined scope lies in the physical frame where
the interpreter would push its activation, its receiver and current
class header bindings written back like registers, so that at every
interrupt point every scope's words are the interpreter's and the exit
writes each scope's header in place (decided with the user on
2026-11-07). A block is compiled with its home, and eliminated where
nothing lets it escape -- the ways the feedback says never ran being
traps -- and an exit that finds it live makes one closure, its home
married in place (decided with the user on 2026-11-07); a callee whose
scope would create a block that escapes is sent until stage 4. The
budget's run-out exits, and the run loop walks up the stack for the
recompilee, Strongtalk's `findTopInlinableFrame`, from a block up to
its home only where the home is called often. A frame that left its
optimized code at a poll goes back into it there after the safepoint,
unless the safepoint freed or reinstalled its copy, reified a scope or
rebuilt the stack (decided with the user on 2026-11-07). A copy records
the applications, code ids and feedback bases it relied on, and an
install, a reclaim or a slide that changes one frees it at once.
Fifteen goldens under `goldens/runtime/optimizer/` pin the stage's
paths. Measured against `master`, three pinned builds a side, every
process held to the performance cores: -34.0% on the geometric mean of
the twenty-seven sources, `bench_send` and `bench_loop` 84% faster,
Queens 76%, List 69%, Richards 31%, DeltaBlue 20%; and the elimination
of the `do:` blocks with the walk's rule for homes -6.1% and -6.3% more
in two sittings, Permute 70% and Storage 20% faster ("What inlining
moved").

Every end-of-batch group passed without a code change -- the first
`linux` run found Docker Desktop stopped, and passed once it was
started: `images` (1,078
tests), `caches` (539), `benchmarks` (139), `release-checks` (4,854,
and both lints), `codegen`, `stress` -- the suite under each of the
twelve modes and without the JIT, 5,056 tests each, and `run-corpus`
"ran 6, failed 0, skipped 205" plain and under each mode -- `linux`
(5,055 tests, the 139 benchmark programs) and `aarch64` (5,055
tests under QEMU).

- `df18d61c` -- the plan, with the four decisions of 2026-11-07.
- `3339dced`, `9cc1d241`, `2aaae38c` -- the snapshot tree, the table
  from dispatch id to application, and the plan.
- `5cb90490`, `9eb5c307` -- inlined method scopes, their returns and
  type-cases in the graph.
- `737b796d`, `79f0b7f3`, `83d6ab40`, `72d57f9a` -- the scopes in
  optimized code, and the exit that writes them.
- `1e75d90a`, `e319c8ee`, `189942ce` -- the copies' dependencies.
- `c9a56157`, `6e907933` -- the callees always inlined.
- `bf04ac33`, `213c31e8`, `688ff8f4` -- blocks with their home and
  their elimination.
- `8cc634a2`, `4d9d7904`, `159b3861`, `49965ead` -- the recompilee
  walk.
- `e88b080f`, `57787806`, `ed706272`, `670cc1cc` -- the way back in at
  a poll, and a freed copy that keeps nothing it inlined.
- `9b166bd3` to `71f65b83` -- the goldens, the statistics, the
  measurement and what it found: a scope that would create a block
  sent, the leaves' lookups, the current class computed only before a
  frame node, a leaf's frame written as before inlining.
- `9bc9b2ec` to `1f897d1e` -- a block handed to an Array's `do:`
  eliminated, its failure way a trap, and the walk's rule for homes.
- The documents' commits after them.

What the stage leaves open is in [the issues](issues/README.md): what the third stage's measurement left, what the third stage's callees always inlined leave, an optimized caller is never recompiled to inline a callee that became hot later and A poll whose entry cannot restore a value keeps the full exit. `Float` in machine code came
next, then road step 9's fourth stage, inlined frame objects.

## `Float` in machine code (2026-11-09)

`Float` operations computed in machine code
([execution.md](design/execution.md), "Floats in machine code"),
decided with the user on 2026-11-09 in six decisions. `jit/floats.rs`
writes each operation once against the macro assembler's new float
idioms -- a `SmallFloat64` decoded and encoded by Spur's rotation, a
result outside its range boxed inline in eden -- and the baseline's row
stubs and optimized code's nodes both emit it: `Float`'s `+ - * /`,
`< > <= >= =`, `sqrt`, `negated`, `abs`, `isNaN`, `isFinite`,
`isInfinite`, `floor`, `ceiling`, `truncated`, `rounded` and
`asInteger`, and a `SmallInteger` receiver's mixed rows with a `Float`
argument, `asFloat` and `Number`'s `/`. Every one answers bit for bit
what its row's leaf answers, a `SmallInteger` compared exactly with a
`Float` by Cog's sequence, or declines to the leaf before it wrote
anything. In baseline code a float row's method is reached through a
row stub of its own, Cog's compiled primitive; in optimized code a
type-case arm on a `Float` is a tagged `Node::FloatOperation`, and an
`Integer` arm whose row also takes a `Float` an `IntegerBinary` that
tries its mixed operation out of line. `ns-assembler` gained the
double-precision operations, their x64 forms through SSE4.1 and their
AArch64 forms, each checked against `iced-x86` and `yaxpeax-arm`. Every
x86_64 target is built for x86-64-v2, and `ns-next` and
`ns-next-analyzer` ask CPUID first in `main` and refuse a processor
without it (`ns_tooling::processor`). The shortest float text breaks a
tie between two shortest digit strings to the even digit, as Primordial
Soup's printer does (`900719925474099.25` prints as
`900719925474099.2`). Six goldens under `goldens/library/number/float/`
pin signed zeros, the edges of the `SmallFloat64` range, the roundings,
the predicates and a `SmallInteger` meeting a `Float` at 2^53 and 2^59.
Measured against `master`, three pinned builds a side, both built for
x86-64-v2: -10.1% on the geometric mean of the twenty-three sources,
Mandelbrot 75%, NBody 72% and CD 16% faster, their act-leaf calls down
by 98% to 99.6%, and no program slower with its builds apart ("What
floats in machine code moved").

The end-of-batch groups passed once two build defects they found were
fixed: `release-checks` found a test of an eden-full box calling a
debug-only hook, and `ns-runtime` not compiling without a JIT, its
optimizing tier naming the float classification from the JIT-only
`jit/floats.rs`, which moved into `jit/float_operations.rs`, compiled on
every target; `aarch64` found the CPUID decoder dead code off x86_64.
`commit` (5,118 tests), `images` (1,090), `caches` (545), `benchmarks`
(139), `codegen`, `release-checks` (4,914, and both lints), `stress` --
the suite under each of the twelve modes and without the JIT, 5,118
tests each, and `run-corpus` "ran 6, failed 0, skipped 205" plain and
under each mode -- `linux` (5,117 tests, the 139 benchmark programs) and
`aarch64` (5,114 tests under QEMU).

- `a8288df1` -- the plan, with the six decisions of 2026-11-09.
- `06d6a1bc`, `c5285195` -- the x86-64-v2 build flags and the start
  check through CPUID.
- `1a9f0037`, `2b8e961d` -- the floating-point operations in
  `ns-assembler`, the rounding directions named as IEEE 754 names them.
- `500b7364` -- the macro assembler's float idioms and `jit/floats.rs`.
- `0472d4e6`, `b8d93953`, `ca43fb54` -- `Float`'s binary operations
  through row stubs, the float text's tie to even, and a zone test sized
  past the stubs.
- `bddc89d2`, `5759740b` -- the unary and rounding operations, and the
  mixed `SmallInteger` and `Float` rows.
- `92c172d2` -- `Float` operations as nodes in optimized code.
- The documents' commits after them.
- `7ed47642`, `5f3ff578` -- the float classification compiled without
  a JIT, a debug-only test gated, and the CPUID decoder only on x86_64.

What it leaves open is in [the issues](issues/README.md): templates for `Integer`'s bit operations, whether x86-64-v2 pays on the Rust side, the float row stubs could share their tail, what `Float` in machine code left and A NaN's payload after arithmetic on two NaNs. Road step
9's fourth stage, inlined frame objects, is next.

## Python counterparts of the Are We Fast Yet benchmarks, and ns-next against Java and CPython (2026-11-10)

[execution.md](design/execution.md), "The Are We Fast Yet benchmarks",
"The Python counterparts", "Against Java and CPython";
`THIRD-PARTY-NOTICES.md`, "Are We Fast Yet".

Decided with the user on 2026-11-09. Every program of
`benchmarks/are-we-fast-yet/newspeak/` has a Python counterpart under
`benchmarks/are-we-fast-yet/python/`, so ns-next's scores can be put
beside CPython's under the protocol the Java counterparts follow.
Thirteen benchmarks, the harness and the `som` collections are Are We
Fast Yet's own Python versions, adapted as the Java ones were -- one
`bench` at the port's size raising the port's `Error` text, names
written out -- and `richards.py`, whose upstream header carries a
CC BY-NC-SA note, is written after `Richards.ns` and its Java
counterpart; `richardston80.py` and `deltablueton80.py` are translated
from the `.ns` ports. The Newspeak benchmarks moved into
`benchmarks/are-we-fast-yet/newspeak/`, beside `java/` and `python/`.

An audit of the three ports, program by program, found where they did
different work, and they were aligned: the Newspeak ports carry the SOM
class library, `Som.ns`, adapted from Are We Fast Yet's SOMns `Core.ns`
and method by method from the Java and Python `som` libraries, and no
benchmark uses the platform's collections, as no Java or Python one
uses its language's; Sieve and Queens fill their arrays in a loop in
every port; the Python `Set` answers `has_some` and `get_one`, without
which Havlak kept every duplicate; the Python Json parses an exponent,
and the Java Json reads its characters, as the other ports do; the
Python DeltaBlue divides with `//` and sorts with a comparator object;
the Python Havlak walks successors with an index loop. The `benchmarks`
gate holds every Python program to its line of
`benchmarks/are-we-fast-yet/newspeak.toml` (`python::<Name>`), its timed
score to the harness's shape, and its harness's flags and test hook as
it holds Java's, running `python -E -S -B`; the gate image has
`python3`, named `python`, for the `linux` group.

Then the three were measured, as the baseline future optimization is
measured against: one pinned release build of ns-next, Corretto 27 and
CPython 3.15.2, `--timed --warm-up 2000 --measure 3000`, three rounds
rotated, on the eight performance cores. ns-next is 19.7× behind Java
and 2.2× ahead of CPython on the geometric mean; CD is slower on ns-next
than on CPython (0.4 against 1.1 runs a second), and Richards (1.2×),
DeltaBlue (1.4×) and Storage (1.5×) barely ahead of it, where Permute
(9.2×), Queens (6.6×) and List (5.0×) are well ahead ("Against Java and
CPython"). No golden's outcome changed.

The end-of-batch groups passed on the final tree: `commit` (5,120
tests, the corpus "parsed 211, failed 0"), `images` (1,090), `caches`
(545), `benchmarks` and `linux` (on `c1661ffc`, the last commit that
changed more than Markdown), `release-checks` (4,916, and both lints),
`codegen`, `stress` -- the suite under each of the twelve modes and
without the JIT, 5,120 tests each, and `run-corpus` "ran 6, failed 0,
skipped 205" plain and under each mode -- and `aarch64` (5,116 tests
under QEMU).

- `ffcea507`, `dbd6b465` -- upstream's Python versions copied unchanged,
  and the bytecode caches ignored.
- `5d37bdd1` -- the Python Richards, RichardsTon80 and DeltaBlueTon80.
- `00296a2d`, `c0ddf6f1`, `d1bf3609` -- the harness protocol, names
  written out and CDx's notice, and the Python `Set`'s answers.
- `181cab65` -- the Newspeak benchmarks moved into `newspeak/`.
- `d8c195f3`, `0b3ed9e9`, `7b20b00a` -- the alignment: the Python Json
  and DeltaBlue, the Java Json, the fills in a loop, the SOM class
  library in the Newspeak ports, and its review's findings.
- `c1661ffc` -- the Python programs in the `benchmarks` gate and the
  gate image.
- This commit -- the measurement and the documents.

What it leaves open is in [the issues](issues/README.md): CD runs slower on ns-next than on CPython, the send- and object-heavy programs are barely ahead of CPython and a comparison in containers.

## The debugger designed, and its first stage: the debugging API at the safepoint (2026-11-11)

[debugger.md](design/debugger.md), "The debugging API at the safepoint",
"The decisions"; [execution.md](design/execution.md), "The machine
words", "Polls and the depth check".

The debugger was designed with the user on 2026-11-10 in nine
decisions, each after the specification, the prior art and the
repository's invariants: one debugging API in Rust with the DAP agent in
`ns-cli` and `ActivationMirror` as its clients, breakpoints patched into
the body in place, stepping by one-shot breakpoints and the safepoint,
statement starts as stop locations with every send recorded, the
metadata compiled again on demand and verified, DAP over a localhost
socket, pause arming the poll words from the agent's thread, an
expression evaluated as a block in the stop's scope, and a stop waiting
at the run loop's safepoint; the mechanisms they imply were checked
against the code in three reviews, and fifteen smaller questions are
left open, each to be decided before the stage that needs it. The order
of building it is six stages.

The first stage is built. `Interpreter::attach_debugger` hands out a
`DebugRemote` that may move to another thread: its `pause` stops the
program at its next safepoint wherever it runs -- interpreted, in a
loop of baseline machine code, in compiled recursion, at a poll of
optimized code -- and its `send` queues a command the next safepoint
serves while the program runs. The heap's machine words became
`AtomicU64`s behind an `Arc`, every hot access `Relaxed`, the plain
instruction the `Cell`s compiled to, so the interpreter's poll and
machine code's are unchanged (the codegen gate's count of `vm::run`
unchanged by the atomics, and at 9,283 instructions and 46 wide loads
with the debugger's service). The request word became a set of bits -- the VM's
request, the stress hold, the debugger's pause and commands -- each set
by a `fetch_or` and cleared by a `fetch_and`, so that no writer erases
another's; every bit but the hold's lowers `DepthLimit` to 0, and
`Heap::synchronize_depth_limit` fences its store of the limit against
the agent's two writes, so that a pause is never lost to a racing write
of the limit. One arming lock per interpreter, shared by every remote it
hands out, keeps the VM's clearing of a debugger bit from falling
between the agent's two writes, and says which attachment is current,
so that a detached or replaced remote arms nothing.

The safepoint serves the debugger first: the commands queued while the
program runs, the bit cleared before the queue is drained, and then a
pause, whose stop makes a frame its optimized code's poll left go on in
baseline code (`jit::deoptimize_stopped_at_poll`, now in every JIT
build), sends `Stopped` and blocks on the command channel. A stop
answers the run's frames, innermost first, each with its kind, its
program counter, its body's span and its receiver; a frame's receiver,
arguments and the registers below its first scratch register that the
leftover analysis does not find tainted; and an instance's fields and
an `Array`'s elements, paged, every value held as a `Root` for the stop
and named by an id no later stop reuses. `Continue` goes on;
`Terminate`, at a stop or while running, ends the run through the one
unwinder, its `ensure:` blocks run, the host's send answering "the
debugger terminated the program"; a dropped remote detaches the
debugger and lets the program finish. The stress mode `PAUSE_DEBUGGER`
(`NS_NEXT_STRESS_PAUSE_DEBUGGER`) stops every program at the safepoints its
schedule picks and reads its whole stack, every frame's variables and
every value one level deep, so that the stress gate shows reading a
stopped stack never changes an outcome nor reads a dead register.
`crates/ns-runtime/tests/debugger.rs` holds the API to its
behaviour, the machine-code pauses to the machine code they name. No
golden's outcome changed.

Measured against `master`, three pinned builds a side, every process
held to the performance cores: -0.61% on the geometric mean of the
twenty-three sources, the two sides' builds interleaving, no program
separated slower in the main sitting ("What stage 1 moved").

The commit gates passed on every commit (`commit`, and `codegen` where
the hot path's files changed), and every end-of-batch group passed:
`images`, `caches`, `benchmarks`, `release-checks`, `codegen`, `stress`
-- the suite under each of the thirteen modes and without the JIT --
`linux` and `aarch64`.

- `19bde711` -- the debugger's design, decided.
- `09e3c11a` -- the plan
  (`docs/superpowers/plans/2026-11-10-2318-debugger-stage-1.md`).
- `d0a088a7` -- the machine words as atomics shared through an `Arc`.
- `9aa66b0b` -- the safepoint request as a set of bits, the debugger's
  among them, and the fenced synchronization of the depth limit.
- `94485175`, `8ab9526f` -- pause, continue and terminate at the
  safepoint, and one arming lock per interpreter.
- `8dc1eefc` -- the stack and values of a stopped run.
- `16becaac`, `d7b60fab` -- a pause stops machine code, an optimized
  poll included, and the tests assert the machine code they name.
- `8e8904c8`, `2c287ab0` -- the stress mode `PAUSE_DEBUGGER`, named wherever the
  stress modes are listed.
- `94ab9112` -- the documents.
- `c9c5e4be`, `73b1a46b`, `2d84293f` -- the final review's fixes: the
  stack trace reaches the senders a suspension left in their frame
  objects, a re-attach clears the replaced debugger's bits, and the
  commands still queued before a run starts and once it ended are
  dropped, their bit cleared before the queue is drained.
- `e7468229` -- what stage 1 moved.
- This commit -- the batch's open work and the documents checked for a
  fresh session.

What it leaves open is in [the issues](issues/README.md): the debugger (stage 2, the metadata, next, and what stage 1's reviews left), a model test of the poll words' ordering and what stage 1 of the debugger moved, unmeasured; the final review raised one more open question, an
answer to the commands queued while no run executes
([debugger.md](design/debugger.md), "Open questions").

## The debugger's stage 2: the metadata (2026-11-12)

[debugger.md](design/debugger.md), "Compiling the metadata again",
"Reading the stack at a stop", decisions 10 to 15;
[compiler.md](design/compiler.md), "Safepoints and call-site identity";
[frontend.md](design/frontend.md), "AST".

Stage 2's questions were decided with the user on 2026-11-12 in six
decisions: a block's frame shows its whole lexical chain, a body is
found by its declaration and equal by its code with every span in its
module's current text, a factory's frame takes its metadata from the
class header, a frame shows named variables only, the metadata is
checked on three levels, and a send's selector has spans in the syntax
tree.

A `MessageSend` keeps the span of each selector token
(`selector_spans`). Both lowerers take an optional collector and record,
for each body they finish, its statement starts -- an inlined block's,
an initializer's, a slot's and a prologue entry's included -- its sends
with their call site and the spans of their receiver and selector, and
its named variables, each placed in a register of its frame, of an
enclosing frame `hops` captured frames out, or in an indirection
vector's slot; a block's variable it did not capture is read from the
nearest frame of its chain that was handed it. Without a collector each
lowering emits exactly the code it emitted before, so no golden, no
shipped-code fingerprint and no image changed.

The debugger finds a frame's body by its declaration and the version of
the mixin it runs, compiles that declaration's level again from its
module's current text through `Mutator::mixin_level` -- registering
nothing and running nothing, a shipped module from the boot's own
resolution -- under the interpreter's lowering and then the other, and
pairs each running body with the body compiled again, keeping its
tables only when the two compile alike (`bytecode::compiles_alike`), a
block's only when its family's root does. A factory's frame takes its
parameters and its place from the class header. The cache holds each
body weakly, keeps a body that pairs with none as having none, and is
cleared at every install. A stopped frame now shows its name, its
module, the statement and, below the top, the send it stands at, and
its named variables over its whole lexical chain -- a variable whose
activation returned without keeping its registers as not available,
which the frame object's married word, `true` for a divorce that kept
them, tells apart from `nil`; a frame without metadata -- an image
without source, a superseded body its edit changed -- keeps its name and
shows its registers by number.

The oracle, `Interpreter::check_debug_metadata`, compiles every body of
every loaded declaration again, requires it alike and holds its tables
to their invariants, read through the cache as a stop reads them: over
every golden under each lowering from source in the default suite
(`crates/ns-cli/tests/debug_metadata.rs`), over every golden's artifact
through `build` and `load` in the `images` profile, and over the shipped
modules once. It found no defect. The stress mode `PAUSE_DEBUGGER` reads every
frame's name, location and named variables at real stops. Nothing on the
hot path changed, so the stage was not measured ("What stage 2
moved").

The whole-branch review found two defects, both fixed before the merge:
a frame running a superseded body was never paired, since an install
points every class object at the current version, so its version is now
found among the superseded ones that hold the frame's body; and a body
past a limit could take the tables of a block it dropped, whose address
a later body reused, so such a body now forgets its blocks' tables.

The commit gates passed on every commit (`commit`, and `codegen` and
`images` where their files changed), and every end-of-batch group passed
on the final tree: `images`, `caches`, `benchmarks`, `release-checks`,
`codegen`, `stress` -- the suite under each of the thirteen modes and
without the JIT -- `linux` and `aarch64`.

- `83efa17d` -- the plan
  (`docs/superpowers/plans/2026-11-12-0030-debugger-stage-2.md`) and
  the selector spans in the design.
- `a501ff4b` -- a message keeps its selector tokens' spans.
- `8617a832`, `56535ff4` -- the optimized lowering collects a body's
  metadata, and a block's variable is read from the nearest frame handed
  it.
- `12442c48` -- the reference lowering collects it.
- `f7432e43` -- a declaration's level compiled again, paired and cached.
- `68d2504c`, `f441f38f` -- a stopped frame's name, place and named
  variables, and a vector variable read before its vector is made.
- `02fb094d` -- the oracle over every golden, from source and from an
  image, and over the shipped modules.
- `06ba42a4`, `42b09431` -- the documents.
- `e500e731`, `5fdaa3af`, `2cd19983`, `3d641734` -- the whole-branch
  review's fixes: a superseded body paired against the version it runs,
  a body past a limit drops its blocks' tables, a block two deep, a
  decoded creator and a floor under the oracle.

What it leaves open is in [the issues](issues/README.md): the debugger (what stage 2's reviews left) and a valid method whose body is one long chain of messages aborts `ns-next run`, which the debugger's
compilation of an image's text now reaches too.

## The debugger's stage 3: breakpoints and stepping (2026-11-13)

[debugger.md](design/debugger.md), decisions 2, 3, 16 and 17, "Where the
original lives" to "Step into's held request", "Exceptions", "Method
breakpoints", "The return value of the last call", "The stress mode
`PATCH_STATEMENTS`", "The stress mode `STEP_DEBUGGER`", "What stage 3 moved";
[execution.md](design/execution.md), "The optimizing tier's
foundation", "Inlining".

Stage 3's two open questions were decided with the user on 2026-11-12:
the shipped modules' code is filtered from steps, and program classes
can be, a stop a step would make in a filtered frame going on as a step
into (decision 16); and a step out of a frame that does not return to
its caller's return point stops at the next place the program reaches
(decision 17).

A body's slots are `Cell`s, written only by `CompiledCode::patch_all`
and `restore_all`, the original kept beside them, which the decoded view answers
to every reader but the run loop's fetch. The run loop's `Breakpoint`
arm shares the out-of-line arm of the simultaneous slot clauses, asks
`interpreter::breakpoint::reached` whether to stop, and either leaves
its stretch for the safepoint, where the debugger stops, or runs the
original through its ordinary arm. A line breakpoint, sent as a
module's name and an offset into its text, resolves through stage 2's
metadata to its statement's slots in every body of the module, an
inlined block's fallback closure included, pending until the module is
built and set again on the bodies an install replaces. A patch frees the
body's machine code and every optimized copy that inlined it; the
baseline lowers a patched slot as an exit, the optimizing tier neither
optimizes nor inlines a patched body, and a method's fast path is off
while a breakpoint stands in its body.

Step over, into and out patch one-shot breakpoints for the stepping frame
-- its statement starts and those of the blocks lowered inline in it,
and its caller's return point -- and a step into holds a request bit
until the next push; the step reports the value of the last call. A
step whose frame an unwind pops, or whose frame returns otherwise than
to its caller's send, goes on as a step into from the frame the program
goes on in, reported by the unwinder and the run loop's cold arms, and
the handler search reports the handler it found. No step lands in a
filtered frame. Run to cursor stops once at a position resolved as a
line breakpoint is; a method breakpoint stops at its method's entry and
before each of its returns, and reports an exit an unwind makes where
the program goes on; exception breakpoints, decided by two mirror rows
of the kernel's handler search -- a leaf, and the exit that reads the
handler it found -- stop an uncaught exception before its
`defaultAction` runs and a caught one before its handler runs, filtered
by class, and an uncaught `halt`, which goes on resumed with nil. The
stress mode `PATCH_STATEMENTS` patches every statement start of every running
body with a breakpoint that never stops, and the stress mode `STEP_DEBUGGER`
takes bursts of steps from the stops its schedule picks, reading the stack at
every one; both hold every golden's outcome. Compiling a program changed
nothing: no golden, no `run-corpus` outcome and no program's image. The
handler search's edits of `Kernel.ns` changed the shipped source's
fingerprint and with it `tests/fixtures/golden-image.bin`.

Measured against its base on `master` with no debugger attached, the
geometric mean over the twenty-three sources is +0.36%, nothing
separated, the `Cell` slots, the shared arm and the fast path's `Cell`
costing nothing measurable; `bench_signal.ns`, which unwinds fifty
frames for each caught exception, is +0.3% at forty iterations, not
separated, since the unwinder asks once per unwind whether the debugger
follows it rather than testing at every frame it pops, which measured
+2.3%, separated, and the report of a caught exception rides on the
read of its handler ("What stage 3 moved").

The commit gates passed on every commit (`commit`, and `codegen`
and `images` where their files changed), and every end-of-batch group
passed on the final tree, `960d13cc` (after it only Markdown changed):
`images`, `caches`, `benchmarks`, `release-checks`, `codegen`, `stress`
-- the suite under each of the fifteen modes and without the JIT,
1,642 s, and `run-corpus` under each -- `linux` and `aarch64`, whose
suite took 688 s.

- `61710386` -- the plan
  (`docs/superpowers/plans/2026-11-12-2359-debugger-stage-3.md`).
- `39dc9ae9` -- a body's slots can be patched, the original kept beside
  them.
- `862920c0` -- line breakpoints stop the interpreter at statement
  starts.
- `612478df` -- a breakpoint frees machine code and switches off a fast
  path.
- `bdf04f48`, `dd8ff490` -- step over, into and out by one-shot
  breakpoints.
- `8a1e97ce` -- a step whose frame leaves otherwise stops at the next
  place the program reaches.
- `253dca96` -- steps skip the shipped modules and filtered classes.
- `da7b3246`, `1409ac77`, `bd952d2e` -- run to cursor and method
  breakpoints.
- `4a943d84`, `f7e32e69`, `0dcad7f6` -- exception breakpoints, `halt`
  and the caught handler, the leaves run in machine code.
- `a48d918f`, `5bfa6ea7`, `0b5ffe09` -- the stress mode `PATCH_STATEMENTS`.
- `78f2198d`, `e66bbb12`, `e6938279`, `384b8837` -- the stress mode
  `STEP_DEBUGGER`.
- `e26c3b85` -- a pause that lands between a loop's turns under a stress
  mode paused again in its test.
- `9a122267` -- the unwinder tests once per unwind whether the debugger
  follows it, and a catch is reported through the read of its handler.
- `7de8799a`, `4b8feed3`, `139aaf1a`, `60df9e7f`, `fef883fd`,
  `9cd3515e` -- the final review's fixes: a test waits for the run's
  end, a step from an exception's stop starts in the frame the stop
  shows first, a breakpoint's stop is decided again after the commands
  served before it, a method breakpoint is set in every built module of
  its name, the dead `activationHandlerBlock:ifFail:` row removed, and a
  body's originals kept sorted.
- `960d13cc` -- a caught exception's stop shows and steps in the
  handler block it stands in.

What it leaves open is in [the issues](issues/README.md): the debugger (what stage 3's reviews left and "Create Method").

## The debugger's stage 4: the DAP agent and the plugin's debugger (2026-11-14)

[debugger.md](design/debugger.md), decisions 1, 4 and 6, "Commands while
the program runs", "A breakpoint names a source position", "Hit counts
and temporary breakpoints", "Launching, the start and the end", "The
JetBrains plugin", "What stage 4 moved";
[editor-support.md](design/editor-support.md), "Breakable lines", "Plugin
testing and gates".

Stage 4's questions were decided with the user on 2026-11-14: the agent
opens its connection in either direction, `--debug` listening behind a
token and `--debug-connect` connecting to a client that listens, which
is how the plugin starts its programs; `ns-next load` takes both; the
breakable places come from the analyzer before any session runs; a
program is ended by DAP's two steps, `terminate` and then
`disconnect` with `terminateDebuggee`, the plugin's second Stop killing
the process; every command dropped between runs is answered by
`Refused`, a `terminate` between two host runs recorded by the host; and
hit counts are counted by the VM.

The VM's side grew what the agent needs. The remote splits into a
`DebugControl`, `Clone`, `Send` and `Sync`, which pauses and queues
commands, and a `DebugEvents`, which hears the VM on a thread of its own;
a module's current text is answered by revision (`Command::ModuleText`),
so that the agent reads a text again only after an install or a build;
a line or method breakpoint takes a hit condition, counted in the cold
decision of `interpreter/breakpoint.rs` and remembered for a reach whose
stop is not made, so that no reach counts twice; a pause asked between
runs stops the run's first activation at its first statement, which is
how `stopOnEntry` stops in `main:args:`; and
`Interpreter::breakable_statements` compiles a module's every level
without loading it and answers the statements a line breakpoint can
stand at, as `SetBreakpoints` resolves them under the optimized
lowering. `ns-memory` draws the token from the operating system's random
source (`random.rs`), and `ns-tooling`'s `lines.rs` counts lines and
UTF-16 columns for the language server and the agent alike.

The agent (`crates/ns-cli/src/debug/`) is one thread that every input
reaches on one channel, so that it alone decides what the client is sent
and in which order, and it writes through a writer thread of each
connection's, so that a client that stops reading never blocks it: the
framing bounded before it reads, to 64 KiB until a peer attached and
64 MiB after; the token compared in constant time and a deadline of
10 s for an unattached connection's whole exchange, kept by the agent's
loop; each message's whole write bounded, by that deadline before the
attach and by 30 s after, the writer's queue by 1,024 messages and its
last words as a session ends by one 30 s deadline, a write past its
bound or a full queue ending the session as a disconnect does; the
session from `initialize` to
`exited` and `terminated`, a stop's stack, scopes, paged variables and
sources -- a program module by its file's path while its text is the
file's, every other module by a stable `sourceReference` -- line
breakpoints with block variants and hit conditions under ids the client
keeps, function and exception breakpoints, steps by line or by
statement, run to cursor (`nsNext/runToPosition`), pause, terminate and
disconnect; every replacement of a breakpoint set that reached the agent
served before it reports a stop, so that a stop names no breakpoint the
client replaced; every request answered after the program ended too,
for at most 2 s past `terminated`; a client's path naming a module's
file when both resolve to one canonical path, on Windows without the
verbatim prefix; and a listening agent resets the VM for the next
client. The
language server answers `newspeak/breakableLines` from a worker thread
of 64 MiB that bootstraps one interpreter, and answers `null` for a
module nesting more than 20,000 sends until the compiler walks chains
link by link. The plugin speaks DAP through a client of its own on the
platform's Gson, debugs a Newspeak run configuration through an
`XDebugProcess` that acts only on a connection whose `process` event
names the process it started -- its PID and the one-time secret the
runner handed it in `NS_NEXT_DEBUG_SECRET` -- names the exception an
exception's stop is for, and sets line breakpoints on the server's
breakable lines with their block variants and pass counts, method
breakpoints by name and exception breakpoints by filter and class. Its
tests that start a binary run as Gradle tasks of their own --
`lexerComparisonTest`, `dapSessionTest`, `debugProcessTest` and
`breakpointTypesTest` -- each rerun only when what it runs can change.

Compiling a program changed nothing: no golden, no `run-corpus` outcome
and no image. Measured on one binary with and without an attached
debugger that configures nothing beyond the defaults, the geometric mean
over the sixteen Are We Fast Yet programs is +0.04%, every program
within -0.44% and +0.65%, nothing separated from noise; the clone of
the exception breakpoints' settings at every reported exception does
not show over 200,000 caught signals, and the connection and handshake
cost 17 to 32 ms a process ("What stage 4 moved"); the tree measured
was `8df8c161`, before the agent's writes moved to the writer thread.

The commit gates passed on every commit (`commit`, and `memory`,
`analyzer` and `codegen` where their files changed). The end-of-batch
gates passed on the final tree, `80ac0b4f`: `images`, `caches`,
`benchmarks`, `release-checks`, `codegen`, `stress` -- the suite under
the fifteen stress modes and with `NS_NEXT_NO_JIT=1`, 3,235 tests each
(WIDEN_INSTRUCTIONS 5,009), and `run-corpus` "ran 6, failed 0, skipped 205"
plain and under each mode -- `linux`, `aarch64`, whose suite took 385.7 s, and
`plugin-verification`. The final review of the whole branch found
nothing Critical; its findings were fixed in the last wave of fixes
below and reviewed again, but for two it deferred to the open work.

- `e0bf63cb`, `2250a144` -- stage 4's questions decided and the plan
  (`docs/superpowers/plans/2026-11-14-1235-debugger-stage-4.md`).
- `f9ccab59`, `d4246f31`, `99d09c70` -- every command dropped between
  runs is answered.
- `feab9679` -- the offset and line conversion moves into `ns-tooling`.
- `f26b4dac`, `f47c889b`, `8071cb77` -- hit conditions counted by the VM,
  no reach counted twice.
- `fa2ca40d`, `417003c7`, `280b239e` -- the plugin's tests rerun only
  when their outcome can change, and the shipped code is written only
  when stale.
- `7a432fc9`, `8788762f` -- a module's current text by revision.
- `f18f051b` -- the remote's two halves.
- `86b0e967` -- a module's breakable statements without running it.
- `828545e9` -- the operating system's random source.
- `9d60ad85`, `6b3ce71e`, `5381624d`, `c3d7c6a5` -- `--debug` and
  `--debug-connect`, the session, a pause between runs stopping
  `main:args:` at its first statement, and the attach deadline.
- `083f1547`, `a6aee906` -- a stop's stack, variables and sources.
- `66738ab2`, `137f049d` -- breakpoints and steps.
- `4e0a19ce`, `6198508f` -- `newspeak/breakableLines` and the chain
  guard.
- `32e4d5b5`, `54800d13`, `3308c813` -- the plugin's DAP client and its
  debug process.
- `81a86624`, `8df8c161` -- the plugin's line, method and exception
  breakpoints.
- `9e8003c6` -- the stage's deferred polish.
- `88992171`, `89e24b43` -- the documents brought to the stage.
- `09a71913`, `bf4b34e9`, `11657fd2`, `c453a623` -- the deadline, the
  breakable lines' and the racing tests hold on a loaded machine and on
  every platform.
- `4a35ce3a`, `c138ee32` -- a peer or client that never reads cannot
  hold off the attach deadline nor wedge the agent: the writer thread,
  its bounded writes and queue.
- `8432a12a` -- every request answered, the program's end included.
- `f27da12e` -- a stop names no breakpoint the client has replaced.
- `07bba2ba` -- the agent bounds what a peer and a client hold: frames
  bounded before the attach, the attach deadline kept by the agent's
  loop, each message's whole write bounded, the linger a deadline from
  `terminated`, canonical path comparison, and the launcher's secret
  returned in the `process` event.
- `ad3c4544` -- the plugin trusts only its own process, by its PID and
  a one-time secret, and names the exception at its stop.
- `d74f7f81` -- the open work the final review deferred.
- `b8ee0138`, `80ac0b4f` -- the writer's last words within one deadline,
  and Windows' verbatim and UNC prefixes in the path comparison.

What it leaves open is in [the issues](issues/README.md): the debugger (what stage 4's reviews left).

## The debugger in the IDE: four reported bugs fixed (2026-11-15)

[debugger.md](design/debugger.md), decisions 12 and 17, "Values the IDE
holds", "Step over in recursion and blocks";
[editor-support.md](design/editor-support.md), "The project file and
running projects".

The user debugged programs from the JetBrains plugin after stage 4 and
reported four bugs, each fixed on the branch `feature/debugger-ide-fixes`
with its test reproduced first.

- **Debug from the play button.** The play button's menu, beside a
  module's `main:args:` and beside `main` and each script of a
  `newspeak.json`, offered Run and Benchmark only; it holds Run, Debug
  and Benchmark, Debug starting the configuration Run starts with the
  Debug executor (`NewspeakRunAction`).
- **An instance's fields named by their slots.** A stop showed every
  field as `field N`, and the platform's lazy slots as `nil`. A field is
  named from its class's application by the layout walk the install
  copies fields by (`MixinApplication::checked_field_layout`, through
  `lay_out_fields`): a slot by its
  name, a nested class's hidden slot by the class's name, a shadowed
  slot with its declaring mixin added -- `x (Base)`, numbered where one
  chain applies a mixin more than once, `x (M 2)`, and by its
  declaration's path from its module root where two different mixins of
  one name collide, `x (Outer.Base)`, from the root's own name where
  those are alike too, and by its place in the chain where even that is,
  so that no two labels are alike -- and a lazy slot or nested class
  not computed yet shown as `<not computed yet>`, not `nil`
  (`VariableValue::NotComputed`). A layout naming a mixin the heap holds
  no id for names the fields by number rather than ending the program
  (`MixinApplication::checked_field_layout`).
- **A step out of a block leaves the send that took it** (decided with
  the user on 2026-11-14, decision 17). Stepped into a `whileTrue:`'s
  body, a step out ran the program to its end, since an inlined block
  has no frame. A step out taken in a block a send took -- inlined or a
  real closure, `do:`'s, `on:do:`'s, `ensure:`'s, passed as a literal, a
  variable or an expression, whatever the send delivers it to, a proxy's
  `doesNotUnderstand:` included -- leaves that whole send and stops where
  a step over of it would, under both lowerings, the metadata recording
  each send that takes a block and where its blocks lie; a stop after a
  body's last statement stands at that statement.
- **A step passes over the factory on its way out and goes on in the
  next host run.** A step over from a root's last slot initializer
  stopped nowhere, the run ending under it. A step its host run's end
  leaves in progress goes on in the program's next run, stopping at its
  first statement (`stepping::run_ended`, `carry_into`); a step leaving
  an initializer passes over the factory, known by its frame's kind,
  with or without metadata, to its caller, so that every level's
  initializer is stepped in the order §6.1 and §6.2 run them (decision
  12) -- a step into an instantiation stops in the factory, at its
  header's pattern; a pause asked between runs reports the method exits
  the carried step would have.

Every commit ran `cargo xtask gates commit` (and `codegen` where its
files changed); at `72ad757e` every end-of-batch gate passed -- the
suite under every stress mode, `images`, `caches`, `benchmarks`,
`release-checks`, `codegen`, `linux`, `aarch64` -- and so did
`plugin-verification`. A whole-branch review found no Critical defect;
its findings are fixed (`4d4452c7` to `72ad757e`).

- `b65215bc` -- decision 17's step out of a block, decided.
- `a2d2bb38` -- Debug at the play button.
- `d412d7a2`, `d897d61a` -- fields named by their slots, through the
  install's walk of the layout.
- `bcd1b572`, `eec5ea88`, `85af5c58` -- a step out of a block leaves the
  send that took it, however the block was passed, and stops where a
  step over of it would.
- `44b109c6`, `9ea5440f` -- a step goes on in the program's next run and
  passes over the factory on its way out, stepping every initializer.
- `eea44062` -- the factory known by its frame's kind: an empty body is
  stepped into again.
- `6e5e59a0` -- shadowed fields of two same-named mixins named by their
  paths, and no panic from a debugger query.
- `4d4452c7` -- the whole-branch review's findings: a step out decided by
  the creator's own send, a proxy's `doesNotUnderstand:` included; a
  stop at a body's tail standing at its last statement; carried exits
  reported by a pause between runs; no two field labels alike; `STEP_DEBUGGER`'s
  density restored.
- `af8eb2f6`, `575410f2`, `72ad757e` -- a step out decided by the values
  the send delivered: the callee's parameters, a delivery's `Message`.

What it leaves open is in [the issues](issues/README.md): the debugger (the time a step took, planned in no stage), and three tools planned: a
profiler, a view of what a method compiles to and a developer tool like
V8's `d8` ("Planned: editor support and the analyzer"); the play button's Debug through the
platform's own launcher is untested ("Missing tests").

## The debugger: header stops and the core library in the IDE (2026-11-15)

[debugger.md](design/debugger.md), decision 12, "The JetBrains plugin";
[core-library.md](design/core-library.md), "The shipped sources as
files"; [editor-support.md](design/editor-support.md), "The core
library", "Breakable lines".

Decided with the user on 2026-11-15, on the branch
`feature/debugger-header-stops`, after the IDE fixes above: the Java
constructor pattern for instantiation, and the core library shown from
the binary
(`docs/superpowers/plans/2026-11-15-1326-debugger-header-stops.md`).

- **A step into an instantiation stops in the factory**, placed at the
  class header's factory pattern, its variables the factory's parameters
  as the sender passed them; a step over or into there goes on to the
  first statement of the class's own initializer, and a step out stops
  after the `new`. A pause asked before an instantiation stops there too
  (`stepping::rewound_into_factory`, `stop_at_factory_entry`).
- **A step into a superclass clause or a `<:` clause's message stops at
  the header of the class it enters**, at its factory pattern or name,
  every level in the order the program runs them; `Object`'s and `Top`'s
  initializers never stop, whatever the filters say
  (`stepping::enters_at_header`, `passed_by_every_step`). Nothing of it
  is on the instantiation's path: the decisions are the held step's, at
  the safepoint.
- **`ns-next shipped-sources`** writes the sources the binary embeds, in
  `core-library/`'s layout, and answers their fingerprint.
- **The analyzer takes a document with a shipped module's exact text as
  that shipped module**: its breakable lines are those of the boot's own
  compile (`Interpreter::shipped_breakable_statements`), and no user text
  is ever resolved with the kernel's capability.
- **The plugin's library "Newspeak Core Library"**, taken from the
  `ns-next` it runs, keyed by fingerprint, read-only, in a Newspeak
  project only; a fingerprint directory unused for 30 days is deleted,
  and the line breakpoints of an old library's files move to the same
  file in the new one.

Every commit ran `cargo xtask gates commit` (`analyzer` for the
analyzer's). The end-of-batch gates and `plugin-verification` passed at
`8e1de532`: every stress suite, `run-corpus` "ran 6, failed 0, skipped
205" plain and under each mode, `linux`, `aarch64` (457 s) and the
plugin's verification (238 s). The stress suites now share the machine's
cores, two test threads each on 24 (`8e1de532`): at 18 each, tests that
wait on a process they start failed in a different mode at each run.

- `f99c0354`, `306c7fd6` -- the factory's frame stopped in by a step
  into and by a pause.
- `d979bfbf`, `37c270ef`, `44f4979b` -- the header stops, the step from
  one stepping in its frame once it is filtered, and its frame named only
  while its one-shot waits.
- `ca8691da` -- the header stops through the debug adapter.
- `be54d7f8` -- `ns-next shipped-sources`.
- `6e89a847` -- the analyzer treats a shipped module's text as shipped.
- `0bc1aded`, `5f1f1a96` -- the shipped modules as a library in the IDE,
  only in Newspeak projects, its look awaited by a session.
- `3daad172` -- the branch review's fixes: a line step stops in a block's
  next activation, which the step's stop now tells the agent of
  (`Event::Stopped`'s `elsewhere`).
- `b8c1030a` -- a continue, a terminate and a hit count at the rewound
  factory stop.
- `3cf35eca` -- only the shown library directory's files are named to the
  agent.
- `28432347` -- a program module named like a shipped one never takes its
  breakpoints: every module of the debugging API a `ModuleName`, and a
  shipped module named by its file's path in the core library the client
  hands over at `attach`.
- `8cfba350` -- a line step stops in a fallback block's next activation.
- `610ab3e4`, `63058747` -- the step's origin noted only for a step taken
  on top, a line step placed by the first frame a stop shows, and a typed
  class name reaching the program's and the shipped module alike.
- `ce5cc172` -- the stress run's waits outlast a stalled process.
- `8e1de532` -- the stress suites share the machine's cores.

What it leaves open is in [the issues](issues/README.md): known defects and gaps (the library's flag never reset, its breakable lines needing the analyzer and `ns-next` to be one build) and missing tests (the library under `runIde`).

## The debugger: the returned value named by its call, and the step filters per project (2026-11-15)

[debugger.md](design/debugger.md), "The return value of the last call",
"The agent's sources", "The JetBrains plugin";
[editor-support.md](design/editor-support.md), "Plugin testing and
gates".

On the branch `feature/debugger-return-value-name`, after the header
stops above.

- **A step's returned value is named by the send that answered it**, in
  the frame it answered into, so that a step over's value and a step
  out's are named alike, by the expression on the line the step stopped
  at: `Event::Stopped`'s `ReturnedValue { call, value }`, the DAP
  agent's one variable of "Return value" named by `call`. The metadata's
  `SendEntry` records the call's span (`call`), from the receiver -- or
  the selector, where the receiver is implicit or a cascade's -- to the
  last argument, whether a cascade's receiver is named in parentheses
  (`parenthesize_receiver`), and whether the send is a setter
  assignment's (`setter`). The text is sliced from the text the metadata
  was compiled from, which the metadata cache keeps beside it, one text
  per module shared by its levels, and clears at every install
  (`Cache::metadata_with_text`, `Cache::module_text`); a body without
  metadata -- an image built with `--strip-source` -- and a call the
  source spells as no send are named by the instruction (`Call::name`:
  the selector, `super` before a super send's, a mirror selector, or
  `future`, `initializer`, `superclass initializer`, `mixin
  initializer`).
- **What a name leaves out**: a setter assignment's send records
  nothing, its answer the receiver -- a step over the assignment, and a
  step out of a setter method or of a block such an assignment handed
  its method, which keeps the value before; a cascade's later message is
  named by its receiver and itself; comments are blanked; the name is
  put on one line and a call longer than 60 characters keeps its start
  and its end around ` … `.
- **`nsNext/setStepFilters` takes `entries`**, each `{ source,
  classPath }`, the module named by its file as a breakpoint's is and
  the class path from the root down; the typed `classes` form is
  removed, and a request still naming it is refused by an error that
  names the new form. An entry of a file of no module of the program is
  left out silently; a malformed path or a class the module does not
  declare (`Sources::declares_class`) is left out and said in an
  `output` event, once for as long as the client sends the same, and the
  others apply.
- **The plugin**: the core library's node shows its modules and
  `platform/` directly, not the fingerprint's directory
  (`coreLibrarySourceRoots`); a frame's equality object, its body, module
  and depth, keeps the variables expanded across a step; "Step Into
  Kernel and Platform Code" is an application-wide switch on the Stepping
  page and a toggle in the debug tab's ⋮ | Debugger Settings; the
  classes not to step into are the project's, on a page of their own,
  "Newspeak Step Filters", chosen from a tree of the project's and the
  core library's files, a file's classes asked of the language server
  only as its node expands, for at most 15 seconds, with a speed search,
  and sent by their files' paths at the configuration and at every
  change.

Every commit ran `cargo xtask gates commit`. The end-of-batch gates --
now without the Docker groups `linux` and `aarch64`, which run on demand
(`595760cf`) -- and `plugin-verification` passed at `595760cf`: every
stress suite (780 s), `run-corpus` "ran 6, failed 0, skipped 205" plain
and under each mode, and the plugin's verification (245 s).

- `3c75b21a` -- the returned value named by its call.
- `8ca48bc7` -- the core library's node shows its modules and
  `platform/` directly.
- `e2c6ed38` -- expanded variables stay expanded across a step.
- `894df293` -- the setting to step into the kernel's and the platform's
  code.
- `50291d2e` -- the name skips setters, cascades' receivers spelled
  apart and comments, sliced from its own module's text.
- `27ad9be3` -- the step filters' classes chosen per project and sent by
  their files.
- `c8d75115` -- the branch review's fixes in the runtime and the
  agent: a step out into a setter assignment records nothing, the
  instruction's names tested, one text per module in the metadata cache,
  the step filters' silence for other programs' files and their
  refusal of `classes`.
- `b45ba285` -- the branch review's fixes in the plugin: the chooser
  asks a file's classes as it expands, bounded and cancellable, with a
  speed search; a damaged entry counts as gone; the page for real
  projects only.

What it leaves open is in [the issues](issues/README.md): missing tests (the step filters as the IDE draws them, the core library's node under `runIde`); the variables view's restore across a step is among the
plugin's paths into the platform without a test
([editor-support.md](design/editor-support.md), "Plugin testing and
gates").

## Rust 1.100.0 and edition 2024 (2026-11-16)

The pinned toolchain goes from 1.98.0 to 1.100.0 (`rust-toolchain.toml`,
the workspace's `rust-version`, the Docker image), and the workspace from
edition 2021 to 2024 with resolver 3. No program's outcome changed. The
plan is `docs/superpowers/plans/2026-11-16-0025-toolchain-and-edition.md`,
with a survey of what 1.99, 1.100 and the edition allow, what was taken
up, and why the rest was not (the never type, the `Allocator` API,
`extern "custom"`, `become`, which is still experimental).

- **Clippy 1.100** holds function names to `min_ident_chars` too. The
  workspace's two-letter constructors and predicates are named for what
  they take (`Roles::of_abi`, `Holder::same_frame`,
  `LineBreakpoint::at_offset`, `LineEnding::first_in`, ...), and `u8` is
  allowed beside `u16` to `u64`. The `codegen` budgets hold unchanged
  under LLVM 23.
- **The migration**: `cargo fix --edition` on the host and, for the
  library crates, on the Linux, Apple and Windows-on-ARM targets. The 39
  tail-expression drop-order warnings all name drops that only release
  memory, so 2024's order stands. `expr_2021` and one `if let` rescoping
  were undone. The brand's `compile_fail` doctests still fail for the
  reasons they name.
- **The formatting** in style edition 2024 is one commit of its own,
  listed in `.git-blame-ignore-revs`.
- **Let chains**: every `if` nested in an `if let` with nothing else in
  it became one chain.
- **The new APIs**: `trim_prefix`/`trim_suffix`,
  `String::from_utf8_lossy_owned`, `bool::toggle`, `LocalKey::update`
  and `Cell::update`, `DropGuard`, `Vec::from_fn`; `iced-x86` is one
  workspace dependency.
- **The `memory` gate** lints `ns-memory` for Windows on ARM too. Its
  tests' code-zone measurements, which only x64 Windows runs, are
  compiled only there.
- **The measurement** against `master`: -0.21% on the geometric mean,
  nothing slower, Richards 2.9% faster ([execution.md](design/execution.md),
  "What Rust 1.100.0 moved"). It first showed Json 3.4% slower. LLVM 23
  made the leaf dispatcher `builtins::execute` save all ten callee-saved
  XMM registers, so an `Array`'s `copyFrom:to:` is no longer inlined
  into it, and the value equality walk makes its set of assumed pairs
  only when it needs one.

Every commit ran `cargo xtask gates commit` and the groups its files
name. The end-of-batch gates passed at `09078e70`: every stress suite
(769 s), `run-corpus` "ran 6, failed 0, skipped 205" plain and under
each mode. The Docker groups `linux` and `aarch64` passed there too:
5,280 tests on x86_64 Linux and 5,280 under QEMU on AArch64. The first
`aarch64` run had found the one `extern` block that only AArch64 Linux
compiles (`0e237515`).

## The debugger's stage 5: evaluation, writing frames and the MCP server (2026-11-17)

[debugger.md](design/debugger.md), decisions 1, 6 and 8, "Evaluation",
"Writing a frame", "Assigning a captured variable", "Evaluation never
reaches the VM mirror", "Hit counts and temporary breakpoints",
"Restart frame and force return", "Smart step into a block", "Marking
objects", "The memory view", "Folding the shipped frames", "The stress mode
`PAUSE_DEBUGGER`", "Launching, the start and the end", "The MCP server",
"The JetBrains plugin", "What stage 5 moved".

Stage 5's questions were decided with the user on 2026-11-16: an
expression obeys access control as the frame's method does and never
runs in a shipped frame; marks are the attachment's labels, which later
evaluations and conditions name; an evaluation has a depth reserve of
its own, so that it runs even at a stack overflow; restart and force
return reach every kind of frame, an initializer's forced return
answering its instance, a restart keeping the frame's indirection
vector; an assignment to a variable a block may already hold a copy of
is refused; and the stage takes the memory view and the shipped frames'
folding beside IntelliJ's evaluation, watches, conditions, smart step
into, reset frame and force return. On 2026-11-17 the user dropped the
principle that every introspection feature be reachable from the
command line first, and decided that an agent debugs through an MCP
server, `ns-next mcp`, which runs the program as a child it speaks DAP
to, and that `ns-next shipped-sources` prints no JSON.

An expression is parsed as a code body standing alone
(`ns_syntax::parse_code_body`, a parser entry, the lexer and the grammar
unchanged), resolved as a block standing at the stopped frame's stored
program counter -- the frame's variables by its variable table, every
other name against its body's class chain, every `^` refused -- and
compiled by either lowering as a block whose frame variables lie one
hop past its own frames; it is pushed above every live frame of the
stop as ordinary program code, breakpoints gone past uncounted, its base
ending the handler search and every unwind from within it, so that an
error is its answer and the program's frames are untouched, and the
stop is served again once it ends. A pause or a sequenced
`AbortEvaluation` aborts it through the one unwinder, its `ensure:`
blocks run. Setting a variable evaluates the assignment built around
the expression as a syntax tree node, and the variable table names the
`MakeClosure`s that copy each mutable local, so that an assignment after
one may have run is refused under the optimized lowering. A
breakpoint's condition and a logpoint's message are evaluated at the
safepoint the reach leaves for, before the hit is counted, and at a
method breakpoint's exit by an unwind in the frame before the unwinder
pops it. A frame is restarted or forced to return by an unwind to it,
which the stop starts. Smart step into lists a statement's sends in
source order under one rule for both lowerings, an inlined form's own
selector never among them. Marks, the memory view's counts, instances
and referrers, and the withheld values -- every object a shipped level
reached, the VM mirror's class, a frame object -- never reach the
program. The stress mode `PAUSE_DEBUGGER` evaluates the top frame's named
variables at its stops and holds each answer to the variables view's,
which found two defects: a vector variable read before its
`MakeVector`, and an evaluation that retained its frame's registers for
a bare read.

The DAP agent serves `evaluate` in every context, a hover's within a
bound, `cancel`, `setVariable`, conditions, hit conditions and
logpoints -- whose output it drops near a full write queue, saying how
many lines it dropped -- `stepInTargets` and `stepIn`'s `targetId`,
`restartFrame`, `nsNext/forceReturn`, the marks, the memory view's
requests and the shipped frames' hints, and in the connecting mode
ends the program when its connection is lost before a `disconnect`.
`ns-next mcp` is a Model Context Protocol server whose tools start a
program in a child `ns-next run --debug-connect`, step, evaluate, set
breakpoints and read values, each stop answered as a summary in text,
running the program with its own executable unless told otherwise; it
knows nothing of the build, and in this repository `.mcp.json` starts it
from the copy of the debug build `cargo xtask mcp` puts in `target/mcp/`,
so that a build replaces `target/debug/ns-next` while it runs. The plugin
evaluates in the Evaluate dialog, its watches and its hovers, sets
values, sends conditions and log expressions, smart-steps, resets
frames, forces returns, marks objects through actions of its own, shows
the memory view in the session's tab and folds the shipped frames as
library frames.

Compiling a program changed nothing: no golden, no `run-corpus`
outcome, no image, no instruction and no wire tag. Nothing was added to
the hot path of a program run without a debugger, so the stage was not
measured ("What stage 5 moved").

The commit gates passed on every commit (`commit`, and `codegen` where
its files changed). The end-of-batch gates passed on `7ced3c3b`:
`images`, `caches`, `benchmarks`, `release-checks`, `codegen`, `stress`
and `plugin-verification`. Their first run found three problems, all
fixed before that tree: the memory view answering a frame the stress mode
`SUSPEND_FRAMES` had suspended as its frame object; the stress mode
`PAUSE_DEBUGGER` beginning an evaluation while a breakpoint's token waited for
its frame; and three tests that count allocations or safepoints exactly, or
bound an evaluation's time, which `PAUSE_DEBUGGER`'s evaluations or the stress
mode `COLLECT_HEAP` broke. The final whole-branch review then found five
defects, each fixed with a test that failed before it:
- a stop at a breakpoint in an `ensure:` block the debugger's
  termination ran served an evaluation that never answered, and the
  next run's every safepoint took the kept stop for its own;
- a block an evaluation stored read nil from an enclosing frame the
  stopped block never reached;
- an evaluation read a variable the variables view shows as not
  available as nil;
- a client that left a listening agent during an evaluation stranded
  the program, and left its marks to the next client;
- the MCP server ran a copy of its binary it found in the shared
  temporary directory.

With those and its minors fixed, the end-of-batch gates passed again on
the final tree, `543e1d97`:
- `images` 2,180 tests;
- `caches` 545;
- `benchmarks` 177;
- `release-checks` 7,382, with both lints;
- `codegen`, every budget held;
- `stress`: the suite under the fifteen stress modes and with
  `NS_NEXT_NO_JIT=1`, 3,724 tests each (WIDEN_INSTRUCTIONS 5,519), and
  `run-corpus` "ran 6, failed 0, skipped 205" plain and under each mode;
- `plugin-verification`, compatible with all six IDEs it checks.

The Docker groups `linux` and `aarch64` were not run.

- `f6ea7b18`, `06a612d5`, `f35eaacb` -- stage 5's questions decided and
  the plan (`docs/superpowers/plans/2026-11-16-2110-debugger-stage-5.md`).
- `b9679a33` -- an expression compiles as a block in a stopped frame's
  scope.
- `0d275519`, `2dce7aa6` -- the variable table names the closures that
  copy a variable.
- `c26da922`, `447b8169`, `9e101a4a` -- the evaluation, its abort and
  its depth reserve.
- `3a283683`, `0bc6e3cd` -- setting a variable.
- `06aaf4cf`, `17fed5b0`, `46b148e3`, `a6388dcc`, `a97e5f31` -- the
  command-line principle dropped, `shipped-sources` without JSON, and
  the MCP server and the IDE's session as MCP tools planned.
- `d257def1`, `6e32ae83`, `38c89b10` -- conditions and logpoints.
- `3b8a3e51`, `b389dd18` -- restart frame and force return.
- `43373ef7`, `97227b9c`, `d816dee7` -- smart step into.
- `1e59270b`, `5e3852ca` -- marks and the withheld values.
- `04d87aab`, `01541228`, `319ec264` -- the memory view.
- `f15a155f`, `46163a23`, `be03f99c`, `7c565f4a`, `6249880a`,
  `e8bf317b` -- `PAUSE_DEBUGGER`'s evaluations and the defects they
  found.
- `b9accc28`, `fcda193b`, `83680f30`, `2675d513` -- the agent's
  evaluation, variables and conditions, and the abort in sequence.
- `451597d9`, `fc98be56` -- the agent's smart step, restart, force
  return and memory view.
- `45abe4ba`, `5ac93b77`, `9f6565c8` -- `ns-next mcp`.
- `d6cc55b0`, `f3dca399`, `cf61e807`, `e3f94df3` -- the plugin.
- `4a5ae0f5`, `d0a04e21` -- the stage's cosmetic minors and the
  documents brought to the stage.
- `8cc3d7d2`, `b3131043`, `7ced3c3b` -- what the end-of-batch gates
  found.
- `0a3eab28`, `70bb4d3d`, `45183855`, `5353616b`, `beed16a7`,
  `8e037742`, `24cb98a6`, `493fa044`, `543e1d97` -- what the final
  review found.

What it leaves open is in [the issues](issues/README.md): stage 6,
hot swap, edit-and-continue and `ActivationMirror`, what stage 5's
reviews left, and what the values view still lacks.

## Module identity, the string manifest and metadata (2026-11-19)

[modules.md](design/modules.md), decisions 1 to 10;
[image-format.md](design/image-format.md), "Module section",
"Verification", "Packaging"; [core-library.md](design/core-library.md),
"The manifest"; [debugger.md](design/debugger.md), "The agent's sources";
[editor-support.md](design/editor-support.md), "Module metadata";
[frontend.md](design/frontend.md), "Comments".

Asked for by the user on 2026-11-18 and designed with the user on
2026-11-18 and 2026-11-19, so that several versions of one module live in
one running program. A module is identified by its path relative to its
project and named by the id and semver version its
`(* :module: com.acme.json.Json@2.1.0 *)` declares above its class, or
by its class's name and no version when it declares none; the id's last
part must be the class's name, and the namespace `newspeak.` belongs to
the modules the binary ships, each of which, and `Manifest.ns`, declares
a `newspeak.core.` id. `ns-runtime`'s `modules.rs` holds ids, versions,
ranges and identities and reads a declaration (`declared_identity`);
`ns-syntax`'s `metadata.rs` collects every metadata comment by its §4.3
target, the lexer, the attachment and the printer unchanged; the
identity is held by the module's root mixin.

The manifest is asked with strings: `at:` answers the one module of an
id and `at:version:` the highest version a prefix range matches, a
pre-release only when the range names it, and the host warns of every
request that matched several. Every `manifest Name` of the repository's
sources became `manifest at: 'Name'`; `corpus/` is unchanged.
`newspeak.json` takes `{ "path", "as" }` to give a module another id,
and a program is refused before it runs when two modules share an id and
a version or an id where either has none, `main`'s included, and when a
module declares or is given an id under `newspeak.`. An image's module
record carries the module's relative path, id and version in place of
the building machine's path (`ORIGIN_PROJECT` and `ORIGIN_CORE`;
`ORIGIN_FILE` and `ORIGIN_EMBEDDED` retired), and the decoder holds them
to the project's rules before any is used. The debugger, the DAP agent,
the MCP server and the plugin name a method
`id@version/Inner>>selector`, a name without a version covering every
version and a frame's name always writing it; whether a frame is the
core library's is decided by its root mixin, never by its id. The
analyzer reports a malformed `:module:` as the loader would, and a
malformed expectation before a factory parameter as a warning, and its
hover shows both; the plugin's doc comments pass over metadata.

The goldens changed only where their text did (`manifest at:`); four
under `goldens/tool/manifest/`, one of them in place of
`a_name_the_manifest_does_not_hold_is_not_understood`, pin the manifest's
errors and two versions of a module side by side, and
`crates/ns-cli/tests/run.rs` the warning and the project's refusals. `tests/fixtures/golden-image.bin` was
regenerated for the shipped sources' new lines.

The commit gates passed on every commit (`commit`, with `images` and
`analyzer` where their files changed). The end-of-batch gates passed on
the final tree:
- `images` 2,192 tests;
- `caches` 548;
- `benchmarks` 177;
- `release-checks` 7,480, with both lints;
- `codegen`, every budget held;
- `stress`: the suite under the fifteen stress modes and with
  `NS_NEXT_NO_JIT=1`, 3,757 tests each (WIDEN_INSTRUCTIONS 5,558), and
  `run-corpus` "ran 6, failed 0, skipped 205" plain and under each mode;
- `plugin-verification`, compatible with all six IDEs it checks.

The Docker groups `linux` and `aarch64` were not run.

- `7542d46a`, `9704fe34`, `e3d78e4d` -- the design and the plan
  (`docs/superpowers/plans/2026-11-19-0930-module-identity.md`).
- `81773ff3` -- ids, versions, ranges and identities.
- `898a7186` -- metadata comments collected by their §4.3 targets.
- `eef145ec`, `75ef57b2` -- a module's identity on its root mixin, the
  shipped modules' `newspeak.core.` ids.
- `c25d992c`, `54896f7a` -- the string manifest, `as` and the project's
  refusals.
- `11c299f9`, `ba49e303` -- the image's module record.
- `50bdf428`, `45448f10` -- the debugger and its clients name modules by
  id and version.
- `361d0ad4` -- the plugin's breakpoint types, memory view and doc
  comments.
- `7cd613e8`, `eebde59d` -- the analyzer's findings and hover.

What it leaves open is in [the issues](issues/README.md): metadata through
the mirrors, and a module on another drive or share than its project,
which has no relative path and is refused.

## The developer tool's stage 1: tracing (2026-11-20)

[developer-tool.md](design/developer-tool.md), decisions 1 to 9, "Stage 1:
tracing"; [execution.md](design/execution.md) and
[dispatch.md](design/dispatch.md), where each traced decision is
described; [debugger.md](design/debugger.md), "The MCP server";
[editor-support.md](design/editor-support.md), "The project file and
running projects".

Asked for by the user on 2026-11-15 and designed with the user on
2026-11-18 and 2026-11-19: what V8's `d8` is to V8, `ns-next` becomes to
this runtime, in three stages -- tracing, printing the code a run makes,
a shell. Stage 1 turns the reasons the JIT and the caches decided by
control flow into values: `ns_runtime::trace_events` declares a typed
event for every baseline compile and its refusal, on-stack replacement,
abandonment and revival, optimization requested -- with where the walk
up the stack stopped and why -- put off, installed or refused, callee
the inlining plan took or declined with its reason, copy retired or
invalidated, free of machine code, compaction and replacement of the
zone, and inline cache transition, in seven categories. A sink the host
installs receives them (`Interpreter::set_trace`); every site is cold
and tests one bit first, the codegen budgets unchanged, and a release
build traces. A site records the event pending, holding the bodies it
names as `Rc<CompiledCode>` and never a handle, and a flush names them
as the debugger names a frame, applies the filter and delivers them at
the interpreter's compile trigger, the safepoint and a host's return --
never in a leaf of machine code, whose events wait for the next of those
without a safepoint requested, so that tracing changes nothing it
observes.

`ns-next run --trace=<categories>` writes each event as one line on
standard error, `[<category>] {<body>} <event> name=value…`, every name
in braces; `--trace-filter=<pattern>`, given once per pattern since `,`
is a binary selector, selects bodies in the tools' method syntax, a
trailing `...` making a prefix since `*` is one too (the second a change
of decision 5 made while building it); a malformed filter or one naming
no module is refused with exit status 2 before anything runs. The
grammar of the tools' names moved from the DAP agent into `ns-runtime`
(`tool_names`), with `KnownModule::resolve` the one module lookup of the
agent, the MCP server and the filter. `debug_start` takes `trace` and
`trace_filter`, and the plugin's run configuration takes runtime options.

No golden, `run-corpus` outcome, image or instruction encoding changed;
without `--trace` every program's output is what it was.
`crates/ns-runtime/tests/trace.rs` pins the events programs make,
`crates/ns-cli/src/trace.rs` every line, `tests/cli.rs` the flags and
their refusals, `tests/mcp.rs` `debug_start`'s trace and
`NewspeakRunConfigurationTest` the runtime options.

The commit gates passed on every commit (`commit`, with `caches` and
`codegen` where their files changed). The end-of-batch gates passed on
the final tree, after `release-checks` found that the trace tests did
not compile without debug assertions (`6638e484`):
- `images` 2,196 tests;
- `caches` 549;
- `benchmarks` 177;
- `release-checks` 7,549, with both lints;
- `codegen`, every budget held, its counts unchanged;
- `stress`: the suite under the fifteen stress modes and with
  `NS_NEXT_NO_JIT=1`, 3,818 tests each (WIDEN_INSTRUCTIONS 5,621), and
  `run-corpus` "ran 6, failed 0, skipped 205" plain and under each mode;
- `plugin-verification`, with reports for all six IDEs it checks.

The Docker groups `linux` and `aarch64` were not run.

- `5e37e69c`, `3f3b2ca8`, `86239380`, `745b0587`, `e45ad8c8`, `cd11d60d`
  -- the design and the plan
  (`docs/superpowers/plans/2026-11-18-2153-developer-tool-stage-1-tracing.md`).
- `a71f4c79`, `2647ef2c`, `a4e2231c`, `e21ef280` -- the tools' name
  grammar in `ns-runtime`, the events, their sink, the names and the
  filter.
- `37c394d5`, `0d9321d0`, `9f2d4717` -- `compile` and `osr`; a leaf only
  records.
- `91171172`, `5e5d3a30` -- `optimize` and `inlining`.
- `ce90d04c`, `81b8640a` -- `deoptimize` and `code-zone`.
- `4101d1d9`, `8540d18a` -- `caches`.
- `206728e9`, `906c4f52`, `c52bf227` -- `ns-next run --trace` and its
  filter.
- `27bd5a41`, `0e96d2a0` -- `debug_start`'s trace.
- `5aabc767` -- the plugin's runtime options.
- `6638e484` and the documentation commit after it.

What it leaves open is in [the issues](issues/README.md): stage 3, the
shell, next; the rarer events untested end to end; the plugin's runtime
options offered for `bench`; a plugin test that timed out once under
load.

## The developer tool's stage 2: printing code (2026-11-20)

[developer-tool.md](design/developer-tool.md), decisions 10 to 15,
"Stage 2: printing code"; [execution.md](design/execution.md), "The
baseline JIT's foundation", where the macro assembler's annotations are
described; [debugger.md](design/debugger.md), "Commands and events",
"Launching, the start and the end", "The MCP server".

Designed with the user on 2026-11-20, in six decisions: the second of
the developer tool's three stages prints the code a run makes. Listings
travel in the trace's one queue beside its events and reach the sink as
values (`trace_events/listings.rs`): a body's bytecode at the first
flush after its mixin joined the heap's tables, found by the index of
new sides the trace's names keep, so that the boot's and the load's
bodies print when the sink is installed and a shipped module built on
demand or an installed edit at the next safepoint; every install's
machine code -- baseline, twin and optimized -- captured at the install
with its bytes, the data words zeroed, its base address, the bytecode
each stretch lowers and what each call or jump out of it reaches, which
the macro assembler records as labels only when a compile is asked to
annotate, every byte unchanged; an optimized copy's tree of the scopes
it lays out, each stretch naming its scope by number; and every
optimizing compile's inlining plan -- its scopes, its type-case arms,
the callees it sent and why -- with the copy installed or the reason it
was refused. Nothing is tested on the hot path, the codegen budgets
unchanged, and a release build prints.

`ns-next run --print-bytecode`, `--print-code` and `--print-inlining`
write each listing on standard error in one write between a head line
`--- <kind> {<body>} …` and `--- end`, selected by `--print-filter`,
the trace filter's patterns, refused with exit status 2 as they are.
Machine code is decoded by `iced-x86` in Intel syntax on x64 and by
`yaxpeax-arm` on AArch64, normal dependencies of `ns-cli` for its own
architecture only, and written in offsets from the body's start -- a
target in it `+0x…`, a data word `data+0x…`, a call out of it named
`; leaf grow-stack`, `; cell site 0`, `; exit trap @9` -- so that two
runs' listings differ only in the base address in the head. The
debugger answers a stopped frame's code (`Command::FrameCode`): its
bytecode marked at the instruction it stands at, and the baseline or
twin code it goes on in, read from the zone and annotated by the same
body assembled again, marked where its call returns; the agent's
`nsNext/frameCode` and the MCP server's `debug_code` pass it on.
`debug_start` takes no print option, since its answers keep the last
2,000 characters of output.

No golden, `run-corpus` outcome, image or instruction encoding changed;
without the print options every program's output is what it was.
`crates/ns-runtime/tests/printing.rs` pins the listings programs make,
`annotating_changes_no_byte` every body's bytes with and without
annotations under all three conventions, `tests/debugger.rs` a frame's
code, `crates/ns-cli/src/listing.rs` the text of each kind,
`tests/cli.rs` the options, their refusals and one whole listing on
Windows x64, `tests/debug_adapter.rs` `nsNext/frameCode` and
`tests/mcp.rs` `debug_code`.

The commit gates passed on every commit (`commit`, with `codegen` where
its files changed). The end-of-batch gates passed on the final tree,
after `release-checks` found that three of the stage's tests did not
compile without debug assertions (`a7feb5ce`) and `stress` that the
plan and frame-code tests needed the stress modes `CLEAR_CACHES`, `COMPACT_CODE`
and `COLLECT_HEAP` off (`770191ad`):
- `images` 2,196 tests;
- `caches` 549;
- `benchmarks` 177;
- `release-checks` 7,598, with both lints;
- `codegen`, every budget held, its counts unchanged;
- `stress`: the suite under the fifteen stress modes and with
  `NS_NEXT_NO_JIT=1`, 3,854 tests each (WIDEN_INSTRUCTIONS 5,657), and
  `run-corpus` "ran 6, failed 0, skipped 205" plain and under each mode;
- `plugin-verification`, compatible with all six IDEs it checks.

The Docker groups ran too, since the JIT's annotations and `ns-cli`'s
decoders are platform-dependent: `linux` 5,736 tests, the doctests and
101 benchmark programs, after its clippy found the pinned listing's
program dead on Linux (`24ee3a69`) and its suite that the containers
reaped no orphan, so that `killing_the_server_ends_its_program` saw its
program a zombie (`6397a95f`, `docker run --init`); and `aarch64` 5,736
tests under QEMU, `listing/aarch64.rs` compiled and run there for the
first time.

- `045a1647`, `7124c79f` -- the decisions and the plan
  (`docs/superpowers/plans/2026-11-20-1634-developer-tool-stage-2-printing-code.md`).
- `889a04ea` -- listings in the trace's queue; bytecode printed when its
  mixin is made.
- `b261789b`, `2ed095ee` -- baseline machine code captured at install,
  annotated.
- `e0cbabe2`, `64e24789` -- an optimized copy's listing, its scopes and
  their positions.
- `ba7d6fe7` -- the inlining plan of every optimizing compile, with its
  outcome.
- `58582847`, `f93e892f` -- `ns-next run --print-*`, the decoders and
  the formats.
- `8353b893`, `7bdc1762` -- the debugger answers a stopped frame's code.
- `a85916f1` -- `nsNext/frameCode` and the MCP tool `debug_code`.
- `79d34d8e` -- the documentation.
- `a7feb5ce`, `770191ad`, `24ee3a69`, `6397a95f` -- what the gates of
  the batch's end found, and the gate results after them.

What it leaves open is in [the issues](issues/README.md): stage 3, the
shell, next; the stress modes never asking a frame's code; the
`inlining` category's and the plan's decline of every leaf the graph
does not express; what the stage's reviews left.

## The developer tool's stage 3: the IDE (2026-11-21)

[developer-tool.md](design/developer-tool.md), decisions 17 to 35,
"Stage 3: the developer tool in the IDE";
[editor-support.md](design/editor-support.md), "Method names", "The
project file and running projects"; [debugger.md](design/debugger.md),
"The JetBrains plugin".

Designed with the user on 2026-11-21, in nineteen decisions: the third
of the developer tool's four stages, inserted before the shell, brings
the trace and the listings into the JetBrains plugin. The runtime
numbers every body a trace names, unique for the run and never reused
for a body that took a dead one's address (`BodyName`, `BodyNames`), and
on request -- `TraceSettings::describe_bodies`, which only the file sets
-- describes each once before its first mention: its family root, its
module and source, its range, a checksum of its source with every `\r`
left out, and each statement's instructions and each send's site, call
and selector, from the debugger's metadata. Nothing on the hot path
changed: numbers are minted and descriptions made at the flush.
`ns-next run --trace-file=<path>` writes the events and the listings
into the file instead of standard error, one JSON object a line,
flushed at the end of every flush, a path no file can be created at
refused with exit status 2; the text trace and the listings are byte for
byte what they were. The analyzer answers `newspeak/methodNames`, a
document's methods by the tools' names, and `newspeak/moduleIdentity`.

In the plugin, a run configuration's "Developer Tool" tab chooses the
categories and listings a run asks for, the free field "Further runtime
options" refusing the options the tab owns; a project-wide list of
watched methods, made in the editor's and the gutter's menus and as an
intention, narrows them, every pattern naming no module of the run's
program left out. Run and Debug hand a traced run a temporary file,
which a reader follows into a `TraceRun` off the event dispatch thread,
shown in a tab of the "Newspeak JIT" tool window -- Methods, Events,
Code, Inlining -- and in the editor as a state icon at each method's
header and inlay hints at the sends, both riding on range markers and
stale by the bodies' checksums; the Code tab and its editor tabs link
the source, the bytecode and the machine code statement by statement;
and Show Frame Code opens a stopped frame's code in a tab that follows
the selected frame.

What a run keeps is bounded by what the user keeps open (decisions 34
and 35). A `TraceRun` keeps each machine-code listing and each inlining
plan as its entry -- the fields its views decide by and the place of its
line in the file, counted in bytes by the reader -- and the Code and
Inlining tabs read a record back on a pooled thread when they show it,
keeping what they showed until it arrives and saying why where the file
no longer gives it; the bytecode listings, one per body, stay in memory.
A new traced run of a configuration replaces the tab of its last run
under the same executor once that run's process has ended, unless the
tab is pinned, the replaced run going with its file. The Inlining tab
and the Events tab's grouped tree show what arrives after they were
made, and every initializer body -- the full one, which runs, among
them -- is described with its statements and sends, so that the Code
tab links its slots: a span outside the body's source, a full
initializer's statement of a clause, moves where the body's version
text holds the same bytes and is written `null` where it has no place.

No golden, `run-corpus` outcome, image or instruction encoding changed.
`crates/ns-runtime/tests/trace.rs` pins the numbers and descriptions,
`crates/ns-cli/src/trace_file.rs` and `tests/cli.rs` the records,
`crates/ns-analyzer/tests/protocol.rs` the two requests, the plugin's
tests under `test` the tab, the watched methods, the reader, the model,
the tool window's views and the decorations, `debugProcessTest` Show
Frame Code, and `traceFileTest`, a task of its own, a traced run end to
end with the real runtime.

The commit gates passed on every commit (`commit`, with `analyzer`
where the analyzer changed). The end-of-batch gates passed on the final
tree at their first run, nothing to fix:
- `images` 2,196 tests;
- `caches` 549;
- `benchmarks` 177;
- `release-checks` 7,624, with both lints;
- `codegen`, every budget held;
- `stress`: the suite under the fifteen stress modes and with
  `NS_NEXT_NO_JIT=1`, 3,880 tests each (WIDEN_INSTRUCTIONS 5,683), and
  `run-corpus` "ran 6, failed 0, skipped 205" plain and under each mode;
- `plugin-verification`, compatible with all six IDEs it checks.

The Docker groups did not run: the stage changed no machine code, no
code of `ns-memory` or `ns-assembler` and no decoder.

- `f096c3df`, `7a05de03` -- the decisions and the plan
  (`docs/superpowers/plans/2026-11-21-0145-developer-tool-stage-3-the-ide.md`).
- `7869d66f` -- the trace numbers its bodies and describes them on
  request.
- `8af06e0c` -- a bytecode listing lists each body's instructions.
- `991cfe72`, `225874f3` -- `ns-next run --trace-file`.
- `df51cce8`, `9321609d` -- the run configuration's "Developer Tool" tab.
- `d1eac3b9`, `3bd2b77e` -- watched methods, named by the analyzer.
- `8aae3abd`, `30cbb690`, `620273db` -- the trace file's reader and a
  run's model.
- `98074739` -- traced runs and the "Newspeak JIT" tool window.
- `0d52d243`, `e7af0d3b` -- the Methods, Events and Inlining tabs.
- `02bfcb63`, `7252be74`, `6fd80eec` -- gutter state icons and inlay
  hints.
- `a3a817f4`, `91cec256` -- the Code tab and the code editor tabs.
- `de419654`, `d8c67a9a` -- Show Frame Code.
- `dca005f3` -- a traced run end to end.
- the last commit -- the documentation and the gate results.
- `81bb31e0`, `b1f3aae9`, `b8fd3fbd`, `e8b3aa22`, `5b9a22fd` -- a run's
  listings and plans as places in its file, read back off the event
  dispatch thread, and a rerun replacing its ended tab.
- `954d3a9e` -- the Inlining tab and the grouped Events tree show what
  arrives after them.
- `10adb501` and the batch's last commit -- every initializer body
  described with its statements and sends, a span the version's text has
  no place for written `null`.

What it leaves open is in [the issues](issues/README.md): stage 4, the
shell. The MCP server and the trace file came next (the section after
this one).

## The MCP server's sessions and trace tools (2026-11-22)

[debugger.md](design/debugger.md), "The MCP server", decisions 18 and
19; [developer-tool.md](design/developer-tool.md), decisions 36 to 39,
"The trace file"; [core-library.md](design/core-library.md), "The
platform".

Decided with the user on 2026-11-22, in six decisions, one at a time:
an agent reaches through `ns-next mcp` what the plugin reads from
`--trace-file`. A traced `debug_start` -- `trace` and `trace_filter` as
before, and now `listings` and `listing_filter` -- has its child write
the trace and the listings into a file the server owns, so that the
program's output stays the program's, and every summary of a traced
session says in one `trace:` line how much the file holds. Four tools
answer the file as the tool window's four tabs show it: `debug_trace`,
an overview of ranked lists each entry of which names its next call;
`debug_trace_method`, a method's journal of bodies, copies, lifecycle
events folded per body by their shapes and sends; `debug_trace_listing`,
a window of one listing, written as `--print-*` writes it; and
`debug_trace_events`, the events a category, an event, a reason and a
method select. Every answer is bounded by fixed pages and by
`ANSWER_BUDGET`, 20,000 characters, below Claude Code's 10,000-token
warning, and a cut one ends in `Showing … — next:` and the exact call;
`debug_code` answers a window of a frame's code, and `debug_stack` and
`debug_variables` page in the same form.

The server serves several numbered sessions at once, so that subagents
sharing one server never wait on each other's waits: the main thread
answers `initialize`, `ping` and `tools/list` at once, one writer thread
owns the standard output, each session's worker owns its DAP state, and
a `debug_pause`, a `debug_stop`, a cancellation and the server's end
reach a wait in progress. A session lasts until `debug_stop` or the
server's end, with no limit. The trace files lie under
`ns-next/traces/` in the user's own directory, each server's directory
claimed by an exclusive lock it holds for its life, so that a starting
server removes exactly the files of the servers that are gone; the
server keeps each file open, on Windows refusing its deletion, and an
index follows it as it grows, read and parsed outside its lock, keeping
no listing. The tests' servers keep their own cache directory, under
`CARGO_TARGET_TMPDIR`.

On the way, a class's three initializer bodies got names of their own
everywhere -- `Demo initializer`, `Demo initializer, own part`, `Demo
initializer, standalone` --, spelled in one place and read back by the
trace filter; the trace file's sends carry the selector their
instruction names (`name`), so that no tool reads source, and a code
record's instruction the positions passed without code (`passed`),
which the plugin now writes as the CLI does; every body the compiler
synthesizes -- a factory, the initializers of a class without slots --
is described at its metadata's place and placed only where its own
version declared it, `VmMirror class>>new` the one body a whole run
leaves undescribed; methods at one class header share one gutter icon
naming each; and a program that writes to a closed standard output, as
`ns-next run … | head` leaves it, ends its run with status 1, its
`ensure:` blocks run, where it panicked before, the host's own output
alike.

No golden, `run-corpus` outcome, image or instruction encoding changed.
`crates/ns-cli/tests/mcp.rs` pins the sessions, the waits, the trace
files and each tool over real traced runs, the `mcp/` modules' unit
tests the index, the fold, the pages and every answer's text;
`crates/ns-cli/tests/cli.rs` and `build_load.rs` the closed streams;
`crates/ns-runtime/tests/trace.rs`, `debugger.rs` and
`trace_events/names.rs` the initializer names and the synthesized
bodies' descriptions; and the plugin's `DecorationsTest` and
`ListingsFixtureTest` the shared icon and the listings.

The commit gates passed on every commit (`commit`, with `analyzer`
where the analyzer changed).

- `670e80b1` -- the plan
  (`docs/superpowers/plans/2026-11-22-0310-mcp-trace.md`).
- `6a2edac1`, `f30443b3` -- a closed standard output ends the run, and
  the host's own output stops at it.
- `a411254d`, `a1e8cad1` -- the three initializer bodies named apart,
  one spelling in every tool.
- `45df0054`, `6b45d221` -- numbered sessions served concurrently, the
  server's end ending every wait.
- `49a3bf45`, `070bf48d` -- a wait answers to pause, stop, cancellation
  and the server's end.
- `2a38cce4`, `c23b8db5`, `353b4141` -- the server's trace files.
- `bd6d1914`, `9949c7fa`, `77eb5c20`, `7c08f928` -- the index that
  follows the file.
- `05b3e044`, `8753a3c9` -- the `trace:` line and `debug_trace`.
- `5455f81d`, `9f6c981c` -- every synthesized body described, where its
  own version declared it.
- `58e5fd02` -- one gutter icon per class header.
- `3a53b4c1`, `8d9f1095`, `9c43b61c`, `5b8c39ce` -- `debug_trace_method`.
- `71e198bd`, `f07dff20` -- `debug_trace_listing`, and the plugin's
  `passed` positions.
- `54392f73`, `7258fc80` -- `debug_trace_events`, and a journal's place
  in an edited body's current text.
- `11b64a2d` -- `debug_code`, `debug_stack` and `debug_variables` paged.
- `c75d8baa`, `29ad9ed5`, `7bcd89ad`, `076cec9c` -- the documentation,
  and CLAUDE.md.
- `34159091` -- the platform leaves out of the leaf dispatcher, for the
  codegen budget.
- `8afa3766` -- the final review's fixes: a line longer than an answer
  cut and passed in every page, a stop's summary held to the budget,
  `debug_stop`'s `trace:` line naming no call, labels with the
  program's arguments, refusals naming the filters and the categories
  not traced, a traced start not yet open told apart, an existing
  `traces/` narrowed to `0700`.
- `cf332efe` -- the follower's test waits for the file's deletion.
- `a59bd8d4`, `f938e4f5` -- in a file that lists bytecode, a code
  record's scope carries the lines no bytecode record lists.
- `944122cf` -- the factory test reads its bodies from the bytecode
  listing, whether or not the run compiles them.

Every gate passed at `a7c49d90`: the batch's end (the image round trips,
the cache contention, the benchmark programs, the release checks, the
codegen budgets, the suite under every stress mode and without the JIT,
`run-corpus` plain and under each mode, "ran 6, failed 0, skipped
205"), the plugin's verification against six IDEs, and `linux` and
`aarch64` in Docker, the first to compile the POSIX half of the trace
files.

## The JIT tool window's filters and grouping (2026-11-22)

[developer-tool.md](design/developer-tool.md), decision 29 and "The tool
window". The Methods tab filters by a part of a method's name, as the
Events tab does, both regardless of case, in a search field with a
button that clears it; and both tabs group by `Grouping`, nothing, the
method or the class (`devtool/ui/Grouping.kt`, `classOf`): the Methods
tab's method rows under their class, or each method with blocks over a
row per body, in a tree rebuilt at every batch that keeps what was
expanded and selected and sorts by its header; the Events tab's events
under their method, or under their class and method. The Events tab's
seven categories moved into a popup under a button after the name, the
grouping and the text view, whose label counts the categories shown.
The plugin's `TabsTest` pins the filters, the groupings, the kept
expansion and the categories' button.

- `67e50ff6` -- the name filter and the grouping in both tabs.
- `8bd58f5c` -- the clear button and the categories' popup.
- `de0b18f6` -- the name fields wider.

The commit gates passed on every commit, and the plugin's verification
against six IDEs at the batch's end; the batch changed the plugin
alone.

## The specification's foundation and syntax (2026-11-23)

[specification.md](design/specification.md). Before the debugger's stage
6 goes on, ns-next is specified in a book of its own, `docs/spec/`, with
Bracha's document its source and no longer its measure: decided with
the user in seven decisions, and the hot swap work split into three
batches, the first of which, the complete install, has its decisions
recorded and waits ([liveness-and-reflection.md](design/liveness-and-reflection.md),
"The complete install"). An executable model in Lean 4 written
in Verso was weighed and dropped. The book is Markdown rendered by
mdBook 0.5.4, each normative rule preceded by an identifier as the Rust
Reference has them; `cargo xtask spec` (`xtask/src/spec.rs`) checks the
identifiers, the chapters of `SUMMARY.md`, the tests' references --
`rules = [...]` in a golden's `.toml`, `// spec:` above a Rust test --
and every link to a rule, and renders the book into `target/spec/html`,
each rule listing its tests and an appendix the untested ones; the
commit gate builds it. The language's lexical structure and grammar are
written, every rule but the three marked gaps named by a test, the
special characters, the reserved words and the words with tokens of
their own as tables the lexer's and the parser's tests hold to the code;
five syntax decisions, each decided with the user, are adopted as rules
and listed in the appendix of the differences from Bracha's Newspeak --
the optional language id, the `///` line comment, no character
literals, whitespace that only separates tokens, `outer N` alone -- and
leave [README.md](design/README.md)'s table of deviations.

- `4aeb640a` -- the complete install's decisions.
- `9378a3e5`, `68ef84c0` -- the specification's decisions.
- `0fb86475` -- the book's skeleton and `cargo xtask spec`.
- `fc7fab2e` -- a golden names its rules.
- `4cec8876` -- the lexical structure.
- `9cf33241` -- the grammar of modules, classes and members.
- `90880e24` -- the grammar of expressions.
- `999af374`, `20962748` -- the appendix, the rule that keeps the book,
  and the book living and unversioned.
- `4a3cd4ad` -- the commit gate builds the book in its own process.
- `390becee` -- the review's findings: two chapters stated more exactly,
  the parser's pattern values, the table of words read by the lexer, a
  golden's `rules` read as TOML.
- `0b985653` -- the book's reader checks fences in list items, rule
  lines, unclosed fences, chapter links and the tests a `// spec:` line
  belongs to; the gaps have tests.

## The specification's semantics (2026-11-24)

[specification.md](design/specification.md), "The second batch's
deviations". The book's second batch: the language's semantics,
`docs/spec/language/semantics.md` -- objects and values, classes and
enclosing objects, mixins, `outer`, the root rule, messages, literals,
actors, methods and blocks, slots, access control, instantiation,
exceptions, modules and programs, reflection and the depth limit -- and
the run-time semantics, `docs/spec/runtime.md`, as abstract operations in
ECMA-262's form: lookup, the sends, enclosing objects, mixin
application, instantiation, slot access, unwinding, the handler search,
the bulk forward, the install, the VM mirror, the depth limit and what a
program observes of memory. The goldens and tests name the rules they
check. Every deviation [README.md](design/README.md)'s table recorded
was decided with the user, one at a time, and left the table, which is
gone: the binary float, the string literal's code points and the root
rule are adopted as ns-next's rules in the appendix; an exact `Decimal`
and its literal, the `ImmutableArray` tuple with the read-only and value
collections, actors, pattern matching, tail calls and three parts of
reflection are gaps, and the four that are decided and not built are
items of [the issues](issues/README.md). One runtime change came with it:
an asynchronous send and a pattern literal that run signal an error
naming their gap -- the third deferred literal, `Literal::Unbuilt`, with
image literal tags 14 and 15 and shipped-code tags 11 and 12 -- where the
send ran synchronously and the pattern answered `nil`.

- `4300a62c`, `f59c2046`, `e787dc15`, `ed12a167` -- the eight decisions.
- `b1099cdc` -- the plan.
- `199df0cf` -- an asynchronous send and a pattern literal signal their
  gap.
- `11e9fe8e`, `976ee248`, `867eb91e`, `69234e19` -- the semantics.
- `54483657` -- the run-time semantics.
- `cb7b22da` -- the deviations leave the design documents for the book.
- `d47c9d4b` -- the review's findings: two texts of the book, stale
  documents, and goldens for every form of asynchronous send, a hot one in
  every tier, the gaps of `Decimal` and the tuple, and a pattern never
  evaluated.

## The specification's bytecode (2026-11-24)

[specification.md](design/specification.md), "The third batch's
decision". The book's third batch, `docs/spec/bytecode.md`: a body's
fields, its registers -- the arguments, the thirteen header numbers, the
copied values, the temporaries, the vector and the scratch -- the
argument windows, the dead registers a callee leaves, the limits and the
call sites; every instruction on a page in the frame of the JVM
specification's chapter 6, its effect in steps that call the run-time
semantics' operations; and, both normative as the user decided, the wire
encoding an image carries and the eight-byte form the run loop executes.
Four tables of the chapter are held to the code by tests: the register
effects to `bytecode.rs`'s exhaustive matches, the wire tags to
`image/opcodes.rs` with every retired number, the wire layouts of every
instruction and literal to the bytes the encoder writes, and the
eight-byte forms to `CompactInstruction`'s variants, fields and widths.
The rules the image decoder checks on a body are numbered there, each
named by the tests that pin it. One runtime change came with it: the
decoder refuses a statement map whose range is backwards or leaves its
body, which it read unchecked.

- `6556a52d` -- the bytecode before the image format.
- `ec60fe9c` -- the plan.
- `7def8ddb` -- bodies, registers and the register effects.
- `ef1f0620`, `1554365d` -- the instructions.
- `9896a842` -- the wire encoding.
- `6da7cbfe` -- the eight-byte form.
- `e8ae93e1` -- the decoder's rules, and its refusal of a statement map
  leaving its body.

## The specification's image format (2026-11-26)

[specification.md](design/specification.md), "The fourth batch's
decisions". The book's fourth batch, `docs/spec/image-format.md`: the
encodings, the header and its fingerprint, the sections in their order,
the tags of fourteen spaces -- the header's flags, the graph's families,
the slot kinds, the module origins and versions, the shipped names'
kinds and the accessibilities -- and the structure of every section and
record; the rules the decoder checks on an image, numbered, among them
the module records' identities, the shipped names and the positions they
may stand in, the class, metaclass and frame records and the mirror;
the bounds of a load; and, normative as the user decided, the
operations *LoadImage* and *WriteImage* in numbered steps, what a
program observes after a load, and every refusal of the writer with its
text. Two tables are held to the code by tests: the tags to
`image/opcodes.rs` and `mixins::access_tag`, and the structure, walked
over images the encoder writes until every optional field has been
read. The bound of a rejected load is normative as a property, its
factors informative ([memory.md](design/memory.md), "The amplification
bound of a rejected load"). Writing the chapter showed that a decoded
image could make the process panic: a crafted `==` with no argument
reached `Object`'s identity leaf. As the user decided, the decoder now
refuses a send whose argument count is not its selector's
(`bytecode.verify.send-arity`), and a method record whose argument count
is not its selector's (`bytecode.verify.attachment`), both read off one
exhaustive `Instruction::sent_message` that both lowerings assert
against.

- `170295bd` -- the plan.
- `208bfe10` -- the header and the tags.
- `3650e5c5`, `8d74409f` -- the structure, and the `access` space.
- `ce80ac74`, `0597a2b0` -- the rules for the sections and the shipped
  names.
- `6be11e7c` -- the decoder refuses a send whose argument count is not
  its selector's.
- `89a82bc2`, `e1009d3b`, `dae3e998` -- the rules for the graph and the
  bounds, and the refusal of a method record whose argument count is not
  its selector's.
- `f09441eb`, `d0098111` -- *LoadImage*.
- `5108cdab`, `a9638c35`, `90a5be3c`, `4c1cdd85` -- *WriteImage* and
  every refusal of the writer.

## The specification's VM invariants (2026-11-27)

Plan: [specification-vm-invariants](superpowers/plans/2026-11-27-0004-specification-vm-invariants.md),
decided in seven decisions with the user on 2026-11-26
([specification.md](design/specification.md), "The fifth batch's
decisions"). Branch `feature/specification-vm-invariants`.

The book's fifth part, `docs/spec/vm-invariants.md`: a section of the terms
its rules are stated in, then 227 `vm.*` rules in eight sections -- the heap
and the collector, handles and the brand, activations and frames, the
compiler, dispatch and the caches, machine code, the VM mirror and the image
loader -- each naming no code, with a `Protects:` line linking the rules of
the first four parts it keeps true, and named by tests, by a detector of the
chapter's table (the stress modes, the debug build's checks, the compiler's
checks) or by an `Undetected:` line with its reason. `cargo xtask spec`
checks a `Protects:` that reaches no rule outside the invariants, a rule with
no test, no detector and no `Undetected:` line, a table of detectors that
lacks a row for a stress mode the gate runs, and a pointer in `CLAUDE.md`, a
document of `docs/` or a design document that names no rule; a `// spec:`
line may stand above a `fn` inside `for_each_lowering!`, and the rendered
book lists a rule's detectors beside its tests. The design documents and
`CLAUDE.md` point at a rule by its rule line in a code span, their own
statements of a rule shrunk to a sentence beside the pointer.

- `d1354a95` -- the decisions and the plan.
- `e8c86c05` -- the pointers' check.
- `28efa091`, `bc97dbe3` -- `Protects:`, the detectors and their check.
- `80a7c23a`, `12add4f5`, `58ce410f`, `6d2f2d5e` -- the chapter.
- `1de862e1`, `115d3651` -- the tests naming the rules.
- `95246d06` to `20e79fd2` -- the design documents and `CLAUDE.md` pointing at
  the rules.

## The complete install (2026-11-27)

Plan: [complete-install](superpowers/plans/2026-11-27-1554-complete-install.md),
batch A of the debugger's hot swap, its decisions taken with the user on
2026-11-22 and 2026-11-27
([liveness-and-reflection.md](design/liveness-and-reflection.md), "The
complete install", decisions 1 to 11). Branch `feature/complete-install`.

An install now changes everything a class declaration says, atomically.
`Mirrors>>installAtomically:` installs several `ClassDeclarationBuilder`s
as one, the builders of one module composing on one text, and a
builder's `install` is the install of itself alone, both through an
`Installer` and three VM-mirror rows that replace `installEdit:` --
`reflectionPrepareInstall:ifFail:`, `reflectionInstall:evaluateClause:epoch:ifFail:`
and `reflectionInstall:commitEpoch:superclasses:ifFail:` -- with an
install epoch that fails a commit whose world moved and a one-entry
cache of the last preparation that holds no handle. A header may change
the superclass and the `<:` clauses: the new clauses run as program code
for every class object the program reaches, two full collections
keeping dead ones out, in the order of the creation stamp every class
object now carries, and the commit re-parents each in place, migrating
its instances by field name; every class object has one layout of
twelve fields, so a declaration that gains or loses its body keeps its
class objects. Nested classes are added, replaced and removed through
the builder's `nestedClasses`; a removed one lives on obsolete, in a
tree of ids of its own that a full collection frees on its own, and an
image carries it as an obsolete tree. A class is renamed and its access
changed in place, a root's rename rewriting its `:module:`, and a
module's id and version change in place under its path, held to the
loader's rules. `ClassDeclarationBuilder fromSource:` declares a module
at run time, without a path (`ORIGIN_NONE`, origin tag 4). The install
vacates only the cache entries, cells and optimized copies naming an
application it re-applied, the copies found through a dependency index,
and the sixteenth stress mode, `NS_NEXT_STRESS_VERIFY_CACHES`, checks every
entry it kept against a fresh lookup. Thirty-one goldens under
`goldens/library/mirror-builder/` pin it, and the book's rules
`runtime.install`, `runtime.install.superclass`, `runtime.install.epoch`,
`runtime.install.module`, `image.load.obsolete`, `image.load.class-stamps`
and `vm.heap.obsolete-mixin-out-of-tree` state it.

- `e8d8d883`, `296b5001` -- the last decision and the plan.
- `d0754a2b` -- several builders through three rows.
- `63c065ac`, `6db8fddc` -- the scoped invalidation and its trace.
- `14aa3fe5`, `c265637a` -- the stress mode `VERIFY_CACHES`.
- `af9d8443`, `e5c8a886` -- renames, access changes and a module's identity.
- `ad29d10a`, `1f09ab1c` -- nested classes added, replaced and removed.
- `f3d3c3af` -- obsolete classes in an image.
- `33e92b95`, `2c02ef3a` -- a superclass change.
- `2de5442f`, `7cbad965` -- the creation stamp and one layout.
- `a1b4a7fd`, `2c486602` -- a module declared from source.

## Values under construction (2026-11-28)

Plan: [half-built-values](superpowers/plans/2026-11-28-1043-half-built-values.md),
its decisions taken with the user on 2026-11-28
([object-model.md](design/object-model.md), "A value object's four
conditions"). Branch `feature/half-built-values`.

§3.1.1 makes an object a value only once its slots "have been
initialized", and an instance of a value class is now no value until its
factory has returned. Its factory's allocation marks it under
construction -- bit 32 of a `FixedPointers` header, the bit a
`LargeInteger`'s sign takes, part of the header every application of a
class that inherits `Value` precomputes, so neither the interpreter's
allocation nor machine code's tests anything new -- and the factory's
new instruction `CompleteInstance`, after the initializer has returned,
clears it. A construction cut short by an unwind or an unhandled signal
never reaches it, so an instance it handed out stays under construction
while its class inherits from `Value`. While marked, it answers no
question whose answer depends on its state: `Value`'s own `=` and
`hash`, the derived ones, `==` and `identityHash` through them, and
`objectIsValue:` sent to it signal an `Error` naming the question and
its class -- `cannot compare an instance of Point: it is still under
construction, …` -- so an `Ephemeron`'s `key:` and a `WeakMap`'s
`at:put:` refuse it without a check of their own, while a value class
that declares its own `=` or `hash` decides for itself; a question
whose answer is fixed whatever its state is answered, so `nil = aPoint`
and `3 = aPoint` answer `false`, while a `Point` compared with it
signals (both decided with the user on 2026-11-28); storing it and
using it as an enclosing object stay allowed, so a value module builds
its nested values and two values can reach each other. An image
carries the mark as object-body tag 17,
`instance-under-construction`, refused for a class that does not inherit
`Value`; the install's migration keeps it and clears it where the class
is re-parented off `Value`. Seventeen goldens under `goldens/library/value/`
pin it, and the book's rules `semantics.value.under-construction`,
`runtime.value.equality`, `runtime.value.hash`, `runtime.value.is-value`,
`bytecode.instruction.complete-instance`, `image.verify.under-construction`
and `vm.heap.under-construction-only-on-value-instances` state it.

The walk of a value's derived equality, which gained the tests for an
instance under construction, measured Richards 3% slower in each of
three layouts, by its 366,000 `nil == anObject` a run, from one pinned
build per layout; `Value>>=`'s leaf now answers a pair whose receiver
is `nil`, `true` or `false` by identity before the walk, and Richards
runs 19.2% faster than on `master` (9.159 against 11.340 ms, three
pinned builds a side, every build of the branch below every build of
`master`) ([core-library.md](design/core-library.md), "`nil`, `true`
and `false` are answered by identity"). Over the sixteen Are We Fast
Yet programs and the seven micro sources the branch runs 0.94% faster
than `master` by the geometric mean, Richards and `bench_megamorphic`
(-2.9%) separated faster and no program separated slower.

A value's hash is defined over the first 4096 nodes of its breadth-first
unfolding, the sum masked to its low 60 bits after every node, and
`Value>>valueHashOfSlots` follows the same definition with a queue, so
the leaf and the method answer alike, a value whose state reaches
itself hashes, and equal rings of one and of two values hash alike
(decided with the user on 2026-11-28, option B). The slot readers
`valueEquals:` and `valueHashOfSlots` go through refuse a subject under
construction themselves.

Below the root, the walks answer only where they compute the node's own
`=` or `hash` -- `Value`'s, an immediate's, a number's, a String's or a
Symbol's of the kernel's own class, a class object's whose `=` is
`Behavior`'s or `Metaclass`'s -- and decline every other node, before
the tower or the class test could answer by its shape and before its
mark could refuse it, so that a slot whose class brings its own `=`
decides its pair, as `valueEquals:`'s send would. Where a value's class
side declares `==`, which `valueEquals:` sends to compare the classes,
the walk declines too, told by a flag of the metaclass's application
(`Heap::class_side_declares_identity`). The walks examine the pairs in
the methods' order, so a refusal and an unequal pair are met where the
methods meet them, and
`the_leaves_answer_as_the_methods_they_stand_for_over_every_shape`
holds them to `valueEquals:`, `behaviorEquals:` and `valueHashOfSlots`
over every pair of every shape.

- `62ec3fef` -- the plan.
- `cc798968` -- the mark and `CompleteInstance`.
- `148cf455` -- the value questions refused.
- `25693167` -- the mark in an image.
- `91b85ced` -- the mark through an install's migration.
- `93d200db` -- the reviews' findings.
- `80729e35`, `1126091f` -- this entry and the open work; the
  collection test in a debug build only.
- `c4896f47` -- the questions a value under construction answers, the
  refusal's wording and the final review's findings.
- `33993efb`, `03253464` -- this entry, and the install that leaves
  instances passing as values named next.
- `101e5af5` -- `nil`, `true` and `false` answered by identity.
- `0d9480f1`, `c113c82d`, `2495d67a`, `46c2a8fc` -- the re-reviews'
  residuals: a marked argument left to the walk by the constants'
  answer, and a slot pair with its own `=` neither refused for a mark
  nor answered by its shape.
- `52c75cec`, `dd4894c0` -- the rule for a branch's review findings in
  `CLAUDE.md` and its skill.
- `986f7d69` -- the walks answer as the methods they stand for, the
  class side's `==` a flag of its application, and the differential
  test.
- `9bef6051` -- a value's hash defined by its breadth-first unfolding.
- `950582c9` -- a slot reader's refusal names the receiver whose answer
  it refuses.
- `9e004cca` -- the final measurement.

## The install's value check (2026-11-29)

Plan: [install-value-check](superpowers/plans/2026-11-29-0123-install-value-check.md),
its decisions taken with the user on 2026-11-28 and 2026-11-29
([liveness-and-reflection.md](design/liveness-and-reflection.md), "A
MirrorBuilder and an atomic install"). Branch
`feature/install-value-check`.

An install no longer leaves an object passing as a value without being
one. Before its commit, `Mutator::commit_install` predicts every chain it
re-applies (`interpreter/install/prediction.rs`): the levels with their
keys and enclosing objects, and the chain's `ValueFacts`, which
`ValueFacts::over` derives for `apply_mixin` and the prediction alike. A
debug build asserts the prediction against what the commit built
(`vm.heap.install-prediction-matches-commit`). The value check
(`interpreter/install/values.rs`, `runtime.install.values`) judges every
instance of a re-applied class, and when some class or class object loses
value status every other value too, by the predicted state through
`is_a_value_in`. It refuses, atomically, on five routes decided with the
user -- a mutable slot in a value class that has instances, a class with
instances re-parented onto `Value` over an instance holding a non-value,
an `==` below `Value`, an enclosing object that is no value, and a value
whose slot holds an object that stops being one -- with four texts, each
naming the class and the reason. A class with instances re-parented onto
`Value` whose instances' slots all hold values makes them values; a class
without instances is refused nothing and has its verdict decided again,
and so has every class object the commit does not re-apply whose
enclosing objects' value status the install changes, superclasses first
(`redecide_every_value_class`). An instance whose construction is still
running when an install makes its class a value is marked under
construction (decided with the user on 2026-11-29): `=` and `hash` signal
until its factory returns, whose `CompleteInstance` clears the mark, the
running constructions found by the debugger's walk of the stack.

The walk meets dead objects, so a refusal could depend on the collector.
The commit row's failure answer says whether an object the space holds
decided the refusal, and
an Installer that collected nothing during the install serves a full
collection and commits once more with the same epoch, that answer final;
an install that passes pays nothing. The migration's refusal of an
instance the bulk forward cannot forward is retried the same way, since
the walk that finds it meets dead instances too. Goldens under
`goldens/library/mirror-builder/` and the install tests of
`interpreter/install.rs` pin each route, the instance under
construction, a re-parenting that drops the offending slot, two classes
made values together and a dead value that refuses nothing.

## Faster stress runs (2026-11-29)

Plan: [faster-stress-runs](superpowers/plans/2026-11-29-1615-faster-stress-runs.md),
decided with the user on 2026-11-29: the stress runs made faster without
changing what any test or stress mode checks. Branch
`feature/faster-stress-runs`.

A profile of the slowest stress tests (samply over the debug test
binaries) found a few costs behind the outliers, each removed:
`ns-runtime`'s test binaries allocate through mimalloc on x86_64 as the
shipped binaries do (the process heap was a third of the debugger's stop
reader's time); a stop answers an empty range of children without laying
the object out, and lays out, names and describes each application,
class and body once, every cache forgotten wherever the stop's world can
change (`StopValues::forget_cached`); a step's flood patches each body's
slots at once and its sweep restores them a body at once
(`EncodedBody::patch_all`, `restore_all`); the stress mode `MOVE_OBJECTS`
realigns byte objects in its forward walk rather than in a walk of its own; a
full collection reuses the id reclamation's buffers, and when it slides
nothing -- no young object, every old word live, no site slide -- skips
the walk that would rewrite every object's words to themselves, while
marking refuses, in a debug build, any word naming no object of the
space, the check that walk made.

Measured alone under their modes (debug builds): the PAUSE_DEBUGGER depth-limit
test 210 to 135 s, the STEP_DEBUGGER send-site test 124 to 0.7 s, the deep-chain
golden under PAUSE_DEBUGGER 52 to 0.7 s, the STEP_DEBUGGER depth-limit test 40
to 29 s, a MOVE_OBJECTS golden 60 to 49 s, `counting_loop` under COLLECT_HEAP
107 to 70 s. Over the whole stress group, each mode's summed test time fell 1 to
22% (PAUSE_DEBUGGER 2439 to 1894 s, STEP_DEBUGGER 2498 to 1971 s, CLEAR_CACHES
1507 to 1367 s, COLLECT_HEAP 3647 to 3594 s): the reference lowering is 30 to
63% of each mode's time and a few deep-recursion and long-loop tests still bound
each mode's wall time, both left to the work that moves the gates into the
pull request's CI (below, "The gates in the pull request's CI").

Wall time of the stress group's modes, each suite's own, before (the
group run that verified the unmigratable-instance fix) and after (this
branch's last run): COLLECT_HEAP 914 to 900 s, MOVE_OBJECTS 748 to 703 s,
STEP_DEBUGGER 843 to 664 s, COLLECT_NURSERY 722 to 732 s, PAUSE_DEBUGGER 818 to
633 s. The whole group's wall time did not fall: 903.5 s after, against 859 s in
the install value check's last run, since the longest suites bound it, the
suites share the machine's threads by `STRESS_SUITE_SECONDS`
(`xtask/src/main.rs`), left as measured before, and the runs vary with the
machine's load; round 2 measured the shares again.

The allocator in the test binaries met a defect of mimalloc 3.3.2, the
version crates.io's `mimalloc` 0.1.52 builds: on Windows its realloc reads
a null heap when a thread's first allocation shrinks, in place, a block
another thread allocated -- an access violation in the debugger's tests,
whose client thread collects frames a remote's thread built, and one the
shipped binaries' threaded DAP agent and MCP server were exposed to. The
workspace takes mimalloc's own Rust bindings from its repository at
`v3.7.1` instead (`docs/design/memory.md`, "The allocator of the Rust
side"); a pinned release build measured the boot of `hello.ns` 6.8 ms on
both and `parse-corpus` 68.1 against 66.1 ms.

## Faster stress runs, round 2 (2026-11-30)

Plan: [faster-stress-runs-2](superpowers/plans/2026-11-30-1000-faster-stress-runs-2.md):
the stress runs made faster again without changing what any test or
stress mode checks, from a second profile of where each mode's time
goes. Branch `feature/faster-stress-runs-2`.

The profile found a floor of about 400 s of summed test time in every
mode, the run without the JIT included, and a few costs behind each
mode's longer tests; each was removed:

- **The golden harness** found its goldens in two walks, a metadata call
  per entry and every `.toml` read for the ignored flag, at every test
  process's start. It now walks once, taking each entry's kind from the
  directory entry, and reads a golden's `.toml` only when a filter can
  select one of its trials (`crates/ns-cli/tests/common/mod.rs`,
  `any_selected`, which asks libtest-mimic's own filter). A short
  golden's test fell from 90 to 33 ms.
- **Vacating the caches** wrote every site's cell and every global row,
  vacant or not, through a temporary vector of 1,024 vacant rows. It now
  writes only the entries that hold something (`InlineCaches::invalidate`,
  `GlobalCache::clear`): a CLEAR_CACHES golden 27.6 to 16.0 s. A vacant entry's
  cell is vacant whole because every writer leaves it so, which the writers'
  audit established and `InlineCaches::verify_cells` checks under the
  COLLECT_NURSERY, COMPACT_CODE, COLLECT_HEAP and VERIFY_CACHES modes; a debug
  assertion reading each skipped cell back at every vacate was tried and
  removed, since it made the CLEAR_CACHES golden about four times as slow as the
  skip saves.
- **A stop's tables** -- the stop's layouts, names and bodies, the
  breakpoints' patches and the metadata cache -- hash with the VM's
  identity hasher instead of SipHash: STEP_DEBUGGER's `send_recursion_overflow`
  27.3 to 16.6 s, PAUSE_DEBUGGER's 28.4 to 18.2 s.
- **The optimizer's liveness** tested every bit of every word of a value
  set and rebuilt its fixed point each round. It now iterates the set
  bits, reaches the live-in fixed point a word at a time, joins a block's
  entry bindings again only when a way in changed, finds the intervals
  once per compile -- `verify_allocation` replaying over the intervals
  the allocation was made over -- and, in a debug build, finds the
  registers held at every position in one sweep:
  `every_inlined_allocation_verifies` 17.1 to 7.5 s,
  `positions_ascend_and_cover_the_code` 9.7 to 3.4 s; the set bits, the
  fixed point and the entry bindings make every optimizing compile of a
  release build faster too. The intervals and the held registers
  are held to the old computations, kept in their tests as oracles.
- **The resolver** compared each of an activation's names with every
  earlier one; it now finds a duplicate in one pass:
  `a_factory_of_more_parameters_than_registers_raises_the_too_large_error`
  10.0 to 0.18 s.
- **The remembered set's and the cells' verifications** check the same
  at a fraction of the cost: the remembered set's entries sorted instead
  of two SipHash sets, an unremembered old object's words tested by
  content first and its pointer ranges built only where a word could
  name a young object, and the entries proved to be the remembered
  headers by their count; the cells compared a row at a time, and the
  code zone's check of cells naming a twin made in the cells' own walk.
  A COLLECT_NURSERY golden 56.8 to 26.1 s, a COMPACT_CODE golden 19.2 to 17.6 s.
- **A mixin** kept a deep copy of its declaration, nested declarations
  included, so a module of nesting depth *d* copied each nested class
  *d* + 1 times. It now keeps only its declaration's header -- name,
  factory pattern, superclass clause and `<:` clauses
  (`DeclarationHeader`, `mixin.rs`) -- and nothing of its module
  ([object-model.md](design/object-model.md)): a reference-lowered boot
  of `hello.ns` 34.8 to 32.5 ms in a debug build.
- **The unreached list** (`xtask/unreached-tests.txt`) was measured
  afresh: 18 more tests, of both rounds, read no runtime switch and stay
  out of the stress runs (20 on the branch, with the golden harness's
  two).

Over the whole stress group (`cargo xtask gates end-of-batch`), each
mode's summed test time and wall time in seconds now: PATCH_STATEMENTS 555/278,
CLEAR_CACHES 722/361, COLLECT_HEAP 2969/744, FORCE_DEOPTS 404/404, EXIT_LOOPS
366/367, VERIFY_CACHES 403/403, DISCARD_OPTIMIZED 532/267, COMPILE_EARLY
392/392, MOVE_OBJECTS 1577/526, NO_JIT 380/381, OPTIMIZE_EARLY 401/401,
PAUSE_DEBUGGER 1117/374, COLLECT_NURSERY 1162/388, STEP_DEBUGGER 1144/386,
SUSPEND_FRAMES 495/248, WIDEN_INSTRUCTIONS 562/282, COMPACT_CODE 1140/573.
Against round 1's last run, summed: PAUSE_DEBUGGER 1894 to 1117 s, STEP_DEBUGGER
1971 to 1144 s, CLEAR_CACHES 1367 to 722 s, COLLECT_HEAP 3594 to 2969 s; wall:
COLLECT_HEAP 900 to 744 s, MOVE_OBJECTS 703 to 526 s, STEP_DEBUGGER 664 to 386
s, COLLECT_NURSERY 732 to 388 s, PAUSE_DEBUGGER 633 to 374 s. The group's wall
time fell from 903.5 to 747.5 s, COLLECT_HEAP the last mode to end, bound by
`a_long_chain_of_futures_resolves_without_recursing_per_link` under the
reference lowering, 222 s. Each mode runs 4,235 tests, WIDEN_INSTRUCTIONS 6,255;
part of the drop is the 18 tests the unreached list now leaves out.

The suites share the machine's threads by their measured lengths
(`STRESS_SUITE_SECONDS`, `xtask/src/main.rs`), whose weights dated from
2026-11-15 and gave COLLECT_HEAP 4 threads, COMPACT_CODE 2, MOVE_OBJECTS 3;
taken afresh from those summed times, COLLECT_HEAP takes 6, COMPACT_CODE 3 and
PATCH_STATEMENTS, DISCARD_OPTIMIZED and SUSPEND_FRAMES 1 each, and the group's
wall time fell again, from 747.5 to 561.1 s, the suites ending between 301 s
(WIDEN_INSTRUCTIONS) and 558 s (COLLECT_HEAP).

The ways to make the runs faster that change what is built or checked
went to the user (2026-11-30): the stress runs at a pull request take the
optimized lowering only and the nightly run both, with the gates' move
into the CI; `opt-level = 2` is measured in the CI first; the
reference-lowered artifact stays open; `MOVE_OBJECTS` and `COLLECT_NURSERY`'s
pacing floor stays at 2,000 ([memory.md](design/memory.md);  [the issues](issues/README.md)).

## The gates in the pull request's CI (2026-11-30)

Plan: [ci-gates](superpowers/plans/2026-11-30-1341-ci-gates.md): the
gates of the end of a batch moved from the development machine into the
pull request's CI, so that the machine stays free and none of them can be
skipped by hand. Branch `feature/ci-gates`, PR #14. The user decided each
part on 2026-11-30, after two measuring runs on the pull request.

- **Where each gate runs** (`CLAUDE.md`, "The gates";
  `docs/design/README.md`, "The gates in the CI"): locally the commit gate
  and `analyzer` and `memory`; on every push and pull request the commit
  gate on Linux, Windows and macOS, its formatting, specification book
  and corpus parse on Linux alone; on a pull request that changes the
  runtime -- a path under `.github/runtime-paths.txt`, which
  `xtask/src/runtime_paths.rs` holds to the crates `ns-next` is built
  from -- the stress runs, `images`, `caches`, `benchmarks`,
  `release-checks` and `codegen` on Linux; on one that changes the plugin
  `plugin-verification`; every night that `master` changed the stress runs
  on Linux, macOS and Windows and `release-checks` on macOS. Each xtask
  step is a step of its job's log, each job timed out at about three
  times its measured length.
- **The lowerings**: `cargo xtask gates stress-optimized` runs the stress
  group without each suite's reference-lowered halves, 2,093 of 8,685
  tests; the pull request runs it, the night the whole `stress` group.
- **The archive** (`xtask/src/archive.rs`): `cargo xtask archive <file>`
  builds the suites once into a nextest archive, and `cargo xtask gates
  ... --archive <file>` runs a group's nextest steps and `run-corpus` from
  it, extracted over the checkout's `target/` -- a test names what it
  starts by the paths cargo built it with -- refusing a step that would
  build. The build was most of every stress job: on Windows about ten of
  thirteen minutes. A pull request's stress jobs went from 6.5-18 minutes
  each to at most 10, the night's Windows jobs from 15-30 to 2-34.
- **The build**: every workflow builds with line tables only, a quarter
  off rebuilding the workspace and linking its tests (Linux 4.0 to 3.0
  minutes, Windows 6.2 to 4.8); `rust-lld` linked slower than `link.exe`
  on Windows and was dropped. The plugin's tests built `ns-next` with
  `cargo build -p`, which resolved `windows-sys` without the
  dev-dependencies' features and rebuilt the runtime after the suite,
  four to nine minutes of every commit gate on Windows and macOS though
  the tests themselves came from Gradle's build cache; they build as the
  suite does now (`cargo build --workspace --tests`).
- **Measured on PR #14**: a pull request's checks about 32 minutes, the
  commit gate on macOS the longest; a night's 56 jobs 54 minutes.

Open beside it ([the issues](issues/README.md)): the dev profile at `opt-level = 2`, measurable in
the CI now, and a reference-lowered shipped artifact in debug builds.

## `Message` to Primordial Soup's protocol (2026-12-01)

Branch `feature/message-factories`, PR #16. A trial run of Primordial
Soup's own Minitest and test suites on ns-next found what kept Minitest
from running and what the kernel's suites fail on; the user decided each
point.

- **`Message`** ([core-library.md](design/core-library.md),
  "Exceptions"): immutable, so that a `doesNotUnderstand:` handler cannot
  change the message `Object>>doesNotUnderstand:` sends again when
  resumed, made by its primary factory `selector:arguments:`, which holds
  a String selector as its Symbol, as the canonical implementation's
  does, arguments given in a Collection as a new Array and nil as `{}`;
  `Message selector:` for a unary one, beyond Primordial Soup's API.
  `MessageNotUnderstood receiver:message:` beside it.
- **The wrong number of arguments**: `Message>>sendTo:`'s leaf handed the
  arguments on uncounted, and only a method written in Newspeak counted
  them, so `#at:put:` with one argument stored nil and `#+` with two
  dropped one, at exit status 0. The leaf compares the count with the
  selector's arity first and sends a mismatch to `doesNotUnderstand:`, as
  Primordial Soup does (`r[runtime.message-send]`).
- **`IndexedCollection`**: handed out by `platform kernel` and `platform
  collections`, so that a program's collection applies the sequence
  protocol over `Collection` rather than subclassing `Array`; an image may
  name it as a value and a superclass.
- **No class over a metaclass** (§3.2): a superclass clause answering a
  metaclass is refused when the class is made and when an install
  evaluates it (`r[semantics.class.metaclass-not-subclassed]`); before, the
  class was made and only its instantiation failed.
- **Kept as decided**: a `ByteArray`'s searches take an integer as an
  element, where Primordial Soup refuses one; a subclass of `Array`,
  `ByteArray` or `String` is allowed and holds no elements, which the
  specification does not forbid.

The rest of the trial run followed on branch `feature/radix-minus-hint`,
PR #17: the language server warns at `-16r12`, whose sign the
specification writes after the `r`; an `on:do:` naming no class is passed
by, and an `on:do:` catches by its exception class alone, `Class>>handles:`
gone ([core-library.md](design/core-library.md), "A handler catches by its
class alone"). The differences from Primordial Soup its suites see are
listed with their decisions ([core-library.md](design/core-library.md),
"Where Primordial Soup's own tests see a difference"); running the suites
as a gate was dropped with `docs/RUNTIME-COMPARISON.md`'s entry for it
(decided with the user on 2026-12-01).

## Effect classes and the checked hover (2026-12-02)

Plan: [mirror-effect-classes](superpowers/plans/2026-12-02-0127-mirror-effect-classes.md).
Branch `feature/mirror-effect-classes`. The topic came from
`docs/RUNTIME-COMPARISON.md`, whose entry it closes; the user decided its
scope on 2026-12-02: the effect classes and the hover, every other
evaluation unchecked.

- **The effect classes** ([core-library.md](design/core-library.md), "The
  VM mirror is the whole Rust boundary"; `r[vm.mirror.effect-classified]`):
  every row of the VM mirror carries the most its leaf may do, decided
  from the leaf's code by one exhaustive match over every primitive
  family and variant (`builtins/effect.rs`), a send to the mirror object
  taking its row's class; 122 rows pure, 68 heap read, 57 heap write, 18
  control, 8 reflective, 2 input, 2 output, 1 resource, pinned row by row
  against a table written apart from the code
  (`tests/mirror_effects.rs`).
- **The checked run loop** ([execution.md](design/execution.md), "The
  checked run loop"): `run_stretch`, `run_wide` and the send path take a
  `const CHECKED`, the checked copy entering no machine code; the
  program's `vm::run` holds no test of the mode, which the cold
  safepoint reads, and the codegen budgets hold unchanged.
- **What a checked evaluation refuses** ([debugger.md](design/debugger.md),
  "Evaluation", "Checked"; `r[vm.activation.evaluation-checked]`): a
  write to an object made before its allocation marks -- by an
  instruction, a setter, a leaf, a lazy slot's first value or a nested
  class's first object -- or to a program activation's registers; an
  output, reflective or resource row; a first identity hash for a
  program object, its own objects drawing from a descending counter of
  the evaluations' own; and a collection or scavenge, which no checked
  evaluation lets run, the moving stress modes leaving its safepoints
  out. A refusal ends it as an abort does, its error `the evaluation
  would change the program: ` and what, the program's selector named.
- **The hover**: the DAP agent evaluates an `evaluate` of the context
  `hover` checked and every other context, and the MCP server's
  `debug_evaluate`, unchecked; the plugin's value hint sends the context
  `hover`, the Evaluate dialog and the watches none
  ([debugger.md](design/debugger.md), "Launching, the start and the
  end", "The JetBrains plugin").
- **The hover's expression**: the language server's
  `newspeak/expressionAt` (`expression_at.rs`) answers the expression
  under the pointer from the AST -- a selector with its receiver, a
  keyword send whole, a cascade's later message only on a temporary, a
  parameter or a private slot -- and the scope whose names it reads; the
  plugin shows a hint only where the stopped frame sees that scope, and
  none without the server ([editor-support.md](design/editor-support.md),
  "The hover's expression").
- **The boot path invisible to a run**: a run behaves alike whether the
  embedded shipped code was decoded or the shipped source compiled --
  the stress modes paced by live symbols, their schedules restarted at
  the boot's end, `NS_NEXT_COMPILE_SHIPPED=1` forcing the compiled boot
  in a debug build -- but for the global cache's group placement
  (`vm.compiler.boot-path-invisible`; [core-library.md](design/core-library.md),
  "The embedded shipped code").
- **A writer let go is finished**: the DAP agent finishes the writer of
  a session that ended before the program, so a `disconnect`'s response
  is written before the process ends ([debugger.md](design/debugger.md),
  "Launching, the start and the end").

## The profile of what leaves machine code (2026-12-03)

Plan: [exit-profile](superpowers/plans/2026-12-02-2231-exit-profile.md).
Branch `feature/exit-profile`. The topic came from
`docs/RUNTIME-COMPARISON.md`, whose entry it closes; the user decided
its five questions on 2026-12-02 ([developer-tool.md](design/developer-tool.md),
decisions 40 to 44).

- **The table and the machine code's counts**
  ([developer-tool.md](design/developer-tool.md), "The profile"): the
  category `profile`, a table in the JIT's state while it is on, keyed
  by kind, call site and receiver application, its bodies held weakly
  and named at a flush, its receivers named before a collection
  reclaims their ids; every leaf call, every exit and every refused
  push counted, the miss leaf's refusals by reason and the stub that
  refused a push read from the site's cell; machine code the same byte
  for byte, handed a second table of counting leaves at its entry, each
  counting around a call of the plain leaf, which holds nothing of the
  profile (`r[vm.machine.tracing-changes-nothing]`).
- **The interpreter's sends** ([execution.md](design/execution.md), "The
  checked run loop"): the run loop's mode a type, `Plain`, `Checked` or
  `Counting`, `vm::run` handing a whole host run to `run_counting`
  while the profile is on; each send counted by what decided it -- a
  cache hit, a polymorphic or global hit, a miss, a primitive, a mirror
  leaf, a call into machine code -- and each push by its body's state
  (`interpreter/counting.rs`); no debugger evaluation counted.
- **The outputs**: `[profile]` lines on standard error, the trace
  file's records, `debug_trace`'s `profile` and `profile-sites` lists,
  `debug_trace_method`'s `profile` part and `debug_trace_events` by way
  ([debugger.md](design/debugger.md), "The MCP server"); the plugin's
  Profile tab, `counted <n>` in the send hints and "Show in Profile",
  the records kept out of the Events tab.
- **What it costs**: off, within noise of `master` on the Are We Fast
  Yet programs and the micro sources once the counting leaves were a
  table of their own -- a test in each leaf had cost DeltaBlue 1.0% to
  2.1% --, Json within about 1% on a spread across sittings and
  Richards within about 0.5% on a spread across layouts, each straddling
  zero, on leaves that are `master`'s instruction for instruction; the
  `codegen` gate holds the plain leaves to calling none of their inner
  functions; on, CD runs 2.3 times and Richards 3.4 times slower
  ([developer-tool.md](design/developer-tool.md), "What it costs").
- **The first readings** ([the issues](issues/README.md), the three unexplained measurements): most of CD's sends are made by the
  interpreter, many in bodies whose machine code was abandoned;
  Richards leaves machine code almost only for `nil == x` through a
  mirror method leaf; Splay for its initializers, `String`'s `,` and
  `nil = x`.

## The profile's findings (2026-12-06)

Plan: [profile-findings](superpowers/plans/2026-12-03-1000-profile-findings.md).
Branch `feature/profile-findings`. The causes the `profile` category
found for what leaves machine code in CD, Richards, Splay, Havlak,
DeltaBlue, Json, NBody and Mandelbrot, removed in the user's order of
2026-12-03, with what their reviews and measurements added; the user's
decisions are recorded in each task's note of the plan and in the
design sections named.

- **The guarded nested-class stub** ([execution.md](design/execution.md),
  "Sends, returns and the exit that materializes"): a private or `super`
  chain's nested-class accessor in machine code, its cell carrying the
  guard the entry recorded above the chain start, so that CD's private
  classes, which their siblings name by implicit-receiver sends, are no
  longer refused: 174,835 refused calls and 3,657 abandoned bodies an
  iteration before it, none after.
- **Row stubs and their nodes** (the same section; "Inlining"):
  `value:sameAs:ifFail:` (`nil`, `true` and `false`'s `=`),
  `object:identicalTo:ifFail:`, `symbol:equals:ifFail:`, an Array's and a
  String's `size`, a String's `at:`, and the `SmallInteger` rows of
  `bitAnd:`, `bitOr:`, `bitXor:`, `<<`, `>>`, `\` and `abs`, each
  answering what its row's leaf answers for the cases it takes and going
  on to the leaf for every other (`vm.machine.row-stub-as-leaf`); the
  optimizing tier expresses the same rows as nodes through the stubs'
  idioms.
- **The initializer cell** ([dispatch.md](design/dispatch.md), "The
  initializer cell"): each initializer instruction's decision recorded
  at a call site of its own, keyed by the application of the class object
  it starts at -- one compare for a regular application, for an irregular
  one a walk of the levels its decision read, word by word, of any
  length --, up to four records and megamorphic past them, a record that
  verified its `<:` clauses letting the prologue skip their checks
  (`vm.dispatch.clause-checks-skipped-only-when-verified`), every cell
  vacated at an install.
- **Each literal's object made once** ([memory.md](design/memory.md),
  "The literal table"): a String, Symbol, `LargeInteger` or boxed `Float`
  literal made at its first evaluation into a row of its body's, the rows
  living with the body (`vm.heap.literal-rows-live-with-body`), machine
  code loading the row; a checked evaluation makes it afresh.
- **Blocks with temporaries inlined** ([execution.md](design/execution.md),
  "Inlined blocks with temporaries", "Splitting a block at its fallback
  paths"): a parameterless block with temporaries inlined as control flow,
  its temporaries fresh at every evaluation, a captured one in a vector
  made afresh (`vm.compiler.inlined-temporaries-fresh`), and a block with
  a fallback path split, the Boolean path in registers and the fallback's
  tail duplicated with the temporaries boxed
  (`vm.compiler.inlined-temporaries-split`); the debugger names the
  inlined temporaries, and every body's statement records are held to
  the declaration's text, parsed again ([debugger.md](design/debugger.md),
  "Compiling the metadata again").
- **The supertype display** ([object-model.md](design/object-model.md),
  "The display"): every application's ancestors at the first thirty-two
  depths inline in its row of the application id table and Myers' jump
  pointers past them, so that the level check of an initializer's push
  is one compare in the interpreter and in machine code, the chain of
  class objects held to the chain of applications
  (`vm.dispatch.class-chain-is-application-chain`).
- **The cage** ([memory.md](design/memory.md), "The cage"): every region
  machine code reads by address at a fixed offset of one 128 GiB
  reservation, its base drawn from the operating system's random source,
  the machine words, the entry block and eden's cursor in its words page
  (`vm.heap.fixed-layout`), after a processor's store-to-load predictor
  was found to make D40 2.8 times slower at some relative placements of
  the activation stack and the application id table.
- **On-stack replacement into optimized code**
  ([execution.md](design/execution.md), "On-stack replacement into
  optimized code"; decided with the user on 2026-12-05 for Mandelbrot,
  which the final measurement found 5.2% slower at three iterations when
  its loops, inlined, ran in a body sent once): a frame at a loop's
  backward jump switches into its body's normal optimized copy at the
  poll of the loop's head, once a check in Rust holds every fact the code
  past the poll assumes, read off the compile
  (`vm.machine.switch-into-optimized-code`); a refusal is no trap, traced
  and counted, and one for a reason that lasts as long as the frames --
  another scope chain, receiver class or feedback base, a reified frame,
  an eliminated block, no poll -- asks for the recompile walk instead;
  the seventeenth stress mode, `NS_NEXT_STRESS_REENTER_LOOPS`.
- **Optimized code makes its own frame's object**
  ([execution.md](design/execution.md), under that title): a copy whose code
  makes a block of its body's own scope makes the frame object the block
  names, shares it among the activation's blocks and ends it at its returns
  (`vm.machine.reify-only-in-twin`), and a frame reified before enters that
  copy at a loop's head. It took the place of a second optimizing compile of
  the body for reified frames. The registers a block names by reference live
  in their frame words at every call of such a copy, every other register as
  in a copy that makes no block; a copy without such a block pays nothing,
  and takes in no reified frame, which waits in baseline code without an
  exit.
- **The inlined blocks' lifetimes** ([compiler.md](design/compiler.md),
  "Control-flow inlining"; [memory.md](design/memory.md), "What the
  collector traces"): the final review found a loop keeping the last
  turn's temporaries alive where the reference lowering's returned
  activations keep none. Each body now records, for every lowering of a
  block with temporaries, the stretches over which its registers live
  (`bytecode.register.inlined-lifetimes`); outside them they are dead as
  a callee's leftovers are -- the collector's pre-pass drops them, a
  suspension and the debugger take nothing from them, a returned frame
  keeps none in its frame object and a poll's entry reads none back --
  and the leftover analysis refuses a body that reads one where it may
  have been dropped, a debug build's every compiled body and the
  decoder's every image body (`bytecode.verify.inlined-lifetimes`). A
  body record carries them, so the image's code kind tags 5 to 8 were
  retired for 9 to 12 and the embedded shipped code is format 8.
- **What the final review found besides**: the protective-copy walk
  missed an inlined block's temporaries' initializers, so that an operand
  read before a loop whose temporary's initializer assigned it answered
  the new value under the optimized lowering
  (`vm.compiler.value-register`); a host's class setter left the
  initializer cells naming the chain as it was until an install, now
  vacated by the end of the host's entry; and a cage region the system
  did not take back whole was freed all the same in a release build, now
  kept claimed until the cage is released, Windows' release finding
  every allocation in the cage (`vm.heap.fixed-layout`).
- **What it moved** ([execution.md](design/execution.md), "What the
  profile's findings moved"): CD 87.6%, Sieve 76.1%, DeltaBlue 72.5%,
  Richards 67.2%, Havlak 56.6% and Json 49.2% faster, -48.6% over the
  sixteen Are We Fast Yet programs and -41.8% over the twenty-four
  sources, nothing separated slower; CD 2.9 times CPython's score of
  2026-11-10, which it was 0.4 times of. Measured again after the inlined
  lifetimes, the geometric mean over twenty-five sources moved +0.18%,
  CD 2.2% slower on optimized code otherwise instruction for instruction
  the same: the code zone's placement lottery, which aligning every body
  to 64 bytes levels; decided with the user on 2026-12-06 to merge and
  make a placement policy for the code zone the next batch.
- **Left open** ([the issues](issues/README.md)): the code zone's
  placement policy, next; the exit-budget rule, implemented and
  reverted, behind a call into an interpreted callee as a transition;
  `Array new:` and `String`'s `,` through leaves; the optimizing tier
  inlining no factory or initializer; a reified frame never folded into
  a caller's copy; and the smaller leaves the readings still show.

## The open work as issue files (2026-12-06)

Plan: [open-work-as-issue-files](superpowers/plans/2026-12-06-1830-open-work-as-issue-files.md).
Branch `feature/open-work-issues`. Everything `docs/OPEN-WORK.md` listed
beside "Next" became an issue file, its full text kept, decided with the
user on 2026-12-06 (the plan's decisions).

- **408 issue files** under `docs/issues/`, `<four digits>-<slug>.md`,
  each with a header of title, kind, areas, priority, status, the date it
  was opened, its origin and related issues, and its full text; a closed
  issue's file stays, its header saying when and by what it was closed
  ([issues/README.md](issues/README.md)).
- **`cargo xtask issues`** writes the index of the open issues into
  `docs/issues/README.md`, and the commit gate's step `issues` (`--check`)
  holds every header -- its dates ones the calendar has, `closed` no
  earlier than `opened` --, every body's `###` headings to its kind's and
  its prose to 80 columns, every fence to a close, every number and link
  to an issue, every path to an issue in a file git does not ignore,
  every `Open:` paragraph to open issues and every open issue to a link
  from a document outside `docs/issues/`
  ([design/README.md](design/README.md), "Gates").
- **Issue 260 is closed**: the user confirmed road step 4's six
  constants as chosen on 2026-12-06. **Issues 404 to 408** are the
  migration's own, what the design documents left open with no item of
  the former list: no debugger golden scripting a session against its
  expected stops (404); no test installing from inside a clause of a
  creation in progress (405) or re-parenting a class onto or off a
  builtin with a native representation (406); no answer of the DAP
  agent's to `breakpointLocations` (407); and no pause of a run by
  Ctrl-C through the poll words (408).
- **The road** moved into [ROADMAP.md](ROADMAP.md), each step with its
  goal and reason, a built one pointing at its milestone, an open one
  naming its issues; `docs/OPEN-WORK.md` keeps only "Next", which names
  its issues.
- **The design documents** describe what is built: every `Planned:`
  section's text moved into its issue, a design decided with the user but
  not built staying in its document, saying so and naming its issue, a
  section built in part opening with **Partial:**, and each mechanism names its open issues in an `Open:`
  paragraph ([design/README.md](design/README.md), "How to read these
  documents"); every pointer at the open work, in the documents and in
  the code's comments, names the issue.
- **The skills** `filing-an-issue`, `finishing-a-batch`,
  `handling-review-findings` and `briefing-subagents` file, work on and
  close an issue as a file, and a pull request names the issues it opens
  and closes.

## The allocating row stubs (2026-12-07)

Plan: [allocating-row-stubs](superpowers/plans/2026-12-07-0900-allocating-row-stubs.md).
Branch `feature/allocating-row-stubs`. `Array new:` and `String`'s `,`,
the largest counts of calls leaving machine code after the profile's
findings, taken into machine code by the user's decisions E1 to E6 of
2026-12-06 and 2026-12-07 (the plan's decisions).

- **A builtin class's accessor in machine code**
  ([execution.md](design/execution.md), "Sends, returns and the exit that
  materializes", "Inlining"): every builtin class's class word among the
  machine words (`BuiltinClassWord`), written with the builtin classes
  and rewritten after every mover (`vm.machine.class-words-rewritten`),
  the words `ArrayClass` and `FloatClass` giving way to it; a stub of its
  own per builtin class's accessor in place of the leaf stub, and
  `Node::BuiltinClass` in optimized code.
- **`Array new:` in a row stub and a node** ("Floats in machine code",
  "Inlining"): `RowStub::ArrayNew` allocates in eden an `Array` of a
  `SmallInteger` size from 0 to 253, every element `nil`, when the
  receiver is the kernel's `Array` itself, through
  `MacroAssembler::allocate_nil_array`, which optimized code's
  `Node::NewArray` runs too, its declines traps; every other receiver
  and size and an eden without room go on to the row's leaf
  (`vm.machine.row-stub-as-leaf`).
- **A full eden is an exit, not a trap** (decided with the user, E7;
  execution.md, "Speculation"): `Node::NewArray` and the box of
  `Node::FloatOperation` and of an `IntegerBinary`'s mixed operation
  leave optimized code for a full eden by `ExitKind::EdenFull`, which
  sets no trapped bit and counts against no trap or exit budget, so the
  copy is entered again as it was; `Node::FloatOperation`'s fallback,
  never set, is gone.
- **`String`'s `,` in a row stub** (the same section):
  `RowStub::StringConcatenate` concatenates a String's or a Symbol's `,`
  with a string of any of the four width combinations whose result holds
  at most 253 words, its loops inline (`copy_units`); optimized code
  sends `,` through its cell to the stub.
- **What it moved** ([execution.md](design/execution.md), "What the
  profile's findings moved"), measured at `0bbefcf8`: Storage 66.6%,
  the Splay driver 39.4%, Havlak 13.4%, DeltaBlue 12.9% and CD 6.3%
  faster, and a loop allocating an `Array` a turn in its optimized copy
  75.0%, leaving the copy at each of its 193 full edens and switching
  back at the loop's head; three builds a side, every round separated.
  One iteration's calls of both leaves at `Array new:` fall from 5,459
  to none in Storage, from 108,219 to 99 in DeltaBlue, from 106,950 to
  508 in CD and from 737,276 to 1,336 in Havlak, the Splay driver's 5.6
  million `,`s to 74.
- **A decline seen at a site is feedback** ([execution.md](design/execution.md),
  "Speculation"): the cold path that decides an `Array new:` -- the
  interpreter's send and the row stub's fallback -- records
  a class or a size the inlined allocation does not take in the site's
  declined bit, and the plan sends `new:` there. DeltaBlue's leaf stub
  calls in one iteration fall from 232,266 to `master`'s 139,462, the
  `Plan` copy of `Vector>>append:` no longer retired at its inlined
  `growTo:`'s first size past 253. Issues 83 and 84 are closed, and
  issue 69 no longer names a builtin class's accessor.
- **Left open** ([the issues](issues/README.md)): an `Array new:` past
  253 elements and every allocation with eden full through the leaf; the
  leaf stub's slot reads on a subclass's receiver, DeltaBlue's `Plan`,
  and the other sends issues 15 and 86 name.

## Copies across a reclamation, and a trap's repeat per copy (2026-12-07)

Branch `feature/copies-across-reclamation`, no plan: issues 414 and 412,
the performance issues the allocating row stubs left.

- **A copy whose key lives keeps what it relied on**
  ([execution.md](design/execution.md), "Invalidation";
  [object-model.md](design/object-model.md), "An application has two
  ids"; decided with the user 2026-12-07, the fixpoint after the final
  review): once a live customized copy's receiver and entered
  application live, a full collection counts every application the copy
  relied on live too, until no further key comes alive
  (`jit::copied_applications`). Havlak's `Dictionary` copies, keyed by
  `IdentityDictionary`, whose type-case arms test the guard of
  `IdentityEntry`'s application, made per dictionary, were freed by
  each of its full collections and compiled again; the next dictionary
  now finds the application in the application cache under its old id.
  A copy never roots its own key, so a dropped module with optimized
  code is reclaimed, unless a copy whose key lives tested one of its
  classes in a type-case, which keeps it until the copy is freed.
- **A trap is a repeat only where its own copy trapped before**
  ([execution.md](design/execution.md), "Guards and traps"): each
  installed copy keeps the sites it trapped at
  (`InstalledBody::trapped_sites`), since the site's trapped bit is shared
  by every copy of the body or inlining it.
- **What it moved** ([execution.md](design/execution.md), "What keeping
  the copies' applications moved"), three builds a side: Havlak 8.8%
  faster, the builds apart, the twenty-five sources' geometric mean
  0.52% faster; no other Are We Fast Yet program frees a copy, traps or retires
  differently but CD, one trap more. Issues 412 and 414 are closed.

## Unboxed floats, road step 9's fifth stage (2026-12-08)

Plan: [unboxed-floats](superpowers/plans/2026-12-07-2322-unboxed-floats.md).
Branch `feature/numbers-unboxed`. Designed with the user on 2026-12-07 in
seven decisions and an eighth on 2026-12-08 ([execution.md](design/execution.md),
"The optimizing JIT", "Numbers"); issue 46 is closed.

- **Every NaN object is the canonical NaN** (decision 7): `Mutator::new_float`
  and machine code's box write `0x7FF8000000000000` for every NaN, so no tier,
  platform or libm leaf shows a payload; issue 220 is closed.
- **The host's float registers saved at the entry into machine code**
  (decision 4): the entry, call and closure call stubs save Win64's `xmm6` to
  `xmm15` and AArch64's `d8` to `d15`, so every float register is
  caller-saved in machine code (`vm.machine.host-float-registers-preserved`);
  measured at no cost ("What saving the host's float registers moved").
- **Representations** (decisions 1 to 3): every optimized value tagged or
  `Float64`, chosen by `represent::choose_representations` -- float
  operations and `Float` constants define `Float64`s, a phi is one where
  every input is, a loop's tagged entry input checked once before the loop,
  a trapped entry recorded per loop so that the next copy leaves it tagged,
  type-cases on a `Float64` folded, a `Float64` tagged lazily at its first
  use that needs a word -- each step verified (`verify::check_representations`).
  `SmallInteger`s stay tagged.
- **Float registers and the raw area** (decisions 4 to 6): the linear scan's
  float register class; `Node::FloatOperation` on raw registers; a `Float64`
  live across an interrupt point kept in its frame's raw area on the native
  stack below its return address (`vm.machine.raw-area`), the graph repaired
  where it lives across a frame node; the exit's walk copies each area and
  boxes its values into the frame words; a poll's entry and the switch at a
  loop's head decode them again.
- **The shadow** (decision 8): a `Float64` keeps its tagged word in its
  frame words, so that no tagging and no exit boxes a `Float` the program
  has seen twice -- found through a `Float` a `WeakArray` held
  (`vm.machine.float-shadow`).
- **Differential tests** (`tests/number_differential.rs`): 240 generated
  methods over `SmallInteger`, `LargeInteger`, `SmallFloat64` and boxed
  `Float` at the representations' bounds, 60 of loop-carried `Float`s and
  80 probes in the shapes the reviews' probes found wrong results in,
  optimized and interpreted -- two modules, one holding an instance of
  each of the four shapes, which fails the run with that fix taken
  out -- and a sweep of thousands of probes with
  `NS_NEXT_DIFFERENTIAL_SWEEP`.
- **A copy computing no `Float` pays nothing** for them: the first
  measurement found integer programs 2 to 11% slower in compile time, the
  representations pass costing as much as building the graph; a graph
  without a `Float64` is now left as built and allocated over no float
  register.
- **What it moved** ([execution.md](design/execution.md), "What unboxed
  floats moved"), at `1a8bf036` against `master`, three builds a side,
  ten rounds in one sitting: Mandelbrot 74.3%, NBody 51.2% and CD 22.9%
  faster, the twenty-five sources' geometric mean 8.64% faster;
  `bench_signal` 2.9%, Bounce and Richards 2.1%, Towers 1.0% and
  `bench_send` 0.7% slower with their builds apart. `bench_signal`'s was
  the exit's walk looking each frame up twice, fixed in `3149ee22`.
  Measured again at `3149ee22`, Richards, Bounce, Towers and
  `bench_send` are within noise of `master`; `bench_signal` and Havlak,
  separated in that sitting, are not slower once the executable's path
  varies, which alone moves `master`'s `bench_signal` between 17.5 and
  18.6 ms: over 24 builds a side, three layouts at eight path lengths,
  `bench_signal` is 0.44% faster (-0.9 to +0.4%) and Havlak 0.07%
  slower (-1.5 to +2.2%). Pooled over the path sweep, neither `master`'s
  exit walk nor dropping the entry stubs' float saves moves either; in
  layout a alone `master`'s walk took 0.55% off the branch's
  `bench_signal` (-1.0 to -0.1%) and the float saves nothing (+0.07%).
  The
  representations pass's own compile cost was cut in two commits
  (`16df53d1`, `1a8bf036`): no float bookkeeping in a float-free graph's
  liveness and allocation, the repair walking a block again only where
  its inputs changed, and the bindings' fixed point carried on from one
  step of the pass to the next rather than found afresh -- CD's pass
  17.8 ms at `a9c97356`, then 7.8 and 5.5 ms against the graph's 8.5
  and 8.6 ms in one sitting.
- **The final review's fixes**: an edge's moves made at once, a loop's
  floats that take one another's values each taking the value of the turn
  before (`allocate::parallel`); any number of live taggings and floats
  compiled, a value no register is free for waiting in a raw slot of its
  own; an inlined scope's `Float` receiver at an exit and a loop entry's
  conversion the repair made redundant, found by the differential
  generator's new loop-carried programs; an optimizing compile's internal
  failure refusing the copy in a release build
  (`vm.machine.internal-failure-refuses`), which the release checks hold
  to none by panicking under `NS_NEXT_INTERNAL_FAILURES_PANIC`; and
  `native_stack::machine_word` bounded by the stack pointer machine code
  stores at every leaf call, which costs the leaf shim nothing.
- **The re-review's fixes**: a frame node of an inlined scope never keeps
  the scope's receiver or current class raw, which its template reads
  from the header (`represent::keeps`); a copy of a loop entry's
  decoding into a register bound to its word not yet written back
  stores that word as the shadow (`liveness::stored_shadow`); a
  release build refuses at the checks it makes, the allocation's replay
  a debug build's alone for its 15 to 19% of the optimizer's time.
  The second re-review's fixes: a constant's tagging after an earlier
  block of the round was laid again reads the definitions of its own
  block, placed as each block is laid (`represent::place_block_values`),
  which `Graph::defining_node` checks in a debug build; the generated
  probes (`number_differential.rs`) in the shapes the reviews found,
  their default modules chosen so that each fix taken out fails them, a
  sweep of 4,000 methods agreeing in debug and in a build without debug
  assertions; a node 80 bytes again and
  the step starts handed only to a graph with a `Float64`; the leaf
  shim `master`'s again, the bound on the native stack the stack pointer
  machine code stores at every leaf call; a graph the builder made
  without a float candidate paying the optimizer nothing for floats
  (`Graph::float_candidates`). Measured at `2d5a65d4`: the geometric
  mean 8.82% faster, CD 23.2%, Mandelbrot 74.6% and NBody 51.3%;
  DeltaBlueTon80 +0.2 to +1.3% by the sitting, its nine compiles 1.0%
  shorter than `master`'s and its steady state level.
- **Left open**: NBody's loop temporaries in indirection vectors (issue 49);
  a value past a fast path's merge with its taken fallback, CD's
  `index * 3.0` -- the batch's seventh task, dropped with the user for
  splitting at a fast path's merge (issue 75); untagged `SmallInteger` chains
  (issue 415).

## The formal model's first batch: the lexer (2026-12-10)

Plan: [lean-lexer](superpowers/plans/2026-12-09-0858-lean-lexer.md).
Branch `feature/lean-grammar`. The first batch of the first layer of
[issue 417](issues/0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md),
designed with the user on 2026-12-08 and 2026-12-09
([formal-model.md](design/formal-model.md)).

- **The project and its gate**: `formal-model/`, a Lake project of Lean
  v4.36.0, Batteries and Plausible, pinned; `lake build` with
  `warningAsError` on the library and the executables, and `lake exe
  check-axioms`, every constant a module of the model declares held to
  Lean's three standard axioms and to no `implemented_by` or `extern` of
  its own, and every file under `FormalModel/` to the root's imports; `cargo xtask gates lean` and its CI job
  (`.github/workflows/lean.yml`); `cargo xtask spec` reading a
  `-- spec:` line above a Lean declaration, never above an `example`.
- **The lexical structure** ([formal-model.md](design/formal-model.md),
  "The lexical model"): the characters, the tokens with their adjacency
  bit and the refusals; the book's lexical rules as a declarative
  segmentation, proved deterministic (`Segments.unique`); and `lex`, one
  total function without fuel, proved to compute the one segmentation
  of every text (`lex_sound`, `lex_complete`,
  `segmentation_exists_unique`).
- **The language** (with the user, 2026-12-10): an unclosed `#'abc`
  refused under `lex.string.single-quoted`; `lex.source` refusing every
  character that begins nothing, ASCII or not, and stating the bound of
  4,294,967,295 bytes; the grammar lines of `lex.comment.block` and
  `lex.binary-selector` corrected to their prose; `#(` referred to
  `lex.literal-array-refused`. A radix number's validity is the
  grammar's, `syntax.literal.number`. `||` is a binary selector
  wherever the grammar expects one, as Bracha's: outside a symbol the
  token `||`, taken as a binary selector or as `doublevbar` by where it
  stands, and after a `#` the start of a symbol's selector, so `#||` is
  a symbol (`lex.binary-selector`, `lex.symbol`). `lex.keyword` holds
  inside a symbol too, so `#at:=` is `#at` and the refused `:=`, a
  difference from Bracha's `kws` the appendix records. A binary selector
  that begins with `||` and goes on, `|||` or `||>`, is one selector, as
  Bracha's greedy `binSel` reads it: the lexer keeps `||` and the rest
  apart, and the parser joins them wherever the grammar expects a
  binary selector, since the formal model's second batch
  (`syntax.double-bar-selector`, [issue
  420](issues/0420-a-binary-selector-beginning-with-two-bars-is-not-parsed.md)).
- **The lexers held to it** ([formal-model.md](design/formal-model.md),
  "The differential run"): every lexer diagnostic names its rule, and
  `dump-tokens` writes the tokens' bytes and the refusals; the compiled
  `lexer-differential` compares `ns-syntax`'s tokens, through a
  projection proved to hide no token, and its first refusal with the
  model's over every source and 150 fixtures; `generate-lexical`'s
  random sequences of atoms, proved to read back as themselves
  (`lex_print_arranged`), their near misses, and every text of up to
  four characters over a reduced alphabet -- 621,881 files a run,
  written at the run and never committed, over which the plugin's lexer
  is compared too. No disagreement remains.
- **What the batch fixed**: found by the comparison, a symbol's
  keyword ending only in a keyword's colon (`#at:=`, `#at::`) and a
  symbol's further keyword beginning as an identifier (`#at:1x:`);
  found by the review, a metadata comment's whitespace the lexical
  whitespace, which the comparison now holds -- each in `ns-syntax` and
  in the plugin's lexer. Its fourth finding, `#||`, a symbol in both lexers
  that the book refused, was decided with the user for Bracha's
  `binSel`, so that the book now reads `#||` as a symbol (above).
- **Left open**: the second batch, the grammar, built since ("The
  formal model's second batch: the grammar", below), which took up
  [issue
  420](issues/0420-a-binary-selector-beginning-with-two-bars-is-not-parsed.md),
  a binary selector beginning with `||` and longer than it.

## The formal model's second batch: the grammar (2026-12-14)

Plan: [lean-grammar](superpowers/plans/2026-12-11-1608-lean-grammar.md).
Branch `feature/lean-grammar`. The second batch of the first layer of
[issue 417](issues/0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md),
which closed with it ([formal-model.md](design/formal-model.md)).

- **The language** (with the user, 2026-12-11 to 2026-12-14;
  formal-model.md, decisions 25 to 43): a class declaration reads as
  §6's two alternatives, the one without a message pattern only where
  the one with it derives nothing; type annotations by the canonical
  type grammar, a class's type parameters in both of Bracha's forms;
  the closing `>` of a type or a pattern and a `||` where a `|` is
  expected split, the only splits; vertical bars read as Bracha's, a
  simultaneous section's bars allowed apart; the language id selects
  the dialect, `Newspeak3` or none, `NewspeakNext`, whose grammar is
  its own where a `syntax.next.*` rule says and Newspeak3's elsewhere,
  any other id refused; a refusal names the label
  the grammar throws, a failure to derive reported before a condition
  on the tree; `super` takes a message by its first tokens; a
  superclass clause's or mixin application's message carries no `<-:`
  (decision 42); and throughout the book `→` reads declaratively and
  `←` as a PEG, every predicate of the grammar read both ways
  (decision 43). Each difference from Bracha is in the appendix.
- **`ns-syntax`**: the AST's types and pattern literals structured, the
  dialect carried, every parser diagnostic naming its rule
  (`Diagnostic::rule`) in the reference parser's order, a binary
  selector beginning with `||` joined
  ([issue 420](issues/0420-a-binary-selector-beginning-with-two-bars-is-not-parsed.md)),
  and `Send`'s equality and `Debug` walking a chain link by link
  ([issue 278](issues/0278-ast-derived-partialeq-and-debug-recurse-along-chain.md));
  the departures from the book's grammar the comparison found -- a
  refusal under another rule than the one the PEG meets first, a text
  accepted that the grammar derives nothing from -- fixed in the parser,
  each with a test.
- **The model** ([formal-model.md](design/formal-model.md), "The
  grammar as a declarative relation", "The reference parser", "The
  reference parser's theorems"): the relation `Derives` and `Valid`;
  `grammarTable`, proved admissible, and its interpreter, the reference
  parser `parse`; `parse_sound`, `parse_complete`, `valid_unique`,
  `labels_change_no_derivation`, `parse_refusal_sound` and
  `parseText_spec`; the abstract syntax, `abstractOf`, layout changing
  nothing it says and every valid tree having one; a float literal's
  value proved the nearest binary64 number
  (`nearestBinary64_isNearest`). 13,669 constants, 6,824 of them
  theorems; `lake build` from a clean library 134 seconds.
- **`ns-syntax` held to it** (formal-model.md, "The differential run"):
  `ns-next-analyzer dump-syntax`, read back by the model byte for byte;
  `syntax-differential` over every source and fixtures of every refusal,
  the ordered choices, the split `>`, the `-` beside a number and code
  bodies in both dialects, 1,062 files, the editor's recovery held to
  its two properties, the long inputs among them a chain of 100,000
  messages; `generate-syntax`'s random derivations proved to read back
  as themselves (`parseText_print`), their near misses and every
  sequence of up to three tokens in five frames, 415,280 compared a
  run, the plugin's lexer compared over them too. No disagreement
  remains.
- **The book**: every grammar block printed from the model by
  `generate-grammar` and checked current by the `lean` gate, which
  closed [issue 4](issues/0004-grammar-peg-stands-in-text-blocks-no-test.md).
- **Left open**, in the order the user decided on 2026-12-14, standing
  optimized frames now before them
  ([OPEN-WORK.md](OPEN-WORK.md), "Next"): splitting at a fast
  path's merge
  ([issue 75](issues/0075-an-integerbinary-with-a-mixed-operation-answers-no.md)),
  then hot swap's batch B
  ([issue 1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md)),
  then the formal model's open work: the grammar's remaining proofs,
  issues 423 and 424, and the later layers, issues 425 to 428, below. Of the
  grammar layer, the proof that every production is reachable and
  productive
  ([issue 423](issues/0423-not-every-grammar-production-is-proved-reachable-and-productive.md))
  and the printer's round trip
  ([issue 424](issues/0424-the-printers-round-trip-is-proved-by-no-formal-model.md));
  the later layers, the static semantics
  ([issue 425](issues/0425-the-static-semantics-are-checked-by-no-formal-model.md)),
  the dynamic semantics
  ([issue 426](issues/0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md)),
  the runtime's algorithms
  ([issue 427](issues/0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md))
  and a checker of the optional types
  ([issue 428](issues/0428-no-checker-of-the-optional-types-is-proved-sound.md));
  the formatter's spacing in types and where clauses
  ([issue 422](issues/0422-the-formatter-spaces-some-tokens-of-types-and-where-clauses-against-its-rules.md)).

## NewspeakNext's own syntax (2026-12-20)

Plans: [newspeaknext-syntax](superpowers/plans/2026-12-15-0927-newspeaknext-syntax.md)
and, for the editor's recovery, [editor-recovery-repair-pass](superpowers/plans/2026-12-18-1501-editor-recovery-repair-pass.md).
Branch `feature/newspeaknext-syntax`. It closed
[issue 421](issues/0421-newspeaknext-has-no-syntax-of-its-own.md), whose
`### Resolution` and `### Rationale` hold every decision with its date.

- **The language** (with the user, 2026-12-14 to 2026-12-20): the
  direction the specification announces, braces for class and method
  bodies, the class side and closures, brackets for tuples, and where it
  says nothing one token deciding every choice; the class header without
  `=`, `extends` before the superclass clause and `with` before each
  mixin application; `satisfies` before a bound; the bar read by
  maximal munch; `method` before every method, `return` for `^` and
  `->` before a return type; a lexical structure of its own -- digit
  separators and base prefixes, strings in either quote with Swift's
  escapes, multi-line strings, Rust's raw strings and interpolation with
  `\(…)`; and the parenthesized superclass receiver §6.1 announces, the
  one construct without a Newspeak3 form beside interpolation. Every
  rule of NewspeakNext's own is a `lex.next.*` or `syntax.next.*` rule
  of the book, and every Newspeak3 text reads as before.
- **`ns-syntax`, the plugin's lexer and the formal model** together, a
  rule at a time: the lexer decides the dialect before the first token;
  the model's lexical structure takes the dialect, and each difference
  of the grammar is a constructor of `Derives` and an arm of
  `grammarTable` holding in NewspeakNext alone, every theorem of the
  reference parser holding in both dialects; the differential runs, the
  long inputs and the generated programs read both, without
  disagreement. 14,551 constants, 7,404 of them theorems.
- **The editor's recovery** rebuilt as a linear repair pass that places
  each class's skeleton and members from evidence, the parser repairing
  inside its placements, held to contract A's promises, and the
  language server reparsing only the members an edit touched
  ([frontend.md](design/frontend.md), "Recovery";
  [editor-support.md](design/editor-support.md), "Incremental
  recovery"); `ns-next-analyzer bench-parse`, which times the lexer,
  `parse` and `parse_for_editor` over fixed sets of correct files, and
  with `--per-file` each file on its own, so that a change's cost is
  found in the file it slowed ([frontend.md](design/frontend.md),
  "Benchmarks").
- **The meaning**: `Object>>asString`; an interpolated string run as
  the sends `'h' , e asString , 't'`
  ([compiler.md](design/compiler.md), "Interpolation"); a parenthesized
  superclass receiver, and each inheritance clause evaluated on its own
  as an instance method of the enclosing class, a `return` in it ending
  that clause alone ([object-model.md](design/object-model.md), "Mixin
  application"), which closed
  [issue 430](issues/0430-a-superclass-clause-cannot-take-a-parenthesized-receiver.md)
  and [issue 354](issues/0354-no-test-aims-at-superclass-clause-own-activation.md).
  Twenty goldens are written in NewspeakNext.
- **The tools**: the printer in NewspeakNext's brackets
  ([formatting.md](design/formatting.md), rule 26), and a type's tokens
  spaced by rule 20 in both dialects, which closed
  [issue 422](issues/0422-the-formatter-spaces-some-tokens-of-types-and-where-clauses-against-its-rules.md);
  the converter
  between the dialects, `ns-next-analyzer fmt --to <dialect>`, the
  language server's `newspeak.convertDialect` and the plugin's Convert
  to NewspeakNext and Convert to Newspeak3, refusing what has no form in
  the other dialect, every Newspeak3 golden converted running to its
  recorded outcome ([editor-support.md](design/editor-support.md),
  "Converting between the dialects"); NewspeakNext in the language
  server and in the plugin's editor.
- **Left open**: the class body's layout, which the user deferred
  ([issue 438](issues/0438-a-newspeaknext-class-bodys-layout-is-not-decided.md));
  a map literal ([issue 429](issues/0429-there-is-no-map-literal.md));
  the where clause's future
  ([issue 431](issues/0431-a-where-clause-is-a-type-language-of-its-own.md));
  `parse`'s stack at 128 levels of open methods
  ([issue 432](issues/0432-parse-takes-a-mebibyte-of-stack-for-128-levels-in-open-methods.md));
  the members the repair pass could keep on some damaged texts
  ([issue 433](issues/0433-the-editors-repair-pass-keeps-fewer-members-than-it-could-on-some-damaged-texts.md));
  the machine-code paths of interpolation and literals
  ([issue 434](issues/0434-an-interpolated-string-makes-one-intermediate-string-per-part.md)
  to [issue 436](issues/0436-optimized-code-loads-a-literal-made-once-through-a-frame-node.md));
  the editor's warning of a factory parameter in a clause
  ([issue 437](issues/0437-the-editor-does-not-warn-of-a-factory-parameter-name-in-a-clause.md)).

## Standing optimized frames: the design and its first two steps (2026-12-22)

Plan: [standing-frames-first-steps](superpowers/plans/2026-12-22-0140-standing-frames-first-steps.md).
Branch `feature/standing-optimized-frames`, the first of
[issue 444](issues/0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md),
which stays open.

- **The design** (with the user, 2026-12-22, in ten decisions;
  [execution.md](design/execution.md), "Standing optimized frames"):
  optimized frames stand while the collector, the unwinder and the
  debugger look at them, hold their values in free slots a description
  at each call names, and lie with every other tier's frames on one
  stack of ns-next's own; eight steps, each measured before the next.
- **The switch back after a collection** (execution.md, "On-stack
  replacement into optimized code"; `jit::arm_for_switch_back`): an
  optimized frame a collection's exit throws out goes back into its copy
  at its next backward jump but one, where it waited a whole budget
  before. The exit arms the body's budget to run out at once and keeps
  the wait it replaced; every other exit arms nothing. `jit/budgets.rs`
  is the one writer of the budgets but for the heap's clears, which tell
  the slot, all but the clear of a code id a full collection reclaims.
  How often the switch is taken, before and now, is counted in issue 444;
  the rule is `r[vm.machine.switch-into-optimized-code]`.
- **A frame a trap threw out stays out of the copy that trapped**
  (`jit::held_out_of`) until its body's budget has run out of its own
  wait, where it went straight back, trapped again and had a good copy
  retired.
- **Measured** against the tree before it (execution.md, "What the switch
  back moved"): loops that allocate up to 1.8% faster, a loop that trapped
  59.9% faster in its next run, DeltaBlue 2.5% faster in its first runs
  and 0.8% slower once warm, every other benchmark program level.
- **The trial on Windows** (execution.md, "Conditions";
  `crates/ns-memory/tests/own_stack.rs`): Windows runs machine code on a
  stack of our own -- leaf calls, panics, faults and their handlers, a
  debugger, a sampling profiler and CET's shadow stack --, so the
  decision for one own stack stands, under the conditions listed there.
- **Left open** ([OPEN-WORK.md](OPEN-WORK.md), "Next"): the third
  to the seventh step, in one plan (execution.md, "The order of building
  it"), the conditions of Linux and macOS among them, and the eighth
  once its count asks for it. Splitting at a fast path's merge
  ([issue 75](issues/0075-an-integerbinary-with-a-mixed-operation-answers-no.md))
  follows the fifth step, which gives its values a place, and hot swap's
  batch B
  ([issue 1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md))
  comes after it.

- **The groundwork of the third to the seventh step** (branch
  `feature/standing-frames`, 2026-12-24; the plan's first part): a
  variable keeps its object until its last read, in every tier
  (`bytecode/leftovers.rs`; `r[runtime.memory.variable-lifetime]`); every
  reader of frames walks them by one cursor over scopes
  (`heap/walk.rs`); optimized code describes its frame at every call,
  poll, trap and exit, and an exit rebuilds the interpreter's frames from
  the description (`jit/optimizing/description.rs`); and the templates
  and the leaves take operands instead of register numbers.
- **Measured** against `master` (execution.md, "What is measured, and what
  is not"): the benchmark programs 0.2% faster in the mean, the first
  runs of the shortest up to 4% slower for the optimizer's look at each
  variable's last read; of those looked at once warm, Richards is 0.8% slower
  in the three builds and level over twelve placements of its code, and
  `bench_while`, 2.8% above `master` and not separated, level over the
  same placements in one build a side of the tree before the last change
  to the runtime; an `instantiate` at a megamorphic site 2.6% slower,
  since the leaves take operands, and `WeakMap at:` 3.5%, since a variable lives to its last
  read, both accepted; optimized code 10%
  smaller, what copies say of their frames 70% smaller, a non-local
  return the cut takes and a mirror send a leaf runs a third faster.
- **What measuring found and fixed**: a compile found a body's dead
  registers anew at every look, and described its points in several
  passes, a third of the optimizer's time together; a leaf paid for a
  vector of arguments it did not have; the search for a handler called
  out of line for each scope; a leaf that decides a send copied what it
  had just written, 5 ns each; and a weak map kept its key by a mirror
  send where a comparison with nil does.
- **The one stack** (the plan's second part, 2026-12-25): the activation
  stack grows downwards, every compiled frame keeps its return address in
  its header, and on x64 the stack pointer stands in the activation stack
  (execution.md, "The return addresses lie in the frames").
- **Measured** against the groundwork (execution.md, "What is measured, and
  what is not"): the benchmark programs 0.4% faster in the mean, a
  non-local return past ten frames 8% faster, deep calls 2.5%. Interpreted
  code is 0.6 to 2.4% slower, since a register's place is subtracted and
  no longer added; baseline code is 4% larger.
- **What measuring found and fixed**: a returned frame's words carried
  through the run loop, 4.5 ns a call from the interpreter; two
  operations a call and return could do in one; a block's flags computed
  at every call; and an argument slot that gathered every block passed
  through it, by which the optimizer took minutes for a method handing on
  800 blocks and takes under a second now.
