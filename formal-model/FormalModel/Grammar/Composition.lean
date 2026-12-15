import FormalModel.Lexical.LexerProofs
import FormalModel.Grammar.Unambiguity

/-!
# A text read whole: the lexer, then the grammar

`parseText` reads a module's text as ns-syntax does: in the dialect
the lexer decides before the first token (`dialectOfText`), the lexer's
pieces (`lex`), their terminals (`tokensOf`), and the reference parser
in the same dialect, which is the one the module's language id selects
wherever the text lexes (`dialectOfText_agrees`); `parseCodeBodyText`
reads the code body the debugger evaluates, in the dialect of the frame
it stands in. A text the lexer refuses is refused with the lexer's
refusal, before the grammar reads anything.

`parseText_spec` and `parseCodeBodyText_spec` compose the lexer's
theorems (`lex_sound`, `lex_complete`) with the reference parser's
(`parse_sound`, `parse_complete`, `parse_refusal_sound`): a text is
accepted with a tree exactly where its one segmentation's terminals
have that valid tree, refused by the lexer exactly where its
segmentation is that refusal, and refused by the grammar only where
its terminals have no valid tree, the refusal's rule the condition a
derivation of them within the limit breaks first.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- A text's reading: the lexer's refusal, or what the reference parser
answers for its terminals. -/
inductive TextResult where
  | lexRefused (refusal : Lexical.Refusal)
  | parsed (result : ParseResult)

/-- A text read with `start` in `dialect`: lexed in it, and its terminals
parsed in it. -/
def parseTextWith (dialect : Dialect) (start : Nonterminal) (text : String) : TextResult :=
  match lex dialect text with
  | .error refusal => .lexRefused refusal
  | .ok pieces => .parsed (parse dialect start (tokensOf text pieces))

/-- A module's text, read in the dialect its lexer decides before its
first token (`dialectOfText`), which is the one its language id selects
wherever the text lexes (`dialectOfText_agrees`). -/
-- spec: syntax.compilation-unit
-- spec: syntax.dialect
-- spec: lex.next.dialect
def parseText (text : String) : TextResult :=
  parseTextWith (dialectOfText text) .compilationUnit text

/-- A code body's text, read in the dialect of the frame it stands in. -/
-- spec: syntax.dialect
def parseCodeBodyText (dialect : Dialect) (text : String) : TextResult :=
  parseTextWith dialect .codeBody text

/-- The lexer's dialect is the one the module's language id selects
(`r[lex.next.dialect]`): wherever the text lexes in the dialect
`dialectOfText` decides, its terminals' first token selects that dialect
(`moduleDialect`), so that the module the grammar reads is derived in
the dialect it was lexed in. -/
-- spec: lex.next.dialect
-- spec: syntax.dialect
theorem dialectOfText_agrees {text : String} {pieces : List Piece}
    (segments : Segments (dialectOfText text) text (.ok pieces)) :
    moduleDialect (tokensOf text pieces) = dialectOfText text := by
  have lexed : lex .newspeak3 text = .ok pieces := by
    rw [← lex_same_in_every_dialect (dialectOfText text), lex_complete segments]
  rw [dialectOfText_of_lex lexed]
  unfold tokensOf
  cases first : (Lexical.tokensOf pieces) with
  | nil => rfl
  | cons token later =>
    simp only [List.map_cons, List.head?_cons, moduleDialect, selectedDialect,
      TokenCondition.isWord, tokenOf, selectsNewspeakNext]
    rfl

/-- What a grammar refusal of `tokens` from `start` under `rule` says of
them, `parse_refusal_sound`'s conclusion: no valid tree exists, and
every derivation of the tokens that stands at depth 0 and nests within
the limit breaks `rule`, the condition its tree breaks first in the
text. -/
def RefusalExplained (dialect : Dialect) (start : Nonterminal) (tokens : List GrammarToken)
    (rule : RefusalRule) : Prop :=
  (∀ tree, ¬ Valid dialect start tokens tree) ∧
    ∀ tree last, last.kind = .endOfInput → Derives dialect start tokens [last] tree →
      Placed (readingsBelow (inputWeight tokens + 1)) dialect 0 tokens tree →
      nestingDepth tree ≤ nestingLimit →
      firstCondition tree = some rule ∧ Refuses tree ⟨rule⟩

