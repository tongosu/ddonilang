use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

use crate::saved_rational::ExactDisplayIntent;

/// The human projection alone may use the occurrence's recorded intention.
/// The legacy presentation still owns exact decimal and size boundaries.
pub fn human_text_with_intent(value: &BigRational, intent: ExactDisplayIntent) -> String {
    if intent == ExactDisplayIntent::Fraction && !value.is_integer() {
        return format!("{}/{}", value.numer(), value.denom());
    }
    human_text(value)
}

/// RD-726 presentation. The ratio itself remains the structured value.
pub fn human_text(value: &BigRational) -> String {
    if value.is_zero() {
        return "0".into();
    }
    let magnitude = value.numer().abs();
    let denominator = value.denom();
    let scientific =
        &magnitude * 1_000_000u32 < *denominator || magnitude >= denominator * 1_000_000_000_000u64;
    let fraction = || if denominator.is_one() {
        value.numer().to_string()
    } else {
        format!("{}/{}", value.numer(), denominator)
    };
    let Some(twos) = denominator
        .trailing_zeros()
        .and_then(|n| u32::try_from(n).ok())
    else {
        return fraction();
    };
    let mut remaining = denominator >> twos;
    let mut fives = 0u32;
    while (&remaining % 5u32).is_zero() {
        remaining /= 5u32;
        fives += 1;
    }
    if !remaining.is_one() {
        return fraction();
    }

    let scale = twos.max(fives);
    if !scientific && scale > 20 {
        return fraction();
    }
    let coefficient = (magnitude << (scale - twos)) * BigInt::from(5).pow(scale - fives);
    let digits = coefficient.to_str_radix(10);
    let sign = if value.is_negative() { "-" } else { "" };

    if scientific {
        let exponent = digits.len() as i128 - i128::from(scale) - 1;
        let significant = digits.trim_end_matches('0');
        if significant.len() > 20 {
            return fraction();
        }
        let (first, rest) = significant.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        let exponent: String = exponent.to_string().chars().map(superscript).collect();
        format!("{sign}{first}{point}{rest}×10{exponent}")
    } else if scale == 0 {
        format!("{sign}{digits}")
    } else {
        let scale = scale as usize;
        if let Some(point) = digits.len().checked_sub(scale).filter(|point| *point > 0) {
            format!("{sign}{}.{}", &digits[..point], &digits[point..])
        } else {
            format!("{sign}0.{}{digits}", "0".repeat(scale - digits.len()))
        }
    }
}

fn superscript(ch: char) -> char {
    match ch {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '-' => '⁻',
        _ => unreachable!("a signed decimal exponent only contains digits and a minus"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rd726_preserves_values_at_display_boundaries() {
        for (text, expected) in [
            ("0/1", "0"),
            ("6/1", "6"),
            ("3/10", "0.3"),
            ("-7/2", "-3.5"),
            ("1/3", "1/3"),
            ("66743/1000000000000000", "6.6743×10⁻¹¹"),
            ("5972000000000000000000000/1", "5.972×10²⁴"),
            ("1/1000000", "0.000001"),
            ("1/10000000", "1×10⁻⁷"),
            ("999999999999/1", "999999999999"),
            ("1000000000000/1", "1×10¹²"),
            ("-1000000000000/1", "-1×10¹²"),
            ("1/1180591620717411303424", "1/1180591620717411303424"),
            ("123456789012345678901/1", "123456789012345678901"),
        ] {
            assert_eq!(
                human_text(&text.parse::<BigRational>().unwrap()),
                expected,
                "{text}"
            );
        }
    }
}
