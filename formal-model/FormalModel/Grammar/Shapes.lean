import FormalModel.Grammar.Soundness

/-!
# The shapes of a token, as the grammar tells tokens apart

Strong completeness asks, at every place where the PEG decides by its
order, its greed or a predicate, that the part it does not take fails
where the relation goes on (`Completeness.lean`, `Sites`). Most of these
places are decided by the first token alone, and only by what the
grammar's terminals can tell of it: its kind, and for an identifier or a
binary selector the few spellings the grammar names. A token's *shape*
is that much of it (`shapeOf`): one of 61 numbers, 1 to 61, the
`endOfInput` token's 53, and an empty input 0 (`headShape`), so that a
set of shapes is one natural number, its bits the shapes it holds, and
the analyses over the grammar (`FirstFollow.lean`, `Starts.lean`) are
computations the kernel checks
(`docs/design/formal-model.md`, "Completeness reduced to its obligations").

Every terminal class has the shapes it may read (`terminalStarts`), a
whole token or the token a split takes its first character from, and
the shapes it surely reads (`terminalSure`), where the shape fixes the
token's kind and spelling: the theorems below hold the two to
`Matches` and `readAt`.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Shapes -/

/-- The identifiers the grammar spells (`Terminal.word`), each a shape
of its own. -/
def spelledWords : List String :=
  ["NewspeakNext", "outer", "self", "super", "lazy", "where", "arg", "of", "receiverType",
    "returnType", "message", "true", "false", "nil", "_"]

/-- The shape of a spelling among `words`, numbered from `index`: its
place, or one past the last for any other spelling. -/
def shapeAmong : List String → Nat → String → Nat
  | [], index, _ => index
  | word :: words, index, text => if text = word then index else shapeAmong words (index + 1) text

/-- The words NewspeakNext spells, `extends` and `with` in its class
header, `object` before an object literal, `satisfies` before a bound
and `return` before a returned expression
(`r[syntax.next.class-declaration]`, `r[syntax.next.mixin-application]`,
`r[syntax.next.unreserved-word]`, `r[syntax.next.type-parameters]`,
`r[syntax.next.return]`), each a shape of its own after every other
kind's, 57 to 61, so that adding them renumbered no shape. -/
def headerWords : List String := ["extends", "with", "object", "satisfies", "return"]

/-- An identifier's shape, 1 to 16 or 57 to 61: a spelled word's place
among `spelledWords`, a header word's after the other kinds', and 16 any
other identifier. -/
def identifierShape (text : String) : Nat :=
  if text = "extends" then 57 else if text = "with" then 58
  else if text = "object" then 59 else if text = "satisfies" then 60
  else if text = "return" then 61
  else shapeAmong spelledWords 1 text

/-- Whether the grammar spells an identifier: one of `spelledWords` or
of `headerWords`, each of which has a shape of its own. -/
def isSpelledWord (text : String) : Bool :=
  spelledWords.contains text || headerWords.contains text

/-- A binary selector's shape, 17 to 23: `-`, `?`, `,` and `/`, which
the grammar spells, one beginning with `>`, which a closing `>` splits
(decision 28), any other beginning with `-`, and any other. -/
def selectorShape (text : String) : Nat :=
  match text.toList with
  | '>' :: _ => 22
  | ['-'] => 17
  | '-' :: _ => 21
  | ['?'] => 18
  | [','] => 19
  | ['/'] => 20
  | _ => 23

/-- The shape of a token of any other kind, 24 to 56: the pieces of an
interpolated string, which no production takes yet, the last three. -/
def otherShape : TokenKind → Nat
  | .identifier => 16
  | .binarySelector => 23
  | .keyword => 24
  | .setterKeyword => 25
  | .classWord => 26
  | .publicWord => 27
  | .protectedWord => 28
  | .privateWord => 29
  | .leftParenthesis => 30
  | .rightParenthesis => 31
  | .leftBracket => 32
  | .rightBracket => 33
  | .leftBrace => 34
  | .rightBrace => 35
  | .caret => 36
  | .dot => 37
  | .semicolon => 38
  | .colon => 39
  | .bar => 40
  | .doubleBar => 41
  | .equals => 42
  | .lessThan => 43
  | .greaterThan => 44
  | .colonColonEquals => 45
  | .mixinOperator => 46
  | .eventualSendOperator => 47
  | .decimalNumber => 48
  | .radixNumber => 49
  | .singleQuotedString => 50
  | .doubleQuotedString => 51
  | .symbol => 52
  | .endOfInput => 53
  | .stringHead => 54
  | .stringMiddle => 55
  | .stringTail => 56

