Read-only research in the working directory, the repository of ns-next, a native Rust runtime for Newspeak (ns-next). Run every command in the foreground. Do not modify any file except your report; do not dispatch subagents. Copy no code out of `prior-art/`: describe and cite.

Gilad Bracha (Newspeak's designer) has written design documents in `prior-art/newspeak/` (the canonical Newspeak repository, at {REPOSITORY_COMMIT}; top-level `*.md` files such as `VM_KERNEL_CONTRACT_DESIGN_*.md`, `BYTECODES_V5_SPEC_*.md`, `EASTASIA_DESIGN_*.md`, and any other design/spec documents there -- list them all with `ls prior-art/newspeak/*.md` and any docs/ directory; `prior-art/eurasia/docs/` and `prior-art/newspeak/formal-semantics/` belong with them). Compare them with ns-next's design, and say what ns-next can learn and how it compares.

ns-next is this repository at {NS_NEXT_COMMIT} on {NS_NEXT_BRANCH}. Its design lives in `docs/design/` (start with `docs/design/README.md`, "The map", and its principles), its specification in `docs/spec/`, and `CLAUDE.md` at the root summarizes the architecture. Read Bracha's documents fully; read ns-next's documents as far as needed to compare each topic.

Organize by topic, in this order: the VM-kernel contract / the boundary between VM and Newspeak code; the bytecode; snapshots and the image format; mirrors, reflection, live editing and hot swap; actors and concurrency; determinism, replay and time travel; the JIT and the performance strategy; memory and the collector; modules, platform namespaces, building and deployment; the debugger and the IDE; the specification and its method; and anything else Bracha's documents decide. For each topic three subsections: `### What Bracha decides` (with file and section citations), `### What ns-next decides` (with citations), and `### The differences, and judgement`: numbered differences, each with a verdict -- where Bracha's approach is better and ns-next could adopt or learn something (be specific: what, why, cost), where ns-next is ahead or deliberately different (and whether that is justified by ns-next's own principles).

The report's shape, in this order:
- a header naming both commits and the date;
- `## 0. What was read, and what is not there`: read in full, read in large part, surveyed by heading only;
- one numbered section per topic above;
- `## Where Bracha's documents reveal behaviour ns-next may have wrong`: each item probed with ns-next's existing binary where cheap, the probe named;
- `## Other things Bracha's documents decide`;
- `## The five most valuable lessons, ranked`, each with what, why and cost, then "Close behind".

State verdicts plainly -- which side is better, where ns-next is worse, what is a tie -- each with its reason; be concrete and cite; no generic praise.

Report, in English, to {OUTPUT} (create the directory if missing; never write over an existing file). Then reply with only the report's path and a five-line summary.
