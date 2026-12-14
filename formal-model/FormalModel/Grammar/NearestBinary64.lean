import FormalModel.Grammar.Abstract

/-!
# A float literal's value is the nearest binary64 number

`Abstract.lean`'s `nearestBinary64` answers the bits of the number a
float literal denotes, computed as the Rust reader computes them. This
file proves them the binary64 number nearest the literal's exact value,
as the book's rules state it (`r[semantics.literal.float]`,
`r[semantics.literal.float.tie]`, `r[semantics.literal.float.range]`;
`docs/design/formal-model.md`, "The values"): `IsNearest` says it --
the infinity exactly where the value is at least `2^1024 - 2^970`, and
otherwise a finite number no farther from the value than any other, a
tie to the even significand -- and `nearestBinary64_isNearest` proves
it of every exact number with a positive radix.

The proof follows the computation. `roundingShift` scales the quotient
to a significand of 53 bits, or to the subnormal range's last bit
(`roundingShift_facts`); the finite numbers lie on the grid of that
shift's step or outside its two neighbouring points (`units_split`), so
the rounded point is the nearest (`grid_nearest`); the encoding keeps
its value (`encode_facts`); and the infinity's threshold is where the
rounded significand passes the largest finite number (`overflow_iff`).
`nearestMagnitude`'s two early answers are the nearest where the bit
counts give them (`nearestMagnitude_isNearest`).
-/

namespace FormalModel.Grammar

/-- `quotient` brackets `numerator / (denominator × 2^shift)`, read at
every pair of exponents whose difference is `shift`. -/
def QuotientBrackets (numerator denominator : Nat) (shift : Int) (quotient : Nat) : Prop :=
  ∀ up down : Nat, (up : Int) - down = shift →
    quotient * denominator * 2 ^ up ≤ numerator * 2 ^ down ∧
      numerator * 2 ^ down < (quotient + 1) * denominator * 2 ^ up

/-- `scaledDivision`'s quotient brackets the scaled value. -/
theorem scaledDivision_brackets {numerator denominator : Nat} (positive : 0 < denominator)
    (shift : Int) :
    QuotientBrackets numerator denominator shift (scaledDivision numerator denominator shift).1 := by
  intro up down difference
  unfold scaledDivision
  by_cases nonnegative : 0 ≤ shift
  · simp only [nonnegative, ite_true]
    have upIs : up = shift.toNat + down := by omega
    subst upIs
    have divisorPositive : 0 < denominator * 2 ^ shift.toNat :=
      Nat.mul_pos positive (Nat.two_pow_pos _)
    have below := Nat.div_mul_le_self numerator (denominator * 2 ^ shift.toNat)
    have above := Nat.lt_mul_div_succ numerator divisorPositive
    rw [Nat.pow_add]
    constructor
    · calc numerator / (denominator * 2 ^ shift.toNat) * denominator * (2 ^ shift.toNat * 2 ^ down)
          = numerator / (denominator * 2 ^ shift.toNat) * (denominator * 2 ^ shift.toNat) *
              2 ^ down := by ac_rfl
        _ ≤ numerator * 2 ^ down := Nat.mul_le_mul_right _ below
    · calc numerator * 2 ^ down
          < denominator * 2 ^ shift.toNat * (numerator / (denominator * 2 ^ shift.toNat) + 1) *
              2 ^ down := Nat.mul_lt_mul_of_pos_right above (Nat.two_pow_pos _)
        _ = (numerator / (denominator * 2 ^ shift.toNat) + 1) * denominator *
              (2 ^ shift.toNat * 2 ^ down) := by ac_rfl
  · simp only [nonnegative, ite_false]
    have downIs : down = (-shift).toNat + up := by omega
    subst downIs
    have below := Nat.div_mul_le_self (numerator * 2 ^ (-shift).toNat) denominator
    have above := Nat.lt_mul_div_succ (numerator * 2 ^ (-shift).toNat) positive
    rw [Nat.pow_add]
    constructor
    · calc (numerator * 2 ^ (-shift).toNat) / denominator * denominator * 2 ^ up
          ≤ numerator * 2 ^ (-shift).toNat * 2 ^ up := Nat.mul_le_mul_right _ below
        _ = numerator * (2 ^ (-shift).toNat * 2 ^ up) := by ac_rfl
    · calc numerator * (2 ^ (-shift).toNat * 2 ^ up)
          = numerator * 2 ^ (-shift).toNat * 2 ^ up := by ac_rfl
        _ < denominator * ((numerator * 2 ^ (-shift).toNat) / denominator + 1) * 2 ^ up :=
            Nat.mul_lt_mul_of_pos_right above (Nat.two_pow_pos _)
        _ = ((numerator * 2 ^ (-shift).toNat) / denominator + 1) * denominator * 2 ^ up := by
            ac_rfl

/-- A pair of exponents whose difference is `shift`. -/
theorem exponents_of (shift : Int) : ∃ up down : Nat, (up : Int) - down = shift :=
  ⟨shift.toNat, (-shift).toNat, by omega⟩

/-- A power of two is positive. -/
theorem two_pow_pos (exponent : Nat) : 0 < 2 ^ exponent := Nat.two_pow_pos _

/-- A larger shift brackets no larger a quotient. -/
theorem QuotientBrackets.antitone {numerator denominator : Nat}
    {shift later : Int} {quotient laterQuotient : Nat} (atShift : QuotientBrackets numerator denominator shift quotient)
    (atLater : QuotientBrackets numerator denominator later laterQuotient) (ordered : shift ≤ later) :
    laterQuotient ≤ quotient := by
  obtain ⟨up, down, difference⟩ := exponents_of shift
  have laterDifference : ((up + (later - shift).toNat : Nat) : Int) - down = later := by omega
  have lower := (atLater (up + (later - shift).toNat) down laterDifference).1
  have upper := (atShift up down difference).2
  rw [Nat.pow_add] at lower
  have combined : laterQuotient * 2 ^ (later - shift).toNat * (denominator * 2 ^ up) <
      (quotient + 1) * (denominator * 2 ^ up) := by
    calc laterQuotient * 2 ^ (later - shift).toNat * (denominator * 2 ^ up)
        = laterQuotient * denominator * (2 ^ up * 2 ^ (later - shift).toNat) := by ac_rfl
      _ ≤ numerator * 2 ^ down := lower
      _ < (quotient + 1) * denominator * 2 ^ up := upper
      _ = (quotient + 1) * (denominator * 2 ^ up) := by ac_rfl
  have scaled := Nat.lt_of_mul_lt_mul_right combined
  have grows : laterQuotient ≤ laterQuotient * 2 ^ (later - shift).toNat :=
    Nat.le_mul_of_pos_right _ (two_pow_pos _)
  omega

