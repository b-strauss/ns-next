import FormalModel.Grammar.Weight

/-!
# The levels of the relation stabilize

`Derives` names `lower`, the relation one level down, in its two
negative premises -- the class declaration's reading without a message
pattern only where none with one derives (decision 25), the sequential
slot section only where no simultaneous one does -- and `derivesBelow`
builds the levels (`Derivation.lean`, "The levels"). Two obligations
follow, which the reference parser's theorem rests on, and this module
proves both (`docs/design/formal-model.md`, "The grammar as a
declarative relation"):

- **level stabilization** (`derivesBelow_stable`): above the weight of
  the input at a position, every level gives the same relation there.
  The measure is the input's weight (`inputWeight`), each terminal the
  square of its byte width and one: a negative premise asks about the
  derivation from the position it stands at, and every premise inside
  that derivation stands at least one terminal further on, where the
  weight is lower -- a terminal read whole lowers it by its own weight,
  and a split, whose pieces after the first cover the split token's
  other bytes, each at least one, lowers it too (`Matches.lighter`),
  however many terminals the split leaves;
- **prefix-level completeness** (`derived_at_any_level`): a derivation
  from any position of a text, with any rest, at the whole text's level,
  is the derivation at the position's own level, since the input at the
  position weighs no more than the text.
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
    · exact splitAfterFirst_lighter split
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

/-! ## Moving a derivation to another level -/

/-- Two relations answer the two questions a negative premise asks --
whether a class declaration with a message pattern, and whether a
simultaneous slot section, derives -- alike from every input weighing at
most `bound`. -/
def LowersAgree (first second : Lower) (bound : Nat) : Prop :=
  ∀ dialect input after children, inputWeight input ≤ bound →
    (first dialect .classDeclaration input after (.node .classDeclaration 0 children) ↔
      second dialect .classDeclaration input after (.node .classDeclaration 0 children)) ∧
    (first dialect .slotSection input after (.node .slotSection 0 children) ↔
      second dialect .slotSection input after (.node .slotSection 0 children))

theorem LowersAgree.symm {first second : Lower} {bound : Nat}
    (agree : LowersAgree first second bound) : LowersAgree second first bound :=
  fun dialect input after children bounded =>
    ⟨(agree dialect input after children bounded).1.symm,
      (agree dialect input after children bounded).2.symm⟩

theorem LowersAgree.mono {first second : Lower} {bound lower : Nat}
    (agree : LowersAgree first second bound) (below : lower ≤ bound) :
    LowersAgree first second lower :=
  fun dialect input after children bounded =>
    agree dialect input after children (Nat.le_trans bounded below)

mutual

/-- A derivation from an input weighing at most `bound` is a derivation
over any lower relation that answers its negative premises' questions
alike there, and it leaves no heavier a rest than its input. -/
theorem Derives.transfer {first second : Lower} {bound : Nat}
    (agree : LowersAgree first second bound) {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (bounded : inputWeight input ≤ bound)
    (derivation : Derives first dialect nonterminal input rest tree) :
    Derives second dialect nonterminal input rest tree ∧ inputWeight rest ≤ inputWeight input :=
  match derivation with
  | .compilationUnitWithLanguageId items selects =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.compilationUnitWithLanguageId moved selects, lighter⟩
  | .compilationUnitWithoutLanguageId items noLanguageId =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.compilationUnitWithoutLanguageId moved noLanguageId, lighter⟩
  | .languageIdWord items follows =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.languageIdWord moved follows, lighter⟩
  | .languageIdName items notWord =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.languageIdName moved notWord, lighter⟩
  | .classCategory items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classCategory moved, lighter⟩
  | .classDeclarationWithFactory items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classDeclarationWithFactory moved, lighter⟩
  | .inheritanceListAndOrBodyBody items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritanceListAndOrBodyBody moved, lighter⟩
  | .inheritanceListAndOrBodyClause items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritanceListAndOrBodyClause moved, lighter⟩
  | .inheritanceClausePrefixed items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritanceClausePrefixed moved, lighter⟩
  | .inheritanceClausePlain items noPrefix =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritanceClausePlain moved noPrefix, lighter⟩
  | .inheritancePrefixOuter items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritancePrefixOuter moved, lighter⟩
  | .inheritancePrefixSelf items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritancePrefixSelf moved, lighter⟩
  | .inheritancePrefixSuper items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inheritancePrefixSuper moved, lighter⟩
  | .messageUnary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageUnary moved, lighter⟩
  | .messageBinary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageBinary moved, lighter⟩
  | .messageKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageKeyword moved, lighter⟩
  | .mixinApplications items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.mixinApplications moved, lighter⟩
  | .classBody items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classBody moved, lighter⟩
  | .classHeader items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classHeader moved, lighter⟩
  | .instanceSide items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.instanceSide moved, lighter⟩
  | .nestedClass items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.nestedClass moved, lighter⟩
  | .classSide items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classSide moved, lighter⟩
  | .slotSectionSimultaneous items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.slotSectionSimultaneous moved, lighter⟩
  | .slotDefinitionWithModifier items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.slotDefinitionWithModifier moved, lighter⟩
  | .slotDefinitionWithoutModifier items noModifier =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.slotDefinitionWithoutModifier moved noModifier, lighter⟩
  | .slotName items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.slotName moved, lighter⟩
  | .lazySlotAlone items noModifier =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.lazySlotAlone moved noModifier, lighter⟩
  | .lazySlotLazyFirst items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.lazySlotLazyFirst moved, lighter⟩
  | .lazySlotModifierFirst items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.lazySlotModifierFirst moved, lighter⟩
  | .methodWithModifier items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.methodWithModifier moved, lighter⟩
  | .methodWithoutModifier items noModifier =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.methodWithoutModifier moved noModifier, lighter⟩
  | .messagePattern items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messagePattern moved, lighter⟩
  | .keywordPatternGeneric items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordPatternGeneric moved, lighter⟩
  | .keywordPatternPlain items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordPatternPlain moved, lighter⟩
  | .binaryPattern items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryPattern moved, lighter⟩
  | .unaryPattern items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.unaryPattern moved, lighter⟩
  | .parameter items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.parameter moved, lighter⟩
  | .returnType items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.returnType moved, lighter⟩
  | .type items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.type moved, lighter⟩
  | .typeExpr items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeExpr moved, lighter⟩
  | .typeTerm items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeTerm moved, lighter⟩
  | .typeFactorPrimary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeFactorPrimary moved, lighter⟩
  | .typeFactorBlock items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeFactorBlock moved, lighter⟩
  | .typeFactorTuple items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeFactorTuple moved, lighter⟩
  | .typeFactorParenthesized items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeFactorParenthesized moved, lighter⟩
  | .typePrimary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typePrimary moved, lighter⟩
  | .typeArguments items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeArguments moved, lighter⟩
  | .tupleType items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.tupleType moved, lighter⟩
  | .blockType items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.blockType moved, lighter⟩
  | .nonEmptyBlockArgList items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.nonEmptyBlockArgList moved, lighter⟩
  | .blockArgTypesKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.blockArgTypesKeyword moved, lighter⟩
  | .blockArgTypesTerm items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.blockArgTypesTerm moved, lighter⟩
  | .keywordTermKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordTermKeyword moved, lighter⟩
  | .keywordTermTerm items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordTermTerm moved, lighter⟩
  | .blockReturnType items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.blockReturnType moved, lighter⟩
  | .classTypeParametersAngled items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classTypeParametersAngled moved, lighter⟩
  | .classTypeParametersBracketed items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classTypeParametersBracketed moved, lighter⟩
  | .typeParameterDecl items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeParameterDecl moved, lighter⟩
  | .typeParameter items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.typeParameter moved, lighter⟩
  | .selectorTypeParameters items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.selectorTypeParameters moved, lighter⟩
  | .whereClause items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.whereClause moved, lighter⟩
  | .whereClauseEntrySetterBound items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.whereClauseEntrySetterBound moved, lighter⟩
  | .whereClauseEntryColons items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.whereClauseEntryColons moved, lighter⟩
  | .whereClauseEntrySetterKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.whereClauseEntrySetterKeyword moved, lighter⟩
  | .setterBoundTerm items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.setterBoundTerm moved, lighter⟩
  | .setterBoundOperator items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.setterBoundOperator moved, lighter⟩
  | .setterTermKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.setterTermKeyword moved, lighter⟩
  | .setterTermTerm items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.setterTermTerm moved, lighter⟩
  | .inferenceExprMessage items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inferenceExprMessage moved, lighter⟩
  | .inferenceExprArgument items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inferenceExprArgument moved, lighter⟩
  | .inferenceExprReceiverType items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inferenceExprReceiverType moved, lighter⟩
  | .inferenceExprReturnType items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.inferenceExprReturnType moved, lighter⟩
  | .argInferenceExpr items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.argInferenceExpr moved, lighter⟩
  | .receiverTypeInferenceExpr items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.receiverTypeInferenceExpr moved, lighter⟩
  | .returnTypeInferenceExpr items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.returnTypeInferenceExpr moved, lighter⟩
  | .messageInferenceExpr items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageInferenceExpr moved, lighter⟩
  | .messageSelectorKeywords items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageSelectorKeywords moved, lighter⟩
  | .messageSelectorBinary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageSelectorBinary moved, lighter⟩
  | .messageSelectorUnary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messageSelectorUnary moved, lighter⟩
  | .genericKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.genericKeyword moved, lighter⟩
  | .genericKeywordMessage items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.genericKeywordMessage moved, lighter⟩
  | .genericKeywordPattern items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.genericKeywordPattern moved, lighter⟩
  | .keywordArgument items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordArgument moved, lighter⟩
  | .codeBody items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.codeBody moved, lighter⟩
  | .statementsReturn items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.statementsReturn moved, lighter⟩
  | .statementsExpression items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.statementsExpression moved, lighter⟩
  | .statementsNone => ⟨.statementsNone, Nat.le_refl _⟩
  | .expression items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.expression moved, lighter⟩
  | .sendExpressionImplicit items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.sendExpressionImplicit moved, lighter⟩
  | .sendExpressionPrimary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.sendExpressionPrimary moved, lighter⟩
  | .messagesUnary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messagesUnary moved, lighter⟩
  | .messagesBinary items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messagesBinary moved, lighter⟩
  | .messagesKeyword items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.messagesKeyword moved, lighter⟩
  | .unaryMessage items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.unaryMessage moved, lighter⟩
  | .binaryMessage items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryMessage moved, lighter⟩
  | .keywordMessageGeneric items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordMessageGeneric moved, lighter⟩
  | .keywordMessagePlain items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.keywordMessagePlain moved, lighter⟩
  | .binaryOperatorSelector items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryOperatorSelector moved, lighter⟩
  | .binaryOperatorEquals items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryOperatorEquals moved, lighter⟩
  | .binaryOperatorLessThan items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryOperatorLessThan moved, lighter⟩
  | .binaryOperatorGreaterThan items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryOperatorGreaterThan moved, lighter⟩
  | .binaryOperatorBar items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryOperatorBar moved, lighter⟩
  | .binaryOperatorDoubleBar items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.binaryOperatorDoubleBar moved, lighter⟩
  | .doubleBarSelector items ends =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.doubleBarSelector moved ends, lighter⟩
  | .specialTokenSelector items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.specialTokenSelector moved, lighter⟩
  | .specialTokenEquals items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.specialTokenEquals moved, lighter⟩
  | .specialTokenLessThan items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.specialTokenLessThan moved, lighter⟩
  | .specialTokenGreaterThan items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.specialTokenGreaterThan moved, lighter⟩
  | .specialTokenBar items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.specialTokenBar moved, lighter⟩
  | .specialTokenDoubleBar items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.specialTokenDoubleBar moved, lighter⟩
  | .cascade items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.cascade moved, lighter⟩
  | .primaryName items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primaryName moved, lighter⟩
  | .primarySelf items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primarySelf moved, lighter⟩
  | .primaryLiteral items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primaryLiteral moved, lighter⟩
  | .primaryBlock items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primaryBlock moved, lighter⟩
  | .primaryParenthesized items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primaryParenthesized moved, lighter⟩
  | .primarySuper items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primarySuper moved, lighter⟩
  | .primaryOuter items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.primaryOuter moved, lighter⟩
  | .literalNumber items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.literalNumber moved, lighter⟩
  | .literalString items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.literalString moved, lighter⟩
  | .literalSymbol items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.literalSymbol moved, lighter⟩
  | .literalTuple items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.literalTuple moved, lighter⟩
  | .literalPattern items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.literalPattern moved, lighter⟩
  | .literalWord items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.literalWord moved, lighter⟩
  | .numberDecimal items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.numberDecimal moved, lighter⟩
  | .numberRadix items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.numberRadix moved, lighter⟩
  | .numberNegative items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.numberNegative moved, lighter⟩
  | .outerSend items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.outerSend moved, lighter⟩
  | .tuple items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.tuple moved, lighter⟩
  | .block items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.block moved, lighter⟩
  | .pattern items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.pattern moved, lighter⟩
  | .patternLiteralNumber items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternLiteralNumber moved, lighter⟩
  | .patternLiteralSymbol items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternLiteralSymbol moved, lighter⟩
  | .patternLiteralString items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternLiteralString moved, lighter⟩
  | .patternLiteralTuple items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternLiteralTuple moved, lighter⟩
  | .patternValueWildcard items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternValueWildcard moved, lighter⟩
  | .patternValueLiteral items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternValueLiteral moved, lighter⟩
  | .patternValueBinding items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternValueBinding moved, lighter⟩
  | .patternValueNested items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.patternValueNested moved, lighter⟩
  | .objectLiteral items =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.objectLiteral moved, lighter⟩
  | .classDeclarationWithoutFactory items noFactoryReading =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.classDeclarationWithoutFactory moved fun ⟨after, children, reading⟩ =>
      noFactoryReading ⟨after, children, ((agree _ _ after children bounded).1).2 reading⟩,
      lighter⟩
  | .slotSectionSequential items noSimultaneousReading =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded items
    ⟨.slotSectionSequential moved fun ⟨after, children, reading⟩ =>
      noSimultaneousReading ⟨after, children, ((agree _ _ after children bounded).2).2 reading⟩,
      lighter⟩

/-- The parts of an alternative from an input weighing at most `bound`
derive the same over any lower relation that answers the negative
premises' questions alike there, and leave no heavier a rest. -/
theorem DerivesItems.transfer {first second : Lower} {bound : Nat}
    (agree : LowersAgree first second bound) {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (bounded : inputWeight input ≤ bound)
    (derivation : DerivesItems first dialect items input rest children) :
    DerivesItems second dialect items input rest children ∧
      inputWeight rest ≤ inputWeight input :=
  match derivation with
  | .done => ⟨.done, Nat.le_refl _⟩
  | .terminal matched later =>
    have lighter := matched.lighter
    let ⟨moved, lighterLater⟩ :=
      DerivesItems.transfer agree (Nat.le_trans (Nat.le_of_lt lighter) bounded) later
    ⟨.terminal matched moved, Nat.le_trans lighterLater (Nat.le_of_lt lighter)⟩
  | .symbol derives later =>
    let ⟨movedDerives, lighter⟩ := Derives.transfer agree bounded derives
    let ⟨moved, lighterLater⟩ := DerivesItems.transfer agree (Nat.le_trans lighter bounded) later
    ⟨.symbol movedDerives moved, Nat.le_trans lighterLater lighter⟩
  | .optionalPresent present later =>
    let ⟨movedPresent, lighter⟩ := DerivesItems.transfer agree bounded present
    let ⟨moved, lighterLater⟩ := DerivesItems.transfer agree (Nat.le_trans lighter bounded) later
    ⟨.optionalPresent movedPresent moved, Nat.le_trans lighterLater lighter⟩
  | .optionalAbsent later =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded later
    ⟨.optionalAbsent moved, lighter⟩
  | .manyMore again =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded again
    ⟨.manyMore moved, lighter⟩
  | .manyDone later =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded later
    ⟨.manyDone moved, lighter⟩
  | .choiceFirst chosen =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded chosen
    ⟨.choiceFirst moved, lighter⟩
  | .choiceLater chosen =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded chosen
    ⟨.choiceLater moved, lighter⟩
  | .touching joined later =>
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded later
    ⟨.touching joined moved, lighter⟩
  | .followedBy ahead later =>
    let ⟨movedAhead, _⟩ := Derives.transfer agree bounded ahead
    let ⟨moved, lighter⟩ := DerivesItems.transfer agree bounded later
    ⟨.followedBy movedAhead moved, lighter⟩

end

/-! ## The levels agree above the weight -/

/-- Two relations answer a negative premise's questions alike from every
input weighing less than `bound`. -/
def LowersAgreeBelow (first second : Lower) (bound : Nat) : Prop :=
  ∀ dialect input after children, inputWeight input < bound →
    (first dialect .classDeclaration input after (.node .classDeclaration 0 children) ↔
      second dialect .classDeclaration input after (.node .classDeclaration 0 children)) ∧
    (first dialect .slotSection input after (.node .slotSection 0 children) ↔
      second dialect .slotSection input after (.node .slotSection 0 children))

theorem LowersAgreeBelow.symm {first second : Lower} {bound : Nat}
    (agree : LowersAgreeBelow first second bound) : LowersAgreeBelow second first bound :=
  fun dialect input after children bounded =>
    ⟨(agree dialect input after children bounded).1.symm,
      (agree dialect input after children bounded).2.symm⟩

theorem LowersAgreeBelow.atMost {first second : Lower} {bound lower : Nat}
    (agree : LowersAgreeBelow first second bound) (below : lower < bound) :
    LowersAgree first second lower :=
  fun dialect input after children bounded =>
    agree dialect input after children (Nat.lt_of_le_of_lt bounded below)

/-- A negative premise's question at the level above `lower` is
answered at the level above `upper` alike, where the two levels below
agree from every input lighter than the question's: the class
declaration with a message pattern and the simultaneous slot section
read a terminal before anything their own negative premises could ask
about, so everything they ask stands on a lighter input. -/
theorem question_transfer {lower upper : Nat} {dialect : Dialect}
    {input after : List GrammarToken} {children : DerivationForest}
    (agree : LowersAgreeBelow (derivesBelow lower) (derivesBelow upper) (inputWeight input)) :
    (derivesBelow (lower + 1) dialect .classDeclaration input after
        (.node .classDeclaration 0 children) →
      derivesBelow (upper + 1) dialect .classDeclaration input after
        (.node .classDeclaration 0 children)) ∧
    (derivesBelow (lower + 1) dialect .slotSection input after
        (.node .slotSection 0 children) →
      derivesBelow (upper + 1) dialect .slotSection input after
        (.node .slotSection 0 children)) := by
  constructor
  · intro question
    change Derives (derivesBelow lower) dialect .classDeclaration input after
      (.node .classDeclaration 0 children) at question
    change Derives (derivesBelow upper) dialect .classDeclaration input after
      (.node .classDeclaration 0 children)
    cases question with
    | classDeclarationWithFactory items =>
      refine .classDeclarationWithFactory ?_
      cases items with
      | optionalPresent present later =>
        cases present with
        | terminal matched done =>
          cases done
          exact .optionalPresent (.terminal matched .done)
            (DerivesItems.transfer (agree.atMost matched.lighter) (Nat.le_refl _) later).1
      | optionalAbsent later =>
        cases later with
        | terminal matched later =>
          exact .optionalAbsent (.terminal matched
            (DerivesItems.transfer (agree.atMost matched.lighter) (Nat.le_refl _) later).1)
  · intro question
    change Derives (derivesBelow lower) dialect .slotSection input after
      (.node .slotSection 0 children) at question
    change Derives (derivesBelow upper) dialect .slotSection input after
      (.node .slotSection 0 children)
    cases question with
    | slotSectionSimultaneous items =>
      refine .slotSectionSimultaneous ?_
      cases items with
      | terminal matched later =>
        exact .terminal matched
          (DerivesItems.transfer (agree.atMost matched.lighter) (Nat.le_refl _) later).1

/-- Every two levels at or above `bound` answer a negative premise's
questions alike from every input lighter than `bound`. -/
theorem questions_agree (bound : Nat) :
    ∀ {lower upper : Nat}, bound ≤ lower → bound ≤ upper →
      LowersAgreeBelow (derivesBelow lower) (derivesBelow upper) bound := by
  induction bound using Nat.strongRecOn with
  | ind bound earlier =>
    intro lower upper lowerAbove upperAbove dialect input after children lighter
    obtain ⟨lowerBelow, rfl⟩ : ∃ level, lower = level + 1 := ⟨lower - 1, by omega⟩
    obtain ⟨upperBelow, rfl⟩ : ∃ level, upper = level + 1 := ⟨upper - 1, by omega⟩
    have agree : LowersAgreeBelow (derivesBelow lowerBelow) (derivesBelow upperBelow)
        (inputWeight input) :=
      earlier (inputWeight input) lighter (by omega) (by omega)
    obtain ⟨classForward, slotForward⟩ := question_transfer (dialect := dialect) (after := after)
      (children := children) agree
    obtain ⟨classBackward, slotBackward⟩ := question_transfer (dialect := dialect)
      (after := after) (children := children) agree.symm
    exact ⟨⟨classForward, classBackward⟩, ⟨slotForward, slotBackward⟩⟩

/-- **Level stabilization**: above the weight of the input at a
position, every level gives the same relation there. -/
-- spec: syntax.peg
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem derivesBelow_stable {lower upper : Nat} {dialect : Dialect}
    {nonterminal : Nonterminal} {input rest : List GrammarToken} {tree : DerivationTree}
    (lowerAbove : inputWeight input < lower) (upperAbove : inputWeight input < upper) :
    Derives (derivesBelow lower) dialect nonterminal input rest tree ↔
      Derives (derivesBelow upper) dialect nonterminal input rest tree := by
  have agree := questions_agree (inputWeight input + 1) lowerAbove upperAbove
  exact ⟨fun derivation => (Derives.transfer (agree.atMost (Nat.lt_succ_self _))
      (Nat.le_refl _) derivation).1,
    fun derivation => (Derives.transfer (agree.symm.atMost (Nat.lt_succ_self _))
      (Nat.le_refl _) derivation).1⟩

/-- A derivation is `Derived` exactly when it derives at any level above
its input's weight. -/
theorem derived_iff_level {lower : Nat} {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree} (above : inputWeight input < lower) :
    Derived dialect nonterminal input rest tree ↔
      Derives (derivesBelow lower) dialect nonterminal input rest tree :=
  derivesBelow_stable (Nat.lt_succ_self _) above

/-- **Prefix-level completeness**: for any list of terminals `text`
weighing at least the input, with any rest, the derivation at `text`'s
level is the one at the input's own level -- so the sub-derivations the
reference parser reads anywhere in a text, whose inputs weigh no more
than the whole text, and which consult the levels below the whole
text's, are the relation's. -/
-- spec: syntax.peg
theorem derived_at_any_level {dialect : Dialect} {nonterminal : Nonterminal}
    {text input rest : List GrammarToken} {tree : DerivationTree}
    (within : inputWeight input ≤ inputWeight text) :
    Derives (derivesBelow (inputWeight text + 1)) dialect nonterminal input rest tree ↔
      Derived dialect nonterminal input rest tree :=
  (derived_iff_level (Nat.lt_succ_of_le within)).symm

/-- A derivation leaves no heavier a rest than its input. -/
theorem Derives.lighter {lower : Lower} {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives lower dialect nonterminal input rest tree) :
    inputWeight rest ≤ inputWeight input :=
  (Derives.transfer (bound := inputWeight input)
    (fun _ _ _ _ _ => ⟨Iff.rfl, Iff.rfl⟩) (Nat.le_refl _) derivation).2

/-- The parts of an alternative leave no heavier a rest than their
input. -/
theorem DerivesItems.lighter {lower : Lower} {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derivation : DerivesItems lower dialect items input rest children) :
    inputWeight rest ≤ inputWeight input :=
  (DerivesItems.transfer (bound := inputWeight input)
    (fun _ _ _ _ _ => ⟨Iff.rfl, Iff.rfl⟩) (Nat.le_refl _) derivation).2

end FormalModel.Grammar
