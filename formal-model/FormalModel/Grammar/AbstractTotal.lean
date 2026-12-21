import Lean
import FormalModel.Grammar.Abstract
import FormalModel.Grammar.Conditions

/-!
# Every valid tree has an abstract syntax

`abstractOf` answers `none` for a tree no derivation of a module has;
this file proves that a valid module's tree is never such a tree, and a
valid code body's neither (`abstractOf_of_valid`,
`abstractCodeBodyOf_of_valid`; `docs/design/formal-model.md`, "The
abstract syntax of a derivation tree").

The proof is one induction over the derivation, `Derives` and
`DerivesItems` together (`Derives.fits`). What a derived node means has
its nonterminal's shape (`Fits`): a class declaration's node means a
class declaration, a `typeExpr`'s a type expression's operands and
operators that combine, a `messages` node's at least one message. What
the children of an alternative mean matches the alternative's items
(`FragmentsMatch`): a terminal's leaf a token of the terminal's class
(`LeafFits`), a nonterminal's node its shape, an optional part present
or absent, a repetition's fragments its runs one after another, each a
match of its items, one alternative of a choice. Each alternative's
case then inverts the match over its concrete items and evaluates
`readNode`: the twelve that read a repetition or a cascade are lemmas
written out (`fits_typeTerm` to `fits_genericKeywordMessage`), and
every other alternative's case is a lemma `declare_alternative_fits`
declares and proves by one closing tactic
(`Derives.alternativeFits_<alternative>`), so that no declaration closes
every node's shape at once. So the alternative indices `readNode` names and the child lists it matches are checked
against every alternative of the relation: a reordered alternative or
a changed item list fails the proof. The object literal's node, which
`readNode` refuses, is left free, since no other production names it
(`r[syntax.gap.object-literal]`) and so no derivation of a module or a
code body holds one.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

-- The dialect a tree's strings and symbols are read in, which no shape
-- depends on.
variable {reading : Dialect}

/-! ## The shapes -/

/-- The kinds of a name's token (`TokenCondition.isName`). -/
inductive NameKind : TokenKind → Prop where
  | identifier : NameKind .identifier
  | classWord : NameKind .classWord
  | publicWord : NameKind .publicWord
  | protectedWord : NameKind .protectedWord
  | privateWord : NameKind .privateWord

/-- The kinds of an access modifier's token
(`TokenCondition.isAccessModifier`). -/
inductive AccessKind : TokenKind → Prop where
  | publicWord : AccessKind .publicWord
  | protectedWord : AccessKind .protectedWord
  | privateWord : AccessKind .privateWord

/-- What a leaf a terminal read means: a token of the terminal's class,
its kind fixed where `readNode` reads it. -/
inductive LeafFits : Terminal → Fragment → Prop where
  | kind (kind : TokenKind) (text : String) : LeafFits (.kind kind) (.token kind text)
  | name {kind : TokenKind} (text : String) (isName : NameKind kind) :
      LeafFits .name (.token kind text)
  | nameButNotReserved {kind : TokenKind} (text : String) (isName : NameKind kind) :
      LeafFits .nameButNotReserved (.token kind text)
  | accessModifier {kind : TokenKind} (text : String) (isAccess : AccessKind kind) :
      LeafFits .accessModifier (.token kind text)
  | string (kind : TokenKind) (text : String) : LeafFits .string (.token kind text)
  | word (word : String) (text : String) : LeafFits (.word word) (.token .identifier text)
  | selector (text : String) : LeafFits (.selector text) (.token .binarySelector text)
  | selectorButNotMinus (text : String) :
      LeafFits .selectorButNotMinus (.token .binarySelector text)
  | closingAngle (text : String) : LeafFits .closingAngle (.token .greaterThan text)
  | expectedBar (text : String) : LeafFits .expectedBar (.token .bar text)
  | nameButNotWith {kind : TokenKind} (text : String) (isName : NameKind kind) :
      LeafFits .nameButNotWith (.token kind text)
  | nameButNotReservedNext {kind : TokenKind} (text : String) (isName : NameKind kind) :
      LeafFits .nameButNotReservedNext (.token kind text)
  | nameButNotReturn {kind : TokenKind} (text : String) (isName : NameKind kind) :
      LeafFits .nameButNotReturn (.token kind text)

