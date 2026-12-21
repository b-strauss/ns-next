import FormalModel.Lexical.Generate

/-!
# `generate-lexical`

`lake exe generate-lexical [--dialect <dialect>] --random <count> --seed
<seed> --exhaustive <length> <out-dir>` writes the generated texts the
differential run compares (`docs/design/formal-model.md`, "The
differential run"), each a `.ns` file of its exact bytes, in the
dialect `--dialect` names, `newspeak3` or `newspeakNext`, Newspeak3
where it is left out:

- `random/<n>.ns`, `count` random sequences of atoms drawn from `seed`
  and printed, each beginning with its dialect's header
  (`dialectHeader`) and each of which `lex` reads back as its atoms
  (`lex_print_arranged`), and beside each its near misses,
  `random/<n>-deleted.ns`, `-doubled`, `-swapped`, `-reserved`,
  `-dollar` and `-byte-order-mark`;
- `exhaustive/<length>/<n>.ns`, every text of each length from 0 to
  `length` over its dialect's reduced alphabet (`reducedAlphabetOf`)
  after its dialect's header,
  numbered in the alphabet's order.

A number is written with as many digits as the largest of its kind, so
that the files sort in their order. The same arguments write the same
files on every platform, so that the seed a run printed repeats it.

It fails, with a status of 1, when the generator fails or writes fewer
texts than asked -- `count` sequences, `mutationsPerText` near misses
each, every exhaustive text -- so that a seed whose draws failed cannot
leave the comparison with the exhaustive texts alone.
-/

open FormalModel FormalModel.Lexical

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

/-- The arguments, read: the dialect, the random count, the seed, the
exhaustive length and the directory. -/
structure Arguments where
  dialect : Dialect
  random : Nat
  seed : Nat
  exhaustive : Nat
  directory : System.FilePath

/-- A dialect as `--dialect` names it. -/
def readDialect : String → Option Dialect
  | "newspeak3" => some .newspeak3
  | "newspeakNext" => some .newspeakNext
  | _ => none

/-- The arguments in their one order, the dialect first where it is
given, none where they are not. -/
def readArguments : List String → Option Arguments
  | ["--dialect", dialect, "--random", random, "--seed", seed, "--exhaustive", exhaustive,
      directory] => do
    return { dialect := ← readDialect dialect, random := ← random.toNat?,
             seed := ← seed.toNat?, exhaustive := ← exhaustive.toNat?, directory }
  | ["--random", random, "--seed", seed, "--exhaustive", exhaustive, directory] => do
    return { dialect := .newspeak3, random := ← random.toNat?, seed := ← seed.toNat?,
             exhaustive := ← exhaustive.toNat?, directory }
  | _ => none

/-- The random texts and their near misses, written; how many of each.
A generator's failure is thrown. -/
def writeRandom (directory : System.FilePath) (dialect : Dialect) (seed count : Nat) :
    IO (Nat × Nat) := do
  let drawn ← match randomTextsFrom dialect seed count with
    | .ok drawn => pure drawn
    | .error message => throw (IO.userError s!"the generator failed from seed {seed}: {message}")
  let into := directory / "random"
  IO.FS.createDirAll into
  let width := widthFor count
  let mut texts := 0
  let mut nearMisses := 0
  for (text, index) in drawn.zipIdx do
    let name := padded width index
    writeText (into / s!"{name}.ns") (spellingOf text.sequence)
    texts := texts + 1
    for mutation in text.mutations do
      writeText (into / s!"{name}-{mutation.name}.ns") mutation.text
      nearMisses := nearMisses + 1
  return (texts, nearMisses)

/-- Every text up to `length` characters over the reduced alphabet, after
`dialect`'s header, written; the number of files. -/
def writeExhaustive (directory : System.FilePath) (dialect : Dialect) (length : Nat) :
    IO Nat := do
  let header := spellingOf (dialectHeader dialect)
  let mut written := 0
  for textLength in List.range (length + 1) do
    let into := directory / "exhaustive" / toString textLength
    IO.FS.createDirAll into
    let count := textCount (reducedAlphabetOf dialect) textLength
    let width := widthFor count
    for index in List.range count do
      writeText (into / s!"{padded width index}.ns")
        (header ++ exhaustiveText (reducedAlphabetOf dialect) textLength index)
      written := written + 1
  return written

/-- How many exhaustive texts of `dialect` of up to `length` characters
there are. -/
def exhaustiveCount (dialect : Dialect) (length : Nat) : Nat :=
  (List.range (length + 1)).foldl
    (fun total textLength => total + textCount (reducedAlphabetOf dialect) textLength) 0

end GenerateLexical

open GenerateLexical in
def main (arguments : List String) : IO UInt32 := do
  match readArguments arguments with
  | some read =>
    try
      let (texts, nearMisses) ← writeRandom read.directory read.dialect read.seed read.random
      let exhaustive ← writeExhaustive read.directory read.dialect read.exhaustive
      IO.println s!"{texts} random texts and {nearMisses} near misses from seed {read.seed}, \
        {exhaustive} texts up to {read.exhaustive} characters"
      let asked :=
        (read.random, read.random * mutationsPerText, exhaustiveCount read.dialect read.exhaustive)
      if (texts, nearMisses, exhaustive) == asked then
        return 0
      else
        IO.eprintln s!"generate-lexical: wrote {texts} random texts, {nearMisses} near misses \
          and {exhaustive} exhaustive texts where {asked.1}, {asked.2.1} and {asked.2.2} \
          were asked"
        return 1
    catch error =>
      IO.eprintln s!"generate-lexical: {error}"
      return 1
  | none =>
    IO.eprintln
      "usage: generate-lexical [--dialect newspeak3|newspeakNext] --random <count> --seed <seed> \
        --exhaustive <length> <out-dir>"
    return 2
