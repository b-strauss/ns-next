import FormalModel.Lexical.LexerProofs
import FormalModel.Grammar.Unambiguity

/-!
# A text read whole: the lexer, then the grammar

`parseText` reads a module's text as ns-syntax does: the lexer's pieces
(`lex`), their terminals (`tokensOf`), and the reference parser in the
dialect the module's language id selects (`parseModule`);
`parseCodeBodyText` reads the code body the debugger evaluates, in the
dialect of the frame it stands in. A text the lexer refuses is refused
with the lexer's refusal, before the grammar reads anything.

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

/-- A text read with `start`, its terminals lexed and parsed in the
dialect `dialectOf` chooses for them. -/
def parseTextWith (dialectOf : List GrammarToken → Dialect) (start : Nonterminal)
    (text : String) : TextResult :=
  match lex text with
  | .error refusal => .lexRefused refusal
  | .ok pieces => .parsed (parse (dialectOf (tokensOf text pieces)) start (tokensOf text pieces))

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
  parseTextWith (fun _ => dialect) .codeBody text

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

/-- What a text read with a start symbol answers: it is accepted with
a tree exactly where its segmentation's terminals have that valid tree,
refused by the lexer exactly where its segmentation is that refusal,
and refused by the grammar only where its segmentation's terminals
have no valid tree, under the rule of the condition that a derivation
within the limit breaks first (`RefusalExplained`). -/
theorem parseTextWith_spec {dialectOf : List GrammarToken → Dialect} {start : Nonterminal}
    {text : String} (startSymbol : isStartSymbol start = true) :
    (∀ tree, (∃ result, parseTextWith dialectOf start text = .parsed result ∧
        result.Accepted tree) ↔
      ∃ pieces, Segments text (.ok pieces) ∧
        Valid (dialectOf (tokensOf text pieces)) start (tokensOf text pieces) tree) ∧
    (∀ refusal, parseTextWith dialectOf start text = .lexRefused refusal ↔
      Segments text (.error refusal)) ∧
    (∀ rule, parseTextWith dialectOf start text = .parsed (.thrown rule) →
      ∃ pieces, Segments text (.ok pieces) ∧
        RefusalExplained (dialectOf (tokensOf text pieces)) start (tokensOf text pieces) rule) := by
  refine ⟨fun tree => ⟨?_, ?_⟩, fun refusal => ⟨?_, ?_⟩, fun rule refused => ?_⟩
  · rintro ⟨result, parsed, accepted⟩
    unfold parseTextWith at parsed
    cases lexed : lex text with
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
    cases lexed : lex text with
    | error lexRefusal =>
      rw [lexed] at refused
      cases refused
      exact lex_sound lexed
    | ok pieces => rw [lexed] at refused; cases refused
  · intro segments
    unfold parseTextWith
    rw [lex_complete segments]
  · unfold parseTextWith at refused
    cases lexed : lex text with
    | error refusal => rw [lexed] at refused; cases refused
    | ok pieces =>
      rw [lexed, TextResult.parsed.injEq] at refused
      exact ⟨pieces, lex_sound lexed, parse_refusal_sound startSymbol refused⟩

/-- A module's text read whole (`r[syntax.peg]`): accepted with a tree
exactly where its one segmentation's terminals have that valid tree in
the dialect their language id selects, refused by the lexer exactly
where its segmentation is that refusal, and refused by the grammar
only where those terminals have no valid tree, under the rule of the
condition that a derivation within the limit breaks first. -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.dialect
theorem parseText_spec {text : String} :
    (∀ tree, (∃ result, parseText text = .parsed result ∧ result.Accepted tree) ↔
      ∃ pieces, Segments text (.ok pieces) ∧
        Valid (moduleDialect (tokensOf text pieces)) .compilationUnit (tokensOf text pieces)
          tree) ∧
    (∀ refusal, parseText text = .lexRefused refusal ↔ Segments text (.error refusal)) ∧
    (∀ rule, parseText text = .parsed (.thrown rule) →
      ∃ pieces, Segments text (.ok pieces) ∧
        RefusalExplained (moduleDialect (tokensOf text pieces)) .compilationUnit
          (tokensOf text pieces) rule) :=
  parseTextWith_spec (dialectOf := moduleDialect) (start := .compilationUnit) rfl

/-- A code body's text read whole (`r[syntax.code-body]`): as
`parseText_spec` says, in the dialect of the frame it stands in. -/
-- spec: syntax.peg
-- spec: syntax.code-body
-- spec: syntax.dialect
theorem parseCodeBodyText_spec {dialect : Dialect} {text : String} :
    (∀ tree, (∃ result, parseCodeBodyText dialect text = .parsed result ∧
        result.Accepted tree) ↔
      ∃ pieces, Segments text (.ok pieces) ∧ Valid dialect .codeBody (tokensOf text pieces) tree) ∧
    (∀ refusal, parseCodeBodyText dialect text = .lexRefused refusal ↔
      Segments text (.error refusal)) ∧
    (∀ rule, parseCodeBodyText dialect text = .parsed (.thrown rule) →
      ∃ pieces, Segments text (.ok pieces) ∧
        RefusalExplained dialect .codeBody (tokensOf text pieces) rule) :=
  parseTextWith_spec rfl

end FormalModel.Grammar
