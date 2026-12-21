import Lean.Data.Json
import FormalModel.Lexical.TextDialect

/-!
# `lexer-differential`

`lake exe lexer-differential <dump.jsonl>` holds `ns-syntax`'s lexer to
the proved lexer `lex` (`docs/design/formal-model.md`, "The differential
run"). It reads the lines `ns-next-analyzer dump-tokens` prints, one JSON
document a file: the file's name, the dialect `ns-syntax` decided before
its first token, its tokens with their UTF-8 byte offsets (`"bytes":
[start, end]`, `EndOfInput` left out), its comments with their kinds,
bytes and metadata bits -- a block of `///` lines one comment a line, as
the model reads them -- and its refusals, each lexer diagnostic's rule
and byte offset. It reads the named file itself, a name relative to the
directory it runs in, reads it in the dump's dialect with `lexReading`
-- `lex`, the pieces before a refusal kept (`lexReading_result`), those
pieces proved to be lexemes read one after another from the text's
start up to where the refusal holds (`lexReading_refused`), an accepted
text's its segmentation's (`lexReading_accepted`) -- projects the pieces
onto `ns-syntax`'s tokens (`projectToRust`, which hides no token:
`lexReading_projection_covers`) and compares:

- the dialect: the dump's and the one the model's lexer decides from the
  text (`dialectOfText`);
- where the model accepts the text: every token, kind and bytes, every
  comment, kind (block or line), bytes and whether it is a metadata
  comment, and that `ns-syntax` refuses nothing;
- that every lexer diagnostic `ns-syntax` reports names its rule, the
  dump's `diagnostics` count the length of its `refusals`;
- where the model refuses it: the first refusal, by its rule's
  identifier and its byte, and the tokens and comments before it --
  each side's every one that ends at or before its first refusal. The
  model's reading ends at the first refusal; what `ns-syntax` reads
  after it is its recovery, which the book does not state. A token of
  `ns-syntax`'s that reaches past its refusal is recovery too: it
  stands for the refused text. A refusal may stand before pieces the
  model read: an interpolation the text ends in is refused at its
  string's head, and a line of a multi-line string at its start once
  the closing line is read (`RefusedAt`), so that the model's pieces
  that end past it are left out as `ns-syntax`'s are.

The model's end-of-input token is dropped before the comparison, as the
dump leaves `ns-syntax`'s out: both stand at the text's end. Each
disagreement is printed with the file, the byte and both sides -- the
model's side as its kinds by `TokenKind.name`, then the `ns-syntax` kind
they project to, `binarySelector+decimalNumber→Number [2, 4]` -- and any
disagreement fails the run; the last line counts the files, the tokens,
the comments and the refusals compared.
-/

open Lean FormalModel FormalModel.Lexical

namespace LexerDifferential

/-- What `ns-syntax` read of one file, as the dump gives it. -/
structure Dumped where
  file : String
  /-- The dialect `ns-syntax` decided before the first token, which the
  model reads the text in and compares with its own decision. -/
  dialect : Dialect
  tokens : Array (String × Nat × Nat)
  refusals : Array (String × Nat)
  /-- The comments, each its kind (`Block` or `Line`), its bytes and
  whether `ns-syntax` reads it as a metadata comment. -/
  comments : Array (String × Nat × Nat × Bool)
  /-- How many diagnostics the lexer reported, a rule or none. -/
  diagnostics : Nat

/-- A `[start, end]` pair of byte offsets. -/
def readBytes (value : Json) : Except String (Nat × Nat) := do
  let pair ← value.getArr?
  match pair.toList with
  | [start, stop] => return (← start.getNat?, ← stop.getNat?)
  | _ => throw s!"bytes are not a pair: {value.compress}"

/-- A dialect as the dump names it. -/
def readDialect (name : String) : Except String Dialect :=
  match name with
  | "Newspeak3" => .ok .newspeak3
  | "NewspeakNext" => .ok .newspeakNext
  | other => .error s!"unknown dialect {other}"

/-- A dialect's name, as the dump writes it. -/
def dialectName : Dialect → String
  | .newspeak3 => "Newspeak3"
  | .newspeakNext => "NewspeakNext"

