import FormalModel.Grammar.ExampleTactics

/-!
# NewspeakNext's examples

The texts NewspeakNext's own grammar refuses (`r[syntax.next.method]`
and the rules beside it), each a named theorem with the derivations it
lacks, proved as `Examples.lean`'s are, by `refute_derivation`
(`ExampleTactics.lean`).
-/

-- Each theorem is elaborated after the one before it, never beside it,
-- as in `Examples.lean`.
set_option Elab.async false

namespace FormalModel.Grammar.Examples

open FormalModel.Grammar FormalModel.Lexical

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
