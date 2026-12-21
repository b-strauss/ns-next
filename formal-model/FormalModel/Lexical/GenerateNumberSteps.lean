import FormalModel.Lexical.GenerateSteps

/-!
# The numbers read as themselves

The catalogue's numbers, read alike in both dialects, read as
themselves in each, computed as the catalogue's other atoms are
(`GenerateSteps.lean`). They are the largest group, so they are a
module of their own, as NewspeakNext's own numbers are
(`GenerateNextNumberSteps.lean`; `docs/design/formal-model.md`, "The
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
-- work grows with the group: it needs between 500,000 and 600,000 heartbeats
-- (measured on 2026-12-14), the default being 200,000, so the limit
-- stands at about twice that.
set_option maxHeartbeats 1200000 in
theorem numberAtoms_read_as_themselves : GroupReadsAsItself dialect numberAtoms :=
  ⟨by group_reads_at_end numberAtoms, by group_reads_before numberAtoms⟩

end FormalModel.Lexical
