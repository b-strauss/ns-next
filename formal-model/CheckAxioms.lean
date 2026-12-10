import Lean
import FormalModel

/-!
# The trust check

Every theorem of the model depends on Lean's three standard axioms only
(`docs/design/formal-model.md`, "Trust"). A proof by `sorry` depends on
`sorryAx`, and one by `native_decide` on an axiom of its own that
stands for the compiled evaluation: both make a theorem a claim the
kernel never checked, so this program names every theorem that reaches
any other axiom and fails. Only the three are allowed, rather than those
two refused, so that no new way of trusting more slips through.

It reads the compiled environment rather than running `#print axioms`
in a file, so that no theorem can escape by being left out of a list,
and selects the theorems by the module that declares them rather than by
their names, so that a `private` one and one in another namespace are
checked too. An `example` never reaches the environment, so a rule is
stated by a named theorem.
-/

open Lean

namespace CheckAxioms

/-- The axioms every theorem may depend on: Lean's standard three. -/
def standardAxioms : List Name := [``propext, ``Classical.choice, ``Quot.sound]

/-- The library whose modules are the model: `FormalModel` and every
module below it. -/
def modelLibrary : Name := `FormalModel

/-- Whether `module` is one of the model's. -/
def isModelModule (module : Name) : Bool :=
  modelLibrary.isPrefixOf module

/-- The theorems the model's modules declare in `environment`, whatever
their namespace -- a `private` one is stored under a mangled name, and
a module may extend another namespace -- sorted by name so that the
report reads alike on every run. -/
def modelTheorems (environment : Environment) : Array Name :=
  let declaredByModel (name : Name) : Bool :=
    match environment.getModuleIdxFor? name with
    | some index => (environment.header.moduleNames[index.toNat]?).any isModelModule
    | none => false
  let theorems := environment.constants.fold (init := #[]) fun found name information =>
    match information with
    | .thmInfo _ => if declaredByModel name then found.push name else found
    | _ => found
  theorems.qsort Name.lt

/-- The axioms `declaration` depends on beyond the standard ones. -/
def nonstandardAxioms (declaration : Name) : CoreM (Array Name) := do
  let axioms ← collectAxioms declaration
  return axioms.filter (fun axiomName => !standardAxioms.contains axiomName)

end CheckAxioms

open CheckAxioms in
def main : IO UInt32 := do
  initSearchPath (← findSysroot)
  let environment ← importModules #[{ module := `FormalModel }] {}
  let theorems := modelTheorems environment
  let context : Core.Context := { fileName := "<check-axioms>", fileMap := default }
  let state : Core.State := { env := environment }
  let (offenders, _) ← (theorems.filterMapM fun declaration => do
      let axioms ← nonstandardAxioms declaration
      return if axioms.isEmpty then none else some (declaration, axioms)).toIO context state
  for (declaration, axioms) in offenders do
    IO.eprintln s!"{declaration} depends on {axioms.toList}"
  if offenders.isEmpty then
    IO.println s!"{theorems.size} theorems of the model depend on the standard axioms only"
    return 0
  else
    IO.eprintln s!"{offenders.size} of {theorems.size} theorems of the model depend on other axioms"
    return 1
