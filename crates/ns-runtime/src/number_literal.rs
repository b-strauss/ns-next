//! A number literal's value, read from its text by the one function both
//! the compiler and `ns-next-analyzer dump-syntax` call,
//! [`read_number_literal`], so that the value the formal model's
//! differential run compares is the value a program runs with.
//!
//! An integer is its digits read in its radix (`r[semantics.literal.integer]`).
//! A float is rounded once from its exact value -- its digits, those of its
//! fraction included, read in its radix, over the radix to the number of
//! its fraction's digits, times ten to its exponent
//! (`r[semantics.literal.radix]`) -- to the nearest binary64 number, a tie
//! to the even one, beyond the finite range to an infinity and below the
//! subnormal range to a zero, each of the literal's sign
//! (`r[semantics.literal.float]`, `r[semantics.literal.float.tie]`,
//! `r[semantics.literal.float.range]`). Rounding a radix float digit by
//! digit in `f64`, as this runtime once did, rounds more than once:
//! `16r3e-1` came out `0.30000000000000004` where its value, 3/10, is
//! nearest `0.3`.
//!
//! The rounding divides two exact integers, the numerator and the
//! denominator of the value scaled so that the quotient has the 53 bits of
//! a binary64 significand, and rounds the quotient by its remainder: the
//! quotient is the significand truncated and twice the remainder against
//! the divisor says whether the dropped part is below, at or above half a
//! unit in the last place. That is exact and so correctly rounded by
//! construction -- the "big comparison" every correct conversion falls
//! back to (Clinger, "How to Read Floating Point Numbers Accurately",
//! PLDI 1990, algorithm M) -- at the cost of arbitrary-precision division,
//! which a literal pays once, when its body is compiled. A decimal float's
//! value is the one Rust's `str::parse::<f64>`, itself correctly rounded,
//! answers; a test holds the two to each other.

use std::cmp::Ordering;

use crate::ArbitraryInteger;

/// What a number literal denotes.
#[derive(Debug, Clone, PartialEq)]
pub enum NumberLiteral {
    /// A number with neither a fraction nor an exponent.
    Integer(ArbitraryInteger),
    /// A number with a fraction or an exponent.
    Float(f64),
}

/// The bits of a binary64 significand, its hidden bit included.
const SIGNIFICAND_BITS: i64 = 53;
/// The exponent of a subnormal number's last bit, 2^-1074, the smallest a
/// binary64 number's last bit can have.
const LEAST_EXPONENT: i64 = -1074;
/// The exponent field's bias added to a normal number's last-bit exponent:
/// a number `m × 2^q` with `m` of 53 bits has the field `q + 1075`.
const EXPONENT_FIELD_OFFSET: i64 = 1075;
/// The exponent field of the infinities, one past the largest finite one.
const INFINITE_EXPONENT_FIELD: i64 = 2047;
/// The binary64 exponent at and beyond which a value is no finite number:
/// every value of at least 2^1024 rounds to an infinity.
const OVERFLOW_EXPONENT: i64 = 1024;
/// The exponent below which a value rounds to zero: one under 2^-1075,
/// half the smallest subnormal number, is nearer zero.
const UNDERFLOW_EXPONENT: i64 = -1075;
/// A lower bound of log2(10), which `10^e ≥ 2^(3e)` uses to tell a value
/// beyond either end of the range without computing ten to its exponent.
const BITS_PER_DECIMAL_DIGIT_AT_LEAST: i64 = 3;
/// The binary64 sign bit.
const SIGN_BIT: u64 = 1 << 63;
/// The width of the significand field, the hidden bit left out.
const FRACTION_FIELD_BITS: u32 = 52;

