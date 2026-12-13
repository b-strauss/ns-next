import FormalModel.Grammar.FirstFollow
import FormalModel.Grammar.Starts

/-!
# The obligations at the choice points the first tokens settle

`docs/design/formal-model.md`, "What `parse_complete` still needs": the
follow `Follows` instantiates, and the obligations of every alternative
that is no PEG point checked against the lookahead the relation allows
(`lookaheadSet`) and what the PEG may do by the first token
(`grammarStarts`). An obligation the first token settles is discharged
here once for all, and so is an exclusion the headroom clause settles:
where the chosen alternative enters a level before it reads anything,
its success shows the depth below the limit, so that the earlier
alternative's first level is entered too and only what it holds
decides, by the first token (`excludesChecked`,
`excludes_of_excludesChecked`). What remains, `nodeResidue`, is listed
by the kernel, counted (`residueCount_check`) and stated as it is
(`nodeSites_of_residue`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- What each nonterminal of the PEG may do by its first token: the
least solution over both dialects' tables, checked closed
(`grammarStarts_closed`). -/
def grammarStarts : Nonterminal → Starts
  | .compilationUnit => ⟨3377700727291902, 3377700727291902, 3377700727291902, true⟩
  | .languageId => ⟨1006764030, 1006764030, 0, false⟩
  | .classCategory => ⟨3377699720527872, 3377699720527872, 0, false⟩
  | .classDeclaration => ⟨1006632960, 1006632960, 1006632960, true⟩
  | .inheritanceListAndOrBody => ⟨2080505854, 2080505854, 2080505854, true⟩
  | .inheritanceClause => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .inheritancePrefix => ⟨28, 28, 4, true⟩
  | .message => ⟨174823389003774, 174823389003774, 174823389003774, true⟩
  | .mixinApplications => ⟨70368744177664, 70368744177664, 70368744177664, true⟩
  | .classBody => ⟨1073741824, 1073741824, 1073741824, true⟩
  | .classHeader => ⟨18014398509481983, 8878580000096254, 9007059668303871, true⟩
  | .instanceSide => ⟨18014398509481983, 34085900648446, 34085900648446, true⟩
  | .nestedClass => ⟨1006632960, 1006632960, 1006632960, true⟩
  | .classSide => ⟨18014398509481983, 34085900648446, 34085900648446, true⟩
  | .slotSection => ⟨3298534883328, 3298534883328, 3298534883328, true⟩
  | .slotDefinition => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .slotName => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .lazySlot => ⟨939524128, 939524128, 939524128, true⟩
  | .method => ⟨34085900648446, 34085900648446, 34085900648446, true⟩
  | .messagePattern => ⟨34085900648446, 34085900648446, 34085900648446, true⟩
  | .keywordPattern => ⟨1023541246, 1023541246, 1023541246, true⟩
  | .binaryPattern => ⟨34084877107200, 34084877107200, 34084877107200, true⟩
  | .unaryPattern => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .parameter => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .returnType => ⟨68719476736, 68719476736, 68719476736, true⟩
  | .type => ⟨8796093022208, 8796093022208, 8796093022208, true⟩
  | .typeExpr => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .typeTerm => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .typeFactor => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .typePrimary => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .typeArguments => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .tupleType => ⟨17179869184, 17179869184, 17179869184, true⟩
  | .blockType => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .nonEmptyBlockArgList => ⟨549755813888, 549755813888, 549755813888, true⟩
  | .blockArgTypes => ⟨23572119550, 23572119550, 23572119550, true⟩
  | .keywordTerm => ⟨23572119550, 23572119550, 23555342334, true⟩
  | .blockReturnType => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .classTypeParameters => ⟨8800387989504, 8800387989504, 8800387989504, true⟩
  | .typeParameterDecl => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .typeParameter => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .selectorTypeParameters => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .whereClause => ⟨64, 64, 64, true⟩
  | .whereClauseEntry => ⟨1040318462, 1040318462, 1040318462, true⟩
  | .setterBound => ⟨23588896766, 23588896766, 23555342334, true⟩
  | .setterTerm => ⟨23588896766, 23588896766, 23555342334, true⟩
  | .inferenceExpr => ⟨18014398509481983, 34085900648446, 18014398509481983, true⟩
  | .argInferenceExpr => ⟨128, 128, 128, true⟩
  | .receiverTypeInferenceExpr => ⟨512, 512, 0, false⟩
  | .returnTypeInferenceExpr => ⟨1024, 1024, 1024, true⟩
  | .messageInferenceExpr => ⟨34085900648446, 34085900648446, 34085900648446, true⟩
  | .messageSelector => ⟨34085900648446, 34085900648446, 0, false⟩
  | .genericKeyword => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .genericKeywordMessage => ⟨140738495119358, 140738495119358, 140738495119358, true⟩
  | .genericKeywordPattern => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .keywordArgument => ⟨18014398509481983, 8734543926525950, 18014398509481983, true⟩
  | .codeBody => ⟨18014398509481983, 8878648719572990, 18014398509481983, true⟩
  | .statements => ⟨18014398509481983, 8875350184689662, 18014398509481983, true⟩
  | .expression => ⟨18014398509481983, 8875281465212926, 18014398509481983, true⟩
  | .sendExpression => ⟨18014398509481983, 8875281431658494, 18014398509481983, true⟩
  | .messages => ⟨174823389003774, 174823389003774, 174823389003774, true⟩
  | .unaryMessage => ⟨140738495119358, 140738495119358, 140738495119358, true⟩
  | .binaryMessage => ⟨174822365462528, 174822365462528, 174822365462528, true⟩
  | .keywordMessage => ⟨140738511896574, 140738511896574, 140738511896574, true⟩
  | .binaryOperator => ⟨34084877107200, 34084877107200, 0, false⟩
  | .doubleBarSelector => ⟨2199023255552, 2199023255552, 0, false⟩
  | .specialToken => ⟨34084877107200, 34084877107200, 0, false⟩
  | .cascade => ⟨274877906944, 274877906944, 274877906944, true⟩
  | .primary => ⟨18014398509481983, 8734543926525950, 18014398509481983, true⟩
  | .literal => ⟨8734537551081472, 8734537551081472, 8813272920064, true⟩
  | .number => ⟨844424930263040, 844424930263040, 0, false⟩
  | .outerSend => ⟨18014398509481983, 4, 18014398509481983, true⟩
  | .tuple => ⟨17179869184, 17179869184, 17179869184, true⟩
  | .block => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .pattern => ⟨8796093022208, 8796093022208, 8796093022208, true⟩
  | .patternLiteral => ⟨8725741458030592, 8725741458030592, 17179869184, true⟩
  | .patternValue => ⟨8734537551347712, 8734537551347712, 8813272891392, true⟩
  | .objectLiteral => ⟨2080505854, 2080505854, 2080505854, true⟩

/-- Whether `grammarStarts` is closed under a table's productions. -/
def startsClosedCheck (dialect : Dialect) : Bool :=
  allNonterminals.all fun nonterminal =>
    (alternativesStarts grammarStarts (nullableNonterminals (grammarTable dialect))
      (grammarTable dialect nonterminal).alternativesOf.1).within (grammarStarts nonterminal)

theorem startsClosedCheck_holds :
    startsClosedCheck .newspeak3 = true ∧ startsClosedCheck .newspeakNext = true := by decide

theorem grammarStarts_closed (dialect : Dialect) :
    StartsClosed (grammarTable dialect) grammarStarts (nullableNonterminals (grammarTable dialect)) := by
  intro nonterminal
  have closed : startsClosedCheck dialect = true := by
    cases dialect
    · exact startsClosedCheck_holds.1
    · exact startsClosedCheck_holds.2
  exact List.all_eq_true.mp closed nonterminal (List.mem_of_getElem? (allNonterminals_index nonterminal))

/-! ## The obligations the first token and the headroom settle -/

/-- An obligation of `Sites` the first token may not settle. -/
inductive Obligation where
  | fails (placement : Placement) (expression : PegExpression) (later : List Item)
  | succeeds (placement : Placement) (expression : PegExpression) (later : List Item)
  | excludes (placement : Placement) (labeled : Bool) (earlier chosen : PegExpression)
      (later : List Item)

/-- What an obligation states, at an alternative of `owner`, under the
follow `Follows`. -/
def Obligation.Holds (dialect : Dialect) (tokens : Array GrammarToken)
    (start owner : Nonterminal) : Obligation → Prop
  | .fails placement expression later =>
    FailsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later
  | .succeeds placement expression later =>
    SucceedsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later
  | .excludes placement labeled earlier chosen later =>
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later

/-- Whether `expression` surely fails wherever the rest of an
alternative of `owner`, `later`, may go on: no shape it may do anything
but fail at begins that rest. -/
def failsChecked (dialect : Dialect) (owner : Nonterminal) (expression : PegExpression)
    (later : List Item) : Bool :=
  ShapeSet.disjoint (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
    expression).mayNotFail
    (lookaheadSet owner later)

/-- Whether `expression` surely succeeds wherever `later` may go on. -/
def succeedsChecked (owner : Nonterminal) (expression : PegExpression) (later : List Item) : Bool :=
  (lookaheadSet owner later).within (sureOf expression)

/-- Whether an expression enters a level before it does anything else:
a level, or a sequence whose first part does. -/
def PegExpression.entersLevelFirstPlain : PegExpression → Bool
  | .level _ => true
  | .sequence (first :: _) => first.entersLevelFirstPlain
  | _ => false

/-- Whether an expression enters a level first, a nonterminal unfolded
once: every alternative of its production does. -/
def PegExpression.entersLevelFirst (table : Nonterminal → PegExpression) :
    PegExpression → Bool
  | .nonterminal called =>
    (table called).alternativesOf.1.all PegExpression.entersLevelFirstPlain
  | other => other.entersLevelFirstPlain

/-- Whether `expression`, entered below the limit, surely fails wherever
`later` may go on: a level is entered there, so only what it holds
decides, by the first token; a sequence fails where its first part
does. -/
def failsCheckedBelow (dialect : Dialect) (owner : Nonterminal) :
    PegExpression → List Item → Bool
  | .level inner, later => failsChecked dialect owner inner later
  | .sequence (first :: _), later => failsCheckedBelow dialect owner first later
  | other, later => failsChecked dialect owner other later

/-- Whether the alternative `earlier`, before `chosen` in a choice of
`owner` with `later` after it, surely fails wherever `chosen` succeeds
and `later` goes on: by the first token, or, where `chosen` enters a
level first and so shows the depth below the limit, by the first token
of what `earlier`'s own first level holds (the headroom clause). -/
def excludesChecked (dialect : Dialect) (owner : Nonterminal) (earlier chosen : PegExpression)
    (later : List Item) : Bool :=
  failsChecked dialect owner earlier (chosen.items ++ later) ||
    (chosen.entersLevelFirst (grammarTable dialect) &&
      failsCheckedBelow dialect owner earlier (chosen.items ++ later))

/-- `[obligation]` unless the check settles it. -/
def unlessChecked (checked : Bool) (obligation : Obligation) : List Obligation :=
  if checked then [] else [obligation]

mutual

/-- The obligations of `Sites` at `expression`, placed by `placement`,
`later` after it in an alternative of `owner`, the first token does not
settle. -/
def residue (dialect : Dialect) (owner : Nonterminal) (placement : Placement) :
    PegExpression → List Item → List Obligation
  | .terminal _, _ => []
  | .nonterminal _, _ => []
  | .sequence parts, later => residueSequence dialect owner placement parts later
  | .choice alternatives, later => residueChoice dialect owner placement false [] alternatives later
  | .labeledChoice alternatives, later =>
    residueChoice dialect owner placement true [] alternatives later
  | .star inner, later =>
    residue dialect owner (placement.after inner) inner (.many inner.items :: later) ++
      unlessChecked (failsChecked dialect owner inner later) (.fails (placement.after inner) inner
        later)
  | .plus inner, later =>
    residue dialect owner (placement.after inner) inner (.many inner.items :: later) ++
      unlessChecked (failsChecked dialect owner inner later) (.fails (placement.after inner) inner
        later)
  | .optional inner, later =>
    residue dialect owner placement inner later ++
      unlessChecked (failsChecked dialect owner inner later) (.fails placement inner later)
  | .notFollowedBy inner, later =>
    unlessChecked (failsChecked dialect owner inner later) (.fails placement inner later)
  | .followedBy inner, later =>
    unlessChecked (succeedsChecked owner inner later) (.succeeds placement inner later)
  | .throwing inner _, later => residue dialect owner placement inner later
  | .touching inner, later => residue dialect owner placement inner later
  | .level inner, later => residue dialect owner placement.deeper inner later
  | .opensLevel inner, later => residue dialect owner placement inner later

/-- A sequence's parts' residue, each with the parts after it. -/
def residueSequence (dialect : Dialect) (owner : Nonterminal) (placement : Placement) :
    List PegExpression → List Item → List Obligation
  | [], _ => []
  | part :: parts, later =>
    residue dialect owner placement part (PegExpression.itemsOfSequence parts ++ later) ++
      residueSequence dialect owner (placement.after part) parts later

/-- A choice's alternatives' residue, each excluded by every one before
it. -/
def residueChoice (dialect : Dialect) (owner : Nonterminal) (placement : Placement) (labeled :
  Bool) :
    List PegExpression → List PegExpression → List Item → List Obligation
  | _, [], _ => []
  | earlier, alternative :: alternatives, later =>
    residue dialect owner placement alternative later ++
      earlier.flatMap (fun previous =>
        unlessChecked (excludesChecked dialect owner previous alternative later)
          (.excludes placement labeled previous alternative later)) ++
      residueChoice dialect owner placement labeled (earlier ++ [alternative]) alternatives later

end

/-- The residue of a nonterminal's alternatives that are no PEG point:
each alternative's own, and its exclusion by every alternative before
it. -/
def nodeResidue (dialect : Dialect) (owner : Nonterminal) : List Obligation :=
  let alternatives := (grammarTable dialect owner).alternativesOf.1
  (List.range alternatives.length).flatMap fun index =>
    if pegPoint owner index then [] else
    match alternatives[index]? with
    | some expression =>
      residue dialect owner Placement.entry expression [] ++
        (List.range index).flatMap fun earlier =>
          match alternatives[earlier]? with
          | some earlierExpression =>
            unlessChecked (excludesChecked dialect owner earlierExpression expression [])
              (.excludes Placement.entry (grammarTable dialect owner).alternativesOf.2
                earlierExpression
                expression [])
          | none => []
    | none => []

/-! ## What the checks settle -/

section Checks

variable {dialect : Dialect} {tokens : Array GrammarToken} {start owner : Nonterminal}

/-- The checked failure is a failure the PEG reads. -/
theorem failsBefore_of_checked (startEnds : (relationFollow start).has 53 = true)
    {placement : Placement} {expression : PegExpression} {later : List Item}
    (checked : failsChecked dialect owner expression later = true) :
    FailsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later := by
  intro _ _ _ middle position _ depth _ _ _ continued placed
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  have member := Continued.lookaheadSet startEnds continued
  rw [← placed] at member
  rw [← obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked member)]
  exact evaluated

