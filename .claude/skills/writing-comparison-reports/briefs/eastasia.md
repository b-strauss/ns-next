Read-only research in the working directory, the repository of ns-next, a native
Rust runtime for Newspeak (ns-next). Run every command in the foreground. Do not
modify any file except your report; do not dispatch subagents. Copy no code out
of `prior-art/`: describe and cite.

`prior-art/eastasia/` is Gilad Bracha's high-performance native Newspeak VM in
Rust, sharing Eurasia's contract (snapshot format, V5 bytecode, kernel
operations), at {REPOSITORY_COMMIT}; its design documents are in
`prior-art/newspeak/`, at {NEWSPEAK_COMMIT}, and in Eastasia's own tree. Their
names and places change between commits, so find them rather than expect them:
list the Markdown files each repository tracks (`git -C prior-art/<repository>
ls-files '*.md'`) and read each that designs Eastasia. Compare it with ns-next
and say what ns-next can learn from it and how ns-next compares. ns-next aims at
the same thing: a high-performance native Newspeak VM in Rust.

ns-next is this repository at {NS_NEXT_COMMIT} on {NS_NEXT_BRANCH}: `CLAUDE.md`
at the root summarizes the architecture; `docs/design/README.md` maps the design
documents; the performance-relevant ones are `docs/design/execution.md`
(interpreter, baseline JIT, optimizing JIT, inlining, deoptimization, code
zone), `docs/design/dispatch.md` (inline caches), `docs/design/memory.md` (heap,
generational GC, write barrier); code under `crates/ns-runtime/src/` (jit/,
interpreter/, heap/) and `crates/ns-assembler/`.

Read Eastasia's design documents fully, and its code: every crate of its
workspace and its scripts, found from its tree (`git -C prior-art/eastasia
ls-files`) rather than expected -- the interpreter, the JIT, the type feedback,
the collector, the object and value representation, the image, and every other
part it has. Compare, with file:line citations on both sides, at least: value
representation and object layout; GC (generational? moving? write barrier?);
interpreter and dispatch; type feedback and inline caches; JIT design (tiers,
IR, register allocation, how machine code is generated -- own assembler or a
library such as Cranelift --, deoptimization, on-stack replacement, inlining,
speculation); every concept of its own a VM does not usually have (lineage and
replay among them, as long as it has them), each explained; safety (unsafe use,
how machine code is kept sound); testing; benchmarks and any performance numbers
Eastasia or its design doc report (how measured; compare with ns-next's measured
numbers in docs/design/execution.md or docs/PROGRESS.md, saying clearly when
numbers are not comparable); code size (lines of Rust, `find … -name '*.rs' |
xargs wc -l`). For each: which approach is better and why, and what concretely
ns-next could adopt (with cost). Note design ideas in Eastasia that ns-next has
not considered.

The report's shape, in this order:
- a header paragraph naming both commits, their dates and what was read and run;
- `## 0. What Eastasia is, in one paragraph`;
- one numbered section per topic above, in the order given (the JIT with
  subsections for tiers and trigger, IR and register allocation, machine code
  generation, and deoptimization, OSR, inlining, speculation), each ending in a
  verdict;
- `## Ideas in Eastasia ns-next has not considered`;
- `## The five most valuable lessons for ns-next, ranked`, each with what, why
  and cost;
- `## Overall assessment`: **Maturity**, **Completeness**, **Performance**,
  **Robustness**.

State verdicts plainly -- which side is better, where ns-next is worse, what is
a tie -- each with its reason; no generic praise.

Wrap every paragraph and list item at 80 characters; a table row stays one line,
and a link or a path is never split.

Report, in English, to {OUTPUT} (create the directory if missing; never write
over an existing file). Then reply with only the report's path and a five-line
summary.
