import FormalModel.Lexical.Projection
import FormalModel.Lexical.ProductionsProofs

/-!
# The dialect a text is read in

A module's dialect is decided before its first token is read
(`r[lex.next.dialect]`): a text whose first token after whitespace and
comments is the identifier `NewspeakNext` is read as NewspeakNext, every
other text as Newspeak3, as `ns_syntax::lexer::dialect_of` decides it.
`dialectOfText` reads in Newspeak3, as `dialect_of` does, the whitespace
and comments at the text's start and its first token, and no piece past
it (`firstTokenFrom`): a text refused before its first token, or longer
than a source may be, is Newspeak3. It decides what the first token of
`lexReading`'s pieces decides (`dialectOfText_eq`).

The decision is the same in either dialect (`LeadsWith.inDialect`):
where Newspeak3 reads whitespace and comments and then an identifier,
every dialect reads the same pieces there, since a piece that begins
with whitespace, `(`, `/`, a letter or `_` has the same candidates in
every dialect (`Candidate.inDialect`). A rule that differs by dialect
changes that proof only in its own constructor's case, where its first
character is another. `dialectOfFirstToken_of_segments` concludes that
a text read in the dialect it decides keeps the first token that
decided it, which `Grammar/Composition.lean`'s `dialectOfText_agrees`
makes the dialect the module's language id selects.
-/

namespace FormalModel.Lexical

variable {dialect : Dialect}

/-- Whether `token` of `text` is the identifier `NewspeakNext`, which
selects NewspeakNext as a module's first token. -/
-- spec: lex.next.dialect
def selectsNewspeakNext (text : String) (token : Token) : Bool :=
  token.kind == .identifier &&
    String.ofList (charactersBetween text token.start token.stop) == "NewspeakNext"

/-- The dialect a text's first token decides: NewspeakNext where it is
the identifier `NewspeakNext`, Newspeak3 otherwise and where no token
comes first. -/
-- spec: lex.next.dialect
def dialectOfFirstToken (text : String) : Option Token → Dialect
  | some token => if selectsNewspeakNext text token then .newspeakNext else .newspeak3
  | none => .newspeak3

-- The hypothesis `chosen` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- The first token `readFrom` reads from `position` on, `rest` the
characters from there: the pieces before it read and dropped, nothing
read past it, none where a refusal comes first. -/
def firstTokenFrom (dialect : Dialect) (previous : Option Piece) (previousFirst : Option Char)
    (rest : List Char) (position : Nat) : Option Token :=
  match rest with
  | [] => some ⟨.endOfInput, position, position, joins previous⟩
  | first :: others =>
    match chosen :
        longest (candidatesAt dialect previous previousFirst (first :: others) position) with
    | some found =>
      match found.piece with
      | .token token => some token
      | _ => firstTokenFrom dialect (some found.piece) (some first) found.after found.stop
    | none => none
termination_by bytesOf rest
decreasing_by exact (candidatesAt_advance found (longest_mem chosen)).fewer_bytes

/-- The dialect `text` is read in, decided before its first token: its
first token after whitespace and comments read in Newspeak3,
NewspeakNext where it is the identifier `NewspeakNext`, Newspeak3
otherwise -- also where a refusal comes before any token, and for a
text longer than a source may be, which is refused before any piece.
Only the pieces up to that token are read. -/
-- spec: lex.next.dialect
def dialectOfText (text : String) : Dialect :=
  if maximumSourceBytes < text.utf8ByteSize then .newspeak3
  else dialectOfFirstToken text (firstTokenFrom .newspeak3 none none text.toList 0)

/-! ## The decision and the whole reading -/

theorem tokensOf_append (first second : List Piece) :
    tokensOf (first ++ second) = tokensOf first ++ tokensOf second := by
  simp [tokensOf, List.filterMap_append]

