/-!
# The dialect

The dialect a module is written in, which its language id selects, and
which both layers of the model read: the lexical structure takes it, since
the two dialects' lexical structures differ, and the grammar derives a
module's class in it (`docs/design/formal-model.md`, decision 33).
-/

namespace FormalModel

/-- The dialect a module is written in, which its language id selects. -/
-- spec: syntax.dialect
-- spec: syntax.language-id
inductive Dialect where
  /-- Bracha's Newspeak3, selected by `Newspeak3` and by a module without
  a language id. -/
  | newspeak3
  /-- ns-next's own dialect, selected by `NewspeakNext`. -/
  | newspeakNext
  deriving DecidableEq, Repr

/-- The dialect a language id selects: `Newspeak3` and no id the dialect
Newspeak3, `NewspeakNext` the dialect NewspeakNext; any other id selects
none and is refused, under `syntax.language-id.unknown` (decision 34). -/
-- spec: syntax.language-id
-- spec: syntax.language-id.unknown
def dialectOfLanguageId : Option String → Option Dialect
  | none => some .newspeak3
  | some id =>
    if id == "Newspeak3" then some .newspeak3
    else if id == "NewspeakNext" then some .newspeakNext
    else none

-- spec: syntax.language-id
theorem dialectOfLanguageId_none : dialectOfLanguageId none = some .newspeak3 := rfl

-- spec: syntax.language-id
theorem dialectOfLanguageId_newspeak3 :
    dialectOfLanguageId (some "Newspeak3") = some .newspeak3 := by
  decide

-- spec: syntax.language-id
theorem dialectOfLanguageId_newspeakNext :
    dialectOfLanguageId (some "NewspeakNext") = some .newspeakNext := by
  decide

/-- Every other id selects no dialect, and is refused under
`syntax.language-id.unknown`. -/
-- spec: syntax.language-id.unknown
theorem dialectOfLanguageId_unknown {id : String} (notNewspeak3 : id ≠ "Newspeak3")
    (notNewspeakNext : id ≠ "NewspeakNext") :
    dialectOfLanguageId (some id) = none := by
  simp [dialectOfLanguageId, notNewspeak3, notNewspeakNext]

end FormalModel
