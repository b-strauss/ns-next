import FormalModel.Grammar.Levels

/-!
# Every derivation is bracket-balanced

`docs/design/formal-model.md`, "What `parse_sound` and `parse_complete`
still need": where the first alternative of a class declaration throws
at its class side,
the second alternative reads the same tokens otherwise, and where what
it reads ends is located by the brackets around it. Every production of the
grammar writes its parentheses, square brackets and braces in pairs,
each optional part, repetition and alternative of a choice balanced on
its own, so every derivation's frontier is balanced in each pair: as
many closing brackets as opening ones, and no prefix with more
(`Derives.balanced`).

A list's *profile* in a pair is its net count, opening minus closing,
and the lowest net count any of its prefixes reaches, the empty one
included; a list is balanced where its profile is `(0, 0)`. The
profile of an alternative's parts is computed from its items alone
(`itemsProfile`), a nonterminal counting as balanced, so that one
decision per production, by evaluation, covers it.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- The three pairs of brackets the grammar nests. -/
inductive BracketPair where
  | parentheses
  | squareBrackets
  | braces
  deriving DecidableEq, Repr

/-- The kind of a pair's opening bracket. -/
def BracketPair.opening : BracketPair → TokenKind
  | .parentheses => .leftParenthesis
  | .squareBrackets => .leftBracket
  | .braces => .leftBrace

/-- The kind of a pair's closing bracket. -/
def BracketPair.closing : BracketPair → TokenKind
  | .parentheses => .rightParenthesis
  | .squareBrackets => .rightBracket
  | .braces => .rightBrace

/-- What a token of the kind adds to the pair's count: one for the
opening bracket, minus one for the closing one. -/
def BracketPair.step (pair : BracketPair) (kind : TokenKind) : Int :=
  if kind = pair.opening then 1 else if kind = pair.closing then -1 else 0

/-- What the token a terminal reads adds to the pair's count: only a
token of exactly a bracket's kind is a bracket. -/
def Terminal.bracketStep (pair : BracketPair) : Terminal → Int
  | .kind expected => pair.step expected
  | _ => 0

/-- Two profiles one after the other: the counts add, and the lowest
count is the first part's or the first's net count and the second's
lowest. -/
def combineProfiles (first second : Int × Int) : Int × Int :=
  (first.1 + second.1, min first.2 (first.1 + second.2))

/-- A list of tokens' profile in the pair: its net count and the lowest
count of its prefixes. -/
def tokensProfile (pair : BracketPair) : List GrammarToken → Int × Int
  | [] => (0, 0)
  | token :: later =>
    combineProfiles (pair.step token.kind, min 0 (pair.step token.kind))
      (tokensProfile pair later)

/-- A balanced part's profile, or none where the part is not balanced. -/
def balancedPart : Option (Int × Int) → Option (Int × Int)
  | some (0, 0) => some (0, 0)
  | _ => none

mutual

/-- An item's profile: a terminal's step, a nonterminal balanced, an
optional part or a repetition balanced if its items are, a choice
balanced if every alternative is, a joined part its items' profile;
none where a part that may be left out or repeated is unbalanced. -/
def itemProfile (pair : BracketPair) : Item → Option (Int × Int)
  | .terminal terminal => some (terminal.bracketStep pair, min 0 (terminal.bracketStep pair))
  | .symbol _ => some (0, 0)
  | .optional inner => balancedPart (itemsProfile pair inner)
  | .many inner => balancedPart (itemsProfile pair inner)
  | .choice alternatives => alternativesProfile pair alternatives
  | .touching inner => itemsProfile pair inner

/-- The profile of items one after another. -/
def itemsProfile (pair : BracketPair) : List Item → Option (Int × Int)
  | [] => some (0, 0)
  | item :: later =>
    match itemProfile pair item, itemsProfile pair later with
    | some first, some second => some (combineProfiles first second)
    | _, _ => none

/-- A choice's profile: balanced if every alternative is. -/
def alternativesProfile (pair : BracketPair) : List (List Item) → Option (Int × Int)
  | [] => some (0, 0)
  | alternative :: others =>
    match balancedPart (itemsProfile pair alternative), alternativesProfile pair others with
    | some _, some _ => some (0, 0)
    | _, _ => none

end

