// Adapted from num-bigint (https://github.com/rust-num/num-bigint), commit
// 41f0b035d12971c5c7f7501917e31f0f6439c26c, src/biguint/convert.rs.
// Copyright (c) 2014 The Rust Project Developers. MIT licence; see
// THIRD-PARTY-NOTICES.md at the repository root. Changed for ns-next: names
// written out, `BigUint` replaced by digit slices, no `unsafe`; a long text
// read by halves (`from_radix_digits`) and a power-of-two radix written
// from the bits (`to_power_of_two_radix`).

//! Conversions of a magnitude to and from radix text and to `f64`.

use super::addition::{add_in_place, add_magnitudes};
use super::division::divide_by_digit;
use super::multiplication::{multiply_magnitudes, multiply_with_carry};
use super::trim_zero_top_digits;

/// Up to this many radix digits a text is read a digit's worth at a time,
/// in time quadratic in its length; a longer one is split in halves, read
/// in time proportional to a multiplication of its length times its
/// logarithm. Below it the chunks are quicker than the splits'
/// multiplications.
const DIVIDE_AND_CONQUER_DIGITS: usize = 1024;

/// For every radix from 2 to 36, the largest power of it that fits one digit
/// and its exponent, so that conversions work a digit's worth of radix
/// digits at a time. Index by radix; entries 0 and 1 are unused.
const RADIX_BASES: [(u64, usize); 37] = radix_bases();

const fn radix_bases() -> [(u64, usize); 37] {
    let mut bases = [(0, 0); 37];
    let mut index: usize = 2;
    while index <= 36 {
        let radix = index as u64;
        let mut power = 1;
        let mut base = radix;
        while let Some(next) = base.checked_mul(radix) {
            base = next;
            power += 1;
        }
        bases[index] = (base, power);
        index += 1;
    }
    bases
}

/// The magnitude as decimal digits, most significant first, with no sign;
/// `"0"` for zero.
pub(super) fn to_decimal(magnitude: &[u64]) -> String {
    to_radix(magnitude, 10)
}

/// The lowest digit of `value` in `radix`, 2 to 36, as a number.
fn radix_digit(value: u64, radix: u64) -> u8 {
    u8::try_from(value % radix).expect("internal: a remainder modulo a radix of at most 36")
}

/// The character of a digit's value below 36, upper case.
fn digit_character(digit: u8) -> char {
    char::from(if digit < 10 {
        b'0' + digit
    } else {
        b'A' + digit - 10
    })
}

/// The magnitude's digits in `radix` (2 to 36), upper case, most significant
/// first, with no sign; `"0"` for zero.
///
/// A power-of-two radix takes its digits from the bits, in time linear in
/// the magnitude's length (`to_power_of_two_radix`). Any other divides by
/// the radix's largest power that fits a digit (num-bigint's small path)
/// and writes out each remainder's digits, in time quadratic in it; its
/// divide-and-conquer path for very long numbers is not taken.
pub(super) fn to_radix(magnitude: &[u64], radix: u32) -> String {
    debug_assert!((2..=36).contains(&radix));
    if magnitude.is_empty() {
        return String::from("0");
    }
    if radix.is_power_of_two() {
        return to_power_of_two_radix(magnitude, radix.trailing_zeros());
    }
    to_radix_by_division(magnitude, radix)
}

/// A non-empty magnitude's digits in `radix`, by repeated division.
fn to_radix_by_division(magnitude: &[u64], radix: u32) -> String {
    let (base, power) = RADIX_BASES[radix as usize];
    let radix = u64::from(radix);

    // Least significant first, reversed at the end.
    let mut digits: Vec<u8> = Vec::new();
    let mut rest = magnitude.to_vec();
    while rest.len() > 1 {
        let (quotient, mut remainder) = divide_by_digit(&rest, base);
        for _ in 0..power {
            digits.push(radix_digit(remainder, radix));
            remainder /= radix;
        }
        rest = quotient;
    }

    let mut remainder = rest[0];
    while remainder != 0 {
        digits.push(radix_digit(remainder, radix));
        remainder /= radix;
    }

    // A non-empty magnitude has a non-zero top digit, and its last division
    // leaves a non-zero single digit, so no leading zeros need trimming.
    digits
        .iter()
        .rev()
        .map(|&digit| digit_character(digit))
        .collect()
}

