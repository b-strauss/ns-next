# Open work as issue files Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every piece of open work of ns-next becomes one Markdown file
under `docs/issues/`, with the facts a GitHub issue carries -- kind, areas,
priority, status -- in its header, checked by the commit gate; the
4,500-line `docs/OPEN-WORK.md` shrinks to "Next", the road moves into a
short `docs/ROADMAP.md`, and the design documents describe what is built
and name the open issues of each mechanism.

**Architecture:** An issue is `docs/issues/<NNNN>-<slug>.md`: a YAML
header of fixed fields, then the headings of its kind. A new xtask module,
`xtask/src/issues.rs`, parses the headers, checks them and the links to
them, and writes the index `docs/issues/README.md`; the commit gate runs
it as the step `issues`. The skills file, read and close issues as files;
a pull request names the issues it opens and closes.

**Tech Stack:** Rust (xtask, no new dependency: the header is a fixed
subset of YAML parsed by hand), Markdown.

**Spec:** the decisions taken with the user on 2026-12-06, which this
plan states in full below; there is no other spec document.

## The decisions (user, 2026-12-06)

1. **File name and identity:** a four-digit number and a slug,
   `docs/issues/0042-a-float-floored-remainder-can-answer-the-divisor.md`,
   referred to as "issue 42". A number is never reused.
2. **Closing:** the file stays; its header gains `status: closed`,
   `closed: <date>` and `resolution: "<what closed it>"`. The body is
   left as written. The index lists open issues only.
3. **What leaves `docs/OPEN-WORK.md`:** everything but "Next". Each
   closable item, each open design question (kind `design-question`),
   each research direction or options list (kind `research`) and each
   open step of the road becomes an issue file. The road becomes
   `docs/ROADMAP.md`: per step its order, goal and reason in a few lines,
   built steps in one line each pointing at `docs/PROGRESS.md`, open
   steps naming their issues. "Next" names issues by number.
4. **Design documents name the issues, never the reverse in place of
   them:** every `Planned: …` section of a design document moves into its
   issue file (the full text); the document describes what is built and,
   at the mechanism, carries a reference line
   `Open: [issue 42](../issues/0042-….md), <one sentence>; …`. A
   `Partial:` section names what is built and points at the issues for
   what is missing. An issue's "Where" may link a design section.
5. **Knowledge stays in the repository** (made moot as a separate step by
   decision 3: the issue file is in the repository): an item's full text
   -- measurements, causes, analyses, decisions with their dates -- goes
   into its issue file, nothing shortened.
6. **Pull requests name the issues:** a pull request's body lists the
   issues it closes and the issues it opens, each as a link to the file on
   the branch; the commit that finishes the work sets the file's status.
7. **The labels** of the earlier GitHub plan are dropped; GitHub's issue
   tracker is not used for ns-next's open work.
8. Kept from the discarded commits (local branch
   `backup/open-work-github-issues`): the skill `briefing-subagents`
   moves into the repository, and a pull request is marked ready for
   review once its branch's reviews are clean, not after its checks
   pass.

## Global Constraints

- English everywhere in the repository; names written out (`CLAUDE.md`,
  "Conventions"); conventional commits with the trailer
  `Co-Authored-By: <the committing model>` and
  `Claude-Session: https://claude.ai/code/session_01J94EWdQeHNx6zhAGKZE9kC`,
  committed with `git commit -F <file>`.
- `cargo xtask gates commit` before every commit that changes more than
  Markdown. No new external dependency.
- Documentation describes the current state; a plan is left as written.
- Issue kinds, exactly these: `bug`, `spec-deviation`, `missing-test`,
  `code-quality`, `performance`, `investigation`, `enhancement`,
  `documentation`, `specification`, `design-question`, `research`.
- Areas, exactly these: `syntax`, `compiler`, `interpreter`, `jit`,
  `memory`, `image`, `debugger`, `devtool`, `library`, `analyzer`,
  `plugin`, `tooling`.
