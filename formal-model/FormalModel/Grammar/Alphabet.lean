import FormalModel.Lexical.TextDialect

/-!
# The grammar's alphabet

The grammar's terminals are the lexer's tokens with their spelling and
the bit that says whether each touches the token before
(`docs/design/formal-model.md`, decision 2): `tokensOf` drops the
whitespace and the comments of a reading and keeps every token, the
end-of-input token last, each with the characters it covers.

The grammar splits a token at two places only (decision 28): where a
type, a class's type parameters in Bracha §6's form or a pattern
literal closes, a binary selector that begins with `>` is the closing
`>` and the tokens the lexical rules read from the rest of its
characters (`splitClosingAngle`, `r[syntax.closing-angle]`); and where
a `|` is expected, a `||` is two `|` (`splitDoubleBar`,
`r[syntax.vertical-bar]`), the rest read by the lexical rules of the
module's dialect. Each split is proved to cover exactly the
bytes and the characters of the token it splits, so that no character
is lost or read twice. The joins -- a `-` with the number it touches
and a binary selector that begins with `||` and goes on -- are the
grammar's productions over the joined bit, not the alphabet's.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- A terminal of the grammar: a token's kind, its spelling, the UTF-8
byte offsets of its first byte and past its last, and whether it is
joined to the token before it -- no whitespace and no comment between
the two (decision 2). -/
-- spec: syntax.whitespace-free
structure GrammarToken where
  kind : TokenKind
  text : String
  start : Nat
  stop : Nat
  joined : Bool
  deriving DecidableEq, Repr

/-- The lexer's token a terminal is: its spelling left off. -/
def GrammarToken.token (token : GrammarToken) : Token :=
  ⟨token.kind, token.start, token.stop, token.joined⟩

/-- The bytes a terminal covers. -/
def GrammarToken.bytes (token : GrammarToken) : List Nat :=
  List.range' token.start (token.stop - token.start)

/-! ## The terminals of a reading -/

/-- A token of `text` with its spelling, the characters between its
offsets. -/
def tokenOf (text : String) (token : Token) : GrammarToken :=
  ⟨token.kind, String.ofList (charactersBetween text token.start token.stop), token.start,
    token.stop, token.joined⟩

/-- The terminals of a text the lexer read into `pieces`: every token,
in order, the end-of-input token included, each spelled by the
characters it covers; whitespace and comments dropped, since no
production names them (`r[syntax.whitespace-free]`). -/
-- spec: syntax.whitespace-free
def tokensOf (text : String) (pieces : List Piece) : List GrammarToken :=
  (Lexical.tokensOf pieces).map (tokenOf text)

/-- The terminals keep the tokens: the same kinds, offsets and joined
bits, in the same order, and each spelled by the characters between its
offsets -- so the grammar reads every token the lexer read, and its
bytes, and nothing else. -/
-- spec: syntax.whitespace-free
theorem tokensOf_covers (text : String) (pieces : List Piece) :
    (tokensOf text pieces).map GrammarToken.token = Lexical.tokensOf pieces ∧
      (tokensOf text pieces).flatMap GrammarToken.bytes =
        (Lexical.tokensOf pieces).flatMap Token.bytes ∧
      ∀ token ∈ tokensOf text pieces,
        token.text = String.ofList (charactersBetween text token.start token.stop) := by
  refine ⟨?_, ?_, ?_⟩
  · simp [tokensOf, Function.comp_def, tokenOf, GrammarToken.token]
  · simp only [tokensOf, List.flatMap_map, tokenOf, GrammarToken.bytes]
    rfl
  · intro token member
    simp only [tokensOf, List.mem_map] at member
    obtain ⟨original, _, made⟩ := member
    subst made
    rfl