/// A non-empty magnitude's digits in the radix `2^bits_per_digit`, upper
/// case, most significant first: each digit is `bits_per_digit` of its
/// bits, read where they stand, so that the text takes time linear in
/// the magnitude's length.
fn to_power_of_two_radix(magnitude: &[u64], bits_per_digit: u32) -> String {
    let digit_bits = u64::from(u64::BITS);
    let width = u64::from(bits_per_digit);
    let count = bit_length(magnitude).div_ceil(width);
    let mask = (1_u64 << bits_per_digit) - 1;
    (0..count)
        .rev()
        .map(|index| {
            let position = index * width;
            let digit_index = usize::try_from(position / digit_bits)
                .expect("internal: a digit's index fits a usize");
            let offset = position % digit_bits;
            let mut value = magnitude[digit_index] >> offset;
            if offset + width > digit_bits
                && let Some(&next) = magnitude.get(digit_index + 1)
            {
                value |= next << (digit_bits - offset);
            }
            digit_character(u8::try_from(value & mask).expect("internal: a digit below the radix"))
        })
        .collect()
}

/// The magnitude written by `digits`, most significant first, each already a
/// value below `radix`, trimmed. The digits must not be empty.
///
/// A text longer than `DIVIDE_AND_CONQUER_DIGITS` is split where its low
/// part is the radix to a power of two times a digit's worth, each half
/// read so and the high one multiplied by that power, the powers squared
/// once, so that a long literal -- a mebibyte of digits is a valid one --
/// is read in time near its multiplication's, not quadratic in its
/// length.
pub(super) fn from_radix_digits(digits: &[u8], radix: u32) -> Vec<u64> {
    debug_assert!(!digits.is_empty());
    debug_assert!((2..=36).contains(&radix));
    debug_assert!(digits.iter().all(|&digit| u32::from(digit) < radix));
    if digits.len() <= DIVIDE_AND_CONQUER_DIGITS {
        return from_radix_digits_by_chunks(digits, radix);
    }
    let (base, power) = RADIX_BASES[radix as usize];
    // `powers[level]` is the radix to `power × 2^level`.
    let mut powers = vec![vec![base]];
    while power << powers.len() < digits.len() {
        let last = powers.last().expect("internal: the first power");
        let square = multiply_magnitudes(last, last);
        powers.push(square);
    }
    from_radix_digits_by_halves(digits, radix, &powers, power)
}

/// `digits` read by halves: the low part is the last `power × 2^level`
/// digits for the largest level that leaves the high part non-empty.
fn from_radix_digits_by_halves(
    digits: &[u8],
    radix: u32,
    powers: &[Vec<u64>],
    power: usize,
) -> Vec<u64> {
    if digits.len() <= DIVIDE_AND_CONQUER_DIGITS {
        return from_radix_digits_by_chunks(digits, radix);
    }
    let level = (0..powers.len())
        .rev()
        .find(|&level| power << level < digits.len())
        .expect("internal: a text longer than a chunk splits at level 0");
    let (high_digits, low_digits) = digits.split_at(digits.len() - (power << level));
    let high = from_radix_digits_by_halves(high_digits, radix, powers, power);
    let low = from_radix_digits_by_halves(low_digits, radix, powers, power);
    add_magnitudes(&multiply_magnitudes(&high, &powers[level]), &low)
}

/// num-bigint's `from_radix_digits_be`: the digits are taken a digit's worth
/// at a time, and the magnitude so far is multiplied by the radix's largest
/// power that fits a digit and the chunk added in, in time quadratic in the
/// text's length.
fn from_radix_digits_by_chunks(digits: &[u8], radix: u32) -> Vec<u64> {
    let (base, power) = RADIX_BASES[radix as usize];
    let radix = u64::from(radix);

    // Each radix digit carries at most `log2(radix)` bits.
    let bits_per_digit = u64::BITS - radix.leading_zeros();
    let capacity = digits.len() * bits_per_digit as usize / u64::BITS as usize + 1;
    let mut magnitude = Vec::with_capacity(capacity);

    let chunk_value = |chunk: &[u8]| {
        chunk.iter().fold(0, |accumulator, &digit| {
            accumulator * radix + u64::from(digit)
        })
    };

    // The first chunk takes the digits left over from whole chunks, so
    // every later one is a full `power` digits.
    let leading = match digits.len() % power {
        0 => power,
        partial => partial,
    };
    let (head, tail) = digits.split_at(leading);
    magnitude.push(chunk_value(head));

    for chunk in tail.chunks(power) {
        if magnitude.last() != Some(&0) {
            magnitude.push(0);
        }

        let mut carry = 0;
        for digit in magnitude.iter_mut() {
            *digit = multiply_with_carry(*digit, base, &mut carry);
        }
        debug_assert!(carry == 0);

        add_in_place(&mut magnitude, &[chunk_value(chunk)]);
    }

    trim_zero_top_digits(&mut magnitude);
    magnitude
}