/// The value `text` denotes, a number token's text as `ns-syntax` hands it
/// over: a decimal number with its sign, `-4`, `1.5e-3`, or a radix
/// number, `16rFF`, `16r-1.8e2`, and in NewspeakNext either with `_`
/// between its digits, `1_000`, or an integer after a base prefix,
/// `-0x1F`, read as Newspeak3 spells it
/// (`ns_syntax::lexer::number_in_radix_form`). A number with a fraction
/// or an exponent is a float, any other an integer, as the parser
/// classifies them. Returns a message for a text no parser admits -- a
/// malformed radix, one outside 2 to 36, a digit not of its radix -- and
/// never panics.
pub fn read_number_literal(text: &str) -> Result<NumberLiteral, String> {
    let spelled = ns_syntax::lexer::number_in_radix_form(text);
    let text = spelled.as_ref();
    let parts = NumberParts::read_from(text)?;
    let significand = parts.significand()?;
    if parts.fraction_digits.is_none() && parts.exponent_digits.is_none() {
        return Ok(NumberLiteral::Integer(if parts.negative {
            significand.negated()
        } else {
            significand
        }));
    }
    let scale = parts
        .fraction_digits
        .map_or(0, |digits| digits.len() as u64);
    let exponent = match parts.exponent_digits {
        Some(digits) => ArbitraryInteger::parse(digits, 10)
            .ok_or_else(|| format!("malformed exponent in number literal `{text}`"))?,
        None => ArbitraryInteger::zero(),
    };
    let magnitude = nearest_binary64(&significand, parts.radix, scale, &exponent);
    Ok(NumberLiteral::Float(if parts.negative {
        f64::from_bits(magnitude.to_bits() | SIGN_BIT)
    } else {
        magnitude
    }))
}

/// A number token's text taken apart: a decimal number's sign before its
/// digits, a radix number's after its `r` (`r[lex.number]`,
/// `r[lex.number.radix]`), the radix read in base 10 (Bracha §5.1.1).
/// Only an uppercase letter is an extended digit, so the first `r` ends
/// the radix and the first `e` begins the exponent.
struct NumberParts<'text> {
    negative: bool,
    radix: u32,
    integer_digits: &'text str,
    fraction_digits: Option<&'text str>,
    /// The exponent's digits with its `-`, if it has an exponent.
    exponent_digits: Option<&'text str>,
}

