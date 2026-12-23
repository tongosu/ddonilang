//! Candidate v25.168 exact c/d × 10^e representation. The exponent stays
//! separate from the coefficient, so powers of ten need no zero expansion.
use num_bigint::{BigInt, Sign};
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

const HEADER: &[u8] = b"DDN-EXACT-COMPONENTS\0\x01";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExactKind { Integer, Rational }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComponentError { NonCanonical, Limit, BadWire }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExactComponents {
    kind: ExactKind,
    coefficient: BigInt,
    denominator: BigInt,
    exponent: BigInt,
}

impl ExactComponents {
    pub fn from_parts(kind: ExactKind, coefficient: BigInt, denominator: BigInt, exponent: BigInt) -> Result<Self, ComponentError> {
        Self::from_parts_checked(kind, coefficient, denominator, exponent, |c,d| {
            if c.gcd(d).is_one() { Ok(()) } else { Err(ComponentError::NonCanonical) }
        })
    }

    fn from_parts_checked(kind: ExactKind, coefficient: BigInt, denominator: BigInt, exponent: BigInt,
        check_coprime: impl FnOnce(&BigInt, &BigInt) -> Result<(), ComponentError>) -> Result<Self, ComponentError> {
        if denominator <= BigInt::zero() || denominator.is_even() || (&denominator % 5u32).is_zero()
            || (coefficient.is_zero() && (!denominator.is_one() || !exponent.is_zero()))
            || (!coefficient.is_zero() && (&coefficient % 10u32).is_zero())
            || (kind == ExactKind::Integer && (!denominator.is_one() || exponent.is_negative())) {
            return Err(ComponentError::NonCanonical);
        }
        check_coprime(&coefficient, &denominator)?;
        Ok(Self { kind, coefficient, denominator, exponent })
    }

    pub fn from_ratio(kind: ExactKind, value: &BigRational) -> Result<Self, ComponentError> {
        Self::from_ratio_bounded(kind, value, u64::MAX)
    }

    pub fn from_ratio_bounded(kind: ExactKind, value: &BigRational, max_bytes: u64) -> Result<Self, ComponentError> {
        let input_bytes = value.numer().bits().div_ceil(8).checked_add(value.denom().bits().div_ceil(8))
            .ok_or(ComponentError::Limit)?;
        if input_bytes > max_bytes { return Err(ComponentError::Limit); }
        if value.is_zero() { return Self::from_parts(kind, 0.into(), 1.into(), 0.into()); }
        let mut denominator = value.denom().clone();
        let two = denominator.trailing_zeros().ok_or(ComponentError::NonCanonical)?;
        denominator >>= usize::try_from(two).map_err(|_| ComponentError::Limit)?;
        let five = strip_factor(&mut denominator, 5)?;
        let scale = two.max(five);
        let coefficient_bits = value.numer().bits().checked_add(scale - two)
            .and_then(|n| n.checked_add((scale - five).checked_mul(3)?)).ok_or(ComponentError::Limit)?;
        if coefficient_bits.div_ceil(8).checked_add(denominator.bits().div_ceil(8)).ok_or(ComponentError::Limit)? > max_bytes {
            return Err(ComponentError::Limit);
        }
        let mut coefficient = value.numer() << usize::try_from(scale - two).map_err(|_| ComponentError::Limit)?;
        coefficient *= BigInt::from(5u8).pow(u32::try_from(scale - five).map_err(|_| ComponentError::Limit)?);
        let zeroes = strip_factor(&mut coefficient, 10)?;
        let exponent = BigInt::from(zeroes) - BigInt::from(scale);
        Self::from_parts(kind, coefficient, denominator, exponent)
    }

    pub fn kind(&self) -> ExactKind { self.kind }
    pub fn coefficient(&self) -> &BigInt { &self.coefficient }
    pub fn denominator(&self) -> &BigInt { &self.denominator }
    pub fn exponent(&self) -> &BigInt { &self.exponent }

    pub fn materialized_component_bytes(&self) -> Result<u64, ComponentError> {
        [&self.coefficient, &self.denominator, &self.exponent].into_iter()
            .try_fold(0u64, |sum, value| sum.checked_add(value.bits().div_ceil(8)).ok_or(ComponentError::Limit))
    }