/-- `firstTokenFrom` finds the first token of what `readFrom` reads after
`read`, where `read` holds none. -/
theorem readFrom_firstToken (previous : Option Piece) (previousFirst : Option Char)
    (rest : List Char) (position : Nat) (read : List Piece) :
    (tokensOf (readFrom dialect previous previousFirst rest position read).pieces).head? =
      (tokensOf read.reverse).head?.or
        (firstTokenFrom dialect previous previousFirst rest position) := by
  induction previous, previousFirst, rest, position, read using lexFrom.induct dialect with
  | case1 previous previousFirst position read =>
    rw [readFrom.eq_1, firstTokenFrom.eq_1, List.reverse_cons, tokensOf_append]
    cases (tokensOf read.reverse) <;> simp [tokensOf]
  | case2 previous previousFirst position read first others found chosen inductionHypothesis =>
    have reads : readFrom dialect previous previousFirst (first :: others) position read =
        readFrom dialect (some found.piece) (some first) found.after found.stop
          (found.piece :: read) := by
      rw [readFrom.eq_2]
      split <;> simp_all
    have finds : firstTokenFrom dialect previous previousFirst (first :: others) position =
        match found.piece with
        | .token token => some token
        | _ => firstTokenFrom dialect (some found.piece) (some first) found.after found.stop := by
      rw [firstTokenFrom.eq_2]
      split <;> simp_all
    rw [reads, inductionHypothesis, finds, List.reverse_cons, tokensOf_append]
    cases (tokensOf read.reverse) with
    | cons head tail => simp
    | nil =>
      cases found.piece <;> simp [tokensOf]
  | case3 previous previousFirst position read first others nothing =>
    have reads : readFrom dialect previous previousFirst (first :: others) position read =
        ⟨read.reverse, some (refusalAt dialect (first :: others) position)⟩ := by
      rw [readFrom.eq_2]
      split <;> simp_all
    have finds : firstTokenFrom dialect previous previousFirst (first :: others) position =
        none := by
      rw [firstTokenFrom.eq_2]
      split <;> simp_all
    rw [reads, finds]
    simp

/-- The dialect `dialectOfText` decides is the one the first token of
the pieces `lexReading` keeps in Newspeak3 decides. -/
-- spec: lex.next.dialect
theorem dialectOfText_eq (text : String) :
    dialectOfText text =
      dialectOfFirstToken text (tokensOf (lexReading .newspeak3 text).pieces).head? := by
  unfold dialectOfText lexReading
  split
  · rfl
  · rw [readFrom_firstToken]
    rfl

/-- A reading that answers pieces keeps exactly them. -/
theorem Reading.pieces_of_result {reading : Reading} {pieces : List Piece}
    (accepted : reading.result = .ok pieces) : reading.pieces = pieces := by
  obtain ⟨kept, refused⟩ := reading
  cases refused with
  | none =>
    simp only [Reading.result, Except.ok.injEq] at accepted
    exact accepted
  | some refusal => cases accepted

/-- On a text Newspeak3's lexer reads into `pieces`, the dialect is
decided by their first token. -/
-- spec: lex.next.dialect
theorem dialectOfText_of_lex {text : String} {pieces : List Piece}
    (lexed : lex .newspeak3 text = .ok pieces) :
    dialectOfText text = dialectOfFirstToken text (tokensOf pieces).head? := by
  have kept : (lexReading .newspeak3 text).pieces = pieces :=
    Reading.pieces_of_result (by rw [lexReading_result, lexed])
  rw [dialectOfText_eq, kept]

/-! ## The pieces before the first token, in every dialect -/

/-- Whether a piece is whitespace or a comment. -/
def Piece.isTrivia : Piece → Bool
  | .token _ => false
  | _ => true

theorem tokensOf_cons_trivia {piece : Piece} {pieces : List Piece}
    (trivial : piece.isTrivia = true) : tokensOf (piece :: pieces) = tokensOf pieces := by
  cases piece <;> simp_all [Piece.isTrivia, tokensOf]

theorem tokensOf_cons_token {token : Token} {pieces : List Piece} :
    (tokensOf (.token token :: pieces)).head? = some token := by
  simp [tokensOf]

/-- Every piece is whitespace or a comment, or a token. -/
theorem Piece.trivia_or_token (piece : Piece) :
    piece.isTrivia = true ∨ ∃ token, piece = .token token := by
  cases piece <;> simp [Piece.isTrivia]

