import Lean

/-!
# The trust check

What the kernel checked is what the model claims (`docs/design/formal-model.md`,
"Trust"). Three ways would make the two differ, and this program fails
naming every case of each:

- A constant of the model that depends on an axiom beyond Lean's
  standard three. A proof by `sorry` depends on `sorryAx`, and one by
  `native_decide` on an axiom of its own that stands for the compiled
  evaluation: both are claims the kernel never checked. Every constant
  is checked, not the theorems alone -- a definition or an instance whose
  value holds a proof by `native_decide`, a `Decidable` instance among
  them, carries the axiom as a theorem would -- and only the three are
  allowed, rather than those two refused, so that no new way of trusting
  more slips through.
- A constant of the model with `implemented_by` or `extern`: its
  compiled code is another function than the one the proofs speak of, so
  that `lex-file` and the differential run would run a lexer nothing
  proved. A compiled replacement goes through `@[csimp]`, a theorem that
  the two are equal, as `takeBytes_eq_takeBytesLoop` does. Only the
  `implemented_by` Lean generates for every inductive type's `ctorIdx`
  is allowed: the compiler's own reading of the index the definition
  computes, trusted as the compiler that runs every executable is.
- A file under `FormalModel/` that the root, `FormalModel.lean`, does not
  import: `lake build` builds only what the root reaches, so such a file
  is neither built nor checked here, while `cargo xtask spec` would still
  list its `-- spec:` declarations beside the rules they state.

It reads the compiled environment rather than running `#print axioms`
in a file, so that no declaration can escape by being left out of a
list, and selects the constants by the module that declares them rather
than by their names, so that a `private` one and one in another
namespace are checked too. An `example` never reaches the environment,
so a rule is stated by a named theorem. It runs in the formal model's
directory, where it finds `FormalModel/`.
-/

open Lean

namespace CheckAxioms

/-- The axioms every constant may depend on: Lean's standard three. -/
def standardAxioms : List Name := [``propext, ``Classical.choice, ``Quot.sound]

