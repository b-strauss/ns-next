import FormalModel.Lexical.GenerateProofs
import FormalModel.Grammar.Generate

/-!
# Generated programs read as themselves

Every program the generator writes (`Generate.lean`, `ClaimedProgram`)
prints as a text that `parseText` -- the lexer composed with the
reference parser, as the differential run reads a module -- accepts
with exactly the derivation tree the generator built
(`parseText_print`), and that tree is a valid tree of the text's
terminals in the dialect its language id selects
(`parseText_print_valid`). So a failed comparison of a generated
program is never the generator's fault: the model reads it as the
program it was derived as, and `ns-syntax` must too.

The proof rests on the lexical round trip (`lex_print`): the printed
atoms -- tokens and separators of the lexical catalogue, every two
neighbours of which may touch -- read back as exactly their pieces, so
the terminals the reference parser is handed are those the generator's
check read.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- A generated program's text is read by the lexer, in every dialect,
as exactly its atoms' pieces. -/
-- spec: syntax.whitespace-free
theorem lex_generated (dialect : Dialect) (program : ClaimedProgram) :
    lex dialect program.val.text = .ok (reading program.val.atoms) :=
  lex_print dialect program.val.atoms program.property.1 program.property.2.1
    program.property.2.2.1

/-- Every program the generator writes parses back to itself: the module
reading of its printed text accepts it with exactly the tree the
generator derived, not merely one of the same abstract syntax. -/
-- spec: syntax.compilation-unit
-- spec: syntax.whitespace-free
theorem parseText_print (program : ClaimedProgram) :
    ∃ result, parseText program.val.text = .parsed result ∧ result.Accepted program.val.tree := by
  refine ⟨parseModule program.val.tokens, ?_, program.property.2.2.2⟩
  have lexed := lex_generated (dialectOfText program.val.text) program
  have agrees := dialectOfText_agrees (lex_sound lexed)
  unfold parseText parseTextWith
  rw [lexed]
  unfold parseModule
  rw [← agrees]
  rfl

/-- The tree of every generated program is a valid tree of its text's
terminals, in the dialect its language id selects. -/
-- spec: syntax.compilation-unit
-- spec: syntax.dialect
theorem parseText_print_valid (program : ClaimedProgram) :
    Valid (moduleDialect program.val.tokens) .compilationUnit program.val.tokens
      program.val.tree :=
  parse_sound rfl program.property.2.2.2

end FormalModel.Grammar