-- The lexeme names the piece the conclusion is about.
set_option linter.unusedVariables false in
/-- A lexeme is whitespace or a comment, or a token. -/
theorem Lexeme.piece_trivia_or_token {text : String} {previous : Option Piece}
    {start stop : Nat} {piece : Piece} (lexeme : Lexeme dialect text previous start piece stop) :
    piece.isTrivia = true ∨ ∃ token, piece = .token token :=
  piece.trivia_or_token

/-- A character that begins `offset` bytes into `characters`, before
`bytes` bytes, is among the first `bytes` bytes' characters. -/
theorem mem_takeBytes {character : Char} {after : List Char} :
    ∀ (characters : List Char) (offset bytes : Nat),
      suffixAt characters offset = some (character :: after) → offset < bytes →
      character ∈ takeBytes characters bytes
  | [], offset, _, found, _ => by cases offset <;> simp [suffixAt] at found
  | head :: tail, 0, bytes, found, before => by
    simp only [suffixAt, Option.some.injEq, List.cons.injEq] at found
    obtain ⟨rfl, rfl⟩ := found
    simp [takeBytes, show bytes ≠ 0 by omega]
  | head :: tail, offset + 1, bytes, found, before => by
    simp only [suffixAt] at found
    split at found
    · cases found
    · rename_i inside
      have later := mem_takeBytes tail (offset + 1 - head.utf8Size) (bytes - head.utf8Size)
        found (by omega)
      simp [takeBytes, show bytes ≠ 0 by omega, later]

