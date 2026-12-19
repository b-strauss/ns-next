import FormalModel.Lexical.Generate
import FormalModel.Lexical.Lexer

/-!
# Each generated atom reads as itself

At an atom's start, followed by the end of the text or by any character
its boundary allows, the lexer's longest candidate is the atom
(`ReadsAsItself`, `catalogue_reads_as_itself`), and no string's head
stands there, so that no interpolation opens (`headAt`). It is computed for each
atom of the catalogue (`Generate.lean`) by unfolding the lexer's
scanners over the atom's concrete characters, the character after it
left symbolic where the boundary's test decides every scanner that
reaches it, and taken one first character of the catalogue at a time
where it does not. `GenerateProofs.lean` builds the round trip of a
whole sequence on it.
-/

namespace FormalModel.Lexical

variable {dialect : Dialect}

/-! ## One atom -/

/-- At its start, followed by `rest`, no string's head stands in
`dialect`, and the lexer's longest candidate is the atom's piece, ending
where the atom ends -- after any piece before it, but the `-` that would
make a radix number's digits a number after its sign. -/
structure ReadsAsItself (dialect : Dialect) (atom : Atom) (rest : List Char) : Prop where
  noHead : ∀ position, headAt dialect (atom.spelling ++ rest) position = none
  reads : ∀ (previous : Option Piece) (previousFirst : Option Char) (position : Nat),
    (atom.isRadix = true →
      signBefore previous previousFirst (atom.spelling ++ rest) position = false) →
    longest (candidatesAt dialect previous previousFirst (atom.spelling ++ rest) position) =
      some ⟨atom.pieceAt position (joins previous), position + bytesOf atom.spelling, rest⟩

/-- `nextStringHeadEnd`'s unfolding without the hypothesis its escape's
match names, so that `simp` reduces the match once the escape is read. -/
theorem nextStringHeadEnd_unfold (quote : Char) (rest : List Char) (position : Nat) :
    nextStringHeadEnd quote rest position =
      match rest with
      | [] => none
      | character :: after =>
        if character == '\\' then
          if after.head? == some '(' then some (position + 2, after.drop 1)
          else
            match escapeEnd (character :: after) position with
            | some scan => nextStringHeadEnd quote scan.2 scan.1
            | none => none
        else if character == quote || isLineBreak character then none
        else nextStringHeadEnd quote after (position + character.utf8Size) := by
  rw [nextStringHeadEnd.eq_def]
  cases rest with
  | nil => rfl
  | cons character after =>
    simp only
    split
    · split
      · rfl
      · split <;> simp_all
    · rfl

/-- `lineHeadRestEnd`'s unfolding without the hypothesis its escape's
match names, so that `simp` reduces the match once the escape is read. -/
theorem lineHeadRestEnd_unfold (rest : List Char) (position : Nat) :
    lineHeadRestEnd rest position =
      match rest with
      | [] => none
      | character :: after =>
        if character == '\\' then
          if after.head? == some '(' then some (position + 2, after.drop 1)
          else
            match escapeEnd (character :: after) position with
            | some scan => lineHeadRestEnd scan.2 scan.1
            | none => none
        else if isLineBreak character || tripleQuote.isPrefixOf (character :: after) then none
        else lineHeadRestEnd after (position + character.utf8Size) := by
  rw [lineHeadRestEnd.eq_def]
  cases rest with
  | nil => rfl
  | cons character after =>
    simp only
    split
    · split
      · rfl
      · split <;> simp_all
    · rfl