/-- A token's shape: its kind, and for an identifier or a binary
selector the spelling the grammar names. -/
def shapeOf (token : GrammarToken) : Nat :=
  match token.kind with
  | .identifier => identifierShape token.text
  | .binarySelector => selectorShape token.text
  | kind => otherShape kind

/-- The shape of an input's first token, 0 where the input is empty. -/
def headShape : List GrammarToken → Nat
  | [] => 0
  | token :: _ => shapeOf token

/-! ## Sets of shapes -/

/-- A set of shapes, one bit a shape. -/
abbrev ShapeSet := Nat

/-- Whether a set holds a shape. -/
def ShapeSet.has (set : ShapeSet) (shape : Nat) : Bool := set.testBit shape

/-- The set of the shapes listed. -/
def ShapeSet.ofList : List Nat → ShapeSet
  | [] => 0
  | shape :: shapes => 2 ^ shape ||| ShapeSet.ofList shapes

/-- Every shape: an empty input's 0 and a token's 1 to 61. -/
def ShapeSet.everything : ShapeSet := 2 ^ 62 - 1

/-- Whether every shape of the first set is in the second. -/
def ShapeSet.within (first second : ShapeSet) : Bool := first ||| second == second

/-- Whether two sets share no shape. -/
def ShapeSet.disjoint (first second : ShapeSet) : Bool := first &&& second == 0

theorem ShapeSet.has_or (first second : ShapeSet) (shape : Nat) :
    (first ||| second).has shape = (first.has shape || second.has shape) :=
  Nat.testBit_or first second shape

theorem ShapeSet.has_and (first second : ShapeSet) (shape : Nat) :
    (first &&& second).has shape = (first.has shape && second.has shape) :=
  Nat.testBit_and first second shape

theorem ShapeSet.has_zero (shape : Nat) : (0 : ShapeSet).has shape = false :=
  Nat.zero_testBit shape

theorem ShapeSet.has_single (shape other : Nat) :
    ShapeSet.has (2 ^ shape) other = decide (shape = other) :=
  Nat.testBit_two_pow

theorem ShapeSet.has_ofList (shapes : List Nat) (shape : Nat) :
    (ShapeSet.ofList shapes).has shape = shapes.contains shape := by
  induction shapes with
  | nil => simp [ShapeSet.ofList, ShapeSet.has_zero]
  | cons head tail inductionHypothesis =>
    rw [ShapeSet.ofList, ShapeSet.has_or, ShapeSet.has_single, inductionHypothesis,
      List.contains_cons]
    by_cases same : head = shape
    · subst same
      simp
    · have other : ¬ shape = head := fun equal => same equal.symm
      simp [same, other]

theorem ShapeSet.has_of_within {first second : ShapeSet} (within : first.within second = true)
    {shape : Nat} (member : first.has shape = true) : second.has shape = true := by
  simp only [ShapeSet.within, beq_iff_eq] at within
  rw [← within, ShapeSet.has_or, member, Bool.true_or]

theorem ShapeSet.not_has_of_disjoint {first second : ShapeSet}
    (disjoint : first.disjoint second = true) {shape : Nat} (member : second.has shape = true) :
    first.has shape = false := by
  simp only [ShapeSet.disjoint, beq_iff_eq] at disjoint
  have both := ShapeSet.has_and first second shape
  rw [disjoint, ShapeSet.has_zero, member, Bool.and_true] at both
  exact both.symm

theorem ShapeSet.has_everything {shape : Nat} (small : shape < 62) :
    ShapeSet.everything.has shape = true := by
  simp only [ShapeSet.everything, ShapeSet.has, Nat.testBit_two_pow_sub_one, decide_eq_true_eq]
  exact small

/-! ## The shapes a token has -/

theorem shapeAmong_bounds : (words : List String) → (index : Nat) → (text : String) →
    index ≤ shapeAmong words index text ∧ shapeAmong words index text ≤ index + words.length
  | [], index, _ => by simp [shapeAmong]
  | word :: words, index, text => by
    unfold shapeAmong
    split
    · simp
    · have inner := shapeAmong_bounds words (index + 1) text
      simp only [List.length_cons]
      omega

/-- Two spellings of the same shape among the words, one of them a word,
are the same. -/
theorem shapeAmong_injective : (words : List String) → (index : Nat) → {text word : String} →
    word ∈ words → shapeAmong words index text = shapeAmong words index word → text = word
  | [], _, _, _, member, _ => by cases member
  | head :: words, index, text, word, member, same => by
    unfold shapeAmong at same
    by_cases textHead : text = head <;> by_cases wordHead : word = head <;>
      simp only [textHead, wordHead, ite_true, ite_false] at same
    · rw [textHead, wordHead]
    · have bounds := shapeAmong_bounds words (index + 1) word
      omega
    · have bounds := shapeAmong_bounds words (index + 1) text
      omega
    · have inWords : word ∈ words := by
        cases member with
        | head => exact absurd rfl wordHead
        | tail _ later => exact later
      exact shapeAmong_injective words (index + 1) inWords same