/-- What a derived node of `nonterminal` means: the fragment of its
shape, which the nodes above it read it as. The object literal's node,
which no valid tree holds, is left free. -/
inductive Fits : Nonterminal → Fragment → Prop where
  | compilationUnit (module : Module) : Fits .compilationUnit (.module module)
  | languageId (text : String) : Fits .languageId (.text text)
  | classCategory (text : String) : Fits .classCategory (.category text)
  | classDeclaration (declaration : ClassDeclaration) :
      Fits .classDeclaration (.classDeclaration declaration)
  | inheritanceListAndOrBody (superclass : Option InheritanceClause)
      (mixins : List InheritanceClause) (instanceSide : ClassBody)
      (classSide : Option ClassBody) :
      Fits .inheritanceListAndOrBody (.classParts superclass mixins instanceSide classSide)
  | inheritanceClause (clause : InheritanceClause) :
      Fits .inheritanceClause (.inheritanceClause clause)
  | inheritancePrefix (inheritancePrefix : InheritancePrefix) :
      Fits .inheritancePrefix (.inheritancePrefix inheritancePrefix)
  | message (message : MessageSend) : Fits .message (.message message)
  | mixinApplications (mixins : List InheritanceClause) (instanceSide : ClassBody)
      (classSide : Option ClassBody) :
      Fits .mixinApplications (.classParts none mixins instanceSide classSide)
  | classBody (instanceSide : ClassBody) (classSide : Option ClassBody) :
      Fits .classBody (.classParts none [] instanceSide classSide)
  | classHeader (slots : List Slot) (expressions : List Expression) :
      Fits .classHeader (.header slots expressions)
  | instanceSide (members : List Member) : Fits .instanceSide (.members members)
  | nestedClass (member : Member) : Fits .nestedClass (.member member)
  | classSide (members : List Member) : Fits .classSide (.members members)
  | slotSection (slots : List Slot) : Fits .slotSection (.slots slots)
  | slotDefinition (slot : Slot) : Fits .slotDefinition (.slot slot)
  | slotName (name : String) (type : Option TypeExpression) :
      Fits .slotName (.slotName name type)
  | lazySlot (member : Member) : Fits .lazySlot (.member member)
  | method (member : Member) : Fits .method (.member member)
  | messagePattern (pattern : MessagePattern) (returnType : Option TypeExpression)
      (whereClause : Option WhereClause) :
      Fits .messagePattern (.patternWithTypes pattern returnType whereClause)
  | keywordPattern (pattern : MessagePattern) : Fits .keywordPattern (.pattern pattern)
  | binaryPattern (pattern : MessagePattern) : Fits .binaryPattern (.pattern pattern)
  | unaryPattern (pattern : MessagePattern) : Fits .unaryPattern (.pattern pattern)
  | parameter (parameter : Parameter) : Fits .parameter (.parameter parameter)
  | returnType (type : TypeExpression) : Fits .returnType (.type type)
  | type (type : TypeExpression) : Fits .type (.type type)
  /-- A type expression of one operand. -/
  | typeExprSingle (operand : TypeExpression) : Fits .typeExpr (.typeList [operand] [])
  /-- A type expression's operands and operators, at least one operator. -/
  | typeExprCombined (first : TypeExpression) (later : List TypeExpression)
      (operator : TypeOperator) (operators : List TypeOperator) :
      Fits .typeExpr (.typeList (first :: later) (operator :: operators))
  | typeTerm (type : TypeExpression) : Fits .typeTerm (.type type)
  | typeFactor (type : TypeExpression) : Fits .typeFactor (.type type)
  | typePrimary (primary : TypePrimary) : Fits .typePrimary (.typePrimary primary)
  | typeArguments (types : List TypeExpression) : Fits .typeArguments (.types types)
  | tupleType (type : TypeExpression) : Fits .tupleType (.type type)
  | blockType (type : TypeExpression) : Fits .blockType (.type type)
  | nonEmptyBlockArgList (parameters : List TypeExpression) (result : Option TypeExpression) :
      Fits .nonEmptyBlockArgList (.blockArguments parameters result)
  | blockArgTypes (types : List TypeExpression) : Fits .blockArgTypes (.types types)
  | keywordTerm (type : TypeExpression) : Fits .keywordTerm (.type type)
  | blockReturnType (type : TypeExpression) : Fits .blockReturnType (.type type)
  | classTypeParameters (parameters : TypeParameters) :
      Fits .classTypeParameters (.typeParameters parameters)
  | typeParameterDecl (parameters : TypeParameters) :
      Fits .typeParameterDecl (.typeParameters parameters)
  | typeParameter (parameter : TypeParameter) : Fits .typeParameter (.typeParameter parameter)
  | selectorTypeParameters (parameters : TypeParameters) :
      Fits .selectorTypeParameters (.typeParameters parameters)
  | whereClause (clause : WhereClause) : Fits .whereClause (.whereClause clause)
  | whereClauseEntry (entry : WhereEntry) : Fits .whereClauseEntry (.whereEntry entry)
  /-- A setter bound of one operand. -/
  | setterBoundSingle (operand : TypeExpression) : Fits .setterBound (.typeList [operand] [])
  /-- A setter bound's operands and operators, at least one operator. -/
  | setterBoundCombined (first : TypeExpression) (later : List TypeExpression)
      (operator : TypeOperator) (operators : List TypeOperator) :
      Fits .setterBound (.typeList (first :: later) (operator :: operators))
  | setterTerm (type : TypeExpression) : Fits .setterTerm (.type type)
  | inferenceExpr (inference : InferenceExpression) : Fits .inferenceExpr (.inference inference)
  | argInferenceExpr (inference : InferenceExpression) :
      Fits .argInferenceExpr (.inference inference)
  | receiverTypeInferenceExpr (inference : InferenceExpression) :
      Fits .receiverTypeInferenceExpr (.inference inference)
  | returnTypeInferenceExpr (inference : InferenceExpression) :
      Fits .returnTypeInferenceExpr (.inference inference)
  | messageInferenceExpr (inference : InferenceExpression) :
      Fits .messageInferenceExpr (.inference inference)
  | messageSelector (selector : Selector) : Fits .messageSelector (.selector selector)
  | genericKeyword (name : String) (typeArguments : List TypeExpression) :
      Fits .genericKeyword (.genericKeyword name typeArguments)
  | genericKeywordMessage (message : MessageSend) :
      Fits .genericKeywordMessage (.message message)
  | genericKeywordPattern (pattern : MessagePattern) :
      Fits .genericKeywordPattern (.pattern pattern)
  | keywordArgument (expression : Expression) : Fits .keywordArgument (.expression expression)
  | codeBody (body : CodeBody) : Fits .codeBody (.codeBody body)
  | statements (statements : List Statement) : Fits .statements (.statements statements)
  | expression (expression : Expression) : Fits .expression (.expression expression)
  | sendExpression (expression : Expression) : Fits .sendExpression (.expression expression)
  /-- A primary's messages, at least one, and its cascade. -/
  | messages (first : MessageSend) (later : List MessageSend)
      (cascade : Option (List MessageSend)) :
      Fits .messages (.messages (first :: later) cascade)
  | unaryMessage (message : MessageSend) : Fits .unaryMessage (.message message)
  | binaryMessage (message : MessageSend) : Fits .binaryMessage (.message message)
  | keywordMessage (message : MessageSend) : Fits .keywordMessage (.message message)
  | implicitKeywordMessage (message : MessageSend) :
      Fits .implicitKeywordMessage (.message message)
  | implicitGenericKeyword (name : String) (typeArguments : List TypeExpression) :
      Fits .implicitGenericKeyword (.genericKeyword name typeArguments)
  | binaryOperator (text : String) : Fits .binaryOperator (.text text)
  | doubleBarSelector (text : String) : Fits .doubleBarSelector (.text text)
  | specialToken (text : String) : Fits .specialToken (.text text)
  | cascade (messages : List MessageSend) : Fits .cascade (.cascade messages)
  | primary (expression : Expression) : Fits .primary (.expression expression)
  | literal (expression : Expression) : Fits .literal (.expression expression)
  | number (text : String) : Fits .number (.text text)
  | outerSend (expression : Expression) : Fits .outerSend (.expression expression)
  /-- A tuple's elements, which a pattern's tuple literal reads. -/
  | tuple (elements : List Expression) : Fits .tuple (.expression (.tuple elements))
  | block (expression : Expression) : Fits .block (.expression expression)
  | pattern (pattern : Pattern) : Fits .pattern (.literalPattern pattern)
  | patternLiteral (literal : PatternLiteral) : Fits .patternLiteral (.patternLiteral literal)
  | patternValue (value : PatternValue) : Fits .patternValue (.patternValue value)
  | objectLiteral (fragment : Fragment) : Fits .objectLiteral fragment
  | interpolation (expression : Expression) : Fits .interpolation (.expression expression)
  | receiverClause (clause : InheritanceClause) : Fits .receiverClause (.inheritanceClause clause)
  | classFactory (pattern : MessagePattern) (returnType : Option TypeExpression)
      (whereClause : Option WhereClause) :
      Fits .classFactory (.patternWithTypes pattern returnType whereClause)
  | clauseUnaryMessage (message : MessageSend) : Fits .clauseUnaryMessage (.message message)
  | clauseBinaryMessage (message : MessageSend) : Fits .clauseBinaryMessage (.message message)
  | clauseKeywordArgument (expression : Expression) :
      Fits .clauseKeywordArgument (.expression expression)

