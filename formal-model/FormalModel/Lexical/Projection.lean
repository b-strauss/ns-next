import FormalModel.Lexical.LexerProofs

/-!
# The projection onto `ns-syntax`'s tokens

The differential run (`Differential/Lexer.lean`) holds `ns-syntax`'s
lexer to `lex` over every source of the repository. The two answer in
different vocabularies: the model keeps whitespace and comments as
pieces, has a kind for each kind of number and of string, and reads a
number's sign as a `-` token joined to it (`lex.number.sign`), where
`ns-syntax` drops whitespace and comments, has one kind of number and of
string, and reads a `-` directly followed by a digit as part of the
number. `projectToRust` maps the model's pieces into `ns-syntax`'s
tokens, and the theorems below say that it hides nothing: every model
kind has its one `ns-syntax` kind and every `ns-syntax` kind is reached
(`TokenKind.toRust`), and the projected tokens cover exactly the bytes
the model's tokens cover (`projectToRust_covers`), so a token the model
reads and `ns-syntax` does not, or the other way round, shows as a
difference in the tokens compared.

`lex` drops the pieces before a refusal, as the segmentation does, while
`ns-syntax` keeps the tokens before its first diagnostic; the run
compares those too, so `lexReading` reads a text as `lex` does but keeps
them, `lexReading_result` proves that it answers what `lex` answers,
and `lexReading_refused` and `lexReading_accepted` that the pieces it
keeps are the book's reading: a chain of lexemes up to the refusal.
-/

namespace FormalModel.Lexical

variable {dialect : Dialect}

/-! ## `ns-syntax`'s token kinds -/

/-- `ns-syntax`'s token kinds (`crates/ns-syntax/src/token.rs`), one
constructor each. The four words with tokens of their own are named
after their words, which Lean reserves. -/
inductive RustTokenKind where
  | identifier
  | keyword
  | setterKeyword
  | binarySelector
  | classWord
  | privateWord
  | publicWord
  | protectedWord
  | leftParenthesis
  | rightParenthesis
  | leftBracket
  | rightBracket
  | leftBrace
  | rightBrace
  | bar
  | doubleBar
  | caret
  | dot
  | semicolon
  | colon
  | equals
  | colonColonEquals
  | lessThan
  | greaterThan
  | mixinOperator
  | eventualSendOperator
  | number
  | string
  | symbol
  | endOfInput
  deriving DecidableEq, Repr

/-- The name `ns-syntax` gives a kind, as its token dump spells it
(`format!("{:?}", kind)` in `crates/ns-analyzer/src/token_dump.rs`), so
that a kind the dump names is read back by its name. -/
def RustTokenKind.name : RustTokenKind → String
  | .identifier => "Identifier"
  | .keyword => "Keyword"
  | .setterKeyword => "SetterKeyword"
  | .binarySelector => "BinarySelector"
  | .classWord => "Class"
  | .privateWord => "Private"
  | .publicWord => "Public"
  | .protectedWord => "Protected"
  | .leftParenthesis => "LeftParenthesis"
  | .rightParenthesis => "RightParenthesis"
  | .leftBracket => "LeftBracket"
  | .rightBracket => "RightBracket"
  | .leftBrace => "LeftBrace"
  | .rightBrace => "RightBrace"
  | .bar => "Bar"
  | .doubleBar => "DoubleBar"
  | .caret => "Caret"
  | .dot => "Dot"
  | .semicolon => "Semicolon"
  | .colon => "Colon"
  | .equals => "Equals"
  | .colonColonEquals => "ColonColonEquals"
  | .lessThan => "LessThan"
  | .greaterThan => "GreaterThan"
  | .mixinOperator => "MixinOperator"
  | .eventualSendOperator => "EventualSendOperator"
  | .number => "Number"
  | .string => "String"
  | .symbol => "Symbol"
  | .endOfInput => "EndOfInput"

/-- No two kinds share a name, so a name the dump prints names one
kind. -/
theorem RustTokenKind.name_injective {kind other : RustTokenKind} (same : kind.name = other.name) :
    kind = other := by
  cases kind <;> cases other <;> first | rfl | (simp [RustTokenKind.name] at same)

/-! ## The table of kinds -/

/-- The `ns-syntax` kind of a model kind: the same kind, but that the
two kinds of number are one `Number` and the two kinds of string one
`String`. A total function, so that no kind is left unmapped. -/
-- spec: lex.number
-- spec: lex.number.radix
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
def TokenKind.toRust : TokenKind → RustTokenKind
  | .identifier => .identifier
  | .keyword => .keyword
  | .setterKeyword => .setterKeyword
  | .binarySelector => .binarySelector
  | .classWord => .classWord
  | .publicWord => .publicWord
  | .protectedWord => .protectedWord
  | .privateWord => .privateWord
  | .leftParenthesis => .leftParenthesis
  | .rightParenthesis => .rightParenthesis
  | .leftBracket => .leftBracket
  | .rightBracket => .rightBracket
  | .leftBrace => .leftBrace
  | .rightBrace => .rightBrace
  | .caret => .caret
  | .dot => .dot
  | .semicolon => .semicolon
  | .colon => .colon
  | .bar => .bar
  | .doubleBar => .doubleBar
  | .equals => .equals
  | .lessThan => .lessThan
  | .greaterThan => .greaterThan
  | .colonColonEquals => .colonColonEquals
  | .mixinOperator => .mixinOperator
  | .eventualSendOperator => .eventualSendOperator
  | .decimalNumber => .number
  | .radixNumber => .number
  | .singleQuotedString => .string
  | .doubleQuotedString => .string
  | .symbol => .symbol
  | .endOfInput => .endOfInput

