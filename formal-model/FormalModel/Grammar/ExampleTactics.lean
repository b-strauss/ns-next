import Lean
import FormalModel.Grammar.Conditions
import FormalModel.ProveApart

/-!
# The tactics of the grammar's examples

What the grammar's examples (`Examples.lean`, `NextExamples.lean`) are
proved with. A derivation is found by `derive_tree`, a depth-first
search over the constructors of `Derives`, `DerivesItems` and
`Matches`; a refusal by `refute_derivation`, which inverts every
derivation a hypothesis could be, a derivation of a nonterminal through
the nonterminal's own case analysis (`Derives.cases_<nonterminal>`,
declared here by `declare_derivation_cases`). Both are tactics only:
what they prove the kernel checks, and no theorem depends on how they
search. Each proves its goal apart (`proveApart`), so that what a
search or an inversion builds on the way is dropped once its proof is
found.
-/

namespace FormalModel.Grammar.Examples

open FormalModel.Grammar FormalModel.Lexical

/-! ## Writing trees -/

/-- A node with its children as a list. -/
def node (nonterminal : Nonterminal) (alternative : Nat) (children : List DerivationTree) :
    DerivationTree :=
  .node nonterminal alternative (.ofList children)

/-- A leaf. -/
def leaf (token : GrammarToken) : DerivationTree := .leaf token

/-- A tree whose nodes with a negative premise stand where no
derivation through the first alternative begins, `sites`, is placed
over the readings of any level (`Placed.of_premiseSites`). -/
theorem placed_of_premise_sites {level : Nat} {dialect : Dialect} {depth : Nat}
    {input : List GrammarToken} {tree : DerivationTree}
    {sites : List (Nonterminal × List GrammarToken)}
    (found : tree.premiseSites dialect input = some sites)
    (absent : ∀ site ∈ sites, ∀ after children,
      ¬ Derives dialect site.1 site.2 after (.node site.1 0 children)) :
    Placed (readingsBelow level) dialect depth input tree :=
  Placed.of_premiseSites (fun _ _ _ _ _ reading => readingsBelow_derives reading) tree input
    depth sites found absent

/-- A tree without a node with a negative premise, whose terminals the
input begins with, is placed. -/
theorem placed_without_premises {level : Nat} {dialect : Dialect} {depth : Nat}
    {input : List GrammarToken} {tree : DerivationTree}
    (found : tree.premiseSites dialect input = some []) :
    Placed (readingsBelow level) dialect depth input tree :=
  placed_of_premise_sites found (by simp)

