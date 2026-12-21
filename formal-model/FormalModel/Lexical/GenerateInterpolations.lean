import FormalModel.Lexical.GenerateProofs

/-!
# Generated interpolated strings read as themselves

A NewspeakNext sequence of the catalogue's atoms and of interpolated
strings' parts (`interpolationAtoms`), every two neighbours of which may
touch and whose interpolations close in order (`interpolationsClose`),
prints as a text `lex` reads back as exactly its pieces
(`lex_print_interpolated`), as `lex_print` says of the catalogue's atoms
alone. The reading carries the interpolations open as a stack
(`lexFrom`'s `stack`), which the proof follows with the generator's own
(`interpolationStep`): inside an interpolation a catalogue atom is read
as it is outside -- no `)` of its own closes the interpolation, a `(`
and a `)` are counted, and none holds a line break --, a head opens an
interpolation, and a middle or a tail, its `)` reached where the
expression holds no `(` open, reads the string's text to its `\(` or to
its quote whatever follows.
-/

namespace FormalModel.Lexical

/-! ## The open interpolations -/

/-- The lexer's open interpolations, as the generator counts them: each
one a one-line string's of the generator's quote, with as many `(` open. -/
def Represents : List OpenInterpolation → OpenStrings → Prop
  | [], [] => True
  | (frame, _) :: stack, (quote, count) :: strings =>
    frame.form = .quoted quote ∧ quote ∈ interpolationQuotes ∧ frame.parentheses = count ∧
      Represents stack strings
  | _, _ => False

/-! ## The scanners over a plain text -/

theorem isPlainText_cons {character : Char} {text : List Char}
    (plain : isPlainText (character :: text) = true) :
    character ≠ '\\' ∧ character ∉ interpolationQuotes ∧ isLineBreak character = false ∧
      isPlainText text = true := by
  simp only [isPlainText, List.all_cons, Bool.and_eq_true, bne_iff_ne, ne_eq,
    Bool.not_eq_true'] at plain
  refine ⟨plain.1.1.1, ?_, plain.1.2, ?_⟩
  · simpa using plain.1.1.2
  · simpa [isPlainText] using plain.2

/-- A one-line string's text up to a `\(` is read to it. -/
theorem nextStringHeadEnd_plain {quote : Char} (quoted : quote ∈ interpolationQuotes)
    (text : List Char) (plain : isPlainText text = true) (rest : List Char) (position : Nat) :
    nextStringHeadEnd quote (text ++ '\\' :: '(' :: rest) position =
      some (position + bytesOf text + 2, rest) := by
  induction text generalizing position with
  | nil =>
    rw [nextStringHeadEnd_unfold]
    simp [bytesOf]
  | cons character others inductionHypothesis =>
    obtain ⟨notEscape, notQuote, notBreak, plainOthers⟩ := isPlainText_cons plain
    have different : character ≠ quote := fun same => notQuote (same ▸ quoted)
    rw [List.cons_append, nextStringHeadEnd_unfold]
    simp only [beq_iff_eq, notEscape, ite_false, notBreak, Bool.or_false, different]
    rw [inductionHypothesis plainOthers]
    simp only [bytesOf, Option.some.injEq, Prod.mk.injEq, and_true]
    omega

/-- A one-line string's text up to its quote holds no `\(`. -/
theorem nextStringHeadEnd_closed {quote : Char} (quoted : quote ∈ interpolationQuotes)
    (text : List Char) (plain : isPlainText text = true) (rest : List Char) (position : Nat) :
    nextStringHeadEnd quote (text ++ quote :: rest) position = none := by
  induction text generalizing position with
  | nil =>
    rw [nextStringHeadEnd_unfold]
    have notEscape : quote ≠ '\\' := by
      simp only [interpolationQuotes, List.mem_cons, List.not_mem_nil, or_false] at quoted
      rcases quoted with same | same <;> subst same <;> decide
    simp [notEscape]
  | cons character others inductionHypothesis =>
    obtain ⟨notEscape, notQuote, notBreak, plainOthers⟩ := isPlainText_cons plain
    have different : character ≠ quote := fun same => notQuote (same ▸ quoted)
    rw [List.cons_append, nextStringHeadEnd_unfold]
    simp only [beq_iff_eq, notEscape, ite_false, notBreak, Bool.or_false, different]
    rw [inductionHypothesis plainOthers]

/-- A one-line string's text is read to its quote. -/
theorem nextStringRestEnd_closed {quote : Char} (quoted : quote ∈ interpolationQuotes)
    (opening : Nat) (text : List Char) (plain : isPlainText text = true) (rest : List Char)
    (position : Nat) :
    nextStringRestEnd quote opening (text ++ quote :: rest) position =
      .ok (position + bytesOf text + quote.utf8Size, rest) := by
  induction text generalizing position with
  | nil =>
    rw [nextStringRestEnd_unfold]
    simp [bytesOf]
  | cons character others inductionHypothesis =>
    obtain ⟨notEscape, notQuote, notBreak, plainOthers⟩ := isPlainText_cons plain
    have different : character ≠ quote := fun same => notQuote (same ▸ quoted)
    rw [List.cons_append, nextStringRestEnd_unfold]
    simp only [beq_iff_eq, different, ite_false, notBreak, notEscape, Bool.false_eq_true]
    rw [inductionHypothesis plainOthers]
    simp only [bytesOf]
    congr 2
    omega

/-- Characters without a line break hold none before their end. -/
theorem lineBreakIn_unbroken (spelling : List Char) (unbroken : spelling.any isLineBreak = false)
    (rest : List Char) (position : Nat) :
    lineBreakIn (spelling ++ rest) position (position + bytesOf spelling) = none := by
  induction spelling generalizing position with
  | nil =>
    cases rest with
    | nil => rfl
    | cons first others => simp [lineBreakIn, bytesOf]
  | cons character others inductionHypothesis =>
    simp only [List.any_cons, Bool.or_eq_false_iff] at unbroken
    have positive := Char.utf8Size_pos character
    have notBreak : (character == '\n' || character == '\r') = false := unbroken.1
    have notBefore : ¬ position + (character.utf8Size + bytesOf others) ≤ position := by omega
    simp only [List.cons_append, lineBreakIn, bytesOf, notBefore, ite_false, notBreak,
      Bool.false_eq_true]
    have shifted := inductionHypothesis unbroken.2 (position + character.utf8Size)
    rw [show position + (character.utf8Size + bytesOf others) =
      position + character.utf8Size + bytesOf others by omega]
    exact shifted


/-! ## Each part of an interpolated string -/

@[simp] theorem utf8Size_rightParenthesis : ')'.utf8Size = 1 := rfl
@[simp] theorem utf8Size_leftParenthesis : '('.utf8Size = 1 := rfl
@[simp] theorem utf8Size_backslash : '\\'.utf8Size = 1 := rfl
@[simp] theorem utf8Size_singleQuote : '\''.utf8Size = 1 := rfl
@[simp] theorem utf8Size_doubleQuote : '"'.utf8Size = 1 := rfl

theorem interpolationQuotes_cases {quote : Char} (quoted : quote ∈ interpolationQuotes) :
    quote = '\'' ∨ quote = '"' := by
  simpa [interpolationQuotes] using quoted

/-- A head is read as the interpolation it opens, of its quote, to its
`\(`, whatever follows. -/
theorem headAt_head {quote : Char} {text : List Char}
    (wellFormed : (InterpolationShape.head quote text).isWellFormed = true)
    (rest : List Char) (position : Nat) :
    headAt .newspeakNext ((InterpolationShape.head quote text).atom.spelling ++ rest) position =
      some ((⟨.quoted quote, position, 0, []⟩, []),
        (position + bytesOf (InterpolationShape.head quote text).atom.spelling, rest)) := by
  simp only [InterpolationShape.isWellFormed, Bool.and_eq_true, List.contains_iff_mem] at wellFormed
  obtain ⟨quoted, plain⟩ := wellFormed
  have scanned := nextStringHeadEnd_plain quoted text plain rest (position + 1)
  simp only [InterpolationShape.atom, headAt, List.cons_append, List.append_assoc,
    List.cons_append, List.nil_append]
  have bytes : position + bytesOf (quote :: (text ++ ['\\', '('])) =
      position + 1 + bytesOf text + 2 := by
    rcases interpolationQuotes_cases quoted with same | same <;> subst same <;>
      simp [bytesOf, bytesOf_append] <;> omega
  rw [bytes]
  rcases interpolationQuotes_cases quoted with same | same <;> subst same
  · simp [interpolationHeadEnd, scanned]
  · have notTriple : tripleQuote.isPrefixOf ('"' :: (text ++ '\\' :: '(' :: rest)) = false := by
      cases text with
      | nil => rfl
      | cons first others =>
        have notQuote := (isPlainText_cons plain).2.1
        have different : first ≠ '"' := fun same => notQuote (by simp [same, interpolationQuotes])
        simp [tripleQuote, List.isPrefixOf, Ne.symm different]
    simp [interpolationHeadEnd, notTriple, scanned]

/-- A middle, its `)` reached where the innermost interpolation's
expression holds no `(` open, is read to its `\(`, the interpolation
left open. -/
theorem closingSegment_middle {frame : Interpolation} {quote : Char}
    (form : frame.form = .quoted quote) (quoted : quote ∈ interpolationQuotes)
    (closed : frame.parentheses = 0) (entries : List (Nat × List Char))
    (outer : List OpenInterpolation) {text : List Char}
    (wellFormed : (InterpolationShape.middle text).isWellFormed = true)
    (rest : List Char) (position : Nat) :
    closingSegment ((frame, entries) :: outer)
        ((InterpolationShape.middle text).atom.spelling ++ rest) position =
      some (.ok (some (frame, entries),
        (position + bytesOf (InterpolationShape.middle text).atom.spelling, rest)), outer) := by
  simp only [InterpolationShape.isWellFormed] at wellFormed
  have scanned := nextStringHeadEnd_plain quoted text wellFormed rest (position + 1)
  simp only [InterpolationShape.atom, List.cons_append, List.append_assoc, List.nil_append]
  simp only [closingSegment, closed, beq_self_eq_true, ite_true, segmentEnd, form, scanned,
    Option.some.injEq, Prod.mk.injEq, and_true, Except.ok.injEq]
  simp [bytesOf, bytesOf_append]
  omega

/-- A tail of the innermost interpolation's quote, its `)` reached where
the expression holds no `(` open, is read to its quote, the
interpolation closed. -/
theorem closingSegment_tail {frame : Interpolation} {quote : Char}
    (form : frame.form = .quoted quote) (closed : frame.parentheses = 0)
    (entries : List (Nat × List Char)) (outer : List OpenInterpolation) {text : List Char}
    (wellFormed : (InterpolationShape.tail quote text).isWellFormed = true)
    (rest : List Char) (position : Nat) :
    closingSegment ((frame, entries) :: outer)
        ((InterpolationShape.tail quote text).atom.spelling ++ rest) position =
      some (.ok (none,
        (position + bytesOf (InterpolationShape.tail quote text).atom.spelling, rest)), outer) := by
  simp only [InterpolationShape.isWellFormed, Bool.and_eq_true, List.contains_iff_mem] at wellFormed
  obtain ⟨quoted, plain⟩ := wellFormed
  have unopened := nextStringHeadEnd_closed quoted text plain rest (position + 1)
  have scanned := nextStringRestEnd_closed quoted frame.opening text plain rest (position + 1)
  simp only [InterpolationShape.atom, List.cons_append, List.append_assoc, List.nil_append]
  simp only [closingSegment, closed, beq_self_eq_true, ite_true, segmentEnd, form, unopened,
    scanned, Option.some.injEq, Prod.mk.injEq, and_true, Except.ok.injEq]
  simp [bytesOf, bytesOf_append]
  omega

/-! ## The catalogue's atoms inside an interpolation -/

/-- What the reading inside an interpolation needs of a catalogue atom:
it is no part of an interpolated string, a `)` begins only the token
`)`, and neither `(` nor `)` holds a line break; it has characters. -/
def Atom.readsInsideInterpolations (atom : Atom) : Bool :=
  !atom.spelling.isEmpty && atom.kind != .token .stringHead && atom.kind != .token .stringMiddle &&
    atom.kind != .token .stringTail &&
    (atom.spelling.head? != some ')' || atom.kind == .token .rightParenthesis) &&
    (!(atom.kind == .token .leftParenthesis || atom.kind == .token .rightParenthesis) ||
      !atom.spelling.any isLineBreak)

theorem catalogue_reads_inside_interpolations :
    ∀ atom ∈ catalogueOf .newspeakNext, atom.readsInsideInterpolations = true := by
  decide +kernel

/-- No `)` of the catalogue closes an interpolation its step allows. -/
theorem closingSegment_catalogued {atom : Atom}
    (inside : atom.readsInsideInterpolations = true) {strings next : OpenStrings}
    (stepped : interpolationStep strings atom = some next) {stack : List OpenInterpolation}
    (represents : Represents stack strings) (rest : List Char) (position : Nat) :
    closingSegment stack (atom.spelling ++ rest) position = none := by
  simp only [Atom.readsInsideInterpolations, Bool.and_eq_true, bne_iff_ne, ne_eq,
    Bool.or_eq_true, Bool.not_eq_true', beq_iff_eq] at inside
  obtain ⟨⟨⟨⟨⟨spelled, notHead⟩, notMiddle⟩, notTail⟩, closer⟩, -⟩ := inside
  unfold closingSegment
  split
  · rename_i frame entries outer after begins
    cases strings with
    | nil => cases represents
    | cons innermost others =>
      obtain ⟨quote, count⟩ := innermost
      obtain ⟨-, -, counted, -⟩ := represents
      have kind : atom.kind = .token .rightParenthesis := by
        rcases closer with notClosing | kind
        · cases spelling : atom.spelling with
          | nil => simp [spelling] at spelled
          | cons first others =>
            simp only [spelling, List.cons_append, List.cons.injEq] at begins
            simp [spelling, begins.1] at notClosing
        · simpa using kind
      cases count with
      | zero =>
        simp [interpolationStep, kind] at stepped
      | succ count =>
        rw [counted]
        simp
  · rfl

/-- No catalogue atom inside a one-line string's interpolation holds a
line break its step allows. -/
theorem unbroken_catalogued {atom : Atom} (inside : atom.readsInsideInterpolations = true)
    {innermost : Char × Nat} {others next : OpenStrings}
    (stepped : interpolationStep (innermost :: others) atom = some next) :
    atom.spelling.any isLineBreak = false := by
  simp only [Atom.readsInsideInterpolations, Bool.and_eq_true, bne_iff_ne, ne_eq,
    Bool.or_eq_true, Bool.not_eq_true', beq_iff_eq] at inside
  obtain ⟨⟨⟨⟨⟨-, notHead⟩, notMiddle⟩, notTail⟩, -⟩, parenthesis⟩ := inside
  by_cases left : atom.kind = .token .leftParenthesis
  · rcases parenthesis with notParenthesis | unbroken
    · simp [left] at notParenthesis
    · exact unbroken
  by_cases right : atom.kind = .token .rightParenthesis
  · rcases parenthesis with notParenthesis | unbroken
    · simp [right] at notParenthesis
    · exact unbroken
  cases unbroken : atom.spelling.any isLineBreak
  · rfl
  · simp [interpolationStep, notHead, notMiddle, notTail, left, right, unbroken] at stepped

/-- After a catalogue atom its step allows, the lexer's open
interpolations are the step's. -/
theorem countOpen_catalogued {atom : Atom} (inside : atom.readsInsideInterpolations = true)
    {strings next : OpenStrings} (stepped : interpolationStep strings atom = some next)
    {stack : List OpenInterpolation} (represents : Represents stack strings) (position : Nat)
    (joined : Bool) :
    Represents (countOpen stack (atom.pieceAt position joined)) next := by
  simp only [Atom.readsInsideInterpolations, Bool.and_eq_true, bne_iff_ne, ne_eq,
    Bool.or_eq_true, Bool.not_eq_true', beq_iff_eq] at inside
  obtain ⟨⟨⟨⟨⟨-, notHead⟩, notMiddle⟩, notTail⟩, -⟩, -⟩ := inside
  cases strings with
  | nil =>
    cases stack with
    | cons => cases represents
    | nil =>
      have empty : next = [] := by
        simp only [interpolationStep, beq_iff_eq, notHead, notMiddle, notTail, ite_false]
          at stepped
        by_cases left : atom.kind = .token .leftParenthesis <;>
          by_cases right : atom.kind = .token .rightParenthesis <;> simp_all
      rw [empty, countOpen_nil]
      trivial
  | cons innermost others =>
    obtain ⟨quote, count⟩ := innermost
    cases stack with
    | nil => cases represents
    | cons opened outer =>
      obtain ⟨frame, entries⟩ := opened
      obtain ⟨form, quoted, counted, outerRepresents⟩ := represents
      unfold Atom.pieceAt
      split
      · rename_i kind isToken
        by_cases left : kind = .leftParenthesis
        · subst left
          simp [interpolationStep, isToken] at stepped
          subst stepped
          simp only [countOpen, beq_self_eq_true, ite_true]
          exact ⟨form, quoted, by simp [counted], outerRepresents⟩
        by_cases right : kind = .rightParenthesis
        · subst right
          cases count with
          | zero => simp [interpolationStep, isToken] at stepped
          | succ count =>
            simp [interpolationStep, isToken] at stepped
            subst stepped
            simp only [countOpen, reduceCtorEq, beq_self_eq_true, ite_true, beq_iff_eq,
              ite_false]
            exact ⟨form, quoted, by simp [counted], outerRepresents⟩
        have headless : kind ≠ .stringHead := fun same => notHead (by rw [isToken, same])
        have middleless : kind ≠ .stringMiddle := fun same => notMiddle (by rw [isToken, same])
        have tailless : kind ≠ .stringTail := fun same => notTail (by rw [isToken, same])
        cases unbroken : atom.spelling.any isLineBreak <;>
          simp [interpolationStep, isToken, headless, middleless, tailless, left, right,
            unbroken] at stepped
        subst stepped
        simp only [countOpen, beq_iff_eq, left, right, ite_false]
        exact ⟨form, quoted, counted, outerRepresents⟩
      all_goals
        rename_i notToken
        cases unbroken : atom.spelling.any isLineBreak <;>
          simp [interpolationStep, notToken, unbroken] at stepped
        subst stepped
        exact ⟨form, quoted, counted, outerRepresents⟩

/-! ## A sequence -/

/-- Every atom a NewspeakNext program prints has characters, the first
one of `firstCharacters`. -/
theorem program_spellings_begin :
    ∀ atom ∈ programAtomsOf .newspeakNext, ∃ first rest, atom.spelling = first :: rest ∧
      first ∈ firstCharacters := by
  have checked : interpolationAtoms.all (fun atom => match atom.spelling with
      | first :: _ => firstCharacters.contains first
      | [] => false) = true := by
    decide +kernel
  intro atom member
  simp only [programAtomsOf, List.mem_append] at member
  rcases member with inCatalogue | inInterpolations
  · exact catalogue_spellings_begin atom inCatalogue
  have holds := List.all_eq_true.mp checked atom inInterpolations
  cases spelled : atom.spelling with
  | nil =>
    rw [spelled] at holds
    cases holds
  | cons first rest =>
    rw [spelled] at holds
    exact ⟨first, rest, rfl, by simpa using holds⟩

theorem isPlainText_unbroken {text : List Char} (plain : isPlainText text = true) :
    text.any isLineBreak = false := by
  induction text with
  | nil => rfl
  | cons character others inductionHypothesis =>
    obtain ⟨-, -, notBreak, plainOthers⟩ := isPlainText_cons plain
    simp [notBreak, inductionHypothesis plainOthers]

/-- No `)` begins a head, so none closes an interpolation there. -/
theorem closingSegment_head {quote : Char} (quoted : quote ∈ interpolationQuotes)
    (text : List Char) (stack : List OpenInterpolation) (rest : List Char) (position : Nat) :
    closingSegment stack ((InterpolationShape.head quote text).atom.spelling ++ rest) position =
      none := by
  have notClosing : quote ≠ ')' := by
    rcases interpolationQuotes_cases quoted with same | same <;> subst same <;> decide
  unfold closingSegment
  split
  · rename_i begins
    simp only [InterpolationShape.atom, List.cons_append, List.cons.injEq] at begins
    exact absurd begins.1 notClosing
  · rfl

/-- A NewspeakNext sequence of a program's atoms whose every two
neighbours may touch and whose interpolations, from those `strings` the
lexer's `stack` holds open, all close in order, reads from any position
after any piece as its pieces -- the first one's start no number after a
sign where it is a radix number. -/
theorem lexFrom_spellingOf_interpolated (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ programAtomsOf .newspeakNext)
    (chain : chainJoinable atoms = true) (strings : OpenStrings)
    (stack : List OpenInterpolation) (represents : Represents stack strings)
    (closes : interpolationsAfter strings atoms = some []) (previous : Option Piece)
    (previousFirst : Option Char) (position : Nat) (read : List Piece)
    (noSign : ∀ atom ∈ atoms.head?, atom.isRadix = true →
      signBefore previous previousFirst (spellingOf atoms) position = false) :
    lexFrom .newspeakNext stack previous previousFirst (spellingOf atoms) position read =
      .ok (read.reverse ++ readingFrom previous position atoms) := by
  induction atoms generalizing strings stack previous previousFirst position read with
  | nil =>
    have empty : strings = [] := by simpa [interpolationsAfter] using closes
    subst empty
    cases stack with
    | nil => simp [spellingOf, lexFrom, readingFrom]
    | cons => cases represents
  | cons atom rest inductionHypothesis =>
    obtain ⟨next, stepped, restCloses⟩ : ∃ next, interpolationStep strings atom = some next ∧
        interpolationsAfter next rest = some [] := by
      simp only [interpolationsAfter] at closes
      cases found : interpolationStep strings atom with
      | none => simp [found] at closes
      | some next => exact ⟨next, rfl, by simpa [found] using closes⟩
    have member := catalogued atom List.mem_cons_self
    have restCatalogued : ∀ inner ∈ rest, inner ∈ programAtomsOf .newspeakNext :=
      fun inner inRest => catalogued inner (List.mem_cons_of_mem _ inRest)
    obtain ⟨first, others, spelled, _⟩ := program_spellings_begin atom member
    have text : atom.spelling ++ spellingOf rest = first :: (others ++ spellingOf rest) := by
      rw [spelled, List.cons_append]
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
    have continues := fun (stack : List OpenInterpolation) (represents : Represents stack next) =>
      inductionHypothesis restCatalogued restChain next stack represents restCloses
        (some (atom.pieceAt position (joins previous))) (some first)
        (position + bytesOf atom.spelling) (atom.pieceAt position (joins previous) :: read)
        restSign
    simp only [programAtomsOf, List.mem_append] at member
    rcases member with inCatalogue | inInterpolations
    · have inside := catalogue_reads_inside_interpolations atom inCatalogue
      have itself : ReadsAsItself .newspeakNext atom (spellingOf rest) := by
        cases rest with
        | nil =>
          exact catalogueOf_reads_as_itself.1 atom inCatalogue
        | cons next more =>
          obtain ⟨nextFirst, nextOthers, nextSpelled, nextMember⟩ :=
            program_spellings_begin next (catalogued next (by simp))
          have joined : joinable atom next = true := by
            simp only [chainJoinable, Bool.and_eq_true] at chain
            exact chain.1
          have allowed : atom.boundary.allows nextFirst = true := by
            unfold joinable at joined
            rw [nextSpelled] at joined
            simp only [Bool.and_eq_true] at joined
            exact joined.1
          have restSpelled : spellingOf (next :: more) =
              nextFirst :: (nextOthers ++ spellingOf more) := by
            rw [spellingOf_cons, nextSpelled, List.cons_append]
          rw [restSpelled]
          exact catalogueOf_reads_as_itself.2 atom inCatalogue nextFirst nextMember allowed _
      have reads := itself.reads previous previousFirst position (fun radix => by
        rw [← spellingOf_cons]
        exact noSign atom rfl radix)
      have noHead := itself.noHead position
      have closing := closingSegment_catalogued inside stepped represents (spellingOf rest) position
      have unbrokenRead : brokenLine stack (atom.spelling ++ spellingOf rest) position
          (position + bytesOf atom.spelling) = none := by
        cases strings with
        | nil =>
          cases stack with
          | nil => rfl
          | cons => cases represents
        | cons innermost outer =>
          unfold brokenLine
          split
          · exact lineBreakIn_unbroken _ (unbroken_catalogued inside stepped) _ _
          · rfl
      have counted := countOpen_catalogued inside stepped represents position (joins previous)
      rw [spellingOf_cons, text]
      rw [text] at reads noHead closing unbrokenRead
      rw [lexFrom, closing]
      simp only
      rw [noHead]
      simp only
      rw [reads]
      simp only
      rw [unbrokenRead]
      simp only
      rw [continues _ counted]
      simp [readingFrom]
    · obtain ⟨shape, shapeMember, rfl⟩ := List.mem_map.1 inInterpolations
      have wellFormed := interpolationShapes_wellFormed shape shapeMember
      cases shape with
      | head quote shapeText =>
        have quoted : quote ∈ interpolationQuotes := by
          simp only [InterpolationShape.isWellFormed, Bool.and_eq_true,
            List.contains_iff_mem] at wellFormed
          exact wellFormed.1
        have plain : isPlainText shapeText = true := by
          simp only [InterpolationShape.isWellFormed, Bool.and_eq_true] at wellFormed
          exact wellFormed.2
        have opened : next = (quote, 0) :: strings := by
          simp [interpolationStep, InterpolationShape.atom] at stepped
          exact stepped.symm
        subst opened
        have closing := closingSegment_head quoted shapeText stack (spellingOf rest) position
        have headed := headAt_head wellFormed (spellingOf rest) position
        have unbrokenRead : brokenLine stack
            ((InterpolationShape.head quote shapeText).atom.spelling ++ spellingOf rest) position
            (position + bytesOf (InterpolationShape.head quote shapeText).atom.spelling) =
              none := by
          unfold brokenLine
          split
          · apply lineBreakIn_unbroken
            have notBreak : quote ≠ '\n' ∧ quote ≠ '\r' := by
              rcases interpolationQuotes_cases quoted with same | same <;> subst same <;> decide
            simp [InterpolationShape.atom, notBreak, isPlainText_unbroken plain, isLineBreak]
          · rfl
        rw [spellingOf_cons, text]
        rw [text] at closing headed unbrokenRead
        rw [lexFrom, closing]
        simp only
        rw [headed]
        simp only
        rw [unbrokenRead]
        simp only
        refine (continues ((⟨.quoted quote, position, 0, []⟩, []) :: stack)
          ⟨rfl, quoted, rfl, represents⟩).trans ?_
        simp [readingFrom, Atom.pieceAt, InterpolationShape.atom]
      | middle shapeText =>
        cases strings with
        | nil => simp [interpolationStep, InterpolationShape.atom] at stepped
        | cons innermost outer =>
          obtain ⟨quote, count⟩ := innermost
          cases stack with
          | nil => cases represents
          | cons frameOpen stackOuter =>
            obtain ⟨frame, entries⟩ := frameOpen
            obtain ⟨form, quoted, counted, outerRepresents⟩ := represents
            cases count with
            | succ => simp [interpolationStep, InterpolationShape.atom] at stepped
            | zero =>
              have same : next = (quote, 0) :: outer := by
                simp [interpolationStep, InterpolationShape.atom] at stepped
                exact stepped.symm
              subst same
              have closing := closingSegment_middle form quoted counted entries stackOuter
                wellFormed (spellingOf rest) position
              rw [spellingOf_cons, text]
              rw [text] at closing
              rw [lexFrom, closing]
              simp only [afterSegmentOpen, Option.map_some, segmentKind]
              refine (continues ((frame, entries) :: stackOuter)
                ⟨form, quoted, counted, outerRepresents⟩).trans ?_
              simp [readingFrom, Atom.pieceAt, InterpolationShape.atom]
      | tail quote shapeText =>
        cases strings with
        | nil => simp [interpolationStep, InterpolationShape.atom] at stepped
        | cons innermost outer =>
          obtain ⟨openQuote, count⟩ := innermost
          cases stack with
          | nil => cases represents
          | cons frameOpen stackOuter =>
            obtain ⟨frame, entries⟩ := frameOpen
            obtain ⟨form, -, counted, outerRepresents⟩ := represents
            cases count with
            | succ => simp [interpolationStep, InterpolationShape.atom] at stepped
            | zero =>
              have closed : quote = openQuote ∧ next = outer := by
                have last : (')' :: (shapeText ++ [quote])).getLast? = some quote := by
                  rw [← List.cons_append, List.getLast?_concat]
                simp [interpolationStep, InterpolationShape.atom, last] at stepped
                exact ⟨stepped.1, stepped.2.symm⟩
              obtain ⟨rfl, rfl⟩ := closed
              have closing := closingSegment_tail form counted entries stackOuter wellFormed
                (spellingOf rest) position
              rw [spellingOf_cons, text]
              rw [text] at closing
              rw [lexFrom, closing]
              simp only [afterSegmentOpen, Option.map_none, segmentKind]
              refine (continues stackOuter outerRepresents).trans ?_
              simp [readingFrom, Atom.pieceAt, InterpolationShape.atom]

/-- A NewspeakNext sequence of a program's atoms whose every two
neighbours may touch and whose every interpolation closes, printed,
reads as its pieces: `lex .newspeakNext (print atoms) = .ok (reading
atoms)`. -/
-- spec: lex.next.string.interpolation
theorem lex_print_interpolated (atoms : List Atom)
    (catalogued : ∀ atom ∈ atoms, atom ∈ programAtomsOf .newspeakNext)
    (chain : chainJoinable atoms = true) (closes : interpolationsClose atoms = true)
    (short : (print atoms).utf8ByteSize ≤ maximumSourceBytes) :
    lex .newspeakNext (print atoms) = .ok (reading atoms) := by
  unfold lex
  split
  · rename_i long
    omega
  simp only [print, String.toList_ofList]
  have closed : interpolationsAfter [] atoms = some [] := by
    simpa [interpolationsClose] using closes
  simpa [reading] using lexFrom_spellingOf_interpolated atoms catalogued chain [] [] trivial
    closed none none 0 [] (fun _ _ _ => rfl)

end FormalModel.Lexical