impl<'text> NumberParts<'text> {
    fn read_from(text: &'text str) -> Result<NumberParts<'text>, String> {
        let (leading_minus, unsigned) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (radix, after_radix) = match unsigned.split_once('r') {
            Some((radix_digits, rest)) => {
                let radix: u32 = radix_digits
                    .parse()
                    .map_err(|_| format!("malformed radix in number literal `{text}`"))?;
                if !(2..=36).contains(&radix) {
                    return Err(format!(
                        "radix {radix} out of range in number literal `{text}`: must be 2..36"
                    ));
                }
                (radix, rest)
            }
            None => (10, unsigned),
        };
        // A `-` before the radix negates the whole value and one after the
        // `r` the digits; the lexer writes no number with both.
        let (negative, mantissa) = match after_radix.strip_prefix('-') {
            Some(rest) => (!leading_minus, rest),
            None => (leading_minus, after_radix),
        };
        let (mantissa, exponent_digits) = match mantissa.split_once('e') {
            Some((mantissa, exponent)) => (mantissa, Some(exponent)),
            None => (mantissa, None),
        };
        let (integer_digits, fraction_digits) = match mantissa.split_once('.') {
            Some((integer, fraction)) => (integer, Some(fraction)),
            None => (mantissa, None),
        };
        Ok(NumberParts {
            negative,
            radix,
            integer_digits,
            fraction_digits,
            exponent_digits,
        })
    }

    /// The digits and the fraction's, read in the radix, without a sign.
    fn significand(&self) -> Result<ArbitraryInteger, String> {
        let digits = format!(
            "{}{}",
            self.integer_digits,
            self.fraction_digits.unwrap_or("")
        );
        if digits.starts_with('-') || digits.starts_with('+') {
            return Err(format!("malformed number literal `{digits}`"));
        }
        ArbitraryInteger::parse(&digits, self.radix)
            .ok_or_else(|| format!("malformed number literal `{digits}` (radix {})", self.radix))
    }
}

/// The binary64 number nearest `significand × radix^(-scale) ×
/// 10^exponent`, `significand` not negative, a tie to the even one.
fn nearest_binary64(
    significand: &ArbitraryInteger,
    radix: u32,
    scale: u64,
    exponent: &ArbitraryInteger,
) -> f64 {
    if significand.is_zero() {
        return 0.0;
    }
    let radix_power = power(&ArbitraryInteger::from_u64(u64::from(radix)), scale);
    // 2^(b-1) ≤ significand < 2^b and 2^(c-1) ≤ radix^scale < 2^c bound
    // the value between 2^(b-1-c) × 10^e and 2^(b-c+1) × 10^e, which
    // decides an exponent beyond either end of the range before ten is
    // raised to it.
    let significand_bits = bits_as_i64(significand);
    let radix_power_bits = bits_as_i64(&radix_power);
    let Some(exponent) = exponent.to_i64() else {
        return if exponent.is_negative() {
            0.0
        } else {
            f64::INFINITY
        };
    };
    let least_log = significand_bits - 1 - radix_power_bits;
    let most_log = significand_bits - radix_power_bits + 1;
    if exponent >= 0
        && least_log.saturating_add(exponent.saturating_mul(BITS_PER_DECIMAL_DIGIT_AT_LEAST))
            >= OVERFLOW_EXPONENT
    {
        return f64::INFINITY;
    }
    if exponent < 0
        && most_log.saturating_sub(
            exponent
                .saturating_neg()
                .saturating_mul(BITS_PER_DECIMAL_DIGIT_AT_LEAST),
        ) <= UNDERFLOW_EXPONENT
    {
        return 0.0;
    }
    let ten = ArbitraryInteger::from_u64(10);
    let (numerator, denominator) = if exponent >= 0 {
        (
            significand.multiply(&power(&ten, exponent.unsigned_abs())),
            radix_power,
        )
    } else {
        (
            significand.clone(),
            radix_power.multiply(&power(&ten, exponent.unsigned_abs())),
        )
    };
    round_quotient(&numerator, &denominator)
}

/// The binary64 number nearest `numerator / denominator`, both positive,
/// whose quotient the caller has bounded to the range where an exponent
/// in `i64` suffices.
fn round_quotient(numerator: &ArbitraryInteger, denominator: &ArbitraryInteger) -> f64 {
    // numerator / denominator lies in (2^(n-d-1), 2^(n-d+1)), so scaled by
    // 2^-shift it lies in (2^52, 2^54): its truncation has 53 or 54 bits.
    let mut shift = bits_as_i64(numerator) - bits_as_i64(denominator) - SIGNIFICAND_BITS;
    let mut division = scaled_division(numerator, denominator, shift);
    if bits_as_i64(&division.quotient) > SIGNIFICAND_BITS {
        shift += 1;
        division = scaled_division(numerator, denominator, shift);
    }
    if shift < LEAST_EXPONENT {
        // Below the normal range the last bit stays 2^-1074: the quotient
        // has fewer bits, a subnormal significand.
        shift = LEAST_EXPONENT;
        division = scaled_division(numerator, denominator, shift);
    }
    let mut significand = division
        .quotient
        .to_u64()
        .expect("internal: a scaled quotient of at most 53 bits");
    let twice_remainder = division
        .remainder
        .shift_left(1)
        .expect("internal: a remainder below the divisor doubles");
    let round_up = match twice_remainder.cmp(&division.divisor) {
        Ordering::Greater => true,
        Ordering::Equal => significand % 2 == 1,
        Ordering::Less => false,
    };
    if round_up {
        significand += 1;
        if significand == 1 << SIGNIFICAND_BITS {
            significand = 1 << (SIGNIFICAND_BITS - 1);
            shift += 1;
        }
    }
    if significand < 1 << (SIGNIFICAND_BITS - 1) {
        // A subnormal number, or zero: its field is its significand.
        return f64::from_bits(significand);
    }
    let field = shift + EXPONENT_FIELD_OFFSET;
    if field >= INFINITE_EXPONENT_FIELD {
        return f64::INFINITY;
    }
    let field = u64::try_from(field).expect("internal: a normal number's exponent field");
    f64::from_bits(
        (field << FRACTION_FIELD_BITS) | (significand & ((1 << FRACTION_FIELD_BITS) - 1)),
    )
}

/// `numerator / (denominator × 2^shift)` truncated, its remainder and the
/// divisor it was taken against.
struct ScaledDivision {
    quotient: ArbitraryInteger,
    remainder: ArbitraryInteger,
    divisor: ArbitraryInteger,
}

fn scaled_division(
    numerator: &ArbitraryInteger,
    denominator: &ArbitraryInteger,
    shift: i64,
) -> ScaledDivision {
    let (dividend, divisor) = if shift >= 0 {
        (
            numerator.clone(),
            denominator
                .shift_left(shift.unsigned_abs())
                .expect("internal: a shift bounded by the literal's range"),
        )
    } else {
        (
            numerator
                .shift_left(shift.unsigned_abs())
                .expect("internal: a shift bounded by the literal's range"),
            denominator.clone(),
        )
    };
    let (quotient, remainder) = dividend
        .truncated_divide(&divisor)
        .expect("internal: a positive divisor");
    ScaledDivision {
        quotient,
        remainder,
        divisor,
    }
}

/// `base` to the `exponent`, by squaring.
fn power(base: &ArbitraryInteger, exponent: u64) -> ArbitraryInteger {
    let mut result = ArbitraryInteger::one();
    let mut square = base.clone();
    let mut remaining = exponent;
    while remaining > 0 {
        if remaining % 2 == 1 {
            result = result.multiply(&square);
        }
        remaining /= 2;
        if remaining > 0 {
            square = square.multiply(&square);
        }
    }
    result
}

/// A magnitude's bit count, which a literal's text bounds far below
/// `i64::MAX`.
fn bits_as_i64(value: &ArbitraryInteger) -> i64 {
    i64::try_from(value.bit_length()).expect("internal: a literal's bits fit in i64")
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{NumberLiteral, read_number_literal};
    use crate::ArbitraryInteger;

    fn float(text: &str) -> f64 {
        match read_number_literal(text) {
            Ok(NumberLiteral::Float(value)) => value,
            other => panic!("{text} read as {other:?}"),
        }
    }

    /// A radix float is rounded once, from its exact value: `16r3e-1` is
    /// 3/10, nearest `0.3`, where rounding digit by digit came out one
    /// unit in the last place above it.
    // spec: semantics.literal.radix
    // spec: semantics.literal.float
    #[test]
    fn a_radix_float_is_rounded_once_from_its_exact_value() {
        assert_eq!(float("16r3e-1"), 0.3);
        assert_eq!(float("16r1.8"), 1.5);
        assert_eq!(float("2r1e3"), 1000.0);
        assert_eq!(float("16r1Fe2"), 3100.0);
        assert_eq!(float("16r-1.8"), -1.5);
        assert_eq!(float("2r0.01"), 0.25);
        assert_eq!(float("3r0.1"), 1.0 / 3.0);
        // Each of these came out one unit in the last place off digit by
        // digit; each is its exact value's nearest binary64.
        assert_eq!(float("3r1.2"), 5.0 / 3.0);
        assert_eq!(float("7r1.3e-1"), 1.0 / 7.0);
        assert_eq!(float("3r21e-1"), 0.7);
        assert_eq!(float("2r1.1e-1"), 0.15);
        assert_eq!(float("7r1.1e20"), 1.142857142857143e20);
    }

    /// Every decimal float reads as Rust's correctly rounded parse reads
    /// it: a literal's value changes for no decimal float.
    // spec: semantics.literal.float
    // spec: semantics.literal.float.tie
    // spec: semantics.literal.float.range
    #[test]
    fn a_decimal_float_reads_as_the_correctly_rounded_parse() {
        let mut texts: Vec<String> = [
            "0.0",
            "-0.0",
            "1.5",
            "0.1",
            "0.3",
            "1e3",
            "1.5e-3",
            "9007199254740993.0",
            "9007199254740995.0",
            "1e400",
            "-1e400",
            "1e-400",
            "-1e-400",
            "5e-324",
            "3e-324",
            "2e-324",
            "2.4703282292062327e-324",
            "2.4703282292062328e-324",
            "2.2250738585072011e-308",
            "2.2250738585072012e-308",
            "1.7976931348623157e308",
            "1.7976931348623158e308",
            "1.7976931348623159e308",
            "123456789012345678901234567890.123456789e-10",
            "0.000000000000000000000000000000000000001e38",
            "1e99999999999999999999",
            "1e-99999999999999999999",
        ]
        .iter()
        .map(|text| text.to_string())
        .collect();
        // A deterministic spread of digits, fractions and exponents.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for index in 0..20_000 {
            // Every hundredth text is long enough to be read by halves.
            let digits = if index % 100 == 0 {
                1500 + next() % 1500
            } else {
                1 + next() % 25
            };
            let mut text: String = (0..digits)
                .map(|_| char::from(b'0' + (next() % 10) as u8))
                .collect();
            if digits > 1 && next() % 2 == 0 {
                let point = 1 + next() % (digits - 1);
                text.insert(usize::try_from(point).expect("a small index"), '.');
            }
            let exponent = i64::try_from(next() % 700).unwrap_or(0) - 350;
            text = format!("{text}e{exponent}");
            texts.push(text);
        }
        for text in texts {
            let expected: f64 = text.parse().expect("a Rust float");
            assert_eq!(float(&text).to_bits(), expected.to_bits(), "{text}");
        }
    }

