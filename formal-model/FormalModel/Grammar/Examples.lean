import Lean
import FormalModel.Grammar.Conditions

/-!
# The grammar's examples

The texts the book's grammar decides by its PEG points and its splits
(`docs/design/formal-model.md`, "The grammar as a declarative relation"),
each a named theorem: a valid text with its tree, or a refused one with
the derivations it lacks. Each text's terminals are written out as
`tokensOf` reads them from `lex`'s pieces; the splits a text needs are
proved by evaluation (`decide +kernel`), since deciding one runs the
lexer.

A derivation is found by `derive_tree`, a depth-first search over the
constructors of `Derives`, `DerivesItems` and `Matches`; a refusal by
`refute_derivation`, which inverts every derivation a hypothesis could
be, a derivation of a nonterminal through the nonterminal's own case
analysis (`Derives.cases_<nonterminal>`, `declare_derivation_cases`).
Both are tactics only: what they prove the kernel checks, and no
theorem here depends on how they search. Each states its proof as an
auxiliary theorem (`proveApart`), so that what a search or an inversion
builds on the way is dropped once its proof is found.
-/

-- Each theorem is elaborated after the one before it, never beside it:
-- a search's or an inversion's peak of memory, about a gigabyte for the
-- largest texts, would otherwise add up over the theorems elaborated at
-- once.
set_option Elab.async false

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

/-- Proves `goal` by `tactic` in a metavariable context of its own,
without information trees, and closes it by the proof as an auxiliary
theorem: the context's assignments, the partial proofs of every step of
a search or an inversion, which the theorem's information would keep
alive until the module ends, are dropped once the proof is found. Any
other goal is left as it was. -/
def proveApart (goal : MVarId) (tactic : TacticM Unit) : TacticM Unit := do
  let others := (← getGoals).filter (· != goal)
  goal.withContext do
    let type ← instantiateMVars (← goal.getType)
    let saved ← saveState
    let value ← withEnableInfoTree false do
      let proof ← mkFreshExprSyntheticOpaqueMVar type
      setGoals [proof.mvarId!]
      tactic
      unless (← getUnsolvedGoals).isEmpty do throwError "the proof left goals"
      instantiateMVars proof
    saved.restore
    if value.hasMVar then throwError "the proof left metavariables"
    goal.assign (← mkAuxTheorem type value)
  setGoals others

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

/-! ## The texts -/

/-- The terminals of `lazy public = 1.`. -/
def lazyPublicTokens : List GrammarToken :=
  [⟨.identifier, "lazy", 0, 4, false⟩,
    ⟨.publicWord, "public", 5, 11, false⟩,
    ⟨.equals, "=", 12, 13, false⟩,
    ⟨.decimalNumber, "1", 14, 15, false⟩,
    ⟨.dot, ".", 15, 16, true⟩,
    ⟨.endOfInput, "", 16, 16, true⟩]

/-- The terminals of `| public |`. -/
def barPublicBarTokens : List GrammarToken :=
  [⟨.bar, "|", 0, 1, false⟩,
    ⟨.publicWord, "public", 2, 8, false⟩,
    ⟨.bar, "|", 9, 10, false⟩,
    ⟨.endOfInput, "", 10, 10, true⟩]

/-- The terminals of `public = ( ^1 )`. -/
def publicMethodTokens : List GrammarToken :=
  [⟨.publicWord, "public", 0, 6, false⟩,
    ⟨.equals, "=", 7, 8, false⟩,
    ⟨.leftParenthesis, "(", 9, 10, false⟩,
    ⟨.caret, "^", 11, 12, false⟩,
    ⟨.decimalNumber, "1", 12, 13, true⟩,
    ⟨.rightParenthesis, ")", 14, 15, false⟩,
    ⟨.endOfInput, "", 15, 15, true⟩]

/-- The terminals of `class where { T :: receiverType } = ( ^1 )`. -/
def classWhereMethodTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩,
    ⟨.identifier, "where", 6, 11, false⟩,
    ⟨.leftBrace, "{", 12, 13, false⟩,
    ⟨.identifier, "T", 14, 15, false⟩,
    ⟨.colon, ":", 16, 17, false⟩,
    ⟨.colon, ":", 17, 18, true⟩,
    ⟨.identifier, "receiverType", 19, 31, false⟩,
    ⟨.rightBrace, "}", 32, 33, false⟩,
    ⟨.equals, "=", 34, 35, false⟩,
    ⟨.leftParenthesis, "(", 36, 37, false⟩,
    ⟨.caret, "^", 38, 39, false⟩,
    ⟨.decimalNumber, "1", 39, 40, true⟩,
    ⟨.rightParenthesis, ")", 41, 42, false⟩,
    ⟨.endOfInput, "", 42, 42, true⟩]

/-- The terminals of `public class where { T :: receiverType } = ( ^1 )`. -/
def publicClassWhereMethodTokens : List GrammarToken :=
  [⟨.publicWord, "public", 0, 6, false⟩,
    ⟨.classWord, "class", 7, 12, false⟩,
    ⟨.identifier, "where", 13, 18, false⟩,
    ⟨.leftBrace, "{", 19, 20, false⟩,
    ⟨.identifier, "T", 21, 22, false⟩,
    ⟨.colon, ":", 23, 24, false⟩,
    ⟨.colon, ":", 24, 25, true⟩,
    ⟨.identifier, "receiverType", 26, 38, false⟩,
    ⟨.rightBrace, "}", 39, 40, false⟩,
    ⟨.equals, "=", 41, 42, false⟩,
    ⟨.leftParenthesis, "(", 43, 44, false⟩,
    ⟨.caret, "^", 45, 46, false⟩,
    ⟨.decimalNumber, "1", 46, 47, true⟩,
    ⟨.rightParenthesis, ")", 48, 49, false⟩,
    ⟨.endOfInput, "", 49, 49, true⟩]

/-- The terminals of `[:x | || x + 1]`. -/
def blockDoubleBarTokens : List GrammarToken :=
  [⟨.leftBracket, "[", 0, 1, false⟩,
    ⟨.colon, ":", 1, 2, true⟩,
    ⟨.identifier, "x", 2, 3, true⟩,
    ⟨.bar, "|", 4, 5, false⟩,
    ⟨.doubleBar, "||", 6, 8, false⟩,
    ⟨.identifier, "x", 9, 10, false⟩,
    ⟨.binarySelector, "+", 11, 12, false⟩,
    ⟨.decimalNumber, "1", 13, 14, false⟩,
    ⟨.rightBracket, "]", 14, 15, true⟩,
    ⟨.endOfInput, "", 15, 15, true⟩]

/-- The terminals of `class Pair = other = Object new () ()`. -/
def classPairTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩,
    ⟨.identifier, "Pair", 6, 10, false⟩,
    ⟨.equals, "=", 11, 12, false⟩,
    ⟨.identifier, "other", 13, 18, false⟩,
    ⟨.equals, "=", 19, 20, false⟩,
    ⟨.identifier, "Object", 21, 27, false⟩,
    ⟨.identifier, "new", 28, 31, false⟩,
    ⟨.leftParenthesis, "(", 32, 33, false⟩,
    ⟨.rightParenthesis, ")", 33, 34, true⟩,
    ⟨.leftParenthesis, "(", 35, 36, false⟩,
    ⟨.rightParenthesis, ")", 36, 37, true⟩,
    ⟨.endOfInput, "", 37, 37, true⟩]

/-- The terminals of `class A = p = S foo bar () ()`. -/
def classSuperclassSendTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩,
    ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.equals, "=", 8, 9, false⟩,
    ⟨.identifier, "p", 10, 11, false⟩,
    ⟨.equals, "=", 12, 13, false⟩,
    ⟨.identifier, "S", 14, 15, false⟩,
    ⟨.identifier, "foo", 16, 19, false⟩,
    ⟨.identifier, "bar", 20, 23, false⟩,
    ⟨.leftParenthesis, "(", 24, 25, false⟩,
    ⟨.rightParenthesis, ")", 25, 26, true⟩,
    ⟨.leftParenthesis, "(", 27, 28, false⟩,
    ⟨.rightParenthesis, ")", 28, 29, true⟩,
    ⟨.endOfInput, "", 29, 29, true⟩]

/-- The terminals of `Object new foo () ()`. -/
def superclassTwoMessagesTokens : List GrammarToken :=
  [⟨.identifier, "Object", 0, 6, false⟩,
    ⟨.identifier, "new", 7, 10, false⟩,
    ⟨.identifier, "foo", 11, 14, false⟩,
    ⟨.leftParenthesis, "(", 15, 16, false⟩,
    ⟨.rightParenthesis, ")", 16, 17, true⟩,
    ⟨.leftParenthesis, "(", 18, 19, false⟩,
    ⟨.rightParenthesis, ")", 19, 20, true⟩,
    ⟨.endOfInput, "", 20, 20, true⟩]

/-- The terminals of `| count <Integer>| count`. -/
def temporaryTypedTokens : List GrammarToken :=
  [⟨.bar, "|", 0, 1, false⟩,
    ⟨.identifier, "count", 2, 7, false⟩,
    ⟨.lessThan, "<", 8, 9, false⟩,
    ⟨.identifier, "Integer", 9, 16, true⟩,
    ⟨.binarySelector, ">|", 16, 18, true⟩,
    ⟨.identifier, "count", 19, 24, false⟩,
    ⟨.endOfInput, "", 24, 24, true⟩]

/-- The terminals of `[:count <Integer>| count]`. -/
def blockParameterTypedTokens : List GrammarToken :=
  [⟨.leftBracket, "[", 0, 1, false⟩,
    ⟨.colon, ":", 1, 2, true⟩,
    ⟨.identifier, "count", 2, 7, true⟩,
    ⟨.lessThan, "<", 8, 9, false⟩,
    ⟨.identifier, "Integer", 9, 16, true⟩,
    ⟨.binarySelector, ">|", 16, 18, true⟩,
    ⟨.identifier, "count", 19, 24, false⟩,
    ⟨.rightBracket, "]", 24, 25, true⟩,
    ⟨.endOfInput, "", 25, 25, true⟩]