/-- One more in the shift halves the quotient, rounding down. -/
theorem QuotientBrackets.halves {numerator denominator : Nat} (positive : 0 < denominator)
    {shift : Int} {quotient half : Nat} (atShift : QuotientBrackets numerator denominator shift quotient)
    (atNext : QuotientBrackets numerator denominator (shift + 1) half) :
    2 * half ≤ quotient ∧ quotient ≤ 2 * half + 1 := by
  obtain ⟨up, down, difference⟩ := exponents_of shift
  have nextDifference : ((up + 1 : Nat) : Int) - down = shift + 1 := by omega
  have next := atNext (up + 1) down nextDifference
  have here := atShift up down difference
  have scale : 0 < denominator * 2 ^ up := Nat.mul_pos positive (two_pow_pos _)
  rw [Nat.pow_succ] at next
  constructor
  · have combined : 2 * half * (denominator * 2 ^ up) < (quotient + 1) * (denominator * 2 ^ up) := by
      calc 2 * half * (denominator * 2 ^ up) = half * denominator * (2 ^ up * 2) := by ac_rfl
        _ ≤ numerator * 2 ^ down := next.1
        _ < (quotient + 1) * denominator * 2 ^ up := here.2
        _ = (quotient + 1) * (denominator * 2 ^ up) := by ac_rfl
    have := Nat.lt_of_mul_lt_mul_right combined
    omega
  · have combined : quotient * (denominator * 2 ^ up) < (2 * half + 2) * (denominator * 2 ^ up) := by
      calc quotient * (denominator * 2 ^ up) = quotient * denominator * 2 ^ up := by ac_rfl
        _ ≤ numerator * 2 ^ down := here.1
        _ < (half + 1) * denominator * (2 ^ up * 2) := next.2
        _ = (2 * half + 2) * (denominator * 2 ^ up) := by
          rw [show 2 * half + 2 = (half + 1) * 2 by omega]; ac_rfl
    have := Nat.lt_of_mul_lt_mul_right combined
    omega


/-- A positive number's bit count is its logarithm's successor. -/
theorem bitLength_of_pos {value : Nat} (positive : 0 < value) :
    bitLength value = ((value.log2 + 1 : Nat) : Int) := by
  unfold bitLength
  simp [Nat.pos_iff_ne_zero.mp positive]

/-- `2^a ≤ 2^b` exactly where `a ≤ b`. -/
theorem two_pow_le_iff {first second : Nat} : 2 ^ first ≤ 2 ^ second ↔ first ≤ second :=
  Nat.pow_le_pow_iff_right (by decide)

/-- `2^a < 2^b` exactly where `a < b`. -/
theorem two_pow_lt_iff {first second : Nat} : 2 ^ first < 2 ^ second ↔ first < second :=
  Nat.pow_lt_pow_iff_right (by decide)

/-- At the first shift the quotient has 53 or 54 bits: the numerator and
the denominator each lie between two powers of two a bit apart. -/
theorem first_bounds {numerator denominator quotient : Nat} (numeratorPositive : 0 < numerator)
    (positive : 0 < denominator)
    (brackets : QuotientBrackets numerator denominator
      (bitLength numerator - bitLength denominator - 53) quotient) :
    2 ^ 52 ≤ quotient ∧ quotient < 2 ^ 54 := by
  rw [bitLength_of_pos numeratorPositive, bitLength_of_pos positive] at brackets
  obtain ⟨up, down, difference⟩ := exponents_of
    (((numerator.log2 + 1 : Nat) : Int) - ((denominator.log2 + 1 : Nat) : Int) - 53)
  have bracket := brackets up down difference
  have numeratorLow := Nat.log2_self_le (Nat.pos_iff_ne_zero.mp numeratorPositive)
  have numeratorHigh := @Nat.lt_log2_self numerator
  have denominatorLow := Nat.log2_self_le (Nat.pos_iff_ne_zero.mp positive)
  have denominatorHigh := @Nat.lt_log2_self denominator
  have balance : up + denominator.log2 + 53 = numerator.log2 + down := by omega
  constructor
  · apply Nat.le_of_not_lt
    intro small
    have chain : 2 ^ (numerator.log2 + down) < 2 ^ (52 + (denominator.log2 + 1) + up) := by
      calc 2 ^ (numerator.log2 + down) = 2 ^ numerator.log2 * 2 ^ down := Nat.pow_add _ _ _
        _ ≤ numerator * 2 ^ down := Nat.mul_le_mul_right _ numeratorLow
        _ < (quotient + 1) * denominator * 2 ^ up := bracket.2
        _ ≤ 2 ^ 52 * 2 ^ (denominator.log2 + 1) * 2 ^ up :=
            Nat.mul_le_mul_right _ (Nat.mul_le_mul small (Nat.le_of_lt denominatorHigh))
        _ = 2 ^ (52 + (denominator.log2 + 1) + up) := by simp only [Nat.pow_add]
    have := two_pow_lt_iff.mp chain
    omega
  · apply Nat.lt_of_not_le
    intro large
    have chain : 2 ^ (54 + denominator.log2 + up) < 2 ^ (numerator.log2 + 1 + down) := by
      calc 2 ^ (54 + denominator.log2 + up) = 2 ^ 54 * 2 ^ denominator.log2 * 2 ^ up := by
            simp only [Nat.pow_add]
        _ ≤ quotient * denominator * 2 ^ up :=
            Nat.mul_le_mul_right _ (Nat.mul_le_mul large denominatorLow)
        _ ≤ numerator * 2 ^ down := bracket.1
        _ < 2 ^ (numerator.log2 + 1) * 2 ^ down :=
            Nat.mul_lt_mul_of_pos_right numeratorHigh (two_pow_pos _)
        _ = 2 ^ (numerator.log2 + 1 + down) := (Nat.pow_add _ _ _).symm
    have := two_pow_lt_iff.mp chain
    omega

