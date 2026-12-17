import FormalModel.Grammar.PegTable
import FormalModel.Grammar.PegMemo

/-!
# The PEG's admissibility, and the reference parser

Ford's well-formedness of a parsing expression grammar (Ford 2004,
§3.6), which the interpreter's totality and the book's reading rest on:
no nonterminal calls itself, directly or through others, without reading
first, and no repetition repeats an expression that can succeed without
reading (`r[syntax.peg]`). `admissible` decides both for a table and a
ranking of its nonterminals, the ranking a certificate -- every
nonterminal called at the position a nonterminal is entered at ranks
below it -- that `grammarRanks` computes and the kernel checks
(`grammarTable_admissible`). The interpreter (`Peg.lean`) uses the same
ranks as its measure; where they fail it answers a failure, which the
certificate proves cannot happen.

`parse` is the reference parser (`docs/design/formal-model.md`, "The
reference parser"): the start symbol run on the tokens, a derivation
that reaches the end-of-input token then held to the tree's conditions
(decision 37).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## The nonterminals -/

/-- Every nonterminal, in the order of their constructors, so that a
nonterminal's place in the list is its constructor's index. -/
def allNonterminals : List Nonterminal :=
  [.compilationUnit, .languageId, .classCategory, .classDeclaration, .inheritanceListAndOrBody,
    .inheritanceClause, .inheritancePrefix, .message, .mixinApplications, .classBody,
    .classHeader, .instanceSide, .nestedClass, .classSide, .slotSection, .slotDefinition,
    .slotName, .lazySlot, .method, .messagePattern, .keywordPattern, .binaryPattern,
    .unaryPattern, .parameter, .returnType, .type, .typeExpr, .typeTerm, .typeFactor,
    .typePrimary, .typeArguments, .tupleType, .blockType, .nonEmptyBlockArgList,
    .blockArgTypes, .keywordTerm, .blockReturnType, .classTypeParameters, .typeParameterDecl,
    .typeParameter, .selectorTypeParameters, .whereClause, .whereClauseEntry, .setterBound,
    .setterTerm, .inferenceExpr, .argInferenceExpr, .receiverTypeInferenceExpr,
    .returnTypeInferenceExpr, .messageInferenceExpr, .messageSelector, .genericKeyword,
    .genericKeywordMessage, .genericKeywordPattern, .keywordArgument, .codeBody, .statements,
    .expression, .sendExpression, .messages, .unaryMessage, .binaryMessage, .keywordMessage,
    .binaryOperator, .doubleBarSelector, .specialToken, .cascade, .primary, .literal, .number,
    .outerSend, .tuple, .block, .pattern, .patternLiteral, .patternValue, .objectLiteral,
    .classFactory, .clauseUnaryMessage, .clauseBinaryMessage, .clauseKeywordArgument,
    .interpolation, .receiverClause]

/-- The list holds every nonterminal at its constructor's index, so that
a ranking stored as a list covers them all. -/
theorem allNonterminals_index (nonterminal : Nonterminal) :
    allNonterminals[nonterminal.ctorIdx]? = some nonterminal := by
  cases nonterminal <;> rfl

/-! ## Nullable expressions -/

mutual

/-- Whether an expression can succeed without reading, given which
nonterminals can: a predicate, an optional part and a repetition always
can, a terminal never, a throw, a join and a level as their expression
does (Ford 2004, §3.6). -/
def PegExpression.nullableWith (nullable : List Nonterminal) : PegExpression → Bool
  | .terminal _ => false
  | .nonterminal called => nullable.contains called
  | .sequence items => PegExpression.allNullableWith nullable items
  | .choice alternatives => PegExpression.anyNullableWith nullable alternatives
  | .labeledChoice alternatives => PegExpression.anyNullableWith nullable alternatives
  | .star _ => true
  | .plus inner => inner.nullableWith nullable
  | .optional _ => true
  | .notFollowedBy _ => true
  | .followedBy _ => true
  | .throwing inner _ => inner.nullableWith nullable
  | .touching inner => inner.nullableWith nullable
  | .level inner => inner.nullableWith nullable
  | .opensLevel inner => inner.nullableWith nullable

/-- Whether every expression of a list can succeed without reading. -/
def PegExpression.allNullableWith (nullable : List Nonterminal) : List PegExpression → Bool
  | [] => true
  | item :: later =>
    item.nullableWith nullable && PegExpression.allNullableWith nullable later

/-- Whether some expression of a list can succeed without reading. -/
def PegExpression.anyNullableWith (nullable : List Nonterminal) : List PegExpression → Bool
  | [] => false
  | item :: later =>
    item.nullableWith nullable || PegExpression.anyNullableWith nullable later

end

/-- The nullable nonterminals of a table, the least fixpoint: iterated
from none until a round adds none, at most once a nonterminal. -/
def nullableNonterminals (table : Nonterminal → PegExpression) : List Nonterminal :=
  go allNonterminals.length []
where
  go : Nat → List Nonterminal → List Nonterminal
    | 0, nullable => nullable
    | rounds + 1, nullable =>
      let next := allNonterminals.filter fun nonterminal =>
        (table nonterminal).nullableWith nullable
      if next.length == nullable.length then nullable else go rounds next

/-! ## Calls at the same position -/

mutual

/-- The nonterminals an expression calls at the position it begins at:
its first parts' calls, through every part before them that can succeed
without reading, a predicate's included. -/
def PegExpression.leftCalls (nullable : List Nonterminal) : PegExpression → List Nonterminal
  | .terminal _ => []
  | .nonterminal called => [called]
  | .sequence items => PegExpression.sequenceLeftCalls nullable items
  | .choice alternatives => PegExpression.choiceLeftCalls nullable alternatives
  | .labeledChoice alternatives => PegExpression.choiceLeftCalls nullable alternatives
  | .star inner => inner.leftCalls nullable
  | .plus inner => inner.leftCalls nullable
  | .optional inner => inner.leftCalls nullable
  | .notFollowedBy inner => inner.leftCalls nullable
  | .followedBy inner => inner.leftCalls nullable
  | .throwing inner _ => inner.leftCalls nullable
  | .touching inner => inner.leftCalls nullable
  | .level inner => inner.leftCalls nullable
  | .opensLevel inner => inner.leftCalls nullable

/-- A sequence's calls at its position: each item's, as long as the
items before it can succeed without reading. -/
def PegExpression.sequenceLeftCalls (nullable : List Nonterminal) :
    List PegExpression → List Nonterminal
  | [] => []
  | item :: later =>
    item.leftCalls nullable ++
      (if item.nullableWith nullable then PegExpression.sequenceLeftCalls nullable later
       else [])

/-- A choice's calls at its position: every alternative's. -/
def PegExpression.choiceLeftCalls (nullable : List Nonterminal) :
    List PegExpression → List Nonterminal
  | [] => []
  | alternative :: later =>
    alternative.leftCalls nullable ++ PegExpression.choiceLeftCalls nullable later

end

/-! ## Repetitions -/

mutual

/-- Whether no repetition in an expression repeats an expression that
can succeed without reading. -/
def PegExpression.repetitionsRead (nullable : List Nonterminal) : PegExpression → Bool
  | .terminal _ => true
  | .nonterminal _ => true
  | .sequence items => PegExpression.allRepetitionsRead nullable items
  | .choice alternatives => PegExpression.allRepetitionsRead nullable alternatives
  | .labeledChoice alternatives => PegExpression.allRepetitionsRead nullable alternatives
  | .star inner => !inner.nullableWith nullable && inner.repetitionsRead nullable
  | .plus inner => !inner.nullableWith nullable && inner.repetitionsRead nullable
  | .optional inner => inner.repetitionsRead nullable
  | .notFollowedBy inner => inner.repetitionsRead nullable
  | .followedBy inner => inner.repetitionsRead nullable
  | .throwing inner _ => inner.repetitionsRead nullable
  | .touching inner => inner.repetitionsRead nullable
  | .level inner => inner.repetitionsRead nullable
  | .opensLevel inner => inner.repetitionsRead nullable

/-- Whether every expression of a list passes `repetitionsRead`. -/
def PegExpression.allRepetitionsRead (nullable : List Nonterminal) :
    List PegExpression → Bool
  | [] => true
  | item :: later =>
    item.repetitionsRead nullable && PegExpression.allRepetitionsRead nullable later

end

/-! ## Ranks -/

/-- A ranking's value for a nonterminal: its entry at the nonterminal's
constructor index. -/
def rankOf (ranks : List Nat) (nonterminal : Nonterminal) : Nat :=
  ranks.getD nonterminal.ctorIdx 0

/-- The ranks of a call graph by height: a nonterminal one above the
highest it calls at its position, iterated until a round changes none,
at most once a nonterminal and once more. A graph with a cycle never
settles, and its ranks fail `admissible`. -/
def ranksOf (calls : List (List Nonterminal)) : List Nat :=
  go (allNonterminals.length + 1) (allNonterminals.map fun _ => 0)
where
  go : Nat → List Nat → List Nat
    | 0, ranks => ranks
    | rounds + 1, ranks =>
      let next := calls.map fun called =>
        called.foldl (fun highest callee => max highest (rankOf ranks callee + 1)) 0
      if next == ranks then ranks else go rounds next

/-- What every nonterminal of both dialects' tables calls at the
position it is entered at, at its constructor's index. -/
def grammarLeftCalls : List (List Nonterminal) :=
  allNonterminals.map fun nonterminal =>
    (grammarTable .newspeak3 nonterminal).leftCalls (nullableNonterminals (grammarTable .newspeak3)) ++
      (grammarTable .newspeakNext nonterminal).leftCalls
        (nullableNonterminals (grammarTable .newspeakNext))

/-- The ranks of the book's PEG, the certificate `admissible` checks. -/
def grammarRanks : List Nat := ranksOf grammarLeftCalls

/-- A nonterminal's rank in the book's PEG. -/
def grammarRank (nonterminal : Nonterminal) : Nat := rankOf grammarRanks nonterminal

/-- The bound above every rank, which a parse begins with and every read
terminal restores. -/
def grammarTop : Nat := grammarRanks.foldl max 0 + 1

/-! ## Admissibility -/

/-- Ford's well-formedness of `table` under `rank` (Ford 2004, §3.6;
`r[syntax.peg]`): every nonterminal a production calls at the position
it is entered at ranks below the production's own, so that no
nonterminal recurses on the left, and no repetition repeats an
expression that can succeed without reading. -/
-- spec: syntax.peg
def admissible (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) : Bool :=
  let nullable := nullableNonterminals table
  allNonterminals.all fun nonterminal =>
    ((table nonterminal).leftCalls nullable).all (fun callee => rank callee < rank nonterminal) &&
      (table nonterminal).repetitionsRead nullable