    /// A binary64 number's bits as `significand × 2^exponent`, exactly.
    fn exact(bits: u64) -> (ArbitraryInteger, i64) {
        let field = i64::try_from(bits >> 52).expect("an eleven-bit field");
        let fraction = bits & ((1 << 52) - 1);
        if field == 0 {
            (ArbitraryInteger::from_u64(fraction), -1074)
        } else {
            (
                ArbitraryInteger::from_u64(fraction | (1 << 52)),
                field - 1075,
            )
        }
    }

    /// `base` to the `exponent`, one multiplication a step, apart from
    /// the reader's squaring.
    fn power_by_multiplication(base: u64, exponent: u64) -> ArbitraryInteger {
        let base = ArbitraryInteger::from_u64(base);
        (0..exponent).fold(ArbitraryInteger::one(), |product, _| {
            product.multiply(&base)
        })
    }

    /// `numerator / denominator` against `significand × 2^exponent`.
    fn compare(
        numerator: &ArbitraryInteger,
        denominator: &ArbitraryInteger,
        significand: &ArbitraryInteger,
        exponent: i64,
    ) -> Ordering {
        let shift = exponent.unsigned_abs();
        if exponent >= 0 {
            numerator.cmp(
                &denominator
                    .multiply(significand)
                    .shift_left(shift)
                    .expect("a small shift"),
            )
        } else {
            numerator
                .shift_left(shift)
                .expect("a small shift")
                .cmp(&denominator.multiply(significand))
        }
    }

