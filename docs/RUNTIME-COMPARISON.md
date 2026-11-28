# Runtime comparison

Improvements to ns-next drawn from comparing it with other Newspeak
runtimes and their designs -- Gilad Bracha's design documents for the
kernel contract and its two Rust VMs (`prior-art/newspeak/`), Eurasia
(`prior-art/eurasia/`), Eastasia (`prior-art/eastasia/`) and, where it
helps, Primordial Soup (`prior-art/primordialsoup/`). Each improvement
is worked out in a document of its own under
[`runtime-comparison/`](runtime-comparison/): what it would bring, what
it would cost the running system, where ns-next stands, what the other
systems do, how ns-next could build it, and the questions it leaves to
decide. The table ranks them by what the finished system gains, net of
what it costs the running system in time, memory, start-up and image
size: specification conformance weighs most, then performance, then
robustness and safety, then liveness and tooling; an improvement that
serves several outranks one that serves a single criterion.

| Rank | Improvement | What it brings | Criteria |
|---|---|---|---|
| 1 | [Conformance against Primordial Soup's own test suites](runtime-comparison/conformance-against-primordial-soups-test-suites.md) | The canonical implementation's kernel, access, weak, collection and mirror tests run on ns-next, every difference named with its rule or decision. | spec conformance, robustness |
| 2 | [The formal semantics' test cases as goldens, its open questions as rules](runtime-comparison/formal-semantics-cases-and-questions.md) | Goldens for the cases Bracha's executable models check, and a rule for the forcing order of simultaneous slots and each question the prose leaves open. | spec conformance |
| 3 | [Promises as VM records, and one function for every crossing between actors](runtime-comparison/actor-promises-and-the-crossing-function.md) | E-order kept under forwarding, isolation checked in one place, and `<-:` an ordinary send, when the actors gap is closed. | spec conformance, robustness |
| 4 | [One program space shared by every actor's heap](runtime-comparison/program-space-shared-by-actors.md) | Many actors run one copy of the program, its machine code and its guards; a heap per actor holds only data. | spec conformance, performance, memory |
| 5 | [The activation mirror's operations, and what an activation is after its run](runtime-comparison/activation-mirror-operations-and-detached-activations.md) | The reflection gap closed against Bracha's full protocol, with a decided answer for a mirror on a frame whose run has ended. | spec conformance, liveness, tooling |
| 6 | [Lexical sends past depth 0 inlined by the optimizing tier](runtime-comparison/inlined-lexical-sends-past-depth-zero.md) | A nested class's sends to its enclosing objects inlined behind one guard, as sends to `self` are. | performance |
| 7 | [An effect class on every row of the VM mirror](runtime-comparison/effect-classes-on-mirror-rows.md) | The optimizer knows which builtins are functions, the debugger can evaluate without side effects, and every nondeterministic row is on one checked list. | performance, tooling, robustness |
| 8 | [A profile by kind of what leaves machine code](runtime-comparison/profile-of-what-leaves-machine-code.md) | A sorted count of every leaf call and exit by kind, selector and receiver, which names the next thing to take in line. | performance, tooling |
| 9 | [Identity hashes spread before they index a table](runtime-comparison/identity-hash-spread-in-hashed-tables.md) | Identity-keyed tables stop clustering when objects are hashed in a regular rhythm. | performance |
| 10 | [A program's own number class as the right operand of kernel arithmetic](runtime-comparison/program-defined-numbers-in-mixed-arithmetic.md) | `3 + q` reaches a program's number instead of signalling, as the adopted kernel API has it. | conformance with the adopted kernel API, the principles |
| 11 | [A digest of the reachable heap, compared between the tiers mid-run](runtime-comparison/heap-digest-oracle-between-tiers.md) | Every field of every live object becomes pinned output, so a value machine code corrupts is found where it happens. | robustness |
| 12 | [Measurements of warm code, warm-up and pauses](runtime-comparison/warm-code-and-pause-measurements.md) | An event-driven workload, warm-up curves and pause distributions beside the steady-state scores. | performance |
| 13 | [A full collection that leaves the old space's live prefix alone](runtime-comparison/dense-prefix-in-the-full-collection.md) | A full collection's slide skips the packed long-lived bottom of the old space. | performance |
| 14 | [A space for large objects that are never moved](runtime-comparison/unmoved-large-object-space.md) | Large arrays are no longer copied by a full collection, and their memory goes back when they die. | performance, memory |
| 15 | [Type feedback and inlining decisions carried in an image](runtime-comparison/optimization-feedback-in-the-image.md) | A loaded program compiles its hot bodies at once instead of warming up again. | performance |
| 16 | [A benchmark over a large heap of scattered objects](runtime-comparison/large-scattered-heap-benchmark.md) | The cost of memory itself and of collecting a big live set, which the benchmark set keeps constant, is measured. | performance |
| 17 | [Recording a run at the host boundary and replaying it](runtime-comparison/record-and-replay-at-the-host-boundary.md) | A failing run is reproduced exactly, and the debugger gains the basis for stepping backwards. | robustness, tooling |
| 18 | [Transcendental functions that answer the same bits on every platform](runtime-comparison/bit-identical-transcendental-functions.md) | `sin`, `exp` and their kin stop depending on the platform's C library. | robustness |
| 19 | [Running out of memory as an error a program can handle](runtime-comparison/out-of-memory-as-a-newspeak-error.md) | Exhausting the heap signals a Newspeak error and runs `ensure:` blocks instead of ending the process. | robustness |
| 20 | [A gate that `ns-next build` writes the same bytes twice](runtime-comparison/build-reproducibility-gate.md) | Every golden built twice in two processes and directories, the images compared byte for byte. | robustness |
| 21 | [One host interface for every effect of the runtime](runtime-comparison/one-host-interface-for-every-effect.md) | A host supplies, redirects or records the clock, the transcript and every later effect. | robustness, tooling, embedding |
| 22 | [A card-marking write barrier, measured against the remembered set](runtime-comparison/card-marking-barrier.md) | A measured answer to whether an unconditional byte store is the cheaper barrier for ns-next's programs. | performance |
| 23 | [Rules for resuming an image of a running world](runtime-comparison/resume-rules-for-a-running-world-image.md) | Host-bound objects, the stack's layout, a report of what was written and a run's lineage, decided with the suspend and resume design. | liveness, robustness |
| 24 | [Population queries through the mirrors, independent of the collector](runtime-comparison/population-queries-through-mirrors.md) | A program finds its instances, applications and subclasses, with an answer no collection schedule changes. | liveness, tooling |
| 25 | [A foreign function interface whose callbacks cannot break a turn](runtime-comparison/host-interface-with-synchronous-callbacks.md) | Rules for exceptions, non-local returns, nesting and turns at a callback, set before the interface exists. | robustness, safety |
| 26 | [An image built without source for a program that uses the mirrors](runtime-comparison/sources-follow-mirrors.md) | A stripped image of a program that needs its source is noticed when it is built. | robustness, tooling |

Why each stands where it does:

1. The only check of ns-next's semantics that ns-next's authors did not write,
   over the whole kernel, at no cost to a running program.
2. Conformance again at no running cost, but over fewer cases, most of which
   goldens already hold; its one new rule states what the code does.
3. Actors are a gap of the specification, and this fixes the two properties --
   E-order and isolation -- that the actor rules promise; it costs a program
   without actors nothing.
4. The same gap, and it decides what a thousand actors cost in memory and
   warm-up; below 3 because sharing puts a write discipline and cohort-wide
   stops on the running system.
5. A second gap of the specification, smaller in reach than actors, with
   liveness and tooling beside it; it costs only programs that reach an
   activation.
6. The largest gain in speed among the topics for code written in Newspeak's own
   style; it costs machine-code size within the inlining limits.
7. Three criteria at no cost on any path, but its performance part pays only
   when the optimizing tier's later stages read the classes.
8. It raises no program's speed itself; it decides which work does, and three
   unexplained measurements wait for it.
9. A real cost in identity-keyed tables for the price of a multiplication per
   lookup, limited to programs that hash in a rhythm; unmeasured on ns-next.
10. A valid program that fails today, fixed at no cost to the path of two kernel
    numbers; it stands below the performance topics because Bracha's
    specification does not require it and a recorded decision excludes it.
11. The strongest of the robustness topics: it widens what every existing gate
    checks, and costs nothing unless asked for.
12. Measurements that guard the baseline JIT's and the collector's purpose; they
    change nothing by themselves.
13. Shorter full-collection pauses on large stable heaps at no cost per store in
    its first form; its full form needs new barrier state.
14. Shorter pauses and prompt release of memory for programs with large objects,
    against page-rounded blocks and a region every heap walker must know.
15. Faster start from an image, against image size, load-time verification and
    compile time moved to the start; it presupposes an image written after a
    program ran.
16. A measurement of what no current benchmark shows; it informs 13, 14 and 22
    and changes nothing by itself.
17. Robustness and tooling together, but it binds every tier to a lasting
    discipline, restricts when weak references clear while recording, and rests
    on 7 and 21.
18. Removes a platform dependence no test has yet seen fail, for a possible
    constant factor on programs that live in these functions.
19. Turns the one bound that still ends the process into an error, for a reserve
    of memory held back.
20. Holds a rule the specification already states against the ways it breaks
    silently; no cost, and no failure known today.
21. Structure that 17 and any embedding need; by itself it gives a redirected
    transcript and a controllable clock, for one indirect call per effect.
22. Performance, but its net is unknown and may be negative: fewer instructions
    per store against a costlier scavenge and a weaker invariant.
23. Design rules for a feature not built; they cost nothing until then and
    belong to its design.
24. A capability for live programs at the cost of a heap walk per query; it
    raises an authority question before it brings anything.
25. Rules for a feature ns-next may never get, which would put native frames
    below a safepoint -- the largest cost to the running system of any topic.
26. A small diagnostic at build time; nothing in the running system changes.
