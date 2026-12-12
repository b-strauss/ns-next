import FormalModel.Grammar.Peg

/-!
# The weight the interpreter carries is the input's

`evaluate` carries the weight of the input left, `remaining`, rather than
computing it (`Peg.lean`, "Termination without fuel"), so that whether an
expression read anything is one comparison. That the carried weight is
the input's own, `inputWeight (position.input tokens)`, is the invariant
every reading of the interpreter rests on: where it holds at an entry, it
holds at every success, every waiting level of the frame loop and every
layer around a pending tail call (`evaluate_weighed`, `step_weighed`).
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
    (read : readTerminal tokens terminal input remaining = some (token, rest, left)) :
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
  | .optional .. :: outer, some _, _, _, _, weighed, resolved => by
    simp only [resolveLayers] at resolved
    exact resolveLayers_weighed (fun layer member => weighed layer (List.mem_cons_of_mem _ member))
      resolved
  | .throwing _ :: outer, none, _, _, _, weighed, resolved => by
    simp only [resolveLayers] at resolved
    exact resolveLayers_weighed (fun layer member => weighed layer (List.mem_cons_of_mem _ member))
      resolved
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

/-! ## The interpreter keeps the weight -/

section Interpreter

variable (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat)
  (tokens : Array GrammarToken)

set_option maxHeartbeats 1000000 in
mutual

/-- Every success of an expression entered with its input's weight
leaves its rest's weight. -/
theorem evaluate_weighed (expression : PegExpression) (input : Position)
    (remaining bound depth : Nat) (weighed : Weighed tokens input remaining) :
    (evaluate table rank top tokens expression input remaining bound depth).Weighed tokens := by
  cases expression with
  | terminal terminal =>
    rw [evaluate]
    split
    · rename_i read
      exact readTerminal_weighed weighed read
    · trivial
  | nonterminal nonterminal =>
    rw [evaluate]
    by_cases ranked : rank nonterminal < bound
    · simp only [ranked, ↓reduceDIte]
      rcases (table nonterminal).alternativesOf with ⟨alternatives, labeled⟩
      dsimp only
      have stepped := step_weighed nonterminal alternatives labeled remaining [] 0 none input
        remaining depth (fun _ absent => by cases absent) weighed
      generalize step table rank top tokens nonterminal alternatives labeled remaining [] 0 none
        input remaining depth = node at stepped ⊢
      cases node <;> exact stepped
    · simp only [ranked, ↓reduceDIte]
      trivial
  | sequence items =>
    rw [evaluate]
    exact evaluateSequence_weighed items input remaining bound depth [] weighed
  | choice alternatives =>
    rw [evaluate]
    exact evaluateChoice_weighed alternatives input remaining bound depth weighed
  | labeledChoice alternatives =>
    rw [evaluate]
    exact evaluateLabeled_weighed alternatives input remaining bound depth none weighed
  | star inner =>
    rw [evaluate]
    exact evaluateStar_weighed inner input remaining bound depth [] weighed
  | plus inner =>
    rw [evaluate]
    have inner_weighed := evaluate_weighed inner input remaining bound depth weighed
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at inner_weighed ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      by_cases consumed : left < remaining
      · simp only [consumed, ↓reduceDIte]
        exact evaluateStar_weighed inner rest left top newDepth children inner_weighed
      · simp only [consumed, ↓reduceDIte]
        exact inner_weighed
    | failure => trivial
    | thrown rule => trivial
  | optional inner =>
    rw [evaluate]
    have inner_weighed := evaluate_weighed inner input remaining bound depth weighed
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at inner_weighed ⊢
    cases outcome <;> first | exact inner_weighed | exact weighed
  | notFollowedBy inner =>
    rw [evaluate]
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
    cases outcome <;> first | trivial | exact weighed
  | followedBy inner =>
    rw [evaluate]
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
    cases outcome <;> first | trivial | exact weighed
  | throwing inner rule =>
    rw [evaluate]
    have inner_weighed := evaluate_weighed inner input remaining bound depth weighed
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at inner_weighed ⊢
    cases outcome <;> first | trivial | exact inner_weighed
  | touching inner =>
    rw [evaluate]
    split
    · exact evaluate_weighed inner input remaining bound depth weighed
    · trivial
  | level inner =>
    rw [evaluate]
    split
    · trivial
    · have inner_weighed := evaluate_weighed inner input remaining bound (depth + 1) weighed
      generalize evaluate table rank top tokens inner input remaining bound (depth + 1) = outcome
        at inner_weighed ⊢
      cases outcome <;> first | trivial | exact inner_weighed
  | opensLevel inner =>
    rw [evaluate]
    have inner_weighed := evaluate_weighed inner input remaining bound depth weighed
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at inner_weighed ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      split
      · trivial
      · exact inner_weighed
    | failure => trivial
    | thrown rule => trivial