/-- The library whose modules are the model: `FormalModel` and every
module below it. -/
def modelLibrary : Name := `FormalModel

/-- The directory of the library's modules below its root, relative to
the formal model's directory. -/
def modelDirectory : System.FilePath := "FormalModel"

/-- Whether `module` is one of the model's. -/
def isModelModule (module : Name) : Bool :=
  modelLibrary.isPrefixOf module

/-- The constants the model's modules declare in `environment` --
theorems, definitions, instances, inductive types with their
constructors and recursors, and whatever the elaborator generated
beside them -- whatever their namespace, since a `private` one is
stored under a mangled name and a module may extend another namespace;
sorted by name so that the report reads alike on every run. -/
def modelConstants (environment : Environment) : Array Name :=
  let declaredByModel (name : Name) : Bool :=
    match environment.getModuleIdxFor? name with
    | some index => (environment.header.moduleNames[index.toNat]?).any isModelModule
    | none => false
  let constants := environment.constants.fold (init := #[]) fun found name _ =>
    if declaredByModel name then found.push name else found
  constants.qsort Name.lt

/-- How many of `constants` are theorems, for the report. -/
def theoremCount (environment : Environment) (constants : Array Name) : Nat :=
  constants.foldl (init := 0) fun count name =>
    match environment.find? name with
    | some (.thmInfo _) => count + 1
    | _ => count

/-- The axioms `declaration` depends on beyond the standard ones. -/
def nonstandardAxioms (declaration : Name) : CoreM (Array Name) := do
  let axioms ← collectAxioms declaration
  return axioms.filter (fun axiomName => !standardAxioms.contains axiomName)

/-- The axioms each constant met so far depends on. -/
abbrev AxiomCache := NameMap NameSet

/-- The axioms `constant` depends on, walking its type, its value and an
inductive type's constructors, every constant met once across the whole
walk. A constant met again while its own walk runs -- an inductive type
through its constructors -- answers nothing yet, so that a constant of
such a cycle may miss what its walk's first constant adds; the first
constant of every walk, met with nothing running, misses nothing. -/
partial def axiomsOf (environment : Environment) (constant : Name) :
    StateM AxiomCache NameSet := do
  if let some known := (← get).find? constant then return known
  modify (·.insert constant {})
  let (expressions, constructors, isAxiom) : List Expr × List Name × Bool :=
    match environment.find? constant with
    | some (.axiomInfo info) => ([info.type], [], true)
    | some (.defnInfo info) => ([info.type, info.value], [], false)
    | some (.thmInfo info) => ([info.type, info.value], [], false)
    | some (.opaqueInfo info) => ([info.type, info.value], [], false)
    | some (.inductInfo info) => ([info.type], info.ctors, false)
    | some (.ctorInfo info) => ([info.type], [], false)
    | some (.recInfo info) => ([info.type], [], false)
    | _ => ([], [], false)
  let mut found : NameSet := if isAxiom then ({} : NameSet).insert constant else {}
  for used in expressions.flatMap (·.getUsedConstants.toList) ++ constructors do
    found := found.append (← axiomsOf environment used)
  modify (·.insert constant found)
  return found

/-- Whether every one of `constants` depends on the standard axioms
only: one walk over all of them, each constant's dependencies walked
once. Every axiom a constant reaches is in the answer of the walk's
first constant that reaches it, so that a nonstandard axiom anywhere
makes the answer false. -/
def onlyStandardAxioms (environment : Environment) (constants : Array Name) : Bool :=
  let (answers, _) := (constants.mapM (axiomsOf environment)).run {}
  answers.all fun axioms => axioms.toList.all standardAxioms.contains

/-- Whether `declaration`'s `implemented_by` is the one Lean generates
for every inductive type: its `ctorIdx`, the index of a value's
constructor, computed by `ctorIdx._impl` from the value's
representation, which the compiler alone can read. -/
def isGeneratedImplementation (environment : Environment) (declaration implementation : Name) :
    Bool :=
  match declaration with
  | .str inductiveType "ctorIdx" =>
    (environment.find? inductiveType matches some (.inductInfo _)) &&
      implementation == declaration.str "_impl"
  | _ => false

/-- What makes `declaration`'s compiled code another function than the
one the kernel checked: an `implemented_by` that Lean did not generate,
or an `extern`. -/
def compiledReplacement (environment : Environment) (declaration : Name) : Option String :=
  match Compiler.getImplementedBy? environment declaration with
  | some implementation =>
    if isGeneratedImplementation environment declaration implementation then none
    else some s!"is implemented by {implementation}"
  | none => if isExtern environment declaration then some "is extern" else none

/-- The module a source file under `modelDirectory` declares:
`FormalModel/Lexical/Lexer.lean` is `FormalModel.Lexical.Lexer`. -/
def moduleOfFile (path : System.FilePath) : Name :=
  (path.withExtension "").components.foldl Name.mkStr Name.anonymous

/-- The modules of the `.lean` files under `modelDirectory` that the
environment, imported from the root, does not hold, sorted by name. -/
def unimportedModules (environment : Environment) : IO (Array Name) := do
  unless ← modelDirectory.isDir do
    throw (IO.userError s!"{modelDirectory} is no directory: run in the formal model's directory")
  let files ← modelDirectory.walkDir
  let modules := files.filter (·.extension == some "lean") |>.map moduleOfFile
  let imported := environment.header.moduleNames
  return (modules.filter (!imported.contains ·)).qsort Name.lt

end CheckAxioms

open CheckAxioms in
def main : IO UInt32 := do
  initSearchPath (← findSysroot)
  let environment ← importModules #[{ module := modelLibrary }] {}
  let constants := modelConstants environment
  let context : Core.Context := { fileName := "<check-axioms>", fileMap := default }
  let state : Core.State := { env := environment }
  -- the one walk decides; only where it finds a nonstandard axiom is
  -- each constant walked on its own, which names every one exactly
  let (axiomOffenders, _) ← if onlyStandardAxioms environment constants then pure (#[], state)
    else (constants.filterMapM fun declaration => do
      let axioms ← nonstandardAxioms declaration
      return if axioms.isEmpty then none else some (declaration, axioms)).toIO context state
  for (declaration, axioms) in axiomOffenders do
    IO.eprintln s!"{declaration} depends on {axioms.toList}"
  let replaced := constants.filterMap fun declaration =>
    (compiledReplacement environment declaration).map (declaration, ·)
  for (declaration, replacement) in replaced do
    IO.eprintln s!"{declaration} {replacement}: its compiled code is not the checked definition"
  let unimported ← unimportedModules environment
  for module in unimported do
    IO.eprintln s!"{module} is not imported by {modelLibrary}.lean: it is neither built nor checked"
  let theorems := theoremCount environment constants
  if axiomOffenders.isEmpty && replaced.isEmpty && unimported.isEmpty then
    IO.println s!"{constants.size} constants of the model, {theorems} of them theorems, depend on \
      the standard axioms only; none is implemented by other code, and the root imports every \
      module"
    return 0
  else
    IO.eprintln s!"{axiomOffenders.size} of {constants.size} constants of the model depend on \
      other axioms, {replaced.size} are implemented by other code, {unimported.size} modules are \
      not imported"
    return 1