mutual

/-- Whether an expression enters a nesting level. -/
def PegExpression.entersLevel : PegExpression → Bool
  | .level _ | .opensLevel _ => true
  | .sequence items | .choice items | .labeledChoice items => anyEntersLevel items
  | .star inner | .plus inner | .optional inner | .notFollowedBy inner | .followedBy inner
  | .throwing inner _ | .touching inner => inner.entersLevel
  | .terminal _ | .nonterminal _ => false

/-- Whether an expression of a list enters a nesting level. -/
def anyEntersLevel : List PegExpression → Bool
  | [] => false
  | item :: later => item.entersLevel || anyEntersLevel later

end

/-- The memoized interpreter keeps the outcomes of exactly the
nonterminals whose productions enter a nesting level, in both dialects
(`memoized`). -/
theorem memoized_enters_level :
    allNonterminals.all (fun nonterminal =>
      memoized nonterminal == (grammarTable .newspeak3 nonterminal).entersLevel &&
        memoized nonterminal == (grammarTable .newspeakNext nonterminal).entersLevel) = true := by
  decide +kernel

/-- The book's PEG is admissible in both dialects, under the ranks the
interpreter measures by: the kernel checks the certificate. -/
-- spec: syntax.peg
theorem grammarTable_admissible :
    admissible (grammarTable .newspeak3) grammarRank = true ∧
      admissible (grammarTable .newspeakNext) grammarRank = true := by
  decide +kernel