/-- A reading the lexer accepts ends with the end-of-input token. -/
theorem lexFrom_ends {dialect : Dialect} {stack : List OpenInterpolation}
    {previous : Option Piece} {previousFirst : Option Char}
    {rest : List Char} {position : Nat} {read pieces : List Piece}
    (lexed : lexFrom dialect stack previous previousFirst rest position read = .ok pieces) :
    ∃ stop joined, pieces.getLast? = some (.token ⟨.endOfInput, stop, stop, joined⟩) := by
  fun_induction lexFrom dialect stack previous previousFirst rest position read with
  | case1 previous _ position read =>
    simp only [Except.ok.injEq] at lexed
    subst lexed
    exact ⟨position, joins previous, by simp⟩
  | case2 => cases lexed
  | case3 _ _ _ _ _ _ _ _ _ _ _ _ inductionHypothesis => exact inductionHypothesis lexed
  | case4 => cases lexed
  | case5 => cases lexed
  | case6 _ _ _ _ _ _ _ _ _ _ _ _ _ inductionHypothesis => exact inductionHypothesis lexed
  | case7 => cases lexed
  | case8 _ _ _ _ _ _ _ _ _ _ _ _ inductionHypothesis => exact inductionHypothesis lexed
  | case9 => cases lexed

/-- The last piece of a list, when it is a token, is the last of its
tokens. -/
theorem tokensOf_getLast {pieces : List Piece} {last : Token}
    (ends : pieces.getLast? = some (.token last)) :
    (Lexical.tokensOf pieces).getLast? = some last := by
  obtain ⟨before, split⟩ := List.getLast?_eq_some_iff.mp ends
  subst split
  simp [Lexical.tokensOf, List.filterMap_append]

/-- The terminals of an accepted text end with the end-of-input token,
empty and spelled by no character. -/
-- spec: syntax.compilation-unit
theorem tokensOf_ends {dialect : Dialect} {text : String} {pieces : List Piece}
    (lexed : lex dialect text = .ok pieces) :
    ∃ stop joined,
      (tokensOf text pieces).getLast? = some ⟨.endOfInput, "", stop, stop, joined⟩ := by
  unfold lex at lexed
  split at lexed
  · cases lexed
  · obtain ⟨stop, joined, ends⟩ := lexFrom_ends lexed
    refine ⟨stop, joined, ?_⟩
    have last := tokensOf_getLast ends
    simp only [tokensOf, List.getLast?_map, last, Option.map_some, Option.some.injEq]
    simp only [tokenOf, GrammarToken.mk.injEq, and_true, true_and]
    unfold charactersBetween
    split
    · rename_i rest _
      cases rest <;> simp [takeBytes]
    · rfl

/-! ## The terminals in one pass over the text

`tokenOf` reads a token's characters through `charactersBetween`, which
walks the text from its start, so that `tokensOf` takes time quadratic
in a text of many tokens. The compiled code reads them from a cursor it
carries forward instead, as `projectToRustLoop` does, and `@[csimp]`
makes it the compiled code, the two proved equal on every input. -/

/-- A token's characters, read from `atStart`, the text from its start
on. -/
def charactersFrom (atStart : Option (List Char)) (token : Token) : List Char :=
  match atStart with
  | some rest => takeBytes rest (token.stop - token.start)
  | none => []

/-- `tokenOf`, the characters read from `atStart`. -/
def tokenFrom (atStart : Option (List Char)) (token : Token) : GrammarToken :=
  ⟨token.kind, String.ofList (charactersFrom atStart token), token.start, token.stop,
    token.joined⟩

theorem tokenFrom_eq (text : String) (token : Token) :
    tokenFrom (restAt text token.start) token = tokenOf text token := by
  rfl

/-- The terminals of `tokens`, each read from a cursor carried forward:
`rest`, the text's characters from `cursor` on, the terminals done so
far in `done`, reversed. A token that begins before the cursor -- never
one of a reading, whose tokens stand in the text's order -- is read from
the text's start. -/
def tokensFrom (text : String) (cursor : Nat) (rest : List Char) (done : List GrammarToken) :
    List Token → List GrammarToken
  | [] => done.reverse
  | token :: tokens =>
    match restFrom text cursor rest token.start with
    | some fromToken =>
      tokensFrom text token.start fromToken (tokenFrom (some fromToken) token :: done) tokens
    | none => tokensFrom text cursor rest (tokenFrom none token :: done) tokens

