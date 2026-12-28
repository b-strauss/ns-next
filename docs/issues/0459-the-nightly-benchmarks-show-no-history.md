---
title: "The nightly benchmarks show no history"
kind: enhancement
areas: [tooling]
priority: P3
status: closed
opened: 2026-12-28
closed: 2026-12-28
resolution: "A page beside the specification draws every timed run, its scores kept on the website and made again from the artifacts"
origin: "Asked by the user on 2026-12-28, on the branch feature/standing-frames, for after that branch"
---

### Motivation

Whether a night's benchmarks changed can only be seen by opening each run of
`.github/workflows/benchmarks.yml` and comparing its summary with an earlier
one by hand: the summary sets ns-next against Java and CPython, never against
an earlier commit. The list of runs says nothing either. A run's name is fixed
when it starts, and a night on which `master` did not change is a green run
too: of the six runs from 2026-12-23 to 2026-12-28, all at `8aea1792b`, only
the first timed anything.

### Proposal

One page that draws the history (the user, 2026-12-28), beside the
specification's book on GitHub Pages:

- a curve over the timed commits for each of the sixteen programs and for the
  geometric mean, and for the front end's sets of `bench-parse`; each point
  names its commit and date, and the page begins with the change since the run
  before;
- a night that timed nothing is no point;
- ns-next against Java from the same run is drawn beside the runs per second,
  since a shared runner's nights differ by ten to twenty percent and Java ran
  on the same machine: the ratio takes part of that out.

Where the scores are kept and how the page is published:

- **The scores are kept on the website alone**, `benchmarks/history.json`,
  since each timed run's artifact, `are-we-fast-yet-<commit>`, is deleted
  after 90 days, the oldest of `master` on 2027-03-01. When the file cannot be
  read, nothing is published and the old website stays, and every benchmark
  run puts the whole history into its artifact as well.
- **One workflow publishes book and history together**, since a deployment to
  GitHub Pages replaces the whole website and `spec.yml` deploys the book at a
  push to `master`: two that deploy would take each other's pages away.

A run that turns red when a program became much slower was offered beside the
page, and a comparison with the last run in the summary; the user chose the
page alone.

### Where

`.github/workflows/benchmarks.yml`; `.github/scripts/benchmark_summary.py` and
`parse_benchmark_summary.py`; `.github/workflows/spec.yml`;
`docs/design/execution.md` ("Against Java and CPython").

### Resolution

<https://b-strauss.github.io/ns-next/benchmarks/> draws every timed run of
`master`: the change since the run before, a curve for the geometric mean, for
each of the sixteen programs and for each set of `bench-parse`, with commit,
date and value on hover and by the arrow keys. A switch chooses between
ns-next against Java from the same run and runs per second.

- `.github/scripts/benchmark_history.py gather` makes `history.json` as a
  union by run: the website's file, the newest whole history in an artifact,
  and the scores of every artifact of a run on `master` that has not expired.
  When the website's file cannot be read or is malformed, nothing is
  published. A broken artifact is left out with a warning, but after a 404,
  where the artifacts are the only source, it ends the publication, as does a
  404 without a whole history in any artifact once this script has left one.
- `benchmark_history.py page` puts the history into
  `.github/scripts/benchmark_history.html`, one file with its styles and
  script inline, which imports Apache ECharts 6.1.0 from jsDelivr, held to its
  hash by the import map.
- `.github/workflows/spec.yml` is the one workflow that deploys, book and
  history together, now after a benchmark run that left scores too, reading
  and deploying in one job of the concurrency group `pages`.
  `.github/workflows/benchmarks.yml` puts the whole history into its artifact.

`.github/scripts/test_benchmark_history.py` pins the union, a commit timed
twice, a run attempted again, the 404, broken files, missing scores, hostile
text and the page's arithmetic; the suite runs it through
`xtask/src/benchmark_history.rs`. The page was looked at in Chrome with the
eleven runs since 2026-12-01, in both colour schemes and at phone width, and
with a thousand made-up runs, which weigh 1.3 MB, 0.3 MB compressed.

Built on the branch `feature/benchmark-history`; the mechanism is described in
`docs/design/execution.md`, "The history on the website". No rule of the
specification changed, and nothing is left open.

### Rationale

- **The website keeps the scores** (the user, 2026-12-28), over a branch of
  their own, which needs a workflow with write permission to the repository,
  and over a file on `master`, which means a commit past every pull request
  for each run. The whole history in every artifact is the second copy the
  website alone would lack.
- **A union, never an append**: the first publication needs no seed, a file
  GitHub's cache serves late loses no run, and a publication repeated changes
  nothing.
- **A broken artifact stops nothing while the website answers**: stopping
  would hold back the book and every later point for up to 90 days, leaving it
  out costs at most that one run's point.
- **One workflow deploys**, since two would each have to publish the other's
  pages anyway. The job that asks whether a night timed anything stands
  outside the concurrency group, where it could push out a queued publication
  of the book and then do nothing.
- **The page opens against Java**: over the eleven runs the machines GitHub
  handed out differed by up to 1.9 times by Java's own scores, more than the
  ten to twenty percent the motivation names, so runs per second alone would
  call a machine a change.
- **ECharts from a package host** (the user, 2026-12-28), over drawing code of
  our own and over carrying the library on the website. It is the package's
  own module build, which imports nothing, since jsDelivr's generated modules
  promise no lasting bytes to hold to a hash.
- **The page alone** (the user, 2026-12-28): a run that turns red and a
  comparison in the run's summary were offered and declined.