/-- `FragmentsMatch items fragments`: what the children of a node mean
matches the items they were derived by, as `DerivesItems` reads them,
each part composed of its own fragments and the later parts': a
repetition's fragments are its runs' one after another, each run a
match of its items. -/
inductive FragmentsMatch : List Item → List Fragment → Prop where
  | done : FragmentsMatch [] []
  | terminal {terminal : Terminal} {items : List Item} {fragment : Fragment}
      {later : List Fragment} (fits : LeafFits terminal fragment)
      (rest : FragmentsMatch items later) :
      FragmentsMatch (.terminal terminal :: items) (fragment :: later)
  | symbol {nonterminal : Nonterminal} {items : List Item} {fragment : Fragment}
      {later : List Fragment} (fits : Fits nonterminal fragment)
      (rest : FragmentsMatch items later) :
      FragmentsMatch (.symbol nonterminal :: items) (fragment :: later)
  | optionalPresent {inner items : List Item} {first later : List Fragment}
      (present : FragmentsMatch inner first) (rest : FragmentsMatch items later) :
      FragmentsMatch (.optional inner :: items) (first ++ later)
  | optionalAbsent {inner items : List Item} {later : List Fragment}
      (rest : FragmentsMatch items later) : FragmentsMatch (.optional inner :: items) later
  | many {inner items : List Item} {runs : List (List Fragment)} {later : List Fragment}
      (each : ∀ run ∈ runs, FragmentsMatch inner run) (rest : FragmentsMatch items later) :
      FragmentsMatch (.many inner :: items) (runs.flatten ++ later)
  | choiceFirst {first : List Item} {others : List (List Item)} {items : List Item}
      {chosen later : List Fragment} (taken : FragmentsMatch first chosen)
      (rest : FragmentsMatch items later) :
      FragmentsMatch (.choice (first :: others) :: items) (chosen ++ later)
  | choiceLater {first : List Item} {others : List (List Item)} {items : List Item}
      {fragments : List Fragment} (taken : FragmentsMatch (.choice others :: items) fragments) :
      FragmentsMatch (.choice (first :: others) :: items) fragments
  | touching {inner items : List Item} {first later : List Fragment}
      (joined : FragmentsMatch inner first) (rest : FragmentsMatch items later) :
      FragmentsMatch (.touching inner :: items) (first ++ later)

/-! ## From a derivation to the match -/

/-- A leaf a terminal reads is a token of the terminal's class. -/
theorem Matches.leafFits {terminal : Terminal} {input after : List GrammarToken}
    {token : GrammarToken} (matched : Matches dialect terminal input after token) :
    LeafFits terminal (.token token.kind token.text) := by
  cases matched with
  | whole accepted =>
    cases terminal with
    | kind expected =>
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      rw [accepted]
      exact .kind _ _
    | name | nameButNotReserved | nameButNotWith | nameButNotReservedNext | nameButNotReturn =>
      simp only [Terminal.accepts, TokenCondition.isNameButNotReserved,
        TokenCondition.isNameButNotWith, TokenCondition.isNameButNotReservedNext,
        TokenCondition.isNameButNotReturn,
        TokenCondition.isName,
        Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq] at accepted
      first
        | (rcases accepted with ((((kind | kind) | kind) | kind) | kind) <;> rw [kind] <;>
            constructor <;> constructor)
        | (rcases accepted with ⟨((((kind | kind) | kind) | kind) | kind), -⟩ <;> rw [kind] <;>
            constructor <;> constructor)
    | accessModifier =>
      simp only [Terminal.accepts, TokenCondition.isAccessModifier, Bool.or_eq_true,
        beq_iff_eq] at accepted
      rcases accepted with ((kind | kind) | kind) <;> rw [kind] <;> constructor <;> constructor
    | string => exact .string _ _
    | word text =>
      simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at accepted
      rw [accepted.1]
      exact .word _ _
    | selector text =>
      simp only [Terminal.accepts, Bool.and_eq_true, beq_iff_eq] at accepted
      rw [accepted.1, accepted.2]
      exact .selector _
    | selectorButNotMinus =>
      simp only [Terminal.accepts, TokenCondition.isSelectorButNotMinus, Bool.and_eq_true,
        beq_iff_eq] at accepted
      rw [accepted.1]
      exact .selectorButNotMinus _
    | closingAngle =>
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      rw [accepted]
      exact .closingAngle _
    | expectedBar =>
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      rw [accepted]
      exact .expectedBar _
  | closingAngleSplit split =>
    rw [(splitClosingAngle_covers split).2.1]
    exact .closingAngle _
  | expectedBarSplit split =>
    rw [(splitDoubleBar_covers split).2.1]
    exact .expectedBar _

/-- A match of two lists of items one after the other is a match of each
on a part of the fragments. -/
theorem FragmentsMatch.split {items : List Item} {fragments : List Fragment}
    (matched : FragmentsMatch items fragments) :
    ∀ {front back : List Item}, items = front ++ back →
      ∃ first later, fragments = first ++ later ∧ FragmentsMatch front first ∧
        FragmentsMatch back later := by
  induction matched with
  | done =>
    intro front back equal
    obtain ⟨rfl, rfl⟩ := List.append_eq_nil_iff.mp equal.symm
    exact ⟨[], [], rfl, .done, .done⟩
  | terminal fits _ again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .terminal fits ‹_›⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨_ :: first, later, rfl, .terminal fits front, back⟩
  | symbol fits _ again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .symbol fits ‹_›⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨_ :: first, later, rfl, .symbol fits front, back⟩
  | optionalPresent present rest _ again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .optionalPresent present rest⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨_ ++ first, later, by simp, .optionalPresent present front, back⟩
  | optionalAbsent rest again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .optionalAbsent rest⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨first, later, rfl, .optionalAbsent front, back⟩
  | many each rest _ again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .many each rest⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨_ ++ first, later, by simp, .many each front, back⟩
  | choiceFirst taken rest _ again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .choiceFirst taken rest⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨_ ++ first, later, by simp, .choiceFirst taken front, back⟩
  | choiceLater taken again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .choiceLater taken⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again (front := _ :: front) rfl
      exact ⟨first, later, rfl, .choiceLater front, back⟩
  | touching joined rest _ again =>
    intro front back equal
    cases front with
    | nil =>
      rw [List.nil_append] at equal
      exact ⟨[], _, rfl, .done, equal ▸ .touching joined rest⟩
    | cons head front =>
      obtain ⟨rfl, rfl⟩ := List.cons.inj equal
      obtain ⟨first, later, rfl, front, back⟩ := again rfl
      exact ⟨_ ++ first, later, by simp, .touching joined front, back⟩

/-- A repetition's match with one more run before it. -/
theorem FragmentsMatch.manyCons {inner items : List Item} {first fragments : List Fragment}
    (head : FragmentsMatch inner first) (more : FragmentsMatch (.many inner :: items) fragments) :
    FragmentsMatch (.many inner :: items) (first ++ fragments) := by
  cases more with
  | many each rest =>
    rw [← List.append_assoc, ← List.flatten_cons]
    exact .many (by simpa using And.intro head each) rest

/-- A node's meaning has its nonterminal's shape when what its children
mean, matching its items, reads into one. -/
theorem fits_of_build {nonterminal : Nonterminal} {alternative : Nat} {items : List Item}
    (step : ∀ fragments, FragmentsMatch items fragments →
      Fits nonterminal (buildNode reading nonterminal alternative fragments))
    {children : DerivationForest} (matched : FragmentsMatch items (children.fragments reading)) :
    Fits nonterminal ((DerivationTree.node nonterminal alternative children).fragment reading) :=
  step _ matched

/-! ## What `readNode` reads from a repetition -/

/-- A type expression with an operator is its operands combined. -/
@[simp] theorem combineTypes_operator (operands : List TypeExpression) (operator : TypeOperator)
    (operators : List TypeOperator) :
    combineTypes operands (operator :: operators) =
      some (.combined operands (operator :: operators)) := by
  cases operands with
  | nil => rfl
  | cons first later => cases later <;> rfl

/-- A cascade after at least one message has a receiver and a last
message. -/
theorem cascadeOn_cons (receiver : Expression) (first : MessageSend) (later : List MessageSend)
    (rest : List MessageSend) :
    ∃ expression, cascadeOn receiver (first :: later) rest = some expression := by
  cases receiver <;> simp [cascadeOn, List.getLast?_cons]