/-- The shift `roundingShift` answers is the subnormal range's last bit or
above it, its quotient has at most 53 bits, and 53 exactly unless the
shift is that last bit's. -/
theorem roundingShift_facts {numerator denominator : Nat} (numeratorPositive : 0 < numerator)
    (positive : 0 < denominator) :
    -1074 ≤ roundingShift numerator denominator ∧
      (scaledDivision numerator denominator (roundingShift numerator denominator)).1 < 2 ^ 53 ∧
      (roundingShift numerator denominator = -1074 ∨
        2 ^ 52 ≤ (scaledDivision numerator denominator (roundingShift numerator denominator)).1) := by
  have firstBounds := first_bounds numeratorPositive positive
    (scaledDivision_brackets (numerator := numerator) positive (firstShift numerator denominator))
  have secondFacts : 2 ^ 52 ≤ (scaledDivision numerator denominator
        (secondShift numerator denominator)).1 ∧
      (scaledDivision numerator denominator (secondShift numerator denominator)).1 < 2 ^ 53 := by
    unfold secondShift
    split
    · have halves := QuotientBrackets.halves positive
        (scaledDivision_brackets (numerator := numerator) positive (firstShift numerator denominator))
        (scaledDivision_brackets (numerator := numerator) positive
          (firstShift numerator denominator + 1))
      omega
    · omega
  unfold roundingShift
  split
  · rename_i below
    have smaller := QuotientBrackets.antitone
      (scaledDivision_brackets (numerator := numerator) positive (secondShift numerator denominator))
      (scaledDivision_brackets (numerator := numerator) positive (-1074)) (Int.le_of_lt below)
    omega
  · omega

/-- A finite number's value in units of 2^-1074, the subnormal range's
last bit: a subnormal's fraction, or a normal number's 53-bit
significand shifted by its exponent field less one. -/
def unitsOf (bits : Nat) : Nat :=
  if bits / 2 ^ 52 = 0 then bits % 2 ^ 52
  else (2 ^ 52 + bits % 2 ^ 52) * 2 ^ (bits / 2 ^ 52 - 1)


/-- A significand below 2^53, of 53 bits unless its exponent is the
subnormal range's, encodes as the infinity exactly where its exponent
field passes the largest, and otherwise as a finite number with its
value, `significand × 2^units` in units of 2^-1074, and its parity. -/
theorem encode_facts {significand units : Nat} (small : significand < 2 ^ 53)
    (grid : units = 0 ∨ 2 ^ 52 ≤ significand) :
    (encodeBinary64 significand ((units : Int) - 1074) = infinityBits ↔
        2 ^ 52 ≤ significand ∧ 2046 ≤ units) ∧
      (¬ (2 ^ 52 ≤ significand ∧ 2046 ≤ units) →
        encodeBinary64 significand ((units : Int) - 1074) < infinityBits ∧
          unitsOf (encodeBinary64 significand ((units : Int) - 1074)) = significand * 2 ^ units ∧
          encodeBinary64 significand ((units : Int) - 1074) % 2 = significand % 2) := by
  unfold encodeBinary64 infinityBits
  by_cases subnormal : significand < 2 ^ 52
  · have zero : units = 0 := by omega
    subst zero
    simp only [subnormal, ite_true]
    refine ⟨by omega, fun _ => ⟨by omega, ?_, by simp⟩⟩
    unfold unitsOf
    have : significand / 2 ^ 52 = 0 := Nat.div_eq_of_lt subnormal
    simp [this, Nat.mod_eq_of_lt subnormal]
  · simp only [subnormal, ite_false]
    have fieldIs : (units : Int) - 1074 + 1075 = ((units + 1 : Nat) : Int) := by omega
    rw [fieldIs]
    by_cases overflow : 2047 ≤ ((units + 1 : Nat) : Int)
    · simp only [overflow, ite_true]
      have fieldLarge : 2046 ≤ units := by omega
      exact ⟨iff_of_true trivial ⟨Nat.le_of_not_lt subnormal, fieldLarge⟩,
        fun no => absurd ⟨Nat.le_of_not_lt subnormal, fieldLarge⟩ no⟩
    · simp only [overflow, ite_false, Int.toNat_natCast]
      have fraction : significand - 2 ^ 52 < 2 ^ 52 := by omega
      refine ⟨by omega, fun _ => ⟨by omega, ?_, by omega⟩⟩
      unfold unitsOf
      have fieldOf : ((units + 1) * 2 ^ 52 + (significand - 2 ^ 52)) / 2 ^ 52 = units + 1 := by
        rw [Nat.mul_comm, Nat.mul_add_div (two_pow_pos 52), Nat.div_eq_of_lt fraction]
      have fractionOf : ((units + 1) * 2 ^ 52 + (significand - 2 ^ 52)) % 2 ^ 52 =
          significand - 2 ^ 52 := by
        rw [Nat.mul_comm, Nat.mul_add_mod, Nat.mod_eq_of_lt fraction]
      rw [fieldOf, fractionOf]
      simp only [Nat.add_one_ne_zero, ite_false, Nat.add_sub_cancel]
      rw [show 2 ^ 52 + (significand - 2 ^ 52) = significand by omega]


/-- Every finite number lies at or below the grid point `quotient × 2^units`
or at or above the next, where the grid is the subnormal range's last
bit or `quotient` has 53 bits: no finite number lies strictly between
two neighbouring points of the grid. -/
theorem units_split {bits units quotient : Nat}
    (grid : units = 0 ∨ 2 ^ 52 ≤ quotient) :
    unitsOf bits ≤ quotient * 2 ^ units ∨ (quotient + 1) * 2 ^ units ≤ unitsOf bits := by
  unfold unitsOf
  have fractionSmall : bits % 2 ^ 52 < 2 ^ 52 := Nat.mod_lt _ (two_pow_pos 52)
  split
  · rcases grid with zero | large
    · subst zero
      simp only [Nat.pow_zero, Nat.mul_one]
      omega
    · left
      have := Nat.le_mul_of_pos_right quotient (two_pow_pos units)
      omega
  · rename_i field
    by_cases above : units ≤ bits / 2 ^ 52 - 1
    · have split : 2 ^ (bits / 2 ^ 52 - 1) = 2 ^ (bits / 2 ^ 52 - 1 - units) * 2 ^ units := by
        rw [← Nat.pow_add]; congr 1; omega
      rw [split, ← Nat.mul_assoc]
      generalize (2 ^ 52 + bits % 2 ^ 52) * 2 ^ (bits / 2 ^ 52 - 1 - units) = point
      by_cases low : point ≤ quotient
      · exact Or.inl (Nat.mul_le_mul_right _ low)
      · exact Or.inr (Nat.mul_le_mul_right _ (by omega))
    · have large : 2 ^ 52 ≤ quotient := by omega
      left
      calc (2 ^ 52 + bits % 2 ^ 52) * 2 ^ (bits / 2 ^ 52 - 1)
          ≤ 2 ^ 53 * 2 ^ (bits / 2 ^ 52 - 1) := Nat.mul_le_mul_right _ (by omega)
        _ = 2 ^ 52 * 2 ^ (bits / 2 ^ 52 - 1 + 1) := by
            rw [Nat.pow_succ 2 (bits / 2 ^ 52 - 1), show (2 : Nat) ^ 53 = 2 ^ 52 * 2 from rfl]
            ac_rfl
        _ ≤ quotient * 2 ^ units :=
            Nat.mul_le_mul large (Nat.pow_le_pow_right (by decide) (by omega))