/-- One line of the dump. -/
def readDumped (line : String) : Except String Dumped := do
  let document ← Json.parse line
  let file ← document.getObjValAs? String "file"
  let dialect ← readDialect (← document.getObjValAs? String "dialect")
  let tokens ← (← (← document.getObjVal? "tokens").getArr?).mapM fun token => do
    let kind ← token.getObjValAs? String "kind"
    let (start, stop) ← readBytes (← token.getObjVal? "bytes")
    return (kind, start, stop)
  let refusals ← (← (← document.getObjVal? "refusals").getArr?).mapM fun refusal => do
    return (← refusal.getObjValAs? String "rule", ← refusal.getObjValAs? Nat "bytes")
  let comments ← (← (← document.getObjVal? "comments").getArr?).mapM fun comment => do
    let kind ← comment.getObjValAs? String "kind"
    let (start, stop) ← readBytes (← comment.getObjVal? "bytes")
    return (kind, start, stop, ← comment.getObjValAs? Bool "metadata")
  let diagnostics ← document.getObjValAs? Nat "diagnostics"
  return { file, dialect, tokens, refusals, comments, diagnostics }

/-- A token as both sides print it. -/
def showToken (kind : String) (start stop : Nat) : String :=
  s!"{kind} [{start}, {stop}]"

/-- A projected token as the model side prints it: the model's kinds, by
`TokenKind.name`, then the `ns-syntax` kind they project to. -/
def showModelToken (modelKinds kind : String) (start stop : Nat) : String :=
  s!"{modelKinds}→{kind} [{start}, {stop}]"

/-- The model's kinds behind each projected token, `done` reversed: one
kind, or a sign's and its number's where the projection merged the two
(`Projects`), which a projected token ending past its first model
token's end shows. A loop, so that a long source needs no stack. -/
def modelKinds (done : List String) : List Token → List RustToken → List String
  | token :: next :: rest, projected :: projectedRest =>
    if projected.stop != token.stop then
      modelKinds (s!"{token.kind.name}+{next.kind.name}" :: done) rest projectedRest
    else modelKinds (token.kind.name :: done) (next :: rest) projectedRest
  | [token], _ :: _ => (token.kind.name :: done).reverse
  | _, _ => done.reverse

/-- A side's tokens and refusal, or the absence of one, as printed. -/
def showRefusal : Option (String × Nat) → String
  | some (rule, position) => s!"refused under {rule} at byte {position}"
  | none => "no refusal"

/-- The first token at which the model's and `ns-syntax`'s tokens
differ, as a line naming the byte and both sides, none when they agree. -/
def firstTokenDifference (model : List (String × String × Nat × Nat))
    (rust : List (String × Nat × Nat)) : Option String :=
  let rec walk : List (String × String × Nat × Nat) → List (String × Nat × Nat) → Option String
    | [], [] => none
    | (kinds, kind, start, stop) :: _, [] =>
      some s!"byte {start}: model {showModelToken kinds kind start stop}, ns-syntax no token"
    | [], (kind, start, stop) :: _ =>
      some s!"byte {start}: model no token, ns-syntax {showToken kind start stop}"
    | (kinds, kind, start, stop) :: modelRest, (rustKind, rustStart, rustStop) :: rustRest =>
      if kind == rustKind && start == rustStart && stop == rustStop then walk modelRest rustRest
      else
        some s!"byte {min start rustStart}: model {showModelToken kinds kind start stop}, \
          ns-syntax {showToken rustKind rustStart rustStop}"
  walk model rust

/-- A comment as both sides print it. -/
def showComment : String × Nat × Nat × Bool → String
  | (kind, start, stop, metadata) =>
    s!"{kind} comment [{start}, {stop}]{if metadata then " metadata" else ""}"

/-- The model's comments among `pieces`, each its kind -- `Block` where
it begins with `(`, `Line` where with `/`, read from the text's bytes,
which a comment's start indexes directly -- its bytes and its metadata
bit. -/
def modelComments (bytes : ByteArray) (pieces : List Piece) : List (String × Nat × Nat × Bool) :=
  pieces.filterMap fun piece =>
    match piece with
    | .comment start stop metadata =>
      some (if bytes.get! start == '('.toUInt8 then "Block" else "Line", start, stop, metadata)
    | _ => none

/-- The first comment at which the model's and `ns-syntax`'s comments
differ, in kind, bytes or metadata bit, as a line naming the byte and
both sides, none when they agree. -/
def firstCommentDifference (model rust : List (String × Nat × Nat × Bool)) : Option String :=
  let rec walk : List (String × Nat × Nat × Bool) → List (String × Nat × Nat × Bool) →
      Option String
    | [], [] => none
    | comment :: _, [] =>
      some s!"byte {comment.2.1}: model {showComment comment}, ns-syntax no comment"
    | [], comment :: _ =>
      some s!"byte {comment.2.1}: model no comment, ns-syntax {showComment comment}"
    | modelComment :: modelRest, rustComment :: rustRest =>
      if modelComment == rustComment then walk modelRest rustRest
      else
        some s!"byte {min modelComment.2.1 rustComment.2.1}: model {showComment modelComment}, \
          ns-syntax {showComment rustComment}"
  walk model rust