/-- What every run of a repetition holds, its runs one after another
hold. -/
theorem flatten_forall {inner : List Item} {runs : List (List Fragment)}
    {property : Fragment → Prop} (each : ∀ run ∈ runs, FragmentsMatch inner run)
    (holds : ∀ run, FragmentsMatch inner run → ∀ fragment ∈ run, property fragment) :
    ∀ fragment ∈ runs.flatten, property fragment := by
  intro fragment member
  obtain ⟨run, runMember, fragmentMember⟩ := List.mem_flatten.mp member
  exact holds run (each run runMember) fragment fragmentMember

/-- A list every element of which `read` reads is read whole. -/
theorem mapM_of_forall {α β : Type} {read : α → Option β} :
    ∀ {elements : List α}, (∀ element ∈ elements, (read element).isSome) →
      ∃ results, elements.mapM read = some results
  | [], _ => ⟨[], rfl⟩
  | first :: later, all => by
    obtain ⟨value, equal⟩ := Option.isSome_iff_exists.mp (all first List.mem_cons_self)
    obtain ⟨results, laterEqual⟩ :=
      mapM_of_forall (fun element member => all element (List.mem_cons_of_mem _ member))
    exact ⟨value :: results, by simp [List.mapM_cons, equal, laterEqual]⟩

/-- A run's fragments read one each by `read`, its runs one after
another read as many as there are runs. -/
theorem filterMap_flatten_length {β : Type} {read : Fragment → Option β}
    {runs : List (List Fragment)} (each : ∀ run ∈ runs, (run.filterMap read).length = 1) :
    (runs.flatten.filterMap read).length = runs.length := by
  induction runs with
  | nil => rfl
  | cons first later again =>
    simp only [List.flatten_cons, List.filterMap_append, List.length_append, List.length_cons,
      each first List.mem_cons_self,
      again (fun run member => each run (List.mem_cons_of_mem _ member))]
    omega

/-- A keyword's group: the keyword, a primary and fragments none of
which is a keyword token -- what `keywordGroups` reads a keyword part's
fragments into. -/
def KeywordRun (run : List Fragment) : Prop :=
  ∃ keyword expression later, run = .token .keyword keyword :: .expression expression :: later ∧
    ∀ fragment ∈ later, fragment.tokenText? .keyword = none

/-- Fragments none of which is a keyword token join the part before the
first keyword, and change no group. -/
theorem keywordGroups_plain_append {fragments : List Fragment} (later : List Fragment)
    (plain : ∀ fragment ∈ fragments, fragment.tokenText? .keyword = none) :
    keywordGroups (fragments ++ later) =
      (fragments ++ (keywordGroups later).1, (keywordGroups later).2) := by
  induction fragments with
  | nil => simp
  | cons head tail again =>
    have headPlain := plain head List.mem_cons_self
    have tailEqual := again (fun fragment member => plain fragment (List.mem_cons_of_mem _ member))
    simp only [keywordGroups, List.cons_append, List.foldr_cons] at tailEqual ⊢
    rw [tailEqual, headPlain]

/-- The groups of keyword runs one after another: nothing before the
first, and each group a primary and what follows it. -/
theorem keywordGroups_runs {runs : List (List Fragment)} (each : ∀ run ∈ runs, KeywordRun run) :
    (keywordGroups runs.flatten).1 = [] ∧
      ∀ group ∈ (keywordGroups runs.flatten).2,
        ∃ expression later, group.2 = .expression expression :: later := by
  induction runs with
  | nil => simp [keywordGroups]
  | cons first later again =>
    obtain ⟨keyword, expression, rest, rfl, plain⟩ := each first List.mem_cons_self
    obtain ⟨emptyBefore, groups⟩ :=
      again (fun run member => each run (List.mem_cons_of_mem _ member))
    have restEqual := keywordGroups_plain_append later.flatten plain
    simp only [List.flatten_cons, List.cons_append, keywordGroups, List.foldr_cons] at restEqual ⊢
    rw [restEqual]
    simp only [Fragment.tokenText?, ↓reduceIte, beq_self_eq_true]
    refine ⟨by simp, ?_⟩
    · intro group member
      simp only [List.mem_cons] at member
      rcases member with rfl | member
      · exact ⟨expression, _, rfl⟩
      · exact groups group member

/-- Inverts every match, leaf, shape and kind among the hypotheses, a
repetition's runs left whole: forty rounds, more than the deepest
nesting of items an alternative has, each round once over every goal,
so that the inversion ends whatever a round leaves. -/
macro "invert_fragments" : tactic => `(tactic| iterate 40 (all_goals (try (first
  | cases ‹FragmentsMatch _ _›
  | cases ‹LeafFits _ _›
  | cases ‹Fits _ _›
  | cases ‹NameKind _›
  | cases ‹AccessKind _›))))

/-- Every fragment of a repetition's runs has `property`, where every
run's fragments have it. -/
macro "runs_have" : tactic => `(tactic|
  (intro run matched fragment member
   invert_fragments
   all_goals simp only [List.mem_cons, List.not_mem_nil, or_false, List.append_nil] at member
   all_goals obtain rfl | rfl | rfl := member
   all_goals simp_all [Fragment.typePrimary?, Fragment.text?, Fragment.tokenText?,
     Fragment.codeBody?, Fragment.parameter?]))

/-- A type term's primaries after its factor. -/
theorem fits_typeTerm {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .typeFactor, .many [.rule .typePrimary]] fragments) :
    Fits .typeTerm (buildNode reading .typeTerm 0 fragments) := by
  invert_fragments
  obtain ⟨primaries, equal⟩ := mapM_of_forall (read := Fragment.typePrimary?)
    (flatten_forall ‹∀ run ∈ _, FragmentsMatch _ run› (by runs_have))
  simp [buildNode, readNode, readAll, equal]
  constructor

/-- A keyword term's primaries after its factor, and its keyword. -/
theorem fits_keywordTerm {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .typeFactor, .many [.rule .typePrimary], .token .keyword]
      fragments) :
    Fits .keywordTerm (buildNode reading .keywordTerm 1 fragments) := by
  invert_fragments
  obtain ⟨primaries, equal⟩ := mapM_of_forall (read := Fragment.typePrimary?)
    (flatten_forall ‹∀ run ∈ _, FragmentsMatch _ run› (by runs_have))
  simp [buildNode, readNode, readAll, equal, Fragment.tokenText?]
  constructor

/-- A setter term's primaries after its factor, and its setter keyword. -/
theorem fits_setterTerm {fragments : List Fragment}
    (matched : FragmentsMatch
      [.rule .typeFactor, .many [.rule .typePrimary], .token .setterKeyword] fragments) :
    Fits .setterTerm (buildNode reading .setterTerm 1 fragments) := by
  invert_fragments
  obtain ⟨primaries, equal⟩ := mapM_of_forall (read := Fragment.typePrimary?)
    (flatten_forall ‹∀ run ∈ _, FragmentsMatch _ run› (by runs_have))
  simp [buildNode, readNode, readAll, equal, Fragment.tokenText?]
  constructor

/-- An expression's setter keywords before its send expression. -/
theorem fits_expression {fragments : List Fragment}
    (matched : FragmentsMatch [.many [.token .setterKeyword], .rule .sendExpression] fragments) :
    Fits .expression (buildNode reading .expression 0 fragments) := by
  invert_fragments
  obtain ⟨targets, equal⟩ := mapM_of_forall (read := (·.tokenText? .setterKeyword))
    (flatten_forall ‹∀ run ∈ _, FragmentsMatch _ run› (by runs_have))
  simp [buildNode, readNode, readAll, equal]
  constructor