/-- How far `numerator / denominator` lies from the finite number of
`units` units of 2^-1074, times `denominator × 2^1074`. -/
def distance (numerator denominator units : Nat) : Nat :=
  if denominator * units ≤ numerator * 2 ^ 1074 then numerator * 2 ^ 1074 - denominator * units
  else denominator * units - numerator * 2 ^ 1074

/-- `scaledDivision` at a shift of zero or more divides by the
denominator shifted. -/
theorem scaledDivision_of_nonnegative {numerator denominator : Nat} {shift : Int}
    (nonnegative : 0 ≤ shift) :
    scaledDivision numerator denominator shift =
      (numerator / (denominator * 2 ^ shift.toNat), numerator % (denominator * 2 ^ shift.toNat),
        denominator * 2 ^ shift.toNat) := by
  unfold scaledDivision
  simp [nonnegative]

/-- `scaledDivision` at a negative shift divides the numerator shifted. -/
theorem scaledDivision_of_negative {numerator denominator : Nat} {shift : Int}
    (negative : shift < 0) :
    scaledDivision numerator denominator shift =
      (numerator * 2 ^ (-shift).toNat / denominator, numerator * 2 ^ (-shift).toNat % denominator,
        denominator) := by
  unfold scaledDivision
  simp [Int.not_le.mpr negative]

/-- The value scaled by `denominator × 2^1074` is the grid point below it
plus a remainder below the grid's step, the remainder and the divisor
`scaledDivision` answers scaled alike. -/
theorem scaledDivision_remainder {numerator denominator : Nat} (positive : 0 < denominator)
    {shift : Int} (atLeast : -1074 ≤ shift) :
    ∃ scale, 0 < scale ∧
      numerator * 2 ^ 1074 = (scaledDivision numerator denominator shift).1 *
          (denominator * 2 ^ (shift + 1074).toNat) +
        (scaledDivision numerator denominator shift).2.1 * scale ∧
      denominator * 2 ^ (shift + 1074).toNat =
        (scaledDivision numerator denominator shift).2.2 * scale ∧
      (scaledDivision numerator denominator shift).2.1 <
        (scaledDivision numerator denominator shift).2.2 := by
  by_cases nonnegative : 0 ≤ shift
  · rw [scaledDivision_of_nonnegative nonnegative]
    have divisorPositive : 0 < denominator * 2 ^ shift.toNat :=
      Nat.mul_pos positive (two_pow_pos _)
    have unitsIs : (shift + 1074).toNat = shift.toNat + 1074 := by omega
    refine ⟨2 ^ 1074, two_pow_pos _, ?_, ?_, Nat.mod_lt _ divisorPositive⟩
    · rw [unitsIs, Nat.pow_add]
      have whole := Nat.div_add_mod numerator (denominator * 2 ^ shift.toNat)
      generalize (2 : Nat) ^ 1074 = big
      calc numerator * big
          = (denominator * 2 ^ shift.toNat * (numerator / (denominator * 2 ^ shift.toNat)) +
              numerator % (denominator * 2 ^ shift.toNat)) * big := by rw [whole]
        _ = _ := by rw [Nat.add_mul]; ac_rfl
    · rw [unitsIs, Nat.pow_add, Nat.mul_assoc]
  · rw [scaledDivision_of_negative (Int.lt_of_not_ge nonnegative)]
    have unitsIs : (shift + 1074).toNat + (-shift).toNat = 1074 := by omega
    refine ⟨2 ^ (shift + 1074).toNat, two_pow_pos _, ?_, rfl, Nat.mod_lt _ positive⟩
    have whole := Nat.div_add_mod (numerator * 2 ^ (-shift).toNat) denominator
    calc numerator * 2 ^ 1074
        = numerator * 2 ^ (-shift).toNat * 2 ^ (shift + 1074).toNat := by
          rw [Nat.mul_assoc, ← Nat.pow_add, Nat.add_comm, unitsIs]
      _ = (denominator * (numerator * 2 ^ (-shift).toNat / denominator) +
            numerator * 2 ^ (-shift).toNat % denominator) * 2 ^ (shift + 1074).toNat := by
          rw [whole]
      _ = _ := by rw [Nat.add_mul]; ac_rfl


/-- The way `roundQuotient` rounds a quotient by its remainder: up where
twice the remainder passes the divisor, or meets it and the quotient is
odd, a tie to even. -/
def RoundsTo (quotient remainder divisor rounded : Nat) : Prop :=
  (rounded = quotient ∧
      (2 * remainder < divisor ∨ (2 * remainder = divisor ∧ quotient % 2 = 0))) ∨
    (rounded = quotient + 1 ∧
      (divisor < 2 * remainder ∨ (2 * remainder = divisor ∧ quotient % 2 = 1)))