    /// The midpoint between two binary64 numbers given exactly, exactly.
    fn midpoint(
        low: (ArbitraryInteger, i64),
        high: (ArbitraryInteger, i64),
    ) -> (ArbitraryInteger, i64) {
        let least = low.1.min(high.1);
        let widen = |(significand, exponent): (ArbitraryInteger, i64)| {
            significand
                .shift_left((exponent - least).unsigned_abs())
                .expect("a small shift")
        };
        (widen(low).add(&widen(high)), least - 1)
    }

    /// Whether `value` is the binary64 number nearest the positive
    /// `numerator / denominator` as the rules decide it, checked against
    /// its neighbours by exact comparison alone: at or between the
    /// midpoints to its neighbours, at one only where its significand is
    /// even, the neighbour past the largest finite number being 2^1024,
    /// as IEEE 754's rounding to an infinity has it.
    fn is_nearest(
        numerator: &ArbitraryInteger,
        denominator: &ArbitraryInteger,
        value: f64,
    ) -> bool {
        let bits = value.to_bits();
        let even = bits.is_multiple_of(2);
        let largest = f64::MAX.to_bits();
        let beyond_largest = (ArbitraryInteger::one(), 1024);
        let below = if value.is_infinite() {
            Some(midpoint(exact(largest), beyond_largest.clone()))
        } else if bits == 0 {
            None
        } else {
            Some(midpoint(exact(bits - 1), exact(bits)))
        };
        let above = if value.is_infinite() {
            None
        } else if bits == largest {
            Some(midpoint(exact(bits), beyond_largest))
        } else {
            Some(midpoint(exact(bits), exact(bits + 1)))
        };
        let above_below = below.is_none_or(|(significand, exponent)| {
            match compare(numerator, denominator, &significand, exponent) {
                Ordering::Greater => true,
                Ordering::Equal => even || value.is_infinite(),
                Ordering::Less => false,
            }
        });
        let below_above = above.is_none_or(|(significand, exponent)| {
            match compare(numerator, denominator, &significand, exponent) {
                Ordering::Less => true,
                Ordering::Equal => even,
                Ordering::Greater => false,
            }
        });
        above_below && below_above
    }