    /// Conservative magnitude-only preflight, before expanding 10^e.
    pub fn ratio_magnitude_upper_bound(&self) -> Result<(u64,u64), ComponentError> {
        let exponent = self.exponent.abs().to_u32().ok_or(ComponentError::Limit)?;
        let extra = u64::from(exponent).checked_mul(4).ok_or(ComponentError::Limit)?;
        let (mut n, mut d) = (self.coefficient.bits(), self.denominator.bits());
        if self.exponent.is_negative() { d = d.checked_add(extra).ok_or(ComponentError::Limit)?; }
        else { n = n.checked_add(extra).ok_or(ComponentError::Limit)?; }
        Ok((n.div_ceil(8), d.div_ceil(8)))
    }
    /// Explicit materialization is bounded independently of the compact wire.
    pub fn to_ratio(&self, max_bytes: u64) -> Result<BigRational, ComponentError> {
        let exponent = self.exponent.abs().to_u32().ok_or(ComponentError::Limit)?;
        let estimated_bits = u64::from(exponent).checked_mul(4).ok_or(ComponentError::Limit)?;
        let base_bits = self.coefficient.bits().checked_add(self.denominator.bits()).ok_or(ComponentError::Limit)?;
        if base_bits.checked_add(estimated_bits).ok_or(ComponentError::Limit)?.div_ceil(8) > max_bytes { return Err(ComponentError::Limit); }
        if self.exponent.is_negative() {
            // c and d are already coprime, and d has no factor 2 or 5.
            // Cancel just the decimal factors instead of an unmetered general GCD.
            let mut numerator = self.coefficient.clone();
            let twos = numerator.trailing_zeros().unwrap_or(0).min(u64::from(exponent));
            numerator >>= usize::try_from(twos).map_err(|_| ComponentError::Limit)?;
            let fives = strip_factor_limited(&mut numerator, 5, u64::from(exponent))?;
            let mut denominator = &self.denominator << (exponent - twos as u32);
            denominator *= BigInt::from(5u8).pow(exponent - fives as u32);
            Ok(BigRational::new_raw(numerator, denominator))
        } else {
            Ok(BigRational::new_raw(&self.coefficient * BigInt::from(10u8).pow(exponent), self.denominator.clone()))
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, ComponentError> {
        self.encode_bounded(u64::MAX)
    }

    /// The complete frame and the sum of materialized components are bounded
    /// before constructing the wire. A compact exponent stays an integer;
    /// its represented power of ten is never materialized here.
    pub fn encode_bounded(&self, max_bytes: u64) -> Result<Vec<u8>, ComponentError> {
        self.encode_for_storage(max_bytes, max_bytes)
    }

    pub fn encode_for_storage(&self, wire_limit: u64, materialized_limit: u64) -> Result<Vec<u8>, ComponentError> {
        let materialized = self.materialized_component_bytes()?;
        if materialized > materialized_limit { return Err(ComponentError::Limit); }
        let mut bytes = HEADER.to_vec();
        bytes.push(if self.kind == ExactKind::Integer { 0 } else { 1 });
        encode_integer(&self.coefficient, &mut bytes, wire_limit)?;
        bytes.push(u8::from(!self.denominator.is_one()));
        if !self.denominator.is_one() { encode_integer(&self.denominator, &mut bytes, wire_limit)?; }
        encode_integer(&self.exponent, &mut bytes, wire_limit)?;
        if bytes.len() as u64 > wire_limit { return Err(ComponentError::Limit); }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8], max_bytes: u64) -> Result<Self, ComponentError> {
        Self::decode_for_storage(bytes, max_bytes, max_bytes)
    }

    pub fn decode_for_storage(bytes: &[u8], wire_limit: u64, materialized_limit: u64) -> Result<Self, ComponentError> {
        Self::decode_with_check(bytes, wire_limit, materialized_limit, |c,d| {
            if c.gcd(d).is_one() { Ok(()) } else { Err(ComponentError::NonCanonical) }
        })
    }

    pub fn decode_metered(bytes: &[u8], wire_limit: u64, materialized_limit: u64,
        mut work: std::pin::Pin<&mut crate::saved_rational::SavedRationalValidationContextV1>) -> Result<Self, ComponentError> {
        Self::decode_with_check(bytes, wire_limit, materialized_limit, |c,d|
            crate::saved_rational::validate_component_coprimality(c,d,work.as_mut()).map_err(|error| match error {
                crate::saved_rational::SavedRationalError::LimitExceeded => ComponentError::Limit,
                _ => ComponentError::NonCanonical,
            }))
    }

    fn decode_with_check(bytes: &[u8], wire_limit: u64, materialized_limit: u64,
        check_coprime: impl FnOnce(&BigInt, &BigInt) -> Result<(), ComponentError>) -> Result<Self, ComponentError> {
        if bytes.len() as u64 > wire_limit { return Err(ComponentError::Limit); }
        let mut input = bytes.strip_prefix(HEADER).ok_or(ComponentError::BadWire)?;
        let kind = match take(&mut input, 1)?[0] { 0 => ExactKind::Integer, 1 => ExactKind::Rational, _ => return Err(ComponentError::BadWire) };
        let mut remaining = materialized_limit;
        let coefficient = decode_integer(&mut input, &mut remaining)?;
        let denominator = match take(&mut input, 1)?[0] {
            0 => { reserve(&mut remaining, 1)?; 1.into() }
            1 => decode_integer(&mut input, &mut remaining)?,
            _ => return Err(ComponentError::BadWire),
        };
        let exponent = decode_integer(&mut input, &mut remaining)?;
        if !input.is_empty() { return Err(ComponentError::NonCanonical); }
        let result = Self::from_parts_checked(kind, coefficient, denominator, exponent, check_coprime)?;
        if result.encode_for_storage(wire_limit, materialized_limit)? != bytes { return Err(ComponentError::NonCanonical); }
        Ok(result)
    }
}

fn take<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], ComponentError> {
    let (head, tail) = input.split_at_checked(count).ok_or(ComponentError::BadWire)?;
    *input = tail; Ok(head)
}
fn put_length(length: usize, out: &mut Vec<u8>) -> Result<(), ComponentError> {
    out.extend(u32::try_from(length).map_err(|_| ComponentError::Limit)?.to_be_bytes()); Ok(())
}
fn get_length(input: &mut &[u8]) -> Result<usize, ComponentError> {
    Ok(u32::from_be_bytes(take(input, 4)?.try_into().map_err(|_|ComponentError::BadWire)?) as usize)
}
fn sign_byte(sign: Sign) -> u8 { match sign { Sign::NoSign => 0, Sign::Plus => 1, Sign::Minus => 2 } }