theorem combineProfiles_assoc (first second third : Int × Int) :
    combineProfiles (combineProfiles first second) third =
      combineProfiles first (combineProfiles second third) := by
  simp only [combineProfiles, Prod.mk.injEq]
  constructor <;> omega

/-- A balanced part in front changes no profile whose lowest count is at
most zero. -/
theorem combineProfiles_balanced_left {profile : Int × Int} (lowest : profile.2 ≤ 0) :
    combineProfiles (0, 0) profile = profile := by
  obtain ⟨net, low⟩ := profile
  simp only [combineProfiles, Prod.mk.injEq]
  constructor <;> omega

/-- The empty prefix counts too: no list's lowest count is above zero. -/
theorem tokensProfile_lowest (pair : BracketPair) :
    (tokens : List GrammarToken) → (tokensProfile pair tokens).2 ≤ 0
  | [] => by simp [tokensProfile]
  | token :: later => by
    simp only [tokensProfile, combineProfiles]
    omega

theorem tokensProfile_append (pair : BracketPair) :
    (first second : List GrammarToken) →
      tokensProfile pair (first ++ second) =
        combineProfiles (tokensProfile pair first) (tokensProfile pair second)
  | [], second => by
    simp only [List.nil_append, tokensProfile]
    exact (combineProfiles_balanced_left (tokensProfile_lowest pair second)).symm
  | token :: later, second => by
    simp only [List.cons_append, tokensProfile, tokensProfile_append pair later second,
      combineProfiles_assoc]

theorem balancedPart_eq_some {part : Option (Int × Int)} {balanced : Int × Int}
    (equal : balancedPart part = some balanced) : part = some (0, 0) ∧ balanced = (0, 0) := by
  match part, equal with
  | some (0, 0), equal =>
    simp only [balancedPart, Option.some.injEq] at equal
    exact ⟨rfl, equal.symm⟩

theorem itemsProfile_cons {pair : BracketPair} {item : Item} {later : List Item}
    {profile : Int × Int} (equal : itemsProfile pair (item :: later) = some profile) :
    ∃ first second, itemProfile pair item = some first ∧ itemsProfile pair later = some second ∧
      profile = combineProfiles first second := by
  simp only [itemsProfile] at equal
  split at equal
  · rename_i first second itemEqual laterEqual
    simp only [Option.some.injEq] at equal
    exact ⟨first, second, itemEqual, laterEqual, equal.symm⟩
  · cases equal

theorem alternativesProfile_balanced {pair : BracketPair} :
    {alternatives : List (List Item)} → {profile : Int × Int} →
      alternativesProfile pair alternatives = some profile → profile = (0, 0)
  | [], _, equal => by
    simp only [alternativesProfile, Option.some.injEq] at equal
    exact equal.symm
  | _ :: _, _, equal => by
    simp only [alternativesProfile] at equal
    split at equal
    · simp only [Option.some.injEq] at equal
      exact equal.symm
    · cases equal

mutual

/-- No item's lowest count is above zero. -/
theorem itemProfile_lowest {pair : BracketPair} :
    (item : Item) → {profile : Int × Int} → itemProfile pair item = some profile →
      profile.2 ≤ 0
  | .terminal _, _, equal => by
    simp only [itemProfile, Option.some.injEq] at equal
    subst equal
    exact Int.min_le_left _ _
  | .symbol _, _, equal => by
    simp only [itemProfile, Option.some.injEq] at equal
    subst equal
    exact Int.le_refl _
  | .optional _, _, equal => by
    simp only [itemProfile] at equal
    rw [(balancedPart_eq_some equal).2]
    exact Int.le_refl _
  | .many _, _, equal => by
    simp only [itemProfile] at equal
    rw [(balancedPart_eq_some equal).2]
    exact Int.le_refl _
  | .choice _, _, equal => by
    simp only [itemProfile] at equal
    rw [alternativesProfile_balanced equal]
    exact Int.le_refl _
  | .touching inner, _, equal => by
    simp only [itemProfile] at equal
    exact itemsProfile_lowest inner equal