/// The magnitude's number of significant bits.
fn bit_length(magnitude: &[u64]) -> u64 {
    match magnitude.last() {
        Some(&top) => {
            magnitude.len() as u64 * u64::from(u64::BITS) - u64::from(top.leading_zeros())
        }
        None => 0,
    }
}

/// The magnitude's top 64 significant bits, rounded to odd: when any bit
/// below them is set, the lowest bit is set too. A second rounding of the
/// answer to nearest-ties-to-even then rounds exactly as rounding the whole
/// magnitude once would, since the odd bit breaks every false tie.
fn high_bits_to_u64(magnitude: &[u64]) -> u64 {
    match magnitude {
        [] => 0,
        [digit] => *digit,
        _ => {
            let mut bits = bit_length(magnitude);
            let mut high_bits = 0_u64;
            let mut high_bits_length = 0;

            for &digit in magnitude.iter().rev() {
                let digit_bits = (bits - 1) % u64::from(u64::BITS) + 1;
                let bits_wanted = Ord::min(64 - high_bits_length, digit_bits);

                if bits_wanted != 0 {
                    if bits_wanted != 64 {
                        high_bits <<= bits_wanted;
                    }
                    high_bits |= digit >> (digit_bits - bits_wanted);
                }

                if digit_bits - bits_wanted != 0 {
                    let dropped_bits = u32::try_from(digit_bits - bits_wanted)
                        .expect("internal: at most a digit's 64 bits are dropped");
                    let dropped = digit << (64 - dropped_bits);
                    high_bits |= u64::from(dropped != 0);
                }

                high_bits_length += bits_wanted;
                bits -= bits_wanted;
            }

            high_bits
        }
    }
}

/// The `f64` nearest the magnitude, ties to even; infinite beyond `f64::MAX`.
pub(super) fn to_f64(magnitude: &[u64]) -> f64 {
    let mantissa = high_bits_to_u64(magnitude);
    let exponent = bit_length(magnitude) - u64::from(u64::BITS - mantissa.leading_zeros());

    // A non-zero exponent means the mantissa holds a full 64 bits, so the
    // value is at least `2^(exponent + 63)`: from exponent 1024 on, beyond
    // every finite double.
    if exponent >= 1024 {
        return f64::INFINITY;
    }
    // `mantissa as f64` is the one rounding; scaling by a power of two is
    // exact, or overflows to infinity, which is the right answer then.
    let scale = f64::from_bits((1023 + exponent) << 52);
    mantissa as f64 * scale
}

#[cfg(test)]
mod tests {
    use super::{
        DIVIDE_AND_CONQUER_DIGITS, from_radix_digits, from_radix_digits_by_chunks, to_radix,
        to_radix_by_division,
    };

    /// A deterministic spread of digits below `radix`, leading zeros among
    /// them.
    fn digits_of(radix: u32, length: usize, seed: u64) -> Vec<u8> {
        let mut state = seed | 1;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                u8::try_from(state % u64::from(radix)).expect("a digit below 36")
            })
            .collect()
    }

    /// A text read by halves is the text read a digit's worth at a time,
    /// in every radix, at lengths around every split and with leading
    /// zeros, so that the faster reading changes no literal's value.
    #[test]
    fn a_long_text_read_by_halves_is_the_text_read_by_chunks() {
        for radix in 2..=36 {
            for length in [
                DIVIDE_AND_CONQUER_DIGITS + 1,
                2 * DIVIDE_AND_CONQUER_DIGITS + 7,
                5 * DIVIDE_AND_CONQUER_DIGITS + 3,
            ] {
                let mut digits = digits_of(radix, length, u64::from(radix) * 7919 + length as u64);
                assert_eq!(
                    from_radix_digits(&digits, radix),
                    from_radix_digits_by_chunks(&digits, radix),
                    "radix {radix}, {length} digits"
                );
                digits[..DIVIDE_AND_CONQUER_DIGITS].fill(0);
                assert_eq!(
                    from_radix_digits(&digits, radix),
                    from_radix_digits_by_chunks(&digits, radix),
                    "radix {radix}, {length} digits, leading zeros"
                );
            }
        }
    }

    /// A power-of-two radix written from the bits is the text repeated
    /// division writes.
    #[test]
    fn a_power_of_two_radix_written_from_the_bits_is_the_divided_text() {
        for radix in [2, 4, 8, 16, 32] {
            for length in [1, 2, 3, 65, 200] {
                let magnitude =
                    from_radix_digits(&digits_of(radix, length, 31 + length as u64), radix);
                if magnitude.is_empty() {
                    continue;
                }
                assert_eq!(
                    to_radix(&magnitude, radix),
                    to_radix_by_division(&magnitude, radix),
                    "radix {radix}, {length} digits"
                );
            }
        }
    }
}