/// Remove as many powers of a small factor as possible, without dividing
/// the full magnitude once for every trailing decimal digit. Powers grow
/// geometrically and are tried once again in descending order.
fn strip_factor(value: &mut BigInt, factor: u8) -> Result<u64, ComponentError> {
    strip_factor_limited(value, factor, u64::MAX)
}

fn strip_factor_limited(value: &mut BigInt, factor: u8, limit: u64) -> Result<u64, ComponentError> {
    if value.is_zero() || limit == 0 { return Ok(0); }
    let mut powers = Vec::new();
    let mut power = BigInt::from(factor);
    let mut count = 1u64;
    let mut removed = 0u64;
    while power.bits() <= value.bits() && count <= limit - removed {
        let (quotient, remainder) = value.div_rem(&power);
        if !remainder.is_zero() { break; }
        *value = quotient;
        removed = removed.checked_add(count).ok_or(ComponentError::Limit)?;
        powers.push((power.clone(), count));
        if power.bits().saturating_mul(2).saturating_sub(1) > value.bits() { break; }
        power = &power * &power;
        count = count.checked_mul(2).ok_or(ComponentError::Limit)?;
    }
    for (power, count) in powers.into_iter().rev() {
        if count > limit - removed { continue; }
        let (quotient, remainder) = value.div_rem(&power);
        if remainder.is_zero() {
            *value = quotient;
            removed = removed.checked_add(count).ok_or(ComponentError::Limit)?;
        }
    }
    Ok(removed)
}

fn reserve(remaining: &mut u64, bytes: u64) -> Result<(), ComponentError> {
    *remaining = remaining.checked_sub(bytes).ok_or(ComponentError::Limit)?;
    Ok(())
}