/-- No items' lowest count is above zero. -/
theorem itemsProfile_lowest {pair : BracketPair} :
    (items : List Item) → {profile : Int × Int} → itemsProfile pair items = some profile →
      profile.2 ≤ 0
  | [], _, equal => by
    simp only [itemsProfile, Option.some.injEq] at equal
    subst equal
    exact Int.le_refl _
  | item :: _, _, equal => by
    obtain ⟨first, second, itemEqual, _, rfl⟩ := itemsProfile_cons equal
    have := itemProfile_lowest item itemEqual
    simp only [combineProfiles]
    omega

end

theorem itemsProfile_append {pair : BracketPair} :
    (first : List Item) → {second : List Item} → {firstProfile secondProfile : Int × Int} →
      itemsProfile pair first = some firstProfile →
      itemsProfile pair second = some secondProfile →
        itemsProfile pair (first ++ second) =
          some (combineProfiles firstProfile secondProfile)
  | [], _, _, _, firstEqual, secondEqual => by
    simp only [itemsProfile, Option.some.injEq] at firstEqual
    subst firstEqual
    rw [List.nil_append, secondEqual,
      combineProfiles_balanced_left (itemsProfile_lowest _ secondEqual)]
  | item :: later, _, _, _, firstEqual, secondEqual => by
    obtain ⟨itemProfileValue, laterProfile, itemEqual, laterEqual, rfl⟩ :=
      itemsProfile_cons firstEqual
    simp only [List.cons_append, itemsProfile, itemEqual,
      itemsProfile_append later laterEqual secondEqual, combineProfiles_assoc]

theorem alternativesProfile_cons {pair : BracketPair} {alternative : List Item}
    {others : List (List Item)} {profile : Int × Int}
    (equal : alternativesProfile pair (alternative :: others) = some profile) :
    itemsProfile pair alternative = some (0, 0) ∧ alternativesProfile pair others = some (0, 0) := by
  simp only [alternativesProfile] at equal
  split at equal
  · rename_i first second firstEqual othersEqual
    refine ⟨(balancedPart_eq_some firstEqual).1, ?_⟩
    rw [othersEqual, alternativesProfile_balanced othersEqual]
  · cases equal

/-- Whether a kind is one of the six brackets. -/
def isBracketKind : TokenKind → Bool
  | .leftParenthesis | .rightParenthesis | .leftBracket | .rightBracket | .leftBrace
  | .rightBrace => true
  | _ => false

/-- A token of no bracket's kind changes no pair's count. -/
theorem BracketPair.step_eq_zero {pair : BracketPair} {kind : TokenKind}
    (notBracket : isBracketKind kind = false) : pair.step kind = 0 := by
  cases pair <;> cases kind <;>
    simp_all [isBracketKind, BracketPair.step, BracketPair.opening, BracketPair.closing]

/-- What a terminal reads adds to a pair's count what the terminal's
class says: only a token of exactly a bracket's kind is a bracket, and a
split's piece is a `>` or a `|`. -/
theorem Matches.bracketStep {pair : BracketPair} {terminal : Terminal}
    {input after : List GrammarToken} {token : GrammarToken}
    (matched : Matches terminal input after token) :
    pair.step token.kind = terminal.bracketStep pair := by
  cases matched with
  | whole accepted =>
    cases terminal
    case kind expected =>
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      simp only [Terminal.bracketStep, accepted]
    all_goals
      simp only [Terminal.bracketStep]
      apply BracketPair.step_eq_zero
      revert accepted
      simp only [Terminal.accepts, TokenCondition.isName, TokenCondition.isNameButNotReserved,
        TokenCondition.isAccessModifier, TokenCondition.isString, TokenCondition.isWord,
        TokenCondition.isSelectorButNotMinus]
      generalize token.kind = kind
      cases kind <;> simp [isBracketKind]
  | closingAngleSplit split =>
    rw [(splitClosingAngle_covers split).2.1]
    cases pair <;> rfl
  | expectedBarSplit split =>
    rw [(splitDoubleBar_covers split).2.1]
    cases pair <;> rfl

theorem combineProfiles_balanced_twice (profile : Int × Int) :
    combineProfiles (0, 0) (combineProfiles (0, 0) profile) = combineProfiles (0, 0) profile := by
  simp only [combineProfiles, Prod.mk.injEq]
  constructor <;> omega

set_option maxHeartbeats 4000000 in
mutual

