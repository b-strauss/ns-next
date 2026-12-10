import FormalModel.Lexical.Lexer

/-!
# `lex-file`

Prints the pieces `lex` reads a file into, one a line, or the refusal
that ends them: the compiled smoke test of the lexer, and the runner by
which a long input is seen to lex without exhausting the stack.

A line is one of

- `token <kind> <start> <stop> joined` or `... alone`,
- `whitespace <start> <stop>`,
- `comment <start> <stop> metadata` or `... plain`,
- `refused <rule> <position>`, the rule as the book names it, after the
  pieces before the refusal are dropped, as `lex` drops them;

every offset a UTF-8 byte offset into the file.
-/

open FormalModel.Lexical

namespace LexFile

/-- A token kind's name, its constructor's: the last part of the name
`Repr` prints. -/
def kindName (kind : TokenKind) : String :=
  ((repr kind).pretty.splitOn ".").getLast!

/-- The line of a piece. -/
def pieceLine : Piece → String
  | .token token =>
    let joined := if token.joined then "joined" else "alone"
    s!"token {kindName token.kind} {token.start} {token.stop} {joined}"
  | .whitespace start stop => s!"whitespace {start} {stop}"
  | .comment start stop metadata =>
    s!"comment {start} {stop} {if metadata then "metadata" else "plain"}"

/-- The lines of what `lex` answers. -/
def output (result : Except Refusal (List Piece)) : String :=
  match result with
  | .ok pieces => pieces.foldl (fun text piece => text ++ pieceLine piece ++ "\n") ""
  | .error refused => s!"refused {refused.rule.identifier} {refused.position}\n"

end LexFile

def main (arguments : List String) : IO UInt32 := do
  match arguments with
  | [path] =>
    let text ← IO.FS.readFile path
    IO.print (LexFile.output (lex text))
    return 0
  | _ =>
    IO.eprintln "usage: lex-file <path>"
    return 2