/-- A character that begins between `start` and `stop` is among the
characters between them. -/
theorem mem_charactersBetween {text : String} {start position stop : Nat} {character : Char}
    {rest : List Char} (located : restAt text start = some rest)
    (found : characterAt text position = some character) (after : start ≤ position)
    (before : position < stop) : character ∈ charactersBetween text start stop := by
  obtain ⟨later, atPosition⟩ := restAt_of_characterAt found
  have shifted : suffixAt rest (position - start) = some (character :: later) := by
    unfold restAt at located atPosition
    rw [← suffixAt_add located, Nat.add_sub_cancel' after]
    exact atPosition
  unfold charactersBetween
  rw [located]
  exact mem_takeBytes rest (position - start) (stop - start) shifted (by omega)

/-- A span whose characters are those of `NewspeakNext` begins no raw
string: they hold no `r`. -/
theorem not_raw_of_spelled {text : String} {start stop : Nat}
    (spelled : charactersBetween text start stop = "NewspeakNext".toList) :
    rawPrefixAt text start = false := by
  rw [Bool.eq_false_iff]
  intro raw
  have atR := (rawPrefixAt_characters raw).1
  obtain ⟨rest, located⟩ := restAt_of_characterAt atR
  have before : start < stop := by
    apply Nat.lt_of_not_le
    intro notBefore
    have empty : charactersBetween text start stop = [] := by
      unfold charactersBetween
      rw [show stop - start = 0 by omega]
      split
      · rename_i rest _
        cases rest <;> simp [takeBytes]
      · rfl
    rw [empty] at spelled
    simp at spelled
  have member := mem_charactersBetween located atR (Nat.le_refl _) before
  rw [spelled] at member
  simp at member

/-- A lexeme that is whitespace or a comment begins no raw string. -/
theorem Lexeme.not_raw_of_trivia {text : String} {previous : Option Piece}
    {start stop : Nat} {piece : Piece}
    (lexeme : Lexeme dialect text previous start piece stop) (trivial : piece.isTrivia = true) :
    rawPrefixAt text start = false := by
  rw [Bool.eq_false_iff]
  intro raw
  have atR := (rawPrefixAt_characters raw).1
  cases lexeme with
  | longest candidate _ =>
    cases rawHere : rawPrefixStands dialect text start with
    | true =>
      obtain ⟨rfl, _⟩ := candidate.at_raw rawHere
      simp [Piece.isTrivia] at trivial
    | false =>
      obtain ⟨character, first, starts⟩ := candidate.first_character rawHere
      cases same_character first atR
      cases piece with
      | token => simp [Piece.isTrivia] at trivial
      | whitespace => simp [pieceStart, isWhitespace] at starts
      | comment => simp [pieceStart] at starts

/-- The reading from `position` begins with whitespace and comments,
each a lexeme, and then `token`, a lexeme too. -/
inductive LeadsWith (dialect : Dialect) (text : String) : Nat → Option Piece → Token → Prop
  | trivia (lexeme : Lexeme dialect text previous position piece next)
      (trivial : piece.isTrivia = true) (rest : LeadsWith dialect text next (some piece) token) :
      LeadsWith dialect text position previous token
  | token (lexeme : Lexeme dialect text previous position (.token token) next) :
      LeadsWith dialect text position previous token

/-- The characters the pieces before a module's first token and an
identifier begin with: whitespace, the `(` and `/` of a comment, and a
letter or `_`. -/
def beginsTriviaOrWord (character : Char) : Bool :=
  isWhitespace character || character == '(' || character == '/' || isIdentifierStart character

/-- A candidate token covers the span it stands at. -/
theorem Candidate.token_span {text : String} {previous : Option Piece} {start stop : Nat}
    {token : Token} (candidate : Candidate dialect text previous start (.token token) stop) :
    token.start = start ∧ token.stop = stop := by
  cases candidate <;> simp

/-- At a position whose character begins whitespace, a comment or a
word, every dialect has the same candidates. -/
theorem Candidate.inDialect {other : Dialect} {text : String} {previous : Option Piece}
    {start stop : Nat} {piece : Piece} {character : Char}
    (first : characterAt text start = some character)
    (begins : beginsTriviaOrWord character = true) (notRaw : rawPrefixAt text start = false)
    (candidate : Candidate dialect text previous start piece stop) :
    Candidate other text previous start piece stop := by
  cases candidate with
  | whitespace run => exact .whitespace run
  | blockComment comment => exact .blockComment comment
  | lineComment comment => exact .lineComment comment
  | identifier _ name => exact .identifier (by simp [rawPrefixStands, notRaw]) name
  | keyword keyword => exact .keyword keyword
  | setterKeyword keyword => exact .setterKeyword keyword
  | binarySelector selector selectorFirst notPunctuation =>
    -- A selector may begin with the `/` a comment begins with, but never
    -- with `||` there, where alone the dialects' selectors differ.
    have noBars : standsAt text start ['|', '|'] = false := by
      rw [Bool.eq_false_iff]
      intro stands
      cases same_character first (standsAt_head stands)
      simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart, isLetter] at begins
    cases selector with
    | intro atFirst selectorBegins noComment _ rest =>
      exact .binarySelector (.intro atFirst selectorBegins noComment (by simp [noBars]) rest)
        selectorFirst (by simpa [selectorIsPunctuation, noBars] using notPunctuation)
  | punctuation listed stands notGivingWay =>
    refine .punctuation listed stands notGivingWay ?_
    punctuation_cases listed <;>
      (try simp only [String.reduceToList, Char.isValue] at stands) <;>
      have atFirst := same_character first (standsAt_head stands) <;>
      first
        | (simp [isPunctuationOf]; done)
        | (exfalso; subst atFirst; simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart,
            isLetter] at begins)
  | decimalNumber number _ | radixNumber number _ _ | prefixedNumber _ number _ =>
    exfalso
    obtain ⟨_, atFirst, digit⟩ := number.first
    cases same_character first atFirst
    simp only [beginsTriviaOrWord] at begins
    character_classes
  | singleQuotedString _ quote _ | nextSingleQuotedString _ quote _ =>
    exfalso
    cases same_character first quote
    simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart, isLetter] at begins
  | nextDoubleQuotedString _ quote _ _ =>
    exfalso
    cases same_character first quote
    simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart, isLetter] at begins
  | multiLineString _ string =>
    exfalso
    cases same_character first (standsAt_head string.opens)
    simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart, isLetter] at begins
  | doubleQuotedString _ string =>
    exfalso
    cases string with
    | oneCharacter quote _ _ | general quote _ _ =>
      cases same_character first quote
      simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart, isLetter] at begins
  | symbol hash _ =>
    exfalso
    cases same_character first hash
    simp [beginsTriviaOrWord, isWhitespace, isIdentifierStart, isLetter] at begins
  | rawString _ string => simp [string.prefix_at] at notRaw
  | rawMultiLineString _ string => simp [string.prefix_at] at notRaw

