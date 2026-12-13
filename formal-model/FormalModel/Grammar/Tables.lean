import FormalModel.Grammar.SiteCheck
import FormalModel.Grammar.Windows

/-!
# The literal tables, computed

The analyses over the grammar that the kernel checks (`FirstFollow.lean`,
`Lockstep.lean`, `Lockstep.lean`, `SiteCheck.lean`, `Windows.lean`) read four tables written out as
literals -- `relationLookahead`, `relationFollow`, `grammarStarts` and
`grammarSummary` -- and the list of the nonterminals the site check leaves obligations at,
`residueOwners`, since the kernel checks a literal far faster than it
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
items in either dialect and the items of its constructors at the PEG
points (`pointItems`). -/
def derivedItemLists (nonterminal : Nonterminal) : List (List Item) :=
  (bothDialects.flatMap fun dialect =>
    (grammarTable dialect nonterminal).alternativesOf.1.map PegExpression.items) ++
    pointItems nonterminal

/-- One round of the first shapes: each nonterminal's lookahead from its
item lists' over the table so far. -/
def lookaheadStep (table : Array Lookahead) : Array Lookahead :=
  tabulate fun nonterminal =>
    alternativesLookahead (lookupTable ⟨0, false⟩ table) (derivedItemLists nonterminal)

/-- The least solution of the first shapes. -/
def computedLookahead : Array Lookahead :=
  iterateTable lookaheadStep tableRounds (tabulate fun _ => ⟨0, false⟩)

/-! ## The follow -/

/-- Every place a nonterminal stands, with its owner and the items after
it: in an alternative that is no PEG point, in either dialect, and in a
PEG point's constructor -- the places `followClosed` checks. -/
def followPlaces : List (Nonterminal × Nonterminal × List Item) :=
  allNonterminals.flatMap fun owner =>
    (bothDialects.flatMap fun dialect =>
      let alternatives := (grammarTable dialect owner).alternativesOf.1
      (List.range alternatives.length).flatMap fun index =>
        if pegPoint owner index then [] else
        match alternatives[index]? with
        | some expression => (occurrencesIn expression []).map fun place => (owner, place)
        | none => []) ++
    (pointItems owner).flatMap fun items =>
      (occurrencesInItems items []).map fun place => (owner, place)

/-- One round of the follow: what each place adds to its nonterminal's
entry, over the lookahead of the items after it. -/
def followStep (table : Array ShapeSet) : Array ShapeSet :=
  followPlaces.foldl (fun table (owner, called, after) =>
    let lookahead := itemsLookahead relationLookahead after
    let added := if lookahead.nullable then lookahead.first ||| lookupTable 0 table owner
      else lookahead.first
    table.modify called.ctorIdx (· ||| added)) table

/-- The least solution of the follow, from both start symbols' end of
input. -/
def computedFollow : Array ShapeSet :=
  iterateTable followStep tableRounds (tabulate fun nonterminal =>
    if nonterminal == .compilationUnit || nonterminal == .codeBody then 2 ^ 53 else 0)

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

/-! ## What the PEG's nonterminals may answer on an empty window -/

/-- One round of the summary over both dialects: each nonterminal's
answers on an empty window with no room left, over the table so far. -/
def summaryStep (table : Array Outcomes) : Array Outcomes :=
  tabulate fun nonterminal =>
    bothDialects.foldl (fun accumulated dialect =>
      accumulated.union (nodeOutcomes (fun expression =>
        evalAt (windowNodes (grammarTable dialect) (lookupTable (Outcomes.none 0) table) 0)
          expression [] 0)
        (grammarTable dialect nonterminal).alternativesOf.2 0
        (grammarTable dialect nonterminal).alternativesOf.1 true false))
      (lookupTable (Outcomes.none 0) table nonterminal)

/-- The least summary over both dialects. -/
def computedSummary : Array Outcomes :=
  iterateTable summaryStep tableRounds (tabulate fun _ => Outcomes.none 0)

/-! ## The residue's owners -/

/-- The nonterminals whose obligations the check leaves, in either
dialect, in `allNonterminals`' order. -/
def computedResidueOwners : List Nonterminal :=
  allNonterminals.filter fun owner =>
    bothDialects.any fun dialect => !(nodeResidue dialect owner).isEmpty

/-! ## The literals held to the computed tables -/

/-- Whether a literal table holds the computed one's entries. -/
def tableMatches {α : Type} [BEq α] (fallback : α) (computed : Array α)
    (literal : Nonterminal → α) : Bool :=
  allNonterminals.all fun nonterminal => lookupTable fallback computed nonterminal == literal nonterminal

#guard lookaheadStep computedLookahead == computedLookahead
#guard tableMatches ⟨0, false⟩ computedLookahead relationLookahead
#guard followStep computedFollow == computedFollow
#guard tableMatches 0 computedFollow relationFollow
#guard startsStep computedStarts == computedStarts
#guard tableMatches Starts.none computedStarts grammarStarts
#guard summaryStep computedSummary == computedSummary
#guard tableMatches (Outcomes.none 0) computedSummary grammarSummary
#guard computedResidueOwners == residueOwners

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
  ["", "-- relationFollow (FirstFollow.lean)"] ++
    tableSource 0 (fun shapes => s!"{shapes}") computedFollow ++
  ["", "-- grammarStarts (Lockstep.lean)"] ++
    tableSource Starts.none (fun starts =>
      s!"⟨{starts.mayNotFail}, {starts.consumes}, {starts.throws}, {starts.mayThrow}⟩") computedStarts ++
  ["", "-- grammarSummary (Windows.lean)"] ++
    tableSource (Outcomes.none 0) (fun outcomes =>
      s!"⟨{outcomes.fails}, {outcomes.throws}, {outcomes.reads}, {outcomes.beyond}, " ++
        s!"{outcomes.room}⟩") computedSummary ++
  ["", "-- residueOwners (SiteCheck.lean)",
    "  [" ++ ", ".intercalate (computedResidueOwners.map fun owner => "." ++ nonterminalName owner) ++
      "]"]

/-- Whether every literal is its computed table. -/
def tablesCurrent : Bool :=
  tableMatches ⟨0, false⟩ computedLookahead relationLookahead &&
    tableMatches 0 computedFollow relationFollow &&
    tableMatches Starts.none computedStarts grammarStarts &&
    tableMatches (Outcomes.none 0) computedSummary grammarSummary &&
    computedResidueOwners == residueOwners

/- Silent while the literals are current; otherwise the build fails
with the source that replaces them. -/
#eval show IO Unit from do
  unless tablesCurrent do
    throw (IO.userError ("the literal tables are stale; their computed source:
" ++
      "
".intercalate tablesSource))

end FormalModel.Grammar
