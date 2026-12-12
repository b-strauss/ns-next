import FormalModel.Lexical.Characters
import FormalModel.Lexical.Token
import FormalModel.Lexical.Segmentation
import FormalModel.Lexical.Determinism
import FormalModel.Lexical.Examples
import FormalModel.Lexical.Lexer
import FormalModel.Lexical.LexerProofs
import FormalModel.Lexical.Projection
import FormalModel.Lexical.Generate
import FormalModel.Lexical.GenerateSteps
import FormalModel.Lexical.GenerateProofs
import FormalModel.Grammar.Alphabet
import FormalModel.Grammar.Syntax

/-!
# The formal model of ns-next

The library's root: it imports every module of the model, so that
`lake build` checks every proof and `lake exe check-axioms` sees every
theorem (`docs/design/formal-model.md`).
-/