/-- At a position whose character begins whitespace, a comment or a
word, every dialect reads the same lexeme. -/
theorem Lexeme.inDialect {other : Dialect} {text : String} {previous : Option Piece}
    {start stop : Nat} {piece : Piece} {character : Char}
    (first : characterAt text start = some character)
    (begins : beginsTriviaOrWord character = true) (notRaw : rawPrefixAt text start = false)
    (lexeme : Lexeme dialect text previous start piece stop) :
    Lexeme other text previous start piece stop := by
  cases lexeme with
  | longest candidate noLonger =>
    exact .longest (candidate.inDialect first begins notRaw) fun piece otherStop otherCandidate =>
      noLonger piece otherStop (otherCandidate.inDialect first begins notRaw)

/-- A lexeme that is whitespace, a comment or an identifier begins with
a character `beginsTriviaOrWord` holds of. -/
theorem Lexeme.begins_of_trivia_or_identifier {text : String} {previous : Option Piece}
    {start stop : Nat} {piece : Piece}
    (lexeme : Lexeme dialect text previous start piece stop)
    (kind : piece.isTrivia = true ∨
      ∃ token, piece = .token token ∧ token.kind = .identifier) :
    ∃ character, characterAt text start = some character ∧
      beginsTriviaOrWord character = true := by
  cases lexeme with
  | longest candidate _ =>
    cases raw : rawPrefixStands dialect text start with
    | true =>
      obtain ⟨rfl, _⟩ := candidate.at_raw raw
      rcases kind with trivial | ⟨token, equation, identifier⟩
      · simp [Piece.isTrivia] at trivial
      · cases equation
        simp at identifier
    | false =>
    obtain ⟨character, first, starts⟩ := candidate.first_character raw
    refine ⟨character, first, ?_⟩
    rcases kind with trivial | ⟨token, rfl, identifier⟩
    · cases piece with
      | token => simp [Piece.isTrivia] at trivial
      | whitespace => simp_all [pieceStart, beginsTriviaOrWord]
      | comment =>
        simp only [pieceStart] at starts
        simp only [beginsTriviaOrWord]
        revert starts
        cases character == '(' <;> cases character == '/' <;> simp
    · simp_all [pieceStart, tokenStart, beginsTriviaOrWord]

/-- Where a reading begins with whitespace and comments and then an
identifier that begins no raw string, every dialect's reading begins
with them. -/
-- spec: lex.next.dialect
theorem LeadsWith.inDialect {other : Dialect} {text : String} {position : Nat}
    {previous : Option Piece} {token : Token}
    (leads : LeadsWith dialect text position previous token)
    (identifier : token.kind = .identifier) (notRaw : rawPrefixAt text token.start = false) :
    LeadsWith other text position previous token := by
  induction leads with
  | trivia lexeme trivial _ inductionHypothesis =>
    obtain ⟨_, first, begins⟩ := lexeme.begins_of_trivia_or_identifier (.inl trivial)
    exact .trivia (lexeme.inDialect first begins (lexeme.not_raw_of_trivia trivial)) trivial
      (inductionHypothesis identifier notRaw)
  | @token _ position token _ lexeme =>
    obtain ⟨_, first, begins⟩ :=
      lexeme.begins_of_trivia_or_identifier (.inr ⟨_, rfl, identifier⟩)
    have start : token.start = position := by
      cases lexeme with
      | longest candidate _ => exact candidate.token_span.1
    rw [start] at notRaw
    exact .token (lexeme.inDialect first begins notRaw)

/-- A reading that leads with `token` keeps it as its first token. -/
theorem LeadsWith.head {text : String} {position : Nat} {previous : Option Piece}
    {token : Token} {pieces : List Piece}
    (leads : LeadsWith dialect text position previous token)
    (segments : SegmentsFrom dialect text position previous (.ok pieces)) :
    (tokensOf pieces).head? = some token := by
  induction leads generalizing pieces with
  | trivia lexeme trivial _ inductionHypothesis =>
    cases segments with
    | finish ends => exact (Lexeme.not_at_end ends lexeme).elim
    | read otherLexeme rest =>
      obtain ⟨samePiece, sameNext⟩ := lexeme.deterministic otherLexeme
      subst samePiece
      subst sameNext
      rw [tokensOf_cons_trivia trivial]
      exact inductionHypothesis rest
  | token lexeme =>
    cases segments with
    | finish ends => exact (Lexeme.not_at_end ends lexeme).elim
    | read otherLexeme _ =>
      obtain ⟨samePiece, _⟩ := lexeme.deterministic otherLexeme
      subst samePiece
      exact tokensOf_cons_token

