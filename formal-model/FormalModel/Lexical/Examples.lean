import Lean
import FormalModel.Lexical.Determinism
import FormalModel.ProveApart

/-!
# The segmentation of the near ties and the refusals

Each theorem states the one segmentation of a short text the book
decides by a near tie or refuses (the plan's Review Focus 1 and 2). It is
proved by constructing the derivation: every lexeme's candidate, and the
absence of a longer candidate at its position, which an inversion of
every production on the concrete text shows. `Segments.unique` makes the
stated segmentation the only one. Each is Newspeak3's, the dialect the
`lex.*` rules it names are written for.
-/

-- Each theorem is elaborated after the one before it, never beside it:
-- the inversions' peaks, a few hundred megabytes each, would otherwise
-- add up over the theorems elaborated at once.
set_option Elab.async false

namespace FormalModel.Lexical

variable {dialect : Dialect}

/-! ## Constructing and inverting derivations on a concrete text -/

theorem utf8Size_one {character : Char} (small : character.val ≤ 127) :
    character.utf8Size = 1 := by
  simp [Char.utf8Size, small]

theorem utf8Size_two {character : Char} (large : ¬ character.val ≤ 127)
    (small : character.val ≤ 2047) : character.utf8Size = 2 := by
  simp [Char.utf8Size, large, small]

/-- An identifier's candidate, its kind given by an equation, so that a
derivation for a stated token can be built. -/
theorem Candidate.identifier_as {text : String} {previous : Option Piece} {start stop : Nat}
    {kind : TokenKind} (notRaw : rawPrefixStands dialect text start = false)
    (name : Identifier text start stop) (named : wordKind text start stop = kind) :
    Candidate dialect text previous start (.token ⟨kind, start, stop, joins previous⟩) stop :=
  named ▸ Candidate.identifier notRaw name

/-- A block comment's candidate, its metadata bit given by an
equation. -/
theorem Candidate.blockComment_as {text : String} {previous : Option Piece} {start stop : Nat}
    {metadata : Bool} (comment : BlockComment text start stop)
    (read : isMetadataComment text start stop = metadata) :
    Candidate dialect text previous start (.comment start stop metadata) stop :=
  read ▸ Candidate.blockComment comment

/-- A punctuation token's candidate, its stop given by an equation. -/
theorem Candidate.punctuation_as {text : String} {previous : Option Piece} {start stop : Nat}
    (spelling : String) {kind : TokenKind}
    (listed : (spelling, kind) ∈ _root_.FormalModel.Lexical.punctuation)
    (stands : standsAt text start spelling.toList = true)
    (notGivingWay : punctuationGivesWay text start spelling = false)
    (ofDialect : isPunctuationOf dialect spelling = true)
    (length : start + spelling.toList.length = stop) :
    Candidate dialect text previous start (.token ⟨kind, start, stop, joins previous⟩) stop :=
  length ▸ Candidate.punctuation listed stands notGivingWay ofDialect

/-- The one-character form of a double-quoted string, its stop given by
an equation. -/
theorem DoubleQuoted.oneCharacter_as {text : String} {start stop : Nat} {character : Char}
    (opens : characterAt text start = some '"')
    (inner : characterAt text (start + 1) = some character)
    (closes : characterAt text (start + 1 + character.utf8Size) = some '"')
    (length : start + 2 + character.utf8Size = stop) : DoubleQuoted text start stop :=
  length ▸ DoubleQuoted.oneCharacter opens inner closes

/-- A Newspeak3 lexeme outside every interpolation is a step: no
interpolation is open, and no string's head stands in Newspeak3. -/
theorem Step.outside {text : String} {previous : Option Piece} {position next : Nat}
    {piece : Piece} (lexeme : Lexeme .newspeak3 text previous position piece next) :
    Step .newspeak3 text [] previous position piece next [] :=
  Step.lexeme rfl (fun next => by cases next) lexeme (fun oneLine => by cases oneLine)

/-- A Newspeak3 lexical refusal outside every interpolation is the
reading's refusal. -/
theorem RefusedAt.outside {text : String} {previous : Option Piece} {position : Nat}
    {refused : Refusal} (refusal : LexicalRefusal .newspeak3 text previous position refused) :
    RefusedAt .newspeak3 text [] previous position refused :=
  RefusedAt.lexical rfl (fun next => by cases next) refusal

/-- Evaluates the lookups of a concrete text in every hypothesis and the
goal. -/
syntax "evaluate_text" : tactic
macro_rules
  | `(tactic| evaluate_text) =>
    `(tactic| (simp (config := {decide := true}) [characterAt, restAt, suffixAt, standsAt,
        characterIs, isEnd, utf8Size_one, utf8Size_two, commentOpening, commentClosing,
        lineCommentOpening, doubledQuote, continuesSelector, fractionFollows, exponentFollows,
        oneCharacterStringAt, isSignBefore, punctuationGivesWay, symbolFormBegins, joins,
        isPunctuationAlone, separates, selectorIsPunctuation, isPunctuationOf,
        munchesBars] at *))

/-- The productions an inversion takes apart. -/
def invertible : List Lean.Name :=
  [``Run, ``NonemptyRun, ``Identifier, ``Keyword, ``SetterKeyword, ``Keywords, ``SelectorRest,
    ``BinarySelector, ``SymbolSelector, ``OptionalMinus, ``Digits, ``DigitsRest, ``Fraction,
    ``Exponent, ``DecimalNumber, ``RadixNumber, ``PrefixedNumber,
    ``SingleQuotedRest, ``DoubleQuotedRest, ``DoubleQuoted, ``CommentItems, ``BlockComment,
    ``LineComment, ``SymbolBody]

open Lean Elab Tactic Meta in
/-- Takes apart the first hypothesis that is a production at a position
the evaluation has made a number, so that each step of an inversion
reads a known character; one at an unknown position would unfold
without end. -/
elab "invert_known" : tactic => do
  let goal ← getMainGoal
  goal.withContext do
    for declaration in (← getLCtx) do
      if declaration.isImplementationDetail then continue
      let type ← instantiateMVars declaration.type
      let .const name _ := type.getAppFn | continue
      unless invertible.contains name do continue
      let some position ← type.getAppArgs.findM? fun argument => do
          return (← whnfR (← inferType argument)).isConstOf ``Nat
        | continue
      let some _ ← (evalNat position).run | continue
      let subgoals ← goal.cases declaration.fvarId
      replaceMainGoal (subgoals.map (·.mvarId)).toList
      return
    throwError "no production at a known position"

/-- Refutes every derivation of the hypotheses on a concrete text but
those the goal admits, inverting production by production. -/
syntax "invert" : tactic
set_option hygiene false in
macro_rules
  | `(tactic| invert) =>
    `(tactic| (
      (try evaluate_text)
      all_goals (try subst_vars)
      all_goals (try evaluate_text)
      all_goals first
        | done
        | ((first
            | invert_known
            | punctuation_cases ‹(_, _) ∈ _root_.FormalModel.Lexical.punctuation›) <;>
           invert)))

/-- Proves the maximal munch premise: no candidate at the position ends
past the lexeme. -/
syntax "no_longer" : tactic
macro_rules
  | `(tactic| no_longer) =>
    `(tactic| (
      intro _ _ candidate
      cases candidate <;> invert))

/-- Builds a derivation of a production on a concrete text, choosing at
each step the rule whose lookahead holds. -/
syntax "derive" : tactic
/-- Proves a premise of a rule: a lookup or a test by evaluation, an
unknown character by reading it, or a production by `derive`. -/
syntax "close_premise" : tactic
macro_rules
  | `(tactic| close_premise) =>
    `(tactic| first | decide | rfl | (intro next; cases next; done) | derive)
macro_rules
  | `(tactic| derive) =>
    `(tactic| first
      | (apply Run.step <;> close_premise)
      | (apply Run.stop <;> close_premise)
      | (apply NonemptyRun.intro <;> close_premise)
      | (apply Identifier.intro <;> close_premise)
      | (apply Keyword.intro <;> close_premise)
      | (apply SetterKeyword.intro <;> close_premise)
      | (apply Keywords.more <;> close_premise)
      | (apply Keywords.one <;> close_premise)
      | (apply SelectorRest.step <;> close_premise)
      | (apply SelectorRest.stop <;> close_premise)
      | (apply BinarySelector.intro <;> close_premise)
      | (apply SymbolSelector.intro <;> close_premise)
      | (apply OptionalMinus.taken <;> close_premise)
      | (apply OptionalMinus.absent <;> close_premise)
      | (apply Digits.intro <;> close_premise)
      | (apply DigitsRest.digit <;> close_premise)
      | (apply DigitsRest.separator <;> close_premise)
      | (apply DigitsRest.stop <;> close_premise)
      | (apply Fraction.taken <;> close_premise)
      | (apply Fraction.absent <;> close_premise)
      | (apply Exponent.taken <;> close_premise)
      | (apply Exponent.absent <;> close_premise)
      | (apply DecimalNumber.intro <;> close_premise)
      | (apply RadixNumber.intro <;> close_premise)
      | (apply SingleQuotedRest.close <;> close_premise)
      | (apply SingleQuotedRest.doubled <;> close_premise)
      | (apply SingleQuotedRest.character <;> close_premise)
      | (apply SingleQuotedUnclosed.atEnd <;> close_premise)
      | (apply SingleQuotedUnclosed.doubled <;> close_premise)
      | (apply SingleQuotedUnclosed.character <;> close_premise)
      | (apply DoubleQuotedRest.close <;> close_premise)
      | (apply DoubleQuotedRest.character <;> close_premise)
      | (apply DoubleQuotedUnclosed.atEnd <;> close_premise)
      | (apply DoubleQuotedUnclosed.character <;> close_premise)
      | (apply DoubleQuoted.oneCharacter_as <;> close_premise)
      | (apply DoubleQuoted.general <;> close_premise)
      | (apply CommentItems.nested <;> close_premise)
      | (apply CommentItems.character <;> close_premise)
      | (apply CommentItems.empty)
      | (apply CommentUnclosed.atEnd <;> close_premise)
      | (apply CommentUnclosed.nestedClosed <;> close_premise)
      | (apply CommentUnclosed.nestedUnclosed <;> close_premise)
      | (apply CommentUnclosed.character <;> close_premise)
      | (apply BlockComment.intro <;> close_premise)
      | (apply LineComment.intro <;> close_premise)
      | (apply SymbolBody.string <;> close_premise)
      | (apply SymbolBody.keywords <;> close_premise)
      | (apply SymbolBody.identifier <;> close_premise)
      | (apply SymbolBody.selector <;> close_premise))

/-- Builds a candidate for a stated piece. -/
syntax "candidate" : tactic
macro_rules
  | `(tactic| candidate) =>
    `(tactic| first
      | (apply Candidate.whitespace <;> close_premise)
      | (apply Candidate.blockComment_as <;> close_premise)
      | (apply Candidate.lineComment <;> close_premise)
      | (apply Candidate.identifier_as <;> close_premise)
      | (apply Candidate.keyword <;> close_premise)
      | (apply Candidate.setterKeyword <;> close_premise)
      | (apply Candidate.binarySelector <;> close_premise)
      | (apply Candidate.punctuation_as "(" <;> close_premise)
      | (apply Candidate.punctuation_as ")" <;> close_premise)
      | (apply Candidate.punctuation_as "[" <;> close_premise)
      | (apply Candidate.punctuation_as "]" <;> close_premise)
      | (apply Candidate.punctuation_as "{" <;> close_premise)
      | (apply Candidate.punctuation_as "}" <;> close_premise)
      | (apply Candidate.punctuation_as "^" <;> close_premise)
      | (apply Candidate.punctuation_as "." <;> close_premise)
      | (apply Candidate.punctuation_as ";" <;> close_premise)
      | (apply Candidate.punctuation_as ":" <;> close_premise)
      | (apply Candidate.punctuation_as "|" <;> close_premise)
      | (apply Candidate.punctuation_as "||" <;> close_premise)
      | (apply Candidate.punctuation_as "=" <;> close_premise)
      | (apply Candidate.punctuation_as "<" <;> close_premise)
      | (apply Candidate.punctuation_as ">" <;> close_premise)
      | (apply Candidate.punctuation_as "::=" <;> close_premise)
      | (apply Candidate.punctuation_as "<:" <;> close_premise)
      | (apply Candidate.punctuation_as "<-:" <;> close_premise)
      | (apply Candidate.decimalNumber <;> close_premise)
      | (apply Candidate.radixNumber <;> close_premise)
      | (apply Candidate.singleQuotedString <;> close_premise)
      | (apply Candidate.doubleQuotedString <;> close_premise)
      | (apply Candidate.symbol <;> close_premise))

/-- Builds the step of a lexeme for a stated piece, outside every
interpolation and in Newspeak3, where no string's head stands: its
candidate, and no longer one. -/
syntax "lexeme" : tactic
macro_rules
  | `(tactic| lexeme) =>
    `(tactic| (
      apply Step.outside
      apply Lexeme.longest
      · candidate
      · no_longer))

/-- Builds a refusal at a position, outside every interpolation and in
Newspeak3. -/
syntax "refusal" : tactic
macro_rules
  | `(tactic| refusal) =>
    `(tactic| apply RefusedAt.outside <;> first
      | (apply LexicalRefusal.unexpectedCharacter <;> close_premise)
      | (apply LexicalRefusal.unterminatedComment <;> close_premise)
      | (apply LexicalRefusal.unterminatedSingleQuoted <;> close_premise)
      | (apply LexicalRefusal.unterminatedSymbolString <;> close_premise)
      | (apply LexicalRefusal.unterminatedDoubleQuoted <;> close_premise)
      | (apply LexicalRefusal.assignment <;> close_premise)
      | (apply LexicalRefusal.literalArray <;> close_premise)
      | (apply LexicalRefusal.symbolExpected <;> close_premise))

/-- Builds the segmentation of a concrete text into stated pieces, or
into a refusal that no lexeme precedes, apart (`prove_apart`), so that
what the inversions build is dropped once the segmentation is found. -/
syntax "segments" : tactic
macro_rules
  | `(tactic| segments) =>
    `(tactic| prove_apart (
      refine Segments.read (by decide) ?_
      repeat (first
        | (apply SegmentsFrom.finish; decide)
        | (apply SegmentsFrom.refuse; refusal)
        | (apply SegmentsFrom.read
           · lexeme))))

/-- Builds a segmentation whose refusal follows the stated lexemes. -/
syntax "lexeme_then " term : tactic
macro_rules
  | `(tactic| lexeme_then $piece) =>
    `(tactic| (
      apply SegmentsFrom.readThenRefused (piece := $piece)
      · lexeme))

/-! ## Review Focus 1: the near ties -/

/-- `a:=` is the identifier `a`, then the refused `:=`: a keyword's `:`
is not followed by `=`. -/
-- spec: lex.keyword
-- spec: lex.assignment-refused
theorem identifier_then_assignment :
    Segments .newspeak3 "a:=" (.error ⟨.assignment, 1⟩) := by
  prove_apart
    refine Segments.read (by decide) ?_
    lexeme_then .token ⟨.identifier, 0, 1, false⟩
    apply SegmentsFrom.refuse
    refusal

/-- `x::=` is the identifier `x` and the punctuation `::=`: a setter
keyword's `::` is not followed by `=`. -/
-- spec: lex.setter-keyword
-- spec: lex.punctuation
theorem identifier_then_colon_colon_equals :
    Segments .newspeak3 "x::=" (.ok [.token ⟨.identifier, 0, 1, false⟩,
      .token ⟨.colonColonEquals, 1, 4, true⟩, .token ⟨.endOfInput, 4, 4, true⟩]) := by
  segments

/-- `x:: y` is the setter keyword `x::`, longer than the identifier and
than the keyword, which a second `:` excludes. -/
-- spec: lex.setter-keyword
-- spec: lex.keyword
-- spec: lex.longest-token
theorem setter_keyword :
    Segments .newspeak3 "x:: y" (.ok [.token ⟨.setterKeyword, 0, 3, false⟩, .whitespace 3 4,
      .token ⟨.identifier, 4, 5, false⟩, .token ⟨.endOfInput, 5, 5, true⟩]) := by
  segments

/-- `16r1F` is one radix number, longer than the decimal number `16`. -/
-- spec: lex.number.radix
-- spec: lex.longest-token
theorem radix_number :
    Segments .newspeak3 "16r1F" (.ok [.token ⟨.radixNumber, 0, 5, false⟩,
      .token ⟨.endOfInput, 5, 5, true⟩]) := by
  segments

/-- `16rZZ` is one radix number: whether its digits are digits of its
radix is the grammar's check (`syntax.literal.number`), not the
lexer's. -/
-- spec: lex.number.radix
theorem radix_number_with_digits_past_its_radix :
    Segments .newspeak3 "16rZZ" (.ok [.token ⟨.radixNumber, 0, 5, false⟩,
      .token ⟨.endOfInput, 5, 5, true⟩]) := by
  segments

/-- `2r` is the number `2` and the identifier `r`: no extended digit
follows the `r`. -/
-- spec: lex.number.radix
theorem radix_without_digits :
    Segments .newspeak3 "2r" (.ok [.token ⟨.decimalNumber, 0, 1, false⟩,
      .token ⟨.identifier, 1, 2, true⟩,
      .token ⟨.endOfInput, 2, 2, true⟩]) := by
  segments

/-- `1e` is the number `1` and the identifier `e`: an exponent is taken
only when complete. -/
-- spec: lex.number
theorem exponent_without_digits :
    Segments .newspeak3 "1e" (.ok [.token ⟨.decimalNumber, 0, 1, false⟩,
      .token ⟨.identifier, 1, 2, true⟩,
      .token ⟨.endOfInput, 2, 2, true⟩]) := by
  segments

/-- `1.` is the number `1` and the punctuation `.`: a fraction is taken
only when complete. -/
-- spec: lex.number
theorem fraction_without_digits :
    Segments .newspeak3 "1." (.ok [.token ⟨.decimalNumber, 0, 1, false⟩, .token ⟨.dot, 1, 2, true⟩,
      .token ⟨.endOfInput, 2, 2, true⟩]) := by
  segments

/-- `3 -4`, a `-` before a digit after an operand: the binary selector
`-` joined to the number `4`, which the grammar reads as a subtraction
or a negative number. -/
-- spec: lex.number.sign
theorem sign_after_an_operand :
    Segments .newspeak3 "3 -4" (.ok [.token ⟨.decimalNumber, 0, 1, false⟩, .whitespace 1 2,
      .token ⟨.binarySelector, 2, 3, false⟩, .token ⟨.decimalNumber, 3, 4, true⟩,
      .token ⟨.endOfInput, 4, 4, true⟩]) := by
  segments

/-- `-16rFF` is `-`, the number `16` and the identifier `rFF`: a radix
number never follows a number's sign. -/
-- spec: lex.number.sign
-- spec: lex.number.radix
theorem no_radix_after_a_sign :
    Segments .newspeak3 "-16rFF" (.ok [.token ⟨.binarySelector, 0, 1, false⟩,
      .token ⟨.decimalNumber, 1, 3, true⟩, .token ⟨.identifier, 3, 6, true⟩,
      .token ⟨.endOfInput, 6, 6, true⟩]) := by
  segments

/-- `>>` is one binary selector, longer than the punctuation `>`. -/
-- spec: lex.binary-selector
theorem two_greater_thans :
    Segments .newspeak3 ">>" (.ok [.token ⟨.binarySelector, 0, 2, false⟩,
      .token ⟨.endOfInput, 2, 2, true⟩]) := by
  segments

/-- `|||` is `||` and `|`: outside a symbol, two bars are the token
`||`. -/
-- spec: lex.binary-selector
-- spec: lex.punctuation
theorem three_bars :
    Segments .newspeak3 "|||" (.ok [.token ⟨.doubleBar, 0, 2, false⟩, .token ⟨.bar, 2, 3, true⟩,
      .token ⟨.endOfInput, 3, 3, true⟩]) := by
  segments

/-- `#||` is one symbol: after `#`, a binary selector may begin with
`||`, as §4.2's `binSel` lets it. -/
-- spec: lex.symbol
-- spec: lex.binary-selector
theorem symbol_of_two_bars :
    Segments .newspeak3 "#||" (.ok [.token ⟨.symbol, 0, 3, false⟩,
      .token ⟨.endOfInput, 3, 3, true⟩]) := by
  segments

/-- `#||///` is the symbol `#||` and a line comment: a symbol's binary
selector ends before `///` too. -/
-- spec: lex.symbol
-- spec: lex.comment.line
theorem symbol_of_two_bars_before_a_line_comment :
    Segments .newspeak3 "#||///" (.ok [.token ⟨.symbol, 0, 3, false⟩, .comment 3 6 false,
      .token ⟨.endOfInput, 6, 6, false⟩]) := by
  segments

/-- `////` is one line comment: a line comment begins wherever `///`
stands. -/
-- spec: lex.comment.line
theorem four_slashes :
    Segments .newspeak3 "////" (.ok [.comment 0 4 false, .token ⟨.endOfInput, 4, 4, false⟩]) := by
  segments

/-- `""""` is the one-character string `"""` and the start of another,
which reaches the end unclosed. -/
-- spec: lex.string.one-character
-- spec: lex.string.double-quoted
theorem four_double_quotes :
    Segments .newspeak3 "\"\"\"\"" (.error ⟨.doubleQuotedString, 3⟩) := by
  prove_apart
    refine Segments.read (by decide) ?_
    lexeme_then .token ⟨.doubleQuotedString, 0, 3, false⟩
    apply SegmentsFrom.refuse
    refusal

/-- `"""" "` is the one-character string `"""` and the one-character
string holding a space. -/
-- spec: lex.string.one-character
theorem four_double_quotes_and_another_string :
    Segments .newspeak3 "\"\"\"\" \"" (.ok [.token ⟨.doubleQuotedString, 0, 3, false⟩,
      .token ⟨.doubleQuotedString, 3, 6, true⟩, .token ⟨.endOfInput, 6, 6, true⟩]) := by
  segments

/-- `(* (* *)` is refused: the inner `(*` opens a comment the `*)`
closes, and the outer one reaches the end unclosed. -/
-- spec: lex.comment.block
theorem nested_comment_unclosed :
    Segments .newspeak3 "(* (* *)" (.error ⟨.blockComment, 0⟩) := by
  segments

/-- `'it''s'` is one string: a doubled quote is taken whenever it
stands. -/
-- spec: lex.string.single-quoted
theorem doubled_quote :
    Segments .newspeak3 "'it''s'" (.ok [.token ⟨.singleQuotedString, 0, 7, false⟩,
      .token ⟨.endOfInput, 7, 7, true⟩]) := by
  segments

/-! ## Review Focus 2: the refusals -/

-- spec: lex.string.single-quoted
theorem single_quoted_string_unclosed :
    Segments .newspeak3 "'abc" (.error ⟨.singleQuotedString, 0⟩) := by
  segments

-- spec: lex.string.double-quoted
theorem double_quoted_string_unclosed :
    Segments .newspeak3 "\"abc" (.error ⟨.doubleQuotedString, 0⟩) := by
  segments

/-- `37r1` is one radix number: a radix past 36 is refused by the
grammar (`syntax.literal.number`), not by the lexer. -/
-- spec: lex.number.radix
theorem radix_past_thirty_six :
    Segments .newspeak3 "37r1" (.ok [.token ⟨.radixNumber, 0, 4, false⟩,
      .token ⟨.endOfInput, 4, 4, true⟩]) := by
  segments

/-- `2r12` is one radix number: a digit beyond the radix is refused by
the grammar (`syntax.literal.number`), not by the lexer. -/
-- spec: lex.number.radix
theorem digit_beyond_the_radix :
    Segments .newspeak3 "2r12" (.ok [.token ⟨.radixNumber, 0, 4, false⟩,
      .token ⟨.endOfInput, 4, 4, true⟩]) := by
  segments

-- spec: lex.assignment-refused
theorem assignment_refused : Segments .newspeak3 ":=" (.error ⟨.assignment, 0⟩) := by
  segments

-- spec: lex.literal-array-refused
theorem literal_array_refused : Segments .newspeak3 "#(" (.error ⟨.literalArray, 0⟩) := by
  segments

/-- `#'abc` is refused as its string is, under the string's rule, at the
string's quote. -/
-- spec: lex.symbol
-- spec: lex.string.single-quoted
theorem symbol_string_unclosed :
    Segments .newspeak3 "#'abc" (.error ⟨.singleQuotedString, 1⟩) := by
  segments

/-- `#///` is a refused `#`: no binary selector begins at `///`. -/
-- spec: lex.symbol
-- spec: lex.comment.line
theorem symbol_before_a_line_comment : Segments .newspeak3 "#///" (.error ⟨.symbol, 0⟩) := by
  segments

/-- `$` begins no token, whitespace or comment. -/
-- spec: lex.source
theorem dollar_refused : Segments .newspeak3 "$" (.error ⟨.source, 0⟩) := by
  segments

/-- A character outside ASCII outside a comment and a string. -/
-- spec: lex.source
theorem non_ascii_refused : Segments .newspeak3 "é" (.error ⟨.source, 0⟩) := by
  segments

/-- A text longer than a source may be is refused at its start. -/
-- spec: lex.source
theorem source_too_long {text : String} (long : maximumSourceBytes < text.utf8ByteSize) :
    Segments dialect text (.error ⟨.source, 0⟩) :=
  Segments.tooLong long

/-! ## Further rules -/

/-- A metadata comment: past whitespace, `:`, a tag and `:`. -/
-- spec: lex.comment.metadata
theorem metadata_comment :
    Segments .newspeak3 "(* :module: a *)" (.ok [.comment 0 16 true,
      .token ⟨.endOfInput, 16, 16, false⟩]) := by
  segments

/-- A comment nested in a comment closes before it. -/
-- spec: lex.comment.block
theorem nested_comment :
    Segments .newspeak3 "(*(**)*)" (.ok [.comment 0 8 false,
      .token ⟨.endOfInput, 8, 8, false⟩]) := by
  segments

/-- `#at:put` is `#at:` and the identifier `put`. -/
-- spec: lex.symbol
theorem symbol_of_keywords :
    Segments .newspeak3 "#at:put" (.ok [.token ⟨.symbol, 0, 4, false⟩,
      .token ⟨.identifier, 4, 7, true⟩,
      .token ⟨.endOfInput, 7, 7, true⟩]) := by
  segments

/-- `a +/// x` is `a`, `+` and a line comment. -/
-- spec: lex.binary-selector
-- spec: lex.comment.line
theorem selector_before_a_line_comment :
    Segments .newspeak3 "a +/// x" (.ok [.token ⟨.identifier, 0, 1, false⟩, .whitespace 1 2,
      .token ⟨.binarySelector, 2, 3, false⟩, .comment 3 8 false,
      .token ⟨.endOfInput, 8, 8, false⟩]) := by
  segments

/-- `class` has a token of its own; `lazy` is an identifier. -/
-- spec: lex.unreserved-words
theorem words_with_tokens :
    Segments .newspeak3 "class lazy" (.ok [.token ⟨.classWord, 0, 5, false⟩, .whitespace 5 6,
      .token ⟨.identifier, 6, 10, false⟩, .token ⟨.endOfInput, 10, 10, true⟩]) := by
  segments

end FormalModel.Lexical