/-- The terminals of `| count <Integer>= 1. |`. -/
def temporaryTypedInitializedTokens : List GrammarToken :=
  [⟨.bar, "|", 0, 1, false⟩,
    ⟨.identifier, "count", 2, 7, false⟩,
    ⟨.lessThan, "<", 8, 9, false⟩,
    ⟨.identifier, "Integer", 9, 16, true⟩,
    ⟨.binarySelector, ">=", 16, 18, true⟩,
    ⟨.decimalNumber, "1", 19, 20, false⟩,
    ⟨.dot, ".", 20, 21, true⟩,
    ⟨.bar, "|", 22, 23, false⟩,
    ⟨.endOfInput, "", 23, 23, true⟩]

/-- The terminals of `|| a <A>||`. -/
def simultaneousTypedTokens : List GrammarToken :=
  [⟨.doubleBar, "||", 0, 2, false⟩,
    ⟨.identifier, "a", 3, 4, false⟩,
    ⟨.lessThan, "<", 5, 6, false⟩,
    ⟨.identifier, "A", 6, 7, true⟩,
    ⟨.binarySelector, ">||", 7, 10, true⟩,
    ⟨.endOfInput, "", 10, 10, true⟩]

/-- The terminals of `run ^<Integer>= ( ^1 )`. -/
def returnTypeMethodTokens : List GrammarToken :=
  [⟨.identifier, "run", 0, 3, false⟩,
    ⟨.caret, "^", 4, 5, false⟩,
    ⟨.lessThan, "<", 5, 6, true⟩,
    ⟨.identifier, "Integer", 6, 13, true⟩,
    ⟨.binarySelector, ">=", 13, 15, true⟩,
    ⟨.leftParenthesis, "(", 16, 17, false⟩,
    ⟨.caret, "^", 18, 19, false⟩,
    ⟨.decimalNumber, "1", 19, 20, true⟩,
    ⟨.rightParenthesis, ")", 21, 22, false⟩,
    ⟨.endOfInput, "", 22, 22, true⟩]

/-- The terminals of `<x: <y: 1>>`. -/
def patternTwoDeepTokens : List GrammarToken :=
  [⟨.lessThan, "<", 0, 1, false⟩,
    ⟨.keyword, "x:", 1, 3, true⟩,
    ⟨.lessThan, "<", 4, 5, false⟩,
    ⟨.keyword, "y:", 5, 7, true⟩,
    ⟨.decimalNumber, "1", 8, 9, false⟩,
    ⟨.binarySelector, ">>", 9, 11, true⟩,
    ⟨.endOfInput, "", 11, 11, true⟩]

/-- The terminals of `<x: <y: <z: 1>>>`. -/
def patternThreeDeepTokens : List GrammarToken :=
  [⟨.lessThan, "<", 0, 1, false⟩,
    ⟨.keyword, "x:", 1, 3, true⟩,
    ⟨.lessThan, "<", 4, 5, false⟩,
    ⟨.keyword, "y:", 5, 7, true⟩,
    ⟨.lessThan, "<", 8, 9, false⟩,
    ⟨.keyword, "z:", 9, 11, true⟩,
    ⟨.decimalNumber, "1", 12, 13, false⟩,
    ⟨.binarySelector, ">>>", 13, 16, true⟩,
    ⟨.endOfInput, "", 16, 16, true⟩]

/-- The terminals of `a >| b`. -/
def sendGreaterBarTokens : List GrammarToken :=
  [⟨.identifier, "a", 0, 1, false⟩,
    ⟨.binarySelector, ">|", 2, 4, false⟩,
    ⟨.identifier, "b", 5, 6, false⟩,
    ⟨.endOfInput, "", 6, 6, true⟩]

/-- The terminals of `a >= b`. -/
def sendGreaterEqualsTokens : List GrammarToken :=
  [⟨.identifier, "a", 0, 1, false⟩,
    ⟨.binarySelector, ">=", 2, 4, false⟩,
    ⟨.identifier, "b", 5, 6, false⟩,
    ⟨.endOfInput, "", 6, 6, true⟩]

/-- The terminals of `class A = p = outer[T] B () ()`. -/
def outerTypedSuperclassTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩,
    ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.equals, "=", 8, 9, false⟩,
    ⟨.identifier, "p", 10, 11, false⟩,
    ⟨.equals, "=", 12, 13, false⟩,
    ⟨.identifier, "outer", 14, 19, false⟩,
    ⟨.leftBracket, "[", 19, 20, true⟩,
    ⟨.identifier, "T", 20, 21, true⟩,
    ⟨.rightBracket, "]", 21, 22, true⟩,
    ⟨.identifier, "B", 23, 24, false⟩,
    ⟨.leftParenthesis, "(", 25, 26, false⟩,
    ⟨.rightParenthesis, ")", 26, 27, true⟩,
    ⟨.leftParenthesis, "(", 28, 29, false⟩,
    ⟨.rightParenthesis, ")", 29, 30, true⟩,
    ⟨.endOfInput, "", 30, 30, true⟩]

/-- The terminals of `super foo; bar`. -/
def superCascadeTokens : List GrammarToken :=
  [⟨.identifier, "super", 0, 5, false⟩,
    ⟨.identifier, "foo", 6, 9, false⟩,
    ⟨.semicolon, ";", 9, 10, true⟩,
    ⟨.identifier, "bar", 11, 14, false⟩,
    ⟨.endOfInput, "", 14, 14, true⟩]

/-- The terminals of `outer A foo; bar`. -/
def outerCascadeTokens : List GrammarToken :=
  [⟨.identifier, "outer", 0, 5, false⟩,
    ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.identifier, "foo", 8, 11, false⟩,
    ⟨.semicolon, ";", 11, 12, true⟩,
    ⟨.identifier, "bar", 13, 16, false⟩,
    ⟨.endOfInput, "", 16, 16, true⟩]

/-- The terminals of `outer A; bar`. -/
def outerAloneCascadeTokens : List GrammarToken :=
  [⟨.identifier, "outer", 0, 5, false⟩,
    ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.semicolon, ";", 7, 8, true⟩,
    ⟨.identifier, "bar", 9, 12, false⟩,
    ⟨.endOfInput, "", 12, 12, true⟩]

/-- The terminals of `class A = Object new foo () ()`. -/
def classTwoMessagesTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩,
    ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.equals, "=", 8, 9, false⟩,
    ⟨.identifier, "Object", 10, 16, false⟩,
    ⟨.identifier, "new", 17, 20, false⟩,
    ⟨.identifier, "foo", 21, 24, false⟩,
    ⟨.leftParenthesis, "(", 25, 26, false⟩,
    ⟨.rightParenthesis, ")", 26, 27, true⟩,
    ⟨.leftParenthesis, "(", 28, 29, false⟩,
    ⟨.rightParenthesis, ")", 29, 30, true⟩,
    ⟨.endOfInput, "", 30, 30, true⟩]

/-- The terminals of `super <-:`. -/
def superEventualTokens : List GrammarToken :=
  [⟨.identifier, "super", 0, 5, false⟩,
    ⟨.eventualSendOperator, "<-:", 6, 9, false⟩,
    ⟨.endOfInput, "", 9, 9, true⟩]