/-- Every derivation is balanced in each pair of brackets: its frontier
closes every bracket it opens and closes none it did not open. -/
theorem Derives.balanced {pair : BracketPair} {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    tokensProfile pair tree.frontier = (0, 0) :=
  match derivation with
  | .compilationUnitWithLanguageId items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .compilationUnitWithoutLanguageId items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .languageIdWord items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .languageIdName items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classCategory items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classDeclarationWithFactory items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritanceListAndOrBodyBody items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritanceListAndOrBodyClause items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritanceClausePrefixed items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritanceClausePlain items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritancePrefixOuter items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritancePrefixSelf items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inheritancePrefixSuper items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageUnary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageBinary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .mixinApplications items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classBody items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classHeader items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .instanceSide items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .nestedClass items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classSide items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .slotSectionSimultaneous items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .slotDefinitionWithModifier items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .slotDefinitionWithoutModifier items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .slotName items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .lazySlotAlone items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .lazySlotLazyFirst items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .lazySlotModifierFirst items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .methodWithModifier items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .methodWithoutModifier items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messagePattern items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordPatternGeneric items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordPatternPlain items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryPattern items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .unaryPattern items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .parameter items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .returnType items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .type items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeExpr items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeTerm items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeFactorPrimary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeFactorBlock items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeFactorTuple items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeFactorParenthesized items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typePrimary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeArguments items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .tupleType items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .blockType items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .nonEmptyBlockArgList items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .blockArgTypesKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .blockArgTypesTerm items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordTermKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordTermTerm items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .blockReturnType items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classTypeParametersAngled items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classTypeParametersBracketed items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeParameterDecl items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .typeParameter items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .selectorTypeParameters items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .whereClause items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .whereClauseEntrySetterBound items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .whereClauseEntryColons items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .whereClauseEntrySetterKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .setterBoundTerm items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .setterBoundOperator items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .setterTermKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .setterTermTerm items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inferenceExprMessage items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inferenceExprArgument items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inferenceExprReceiverType items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .inferenceExprReturnType items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .argInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .receiverTypeInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .returnTypeInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageInferenceExpr items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageSelectorKeywords items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageSelectorBinary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messageSelectorUnary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .genericKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .genericKeywordMessage items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .genericKeywordPattern items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordArgument items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .codeBody items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .statementsReturn items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .statementsExpression items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .statementsNone => rfl
  | .expression items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .sendExpressionImplicit items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .sendExpressionPrimary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messagesUnary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messagesBinary items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .messagesKeyword items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .unaryMessage items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryMessage items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordMessageGeneric items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .keywordMessagePlain items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryOperatorSelector items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryOperatorEquals items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryOperatorLessThan items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryOperatorGreaterThan items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryOperatorBar items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .binaryOperatorDoubleBar items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .doubleBarSelector items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .specialTokenSelector items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .specialTokenEquals items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .specialTokenLessThan items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .specialTokenGreaterThan items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .specialTokenBar items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .specialTokenDoubleBar items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .cascade items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primaryName items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primarySelf items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primaryLiteral items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primaryBlock items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primaryParenthesized items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primarySuper items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .primaryOuter items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .literalNumber items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .literalString items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .literalSymbol items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .literalTuple items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .literalPattern items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .literalWord items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .numberDecimal items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .numberRadix items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .numberNegative items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .outerSend items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .tuple items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .block items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .pattern items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternLiteralNumber items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternLiteralSymbol items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternLiteralString items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternLiteralTuple items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternValueWildcard items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternValueLiteral items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternValueBinding items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .patternValueNested items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .objectLiteral items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .classDeclarationWithoutFactory items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)
  | .slotSectionSequential items .. => by
    simpa only [DerivationTree.frontier] using
      DerivesItems.profile items (by cases pair <;> decide)

