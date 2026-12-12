import FormalModel.Grammar.Admissible
import FormalModel.Grammar.Examples

/-!
# The reference parser on the relation's examples

The texts of `Examples.lean`, run through the reference parser: each
accepted one answers the tree the relation derives, each refused one the
rule the book names. The interpreter is defined by well-founded
recursion, whose accessibility proofs the kernel does not reduce, so
`decide +kernel` cannot evaluate it; these are checks the compiled
interpreter evaluates at `lake build`, tests rather than theorems
(`docs/design/formal-model.md`, "The reference parser", decision 19).
-/

namespace FormalModel.Grammar.PegExamples

open FormalModel.Grammar FormalModel.Grammar.Examples FormalModel.Lexical

/-- Whether a parse answers `tree`, the input left being the end of
input alone. -/
def answers (result : ParseResult) (tree : DerivationTree) : Bool :=
  match result with
  | .success found [last] => found == tree && last.kind == .endOfInput
  | _ => false

/-- Whether a parse is refused under `rule`. -/
def refusedUnder (result : ParseResult) (rule : RefusalRule) : Bool :=
  result == .thrown rule

#guard answers (parse .newspeak3 .codeBody blockDoubleBarTokens) blockDoubleBarTree
#guard answers (parse .newspeak3 .compilationUnit classPairTokens) classPairTree
#guard answers (parse .newspeak3 .compilationUnit classSuperclassSendTokens)
  classSuperclassSendTree
#guard answers (parse .newspeak3 .codeBody temporaryTypedTokens) temporaryTypedTree
#guard answers (parse .newspeak3 .codeBody blockParameterTypedTokens) blockParameterTypedTree
#guard answers (parse .newspeak3 .codeBody temporaryTypedInitializedTokens)
  temporaryTypedInitializedTree
#guard answers (parse .newspeak3 .codeBody simultaneousTypedTokens) simultaneousTypedTree
#guard answers (parseNonterminal .newspeak3 .method returnTypeMethodTokens) returnTypeMethodTree
#guard answers (parse .newspeak3 .codeBody patternTwoDeepTokens) patternTwoDeepTree
#guard answers (parse .newspeak3 .codeBody patternThreeDeepTokens) patternThreeDeepTree
#guard answers (parse .newspeak3 .codeBody sendGreaterBarTokens) sendGreaterBarTree
#guard answers (parse .newspeak3 .codeBody sendGreaterEqualsTokens) sendGreaterEqualsTree
#guard answers (parse .newspeak3 .compilationUnit outerTypedSuperclassTokens)
  outerTypedSuperclassTree
#guard answers (parse .newspeak3 .codeBody superCascadeTokens) superCascadeTree
#guard answers (parse .newspeak3 .codeBody outerCascadeTokens) outerCascadeTree

-- `| public |`: the closing bar stands where the slot's name does.
#guard refusedUnder (parse .newspeak3 .codeBody barPublicBarTokens) .slotDefinition
-- `class A = Object new foo () ()`: `foo` stands where the body begins.
#guard refusedUnder (parse .newspeak3 .compilationUnit classTwoMessagesTokens)
  .inheritanceClause
-- `outer A; bar`: a cascade follows a message.
#guard refusedUnder (parse .newspeak3 .codeBody outerAloneCascadeTokens) .cascade
-- `super <-:`: no message follows `super`.
#guard refusedUnder (parse .newspeak3 .codeBody superEventualTokens) .super

-- `lazy public = 1.` and `public = ( ^1 )` are no member: the instance
-- side reads none of their tokens.
#guard parseNonterminal .newspeak3 .instanceSide lazyPublicTokens ==
  .success (.node .instanceSide 0 .nil) lazyPublicTokens
#guard parseNonterminal .newspeak3 .instanceSide publicMethodTokens ==
  .success (.node .instanceSide 0 .nil) publicMethodTokens

/-- Terminals of the given kinds and texts, one space apart, then the end
of input. -/
def spaced (parts : List (TokenKind × String)) : List GrammarToken :=
  let (tokens, position) := parts.foldl
    (fun (built : List GrammarToken × Nat) (part : TokenKind × String) =>
      (⟨part.1, part.2, built.2, built.2 + part.2.length, false⟩ :: built.1,
        built.2 + part.2.length + 1))
    ([], 0)
  (⟨.endOfInput, "", position, position, false⟩ :: tokens).reverse

/-- `(` … `(a)` … `)`, `depth` parentheses deep. -/
def parenthesized (depth : Nat) : List GrammarToken :=
  spaced ((List.replicate depth (TokenKind.leftParenthesis, "(")) ++ [(.identifier, "a")] ++
    List.replicate depth (TokenKind.rightParenthesis, ")"))

-- A failure to derive comes before a condition (decision 37): `3 nil. ]`
-- stops before `]`, its reserved word no matter.
#guard refusedUnder
  (parse .newspeak3 .codeBody
    (spaced [(.decimalNumber, "3"), (.identifier, "nil"), (.dot, "."), (.rightBracket, "]")]))
  .codeBody
-- Where the text derives, its first condition: `3 nil` sends a reserved
-- word.
#guard refusedUnder
  (parse .newspeak3 .codeBody (spaced [(.decimalNumber, "3"), (.identifier, "nil")]))
  .reservedWord
-- The first in the text: `37r1 nil`'s number before its reserved word.
#guard refusedUnder
  (parse .newspeak3 .codeBody (spaced [(.radixNumber, "37r1"), (.identifier, "nil")]))
  .literalNumber

-- The nesting limit: 127 parentheses and their name nest 128 deep, 128
-- parentheses throw at the 129th level's first token.
#guard (parse .newspeak3 .codeBody (parenthesized 127)) matches .success ..
#guard refusedUnder (parse .newspeak3 .codeBody (parenthesized 128)) .nestingLimit

end FormalModel.Grammar.PegExamples