/-- The table of kinds, every model kind once with its `ns-syntax` kind,
in `TokenKind`'s order: the rows a reader checks against `token.rs`. -/
def kindTable : List (TokenKind × RustTokenKind) :=
  [(.identifier, .identifier), (.keyword, .keyword), (.setterKeyword, .setterKeyword),
    (.binarySelector, .binarySelector), (.classWord, .classWord), (.publicWord, .publicWord),
    (.protectedWord, .protectedWord), (.privateWord, .privateWord),
    (.leftParenthesis, .leftParenthesis), (.rightParenthesis, .rightParenthesis),
    (.leftBracket, .leftBracket), (.rightBracket, .rightBracket), (.leftBrace, .leftBrace),
    (.rightBrace, .rightBrace), (.caret, .caret), (.dot, .dot), (.semicolon, .semicolon),
    (.colon, .colon), (.bar, .bar), (.doubleBar, .doubleBar), (.equals, .equals),
    (.lessThan, .lessThan), (.greaterThan, .greaterThan),
    (.colonColonEquals, .colonColonEquals), (.mixinOperator, .mixinOperator),
    (.eventualSendOperator, .eventualSendOperator), (.decimalNumber, .number),
    (.radixNumber, .number), (.singleQuotedString, .string), (.doubleQuotedString, .string),
    (.symbol, .symbol), (.endOfInput, .endOfInput)]

/-- Every row of the table is the function's: the projection maps each
model kind as the table says, and the table names every model kind. -/
theorem kindTable_is_toRust (kind : TokenKind) : kindTable.lookup kind = some kind.toRust := by
  cases kind <;> rfl

/-- The table has one row a model kind, none twice, so its rows are all
of it. -/
theorem kindTable_rows_are_every_kind_once :
    kindTable.length = 32 ∧ (kindTable.map Prod.fst).Nodup := by
  decide

/-- Every `ns-syntax` kind is some model kind's, so the projection can
answer every token `ns-syntax` emits. -/
theorem TokenKind.toRust_reaches_every_kind (rustKind : RustTokenKind) :
    ∃ kind : TokenKind, kind.toRust = rustKind := by
  cases rustKind
  case identifier => exact ⟨.identifier, rfl⟩
  case keyword => exact ⟨.keyword, rfl⟩
  case setterKeyword => exact ⟨.setterKeyword, rfl⟩
  case binarySelector => exact ⟨.binarySelector, rfl⟩
  case classWord => exact ⟨.classWord, rfl⟩
  case privateWord => exact ⟨.privateWord, rfl⟩
  case publicWord => exact ⟨.publicWord, rfl⟩
  case protectedWord => exact ⟨.protectedWord, rfl⟩
  case leftParenthesis => exact ⟨.leftParenthesis, rfl⟩
  case rightParenthesis => exact ⟨.rightParenthesis, rfl⟩
  case leftBracket => exact ⟨.leftBracket, rfl⟩
  case rightBracket => exact ⟨.rightBracket, rfl⟩
  case leftBrace => exact ⟨.leftBrace, rfl⟩
  case rightBrace => exact ⟨.rightBrace, rfl⟩
  case bar => exact ⟨.bar, rfl⟩
  case doubleBar => exact ⟨.doubleBar, rfl⟩
  case caret => exact ⟨.caret, rfl⟩
  case dot => exact ⟨.dot, rfl⟩
  case semicolon => exact ⟨.semicolon, rfl⟩
  case colon => exact ⟨.colon, rfl⟩
  case equals => exact ⟨.equals, rfl⟩
  case colonColonEquals => exact ⟨.colonColonEquals, rfl⟩
  case lessThan => exact ⟨.lessThan, rfl⟩
  case greaterThan => exact ⟨.greaterThan, rfl⟩
  case mixinOperator => exact ⟨.mixinOperator, rfl⟩
  case eventualSendOperator => exact ⟨.eventualSendOperator, rfl⟩
  case number => exact ⟨.decimalNumber, rfl⟩
  case string => exact ⟨.singleQuotedString, rfl⟩
  case symbol => exact ⟨.symbol, rfl⟩
  case endOfInput => exact ⟨.endOfInput, rfl⟩

