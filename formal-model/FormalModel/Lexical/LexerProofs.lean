-- Batteries decides equality of `Except`, which the examples' `decide`
-- compares results by.
import Batteries.Data.Except
import FormalModel.Lexical.Determinism
import FormalModel.Lexical.Lexer

/-!
# The lexer computes the one segmentation

`lex_sound` shows that what `lex` answers is a segmentation of the text
(`Segments`), `lex_complete` that it is the only one, through
`Segments.unique`, and `segmentation_exists_unique` that every text has
exactly one.

Soundness is proved scanner by scanner: under the invariant that `rest`
is the text's characters from `position` on (`restAt`), what a scanner
answers is derived by the production it follows, and where it answers
nothing, no derivation of that production exists -- or, for a comment
or a string, the production that reaches the end unclosed does. Every
candidate the lexer lists is then a `Candidate`, every `Candidate` stops
at or before one the lexer lists, so the longest it lists is the
`Lexeme`; where it lists none, the refusal it names is a
`LexicalRefusal`.
-/

namespace FormalModel.Lexical

variable {dialect : Dialect}

/-! ## The text from a position on -/

section Bridge

variable {text : String} {position : Nat} {rest : List Char}

theorem characterAt_of (located : restAt text position = some rest) :
    characterAt text position = rest.head? := by
  simp [characterAt, located]

theorem standsAt_of (located : restAt text position = some rest) (spelling : List Char) :
    standsAt text position spelling = spelling.isPrefixOf rest := by
  simp [standsAt, located]

theorem characterIs_of_rest (located : restAt text position = some rest) (holds : Char → Bool) :
    characterIs text position holds = rest.head?.any holds := by
  simp [characterIs, characterAt_of located]

theorem isEnd_of (located : restAt text position = some rest) :
    isEnd text position = rest.isEmpty := by
  unfold isEnd
  rw [located]
  cases rest <;> rfl

theorem restAt_step {character : Char} {after : List Char}
    (located : restAt text position = some (character :: after)) :
    restAt text (position + character.utf8Size) = some after :=
  suffixAt_step _ _ _ _ located

theorem restAt_one {character : Char} {after : List Char}
    (located : restAt text position = some (character :: after)) (single : character.utf8Size = 1) :
    restAt text (position + 1) = some after := by
  rw [← single]
  exact restAt_step located

theorem restAt_consumes {stop : Nat} {after : List Char}
    (located : restAt text position = some rest) (consumes : Consumes rest position stop after) :
    restAt text stop = some after := by
  obtain ⟨consumed, split, stops⟩ := consumes
  subst split stops
  induction consumed generalizing position with
  | nil => simpa [bytesOf] using located
  | cons character others inductionHypothesis =>
    have stepped := inductionHypothesis (restAt_step located)
    simp only [bytesOf]
    rwa [Nat.add_assoc] at stepped

end Bridge

/-- A scanner that answers what a deterministic production derives, and
nothing only where the production derives nothing, answers every
derivation's stop. -/
theorem scanned_of {scanned : Option Scan} {Derives : Nat → Prop} {stop : Nat}
    (derived : Derives stop) (sound : ∀ scan, scanned = some scan → Derives scan.1)
    (refuted : scanned = none → Derives stop → False)
    (deterministic : ∀ {first second}, Derives first → Derives second → first = second) :
    ∃ after, scanned = some (stop, after) := by
  cases scanning : scanned with
  | none => exact (refuted scanning derived).elim
  | some scan =>
    obtain ⟨scanStop, scanAfter⟩ := scan
    have same : scanStop = stop := deterministic (sound _ scanning) derived
    subst same
    exact ⟨scanAfter, rfl⟩

/-! ## Repetitions -/

section Productions

variable {text : String}

theorem runEnd_sound (holds : Char → Bool) (rest : List Char) {position : Nat}
    (located : restAt text position = some rest) :
    Run text holds position (runEnd holds rest position).1 := by
  induction rest generalizing position with
  | nil => exact Run.stop (by simp [characterIs_of_rest located])
  | cons character after inductionHypothesis =>
    simp only [runEnd]
    split
    · rename_i holding
      exact Run.step (by simp [characterAt_of located]) holding
        (inductionHypothesis (restAt_step located))
    · rename_i notHolding
      exact Run.stop (by simp [characterIs_of_rest located, notHolding])

theorem nonemptyRunEnd_sound {holds : Char → Bool} {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : nonemptyRunEnd holds rest position = some scan) :
    NonemptyRun text holds position scan.1 := by
  cases rest with
  | nil => simp [nonemptyRunEnd] at scanned
  | cons character after =>
    simp only [nonemptyRunEnd] at scanned
    split at scanned
    · rename_i holding
      cases scanned
      exact NonemptyRun.intro (by simp [characterAt_of located]) holding
        (runEnd_sound holds after (restAt_step located))
    · cases scanned

theorem nonemptyRunEnd_none {holds : Char → Bool} {rest : List Char} {position : Nat}
    (located : restAt text position = some rest)
    (scanned : nonemptyRunEnd holds rest position = none) :
    characterIs text position holds = false := by
  rw [characterIs_of_rest located]
  cases rest with
  | nil => rfl
  | cons character after =>
    simp only [nonemptyRunEnd] at scanned
    split at scanned
    · cases scanned
    · simp_all

theorem NonemptyRun.holds_first {holds : Char → Bool} {start stop : Nat}
    (run : NonemptyRun text holds start stop) : characterIs text start holds = true := by
  obtain ⟨_, atFirst, holding⟩ := run.first
  simp [characterIs_of atFirst, holding]

theorem nonemptyRunEnd_complete {holds : Char → Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (run : NonemptyRun text holds position stop) :
    ∃ after, nonemptyRunEnd holds rest position = some (stop, after) :=
  scanned_of run (fun _ scanned => nonemptyRunEnd_sound located scanned)
    (fun scanned derived => by
      have holding := derived.holds_first
      rw [nonemptyRunEnd_none located scanned] at holding
      cases holding)
    NonemptyRun.deterministic

/-- Where a scanner advanced, the text from where it stopped is what it
left. -/
theorem restAt_advances {rest after : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (advances : Advances rest position stop after) :
    restAt text stop = some after :=
  restAt_consumes located advances.1

/-! ## Names -/

theorem identifierEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : identifierEnd rest position = some scan) : Identifier text position scan.1 := by
  cases rest with
  | nil => simp [identifierEnd] at scanned
  | cons character after =>
    simp only [identifierEnd] at scanned
    split at scanned
    · rename_i begins
      cases scanned
      exact Identifier.intro (by simp [characterAt_of located]) begins
        (runEnd_sound isIdentifierPart after (restAt_step located))
    · cases scanned

theorem identifierEnd_none {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : identifierEnd rest position = none) : ¬ Identifier text position stop := by
  intro name
  obtain ⟨character, atFirst, begins⟩ := name.first
  rw [characterAt_of located] at atFirst
  cases rest with
  | nil => cases atFirst
  | cons first after =>
    simp only [List.head?_cons, Option.some.injEq] at atFirst
    subst atFirst
    simp [identifierEnd, begins] at scanned

theorem identifierEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (name : Identifier text position stop) :
    ∃ after, identifierEnd rest position = some (stop, after) :=
  scanned_of name (fun _ scanned => identifierEnd_sound located scanned)
    (fun scanned derived => identifierEnd_none located scanned derived) Identifier.deterministic

theorem keywordEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : keywordEnd rest position = some scan) : Keyword text position scan.1 := by
  unfold keywordEnd at scanned
  split at scanned
  · rename_i nameStop after named
    split at scanned
    · cases scanned
    · rename_i alone
      cases scanned
      have colonAt := restAt_advances located (identifierEnd_advances named)
      exact Keyword.intro (identifierEnd_sound located named) (by simp [characterAt_of colonAt])
        (by simpa [characterIs_of_rest (restAt_one colonAt rfl)] using alone)
  · cases scanned

theorem keywordEnd_none {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : keywordEnd rest position = none) : ¬ Keyword text position stop := by
  intro keyword
  cases keyword with
  | intro name colon alone =>
    obtain ⟨after, named⟩ := identifierEnd_complete located name
    have nameAt := restAt_advances located (identifierEnd_advances named)
    rw [characterAt_of nameAt] at colon
    cases after with
    | nil => cases colon
    | cons first others =>
      simp only [List.head?_cons, Option.some.injEq] at colon
      subst colon
      rw [characterIs_of_rest (restAt_one nameAt rfl)] at alone
      simp [keywordEnd, named, alone] at scanned

theorem keywordEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (keyword : Keyword text position stop) :
    ∃ after, keywordEnd rest position = some (stop, after) :=
  scanned_of keyword (fun _ scanned => keywordEnd_sound located scanned)
    (fun scanned derived => keywordEnd_none located scanned derived) Keyword.deterministic

theorem setterKeywordEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : setterKeywordEnd rest position = some scan) : SetterKeyword text position scan.1 := by
  unfold setterKeywordEnd at scanned
  split at scanned
  · rename_i nameStop after named
    split at scanned
    · cases scanned
    · rename_i noEquals
      cases scanned
      have colonsAt := restAt_advances located (identifierEnd_advances named)
      exact SetterKeyword.intro (identifierEnd_sound located named)
        (by simp [standsAt_of colonsAt])
        (by simpa [characterIs_of_rest (restAt_one (restAt_one colonsAt rfl) rfl)] using noEquals)
  · cases scanned