/-- A derivation of the tree a search found is one of any tree equal to
it: the search builds its tree from the constructors, and an expected
tree is compared afterwards. -/
theorem Derives.of_found {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {found tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest found) (same : found = tree) :
    Derives dialect nonterminal input rest tree :=
  same ▸ derivation

/-! ## The search and the inversion -/

section Tactics

open Lean Meta Elab Tactic

/-- The name of a nonterminal's case analysis (`declare_derivation_cases`). -/
def derivationCasesName (nonterminal : Name) : Name :=
  .str ``Derives ("cases_" ++ nonterminal.getString!)

/-- Declares `Derives.cases_<nonterminal>`: a derivation of the
nonterminal is one of `alternatives`, its constructors, each case the
alternative's fields with an equation between each other index of the
derivation and the alternative's. The motive is a proposition. -/
def declareDerivationCases (nonterminal : Name) (alternatives : Array Name) : MetaM Unit := do
  -- the proof's assignments are dropped once it is declared
  let savedContext ← getMCtx
  let indexTypes ← forallTelescopeReducing (← getConstInfo ``Derives).type fun indices _ =>
    indices.mapM fun index => inferType index
  let otherIndices := #[(`dialect, indexTypes[0]!), (`input, indexTypes[2]!),
    (`rest, indexTypes[3]!), (`tree, indexTypes[4]!)]
  let type ← withLocalDecl `motive .implicit (mkSort .zero) fun motive =>
    withLocalDeclsDND otherIndices fun others => do
      let indices := #[others[0]!, mkConst nonterminal, others[1]!, others[2]!, others[3]!]
      withLocalDeclD `derivation (mkAppN (mkConst ``Derives) indices) fun derivation => do
        let mut caseDeclarations : Array (Name × Expr) := #[]
        for alternative in alternatives do
          let caseType ← forallTelescopeReducing (← getConstInfo alternative).type
            fun fields conclusion => do
              let mut body := motive
              for index in [4, 3, 2, 0] do
                body := mkForall `equal .default
                  (← mkEq indices[index]! (conclusion.getArg! index)) body
              mkForallFVars fields body
          caseDeclarations := caseDeclarations.push
            (.mkSimple ("case_" ++ alternative.getString!), caseType)
        withLocalDeclsDND caseDeclarations fun cases =>
          mkForallFVars (#[motive] ++ others ++ #[derivation] ++ cases) motive
  let proof ← mkFreshExprMVar type
  let (introduced, goal) ← proof.mvarId!.introNP (6 + alternatives.size)
  for subgoal in ← goal.cases introduced[5]! do
    subgoal.mvarId.withContext do
      let some alternative := subgoal.ctorName | throwError "a case without its alternative"
      let some case :=
          (← getLCtx).findFromUserName? (.mkSimple ("case_" ++ alternative.getString!))
        | throwError "no case for {alternative}"
      let mut value := mkAppN case.toExpr subgoal.fields
      for _ in [0:4] do
        let .forallE _ equation _ _ ← whnf (← inferType value)
          | throwError "no equation in the case for {alternative}"
        let some (_, left, _) := equation.eq?
          | throwError "no equation in the case for {alternative}"
        value := mkApp value (← mkEqRefl left)
      subgoal.mvarId.assign value
  addDecl <| .thmDecl {
    name := derivationCasesName nonterminal
    levelParams := []
    type
    value := ← instantiateMVars proof }
  setMCtx savedContext

/-- Declares, for every nonterminal, `Derives.cases_<nonterminal>`, a
derivation of the nonterminal as one of its alternatives. A refusal
inverts a derivation through it, so that the alternatives of every other
nonterminal, which a case analysis of `Derives` itself refutes again at
each inversion, are refuted once, here. -/
elab "declare_derivation_cases" : command => Command.liftTermElabM do
  let derivations := (← getConstInfoInduct ``Derives).ctors.toArray
  for nonterminal in (← getConstInfoInduct ``Nonterminal).ctors do
    let alternatives ← derivations.filterM fun derivation => do
      forallTelescopeReducing (← getConstInfo derivation).type fun _ conclusion =>
        return (← whnfR (conclusion.getArg! 1)).constName? == some nonterminal
    declareDerivationCases nonterminal alternatives

/-- Inverts a hypothesis by case analysis: a derivation of a nonterminal
through `Derives.cases_<nonterminal>`, whose cases are the nonterminal's
alternatives alone, and anything else by `cases`. -/
def invertHypothesis (goal : MVarId) (hypothesis : FVarId) : MetaM (List MVarId) :=
  goal.withContext do
    let hypothesisType ← whnfR (← instantiateMVars (← hypothesis.getType))
    let target ← goal.getType
    if hypothesisType.isAppOfArity ``Derives 5 && (← isProp target) then
      if let some nonterminal := (← whnfR (hypothesisType.getArg! 1)).constName? then
        let casesName := derivationCasesName nonterminal
        if (← getEnv).contains casesName then
          let elimination := mkAppN (mkConst casesName)
            #[target, hypothesisType.getArg! 0, hypothesisType.getArg! 2,
              hypothesisType.getArg! 3, hypothesisType.getArg! 4, mkFVar hypothesis]
          return ← (← goal.apply elimination).mapM fun case => do
            let (_, introduced) ← case.intros
            introduced.tryClear hypothesis
    return (← goal.cases hypothesis).toList.map (·.mvarId)

/-- The constructors to try for a goal, in order. -/
def derivationSteps (goalType : Expr) : MetaM (List (TacticM Unit)) := do
  let applyNamed (name : Name) : TacticM Unit := do
    let goal ← getMainGoal
    let newGoals ← goal.apply (← mkConstWithFreshMVarLevels name)
    replaceMainGoal newGoals
  match goalType.getAppFn.constName? with
  | some ``Derives =>
    -- the alternatives of the goal's nonterminal
    let nonterminal := (← whnfR (goalType.getArg! 1)).constName?
    let info ← getConstInfoInduct ``Derives
    let mut alternatives : List Name := []
    for constructor in info.ctors do
      let concluded ← forallTelescopeReducing (← getConstInfo constructor).type
        fun _ conclusion => return (conclusion.getArg! 1).constName?
      if concluded == nonterminal then alternatives := alternatives ++ [constructor]
    return alternatives.map applyNamed
  | some ``DerivesItems =>
    let items := goalType.getArg! 1
    let items ← whnf items
    match items.getAppFn.constName?, items.getAppNumArgs with
    | some ``List.nil, _ => return [applyNamed ``DerivesItems.done]
    | some ``List.cons, _ =>
      let first ← whnf (items.getArg! 1)
      match first.getAppFn.constName? with
      | some ``Item.terminal => return [applyNamed ``DerivesItems.terminal]
      | some ``Item.symbol => return [applyNamed ``DerivesItems.symbol]
      | some ``Item.optional =>
        return [applyNamed ``DerivesItems.optionalPresent, applyNamed ``DerivesItems.optionalAbsent]
      | some ``Item.many =>
        return [applyNamed ``DerivesItems.manyMore, applyNamed ``DerivesItems.manyDone]
      | some ``Item.choice =>
        return [applyNamed ``DerivesItems.choiceFirst, applyNamed ``DerivesItems.choiceLater]
      | some ``Item.touching => return [applyNamed ``DerivesItems.touching]
      | _ => return []
    | _, _ => return []
  | some ``Matches =>
    return [applyNamed ``Matches.whole, applyNamed ``Matches.closingAngleSplit,
      applyNamed ``Matches.expectedBarSplit]
  | some ``Eq =>
    let left := goalType.getArg! 1
    match left.getAppFn.constName? with
    | some ``splitClosingAngle | some ``splitDoubleBar =>
      -- a split: the known split of the same token, compared syntactically,
      -- since unfolding a split runs the lexer
      let mut steps : List (TacticM Unit) := []
      for declaration in (← getLCtx) do
        let known ← instantiateMVars declaration.type
        if known.isAppOf ``Eq && known.getArg! 1 == left then
          steps := steps ++ [do replaceMainGoal (← (← getMainGoal).apply declaration.toExpr)]
      return steps
    | _ => return [do evalTactic (← `(tactic| rfl))]
  | _ => return [do evalTactic (← `(tactic| first | assumption | solve_by_elim only [*]))]

/-- Depth-first search for a derivation, at most `fuel` steps deep. -/
def searchDerivation : Nat → TacticM Bool
  | 0 => return false
  | fuel + 1 => do
    match ← getUnsolvedGoals with
    | [] => return true
    | goal :: _ =>
      let goalType ← goal.withContext do whnfR (← instantiateMVars (← goal.getType))
      let steps ← goal.withContext (derivationSteps goalType)
      for step in steps do
        let saved ← saveState
        try
          step
          if ← searchDerivation fuel then return true
        catch error =>
          if error.isRuntime then throw error
        saved.restore
      return false

/-- Proves a goal `Derives dialect nonterminal input rest tree` by
searching for its derivation: the tree the search finds must be `tree`. -/
elab "derive_tree" : tactic => do
  proveApart (← getMainGoal) do
    evalTactic (← `(tactic| apply Derives.of_found))
    unless ← searchDerivation 100000 do throwError "no derivation found"

/-- The priority of a hypothesis for inversion: equations first, then
terminals, then items, then derivations; none for the others. -/
def inversionPriority (hypothesisType : Expr) : Option Nat :=
  let concrete (index : Nat) : Bool :=
    let input := hypothesisType.getArg! index
    !input.hasFVar && !input.hasMVar
  match hypothesisType.getAppFn.constName? with
  | some ``Eq => some 0
  | some ``Matches => if concrete 2 then some 1 else none
  | some ``DerivesItems => if concrete 2 then some 2 else none
  | some ``Derives => if concrete 2 then some 3 else none
  | _ => none

/-- Whether an equation states a split, which the case analysis cannot
decide but a known split rewrites. -/
def isSplitEquation (hypothesisType : Expr) : Bool :=
  match hypothesisType.getAppFn.constName? with
  | some ``Eq =>
    match (hypothesisType.getArg! 1).getAppFn.constName? with
    | some ``splitClosingAngle => true
    | some ``splitDoubleBar => true
    | _ => false
  | _ => false

/-- Inverts one hypothesis of the main goal: an equation by case
analysis, or by rewriting with a known split first; a terminal, an item
list or a derivation by case analysis. Answers whether it changed
anything. -/
def invertOnce : TacticM Bool := do
  let goal ← getMainGoal
  goal.withContext do
    let mut candidates : Array (Nat × FVarId × Bool) := #[]
    for declaration in (← getLCtx) do
      if declaration.isImplementationDetail then continue
      let hypothesisType ← whnfR (← instantiateMVars declaration.type)
      if let some priority := inversionPriority hypothesisType then
        candidates := candidates.push
          (priority, declaration.fvarId, isSplitEquation hypothesisType)
    let sorted := candidates.qsort (fun first second => first.1 < second.1)
    for (_, hypothesis, split) in sorted do
      let saved ← saveState
      try
        replaceMainGoal (← invertHypothesis goal hypothesis)
        return true
      catch _ =>
        saved.restore
      unless split do continue
      -- a split the case analysis cannot decide, since deciding it runs the
      -- lexer: the known split of the same token, compared syntactically,
      -- rewrites it into an equation between two answers
      let saved ← saveState
      try
        let hypothesisType ← instantiateMVars (← hypothesis.getType)
        let left := hypothesisType.getArg! 1
        for declaration in (← getLCtx) do
          let known ← instantiateMVars declaration.type
          unless known.isAppOf ``Eq && known.getArg! 1 == left &&
              declaration.fvarId != hypothesis do continue
          let proof ← mkEqTrans (← mkEqSymm declaration.toExpr) (mkFVar hypothesis)
          let asserted ← goal.assert `knownSplit (← inferType proof) proof
          let (rewritten, introduced) ← asserted.intro1P
          let cleared ← introduced.tryClear hypothesis
          let subgoals ← cleared.cases rewritten
          replaceMainGoal (subgoals.map (·.mvarId)).toList
          return true
      catch _ =>
        saved.restore
    return false

/-- Inverts hypotheses until every goal is closed or no inversion applies. -/
def invertAll : Nat → TacticM Unit
  | 0 => throwError "out of fuel"
  | fuel + 1 => do
    let goals ← getUnsolvedGoals
    match goals with
    | [] => return
    | goal :: others =>
      setGoals [goal]
      if ← invertOnce then
        let produced ← getUnsolvedGoals
        setGoals (produced ++ others)
        invertAll fuel
      else
        -- what is left is a goal about the derivations that remain, which
        -- holds by evaluation
        try
          evalTactic (← `(tactic| first | rfl | exact Or.inl rfl | exact Or.inr rfl))
        catch _ =>
          throwError "no inversion applies to{indentExpr (← goal.getType)}"
        setGoals others
        invertAll fuel

/-- Refutes the hypotheses `Derives …` of the goal by inverting every
derivation they could be, closing what is left by evaluation. -/
elab "refute_derivation" : tactic => do
  for goal in ← getUnsolvedGoals do
    proveApart goal (invertAll 100000)

end Tactics

declare_derivation_cases

end FormalModel.Grammar.Examples
