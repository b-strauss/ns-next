import FormalModel.Lexical.LexerProofs
import FormalModel.Grammar.FrameLoop

/-!
# A text read whole: the lexer, then the grammar

`parseText` reads a module's text as ns-syntax does: the lexer's pieces
(`lex`), their terminals (`tokensOf`), and the reference parser in the
dialect the module's language id selects (`parseModule`);
`parseCodeBodyText` reads the code body the debugger evaluates, in the
dialect of the frame it stands in. A text the lexer refuses is refused
with the lexer's refusal, before the grammar reads anything.

What a text's acceptance means is proved as far as the reference
parser's theorems reach (`docs/design/formal-model.md`, "The reference
parser"): the pieces are the text's one segmentation (`lex_sound`), and
the start symbol succeeds in the PEG's big-step meaning, leaving only
the end-of-input token, with a tree that breaks no condition
(`parse_evaluates`). That the tree is a derivation of the declarative
grammar (`parse_sound`) is not proved yet, so neither is
`parseText_spec`.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- A text's reading: the lexer's refusal, or what the reference parser
answers for its terminals. -/
inductive TextResult where
  | lexRefused (refusal : Lexical.Refusal)
  | parsed (result : ParseResult)

/-- A text read with `start` in `dialect`: lexed, its terminals parsed. -/
def parseTextAs (dialect : Dialect) (start : Nonterminal) (text : String) : TextResult :=
  match lex text with
  | .error refusal => .lexRefused refusal
  | .ok pieces => .parsed (parse dialect start (tokensOf text pieces))

/-- A module's text, read in the dialect its language id selects. -/
-- spec: syntax.compilation-unit
-- spec: syntax.dialect
def parseText (text : String) : TextResult :=
  match lex text with
  | .error refusal => .lexRefused refusal
  | .ok pieces => .parsed (parseModule (tokensOf text pieces))

/-- A code body's text, read in the dialect of the frame it stands in. -/
-- spec: syntax.dialect
def parseCodeBodyText (dialect : Dialect) (text : String) : TextResult :=
  parseTextAs dialect .codeBody text

/-- What a text read with a start symbol accepts: the lexer's pieces
are the text's segmentation, and the start symbol succeeds over their
terminals in the PEG's meaning, leaving only the end-of-input token,
its tree breaking no condition. -/
theorem parseTextAs_evaluates {dialect : Dialect} {start : Nonterminal} {text : String}
    {tree : DerivationTree} {rest : List GrammarToken}
    (accepted : parseTextAs dialect start text = .parsed (.success tree rest)) :
    ∃ pieces, Segments text (.ok pieces) ∧
      ∃ last restPosition, rest = [last] ∧ last.kind = .endOfInput ∧
        restPosition.input (tokensOf text pieces).toArray = [last] ∧
        firstCondition tree = none ∧
        EvaluatesNode (grammarTable dialect) (tokensOf text pieces).toArray start ⟨[], 0⟩ 0
          (.success tree restPosition) := by
  unfold parseTextAs at accepted
  cases lexed : lex text with
  | error refusal =>
    rw [lexed] at accepted
    cases accepted
  | ok pieces =>
    rw [lexed] at accepted
    simp only [TextResult.parsed.injEq] at accepted
    exact ⟨pieces, lex_sound lexed, parse_evaluates accepted⟩

/-- What a module's text accepts: as `parseTextAs_evaluates` says, in
the dialect its terminals' language id selects. -/
theorem parseText_evaluates {text : String} {tree : DerivationTree} {rest : List GrammarToken}
    (accepted : parseText text = .parsed (.success tree rest)) :
    ∃ pieces, Segments text (.ok pieces) ∧
      ∃ last restPosition, rest = [last] ∧ last.kind = .endOfInput ∧
        restPosition.input (tokensOf text pieces).toArray = [last] ∧
        firstCondition tree = none ∧
        EvaluatesNode (grammarTable (moduleDialect (tokensOf text pieces)))
          (tokensOf text pieces).toArray .compilationUnit ⟨[], 0⟩ 0
          (.success tree restPosition) := by
  unfold parseText at accepted
  cases lexed : lex text with
  | error refusal =>
    rw [lexed] at accepted
    cases accepted
  | ok pieces =>
    rw [lexed] at accepted
    simp only [TextResult.parsed.injEq] at accepted
    exact ⟨pieces, lex_sound lexed, parse_evaluates accepted⟩

/-- A text the lexer refuses is refused with the lexer's refusal, which
the text's segmentation names. -/
theorem parseText_lexRefused {text : String} {refusal : Lexical.Refusal}
    (refused : parseText text = .lexRefused refusal) : Segments text (.error refusal) := by
  unfold parseText at refused
  cases lexed : lex text with
  | error lexRefusal =>
    rw [lexed] at refused
    cases refused
    exact lex_sound lexed
  | ok pieces =>
    rw [lexed] at refused
    cases refused

end FormalModel.Grammar