/-- `multiLineHeadLinesEnd`'s unfolding without the hypothesis its
line's match names, so that `simp` reduces the match once the line is
read. -/
theorem multiLineHeadLinesEnd_unfold (opening : Nat) (read : List (Nat × List Char))
    (rest : List Char) (position : Nat) :
    multiLineHeadLinesEnd opening read rest position =
      if tripleQuote.isPrefixOf (rest.dropWhile isIndentation) then none
      else
        match lineHeadRestEnd rest position with
        | some scan => some (((position, rest) :: read).reverse, scan)
        | none =>
          match lineRestEnd opening rest position with
          | .ok scan => multiLineHeadLinesEnd opening ((position, rest) :: read) scan.2 scan.1
          | .error _ => none := by
  rw [multiLineHeadLinesEnd.eq_def]
  split
  · rfl
  · cases lineHeadRestEnd rest position with
    | some scan => rfl
    | none =>
      simp only
      split <;> simp_all

/-- `keywordsEnd`'s unfolding without the hypothesis its match names, so
that `simp` reduces the match once the keyword is read. -/
theorem keywordsEnd_unfold (rest : List Char) (position : Nat) :
    keywordsEnd rest position =
      match keywordEnd rest position with
      | some next => keywordsEnd next.2 next.1
      | none => (position, rest) := by
  rw [keywordsEnd]
  split <;> simp_all

/-- `nextStringRestEnd`'s unfolding without the hypothesis its escape's
match names, so that `simp` reduces the match once the escape is read. -/
theorem nextStringRestEnd_unfold (quote : Char) (opening : Nat) (rest : List Char)
    (position : Nat) :
    nextStringRestEnd quote opening rest position =
      match rest with
      | [] => .error ⟨.nextString, opening⟩
      | character :: after =>
        if character == quote then .ok (position + character.utf8Size, after)
        else if isLineBreak character then .error ⟨.nextStringOneLine, position⟩
        else if character == '\\' then
          match escapeEnd (character :: after) position with
          | some scan => nextStringRestEnd quote opening scan.2 scan.1
          | none => .error ⟨.nextStringEscapeInvalid, position⟩
        else nextStringRestEnd quote opening after (position + character.utf8Size) := by
  rw [nextStringRestEnd.eq_def]
  cases rest with
  | nil => rfl
  | cons character after =>
    simp only
    split
    · rfl
    · split
      · rfl
      · split
        · split <;> simp_all
        · rfl

/-- `lineRestEnd`'s unfolding without the hypothesis its escape's match
names, so that `simp` reduces the match once the escape is read. -/
theorem lineRestEnd_unfold (opening : Nat) (rest : List Char) (position : Nat) :
    lineRestEnd opening rest position =
      match rest with
      | [] => .error ⟨.nextStringMultiLine, opening⟩
      | character :: after =>
        match lineEndingEnd (character :: after) position with
        | some scan => .ok scan
        | none =>
          if tripleQuote.isPrefixOf (character :: after) then
            .error ⟨.nextStringMultiLine, position⟩
          else if character == '\\' then
            match continuationEnd after (position + 1) with
            | some scan =>
              if tripleQuote.isPrefixOf (scan.2.dropWhile isIndentation) then
                .error ⟨.nextStringContinuation, position⟩
              else .ok scan
            | none =>
              match escapeEnd (character :: after) position with
              | some scan => lineRestEnd opening scan.2 scan.1
              | none => .error ⟨.nextStringEscapeInvalid, position⟩
          else lineRestEnd opening after (position + character.utf8Size) := by
  rw [lineRestEnd.eq_def]
  cases rest with
  | nil => rfl
  | cons character after =>
    simp only
    split <;> rename_i ending
    · simp [ending]
    · simp only [ending]
      split
      · rfl
      · split
        · split <;> rename_i continuation
          · simp only [continuation]
          · simp only [continuation]
            split <;> simp_all
        · rfl

/-- `multiLineLinesEnd`'s unfolding without the hypothesis its line's
match names, so that `simp` reduces the match once the line is read. -/
theorem multiLineLinesEnd_unfold (opening : Nat) (read : List (Nat × List Char))
    (rest : List Char) (position : Nat) :
    multiLineLinesEnd opening read rest position =
      if tripleQuote.isPrefixOf (rest.dropWhile isIndentation) then
        .ok ⟨read.reverse, rest.takeWhile isIndentation, position,
          position + byteLength (rest.takeWhile isIndentation ++ tripleQuote),
          (rest.dropWhile isIndentation).drop 3⟩
      else
        match lineRestEnd opening rest position with
        | .ok scan => multiLineLinesEnd opening ((position, rest) :: read) scan.2 scan.1
        | .error refused => .error refused := by
  rw [multiLineLinesEnd.eq_def]
  split
  · rfl
  · split <;> simp_all