/-- What a text read with a start symbol in a dialect answers: it is
accepted with a tree exactly where its segmentation in the dialect has
terminals with that valid tree, refused by the lexer exactly where its
segmentation is that refusal, and refused by the grammar only where its
segmentation's terminals have no valid tree, under the rule of the
condition that a derivation within the limit breaks first
(`RefusalExplained`). -/
theorem parseTextWith_spec {dialect : Dialect} {start : Nonterminal}
    {text : String} (startSymbol : isStartSymbol start = true) :
    (∀ tree, (∃ result, parseTextWith dialect start text = .parsed result ∧
        result.Accepted tree) ↔
      ∃ pieces, Segments dialect text (.ok pieces) ∧
        Valid dialect start (tokensOf text pieces) tree) ∧
    (∀ refusal, parseTextWith dialect start text = .lexRefused refusal ↔
      Segments dialect text (.error refusal)) ∧
    (∀ rule, parseTextWith dialect start text = .parsed (.thrown rule) →
      ∃ pieces, Segments dialect text (.ok pieces) ∧
        RefusalExplained dialect start (tokensOf text pieces) rule) := by
  refine ⟨fun tree => ⟨?_, ?_⟩, fun refusal => ⟨?_, ?_⟩, fun rule refused => ?_⟩
  · rintro ⟨result, parsed, accepted⟩
    unfold parseTextWith at parsed
    cases lexed : lex dialect text with
    | error refusal => rw [lexed] at parsed; cases parsed
    | ok pieces =>
      rw [lexed] at parsed
      cases parsed
      exact ⟨pieces, lex_sound lexed, parse_sound startSymbol accepted⟩
  · rintro ⟨pieces, segments, valid⟩
    refine ⟨_, ?_, parse_complete valid⟩
    unfold parseTextWith
    rw [lex_complete segments]
  · intro refused
    unfold parseTextWith at refused
    cases lexed : lex dialect text with
    | error lexRefusal =>
      rw [lexed] at refused
      cases refused
      exact lex_sound lexed
    | ok pieces => rw [lexed] at refused; cases refused
  · intro segments
    unfold parseTextWith
    rw [lex_complete segments]
  · unfold parseTextWith at refused
    cases lexed : lex dialect text with
    | error refusal => rw [lexed] at refused; cases refused
    | ok pieces =>
      rw [lexed, TextResult.parsed.injEq] at refused
      exact ⟨pieces, lex_sound lexed, parse_refusal_sound startSymbol refused⟩

/-- A module's text read whole (`r[syntax.peg]`), in the dialect its
lexer decides before its first token (`dialectOfText`), which is the one
its language id selects wherever it lexes (`dialectOfText_agrees`):
accepted with a tree exactly where its one segmentation in that dialect
has terminals with that valid tree, refused by the lexer exactly where
its segmentation is that refusal, and refused by the grammar only where
those terminals have no valid tree, under the rule of the condition that
a derivation within the limit breaks first. -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.dialect
-- spec: lex.next.dialect
theorem parseText_spec {text : String} :
    (∀ tree, (∃ result, parseText text = .parsed result ∧ result.Accepted tree) ↔
      ∃ pieces, Segments (dialectOfText text) text (.ok pieces) ∧
        Valid (dialectOfText text) .compilationUnit (tokensOf text pieces) tree) ∧
    (∀ refusal, parseText text = .lexRefused refusal ↔
      Segments (dialectOfText text) text (.error refusal)) ∧
    (∀ rule, parseText text = .parsed (.thrown rule) →
      ∃ pieces, Segments (dialectOfText text) text (.ok pieces) ∧
        RefusalExplained (dialectOfText text) .compilationUnit (tokensOf text pieces) rule) :=
  parseTextWith_spec (start := .compilationUnit) rfl

/-- A code body's text read whole (`r[syntax.code-body]`): as
`parseText_spec` says, lexed and parsed in the dialect of the frame it
stands in. -/
-- spec: syntax.peg
-- spec: syntax.code-body
-- spec: syntax.dialect
theorem parseCodeBodyText_spec {dialect : Dialect} {text : String} :
    (∀ tree, (∃ result, parseCodeBodyText dialect text = .parsed result ∧
        result.Accepted tree) ↔
      ∃ pieces, Segments dialect text (.ok pieces) ∧
        Valid dialect .codeBody (tokensOf text pieces) tree) ∧
    (∀ refusal, parseCodeBodyText dialect text = .lexRefused refusal ↔
      Segments dialect text (.error refusal)) ∧
    (∀ rule, parseCodeBodyText dialect text = .parsed (.thrown rule) →
      ∃ pieces, Segments dialect text (.ok pieces) ∧
        RefusalExplained dialect .codeBody (tokensOf text pieces) rule) :=
  parseTextWith_spec rfl

end FormalModel.Grammar