/-- The checked success is a success the PEG reads. -/
theorem succeedsBefore_of_checked (startEnds : (relationFollow start).has 53 = true)
    {placement : Placement} {expression : PegExpression} {later : List Item}
    (checked : succeedsChecked owner expression later = true) :
    SucceedsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later := by
  intro _ _ _ middle position _ depth _ _ _ continued placed
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have member := Continued.lookaheadSet startEnds continued
  rw [← placed] at member
  obtain ⟨children, rest, newDepth, succeeded⟩ :=
    Evaluates.success_of_sure evaluated (ShapeSet.has_of_within checked member)
  exact ⟨children, rest, newDepth, succeeded ▸ evaluated⟩

/-- The checked exclusion holds: the earlier alternative fails wherever
the chosen one derives and the rest goes on. -/
theorem excludes_of_checked (startEnds : (relationFollow start).has 53 = true)
    {placement : Placement} {labeled : Bool} {earlier chosen : PegExpression} {later : List Item}
    (checked : failsChecked dialect owner earlier (chosen.items ++ later) = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  intro _ _ _ input middle children position _ depth rest newDepth _ _ _ derived _ _ _ continued
    placed
    _ _
  obtain ⟨final, finalChildren, derivedLater, -, follows⟩ := continued
  have member := lookaheadSet_has (derived.append derivedLater) (follows_accounted startEnds follows)
  rw [← placed] at member
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    earlier position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  have failed := obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked member)
  subst failed
  refine ⟨_, evaluated, ?_⟩
  cases labeled
  · rfl
  · simp [Declines, Result.failed]

