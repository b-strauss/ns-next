import FormalModel.Lexical.GenerateInterpolations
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

/-- A generated program's text is read by the lexer, in the dialect its
first token selects, as exactly its atoms' pieces: a Newspeak3 program's
atoms are its catalogue's (`lex_print`), a NewspeakNext program's its
catalogue's and its interpolated strings' parts (`lex_print_interpolated`). -/
-- spec: syntax.whitespace-free
theorem lex_generated (program : ClaimedProgram) :
    lex (dialectOfText program.val.text) program.val.text = .ok (reading program.val.atoms) := by
  obtain ⟨catalogued, chain, closes, short, -⟩ := program.property
  revert catalogued
  cases dialectOfText program.val.text with
  | newspeak3 =>
    intro catalogued
    exact lex_print _ program.val.atoms catalogued chain short
  | newspeakNext =>
    intro catalogued
    exact lex_print_interpolated program.val.atoms catalogued chain closes short

/-- Every program the generator writes parses back to itself: the module
reading of its printed text accepts it with exactly the tree the
generator derived, not merely one of the same abstract syntax. -/
-- spec: syntax.compilation-unit
-- spec: syntax.whitespace-free
theorem parseText_print (program : ClaimedProgram) :
    ∃ result, parseText program.val.text = .parsed result ∧ result.Accepted program.val.tree := by
  refine ⟨parseModule program.val.tokens, ?_, program.property.2.2.2.2⟩
  have lexed := lex_generated program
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
  parse_sound rfl program.property.2.2.2.2

end FormalModel.Grammar