theorem identifierShape_bounds (text : String) :
    (1 ≤ identifierShape text ∧ identifierShape text ≤ 16) ∨ identifierShape text = 57 ∨
      identifierShape text = 58 ∨ identifierShape text = 59 ∨ identifierShape text = 60 ∨
      identifierShape text = 61 := by
  have bounds := shapeAmong_bounds spelledWords 1 text
  have length : spelledWords.length = 15 := rfl
  unfold identifierShape
  split
  · exact Or.inr (Or.inl rfl)
  · split
    · exact Or.inr (Or.inr (Or.inl rfl))
    · split
      · exact Or.inr (Or.inr (Or.inr (Or.inl rfl)))
      · split
        · exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inl rfl))))
        · split
          · exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr rfl))))
          · exact Or.inl (by omega)

/-- A word of `spelledWords` has its place as its shape. -/
theorem identifierShape_of_spelled {word : String} (member : word ∈ spelledWords) :
    identifierShape word = shapeAmong spelledWords 1 word := by
  have notExtends : word ≠ "extends" := by
    intro same
    subst same
    revert member
    decide
  have notWith : word ≠ "with" := by
    intro same
    subst same
    revert member
    decide
  have notObject : word ≠ "object" := by
    intro same
    subst same
    revert member
    decide
  have notSatisfies : word ≠ "satisfies" := by
    intro same
    subst same
    revert member
    decide
  have notReturn : word ≠ "return" := by
    intro same
    subst same
    revert member
    decide
  simp [identifierShape, notExtends, notWith, notObject, notSatisfies, notReturn]

/-- Two spellings of the same identifier shape, one of them a word the
grammar spells, are the same. -/
theorem identifierShape_injective {text word : String} (listed : isSpelledWord word = true)
    (same : identifierShape text = identifierShape word) : text = word := by
  have textBounds := shapeAmong_bounds spelledWords 1 text
  have length : spelledWords.length = 15 := rfl
  simp only [isSpelledWord, headerWords, Bool.or_eq_true, List.contains_iff_mem,
    List.mem_cons, List.not_mem_nil, or_false] at listed
  rcases listed with member | header | header | header | header | header
  · rw [identifierShape_of_spelled member] at same
    have wordBounds := shapeAmong_bounds spelledWords 1 word
    unfold identifierShape at same
    split at same
    · omega
    · split at same
      · omega
      · split at same
        · omega
        · split at same
          · omega
          · split at same
            · omega
            · exact shapeAmong_injective spelledWords 1 member same
  all_goals
    subst header
    simp only [identifierShape, ite_true, show ("with" = "extends") = False by decide,
      show ("object" = "extends") = False by decide, show ("object" = "with") = False by decide,
      show ("satisfies" = "extends") = False by decide,
      show ("satisfies" = "with") = False by decide,
      show ("satisfies" = "object") = False by decide,
      show ("return" = "extends") = False by decide, show ("return" = "with") = False by decide,
      show ("return" = "object") = False by decide,
      show ("return" = "satisfies") = False by decide,
      ite_false] at same
    revert same
    split
    · simp_all
    · split
      · simp_all
      · split
        · simp_all
        · split
          · simp_all
          · split
            · simp_all
            · intro same
              omega

theorem selectorShape_bounds (text : String) :
    17 ≤ selectorShape text ∧ selectorShape text ≤ 23 := by
  unfold selectorShape
  split <;> omega

/-- The kind a shape tells, where it tells one. -/
def kindOfShape (shape : Nat) : TokenKind :=
  if shape ≤ 16 ∨ shape = 57 ∨ shape = 58 ∨ shape = 59 ∨ shape = 60 ∨ shape = 61 then
    .identifier
  else if shape ≤ 23 then .binarySelector
  else match shape with
    | 24 => .keyword | 25 => .setterKeyword | 26 => .classWord | 27 => .publicWord
    | 28 => .protectedWord | 29 => .privateWord | 30 => .leftParenthesis
    | 31 => .rightParenthesis | 32 => .leftBracket | 33 => .rightBracket | 34 => .leftBrace
    | 35 => .rightBrace | 36 => .caret | 37 => .dot | 38 => .semicolon | 39 => .colon
    | 40 => .bar | 41 => .doubleBar | 42 => .equals | 43 => .lessThan | 44 => .greaterThan
    | 45 => .colonColonEquals | 46 => .mixinOperator | 47 => .eventualSendOperator
    | 48 => .decimalNumber | 49 => .radixNumber | 50 => .singleQuotedString
    | 51 => .doubleQuotedString | 52 => .symbol | 54 => .stringHead | 55 => .stringMiddle
    | 56 => .stringTail | _ => .endOfInput