/-- A sequence that did not fail ran its first part without failing. -/
theorem Evaluates.head_of_sequence {table : Nonterminal → PegExpression}
    {first : PegExpression} {parts : List PegExpression} {position : Position} {depth : Nat}
    {result : Result}
    (evaluated : Evaluates table tokens (.sequence (first :: parts)) position depth result)
    (succeeded : result.failed = none) :
    ∃ headResult, Evaluates table tokens first position depth headResult ∧
      headResult.failed = none := by
  cases evaluated with
  | sequence items =>
    cases items with
    | cons head _ => exact ⟨_, head, rfl⟩
    | stops _ notRead => cases result <;> simp [Result.failed] at succeeded notRead

/-- A success of an expression that enters a level first was entered
below the limit: a level entered at the limit throws. -/
theorem Evaluates.below_of_entersLevelFirstPlain {table : Nonterminal → PegExpression} :
    (expression : PegExpression) → {position : Position} → {depth : Nat} → {result : Result} →
    expression.entersLevelFirstPlain = true →
    Evaluates table tokens expression position depth result → result.failed = none →
      depth < nestingLimit
  | .level _, _, _, _, _, evaluated, succeeded => by
    cases evaluated with
    | levelTooDeep => simp [Result.failed] at succeeded
    | level within _ => unfold nestingLimit at *; omega
  | .sequence (first :: _), _, _, _, enters, evaluated, succeeded => by
    obtain ⟨_, head, headSucceeded⟩ := Evaluates.head_of_sequence evaluated succeeded
    exact Evaluates.below_of_entersLevelFirstPlain first enters head headSucceeded
  | .terminal _, _, _, _, enters, _, _
  | .nonterminal _, _, _, _, enters, _, _
  | .sequence [], _, _, _, enters, _, _
  | .choice _, _, _, _, enters, _, _
  | .labeledChoice _, _, _, _, enters, _, _
  | .star _, _, _, _, enters, _, _
  | .plus _, _, _, _, enters, _, _
  | .optional _, _, _, _, enters, _, _
  | .notFollowedBy _, _, _, _, enters, _, _
  | .followedBy _, _, _, _, enters, _, _
  | .throwing _ _, _, _, _, enters, _, _
  | .touching _, _, _, _, enters, _, _
  | .opensLevel _, _, _, _, enters, _, _ => by
    simp [PegExpression.entersLevelFirstPlain] at enters

