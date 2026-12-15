import FormalModel.Lexical.Projection

/-!
# The dialect a text is read in

A module's dialect is decided before its first token is read
(`r[lex.next.dialect]`): a text whose first token after whitespace and
comments is the identifier `NewspeakNext` is read as NewspeakNext, every
other text as Newspeak3, as `ns_syntax::lexer::dialect_of` decides it.
`dialectOfText` reads that first token in Newspeak3, as `dialect_of`
does, from the pieces `lexReading` keeps, so that a text refused after
its first token is decided by it and one refused before it, or longer
than a source may be, is Newspeak3.

Both dialects read every text alike so far (`lex_same_in_every_dialect`),
which `Grammar/Composition.lean`'s `dialectOfText_agrees` rests on: the
lexer's decision is the dialect the module's language id selects.
-/

namespace FormalModel.Lexical

/-- Whether `token` of `text` is the identifier `NewspeakNext`, which
selects NewspeakNext as a module's first token. -/
-- spec: lex.next.dialect
def selectsNewspeakNext (text : String) (token : Token) : Bool :=
  token.kind == .identifier &&
    String.ofList (charactersBetween text token.start token.stop) == "NewspeakNext"

/-- The dialect `text` is read in, decided before its first token: its
first token after whitespace and comments read in Newspeak3, NewspeakNext
where it is the identifier `NewspeakNext`, Newspeak3 otherwise -- also
where no token comes before a refusal, and for a text longer than a
source may be, which `lexReading` refuses before any piece. -/
-- spec: lex.next.dialect
def dialectOfText (text : String) : Dialect :=
  match (tokensOf (lexReading .newspeak3 text).pieces).head? with
  | some token => if selectsNewspeakNext text token then .newspeakNext else .newspeak3
  | none => .newspeak3

/-- Every dialect's lexer reads every text from a position as
Newspeak3's does, since no candidate and no refusal reads the dialect
so far. -/
theorem lexFrom_same_in_every_dialect (dialect : Dialect) (previous : Option Piece)
    (previousFirst : Option Char) (rest : List Char) (position : Nat) (read : List Piece) :
    lexFrom dialect previous previousFirst rest position read =
      lexFrom .newspeak3 previous previousFirst rest position read := by
  induction previous, previousFirst, rest, position, read using lexFrom.induct dialect with
  | case1 previous previousFirst position read =>
    simp [lexFrom]
  | case2 previous previousFirst position read first others found chosen inductionHypothesis =>
    rw [lexFrom_found chosen, lexFrom_found (dialect := .newspeak3) chosen, inductionHypothesis]
  | case3 previous previousFirst position read first others none =>
    rw [lexFrom_refused none, lexFrom_refused (dialect := .newspeak3) none]
    rfl

/-- Every dialect reads every text as Newspeak3 does, so far. -/
theorem lex_same_in_every_dialect (dialect : Dialect) (text : String) :
    lex dialect text = lex .newspeak3 text := by
  unfold lex
  split
  · rfl
  · exact lexFrom_same_in_every_dialect dialect none none text.toList 0 []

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
    dialectOfText text =
      match (tokensOf pieces).head? with
      | some token => if selectsNewspeakNext text token then .newspeakNext else .newspeak3
      | none => .newspeak3 := by
  have kept : (lexReading .newspeak3 text).pieces = pieces :=
    Reading.pieces_of_result (by rw [lexReading_result, lexed])
  unfold dialectOfText
  rw [kept]

end FormalModel.Lexical
