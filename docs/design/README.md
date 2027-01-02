# ns-next — Design

`ns-next` is a native Rust runtime for [Newspeak](https://newspeaklanguage.org/):
lexer, parser, resolver, bytecode compiler and register VM, and a versioned image
format. Rust 1.100.0, edition 2024.

This folder is the **living description of how the system is designed and how much
of it exists**. It is updated in place. There is no series of dated design
documents to reconcile: when a design changes, the document covering that aspect
changes with it, and git carries the history.

## How to read these documents

Three conventions make a document's claims checkable rather than merely
plausible.

**Present tense means it exists.** If a document says the application cache is
keyed by the superclass's application, that is what the code does today. Nothing
is described in the present tense as a way of describing an intention.

**Unbuilt work is an issue, and the document names it.** What does not exist
yet is described in full in its issue file under [`docs/issues/`](../issues/README.md),
never in a design document's prose; the document describes what is built and,
at the mechanism the work changes, carries an `Open:` paragraph naming the
issues, `Open: [issue 42](../issues/0042-….md), <one sentence>; …`, which
`cargo xtask issues` holds to open issues. Something built but incomplete
opens with **Partial:**, names what is built and points at the issues for what
is missing. An issue's "Where" may link the design section back. A design
decided with the user but not built yet stays in its document with its
reasons, since a decision lands in the living document for its aspect: its
section says plainly that it is decided and not built, and names the issue
that tracks the work, which holds the work and not a second copy of the
design (decided with the user 2026-12-06).

**Every document names its code.** Each opens with a status block listing the
modules it describes, so a claim can be checked by opening a file. A document
that cannot name its code is describing an intention, and should say so.

## Principles

Six rules decide between design options before any aspect's own reasoning
does.

**The specification is a requirement.** Behaviour the specification requires
is needed regardless; a deviation is a defect, and the only open question about
fixing it is when. Code that is "correct within the current model" is not
correct when the model itself deviates. Before calling something a deviation,
check the specification's text and, where cheap, the runtime's behaviour with a
probe program. Valid syntax behaves consistently: no construct is left out of a
fix, an optimization or a rule because it is rare, since rarity describes
today's programs, not the language. When a rule is safe in one syntactic
position, do the analysis for its sibling positions instead of excluding them.

**Performance decides among options that preserve the semantics.** It is the
project's highest priority, and options are compared by the performance the
finished system reaches -- after the inline caches and the JIT tiers -- not by
what the next step gains; an interim speedup the end state replaces is a
separate, lesser question. Correctness the compiler checks and lower run-time
cost both outrank how pleasant the Rust is to write, and a higher engineering
effort is accepted for them. Observable behaviour is never traded for speed:
the model is the inlined conditional, which optimizes the common case behind a
guard and falls back to a real send ([compiler.md](compiler.md)).

**Newspeak's own semantics come before a runtime rule.** When the question is
"how do we stop a program from doing X", first arrange the shipped classes --
lexical nesting, access control, enclosing-object authority, facets instead of
whole modules -- so that X is unreachable or harmless, and add a check to the
VM or the instantiation path only when the language cannot express the
guarantee. The factory pattern ([core-library.md](core-library.md), "The
platform") is this rule applied. Guarantees about untrusted input -- decoding
an image, load-time checks -- are the exception: the language cannot protect a
loader from its bytes, so they stay runtime checks.

**`unsafe` is allowed behind a safe abstraction.** On a performance-critical
path `unsafe` Rust is acceptable when the abstraction over it is safe again and
the unsafe code is confined to where it is needed, as `crates/ns-memory` is
([memory.md](memory.md), "The memory layer"). `#![forbid(unsafe_code)]` in the
other crates is an engineering choice, not an axiom: an option is never ruled
out merely because it needs `unsafe`; the argument against it has to name the
guarantee it gives up or the complexity it adds.

**Nothing grows faster than its input.** Time, memory and generated code grow
at most linearly with the size of the program, the image or the input. Where
that cannot be had, the design names the bound that holds the growth. A test
compares counted steps at one size and at twice that size, never times. That a
shape is rare is no reason to leave it out: a program that nests deeply or
declares a thousand names is valid, and where the compiler does not finish its
user sees a hang and no error.

## The map

| Aspect | Document | Status | Planned next |
|---|---|---|---|
| Lexer, parser, AST | [frontend.md](frontend.md) | Built: the syntax is the specification's grammar (§4.2 to §8.1), strictly, read as a PEG over tokens, every rule pinned by a parser test and every accepted form by a golden; where the specification contradicts itself its prose decides; the specification of ns-next (`docs/spec/`) states the lexical structure and the grammar as rules the parser's tests and the syntax goldens name, its appendix the differences from Bracha -- the optional language id, the `///` line comment, no character literals, whitespace that only separates tokens, `outer N` alone; a syntax tree lossless except for layout, every comment attached to its node; two dialects, the language id selecting Newspeak3 or NewspeakNext, whose lexical structure and grammar are its own where a `lex.next.*` or `syntax.next.*` rule says -- braces for bodies and closures, brackets for tuples, `extends` and `with`, `satisfies`, the bar by maximal munch, Swift's strings and interpolation, Rust's raw strings, `method`, `return` and `->` -- the lexer deciding the dialect before the first token ("The module header"; [issue 421](../issues/0421-newspeaknext-has-no-syntax-of-its-own.md), closed), the class body's layout an open question ([issue 438](../issues/0438-a-newspeaknext-class-bodys-layout-is-not-decided.md)); for an editor, a recovered module and its comments, each with its text, for every source, by a repair pass over the tokens that places each class's skeleton and members from evidence and the parser's local repair inside its placements, held to contract A's promises, and, in the language server, from the last accepted version where one exists ("Recovery" in frontend.md, "Incremental recovery" in editor-support.md) | A pattern literal lowered to the `Pattern` send §5.1.9 defines, not to the error naming the gap ([frontend.md](frontend.md), "What is kept but ignored, and what a reprint drops"); chains (`:\|`) and object literals, both marked *Unimplemented* in the specification |
| Formatting: the printer, `ns-next-analyzer fmt`, the repository's layout | [formatting.md](formatting.md) | Built: a pretty printer over the syntax tree in `ns-syntax` (`print_module`, `format`) with twenty-six fixed rules and no options -- 100 columns, two spaces, outside-in breaking, block arguments hugged -- laid out from a document of groups and alternatives; `ns-next-analyzer fmt` and `textDocument/formatting` run it, and every `.ns` outside `corpus/`, `prior-art/` and the formal model's fixtures is held to be its fixed point; a NewspeakNext module in its own brackets (rule 26), and the converter, `convert` and `convert_source`, writing a module of one dialect as the module of the other that means the same or refusing what has no form there, behind `fmt --to <dialect>` ("Entry points") | range formatting and formatting on type |
| Values, objects, mixins, classes, instantiation | [object-model.md](object-model.md) | Built, §6.2's mixin application included: each `<:` clause adds an ordinary class level, so lookup, `super`, `outer` and the caches need nothing new. §3.2's class hierarchy is reified: every class object's class is its metaclass, over `Class`, and every metaclass's class is `Metaclass`. All four of §3.1.1's value conditions are enforced, refused where an instance is made, an instance of a value class is no value until its factory has returned -- marked under construction until then, every value question about it refused ("A value object's four conditions") -- and a module's root may name only `Object` or `Value`, or write `Object <: Value`. §6.3.2's simultaneous slots, through pull futures: a clause's slots initialize simultaneously, so well-founded mutual recursion between them resolves ("Simultaneous slots"). A value is one tagged word, Spur's: a handle, a 61-bit `SmallInteger`, a `SmallFloat64` or `nil`, `true` and `false`, every other number a `LargeInteger`, a boxed `Float` or a `Fraction`; a heap object stores bare eight-byte words, and a store checks the value it stores ("Values and objects"). Every object is a header word, a class word and its fields, its kind a format -- class objects, closures and reified frames included (road step 3a, "The object layout") -- in one VM-owned object space, a handle the object's 64-bit byte offset (road step 3b, "Handles into the object space"); `Symbol` is a subclass of `String`. `become:` is an eager bulk forward behind one VM-mirror leaf, and a slot access whose index was decided without looking at the receiver checks a recorded guard (road step 5b1, "`become:` is an eager bulk forward", "What a slot access checks"); its caller is road step 5b2a's atomic install, which re-applies every class object of an edited mixin in place and migrates the instances whose layout changed by their fields' declaring level and name, an activation entered before it passing the slot check at its level's successor ("Everything stays editable", "What a slot access checks"). A full collection reclaims every application, guard id, module tree of mixin ids, superseded version and code id nothing names any more, gathered while marking, and prunes the application cache by them; every table mints its smallest free row first (road step 5b2c, "An application has two ids"). `new` is compiled code, as both references run it: the factory entry carries a synthesized body that allocates under a header precomputed on the application, runs the class's initializer, completes the instance -- clearing a value class's instance's under-construction mark (`CompleteInstance`) -- and answers it, and each mixin carries a full, an own-part and a standalone initializer body, each level's invoking its superclass's from inside its own activation, levels that run nothing passed in a loop; a declaration without a body is the mixin application it writes, its own code resolving in its own scope, and a nested-class accessor's cache hit is a guard and one field load ("Instantiation", "Mixin application", "The nested-class accessor") Every application carries a supertype display, its ancestors at the first thirty-two depths inline in its row of the application id table and jump pointers past them, so that whether a receiver has a frame's level is one compare in the interpreter and in machine code ("The display"). | the JIT tiers ([ROADMAP.md](../ROADMAP.md)) |
| Name resolution, lookup, access control, sends | [dispatch.md](dispatch.md) | Built, the inline caches included: primitives as method-table entries (3a) — since M4's step 6 on the VM mirror's class alone, with kernel primitive methods run in `act` without an activation — per-heap caches with a global cache behind them (3b), the five refinements decided before 3c — flat metaclasses, the primary factory as a metaclass entry, the lexical global-cache key, unserialized call-site numbers and the cache's least-recently-used groups — and the dispatch id in the object header (3c), read from the header word's low 22 bits since road step 3a ("The guard in the header word"); M4's step 3 is complete; a §5.7 member set is now keyed by a real class identity, and a setter send skips every local that declares no setter (a parameter or an immutable local) An initializer instruction's decision is recorded in an initializer cell at a call site of its own, keyed by the application its decision starts at, up to four records and megamorphic past them, a record of an irregular application walking the levels it read ("The initializer cell"). | Open: whether the class side gets a scope of its own ([issue 224](../issues/0224-the-class-side-shares-one-member-set.md)); guarding a private lexical site on the mixin rather than its application, once a program has one to measure |
| AST to bytecode: instructions, lowering, inlining | [compiler.md](compiler.md) | Built; call sites numbered per code family, the capture analysis and converted register layout closure conversion needs, an inlined fast path for the nine binary integer leaves, and a kernel mirror send's failure block lowered inline (`SendMirror`); stated limits on a body's registers, instructions and arguments and a declaration's `<:` clauses ("Limits"), and the leftover analysis (`bytecode/leftovers.rs`), which finds the registers a frame may hold that a callee left, both lowerings checking every body against it and the decoder every image's ("What a callee leaves"). A parameterless block with temporaries is inlined as control flow, its temporaries fresh at each evaluation, and a block with a fallback path split ([execution.md](execution.md), "Inlined blocks with temporaries", "Splitting a block at its fallback paths"); each body records its inlined lifetimes, the stretches over which an inlined block's registers live, outside which they are dead -- dropped by the collector's pre-pass, kept by no returned frame, read by no instruction, which the leftover analysis checks in every compiled body and the decoder in every image's ("Control-flow inlining"). | dropping `IntegerBinary`'s `Jump` |
| Activations, the VM loop | [execution.md](execution.md) | Built, including the trampoline; nothing re-enters the loop from Rust, the loop runs over the frame's state in locals, one entry per stretch between two safepoints, and polls a safepoint, a debugger's checked evaluation running in a second instantiation of the stretch, interpreted and checked, which the program's loop enters only from its cold safepoint and pays nothing for ("The checked run loop"), its sends go through the inline caches, and the optimized lowering converts closures — a captured variable is copied into the closure or lives in its scope's indirection vector, and only by-reference code keeps a returning frame's registers; a body is stored and run as eight-byte instructions with side tables, read back as `Instruction`s through a decoded view, each send kind joining its own send path ("The compact instruction encoding"); a running activation is suspended into its frame and resumed from it lazily, each sender when something returns into it, and a stress mode runs every program on from suspended frames (road step 7b, "Suspending and resuming"); every running activation is a frame of tagged words in one reservation, every word of which but the return addresses is traced, with no stack map but those of the compiled frames that stand through a collection ("Frames stand through a collection"), walked frame by frame (`Heap::trace_stack`; road step 7a, "Representation"), measured no slower than the stack before it ("What frames as words moved"); a send's arguments are contiguous slots or consecutive sources, read in place through an argument window, and a send's own callee lies on its slots, which are its first registers, so that its arguments are copied into no window of its own, neither a push nor a pop writing a scratch register, which the leftover analysis decides the collector's trace drops (road step 7a′, "Overlapping register windows", "What contiguous arguments moved", "What overlapping windows moved", "What the leftover analysis moved"); the baseline JIT on x64 but for macOS and on AArch64 Linux and Apple (road step 8's six stages, "The baseline JIT's foundation", "Sends, returns and the exit that materializes", "Stage 4: closures, non-local return, allocation and the barrier", "When a body is compiled"): `ns-memory`'s doubly mapped code zone and the entry into machine code, `ns-assembler`'s operations and its x64 and AArch64 encoders, and in `jit/` the macro assembler of the VM's idioms and its register roles, the stubs and the baseline compiler's one exhaustive `match`, whose templates cover moves, immediate literals, jumps with a poll on every back edge, `SmallInteger` arithmetic, the cached sends, which call through machine-readable cells beside the inline caches' entries into a callee's machine code or a stub (polymorphic, megamorphic, accessor, mirror method, leaf), the returns and the leaf-safe mirror sends; a body is compiled at its second entry and runs as machine code up to its first instruction without a template, an exit at any depth of compiled frames materializes them all, an interpreter's send calls a compiled callee's machine code through a call stub and every other entry crosses a bridge whose block lasts between entries, so that every compiled body is entered ("The entry at a send"), one that keeps leaving is abandoned and revived by the decay of its exits or by its interpreted entries; stage 4 runs allocation with the write barrier inline, the own slots, instantiation and the initializers, `MakeClosure` and a closure's activation as a compiled call, the outer locals, the futures and the cut of a non-local return in machine code, every body compiling lean with a reifying twin compiled on demand, and the code zone is compacted and frees the code of dead bodies ("The code zone"); stage 5 switches an interpreted frame into its body's machine code at a backward jump, compiling the body at the 40th if it has none, takes a frame that left its code for a poll's safepoint back into it at the loop's head, and makes a compiled push's checks of the depth and of a safepoint request one compare; stage 6 assembles all of it for AAPCS64, roles mapped one to one from x64's, Windows on ARM and macOS on x86_64 staying interpreted; every golden runs through the JIT under three stress modes, and the suite runs on AArch64 under QEMU; measured against `master` in "What sends in machine code moved", "What the entry at a send moved" and stage 4's four measurements and "What on-stack replacement moved", x64's machine code byte for byte unchanged by stage 6 and AArch64 unmeasured, since QEMU times nothing; the optimizing JIT's first three stages and its sixth (road step 9), its foundation ("The optimizing tier's foundation"): in `jit/optimizing/`, a body whose budget -- a row per code id in `heap/optimization_budgets.rs`, written by `jit/budgets.rs` alone but for the heap's clears, which its baseline code spends through a data word of each copy's, pointed afresh after every full collection -- runs out is snapshotted at the next safepoint, built into an SSA graph in one pass, its values kept in machine registers by a linear scan and, across a call, in one slot of the frame each, a description of every point saying where the interpreter's frame finds its registers, every instruction but register arithmetic emitted by the baseline's own template, the caches' feedback read as layout only (a float-fed `IntegerBinary` sent alone); installed beside its baseline code, entered at pushes and compiled calls, left for the baseline code wherever a frame goes on mid-body, abandoned alone when it keeps exiting; two stress modes, `OPTIMIZE_EARLY` and `FORCE_DEOPTS`, and the optimizer's goldens; measured -1.45% on the geometric mean against `master` ("What the optimizing tier's foundation moved"); and speculation ("Speculation"): a method body's optimized code a copy per receiver application and entered application, entered by a receiver-guarded cell, the push and, through the dispatching rows of `heap/optimized_copies.rs` and a shared dispatching stub, a `super`, a private lexical and an interpreted send, its own slots read at fixed offsets; a site, an integer fallback and a conditional's non-Boolean way the caches' executed and trapped bits say never ran a guard that traps; a copy's own second trap at a site or the trap limit making it not entrant, an abandonment raising its version too, each version waiting four times longer, the last compiled without traps and a failure past it refusing the pair for good; an edit, a bulk forward and a reclaimed id freeing the copies they make stale at once, a full collection keeping what a copy whose key lives relied on; the stress mode `DISCARD_OPTIMIZED` and the speculation's goldens; measured -3.17% on the geometric mean against `master` ("What speculation moved"); and inlining ("Inlining"): a plan over a tree of snapshots of the body and its callees, ordered by frequency under limits measured, a cached send a type-case of up to four inlined callees in the cache's order, accessors, quick methods, `==`, `class`, `SmallInteger` operations and indexed access nodes, every inlined scope lying in the physical frame where the interpreter would push its activation, a block compiled with its home and eliminated where nothing lets it escape, the exit writing every scope's header and making the blocks it finds live, the recompilee found by walking up the stack, a frame that left at a poll gone back into its optimized code there, and a copy freed when anything it inlined changes; measured -34.0% on the geometric mean against `master` ("What inlining moved"); and `Float` in machine code ("Floats in machine code"): `jit/floats.rs` computes `Float`'s arithmetic, orderings, `=`, `sqrt`, sign, class tests, roundings and `asInteger` and a `SmallInteger`'s mixed rows bit for bit as their leaves do, a result outside the `SmallFloat64` range boxed in eden, through a row stub per row in baseline code and as a tagged `Node::FloatOperation` in optimized code, every x86_64 binary built for x86-64-v2 and refusing a processor without it at start; measured -10.1% on the geometric mean against `master`, Mandelbrot 75%, NBody 72% and CD 16% faster ("What floats in machine code moved"); and on-stack replacement into optimized code ("On-stack replacement into optimized code"): a frame interpreted at a loop's backward jump enters the copy -- its own key's, or a caller's within ten frames that inlined its body -- at that loop's poll, the activations the copy inlined folded into its frame, once every fact the compile derived for the poll holds of the frames, a refusal no trap but a try again at the budget's next run-out, traced and profiled, a frame a collection's exit threw out of its copy trying at its next backward jump in baseline code, since that exit arms the body's budget to run out at once and keeps the wait it replaced, where any other exit arms nothing, a frame a trap threw out held out of the copy that trapped until its body's budget has run out of its own wait, a refusal that lasts as long as the frames asking for the recompile walk instead, and the stress mode `REENTER_LOOPS` entering every copy wherever a frame can; a copy that makes a block of its body's own scope making the frame object the block names itself, testing for it at its returns, sharing with the block the registers it names, and taking in a frame reified before ("Optimized code makes its own frame's object"); and unboxed floats ("Numbers"): every optimized value tagged or a raw `Float64`, a float operation's `Float` and a constant one, a phi one where every input is, a loop's tagged entry checked once before the loop, a `Float64` tagged only where a use needs its word, kept in a float register of a class of its own -- every one caller-saved in machine code, the entry stubs saving the host's -- and across a call in a slot of its frame's area, past its frame's last register on the activation stack, the tagged word made of it kept as a cache and the exit boxing the raw doubles, every NaN object the canonical one, a graph without a `Float64` left as built; measured -8.82% on the geometric mean against `master`, Mandelbrot 74.6%, NBody 51.3% and CD 23.2% faster, DeltaBlueTon80 +0.2 to +1.3% by the sitting, its compiles 1.0% shorter than `master`'s and its steady state level, an optimizing compile's internal failure refusing the copy in a release build ("What unboxed floats moved"); and a debugger's breakpoint, which patches its body's slots in place, freeing the body's machine code and every copy that inlined it (`jit::free_for_patch`), the baseline lowering a patched slot as an exit to the run loop's `Breakpoint` arm (`vm.rs`, deciding in `interpreter/breakpoint.rs`) and the optimizing tier neither optimizing nor inlining a patched body ("Invalidation"; [debugger.md](debugger.md), "Where the original lives"). Row stubs beyond `Float`'s take `nil`, `true` and `false`'s `=`, Object's `==`, a Symbol's `=`, the sizes, a String's `at:` and the `SmallInteger` bit operations, `\` and `abs`, each a node in optimized code too, and a private or `super` chain's nested-class accessor has a guarded stub ("Sends, returns and the exit that materializes"). | Standing optimized frames, the runtime's next ([OPEN-WORK.md](../OPEN-WORK.md), "Next"; [issue 444](../issues/0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md)): ten decisions, four of eight steps built but for a part of the third -- the switch back after a collection, the trial that Windows runs machine code on a stack of our own, the one stack, which grows downwards with every compiled frame's return address in its header and on x64 the stack pointer in it, and a variable that keeps its object until its last read -- and the descriptions of the fifth; of the third to the seventh, in one plan, calls into callees without machine code that leave the caller standing, frames that survive a collection, arguments in registers, direct calls and inlined blocks that escape are designed and not built ("Standing optimized frames"); then splitting at a fast path's merge, after the step that builds the free slots; and the optimizing JIT's five later stages ("The optimizing JIT", "Stages"), inlined frame objects and the non-local return into an inlined home the first, built to the deoptimization contract road step 7c wrote ("The deoptimization contract") |
| Object lifetime, identity, collection | [memory.md](memory.md) | Built — the memory layer, `crates/ns-memory` ("The memory layer"), with the JIT's code zone, mapped twice, and the entry into machine code ([execution.md](execution.md), "The baseline JIT's foundation"), and in it the object space: every object end to end in one reservation, byte-offset handles, bump allocation (road step 3b, "The object space"); frames objects in it, the activation stack in a reservation of its own and the side tables of continuations and of suspended activations, the safepoint, tracing by format, host roots, the stress modes, the lifetime brand; two generations (road step 4, "Generations"): a nursery of eden and two survivor spaces below the old space, a copying scavenger with age-based tenuring, a write barrier and remembered set behind the store accessors, large objects allocated old, and a mark-compact full collection that marks in the header and slides the survivors of both generations into the old space through a live-word bitmap; an object is reclaimed once nothing reaches it, and both collectors clear a `WeakArray`'s slots and mourn an `Ephemeron` whose key nothing else reaches ("Weak references"); inline allocation (road step 6, "Inline allocation"): eden's top is a bump cursor the reservation holds, a young object whose header holds its count is one comparison against a limit below the scavenge threshold, its header precomputed for instances, closures, frames and boxed floats, a body's code id cached per heap, and every other allocation the cold `allocate_block`, and machine code bumps the same cursor and makes the barrier's decision inline; every table beside the space has a growth limit that requests a full collection, the symbols a program makes take no number and die with their objects, and the reservations beside the space give back what a peak committed by a band and a damping ("The trigger and the growth policy", "Giving committed memory back", "Weak references"). Each String, Symbol, `LargeInteger` and boxed `Float` literal is made once into its body's row of the literal table ("The literal table"), and every region machine code reads by address lies at a fixed offset of one aligned reservation at a random base, the cage, a region the system does not take back whole staying claimed until the cage is released ("The cage"); the collector's pre-pass drops what a frame needs no more -- a variable past its last read, an inlined block's registers outside the body's inlined lifetimes and a callee's leftovers ("What the collector traces"). | The optimizing JIT, which emits the same bump ([execution.md](execution.md), "JIT tiers") |
| Serialization: the packaged application, the project file | [image-format.md](image-format.md) | Built, its rules the specification's (`docs/spec/image-format.md`): one artifact, an application packaged just before `main:args:`, carrying every module of a project; a project is the directory its `newspeak.json` describes (`main`, `modules`, `scripts` for `--script`), described by `schemas/newspeak.schema.json`, which the agreement test `crates/ns-cli/tests/project_schema.rs` holds the reader to ("Packaging"); frames are object records, and the decoder sizes every record from its own bytes before it allocates any ("Two passes"); a load tenures once before the graph pass, which allocates old ("The image under generations"); an image names every object the binary owns -- a shipped module's instance, a class its root declares, their metaclasses and levels -- by its declaration, resolved by table lookup against the loading binary's shipped world, of which the loader first builds, by the binary's own code, the modules and classes the image names that the boot did not, under a rule of what may be named where, and its header carries that world's fingerprint ("Shipped names"); an instance of a value class whose construction was cut short is written under an object-body tag of its own and loaded still under construction ("A value cut short keeps its mark"); an image carries its program's source unless built with `--strip-source`, each declaration's own text in a table of its own ("Source"), and a program a MirrorBuilder edited is written as it now is, the code an older version runs in the code table and every frame naming its body (road step 5b2b, "Edited programs in the image") | Suspend and resume ("Suspend and resume") |
| Modules: identity, the manifest, metadata | [modules.md](modules.md) | Built: a module identified by its path relative to the project and named by the id and semver version its `(* :module: … *)` declares above its class (`modules.rs`), metadata comments collected by their §4.3 targets (`ns-syntax`'s `metadata.rs`), the manifest asked with strings, `at:` and `at:version:`, the highest matching version taken and warned of, `newspeak.json`'s `as`, `newspeak.` reserved for the shipped modules, the project's refusals, the image's module record of path, id and version, the tools' `id@version/Inner>>selector` names, and the analyzer's findings and hover ("The decisions") | Metadata through the mirrors; a module on another drive than the project ([issue 142](../issues/0142-no-mirror-answers-a-declaration-metadata.md), [issue 334](../issues/0334-a-module-on-another-drive-is-refused.md)) |
| Builtins and the platform | [core-library.md](core-library.md) | Built, the kernel completed to Primordial Soup's core API ("The kernel completed to Primordial Soup's core API"), as Newspeak source over a VM mirror: every builtin method is Newspeak in `crates/ns-runtime/core-library/Kernel.ns` -- a forwarder to one of the mirror's `MIRROR` rows, which are the leaves, each of an effect class that says the most its leaf may do (`builtins/effect.rs`; "The VM mirror is the whole Rust boundary"), or a quick method or ordinary method that reaches no leaf, as all of `True`'s, `False`'s and the nil protocol's are; `Closure`'s `whileTrue:` and `whileFalse:` and `Array>>do:` are Newspeak loops, so that the JIT tiers see through them ("Real bodies for control flow and `do:`"). Its hierarchy is §3.2's and §3.1.1's — `Top`, then `Object`, then `Value` over the value classes with `Number` among them, and `Behavior` over `Class` and `Metaclass` — and `Value` derives `=`, `==` and `hash` from an instance's state, its leaves answering as `valueEquals:` and `valueHashOfSlots` would and declining every node whose `=` or `hash` they do not compute, the hash defined over the first 4096 nodes of the breadth-first unfolding, and an instance under construction answering neither ("What exists"). Every class object's class is its own metaclass, its class side applied to `Class`, and every metaclass's class is `Metaclass`; a class object is a value when its enclosing object is. `Object` carries §3.2's accessors for the predefined classes, so a bare `String` is a send answered without an activation; they and `class` are protected, so holding an object does not hand out its class. §8.6's exceptions are Newspeak over kernel-private activation objects: `Exception`, `Error`, `MessageNotUnderstood`, `Halt`, `Message`, `ArgumentError`, `CannotReturn` and `CannotInstantiate`, reached through `platform kernel` and the two roots also bare, through `Object`'s accessors, with ANSI's `on:do:`, `ensure:`, `ifCurtailed:`, `return:`, `retry`, `resume:` and `pass`; every VM error and every message nothing understands is signalled, and the depth limit keeps a reserve for signalling its own; `platform kernel` answers `Proxy` and the public `Future` too, whose `computing:` makes the runtime's future, and every core class answers its own `isKindOf…` question, `false` answering one it does not declare. The platform is an instance of the nested `Platform` of the shipped module `crates/ns-runtime/core-library/PlatformFactory.ns`, whose root is booted with the mirror and the kernel instance from the table of shipped modules (`interpreter/core_library.rs`) and never handed out (the factory pattern); its transcript, `collections`, `kernel`, `mirrors`, `time` and `typedArrays` members are lazy slots, none of its module's classes is handed out (`time` hands out `Stopwatch`), and an image names every shipped class by its declaration. The transcript, the clock, the collections, the typed arrays and the mirrors are the facets of shipped modules of their own under `core-library/platform/` -- `TranscriptFactory.ns`, `TimeFactory.ns`, `CollectionsFactory.ns`, `TypedArraysFactory.ns` and `MirrorsFactory.ns` -- each with one public member, `build`, and every module root is `= Value`; the boot builds `Kernel` and `PlatformFactory`, and every other shipped module is built once, on its first demand, by `PlatformFactory`'s root through the mirror's `shippedModuleClassNamed:` and `recordShippedModule:` and reached afterwards through `moduleInstanceNamed:` ("The module table and the boot"), each from the compiled code `cargo xtask shipped-code` generates and the binary embeds on an optimized boot ("The embedded shipped code"); the collections module's its `List`, `Map`, `IdentityMap` and `Set` are Newspeak written here, under the kernel's abstract `Collection` with `Array`, each with Primordial Soup's protocol and signalling `ConcurrentModification` when changed while iterated. A `String` is its code points, one byte or four each ("Strings are code points in two widths"), with Primordial Soup's protocol in code points and the UTF-8 conversions `asUtf8` and `String fromUtf8:`, and a NaN equals a NaN. `ByteArray`, a builtin whose bytes lie at a 32-byte address that every mover realigns, shares the sequence protocol with `Array` through the kernel mixin `IndexedCollection`; `StringBuilder` and `DataView` are ordinary kernel classes over a `ByteArray`, reached through `platform kernel`, and `TypedArray` with its ten classes is the module `TypedArraysFactory.ns`, reached through `platform typedArrays` ("`ByteArray`, `StringBuilder` and the views"). Integers are unbounded, as §5.1.1 requires: one that does not fit a `SmallInteger`'s 61 bits is a `LargeInteger`, a kernel subclass of `Integer` whose arithmetic (`crates/ns-runtime/src/arbitrary_integer/`) is adapted from `num-bigint` and `num-integer` ("Large integers"). The numbers are a symmetric tower of `Integer`, `LargeInteger`, `Float` and `Fraction`, a builtin made only in normal form: any two compare by exact value and hash alike when equal, arithmetic without a `Float` is exact, so `7 / 2` is `(7/2)`, and `Number`, `Integer`, `Float` and `Fraction` carry Primordial Soup's whole protocol ("The numeric tower"). `WeakArray`, a builtin of the format `WeakPointers`, and `Ephemeron`, a builtin of the format `Ephemeron` whose value and finalizer live only while something else reaches its key, are weak in both collectors and written to an image as a collection would leave them; `WeakMap` is Newspeak over ephemerons, a weak structure refuses a value, the finalizer is held and never run, and `platform kernel garbageCollect` runs a full collection ("Weak references") | No step of the road; what is open is in [the issues](../issues/README.md), area `library` |
| Mirrors, live editing, actors | [liveness-and-reflection.md](liveness-and-reflection.md) | Mirrors that read are built (road step 5a, "Mirrors that read"): `platform mirrors`, the facet of the shipped module `MirrorsFactory.ns`, hands out `ObjectMirror` and `ClassMirror`, from which a program navigates to mixin, class declaration, method and slot mirrors and reads names, access modifiers, slot declarations, the superclass chain, source and the values of its own objects' slots; no mirror hands out a value it reached through a shipped level, a class mirror reached by navigation holds the way to its class rather than the class, and a mixin is reified as one kernel-private `Mixin` object per mixin, written to an image as a record of its own. Every version of a mixin answers the one id it was first registered under, so a fresh mixin can be installed under an old one's id (road step 5b1, "An edit replaces the mixin under its id"). A MirrorBuilder and an atomic install are built (road step 5b2a, "A MirrorBuilder and an atomic install"): `ClassDeclarationMirror>>asBuilder` stages edits of a program's class -- its header, its methods on either side, its lazy slots -- as source, checked as they are staged, and `install` recompiles the class's subtree from its module's edited text and commits with no safepoint, every application of the edited mixin re-applied, a successor recorded for each level whose slots stayed, and the instances whose layout changed migrated by their fields' declaring level and name in one bulk forward, or changes nothing; a shipped class is refused. The complete install is built ("The complete install"): several builders install as one (`installAtomically:`) through three VM-mirror rows, a superclass change evaluates its new clause for every class object the program reaches, in their creation order, before a commit that re-parents each in place, nested classes are added, replaced and removed -- a removed one living on obsolete until nothing reaches it, an image carrying it while something does --, a class is renamed and its access changed in place, a module's identity changes in place, `ClassDeclarationBuilder fromSource:` declares a module at run time, and an install vacates only the cache entries and optimized copies naming what it re-applied, which the sixteenth stress mode, VERIFY_CACHES, checks against fresh lookups. Every declaration holds its own text, its nested declarations cut out, and a module's text is assembled from them; an edited program is written to an image and loads back edited, and a program loaded from an image with source is edited like one read from source (road step 5b2b, "Edited programs in images"). A full collection reclaims the ids live editing leaves behind, so a program that edits and installs in a loop keeps its tables at a bounded size (road step 5b2c, "What the id has to carry"). The rest is planned | actors; hot swap in the debugger, batch B, and developing in an empty world, batch C ("The complete install"; [issue 196](../issues/0196-there-are-no-actors-asynchronous-send-signals-gap.md), [issue 1](../issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md), [issue 2](../issues/0002-a-whole-application-cannot-be-developed-in-the.md)) |
| The debugger: breakpoints, stepping, inspection, evaluation, edit-and-continue, the protocol and the IDE | [debugger.md](debugger.md) | Partial — stages 1 to 5 are built ("The debugging API at the safepoint", `crates/ns-runtime/src/debugger/`, its tests `crates/ns-runtime/tests/debugger.rs`): `Interpreter::attach_debugger` hands out a `DebugRemote` that another thread pauses the program with, wherever it runs, interpreted or in machine code, optimized code included, by arming the poll words, now atomics in place whose request word is a set of bits (the VM's request, the stress hold, the debugger's pause, commands, held step and requested stop), under one arming lock per interpreter; the safepoint serves the debugger first, the commands queued while the program runs and then the pause, whose stop deoptimizes a frame stopped at a poll of optimized code in every JIT build and blocks on the command channel; a stop answers the run's frames, each frame's name and receiver, and, from its body's metadata, the statement and the send it stands at in its module's current text and its named variables over its whole lexical chain, by number without metadata, and an instance's fields and an `Array`'s elements, paged, every value held as a `Root` for the stop and named by an id no later stop reuses; `Continue` goes on, `Terminate` ends the run through the unwinder, its `ensure:` blocks run; and the stress mode `PAUSE_DEBUGGER` stops every program at the safepoints its schedule picks and reads its whole stack. Stage 3, breakpoints and stepping, is built as well: a line breakpoint (`debugger/breakpoints.rs`), set by its module's name and an offset into its text, served while the program runs, at a stop and between runs, pending until its module is built and set again on the bodies an install replaces, patches its statement's slots in place and stops the interpreter there, the run loop's arm sharing an out-of-line arm and running the original through its ordinary arm, its decision in `interpreter/breakpoint.rs`; a patch frees the body's machine code and every optimized copy that inlined it (`jit::free_for_patch`), the baseline lowers a patched slot as an exit, the optimizing tier neither optimizes nor inlines a patched body, and a method's fast path is off while a breakpoint stands in its body; step over, step into and step out (`debugger/stepping.rs`) patch one-shot breakpoints for the stepping frame at its statement starts, its inlined blocks' and its caller's return point, a step into holding a request bit until the next push, and report the value of the last call, named by its call; a step out taken in a block a send took, inlined or not, leaves that whole send, an inlined form for its join mid-statement or else the next statement start after it, a real send -- which holds the closure as its receiver or an argument, a literal or not, whatever it delivers to, a `doesNotUnderstand:` handler included -- for its return point; a step whose frame an unwind pops, or whose frame returns otherwise than to its caller's send, goes on as a step into from the frame the program goes on in, reported by the unwinder and the run loop's cold arms; a step into an instantiation stops in the factory, at the class header's factory pattern, a step into a superclass clause or a `<:` clause's message at that level's header, and `Object`'s and `Top`'s initializers are never stopped in (decision 12); and no step lands in a frame the step filters filter (`Command::SetStepFilters`), by default the shipped modules', a stop it would make there going on as a step into from the first unfiltered frame below; run to cursor (`Command::RunToPosition`) stops once at a position resolved as a line breakpoint is, in any activation; and a method breakpoint (`Command::SetMethodBreakpoints`), named by its class declaration, side and selector, pending until its module declares it, stops at its method's entry and before each of its returns, its inlined blocks' non-local returns included, and reports an exit an unwind makes where the program goes on; and exception breakpoints (`Command::SetExceptionBreakpoints`, `debugger/exceptions.rs`), decided by two mirror rows the kernel's handler search sends (a leaf, and the exit that reads the handler it found), stop an uncaught exception before its `defaultAction` runs, a caught one before its handler runs, each filtered by class declaration along the exception's class chain, and an uncaught `halt`, which goes on resumed with nil, the frames above the first one below the exception's machinery marked hidden; the search reports the handler it found to a step in progress, which goes on into the handler block; and the stress mode `PATCH_STATEMENTS` (`NS_NEXT_STRESS_PATCH_STATEMENTS`) patches every statement start of every body it finds running at a safepoint with a breakpoint that never stops, each gone past through the run loop's arm; and the stress mode `STEP_DEBUGGER` (`NS_NEXT_STRESS_STEP_DEBUGGER`) stops every program at the safepoints its schedule picks and takes a burst of steps into, over and out from there, the shipped filter on and off, reading the stack at every stop. The metadata (stage 2, "Compiling the metadata again", `debugger/metadata/`): both lowerers collect a body's statement starts, its sends with their receiver and selector spans, its sends that take block literals and where each block runs, and its named variables when the debugger compiles the body's declaration's level again from its module's current text, under the interpreter's lowering and then the other, each body's tables kept, in a cache cleared at every install, only when the body compiled again is alike (`bytecode::compiles_alike`); an oracle holds every body of every golden, from source and through `build` and `load`, and of the shipped modules to compiling again alike with tables that hold their invariants. Stage 4, the debugger in the IDE, is built too ("Launching, the start and the end", "The JetBrains plugin"): `ns-next run` and `load` take `--debug`, which listens on 127.0.0.1 behind a token from the operating system's random source (`ns-memory`'s `random.rs`), and `--debug-connect`, which connects to a client that listens; the DAP agent (`crates/ns-cli/src/debug/`, its tests `crates/ns-cli/tests/debug_adapter.rs`) speaks the session over the remote's two halves, `DebugControl` and `DebugEvents`, and the VM's commands -- line breakpoints by line or a block variant's column and with hit conditions the VM counts in its cold decision, function and exception breakpoints, steps by line or statement, run to cursor, pause, terminate and disconnect, a stop's stack, variables and sources, a module's text asked by revision (`Command::ModuleText`), a pause between runs stopping `main:args:` at its first statement for `stopOnEntry`, lines and UTF-16 columns counted by `ns-tooling`'s `lines.rs`; the language server answers `newspeak/breakableLines` from `Interpreter::breakable_statements`, which compiles a module without loading it, and a shipped module's exact text from `Interpreter::shipped_breakable_statements` ([editor-support.md](editor-support.md), "Breakable lines"); and the plugin debugs a Newspeak run configuration in IntelliJ's debugger over a DAP client of its own, with line, method and exception breakpoints; an attached debugger with its defaults was measured against none, +0.04% on the geometric mean, nothing separated ("What stage 4 moved"). Stage 5 is built too, in the VM, the agent and the plugin, and adds nothing to the hot path of a program run without a debugger ("What stage 5 moved"). Evaluation ("Evaluation", `debugger/evaluation.rs`, `compiler/evaluation.rs`): `Command::Evaluate` compiles an expression as a block standing in a stopped frame, resolved against the frame's variable table and its body's class chain, pushes its closure over the reified frame above every live frame with `Continuation::Evaluated`, and keeps the stop, which the safepoint the evaluation's end asks for serves again with its answer; while it runs every breakpoint is gone past uncounted, and its base ends the handler search and every unwind from within it, an exception's default action ending at the base as the evaluation's error and a `^` to a home below it signalling `CannotReturn`; a pause aborts it, and it has a depth reserve of its own; the editor's hover evaluates checked ("Evaluation", "Checked"; `interpreter/checked.rs`): interpreted in the run loop's checked instantiation, it writes only what it made since its allocation marks, runs a leaf by its row's effect class, draws identity hashes from a counter of its own and moves no object, and is refused, its error naming what it would change, where it would write an object made before it, write output, change the program by reflection, change the VM's resources or need a collection; the stress mode `PAUSE_DEBUGGER` evaluates the top frame's named variables at its stops and holds each answer to the variables view's. Setting a variable ("Writing a frame"): `Command::SetVariable` evaluates the assignment `name:: expression`, one expression, in the frame, and an assignment, evaluated or set, to a variable a block may already hold a copy of is refused ("Assigning a captured variable"). Conditional breakpoints and logpoints ("Hit counts and temporary breakpoints", `debugger/conditions.rs`): a breakpoint with a condition or a log leaves its reach to the safepoint uncounted, which evaluates the condition in the reaching frame, counts only a hit where it answers `true`, sends a logpoint's message as `Event::Logged` instead of stopping, and stops with `StopReason::ConditionFailed` where one fails. A frame restarted and a frame forced to return ("Restart frame and force return", `debugger/unwinding.rs`): `Command::RestartFrame` and `Command::ForceReturn` start an unwind to the stopped frame, of any kind, through the one unwinder, every `ensure:` block above it run, a restart nilling the frame's named temporaries and keeping its indirection vector, its elements nilled, a forced return answering a value of the stop to the sender, an initializer its instance, and the next stop made by a step the command begins, a frame of the core library refused. Smart step into (`stepping::begin_smart`) lists a statement's sends in source order, an inlined form's own selector never among them, and stops only at a push from the chosen one ("Smart step into a block"). Marks (`Command::Mark`) label an object for the attachment, held past its stop and named by later evaluations and conditions, and a withheld value is never handed to the program ("Marking objects"); the memory view (`debugger/memory.rs`) answers a heap walk's instance counts, instances and referrers, a running or suspended frame's variable reported by its frame and name, withheld values left out ("The memory view"). The DAP agent carries them over `evaluate`, `setVariable`, conditions and logpoints, `stepInTargets`, `restartFrame` and requests of its own, and the plugin evaluates in the Evaluate dialog, its watches and its hovers, sets values, sends conditions and log expressions, smart-steps, resets frames, forces returns, marks objects, shows the memory view as a panel of the session's tab and folds the shipped frames as library frames ([debugger.md](debugger.md), "The JetBrains plugin"), and `ns-next mcp` lets an agent such as Claude debug a program, several numbered sessions served at once, each traced session's trace file answered by four tools of its own ("The MCP server", decisions 18 and 19). Its design is decided in nineteen decisions (one debugging API in Rust with the DAP agent in `ns-cli` and `ActivationMirror` as its clients, breakpoints patched into the body in place, stepping by one-shot breakpoints and the safepoint, statement starts as stop locations with every send recorded, metadata compiled again on demand and verified, DAP over a localhost socket, pause arming the poll words atomically, an expression evaluated as a block in the stop's scope, and a stop waiting at the run loop's safepoint, and for stage 2 a block's frame showing its whole lexical chain, a body found by its declaration and equal by its code, a factory's frame placed by its class header, named variables only, the metadata checked on three levels, and selector spans in the syntax tree, and for stage 3 the shipped code filtered from steps, program classes on request, and a step out stopping at the next place the program reaches, and for the MCP server numbered sessions served concurrently and its files claimed by a held lock); the mechanisms they imply are worked out, and one smaller question, watchpoints on slots, is open ("Open questions"); what stage 3 costs a program without a debugger was measured ("What stage 3 moved": the geometric mean +0.36%, `bench_signal` +0.3% at forty iterations, nothing separated, the unwinder testing once per unwind whether the debugger follows it) | stage 6, hot swap, edit-and-continue and `ActivationMirror` ("The order of building it") |
| Editor support and the analyzer: the language server, the JetBrains plugin, `ns-next-analyzer` | [editor-support.md](editor-support.md) | Built — highlighting, doc comments (a block of `///` lines with Java-style tags, coloured, rendered in place as Markdown, and shown in a hover beside the signature of the declaration a name names), errors as you type, code folding, hints with their quick fixes and a structure view with breadcrumbs in every commercial JetBrains IDE from 2026.1.4, kept through syntax errors; the server bundled for Windows x64. For `newspeak.json`, the schema from `schemas/`, and a "Newspeak" run configuration with play buttons that run or benchmark the project with the `ns-next` the settings name; a module `ns-next` can run from its source gets a play button beside its `main:args:` and "Run" in its context menu, from the document symbols the structure view shares. Debug on a "Newspeak" run configuration debugs the program in IntelliJ's debugger over a DAP client of the plugin's own, with line breakpoints on the lines the server's `newspeak/breakableLines` answers, their block variants, pass counts, conditions and log expressions, and method and exception breakpoints, and evaluates in the Evaluate dialog, its watches and its hovers, sets values, smart-steps, resets frames, forces returns, marks objects, shows a memory view and folds the shipped frames ([debugger.md](debugger.md), "The JetBrains plugin"; "Breakable lines"); the shipped modules of the settings' `ns-next`, which `ns-next shipped-sources` writes, are shown read-only as the library "Newspeak Core Library", their breakpoints kept with the project and moved to a rebuilt binary's library ("The core library"), and the server answers a file whose text is exactly a shipped module's as that shipped module ("Breakable lines"). The server is `ns-next-analyzer lsp`; the same binary parses (`parse`, `parse-corpus`), prints a compiled body (`disasm`, [compiler.md](compiler.md)) and an image's structure (`inspect`, [image-format.md](image-format.md)), and never runs a program, the interpreters `disasm` and the breakable lines bootstrap instantiating only the shipped core library; `fmt` formats sources and the server answers `textDocument/formatting` ([formatting.md](formatting.md)). Both dialects are read alike, NewspeakNext's highlighting, folding, symbols, hints and hover among them, and the server's `newspeak.convertDialect` behind the plugin's Convert to NewspeakNext and Convert to Newspeak3 converts an open document ("Converting between the dialects") | range formatting and formatting on type, go to definition and find usages, more platforms; a heap dump and inspection of JIT-compiled code as further analyzer commands |
| The developer tool: tracing, printing code, the IDE, the shell | [developer-tool.md](developer-tool.md) | Partial — stage 1, tracing, built: typed events with their reasons (`ns_runtime::trace_events`) for every compile, on-stack replacement, optimization, inlining decision, retirement, invalidation, free of machine code and inline cache transition, delivered to a sink the host installs and written as one line each by `ns-next run --trace=<categories>`, selected by `--trace-filter` in the tools' one name grammar (`tool_names`), and passed on by `debug_start` into a trace file of the MCP server's ("Stage 1: tracing"); stage 2, printing code, built: listings in the trace's queue (`trace_events/listings.rs`) of every body's bytecode when its mixin is made, every install's machine code -- baseline, twin and optimized with its tree of inlined scopes -- with the positions and annotations the macro assembler records on request, its bytes unchanged, and every optimizing compile's inlining plan with its outcome, written by `ns-next run --print-bytecode`, `--print-code` and `--print-inlining`, selected by `--print-filter`, machine code decoded by `iced-x86` and `yaxpeax-arm` in `ns-cli` in offsets from the body's start, and a stopped frame's code through the debugger (`Command::FrameCode`), the agent's `nsNext/frameCode` and the MCP server's `debug_code` ("Stage 2: printing code"); stage 3, the developer tool in the JetBrains plugin, built: the bodies a trace names numbered and, on request, described with their source ranges, checksums, statements and sends (`trace_events/descriptions.rs`), `ns-next run --trace-file` writing the events and the listings as typed JSON lines, and in the plugin a "Developer Tool" run configuration tab and a project-wide list of watched methods named by the analyzer's `newspeak/methodNames`, a reader following the file of every traced Run and Debug, the "Newspeak JIT" tool window (Methods, Events, Code, Inlining, Profile), state icons in the gutter and inlay hints at the sends, stale by checksum, code listings in editor tabs linked to the source, and Show Frame Code ("Stage 3: the developer tool in the IDE"); the MCP server's trace tools, `debug_trace`, `debug_trace_method`, `debug_trace_listing` and `debug_trace_events`, answering a traced session's file bounded, its initializer bodies named apart (decisions 36 to 39); the profile, built: the trace's eighth category, `profile` (`trace_events/profile.rs`), counting every leaf call, exit and refused push by kind, call site and receiver application through a second table of counting leaves machine code is handed at its entry while the category is on, and every send the interpreter makes in the counting run loop (`vm::run_counting`, `interpreter/counting.rs`), delivered as sums at a host run's end and at every stop to the CLI's lines, the trace file, the MCP server's trace tools and the plugin's Profile tab and send hints, a run without it measured within noise of one before it, Json within about 1% on a spread across sittings and Richards within about 0.5% on a spread across layouts, each straddling zero, on leaves that are `master`'s instruction for instruction ("The profile"; decisions 40 to 45); the static half: `ns-next-analyzer disasm` and `inspect --full` print bytecode, and `ns-next run` prints cache, collector and JIT statistics | Stage 4, the shell: `ns-next shell`, evaluating against a workspace object ("Stage 4: the shell") |
| The specification of ns-next: the language, the run-time semantics, the bytecode, the image format and the VM's invariants, rendered as an HTML book and bound to the tests | [specification.md](specification.md) | Built: decided in seven decisions with the user on 2026-11-23 -- a self-contained specification with Bracha's document its source, five parts, each current deviation adopted or marked a gap, prose in fixed forms, Markdown under `docs/spec/` rendered by mdBook with rule identifiers as the Rust Reference has them and the tests naming their rules, checked at every commit, living and unversioned. The book under `docs/spec/` and `cargo xtask spec`, which checks the rule identifiers, the tests' references to them and the links and renders the HTML, run by the commit gate; the language's lexical structure and grammar, every rule, the gaps included, named by a test, four tables held to the lexer and the parser; the language's semantics and the run-time semantics as abstract operations, their rules named by the goldens and tests that check them; the bytecode, each instruction on a page of its own, its register effects, its wire encoding and its eight-byte form, and the rules the image decoder checks on a body, four tables held to the code; the image format, its encodings, header, sections, tags and structure, the tags and the structure held to the code by tests, the rules the decoder checks on an image, the bounds of a load and the operations *LoadImage* and *WriteImage*, and the decoder refusing a send, a method record and a factory whose argument count is not their selector's; the appendix of the differences from Bracha, every deviation the design documents recorded now an adopted rule or a gap there; the VM invariants, 227 `vm.*` rules in eight sections after the terms they are stated in, each with a `Protects:` line reaching a rule of the first four parts and named by tests, by a detector of the chapter's table (stress modes, debug-build checks, compiler checks) or by an `Undetected:` line, `cargo xtask spec` refusing a rule with none of them, a `Protects:` that reaches no rule outside the invariants and a pointer in `CLAUDE.md` or a design document that names no rule, and the design documents and `CLAUDE.md` pointing at the rules by their identifiers in backticks | -- (the book changes with the runtime) |
| The formal model: the grammar modelled and proved in Lean 4, held to `ns-syntax` by differential tests, the book's grammar and lexical productions generated from it | [formal-model.md](formal-model.md) | Built, the first layer, the grammar, but for the two proofs in the next column, as decided with the user on 2026-12-08 and 2026-12-09 and while it was built, from 2026-12-10 to 2026-12-14 -- a declarative grammar over tokens with an adjacency bit and the book's PEG proved to agree with it, the lexer in two levels, side conditions by kind, the canonical type grammar, two trees, the PEG as data, every theorem on Lean's standard axioms only, differential tests as a compiled Lean program, the book's grammar blocks generated. The first batch, the lexer: the Lean project `formal-model/`, its toolchain and its dependencies, Batteries and Plausible, pinned; the book's lexical structure as a declarative segmentation, proved deterministic (`Segments.unique`), and the lexer `lex`, proved to compute its one solution (`lex_sound`, `lex_complete`, `segmentation_exists_unique`); every lexer diagnostic of `ns-syntax` naming its rule, and `dump-tokens` writing the tokens' bytes and the refusals; the lexer's differential run, `ns-syntax`'s lexer held to the proved one through a projection proved to hide no token, over every source, fixtures of every refusal and near tie, and generated texts -- random sequences of atoms proved to read back as themselves, their near misses, every text of up to four characters over a reduced alphabet --, the plugin's lexer compared over them too; the gate `cargo xtask gates lean` and its CI job (`.github/workflows/lean.yml`); and `cargo xtask spec` reading a `-- spec:` line above a Lean declaration as a test's reference to its rule. The second batch, the grammar: the grammar over tokens with its side conditions as a declarative relation, the book's PEG as data with its interpreter, the reference parser, proved sound and strongly complete for the relation (`parse_sound`, `parse_complete`), the grammar unambiguous (`valid_unique`), its labels changing no derivation (`labels_change_no_derivation`), its refusals sound (`parse_refusal_sound`), and the lexer composed with it (`parseText_spec`); `ns-syntax` reading the decided grammar -- types by the canonical type grammar, the class header's two readings, structured pattern literals, the two token splits, the dialect the language id selects -- and every parser diagnostic naming its rule; the abstract syntax of a derivation tree (`abstractOf`, layout changing nothing it says, every valid tree having one), a float literal's value proved the nearest binary64 number (`nearestBinary64_isNearest`) and `dump-syntax`, whose JSON the model reads back byte for byte; the grammar's differential run, `ns-syntax`'s parser held to the reference parser over every source and fixtures of every refusal, the ordered choices and the dialects, the editor's recovery held to its two properties, and a chain of 100,000 messages and every nesting at the limit among the long inputs; generated programs, random derivations of the grammar proved to read back as themselves (`parseText_print`), their near misses and every short token sequence, compared as the sources are, and by the plugin's lexer too; and the book's grammar blocks, printed from the relation's constructors and the PEG's table by `generate-grammar`, each premise as a predicate proved to read the same declaratively and as the PEG, and the lexical chapter's productions, printed from the model's data and each proved equal to the segmentation's relation for its rule, both checked current by the gate. Both dialects, as NewspeakNext's own syntax was built from 2026-12-15 to 2026-12-20 ([issue 421](../issues/0421-newspeaknext-has-no-syntax-of-its-own.md), closed): the lexical structure takes the dialect, every lexical theorem stated for every dialect, and each `syntax.next.*` rule is a constructor of `Derives` and an arm of `grammarTable` holding in NewspeakNext alone, every theorem of the reference parser holding in both, the differential runs, the long inputs and the generated programs reading both (decision 33). 14,551 constants, 7,404 of them theorems, on the standard axioms only | Of the grammar layer, the proof that every production is reachable and productive ([issue 423](../issues/0423-not-every-grammar-production-is-proved-reachable-and-productive.md)) and the printer's round trip ([issue 424](../issues/0424-the-printers-round-trip-is-proved-by-no-formal-model.md)); the later layers: the static semantics ([issue 425](../issues/0425-the-static-semantics-are-checked-by-no-formal-model.md)), the dynamic semantics as a reference interpreter ([issue 426](../issues/0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md)), the runtime's algorithms ([issue 427](../issues/0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md)), a checker of the optional types ([issue 428](../issues/0428-no-checker-of-the-optional-types-is-proved-sound.md)) |

Real programs to measure the runtime on, beside the microbenchmarks under
`benchmarks/micro/`, live in `benchmarks/`: today
`benchmarks/are-we-fast-yet/newspeak/`, the fourteen Are We Fast Yet benchmarks,
Primordial Soup's Ton80 Richards and DeltaBlue, their harness and the SOM
collection library they share (`Som.ns`), with
their Java and Python counterparts under `benchmarks/are-we-fast-yet/java/`
and `benchmarks/are-we-fast-yet/python/`, which
[execution.md](execution.md), "The Are We Fast Yet benchmarks", describes.
Every benchmark program is held to the outcome recorded beside it --
`benchmarks/micro/<name>.toml`, `benchmarks/are-we-fast-yet/newspeak.toml` -- by
`crates/ns-cli/tests/run_benchmarks.rs`, under both lowerings, and each Java
and Python counterpart to the same line of `benchmarks/are-we-fast-yet/newspeak.toml`,
in the nextest profile `benchmarks-verify` only, which needs a JDK and a `python`
on `PATH`: a benchmark is
sized to be measured, not to run on every commit. The profile verifies; it
measures nothing.

## Architecture

Seven crates, with the name-resolution pass as the seam the bytecode compiler
plugs into, and the JetBrains plugin and the formal model beside them:

```
crates/
  ns-syntax/    lexer, tokens, a lossless AST with its comments attached,
                spans, diagnostics, the printer (print_module, format);
                for an editor, parse_for_editor: a recovered module and
                its comments, placed by a repair pass over the tokens
  ns-runtime/   resolver, object model, dispatch, compiler, VM, the leaves, image;
                core-library/Kernel.ns, the core library in Newspeak;
                jit/, the baseline JIT: the compiler's one match over
                the instructions, the VM's idioms, the sends and the
                stubs their cells name, the closures, outer locals and
                futures, the cut of a non-local return, the exit's
                materialization, the trigger and abandonment, the code
                zone's compaction
  ns-cli/       the `ns-next` binary, which runs programs: run, run-corpus,
                load, bench, build, shipped-sources
  ns-tooling/   what both binaries share: loading a source, collecting `.ns`
                files, printing diagnostics
  ns-analyzer/  the `ns-next-analyzer` binary, which looks without running:
                lsp (the language server: diagnostics, semantic tokens,
                fold ranges, document symbols, formatting, hints and
                their quick fixes), dump-tokens, dump-syntax,
                parse, parse-corpus, disasm, inspect, and fmt, which
                rewrites sources in the formatter's layout
  ns-memory/    reserved, committed and protected memory, and the JIT's code
                zone, mapped twice, with the entry into machine code;
                the only crate with unsafe
  ns-assembler/ the machine operations the JIT emits, double-precision
                ones among them, and the x64 and AArch64 encoders,
                knowing nothing of the VM
editors/
  jetbrains/    the JetBrains plugin: a Kotlin lexer mirroring ns-syntax's,
                highlighting, a structure view, and the connection to
                ns-next-analyzer over the native LSP API
formal-model/   the grammar modelled and proved in Lean 4, the lexer and
                the grammar: a Lake project no crate depends on
                (formal-model.md)
```

Inside `ns-runtime`, one file cuts across every other: `heap.rs`. It owns the
object space (`heap/space.rs`), every object end to end in one reservation of
`ns-memory` -- header word, class word, fields -- and the activation stack
every running activation lives on, frames of tagged words in a
reservation of its own (`heap/frames.rs`); an activation becomes a frame
object in
the space only when something reifies it. `ObjectReference`,
`ClassReference` and `FrameReference` are opaque handles, each an object's
64-bit byte offset in the space, and `ActivationReference` its frame's word
offset on the stack; each one's inner field is private to the `heap`
module (`heap.rs` and
its submodules, `heap/value.rs` among them, which puts an object's offset into
a value's word), so every read and write goes through a `Heap` accessor
because the compiler refuses anything else. That seam exists so the store
behind a handle can be replaced by changing one module rather than every
caller; replacing `Rc<RefCell<_>>` with an arena, and the arena with the
object space, is the evidence that it works, since the first changed no call
site outside `heap.rs` and `types.rs`, and the second one call site outside
the `heap` module, the image decoder's. The handle types are not hidden, on purpose: the two activation
handles are distinct types in every signature — a closure, a frame and an image
record take only a `FrameReference` — so storing an `ActivationReference` in
anything that outlives its call is a compile error. And every movable handle
carries the brand of the entry that minted it, a lifetime obtainable only inside
`Interpreter::enter`, which `heap/world.rs`'s `World::enter` gives in safe Rust
— the crate forbids `unsafe` code — so a handle held across a safepoint, or kept
by a host outside an entry, is a compile error too. Start at
[memory.md](memory.md) for what the heap guarantees — a scavenger collects
the nursery and a mark-compact full collection both generations, reclaiming
an object once nothing reaches it, only at a safepoint of the run loop or
between entries —
and at [execution.md](execution.md), "Activations", for the stack.

`ns-syntax` does not depend on `ns-runtime`. Runtime work changes neither the
lexer nor the grammar under `crates/ns-syntax`; what it may add there is an
entry into the existing parser, as the debugger's `parse_code_body` is.

Open: [issue
462](../issues/0462-the-rust-code-has-grown-without-its-modules-being-cut-anew.md),
the Rust code has grown without its modules being cut anew.

### From source to a running program

```
Interpreter::bootstrap          the builtin classes, the VM mirror, and
                                core-library/Kernel.ns compiled into them
                                and instantiated with the mirror, then
                                the other shipped modules; an optimized
                                boot decodes their compiled code from the
                                embedded shipped code, every other boot
                                compiles their source
source bytes
  -> ns-syntax::lex             Vec<Token>
  -> ns-syntax::parse           Module (AST + spans)
  -> ns-runtime::resolve        ResolvedModule (bindings + slot layout)
  -> Interpreter::load_module   the module's root class object, its code
                                compiled onto the declarations: one
                                CompiledCode per body, on its mixin, by
                                the interpreter's lowering -- optimized,
                                or the reference lowering it is checked
                                against
  -> assemble                   the root sent `new`, or `packageUsing:` a
                                manifest of the project's other modules:
                                the primary factory, then each level's
                                initializer
  -> main: platform args:       the platform's one way into the program
```

A project's modules go through the front end one after another, in module
order, into one interpreter, and the embedded `Manifest.ns` with them.
`build` stops just before the send of `main:args:` and serializes the
assembled application instead; `load` rebuilds that world without running
the front end at all and sends it `main: platform args:`. See
[image-format.md](image-format.md), "The artifact" and "Packaging".

### The binaries

`ns-next` runs programs: `run`, `run-corpus`, `load`, `bench`, `build`, and
writes the core library's embedded sources with `shipped-sources`
(`core-library.md`, "The shipped sources as files"); each command is a
module under `crates/ns-cli/src/commands/`. `ns-next-analyzer` looks at
Newspeak without running it: `lsp`, `dump-tokens`, `parse`, `parse-corpus`,
`disasm`, `inspect` and `fmt`, one module each under
`crates/ns-analyzer/src/commands/`; `disasm` compiles or decodes and `inspect`
reads an image without loading it, and neither runs the program's code
([editor-support.md](editor-support.md),
"The editor tooling, `crates/ns-analyzer`"); `fmt` is the one command that
writes, rewriting sources in the formatter's layout
([formatting.md](formatting.md)). Each `main.rs` holds only the
argument parser, the dispatch to the commands, the global allocator
([memory.md](memory.md), "The allocator of the Rust side") and the thread
every command runs on — a thread of its own because the symbol interner is thread-local,
spawned with the stack the front end needs ([execution.md](execution.md),
"The depth limit"). What both binaries share is the crate `ns-tooling`:
`source.rs` loads and resolves one source file, collects the `.ns` files under
a directory and prints diagnostics; it is a crate of its own so the language
server's dependencies never reach `ns-next`. What `ns-next`'s commands share
lives beside them: `project.rs` finds a project's `newspeak.json` and reads
it, with its rules, its scripts and its path rules; `command_line.rs` splits
a script into arguments as a POSIX shell splits a command line;
`program.rs` reads a program -- one source file or a project, its modules in
module order -- compiles it and assembles its application with `new` or
`packageUsing:` a manifest, and `entry.rs` sends `main: platform args:` and
reports its outcome. The project file's schema is
`schemas/newspeak.schema.json`, the one copy:
`crates/ns-cli/tests/project_schema.rs` holds the reader and the schema to
one another, and the JetBrains plugin bundles it
([image-format.md](image-format.md), "Packaging").

Open: [issue 310](../issues/0310-ns-root-declaring-packageusing-is-refused-with-message.md),
a `.ns` root declaring `packageUsing:` is refused with the message meant
for a factory that takes the platform;
[issue 333](../issues/0333-release-binaries-hold-the-building-machine-paths.md),
release binaries hold the building machine's paths;
[issue 442](../issues/0442-printing-diagnostics-is-quadratic-in-their-number.md),
printing diagnostics is quadratic in their number.

## The goldens

`goldens/` is this runtime's recorded behaviour. A golden is a `.ns` program
or a project golden, a directory holding a `newspeak.json`
([image-format.md](image-format.md)), and a `.toml` beside it holding the outcome that program must produce:
`status`, `stdout` and `stderr`, each defaulting to the success case (`0`,
empty, empty), so an ordinary golden's file is just its `stdout` and one that
raises writes its `status` and `stderr`. Both lowerings must produce it, byte
for byte and exit status included (`crates/ns-cli/tests/run_goldens.rs`),
and so must machine code, which the suite runs wherever the JIT is built.
A new golden's `.toml` is recorded from the interpreter, with
`NS_NEXT_NO_JIT=1`, so that what pins machine code was never produced by
it.
A `.toml` may name the rules of the specification the golden checks on
one line, `rules = ["syntax.outer.alone"]`; `cargo xtask spec` reads it
(`docs/spec/introduction.md`, "Conventions"), and the run ignores it.
That runner is a `harness = false` binary on `libtest-mimic`, one test per
golden per lowering named by its path below `goldens/` --
`golden::optimized::<path>` and `golden::reference::<path>`, with `<path>`
such as `language/block/blocks_and_return`, so nextest runs the two lowerings
of a golden in parallel rather than one trial running both in sequence -- and
in a debug build `golden_with_a_two_entry_global_cache::<path>` as
well, which only the nextest profile `caches` runs -- so the suite lists each golden, reports every failure with the expected
and actual stream, runs them in parallel, and runs one or a family by name
(`cargo nextest run -p ns-cli --test run_goldens lazy`); a skipped golden is
listed as skipped, and `--run-ignored all` runs it. The build/load round
trip is the same, one test per golden
(`crates/ns-cli/tests/golden_round_trips.rs`), in the nextest profile
`images` rather than the per-commit suite.
Every golden, the ones recorded as raising and the programs under
`goldens/library/mirror-builder/` that edit themselves included, also
goes through the round trip, `build` then `load`, which holds the started
image's three streams against what `run` answers on the source; a golden
whose assembly fails must fail its `build` with `run`'s status and report.
The image carries the program's source, as `build` writes it by default,
so a program that edits itself after the load edits the text the image
carries ([liveness-and-reflection.md](liveness-and-reflection.md),
"Edited programs in images").

The editor hints have a second runner of the goldens, the behaviour oracle
(`crates/ns-analyzer/tests/hinted_goldens.rs`, [editor-support.md](editor-support.md),
"Hints"): it applies every hint to a golden's sources, runs the changed
program under both lowerings and holds it to the same recorded outcome. It
runs the full-size benchmarks too, so it has a nextest profile of its own,
`hints`, which the default profile leaves out; its runs of the benchmarks
are in the profile `benchmarks-verify`.

Every golden under `goldens/runtime/optimizer/` is a program whose hot body the
optimizing compiler compiles in a plain run (a loop of tens of thousands of
turns, a method called thousands of times), covering what a value in an
optimized frame must survive: sends, closures, a non-local return, an overflow
into `LargeInteger`, scavenges, an exception through the frame, the depth limit
and one mixin applied twice -- and, for the speculation, a speculation that
fails after warm-up: types changing in a loop, an overflow, a non-Boolean, a
branch never run taken late, a customized copy per level, per receiver and
behind a `super` send, and an edit while an optimized frame is below -- and, for
inlining, callees always inlined, a type-case that widens, inlined recursion
that overflows, an exit inside an inlined callee, an edit below an inlined
frame, eliminated blocks seen after an exit and made on a way not run, blocks
writing their home's locals and returning from it, and a loop that stands in its
optimized code at its polls. Its outcome is recorded from the interpreter like
any other. Each names the stress mode `OPTIMIZE_EARLY`, which requests every
body for optimization at its first spend, in its `stress_modes` (below);
`every_golden_of_the_optimizer_names_optimize_early` holds a new one to it.

A golden's root class is instantiated with `new`, and a project golden's
root with `packageUsing:` its manifest; either reaches the platform only as
`main:args:`'s first argument (§8.4), as every program does
([image-format.md](image-format.md), "Packaging"). A project golden is
the directory `goldens/<category>/<name>/`, its `newspeak.json` in it and
`<name>.toml` beside it; its modules live in the directory too, or in a tree
outside `goldens/`, which its `newspeak.json` names by relative paths. The
modules are not goldens themselves, and `goldens/tool/manifest/` pins the
manifest.

A fifth key, `arguments`, lists the program's arguments, which every runner
passes after `--` to each command that sends the entry -- `run`, and `load` in
the round trip -- so `main:args:` receives them (§8.4,
`goldens/language/module/spec_8_4_main_args_receives_the_program_arguments`); most
goldens have none and receive an empty list.

A fourth key, `skipped`, carries why the runtime does not answer this one
yet -- for instance (an illustration: no golden is skipped today)
`skipped = "not implemented yet: a Decimal literal"`. The
sweeps pass it over and count it; everything else about it still holds,
including the pairing check, so a `skipped` cannot switch a half-written
golden past discovery. The other three keys
still record what the program *should* answer, which is the point: a gap
gets its golden the day it is found, stating the whole expectation, and
closing the gap is deleting one line. A reason is required, and a blank
one fails. A skipped golden is an ignored test, counted in the suite's
summary; `cargo nextest list -p ns-cli --run-ignored only` names them.

A sixth key, `reaches_a_table_limit`, says why a golden keeps live rows
of a table beside the object space past its growth limit's floor; the
sweep holds every other golden to its run requesting no collection for
a table ([memory.md](memory.md), "The trigger and the growth policy").
One golden has it, `a_chain_deeper_than_the_depth_limit_overflows`. A
reason is required, and a blank one fails.

A seventh key, `stress_modes`, names on one line the stress modes the golden
is written for ("Gates"): `stress_modes = ["FORCE_DEOPTS",
"COMPACT_CODE+DISCARD_OPTIMIZED"]`, each entry a mode or several joined by
`+`, all on at once. In a debug build the default suite runs the golden once
more for each entry, as `golden::stress::<entry>::<path>`, under the
optimized lowering and held to the same recorded outcome, so that a defect in
the very scenario a golden pins is found at the commit. A golden names a mode
where its rationale says that it is about what the mode forces -- an exit out
of an inlined scope `FORCE_DEOPTS`, a collection inside a call `COLLECT_HEAP`,
a copy an edit frees `DISCARD_OPTIMIZED`, a send whose cache an install must
vacate `VERIFY_CACHES` --, and there is no key that leaves a
mode out, since a golden's outcome is the same under every one: the stress
runs go on running every golden under every mode.

An entry's run fails, naming the mode, where one of its modes never acted,
which `ns-next run --stress-statistics` prints, an option of a debug build: how
often each mode the environment switches on did what it forces
(`Interpreter::stress_count`). A mode of machine code is excused where the line
says that the process ran without machine code, in a build without a JIT or
where the JIT is off though it was wanted, as under a strict shadow stack
(`Interpreter::jit_unavailable`). The modes are set in the environment of the
child process the golden runs in, `WIDEN_INSTRUCTIONS` and `EXIT_LOOPS` among
them, which are decided per process, and in a plain suite the child gets
neither a pacing nor a seed. Under a stress mode of the environment, or without
the JIT, only an entry of `OPTIMIZE_EARLY` alone runs, and none where that mode
is on or implied. An unknown mode, a mode twice in an entry, one run twice --
`FORCE_DEOPTS` beside `FORCE_DEOPTS+OPTIMIZE_EARLY`, which it implies --, an
empty entry and a key without entries are refused with the file's name.

| Directory | What belongs in it |
|---|---|
| `language/` | what the compiler, the resolver and the object model decide |
| `language/syntax/` | the grammar's rules: the unreserved words, literals and their signs, symbols' forms, precedence, cascades, type parameters, a module headed `NewspeakNext` |
| `language/module/` | a module's root: every kind of root the root rule refuses, a module with a language id and no category, and `main:args:`'s arguments |
| `language/builtin-names/` | which names a program sees: no `Character`, no `Top`, no mirror class, and a member of a program's own named like a builtin, which wins |
| `language/class/` | classes and their objects |
| `language/class/instantiation/` | factories, superclass clauses and their arguments, the initializer and the order instantiation runs in, a clause argument's effect before §6.1's mismatch, and a chain deeper than the depth limit |
| `language/class/class-side/` | class sides and metaclasses: an implicit class side, `outer` from one, class-side `super` reaching `Class`, a class side's `doesNotUnderstand:`, `self class` on a class side as its metaclass, a class's and a metaclass's names, and the factory as a class-side member; the chains of metaclasses and the refusal to instantiate a class object, which no program can reach with `class` protected, are checked from the host by `crates/ns-runtime/tests/representation.rs` |
| `language/class/nesting/` | nested classes: `outer`, redeclaration, overriding, nested `super`, a slot overriding a nested class |
| `language/class/mixin/` | §6.2's mixin application: lookup and `super` through the applied levels, `outer` from an applied mixin, the order of several `<:` clauses, the initializer order, the level's factory selector, the errors a clause raises, a level reached through a mirror, a declaration without a body and the scope its own code resolves in, and a module that declares itself a value with `<: Value` |
| `language/slot/` | slots |
| `language/slot/accessor/` | slot accessors and setters, an immutable slot, and §6.3.3's lazy slots |
| `language/slot/simultaneous/` | §6.3.2's simultaneous slots and temporaries: futures, data cycles, ill-founded recursion and an abandoned clause |
| `language/slot/local/` | a method's locals and the closures that capture them: a closure made before a local is initialized or assigned, a closure in a local's own initializer, a multi-line string a local takes -- the shapes the editor hints' behaviour oracle depends on |
| `language/method/` | a method body: its answer without a return, its parameters and its temporaries (§3.5, §3.6, §5.1.8) |
| `language/send/` | sends and lookup: `doesNotUnderstand:`, a native declining to `Object`'s method, public, protected and private access (§5.5, §6.3.1), an outside `class` or class accessor send not understood and a bare class name answering everywhere, lexical before inherited (§5.7), `self` and `super` sends |
| `language/block/` | blocks and closures: what a block captures -- copied variables, indirection vectors, the fallback closures of an inlined conditional --, a closure outliving its method, non-local return and its `cannotReturn:`, an immutable block parameter |
| `language/control-flow/` | conditionals, `and:`/`or:`, loops and `Number`'s iteration, inlined and through their fallback, and a non-Boolean receiver or condition |
| `language/evaluation-order/` | an operand or an assignment's value that keeps what it evaluated to while a later send writes its variable |
| `language/expression/` | what surrounds an expression without changing what it means: parentheses around an inlinable conditional's receiver and blocks |
| `library/` | the core library: `Kernel.ns`, `PlatformFactory.ns` and the five modules under `platform/` |
| `library/object/` | `nil`, `isNil`, the identity hash and `identityHash`, `yourself`, the `isKindOf…` answers, a `Proxy` subclass forwarding every message, and `Future computing:` |
| `library/number/` | numbers |
| `library/number/integer/` | the inlined integer fast path beside the ways its guard declines, which must answer what the primitive answers; floor division and its remainder, `bitAnd:`, `bitOr:`, `bitXor:`, `<<` and their errors; `gcd:`, `>>`, digits, radix texts, parsing and modular arithmetic |
| `library/number/large-integer/` | large integers: promotion, their arithmetic at every algorithm's size, mixed operands, literals and division by zero |
| `library/number/float/` | `Float`'s arithmetic, mathematics and rounding, its texts and `Float parse:`, an integer meeting a `Float`, a NaN equal to every NaN |
| `library/number/fraction/` | `Fraction`: its normal form, its factories, rounding and conversion |
| `library/number/tower/` | the tower: exact comparison and the hash across the four classes, exact arithmetic without a `Float`, the rounding divisions over every pair, and a `Fraction` with no value |
| `library/string/` | strings and symbols: a String's code points in either width, its searches and iteration, literals, index and search errors, and equal symbols |
| `library/collection/` | `Collection`, `Array`'s protocol, creation and index errors, and the collections module behind `platform collections`: the protocols of `List`, `Map`, `IdentityMap` and `Set`, their errors, a change during an iteration, `List`'s queue and growth, a user subclass, and one module shared by every platform |
| `library/exception/` | §8.6's exceptions: signalling, handling, `return:`, `retry`, `resume:` and `pass`, the handler environment, `ensure:` and `ifCurtailed:` on every way out, VM errors and `doesNotUnderstand:` caught, the error classes caught by name with what they carry, and an unhandled one ending the run |
| `library/value/` | §3.1.1's value semantics: a value's derived equality and hash, its lack of identity, an instance under construction until its factory returns, and every one of its value conditions, those decided at class creation included, each refused at instantiation, and a class object that is a value because its enclosing object is |
| `library/builtin-subclass/` | what a user subclass of a builtin inherits, falls back to and how it hashes, and §5.10's handler passed by through `super` |
| `library/platform/` | the platform's parts: the transcript, the stopwatch, a second platform, and the platform as a value |
| `library/mirror/` | the mirrors behind `platform mirrors`: one facet for every platform, an object mirror reading an object's class and slots without sending it anything and only the slot a name names, a class mirror's superclass chain and inherited members, a mixin mirror's own members and declaration, a synthesized class side as one mixin, method mirrors equal across applications, a core-library method's source, and the shipped boundary: nothing a shipped level holds handed out, a program class over a shipped one reading only its own slots, and a class reached by navigation held back, `Top` included |
| `library/weak/` | weak references: `WeakArray`'s protocol and refusals, a value among them, a slot cleared after `garbageCollect`, an `Ephemeron`'s accessors, a value it keeps while its key lives, a chain of ephemerons collected together and a subclass that holds strongly, and `WeakMap`'s protocol, reinsertion and an entry forgotten with its key |
| `runtime/` | what the VM guarantees beyond the language's rules |
| `runtime/cache/` | an outcome an inline cache could change, each added before any cache existed |
| `runtime/depth-limit/` | the activation limit: what still runs at 1000 deep, what overflows, the reserve a handler runs in, and a recursion through the core library the two lowerings count alike |
| `tool/` | the tools around `ns-next run`: projects |
| `tool/manifest/` | projects: a root assembled with `packageUsing:` and the manifest of the other modules, an id the manifest does not hold, an id of several versions asked with a version, a range no version matches, two versions of one module side by side, and a manifest the application keeps through `build` and `load`; each project's modules in the directory of its name |

A golden named `spec_<section>_...` pins one named rule of
`newspeak-spec.pdf`, its section in the file name; it lives with its theme.

The goldens are a tree. A directory that holds files is a category and holds
goldens only; one that holds none groups categories or further groups. The
set is found by walking it — no list, no count, so adding a golden needs no
edit anywhere, and `cargo nextest run -p ns-cli --test run_goldens
library/number` runs one subtree. A project golden is a
directory holding a `newspeak.json`, the one directory a category may hold;
its modules live in it, or in a tree outside `goldens/`; neither's contents
are goldens, and neither is walked. A file at the
root, a directory beside goldens or an empty directory is refused by name
rather than skipped, because a golden nothing discovers is not a golden at
all. `every_golden_is_a_complete_pair` covers the other half: an orphan on
either side is a golden that stopped being discovered because one half was
renamed, moved or re-extended. Deleting both halves together is not caught,
and shows up in a diff as two deletions.

A golden's rationale — why that outcome is the right one, and which
specification section it comes from — is a `///` comment at the top of
the `.ns`, so that it sits with the program it
explains rather than beside it; for a project golden, the `.ns` is its root
module. The `.toml` holds the recorded answer and nothing else. A new Are
We Fast Yet benchmark is added to the harness tuple, its project file and
`benchmarks/are-we-fast-yet/newspeak.toml`, because the harness names each benchmark
when it is instantiated; `run_benchmarks` takes the list of benchmarks it
runs one by one from that `.toml`.

Open: [issue 394](../issues/0394-spec-6-3-factory-is-class-side-member.md),
`spec_6_3_factory_is_a_class_side_member.ns` has no rationale comment
citing §6.3;
[issue 395](../issues/0395-golden-toml-records-trailing-spaces-in-stdout-editor.md),
a golden's `.toml` records trailing spaces in `stdout` an editor could
strip;
[issue 396](../issues/0396-six-golden-proposals-from-2026-09-18-audits.md),
six golden proposals from the 2026-09-18 audits are not built;
[issue 398](../issues/0398-project-reaches-its-modules-through-manifest-app-ns.md),
`a_project_reaches_its_modules_through_the_manifest/App.ns`'s comment
claims more than the golden pins.

## Gates

These are non-regression gates, not suggestions. Each has caught a real
regression. Which gate runs when -- every commit, a commit touching a given
part, a pull request that changes the runtime or the plugin, every night
-- is the table "The gates" in `CLAUDE.md`, the one place it is kept: the
development machine runs the commit gate and the small targeted groups,
the CI everything else (below, "The gates in the CI").

The commit gate is three groups. `commit-full` is the whole of it, which the CI
runs on Linux x64, and `commit-platform` what can differ on another platform,
which it runs there (below, "The gates in the CI"). `commit`, the development
machine's, has the steps of `commit-full` and leaves out what a commit cannot
break or the user left to GitHub (decided with the user on 2026-12-27, since
the whole gate cost each commit minutes that said nothing about it).
`xtask/src/commit_choice.rs` chooses from the files git says changed against
`HEAD`, untracked ones included and a renamed one under both names: its table
names, for each path, which of five parts it reaches -- the tests of
ns-analyzer, those of ns-syntax, the converted goldens, the corpus parse, the
plugin's `check` -- and which of them a change of the runtime reaches but
leaves to GitHub. A path the table does not name, a clean tree and a git that
does not answer run all five, so that a missing row costs time and never a
check. The runtime's tests and the goldens always run, but for `COSTLY_TESTS`
in the same module: tests of many seconds, most of them walks over every
golden's bodies or generated programs, each named with its length and with the
tests that stay and assert the same over less. A test that alone holds a
subject's main assertion stays, however long. The group says what it left out
and why. `--only "corpus parse"` and `--only plugin` run the step whatever
changed; `--only suite` still runs the chosen suite, and `commit-full --only
suite` the whole.

`commit-full` and `commit-platform` also stand in halves, which the CI runs as
two jobs at once (decided with the user on 2026-12-28): `commit-full-front-end`
and `commit-full-runtime`, and `commit-platform-` with either. The five parts
above are the front end's half, and the runtime's is all that is none of them,
the book among it (`Half` in `xtask/src/commit_choice.rs`): the suite's halves
are a filter and its negation, so that a new package or test binary is in one of
them without anyone placing it. The lint, the type check without debug
assertions and the doctests compile the workspace for themselves; they are the
runtime's on Linux and the front end's on Windows and macOS, whose tests are the
shorter there (`compiling_half` in `xtask/src/main.rs`). A half names each step it leaves to the other. Each holds the tests it runs
to the list of unreached tests, and its record to the goldens it runs, the front
end's to the converted ones; which listed test is gone both tell, from the names
of the whole suite's tests. `release-checks` has halves too,
`release-checks-syntax`, the tests of `ns-syntax`, and `release-checks-rest`,
everything else.

The suite is every
crate's, ns-analyzer's included, whose `disasm` and `inspect` tests guard
the compiler's output and the image format. The commit gate's step
`release type check` type-checks the workspace in the profile
`release-checks`, without debug assertions, so that code under
`cfg(not(debug_assertions))`, which no debug step compiles, fails at the
commit rather than in the CI's release checks -- a check, 3 s after a
Rust edit, where clippy in that profile took 3.7 s and would hold
release-only dead code in tests to its warnings too. The step
`issues` (`cargo xtask issues --check`, `xtask/src/issues.rs`) holds the
issue files to their header, their body's headings and width, every
fence to a close, their numbers, every link to them and every path to
them in a file git does not ignore, an `Open:` paragraph to beginning after a blank line and naming only open
issues, every open issue to a link from a document outside `docs/issues/`,
and the index to the files. The group `lean` builds the formal model
(`lake build` in `formal-model/`, which elaborates it, the kernel
checking every declaration, and refuses a `sorry` through
`warningAsError`, each module's peak private memory measured as it
builds and held to 3 GB, `xtask/src/lean_memory.rs`) and runs
`lake exe check-axioms`, which fails naming
every constant the model's modules declare, theorems, definitions and
instances alike, whatever its namespace, that depends on an axiom
beyond `propext`, `Classical.choice` and `Quot.sound` -- a `sorry` or a
`native_decide` among them --, every one whose compiled code an
`implemented_by` or an `extern` replaces, and every file under
`FormalModel/` the root does not import ([formal-model.md](formal-model.md), "Trust"),
then holds the grammar and lexical chapters' generated regions to what
`lake exe generate-grammar` prints, failing naming each that differs
(`xtask/src/grammar_blocks.rs`; [formal-model.md](formal-model.md), "The
book"), and then the compiled lexer, `lake exe lex-file`, over a comment
nested 10,000 deep, an identifier of one mebibyte, a mebibyte of
signed numbers, a NewspeakNext multi-line string of a mebibyte, a
NewspeakNext string interpolated 10,000 deep and a NewspeakNext
multi-line string of 16,384 lines with an interpolation on each, its
pieces checked and the six compared with
`ns-syntax`, then a chain of 100,000 messages in a module of each
dialect, every kind the nesting limit counts at 128 and 129 levels deep,
NewspeakNext's braces and brackets among them, and a NewspeakNext
interpolation 10,000 deep through `dump-syntax` and the
grammar's differential run, every run refused after 60 seconds
(`xtask/src/long_inputs.rs`), the lexer's differential run, which
holds `ns-syntax`'s lexer to the proved one over every source of the
corpus, the goldens, the core library and the benchmarks and over the
fixtures of `formal-model/fixtures/lexical` and
`formal-model/fixtures/syntax` (`xtask/src/lexer_differential.rs`), the
grammar's differential run, which holds `ns-syntax`'s parser to the reference
parser, its abstract syntax or its refusal's rule, and the editor's recovery to
its two properties over the same sources and the fixtures of
`formal-model/fixtures/syntax`, then reads every line of its dump back
through the model's JSON (`xtask/src/syntax_differential.rs`), and the
generated texts, random
ones from a seed fresh at every run, which the log prints and
`NS_NEXT_LEXICAL_SEED` repeats, and every text of up to four
characters, written at every run and never committed, compared the
same way, and the generated programs, random derivations of the
grammar from a seed `NS_NEXT_SYNTAX_SEED` repeats, each over the table
of its header's dialect, their near misses and every sequence of up to
three tokens over a reduced alphabet in a code body read in both
dialects and in a module of each dialect, each
read back as its tree where the model claims it, written at every run
and never committed, compared as the sources are, and then both by the
plugin's `lexerComparisonTest`, the generated inputs about six minutes
of the gate's seven where the model is built
([formal-model.md](formal-model.md), "The differential run";
`xtask/src/generated_texts.rs`, `xtask/src/generated_programs.rs`); the commit
group needs no Lean, so it is a group of its own, run at a commit
touching the model or what it is held to. The group `lean-sources` is
`lean` without the long inputs and the generated ones, which are made from
the model and read by the lexers, the parser and the dumps, never from a
source or a chapter of the book: a commit that touches, of what `lean` is
held to, only sources the differential runs compare or the grammar and
lexical chapters runs it instead.

The stress modes, nineteen switches the runtime reads in a debug build, force
what a program meets seldom, and the run without the JIT, in which the
interpreter runs every body, acts in every build:

| Mode | What it does |
|---|---|
| `MOVE_OBJECTS` | moves every object at the run loop's safepoints |
| `COLLECT_HEAP` | a full collection at safepoints, the site ranges slid whenever one is free, every reservation given back down to a page above its high mark |
| `COLLECT_NURSERY` | a scavenge at safepoints after a check of the remembered set |
| `SUSPEND_FRAMES` | suspends every activation into its frame at safepoints |
| `CLEAR_CACHES` | vacates every inline cache at safepoints |
| `VERIFY_CACHES` | after every install's commit, checks every cache entry against a fresh lookup for its key and every cell against its entry |
| `WIDEN_INSTRUCTIONS` | encodes every instruction in its wide form |
| `COMPILE_EARLY` | compiles every body at its first entry, and enters it at every push even when its machine code exits at once |
| `EXIT_LOOPS` | every poll in machine code -- every backward jump it takes -- takes its exit, as if a safepoint were requested |
| `COMPACT_CODE` | compacts the code zone at safepoints, every body no activation runs freed (every other compaction keeping each body that has optimized code, slid), the reservations given back as under `COLLECT_HEAP` |
| `OPTIMIZE_EARLY` | arms every body's optimization budget at 0, so that the next safepoint compiles its optimized code once its baseline code first spends |
| `FORCE_DEOPTS` | `OPTIMIZE_EARLY`, and optimized code leaves at every n-th interrupt point it passes, n drawn afresh at each safepoint |
| `DISCARD_OPTIMIZED` | `OPTIMIZE_EARLY`, and optimized code leaves for a safepoint at every tenth interrupt point it passes, which frees every body's copies -- a body freed often sitting out ever more rounds -- before it installs what was requested since |
| `REENTER_LOOPS` | `OPTIMIZE_EARLY`, and the budget of every body with an optimized copy kept armed at 0, so that every backward jump of its baseline code leaves for the interpreter, whose next backward jump switches the frame into the copy wherever the copy's facts allow |
| `LEAVE_CALLERS` | `OPTIMIZE_EARLY`, and at safepoints every frame of optimized code that stands, but the innermost, is told to leave its code once its callee returns, as one of an invalidated copy is |
| `INTERPRET_CALLEES` | `OPTIMIZE_EARLY`, and every body or block optimized code calls runs in the interpreter, above the caller's standing frame, even where it has machine code, its callee named by the call's cell for about half the cells, whose calls from baseline code go the same way, and decided by the miss leaf for the others |
| `PAUSE_DEBUGGER` | stops as for a debugger's pause at safepoints, reads the whole stack and every value one level deep, evaluates the top frame's named variables, then continues |
| `STEP_DEBUGGER` | stops as for a pause at safepoints and takes a burst of steps into, over and out from there, the shipped filter on and off, the stack read at every stop |
| `PATCH_STATEMENTS` | patches every statement start of every body found running at a safepoint -- every body whose first entry is interpreted -- with a breakpoint that never stops, each gone past through the run loop's arm |

The groups `stress` and `stress-nightly` run the suite under them in seven
**stress runs**, each a set of modes that are all on at once
(`xtask/src/stress.rs`, `STRESS_RUNS`; decided with the user on 2026-12-27):

| Run | Modes | Lowerings |
|---|---|---|
| `moving-code` | `MOVE_OBJECTS`, `COLLECT_HEAP`, `COLLECT_NURSERY`, `COMPACT_CODE`, `DISCARD_OPTIMIZED`, `FORCE_DEOPTS`, `LEAVE_CALLERS`, `WIDEN_INSTRUCTIONS`, `VERIFY_CACHES` | both |
| `suspended-frames` | `MOVE_OBJECTS`, `COLLECT_HEAP`, `COLLECT_NURSERY`, `SUSPEND_FRAMES`, `OPTIMIZE_EARLY`; `INTERPRET_CALLEES`, `LEAVE_CALLERS` in the optimized half | both |
| `debugger-pauses` | `PAUSE_DEBUGGER`, `OPTIMIZE_EARLY` | both |
| `debugger-steps` | `STEP_DEBUGGER`; `CLEAR_CACHES` in the optimized half | both |
| `patched-code` | `PATCH_STATEMENTS`, `WIDEN_INSTRUCTIONS` | both |
| `tier-changes` | `REENTER_LOOPS`, `FORCE_DEOPTS`, `EXIT_LOOPS`, `COMPILE_EARLY` | optimized |
| `interpreter-only` | `NS_NEXT_NO_JIT`, `VERIFY_CACHES` | both |

A run's time is mostly the suite's own, so several modes in one run cost little
more than one, and what goes wrong between two of them shows: a compaction of
the code zone moves the code of frames whose copies the same safepoint gives up,
which neither `COMPACT_CODE` nor `DISCARD_OPTIMIZED` does alone. One mode can
also take another's occasions away; that every mode acts beside the others in
its run, under each lowering, both pacings and several seeds, is held by
`ns-runtime`'s `every_mode_of_a_stress_run_acts_beside_the_others`, over a table
`xtask` compares with its own. The reference lowering runs every send uncached,
so its half of `debugger-steps` has no `CLEAR_CACHES` and its half of
`suspended-frames`, where no caller stands below what it calls, no
`INTERPRET_CALLEES` or `LEAVE_CALLERS`. `REENTER_LOOPS` stays out of
`moving-code`: beside it `LEAVE_CALLERS` acts in 405 instead of 693 of the 728
golden programs, thin and optimized, and no defect needed the two together
(2026-12-28). `INTERPRET_CALLEES` is in `suspended-frames`, whose collections,
moves and suspensions then come while the interpreter runs above callers that
stand, and `LEAVE_CALLERS` with it, so that a caller also leaves its code once
such a callee returns; `FORCE_DEOPTS` and `DISCARD_OPTIMIZED` have optimized
code leave before it calls, and `moving-code` runs the callees' own prologues,
which `INTERPRET_CALLEES` leaves none of. `COMPACT_CODE` stays out of
`suspended-frames`: dense, its compactions free the optimized copies the run is
about, tests that ask for one fail, and the tests take 2.6 times as long
(2026-12-29). Code compacted while a caller stands in it below an interpreted
callee is held at every commit instead, by the golden
`runtime/optimizer/exception_through_an_optimized_frame` under
`INTERPRET_CALLEES+COMPACT_CODE` and under both with `LEAVE_CALLERS` and
`SUSPEND_FRAMES`.

**What the runs find.** Five defects were put into the runtime one at a time and
the suite run over each, thin from seed 7 (2026-12-28). The branch of standing
optimized frames had had the first three, the second of them put back in another
form, since its old one changes nothing any more. The last two were made for the
purpose. A mode alone ran densely and over the goldens only, but for the third
defect, which no golden shows; thin were the two modes together over the first
and `COLLECT_HEAP` and `MOVE_OBJECTS` over the fourth:

| Defect | The run that finds it, its failed tests | No mode | One mode alone |
|---|---|---|---|
| an exit's address left stale by a compaction | `moving-code`, 56 | 1 | `COMPACT_CODE` 0, `DISCARD_OPTIMIZED` 0; the two together 18 |
| a word of a standing frame that the collector may drop, counted as kept: the registers asked for were the dead ones, not those the collector nils | `moving-code`, 21; `suspended-frames`, 13 | 7 | `OPTIMIZE_EARLY` 2; `MOVE_OBJECTS`, `COLLECT_HEAP`, `COLLECT_NURSERY` 0 |
| a breakpoint's hit counted twice at a stop not made | `suspended-frames`, 1 | 0 | `SUSPEND_FRAMES`, by the same test |
| a divorced frame's copy not remembered | `suspended-frames`, 857 | 3 | `COLLECT_NURSERY` 314; `SUSPEND_FRAMES`, `COLLECT_HEAP`, `MOVE_OBJECTS` 0 |
| a freed code id's machine entry row left standing | `moving-code`, 178 | 29 | `COLLECT_HEAP` 80; `MOVE_OBJECTS`, `COLLECT_NURSERY` 5, which fail with no mode too |

The breakpoint's depended on when a debugger's command arrived, so that one
night could miss it; a test that decides the moment now finds it at every run,
with no mode as well. Four omissions in what a full collection keeps or vacates
showed in no golden under `moving-code`, since nothing a program sees came of
them. Two have a check of a debug build after every full collection now
([vm-invariants.md](../spec/vm-invariants.md), "Detectors"), the other two a
test of the runtime's.

`stress`, a pull request's and a local run's, paces the modes thinly from one
seed that never changes, 7, so that a check that fails there was broken by the
change it runs over. `stress-nightly` paces them densely from a seed drawn
afresh, but for the reference half of `moving-code`, which stays thin: dense
compactions there free nearly every body before it is optimized, and
`DISCARD_OPTIMIZED` and `FORCE_DEOPTS` have nothing left to act on
([memory.md](memory.md), "Thin pacing and a seed"). `NS_NEXT_STRESS_SEED` names
another seed for either. Each call sets its modes, its pacing and its seed
itself, whatever the environment held, and prints them, with the line that
repeats it, before its tests run.

A run whose halves differ in a mode or a pacing is two nextest calls, any other
one. `cargo xtask gates stress` runs the seven at once, the machine's threads
shared among them by each run's measured length (`STRESS_RUN_SECONDS`), each
into its own log, `.temp/stress-<run>.log`, and then `run-corpus` plain and
under each run's modes. `--only "stress <run>"` runs one alone, on every thread,
its output shown, `--only "run-corpus under <run>"` the corpus, and `--only
"stress <MODE>[+<MODE>…]"` any modes, one or several, which is how a failure is
narrowed to the modes it needs:

```bash
cargo xtask gates stress --only "stress moving-code"
NS_NEXT_STRESS_SEED=12345 cargo xtask gates stress-nightly --only "stress moving-code"
cargo xtask gates stress-nightly --only "stress COMPACT_CODE+DISCARD_OPTIMIZED"
NS_NEXT_STRESS_COMPACT_CODE=1 cargo nextest run -p ns-runtime    # one mode over one crate, dense, its draws constant
```

What each run leaves out -- all of it in `commit-full` -- is below, "The tests
a gate leaves out".

How long each group takes run by hand, alone with `cargo xtask
gates <group>`, its builds included, on the development machine on
2026-10-29: `images` 14 s, `caches` 4 s, `benchmarks` 70 s,
`release-checks` 49 s, `codegen` 61 s (about 6 s of it the shipped-code
step its build needed); `stress` 376 s, the seven runs at once, and
`run-corpus` after them about 6 s (2026-12-28); and
on 2026-11-13, in Docker with a warm image, `linux` about three and a half
minutes (the copy 7 s, the suite step 80 s with its build, nextest's run
29 s against 52 s for the whole suite, the doctests 1 s, the Newspeak
benchmark programs 83 s, which the slowest Newspeak benchmarks bound as
before) and `aarch64` about 8 minutes (the suite step 441 s, its build
included, nextest's run under QEMU 377 s; the whole suite's 662 s the
same day); neither is part of `end-of-batch` (decided 2026-11-15), and
both run only when the user asks, since the CI runs every platform
(2026-11-28). A cold run builds the image first, about ten minutes on
2026-11-04, nearly all of it the downloads from the snapshot service
(QEMU's build itself 50 s), and compiles the workspace once per target.

The groups `linux` and `aarch64` run in Docker, in x86_64 containers of
the image `xtask/docker/Dockerfile` describes, so that their environment
is the repository's code: the checkout is mounted read-only and rsynced
into a working copy in a named volume first, so uncommitted work is
checked too: `linux` the suite for `x86_64-unknown-linux-gnu`, System V's
convention and Linux's memory layer, and the Newspeak benchmark programs
(the profile `benchmarks-newspeak`, without their Java and Python
counterparts, which run nothing of ns-next's), and `aarch64` the suite
cross-compiled for `aarch64-unknown-linux-gnu` and run through the image's
own pinned `qemu-aarch64` as the target's runner, the only run
here of AArch64's machine code -- both suites without the front end's tests,
which no platform changes (below), and `linux` the doctests besides, since
those of `Interpreter::enter` boot an interpreter and reserve memory
(`aarch64` runs none: `cargo test --doc` would build them for the host);
what the host needs is `CLAUDE.md`'s, "Working in this
repository", and [execution.md](execution.md), "Tests", has the image and
why its QEMU is the one it is.

A test that hangs is ended with every process it started, after half an hour, in
every nextest profile, the generated ones included (`slow-timeout` in
`.config/nextest.toml`): in the CI a job's timeout ends it, on a machine nothing
else does, and a process ran for a day there once. The limit is three times the
longest test of any profile on the slowest platform, so that it ends only what
hangs; the editor's work sweep and the checks of generated programs, whose
length is what they are asked for, have longer ones of their own. It is nextest
that ends the test there. Where nextest itself is killed, the guard does, a
program of the repository's own (`xtask/test-guard`) that every test runs
through: it starts the test, passes on what it answers, and ends it with every
process it started once its own parent is gone, within a second where a process
learns its parent's id anew, and on Windows by a PowerShell that waits for the
parent, started only for a test that runs longer than five seconds. A process
whose own parent has ended is among them, by the process group nextest gives a
test and on Windows by its job, whose members the PowerShell asks for. Where the
guard itself is killed, nothing but a watch of the test's own ends the test.

A run builds the guard first, for the machine it runs on and in a directory of
its own (`target/test-guard`), so that a bare `cargo nextest run`, a run from an
archive and one through QEMU, which stands inside the guard, have it alike. It
is a workspace of its own that depends on nothing, so that the build asks the
network for nothing. No other step reaches it there, so the commit gate has two
for it, `guard lint` and `guard tests`, which run natively, start a nextest and
kill it. What starts a test through a program is experimental in nextest:
`.config/nextest.toml` names the least version, and the CI installs the one the
gates' image has.

What makes a debugger test hang is that a debugger attached stops the program at
every error it does not handle and waits there: a test whose agent does not
answer every stop until the run ended leaves it through
`crates/ns-runtime/tests/support/unattended.rs`, which asks for no such stop.

Open: [issue 131](../issues/0131-stress-gate-takes-about-561-s-on-development.md),
the stress gate's time on the development machine;
[issue 373](../issues/0373-cast-lints-reviews-left-unbuilt-32-bit-paths.md),
the cast lints' reviews left unbuilt 32-bit paths and unexplained
narrowings;
[issue 377](../issues/0377-which-gates-change-needs-is-read-off-table.md),
which gates a change needs is read off the table by hand.

### Generated programs

The group `generated` runs programs made from a seed through `ns-runtime`'s
checks of them (`xtask/src/runtime_programs.rs`), half of them in the debug
build and half in the one without debug assertions, whose code a debug build
does not have; `generated-debug` and `generated-release` are either half alone.
A program is a class of a few methods that call each other down to a depth, each
holding an integer, a `Float` no one made an object of, an array and a block
across its calls, and its body drawn by weight from the table of constructs
(`crates/ns-runtime/tests/support/generated_programs.rs`, `CONSTRUCTS`): returns
out of blocks past several methods, through `ensure:`, `ifCurtailed:`, handlers
and loops, simultaneous temporaries and slots, lazy slots, blocks that answer,
keep and are given blocks, handlers that resume, retry, pass and return,
handlers that are no block, errors nothing handles, returns out of a block's
later runs, conditionals whose receiver is a Boolean many times and then none,
in the loop itself, in one an inlined arm leaves, in one whose condition is an
inlined callee or block and in callees light enough to be inlined, mixins and `super`, value classes, numbers of every kind, and the
program edited while it runs. It always ends -- every call takes one from a
budget only the run itself fills, a loop counts by a variable no debugger's
command writes, and a `retry` and a block that calls itself count too. A
construct whose loop turns often takes more of the budget, so that the work of a
program has a bound: over 3,000 of them at most 124,000 sends interpreted, five
times the mean. Under `COLLECT_HEAP` nearly every one of these is a full
collection. The program ends and answers one number that every value went into.

| Check | Compares |
|---|---|
| `a_generated_program_answers_alike_however_it_runs` | the answers interpreted, in baseline and in optimized code, and with each body optimized once a drawn budget of its baseline instructions ran out, under both lowerings, and in a debug build under two draws of the stress modes, all with one another |
| `a_generated_program_debugged_is_as_interpreted` | what a debugger was told at each stop, in machine code against interpreted, a lowering a test: steps, breakpoints, evaluations, blocks made over frames, variables set, frames restarted and returned from, installs and aborts |
| `a_generated_program_debugged_is_alike_under_both_lowerings` | the same between the lowerings, by commands that both answer alike |
| `a_generated_program_opened_at_every_depth_answers_as_interpreted`, in a debug build | the frames read, and blocks made over them, at each signal and any depth, a lowering a test |
| `a_generated_program_with_ways_parted_at_random_answers_as_interpreted`, in a debug build | the answers, and the frames opened, of optimized code whose ways are parted and brought together at random ([execution.md](execution.md), "The graph splits where a block shares its variables"), a lowering a test |

A full collection puts the value of a resolved future in the place of the future
in every field, never in a register
(`r[vm.heap.resolved-future-replaced-in-fields]`), so that a later send goes to
the value at once and its stack lacks the frame of
`FutureImplementation>>doesNotUnderstand:`. Where a run made a full collection
and a stack differs from the interpreted one, the check of what a debugger was
told makes a third run, interpreted with a full collection at every safepoint
(`Interpreter::collect_at_every_safepoint`), and lets the stack go without the
frames that are missing there too, and without no other: a frame that was lost
is one the third run has, since what was not replaced there was replaced
nowhere (`lacks_only_replaced_futures`). No step stops in that class, which the
debugger filters always, since the runs would part where one stopped in a frame
the other lacks; `a_step_into_a_future_stops_in_its_own_frames_in_every_tier`
(`tests/debugger.rs`) steps there.

A program is one seed, and every check of its build runs it. The suite runs them
over a few fixed seeds, about 30 seconds of one processor. `generated` runs
3,000 programs, 1,500 in each build, each half of seeds of its own, so that it
ends within a quarter of an hour on the development machine, its builds after a
change of the runtime included (decided with the user on 2026-12-30): 4,000 took
764 seconds on that day, about three minutes of them the two builds, when a
program did more work than it does now. The number is fixed and no clock ends a
run, so that a seed and a number name the same programs everywhere; whoever
makes a check slower measures again and changes `DEFAULT_COUNT`.
`NS_NEXT_GENERATED_PROGRAMS` names another number. A run starts at a fresh seed,
which it prints first and `NS_NEXT_GENERATED_SEED` repeats, prints how often
each construct ran and how many methods with it had optimized code, and how
often optimized code split a body (`execution.md`, "The graph splits where a
block shares its variables"), and fails where one of these never happened in 600
programs or more, or where most programs ended early. The rarest construct ran
in 83 of 3,000 programs, so that a sound run of 600 misses one of them all less
than once in a million; each run says which construct ran in the fewest
programs. In one of three programs the debugger has frames return far more often
than it does anything else, those of blocks first, and the heap is collected
often (`CollectHeap`): a frame that stands and is returned into with the wrong
registers shows itself there. The check that opens frames, a unit test, draws
the most steps a split may lay out from the program's seed -- none, 12, the
compiler's own or any number -- and counts the bodies that were over it as well.
A program that fails is made smaller, printed with the command that repeats it
alone, which carries every variable of the runtime's that was set, and written
into `target/generated-programs/`, as it failed first and made smaller, never
into the tree; a program the process died in is named too.

None hangs unnoticed. A debugger's agent waits 100 seconds for the program to
stop or to end, and terminates it then, which is a failure like another. A
program that takes 400 seconds in one check, ten times the longest there is on
the slowest runner, ends its process, written down first with the line that
repeats it, since nothing else stops what runs it. After such an end, or a
crash, the gate goes on with the programs after the ones begun, at most three
times a build, and fails at its end. The checks look once a second whether the
gate that started them still runs, by a lock it holds, and end with it. Every
check draws its stress modes itself, so the groups run under none, and `stress`
runs the fixed seeds as it runs every test. Whoever changes the JIT, the
debugger, the collector or the compiler runs the group before the review (the
skill `generating-test-inputs`), a large change once with a higher number, and
every night does on each platform (below); a pull request has no job of its own
for it.

### The gates in the CI

The development machine ran the end of every batch until 2026-11-30;
since then the pull request does (decided with the user on 2026-11-29 and
2026-11-30), so that the machine stays free and no gate of the end of a
batch can be skipped by hand -- `release-checks`, run only locally, was
once, and a broken build reached `master`.

- **Every push and pull request** (`.github/workflows/tests.yml`): the
  whole commit gate (`commit-full`) on Linux x64, and what can differ there
  (`commit-platform`) on Linux on AArch64 (`ubuntu-24.04-arm`), where the
  AArch64 JIT runs natively, and Windows x64, a step of the job's log for each
  xtask step (`--only`; decided with the user on 2026-12-27). Each platform is
  three jobs: one builds the suites into a nextest archive
  (`cargo xtask archive`, `.github/workflows/archive.yml`), and the group's two
  halves (above, "Gates") run from it at once
  (`.github/workflows/commit-gate.yml`; decided with the user on 2026-12-28).
  Below, "One build a platform". What a platform or a half leaves out xtask
  names, never the workflow, and each step left out says so in its log. What a
  platform leaves out:

  | Step | Beside Linux x64 |
  |---|---|
  | formatting, the specification's book, the issue files, the corpus parse | left out: each reads files and asks the platform nothing |
  | the lint, the type check without debug assertions | whole: only this platform compiles its own `cfg` code, in either profile |
  | the suite | without the tests of `ns-syntax`, and `ns-analyzer`'s integration tests, that `xtask/unreached-tests.txt` lists under `[nothing]`: the front end chooses nothing by platform (the generated profile `platform-ci`; "The tests a gate leaves out"). With the reach record on, so that a listed test that reaches more there fails the gate |
  | the doctests | whole: `Interpreter::enter`'s boot an interpreter, seconds in all |
  | the test guard's lint and tests | whole: it learns that its parent is gone otherwise on every system |
  | the plugin's tests | Windows and macOS all six tasks: the ones that start no binary read the system's paths and the line ends of its checkout, the others start `ns-next` or the analyzer. Linux on AArch64 `debugProcessTest` and `traceFileTest`, which read its machine code: a stopped frame's and the trace's listings. The lexers, the protocol and the breakpoints of the other four do not depend on the processor |
- **By hand, macOS on Apple silicon**: `gh workflow run tests.yml --ref
  <branch> -f os=macos-latest`, or "Run workflow" on the workflow's page,
  and `stress.yml` alike, whose input `os` names the runner. No run starts
  one by itself (decided with the user on 2026-12-26), since GitHub's macOS
  runners were too often not to be had and Linux on AArch64 runs the same
  JIT. What only Apple's system decides -- its pages of 16 KiB, its rules
  for executable memory, its signals -- is checked by such a run alone, once
  before a branch that changes the JIT, the memory layer or the assembler is
  merged.
- **A pull request that changes the runtime**: its `changes` job matches
  the changed paths, a renamed file by its old path too, against
  `.github/runtime-paths.txt` -- the crates `ns-next` is built from, which
  `xtask/src/runtime_paths.rs` holds the list to, and what the gates run
  -- and on a match the runtime's groups run on Linux. It fails closed: a
  diff or a list it cannot read fails it, and with it the pull request.
  Each of the seven stress runs of `stress`, both lowerings, its suite and
  `run-corpus` under its modes, and `images`, `caches` and `benchmarks`
  run from Linux x64's archive, the one its commit gate runs from, a job each.
  `release-checks` and `codegen` build profiles of their own,
  `release-checks` in two jobs, its halves.
- **A pull request that changes `editors/jetbrains/`**:
  `plugin-verification`.
- **A pull request that changes the formal model or what it is held to**
  -- `formal-model/`, the book's two chapters it checks
  (`docs/spec/language/grammar.md`,
  `docs/spec/language/lexical-structure.md`), `crates/ns-syntax/`,
  `crates/ns-analyzer/src/token_dump.rs`,
  `commands/dump_tokens.rs`, `crates/ns-analyzer/src/syntax_dump.rs`
  and `commands/dump_syntax.rs`, the runtime's reader of number
  literals and the arithmetic it reads with
  (`crates/ns-runtime/src/number_literal.rs`,
  `crates/ns-runtime/src/arbitrary_integer/`), whose values the dump
  writes, the analyzer's syntax fixtures
  (`crates/ns-analyzer/tests/fixtures/syntax/`), which
  `syntax-round-trip` reads, the sources the differential runs
  compare (`corpus/`, `goldens/`, `benchmarks/`, the core library),
  the plugin's lexer, `NewspeakDocComments.kt`, `LexerComparisonTest`
  and Gradle build, `xtask/`, `.github/lean-paths.txt` or the workflow
  itself -- **and
  every push to `master`** (`.github/workflows/lean.yml`): `lean` on
  Linux, the pinned elan and Lean toolchain and cargo-nextest
  installed, a JDK 21 and Gradle set up as for the commit gate, and
  Lake's directory cached,
  saved on `master` only. The workflow matches every changed path against
  `.github/lean-paths.txt`, which names the sources and the two chapters,
  what asks for the whole group and what no step of it reads: a pull
  request whose every path is of the first or the last kind runs
  `lean-sources`. It never skips on doubt: a path the list does not name,
  an empty diff, a diff or a list it cannot read, a push and a run by hand
  run the whole group. `xtask/src/lean_paths.rs` holds the list to the
  workflow's triggers, to what the differential runs read and to what the
  dumps name of the runtime, and runs the workflow's own script over a
  scratch repository on Linux and macOS.
- **Every push to `master`**: the commit gate, and `release-checks` and
  `codegen`, which build their profiles into the cache there. Every cache
  is saved on `master` only and only read on a pull request (decided with
  the user on 2026-11-30): the repository's caches are held to 10 GB, the
  least recently used evicted first, and on PR #14 the pull request's
  copies of what `master` held pushed `master`'s macOS Gradle home out,
  so that every plugin task on macOS ran again, 9 minutes of its commit
  gate. Gradle's own cache (`setup-gradle`) writes on `master` only by
  default.
- **Every night that `master` changed, and by hand**
  (`.github/workflows/stress.yml`): `stress-nightly` on Linux on x64 and
  AArch64 and on Windows, an archive each, each platform's runs waiting only for
  its own archive, a job a run; and `release-checks` on AArch64, where the size
  tests pin the types of its JIT. Then 6,000 generated programs run on each of
  the platforms (`.github/workflows/generated.yml`; decided with the user on
  2026-12-30), 3,000 in the debug build, from the platform's archive, and 3,000
  without debug assertions, a build of each job's own. Their jobs wait for the
  platform's stress runs, a failed one too, since an account runs 20 jobs at a
  time. `cargo xtask stress-plan` shares them out: no platform repeats another's
  seeds, and a build's programs, more than one job runs in an hour, are split
  evenly into as few jobs as that needs. By what 400 programs took on each on
  2026-12-30, less a quarter in the debug build, since a program does less work
  than it did, a program is taken to need 3.5 seconds in the debug build on Linux
  on x64, 1.4 on AArch64 and 2.3 on Windows, and 0.8, 0.9 and 1.4 without debug
  assertions (`estimate`), rather too long than too short. That makes five, three
  and five jobs of 37 to 50 minutes, their timeouts three times that.
  The command that repeats a failed program alone stands in the summary. One
  fresh seed serves the whole night. By hand the workflow's form, or `gh
  workflow run stress.yml --ref <branch> -f …`, names what runs: `os`, the
  platform, or all with macOS among them; `run`, one of the seven, all, or the
  generated programs alone, whose number on a platform `programs` says; `modes`,
  any modes in the run's place, `COMPACT_CODE+DISCARD_OPTIMIZED`; `pacing`,
  dense or thin; and `seed`, a fresh one where it is empty. A first job, `plan`,
  checks what was written into it before anything else is built (`cargo xtask
  stress-plan`), and only the archives and the runs asked for follow,
  `release-checks` only beside all of them. Each step's pacing and seed stand in
  its log and in the workflow run's summary, there with the command that fills
  in the form again:

  ```bash
  gh workflow run stress.yml --ref <branch> -f os=ubuntu-24.04-arm -f run=moving-code -f pacing=dense -f seed=12345
  ```

  `.github/workflows/benchmarks.yml` times the Are We Fast Yet
  benchmarks the same nights, a measurement rather than a gate
  ([execution.md](execution.md), "Against Java and CPython"), and
  `.github/workflows/spec.yml` publishes their history beside the
  specification's book (there, "The history on the website").

**One build a platform.** `cargo xtask gates <group> --archive <file>`
(`xtask/src/archive.rs`) extracts the archive over the checkout's `target/`,
since a test names what it starts by the paths cargo built it with, once however
many of a job's steps run from it. Every test step runs the archive's binaries
and builds nothing: the suites, the reach record and the lists of tests through
nextest, `run-corpus` and `parse-corpus` through the archived `ns-next` and
`ns-next-analyzer`, and the plugin's tests against the same two, told by
`NS_NEXT_BINARIES_ARE_BUILT` that no Cargo build is to run. A step that would
build one again is refused. That no test runs another binary than this commit's
is held twice: beside the archive stands the commit it was built from, which must
be the one checked out, and after every step the two binaries must be as they
were extracted. The lint, the type check without debug assertions and the
doctests are compilations the archive does not hold, so they build beside it,
from the dependencies in the cache and against the shipped code that comes with
the archive.

A half runs however its platform's build ended, and fails where that did not
succeed: skipped, it would count as passed with GitHub. The jobs are held to the
groups by `xtask`'s tests over the workflows, the conditions, the `needs` and the
halves among them.

The build saves the caches, on `master` alone: its own, with the dependencies as
the lint and the type check compile them, which it adds only where the entry is
new, and the shipped code. The tasks' binary writes the shipped code itself where
it was built from the sources as they are, and the workflows go on with that
binary (`target/debug/xtask`) rather than through `cargo xtask`: the runtime
embeds the file, so Cargo builds the runtime and the tasks again once it is
written. Both together had cost every job two builds of the runtime, 2.5 minutes
on Linux and 4 on Windows.

Every workflow builds with `CARGO_PROFILE_DEV_DEBUG=line-tables-only`: it
took a quarter off rebuilding the workspace and linking its test binaries
(Linux 4.0 to 3.0 minutes, Windows 6.2 to 4.8) and changes no code, while
a developer's builds keep the full debug info. Windows links with `link.exe`:
linking is at most 6 % of what the workspace's build costs there, 45 s of 780
over four of the development machine's threads, and `rust-lld` brought that build
from 195 s to 190 and one with every dependency from 89 to 99 (2026-12-28). Each job on Windows first stops Windows Update and Defender's
own update, which run at a job's start, and moves `TEMP` from `C:` to the faster
disk the checkout lies on, in 7 seconds. In the first run with it the tasks built
in 81 s, against 125 and 134 before, and the suites in 6.3 minutes, against 10.0
and 9.5; runners differ by a third, so one run does not say what of that the step
gained. Outside the CI the plugin's tests
build the binaries they start as the suite does (`cargo build --workspace --tests`):
`cargo build -p` of one binary resolved `windows-sys` without the
dev-dependencies' features and rebuilt the runtime after the suite, four
to nine minutes of every commit gate on Windows and macOS.

How long each job takes, in minutes, its setup included, on three runs of
PR #31 (2026-12-28), beside PR #14's (2026-11-30). A job's timeout is about
three times its longest:

| Job of a pull request | PR #14 | PR #31 |
|---|---|---|
| commit gate, Linux x64, in one job | 10 to 23, macOS the longest | 24 to 33 |
| commit gate, Linux on AArch64 | - | 19 to 24 |
| commit gate, Windows, in one job | 10 to 23 | 24 to 40 |
| archive | 5 | 6 to 8 |
| `images`, `caches`, `benchmarks` | 4.5, 2.3, 10 | 3, 1, 7 to 9 |
| `release-checks` in one job, `codegen` | 10, 3 | 22 to 34, 6 to 8 |
| plugin verification | - | 13 to 14 |

A stress run's job, a pull request's thin and a night's dense (the first night
of the seven runs, started by hand):

| Run | Pull request | Night, Linux x64 | Linux on AArch64 | Windows |
|---|---|---|---|---|
| `moving-code` | 18 to 24 | 38 | 33 | 50 |
| `suspended-frames` | 7 to 11 | 35 | 28 | 41 |
| `debugger-pauses` | 11 to 18 | 18 | 14 | 26 |
| `debugger-steps` | 11 to 16 | 15 | 11 | 17 |
| `patched-code` | 7 to 11 | 7 | 5 | 12 |
| `interpreter-only` | 6 to 7 | 7 | 4 | 7 |
| `tier-changes` | 4 to 6 | 6 | 4 | 6 |

A night's plan takes 1 minute, its archives 8, 4 and 9, `release-checks` on
AArch64 21. No run takes an hour, so none is split. The seven jobs of a pull
request take 68 to 85 minutes together, both lowerings; a job a mode took 212 in
20 jobs on the same branch the day before, the optimized lowering alone, the
longest 27. A night's seven on Linux x64 take 129 minutes together, against 314
in 18 on 2026-12-27, one a mode and one without the JIT, the longest 66; neither
figure has the archive's job.

The jobs from one build took, in minutes, in run 52307681530 of 2026-12-28, the
first of them; "was" is run 52286050564 of the same day, in which each job built
for itself:

| Job | Linux x64 | Linux on AArch64 | Windows |
|---|---|---|---|
| the build | 5 | 6 | 8 |
| commit gate, the front end's half from the archive | 16 | 6 | 10 |
| commit gate, the runtime's half from the archive | 9 | 11, 2 of them the runner's set-up | 9 |
| the gate in all | 21, was 24 | 17, was 21 in one job | 19, was 30 |

`release-checks-syntax` took 11 minutes there and `release-checks-rest` 18.

Most of `release-checks` is its suite, and one test, the editor's work over every
damaged text, is half of that. It runs a thread a core, so parts of it beside the
other tests would end no sooner than it does whole: alone it took 469 s on four
cores, beside the others 926 s of the suite's 1,030. So it has a job of its own,
with the rest of `ns-syntax`, a package that builds without the runtime, and
starts first there (`.config/nextest.toml`).

Open: [issue 235](../issues/0235-dev-profile-opt-level-2-against-1-is.md),
the dev profile's `opt-level = 2` against 1 is unmeasured on the stress
runs.

### The tests a gate leaves out

A stress switch changes only what the runtime does once it runs, the wide
encoding only what the compiler builds, and a platform only the code that asks
it something, so a test that reaches none of these answers the same under every
mode, and the stress groups leave it out; another platform's gate and the
Docker groups leave out the front end's of them (below). Which tests those are
is measured, never judged by reading the test, since many reach an interpreter
through a helper. In a debug build run with `NS_NEXT_RECORD_REACH=<directory>`,
the first record of each kind in a process writes a marker there named after
the test nextest says is running (`NEXTEST_BINARY_ID`, `NEXTEST_TEST_NAME`,
which a child `ns-next` inherits; `ns_memory::reach`, re-exported as
`ns_runtime::reach`): `runtime` when the process makes an interpreter
(`Interpreter::with_kernel`) or reads a switch other than WIDEN_INSTRUCTIONS
(`StressMode::is_on_in_environment`, `JitState::new_in`'s `NS_NEXT_NO_JIT`),
`program` when a host runs Newspeak code outside the core library's boot
(`Interpreter::run_from_host`, the one way into the run loop: a send, an
instantiation, a loaded image's run, one a decision alone finishes included;
and in `ns-runtime`'s unit tests, which reach both without a run, at an entry
into machine code through `jit::enter_block` and at a safepoint, but not where
a test runs machine code on a frame of its own making through
`jit::stubs::testing`, with no interpreter behind it, which of the modes
EXIT_LOOPS alone reaches, through what the macro assembler emits), `compiler`
when it reads WIDEN_INSTRUCTIONS, which every body the compiler builds asks,
and `platform` when it calls into the system through the memory layer (a
reservation, the page size, the code zone, the native stack) or reaches the
other code that differs by platform: the JIT's register roles (`Roles::of_abi`,
which every machine code built takes, mostly the host convention's), whether
the build has a JIT, a project's paths (`ns-cli`'s `project.rs`:
`locate_program`, `same_path`, `resolve_written_path`), the start of a binary
through the target's runner (`target_runner.rs`'s `command_through`), the order
a directory lists its files in (`ns-tooling`'s `collect_ns_files`), the
formatter's replacing rename (`ns-analyzer`'s `fmt.rs`), a URI's path style
(`file_uri.rs`) and the processor check (`ns-tooling`'s `processor.rs`). That
the readers stay wired is held by `crates/ns-runtime/tests/reach_wiring.rs`:
every string naming a switch in a crate's sources stands in a reader that
records or is called only from `with_kernel`, after its record, and an
`Interpreter` is built nowhere else; and the run loop is entered nowhere but in
`run_from_host`, after its record. Each is one relaxed load after the first,
where a body is compiled or memory reserved, never on the run loop's path, and
nothing in a release build; a marker is written under a temporary name and
renamed into place, so that a killed process leaves none half-written; after
`runtime` a process writes no further marker but `program`, since the two
decide alone, so that most tests leave two files.

`cargo xtask unreached-tests` runs the default profile's suite with the
record on and writes `xtask/unreached-tests.txt`: every test that recorded
no `program`, under the heading of what it did record, but `ns-memory`'s,
which is the platform layer itself. A test under `[runtime]` makes an
interpreter or reads a switch and runs no Newspeak code but the boot every
other test runs. `cargo xtask nextest-config` appends generated profiles to
`.config/nextest.toml` in `target/xtask/nextest.toml` -- a file, since a filter
would pass Windows' 32 KiB command line -- each inheriting its parent's
overrides and narrowing its filter: `platform` (`default` without the front
end's listed tests, for `linux` and `aarch64`, which write it in the
container), `platform-ci`, the same with the settings of `ci`, for
`commit-platform`, and one a stress run,
`stress-<run>`, and `stress-modes` for modes set by hand, all of `stress`.

What the stress runs leave out (decided with the user on 2026-12-27), a pull
request's and a night's alike, every test of it in `commit-full`:

- **the converted goldens** (`converted_goldens`), in every run: the goldens'
  bodies again;
- **the goldens with the profile** (`golden_with_the_profile::`), but in
  `tier-changes`, which changes tiers where the counting tables are handed over;
- **the listed tests**, which run no Newspeak program. `patched-code` keeps all
  that reach the runtime or the compiler, since they build what
  `WIDEN_INSTRUCTIONS` widens. `moving-code` keeps those that reach the runtime
  -- installs, the code zone, collections made by hand and what the boot built
  are tested there -- but for the optimizer's own (`jit::optimizing::`), whose
  compiles the goldens make too and which take longest, and `ns-cli`'s
  `debug_metadata`. `tier-changes` keeps the comparison of a body assembled for
  the other architecture (`jit::cross_assembly_tests::`);
- **the goldens' entries of `OPTIMIZE_EARLY`** where the run has the mode or one
  that implies it;
- **the generated number arithmetic** (`number_differential`), but in
  `moving-code`, `suspended-frames` and `interpreter-only`: minutes of
  arithmetic whose boxed floats a collection moves, or which the interpreter
  alone computes;
- **four tests that set the modes of their processes themselves**, whatever the
  environment says, by name: `every_mode_of_a_stress_run_acts_beside_the_others`
  and the golden harness's `an_entry_of_two_stress_modes_runs_with_both_on`,
  `an_entry_whose_stress_mode_never_acts_fails` and
  `an_entry_of_machine_code_passes_where_none_can_run`.

A rule by name that no test answers to, and a call no test is left for, fail the
run before it starts. Modes set by hand run over every test some run keeps,
`debug_metadata` where `WIDEN_INSTRUCTIONS` is among them.

`commit-full` and the local `commit` run the suite with the record on and fail,
naming them, when a listed test now reaches more than the list says or is not
there any more (a renamed or removed test's entry, told from the names of every
test, whatever the local gate runs), and when a golden trial of a program that
runs to status 0 recorded no `program` -- the sentinel that the record still
sees the child `ns-next`; they name, without failing, the tests that run no
program but are not listed. A test the list does not name, a new one, runs
everywhere.

The list is measured on the development machine, Windows on x64, and held to
the suite there and on Linux on x64, where the CI runs it whole. A test that
reaches more on Linux than on Windows fails there, until a reach mark that
Windows reaches too takes it off the list. The names are the same on both: a
check cut into windows of a file's bytes names them by the text with its line
ends counted as one character (`crates/ns-analyzer/tests/corpus.rs`), since a
checkout on Windows has them as two, and the few listed tests only Windows
builds stand in `ONLY_ON_WINDOWS` (`xtask/src/unreached.rs`). A test that
exists only on another platform (`#[cfg(unix)]`, say) is in no list and runs
everywhere.

What another platform leaves out is decided by package, since the record sees
only the choices that are marked: the listed tests of `ns-syntax`, and of
`ns-analyzer`'s integration tests, that stand under `[nothing]`
(`is_left_out_beside_linux` in `xtask/src/unreached.rs`). They are nearly all of
what the listed tests cost, and every other listed test runs everywhere.
That they answer the same is held three ways. A test reads the sources of the
two packages, their tests and what they are built from, and refuses a choice by
platform -- a `cfg` in any form, the constants in `std::env::consts`, a path's
separator, a module of `std::os` or `std::arch` -- outside the parts of the
runtime that only a test which recorded a reach gets to. The three files there
that do choose are listed with the number of their choices and the reason no
test left out reaches one (`CHOOSING`), and one more or fewer fails. Windows'
checkout may have carriage returns in the sources these tests read, and
`crates/ns-syntax/tests/line_endings.rs` reads every source under `goldens/`,
`corpus/modules/`, the core library and `benchmarks/` with either line end, on
every platform, and finds the same tokens, comments and refusals at the same
places and the same text from the formatter, up to its line ends. And a test
that Windows alone builds is left out nowhere. What no check sees is a
difference inside the standard library or a dependency from outside the
workspace.

On every platform the tests that do run are held to the list too: the gate runs
them with the record on and fails, naming them, when one reaches more than the
list says, as a test that reaches platform-dependent code on AArch64 alone
would. The platform sites above are named, not proven complete.

A check that runs over many inputs is split into trials that nextest runs
in parallel, not kept as one test that runs alone at the end of the suite
while the other cores idle: each is a `harness = false` binary on
`libtest-mimic`, as the golden runners are --
`crates/ns-analyzer/tests/corpus.rs` (the analysis over every module and
every cut of one, the kernel in windows of its bytes, the other modules in
groups), `crates/ns-runtime/tests/image_truncations.rs` (every truncation
of three images, in parts) and `crates/ns-cli/tests/image_corruptions.rs`
(the corruption sweep of a built image, in parts). A trial is a process of
its own, so cheap inputs share one. What bounds the suite's wall time is
the longest test that cannot be split: the compilations of a body past the
register ceiling, a few seconds each in a debug build.

The invocations above are Git Bash syntax; the nineteen stress modes do anything
only in a debug build, `NS_NEXT_NO_JIT` in every build ([memory.md](memory.md),
"The stress mode `MOVE_OBJECTS`", "The gates the collector needs",
"Generations"; [dispatch.md](dispatch.md), "Invalidation";
[execution.md](execution.md), "The compact instruction encoding", "Suspending
and resuming", "The code zone", "The optimizing tier's foundation",
"Speculation", "Inlining"; [debugger.md](debugger.md), "The stress mode
`PAUSE_DEBUGGER`", "The stress mode `PATCH_STATEMENTS`", "The stress mode
`STEP_DEBUGGER`"). A debug build refuses a variable `NS_NEXT_STRESS_<NAME>` that
names no mode, whatever its value -- `ns-next` with exit status 2 before the
program runs, an interpreter embedded elsewhere by a panic -- since a misspelt
name would switch nothing on and leave a run green
(`crates/ns-runtime/src/stress/mod.rs`). That module's `StressMode` is the one
list of the modes, and `Stress` the one struct that holds an interpreter's:
which are on, their schedules and how often each has acted
(`Interpreter::set_stress`, `Interpreter::stress_count`). EXIT_LOOPS and
WIDEN_INSTRUCTIONS are decided per process, by the environment alone. Two
more variables switch no mode on and time those the environment does,
`NS_NEXT_STRESS_PACING`, `thin` or `dense`, and `NS_NEXT_STRESS_SEED`, a whole
number, and any other value of either but the empty one is refused alike
([memory.md](memory.md), "Thin pacing and a seed"). The modes act during the
boot as in a program's run, but each schedule, count and countdown starts afresh
at the boot's end (`Interpreter::restart_stress`), and the size the schedules
are paced by counts live table entries, never a table indexed by a symbol's
number, so a mode acts at the same places of a program whether the boot decoded
the embedded shipped code or compiled the source, and whatever ran on the thread
before: a focused stress run after a Rust edit, whose artifact is stale, meets a
test as the CI does, but for the global cache's group placement and miss count,
which a symbol's number decides and which never change a result
([core-library.md](core-library.md), "The embedded shipped code";
`r[vm.compiler.boot-path-invisible]`). Under the stress mode `OPTIMIZE_EARLY`
the back-off of a body whose optimized code was abandoned or made not entrant is
void, the budget times 4 to the version still 0, so a body is optimized again at
its next spend until it is refused, one failure past its last version. Clippy's
gate includes `min_ident_chars` (`clippy.toml`), which refuses identifiers of
one or two characters: names are written out (`CLAUDE.md`, "Conventions"). It
also includes `cast_possible_truncation` and `cast_sign_loss`, so a narrowing
cast outside tests states the bound that makes it exact, and
`allow_attributes_without_reason`, so every lint exception states its reason.

Never judge performance from a debug build; `cargo build --workspace --release`
is the one to measure, and every binary a measurement compares — the current
tree included — is built with the same explicit `RUSTFLAGS`, which pin
function alignment so that code placement cannot confound the comparison;
the shipped build is unpinned ([execution.md](execution.md), "What removing
the re-entries moved", the protocol). The suite's tests that hold a type to
the size the hot path was measured at run only without debug assertions;
`cargo xtask gates release-checks` runs the suite so, in the profile
`release-checks`, which is `release` without its fat LTO and single codegen
unit -- a type's size does not depend on either, and the build takes well
under a minute instead of minutes. Nothing is measured with it. The same
group lints `ns-runtime` for `aarch64-pc-windows-msvc`, a target without
a JIT, where nothing under `cfg(ns_jit)` is compiled, so that the
interpreter keeps building where the JIT is not -- no other gate builds
that configuration -- and for `aarch64-apple-darwin`, Apple's JIT, which no other gate
builds (`memory` lints its `MAP_JIT` code zone).

`cargo xtask gates codegen` reads the machine code instead of running it:
`cargo asm` (`cargo-show-asm`) writes the listing of `ns-runtime`'s lib in
the `release` profile for `x86_64-pc-windows-msvc`, into `target/codegen`,
and each out-of-line function of the send, push and return path is held to
a budget of instructions and of 16- or 32-byte stack loads over narrower
stores (`xtask/src/codegen.rs`, whose table says which functions and why
each budget is what it is). A function over its budget fails the gate; a
change that passes one for a reason is measured and raises the budget in
the same commit, and a toolchain update re-measures every budget by the
same rule in the commit that bumps the toolchain. The listing is the
rlib's, before the binary's fat LTO, so where LTO inlines across crates
the shipped binary's code can differ; the gate holds the code the crate
itself decides. `cargo xtask codegen <tree>` checks another checkout, an
older commit exported there, against the same budgets.

## Deviations from the language specification

Every place where ns-next differs from
`docs/references/newspeak-spec.pdf` is a rule of the specification of
ns-next (`docs/spec/`), and its appendix, "Differences from Bracha's
Newspeak", lists them all: a difference ns-next adopted as its own rule,
with what Bracha says, what the book says and why, and a construct
Bracha requires that ns-next does not build yet, a *gap*, whose rule
(an identifier with the segment `gap`) says what ns-next does instead.
Two of the adopted rules answer a program written to Bracha's
specification differently at exit status 0: a non-integral literal is a
binary `Float` (`r[semantics.literal.float]`), and a string literal is
not normalized to NFC (`r[semantics.literal.string]`). Of the gaps a
program meets, an asynchronous send and a pattern literal signal an
error naming the gap (`r[semantics.gap.pattern]`), and a tuple literal
answers a mutable `Array` (`r[semantics.gap.immutable-array]`).

A gap whose program has an answer Bracha's specification fixes may have
a golden recorded as `skipped`, stating that answer, so that closing the
gap is deleting the `skipped` line; no golden is skipped today.

## What lives elsewhere

- **`CLAUDE.md`** — the invariants that are easy to break, each of which has
  already produced a real defect. Load-bearing for anyone working in the
  repository; the reasoning behind each one is in these documents.
- **`docs/PROGRESS.md`** — milestone chronology: what was completed and
  when. These documents describe the design; that one records the
  milestones.
- **`docs/OPEN-WORK.md`** — under "Next", the next piece of work, naming
  its issues.
- **`docs/ROADMAP.md`** — the road to a high-performance VM: its steps in
  their order, each with its goal and reason, a built one pointing at its
  milestone, an open one naming its issues.
- **`docs/issues/`** — everything still to be done, one file an issue:
  defects and gaps, the specification's gaps, missing tests, planned
  features, unexplained measurements, open design questions and research
  directions, each with its full text and where it is explained; its
  `README.md` says how an issue is filed and closed and holds the index of
  the open ones.
- **`docs/RUNTIME-COMPARISON.md`** — improvements to ns-next drawn from
  comparing it with other Newspeak runtimes and their designs, ranked,
  each worked out in a document under `docs/runtime-comparison/`. They
  are open topics of interest, not decided work and no order to work
  through; they are named when the question is what ns-next could do
  next, beside `docs/OPEN-WORK.md`'s "Next".
- **`docs/superpowers/plans/`** — implementation plans, dated. A plan is an
  execution record of finished work and is legitimately historical, so it is not
  a living document and is left as written.
- **`docs/references/`** — the primary sources, with `PROVENANCE.md` recording
  what each one is and why it is here: the specification and its
  transcription in the tree, the other papers downloaded by
  `cargo xtask references`, since several are under their publishers'
  copyrights.