/-- The parts of an alternative have the profile their items give. -/
theorem DerivesItems.profile {pair : BracketPair} {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derivation : DerivesItems dialect items input rest children) {profile : Int × Int}
    (equal : itemsProfile pair items = some profile) :
    tokensProfile pair children.frontier = profile :=
  match derivation with
  | .done => by
    simp only [itemsProfile, Option.some.injEq] at equal
    subst equal
    rfl
  | .terminal matched later => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile, Option.some.injEq] at itemEqual
    subst itemEqual
    simp only [DerivationForest.frontier, DerivationTree.frontier, List.singleton_append,
      tokensProfile, Matches.bracketStep matched, DerivesItems.profile later laterEqual]
  | .symbol derives later => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile, Option.some.injEq] at itemEqual
    subst itemEqual
    simp only [DerivationForest.frontier, tokensProfile_append, Derives.balanced derives,
      DerivesItems.profile later laterEqual]
  | .optionalPresent present later => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    obtain ⟨innerEqual, rfl⟩ := balancedPart_eq_some itemEqual
    simp only [DerivationForest.frontier_append, tokensProfile_append,
      DerivesItems.profile present innerEqual, DerivesItems.profile later laterEqual]
  | .optionalAbsent later => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    obtain ⟨-, rfl⟩ := balancedPart_eq_some itemEqual
    rw [DerivesItems.profile later laterEqual,
      combineProfiles_balanced_left (itemsProfile_lowest _ laterEqual)]
  | .manyMore again => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    obtain ⟨innerEqual, rfl⟩ := balancedPart_eq_some itemEqual
    rw [DerivesItems.profile again (itemsProfile_append _ innerEqual equal),
      combineProfiles_balanced_twice]
  | .manyDone later => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    obtain ⟨-, rfl⟩ := balancedPart_eq_some itemEqual
    rw [DerivesItems.profile later laterEqual,
      combineProfiles_balanced_left (itemsProfile_lowest _ laterEqual)]
  | .choiceFirst chosen => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    obtain ⟨firstEqual, -⟩ := alternativesProfile_cons itemEqual
    rw [alternativesProfile_balanced itemEqual]
    exact DerivesItems.profile chosen (itemsProfile_append _ firstEqual laterEqual)
  | .choiceLater chosen => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    obtain ⟨-, othersEqual⟩ := alternativesProfile_cons itemEqual
    rw [alternativesProfile_balanced itemEqual]
    exact DerivesItems.profile chosen (by simp only [itemsProfile, itemProfile, othersEqual,
      laterEqual])
  | .touching _ later => by
    obtain ⟨first, second, itemEqual, laterEqual, rfl⟩ := itemsProfile_cons equal
    simp only [itemProfile] at itemEqual
    exact DerivesItems.profile later (itemsProfile_append _ itemEqual laterEqual)

end

/-- No list's lowest count is above its net count: the whole list is
one of its prefixes. -/
theorem tokensProfile_lowest_le_net (pair : BracketPair) :
    (tokens : List GrammarToken) → (tokensProfile pair tokens).2 ≤ (tokensProfile pair tokens).1
  | [] => by simp [tokensProfile]
  | token :: later => by
    have := tokensProfile_lowest_le_net pair later
    simp only [tokensProfile, combineProfiles]
    omega

/-- Where the count never falls below where it ends, a closing bracket
right after is the first the stretch does not match: two such stretches
from the same start, ending at the same count, are one, and so are the
brackets and what follows them. -/
theorem first_unmatched_closing {pair : BracketPair} :
    (first : List GrammarToken) → {second firstRest secondRest : List GrammarToken} →
      {firstClosing secondClosing : GrammarToken} →
      (tokensProfile pair first).1 = (tokensProfile pair second).1 →
      (tokensProfile pair first).2 = (tokensProfile pair first).1 →
      (tokensProfile pair second).2 = (tokensProfile pair second).1 →
      pair.step firstClosing.kind = -1 → pair.step secondClosing.kind = -1 →
      first ++ firstClosing :: firstRest = second ++ secondClosing :: secondRest →
        first = second ∧ firstClosing = secondClosing ∧ firstRest = secondRest
  | [], [], _, _, _, _, _, _, _, _, _, same => by
    simp only [List.nil_append, List.cons.injEq] at same
    exact ⟨rfl, same⟩
  | [], token :: later, _, _, _, _, nets, _, secondLowest, firstCloses, _, same => by
    simp only [List.nil_append, List.cons_append, List.cons.injEq] at same
    obtain ⟨rfl, -⟩ := same
    have := tokensProfile_lowest_le_net pair later
    simp only [tokensProfile, combineProfiles, firstCloses] at nets secondLowest
    omega
  | token :: later, [], _, _, _, _, nets, firstLowest, _, _, secondCloses, same => by
    simp only [List.nil_append, List.cons_append, List.cons.injEq] at same
    obtain ⟨rfl, -⟩ := same
    have := tokensProfile_lowest_le_net pair later
    simp only [tokensProfile, combineProfiles, secondCloses] at nets firstLowest
    omega
  | token :: later, otherToken :: otherLater, _, _, _, _, nets, firstLowest, secondLowest,
      firstCloses, secondCloses, same => by
    simp only [List.cons_append, List.cons.injEq] at same
    obtain ⟨rfl, same⟩ := same
    have firstBound := tokensProfile_lowest_le_net pair later
    have secondBound := tokensProfile_lowest_le_net pair otherLater
    simp only [tokensProfile, combineProfiles] at nets firstLowest secondLowest
    obtain ⟨rfl, closings, rests⟩ := first_unmatched_closing later (by omega) (by omega)
      (by omega) firstCloses secondCloses same
    exact ⟨rfl, closings, rests⟩

