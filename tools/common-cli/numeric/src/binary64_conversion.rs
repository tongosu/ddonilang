use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

const FRACTION_BITS: u32 = 52;
const BIAS: i32 = 1023;
const MIN_NORMAL_EXPONENT: i32 = -1022;
const MIN_SUBNORMAL_EXPONENT: i32 = -1074;
const HIDDEN_BIT: u64 = 1 << FRACTION_BITS;
const SIGN_BIT: u64 = 1 << 63;
const EXPONENT_MASK: u64 = 0x7ff;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Binary64ConversionError {
    Overflow,
    NonzeroRoundedToZero,
    NonFiniteBits,
}

/// Round the mathematical value once, independently of the host FP mode.
/// This is the explicit conversion contract. An exact nonzero input cannot
/// become zero, while exact zero always becomes the positive zero encoding.
pub fn round_ratio_to_binary64_bits(value: &BigRational) -> Result<u64, Binary64ConversionError> {
    use Binary64ConversionError::{NonzeroRoundedToZero, Overflow};
    if value.is_zero() {
        return Ok(0);
    }
    let sign = if value.is_negative() { SIGN_BIT } else { 0 };
    let numerator = value.numer().abs();
    let denominator = value.denom();
    let numerator_bits = numerator.bits();
    let denominator_bits = denominator.bits();
    let distance = numerator_bits.abs_diff(denominator_bits);
    let mut exponent = if numerator_bits >= denominator_bits {
        if distance > (BIAS as u64 + 1) {
            return Err(Overflow);
        }
        distance as i32
    } else {
        if distance > (-MIN_SUBNORMAL_EXPONENT as u64 + 1) {
            return Err(NonzeroRoundedToZero);
        }
        -(distance as i32)
    };
    let below_estimate = if exponent >= 0 {
        numerator < denominator << exponent as usize
    } else {
        (&numerator << exponent.unsigned_abs() as usize) < *denominator
    };
    if below_estimate {
        exponent -= 1;
    }
    if exponent > BIAS {
        return Err(Overflow);
    }
    if exponent < MIN_NORMAL_EXPONENT {
        let significand = round_scaled(&numerator, denominator, -MIN_SUBNORMAL_EXPONENT);
        if significand == 0 {
            return Err(NonzeroRoundedToZero);
        }
        // Rounding at the upper subnormal boundary can produce min normal.
        return Ok(sign | significand);
    }
    let mut significand = round_scaled(&numerator, denominator, FRACTION_BITS as i32 - exponent);
    if significand == 2 * HIDDEN_BIT {
        exponent += 1;
        significand >>= 1;
    }
    if exponent > BIAS {
        return Err(Overflow);
    }
    let biased = (exponent + BIAS) as u64;
    Ok(sign | (biased << FRACTION_BITS) | (significand - HIDDEN_BIT))
}

fn round_scaled(numerator: &BigInt, denominator: &BigInt, shift: i32) -> u64 {
    let (numerator, denominator) = if shift >= 0 {
        (numerator << shift as usize, denominator.clone())
    } else {
        (numerator.clone(), denominator << shift.unsigned_abs() as usize)
    };
    let (mut quotient, remainder) = numerator.div_rem(&denominator);
    let twice = remainder << 1usize;
    if twice > denominator || (twice == denominator && quotient.is_odd()) {
        quotient += 1;
    }
    quotient.to_u64().expect("binary64 significand fits in 54 bits")
}

/// Return the finite encoding's exact reduced value. A product consumer
/// applies its ordinary rational value limit when it exposes this ratio.
pub fn binary64_bits_to_ratio(bits: u64) -> Result<BigRational, Binary64ConversionError> {
    let biased = (bits >> FRACTION_BITS) & EXPONENT_MASK;
    if biased == EXPONENT_MASK {
        return Err(Binary64ConversionError::NonFiniteBits);
    }
    let fraction = bits & (HIDDEN_BIT - 1);
    if biased == 0 && fraction == 0 {
        return Ok(BigRational::zero());
    }
    let (significand, shift) = if biased == 0 {
        (fraction, MIN_SUBNORMAL_EXPONENT)
    } else {
        (HIDDEN_BIT | fraction, biased as i32 - BIAS - FRACTION_BITS as i32)
    };
    let mut numerator = BigInt::from(significand);
    if bits & SIGN_BIT != 0 {
        numerator = -numerator;
    }
    if shift >= 0 {
        Ok(BigRational::from_integer(numerator << shift as usize))
    } else {
        Ok(BigRational::new(numerator, BigInt::one() << shift.unsigned_abs() as usize))
    }
}