    /// Every float of every radix, short and long enough to be read by
    /// halves, reads as the binary64 number its exact value is nearest,
    /// a tie to the even one, beyond the range an infinity and below it a
    /// zero: an oracle of exact comparisons with the neighbours, which
    /// shares nothing with the reader's rounding.
    // spec: semantics.literal.radix
    // spec: semantics.literal.float
    // spec: semantics.literal.float.tie
    // spec: semantics.literal.float.range
    #[test]
    fn every_float_reads_as_the_nearest_binary64_of_its_exact_value() {
        // The oracle refuses a neighbour of the nearest number: a tenth's
        // neighbours, and the largest finite number for 2^1024.
        let one = ArbitraryInteger::one();
        let ten = ArbitraryInteger::from_u64(10);
        assert!(is_nearest(&one, &ten, 0.1));
        assert!(!is_nearest(
            &one,
            &ten,
            f64::from_bits(0.1_f64.to_bits() + 1)
        ));
        assert!(!is_nearest(
            &one,
            &ten,
            f64::from_bits(0.1_f64.to_bits() - 1)
        ));
        let beyond = one.shift_left(1024).expect("a small shift");
        assert!(is_nearest(&beyond, &one, f64::INFINITY));
        assert!(!is_nearest(&beyond, &one, f64::MAX));
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for index in 0..4_000 {
            let radix: u32 = [2, 3, 5, 7, 10, 12, 16, 36][usize::try_from(next() % 8).unwrap_or(0)];
            let length = if index % 200 == 0 {
                1100 + next() % 900
            } else {
                1 + next() % 30
            };
            let digits: String = (0..length)
                .map(|_| {
                    char::from_digit(u32::try_from(next() % u64::from(radix)).unwrap_or(0), radix)
                        .expect("a digit of the radix")
                        .to_ascii_uppercase()
                })
                .collect();
            let fraction_length = next() % (length + 1);
            let split = usize::try_from(length - fraction_length).expect("a small length");
            let (integer_digits, fraction_digits) = digits.split_at(split);
            let integer_digits = if integer_digits.is_empty() {
                "0"
            } else {
                integer_digits
            };
            let exponent = i64::try_from(next() % 800).unwrap_or(0) - 400;
            let mantissa = if fraction_digits.is_empty() {
                integer_digits.to_string()
            } else {
                format!("{integer_digits}.{fraction_digits}")
            };
            let text = if radix == 10 {
                format!("{mantissa}e{exponent}")
            } else {
                format!("{radix}r{mantissa}e{exponent}")
            };
            let significand = ArbitraryInteger::parse(&digits, radix).expect("digits of the radix");
            let value = float(&text);
            if significand.is_zero() {
                assert_eq!(value.to_bits(), 0, "{text}");
                continue;
            }
            let scale = power_by_multiplication(u64::from(radix), fraction_length);
            let ten_power = power_by_multiplication(10, exponent.unsigned_abs());
            let (numerator, denominator) = if exponent >= 0 {
                (significand.multiply(&ten_power), scale)
            } else {
                (significand, scale.multiply(&ten_power))
            };
            assert!(
                is_nearest(&numerator, &denominator, value),
                "{text} read as {value:e}"
            );
        }
    }

    // spec: semantics.literal.integer
    #[test]
    fn an_integer_is_its_digits_in_its_radix() {
        for (text, expected) in [
            ("42", "42"),
            ("-42", "-42"),
            ("16rFF", "255"),
            ("16r-1F", "-31"),
            ("-16rFF", "-255"),
            ("36rZ", "35"),
            ("99999999999999999999", "99999999999999999999"),
        ] {
            let Ok(NumberLiteral::Integer(value)) = read_number_literal(text) else {
                panic!("{text} is an integer")
            };
            assert_eq!(value.to_decimal_string(), expected, "{text}");
        }
    }

    /// NewspeakNext's separators and base prefixes
    /// (`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`) change
    /// no value: a number is its digits without its separators, a prefix
    /// its radix.
    // spec: lex.next.number.separator
    // spec: lex.next.number.prefix
    #[test]
    fn separated_and_prefixed_integers_have_their_values() {
        for (text, expected) in [
            ("1_000", "1000"),
            ("0xFF_FF", "65535"),
            ("-0x1F", "-31"),
            ("0b1010", "10"),
            ("0o17", "15"),
            ("1_6rF_F", "255"),
        ] {
            let Ok(NumberLiteral::Integer(value)) = read_number_literal(text) else {
                panic!("{text} is an integer")
            };
            assert_eq!(value.to_decimal_string(), expected, "{text}");
        }
        assert_eq!(
            read_number_literal("1_000.5"),
            Ok(NumberLiteral::Float(1000.5))
        );
        assert_eq!(read_number_literal("1e1_0"), Ok(NumberLiteral::Float(1e10)));
    }

    #[test]
    fn a_text_no_parser_admits_is_refused_with_a_message() {
        for (text, expected) in [
            ("1rZ", "must be 2..36"),
            ("40rZ", "must be 2..36"),
            ("2r1012", "malformed"),
            ("2r1.2", "malformed"),
        ] {
            let error = read_number_literal(text).expect_err(text);
            assert!(error.contains(expected), "{text}: {error}");
        }
    }
}