/-- The grid point a value between two neighbouring points rounds to is
no farther from it than any finite number, and a finite number as near
is that point or the point is even: no finite number lies between the
two points (`units_split`), and of the two the rounding takes the
nearer, a tie the even. -/
theorem grid_nearest {numerator denominator quotient remainder units rounded : Nat}
    (other : Nat) (positive : 0 < denominator)
    (value : numerator * 2 ^ 1074 = quotient * (denominator * 2 ^ units) + remainder)
    (below : remainder < denominator * 2 ^ units)
    (grid : units = 0 ∨ 2 ^ 52 ≤ quotient)
    (rounds : RoundsTo quotient remainder (denominator * 2 ^ units) rounded) :
    distance numerator denominator (rounded * 2 ^ units) ≤
        distance numerator denominator (unitsOf other) ∧
      (distance numerator denominator (unitsOf other) =
          distance numerator denominator (rounded * 2 ^ units) →
        unitsOf other = rounded * 2 ^ units ∨ rounded % 2 = 0) := by
  have side := units_split (bits := other) grid
  have scaled : ∀ point, denominator * (point * 2 ^ units) = point * (denominator * 2 ^ units) :=
    fun point => by ac_rfl
  have lowSide : unitsOf other ≤ quotient * 2 ^ units →
      denominator * unitsOf other ≤ quotient * (denominator * 2 ^ units) := fun low => by
    rw [← scaled]; exact Nat.mul_le_mul_left _ low
  have highSide : (quotient + 1) * 2 ^ units ≤ unitsOf other →
      (quotient + 1) * (denominator * 2 ^ units) ≤ denominator * unitsOf other := fun high => by
    rw [← scaled]; exact Nat.mul_le_mul_left _ high
  have exact : ∀ point, denominator * unitsOf other = point * (denominator * 2 ^ units) →
      unitsOf other = point * 2 ^ units := fun point equal => by
    rw [← scaled] at equal; exact Nat.eq_of_mul_eq_mul_left positive equal
  have successor : (quotient + 1) * (denominator * 2 ^ units) =
      quotient * (denominator * 2 ^ units) + denominator * 2 ^ units := Nat.succ_mul _ _
  unfold distance
  rw [scaled rounded]
  generalize numerator * 2 ^ 1074 = scaledValue at *
  generalize denominator * unitsOf other = otherPoint at *
  generalize denominator * 2 ^ units = step at *
  rcases rounds with ⟨roundedIs, decision⟩ | ⟨roundedIs, decision⟩ <;> rw [roundedIs]
  · rcases side with low | high
    · have := lowSide low
      refine ⟨by split <;> split <;> omega, fun equal => ?_⟩
      left; apply exact; split at equal <;> split at equal <;> omega
    · have := highSide high
      refine ⟨by split <;> split <;> omega, fun equal => ?_⟩
      right; split at equal <;> split at equal <;> omega
  · rw [successor] at highSide ⊢
    rcases side with low | high
    · have := lowSide low
      refine ⟨by split <;> split <;> omega, fun equal => ?_⟩
      right; split at equal <;> split at equal <;> omega
    · have := highSide high
      refine ⟨by split <;> split <;> omega, fun equal => ?_⟩
      left; apply exact; rw [successor]; split at equal <;> split at equal <;> omega

set_option exponentiation.threshold 2100 in
/-- The threshold of the infinity, `2^1024 - 2^970`, times `2^1074`, is
`2^54 - 1` steps of `2^2044`. -/
theorem threshold_scaled (denominator : Nat) :
    denominator * (2 ^ 1024 - 2 ^ 970) * 2 ^ 1074 = (2 ^ 54 - 1) * (denominator * 2 ^ 2044) := by
  have split : (2 : Nat) ^ 1024 = 2 ^ 54 * 2 ^ 970 := by rw [← Nat.pow_add]
  have joined : (2 : Nat) ^ 2044 = 2 ^ 970 * 2 ^ 1074 := by rw [← Nat.pow_add]
  rw [split, joined]
  generalize (2 : Nat) ^ 970 = low
  generalize (2 : Nat) ^ 1074 = scale
  generalize (2 : Nat) ^ 54 = factor
  rw [show factor * low - low = (factor - 1) * low by rw [Nat.sub_mul, Nat.one_mul]]
  ac_rfl

set_option exponentiation.threshold 2100 in
/-- The grid's step against `denominator × 2^2044`, the step at which the
largest finite numbers lie. -/
theorem step_against {denominator units : Nat} :
    (2046 ≤ units → 4 * (denominator * 2 ^ 2044) ≤ denominator * 2 ^ units) ∧
      (units = 2045 → denominator * 2 ^ units = 2 * (denominator * 2 ^ 2044)) ∧
      (units ≤ 2044 → denominator * 2 ^ units ≤ denominator * 2 ^ 2044) := by
  refine ⟨fun large => ?_, fun equal => ?_, fun small => ?_⟩
  · rw [show units = 2044 + (units - 2044) by omega, Nat.pow_add]
    have four : 4 ≤ 2 ^ (units - 2044) :=
      Nat.pow_le_pow_right (n := 2) (by decide) (show 2 ≤ units - 2044 by omega)
    generalize (2 : Nat) ^ 2044 = big
    generalize (2 : Nat) ^ (units - 2044) = rest at four
    calc 4 * (denominator * big) ≤ rest * (denominator * big) := Nat.mul_le_mul_right _ four
      _ = denominator * (big * rest) := by ac_rfl
  · subst equal
    rw [Nat.pow_succ 2 2044]
    generalize (2 : Nat) ^ 2044 = big
    ac_rfl
  · exact Nat.mul_le_mul_left _ (Nat.pow_le_pow_right (by decide) small)

/-- The rounded significand reaches the infinity exactly where the value
is at least `2^1024 - 2^970`, halfway past the largest finite number:
at the largest finite numbers' step a quotient of `2^53 - 1` rounding up
is the value at or past that halfway point, and every larger step's
quotient, of 53 bits, already is. -/
theorem overflow_iff {numerator denominator quotient remainder units rounded : Nat}
    (value : numerator * 2 ^ 1074 = quotient * (denominator * 2 ^ units) + remainder)
    (below : remainder < denominator * 2 ^ units) (small : quotient < 2 ^ 53)
    (grid : units = 0 ∨ 2 ^ 52 ≤ quotient)
    (rounds : RoundsTo quotient remainder (denominator * 2 ^ units) rounded) :
    ((rounded = 2 ^ 53 ∧ 2045 ≤ units) ∨ (rounded ≠ 2 ^ 53 ∧ 2 ^ 52 ≤ rounded ∧ 2046 ≤ units)) ↔
      denominator * (2 ^ 1024 - 2 ^ 970) ≤ numerator := by
  have scaled : denominator * (2 ^ 1024 - 2 ^ 970) ≤ numerator ↔
      denominator * (2 ^ 1024 - 2 ^ 970) * 2 ^ 1074 ≤ numerator * 2 ^ 1074 :=
    (Nat.mul_le_mul_right_iff (two_pow_pos 1074)).symm
  rw [scaled, threshold_scaled, value]
  clear scaled value
  obtain ⟨large, middle, low⟩ := step_against (denominator := denominator) (units := units)
  generalize denominator * 2 ^ 2044 = unit at *
  generalize denominator * 2 ^ units = step at *
  unfold RoundsTo at rounds
  have successor : (quotient + 1) * step = quotient * step + step := Nat.succ_mul _ _
  by_cases top : 2046 ≤ units
  · have atLeast : 2 ^ 52 * step ≤ quotient * step := Nat.mul_le_mul_right _ (by omega)
    have := large top
    omega
  · by_cases edge : units = 2045
    · have stepIs := middle edge
      by_cases largest : quotient = 2 ^ 53 - 1
      · have productIs : quotient * step = (2 ^ 53 - 1) * step := by rw [largest]
        omega
      · have atMost : quotient * step ≤ (2 ^ 53 - 2) * step := Nat.mul_le_mul_right _ (by omega)
        omega
    · have stepIs := low (by omega)
      have atMost : quotient * step ≤ (2 ^ 53 - 1) * step := Nat.mul_le_mul_right _ (by omega)
      omega

