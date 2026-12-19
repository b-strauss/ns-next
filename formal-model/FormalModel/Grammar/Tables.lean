import FormalModel.Grammar.SiteCheck

/-!
# The literal tables, computed

The analyses over the grammar that the kernel checks (`FirstFollow.lean`,
`Lockstep.lean`, `SiteCheck.lean`) read tables written out as literals
-- `relationLookahead`, `dialectLookahead`'s and `relationFollow`'s table for each dialect and
`grammarStarts` -- since the kernel checks a literal far faster than it
runs the fixpoint iteration that finds it. The kernel checks each table
closed, which keeps it sound whatever it holds; this module computes the
least solution each literal must be, by the iteration that produced it,
and `#guard` holds every literal to it, so that a grammar change that
leaves a table sound but no longer the least fails the build here,
naming the table. The last check fails with the computed tables as the
Lean source of the literals, to be pasted over them
(`docs/design/formal-model.md`, "The literal tables").

The iterations run in Lean's interpreter as the module is built; no
proof depends on them.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Tables as arrays -/

/-- A table over the nonterminals as an array in `allNonterminals`'
order, which is the constructors' order (`allNonterminals_index`). -/
def tabulate {α : Type} (function : Nonterminal → α) : Array α :=
  (allNonterminals.map function).toArray

/-- A nonterminal's entry of a table built by `tabulate`. -/
def lookupTable {α : Type} (fallback : α) (table : Array α) (nonterminal : Nonterminal) : α :=
  table.getD nonterminal.ctorIdx fallback

/-- Iterates `step` from `initial` at most `rounds` times, stopping at
the first table `step` leaves alike. -/
def iterateTable {α : Type} [BEq α] (step : α → α) : Nat → α → α
  | 0, table => table
  | rounds + 1, table =>
    let next := step table
    if next == table then table else iterateTable step rounds next

/-- Enough rounds for every iteration below: each round that changes a
table adds a shape to an entry, and none takes more than a few dozen. -/
def tableRounds : Nat := 1000

/-- Both dialects. -/
def bothDialects : List Dialect := [.newspeak3, .newspeakNext]

/-! ## The first shapes -/

/-- The item lists a nonterminal's derivations read: its alternatives'
items and the items of its constructors at the PEG points (`pointItems`)
in either dialect. -/
def derivedItemLists (nonterminal : Nonterminal) : List (List Item) :=
  bothDialects.flatMap fun dialect =>
    (grammarTable dialect nonterminal).alternativesOf.1.map PegExpression.items ++
      pointItems dialect nonterminal

/-- One round of the first shapes: each nonterminal's lookahead from its
item lists' over the table so far. -/
def lookaheadStep (table : Array Lookahead) : Array Lookahead :=
  tabulate fun nonterminal =>
    alternativesLookahead (lookupTable ⟨0, false⟩ table) (derivedItemLists nonterminal)

/-- The least solution of the first shapes. -/
def computedLookahead : Array Lookahead :=
  iterateTable lookaheadStep tableRounds (tabulate fun _ => ⟨0, false⟩)

/-- One round of a dialect's first shapes: each nonterminal's lookahead
from that dialect's item lists over the table so far. -/
def dialectLookaheadStep (dialect : Dialect) (table : Array Lookahead) : Array Lookahead :=
  tabulate fun nonterminal =>
    alternativesLookahead (lookupTable ⟨0, false⟩ table)
      ((grammarTable dialect nonterminal).alternativesOf.1.map PegExpression.items ++
        pointItems dialect nonterminal)

/-- The least solution of a dialect's first shapes. -/
def computedDialectLookahead (dialect : Dialect) : Array Lookahead :=
  iterateTable (dialectLookaheadStep dialect) tableRounds (tabulate fun _ => ⟨0, false⟩)

/-! ## The follow -/

/-- Every place a nonterminal stands in a dialect, with its owner and the
items after it: in an alternative that is no PEG point and in a PEG
point's constructor -- the places `followClosed` checks. -/
def followPlaces (dialect : Dialect) : List (Nonterminal × Nonterminal × List Item) :=
  allNonterminals.flatMap fun owner =>
    let alternatives := (grammarTable dialect owner).alternativesOf.1
    ((List.range alternatives.length).flatMap fun index =>
        if pegPoint owner index then [] else
        match alternatives[index]? with
        | some expression => (occurrencesIn expression []).map fun place => (owner, place)
        | none => []) ++
    (pointItems dialect owner).flatMap fun items =>
      (occurrencesInItems items []).map fun place => (owner, place)

/-- One round of a dialect's follow: what each place adds to its
nonterminal's entry, over the lookahead of the items after it. -/
def followStep (dialect : Dialect) (table : Array ShapeSet) : Array ShapeSet :=
  (followPlaces dialect).foldl (fun table (owner, called, after) =>
    let lookahead := itemsLookahead (dialectLookahead dialect) after
    let added := if lookahead.nullable then lookahead.first ||| lookupTable 0 table owner
      else lookahead.first
    table.modify called.ctorIdx (· ||| added)) table

/-- The least solution of a dialect's follow, from both start symbols'
end of input. -/
def computedFollow (dialect : Dialect) : Array ShapeSet :=
  iterateTable (followStep dialect) tableRounds (tabulate fun nonterminal =>
    (if nonterminal == .compilationUnit || nonterminal == .codeBody then 2 ^ 53 else 0) |||
      seedShapes nonterminal)

