import FormalModel.Lexical.GenerateOperatorSteps
import FormalModel.Lexical.GenerateNumberSteps
import FormalModel.Lexical.GenerateNextNumberSteps

/-!
# Each dialect's own atoms read as themselves

The whole catalogue reads as itself (`catalogue_reads_as_itself`), its
groups `GenerateSteps.lean`'s, `GenerateOperatorSteps.lean`'s and
`GenerateNumberSteps.lean`'s; each dialect's own atoms -- Newspeak3's `||`, `<:` and strings,
NewspeakNext's bars, strings, multi-line and raw strings, its numbers
`GenerateNextNumberSteps.lean`'s -- read as themselves in their dialect,
computed as the catalogue's atoms are, and with the catalogue every
atom of a dialect's catalogue (`catalogueOf_reads_as_itself`), which
`GenerateProofs.lean` builds the round trip of a whole sequence on.
-/

-- Each group's theorem is elaborated after the one before it, never
-- beside it, as in `GenerateSteps.lean`.
set_option Elab.async false

namespace FormalModel.Lexical

variable {dialect : Dialect}

-- One simplification set serves every atom, and each atom uses part of
-- it, so the linter that names a lemma one call does not use would
-- name most of them.
set_option linter.unusedSimpArgs false

/-- Every atom of the catalogue reads as itself at the text's end and
before every first character of the catalogue its boundary allows. -/
theorem catalogue_reads_as_itself : GroupReadsAsItself dialect catalogue :=
  wordAtoms_read_as_themselves.append keywordAtoms_read_as_themselves |>.append
    selectorAtoms_read_as_themselves |>.append punctuationAtoms_read_as_themselves |>.append
    numberAtoms_read_as_themselves |>.append stringAtoms_read_as_themselves |>.append
    whitespaceAtoms_read_as_themselves |>.append commentAtoms_read_as_themselves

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

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, both
-- halves counted together since the module elaborates one theorem at a
-- time: it needs between 200,000 and 300,000 heartbeats (measured on
-- 2026-12-21), the default being 200,000, so the limit stands at about
-- twice that.
set_option maxHeartbeats 500000 in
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