- Priorities by consequence, never by rarity: `P1` a valid program or
  input gets a wrong result, a crash, an abort or undefined behaviour;
  `P2` wrong or missing without a wrong result (every other bug, every
  `spec-deviation`, a missing invariant test, measured performance work,
  the investigation of a measured slowdown, a planned enhancement, an
  open design question that blocks planned work); `P3` an improvement
  without a defect (`code-quality`, ideas, unmeasured optimizations,
  `documentation`, `research`).
- The repository is public: no local path, nothing from `.temp/`, no
  personal detail in any issue.

## The issue file

```markdown
---
title: "A `Float`'s floored `\\` can answer the divisor itself"
kind: bug
wrong-output: true
areas: [library]
priority: P1
status: open
opened: 2026-10-11
origin: "Review of the numbers sub-project, 2026-10-11"
related: [137]
---

### What happens
…
```

Header fields in this order, one per line: `title` (double-quoted,
`\"` and `\\` the only escapes), `kind`, `wrong-output` (only `true`,
only beside `kind: bug`, else absent), `areas` (`[a, b]`, at least one,
no repeat), `priority`, `status` (`open` or `closed`), `opened`
(`YYYY-MM-DD`), `closed` and `resolution` (both present exactly when
closed; `resolution` double-quoted), `origin` (double-quoted), `related`
(optional, `[n, m]`, numbers of other existing issues). Body headings per
kind, each `###`, a heading left out only where it would say nothing:

| Kind | Headings |
|---|---|
| `bug` | What happens · What should happen · Program that shows it · Where |
| `spec-deviation` | What the specification says · What ns-next does · Program that shows it · Where |
| `performance`, `investigation` | What is slow or unexplained · Measurement · Proposal or hypotheses · Where |
| `enhancement` | Motivation · Proposal · Prior art · Where |
| `design-question` | The question · Options · What decides it · Where |
| `research` | The direction · Options and prior art · Where |
| `missing-test`, `code-quality`, `documentation`, `specification` | What to do · Where · Why |

## Review Focus

- A header field out of order, duplicated or unknown: refused with the
  file and line, never silently ignored.
