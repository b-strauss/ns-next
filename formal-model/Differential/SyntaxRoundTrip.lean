import Lean.Data.Json
import FormalModel.Grammar.Syntax

/-!
# `syntax-round-trip`

`lake exe syntax-round-trip <dump.jsonl>` holds the abstract syntax's
JSON on the two sides to one shape (`docs/design/formal-model.md`, "The
abstract syntax as JSON"): it reads the lines `ns-next-analyzer
dump-syntax` prints, decodes each line's `syntax` with the model's strict
`FromJson` -- a module's, or a code body's where the object has no
`root_class` -- and its dialect, writes the line again with the model's
`ToJson` and `Json.compress`, and compares the two byte for byte. A
refusal's line is read and written again the same way. Any line that
does not decode, or comes back different, is printed and fails the run;
the last line counts the lines, the modules, the code bodies and the
refusals read.
-/

open Lean FormalModel.Grammar

namespace SyntaxRoundTrip

/-- What one line held, decoded. -/
inductive Line where
  | module (file : String) (dialect : Dialect) (module : FormalModel.Grammar.Module)
  | codeBody (file : String) (dialect : Dialect) (body : CodeBody)
  | refusal (file : String) (rule : String)

/-- One line of the dump, decoded strictly. -/
def readLine (text : String) : Except String Line := do
  let document ← Json.parse text
  let file ← document.getObjValAs? String "file"
  match document.getObjVal? "refusal" with
  | .ok refusal => return .refusal file (← refusal.getObjValAs? String "rule")
  | .error _ =>
    let dialect ← document.getObjValAs? Dialect "dialect"
    let abstractSyntax ← document.getObjVal? "syntax"
    match abstractSyntax.getObjVal? "root_class" with
    | .ok _ => return .module file dialect (← fromJson? abstractSyntax)
    | .error _ => return .codeBody file dialect (← fromJson? abstractSyntax)

/-- The line written again as `dump-syntax` writes it. -/
def writeLine : Line → String
  | .module file dialect module =>
    (Json.mkObj [("dialect", toJson dialect), ("file", toJson file),
      ("syntax", toJson module)]).compress
  | .codeBody file dialect body =>
    (Json.mkObj [("dialect", toJson dialect), ("file", toJson file),
      ("syntax", toJson body)]).compress
  | .refusal file rule =>
    (Json.mkObj [("file", toJson file),
      ("refusal", Json.mkObj [("rule", toJson rule)])]).compress

end SyntaxRoundTrip

open SyntaxRoundTrip in
def main (arguments : List String) : IO UInt32 := do
  match arguments with
  | [dump] =>
    let lines := (← IO.FS.lines dump).filter (!·.isEmpty)
    let mut modules := 0
    let mut codeBodies := 0
    let mut refusals := 0
    let mut failures := 0
    for text in lines do
      match readLine text with
      | .error message =>
        IO.println s!"syntax-round-trip: {dump}: undecodable line: {message}"
        failures := failures + 1
      | .ok line =>
        match line with
        | .module .. => modules := modules + 1
        | .codeBody .. => codeBodies := codeBodies + 1
        | .refusal .. => refusals := refusals + 1
        let written := writeLine line
        if written != text then
          IO.println s!"syntax-round-trip: {dump}: a line comes back different:\n  read:    {text}\n  written: {written}"
          failures := failures + 1
    IO.println s!"{lines.size} lines read, {modules} modules, {codeBodies} code bodies and \
      {refusals} refusals, {failures} failures"
    return if failures == 0 && !lines.isEmpty then 0 else 1
  | _ =>
    IO.eprintln "usage: syntax-round-trip <dump.jsonl>"
    return 2