/-- A chain of lexemes whose first token is `token` leads with it. -/
theorem LeadsWith.of_chain {text : String} {position stop : Nat}
    {previous last : Option Piece} {pieces : List Piece} {token : Token}
    (chain : LexemeChain dialect text position previous pieces stop last)
    (first : (tokensOf pieces).head? = some token) :
    LeadsWith dialect text position previous token := by
  induction chain with
  | nil => simp [tokensOf] at first
  | cons lexeme _ inductionHypothesis =>
    rcases lexeme.piece_trivia_or_token with trivial | ⟨found, rfl⟩
    · rw [tokensOf_cons_trivia trivial] at first
      exact .trivia lexeme trivial (inductionHypothesis first)
    · rw [tokensOf_cons_token, Option.some.injEq] at first
      subst first
      exact .token lexeme

/-- An accepted reading leads with its first token, unless that token
is the end of input, which covers no character. -/
theorem SegmentsFrom.leadsWith {text : String} {position : Nat} {previous : Option Piece}
    {pieces : List Piece} {token : Token}
    (segments : SegmentsFrom dialect text position previous (.ok pieces))
    (first : (tokensOf pieces).head? = some token) :
    LeadsWith dialect text position previous token ∨ token.start = token.stop := by
  generalize accepted : (Except.ok pieces : Except Refusal (List Piece)) = result at segments
  induction segments generalizing pieces with
  | finish =>
    cases accepted
    simp only [tokensOf, List.filterMap_cons, List.filterMap_nil, List.head?_cons,
      Option.some.injEq] at first
    subst first
    exact .inr rfl
  | read lexeme _ inductionHypothesis =>
    cases accepted
    rcases lexeme.piece_trivia_or_token with trivial | ⟨found, rfl⟩
    · rw [tokensOf_cons_trivia trivial] at first
      rcases inductionHypothesis first rfl with leads | empty
      · exact .inl (.trivia lexeme trivial leads)
      · exact .inr empty
    · rw [tokensOf_cons_token, Option.some.injEq] at first
      subst first
      exact .inl (.token lexeme)
  | readThenRefused => cases accepted
  | refuse => cases accepted

/-- The token a reading leads with is a lexeme's. -/
theorem LeadsWith.lexeme {text : String} {position : Nat} {previous : Option Piece}
    {token : Token} (leads : LeadsWith dialect text position previous token) :
    ∃ before start stop, Lexeme dialect text before start (.token token) stop := by
  induction leads with
  | trivia _ _ _ inductionHypothesis => exact inductionHypothesis
  | token lexeme => exact ⟨_, _, _, lexeme⟩

/-- The pieces `lexReading` keeps lead with their first token where it
is not the end of input. -/
theorem lexReading_leadsWith {text : String} {token : Token}
    (first : (tokensOf (lexReading dialect text).pieces).head? = some token)
    (notEnd : token.start ≠ token.stop) : LeadsWith dialect text 0 none token := by
  cases refused : (lexReading dialect text).refused with
  | none =>
    cases lexReading_accepted dialect text refused with
    | read _ segments =>
      rcases segments.leadsWith first with leads | empty
      · exact leads
      · exact (notEnd empty).elim
  | some refusal =>
    rcases lexReading_refused dialect text refusal refused with
      ⟨_, empty, _⟩ | ⟨_, _, chain, _⟩
    · rw [empty] at first
      simp [tokensOf] at first
    · exact LeadsWith.of_chain chain first

/-- The token that selects NewspeakNext covers characters. -/
theorem selectsNewspeakNext_covers {text : String} {token : Token}
    (selects : selectsNewspeakNext text token = true) : token.start ≠ token.stop := by
  intro empty
  have noCharacters : charactersBetween text token.start token.stop = [] := by
    unfold charactersBetween
    rw [empty, Nat.sub_self]
    split
    · rename_i rest _
      cases rest <;> simp [takeBytes]
    · rfl
  simp [selectsNewspeakNext, noCharacters] at selects

