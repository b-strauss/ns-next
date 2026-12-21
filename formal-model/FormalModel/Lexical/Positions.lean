/-!
# Positions in a text

A text is read by UTF-8 byte offsets, the offsets `ns-syntax` reports:
the characters from an offset on, the character that begins there and
whether a spelling stands there, with the facts about them that every
relation over a text rests on -- the lexical productions' meaning
(`Productions.lean`) and the segmentation (`Segmentation.lean`) alike.
-/

namespace FormalModel.Lexical

/-! ## Positions in a text -/

/-- The characters of `characters` from the byte offset `position` on,
none when no character begins at that offset: past the end or inside a
character's encoding. -/
def suffixAt : List Char → Nat → Option (List Char)
  | characters, 0 => some characters
  | [], _ + 1 => none
  | character :: rest, position + 1 =>
    if position + 1 < character.utf8Size then none
    else suffixAt rest (position + 1 - character.utf8Size)

/-- The characters of `text` from the byte offset `position` on. -/
def restAt (text : String) (position : Nat) : Option (List Char) :=
  suffixAt text.toList position

/-- The character that begins at the byte offset `position` of `text`. -/
def characterAt (text : String) (position : Nat) : Option Char :=
  (restAt text position).bind List.head?

/-- Whether a character that `holds` begins at `position`. -/
def characterIs (text : String) (position : Nat) (holds : Char → Bool) : Bool :=
  (characterAt text position).any holds

/-- Whether `spelling` stands in `text` from `position` on. -/
def standsAt (text : String) (position : Nat) (spelling : List Char) : Bool :=
  match restAt text position with
  | some rest => spelling.isPrefixOf rest
  | none => false

/-- Whether `position` is the end of `text`. -/
def isEnd (text : String) (position : Nat) : Bool :=
  match restAt text position with
  | some [] => true
  | _ => false

/-- The first characters of `characters` that make up `bytes` bytes. -/
def takeBytes : List Char → Nat → List Char
  | [], _ => []
  | character :: rest, bytes =>
    if bytes = 0 then [] else character :: takeBytes rest (bytes - character.utf8Size)

/-- The characters of `text` between the byte offsets `start` and
`stop`. -/
def charactersBetween (text : String) (start stop : Nat) : List Char :=
  match restAt text start with
  | some rest => takeBytes rest (stop - start)
  | none => []

/-! ## Facts about positions -/

theorem standsAt_head {text : String} {position : Nat} {character : Char} {rest : List Char}
    (stands : standsAt text position (character :: rest) = true) :
    characterAt text position = some character := by
  unfold standsAt at stands
  unfold characterAt
  split at stands
  · rename_i suffix equation
    rw [equation]
    cases suffix with
    | nil => simp [List.isPrefixOf] at stands
    | cons head tail =>
      simp only [List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at stands
      simp [stands.1]
  · simp at stands

theorem isEnd_no_character {text : String} {position : Nat}
    (ends : isEnd text position = true) : characterAt text position = none := by
  unfold isEnd at ends
  unfold characterAt
  split at ends
  · rename_i equation
    simp [equation]
  · simp at ends

theorem characterIs_of {text : String} {position : Nat} {character : Char} {holds : Char → Bool}
    (first : characterAt text position = some character) :
    characterIs text position holds = holds character := by
  simp [characterIs, first]

theorem standsAt_not_end {text : String} {position : Nat} {character : Char} {rest : List Char}
    (stands : standsAt text position (character :: rest) = true)
    (ends : isEnd text position = true) : False := by
  have := standsAt_head stands
  rw [isEnd_no_character ends] at this
  cases this

/-- Two characters at one position are one. -/
theorem same_character {text : String} {position : Nat} {first second : Char}
    (atFirst : characterAt text position = some first)
    (atSecond : characterAt text position = some second) : first = second := by
  rw [atFirst] at atSecond
  cases atSecond
  rfl

/-- Past a character that begins at `position`, the characters after it
begin. -/
theorem suffixAt_step : ∀ (characters : List Char) (position : Nat) (character : Char)
    (rest : List Char), suffixAt characters position = some (character :: rest) →
    suffixAt characters (position + character.utf8Size) = some rest
  | [], 0, _, _, equation => by simp [suffixAt] at equation
  | [], _ + 1, _, _, equation => by simp [suffixAt] at equation
  | head :: tail, 0, character, rest, equation => by
    simp [suffixAt] at equation
    obtain ⟨rfl, rfl⟩ := equation
    have positive := Char.utf8Size_pos head
    obtain ⟨size, sized⟩ : ∃ size, head.utf8Size = size + 1 := ⟨head.utf8Size - 1, by omega⟩
    rw [Nat.zero_add, sized]
    simp [suffixAt, sized]
  | head :: tail, position + 1, character, rest, equation => by
    simp only [suffixAt] at equation
    split at equation
    · cases equation
    · have stepped := suffixAt_step tail _ character rest equation
      have positive := Char.utf8Size_pos character
      obtain ⟨size, sized⟩ : ∃ size, position + 1 + character.utf8Size = size + 1 :=
        ⟨position + character.utf8Size, by omega⟩
      rw [sized]
      simp only [suffixAt]
      split
      · exfalso; omega
      · have shift : size + 1 - head.utf8Size =
            position + 1 - head.utf8Size + character.utf8Size := by omega
        rw [shift]
        exact stepped

/-- Where a spelling stands, its rest stands past its first character. -/
theorem standsAt_tail {text : String} {position : Nat} {character : Char} {rest : List Char}
    (stands : standsAt text position (character :: rest) = true) :
    standsAt text (position + character.utf8Size) rest = true := by
  unfold standsAt at stands ⊢
  unfold restAt at stands ⊢
  split at stands
  · rename_i suffix equation
    cases suffix with
    | nil => simp [List.isPrefixOf] at stands
    | cons head tail =>
      simp only [List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at stands
      obtain ⟨same, prefixed⟩ := stands
      cases same
      rw [suffixAt_step _ _ _ _ equation]
      exact prefixed
  · simp at stands

/-- Two spellings that stand at one position and begin alike go on
alike. -/
theorem standsAt_second {text : String} {position : Nat} {first second other : Char}
    {rest otherRest : List Char}
    (stands : standsAt text position (first :: second :: rest) = true)
    (otherStands : standsAt text position (first :: other :: otherRest) = true) :
    second = other := by
  have tail := standsAt_head (standsAt_tail stands)
  have otherTail := standsAt_head (standsAt_tail otherStands)
  exact same_character tail otherTail

end FormalModel.Lexical
