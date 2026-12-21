import FormalModel.Dialect
import FormalModel.ProveApart
import FormalModel.Lexical.Characters
import FormalModel.Lexical.Positions
import FormalModel.Lexical.Token
import FormalModel.Lexical.Segmentation
import FormalModel.Lexical.Determinism
import FormalModel.Lexical.Examples
import FormalModel.Lexical.Lexer
import FormalModel.Lexical.LexerProofs
import FormalModel.Lexical.Productions
import FormalModel.Lexical.ProductionsProofs
import FormalModel.Lexical.ProductionsEquivalence
import FormalModel.Lexical.Projection
import FormalModel.Lexical.TextDialect
import FormalModel.Lexical.Generate
import FormalModel.Lexical.GenerateSteps
import FormalModel.Lexical.GenerateOperatorSteps
import FormalModel.Lexical.GenerateNumberSteps
import FormalModel.Lexical.GenerateNextNumberSteps
import FormalModel.Lexical.GenerateOwnSteps
import FormalModel.Lexical.GenerateProofs
import FormalModel.Lexical.GenerateInterpolations
import FormalModel.Grammar.Alphabet
import FormalModel.Grammar.Syntax
import FormalModel.Grammar.Derivation
import FormalModel.Grammar.Conditions
import FormalModel.Grammar.ExampleTactics
import FormalModel.Grammar.Examples
import FormalModel.Grammar.SplitExamples
import FormalModel.Grammar.NextExamples
import FormalModel.Grammar.Peg
import FormalModel.Grammar.PegMemo
import FormalModel.Grammar.PegTable
import FormalModel.Grammar.Admissible
import FormalModel.Grammar.PegExamples
import FormalModel.Grammar.Weight
import FormalModel.Grammar.Levels
import FormalModel.Grammar.Stability
import FormalModel.Grammar.Brackets
import FormalModel.Grammar.Semantics
import FormalModel.Grammar.FrameLoop
import FormalModel.Grammar.Soundness
import FormalModel.Grammar.Completeness
import FormalModel.Grammar.Shapes
import FormalModel.Grammar.FirstFollow
import FormalModel.Grammar.Starts
import FormalModel.Grammar.Lockstep
import FormalModel.Grammar.SiteCheck
import FormalModel.Grammar.Tables
import FormalModel.Grammar.Points
import FormalModel.Grammar.Lookaheads
import FormalModel.Grammar.CompletenessExamples
import FormalModel.Grammar.Deeper
import FormalModel.Grammar.ClassSide
import FormalModel.Grammar.Exclusion
import FormalModel.Grammar.Unambiguity
import FormalModel.Grammar.Composition
import FormalModel.Grammar.Abstract
import FormalModel.Grammar.AbstractTotal
import FormalModel.Grammar.NearestBinary64
import FormalModel.Grammar.Generate
import FormalModel.Grammar.GenerateProofs

/-!
# The formal model of ns-next

The library's root: it imports every module of the model, so that
`lake build` checks every proof and `lake exe check-axioms` sees every
theorem (`docs/design/formal-model.md`).
-/
