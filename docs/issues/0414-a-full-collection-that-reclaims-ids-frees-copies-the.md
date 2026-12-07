---
title: "A full collection that reclaims ids frees copies the program compiles again at once"
kind: performance
areas: [jit, memory]
priority: P2
status: closed
opened: 2026-12-07
closed: 2026-12-07
resolution: "Closed by the branch feature/copies-across-reclamation: once a live customized copy's key lives, a full collection counts every application the copy relied on live too, to a fixpoint (`jit::copied_applications`), so the per-dictionary `IdentityEntry` application its `Dictionary` copies' type-case arms test is found again in the application cache and the copies run on; Havlak 8.8% faster, no `reclaimed-id` invalidation left (execution.md, \"What keeping the copies' applications moved\")"
origin: "The allocating row stubs' bisect of Havlak's 1.35% step, 2026-12-07, branch feature/allocating-row-stubs; sent here by the user"
related: [255, 412]
---

### What is slow or unexplained

A full collection that reclaims an application's id drops every key's row
naming it, with its copy (`forget_freed_copies`; execution.md,
"Speculation"). In Havlak, the full collections reclaim ids every time and
free the four optimized copies of `Som`'s `Dictionary` keyed by
`IdentityDictionary`, which the program then runs hot again at once, so each
of them is compiled again after each such collection. Havlak runs 16 to 20
full collections a sample, so the copies are compiled again about as often.
The work they do between two collections is the same; the compiles are paid
again each time.

On `master` it is the same. Here it surfaced when the branch's exit for a
full eden (`ExitKind::EdenFull`, commit `3ff68bbf`) moved where the scavenges
fall. Survivors then age differently, and one more full collection falls in
a sample.

### Measurement

Havlak alone, release builds by the measuring protocol, three builds a tree
pooled, rounds interleaved in one sitting:

| Tree | Pooled | Builds |
|---|---|---|
| `a7f3bc42` | 286.94 ms | 287.05 / 287.18 / 286.58 |
| `0bbefcf8` | 290.81 ms | 290.83 / 289.80 / 291.79 |
| `a7f3bc42` (second sitting) | 286.91 ms | 287.64 / 286.11 / 286.99 |
| `3ff68bbf` (second sitting) | 292.19 ms | 292.32 / 291.65 / 292.59 |

The builds do not overlap; the step is `3ff68bbf`, and the commits after it
are flat.

**The code is not slower.** In one run timed sample by sample, `3ff68bbf` is
0.2% to 1.5% faster in every sample. Only the harness's middle sample moves;
its minimum (about 281 ms) and maximum (about 296 ms) are the same on both
trees.

**The middle sample collects more.** From the second timed sample on, the
counts per sample repeat exactly:

- the second sample makes 26 scavenges and 19 full collections on
  `3ff68bbf`, against 23 and 18 on `a7f3bc42`;
- that is 8.6 ms more pause, about the 7 ms the sample is slower;
- the `Dictionary` copies are compiled again in 13 rounds against 11, with
  the same interpreted work.

**Not established.** It is not traced which scavenge tips the extra full
collection over. That the ids reclaimed are those of per-instance class
objects' applications, such as an `IdentityEntry`'s, is a reading, not a
trace.

### Proposal or hypotheses

- **Shield the hot copies.** If the reclaimed ids are those of applications
  made afresh per instance, the copies keyed by an application that survives,
  such as `IdentityDictionary`'s, should not be freed with them. Find why
  they are.
- **Don't wait again.** A copy freed by a reclamation (no failure of a
  speculation) could be compiled again without waiting for its budget.
- **Weigh the cost.** What the reclamation itself costs a full collection is
  [issue 255](0255-what-reclamation-of-ids-costs-full-collection-is.md).

**Cause found.** Traced on `master` (`766e7bc8`, `--trace=deoptimize`): one
Havlak run frees 54 copies with the cause `reclaimed-id`, 13 or 14 of each of
`Dictionary>>at:`, `at:put:`, `insertBucketEntry:value:hash:head:` and
`transferEntries:`, all keyed by `IdentityDictionary`. The key is not what dies:
`IdentityDictionary`'s application lives as long as `Som`'s class object. The
copies are freed by their dependencies. They inline `IdentityEntry>>match:key:`
behind a type-case arm on the guard of `IdentityEntry`'s application, whose
class object is made per `IdentityDictionary`, as every nested class's is per
enclosing object. A full collection that meets no dictionary alive finds no
class object naming the application, reclaims it with its guard, and frees every
copy whose arm tests the guard; the next dictionary is applied afresh under a
new id, and the copies are compiled again. So the reading under "Not
established" was right in kind: the ids are those of applications made per
enclosing instance, and the copies keyed by `IdentityDictionary` are freed with
them through their arms.

