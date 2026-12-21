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

/-- The dialect a module's terminals are derived in is the one their
first token decides as the lexer's first token. -/
theorem moduleDialect_tokensOf (text : String) (pieces : List Piece) :
    moduleDialect (tokensOf text pieces) =
      dialectOfFirstToken text (Lexical.tokensOf pieces).head? := by
  unfold tokensOf
  cases (Lexical.tokensOf pieces) with
  | nil => rfl
  | cons token later =>
    simp only [List.map_cons, List.head?_cons, moduleDialect, selectedDialect,
      TokenCondition.isWord, tokenOf, dialectOfFirstToken, selectsNewspeakNext]
    rfl

/-- The lexer's dialect is the one the module's language id selects
(`r[lex.next.dialect]`): wherever the text lexes in the dialect
`dialectOfText` decides, its terminals' first token selects that dialect
(`moduleDialect`), so that the module the grammar reads is derived in
the dialect it was lexed in. It rests on the pieces before the first
token being read alike in every dialect (`LeadsWith.inDialect`). -/
-- spec: lex.next.dialect
-- spec: syntax.dialect
theorem dialectOfText_agrees {text : String} {pieces : List Piece}
    (segments : Segments (dialectOfText text) text (.ok pieces)) :
    moduleDialect (tokensOf text pieces) = dialectOfText text := by
  rw [moduleDialect_tokensOf]
  exact dialectOfFirstToken_of_segments segments

/-- The language id of a module's tree: the text of its `languageId`
node's first leaf, none where the module has no language id. -/
-- spec: syntax.language-id
def languageIdOf : DerivationTree → Option String
  | .node .compilationUnit _ children =>
    match children.childAt 0 with
    | some (.node .languageId _ idChildren) => idChildren.firstLeaf.map GrammarToken.text
    | _ => none
  | _ => none

/-- A language id's tree has the first token it reads as its first
leaf. -/
theorem Derives.languageId_firstLeaf {dialect : Dialect} {identifier : GrammarToken}
    {after rest : List GrammarToken} {tree : DerivationTree}
    (derived : Derives dialect .languageId (identifier :: after) rest tree) :
    ∃ alternative idChildren, tree = .node .languageId alternative idChildren ∧
      idChildren.firstLeaf = some identifier := by
  cases derived with
  | languageIdWord items _ =>
    refine ⟨_, _, rfl, ?_⟩
    cases items with
    | choiceFirst chosen =>
      cases chosen with
      | terminal matched later =>
        cases matched
        cases later
        rfl
    | choiceLater chosen =>
      cases chosen with
      | choiceFirst chosen =>
        cases chosen with
        | terminal matched later =>
          cases matched
          cases later
          rfl
      | choiceLater chosen => cases chosen
  | languageIdName items _ =>
    refine ⟨_, _, rfl, ?_⟩
    cases items with
    | terminal matched later =>
      cases matched
      cases later
      rfl

/-- A text the lexer reads whose first token is spelled `NewspeakNext`
reads it as an identifier. -/
theorem Segments.first_identifier {dialect : Dialect} {text : String} {pieces : List Piece}
    {token : Token} (segments : Segments dialect text (.ok pieces))
    (first : (Lexical.tokensOf pieces).head? = some token)
    (spelled : String.ofList (charactersBetween text token.start token.stop) = "NewspeakNext") :
    token.kind = .identifier := by
  cases segments with
  | read _ segmentsFrom => exact segmentsFrom.first_identifier rfl first spelled

