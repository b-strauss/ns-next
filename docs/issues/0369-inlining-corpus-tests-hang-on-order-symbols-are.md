---
title: "The inlining corpus's tests hang on the order symbols are interned in"
kind: code-quality
areas: [jit]
priority: P3
status: closed
opened: 2026-11-25
closed: 2026-12-27
resolution: "Closed by the branch feature/standing-frames, pull request 31: the inlining corpus draws each site's feedback from a hash of its bodies' content, and walks a mixin's methods by their selectors' text"
origin: "Noted 2026-11-25."
---

### What to do

Walk the methods sorted by selector text, so that the corpus is independent of
the interning order.

### Where

`jit::optimizing::inlining_corpus`; `bodies_of`.

### Why

`jit::optimizing::inlining_corpus` pairs the sites of the JIT goldens' bodies
with callees by the order of their code ids, which follows the order `bodies_of`
walks a mixin's methods, an `IdentityMap` keyed by `Symbol` -- the order the
symbols were interned in. A resolver change that interned one more name per
implicit-receiver keyword send left the corpus the same bodies but paired
otherwise, and `an_inlined_body_assembles_for_aapcs64` found 2 eliminated blocks
where it asks for more than 5.

### Resolution

`jit::optimizing::inlining_corpus` draws what it invents from what the
bodies hold, by the functions of `jit/optimizing/corpus.rs`, and from no
number a body or a symbol was given:

- `contents_of` hashes each body once: its facts and its instructions,
  selectors and literals by their text, a block by its own hash. Code
  ids, call-site numbers and the feedback stay out.
- `SiteDraw` hashes a body's content with the place of a send in it. It
  decides whether the site never ran (a fourteenth of them), has two
  callees (a third) or arms always inlined besides (a fifth), so these
  shares hold on average. The callees are the one or two methods of the
  right arity with the highest hash of site and method (rendezvous
  hashing). Of several methods of one content each is hashed with its
  place among them, so that none tie.
- `guard_of` takes the guards of a site's arms from the content too.
- `bodies_of` walks a mixin's methods sorted by selector text, as this
  issue asked.

Two tests in `corpus.rs` pin it, both red before.
`the_corpus_is_drawn_alike_however_its_bodies_are_numbered` found 515 of
837 trees changed when the code ids were shifted, and
`a_body_left_out_changes_only_the_trees_that_hold_it` 117 of the 480
trees that do not hold the body left out; both find none now.

What the corpus' graphs held, summed over a copy that speculates and one
that does not, under the sweeps' limits. The first two columns are one
commit, plain and under `NS_NEXT_STRESS_COLLECT`; the others are the same
in both runs:

| | Before | Before, COLLECT | By content | With traps |
|---|---|---|---|---|
| trees | 837 | 837 | 837 | 848 |
| scopes inlined | 21,648 | 24,736 | 22,421 | 31,079 |
| blocks eliminated | 45 | 61 | 129 | 493 |
| type-cases | 18,261 | 24,275 | 20,801 | 24,997 |
| type-cases of two arms | 6,283 | 9,299 | 6,315 | 6,933 |
| sends that trap | 0 | 0 | 0 | 1,236 |
| graph blocks | 279,165 | 337,420 | 290,507 | 357,066 |

The last column is the corpus once its sites drawn as never run are
recorded so. They had read as run, so that no tree held a send that
traps; `the_corpus_holds_traps_at_the_root_and_in_inlined_scopes` pins
that they do. Those trees uncovered a defect of the optimizer, fixed on
the same branch: the plan inlined a block's body past a send that traps,
where the graph makes no such block, which ended a debug build and
refused the copy in a release build
(`r[vm.machine.eliminated-block-made-once]`, the golden
`a_block_past_a_send_no_cache_records`).

The branch is `feature/standing-frames`, pull request 31, the commits
`69fe1640` (the draw), `76fa9656` (the defect) and `afbee3bd` (the sites
that never ran). `docs/design/execution.md` describes the corpus where
it lists the JIT's tests.

### Rationale

Sorting the methods by selector text, the issue's proposal, removes the
order of interning alone. The pairing still hung on the code ids, which
`NS_NEXT_STRESS_COLLECT` shifts, and on the number of callees, which any
body more or less changes. That had a cost: a commit that made nine
bodies fewer seemed to make the optimizer's graphs 30 % larger under
COLLECT, and an investigation found only another draw.

Seeding by a body's place in the corpus was the other option weighed. A
plain run and COLLECT would then agree, but a body more or less would
still draw every tree after it anew. With rendezvous hashing it moves
only the sites that name it or come to name it, so that the corpus of two
commits can be compared.

The hash is written out, FNV-1a and a step of SplitMix64, because std
promises of none of its hashers that a later version answers the same.

Nothing past a trap is laid out, so the sites left never run cost the
speculating graphs code. On the same 848 trees:

| Sites never run | none | a fourteenth | a seventh |
|---|---|---|---|
| graph blocks | 211,712 | 158,533 (-25 %) | 93,922 (-56 %) |
| type-cases | 16,317 | 12,166 (-25 %) | 7,591 (-53 %) |
| type-cases of two arms | 6,629 | 4,006 (-40 %) | 2,350 (-65 %) |

A seventh is the share the corpus claimed before. A fourteenth was taken:
it holds 1,236 sends that trap and leaves the speculating graphs about as
large as before the change, when they had 146,476 blocks and 11,344
type-cases, 4,331 of them of two arms.