/-- A `||` selector's special tokens. -/
theorem fits_doubleBarSelector {fragments : List Fragment}
    (matched : FragmentsMatch [.token .doubleBar, .many [.touching [.rule .specialToken]]]
      fragments) :
    Fits .doubleBarSelector (buildNode reading .doubleBarSelector 0 fragments) := by
  invert_fragments
  obtain ⟨texts, equal⟩ := mapM_of_forall (read := Fragment.text?)
    (flatten_forall ‹∀ run ∈ _, FragmentsMatch _ run› (by runs_have))
  simp [buildNode, readNode, readAll, equal]
  constructor

/-- A block's parameters before its code body, in either dialect's
brackets. -/
theorem fits_block {fragments : List Fragment} {opening closing : TokenKind}
    (matched : FragmentsMatch [.token opening,
      .optional [.token .colon, .rule .parameter, .many [.token .colon, .rule .parameter],
        .terminal .expectedBar], .rule .codeBody, .token closing] fragments) :
    Fits .block (buildNode reading .block 0 fragments) := by
  invert_fragments
  all_goals first
    | (simp [buildNode, readNode, List.findSome?_cons]; constructor)
    | (have none := List.findSome?_eq_none_iff.mpr
          (flatten_forall (property := fun fragment => fragment.codeBody? = none)
            ‹∀ run ∈ _, FragmentsMatch _ run› (by runs_have))
       simp [buildNode, readNode, List.findSome?_cons, List.findSome?_append, none]
       constructor)

/-- A mixin application's last part, a dot or a class body. -/
theorem fits_mixinApplications {fragments : List Fragment}
    (matched : FragmentsMatch [.token .mixinOperator, .rule .inheritanceClause,
      .many [.token .mixinOperator, .rule .inheritanceClause],
      .choice [[.token .dot], [.rule .classBody]]] fragments) :
    Fits .mixinApplications (buildNode reading .mixinApplications 0 fragments) := by
  invert_fragments
  all_goals simp [buildNode, readNode, List.getLast?_cons, List.getLast?_append, Fragment.sides?]
  all_goals constructor

/-- NewspeakNext's superclass clause after `extends`, and its class body
or its mixin applications. -/
theorem fits_inheritanceListAndOrBodyExtends {fragments : List Fragment}
    (matched : FragmentsMatch [.word "extends", .rule .receiverClause,
      .choice [[.rule .classBody],
        [.word "with", .rule .receiverClause,
          .many [.word "with", .rule .receiverClause],
          .choice [[.token .dot], [.rule .classBody]]]]] fragments) :
    Fits .inheritanceListAndOrBody (buildNode reading .inheritanceListAndOrBody 1 fragments) := by
  invert_fragments
  all_goals simp [buildNode, readNode, List.getLast?_cons, List.getLast?_append, Fragment.sides?]
  all_goals constructor

/-- Each run of a keyword pattern's later parts has one keyword and one
parameter. -/
theorem keywordParameterRuns {runs : List (List Fragment)}
    (each : ∀ run ∈ runs, FragmentsMatch [.token .keyword, .rule .parameter] run) :
    (runs.flatten.filterMap (·.tokenText? .keyword)).length = runs.length ∧
      (runs.flatten.filterMap Fragment.parameter?).length = runs.length := by
  constructor <;> apply filterMap_flatten_length <;> intro run member <;>
    have matched := each run member <;> invert_fragments <;> rfl

@[simp] theorem Fragment.tokenText?_token_self (kind : TokenKind) (text : String) :
    (Fragment.token kind text).tokenText? kind = some text := by
  simp [Fragment.tokenText?]

@[simp] theorem Fragment.tokenText?_parameter (kind : TokenKind) (parameter : Parameter) :
    (Fragment.parameter parameter).tokenText? kind = none := rfl

@[simp] theorem Fragment.parameter?_token (kind : TokenKind) (text : String) :
    (Fragment.token kind text).parameter? = none := rfl

@[simp] theorem Fragment.parameter?_parameter (parameter : Parameter) :
    (Fragment.parameter parameter).parameter? = some parameter := rfl

/-- A parameter and the keyword parts after it: one keyword fewer than
parameters. -/
theorem parameterRuns_lengths {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .parameter, .many [.token .keyword, .rule .parameter]]
      fragments) :
    (fragments.filterMap (·.tokenText? .keyword)).length + 1 =
      (fragments.filterMap Fragment.parameter?).length := by
  invert_fragments
  obtain ⟨keywords, parameters⟩ :=
    keywordParameterRuns ‹∀ run ∈ _, FragmentsMatch _ run›
  simp only [List.append_nil, List.filterMap_cons, Fragment.tokenText?_parameter,
    Fragment.parameter?_parameter, List.length_cons, keywords, parameters]

/-- A keyword pattern's keywords, as many as its parameters. -/
theorem fits_keywordPattern {fragments : List Fragment}
    (matched : FragmentsMatch [.token .keyword, .rule .parameter,
      .many [.token .keyword, .rule .parameter]] fragments) :
    Fits .keywordPattern (buildNode reading .keywordPattern 1 fragments) := by
  cases matched with
  | terminal fits rest =>
    cases fits
    have lengths := parameterRuns_lengths rest
    simp only [buildNode, readNode, keywordParts, List.filterMap_cons,
      Fragment.tokenText?_token_self, Fragment.parameter?_token, List.length_cons, lengths,
      beq_self_eq_true, ↓reduceIte]
    exact .keywordPattern _

/-- A generic keyword pattern's keywords, as many as its parameters. -/
theorem fits_genericKeywordPattern {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .genericKeyword, .rule .parameter,
      .many [.token .keyword, .rule .parameter]] fragments) :
    Fits .genericKeywordPattern (buildNode reading .genericKeywordPattern 0 fragments) := by
  cases matched with
  | symbol fits rest =>
    cases fits
    have lengths := parameterRuns_lengths rest
    simp only [buildNode, readNode, keywordParts, List.length_cons, lengths,
      beq_self_eq_true, ↓reduceIte]
    exact .genericKeywordPattern _

/-- A send expression's primary, its messages and their cascade. -/
theorem fits_cascadeSend (expression : Expression) (first : MessageSend)
    (later rest : List MessageSend) :
    Fits .sendExpression (buildNode reading .sendExpression 1
      [.expression expression, .messages (first :: later) (some rest)]) := by
  obtain ⟨result, equal⟩ := cascadeOn_cons expression first later rest
  simp [buildNode, readNode, Fragment.expression?, equal]
  constructor

/-- A send expression's primary, messages and cascade. -/
theorem fits_sendExpression {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .primary, .optional [.rule .messages]] fragments) :
    Fits .sendExpression (buildNode reading .sendExpression 1 fragments) := by
  invert_fragments
  all_goals try cases ‹Option (List MessageSend)›
  all_goals first
    | (simp [buildNode, readNode]; constructor)
    | (simp only [List.append_nil]
       exact fits_cascadeSend _ _ _ _)

/-- A keyword part's fragments are a keyword run: its keyword, its
primary and its unary and binary messages. -/
theorem keywordPart_run {run : List Fragment} (matched : FragmentsMatch Item.keywordPart run) :
    KeywordRun run := by
  invert_fragments
  refine ⟨_, _, _, rfl, ?_⟩
  intro fragment member
  simp only [List.append_nil, List.mem_append] at member
  rcases member with member | member
  · exact flatten_forall (property := fun fragment => fragment.tokenText? .keyword = none)
      ‹∀ run ∈ _, FragmentsMatch [.rule .unaryMessage] run› (by runs_have) fragment member
  · exact flatten_forall (property := fun fragment => fragment.tokenText? .keyword = none)
      ‹∀ run ∈ _, FragmentsMatch [.rule .binaryMessage] run› (by runs_have) fragment member