/-- What one file's comparison found. -/
structure Outcome where
  disagreements : List String
  tokens : Nat
  comments : Nat
  refusals : Nat

/-- One file compared. -/
def compare (dumped : Dumped) (text : String) : Outcome :=
  let reading := lexReading dumped.dialect text
  let projected := projectToRust text reading.pieces
  let model := (modelKinds [] (tokensOf reading.pieces) projected).zip projected
    |>.filter (fun (_, token) => token.kind != .endOfInput)
    |>.map fun (kinds, token) => (kinds, token.kind.name, token.start, token.stop)
  let rustRefused := dumped.refusals[0]?
  let modelRefused := reading.refused.map fun refused => (refused.rule.identifier, refused.position)
  -- Where the model refuses, only its tokens and comments that end at
  -- or before the refusal are compared, as `ns-syntax`'s are below: a
  -- refusal at an interpolated string's head or at a line of a
  -- multi-line string stands before pieces read after it.
  let model := match modelRefused with
    | some (_, position) => model.filter fun (_, _, _, stop) => stop ≤ position
    | none => model
  -- Before a refusal only the tokens `ns-syntax` read before its own
  -- first refusal are compared; a token that reaches past it -- the
  -- symbol of a refused `#'`, the string of a refused `'` -- is its
  -- recovery, as is everything after it.
  let rust := match rustRefused with
    | some (_, position) => dumped.tokens.toList.filter fun (_, _, stop) => stop ≤ position
    | none => dumped.tokens.toList
  -- The comments likewise: the model's before its refusal, `ns-syntax`'s
  -- that end at or before its first refusal.
  let rustComments := match rustRefused with
    | some (_, position) => dumped.comments.toList.filter fun (_, _, stop, _) => stop ≤ position
    | none => dumped.comments.toList
  let comments := match modelRefused with
    | some (_, position) =>
      (modelComments text.toUTF8 reading.pieces).filter fun (_, _, stop, _) => stop ≤ position
    | none => modelComments text.toUTF8 reading.pieces
  let refusalDifference :=
    if modelRefused == rustRefused then none
    else some s!"model {showRefusal modelRefused}, ns-syntax {showRefusal rustRefused}"
  -- The dump lists a diagnostic as a refusal only when it names its
  -- rule, so one without a rule would pass unseen: every lexer
  -- diagnostic must name the book's rule that refuses.
  let unnamed :=
    if dumped.diagnostics == dumped.refusals.size then none
    else some s!"ns-syntax reported {dumped.diagnostics} lexer diagnostics, \
      {dumped.refusals.size} of them under a rule"
  let modelDialect := dialectOfText text
  let dialectDifference :=
    if modelDialect == dumped.dialect then none
    else some s!"model dialect {dialectName modelDialect}, ns-syntax {dialectName dumped.dialect}"
  let disagreements :=
    [dialectDifference, firstTokenDifference model rust,
        firstCommentDifference comments rustComments,
      refusalDifference, unnamed].filterMap id
  { disagreements := disagreements.map (s!"{dumped.file}: " ++ ·),
    tokens := model.length,
    comments := comments.length,
    refusals := if modelRefused.isSome then 1 else 0 }

end LexerDifferential

open LexerDifferential in
def main (arguments : List String) : IO UInt32 := do
  match arguments with
  | [dump] =>
    let lines := (← IO.FS.lines dump).filter (!·.isEmpty)
    let mut files := 0
    let mut tokens := 0
    let mut comments := 0
    let mut refusals := 0
    let mut disagreements := 0
    for line in lines do
      match readDumped line with
      | .error message =>
        IO.eprintln s!"lexer-differential: {dump}: unreadable line: {message}"
        return 2
      | .ok dumped =>
        let text ← IO.FS.readFile dumped.file
        let outcome := compare dumped text
        for disagreement in outcome.disagreements do
          IO.println disagreement
        files := files + 1
        tokens := tokens + outcome.tokens
        comments := comments + outcome.comments
        refusals := refusals + outcome.refusals
        disagreements := disagreements + outcome.disagreements.length
    IO.println s!"{files} files, {tokens} tokens, {comments} comments and {refusals} refusals \
      compared, {disagreements} disagreements"
    return if disagreements == 0 && files > 0 then 0 else 1
  | _ =>
    IO.eprintln "usage: lexer-differential <dump.jsonl>"
    return 2