/-- A token's shape tells its kind. -/
theorem kindOfShape_shapeOf (token : GrammarToken) : kindOfShape (shapeOf token) = token.kind := by
  unfold shapeOf
  have identifierBounds := identifierShape_bounds token.text
  have selectorBounds := selectorShape_bounds token.text
  cases token.kind
  case identifier =>
    rcases identifierBounds with small | same | same | same | same | same
    · simp [kindOfShape, small.2]
    all_goals simp [kindOfShape, same]
  case binarySelector =>
    simp [kindOfShape, show ¬ selectorShape token.text ≤ 16 by omega,
      show selectorShape token.text ≠ 57 by omega, show selectorShape token.text ≠ 58 by omega,
      show selectorShape token.text ≠ 59 by omega, show selectorShape token.text ≠ 60 by omega,
      show selectorShape token.text ≠ 61 by omega, selectorBounds.2]
  all_goals simp [kindOfShape, otherShape]

/-- A token's shape is a shape of a token. -/
theorem shapeOf_lt (token : GrammarToken) : shapeOf token < 62 := by
  unfold shapeOf
  have identifierBounds := identifierShape_bounds token.text
  have selectorBounds := selectorShape_bounds token.text
  cases token.kind
  case identifier => simp only; omega
  case binarySelector => simp only; omega
  all_goals simp [otherShape]

