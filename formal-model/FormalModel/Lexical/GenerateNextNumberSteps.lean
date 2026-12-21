import FormalModel.Lexical.GenerateSteps

/-!
# NewspeakNext's numbers read as themselves

NewspeakNext's own numbers, with their separators and base prefixes,
read as themselves in NewspeakNext, computed as the catalogue's atoms
are (`GenerateSteps.lean`). They are the second largest group, so they
are a module of their own, as the catalogue's numbers are
(`GenerateNumberSteps.lean`; `docs/design/formal-model.md`, "The
project and its gate").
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

-- The group's proof computes the lexer over each of its atoms and,
-- before each, over every first character its boundary allows, so its
-- work grows with the group, as the catalogue's numbers' does
-- (`GenerateNumberSteps.lean`).
set_option maxHeartbeats 1200000 in
/-- NewspeakNext's numbers read as themselves in NewspeakNext, the
dialect whose texts hold them. -/
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
theorem nextNumberAtoms_read_as_themselves : GroupReadsAsItself .newspeakNext nextNumberAtoms :=
  ⟨by group_reads_at_end nextNumberAtoms, by group_reads_before nextNumberAtoms⟩

end FormalModel.Lexical