/-- Only the kinds of number and of string share an `ns-syntax` kind:
every other model kind is told apart after the projection. -/
theorem TokenKind.toRust_merges_only_numbers_and_strings {kind other : TokenKind}
    (same : kind.toRust = other.toRust) :
    kind = other ∨ (kind.toRust = .number ∧ other.toRust = .number) ∨
      (kind.toRust = .string ∧ other.toRust = .string) := by
  cases kind <;> cases other <;> simp_all [TokenKind.toRust]

/-! ## The projection -/

/-- An `ns-syntax` token: its kind and the UTF-8 byte offsets of its
first byte and past its last, as the token dump's `bytes` gives them. -/
structure RustToken where
  kind : RustTokenKind
  start : Nat
  stop : Nat
  deriving DecidableEq, Repr

/-- The tokens of a list of pieces, whitespace and comments dropped. -/
def tokensOf (pieces : List Piece) : List Token :=
  pieces.filterMap fun piece =>
    match piece with
    | .token token => some token
    | _ => none

theorem mem_tokensOf_cons {token : Token} {piece : Piece} {pieces : List Piece} :
    token ∈ tokensOf (piece :: pieces) ↔ piece = .token token ∨ token ∈ tokensOf pieces := by
  cases piece <;> simp [tokensOf, eq_comm]

theorem mem_tokensOf_reverse {token : Token} {pieces : List Piece} :
    token ∈ tokensOf pieces.reverse ↔ token ∈ tokensOf pieces := by
  simp [tokensOf, List.filterMap_reverse]

/-- A model token as `ns-syntax`'s, its kind mapped by the table. -/
def Token.toRust (token : Token) : RustToken :=
  ⟨token.kind.toRust, token.start, token.stop⟩

/-- Whether `sign` is the `-` that is the sign of the decimal number
`number` (`lex.number.sign`, `isSignBefore`): `ns-syntax` reads the two
as one number. -/
-- spec: lex.number.sign
def signsNumber (text : String) (sign number : Token) : Bool :=
  number.kind == .decimalNumber && isSignBefore text (some (.token sign)) number.start

/-- The tokens projected, each sign merged with the number it signs,
the tokens done so far in `done`, reversed. A loop, so that a long
source needs no stack. -/
def mergeSigns (text : String) (done : List RustToken) : List Token → List RustToken
  | [] => done.reverse
  | [token] => (token.toRust :: done).reverse
  | sign :: number :: rest =>
    if signsNumber text sign number then
      mergeSigns text (⟨.number, sign.start, number.stop⟩ :: done) rest
    else mergeSigns text (sign.toRust :: done) (number :: rest)

/-- The model's pieces of `text` as `ns-syntax`'s tokens: whitespace and
comments dropped, a number's sign merged with its number
(`lex.number.sign`), every kind mapped by the table. -/
-- spec: lex.number.sign
-- spec: lex.whitespace
def projectToRust (text : String) (pieces : List Piece) : List RustToken :=
  mergeSigns text [] (tokensOf pieces)

/-! ## The projection in one pass over the text

`signsNumber` reads the sign's character through `characterAt`, which
walks the text from its start, so that `projectToRust` takes time
quadratic in a text of many signed numbers. The compiled projection
reads the characters from a cursor it carries forward instead, as
`lexFrom` carries the text's rest, and `@[csimp]` makes the compiled
code run it, the two proved equal on every input. -/

/-- Characters past a suffix found at `position` are found from that
suffix: `more` bytes on from it are `position + more` bytes on from the
start. -/
theorem suffixAt_add : ∀ {characters rest : List Char} {position : Nat},
    suffixAt characters position = some rest → ∀ more : Nat,
    suffixAt characters (position + more) = suffixAt rest more
  | characters, rest, 0, found, more => by
    simp only [suffixAt, Option.some.injEq] at found
    subst found
    simp
  | [], _, _ + 1, found, _ => by simp [suffixAt] at found
  | character :: after, rest, position + 1, found, more => by
    simp only [suffixAt] at found
    split at found
    · cases found
    · rename_i outside
      rw [show position + 1 + more = (position + more) + 1 by omega]
      simp only [suffixAt]
      split
      · omega
      · rw [show position + more + 1 - character.utf8Size =
          (position + 1 - character.utf8Size) + more by omega]
        exact suffixAt_add found more

/-- The text's characters from `position` on, read from a cursor: `rest`,
the characters from `cursor` on, walked forward where `position` lies at
or past `cursor`, the text walked from its start otherwise. -/
def restFrom (text : String) (cursor : Nat) (rest : List Char) (position : Nat) :
    Option (List Char) :=
  if cursor ≤ position then suffixAt rest (position - cursor) else restAt text position