/-- `roundQuotient`'s decision on the remainder, read against the divisor
both scaled alike, is `RoundsTo`'s. -/
theorem roundsTo_scaled (quotient remainder divisor : Nat) {scale : Nat} (scalePositive : 0 < scale) :
    RoundsTo quotient (remainder * scale) (divisor * scale)
      (if 2 * remainder > divisor ∨ (2 * remainder = divisor ∧ quotient % 2 = 1) then quotient + 1
        else quotient) := by
  have twice : 2 * (remainder * scale) = (2 * remainder) * scale := (Nat.mul_assoc _ _ _).symm
  have below : 2 * remainder < divisor → 2 * (remainder * scale) < divisor * scale := fun less => by
    rw [twice]; exact Nat.mul_lt_mul_of_pos_right less scalePositive
  have above : divisor < 2 * remainder → divisor * scale < 2 * (remainder * scale) := fun less => by
    rw [twice]; exact Nat.mul_lt_mul_of_pos_right less scalePositive
  have equal : 2 * remainder = divisor → 2 * (remainder * scale) = divisor * scale := fun same => by
    rw [twice, same]
  unfold RoundsTo
  split
  · right
    refine ⟨rfl, ?_⟩
    omega
  · left
    refine ⟨rfl, ?_⟩
    omega

/-- The bits `bits` are the binary64 number nearest `numerator /
denominator` (`r[semantics.literal.float]`): the infinity exactly where
the value is at least `2^1024 - 2^970`, halfway between the largest
finite number and 2^1024 (`r[semantics.literal.float.range]`), and
otherwise a finite number no farther from the value than any other
finite number, a finite number as near being the same value or the
answer's significand even (`r[semantics.literal.float.tie]`). Values are
compared in units of 2^-1074 (`unitsOf`), the distance scaled by
`denominator × 2^1074` (`distance`). -/
-- spec: semantics.literal.float
-- spec: semantics.literal.float.tie
-- spec: semantics.literal.float.range
structure IsNearest (numerator denominator bits : Nat) : Prop where
  infinite_iff : bits = infinityBits ↔ denominator * (2 ^ 1024 - 2 ^ 970) ≤ numerator
  finite : bits ≠ infinityBits → bits < infinityBits
  nearest : bits ≠ infinityBits → ∀ other, other < infinityBits →
    distance numerator denominator (unitsOf bits) ≤ distance numerator denominator (unitsOf other)
  tie : bits ≠ infinityBits → ∀ other, other < infinityBits →
    distance numerator denominator (unitsOf other) = distance numerator denominator (unitsOf bits) →
      unitsOf other = unitsOf bits ∨ bits % 2 = 0

/-- The bits an encoding of a rounded grid point answers are the nearest
binary64 number, given where they are the infinity and what they are
otherwise. -/
theorem isNearest_of_grid {numerator denominator bits rounded units : Nat} {condition : Prop}
    (infinite : bits = infinityBits ↔ condition)
    (threshold : condition ↔ denominator * (2 ^ 1024 - 2 ^ 970) ≤ numerator)
    (finite : ¬ condition →
      bits < infinityBits ∧ unitsOf bits = rounded * 2 ^ units ∧ bits % 2 = rounded % 2)
    (closest : ∀ other : Nat,
      distance numerator denominator (rounded * 2 ^ units) ≤
          distance numerator denominator (unitsOf other) ∧
        (distance numerator denominator (unitsOf other) =
            distance numerator denominator (rounded * 2 ^ units) →
          unitsOf other = rounded * 2 ^ units ∨ rounded % 2 = 0)) :
    IsNearest numerator denominator bits := by
  have facts : bits ≠ infinityBits →
      bits < infinityBits ∧ unitsOf bits = rounded * 2 ^ units ∧ bits % 2 = rounded % 2 :=
    fun notInfinite => finite (fun holds => notInfinite (infinite.mpr holds))
  refine ⟨infinite.trans threshold, fun notInfinite => (facts notInfinite).1, ?_, ?_⟩
  · intro notInfinite other _
    rw [(facts notInfinite).2.1]
    exact (closest other).1
  · intro notInfinite other _ equal
    obtain ⟨_, unitsIs, parity⟩ := facts notInfinite
    rw [unitsIs] at equal ⊢
    rw [parity]
    exact (closest other).2 equal