theorem tokensFrom_eq (text : String) :
    ∀ (tokens : List Token) (cursor : Nat) (rest : List Char), restAt text cursor = some rest →
    ∀ done : List GrammarToken,
    tokensFrom text cursor rest done tokens = done.reverse ++ tokens.map (tokenOf text)
  | [], _, _, _, done => by simp [tokensFrom]
  | token :: tokens, cursor, rest, located, done => by
    have reads := restFrom_eq located token.start
    unfold tokensFrom
    split
    · rename_i fromToken atToken
      have here : restAt text token.start = some fromToken := reads ▸ atToken
      rw [tokensFrom_eq text tokens _ _ here, ← here, tokenFrom_eq]
      simp
    · rename_i atToken
      have here : restAt text token.start = none := reads ▸ atToken
      rw [tokensFrom_eq text tokens _ _ located, ← here, tokenFrom_eq]
      simp

/-- `tokensOf` in one pass over the text: the cursor starts at the
text's start. -/
def tokensOfLoop (text : String) (pieces : List Piece) : List GrammarToken :=
  tokensFrom text 0 text.toList [] (Lexical.tokensOf pieces)

/-- The compiled code reads the terminals by the loop; `tokensOf` states
what they are. -/
@[csimp]
theorem tokensOf_eq_tokensOfLoop : @tokensOf = @tokensOfLoop := by
  funext text pieces
  simp [tokensOfLoop, tokensFrom_eq text _ 0 text.toList (by simp [restAt, suffixAt]), tokensOf]

/-! ## The two splits -/

/-- Whether `tokens` stand one after another from `position` to `stop`,
each covering at least one byte and joined to the one before it. -/
def touchesThrough : Nat → Nat → List GrammarToken → Bool
  | position, stop, [] => position == stop
  | position, stop, token :: tokens =>
    token.start == position && token.joined && decide (token.start < token.stop) &&
      touchesThrough token.stop stop tokens