theorem setterKeywordEnd_none {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : setterKeywordEnd rest position = none) : ¬ SetterKeyword text position stop := by
  intro keyword
  cases keyword with
  | intro name colons noEquals =>
    obtain ⟨after, named⟩ := identifierEnd_complete located name
    have nameAt := restAt_advances located (identifierEnd_advances named)
    rw [standsAt_of nameAt] at colons
    rcases after with _ | ⟨first, _ | ⟨second, others⟩⟩
    · simp [List.isPrefixOf] at colons
    · simp [List.isPrefixOf] at colons
    · simp only [List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at colons
      obtain ⟨rfl, rfl, -⟩ := colons
      rw [characterIs_of_rest (restAt_one (restAt_one nameAt rfl) rfl)] at noEquals
      simp [setterKeywordEnd, named, noEquals] at scanned

theorem setterKeywordEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (keyword : SetterKeyword text position stop) :
    ∃ after, setterKeywordEnd rest position = some (stop, after) := by
  refine scanned_of keyword (fun _ scanned => setterKeywordEnd_sound located scanned)
    (fun scanned derived => setterKeywordEnd_none located scanned derived) ?_
  intro first second firstKeyword secondKeyword
  cases firstKeyword with
  | intro name _ _ =>
    cases secondKeyword with
    | intro otherName _ _ => rw [name.deterministic otherName]

/-- The run of keywords after one answers where it stops: where none
follows, or where the last of the keywords it read stops. -/
theorem keywordsEnd_sound (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (keywordsEnd rest position).1 = position ∨
      Keywords text position (keywordsEnd rest position).1 := by
  induction rest, position using keywordsEnd.induct with
  | case1 rest position next scanned inductionHypothesis =>
    rw [keywordsEnd, scanned]
    have keyword := keywordEnd_sound located scanned
    rcases inductionHypothesis (restAt_advances located (keywordEnd_advances scanned)) with
      same | more
    · rw [same]; exact Or.inr (Keywords.one keyword)
    · exact Or.inr (Keywords.more keyword more)
  | case2 rest position scanned =>
    rw [keywordsEnd, scanned]
    exact Or.inl rfl

/-- The run of keywords stops at or past every run of keywords that
begins where it reads. -/
theorem keywordsEnd_longest {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (keywords : Keywords text position stop) :
    stop ≤ (keywordsEnd rest position).1 := by
  induction keywords generalizing rest with
  | one keyword =>
    obtain ⟨after, scanned⟩ := keywordEnd_complete located keyword
    rw [keywordsEnd, scanned]
    exact (keywordsEnd_consumes after _).monotone
  | more keyword _ inductionHypothesis =>
    obtain ⟨after, scanned⟩ := keywordEnd_complete located keyword
    rw [keywordsEnd, scanned]
    exact inductionHypothesis (restAt_advances located (keywordEnd_advances scanned))

/-! ## Operators -/

theorem selectorRestEnd_sound (rest : List Char) {position : Nat}
    (located : restAt text position = some rest) :
    SelectorRest text position (selectorRestEnd rest position).1 := by
  induction rest generalizing position with
  | nil =>
    exact SelectorRest.stop (by simp [continuesSelector, characterIs_of_rest located])
  | cons character after inductionHypothesis =>
    simp only [selectorRestEnd]
    split
    · rename_i continues
      have single : character.utf8Size = 1 := by
        simp only [Bool.and_eq_true] at continues
        exact utf8Size_of_isSpecialCharacter continues.1
      exact SelectorRest.step
        (by
          simpa [continuesSelector, characterIs_of_rest located, standsAt_of located] using
            continues)
        (inductionHypothesis (restAt_one located single))
    · rename_i stops
      exact SelectorRest.stop
        (by simpa [continuesSelector, characterIs_of_rest located, standsAt_of located] using stops)

theorem binarySelectorEnd_sound {munched : Bool} {rest : List Char} {position : Nat}
    {scan : Scan} (located : restAt text position = some rest)
    (scanned : binarySelectorEnd munched rest position = some scan) :
    BinarySelector munched text position scan.1 := by
  cases rest with
  | nil => simp [binarySelectorEnd] at scanned
  | cons character after =>
    simp only [binarySelectorEnd] at scanned
    split at scanned
    · rename_i begins
      cases scanned
      simp only [Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true] at begins
      obtain ⟨⟨starts, noComment⟩, noBars⟩ := begins
      exact BinarySelector.intro (by simp [characterAt_of located]) starts
        (by rw [standsAt_of located]; exact noComment)
        (by rw [standsAt_of located]; simpa using noBars)
        (selectorRestEnd_sound after
          (restAt_one located (utf8Size_of_startsBinarySelector starts)))
    · cases scanned

theorem binarySelectorEnd_none {munched : Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : binarySelectorEnd munched rest position = none) :
    ¬ BinarySelector munched text position stop := by
  intro selector
  cases selector with
  | intro first begins noComment noBars _ =>
    rw [characterAt_of located] at first
    rw [standsAt_of located] at noComment noBars
    cases rest with
    | nil => cases first
    | cons character after =>
      simp only [List.head?_cons, Option.some.injEq] at first
      subst first
      cases munched
      · simp only [Bool.not_false, Bool.and_true] at noBars
        simp [binarySelectorEnd, begins, noComment, noBars] at scanned
      · simp_all [binarySelectorEnd]

theorem binarySelectorEnd_complete {munched : Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (selector : BinarySelector munched text position stop) :
    ∃ after, binarySelectorEnd munched rest position = some (stop, after) :=
  scanned_of selector (fun _ scanned => binarySelectorEnd_sound located scanned)
    (fun scanned derived => binarySelectorEnd_none located scanned derived)
    BinarySelector.deterministic

theorem symbolSelectorEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : symbolSelectorEnd rest position = some scan) :
    SymbolSelector text position scan.1 := by
  cases rest with
  | nil => simp [symbolSelectorEnd] at scanned
  | cons character after =>
    simp only [symbolSelectorEnd] at scanned
    split at scanned
    · rename_i begins
      cases scanned
      simp only [Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true] at begins
      obtain ⟨starts, noComment⟩ := begins
      exact SymbolSelector.intro (by simp [characterAt_of located]) starts
        (by rw [standsAt_of located]; exact noComment)
        (selectorRestEnd_sound after
          (restAt_one located (utf8Size_of_startsBinarySelector starts)))
    · cases scanned

theorem symbolSelectorEnd_none {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : symbolSelectorEnd rest position = none) : ¬ SymbolSelector text position stop := by
  intro selector
  cases selector with
  | intro first begins noComment _ =>
    rw [characterAt_of located] at first
    rw [standsAt_of located] at noComment
    cases rest with
    | nil => cases first
    | cons character after =>
      simp only [List.head?_cons, Option.some.injEq] at first
      subst first
      simp [symbolSelectorEnd, begins, noComment] at scanned

theorem symbolSelectorEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (selector : SymbolSelector text position stop) :
    ∃ after, symbolSelectorEnd rest position = some (stop, after) :=
  scanned_of selector (fun _ scanned => symbolSelectorEnd_sound located scanned)
    (fun scanned derived => symbolSelectorEnd_none located scanned derived)
    SymbolSelector.deterministic

/-! ## Numbers -/

theorem optionalMinusEnd_sound (rest : List Char) {position : Nat}
    (located : restAt text position = some rest) :
    OptionalMinus text position (optionalMinusEnd rest position).1 := by
  unfold optionalMinusEnd
  split
  · exact OptionalMinus.taken (by simp [characterAt_of located])
  · rename_i notMinus
    refine OptionalMinus.absent ?_
    rw [characterIs_of_rest located]
    cases rest with
    | nil => rfl
    | cons character after =>
      simp only [List.head?_cons, Option.any_some, beq_eq_false_iff_ne, ne_eq]
      rintro rfl
      exact notMinus after rfl

theorem digitsRestEnd_sound (separated : Bool) (isDigitOf : Char → Bool) (rest : List Char)
    {position : Nat} (located : restAt text position = some rest) :
    DigitsRest separated text isDigitOf position
      (digitsRestEnd separated isDigitOf rest position).1 := by
  induction rest generalizing position with
  | nil =>
    refine DigitsRest.stop (by simp [characterIs_of_rest located]) ?_
    simp [characterIs_of_rest located]
  | cons character after inductionHypothesis =>
    simp only [digitsRestEnd]
    split
    · rename_i holding
      exact DigitsRest.digit (by simp [characterAt_of located]) holding
        (inductionHypothesis (restAt_step located))
    · rename_i notDigit
      split
      · rename_i separating
        simp only [Bool.and_eq_true, beq_iff_eq] at separating
        obtain ⟨⟨separates, rfl⟩, digitAfter⟩ := separating
        have afterAt := restAt_step located
        have nextAt : restAt text (position + 1) = some after := afterAt
        exact DigitsRest.separator separates (by simp [characterAt_of located])
          (by rw [characterIs_of_rest nextAt]; exact digitAfter)
          (inductionHypothesis afterAt)
      · rename_i notSeparating
        refine DigitsRest.stop (by simp [characterIs_of_rest located, notDigit]) ?_
        by_cases underscore : character = '_'
        · subst underscore
          have afterAt := restAt_step located
          rw [show position + 1 = position + '_'.utf8Size from rfl, characterIs_of_rest afterAt,
            characterIs_of_rest located]
          simpa using notSeparating
        · simp [characterIs_of_rest located, underscore]

theorem digitsEnd_sound {separated : Bool} {isDigitOf : Char → Bool} {rest : List Char}
    {position : Nat} {scan : Scan} (located : restAt text position = some rest)
    (scanned : digitsEnd separated isDigitOf rest position = some scan) :
    Digits separated text isDigitOf position scan.1 := by
  cases rest with
  | nil => simp [digitsEnd] at scanned
  | cons character after =>
    simp only [digitsEnd] at scanned
    split at scanned
    · rename_i holding
      cases scanned
      exact Digits.intro (by simp [characterAt_of located]) holding
        (digitsRestEnd_sound separated isDigitOf after (restAt_step located))
    · cases scanned

theorem digitsEnd_none {separated : Bool} {isDigitOf : Char → Bool} {rest : List Char}
    {position : Nat} (located : restAt text position = some rest)
    (scanned : digitsEnd separated isDigitOf rest position = none) :
    characterIs text position isDigitOf = false := by
  rw [characterIs_of_rest located]
  cases rest with
  | nil => rfl
  | cons character after =>
    simp only [digitsEnd] at scanned
    split at scanned
    · cases scanned
    · simp_all

theorem Digits.holds_first {separated : Bool} {isDigitOf : Char → Bool} {start stop : Nat}
    (digits : Digits separated text isDigitOf start stop) :
    characterIs text start isDigitOf = true := by
  obtain ⟨_, atFirst, holding⟩ := digits.first
  simp [characterIs_of atFirst, holding]

theorem digitsEnd_complete {separated : Bool} {isDigitOf : Char → Bool} {rest : List Char}
    {position stop : Nat} (located : restAt text position = some rest)
    (digits : Digits separated text isDigitOf position stop) :
    ∃ after, digitsEnd separated isDigitOf rest position = some (stop, after) :=
  scanned_of digits (fun _ scanned => digitsEnd_sound located scanned)
    (fun scanned derived => by
      have holding := derived.holds_first
      rw [digitsEnd_none located scanned] at holding
      cases holding)
    Digits.deterministic

theorem fractionEnd_sound (separated : Bool) (isDigitOf : Char → Bool) (rest : List Char)
    {position : Nat} (located : restAt text position = some rest) :
    Fraction separated text isDigitOf position
      (fractionEnd separated isDigitOf rest position).1 := by
  unfold fractionEnd
  split
  · rename_i after
    split
    · rename_i scan scanned
      exact Fraction.taken (by simp [characterAt_of located])
        (digitsEnd_sound (restAt_one located rfl) scanned)
    · rename_i scanned
      refine Fraction.absent ?_
      simp [fractionFollows, digitsEnd_none (restAt_one located rfl) scanned]
  · rename_i notDot
    refine Fraction.absent ?_
    simp only [fractionFollows, Bool.and_eq_false_iff]
    left
    rw [characterIs_of_rest located]
    cases rest with
    | nil => rfl
    | cons character after =>
      simp only [List.head?_cons, Option.any_some, beq_eq_false_iff_ne, ne_eq]
      rintro rfl
      exact notDot after rfl

theorem exponentEnd_sound (separated : Bool) (rest : List Char) {position : Nat}
    (located : restAt text position = some rest) :
    Exponent separated text position (exponentEnd separated rest position).1 := by
  unfold exponentEnd
  split
  · rename_i after
    have afterLetter := restAt_one located rfl
    have sign := optionalMinusEnd_sound after afterLetter
    have signRest := restAt_consumes afterLetter (optionalMinusEnd_consumes after (position + 1))
    split
    · rename_i scan scanned
      exact Exponent.taken (by simp [characterAt_of located]) sign
        (digitsEnd_sound signRest scanned)
    · rename_i scanned
      refine Exponent.absent ?_
      have noDigit := digitsEnd_none signRest scanned
      simp only [exponentFollows, characterIs_of_rest located, characterIs_of_rest afterLetter,
        List.head?_cons, Option.any_some, beq_self_eq_true, Bool.true_and]
      unfold optionalMinusEnd at noDigit
      split at noDigit
      · rename_i others
        simp only at noDigit
        simp [characterIs_of_rest (restAt_one afterLetter rfl), isDigit] at noDigit ⊢
        exact noDigit
      · rename_i notMinus
        simp only at noDigit
        rw [characterIs_of_rest afterLetter] at noDigit
        cases after with
        | nil => rfl
        | cons character others =>
          have : character ≠ '-' := by rintro rfl; exact notMinus others rfl
          simp_all
  · rename_i notLetter
    refine Exponent.absent ?_
    simp only [exponentFollows, Bool.and_eq_false_iff]
    left
    rw [characterIs_of_rest located]
    cases rest with
    | nil => rfl
    | cons character after =>
      simp only [List.head?_cons, Option.any_some, beq_eq_false_iff_ne, ne_eq]
      rintro rfl
      exact notLetter after rfl

theorem decimalNumberEnd_sound {separated : Bool} {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : decimalNumberEnd separated rest position = some scan) :
    DecimalNumber separated text position scan.1 := by
  unfold decimalNumberEnd at scanned
  split at scanned
  · rename_i integer integerScanned
    cases scanned
    have integerRest := restAt_advances located (digitsEnd_advances integerScanned)
    exact DecimalNumber.intro (digitsEnd_sound located integerScanned)
      (fractionEnd_sound separated isDigit integer.2 integerRest)
      (exponentEnd_sound separated _ (restAt_consumes integerRest (fractionEnd_consumes _ _ _ _)))
  · cases scanned

theorem decimalNumberEnd_none {separated : Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : decimalNumberEnd separated rest position = none) :
    ¬ DecimalNumber separated text position stop := by
  intro number
  cases number with
  | intro digits _ _ =>
    obtain ⟨after, integerScanned⟩ := digitsEnd_complete located digits
    simp [decimalNumberEnd, integerScanned] at scanned

theorem decimalNumberEnd_complete {separated : Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (number : DecimalNumber separated text position stop) :
    ∃ after, decimalNumberEnd separated rest position = some (stop, after) :=
  scanned_of number (fun _ scanned => decimalNumberEnd_sound located scanned)
    (fun scanned derived => decimalNumberEnd_none located scanned derived)
    DecimalNumber.deterministic

theorem radixNumberEnd_sound {separated : Bool} {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : radixNumberEnd separated rest position = some scan) :
    RadixNumber separated text position scan.1 := by
  unfold radixNumberEnd at scanned
  split at scanned
  · rename_i radixStop afterLetter radixScanned
    split at scanned
    · rename_i integer integerScanned
      cases scanned
      have letterAt := restAt_advances located (digitsEnd_advances radixScanned)
      have signAt := restAt_one letterAt rfl
      have digitsAt := restAt_consumes signAt (optionalMinusEnd_consumes afterLetter (radixStop + 1))
      have integerAt := restAt_advances digitsAt (digitsEnd_advances integerScanned)
      exact RadixNumber.intro (digitsEnd_sound located radixScanned)
        (by simp [characterAt_of letterAt]) (optionalMinusEnd_sound afterLetter signAt)
        (digitsEnd_sound digitsAt integerScanned)
        (fractionEnd_sound separated isExtendedDigit integer.2 integerAt)
        (exponentEnd_sound separated _ (restAt_consumes integerAt (fractionEnd_consumes _ _ _ _)))
    · cases scanned
  · cases scanned

theorem radixNumberEnd_none {separated : Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (scanned : radixNumberEnd separated rest position = none) :
    ¬ RadixNumber separated text position stop := by
  intro number
  cases number with
  | intro radix letter sign digits _ _ =>
    obtain ⟨after, radixScanned⟩ := digitsEnd_complete located radix
    have letterAt := restAt_advances located (digitsEnd_advances radixScanned)
    rw [characterAt_of letterAt] at letter
    cases after with
    | nil => cases letter
    | cons character afterLetter =>
      simp only [List.head?_cons, Option.some.injEq] at letter
      subst letter
      have signAt := restAt_one letterAt rfl
      have sameSign := (optionalMinusEnd_sound afterLetter signAt).deterministic sign
      have digitsAt := restAt_consumes signAt (optionalMinusEnd_consumes afterLetter _)
      rw [sameSign] at digitsAt
      obtain ⟨_, integerScanned⟩ := digitsEnd_complete digitsAt digits
      simp only [radixNumberEnd, radixScanned] at scanned
      rw [sameSign, integerScanned] at scanned
      cases scanned

theorem radixNumberEnd_complete {separated : Bool} {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest)
    (number : RadixNumber separated text position stop) :
    ∃ after, radixNumberEnd separated rest position = some (stop, after) :=
  scanned_of number (fun _ scanned => radixNumberEnd_sound located scanned)
    (fun scanned derived => radixNumberEnd_none located scanned derived)
    RadixNumber.deterministic

theorem prefixedNumberEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : prefixedNumberEnd rest position = some scan) :
    PrefixedNumber text position scan.1 := by
  unfold prefixedNumberEnd at scanned
  split at scanned
  · rename_i letter after
    split at scanned
    · rename_i isBaseDigit prefixes
      have letterAt := restAt_one located rfl
      have digitsAt : restAt text (position + 2) = some after := by
        have stepped := restAt_step letterAt
        rwa [(baseDigits_letter prefixes).2.2.2] at stepped
      exact PrefixedNumber.intro (by simp [characterAt_of located])
        (by simp [characterAt_of letterAt]) prefixes (digitsEnd_sound digitsAt scanned)
    · cases scanned
  · cases scanned

theorem prefixedNumberEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (number : PrefixedNumber text position stop) :
    ∃ after, prefixedNumberEnd rest position = some (stop, after) := by
  cases number with
  | intro zero letter prefixes digits =>
    rw [characterAt_of located] at zero
    cases rest with
    | nil => cases zero
    | cons character after =>
      simp only [List.head?_cons, Option.some.injEq] at zero
      subst zero
      have letterRest := restAt_one located rfl
      rw [characterAt_of letterRest] at letter
      cases after with
      | nil => cases letter
      | cons base others =>
        simp only [List.head?_cons, Option.some.injEq] at letter
        subst letter
        have digitsAt : restAt text (position + 2) = some others := by
          have stepped := restAt_step letterRest
          rwa [(baseDigits_letter prefixes).2.2.2] at stepped
        obtain ⟨after, scanned⟩ := digitsEnd_complete digitsAt digits
        exact ⟨after, by simp [prefixedNumberEnd, prefixes, scanned]⟩

/-- Two characters that do not begin a list do not prefix it. -/
theorem pair_not_prefix {first second character : Char} {after : List Char}
    (absent : ∀ others, character = first → after = second :: others → False) :
    [first, second].isPrefixOf (character :: after) = false := by
  cases after with
  | nil => simp [List.isPrefixOf]
  | cons next others =>
    simp only [List.isPrefixOf, Bool.and_eq_false_iff, beq_eq_false_iff_ne, ne_eq]
    by_cases same : first = character
    · by_cases sameNext : second = next
      · subst same sameNext; exact (absent others rfl rfl).elim
      · right; left; exact sameNext
    · left; exact same

/-! ## Strings -/

theorem singleQuotedRestEnd_sound (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (∀ scan, singleQuotedRestEnd rest position = some scan →
      SingleQuotedRest text position scan.1) ∧
    (singleQuotedRestEnd rest position = none → SingleQuotedUnclosed text position) := by
  induction rest, position using singleQuotedRestEnd.induct with
  | case1 position =>
    exact ⟨fun _ scanned => by simp [singleQuotedRestEnd] at scanned,
      fun _ => SingleQuotedUnclosed.atEnd (by simp [isEnd_of located])⟩
  | case2 afterDoubled position inductionHypothesis =>
    have doubled : standsAt text position doubledQuote = true := by
      simp [standsAt_of located, doubledQuote, List.isPrefixOf]
    obtain ⟨sound, unclosed⟩ := inductionHypothesis (restAt_one (restAt_one located rfl) rfl)
    simp only [singleQuotedRestEnd]
    exact ⟨fun scan scanned => SingleQuotedRest.doubled doubled (sound scan scanned),
      fun scanned => SingleQuotedUnclosed.doubled doubled (unclosed scanned)⟩
  | case3 after position notDoubled =>
    rw [singleQuotedRestEnd.eq_3 _ _ notDoubled]
    refine ⟨fun scan scanned => ?_, fun scanned => by cases scanned⟩
    cases scanned
    exact SingleQuotedRest.close (by simp [characterAt_of located])
      (by rw [standsAt_of located]; exact pair_not_prefix (fun others _ same => notDoubled others same))
  | case4 character after position notDoubled notQuote inductionHypothesis =>
    rw [singleQuotedRestEnd.eq_4 _ _ _ notDoubled notQuote]
    obtain ⟨sound, unclosed⟩ := inductionHypothesis (restAt_step located)
    have first : characterAt text position = some character := by simp [characterAt_of located]
    exact ⟨fun scan scanned => SingleQuotedRest.character first notQuote (sound scan scanned),
      fun scanned => SingleQuotedUnclosed.character first notQuote (unclosed scanned)⟩

theorem singleQuotedRestEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (string : SingleQuotedRest text position stop) :
    ∃ after, singleQuotedRestEnd rest position = some (stop, after) :=
  scanned_of string (singleQuotedRestEnd_sound rest position located).1
    (fun scanned derived =>
      derived.not_unclosed ((singleQuotedRestEnd_sound rest position located).2 scanned))
    SingleQuotedRest.deterministic

theorem doubleQuotedRestEnd_sound (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (∀ scan, doubleQuotedRestEnd rest position = some scan →
      DoubleQuotedRest text position scan.1) ∧
    (doubleQuotedRestEnd rest position = none → DoubleQuotedUnclosed text position) := by
  induction rest generalizing position with
  | nil =>
    exact ⟨fun _ scanned => by simp [doubleQuotedRestEnd] at scanned,
      fun _ => DoubleQuotedUnclosed.atEnd (by simp [isEnd_of located])⟩
  | cons character after inductionHypothesis =>
    have first : characterAt text position = some character := by simp [characterAt_of located]
    simp only [doubleQuotedRestEnd]
    split
    · rename_i quote
      simp only [beq_iff_eq] at quote
      subst quote
      exact ⟨fun scan scanned => by cases scanned; exact DoubleQuotedRest.close first,
        fun scanned => by cases scanned⟩
    · rename_i notQuote
      simp only [beq_iff_eq] at notQuote
      obtain ⟨sound, unclosed⟩ := inductionHypothesis _ (restAt_step located)
      exact ⟨fun scan scanned => DoubleQuotedRest.character first notQuote (sound scan scanned),
        fun scanned => DoubleQuotedUnclosed.character first notQuote (unclosed scanned)⟩

/-- Where no one-character string stands after a `"`, the characters
after it say so. -/
theorem oneCharacterStringAt_false {position : Nat} {after : List Char}
    (located : restAt text position = some ('"' :: after))
    (general : ∀ inner others, after = inner :: '"' :: others → False) :
    oneCharacterStringAt text position = false := by
  have afterQuote := restAt_one located rfl
  unfold oneCharacterStringAt
  rw [characterAt_of afterQuote]
  cases after with
  | nil => rfl
  | cons inner others =>
    simp only [List.head?_cons, characterAt_of (restAt_step afterQuote), beq_eq_false_iff_ne, ne_eq]
    cases others with
    | nil => simp
    | cons next rest =>
      simp only [List.head?_cons, Option.some.injEq]
      rintro rfl
      exact general inner rest rfl

theorem doubleQuotedEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : doubleQuotedEnd rest position = some scan) : DoubleQuoted text position scan.1 := by
  unfold doubleQuotedEnd at scanned
  split at scanned
  · rename_i inner after
    cases scanned
    have innerAt := restAt_one located rfl
    exact DoubleQuoted.oneCharacter (by simp [characterAt_of located])
      (by simp [characterAt_of innerAt]) (by simp [characterAt_of (restAt_step innerAt)])
  · rename_i after general
    exact DoubleQuoted.general (by simp [characterAt_of located])
      (oneCharacterStringAt_false located general)
      ((doubleQuotedRestEnd_sound after _ (restAt_one located rfl)).1 scan scanned)
  · cases scanned

theorem doubleQuotedEnd_none {after : List Char} {position : Nat}
    (located : restAt text position = some ('"' :: after))
    (scanned : doubleQuotedEnd ('"' :: after) position = none) :
    oneCharacterStringAt text position = false ∧ DoubleQuotedUnclosed text (position + 1) := by
  have general : ∀ inner others, after = inner :: '"' :: others → False := by
    rintro inner others rfl
    simp [doubleQuotedEnd] at scanned
  rw [doubleQuotedEnd.eq_2 _ _ general] at scanned
  exact ⟨oneCharacterStringAt_false located general,
    (doubleQuotedRestEnd_sound _ _ (restAt_one located rfl)).2 scanned⟩

theorem doubleQuotedEnd_complete {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (string : DoubleQuoted text position stop) :
    ∃ after, doubleQuotedEnd rest position = some (stop, after) := by
  refine scanned_of string (fun _ scanned => doubleQuotedEnd_sound located scanned)
    (fun scanned derived => ?_) DoubleQuoted.deterministic
  have opens : characterAt text position = some '"' := by
    cases derived with
    | oneCharacter opens => exact opens
    | general opens => exact opens
  rw [characterAt_of located] at opens
  cases rest with
  | nil => cases opens
  | cons character after =>
    simp only [List.head?_cons, Option.some.injEq] at opens
    subst opens
    obtain ⟨notOneCharacter, unclosed⟩ := doubleQuotedEnd_none located scanned
    exact derived.not_unclosed notOneCharacter unclosed

/-! ## A production, read -/

/-- What `evaluateExpression` answers is what the expression reads, as
`Matches` states it. -/
theorem evaluateExpression_sound : ∀ (fuel : Nat) (expression : CharacterExpression)
    (rest : List Char) (position : Nat) (result : Option Scan),
    restAt text position = some rest →
    evaluateExpression fuel expression rest position = some result →
      Matches text position expression (result.map Prod.fst)
  | 0, _, _, _, _, _, evaluated => by simp [evaluateExpression] at evaluated
  | fuel + 1, expression, rest, position, result, located, evaluated => by
    have inner := evaluateExpression_sound fuel
    have continued {expression : CharacterExpression} {scan : Scan}
        (first : evaluateExpression fuel expression rest position = some (some scan)) :
        restAt text scan.1 = some scan.2 :=
      restAt_consumes located (evaluateExpression_consumes _ _ _ _ _ first)
    cases expression with
    | literal spelling =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i prefixed
        cases evaluated
        exact Matches.literalStands (by rw [standsAt_of located]; exact prefixed)
      · rename_i absent
        cases evaluated
        exact Matches.literalAbsent (by rw [standsAt_of located]; exact Bool.eq_false_iff.mpr absent)
    | range low high =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i character after
        split at evaluated
        · rename_i within
          cases evaluated
          exact Matches.rangeTaken (by simp [characterAt_of located]) within
        · rename_i outside
          cases evaluated
          exact Matches.rangeAbsent (by simp [characterIs_of_rest located, outside])
      · cases evaluated
        exact Matches.rangeAbsent (by simp [characterIs_of_rest located])
    | any =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · cases evaluated
        exact Matches.anyTaken (by simp [characterAt_of located])
      · cases evaluated
        exact Matches.anyAbsent (by simp [characterAt_of located])
    | characterClass name holds =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i character after
        split at evaluated
        · rename_i holding
          cases evaluated
          exact Matches.classTaken (by simp [characterAt_of located]) holding
        · rename_i failing
          cases evaluated
          exact Matches.classAbsent (by simp [characterIs_of_rest located, failing])
      · cases evaluated
        exact Matches.classAbsent (by simp [characterIs_of_rest located])
    | rule name => exact Matches.rule (inner _ _ _ _ located evaluated)
    | sequence items =>
      cases items with
      | nil =>
        simp only [evaluateExpression] at evaluated
        cases evaluated
        exact Matches.sequenceEmpty
      | cons item items =>
        simp only [evaluateExpression] at evaluated
        split at evaluated
        · rename_i scan first
          exact Matches.sequenceStep (inner _ _ _ _ located first)
            (inner _ _ _ _ (continued first) evaluated)
        · rename_i first
          cases evaluated
          exact Matches.sequenceFails (inner _ _ _ _ located first)
        · cases evaluated
    | choice alternatives =>
      cases alternatives with
      | nil =>
        simp only [evaluateExpression] at evaluated
        cases evaluated
        exact Matches.choiceEmpty
      | cons alternative alternatives =>
        simp only [evaluateExpression] at evaluated
        split at evaluated
        · rename_i scan first
          cases evaluated
          exact Matches.choiceFirst (inner _ _ _ _ located first)
        · rename_i first
          exact Matches.choiceNext (inner _ _ _ _ located first)
            (inner _ _ _ _ located evaluated)
        · cases evaluated
    | star expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i scan first
        exact Matches.starStep (inner _ _ _ _ located first)
          (inner _ _ _ _ (continued first) evaluated)
      · rename_i first
        cases evaluated
        exact Matches.starStop (inner _ _ _ _ located first)
      · cases evaluated
    | plus expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i scan first
        exact Matches.plusStep (inner _ _ _ _ located first)
          (inner _ _ _ _ (continued first) evaluated)
      · rename_i first
        cases evaluated
        exact Matches.plusFails (inner _ _ _ _ located first)
      · cases evaluated
    | optional expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i scan first
        cases evaluated
        exact Matches.optionalTaken (inner _ _ _ _ located first)
      · rename_i first
        cases evaluated
        exact Matches.optionalAbsent (inner _ _ _ _ located first)
      · cases evaluated
    | notFollowedBy expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i scan first
        cases evaluated
        exact Matches.notFails (inner _ _ _ _ located first)
      · rename_i first
        cases evaluated
        exact Matches.notSucceeds (inner _ _ _ _ located first)
      · cases evaluated
    | followedBy expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i scan first
        cases evaluated
        exact Matches.andSucceeds (inner _ _ _ _ located first)
      · rename_i first
        cases evaluated
        exact Matches.andFails (inner _ _ _ _ located first)
      · cases evaluated
    | capture name captured body =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i scan first
        have captures : takeBytes rest (scan.1 - position) =
            charactersBetween text position scan.1 := by
          simp [charactersBetween, located]
        rw [captures] at evaluated
        exact Matches.captureTaken (inner _ _ _ _ located first)
          (inner _ _ _ _ (continued first) evaluated)
      · rename_i first
        cases evaluated
        exact Matches.captureFails (inner _ _ _ _ located first)
      · cases evaluated
    | reference name =>
      simp only [evaluateExpression, Option.some.injEq] at evaluated
      subst evaluated
      exact Matches.referenceUnbound

/-- With the steps `hasFuelFor` asks, `evaluateExpression` reads an
expression to its outcome. -/
theorem evaluateExpression_total : ∀ (fuel : Nat) (expression : CharacterExpression)
    (rest : List Char) (position : Nat), hasFuelFor fuel expression = true →
      ∃ result, evaluateExpression fuel expression rest position = some result
  | 0, _, _, _, enough => by simp [hasFuelFor] at enough
  | fuel + 1, expression, rest, position, enough => by
    have inner := evaluateExpression_total fuel
    cases expression with
    | literal => simp only [evaluateExpression]; split <;> simp
    | range => simp only [evaluateExpression]; split <;> (try split) <;> simp
    | any => simp only [evaluateExpression]; split <;> simp
    | characterClass => simp only [evaluateExpression]; split <;> (try split) <;> simp
    | rule name => exact inner _ _ _ (by simpa [hasFuelFor] using enough)
    | sequence items =>
      cases items with
      | nil => simp [evaluateExpression]
      | cons item items =>
        simp only [hasFuelFor, Bool.and_eq_true] at enough
        simp only [evaluateExpression]
        obtain ⟨first, firstEvaluated⟩ := inner item rest position enough.1
        rw [firstEvaluated]
        rcases first with _ | scan
        · simp
        · exact inner _ _ _ enough.2
    | choice alternatives =>
      cases alternatives with
      | nil => simp [evaluateExpression]
      | cons alternative alternatives =>
        simp only [hasFuelFor, Bool.and_eq_true] at enough
        simp only [evaluateExpression]
        obtain ⟨first, firstEvaluated⟩ := inner alternative rest position enough.1
        rw [firstEvaluated]
        rcases first with _ | scan
        · exact inner _ _ _ enough.2
        · simp
    | star | plus | capture => simp [hasFuelFor] at enough
    | reference => simp [evaluateExpression]
    | optional expression | notFollowedBy expression | followedBy expression =>
      simp only [hasFuelFor] at enough
      simp only [evaluateExpression]
      obtain ⟨first, firstEvaluated⟩ := inner expression rest position enough
      rw [firstEvaluated]
      rcases first with _ | scan <;> simp

/-! ## NewspeakNext's strings -/

theorem hasFuelFor_escapeBody : hasFuelFor escapeFuel escapeBody = true := by decide

/-- An escape the lexer reads is one, the book's production. -/
theorem escapeEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest) (scanned : escapeEnd rest position = some scan) :
    Matches text position (.rule .escape) (some scan.1) := by
  unfold escapeEnd at scanned
  split at scanned
  · rename_i after
    split at scanned
    · rename_i read evaluated
      cases scanned
      have body := evaluateExpression_sound _ _ _ _ _ (restAt_one located rfl) evaluated
      rw [show position + 1 = position + byteLength ['\\'] from rfl] at body
      exact Matches.rule (production_escape ▸ Matches.sequenceStep
        (Matches.literalStands (by simp [standsAt_of located, List.isPrefixOf]))
        (Matches.sequenceStep body Matches.sequenceEmpty))
    · cases scanned
  · cases scanned

/-- Where the lexer reads no escape after a `\`, the book's production
fails there. -/
theorem escapeEnd_none {after : List Char} {position : Nat}
    (located : restAt text position = some ('\\' :: after))
    (scanned : escapeEnd ('\\' :: after) position = none) :
    Matches text position (.rule .escape) none := by
  obtain ⟨result, evaluated⟩ :=
    evaluateExpression_total escapeFuel escapeBody after (position + 1) hasFuelFor_escapeBody
  simp only [escapeEnd, evaluated] at scanned
  rcases result with _ | scan
  · have body := evaluateExpression_sound _ _ _ _ _ (restAt_one located rfl) evaluated
    rw [show position + 1 = position + byteLength ['\\'] from rfl] at body
    exact Matches.rule (production_escape ▸ Matches.sequenceStep
      (Matches.literalStands (by simp [standsAt_of located, List.isPrefixOf]))
      (Matches.sequenceFails body))
  · cases scanned

/-- What the lexer reads of a NewspeakNext string is what the relations
derive: the string where it closes, its refusal where it does not. -/
theorem nextStringRestEnd_sound (quote : Char) (opening : Nat) (rest : List Char)
    (position : Nat) (located : restAt text position = some rest) :
    (∀ scan, nextStringRestEnd quote opening rest position = .ok scan →
      NextStringRest quote text position scan.1) ∧
    (∀ interpolates refused, nextStringRestEnd quote opening rest position = .error refused →
      (interpolates = true → ∀ stop, ¬ NextStringHead quote text position stop) →
      NextStringFails quote interpolates text opening position refused) := by
  induction rest, position using nextStringRestEnd.induct quote with
  | case1 position =>
    refine ⟨fun _ scanned => by simp [nextStringRestEnd] at scanned,
      fun _ refused scanned _ => ?_⟩
    simp only [nextStringRestEnd, Except.error.injEq] at scanned
    subst scanned
    exact NextStringFails.atEnd (by simp [isEnd_of located])
  | case2 position character after closes =>
    simp only [beq_iff_eq] at closes
    subst closes
    rw [nextStringRestEnd]
    simp only [beq_self_eq_true, ↓reduceIte]
    refine ⟨fun scan scanned => ?_, fun _ _ scanned => (by cases scanned)⟩
    cases scanned
    exact NextStringRest.close (by simp [characterAt_of located])
  | case3 position character after notQuote breaks =>
    rw [nextStringRestEnd]
    simp only [notQuote, breaks, ↓reduceIte, Bool.false_eq_true]
    refine ⟨fun _ scanned => (by cases scanned), fun _ refused scanned _ => ?_⟩
    cases scanned
    exact NextStringFails.lineBreak (by simp [characterAt_of located]) breaks
  | case4 position character after notQuote notBreak backslash found escaped
      inductionHypothesis =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [nextStringRestEnd]
    simp only [notQuote, notBreak, beq_self_eq_true, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
      obtain ⟨sound, fails⟩ :=
        inductionHypothesis (restAt_advances located (escapeEnd_advances escaped))
      exact ⟨fun scan scanned => NextStringRest.escape (escapeEnd_sound located escaped)
          (sound scan scanned),
        fun interpolates refused scanned noHead => NextStringFails.escape
          (escapeEnd_sound located escaped)
          (fails interpolates refused scanned fun interpolating stop head =>
            noHead interpolating stop (NextStringHead.escape (escapeEnd_sound located escaped)
              head))⟩
    · rename_i same
      rw [escaped] at same
      cases same
  | case5 position character after notQuote notBreak backslash escaped =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [nextStringRestEnd]
    simp only [notQuote, notBreak, beq_self_eq_true, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
    · refine ⟨fun _ scanned => (by cases scanned), fun interpolates refused scanned noHead => ?_⟩
      cases scanned
      refine NextStringFails.invalidEscape (by simp [characterAt_of located])
        (escapeEnd_none located escaped) ?_
      cases interpolates with
      | false => exact Or.inl rfl
      | true =>
        exact Or.inr (Bool.eq_false_iff.mpr fun opens =>
          noHead rfl (position + 2) (NextStringHead.opening opens))
  | case6 position character after notQuote notBreak notBackslash inductionHypothesis =>
    rw [nextStringRestEnd]
    simp only [notQuote, notBreak, notBackslash, ↓reduceIte, Bool.false_eq_true]
    have first : characterAt text position = some character := by simp [characterAt_of located]
    simp only [beq_iff_eq] at notQuote notBackslash
    simp only [Bool.not_eq_true] at notBreak
    obtain ⟨sound, fails⟩ := inductionHypothesis (restAt_step located)
    exact ⟨fun scan scanned => NextStringRest.character first notQuote notBackslash notBreak
        (sound scan scanned),
      fun interpolates refused scanned noHead => NextStringFails.character first notQuote
        notBackslash notBreak (fails interpolates refused scanned fun interpolating stop head =>
          noHead interpolating stop
            (NextStringHead.character first notQuote notBackslash notBreak head))⟩

theorem nextStringRestEnd_complete {quote : Char} {opening : Nat} {rest : List Char}
    {position stop : Nat} (notBackslash : quote ≠ '\\') (notBreak : isLineBreak quote = false)
    (located : restAt text position = some rest)
    (string : NextStringRest quote text position stop) :
    ∃ after, nextStringRestEnd quote opening rest position = .ok (stop, after) := by
  obtain ⟨sound, fails⟩ := nextStringRestEnd_sound quote opening rest position located
  cases scanning : nextStringRestEnd quote opening rest position with
  | error refused =>
    exact (string.not_fails (interpolates := false) notBackslash notBreak
      (fails false refused scanning (fun never => by cases never))).elim
  | ok scan =>
    obtain ⟨scanStop, scanAfter⟩ := scan
    have same : scanStop = stop := (sound _ scanning).deterministic notBackslash string
    subst same
    exact ⟨scanAfter, rfl⟩

theorem closedScan_sound {quote : Char} {opening : Nat} {rest : List Char} {position : Nat}
    {scan : Scan} (located : restAt text position = some rest)
    (scanned : closedScan (nextStringRestEnd quote opening rest position) = some scan) :
    NextStringRest quote text position scan.1 := by
  unfold closedScan at scanned
  split at scanned
  · rename_i found same
    cases scanned
    exact (nextStringRestEnd_sound quote opening rest position located).1 _ same
  · cases scanned

/-! ## NewspeakNext's multi-line strings -/

theorem lineBreak_cases {character : Char} (breaks : isLineBreak character = true) :
    character = '\n' ∨ character = '\r' := by
  simpa [isLineBreak] using breaks

theorem lineEndingEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest) (scanned : lineEndingEnd rest position = some scan) :
    LineEnding text position scan.1 := by
  unfold lineEndingEnd at scanned
  split at scanned
  · rename_i stands
    cases scanned
    exact LineEnding.carriageReturnLineFeed (by rw [standsAt_of located]; exact stands)
  · rename_i alone
    split at scanned
    · rename_i character after
      split at scanned
      · rename_i breaks
        cases scanned
        have first : characterAt text position = some character := by simp [characterAt_of located]
        rcases lineBreak_cases breaks with rfl | rfl
        · exact LineEnding.lineFeed first
        · exact LineEnding.carriageReturn first
            (by rw [standsAt_of located]; exact Bool.eq_false_iff.mpr alone)
      · cases scanned
    · cases scanned

theorem lineEndingEnd_none {rest : List Char} {position : Nat}
    (located : restAt text position = some rest) (scanned : lineEndingEnd rest position = none) :
    characterIs text position isLineBreak = false := by
  rw [characterIs_of_rest located]
  unfold lineEndingEnd at scanned
  split at scanned
  · cases scanned
  · split at scanned
    · split at scanned
      · cases scanned
      · rename_i notBreak
        simpa using notBreak
    · rfl

theorem run_takeWhile_indentation : ∀ (rest : List Char) {position : Nat},
    restAt text position = some rest →
    Run text isIndentation position (position + (rest.takeWhile isIndentation).length)
  | [], position, located => .stop (by simp [characterIs_of_rest located])
  | character :: after, position, located => by
    cases indented : isIndentation character
    · simp only [List.takeWhile_cons, indented]
      exact .stop (by simp [characterIs_of_rest located, indented])
    · have single : character.utf8Size = 1 := by
        simp only [isIndentation, Bool.or_eq_true, beq_iff_eq] at indented
        rcases indented with rfl | rfl <;> rfl
      have rest := run_takeWhile_indentation after (restAt_step located)
      rw [single] at rest
      simp only [List.takeWhile_cons, indented, ↓reduceIte, List.length_cons]
      rw [show position + ((after.takeWhile isIndentation).length + 1) =
        position + 1 + (after.takeWhile isIndentation).length by omega]
      exact .step (by simp [characterAt_of located]) indented (by rw [← single]; rw [single]; exact rest)

theorem continuationEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (backslash : characterAt text position = some '\\')
    (located : restAt text (position + 1) = some rest)
    (scanned : continuationEnd rest (position + 1) = some scan) :
    Continuation text position scan.1 ∧ restAt text scan.1 = some scan.2 := by
  have spaces := run_takeWhile_indentation rest located
  have dropped : restAt text (position + 1 + (rest.takeWhile isIndentation).length) =
      some (rest.dropWhile isIndentation) :=
    restAt_consumes located ⟨rest.takeWhile isIndentation,
      (List.takeWhile_append_dropWhile).symm, by rw [takeWhile_indentation_bytes]⟩
  unfold continuationEnd at scanned
  exact ⟨.intro backslash spaces (lineEndingEnd_sound dropped scanned),
    restAt_advances dropped (lineEndingEnd_advances scanned)⟩

theorem continuationEnd_none {rest : List Char} {position : Nat}
    (located : restAt text (position + 1) = some rest)
    (scanned : continuationEnd rest (position + 1) = none) :
    ¬∃ next, Continuation text position next := by
  rintro ⟨next, continued⟩
  cases continued with
  | intro _ spaces ending =>
    cases spaces.deterministic (run_takeWhile_indentation rest located)
    have dropped : restAt text (position + 1 + (rest.takeWhile isIndentation).length) =
        some (rest.dropWhile isIndentation) :=
      restAt_consumes located ⟨rest.takeWhile isIndentation,
        (List.takeWhile_append_dropWhile).symm, by rw [takeWhile_indentation_bytes]⟩
    unfold continuationEnd at scanned
    have notBreak := lineEndingEnd_none dropped scanned
    rw [ending.breaks] at notBreak
    cases notBreak

theorem lineRestEnd_sound (opening : Nat) (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (∀ scan, lineRestEnd opening rest position = .ok scan → LineRest text position scan.1) ∧
    (∀ refused, lineRestEnd opening rest position = .error refused →
      (∀ stop, ¬ LineHeadRest text position stop) →
      LineRestFails text opening position refused) := by
  induction rest, position using lineRestEnd.induct with
  | case1 position =>
    refine ⟨fun _ scanned => by simp [lineRestEnd] at scanned, fun refused scanned _ => ?_⟩
    simp only [lineRestEnd, Except.error.injEq] at scanned
    subst scanned
    exact LineRestFails.atEnd (by simp [isEnd_of located])
  | case2 position character after found ending =>
    rw [lineRestEnd, ending]
    refine ⟨fun scan scanned => ?_, fun _ scanned _ => (by cases scanned)⟩
    cases scanned
    exact LineRest.ending (lineEndingEnd_sound located ending)
  | case3 position character after noEnding closing =>
    rw [lineRestEnd, noEnding]
    simp only [closing, ↓reduceIte]
    refine ⟨fun _ scanned => (by cases scanned), fun refused scanned _ => ?_⟩
    cases scanned
    exact LineRestFails.closing (by rw [standsAt_of located]; exact closing)
  | case4 position character after noEnding notClosing backslash found ending closes =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [lineRestEnd, noEnding]
    simp only [notClosing, beq_self_eq_true, ending, closes, ↓reduceIte, Bool.false_eq_true]
    refine ⟨fun _ scanned => (by cases scanned), fun refused scanned _ => ?_⟩
    cases scanned
    obtain ⟨continued, located'⟩ := continuationEnd_sound (by simp [characterAt_of located])
      (restAt_one located rfl) ending
    exact LineRestFails.lastContinuation continued (by simp [closesAt, located', closes])
  | case5 position character after noEnding notClosing backslash found ending notCloses =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [lineRestEnd, noEnding]
    simp only [notClosing, beq_self_eq_true, ending, notCloses, ↓reduceIte, Bool.false_eq_true]
    refine ⟨fun scan scanned => ?_, fun _ scanned _ => (by cases scanned)⟩
    cases scanned
    obtain ⟨continued, located'⟩ := continuationEnd_sound (by simp [characterAt_of located])
      (restAt_one located rfl) ending
    exact LineRest.continuation continued
      (by simp [closesAt, located', notCloses])
  | case6 position character after noEnding notClosing backslash noContinuation found escaped
      inductionHypothesis =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [lineRestEnd, noEnding]
    simp only [notClosing, beq_self_eq_true, noContinuation, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
      obtain ⟨sound, fails⟩ :=
        inductionHypothesis (restAt_advances located (escapeEnd_advances escaped))
      exact ⟨fun scan scanned => LineRest.escape (escapeEnd_sound located escaped)
          (sound scan scanned),
        fun refused scanned noHead => LineRestFails.escape (escapeEnd_sound located escaped)
          (fails refused scanned fun stop head =>
            noHead stop (LineHeadRest.escape (escapeEnd_sound located escaped) head))⟩
    · rename_i same
      rw [escaped] at same
      cases same
  | case7 position character after noEnding notClosing backslash noContinuation escaped =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [lineRestEnd, noEnding]
    simp only [notClosing, beq_self_eq_true, noContinuation, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
    · refine ⟨fun _ scanned => (by cases scanned), fun refused scanned noHead => ?_⟩
      cases scanned
      exact LineRestFails.invalidEscape (by simp [characterAt_of located])
        (continuationEnd_none (restAt_one located rfl) noContinuation)
        (escapeEnd_none located escaped)
        (Bool.eq_false_iff.mpr fun opens => noHead _ (LineHeadRest.opening opens))
  | case8 position character after noEnding notClosing notBackslash inductionHypothesis =>
    rw [lineRestEnd, noEnding]
    simp only [notClosing, notBackslash, ↓reduceIte, Bool.false_eq_true]
    have first : characterAt text position = some character := by simp [characterAt_of located]
    have notBreak : isLineBreak character = false := by
      have := lineEndingEnd_none located noEnding
      simpa [characterIs_of first] using this
    have notTriple : standsAt text position tripleQuote = false := by
      rw [standsAt_of located]
      exact Bool.eq_false_iff.mpr notClosing
    simp only [beq_iff_eq] at notBackslash
    obtain ⟨sound, fails⟩ := inductionHypothesis (restAt_step located)
    exact ⟨fun scan scanned => LineRest.character first notBackslash notBreak notTriple
        (sound scan scanned),
      fun refused scanned noHead => LineRestFails.character first notBackslash notBreak notTriple
        (fails refused scanned fun stop head =>
          noHead stop (LineHeadRest.character first notBackslash notBreak notTriple head))⟩

theorem all_takeWhile (holds : Char → Bool) : ∀ (characters : List Char),
    (characters.takeWhile holds).all holds = true
  | [] => rfl
  | character :: after => by
    simp only [List.takeWhile_cons]
    cases holding : holds character
    · rfl
    · simp [holding, all_takeWhile holds after]

theorem closesAt_of_rest {position : Nat} {rest : List Char}
    (located : restAt text position = some rest) :
    closesAt text position = tripleQuote.isPrefixOf (rest.dropWhile isIndentation) := by
  simp [closesAt, located]

theorem multiLineLinesEnd_sound (opening : Nat) (read : List (Nat × List Char)) (rest : List Char)
    (position : Nat) (located : restAt text position = some rest) :
    (∀ scan, multiLineLinesEnd opening read rest position = .ok scan →
      ∃ lines, scan.lines = read.reverse ++ lines ∧
        MultiLineLines text position (lines.map Prod.fst) scan.indentation scan.closingStart ∧
        (∀ entry ∈ lines, restAt text entry.1 = some entry.2) ∧
        scan.stop = scan.closingStart + byteLength (scan.indentation ++ tripleQuote)) ∧
    (∀ refused, multiLineLinesEnd opening read rest position = .error refused →
      (∀ starts stop, ¬ MultiLineHeadLines text position starts stop) →
      MultiLineFails text opening position refused) := by
  induction read, rest, position using multiLineLinesEnd.induct opening with
  | case1 read rest position closes =>
    rw [multiLineLinesEnd]
    simp only [closes, ↓reduceIte]
    refine ⟨fun scan scanned => ?_, fun _ scanned _ => (by cases scanned)⟩
    cases scanned
    refine ⟨[], by simp, MultiLineLines.closing (all_takeWhile _ _) ?_, by simp, rfl⟩
    rw [standsAt_of located]
    exact List.isPrefixOf_iff_prefix.mpr ⟨_, (takeWhile_dropWhile_closing closes).symm⟩
  | case2 read rest position notClosing scan found inductionHypothesis =>
    rw [multiLineLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte]
    have notCloses : closesAt text position = false := by
      rw [closesAt_of_rest located]
      exact Bool.eq_false_iff.mpr notClosing
    have line := (lineRestEnd_sound opening rest position located).1 scan found
    obtain ⟨sound, fails⟩ :=
      inductionHypothesis (restAt_advances located (lineRestEnd_advances found))
    split
    · rename_i other same
      rw [found] at same
      cases same
      refine ⟨fun result scanned => ?_, fun refused scanned noHead =>
        MultiLineFails.line notCloses line (fails refused scanned fun starts stop head =>
          noHead _ stop (MultiLineHeadLines.line notCloses line head))⟩
      obtain ⟨lines, listed, more, entries, stops⟩ := sound result scanned
      refine ⟨(position, rest) :: lines, by simp [listed], MultiLineLines.line notCloses line more,
        ?_, stops⟩
      intro entry member
      rcases List.mem_cons.mp member with rfl | member
      · exact located
      · exact entries entry member
    · rename_i other same
      rw [found] at same
      cases same
  | case3 read rest position notClosing refused found =>
    rw [multiLineLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte]
    have notCloses : closesAt text position = false := by
      rw [closesAt_of_rest located]
      exact Bool.eq_false_iff.mpr notClosing
    split
    · rename_i other same
      rw [found] at same
      cases same
    · rename_i other same
      rw [found] at same
      cases same
      refine ⟨fun _ scanned => (by cases scanned), fun other scanned noHead => ?_⟩
      cases scanned
      exact MultiLineFails.lineFails notCloses
        ((lineRestEnd_sound opening rest position located).2 _ found fun stop head =>
          noHead _ stop (MultiLineHeadLines.head notCloses head))

theorem firstUnindented_eq (indentation : List Char) : ∀ (lines : List (Nat × List Char)),
    (∀ entry ∈ lines, restAt text entry.1 = some entry.2) →
    firstUnindented indentation lines =
      (lines.map Prod.fst).find? (fun line => !lineIndented text indentation line)
  | [], _ => rfl
  | (line, rest) :: others, located => by
    have here := located (line, rest) (List.mem_cons_self ..)
    have indented : lineIndented text indentation line =
        (blankRest rest || indentation.isPrefixOf rest) := by
      simp [lineIndented, isBlankLine, standsAt, here]
    rw [firstUnindented, List.map_cons, List.find?_cons, indented,
      firstUnindented_eq indentation others
        (fun entry member => located entry (List.mem_cons_of_mem _ member))]
    cases blankRest rest || indentation.isPrefixOf rest <;> rfl

theorem restAt_past_tripleQuote {opening : Nat} {after : List Char}
    (located : restAt text opening = some ('"' :: '"' :: '"' :: after)) :
    restAt text (opening + 3) = some after :=
  restAt_one (restAt_one (restAt_one located rfl) rfl) rfl

theorem multiLineStringEnd_sound {opening : Nat} {after : List Char}
    (located : restAt text opening = some ('"' :: '"' :: '"' :: after)) :
    (∀ scan, multiLineStringEnd opening after = .ok scan → MultiLineString text opening scan.1) ∧
    (∀ refused, multiLineStringEnd opening after = .error refused →
      (∀ stop frame, ¬ InterpolationHead text opening stop frame) →
      MultiLineRefused text opening refused) := by
  have opens : standsAt text opening tripleQuote = true := by
    simp [standsAt_of located, tripleQuote, List.isPrefixOf]
  have afterQuotes := restAt_past_tripleQuote located
  unfold multiLineStringEnd
  split
  · rename_i noEnding
    refine ⟨fun _ scanned => (by cases scanned), fun refused scanned _ => ?_⟩
    cases scanned
    exact MultiLineRefused.noLineBreak opens (lineEndingEnd_none afterQuotes noEnding)
  · rename_i first ending
    have lineEnding := lineEndingEnd_sound afterQuotes ending
    obtain ⟨sound, fails⟩ := multiLineLinesEnd_sound opening [] first.2 first.1
      (restAt_advances afterQuotes (lineEndingEnd_advances ending))
    split
    · rename_i refused scanned
      refine ⟨fun _ scanned => (by cases scanned), fun other refusing noHead => ?_⟩
      cases refusing
      exact MultiLineRefused.fails opens lineEnding (fails refused scanned fun starts stop head =>
        noHead stop _ (InterpolationHead.multiLine opens lineEnding head))
    · rename_i scan scanned
      obtain ⟨lines, listed, read, entries, stops⟩ := sound scan scanned
      simp only [List.reverse_nil, List.nil_append] at listed
      have found := firstUnindented_eq (text := text) scan.indentation lines entries
      split
      · rename_i line unindented
        refine ⟨fun _ scanned => (by cases scanned), fun refused refusing _ => ?_⟩
        cases refusing
        rw [listed, found] at unindented
        exact MultiLineRefused.unindented opens lineEnding read unindented
      · rename_i indented
        refine ⟨fun result scanned => ?_, fun _ scanned _ => (by cases scanned)⟩
        cases scanned
        rw [listed, found, List.find?_eq_none] at indented
        have all : (lines.map Prod.fst).all (lineIndented text scan.indentation) = true := by
          rw [List.all_eq_true]
          intro line member
          simpa using indented line member
        simp only
        rw [stops]
        exact MultiLineString.intro opens lineEnding read all

theorem multiLineStringEnd_complete {opening stop : Nat} {after : List Char}
    (located : restAt text opening = some ('"' :: '"' :: '"' :: after))
    (string : MultiLineString text opening stop) :
    ∃ left, multiLineStringEnd opening after = .ok (stop, left) := by
  obtain ⟨sound, fails⟩ := multiLineStringEnd_sound located
  cases scanning : multiLineStringEnd opening after with
  | error refused =>
    refine (string.not_refused (fails refused scanning fun headStop frame head => ?_)).elim
    cases head with
    | single quote _ =>
      have := characterAt_of located
      simp_all
    | double _ notMultiLine _ =>
      simp [standsAt_of located, tripleQuote, List.isPrefixOf] at notMultiLine
    | multiLine _ ending lines =>
      cases string with
      | intro _ otherEnding otherLines _ =>
        cases ending.deterministic otherEnding
        exact otherLines.not_head lines
  | ok scan =>
    obtain ⟨scanStop, scanAfter⟩ := scan
    have same : scanStop = stop := (sound _ scanning).deterministic string
    subst same
    exact ⟨scanAfter, rfl⟩

/-- Where `"""` stands, the rest holds it and what the lexer reads past
it. -/
theorem rest_of_tripleQuote {position : Nat} {rest : List Char}
    (located : restAt text position = some rest)
    (opens : standsAt text position tripleQuote = true) :
    ∃ after, rest = '"' :: '"' :: '"' :: after := by
  rw [standsAt_of located] at opens
  rcases rest with _ | ⟨first, _ | ⟨second, _ | ⟨third, after⟩⟩⟩
  all_goals simp only [tripleQuote, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq,
    Bool.false_eq_true, and_false] at opens
  obtain ⟨rfl, rfl, rfl, -⟩ := opens
  exact ⟨after, rfl⟩

/-- The multi-line string the lexer reads after a `"` that `"""` begins. -/
theorem multiLineCandidate_sound {position : Nat} {after : List Char} {scan : Scan}
    (located : restAt text position = some ('"' :: after))
    (triple : tripleQuote.isPrefixOf ('"' :: after) = true)
    (scanned : closedScan (multiLineStringEnd position (after.drop 2)) = some scan) :
    MultiLineString text position scan.1 := by
  obtain ⟨more, equation⟩ := rest_of_tripleQuote located (by rw [standsAt_of located]; exact triple)
  simp only [List.cons.injEq, true_and] at equation
  subst equation
  unfold closedScan at scanned
  split at scanned
  · rename_i found same
    cases scanned
    exact (multiLineStringEnd_sound located).1 _ same
  · cases scanned

/-- A symbol's string the lexer reads in `dialect` is a symbol's body. -/
theorem symbolStringEnd_sound {rest : List Char} {position : Nat} {scan : Scan}
    (located : restAt text position = some rest)
    (scanned : symbolStringEnd dialect rest position = some scan) :
    SymbolBody dialect text position scan.1 := by
  unfold symbolStringEnd at scanned
  split at scanned
  all_goals (try split at scanned)
  · exact SymbolBody.string rfl (by simp [characterAt_of located])
      ((singleQuotedRestEnd_sound _ _ (restAt_one located rfl)).1 scan scanned)
  · exact SymbolBody.nextSingleQuoted rfl (by simp [characterAt_of located])
      (closedScan_sound (restAt_one located rfl) scanned)
  · cases scanned
  · split at scanned
    · cases scanned
    · rename_i notTriple
      exact SymbolBody.nextDoubleQuoted rfl (by simp [characterAt_of located])
        (by rw [standsAt_of located]; exact Bool.eq_false_iff.mpr notTriple)
        (closedScan_sound (restAt_one located rfl) scanned)
  · cases scanned

/-! ## NewspeakNext's raw strings -/

theorem rawPrefixStands_of_rest {position : Nat} {rest : List Char}
    (located : restAt text position = some rest) :
    rawPrefixStands dialect text position = rawPrefixHere dialect rest := by
  simp [rawPrefixStands, rawPrefixHere, rawPrefixAt, located, Bool.and_comm]

/-- Where a raw string's prefix stands, the rest begins with its `r`. -/
theorem rest_of_rawPrefix {position : Nat} {rest : List Char}
    (located : restAt text position = some rest) (raw : rawPrefixAt text position = true) :
    ∃ after, rest = 'r' :: after ∧ rawPrefixOf rest = true := by
  have prefixed : rawPrefixOf rest = true := by simpa [rawPrefixAt, located] using raw
  cases rest with
  | nil => simp [rawPrefixOf] at prefixed
  | cons first after =>
    by_cases isR : first = 'r'
    · subst isR
      exact ⟨after, rfl, prefixed⟩
    · exfalso
      revert prefixed
      unfold rawPrefixOf
      split
      · rename_i more equation
        simp only [List.cons.injEq] at equation
        exact absurd equation.1 isR
      · simp

/-- Where no raw string's prefix stands, the lexer reads no raw prefix
here. -/
theorem rawPrefixHere_of_not_at {position : Nat} {rest : List Char}
    (located : restAt text position = some rest) (notRaw : rawPrefixAt text position = false) :
    rawPrefixHere dialect rest = false := by
  have prefixed : rawPrefixOf rest = false := by simpa [rawPrefixAt, located] using notRaw
  simp [rawPrefixHere, prefixed]

theorem rawRestEnd_sound {quote : Char} {more : List Char} (opening : Nat)
    (notBreak : isLineBreak quote = false) :
    ∀ (rest : List Char) (position : Nat), restAt text position = some rest →
    (∀ scan, rawRestEnd (quote :: more) opening rest position = .ok scan →
      RawRest (quote :: more) text position scan.1) ∧
    (∀ refused, rawRestEnd (quote :: more) opening rest position = .error refused →
      RawFails (quote :: more) text opening position refused)
  | [], position, located => by
    refine ⟨fun _ scanned => (by simp [rawRestEnd] at scanned), fun refused scanned => ?_⟩
    simp only [rawRestEnd, Except.error.injEq] at scanned
    subst scanned
    exact RawFails.atEnd (by simp [isEnd_of located])
  | character :: after, position, located => by
    have first : characterAt text position = some character := by simp [characterAt_of located]
    unfold rawRestEnd
    split
    · rename_i closes
      refine ⟨fun scan scanned => ?_, fun _ scanned => (by cases scanned)⟩
      cases scanned
      exact RawRest.close (by rw [standsAt_of located]; exact closes)
    · rename_i notCloses
      have notClosing : standsAt text position (quote :: more) = false := by
        rw [standsAt_of located]
        exact Bool.eq_false_iff.mpr notCloses
      split
      · rename_i breaks
        refine ⟨fun _ scanned => (by cases scanned), fun refused scanned => ?_⟩
        cases scanned
        exact RawFails.lineBreak first breaks
      · rename_i notBreaks
        have notLineBreak : isLineBreak character = false := Bool.eq_false_iff.mpr notBreaks
        obtain ⟨sound, fails⟩ :=
          rawRestEnd_sound opening notBreak after _ (restAt_step located)
        exact ⟨fun scan scanned => RawRest.character first notLineBreak notClosing
            (sound scan scanned),
          fun refused scanned => RawFails.character first notLineBreak notClosing
            (fails refused scanned)⟩

theorem rawLineRestEnd_sound {closing : List Char} (opening : Nat) :
    ∀ (rest : List Char) (position : Nat), restAt text position = some rest →
    (∀ scan, rawLineRestEnd closing opening rest position = .ok scan →
      RawLineRest closing text position scan.1) ∧
    (∀ refused, rawLineRestEnd closing opening rest position = .error refused →
      RawLineRestFails closing text opening position refused)
  | [], position, located => by
    refine ⟨fun _ scanned => (by simp [rawLineRestEnd] at scanned), fun refused scanned => ?_⟩
    simp only [rawLineRestEnd, Except.error.injEq] at scanned
    subst scanned
    exact RawLineRestFails.atEnd (by simp [isEnd_of located])
  | character :: after, position, located => by
    have first : characterAt text position = some character := by simp [characterAt_of located]
    unfold rawLineRestEnd
    split
    · rename_i scan ending
      refine ⟨fun result scanned => ?_, fun _ scanned => (by cases scanned)⟩
      cases scanned
      exact RawLineRest.ending (lineEndingEnd_sound located ending)
    · rename_i noEnding
      have notLineBreak : isLineBreak character = false := by
        have := lineEndingEnd_none located noEnding
        simpa [characterIs_of first] using this
      split
      · rename_i closes
        refine ⟨fun _ scanned => (by cases scanned), fun refused scanned => ?_⟩
        cases scanned
        exact RawLineRestFails.closing (by rw [standsAt_of located]; exact closes)
      · rename_i notCloses
        have notClosing : standsAt text position closing = false := by
          rw [standsAt_of located]
          exact Bool.eq_false_iff.mpr notCloses
        obtain ⟨sound, fails⟩ := rawLineRestEnd_sound opening after _ (restAt_step located)
        exact ⟨fun scan scanned => RawLineRest.character first notLineBreak notClosing
            (sound scan scanned),
          fun refused scanned => RawLineRestFails.character first notLineBreak notClosing
            (fails refused scanned)⟩

theorem rawClosesAt_of_rest {closing : List Char} {position : Nat} {rest : List Char}
    (located : restAt text position = some rest) :
    rawClosesAt closing text position = closing.isPrefixOf (rest.dropWhile isIndentation) := by
  simp [rawClosesAt, located]

theorem rawLinesEnd_sound (closing : List Char) (opening : Nat) (read : List (Nat × List Char))
    (rest : List Char) (position : Nat) (located : restAt text position = some rest) :
    (∀ scan, rawLinesEnd closing opening read rest position = .ok scan →
      ∃ lines, scan.lines = read.reverse ++ lines ∧
        RawLines closing text position (lines.map Prod.fst) scan.indentation scan.closingStart ∧
        (∀ entry ∈ lines, restAt text entry.1 = some entry.2) ∧
        scan.stop = scan.closingStart + byteLength (scan.indentation ++ closing)) ∧
    (∀ refused, rawLinesEnd closing opening read rest position = .error refused →
      RawLinesFail closing text opening position refused) := by
  induction read, rest, position using rawLinesEnd.induct closing opening with
  | case1 read rest position closes =>
    rw [rawLinesEnd]
    simp only [closes, ↓reduceIte]
    refine ⟨fun scan scanned => ?_, fun _ scanned => (by cases scanned)⟩
    cases scanned
    refine ⟨[], by simp, RawLines.closing (all_takeWhile _ _) ?_, by simp, rfl⟩
    rw [standsAt_of located]
    exact List.isPrefixOf_iff_prefix.mpr ⟨_, (takeWhile_dropWhile_before closes).symm⟩
  | case2 read rest position notClosing scan found inductionHypothesis =>
    rw [rawLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte]
    have notCloses : rawClosesAt closing text position = false := by
      rw [rawClosesAt_of_rest located]
      exact Bool.eq_false_iff.mpr notClosing
    have line := (rawLineRestEnd_sound opening rest position located).1 scan found
    obtain ⟨sound, fails⟩ :=
      inductionHypothesis (restAt_advances located (rawLineRestEnd_advances found))
    split
    · rename_i other same
      rw [found] at same
      cases same
      refine ⟨fun result scanned => ?_, fun refused scanned =>
        RawLinesFail.line notCloses line (fails refused scanned)⟩
      obtain ⟨lines, listed, more, entries, stops⟩ := sound result scanned
      refine ⟨(position, rest) :: lines, by simp [listed], RawLines.line notCloses line more,
        ?_, stops⟩
      intro entry member
      rcases List.mem_cons.mp member with rfl | member
      · exact located
      · exact entries entry member
    · rename_i other same
      rw [found] at same
      cases same
  | case3 read rest position notClosing refused found =>
    rw [rawLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte]
    have notCloses : rawClosesAt closing text position = false := by
      rw [rawClosesAt_of_rest located]
      exact Bool.eq_false_iff.mpr notClosing
    split
    · rename_i other same
      rw [found] at same
      cases same
    · rename_i other same
      rw [found] at same
      cases same
      refine ⟨fun _ scanned => (by cases scanned), fun other scanned => ?_⟩
      cases scanned
      exact RawLinesFail.lineFails notCloses
        ((rawLineRestEnd_sound opening rest position located).2 _ found)

theorem rawMultiLineStringEnd_sound {opening count : Nat} {afterTriple : List Char}
    (opens : standsAt text opening (rawMultiLineOpening count) = true)
    (located : restAt text (opening + 4 + count) = some afterTriple) :
    (∀ scan, rawMultiLineStringEnd opening count afterTriple = .ok scan →
      RawMultiLineString text opening scan.1) ∧
    (∀ refused, rawMultiLineStringEnd opening count afterTriple = .error refused →
      RawRefused text opening refused) := by
  unfold rawMultiLineStringEnd
  split
  · rename_i noEnding
    refine ⟨fun _ scanned => (by cases scanned), fun refused scanned => ?_⟩
    cases scanned
    exact RawRefused.noLineBreak opens (lineEndingEnd_none located noEnding)
  · rename_i first ending
    have lineEnding := lineEndingEnd_sound located ending
    obtain ⟨sound, fails⟩ := rawLinesEnd_sound (rawClosing count) opening [] first.2 first.1
      (restAt_advances located (lineEndingEnd_advances ending))
    split
    · rename_i refused scanned
      refine ⟨fun _ scanned => (by cases scanned), fun other refusing => ?_⟩
      cases refusing
      exact RawRefused.fails opens lineEnding (fails refused scanned)
    · rename_i scan scanned
      obtain ⟨lines, listed, read, entries, stops⟩ := sound scan scanned
      simp only [List.reverse_nil, List.nil_append] at listed
      have found := firstUnindented_eq (text := text) scan.indentation lines entries
      split
      · rename_i line unindented
        refine ⟨fun _ scanned => (by cases scanned), fun refused refusing => ?_⟩
        cases refusing
        rw [listed, found] at unindented
        exact RawRefused.unindented opens lineEnding read unindented
      · rename_i indented
        refine ⟨fun result scanned => ?_, fun _ scanned => (by cases scanned)⟩
        cases scanned
        rw [listed, found, List.find?_eq_none] at indented
        have all : (lines.map Prod.fst).all (lineIndented text scan.indentation) = true := by
          rw [List.all_eq_true]
          intro line member
          simpa using indented line member
        simp only
        rw [stops]
        exact RawMultiLineString.intro opens lineEnding read all

theorem takeWhile_hash_eq : ∀ (characters : List Char),
    characters.takeWhile (· == '#') = hashSigns (characters.takeWhile (· == '#')).length
  | [] => rfl
  | character :: after => by
    simp only [List.takeWhile_cons]
    by_cases hash : character = '#'
    · subst hash
      simp only [beq_self_eq_true, ↓reduceIte, List.length_cons, hashSigns,
        List.replicate_succ, List.cons.injEq, true_and]
      exact takeWhile_hash_eq after
    · simp [hash, hashSigns]

theorem isPrefixOf_append_same (first second third : List Char) :
    (first ++ second).isPrefixOf (first ++ third) = second.isPrefixOf third := by
  induction first with
  | nil => rfl
  | cons character more inductionHypothesis => simpa [List.isPrefixOf] using inductionHypothesis

/-- A raw string the lexer reads from its `r` is one, and its refusal
the relation's. -/
theorem rawStringEnd_sound {opening : Nat} {after : List Char}
    (located : restAt text opening = some ('r' :: after))
    (raw : rawPrefixOf ('r' :: after) = true) :
    (∀ scan, rawStringEnd opening after = .ok scan →
      RawString text opening scan.1 ∨ RawMultiLineString text opening scan.1) ∧
    (∀ refused, rawStringEnd opening after = .error refused →
      RawRefused text opening refused) := by
  have afterR := restAt_one located rfl
  unfold rawStringEnd
  split
  · rename_i more
    have opens : standsAt text opening ['r', '\''] = true := by
      simp [standsAt_of located, List.isPrefixOf]
    obtain ⟨sound, fails⟩ :=
      rawRestEnd_sound (quote := '\'') (more := []) opening rfl more (opening + 2)
        (restAt_one afterR rfl)
    exact ⟨fun scan scanned => Or.inl (RawString.single opens (sound scan scanned)),
      fun refused scanned => RawRefused.single opens (fails refused scanned)⟩
  · rename_i notSingle
    simp only
    generalize counted : (after.takeWhile (· == '#')).length = count
    have split : after = hashSigns count ++ after.dropWhile (· == '#') := by
      rw [← counted, ← takeWhile_hash_eq, List.takeWhile_append_dropWhile]
    have hashesLocated : restAt text (opening + 1 + count) = some (after.dropWhile (· == '#')) := by
      have := restAt_consumes afterR (consumes_hashes after (opening + 1))
      rwa [counted] at this
    generalize dropped : after.dropWhile (· == '#') = afterHashes at split hashesLocated ⊢
    subst split
    split
    · rename_i triple
      rcases afterHashes with _ | ⟨first, _ | ⟨second, _ | ⟨third, more⟩⟩⟩
      all_goals simp only [tripleQuote, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq,
        Bool.false_eq_true, and_false] at triple
      obtain ⟨rfl, rfl, rfl, -⟩ := triple
      have opens : standsAt text opening (rawMultiLineOpening count) = true := by
        rw [standsAt_of located]
        exact (isPrefixOf_append_same ('r' :: hashSigns count) tripleQuote _).trans
          (by simp [tripleQuote, List.isPrefixOf])
      have afterTriple : restAt text (opening + 4 + count) = some more := by
        have := restAt_one (restAt_one (restAt_one hashesLocated rfl) rfl) rfl
        rwa [show opening + 1 + count + 1 + 1 + 1 = opening + 4 + count by omega] at this
      simp only [List.drop_succ_cons, List.drop_zero]
      obtain ⟨sound, fails⟩ := rawMultiLineStringEnd_sound opens afterTriple
      exact ⟨fun scan scanned => Or.inr (sound scan scanned), fails⟩
    · rename_i notTriple
      split
      · rename_i more
        have opens : standsAt text opening (rawOpening count) = true := by
          rw [standsAt_of located]
          exact (isPrefixOf_append_same ('r' :: hashSigns count) ['"'] _).trans
            (by simp [List.isPrefixOf])
        have notMultiLine : standsAt text (opening + 1 + count) tripleQuote = false := by
          rw [standsAt_of hashesLocated]
          exact Bool.eq_false_iff.mpr notTriple
        have afterQuote : restAt text (opening + 2 + count) = some more := by
          have := restAt_one hashesLocated rfl
          rwa [show opening + 1 + count + 1 = opening + 2 + count by omega] at this
        obtain ⟨sound, fails⟩ :=
          rawRestEnd_sound (quote := '"') (more := hashSigns count) opening rfl more _ afterQuote
        exact ⟨fun scan scanned => Or.inl (RawString.double opens notMultiLine (sound scan scanned)),
          fun refused scanned => RawRefused.double opens notMultiLine (fails refused scanned)⟩
      · rename_i notQuote
        exfalso
        simp only [rawPrefixOf, Bool.or_eq_true, beq_iff_eq] at raw
        rcases raw with single | quote
        · cases count with
          | zero =>
            cases afterHashes with
            | nil => simp [hashSigns] at single
            | cons first more =>
              simp only [hashSigns, List.replicate, List.nil_append, List.head?_cons,
                Option.some.injEq] at single
              subst single
              exact notSingle more rfl
          | succ count => simp [hashSigns, List.replicate_succ] at single
        · rw [dropped] at quote
          cases afterHashes with
          | nil => simp at quote
          | cons first more =>
            simp only [List.head?_cons, Option.some.injEq] at quote
            subst quote
            exact notQuote more rfl
/-! ## Comments -/

/-- A comment's items from `position` to past the `*)` that closes the
comment `depth` levels out: what `commentEnd` reads. -/
inductive CommentClosing (text : String) : Nat → Nat → Nat → Prop
  | last (items : CommentItems text position middle)
      (closes : standsAt text middle commentClosing = true) :
      CommentClosing text position 0 (middle + 2)
  | enclosed (items : CommentItems text position middle)
      (closes : standsAt text middle commentClosing = true)
      (rest : CommentClosing text (middle + 2) depth stop) :
      CommentClosing text position (depth + 1) stop

/-- The text ends before the comment `depth` levels out from `position`
closes. -/
inductive CommentUnclosedAt (text : String) : Nat → Nat → Prop
  | unclosed (unclosed : CommentUnclosed text position) : CommentUnclosedAt text position depth
  | enclosed (items : CommentItems text position middle)
      (closes : standsAt text middle commentClosing = true)
      (rest : CommentUnclosedAt text (middle + 2) depth) :
      CommentUnclosedAt text position (depth + 1)

theorem CommentItems.append {position middle stop : Nat}
    (first : CommentItems text position middle) (second : CommentItems text middle stop) :
    CommentItems text position stop := by
  induction first with
  | empty => exact second
  | nested opens inner closes _ _ restHypothesis =>
    exact CommentItems.nested opens inner closes (restHypothesis second)
  | character atFirst opensNothing closesNothing _ inductionHypothesis =>
    exact CommentItems.character atFirst opensNothing closesNothing (inductionHypothesis second)

theorem CommentUnclosed.prepend {position middle : Nat}
    (items : CommentItems text position middle) (unclosed : CommentUnclosed text middle) :
    CommentUnclosed text position := by
  induction items with
  | empty => exact unclosed
  | nested opens inner closes _ _ restHypothesis =>
    exact CommentUnclosed.nestedClosed opens inner closes (restHypothesis unclosed)
  | character atFirst opensNothing closesNothing _ inductionHypothesis =>
    exact CommentUnclosed.character atFirst opensNothing closesNothing
      (inductionHypothesis unclosed)

theorem CommentClosing.prepend {position middle depth stop : Nat}
    (items : CommentItems text position middle) (closing : CommentClosing text middle depth stop) :
    CommentClosing text position depth stop := by
  cases closing with
  | last others closes => exact CommentClosing.last (items.append others) closes
  | enclosed others closes rest => exact CommentClosing.enclosed (items.append others) closes rest

theorem CommentUnclosedAt.prepend {position middle depth : Nat}
    (items : CommentItems text position middle) (unclosed : CommentUnclosedAt text middle depth) :
    CommentUnclosedAt text position depth := by
  cases unclosed with
  | unclosed unclosed => exact CommentUnclosedAt.unclosed (CommentUnclosed.prepend items unclosed)
  | enclosed others closes rest =>
    exact CommentUnclosedAt.enclosed (items.append others) closes rest

/-- A nested comment is one item. -/
theorem CommentItems.nestedOne {position middle : Nat}
    (opens : standsAt text position commentOpening = true)
    (inner : CommentItems text (position + 2) middle)
    (closes : standsAt text middle commentClosing = true) :
    CommentItems text position (middle + 2) :=
  CommentItems.nested opens inner closes CommentItems.empty

theorem commentEnd_sound (rest : List Char) (position depth : Nat)
    (located : restAt text position = some rest) :
    (∀ scan, commentEnd rest position depth = some scan →
      CommentClosing text position depth scan.1) ∧
    (commentEnd rest position depth = none → CommentUnclosedAt text position depth) := by
  induction rest, position, depth using commentEnd.induct with
  | case1 position depth =>
    exact ⟨fun _ scanned => by simp [commentEnd] at scanned,
      fun _ => CommentUnclosedAt.unclosed (CommentUnclosed.atEnd (by simp [isEnd_of located]))⟩
  | case2 after position =>
    have closes : standsAt text position commentClosing = true := by
      simp [standsAt_of located, commentClosing, List.isPrefixOf]
    simp only [commentEnd]
    exact ⟨fun scan scanned => by cases scanned; exact CommentClosing.last CommentItems.empty closes,
      fun scanned => by cases scanned⟩
  | case3 after position enclosing inductionHypothesis =>
    have closes : standsAt text position commentClosing = true := by
      simp [standsAt_of located, commentClosing, List.isPrefixOf]
    obtain ⟨sound, unclosed⟩ := inductionHypothesis (restAt_one (restAt_one located rfl) rfl)
    simp only [commentEnd]
    exact ⟨fun scan scanned => CommentClosing.enclosed CommentItems.empty closes (sound scan scanned),
      fun scanned => CommentUnclosedAt.enclosed CommentItems.empty closes (unclosed scanned)⟩
  | case4 after position depth inductionHypothesis =>
    have opens : standsAt text position commentOpening = true := by
      simp [standsAt_of located, commentOpening, List.isPrefixOf]
    obtain ⟨sound, unclosed⟩ := inductionHypothesis (restAt_one (restAt_one located rfl) rfl)
    simp only [commentEnd]
    refine ⟨fun scan scanned => ?_, fun scanned => ?_⟩
    · obtain ⟨scanStop, scanAfter⟩ := scan
      cases sound _ scanned with
      | enclosed inner closes rest =>
        exact CommentClosing.prepend (CommentItems.nestedOne opens inner closes) rest
    · cases unclosed scanned with
      | unclosed innerUnclosed =>
        exact CommentUnclosedAt.unclosed (CommentUnclosed.nestedUnclosed opens innerUnclosed)
      | enclosed inner closes rest =>
        exact CommentUnclosedAt.prepend (CommentItems.nestedOne opens inner closes) rest
  | case5 character after position depth notClosing notOpening inductionHypothesis =>
    rw [commentEnd.eq_5 _ _ _ _ notClosing notOpening]
    obtain ⟨sound, unclosed⟩ := inductionHypothesis (restAt_step located)
    have item : CommentItems text position (position + character.utf8Size) :=
      CommentItems.character (by simp [characterAt_of located])
        (by rw [standsAt_of located]; exact pair_not_prefix notOpening)
        (by rw [standsAt_of located]; exact pair_not_prefix notClosing) CommentItems.empty
    exact ⟨fun scan scanned => CommentClosing.prepend item (sound scan scanned),
      fun scanned => CommentUnclosedAt.prepend item (unclosed scanned)⟩

/-- A block comment from `position`, whose characters are `(*` and
`after`, stops where `commentEnd` says, and is unclosed where it says
nothing. -/
theorem blockComment_sound {after : List Char} {position : Nat}
    (located : restAt text position = some ('(' :: '*' :: after)) :
    (∀ scan, commentEnd after (position + 2) 0 = some scan → BlockComment text position scan.1) ∧
    (commentEnd after (position + 2) 0 = none → CommentUnclosed text (position + 2)) := by
  have opens : standsAt text position commentOpening = true := by
    simp [standsAt_of located, commentOpening, List.isPrefixOf]
  obtain ⟨sound, unclosed⟩ := commentEnd_sound after (position + 2) 0
    (restAt_one (restAt_one located rfl) rfl)
  refine ⟨fun scan scanned => ?_, fun scanned => ?_⟩
  · obtain ⟨scanStop, scanAfter⟩ := scan
    cases sound _ scanned with
    | last items closes => exact BlockComment.intro opens items closes
  · cases unclosed scanned with
    | unclosed unclosed => exact unclosed

theorem blockComment_complete {after : List Char} {position stop : Nat}
    (located : restAt text position = some ('(' :: '*' :: after))
    (comment : BlockComment text position stop) :
    ∃ left, commentEnd after (position + 2) 0 = some (stop, left) :=
  scanned_of comment (blockComment_sound located).1
    (fun scanned derived => derived.not_unclosed ((blockComment_sound located).2 scanned))
    BlockComment.deterministic

end Productions

/-! ## The candidates the lexer lists are candidates -/

section Candidates

variable {text : String}

theorem wordKindOf_eq {rest : List Char} {position stop : Nat}
    (located : restAt text position = some rest) :
    wordKindOf rest (stop - position) = wordKind text position stop := by
  simp [wordKindOf, wordKind, charactersBetween, located]

theorem signBefore_eq {previous : Option Piece} {previousFirst : Option Char} {rest : List Char}
    {position : Nat} (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst) :
    signBefore previous previousFirst rest position = isSignBefore text previous position := by
  cases previous with
  | none => rfl
  | some piece =>
    cases piece with
    | token token =>
      simp only [signBefore, isSignBefore, firstOfPrevious token rfl, characterIs_of_rest located]
    | whitespace => rfl
    | comment => rfl

theorem givesWay_eq {rest : List Char} {position : Nat} (located : restAt text position = some rest)
    (spelling : String) : givesWay rest spelling = punctuationGivesWay text position spelling := by
  simp [givesWay, punctuationGivesWay, standsAt_of located]

theorem separates_eq_true : separates dialect = true ↔ dialect = .newspeakNext := by
  cases dialect <;> simp [separates]

theorem separates_newspeakNext : separates .newspeakNext = true := rfl

theorem misplacedRest_eq {rest after : List Char} {position stop : Nat}
    (located : restAt text position = some rest) (stopped : restAt text stop = some after) :
    misplacedRest rest after position stop = misplacedAfter text position stop := by
  simp [misplacedRest, misplacedAfter, standsAt_of stopped, characterAt_of located]

/-- A number the lexer reads at `position` is one of the dialect's
readings there, its piece the token its scanner names. -/
theorem numberReadings_sound {joined sign : Bool} {rest : List Char} {position : Nat}
    (located : restAt text position = some rest) {found : Found}
    (member : found ∈ numberReadings dialect joined sign rest position) :
    restAt text found.stop = some found.after ∧
      ((found.piece = .token ⟨.decimalNumber, position, found.stop, joined⟩ ∧
          DecimalNumber (separates dialect) text position found.stop) ∨
        (found.piece = .token ⟨.radixNumber, position, found.stop, joined⟩ ∧
          RadixNumber (separates dialect) text position found.stop ∧ sign = false) ∨
        (found.piece = .token ⟨.decimalNumber, position, found.stop, joined⟩ ∧
          dialect = .newspeakNext ∧ PrefixedNumber text position found.stop)) := by
  simp only [numberReadings, List.mem_append] at member
  rcases member with (decimal | radix) | prefixed
  · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp decimal
    exact ⟨restAt_advances located (decimalNumberEnd_advances scanned),
      Or.inl ⟨rfl, decimalNumberEnd_sound located scanned⟩⟩
  · split at radix
    · cases radix
    · rename_i noSign
      obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp radix
      exact ⟨restAt_advances located (radixNumberEnd_advances scanned),
        Or.inr (Or.inl ⟨rfl, radixNumberEnd_sound located scanned, by simpa using noSign⟩)⟩
  · split at prefixed
    · rename_i next
      obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp prefixed
      exact ⟨restAt_advances located (prefixedNumberEnd_advances scanned),
        Or.inr (Or.inr
          ⟨rfl, separates_eq_true.mp next, prefixedNumberEnd_sound located scanned⟩)⟩
    · cases prefixed

/-- In NewspeakNext, the lexer reads every reading of a number. -/
theorem numberReading_listed {joined sign : Bool} {rest : List Char} {position stop : Nat}
    (next : dialect = .newspeakNext) (located : restAt text position = some rest)
    (reading : NumberReading text sign position stop) :
    ∃ found ∈ numberReadings dialect joined sign rest position, found.stop = stop := by
  subst next
  cases reading with
  | decimal number =>
    obtain ⟨after, scanned⟩ := decimalNumberEnd_complete located number
    exact ⟨tokenFound .decimalNumber position joined (stop, after),
      by simp [numberReadings, separates_newspeakNext, scanned, fromScan], rfl⟩
  | radix number notAfterSign =>
    obtain ⟨after, scanned⟩ := radixNumberEnd_complete located number
    exact ⟨tokenFound .radixNumber position joined (stop, after),
      by simp [numberReadings, separates_newspeakNext, scanned, fromScan, notAfterSign], rfl⟩
  | prefixed number =>
    obtain ⟨after, scanned⟩ := prefixedNumberEnd_complete located number
    exact ⟨tokenFound .decimalNumber position joined (stop, after),
      by simp [numberReadings, separates_newspeakNext, scanned, fromScan], rfl⟩

/-- Where the lexer keeps the numbers at `position`, they are placed. -/
theorem numberPlaced_of_kept {joined : Bool} {previous : Option Piece} {rest : List Char}
    {position : Nat} (located : restAt text position = some rest)
    (kept : ¬ (separates dialect &&
      (numberReadings dialect joined (isSignBefore text previous position) rest position).any
        fun found => misplacedRest rest found.after position found.stop) = true) :
    NumberPlaced dialect text (isSignBefore text previous position) position := by
  intro next stop reading
  obtain ⟨listed, member, sameStop⟩ :=
    numberReading_listed (joined := joined) next located reading
  have stopped := (numberReadings_sound located member).1
  rw [← sameStop, ← misplacedRest_eq located stopped]
  rw [Bool.eq_false_iff]
  intro misplaced
  apply kept
  simp only [separates_eq_true.mpr next, Bool.true_and, List.any_eq_true]
  exact ⟨listed, member, misplaced⟩

/-- Where the numbers at `position` are placed, the lexer keeps them. -/
theorem numberCandidates_keep {joined : Bool} {previous : Option Piece} {rest : List Char}
    {position : Nat} (located : restAt text position = some rest)
    (placed : NumberPlaced dialect text (isSignBefore text previous position) position)
    {found : Found}
    (member : found ∈ numberReadings dialect joined (isSignBefore text previous position) rest
      position) :
    found ∈
      numberCandidates dialect joined (isSignBefore text previous position) rest position := by
  unfold numberCandidates
  split
  · rename_i dropped
    exfalso
    simp only [Bool.and_eq_true, List.any_eq_true] at dropped
    obtain ⟨separating, listed, listedMember, misplaced⟩ := dropped
    obtain ⟨stopped, readings⟩ := numberReadings_sound located listedMember
    have reading :
        NumberReading text (isSignBefore text previous position) position listed.stop := by
      rcases readings with ⟨_, number⟩ | ⟨_, number, noSign⟩ | ⟨_, _, number⟩
      · rw [separating] at number
        exact .decimal number
      · rw [separating] at number
        exact .radix number noSign
      · exact .prefixed number
    have notMisplaced := placed (separates_eq_true.mp separating) _ reading
    rw [misplacedRest_eq located stopped, notMisplaced] at misplaced
    cases misplaced
  · exact member

/-- Every number the lexer lists is a `Candidate`. -/
theorem numberCandidates_sound {previous : Option Piece} {previousFirst : Option Char}
    {rest : List Char} {position : Nat} (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    {found : Found}
    (member : found ∈ numberCandidates dialect (joins previous)
      (signBefore previous previousFirst rest position) rest position) :
    Candidate dialect text previous position found.piece found.stop := by
  rw [signBefore_eq located firstOfPrevious] at member
  unfold numberCandidates at member
  split at member
  · cases member
  · rename_i kept
    have placed := numberPlaced_of_kept located kept
    rcases (numberReadings_sound located member).2 with
      ⟨piece, number⟩ | ⟨piece, number, noSign⟩ | ⟨piece, next, number⟩
    · rw [piece]
      exact Candidate.decimalNumber number placed
    · rw [piece]
      exact Candidate.radixNumber number noSign placed
    · rw [piece]
      exact Candidate.prefixedNumber next number placed

/-- Every candidate the lexer lists is a `Candidate`. -/
theorem candidatesAt_sound {previous : Option Piece} {previousFirst : Option Char}
    {rest : List Char} {position : Nat} (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    {found : Found} (member : found ∈ candidatesAt dialect previous previousFirst rest position) :
    Candidate dialect text previous position found.piece found.stop := by
  simp only [candidatesAt, List.mem_append] at member
  rcases member with
    ((((((((whitespace | block) | line) | word) | selector) | punctuated) | number) | string) |
      symbol)
  · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp whitespace
    exact Candidate.whitespace (nonemptyRunEnd_sound located scanned)
  · unfold blockCommentCandidates at block
    split at block
    · rename_i after
      obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp block
      have metadata : isMetadataComment text position scan.1 =
          isMetadataText (takeBytes after (scan.1 - 2 - (position + 2))) := by
        simp [isMetadataComment, charactersBetween, restAt_one (restAt_one located rfl) rfl]
      have candidate := Candidate.blockComment (dialect := dialect) (previous := previous)
        ((blockComment_sound located).1 scan scanned)
      rw [metadata] at candidate
      exact candidate
    · cases block
  · unfold lineCommentCandidates at line
    split at line
    · rename_i after
      simp only [List.mem_singleton] at line
      subst line
      exact Candidate.lineComment (LineComment.intro
        (by simp [standsAt_of located, lineCommentOpening, List.isPrefixOf])
        (runEnd_sound _ after (restAt_one (restAt_one (restAt_one located rfl) rfl) rfl)))
    · cases line
  · split at word
    · cases word
    rename_i notRaw
    simp only [wordCandidates, List.mem_append] at word
    rcases word with (name | keyword) | setter
    · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp name
      simp only [tokenFound, wordKindOf_eq located]
      exact Candidate.identifier
        (by rw [rawPrefixStands_of_rest located]; exact Bool.eq_false_iff.mpr notRaw)
        (identifierEnd_sound located scanned)
    · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp keyword
      exact Candidate.keyword (keywordEnd_sound located scanned)
    · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp setter
      exact Candidate.setterKeyword (setterKeywordEnd_sound located scanned)
  · unfold selectorCandidates at selector
    split at selector
    · rename_i scan scanned
      split at selector
      · cases selector
      · rename_i notPunctuation
        simp only [List.mem_singleton] at selector
        subst selector
        cases rest with
        | nil => simp [binarySelectorEnd] at scanned
        | cons character after =>
          refine Candidate.binarySelector (character := character)
            (binarySelectorEnd_sound located scanned)
            (by simp [characterAt_of located]) ?_
          simp only [selectorIsPunctuation, standsAt_of located]
          simpa using notPunctuation
    · cases selector
  · simp only [punctuationCandidates, List.mem_filterMap] at punctuated
    obtain ⟨⟨spelling, kind⟩, listed, made⟩ := punctuated
    split at made
    · rename_i stands
      simp only [Option.some.injEq] at made
      subst made
      simp only [Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true] at stands
      exact Candidate.punctuation listed (by rw [standsAt_of located]; exact stands.1.1)
        (by rw [← givesWay_eq located]; exact stands.1.2) stands.2
    · cases made
  · exact numberCandidates_sound located firstOfPrevious number
  · simp only [stringCandidates] at string
    split at string
    all_goals (try split at string)
    · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
      exact Candidate.singleQuotedString rfl (by simp [characterAt_of located])
        ((singleQuotedRestEnd_sound _ _ (restAt_one located rfl)).1 scan scanned)
    · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
      exact Candidate.nextSingleQuotedString rfl (by simp [characterAt_of located])
        (closedScan_sound (restAt_one located rfl) scanned)
    · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
      exact Candidate.doubleQuotedString rfl (doubleQuotedEnd_sound located scanned)
    · split at string
      · rename_i triple
        obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
        exact Candidate.multiLineString rfl (multiLineCandidate_sound located triple scanned)
      · rename_i notTriple
        obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
        exact Candidate.nextDoubleQuotedString rfl (by simp [characterAt_of located])
          (by rw [standsAt_of located]; exact Bool.eq_false_iff.mpr notTriple)
          (closedScan_sound (restAt_one located rfl) scanned)
    · rename_i after raw
      obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
      simp only [rawPrefixHere, Bool.and_eq_true, beq_iff_eq] at raw
      unfold closedScan at scanned
      split at scanned
      · rename_i found same
        cases scanned
        rcases (rawStringEnd_sound located raw.1).1 _ same with single | multi
        · exact Candidate.rawString raw.2 single
        · exact Candidate.rawMultiLineString raw.2 multi
      · cases scanned
    · cases string
    · cases string
  · unfold symbolCandidates at symbol
    split at symbol
    · rename_i after
      have hash : characterAt text position = some '#' := by simp [characterAt_of located]
      have afterHash := restAt_one located rfl
      simp only [List.mem_append] at symbol
      rcases symbol with ((string | keywords) | name) | selector
      · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp string
        exact Candidate.symbol hash (symbolStringEnd_sound afterHash scanned)
      · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp keywords
        obtain ⟨first, firstScanned, rfl⟩ := Option.map_eq_some_iff.mp scanned
        have keyword := keywordEnd_sound afterHash firstScanned
        refine Candidate.symbol hash (SymbolBody.keywords ?_)
        rcases keywordsEnd_sound first.2 first.1
            (restAt_advances afterHash (keywordEnd_advances firstScanned)) with same | more
        · rw [same]
          exact Keywords.one keyword
        · exact Keywords.more keyword more
      · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp name
        exact Candidate.symbol hash (SymbolBody.identifier (identifierEnd_sound afterHash scanned))
      · obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp selector
        exact Candidate.symbol hash
          (SymbolBody.selector (symbolSelectorEnd_sound afterHash scanned))
    · cases symbol

end Candidates

/-! ## Every candidate stops at or before one the lexer lists -/

section Complete

variable {text : String}

theorem mem_fromScan_of {scanned : Option Scan} {scan : Scan} {make : Scan → Found}
    (scanning : scanned = some scan) : make scan ∈ fromScan scanned make :=
  mem_fromScan.mpr ⟨scan, scanning, rfl⟩

theorem rest_of_characterAt {position : Nat} {rest : List Char} {character : Char}
    (located : restAt text position = some rest) (first : characterAt text position = some character) :
    ∃ after, rest = character :: after := by
  rw [characterAt_of located] at first
  cases rest with
  | nil => cases first
  | cons head after =>
    simp only [List.head?_cons, Option.some.injEq] at first
    exact ⟨after, by rw [first]⟩

theorem rest_of_standsAt_two {position : Nat} {rest : List Char} {first second : Char}
    (located : restAt text position = some rest)
    (stands : standsAt text position [first, second] = true) :
    ∃ after, rest = first :: second :: after := by
  rw [standsAt_of located] at stands
  rcases rest with _ | ⟨head, _ | ⟨next, after⟩⟩
  · simp [List.isPrefixOf] at stands
  · simp [List.isPrefixOf] at stands
  · simp only [List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at stands
    obtain ⟨rfl, rfl, -⟩ := stands
    exact ⟨after, rfl⟩

section Families

variable {previous : Option Piece} {previousFirst : Option Char} {rest : List Char}
  {position : Nat} {found : Found}

theorem whitespace_mem (member : found ∈ whitespaceCandidates rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem blockComment_mem (member : found ∈ blockCommentCandidates rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem lineComment_mem (member : found ∈ lineCommentCandidates rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem word_mem (notRaw : rawPrefixHere dialect rest = false)
    (member : found ∈ wordCandidates (joins previous) rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member, notRaw]

theorem selector_mem
    (member : found ∈ selectorCandidates dialect (joins previous) rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem punctuation_mem
    (member : found ∈ punctuationCandidates dialect (joins previous) rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem number_mem (member : found ∈ numberCandidates dialect (joins previous)
      (signBefore previous previousFirst rest position) rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem string_mem (member : found ∈ stringCandidates dialect (joins previous) rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

theorem symbol_mem (member : found ∈ symbolCandidates dialect (joins previous) rest position) :
    found ∈ candidatesAt dialect previous previousFirst rest position := by
  simp [candidatesAt, member]

end Families

/-- Every `Candidate` stops at or before a candidate the lexer lists. -/
theorem candidatesAt_complete {previous : Option Piece} {previousFirst : Option Char}
    {rest : List Char} {position : Nat} (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    {piece : Piece} {stop : Nat} (candidate : Candidate dialect text previous position piece stop) :
    ∃ found ∈ candidatesAt dialect previous previousFirst rest position, stop ≤ found.stop := by
  cases candidate with
  | whitespace run =>
    obtain ⟨after, scanned⟩ := nonemptyRunEnd_complete located run
    exact ⟨_, whitespace_mem (mem_fromScan_of scanned), Nat.le_refl _⟩
  | blockComment comment =>
    have opens : standsAt text position ['(', '*'] = true := by
      cases comment with
      | intro opens _ _ => exact opens
    obtain ⟨after, rfl⟩ := rest_of_standsAt_two located opens
    obtain ⟨left, scanned⟩ := blockComment_complete located comment
    exact ⟨_, blockComment_mem (by
      simp only [blockCommentCandidates]
      exact mem_fromScan_of (make := fun scan => ⟨.comment position scan.1
        (isMetadataText (takeBytes after (scan.1 - 2 - (position + 2)))), scan.1, scan.2⟩)
        scanned), Nat.le_refl stop⟩
  | lineComment comment =>
    cases comment with
    | intro opens body =>
      rw [standsAt_of located] at opens
      rcases rest with _ | ⟨first, _ | ⟨second, _ | ⟨third, after⟩⟩⟩
      all_goals simp only [lineCommentOpening, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq,
        Bool.false_eq_true, and_false] at opens
      obtain ⟨rfl, rfl, rfl, -⟩ := opens
      have same := body.deterministic
        (runEnd_sound _ after (restAt_one (restAt_one (restAt_one located rfl) rfl) rfl))
      refine ⟨_, lineComment_mem (by
        simp only [lineCommentCandidates]
        exact List.mem_singleton_self _), ?_⟩
      simp only
      omega
  | identifier notRaw name =>
    obtain ⟨after, scanned⟩ := identifierEnd_complete located name
    exact ⟨_, word_mem (by rw [← rawPrefixStands_of_rest located]; exact notRaw) (by
      simp only [wordCandidates, List.mem_append]
      exact Or.inl (Or.inl (mem_fromScan_of (make := fun scan =>
        tokenFound (wordKindOf rest (scan.1 - position)) position (joins previous) scan) scanned))),
      Nat.le_refl stop⟩
  | keyword keyword =>
    obtain ⟨after, scanned⟩ := keywordEnd_complete located keyword
    have notRaw := rawPrefixHere_of_not_at (dialect := dialect) located
      (Bool.eq_false_iff.mpr fun raw => keyword.not_at_raw raw)
    exact ⟨_, word_mem notRaw (by
      simp only [wordCandidates, List.mem_append]
      exact Or.inl (Or.inr (mem_fromScan_of (make := tokenFound .keyword position (joins previous))
        scanned))), Nat.le_refl stop⟩
  | setterKeyword keyword =>
    obtain ⟨after, scanned⟩ := setterKeywordEnd_complete located keyword
    have notRaw := rawPrefixHere_of_not_at (dialect := dialect) located
      (Bool.eq_false_iff.mpr fun raw => keyword.not_at_raw raw)
    exact ⟨_, word_mem notRaw (by
      simp only [wordCandidates, List.mem_append]
      exact Or.inr (mem_fromScan_of (make := tokenFound .setterKeyword position (joins previous))
        scanned)), Nat.le_refl stop⟩
  | rawString next string =>
    obtain ⟨after, rfl, prefixed⟩ := rest_of_rawPrefix located string.prefix_at
    obtain ⟨sound, fails⟩ := rawStringEnd_sound located prefixed
    cases scanning : rawStringEnd position after with
    | error refused => exact (string.not_refused (fails refused scanning)).elim
    | ok scan =>
      refine ⟨tokenFound .doubleQuotedString position (joins previous) scan, string_mem ?_, ?_⟩
      · simp [stringCandidates, rawPrefixHere, next, prefixed, closedScan, scanning, fromScan]
      · rcases sound scan scanning with single | multi
        · exact Nat.le_of_eq (string.deterministic single)
        · exact (string.not_multiLineString multi).elim
  | rawMultiLineString next string =>
    obtain ⟨after, rfl, prefixed⟩ := rest_of_rawPrefix located string.prefix_at
    obtain ⟨sound, fails⟩ := rawStringEnd_sound located prefixed
    cases scanning : rawStringEnd position after with
    | error refused => exact (string.not_refused (fails refused scanning)).elim
    | ok scan =>
      refine ⟨tokenFound .doubleQuotedString position (joins previous) scan, string_mem ?_, ?_⟩
      · simp [stringCandidates, rawPrefixHere, next, prefixed, closedScan, scanning, fromScan]
      · rcases sound scan scanning with single | multi
        · exact (single.not_multiLineString string).elim
        · exact Nat.le_of_eq (string.deterministic multi)
  | binarySelector selector first notPunctuation =>
    obtain ⟨after, scanned⟩ := binarySelectorEnd_complete located selector
    obtain ⟨others, rfl⟩ := rest_of_characterAt located first
    refine ⟨tokenFound .binarySelector position (joins previous) (stop, after),
      selector_mem ?_, Nat.le_refl stop⟩
    simp only [selectorIsPunctuation, standsAt_of located] at notPunctuation
    simp [selectorCandidates, scanned]
    simpa using notPunctuation
  | punctuation listed stands notGivingWay ofDialect =>
    rename_i spelling kind
    refine ⟨⟨.token ⟨kind, position, position + spelling.toList.length, joins previous⟩,
      position + spelling.toList.length, rest.drop spelling.toList.length⟩,
      punctuation_mem ?_, Nat.le_refl _⟩
    simp only [punctuationCandidates, List.mem_filterMap]
    refine ⟨_, listed, ?_⟩
    rw [standsAt_of located] at stands
    rw [← givesWay_eq located] at notGivingWay
    simp [stands, notGivingWay, ofDialect]
  | decimalNumber number placed =>
    obtain ⟨after, scanned⟩ := decimalNumberEnd_complete located number
    refine ⟨tokenFound .decimalNumber position (joins previous) (stop, after), number_mem ?_,
      Nat.le_refl stop⟩
    rw [signBefore_eq located firstOfPrevious]
    exact numberCandidates_keep located placed (by simp [numberReadings, scanned, fromScan])
  | radixNumber number notAfterSign placed =>
    obtain ⟨after, scanned⟩ := radixNumberEnd_complete located number
    refine ⟨tokenFound .radixNumber position (joins previous) (stop, after), number_mem ?_,
      Nat.le_refl stop⟩
    rw [signBefore_eq located firstOfPrevious]
    exact numberCandidates_keep located placed
      (by simp [numberReadings, scanned, fromScan, notAfterSign])
  | prefixedNumber next number placed =>
    obtain ⟨after, scanned⟩ := prefixedNumberEnd_complete located number
    refine ⟨tokenFound .decimalNumber position (joins previous) (stop, after), number_mem ?_,
      Nat.le_refl stop⟩
    rw [signBefore_eq located firstOfPrevious]
    exact numberCandidates_keep located placed
      (by simp [numberReadings, scanned, fromScan, separates_eq_true.mpr next])
  | singleQuotedString three quote string =>
    subst three
    obtain ⟨after, rfl⟩ := rest_of_characterAt located quote
    obtain ⟨left, scanned⟩ := singleQuotedRestEnd_complete (restAt_one located rfl) string
    exact ⟨_, string_mem (by
      simp only [stringCandidates]
      exact mem_fromScan_of
        (make := tokenFound .singleQuotedString position (joins previous)) scanned),
      Nat.le_refl stop⟩
  | doubleQuotedString three string =>
    subst three
    obtain ⟨after, scanned⟩ := doubleQuotedEnd_complete located string
    have opens : characterAt text position = some '"' := by
      cases string with
      | oneCharacter opens _ _ | general opens _ _ => exact opens
    obtain ⟨afterQuote, rfl⟩ := rest_of_characterAt located opens
    exact ⟨_, string_mem (by
      simp only [stringCandidates]
      exact mem_fromScan_of
        (make := tokenFound .doubleQuotedString position (joins previous)) scanned),
      Nat.le_refl stop⟩
  | nextSingleQuotedString next quote string =>
    subst next
    obtain ⟨after, rfl⟩ := rest_of_characterAt located quote
    obtain ⟨left, scanned⟩ := nextStringRestEnd_complete (opening := position) (by decide)
      (by decide) (restAt_one located rfl) string
    exact ⟨_, string_mem (by
      simp only [stringCandidates]
      exact mem_fromScan_of (scan := (stop, left))
        (make := tokenFound .singleQuotedString position (joins previous))
        (by simp [closedScan, scanned])), Nat.le_refl stop⟩
  | nextDoubleQuotedString next quote notMultiLine string =>
    subst next
    obtain ⟨after, rfl⟩ := rest_of_characterAt located quote
    have notTriple : tripleQuote.isPrefixOf ('"' :: after) = false := by
      rwa [standsAt_of located] at notMultiLine
    obtain ⟨left, scanned⟩ := nextStringRestEnd_complete (opening := position) (by decide)
      (by decide) (restAt_one located rfl) string
    exact ⟨_, string_mem (by
      simp only [stringCandidates, notTriple, Bool.false_eq_true, ↓reduceIte]
      exact mem_fromScan_of (scan := (stop, left))
        (make := tokenFound .doubleQuotedString position (joins previous))
        (by simp [closedScan, scanned])), Nat.le_refl stop⟩
  | multiLineString next string =>
    subst next
    obtain ⟨after, rfl⟩ := rest_of_tripleQuote located string.opens
    have triple : tripleQuote.isPrefixOf ('"' :: '"' :: '"' :: after) = true := by
      simp [tripleQuote, List.isPrefixOf]
    obtain ⟨left, scanned⟩ := multiLineStringEnd_complete located string
    exact ⟨_, string_mem (by
      simp only [stringCandidates, triple, ↓reduceIte, List.drop_succ_cons, List.drop_zero]
      exact mem_fromScan_of (scan := (stop, left))
        (make := tokenFound .doubleQuotedString position (joins previous))
        (by simp [closedScan, scanned])), Nat.le_refl stop⟩
  | symbol hash body =>
    obtain ⟨after, rfl⟩ := rest_of_characterAt located hash
    have afterHash := restAt_one located rfl
    have stringMember {left : List Char}
        (scanned : symbolStringEnd dialect after (position + 1) = some (stop, left)) :
        ∃ found ∈ candidatesAt dialect previous previousFirst ('#' :: after) position,
          stop ≤ found.stop :=
      ⟨_, symbol_mem (by
        simp only [symbolCandidates, List.mem_append]
        exact Or.inl (Or.inl (Or.inl (mem_fromScan_of
          (make := tokenFound .symbol position (joins previous)) scanned)))), Nat.le_refl stop⟩
    cases body with
    | string three quote string =>
      subst three
      obtain ⟨afterQuote, rfl⟩ := rest_of_characterAt afterHash quote
      obtain ⟨left, scanned⟩ := singleQuotedRestEnd_complete (restAt_one afterHash rfl) string
      exact stringMember (left := left) (by simp [symbolStringEnd, scanned])
    | nextSingleQuoted next quote string =>
      subst next
      obtain ⟨afterQuote, rfl⟩ := rest_of_characterAt afterHash quote
      obtain ⟨left, scanned⟩ := nextStringRestEnd_complete (opening := position + 1) (by decide)
        (by decide) (restAt_one afterHash rfl) string
      exact stringMember (left := left) (by simp [symbolStringEnd, closedScan, scanned])
    | nextDoubleQuoted next quote notMultiLine string =>
      subst next
      obtain ⟨afterQuote, rfl⟩ := rest_of_characterAt afterHash quote
      have notTriple : tripleQuote.isPrefixOf ('"' :: afterQuote) = false := by
        rwa [standsAt_of afterHash] at notMultiLine
      obtain ⟨left, scanned⟩ := nextStringRestEnd_complete (opening := position + 1) (by decide)
        (by decide) (restAt_one afterHash rfl) string
      exact stringMember (left := left) (by simp [symbolStringEnd, closedScan, scanned, notTriple])
    | keywords keywords =>
      have longest := keywordsEnd_longest afterHash keywords
      have firstKeyword : ∃ firstStop, Keyword text (position + 1) firstStop := by
        cases keywords with
        | one keyword => exact ⟨_, keyword⟩
        | more keyword _ => exact ⟨_, keyword⟩
      obtain ⟨firstStop, keyword⟩ := firstKeyword
      obtain ⟨left, scanned⟩ := keywordEnd_complete afterHash keyword
      rw [keywordsEnd, scanned] at longest
      refine ⟨tokenFound .symbol position (joins previous) (keywordsEnd left firstStop),
        symbol_mem ?_, longest⟩
      simp only [symbolCandidates, List.mem_append]
      refine Or.inl (Or.inl (Or.inr (mem_fromScan_of ?_)))
      simp [scanned]
    | identifier name =>
      obtain ⟨left, scanned⟩ := identifierEnd_complete afterHash name
      exact ⟨_, symbol_mem (by
        simp only [symbolCandidates, List.mem_append]
        exact Or.inl (Or.inr (mem_fromScan_of
          (make := tokenFound .symbol position (joins previous)) scanned))), Nat.le_refl stop⟩
    | selector selector =>
      obtain ⟨left, scanned⟩ := symbolSelectorEnd_complete afterHash selector
      exact ⟨_, symbol_mem (by
        simp only [symbolCandidates, List.mem_append]
        exact Or.inr (mem_fromScan_of
          (make := tokenFound .symbol position (joins previous)) scanned)), Nat.le_refl stop⟩

end Complete

/-! ## The lexeme and the refusal -/

section Reading

variable {text : String}

/-- The longest candidate the lexer lists is the lexeme. -/
theorem longest_lexeme {previous : Option Piece} {previousFirst : Option Char}
    {rest : List Char} {position : Nat} {found : Found}
    (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    (chosen : longest (candidatesAt dialect previous previousFirst rest position) = some found) :
    Lexeme dialect text previous position found.piece found.stop :=
  Lexeme.longest (candidatesAt_sound located firstOfPrevious (longest_mem chosen))
    (fun _ _ candidate => by
      obtain ⟨listed, member, shorter⟩ := candidatesAt_complete located firstOfPrevious candidate
      exact Nat.le_trans shorter (longest_stops_last chosen listed member))

/-- Where the lexer lists no candidate, there is none. -/
theorem no_candidate {previous : Option Piece} {previousFirst : Option Char}
    {rest : List Char} {position : Nat}
    (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    (none : longest (candidatesAt dialect previous previousFirst rest position) = none) :
    ∀ piece stop, ¬ Candidate dialect text previous position piece stop := by
  intro piece stop candidate
  obtain ⟨_, member, _⟩ := candidatesAt_complete located firstOfPrevious candidate
  rw [longest_none none] at member
  cases member

/-- A punctuation token of one character that stands and does not give
way is a candidate. -/
theorem single_punctuation {previous : Option Piece} {position : Nat} {spelling : String}
    {kind : TokenKind} {character : Char} {others : List Char}
    (located : restAt text position = some (character :: others))
    (listed : (spelling, kind) ∈ punctuation) (spelled : spelling.toList = [character])
    (notGivingWay : punctuationGivesWay text position spelling = false)
    (ofDialect : isPunctuationOf dialect spelling = true) :
    Candidate dialect text previous position
      (.token ⟨kind, position, position + spelling.toList.length, joins previous⟩)
      (position + spelling.toList.length) :=
  Candidate.punctuation listed (by rw [standsAt_of located, spelled]; simp [List.isPrefixOf])
    notGivingWay ofDialect

/-- A position the NewspeakNext rules do not read is read by
Newspeak3's. -/
theorem newspeak3_of_not_next {condition : Bool}
    (notNext : ¬ (dialect == .newspeakNext && condition) = true) (holds : condition = true) :
    dialect = .newspeak3 := by
  cases dialect <;> simp_all

/-- Where no NewspeakNext string closes after its quote, the lexer's
refusal of it is the relation's. -/
theorem nextStringRefused {quote : Char} {interpolates : Bool} {previous : Option Piece}
    {position opening start : Nat}
    {after : List Char} (located : restAt text start = some after)
    (noString : ∀ stop, NextStringRest quote text start stop → False)
    (noHead : interpolates = true → ∀ stop, ¬ NextStringHead quote text start stop)
    (refuse : ∀ refused, NextStringFails quote interpolates text opening start refused →
      LexicalRefusal dialect text previous position refused) :
    LexicalRefusal dialect text previous position
      (refusalOf ⟨.source, position⟩ (nextStringRestEnd quote opening after start)) := by
  obtain ⟨sound, fails⟩ := nextStringRestEnd_sound quote opening after start located
  cases scanning : nextStringRestEnd quote opening after start with
  | ok scan => exact (noString _ (sound scan scanning)).elim
  | error refused => exact refuse refused (fails interpolates refused scanning noHead)

/-- An `if` is proved by its branches, each under its condition: `split`
without the simplification of every branch under it, which the long
chain of `refusalAt` takes past `simp`'s steps. -/
theorem ite_cases {condition : Prop} [Decidable condition] {α : Sort _} {positive negative : α}
    {motive : α → Prop} (whenTrue : condition → motive positive)
    (whenFalse : ¬ condition → motive negative) :
    motive (if condition then positive else negative) := by
  split
  · exact whenTrue ‹_›
  · exact whenFalse ‹_›

/-- Where no candidate stands, the text is refused as `refusalAt` says. -/
theorem refusalAt_sound {previous : Option Piece} {position : Nat} {first : Char}
    {others : List Char} (located : restAt text position = some (first :: others))
    (noCandidate : ∀ piece stop, ¬ Candidate dialect text previous position piece stop)
    (noHead : dialect = .newspeakNext → ∀ stop frame, ¬ InterpolationHead text position stop frame) :
    LexicalRefusal dialect text previous position
      (refusalAt dialect (first :: others) position) := by
  have atFirst : characterAt text position = some first := by simp [characterAt_of located]
  unfold refusalAt
  -- `split` would simplify every branch of the chain under the first
  -- condition at once, past `simp`'s steps; `ite_cases` takes one.
  by_cases digitHere : (separates dialect && (first :: others).head?.any isDigit) = true
  · -- A digit in NewspeakNext: a separator no digit takes follows one of
    -- its numbers, or they would be placed and the decimal number a
    -- candidate.
    simp only [digitHere, ↓reduceIte]
    simp only [Bool.and_eq_true, List.head?_cons, Option.any_some] at digitHere
    obtain ⟨separating, digit⟩ := digitHere
    have next := separates_eq_true.mp separating
    obtain ⟨scan, scanned⟩ : ∃ scan, decimalNumberEnd (separates dialect) (first :: others)
        position = some scan := by
      simp [decimalNumberEnd, digitsEnd, digit]
    by_cases misplacedOne : ∃ stop, NumberReading text (isSignBefore text previous position)
        position stop ∧ misplacedAfter text position stop = true
    · obtain ⟨stop, reading, misplaced⟩ := misplacedOne
      exact LexicalRefusal.numberSeparator next reading misplaced
    · refine (noCandidate _ _ (Candidate.decimalNumber (decimalNumberEnd_sound located scanned)
        fun _ stop reading => ?_)).elim
      rw [Bool.eq_false_iff]
      exact fun misplaced => misplacedOne ⟨stop, reading, misplaced⟩
  rw [ite_eq_right_of_eq_false _ _ (eq_false digitHere)]
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- A raw string's prefix in NewspeakNext: the raw string is refused
    -- at its first problem.
    rename_i raw
    simp only [rawPrefixHere, Bool.and_eq_true, beq_iff_eq] at raw
    obtain ⟨prefixed, next⟩ := raw
    obtain ⟨after, equation, -⟩ :=
      rest_of_rawPrefix located (by simp [rawPrefixAt, located, prefixed])
    simp only [List.cons.injEq] at equation
    obtain ⟨rfl, rfl⟩ := equation
    obtain ⟨sound, fails⟩ := rawStringEnd_sound located prefixed
    simp only [List.tail_cons]
    cases scanning : rawStringEnd position others with
    | ok scan =>
      rcases sound scan scanning with single | multi
      · exact (noCandidate _ _ (Candidate.rawString next single)).elim
      · exact (noCandidate _ _ (Candidate.rawMultiLineString next multi)).elim
    | error refused => exact LexicalRefusal.rawString next atFirst (fails refused scanning)
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `(*`: the comment reaches the end unclosed.
    rename_i opens
    obtain ⟨after, equation⟩ := rest_of_standsAt_two located (by rwa [standsAt_of located])
    cases equation
    refine LexicalRefusal.unterminatedComment (by rwa [standsAt_of located]) ?_
    cases scanning : commentEnd after (position + 2) 0 with
    | none => exact (blockComment_sound located).2 scanning
    | some scan =>
      exact (noCandidate _ _
        (Candidate.blockComment ((blockComment_sound located).1 scan scanning))).elim
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `'` in NewspeakNext: the string is refused at its first problem.
    rename_i quoteHere
    simp only [Bool.and_eq_true, beq_iff_eq, List.head?_cons, Option.some.injEq] at quoteHere
    obtain ⟨next, rfl⟩ := quoteHere
    exact nextStringRefused (restAt_one located rfl)
      (fun _ string => noCandidate _ _ (Candidate.nextSingleQuotedString next atFirst string))
      (fun _ stop head => noHead next stop _ (InterpolationHead.single atFirst head))
      (fun _ fails => LexicalRefusal.nextSingleQuotedString next atFirst fails)
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `"""` in NewspeakNext: the multi-line string is refused at its
    -- first problem.
    rename_i tripleHere
    simp only [Bool.and_eq_true, beq_iff_eq] at tripleHere
    obtain ⟨next, triple⟩ := tripleHere
    obtain ⟨after, equation⟩ :=
      rest_of_tripleQuote located (by rw [standsAt_of located]; exact triple)
    cases equation
    obtain ⟨sound, fails⟩ := multiLineStringEnd_sound located
    simp only [List.drop_succ_cons, List.drop_zero]
    cases scanning : multiLineStringEnd position after with
    | ok scan => exact (noCandidate _ _ (Candidate.multiLineString next (sound scan scanning))).elim
    | error refused =>
      exact LexicalRefusal.multiLineString next atFirst (fails refused scanning (noHead next))
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `"` in NewspeakNext: the one-line string, where no `"""` stands.
    rename_i notTriple quoteHere
    simp only [Bool.and_eq_true, beq_iff_eq, List.head?_cons, Option.some.injEq] at quoteHere
    obtain ⟨next, rfl⟩ := quoteHere
    have notMultiLine : standsAt text position tripleQuote = false := by
      rw [standsAt_of located, Bool.eq_false_iff]
      intro triple
      exact notTriple (by simp [next, triple])
    exact nextStringRefused (restAt_one located rfl)
      (fun _ string => noCandidate _ _
        (Candidate.nextDoubleQuotedString next atFirst notMultiLine string))
      (fun _ stop head => noHead next stop _ (InterpolationHead.double atFirst notMultiLine head))
      (fun _ fails => LexicalRefusal.nextDoubleQuotedString next atFirst fails)
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `#'` in NewspeakNext: the symbol's string is refused at its first
    -- problem.
    rename_i stands
    simp only [Bool.and_eq_true, beq_iff_eq] at stands
    obtain ⟨next, stands⟩ := stands
    obtain ⟨after, equation⟩ := rest_of_standsAt_two located (by rwa [standsAt_of located])
    cases equation
    have afterHash := restAt_one located rfl
    have quote : characterAt text (position + 1) = some '\'' := by simp [characterAt_of afterHash]
    exact nextStringRefused (restAt_one afterHash rfl)
      (fun _ string => noCandidate _ _
        (Candidate.symbol atFirst (SymbolBody.nextSingleQuoted next quote string)))
      (fun never => by cases never)
      (fun _ fails => LexicalRefusal.nextSymbolSingleQuoted next atFirst quote fails)
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `#"""` in NewspeakNext: no symbol's form follows the `#`, since
    -- `"""` begins none.
    rename_i hashTriple
    simp only [Bool.and_eq_true, beq_iff_eq] at hashTriple
    obtain ⟨next, stands⟩ := hashTriple
    have standsHere : standsAt text position ('#' :: tripleQuote) = true := by
      rw [standsAt_of located]
      exact stands
    obtain ⟨after, equation⟩ := rest_of_characterAt located (standsAt_head standsHere)
    cases equation
    have opens : standsAt text (position + 1) tripleQuote = true := standsAt_tail standsHere
    have quote : characterAt text (position + 1) = some '"' := standsAt_head opens
    refine LexicalRefusal.symbolExpected atFirst ?_ (by simp [characterIs_of quote])
    simp [symbolFormBegins, characterIs_of quote, opens, isIdentifierStart, isLetter,
      startsBinarySelector, isSpecialCharacter, specialCharacters]
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `#"` in NewspeakNext: the same, where no `"""` follows the `#`.
    rename_i notHashTriple stands
    simp only [Bool.and_eq_true, beq_iff_eq] at stands
    obtain ⟨next, stands⟩ := stands
    obtain ⟨after, equation⟩ := rest_of_standsAt_two located (by rwa [standsAt_of located])
    cases equation
    have afterHash := restAt_one located rfl
    have quote : characterAt text (position + 1) = some '"' := by simp [characterAt_of afterHash]
    have notMultiLine : standsAt text (position + 1) tripleQuote = false := by
      rw [standsAt_of afterHash, Bool.eq_false_iff]
      intro triple
      exact notHashTriple (by simp [next, List.isPrefixOf, triple])
    exact nextStringRefused (restAt_one afterHash rfl)
      (fun _ string => noCandidate _ _
        (Candidate.symbol atFirst (SymbolBody.nextDoubleQuoted next quote notMultiLine string)))
      (fun never => by cases never)
      (fun _ fails => LexicalRefusal.nextSymbolDoubleQuoted next atFirst quote fails)
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `'`: the string reaches the end unclosed.
    rename_i notNext _ _ _ _ _ quote
    simp only [List.head?_cons, beq_iff_eq, Option.some.injEq] at quote
    subst quote
    have three := newspeak3_of_not_next notNext (by simp)
    refine LexicalRefusal.unterminatedSingleQuoted three atFirst ?_
    cases scanning : singleQuotedRestEnd others (position + 1) with
    | none => exact (singleQuotedRestEnd_sound others _ (restAt_one located rfl)).2 scanning
    | some scan =>
      exact (noCandidate _ _ (Candidate.singleQuotedString three atFirst
        ((singleQuotedRestEnd_sound others _ (restAt_one located rfl)).1 scan scanning))).elim
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `"`: the string reaches the end unclosed.
    rename_i notNext _ _ _ _ quote
    simp only [List.head?_cons, beq_iff_eq, Option.some.injEq] at quote
    subst quote
    have three := newspeak3_of_not_next notNext (by simp)
    cases scanning : doubleQuotedEnd ('"' :: others) position with
    | none =>
      obtain ⟨notOneCharacter, unclosed⟩ := doubleQuotedEnd_none located scanning
      exact LexicalRefusal.unterminatedDoubleQuoted three atFirst notOneCharacter unclosed
    | some scan =>
      exact (noCandidate _ _
        (Candidate.doubleQuotedString three (doubleQuotedEnd_sound located scanning))).elim
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `#'`: the symbol's string reaches the end unclosed.
    rename_i notNext _ _ _ _ stands
    have three := newspeak3_of_not_next notNext stands
    obtain ⟨after, equation⟩ := rest_of_standsAt_two located (by rwa [standsAt_of located])
    cases equation
    have afterHash := restAt_one located rfl
    have quote : characterAt text (position + 1) = some '\'' := by simp [characterAt_of afterHash]
    refine LexicalRefusal.unterminatedSymbolString three atFirst quote ?_
    cases scanning : singleQuotedRestEnd after (position + 2) with
    | none => exact (singleQuotedRestEnd_sound after _ (restAt_one afterHash rfl)).2 scanning
    | some scan =>
      exact (noCandidate _ _ (Candidate.symbol atFirst (SymbolBody.string three quote
        ((singleQuotedRestEnd_sound after _ (restAt_one afterHash rfl)).1 scan scanning)))).elim
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `#(`.
    rename_i stands
    exact LexicalRefusal.literalArray (by rwa [standsAt_of located])
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `#` that no symbol's form follows.
    rename_i notNextDouble _ _ notString notArray hash
    simp only [List.head?_cons, beq_iff_eq, Option.some.injEq] at hash
    subst hash
    have afterHash := restAt_one located rfl
    refine LexicalRefusal.symbolExpected atFirst ?_ ?_
    · rw [Bool.eq_false_iff]
      intro begins
      simp only [symbolFormBegins, characterIs_of_rest afterHash, standsAt_of afterHash,
        Bool.or_eq_true, Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true] at begins
      cases others with
      | nil => simp at begins
      | cons next after =>
        simp only [List.head?_cons, Option.any_some] at begins
        have nextAt : characterAt text (position + 1) = some next := by
          simp [characterAt_of afterHash]
        rcases begins with ((quote | ⟨isNext, doubleQuote⟩) | identifier) | ⟨starts, noComment⟩
        · simp only [beq_iff_eq] at quote
          subst quote
          simp [List.isPrefixOf] at notString
        · simp only [beq_iff_eq] at isNext
          obtain ⟨isNext, rfl⟩ := isNext
          simp [isNext, List.isPrefixOf] at notNextDouble
        · exact noCandidate _ _ (Candidate.symbol atFirst (SymbolBody.identifier
            (Identifier.intro nextAt identifier
              (runEnd_sound isIdentifierPart after (restAt_step afterHash)))))
        · exact noCandidate _ _ (Candidate.symbol atFirst (SymbolBody.selector
            (SymbolSelector.intro nextAt starts (by rwa [standsAt_of afterHash])
              (selectorRestEnd_sound after
                (restAt_one afterHash (utf8Size_of_startsBinarySelector starts))))))
    · rw [characterIs_of_rest afterHash]
      cases others with
      | nil => rfl
      | cons next after =>
        simp only [List.head?_cons, Option.any_some, beq_eq_false_iff_ne, ne_eq]
        rintro rfl
        simp [List.isPrefixOf] at notArray
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- `:=`.
    rename_i stands
    exact LexicalRefusal.assignment (by rwa [standsAt_of located])
  refine ite_cases (motive := LexicalRefusal dialect text previous position) (fun _ => ?_)
    (fun _ => ?_)
  · -- A `^` in NewspeakNext.
    rename_i caret
    simp only [Bool.and_eq_true, beq_iff_eq, List.head?_cons, Option.some.injEq] at caret
    obtain ⟨next, rfl⟩ := caret
    exact LexicalRefusal.nextCaret next atFirst
  · -- Any other character that begins nothing.
    rename_i notRaw notComment _ _ _ _ _ _ notQuote notDoubleQuote notString notArray notHash
      notAssignment notNextCaret
    have notNumber := digitHere
    refine LexicalRefusal.unexpectedCharacter atFirst ?_
    rw [Bool.eq_false_iff]
    intro begins
    simp only [beginsSomething, Bool.or_eq_true, List.contains_eq_mem, decide_eq_true_eq,
      List.mem_cons, List.mem_nil_iff, or_false] at begins
    simp only [List.head?_cons, beq_iff_eq, Option.some.injEq] at notQuote notDoubleQuote notHash
    rcases begins with ((((whitespace | identifier) | digit) | selector) | listed)
    · exact noCandidate _ _ (Candidate.whitespace (NonemptyRun.intro atFirst whitespace
        (runEnd_sound isWhitespace others (restAt_step located))))
    · exact noCandidate _ _ (Candidate.identifier
        (by rw [rawPrefixStands_of_rest located]; exact Bool.eq_false_iff.mpr notRaw)
        (Identifier.intro atFirst identifier (runEnd_sound isIdentifierPart others
          (restAt_step located))))
    · cases scanning : decimalNumberEnd (separates dialect) (first :: others) position with
      | none => simp [decimalNumberEnd, digitsEnd, digit] at scanning
      | some scan =>
        refine noCandidate _ _
          (Candidate.decimalNumber (decimalNumberEnd_sound located scanning) fun next => ?_)
        simp [separates_eq_true.mpr next, digit] at notNumber
    · have single := utf8Size_of_startsBinarySelector selector
      by_cases comment : lineCommentOpening.isPrefixOf (first :: others) = true
      · rcases others with _ | ⟨second, _ | ⟨third, after⟩⟩
        all_goals simp only [lineCommentOpening, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq,
          Bool.false_eq_true, and_false] at comment
        obtain ⟨rfl, rfl, rfl, -⟩ := comment
        exact noCandidate _ _ (Candidate.lineComment (LineComment.intro
          (by simp [standsAt_of located, lineCommentOpening, List.isPrefixOf])
          (runEnd_sound _ after (restAt_one (restAt_one (restAt_one located rfl) rfl) rfl))))
      by_cases bars : ['|', '|'].isPrefixOf (first :: others) = true
      · exact noCandidate _ _ (Candidate.punctuation (spelling := "||") (kind := .doubleBar)
          (by simp [punctuation]) (by rw [standsAt_of located]; exact bars)
          (by simp [punctuationGivesWay]) (by simp [isPunctuationOf]))
      have noBars : standsAt text position ['|', '|'] = false := by
        rw [standsAt_of located]
        exact Bool.eq_false_iff.mpr bars
      have binary : BinarySelector (munchesBars dialect) text position
          (selectorRestEnd others (position + 1)).1 :=
        BinarySelector.intro atFirst selector
          (by rw [standsAt_of located]; exact Bool.eq_false_iff.mpr comment)
          (by simp [noBars])
          (selectorRestEnd_sound others (restAt_one located single))
      cases alone : selectorIsPunctuation (munchesBars dialect) text position
          (selectorRestEnd others (position + 1)).1 first with
      | false => exact noCandidate _ _ (Candidate.binarySelector binary atFirst alone)
      | true =>
        simp only [selectorIsPunctuation, noBars, Bool.false_and, Bool.or_false, Bool.and_eq_true,
          isPunctuationAlone, Bool.or_eq_true, beq_iff_eq] at alone
        rcases alone.2 with ((rfl | rfl) | rfl) | rfl
        · exact noCandidate _ _ (single_punctuation (spelling := "=") (kind := .equals) located
            (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
            (by simp [isPunctuationOf]))
        · exact noCandidate _ _ (single_punctuation (spelling := "<") (kind := .lessThan) located
            (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
            (by simp [isPunctuationOf]))
        · exact noCandidate _ _ (single_punctuation (spelling := ">") (kind := .greaterThan)
            located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
            (by simp [isPunctuationOf]))
        · exact noCandidate _ _ (single_punctuation (spelling := "|") (kind := .bar) located
            (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
            (by simp [isPunctuationOf]))
    · rcases listed with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl
      · exact noCandidate _ _ (single_punctuation (spelling := "(") (kind := .leftParenthesis)
          located (by simp [punctuation]) rfl
          (by
            simp only [punctuationGivesWay, standsAt_of located]
            rw [Bool.eq_false_iff.mpr notComment]
            simp)
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := ")") (kind := .rightParenthesis)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := "[") (kind := .leftBracket)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := "]") (kind := .rightBracket)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := "{") (kind := .leftBrace)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := "}") (kind := .rightBrace)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := "^") (kind := .caret)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by
            have notNext : dialect ≠ .newspeakNext := by simpa using notNextCaret
            simp [isPunctuationOf, munchesBars, notNext]))
      · exact noCandidate _ _ (single_punctuation (spelling := ".") (kind := .dot)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := ";") (kind := .semicolon)
          located (by simp [punctuation]) rfl (by simp [punctuationGivesWay])
          (by simp [isPunctuationOf]))
      · exact noCandidate _ _ (single_punctuation (spelling := ":") (kind := .colon)
          located (by simp [punctuation]) rfl
          (by
            simp only [punctuationGivesWay, standsAt_of located]
            rw [Bool.eq_false_iff.mpr notAssignment]
            simp)
          (by simp [isPunctuationOf]))
      · exact (notQuote rfl).elim
      · exact (notDoubleQuote rfl).elim
      · exact (notHash rfl).elim

end Reading

/-! ## NewspeakNext's interpolations -/

section Interpolations

variable {text : String}

/-- Where a `\` stands, whether `\(` does is whether `(` follows it. -/
theorem opening_of_rest {position : Nat} {after : List Char}
    (located : restAt text position = some ('\\' :: after)) :
    standsAt text position interpolationOpening = (after.head? == some '(') := by
  rw [standsAt_of located]
  rcases after with _ | ⟨second, more⟩
  · rfl
  · by_cases parenthesis : second = '('
    · subst parenthesis
      rfl
    · have different : ('(' == second) = false := by simpa using Ne.symm parenthesis
      have other : (second == '(') = false := by simpa using parenthesis
      simp [interpolationOpening, List.isPrefixOf, different, other]

/-- What the lexer reads of a string's text to an interpolation is what
`NextStringHead` derives, and where it reads none, none stands. -/
theorem nextStringHeadEnd_sound (quote : Char) (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (∀ scan, nextStringHeadEnd quote rest position = some scan →
      NextStringHead quote text position scan.1) ∧
    (nextStringHeadEnd quote rest position = none →
      ∀ stop, ¬ NextStringHead quote text position stop) := by
  induction rest, position using nextStringHeadEnd.induct quote with
  | case1 position =>
    refine ⟨fun _ scanned => by simp [nextStringHeadEnd] at scanned, fun _ stop head => ?_⟩
    have ends := isEnd_no_character (by simp [isEnd_of located] : isEnd text position = true)
    cases head with
    | opening opens => rw [standsAt_head opens] at ends; cases ends
    | escape escaped _ => rw [(escape_begins escaped).1] at ends; cases ends
    | character first => rw [first] at ends; cases ends
  | case2 position character after backslash parenthesis =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [nextStringHeadEnd]
    simp only [beq_self_eq_true, parenthesis, ↓reduceIte]
    refine ⟨fun scan scanned => ?_, fun absent => by cases absent⟩
    cases scanned
    exact NextStringHead.opening (by rw [opening_of_rest located]; exact parenthesis)
  | case3 position character after backslash notParenthesis found escaped inductionHypothesis =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    have notOpening : standsAt text position interpolationOpening = false := by
      rw [opening_of_rest located]
      exact Bool.eq_false_iff.mpr notParenthesis
    have escapes := escapeEnd_sound located escaped
    obtain ⟨sound, absent⟩ :=
      inductionHypothesis (restAt_advances located (escapeEnd_advances escaped))
    rw [nextStringHeadEnd]
    simp only [beq_self_eq_true, notParenthesis, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
      refine ⟨fun scan scanned => NextStringHead.escape escapes (sound scan scanned),
        fun scanned stop head => ?_⟩
      cases head with
      | opening opens => rw [opens] at notOpening; cases notOpening
      | escape otherEscaped rest =>
        cases escapes.deterministic otherEscaped
        exact absent scanned stop rest
      | character first _ notBackslash =>
        exact notBackslash (same_character first (by simp [characterAt_of located]))
    · rename_i same
      rw [escaped] at same
      cases same
  | case4 position character after backslash notParenthesis escaped =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    have notOpening : standsAt text position interpolationOpening = false := by
      rw [opening_of_rest located]
      exact Bool.eq_false_iff.mpr notParenthesis
    have invalid := escapeEnd_none located escaped
    rw [nextStringHeadEnd]
    simp only [beq_self_eq_true, notParenthesis, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
    · refine ⟨fun _ scanned => by simp at scanned, fun _ stop head => ?_⟩
      cases head with
      | opening opens => rw [opens] at notOpening; cases notOpening
      | escape otherEscaped _ => cases invalid.deterministic otherEscaped
      | character first _ notBackslash =>
        exact notBackslash (same_character first (by simp [characterAt_of located]))
  | case5 position character after notBackslash ends =>
    rw [nextStringHeadEnd]
    simp only [notBackslash, ends, ↓reduceIte, Bool.false_eq_true]
    refine ⟨fun _ scanned => by simp at scanned, fun _ stop head => ?_⟩
    have atFirst : characterAt text position = some character := by simp [characterAt_of located]
    simp only [beq_iff_eq] at notBackslash
    cases head with
    | opening opens => exact notBackslash (same_character atFirst (standsAt_head opens))
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character first notQuote _ notLineBreak =>
      cases same_character atFirst first
      simp only [Bool.or_eq_true, beq_iff_eq] at ends
      rcases ends with same | breaks
      · exact notQuote same
      · rw [notLineBreak] at breaks
        cases breaks
  | case6 position character after notBackslash notEnds inductionHypothesis =>
    rw [nextStringHeadEnd]
    simp only [notBackslash, notEnds, ↓reduceIte, Bool.false_eq_true]
    have atFirst : characterAt text position = some character := by simp [characterAt_of located]
    simp only [beq_iff_eq] at notBackslash
    simp only [Bool.or_eq_true, beq_iff_eq, not_or, Bool.not_eq_true] at notEnds
    obtain ⟨notQuote, notBreak⟩ := notEnds
    obtain ⟨sound, absent⟩ := inductionHypothesis (restAt_step located)
    refine ⟨fun scan scanned =>
      NextStringHead.character atFirst notQuote notBackslash notBreak (sound scan scanned),
      fun scanned stop head => ?_⟩
    cases head with
    | opening opens => exact notBackslash (same_character atFirst (standsAt_head opens))
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character first _ _ _ rest =>
      cases same_character atFirst first
      exact absent scanned stop rest

/-- What the lexer reads of a multi-line string's line to an
interpolation is what `LineHeadRest` derives, and where it reads none,
none stands. -/
theorem lineHeadRestEnd_sound (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (∀ scan, lineHeadRestEnd rest position = some scan → LineHeadRest text position scan.1) ∧
    (lineHeadRestEnd rest position = none → ∀ stop, ¬ LineHeadRest text position stop) := by
  induction rest, position using lineHeadRestEnd.induct with
  | case1 position =>
    refine ⟨fun _ scanned => by simp [lineHeadRestEnd] at scanned, fun _ stop head => ?_⟩
    have ends := isEnd_no_character (by simp [isEnd_of located] : isEnd text position = true)
    cases head with
    | opening opens => rw [standsAt_head opens] at ends; cases ends
    | escape escaped _ => rw [(escape_begins escaped).1] at ends; cases ends
    | character first => rw [first] at ends; cases ends
  | case2 position character after backslash parenthesis =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    rw [lineHeadRestEnd]
    simp only [beq_self_eq_true, parenthesis, ↓reduceIte]
    refine ⟨fun scan scanned => ?_, fun absent => by cases absent⟩
    cases scanned
    exact LineHeadRest.opening (by rw [opening_of_rest located]; exact parenthesis)
  | case3 position character after backslash notParenthesis found escaped inductionHypothesis =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    have notOpening : standsAt text position interpolationOpening = false := by
      rw [opening_of_rest located]
      exact Bool.eq_false_iff.mpr notParenthesis
    have escapes := escapeEnd_sound located escaped
    obtain ⟨sound, absent⟩ :=
      inductionHypothesis (restAt_advances located (escapeEnd_advances escaped))
    rw [lineHeadRestEnd]
    simp only [beq_self_eq_true, notParenthesis, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
      refine ⟨fun scan scanned => LineHeadRest.escape escapes (sound scan scanned),
        fun scanned stop head => ?_⟩
      cases head with
      | opening opens => rw [opens] at notOpening; cases notOpening
      | escape otherEscaped rest =>
        cases escapes.deterministic otherEscaped
        exact absent scanned stop rest
      | character first notBackslash =>
        exact notBackslash (same_character first (by simp [characterAt_of located]))
    · rename_i same
      rw [escaped] at same
      cases same
  | case4 position character after backslash notParenthesis escaped =>
    simp only [beq_iff_eq] at backslash
    subst backslash
    have notOpening : standsAt text position interpolationOpening = false := by
      rw [opening_of_rest located]
      exact Bool.eq_false_iff.mpr notParenthesis
    have invalid := escapeEnd_none located escaped
    rw [lineHeadRestEnd]
    simp only [beq_self_eq_true, notParenthesis, ↓reduceIte, Bool.false_eq_true]
    split
    · rename_i other same
      rw [escaped] at same
      cases same
    · refine ⟨fun _ scanned => by simp at scanned, fun _ stop head => ?_⟩
      cases head with
      | opening opens => rw [opens] at notOpening; cases notOpening
      | escape otherEscaped _ => cases invalid.deterministic otherEscaped
      | character first notBackslash =>
        exact notBackslash (same_character first (by simp [characterAt_of located]))
  | case5 position character after notBackslash ends =>
    rw [lineHeadRestEnd]
    simp only [notBackslash, ends, ↓reduceIte, Bool.false_eq_true]
    refine ⟨fun _ scanned => by simp at scanned, fun _ stop head => ?_⟩
    have atFirst : characterAt text position = some character := by simp [characterAt_of located]
    simp only [beq_iff_eq] at notBackslash
    cases head with
    | opening opens => exact notBackslash (same_character atFirst (standsAt_head opens))
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character first _ notLineBreak notClosing =>
      cases same_character atFirst first
      simp only [Bool.or_eq_true] at ends
      rcases ends with breaks | closes
      · rw [notLineBreak] at breaks
        cases breaks
      · rw [standsAt_of located, closes] at notClosing
        cases notClosing
  | case6 position character after notBackslash notEnds inductionHypothesis =>
    rw [lineHeadRestEnd]
    simp only [notBackslash, notEnds, ↓reduceIte, Bool.false_eq_true]
    have atFirst : characterAt text position = some character := by simp [characterAt_of located]
    simp only [beq_iff_eq] at notBackslash
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at notEnds
    obtain ⟨notBreak, notTriple⟩ := notEnds
    have notClosing : standsAt text position tripleQuote = false := by
      rw [standsAt_of located]
      exact notTriple
    obtain ⟨sound, absent⟩ := inductionHypothesis (restAt_step located)
    refine ⟨fun scan scanned =>
      LineHeadRest.character atFirst notBackslash notBreak notClosing (sound scan scanned),
      fun scanned stop head => ?_⟩
    cases head with
    | opening opens => exact notBackslash (same_character atFirst (standsAt_head opens))
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character first _ _ _ rest =>
      cases same_character atFirst first
      exact absent scanned stop rest

/-- An interpolation the lexer holds open is the relation's with its
lines located: each line's start with the characters from there on. -/
def OpenLocated (text : String) (opened : OpenInterpolation) : Prop :=
  opened.1.lines = opened.2.map Prod.fst ∧ ∀ entry ∈ opened.2, restAt text entry.1 = some entry.2

/-- What the lexer reads of a multi-line string's lines to an
interpolation is what `MultiLineHeadLines` derives, each line located,
and where it reads none, none stands. -/
theorem multiLineHeadLinesEnd_sound (opening : Nat) (read : List (Nat × List Char))
    (rest : List Char) (position : Nat) (located : restAt text position = some rest) :
    (∀ lines scan, multiLineHeadLinesEnd opening read rest position = some (lines, scan) →
      ∃ entries, lines = read.reverse ++ entries ∧
        MultiLineHeadLines text position (entries.map Prod.fst) scan.1 ∧
        (∀ entry ∈ entries, restAt text entry.1 = some entry.2)) ∧
    (multiLineHeadLinesEnd opening read rest position = none →
      ∀ starts stop, ¬ MultiLineHeadLines text position starts stop) := by
  induction read, rest, position using multiLineHeadLinesEnd.induct opening with
  | case1 read rest position closes =>
    rw [multiLineHeadLinesEnd]
    simp only [closes, ↓reduceIte]
    have closing : closesAt text position = true := by rw [closesAt_of_rest located]; exact closes
    refine ⟨fun _ _ scanned => by simp at scanned, fun _ starts stop lines => ?_⟩
    cases lines with
    | head notClosing _ | line notClosing _ _ => rw [closing] at notClosing; cases notClosing
  | case2 read rest position notClosing scan head =>
    rw [multiLineHeadLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte, head]
    have notCloses : closesAt text position = false := by
      rw [closesAt_of_rest located]
      exact Bool.eq_false_iff.mpr notClosing
    refine ⟨fun lines result scanned => ?_, fun absent => by cases absent⟩
    simp only [Option.some.injEq, Prod.mk.injEq] at scanned
    obtain ⟨rfl, rfl⟩ := scanned
    refine ⟨[(position, rest)], by simp, ?_, by simpa using located⟩
    exact MultiLineHeadLines.head notCloses ((lineHeadRestEnd_sound rest position located).1 _ head)
  | case3 read rest position notClosing noHead first line inductionHypothesis =>
    rw [multiLineHeadLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte, noHead]
    have notCloses : closesAt text position = false := by
      rw [closesAt_of_rest located]
      exact Bool.eq_false_iff.mpr notClosing
    have lineRest := (lineRestEnd_sound opening rest position located).1 first line
    obtain ⟨sound, absent⟩ :=
      inductionHypothesis (restAt_advances located (lineRestEnd_advances line))
    split
    · rename_i other same
      rw [line] at same
      cases same
      refine ⟨fun lines result scanned => ?_, fun scanned starts stop lines => ?_⟩
      · obtain ⟨entries, listed, more, entriesLocated⟩ := sound lines result scanned
        refine ⟨(position, rest) :: entries, by simp [listed], ?_, ?_⟩
        · exact MultiLineHeadLines.line notCloses lineRest more
        · intro entry member
          rcases List.mem_cons.mp member with rfl | member
          · exact located
          · exact entriesLocated entry member
      · cases lines with
        | head _ otherHead =>
          exact (lineHeadRestEnd_sound rest position located).2 noHead _ otherHead
        | line _ otherLine rest =>
          cases lineRest.deterministic otherLine
          exact absent scanned _ stop rest
    · rename_i other same
      rw [line] at same
      cases same
  | case4 read rest position notClosing noHead refused line =>
    rw [multiLineHeadLinesEnd]
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte, noHead]
    split
    · rename_i other same
      rw [line] at same
      cases same
    · refine ⟨fun _ _ scanned => by simp at scanned, fun _ starts stop lines => ?_⟩
      have noLineHead := (lineHeadRestEnd_sound rest position located).2 noHead
      have fails := (lineRestEnd_sound opening rest position located).2 refused line noLineHead
      cases lines with
      | head _ otherHead => exact noLineHead _ otherHead
      | line _ otherLine _ => exact otherLine.not_fails fails

/-- What the lexer reads of a string's head is what `InterpolationHead`
derives, the interpolation it opens located, and where it reads none,
none stands. -/
theorem interpolationHeadEnd_sound (rest : List Char) (position : Nat)
    (located : restAt text position = some rest) :
    (∀ opened scan, interpolationHeadEnd rest position = some (opened, scan) →
      InterpolationHead text position scan.1 opened.1 ∧ OpenLocated text opened) ∧
    (interpolationHeadEnd rest position = none →
      ∀ stop frame, ¬ InterpolationHead text position stop frame) := by
  have atFirst := characterAt_of located
  unfold interpolationHeadEnd
  split
  · rename_i after
    have quote : characterAt text position = some '\'' := by simpa using atFirst
    obtain ⟨sound, absent⟩ := nextStringHeadEnd_sound '\'' after (position + 1) (restAt_one located rfl)
    cases found : nextStringHeadEnd '\'' after (position + 1) with
    | some scan =>
      refine ⟨fun opened result scanned => ?_, fun scanned => by simp at scanned⟩
      simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at scanned
      obtain ⟨rfl, rfl⟩ := scanned
      exact ⟨InterpolationHead.single quote (sound scan found), rfl, by simp⟩
    | none =>
      refine ⟨fun _ _ scanned => by simp at scanned, fun _ stop frame head => ?_⟩
      cases head with
      | single _ rest => exact absent found _ rest
      | double otherQuote => cases same_character quote otherQuote
      | multiLine opens => cases same_character quote (standsAt_head opens)
  · rename_i after
    have quote : characterAt text position = some '"' := by simpa using atFirst
    split
    · rename_i triple
      have opens : standsAt text position tripleQuote = true := by
        rw [standsAt_of located]
        exact triple
      obtain ⟨more, equation⟩ := rest_of_tripleQuote located opens
      cases equation
      have afterQuotes := restAt_past_tripleQuote located
      simp only [List.drop_succ_cons, List.drop_zero]
      split
      · rename_i noEnding
        refine ⟨fun _ _ scanned => by simp at scanned, fun _ stop frame head => ?_⟩
        cases head with
        | single otherQuote => cases same_character quote otherQuote
        | double _ notMultiLine => rw [opens] at notMultiLine; cases notMultiLine
        | multiLine _ ending _ =>
          have := lineEndingEnd_none afterQuotes noEnding
          obtain ⟨_, atEnding, breaks⟩ := ending.first
          simp [characterIs_of atEnding, breaks] at this
      · rename_i first ending
        have lineEnding := lineEndingEnd_sound afterQuotes ending
        obtain ⟨sound, absent⟩ := multiLineHeadLinesEnd_sound position [] first.2 first.1
          (restAt_advances afterQuotes (lineEndingEnd_advances ending))
        cases found : multiLineHeadLinesEnd position [] first.2 first.1 with
        | some result =>
          refine ⟨fun opened scan scanned => ?_, fun scanned => by simp at scanned⟩
          simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at scanned
          obtain ⟨rfl, rfl⟩ := scanned
          obtain ⟨entries, listed, lines, entriesLocated⟩ := sound result.1 result.2 found
          simp only [List.reverse_nil, List.nil_append] at listed
          refine ⟨?_, ?_, ?_⟩
          · rw [listed, List.map_reverse]
            exact InterpolationHead.multiLine opens lineEnding lines
          · rfl
          · rw [listed]
            intro entry member
            exact entriesLocated entry (List.mem_reverse.mp member)
        | none =>
          refine ⟨fun _ _ scanned => by simp at scanned, fun _ stop frame head => ?_⟩
          cases head with
          | single otherQuote => cases same_character quote otherQuote
          | double _ notMultiLine => rw [opens] at notMultiLine; cases notMultiLine
          | multiLine _ otherEnding lines =>
            cases lineEnding.deterministic otherEnding
            exact absent found _ _ lines
    · rename_i notTriple
      have notMultiLine : standsAt text position tripleQuote = false := by
        rw [standsAt_of located]
        exact Bool.eq_false_iff.mpr notTriple
      obtain ⟨sound, absent⟩ := nextStringHeadEnd_sound '"' after (position + 1) (restAt_one located rfl)
      cases found : nextStringHeadEnd '"' after (position + 1) with
      | some scan =>
        refine ⟨fun opened result scanned => ?_, fun scanned => by simp at scanned⟩
        simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at scanned
        obtain ⟨rfl, rfl⟩ := scanned
        exact ⟨InterpolationHead.double quote notMultiLine (sound scan found), rfl, by simp⟩
      | none =>
        refine ⟨fun _ _ scanned => by simp at scanned, fun _ stop frame head => ?_⟩
        cases head with
        | single otherQuote => cases same_character quote otherQuote
        | double _ _ rest => exact absent found _ rest
        | multiLine opens => rw [opens] at notMultiLine; cases notMultiLine
  · rename_i notQuote notDouble
    refine ⟨fun _ _ scanned => by simp at scanned, fun _ stop frame head => ?_⟩
    rcases head.first with quote | quote
    · rcases rest with _ | ⟨character, after⟩
      · simp at atFirst
        rw [atFirst] at quote
        cases quote
      · simp only [List.head?_cons] at atFirst
        cases same_character atFirst quote
        exact notQuote after rfl
    · rcases rest with _ | ⟨character, after⟩
      · simp at atFirst
        rw [atFirst] at quote
        cases quote
      · simp only [List.head?_cons] at atFirst
        cases same_character atFirst quote
        exact notDouble after rfl

/-- What the lexer reads of a string's text after an interpolation is
what `SegmentRead` derives, an interpolation left open located, and its
refusal what `SegmentRefused` derives. -/
theorem segmentEnd_sound (frame : Interpolation) (entries : List (Nat × List Char))
    (rest : List Char) (position : Nat) (located : restAt text position = some rest)
    (frameLocated : OpenLocated text (frame, entries)) :
    (∀ after scan, segmentEnd frame entries rest position = .ok (after, scan) →
      SegmentRead text frame position scan.1 (after.map Prod.fst) ∧
        ∀ opened, after = some opened → OpenLocated text opened) ∧
    (∀ refused, segmentEnd frame entries rest position = .error refused →
      SegmentRefused text frame position refused) := by
  obtain ⟨linesListed, linesLocated⟩ := frameLocated
  simp only at linesListed linesLocated
  unfold segmentEnd
  split
  · rename_i quote form
    obtain ⟨headSound, headNone⟩ := nextStringHeadEnd_sound quote rest position located
    obtain ⟨sound, fails⟩ := nextStringRestEnd_sound quote frame.opening rest position located
    cases head : nextStringHeadEnd quote rest position with
    | some scan =>
      refine ⟨fun after result scanned => ?_, fun _ scanned => by simp at scanned⟩
      simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
      obtain ⟨rfl, rfl⟩ := scanned
      refine ⟨SegmentRead.quotedMiddle form (headSound scan head), ?_⟩
      intro opened same
      cases same
      exact ⟨linesListed, linesLocated⟩
    | none =>
      cases scanning : nextStringRestEnd quote frame.opening rest position with
      | ok scan =>
        refine ⟨fun after result scanned => ?_, fun _ scanned => by simp at scanned⟩
        simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
        obtain ⟨rfl, rfl⟩ := scanned
        exact ⟨SegmentRead.quotedTail form (sound scan scanning), fun _ same => by cases same⟩
      | error refused =>
        refine ⟨fun _ _ scanned => by simp at scanned, fun other scanned => ?_⟩
        cases scanned
        exact SegmentRefused.quoted form
          (fails true refused scanning fun _ stop found => headNone head stop found)
  · rename_i form
    obtain ⟨headSound, headNone⟩ := lineHeadRestEnd_sound rest position located
    cases head : lineHeadRestEnd rest position with
    | some scan =>
      refine ⟨fun after result scanned => ?_, fun _ scanned => by simp at scanned⟩
      simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
      obtain ⟨rfl, rfl⟩ := scanned
      refine ⟨SegmentRead.inlineMiddle form (headSound scan head), ?_⟩
      intro opened same
      cases same
      exact ⟨linesListed, linesLocated⟩
    | none =>
      obtain ⟨lineSound, lineFails⟩ := lineRestEnd_sound frame.opening rest position located
      cases line : lineRestEnd frame.opening rest position with
      | error refused =>
        refine ⟨fun _ _ scanned => by simp at scanned, fun other scanned => ?_⟩
        cases scanned
        exact SegmentRefused.lineFails form (lineFails refused line (headNone head))
      | ok first =>
        dsimp only
        have lineRest := lineSound first line
        have next := restAt_advances located (lineRestEnd_advances line)
        obtain ⟨linesSound, linesNone⟩ :=
          multiLineHeadLinesEnd_sound frame.opening [] first.2 first.1 next
        cases headLines : multiLineHeadLinesEnd frame.opening [] first.2 first.1 with
        | some found =>
          dsimp only
          refine ⟨fun after result scanned => ?_, fun _ scanned => by simp at scanned⟩
          simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
          obtain ⟨rfl, rfl⟩ := scanned
          obtain ⟨added, listed, lines, addedLocated⟩ := linesSound found.1 found.2 headLines
          simp only [List.reverse_nil, List.nil_append] at listed
          refine ⟨?_, ?_⟩
          · simp only [Option.map_some, listed, List.map_reverse]
            exact SegmentRead.linesMiddle form lineRest lines
          · intro opened same
            cases same
            refine ⟨by simp [linesListed, listed], ?_⟩
            intro entry member
            rcases List.mem_append.mp member with member | member
            · rw [listed] at member
              exact addedLocated entry (List.mem_reverse.mp member)
            · exact linesLocated entry member
        | none =>
          dsimp only
          obtain ⟨closedSound, closedFails⟩ :=
            multiLineLinesEnd_sound frame.opening [] first.2 first.1 next
          cases closed : multiLineLinesEnd frame.opening [] first.2 first.1 with
          | error refused =>
            refine ⟨fun _ _ scanned => by simp at scanned, fun other scanned => ?_⟩
            cases scanned
            exact SegmentRefused.linesFail form lineRest
              (closedFails refused closed (linesNone headLines))
          | ok scan =>
            dsimp only
            obtain ⟨lines, listed, read, entriesLocated, stops⟩ := closedSound scan closed
            simp only [List.reverse_nil, List.nil_append] at listed
            have allLocated : ∀ entry ∈ entries.reverse ++ scan.lines,
                restAt text entry.1 = some entry.2 := by
              intro entry member
              rcases List.mem_append.mp member with member | member
              · exact linesLocated entry (List.mem_reverse.mp member)
              · rw [listed] at member
                exact entriesLocated entry member
            have found := firstUnindented_eq (text := text) scan.indentation _ allLocated
            have starts : (entries.reverse ++ scan.lines).map Prod.fst =
                frame.lines.reverse ++ lines.map Prod.fst := by
              simp [linesListed, listed, List.map_reverse]
            rw [starts] at found
            split
            · rename_i line unindented
              refine ⟨fun _ _ scanned => by simp at scanned, fun other scanned => ?_⟩
              cases scanned
              rw [found] at unindented
              exact SegmentRefused.unindented form lineRest read unindented
            · rename_i indented
              refine ⟨fun after result scanned => ?_, fun _ scanned => by simp at scanned⟩
              simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
              obtain ⟨rfl, rfl⟩ := scanned
              rw [found, List.find?_eq_none] at indented
              have all : (frame.lines.reverse ++ lines.map Prod.fst).all
                  (lineIndented text scan.indentation) = true := by
                rw [List.all_eq_true]
                intro line member
                simpa using indented line member
              refine ⟨?_, fun _ same => by cases same⟩
              simp only [Option.map_none]
              rw [stops]
              exact SegmentRead.linesTail form lineRest read all

theorem closingSegment_some {stack outer : List OpenInterpolation} {first : Char}
    {others : List Char} {position : Nat}
    {result : Except Refusal (Option OpenInterpolation × Scan)}
    (closing : closingSegment stack (first :: others) position = some (result, outer)) :
    ∃ frame entries, stack = (frame, entries) :: outer ∧ first = ')' ∧ frame.parentheses = 0 ∧
      segmentEnd frame entries others (position + 1) = result := by
  unfold closingSegment at closing
  split at closing
  · rename_i frame entries rest after same
    simp only [List.cons.injEq] at same
    obtain ⟨rfl, rfl⟩ := same
    split at closing
    · rename_i balanced
      simp only [Option.some.injEq, Prod.mk.injEq] at closing
      obtain ⟨rfl, rfl⟩ := closing
      exact ⟨frame, entries, rfl, rfl, by simpa using balanced, rfl⟩
    · cases closing
  · cases closing

theorem closingSegment_none {stack : List OpenInterpolation} {first : Char}
    {others : List Char} {position : Nat}
    (located : restAt text position = some (first :: others))
    (absent : closingSegment stack (first :: others) position = none) :
    closesInterpolation (stack.map Prod.fst) text position = false := by
  have atFirst : characterAt text position = some first := by simp [characterAt_of located]
  rcases stack with _ | ⟨⟨frame, entries⟩, outer⟩
  · rfl
  · simp only [List.map_cons, closesInterpolation, characterIs_of atFirst]
    by_cases parenthesis : first = ')'
    · subst parenthesis
      simp only [closingSegment] at absent
      split at absent
      · cases absent
      · rename_i unbalanced
        simpa using unbalanced
    · simp [parenthesis]

theorem afterSegmentOpen_map (outer : List OpenInterpolation) (after : Option OpenInterpolation) :
    (afterSegmentOpen outer after).map Prod.fst =
      afterSegment (outer.map Prod.fst) (after.map Prod.fst) := by
  cases after <;> rfl

theorem countOpen_map (stack : List OpenInterpolation) (piece : Piece) :
    (countOpen stack piece).map Prod.fst = countParentheses (stack.map Prod.fst) piece := by
  rcases stack with _ | ⟨⟨frame, entries⟩, outer⟩
  · cases piece <;> rfl
  · cases piece with
    | token token =>
      simp only [countOpen, List.map_cons, countParentheses]
      split
      · rfl
      · split <;> rfl
    | whitespace => rfl
    | comment => rfl

theorem countOpen_located {stack : List OpenInterpolation} {piece : Piece}
    (located : ∀ opened ∈ stack, OpenLocated text opened) :
    ∀ opened ∈ countOpen stack piece, OpenLocated text opened := by
  rcases stack with _ | ⟨⟨frame, entries⟩, outer⟩
  · cases piece <;> exact located
  · have top := located _ (List.mem_cons_self ..)
    have below : ∀ opened ∈ outer, OpenLocated text opened :=
      fun opened member => located opened (List.mem_cons_of_mem _ member)
    have reframed : ∀ parentheses,
        OpenLocated text ({ frame with parentheses := parentheses }, entries) :=
      fun _ => top
    intro opened member
    cases piece with
    | token token =>
      simp only [countOpen] at member
      split at member
      · rcases List.mem_cons.mp member with rfl | member
        · exact reframed _
        · exact below opened member
      · split at member
        · rcases List.mem_cons.mp member with rfl | member
          · exact reframed _
          · exact below opened member
        · exact located opened member
    | whitespace => exact located opened member
    | comment => exact located opened member

theorem headAt_some {rest : List Char} {position : Nat} {opened : OpenInterpolation} {scan : Scan}
    (headed : headAt dialect rest position = some (opened, scan)) :
    dialect = .newspeakNext ∧ interpolationHeadEnd rest position = some (opened, scan) := by
  cases dialect with
  | newspeak3 => cases headed
  | newspeakNext => exact ⟨rfl, headed⟩

theorem headAt_none {rest : List Char} {position : Nat}
    (located : restAt text position = some rest) (absent : headAt dialect rest position = none) :
    dialect = .newspeakNext → ∀ stop frame, ¬ InterpolationHead text position stop frame := by
  intro next
  subst next
  exact (interpolationHeadEnd_sound rest position located).2 absent

end Interpolations

/-! ## The segmentation -/

/-- A piece the lexer refuses for its line break holds one where the
relation says, inside a one-line string's interpolation. -/
theorem brokenLine_some {text : String} {stack : List OpenInterpolation} {rest : List Char}
    {position stop line : Nat} (located : restAt text position = some rest)
    (broken : brokenLine stack rest position stop = some line) :
    innermostOneLine (stack.map Prod.fst) = true ∧ lineBreakBetween text position stop = some line := by
  unfold brokenLine at broken
  split at broken
  · rename_i oneLine
    exact ⟨oneLine, by simp [lineBreakBetween, located, broken]⟩
  · cases broken

/-- A piece the lexer reads on holds no line break inside a one-line
string's interpolation. -/
theorem brokenLine_none {text : String} {stack : List OpenInterpolation} {rest : List Char}
    {position stop : Nat} (located : restAt text position = some rest)
    (broken : brokenLine stack rest position stop = none) :
    innermostOneLine (stack.map Prod.fst) = true → lineBreakBetween text position stop = none := by
  intro oneLine
  unfold brokenLine at broken
  simp only [oneLine, ↓reduceIte] at broken
  simp [lineBreakBetween, located, broken]

/-- The pieces read before, `read`, put in front of a reading's pieces;
a refusal drops them. -/
def prependRead (read : List Piece) : Except Refusal (List Piece) → Except Refusal (List Piece)
  | .ok pieces => .ok (read ++ pieces)
  | .error refused => .error refused

/-- A token a candidate is begins where the candidate does. -/
theorem Candidate.token_start {text : String} {previous : Option Piece} {position stop : Nat}
    {piece : Piece} (candidate : Candidate dialect text previous position piece stop)
    {token : Token}
    (same : piece = .token token) : token.start = position := by
  cases candidate <;> cases same <;> rfl

/-- What `lexFrom` answers is the reading's one segmentation from
`position`, with the interpolations `stack` open, after the pieces it
has read. -/
theorem lexFrom_sound {text : String} (stack : List OpenInterpolation) (previous : Option Piece)
    (previousFirst : Option Char) (rest : List Char) (position : Nat) (read : List Piece)
    (located : restAt text position = some rest)
    (firstOfPrevious : ∀ token, previous = some (.token token) →
      characterAt text token.start = previousFirst)
    (stackLocated : ∀ opened ∈ stack, OpenLocated text opened) :
    ∃ result, SegmentsFrom dialect text (stack.map Prod.fst) position previous result ∧
      lexFrom dialect stack previous previousFirst rest position read =
          prependRead read.reverse result := by
  induction stack, previous, previousFirst, rest, position, read using lexFrom.induct dialect with
  | case1 previous previousFirst position read =>
    refine ⟨_, SegmentsFrom.finish (by simp [isEnd_of located]), ?_⟩
    simp [lexFrom, prependRead]
  | case2 previous previousFirst position read frame entries outer =>
    refine ⟨_, SegmentsFrom.refuse (RefusedAt.unclosed (frame := frame) (outer := outer.map Prod.fst)
      rfl (by simp [isEnd_of located])), ?_⟩
    simp [lexFrom, prependRead]
  | case3 stack previous previousFirst position read first others after scan outer closing piece
      inductionHypothesis =>
    simp only [piece] at inductionHypothesis
    obtain ⟨frame, entries, rfl, rfl, balanced, scanned⟩ := closingSegment_some closing
    have atFirst : characterAt text position = some ')' := by simp [characterAt_of located]
    have frameLocated := stackLocated _ (List.mem_cons_self ..)
    obtain ⟨sound, _⟩ := segmentEnd_sound frame entries others (position + 1)
      (restAt_one located rfl) frameLocated
    obtain ⟨segmentRead, afterLocated⟩ := sound after scan scanned
    have next := restAt_advances located (closingSegment_advances closing)
    have firstOfFound : ∀ token,
        some (Piece.token ⟨segmentKind (after.map Prod.fst), position, scan.1, joins previous⟩) =
          some (.token token) → characterAt text token.start = some ')' := by
      intro token same
      simp only [Option.some.injEq, Piece.token.injEq] at same
      subst same
      exact atFirst
    have nextLocated : ∀ opened ∈ afterSegmentOpen outer after, OpenLocated text opened := by
      intro opened member
      cases after with
      | none => exact stackLocated opened (List.mem_cons_of_mem _ member)
      | some inner =>
        rcases List.mem_cons.mp member with rfl | member
        · exact afterLocated _ rfl
        · exact stackLocated opened (List.mem_cons_of_mem _ member)
    obtain ⟨result, segments, reads⟩ := inductionHypothesis next firstOfFound nextLocated
    rw [lexFrom, closing]
    simp only
    rw [reads]
    have step : Step dialect text (((frame, entries) :: outer).map Prod.fst) previous position
        (.token ⟨segmentKind (after.map Prod.fst), position, scan.1, joins previous⟩) scan.1
        ((afterSegmentOpen outer after).map Prod.fst) := by
      rw [afterSegmentOpen_map]
      exact Step.segment rfl atFirst balanced segmentRead
    cases result with
    | ok pieces => exact ⟨_, SegmentsFrom.read step segments, by simp [prependRead]⟩
    | error refused => exact ⟨_, SegmentsFrom.readThenRefused step segments, rfl⟩
  | case4 stack previous previousFirst position read first others refused outer closing =>
    obtain ⟨frame, entries, rfl, rfl, balanced, scanned⟩ := closingSegment_some closing
    have atFirst : characterAt text position = some ')' := by simp [characterAt_of located]
    obtain ⟨_, fails⟩ := segmentEnd_sound frame entries others (position + 1)
      (restAt_one located rfl) (stackLocated _ (List.mem_cons_self ..))
    rw [lexFrom, closing]
    exact ⟨_, SegmentsFrom.refuse (RefusedAt.segment (outer := outer.map Prod.fst) rfl atFirst
      balanced (fails refused scanned)), rfl⟩
  | case5 stack previous previousFirst position read first others closing opened scan headed line
      broken =>
    obtain ⟨next, found⟩ := headAt_some headed
    obtain ⟨opens, _⟩ :=
      (interpolationHeadEnd_sound (first :: others) position located).1 opened scan found
    have notClosing := closingSegment_none located closing
    obtain ⟨oneLine, between⟩ := brokenLine_some located broken
    rw [lexFrom, closing]
    simp only
    rw [headed]
    simp only
    rw [broken]
    exact ⟨_, SegmentsFrom.refuse (RefusedAt.brokenHead next oneLine notClosing opens between), rfl⟩
  | case6 stack previous previousFirst position read first others closing opened scan headed broken
      piece inductionHypothesis =>
    simp only [piece] at inductionHypothesis
    obtain ⟨next, found⟩ := headAt_some headed
    obtain ⟨opens, openedLocated⟩ :=
      (interpolationHeadEnd_sound (first :: others) position located).1 opened scan found
    have notClosing := closingSegment_none located closing
    have afterHead := restAt_advances located (headAt_advances headed)
    have atFirst : characterAt text position = some first := by simp [characterAt_of located]
    have firstOfFound : ∀ token,
        some (Piece.token ⟨.stringHead, position, scan.1, joins previous⟩) = some (.token token) →
          characterAt text token.start = some first := by
      intro token same
      simp only [Option.some.injEq, Piece.token.injEq] at same
      subst same
      exact atFirst
    have nextLocated : ∀ other ∈ opened :: stack, OpenLocated text other := by
      intro other member
      rcases List.mem_cons.mp member with rfl | member
      · exact openedLocated
      · exact stackLocated other member
    obtain ⟨result, segments, reads⟩ := inductionHypothesis afterHead firstOfFound nextLocated
    rw [lexFrom, closing]
    simp only
    rw [headed]
    simp only
    rw [broken]
    simp only
    rw [reads]
    have step := Step.head (stack := stack.map Prod.fst) (previous := previous) next notClosing opens
      (brokenLine_none located broken)
    cases result with
    | ok pieces => exact ⟨_, SegmentsFrom.read step segments, by simp [prependRead]⟩
    | error refused => exact ⟨_, SegmentsFrom.readThenRefused step segments, rfl⟩
  | case7 stack previous previousFirst position read first others closing headed found chosen line
      broken =>
    have notClosing := closingSegment_none located closing
    have noHead := headAt_none located headed
    have lexeme := longest_lexeme located firstOfPrevious chosen
    obtain ⟨oneLine, between⟩ := brokenLine_some located broken
    rw [lexFrom, closing]
    simp only
    rw [headed]
    simp only
    rw [chosen]
    simp only
    rw [broken]
    exact ⟨_, SegmentsFrom.refuse (RefusedAt.brokenLexeme oneLine notClosing noHead lexeme between),
      rfl⟩
  | case8 stack previous previousFirst position read first others closing headed found chosen
      broken inductionHypothesis =>
    have notClosing := closingSegment_none located closing
    have noHead := headAt_none located headed
    have lexeme := longest_lexeme located firstOfPrevious chosen
    have advances := candidatesAt_advance found (longest_mem chosen)
    have next := restAt_advances located advances
    have firstOfFound : ∀ token, some found.piece = some (.token token) →
        characterAt text token.start = some first := by
      intro token same
      simp only [Option.some.injEq] at same
      have starts := (candidatesAt_sound located firstOfPrevious (longest_mem chosen)).token_start
        same
      rw [starts, characterAt_of located]
      rfl
    obtain ⟨result, segments, reads⟩ :=
      inductionHypothesis next firstOfFound (countOpen_located stackLocated)
    rw [lexFrom, closing]
    simp only
    rw [headed]
    simp only
    rw [chosen]
    simp only
    rw [broken]
    simp only
    rw [reads]
    have step := Step.lexeme notClosing noHead lexeme (brokenLine_none located broken)
    rw [← countOpen_map] at step
    cases result with
    | ok pieces => exact ⟨_, SegmentsFrom.read step segments, by simp [prependRead]⟩
    | error refused => exact ⟨_, SegmentsFrom.readThenRefused step segments, rfl⟩
  | case9 stack previous previousFirst position read first others closing headed none =>
    have notClosing := closingSegment_none located closing
    have noHead := headAt_none located headed
    rw [lexFrom, closing]
    simp only
    rw [headed]
    simp only
    rw [none]
    exact ⟨_, SegmentsFrom.refuse (RefusedAt.lexical notClosing noHead (refusalAt_sound located
      (no_candidate located firstOfPrevious none) noHead)), rfl⟩

/-- What `lex` answers is a segmentation of the text. -/
-- spec: lex.source
-- spec: lex.longest-token
theorem lex_sound {text : String} {result : Except Refusal (List Piece)} :
    lex dialect text = result → Segments dialect text result := by
  intro lexed
  subst lexed
  unfold lex
  split
  · rename_i long
    exact Segments.tooLong long
  · rename_i within
    obtain ⟨result, segments, reads⟩ := lexFrom_sound (text := text) [] none none text.toList 0 []
      (by simp [restAt, suffixAt]) (fun _ same => by cases same) (fun _ member => by cases member)
    rw [reads]
    cases result <;> exact Segments.read (Nat.le_of_not_lt within) segments
/-- `lex` answers every segmentation of the text: there is only one. -/
-- spec: lex.source
-- spec: lex.longest-token
theorem lex_complete {text : String} {result : Except Refusal (List Piece)} :
    Segments dialect text result → lex dialect text = result :=
  fun segments => Segments.unique (lex_sound rfl) segments

/-- Every text has exactly one segmentation, the one `lex` computes:
`∃! result, Segments dialect text result` written out, since neither Lean's core
nor Batteries declares `∃!`. -/
-- spec: lex.source
-- spec: lex.longest-token
theorem segmentation_exists_unique (dialect : Dialect) (text : String) :
    ∃ result, Segments dialect text result ∧
      ∀ other, Segments dialect text other → other = result :=
  ⟨lex dialect text, lex_sound rfl, fun _ segments => (lex_complete segments).symm⟩

/-! ## The examples, computed

The segmentations `Examples.lean` derives, each computed by `lex` in the
kernel (`decide +kernel`, which the kernel checks by evaluating `lex`,
no compiled code trusted), so that the function and the relation are
seen to agree on them apart from the proofs above. A text past `u32`
offsets is too long to evaluate; its refusal follows from the
theorems. -/

/-- `a:=` is the identifier `a`, then the refused `:=`: a keyword's `:`
is not followed by `=`. -/
-- spec: lex.keyword
-- spec: lex.assignment-refused
theorem lex_identifier_then_assignment :
    lex .newspeak3 "a:=" = .error ⟨.assignment, 1⟩ := by
  decide +kernel

/-- `x::=` is the identifier `x` and the punctuation `::=`: a setter
keyword's `::` is not followed by `=`. -/
-- spec: lex.setter-keyword
-- spec: lex.punctuation
theorem lex_identifier_then_colon_colon_equals :
    lex .newspeak3 "x::=" = .ok [.token ⟨.identifier, 0, 1, false⟩,
      .token ⟨.colonColonEquals, 1, 4, true⟩,
      .token ⟨.endOfInput, 4, 4, true⟩] := by
  decide +kernel

/-- `x:: y` is the setter keyword `x::`, longer than the identifier and
than the keyword, which a second `:` excludes. -/
-- spec: lex.setter-keyword
-- spec: lex.keyword
-- spec: lex.longest-token
theorem lex_setter_keyword :
    lex .newspeak3 "x:: y" = .ok [.token ⟨.setterKeyword, 0, 3, false⟩, .whitespace 3 4,
      .token ⟨.identifier, 4, 5, false⟩, .token ⟨.endOfInput, 5, 5, true⟩] := by
  decide +kernel

/-- `16r1F` is one radix number, longer than the decimal number `16`. -/
-- spec: lex.number.radix
-- spec: lex.longest-token
theorem lex_radix_number :
    lex .newspeak3 "16r1F" = .ok [.token ⟨.radixNumber, 0, 5, false⟩,
      .token ⟨.endOfInput, 5, 5, true⟩] := by
  decide +kernel

/-- `16rZZ` is one radix number: whether its digits are digits of its
radix is the grammar's check (`syntax.literal.number`), not the
lexer's. -/
-- spec: lex.number.radix
theorem lex_radix_number_with_digits_past_its_radix :
    lex .newspeak3 "16rZZ" = .ok [.token ⟨.radixNumber, 0, 5, false⟩,
      .token ⟨.endOfInput, 5, 5, true⟩] := by
  decide +kernel

/-- `2r` is the number `2` and the identifier `r`: no extended digit
follows the `r`. -/
-- spec: lex.number.radix
theorem lex_radix_without_digits :
    lex .newspeak3 "2r" = .ok [.token ⟨.decimalNumber, 0, 1, false⟩,
      .token ⟨.identifier, 1, 2, true⟩,
      .token ⟨.endOfInput, 2, 2, true⟩] := by
  decide +kernel

/-- `1e` is the number `1` and the identifier `e`: an exponent is taken
only when complete. -/
-- spec: lex.number
theorem lex_exponent_without_digits :
    lex .newspeak3 "1e" = .ok [.token ⟨.decimalNumber, 0, 1, false⟩,
      .token ⟨.identifier, 1, 2, true⟩,
      .token ⟨.endOfInput, 2, 2, true⟩] := by
  decide +kernel

/-- `1.` is the number `1` and the punctuation `.`: a fraction is taken
only when complete. -/
-- spec: lex.number
theorem lex_fraction_without_digits :
    lex .newspeak3 "1." = .ok [.token ⟨.decimalNumber, 0, 1, false⟩, .token ⟨.dot, 1, 2, true⟩,
      .token ⟨.endOfInput, 2, 2, true⟩] := by
  decide +kernel

/-- `3 -4`, a `-` before a digit after an operand: the binary selector
`-` joined to the number `4`, which the grammar reads as a subtraction
or a negative number. -/
-- spec: lex.number.sign
theorem lex_sign_after_an_operand :
    lex .newspeak3 "3 -4" = .ok [.token ⟨.decimalNumber, 0, 1, false⟩, .whitespace 1 2,
      .token ⟨.binarySelector, 2, 3, false⟩, .token ⟨.decimalNumber, 3, 4, true⟩,
      .token ⟨.endOfInput, 4, 4, true⟩] := by
  decide +kernel

/-- `-16rFF` is `-`, the number `16` and the identifier `rFF`: a radix
number never follows a number's sign. -/
-- spec: lex.number.sign
-- spec: lex.number.radix
theorem lex_no_radix_after_a_sign :
    lex .newspeak3 "-16rFF" = .ok [.token ⟨.binarySelector, 0, 1, false⟩,
      .token ⟨.decimalNumber, 1, 3, true⟩,
      .token ⟨.identifier, 3, 6, true⟩, .token ⟨.endOfInput, 6, 6, true⟩] := by
  decide +kernel

/-- `>>` is one binary selector, longer than the punctuation `>`. -/
-- spec: lex.binary-selector
theorem lex_two_greater_thans :
    lex .newspeak3 ">>" = .ok [.token ⟨.binarySelector, 0, 2, false⟩,
      .token ⟨.endOfInput, 2, 2, true⟩] := by
  decide +kernel

/-- `|||` is `||` and `|`: outside a symbol, two bars are the token
`||`. -/
-- spec: lex.binary-selector
-- spec: lex.punctuation
theorem lex_three_bars :
    lex .newspeak3 "|||" = .ok [.token ⟨.doubleBar, 0, 2, false⟩, .token ⟨.bar, 2, 3, true⟩,
      .token ⟨.endOfInput, 3, 3, true⟩] := by
  decide +kernel

/-- `#||` is one symbol: after `#`, a binary selector may begin with
`||`, as §4.2's `binSel` lets it. -/
-- spec: lex.symbol
-- spec: lex.binary-selector
theorem lex_symbol_of_two_bars :
    lex .newspeak3 "#||" = .ok [.token ⟨.symbol, 0, 3, false⟩,
      .token ⟨.endOfInput, 3, 3, true⟩] := by
  decide +kernel

/-- `#||///` is the symbol `#||` and a line comment: a symbol's binary
selector ends before `///` too. -/
-- spec: lex.symbol
-- spec: lex.comment.line
theorem lex_symbol_of_two_bars_before_a_line_comment :
    lex .newspeak3 "#||///" = .ok [.token ⟨.symbol, 0, 3, false⟩, .comment 3 6 false,
      .token ⟨.endOfInput, 6, 6, false⟩] := by
  decide +kernel

/-- `////` is one line comment: a line comment begins wherever `///`
stands. -/
-- spec: lex.comment.line
theorem lex_four_slashes :
    lex .newspeak3 "////" = .ok [.comment 0 4 false, .token ⟨.endOfInput, 4, 4, false⟩] := by
  decide +kernel

/-- `""""` is the one-character string `"""` and the start of another,
which reaches the end unclosed. -/
-- spec: lex.string.one-character
-- spec: lex.string.double-quoted
theorem lex_four_double_quotes :
    lex .newspeak3 "\"\"\"\"" = .error ⟨.doubleQuotedString, 3⟩ := by
  decide +kernel

/-- `"""" "` is the one-character string `"""` and the one-character
string holding a space. -/
-- spec: lex.string.one-character
theorem lex_four_double_quotes_and_another_string :
    lex .newspeak3 "\"\"\"\" \"" = .ok [.token ⟨.doubleQuotedString, 0, 3, false⟩,
      .token ⟨.doubleQuotedString, 3, 6, true⟩, .token ⟨.endOfInput, 6, 6, true⟩] := by
  decide +kernel

/-- `(* (* *)` is refused: the inner `(*` opens a comment the `*)`
closes, and the outer one reaches the end unclosed. -/
-- spec: lex.comment.block
theorem lex_nested_comment_unclosed :
    lex .newspeak3 "(* (* *)" = .error ⟨.blockComment, 0⟩ := by
  decide +kernel

/-- `'it''s'` is one string: a doubled quote is taken whenever it
stands. -/
-- spec: lex.string.single-quoted
theorem lex_doubled_quote :
    lex .newspeak3 "'it''s'" = .ok [.token ⟨.singleQuotedString, 0, 7, false⟩,
      .token ⟨.endOfInput, 7, 7, true⟩] := by
  decide +kernel

-- spec: lex.string.single-quoted
theorem lex_single_quoted_string_unclosed :
    lex .newspeak3 "'abc" = .error ⟨.singleQuotedString, 0⟩ := by
  decide +kernel

-- spec: lex.string.double-quoted
theorem lex_double_quoted_string_unclosed :
    lex .newspeak3 "\"abc" = .error ⟨.doubleQuotedString, 0⟩ := by
  decide +kernel

/-- `37r1` is one radix number: a radix past 36 is refused by the
grammar (`syntax.literal.number`), not by the lexer. -/
-- spec: lex.number.radix
theorem lex_radix_past_thirty_six :
    lex .newspeak3 "37r1" = .ok [.token ⟨.radixNumber, 0, 4, false⟩,
      .token ⟨.endOfInput, 4, 4, true⟩] := by
  decide +kernel

/-- `2r12` is one radix number: a digit beyond the radix is refused by
the grammar (`syntax.literal.number`), not by the lexer. -/
-- spec: lex.number.radix
theorem lex_digit_beyond_the_radix :
    lex .newspeak3 "2r12" = .ok [.token ⟨.radixNumber, 0, 4, false⟩,
      .token ⟨.endOfInput, 4, 4, true⟩] := by
  decide +kernel

-- spec: lex.assignment-refused
theorem lex_assignment_refused :
    lex .newspeak3 ":=" = .error ⟨.assignment, 0⟩ := by
  decide +kernel

-- spec: lex.literal-array-refused
theorem lex_literal_array_refused :
    lex .newspeak3 "#(" = .error ⟨.literalArray, 0⟩ := by
  decide +kernel

/-- `#'abc` is refused as its string is, under the string's rule, at the
string's quote. -/
-- spec: lex.symbol
-- spec: lex.string.single-quoted
theorem lex_symbol_string_unclosed :
    lex .newspeak3 "#'abc" = .error ⟨.singleQuotedString, 1⟩ := by
  decide +kernel

/-- `#///` is a refused `#`: no binary selector begins at `///`. -/
-- spec: lex.symbol
-- spec: lex.comment.line
theorem lex_symbol_before_a_line_comment :
    lex .newspeak3 "#///" = .error ⟨.symbol, 0⟩ := by
  decide +kernel

/-- `$` begins no token, whitespace or comment. -/
-- spec: lex.source
theorem lex_dollar_refused :
    lex .newspeak3 "$" = .error ⟨.source, 0⟩ := by
  decide +kernel

/-- A character outside ASCII outside a comment and a string. -/
-- spec: lex.source
theorem lex_non_ascii_refused :
    lex .newspeak3 "é" = .error ⟨.source, 0⟩ := by
  decide +kernel

/-- A metadata comment: past whitespace, `:`, a tag and `:`. -/
-- spec: lex.comment.metadata
theorem lex_metadata_comment :
    lex .newspeak3 "(* :module: a *)" = .ok [.comment 0 16 true,
      .token ⟨.endOfInput, 16, 16, false⟩] := by
  decide +kernel

/-- A comment nested in a comment closes before it. -/
-- spec: lex.comment.block
theorem lex_nested_comment :
    lex .newspeak3 "(*(**)*)" = .ok [.comment 0 8 false, .token ⟨.endOfInput, 8, 8, false⟩] := by
  decide +kernel

/-- `#at:put` is `#at:` and the identifier `put`. -/
-- spec: lex.symbol
theorem lex_symbol_of_keywords :
    lex .newspeak3 "#at:put" = .ok [.token ⟨.symbol, 0, 4, false⟩, .token ⟨.identifier, 4, 7, true⟩,
      .token ⟨.endOfInput, 7, 7, true⟩] := by
  decide +kernel

/-- `a +/// x` is `a`, `+` and a line comment. -/
-- spec: lex.binary-selector
-- spec: lex.comment.line
theorem lex_selector_before_a_line_comment :
    lex .newspeak3 "a +/// x" = .ok [.token ⟨.identifier, 0, 1, false⟩, .whitespace 1 2,
      .token ⟨.binarySelector, 2, 3, false⟩, .comment 3 8 false,
      .token ⟨.endOfInput, 8, 8, false⟩] := by
  decide +kernel

/-- `class` has a token of its own; `lazy` is an identifier. -/
-- spec: lex.unreserved-words
theorem lex_words_with_tokens :
    lex .newspeak3 "class lazy" = .ok [.token ⟨.classWord, 0, 5, false⟩, .whitespace 5 6,
      .token ⟨.identifier, 6, 10, false⟩, .token ⟨.endOfInput, 10, 10, true⟩] := by
  decide +kernel

/-! ### NewspeakNext's numbers

The examples of `crates/ns-syntax/tests/dialects.rs` and
`lexer_refusals.rs` for `r[lex.next.number.separator]` and
`r[lex.next.number.prefix]`, computed by `lex` in the kernel; the
segmentation each states follows by `lex_sound`. -/

/-- In NewspeakNext every digit run of a number may hold a `_` between
two of its digits: the integer's, the fraction's, the exponent's and a
radix number's two runs. -/
-- spec: lex.next.number.separator
theorem lex_digit_separator_in_every_run :
    lex .newspeakNext "1_000.000_1 1e1_0 1_6rF_F" = .ok [
      .token ⟨.decimalNumber, 0, 11, false⟩, .whitespace 11 12,
      .token ⟨.decimalNumber, 12, 17, false⟩, .whitespace 17 18,
      .token ⟨.radixNumber, 18, 25, false⟩, .token ⟨.endOfInput, 25, 25, true⟩] := by
  decide +kernel

/-- A `_` no digit follows ends the number: `1_foo` is `1` and the
identifier `_foo`, `1_ 1._5` the numbers `1` and `1`, identifiers and a
dot. -/
-- spec: lex.next.number.separator
theorem lex_separator_only_before_a_digit :
    lex .newspeakNext "1_foo 1_ 1._5" = .ok [
      .token ⟨.decimalNumber, 0, 1, false⟩, .token ⟨.identifier, 1, 5, true⟩,
      .whitespace 5 6, .token ⟨.decimalNumber, 6, 7, false⟩,
      .token ⟨.identifier, 7, 8, true⟩,
      .whitespace 8 9, .token ⟨.decimalNumber, 9, 10, false⟩, .token ⟨.dot, 10, 11, true⟩,
      .token ⟨.identifier, 11, 13, true⟩, .token ⟨.endOfInput, 13, 13, true⟩] := by
  decide +kernel

/-- Two `_` in a row, a `_` before a point and a `_` right after a base
prefix's letter are refused at the number's first digit. -/
-- spec: lex.next.number.separator
theorem lex_misplaced_separators_refused :
    lex .newspeakNext "1__0" = .error ⟨.numberSeparator, 0⟩ ∧
      lex .newspeakNext "0x_FF" = .error ⟨.numberSeparator, 0⟩ ∧
      lex .newspeakNext "1_.5" = .error ⟨.numberSeparator, 0⟩ ∧
      lex .newspeakNext "a 16rF__F" = .error ⟨.numberSeparator, 2⟩ := by
  decide +kernel

/-- The refusals of `lexer_refusals.rs`: a `_` doubled in an exponent,
a `-` joined to an identifier before a refused number, and a sign before
a base prefix's letter and a `_`, each refused at the number's first
digit, after the identifier and the sign. -/
-- spec: lex.next.number.separator
theorem lex_misplaced_separators_after_a_name :
    lex .newspeakNext "a 1.5e1__0" = .error ⟨.numberSeparator, 2⟩ ∧
      lex .newspeakNext "a-1__0" = .error ⟨.numberSeparator, 2⟩ ∧
      lex .newspeakNext "a -0b_1" = .error ⟨.numberSeparator, 3⟩ := by
  decide +kernel

/-- A refused number's sign is not part of it: the refusal of `-1__0`
stands at its first digit, and `-16rF__F`, whose radix number no sign
may begin, is `-`, the number `16` and an identifier
(`r[lex.number.sign]`). -/
-- spec: lex.next.number.separator
-- spec: lex.number.sign
theorem lex_refused_number_after_its_sign :
    lex .newspeakNext "-1__0" = .error ⟨.numberSeparator, 1⟩ ∧
      lex .newspeakNext "-16rF__F" = .ok [.token ⟨.binarySelector, 0, 1, false⟩,
        .token ⟨.decimalNumber, 1, 3, true⟩, .token ⟨.identifier, 3, 8, true⟩,
        .token ⟨.endOfInput, 8, 8, true⟩] := by
  decide +kernel

/-- `0x`, `0o` and `0b` begin an integer of their base, a sign before
it as before any decimal number. -/
-- spec: lex.next.number.prefix
theorem lex_base_prefixes :
    lex .newspeakNext "0x1F 0o17 0b1010 -0x1F" = .ok [
      .token ⟨.decimalNumber, 0, 4, false⟩, .whitespace 4 5,
      .token ⟨.decimalNumber, 5, 9, false⟩, .whitespace 9 10,
      .token ⟨.decimalNumber, 10, 16, false⟩, .whitespace 16 17,
      .token ⟨.binarySelector, 17, 18, false⟩, .token ⟨.decimalNumber, 18, 22, true⟩,
      .token ⟨.endOfInput, 22, 22, true⟩] := by
  decide +kernel

/-- A prefix is taken only where a digit of its base follows its letter
and only after a lone `0`, and it takes an integer: `0x` and `0b2` are
`0` and an identifier, `00x1` the number `00` and an identifier, and
`0x1F.5 0o78 0x1e2` stop before the point, the `8` and the lowercase
`e`. -/
-- spec: lex.next.number.prefix
theorem lex_base_prefix_takes_an_integer :
    lex .newspeakNext "0x 0b2 00x1" = .ok [
      .token ⟨.decimalNumber, 0, 1, false⟩, .token ⟨.identifier, 1, 2, true⟩,
      .whitespace 2 3,
      .token ⟨.decimalNumber, 3, 4, false⟩, .token ⟨.identifier, 4, 6, true⟩,
      .whitespace 6 7,
      .token ⟨.decimalNumber, 7, 9, false⟩, .token ⟨.identifier, 9, 11, true⟩,
      .token ⟨.endOfInput, 11, 11, true⟩] ∧
    lex .newspeakNext "0x1F.5 0o78 0x1e2" = .ok [
      .token ⟨.decimalNumber, 0, 4, false⟩, .token ⟨.dot, 4, 5, true⟩,
      .token ⟨.decimalNumber, 5, 6, true⟩, .whitespace 6 7,
      .token ⟨.decimalNumber, 7, 10, false⟩, .token ⟨.decimalNumber, 10, 11, true⟩,
      .whitespace 11 12, .token ⟨.decimalNumber, 12, 15, false⟩,
      .token ⟨.identifier, 15, 17, true⟩, .token ⟨.endOfInput, 17, 17, true⟩] := by
  decide +kernel

/-- Newspeak3 reads neither: `1_000 0x1F` is a number and an identifier
twice, and the texts NewspeakNext refuses are no refusal of its. -/
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
-- spec: lex.next.dialect
theorem lex_numbers_read_by_each_dialect :
    lex .newspeak3 "1_000 0x1F" = .ok [
      .token ⟨.decimalNumber, 0, 1, false⟩, .token ⟨.identifier, 1, 5, true⟩,
      .whitespace 5 6,
      .token ⟨.decimalNumber, 6, 7, false⟩, .token ⟨.identifier, 7, 10, true⟩,
      .token ⟨.endOfInput, 10, 10, true⟩] ∧
    lex .newspeakNext "1_000 0x1F" = .ok [
      .token ⟨.decimalNumber, 0, 5, false⟩, .whitespace 5 6,
      .token ⟨.decimalNumber, 6, 10, false⟩, .token ⟨.endOfInput, 10, 10, true⟩] ∧
    (lex .newspeak3 "1__0 0x_FF 1_.5").toOption.isSome := by
  decide +kernel

/-! The examples of `crates/ns-syntax/tests/dialects.rs` for
`r[lex.next.binary-selector]`, computed by `lex` in the kernel. -/

/-- In NewspeakNext a run of special characters is one token, the bar
included: `|||`, `||=`, `|>`, `||>`, `|||>` and `>||` are one binary
selector each. -/
-- spec: lex.next.binary-selector
-- spec: lex.binary-selector
theorem lex_bar_runs_in_newspeakNext :
    lex .newspeakNext "||| ||= |> ||> |||> >||" = .ok [
      .token ⟨.binarySelector, 0, 3, false⟩, .whitespace 3 4,
      .token ⟨.binarySelector, 4, 7, false⟩, .whitespace 7 8,
      .token ⟨.binarySelector, 8, 10, false⟩, .whitespace 10 11,
      .token ⟨.binarySelector, 11, 14, false⟩, .whitespace 14 15,
      .token ⟨.binarySelector, 15, 19, false⟩, .whitespace 19 20,
      .token ⟨.binarySelector, 20, 23, false⟩, .token ⟨.endOfInput, 23, 23, true⟩] := by
  decide +kernel

/-- A run of exactly one bar is the punctuation `|`, of exactly two the
punctuation `||`; `| |` is two bars, `||` before a comment the token
`||`, and in `{:x |-1}` the bar ends before the `-` and the number, which
`ns-syntax` reads as one signed number (`projectToRust`). -/
-- spec: lex.next.binary-selector
-- spec: lex.punctuation
theorem lex_bars_alone_in_newspeakNext :
    lex .newspeakNext "| | || ||/// x" = .ok [
      .token ⟨.bar, 0, 1, false⟩, .whitespace 1 2, .token ⟨.bar, 2, 3, false⟩,
      .whitespace 3 4, .token ⟨.doubleBar, 4, 6, false⟩, .whitespace 6 7,
      .token ⟨.doubleBar, 7, 9, false⟩, .comment 9 14 false,
      .token ⟨.endOfInput, 14, 14, false⟩] ∧
    lex .newspeakNext "{:x |-1}" = .ok [
      .token ⟨.leftBrace, 0, 1, false⟩, .token ⟨.colon, 1, 2, true⟩,
      .token ⟨.identifier, 2, 3, true⟩, .whitespace 3 4, .token ⟨.bar, 4, 5, false⟩,
      .token ⟨.binarySelector, 5, 6, true⟩, .token ⟨.decimalNumber, 6, 7, true⟩,
      .token ⟨.rightBrace, 7, 8, true⟩,
      .token ⟨.endOfInput, 8, 8, true⟩] := by
  decide +kernel

/-- NewspeakNext has no mixin operator: `<:` is `<` and `:`, and `<:=`
is `<` and the refused `:=`. -/
-- spec: lex.next.binary-selector
-- spec: lex.assignment-refused
theorem lex_no_mixin_operator_in_newspeakNext :
    lex .newspeakNext "A <: B" = .ok [
      .token ⟨.identifier, 0, 1, false⟩, .whitespace 1 2,
      .token ⟨.lessThan, 2, 3, false⟩, .token ⟨.colon, 3, 4, true⟩, .whitespace 4 5,
      .token ⟨.identifier, 5, 6, false⟩, .token ⟨.endOfInput, 6, 6, true⟩] ∧
    lex .newspeakNext "<:=" = .error ⟨.assignment, 1⟩ := by
  decide +kernel

/-- Newspeak3 reads the bars and `<:` as before: `||` before a selector,
`|>` one selector and `<:` the mixin operator. -/
-- spec: lex.next.binary-selector
-- spec: lex.next.dialect
theorem lex_bars_read_by_newspeak3 :
    lex .newspeak3 "||| ||= |> | | ||" = .ok [
      .token ⟨.doubleBar, 0, 2, false⟩, .token ⟨.bar, 2, 3, true⟩, .whitespace 3 4,
      .token ⟨.doubleBar, 4, 6, false⟩, .token ⟨.equals, 6, 7, true⟩, .whitespace 7 8,
      .token ⟨.binarySelector, 8, 10, false⟩, .whitespace 10 11,
      .token ⟨.bar, 11, 12, false⟩, .whitespace 12 13, .token ⟨.bar, 13, 14, false⟩,
      .whitespace 14 15, .token ⟨.doubleBar, 15, 17, false⟩,
      .token ⟨.endOfInput, 17, 17, true⟩] ∧
    lex .newspeak3 "{:x |-1} A <: B >||" = .ok [
      .token ⟨.leftBrace, 0, 1, false⟩, .token ⟨.colon, 1, 2, true⟩,
      .token ⟨.identifier, 2, 3, true⟩, .whitespace 3 4, .token ⟨.bar, 4, 5, false⟩,
      .token ⟨.binarySelector, 5, 6, true⟩, .token ⟨.decimalNumber, 6, 7, true⟩,
      .token ⟨.rightBrace, 7, 8, true⟩,
      .whitespace 8 9, .token ⟨.identifier, 9, 10, false⟩, .whitespace 10 11,
      .token ⟨.mixinOperator, 11, 13, false⟩, .whitespace 13 14,
      .token ⟨.identifier, 14, 15, false⟩, .whitespace 15 16,
      .token ⟨.binarySelector, 16, 19, false⟩, .token ⟨.endOfInput, 19, 19, true⟩] := by
  decide +kernel

/-! ### NewspeakNext's strings

The examples of `crates/ns-syntax/tests/dialects.rs` and
`lexer_refusals.rs` for `r[lex.next.string]`, its escapes and
`r[lex.next.symbol.quoted]`, computed by `lex` in the kernel. -/

/-- Whether `lex` reads `source` in `dialect` as one token of `kind`. -/
abbrev ReadsAsOneToken (dialect : Dialect) (kind : TokenKind) (source : String) : Prop :=
  lex dialect source = .ok [.token ⟨kind, 0, source.utf8ByteSize, false⟩,
    .token ⟨.endOfInput, source.utf8ByteSize, source.utf8ByteSize, true⟩]

/-- NewspeakNext's strings, of either quote, hold their escapes and end
at their own quote; the other quote stands in them freely. -/
-- spec: lex.next.string
-- spec: lex.next.string.escape
theorem lex_strings_hold_their_escapes :
    ∀ entry ∈ [(TokenKind.singleQuotedString, "'\\n'"), (.doubleQuotedString, "\"\\t\""),
        (.singleQuotedString, "'\\0'"), (.singleQuotedString, "'\\\\'"),
        (.singleQuotedString, "'it\\'s'"), (.doubleQuotedString, "\"say \\\"hi\\\"\""),
        (.singleQuotedString, "'\\u{41}'"), (.singleQuotedString, "'\\u{1F600}'"),
        (.singleQuotedString, "'\\u{1f600}'"), (.singleQuotedString, "'\"'"),
        (.doubleQuotedString, "\"'\""), (.singleQuotedString, "'é𝔸'"),
        (.singleQuotedString, "''"), (.doubleQuotedString, "\"\"")],
      ReadsAsOneToken .newspeakNext entry.1 entry.2 := by
  decide +kernel

/-- A scalar value's escape takes every value up to `10FFFF` but the
surrogates, of one to six digits closed by `}`: the ends of the ranges
are taken, and past them the escape is refused at its `\`. -/
-- spec: lex.next.string.escape
-- spec: lex.next.string.escape.invalid
theorem lex_the_boundary_code_points :
    (∀ source ∈ ["'\\u{D7FF}'", "'\\u{E000}'", "'\\u{10FFFF}'", "'\\u{0}'"],
      ReadsAsOneToken .newspeakNext .singleQuotedString source) ∧
    ∀ source ∈ ["a '\\u{D800}'", "a '\\u{DFFF}'", "a '\\u{110000}'", "a '\\u{}'",
        "a '\\u{1234567}'", "a '\\u41'", "a '\\u{41'", "a '\\u{G}'"],
      lex .newspeakNext source = .error ⟨.nextStringEscapeInvalid, 3⟩ := by
  decide +kernel

/-- A `\` that begins none of the escapes is refused at the `\`, in a
string and in a quoted symbol, the `\(` of a quoted symbol among them,
which does not interpolate, and so is one the text ends after or a line
break follows, before the string's own refusal. -/
-- spec: lex.next.string.escape.invalid
theorem lex_an_unknown_escape_is_refused :
    lex .newspeakNext "a '\\q'" = .error ⟨.nextStringEscapeInvalid, 3⟩ ∧
      lex .newspeakNext "a '\\x41'" = .error ⟨.nextStringEscapeInvalid, 3⟩ ∧
      lex .newspeakNext "a #\"b\\(c)\"" = .error ⟨.nextStringEscapeInvalid, 5⟩ ∧
      lex .newspeakNext "a #'b\\q'" = .error ⟨.nextStringEscapeInvalid, 5⟩ ∧
      lex .newspeakNext "a '\\" = .error ⟨.nextStringEscapeInvalid, 3⟩ ∧
      lex .newspeakNext "a '\\\nb" = .error ⟨.nextStringEscapeInvalid, 3⟩ := by
  decide +kernel

/-- A line break ends an ordinary string with a refusal where it stands,
at the carriage return of a carriage return and a line feed. -/
-- spec: lex.next.string.one-line
theorem lex_a_line_break_ends_an_ordinary_string_with_a_refusal :
    lex .newspeakNext "a 'b\nc" = .error ⟨.nextStringOneLine, 4⟩ ∧
      lex .newspeakNext "a 'b\r\nc" = .error ⟨.nextStringOneLine, 4⟩ ∧
      lex .newspeakNext "a \"b\rc" = .error ⟨.nextStringOneLine, 4⟩ ∧
      lex .newspeakNext "a #\"b\n" = .error ⟨.nextStringOneLine, 5⟩ ∧
      lex .newspeakNext "a '\n" = .error ⟨.nextStringOneLine, 3⟩ := by
  decide +kernel

/-- A string the text ends in is refused at its opening quote, a quoted
symbol's at the quote after its `#`. -/
-- spec: lex.next.string
-- spec: lex.next.symbol.quoted
theorem lex_an_unterminated_string_is_refused_at_its_quote :
    lex .newspeakNext "a 'b" = .error ⟨.nextString, 2⟩ ∧
      lex .newspeakNext "a \"b" = .error ⟨.nextString, 2⟩ ∧
      lex .newspeakNext "a 'it\\'s" = .error ⟨.nextString, 2⟩ ∧
      lex .newspeakNext "a #'b" = .error ⟨.nextString, 3⟩ ∧
      lex .newspeakNext "a #\"" = .error ⟨.nextString, 3⟩ := by
  decide +kernel

/-- No quote is doubled in NewspeakNext: `'it''s'` is two strings, and
`""` the empty string where no third `"` follows; Newspeak3 reads them
as ever. -/
-- spec: lex.next.string
-- spec: lex.next.string.multi-line
-- spec: lex.string.single-quoted
-- spec: lex.string.one-character
theorem lex_a_doubled_quote_is_two_strings :
    lex .newspeakNext "'it''s'" = .ok [.token ⟨.singleQuotedString, 0, 4, false⟩,
      .token ⟨.singleQuotedString, 4, 7, true⟩, .token ⟨.endOfInput, 7, 7, true⟩] ∧
    lex .newspeakNext "\"a\"\"b\"" = .ok [.token ⟨.doubleQuotedString, 0, 3, false⟩,
      .token ⟨.doubleQuotedString, 3, 6, true⟩, .token ⟨.endOfInput, 6, 6, true⟩] ∧
    lex .newspeakNext "\"\"x '' \"\"" = .ok [.token ⟨.doubleQuotedString, 0, 2, false⟩,
      .token ⟨.identifier, 2, 3, true⟩, .whitespace 3 4,
      .token ⟨.singleQuotedString, 4, 6, false⟩, .whitespace 6 7,
      .token ⟨.doubleQuotedString, 7, 9, false⟩, .token ⟨.endOfInput, 9, 9, true⟩] ∧
    lex .newspeak3 "'it''s' \"\"\" \"a\"\"b\"" = .ok [
      .token ⟨.singleQuotedString, 0, 7, false⟩, .whitespace 7 8,
      .token ⟨.doubleQuotedString, 8, 11, false⟩, .whitespace 11 12,
      .token ⟨.doubleQuotedString, 12, 15, false⟩, .token ⟨.doubleQuotedString, 15, 18, true⟩,
      .token ⟨.endOfInput, 18, 18, true⟩] := by
  decide +kernel

/-- A quoted symbol is `#` and a one-line string of either quote, its
escapes applying; Newspeak3 has no `#"`. -/
-- spec: lex.next.symbol.quoted
-- spec: lex.symbol
theorem lex_a_quoted_symbol_takes_either_quote :
    (∀ source ∈ ["#'a b'", "#\"a b\"", "#'it\\'s'", "#\"\\u{41}\""],
      ReadsAsOneToken .newspeakNext .symbol source) ∧
    lex .newspeak3 "#\"a b\"" = .error ⟨.symbol, 0⟩ := by
  decide +kernel

/-- A multi-line string is one token from its opening `"""` to its
closing one, whatever line break each line ends in and whatever the
lines between hold. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.line-ending
theorem lex_a_multi_line_string_is_one_token :
    lex .newspeakNext "\"\"\"\n  a\n  \"\"\"" = .ok [.token ⟨.doubleQuotedString, 0, 13, false⟩,
      .token ⟨.endOfInput, 13, 13, true⟩] ∧
    lex .newspeakNext "\"\"\"\r\n  a\r\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 15, false⟩, .token ⟨.endOfInput, 15, 15, true⟩] ∧
    lex .newspeakNext "\"\"\"\r  a\r  \"\"\"" = .ok [.token ⟨.doubleQuotedString, 0, 13, false⟩,
      .token ⟨.endOfInput, 13, 13, true⟩] ∧
    lex .newspeakNext "\"\"\"\n\"\"\"" = .ok [.token ⟨.doubleQuotedString, 0, 7, false⟩,
      .token ⟨.endOfInput, 7, 7, true⟩] ∧
    lex .newspeakNext "\"\"\"\n  'a' \"b\" \"\"c\"\" \\\"\"\"\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 30, false⟩, .token ⟨.endOfInput, 30, 30, true⟩] ∧
    lex .newspeakNext "x: \"\"\"\n  a\n  \"\"\". y" = .ok [.token ⟨.keyword, 0, 2, false⟩,
      .whitespace 2 3, .token ⟨.doubleQuotedString, 3, 16, false⟩, .token ⟨.dot, 16, 17, true⟩,
      .whitespace 17 18, .token ⟨.identifier, 18, 19, false⟩,
      .token ⟨.endOfInput, 19, 19, true⟩] := by
  decide +kernel

/-- `"`, `""` and an escaped quote before two more stand in a
multi-line string freely; only three quotes together end it. -/
-- spec: lex.next.string.multi-line
theorem lex_quotes_stand_freely_inside :
    lex .newspeakNext "\"\"\"\n  say \"hi\", \"\" and \\\"\"\"\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 33, false⟩, .token ⟨.endOfInput, 33, 33, true⟩] := by
  decide +kernel

/-- The closing `"""` stands on a line of its own; three quotes after
other text on their line are refused where they stand. -/
-- spec: lex.next.string.multi-line
theorem lex_the_closing_quotes_stand_on_a_line_of_their_own :
    lex .newspeakNext "a \"\"\"\n  b\"\"\"" = .error ⟨.nextStringMultiLine, 9⟩ ∧
    lex .newspeakNext "a \"\"\"\n  b \"\"\" c" = .error ⟨.nextStringMultiLine, 10⟩ := by
  decide +kernel

/-- `#` before `"""` names no symbol, and `#""` before anything but `"`
is the empty symbol. -/
-- spec: lex.next.symbol.quoted
-- spec: lex.symbol
theorem lex_a_quoted_symbol_is_never_multi_line :
    lex .newspeakNext "a #\"\"\"\n  b\n  \"\"\"" = .error ⟨.symbol, 2⟩ ∧
    lex .newspeakNext "#\"\" x" = .ok [.token ⟨.symbol, 0, 3, false⟩, .whitespace 3 4,
      .token ⟨.identifier, 4, 5, false⟩, .token ⟨.endOfInput, 5, 5, true⟩] := by
  decide +kernel

/-- A line that does not begin with the closing line's indentation, and
is not blank, is refused at its start, the first such line alone; an
escape refused anywhere comes first, since the indentation is judged
once the closing line is read. -/
-- spec: lex.next.string.indentation
theorem lex_a_line_indented_less_is_refused :
    lex .newspeakNext "a \"\"\"\n    a\n  b\n    \"\"\"" = .error ⟨.nextStringIndentation, 12⟩ ∧
    lex .newspeakNext "a \"\"\"\n\tb\n  \"\"\"" = .error ⟨.nextStringIndentation, 6⟩ ∧
    lex .newspeakNext "\"\"\"\n  a\n b\nc\n  \"\"\"" = .error ⟨.nextStringIndentation, 8⟩ ∧
    lex .newspeakNext "\"\"\"\n b\n  \\q\n  \"\"\"" = .error ⟨.nextStringEscapeInvalid, 9⟩ := by
  decide +kernel

/-- A blank line, empty or of spaces and tabs, needs no indentation. -/
-- spec: lex.next.string.indentation
theorem lex_a_blank_line_needs_no_indentation :
    lex .newspeakNext "\"\"\"\n    a\n\n    b\n    \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 24, false⟩, .token ⟨.endOfInput, 24, 24, true⟩] ∧
    lex .newspeakNext "\"\"\"\n    a\n  \n    b\n    \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 26, false⟩, .token ⟨.endOfInput, 26, 26, true⟩] ∧
    lex .newspeakNext "\"\"\"\n    a\n\t \t\n    b\n    \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 27, false⟩, .token ⟨.endOfInput, 27, 27, true⟩] ∧
    lex .newspeakNext "\"\"\"\n\n    \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 12, false⟩, .token ⟨.endOfInput, 12, 12, true⟩] := by
  decide +kernel

/-- The opening `"""` needs a line break directly after it, or it is
refused where it stands; so is a `"""` the text ends in. -/
-- spec: lex.next.string.multi-line
theorem lex_the_opening_needs_a_line_break :
    lex .newspeakNext "\"\"\"abc\"\"\"" = .error ⟨.nextStringMultiLine, 0⟩ ∧
    lex .newspeakNext "a \"\"\" \n  \"\"\"" = .error ⟨.nextStringMultiLine, 2⟩ ∧
    lex .newspeakNext "a \"\"\"" = .error ⟨.nextStringMultiLine, 2⟩ := by
  decide +kernel

/-- A multi-line string the text ends in is refused at its opening, but
for an escape refused before the end. -/
-- spec: lex.next.string.multi-line
theorem lex_an_unterminated_multi_line_string_is_refused_at_its_opening :
    lex .newspeakNext "a \"\"\"\n  b" = .error ⟨.nextStringMultiLine, 2⟩ ∧
    lex .newspeakNext "a \"\"\"\n  b\n  \"\"" = .error ⟨.nextStringMultiLine, 2⟩ ∧
    lex .newspeakNext "a \"\"\"\r\n" = .error ⟨.nextStringMultiLine, 2⟩ ∧
    lex .newspeakNext "a \"\"\"\n \\q" = .error ⟨.nextStringEscapeInvalid, 7⟩ := by
  decide +kernel

/-- A `\` before a line break, directly or after spaces and tabs, joins
two lines of a multi-line string, and is refused in a one-line string. -/
-- spec: lex.next.string.continuation
-- spec: lex.next.string.escape.invalid
theorem lex_a_backslash_before_a_line_break_joins_only_in_a_multi_line_string :
    lex .newspeakNext "\"\"\"\n  a\\\n  b\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 18, false⟩, .token ⟨.endOfInput, 18, 18, true⟩] ∧
    lex .newspeakNext "\"\"\"\r\n  a\\\r\n  b\r\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 21, false⟩, .token ⟨.endOfInput, 21, 21, true⟩] ∧
    lex .newspeakNext "\"\"\"\r  a\\\r  b\r  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 18, false⟩, .token ⟨.endOfInput, 18, 18, true⟩] ∧
    lex .newspeakNext "\"\"\"\n  a\\ \n  b\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 19, false⟩, .token ⟨.endOfInput, 19, 19, true⟩] ∧
    lex .newspeakNext "\"\"\"\r\n  a\\ \t\r\n  b\r\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 23, false⟩, .token ⟨.endOfInput, 23, 23, true⟩] ∧
    lex .newspeakNext "a '\\\nb'" = .error ⟨.nextStringEscapeInvalid, 3⟩ ∧
    lex .newspeakNext "a '\\ \nb'" = .error ⟨.nextStringEscapeInvalid, 3⟩ := by
  decide +kernel

/-- A continuation that ends the last line, before the closing line, is
refused at its `\`; one before a blank line joins that line. -/
-- spec: lex.next.string.continuation
theorem lex_a_continuation_before_the_closing_line_is_refused :
    lex .newspeakNext "a \"\"\"\n  b\\\n  \"\"\"" = .error ⟨.nextStringContinuation, 9⟩ ∧
    lex .newspeakNext "a \"\"\"\n  b\\  \n  \"\"\"" = .error ⟨.nextStringContinuation, 9⟩ ∧
    lex .newspeakNext "\"\"\"\n  a\\\n\n  \"\"\"" = .ok [
      .token ⟨.doubleQuotedString, 0, 15, false⟩, .token ⟨.endOfInput, 15, 15, true⟩] := by
  decide +kernel

/-- A raw string keeps every `\`: none begins an escape, an
interpolation or a continuation, and it is one token from its `r` to its
closing quote. -/
-- spec: lex.next.string.raw
theorem lex_a_raw_string_keeps_its_backslashes :
    ∀ source ∈ ["r'C:\\temp'", "r\"\\d+\\.\\d+\"", "r'\\(x)'", "r'\\'", "r'say \"hi\"'", "r''",
      "r\"\""], ReadsAsOneToken .newspeakNext .doubleQuotedString source := by
  decide +kernel

/-- `#`s around a raw string's double quotes let it hold a `"` that
fewer `#` follow; more `#` than its opening has are read after it. -/
-- spec: lex.next.string.raw
theorem lex_hashes_let_a_raw_string_hold_its_quote :
    (∀ source ∈ ["r#\"say \"hi\"\"#", "r##\"a\"#b\"##", "r#\"\"#", "r#\"\\\"#"],
      ReadsAsOneToken .newspeakNext .doubleQuotedString source) ∧
    lex .newspeakNext "r#\"a\"##b" = .ok [.token ⟨.doubleQuotedString, 0, 6, false⟩,
      .token ⟨.symbol, 6, 8, true⟩, .token ⟨.endOfInput, 8, 8, true⟩] := by
  decide +kernel

/-- A multi-line raw string is one token up to its closing delimiter:
no escape and no continuation, a `"""` that its `#`s do not follow
standing in it. -/
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.line-ending
theorem lex_a_raw_multi_line_string_is_one_token :
    ∀ source ∈ ["r\"\"\"\n  C:\\temp\\\n    \\n \"quoted\"\n\n  \"\"\"",
      "r#\"\"\"\r\n  a \"\"\" b\r\n  \"\"\"#", "r\"\"\"\n\"\"\"", "r\"\"\"\n  a\\\n  \"\"\"",
      "r\"\"\"\n  \\q\n  \"\"\""], ReadsAsOneToken .newspeakNext .doubleQuotedString source := by
  decide +kernel

/-- An `r` is a raw string's prefix only where a token begins with it
and a quote, or `#`s and a `"`, follow it directly, and only in
NewspeakNext. -/
-- spec: lex.next.string.raw
-- spec: lex.identifier
theorem lex_r_alone_stays_an_identifier :
    ReadsAsOneToken .newspeakNext .identifier "r" ∧
    lex .newspeakNext "r foo" = .ok [.token ⟨.identifier, 0, 1, false⟩, .whitespace 1 2,
      .token ⟨.identifier, 2, 5, false⟩, .token ⟨.endOfInput, 5, 5, true⟩] ∧
    lex .newspeakNext "rx'a'" = .ok [.token ⟨.identifier, 0, 2, false⟩,
      .token ⟨.singleQuotedString, 2, 5, true⟩, .token ⟨.endOfInput, 5, 5, true⟩] ∧
    lex .newspeakNext "r#foo" = .ok [.token ⟨.identifier, 0, 1, false⟩,
      .token ⟨.symbol, 1, 5, true⟩, .token ⟨.endOfInput, 5, 5, true⟩] ∧
    lex .newspeakNext "r#'a'" = .ok [.token ⟨.identifier, 0, 1, false⟩,
      .token ⟨.symbol, 1, 5, true⟩, .token ⟨.endOfInput, 5, 5, true⟩] ∧
    lex .newspeakNext "#r'a'" = .ok [.token ⟨.symbol, 0, 2, false⟩,
      .token ⟨.singleQuotedString, 2, 5, true⟩, .token ⟨.endOfInput, 5, 5, true⟩] ∧
    lex .newspeakNext "16r'a'" = .ok [.token ⟨.decimalNumber, 0, 2, false⟩,
      .token ⟨.doubleQuotedString, 2, 6, true⟩, .token ⟨.endOfInput, 6, 6, true⟩] ∧
    lex .newspeak3 "r'a'" = .ok [.token ⟨.identifier, 0, 1, false⟩,
      .token ⟨.singleQuotedString, 1, 4, true⟩, .token ⟨.endOfInput, 4, 4, true⟩] := by
  decide +kernel

/-- A raw string the text ends in is refused at its `r`. -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
theorem lex_an_unterminated_raw_string_is_refused_at_its_opening :
    (∀ source ∈ ["a r'b", "a r\"b", "a r#\"b\"", "a r##\"b\"#", "a r'\\"],
      lex .newspeakNext source = .error ⟨.nextStringRaw, 2⟩) ∧
    lex .newspeakNext "a r\"\"\"\n  b" = .error ⟨.nextStringRawMultiLine, 2⟩ ∧
    lex .newspeakNext "a r#\"\"\"\n  b\n  \"\"\"" = .error ⟨.nextStringRawMultiLine, 2⟩ := by
  decide +kernel

/-- A line break before a one-line raw string's closing delimiter is
refused where it stands. -/
-- spec: lex.next.string.one-line
-- spec: lex.next.string.raw
theorem lex_a_line_break_ends_a_one_line_raw_string_with_a_refusal :
    lex .newspeakNext "a r'b\nc" = .error ⟨.nextStringOneLine, 5⟩ ∧
    lex .newspeakNext "a r#\"b\r\n\"#" = .error ⟨.nextStringOneLine, 6⟩ := by
  decide +kernel

/-- A multi-line raw string's opening needs a line break directly after
it, refused at the `r`, and its closing delimiter a line of its own,
refused where it stands. -/
-- spec: lex.next.string.raw.multi-line
theorem lex_a_raw_multi_line_string_opens_and_closes_on_lines_of_their_own :
    lex .newspeakNext "a r\"\"\"b\"\"\"" = .error ⟨.nextStringRawMultiLine, 2⟩ ∧
    lex .newspeakNext "a r#\"\"\"#x" = .error ⟨.nextStringRawMultiLine, 2⟩ ∧
    lex .newspeakNext "a r\"\"\"\n  b \"\"\" c" = .error ⟨.nextStringRawMultiLine, 11⟩ ∧
    lex .newspeakNext "a r#\"\"\"\n  b \"\"\"# c" = .error ⟨.nextStringRawMultiLine, 12⟩ := by
  decide +kernel

/-- A multi-line raw string's line that its closing line's indentation
does not begin, and that is not blank, is refused at its start. -/
-- spec: lex.next.string.indentation
-- spec: lex.next.string.raw.multi-line
theorem lex_a_raw_line_indented_less_is_refused :
    lex .newspeakNext "a r#\"\"\"\n    a\n  b\n    \"\"\"#" = .error ⟨.nextStringIndentation, 14⟩ ∧
    lex .newspeakNext "r\"\"\"\n    a\n  b\n    \"\"\"" = .error ⟨.nextStringIndentation, 11⟩ := by
  decide +kernel

/-- An interpolation is a string's head through its `\(`, the
expression's own tokens -- whitespace and comments among them -- and
the string's tail from the `)` that closes it through the
closing quote; an escape before or after it is the escape it is, `\\(`
an escaped `\` and a `(`, and Newspeak3 has none. -/
-- spec: lex.next.string.interpolation
theorem lex_an_interpolation_is_a_head_its_tokens_and_a_tail :
    lex .newspeakNext "\"x = \\(x)!\"" = .ok [.token ⟨.stringHead, 0, 7, false⟩,
      .token ⟨.identifier, 7, 8, true⟩, .token ⟨.stringTail, 8, 11, true⟩,
      .token ⟨.endOfInput, 11, 11, true⟩] ∧
    lex .newspeakNext "'\\( 1 + 2 )'" = .ok [.token ⟨.stringHead, 0, 3, false⟩, .whitespace 3 4,
      .token ⟨.decimalNumber, 4, 5, false⟩, .whitespace 5 6, .token ⟨.binarySelector, 6, 7, false⟩,
      .whitespace 7 8, .token ⟨.decimalNumber, 8, 9, false⟩, .whitespace 9 10,
      .token ⟨.stringTail, 10, 12, false⟩, .token ⟨.endOfInput, 12, 12, true⟩] ∧
    lex .newspeakNext "'a\\( x (* note *) )b'" = .ok [.token ⟨.stringHead, 0, 4, false⟩,
      .whitespace 4 5, .token ⟨.identifier, 5, 6, false⟩, .whitespace 6 7, .comment 7 17 false,
      .whitespace 17 18, .token ⟨.stringTail, 18, 21, false⟩,
      .token ⟨.endOfInput, 21, 21, true⟩] ∧
    lex .newspeakNext "'\\\\\\(x)\\n'" = .ok [.token ⟨.stringHead, 0, 5, false⟩,
      .token ⟨.identifier, 5, 6, true⟩, .token ⟨.stringTail, 6, 10, true⟩,
      .token ⟨.endOfInput, 10, 10, true⟩] ∧
    lex .newspeakNext "'\\\\(x)'" = .ok [.token ⟨.singleQuotedString, 0, 7, false⟩,
      .token ⟨.endOfInput, 7, 7, true⟩] ∧
    lex .newspeak3 "'\\(x)'" = .ok [.token ⟨.singleQuotedString, 0, 6, false⟩,
      .token ⟨.endOfInput, 6, 6, true⟩] := by
  decide +kernel

/-- A `(` inside an interpolation is counted, so that only the `)` that
matches none of them closes it; a comment's parentheses are none. -/
-- spec: lex.next.string.interpolation
theorem lex_parentheses_inside_an_interpolation_are_counted :
    lex .newspeakNext "\"\\((a + b) * c)\"" = .ok [.token ⟨.stringHead, 0, 3, false⟩,
      .token ⟨.leftParenthesis, 3, 4, true⟩, .token ⟨.identifier, 4, 5, true⟩, .whitespace 5 6,
      .token ⟨.binarySelector, 6, 7, false⟩, .whitespace 7 8, .token ⟨.identifier, 8, 9, false⟩,
      .token ⟨.rightParenthesis, 9, 10, true⟩, .whitespace 10 11,
      .token ⟨.binarySelector, 11, 12, false⟩, .whitespace 12 13,
      .token ⟨.identifier, 13, 14, false⟩, .token ⟨.stringTail, 14, 16, true⟩,
      .token ⟨.endOfInput, 16, 16, true⟩] ∧
    lex .newspeakNext "'\\(x (* ( *))'" = .ok [.token ⟨.stringHead, 0, 3, false⟩,
      .token ⟨.identifier, 3, 4, true⟩, .whitespace 4 5, .comment 5 12 false,
      .token ⟨.stringTail, 12, 14, false⟩, .token ⟨.endOfInput, 14, 14, true⟩] := by
  decide +kernel

/-- A string inside an interpolation interpolates in its turn, a
one-line string inside a one-line or a multi-line string's: each `)`
closes the innermost interpolation open. -/
-- spec: lex.next.string.interpolation
theorem lex_interpolations_nest :
    lex .newspeakNext "\"a\\(\"b\\(c)d\")e\"" = .ok [.token ⟨.stringHead, 0, 4, false⟩,
      .token ⟨.stringHead, 4, 8, true⟩, .token ⟨.identifier, 8, 9, true⟩,
      .token ⟨.stringTail, 9, 12, true⟩, .token ⟨.stringTail, 12, 15, true⟩,
      .token ⟨.endOfInput, 15, 15, true⟩] ∧
    lex .newspeakNext "\"\"\"\n  a\\('b\\(c)d')\n  \"\"\"" = .ok [
      .token ⟨.stringHead, 0, 9, false⟩, .token ⟨.stringHead, 9, 13, true⟩,
      .token ⟨.identifier, 13, 14, true⟩, .token ⟨.stringTail, 14, 17, true⟩,
      .token ⟨.stringTail, 17, 24, true⟩, .token ⟨.endOfInput, 24, 24, true⟩] := by
  decide +kernel

/-- A one-line string stands on one line, its interpolations included:
inside one, a line break is refused where it stands, in whitespace, in
a block comment, after a line comment, which always ends in one or the
text's end, and in a multi-line string, raw or not, whose opening needs
one; inside a multi-line string's own interpolation a one-line string's
interpolation holds none either. -/
-- spec: lex.next.string.one-line
-- spec: lex.next.string.interpolation
theorem lex_a_one_line_strings_interpolation_stands_on_its_line :
    lex .newspeakNext "'a\\(\n x)b'" = .error ⟨.nextStringOneLine, 4⟩ ∧
    lex .newspeakNext "'a\\(x\r\n)b'" = .error ⟨.nextStringOneLine, 5⟩ ∧
    lex .newspeakNext "'a\\(x /// c\n)b'" = .error ⟨.nextStringOneLine, 11⟩ ∧
    lex .newspeakNext "'a\\(x (* \n *))b'" = .error ⟨.nextStringOneLine, 9⟩ ∧
    lex .newspeakNext "'a\\(\"\"\"\n  b\n  \"\"\")'" = .error ⟨.nextStringOneLine, 7⟩ ∧
    lex .newspeakNext "'a\\(r\"\"\"\n  b\n  \"\"\")'" = .error ⟨.nextStringOneLine, 8⟩ ∧
    lex .newspeakNext "\"\"\"\n  \\('\\(\nx)')\n  \"\"\"" = .error ⟨.nextStringOneLine, 11⟩ := by
  decide +kernel

/-- The text between two interpolations is the string's middle. -/
-- spec: lex.next.string.interpolation
theorem lex_two_interpolations_have_a_middle :
    lex .newspeakNext "'\\(a) and \\(b)'" = .ok [.token ⟨.stringHead, 0, 3, false⟩,
      .token ⟨.identifier, 3, 4, true⟩, .token ⟨.stringMiddle, 4, 12, true⟩,
      .token ⟨.identifier, 12, 13, true⟩, .token ⟨.stringTail, 13, 15, true⟩,
      .token ⟨.endOfInput, 15, 15, true⟩] ∧
    lex .newspeakNext "'\\(a)\\(b)'" = .ok [.token ⟨.stringHead, 0, 3, false⟩,
      .token ⟨.identifier, 3, 4, true⟩, .token ⟨.stringMiddle, 4, 7, true⟩,
      .token ⟨.identifier, 7, 8, true⟩, .token ⟨.stringTail, 8, 10, true⟩,
      .token ⟨.endOfInput, 10, 10, true⟩] := by
  decide +kernel

/-- A multi-line string interpolates: its text takes the indentation
rule, a line that begins inside an interpolation is not judged, a line
of the text indented less is refused where it begins once the closing
line is read, and the closing `"""` stands on a line of its own. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.indentation
theorem lex_a_multi_line_string_interpolates :
    lex .newspeakNext "\"\"\"\n  a \\(x) b\n  c \\(\ny) d\n  \"\"\"" = .ok [
      .token ⟨.stringHead, 0, 10, false⟩, .token ⟨.identifier, 10, 11, true⟩,
      .token ⟨.stringMiddle, 11, 21, true⟩, .whitespace 21 22,
      .token ⟨.identifier, 22, 23, false⟩, .token ⟨.stringTail, 23, 32, true⟩,
      .token ⟨.endOfInput, 32, 32, true⟩] ∧
    lex .newspeakNext "\"\"\"\n  a \\(x)\n b\n  \"\"\"" = .error ⟨.nextStringIndentation, 13⟩ ∧
    lex .newspeakNext "\"\"\"\n  \\(x)\"\"\"" = .error ⟨.nextStringMultiLine, 10⟩ := by
  decide +kernel

/-- A raw string and a quoted symbol do not interpolate: in a raw string
`\(` is its text, in a quoted symbol an escape no rule takes. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.raw
-- spec: lex.next.symbol.quoted
theorem lex_raw_strings_and_symbols_do_not_interpolate :
    (∀ source ∈ ["r'\\(x)'", "r#\"\\(x)\"#", "r\"\"\"\n  \\(x)\n  \"\"\""],
      ReadsAsOneToken .newspeakNext .doubleQuotedString source) ∧
    lex .newspeakNext "#'a\\(b)'" = .error ⟨.nextStringEscapeInvalid, 3⟩ ∧
    lex .newspeakNext "#\"\\(b)\"" = .error ⟨.nextStringEscapeInvalid, 2⟩ := by
  decide +kernel

/-- An interpolation the text ends in is refused once, at the head of
the innermost string still open; a string's text the text ends in after an
interpolation is refused at its opening quote, as an unterminated
string is, and a line break ends a one-line string's text as before. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.one-line
theorem lex_an_unterminated_interpolation_is_refused_at_its_head :
    lex .newspeakNext "a '\\(b" = .error ⟨.nextStringInterpolation, 2⟩ ∧
    lex .newspeakNext "a '\\(b (c)" = .error ⟨.nextStringInterpolation, 2⟩ ∧
    lex .newspeakNext "'\\(\"\\(x" = .error ⟨.nextStringInterpolation, 3⟩ ∧
    lex .newspeakNext "a '\\(b)c" = .error ⟨.nextString, 2⟩ ∧
    lex .newspeakNext "\"\"\"\n\\(b)c" = .error ⟨.nextStringMultiLine, 0⟩ ∧
    lex .newspeakNext "'\\(b)\nc'" = .error ⟨.nextStringOneLine, 5⟩ := by
  decide +kernel

/-- A text longer than a source may be is refused at its start. -/
-- spec: lex.source
theorem lex_source_too_long {text : String} (long : maximumSourceBytes < text.utf8ByteSize) :
    lex dialect text = .error ⟨.source, 0⟩ :=
  lex_complete (Segments.tooLong long)

/-- NewspeakNext refuses a `^` where it stands, after the tokens before
it, and reads one inside a string; Newspeak3 reads it as the `^`. -/
-- spec: lex.next.caret-refused
-- spec: lex.punctuation
theorem lex_caret_refused_in_newspeakNext :
    lex .newspeakNext "x ^1" = .error ⟨.nextCaretRefused, 2⟩ ∧
    lex .newspeakNext "'^'" = .ok [
      .token ⟨.singleQuotedString, 0, 3, false⟩,
      .token ⟨.endOfInput, 3, 3, true⟩] ∧
    lex .newspeak3 "^" = .ok [
      .token ⟨.caret, 0, 1, false⟩, .token ⟨.endOfInput, 1, 1, true⟩] := by
  decide +kernel

end FormalModel.Lexical