theorem restFrom_eq {text : String} {cursor : Nat} {rest : List Char}
    (located : restAt text cursor = some rest) (position : Nat) :
    restFrom text cursor rest position = restAt text position := by
  unfold restFrom
  split
  · rename_i before
    unfold restAt at located ⊢
    rw [← suffixAt_add located, Nat.add_sub_cancel' before]
  · rfl

/-- `signsNumber`, the sign's characters read from `atSign`, the text
from the sign's start on. -/
def signsNumberFrom (atSign : Option (List Char)) (sign number : Token) : Bool :=
  number.kind == .decimalNumber && sign.kind == .binarySelector &&
    sign.stop == number.start && sign.start + 1 == number.start &&
    match atSign with
    | some ('-' :: next :: _) => isDigit next
    | _ => false

theorem signsNumberFrom_eq (text : String) (sign number : Token) :
    signsNumberFrom (restAt text sign.start) sign number = signsNumber text sign number := by
  unfold signsNumberFrom signsNumber isSignBefore
  by_cases adjacent : sign.start + 1 = number.start
  · rw [← adjacent]
    cases located : restAt text sign.start with
    | none => simp [characterAt, located]
    | some rest =>
      match rest, located with
      | [], located => simp [characterAt, located]
      | character :: after, located =>
        by_cases minus : character = '-'
        · subst minus
          have next := restAt_one located rfl
          cases after with
          | nil => simp [characterIs, characterAt, located, next]
          | cons following more => simp [characterIs, characterAt, located, next, Bool.and_assoc]
        · simp [characterAt, located, minus]
  · have notAdjacent : (sign.start + 1 == number.start) = false := by simpa using adjacent
    simp [notAdjacent]

/-- `mergeSigns`, each sign's characters read from a cursor carried
forward: `rest`, the text's characters from `cursor` on. A token that
begins before the cursor -- never one of a reading, whose tokens stand
in the text's order -- is read from the text's start. -/
def mergeSignsFrom (text : String) (cursor : Nat) (rest : List Char) (done : List RustToken) :
    List Token → List RustToken
  | [] => done.reverse
  | [token] => (token.toRust :: done).reverse
  | sign :: number :: tokens =>
    match restFrom text cursor rest sign.start with
    | some fromSign =>
      if signsNumberFrom (some fromSign) sign number then
        mergeSignsFrom text sign.start fromSign (⟨.number, sign.start, number.stop⟩ :: done)
          tokens
      else mergeSignsFrom text sign.start fromSign (sign.toRust :: done) (number :: tokens)
    | none =>
      if signsNumberFrom none sign number then
        mergeSignsFrom text cursor rest (⟨.number, sign.start, number.stop⟩ :: done) tokens
      else mergeSignsFrom text cursor rest (sign.toRust :: done) (number :: tokens)

theorem mergeSignsFrom_eq (text : String) :
    ∀ (cursor : Nat) (rest : List Char), restAt text cursor = some rest →
    ∀ (done : List RustToken) (tokens : List Token),
    mergeSignsFrom text cursor rest done tokens = mergeSigns text done tokens
  | _, _, _, done, [] => by simp [mergeSignsFrom, mergeSigns]
  | _, _, _, done, [token] => by simp [mergeSignsFrom, mergeSigns]
  | cursor, rest, located, done, sign :: number :: tokens => by
    have reads := restFrom_eq located sign.start
    unfold mergeSignsFrom
    split
    · rename_i fromSign atSign
      have here : restAt text sign.start = some fromSign := reads ▸ atSign
      have signs := signsNumberFrom_eq text sign number
      rw [here] at signs
      unfold mergeSigns
      rw [signs]
      split
      · exact mergeSignsFrom_eq text _ _ here _ tokens
      · exact mergeSignsFrom_eq text _ _ here _ (number :: tokens)
    · rename_i atSign
      have here : restAt text sign.start = none := reads ▸ atSign
      have signs := signsNumberFrom_eq text sign number
      rw [here] at signs
      unfold mergeSigns
      rw [signs]
      split
      · exact mergeSignsFrom_eq text _ _ located _ tokens
      · exact mergeSignsFrom_eq text _ _ located _ (number :: tokens)
termination_by _ _ _ _ tokens => tokens.length

/-- `projectToRust` in one pass over the text: the cursor starts at the
text's start. -/
def projectToRustLoop (text : String) (pieces : List Piece) : List RustToken :=
  mergeSignsFrom text 0 text.toList [] (tokensOf pieces)

/-- The compiled code projects by the loop; `projectToRust` states what
the projection is. -/
@[csimp]
theorem projectToRust_eq_projectToRustLoop : @projectToRust = @projectToRustLoop := by
  funext text pieces
  exact (mergeSignsFrom_eq text 0 text.toList (by simp [restAt, suffixAt]) []
    (tokensOf pieces)).symm

/-! ## What is merged -/

/-- The projection of `tokens` is `projected`, `merges` pairs merged: each
model token becomes its own `ns-syntax` token, but for a sign and the
number it signs (`signsNumber`), which become one number. -/
-- spec: lex.number.sign
inductive Projects (text : String) : List Token → List RustToken → Nat → Prop
  | nil : Projects text [] [] 0
  | one (token : Token) (rest : Projects text tokens projected merges) :
      Projects text (token :: tokens) (token.toRust :: projected) merges
  | merged (signs : signsNumber text sign number = true)
      (rest : Projects text tokens projected merges) :
      Projects text (sign :: number :: tokens)
        (⟨.number, sign.start, number.stop⟩ :: projected) (merges + 1)

theorem mergeSigns_projects (text : String) (done : List RustToken) (tokens : List Token) :
    ∃ projected merges, mergeSigns text done tokens = done.reverse ++ projected ∧
      Projects text tokens projected merges := by
  induction done, tokens using mergeSigns.induct text with
  | case1 done => exact ⟨[], 0, by simp [mergeSigns], .nil⟩
  | case2 done token => exact ⟨[token.toRust], 0, by simp [mergeSigns], .one token .nil⟩
  | case3 done sign number rest signs inductionHypothesis =>
    obtain ⟨projected, merges, merged, projects⟩ := inductionHypothesis
    refine ⟨_ :: projected, merges + 1, ?_, .merged signs projects⟩
    simp only [mergeSigns, signs, ↓reduceIte, merged]
    simp
  | case4 done sign number rest notSigns inductionHypothesis =>
    obtain ⟨projected, merges, merged, projects⟩ := inductionHypothesis
    refine ⟨_ :: projected, merges, ?_, .one sign projects⟩
    simp only [mergeSigns, notSigns, Bool.false_eq_true, ↓reduceIte, merged]
    simp

/-- Each merge takes two model tokens into one, every other token one
into one, so the model's tokens are the projected ones and the merges. -/
theorem Projects.length {text : String} {tokens : List Token} {projected : List RustToken}
    {merges : Nat} (projects : Projects text tokens projected merges) :
    tokens.length = projected.length + merges := by
  induction projects with
  | nil => rfl
  | one _ _ inductionHypothesis => simp [inductionHypothesis]; omega
  | merged _ _ inductionHypothesis => simp [inductionHypothesis]; omega

/-- The projection merges only a sign with the number it signs: its
tokens are the model's, one for one, but for pairs that `signsNumber`
holds of, each counted, so that the projected tokens' count is the
model's less the merges -- no token is hidden by being merged away. -/
-- spec: lex.number.sign
theorem projectToRust_merges_only_signs (text : String) (pieces : List Piece) :
    ∃ merges, Projects text (tokensOf pieces) (projectToRust text pieces) merges ∧
      (tokensOf pieces).length = (projectToRust text pieces).length + merges := by
  obtain ⟨projected, merges, merged, projects⟩ := mergeSigns_projects text [] (tokensOf pieces)
  have same : projectToRust text pieces = projected := by simpa [projectToRust] using merged
  rw [same]
  exact ⟨merges, projects, projects.length⟩

/-! ## Coverage -/

/-- The bytes a token covers. -/
def Token.bytes (token : Token) : List Nat := List.range' token.start (token.stop - token.start)

/-- The bytes an `ns-syntax` token covers. -/
def RustToken.bytes (token : RustToken) : List Nat :=
  List.range' token.start (token.stop - token.start)

/-- A token ends at or after its start. -/
def Token.ordered (token : Token) : Prop := token.start ≤ token.stop

theorem signsNumber_adjacent {text : String} {sign number : Token}
    (signs : signsNumber text sign number = true) :
    number.start = sign.start + 1 ∧ sign.stop = sign.start + 1 := by
  simp only [signsNumber, isSignBefore, Bool.and_eq_true, beq_iff_eq] at signs
  omega

theorem mergeSigns_covers (text : String) (done : List RustToken) (tokens : List Token)
    (ordered : ∀ token ∈ tokens, token.ordered) :
    (mergeSigns text done tokens).flatMap RustToken.bytes =
      done.reverse.flatMap RustToken.bytes ++ tokens.flatMap Token.bytes := by
  induction done, tokens using mergeSigns.induct text with
  | case1 done => simp [mergeSigns]
  | case2 done token => simp [mergeSigns, Token.toRust, RustToken.bytes, Token.bytes]
  | case3 done sign number rest signs inductionHypothesis =>
    simp only [mergeSigns, signs, ↓reduceIte]
    rw [inductionHypothesis (fun token member => ordered token (by simp [member]))]
    obtain ⟨numberStart, signStop⟩ := signsNumber_adjacent signs
    have numberOrdered : number.start ≤ number.stop := ordered number (by simp)
    have merged : List.range' sign.start (number.stop - sign.start) =
        List.range' sign.start (sign.stop - sign.start) ++
          List.range' number.start (number.stop - number.start) := by
      rw [numberStart, signStop, Nat.add_sub_cancel_left, List.range'_append_1]
      congr 1
      omega
    simp [RustToken.bytes, Token.bytes, merged]
  | case4 done sign number rest notSigns inductionHypothesis =>
    simp only [mergeSigns, notSigns, Bool.false_eq_true, ↓reduceIte]
    rw [inductionHypothesis (fun token member => ordered token (List.mem_cons_of_mem _ member))]
    simp [Token.toRust, RustToken.bytes, Token.bytes]

/-- The projection hides no token: the projected tokens cover, in order,
exactly the bytes the model's tokens cover, each merged sign and number
covering the bytes of both. So the comparison of the projected tokens
with `ns-syntax`'s sees every token the model reads. -/
-- spec: lex.number.sign
theorem projectToRust_covers (text : String) (pieces : List Piece)
    (ordered : ∀ token ∈ tokensOf pieces, token.ordered) :
    (projectToRust text pieces).flatMap RustToken.bytes = (tokensOf pieces).flatMap Token.bytes := by
  unfold projectToRust
  simpa using mergeSigns_covers text [] (tokensOf pieces) ordered

/-! ## The pieces before a refusal -/

/-- What `lex` reads of a text: its pieces, and the refusal that ends
them if one does. Unlike `lex`'s answer, it keeps the pieces read before
a refusal. -/
structure Reading where
  pieces : List Piece
  refused : Option Refusal

/-- `lex`'s answer from a reading: its pieces, or its refusal, which
drops them. -/
def Reading.result : Reading → Except Refusal (List Piece)
  | ⟨pieces, none⟩ => .ok pieces
  | ⟨_, some refused⟩ => .error refused

-- The hypothesis `chosen` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- `lexFrom`, the pieces read before a refusal kept. -/
def readFrom (dialect : Dialect) (previous : Option Piece) (previousFirst : Option Char)
    (rest : List Char) (position : Nat) (read : List Piece) : Reading :=
  match rest with
  | [] => ⟨(.token ⟨.endOfInput, position, position, joins previous⟩ :: read).reverse, none⟩
  | first :: others =>
    match chosen :
        longest (candidatesAt dialect previous previousFirst (first :: others) position) with
    | some found =>
      readFrom dialect (some found.piece) (some first) found.after found.stop (found.piece :: read)
    | none => ⟨read.reverse, some (refusalAt dialect (first :: others) position)⟩
termination_by bytesOf rest
decreasing_by exact (candidatesAt_advance found (longest_mem chosen)).fewer_bytes

/-- `lex`, the pieces read before a refusal kept: a text past `u32`
offsets is refused before any piece is read. -/
-- spec: lex.source
def lexReading (dialect : Dialect) (text : String) : Reading :=
  if maximumSourceBytes < text.utf8ByteSize then ⟨[], some ⟨.source, 0⟩⟩
  else readFrom dialect none none text.toList 0 []

theorem readFrom_result (previous : Option Piece) (previousFirst : Option Char) (rest : List Char)
    (position : Nat) (read : List Piece) :
    (readFrom dialect previous previousFirst rest position read).result =
      lexFrom dialect previous previousFirst rest position read := by
  induction previous, previousFirst, rest, position, read using lexFrom.induct dialect with
  | case1 previous previousFirst position read =>
    simp [readFrom, lexFrom, Reading.result]
  | case2 previous previousFirst position read first others found chosen inductionHypothesis =>
    rw [lexFrom_found chosen, ← inductionHypothesis, readFrom.eq_2]
    split <;> simp_all
  | case3 previous previousFirst position read first others none =>
    rw [lexFrom_refused none, readFrom.eq_2]
    split
    · simp_all
    · rfl

/-- The reading answers what `lex` answers: its refusal where `lex`
refuses, its pieces where `lex` accepts. -/
-- spec: lex.source
-- spec: lex.longest-token
theorem lexReading_result (dialect : Dialect) (text : String) :
    (lexReading dialect text).result = lex dialect text := by
  unfold lexReading lex
  split
  · rfl
  · exact readFrom_result none none text.toList 0 []

/-- Every token a candidate is ends where the candidate stops. -/
theorem Candidate.token_stop {text : String} {previous : Option Piece} {position stop : Nat}
    {piece : Piece} (candidate : Candidate dialect text previous position piece stop)
    {token : Token}
    (same : piece = .token token) : token.stop = stop := by
  cases candidate <;> cases same <;> rfl

theorem readFrom_ordered {text : String} (previous : Option Piece) (previousFirst : Option Char)
    (rest : List Char) (position : Nat) (read : List Piece)
    (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    (readOrdered : ∀ token ∈ tokensOf read, token.ordered) :
    ∀ token ∈ tokensOf (readFrom dialect previous previousFirst rest position read).pieces,
      token.ordered := by
  induction previous, previousFirst, rest, position, read using lexFrom.induct dialect with
  | case1 previous previousFirst position read =>
    intro token member
    rw [readFrom.eq_1, mem_tokensOf_reverse, mem_tokensOf_cons] at member
    rcases member with same | member
    · cases same
      exact Nat.le_refl _
    · exact readOrdered token member
  | case2 previous previousFirst position read first others found chosen inductionHypothesis =>
    have candidate := candidatesAt_sound located firstOfPrevious (longest_mem chosen)
    have advances := candidatesAt_advance found (longest_mem chosen)
    have next := restAt_advances located advances
    have firstOfFound : ∀ token, some found.piece = some (.token token) →
        characterAt text token.start = some first := by
      intro token same
      simp only [Option.some.injEq] at same
      rw [candidate.token_start same, characterAt_of located]
      rfl
    have foundOrdered : ∀ token ∈ tokensOf (found.piece :: read), token.ordered := by
      intro token member
      rcases mem_tokensOf_cons.mp member with same | member
      · have starts := candidate.token_start same
        have stops := candidate.token_stop same
        have := advances.2
        simp only [Token.ordered]
        omega
      · exact readOrdered token member
    have reads := inductionHypothesis next firstOfFound foundOrdered
    rw [readFrom.eq_2]
    split
    · rename_i found' chosen'
      rw [chosen] at chosen'
      cases chosen'
      exact reads
    · rename_i none
      rw [chosen] at none
      cases none
  | case3 previous previousFirst position read first others none =>
    rw [readFrom.eq_2]
    split
    · rename_i found chosen
      rw [none] at chosen
      cases chosen
    · intro token member
      exact readOrdered token (mem_tokensOf_reverse.mp member)

/-- Every token a reading has ends at or after its start, so that the
coverage theorem holds of every reading the run compares. -/
theorem lexReading_ordered (dialect : Dialect) (text : String) :
    ∀ token ∈ tokensOf (lexReading dialect text).pieces, token.ordered := by
  unfold lexReading
  split
  · intro token member
    simp [tokensOf] at member
  · exact readFrom_ordered (text := text) none none text.toList 0 [] (by simp [restAt, suffixAt])
      (fun _ same => by cases same) (by simp [tokensOf])

/-- The projection of every reading hides no token
(`projectToRust_covers`, `lexReading_ordered`). -/
-- spec: lex.number.sign
theorem lexReading_projection_covers (dialect : Dialect) (text : String) :
    (projectToRust text (lexReading dialect text).pieces).flatMap RustToken.bytes =
      (tokensOf (lexReading dialect text).pieces).flatMap Token.bytes :=
  projectToRust_covers text _ (lexReading_ordered dialect text)

/-! ## What a reading keeps

`lexReading_result` says that a reading refuses where `lex` refuses and
accepts with `lex`'s pieces, but `Reading.result` drops the pieces of a
refused reading, which the differential run compares with `ns-syntax`'s
tokens and comments before its refusal. The theorems below tie those
pieces to the book too: they are lexemes read one after another from
the text's start, each after the one before it, and the refusal holds
where the last of them stops. -/

/-- `pieces` are lexemes read one after another from `position`, the
first after `previous` and each later one after the piece before it, so
that each has the joined bit and the reading its rules give it after
that piece; the last stops at `stop`, and `last` is the piece before
`stop`: the last of them, or `previous` where there is none. -/
-- spec: lex.longest-token
inductive LexemeChain (dialect : Dialect)
    (text : String) : Nat → Option Piece → List Piece → Nat → Option Piece → Prop
  | nil : LexemeChain dialect text position previous [] position previous
  | cons (lexeme : Lexeme dialect text previous position piece next)
      (rest : LexemeChain dialect text next (some piece) pieces stop last) :
      LexemeChain dialect text position previous (piece :: pieces) stop last

/-- A chain of lexemes and a refusal where it stops are the reading
`SegmentsFrom` states for that refusal: `readThenRefused` for each
lexeme, then `refuse`. -/
theorem LexemeChain.segments {text : String} {position stop : Nat}
    {previous last : Option Piece} {pieces : List Piece} {refused : Refusal}
    (chain : LexemeChain dialect text position previous pieces stop last)
    (refusal : LexicalRefusal dialect text last stop refused) :
    SegmentsFrom dialect text position previous (.error refused) := by
  induction chain with
  | nil => exact SegmentsFrom.refuse refusal
  | cons lexeme _ inductionHypothesis =>
    exact SegmentsFrom.readThenRefused lexeme (inductionHypothesis refusal)

/-- A refusal stands at the byte where the refused text begins or past
it: at a `#'` whose string is unclosed, which `lex.symbol` refuses as
that string is, at its quote, one byte on, and in NewspeakNext at the
first problem of a string (`NextStringFails`, `MultiLineRefused`), its
opening quote or the line break, the `\`, the misplaced `"""` or the
line that refuses it. -/
theorem LexicalRefusal.stop_le_position {text : String} {previous : Option Piece} {stop : Nat}
    {refused : Refusal} (refusal : LexicalRefusal dialect text previous stop refused) :
    stop ≤ refused.position := by
  cases refusal with
  | nextSingleQuotedString _ _ fails | nextDoubleQuotedString _ _ fails =>
    exact fails.after_opening (by omega)
  | nextSymbolSingleQuoted _ _ _ fails | nextSymbolDoubleQuoted _ _ _ fails =>
    have := fails.after_opening (by omega)
    omega
  | multiLineString _ _ refusal | rawString _ _ refusal => exact refusal.after_opening
  | _ => simp

/-- A refused `readFrom` keeps, after what it had read, lexemes read one
after another from `position`, and the refusal holds where the last of
them stops. -/
theorem readFrom_refused {text : String} (previous : Option Piece) (previousFirst : Option Char)
    (rest : List Char) (position : Nat) (read : List Piece)
    (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst) (refused : Refusal)
    (refusedHere :
      (readFrom dialect previous previousFirst rest position read).refused = some refused) :
    ∃ pieces stop last, (readFrom dialect previous previousFirst rest position read).pieces =
        read.reverse ++ pieces ∧
      LexemeChain dialect text position previous pieces stop last ∧
          LexicalRefusal dialect text last stop refused := by
  induction previous, previousFirst, rest, position, read using lexFrom.induct dialect with
  | case1 previous previousFirst position read =>
    simp [readFrom] at refusedHere
  | case2 previous previousFirst position read first others found chosen inductionHypothesis =>
    have lexeme := longest_lexeme located firstOfPrevious chosen
    have advances := candidatesAt_advance found (longest_mem chosen)
    have next := restAt_advances located advances
    have firstOfFound : ∀ token, some found.piece = some (.token token) →
        characterAt text token.start = some first := by
      intro token same
      simp only [Option.some.injEq] at same
      have starts := (candidatesAt_sound located firstOfPrevious (longest_mem chosen)).token_start
        same
      rw [starts, characterAt_of located]
      rfl
    have step : readFrom dialect previous previousFirst (first :: others) position read =
        readFrom dialect (some found.piece) (some first) found.after found.stop
        (found.piece :: read) := by
      rw [readFrom.eq_2]
      split <;> simp_all
    rw [step] at refusedHere ⊢
    obtain ⟨pieces, stop, last, kept, chain, refusal⟩ :=
      inductionHypothesis next firstOfFound refusedHere
    exact ⟨found.piece :: pieces, stop, last, by simp [kept], LexemeChain.cons lexeme chain,
      refusal⟩
  | case3 previous previousFirst position read first others none =>
    have step : readFrom dialect previous previousFirst (first :: others) position read =
        ⟨read.reverse, some (refusalAt dialect (first :: others) position)⟩ := by
      rw [readFrom.eq_2]
      split <;> simp_all
    rw [step] at refusedHere ⊢
    simp only [Option.some.injEq] at refusedHere
    subst refusedHere
    exact ⟨[], position, previous, by simp, LexemeChain.nil,
      refusalAt_sound located (no_candidate located firstOfPrevious none)⟩

/-- What the differential run compares of a refused text is the book's
reading of it: a text past `u32` offsets is refused at its start with
no piece kept; any other is read, from its start, into lexemes one
after another -- each after the piece before it, so with its joined
bit -- up to the byte where the refusal holds (`LexicalRefusal`), which
`LexicalRefusal.stop_le_position` places at the refusal's byte or
before it; and the chain with the refusal is the text's segmentation
(`Segments`). -/
-- spec: lex.longest-token
-- spec: lex.source
theorem lexReading_refused (dialect : Dialect) (text : String) (refused : Refusal)
    (refusedHere : (lexReading dialect text).refused = some refused) :
    (maximumSourceBytes < text.utf8ByteSize ∧ (lexReading dialect text).pieces = [] ∧
        refused = ⟨.source, 0⟩) ∨
      (∃ stop last, LexemeChain dialect text 0 none (lexReading dialect text).pieces stop last ∧
        LexicalRefusal dialect text last stop refused ∧
        Segments dialect text (.error refused)) := by
  unfold lexReading at refusedHere ⊢
  split
  · rename_i long
    simp only [long, ↓reduceIte, Option.some.injEq] at refusedHere
    exact Or.inl ⟨long, rfl, refusedHere.symm⟩
  · rename_i within
    simp only [within, ↓reduceIte] at refusedHere
    obtain ⟨pieces, stop, last, kept, chain, refusal⟩ :=
      readFrom_refused (text := text) none none text.toList 0 [] (by simp [restAt, suffixAt])
        (fun _ same => by cases same) refused refusedHere
    simp only [List.reverse_nil, List.nil_append] at kept
    rw [kept]
    exact Or.inr ⟨stop, last, chain, refusal,
      Segments.read (Nat.le_of_not_lt within) (chain.segments refusal)⟩

/-- What the differential run compares of an accepted text is its
segmentation's pieces. -/
-- spec: lex.longest-token
theorem lexReading_accepted (dialect : Dialect) (text : String)
    (accepted : (lexReading dialect text).refused = none) :
    Segments dialect text (.ok (lexReading dialect text).pieces) := by
  apply lex_sound
  rw [← lexReading_result]
  unfold Reading.result
  split
  · rename_i pieces same
    simp_all
  · rename_i refused same
    simp_all

end FormalModel.Lexical