Decided with the user 2026-12-07: a live copy keeps the applications it names --
its key's receiver and entered application and every application it relied on --
as it already keeps the code ids it inlined. The next dictionary's
`IdentityEntry` then finds the kept application in the application cache, keyed
by its mixin and its superclass's application, under its old id. The branch's
final review found that a copy rooting its own key keeps the module its body
lives in: the entered application holds the mixin, whose tree holds the body.
Loading, optimizing and dropping a one-class module a thousand times left 2,096
mixin rows, 1,096 applications and 3,000 code ids where `master` keeps 133, 134
and none, freed only once the code zone filled. Decided with the user the same
day: a copy roots what it relied on only once its key lives without it, iterated
to a fixpoint; a dropped module is reclaimed as on `master` unless a copy whose
key lives tested one of its classes in a type-case, which keeps that
application, and with it the module, until the copy is freed; and Havlak's
copies, keyed by `IdentityDictionary`, which `Som`'s class object keeps, still
keep `IdentityEntry`'s application. A copy keyed on a class made per instance,
and a body's uncustomized copy, still go with an application that loses its last
class object. Rejected: the application cache holding every application while
its mixin is current, which would undo the weak table of applications and need a
rule for obsolete trees; and compiling a freed copy again without waiting, which
keeps the compiles.

Measured, three pinned release builds a side, with issue 412's change
on the same branch: Havlak 289.89 ms on `master` against 264.28 ms, 8.8%
faster, the builds apart, no `reclaimed-id` invalidation left, and the
twenty-five sources' geometric mean 0.52% faster (execution.md, "What
keeping the copies' applications moved").

### Where

- `forget_freed_copies`, `heap/reclaim.rs`, `interpreter/reclaim.rs`
- [execution.md](../design/execution.md), "Speculation"
- [object-model.md](../design/object-model.md), "An application has two ids"

### Resolution

Fixed on the branch feature/copies-across-reclamation (pull request #23,
merged as `1ba6e578`; the work in `46e63533` and `78d7d495`). In step 1
of `Mutator::reclaim_ids` (`interpreter/reclaim.rs`), after the
applications the heap and the activations name are closed over their
superclass links and successors, a loop adds, for every live customized
copy whose key's receiver and entered application are live, every
application the copy relied on (`CopyDependencies::applications`),
closes those over in turn, and runs until no further key comes alive.
`jit::copied_applications` lists the copies' keys and dependencies by
guard. A copy never roots its own key, and a body's uncustomized copy
roots nothing. `forget_freed_copies` still frees every copy keyed on a
reclaimed id, and every uncustomized copy relying on one, as before.

Havlak's `Dictionary` copies, keyed by `IdentityDictionary`, now keep
the per-dictionary `IdentityEntry` application their type-case arms
test: the next dictionary finds it in the application cache under its
old id, and the copies run on. Havlak ran 8.8% faster (289.89 against
264.28 ms, builds apart) and the twenty-five sources' geometric mean
0.52% faster, by the final protocol with issue 412's change on the same
branch; those builds kept every application a copy named, its own key's
included, and a release run of the fixpoint counts the same for Havlak:
no copy invalidated, 5 traps, 2 retirements.

Tests: `a_copy_whose_key_lives_keeps_the_applications_it_relied_on`
(the kept application under its old id, no copy freed),
`a_copy_keyed_on_a_reclaimed_id_is_freed` (`tests/jit.rs`) and
`a_dead_module_with_optimized_code_is_reclaimed`
(`interpreter/reclaim.rs`). What stays: a copy keyed on a class made
per instance goes with its application, and a dropped module whose
class a live-keyed copy tested in a type-case stays until that copy is
freed. [execution.md](../design/execution.md), "Invalidation",
[object-model.md](../design/object-model.md), "An application has two
ids", and `r[vm.heap.id-reclaimed-only-when-unnamed]` describe it.

### Rationale

The cause traced above made "shield the hot copies" the fix: the
copies' keys were alive, only an application they tested died, and it
died only because no dictionary was alive at the moment of the
collection, though the program made the next one at once. Keeping what
a live copy relied on is the rule the collection already applied to
the code ids a copy inlined.

The user decided on 2026-12-07 first that a live copy keeps every
application it names. The branch's final review then found that a copy
rooting its own key keeps its own module alive -- the entered
application holds the mixin, whose tree holds the copy's body -- so
that a module loaded, optimized and dropped a thousand times left 2,096
mixin rows, 1,096 applications and 3,000 code ids against `master`'s
133, 134 and none, until the code zone filled. The user decided the same
day for the fixpoint: a copy roots what it relied on only once its key
lives without it, which keeps Havlak's gain, since `IdentityDictionary`
lives through `Som`'s class object, and reclaims a dropped module as
before.

Rejected: the application cache holding every application while its
mixin is current, which would undo the weak table of applications and
need a rule for obsolete trees; and compiling a freed copy again without
waiting, which keeps every compile and its cost.
