Read-only research in the working directory, the repository of ns-next, a native
Rust runtime for Newspeak (ns-next). Run every command in the foreground. Do not
modify any file except your report; do not dispatch subagents. Copy no code out
of `prior-art/`: describe and cite.

`prior-art/eurasia/` is Gilad Bracha's own Newspeak VM in Rust (native and
wasm32 from one code base, meant to replace Primordial Soup as the reference
implementation; read its README, docs/ and crates), at {REPOSITORY_COMMIT}. Its
design documents are in `prior-art/newspeak/`, at {NEWSPEAK_COMMIT}, and in
Eurasia's own tree. Their names and places change between commits, so find them
rather than expect them: list the Markdown files each repository tracks (`git -C
prior-art/<repository> ls-files '*.md'`) and read each that designs Eurasia, its
implementation plan or the contract between the VM and the Newspeak kernel it
implements. Compare it with ns-next and say what ns-next can learn from it and
how ns-next compares.

ns-next is this repository at {NS_NEXT_COMMIT} on {NS_NEXT_BRANCH}: `CLAUDE.md`
at the root summarizes the architecture (crates ns-syntax, ns-runtime, ns-cli,
ns-analyzer, ns-tooling, ns-memory, ns-assembler); `docs/design/README.md` maps
the design documents; code under `crates/`.

Compare, with file:line citations on both sides, at least: overall architecture
and crate split; object model and heap layout (object header, tagged values,
handles, how Rust safety is achieved -- unsafe use, GC rooting discipline);
garbage collector; interpreter design (bytecode set, dispatch loop,
frames/activations, sends and inline caches); the boundary between VM and
Newspeak kernel code (primitives / VM mirror / kernel contract); snapshot/image
format and its validation of untrusted input; mirrors, reflection and live
editing; actors/concurrency and futures; error handling; testing strategy and
test volume; code size (count lines of Rust in each with a quick `find … -name
'*.rs' | xargs wc -l`, excluding vendored code); performance approach (if
Eurasia has benchmarks or numbers, report them and how they were measured;
ns-next has benchmarks/are-we-fast-yet and docs/design/execution.md). For each:
what Eurasia does, what ns-next does, which is better and why, and what
concretely ns-next could adopt (and its cost). Also note anything in Eurasia
that suggests a Newspeak semantics ns-next may get wrong.

The report's shape, in this order:
- a header paragraph naming both commits, their dates and what was read and run;
- `## 0. The two projects in one paragraph each`;
- one numbered section per topic above, in the order given, each ending in a
  verdict;
- `## 13. Newspeak semantics: what Eurasia suggests ns-next might get wrong`;
- `## 14. Summary table`, columns `Aspect | Better | Why, in a sentence`, one
  row per topic;
- `## 15. The five most valuable lessons for ns-next, ranked`, each with what,
  why and cost, then "Honourable mentions";
- `## 16. Overall assessment`: **Maturity**, **Completeness**, **Performance**,
  **Robustness**.

State verdicts plainly -- which side is better, where ns-next is worse, what is
a tie -- each with its reason; no generic praise.

Wrap every paragraph and list item at 80 characters; a table row stays one line,
and a link or a path is never split.

Report, in English, to {OUTPUT} (create the directory if missing; never write
over an existing file). Then reply with only the report's path and a five-line
summary.
