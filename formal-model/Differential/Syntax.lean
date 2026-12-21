import Lean.Data.Json
import FormalModel.Grammar.Composition
import FormalModel.Grammar.Abstract

/-!
# `syntax-differential`

`lake exe syntax-differential <dump.jsonl>` holds `ns-syntax`'s parser
to the reference parser (`docs/design/formal-model.md`, "The differential
run"). It reads the lines `ns-next-analyzer dump-syntax` prints, one a
file: the file's name, and the abstract syntax `ns-syntax` parsed it
into, with its dialect, or the rule its refusal names; a module's line
carries `editor`, what `parse_for_editor` answered for the same text, a
code body's its dialect in either case. It reads the named file itself,
a name relative to the directory it runs in, reads it whole as a module
with `parseText`, or as a code body in the line's dialect with
`parseCodeBodyText` -- the lexer, then the grammar, proved to accept
exactly the valid trees of the text's one segmentation and to refuse
under the rule of the condition a derivation breaks first
(`parseText_spec`, `parseCodeBodyText_spec`) -- and compares:

- where the model accepts the text: that `ns-syntax` accepts it too,
  with the same abstract syntax -- the model's `abstractOf` of its tree,
  which every valid tree has (`abstractOf_of_valid`), written as JSON
  and compared with the dump's, byte for byte -- and a code body in the
  same dialect;
- where the model refuses it, by the lexer or by the grammar: that
  `ns-syntax` refuses it under the same rule. Positions are not compared
  (decision 7);
- for a module, the two properties of the editor's recovery (decision
  16): an accepted text gets exactly `parse`'s module and no error,
  `"same"`, a refused one at least one error, `"errors"`.

Each disagreement is printed with the file and both sides -- for two
abstract syntaxes, the stretch of their JSON around the first character
at which they differ -- and any disagreement fails the run; the last
line counts the files, the accepted and the refused.
-/

open Lean FormalModel FormalModel.Grammar

namespace SyntaxDifferential

/-- What `ns-syntax` answered of one file, as the dump gives it. -/
inductive Answer where
  | accepted (abstractSyntax : Json)
  | refused (rule : String)

/-- One line of the dump: the file, whether it is a module's -- with
the editor's verdict -- or a code body's in a dialect, and the answer. -/
structure Dumped where
  file : String
  /-- A module's editor verdict, none for a code body. -/
  editor : Option String
  /-- The dialect: a code body's, or an accepted module's. -/
  dialect : Option Dialect
  answer : Answer

/-- One line of the dump. -/
def readDumped (line : String) : Except String Dumped := do
  let document ← Json.parse line
  let file ← document.getObjValAs? String "file"
  let editor := (document.getObjValAs? String "editor").toOption
  let dialect := (document.getObjValAs? Dialect "dialect").toOption
  let answer ← match document.getObjVal? "refusal" with
    | .ok refusal => pure (.refused (← refusal.getObjValAs? String "rule"))
    | .error _ => pure (.accepted (← document.getObjVal? "syntax"))
  match editor, dialect with
  | none, none => throw s!"{file}: a code body's line names no dialect"
  | _, _ => return { file, editor, dialect, answer }

/-- The stretch of `model` and `rust` around the first character at
which they differ, at most `context` characters before it and after
it, each side named: what a disagreement between two abstract syntaxes
prints, rather than two whole modules. -/
def showDifference (model rust : String) (context : Nat := 160) : String :=
  let modelCharacters := model.toList
  let rustCharacters := rust.toList
  let common := (modelCharacters.zip rustCharacters).takeWhile (fun (first, second) => first == second)
    |>.length
  let start := common - min common context
  let window (characters : List Char) :=
    String.ofList ((characters.drop start).take (2 * context))
  s!"the abstract syntax differs at character {common}:\n  model:     …{window modelCharacters}…\
    \n  ns-syntax: …{window rustCharacters}…"

/-- The rule a side refuses under, or that it accepts, as printed. -/
def showVerdict : Answer → String
  | .accepted _ => "accepted"
  | .refused rule => s!"refused under {rule}"

/-- What the model answers of one text: the abstract syntax as JSON
with its dialect, the rule of a refusal, or a tree without an abstract
syntax, which `abstractOf_of_valid` says no accepted text has. -/
inductive ModelAnswer where
  | accepted (abstractSyntax : Json) (dialect : Dialect)
  | refused (rule : String)
  | withoutAbstractSyntax