/-! ## The first condition a tree breaks -/

/-- The token a node's broken condition points at, by which the
conditions a tree breaks are ordered: the reserved word, the language
id, the module class's access modifier, the number. -/
def conditionToken (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) : RefusalRule → Option GrammarToken
  | .reservedWord =>
    match nonterminal, alternative with
    | .classDeclaration, _ => children.leafAfterClass
    | .inheritancePrefix, _ => children.leaves[1]?
    | .outerSend, _ => children.leaves[1]?
    | .classTypeParameters, _ => children.leaves.find? TokenCondition.isReservedWord
    | .selectorTypeParameters, _ => children.leaves.find? TokenCondition.isReservedWord
    | .expression, _ =>
      children.leaves.find? fun token =>
        token.kind == .setterKeyword && Lexical.isReservedWord (setterTarget token)
    | .unaryMessage, _ =>
      children.leaves.find? fun token =>
        token.kind != .eventualSendOperator && TokenCondition.isReservedWord token
    | .message, 0 => children.leaves.find? TokenCondition.isReservedWord
    | _, _ => children.firstLeaf
  | .languageIdUnknown =>
    match children.childAt 0 with
    | some (.node _ _ idChildren) => idChildren.firstLeaf
    | _ => none
  | .moduleClassAccess =>
    children.toList.findSome? fun child =>
      match child with
      | .node .classDeclaration _ classChildren => classChildren.firstLeaf
      | _ => none
  | .literalNumber =>
    match (if nonterminal == .argInferenceExpr then children.childAt 1 else children.childAt 0) with
    | some (.node _ _ numberChildren) => numberChildren.firstLeaf
    | _ => none
  | _ => children.firstLeaf