/// Round a nonnegative exact rational's square root directly to binary64.
/// No intermediate binary64 rounding or platform floating-point evaluation.
pub fn round_sqrt_ratio_to_binary64_bits(value: &BigRational) -> Result<u64, Binary64ConversionError> {
    use Binary64ConversionError::{NonzeroRoundedToZero, Overflow, NonFiniteBits};
    if value.is_negative() { return Err(NonFiniteBits); }
    if value.is_zero() { return Ok(0); }
    let numerator = value.numer();
    let denominator = value.denom();
    let distance = numerator.bits().abs_diff(denominator.bits());
    let mut exponent = if numerator.bits() >= denominator.bits() {
        if distance > 2050 { return Err(Overflow); }
        distance as i32
    } else {
        if distance > 2152 { return Err(NonzeroRoundedToZero); }
        -(distance as i32)
    };
    let below_estimate = if exponent >= 0 {
        *numerator < denominator << exponent as usize
    } else {
        (numerator << exponent.unsigned_abs() as usize) < *denominator
    };
    if below_estimate { exponent -= 1; }
    let mut root_exponent = exponent.div_euclid(2);
    if root_exponent > BIAS { return Err(Overflow); }
    let subnormal = root_exponent < MIN_NORMAL_EXPONENT;
    let shift = if subnormal { -2 * MIN_SUBNORMAL_EXPONENT } else { 2 * (FRACTION_BITS as i32 - root_exponent) };
    let (scaled, divisor) = if shift >= 0 {
        (numerator << shift as usize, denominator.clone())
    } else {
        (numerator.clone(), denominator << shift.unsigned_abs() as usize)
    };
    let mut root = (&scaled / &divisor).sqrt();
    let midpoint_twice = (&root << 1usize) + BigInt::one();
    let midpoint_squared = &midpoint_twice * &midpoint_twice * &divisor;
    let scaled_four = scaled << 2usize;
    if scaled_four > midpoint_squared || (scaled_four == midpoint_squared && root.is_odd()) {
        root += 1;
    }
    let mut significand = root.to_u64().ok_or(Overflow)?;
    if significand == 0 { return Err(NonzeroRoundedToZero); }
    if subnormal { return Ok(significand); }
    if significand == HIDDEN_BIT << 1 {
        significand >>= 1;
        root_exponent += 1;
    }
    if root_exponent > BIAS { return Err(Overflow); }
    Ok(((root_exponent + BIAS) as u64) << FRACTION_BITS | (significand - HIDDEN_BIT))
}