/-- Two balanced stretches from the same start, each followed by a
closing bracket of the pair, end at the same closing bracket. -/
theorem balanced_closing_unique {pair : BracketPair}
    {first second firstRest secondRest : List GrammarToken}
    {firstClosing secondClosing : GrammarToken}
    (firstBalanced : tokensProfile pair first = (0, 0))
    (secondBalanced : tokensProfile pair second = (0, 0))
    (firstCloses : pair.step firstClosing.kind = -1)
    (secondCloses : pair.step secondClosing.kind = -1)
    (same : first ++ firstClosing :: firstRest = second ++ secondClosing :: secondRest) :
    first = second ∧ firstClosing = secondClosing ∧ firstRest = secondRest :=
  first_unmatched_closing first (by rw [firstBalanced, secondBalanced])
    (by rw [firstBalanced]) (by rw [secondBalanced]) firstCloses secondCloses same

/-! ## The profile carried over to the input

A derivation reads its frontier from its input (`Derives.consumes`),
each terminal the token itself or the first piece of a split. A split's
pieces are a `>` or a `|` and a rest of kinds a selector's characters are
read as (`continuesSelector`, decision 28), never a bracket, so the
input a derivation consumes has its frontier's profile in every pair,
and what it leaves is the rest of the input with bracket-free pieces in
front (`consumeAll_carries`). So two balanced readings from one input,
each followed by a closing bracket, leave the same input
(`balanced_rests_agree`), whatever reads them. -/

/-- No token of the list is a bracket. -/
def BracketFree (pieces : List GrammarToken) : Prop :=
  ∀ piece ∈ pieces, isBracketKind piece.kind = false

theorem bracketFree_nil : BracketFree [] := fun _ member => nomatch member

/-- A selector's characters are never read as a bracket. -/
theorem isBracketKind_of_continuesSelector {kind : TokenKind}
    (continues : continuesSelector kind = true) : isBracketKind kind = false := by
  cases kind <;> simp_all [continuesSelector, isBracketKind]

/-- A bracket-free list is balanced in every pair. -/
theorem tokensProfile_bracketFree {pair : BracketPair} :
    {pieces : List GrammarToken} → BracketFree pieces → tokensProfile pair pieces = (0, 0)
  | [], _ => rfl
  | piece :: later, free => by
    have head := BracketPair.step_eq_zero (pair := pair) (free piece (List.mem_cons_self ..))
    have tail := tokensProfile_bracketFree (pair := pair) (pieces := later)
      fun other member => free other (List.mem_cons_of_mem _ member)
    simp only [tokensProfile, head, tail, combineProfiles]
    decide