/-- `rawLinesEnd`'s unfolding without the hypothesis its line's match
names, so that `simp` reduces the match once the line is read. -/
theorem rawLinesEnd_unfold (closing : List Char) (opening : Nat) (read : List (Nat × List Char))
    (rest : List Char) (position : Nat) :
    rawLinesEnd closing opening read rest position =
      if closing.isPrefixOf (rest.dropWhile isIndentation) then
        .ok ⟨read.reverse, rest.takeWhile isIndentation, position,
          position + byteLength (rest.takeWhile isIndentation ++ closing),
          (rest.dropWhile isIndentation).drop closing.length⟩
      else
        match rawLineRestEnd closing opening rest position with
        | .ok scan => rawLinesEnd closing opening ((position, rest) :: read) scan.2 scan.1
        | .error refused => .error refused := by
  rw [rawLinesEnd.eq_def]
  split
  · rfl
  · split <;> simp_all

-- One simplification set serves every atom, and each atom uses part of
-- it, so the linter that names a lemma one call does not use would
-- name most of them.
set_option linter.unusedSimpArgs false

/-- The lexer's candidates at an atom computed over its characters: every
scanner unfolded, the character classes decided, the offsets added. -/
macro "lexer_simp" : tactic => `(tactic| (
  simp [candidatesAt, whitespaceCandidates, blockCommentCandidates, lineCommentCandidates,
    wordCandidates, selectorCandidates, punctuationCandidates, numberCandidates, numberReadings,
    stringCandidates, symbolCandidates, nonemptyRunEnd, digitsEnd, digitsRestEnd,
    prefixedNumberEnd, baseDigits, misplacedRest, ite_self, separates, isHexadecimalDigit,
    isOctalDigit, isBinaryDigit, identifierEnd, runEnd, keywordEnd,
    setterKeywordEnd, binarySelectorEnd, symbolSelectorEnd, selectorRestEnd, decimalNumberEnd,
    radixNumberEnd, doubleQuotedEnd, fromScan, longest, tokenFound, wordKindOf, punctuation, isWhitespace,
    isIdentifierStart, isIdentifierPart, isLetter, isDigit, startsBinarySelector,
    isSpecialCharacter, specialCharacters, takeBytes, wordToken, wordsWithTokens, Char.utf8Size,
    Nat.add_assoc, Nat.add_sub_cancel_left, lineCommentOpening, commentOpening, givesWay,
    fractionEnd, exponentEnd, optionalMinusEnd, singleQuotedRestEnd, doubleQuotedRestEnd,
    isExtendedDigit, commentEnd, isPunctuationAlone, isColonOrEquals, List.isPrefixOf,
    isMetadataText, isTagCharacter, isLineBreak, Atom.pieceAt, bytesOf, tokenAtom, whitespaceAtom,
    commentAtom, lineCommentAtom, munchesBars, isPunctuationOf, closedScan, symbolStringEnd, escapeEnd, escapeFuel,
    escapeBody, evaluateExpression, production, inRange, byteLength, tripleQuote,
    multiLineStringEnd, lineEndingEnd, continuationEnd, firstUnindented, blankRest, isIndentation, List.dropWhile,
    List.takeWhile, rawPrefixHere, rawPrefixOf, rawStringEnd, rawRestEnd, rawLineRestEnd,
    rawMultiLineStringEnd, rawClosing, hashSigns, headAt, interpolationHeadEnd, *]))

/-- `ReadsAsItself` of a concrete atom: the candidates computed, a
symbol's further keywords one at a time, since `keywordsEnd` recurses by
a measure `simp` does not unfold on its own. -/
macro "reads_as_itself" : tactic => `(tactic| (
  refine ⟨fun position => ?_, ?_⟩
  · try cases dialect
    all_goals first
      | rfl
      | lexer_simp
    all_goals repeat (first
      | (rw [nextStringHeadEnd_unfold]; lexer_simp)
      | (rw [multiLineHeadLinesEnd_unfold]; lexer_simp)
      | (rw [lineHeadRestEnd_unfold]; lexer_simp)
      | (rw [lineRestEnd_unfold]; lexer_simp))
  intro previous previousFirst position sign
  try simp [Atom.isRadix, tokenAtom, whitespaceAtom, commentAtom, lineCommentAtom] at sign
  lexer_simp
  all_goals repeat (rw [keywordsEnd_unfold]; lexer_simp)
  all_goals repeat (rw [nextStringRestEnd_unfold]; lexer_simp)
  all_goals repeat (first
    | (rw [lineRestEnd_unfold]; lexer_simp)
    | (rw [multiLineLinesEnd_unfold]; lexer_simp)
    | (rw [rawLinesEnd_unfold]; lexer_simp))
  all_goals decide))

