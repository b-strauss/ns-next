import FormalModel.Grammar.Shapes

/-!
# Where an expression of the PEG fails, reads nothing or throws, by its first token

The PEG's side of the choice points' obligations
(`docs/design/formal-model.md`, "Completeness reduced to its obligations"): for
every expression, three sets of shapes and a flag (`Starts`) -- outside
`mayNotFail` it fails, outside `consumes` it reads nothing where it succeeds,
outside `throws` it throws nothing, and with `mayThrow` false it throws
nowhere -- computed over a table of each nonterminal's (`startsOf`),
and proved of every evaluation (`Evaluates.obeys`).

A level throws past the nesting limit whatever the token, so the
analysis never says a level fails or throws nothing; a predicate `!x`
fails where `x` surely succeeds (`sureOf`), its terminals reading the
shape whatever the token.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- What an expression may do, by the shape of the input's first token:
outside `mayNotFail` it fails, outside `consumes` every success reads
nothing, outside `throws` it throws nothing, and where `mayThrow` is
false it throws nowhere. -/
structure Starts where
  mayNotFail : ShapeSet
  consumes : ShapeSet
  throws : ShapeSet
  mayThrow : Bool
  deriving DecidableEq, Repr

/-- Whether one analysis says no more than another: each set within the
other's, and throwing anywhere only where the other may. -/
def Starts.within (one other : Starts) : Bool :=
  one.mayNotFail.within other.mayNotFail && one.consumes.within other.consumes &&
    one.throws.within other.throws && (!one.mayThrow || other.mayThrow)

/-- Either of two expressions' analyses. -/
def Starts.or (one other : Starts) : Starts :=
  ⟨one.mayNotFail ||| other.mayNotFail, one.consumes ||| other.consumes, one.throws |||
    other.throws,
    one.mayThrow || other.mayThrow⟩

/-- Nothing at all: the analysis of no alternative. -/
def Starts.none : Starts := ⟨0, 0, 0, false⟩

/-- The shapes an expression surely succeeds at, throwing nothing: a
terminal's sure shapes, and a choice of terminals'. -/
def sureOf : PegExpression → ShapeSet
  | .terminal terminal => terminalSure terminal
  | .choice alternatives => sureOfTerminals alternatives
  | _ => 0
where
  /-- The sure shapes of a choice whose alternatives are terminals. -/
  sureOfTerminals : List PegExpression → ShapeSet
    | [] => 0
    | .terminal terminal :: later => terminalSure terminal ||| sureOfTerminals later
    | _ :: _ => 0

section Analysis

variable (nodes : Nonterminal → Starts) (nullable : List Nonterminal)

mutual

/-- An expression's analysis, given each nonterminal's. -/
def startsOf : PegExpression → Starts
  | .terminal terminal => ⟨terminalStarts terminal, terminalStarts terminal, 0, false⟩
  | .nonterminal called => nodes called
  | .sequence parts => sequenceStarts parts
  | .choice alternatives => alternativesStarts alternatives
  | .labeledChoice alternatives => alternativesStarts alternatives
  | .star inner =>
    let innerStarts := startsOf inner
    ⟨ShapeSet.everything, innerStarts.consumes,
      innerStarts.throws ||| (if innerStarts.mayThrow then innerStarts.consumes else 0),
      innerStarts.mayThrow⟩
  | .plus inner =>
    let innerStarts := startsOf inner
    ⟨innerStarts.mayNotFail, innerStarts.consumes,
      innerStarts.throws ||| (if innerStarts.mayThrow then innerStarts.consumes else 0),
      innerStarts.mayThrow⟩
  | .optional inner =>
    let innerStarts := startsOf inner
    ⟨ShapeSet.everything, innerStarts.consumes, innerStarts.throws, innerStarts.mayThrow⟩
  | .notFollowedBy inner =>
    let innerStarts := startsOf inner
    ⟨ShapeSet.everything ^^^ (sureOf inner &&& ShapeSet.everything), 0, innerStarts.throws,
      innerStarts.mayThrow⟩
  | .followedBy inner =>
    let innerStarts := startsOf inner
    ⟨innerStarts.mayNotFail, 0, innerStarts.throws, innerStarts.mayThrow⟩
  | .throwing inner _ =>
    -- `!x^r` throws only where `x` may succeed or throws itself, so
    -- that a refusal standing before an alternative's first token
    -- (`r[syntax.gap.object-literal]`) leaves the other first tokens
    -- to decide.
    let throws := match inner with
      | .notFollowedBy refused =>
        (startsOf refused).mayNotFail ||| (startsOf refused).throws
      | _ => ShapeSet.everything
    ⟨ShapeSet.everything, (startsOf inner).consumes, throws, true⟩
  | .touching inner => startsOf inner
  | .level inner => ⟨ShapeSet.everything, (startsOf inner).consumes, ShapeSet.everything, true⟩
  | .opensLevel inner =>
    let innerStarts := startsOf inner
    ⟨innerStarts.mayNotFail, innerStarts.consumes, innerStarts.mayNotFail ||| innerStarts.throws,
      true⟩