/-! ## What the PEG's expressions do by their first token -/

/-- One round of the analysis of the PEG in both dialects: each
nonterminal's from its alternatives' over the table so far. -/
def startsStep (table : Array Starts) : Array Starts :=
  tabulate fun nonterminal =>
    bothDialects.foldl (fun analysis dialect =>
      analysis.or (alternativesStarts (lookupTable Starts.none table)
        (nullableNonterminals (grammarTable dialect))
        (grammarTable dialect nonterminal).alternativesOf.1))
      (lookupTable Starts.none table nonterminal)

/-- The least solution of the PEG's analysis over both dialects. -/
def computedStarts : Array Starts :=
  iterateTable startsStep tableRounds (tabulate fun _ => Starts.none)

/-! ## The literals held to the computed tables -/

/-- Whether a literal table holds the computed one's entries. -/
def tableMatches {α : Type} [BEq α] (fallback : α) (computed : Array α)
    (literal : Nonterminal → α) : Bool :=
  allNonterminals.all fun nonterminal => lookupTable fallback computed nonterminal == literal nonterminal

#guard lookaheadStep computedLookahead == computedLookahead
#guard tableMatches ⟨0, false⟩ computedLookahead relationLookahead
#guard dialectLookaheadStep .newspeak3 (computedDialectLookahead .newspeak3) ==
  computedDialectLookahead .newspeak3
#guard tableMatches ⟨0, false⟩ (computedDialectLookahead .newspeak3) relationLookaheadNewspeak3
#guard dialectLookaheadStep .newspeakNext (computedDialectLookahead .newspeakNext) ==
  computedDialectLookahead .newspeakNext
#guard tableMatches ⟨0, false⟩ (computedDialectLookahead .newspeakNext)
  relationLookaheadNewspeakNext
#guard followStep .newspeak3 (computedFollow .newspeak3) == computedFollow .newspeak3
#guard tableMatches 0 (computedFollow .newspeak3) relationFollowNewspeak3
#guard followStep .newspeakNext (computedFollow .newspeakNext) == computedFollow .newspeakNext
#guard tableMatches 0 (computedFollow .newspeakNext) relationFollowNewspeakNext
#guard startsStep computedStarts == computedStarts
#guard tableMatches Starts.none computedStarts grammarStarts

/-! ## The literals as source -/

/-- A nonterminal's constructor name. -/
def nonterminalName (nonterminal : Nonterminal) : String :=
  ((repr nonterminal).pretty.splitOn ".").getLastD ""

/-- A table's lines of Lean source, `  | .name => entry`, one a
nonterminal. -/
def tableSource {α : Type} (fallback : α) (render : α → String) (table : Array α) : List String :=
  allNonterminals.map fun nonterminal =>
    s!"  | .{nonterminalName nonterminal} => {render (lookupTable fallback table nonterminal)}"

/-- The computed tables as the source of the literals, each under the
name of the definition it replaces. -/
def tablesSource : List String :=
  ["-- relationLookahead (FirstFollow.lean)"] ++
    tableSource ⟨0, false⟩ (fun lookahead => s!"⟨{lookahead.first}, {lookahead.nullable}⟩")
      computedLookahead ++
  ["", "-- relationLookaheadNewspeak3 (FirstFollow.lean)"] ++
    tableSource ⟨0, false⟩ (fun lookahead => s!"⟨{lookahead.first}, {lookahead.nullable}⟩")
      (computedDialectLookahead .newspeak3) ++
  ["", "-- relationLookaheadNewspeakNext (FirstFollow.lean)"] ++
    tableSource ⟨0, false⟩ (fun lookahead => s!"⟨{lookahead.first}, {lookahead.nullable}⟩")
      (computedDialectLookahead .newspeakNext) ++
  ["", "-- relationFollowNewspeak3 (FirstFollow.lean)"] ++
    tableSource 0 (fun shapes => s!"{shapes}") (computedFollow .newspeak3) ++
  ["", "-- relationFollowNewspeakNext (FirstFollow.lean)"] ++
    tableSource 0 (fun shapes => s!"{shapes}") (computedFollow .newspeakNext) ++
  ["", "-- grammarStarts (Lockstep.lean)"] ++
    tableSource Starts.none (fun starts =>
      s!"⟨{starts.mayNotFail}, {starts.consumes}, {starts.throws}, {starts.mayThrow}⟩") computedStarts

/-- Whether every literal is its computed table. -/
def tablesCurrent : Bool :=
  tableMatches ⟨0, false⟩ computedLookahead relationLookahead &&
    tableMatches ⟨0, false⟩ (computedDialectLookahead .newspeak3) relationLookaheadNewspeak3 &&
    tableMatches ⟨0, false⟩ (computedDialectLookahead .newspeakNext)
      relationLookaheadNewspeakNext &&
    tableMatches 0 (computedFollow .newspeak3) relationFollowNewspeak3 &&
    tableMatches 0 (computedFollow .newspeakNext) relationFollowNewspeakNext &&
    tableMatches Starts.none computedStarts grammarStarts

/- Silent while the literals are current; otherwise the build fails
with the source that replaces them. -/
#eval show IO Unit from do
  unless tablesCurrent do
    throw (IO.userError ("the literal tables are stale; their computed source:
" ++
      "
".intercalate tablesSource))

end FormalModel.Grammar