termination_by (remaining, bound, 0, 2 * sizeOf expression, 0)
decreasing_by all_goals lexicographic

theorem evaluateSequence_weighed (items : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree)
    (weighed : Weighed tokens input remaining) :
    (evaluateSequence table rank top tokens items input remaining bound depth
      accumulated).Weighed tokens := by
  cases items with
  | nil =>
    rw [evaluateSequence]
    exact weighed
  | cons item later =>
    rw [evaluateSequence]
    have item_weighed := evaluate_weighed item input remaining bound depth weighed
    generalize evaluate table rank top tokens item input remaining bound depth = outcome
      at item_weighed ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      by_cases consumed : left < remaining
      · simp only [consumed, ↓reduceDIte]
        exact evaluateSequence_weighed later rest left top newDepth (children ++ accumulated)
          item_weighed
      · simp only [consumed, ↓reduceDIte]
        by_cases same : left = remaining
        · simp only [same, ↓reduceDIte]
          subst same
          exact evaluateSequence_weighed later rest left bound newDepth (children ++ accumulated)
            item_weighed
        · simp only [same, ↓reduceDIte]
          trivial
    | failure => trivial
    | thrown rule => trivial
termination_by (remaining, bound, 0, 2 * sizeOf items + 1, 0)
decreasing_by all_goals (try subst same); all_goals lexicographic