/-! ## The splits the texts need -/

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleBarAtSixteen :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">|", 16, 18, true⟩ =
      some (⟨.greaterThan, ">", 16, 17, true⟩, [⟨.bar, "|", 17, 18, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleEqualsAtSixteen :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">=", 16, 18, true⟩ =
      some (⟨.greaterThan, ">", 16, 17, true⟩, [⟨.equals, "=", 17, 18, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.vertical-bar
theorem doubleBarAtSix :
    splitDoubleBar .newspeak3 ⟨.doubleBar, "||", 6, 8, false⟩ =
      some (⟨.bar, "|", 6, 7, false⟩, [⟨.bar, "|", 7, 8, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.vertical-bar
theorem doubleBarAtZero :
    splitDoubleBar .newspeak3 ⟨.doubleBar, "||", 0, 2, false⟩ =
      some (⟨.bar, "|", 0, 1, false⟩, [⟨.bar, "|", 1, 2, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleDoubleBarAtSeven :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">||", 7, 10, true⟩ =
      some (⟨.greaterThan, ">", 7, 8, true⟩, [⟨.doubleBar, "||", 8, 10, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.vertical-bar
theorem doubleBarAtEight :
    splitDoubleBar .newspeak3 ⟨.doubleBar, "||", 8, 10, true⟩ =
      some (⟨.bar, "|", 8, 9, true⟩, [⟨.bar, "|", 9, 10, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleEqualsAtThirteen :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">=", 13, 15, true⟩ =
      some (⟨.greaterThan, ">", 13, 14, true⟩, [⟨.equals, "=", 14, 15, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleAngleAtNine :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">>", 9, 11, true⟩ =
      some (⟨.greaterThan, ">", 9, 10, true⟩, [⟨.greaterThan, ">", 10, 11, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleAngleAngleAtThirteen :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">>>", 13, 16, true⟩ =
      some (⟨.greaterThan, ">", 13, 14, true⟩, [⟨.binarySelector, ">>", 14, 16, true⟩]) := by
  decide +kernel

/-- A split the texts need, Newspeak3's, decided by evaluation. -/
-- spec: syntax.closing-angle
theorem angleAngleAtFourteen :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">>", 14, 16, true⟩ =
      some (⟨.greaterThan, ">", 14, 15, true⟩, [⟨.greaterThan, ">", 15, 16, true⟩]) := by
  decide +kernel

/-- Brings every split the texts need into the context, where the search
and the inversion find them. -/
macro "use_splits" : tactic => `(tactic| (
    have := angleBarAtSixteen
    have := angleEqualsAtSixteen
    have := doubleBarAtSix
    have := doubleBarAtZero
    have := angleDoubleBarAtSeven
    have := doubleBarAtEight
    have := angleEqualsAtThirteen
    have := angleAngleAtNine
    have := angleAngleAngleAtThirteen
    have := angleAngleAtFourteen))

/-! ## The trees -/

/-- The tree of `[:x | || x + 1]`. -/
def blockDoubleBarTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 3 [
            node .block 0 [
              leaf ⟨.leftBracket, "[", 0, 1, false⟩,
              leaf ⟨.colon, ":", 1, 2, true⟩,
              node .parameter 0 [
                leaf ⟨.identifier, "x", 2, 3, true⟩],
              leaf ⟨.bar, "|", 4, 5, false⟩,
              node .codeBody 0 [
                node .slotSection 1 [
                  leaf ⟨.bar, "|", 6, 7, false⟩,
                  leaf ⟨.bar, "|", 7, 8, true⟩],
                node .statements 1 [
                  node .expression 0 [
                    node .sendExpression 1 [
                      node .primary 0 [
                        leaf ⟨.identifier, "x", 9, 10, false⟩],
                      node .messages 1 [
                        node .binaryMessage 0 [
                          node .binaryOperator 0 [
                            leaf ⟨.binarySelector, "+", 11, 12, false⟩],
                          node .primary 2 [
                            node .literal 0 [
                              node .number 0 [
                                leaf ⟨.decimalNumber, "1", 13, 14, false⟩]]]]]]]]],
              leaf ⟨.rightBracket, "]", 14, 15, true⟩]]]]]]

/-- The declaration of `class Pair = other = Object new () ()`, read with
its factory. -/
def classPairDeclaration : DerivationTree :=
  node .classDeclaration 0 [
    leaf ⟨.classWord, "class", 0, 5, false⟩,
    leaf ⟨.identifier, "Pair", 6, 10, false⟩,
    node .messagePattern 0 [
      node .binaryPattern 0 [
        node .binaryOperator 1 [
          leaf ⟨.equals, "=", 11, 12, false⟩],
        node .parameter 0 [
          leaf ⟨.identifier, "other", 13, 18, false⟩]]],
    leaf ⟨.equals, "=", 19, 20, false⟩,
    node .inheritanceListAndOrBody 1 [
      node .inheritanceClause 1 [
        leaf ⟨.identifier, "Object", 21, 27, false⟩,
        node .message 0 [
          leaf ⟨.identifier, "new", 28, 31, false⟩]],
      node .classBody 0 [
        leaf ⟨.leftParenthesis, "(", 32, 33, false⟩,
        node .classHeader 0 [],
        leaf ⟨.rightParenthesis, ")", 33, 34, true⟩,
        leaf ⟨.leftParenthesis, "(", 35, 36, false⟩,
        node .instanceSide 0 [],
        leaf ⟨.rightParenthesis, ")", 36, 37, true⟩]]]

/-- The tree of `class Pair = other = Object new () ()`. -/
def classPairTree : DerivationTree :=
  node .compilationUnit 0 [classPairDeclaration]

/-- The tree of `class A = p = S foo bar () ()`. -/
def classSuperclassSendTree : DerivationTree :=
  node .compilationUnit 0 [
    node .classDeclaration 1 [
      leaf ⟨.classWord, "class", 0, 5, false⟩,
      leaf ⟨.identifier, "A", 6, 7, false⟩,
      leaf ⟨.equals, "=", 8, 9, false⟩,
      node .inheritanceListAndOrBody 1 [
        node .inheritanceClause 1 [
          leaf ⟨.identifier, "p", 10, 11, false⟩,
          node .message 1 [
            node .binaryOperator 1 [
              leaf ⟨.equals, "=", 12, 13, false⟩],
            node .primary 0 [
              leaf ⟨.identifier, "S", 14, 15, false⟩],
            node .unaryMessage 0 [
              leaf ⟨.identifier, "foo", 16, 19, false⟩],
            node .unaryMessage 0 [
              leaf ⟨.identifier, "bar", 20, 23, false⟩]]],
        node .classBody 0 [
          leaf ⟨.leftParenthesis, "(", 24, 25, false⟩,
          node .classHeader 0 [],
          leaf ⟨.rightParenthesis, ")", 25, 26, true⟩,
          leaf ⟨.leftParenthesis, "(", 27, 28, false⟩,
          node .instanceSide 0 [],
          leaf ⟨.rightParenthesis, ")", 28, 29, true⟩]]]]

/-- The tree of `| count <Integer>| count`. -/
def temporaryTypedTree : DerivationTree :=
  node .codeBody 0 [
    node .slotSection 1 [
      leaf ⟨.bar, "|", 0, 1, false⟩,
      node .slotDefinition 0 [
        node .slotName 0 [
          leaf ⟨.identifier, "count", 2, 7, false⟩,
          node .type 0 [
            leaf ⟨.lessThan, "<", 8, 9, false⟩,
            node .typeExpr 0 [
              node .typeTerm 0 [
                node .typeFactor 0 [
                  node .typePrimary 0 [
                    leaf ⟨.identifier, "Integer", 9, 16, true⟩]]]],
            leaf ⟨.greaterThan, ">", 16, 17, true⟩]]],
      leaf ⟨.bar, "|", 17, 18, true⟩],
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 0 [
            leaf ⟨.identifier, "count", 19, 24, false⟩]]]]]

/-- The tree of `[:count <Integer>| count]`. -/
def blockParameterTypedTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 3 [
            node .block 0 [
              leaf ⟨.leftBracket, "[", 0, 1, false⟩,
              leaf ⟨.colon, ":", 1, 2, true⟩,
              node .parameter 0 [
                leaf ⟨.identifier, "count", 2, 7, true⟩,
                node .type 0 [
                  leaf ⟨.lessThan, "<", 8, 9, false⟩,
                  node .typeExpr 0 [
                    node .typeTerm 0 [
                      node .typeFactor 0 [
                        node .typePrimary 0 [
                          leaf ⟨.identifier, "Integer", 9, 16, true⟩]]]],
                  leaf ⟨.greaterThan, ">", 16, 17, true⟩]],
              leaf ⟨.bar, "|", 17, 18, true⟩,
              node .codeBody 0 [
                node .statements 1 [
                  node .expression 0 [
                    node .sendExpression 1 [
                      node .primary 0 [
                        leaf ⟨.identifier, "count", 19, 24, false⟩]]]]],
              leaf ⟨.rightBracket, "]", 24, 25, true⟩]]]]]]

/-- The tree of `| count <Integer>= 1. |`. -/
def temporaryTypedInitializedTree : DerivationTree :=
  node .codeBody 0 [
    node .slotSection 1 [
      leaf ⟨.bar, "|", 0, 1, false⟩,
      node .slotDefinition 0 [
        node .slotName 0 [
          leaf ⟨.identifier, "count", 2, 7, false⟩,
          node .type 0 [
            leaf ⟨.lessThan, "<", 8, 9, false⟩,
            node .typeExpr 0 [
              node .typeTerm 0 [
                node .typeFactor 0 [
                  node .typePrimary 0 [
                    leaf ⟨.identifier, "Integer", 9, 16, true⟩]]]],
            leaf ⟨.greaterThan, ">", 16, 17, true⟩]],
        leaf ⟨.equals, "=", 17, 18, true⟩,
        node .expression 0 [
          node .sendExpression 1 [
            node .primary 2 [
              node .literal 0 [
                node .number 0 [
                  leaf ⟨.decimalNumber, "1", 19, 20, false⟩]]]]],
        leaf ⟨.dot, ".", 20, 21, true⟩],
      leaf ⟨.bar, "|", 22, 23, false⟩],
    node .statements 2 []]

/-- The simultaneous slot section of `|| a <A>||`. -/
def simultaneousTypedSection : DerivationTree :=
  node .slotSection 0 [
    leaf ⟨.bar, "|", 0, 1, false⟩,
    leaf ⟨.bar, "|", 1, 2, true⟩,
    node .slotDefinition 0 [
      node .slotName 0 [
        leaf ⟨.identifier, "a", 3, 4, false⟩,
        node .type 0 [
          leaf ⟨.lessThan, "<", 5, 6, false⟩,
          node .typeExpr 0 [
            node .typeTerm 0 [
              node .typeFactor 0 [
                node .typePrimary 0 [
                  leaf ⟨.identifier, "A", 6, 7, true⟩]]]],
          leaf ⟨.greaterThan, ">", 7, 8, true⟩]]],
    leaf ⟨.bar, "|", 8, 9, true⟩,
    leaf ⟨.bar, "|", 9, 10, true⟩]

/-- The tree of `|| a <A>||`. -/
def simultaneousTypedTree : DerivationTree :=
  node .codeBody 0 [simultaneousTypedSection, node .statements 2 []]

/-- The class side's tree of `class where { T :: receiverType } = ( ^1 )`:
one method, its unary pattern `class` and a where clause. -/
def classWhereMethodTree : DerivationTree :=
  node .classSide 0 [
    node .method 0 [
      node .messagePattern 0 [
        node .unaryPattern 0 [
          leaf ⟨.classWord, "class", 0, 5, false⟩],
        node .whereClause 0 [
          leaf ⟨.identifier, "where", 6, 11, false⟩,
          leaf ⟨.leftBrace, "{", 12, 13, false⟩,
          node .whereClauseEntry 1 [
            leaf ⟨.identifier, "T", 14, 15, false⟩,
            leaf ⟨.colon, ":", 16, 17, false⟩,
            leaf ⟨.colon, ":", 17, 18, true⟩,
            node .inferenceExpr 2 [
              node .receiverTypeInferenceExpr 0 [
                leaf ⟨.identifier, "receiverType", 19, 31, false⟩]]],
          leaf ⟨.rightBrace, "}", 32, 33, false⟩]],
      leaf ⟨.equals, "=", 34, 35, false⟩,
      leaf ⟨.leftParenthesis, "(", 36, 37, false⟩,
      node .codeBody 0 [
        node .statements 0 [
          leaf ⟨.caret, "^", 38, 39, false⟩,
          node .expression 0 [
            node .sendExpression 1 [
              node .primary 2 [
                node .literal 0 [
                  node .number 0 [
                    leaf ⟨.decimalNumber, "1", 39, 40, true⟩]]]]]]],
      leaf ⟨.rightParenthesis, ")", 41, 42, false⟩]]

/-- The tree of `run ^<Integer>= ( ^1 )`. -/
def returnTypeMethodTree : DerivationTree :=
  node .method 0 [
    node .messagePattern 0 [
      node .unaryPattern 0 [
        leaf ⟨.identifier, "run", 0, 3, false⟩],
      node .returnType 0 [
        leaf ⟨.caret, "^", 4, 5, false⟩,
        node .type 0 [
          leaf ⟨.lessThan, "<", 5, 6, true⟩,
          node .typeExpr 0 [
            node .typeTerm 0 [
              node .typeFactor 0 [
                node .typePrimary 0 [
                  leaf ⟨.identifier, "Integer", 6, 13, true⟩]]]],
          leaf ⟨.greaterThan, ">", 13, 14, true⟩]]],
    leaf ⟨.equals, "=", 14, 15, true⟩,
    leaf ⟨.leftParenthesis, "(", 16, 17, false⟩,
    node .codeBody 0 [
      node .statements 0 [
        leaf ⟨.caret, "^", 18, 19, false⟩,
        node .expression 0 [
          node .sendExpression 1 [
            node .primary 2 [
              node .literal 0 [
                node .number 0 [
                  leaf ⟨.decimalNumber, "1", 19, 20, true⟩]]]]]]],
    leaf ⟨.rightParenthesis, ")", 21, 22, false⟩]

/-- The tree of `<x: <y: 1>>`. -/
def patternTwoDeepTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 2 [
            node .literal 4 [
              node .pattern 0 [
                leaf ⟨.lessThan, "<", 0, 1, false⟩,
                leaf ⟨.keyword, "x:", 1, 3, true⟩,
                node .patternValue 3 [
                  node .pattern 0 [
                    leaf ⟨.lessThan, "<", 4, 5, false⟩,
                    leaf ⟨.keyword, "y:", 5, 7, true⟩,
                    node .patternValue 1 [
                      node .patternLiteral 0 [
                        node .number 0 [
                          leaf ⟨.decimalNumber, "1", 8, 9, false⟩]]],
                    leaf ⟨.greaterThan, ">", 9, 10, true⟩]],
                leaf ⟨.greaterThan, ">", 10, 11, true⟩]]]]]]]

/-- The tree of `<x: <y: <z: 1>>>`. -/
def patternThreeDeepTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 2 [
            node .literal 4 [
              node .pattern 0 [
                leaf ⟨.lessThan, "<", 0, 1, false⟩,
                leaf ⟨.keyword, "x:", 1, 3, true⟩,
                node .patternValue 3 [
                  node .pattern 0 [
                    leaf ⟨.lessThan, "<", 4, 5, false⟩,
                    leaf ⟨.keyword, "y:", 5, 7, true⟩,
                    node .patternValue 3 [
                      node .pattern 0 [
                        leaf ⟨.lessThan, "<", 8, 9, false⟩,
                        leaf ⟨.keyword, "z:", 9, 11, true⟩,
                        node .patternValue 1 [
                          node .patternLiteral 0 [
                            node .number 0 [
                              leaf ⟨.decimalNumber, "1", 12, 13, false⟩]]],
                        leaf ⟨.greaterThan, ">", 13, 14, true⟩]],
                    leaf ⟨.greaterThan, ">", 14, 15, true⟩]],
                leaf ⟨.greaterThan, ">", 15, 16, true⟩]]]]]]]

/-- The tree of `a >| b`. -/
def sendGreaterBarTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 0 [
            leaf ⟨.identifier, "a", 0, 1, false⟩],
          node .messages 1 [
            node .binaryMessage 0 [
              node .binaryOperator 0 [
                leaf ⟨.binarySelector, ">|", 2, 4, false⟩],
              node .primary 0 [
                leaf ⟨.identifier, "b", 5, 6, false⟩]]]]]]]

/-- The tree of `a >= b`. -/
def sendGreaterEqualsTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 0 [
            leaf ⟨.identifier, "a", 0, 1, false⟩],
          node .messages 1 [
            node .binaryMessage 0 [
              node .binaryOperator 0 [
                leaf ⟨.binarySelector, ">=", 2, 4, false⟩],
              node .primary 0 [
                leaf ⟨.identifier, "b", 5, 6, false⟩]]]]]]]

/-- The tree of `class A = p = outer[T] B () ()`. -/
def outerTypedSuperclassTree : DerivationTree :=
  node .compilationUnit 0 [
    node .classDeclaration 1 [
      leaf ⟨.classWord, "class", 0, 5, false⟩,
      leaf ⟨.identifier, "A", 6, 7, false⟩,
      leaf ⟨.equals, "=", 8, 9, false⟩,
      node .inheritanceListAndOrBody 1 [
        node .inheritanceClause 1 [
          leaf ⟨.identifier, "p", 10, 11, false⟩,
          node .message 1 [
            node .binaryOperator 1 [
              leaf ⟨.equals, "=", 12, 13, false⟩],
            node .primary 6 [
              node .outerSend 0 [
                leaf ⟨.identifier, "outer", 14, 19, false⟩,
                node .typeArguments 0 [
                  leaf ⟨.leftBracket, "[", 19, 20, true⟩,
                  node .typeExpr 0 [
                    node .typeTerm 0 [
                      node .typeFactor 0 [
                        node .typePrimary 0 [
                          leaf ⟨.identifier, "T", 20, 21, true⟩]]]],
                  leaf ⟨.rightBracket, "]", 21, 22, true⟩],
                leaf ⟨.identifier, "B", 23, 24, false⟩]]]],
        node .classBody 0 [
          leaf ⟨.leftParenthesis, "(", 25, 26, false⟩,
          node .classHeader 0 [],
          leaf ⟨.rightParenthesis, ")", 26, 27, true⟩,
          leaf ⟨.leftParenthesis, "(", 28, 29, false⟩,
          node .instanceSide 0 [],
          leaf ⟨.rightParenthesis, ")", 29, 30, true⟩]]]]

/-- The tree of `super foo; bar`. -/
def superCascadeTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 5 [
            leaf ⟨.identifier, "super", 0, 5, false⟩],
          node .messages 0 [
            node .unaryMessage 0 [
              leaf ⟨.identifier, "foo", 6, 9, false⟩],
            node .cascade 0 [
              leaf ⟨.semicolon, ";", 9, 10, true⟩,
              node .unaryMessage 0 [
                leaf ⟨.identifier, "bar", 11, 14, false⟩]]]]]]]

/-- The tree of `outer A foo; bar`. -/
def outerCascadeTree : DerivationTree :=
  node .codeBody 0 [
    node .statements 1 [
      node .expression 0 [
        node .sendExpression 1 [
          node .primary 6 [
            node .outerSend 0 [
              leaf ⟨.identifier, "outer", 0, 5, false⟩,
              leaf ⟨.identifier, "A", 6, 7, false⟩]],
          node .messages 0 [
            node .unaryMessage 0 [
              leaf ⟨.identifier, "foo", 8, 11, false⟩],
            node .cascade 0 [
              leaf ⟨.semicolon, ";", 11, 12, true⟩,
              node .unaryMessage 0 [
                leaf ⟨.identifier, "bar", 13, 16, false⟩]]]]]]]

/-! ## Review focus: the PEG points -/

/-- `lazy public = 1.` is refused (`r[syntax.lazy-slot]`): `"lazy"
[accessModifier]` takes `public` as the lazy slot's access modifier, so
`=` stands where its name does, and neither a method -- `lazy` its unary
pattern, then `public` where `=` must be -- nor a nested class begins
so. The instance side derives none of it: a class body around it stops
at `lazy`, where its `)` is expected. -/
-- spec: syntax.lazy-slot
-- spec: syntax.instance-side
theorem lazy_public_is_no_member (dialect : Dialect) (rest : List GrammarToken)
    (tree : DerivationTree) (derivation : Derives dialect .instanceSide lazyPublicTokens rest tree) :
    rest = lazyPublicTokens := by
  unfold lazyPublicTokens at derivation ⊢
  refute_derivation

/-- `| public |` is refused (`r[syntax.unreserved-word]`): `public`
standing first in a slot is its access modifier, which leaves the closing
`|` where the slot's name stands, so no slot section derives; without
one, no statement begins at `|`, and no code body reaches the end. -/
-- spec: syntax.unreserved-word
-- spec: syntax.slot-definition
theorem bar_public_bar_refused (dialect : Dialect) (tree : DerivationTree) :
    ¬ Valid dialect .codeBody barPublicBarTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold barPublicBarTokens at derivation
  refute_derivation

/-- `public = ( ^1 )` is refused (`r[syntax.unreserved-word]`): `public`
standing first in a method is its access modifier, which leaves `= (` as
the message pattern -- the binary selector `=` with no parameter -- and
no lazy slot or nested class begins so. The instance side derives none
of it. -/
-- spec: syntax.unreserved-word
-- spec: syntax.method
theorem public_method_is_no_member (dialect : Dialect) (rest : List GrammarToken)
    (tree : DerivationTree) (derivation : Derives dialect .instanceSide publicMethodTokens rest tree) :
    rest = publicMethodTokens := by
  unfold publicMethodTokens at derivation ⊢
  refute_derivation

/-- `class where { T :: receiverType } = ( ^1 )` is no member of an
instance side (`r[syntax.instance-side]`): it is a method, `class` its
unary pattern, but it begins `"class" name`, so the instance side reads
it only as a nested class, and no class declaration derives from it --
`{` stands where its `=` must. The instance side derives none of it. -/
-- spec: syntax.instance-side
theorem class_where_method_is_no_member (dialect : Dialect) (rest : List GrammarToken)
    (tree : DerivationTree)
    (derivation : Derives dialect .instanceSide classWhereMethodTokens rest tree) :
    rest = classWhereMethodTokens := by
  unfold classWhereMethodTokens at derivation ⊢
  refute_derivation

/-- With an access modifier before it, the method is no member either:
`[accessModifier] "class" name` begins it (`r[syntax.instance-side]`). -/
-- spec: syntax.instance-side
theorem public_class_where_method_is_no_member (dialect : Dialect) (rest : List GrammarToken)
    (tree : DerivationTree)
    (derivation : Derives dialect .instanceSide publicClassWhereMethodTokens rest tree) :
    rest = publicClassWhereMethodTokens := by
  unfold publicClassWhereMethodTokens at derivation ⊢
  refute_derivation

/-- On a class side, which declares no nested class, the same text is a
method (`r[syntax.class-side]`, `r[syntax.instance-side]`). -/
-- spec: syntax.class-side
-- spec: syntax.instance-side
theorem class_where_method_on_class_side :
    Derives .newspeak3 .classSide classWhereMethodTokens [⟨.endOfInput, "", 42, 42, true⟩]
      classWhereMethodTree := by
  unfold classWhereMethodTokens
  derive_tree

/-- From `|| x + 1]` no simultaneous slot section derives: after its two
bars, `x` is a slot and `+` neither a slot nor the closing bar. -/
-- spec: syntax.slot-section
-- spec: syntax.vertical-bar
theorem block_double_bar_has_no_simultaneous_section (dialect : Dialect) :
    ¬ ∃ after children, Derives dialect .slotSection
      [⟨.doubleBar, "||", 6, 8, false⟩,
      ⟨.identifier, "x", 9, 10, false⟩,
      ⟨.binarySelector, "+", 11, 12, false⟩,
      ⟨.decimalNumber, "1", 13, 14, false⟩,
      ⟨.rightBracket, "]", 14, 15, true⟩,
      ⟨.endOfInput, "", 15, 15, true⟩]
      after (.node .slotSection 0 children) := by
  rintro ⟨after, children, derivation⟩
  use_splits
  cases dialect <;> refute_derivation

/-- `[:x | || x + 1]` is a block with an empty temporary section
(`r[syntax.slot-section]`): the simultaneous form derives nothing from
`||`, so the sequential one reads the `||` as its two bars, the first by
the split of decision 28. -/
-- spec: syntax.slot-section
-- spec: syntax.vertical-bar
-- spec: syntax.block
theorem block_double_bar_is_empty_temporaries : Valid .newspeak3 .codeBody blockDoubleBarTokens blockDoubleBarTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 15, 15, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold blockDoubleBarTokens
  use_splits
  derive_tree
  exact placed_of_premise_sites (sites := [(.slotSection, blockDoubleBarTokens.drop 4)])
    (by decide +kernel) (by simpa [blockDoubleBarTokens] using block_double_bar_has_no_simultaneous_section .newspeak3)

/-- `class Pair = other = Object new () ()` has the binary factory `=` with
the parameter `other` and the superclass clause `Object new`
(`r[syntax.class-declaration]`): the reading with a message pattern
derives the declaration. -/
-- spec: syntax.class-declaration
theorem class_pair_has_binary_factory : Valid .newspeak3 .compilationUnit classPairTokens classPairTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 37, 37, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold classPairTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- The declaration of `class Pair = other = Object new () ()` read with
its factory is a reading of every level but the bottom, at any depth: it
derives, holds no negative premise, and nests no level deep. -/
-- spec: syntax.class-declaration
theorem class_pair_factory_reading (level depth : Nat) :
    readingsBelow (level + 1) .newspeak3 .classDeclaration classPairTokens
      [⟨.endOfInput, "", 37, 37, true⟩] classPairDeclaration depth := by
  refine ⟨?_, placed_without_premises (by decide +kernel)⟩
  unfold classPairTokens
  use_splits
  derive_tree

/-- `class Pair = other = Object new () ()` read without a factory is not
valid (`r[syntax.class-declaration]`): standing at depth 0, its
declaration's premise meets the reading with the factory, which nests
within the limit from there. -/
-- spec: syntax.class-declaration
-- spec: syntax.nesting-limit
theorem class_pair_without_factory_refused (children : DerivationForest)
    (later : List DerivationTree) :
    ¬ Valid .newspeak3 .compilationUnit classPairTokens
      (node .compilationUnit 0 (.node .classDeclaration 1 children :: later)) := by
  rintro ⟨_, _, _, _, ⟨_, declarationPlaced, _⟩, _⟩
  have tooDeep := declarationPlaced.1 rfl _ _ (class_pair_factory_reading _ _)
  simp only [insideCount, nestingWeight, DerivationForest.ofList, DerivationForest.toList,
    List.length_cons, Nat.add_one_ne_zero, ite_false] at tooDeep
  exact absurd tooDeep (by decide)

/-- A nested class one level below the limit: its declaration stands one
level deeper, inside the nested class's level, at the limit itself,
where the factory reading, nesting no level deep, still fits -- so the
reading without a factory is refused there (`r[syntax.nesting-limit]`:
a reading that ends at the limit is within it). -/
-- spec: syntax.class-declaration
-- spec: syntax.nesting-limit
theorem nested_without_factory_refused_within_limit (level : Nat) (children : DerivationForest) :
    ¬ Placed (readingsBelow (level + 1)) .newspeak3 (nestingLimit - 1) classPairTokens
      (node .nestedClass 0 [.node .classDeclaration 1 children]) := by
  rintro ⟨_, declarationPlaced, _⟩
  have tooDeep := declarationPlaced.1 rfl _ _ (class_pair_factory_reading _ _)
  simp only [insideCount, nestingWeight, DerivationForest.ofList, DerivationForest.toList,
    List.length_cons, Nat.add_one_ne_zero, ite_false] at tooDeep
  exact absurd tooDeep (by decide)

/-- A nested class at the limit: its declaration stands one level past
it, inside the nested class's level, where every reading with a factory
nests beyond the limit, so none bars the reading without one
(`r[syntax.class-declaration]`, decision 39). -/
-- spec: syntax.class-declaration
-- spec: syntax.nesting-limit
theorem nested_without_factory_placed_beyond_limit (level : Nat) :
    Placed (readingsBelow (level + 1)) .newspeak3 nestingLimit classPairTokens
      (node .nestedClass 0 [node .classDeclaration 1 []]) :=
  ⟨fun premise => absurd premise (by decide),
    ⟨fun _ _ _ _ => by
      simp only [insideCount, nestingWeight, node, DerivationForest.ofList,
        DerivationForest.toList, List.length_cons, Nat.add_one_ne_zero, ite_false, nestingLimit]
      omega, trivial⟩, _, rfl, trivial⟩

/-- `class A = p = S foo bar () ()` has no reading with a message pattern
(decision 25): with the factory `= p`, the superclass clause `S foo`
leaves `bar` where the class body begins. -/
-- spec: syntax.class-declaration
-- spec: syntax.inheritance-clause
theorem class_superclass_send_has_no_factory_reading (dialect : Dialect) :
    ¬ ∃ after children, Derives dialect .classDeclaration classSuperclassSendTokens
      after (.node .classDeclaration 0 children) := by
  rintro ⟨after, children, derivation⟩
  unfold classSuperclassSendTokens at derivation
  refute_derivation

/-- `class A = p = S foo bar () ()` has the factory `new` and the superclass
clause `p = S foo bar`, the superclass `p` sent `=` with the argument
`S foo bar` (`r[syntax.class-declaration]`): the reading with a message
pattern derives no declaration from any prefix of the tokens, so the one
without derives it. -/
-- spec: syntax.class-declaration
theorem class_superclass_sends_equals : Valid .newspeak3 .compilationUnit classSuperclassSendTokens classSuperclassSendTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 29, 29, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold classSuperclassSendTokens
  use_splits
  derive_tree
  exact placed_of_premise_sites (sites := [(.classDeclaration, classSuperclassSendTokens)])
    (by decide +kernel) (by simpa using class_superclass_send_has_no_factory_reading .newspeak3)

/-- A superclass clause sends at most one message to the class it names
(`r[syntax.inheritance-clause]`): from `Object new foo () ()` it derives
`Object` or `Object new`, never `Object new foo`, so in `class A = Object
new foo () ()` the `foo` stands where the class body begins. -/
-- spec: syntax.inheritance-clause
theorem superclass_clause_sends_one_message (dialect : Dialect)
    (rest : List GrammarToken) (tree : DerivationTree)
    (derivation : Derives dialect .inheritanceClause superclassTwoMessagesTokens rest tree) :
    rest = superclassTwoMessagesTokens.drop 1 ∨ rest = superclassTwoMessagesTokens.drop 2 := by
  unfold superclassTwoMessagesTokens at derivation ⊢
  refute_derivation

/-! ## Review focus: the splits -/

/-- From `| count <Integer>| count` no simultaneous slot section derives:
`count` stands where its second bar does. -/
-- spec: syntax.slot-section
theorem temporary_typed_has_no_simultaneous_section (dialect : Dialect) :
    ¬ ∃ after children, Derives dialect .slotSection
      [⟨.bar, "|", 0, 1, false⟩,
      ⟨.identifier, "count", 2, 7, false⟩,
      ⟨.lessThan, "<", 8, 9, false⟩,
      ⟨.identifier, "Integer", 9, 16, true⟩,
      ⟨.binarySelector, ">|", 16, 18, true⟩,
      ⟨.identifier, "count", 19, 24, false⟩,
      ⟨.endOfInput, "", 24, 24, true⟩]
      after (.node .slotSection 0 children) := by
  rintro ⟨after, children, derivation⟩
  use_splits
  cases dialect <;> refute_derivation

/-- `| count <Integer>| count`: the type's closing `>` is the first
character of `>|` (`r[syntax.closing-angle]`), and the `|` it leaves
closes the temporary section. -/
-- spec: syntax.closing-angle
-- spec: syntax.slot-section
theorem temporary_section_closed_by_split_angle : Valid .newspeak3 .codeBody temporaryTypedTokens temporaryTypedTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 24, 24, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold temporaryTypedTokens
  use_splits
  derive_tree
  exact placed_of_premise_sites (sites := [(.slotSection, temporaryTypedTokens)])
    (by decide +kernel) (by simpa [temporaryTypedTokens] using temporary_typed_has_no_simultaneous_section .newspeak3)

/-- `[:count <Integer>| count]`: the `|` the type's split `>|` leaves ends
the block's parameters (`r[syntax.closing-angle]`). -/
-- spec: syntax.closing-angle
-- spec: syntax.block
theorem block_parameters_closed_by_split_angle : Valid .newspeak3 .codeBody blockParameterTypedTokens blockParameterTypedTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 25, 25, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold blockParameterTypedTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- From `| count <Integer>= 1. |` no simultaneous slot section derives:
`count` stands where its second bar does. -/
-- spec: syntax.slot-section
theorem temporary_initialized_has_no_simultaneous_section (dialect : Dialect) :
    ¬ ∃ after children, Derives dialect .slotSection
      [⟨.bar, "|", 0, 1, false⟩,
      ⟨.identifier, "count", 2, 7, false⟩,
      ⟨.lessThan, "<", 8, 9, false⟩,
      ⟨.identifier, "Integer", 9, 16, true⟩,
      ⟨.binarySelector, ">=", 16, 18, true⟩,
      ⟨.decimalNumber, "1", 19, 20, false⟩,
      ⟨.dot, ".", 20, 21, true⟩,
      ⟨.bar, "|", 22, 23, false⟩,
      ⟨.endOfInput, "", 23, 23, true⟩]
      after (.node .slotSection 0 children) := by
  rintro ⟨after, children, derivation⟩
  use_splits
  cases dialect <;> refute_derivation

/-- `| count <Integer>= 1. |`: the `=` the type's split `>=` leaves
initializes the temporary (`r[syntax.closing-angle]`). -/
-- spec: syntax.closing-angle
-- spec: syntax.slot-definition
theorem temporary_initialized_after_split_angle : Valid .newspeak3 .codeBody temporaryTypedInitializedTokens temporaryTypedInitializedTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 23, 23, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold temporaryTypedInitializedTokens
  use_splits
  derive_tree
  exact placed_of_premise_sites (sites := [(.slotSection, temporaryTypedInitializedTokens)])
    (by decide +kernel) (by simpa [temporaryTypedInitializedTokens] using
      temporary_initialized_has_no_simultaneous_section .newspeak3)

/-- `|| a <A>||`: the `||` that opens the simultaneous section is its two
bars (`r[syntax.vertical-bar]`), and the type's closing `>` is the first
character of `>||`, whose `||` is the two bars that close it
(`r[syntax.closing-angle]`). -/
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
-- spec: syntax.slot-section
theorem simultaneous_section_closed_by_splits : Valid .newspeak3 .codeBody simultaneousTypedTokens simultaneousTypedTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 10, 10, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold simultaneousTypedTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- The simultaneous slot section of `|| a <A>||` is a reading of every
level but the bottom, at any depth: it derives, holds no negative
premise, and nests no level deep. -/
-- spec: syntax.slot-section
theorem simultaneous_section_reading (level depth : Nat) :
    readingsBelow (level + 1) .newspeak3 .slotSection simultaneousTypedTokens
      [⟨.endOfInput, "", 10, 10, true⟩] simultaneousTypedSection depth := by
  refine ⟨?_, placed_without_premises (by decide +kernel)⟩
  unfold simultaneousTypedTokens
  use_splits
  derive_tree

/-- `|| a <A>||` read with a sequential slot section is not valid
(`r[syntax.slot-section]`): standing at depth 0, its premise meets the
simultaneous section, which nests within the limit from there. -/
-- spec: syntax.slot-section
-- spec: syntax.nesting-limit
theorem simultaneous_section_sequential_refused (children : DerivationForest)
    (later : List DerivationTree) :
    ¬ Valid .newspeak3 .codeBody simultaneousTypedTokens
      (node .codeBody 0 (.node .slotSection 1 children :: later)) := by
  rintro ⟨_, _, _, _, ⟨_, sectionPlaced, _⟩, _⟩
  have tooDeep := sectionPlaced.1 rfl _ _ (simultaneous_section_reading _ _)
  simp only [insideCount, nestingWeight, DerivationForest.ofList, DerivationForest.toList,
    List.length_cons, Nat.add_one_ne_zero, ite_false] at tooDeep
  exact absurd tooDeep (by decide)

/-- `run ^<Integer>= ( ^1 )`: a method whose return type's closing `>` is
the first character of `>=`, the `=` it leaves the method's
(`r[syntax.closing-angle]`). A method is no start symbol, so the theorem
derives the member and checks its tree. -/
-- spec: syntax.closing-angle
-- spec: syntax.message-pattern
theorem return_type_closed_by_split_angle :
    Derives .newspeak3 .method returnTypeMethodTokens [⟨.endOfInput, "", 22, 22, true⟩] returnTypeMethodTree ∧
      WellFormed .newspeak3 returnTypeMethodTree := by
  refine ⟨?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold returnTypeMethodTokens
  use_splits
  derive_tree

/-- `<x: <y: 1>>`: the inner pattern's closing `>` is the first character
of `>>`, and the `>` it leaves closes the outer one
(`r[syntax.closing-angle]`). -/
-- spec: syntax.closing-angle
-- spec: syntax.pattern
theorem pattern_two_deep_closed_by_split : Valid .newspeak3 .codeBody patternTwoDeepTokens patternTwoDeepTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 11, 11, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold patternTwoDeepTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- `<x: <y: <z: 1>>>`: `>>>` is split twice, each `>` closing one
pattern (`r[syntax.closing-angle]`). -/
-- spec: syntax.closing-angle
-- spec: syntax.pattern
theorem pattern_three_deep_closed_by_splits : Valid .newspeak3 .codeBody patternThreeDeepTokens patternThreeDeepTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 16, 16, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold patternThreeDeepTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- `a >| b` sends the one binary selector `>|`: a token is split
only where a `>` closes something or a `|` is expected, and a binary
operator is neither, so the text has this tree and no other. -/
-- spec: syntax.binary-operator
-- spec: syntax.closing-angle
theorem greater_bar_is_one_selector :
    Valid .newspeak3 .codeBody sendGreaterBarTokens sendGreaterBarTree ∧
      ∀ dialect tree, Valid dialect .codeBody sendGreaterBarTokens tree → tree = sendGreaterBarTree := by
  refine ⟨⟨rfl, ⟨.endOfInput, "", 6, 6, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩, ?_⟩
  · unfold sendGreaterBarTokens
    derive_tree
  · exact placed_without_premises (by decide +kernel)
  · rintro dialect tree ⟨_, last, _, derivation, _⟩
    unfold sendGreaterBarTokens at derivation
    unfold sendGreaterBarTree
    refute_derivation

/-- `a >= b` sends the one binary selector `>=`: a token is split
only where a `>` closes something or a `|` is expected, and a binary
operator is neither, so the text has this tree and no other. -/
-- spec: syntax.binary-operator
-- spec: syntax.closing-angle
theorem greater_equals_is_one_selector :
    Valid .newspeak3 .codeBody sendGreaterEqualsTokens sendGreaterEqualsTree ∧
      ∀ dialect tree, Valid dialect .codeBody sendGreaterEqualsTokens tree → tree = sendGreaterEqualsTree := by
  refine ⟨⟨rfl, ⟨.endOfInput, "", 6, 6, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩, ?_⟩
  · unfold sendGreaterEqualsTokens
    derive_tree
  · exact placed_without_premises (by decide +kernel)
  · rintro dialect tree ⟨_, last, _, derivation, _⟩
    unfold sendGreaterEqualsTokens at derivation
    unfold sendGreaterEqualsTree
    refute_derivation

/-- `class A = Object new foo () ()` is refused (`r[syntax.inheritance-clause]`):
its superclass clause sends `Object` one message, so `foo` stands where
the class body begins, and no module derives from it. -/
-- spec: syntax.inheritance-clause
-- spec: syntax.compilation-unit
theorem class_two_messages_refused (dialect : Dialect) (tree : DerivationTree) :
    ¬ Valid dialect .compilationUnit classTwoMessagesTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold classTwoMessagesTokens at derivation
  refute_derivation

/-- `class A = p = outer[T] B () ()` has no reading with a message pattern:
with the factory `= p`, a superclass clause beginning with `outer` is a
prefixed one, and `outer [` is none (`r[syntax.inheritance-clause]`). -/
-- spec: syntax.inheritance-clause
-- spec: syntax.class-declaration
theorem outer_typed_superclass_has_no_factory_reading (dialect : Dialect) :
    ¬ ∃ after children, Derives dialect .classDeclaration outerTypedSuperclassTokens
      after (.node .classDeclaration 0 children) := by
  rintro ⟨after, children, derivation⟩
  unfold outerTypedSuperclassTokens at derivation
  refute_derivation

/-- `class A = p = outer[T] B () ()` has the factory `new` and the superclass
clause `p = outer[T] B`, the superclass `p` sent `=` with the outer send
`outer[T] B` (`r[syntax.class-declaration]`, `r[syntax.inheritance-clause]`). -/
-- spec: syntax.class-declaration
-- spec: syntax.inheritance-clause
theorem outer_typed_superclass_sends_equals : Valid .newspeak3 .compilationUnit outerTypedSuperclassTokens outerTypedSuperclassTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 30, 30, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold outerTypedSuperclassTokens
  use_splits
  derive_tree
  exact placed_of_premise_sites (sites := [(.classDeclaration, outerTypedSuperclassTokens)])
    (by decide +kernel) (by simpa using outer_typed_superclass_has_no_factory_reading .newspeak3)

/-! ## Review focus: `super` and `outer` before a cascade -/

/-- `super foo; bar` sends `foo` and then `bar` to `super` (`r[syntax.super]`,
`r[syntax.cascade]`): `super` is a primary a message follows, and the
messages after it are any primary's, its cascade included. -/
-- spec: syntax.super
-- spec: syntax.cascade
theorem super_cascade : Valid .newspeak3 .codeBody superCascadeTokens superCascadeTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 14, 14, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold superCascadeTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- `outer A foo; bar` sends `foo` and then `bar` to `outer A`
(`r[syntax.outer.send]`, `r[syntax.cascade]`): the outer send is a
primary and the messages after it are any primary's. -/
-- spec: syntax.outer.send
-- spec: syntax.cascade
theorem outer_cascade : Valid .newspeak3 .codeBody outerCascadeTokens outerCascadeTree := by
  refine ⟨rfl, ⟨.endOfInput, "", 16, 16, true⟩, rfl, ?_, ?_, WellFormed.of_check (by decide) (by decide)⟩
  unfold outerCascadeTokens
  use_splits
  derive_tree
  exact placed_without_premises (by decide +kernel)

/-- `outer A; bar` is refused (`r[syntax.cascade]`): `outer A` is one
primary (`r[syntax.outer.alone]`), and a cascade follows a message sent
to its receiver. -/
-- spec: syntax.outer.alone
-- spec: syntax.cascade
theorem outer_alone_cascade_refused (dialect : Dialect) (tree : DerivationTree) :
    ¬ Valid dialect .codeBody outerAloneCascadeTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold outerAloneCascadeTokens at derivation
  refute_derivation

/-- `super <-:` is refused (`r[syntax.super]`): a `<-:` no message follows
begins no message, so `super` has none after it. -/
-- spec: syntax.super
-- spec: syntax.eventual-send
theorem super_eventual_refused (dialect : Dialect) (tree : DerivationTree) :
    ¬ Valid dialect .codeBody superEventualTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold superEventualTokens at derivation
  refute_derivation

/-! ## Review focus: the conditions on the tree -/

/-- A reserved word naming the class of an outer send is refused
(`r[syntax.reserved-word]`): `outer nil`. -/
-- spec: syntax.reserved-word
theorem outer_send_reserved_class_refused :
    ¬ WellFormed .newspeak3 (node .outerSend 0
      [leaf ⟨.identifier, "outer", 0, 5, false⟩, leaf ⟨.identifier, "nil", 6, 9, false⟩]) := by
  rintro ⟨unrefused⟩
  exact unrefused ⟨.reservedWord⟩ (.here (by decide))

/-- A where clause's argument index is a number like any other, its radix
checked (`r[syntax.literal.number]`): `arg 37r1`. -/
-- spec: syntax.literal.number
-- spec: syntax.where-clause
theorem where_argument_radix_refused :
    ¬ WellFormed .newspeak3 (node .argInferenceExpr 0
      [leaf ⟨.identifier, "arg", 0, 3, false⟩,
        node .number 1 [leaf ⟨.radixNumber, "37r1", 4, 8, false⟩]]) := by
  rintro ⟨unrefused⟩
  exact unrefused ⟨.literalNumber⟩ (.here (by decide))

/-- The terminals of `method foo = { }`. -/
def nextMethodEqualsTokens : List GrammarToken :=
  [⟨.identifier, "method", 0, 6, false⟩,
    ⟨.identifier, "foo", 7, 10, false⟩,
    ⟨.equals, "=", 11, 12, false⟩,
    ⟨.leftBrace, "{", 13, 14, false⟩,
    ⟨.rightBrace, "}", 15, 16, false⟩,
    ⟨.endOfInput, "", 16, 16, true⟩]

/-- A NewspeakNext method takes no `=` before its body
(`r[syntax.next.method]`): `method foo = { }` is no member of an
instance side, `foo` a unary pattern followed by `=` where the body's
`{` must stand, and neither a lazy slot nor a nested class begins so.
The instance side derives none of it. -/
-- spec: syntax.next.method
theorem next_method_takes_no_equals (rest : List GrammarToken) (tree : DerivationTree)
    (derivation : Derives .newspeakNext .instanceSide nextMethodEqualsTokens rest tree) :
    rest = nextMethodEqualsTokens := by
  unfold nextMethodEqualsTokens at derivation ⊢
  refute_derivation

/-- The terminals of `foo { }`. -/
def nextMethodWithoutWordTokens : List GrammarToken :=
  [⟨.identifier, "foo", 0, 3, false⟩,
    ⟨.leftBrace, "{", 4, 5, false⟩,
    ⟨.rightBrace, "}", 6, 7, false⟩,
    ⟨.endOfInput, "", 7, 7, true⟩]

/-- Without its word no NewspeakNext method begins
(`r[syntax.next.method]`): `foo { }` is no member of an instance side,
and the instance side derives none of it. -/
-- spec: syntax.next.method
-- spec: syntax.next.class-body
theorem next_member_without_word_is_no_member (rest : List GrammarToken)
    (tree : DerivationTree)
    (derivation : Derives .newspeakNext .instanceSide nextMethodWithoutWordTokens rest tree) :
    rest = nextMethodWithoutWordTokens := by
  unfold nextMethodWithoutWordTokens at derivation ⊢
  refute_derivation

/-- The terminals of `method private foo { }`. -/
def nextModifierAfterWordTokens : List GrammarToken :=
  [⟨.identifier, "method", 0, 6, false⟩,
    ⟨.privateWord, "private", 7, 14, false⟩,
    ⟨.identifier, "foo", 15, 18, false⟩,
    ⟨.leftBrace, "{", 19, 20, false⟩,
    ⟨.rightBrace, "}", 21, 22, false⟩,
    ⟨.endOfInput, "", 22, 22, true⟩]

/-- The access modifier stands before the word `method`, never after it
(`r[syntax.next.method]`): `method private foo { }` is no member of an
instance side, and the instance side derives none of it. -/
-- spec: syntax.next.method
theorem next_modifier_after_word_is_no_member (rest : List GrammarToken)
    (tree : DerivationTree)
    (derivation : Derives .newspeakNext .instanceSide nextModifierAfterWordTokens rest tree) :
    rest = nextModifierAfterWordTokens := by
  unfold nextModifierAfterWordTokens at derivation ⊢
  refute_derivation

/-- The terminals of `return`. -/
def nextReturnAloneTokens : List GrammarToken :=
  [⟨.identifier, "return", 0, 6, false⟩,
    ⟨.endOfInput, "", 6, 6, true⟩]

/-- A NewspeakNext return needs its expression (`r[syntax.next.return]`):
`return` alone is no code body, the word beginning no expression. -/
-- spec: syntax.next.return
theorem next_return_without_expression_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextReturnAloneTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextReturnAloneTokens at derivation
  refute_derivation

/-- The terminals of `(return 1)`. -/
def nextReturnInParenthesesTokens : List GrammarToken :=
  [⟨.leftParenthesis, "(", 0, 1, false⟩,
    ⟨.identifier, "return", 1, 7, true⟩,
    ⟨.decimalNumber, "1", 8, 9, false⟩,
    ⟨.rightParenthesis, ")", 9, 10, true⟩,
    ⟨.endOfInput, "", 10, 10, true⟩]

/-- `return` names nothing in NewspeakNext (`r[syntax.next.return]`,
`r[syntax.primary]`): inside parentheses it begins no expression, so
`(return 1)` is no code body. -/
-- spec: syntax.next.return
-- spec: syntax.primary
theorem next_return_is_no_primary (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextReturnInParenthesesTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextReturnInParenthesesTokens at derivation
  refute_derivation

/-- `return` is reserved as a name in NewspeakNext
(`r[syntax.reserved-word]`): a temporary named `return`, `| return |`'s
slot name, is refused, while Newspeak3 takes the name. -/
-- spec: syntax.reserved-word
-- spec: syntax.next.return
theorem next_return_temporary_refused :
    ¬ WellFormed .newspeakNext (node .slotName 0 [leaf ⟨.identifier, "return", 2, 8, false⟩]) ∧
      WellFormed .newspeak3 (node .slotName 0 [leaf ⟨.identifier, "return", 2, 8, false⟩]) := by
  refine ⟨?_, WellFormed.of_check (by decide) (by decide)⟩
  rintro ⟨unrefused⟩
  exact unrefused ⟨.reservedWord⟩ (.here (by decide))

/-- The terminals of `method foo -> { }`. -/
def nextArrowWithoutTypeTokens : List GrammarToken :=
  [⟨.identifier, "method", 0, 6, false⟩,
    ⟨.identifier, "foo", 7, 10, false⟩,
    ⟨.binarySelector, "->", 11, 13, false⟩,
    ⟨.leftBrace, "{", 14, 15, false⟩,
    ⟨.rightBrace, "}", 16, 17, false⟩,
    ⟨.endOfInput, "", 17, 17, true⟩]

/-- A NewspeakNext return type is `->` and a type
(`r[syntax.next.return-type]`): `method foo -> { }` is no member of an
instance side, the arrow without its type. -/
-- spec: syntax.next.return-type
theorem next_arrow_without_type_is_no_member (rest : List GrammarToken)
    (tree : DerivationTree)
    (derivation : Derives .newspeakNext .instanceSide nextArrowWithoutTypeTokens rest tree) :
    rest = nextArrowWithoutTypeTokens := by
  unfold nextArrowWithoutTypeTokens at derivation ⊢
  refute_derivation

/-- The terminals of `method foo -><Integer> { }`. -/
def nextArrowJoinedTokens : List GrammarToken :=
  [⟨.identifier, "method", 0, 6, false⟩,
    ⟨.identifier, "foo", 7, 10, false⟩,
    ⟨.binarySelector, "-><", 11, 14, false⟩,
    ⟨.identifier, "Integer", 14, 21, true⟩,
    ⟨.greaterThan, ">", 21, 22, true⟩,
    ⟨.leftBrace, "{", 23, 24, false⟩,
    ⟨.rightBrace, "}", 25, 26, false⟩,
    ⟨.endOfInput, "", 26, 26, true⟩]

/-- `-><`, one binary selector, is no arrow
(`r[syntax.next.return-type]`, `r[syntax.next.method]`):
`method foo -><Integer> { }` is no member of an instance side. -/
-- spec: syntax.next.return-type
-- spec: syntax.next.method
theorem next_arrow_joined_is_no_member (rest : List GrammarToken)
    (tree : DerivationTree)
    (derivation : Derives .newspeakNext .instanceSide nextArrowJoinedTokens rest tree) :
    rest = nextArrowJoinedTokens := by
  unfold nextArrowJoinedTokens at derivation ⊢
  refute_derivation

/-- The terminals of `[1 2]`. -/
def nextTupleWithoutDotTokens : List GrammarToken :=
  [⟨.leftBracket, "[", 0, 1, false⟩,
    ⟨.decimalNumber, "1", 1, 2, true⟩,
    ⟨.decimalNumber, "2", 3, 4, false⟩,
    ⟨.rightBracket, "]", 4, 5, true⟩,
    ⟨.endOfInput, "", 5, 5, true⟩]

/-- A NewspeakNext tuple's elements stand between dots
(`r[syntax.next.tuple]`): `[1 2]` is no code body, the tuple's `]`
expected where `2` stands. -/
-- spec: syntax.next.tuple
theorem next_tuple_without_dot_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextTupleWithoutDotTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextTupleWithoutDotTokens at derivation
  refute_derivation

/-- The terminals of `class A {}`. -/
def nextClassWithoutSideTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩,
    ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.leftBrace, "{", 8, 9, false⟩,
    ⟨.rightBrace, "}", 9, 10, true⟩,
    ⟨.endOfInput, "", 10, 10, true⟩]

/-- A NewspeakNext class body is its header's braces, then its
instance side's (`r[syntax.next.class-body]`): `class A {}`, a header
alone, derives no class declaration, the instance side's `{` expected at
the end of input. -/
-- spec: syntax.next.class-body
theorem next_class_without_instance_side (rest : List GrammarToken) (tree : DerivationTree)
    (derivation : Derives .newspeakNext .classDeclaration nextClassWithoutSideTokens rest tree) :
    False := by
  unfold nextClassWithoutSideTokens at derivation
  refute_derivation

/-- The terminals of `{:x x}`. -/
def nextClosureWithoutBarTokens : List GrammarToken :=
  [⟨.leftBrace, "{", 0, 1, false⟩,
    ⟨.colon, ":", 1, 2, true⟩,
    ⟨.identifier, "x", 2, 3, true⟩,
    ⟨.identifier, "x", 4, 5, false⟩,
    ⟨.rightBrace, "}", 5, 6, true⟩,
    ⟨.endOfInput, "", 6, 6, true⟩]

/-- A NewspeakNext closure's parameters end at a bar
(`r[syntax.next.block]`): `{:x x}` is no code body, the bar expected
where the second `x` stands. -/
-- spec: syntax.next.block
theorem next_closure_without_bar_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextClosureWithoutBarTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextClosureWithoutBarTokens at derivation
  refute_derivation

/-- The terminals of `x [1. 2]`. -/
def nextTupleAfterNameTokens : List GrammarToken :=
  [⟨.identifier, "x", 0, 1, false⟩,
    ⟨.leftBracket, "[", 2, 3, false⟩,
    ⟨.decimalNumber, "1", 3, 4, true⟩,
    ⟨.dot, ".", 4, 5, true⟩,
    ⟨.decimalNumber, "2", 6, 7, false⟩,
    ⟨.rightBracket, "]", 7, 8, true⟩,
    ⟨.endOfInput, "", 8, 8, true⟩]

/-- A `[` after a name opens no tuple in NewspeakNext
(`r[syntax.next.type-arguments]`): `x [1. 2]` is no code body, since no
message or operator stands between the name and the tuple; the PEG
commits to the name's `[typeArguments]` at the `[` and refuses `1` as a
type. -/
-- spec: syntax.next.type-arguments
theorem next_tuple_after_name_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextTupleAfterNameTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextTupleAfterNameTokens at derivation
  refute_derivation

/-- The terminals of `NewspeakNext class A () ()`. -/
def nextClassInParenthesesTokens : List GrammarToken :=
  [⟨.identifier, "NewspeakNext", 0, 12, false⟩,
    ⟨.classWord, "class", 13, 18, false⟩,
    ⟨.identifier, "A", 19, 20, false⟩,
    ⟨.leftParenthesis, "(", 21, 22, false⟩,
    ⟨.rightParenthesis, ")", 22, 23, true⟩,
    ⟨.leftParenthesis, "(", 24, 25, false⟩,
    ⟨.rightParenthesis, ")", 25, 26, true⟩,
    ⟨.endOfInput, "", 26, 26, true⟩]

/-- A NewspeakNext class's name is followed by its factory pattern,
`extends` or its class body's `{` (`r[syntax.next.class-declaration]`):
`class A () ()`, Newspeak3's class without `=`, is no module. -/
-- spec: syntax.next.class-declaration
theorem next_class_in_parentheses_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .compilationUnit nextClassInParenthesesTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextClassInParenthesesTokens at derivation
  refute_derivation

/-- The terminals of `NewspeakNext class A extends S <: M {}`, the `<:`
read as NewspeakNext reads it, `<` and `:`. -/
def nextMixinOperatorTokens : List GrammarToken :=
  [⟨.identifier, "NewspeakNext", 0, 12, false⟩,
    ⟨.classWord, "class", 13, 18, false⟩,
    ⟨.identifier, "A", 19, 20, false⟩,
    ⟨.identifier, "extends", 21, 28, false⟩,
    ⟨.identifier, "S", 29, 30, false⟩,
    ⟨.lessThan, "<", 31, 32, false⟩,
    ⟨.colon, ":", 32, 33, true⟩,
    ⟨.identifier, "M", 34, 35, false⟩,
    ⟨.leftBrace, "{", 36, 37, false⟩,
    ⟨.rightBrace, "}", 37, 38, true⟩,
    ⟨.endOfInput, "", 38, 38, true⟩]

/-- A NewspeakNext superclass clause is followed by a class body or a
mixin application's `with`, never Newspeak3's `<:`
(`r[syntax.next.inheritance-clause]`): `class A extends S <: M {}` is no
module. -/
-- spec: syntax.next.inheritance-clause
theorem next_mixin_operator_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .compilationUnit nextMixinOperatorTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextMixinOperatorTokens at derivation
  refute_derivation

/-- The terminals of `NewspeakNext class A extends S with M`. -/
def nextMixinWithoutEndTokens : List GrammarToken :=
  [⟨.identifier, "NewspeakNext", 0, 12, false⟩,
    ⟨.classWord, "class", 13, 18, false⟩,
    ⟨.identifier, "A", 19, 20, false⟩,
    ⟨.identifier, "extends", 21, 28, false⟩,
    ⟨.identifier, "S", 29, 30, false⟩,
    ⟨.identifier, "with", 31, 35, false⟩,
    ⟨.identifier, "M", 36, 37, false⟩,
    ⟨.endOfInput, "", 37, 37, true⟩]

/-- NewspeakNext's mixin applications end at a `.` or a class body
(`r[syntax.next.mixin-application]`): `class A extends S with M`, ended
by neither, is no module; `with` before a name is no unary message of
the superclass clause, so the clause does not take it. -/
-- spec: syntax.next.mixin-application
theorem next_mixin_without_end_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .compilationUnit nextMixinWithoutEndTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextMixinWithoutEndTokens at derivation
  refute_derivation

/-- The terminals of `NewspeakNext class A extends S new: object {} {}`. -/
def nextObjectArgumentTokens : List GrammarToken :=
  [⟨.identifier, "NewspeakNext", 0, 12, false⟩,
    ⟨.classWord, "class", 13, 18, false⟩,
    ⟨.identifier, "A", 19, 20, false⟩,
    ⟨.identifier, "extends", 21, 28, false⟩,
    ⟨.identifier, "S", 29, 30, false⟩,
    ⟨.keyword, "new:", 31, 35, false⟩,
    ⟨.identifier, "object", 36, 42, false⟩,
    ⟨.leftBrace, "{", 43, 44, false⟩,
    ⟨.rightBrace, "}", 44, 45, true⟩,
    ⟨.leftBrace, "{", 46, 47, false⟩,
    ⟨.rightBrace, "}", 47, 48, true⟩,
    ⟨.endOfInput, "", 48, 48, true⟩]

/-- `object` before a `{` begins an object literal and names nothing
(`r[syntax.next.unreserved-word]`): `class A extends S new: object {} {}`
is no module, though a name `object` as the clause's argument would be
followed by the class body. -/
-- spec: syntax.next.unreserved-word
theorem next_object_before_brace_names_nothing (tree : DerivationTree) :
    ¬ Valid .newspeakNext .compilationUnit nextObjectArgumentTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextObjectArgumentTokens at derivation
  refute_derivation

/-- The terminals of `{:x || t | t}`. -/
def nextClosureDoubleBarTokens : List GrammarToken :=
  [⟨.leftBrace, "{", 0, 1, false⟩,
    ⟨.colon, ":", 1, 2, true⟩,
    ⟨.identifier, "x", 2, 3, true⟩,
    ⟨.doubleBar, "||", 4, 6, false⟩,
    ⟨.identifier, "t", 7, 8, false⟩,
    ⟨.bar, "|", 9, 10, false⟩,
    ⟨.identifier, "t", 11, 12, false⟩,
    ⟨.rightBrace, "}", 12, 13, true⟩,
    ⟨.endOfInput, "", 13, 13, true⟩]

/-- A NewspeakNext closure's parameters end at the token `|` alone
(`r[syntax.next.vertical-bar]`): `{:x || t | t}`, which Newspeak3 reads
as `[:x | | t | t]`, is no code body, since NewspeakNext splits no `||`
where a `|` is expected. -/
-- spec: syntax.next.vertical-bar
-- spec: syntax.next.block
theorem next_closure_double_bar_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextClosureDoubleBarTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextClosureDoubleBarTokens at derivation
  refute_derivation

/-- The terminals of `| | a | | ^a`. -/
def barsApartTokens : List GrammarToken :=
  [⟨.bar, "|", 0, 1, false⟩,
    ⟨.bar, "|", 2, 3, false⟩,
    ⟨.identifier, "a", 4, 5, false⟩,
    ⟨.bar, "|", 6, 7, false⟩,
    ⟨.bar, "|", 8, 9, false⟩,
    ⟨.caret, "^", 10, 11, false⟩,
    ⟨.identifier, "a", 11, 12, true⟩,
    ⟨.endOfInput, "", 12, 12, true⟩]

/-- Two `|` apart delimit no NewspeakNext simultaneous section
(`r[syntax.next.slot-section]`): `| | a | | ^a`, a simultaneous section
in Newspeak3, is an empty sequential section and the statement `a`,
followed by bars no statement takes, and so no code body. -/
-- spec: syntax.next.slot-section
-- spec: syntax.next.vertical-bar
theorem next_bars_apart_delimit_no_simultaneous_section (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody barsApartTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold barsApartTokens at derivation
  refute_derivation

/-- The terminals of `|| a = 1. | ^a`. -/
def nextSimultaneousClosedByBarTokens : List GrammarToken :=
  [⟨.doubleBar, "||", 0, 2, false⟩,
    ⟨.identifier, "a", 3, 4, false⟩,
    ⟨.equals, "=", 5, 6, false⟩,
    ⟨.decimalNumber, "1", 7, 8, false⟩,
    ⟨.dot, ".", 8, 9, true⟩,
    ⟨.bar, "|", 10, 11, false⟩,
    ⟨.caret, "^", 12, 13, false⟩,
    ⟨.identifier, "a", 13, 14, true⟩,
    ⟨.endOfInput, "", 14, 14, true⟩]

/-- A NewspeakNext simultaneous section ends at the token `||`
(`r[syntax.next.slot-section]`): `|| a = 1. | ^a` is no code body, the
`|` standing where the `||` is expected, and a `||` opening no empty
sequential section. -/
-- spec: syntax.next.slot-section
theorem next_simultaneous_closed_by_bar_refused (tree : DerivationTree) :
    ¬ Valid .newspeakNext .codeBody nextSimultaneousClosedByBarTokens tree := by
  rintro ⟨_, last, _, derivation, _⟩
  unfold nextSimultaneousClosedByBarTokens at derivation
  refute_derivation

end FormalModel.Grammar.Examples
