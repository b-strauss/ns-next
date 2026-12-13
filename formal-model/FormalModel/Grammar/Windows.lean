import FormalModel.Grammar.Shapes
import FormalModel.Grammar.PegTable

/-!
# What an expression of the PEG may do, by the input's first tokens

The PEG's side of the choice points' obligations
(`docs/design/formal-model.md`, "The k-token check"): what an
expression may answer -- a failure, a throw, a success reading a known
number of whole tokens, or a success whose rest the window does not
tell -- where the input's first tokens are known by their shapes
(`Window`, a set of shapes for each of the first tokens, nothing known
past its end). `evalAt` computes that over a function for the
nonterminals, and `windowNodes` supplies one: a nonterminal is read
through its alternatives while fuel lasts and the window is not empty,
and otherwise answered by a table, `summary`, which the kernel checks
closed under every production (`SummaryClosed`). One theorem,
`Evaluates.window`, proves of every evaluation that its result is one
the analysis admits (`WindowAdmits`), whatever the window's length: the
first-token analysis is its window of one token.

A level throws past the nesting limit whatever the token, so the
analysis carries `room`, a lower bound on the levels left below the
limit, and says a level read through its alternatives throws only
where no room is known. A nonterminal answered by the summary is
answered as at no room: the summary is computed so, and every level it
reaches may throw whatever room is known there, which loses precision
and no soundness.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Windows -/

/-- What is known of the input's first tokens: a set of shapes for each
of them, in order; nothing is known past the window's end. -/
abbrev Window := List ShapeSet

/-- An input fits a window: each of its first tokens has a shape of its
position's set, an input's end standing as the shape 0. -/
def Fits : Window → List GrammarToken → Prop
  | [], _ => True
  | set :: later, input => set.has (headShape input) = true ∧ Fits later input.tail

theorem Fits.drop : (window : Window) → (input : List GrammarToken) → (count : Nat) →
    Fits window input → Fits (window.drop count) (input.drop count)
  | _, _, 0, fits => fits
  | [], _, _ + 1, _ => trivial
  | _ :: later, input, count + 1, fits => by
    rw [List.drop_succ_cons, ← List.drop_tail]
    exact Fits.drop later input.tail count fits.2

theorem Fits.head {set : ShapeSet} {later : Window} {input : List GrammarToken}
    (fits : Fits (set :: later) input) : set.has (headShape input) = true := fits.1

/-! ## The shapes a terminal class reads whole, splits and surely reads -/

/-- The shapes of the reserved words, which `primary`'s name refuses. -/
def reservedShapes : ShapeSet := ShapeSet.ofList [2, 3, 4, 12, 13, 14]

/-- The shapes a terminal class reads a whole token of. -/
def terminalWhole : Terminal → ShapeSet
  | .nameButNotReserved => nameShapes ^^^ reservedShapes
  | .closingAngle => kindShapes .greaterThan
  | .expectedBar => kindShapes .bar
  | terminal => terminalStarts terminal

/-- The shapes a terminal class splits a token of (decision 28). -/
def terminalSplits : Terminal → ShapeSet
  | .closingAngle => 2 ^ 22
  | .expectedBar => kindShapes .doubleBar
  | _ => 0

/-- The shapes a terminal class reads whatever the token: the shapes
`terminalSure` tells, and every name's. -/
def terminalCertain : Terminal → ShapeSet
  | .name => nameShapes
  | .nameButNotReserved => nameShapes ^^^ reservedShapes
  | terminal => terminalSure terminal

theorem ShapeSet.has_xor (first second : ShapeSet) (shape : Nat) :
    (first ^^^ second).has shape = (first.has shape ^^ second.has shape) :=
  Nat.testBit_xor first second shape

/-- The shapes of a name's tokens are the identifiers' 1 to 16 and the
four words' with tokens of their own. -/
theorem nameShapes_has {shape : Nat} (member : nameShapes.has shape = true) :
    (1 ≤ shape ∧ shape ≤ 16) ∨ (26 ≤ shape ∧ shape ≤ 29) := by
  have small : shape < 54 ∨ 54 ≤ shape := Nat.lt_or_ge shape 54
  rcases small with small | large
  · revert member
    revert shape
    decide
  · exfalso
    have zero : nameShapes.has shape = false := by
      simp only [ShapeSet.has]
      apply Nat.testBit_lt_two_pow
      exact Nat.lt_of_lt_of_le (by decide) (Nat.pow_le_pow_right (by decide) large)
    rw [zero] at member
    cases member

/-- A token whose shape is a name's is a name. -/
theorem isName_of_shape {token : GrammarToken} (member : nameShapes.has (shapeOf token) = true) :
    TokenCondition.isName token = true := by
  have kindIs := kindOfShape_shapeOf token
  rcases nameShapes_has member with identifier | word
  · have : token.kind = .identifier := by
      rw [← kindIs]
      simp [kindOfShape, identifier.2]
    simp [TokenCondition.isName, this]
  · have small : ¬ shapeOf token ≤ 16 := by omega
    have notSelector : ¬ shapeOf token ≤ 23 := by omega
    have cases : shapeOf token = 26 ∨ shapeOf token = 27 ∨ shapeOf token = 28 ∨
        shapeOf token = 29 := by omega
    rcases cases with same | same | same | same <;>
      (rw [same] at kindIs
       simp only [kindOfShape] at kindIs
       simp [TokenCondition.isName, ← kindIs])

/-- A reserved word has a shape of `reservedShapes`. -/
theorem reservedShapes_of_reserved {token : GrammarToken}
    (reserved : TokenCondition.isReservedWord token = true) :
    reservedShapes.has (shapeOf token) = true := by
  simp only [TokenCondition.isReservedWord, Bool.and_eq_true, beq_iff_eq, Lexical.isReservedWord,
    reservedWords, List.contains_iff_mem, List.mem_cons, List.not_mem_nil, or_false] at reserved
  obtain ⟨identifier, word⟩ := reserved
  simp only [shapeOf, identifier]
  rcases word with same | same | same | same | same | same <;> rw [same] <;> decide

/-- An identifier whose shape is a reserved word's is that word. -/
theorem reserved_of_reservedShapes {token : GrammarToken} (identifier : token.kind = .identifier)
    (member : reservedShapes.has (shapeOf token) = true) :
    TokenCondition.isReservedWord token = true := by
  have shapeIs : shapeOf token = identifierShape token.text := by simp [shapeOf, identifier]
  rw [shapeIs] at member
  have listed : identifierShape token.text ∈ [2, 3, 4, 12, 13, 14] := by
    simpa [reservedShapes, ShapeSet.has_ofList] using member
  simp only [List.mem_cons, List.not_mem_nil, or_false] at listed
  have word : ∀ word ∈ spelledWords, identifierShape token.text = identifierShape word →
      token.text = word := fun word inWords same => shapeAmong_injective spelledWords 1 inWords same
  simp only [TokenCondition.isReservedWord, identifier, beq_self_eq_true, Bool.true_and,
    Lexical.isReservedWord, reservedWords]
  rcases listed with same | same | same | same | same | same
  · rw [word "outer" (by decide) same]; decide
  · rw [word "self" (by decide) same]; decide
  · rw [word "super" (by decide) same]; decide
  · rw [word "true" (by decide) same]; decide
  · rw [word "false" (by decide) same]; decide
  · rw [word "nil" (by decide) same]; decide

