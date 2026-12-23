use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::Zero;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExactDecimalError {
    Syntax,
    ResourceLimit,
}

/// The caller selects the source materialization envelope for its numeric profile.
pub const STANDARD_EXACT_MATERIALIZATION_WORK: u64 = 100_000_000;

pub struct ExactDecimalLimits {
    pub token_bytes: usize,
    pub decimal_power: u32,
    pub materialization_work: Option<u64>,
}

impl ExactDecimalLimits {
    pub fn arbitrary_precision() -> Self {
        Self {
            token_bytes: STANDARD_EXACT_MATERIALIZATION_WORK as usize,
            decimal_power: u32::MAX,
            materialization_work: Some(STANDARD_EXACT_MATERIALIZATION_WORK),
        }
    }
}

/// Decode the original ASCII decimal spelling without rounding.
pub fn parse_exact_decimal(
    source: &str,
    limits: ExactDecimalLimits,
) -> Result<BigRational, ExactDecimalError> {
    use ExactDecimalError::{ResourceLimit, Syntax};

    if source.len() > limits.token_bytes {
        return Err(ResourceLimit);
    }
    let (mantissa, exponent) = match source.split_once('e') {
        Some((mantissa, exponent)) => {
            if !ascii_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)) {
                return Err(Syntax);
            }
            (
                mantissa,
                exponent.parse::<i64>().map_err(|_| ResourceLimit)?,
            )
        }
        None => (source, 0),
    };
    let negative = mantissa.starts_with('-');
    let mantissa = mantissa.strip_prefix(['+', '-']).unwrap_or(mantissa);
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) if ascii_digits(fraction) => (whole, fraction),
        Some(_) => return Err(Syntax),
        None => (mantissa, ""),
    };
    if !ascii_digits(whole) {
        return Err(Syntax);
    }

    let fraction_len = i64::try_from(fraction.len()).map_err(|_| ResourceLimit)?;
    let scale = fraction_len.checked_sub(exponent).ok_or(ResourceLimit)?;
    let power = u32::try_from(scale.unsigned_abs()).map_err(|_| ResourceLimit)?;
    if power > limits.decimal_power {
        return Err(ResourceLimit);
    }
    // The arbitrary-precision frontdoor admits materialization by an
    // explicit conservative work estimate, not by reduced value bit width.
    // Use a square of the input digits plus the requested scale as a
    // conservative materialization estimate, including the source scan.
    if let Some(limit) = limits.materialization_work {
        let expanded_digits = (whole.len() as u64)
            .saturating_add(fraction.len() as u64)
            .saturating_add(u64::from(power));
        let work = expanded_digits.saturating_mul(expanded_digits)
            .saturating_add(source.len() as u64);
        if work > limit { return Err(ResourceLimit); }
    }
    let digits = [whole, fraction].concat();
    let mut numerator = BigInt::parse_bytes(digits.as_bytes(), 10).ok_or(Syntax)?;
    if negative {
        numerator = -numerator;
    }
    let ratio = if numerator.is_zero() {
        BigRational::zero()
    } else if scale >= 0 {
        BigRational::new(numerator, BigInt::from(10).pow(power))
    } else {
        BigRational::from_integer(numerator * BigInt::from(10).pow(power))
    };

    Ok(ratio)
}

fn ascii_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> ExactDecimalLimits {
        ExactDecimalLimits {
            token_bytes: 128,
            decimal_power: 400,
            materialization_work: None,
        }
    }

    #[test]
    fn preserves_exact_decimals_and_ascii_exponents() {
        for (raw, numerator, denominator) in [
            ("0.1", 1, 10),
            ("6.6743e-11", 66743, 1_000_000_000_000_000_i64),
            ("-2.50e+2", -250, 1),
            ("+2e0", 2, 1),
            ("-0e-400", 0, 1),
        ] {
            assert_eq!(
                parse_exact_decimal(raw, limits()),
                Ok(BigRational::new(numerator.into(), denominator.into())),
                "{raw}",
            );
        }
    }

    #[test]
    fn arbitrary_precision_frontdoor_uses_materialization_work() {
        let value = parse_exact_decimal("1e1025", ExactDecimalLimits::arbitrary_precision()).unwrap();
        assert_eq!(value, BigRational::from_integer(BigInt::from(10).pow(1025)));
        assert_eq!(parse_exact_decimal("1e100000000", ExactDecimalLimits::arbitrary_precision()),
            Err(ExactDecimalError::ResourceLimit));
    }

    #[test]
    fn distinguishes_syntax_and_work_without_a_reduced_value_limit() {
        use ExactDecimalError::*;
        for raw in [
            "", ".1", "1.", "1.2.3", "１.２", "1E2", "1e", "1e+", " 1", "1e−2",
        ] {
            assert_eq!(
                parse_exact_decimal(raw, limits()),
                Err(Syntax),
                "{raw}"
            );
        }
        for raw in ["0e-401", "0e9223372036854775808", "1e-9223372036854775808"] {
            assert_eq!(
                parse_exact_decimal(raw, limits()),
                Err(ResourceLimit),
                "{raw}"
            );
        }
        let token_limit = ExactDecimalLimits {
            token_bytes: 3,
            ..limits()
        };
        assert_eq!(parse_exact_decimal("0e00", token_limit), Err(ResourceLimit));
        for raw in ["1e77", "1e-77", "10e-78"] {
            assert!(parse_exact_decimal(raw, limits()).is_ok(), "{raw}");
        }
        for raw in ["1e78", "1e-78", "1e100", "1e-100", "1e-300"] {
            let value = parse_exact_decimal(raw, limits()).expect("materialization within the resource envelope");
            assert!(value.numer().bits() > 256 || value.denom().bits() > 256, "{raw}");
        }
    }
}