/-- The offset a broken condition points at. -/
def conditionOffset (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) (rule : RefusalRule) : Nat :=
  ((conditionToken nonterminal alternative children rule).map (·.start)).getD 0

/-- The earlier of two broken conditions by offset, the first found
where they point at one. -/
def earlierCondition : Option (Nat × RefusalRule) → Nat × RefusalRule →
    Option (Nat × RefusalRule)
  | none, found => some found
  | some best, found => if found.1 < best.1 then some found else some best

mutual

/-- The weight of a tree, which the walk for its conditions lowers. -/
def DerivationTree.walkWeight : DerivationTree → Nat
  | .leaf _ => 1
  | .node _ _ children => children.walkWeight + 1

/-- The weight of a forest. -/
def DerivationForest.walkWeight : DerivationForest → Nat
  | .nil => 1
  | .cons head tail => head.walkWeight + tail.walkWeight

end

/-- The weight of a walk's forests still to visit. -/
def pendingWeight : List DerivationForest → Nat
  | [] => 0
  | forest :: later => forest.walkWeight +
      pendingWeight later

/-- Walks forests still to visit, keeping the earliest condition broken
so far: a loop over a list on the heap, so that a tree nested as deep as
a long chain of statements walks without the native stack growing. -/
def firstConditionWalk : List DerivationForest → Option (Nat × RefusalRule) →
    Option (Nat × RefusalRule)
  | [], best => best
  | .nil :: later, best => firstConditionWalk later best
  | .cons (.leaf _) tail :: later, best => firstConditionWalk (tail :: later) best
  | .cons (.node nonterminal alternative children) tail :: later, best =>
    let found := (localRefusals nonterminal alternative children).foldl
      (fun kept rule => earlierCondition kept (conditionOffset nonterminal alternative children rule, rule))
      best
    firstConditionWalk (children :: tail :: later) found
termination_by pending => pendingWeight pending
decreasing_by
  all_goals simp only [pendingWeight, DerivationTree.walkWeight,
    DerivationForest.walkWeight]
  all_goals omega

/-- The first condition a tree breaks in the order of the text
(decision 37): the broken condition whose token comes first, none for a
tree no node of which breaks one. The nesting limit is no condition of a
derived tree: the parse throws it where it enters a level past the limit. -/
-- spec: syntax.peg
-- spec: syntax.reserved-word
-- spec: syntax.language-id.unknown
-- spec: syntax.module-class-access
-- spec: syntax.literal.number
def firstCondition (tree : DerivationTree) : Option RefusalRule :=
  (firstConditionWalk [.cons tree .nil] none).map (·.2)