fn encode_integer(value: &BigInt, out: &mut Vec<u8>, max_bytes: u64) -> Result<(), ComponentError> {
    let magnitude_len = value.bits().div_ceil(8);
    let dense_len = magnitude_len.checked_add(6).ok_or(ComponentError::Limit)?;
    // A decimal run can never be cheaper for a one-byte magnitude. For
    // larger values build only the competing prefix up to the dense size.
    let sign = value.sign();
    let mut sparse = vec![1, sign_byte(sign)];
    put_length(0, &mut sparse)?;
    let mut run_count = 0usize;
    if dense_len > 6 && sign != Sign::NoSign {
        let digits = value.to_str_radix(10);
        let digits = digits.trim_start_matches('-').as_bytes();
        let mut cursor = 0usize;
        while cursor < digits.len() && (sparse.len() as u64) < dense_len {
            let start = cursor;
            let digit = digits[digits.len()-1-cursor] - b'0';
            cursor += 1;
            while cursor < digits.len() && digits[digits.len()-1-cursor] - b'0' == digit { cursor += 1; }
            if digit == 0 { continue; }
            for position in [start, cursor] {
                let bytes = BigInt::from(position).to_bytes_be().1;
                let bytes = if position == 0 { &[][..] } else { bytes.as_slice() };
                put_length(bytes.len(), &mut sparse)?;
                sparse.extend(bytes);
            }
            sparse.push(digit);
            run_count += 1;
        }
    }
    let sparse_wins = run_count != 0 && (sparse.len() as u64) < dense_len;
    let selected_len = if sparse_wins { sparse.len() as u64 } else { dense_len };
    if (out.len() as u64).checked_add(selected_len).ok_or(ComponentError::Limit)? > max_bytes {
        return Err(ComponentError::Limit);
    }
    out.try_reserve_exact(usize::try_from(selected_len).map_err(|_| ComponentError::Limit)?)
        .map_err(|_| ComponentError::Limit)?;
    if sparse_wins {
        sparse[2..6].copy_from_slice(&u32::try_from(run_count).map_err(|_| ComponentError::Limit)?.to_be_bytes());
        out.extend(sparse);
    } else {
        let (_, mut magnitude) = value.to_bytes_be();
        if sign == Sign::NoSign { magnitude.clear(); }
        out.extend([0, sign_byte(sign)]);
        put_length(magnitude.len(), out)?;
        out.extend(magnitude);
    }
    Ok(())
}

fn read_position(input: &mut &[u8]) -> Result<u32, ComponentError> {
    let size = get_length(input)?;
    if size > 4 { return Err(ComponentError::Limit); }
    let bytes = take(input, size)?;
    if bytes.first() == Some(&0) { return Err(ComponentError::NonCanonical); }
    let mut padded = [0u8; 4];
    padded[4-size..].copy_from_slice(bytes);
    Ok(u32::from_be_bytes(padded))
}