/-- A success among the alternatives of a production that all enter a
level first was entered below the limit. -/
theorem EvaluatesAlternatives.below_of_all {table : Nonterminal → PegExpression}
    {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool}
    {pending : Option RefusalRule} {position : Position} {depth : Nat} {tree : DerivationTree}
    {rest : Position}
    (all : alternatives.all PegExpression.entersLevelFirstPlain = true) :
    {alternative : Nat} → {result : NodeResult} →
    EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative pending
      position depth result → result = .success tree rest →
      depth < nestingLimit
  | _, _, .outside _, equal => by cases equal
  | _, _, .succeeded found evaluated, _ =>
    Evaluates.below_of_entersLevelFirstPlain _
      (List.all_eq_true.mp all _ (List.mem_of_getElem? found)) evaluated rfl
  | _, _, .next _ _ _ _ more, equal => EvaluatesAlternatives.below_of_all all more equal
  | _, _, .fails (levelResult := levelResult) _ _ _ _, equal => by
    cases levelResult <;> simp [NodeResult.ofFailure] at equal

/-- A success of an expression that enters a level first, a nonterminal
unfolded once, was entered below the limit. -/
theorem Evaluates.below_of_entersLevelFirst {table : Nonterminal → PegExpression}
    {expression : PegExpression} {position : Position} {depth : Nat} {result : Result}
    (enters : expression.entersLevelFirst table = true)
    (evaluated : Evaluates table tokens expression position depth result)
    (succeeded : result.failed = none) :
    depth < nestingLimit := by
  cases expression with
  | nonterminal called =>
    cases evaluated with
    | nonterminal node =>
      rename_i nodeResult
      cases nodeResult with
      | success tree rest => exact EvaluatesAlternatives.below_of_all enters node rfl
      | failure => simp [NodeResult.lift, Result.failed] at succeeded
      | thrown => simp [NodeResult.lift, Result.failed] at succeeded
  | _ => exact Evaluates.below_of_entersLevelFirstPlain _ enters evaluated succeeded

