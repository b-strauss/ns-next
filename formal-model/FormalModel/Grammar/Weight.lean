import FormalModel.Grammar.Peg

/-!
# The weight the interpreter carries is the input's

`evaluate` carries the weight of the input left, `remaining`, rather than
computing it (`Peg.lean`, "Termination without fuel"), so that whether an
expression read anything is one comparison. That the carried weight is
the input's own, `inputWeight (position.input tokens)`, is the invariant
every reading of the interpreter rests on: where it holds at an entry, it
holds at every success, every waiting level of the frame loop and every
layer around a pending tail call (`interpreter_weighed`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## The invariant -/

/-- The weight carried for `position` is the weight of the input there. -/
def Weighed (tokens : Array GrammarToken) (position : Position) (remaining : Nat) : Prop :=
  remaining = inputWeight (position.input tokens)

/-- A success leaves a weight that is its input's. -/
def Outcome.Weighed (tokens : Array GrammarToken) : Outcome → Prop
  | .success _ rest left _ => Grammar.Weighed tokens rest left
  | .failure => True
  | .thrown _ => True

/-- A nonterminal's success leaves a weight that is its input's. -/
def NodeOutcome.Weighed (tokens : Array GrammarToken) : NodeOutcome → Prop
  | .success _ rest left => Grammar.Weighed tokens rest left
  | .failure => True
  | .thrown _ => True

/-- An optional part around a pending tail call saved a weight that is
its input's. -/
def Layer.Weighed (tokens : Array GrammarToken) : Layer → Prop
  | .optional _ position remaining => Grammar.Weighed tokens position remaining
  | .throwing _ => True

/-- Every layer saved a weight that is its input's. -/
def LayersWeighed (tokens : Array GrammarToken) (layers : List Layer) : Prop :=
  ∀ layer ∈ layers, layer.Weighed tokens

/-- A waiting level began where the weight it saved is its input's, and
its layers are weighed. -/
def Frame.Weighed (tokens : Array GrammarToken) (frame : Frame) : Prop :=
  Grammar.Weighed tokens frame.start frame.startRemaining ∧ LayersWeighed tokens frame.layers

/-- Every waiting level is weighed. -/
def FramesWeighed (tokens : Array GrammarToken) (frames : List Frame) : Prop :=
  ∀ frame ∈ frames, frame.Weighed tokens

/-- A descent's tail call or completion leaves a weight that is its
input's, and the layers it recorded are weighed. -/
def Descent.Weighed (tokens : Array GrammarToken) : Descent → Prop
  | .reachedTail _ layers rest left _ =>
    LayersWeighed tokens layers ∧ Grammar.Weighed tokens rest left
  | .completed _ rest left => Grammar.Weighed tokens rest left
  | .failed => True
  | .thrownOut _ => True

/-! ## Reading a terminal -/

/-- The terminal at a position begins the input there, the input after
it following. -/
theorem Position.next_input {tokens : Array GrammarToken} {position after : Position}
    {token : GrammarToken} (found : position.next tokens = some (token, after)) :
    position.input tokens = token :: after.input tokens := by
  obtain ⟨pieces, index⟩ := position
  cases pieces with
  | cons piece others =>
    simp only [Position.next, Option.some.injEq, Prod.mk.injEq] at found
    obtain ⟨same, rfl⟩ := found
    subst same
    simp [Position.input]
  | nil =>
    simp only [Position.next] at found
    split at found
    · rename_i inside
      simp only [Option.some.injEq, Prod.mk.injEq] at found
      obtain ⟨same, rfl⟩ := found
      subst same
      simp only [Position.input, List.nil_append]
      rw [List.drop_eq_getElem_cons (by simpa using inside)]
      simp
    · cases found

/-- A position with no terminal left has no input left. -/
theorem Position.next_none {tokens : Array GrammarToken} {position : Position}
    (found : position.next tokens = none) : position.input tokens = [] := by
  obtain ⟨pieces, index⟩ := position
  cases pieces with
  | cons piece others => simp [Position.next] at found
  | nil =>
    simp only [Position.next] at found
    split at found
    · cases found
    · rename_i outside
      simp only [Position.input, List.nil_append, List.drop_eq_nil_iff, Array.length_toList]
      omega

theorem inputWeight_append (first second : List GrammarToken) :
    inputWeight (first ++ second) = inputWeight first + inputWeight second := by
  induction first with
  | nil => simp [inputWeight]
  | cons head tail inductionHypothesis =>
    simp only [List.cons_append, inputWeight, inductionHypothesis, Nat.add_assoc]

/-- A terminal read, whole or split, leaves the weight of the input after
it. -/
theorem readTerminal_weighed {tokens : Array GrammarToken} {terminal : Terminal}
    {input rest : Position} {remaining : Nat} {token : GrammarToken}
    {left : { left : Nat // left < remaining }} (weighed : Weighed tokens input remaining)
    (read : readTerminal dialect tokens terminal input remaining = some (token, rest, left)) :
    Weighed tokens rest left.1 := by
  unfold readTerminal at read
  split at read
  · cases read
  · rename_i next after found
    have before := Position.next_input found
    unfold Weighed at weighed ⊢
    rw [before, inputWeight] at weighed
    split at read
    · split at read
      · simp only [Option.some.injEq, Prod.mk.injEq] at read
        obtain ⟨_, rfl, rfl⟩ := read
        dsimp only
        omega
      · cases read
    · split at read
      · split at read
        · rename_i first more _ _
          simp only [Option.some.injEq, Prod.mk.injEq] at read
          obtain ⟨_, rfl, rfl⟩ := read
          dsimp only
          simp only [Position.input, List.append_assoc, inputWeight_append] at weighed ⊢
          omega
        · cases read
      · cases read

/-! ## The frame loop's bookkeeping -/

/-- An optional layer that completes the alternative hands back a
weighed position. -/
theorem resolveLayers_weighed {tokens : Array GrammarToken} :
    ∀ {layers : List Layer} {result : Option RefusalRule} {saved : List DerivationTree}
      {position : Position} {remaining : Nat},
    LayersWeighed tokens layers →
      resolveLayers layers result = .inl (saved, position, remaining) →
        Weighed tokens position remaining
  | [], _, _, _, _, _, resolved => by simp [resolveLayers] at resolved
  | .optional .. :: _, none, _, _, _, weighed, resolved => by
    simp only [resolveLayers, Sum.inl.injEq, Prod.mk.injEq] at resolved
    obtain ⟨rfl, rfl, rfl⟩ := resolved
    exact weighed _ (List.mem_cons_self ..)
  | .optional .. :: outer, some _, _, _, _, weighed, resolved
  | .throwing _ :: outer, none, _, _, _, weighed, resolved
  | .throwing _ :: outer, some _, _, _, _, weighed, resolved => by
    simp only [resolveLayers] at resolved
    exact resolveLayers_weighed (fun layer member => weighed layer (List.mem_cons_of_mem _ member))
      resolved

/-- Unwinding weighed levels answers a weighed outcome, or a weighed
level to try again. -/
theorem unwind_weighed {tokens : Array GrammarToken} {nonterminal : Nonterminal}
    {alternativeCount : Nat} {labeled : Bool} :
    ∀ {frames : List Frame} {result : Option RefusalRule},
    FramesWeighed tokens frames →
      (∀ {outcome : NodeOutcome},
        unwind nonterminal alternativeCount labeled frames result = .done outcome →
          outcome.Weighed tokens) ∧
      (∀ {below : List Frame} {alternative : Nat} {pending : Option RefusalRule}
          {position : Position} {remaining depth : Nat},
        unwind nonterminal alternativeCount labeled frames result =
            .retry below alternative pending position remaining depth →
          FramesWeighed tokens below ∧ Weighed tokens position remaining)
  | [], result, _ => by
    constructor
    · intro outcome unwound
      simp only [unwind, UnwindResult.done.injEq] at unwound
      subst unwound
      cases result <;> simp [NodeOutcome.ofFailure, NodeOutcome.Weighed]
    · intro _ _ _ _ _ _ unwound
      simp [unwind] at unwound
  | frame :: below, result, weighed => by
    have belowWeighed : FramesWeighed tokens below :=
      fun other member => weighed other (List.mem_cons_of_mem _ member)
    have frameWeighed := weighed frame (List.mem_cons_self ..)
    have earlier := fun result => unwind_weighed (nonterminal := nonterminal)
      (alternativeCount := alternativeCount) (labeled := labeled) (result := result) belowWeighed
    constructor
    · intro outcome unwound
      unfold unwind at unwound
      split at unwound
      · rename_i saved position remaining resolved
        simp only [UnwindResult.done.injEq] at unwound
        subst unwound
        exact resolveLayers_weighed frameWeighed.2 resolved
      · split at unwound
        · split at unwound
          · cases unwound
          · exact (earlier _).1 unwound
        · exact (earlier _).1 unwound
    · intro below' alternative pending position remaining depth unwound
      unfold unwind at unwound
      split at unwound
      · cases unwound
      · split at unwound
        · split at unwound
          · simp only [UnwindResult.retry.injEq] at unwound
            obtain ⟨rfl, _, _, rfl, rfl, _⟩ := unwound
            exact ⟨belowWeighed, frameWeighed.1⟩
          · exact (earlier _).2 unwound
        · exact (earlier _).2 unwound

theorem framesWeighed_nil {tokens : Array GrammarToken} : FramesWeighed tokens [] :=
  fun _ absent => nomatch absent

theorem framesWeighed_cons {tokens : Array GrammarToken} {frame : Frame}
    {frames : List Frame} :
    FramesWeighed tokens (frame :: frames) ↔ frame.Weighed tokens ∧ FramesWeighed tokens frames :=
  List.forall_mem_cons

theorem layersWeighed_nil {tokens : Array GrammarToken} : LayersWeighed tokens [] :=
  fun _ absent => nomatch absent

theorem layersWeighed_cons {tokens : Array GrammarToken} {layer : Layer}
    {layers : List Layer} :
    LayersWeighed tokens (layer :: layers) ↔ layer.Weighed tokens ∧ LayersWeighed tokens layers :=
  List.forall_mem_cons

theorem NodeOutcome.lift_weighed {tokens : Array GrammarToken} {depth : Nat}
    {node : NodeOutcome} : (node.lift depth).Weighed tokens ↔ node.Weighed tokens := by
  cases node <;> rfl

/-! ## The interpreter keeps the weight -/

section Interpreter

variable (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat)
  (tokens : Array GrammarToken) (dialect : Dialect)

attribute [local simp] framesWeighed_nil framesWeighed_cons layersWeighed_nil layersWeighed_cons
  NodeOutcome.lift_weighed Outcome.Weighed.eq_1 Outcome.Weighed.eq_2 Outcome.Weighed.eq_3
  NodeOutcome.Weighed.eq_1 NodeOutcome.Weighed.eq_2 NodeOutcome.Weighed.eq_3
  Descent.Weighed.eq_1 Descent.Weighed.eq_2 Descent.Weighed.eq_3 Descent.Weighed.eq_4
  Frame.Weighed Layer.Weighed.eq_1 Layer.Weighed.eq_2

/-- Closes a case of the interpreter's induction from its branch facts and
hypotheses. -/
local macro "weighed_cases" : tactic =>
  `(tactic| simp_all +zetaDelta [-Nat.not_lt, -Nat.not_le])

/-- Every success of an expression, a nonterminal's frame loop or a
descent entered with its input's weight, and its waiting levels and
layers weighed, leaves its rest's weight: one induction over the
interpreter's eight functions. -/
theorem interpreter_weighed :
    (∀ expression input remaining bound depth, Weighed tokens input remaining →
      (evaluate table rank top tokens dialect expression input remaining bound depth).Weighed
          tokens) ∧
    (∀ inner input remaining bound depth accumulated, Weighed tokens input remaining →
      (evaluateStar table rank top tokens dialect inner input remaining bound depth
          accumulated).Weighed
        tokens) ∧
    (∀ alternatives input remaining bound depth pending, Weighed tokens input remaining →
      (evaluateLabeled table rank top tokens dialect alternatives input remaining bound depth
        pending).Weighed tokens) ∧
    (∀ alternatives input remaining bound depth, Weighed tokens input remaining →
      (evaluateChoice table rank top tokens dialect alternatives input remaining bound
          depth).Weighed
        tokens) ∧
    (∀ items input remaining bound depth accumulated, Weighed tokens input remaining →
      (evaluateSequence table rank top tokens dialect items input remaining bound depth
        accumulated).Weighed tokens) ∧
    (∀ nonterminal alternatives labeled base frames alternative pending position
        positionRemaining depth, FramesWeighed tokens frames →
      Weighed tokens position positionRemaining →
      (step table rank top tokens dialect nonterminal alternatives labeled base frames alternative
        pending position positionRemaining depth).Weighed tokens) ∧
    (∀ nonterminal base shape position positionRemaining depth accumulated layers,
      LayersWeighed tokens layers → Weighed tokens position positionRemaining →
      (descend table rank top tokens dialect nonterminal base shape position positionRemaining depth
        accumulated layers).Weighed tokens) ∧
    (∀ nonterminal alternatives labeled base frames alternative pending position
        positionRemaining depth result, FramesWeighed tokens frames →
      Weighed tokens position positionRemaining →
      (continueAfterFailure table rank top tokens dialect nonterminal alternatives labeled base
          frames
        alternative pending position positionRemaining depth result).Weighed tokens) := by
  apply evaluate.mutual_induct table rank top tokens dialect
  all_goals
    intros
    first
      | rw [evaluate] | rw [evaluateStar] | rw [evaluateLabeled] | rw [evaluateChoice]
      | rw [evaluateSequence] | rw [step] | rw [descend] | rw [continueAfterFailure]
  all_goals try weighed_cases
  -- case1: `evaluate`, a terminal read
  case case1 => exact readTerminal_weighed ‹_› ‹_›
  -- case49: `step`, an alternative without a tail call that derived
  -- case59: `descend`, the items before it derived, within the base
  case case49 | case59 => split at * <;> (try split at *) <;> weighed_cases
  -- case69: `continueAfterFailure`, the level fails and the unwinding is done
  case case69 =>
    rename_i unwound framesWeighed _
    split <;> rename_i found <;> rw [unwound] at found <;> cases found
    exact (unwind_weighed framesWeighed).1 unwound
  -- case70: `continueAfterFailure`, the level fails and a waiting level retries
  case case70 =>
    rename_i unwound retried framesWeighed _
    split <;> rename_i found <;> rw [unwound] at found <;> cases found
    exact retried ((unwind_weighed framesWeighed).2 unwound).1
      ((unwind_weighed framesWeighed).2 unwound).2

/-- Every success of an expression entered with its input's weight
leaves its rest's weight. -/
theorem evaluate_weighed (expression : PegExpression) (input : Position)
    (remaining bound depth : Nat) (weighed : Weighed tokens input remaining) :
    (evaluate table rank top tokens dialect expression input remaining bound depth).Weighed
        tokens :=
  (interpreter_weighed table rank top tokens dialect).1 expression input remaining bound depth
      weighed

theorem evaluateSequence_weighed (items : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree)
    (weighed : Weighed tokens input remaining) :
    (evaluateSequence table rank top tokens dialect items input remaining bound depth
      accumulated).Weighed tokens :=
  (interpreter_weighed table rank top tokens dialect).2.2.2.2.1 items input remaining bound depth
    accumulated weighed

theorem descend_weighed (nonterminal : Nonterminal) (base : Nat) (shape : TailShape)
    (position : Position) (positionRemaining depth : Nat)
    (accumulated : List DerivationTree) (layers : List Layer)
    (layersWeighed : LayersWeighed tokens layers)
    (weighed : Weighed tokens position positionRemaining) :
    (descend table rank top tokens dialect nonterminal base shape position positionRemaining depth
      accumulated layers).Weighed tokens :=
  (interpreter_weighed table rank top tokens dialect).2.2.2.2.2.2.1 nonterminal base shape position
    positionRemaining depth accumulated layers layersWeighed weighed

end Interpreter

/-- The reference parser enters its start symbol with the tokens' own
weight, so every success it reads leaves the weight of its rest. -/
theorem parseStart_weighed (tokens : List GrammarToken) :
    Weighed tokens.toArray ⟨[], 0⟩ (inputWeight tokens) := by
  simp [Weighed, Position.input]

end FormalModel.Grammar