- A title holding `"`, `\` or a backtick (`\\` is a Newspeak selector):
  parsed back exactly, and the index shows it as written.
- Two branches that each filed issue 300: the second merge's gate refuses
  the duplicate number naming both files.
- A link to an issue whose slug changed: refused, naming the stale link.
- An `Open:` line still naming an issue that a batch closed: refused.

---

### Task 1: The issues check and index in xtask

**Files:**
- Create: `xtask/src/issues.rs`
- Modify: `xtask/src/main.rs` (task `issues`, `Part::Issues` in the
  `commit` group after `Part::Spec`, its label `issues`)
- Modify: `xtask/src/spec.rs` (`pointers_in` also walks `docs/issues/`)
- Modify: `.github/workflows/tests.yml` (a step
  `cargo xtask gates commit --only issues` beside "spec book", on Linux
  alone as that step is)
- Create: `docs/issues/README.md` (what an issue is, how to file one,
  the generated index between `<!-- index -->` and `<!-- end index -->`,
  empty at first)
- Modify: `CLAUDE.md` ("The gates": the commit row names the step)

**Interfaces:**
- Produces, in `xtask/src/issues.rs`:
  - `pub struct Issue { pub number: u32, pub slug: String, pub title: String, pub kind: Kind, pub wrong_output: bool, pub areas: Vec<Area>, pub priority: Priority, pub status: Status, pub opened: String, pub closed: Option<String>, pub resolution: Option<String>, pub origin: String, pub related: Vec<u32> }`
  - `pub enum Kind`, `pub enum Area`, `pub enum Priority`, `pub enum Status { Open, Closed }`, each with `fn name(self) -> &'static str` and `fn parse(text: &str) -> Option<Self>`
  - `pub fn parse_issue(file_name: &str, text: &str) -> Result<Issue, String>`
  - `pub fn issues_in(directory: &Path) -> Result<Vec<Issue>, String>` (every `*.md` but `README.md`, sorted by number)
  - `pub fn check_issues(issues: &[Issue]) -> Result<(), String>` (unique numbers, `related` existing and not itself)
  - `pub fn index(issues: &[Issue]) -> String` (the table of open issues, sorted by priority then number: `| # | Title | Kind | Areas | Priority |`, kind `bug, wrong-output` when flagged)
  - `pub fn check_index(readme: &str, issues: &[Issue]) -> Result<(), String>`
  - `pub fn write_index(root: &Path) -> Result<(), String>`
  - `pub struct IssueLink { pub document: PathBuf, pub line: usize, pub target: String, pub on_open_line: bool }`
  - `pub fn links_in(root: &Path) -> Result<Vec<IssueLink>, String>` (Markdown links into `docs/issues/` from `CLAUDE.md`, `docs/*.md`, `docs/design/*.md` and `docs/issues/*.md`, fenced blocks skipped as `spec.rs`'s `walk_markdown` does)
  - `pub fn check_links(issues: &[Issue], links: &[IssueLink]) -> Result<(), String>`: every link names an existing file exactly; a link on a line beginning `Open:` names an open issue; every open issue is linked from at least one document outside `docs/issues/`
  - `pub fn run(root: &Path, check_only: bool) -> Result<(), String>` (`cargo xtask issues` writes the index; `--check` and the gate check it and everything above)

- [ ] **Step 1: Write the failing tests** in `issues.rs`'s test module,
  each building files in a temporary directory under `target/` or
  parsing strings:
  - `a_header_with_every_field_parses` (the example above, closed
    variant too; asserts every field)
  - `a_title_with_quotes_backslashes_and_backticks_reads_back_exactly`
    (`"A `Float`'s floored `\\\\` and \"quoted\""` → the text with one
    `\\` pair and `"quoted"`)
  - `a_field_out_of_order_is_refused`, `an_unknown_field_is_refused`,
    `a_repeated_field_is_refused` (error names file and line)
  - `wrong_output_beside_another_kind_is_refused`
  - `a_closed_issue_without_resolution_is_refused`,
    `an_open_issue_with_a_closed_date_is_refused`
  - `a_file_name_disagreeing_with_its_number_is_refused` (`0042-x.md`
    is number 42; `42-x.md` and `0042_x.md` are refused; the slug is
    lowercase letters, digits and single hyphens)
  - `two_files_with_one_number_are_refused` (names both files)
  - `a_related_number_without_its_file_is_refused`
  - `the_index_lists_open_issues_by_priority_then_number`
  - `a_stale_index_is_refused`
  - `a_link_to_a_renamed_slug_is_refused`
  - `an_open_line_naming_a_closed_issue_is_refused`
  - `an_open_issue_no_document_links_is_refused`
- [ ] **Step 2:** `cargo nextest run -p xtask issues` — FAIL (module
  missing).
- [ ] **Step 3:** Implement the module, the task and `Part::Issues`, run
  in this process as `Part::Spec` is (a `cargo run -p xtask` step would
  rebuild the running executable, which Windows keeps locked). Write
  `docs/issues/README.md`: how an issue is filed (pointing at the skill
  `filing-an-issue`), the header and the headings table above, then the
  index markers.
- [ ] **Step 4:** `cargo nextest run -p xtask issues` — PASS;
  `cargo xtask issues --check` — passes on the empty directory.
- [ ] **Step 5:** `cargo xtask gates commit`; commit
  `feat: open work as issue files, checked and indexed by xtask`.

### Task 2: The skills

**Files:**
- Create: `.claude/skills/briefing-subagents/SKILL.md` (from
  `git show backup/open-work-github-issues:.claude/skills/briefing-subagents/SKILL.md`,
  with "never files an issue" kept and its item 5 naming the open issues
  of the reviewed areas from `docs/issues/README.md` instead of
  `search_issues`)
- Create: `.claude/skills/filing-an-issue/SKILL.md` (from the backup's
  version, rewritten for files: next number is the highest existing plus
  one; search `docs/issues/` first; the header and headings of this plan;
  the priority criteria; the reference line in the design section of the
  mechanism in the same commit; closing sets `status`, `closed`,
  `resolution` and removes the reference line, in the commit that
  finishes the work; `cargo xtask issues` rewrites the index; nothing on
  GitHub's tracker; no local detail)
- Modify: `.claude/skills/handling-review-findings/SKILL.md`,
  `.claude/skills/making-design-decisions/SKILL.md`,
  `.claude/skills/writing-comparison-reports/SKILL.md`,
  `.claude/skills/finishing-a-batch/SKILL.md`,
  `.claude/skills/watching-a-pull-request/SKILL.md` -- each as the
  backup's commits `26246047`, `99a58d33` and `4b3bb453` changed it, with
  "issue" meaning an issue file, and:
  - `making-design-decisions`: reads the open issues of the aspect's
    areas from the index among the constraints; a decision closes its
    `design-question` issue with the decision as `resolution` and lands
    in the design document;
  - `finishing-a-batch`: step 3 sets the status of every issue the batch
    closed and files what it leaves open; step 5 checks that each open
    issue the batch filed is named by its mechanism's `Open:` line and no
    closed one still is; step 8's pull request body has the sections
    "Closes" and "Opens", each issue as a link to its file on the
    branch, and the pull request is ready once the reviews are clean.

- [ ] **Step 1:** Write the files. **Step 2:** Read each against the
  decisions above; no mention of GitHub issues, labels or `Fixes #n`
  survives (`grep -rn "Fixes #\|search_issues\|issue_write\|labels.yml" .claude/skills`
  is empty). **Step 3:** Commit
  `docs: the skills file, read and close issues as files`.

### Task 3: Drafting everything that is not drafted yet

Drafts exist from the abandoned GitHub plan: `.temp/issues/part-a.json`
(146) and `.temp/issues/part-b.json` (149), with titles, labels,
priorities and bodies; some bodies were shortened to a link. Undrafted:
the open design questions (OPEN-WORK "Open design questions"), the
items both drafts kept back as decisions or options (each report's
"stays" list), the research and option lists, the road's open steps and
the eleven `Planned: …` sections of `docs/design/` (`grep -nE "^#+ .*Planned" docs/design/*.md`).

**Files:** only under `.temp/issues/` (read-only on the repository).

- [ ] **Step 1:** Convert every draft to the issue file format: header
  from its labels (`wrong-output` label → `wrong-output: true`, `area: x`
  → `x`), `opened` the item's earliest date (else 2026-12-06),
  `origin` from its Origin section, `{{ref: …}}` → `related`; the body
  re-made from the item's **full** text in `docs/OPEN-WORK.md` under the
  kind's headings, nothing shortened, relative links rewritten for
  `docs/issues/` (`../design/execution.md`).
- [ ] **Step 2:** Draft the undrafted items the same way, a
  `Planned: …` section's whole text into its issue.
- [ ] **Step 3:** Settle the points the drafting found, checking the
  code: the next free instruction tag (`image/opcodes.rs`), perf-34
  against `inline_cache.rs`'s `nested_guard`, images-35 against
  `debugger.md`, "Hit counts and temporary breakpoints", perf-47's
  missing list, perf-1's "research file", the two "already closed?"
  items of each part. A contradiction between a document and the code
  that is older than this branch goes to the user.
- [ ] **Step 4:** Per OPEN-WORK section, a table
  `| key | title | kind | areas | priority | reason |` in
  `.temp/issues/tables.md`.

### Task 4: The user approves the tables (stop point)

- [ ] Present each section's table to the user, one section at a time,
  with the open points of Task 3 step 3; apply every change the user
  asks for. Nothing is written into `docs/issues/` before its section is
  approved.

### Task 5: The migration, one commit per OPEN-WORK section

**Files:** `docs/issues/*.md`, `docs/issues/README.md`,
`docs/OPEN-WORK.md`, the design documents named, `docs/ROADMAP.md`,
`crates/ns-runtime/tests/jit.rs` (its comment naming an OPEN-WORK item).

Numbers are assigned in `docs/OPEN-WORK.md`'s order, from 1, the
`Planned: …` sections of `docs/design/` after them in the order of the
map in `docs/design/README.md`.

- [ ] **Step 1, per section:** write its approved issue files; add or
  update the `Open:` line of each issue's mechanism in its design
  document (the design section the item pointed at); replace every
  pointer to the item by name -- in `docs/design/`, `CLAUDE.md`, tests'
  comments (`grep -rn "OPEN-WORK" --include=*.rs --include=*.md .`) --
  by a link to the issue; remove the items from `docs/OPEN-WORK.md`;
  `cargo xtask issues`; `cargo xtask gates commit`; commit
  `docs: <section> as issue files`.
- [ ] **Step 2:** The design documents' `Planned: …` sections: each
  replaced by its `Open:` line, its text now in its issue; a `Partial:`
  section keeps what is built. One commit.
- [ ] **Step 3:** `docs/ROADMAP.md` from "The road to a high-performance
  VM": per step its order, goal and reason; a built step one line
  pointing at its `docs/PROGRESS.md` entry, after checking that entry or
  the design documents hold the step's dates, measurements and decisions
  (what is missing goes into the design document of the mechanism);
  an open step naming its issues. "Next" in `docs/OPEN-WORK.md` names its
  issues by link and keeps its text. One commit.

### Task 6: The documents that describe the open work

**Files:** `CLAUDE.md`, `docs/design/README.md`, `docs/OPEN-WORK.md`'s
header, `docs/PROGRESS.md` (the milestone).

- [ ] **Step 1:** `CLAUDE.md`: the paragraph beginning
  "`docs/OPEN-WORK.md`'s "Next" names the next piece of work" says that
  "Next" is there, the road in `docs/ROADMAP.md` and everything else
  still to do in `docs/issues/`, one file each, with how an issue is
  closed; the rest of that paragraph (fixed on the branch, residuals,
  rounds, older findings to the user) unchanged; every other mention of
  `OPEN-WORK.md` as the list of open work rewritten.
- [ ] **Step 2:** `docs/design/README.md`: "Unbuilt work is marked, not
  paraphrased" becomes the rule of decision 4 (planned work in its issue,
  the document's `Open:` line, `Partial:`); the map's list of documents
  beside the design documents names `docs/issues/` and `docs/ROADMAP.md`;
  "Gates" names the step `issues`.
- [ ] **Step 3:** `docs/OPEN-WORK.md` keeps a short header (what "Next"
  is, where the rest is) and "Next".
- [ ] **Step 4:** `docs/PROGRESS.md`: the milestone's entry.
- [ ] **Step 5:** `cargo xtask gates commit`; commit
  `docs: the open work lives in docs/issues`.

### Task 7: Finishing

- [ ] The skill `finishing-a-batch`: fresh-session check from
  `CLAUDE.md` and `docs/design/README.md` to an issue and back; the
  whole-branch review (Fable); every finding fixed on the branch.
- [ ] Delete the local branch `backup/open-work-github-issues` and
  `.temp/issues/`.
- [ ] Offer the push and the pull request; after the merge, delete
  `~/.claude/skills/briefing-subagents/` (the repository's copy replaces
  it) and update the memory `open-work-to-issues.md`.