/-- What the first-token check settles at a shape of the lookahead, at
any depth. -/
theorem fails_of_checked_at {expression : PegExpression} {later : List Item}
    {position : Position} {depth : Nat}
    (checked : failsChecked dialect owner expression later = true)
    (member : (lookaheadSet owner later).has (shapeAt tokens position) = true) :
    Evaluates (grammarTable dialect) tokens expression position depth .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  rw [← obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked member)]
  exact evaluated

/-- What the headroom clause's check settles at a shape of the
lookahead, below the limit: the first level is entered, and what it
holds fails by the first token. -/
theorem fails_of_checkedBelow :
    (expression : PegExpression) → {later : List Item} → {position : Position} → {depth : Nat} →
    failsCheckedBelow dialect owner expression later = true →
    (lookaheadSet owner later).has (shapeAt tokens position) = true → depth < nestingLimit →
      Evaluates (grammarTable dialect) tokens expression position depth .failure
  | .level inner, _, _, depth, checked, member, below => by
    have inside : Evaluates (grammarTable dialect) tokens inner _ (depth + 1) .failure :=
      fails_of_checked_at (owner := owner) checked member
    have entered := Evaluates.level (tokens := tokens) (table := grammarTable dialect)
      (by unfold nestingLimit at *; omega) inside
    simpa [levelResult] using entered
  | .sequence (first :: _), _, _, _, checked, member, below =>
    .sequence (.stops (fails_of_checkedBelow first checked member below) rfl)
  | .terminal _, _, _, _, checked, member, _
  | .nonterminal _, _, _, _, checked, member, _
  | .sequence [], _, _, _, checked, member, _
  | .choice _, _, _, _, checked, member, _
  | .labeledChoice _, _, _, _, checked, member, _
  | .star _, _, _, _, checked, member, _
  | .plus _, _, _, _, checked, member, _
  | .optional _, _, _, _, checked, member, _
  | .notFollowedBy _, _, _, _, checked, member, _
  | .followedBy _, _, _, _, checked, member, _
  | .throwing _ _, _, _, _, checked, member, _
  | .touching _, _, _, _, checked, member, _
  | .opensLevel _, _, _, _, checked, member, _ =>
    fails_of_checked_at checked member

