# The editor's recovery as a bracket-repair pass — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `parse_for_editor` answers, for every refused text, the members the minimal-cost repair defines -- computed by one linear, non-recursive bracket-repair pass and the existing parser with member-local recovery only, verified against an exact reference -- and the language server keeps every member an edit did not touch, from the last version `parse` accepted.

**Architecture:** The editor-only recovery of rounds 3-10 is reverted, by new commits, to 3757a98d's parser plus the kept `parse` fixes. `parse_for_editor` then runs the parser over the lexer's tokens with the speculation switched off; if it reports no error that is `parse`'s module, otherwise a pass `R` (`parser/repair.rs`) turns the tokens into a balanced stream -- zero-width synthetic closers, surplus closers dropped, each with one diagnostic -- which the same parser reads with member-local recovery only. The language server (`ns-analyzer`) keeps each document's last accepted version, reparses only the side's members an edit touched through an `ns-syntax` region entry, and falls back to the pure entry wherever it cannot. A slow exact search of the definition lives in the tests and is the oracle.

**Tech Stack:** Rust (`ns-syntax`, `ns-analyzer`), the existing gates (`cargo xtask gates commit lean analyzer`), Lean only through the unchanged differential run.

**Spec:** `.superpowers/sdd/2026-12-15-0927-newspeaknext-syntax/task-17-recovery-design.md` (gitignored; sections 3.2, 3.3, 5(a), 5(c), 7 and 8), and the user's decisions of 2026-12-18: the target is the minimal-cost repair of 3.2 (latest edit wins a tie, closers at end of input free, composition and locality as 3.3), verified by an exact reference; the pure `parse_for_editor` is option (a); option (c) is added in the language server; the editor-only mechanisms of 876813fa..17fc4cca are reverted or replaced, d3f466de..17fc4cca dropped, round 10's work discarded (kept as `task-17-round10-wip.patch`), history not rewritten; a deletion costs 2 and an insertion 1. The plan carries the definition and R's rules below, since the report is not in the tree.