/-- The shapes of the tokens of a kind. -/
def kindShapes : TokenKind → ShapeSet
  | .identifier => ShapeSet.ofList (List.range' 1 16 ++ [57, 58, 59, 60, 61])
  | .binarySelector => ShapeSet.ofList (List.range' 17 7)
  | kind => 2 ^ otherShape kind

theorem kindShapes_shapeOf (token : GrammarToken) :
    (kindShapes token.kind).has (shapeOf token) = true := by
  unfold shapeOf
  have identifierBounds := identifierShape_bounds token.text
  have selectorBounds := selectorShape_bounds token.text
  cases token.kind
  case identifier =>
    simp only [kindShapes, ShapeSet.has_ofList, List.contains_iff_mem, List.mem_append,
      List.mem_range', List.mem_cons, List.not_mem_nil, or_false]
    rcases identifierBounds with small | same | same | same | same | same
    · exact Or.inl ⟨identifierShape token.text - 1, by omega, by omega⟩
    · exact Or.inr (Or.inl same)
    · exact Or.inr (Or.inr (Or.inl same))
    · exact Or.inr (Or.inr (Or.inr (Or.inl same)))
    · exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inl same))))
    · exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr same))))
  case binarySelector =>
    simp only [kindShapes, ShapeSet.has_ofList, List.contains_iff_mem, List.mem_range']
    exact ⟨selectorShape token.text - 17, by omega, by omega⟩
  all_goals simp [kindShapes, ShapeSet.has_single]

/-- The shapes of a name's tokens. -/
def nameShapes : ShapeSet :=
  kindShapes .identifier ||| kindShapes .classWord ||| kindShapes .publicWord |||
    kindShapes .protectedWord ||| kindShapes .privateWord

/-- The shapes of an access modifier's tokens. -/
def accessModifierShapes : ShapeSet :=
  kindShapes .publicWord ||| kindShapes .protectedWord ||| kindShapes .privateWord

/-- The shapes of a string's tokens. -/
def stringShapes : ShapeSet :=
  kindShapes .singleQuotedString ||| kindShapes .doubleQuotedString

/-- The shapes of the reserved words, which `primary`'s name refuses. -/
def reservedShapes : ShapeSet := ShapeSet.ofList [2, 3, 4, 12, 13, 14]

theorem ShapeSet.has_xor (first second : ShapeSet) (shape : Nat) :
    (first ^^^ second).has shape = (first.has shape ^^ second.has shape) :=
  Nat.testBit_xor first second shape

/-- The shapes of a name's tokens are the identifiers' 1 to 16 and 57
to 61 and the four words' with tokens of their own. -/
theorem nameShapes_has {shape : Nat} (member : nameShapes.has shape = true) :
    (1 ≤ shape ∧ shape ≤ 16) ∨ (26 ≤ shape ∧ shape ≤ 29) ∨ shape = 57 ∨ shape = 58 ∨
      shape = 59 ∨ shape = 60 ∨ shape = 61 := by
  have small : shape < 62 ∨ 62 ≤ shape := Nat.lt_or_ge shape 62
  rcases small with small | large
  · revert member
    revert shape
    decide
  · exfalso
    have zero : nameShapes.has shape = false := by
      simp only [ShapeSet.has]
      apply Nat.testBit_lt_two_pow
      exact Nat.lt_of_lt_of_le (by decide) (Nat.pow_le_pow_right (by decide) large)
    rw [zero] at member
    cases member

/-- An identifier whose shape is a reserved word's is that word. -/
theorem reserved_of_reservedShapes {token : GrammarToken} (identifier : token.kind = .identifier)
    (member : reservedShapes.has (shapeOf token) = true) :
    TokenCondition.isReservedWord token = true := by
  have shapeIs : shapeOf token = identifierShape token.text := by simp [shapeOf, identifier]
  rw [shapeIs] at member
  have listed : identifierShape token.text ∈ [2, 3, 4, 12, 13, 14] := by
    simpa [reservedShapes, ShapeSet.has_ofList] using member
  simp only [List.mem_cons, List.not_mem_nil, or_false] at listed
  have word : ∀ word, isSpelledWord word = true → identifierShape token.text = identifierShape word →
      token.text = word := fun _ listed same => identifierShape_injective listed same
  simp only [TokenCondition.isReservedWord, identifier, beq_self_eq_true, Bool.true_and,
    Lexical.isReservedWord, reservedWords]
  rcases listed with same | same | same | same | same | same
  · rw [word "outer" (by decide) same]; decide
  · rw [word "self" (by decide) same]; decide
  · rw [word "super" (by decide) same]; decide
  · rw [word "true" (by decide) same]; decide
  · rw [word "false" (by decide) same]; decide
  · rw [word "nil" (by decide) same]; decide

/-- The shapes a terminal class may read: a whole token's, or the token
a split takes its first character from. A name that is not reserved
has no reserved word's shape, so that the first token tells it from
`self`, `super`, `outer` and the literal words. -/
def terminalStarts : Terminal → ShapeSet
  | .kind kind => kindShapes kind
  | .name => nameShapes
  | .nameButNotReserved => nameShapes ^^^ reservedShapes
  | .accessModifier => accessModifierShapes
  | .string => stringShapes
  | .word text => 2 ^ identifierShape text
  | .selector text => 2 ^ selectorShape text
  | .selectorButNotMinus => kindShapes .binarySelector
  | .closingAngle => kindShapes .greaterThan ||| 2 ^ 22
  | .expectedBar => kindShapes .bar ||| kindShapes .doubleBar
  | .nameButNotWith => nameShapes ^^^ 2 ^ identifierShape "with"
  | .nameButNotReservedNext => nameShapes ^^^ reservedShapes ^^^ 2 ^ identifierShape "return"
  | .nameButNotReturn => nameShapes ^^^ 2 ^ identifierShape "return"

theorem kindShapes_of_kind {token : GrammarToken} {kind : TokenKind} (same : token.kind = kind) :
    (kindShapes kind).has (shapeOf token) = true := by
  rw [← same]
  exact kindShapes_shapeOf token

/-- A name that is none of the six reserved words has a name's shape
and no reserved word's. -/
theorem nameButNotReserved_starts {token : GrammarToken}
    (accepted : Terminal.accepts .nameButNotReserved token = true) :
    (nameShapes ^^^ reservedShapes).has (shapeOf token) = true := by
  simp only [Terminal.accepts, TokenCondition.isNameButNotReserved, Bool.and_eq_true,
    Bool.not_eq_true'] at accepted
  have name : nameShapes.has (shapeOf token) = true := by
    have isName := accepted.1
    simp only [TokenCondition.isName, Bool.or_eq_true, beq_iff_eq] at isName
    simp only [nameShapes, ShapeSet.has_or, Bool.or_eq_true]
    rcases isName with (((same | same) | same) | same) | same <;>
      simp [kindShapes_of_kind same]
  simp only [ShapeSet.has_xor]
  rw [name]
  cases reserved : reservedShapes.has (shapeOf token)
  · rfl
  · exfalso
    have inReserved : shapeOf token ∈ [2, 3, 4, 12, 13, 14] := by
      simpa [reservedShapes, ShapeSet.has_ofList] using reserved
    simp only [List.mem_cons, List.not_mem_nil, or_false] at inReserved
    have identifier : token.kind = .identifier := by
      have kindIs := kindOfShape_shapeOf token
      rw [← kindIs]
      have small : shapeOf token ≤ 16 := by omega
      simp [kindOfShape, small]
    rw [reserved_of_reservedShapes identifier reserved] at accepted
    cases accepted.2

/-- A token a terminal class accepts whole has a shape the class may
read. -/
theorem terminalStarts_of_accepts {terminal : Terminal} {token : GrammarToken}
    (accepted : terminal.accepts token = true) :
    (terminalStarts terminal).has (shapeOf token) = true := by
  cases terminal with
  | kind kind =>
    simp only [Terminal.accepts, beq_iff_eq] at accepted
    exact kindShapes_of_kind accepted
  | name =>
    simp only [Terminal.accepts, TokenCondition.isName, Bool.or_eq_true, beq_iff_eq] at accepted
    simp only [terminalStarts, nameShapes, ShapeSet.has_or, Bool.or_eq_true]
    rcases accepted with (((same | same) | same) | same) | same <;>
      simp [kindShapes_of_kind same]
  | nameButNotReserved => exact nameButNotReserved_starts accepted
  | nameButNotWith =>
    simp only [Terminal.accepts, TokenCondition.isNameButNotWith, Bool.and_eq_true,
      Bool.not_eq_true', Bool.and_eq_false_iff] at accepted
    have name : nameShapes.has (shapeOf token) = true := by
      have isName := accepted.1
      simp only [TokenCondition.isName, Bool.or_eq_true, beq_iff_eq] at isName
      simp only [nameShapes, ShapeSet.has_or, Bool.or_eq_true]
      rcases isName with (((same | same) | same) | same) | same <;>
        simp [kindShapes_of_kind same]
    simp only [terminalStarts, ShapeSet.has_xor, name, ShapeSet.has_single]
    cases withShape : decide (identifierShape "with" = shapeOf token)
    · rfl
    · exfalso
      simp only [decide_eq_true_eq] at withShape
      have small : shapeOf token = 58 := by rw [← withShape]; decide
      have identifier : token.kind = .identifier := by
        have kindIs := kindOfShape_shapeOf token
        rw [← kindIs, small]
        decide
      have shapeIs : shapeOf token = identifierShape token.text := by
        simp [shapeOf, identifier]
      have text := identifierShape_injective (word := "with") (by decide)
        (shapeIs.symm.trans withShape.symm)
      rcases accepted.2 with notIdentifier | notWith
      · simp [identifier] at notIdentifier
      · simp [text] at notWith
  | nameButNotReturn =>
    simp only [Terminal.accepts, TokenCondition.isNameButNotReturn, Bool.and_eq_true,
      Bool.not_eq_true', Bool.and_eq_false_iff] at accepted
    have name : nameShapes.has (shapeOf token) = true := by
      have isName := accepted.1
      simp only [TokenCondition.isName, Bool.or_eq_true, beq_iff_eq] at isName
      simp only [nameShapes, ShapeSet.has_or, Bool.or_eq_true]
      rcases isName with (((same | same) | same) | same) | same <;>
        simp [kindShapes_of_kind same]
    simp only [terminalStarts, ShapeSet.has_xor, name, ShapeSet.has_single]
    cases returnShape : decide (identifierShape "return" = shapeOf token)
    · rfl
    · exfalso
      simp only [decide_eq_true_eq] at returnShape
      have small : shapeOf token = 61 := by rw [← returnShape]; decide
      have identifier : token.kind = .identifier := by
        have kindIs := kindOfShape_shapeOf token
        rw [← kindIs, small]
        decide
      have shapeIs : shapeOf token = identifierShape token.text := by
        simp [shapeOf, identifier]
      have text := identifierShape_injective (word := "return") (by decide)
        (shapeIs.symm.trans returnShape.symm)
      rcases accepted.2 with notIdentifier | notReturn
      · simp [identifier] at notIdentifier
      · simp [text] at notReturn
  | nameButNotReservedNext =>
    -- A name none of the seven is a name none of the six, and not
    -- `return`, whose shape is its own.
    have six : Terminal.accepts .nameButNotReserved token = true := by
      simp only [Terminal.accepts, TokenCondition.isNameButNotReservedNext,
        TokenCondition.isReservedWordOf, Bool.and_eq_true, Bool.not_eq_true'] at accepted
      simp only [Terminal.accepts, TokenCondition.isNameButNotReserved,
        TokenCondition.isReservedWord, Bool.and_eq_true, Bool.not_eq_true', accepted.1,
        true_and]
      have notSeven := accepted.2
      simp only [Lexical.reservedWordsOf, Bool.and_eq_false_iff, List.contains_append,
        Bool.or_eq_false_iff] at notSeven
      rcases notSeven with notIdentifier | ⟨notSix, _⟩
      · simp [notIdentifier]
      · simp only [Lexical.isReservedWord, notSix, Bool.and_false]
    have previous := nameButNotReserved_starts six
    simp only [ShapeSet.has_xor] at previous
    simp only [terminalStarts, ShapeSet.has_xor, ShapeSet.has_single]
    rw [previous]
    cases returnShape : decide (identifierShape "return" = shapeOf token)
    · rfl
    · exfalso
      simp only [decide_eq_true_eq] at returnShape
      have small : shapeOf token = 61 := by rw [← returnShape]; decide
      have identifier : token.kind = .identifier := by
        have kindIs := kindOfShape_shapeOf token
        rw [← kindIs, small]
        decide
      have shapeIs : shapeOf token = identifierShape token.text := by
        simp [shapeOf, identifier]
      have text := identifierShape_injective (word := "return") (by decide)
        (shapeIs.symm.trans returnShape.symm)
      simp [Terminal.accepts, TokenCondition.isNameButNotReservedNext,
        TokenCondition.isReservedWordOf, identifier, text, Lexical.reservedWordsOf,
        Lexical.reservedWords, Lexical.nextReservedWords] at accepted
  | accessModifier =>
    simp only [Terminal.accepts, TokenCondition.isAccessModifier, Bool.or_eq_true,
      beq_iff_eq] at accepted
    simp only [terminalStarts, accessModifierShapes, ShapeSet.has_or, Bool.or_eq_true]
    rcases accepted with (same | same) | same <;> simp [kindShapes_of_kind same]
  | string =>
    simp only [Terminal.accepts, TokenCondition.isString, Bool.or_eq_true, beq_iff_eq] at accepted
    simp only [terminalStarts, stringShapes, ShapeSet.has_or, Bool.or_eq_true]
    rcases accepted with same | same <;> simp [kindShapes_of_kind same]
  | word text =>
    simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at accepted
    simp [terminalStarts, ShapeSet.has_single, shapeOf, accepted.1, accepted.2]
  | selector text =>
    simp only [Terminal.accepts, Bool.and_eq_true, beq_iff_eq] at accepted
    simp [terminalStarts, ShapeSet.has_single, shapeOf, accepted.1, accepted.2]
  | selectorButNotMinus =>
    simp only [Terminal.accepts, TokenCondition.isSelectorButNotMinus, Bool.and_eq_true,
      beq_iff_eq] at accepted
    exact kindShapes_of_kind accepted.1
  | closingAngle
  | expectedBar =>
    simp only [Terminal.accepts, beq_iff_eq] at accepted
    simp [terminalStarts, ShapeSet.has_or, kindShapes_of_kind accepted]

/-- A token a terminal class splits has a shape the class may read. -/
theorem terminalStarts_of_split {terminal : Terminal} {token first : GrammarToken}
    {more : List GrammarToken} (split : terminal.split dialect token = some (first, more)) :
    (terminalStarts terminal).has (shapeOf token) = true := by
  cases terminal with
  | closingAngle =>
    simp only [Terminal.split] at split
    have kind := (splitClosingAngle_covers split).1
    cases dialect with
    | newspeakNext => simp [splitClosingAngle] at split
    | newspeak3 =>
      unfold splitClosingAngle at split
      simp only [kind, beq_self_eq_true, Bool.and_self, ite_true] at split
      split at split
      · rename_i madeFirst madeRest splitAfter
        unfold splitAfterFirst at splitAfter
        split at splitAfter
        · rename_i firstCharacter characters textIs
          split at splitAfter
          · rename_i isAngle
            subst isAngle
            simp only [terminalStarts, ShapeSet.has_or, shapeOf, kind, selectorShape, textIs]
            decide
          · cases splitAfter
        · cases splitAfter
      · cases split
  | expectedBar =>
    simp only [Terminal.split] at split
    have kind := (splitDoubleBar_covers split).1
    simp [terminalStarts, ShapeSet.has_or, kindShapes_of_kind kind]
  | _ => simp [Terminal.split] at split

/-- A terminal the relation matches begins an input of a shape its class
may read. -/
theorem terminalStarts_of_matches {terminal : Terminal} {input after : List GrammarToken}
    {token : GrammarToken} (matched : Matches dialect terminal input after token) :
    (terminalStarts terminal).has (headShape input) = true := by
  cases matched with
  | whole accepted => exact terminalStarts_of_accepts accepted
  | closingAngleSplit split =>
    exact terminalStarts_of_split (terminal := .closingAngle) (by simpa [Terminal.split] using split)
  | expectedBarSplit split =>
    exact terminalStarts_of_split (terminal := .expectedBar) (by simpa [Terminal.split] using split)

/-- A terminal the PEG reads at a position begins its input with a shape
its class may read. -/
theorem terminalStarts_of_readAt {tokens : Array GrammarToken} {terminal : Terminal}
    {position rest : Position} {token : GrammarToken}
    (read : readAt dialect tokens terminal position = some (token, rest)) :
    (terminalStarts terminal).has (headShape (position.input tokens)) = true := by
  unfold readAt at read
  cases found : position.next tokens with
  | none => simp [found] at read
  | some next =>
    obtain ⟨first, later⟩ := next
    rw [Position.next_input found, headShape]
    simp only [found] at read
    split at read
    · rename_i accepted
      exact terminalStarts_of_accepts accepted
    · split at read
      · rename_i split
        exact terminalStarts_of_split split
      · cases read

/-! ## The shapes a terminal class surely reads -/

/-- The shapes a terminal class reads whatever the token: a kind's other
than an identifier's and a binary selector's, an access modifier's, and
a spelled word's. -/
def terminalSure : Terminal → ShapeSet
  | .kind .identifier => 0
  | .kind .binarySelector => 0
  | .kind kind => 2 ^ otherShape kind
  | .accessModifier => accessModifierShapes
  | .word text => if isSpelledWord text then 2 ^ identifierShape text else 0
  | _ => 0

/-- A token whose shape a terminal class surely reads is accepted
whole. -/
theorem accepts_of_terminalSure {terminal : Terminal} {token : GrammarToken}
    (sure : (terminalSure terminal).has (shapeOf token) = true) : terminal.accepts token = true := by
  have kindIs := kindOfShape_shapeOf token
  cases terminal with
  | kind kind =>
    cases kind <;> simp only [terminalSure, ShapeSet.has_zero, Bool.false_eq_true] at sure <;>
      (simp only [ShapeSet.has_single, decide_eq_true_eq] at sure
       rw [← sure] at kindIs
       simp only [otherShape, kindOfShape] at kindIs
       simp [Terminal.accepts, ← kindIs])
  | accessModifier =>
    simp only [terminalSure, accessModifierShapes, kindShapes, ShapeSet.has_or,
      ShapeSet.has_single, Bool.or_eq_true, decide_eq_true_eq] at sure
    simp only [Terminal.accepts, TokenCondition.isAccessModifier, Bool.or_eq_true, beq_iff_eq]
    rcases sure with (same | same) | same <;> rw [← same] at kindIs <;>
      simp only [otherShape, kindOfShape] at kindIs <;> simp [← kindIs]
  | word text =>
    simp only [terminalSure] at sure
    split at sure
    · rename_i listed
      simp only [ShapeSet.has_single, decide_eq_true_eq] at sure
      have small := identifierShape_bounds text
      have identifier : token.kind = .identifier := by
        rw [← kindIs, ← sure]
        rcases small with small | same | same | same | same
        · simp [kindOfShape, small.2]
        · simp [kindOfShape, same]
        · simp [kindOfShape, same]
        · simp [kindOfShape, same]
        · simp [kindOfShape, same]
      have textShape : identifierShape token.text = identifierShape text := by
        have shape : shapeOf token = identifierShape token.text := by simp [shapeOf, identifier]
        rw [← shape, ← sure]
      have same := identifierShape_injective listed textShape
      simp [Terminal.accepts, TokenCondition.isWord, identifier, same]
    · simp [ShapeSet.has_zero] at sure
  | _ => simp [terminalSure, ShapeSet.has_zero] at sure

/-- No terminal class surely reads the input's end. -/
theorem terminalSure_not_end (terminal : Terminal) : (terminalSure terminal).has 0 = false := by
  cases terminal with
  | kind kind => cases kind <;> decide
  | accessModifier => decide
  | word text =>
    simp only [terminalSure]
    split
    · have bounds := identifierShape_bounds text
      simp only [ShapeSet.has_single, decide_eq_false_iff_not]
      omega
    · exact ShapeSet.has_zero 0
  | _ => simp [terminalSure, ShapeSet.has_zero]

/-- A terminal class reads a token of a shape it surely reads. -/
theorem readAt_of_terminalSure {tokens : Array GrammarToken} {terminal : Terminal}
    {position : Position}
    (sure : (terminalSure terminal).has (headShape (position.input tokens)) = true) :
    ∃ token rest, readAt dialect tokens terminal position = some (token, rest) := by
  unfold readAt
  cases found : position.next tokens with
  | none =>
    rw [Position.next_none found, headShape, terminalSure_not_end] at sure
    cases sure
  | some next =>
    obtain ⟨first, later⟩ := next
    rw [Position.next_input found, headShape] at sure
    exact ⟨first, later, by simp [accepts_of_terminalSure sure]⟩

end FormalModel.Grammar