theorem evaluateChoice_weighed (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (weighed : Weighed tokens input remaining) :
    (evaluateChoice table rank top tokens alternatives input remaining bound depth).Weighed
      tokens := by
  cases alternatives with
  | nil =>
    rw [evaluateChoice]
    trivial
  | cons alternative later =>
    rw [evaluateChoice]
    have alternative_weighed := evaluate_weighed alternative input remaining bound depth weighed
    generalize evaluate table rank top tokens alternative input remaining bound depth = outcome
      at alternative_weighed ⊢
    cases outcome with
    | failure => exact evaluateChoice_weighed later input remaining bound depth weighed
    | success => exact alternative_weighed
    | thrown => trivial
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

theorem evaluateLabeled_weighed (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (pending : Option RefusalRule)
    (weighed : Weighed tokens input remaining) :
    (evaluateLabeled table rank top tokens alternatives input remaining bound depth
      pending).Weighed tokens := by
  cases alternatives with
  | nil => cases pending <;> (rw [evaluateLabeled]; trivial)
  | cons alternative later =>
    rw [evaluateLabeled]
    have alternative_weighed := evaluate_weighed alternative input remaining bound depth weighed
    generalize evaluate table rank top tokens alternative input remaining bound depth = outcome
      at alternative_weighed ⊢
    cases outcome with
    | failure => exact evaluateLabeled_weighed later input remaining bound depth pending weighed
    | thrown rule =>
      exact evaluateLabeled_weighed later input remaining bound depth (pending.or (some rule))
        weighed
    | success => exact alternative_weighed
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

theorem evaluateStar_weighed (inner : PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree)
    (weighed : Weighed tokens input remaining) :
    (evaluateStar table rank top tokens inner input remaining bound depth accumulated).Weighed
      tokens := by
  rw [evaluateStar]
  have inner_weighed := evaluate_weighed inner input remaining bound depth weighed
  generalize evaluate table rank top tokens inner input remaining bound depth = outcome
    at inner_weighed ⊢
  cases outcome with
  | success children rest left newDepth =>
    dsimp only
    by_cases consumed : left < remaining
    · simp only [consumed, ↓reduceDIte]
      exact evaluateStar_weighed inner rest left top newDepth (children ++ accumulated)
        inner_weighed
    · simp only [consumed, ↓reduceDIte]
      exact weighed
  | failure => exact weighed
  | thrown rule => trivial
termination_by (remaining, bound, 0, 2 * sizeOf inner + 1, 0)
decreasing_by all_goals lexicographic

theorem step_weighed (nonterminal : Nonterminal) (alternatives : List PegExpression)
    (labeled : Bool) (base : Nat) (frames : List Frame) (alternative : Nat)
    (pending : Option RefusalRule) (position : Position) (positionRemaining depth : Nat)
    (framesWeighed : FramesWeighed tokens frames)
    (weighed : Weighed tokens position positionRemaining) :
    (step table rank top tokens nonterminal alternatives labeled base frames alternative pending
      position positionRemaining depth).Weighed tokens := by
  rw [step]
  by_cases inside : alternative < alternatives.length
  · simp only [inside, ↓reduceDIte]
    rcases shaped : tailShape nonterminal alternatives[alternative] with _ | shape
    · dsimp only
      have evaluated : (if deeper : positionRemaining < base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining top depth
          else if atBase : positionRemaining = base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining (rank nonterminal) depth
          else .failure).Weighed tokens := by
        by_cases deeper : positionRemaining < base
        · simp only [deeper, ↓reduceDIte]
          exact evaluate_weighed alternatives[alternative] position positionRemaining top depth
            weighed
        · simp only [deeper, ↓reduceDIte]
          by_cases atBase : positionRemaining = base
          · simp only [dite_eq_left_of_eq_true (eq_true atBase)]
            exact evaluate_weighed alternatives[alternative] position positionRemaining
              (rank nonterminal) depth weighed
          · simp only [atBase, ↓reduceDIte]
            trivial
      generalize (if deeper : positionRemaining < base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining top depth
          else if atBase : positionRemaining = base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining (rank nonterminal) depth
          else .failure) = outcome at evaluated ⊢
      cases outcome with
      | success => exact evaluated
      | failure =>
        exact continueAfterFailure_weighed nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth none framesWeighed weighed
      | thrown rule =>
        exact continueAfterFailure_weighed nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth (some rule) framesWeighed weighed
    · dsimp only
      have descended := descend_weighed nonterminal base shape position positionRemaining depth
        [] [] (fun _ absent => by cases absent) weighed
      generalize descend table rank top tokens nonterminal base shape position
        positionRemaining depth [] [] = descent at descended ⊢
      cases descent with
      | reachedTail accumulated layers rest left tailDepth =>
        dsimp only
        by_cases consumed : left < positionRemaining
        · simp only [consumed, ↓reduceDIte]
          refine step_weighed nonterminal alternatives labeled base
            (⟨alternative, pending, position, positionRemaining, depth, accumulated, layers⟩ ::
              frames) 0 none rest left tailDepth ?_ descended.2
          intro frame member
          cases member with
          | head => exact ⟨weighed, descended.1⟩
          | tail _ later => exact framesWeighed frame later
        · simp only [consumed, ↓reduceDIte]
          exact continueAfterFailure_weighed nonterminal alternatives labeled base frames
            alternative pending position positionRemaining depth none framesWeighed weighed
      | completed => exact descended
      | failed =>
        exact continueAfterFailure_weighed nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth none framesWeighed weighed
      | thrownOut rule =>
        exact continueAfterFailure_weighed nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth (some rule) framesWeighed weighed
  · simp only [inside, ↓reduceDIte]
    trivial
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 1)
decreasing_by
  all_goals (try subst atBase)
  all_goals first
    | lexicographic
    | (simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right;
        apply Prod.Lex.left; exact loopPotential_push _ inside rfl rfl consumed)

theorem continueAfterFailure_weighed (nonterminal : Nonterminal)
    (alternatives : List PegExpression) (labeled : Bool) (base : Nat) (frames : List Frame)
    (alternative : Nat) (pending : Option RefusalRule) (position : Position)
    (positionRemaining depth : Nat) (result : Option RefusalRule)
    (framesWeighed : FramesWeighed tokens frames)
    (weighed : Weighed tokens position positionRemaining) :
    (continueAfterFailure table rank top tokens nonterminal alternatives labeled base frames
      alternative pending position positionRemaining depth result).Weighed tokens := by
  rw [continueAfterFailure]
  by_cases inside : alternative < alternatives.length
  · simp only [inside, ↓reduceDIte]
    cases decided : afterFailure labeled (alternative + 1 == alternatives.length) pending result with
    | nextAlternative held =>
      dsimp only
      by_cases more : alternative + 1 < alternatives.length
      · simp only [more, ↓reduceDIte]
        exact step_weighed nonterminal alternatives labeled base frames (alternative + 1) held
          position positionRemaining depth framesWeighed weighed
      · simp only [more, ↓reduceDIte]
        trivial
    | levelFails levelResult =>
      dsimp only
      have unwound_weighed := unwind_weighed (nonterminal := nonterminal)
        (alternativeCount := alternatives.length) (labeled := labeled) (result := levelResult)
        framesWeighed
      cases unwound : unwind nonterminal alternatives.length labeled frames levelResult with
      | done outcome => exact unwound_weighed.1 unwound
      | retry below retried held retryPosition retryRemaining retryDepth =>
        have retried_weighed := unwound_weighed.2 unwound
        exact step_weighed nonterminal alternatives labeled base below retried held
          retryPosition retryRemaining retryDepth retried_weighed.1 retried_weighed.2
  · simp only [inside, ↓reduceDIte]
    trivial
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 0)
decreasing_by
  · simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right
    apply Prod.Lex.left
    exact loopPotential_next inside
  · simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right
    apply Prod.Lex.left
    exact unwind_retry_lt unwound inside

