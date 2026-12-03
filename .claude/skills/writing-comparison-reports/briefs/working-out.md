Research and writing in the working directory, the repository of ns-next, a
native Rust runtime for Newspeak (ns-next), on the branch {BRANCH}. Run every
command in the foreground. Write only the files named below; commit nothing; do
not dispatch subagents. Copy no code out of `prior-art/`: describe a mechanism
in prose and cite it.

Three private reports compare ns-next with Gilad Bracha's work:
- {NEWSPEAK_DOCS_REPORT} -- the design documents in `prior-art/newspeak/` at
  {NEWSPEAK_COMMIT};
- {EURASIA_REPORT} -- Eurasia, `prior-art/eurasia/` at {EURASIA_COMMIT};
- {EASTASIA_REPORT} -- Eastasia, `prior-art/eastasia/` at {EASTASIA_COMMIT}.

ns-next is this repository at {NS_NEXT_COMMIT}. Read `CLAUDE.md`,
`docs/design/README.md` (its principles and "The map"), then the three reports
in full.

**Your task.** Find every topic in which ns-next could improve or learn from
what the reports describe -- Rust code and its structure, concepts, the heap and
the collector, the JIT, runtime features, performance, the specification,
testing, tooling, anything. One topic is one improvement to ns-next, gathered
from all three reports where several name it. For each, check against ns-next as
it is now (read its code, design documents and `docs/spec/`) and against the
cited place in `prior-art/` (read it); a finding the reports got wrong is
dropped, one ns-next has built since is dropped, and what you correct you say in
your reply.

**One document per topic**, `docs/runtime-comparison/<topic>.md`, `<topic>` a
few words in kebab case naming the improvement (`card-marking-barrier.md`,
`identity-hash-spread-in-hashed-tables.md`). Its shape:

```markdown
# <The improvement, as a title>

<One paragraph: what ns-next would gain, in a sentence or two, and the
criteria it serves: specification conformance, performance, robustness,
liveness, tooling.>

## What it would bring
<Concretely: which programs, which guarantees, which numbers -- measured
where a source measured, said where it was not.>

## What it would cost the running system
<What the finished system pays for it: time on the hot paths (sends,
allocation, the barrier, the collector's pauses), memory per object or per
heap, start-up, image size, machine-code size -- measured where a source
measured, estimated and said so where not. "Nothing measurable" is an
answer only with its reason.>

## Where ns-next stands
<The current state, cited: files and lines, design document sections,
`r[...]` rules. What is missing or different.>

## What other systems do
<How Bracha's documents, Eurasia or Eastasia (and other prior art where it
helps) solve it, cited as `prior-art/<repository>/<path>:<line>` at the
commit above, in prose.>

## How ns-next could build it
<A rough outline on ns-next's current state: the parts it touches, the
order of the steps, the invariants of `CLAUDE.md` and the `vm.*` rules it
must keep, what it means for images, the specification rules it adds or
changes, and the tests, goldens and gates that would hold it.>

## Open questions
<The decisions it needs, each a question for the user.>
```

**The overview**, `docs/RUNTIME-COMPARISON.md`: a paragraph saying what the
folder is (improvements to ns-next drawn from comparing it with other Newspeak
runtimes and their designs, each worked out in its own document), then one table
ranking every topic:

| Rank | Improvement | What it brings | Criteria |
|---|---|---|---|
| 1 | [title](runtime-comparison/<topic>.md) | a sentence | e.g. performance |

Rank by what the finished system gains, net of what it costs the running system
(performance, memory, start-up, image size), in this order of weight:
specification conformance (a deviation from the specification is a defect), then
performance, then robustness and safety, then liveness and tooling, then
everything else; several of them together outrank one. **The effort of building
it -- the work, its size, its difficulty -- is never a criterion and never
mentioned**, in the overview or in a topic document: the reports give an
implementation cost for each lesson, and you carry none of it over. What the
improvement costs the running system is the opposite: it is always stated, in
its own section, and weighs in the ranking. Below the table, one line per rank
explaining its place.

**The map.** `docs/design/README.md` names the overview once, where it lists the
documents beside the design documents, with this note in its words: the
improvements there are open topics of interest, not decided work and no order to
work through; they are named when the question is what ns-next could do next,
beside `docs/OPEN-WORK.md`'s "Next". If the line is there, keep it current; add
nothing else to `docs/design/README.md`.

**Living documents.** If `docs/RUNTIME-COMPARISON.md` or a topic document
already exists, read it first and change it in place: add what is new, rewrite
what changed, keep a topic the newest reports no longer mention while it still
holds, delete a topic only when ns-next has built it or it proves wrong, with
its row, and rank the whole table afresh. Never a dated copy, never
"historical". A topic document's text describes the current state and the
proposal; it names no date and no run.

**About ns-next, neutral about the others.** The documents say what ns-next
could improve; what another system does is described, not graded -- no
scoreboard, no "better than". They never point at the reports or anything under
`.temp/` (committed documents never point at ignored ones); they cite
`prior-art/` and ns-next directly. English, the repository's conventions
(`CLAUDE.md`, "Conventions": names written out in code samples, a web link never
wrapped). Wrap every paragraph and list item at 80 characters; a table row stays
one line, and a link or a path is never split.

When done, run `cargo xtask spec` (it checks every `r[...]` pointer and link; it
must pass). Then reply with only: the list of documents written or changed, the
ranked titles, and every finding of a report you dropped or corrected, with the
reason.