/-- A NewspeakNext superclass clause's keyword part's fragments are a
keyword run, as a keyword message's part's are. -/
theorem clauseKeywordPart_run {run : List Fragment}
    (matched : FragmentsMatch Item.clauseKeywordPart run) : KeywordRun run := by
  invert_fragments
  refine ⟨_, _, _, rfl, ?_⟩
  intro fragment member
  simp only [List.append_nil, List.mem_append] at member
  rcases member with member | member
  · exact flatten_forall (property := fun fragment => fragment.tokenText? .keyword = none)
      ‹∀ run ∈ _, FragmentsMatch [.rule .clauseUnaryMessage] run› (by runs_have) fragment member
  · exact flatten_forall (property := fun fragment => fragment.tokenText? .keyword = none)
      ‹∀ run ∈ _, FragmentsMatch [.rule .clauseBinaryMessage] run› (by runs_have) fragment
      member

/-- Every group of keyword runs reads as a keyword argument. -/
theorem keywordArguments_some {runs : List (List Fragment)}
    (each : ∀ run ∈ runs, KeywordRun run) :
    ∃ arguments, (keywordGroups runs.flatten).2.mapM (keywordArgument ·.2) = some arguments := by
  obtain ⟨-, groups⟩ := keywordGroups_runs each
  apply mapM_of_forall
  intro group member
  obtain ⟨expression, later, equal⟩ := groups group member
  simp [equal, keywordArgument, Fragment.expression?]

/-- A keyword message's keyword parts, each read into an argument. -/
theorem fits_keywordMessage {fragments : List Fragment}
    (matched : FragmentsMatch ([.optional [.token .eventualSendOperator]] ++ Item.keywordPart ++
      [.many Item.keywordPart]) fragments) :
    Fits .keywordMessage (buildNode reading .keywordMessage 1 fragments) := by
  obtain ⟨front, manyPart, rfl, frontMatched, manyMatched⟩ :=
    matched.split (front := [.optional [.token .eventualSendOperator]] ++ Item.keywordPart)
      (back := [.many Item.keywordPart]) rfl
  obtain ⟨optionalPart, firstRun, rfl, optionalMatched, firstMatched⟩ :=
    frontMatched.split (front := [.optional [.token .eventualSendOperator]])
      (back := Item.keywordPart) rfl
  cases manyMatched with
  | @many _ _ runList _ each ended =>
    cases ended
    clear matched frontMatched
    have optionalPlain : ∀ fragment ∈ optionalPart, fragment.tokenText? .keyword = none := by
      invert_fragments <;> simp [Fragment.tokenText?]
    have runs : ∀ run ∈ firstRun :: runList, KeywordRun run := by
      intro run member
      simp only [List.mem_cons] at member
      rcases member with rfl | member
      · exact keywordPart_run firstMatched
      · exact keywordPart_run (each run member)
    obtain ⟨arguments, equal⟩ := keywordArguments_some runs
    have groupsEqual : (keywordGroups (optionalPart ++ firstRun ++ (runList.flatten ++ []))).2 =
        (keywordGroups (List.flatten (firstRun :: runList))).2 := by
      rw [List.append_assoc, keywordGroups_plain_append _ optionalPlain]
      simp
    generalize pairEqual : keywordGroups (optionalPart ++ firstRun ++ (runList.flatten ++ [])) =
      pair at groupsEqual
    obtain ⟨before, groups⟩ := pair
    simp only at groupsEqual
    subst groupsEqual
    simp only [buildNode, readNode, readKeywordMessage, pairEqual, equal]
    constructor

/-- The groups of a generic keyword message's later parts, its first
argument before them. -/
theorem keywordGroups_expression (expression : Expression) (later : List Fragment) :
    keywordGroups (.expression expression :: later) =
      (.expression expression :: (keywordGroups later).1, (keywordGroups later).2) := rfl

/-- A keyword argument: its primary and the messages sent to it. -/
theorem keywordArgument_expression (expression : Expression) (later : List Fragment) :
    keywordArgument (.expression expression :: later) =
      some (sendChain expression (later.filterMap Fragment.message?)) := rfl

/-- A generic keyword message's keyword arguments. -/
theorem fits_genericKeywordMessage {fragments : List Fragment}
    (matched : FragmentsMatch [.optional [.token .eventualSendOperator], .rule .genericKeyword,
      .rule .keywordArgument, .many [.token .keyword, .rule .keywordArgument]] fragments) :
    Fits .genericKeywordMessage (buildNode reading .genericKeywordMessage 0 fragments) := by
  invert_fragments
  all_goals
    have runs : ∀ run ∈ ‹List (List Fragment)›, KeywordRun run := by
      intro run member
      have matched := ‹∀ run ∈ _, FragmentsMatch _ run› run member
      invert_fragments
      exact ⟨_, _, [], rfl, by simp⟩
    obtain ⟨empty, -⟩ := keywordGroups_runs runs
    obtain ⟨arguments, equal⟩ := keywordArguments_some runs
    simp only [buildNode, readNode, readGenericKeywordMessage, afterEventual, beginsEventual,
      Fragment.isToken, Fragment.tokenText?, List.append_nil, List.cons_append, List.nil_append]
    simp [keywordGroups_expression, empty, keywordArgument_expression, Function.comp_def, equal]
    constructor

/-- A keyword message sent to the implicit receiver in NewspeakNext
reads as a keyword message does. -/
theorem fits_implicitKeywordMessagePlain {fragments : List Fragment}
    (matched : FragmentsMatch ([.optional [.token .eventualSendOperator]] ++ Item.keywordPart ++
      [.many Item.keywordPart]) fragments) :
    Fits .implicitKeywordMessage (buildNode reading .implicitKeywordMessage 1 fragments) := by
  have fits := fits_keywordMessage (reading := reading) matched
  have same :
      buildNode reading .implicitKeywordMessage 1 fragments =
        buildNode reading .keywordMessage 1 fragments :=
    rfl
  rw [same]
  generalize buildNode reading .keywordMessage 1 fragments = fragment at fits ⊢
  cases fits
  constructor

/-- A generic keyword message sent to the implicit receiver in
NewspeakNext reads as a generic keyword message does. -/
theorem fits_implicitKeywordMessageGeneric {fragments : List Fragment}
    (matched : FragmentsMatch [.optional [.token .eventualSendOperator],
      .rule .implicitGenericKeyword, .rule .keywordArgument,
      .many [.token .keyword, .rule .keywordArgument]] fragments) :
    Fits .implicitKeywordMessage (buildNode reading .implicitKeywordMessage 0 fragments) := by
  invert_fragments
  all_goals
    have runs : ∀ run ∈ ‹List (List Fragment)›, KeywordRun run := by
      intro run member
      have matched := ‹∀ run ∈ _, FragmentsMatch _ run› run member
      invert_fragments
      exact ⟨_, _, [], rfl, by simp⟩
    obtain ⟨empty, -⟩ := keywordGroups_runs runs
    obtain ⟨arguments, equal⟩ := keywordArguments_some runs
    simp only [buildNode, readNode, readGenericKeywordMessage, afterEventual, beginsEventual,
      Fragment.isToken, Fragment.tokenText?, List.append_nil, List.cons_append, List.nil_append]
    simp [keywordGroups_expression, empty, keywordArgument_expression, Function.comp_def, equal]
    constructor