/-- `roundQuotient` answers the binary64 number nearest a positive
quotient (`r[semantics.literal.float]`, `r[semantics.literal.float.tie]`,
`r[semantics.literal.float.range]`). -/
-- spec: semantics.literal.float
-- spec: semantics.literal.float.tie
-- spec: semantics.literal.float.range
theorem roundQuotient_isNearest {numerator denominator : Nat} (numeratorPositive : 0 < numerator)
    (positive : 0 < denominator) :
    IsNearest numerator denominator (roundQuotient numerator denominator) := by
  obtain ⟨atLeast, small, grid⟩ := roundingShift_facts numeratorPositive positive
  obtain ⟨scale, scalePositive, value, step, below⟩ :=
    scaledDivision_remainder (numerator := numerator) positive atLeast
  unfold roundQuotient
  dsimp only
  generalize roundingShift numerator denominator = shift at *
  generalize scaledDivision numerator denominator shift = division at *
  obtain ⟨quotient, remainder, divisor⟩ := division
  dsimp only at *
  obtain ⟨units, unitsIs⟩ : ∃ units : Nat, (shift + 1074).toNat = units := ⟨_, rfl⟩
  have shiftIs : shift = (units : Int) - 1074 := by omega
  rw [unitsIs] at value step
  subst shiftIs
  have gridUnits : units = 0 ∨ 2 ^ 52 ≤ quotient := by omega
  have rounds := roundsTo_scaled quotient remainder divisor scalePositive
  rw [← step] at rounds
  have scaledBelow : remainder * scale < denominator * 2 ^ units := by
    rw [step]; exact Nat.mul_lt_mul_of_pos_right below scalePositive
  generalize (if 2 * remainder > divisor ∨ (2 * remainder = divisor ∧ quotient % 2 = 1) then
    quotient + 1 else quotient) = rounded at rounds ⊢
  have closest := fun other =>
    grid_nearest (rounded := rounded) other positive value scaledBelow gridUnits rounds
  have overflow := overflow_iff value scaledBelow small gridUnits rounds
  have roundedRange : quotient ≤ rounded ∧ rounded ≤ quotient + 1 := by
    unfold RoundsTo at rounds; omega
  split
  · rename_i carried
    have exponentIs : (units : Int) - 1074 + 1 = ((units + 1 : Nat) : Int) - 1074 := by omega
    rw [exponentIs]
    obtain ⟨infinite, finite⟩ := encode_facts (significand := 2 ^ 52) (units := units + 1)
      (by omega) (Or.inr (Nat.le_refl _))
    refine isNearest_of_grid (rounded := rounded) (units := units)
      (condition := 2045 ≤ units) ?_ ?_ ?_ closest
    · rw [infinite]; omega
    · rw [← overflow]; omega
    · intro notOverflow
      obtain ⟨isFinite, unitsAre, parity⟩ := finite (by omega)
      refine ⟨isFinite, ?_, ?_⟩
      · rw [unitsAre, carried]
        calc 2 ^ 52 * 2 ^ (units + 1) = 2 ^ (52 + (units + 1)) := (Nat.pow_add _ _ _).symm
          _ = 2 ^ (53 + units) := congrArg (2 ^ ·) (by omega)
          _ = 2 ^ 53 * 2 ^ units := Nat.pow_add _ _ _
      · rw [parity, carried]
  · rename_i notCarried
    have roundedSmall : rounded < 2 ^ 53 := by omega
    have roundedGrid : units = 0 ∨ 2 ^ 52 ≤ rounded := by omega
    obtain ⟨infinite, finite⟩ := encode_facts roundedSmall roundedGrid
    refine isNearest_of_grid (rounded := rounded) (units := units)
      (condition := 2 ^ 52 ≤ rounded ∧ 2046 ≤ units) infinite ?_ finite closest
    rw [← overflow]
    constructor
    · intro holds; exact Or.inr ⟨notCarried, holds⟩
    · intro holds; rcases holds with ⟨carried, _⟩ | holds
      · exact absurd carried notCarried
      · exact holds.2

set_option exponentiation.threshold 2100 in
/-- The infinity's threshold is positive. -/
theorem threshold_positive : 0 < 2 ^ 1024 - 2 ^ 970 :=
  Nat.sub_pos_of_lt (two_pow_lt_iff.mpr (by decide))

/-- Zero is the binary64 number nearest a value below half the smallest
subnormal, 2^-1075, and the only one that near: every other finite
number is at least 2^-1074 away from zero. -/
theorem isNearest_zero {numerator denominator : Nat}
    (tiny : 2 * (numerator * 2 ^ 1074) < denominator) :
    IsNearest numerator denominator 0 := by
  have zeroUnits : unitsOf 0 = 0 := by unfold unitsOf; simp
  have threshold := threshold_positive
  have notInfinite : ¬ denominator * (2 ^ 1024 - 2 ^ 970) ≤ numerator := by
    have := Nat.le_mul_of_pos_right denominator threshold
    have := Nat.le_mul_of_pos_right numerator (two_pow_pos 1074)
    omega
  have far : ∀ other : Nat, unitsOf other ≠ 0 →
      denominator ≤ denominator * unitsOf other := fun other nonzero =>
    Nat.le_mul_of_pos_right _ (Nat.pos_of_ne_zero nonzero)
  refine ⟨⟨fun isInfinite => absurd isInfinite (by unfold infinityBits; omega),
      fun holds => absurd holds notInfinite⟩, fun _ => by unfold infinityBits; omega, ?_, ?_⟩
  · intro _ other _
    unfold distance
    rw [zeroUnits]
    by_cases zero : unitsOf other = 0
    · rw [zero]
      exact Nat.le_refl _
    · have := far other zero
      generalize numerator * 2 ^ 1074 = scaled at *
      generalize denominator * unitsOf other = point at *
      simp only [Nat.mul_zero, Nat.zero_le, ite_true]
      split <;> omega
  · intro _ other _ equal
    left
    rw [zeroUnits] at equal ⊢
    by_cases zero : unitsOf other = 0
    · exact zero
    · have := far other zero
      unfold distance at equal
      generalize numerator * 2 ^ 1074 = scaled at *
      generalize denominator * unitsOf other = point at *
      simp only [Nat.mul_zero, Nat.zero_le, ite_true] at equal
      split at equal <;> omega

/-- A positive number lies between two powers of two a bit apart. -/
theorem log2_bounds {value : Nat} (positive : 0 < value) :
    2 ^ value.log2 ≤ value ∧ value < 2 ^ (value.log2 + 1) :=
  ⟨Nat.log2_self_le (Nat.pos_iff_ne_zero.mp positive), Nat.lt_log2_self⟩

/-- Ten to a power is at least two to three times it. -/
theorem eight_le_ten (exponent : Nat) : 2 ^ (3 * exponent) ≤ 10 ^ exponent := by
  rw [Nat.pow_mul]
  exact Nat.pow_le_pow_left (by decide) exponent