theorem touchesThrough_covers :
    ∀ {position stop : Nat} {tokens : List GrammarToken},
    touchesThrough position stop tokens = true →
    position ≤ stop ∧
      tokens.flatMap GrammarToken.bytes = List.range' position (stop - position) ∧
      ∀ token ∈ tokens, token.joined = true
  | position, stop, [], touches => by
    simp only [touchesThrough, beq_iff_eq] at touches
    subst touches
    simp
  | position, stop, token :: tokens, touches => by
    simp only [touchesThrough, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at touches
    obtain ⟨⟨⟨starts, joined⟩, longer⟩, rest⟩ := touches
    obtain ⟨ordered, covered, allJoined⟩ := touchesThrough_covers rest
    subst starts
    refine ⟨by omega, ?_, ?_⟩
    · rw [List.flatMap_cons, covered, GrammarToken.bytes]
      have whole : stop - token.start = (token.stop - token.start) + (stop - token.stop) := by
        omega
      rw [whole, ← List.range'_append_1, Nat.add_sub_cancel' (Nat.le_of_lt longer)]
    · intro member inside
      simp only [List.mem_cons] at inside
      rcases inside with same | later
      · subst same
        exact joined
      · exact allJoined member later

/-- A terminal moved `offset` bytes on, joined to the one before it. -/
def GrammarToken.shiftedBy (offset : Nat) (token : GrammarToken) : GrammarToken :=
  { token with start := token.start + offset, stop := token.stop + offset, joined := true }

/-- The terminals the lexer reads from a token's characters after its
first: `lex` on them, the end-of-input token dropped, each moved to
stand after the first character, at `start`. They are read in `dialect`,
the module's, whose lexical rules read the token (decision 28): in
NewspeakNext `|||` is one binary selector, in Newspeak3 `||` and `|`
(`r[lex.next.binary-selector]`). -/
def restRead (dialect : Dialect) (start : Nat) (characters : List Char) :
    Option (List GrammarToken) :=
  let restText := String.ofList characters
  match lex dialect restText with
  | .ok pieces => some (((tokensOf restText pieces).dropLast).map (GrammarToken.shiftedBy start))
  | .error _ => none

/-- What a split guarantees: the first terminal begins where the token
begins and is joined as it was; the rest is what the lexer reads in
`dialect` from the token's characters after the first, each terminal
joined to the one before it (decision 28); and together they are
spelled as the token is and cover exactly its bytes. -/
def SplitCovers (dialect : Dialect) (token first : GrammarToken) (rest : List GrammarToken) :
    Prop :=
  first.start = token.start ∧ first.joined = token.joined ∧ rest ≠ [] ∧
    (∀ later ∈ rest, later.joined = true) ∧
    (∃ pieces, lex dialect (String.ofList (token.text.toList.drop 1)) = .ok pieces ∧
      rest = ((tokensOf (String.ofList (token.text.toList.drop 1)) pieces).dropLast).map
        (GrammarToken.shiftedBy (token.start + 1))) ∧
    String.join ((first :: rest).map GrammarToken.text) = token.text ∧
    (first :: rest).flatMap GrammarToken.bytes = token.bytes

/-- A token split after its first character, `character`: a terminal of
`kind` for it, and the terminals the lexer reads from the characters
after it in `dialect`; none unless the token begins with `character`
and the answer is checked to cover the token. -/
def splitAfterFirst (dialect : Dialect) (kind : TokenKind) (character : Char)
    (token : GrammarToken) :
    Option (GrammarToken × List GrammarToken) :=
  match token.text.toList with
  | first :: characters =>
    if first = character then
      match restRead dialect (token.start + 1) characters with
      | some rest =>
        if !rest.isEmpty && touchesThrough (token.start + 1) token.stop rest &&
            String.join (rest.map GrammarToken.text) == String.ofList characters then
          some (⟨kind, String.ofList [character], token.start, token.start + 1, token.joined⟩,
            rest)
        else none
      | none => none
    else none
  | [] => none

/-- A character and the characters after it spell the token they came
from. -/
theorem join_after_first {character : Char} {characters : List Char} {text : String}
    (spelled : text.toList = character :: characters) :
    String.ofList [character] ++ String.ofList characters = text := by
  apply String.toList_injective
  simp [spelled]

/-- A split after the first character covers the token it splits. -/
theorem splitAfterFirst_covers {dialect : Dialect} {kind : TokenKind} {character : Char}
    {token first : GrammarToken} {rest : List GrammarToken}
    (split : splitAfterFirst dialect kind character token = some (first, rest)) :
    first.kind = kind ∧ first.text = String.ofList [character] ∧
      first.stop = first.start + 1 ∧ SplitCovers dialect token first rest := by
  unfold splitAfterFirst at split
  split at split
  · rename_i firstCharacter characters spelled
    split at split
    · rename_i same
      subst same
      split at split
      · rename_i read
        split at split
        · rename_i checks
          simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨madeFirst, madeRest⟩ := split
          subst madeFirst madeRest
          simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
            beq_iff_eq] at checks
          obtain ⟨⟨nonempty, touches⟩, spelledRest⟩ := checks
          obtain ⟨ordered, covered, allJoined⟩ := touchesThrough_covers touches
          refine ⟨rfl, rfl, rfl, rfl, rfl, nonempty, allJoined, ?_, ?_, ?_⟩
          · rw [spelled, List.drop_one, List.tail_cons]
            dsimp only [restRead] at read
            split at read
            · rename_i pieces lexed
              exact ⟨pieces, lexed, (Option.some.inj read).symm⟩
            · cases read
          · simp only [List.map_cons, String.join_cons, spelledRest]
            exact join_after_first spelled
          · rw [List.flatMap_cons, covered, GrammarToken.bytes, GrammarToken.bytes]
            simp only
            rw [show token.start + 1 - token.start = 1 by omega, List.range'_one,
              List.singleton_append, ← List.range'_succ]
            congr 1
            omega
        · cases split
      · cases split
    · cases split
  · cases split

/-- The kinds the lexical rules read a binary selector's characters
after its first as: special characters alone make a binary selector, an
`=`, a `<`, a `>`, a `|` or a `||`, and never a bracket, a `:`, a `.` or
a `^`. -/
def continuesSelector : TokenKind → Bool
  | .binarySelector | .equals | .lessThan | .greaterThan | .bar | .doubleBar => true
  | _ => false

/-- Decision 28's closing `>`: a binary selector that begins with `>`,
where a type, a class's type parameters in Bracha §6's form or a pattern
literal closes, is the `>` and the tokens the lexical rules of
`dialect`, the module's, read from the rest of its characters, each
joined to the one before it; none for
any other token. The answer is checked to cover the token, and each
token of the rest to be of a kind a selector's characters are read as
(`continuesSelector`), as the bar's split checks its rest; both hold for
every binary selector the lexer reads: `>>` is two `>`, `>>=` the `>`
and the selector `>=`, which a closing `>` further out may split
again. The split is Newspeak3's alone: NewspeakNext's closing `>` is
the token `>` and nothing else (`r[syntax.next.closing-angle]`). -/
-- spec: syntax.closing-angle
-- spec: syntax.next.closing-angle
def splitClosingAngle (dialect : Dialect) (token : GrammarToken) :
    Option (GrammarToken × List GrammarToken) :=
  if dialect == .newspeak3 && token.kind == .binarySelector then
    match splitAfterFirst dialect .greaterThan '>' token with
    | some (first, rest) =>
      if rest.all (fun later => continuesSelector later.kind) then some (first, rest) else none
    | none => none
  else none

/-- The closing `>` and the rest cover the selector they split: the `>`
first, at the selector's start and joined as it was, then what the lexer
reads from the selector's other characters, each joined to the one
before it and of a kind a selector's characters are read as, spelled
together as the selector and covering exactly its bytes. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_covers {dialect : Dialect} {token first : GrammarToken}
    {rest : List GrammarToken} (split : splitClosingAngle dialect token = some (first, rest)) :
    token.kind = .binarySelector ∧ first.kind = .greaterThan ∧ first.text = ">" ∧
      first.stop = first.start + 1 ∧ (∀ later ∈ rest, continuesSelector later.kind = true) ∧
      SplitCovers dialect token first rest := by
  unfold splitClosingAngle at split
  split at split
  · rename_i selector
    split at split
    · rename_i madeFirst madeRest splitAfter
      split at split
      · rename_i kinds
        simp only [Option.some.injEq, Prod.mk.injEq] at split
        obtain ⟨rfl, rfl⟩ := split
        obtain ⟨kind, spelled, stops, covers⟩ := splitAfterFirst_covers splitAfter
        exact ⟨by simp only [Bool.and_eq_true, beq_iff_eq] at selector; exact selector.2, kind,
          by rw [spelled], stops,
          fun later member => List.all_eq_true.mp kinds later member, covers⟩
      · cases split
    · cases split
  · cases split

/-- Decision 28's bar: where a `|` is expected, the token `||` is two
`|`, the second the bar the lexer reads after the first, joined to it;
none for any other token. The split is Newspeak3's alone: NewspeakNext's
delimiter `|` is the token `|` and nothing else
(`r[syntax.next.vertical-bar]`). -/
-- spec: syntax.vertical-bar
-- spec: syntax.next.vertical-bar
def splitDoubleBar (dialect : Dialect) (token : GrammarToken) :
    Option (GrammarToken × List GrammarToken) :=
  if token.kind == .doubleBar && dialect == .newspeak3 then
    match splitAfterFirst dialect .bar '|' token with
    | some (first, rest) =>
      if rest.map GrammarToken.kind == [.bar] then some (first, rest) else none
    | none => none
  else none

/-- The two bars cover the `||` they split: the first at its start and
joined as it was, the second what the lexer reads after it, joined to
it, spelled together as the `||` and covering exactly its bytes. -/
-- spec: syntax.vertical-bar
theorem splitDoubleBar_covers {dialect : Dialect} {token first : GrammarToken}
    {rest : List GrammarToken} (split : splitDoubleBar dialect token = some (first, rest)) :
    token.kind = .doubleBar ∧ first.kind = .bar ∧ first.text = "|" ∧
      (∀ later ∈ rest, later.kind = .bar) ∧ rest.length = 1 ∧
      SplitCovers dialect token first rest := by
  unfold splitDoubleBar at split
  split at split
  · rename_i bars
    split at split
    · rename_i madeFirst madeRest splitAfter
      split at split
      · rename_i kinds
        simp only [Option.some.injEq, Prod.mk.injEq] at split
        obtain ⟨sameFirst, sameRest⟩ := split
        subst sameFirst sameRest
        obtain ⟨kind, spelled, _, covers⟩ := splitAfterFirst_covers splitAfter
        simp only [beq_iff_eq] at kinds
        refine ⟨by simp only [Bool.and_eq_true, beq_iff_eq] at bars; exact bars.1, kind, by rw [spelled], ?_, ?_, covers⟩
        · intro later member
          have mapped : later.kind ∈ madeRest.map GrammarToken.kind :=
            List.mem_map_of_mem member
          rw [kinds] at mapped
          simpa using mapped
        · simpa using congrArg List.length kinds
      · cases split
    · cases split
  · cases split

/-! ## The splits computed

A closing `>` is split in Newspeak3 alone, and so is a `||` where a `|`
is expected. -/

/-- `>>` closes two types or patterns, `<x: <y: 1>>`: two `>`. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_twice :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">>", 4, 6, true⟩ =
      some (⟨.greaterThan, ">", 4, 5, true⟩, [⟨.greaterThan, ">", 5, 6, true⟩]) := by
  decide +kernel

/-- `>=` after a type, `| count <Integer>= 1. |`: the `>` and `=`. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_equals :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">=", 3, 5, true⟩ =
      some (⟨.greaterThan, ">", 3, 4, true⟩, [⟨.equals, "=", 4, 5, true⟩]) := by
  decide +kernel

/-- `>||` after a type, `|| a <A>||`: the `>` and the `||` that ends the
simultaneous section. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_double_bar :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">||", 0, 3, false⟩ =
      some (⟨.greaterThan, ">", 0, 1, false⟩, [⟨.doubleBar, "||", 1, 3, true⟩]) := by
  decide +kernel

/-- `>>=` is the `>` and the selector `>=`, which a closing `>` further
out splits again. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_again :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">>=", 7, 10, true⟩ =
      some (⟨.greaterThan, ">", 7, 8, true⟩, [⟨.binarySelector, ">=", 8, 10, true⟩]) := by
  decide +kernel

/-- No other token is split at a closing `>`: `>` alone is already one,
and a selector that does not begin with `>` stays whole. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_only_angles (dialect : Dialect) :
    splitClosingAngle dialect ⟨.greaterThan, ">", 0, 1, false⟩ = none ∧
      splitClosingAngle dialect ⟨.binarySelector, "<=", 0, 2, false⟩ = none := by
  cases dialect <;> decide +kernel

/-- `||` where a `|` is expected, `[:x || t | t]`: two `|`. -/
-- spec: syntax.vertical-bar
theorem splitDoubleBar_two_bars :
    splitDoubleBar .newspeak3 ⟨.doubleBar, "||", 5, 7, false⟩ =
      some (⟨.bar, "|", 5, 6, false⟩, [⟨.bar, "|", 6, 7, true⟩]) := by
  decide +kernel

/-- `>|||` after a type: the `>`, then `||` and `|`, which Newspeak3
reads from `|||`. -/
-- spec: syntax.closing-angle
theorem splitClosingAngle_reads_its_rest :
    splitClosingAngle .newspeak3 ⟨.binarySelector, ">|||", 0, 4, false⟩ =
      some (⟨.greaterThan, ">", 0, 1, false⟩,
        [⟨.doubleBar, "||", 1, 3, true⟩, ⟨.bar, "|", 3, 4, true⟩]) := by
  decide +kernel

/-- NewspeakNext splits no closing `>`: `>>`, `>=` and `>|` stay the
binary selectors they are, refused where a `>` closes a type, a class's
type parameters or a pattern. -/
-- spec: syntax.next.closing-angle
theorem splitClosingAngle_none_in_newspeakNext (token : GrammarToken) :
    splitClosingAngle .newspeakNext token = none := by
  simp [splitClosingAngle]

/-- NewspeakNext splits no `||`: where a `|` is expected, `||` stays the
token it is, refused there, `{:x || t | t}`. -/
-- spec: syntax.next.vertical-bar
theorem splitDoubleBar_none_in_newspeakNext (token : GrammarToken) :
    splitDoubleBar .newspeakNext token = none := by
  simp [splitDoubleBar]

end FormalModel.Grammar
