import FormalModel.Lexical.Generate

/-!
# `generate-lexical`

`lake exe generate-lexical --random <count> --seed <seed> --exhaustive
<length> <out-dir>` writes the generated texts the differential run
compares (`docs/design/formal-model.md`, "The differential run"), each a
`.ns` file of its exact bytes:

- `random/<n>.ns`, `count` random sequences of atoms drawn from `seed`
  and printed, each of which `lex` reads back as its atoms
  (`lex_print_arranged`), and beside each its near misses,
  `random/<n>-deleted.ns`, `-doubled`, `-swapped` and `-reserved`;
- `exhaustive/<length>/<n>.ns`, every text of each length from 0 to
  `length` over the reduced alphabet, numbered in the alphabet's order.

A number is written with as many digits as the largest of its kind, so
that the files sort in their order. The same arguments write the same
files on every platform, so that a set written once and checked in is
written again and compared.
-/

open FormalModel.Lexical

namespace GenerateLexical

/-- `number` written with at least `width` digits. -/
def padded (width number : Nat) : String :=
  let digits := toString number
  String.ofList (List.replicate (width - digits.length) '0') ++ digits

/-- How many digits the largest of `count` numbers from 0 takes. -/
def widthFor (count : Nat) : Nat :=
  (toString (count - 1)).length

/-- A text written as its UTF-8 bytes, with no line ending converted. -/
def writeText (path : System.FilePath) (characters : List Char) : IO Unit :=
  IO.FS.writeBinFile path (String.ofList characters).toUTF8

/-- The arguments, read: the random count, the seed, the exhaustive
length and the directory. -/
structure Arguments where
  random : Nat
  seed : Nat
  exhaustive : Nat
  directory : System.FilePath

/-- The arguments in their one order, none where they are not. -/
def readArguments : List String → Option Arguments
  | ["--random", random, "--seed", seed, "--exhaustive", exhaustive, directory] => do
    return { random := ← random.toNat?, seed := ← seed.toNat?,
             exhaustive := ← exhaustive.toNat?, directory }
  | _ => none

/-- The random texts and their near misses, written; how many of each. -/
def writeRandom (directory : System.FilePath) (seed count : Nat) : IO (Nat × Nat) := do
  let into := directory / "random"
  IO.FS.createDirAll into
  let width := widthFor count
  let mut texts := 0
  let mut nearMisses := 0
  for (text, index) in (randomTextsFrom seed count).zipIdx do
    let name := padded width index
    writeText (into / s!"{name}.ns") (spellingOf text.sequence)
    texts := texts + 1
    for mutation in text.mutations do
      writeText (into / s!"{name}-{mutation.name}.ns") mutation.text
      nearMisses := nearMisses + 1
  return (texts, nearMisses)

/-- Every text up to `length` characters over the reduced alphabet,
written; the number of files. -/
def writeExhaustive (directory : System.FilePath) (length : Nat) : IO Nat := do
  let mut written := 0
  for textLength in List.range (length + 1) do
    let into := directory / "exhaustive" / toString textLength
    IO.FS.createDirAll into
    let count := textCount reducedAlphabet textLength
    let width := widthFor count
    for index in List.range count do
      writeText (into / s!"{padded width index}.ns") (exhaustiveText reducedAlphabet textLength index)
      written := written + 1
  return written

end GenerateLexical

open GenerateLexical in
def main (arguments : List String) : IO UInt32 := do
  match readArguments arguments with
  | some read =>
    let (texts, nearMisses) ← writeRandom read.directory read.seed read.random
    let exhaustive ← writeExhaustive read.directory read.exhaustive
    IO.println s!"{texts} random texts and {nearMisses} near misses from seed {read.seed}, \
      {exhaustive} texts up to {read.exhaustive} characters"
    return 0
  | none =>
    IO.eprintln
      "usage: generate-lexical --random <count> --seed <seed> --exhaustive <length> <out-dir>"
    return 2