/-- `ReadsAsItself` of a concrete atom before any character its boundary
allows: first with the character symbolic, the boundary's test split
into the facts the scanners ask; where a scanner asks what those facts
do not decide, one first character of the catalogue at a time. -/
macro "reads_before" : tactic => `(tactic| (
  first
    | (intro character member allowed after
       clear member
       try simp only [Boundary.allows, tokenAtom, whitespaceAtom, commentAtom, lineCommentAtom,
         isIdentifierPart, isLetter, isDigit, isSpecialCharacter, specialCharacters,
         isColonOrEquals, isWhitespace, isLineBreak, Bool.and_eq_true, Bool.not_eq_true',
         Bool.or_eq_false_iff, Bool.or_eq_true, bne_iff_ne, ne_eq, beq_iff_eq, List.contains_cons,
         List.contains_nil, Bool.false_or, Bool.or_false, beq_eq_false_iff_ne] at allowed
       reads_as_itself)
    | (simp only [firstCharacters, List.forall_mem_cons, List.not_mem_nil, false_implies,
         implies_true, and_true]
       and_intros
       all_goals
         intro allowed after
         first
           | (exfalso; revert allowed; decide)
           | reads_as_itself)))

/-- Each atom of `group` reads as itself at the end of the text. -/
macro "group_reads_at_end" group:ident : tactic => `(tactic| (
  simp only [$group:ident, List.forall_mem_cons, List.not_mem_nil, false_implies, implies_true,
    and_true]
  and_intros
  all_goals reads_as_itself))