/-- The headroom clause: where the chosen alternative enters a level
first, its success shows the depth below the limit, so the earlier
alternative fails wherever the chosen one succeeds and the rest goes on
if what the earlier one's first level holds cannot begin there. -/
theorem excludes_of_checkedBelow (startEnds : (relationFollow start).has 53 = true)
    {placement : Placement} {labeled : Bool} {earlier chosen : PegExpression} {later : List Item}
    (enters : chosen.entersLevelFirst (grammarTable dialect) = true)
    (checked : failsCheckedBelow dialect owner earlier (chosen.items ++ later) = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  intro _ _ _ input middle children position _ depth rest newDepth _ _ _ derived _ _ _ continued
    placed chosenSucceeds _
  obtain ⟨final, finalChildren, derivedLater, -, follows⟩ := continued
  have member := lookaheadSet_has (derived.append derivedLater) (follows_accounted startEnds follows)
  rw [← placed] at member
  refine ⟨_, fails_of_checkedBelow _ checked member
    (Evaluates.below_of_entersLevelFirst enters chosenSucceeds rfl), ?_⟩
  cases labeled
  · rfl
  · simp [Declines, Result.failed]

/-- An exclusion `excludesChecked` settles holds. -/
theorem excludes_of_excludesChecked (startEnds : (relationFollow start).has 53 = true)
    {placement : Placement} {labeled : Bool} {earlier chosen : PegExpression} {later : List Item}
    (checked : excludesChecked dialect owner earlier chosen later = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  simp only [excludesChecked, Bool.or_eq_true, Bool.and_eq_true] at checked
  rcases checked with plain | ⟨enters, below⟩
  · exact excludes_of_checked startEnds plain
  · exact excludes_of_checkedBelow startEnds enters below

/-- An obligation the check leaves holds where the check settles it, and
otherwise where it is given. -/
theorem holds_of_unlessChecked {checked : Bool} {obligation : Obligation}
    (settled : checked = true → obligation.Holds dialect tokens start owner)
    (given : ∀ listed ∈ unlessChecked checked obligation,
      listed.Holds dialect tokens start owner) :
    obligation.Holds dialect tokens start owner := by
  cases checked
  · exact given obligation (by simp [unlessChecked])
  · exact settled rfl

variable {root : PegExpression}

/-- Every place a nonterminal stands in `root`, an alternative of
`owner`, is a place `Follows` follows: what the items after it derive,
followed by what `owner` may leave. -/
def PlacesFollowed (dialect : Dialect) (start owner : Nonterminal)
    (root : PegExpression) : Prop :=
  ∀ called after placed, OccursIn root [] Placement.entry called after placed →
    ∀ middle rest children ownerDepth depth, DerivesItems dialect after middle rest children →
      ShallowAt ownerDepth children.toList → Follows dialect start owner ownerDepth rest →
        placed.Allows ownerDepth depth → Follows dialect start called depth middle

/-- At an alternative that is no PEG point, `Follows` follows every
place. -/
theorem placesFollowed_of_plain {alternative : Nat}
    (found : (grammarTable dialect owner).alternativesOf.1[alternative]? = some root)
    (notPoint : pegPoint owner alternative = false) :
    PlacesFollowed dialect start owner root :=
  fun _ _ _ occurs _ _ _ _ _ derived shallow follows allows =>
    .plain found notPoint occurs derived shallow follows allows

mutual

/-- An expression's obligations, where everything the check leaves
holds: `wrap` places it in an alternative whose places `Follows`
follows. -/
theorem sites_of_residue (startEnds : (relationFollow start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) (placement : Placement) :
    (expression : PegExpression) → (later : List Item) →
      (∀ called after placed, OccursIn expression later placement called after placed →
        OccursIn root [] Placement.entry called after placed) →
      (∀ obligation ∈ residue dialect owner placement expression later,
        obligation.Holds dialect tokens start owner) →
      Sites (grammarTable dialect) tokens dialect (Follows dialect start) owner
        placement expression later
  | .terminal _, _, _, _ => trivial
  | .nonterminal _, _, wrap, _ => fun _ _ _ allows ⟨_, _, derived, shallow, follows⟩ =>
    places _ _ _ (wrap _ _ _ .nonterminal) _ _ _ _ _ derived shallow follows allows
  | .sequence parts, later, wrap, given =>
    sitesSequence_of_residue startEnds places placement parts later
      wrap given
  | .choice alternatives, later, wrap, given =>
    sitesChoice_of_residue startEnds places placement false [] alternatives later
      (fun _ _ _ _ member occurs => wrap _ _ _ (.choice member occurs)) given
  | .labeledChoice alternatives, later, wrap, given =>
    sitesChoice_of_residue startEnds places placement true [] alternatives later
      (fun _ _ _ _ member occurs => wrap _ _ _ (.labeledChoice member occurs)) given
  | .star inner, later, wrap, given => by
    simp only [residue, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places _ inner _
        (fun _ _ _ occurs => wrap _ _ _ (.star occurs))
        (fun obligation member => given obligation (.inl member)),
      holds_of_unlessChecked (obligation := .fails (placement.after inner) inner later)
        (failsBefore_of_checked startEnds)
        (fun obligation member => given obligation (.inr member))⟩
  | .plus inner, later, wrap, given => by
    simp only [residue, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places _ inner _
        (fun _ _ _ occurs => wrap _ _ _ (.plus occurs))
        (fun obligation member => given obligation (.inl member)),
      holds_of_unlessChecked (obligation := .fails (placement.after inner) inner later)
        (failsBefore_of_checked startEnds)
        (fun obligation member => given obligation (.inr member))⟩
  | .optional inner, later, wrap, given => by
    simp only [residue, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places placement inner _
        (fun _ _ _ occurs => wrap _ _ _ (.optional occurs))
        (fun obligation member => given obligation (.inl member)),
      holds_of_unlessChecked (obligation := .fails placement inner later)
        (failsBefore_of_checked startEnds)
        (fun obligation member => given obligation (.inr member))⟩
  | .notFollowedBy inner, later, _, given =>
    holds_of_unlessChecked (obligation := .fails placement inner later)
      (failsBefore_of_checked startEnds) given
  | .followedBy inner, later, _, given =>
    holds_of_unlessChecked (obligation := .succeeds placement inner later)
      (succeedsBefore_of_checked startEnds) given
  | .throwing inner _, later, wrap, given =>
    sites_of_residue startEnds places placement inner later
      (fun _ _ _ occurs => wrap _ _ _ (.throwing occurs)) given
  | .touching inner, later, wrap, given =>
    sites_of_residue startEnds places placement inner later
      (fun _ _ _ occurs => wrap _ _ _ (.touching occurs)) given
  | .level inner, later, wrap, given =>
    sites_of_residue startEnds places placement.deeper inner later
      (fun _ _ _ occurs => wrap _ _ _ (.level occurs)) given
  | .opensLevel inner, later, wrap, given =>
    sites_of_residue startEnds places placement inner later
      (fun _ _ _ occurs => wrap _ _ _ (.opensLevel occurs)) given

/-- A sequence's parts' obligations, where everything the check leaves
holds. -/
theorem sitesSequence_of_residue (startEnds : (relationFollow start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) (placement : Placement) :
    (parts : List PegExpression) → (later : List Item) →
      (∀ called after placed, OccursIn (.sequence parts) later placement called after placed →
        OccursIn root [] Placement.entry called after placed) →
      (∀ obligation ∈ residueSequence dialect owner placement parts later,
        obligation.Holds dialect tokens start owner) →
      SitesSequence (grammarTable dialect) tokens dialect (Follows dialect start) owner
        placement parts later
  | [], _, _, _ => trivial
  | part :: parts, later, wrap, given => by
    simp only [residueSequence, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places placement part _
        (fun _ _ _ occurs => wrap _ _ _ (.sequenceHead occurs))
        (fun obligation member => given obligation (.inl member)),
      sitesSequence_of_residue startEnds places (placement.after part) parts later
        (fun _ _ _ occurs => wrap _ _ _ (.sequenceTail occurs))
        (fun obligation member => given obligation (.inr member))⟩

/-- A choice's alternatives' obligations, where everything the check
leaves holds. -/
theorem sitesChoice_of_residue (startEnds : (relationFollow start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) (placement : Placement)
    (labeled : Bool) :
    (earlier alternatives : List PegExpression) → (later : List Item) →
      (∀ called after placed chosen, chosen ∈ alternatives →
        OccursIn chosen later placement called after placed →
          OccursIn root [] Placement.entry called after placed) →
      (∀ obligation ∈ residueChoice dialect owner placement labeled earlier alternatives later,
        obligation.Holds dialect tokens start owner) →
      SitesChoice (grammarTable dialect) tokens dialect (Follows dialect start) owner
        placement labeled earlier alternatives later
  | _, [], _, _, _ => trivial
  | earlier, chosen :: alternatives, later, wrap, given => by
    simp only [residueChoice, List.mem_append, List.mem_flatMap] at given
    refine ⟨sites_of_residue startEnds places placement chosen later
        (fun _ _ _ occurs => wrap _ _ _ _ (.head _) occurs)
        (fun obligation member => given obligation (.inl (.inl member))),
      fun previous member => holds_of_unlessChecked
        (obligation := .excludes placement labeled previous chosen later)
        (excludes_of_excludesChecked startEnds)
        (fun obligation listed => given obligation (.inl (.inr ⟨previous, member, listed⟩))),
      sitesChoice_of_residue startEnds places placement labeled _ alternatives later
        (fun _ _ _ _ member occurs => wrap _ _ _ _ (.tail _ member) occurs)
        (fun obligation member => given obligation (.inr member))⟩

end

end Checks

/-- A nonterminal's obligations at its alternatives that are no PEG
point, where everything the check leaves of them holds. -/
theorem nodeSites_of_residue {dialect : Dialect} {tokens : Array GrammarToken}
    {start owner : Nonterminal} (startEnds : (relationFollow start).has 53 = true)
    (given : ∀ obligation ∈ nodeResidue dialect owner,
      obligation.Holds dialect tokens start owner) :
    NodeSites dialect tokens (Follows dialect start) owner := by
  intro alternative expression found notPoint
  have inside := (List.getElem?_eq_some_iff.mp found).1
  have atIndex : ∀ obligation, obligation ∈ residue dialect owner Placement.entry expression [] ++
      (List.range alternative).flatMap (fun earlier =>
        match (grammarTable dialect owner).alternativesOf.1[earlier]? with
        | some earlierExpression =>
          unlessChecked (excludesChecked dialect owner earlierExpression expression [])
            (.excludes Placement.entry (grammarTable dialect owner).alternativesOf.2
              earlierExpression
              expression [])
        | none => []) → obligation.Holds dialect tokens start owner := by
    intro obligation member
    apply given
    unfold nodeResidue
    simp only [List.mem_flatMap, List.mem_range]
    refine ⟨alternative, inside, ?_⟩
    rw [notPoint, found]
    exact member
  refine ⟨sites_of_residue startEnds (placesFollowed_of_plain found notPoint) Placement.entry
    expression []
    (fun _ _ _ occurs => occurs)
    (fun obligation member => atIndex obligation (List.mem_append_left _ member)), ?_⟩
  intro earlier earlierExpression before earlierFound
  refine holds_of_unlessChecked
    (obligation := .excludes Placement.entry (grammarTable dialect owner).alternativesOf.2
      earlierExpression expression []) (excludes_of_excludesChecked startEnds)
    (fun obligation member => atIndex obligation ?_)
  refine List.mem_append_right _ (List.mem_flatMap.mpr ⟨earlier, List.mem_range.mpr before, ?_⟩)
  rw [earlierFound]
  exact member

/-- The nonterminals whose alternatives that are no PEG point leave
obligations the checks do not settle. -/
def residueOwners : List Nonterminal :=
  [.classDeclaration, .message, .classHeader, .nestedClass, .messagePattern,
    .blockArgTypes, .whereClauseEntry, .setterBound, .inferenceExpr, .keywordArgument,
    .sendExpression, .messages, .binaryMessage, .keywordMessage, .cascade, .tuple]

theorem nodeResidue_outside_check (dialect : Dialect) :
    (allNonterminals.all fun owner => residueOwners.contains owner || (nodeResidue dialect owner).isEmpty) =
      true := by
  cases dialect <;> decide

/-- Every other nonterminal's obligations the checks settle. -/
theorem nodeResidue_outside {dialect : Dialect} {owner : Nonterminal}
    (outside : owner ∉ residueOwners) : nodeResidue dialect owner = [] := by
  have atOwner := List.all_eq_true.mp (nodeResidue_outside_check dialect) owner
    (List.mem_of_getElem? (allNonterminals_index owner))
  simp only [Bool.or_eq_true, List.contains_iff_mem, List.isEmpty_iff] at atOwner
  exact atOwner.resolve_left outside

/-- How many obligations the checks leave in a dialect, over every
owner. -/
def residueCount (dialect : Dialect) : Nat :=
  residueOwners.foldl (fun sum owner => sum + (nodeResidue dialect owner).length) 0

/-- The kernel's count of what the checks leave: twenty-eight
obligations in each dialect. -/
theorem residueCount_check : residueCount .newspeak3 = 28 ∧ residueCount .newspeakNext = 28 := by
  decide

/-! ## Strong completeness from what the first token leaves -/

/-- The obligations strong completeness needs, under the follow
`Follows` from a start symbol whose follow holds the end of input, from
the residue of every nonterminal and completeness at every PEG
point. -/
theorem completenessObligations_of_residue {dialect : Dialect} {tokens : Array GrammarToken}
    {start : Nonterminal} (startEnds : (relationFollow start).has 53 = true)
    (residues : ∀ owner, ∀ obligation ∈ nodeResidue dialect owner,
      obligation.Holds dialect tokens start owner)
    (points : ∀ nonterminal alternative, pegPoint nonterminal alternative = true →
      PointComplete dialect tokens (Follows dialect start) nonterminal alternative) :
    CompletenessObligations dialect tokens (Follows dialect start) :=
  ⟨fun owner => nodeSites_of_residue startEnds (residues owner), points⟩

/-- Strong completeness from a start symbol of the book's, given the
residue of every nonterminal and completeness at every PEG point: where
the tokens have a `Valid` tree, `parse` accepts them with it. -/
-- spec: syntax.peg
theorem parse_complete_of_residue {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree}
    (isStart : start = .compilationUnit ∨ start = .codeBody)
    (residues : ∀ owner, ∀ obligation ∈ nodeResidue dialect owner,
      obligation.Holds dialect tokens.toArray start owner)
    (points : ∀ nonterminal alternative, pegPoint nonterminal alternative = true →
      PointComplete dialect tokens.toArray
        (Follows dialect start) nonterminal alternative)
    (valid : Valid dialect start tokens tree) :
    ∃ last, parse dialect start tokens = .success tree [last] :=
  parse_complete_of
    (completenessObligations_of_residue (relationFollow_start_ends isStart) residues points)
    (fun _ isEnd => .atEnd isEnd) valid

end FormalModel.Grammar
