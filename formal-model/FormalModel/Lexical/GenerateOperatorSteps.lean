import FormalModel.Lexical.GenerateSteps

/-!
# The selectors and the punctuation read as themselves

The catalogue's binary selectors and punctuation read as themselves in
both dialects, computed as the catalogue's other atoms are
(`GenerateSteps.lean`), in a module of their own so that neither
module's proofs grow large (`docs/design/formal-model.md`, "The project
and its gate").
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

end FormalModel.Lexical
