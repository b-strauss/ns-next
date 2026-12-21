---
name: lean-memory-budget
description: Use when adding to or changing a Lean module under formal-model/ — new theorems, examples, decide or rfl proofs over parser runs, case analyses on Derives, tactics or elaborator commands — before committing it, when a Lean file grows by more than a few declarations, or when the CI job "formal model" ends with "The runner has received a shutdown signal" or exit code 143.
---

# Lean's memory budget

## Overview

The CI job "formal model" builds the model on `ubuntu-latest`: 4 threads
and 16 GB of memory. Lake builds up to four modules at once, so their
peaks add up. A runner that runs out of memory is not shown as an error
in Lean. The job ends with "The runner has received a shutdown signal"
and exit code 143, in the middle of `lake build`, without naming a
module. The development machine has far more memory and passes the same
build.

**The budget: every module builds in at most 3 GB of private
memory.** The `lean` gate holds it: while its `lake build` runs,
`xtask/src/lean_memory.rs` samples each `lean` process's private
resident memory -- never the pages of the `.olean`s it maps, which the
four `lean`s share and the system can reclaim -- prints every module's
largest sample, the largest first, and fails naming each module over
3 GB. It measures
only what Lake rebuilt; a module Lake took unchanged was measured when it
was built. A module you add, or one your change grows, is therefore
measured by the gate of the commit that adds or grows it -- read the
figures it prints, not only its verdict, and act on a module nearing the
budget.

## Measuring

The gate measures a module only when Lake rebuilds it. To measure one
on its own -- a copy you are bisecting, or a module Lake would not
rebuild -- `measure.ps1`, next to this file, builds one or more files
one after another and samples the `lean` process's private working
set, as the gate does on Windows:

```powershell
pwsh .claude/skills/lean-memory-budget/measure.ps1 FormalModel/Grammar/Examples.lean
pwsh .claude/skills/lean-memory-budget/measure.ps1 (Get-ChildItem formal-model/FormalModel/Grammar/*.lean)
```

It runs from `formal-model/`'s parent or from inside it, needs the
module's imports built (`lake build` first), and prints each file's
peak in MB and its time. Measure no file while another build runs: the
script counts every `lean` process.

## What makes a module expensive

| Cause | Sign | Remedy |
|---|---|---|
| `cases` on `Derives` (about 350 constructors) or another wide inductive | Memory grows with every inversion | A case analysis per nonterminal, whose cases are its alternatives alone (`Derives.cases_<nonterminal>`, `Grammar/ExampleTactics.lean`), declared once and used by every inversion |
| One proof that closes every alternative's case at once | A single declaration takes gigabytes and many heartbeats | A lemma per alternative, declared by a command and named by the case's tag (`Derives.alternativeFits_<alternative>`, `Grammar/AbstractTotal.lean`) |
| Information trees and partial proofs of searches kept to the end of the module | Memory grows theorem after theorem and never falls | Run the search in a metavariable context of its own with information trees off, and close the goal with an auxiliary theorem: `prove_apart` (`FormalModel/ProveApart.lean`), around a search, an inversion or each atom of a group (`Grammar/ExampleTactics.lean`, `Lexical/GenerateSteps.lean`) |
| Theorems elaborated side by side (`Elab.async`) | The largest declarations' peaks add up | `set_option Elab.async false` at the top of the module, with a comment saying why; it costs time, not correctness |
| `decide` or `rfl` that evaluates a whole parser run in the kernel | A short example that takes a gigabyte | A smaller input that shows the same property, or a lemma about the step that decides it |
| `decide +kernel` over `∀ x ∈ list, ∀ y ∈ list, …` | One theorem of a few lines takes gigabytes | State it as a `List.all` Boolean `= true`, evaluated one group of the outer list at a time, each its own `decide +kernel`, and read it back with `List.all_eq_true` (`separatorBetween_joins`, `Lexical/GenerateProofs.lean`) |
| Writing the `.olean` of a module whose proofs are large | The gate's figure is a gigabyte above `measure.ps1`'s, the peak at the module's end | Split the module where its theorems fall apart (`Grammar/Examples.lean` and `NextExamples.lean`, `Lexical/GenerateSteps.lean` and `GenerateNumberSteps.lean`); `measure.ps1` writes no `.olean`, so read the gate's figure |

`native_decide` is never a remedy: `lake exe check-axioms` refuses it.
A raised `maxHeartbeats` hides the cost without lowering it. Raise it
only for a declaration you have measured, with a comment naming the
case that needs it.

## Splitting a module

Splitting helps only where memory accumulates over the file. One
declaration's peak stays the same in any file. A new module is imported
by `FormalModel.lean` (`check-axioms` refuses a file the root does not
import), named in `formal-model/README.md`, "The layout", and in
`docs/design/formal-model.md` where the old one was.

## Quick reference

| Situation | Do |
|---|---|
| A Lean file gained declarations | Run the `lean` gate and read its figure for the module |
| The `lean` gate names a module over 3 GB | Find the declaration by bisecting a copy under `.temp/` with `measure.ps1`, then apply the remedy for its cause |
| "formal model" ended with exit 143 or a shutdown signal | It ran out of memory: run the `lean` gate locally from a clean `formal-model/.lake/build` and fix every module it names; never re-run in the hope it passes |
| A subagent writes Lean | Its brief names this budget and the script |

## Common mistakes

- **Reading only the gate's verdict.** A module at 2.9 GB passes, and
  the next declaration takes it over. The figures show it coming.
- **Taking "nothing to measure" for a pass of every module.** The gate
  measures what Lake rebuilt; a module built earlier was judged then.
- **Taking the shutdown signal for an outage.** Two runs ending at the
  same module are memory, not GitHub.
- **Raising heartbeats or splitting files before measuring.** Neither
  lowers a declaration's peak. The cause decides the remedy.
