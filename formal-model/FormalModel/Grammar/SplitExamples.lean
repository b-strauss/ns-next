import FormalModel.Grammar.Examples

/-!
# The grammar's examples at the splits

The texts the book's grammar decides by its splits, `super` and
`outer` before a cascade and the conditions on the tree, each a named
theorem, proved as `Examples.lean`'s are, whose texts and trees they
read; they are a module of their own so that neither module's proofs
grow large (`docs/design/formal-model.md`, "The project and its gate").
-/

-- Each theorem is elaborated after the one before it, never beside it,
-- as in `Examples.lean`.
set_option Elab.async false

namespace FormalModel.Grammar.Examples

open FormalModel.Grammar FormalModel.Lexical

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
    -- each dialect refuted on its own, so that one inversion holds half
    cases dialect <;> refute_derivation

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
    -- each dialect refuted on its own, so that one inversion holds half
    cases dialect <;> refute_derivation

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

end FormalModel.Grammar.Examples