set_option exponentiation.threshold 2100 in
/-- `nearestMagnitude` answers the binary64 number nearest an exact
number's magnitude (`r[semantics.literal.float]`,
`r[semantics.literal.float.tie]`, `r[semantics.literal.float.range]`):
its two early answers, the infinity and zero, are the nearest where it
gives them, told by the bit counts alone, and every other is
`roundQuotient`'s. -/
-- spec: semantics.literal.float
-- spec: semantics.literal.float.tie
-- spec: semantics.literal.float.range
theorem nearestMagnitude_isNearest (value : ExactNumber) (radixPositive : 0 < value.radix) :
    IsNearest value.numerator value.denominator (nearestMagnitude value) := by
  have radixPowerPositive : 0 < value.radix ^ value.scale := Nat.pow_pos radixPositive
  have denominatorPositive : 0 < value.denominator := by
    unfold ExactNumber.denominator
    split
    · exact radixPowerPositive
    · exact Nat.mul_pos radixPowerPositive (Nat.pow_pos (by decide))
  unfold nearestMagnitude
  by_cases zero : value.significand = 0
  · simp only [zero, ite_true]
    apply isNearest_zero
    have : value.numerator = 0 := by
      unfold ExactNumber.numerator; rw [zero]; simp
    rw [this]
    omega
  simp only [zero, ite_false]
  have significandPositive := Nat.pos_of_ne_zero zero
  obtain ⟨significandLow, significandHigh⟩ := log2_bounds significandPositive
  obtain ⟨radixLow, radixHigh⟩ := log2_bounds radixPowerPositive
  rw [bitLength_of_pos significandPositive, bitLength_of_pos radixPowerPositive]
  generalize value.significand.log2 = significandLog at *
  generalize (value.radix ^ value.scale).log2 = radixLog at *
  split
  · rename_i large
    have isInfinite : value.denominator * (2 ^ 1024 - 2 ^ 970) ≤ value.numerator := by
      obtain ⟨up, upIs⟩ : ∃ up : Nat, value.exponent = up := ⟨value.exponent.toNat, by omega⟩
      have exponentBits : radixLog + 1025 ≤ significandLog + 3 * up := by omega
      unfold ExactNumber.denominator ExactNumber.numerator
      simp only [large.1, ite_true]
      rw [upIs, Int.toNat_natCast]
      calc value.radix ^ value.scale * (2 ^ 1024 - 2 ^ 970)
          ≤ value.radix ^ value.scale * 2 ^ 1024 := Nat.mul_le_mul_left _ (Nat.sub_le _ _)
        _ ≤ 2 ^ (radixLog + 1) * 2 ^ 1024 := Nat.mul_le_mul_right _ (Nat.le_of_lt radixHigh)
        _ = 2 ^ (radixLog + 1025) := by rw [← Nat.pow_add]
        _ ≤ 2 ^ (significandLog + 3 * up) := Nat.pow_le_pow_right (by decide) exponentBits
        _ = 2 ^ significandLog * 2 ^ (3 * up) := Nat.pow_add _ _ _
        _ ≤ value.significand * 10 ^ up :=
            Nat.mul_le_mul significandLow (eight_le_ten up)
    exact ⟨iff_of_true rfl isInfinite, fun notInfinite => absurd rfl notInfinite,
      fun notInfinite => absurd rfl notInfinite, fun notInfinite => absurd rfl notInfinite⟩
  · split
    · rename_i _ small
      apply isNearest_zero
      obtain ⟨down, downIs⟩ : ∃ down : Nat, value.exponent = -((down : Nat) : Int) :=
        ⟨(-value.exponent).toNat, by omega⟩
      have exponentBits : significandLog + 1076 ≤ radixLog + 3 * down := by omega
      have negative : ¬ 0 ≤ value.exponent := by omega
      unfold ExactNumber.denominator ExactNumber.numerator
      simp only [negative, ite_false]
      rw [downIs, Int.neg_neg, Int.toNat_natCast]
      calc 2 * (value.significand * 2 ^ 1074)
          < 2 * (2 ^ (significandLog + 1) * 2 ^ 1074) :=
            Nat.mul_lt_mul_of_pos_left (Nat.mul_lt_mul_of_pos_right significandHigh
              (two_pow_pos _)) (by decide)
        _ = 2 ^ (significandLog + 1076) := by
            rw [← Nat.pow_add, ← Nat.pow_succ']
        _ ≤ 2 ^ (radixLog + 3 * down) := Nat.pow_le_pow_right (by decide) exponentBits
        _ = 2 ^ radixLog * 2 ^ (3 * down) := Nat.pow_add _ _ _
        _ ≤ value.radix ^ value.scale * 10 ^ down :=
            Nat.mul_le_mul radixLow (eight_le_ten down)
    · apply roundQuotient_isNearest _ denominatorPositive
      unfold ExactNumber.numerator
      split
      · exact Nat.mul_pos significandPositive (Nat.pow_pos (by decide))
      · exact significandPositive

/-- `nearestBinary64` answers the binary64 number nearest an exact
number's magnitude with the number's sign (`r[semantics.literal.float]`,
`r[semantics.literal.float.tie]`, `r[semantics.literal.float.range]`):
below the sign bit its bits are the nearest, and the sign bit is set
exactly for a negative number, `-0.0` included. -/
-- spec: semantics.literal.float
-- spec: semantics.literal.float.tie
-- spec: semantics.literal.float.range
theorem nearestBinary64_isNearest (value : ExactNumber) (radixPositive : 0 < value.radix) :
    IsNearest value.numerator value.denominator (nearestBinary64 value % signBit) ∧
      (nearestBinary64 value / signBit = 1 ↔ value.negative = true) := by
  have nearest := nearestMagnitude_isNearest value radixPositive
  have bounded : nearestMagnitude value < signBit := by
    have atMost : nearestMagnitude value ≤ infinityBits := by
      by_cases isInfinite : nearestMagnitude value = infinityBits
      · exact Nat.le_of_eq isInfinite
      · exact Nat.le_of_lt (nearest.finite isInfinite)
    unfold infinityBits signBit at *
    omega
  unfold nearestBinary64
  cases value.negative
  · simp only [Bool.false_eq_true, ite_false, Nat.mod_eq_of_lt bounded, nearest, true_and]
    rw [Nat.div_eq_of_lt bounded]
    simp
  · simp only [ite_true, Nat.add_mod_right, Nat.mod_eq_of_lt bounded, nearest, true_and]
    unfold signBit at *
    rw [Nat.add_div_right _ (two_pow_pos 63), Nat.div_eq_of_lt bounded]
    simp

end FormalModel.Grammar