/-- A text read in the dialect it decides keeps the first token that
decided it: the first token of its pieces decides the same dialect. In
Newspeak3 the pieces are the ones the decision read; in NewspeakNext
the whitespace, the comments and the identifier before them are read
alike (`LeadsWith.inDialect`). -/
-- spec: lex.next.dialect
theorem dialectOfFirstToken_of_segments {text : String} {pieces : List Piece}
    (segments : Segments (dialectOfText text) text (.ok pieces)) :
    dialectOfFirstToken text (tokensOf pieces).head? = dialectOfText text := by
  have decision := dialectOfText_eq text
  cases decided : dialectOfText text with
  | newspeak3 =>
    rw [decided] at segments decision
    rw [dialectOfText_of_lex (lex_complete segments)] at decided
    exact decided
  | newspeakNext =>
    rw [decided] at segments decision
    cases first : (tokensOf (lexReading .newspeak3 text).pieces).head? with
    | none => simp [first, dialectOfFirstToken] at decision
    | some token =>
      rw [first] at decision
      have selects : selectsNewspeakNext text token = true := by
        simp only [dialectOfFirstToken] at decision
        split at decision
        · assumption
        · cases decision
      have identifier : token.kind = .identifier := by
        simp only [selectsNewspeakNext, Bool.and_eq_true, beq_iff_eq] at selects
        exact selects.1
      have notRaw : rawPrefixAt text token.start = false := by
        simp only [selectsNewspeakNext, Bool.and_eq_true, beq_iff_eq] at selects
        exact not_raw_of_spelled (by rw [← selects.2, String.toList_ofList])
      have leads := (lexReading_leadsWith first (selectsNewspeakNext_covers selects)).inDialect
        (other := .newspeakNext) identifier notRaw
      cases segments with
      | read _ segmentsFrom =>
        rw [leads.head segmentsFrom]
        simp [dialectOfFirstToken, selects]

/-! ## The token spelled `NewspeakNext` -/

/-- A lexeme spelled `NewspeakNext` is an identifier: no other token is
spelled with letters alone. -/
-- spec: lex.next.dialect
theorem Lexeme.identifier_of_spelling {text : String} {previous : Option Piece}
    {start stop : Nat} {token : Token}
    (lexeme : Lexeme dialect text previous start (.token token) stop)
    (spelled : String.ofList (charactersBetween text token.start token.stop) = "NewspeakNext") :
    token.kind = .identifier := by
  cases lexeme with
  | longest candidate _ =>
    have characters : charactersBetween text start stop = "NewspeakNext".toList := by
      obtain ⟨sameStart, sameStop⟩ := candidate.token_span
      rw [← sameStart, ← sameStop, ← spelled, String.toList_ofList]
    have letters : ∀ character ∈ "NewspeakNext".toList, isLetter character = true := by
      decide
    have noColon : ':' ∉ "NewspeakNext".toList := by decide
    have notRaw : rawPrefixStands dialect text start = false := by
      simp [rawPrefixStands, not_raw_of_spelled characters]
    obtain ⟨character, first, starts⟩ := candidate.first_character notRaw
    obtain ⟨rest, located⟩ := restAt_of_characterAt first
    have letter : isLetter character = true :=
      letters character (characters ▸
        mem_charactersBetween located first (Nat.le_refl start) candidate.longer)
    cases candidate with
    | identifier _ name =>
      simp only [wordKind, characters, String.ofList_toList]
      decide
    | keyword keyword =>
      cases keyword with
      | intro name colon _ =>
        have longer := name.longer
        exact (noColon (characters ▸
          mem_charactersBetween located colon (by omega) (by omega))).elim
    | setterKeyword keyword =>
      cases keyword with
      | intro name colons _ =>
        have longer := name.longer
        exact (noColon (characters ▸ mem_charactersBetween located
          (standsAt_head colons) (by omega) (by omega))).elim
    | punctuation listed =>
      exfalso
      punctuation_cases listed <;> character_classes
    | _ => exfalso; character_classes

end FormalModel.Lexical
