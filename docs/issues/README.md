# Issues

Everything ns-next still has to do lives here, one file an issue:
defects and gaps, deviations from the specification, missing tests,
cleanups, planned work, investigations of measurements, open design
questions and research directions. [OPEN-WORK.md](../OPEN-WORK.md) says
what comes next, [ROADMAP.md](../ROADMAP.md) the order of the large
steps, and each design document names the open issues of its mechanism
in an `Open:` paragraph. The skill `filing-an-issue`
(`.claude/skills/filing-an-issue/SKILL.md`) says how an issue is filed,
worked on and closed.

## An issue's file

[TEMPLATE.md](TEMPLATE.md) describes an issue's file -- its name, its
header, the headings of its body by kind and the `### Resolution` and
`### Rationale` a closed issue ends with -- and holds a new issue to
copy.

## Open issues

<!-- index -->
| # | Title | Kind | Areas | Priority |
|---|---|---|---|---|
| [130](0130-application-lists-declared-slots-of-its-whole-chain.md) | An application lists the declared slots of its whole chain, quadratic in its depth | bug | interpreter, memory | P1 |
| [194](0194-mirror-on-future-program-resolved-answers-by-when.md) | A mirror on a future the program resolved answers by when the collector ran | bug, wrong-output | library, memory | P1 |
| [276](0276-started-stopwatch-carried-across-snapshot-reads-wrong-time.md) | A started `Stopwatch` carried across a snapshot reads a wrong time in another process | bug, wrong-output | library, image | P1 |
| [277](0277-valid-method-whose-body-is-one-long-chain.md) | A valid method whose body is one long chain of messages aborts `ns-next run` | bug | compiler, debugger | P1 |
| [279](0279-read-only-local-closure-captures-before-its-initializer.md) | A read-only local a closure captures before its initializer runs reads nil under the optimized lowering | bug, wrong-output | compiler | P1 |
| [280](0280-exception-pass-with-no-outer-handler-returns-into.md) | `Exception>>pass` with no outer handler returns into the handler that sent it | bug, wrong-output | library | P1 |
| [287](0287-program-chosen-size-can-get-process-oom-killed.md) | A program-chosen size can get the process OOM-killed on an overcommitting system | bug | memory, library | P1 |
| [288](0288-large-array-bytearray-or-weakarray-that-fits-old.md) | A large `Array`, `ByteArray` or `WeakArray` that fits the old space but not its free room still aborts | bug | memory | P1 |
| [289](0289-running-out-of-memory-aborts-the-process.md) | Running out of memory aborts the process; there is no Newspeak-level out-of-memory error | bug | memory, library | P1 |
| [290](0290-writing-image-of-more-than-about-four-billion.md) | Writing an image of more than about four billion objects aborts instead of refusing | bug | image | P1 |
| [305](0305-string-withall-answers-nil-for-argument-that-answers.md) | `String withAll:` answers nil for an argument that answers `isKindOfArray` or `isKindOfString` true without being one | bug, wrong-output | library | P1 |
| [308](0308-a-float-floored-can-answer-the-divisor-itself.md) | A `Float`'s floored `\\` can answer the divisor itself | bug, wrong-output | library | P1 |
| [309](0309-exact-divisor-too-small-for-double-beside-float.md) | An exact divisor too small for a double beside a `Float` signals division by zero | bug | library | P1 |
| [432](0432-parse-takes-a-mebibyte-of-stack-for-128-levels-in-open-methods.md) | `parse` takes about a mebibyte of a debug build's stack for 128 nested classes in open methods | bug | syntax | P1 |
| [447](0447-a-stored-evaluation-block-reads-an-inlined-temporary-after-its-end.md) | A block an evaluation stores reads an inlined block's temporary after its end | bug, wrong-output | debugger, compiler | P1 |
| [460](0460-a-debugger-that-goes-right-after-a-restart-panics-the-vm.md) | A debugger that goes right after a restart or a forced return panics the VM | bug | debugger | P1 |
| [1](0001-a-saved-modules-text-cannot-be-hot-swapped.md) | A saved module's text cannot be hot-swapped into a running program from the debugger | enhancement | debugger, plugin, tooling, library | P2 |
| [2](0002-a-whole-application-cannot-be-developed-in-the.md) | A whole application cannot be developed in the debugger from an empty world | enhancement | debugger, plugin, tooling | P2 |
| [3](0003-optimized-code-makes-no-frame-object-for-an.md) | Optimized code makes no frame object for an inlined activation and no non-local return into an inlined home | enhancement | jit | P2 |
| [6](0006-resolver-limit-of-1-024-clauses-has-no.md) | The resolver's limit of 1,024 `<:` clauses has no rule in the language chapters | specification | compiler | P2 |
| [9](0009-edit-and-continue-of-running-activations-is-not.md) | Edit-and-continue of running activations is not built | enhancement | debugger, interpreter, jit, memory | P2 |
| [13](0013-a-block-the-interpreter-pushes-itself-pays-the.md) | A block the interpreter pushes itself pays the bridge into its machine code | performance | jit, interpreter | P2 |
| [15](0015-a-leaf-call-decides-its-send-again-and.md) | A leaf call decides its send again and finds its call site by a hash lookup | performance | jit, interpreter | P2 |
| [23](0023-linux-aarch64s-stress-modes-the-code-zones-bsd.md) | The code zone's BSD paths run under no gate, and Apple's JIT under none that starts by itself | missing-test | jit, memory, tooling | P2 |
| [30](0030-road-step-8s-fourth-stage-left-the-stubs.md) | Road step 8's fourth stage left the stubs, the barrier and the reclamation partly untested | missing-test | jit, memory | P2 |
| [33](0033-the-architecture-scan-misses-a-register-built-directly.md) | The architecture scan misses a register built directly, re-exported or aliased outside `jit/` | missing-test | jit, tooling | P2 |
| [35](0035-the-miss-leaf-counts-an-entry-the-interpreter.md) | The miss leaf counts an entry the interpreter counts again | bug | jit | P2 |
| [36](0036-the-cells-and-the-application-ids-verification-is.md) | The cells' and the application ids' verification is loose in two places | missing-test | jit | P2 |
| [41](0041-road-step-8s-third-stage-left-the-overflow.md) | Road step 8's third stage left the overflow depth, transfers and safepoints at compiled pushes untested | missing-test | jit | P2 |
| [47](0047-polymorphic-and-megamorphic-sites-count-no-receiver-frequencies.md) | Polymorphic and megamorphic sites count no receiver frequencies | enhancement | jit, interpreter | P2 |
| [48](0048-the-optimizing-compiler-runs-synchronously-at-the-safepoint.md) | The optimizing compiler runs synchronously at the safepoint, on no thread of its own | enhancement | jit | P2 |
| [49](0049-the-optimizing-tier-has-no-escape-analysis-and.md) | The optimizing tier has no escape analysis and no late inlining, so a value object is always allocated | enhancement | jit, memory | P2 |
| [50](0050-the-optimizing-tier-has-no-range-analysis.md) | The optimizing tier has no range analysis | enhancement | jit | P2 |
| [56](0056-the-optimizing-tiers-first-stage-left-test-gaps.md) | The optimizing tier's first stage left test gaps | missing-test | jit | P2 |
| [58](0058-about-one-nbody-run-in-thirty-five-is.md) | About one NBody run in thirty-five is slow since its `do:` block is eliminated | investigation | jit | P2 |
| [95](0095-vm-run-reloads-mutator-pointer-from-its-frame.md) | `vm::run` reloads the `Mutator` pointer from its frame | investigation | interpreter | P2 |
| [96](0096-builtins-execute-result-comes-back-through-store-forwarding.md) | `builtins::execute`'s result comes back through a store-forwarding stall | performance | interpreter | P2 |
| [99](0099-bench-megamorphic-ns-is-1-3-to-3.md) | `bench_megamorphic.ns` is 1.3 to 3.1% slower since road step 5b1, undiagnosed | investigation | interpreter | P2 |
| [101](0101-boot-from-source-spends-3-4-ms-parsing.md) | A boot from source spends 3.4 ms parsing `Kernel.ns` | performance | syntax | P2 |
| [102](0102-release-binary-without-embedded-shipped-code-boots-from.md) | A release binary without the embedded shipped code boots from source silently | enhancement | tooling | P2 |
| [107](0107-tail-send-keeps-its-sender-tail-calls-are.md) | A tail send keeps its sender: tail calls are not eliminated | spec-deviation | interpreter, debugger | P2 |
| [109](0109-initializeslot-checks-value-slot-on-every-store-not.md) | `InitializeSlot` checks a value's slot on every store, not once per activation | performance | interpreter | P2 |
| [116](0116-road-step-6-arrays-part-is-1-7.md) | Road step 6's arrays part is +1.7% on NBody, not measured again alone | investigation | memory, interpreter | P2 |
| [121](0121-arbitraryinteger-gcd-is-quadratic-and-image-decoder-runs.md) | `ArbitraryInteger::gcd` is quadratic, and the image decoder runs it on every fraction | performance | library, image | P2 |
| [132](0132-a-program-cannot-set-its-exit-status.md) | A program cannot set its exit status | enhancement | library, tooling | P2 |
| [133](0133-chains-5-4-4-are-not-parsed.md) | Chains (`:\|`, §5.4.4) are not parsed | spec-deviation | syntax | P2 |
| [134](0134-object-literals-5-1-10-are-not-parsed.md) | Object literals (§5.1.10) are not parsed | spec-deviation | syntax, compiler | P2 |
| [135](0135-table-of-shipped-modules-is-still-host-and.md) | The table of shipped modules is still the host's, and user modules have no file-system fallback | enhancement | library, interpreter | P2 |
| [139](0139-decimal-and-its-literal-are-not-built.md) | `Decimal` and its literal are not built | spec-deviation | library, syntax | P2 |
| [140](0140-tuple-literal-is-mutable-array-and-read-only.md) | A tuple literal is a mutable `Array`, and the read-only and value collections are not built | spec-deviation | library, compiler | P2 |
| [141](0141-pattern-literal-signals-gap-pattern-matching-is-not.md) | A pattern literal signals the gap: pattern matching is not built | spec-deviation | library, compiler | P2 |
| [142](0142-no-mirror-answers-a-declaration-metadata.md) | No mirror answers a declaration's metadata | spec-deviation | library, image | P2 |
| [143](0143-image-cannot-suspend-running-program-and-resume-it.md) | An image cannot suspend a running program and resume it | enhancement | image, interpreter | P2 |
| [144](0144-running-world-image-is-trusted-no-dataflow-check.md) | A running world's image is trusted: no dataflow check lets it be untrusted input | enhancement | image | P2 |
| [147](0147-exception-stop-comes-only-after-fast-path-answered.md) | An exception stop comes only after a fast path answered the `defaultAction` override or the handler's `cull:` | bug | debugger | P2 |
| [154](0154-stop-stashes-new-root-for-every-mention-of.md) | A stop stashes a new `Root` for every mention of a value, and value ids wrap after 2^32 | bug | debugger | P2 |
| [158](0158-compiling-image-text-again-for-debugger-metadata-grows.md) | Compiling an image's text again for the debugger's metadata grows the interner | bug | debugger, image, memory | P2 |
| [165](0165-superseded-bodies-stay-patched-until-breakpoint-set-is.md) | Superseded bodies stay patched until a breakpoint set is sent again | bug | debugger | P2 |
| [168](0168-setbreakpoints-after-install-counts-lines-in-older-text.md) | A `setBreakpoints` after an install counts lines in the older text | bug | debugger | P2 |
| [169](0169-a-pause-racing-a-stop-stops-twice.md) | A pause racing a stop stops twice | bug | debugger | P2 |
| [170](0170-caught-and-uncaught-exception-breakpoints-share-one-class.md) | Caught and uncaught exception breakpoints share one class list | bug | debugger, plugin | P2 |
| [171](0171-an-unverified-method-breakpoint-warns-at-every-resend.md) | An unverified method breakpoint warns at every resend | bug | plugin | P2 |
| [172](0172-an-exception-stop-bypasses-the-platform-breakpoint-handling.md) | An exception stop bypasses the platform's breakpoint handling | bug | plugin | P2 |
| [173](0173-module-shown-by-reference-keeps-its-first-text.md) | A module shown by reference keeps its first text in the plugin after an install | bug | plugin, debugger | P2 |
| [176](0176-failed-condition-at-exit-by-unwind-loses-its.md) | A failed condition at an exit by an unwind loses its text | bug | debugger | P2 |
| [177](0177-an-evaluation-abort-names-no-evaluation.md) | An evaluation abort names no evaluation | bug | debugger | P2 |
| [178](0178-shipped-module-root-class-object-is-not-withheld.md) | A shipped module's root class object is not withheld everywhere | bug | debugger | P2 |
| [179](0179-nsnext-instances-of-unknown-class-answers-empty-page.md) | `nsNext/instances` of an unknown class answers an empty page | bug | debugger | P2 |
| [185](0185-module-declared-from-source-is-no-module-of.md) | A module declared from source is no module of the tools, and no Newspeak code makes its class object | bug | debugger, devtool, library | P2 |
| [186](0186-no-test-pins-debugger-evaluation-at-install-collection.md) | No test pins a debugger evaluation at the install's collection safepoint | missing-test | debugger, library | P2 |
| [187](0187-syntax-error-found-while-splicing-install-edits-reports.md) | A syntax error found while splicing an install's edits reports a line of a text no builder shows | bug | library, interpreter | P2 |
| [188](0188-no-mirror-reaches-an-activation-or-a-thread.md) | No mirror reaches an activation or a thread | spec-deviation | library, debugger | P2 |
| [189](0189-body-has-no-link-to-declaration-text-that.md) | A body has no link to the declaration text that compiled it | enhancement | image, library | P2 |
| [190](0190-an-object-mirror-cannot-evaluate-or-perform.md) | An object mirror cannot `evaluate:` or `perform:` | enhancement | library | P2 |
| [196](0196-there-are-no-actors-asynchronous-send-signals-gap.md) | There are no actors: an asynchronous send signals the gap | spec-deviation | interpreter, memory, library | P2 |
| [197](0197-an-ephemeron-finalizer-is-held-and-never-run.md) | An ephemeron's finalizer is held and never run | enhancement | memory, library | P2 |
| [200](0200-editor-misses-reserved-id-in-program-file-that.md) | The editor misses a reserved id in a program's file that stands at a shipped source's place | bug | analyzer | P2 |
| [201](0201-disasm-initializer-leaves-out-factory-of-class-that.md) | `disasm --initializer` leaves out the factory of a class that declares none | bug | analyzer | P2 |
| [203](0203-language-server-has-no-go-to-definition-and.md) | The language server has no go to definition and no find usages | enhancement | analyzer | P2 |
| [211](0211-doc-comment-prose-is-not-escaped-as-html.md) | A doc comment's prose is not escaped as HTML | bug | analyzer, plugin | P2 |
| [215](0215-there-is-no-profiler-measuring-time-per-method.md) | There is no profiler measuring time per method and per send site | enhancement | devtool | P2 |
| [216](0216-developer-tool-stage-4-ns-next-shell-is.md) | The developer tool's stage 4, `ns-next shell`, is not built | enhancement | devtool | P2 |
| [217](0217-ide-debug-session-is-not-reachable-as-mcp.md) | The IDE's debug session is not reachable as MCP tools | enhancement | plugin, debugger | P2 |
| [221](0221-a-forwarding-proxy-breaks-the-contract-of-identity.md) | A forwarding `Proxy` breaks the contract of `==` and `=` | design-question | library, interpreter | P2 |
| [225](0225-a-private-slot-of-a-mixin-applied-twice.md) | Which application's private slot a lower method reads is unpinned for a mixin applied twice | design-question | interpreter, compiler | P2 |
| [227](0227-no-setclass-changes-an-object-to-another-shape.md) | No `setClass:` changes an object's class to one of another shape | design-question | library, memory, interpreter | P2 |
| [234](0234-an-image-writes-a-lazy-slot-value.md) | An image writes a lazy slot's value, so a filled hash table can outlive its keys' hashes | design-question | image, library | P2 |
| [237](0237-parsercombinators-and-splay-run-slower-than-primordial-soup.md) | ParserCombinators and Splay run slower than Primordial Soup's interpreter | investigation | jit, interpreter | P2 |
| [238](0238-interpreter-runs-at-0-2-to-0-6.md) | The interpreter runs at 0.2× to 0.6× Primordial Soup's | investigation | interpreter | P2 |
| [239](0239-what-stage-1-of-debugger-moved-is-partly.md) | What stage 1 of the debugger moved is partly unexplained and partly unmeasured | investigation | debugger, interpreter | P2 |
| [240](0240-cd-runs-20-6-times-behind-java.md) | CD runs 20.6 times behind Java | investigation | jit | P2 |
| [241](0241-storage-is-one-send-and-object-heavy-program.md) | Storage is the one send- and object-heavy program still near CPython | investigation | jit, memory | P2 |
| [242](0242-interpreter-eight-helpers-vm-run-no-longer-inlines.md) | The interpreter's eight helpers `vm::run` no longer inlines are not measured by the final protocol | investigation | interpreter | P2 |
| [246](0246-bench-signal-ns-is-0-9-slower-for.md) | `bench_signal.ns` is 0.9% slower for the inline count of an abandoned body's entries | investigation | jit | P2 |
| [247](0247-bench-recursion-ns-is-0-7-slower-than.md) | `bench_recursion.ns` is 0.7% slower than `master` after the reifying twin | investigation | jit | P2 |
| [248](0248-interpreter-is-1-35-slower-than-before-stage.md) | The interpreter is 1.35% slower than before stage 3 | investigation | interpreter | P2 |
| [250](0250-deltablueton80-is-0-9-slower-after-overlapping-register.md) | DeltaBlueTon80 is 0.9% slower after overlapping the register windows | investigation | interpreter | P2 |
| [251](0251-send-and-return-functions-move-with-collector-code.md) | The send and return functions move with the collector's code size | investigation | interpreter, memory | P2 |
| [258](0258-eden-first-touch-costs-short-allocating-programs-1.md) | Eden's first touch costs the short allocating programs 1.5% to 6.8% | investigation | memory | P2 |
| [261](0261-mandelbrot-bench-loop-ns-and-nbody-are-slower.md) | Mandelbrot, `bench_loop.ns` and NBody are slower after the object space | investigation | memory | P2 |
| [262](0262-bench-block-ns-is-4-4-slower-since.md) | `bench_block.ns` is 4.4% slower since the value conditions | investigation | interpreter | P2 |
| [263](0263-bench-new2-ns-is-3-6-slower-since.md) | `bench_new2.ns` is 3.6% slower since `Top`, `Value` and `Number` | performance | interpreter | P2 |
| [264](0264-bench-loop-ns-and-bench-block-ns-are.md) | `bench_loop.ns` and `bench_block.ns` are 1.4–1.9% slower after removing the re-entries | investigation | interpreter | P2 |
| [265](0265-bench-newarg-ns-and-bench-new-ns-are.md) | `bench_newarg.ns` and `bench_new.ns` are slower without primitive methods, and four instantiating sources after mixin application | investigation | interpreter, library | P2 |
| [266](0266-bench-do-ns-shifts-without-cause-on-code.md) | `bench_do.ns` shifts without a cause on code a change does not execute | investigation | interpreter | P2 |
| [273](0273-collections-remaining-cost-havlak-6-3-and-deltablue.md) | The collections' remaining cost: Havlak +6.3% and DeltaBlue +4.7% | performance | library | P2 |
| [281](0281-level-over-shipped-class-side-cannot-be-written.md) | A level over a shipped class side cannot be written into an image | bug | image | P2 |
| [282](0282-refusal-of-level-over-shipped-class-side-prints.md) | The refusal of a level over a shipped class side prints the mixin as `class side` | bug | image | P2 |
| [283](0283-plugin-debugger-test-timed-out-once-under-load.md) | A plugin debugger test timed out once under load | bug | plugin, debugger | P2 |
| [284](0284-debugger-test-runs-close-to-its-event-wait.md) | A debugger test runs close to its event wait under MOVE_OBJECTS | bug | debugger, memory | P2 |
| [286](0286-manifest-quotes-range-with-control-or-format-character.md) | The manifest quotes a range with a control or format character raw | bug | library | P2 |
| [291](0291-load-print-source-of-project-prints-every-module.md) | `load --print-source` of a project prints every module's source with nothing between them | bug | image, tooling | P2 |
| [292](0292-disasm-of-an-artifact-reaches-module-0-only.md) | `disasm` of an artifact reaches module 0 only | bug | analyzer, image | P2 |
| [293](0293-into-initializer-that-is-still-running-ends-run.md) | A `^` into an initializer that is still running ends the run as an internal error | bug | interpreter | P2 |
| [294](0294-ready-made-instance-decoded-from-image-is-not.md) | A ready-made instance decoded from an image is not re-checked against §3.1.1's value conditions | bug | image | P2 |
| [295](0295-load-does-not-check-that-mixin-level-sits.md) | Load does not check that a mixin level sits directly above a class of its applying row | bug | image | P2 |
| [296](0296-an-own-index-bound-is-unchecked-at-load.md) | An `own_index` bound is unchecked at load | bug | image | P2 |
| [297](0297-memory-bound-under-crafted-artifact-is-proportional-but.md) | The memory bound under a crafted artifact is proportional but large | bug | image | P2 |
| [298](0298-list-reservation-in-image-decoder-is-capped-in.md) | A list's reservation in the image decoder is capped in elements, not bytes | bug | image | P2 |
| [301](0301-image-encoder-does-not-refuse-module-class-handed.md) | The image encoder does not refuse a module class handed twice | bug | image | P2 |
| [302](0302-object-printstring-answers-object-for-every-object-whose.md) | `Object>>printString` answers `an Object` for every object whose class does not override it | bug | library | P2 |
| [303](0303-indexedcollection-range-checks-refuse-non-integer-bound-with.md) | `IndexedCollection`'s range checks refuse a non-Integer bound with another receiver | bug | library | P2 |
| [304](0304-number-to-by-do-with-step-of-0.md) | `Number>>to:by:do:` with a step of 0 never ends from a receiver at most `stop` | bug | library | P2 |
| [306](0306-instance-of-program-subclass-of-string-passes-string.md) | An instance of a program's subclass of `String` passes the String checks it then fails | bug | library | P2 |
| [307](0307-hash-that-answers-no-integer-surfaces-as-does.md) | A `hash` that answers no Integer surfaces as "does not understand `#\\`" from a `Map` or a `Set` | bug | library | P2 |
| [310](0310-ns-root-declaring-packageusing-is-refused-with-message.md) | A `.ns` root declaring `packageUsing:` is refused with the message meant for a factory that takes the platform | bug | tooling | P2 |
| [311](0311-editor-recovery-keeps-only-first-of-more-than.md) | `parse`'s diagnostics stop at the depth limit in a run of more than 128 unclosed methods | bug | syntax | P2 |
| [312](0312-editor-recovery-work-budget-is-the-whole-parse.md) | `parse`'s recovery work budget is the whole parse's | bug | syntax | P2 |
| [313](0313-editor-recovery-gives-two-diagnostics-for-one-missing.md) | Editor recovery gives two diagnostics for the one missing `=` of `class Module () (` | bug | syntax | P2 |
| [314](0314-editor-recovery-can-describe-one-token-two-ways.md) | `parse` can describe one token two ways at one span | bug | syntax | P2 |
| [315](0315-plugin-structure-view-keeps-stale-tree-after-timeout.md) | The plugin's structure view keeps a stale tree after a timeout and sends duplicate requests | bug | plugin | P2 |
| [316](0316-core-library-breakable-lines-need-analyzer-and-ns.md) | The core library's breakable lines need the analyzer and `ns-next` to be one build | bug | analyzer, plugin | P2 |
| [317](0317-project-plugin-once-took-for-newspeak-project-keeps.md) | A project the plugin once took for a Newspeak project keeps its core library | bug | plugin | P2 |
| [319](0319-long-tail-on-hugged-block-line-can-pass.md) | A long tail on a hugged block's `]` line can pass 100 columns in the formatter | bug | syntax | P2 |
| [320](0320-formatter-may-break-group-where-breaking-does-not.md) | The formatter may break a group where breaking does not shorten the line | bug | syntax | P2 |
| [321](0321-ns-next-analyzer-fmt-rename-over-target-drops.md) | `ns-next-analyzer fmt`'s rename over the target drops the file's permissions and replaces a symlink with a file | bug | analyzer | P2 |
| [322](0322-classdeclaration-class-comment-relies-on-spans.md) | `ClassDeclaration::class_comment()` relies on spans | bug | syntax | P2 |
| [323](0323-comment-on-its-own-line-before-chain-receiver.md) | A comment on its own line before a chain's receiver or an operand breaks every level around it in the formatter | bug | syntax | P2 |
| [324](0324-runtime-pays-for-comment-attachment-and-discards-comments.md) | The runtime pays for comment attachment and discards the comments | performance | syntax, interpreter | P2 |
| [327](0327-program-made-symbol-image-carries-becomes-permanent-at.md) | A program-made symbol an image carries becomes permanent at load | bug | image, memory | P2 |
| [328](0328-superseded-class-side-held-after-its-instance-side.md) | A superseded class side held after its instance side was dropped names itself `class side` | bug | interpreter, memory | P2 |
| [330](0330-code-row-records-first-mixinmethod-that-registered-its.md) | A code row records the first `MixinMethod` that registered its body | bug | memory, interpreter | P2 |
| [331](0331-caller-entered-once-and-compiled-by-on-stack.md) | A caller entered once and compiled by on-stack replacement can be abandoned for good in practice | bug | jit | P2 |
| [332](0332-compaction-that-frees-live-body-forgets-optimization-budget.md) | A compaction that frees a live body forgets the optimization budget it spent | bug | jit | P2 |
| [333](0333-release-binaries-hold-the-building-machine-paths.md) | Release binaries hold the building machine's paths | bug | tooling | P2 |
| [334](0334-a-module-on-another-drive-is-refused.md) | A module on another drive or share than its project is refused | design-question | tooling, image | P2 |
| [335](0335-no-test-holds-what-rejected-image-load-allocates.md) | No test holds what a rejected image load allocates | missing-test | image | P2 |
| [343](0343-no-model-test-explores-the-poll-words-ordering.md) | No model test explores the poll words' ordering | missing-test | debugger, memory | P2 |
| [345](0345-the-bytearray-sub-project-left-test-gaps.md) | The `ByteArray` sub-project left test gaps | missing-test | memory, library, image | P2 |
| [349](0349-road-step-3a-left-test-gaps-in-application.md) | Road step 3a left test gaps in the application cache, the formats and the closures | missing-test | interpreter, memory, image | P2 |
| [351](0351-pointer-ranges-test-has-no-short-block-and.md) | `pointer_ranges`' test has no short block and no `IndexablePointers` case | missing-test | memory | P2 |
| [357](0357-no-test-overruns-depth-limit-reserve-with-doesnotunderstand.md) | No test overruns the depth limit's reserve with a `doesNotUnderstand:` | missing-test | interpreter | P2 |
| [359](0359-no-fixture-lands-wrong-inlined-depth-correction-on.md) | No fixture lands a wrong inlined-depth correction on a frame with a same-index local | missing-test | compiler | P2 |
| [361](0361-several-runtime-test-files-run-under-one-lowering.md) | Several runtime test files run under one lowering only | missing-test | compiler | P2 |
| [364](0364-road-step-4-unit-tests-leave-out-several.md) | Road step 4's unit tests leave out several collector paths | missing-test | memory | P2 |
| [366](0366-nested-class-reshape-test-never-runs-hit-on.md) | The nested-class reshape test never runs a hit on a stale guard | missing-test | interpreter | P2 |
| [371](0371-codegen-gate-does-not-see-what-fat-lto.md) | The codegen gate does not see what fat LTO inlines | bug | tooling | P2 |
| [386](0386-strings-go-through-codepoints-where-packed-words-could.md) | Strings go through `CodePoints` where the packed words could serve directly | performance | memory, library | P2 |
| [399](0399-going-on-from-an-uncaught-messagenotunderstood-ends-the-run.md) | Going on from an uncaught `MessageNotUnderstood` ends the run | enhancement | debugger, plugin, library | P2 |
| [402](0402-optimized-code-fixes-no-inherited-slot.md) | Optimized code fixes no inherited slot, `self` send or outer walk's structure | enhancement | jit | P2 |
| [403](0403-no-stress-mode-switches-at-the-first-back-jump.md) | No stress mode switches into optimized code at the first back jump | missing-test | jit | P2 |
| [405](0405-no-test-installs-from-inside-a-clause-of.md) | No test installs from inside a clause of a creation in progress | missing-test | interpreter, library | P2 |
| [406](0406-no-test-re-parents-a-class-onto-or.md) | No test re-parents a class onto or off a builtin with a native representation | missing-test | interpreter, library, memory | P2 |
| [409](0409-machine-code-lands-in-the-code-zone-wherever.md) | Machine code lands in the code zone wherever the bytes before it end | enhancement | jit, tooling | P2 |
| [419](0419-a-float-s-transcendental-functions-answer-per-platform.md) | A `Float`'s transcendental functions answer the platform's last bit | bug | library | P2 |
| [423](0423-not-every-grammar-production-is-proved-reachable-and-productive.md) | Not every grammar production is proved reachable and productive | enhancement | syntax, tooling | P2 |
| [424](0424-the-printers-round-trip-is-proved-by-no-formal-model.md) | The printer's round trip is proved by no formal model | enhancement | syntax, tooling | P2 |
| [425](0425-the-static-semantics-are-checked-by-no-formal-model.md) | The static semantics are checked by no formal model | enhancement | compiler, tooling | P2 |
| [426](0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md) | The dynamic semantics have no executable reference interpreter | enhancement | interpreter, tooling | P2 |
| [427](0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md) | The runtime's algorithms are proved by no formal model | enhancement | compiler, interpreter, jit, tooling | P2 |
| [428](0428-no-checker-of-the-optional-types-is-proved-sound.md) | No checker of the optional types is proved sound | enhancement | compiler, tooling | P2 |
| [438](0438-a-newspeaknext-class-bodys-layout-is-not-decided.md) | A NewspeakNext class body's layout is not decided | design-question | syntax | P2 |
| [439](0439-an-install-in-a-creations-clause-leaves-the-nested-class-unobtainable.md) | An install that migrates the enclosing object inside a creation's clause leaves the nested class unobtainable | bug | interpreter, library | P2 |
| [440](0440-the-formatter-moves-a-comment-beside-a-selector-with-type-arguments-again.md) | The formatter moves a comment beside a selector with type arguments again on a second pass | bug | syntax | P2 |
| [441](0441-the-differential-runs-do-not-hold-the-runners-file-count-to-the-names.md) | The differential runs do not hold the runner's file count to the names handed in | missing-test | tooling | P2 |
| [444](0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md) | Every optimized frame is rebuilt before anything observes it | enhancement | jit, interpreter, memory | P2 |
| [448](0448-a-builder-from-source-takes-no-edit-before-its-install.md) | A builder of a new class takes no edit before its first install | enhancement | library | P2 |
| [449](0449-a-builder-adds-no-member-to-a-newspeaknext-class.md) | A builder adds no member to a NewspeakNext class | bug | library | P2 |
| [450](0450-super-is-accepted-as-an-operand-that-receives-no-message.md) | `super` is accepted as an operand that receives no message | spec-deviation | syntax | P2 |
| [451](0451-claude-md-is-too-long-to-be-read-as-rules.md) | `CLAUDE.md` is too long to be read as rules | documentation | tooling | P2 |
| [463](0463-an-evaluation-before-a-caught-exceptions-stop-loses-the-stop.md) | An evaluation before a caught exception's stop loses the stop | bug | debugger | P2 |
| [464](0464-closing-the-plugins-dap-connection-can-throw-while-an-answer-arrives.md) | Closing the plugin's DAP connection can throw while an answer arrives | bug | plugin, debugger | P2 |
| [465](0465-a-block-keeps-every-variable-of-the-vector-it-shares.md) | A block keeps every variable of the vector it shares, not only its own | design-question | compiler, memory | P2 |
| [468](0468-no-design-says-how-ns-next-passes-java.md) | No design says how the finished ns-next becomes faster than Java | design-question | jit, memory, image | P2 |
| [470](0470-the-image-decoder-is-not-searched-for-work-that-grows-faster-than-the-image.md) | The image decoder is not searched for work that grows faster than the image | performance | image | P2 |
| [471](0471-the-search-for-an-exceptions-handler-runs-in-full-at-every-signal.md) | The search for an exception's handler runs in full at every signal | performance | jit, library | P2 |
| [472](0472-a-block-handed-to-a-method-is-called-in-full-at-every-turn.md) | A block handed to a method is called in full at every turn of its loop | performance | jit | P2 |
| [5](0005-libtest-mimic-trial-cannot-name-rule-of-book.md) | A `libtest-mimic` trial cannot name a rule of the book | specification | tooling, image | P3 |
| [7](0007-book-has-no-chapter-on-core-library.md) | The book has no chapter on the core library | specification | library | P3 |
| [8](0008-many-vm-invariants-bundle-several-clauses-under-one.md) | Many VM invariants bundle several clauses under one identifier | specification | tooling | P3 |
| [10](0010-whether-a-send-calls-through-its-cache-cell.md) | Whether a send calls through its cache cell or through a patched direct call is unmeasured | investigation | jit | P3 |
| [11](0011-the-code-zones-default-size-of-16-mib.md) | The code zone's default size of 16 MiB is a first guess | investigation | jit, memory | P3 |
| [12](0012-without-allocation-a-rarely-exiting-body-still-spends.md) | Without allocation, a rarely exiting body still spends a bounded share interpreted | performance | jit | P3 |
| [14](0014-a-call-refused-at-the-depth-bound-is.md) | A call refused at the depth bound is counted by no exit budget | performance | jit, interpreter | P3 |
| [16](0016-jitentered-is-cold-though-every-push-of-a.md) | `jit::entered` is `#[cold]` though every push of a compiled body that is no send enters through it | performance | jit | P3 |
| [17](0017-the-cut-exits-at-every-unwind-marker-and.md) | The cut exits at every unwind marker and calls a leaf per frame it passes | performance | jit | P3 |
| [18](0018-a-cell-of-a-body-an-exhausted-zone.md) | A cell of a body an exhausted zone holds calls the miss leaf on every hit | performance | jit | P3 |
| [19](0019-a-body-shared-by-two-interpreters-would-be.md) | A body shared by two interpreters would be compiled again at every switch between their zones | performance | jit | P3 |
| [20](0020-loadframeregister-has-no-unchecked-variant.md) | `load_frame_register` has no unchecked variant | code-quality | jit | P3 |
| [21](0021-the-idioms-scratch-register-is-guarded-by-a.md) | The idioms' scratch register is guarded by a `debug_assert!` alone | code-quality | jit | P3 |
| [22](0022-a-panic-inside-a-leaf-aborts-the-process.md) | A panic inside a leaf aborts the process, so a debug build's dead-register read there ends the whole test run | code-quality | jit | P3 |
| [24](0024-aarch64s-speed-is-unmeasured.md) | AArch64's speed is unmeasured | investigation | jit | P3 |
| [25](0025-windows-on-arm-runs-interpreted.md) | Windows on ARM runs interpreted | enhancement | jit, memory | P3 |
| [26](0026-mapcode-is-an-unsafe-fn-its-safety-section.md) | `map_code` is an `unsafe fn` its safety section does not need, and two smaller leftovers | code-quality | memory, jit | P3 |
| [27](0027-a-rarely-taken-path-in-machine-code-costs.md) | A rarely taken path in machine code costs an exit | performance | jit | P3 |
| [28](0028-the-exit-decay-and-the-revival-walk-whole.md) | The exit decay and the revival walk whole tables | performance | jit | P3 |
| [29](0029-the-jits-statistics-count-other-events-than-their.md) | The JIT's statistics count other events than their names say, and no line prints the decommits | code-quality | jit, tooling | P3 |
| [31](0031-heapmachinewordcountbits-relies-on-a-guard-and-a-format.md) | `Heap::machine_word_count_bits` relies on a guard and a format both encoding as 0 | code-quality | memory | P3 |
| [32](0032-a-compaction-and-a-site-slide-write-pages.md) | A compaction and a site slide write pages just before they are given back | performance | jit, memory | P3 |
| [34](0034-a-frames-compiled-bit-outlives-the-stop-in.md) | A frame's compiled bit outlives the stop in machine code its documentation names | code-quality | jit, interpreter | P3 |
| [37](0037-the-polymorphic-stub-jumps-to-any-entry-but.md) | The polymorphic stub jumps to any entry but its own on a `VACANT_GUARD` cell | code-quality | jit | P3 |
| [38](0038-a-non-private-lexical-site-computes-n-on.md) | A non-private lexical site computes N on every guard mismatch | performance | jit, interpreter | P3 |
| [39](0039-a-switch-gives-up-one-resumption-just-after.md) | A switch gives up one resumption just after a served collection | performance | jit, interpreter | P3 |
| [40](0040-the-depth-words-rest-on-convention.md) | The depth words rest on convention | code-quality | jit, interpreter | P3 |
| [42](0042-three-comments-of-the-jits-third-stage-say.md) | Three comments of the JIT's third stage say less or other than the code | documentation | jit, library | P3 |
| [43](0043-the-stress-verification-of-every-cell-makes-the.md) | The stress verification of every cell makes the slowest golden 32% slower under the stress mode `COLLECT_NURSERY` | performance | jit, tooling | P3 |
| [44](0044-the-jits-third-stage-left-four-trivial-cleanups.md) | The JIT's third stage left four trivial cleanups | code-quality | jit, memory | P3 |
| [45](0045-the-jits-third-stage-left-four-smaller-costs.md) | The JIT's third stage left four smaller costs | performance | jit, interpreter, memory | P3 |
| [51](0051-optimized-code-takes-no-immediate-literal-as-an.md) | Optimized code takes no immediate literal as an operand | performance | jit | P3 |
| [52](0052-optimized-code-does-not-fuse-a-smallinteger-comparison.md) | Optimized code does not fuse a `SmallInteger` comparison with the branch that tests it | performance | jit | P3 |
| [53](0053-a-fast-paths-merge-writes-back-and-reloads.md) | A fast path's merge has its registers loaded again on its fallback way | performance | jit | P3 |
| [54](0054-the-optimizing-tiers-first-stage-left-three-unmeasured.md) | The optimizing tier's first stage left three unmeasured costs | performance | jit | P3 |
| [55](0055-two-rules-of-optimized-codes-emission-are-not.md) | Two rules of optimized code's emission are not checked by a debug build | code-quality | jit | P3 |
| [57](0057-the-recompilee-walk-never-takes-a-home-with.md) | The recompilee walk never takes a home with a loop of its own | performance | jit | P3 |
| [59](0059-one-of-mandelbrots-nine-steady-state-medians-was.md) | One of Mandelbrot's nine steady-state medians was slow | investigation | jit | P3 |
| [60](0060-a-block-handed-on-through-a-local-loses.md) | A block handed on through a local loses its inlining bonus | performance | jit | P3 |
| [61](0061-valueofparameter-and-cullparameter-stay-sends-and-weigh-as.md) | `ValueOfParameter` and `CullParameter` stay sends and weigh as cheap as an accessor | performance | jit | P3 |
| [62](0062-a-debug-builds-allocation-verification-takes-a-quarter.md) | A debug build's allocation verification takes a quarter to a third of its optimizing compiles | performance | jit, tooling | P3 |
| [63](0063-a-copy-past-dispatchingrows-is-reached-by-no.md) | A copy past `DISPATCHING_ROWS` is reached by no `super` or private lexical send | performance | jit | P3 |
| [64](0064-an-inlined-loop-conditions-non-boolean-path-keeps.md) | An inlined loop condition's non-Boolean path keeps its exit | performance | jit | P3 |
| [65](0065-a-bodys-budget-and-a-sites-trapped-bit.md) | A body's budget and a site's trapped bit are shared by every key of the body | performance | jit | P3 |
| [66](0066-a-method-bodys-keyed-copies-are-searched-linearly.md) | A method body's keyed copies are searched linearly | performance | jit, memory | P3 |
| [67](0067-speculations-tests-run-long-under-stress-pairs-skip.md) | Speculation's tests run long under stress pairs, skip a pin, or cannot fail on their own | missing-test | jit, tooling | P3 |
| [69](0069-a-builtin-classs-accessor-a-block-activating-quick.md) | Outer sends of fixed structure, a block-activating quick method and a checked arm are sent, not expressed | performance | jit | P3 |
| [70](0070-a-lazy-slots-getter-and-with-a-future.md) | A lazy slot's getter and `==` with a future trap again at every such instance | performance | jit | P3 |
| [71](0071-the-barrier-of-an-inlined-setter-or-atput.md) | The barrier of an inlined setter or `at:put:` calls its leaf out of line and spills every live value | performance | jit, memory | P3 |
| [72](0072-an-optimized-caller-is-never-recompiled-to-inline.md) | An optimized caller is never recompiled to inline a callee that became hot later | performance | jit | P3 |
| [73](0073-a-poll-whose-entry-cannot-restore-a-value.md) | A loop's head whose entry cannot restore a value takes no frame in | performance | jit | P3 |
| [74](0074-a-sites-trapped-bit-conflates-a-never-run.md) | A site's trapped bit conflates a never-run site's trap with a failed check | performance | jit | P3 |
| [75](0075-an-integerbinary-with-a-mixed-operation-answers-no.md) | An `IntegerBinary` with a mixed operation answers no known kind | performance | jit | P3 |
| [76](0076-whether-pointer-compression-pays-is-unmeasured.md) | Whether pointer compression pays is unmeasured | research | memory, jit | P3 |
| [77](0077-tagged-arithmetic-does-not-use-lea.md) | Tagged arithmetic does not use `lea` | performance | jit | P3 |
| [78](0078-a-comparison-whose-value-is-stored-or-answered.md) | A comparison whose value is stored or answered is made `true` or `false` by a jump | performance | jit | P3 |
| [79](0079-allocation-does-not-prefetch-the-lines-past-the.md) | Allocation does not prefetch the lines past the bump pointer | performance | jit, memory | P3 |
| [80](0080-a-large-object-is-filled-with-nil-store.md) | A large object is filled with `nil` store by store | performance | jit, memory | P3 |
| [81](0081-the-runtimes-hash-tables-do-not-hash-with.md) | The runtime's hash tables do not hash with `crc32` | performance | jit, memory | P3 |
| [85](0085-optimizing-tier-inlines-no-factory-initializer-or-nested.md) | The optimizing tier inlines no factory, initializer or nested class's accessor | performance | jit | P3 |
| [86](0086-several-sends-still-leave-machine-code-after-profile.md) | Several sends still leave machine code after the profile's findings, none looked into | investigation | jit, library, memory | P3 |
| [87](0087-bit-operations-stubs-shift-without-bmi2-shlx-sarx.md) | The bit operations' stubs shift without BMI2's `shlx`, `sarx` and `lzcnt` | performance | jit | P3 |
| [88](0088-whether-target-cpu-x86-64-v2-pays-on.md) | Whether `target-cpu=x86-64-v2` pays on the Rust side is unmeasured | investigation | interpreter, memory, tooling | P3 |
| [89](0089-each-float-row-stub-carries-its-own-copy.md) | Each float row stub carries its own copy of the box and the return | performance | jit | P3 |
| [90](0090-five-families-of-jit-techniques-beyond-the-stages.md) | Five families of JIT techniques beyond the ten stages are options, none decided | research | jit | P3 |
| [91](0091-nothing-uses-that-a-slot-is-immutable.md) | Nothing in the compiler or the JIT uses that a slot is immutable | research | jit, compiler | P3 |
| [92](0092-research-directions-for-the-jit.md) | Research directions for the JIT are options, none designed or measured | research | jit, image | P3 |
| [93](0093-recompilee-walk-takes-snapshot-tree-and-plan-at.md) | The recompilee walk takes a snapshot tree and a plan at every step | investigation | jit | P3 |
| [94](0094-depth-flag-continuation-push-takes-is-dead.md) | The depth flag a continuation's push takes is dead | code-quality | interpreter | P3 |
| [97](0097-three-values-of-send-push-and-return-path.md) | Three values of the send, push and return path cross by value through memory | investigation | interpreter, memory | P3 |
| [98](0098-initializer-leaf-copies-its-decided-step-through-memory.md) | The initializer leaf copies its decided `Step` through memory | investigation | jit, interpreter | P3 |
| [100](0100-mirror-walks-again-what-it-walked-moment-ago.md) | A mirror walks again what it walked a moment ago | performance | library | P3 |
| [103](0103-a-threaded-run-loop-through-become-is-unmeasured.md) | A threaded run loop through `become` is unmeasured | investigation | interpreter | P3 |
| [104](0104-debug-build-protects-no-vacated-page-against-generated.md) | A debug build protects no vacated page against generated code's stale loads | enhancement | memory, jit | P3 |
| [105](0105-integerbinary-takes-no-immediate-operand.md) | `IntegerBinary` takes no immediate operand | performance | compiler, interpreter | P3 |
| [106](0106-successful-integerbinary-executes-jump-past-its-fallback-send.md) | A successful `IntegerBinary` executes a `Jump` past its fallback send | performance | compiler, interpreter | P3 |
| [108](0108-mutator-builtin-classes-is-vec-whose-bounds-check.md) | `Mutator.builtin_classes` is a `Vec` whose bounds check sits at every inlined `act` | performance | interpreter | P3 |
| [110](0110-to-do-and-to-by-do-are-sent.md) | `to:do:` and `to:by:do:` are sent, not inlined | performance | compiler, library | P3 |
| [111](0111-a-cascade-binary-integer-sends-never-take-integerbinary.md) | A cascade's binary integer sends never take `IntegerBinary` | performance | compiler | P3 |
| [112](0112-compiler-reuses-no-register-within-statement-and-keeps.md) | The compiler reuses no register within a statement and keeps no liveness across statements | performance | compiler | P3 |
| [113](0113-factory-and-initializer-push-probes-family-map-for.md) | A factory and initializer push probes the family map for its base | performance | interpreter | P3 |
| [114](0114-clean-block-is-made-afresh-with-reified-frame.md) | A clean block is made afresh, with a reified frame, at every `MakeClosure` | performance | compiler | P3 |
| [115](0115-two-sites-still-build-vec-before-they-allocate.md) | Two sites still build a `Vec` before they allocate | performance | library, interpreter, memory | P3 |
| [117](0117-future-among-leaf-operands-leaves-machine-code.md) | A future among a leaf's operands leaves machine code | performance | jit | P3 |
| [118](0118-private-nested-class-sent-from-subclass-instance-never.md) | A private nested class sent from a subclass instance never takes the cached field | performance | interpreter | P3 |
| [119](0119-private-lexical-site-is-guarded-on-n-application.md) | A private lexical site is guarded on N's application, not its mixin | performance | interpreter | P3 |
| [120](0120-largeinteger-prints-and-parses-in-time-quadratic-in.md) | A `LargeInteger` prints and parses in time quadratic in its digits | performance | library | P3 |
| [122](0122-burnikel-ziegler-division-copies-divisor-at-every-block.md) | Burnikel-Ziegler division copies the divisor at every block and level | performance | library | P3 |
| [123](0123-largeinteger-arithmetic-copies-its-operands-digits-out.md) | `LargeInteger` arithmetic copies its operands' digits out | performance | library, memory | P3 |
| [124](0124-object-reads-heap-for-every-two-distinct-objects.md) | `Object>>==` reads the heap for every two distinct objects | performance | library | P3 |
| [125](0125-string-search-leaf-copies-whole-receiver-on-every.md) | `String`'s search leaf copies the whole receiver on every call | performance | library | P3 |
| [126](0126-bytearray-bulk-operations-move-one-byte-at-time.md) | A `ByteArray`'s bulk operations move one byte at a time | performance | library, memory | P3 |
| [127](0127-string-needle-is-encoded-again-at-every-candidate.md) | A `String` needle is encoded again at every candidate position of a `ByteArray` search | performance | library | P3 |
| [128](0128-stringbuilder-addcodepoint-grows-for-four-bytes-even-for.md) | `StringBuilder>>addCodePoint:` grows for four bytes even for ASCII | performance | library | P3 |
| [129](0129-image-encoder-ephemeron-fixpoint-rescans-its-pending-list.md) | The image encoder's ephemeron fixpoint rescans its pending list each round | performance | image | P3 |
| [131](0131-stress-gate-takes-about-561-s-on-development.md) | The stress gate takes about 376 s on the development machine | performance | tooling | P3 |
| [136](0136-core-library-has-no-classes-beyond-primordial-soup.md) | The core library has no classes beyond Primordial Soup's core API | enhancement | library | P3 |
| [137](0137-typed-arrays-have-no-float16array-bulk-leaves-or.md) | The typed arrays have no `Float16Array`, bulk leaves or reading cursor | enhancement | library | P3 |
| [138](0138-string-outside-latin-1-takes-four-bytes-code.md) | A `String` outside Latin-1 takes four bytes a code point | performance | memory, library | P3 |
| [145](0145-second-class-record-applying-module-root-row-still.md) | A second class record applying a module's root row still loads | investigation | image | P3 |
| [146](0146-shipped-class-accessor-is-matched-by-class-name.md) | A shipped class accessor is matched by class name across the whole module | investigation | image, library | P3 |
| [148](0148-time-step-took-is-not-shown-inline.md) | The time a step took is not shown inline | enhancement | debugger, plugin | P3 |
| [149](0149-plugin-shows-no-variable-values-inline-in-editor.md) | The plugin shows no variable values inline in the editor | enhancement | plugin | P3 |
| [150](0150-debugger-cannot-attach-to-ns-next-started-without.md) | The debugger cannot attach to an `ns-next` started without `--debug` | enhancement | debugger | P3 |
| [151](0151-values-view-has-no-renderer-for-newspeak-collection.md) | The values view has no renderer for a Newspeak collection | enhancement | debugger, plugin | P3 |
| [152](0152-values-view-shows-no-elements-of-bytearray-or.md) | The values view shows no elements of a `ByteArray` or a `String` | enhancement | debugger | P3 |
| [153](0153-value-can-be-held-past-its-stop-only.md) | A value can be held past its stop only by a mark | enhancement | debugger | P3 |
| [155](0155-stage-1-of-debugger-leaves-three-cases-untested.md) | Stage 1 of the debugger leaves three cases untested and two orders held by review only | missing-test | debugger | P3 |
| [156](0156-debugger-tests-machine-code-assertions-skip-every-stress.md) | The debugger tests' machine-code assertions skip every stress mode | missing-test | debugger, jit | P3 |
| [157](0157-machinewords-fence-unit-test-tests-nothing.md) | `MachineWords::fence`'s unit test tests nothing | code-quality | memory | P3 |
| [159](0159-debugger-metadata-cache-compiles-twice-level-neither-lowering.md) | The debugger's metadata cache compiles twice a level neither lowering can pair | performance | debugger | P3 |
| [160](0160-each-stop-walks-every-method-family-per-frame.md) | Each stop walks every method family per frame | performance | debugger | P3 |
| [161](0161-debugger-metadata-oracle-does-not-check-several-cases.md) | The debugger metadata oracle does not check several cases | missing-test | debugger | P3 |
| [162](0162-stage-2-of-debugger-leaves-several-metadata-cases.md) | Stage 2 of the debugger leaves several metadata cases untested | missing-test | debugger | P3 |
| [163](0163-three-small-code-issues-left-by-debugger-stage.md) | Three small code issues left by the debugger's stage 2 | code-quality | debugger, compiler, syntax | P3 |
| [164](0164-setting-breakpoints-on-a-large-module-is-unmeasured.md) | Setting breakpoints on a large module is unmeasured | investigation | debugger | P3 |
| [166](0166-plugin-has-no-run-configuration-that-debugs-image.md) | The plugin has no run configuration that debugs an image | enhancement | plugin, debugger | P3 |
| [167](0167-line-step-fetches-whole-stack-at-every-repetition.md) | A line step fetches the whole stack at every repetition | performance | debugger | P3 |
| [174](0174-dap-agent-event-pump-polls-every-10-ms.md) | The DAP agent's event pump polls every 10 ms | performance | debugger | P3 |
| [175](0175-stage-4-of-debugger-leaves-four-plugin-cases.md) | Stage 4 of the debugger leaves four plugin cases untested | missing-test | plugin, debugger | P3 |
| [180](0180-memory-view-cost-on-large-heap-is-unmeasured.md) | The memory view's cost on a large heap is unmeasured | investigation | debugger | P3 |
| [181](0181-dap-agent-once-answered-command-named-by-empty.md) | The DAP agent once answered a command named by an empty string | investigation | debugger | P3 |
| [182](0182-mcp-server-copy-under-target-mcp-is-put.md) | The MCP server's copy under `target/mcp/` is put by hand | enhancement | tooling, debugger | P3 |
| [183](0183-plugin-memory-panel-and-split-debugger-actions-are.md) | The plugin's memory panel and split-debugger actions are tested by hand only | missing-test | plugin | P3 |
| [184](0184-stage-5-of-debugger-tests-assert-too-little.md) | Stage 5 of the debugger's tests assert too little or not at all | missing-test | debugger | P3 |
| [191](0191-class-mirror-has-no-instances-and-object-mirror.md) | A class mirror has no `instances` and an object mirror no `referringObjects` | enhancement | library | P3 |
| [192](0192-object-mirror-getslot-refuses-lazy-slot-name.md) | An object mirror's `getSlot:` refuses a lazy slot's name | investigation | library | P3 |
| [193](0193-objectmirror-slots-lists-no-indexed-elements.md) | `ObjectMirror slots` lists no indexed elements | enhancement | library | P3 |
| [195](0195-sourceorigin-has-no-variant-for-code-entered-in.md) | `SourceOrigin` has no variant for code entered in the debugger | enhancement | debugger | P3 |
| [198](0198-whether-upstream-strips-source-at-packaging-time-is.md) | Whether upstream strips source at packaging time is unsettled | investigation | image | P3 |
| [199](0199-image-records-no-script-build-takes-no-script.md) | An image records no script: `build` takes no `--script` | enhancement | image, tooling | P3 |
| [202](0202-language-server-has-no-range-formatting-and-no.md) | The language server has no range formatting and no formatting on type | enhancement | analyzer, syntax | P3 |
| [204](0204-structure-view-marking-of-nested-value-classes-is.md) | The structure view's marking of nested value classes is a one-file approximation | enhancement | analyzer | P3 |
| [205](0205-the-hints-cover-no-class-header-slot.md) | The hints cover no class header slot | enhancement | analyzer | P3 |
| [206](0206-deprecated-is-not-a-doc-comment-tag.md) | `@deprecated` is not a doc comment tag | enhancement | analyzer, plugin | P3 |
| [207](0207-since-author-and-version-are-not-doc-comment.md) | `@since`, `@author` and `@version` are not doc comment tags | enhancement | analyzer, plugin | P3 |
| [208](0208-a-doc-comment-cannot-link-to-a-declaration.md) | A doc comment cannot link to a declaration | enhancement | analyzer, plugin | P3 |
| [209](0209-there-is-no-completion-and-so-no-member.md) | There is no completion, and so no member summary in it | enhancement | analyzer | P3 |
| [210](0210-override-doc-comment-cannot-take-its-overridden-method.md) | An override's doc comment cannot take its overridden method's documentation | enhancement | analyzer, plugin, library | P3 |
| [212](0212-no-ci-build-makes-language-server-other-five.md) | No CI build makes the language server's other five `bin/<os>-<arch>/` binaries | enhancement | tooling, plugin | P3 |
| [213](0213-plugin-is-not-published-on-jetbrains-marketplace.md) | The plugin is not published on the JetBrains Marketplace | enhancement | plugin | P3 |
| [214](0214-ns-next-analyzer-has-no-heap-dump-deeper.md) | `ns-next-analyzer` has no heap dump, deeper image inspection or code listing command | enhancement | analyzer, image | P3 |
| [218](0218-a-started-write-refuses-a-hashed-shipped-object.md) | A started write refuses a hashed shipped object of another module its graph does not reach | design-question | image | P3 |
| [219](0219-the-comparison-runs-only-natively.md) | The comparison with Java and Python runs only natively, never in containers with PyPy | design-question | tooling | P3 |
| [222](0222-whether-the-interpreter-tier-is-generated.md) | Whether the interpreter tier is generated by the JIT's backend is undecided | design-question | interpreter, jit | P3 |
| [223](0223-the-resolver-lives-in-ns-runtime.md) | The resolver lives in `ns-runtime`, not in a crate of its own | design-question | compiler, tooling | P3 |
| [224](0224-the-class-side-shares-one-member-set.md) | The class side shares one member set with the instance side | design-question | compiler, interpreter | P3 |
| [226](0226-how-a-replaced-kernel-method-would-be-compiled.md) | How a replaced kernel method would be compiled is undecided | design-question | compiler, library | P3 |
| [228](0228-become-is-an-eager-bulk-forward.md) | `become:` is an eager bulk forward, and lazy forwarding is not revisited | design-question | memory, interpreter | P3 |
| [229](0229-the-reference-lowering-is-still-the-oracle.md) | The reference lowering is still the oracle the user wants removed eventually | design-question | compiler | P3 |
| [230](0230-how-an-image-writes-external-state.md) | How an image writes an object holding external state is undecided | design-question | image, library | P3 |
| [231](0231-object-identity-compares-two-largeintegers-by-identity.md) | `Object>>==` compares two `LargeInteger`s by identity, two boxed `Float`s by bits | design-question | library, interpreter | P3 |
| [232](0232-how-much-history-a-tail-call-keeps.md) | How much history a tail call keeps is undecided | design-question | interpreter, debugger | P3 |
| [233](0233-data-parallelism-over-immutable-data.md) | Data parallelism over immutable data as an exception to the actor model is unexplored | research | interpreter, memory | P3 |
| [235](0235-dev-profile-opt-level-2-against-1-is.md) | The dev profile's `opt-level = 2` against 1 is unmeasured on the stress runs | investigation | tooling | P3 |
| [236](0236-debug-builds-reference-lowered-boot-compiles-source.md) | Debug builds' reference-lowered boot compiles the shipped source instead of decoding an artifact | design-question | compiler, tooling | P3 |
| [243](0243-reified-frame-is-never-folded-into-caller-copy.md) | A reified frame is never folded into a caller's copy | investigation | jit | P3 |
| [244](0244-frame-that-cannot-switch-delays-other-frames-of.md) | A frame that cannot switch delays the other frames of its body | investigation | jit | P3 |
| [249](0249-vm-run-stack-frame-grew-from-744-to.md) | `vm::run`'s stack frame grew from 744 to 904 bytes | investigation | interpreter | P3 |
| [252](0252-sendkey-word-for-current-class-is-not-isolated.md) | `SendKey`'s word for `current_class` is not isolated by a measurement | investigation | interpreter | P3 |
| [253](0253-store-forwarding-stall-in-push-step-framekind-write.md) | A store-forwarding stall in `push_step`'s `FrameKind` write | performance | interpreter | P3 |
| [254](0254-no-micro-source-covers-trivial-instantiation-super-sends.md) | No micro source covers trivial instantiation, `super` sends or body-less declarations | investigation | tooling, interpreter | P3 |
| [255](0255-what-reclamation-of-ids-costs-full-collection-is.md) | What the reclamation of ids costs a full collection is unmeasured | investigation | memory | P3 |
| [256](0256-heap-same-mixin-looks-id-up-for-every.md) | `Heap::same_mixin` looks an id up for every level that differs by reference | investigation | interpreter, memory | P3 |
| [257](0257-numeric-tower-slow-paths-are-unmeasured-on-their.md) | The numeric tower's slow paths are unmeasured on their own | investigation | library | P3 |
| [259](0259-why-havlak-still-makes-85-full-collections-cannot.md) | Why Havlak still makes 85 full collections cannot be seen | investigation | memory | P3 |
| [267](0267-the-global-cache-replacement-rule-is-unmeasured.md) | The global cache's replacement rule is unmeasured | investigation | interpreter | P3 |
| [268](0268-vm-run-growth-from-fast-path-arm-and.md) | `vm::run`'s growth from the `fast_path` arm and the looping `vm::unwind` was never timed on its own | investigation | interpreter | P3 |
| [269](0269-whether-batching-two-heap-accessor-calls-still-pays.md) | Whether batching two heap accessor calls still pays is unmeasured | investigation | memory | P3 |
| [270](0270-on-immediates-in-hot-loop-pays-two-dispatches.md) | `==` on immediates in a hot loop pays two dispatches | investigation | interpreter, library | P3 |
| [271](0271-memory-compact-instruction-encoding-saves-is-counted-not.md) | The memory the compact instruction encoding saves is counted, not measured | investigation | interpreter, compiler | P3 |
| [272](0272-array-do-with-closure-reads-each-element-through.md) | `Array>>do:` with a closure reads each element through `Heap::array_element` per step | investigation | library | P3 |
| [274](0274-stringbuilder-state-check-on-every-member-is-unmeasured.md) | `StringBuilder`'s state check on every member is unmeasured | investigation | library | P3 |
| [275](0275-3-5-ms-of-precompiled-shipped-code-gain.md) | 3.5 ms of the precompiled shipped code's gain lie outside the boot | investigation | interpreter, library | P3 |
| [285](0285-ns-next-load-walks-whole-heap-for-manifests.md) | `ns-next load` walks the whole heap for the manifests an image kept | performance | image | P3 |
| [299](0299-heap-traced-size-counts-canonical-symbol-table-empty.md) | `Heap::traced_size` counts the canonical symbol table's empty slots | code-quality | memory | P3 |
| [300](0300-no-golden-pins-drop-of-type-arguments-on.md) | No golden pins the drop of type arguments on a `<:` clause's receiver | missing-test | compiler | P3 |
| [318](0318-editor-parse-agrees-with-parse-assumes-parse-accepts.md) | `the_editor_parse_agrees_with_parse` assumes `parse` accepts no module with a warning | code-quality | analyzer | P3 |
| [325](0325-files-are-parsed-one-after-another-where-they.md) | Files are parsed one after another where they could be parsed in parallel | performance | syntax, tooling | P3 |
| [326](0326-the-syntax-tree-allocates-every-node.md) | The syntax tree allocates every node and moves large nodes by value | performance | syntax | P3 |
| [329](0329-host-interpreter-instantiate-builds-its-factory-body-afresh.md) | A host's `Interpreter::instantiate` builds its factory body afresh on every call | performance | interpreter | P3 |
| [336](0336-no-dap-test-drives-debug-session-of-loaded.md) | No DAP test drives a debug session of a loaded image | missing-test | debugger, image | P3 |
| [337](0337-no-stress-mode-asks-stopped-frame-for-its.md) | No stress mode asks a stopped frame for its code | missing-test | devtool, debugger | P3 |
| [338](0338-reviews-of-developer-tool-stage-2-left-test.md) | The reviews of the developer tool's stage 2 left test gaps in the listings | missing-test | devtool | P3 |
| [339](0339-trace-rarer-events-are-not-run-end-to.md) | The trace's rarer events are not run end to end | missing-test | devtool, plugin, tooling | P3 |
| [340](0340-no-runide-check-covers-core-library-as-ide.md) | No `runIde` check covers the core library as the IDE draws it | missing-test | plugin | P3 |
| [341](0341-no-runide-check-covers-step-filters-as-ide.md) | No `runIde` check covers the step filters as the IDE draws them | missing-test | plugin | P3 |
| [342](0342-play-button-debug-is-untested-through-platform-own.md) | The play button's Debug is untested through the platform's own launcher | missing-test | plugin | P3 |
| [344](0344-road-step-8-fifth-stage-left-back-edge.md) | Road step 8's fifth stage left the back-edge wait and the zone replacement untested | missing-test | jit | P3 |
| [346](0346-that-parenthesised-literal-block-is-still-inlined-is.md) | That a parenthesised literal block is still inlined is pinned only by its golden's output | missing-test | compiler | P3 |
| [347](0347-no-test-fixes-where-language-server-formatting-edit.md) | No test fixes where the language server's formatting edit ends for a document ending with a line break | missing-test | analyzer | P3 |
| [348](0348-parse-for-editor-answer-to-source-too-long.md) | `parse_for_editor`'s answer to a source too long for a span has no test | missing-test | syntax | P3 |
| [350](0350-reservation-prefix-growing-back-after-protect-readwrite-has.md) | `Reservation::prefix` growing back after `protect(ReadWrite)` has no test | missing-test | memory | P3 |
| [352](0352-decoder-refusal-of-wrongly-sized-class-placeholder-has.md) | The decoder's refusal of a wrongly sized class placeholder has no test | missing-test | image | P3 |
| [353](0353-fresh-range-refusing-range-past-u32-and-decoded.md) | `fresh_range` refusing a range past `u32`, and a decoded closure's base write-back, have no test | missing-test | interpreter | P3 |
| [355](0355-the-instantiation-refusals-selector-and-receiver-are-untested.md) | The instantiation refusals' selector and receiver are untested | missing-test | interpreter | P3 |
| [356](0356-encoder-refusal-of-class-record-without-metaclass-has.md) | The encoder's refusal of a class record without a metaclass has no test | missing-test | image | P3 |
| [358](0358-tests-collector-rs-give-back-test-proves-little.md) | `tests/collector.rs`'s give-back test proves little and runs in debug builds only | missing-test | memory | P3 |
| [360](0360-integerbinary-two-patched-jump-targets-are-pinned-only.md) | `IntegerBinary`'s two patched jump targets are pinned only by snapshots | missing-test | compiler | P3 |
| [362](0362-the-editor-ide-path-has-no-automated-test.md) | The editor's IDE path has no automated test | missing-test | plugin, analyzer | P3 |
| [363](0363-the-packaged-artifact-left-test-gaps.md) | The packaged artifact left test gaps | missing-test | image, tooling | P3 |
| [365](0365-numbers-sub-project-left-goldens-and-unit-tests.md) | The numbers sub-project left goldens and unit tests out | missing-test | library | P3 |
| [368](0368-workspace-takes-mimalloc-from-its-repository-at-tag.md) | The workspace takes mimalloc from its repository at a tag, not from crates.io | code-quality | tooling, memory | P3 |
| [370](0370-every-optimizing-compile-collects-inlining-plan-decisions-whether.md) | Every optimizing compile collects the inlining plan's decisions whether or not anything reads them | performance | jit, devtool | P3 |
| [372](0372-the-aarch64-encoder-sources-are-unfetched.md) | The AArch64 encoder's sources are unfetched | documentation | jit | P3 |
| [373](0373-cast-lints-reviews-left-unbuilt-32-bit-paths.md) | The cast lints' reviews left unbuilt 32-bit paths and unexplained narrowings | code-quality | tooling, library, analyzer | P3 |
| [374](0374-four-frame-accessors-debug-assert-only-that-frame.md) | Four frame accessors debug-assert only that the frame is not married | code-quality | memory | P3 |
| [375](0375-new-as-compiled-code-reviews-left-four-small.md) | `new` as compiled code's reviews left four small cleanups | code-quality | compiler, memory, image | P3 |
| [376](0376-java-benchmarks-reviews-left-harness-and-comment-leftovers.md) | The Java benchmarks' reviews left harness and comment leftovers | code-quality | tooling | P3 |
| [377](0377-which-gates-change-needs-is-read-off-table.md) | Which gates a change needs is read off the table by hand | enhancement | tooling | P3 |
| [378](0378-road-step-5a-reviews-left-assertions-duplicate-texts.md) | Road step 5a's reviews left assertions, duplicate texts and comments that say less or more than the code | code-quality | memory, library | P3 |
| [379](0379-bytearray-sub-project-reviews-left-duplicated-checks-and.md) | The `ByteArray` sub-project's reviews left duplicated checks and loose conversions | code-quality | memory, library, image | P3 |
| [381](0381-fallback-closure-reloads-its-scope-indirection-vector-on.md) | A fallback closure reloads its scope's indirection vector on every access | performance | compiler | P3 |
| [382](0382-same-named-nested-value-classes-hash-alike.md) | Same-named nested value classes under different enclosing values hash alike | design-question | library | P3 |
| [383](0383-every-mixin-level-gets-a-metaclass.md) | Every `<:` level gets a metaclass no program sends to | design-question | interpreter, image | P3 |
| [384](0384-road-step-3a-code-reviews-left-stale-names.md) | Road step 3a's code reviews left stale names and comments | code-quality | memory, image, interpreter | P3 |
| [385](0385-every-collection-and-every-move-rebuilds-inverse-symbol.md) | Every collection and every move rebuilds the inverse symbol map through a temporary `Vec` | performance | memory | P3 |
| [387](0387-collector-test-name-does-not-say-it-scavenges.md) | A collector test's name does not say it scavenges at every safepoint | code-quality | memory | P3 |
| [388](0388-document-symbols-rs-effective-answers-option-that-is.md) | `document_symbols.rs`'s `effective` answers an `Option` that is always `Some` | code-quality | analyzer | P3 |
| [389](0389-numbers-sub-project-reviews-left-exactness-visibility-and.md) | The numbers sub-project's reviews left exactness, visibility and comment leftovers | code-quality | library | P3 |
| [390](0390-developer-tool-stage-2-leaves-leaf-table-assertion.md) | The developer tool's stage 2 leaves a leaf-table assertion and a fallback arm loose | code-quality | jit, devtool | P3 |
| [392](0392-reflective-checks-of-representation-are-not-in-goldens.md) | The reflective checks of the representation are not in goldens | missing-test | library | P3 |
| [393](0393-amplification-bound-of-rejected-load-counts-records-with.md) | The amplification bound of a rejected load counts records with two-byte class tags | documentation | image, memory | P3 |
| [394](0394-spec-6-3-factory-is-class-side-member.md) | `spec_6_3_factory_is_a_class_side_member.ns` has no rationale comment citing §6.3 | documentation | tooling | P3 |
| [395](0395-golden-toml-records-trailing-spaces-in-stdout-editor.md) | A golden's `.toml` records trailing spaces in `stdout` an editor could strip | code-quality | tooling | P3 |
| [396](0396-six-golden-proposals-from-2026-09-18-audits.md) | Six golden proposals from the 2026-09-18 audits are not built | missing-test | syntax, library | P3 |
| [397](0397-two-converted-representation-citations-break-across-lines.md) | Two "Converted representation" citations break across lines | documentation | compiler, jit | P3 |
| [398](0398-project-reaches-its-modules-through-manifest-app-ns.md) | `a_project_reaches_its_modules_through_the_manifest/App.ns`'s comment claims more than the golden pins | documentation | tooling | P3 |
| [400](0400-whether-a-slot-can-be-a-breakpoint.md) | Whether a slot's reads and writes can be breakpoints is undecided | design-question | debugger, jit | P3 |
| [404](0404-no-debugger-goldens-script-a-session-against-its.md) | No debugger golden scripts a session against its expected stops | missing-test | debugger, tooling | P3 |
| [407](0407-dap-agent-answers-no-breakpointlocations-request.md) | The DAP agent answers no `breakpointLocations` request | enhancement | debugger | P3 |
| [408](0408-ctrl-c-does-not-pause-a-run-through.md) | Ctrl-C does not pause a run through the poll words | enhancement | debugger, interpreter | P3 |
| [410](0410-code-placement-takes-no-account-of-the-processor.md) | Code placement takes no account of the processor it runs on | research | jit | P3 |
| [411](0411-a-loop-head-is-aligned-however-rarely-it.md) | A loop head is aligned however rarely its loop runs a second time | enhancement | jit | P3 |
| [413](0413-print-inlining-lists-a-checked-arm-at-a.md) | `--print-inlining` lists a checked arm at a trapped site as `always` | code-quality | devtool, jit | P3 |
| [415](0415-optimized-code-computes-every-smallinteger-chain-tagged.md) | Optimized code computes every `SmallInteger` chain tagged | performance | jit | P3 |
| [416](0416-the-emitter-and-the-metadata-take-untyped-words-and-program-counters.md) | The emitter and the metadata take untyped words and program counters | code-quality | jit | P3 |
| [429](0429-there-is-no-map-literal.md) | There is no map literal | enhancement | syntax, library | P3 |
| [431](0431-a-where-clause-is-a-type-language-of-its-own.md) | A where clause is a type language of its own | design-question | syntax, tooling | P3 |
| [433](0433-the-editors-repair-pass-keeps-fewer-members-than-it-could-on-some-damaged-texts.md) | The editor's repair pass keeps fewer members than it could on some damaged texts | enhancement | syntax | P3 |
| [434](0434-an-interpolated-string-makes-one-intermediate-string-per-part.md) | An interpolated string makes one intermediate `String` per part, where one join could make none | performance | compiler, jit | P3 |
| [435](0435-optimized-code-builds-an-array-literal-through-a-frame-node.md) | Optimized code builds an array literal through a frame node, with no node of its own | performance | jit | P3 |
| [436](0436-optimized-code-loads-a-literal-made-once-through-a-frame-node.md) | Optimized code loads a String, Symbol, `LargeInteger` or boxed `Float` literal through a frame node | performance | jit | P3 |
| [437](0437-the-editor-does-not-warn-of-a-factory-parameter-name-in-a-clause.md) | The editor does not warn of a factory parameter's name read in a superclass or mixin clause | enhancement | analyzer | P3 |
| [442](0442-printing-diagnostics-is-quadratic-in-their-number.md) | Printing diagnostics is quadratic in their number | performance | tooling | P3 |
| [443](0443-the-editor-cannot-turn-a-string-concatenation-into-an-interpolation.md) | The editor cannot turn a string concatenation into an interpolation | enhancement | analyzer, plugin | P3 |
| [445](0445-machine-code-does-not-run-under-an-enforced-shadow-stack.md) | Machine code does not run under an enforced shadow stack | enhancement | jit, memory | P3 |
| [452](0452-largeinteger-arithmetic-has-no-row-stub.md) | `LargeInteger` arithmetic has no row stub | performance | jit, library | P3 |
| [453](0453-the-lean-gate-writes-every-generated-input-as-a-file-of-its-own.md) | The lean gate writes every generated input as a file of its own | performance | tooling | P3 |
| [454](0454-a-body-past-one-mebibyte-of-code-stays-interpreted-on-aarch64.md) | A body past one mebibyte of machine code stays interpreted on AArch64 | performance | jit | P3 |
| [455](0455-a-baseline-body-that-makes-a-block-is-compiled-twice.md) | A baseline body that makes a block is compiled twice | performance | jit | P3 |
| [458](0458-markdown-prose-is-not-held-to-80-columns.md) | Most Markdown prose is not held to 80 columns | enhancement | tooling | P3 |
| [461](0461-an-evaluation-searches-the-outer-frames-variables-once-per-variable.md) | An evaluation at a stop searches the outer frame's variables once per variable | performance | debugger | P3 |
| [462](0462-the-rust-code-has-grown-without-its-modules-being-cut-anew.md) | The Rust code has grown without its modules being cut anew | code-quality | jit, memory, interpreter, compiler, debugger, syntax, analyzer, tooling | P3 |
| [466](0466-whether-a-second-optimizing-tier-pays-is-undecided.md) | Whether a second optimizing tier pays is undecided | design-question | jit | P3 |
| [467](0467-two-passes-of-the-optimizer-grow-quadratically.md) | Two passes of the optimizer grow quadratically where scopes or variables grow with the body | performance | jit | P3 |
<!-- end index -->
