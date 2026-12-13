import FormalModel.Grammar.Completeness
import FormalModel.Grammar.Examples

/-!
# Completeness's hypotheses on the relation's examples

The texts of `Examples.lean` at which completeness over every
derivation failed at the class declaration's and the slot section's
second alternatives, pinned outside what `PointComplete` asks there
(`classDeclaration_second_pointComplete`,
`slotSection_second_pointComplete`): at those tokens the node does not
stand (`Stands`), so that `PointComplete` asks nothing of it.
No proof uses these theorems, and no module imports this one, so that
the proofs do not depend on the examples
(`docs/design/formal-model.md`, "The placement in completeness").
-/

namespace FormalModel.Grammar.CompletenessExamples

open FormalModel.Grammar FormalModel.Lexical

/-- `class Pair = other = Object new () ()`, at whose tokens completeness
at the class declaration's second alternative over every derivation
failed: the declaration read without a factory does not stand at the
tokens' start, since the reading with the factory `= other` nests within
the limit from there and is placed, so that `PointComplete` asks nothing
of it there. -/
-- spec: syntax.class-declaration
theorem class_pair_second_alternative_does_not_stand (children : DerivationForest) :
    ¬ Stands (validReadings Examples.classPairTokens.toArray) .newspeak3 0 Examples.classPairTokens
      (.node .classDeclaration 1 children) := by
  rintro ⟨⟨premise, _⟩, _⟩
  have tooDeep := premise rfl _ _ (Examples.class_pair_factory_reading _ 0)
  exact absurd tooDeep (by decide)

/-- `|| a <A>||` in a code body, at whose tokens completeness at the
slot section's second alternative over every derivation failed: the
section read sequentially does not stand at the tokens' start, since
the simultaneous reading nests within the limit from there and is
placed. -/
-- spec: syntax.slot-section
theorem simultaneous_section_sequential_does_not_stand (children : DerivationForest) :
    ¬ Stands (validReadings Examples.simultaneousTypedTokens.toArray) .newspeak3 0
      Examples.simultaneousTypedTokens (.node .slotSection 1 children) := by
  rintro ⟨⟨premise, _⟩, _⟩
  have tooDeep := premise rfl _ _ (Examples.simultaneous_section_reading _ 0)
  exact absurd tooDeep (by decide)

end FormalModel.Grammar.CompletenessExamples
