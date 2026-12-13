import FormalModel.Grammar.Weight

/-!
# A derivation reads its frontier, each terminal lightening the input

The facts about a derivation's input that the placement and the
reference parser's theorems rest on (`docs/design/formal-model.md`,
"The grammar as a declarative relation"):

- **a terminal read lowers the weight** (`Matches.lighter`): the
  measure is the input's weight (`inputWeight`), each terminal the
  square of its byte width and one; a terminal read whole lowers it by
  its own weight, and a split, whose pieces after the first cover the
  split token's other bytes, each at least one, lowers it too, however
  many terminals the split leaves. So every reading a negative premise
  consults inside a reading stands on a lighter input, and the levels
  of readings (`readingsBelow`) end below the input's weight;
- **a derivation reads its frontier** (`Derives.consumes`): a
  derivation from `input` leaves `rest` after the terminals of its
  tree, read one after another (`consumeAll`), so that the placement's
  walk (`Placed`) stands each child on the input the derivation read it
  from; and it leaves no heavier a rest than its input
  (`Derives.lighter`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## A terminal read lowers the weight -/

/-- Terminals that stand one after another from `position` to `stop`,
each at least one byte wide, weigh at most the square of the bytes they
cover, and the bytes. -/
theorem touchesThrough_weight :
    ∀ {position stop : Nat} {tokens : List GrammarToken},
    touchesThrough position stop tokens = true →
      position ≤ stop ∧
        inputWeight tokens ≤ (stop - position) * (stop - position) + (stop - position)
  | position, stop, [], touches => by
    simp only [touchesThrough, beq_iff_eq] at touches
    subst touches
    simp [inputWeight]
  | position, stop, token :: tokens, touches => by
    simp only [touchesThrough, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at touches
    obtain ⟨⟨⟨starts, _⟩, longer⟩, rest⟩ := touches
    obtain ⟨ordered, lighter⟩ := touchesThrough_weight rest
    subst starts
    refine ⟨by omega, ?_⟩
    simp only [inputWeight, tokenWeight]
    have whole : stop - token.start = (token.stop - token.start) + (stop - token.stop) := by
      omega
    rw [whole]
    have expand : ((token.stop - token.start) + (stop - token.stop)) *
        ((token.stop - token.start) + (stop - token.stop)) =
        (token.stop - token.start) * (token.stop - token.start) +
          2 * ((token.stop - token.start) * (stop - token.stop)) +
          (stop - token.stop) * (stop - token.stop) := by
      rw [Nat.add_mul, Nat.mul_add, Nat.mul_add, Nat.mul_comm (stop - token.stop)
        (token.stop - token.start)]
      omega
    rw [expand]
    omega

/-- The pieces a split leaves after its first terminal weigh less than
the token it split: they cover the token's bytes after the first, each
at least one byte wide. So the interpreter's check that a split lowers
the weight never refuses a split (`readTerminal`). -/
theorem splitAfterFirst_lighter {kind : TokenKind} {character : Char}
    {token first : GrammarToken} {more : List GrammarToken}
    (split : splitAfterFirst kind character token = some (first, more)) :
    inputWeight more < tokenWeight token := by
  unfold splitAfterFirst at split
  split at split
  · split at split
    · split at split
      · split at split
        · rename_i checks
          simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨_, madeRest⟩ := split
          subst madeRest
          simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
            beq_iff_eq] at checks
          obtain ⟨⟨_, touches⟩, _⟩ := checks
          obtain ⟨ordered, lighter⟩ := touchesThrough_weight touches
          unfold tokenWeight
          have width : token.stop - token.start = (token.stop - (token.start + 1)) + 1 := by
            omega
          rw [width, Nat.add_mul, Nat.mul_add, Nat.mul_one, Nat.one_mul]
          omega
        · cases split
      · cases split
    · cases split
  · cases split

/-- A split of either kind weighs less than the token it split. -/
theorem Terminal.split_lighter {terminal : Terminal} {token first : GrammarToken}
    {more : List GrammarToken} (split : terminal.split token = some (first, more)) :
    inputWeight more < tokenWeight token := by
  cases terminal with
  | closingAngle =>
    simp only [Terminal.split, splitClosingAngle] at split
    split at split
    · split at split
      · rename_i made madeRest splitAfter
        split at split
        · simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨_, rfl⟩ := split
          exact splitAfterFirst_lighter splitAfter
        · cases split
      · cases split
    · cases split
  | expectedBar =>
    simp only [Terminal.split, splitDoubleBar] at split
    split at split
    · split at split
      · rename_i made madeRest splitAfter
        split at split
        · simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨_, rfl⟩ := split
          exact splitAfterFirst_lighter splitAfter
        · cases split
      · cases split
    · cases split
  | _ => simp [Terminal.split] at split

/-- A terminal read, whole or split, lowers the input's weight. -/
theorem Matches.lighter {terminal : Terminal} {input after : List GrammarToken}
    {token : GrammarToken} :
    Matches terminal input after token → inputWeight after < inputWeight input
  | .whole _ => by
    simp only [inputWeight, tokenWeight]
    omega
  | .closingAngleSplit split => by
    have lighter := Terminal.split_lighter (terminal := .closingAngle) split
    simp only [inputWeight, inputWeight_append]
    omega
  | .expectedBarSplit split => by
    have lighter := Terminal.split_lighter (terminal := .expectedBar) split
    simp only [inputWeight, inputWeight_append]
    omega

/-! ## A derivation reads its frontier -/

/-- A terminal read whole or split leaves what `consumeTerminal`
answers. -/
theorem consumeTerminal_of_matches {terminal : Terminal} {input after : List GrammarToken}
    {token : GrammarToken} : Matches terminal input after token →
      consumeTerminal input token = some after
  | .whole _ => by simp [consumeTerminal]
  | .closingAngleSplit (token := split) (first := first) splitIs => by
    obtain ⟨splitKind, firstKind, _⟩ := splitClosingAngle_covers splitIs
    have differ : split ≠ first := fun same => by
      rw [same, firstKind] at splitKind
      cases splitKind
    simp [consumeTerminal, differ, splitIs]
  | .expectedBarSplit (token := split) (first := first) splitIs => by
    obtain ⟨splitKind, firstKind, _⟩ := splitDoubleBar_covers splitIs
    have differ : split ≠ first := fun same => by
      rw [same, firstKind] at splitKind
      cases splitKind
    have noAngle : splitClosingAngle split = none := by
      simp [splitClosingAngle, splitKind]
    simp [consumeTerminal, differ, noAngle, splitIs]

theorem consumeAll_append (first second : List GrammarToken) :
    ∀ input, consumeAll input (first ++ second) =
      (consumeAll input first).bind (consumeAll · second) := by
  induction first with
  | nil => intro input; rfl
  | cons terminal later inductionHypothesis =>
    intro input
    simp only [List.cons_append, consumeAll]
    cases consumeTerminal input terminal with
    | none => rfl
    | some after => exact inductionHypothesis after

theorem DerivationForest.frontier_append :
    (first second : DerivationForest) → (first.append second).frontier =
      first.frontier ++ second.frontier
  | .nil, _ => rfl
  | .cons head tail, second => by
    simp [DerivationForest.append, DerivationForest.frontier,
      DerivationForest.frontier_append tail second]

set_option maxHeartbeats 4000000 in
mutual

/-- A derivation from `input` leaves `rest` after the terminals of its
tree, read one after another: the tree's frontier is what it read. -/
theorem Derives.consumes {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    consumeAll input tree.frontier = some rest :=
  match derivation with
  | .compilationUnitWithLanguageId items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .compilationUnitWithoutLanguageId items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .languageIdWord items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .languageIdName items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classCategory items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classDeclarationWithFactory items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritanceListAndOrBodyBody items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritanceListAndOrBodyClause items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritanceClausePrefixed items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritanceClausePlain items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritancePrefixOuter items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritancePrefixSelf items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inheritancePrefixSuper items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageUnary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageBinary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .mixinApplications items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classBody items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classHeader items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .instanceSide items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .nestedClass items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classSide items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .slotSectionSimultaneous items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .slotDefinitionWithModifier items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .slotDefinitionWithoutModifier items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .slotName items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .lazySlotAlone items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .lazySlotLazyFirst items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .lazySlotModifierFirst items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .methodWithModifier items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .methodWithoutModifier items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messagePattern items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordPatternGeneric items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordPatternPlain items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryPattern items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .unaryPattern items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .parameter items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .returnType items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .type items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeExpr items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeTerm items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeFactorPrimary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeFactorBlock items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeFactorTuple items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeFactorParenthesized items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typePrimary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeArguments items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .tupleType items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .blockType items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .nonEmptyBlockArgList items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .blockArgTypesKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .blockArgTypesTerm items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordTermKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordTermTerm items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .blockReturnType items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classTypeParametersAngled items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classTypeParametersBracketed items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeParameterDecl items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .typeParameter items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .selectorTypeParameters items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .whereClause items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .whereClauseEntrySetterBound items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .whereClauseEntryColons items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .whereClauseEntrySetterKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .setterBoundTerm items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .setterBoundOperator items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .setterTermKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .setterTermTerm items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inferenceExprMessage items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inferenceExprArgument items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inferenceExprReceiverType items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .inferenceExprReturnType items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .argInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .receiverTypeInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .returnTypeInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageSelectorKeywords items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageSelectorBinary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messageSelectorUnary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .genericKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .genericKeywordMessage items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .genericKeywordPattern items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordArgument items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .codeBody items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .statementsReturn items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .statementsExpression items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .statementsNone => rfl
  | .expression items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .sendExpressionImplicit items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .sendExpressionPrimary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messagesUnary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messagesBinary items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .messagesKeyword items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .unaryMessage items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryMessage items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordMessageGeneric items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .keywordMessagePlain items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryOperatorSelector items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryOperatorEquals items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryOperatorLessThan items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryOperatorGreaterThan items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryOperatorBar items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .binaryOperatorDoubleBar items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .doubleBarSelector items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .specialTokenSelector items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .specialTokenEquals items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .specialTokenLessThan items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .specialTokenGreaterThan items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .specialTokenBar items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .specialTokenDoubleBar items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .cascade items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primaryName items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primarySelf items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primaryLiteral items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primaryBlock items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primaryParenthesized items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primarySuper items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .primaryOuter items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .literalNumber items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .literalString items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .literalSymbol items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .literalTuple items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .literalPattern items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .literalWord items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .numberDecimal items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .numberRadix items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .numberNegative items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .outerSend items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .tuple items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .block items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .pattern items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternLiteralNumber items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternLiteralSymbol items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternLiteralString items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternLiteralTuple items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternValueWildcard items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternValueLiteral items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternValueBinding items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .patternValueNested items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .objectLiteral items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .classDeclarationWithoutFactory items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items
  | .slotSectionSequential items .. => by
    simpa only [DerivationTree.frontier] using DerivesItems.consumes items

/-- The parts of an alternative leave `rest` after their children's
terminals. -/
theorem DerivesItems.consumes {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derivation : DerivesItems dialect items input rest children) :
    consumeAll input children.frontier = some rest :=
  match derivation with
  | .done => rfl
  | .terminal matched later => by
    simp [DerivationForest.frontier, DerivationTree.frontier, consumeAll,
      consumeTerminal_of_matches matched, DerivesItems.consumes later]
  | .symbol derives later => by
    simp [DerivationForest.frontier, consumeAll_append, Derives.consumes derives,
      DerivesItems.consumes later]
  | .optionalPresent present later => by
    simp [DerivationForest.frontier_append, consumeAll_append, DerivesItems.consumes present,
      DerivesItems.consumes later]
  | .optionalAbsent later => DerivesItems.consumes later
  | .manyMore again => DerivesItems.consumes again
  | .manyDone later => DerivesItems.consumes later
  | .choiceFirst chosen => DerivesItems.consumes chosen
  | .choiceLater chosen => DerivesItems.consumes chosen
  | .touching _ later => DerivesItems.consumes later

end

/-! ## A derivation leaves no heavier a rest -/

/-- What a terminal read leaves weighs less than what it was read from:
the token itself, or the pieces of its split after the first. -/
theorem consumeTerminal_lighter {input after : List GrammarToken} {terminal : GrammarToken}
    (consumed : consumeTerminal input terminal = some after) :
    inputWeight after < inputWeight input := by
  cases input with
  | nil => cases consumed
  | cons token later =>
    simp only [consumeTerminal] at consumed
    split at consumed
    · cases consumed
      simp only [inputWeight, tokenWeight]
      omega
    · split at consumed
      · rename_i first more angle
        split at consumed
        · cases consumed
          have lighter := Terminal.split_lighter (terminal := .closingAngle)
            (by simpa [Terminal.split] using angle)
          simp only [inputWeight, inputWeight_append]
          omega
        · cases consumed
      · split at consumed
        · rename_i first more bar
          split at consumed
          · cases consumed
            have lighter := Terminal.split_lighter (terminal := .expectedBar)
              (by simpa [Terminal.split] using bar)
            simp only [inputWeight, inputWeight_append]
            omega
          · cases consumed
        · cases consumed

/-- What terminals read one after another leave weighs no more than what
they were read from. -/
theorem consumeAll_lighter :
    (terminals : List GrammarToken) → {input rest : List GrammarToken} →
      consumeAll input terminals = some rest → inputWeight rest ≤ inputWeight input
  | [], _, _, consumed => by
    simp only [consumeAll, Option.some.injEq] at consumed
    subst consumed
    exact Nat.le_refl _
  | terminal :: later, input, rest, consumed => by
    simp only [consumeAll] at consumed
    cases first : consumeTerminal input terminal with
    | none => rw [first] at consumed; cases consumed
    | some after =>
      rw [first] at consumed
      exact Nat.le_trans (consumeAll_lighter later consumed)
        (Nat.le_of_lt (consumeTerminal_lighter first))

/-- A derivation leaves no heavier a rest than its input. -/
theorem Derives.lighter {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    inputWeight rest ≤ inputWeight input :=
  consumeAll_lighter _ (Derives.consumes derivation)

/-- The parts of an alternative leave no heavier a rest than their
input. -/
theorem DerivesItems.lighter {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derivation : DerivesItems dialect items input rest children) :
    inputWeight rest ≤ inputWeight input :=
  consumeAll_lighter _ (DerivesItems.consumes derivation)

end FormalModel.Grammar