/-- An accepted module's language id selects the dialect its tree is
derived in: a known id, the one that names it, or none for Newspeak3. -/
-- spec: syntax.language-id
-- spec: syntax.language-id.unknown
-- spec: syntax.dialect
theorem Valid.languageId_selects {dialect : Dialect} {text : String} {pieces : List Piece}
    {tree : DerivationTree} (segments : Segments dialect text (.ok pieces))
    (valid : Valid dialect .compilationUnit (tokensOf text pieces) tree) :
    dialectOfLanguageId (languageIdOf tree) = some dialect := by
  obtain ⟨_, _, _, derived, _, wellFormed⟩ := valid
  generalize readTokens : tokensOf text pieces = tokens at derived
  cases derived with
  | @compilationUnitWithLanguageId _ identifier after _ _ items selects =>
    obtain ⟨_, lidChildren, laterChildren, lidItems, _, rfl⟩ :=
      DerivesItems.split items [.rule .languageId]
        [.optional [.rule .classCategory], .rule .classDeclaration] rfl
    cases lidItems with
    | symbol languageDerived lidLater =>
      cases lidLater
      obtain ⟨alternative, idChildren, rfl, firstLeaf⟩ := languageDerived.languageId_firstLeaf
      have unrefused : languageIdRefused
          ((DerivationForest.cons (.node .languageId alternative idChildren) .nil).append
            laterChildren) = false := by
        cases wellFormed with
        | intro unrefused =>
          cases refused : languageIdRefused
              ((DerivationForest.cons (.node .languageId alternative idChildren) .nil).append
                laterChildren) with
          | false => rfl
          | true =>
            exact (unrefused ⟨.languageIdUnknown⟩
              (Refuses.here (by simp [localRefusals, refused]))).elim
      have named : languageIdOf (.node .compilationUnit 0
          ((DerivationForest.cons (.node .languageId alternative idChildren) .nil).append
            laterChildren)) = some identifier.text := by
        simp [languageIdOf, DerivationForest.childAt, DerivationForest.append,
          DerivationForest.toList, firstLeaf]
      simp only [languageIdRefused, DerivationForest.childAt, DerivationForest.append,
        DerivationForest.toList, List.getElem?_cons_zero, firstLeaf] at unrefused
      rw [named]
      by_cases newspeak3 : identifier.text = "Newspeak3"
      · rw [newspeak3, dialectOfLanguageId_newspeak3, ← selects]
        simp [selectedDialect, TokenCondition.isWord, newspeak3]
      · by_cases newspeakNext : identifier.text = "NewspeakNext"
        · rw [newspeakNext, dialectOfLanguageId_newspeakNext, ← selects]
          unfold tokensOf at readTokens
          cases lexed : Lexical.tokensOf pieces with
          | nil => rw [lexed] at readTokens; cases readTokens
          | cons token later =>
            rw [lexed, List.map_cons, List.cons.injEq] at readTokens
            obtain ⟨rfl, _⟩ := readTokens
            have identifierKind := Segments.first_identifier segments (by rw [lexed]; rfl)
              (by simpa [tokenOf] using newspeakNext)
            have spelled : String.ofList (charactersBetween text token.start token.stop) =
                "NewspeakNext" := newspeakNext
            simp [selectedDialect, TokenCondition.isWord, tokenOf, identifierKind, spelled]
        · rw [dialectOfLanguageId_unknown newspeak3 newspeakNext] at unrefused
          cases unrefused
  | compilationUnitWithoutLanguageId items _ =>
    cases items with
    | optionalPresent present later =>
      cases present with
      | symbol categoryDerived categoryLater =>
        cases categoryLater
        obtain ⟨_, _, rfl⟩ := categoryDerived.node_shape
        rfl
    | optionalAbsent later =>
      cases later with
      | symbol declarationDerived _ =>
        obtain ⟨_, _, rfl⟩ := declarationDerived.node_shape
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
      firstCondition dialect tree = some rule ∧ Refuses dialect tree ⟨rule⟩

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

/-- An accepted module's language id selects the dialect its lexer
decided before its first token (`r[lex.next.dialect]`), the one its text
was read in. -/
-- spec: lex.next.dialect
-- spec: syntax.language-id
-- spec: syntax.dialect
theorem parseText_languageId {text : String} {result : ParseResult} {tree : DerivationTree}
    (parsed : parseText text = .parsed result) (accepted : result.Accepted tree) :
    dialectOfLanguageId (languageIdOf tree) = some (dialectOfText text) := by
  obtain ⟨_, segments, valid⟩ := (parseText_spec.1 tree).1 ⟨result, parsed, accepted⟩
  exact Valid.languageId_selects segments valid

/-- The tokens a valid derivation reads are balanced in each pair of
brackets: the frontier is (`Derives.balanced`), the input it is read
from has the frontier's profile but for a split's pieces, which are
never brackets (`consumeAll_carries`), and the end of input after it is
no bracket. -/
theorem Valid.balanced {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree}
    (valid : Valid dialect start tokens tree) (pair : BracketPair) :
    tokensProfile pair tokens = (0, 0) := by
  obtain ⟨-, last, endKind, derivation, -, -⟩ := valid
  obtain ⟨consumed, suffix, pieces, tokensIs, lastIs, -, profiles⟩ :=
    consumeAll_carries tree.frontier derivation.consumes
  have suffixFree : BracketFree suffix := by
    intro piece member
    have inLast : piece ∈ [last] := lastIs ▸ List.mem_append_right _ member
    rw [List.mem_singleton] at inLast
    subst inLast
    rw [endKind]
    rfl
  rw [tokensIs, tokensProfile_append, profiles pair, derivation.balanced,
    tokensProfile_bracketFree suffixFree]
  rfl

/-- A module's text the reference parser accepts lexes into tokens
balanced in each pair of brackets -- parentheses, square brackets and
braces, in either dialect -- closing every bracket they open and none
they did not open. An interpolation's `\(` and `)` are pieces of its
string's tokens, never brackets. So a text whose tokens are not
balanced is refused, which lets the editor read it with the
bracket-repair pass at once (`docs/design/frontend.md`, "Recovery"). -/
-- spec: syntax.compilation-unit
theorem parseText_accepted_balanced {text : String} {result : ParseResult}
    {tree : DerivationTree}
    (parsed : parseText text = .parsed result) (accepted : result.Accepted tree) :
    ∃ pieces, Segments (dialectOfText text) text (.ok pieces) ∧
      ∀ pair : BracketPair, tokensProfile pair (tokensOf text pieces) = (0, 0) := by
  obtain ⟨pieces, segments, valid⟩ := (parseText_spec.1 tree).1 ⟨result, parsed, accepted⟩
  exact ⟨pieces, segments, valid.balanced⟩

end FormalModel.Grammar
