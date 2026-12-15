import FormalModel.Grammar.GenerateProofs

/-!
# `generate-syntax`

`lake exe generate-syntax --random <count> --seed <seed> --exhaustive
<length> <out-dir>` writes the generated programs the grammar's
differential run compares (`docs/design/formal-model.md`, "The
differential run"), each a `.ns` file of its exact bytes:

- `random/<n>.ns`, `count` random derivations of the grammar drawn from
  `seed` and printed, each of which the reference parser reads back as
  exactly the tree it was derived as (`parseText_print`), the first two
  holding a chain of 20,000 messages, and beside each its near misses,
  `random/<n>-deleted.ns`, `-swapped`, `-reserved` and `-header`, read
  as modules;
- `exhaustive/<frame>/<length>/<n>.ns`, every sequence of each length
  from 0 to `length` over the reduced token alphabet in each frame,
  numbered in the alphabet's order: `code-body`, read as a code body in
  each dialect, and `class-header`, `instance-side`,
  `class-header-newspeaknext` and `instance-side-newspeaknext`, read as
  modules, the last two headed by `NewspeakNext`.

A number is written with as many digits as the largest of its kind, so
that the files sort in their order. The same arguments write the same
files on every platform, so that the seed a run printed repeats it.

It fails, with a status of 1, when the generator fails or writes fewer
programs than asked -- `count` programs, `nearMissesPerProgram` near
misses each, every exhaustive sequence in every frame -- so that a seed
whose drafts never held their claim cannot leave the comparison with
the exhaustive sequences alone.
-/

open FormalModel FormalModel.Lexical FormalModel.Grammar

namespace GenerateSyntax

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

/-- What the random programs came to: the programs, their near misses,
the drafts drawn, and the programs headed by each language id and by
none. -/
structure RandomCounts where
  programs : Nat := 0
  nearMisses : Nat := 0
  drafts : Nat := 0
  newspeak3 : Nat := 0
  newspeakNext : Nat := 0
  unheaded : Nat := 0

/-- The random programs and their near misses, written; what they came
to. A generator's failure is thrown. -/
def writeRandom (directory : System.FilePath) (seed count : Nat) : IO RandomCounts := do
  let drawn ← match randomProgramsFrom seed count with
    | .ok drawn => pure drawn
    | .error message => throw (IO.userError s!"the generator failed from seed {seed}: {message}")
  let into := directory / "random"
  IO.FS.createDirAll into
  let width := widthFor count
  let mut counts : RandomCounts := {}
  for (random, index) in drawn.zipIdx do
    let name := padded width index
    let program := random.program.val
    writeText (into / s!"{name}.ns") (spellingOf program.atoms)
    let first := program.atoms.find? fun atom => atom.kind != .whitespace
    let spelling := (first.map Atom.spelling).getD []
    counts :=
      if spelling == "Newspeak3".toList then { counts with newspeak3 := counts.newspeak3 + 1 }
      else if spelling == "NewspeakNext".toList then
        { counts with newspeakNext := counts.newspeakNext + 1 }
      else { counts with unheaded := counts.unheaded + 1 }
    counts := { counts with programs := counts.programs + 1,
                            drafts := counts.drafts + random.drafts }
    for mutation in random.nearMisses do
      writeText (into / s!"{name}-{mutation.name}.ns") mutation.text
      counts := { counts with nearMisses := counts.nearMisses + 1 }
  return counts

/-- How many sequences of exactly `length` tokens the alphabet spells. -/
def sequenceCount (length : Nat) : Nat :=
  tokenAlphabet.length ^ length

/-- Every sequence up to `length` tokens over the reduced alphabet in
every frame, written; the number of files. -/
def writeExhaustive (directory : System.FilePath) (length : Nat) : IO Nat := do
  let mut written := 0
  for (frame, frameName) in ExhaustiveFrame.all do
    for sequenceLength in List.range (length + 1) do
      let into := directory / "exhaustive" / frameName / toString sequenceLength
      IO.FS.createDirAll into
      let count := sequenceCount sequenceLength
      let width := widthFor count
      for index in List.range count do
        writeText (into / s!"{padded width index}.ns") (exhaustiveProgram frame sequenceLength index)
        written := written + 1
  return written

/-- How many exhaustive files of up to `length` tokens there are, in
every frame. -/
def exhaustiveCount (length : Nat) : Nat :=
  ExhaustiveFrame.all.length *
    (List.range (length + 1)).foldl (fun total sequenceLength => total + sequenceCount sequenceLength) 0

end GenerateSyntax

open GenerateSyntax in
def main (arguments : List String) : IO UInt32 := do
  match readArguments arguments with
  | some read =>
    try
      let counts ← writeRandom read.directory read.seed read.random
      let exhaustive ← writeExhaustive read.directory read.exhaustive
      IO.println s!"{counts.programs} random programs from {counts.drafts} drafts \
        ({counts.newspeak3} headed by Newspeak3, {counts.newspeakNext} by NewspeakNext, \
        {counts.unheaded} by no language id) and {counts.nearMisses} near misses from seed \
        {read.seed}, {exhaustive} sequences up to {read.exhaustive} tokens in \
        {ExhaustiveFrame.all.length} frames"
      let asked := (read.random, read.random * nearMissesPerProgram, exhaustiveCount read.exhaustive)
      if (counts.programs, counts.nearMisses, exhaustive) == asked then
        return 0
      else
        IO.eprintln s!"generate-syntax: wrote {counts.programs} random programs, \
          {counts.nearMisses} near misses and {exhaustive} exhaustive sequences where \
          {asked.1}, {asked.2.1} and {asked.2.2} were asked"
        return 1
    catch error =>
      IO.eprintln s!"generate-syntax: {error}"
      return 1
  | none =>
    IO.eprintln
      "usage: generate-syntax --random <count> --seed <seed> --exhaustive <length> <out-dir>"
    return 2