/-! ## The reference parser -/

/-- `nonterminal` run on `tokens` in `dialect`: its tree and the input it
left, a plain failure, or a throw, no condition checked. -/
-- spec: syntax.peg
def parseNonterminal (dialect : Dialect) (nonterminal : Nonterminal)
    (tokens : List GrammarToken) : ParseResult :=
  let table := grammarTable dialect
  let terminals := tokens.toArray
  let (alternatives, labeled) := (table nonterminal).alternativesOf
  match step table grammarRank grammarTop terminals dialect nonterminal alternatives labeled
      (inputWeight tokens) [] 0 none ⟨[], 0⟩ (inputWeight tokens) 0 with
  | .success tree rest _ => .success tree (rest.input terminals)
  | .failure => .failure
  | .thrown rule => .thrown rule

/-- The rule a start symbol's plain failure is refused under: a code
body's, or a compilation unit's. -/
def startRefusal : Nonterminal → RefusalRule
  | .codeBody => .codeBody
  | _ => .compilationUnit

/-- The reference parser (`r[syntax.peg]`, decision 37): the start
symbol run on the tokens; where it derives them up to their end-of-input
token, the tree, or the first condition it breaks in the order of the
text; where it throws, the label; and where it fails or stops before the
end, the start symbol's rule. A derivation failure comes first: a
condition is a condition of a derived tree. -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.code-body
def parse (dialect : Dialect) (start : Nonterminal) (tokens : List GrammarToken) :
    ParseResult :=
  match parseNonterminal dialect start tokens with
  | .success tree [last] =>
    if last.kind == .endOfInput then
      match firstCondition tree with
      | some rule => .thrown rule
      | none => .success tree [last]
    else .thrown (startRefusal start)
  | .success _ _ => .thrown (startRefusal start)
  | .failure => .thrown (startRefusal start)
  | .thrown rule => .thrown rule

/-- `result.Accepted tree`: the reference parser's answer accepts the
tokens with `tree`: a success that left only the end-of-input token.
`parse` answers no other success (`parse_success_accepted`). -/
-- spec: syntax.peg
def ParseResult.Accepted (result : ParseResult) (tree : DerivationTree) : Prop :=
  ∃ last, last.kind = .endOfInput ∧ result = .success tree [last]

/-- The dialect a module's tokens are derived in: the one its first
token selects as its language id (`selectedDialect`), Newspeak3 for a
module that begins otherwise (`r[syntax.dialect]`). -/
-- spec: syntax.dialect
def moduleDialect : List GrammarToken → Dialect
  | first :: _ => selectedDialect first
  | [] => .newspeak3

/-- A module parsed in the dialect its language id selects. -/
-- spec: syntax.compilation-unit
-- spec: syntax.dialect
def parseModule (tokens : List GrammarToken) : ParseResult :=
  parse (moduleDialect tokens) .compilationUnit tokens

/-- The reference parser never answers a plain failure. -/
-- spec: syntax.peg
theorem parse_ne_failure (dialect : Dialect) (start : Nonterminal)
    (tokens : List GrammarToken) : parse dialect start tokens ≠ .failure := by
  unfold parse
  split
  · split
    · split <;> simp
    · simp
  all_goals simp

/-- Every success the reference parser answers accepts: it left only
the end-of-input token. -/
-- spec: syntax.peg
theorem parse_success_accepted {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree} {rest : List GrammarToken}
    (succeeded : parse dialect start tokens = .success tree rest) :
    (parse dialect start tokens).Accepted tree := by
  have shape : ∃ last, rest = [last] ∧ last.kind = .endOfInput := by
    unfold parse at succeeded
    split at succeeded
    · split at succeeded
      · split at succeeded
        · cases succeeded
        · cases succeeded
          rename_i last isEnd _ _ _
          exact ⟨last, rfl, by simpa using isEnd⟩
      · cases succeeded
    all_goals cases succeeded
  obtain ⟨last, rfl, isEnd⟩ := shape
  exact ⟨last, isEnd, succeeded⟩

end FormalModel.Grammar