/-- A token a terminal class accepts whole has a shape the class reads
whole. -/
theorem terminalWhole_of_accepts {terminal : Terminal} {token : GrammarToken}
    (accepted : terminal.accepts token = true) :
    (terminalWhole terminal).has (shapeOf token) = true := by
  cases terminal with
  | nameButNotReserved =>
    simp only [Terminal.accepts, TokenCondition.isNameButNotReserved, Bool.and_eq_true,
      Bool.not_eq_true'] at accepted
    have name := terminalStarts_of_accepts (terminal := .name) (by simpa [Terminal.accepts] using
      accepted.1)
    simp only [terminalWhole, ShapeSet.has_xor]
    simp only [terminalStarts] at name
    rw [name]
    cases reserved : reservedShapes.has (shapeOf token)
    · rfl
    · exfalso
      have identifier : token.kind = .identifier := by
        rcases nameShapes_has name with small | word
        · have kindIs := kindOfShape_shapeOf token
          rw [← kindIs]
          simp [kindOfShape, small.2]
        · have inReserved : shapeOf token ∈ [2, 3, 4, 12, 13, 14] := by
            simpa [reservedShapes, ShapeSet.has_ofList] using reserved
          simp only [List.mem_cons, List.not_mem_nil, or_false] at inReserved
          omega
      rw [reserved_of_reservedShapes identifier reserved] at accepted
      cases accepted.2
  | closingAngle =>
    simp only [Terminal.accepts, beq_iff_eq] at accepted
    exact kindShapes_of_kind accepted
  | expectedBar =>
    simp only [Terminal.accepts, beq_iff_eq] at accepted
    exact kindShapes_of_kind accepted
  | kind _ | name | accessModifier | string | word _ | selector _ | selectorButNotMinus =>
    exact terminalStarts_of_accepts accepted

/-- A token a terminal class splits has a shape the class splits. -/
theorem terminalSplits_of_split {terminal : Terminal} {token first : GrammarToken}
    {more : List GrammarToken} (split : terminal.split token = some (first, more)) :
    (terminalSplits terminal).has (shapeOf token) = true := by
  cases terminal with
  | closingAngle =>
    simp only [Terminal.split] at split
    have kind := (splitClosingAngle_covers split).1
    unfold splitClosingAngle splitAfterFirst at split
    simp only [kind, beq_self_eq_true, ite_true] at split
    split at split
    · rename_i firstCharacter characters textIs
      split at split
      · rename_i isAngle
        subst isAngle
        simp only [terminalSplits, shapeOf, kind, selectorShape, textIs]
        decide
      · cases split
    · cases split
  | expectedBar =>
    simp only [Terminal.split] at split
    exact kindShapes_of_kind (splitDoubleBar_covers split).1
  | _ => simp [Terminal.split] at split

/-- A token whose shape a terminal class surely reads is accepted
whole. -/
theorem accepts_of_terminalCertain {terminal : Terminal} {token : GrammarToken}
    (certain : (terminalCertain terminal).has (shapeOf token) = true) :
    terminal.accepts token = true := by
  cases terminal with
  | name => simpa [Terminal.accepts] using isName_of_shape (by simpa [terminalCertain] using certain)
  | nameButNotReserved =>
    simp only [terminalCertain, ShapeSet.has_xor] at certain
    have name : nameShapes.has (shapeOf token) = true := by
      cases member : nameShapes.has (shapeOf token)
      · rw [member, Bool.false_xor] at certain
        rw [← member]
        exact ShapeSet.has_of_within (by decide : reservedShapes.within nameShapes = true) certain
      · rfl
    have notReserved : reservedShapes.has (shapeOf token) = false := by
      rw [name] at certain
      simpa using certain
    simp only [Terminal.accepts, TokenCondition.isNameButNotReserved, isName_of_shape name,
      Bool.true_and, Bool.not_eq_true']
    cases reserved : TokenCondition.isReservedWord token
    · rfl
    · rw [reservedShapes_of_reserved reserved] at notReserved
      cases notReserved
  | kind _ | accessModifier | string | word _ | selector _ | selectorButNotMinus | closingAngle
  | expectedBar => exact accepts_of_terminalSure certain

/-- No terminal class surely reads the input's end. -/
theorem terminalCertain_not_end (terminal : Terminal) : (terminalCertain terminal).has 0 = false := by
  cases terminal with
  | name | nameButNotReserved => decide
  | kind _ | accessModifier | string | word _ | selector _ | selectorButNotMinus | closingAngle
  | expectedBar => simp only [terminalCertain]; exact terminalSure_not_end _

/-- What a terminal read at a position tells of its input: a token read
whole, of a shape the class reads whole, leaves the input's tail; a
split one has a shape the class splits. -/
theorem readAt_window {tokens : Array GrammarToken} {terminal : Terminal} {position rest : Position}
    {token : GrammarToken} (read : readAt tokens terminal position = some (token, rest)) :
    ((terminalWhole terminal).has (headShape (position.input tokens)) = true ∧
        rest.input tokens = (position.input tokens).tail) ∨
      (terminalSplits terminal).has (headShape (position.input tokens)) = true := by
  unfold readAt at read
  cases found : position.next tokens with
  | none => simp [found] at read
  | some next =>
    obtain ⟨first, later⟩ := next
    rw [Position.next_input found, headShape]
    simp only [found] at read
    split at read
    · rename_i accepted
      simp only [Option.some.injEq, Prod.mk.injEq] at read
      obtain ⟨rfl, rfl⟩ := read
      exact .inl ⟨terminalWhole_of_accepts accepted, rfl⟩
    · split at read
      · rename_i split
        exact .inr (terminalSplits_of_split split)
      · cases read

/-- A terminal class reads a token of a shape it surely reads. -/
theorem readAt_of_terminalCertain {tokens : Array GrammarToken} {terminal : Terminal}
    {position : Position}
    (certain : (terminalCertain terminal).has (headShape (position.input tokens)) = true) :
    ∃ token rest, readAt tokens terminal position = some (token, rest) := by
  unfold readAt
  cases found : position.next tokens with
  | none =>
    rw [Position.next_none found, headShape, terminalCertain_not_end] at certain
    cases certain
  | some next =>
    obtain ⟨first, later⟩ := next
    rw [Position.next_input found, headShape] at certain
    exact ⟨first, later, by simp [accepts_of_terminalCertain certain]⟩

/-! ## Outcomes -/

/-- What an expression may answer: a failure, a throw, a success
reading exactly the first `j` whole tokens for each bit `j` of `reads`,
or a success whose rest the window does not tell (`beyond`); every
success leaving at least `room` levels below the limit. -/
structure Outcomes where
  fails : Bool
  throws : Bool
  reads : Nat
  beyond : Bool
  room : Nat
  deriving DecidableEq, Repr

/-- No answer at all. -/
def Outcomes.none (room : Nat) : Outcomes := ⟨false, false, 0, false, room⟩

/-- A failure only. -/
def Outcomes.failure (room : Nat) : Outcomes := ⟨true, false, 0, false, room⟩

/-- A success that reads nothing. -/
def Outcomes.stays (room : Nat) : Outcomes := ⟨false, false, 1, false, room⟩

/-- Either's answers. -/
def Outcomes.union (one other : Outcomes) : Outcomes :=
  ⟨one.fails || other.fails, one.throws || other.throws, one.reads ||| other.reads,
    one.beyond || other.beyond, min one.room other.room⟩

/-- Whether any success may be answered. -/
def Outcomes.succeeds (outcomes : Outcomes) : Bool := outcomes.reads != 0 || outcomes.beyond

/-- The successes alone. -/
def Outcomes.successes (outcomes : Outcomes) : Outcomes :=
  ⟨false, false, outcomes.reads, outcomes.beyond, outcomes.room⟩

/-- The answers with every success's rest untold. -/
def Outcomes.toBeyond (outcomes : Outcomes) : Outcomes :=
  ⟨outcomes.fails, outcomes.throws, 0, outcomes.succeeds, outcomes.room⟩

/-- The answers after one more whole token read before them. -/
def Outcomes.shift (outcomes : Outcomes) : Outcomes :=
  ⟨outcomes.fails, outcomes.throws, outcomes.reads * 2, outcomes.beyond, outcomes.room⟩

/-- Whether one set of answers holds no answer the other does not, the
room aside. -/
def Outcomes.within (one other : Outcomes) : Bool :=
  (!one.fails || other.fails) && (!one.throws || other.throws) &&
    (one.reads ||| other.reads == other.reads) && (!one.beyond || other.beyond)

/-! ## The analysis -/

/-- A terminal's answers. -/
def terminalOutcomes (terminal : Terminal) : Window → Nat → Outcomes
  | [], room => ⟨true, false, 0, true, room⟩
  | set :: _, room =>
    ⟨!(set.within (terminalCertain terminal)), false,
      if set.disjoint (terminalWhole terminal) then 0 else 2,
      !(set.disjoint (terminalSplits terminal)), room⟩

/-- What `later` answers after each success that read `j` whole tokens,
for the bits `j` of `bits`, on the window those tokens leave. -/
def collect (later : Window → Outcomes) (room : Nat) : Nat → Window → Outcomes
  | bits, [] =>
    (if bits % 2 = 1 then later [] else Outcomes.none room).union
      (if bits / 2 = 0 then Outcomes.none room else (later []).toBeyond)
  | bits, set :: rest =>
    (if bits % 2 = 1 then later (set :: rest) else Outcomes.none room).union
      (collect later room (bits / 2) rest).shift

/-- A repetition's answers from a window, its expression's analysis
`inner`, `count` rounds before what is known runs out. -/
def starLoop (inner : Window → Nat → Outcomes) : Nat → Window → Nat → Outcomes
  | 0, _, _ => ⟨false, (inner [] 0).throws, 1, true, 0⟩
  | count + 1, window, room =>
    let outcomes := inner window room
    if window.isEmpty && outcomes.room == room then ⟨false, outcomes.throws, 1, true, room⟩
    else
      (⟨false, outcomes.throws, 1, false, room⟩ : Outcomes).union
        ((collect (fun rest => starLoop inner count rest outcomes.room) outcomes.room
          (outcomes.reads / 2 * 2) window).union
          (if outcomes.beyond then (starLoop inner count [] outcomes.room).toBeyond
            else Outcomes.none room))

/-- What a repetition answers after its expression's first success. -/
def repeatAfter (inner : Window → Nat → Outcomes) (first : Outcomes) (window : Window)
    (room : Nat) : Outcomes :=
  (collect (fun rest => starLoop inner (window.length + 2) rest first.room) first.room
    (first.reads / 2 * 2) window).union
    (if first.beyond then (starLoop inner (window.length + 2) [] first.room).toBeyond
      else Outcomes.none room)

mutual

/-- An expression's answers on a window with `room` levels left, given
each nonterminal's (`nodes`). -/
def evalAt (nodes : Nonterminal → Window → Nat → Outcomes) :
    PegExpression → Window → Nat → Outcomes
  | .terminal terminal, window, room => terminalOutcomes terminal window room
  | .nonterminal called, window, room => nodes called window room
  | .sequence parts, window, room => evalSequence nodes parts window room
  | .choice alternatives, window, room => evalChoice nodes alternatives window room
  | .labeledChoice alternatives, window, room => evalLabeled nodes alternatives true false window room
  | .star inner, window, room =>
    starLoop (fun rest innerRoom => evalAt nodes inner rest innerRoom) (window.length + 2) window room
  | .plus inner, window, room =>
    let first := evalAt nodes inner window room
    first.union (repeatAfter (fun rest innerRoom => evalAt nodes inner rest innerRoom) first window
      room)
  | .optional inner, window, room =>
    let outcomes := evalAt nodes inner window room
    (⟨false, outcomes.throws, outcomes.reads, outcomes.beyond, outcomes.room⟩ : Outcomes).union
      (if outcomes.fails then Outcomes.stays room else Outcomes.none room)
  | .notFollowedBy inner, window, room =>
    let outcomes := evalAt nodes inner window room
    ⟨outcomes.succeeds, outcomes.throws, if outcomes.fails then 1 else 0, false, room⟩
  | .followedBy inner, window, room =>
    let outcomes := evalAt nodes inner window room
    ⟨outcomes.fails, outcomes.throws, if outcomes.succeeds then 1 else 0, false, room⟩
  | .throwing inner _, window, room =>
    let outcomes := evalAt nodes inner window room
    ⟨false, outcomes.fails || outcomes.throws, outcomes.reads, outcomes.beyond, outcomes.room⟩
  | .touching inner, window, room => (evalAt nodes inner window room).union (Outcomes.failure room)
  | .level inner, window, room =>
    match room with
    | 0 =>
      let outcomes := evalAt nodes inner window 0
      ⟨outcomes.fails, true, outcomes.reads, outcomes.beyond, 0⟩
    | inside + 1 =>
      let outcomes := evalAt nodes inner window inside
      ⟨outcomes.fails, outcomes.throws, outcomes.reads, outcomes.beyond, inside + 1⟩
  | .opensLevel inner, window, room =>
    let outcomes := evalAt nodes inner window room
    ⟨outcomes.fails, outcomes.throws || (outcomes.succeeds && outcomes.room == 0), outcomes.reads,
      outcomes.beyond, outcomes.room - 1⟩

/-- A sequence's answers: its first part's failures and throws, and the
rest's after each of its first part's successes. -/
def evalSequence (nodes : Nonterminal → Window → Nat → Outcomes) :
    List PegExpression → Window → Nat → Outcomes
  | [], _, room => Outcomes.stays room
  | part :: parts, window, room =>
    let first := evalAt nodes part window room
    (⟨first.fails, first.throws, 0, false, room⟩ : Outcomes).union
      ((collect (fun rest => evalSequence nodes parts rest first.room) first.room first.reads
        window).union
        (if first.beyond then (evalSequence nodes parts [] first.room).toBeyond
          else Outcomes.none room))

/-- A plain choice's answers: each alternative's but its failure, the
later ones' where it may fail. -/
def evalChoice (nodes : Nonterminal → Window → Nat → Outcomes) :
    List PegExpression → Window → Nat → Outcomes
  | [], _, room => Outcomes.failure room
  | alternative :: alternatives, window, room =>
    let outcomes := evalAt nodes alternative window room
    (⟨false, outcomes.throws, outcomes.reads, outcomes.beyond, outcomes.room⟩ : Outcomes).union
      (if outcomes.fails then evalChoice nodes alternatives window room else Outcomes.none room)

/-- A labeled choice's answers: each alternative's successes, the later
ones' where it may fail or throw; at the end a failure where every one
before may have failed (`clean`), a throw where one may have thrown
(`held`). -/
def evalLabeled (nodes : Nonterminal → Window → Nat → Outcomes) :
    List PegExpression → Bool → Bool → Window → Nat → Outcomes
  | [], clean, held, _, room => ⟨clean, held, 0, false, room⟩
  | alternative :: alternatives, clean, held, window, room =>
    if clean || held then
      let outcomes := evalAt nodes alternative window room
      outcomes.successes.union
        (evalLabeled nodes alternatives (clean && outcomes.fails) (held || outcomes.throws) window
          room)
    else Outcomes.none room

end

/-- A nonterminal's answers through its alternatives, each one's
analysis `evaluate`: their successes, at the depth the nonterminal was
entered at, and its failure or throw as the book's choice hands a
failed alternative on (`afterFailure`). -/
def nodeOutcomes (evaluate : PegExpression → Outcomes) (labeled : Bool) (room : Nat) :
    List PegExpression → Bool → Bool → Outcomes
  | [], _, held => ⟨true, held, 0, false, room⟩
  | [expression], clean, held =>
    let outcomes := evaluate expression
    (⟨false, false, outcomes.reads, outcomes.beyond, room⟩ : Outcomes).union
      (if labeled then ⟨clean && outcomes.fails, held || outcomes.throws, 0, false, room⟩
       else ⟨outcomes.fails, outcomes.throws, 0, false, room⟩)
  | expression :: alternatives, clean, held =>
    let outcomes := evaluate expression
    (⟨false, false, outcomes.reads, outcomes.beyond, room⟩ : Outcomes).union
      (if labeled then
        (if clean || held then
          nodeOutcomes evaluate labeled room alternatives (clean && outcomes.fails)
            (held || outcomes.throws)
        else Outcomes.none room)
      else (⟨false, outcomes.throws, 0, false, room⟩ : Outcomes).union
        (if outcomes.fails then nodeOutcomes evaluate labeled room alternatives clean held
          else Outcomes.none room))

/-- Each nonterminal's answers: through its alternatives while `fuel`
lasts and the window is not empty, and otherwise `summary`'s. -/
def windowNodes (table : Nonterminal → PegExpression) (summary : Nonterminal → Outcomes) :
    Nat → Nonterminal → Window → Nat → Outcomes
  | 0, nonterminal, _, room => { summary nonterminal with room := room }
  | _ + 1, nonterminal, [], room => { summary nonterminal with room := room }
  | fuel + 1, nonterminal, set :: rest, room =>
    nodeOutcomes (fun expression => evalAt (windowNodes table summary fuel) expression (set :: rest)
      room) (table nonterminal).alternativesOf.2 room (table nonterminal).alternativesOf.1 true false

/-- What `summary` must be: each nonterminal's answers on an empty
window within its own, the alternatives read with `summary` for the
nonterminals they call. -/
def SummaryClosed (table : Nonterminal → PegExpression) (summary : Nonterminal → Outcomes) : Prop :=
  ∀ nonterminal,
    (nodeOutcomes (fun expression => evalAt (windowNodes table summary 0) expression [] 0)
      (table nonterminal).alternativesOf.2 0 (table nonterminal).alternativesOf.1 true false).within
      (summary nonterminal) = true

/-! ## What the answers admit -/

theorem Nat.testBit_mul_two_succ (bits index : Nat) :
    (bits * 2).testBit (index + 1) = bits.testBit index := by
  rw [← Nat.testBit_div_two, Nat.mul_div_cancel _ (by decide)]

theorem Nat.testBit_mul_two_zero (bits : Nat) : (bits * 2).testBit 0 = false := by
  simp [Nat.testBit_zero, Nat.mul_mod_left]

theorem Nat.testBit_halved_succ (bits index : Nat) :
    (bits / 2 * 2).testBit (index + 1) = bits.testBit (index + 1) := by
  rw [Nat.testBit_mul_two_succ, Nat.testBit_div_two]

/-- A result the answers admit, the expression having started at
`input`: a failure or a throw they may answer, or a success leaving the
room they promise, reading a count of whole tokens they name or
leaving a rest they do not tell. -/
def WindowAdmits (tokens : Array GrammarToken) (outcomes : Outcomes) (input : List GrammarToken) :
    Result → Prop
  | .failure => outcomes.fails = true
  | .thrown _ => outcomes.throws = true
  | .success _ rest newDepth => newDepth + outcomes.room ≤ nestingLimit ∧
      (outcomes.beyond = true ∨
        ∃ count, outcomes.reads.testBit count = true ∧ rest.input tokens = input.drop count)

section Admitting

variable {tokens : Array GrammarToken}

theorem WindowAdmits.union_left {one other : Outcomes} {input : List GrammarToken} {result : Result}
    (admitted : WindowAdmits tokens one input result) : WindowAdmits tokens (one.union other) input result := by
  cases result with
  | failure => simp_all [WindowAdmits, Outcomes.union]
  | thrown => simp_all [WindowAdmits, Outcomes.union]
  | success children rest newDepth =>
    obtain ⟨roomy, told⟩ := admitted
    refine ⟨by simp only [Outcomes.union]; omega, ?_⟩
    rcases told with beyond | ⟨count, bit, restIs⟩
    · exact .inl (by simp [Outcomes.union, beyond])
    · exact .inr ⟨count, by simp [Outcomes.union, Nat.testBit_or, bit], restIs⟩

theorem WindowAdmits.union_right {one other : Outcomes} {input : List GrammarToken} {result : Result}
    (admitted : WindowAdmits tokens other input result) : WindowAdmits tokens (one.union other) input result := by
  cases result with
  | failure => simp_all [WindowAdmits, Outcomes.union]
  | thrown => simp_all [WindowAdmits, Outcomes.union]
  | success children rest newDepth =>
    obtain ⟨roomy, told⟩ := admitted
    refine ⟨by simp only [Outcomes.union]; omega, ?_⟩
    rcases told with beyond | ⟨count, bit, restIs⟩
    · exact .inl (by simp [Outcomes.union, beyond])
    · exact .inr ⟨count, by simp [Outcomes.union, Nat.testBit_or, bit], restIs⟩

/-- A success admitted somewhere is one with a rest the window does not
tell. -/
theorem WindowAdmits.toBeyond {outcomes : Outcomes} {somewhere input : List GrammarToken}
    {result : Result} (admitted : WindowAdmits tokens outcomes somewhere result) :
    WindowAdmits tokens outcomes.toBeyond input result := by
  cases result with
  | failure => simpa [WindowAdmits, Outcomes.toBeyond] using admitted
  | thrown => simpa [WindowAdmits, Outcomes.toBeyond] using admitted
  | success children rest newDepth =>
    obtain ⟨roomy, told⟩ := admitted
    refine ⟨by simpa [Outcomes.toBeyond] using roomy, .inl ?_⟩
    simp only [Outcomes.toBeyond, Outcomes.succeeds, Bool.or_eq_true, bne_iff_ne, ne_eq]
    rcases told with beyond | ⟨count, bit, _⟩
    · exact .inr beyond
    · refine .inl fun zero => ?_
      rw [zero, Nat.zero_testBit] at bit
      cases bit

/-- A result admitted after the input's first token is admitted, one
whole token more read, at the input. -/
theorem WindowAdmits.shift {outcomes : Outcomes} {input : List GrammarToken} {result : Result}
    (admitted : WindowAdmits tokens outcomes input.tail result) :
    WindowAdmits tokens outcomes.shift input result := by
  cases result with
  | failure => simpa [WindowAdmits, Outcomes.shift] using admitted
  | thrown => simpa [WindowAdmits, Outcomes.shift] using admitted
  | success children rest newDepth =>
    obtain ⟨roomy, told⟩ := admitted
    refine ⟨by simpa [Outcomes.shift] using roomy, ?_⟩
    rcases told with beyond | ⟨count, bit, restIs⟩
    · exact .inl (by simpa [Outcomes.shift] using beyond)
    · refine .inr ⟨count + 1, by simpa [Outcomes.shift, Nat.testBit_mul_two_succ] using bit, ?_⟩
      rw [restIs, List.drop_tail]

/-- What `collect` gathers admits what `later` admits after a success
that read one of its counts of whole tokens. -/
theorem collect_admits {later : Window → Outcomes} {room : Nat} :
    (bits : Nat) → (window : Window) → (input : List GrammarToken) → (count : Nat) →
      {result : Result} → bits.testBit count = true → Fits window input →
      WindowAdmits tokens (later (window.drop count)) (input.drop count) result →
      WindowAdmits tokens (collect later room bits window) input result
  | bits, [], input, 0, _, bit, _, admitted => by
    simp only [collect]
    have odd : bits % 2 = 1 := by simpa [Nat.testBit_zero] using bit
    simp only [odd, ite_true]
    exact WindowAdmits.union_left (by simpa using admitted)
  | bits, [], input, count + 1, _, bit, _, admitted => by
    simp only [collect]
    have nonzero : ¬ bits / 2 = 0 := by
      intro zero
      rw [← Nat.testBit_div_two, zero, Nat.zero_testBit] at bit
      cases bit
    simp only [nonzero, ite_false]
    exact WindowAdmits.union_right (WindowAdmits.toBeyond (by simpa using admitted))
  | bits, set :: rest, input, 0, _, bit, _, admitted => by
    simp only [collect]
    have odd : bits % 2 = 1 := by simpa [Nat.testBit_zero] using bit
    simp only [odd, ite_true]
    exact WindowAdmits.union_left (by simpa using admitted)
  | bits, set :: rest, input, count + 1, _, bit, fits, admitted => by
    simp only [collect]
    refine WindowAdmits.union_right (WindowAdmits.shift ?_)
    refine collect_admits (bits / 2) rest input.tail count (by rwa [Nat.testBit_div_two]) fits.2 ?_
    simpa [List.drop_tail] using admitted

/-- Answers within others admit, at a room the result leaves, what the
first admit. -/
theorem WindowAdmits.of_within {one other : Outcomes} {room : Nat} {input : List GrammarToken}
    {result : Result} (admitted : WindowAdmits tokens one input result)
    (within : one.within other = true)
    (roomy : ∀ children rest newDepth, result = .success children rest newDepth →
      newDepth + room ≤ nestingLimit) :
    WindowAdmits tokens { other with room := room } input result := by
  simp only [Outcomes.within, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true',
    beq_iff_eq] at within
  obtain ⟨⟨⟨fails, throws⟩, reads⟩, beyond⟩ := within
  cases result with
  | failure =>
    simp only [WindowAdmits] at admitted ⊢
    rcases fails with notOne | yes
    · rw [admitted] at notOne; cases notOne
    · exact yes
  | thrown =>
    simp only [WindowAdmits] at admitted ⊢
    rcases throws with notOne | yes
    · rw [admitted] at notOne; cases notOne
    · exact yes
  | success children rest newDepth =>
    obtain ⟨_, told⟩ := admitted
    refine ⟨roomy _ _ _ rfl, ?_⟩
    rcases told with isBeyond | ⟨count, bit, restIs⟩
    · rcases beyond with notOne | yes
      · rw [isBeyond] at notOne; cases notOne
      · exact .inl yes
    · refine .inr ⟨count, ?_, restIs⟩
      rw [← reads, Nat.testBit_or, bit, Bool.true_or]

end Admitting

/-! ## Every evaluation is one the analysis admits -/

theorem ShapeSet.disjoint_false {first second : ShapeSet} {shape : Nat}
    (inFirst : first.has shape = true) (inSecond : second.has shape = true) :
    first.disjoint second = false := by
  cases disjoint : first.disjoint second
  · rfl
  · rw [ShapeSet.not_has_of_disjoint disjoint inSecond] at inFirst
    cases inFirst

theorem WindowAdmits.succeeds {tokens : Array GrammarToken} {outcomes : Outcomes}
    {input : List GrammarToken} {children : List DerivationTree} {rest : Position} {newDepth : Nat}
    (admitted : WindowAdmits tokens outcomes input (.success children rest newDepth)) :
    outcomes.succeeds = true := by
  obtain ⟨_, told⟩ := admitted
  simp only [Outcomes.succeeds, Bool.or_eq_true, bne_iff_ne, ne_eq]
  rcases told with beyond | ⟨count, bit, _⟩
  · exact .inr beyond
  · refine .inl fun zero => ?_
    rw [zero, Nat.zero_testBit] at bit
    cases bit

/-- Answers that do not tell a success's rest admit a result wherever
the expression started. -/
theorem WindowAdmits.anywhere {tokens : Array GrammarToken} {outcomes : Outcomes}
    {input other : List GrammarToken} {result : Result} (beyond : outcomes.beyond = true)
    (admitted : WindowAdmits tokens outcomes input result) :
    WindowAdmits tokens outcomes other result := by
  cases result with
  | failure => exact admitted
  | thrown => exact admitted
  | success => exact ⟨admitted.1, .inl beyond⟩

/-- A success admitted by an alternative's answers is admitted, at the
depth its nonterminal was entered at, by the answers that keep its
successes. -/
theorem WindowAdmits.success_at {tokens : Array GrammarToken} {outcomes : Outcomes}
    {input : List GrammarToken} {children others : List DerivationTree} {rest : Position}
    {newDepth depth room : Nat}
    (admitted : WindowAdmits tokens outcomes input (.success children rest newDepth))
    (roomy : depth + room ≤ nestingLimit) :
    WindowAdmits tokens ⟨false, false, outcomes.reads, outcomes.beyond, room⟩ input
      (.success others rest depth) :=
  ⟨roomy, admitted.2⟩

theorem Result.failed_cases {result : Result} {failed : Option RefusalRule}
    (notRead : result.failed = some failed) :
    (result = .failure ∧ failed = none) ∨ ∃ rule, result = .thrown rule ∧ failed = some rule := by
  cases result with
  | success => simp [Result.failed] at notRead
  | failure => simp_all [Result.failed]
  | thrown rule => simp_all [Result.failed]

/-- What a failed result's admission says: a plain failure that its
answers may fail, a throw that they may throw. -/
theorem WindowAdmits.of_failed {tokens : Array GrammarToken} {outcomes : Outcomes}
    {input : List GrammarToken} {result : Result} {failed : Option RefusalRule}
    (admitted : WindowAdmits tokens outcomes input result) (notRead : result.failed = some failed) :
    (failed = none → outcomes.fails = true) ∧ (failed ≠ none → outcomes.throws = true) := by
  rcases Result.failed_cases notRead with ⟨rfl, rfl⟩ | ⟨rule, rfl, rfl⟩
  · exact ⟨fun _ => admitted, fun impossible => absurd rfl impossible⟩
  · exact ⟨fun impossible => (by cases impossible), fun _ => admitted⟩

section Soundness

variable {table : Nonterminal → PegExpression} {summary : Nonterminal → Outcomes}
  {tokens : Array GrammarToken}

mutual

/-- Every evaluation's result is one its expression's analysis admits,
on any window the input fits and with any room the depth leaves. -/
theorem Evaluates.window (closed : SummaryClosed table summary) {expression : PegExpression}
    {position : Position} {depth : Nat} {result : Result}
    (evaluated : Evaluates table tokens expression position depth result) (fuel : Nat)
    (window : Window) (room : Nat) (fits : Fits window (position.input tokens))
    (roomy : depth + room ≤ nestingLimit) :
    WindowAdmits tokens (evalAt (windowNodes table summary fuel) expression window room)
      (position.input tokens) result :=
  match expression, result, evaluated with
  | .terminal terminal, _, .terminal read => by
    cases window with
    | nil => exact ⟨by simpa [evalAt, terminalOutcomes] using roomy, .inl rfl⟩
    | cons set later =>
      refine ⟨by simpa [evalAt, terminalOutcomes] using roomy, ?_⟩
      rcases readAt_window read with ⟨whole, restIs⟩ | split
      · refine .inr ⟨1, ?_, by rw [restIs, List.drop_one]⟩
        simp [evalAt, terminalOutcomes, ShapeSet.disjoint_false fits.1 whole] <;> decide
      · exact .inl (by simp [evalAt, terminalOutcomes, ShapeSet.disjoint_false fits.1 split])
  | .terminal terminal, _, .terminalFails unread => by
    cases window with
    | nil => rfl
    | cons set later =>
      simp only [WindowAdmits, evalAt, terminalOutcomes, Bool.not_eq_true']
      cases within : set.within (terminalCertain terminal)
      · rfl
      · obtain ⟨_, _, read⟩ := readAt_of_terminalCertain (tokens := tokens) (position := position)
          (ShapeSet.has_of_within within fits.1)
        rw [unread] at read
        cases read
  | .nonterminal called, _, .nonterminal (result := nodeResult) node => by
    have fallback : WindowAdmits tokens { summary called with room := room }
        (position.input tokens) (nodeResult.lift depth) := by
      have inner := EvaluatesAlternatives.window closed node 0 [] 0 trivial (by omega) true false
        (fun _ => rfl) (fun notNone => absurd rfl notNone)
      simp only [List.drop_zero] at inner
      refine WindowAdmits.of_within inner (closed called) ?_
      intro children rest newDepth isSuccess
      cases nodeResult <;> simp only [NodeResult.lift, Result.success.injEq, reduceCtorEq]
        at isSuccess
      obtain ⟨-, -, rfl⟩ := isSuccess
      exact roomy
    cases fuel with
    | zero => exact fallback
    | succ fuel =>
      cases window with
      | nil => exact fallback
      | cons set later =>
        have inner := EvaluatesAlternatives.window closed node fuel (set :: later) room fits roomy
          true false (fun _ => rfl) (fun notNone => absurd rfl notNone)
        simpa only [evalAt, windowNodes, List.drop_zero] using inner
  | .sequence _, _, .sequence evaluated => by
    simpa only [evalAt] using EvaluatesSequence.window closed evaluated fuel window room fits roomy
  | .choice _, _, .choice evaluated => by
    simpa only [evalAt] using EvaluatesChoice.window closed evaluated fuel window room fits roomy
  | .labeledChoice _, _, .labeledChoice evaluated => by
    simpa only [evalAt] using EvaluatesLabeled.window closed evaluated fuel window room fits roomy
      true false (fun _ => rfl) (fun notNone => absurd rfl notNone)
  | .star _, _, .star evaluated => by
    simpa only [evalAt] using
      EvaluatesStar.window closed evaluated fuel (window.length + 2) window room fits roomy
  | .plus inner, _, .plusMore (rest := rest) first consumed more => by
    have firstAdmitted := Evaluates.window closed first fuel window room fits roomy
    simp only [evalAt]
    refine WindowAdmits.union_right ?_
    obtain ⟨restRoomy, told⟩ := firstAdmitted
    simp only [repeatAfter]
    rcases told with beyond | ⟨count, bit, restIs⟩
    · refine WindowAdmits.union_right ?_
      simp only [beyond, ite_true]
      exact WindowAdmits.toBeyond
        (EvaluatesStar.window closed more fuel (window.length + 2) [] _ trivial restRoomy)
    · refine WindowAdmits.union_left ?_
      cases count with
      | zero =>
        rw [List.drop_zero] at restIs
        simp only [weightAt, restIs] at consumed
        omega
      | succ count =>
        refine collect_admits _ window _ (count + 1) (by rwa [Nat.testBit_halved_succ]) fits ?_
        have again := EvaluatesStar.window closed more fuel (window.length + 2)
          (window.drop (count + 1)) _ (restIs ▸ Fits.drop _ _ _ fits) restRoomy
        rwa [restIs] at again
  | .plus inner, _, .plusOnce first _ =>
    WindowAdmits.union_left (Evaluates.window closed first fuel window room fits roomy)
  | .plus inner, _, .plusFails first _ =>
    WindowAdmits.union_left (Evaluates.window closed first fuel window room fits roomy)
  | .optional inner, _, .optional (result := innerResult) evaluated => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    simp only [evalAt]
    cases innerResult with
    | failure =>
      refine WindowAdmits.union_right ?_
      simp only [WindowAdmits] at admitted
      simp only [optionalResult, admitted, ite_true]
      exact ⟨by simpa [Outcomes.stays] using roomy, .inr ⟨0, by simp [Outcomes.stays], rfl⟩⟩
    | success children rest newDepth => exact WindowAdmits.union_left admitted
    | thrown rule => exact WindowAdmits.union_left admitted
  | .notFollowedBy inner, _, .notFollowedBy (result := innerResult) evaluated => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    simp only [evalAt]
    cases innerResult with
    | failure =>
      simp only [WindowAdmits] at admitted
      simp only [notFollowedByResult, WindowAdmits, admitted, ite_true]
      exact ⟨roomy, .inr ⟨0, rfl, rfl⟩⟩
    | success children rest newDepth =>
      simp only [notFollowedByResult, WindowAdmits]
      exact admitted.succeeds
    | thrown rule => exact admitted
  | .followedBy inner, _, .followedBy (result := innerResult) evaluated => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    simp only [evalAt]
    cases innerResult with
    | failure => exact admitted
    | success children rest newDepth =>
      simp only [followedByResult, WindowAdmits, admitted.succeeds, ite_true]
      exact ⟨roomy, .inr ⟨0, rfl, rfl⟩⟩
    | thrown rule => exact admitted
  | .throwing inner _, _, .throwing (result := innerResult) evaluated => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    simp only [evalAt]
    cases innerResult with
    | failure =>
      simp only [WindowAdmits] at admitted
      simp [throwingResult, WindowAdmits, admitted]
    | success children rest newDepth => exact admitted
    | thrown rule =>
      simp only [WindowAdmits] at admitted
      simp [throwingResult, WindowAdmits, admitted]
  | .touching inner, _, .touching _ evaluated => by
    simp only [evalAt]
    exact WindowAdmits.union_left (Evaluates.window closed evaluated fuel window room fits roomy)
  | .touching inner, _, .touchingFails _ => by
    simp only [evalAt]
    exact WindowAdmits.union_right rfl
  | .level inner, _, .levelTooDeep deep => by
    have noRoom : room = 0 := by omega
    subst noRoom
    simp [evalAt, WindowAdmits]
  | .level inner, _, .level (result := innerResult) within evaluated => by
    cases room with
    | zero =>
      have admitted := Evaluates.window closed evaluated fuel window 0 fits (by omega)
      simp only [evalAt]
      cases innerResult with
      | failure => exact admitted
      | success children rest newDepth =>
        exact ⟨by simpa using roomy, admitted.2⟩
      | thrown rule => rfl
    | succ inside =>
      have admitted := Evaluates.window closed evaluated fuel window inside fits (by omega)
      simp only [evalAt]
      cases innerResult with
      | failure => exact admitted
      | success children rest newDepth => exact ⟨roomy, admitted.2⟩
      | thrown rule => exact admitted
  | .opensLevel inner, _, .opensLevel (result := innerResult) evaluated => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    simp only [evalAt]
    cases innerResult with
    | failure => exact admitted
    | thrown rule =>
      simp only [WindowAdmits] at admitted
      simp [opensLevelResult, WindowAdmits, admitted]
    | success children rest newDepth =>
      have succeeds := admitted.succeeds
      obtain ⟨restRoomy, told⟩ := admitted
      simp only [opensLevelResult]
      split
      · rename_i deep
        have noRoom : (evalAt (windowNodes table summary fuel) inner window room).room = 0 := by
          omega
        simp [WindowAdmits, succeeds, noRoom]
      · rename_i within
        refine ⟨?_, told⟩
        dsimp only
        omega

/-- A sequence's evaluation is one its analysis admits. -/
theorem EvaluatesSequence.window (closed : SummaryClosed table summary)
    {parts : List PegExpression} {position : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens parts position depth accumulated result)
    (fuel : Nat) (window : Window) (room : Nat) (fits : Fits window (position.input tokens))
    (roomy : depth + room ≤ nestingLimit) :
    WindowAdmits tokens (evalSequence (windowNodes table summary fuel) parts window room)
      (position.input tokens) result :=
  match parts, result, evaluated with
  | [], _, .nil =>
    ⟨by simpa [evalSequence, Outcomes.stays] using roomy,
      .inr ⟨0, by simp [evalSequence, Outcomes.stays], rfl⟩⟩
  | part :: _, _, .cons (rest := rest) first more => by
    have firstAdmitted := Evaluates.window closed first fuel window room fits roomy
    simp only [evalSequence]
    refine WindowAdmits.union_right ?_
    obtain ⟨restRoomy, told⟩ := firstAdmitted
    rcases told with beyond | ⟨count, bit, restIs⟩
    · refine WindowAdmits.union_right ?_
      simp only [beyond, ite_true]
      exact WindowAdmits.toBeyond
        (EvaluatesSequence.window closed more fuel [] _ trivial restRoomy)
    · refine WindowAdmits.union_left ?_
      refine collect_admits _ window _ count bit fits ?_
      have again := EvaluatesSequence.window closed more fuel (window.drop count) _
        (restIs ▸ Fits.drop _ _ _ fits) restRoomy
      rwa [restIs] at again
  | part :: _, _, .stops first notRead => by
    have admitted := Evaluates.window closed first fuel window room fits roomy
    simp only [evalSequence]
    refine WindowAdmits.union_left ?_
    rcases Result.failed_cases notRead with ⟨rfl, _⟩ | ⟨rule, rfl, _⟩
    · exact admitted
    · exact admitted

/-- A plain choice's evaluation is one its analysis admits. -/
theorem EvaluatesChoice.window (closed : SummaryClosed table summary)
    {alternatives : List PegExpression} {position : Position} {depth : Nat} {result : Result}
    (evaluated : EvaluatesChoice table tokens alternatives position depth result)
    (fuel : Nat) (window : Window) (room : Nat) (fits : Fits window (position.input tokens))
    (roomy : depth + room ≤ nestingLimit) :
    WindowAdmits tokens (evalChoice (windowNodes table summary fuel) alternatives window room)
      (position.input tokens) result :=
  match alternatives, result, evaluated with
  | [], _, .nil => rfl
  | _ :: _, _, .failed first more => by
    have admitted : _ = true := Evaluates.window closed first fuel window room fits roomy
    simp only [evalChoice, admitted, ite_true]
    exact WindowAdmits.union_right (EvaluatesChoice.window closed more fuel window room fits roomy)
  | _ :: _, result, .decided first decides => by
    have admitted := Evaluates.window closed first fuel window room fits roomy
    simp only [evalChoice]
    refine WindowAdmits.union_left ?_
    cases result with
    | failure => exact absurd rfl decides
    | success => exact admitted
    | thrown => exact admitted

/-- A labeled choice's evaluation is one its analysis admits, `clean`
where no label is held and `held` where one is. -/
theorem EvaluatesLabeled.window (closed : SummaryClosed table summary)
    {alternatives : List PegExpression} {position : Position} {depth : Nat}
    {pending : Option RefusalRule} {result : Result}
    (evaluated : EvaluatesLabeled table tokens alternatives position depth pending result)
    (fuel : Nat) (window : Window) (room : Nat) (fits : Fits window (position.input tokens))
    (roomy : depth + room ≤ nestingLimit) (clean held : Bool)
    (cleanly : pending = none → clean = true) (holding : pending ≠ none → held = true) :
    WindowAdmits tokens
      (evalLabeled (windowNodes table summary fuel) alternatives clean held window room)
      (position.input tokens) result :=
  match alternatives, result, evaluated with
  | [], _, .nil => by
    cases pending with
    | none => exact cleanly rfl
    | some rule => exact holding (by simp)
  | _ :: _, _, .failed first more => by
    have admitted : _ = true := Evaluates.window closed first fuel window room fits roomy
    have reachable : (clean || held) = true := by
      cases pending with
      | none => simp [cleanly rfl]
      | some rule => simp [holding (by simp)]
    simp only [evalLabeled, reachable, ite_true]
    refine WindowAdmits.union_right
      (EvaluatesLabeled.window closed more fuel window room fits roomy _ _ ?_ ?_)
    · intro clear
      simp [cleanly clear, admitted]
    · intro notNone
      simp [holding notNone]
  | _ :: _, _, .thrown first more => by
    have admitted : _ = true := Evaluates.window closed first fuel window room fits roomy
    have reachable : (clean || held) = true := by
      cases pending with
      | none => simp [cleanly rfl]
      | some rule => simp [holding (by simp)]
    simp only [evalLabeled, reachable, ite_true]
    refine WindowAdmits.union_right
      (EvaluatesLabeled.window closed more fuel window room fits roomy _ _ ?_ ?_)
    · intro clear
      cases pending <;> simp at clear
    · intro _
      simp [admitted]
  | _ :: _, _, .succeeded first => by
    have admitted := Evaluates.window closed first fuel window room fits roomy
    have reachable : (clean || held) = true := by
      cases pending with
      | none => simp [cleanly rfl]
      | some rule => simp [holding (by simp)]
    simp only [evalLabeled, reachable, ite_true]
    exact WindowAdmits.union_left ⟨admitted.1, admitted.2⟩

/-- A repetition's evaluation is one its analysis admits, for any count
of rounds. -/
theorem EvaluatesStar.window (closed : SummaryClosed table summary)
    {inner : PegExpression} {position : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens inner position depth accumulated result)
    (fuel count : Nat) (window : Window) (room : Nat) (fits : Fits window (position.input tokens))
    (roomy : depth + room ≤ nestingLimit) :
    WindowAdmits tokens
      (starLoop (fun rest innerRoom => evalAt (windowNodes table summary fuel) inner rest innerRoom)
        count window room)
      (position.input tokens) result :=
  match result, evaluated with
  | _, .unconsumed _ _ => by
    cases count with
    | zero => exact ⟨by simp only [starLoop]; omega, .inl rfl⟩
    | succ count =>
      simp only [starLoop]
      split
      · exact ⟨roomy, .inl rfl⟩
      · exact WindowAdmits.union_left ⟨roomy, .inr ⟨0, by simp, rfl⟩⟩
  | _, .fails _ => by
    cases count with
    | zero => exact ⟨by simp only [starLoop]; omega, .inl rfl⟩
    | succ count =>
      simp only [starLoop]
      split
      · exact ⟨roomy, .inl rfl⟩
      · exact WindowAdmits.union_left ⟨roomy, .inr ⟨0, by simp, rfl⟩⟩
  | _, .throws first => by
    cases count with
    | zero =>
      exact show (evalAt (windowNodes table summary fuel) inner [] 0).throws = true from
        Evaluates.window closed first fuel [] 0 trivial (by omega)
    | succ count =>
      simp only [starLoop]
      split
      · rename_i stableHere
        simp only [Bool.and_eq_true, List.isEmpty_iff, beq_iff_eq] at stableHere
        obtain ⟨rfl, _⟩ := stableHere
        exact show (evalAt (windowNodes table summary fuel) inner [] room).throws = true from
          Evaluates.window closed first fuel [] room trivial roomy
      · exact WindowAdmits.union_left
          (show (evalAt (windowNodes table summary fuel) inner window room).throws = true from
            Evaluates.window closed first fuel window room fits roomy)
  | _, .more (rest := rest) first consumed again => by
    cases count with
    | zero =>
      have admitted := Evaluates.window closed first fuel [] 0 trivial (by omega)
      have later := EvaluatesStar.window closed again fuel 0 [] 0 trivial
        (by have := admitted.1; omega)
      simp only [starLoop] at later ⊢
      exact WindowAdmits.anywhere rfl later
    | succ count =>
      simp only [starLoop]
      split
      · rename_i stableHere
        simp only [Bool.and_eq_true, List.isEmpty_iff, beq_iff_eq] at stableHere
        obtain ⟨rfl, same⟩ := stableHere
        have admitted := Evaluates.window closed first fuel [] room trivial roomy
        have later := EvaluatesStar.window closed again fuel (count + 1) [] room trivial
          (by have := admitted.1; omega)
        simp only [starLoop, List.isEmpty_nil, same, beq_self_eq_true, Bool.and_self,
          ↓reduceIte] at later
        exact WindowAdmits.anywhere rfl later
      · have firstAdmitted := Evaluates.window closed first fuel window room fits roomy
        refine WindowAdmits.union_right ?_
        obtain ⟨restRoomy, told⟩ := firstAdmitted
        rcases told with beyond | ⟨index, bit, restIs⟩
        · refine WindowAdmits.union_right ?_
          simp only [beyond, ite_true]
          exact WindowAdmits.toBeyond (EvaluatesStar.window closed again fuel count [] _ trivial
            restRoomy)
        · refine WindowAdmits.union_left ?_
          cases index with
          | zero =>
            rw [List.drop_zero] at restIs
            simp only [weightAt, restIs] at consumed
            omega
          | succ index =>
            refine collect_admits _ window _ (index + 1) (by rwa [Nat.testBit_halved_succ]) fits ?_
            have later := EvaluatesStar.window closed again fuel count (window.drop (index + 1)) _
              (restIs ▸ Fits.drop _ _ _ fits) restRoomy
            rwa [restIs] at later

/-- A nonterminal's alternatives' evaluation is one their analysis
admits, `clean` where no label is held and `held` where one is. -/
theorem EvaluatesAlternatives.window (closed : SummaryClosed table summary)
    {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool}
    {alternative : Nat} {pending : Option RefusalRule} {position : Position} {depth : Nat}
    {result : NodeResult}
    (evaluated : EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative
      pending position depth result)
    (fuel : Nat) (window : Window) (room : Nat) (fits : Fits window (position.input tokens))
    (roomy : depth + room ≤ nestingLimit) (clean held : Bool)
    (cleanly : pending = none → clean = true) (holding : pending ≠ none → held = true) :
    WindowAdmits tokens
      (nodeOutcomes (fun expression => evalAt (windowNodes table summary fuel) expression window room)
        labeled room (alternatives.drop alternative) clean held)
      (position.input tokens) (result.lift depth) :=
  match result, evaluated with
  | _, .outside past => by
    rw [List.drop_eq_nil_of_le past]
    rfl
  | _, .succeeded found evaluated => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    rw [List.drop_eq_getElem_cons (List.getElem?_eq_some_iff.mp found).1,
      (List.getElem?_eq_some_iff.mp found).2]
    cases alternatives.drop (alternative + 1) with
    | nil => exact WindowAdmits.union_left (admitted.success_at roomy)
    | cons next others => exact WindowAdmits.union_left (admitted.success_at roomy)
  | _, .next (failed := failed) (held := nextHeld) found evaluated notRead decided more => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    have failedFacts := admitted.of_failed notRead
    have inside := (List.getElem?_eq_some_iff.mp found).1
    rw [List.drop_eq_getElem_cons inside, (List.getElem?_eq_some_iff.mp found).2]
    have notLast : ¬ alternative + 1 = alternatives.length := by
      intro last
      cases labeled <;> cases failed <;> simp [afterFailure, last] at decided
    have moreAdmitted := EvaluatesAlternatives.window closed more fuel window room fits roomy
    obtain ⟨next, others, restIs⟩ :
        ∃ next others, alternatives.drop (alternative + 1) = next :: others :=
      ⟨_, _, List.drop_eq_getElem_cons (by omega)⟩
    rw [restIs]
    simp only [restIs] at moreAdmitted
    cases labeled with
    | true =>
      simp only [afterFailure, ↓reduceIte, beq_iff_eq, notLast,
        AfterFailure.nextAlternative.injEq] at decided
      subst decided
      have reachable : (clean || held) = true := by
        cases pending with
        | none => simp [cleanly rfl]
        | some rule => simp [holding (by simp)]
      simp only [nodeOutcomes, reachable, ↓reduceIte]
      refine WindowAdmits.union_right (moreAdmitted _ _ ?_ ?_)
      · intro clear
        cases pending with
        | some rule => simp [Option.or] at clear
        | none =>
          cases failed with
          | some rule => simp [Option.or] at clear
          | none => simp [cleanly rfl, failedFacts.1 rfl]
      · intro notNone
        cases pending with
        | some rule => simp [holding (by simp)]
        | none =>
          cases failed with
          | none => simp [Option.or] at notNone
          | some rule => simp [failedFacts.2 (by simp)]
    | false =>
      cases failed with
      | some rule => simp [afterFailure] at decided
      | none =>
        simp only [afterFailure, Bool.false_eq_true, ↓reduceIte, beq_iff_eq, notLast,
          AfterFailure.nextAlternative.injEq] at decided
        subst decided
        simp only [nodeOutcomes, Bool.false_eq_true, ↓reduceIte, failedFacts.1 rfl]
        exact WindowAdmits.union_right (WindowAdmits.union_right
          (moreAdmitted clean held cleanly holding))
  | _, .fails (failed := failed) (levelResult := levelResult) found evaluated notRead decided => by
    have admitted := Evaluates.window closed evaluated fuel window room fits roomy
    have failedFacts := admitted.of_failed notRead
    have inside := (List.getElem?_eq_some_iff.mp found).1
    rw [List.drop_eq_getElem_cons inside, (List.getElem?_eq_some_iff.mp found).2]
    cases labeled with
    | true =>
      by_cases last : alternative + 1 = alternatives.length
      · simp only [afterFailure, ↓reduceIte, beq_iff_eq, last,
          AfterFailure.levelFails.injEq] at decided
        subst decided
        rw [List.drop_eq_nil_of_le (by omega)]
        simp only [nodeOutcomes, ↓reduceIte]
        refine WindowAdmits.union_right ?_
        cases pending with
        | some rule =>
          simp [NodeResult.ofFailure, Option.or, NodeResult.lift, WindowAdmits, holding (by simp)]
        | none =>
          cases failed with
          | none =>
            simp [NodeResult.ofFailure, Option.or, NodeResult.lift, WindowAdmits, cleanly rfl,
              failedFacts.1 rfl]
          | some rule =>
            simp [NodeResult.ofFailure, Option.or, NodeResult.lift, WindowAdmits,
              failedFacts.2 (by simp)]
      · simp [afterFailure, last] at decided
    | false =>
      cases failed with
      | none =>
        by_cases last : alternative + 1 = alternatives.length
        · simp only [afterFailure, Bool.false_eq_true, ↓reduceIte, beq_iff_eq, last,
            AfterFailure.levelFails.injEq] at decided
          subst decided
          rw [List.drop_eq_nil_of_le (by omega)]
          simp only [nodeOutcomes, Bool.false_eq_true, ↓reduceIte]
          exact WindowAdmits.union_right (failedFacts.1 rfl)
        · simp [afterFailure, last] at decided
      | some rule =>
        simp only [afterFailure, Bool.false_eq_true, ↓reduceIte,
          AfterFailure.levelFails.injEq] at decided
        subst decided
        have throws := failedFacts.2 (by simp)
        cases alternatives.drop (alternative + 1) with
        | nil =>
          simp only [nodeOutcomes, Bool.false_eq_true, ↓reduceIte]
          exact WindowAdmits.union_right (by
            simpa [NodeResult.ofFailure, NodeResult.lift, WindowAdmits] using throws)
        | cons next others =>
          simp only [nodeOutcomes, Bool.false_eq_true, ↓reduceIte]
          exact WindowAdmits.union_right (WindowAdmits.union_left (by
            simpa [NodeResult.ofFailure, NodeResult.lift, WindowAdmits] using throws))

end

end Soundness

/-! ## The grammar's summary -/

/-- What each nonterminal may answer on an empty window with no room
left, in either dialect: the least table `SummaryClosed` holds of,
found by iterating its condition from the table that answers nothing,
and checked closed here. -/
def grammarSummary : Nonterminal → Outcomes
  | .compilationUnit => ⟨true, true, 0, true, 0⟩
  | .languageId => ⟨true, false, 0, true, 0⟩
  | .classCategory => ⟨true, false, 0, true, 0⟩
  | .classDeclaration => ⟨true, true, 0, true, 0⟩
  | .inheritanceListAndOrBody => ⟨true, true, 0, true, 0⟩
  | .inheritanceClause => ⟨true, true, 0, true, 0⟩
  | .inheritancePrefix => ⟨true, true, 0, true, 0⟩
  | .message => ⟨true, true, 0, true, 0⟩
  | .mixinApplications => ⟨true, true, 0, true, 0⟩
  | .classBody => ⟨true, true, 0, true, 0⟩
  | .classHeader => ⟨false, true, 1, true, 0⟩
  | .instanceSide => ⟨false, true, 1, true, 0⟩
  | .nestedClass => ⟨true, true, 0, true, 0⟩
  | .classSide => ⟨false, true, 1, true, 0⟩
  | .slotSection => ⟨true, true, 0, true, 0⟩
  | .slotDefinition => ⟨true, true, 0, true, 0⟩
  | .slotName => ⟨true, true, 0, true, 0⟩
  | .lazySlot => ⟨true, true, 0, true, 0⟩
  | .method => ⟨true, true, 0, true, 0⟩
  | .messagePattern => ⟨true, true, 0, true, 0⟩
  | .keywordPattern => ⟨true, true, 0, true, 0⟩
  | .binaryPattern => ⟨true, true, 0, true, 0⟩
  | .unaryPattern => ⟨true, true, 0, true, 0⟩
  | .parameter => ⟨true, true, 0, true, 0⟩
  | .returnType => ⟨true, true, 0, true, 0⟩
  | .type => ⟨true, true, 0, true, 0⟩
  | .typeExpr => ⟨true, true, 0, true, 0⟩
  | .typeTerm => ⟨true, true, 0, true, 0⟩
  | .typeFactor => ⟨true, true, 0, true, 0⟩
  | .typePrimary => ⟨true, true, 0, true, 0⟩
  | .typeArguments => ⟨true, true, 0, true, 0⟩
  | .tupleType => ⟨true, true, 0, true, 0⟩
  | .blockType => ⟨true, true, 0, true, 0⟩
  | .nonEmptyBlockArgList => ⟨true, true, 0, true, 0⟩
  | .blockArgTypes => ⟨true, true, 0, true, 0⟩
  | .keywordTerm => ⟨true, true, 0, true, 0⟩
  | .blockReturnType => ⟨true, true, 0, true, 0⟩
  | .classTypeParameters => ⟨true, true, 0, true, 0⟩
  | .typeParameterDecl => ⟨true, true, 0, true, 0⟩
  | .typeParameter => ⟨true, true, 0, true, 0⟩
  | .selectorTypeParameters => ⟨true, true, 0, true, 0⟩
  | .whereClause => ⟨true, true, 0, true, 0⟩
  | .whereClauseEntry => ⟨true, true, 0, true, 0⟩
  | .setterBound => ⟨true, true, 0, true, 0⟩
  | .setterTerm => ⟨true, true, 0, true, 0⟩
  | .inferenceExpr => ⟨true, true, 0, true, 0⟩
  | .argInferenceExpr => ⟨true, true, 0, true, 0⟩
  | .receiverTypeInferenceExpr => ⟨true, false, 0, true, 0⟩
  | .returnTypeInferenceExpr => ⟨true, true, 0, true, 0⟩
  | .messageInferenceExpr => ⟨true, true, 0, true, 0⟩
  | .messageSelector => ⟨true, false, 0, true, 0⟩
  | .genericKeyword => ⟨true, true, 0, true, 0⟩
  | .genericKeywordMessage => ⟨true, true, 0, true, 0⟩
  | .genericKeywordPattern => ⟨true, true, 0, true, 0⟩
  | .keywordArgument => ⟨false, true, 0, true, 0⟩
  | .codeBody => ⟨false, true, 1, true, 0⟩
  | .statements => ⟨false, true, 1, true, 0⟩
  | .expression => ⟨true, true, 0, true, 0⟩
  | .sendExpression => ⟨true, true, 0, true, 0⟩
  | .messages => ⟨true, true, 0, true, 0⟩
  | .unaryMessage => ⟨true, true, 0, true, 0⟩
  | .binaryMessage => ⟨true, true, 0, true, 0⟩
  | .keywordMessage => ⟨true, true, 0, true, 0⟩
  | .binaryOperator => ⟨true, false, 0, true, 0⟩
  | .doubleBarSelector => ⟨true, false, 0, true, 0⟩
  | .specialToken => ⟨true, false, 0, true, 0⟩
  | .cascade => ⟨true, true, 0, true, 0⟩
  | .primary => ⟨true, true, 0, true, 0⟩
  | .literal => ⟨true, true, 0, true, 0⟩
  | .number => ⟨true, false, 0, true, 0⟩
  | .outerSend => ⟨true, true, 0, true, 0⟩
  | .tuple => ⟨true, true, 0, true, 0⟩
  | .block => ⟨true, true, 0, true, 0⟩
  | .pattern => ⟨true, true, 0, true, 0⟩
  | .patternLiteral => ⟨true, true, 0, true, 0⟩
  | .patternValue => ⟨true, true, 0, true, 0⟩
  | .objectLiteral => ⟨true, true, 0, true, 0⟩

/-- Whether `grammarSummary` is closed under a dialect's productions. -/
def summaryClosedCheck (dialect : Dialect) : Bool :=
  allNonterminals.all fun nonterminal =>
    (nodeOutcomes
      (fun expression => evalAt (windowNodes (grammarTable dialect) grammarSummary 0) expression [] 0)
      (grammarTable dialect nonterminal).alternativesOf.2 0
      (grammarTable dialect nonterminal).alternativesOf.1 true false).within
      (grammarSummary nonterminal)

theorem summaryClosedCheck_holds :
    summaryClosedCheck .newspeak3 = true ∧ summaryClosedCheck .newspeakNext = true := by
  decide +kernel

theorem grammarSummary_closed (dialect : Dialect) :
    SummaryClosed (grammarTable dialect) grammarSummary := by
  intro nonterminal
  have closed : summaryClosedCheck dialect = true := by
    cases dialect
    · exact summaryClosedCheck_holds.1
    · exact summaryClosedCheck_holds.2
  exact List.all_eq_true.mp closed nonterminal (List.mem_of_getElem? (allNonterminals_index nonterminal))

end FormalModel.Grammar