/-- A terminal read from the input is its first token, of the same step
in every pair, or a split's first piece, the split's other pieces left
in front of the rest. -/
theorem consumeTerminal_carries {input rest : List GrammarToken} {terminal : GrammarToken}
    (consumed : consumeTerminal input terminal = some rest) :
    ∃ token suffix pieces, input = token :: suffix ∧ rest = pieces ++ suffix ∧
      BracketFree pieces ∧ ∀ pair : BracketPair, pair.step token.kind = pair.step terminal.kind := by
  cases input with
  | nil => simp [consumeTerminal] at consumed
  | cons token later =>
    by_cases same : token = terminal
    · subst same
      simp only [consumeTerminal, ite_true, Option.some.injEq] at consumed
      subst consumed
      exact ⟨token, later, [], rfl, rfl, bracketFree_nil, fun _ => rfl⟩
    · cases angle : splitClosingAngle token with
      | some split =>
        obtain ⟨first, more⟩ := split
        by_cases isFirst : first = terminal
        · subst isFirst
          simp only [consumeTerminal, same, angle, ite_true, ite_false,
            Option.some.injEq] at consumed
          subst consumed
          obtain ⟨selector, angleKind, _, _, kinds, _⟩ := splitClosingAngle_covers angle
          refine ⟨token, later, more, rfl, rfl,
            fun piece member => isBracketKind_of_continuesSelector (kinds piece member),
            fun pair => ?_⟩
          rw [selector, angleKind]
          cases pair <;> rfl
        · simp [consumeTerminal, same, angle, isFirst] at consumed
      | none =>
        cases bar : splitDoubleBar token with
        | some split =>
          obtain ⟨first, more⟩ := split
          by_cases isFirst : first = terminal
          · subst isFirst
            simp only [consumeTerminal, same, angle, bar, ite_true, ite_false,
              Option.some.injEq] at consumed
            subst consumed
            obtain ⟨bars, barKind, _, kinds, _, _⟩ := splitDoubleBar_covers bar
            refine ⟨token, later, more, rfl, rfl,
              fun piece member => by rw [kinds piece member]; rfl, fun pair => ?_⟩
            rw [bars, barKind]
            cases pair <;> rfl
          · simp [consumeTerminal, same, angle, bar, isFirst] at consumed
        | none => simp [consumeTerminal, same, angle, bar] at consumed

/-- What a frontier is read from: a part of the input of the frontier's
profile in every pair, and the input after it, with bracket-free pieces
of a split in front, left. -/
theorem consumeAll_carries :
    (frontier : List GrammarToken) → {input rest : List GrammarToken} →
      consumeAll input frontier = some rest →
        ∃ consumed suffix pieces, input = consumed ++ suffix ∧ rest = pieces ++ suffix ∧
          BracketFree pieces ∧
          ∀ pair : BracketPair, tokensProfile pair consumed = tokensProfile pair frontier
  | [], input, rest, consumed => by
    simp only [consumeAll] at consumed
    cases consumed
    exact ⟨[], input, [], rfl, rfl, bracketFree_nil, fun _ => rfl⟩
  | terminal :: later, input, rest, consumed => by
    simp only [consumeAll] at consumed
    cases first : consumeTerminal input terminal with
    | none => simp [first] at consumed
    | some middle =>
      simp only [first, Option.bind_some] at consumed
      obtain ⟨token, suffix, pieces, rfl, rfl, free, steps⟩ := consumeTerminal_carries first
      obtain ⟨laterConsumed, laterSuffix, laterPieces, middleIs, rfl, laterFree, profiles⟩ :=
        consumeAll_carries later consumed
      rcases List.append_eq_append_iff.mp middleIs with
        ⟨extra, laterIs, suffixIs⟩ | ⟨extra, piecesIs, laterSuffixIs⟩
      · -- The later terminals read past the pieces, into the input.
        subst laterIs suffixIs
        refine ⟨token :: extra, laterSuffix, laterPieces, by simp, rfl, laterFree,
          fun pair => ?_⟩
        have extraProfile := profiles pair
        rw [tokensProfile_append, tokensProfile_bracketFree free,
          combineProfiles_balanced_left (tokensProfile_lowest pair extra)] at extraProfile
        simp only [tokensProfile, steps pair, extraProfile]
      · -- The later terminals read within the pieces.
        subst piecesIs laterSuffixIs
        refine ⟨[token], suffix, laterPieces ++ extra, rfl, by simp,
          fun piece member => ?_, fun pair => ?_⟩
        · rcases List.mem_append.mp member with inLater | inExtra
          · exact laterFree piece inLater
          · exact free piece (List.mem_append_right _ inExtra)
        · have readFree : BracketFree laterConsumed :=
            fun piece member => free piece (List.mem_append_left _ member)
          have laterProfile := profiles pair
          rw [tokensProfile_bracketFree readFree] at laterProfile
          simp only [tokensProfile, steps pair, ← laterProfile]