/-- The model's reading of a module's text. -/
def readModule (text : String) : ModelAnswer :=
  match parseText text with
  | .lexRefused refusal => .refused refusal.rule.identifier
  | .parsed (.success tree _) =>
    match abstractOf tree with
    | some module => .accepted (toJson module) module.dialect
    | none => .withoutAbstractSyntax
  | .parsed .failure => .refused RefusalRule.compilationUnit.identifier
  | .parsed (.thrown rule) => .refused rule.identifier

/-- The model's reading of a code body's text in `dialect`. -/
def readCodeBody (dialect : Dialect) (text : String) : ModelAnswer :=
  match parseCodeBodyText dialect text with
  | .lexRefused refusal => .refused refusal.rule.identifier
  | .parsed (.success tree _) =>
    match abstractCodeBodyOf dialect tree with
    | some body => .accepted (toJson body) dialect
    | none => .withoutAbstractSyntax
  | .parsed .failure => .refused RefusalRule.codeBody.identifier
  | .parsed (.thrown rule) => .refused rule.identifier

/-- What one file's comparison found: its disagreements, and whether the
model accepted it. -/
structure Outcome where
  disagreements : List String
  accepted : Bool

/-- The dialect's name, as the dump writes it. -/
def dialectName (dialect : Dialect) : String :=
  match toJson dialect with
  | .str name => name
  | other => other.compress

/-- One file compared. -/
def compare (dumped : Dumped) (text : String) : Outcome :=
  let model := match dumped.editor, dumped.dialect with
    | some _, _ => readModule text
    | none, some dialect => readCodeBody dialect text
    -- `readDumped` refuses a code body's line without a dialect.
    | none, none => .withoutAbstractSyntax
  let verdict : List String := match model, dumped.answer with
    | .accepted modelSyntax dialect, .accepted rustSyntax =>
      let modelText := modelSyntax.compress
      let rustText := rustSyntax.compress
      let syntaxDifference :=
        if modelText == rustText then [] else [showDifference modelText rustText]
      let dialectDifference := match dumped.dialect with
        | some rustDialect =>
          if rustDialect == dialect then []
          else [s!"model dialect {dialectName dialect}, ns-syntax {dialectName rustDialect}"]
        | none => ["ns-syntax accepted the module and named no dialect"]
      syntaxDifference ++ dialectDifference
    | .accepted _ _, answer => [s!"model accepted, ns-syntax {showVerdict answer}"]
    | .refused rule, .refused rustRule =>
      if rule == rustRule then [] else [s!"model refused under {rule}, ns-syntax under {rustRule}"]
    | .refused rule, answer => [s!"model refused under {rule}, ns-syntax {showVerdict answer}"]
    | .withoutAbstractSyntax, answer =>
      [s!"model accepted with a tree that has no abstract syntax, ns-syntax {showVerdict answer}"]
  let accepted := match model with
    | .accepted .. => true
    | _ => false
  -- Decision 16: the editor's parse of an accepted text is `parse`'s
  -- module without an error, a refused text's has at least one error.
  let editor : List String := match dumped.editor with
    | none => []
    | some found =>
      let expected := if accepted then "same" else "errors"
      if found == expected then []
      else [s!"the editor's parse answered \"{found}\" for a text the model \
        {if accepted then "accepts" else "refuses"}, not \"{expected}\""]
  { disagreements := (verdict ++ editor).map (s!"{dumped.file}: " ++ ·), accepted }

end SyntaxDifferential

open SyntaxDifferential in
def main (arguments : List String) : IO UInt32 := do
  match arguments with
  | [dump] =>
    let lines := (← IO.FS.lines dump).filter (!·.isEmpty)
    let mut files := 0
    let mut accepted := 0
    let mut disagreements := 0
    for line in lines do
      match readDumped line with
      | .error message =>
        IO.eprintln s!"syntax-differential: {dump}: unreadable line: {message}"
        return 2
      | .ok dumped =>
        let text ← IO.FS.readFile dumped.file
        let outcome := compare dumped text
        for disagreement in outcome.disagreements do
          IO.println disagreement
        files := files + 1
        if outcome.accepted then accepted := accepted + 1
        disagreements := disagreements + outcome.disagreements.length
    IO.println s!"{files} files, {accepted} accepted and {files - accepted} refused, \
      {disagreements} disagreements"
    return if disagreements == 0 && files > 0 then 0 else 1
  | _ =>
    IO.eprintln "usage: syntax-differential <dump.jsonl>"
    return 2