/-- A superclass clause's keyword message reads as a keyword message
does, with no `<-:` before it. -/
theorem fits_messageKeyword {fragments : List Fragment}
    (matched : FragmentsMatch (Item.keywordPart ++ [.many Item.keywordPart]) fragments) :
    Fits .message (buildNode reading .message 3 fragments) := by
  have fits := fits_keywordMessage (reading := reading) (fragments := fragments)
    (.optionalAbsent matched)
  have same :
      buildNode reading .message 3 fragments = buildNode reading .keywordMessage 1 fragments :=
    rfl
  rw [same]
  generalize buildNode reading .keywordMessage 1 fragments = fragment at fits ⊢
  cases fits
  constructor

/-- A superclass clause's generic keyword message reads as a generic
keyword message does, with no `<-:` before it. -/
theorem fits_messageGeneric {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .genericKeyword, .rule .keywordArgument,
      .many [.token .keyword, .rule .keywordArgument]] fragments) :
    Fits .message (buildNode reading .message 2 fragments) := by
  have fits := fits_genericKeywordMessage (reading := reading) (fragments := fragments)
    (.optionalAbsent matched)
  have same :
      buildNode reading .message 2 fragments =
        buildNode reading .genericKeywordMessage 0 fragments :=
    rfl
  rw [same]
  generalize buildNode reading .genericKeywordMessage 0 fragments = fragment at fits ⊢
  cases fits
  constructor

/-- A NewspeakNext superclass clause's keyword message reads as a
keyword message does, with no `<-:` before it. -/
theorem fits_messageKeywordNext {fragments : List Fragment}
    (matched : FragmentsMatch (Item.clauseKeywordPart ++ [.many Item.clauseKeywordPart])
      fragments) :
    Fits .message (buildNode reading .message 3 fragments) := by
  obtain ⟨firstRun, manyPart, rfl, firstMatched, manyMatched⟩ :=
    matched.split (front := Item.clauseKeywordPart) (back := [.many Item.clauseKeywordPart]) rfl
  cases manyMatched with
  | @many _ _ runList _ each ended =>
    cases ended
    clear matched
    have runs : ∀ run ∈ firstRun :: runList, KeywordRun run := by
      intro run member
      simp only [List.mem_cons] at member
      rcases member with rfl | member
      · exact clauseKeywordPart_run firstMatched
      · exact clauseKeywordPart_run (each run member)
    obtain ⟨arguments, equal⟩ := keywordArguments_some runs
    have groupsEqual : (keywordGroups (firstRun ++ (runList.flatten ++ []))).2 =
        (keywordGroups (List.flatten (firstRun :: runList))).2 := by
      simp
    generalize pairEqual : keywordGroups (firstRun ++ (runList.flatten ++ [])) = pair at groupsEqual
    obtain ⟨before, groups⟩ := pair
    simp only at groupsEqual
    subst groupsEqual
    simp only [buildNode, readNode, readKeywordMessage, pairEqual, equal]
    constructor

/-- A NewspeakNext superclass clause's generic keyword message reads as
a generic keyword message does, with no `<-:` before it. -/
theorem fits_messageGenericNext {fragments : List Fragment}
    (matched : FragmentsMatch [.rule .genericKeyword, .rule .clauseKeywordArgument,
      .many [.token .keyword, .rule .clauseKeywordArgument]] fragments) :
    Fits .message (buildNode reading .message 2 fragments) := by
  invert_fragments
  all_goals
    have runs : ∀ run ∈ ‹List (List Fragment)›, KeywordRun run := by
      intro run member
      have matched := ‹∀ run ∈ _, FragmentsMatch _ run› run member
      invert_fragments
      exact ⟨_, _, [], rfl, by simp⟩
    obtain ⟨empty, -⟩ := keywordGroups_runs runs
    obtain ⟨arguments, equal⟩ := keywordArguments_some runs
    simp only [buildNode, readNode, readGenericKeywordMessage, afterEventual, beginsEventual,
      Fragment.isToken, Fragment.tokenText?]
    simp [keywordGroups_expression, empty, keywordArgument_expression, Function.comp_def, equal]
    constructor