**Relation to the main plan.** This plan replaces the remainder of Task 17 of `docs/superpowers/plans/2026-12-15-0927-newspeaknext-syntax.md` (its Steps 1-3 landed as 41152339; the fix rounds' remainder is this plan). Its tasks are logged in that plan's SDD ledger, `.superpowers/sdd/2026-12-15-0927-newspeaknext-syntax/progress.md`, as "Task 17.1" to "Task 17.9", and that plan's Global Constraints bind every task here. After Task 17.9, Task 17 is complete and the main plan resumes at Task 18.

## The definition (the report's section 3.2, 3.3)

Let T be the lexer's token stream of a refused text.

- **Edits.** Insert a token of Σ = ( `)` `]` `}` `(` `[` `{` `.` `|` `>` `=` ⟨expression⟩ ), in this order, ⟨expression⟩ written `nil` (`Literal::Nil`); or delete any token. An insertion costs 1 and a deletion costs 2 (decided by the user 2026-12-18: a half-typed text lacks tokens far more often than it holds surplus ones, and with equal costs deleting the `^` of a last `n = ( ^2 )` before the free closers outbids closing a half-typed `m = ( ^1` above it), except that the closers which close the groups still open at the end of input cost 0. Σ holds no name, so no repair declares anything (rule 5 by construction).
- **A repair** is a set of edits after which `parse` accepts the text, an object literal's gap counting as accepted (`well_formed` in `crates/ns-syntax/tests/recovery.rs`).
- **The recovered structure** is the members by place -- class path, side (or `header` for a slot), kind, name -- of `parse` on the repaired text, for the repair of least cost; among those, the one whose edit positions, read from the first, are lexicographically greatest ("latest edit first"); at one position an insertion before a deletion, in Σ's order.
- **Guaranteed exactly** are the members by place, not the expressions inside a damaged member.
- **Exactness:** for every text one edit from a valid module (cost ≤ 1, and ≤ 2 on small modules) the editor's members by place equal the definition's.
- **Composition:** two damages, each in a different member with an intact member between them, give the union of the two single-damage results.
- Beyond that: decision 16, rule 5, linear work and the stack bound.

## R, the bracket-repair pass (the report's section 5(a), made precise)

`R` reads the lexer's tokens once, left to right, with an explicit stack and no recursion, and answers the tokens to parse: the lexer's, minus the closers it drops, plus zero-width synthetic closers, and one diagnostic per dropped or synthetic token.

**Groups.** `(`…`)`, `[`…`]`, `{`…`}`, and an interpolation (`StringHead` opens, `StringMiddle` closes and opens the next, `StringTail` closes). `<`…`>` is no group. An interpolation's synthetic closer is a zero-width `StringTail`.

**Output.** Emitted tokens go to `out`. A synthetic closer inserted before `out[index]` is recorded as `(index, token)` and merged when the pass ends (stable by index, then by the order recorded), its span `Span::new(end, end)` where `end` is the end of `out[index - 1]` (0 at index 0). Recording an insertion behind the cursor is what lets a head be lifted after its group was read.

**Stack entries.** `kind`, `out_index` of the opener, `role`, and for a Newspeak3 `(` a running summary of its top level. Roles: `Root` (module level; the bottom unless the pass starts in a side), `Side(Instance | Class)`, `Header`, `Body` (a method's), `Code` (any other group). A class R reads also carries its skeleton state: `Head` → `Header` open → `AwaitInstanceSide` → instance side open → `AwaitClassSide` → class side open → `Done`.

**The free-closer count.** Before the pass, one backward scan computes `closers_after[i]`, the number of closers in `tokens[i..]` that close a group opened before `i`: scanning from the end, a closer pushes, an opener pops its own closer at the top, pops down to it where it is deeper, and pops nothing where it is absent; `closers_after[i]` is the stack's size at `i`. At position `i` with `open` real groups on R's stack, `missing(i) = open - closers_after[i]` is how many of them the text never closes. Every lift below happens only when `missing` covers every group it closes; otherwise the cheaper repair edits the head's own text and the head stays a statement (`[:each | each = ( ^each ) ]` holds no member, `a_member_inside_a_block_is_none`).

**Rule 1 -- closers.** At a closer `c`:
- it matches the top: the top closes (a side or a header first passes rule 3's check);
- no open group is of its kind: `c` is surplus, dropped;
- it matches a deeper group `G`: if `G` is a side or a header and rule 3 refuses what follows, `c` is dropped; otherwise every group above `G` closes with a synthetic closer before `c`, and `c` closes `G`.

**Rule 2 -- certain member evidence.** A head is certain when no statement can hold it:
- *NewspeakNext, by tokens*: a `{` whose preceding token ends a message pattern -- an identifier other than a contextual `object`, `extends` or `with` (`r[syntax.next.unreserved-word]`'s two-token decisions), or the `>` closing a pattern's type annotation; and `class` followed by an identifier.
- *Newspeak3, bottom up*: when a `(` group `G` closes (by its own closer or a synthetic one) and its opener follows `=` after a message pattern (a return type `^<T>` allowed between), the head is certain if `G`'s top level is empty, begins with `|`, holds a `.`, holds a `^` at a statement's start (`G`'s first token or after a `.`), or holds a certain head; and a `(` opening directly after the `)` of a group whose opener followed `class Name [pattern] = [clause]` makes that class head certain.
- *The head's start* is the shortest message-pattern suffix before the `=` (Newspeak3) or the `{` (NewspeakNext) -- unary `name`, then binary `operator name [<T>]`, then keyword suffixes `(keyword name [<T>])+` each starting at a keyword -- whose preceding token can end what stands before it: an identifier, a literal, a closer, a `.`, an opener, or a `|` closing a section a leading `|` of the same group opened. An access modifier before the pattern belongs to the head only where the token before the modifier cannot end what stands before it. With no such suffix there is no evidence. (`^1 +` above `second = ( ^2 )` starts at `+`; `^x foo: a` above `bar: b = ( ^2 )` starts at `bar:`.) A class head starts at `class`, or at its access modifier under the same rule.
- *The lift.* At evidence for a head starting at `out` index `head`, let `target` be the innermost entry below it that can hold a member: a side, `Root`, or a group directly inside a `Header`. The groups above `target` close with synthetic closers at `head`, innermost first, if `missing` at the position after the head's group (or after the class head's second opener) is at least their number, plus one where `target` is a group inside a `Header`: then the header also closes at that group's opener and the group becomes the class's instance side (rule 3's header end). Closing a group whose own head was evidence makes the closers below it go before that head instead, so a run of open methods closes each before the next. A head both readings allow, `bar = ( 2 )`, is no evidence.

**Rule 3 -- the skeleton (§6) on the tree.**
- A class's header opener is the first opener of the dialect's body bracket (`(` in Newspeak3, `{` in NewspeakNext) after the class head, outside every group opened since `class`, standing directly after the class's `=` (Newspeak3) or after an identifier, a literal, a closer or a type's `>`.
- After the header's closer the instance side's opener must follow; after the instance side's closer `:` and an opener (the class side), or, for a nested class, a member head of the enclosing side, its closer or the end of input, and for the top-level class the end of input; after the class side's closer the same but the `:`. A side's or header's closer followed by anything else is surplus, dropped. The member-head test here is the side level's token test (Newspeak3 `[access] class Name`, a lazy slot's prefix, `[access] pattern =`; NewspeakNext `[access] class Name`, a lazy slot's prefix, `[access] pattern {`), decided once per position and kept.
- `:` followed by an opener, where the `:` neither directly follows an opener nor follows a block type's parameter, begins the class side of the innermost class whose instance side is open: the groups above that instance side and the instance side close before the `:` if `missing` covers them, and the opener opens the class side. Inside a block type, `<{:{:Integer} | Integer}>`, nothing happens.
- A class head or a lazy slot's prefix at a class side's member level closes the class side before it if `missing` covers it: a class side holds methods only.

**Rule 4 -- end of input.** Every open group closes, innermost first, each with a synthetic closer before the end of input, Newspeak3's bottom-up classification applying to each `(` as it closes.

**Diagnostics.** One per synthetic closer, `expected \`<closer>\` to close <the method's body | the class header | the instance side | the class side | the parenthesis | the block | the closure | the tuple | the interpolation> before <the next member | the instance side | the class side | \`<c>\` | the end of the text>`, at the span of the token the closer stands before, under the group's production rule (`Dialect::bracket_rule` of `syntax.method`, `syntax.class-header`, `syntax.instance-side`, `syntax.class-side`, `syntax.block`, `syntax.tuple`; `syntax.primary` for a parenthesis; `syntax.next.interpolation`); one per dropped closer, `unexpected \`<c>\`: it closes no open group` or `unexpected \`<c>\`: <the class header | the instance side | the class side> cannot end here`, at the closer, under the innermost open group's production rule (`syntax.compilation-unit` at `Root`).

**Work.** Each token is pushed and popped once, each pattern walked back once, each group classified once, each side-level head test decided once: linear, no recursion.

## Global Constraints

- Branch `feature/newspeaknext-syntax`; every commit is work in progress until the pull request's checks pass; nothing is pushed. New commits only on top of 17fc4cca: no reset, no rebase, no amend.
- Newspeak3 `parse` output (module or every diagnostic, spans, messages, rules, order) stays byte-identical to 3757a98d's.
- NewspeakNext `parse` trees and first diagnostics stay unchanged (equal to 3757a98d's and to 17fc4cca's); its later diagnostics are measured and judged in the task's report, never changed silently.
- Decision 16 (`docs/design/formal-model.md`): an accepted text gets exactly `parse`'s module and no error; a refused text at least one error. It holds for `parse_for_editor` and for the language server's incremental entry.
- Time linear in the source on the editor path: no speculation, no budget, no memo keyed by context, no depth-guard cut of a speculation. The parser's own `MAX_DEPTH` guard (`r[syntax.nesting-limit]`) stays.
- Stack per nesting level on the editor path at most `parse`'s and below master's editor figure (9.8 KiB debug, 8.5 KiB release); every depth-128 shape of both dialects fits a 1 MiB thread in a debug build.
- The user's 2026-12-17 shapes stay fixed: Newspeak3 `k01` (a header missing its `)`), `y19`/`y10` (a removed `(` in a method of the top-level class), `y01`/`y02` (a class side's open last method above a nested class or a lazy slot), with their NewspeakNext counterparts `h01`, `x19`, `x01`, `x02` (texts in `.superpowers/sdd/2026-12-15-0927-newspeaknext-syntax/task-17-rereview-2.md` and `crates/ns-syntax/tests/recovery.rs`).
- The "left as it is" readings of `frontend.md` follow from the definition; none is a special case in code.
- Not used: layout or indentation (option d), a second parser for the editor. The exact reference lives in the tests only.
- `dump-syntax` and the formal model's differential stay on the pure `parse_for_editor`.
- Names written out; every new test carries `// spec:` lines naming the rules it checks; inline modules are `indoc!`/`formatdoc!`; no new dependency (a test's random numbers come from a seeded SplitMix64 written in the test).
- Gates: `cargo xtask gates commit lean analyzer` for a commit touching `crates/ns-syntax` (timeout 600000 ms per call, `--only <step>` while iterating, the full groups before the commit); `cargo xtask gates commit analyzer` for a commit touching only `crates/ns-analyzer`; every command in the foreground.

## Review Focus

1. A file opened already broken by a lexer error -- an unterminated string, comment or interpolation -- answers a module with an error and the members before the error, without panicking; Task 17.5's `lexer_errors_answer_the_members_before_them`, and the lexer-error damages in Task 17.6's fuzzing.
2. A comment directly before or after a synthetic or dropped closer attaches to the member it documents and moves no other comment; Task 17.5's `comments_beside_a_repaired_closer_attach_to_their_member`.
3. A source of junk only, an empty source, `class` alone, a lone `}` or `)` at the top: a module, at least one error, no invented member; Task 17.6's `degenerate_sources_answer_a_module_and_invent_nothing`.
4. In the language server, an edit that opens a string or a comment, changing every token after it, falls back to the pure entry; Task 17.8's `an_edit_that_changes_the_lexing_of_the_rest_falls_back`.
5. Two edits in different members delivered as one full-text change widen to one region over both members and those between, every other member kept; Task 17.8's `two_edits_in_one_change_keep_every_member_outside_them`.

---

### Task 17.1: Discard round 10 and revert the editor-only recovery

**Files:**
- Restore: `crates/ns-syntax/src/parser/declaration.rs`, `expression.rs`, `mod.rs`, `types.rs`, `crates/ns-syntax/tests/recovery.rs` (`git restore`, round 10's work); delete `crates/ns-syntax/examples/`
- Modify: `crates/ns-syntax/src/parser/{mod,declaration,expression,types}.rs`; delete `crates/ns-syntax/src/parser/skeleton.rs`
- Modify: `crates/ns-syntax/tests/recovery.rs`, `docs/design/frontend.md` ("Recovery")
- Scratch, never committed: `.temp/parse-identity/` (harness, inputs, outputs), worktrees `.temp/base-3757a98d`, `.temp/base-17fc4cca`

**Interfaces:**
- Consumes: nothing.
- Produces: the parser of 3757a98d plus the kept fixes below; `Parser::keeping_dropped_failures`, `parse`, `parse_for_editor`, `parse_code_body` with their 3757a98d signatures; recovery.rs's generators unchanged (`damage_of`, `class_damage_of`, `side_level_damage_of`, `refused_code_of`, `type_arguments_left_open_of`, `types_left_open_of`, `block_types_closed_early_of`, `damaged_class_after_method_of`, `statement_before_group_of`, `well_formed`, `well_formed_modules`, `members_by_place`).

The parser source is reset to its state at 460f40c5 (which is 3757a98d plus 41152339's and 460f40c5's `parse` changes: `unended_statement`, the restored message after a return, `first_broken_place_since`, `OBJECT_LITERAL_GAP`, the NewspeakNext `inside_block_or_tuple` shortcut), and exactly these later hunks are ported on top:

| From | What | Why kept |
|---|---|---|
| f7e7b271 | `expression.rs`: an object literal without its class body ends where it stops (`syntax.next.class-body` refusal) | a `parse` fix (re-review 1, C) |
| f7e7b271 | `declaration.rs` `keep_dropped`: a dropped failure the parse up to the member met again is not kept twice (NewspeakNext) | `parse` names an object literal's gap once (re-review 1, D) |
| 876813fa | `parse_class_declaration` and its callees answer `Box<ClassDeclaration>`, built by `class_declaration` after the sides are read | stack per class level; changes no output |
| d3f466de | the class declaration's head, inheritance and header group boxed and read in `#[inline(never)]` frames of their own | stack per class level (6.7/6.2 KiB against 11.6/10.7); changes no output |

Anything else of 876813fa..17fc4cca is ported only where the identity run below shows a NewspeakNext tree or first diagnostic of `parse` differs from 17fc4cca's without it -- each such hunk named in the commit message and the report -- and never for a later diagnostic.

- [ ] **Step 1: Discard round 10**

Run: `git restore crates/ns-syntax/src/parser/declaration.rs crates/ns-syntax/src/parser/expression.rs crates/ns-syntax/src/parser/mod.rs crates/ns-syntax/src/parser/types.rs crates/ns-syntax/tests/recovery.rs && rm -r crates/ns-syntax/examples && git status --short`
Expected: an empty status. (`task-17-round10-wip.patch` stays where it is.)

- [ ] **Step 2: Build the identity harness and record the baselines**

`git worktree add --detach .temp/base-3757a98d 3757a98d` and `.temp/base-17fc4cca 17fc4cca`. Write `.temp/parse-identity/parse_identity.rs`, an example binary with two subcommands:
- `generate <out-dir>`: every `.ns` under `corpus/`, `goldens/`, `crates/ns-runtime/core-library/`, `benchmarks/`, `formal-model/fixtures/`, and for each of them of at most 300 tokens every single deletion and every insertion of `)` `]` `}` `.` at every gap, for larger ones every 17th of those; one file per text, numbered, with a list file.
- `dump <list> <out>`: one line per text: `<number> <dialect> accepted <hash>` or `<number> <dialect> refused <rule> <start>..<end> <message> | <count> <hash>`, the hash `std::hash::DefaultHasher` over the `{:?}` of the module or of every diagnostic.

Copy it into `crates/ns-syntax/examples/` of each tree for its run (`cargo run --release -p ns-syntax --example parse_identity -- …`), inputs generated once in the working tree. Record `base-3757a98d.txt` and `base-17fc4cca.txt`.
Expected: the two baselines agree on every Newspeak3 line, and on every NewspeakNext tree and first diagnostic; a disagreement is reported before going on.

- [ ] **Step 3: Reset the parser and port the kept hunks**

`git checkout 460f40c5 -- crates/ns-syntax/src/parser/`, `git rm crates/ns-syntax/src/parser/skeleton.rs`, then port the four hunks of the table by hand.

- [ ] **Step 4: Prove the identity**

Run the harness in the working tree; compare with both baselines.
Expected: every Newspeak3 line byte-identical to both; every NewspeakNext `accepted` line and every first diagnostic equal to 17fc4cca's; the NewspeakNext later diagnostics that differ counted against each baseline, and twenty of them (or all, if fewer) listed with both versions in the report for the controller's judgement. A tree or first-diagnostic difference is closed by porting the hunk that makes it (bisect `git log 460f40c5..17fc4cca -- crates/ns-syntax/src/parser`) and noted.

- [ ] **Step 5: Classify the recovery tests**

Run: `cargo nextest run -p ns-syntax --test recovery`.
Each failing test is one of:
- an editor-structure test of rounds 3-9 (`the_skeleton_decides_classes_open_brackets_and_types_by_structure`, the `damage_to_one_*_keeps_every_other_member` and `*_class_behind_an_open_bracket_or_an_unended_statement_is_kept` property tests, `nested_classes_behind_unended_statements_past_the_depth_guard_parse_in_linear_time`, `a_colon_and_brace_inside_a_block_type_begin_no_class_side`, `a_nested_class_whose_header_lost_its_closer_keeps_the_members_after_it`, `the_members_after_a_top_level_class_closed_early_are_its_own`, `a_class_side_left_open_holds_no_nested_class_and_no_lazy_slot`, `a_lost_closer_leaves_every_member_where_the_text_places_it`, and any other the run names): marked `#[ignore = "Task 17.5: the repair pass restores it"]`, its body unchanged;
- a `parse`-diagnostics test (`parse_names_the_refusal_before_the_recovery` and the like): its first-diagnostic assertions must pass; an assertion about a later diagnostic that fails is listed in the report with the measured counts, and kept ignored with `#[ignore = "Task 17.1: later diagnostic, for the controller's judgement"]` until the controller rules.

The oracle's helpers (`check_damage`, `may_move`, the `exempt`/`movable`/`joined` fields) stay for now; Task 17.5 removes them.

- [ ] **Step 6: Restore the document**

`docs/design/frontend.md`, "Recovery": the section's text at 460f40c5, its stack figures replaced by the ones measured now (Step 7), so that the document describes the tree.

- [ ] **Step 7: Measure the stack**

For each nesting kind of both dialects at depth 128 (nested classes, parentheses, blocks or closures, tuples, open methods nested in open bodies, open class headers), the smallest debug-build thread stack on which `parse` and `parse_for_editor` finish, by halving between 64 KiB and 8 MiB; per level = (size at 128 − size at 64) / 64.
Expected: every shape fits 1 MiB; per level at most 9.8 KiB debug for both entries; the figures recorded in the report and in `frontend.md`.

- [ ] **Step 8: Gates and commit**

Run: `git status --short crates/ns-syntax/examples` (expected: empty), then `cargo xtask gates commit lean analyzer` (timeout 600000).
Expected: PASS, the differential run reporting no disagreement (decision 16 holds for 3757a98d's recovery).
Commit: `revert(syntax): return the editor's recovery to 3757a98d's, keeping the parse fixes of rounds 1 and 2` -- the body names the kept hunks, the identity figures and the ignored tests.

---

### Task 17.2: The exact reference of the definition

**Files:**
- Create: `crates/ns-syntax/tests/common/mod.rs`, `crates/ns-syntax/tests/common/reference_repair.rs`
- Create: `crates/ns-syntax/tests/reference_repair.rs`
- Modify: `crates/ns-syntax/tests/recovery.rs` (`mod common;`; `members_by_place` and `well_formed` move to `common`)

**Interfaces:**
- Consumes: `ns_syntax::{lex, parse, Module, Token, TokenKind}`.
- Produces, in `common::reference_repair`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Inserted { CloseParenthesis, CloseBracket, CloseBrace, OpenParenthesis, OpenBracket, OpenBrace, Dot, Bar, ClosingAngle, Equals, Expression }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind { Insert(Inserted), Delete }
/// `gap`: the index of the token the edit stands before (an insertion) or removes (a deletion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit { pub gap: usize, pub kind: EditKind }
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemberByPlace { pub place: String, pub member: String }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reference {
    Valid,
    LexerRefuses,
    Repaired { cost: usize, edits: Vec<Edit>, members: Vec<MemberByPlace> },
    AboveBound,
}
pub fn minimal_repair(source: &str, maximum_cost: usize) -> Reference;
pub fn members_by_place(module: &Module) -> Vec<MemberByPlace>;
pub fn well_formed(source: &str) -> bool;
pub fn applied(source: &str, tokens: &[Token], edits: &[Edit]) -> String;
```

`minimal_repair` searches by cost, 0 then 1 up to `maximum_cost`, an insertion counting 1 and a deletion 2: every set of edits of that total cost, positions non-decreasing, two insertions at one gap in both orders; an insertion is written as its spelling between two spaces, a deletion as one space (`applied`); then the free suffix is appended -- the closers of the groups left open by a stack in which an opener pushes and a closer pops only its own opener at the top -- and the text is accepted when `well_formed`. Among the accepted sets of the least cost it takes the latest: compared edit by edit from the first, a greater `gap` wins, at one gap an insertion over a deletion and an earlier `Inserted` over a later one. `members` is `members_by_place` of `parse` (or, for an object literal's gap, `parse_for_editor`) on the repaired text: `place` as `"/A/B instance"`, `"/A class"`, `"/A header"`; `member` as `"method foo:bar:"`, `"class Inner"`, `"slot x"`, `"lazy l"`, in source order.

- [ ] **Step 1: Write the failing tests** (`tests/reference_repair.rs`; `// spec: syntax.method`, `// spec: syntax.class-body` and the rule each case's construct names)

```rust
#[test] fn a_valid_module_needs_no_repair()                 // "foo:" above "bar = ( 1 )": Reference::Valid
#[test] fn a_text_the_lexer_refuses_is_outside_the_definition() // unterminated string: LexerRefuses
#[test] fn an_unfinished_body_before_a_valid_expression_reads_it_as_one()
    // "first = ( x foo. bar = ( 2 )" / "baz = ( ^3 )" / ") : ()": cost 1, members first, baz
#[test] fn a_return_in_the_next_group_makes_it_a_method()   // "bar = ( ^2 )" instead: first, bar, baz
#[test] fn a_half_typed_send_starts_the_member_with_its_selector()
    // "^1 +" / "^dict at:" above "second = ( ^2 )" / ") : ()": methods first, "+" / "at:"
#[test] fn a_nested_class_missing_its_close_takes_the_members_after_it()
    // a_nested_class_missing_its_close_keeps_the_members_after_it's text: Inner holds inside, outside
#[test] fn a_header_that_lost_its_closer_ends_before_the_group_holding_a_member() // k01 and h01
#[test] fn a_class_side_holds_no_nested_class()                 // y01, y02, x01, x02
#[test] fn a_colon_and_brace_inside_a_block_type_begin_no_class_side() // the two NewspeakNext texts of that test
#[test] fn a_lost_dot_before_a_parenthesized_comparison_is_a_statement() // I-9: "(a = (1)) printString" after "x foo"
#[test] fn the_closers_at_the_end_of_input_cost_nothing()       // "class A = () ( m = ( ^1 )" : cost 0
#[test] fn of_two_repairs_of_one_cost_the_latest_wins()         // a text with two cost-1 repairs, latest's members
#[test] fn a_half_typed_method_keeps_the_last_member_before_the_free_closers()
    // "class A = () (" / "m = ( ^1" / "n = ( ^2 )" / ")" : cost 1, members m, n (a deletion costs 2)
#[test] fn a_text_beyond_the_bound_is_above_it()                // a cost-3 damage with maximum_cost 2: AboveBound
```

Each asserts the `Reference` variant, `cost`, and `members` as written lists of `MemberByPlace`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax --test reference_repair`
Expected: FAIL to compile (`common::reference_repair` missing).

- [ ] **Step 3: Implement `common::reference_repair`** and move `members_by_place` / `well_formed` there, recovery.rs calling them.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax --test reference_repair --test recovery`
Expected: PASS (recovery's ignored tests stay ignored); the whole file under 30 s in a debug build.

- [ ] **Step 5: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS.
Commit: `test(syntax): the minimal-cost repair as the editor recovery's exact reference`.

---

### Task 17.3: R's brackets and skeleton (rules 1, 3, 4)

**Files:**
- Create: `crates/ns-syntax/src/parser/repair.rs` (driver, rules 1 and 4, output and diagnostics), `crates/ns-syntax/src/parser/repair/free_closers.rs` (the count), `crates/ns-syntax/src/parser/repair/skeleton.rs` (rule 3: class states, roles, the side-level head test), `crates/ns-syntax/src/parser/repair/tests.rs`
- Modify: `crates/ns-syntax/src/parser/mod.rs` (`mod repair;`)

**Interfaces:**
- Consumes: `Token`, `TokenKind`, `Dialect`, `Diagnostic::refusal`, `Dialect::bracket_rule`.
- Produces:

```rust
pub(crate) enum RepairStart { Module, Side(SidePlace) }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidePlace { Instance, Class }          // in crate::ast, public: Task 17.7 names it
pub(crate) struct Repaired {
    pub(crate) tokens: Vec<Token>,              // ends with the input's EndOfInput
    pub(crate) diagnostics: Vec<Diagnostic>,    // in the order of the tokens they stand at
    #[cfg(test)] pub(crate) steps: usize,
}
pub(crate) fn repair(source: &str, tokens: &[Token], dialect: Dialect, start: RepairStart) -> Repaired;
```

This task builds rules 1, 3 and 4 and the free-closer count; rule 2's evidence is a hook that finds nothing yet (Task 17.4).

- [ ] **Step 1: Write the failing unit tests** (`repair/tests.rs`; helper `repaired(source) -> (String, Vec<String>)` answering the repaired tokens' spellings, a synthetic one written `⟨)⟩`, and the diagnostics' messages)

```rust
// spec: syntax.method
#[test] fn a_balanced_stream_is_answered_as_it_is()        // every well-formed module of goldens/language/syntax and formal-model/fixtures/syntax/modules: tokens equal, no diagnostic
#[test] fn a_closer_that_closes_nothing_is_dropped()        // "class A = () ( ) )": the last ")" dropped, one diagnostic "unexpected `)`: it closes no open group"
#[test] fn a_closer_of_a_deeper_group_closes_the_groups_above_it() // "m = ( [ 1 )": ⟨]⟩ before ")"
#[test] fn the_end_of_input_closes_every_open_group()       // "class A = () ( m = ( [ 1": ⟨]⟩⟨)⟩⟨)⟩, three diagnostics "... before the end of the text"
// spec: syntax.class-side
#[test] fn a_side_closer_followed_by_a_member_of_the_top_level_class_is_surplus() // y19's three texts: the early closer dropped, n and o inside the side
#[test] fn a_colon_and_opener_after_a_member_begin_the_class_side() // NewspeakNext "m { ^1" then ": { make { ^2 } }": ⟨}⟩⟨}⟩ before ":"
#[test] fn a_colon_and_brace_inside_a_block_type_begin_nothing() // "<{:{:Integer} | Integer}>": unchanged
#[test] fn a_class_head_on_a_class_side_closes_the_class_side() // y01, x01 texts: ⟨)⟩ / ⟨}⟩ before "class D"
#[test] fn an_interpolation_left_open_closes_at_the_end()   // NewspeakNext "'a\(x" … : a zero-width StringTail
#[test] fn every_repaired_stream_is_balanced()             // every single damage of the well-formed modules: repaired tokens match by a plain stack
#[test] fn each_synthetic_or_dropped_token_has_one_diagnostic() // same inputs: diagnostics == synthetic + dropped
#[test] fn a_synthetic_closer_is_zero_width_at_the_end_of_the_token_before()
#[test] fn the_pass_is_linear()                             // 100,000 open methods, 10,000 nested open groups, a keyword message of 8,000 parts: steps <= 8 * tokens
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: FAIL to compile (`repair` missing).

- [ ] **Step 3: Implement `repair`** as "R, the bracket-repair pass" states rules 1, 3 and 4, the free-closer count, the output merge and the diagnostics.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: PASS.

- [ ] **Step 5: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS (`repair` is not wired yet; nothing else changes).
Commit: `feat(syntax): a linear bracket-repair pass for the editor: groups, the class skeleton and the end of input`.

---

### Task 17.4: R's member evidence (rule 2)

**Files:**
- Create: `crates/ns-syntax/src/parser/repair/evidence.rs` (pattern walk-back, the NewspeakNext token evidence, the Newspeak3 group summary and classification, the lift)
- Modify: `crates/ns-syntax/src/parser/repair.rs`, `repair/tests.rs`

**Interfaces:**
- Consumes: `repair` (Task 17.3).
- Produces: `repair` with rule 2; for the tests, `#[cfg(test)] pub(crate) fn newspeak3_group_classes(tokens: &[Token]) -> Vec<(usize, bool)>` -- each `(` group's opener index and whether R classifies its content as no parenthesized expression's.

- [ ] **Step 1: Write the failing unit tests**

```rust
// spec: syntax.method
#[test] fn an_open_method_closes_before_the_certain_head_after_it()   // "m = ( ^1" / "n = ( ^2 )" / ") : ()": ⟨)⟩ before "n"; NewspeakNext the same with braces
#[test] fn a_run_of_open_methods_closes_each_before_the_next()        // 1,000 open methods then ") : ()": a ⟨)⟩ before every head but the first (issue 311's shape)
#[test] fn a_head_both_readings_allow_is_no_evidence()                // "first = ( x foo. bar = ( 2 )" / "baz = ( ^3 )": ⟨)⟩ before "baz" only
#[test] fn a_head_whose_groups_close_later_stays_a_statement()        // a_member_inside_a_block_is_none's text: unchanged
#[test] fn the_head_starts_at_the_shortest_pattern_after_an_end()     // "^1 +" -> before "+"; "^dict at:" -> before "at:"; "^x foo: a" + "bar: b = ( ^2 )" -> before "bar:"
#[test] fn a_header_that_lost_its_closer_ends_before_the_group_holding_a_head() // k01, h01: ⟨)⟩ / ⟨}⟩ before that group's opener
#[test] fn a_newspeak3_class_after_an_open_method_is_lifted_at_its_second_group() // "m = ( ^1" / "class B = () ( b = ( ^2 ) )"
#[test] fn a_newspeak_next_head_is_decided_by_two_tokens()            // "class X", "object {", "extends {", "with {": only "class X" and "name {" are evidence
// spec: syntax.primary
#[test] fn a_group_newspeak3_classifies_as_no_expression_is_refused_as_one()
    // every "(" group of every Newspeak3 module under corpus/, goldens/, crates/ns-runtime/core-library/, benchmarks/
    // that newspeak3_group_classes marks true: crate::parse_code_body(&format!("^{group_text}"), Dialect::Newspeak3) is Err
#[test] fn on_a_well_formed_module_every_evidence_is_a_member_and_nothing_changes()
    // every module parse accepts, both dialects: repair answers the tokens unchanged, and every head R found
    // is the start of a member in parse's module
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: FAIL (no evidence yet: the lifts are missing).

- [ ] **Step 3: Implement rule 2** as stated, the lift through the deferred insertions, and the bottom-up classification kept per open `(` (its top-level summary updated as tokens are emitted at its level).

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: PASS, the two corpus-wide tests included.

- [ ] **Step 5: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS.
Commit: `feat(syntax): the repair pass decides member heads, NewspeakNext's by tokens and Newspeak3's by its groups`.

---

### Task 17.5: The parser over R's stream, wired into `parse_for_editor`, held to the reference

**Files:**
- Modify: `crates/ns-syntax/src/parser/mod.rs` (`member_local_recovery` field, `Parser::reading_repaired_stream`), `crates/ns-syntax/src/parser/declaration.rs` (rule 1's re-look, `member_holding_error`, `speculative_member_end`, `inside_block_or_tuple`, `FreeClosers`, `member_ends` and the budget left unused under it)
- Modify: `crates/ns-syntax/src/lib.rs` (`parse_for_editor`, new `accepted_for_editor`)
- Modify: `crates/ns-syntax/tests/recovery.rs` (the ignored tests restored or replaced; `check_damage`, `may_move`, `exempt`, `movable`, `joined` deleted)
- Modify: `docs/design/frontend.md` ("Recovery" rewritten: the definition, R, the two passes, the guarantees; "Left as it is" as consequences of the definition; the 140 lines of shapes removed)

**Interfaces:**
- Consumes: `repair`, `RepairStart::Module`, `common::reference_repair::{minimal_repair, members_by_place, Reference}`.
- Produces:

```rust
impl<'a> Parser<'a> {
    /// Recovery acts inside the node an error stands in only: no statement is looked at again
    /// for a member it swallowed, no bound, no budget, and a skip stops at a member start only
    /// in a side's member loop.
    pub(crate) fn reading_repaired_stream(self) -> Parser<'a>;
}
/// The editor's answer for a source `parse` accepts -- the lexer's tokens read by the parser
/// with member-local recovery, which acts only where an error is reported -- or `None` for a
/// source with any error.
pub fn accepted_for_editor(source: &str) -> Option<EditorParse>;
pub fn parse_for_editor(source: &str) -> EditorParse; // unchanged signature
```

`parse_for_editor`: a source too long as now; `accepted_for_editor` if it answers; otherwise `repair(source, lexer tokens, dialect, RepairStart::Module)`, the parser `reading_repaired_stream` over its tokens, comments attached by the walk (`attach::attach_comments`) over those tokens; `tokens` the lexer's; `diagnostics` the lexer's, then R's and the parser's merged by start offset, R's first at one offset.

- [ ] **Step 1: Write the failing tests** (`recovery.rs`)

```rust
// spec: syntax.method, syntax.class-body, syntax.next.method, syntax.next.class-body
#[test] fn every_single_damage_of_a_small_module_recovers_as_the_minimal_repair()
    // modules of at most 40 tokens among well_formed_modules(both dialects) and the hand-written ones of
    // reference_repair.rs; every Σ insertion at every gap and every deletion; minimal_repair(text, 2);
    // for Repaired: assert_eq!(members_by_place(&parse_for_editor(text).module), members); counts printed
#[test] fn sampled_single_damages_of_every_module_recover_as_the_minimal_repair()
    // every generator of recovery.rs over well_formed_modules, every 11th damage, minimal_repair(text, 1);
    // NS_NEXT_RECOVERY_EXHAUSTIVE=1 takes every damage and maximum cost 2 for modules of at most 80 tokens
#[test] fn the_pinned_shapes_recover_as_the_minimal_repair()
    // k01, h01, y19 (three texts), x19, y10, y01, y02, x01, x02, and every text of the formerly ignored
    // structure tests: editor == reference, and for the user's 2026-12-17 shapes the members written out
#[test] fn two_damages_in_members_apart_recover_as_each_alone()
    // modules with a side of at least three members: for members i and j >= i + 2, a damage of each from the
    // generators (every 7th pair); members_by_place(both) == those of editor(i) outside member j's original
    // span, merged in source order with those of editor(j) inside it
#[test] fn comments_beside_a_repaired_closer_attach_to_their_member()
    // a /// comment above a method after an open method, and one after a dropped ")": each in its member's comments
#[test] fn lexer_errors_answer_the_members_before_them()
    // every single damage that makes the lexer refuse (an unterminated string, comment, interpolation): decision 16,
    // and every member ending before the lexer's first error kept by place
#[test] fn a_clean_source_parses_as_parse_parses_it()  // exists: kept
```

Delete the `#[ignore = "Task 17.5…"]` marks: each formerly ignored structure test either passes unchanged or is replaced by its texts in `the_pinned_shapes_recover_as_the_minimal_repair`; the oracle-based property tests are deleted with their helpers.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax --test recovery`
Expected: FAIL (the editor still runs 3757a98d's recovery).

- [ ] **Step 3: Implement** `reading_repaired_stream`, `accepted_for_editor` and the new `parse_for_editor`.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax --test recovery --test reference_repair` and `NS_NEXT_RECOVERY_EXHAUSTIVE=1 cargo nextest run --release -p ns-syntax --test recovery sampled_single_damages` (timeout 600000).
Expected: PASS; `grep -c 'ignore = "Task 17.5' crates/ns-syntax/tests/recovery.rs` prints 0; the exhaustive run's counts (texts, `AboveBound`, equal) in the report. A disagreement is fixed in R or the parser, never by an exemption; a disagreement whose cause is the definition itself goes to the controller, as does any pinned reading the deletion cost of 2 changes.

- [ ] **Step 5: Rewrite `frontend.md`, "Recovery"** to the definition, R's rules, the two passes, the guarantees (exactness, composition, decision 16, rule 5, linear work, the stack), the "left as it is" readings as consequences, and the tests that hold each.

- [ ] **Step 6: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS, the grammar's differential run reporting no disagreement with decision 16.
Commit: `feat(syntax): the editor parses the repaired stream with member-local recovery only`.

---

### Task 17.6: The general guarantees

**Files:**
- Modify: `crates/ns-syntax/tests/recovery.rs`, `crates/ns-syntax/src/parser/repair/tests.rs`, `docs/design/frontend.md` ("Recovery": the measured figures)

**Interfaces:**
- Consumes: `parse_for_editor`, `repair`, `Parser::reading_repaired_stream`, the parser's `#[cfg(test)] steps`.
- Produces: `const EDITOR_STEPS_PER_TOKEN: usize` in `repair/tests.rs`, the measured maximum over the inputs below rounded up to a power of two, its doc comment stating the measurement.

- [ ] **Step 1: Write the tests**

```rust
// recovery.rs
// spec: syntax.method, syntax.next.method
#[test] fn multi_damage_fuzzing_keeps_decision_16_and_declares_nothing()
    // seed from NS_NEXT_RECOVERY_SEED or the clock, printed; 2,000 texts per dialect, 2 to 5 damages each from
    // the generators, lexer-error damages among them; for each: no panic; accepted => module == parse's and no
    // error; refused => at least one error; every member's name span holds its name's spelling as a token of the
    // text; no diagnostic says "the start of the next member" (issue 314)
// spec: syntax.nesting-limit
#[test] fn every_depth_128_shape_recovers_on_a_one_mebibyte_stack()
    // Task 17.1 Step 7's shapes, closed and with every closer removed, both dialects, on a 1 MiB thread
#[test] fn more_than_128_consecutive_unclosed_methods_keep_every_method()
    // 1,000 open methods then the side's closer, both dialects: 1,000 methods, one diagnostic each (issue 311)
#[test] fn a_keyword_message_of_eight_thousand_parts_keeps_the_members_after_it() // issue 312's shape
#[test] fn degenerate_sources_answer_a_module_and_invent_nothing()
    // "", "class", "}", ")", "( ( (", ") ) )", 10,000 random tokens: a module, an error where refused, no member
#[test] fn the_editor_parse_is_linear_on_long_damaged_inputs()
    // runs of open methods, open nested groups and open classes at n and 4n, n giving at least 20 ms in debug:
    // time(4n) < 8 * time(n)

// repair/tests.rs
#[test] fn editor_work_per_token_stays_below_the_bound()
    // every single deletion of a closer in every module under goldens/ and corpus/, and the adversarial shapes
    // above: (repaired.steps + parser.steps) / tokens <= EDITOR_STEPS_PER_TOKEN
```

- [ ] **Step 2: Run them**

Run: `cargo nextest run -p ns-syntax --test recovery` and `cargo nextest run -p ns-syntax repair::tests`.
Expected: PASS; a failure is a defect of Task 17.3-17.5's code, fixed here.

- [ ] **Step 3: Measure** each shape's stack per level for `parse` and `parse_for_editor` (Task 17.1 Step 7's method).
Expected: the editor's at most `parse`'s, below 9.8 KiB debug and 8.5 KiB release; the figures written into `frontend.md`.

- [ ] **Step 4: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS.
Commit: `test(syntax): the editor's recovery fuzzed, bounded in steps and stack, linear`.

---

### Task 17.7: The region entry for the language server

**Files:**
- Modify: `crates/ns-syntax/src/lib.rs` (`parse_members_for_editor`, `attach_comments_for_editor`), `crates/ns-syntax/src/positions.rs` (`shift_offsets_from`, `clear_comments`)
- Test: `crates/ns-syntax/tests/regions.rs`

**Interfaces:**
- Consumes: `repair` with `RepairStart::Side`, `Parser::reading_repaired_stream`, the parser's side member loops (`parse_side_body`, `parse_class_side_body`).
- Produces:

```rust
pub struct MembersParse { pub members: Vec<ast::Member>, pub diagnostics: Vec<Diagnostic> }
/// The members `region` of `source` holds, read as members of a side of `place` in `dialect`
/// with the editor's recovery; `tokens` are the lexer's tokens of the whole `source`; spans are
/// offsets into `source`.
pub fn parse_members_for_editor(source: &str, tokens: &[Token], dialect: ast::Dialect, region: Span, place: ast::SidePlace) -> MembersParse;
/// Attaches every comment of `comments` to the node it belongs to, as `parse_for_editor` does
/// for a source with errors.
pub fn attach_comments_for_editor(module: &mut Module, tokens: &[Token], comments: &[Comment], source: &str);
impl Module {
    /// Every offset at or after `from` moves by `delta`.
    pub fn shift_offsets_from(&mut self, from: u32, delta: i64);
    /// Every attached comment removed, so that `attach_comments_for_editor` attaches afresh.
    pub fn clear_comments(&mut self);
}
```

- [ ] **Step 1: Write the failing tests** (`tests/regions.rs`; `// spec: syntax.class-body`, `syntax.next.class-body`)

```rust
#[test] fn a_region_of_whole_members_reads_as_parse_reads_them()
    // every side of every well-formed module: the region from the first member's start to the last's end
    // answers members equal to parse's (spans included) and no diagnostic
#[test] fn a_region_with_a_damaged_member_reports_an_error_inside_it()
    // single damages inside one member: at least one error, every diagnostic inside the region
#[test] fn a_class_side_region_reads_class_side_members()
#[test] fn shifting_by_zero_changes_nothing_and_by_delta_moves_every_span_after()
    // a module shifted from an offset: spans before unchanged, spans at or after moved; shifting back restores it
#[test] fn clearing_and_attaching_the_comments_again_gives_parse_for_editor_s_attachment()
#[test] fn no_condition_of_a_tree_spans_two_members()
    // every diagnostic parse reports as a condition (is_condition) over the refusal fixtures lies inside one member
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax --test regions`
Expected: FAIL to compile.

- [ ] **Step 3: Implement** the four functions; the region's tokens with an `EndOfInput` at `region.end`, R started at `RepairStart::Side(place)`, the parser's side member loop read to that end.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax --test regions`
Expected: PASS.

- [ ] **Step 5: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS.
Commit: `feat(syntax): read a region of a side's members for the editor, shift a module's offsets and attach its comments afresh`.

---

### Task 17.8: The language server's incremental entry

**Files:**
- Create: `crates/ns-analyzer/src/incremental.rs`
- Modify: `crates/ns-analyzer/src/lib.rs` (`pub mod incremental;`), `crates/ns-analyzer/src/analysis.rs` (`analyze_with_history`), `crates/ns-analyzer/src/server.rs` (`Document` keeps `last_accepted`; `DidChange` carries it over; `DidOpen` and `document_on_disk` start without)
- Test: `crates/ns-analyzer/tests/incremental.rs`, `crates/ns-analyzer/tests/protocol.rs`
- Modify: `docs/design/editor-support.md` ("The editor tooling", a section "Incremental recovery")

**Interfaces:**
- Consumes: `ns_syntax::{accepted_for_editor, parse_for_editor, parse_members_for_editor, attach_comments_for_editor, Module::shift_offsets_from, Module::clear_comments, lexer::Lexer, lexer::dialect_of}`.
- Produces:

```rust
/// The last version of a document `parse` accepted.
#[derive(Clone)]
pub struct AcceptedVersion { pub text: String, pub tokens: Vec<ns_syntax::Token>, pub module: ns_syntax::Module }
/// The editor's parse of `text`, from the last accepted version where one is given and the edit
/// allows, and the version to keep for the next change.
pub fn parse_with_history(previous: Option<&AcceptedVersion>, text: &str) -> (ns_syntax::EditorParse, Option<AcceptedVersion>);
// analysis.rs
pub fn analyze_with_history(text: &str, path: Option<&Path>, previous: Option<&AcceptedVersion>) -> (Analysis, Option<AcceptedVersion>);
```

`parse_with_history`: `accepted_for_editor(text)` answers → that parse, and a new `AcceptedVersion`. Otherwise, with `previous` of the same dialect: the changed token ranges by Myers' diff over (kind, spelling), its edit distance capped at 64, past which the one range between the common prefix and suffix stands in (ruled 2026-12-18: several edits keep the members between them); each widened in the old module to the innermost side whose interior holds it without touching a delimiter, then to the members of that side it overlaps, or the gap between two members, from the end of the member before (or the side's opener) to the start of the member after (or the side's closer); the region's tokens balanced in the old and the new text (a plain stack, interpolations counted); `parse_members_for_editor` over the new region reporting at least one error. Then: the old module cloned, `clear_comments`, `shift_offsets_from(old region end, delta)`, the region's members spliced into that side, `attach_comments_for_editor` over the new text, `tokens` and `comments` the new text's lexer's, `diagnostics` the new lexer's then the region's; `previous` kept. In every other case -- no previous version, another dialect, a change touching a module header, a class header or a side's delimiter, an unbalanced region, a region parse without an error -- `parse_for_editor(text)`, `previous` kept.

- [ ] **Step 1: Write the failing tests** (`tests/incremental.rs`; `// spec: syntax.class-body`, `syntax.next.class-body`)

```rust
#[test] fn an_accepted_text_answers_parse_s_module_and_becomes_the_version_kept()
#[test] fn edit_scripts_keep_every_member_the_edit_does_not_touch()
    // over every well-formed module of goldens/language/syntax and formal-model/fixtures/syntax/modules, both dialects:
    // (a) each single deletion and Σ insertion inside a member (every 5th); (b) a member removed, then typed back
    // character by character; (c) a member deleted character by character from its end; the history carried step by
    // step. At each step: accepted => module == parse(text) and no error; refused => at least one error, and every
    // member of the kept version not overlapping the changed tokens is in the answer at its place, equal to the old
    // member shifted (Module::shift_offsets_from on a clone) and with span.text(new) == old span.text(old)
#[test] fn without_history_the_answer_is_the_pure_entry_s()
    // for every refused text of the scripts: parse_with_history(None, text).0.module == parse_for_editor(text).module
#[test] fn a_class_typed_between_members_keeps_the_members_after_it_in_their_class()
    // "class Foo = (" typed between two methods of a valid module: the methods after it stay the outer class's
    // (the pure entry gives them to Foo)
#[test] fn a_change_to_a_header_or_a_delimiter_falls_back()
#[test] fn an_edit_that_changes_the_lexing_of_the_rest_falls_back()   // an opened string, an opened comment
#[test] fn two_edits_in_one_change_keep_every_member_outside_them()
#[test] fn a_change_of_language_id_falls_back()
```

and in `tests/protocol.rs`: `a_document_changed_while_typed_keeps_its_members_from_the_last_valid_version` -- open a valid module, change it to the half-typed class of the test above, `textDocument/documentSymbol` shows the methods after it in the outer class.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-analyzer --test incremental --test protocol`
Expected: FAIL to compile.

- [ ] **Step 3: Implement** `incremental.rs`, `analyze_with_history` (`analyze_at` calls it with `None`), and the server's `Document::last_accepted`.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-analyzer`
Expected: PASS.

- [ ] **Step 5: Document it** in `editor-support.md`: what is kept, the safe region, every fallback, why two answers for one text can differ (with and without history) and that `dump-syntax` and the differential use the pure entry.

- [ ] **Step 6: Gates and commit**

Run: `cargo xtask gates commit analyzer`. Expected: PASS.
Commit: `feat(analyzer): recover a document from its last accepted version, reparsing only the members an edit touched`.

---

### Task 17.9: The documents and the issues

**Files:**
- Modify: `CLAUDE.md` (the `ns-syntax` paragraph: "its recovery bounded by a work budget" becomes the repair pass and member-local recovery, `frontend.md`, "Recovery"; the analyzer paragraph: the incremental entry; the pointer "(`frontend.md`, "Recovery", rule 7)" to the section's present name for the chain rule)
- Modify: `docs/design/README.md` (the frontend row and the diagram where they name the recovery)
- Modify: `docs/issues/0311-…`, `0312-…`, `0314-…` (closed or narrowed, below), `docs/issues/README.md` (`cargo xtask issues`)
- Check: `docs/spec/` -- no rule of the book states the editor's recovery or its messages (`r[vm.compiler.only-error-free-source]` stays true); if a rule's text names one, it changes with it

- [ ] **Step 1: Check each issue against the tree.** For 311 (more than 128 open methods), 312 (the budget is the whole parse's), 314 (one token described two ways): the editor no longer has the behaviour (Task 17.6's tests); `parse` keeps master's rule-1 speculation for its later diagnostics. Each issue is closed -- `status: closed`, when and by what, `### Resolution` describing the repair pass and the test that pins it, `### Rationale` the minimal-cost definition and why the pass needs no budget -- or, where `parse`'s later diagnostics still show it, narrowed to `parse` (ruled 2026-12-18: an issue closes only when no entry shows its behaviour), its body saying that the editor no longer shows it and why. 313 and 348 stay open, unchanged. Issue 421 records no recovery decision and is not changed: Task 26 names Task 17's commits in its resolution.

- [ ] **Step 2: Update the documents** listed above; `frontend.md` and `editor-support.md` were updated by Tasks 17.5, 17.6 and 17.8 and are re-read here for consistency with each other and with `formal-model.md` (decision 16, the differential's `editor` field).

- [ ] **Step 3: Verify**

Run: `cargo xtask issues`, `cargo xtask issues --check`, `cargo xtask spec`, then `cargo xtask gates commit` (timeout 600000).
Expected: PASS.

- [ ] **Step 4: Commit**

Commit: `docs: the editor's recovery as a repair pass and an incremental entry; issues 311, 312 and 314`.

After this commit Task 17 is complete; the ledger records "Task 17: complete" and the main plan resumes at Task 18.
