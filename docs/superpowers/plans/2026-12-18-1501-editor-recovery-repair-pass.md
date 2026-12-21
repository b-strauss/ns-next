# The editor's recovery as a bracket-repair pass — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `parse_for_editor` answers every refused text with a module that keeps decision 16, declares nothing the text does not, keeps every member outside a single damage's reach in its place and recovers the pinned shapes, in linear time and within `parse`'s stack. It gets there with a linear pass `R`, which places the class skeleton and the members, and with the existing parser, which repairs locally where it refuses, inside R's placements. The minimal-cost repair stays as a measuring instrument. The language server keeps every member an edit did not touch, from the last version `parse` accepted.

**Architecture:** The editor-only recovery of rounds 3-10 is reverted (17.1). `parse_for_editor` answers `parse`'s module where the parser, speculation off, reports no error. Otherwise:
- `R` (`parser/repair.rs`) reads the tokens once. It decides only what it can know: the class skeleton (header, sides, where a class side begins, the end of input), each method body's end, and member evidence. It writes and drops only the tokens those decisions need, and it answers *placements*: where each header, side, body and member begins and ends.
- The same parser reads R's tokens in the editor's mode. Each placed group and member is read with its end standing as the end of input. Where a production expects its closer and meets something else, the parser inserts that closer as a zero-width token or skips a closer it cannot take. So the grammar repairs where it lives, and no repair crosses into another member.

The language server keeps each document's last accepted version and reparses only the side's members an edit touched (17.7, 17.8).

**Tech Stack:** Rust (`ns-syntax`, `ns-analyzer`), the existing gates (`cargo xtask gates commit lean analyzer`), Lean only through the unchanged differential run.

**Spec:** `.superpowers/sdd/2026-12-15-0927-newspeaknext-syntax/task-17-recovery-design.md` (gitignored; sections 3.2, 3.3, 5(a), 5(c), 7 and 8), and the user's decisions:
- **2026-12-18, first set:** the target was the minimal-cost repair of 3.2 (latest edit wins a tie, closers at end of input free), verified by an exact reference. The pure `parse_for_editor` is option (a), and option (c) is added in the language server. The editor-only mechanisms of 876813fa..17fc4cca are reverted or replaced, d3f466de..17fc4cca dropped, and round 10's work discarded (kept as `task-17-round10-wip.patch`), with history not rewritten. A deletion costs 2 and an insertion 1.
- **2026-12-18, contract A ("as practice"), superseding the exact target.** The reason is the measurement of Task 17.3's second fix round (`.superpowers/sdd/2026-12-18-1501-editor-recovery-repair-pass/task-17.3-report.md`, "Fix round 2", "Fix round 2: measurement"):
  - A pass that sees only brackets cannot meet the definition. On 2,000 generated programs, 2,271 of 82,161 decided damages disagree, and 2,215 of those move members; in every one of the 2,215, R's output is no repair at all.
  - About three quarters of the causes lie in class heads (superclass clauses, mixin applications, type parameters), and matching the definition everywhere means writing the grammar's end and follow conditions a third time.
  - The parser alone refuses too late in the main Newspeak3 case (`m = ( ^1` above `n = ( ^2 )` is refused at the `^` inside `( ^2 )`); only R's member evidence gets it right.

  So R is narrowed to the skeleton and the member evidence (including the five families of body- and side-end evidence ruled 2026-12-19, Task 17.5 review; see "R, the bracket-repair pass, narrowed"), and everything else is repaired by the parser where it refuses, inside R's member boundaries: linear, with no speculation, no budget and no memo. The promises below are tests, and they are the only things that count as defects. The reference (17.2) stays as a measuring instrument, not a gate. Option (c), 17.9, the `parse` identity, the definition and the deletion cost of 2 are unchanged.

The plan carries the definition, R's rules, the parser's local repair and the promises below, since the report is not in the tree.