fn decode_integer(input: &mut &[u8], remaining: &mut u64) -> Result<BigInt, ComponentError> {
    let tag = take(input, 1)?[0];
    let sign = match take(input, 1)?[0] { 0 => Sign::NoSign, 1 => Sign::Plus, 2 => Sign::Minus, _ => return Err(ComponentError::BadWire) };
    let length = get_length(input)?;
    if tag == 0 {
        reserve(remaining, length as u64)?;
        let magnitude = take(input, length)?;
        if magnitude.first() == Some(&0) || (length == 0) != (sign == Sign::NoSign) { return Err(ComponentError::NonCanonical); }
        return Ok(BigInt::from_bytes_be(sign, magnitude));
    }
    if tag != 1 || sign == Sign::NoSign || length == 0 { return Err(ComponentError::BadWire); }
    // Validate the complete run grammar before allocating any magnitude.
    // Each run has at least two 4-byte lengths and one digit byte.
    if length > input.len() / 9 { return Err(ComponentError::BadWire); }
    let mut scan = *input;
    let mut previous_end = 0;
    let mut previous_digit = 0;
    for _ in 0..length {
        let start = read_position(&mut scan)?;
        let end = read_position(&mut scan)?;
        let digit = take(&mut scan, 1)?[0];
        if start < previous_end || end <= start || !(1..=9).contains(&digit) || (start == previous_end && digit == previous_digit) {
            return Err(ComponentError::NonCanonical);
        }
        previous_end = end;
        previous_digit = digit;
    }
    let magnitude_upper = u64::from(previous_end).checked_mul(4).ok_or(ComponentError::Limit)?.div_ceil(8);
    reserve(remaining, magnitude_upper)?;
    let run_storage = (length as u64).checked_mul(12).ok_or(ComponentError::Limit)?;
    if run_storage > *remaining { return Err(ComponentError::Limit); }
    let mut runs = Vec::new();
    runs.try_reserve_exact(length).map_err(|_|ComponentError::Limit)?;
    for _ in 0..length {
        runs.push((read_position(input)?, read_position(input)?, take(input, 1)?[0]));
    }
    // Horner over runs in descending order avoids a full-width power for
    // every isolated nonzero digit of a sparse coefficient.
    let ten = BigInt::from(10);
    let mut value = BigInt::zero();
    let mut cursor = previous_end;
    for (start, end, digit) in runs.into_iter().rev() {
        let run = end - start;
        value *= ten.pow(cursor - end + run);
        value += (ten.pow(run) - 1u8) / 9u8 * digit;
        cursor = start;
    }
    value *= ten.pow(cursor);
    Ok(if sign == Sign::Minus { -value } else { value })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_components_roundtrip_and_compact_exponent() {
        for (n,d,c,q,e) in [(2000,1,2,1,3),(1,2,5,1,-1),(1,6,5,3,-1),(-1,6,-5,3,-1),(0,1,0,1,0),(3,10,3,1,-1)] {
            let ratio = BigRational::new(n.into(),d.into());
            let value = ExactComponents::from_ratio(ExactKind::Rational,&ratio).unwrap();
            assert_eq!(value,ExactComponents::from_parts(ExactKind::Rational,c.into(),q.into(),e.into()).unwrap());
            let bytes=value.encode().unwrap();
            assert_eq!(ExactComponents::decode(&bytes,1024).unwrap(),value);
            assert_eq!(value.to_ratio(1024).unwrap(),ratio);
        }
        let huge = ExactComponents::from_parts(ExactKind::Integer,2.into(),1.into(),100_000_000.into()).unwrap();
        assert!(huge.encode().unwrap().len()<60);
        assert_eq!(ExactComponents::decode(&huge.encode().unwrap(),1024).unwrap(),huge);
        assert_eq!(huge.to_ratio(1024),Err(ComponentError::Limit));
        let sparse = ExactComponents::from_parts(ExactKind::Integer,BigInt::from(10).pow(2048)+1,1.into(),0.into()).unwrap();
        assert_eq!(ExactComponents::decode(&sparse.encode().unwrap(),2048).unwrap(),sparse);
        assert!(sparse.encode().unwrap().len()<100);
        assert!(ExactComponents::from_parts(ExactKind::Rational,10.into(),1.into(),0.into()).is_err());
    }
    #[test]
    fn component_wire_keeps_existing_vectors_and_enforces_aggregate_bounds() {
        let sparse_coefficient = BigInt::from(10u32).pow(2048) + 1u32;
        let sparse = ExactComponents::from_parts(ExactKind::Integer,
            sparse_coefficient.clone(), 1.into(), 0.into()).unwrap();
        let expected = "44444e2d45584143542d434f4d504f4e454e5453000100010100000002000000000000000101010000000208000000000208010100000000000000";
        let bytes: Vec<_> = expected.as_bytes().chunks_exact(2)
            .map(|part| u8::from_str_radix(std::str::from_utf8(part).unwrap(),16).unwrap()).collect();
        assert_eq!(sparse.encode().unwrap(), bytes);
        assert_eq!(ExactComponents::decode(&bytes, 2048).unwrap(), sparse);
        assert_eq!(ExactComponents::decode(&bytes, bytes.len() as u64 - 1), Err(ComponentError::Limit));
        let combined = ExactComponents::from_parts(ExactKind::Integer,
            sparse_coefficient.clone(), 1.into(), sparse_coefficient).unwrap();
        assert!(combined.encode().unwrap().len() < 1500);
        assert_eq!(combined.encode_bounded(1500), Err(ComponentError::Limit));
        assert_eq!(ExactComponents::decode(&combined.encode().unwrap(),1500), Err(ComponentError::Limit));
    }

    #[test]
    fn component_normalization_handles_long_factor_runs_and_both_signs() {
        let ten = BigInt::from(10u32);
        let power = ten.pow(4096);
        for sign in [1, -1] {
            let integer = BigRational::from_integer(&power * sign * 7);
            let parts = ExactComponents::from_ratio(ExactKind::Integer, &integer).unwrap();
            assert_eq!(parts.coefficient(), &BigInt::from(sign * 7));
            assert_eq!(parts.exponent(), &BigInt::from(4096));
            assert_eq!(parts.to_ratio(8192).unwrap(), integer);
        }
        let denominator = BigInt::from(2u32).pow(159) * BigInt::from(5u32).pow(160) * 3u32;
        let value = BigRational::new(1.into(), denominator);
        let parts = ExactComponents::from_ratio(ExactKind::Rational, &value).unwrap();
        assert_eq!(parts.coefficient(), &BigInt::from(2));
        assert_eq!(parts.denominator(), &BigInt::from(3));
        assert_eq!(parts.exponent(), &BigInt::from(-160));
        assert_eq!(parts.to_ratio(4096).unwrap(), value);
    }
}