theorem descend_weighed (nonterminal : Nonterminal) (base : Nat) (shape : TailShape)
    (position : Position) (positionRemaining depth : Nat)
    (accumulated : List DerivationTree) (layers : List Layer)
    (layersWeighed : LayersWeighed tokens layers)
    (weighed : Weighed tokens position positionRemaining) :
    (descend table rank top tokens nonterminal base shape position positionRemaining depth
      accumulated layers).Weighed tokens := by
  cases shape with
  | call =>
    rw [descend]
    exact ⟨layersWeighed, weighed⟩
  | sequence before last =>
    rw [descend]
    have evaluated : (if deeper : positionRemaining < base then
          evaluateSequence table rank top tokens before position positionRemaining top depth []
        else if atBase : positionRemaining = base then
          evaluateSequence table rank top tokens before position positionRemaining
            (rank nonterminal) depth []
        else .failure).Weighed tokens := by
      by_cases deeper : positionRemaining < base
      · simp only [deeper, ↓reduceDIte]
        exact evaluateSequence_weighed before position positionRemaining top depth [] weighed
      · simp only [deeper, ↓reduceDIte]
        by_cases atBase : positionRemaining = base
        · simp only [dite_eq_left_of_eq_true (eq_true atBase)]
          exact evaluateSequence_weighed before position positionRemaining (rank nonterminal)
            depth [] weighed
        · simp only [atBase, ↓reduceDIte]
          trivial
    generalize (if deeper : positionRemaining < base then
          evaluateSequence table rank top tokens before position positionRemaining top depth []
        else if atBase : positionRemaining = base then
          evaluateSequence table rank top tokens before position positionRemaining
            (rank nonterminal) depth []
        else .failure) = outcome at evaluated ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      by_cases bounded : left ≤ base
      · simp only [bounded, ↓reduceDIte]
        exact descend_weighed nonterminal base last rest left newDepth (children ++ accumulated)
          layers layersWeighed evaluated
      · simp only [bounded, ↓reduceDIte]
        trivial
    | failure => trivial
    | thrown rule => trivial
  | optional inner =>
    rw [descend]
    have inner_weighed := descend_weighed nonterminal base inner position positionRemaining
      depth accumulated (.optional accumulated position positionRemaining :: layers)
      (by
        intro layer member
        cases member with
        | head => exact weighed
        | tail _ later => exact layersWeighed layer later)
      weighed
    generalize descend table rank top tokens nonterminal base inner position positionRemaining
      depth accumulated (.optional accumulated position positionRemaining :: layers) = descent
      at inner_weighed ⊢
    cases descent <;> first | exact inner_weighed | exact weighed
  | throwing inner rule =>
    rw [descend]
    have inner_weighed := descend_weighed nonterminal base inner position positionRemaining
      depth accumulated (.throwing rule :: layers)
      (by
        intro layer member
        cases member with
        | head => trivial
        | tail _ later => exact layersWeighed layer later)
      weighed
    generalize descend table rank top tokens nonterminal base inner position positionRemaining
      depth accumulated (.throwing rule :: layers) = descent at inner_weighed ⊢
    cases descent <;> first | exact inner_weighed | trivial
termination_by (base, rank nonterminal, 1, sizeOf shape, 0)
decreasing_by all_goals (try subst atBase); all_goals lexicographic

end

end Interpreter

/-- The reference parser enters its start symbol with the tokens' own
weight, so every success it reads leaves the weight of its rest. -/
theorem parseStart_weighed (tokens : List GrammarToken) :
    Weighed tokens.toArray ⟨[], 0⟩ (inputWeight tokens) := by
  simp [Weighed, Position.input]

end FormalModel.Grammar
