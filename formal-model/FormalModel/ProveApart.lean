import Lean

/-!
# Proving a goal apart

A tactic that computes a large proof -- a search, an inversion, a
simplification unfolding a scanner over concrete characters -- leaves
the partial proofs of every step in the metavariable context, and the
theorem's information trees keep that context alive until the module
ends, so that a module's memory grows with every such theorem
(`docs/design/formal-model.md`, "The project and its gate").
`proveApart` runs a tactic in a metavariable context of its own,
without information trees, and closes the goal by the proof as an
auxiliary theorem, so that all of it is dropped once the proof is
found; `prove_apart` is the tactic. What the kernel checks is the same
proof.
-/

namespace FormalModel

open Lean Meta Elab Tactic

/-- Proves `goal` by `tactic` in a metavariable context of its own,
without information trees, and closes it by the proof as an auxiliary
theorem: the context's assignments, the partial proofs of every step,
which the theorem's information would keep alive until the module
ends, are dropped once the proof is found. Any other goal is left as it
was. -/
def proveApart (goal : MVarId) (tactic : TacticM Unit) : TacticM Unit := do
  let others := (← getGoals).filter (· != goal)
  goal.withContext do
    let type ← instantiateMVars (← goal.getType)
    -- only the metavariable context is put back: the declarations the
    -- tactic added, such as the lemmas `simp` derives from hypotheses,
    -- stay, since the proof names them
    let savedContext ← getMCtx
    let value ← withEnableInfoTree false do
      let proof ← mkFreshExprSyntheticOpaqueMVar type
      setGoals [proof.mvarId!]
      tactic
      unless (← getUnsolvedGoals).isEmpty do throwError "the proof left goals"
      instantiateMVars proof
    setMCtx savedContext
    if value.hasMVar then throwError "the proof left metavariables"
    goal.assign (← mkAuxTheorem type value)
  setGoals others

/-- Proves the main goal by the tactics apart (`proveApart`). -/
elab "prove_apart " tactics:tacticSeq : tactic => do
  proveApart (← getMainGoal) (evalTactic tactics)

end FormalModel