/-- A sequence's analysis: its first part's, and the rest's where the
first part may succeed without reading. -/
def sequenceStarts : List PegExpression → Starts
  | [] => ⟨ShapeSet.everything, 0, 0, false⟩
  | part :: parts =>
    let first := startsOf part
    let later := sequenceStarts parts
    let empty := part.nullableWith nullable
    ⟨first.mayNotFail &&& (first.consumes ||| first.throws ||| (if empty then later.mayNotFail else
      0)),
      first.consumes ||| (if empty then later.consumes else 0),
      first.mayNotFail &&& (first.throws ||| (if later.mayThrow then first.consumes else 0) |||
        (if empty then later.throws else 0)),
      first.mayThrow || later.mayThrow⟩

/-- A choice's analysis: any alternative's. -/
def alternativesStarts : List PegExpression → Starts
  | [] => Starts.none
  | alternative :: later => (startsOf alternative).or (alternativesStarts later)

end

end Analysis

/-! ## What an analysis says of a result -/

/-- The shape at a position. -/
abbrev shapeAt (tokens : Array GrammarToken) (position : Position) : Nat :=
  headShape (position.input tokens)

/-- A success leaves the input it found. -/
def Stays (tokens : Array GrammarToken) (input : Position) : Result → Prop
  | .success _ rest _ => rest.input tokens = input.input tokens
  | _ => True

/-- Not a throw. -/
def NotThrown : Result → Prop
  | .thrown _ => False
  | _ => True

/-- A result as an analysis says, at the shape the input begins with. -/
structure Obeys (tokens : Array GrammarToken) (starts : Starts) (input : Position)
    (result : Result) : Prop where
  mayNotFail : starts.mayNotFail.has (shapeAt tokens input) = false → result = .failure
  consumes : starts.consumes.has (shapeAt tokens input) = false → Stays tokens input result
  throws : starts.throws.has (shapeAt tokens input) = false → NotThrown result
  never : starts.mayThrow = false → NotThrown result

theorem headShape_lt : (input : List GrammarToken) → headShape input < 60
  | [] => by decide
  | token :: _ => shapeOf_lt token

theorem everything_has (tokens : Array GrammarToken) (input : Position) :
    ShapeSet.everything.has (shapeAt tokens input) = true :=
  ShapeSet.has_everything (headShape_lt _)