/-- Closes an alternative whose `readNode` reads no repetition: inverts
the match and evaluates the node. -/
macro "close_node" : tactic => `(tactic| (invert_fragments
  <;> simp [buildNode, readNode, readModule, readClassDeclaration, readClassBody, readSlot,
         readUnaryMessage, readBinaryMessage,
         Fragment.sides?, afterEventual, beginsEventual, Fragment.isToken, keywordArgument,
         Fragment.combined?, combineTypes, readAll, Fragment.anyText?, List.findSome?_cons]
  <;> first
    | constructor
    | (constructor <;> first | rfl | simp_all)
    | (split <;> constructor)))

/-- The name of the lemma that an alternative's items read into its
nonterminal's shape (`declare_alternative_fits`). -/
def alternativeFitsName (constructor : Lean.Name) : Lean.Name :=
  .str ``Derives ("alternativeFits_" ++ constructor.getString!)

open Lean Meta Elab in
/-- Declares, for every alternative of `Derives` but the ones named,
`Derives.alternativeFits_<alternative>`: what the children of a node of
the alternative mean, matching its items, reads into its nonterminal's
shape, proved by `close_node`. Each is a theorem of its own, so that
`Derives.fits` only names it and no declaration closes every node's
shape at once. -/
elab "declare_alternative_fits" special:ident* : command => do
  let special := special.map (fun name => Name.str ``Derives name.getId.toString)
  let constructors := (← getConstInfoInduct ``Derives).ctors.filter (!special.contains ·)
  for constructor in constructors do
    -- each lemma elaborated on its own, its heartbeats counted alone and
    -- its information trees, which would keep every proof's partial
    -- terms alive to the command's end, never built
    Command.liftTermElabM <| withCurrHeartbeats <| withEnableInfoTree false do
      let type ← forallTelescopeReducing (← getConstInfo constructor).type
        fun fields conclusion => do
          let tree := conclusion.getArg! 4
          let nonterminal := tree.getArg! 0
          let alternative := tree.getArg! 1
          let mut items? : Option Expr := none
          for field in fields do
            let fieldType ← inferType field
            if fieldType.isAppOf ``DerivesItems && fieldType.getArg! 4 == tree.getArg! 2 then
              items? := some (fieldType.getArg! 1)
          let some items := items? | throwError "{constructor} derives no items"
          let used := fields.filter fun field =>
            items.containsFVar field.fvarId! || nonterminal.containsFVar field.fvarId! ||
              alternative.containsFVar field.fvarId!
          withLocalDecl `reading .implicit (mkConst ``Dialect) fun reading =>
          withLocalDeclD `fragments (mkApp (mkConst ``List [.zero]) (mkConst ``Fragment))
            fun fragments =>
          withLocalDeclD `matched (mkApp2 (mkConst ``FragmentsMatch) items fragments)
            fun matched =>
            mkForallFVars (#[reading] ++ used ++ #[fragments, matched])
              (mkApp2 (mkConst ``Fits) nonterminal
                (mkApp4 (mkConst ``buildNode) reading nonterminal alternative fragments))
      let proof ← mkFreshExprMVar type
      let (_, goal) ← proof.mvarId!.intros
      let remaining ← Tactic.run goal (Tactic.evalTactic (← `(tactic| close_node)))
      unless remaining.isEmpty do throwError "close_node left goals for {constructor}"
      Term.synthesizeSyntheticMVarsNoPostponing
      addDecl <| .thmDecl {
        name := alternativeFitsName constructor
        levelParams := []
        type
        value := ← instantiateMVars proof }

-- The heartbeats count for each alternative's lemma alone; the
-- parenthesized receiver of a superclass clause needs more than the
-- default 200,000 (measured on 2026-12-21), so the limit stands at twice
-- that.
set_option maxHeartbeats 400000 in
declare_alternative_fits typeTerm keywordTermTerm setterTermTerm expression
    doubleBarSelector block blockNext mixinApplications keywordPatternPlain
    genericKeywordPattern sendExpressionPrimary keywordMessagePlain
    genericKeywordMessage implicitKeywordMessagePlain
    implicitKeywordMessageGeneric messageKeyword messageGeneric
    inheritanceListAndOrBodyExtends messageKeywordNext messageGenericNext
    statementsNone interpolation

open Lean Elab Tactic in
/-- Closes the case of an alternative by its
`Derives.alternativeFits_<alternative>`, the case's tag naming the
alternative. -/
elab "alternative_fits" : tactic => do
  let tag ← getMainTag
  evalTactic (← `(tactic| exact $(mkIdent (alternativeFitsName tag.eraseMacroScopes)):ident))

/-- What a derived node means has its nonterminal's shape. -/
theorem Derives.fits {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    Fits nonterminal (tree.fragment reading) := by
  induction derivation using Derives.rec
    (motive_2 := fun _ items _ _ children _ => FragmentsMatch items (children.fragments reading))
  case done => exact .done
  case terminal matched _ later =>
    simpa only [DerivationForest.fragments_cons, DerivationTree.fragment_leaf] using
      FragmentsMatch.terminal matched.leafFits later
  case symbol _ _ derives later =>
    simpa only [DerivationForest.fragments_cons] using FragmentsMatch.symbol derives later
  case optionalPresent _ _ present later =>
    rw [fragments_append]
    exact .optionalPresent present later
  case optionalAbsent _ later => exact .optionalAbsent later
  case manyMore _ again =>
    obtain ⟨first, later, equal, inner, more⟩ := again.split rfl
    rw [equal]
    exact FragmentsMatch.manyCons inner more
  case manyDone _ later => simpa using FragmentsMatch.many (runs := []) (by simp) later
  case choiceFirst _ chosen =>
    obtain ⟨first, later, equal, inner, rest⟩ := chosen.split rfl
    rw [equal]
    exact .choiceFirst inner rest
  case choiceLater _ chosen => exact .choiceLater chosen
  case touching _ _ later =>
    obtain ⟨first, later, equal, inner, rest⟩ := later.split rfl
    rw [equal]
    exact .touching inner rest
  case typeTerm =>
    exact fits_of_build (fun _ matched => fits_typeTerm matched) ‹_›
  case keywordTermTerm =>
    exact fits_of_build (fun _ matched => fits_keywordTerm matched) ‹_›
  case setterTermTerm =>
    exact fits_of_build (fun _ matched => fits_setterTerm matched) ‹_›
  case expression =>
    exact fits_of_build (fun _ matched => fits_expression matched) ‹_›
  case doubleBarSelector =>
    exact fits_of_build (fun _ matched => fits_doubleBarSelector matched) ‹_›
  case block =>
    exact fits_of_build (fun _ matched => fits_block matched) ‹_›
  case blockNext =>
    exact fits_of_build (fun _ matched => fits_block matched) ‹_›
  case mixinApplications =>
    exact fits_of_build (fun _ matched => fits_mixinApplications matched) ‹_›
  case keywordPatternPlain =>
    exact fits_of_build (fun _ matched => fits_keywordPattern matched) ‹_›
  case genericKeywordPattern =>
    exact fits_of_build (fun _ matched => fits_genericKeywordPattern matched) ‹_›
  case sendExpressionPrimary =>
    exact fits_of_build (fun _ matched => fits_sendExpression matched) ‹_›
  case keywordMessagePlain =>
    exact fits_of_build (fun _ matched => fits_keywordMessage matched) ‹_›
  case genericKeywordMessage =>
    exact fits_of_build (fun _ matched => fits_genericKeywordMessage matched) ‹_›
  case implicitKeywordMessagePlain =>
    exact fits_of_build (fun _ matched => fits_implicitKeywordMessagePlain matched) ‹_›
  case implicitKeywordMessageGeneric =>
    exact fits_of_build (fun _ matched => fits_implicitKeywordMessageGeneric matched) ‹_›
  case messageKeyword =>
    exact fits_of_build (fun _ matched => fits_messageKeyword matched) ‹_›
  case messageGeneric =>
    exact fits_of_build (fun _ matched => fits_messageGeneric matched) ‹_›
  case inheritanceListAndOrBodyExtends =>
    exact fits_of_build (fun _ matched => fits_inheritanceListAndOrBodyExtends matched) ‹_›
  case messageKeywordNext =>
    exact fits_of_build (fun _ matched => fits_messageKeywordNext matched) ‹_›
  case messageGenericNext =>
    exact fits_of_build (fun _ matched => fits_messageGenericNext matched) ‹_›
  case statementsNone => exact .statements []
  case interpolation =>
    exact fits_of_build (fun _ _ => Fits.interpolation _) ‹_›
  all_goals
    refine fits_of_build ?_ (by assumption)
    alternative_fits

/-! ## Every valid tree has an abstract syntax -/

/-- What a valid tree means has its start symbol's shape. -/
theorem Valid.fits {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} (valid : Valid dialect start tokens tree) :
    Fits start (tree.fragment reading) := by
  obtain ⟨-, _, -, derivation, -, -⟩ := valid
  exact derivation.fits

/-- A valid module's tree has an abstract syntax: `abstractOf` answers
`none` for no tree the grammar derives (`r[syntax.compilation-unit]`). -/
-- spec: syntax.compilation-unit
theorem abstractOf_of_valid {dialect : Dialect} {tokens : List GrammarToken}
    {tree : DerivationTree} (valid : Valid dialect .compilationUnit tokens tree) :
    ∃ module, abstractOf tree = some module := by
  have fitsThree := valid.fits (reading := .newspeak3)
  have fitsNext := valid.fits (reading := .newspeakNext)
  unfold abstractOf
  generalize tree.fragment .newspeak3 = fragment at fitsThree ⊢
  generalize tree.fragment .newspeakNext = otherFragment at fitsNext ⊢
  cases fitsThree
  cases fitsNext
  simp only
  split <;> exact ⟨_, rfl⟩

/-- A valid code body's tree has an abstract syntax:
`abstractCodeBodyOf` answers `none` for no tree the grammar derives
(`r[syntax.code-body]`). -/
-- spec: syntax.code-body
theorem abstractCodeBodyOf_of_valid {dialect : Dialect} {tokens : List GrammarToken}
    {tree : DerivationTree} (valid : Valid dialect .codeBody tokens tree) :
    ∃ body, abstractCodeBodyOf reading tree = some body := by
  have fits := valid.fits (reading := reading)
  unfold abstractCodeBodyOf
  generalize tree.fragment reading = fragment at fits ⊢
  cases fits
  exact ⟨_, rfl⟩

end FormalModel.Grammar