**Relation to the main plan.** This plan replaces the remainder of Task 17 of `docs/superpowers/plans/2026-12-15-0927-newspeaknext-syntax.md` (its Steps 1-3 landed as 41152339; the fix rounds' remainder is this plan). Its tasks are logged in that plan's SDD ledger, `.superpowers/sdd/2026-12-15-0927-newspeaknext-syntax/progress.md`, as "Task 17.1" to "Task 17.9", and that plan's Global Constraints bind every task here. After Task 17.9, Task 17 is complete and the main plan resumes at Task 18.

## The definition (the report's section 3.2, 3.3) — the measuring instrument's meaning

Since contract A, the definition says what the measuring run (Tasks 17.3 and 17.5) counts agreement with. Its "exactness" and "composition" are measured, never promised.

Let T be the lexer's token stream of a refused text.

- **Edits.** Insert a token of Σ = ( `)` `]` `}` `(` `[` `{` `.` `|` `>` `=` ⟨expression⟩ ), in this order, ⟨expression⟩ written `nil` (`Literal::Nil`); or delete any token. An insertion costs 1 and a deletion costs 2 (decided by the user 2026-12-18: a half-typed text lacks tokens far more often than it holds surplus ones, and with equal costs deleting the `^` of a last `n = ( ^2 )` before the free closers outbids closing a half-typed `m = ( ^1` above it), except that the closers which close the groups still open at the end of input cost 0. Σ holds no name, so no repair declares anything (rule 5 by construction).
- **A repair** is a set of edits after which `parse` accepts the text, an object literal's gap counting as accepted (`well_formed` in `crates/ns-syntax/tests/common/reference_repair.rs`).
- **The recovered structure** is the members by place -- class path, side (or `header` for a slot), kind, name -- of `parse` on the repaired text, for the repair of least cost; among those, the one whose edit positions, read from the first, are lexicographically greatest ("latest edit first"); at one position an insertion before a deletion, in Σ's order.
- **Measured:** the members by place and the edits, on single damages.

## R, the bracket-repair pass, narrowed (the report's section 5(a), made precise)

`R` reads the lexer's tokens once, left to right, with an explicit stack and no recursion. It answers the tokens to parse (the lexer's, minus the closers it drops and the surplus openers in code it drops, plus zero-width synthetic tokens: closers, a body opener and a type's `>`), one diagnostic per dropped or synthetic token, and the placements.

**What R decides, and nothing else.**
- The skeleton: a class's header, instance side and class side, which closer may end a header or a side (rule 3), where a class side begins, and the end of input (rule 4).
- Each method body's end, which is its member's boundary.
- Member evidence (rule 2).

R pairs every bracket so that it can find those groups. It writes no closer for a code group, and it drops no closer on a code group's account, except where one of its own decisions closes the groups above a skeleton group (a lift, a header's end, a class side's `:`, a class head on a class side, the end of input), or where one of the five families below does. The five families decide where a body, a side or a group ends. Every other repair inside a member is the parser's.

Ruled 2026-12-19, Task 17.5 review: deciding which opener has no partner, or which closer a body or side lacks, decides the skeleton, since R places a side's end from the bracket stack before the parser reads, and the parser would come too late. So five families of R's rules are skeleton evidence:

- surplus openers in code;
- the groups closed inside a type at its `>`;
- the synthetic type `>`;
- the synthetic body opener;
- the interpolation the text never ends, closed at a closer of a group around it (`close`'s `Before::EnclosingCloser`), which decides from the stack where that group ends.

Each family is a local token test that fires only where the bracket stack shows damage. It decides only where a body, a side or a group ends. It uses no follow condition of the grammar beyond the token pair it reads, and it reads no class head.

**Groups.** `(`…`)`, `[`…`]`, `{`…`}`, and an interpolation (`StringHead` opens, `StringMiddle` closes and opens the next, `StringTail` closes). `<`…`>` is no group. An interpolation's synthetic closer is a zero-width `StringTail`. Type annotations are tracked so that a diagnostic can name a group inside one ("the block type", "the tuple type"), and so that R closes a group left open inside a type at the type's `>` and writes a lost `>`, two of the five families above.

**Output.** Emitted tokens go to `out`. A synthetic closer inserted before `out[index]` is recorded as `(index, token)` and merged when the pass ends (stable by index, then by the order recorded). Its span is `Span::new(end, end)`, where `end` is the end of `out[index - 1]` (0 at index 0). Recording an insertion behind the cursor is what lets a head be lifted after its group was read. Placements are recorded by `out` index too, and translated to indices of the merged tokens in `finish`.

**Stack entries.** Each entry holds its `kind`, the `out_index` of its opener, and its `role`, plus, for a Newspeak3 `(`, a running summary of its top level. The roles:
- `Root`: module level, the bottom unless the pass starts in a side;
- `Side(Instance | Class)`;
- `Header`;
- `Body`: a method's;
- `Code`: any other group.

A class R reads also carries its skeleton state: `Head` → `Header` open → `AwaitInstanceSide` → instance side open → `AwaitClassSide` → class side open → `Done`.

**The free-closer count.** Before the pass, one backward scan computes `closers_after[i]`, the number of closers in `tokens[i..]` that close a group opened before `i`. Scanning from the end, a closer pushes; an opener pops its own closer at the top, pops down to it where it is deeper, and pops nothing where it is absent. `closers_after[i]` is the stack's size at `i`. At position `i`, with `open` real groups on R's stack, `missing(i) = open - closers_after[i]` is how many of them the text never closes. Every lift below happens only when `missing` covers every group it closes; otherwise the head stays a statement (`[:each | each = ( ^each ) ]` holds no member).

**Rule 1 -- closers.** At a closer `c`, let `G` be the innermost open group of its kind above the innermost open interpolation.
- No `G`: where the top is a `Root`, a side or a header, `c` is surplus and dropped ("it closes no open group"). Inside a member (the top a `Body` or a `Code` group), `c` is emitted unchanged, and the parser skips it.
- `G` is a header, a side or a body, and the text after `c` closes every group open at it (`surplus`): `c` is dropped as the surplus one in two cases. One is where `G` is not the top. The other is where `G` cannot end yet (`complete`: a side whose class lacks its header or instance side; a body after `^`, an operator, a keyword, `:`, `::=`, `=`, `<` or `<-:`) or what follows cannot follow it (`follows_end`, rule 3 for headers and sides; for a body, a member head, the side's closer, `:` with an opener, or the end of input). The closers right after `c` are read past (`next_non_closer`): of two closers, the later is the surplus.
- Otherwise `c` closes `G`. The groups above `G` are code groups; they are popped without a closer, and the parser repairs them.

*Removed from the committed rule 1:*
- the `surplus`/`may_end` gate for a closer whose group is a `Code` group, with `complete`'s and `follows_end`'s `Code` arms;
- the synthetic closers written before a real closer for the code groups above its group;
- the drop of a closer that closes nothing inside a member;
- closing every group open inside a type at its last `>`. What stays (family 2 of the 2026-12-19 ruling below) is narrower: `type_closes` closes the groups a type left open at its last `>` only where the head's end follows it (the body opener, or Newspeak3's `=`).

**Rule 2 -- certain member evidence.** A head is certain when no statement can hold it:
- *NewspeakNext, by tokens*: `[accessModifier] method`, a message pattern, an optional return type, an optional where clause and `{` (`r[syntax.next.method]`, the main plan's Task 17b), and `class` followed by an identifier. `name {` without the word is no evidence, nor is `method foo` before no `{`, a statement sending `foo` to a variable `method`.
- *Newspeak3, bottom up*: when a `(` group `G` closes (by its own closer or a synthetic one) and its opener follows `=` after a message pattern (a return type `^<T>` allowed between), the head is certain if `G`'s top level is empty, begins with `|`, holds a `.`, holds a `^` at a statement's start (`G`'s first token or after a `.`), or holds a certain head. Also, a `(` opening directly after the `)` of a group whose opener followed `class Name [pattern] = [clause]` makes that class head certain.
- *The head's start*, NewspeakNext's, is its `method`, or the access modifier directly before it, with no walk back. Newspeak3's is the shortest message-pattern suffix before the `=` whose preceding token can end what stands before it: an identifier, a literal, a closer, a `.`, an opener, or a `|` closing a section that a leading `|` of the same group opened. The suffixes are tried in this order: unary `name`, then binary `operator name [<T>]`, then keyword suffixes `(keyword name [<T>])+`, each starting at a keyword.
  - An access modifier before the pattern belongs to the head only where the token before the modifier cannot end what stands before it.
  - With no such suffix there is no evidence.
  - `^1 +` above `second = ( ^2 )` starts at `+`; `^x foo: a` above `bar: b = ( ^2 )` starts at `bar:`.
  - A class head starts at `class`, or at its access modifier under the same rule.
- *The lift.* At evidence for a head starting at `out` index `head`, let `target` be the innermost entry below it that can hold a member: a side, `Root`, or a group directly inside a `Header`.
  - The groups above `target` close with synthetic closers at `head`, innermost first, if `missing` at the position after the head's group (or after the class head's second opener) is at least their number, plus one where `target` is a group inside a `Header`. In that case the header also closes at that group's opener, and the group becomes the class's instance side (rule 3's header end).
  - Closing a group whose own head was evidence makes the closers below it go before that head instead, so a run of open methods closes each before the next.
  - The lifted head starts a placed member.
  - A head both readings allow, `bar = ( 2 )`, is no evidence.

**Rule 3 -- the skeleton (§6) on the tree.**
- *The header's opener.* A class's header opener is the first opener of the dialect's body bracket (`(` in Newspeak3, `{` in NewspeakNext) after the class head that lies outside every group opened since `class`. It stands directly after the class's `=` (Newspeak3), or after an identifier, a literal, a closer or a type's `>`. In Newspeak3, after a second `=` since the head that follows the clause's operand, the `(` is the header where the text never closes it, or where its partner closer is followed by the instance side's opener and that second group's partner closer is not followed by another opener of a body; the bullet "Three groups after a factory reading's `=`" below gives the reason.
- *The class head's parts.* The side level's token test reads a class head's type parameters, factory pattern, return type and where clause, and where its superclass clause begins (after Newspeak3's class `=`, read with the factory where both of §6's readings begin, or after NewspeakNext's `extends`); no header opens inside the pattern or the where clause. The second-`=` rule above applies to the `=` this reading takes as the class's; a later `=` is the clause's operator. In a clause and its mixin clauses a `>` is an operator, but where it closes a pattern literal `<_>` (a `<` where an operand is expected, never after `<-:`, opens one; Newspeak3's leading `>`s of a binary selector close them, the operand ending only after a token of `>`s alone), and a Newspeak3 `<` or `>` in the run of special tokens touching a `||` is part of that operator, `||<`.
- *Three groups after a factory reading's `=`.* In Newspeak3's `class A = p = ( … ) ( … ) ( … )`, read both of §6's ways, the factory reading ends at its second group, its instance side, and nothing may follow that but a class side's `:` -- not at the top, not in a side, where no member begins with `(` -- and the PEG does not go back into a declaration its first alternative derived. So a text `parse` accepts with three groups in a row reads the clause `p = ( … )`, and the second group is the header; one whose factory reading derives is refused. R takes the first group as the header only where its partner closer is followed by the body opener and that group's partner closer is not followed by another, otherwise the next group: two partner lookups, constant time.
- *What may follow each closer.*
  - After the header's closer, the instance side's opener.
  - After the instance side's closer, `:` and an opener (the class side), or the end of input. For a nested class, also a member head of the enclosing side or that side's closer.
  - After the class side's closer, the same but the `:`.
  - A side's or header's closer followed by anything else is surplus and dropped.
  - The member-head test here is the side level's token test (Newspeak3 `[access] class Name`, a lazy slot's prefix, `[access] pattern =`; NewspeakNext `[access] class Name`, a lazy slot's prefix, `[access] method pattern {`), decided once per position and kept.
- *Where a class side begins.* `:` followed by an opener begins the class side of the innermost class whose instance side is open, provided the `:` neither follows an opener other than a side's nor stands in a block type's parameters. The groups above that instance side and the instance side itself close before the `:` if `missing` covers them, and the opener opens the class side. Inside a block type, `<{:{:Integer} | Integer}>`, nothing happens.
- *Class sides hold methods only.* A class head or a lazy slot's prefix at a class side's member level closes the class side before it, if `missing` covers it.

**Rule 4 -- end of input.** Every open group closes, innermost first, each with a synthetic closer before the end of input. Newspeak3's bottom-up classification applies to each `(` as it closes.

**Placements.** R records:
- every header, instance side, class side and method body it opens, from its opener to its closer, real or synthetic;
- every member at a side's level, from its first token to the token that ends its reach: the next member's first token at that level, or the side's closer.

A member's first token is where the side-level head test holds, or where a lift places a head. Tokens at a side's level that start no member lie in the reach of the member before them; before a side's first member they lie in no reach. Members inside an object literal are not placed: the literal is code, and the parser reads it inside its member.

**Diagnostics.**
- One per synthetic closer: `expected \`<closer>\` to close <the method's body | the class header | the instance side | the class side | the parenthesis | the block | the closure | the tuple | the block type | the tuple type | the interpolation> before <the next member | the instance side | the class side | \`<c>\` | the end of the text>`. It stands at the span of the token the closer stands before, under the group's production rule: `Dialect::bracket_rule` of `syntax.method`, `syntax.class-header`, `syntax.instance-side`, `syntax.class-side`, `syntax.block` or `syntax.tuple`; `syntax.primary` for a parenthesis; `syntax.type` or `syntax.next.type` for a group in a type; `syntax.next.interpolation`.
- One per dropped closer: `unexpected \`<c>\`: it closes no open group`, or `unexpected \`<c>\`: <the class header | the instance side | the class side | the method's body> cannot end here`. It stands at the closer: a closer that closes no open group under the innermost open group's production rule (`syntax.compilation-unit` at `Root`), and one that would end a skeleton group too early under that skeleton group's rule, the group its message names.

**Work.** Each token is pushed and popped once, each pattern walked back once, each group classified once, and each side-level head test decided once: linear, no recursion.

## The parser's local repair (`Parser::reading_repaired_stream`)

The editor's mode of the one parser, over R's tokens and placements. `parse` and `parse_code_body` never set it, so their output is unchanged.

- **Bounds.**
  - Where the parser takes a placed header's, side's or body's opener as that group, it reads the group's content with the group's closer standing as the end of input. The bound is lifted before the group takes its closer.
  - Where a side's member loop stands at a placed member's first token, it reads the member with the token that ends the member's reach standing as the end of input. What the member's parse leaves before that token is skipped, with one diagnostic.
  - A token at a side's level that starts no placed member is skipped, with one diagnostic, up to the next placed member or the side's bound.
  - The bound is the `parse_statement` mechanism: the token's kind is replaced by `EndOfInput` for the one call, and `bump` never passes it. Its current index is computed when it is pushed: the cursor, plus the placement's `end - start`, less one for a group, whose content begins after the opener. It is then carried along by the net count of tokens the splits have inserted since. A bound at a token that an enclosing bound already holds replaces nothing and restores nothing.
  - `found` describes a bound by the kind of the token it stands for, so one token is never described two ways (issue 314).
- **Closers.** The parser keeps a stack of the closers its open groups expect (`open_closers`), maintained only in this mode. A production that expects its closer `c` and meets token `t` does one of the following:
  - `t` is `c`: it takes `t`.
  - `t` is a bound, the end of input, or a closer that an enclosing open group inside the innermost bound expects: it inserts a zero-width `c` at the end of the token before (`Parser::split_current`, so `restore` undoes it), with one diagnostic (the production's own refusal message and rule), and takes it.
  - `t` is a closer no open group expects: it skips `t`, with one diagnostic `unexpected \`<t>\`: it closes no open group` under the production's rule, records it in `skipped_closers`, and looks again.
  - `t` is any other token: it gives the production's own refusal and skip (master's rules 2 to 4, "Recovery" in `frontend.md`), then looks again.

  A code body's statements end at its own closer, at a bound, or at a closer an enclosing group expects. A closer no group expects is skipped by the statements' loop (rule 2's stray closer).
- **Off in this mode:**
  - rule 1's statement re-look: `member_holding_error`, `speculative_member_end`, `inside_block_or_tuple`, `member_ends` and the parser's `FreeClosers` are never reached, and `recovery_work_left` is never consulted;
  - a skip stopping at a member start other than a placed member's first token, in a side's member loop.

  A `Checkpoint` restores `open_closers` as it was. The stack is never deeper than the depth guard lets the groups nest, so saving it whole is a bounded copy.

## The promises (contract A)

Each is a test. Only a breach of one is a defect, and a disagreement with the reference is a defect only where it breaks one.

1. **Decision 16** (`docs/design/formal-model.md`): an accepted text gets `parse`'s module and no error; a refused text gets at least one error.
2. **No invented declarations:** every declaration of the editor's module (class, method, each selector part, slot, lazy slot, parameter, temporary, block parameter) has a name whose span in the text spells it.
3. **A single damage keeps every member outside its reach in its place.** The damage is defined first, then its damaged member and its reach.

   **The damage.** Let `M` be a module `parse` accepts, and `D` a text one edit from `M`: a token of `M` deleted, or a token of Σ inserted at a gap of `M`. Each member of `M` (a method, a lazy slot, or a nested class, at any depth, on either side) has a span from its first token (an access modifier included) to its last.

   **The damaged member:**
   - the innermost member whose span holds the deleted token, or holds tokens on both sides of the insertion's gap;
   - otherwise, for a gap between two members of a side, before its first member or after its last: the class whose side it is, where that class is a member, and no member where it is the top-level class;
   - otherwise no member. The damage then hits the top-level class's skeleton: its head, superclass clause or mixin applications, its header with its slot section and initializer expressions, a side's opener or closer, the class side's `:`, or what stands before the class -- the language id among it, a damage there or to the id reaching every member -- or after its last token, the end of input.

   **The reach** is the damaged member and every member inside it (a nested class's header slots among them), plus:
   - for a damage to the top-level class's head, superclass clause, mixin applications or header, that header's slots;
   - for a damage to the top-level instance side's opener, that side's members;
   - for a damage to the class side's `:` or opener, the class side's members (Σ holds no `:`, and R inserts no opener);
   - where `D` leaves a group open to its end that `M` closes (a plain stack over `D`'s tokens ends deeper than over `M`'s: a closer deleted, or an opener inserted):
     - if the innermost such group lies inside a method (its head or body) or a lazy slot, the members after the damage in the same side, up to and not including the first certain head;
     - otherwise, every member after the damage.
   - where `D` closes a group that `M` keeps open there (a plain stack over `D`'s tokens pops one of `M`'s openers earlier than a stack over `M`'s tokens: a closer inserted that finds an opener, or an opener deleted, whose closer then pops the one below it), every member after the damage (the user's decision, 2026-12-19). A closer surplus at its level is not covered and the rules above hold for it: one a stack over `D` finds no opener for, or one that would end a side of the module's class, after which nothing may stand. Nothing before the damage changes.

     A certain head, judged on `M`, is every NewspeakNext member, every nested class, and a Newspeak3 method whose body is empty, begins with temporaries, or holds a `.` or a return at its top level. A lazy slot and any other Newspeak3 method are not certain heads: the definition's own readings absorb them (`first = ( x foo. bar = ( 2 )` above `baz = ( ^3 )` reads `bar` as a comparison).

   **Two origins.** An origin of `D` is a module `parse` accepts that one edit turns into `D`. A member whose place differs between two origins of the same `D` is in reach: the editor cannot know which origin the user had. The origins seen are the test domain's modules and the texts one edit of Σ from `D` that `parse` accepts; no others are.

   For every `D` that `parse` refuses, every member of `M` outside the reach is a member of `parse_for_editor(D)` at its place (class path, side or `header`, kind, name), compared below the root class. A `D` that `parse` accepts is held by promise 1 alone.
4. **Linear time**, by counted steps: R's and the parser's steps together, per token, at most `EDITOR_STEPS_PER_TOKEN` (Task 17.6).
5. **The stack:** every depth-128 shape of both dialects fits a 1 MiB thread in a debug build, and the editor's stack per level is at most `parse`'s.
6. **The fixed cases:**
   - the Newspeak3 shapes of 2026-12-17, `k01`, `y19`/`y10` and `y01`/`y02`, with their NewspeakNext counterparts `h01`, `x19`, `x01` and `x02`;
   - the main case, `m = ( ^1` above `n = ( ^2 )` in both dialects;
   - the readings of 17.2's reference tests;

   each with its members written out (Task 17.5).

## Global Constraints

- Branch `feature/newspeaknext-syntax`; every commit is work in progress until the pull request's checks pass; nothing is pushed. New commits only on top of 17fc4cca: no reset, no rebase, no amend.
- Newspeak3 `parse` output (module or every diagnostic, spans, messages, rules, order) stays byte-identical to 3757a98d's.
- NewspeakNext `parse` trees and first diagnostics stay unchanged (equal to 3757a98d's and to 17fc4cca's until the main plan's Task 17b, and from 17b on to 17b's last commit's); its later diagnostics are measured and judged in the task's report, never changed silently.
- Contract A (the user, 2026-12-18): the promises above are the only defects. The minimal-cost reference is a measuring instrument: no test fails on a disagreement with it as such, and a task that changes R or the parser's local repair records the measuring run's figures in its report.
- Decision 16 holds for `parse_for_editor` and for the language server's incremental entry.
- Time linear in the source on the editor path: no speculation, no budget, no memo keyed by context, no depth-guard cut of a speculation. The parser's own `MAX_DEPTH` guard (`r[syntax.nesting-limit]`) stays.
- Stack per nesting level on the editor path at most `parse`'s and below master's editor figure (9.8 KiB debug, 8.5 KiB release); every depth-128 shape of both dialects fits a 1 MiB thread in a debug build.
- The fixed cases stay fixed (texts in `.superpowers/sdd/2026-12-15-0927-newspeaknext-syntax/task-17-rereview-2.md` and `crates/ns-syntax/tests/recovery.rs`).
- The grammar is used where it lives, in the parser: R decides only the skeleton, method bodies' ends and member evidence, and no third copy of the grammar's end and follow conditions is written. Ruled 2026-12-19, Task 17.5 review: deciding which opener has no partner, or which closer a body or side lacks, decides the skeleton, since R places a side's end from the bracket stack before the parser reads, and the parser would come too late. So five families of R's rules are skeleton evidence:
  - surplus openers in code;
  - the groups closed inside a type at its `>`;
  - the synthetic type `>`;
  - the synthetic body opener;
  - the interpolation the text never ends, closed at a closer of a group around it, which decides from the stack where that group ends.
  Each family is a local token test that fires only where the bracket stack shows damage. It decides only where a body, a side or a group ends. It uses no follow condition of the grammar beyond the token pair it reads, and it reads no class head. The readings `frontend.md` lists as "left as it is" are consequences of R's rules and the parser's local repair; none is a special case in code.
- Not used: layout or indentation (option d), a second parser for the editor. The reference lives in the tests only.
- `dump-syntax` and the formal model's differential stay on the pure `parse_for_editor`.
- Names written out; every new test carries `// spec:` lines naming the rules it checks; inline modules are `indoc!`/`formatdoc!`; no new dependency (a test's random numbers come from a seeded SplitMix64 written in the test).
- Gates: `cargo xtask gates commit lean analyzer` for a commit touching `crates/ns-syntax` (timeout 600000 ms per call, `--only <step>` while iterating, the full groups before the commit); `cargo xtask gates commit analyzer` for a commit touching only `crates/ns-analyzer`; every command in the foreground.

## Review Focus

1. A file opened already broken by a lexer error (an unterminated string, comment or interpolation) answers a module with an error and the members before the error, without panicking; Task 17.5's `lexer_errors_answer_the_members_before_them`, and the lexer-error damages in Task 17.6's fuzzing.
2. A placed body or header whose opener the parser does not take as that group, because a damaged pattern or class head leaves it reading something else, still has its member bounded by R's reach. Nothing after the member moves, and no bound is left substituted; Task 17.5's `a_placed_group_the_parser_reads_otherwise_keeps_its_member_bounded`. On a text `parse` accepts, R's header is `parse`'s, three groups after a factory reading's `=` included (rule 3); a damaged class head can still leave the parser reading R's header as a clause's operand.
3. A source of junk only, an empty source, `class` alone, a lone `}` or `)` at the top: a module, at least one error, no invented member; Task 17.6's `degenerate_sources_answer_a_module_and_invent_nothing`.
4. In the language server, an edit that opens a string or a comment, changing every token after it, falls back to the pure entry; Task 17.8's `an_edit_that_changes_the_lexing_of_the_rest_falls_back`.
5. Two edits in different members delivered as one full-text change widen to one region over both members and those between, every other member kept; Task 17.8's `two_edits_in_one_change_keep_every_member_outside_them`.

---

### Task 17.1: Discard round 10 and revert the editor-only recovery

**Status: done** -- commits 60914228, bc601bac.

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

**Status: done** -- commits 02be6539, 05219724.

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

### Task 17.3: R narrowed to the skeleton, its placements, and the measuring run (rescoped)

Committed first under the exact contract as a1f4bb92, 4822e3ad and 28e28efa. Rescoped by contract A, this task is one more commit on top of them.

**What of the committed R stays** (`crates/ns-syntax/src/parser/repair.rs`, `repair/free_closers.rs`, `repair/skeleton.rs`):
- `free_closers.rs` whole: `closers_after`, `closers_after_of`, `partner`, `next_non_closer`.
- `skeleton.rs` whole: `Role`, `ClassState`, `Pending`, `Heads` with its memo.
- In `repair.rs`:
  - the driver, `Group`, `Entry`, the stack with `open_of`, `instance_sides` and the interpolation barrier;
  - `read`, `note_inside`, `advance_pending`, `member_level_token`, `open`, `header_opener`, `body_opener`, `push`, `pop`;
  - `close` for a group that is a header, a side or a body, with `surplus`, `may_end`, `complete`'s side and body arms, and `follows_end`'s `Header`, `Side`, `Body` and `Root` arms;
  - `colon` (rule 3), the class head on a class side, and `end` (rule 4: every open group);
  - `close_top`, `drop_closer`, `finish`, and the diagnostics' forms with `group_noun`, `rule_of` and `role_noun`;
  - the type tracking (`types`, `type_opens`, `closes_angles`, `in_type`), kept for the nouns and rules only.

**What is removed:** rule 1's decisions inside a member, as "R, the bracket-repair pass, narrowed" lists them:
- the gate on a `Code` group's closer, with `complete`'s `Code` arm (parameters, the empty parenthesis, the operator and `.` tests) and `follows_end`'s `Code` arm;
- the synthetic closers written before a real closer for the code groups above its group: they are popped without a token;
- the drop of a closer that closes nothing while the top is a `Body` or a `Code` group: it is emitted unchanged;
- `type_closes`' closing of the groups open inside a type.

**Files:**
- Modify: `crates/ns-syntax/src/parser/repair.rs`, `crates/ns-syntax/src/parser/repair/tests.rs`
- Rename and modify: `crates/ns-syntax/tests/repair_reference.rs` (the uncommitted widened exact test) → `crates/ns-syntax/tests/recovery_measurement.rs`
- Create: `crates/ns-syntax/tests/common/domain.rs`; modify `crates/ns-syntax/tests/common/mod.rs` (`pub mod domain;`)

**Interfaces:**
- Consumes: `Token`, `TokenKind`, `Dialect`, `Diagnostic::refusal`, `Dialect::bracket_rule`; `common::reference_repair::{minimal_repair, applied, Edit, EditKind, Inserted, Reference, members_by_place, well_formed}`.
- Produces, in `parser/repair.rs` (the rest of the committed interface unchanged):

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlacedKind { Header, InstanceSide, ClassSide, Body, Member }
/// A group or a member R placed: indices into `Repaired::tokens`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) kind: PlacedKind,
    /// A group's opener; a member's first token. Never a synthetic token.
    pub(crate) start: usize,
    /// A group's closer; for a member, the next member's first token at its level or its side's closer.
    pub(crate) end: usize,
}
pub(crate) struct Repaired {
    pub(crate) tokens: Vec<Token>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// Sorted by `start`, an enclosing placement before those inside it.
    pub(crate) placed: Vec<Placed>,
    #[cfg(test)] pub(crate) steps: usize,
}
```

- Produces, in `tests/common/domain.rs`:

```rust
/// The measuring run's and the promises' modules: the construct modules (the 15 of
/// `MODULES` and the 24 of `CONSTRUCTS`, moved here from repair_reference.rs) and every
/// module `parse` accepts, object-literal gaps aside, of at most 40 tokens under
/// formal-model/fixtures/syntax/modules, goldens, corpus, benchmarks and crates/ns-runtime/core-library.
pub fn default_domain() -> Vec<String>;
/// Every text one edit from `source`: each token deleted (a NewspeakNext language id kept)
/// and each token of Σ inserted at every gap, the end included; spelled by `applied`.
pub fn single_damages(source: &str) -> Vec<(Edit, String)>;
/// The modules `parse` accepts within the bound under `directory`, a seeded SplitMix64
/// sample of `sample` of them where given.
pub fn generated_domain(directory: &Path, sample: Option<usize>, seed: u64) -> Vec<String>;
```

- [ ] **Step 1: Change R's tests** (`repair/tests.rs`; each keeps or gains its `// spec:` lines)

Kept unchanged:
- `a_balanced_stream_is_answered_as_it_is`, `a_closer_that_closes_nothing_is_dropped`, `the_end_of_input_closes_every_open_group`;
- `a_side_closer_followed_by_a_member_of_the_top_level_class_is_surplus` and `a_closer_that_ends_its_group_too_early_is_the_surplus_one`: a body's end is R's;
- `a_stray_closer_after_a_sides_closer_is_the_surplus_one`, `a_colon_right_after_a_sides_opener_begins_the_class_side`, `a_colon_and_opener_after_a_member_begin_the_class_side`, `a_colon_and_brace_inside_a_block_type_begin_nothing`, `a_class_head_on_a_class_side_closes_the_class_side`;
- `an_interpolation_left_open_closes_at_the_end`, `a_pass_started_in_a_side_reads_its_members`, `each_synthetic_or_dropped_token_has_one_diagnostic`, `a_synthetic_closer_is_zero_width_at_the_end_of_the_token_before`, `the_pass_is_linear`.

Replaced:

```rust
// replaces a_closer_of_a_deeper_group_closes_the_groups_above_it
#[test] fn a_closer_inside_a_member_closes_its_group_and_leaves_the_rest_to_the_parser()
    // "class A = () ( m = ( [ 1 ) )", "class A = () ( m = ( ^x ] ) )", "NewspeakNext class A {} { m { ^(1 } }":
    // repaired tokens == lexed(source), no diagnostic; the placed Body of m ends at m's real closer
// replaces a_group_left_open_in_a_type_closes_before_its_closing_angle
#[test] fn a_group_left_open_in_a_type_is_left_to_the_parser()
    // "NewspeakNext class A {} { m: f <{:Integer | Integer> { ^f } n { ^2 } }": tokens == lexed(source) + " ⟨}⟩",
    // diagnostics == ["expected `}` to close the instance side before the end of the text"] (Task 17.4's lift adds ⟨}⟩ before "n")
// replaces every_repaired_stream_is_balanced
#[test] fn every_placement_nests_in_order()
    // every single damage of well_formed_modules(): placed sorted by start; a group's end is a closer of its opener's kind;
    // each placement lies inside the one enclosing it; the members of one side are in order and disjoint, each end <= the
    // side's closer; the tokens end with EndOfInput
#[test] fn the_placed_groups_pair_as_a_stack()
    // same inputs: the placed groups' openers and closers, read alone in token order, pair by a plain stack
```

New:

```rust
// spec: syntax.method
// spec: syntax.class-body
// spec: syntax.next.class-body
#[test] fn on_a_well_formed_module_the_placements_are_parses_members()
    // every module of well_formed_modules(): the placed Members' starts are exactly the first tokens of parse's members at
    // every depth, in source order; each class's Header, InstanceSide, ClassSide and each method's Body start and end at
    // the delimiters parse recorded (ClassBody::delimiters, ClassBody::members_delimiters, MethodDeclaration::body_delimiters)
#[test] fn a_member_reaches_to_the_next_member_or_its_sides_closer()
    // "class A = () ( m = ( ^1 ) . n = ( ^2 ) )": Member m from "m" to "n", Member n from "n" to the side's ")", the "."
    // inside m's reach; the NewspeakNext twin the same
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: FAIL to compile (`placed` missing), then, with a stub, the two replaced closer tests and the placement tests fail.

- [ ] **Step 3: Narrow R and record the placements** as "R, the bracket-repair pass, narrowed" states. A placement is recorded by `out` index when its group is pushed or its member starts, and its end when the group pops or the next member starts or the side closes. `finish` translates both through the merge.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: PASS.

- [ ] **Step 5: Turn the widened exact test into the measuring run**

Run `git mv crates/ns-syntax/tests/repair_reference.rs crates/ns-syntax/tests/recovery_measurement.rs` (the uncommitted widening goes with the file), then:
- Move `MODULES`, `CONSTRUCTS`, `SOURCE_DIRECTORIES`, `modules_under` and `within_domain` into `common/domain.rs` as above, and the LCG shuffle to SplitMix64.
- Remove the closer-only domain and the lift labeller (`closers_only`, `lifts_a_member_head`, the head test).
- Make it two tests that fail on no disagreement:
  - `the_editor_recovery_measured_against_the_minimal_repair` returns at once unless `NS_NEXT_RECOVERY_MEASURE` is set. Otherwise, over `default_domain()` and `single_damages`, with `minimal_repair(text, 2)`, it prints one line `modules <m>, damages <d>, valid <v>, repaired <r> (cost 0 <a>, 1 <b>, 2 <c>), above the bound <o>, lexer-refused <l>; edits equal <e> of <r>`. R's edits come from `ns_syntax::bracket_repair` (Task 17.5 adds the members and the editor's edits).
  - `the_generated_programs_measured_against_the_minimal_repair` does the same over `generated_domain` of `NS_NEXT_REPAIR_GENERATED`, `NS_NEXT_REPAIR_SAMPLE` and `NS_NEXT_REPAIR_SEED`.

Run: `NS_NEXT_RECOVERY_MEASURE=1 cargo nextest run --release -p ns-syntax --test recovery_measurement --no-capture` (timeout 600000), and the generated run over `target/formal-model/generated-programs/random` with sample 2,000 and seed 17 if that directory exists.
Expected: PASS, with the count lines recorded in the report. Without the variable, `cargo nextest run -p ns-syntax --test recovery_measurement` passes in under a second.

- [ ] **Step 6: Gates and commit**

Run: `git status --short` (expected: only this task's files), then `cargo xtask gates commit lean analyzer` (timeout 600000).
Expected: PASS (R is still not wired; nothing else changes).
Commit: `refactor(syntax): narrow the repair pass to the skeleton and member evidence, place groups and members, and measure instead of gating` -- the body names contract A, the removed rule-1 decisions, the changed tests and the measured figures.

---

### Task 17.4: R's member evidence (rule 2)

> **Runs after the main plan's Task 17b** (`method`, `return` and `-> <T>` in NewspeakNext). Read this task's NewspeakNext evidence, its head start, its tests and the sub-plan's NewspeakNext constraint as that task's section "What the sub-plan's Task 17.4 must change" amends them.

**Files:**
- Create: `crates/ns-syntax/src/parser/repair/evidence.rs` (pattern walk-back, the NewspeakNext token evidence, the Newspeak3 group summary and classification, the lift)
- Modify: `crates/ns-syntax/src/parser/repair.rs`, `repair/tests.rs`

**Interfaces:**
- Consumes: `repair`, `Placed`, `PlacedKind` (Task 17.3).
- Produces: `repair` with rule 2, each lifted head a placed `Member` and the groups the lift closes placed with their synthetic closers. For the tests, `#[cfg(test)] pub(crate) fn newspeak3_group_classes(tokens: &[Token]) -> Vec<(usize, bool)>`: each `(` group's opener index, and whether R classifies its content as no parenthesized expression's.

- [ ] **Step 1: Write the failing unit tests**

```rust
// spec: syntax.method
#[test] fn an_open_method_closes_before_the_certain_head_after_it()   // the main case: "m = ( ^1" / "n = ( ^2 )" / ") : ()": ⟨)⟩ before "n", Member n placed from "n"; NewspeakNext the same with braces
#[test] fn a_run_of_open_methods_closes_each_before_the_next()        // 1,000 open methods then ") : ()": a ⟨)⟩ before every head but the first (issue 311's shape), 1,000 placed Members
#[test] fn a_head_both_readings_allow_is_no_evidence()                // "first = ( x foo. bar = ( 2 )" / "baz = ( ^3 )": ⟨)⟩ before "baz" only
#[test] fn a_head_whose_groups_close_later_stays_a_statement()        // "[:each | each = ( ^each ) ]" in a body: unchanged, no Member placed inside it
#[test] fn the_head_starts_at_the_shortest_pattern_after_an_end()     // "^1 +" -> before "+"; "^dict at:" -> before "at:"; "^x foo: a" + "bar: b = ( ^2 )" -> before "bar:"
#[test] fn a_header_that_lost_its_closer_ends_before_the_group_holding_a_head() // k01, h01: ⟨)⟩ / ⟨}⟩ before that group's opener, which is placed as the InstanceSide
#[test] fn a_newspeak3_class_after_an_open_method_is_lifted_at_its_second_group() // "m = ( ^1" / "class B = () ( b = ( ^2 ) )"
#[test] fn a_newspeak_next_head_is_decided_by_two_tokens()            // "class X", "object {", "extends {", "with {": only "class X" and "name {" are evidence
#[test] fn a_newspeak_next_head_after_a_type_left_open_closes_the_type() // 17.3's type text: ⟨}⟩ before "n"
// spec: syntax.primary
#[test] fn a_group_newspeak3_classifies_as_no_expression_is_refused_as_one()
    // every "(" group of every Newspeak3 module under corpus/, goldens/, crates/ns-runtime/core-library/, benchmarks/
    // that newspeak3_group_classes marks true: crate::parse_code_body(&format!("^{group_text}"), Dialect::Newspeak3) is Err
#[test] fn on_a_well_formed_module_every_evidence_is_a_member_and_nothing_changes()
    // every module parse accepts, both dialects: repair answers the tokens unchanged, and every head R found is the first
    // token of a placed Member that on_a_well_formed_module_the_placements_are_parses_members accepts
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax repair::tests`
Expected: FAIL (no evidence yet: the lifts are missing).

- [ ] **Step 3: Implement rule 2** as stated: the lift through the deferred insertions and placements, and the bottom-up classification kept per open `(`, its top-level summary updated as tokens are emitted at its level.

- [ ] **Step 4: Run them to see them pass, and measure**

Run: `cargo nextest run -p ns-syntax repair::tests`, then `NS_NEXT_RECOVERY_MEASURE=1 cargo nextest run --release -p ns-syntax --test recovery_measurement --no-capture` (timeout 600000).
Expected: PASS, the two corpus-wide tests included; the count line recorded in the report beside 17.3's.

- [ ] **Step 5: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS.
Commit: `feat(syntax): the repair pass decides member heads, NewspeakNext's by tokens and Newspeak3's by its groups`.

---

### Task 17.5: The parser's local repair, wired into `parse_for_editor`, held to the promises

**Files:**
- Modify: `crates/ns-syntax/src/parser/mod.rs`. Add the mode flag, `open_closers`, the bound record with the token it stands for and its index bookkeeping, `skipped_closers`, `reading_repaired_stream`, `repair_closer`, `opened` and `closed`. In this mode, `found` describes a bound by its token, and `Checkpoint`/`restore` carry `open_closers`.
- Modify: `crates/ns-syntax/src/parser/declaration.rs`:
  - `parse_code_body`'s stray closer and `at_body_close` in this mode;
  - the bounds in `parse_method_declaration`, `parse_class_header`, `finish_class_sides`, `parse_class_side`, `parse_side_body` and `parse_class_side_body`;
  - `close_method_body`;
  - rule 1's re-look left unused in this mode (`parse_statement`, `member_holding_error`).
- Modify: `crates/ns-syntax/src/parser/expression.rs`: the closers of the parenthesis, the interpolation, the block and the tuple.
- Modify: `crates/ns-syntax/src/parser/types.rs`: the block type's `}`, the parenthesized type's `)`, and type arguments' `]`.
- Modify: `crates/ns-syntax/src/lib.rs`: `parse_for_editor`, the new `accepted_for_editor` and `editor_edits`, and `bracket_repair` removed.
- Create: `crates/ns-syntax/tests/common/promises.rs`; modify `tests/common/mod.rs`.
- Modify: `crates/ns-syntax/tests/recovery.rs` and `crates/ns-syntax/tests/recovery_measurement.rs`.
- Modify: `docs/design/frontend.md`, "Recovery".

**Interfaces:**
- Consumes: `repair`, `RepairStart::Module`, `Repaired::placed`, `Placed`, `PlacedKind`; `common::domain::{default_domain, single_damages, generated_domain}`; `common::reference_repair::{minimal_repair, members_by_place, MemberByPlace, Edit, Reference}`.
- Produces:

```rust
impl<'a> Parser<'a> {
    /// The editor's mode over R's tokens: each group and member `placed` names is read with its end as the
    /// end of input, a production meeting a token its closer is not inserts or skips as "The parser's local
    /// repair" says, no statement is looked at again and no budget is spent.
    pub(crate) fn reading_repaired_stream(self, placed: &[Placed]) -> Parser<'a>;
    /// The closers skipped because no open group expects them, by span.
    pub(crate) fn skipped_closers(&self) -> &[Span];
    /// In the editor's mode, takes `closer`, inserting it or skipping stray closers first; every production
    /// that expects a closer calls it there, keeping its own code for `parse`.
    fn repair_closer(&mut self, closer: TokenKind, rule: &'static str) -> Option<Token>;
    fn opened(&mut self, closer: TokenKind);   // no-op outside the editor's mode
    fn closed(&mut self);                      // no-op outside the editor's mode
}
/// The editor's answer for a source `parse` accepts -- the lexer's tokens read by the parser with no
/// speculation -- or `None` for a source with any error.
pub fn accepted_for_editor(source: &str) -> Option<EditorParse>;
pub fn parse_for_editor(source: &str) -> EditorParse; // unchanged signature
/// The editor's edits on `source`, gaps counted in the lexer's tokens: R's synthetic and dropped closers
/// and the parser's inserted and skipped ones. For the measuring run.
#[doc(hidden)]
pub fn editor_edits(source: &str) -> Vec<EditorEdit>;
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorEdit { Insert { gap: usize, kind: TokenKind }, Delete { gap: usize } }
// tests/common/promises.rs
/// The members of `source` (a module parse accepts) outside the reach of `edit`, as "The promises" defines it.
pub fn members_outside_reach(source: &str, edit: Edit) -> Vec<MemberByPlace>;
/// Every declaration of `module` whose name is empty or whose name span does not spell it in `text`.
pub fn invented_declarations(text: &str, module: &Module) -> Vec<String>;
```

`parse_for_editor` does the following:
- a source too long, as now;
- otherwise `accepted_for_editor`, if it answers;
- otherwise `repair(source, lexer tokens, dialect, RepairStart::Module)`, then the parser `reading_repaired_stream(&repaired.placed)` over its tokens, with comments attached by the walk (`attach::attach_comments`) over those tokens.

Its `tokens` are the lexer's. Its `diagnostics` are the lexer's, then R's and the parser's merged by start offset, R's first at one offset.

- [ ] **Step 1: Write the failing tests** (`tests/common/promises.rs` with its own test file `tests/promises_helpers.rs`, then `recovery.rs`)

```rust
// tests/promises_helpers.rs
// spec: syntax.class-body
#[test] fn the_reach_of_a_damage_is_the_damaged_member_and_what_the_damage_leaves_open()
    // members_outside_reach on hand-written modules, each case's expected list written out:
    //   a token deleted inside a method -> every member but it;
    //   ")" inserted between two top-level methods -> every member;
    //   ")" inserted between two members of nested B -> every member outside B;
    //   a token of nested G's header or superclass clause deleted -> every member outside G;
    //   a top-level header slot's "." deleted -> every member of both sides, no header slot;
    //   the top-level class side's ":" deleted -> every member of the instance side;
    //   a method's body closer deleted before "bar = ( 2 )" and "baz = ( ^3 )" -> every member but the method and bar;
    //   nested B's instance side closer deleted -> every member before B;
    //   the module's last ")" deleted, or ")" inserted at the end -> every member
#[test] fn invented_declarations_names_an_empty_or_misplaced_name()

// recovery.rs
// spec: syntax.method, syntax.class-body, syntax.class-side, syntax.next.method, syntax.next.class-body
#[test] fn every_single_damage_keeps_every_member_outside_its_reach()
    // for every module of default_domain() and every (edit, text) of single_damages(module) that parse refuses:
    //   let editor = parse_for_editor(&text);
    //   assert!(editor.diagnostics.iter().any(is_error));                        // decision 16
    //   assert!(invented_declarations(&text, &editor.module).is_empty());
    //   let found = members_by_place(&editor.module);
    //   every member of members_outside_reach(module, edit) is in found
    // failures collected and printed with the text, the missing members and the found ones; the count of damages
    // checked printed; NS_NEXT_RECOVERY_EXHAUSTIVE=1 adds every module of well_formed_modules(both dialects), any length
#[test] fn the_fixed_cases_recover_as_pinned()
    // k01, h01, y19 (its three texts), x19, y10, y01, y02, x01, x02, the main case in both dialects, and the texts of
    // reference_repair.rs's reading tests: members_by_place(parse_for_editor(text)) == the members written out
#[test] fn the_parser_closes_a_group_whose_enclosing_groups_closer_it_meets()
    // "class A = () ( m = ( [ 1 ) )": a zero-width "]" in the editor's tokens before ")", one diagnostic under syntax.block;
    // "class A = () ( m = ( ^x ] ) )": "]" skipped, one diagnostic "unexpected `]`: it closes no open group";
    // NewspeakNext "m { ^(1 }" and "m { ^x ) }" the same
#[test] fn no_repair_crosses_a_member_bound()
    // "m = ( ( 1" above "n = ( ^2 )" in both dialects: the parenthesis closes before "n"; members m and n
#[test] fn a_placed_group_the_parser_reads_otherwise_keeps_its_member_bounded()
    // a method whose pattern is damaged before its "= (", a nested class whose head is damaged before its header:
    // every member after it in place, and the parser's tokens hold no EndOfInput but the last
#[test] fn comments_beside_a_repaired_closer_attach_to_their_member()
    // a /// comment above a method after an open method, and one after a dropped ")": each in its member's comments
#[test] fn lexer_errors_answer_the_members_before_them()
    // every single damage that makes the lexer refuse (an unterminated string, comment, interpolation): decision 16,
    // and every member ending before the lexer's first error kept by place
#[test] fn a_clean_source_parses_as_parse_parses_it()  // exists: kept
```

The 12 tests marked `#[ignore = "Task 17.5: the repair pass restores it"]` lose the mark. Each then has one of three outcomes:
- It passes unchanged.
- Its texts move into `the_fixed_cases_recover_as_pinned`, where they are the user's fixed shapes (`a_nested_class_whose_header_lost_its_closer_keeps_the_members_after_it`, `the_members_after_a_top_level_class_closed_early_are_its_own`, `a_class_side_left_open_holds_no_nested_class_and_no_lazy_slot`).
- It is deleted, where it asserts a reading no promise or fixed case pins, or rests on the oracle helpers. Each deleted test is named in the report with the reading it asserted and the editor's answer now.

`check_damage`, `may_move`, `exempt`, `movable` and `joined` are deleted.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo nextest run -p ns-syntax --test recovery --test promises_helpers`
Expected: the helper tests FAIL to compile before `common/promises.rs` exists, then pass with it. The recovery tests FAIL (the editor still runs 3757a98d's recovery).

- [ ] **Step 3: Implement** `reading_repaired_stream`, its bounds, `repair_closer` at every closer-taking production the Files list names, `accepted_for_editor`, `editor_edits` and the new `parse_for_editor`. Delete `bracket_repair`, and in `recovery_measurement.rs` take R's edits from `editor_edits`.

- [ ] **Step 4: Run them to see them pass**

Run: `cargo nextest run -p ns-syntax --test recovery --test promises_helpers --test reference_repair`, and `NS_NEXT_RECOVERY_EXHAUSTIVE=1 cargo nextest run --release -p ns-syntax --test recovery every_single_damage_keeps` (timeout 600000).
Expected:
- PASS; `grep -c 'ignore = "Task 17.5' crates/ns-syntax/tests/recovery.rs` prints 0.
- A failing damage is fixed in R's skeleton or evidence rules or in the parser's local repair, never by an exemption.
- A failure that no linear rule of R's domain or the parser's repair can meet goes to the controller with the text, for the user, as does any fixed case the deletion cost changes.

- [ ] **Step 5: Extend and run the measuring run**

`the_editor_recovery_measured_against_the_minimal_repair` and its generated twin add, for each `Repaired` reference:
- whether `members_by_place(parse_for_editor(text).module)` equals the reference's `members`;
- whether `editor_edits(text)` equals its edits with the free suffix.

Each prints `members equal <p> of <r>; edits equal <e> of <r>; members differ where the reference's are outside the reach <x>`.
Run: `NS_NEXT_RECOVERY_MEASURE=1 cargo nextest run --release -p ns-syntax --test recovery_measurement --no-capture` and the generated sample (2,000, seed 17) (timeout 600000).
Expected: PASS; the lines recorded in the report beside 17.3's and 17.4's.

- [ ] **Step 6: Rewrite `frontend.md`, "Recovery"** to describe:
- contract A;
- R's narrowed rules and its placements;
- the parser's local repair;
- the two entries;
- the promises, with the reach, each with the test that holds it;
- the measuring instrument and its last figures;
- the "left as it is" readings as consequences, the 140 lines of shapes removed.

- [ ] **Step 7: Gates and commit**

Run: `cargo xtask gates commit lean analyzer`. Expected: PASS, the grammar's differential run reporting no disagreement with decision 16.
Commit: `feat(syntax): the editor parses the repaired stream, the parser repairing inside R's placements, held to contract A's promises`.

---

### Task 17.6: The general guarantees

**Files:**
- Modify: `crates/ns-syntax/tests/recovery.rs`, `crates/ns-syntax/src/parser/repair/tests.rs`, `docs/design/frontend.md` ("Recovery": the measured figures)

**Interfaces:**
- Consumes: `parse_for_editor`, `repair`, `Repaired::placed`, `Parser::reading_repaired_stream`, the parser's `#[cfg(test)] steps`, `common::promises::invented_declarations`.
- Produces: `const EDITOR_STEPS_PER_TOKEN: usize` in `repair/tests.rs`: the measured maximum over the inputs below, rounded up to a power of two, its doc comment stating the measurement.

- [ ] **Step 1: Write the tests**

```rust
// recovery.rs
// spec: syntax.method, syntax.next.method
#[test] fn multi_damage_fuzzing_keeps_decision_16_and_declares_nothing()
    // seed from NS_NEXT_RECOVERY_SEED or the clock, printed; 2,000 texts per dialect, 2 to 5 damages each from
    // the generators, lexer-error damages among them; for each: no panic; accepted => module == parse's and no
    // error; refused => at least one error; invented_declarations(text, module) is empty; no diagnostic says
    // "the start of the next member" (issue 314)
// spec: syntax.nesting-limit
#[test] fn every_depth_128_shape_recovers_on_a_one_mebibyte_stack()
    // Task 17.1 Step 7's shapes, closed and with every closer removed, both dialects, on a 1 MiB thread
#[test] fn more_than_128_consecutive_unclosed_methods_keep_every_method()
    // 1,000 open methods then the side's closer, both dialects: 1,000 methods, one diagnostic each (issue 311)
#[test] fn a_keyword_message_of_eight_thousand_parts_keeps_the_members_after_it() // issue 312's shape
#[test] fn degenerate_sources_answer_a_module_and_invent_nothing()
    // "", "class", "}", ")", "( ( (", ") ) )", 10,000 random tokens: a module, an error where refused,
    // invented_declarations empty
#[test] fn the_editor_parse_is_linear_on_long_damaged_inputs()
    // runs of open methods, open nested groups, open classes and stray closers inside members at n and 4n, n giving at
    // least 20 ms in debug: time(4n) < 8 * time(n)

// repair/tests.rs
#[test] fn editor_work_per_token_stays_below_the_bound()
    // every single deletion of a closer in every module under goldens/ and corpus/, and the adversarial shapes above:
    // (repaired.steps + parser.steps) / tokens <= EDITOR_STEPS_PER_TOKEN
```

- [ ] **Step 2: Run them**

Run: `cargo nextest run -p ns-syntax --test recovery` and `cargo nextest run -p ns-syntax repair::tests`.
Expected: PASS; a failure is a defect of Task 17.3-17.5's code, fixed here.

- [ ] **Step 3: Measure** each shape's stack per level for `parse` and `parse_for_editor`, by Task 17.1 Step 7's method.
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
- Consumes: `repair` with `RepairStart::Side`, `Repaired::placed`, `Parser::reading_repaired_stream(&placed)`, the parser's side member loops (`parse_side_body`, `parse_class_side_body`).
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

- [ ] **Step 3: Implement** the four functions; the region's tokens with an `EndOfInput` at `region.end`, R started at `RepairStart::Side(place)`, the parser `reading_repaired_stream` over R's tokens and placements, its side member loop read to that end.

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
- Modify: `CLAUDE.md` (the `ns-syntax` paragraph: "its recovery bounded by a work budget" becomes the repair pass, which places the skeleton and the members, and the parser's local repair inside its placements, held to contract A's promises, `frontend.md`, "Recovery"; the analyzer paragraph: the incremental entry; the pointer "(`frontend.md`, "Recovery", rule 7)" to the section's present name for the chain rule)
- Modify: `docs/design/README.md` (the frontend row and the diagram where they name the recovery)
- Modify: `docs/issues/0311-…`, `0312-…`, `0314-…` (closed or narrowed, below), `docs/issues/README.md` (`cargo xtask issues`)
- Check: `docs/spec/` -- no rule of the book states the editor's recovery or its messages (`r[vm.compiler.only-error-free-source]` stays true); if a rule's text names one, it changes with it

- [ ] **Step 1: Check each issue against the tree.** For 311 (more than 128 open methods), 312 (the budget is the whole parse's), 314 (one token described two ways): the editor no longer has the behaviour (Task 17.6's tests); `parse` keeps master's rule-1 speculation for its later diagnostics. Each issue is closed -- `status: closed`, when and by what, `### Resolution` describing the repair pass and the test that pins it, `### Rationale` contract A -- why R decides only the skeleton and member evidence and the parser repairs the rest -- and why neither needs a budget -- or, where `parse`'s later diagnostics still show it, narrowed to `parse` (ruled 2026-12-18: an issue closes only when no entry shows its behaviour), its body saying that the editor no longer shows it and why. 313 and 348 stay open, unchanged. Issue 421 records no recovery decision and is not changed: Task 26 names Task 17's commits in its resolution.

- [ ] **Step 2: Update the documents** listed above; `frontend.md` and `editor-support.md` were updated by Tasks 17.5, 17.6 and 17.8 and are re-read here for consistency with each other and with `formal-model.md` (decision 16, the differential's `editor` field).

- [ ] **Step 3: Verify**

Run: `cargo xtask issues`, `cargo xtask issues --check`, `cargo xtask spec`, then `cargo xtask gates commit` (timeout 600000).
Expected: PASS.

- [ ] **Step 4: Commit**

Commit: `docs: the editor's recovery as a repair pass and an incremental entry; issues 311, 312 and 314`.

After this commit Task 17 is complete; the ledger records "Task 17: complete" and the main plan resumes at Task 18.