theorem Obeys.of_within {tokens : Array GrammarToken} {one other : Starts} {input : Position}
    {result : Result} (obeys : Obeys tokens one input result) (within : one.within other = true) :
    Obeys tokens other input result := by
  simp only [Starts.within, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at within
  obtain ⟨⟨⟨fails, consumes⟩, throws⟩, never⟩ := within
  have outside : ∀ {first second : ShapeSet}, first.within second = true →
      second.has (shapeAt tokens input) = false → first.has (shapeAt tokens input) = false := by
    intro first second inside outsideSecond
    cases member : first.has (shapeAt tokens input)
    · rfl
    · rw [ShapeSet.has_of_within inside member] at outsideSecond
      cases outsideSecond
  refine ⟨fun outsideFails => obeys.mayNotFail (outside fails outsideFails),
    fun outsideConsumes => obeys.consumes (outside consumes outsideConsumes),
    fun outsideThrows => obeys.throws (outside throws outsideThrows), fun notMay => ?_⟩
  rcases never with notOne | may
  · exact obeys.never notOne
  · rw [notMay] at may
    cases may

theorem ShapeSet.within_of_has {first second : ShapeSet}
    (each : ∀ shape, first.has shape = true → second.has shape = true) :
    first.within second = true := by
  simp only [ShapeSet.within, beq_iff_eq]
  apply Nat.eq_of_testBit_eq
  intro shape
  have orIs := ShapeSet.has_or first second shape
  simp only [ShapeSet.has] at orIs each
  rw [orIs]
  cases member : first.testBit shape
  · rfl
  · rw [each shape member]
    rfl

theorem Starts.within_of_has {one other : Starts}
    (fails : ∀ shape, one.mayNotFail.has shape = true → other.mayNotFail.has shape = true)
    (consumes : ∀ shape, one.consumes.has shape = true → other.consumes.has shape = true)
    (throws : ∀ shape, one.throws.has shape = true → other.throws.has shape = true)
    (never : one.mayThrow = true → other.mayThrow = true) : one.within other = true := by
  simp only [Starts.within, ShapeSet.within_of_has fails, ShapeSet.within_of_has consumes,
    ShapeSet.within_of_has throws, Bool.true_and]
  cases may : one.mayThrow
  · rfl
  · simp [never may]

theorem Starts.within_or_left (one other : Starts) : one.within (one.or other) = true :=
  Starts.within_of_has (fun _ member => by simp [Starts.or, ShapeSet.has_or, member])
    (fun _ member => by simp [Starts.or, ShapeSet.has_or, member])
    (fun _ member => by simp [Starts.or, ShapeSet.has_or, member])
    (fun may => by simp [Starts.or, may])

theorem Starts.within_or_right (one other : Starts) : other.within (one.or other) = true :=
  Starts.within_of_has (fun _ member => by simp [Starts.or, ShapeSet.has_or, member])
    (fun _ member => by simp [Starts.or, ShapeSet.has_or, member])
    (fun _ member => by simp [Starts.or, ShapeSet.has_or, member])
    (fun may => by simp [Starts.or, may])

theorem Starts.within_trans {one two three : Starts} (first : one.within two = true)
    (second : two.within three = true) : one.within three = true := by
  simp only [Starts.within, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at first second
  refine Starts.within_of_has (fun _ member => ShapeSet.has_of_within second.1.1.1
      (ShapeSet.has_of_within first.1.1.1 member))
    (fun _ member => ShapeSet.has_of_within second.1.1.2 (ShapeSet.has_of_within first.1.1.2 member))
    (fun _ member => ShapeSet.has_of_within second.1.2 (ShapeSet.has_of_within first.1.2 member))
    (fun may => ?_)
  rcases first.2 with notMay | twoMay
  · rw [may] at notMay
    cases notMay
  · rcases second.2 with notTwo | threeMay
    · rw [twoMay] at notTwo
      cases notTwo
    · exact threeMay

theorem alternativesStarts_within {nodes : Nonterminal → Starts} {nullable : List Nonterminal}
    {expression : PegExpression} :
    {alternatives : List PegExpression} → {index : Nat} →
      alternatives[index]? = some expression →
        (startsOf nodes nullable expression).within (alternativesStarts nodes nullable alternatives) =
          true
  | _ :: _, 0, found => by
    simp only [List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    exact Starts.within_or_left _ _
  | _ :: _, _ + 1, found => by
    simp only [List.getElem?_cons_succ] at found
    exact Starts.within_trans (alternativesStarts_within found) (Starts.within_or_right _ _)

/-! ## Every evaluation obeys its analysis -/

section Soundness

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

theorem not_has_everything {input : Position}
    (outside : ShapeSet.everything.has (shapeAt tokens input) = false) {anything : Prop} :
    anything := by
  rw [everything_has] at outside
  cases outside

/-- A choice of terminals succeeds where one of their sure shapes begins
the input. -/
theorem EvaluatesChoice.success_of_sure {input : Position} {depth : Nat} :
    {alternatives : List PegExpression} → {result : Result} →
      EvaluatesChoice table tokens dialect alternatives input depth result →
      (sureOf.sureOfTerminals alternatives).has (shapeAt tokens input) = true →
      ∃ children rest newDepth, result = .success children rest newDepth
  | [], _, .nil, sure => by simp [sureOf.sureOfTerminals, ShapeSet.has_zero] at sure
  | .terminal _ :: _, _, .failed first more, sure => by
    simp only [sureOf.sureOfTerminals, ShapeSet.has_or, Bool.or_eq_true] at sure
    rcases sure with here | there
    · obtain ⟨_, _, read⟩ := readAt_of_terminalSure (tokens := tokens) (position := input) here
      cases first with
      | terminalFails unread =>
        rw [unread] at read
        cases read
    · exact EvaluatesChoice.success_of_sure more there
  | .terminal _ :: _, _, .decided first decides, _ => by
    cases first with
    | terminal => exact ⟨_, _, _, rfl⟩
    | terminalFails => simp [Result.failed] at decides
  | .nonterminal _ :: _, _, _, sure | .sequence _ :: _, _, _, sure | .choice _ :: _, _, _, sure
  | .labeledChoice _ :: _, _, _, sure | .star _ :: _, _, _, sure | .plus _ :: _, _, _, sure
  | .optional _ :: _, _, _, sure | .notFollowedBy _ :: _, _, _, sure
  | .followedBy _ :: _, _, _, sure | .throwing _ _ :: _, _, _, sure | .touching _ :: _, _, _, sure
  | .level _ :: _, _, _, sure | .opensLevel _ :: _, _, _, sure => by
    simp [sureOf.sureOfTerminals, ShapeSet.has_zero] at sure

/-- An expression succeeds where its sure shapes begin the input. -/
theorem Evaluates.success_of_sure {expression : PegExpression} {input : Position} {depth : Nat}
    {result : Result} (evaluated : Evaluates table tokens dialect expression input depth result)
    (sure : (sureOf expression).has (shapeAt tokens input) = true) :
    ∃ children rest newDepth, result = .success children rest newDepth := by
  cases evaluated with
  | terminal read => exact ⟨_, _, _, rfl⟩
  | terminalFails unread =>
    obtain ⟨_, _, read⟩ := readAt_of_terminalSure (tokens := tokens) (position := input) sure
    rw [unread] at read
    cases read
  | choice chosen => exact EvaluatesChoice.success_of_sure chosen sure
  | _ => simp [sureOf, ShapeSet.has_zero] at sure

theorem afterFailure_clean_next {labeled isLast : Bool} {held : Option RefusalRule}
    (decided : afterFailure labeled isLast none none = .nextAlternative held) : held = none := by
  cases labeled <;> cases isLast <;> simp_all [afterFailure]

theorem afterFailure_clean_fails {labeled isLast : Bool} {levelResult : Option RefusalRule}
    (decided : afterFailure labeled isLast none none = .levelFails levelResult) :
    levelResult = none := by
  cases labeled <;> cases isLast <;> simp_all [afterFailure]

theorem Result.failed_clean {result : Result} {failed : Option RefusalRule}
    (notRead : result.failed = some failed) (notThrown : NotThrown result) :
    result = .failure ∧ failed = none := by
  cases result <;> simp_all [Result.failed, NotThrown]

theorem Stays.unread {input : Position} {children : List DerivationTree} {rest : Position}
    {depth : Nat} (stays : Stays tokens input (.success children rest depth)) :
    Result.Unread tokens input (.success children rest depth) := by
  simp only [Stays] at stays
  simp only [Result.Unread, weightAt, stays]

/-- What the nonterminals' analyses must be: each within its
production's. -/
def StartsClosed (table : Nonterminal → PegExpression) (nodes : Nonterminal → Starts)
    (nullable : List Nonterminal) : Prop :=
  ∀ nonterminal,
    (alternativesStarts nodes nullable (table nonterminal).alternativesOf.1).within
      (nodes nonterminal) = true

variable {nodes : Nonterminal → Starts} {nullable : List Nonterminal}

theorem has_and_false {first second : ShapeSet} {shape : Nat}
    (outside : (first &&& second).has shape = false) :
    first.has shape = false ∨ second.has shape = false := by
  rw [ShapeSet.has_and] at outside
  cases member : first.has shape
  · exact .inl rfl
  · rw [member, Bool.true_and] at outside
    exact .inr outside

theorem has_or_false {first second : ShapeSet} {shape : Nat}
    (outside : (first ||| second).has shape = false) :
    first.has shape = false ∧ second.has shape = false := by
  rw [ShapeSet.has_or, Bool.or_eq_false_iff] at outside
  exact outside

theorem has_if_false {condition : Bool} {set : ShapeSet} {shape : Nat}
    (outside : (if condition = true then set else 0).has shape = false) (holds : condition = true) :
    set.has shape = false := by
  simpa [holds] using outside

theorem Obeys.consumes_within {one other : Starts} (within : one.within other = true)
    {shape : Nat} (outside : other.consumes.has shape = false) : one.consumes.has shape = false := by
  simp only [Starts.within, Bool.and_eq_true] at within
  cases member : one.consumes.has shape
  · rfl
  · rw [ShapeSet.has_of_within within.1.1.2 member] at outside
    cases outside

mutual

/-- Every evaluation obeys its expression's analysis, where the
nonterminals' analyses are closed and the nullable nonterminals too. -/
theorem Evaluates.obeys (closedNodes : StartsClosed table nodes nullable)
    (closedNullable : NullableClosed table nullable) {expression : PegExpression}
    {input : Position} {depth : Nat} {result : Result}
    (evaluated : Evaluates table tokens dialect expression input depth result) :
    Obeys tokens (startsOf nodes nullable expression) input result :=
  match expression, result, evaluated with
  | .terminal _, _, .terminal read => by
    have member := terminalStarts_of_readAt read
    refine ⟨fun outside => ?_, fun outside => ?_, fun _ => trivial, fun _ => trivial⟩ <;>
      (simp only [startsOf] at outside; rw [member] at outside; cases outside)
  | .terminal _, _, .terminalFails _ => ⟨fun _ => rfl, fun _ => trivial, fun _ => trivial, fun _ => trivial⟩
  | .nonterminal called, _, .nonterminal node => by
    have obeys := (EvaluatesAlternatives.obeys closedNodes closedNullable node).2 rfl
    exact obeys.of_within (closedNodes called)
  | .sequence _, _, .sequence evaluated => EvaluatesSequence.obeys closedNodes closedNullable evaluated
  | .choice _, _, .choice evaluated => EvaluatesChoice.obeys closedNodes closedNullable evaluated
  | .labeledChoice _, _, .labeledChoice evaluated =>
    (EvaluatesLabeled.obeys closedNodes closedNullable evaluated).2 rfl
  | .star _, _, .star evaluated => EvaluatesStar.obeys closedNodes closedNullable evaluated
  | .plus inner, _, .plusMore first consumed more => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    have moreObeys := EvaluatesStar.obeys closedNodes closedNullable more
    have consuming : (startsOf nodes nullable inner).consumes.has (shapeAt tokens input) = true := by
      cases member : (startsOf nodes nullable inner).consumes.has (shapeAt tokens input)
      · have stays := firstObeys.consumes member
        simp only [Stays] at stays
        simp only [weightAt, stays] at consumed
        omega
      · rfl
    have reads : (startsOf nodes nullable inner).mayNotFail.has (shapeAt tokens input) = true := by
      cases member : (startsOf nodes nullable inner).mayNotFail.has (shapeAt tokens input)
      · cases firstObeys.mayNotFail member
      · rfl
    refine ⟨fun outside => ?_, fun outside => ?_, fun outside => ?_, fun notMay => ?_⟩
    · simp only [startsOf] at outside
      rw [reads] at outside
      cases outside
    · simp only [startsOf] at outside
      rw [consuming] at outside
      cases outside
    · simp only [startsOf] at outside
      have parts := has_or_false outside
      cases may : (startsOf nodes nullable inner).mayThrow
      · exact moreObeys.never (by simp [startsOf, may])
      · rw [has_if_false parts.2 may] at consuming
        cases consuming
    · exact moreObeys.never (by simpa [startsOf] using notMay)
  | .plus inner, _, .plusOnce first _ => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    refine ⟨fun outside => ?_, fun outside => firstObeys.consumes (by simpa [startsOf] using outside),
      fun _ => trivial, fun _ => trivial⟩
    exact firstObeys.mayNotFail (by simpa [startsOf] using outside)
  | .plus inner, result, .plusFails first notRead => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    refine ⟨fun outside => firstObeys.mayNotFail (by simpa [startsOf] using outside), fun _ => ?_,
      fun outside => firstObeys.throws (has_or_false (by simpa [startsOf] using outside)).1,
      fun notMay => firstObeys.never (by simpa [startsOf] using notMay)⟩
    cases result <;> simp_all [Result.failed, Stays]
  | .optional inner, _, .optional (result := result) evaluated => by
    have innerObeys := Evaluates.obeys closedNodes closedNullable evaluated
    refine ⟨fun outside => not_has_everything (by simpa [startsOf] using outside), fun outside => ?_,
      fun outside => ?_, fun notMay => ?_⟩
    · have stays := innerObeys.consumes (by simpa [startsOf] using outside)
      cases result <;> simp_all [optionalResult, Stays]
    · have notThrown := innerObeys.throws (by simpa [startsOf] using outside)
      cases result <;> simp_all [optionalResult, NotThrown]
    · have notThrown := innerObeys.never (by simpa [startsOf] using notMay)
      cases result <;> simp_all [optionalResult, NotThrown]
  | .notFollowedBy inner, _, .notFollowedBy (result := result) evaluated => by
    have innerObeys := Evaluates.obeys closedNodes closedNullable evaluated
    refine ⟨fun outside => ?_, fun _ => ?_, fun outside => ?_, fun notMay => ?_⟩
    · simp only [startsOf] at outside
      have sure : (sureOf inner).has (shapeAt tokens input) = true := by
        have small := headShape_lt (input.input tokens)
        simp only [ShapeSet.has, Nat.testBit_xor, Nat.testBit_and] at outside
        have everything := everything_has tokens input
        simp only [ShapeSet.has] at everything
        rw [everything] at outside
        simp only [ShapeSet.has]
        cases member : (sureOf inner).testBit (shapeAt tokens input) <;> simp_all
      obtain ⟨_, _, _, rfl⟩ := Evaluates.success_of_sure evaluated sure
      rfl
    · cases result <;> simp [notFollowedByResult, Stays]
    · have notThrown := innerObeys.throws (by simpa [startsOf] using outside)
      cases result <;> simp_all [notFollowedByResult, NotThrown]
    · have notThrown := innerObeys.never (by simpa [startsOf] using notMay)
      cases result <;> simp_all [notFollowedByResult, NotThrown]
  | .followedBy inner, _, .followedBy (result := result) evaluated => by
    have innerObeys := Evaluates.obeys closedNodes closedNullable evaluated
    refine ⟨fun outside => ?_, fun _ => ?_, fun outside => ?_, fun notMay => ?_⟩
    · have failed := innerObeys.mayNotFail (by simpa [startsOf] using outside)
      subst failed
      rfl
    · cases result <;> simp [followedByResult, Stays]
    · have notThrown := innerObeys.throws (by simpa [startsOf] using outside)
      cases result <;> simp_all [followedByResult, NotThrown]
    · have notThrown := innerObeys.never (by simpa [startsOf] using notMay)
      cases result <;> simp_all [followedByResult, NotThrown]
  | .throwing (.notFollowedBy refused) _, _,
      .throwing (.notFollowedBy (result := refusedResult) refusedEvaluated) => by
    have refusedObeys := Evaluates.obeys closedNodes closedNullable refusedEvaluated
    refine ⟨fun outside => not_has_everything (by simpa [startsOf] using outside),
      fun _ => ?_, fun outside => ?_, fun notMay => by simp [startsOf] at notMay⟩
    · cases refusedResult <;> simp [notFollowedByResult, throwingResult, Stays]
    · simp only [startsOf] at outside
      obtain ⟨notSucceeds, _⟩ := has_or_false outside
      have failed := refusedObeys.mayNotFail notSucceeds
      subst failed
      simp [notFollowedByResult, throwingResult, NotThrown]
  | .throwing (.terminal _) _, _, .throwing (result := result) evaluated
  | .throwing (.nonterminal _) _, _, .throwing (result := result) evaluated
  | .throwing (.sequence _) _, _, .throwing (result := result) evaluated
  | .throwing (.choice _) _, _, .throwing (result := result) evaluated
  | .throwing (.labeledChoice _) _, _, .throwing (result := result) evaluated
  | .throwing (.star _) _, _, .throwing (result := result) evaluated
  | .throwing (.plus _) _, _, .throwing (result := result) evaluated
  | .throwing (.optional _) _, _, .throwing (result := result) evaluated
  | .throwing (.followedBy _) _, _, .throwing (result := result) evaluated
  | .throwing (.throwing _ _) _, _, .throwing (result := result) evaluated
  | .throwing (.touching _) _, _, .throwing (result := result) evaluated
  | .throwing (.level _) _, _, .throwing (result := result) evaluated
  | .throwing (.opensLevel _) _, _, .throwing (result := result) evaluated => by
    have innerObeys := Evaluates.obeys closedNodes closedNullable evaluated
    refine ⟨fun outside => not_has_everything (by simpa [startsOf] using outside),
      fun outside => ?_, fun outside => not_has_everything (by simpa [startsOf] using outside),
      fun notMay => by simp [startsOf] at notMay⟩
    have stays := innerObeys.consumes (by simpa [startsOf] using outside)
    cases result <;> simp_all [throwingResult, Stays]
  | .touching inner, _, .touching _ evaluated => by
    simpa [startsOf] using Evaluates.obeys closedNodes closedNullable evaluated
  | .touching _, _, .touchingFails _ =>
    ⟨fun _ => rfl, fun _ => trivial, fun _ => trivial, fun _ => trivial⟩
  | .level _, _, .levelTooDeep _ =>
    ⟨fun outside => not_has_everything (by simpa [startsOf] using outside), fun _ => trivial,
      fun outside => not_has_everything (by simpa [startsOf] using outside),
      fun notMay => by simp [startsOf] at notMay⟩
  | .level inner, _, .level (result := result) _ evaluated => by
    have innerObeys := Evaluates.obeys closedNodes closedNullable evaluated
    refine ⟨fun outside => not_has_everything (by simpa [startsOf] using outside), fun outside => ?_,
      fun outside => not_has_everything (by simpa [startsOf] using outside),
      fun notMay => by simp [startsOf] at notMay⟩
    have stays := innerObeys.consumes (by simpa [startsOf] using outside)
    cases result <;> simp_all [levelResult, Stays]
  | .opensLevel inner, _, .opensLevel (result := result) evaluated => by
    have innerObeys := Evaluates.obeys closedNodes closedNullable evaluated
    refine ⟨fun outside => ?_, fun outside => ?_, fun outside => ?_,
      fun notMay => by simp [startsOf] at notMay⟩
    · have failed := innerObeys.mayNotFail (by simpa [startsOf] using outside)
      subst failed
      rfl
    · have stays := innerObeys.consumes (by simpa [startsOf] using outside)
      cases result with
      | success children rest newDepth =>
        simp only [opensLevelResult]
        split
        · trivial
        · exact stays
      | failure => trivial
      | thrown => trivial
    · have failed := innerObeys.mayNotFail (has_or_false (by simpa [startsOf] using outside)).1
      subst failed
      trivial

/-- A sequence's evaluation obeys its analysis. -/
theorem EvaluatesSequence.obeys (closedNodes : StartsClosed table nodes nullable)
    (closedNullable : NullableClosed table nullable) {parts : List PegExpression}
    {input : Position} {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect parts input depth accumulated result) :
    Obeys tokens (sequenceStarts nodes nullable parts) input result :=
  match parts, result, evaluated with
  | [], _, .nil =>
    ⟨fun outside => not_has_everything (by simpa [sequenceStarts] using outside),
      fun _ => rfl, fun _ => trivial, fun _ => trivial⟩
  | part :: _, _, .cons (rest := rest) first more => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    have moreObeys := EvaluatesSequence.obeys closedNodes closedNullable more
    have reads : (startsOf nodes nullable part).mayNotFail.has (shapeAt tokens input) = true := by
      cases member : (startsOf nodes nullable part).mayNotFail.has (shapeAt tokens input)
      · cases firstObeys.mayNotFail member
      · rfl
    have staying : (startsOf nodes nullable part).consumes.has (shapeAt tokens input) = false →
        rest.input tokens = input.input tokens ∧ part.nullableWith nullable = true := by
      intro outside
      have stays := firstObeys.consumes outside
      exact ⟨stays, Evaluates.nullable closedNullable first (Stays.unread stays)⟩
    refine ⟨fun outside => ?_, fun outside => ?_, fun outside => ?_, fun notMay => ?_⟩
    · simp only [sequenceStarts] at outside
      rcases has_and_false outside with notReads | rest
      · rw [reads] at notReads
        cases notReads
      · obtain ⟨⟨outsideConsumes, _⟩, outsideLater⟩ :=
          (has_or_false rest).imp_left has_or_false
        obtain ⟨same, empty⟩ := staying outsideConsumes
        have laterOutside := has_if_false outsideLater empty
        exact moreObeys.mayNotFail (by simpa [shapeAt, same] using laterOutside)
    · simp only [sequenceStarts] at outside
      obtain ⟨outsideConsumes, outsideLater⟩ := has_or_false outside
      obtain ⟨same, empty⟩ := staying outsideConsumes
      have laterStays := moreObeys.consumes
        (by simpa [shapeAt, same] using has_if_false outsideLater empty)
      rename_i result _ _
      cases result <;> simp_all [Stays]
    · simp only [sequenceStarts] at outside
      rcases has_and_false outside with notReads | rest
      · rw [reads] at notReads
        cases notReads
      · obtain ⟨⟨_, outsideConsumes⟩, outsideLater⟩ :=
          (has_or_false rest).imp_left has_or_false
        cases may : (sequenceStarts nodes nullable _).mayThrow
        · exact moreObeys.never may
        · obtain ⟨same, empty⟩ := staying (has_if_false outsideConsumes may)
          exact moreObeys.throws (by simpa [shapeAt, same] using has_if_false outsideLater empty)
    · simp only [sequenceStarts, Bool.or_eq_false_iff] at notMay
      exact moreObeys.never notMay.2
  | part :: _, _, .stops first notRead => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    rename_i result _
    refine ⟨fun outside => ?_, fun _ => ?_, fun outside => ?_, fun notMay => ?_⟩
    · simp only [sequenceStarts] at outside
      rcases has_and_false outside with notReads | rest
      · exact firstObeys.mayNotFail notReads
      · obtain ⟨⟨_, outsideThrows⟩, _⟩ := (has_or_false rest).imp_left has_or_false
        exact (Result.failed_clean notRead (firstObeys.throws outsideThrows)).1
    · cases result <;> simp_all [Result.failed, Stays]
    · simp only [sequenceStarts] at outside
      rcases has_and_false outside with notReads | rest
      · rw [firstObeys.mayNotFail notReads]
        trivial
      · exact firstObeys.throws ((has_or_false rest).1 |> has_or_false).1
    · simp only [sequenceStarts, Bool.or_eq_false_iff] at notMay
      exact firstObeys.never notMay.1

/-- A plain choice's evaluation obeys its analysis. -/
theorem EvaluatesChoice.obeys (closedNodes : StartsClosed table nodes nullable)
    (closedNullable : NullableClosed table nullable) {alternatives : List PegExpression}
    {input : Position} {depth : Nat} {result : Result}
    (evaluated : EvaluatesChoice table tokens dialect alternatives input depth result) :
    Obeys tokens (alternativesStarts nodes nullable alternatives) input result :=
  match alternatives, result, evaluated with
  | [], _, .nil => ⟨fun _ => rfl, fun _ => trivial, fun _ => trivial, fun _ => trivial⟩
  | _ :: _, _, .failed _ more =>
    (EvaluatesChoice.obeys closedNodes closedNullable more).of_within (Starts.within_or_right _ _)
  | _ :: _, _, .decided first _ =>
    (Evaluates.obeys closedNodes closedNullable first).of_within (Starts.within_or_left _ _)

/-- A labeled choice's evaluation obeys its analysis where no label is
held, and reads nothing outside its consuming shapes whatever is
held. -/
theorem EvaluatesLabeled.obeys (closedNodes : StartsClosed table nodes nullable)
    (closedNullable : NullableClosed table nullable) {alternatives : List PegExpression}
    {input : Position} {depth : Nat} {pending : Option RefusalRule} {result : Result}
    (evaluated : EvaluatesLabeled table tokens dialect alternatives input depth pending result) :
    ((alternativesStarts nodes nullable alternatives).consumes.has (shapeAt tokens input) = false →
        Stays tokens input result) ∧
      (pending = none → Obeys tokens (alternativesStarts nodes nullable alternatives) input result) :=
  match alternatives, result, evaluated with
  | [], _, .nil => by
    refine ⟨fun _ => ?_, fun clean => ?_⟩
    · cases pending <;> simp [labeledEnd, Stays]
    · subst clean
      exact ⟨fun _ => rfl, fun _ => trivial, fun _ => trivial, fun _ => trivial⟩
  | head :: tail, _, .failed _ more => by
    have moreObeys := EvaluatesLabeled.obeys closedNodes closedNullable more
    have within : (alternativesStarts nodes nullable tail).within
        (alternativesStarts nodes nullable (head :: tail)) = true := Starts.within_or_right _ _
    exact ⟨fun outside => moreObeys.1 (Obeys.consumes_within within outside),
      fun clean => (moreObeys.2 clean).of_within within⟩
  | head :: tail, _, .thrown first more => by
    have moreObeys := EvaluatesLabeled.obeys closedNodes closedNullable more
    have within : (alternativesStarts nodes nullable tail).within
        (alternativesStarts nodes nullable (head :: tail)) = true := Starts.within_or_right _ _
    have firstObeys : Obeys tokens (alternativesStarts nodes nullable (head :: tail)) input _ :=
      (Evaluates.obeys closedNodes closedNullable first).of_within (Starts.within_or_left _ _)
    refine ⟨fun outside => moreObeys.1 (Obeys.consumes_within within outside), fun _ => ?_⟩
    refine ⟨fun outside => ?_, fun outside => moreObeys.1 (Obeys.consumes_within within outside),
      fun outside => (firstObeys.throws outside).elim, fun notMay => (firstObeys.never notMay).elim⟩
    cases firstObeys.mayNotFail outside
  | head :: tail, _, .succeeded first => by
    have firstObeys : Obeys tokens (alternativesStarts nodes nullable (head :: tail)) input _ :=
      (Evaluates.obeys closedNodes closedNullable first).of_within (Starts.within_or_left _ _)
    exact ⟨firstObeys.consumes, fun _ => firstObeys⟩

/-- A repetition's evaluation obeys its analysis. -/
theorem EvaluatesStar.obeys (closedNodes : StartsClosed table nodes nullable)
    (closedNullable : NullableClosed table nullable) {inner : PegExpression}
    {input : Position} {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result) :
    Obeys tokens (startsOf nodes nullable (.star inner)) input result :=
  match result, evaluated with
  | _, .more first consumed again => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    have againObeys := EvaluatesStar.obeys closedNodes closedNullable again
    have consuming : (startsOf nodes nullable inner).consumes.has (shapeAt tokens input) = true := by
      cases member : (startsOf nodes nullable inner).consumes.has (shapeAt tokens input)
      · have stays := firstObeys.consumes member
        simp only [Stays] at stays
        simp only [weightAt, stays] at consumed
        omega
      · rfl
    refine ⟨fun outside => not_has_everything (by simpa [startsOf] using outside),
      fun outside => ?_, fun outside => ?_, fun notMay => againObeys.never notMay⟩
    · simp only [startsOf] at outside
      rw [consuming] at outside
      cases outside
    · simp only [startsOf] at outside
      have parts := has_or_false outside
      cases may : (startsOf nodes nullable inner).mayThrow
      · exact againObeys.never (by simp [startsOf, may])
      · rw [has_if_false parts.2 may] at consuming
        cases consuming
  | _, .unconsumed _ _
  | _, .fails _ =>
    ⟨fun outside => not_has_everything (by simpa [startsOf] using outside), fun _ => rfl,
      fun _ => trivial, fun _ => trivial⟩
  | _, .throws first => by
    have firstObeys := Evaluates.obeys closedNodes closedNullable first
    refine ⟨fun outside => not_has_everything (by simpa [startsOf] using outside), fun _ => trivial,
      fun outside => ?_, fun notMay => ?_⟩
    · exact (firstObeys.throws (has_or_false (by simpa [startsOf] using outside)).1).elim
    · exact (firstObeys.never (by simpa [startsOf] using notMay)).elim

/-- A nonterminal's alternatives' evaluation obeys their analysis where
no label is held, and reads nothing outside their consuming shapes
whatever is held. -/
theorem EvaluatesAlternatives.obeys (closedNodes : StartsClosed table nodes nullable)
    (closedNullable : NullableClosed table nullable) {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
    {pending : Option RefusalRule} {input : Position} {depth : Nat} {result : NodeResult}
    (evaluated : EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled
      alternative pending input depth result) :
    ((alternativesStarts nodes nullable alternatives).consumes.has (shapeAt tokens input) = false →
        Stays tokens input (result.lift depth)) ∧
      (pending = none →
        Obeys tokens (alternativesStarts nodes nullable alternatives) input (result.lift depth)) :=
  match result, evaluated with
  | _, .outside _ => ⟨fun _ => trivial, fun _ => ⟨fun _ => rfl, fun _ => trivial, fun _ => trivial,
      fun _ => trivial⟩⟩
  | _, .succeeded found evaluated => by
    have obeys := (Evaluates.obeys closedNodes closedNullable evaluated).of_within
      (alternativesStarts_within found)
    refine ⟨fun outside => obeys.consumes outside, fun _ => ⟨fun outside => ?_,
      fun outside => obeys.consumes outside, fun _ => trivial, fun _ => trivial⟩⟩
    cases obeys.mayNotFail outside
  | _, .next (failed := failed) found evaluated notRead decided more => by
    have obeys := (Evaluates.obeys closedNodes closedNullable evaluated).of_within
      (alternativesStarts_within found)
    have moreObeys := EvaluatesAlternatives.obeys closedNodes closedNullable more
    refine ⟨moreObeys.1, fun clean => ?_⟩
    subst clean
    have cleanMore := fun (notThrown : NotThrown _) => moreObeys.2 (afterFailure_clean_next
      ((Result.failed_clean notRead notThrown).2 ▸ decided))
    refine ⟨fun outside => (cleanMore ?_).mayNotFail outside, moreObeys.1,
      fun outside => (cleanMore (obeys.throws outside)).throws outside,
      fun notMay => (cleanMore (obeys.never notMay)).never notMay⟩
    rw [obeys.mayNotFail outside]
    trivial
  | _, .fails (levelResult := levelResult) found evaluated notRead decided => by
    have obeys := (Evaluates.obeys closedNodes closedNullable evaluated).of_within
      (alternativesStarts_within found)
    have stays : Stays tokens input ((NodeResult.ofFailure levelResult).lift depth) := by
      cases levelResult <;> trivial
    refine ⟨fun _ => stays, fun clean => ?_⟩
    subst clean
    have cleanResult := fun (notThrown : NotThrown _) =>
      afterFailure_clean_fails ((Result.failed_clean notRead notThrown).2 ▸ decided)
    refine ⟨fun outside => ?_, fun _ => stays, fun outside => ?_, fun notMay => ?_⟩
    · have failed := obeys.mayNotFail outside
      rw [cleanResult (by rw [failed]; trivial)]
      rfl
    · rw [cleanResult (obeys.throws outside)]
      trivial
    · rw [cleanResult (obeys.never notMay)]
      trivial

end

end Soundness

end FormalModel.Grammar
