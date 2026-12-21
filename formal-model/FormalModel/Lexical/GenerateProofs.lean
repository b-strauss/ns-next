import FormalModel.Lexical.GenerateOwnSteps
import FormalModel.Lexical.LexerProofs

/-!
# Generated sequences read as themselves

A sequence of atoms the generator yields prints as a text that `lex`
reads back into exactly the sequence's pieces (`lex_print_arranged`), so
that a failed comparison of a generated text is never the generator's
fault.

Each atom of the catalogue reads as itself before whatever its boundary
allows (`GenerateSteps.lean`, `GenerateOwnSteps.lean`). A sequence whose
every two neighbours may touch (`chainJoinable`) then reads as itself by
induction (`lex_print`),
and `arrange` makes every sequence of the catalogue's atoms such a
sequence (`arrange_joinable`).
-/

namespace FormalModel.Lexical

variable {dialect : Dialect}

/-! ## A sequence -/

theorem spellingOf_cons (atom : Atom) (rest : List Atom) :
    spellingOf (atom :: rest) = atom.spelling ++ spellingOf rest := by
  simp [spellingOf]

/-- The `-` before a radix number is the only piece that makes the
number's start one after a sign, and `joinable` refuses it there. -/
theorem no_sign_after_joinable {atom next : Atom} (joined : joinable atom next = true)
    (radix : next.isRadix = true) {first : Char} (begins : atom.spelling.head? = some first)
    (position : Nat) (joinedBefore : Bool) (rest : List Char) :
    signBefore (some (atom.pieceAt position joinedBefore)) (some first) rest
      (position + bytesOf atom.spelling) = false := by
  have notSigns : signs atom next = false := by
    unfold joinable at joined
    split at joined
    · simp only [Bool.and_eq_true, Bool.not_eq_true'] at joined
      exact joined.2
    · cases joined
  unfold signs at notSigns
  rw [radix] at notSigns
  unfold Atom.pieceAt
  split
  · rename_i kind isToken
    rw [isToken, begins] at notSigns
    unfold signBefore
    cases kind <;> simp_all
  · rfl
  · rfl

/-- A sequence of catalogued atoms whose every two neighbours may touch
reads, from any position after any piece, as its pieces -- the first
one's start no number after a sign where it is a radix number. -/
theorem lexFrom_spellingOf (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ catalogueOf dialect)
    (chain : chainJoinable atoms = true) (previous : Option Piece) (previousFirst : Option Char)
    (position : Nat) (read : List Piece)
    (noSign : ∀ atom ∈ atoms.head?, atom.isRadix = true →
      signBefore previous previousFirst (spellingOf atoms) position = false) :
    lexFrom dialect [] previous previousFirst (spellingOf atoms) position read =
      .ok (read.reverse ++ readingFrom previous position atoms) := by
  induction atoms generalizing previous previousFirst position read with
  | nil =>
    simp [spellingOf, lexFrom, readingFrom]
  | cons atom rest inductionHypothesis =>
    have member : atom ∈ catalogueOf dialect := catalogued atom List.mem_cons_self
    obtain ⟨first, others, spelled, _⟩ := catalogue_spellings_begin atom member
    have atomSign : atom.isRadix = true →
        signBefore previous previousFirst (atom.spelling ++ spellingOf rest) position = false := by
      intro radix
      rw [← spellingOf_cons]
      exact noSign atom rfl radix
    have itself : ReadsAsItself dialect atom (spellingOf rest) := by
      cases rest with
      | nil =>
        exact catalogueOf_reads_as_itself.1 atom member
      | cons next more =>
        obtain ⟨nextFirst, nextOthers, nextSpelled, nextMember⟩ :=
          catalogue_spellings_begin next (catalogued next (by simp))
        have joined : joinable atom next = true := by
          simp only [chainJoinable, Bool.and_eq_true] at chain
          exact chain.1
        have allowed : atom.boundary.allows nextFirst = true := by
          unfold joinable at joined
          rw [nextSpelled] at joined
          simp only [Bool.and_eq_true] at joined
          exact joined.1
        have restSpelled : spellingOf (next :: more) = nextFirst :: (nextOthers ++ spellingOf more) := by
          rw [spellingOf_cons, nextSpelled, List.cons_append]
        rw [restSpelled]
        exact catalogueOf_reads_as_itself.2 atom member nextFirst nextMember allowed _
    have reads := itself.reads previous previousFirst position atomSign
    have noHead := itself.noHead position
    have text : atom.spelling ++ spellingOf rest = first :: (others ++ spellingOf rest) := by
      rw [spelled, List.cons_append]
    rw [spellingOf_cons, text]
    rw [text] at reads noHead
    rw [lexFrom]
    simp only [closingSegment]
    rw [noHead]
    simp only
    rw [reads]
    simp only [brokenLine_nil, countOpen_nil]
    have restChain : chainJoinable rest = true := by
      cases rest with
      | nil => rfl
      | cons next more =>
        simp only [chainJoinable, Bool.and_eq_true] at chain
        exact chain.2
    have restSign : ∀ next ∈ rest.head?, next.isRadix = true →
        signBefore (some (atom.pieceAt position (joins previous))) (some first) (spellingOf rest)
          (position + bytesOf atom.spelling) = false := by
      intro next nextHead radix
      cases rest with
      | nil => cases nextHead
      | cons head more =>
        simp only [List.head?_cons, Option.mem_def, Option.some.injEq] at nextHead
        subst nextHead
        have joined : joinable atom head = true := by
          simp only [chainJoinable, Bool.and_eq_true] at chain
          exact chain.1
        exact no_sign_after_joinable joined radix (by rw [spelled]; rfl) position _ _
    rw [inductionHypothesis (fun next inRest => catalogued next (List.mem_cons_of_mem _ inRest))
      restChain _ _ _ _ restSign]
    simp [readingFrom]

/-- A sequence of atoms of a dialect's catalogue whose every two
neighbours may touch, printed, reads as its pieces in that dialect:
`lex dialect (print atoms) = .ok (reading atoms)`. -/
theorem lex_print (dialect : Dialect) (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ catalogueOf dialect)
    (chain : chainJoinable atoms = true)
    (short : (print atoms).utf8ByteSize ≤ maximumSourceBytes) :
    lex dialect (print atoms) = .ok (reading atoms) := by
  unfold lex
  split
  · rename_i long
    omega
  simp only [print, String.toList_ofList]
  simpa [reading] using lexFrom_spellingOf atoms catalogued chain none none 0 []
    (fun _ _ _ => rfl)

/-! ## The arrangement -/

/-- The separators are atoms of every dialect's catalogue. -/
theorem separators_catalogued :
    ∀ separator ∈ separators, ∀ atom ∈ separator, atom ∈ catalogueOf dialect := by
  have inCatalogue : ∀ separator ∈ separators, ∀ atom ∈ separator, atom ∈ catalogue := by
    decide +kernel
  exact fun separator member atom inside =>
    catalogue_subset_catalogueOf dialect atom (inCatalogue separator member atom inside)

/-- What goes between two atoms is nothing or one of the separators. -/
theorem separatorBetween_catalogued (atom next : Atom) :
    ∀ separating ∈ separatorBetween atom next, separating ∈ catalogueOf dialect := by
  intro separating member
  unfold separatorBetween at member
  split at member
  · cases member
  · cases found : separators.find? (fun separator => chainJoinable (atom :: separator ++ [next]))
    · rw [found] at member
      cases member
    · rename_i separator
      rw [found] at member
      exact separators_catalogued separator (List.mem_of_find?_eq_some found) separating member

-- Each group's evaluation is checked on its own, which costs the kernel
-- more steps than one evaluation of every pair but holds far less: the
-- theorem needs between 200,000 and 300,000 heartbeats (measured on
-- 2026-12-21), the default being 200,000, so the limit stands at about
-- twice that.
set_option maxHeartbeats 500000 in
/-- Between any two atoms of a dialect's catalogue, what
`separatorBetween` puts lets each atom touch its neighbour. -/
theorem separatorBetween_joins :
    ∀ atom ∈ catalogueOf dialect, ∀ next ∈ catalogueOf dialect,
      chainJoinable (atom :: separatorBetween atom next ++ [next]) = true := by
  -- the pairs checked as Booleans the kernel evaluates, never as a
  -- decision procedure over both memberships, whose instances it would
  -- unfold pair by pair, and one group of first atoms at a time, each
  -- an evaluation of its own, so that no evaluation holds every pair
  have checked : (catalogueOf dialect).all (fun atom => (catalogueOf dialect).all fun next =>
      chainJoinable (atom :: separatorBetween atom next ++ [next])) = true := by
    cases dialect
    · show (wordAtoms ++ keywordAtoms ++ selectorAtoms ++ punctuationAtoms ++ numberAtoms ++
        stringAtoms ++ whitespaceAtoms ++ commentAtoms ++ newspeak3Atoms).all _ = true
      simp only [List.all_append, Bool.and_eq_true]
      and_intros <;> decide +kernel
    · show (wordAtoms ++ keywordAtoms ++ selectorAtoms ++ punctuationAtoms ++ numberAtoms ++
        stringAtoms ++ whitespaceAtoms ++ commentAtoms ++ nextNumberAtoms ++ nextBarAtoms ++
        nextStringAtoms ++ nextMultiLineAtoms ++ nextRawAtoms).all _ = true
      simp only [List.all_append, Bool.and_eq_true]
      and_intros <;> decide +kernel
  intro atom member next nextMember
  exact List.all_eq_true.mp (List.all_eq_true.mp checked atom member) next nextMember

theorem chainJoinable_split (atom next : Atom) (separator rest : List Atom) :
    chainJoinable (atom :: separator ++ next :: rest) =
      (chainJoinable (atom :: separator ++ [next]) && chainJoinable (next :: rest)) := by
  induction separator generalizing atom with
  | nil => simp [chainJoinable]
  | cons separating more inductionHypothesis =>
    simp only [List.cons_append, chainJoinable] at inductionHypothesis ⊢
    rw [inductionHypothesis, Bool.and_assoc]

theorem arrange_head (atom : Atom) (rest : List Atom) :
    ∃ tail, arrange (atom :: rest) = atom :: tail := by
  cases rest with
  | nil => exact ⟨[], rfl⟩
  | cons next more => exact ⟨_, rfl⟩

/-- An arranged sequence of catalogued atoms holds catalogued atoms only. -/
theorem arrange_catalogued (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ catalogueOf dialect) :
    ∀ atom ∈ arrange atoms, atom ∈ catalogueOf dialect := by
  induction atoms with
  | nil => simp [arrange]
  | cons atom rest inductionHypothesis =>
    cases rest with
    | nil => simpa [arrange] using catalogued
    | cons next more =>
      intro arranged member
      have unfolded : arrange (atom :: next :: more) =
          atom :: (separatorBetween atom next ++ arrange (next :: more)) := rfl
      rw [unfolded, List.mem_cons, List.mem_append] at member
      rcases member with same | separating | later
      · exact same ▸ catalogued atom List.mem_cons_self
      · exact separatorBetween_catalogued atom next arranged separating
      · exact inductionHypothesis (fun inner inRest => catalogued inner (List.mem_cons_of_mem _ inRest))
          arranged later

/-- In an arranged sequence of catalogued atoms every two neighbours may
touch. -/
theorem arrange_joinable (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ catalogueOf dialect) :
    chainJoinable (arrange atoms) = true := by
  induction atoms with
  | nil => rfl
  | cons atom rest inductionHypothesis =>
    cases rest with
    | nil => rfl
    | cons next more =>
      have restJoinable := inductionHypothesis
        (fun inner inRest => catalogued inner (List.mem_cons_of_mem _ inRest))
      obtain ⟨tail, headed⟩ := arrange_head next more
      simp only [arrange]
      rw [headed] at restJoinable ⊢
      rw [chainJoinable_split, restJoinable,
        separatorBetween_joins atom (catalogued atom List.mem_cons_self) next
          (catalogued next (by simp))]
      rfl

/-- The generator's correctness: every sequence it yields -- catalogued
atoms of its dialect's catalogue, arranged (`randomSequence`) -- prints
as a text `lex` reads back in that dialect into exactly its pieces, so
that a failed comparison of a generated text is never the generator's
fault. -/
theorem lex_print_arranged (dialect : Dialect) (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ catalogueOf dialect)
    (short : (print (arrange atoms)).utf8ByteSize ≤ maximumSourceBytes) :
    lex dialect (print (arrange atoms)) = .ok (reading (arrange atoms)) :=
  lex_print dialect _ (arrange_catalogued atoms catalogued)
      (arrange_joinable atoms catalogued) short

end FormalModel.Lexical