/-- Each atom of `group` reads as itself before every first character
its boundary allows. -/
macro "group_reads_before" group:ident : tactic => `(tactic| (
  simp only [$group:ident, List.forall_mem_cons, List.not_mem_nil, false_implies, implies_true,
    and_true]
  and_intros
  all_goals reads_before))

/-- What every group of the catalogue is proved to do in `dialect`: each
of its atoms reads as itself at the text's end and before every first character of
the catalogue its boundary allows. -/
def GroupReadsAsItself (dialect : Dialect) (group : List Atom) : Prop :=
  (∀ atom ∈ group, ReadsAsItself dialect atom []) ∧
    ∀ atom ∈ group, ∀ character ∈ firstCharacters, atom.boundary.allows character = true →
      ∀ after, ReadsAsItself dialect atom (character :: after)

-- The word group's proof grows with its words as the other groups'
-- do: with NewspeakNext's `method` and `return` it passes the default
-- 200,000 heartbeats, so the limit stands at two and a half times that.
set_option maxHeartbeats 500000 in
theorem wordAtoms_read_as_themselves : GroupReadsAsItself dialect wordAtoms :=
  ⟨by group_reads_at_end wordAtoms, by group_reads_before wordAtoms⟩

theorem keywordAtoms_read_as_themselves : GroupReadsAsItself dialect keywordAtoms :=
  ⟨by group_reads_at_end keywordAtoms, by group_reads_before keywordAtoms⟩

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, so its
-- work grows with the group: it needs between 200,000 and 250,000 heartbeats
-- (measured on 2026-12-14), the default being 200,000, so the limit
-- stands at about twice that.
set_option maxHeartbeats 500000 in
theorem selectorAtoms_read_as_themselves : GroupReadsAsItself dialect selectorAtoms :=
  ⟨by group_reads_at_end selectorAtoms, by group_reads_before selectorAtoms⟩

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, so its
-- work grows with the group: it needs between 250,000 and 300,000 heartbeats
-- (measured on 2026-12-14), the default being 200,000, so the limit
-- stands at about twice that.
set_option maxHeartbeats 600000 in
theorem punctuationAtoms_read_as_themselves : GroupReadsAsItself dialect punctuationAtoms :=
  ⟨by group_reads_at_end punctuationAtoms, by group_reads_before punctuationAtoms⟩

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, so its
-- work grows with the group: it needs between 500,000 and 600,000 heartbeats
-- (measured on 2026-12-14), the default being 200,000, so the limit
-- stands at about twice that.
set_option maxHeartbeats 1200000 in
theorem numberAtoms_read_as_themselves : GroupReadsAsItself dialect numberAtoms :=
  ⟨by group_reads_at_end numberAtoms, by group_reads_before numberAtoms⟩

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, and in
-- NewspeakNext the scan of a string's head besides, so its work grows
-- with the group: it needs between
-- 200,000 and 250,000 heartbeats (measured on 2026-12-15), the default
-- being 200,000, so the limit stands at about twice that.
set_option maxHeartbeats 500000 in
/-- The strings both dialects read alike, read in each: a string's
scanner is the dialect's. -/
theorem stringAtoms_read_as_themselves : GroupReadsAsItself dialect stringAtoms := by
  cases dialect <;> exact ⟨by group_reads_at_end stringAtoms, by group_reads_before stringAtoms⟩

theorem whitespaceAtoms_read_as_themselves : GroupReadsAsItself dialect whitespaceAtoms :=
  ⟨by group_reads_at_end whitespaceAtoms, by group_reads_before whitespaceAtoms⟩

theorem commentAtoms_read_as_themselves : GroupReadsAsItself dialect commentAtoms :=
  ⟨by group_reads_at_end commentAtoms, by group_reads_before commentAtoms⟩

theorem GroupReadsAsItself.append {group other : List Atom}
    (first : GroupReadsAsItself dialect group) (second : GroupReadsAsItself dialect other) :
    GroupReadsAsItself dialect (group ++ other) := by
  refine ⟨fun atom member => ?_, fun atom member => ?_⟩
  · rcases List.mem_append.mp member with inGroup | inOther
    · exact first.1 atom inGroup
    · exact second.1 atom inOther
  · rcases List.mem_append.mp member with inGroup | inOther
    · exact first.2 atom inGroup
    · exact second.2 atom inOther

/-- Every atom of the catalogue reads as itself at the text's end and
before every first character of the catalogue its boundary allows. -/
theorem catalogue_reads_as_itself : GroupReadsAsItself dialect catalogue :=
  wordAtoms_read_as_themselves.append keywordAtoms_read_as_themselves |>.append
    selectorAtoms_read_as_themselves |>.append punctuationAtoms_read_as_themselves |>.append
    numberAtoms_read_as_themselves |>.append stringAtoms_read_as_themselves |>.append
    whitespaceAtoms_read_as_themselves |>.append commentAtoms_read_as_themselves

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, so its
-- work grows with the group, as `numberAtoms_read_as_themselves`'s does.
set_option maxHeartbeats 1200000 in
/-- NewspeakNext's numbers read as themselves in NewspeakNext, the
dialect whose texts hold them. -/
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
theorem nextNumberAtoms_read_as_themselves : GroupReadsAsItself .newspeakNext nextNumberAtoms :=
  ⟨by group_reads_at_end nextNumberAtoms, by group_reads_before nextNumberAtoms⟩

/-- Newspeak3's own `||`, `<:` and strings read as themselves in
Newspeak3. -/
-- spec: lex.binary-selector
-- spec: lex.punctuation
-- spec: lex.string.single-quoted
-- spec: lex.string.one-character
theorem newspeak3Atoms_read_as_themselves : GroupReadsAsItself .newspeak3 newspeak3Atoms :=
  ⟨by group_reads_at_end newspeak3Atoms, by group_reads_before newspeak3Atoms⟩

/-- NewspeakNext's bars read as themselves in NewspeakNext, the bar read
by maximal munch. -/
-- spec: lex.next.binary-selector
theorem nextBarAtoms_read_as_themselves : GroupReadsAsItself .newspeakNext nextBarAtoms :=
  ⟨by group_reads_at_end nextBarAtoms, by group_reads_before nextBarAtoms⟩

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, and the
-- scan of a string's head besides, so its work grows with the group:
-- it needs between
-- 200,000 and 250,000 heartbeats (measured on 2026-12-15), the default
-- being 200,000, so the limit stands at about twice that.
set_option maxHeartbeats 500000 in
/-- NewspeakNext's strings read as themselves in NewspeakNext, each
escape read by its production. -/
-- spec: lex.next.string
-- spec: lex.next.string.escape
-- spec: lex.next.symbol.quoted
theorem nextStringAtoms_read_as_themselves : GroupReadsAsItself .newspeakNext nextStringAtoms :=
  ⟨by group_reads_at_end nextStringAtoms, by group_reads_before nextStringAtoms⟩

/-- NewspeakNext's multi-line strings read as themselves in
NewspeakNext, each line's indentation removed by its closing line's. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
-- spec: lex.next.string.continuation
theorem nextMultiLineAtoms_read_as_themselves :
    GroupReadsAsItself .newspeakNext nextMultiLineAtoms :=
  ⟨by group_reads_at_end nextMultiLineAtoms, by group_reads_before nextMultiLineAtoms⟩

/-- NewspeakNext's raw strings read as themselves in NewspeakNext, a
`\` as itself and the string closed by its own delimiter. -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
theorem nextRawAtoms_read_as_themselves : GroupReadsAsItself .newspeakNext nextRawAtoms :=
  ⟨by group_reads_at_end nextRawAtoms, by group_reads_before nextRawAtoms⟩

/-- Every atom of `dialect`'s catalogue reads as itself in `dialect`. -/
theorem catalogueOf_reads_as_itself : GroupReadsAsItself dialect (catalogueOf dialect) := by
  cases dialect
  · exact catalogue_reads_as_itself.append newspeak3Atoms_read_as_themselves
  · exact ((((catalogue_reads_as_itself.append nextNumberAtoms_read_as_themselves).append
      nextBarAtoms_read_as_themselves).append nextStringAtoms_read_as_themselves).append
      nextMultiLineAtoms_read_as_themselves).append nextRawAtoms_read_as_themselves

/-- Every atom of a dialect's catalogue has characters, the first one of
`firstCharacters`. -/
theorem catalogue_spellings_begin :
    ∀ atom ∈ catalogueOf dialect, ∃ first rest, atom.spelling = first :: rest ∧
      first ∈ firstCharacters := by
  have checked : (catalogueOf dialect).all (fun atom => match atom.spelling with
      | first :: _ => firstCharacters.contains first
      | [] => false) = true := by
    cases dialect <;> decide +kernel
  intro atom member
  have holds := List.all_eq_true.mp checked atom member
  cases spelled : atom.spelling with
  | nil =>
    rw [spelled] at holds
    cases holds
  | cons first rest =>
    rw [spelled] at holds
    exact ⟨first, rest, rfl, by simpa using holds⟩

end FormalModel.Lexical