/// Correctly round the square root of a finite, nonnegative encoding.
///
/// A nonzero binary64 input has a normal square root. Scale its exact
/// square-root significand and compare the squared midpoint as integers.
pub fn sqrt_binary64_bits(bits: u64) -> Option<u64> {
    let magnitude = bits & !SIGN_BIT;
    if magnitude == 0 { return Some(0); }
    let biased = (bits >> FRACTION_BITS) & EXPONENT_MASK;
    if bits & SIGN_BIT != 0 || biased == EXPONENT_MASK { return None; }
    let exponent = if biased == 0 {
        (u64::BITS - 1 - magnitude.leading_zeros()) as i32 + MIN_SUBNORMAL_EXPONENT
    } else {
        biased as i32 - BIAS
    };
    let mut root_exponent = exponent.div_euclid(2);
    let ratio = binary64_bits_to_ratio(bits).ok()?;
    let shift = 2 * (FRACTION_BITS as i32 - root_exponent);
    let scaled = ratio.numer() << shift as usize;
    let denominator = ratio.denom();
    let mut root = (&scaled / denominator).sqrt();
    let midpoint_twice = (&root << 1usize) + BigInt::one();
    let midpoint_squared = &midpoint_twice * &midpoint_twice * denominator;
    let scaled_four = scaled << 2usize;
    if scaled_four > midpoint_squared || (scaled_four == midpoint_squared && root.is_odd()) {
        root += 1;
    }
    let mut significand = root.to_u64()?;
    if significand == HIDDEN_BIT << 1 {
        significand >>= 1;
        root_exponent += 1;
    }
    Some(((root_exponent + BIAS) as u64) << FRACTION_BITS | (significand - HIDDEN_BIT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_root_rounding_avoids_an_intermediate_binary64_range_loss() {
        assert_eq!(round_sqrt_ratio_to_binary64_bits(&power_of_two(2000)), Ok(((1000 + BIAS) as u64) << FRACTION_BITS));
        assert_eq!(round_sqrt_ratio_to_binary64_bits(&power_of_two(-2148)), Ok(1));
        assert_eq!(round_sqrt_ratio_to_binary64_bits(&power_of_two(-2150)), Err(Binary64ConversionError::NonzeroRoundedToZero));
        assert_eq!(round_sqrt_ratio_to_binary64_bits(&BigRational::from_integer(2.into())), Ok(0x3ff6_a09e_667f_3bcd));
    }

    fn power_of_two(shift: i32) -> BigRational {
        if shift >= 0 {
            BigRational::from_integer(BigInt::one() << shift as usize)
        } else {
            BigRational::new(BigInt::one(), BigInt::one() << shift.unsigned_abs() as usize)
        }
    }

    #[test]
    fn square_root_rounds_normals_and_preserves_the_smallest_input() {
        assert_eq!(sqrt_binary64_bits(0x4000_0000_0000_0000), Some(0x3ff6_a09e_667f_3bcd));
        assert_eq!(sqrt_binary64_bits(1), Some(0x1e60_0000_0000_0000));
        assert_eq!(sqrt_binary64_bits(1 << 63), Some(0));
        assert_eq!(sqrt_binary64_bits(0xbff0_0000_0000_0000), None);
    }

    #[test]
    fn decimal_tenth_rounds_once_and_decodes_to_the_stored_value() {
        let tenth = BigRational::new(1.into(), 10.into());
        let bits = round_ratio_to_binary64_bits(&tenth).unwrap();
        assert_eq!(bits, 0x3fb9_9999_9999_999a);
        assert_eq!(binary64_bits_to_ratio(bits).unwrap(),
            BigRational::new(3602879701896397_i64.into(), 36028797018963968_i64.into()));
    }

    #[test]
    fn adjacent_normal_midpoints_choose_the_even_significand() {
        let half_ulp = power_of_two(-53);
        let one = BigRational::one();
        assert_eq!(round_ratio_to_binary64_bits(&(&one + &half_ulp)), Ok(0x3ff0_0000_0000_0000));
        assert_eq!(round_ratio_to_binary64_bits(&(one + half_ulp * BigInt::from(3))),
                   Ok(0x3ff0_0000_0000_0002));
    }

    #[test]
    fn subnormal_boundaries_keep_nonzero_values_and_report_lost_values() {
        let smallest = power_of_two(-1074);
        let half = power_of_two(-1075);
        assert_eq!(round_ratio_to_binary64_bits(&smallest), Ok(1));
        assert_eq!(round_ratio_to_binary64_bits(&-&smallest), Ok(SIGN_BIT | 1));
        assert_eq!(round_ratio_to_binary64_bits(&half), Err(Binary64ConversionError::NonzeroRoundedToZero));
        assert_eq!(round_ratio_to_binary64_bits(&(power_of_two(-1076) * BigInt::from(3))), Ok(1));
        assert_eq!(round_ratio_to_binary64_bits(&(power_of_two(-1022) - half)), Ok(1 << 52));
        assert_eq!(binary64_bits_to_ratio(1).unwrap(), smallest);
    }

    #[test]
    fn overflow_is_distinct_from_subnormal_loss_and_signed_zero_is_canonical() {
        let maximum = (1_u64 << 63) - (1_u64 << 52) - 1;
        let exact_maximum = binary64_bits_to_ratio(maximum).unwrap();
        assert_eq!(round_ratio_to_binary64_bits(&exact_maximum), Ok(maximum));
        assert_eq!(round_ratio_to_binary64_bits(&(exact_maximum + power_of_two(970))),
                   Err(Binary64ConversionError::Overflow));
        assert_eq!(binary64_bits_to_ratio(SIGN_BIT).unwrap(), BigRational::zero());
        assert_eq!(round_ratio_to_binary64_bits(&BigRational::zero()), Ok(0));
        assert_eq!(binary64_bits_to_ratio(EXPONENT_MASK << FRACTION_BITS),
                   Err(Binary64ConversionError::NonFiniteBits));
    }

    #[test]
    fn direct_tiny_literal_does_not_require_an_ordinary_rational_value() {
        let tiny = BigRational::new(BigInt::one(), BigInt::from(10).pow(300));
        assert_eq!(round_ratio_to_binary64_bits(&tiny), Ok(0x01a5_6e1f_c2f8_f359));
    }
}