/-- A derivation consumes a part of its input of its frontier's profile
in every pair, and leaves the input after it with bracket-free pieces in
front. -/
theorem Derives.carries {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    ∃ consumed suffix pieces, input = consumed ++ suffix ∧ rest = pieces ++ suffix ∧
      BracketFree pieces ∧
      ∀ pair : BracketPair, tokensProfile pair consumed = tokensProfile pair tree.frontier :=
  consumeAll_carries _ derivation.consumes

/-- What a frontier leaves where a closing bracket follows is the rest
of the input after a part of the frontier's profile: no piece of a split
stands in front of a bracket. -/
theorem consumeAll_before_closing {pair : BracketPair} {frontier input rest : List GrammarToken}
    (consumed : consumeAll input frontier = some rest)
    (closes : ∃ token later, rest = token :: later ∧ pair.step token.kind = -1) :
    ∃ part, input = part ++ rest ∧ tokensProfile pair part = tokensProfile pair frontier := by
  obtain ⟨part, suffix, pieces, rfl, rfl, free, profiles⟩ := consumeAll_carries frontier consumed
  obtain ⟨token, later, restIs, closing⟩ := closes
  cases pieces with
  | nil => exact ⟨part, by simp, profiles pair⟩
  | cons piece more =>
    simp only [List.cons_append, List.cons.injEq] at restIs
    obtain ⟨rfl, -⟩ := restIs
    rw [BracketPair.step_eq_zero (free piece (List.mem_cons_self ..))] at closing
    cases closing

/-- Two balanced frontiers read from one input, each followed by a
closing bracket of the pair, leave the same input: the shorter part of
the input they consume would be followed in the longer by an unmatched
closing bracket. -/
theorem balanced_rests_agree {pair : BracketPair}
    {input first second firstRest secondRest : List GrammarToken}
    (firstConsumed : consumeAll input first = some firstRest)
    (secondConsumed : consumeAll input second = some secondRest)
    (firstBalanced : tokensProfile pair first = (0, 0))
    (secondBalanced : tokensProfile pair second = (0, 0))
    (firstCloses : ∃ token later, firstRest = token :: later ∧ pair.step token.kind = -1)
    (secondCloses : ∃ token later, secondRest = token :: later ∧ pair.step token.kind = -1) :
    firstRest = secondRest := by
  obtain ⟨firstPart, firstIs, firstProfile⟩ := consumeAll_before_closing firstConsumed firstCloses
  obtain ⟨secondPart, secondIs, secondProfile⟩ :=
    consumeAll_before_closing secondConsumed secondCloses
  rw [firstBalanced] at firstProfile
  rw [secondBalanced] at secondProfile
  have unmatched : ∀ {shorter longer extra rest : List GrammarToken},
      tokensProfile pair shorter = (0, 0) → tokensProfile pair longer = (0, 0) →
      longer = shorter ++ extra → rest = extra ++ (rest.drop extra.length) →
      (∃ token later, rest = token :: later ∧ pair.step token.kind = -1) → extra = [] := by
    intro shorter longer extra rest shorterProfile longerProfile longerIs restIs closes
    cases extra with
    | nil => rfl
    | cons token more =>
      obtain ⟨closing, later, restCons, steps⟩ := closes
      rw [restCons, List.cons_append, List.cons.injEq] at restIs
      obtain ⟨rfl, -⟩ := restIs
      rw [longerIs, tokensProfile_append, shorterProfile] at longerProfile
      have lowest := tokensProfile_lowest pair more
      simp only [tokensProfile, steps, combineProfiles, Prod.mk.injEq] at longerProfile
      omega
  rcases List.append_eq_append_iff.mp (firstIs.symm.trans secondIs) with
    ⟨extra, longerIs, restIs⟩ | ⟨extra, longerIs, restIs⟩
  · have empty := unmatched firstProfile secondProfile longerIs
      (by rw [restIs, List.drop_left]) firstCloses
    subst empty
    simpa using restIs
  · have empty := unmatched secondProfile firstProfile longerIs
      (by rw [restIs, List.drop_left]) secondCloses
    subst empty
    simpa using restIs.symm

end FormalModel.Grammar
