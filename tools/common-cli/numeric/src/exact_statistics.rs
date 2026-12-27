//! Exact statistical moments. Public names, return owners and failure
//! presentation are admitted separately by the language registration owner.
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

mod root_products;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StatisticsError<E> {
    TooFewSamples,
    PairLengthMismatch,
    UndefinedCorrelation,
    IrrationalResult,
    NegativeRadicand,
    DivisionByZero,
    UndecidableOperation,
    Resource(E),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PairedMoments {
    pub left_variance: BigRational,
    pub right_variance: BigRational,
    pub covariance: BigRational,
    left_sum_squares: BigRational,
    right_sum_squares: BigRational,
    cross_product: BigRational,
}

/// The caller owns dimensions and matched row identities. Every arithmetic
/// operation supplies its exact operand/result magnitudes to the caller's
/// deterministic work owner before proceeding. No platform float is used.
pub fn paired_moments<E>(left: &[BigRational], right: &[BigRational],
    mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<PairedMoments, StatisticsError<E>> {
    if left.len() != right.len() { return Err(StatisticsError::PairLengthMismatch); }
    if left.len() < 2 { return Err(StatisticsError::TooFewSamples); }
    let n = BigRational::from_integer(BigInt::from(left.len()));
    let denominator = arithmetic(&n, &BigRational::one(), '-', &mut charge)?;
    let mut left_sum = BigRational::zero();
    let mut right_sum = BigRational::zero();
    for (a,b) in left.iter().zip(right) {
        left_sum = arithmetic(&left_sum, a, '+', &mut charge)?;
        right_sum = arithmetic(&right_sum, b, '+', &mut charge)?;
    }
    let left_mean = arithmetic(&left_sum, &n, '/', &mut charge)?;
    let right_mean = arithmetic(&right_sum, &n, '/', &mut charge)?;
    let mut xx = BigRational::zero(); let mut yy = BigRational::zero(); let mut xy = BigRational::zero();
    for (a,b) in left.iter().zip(right) {
        let dx = arithmetic(a, &left_mean, '-', &mut charge)?;
        let dy = arithmetic(b, &right_mean, '-', &mut charge)?;
        let dx_squared = arithmetic(&dx, &dx, '*', &mut charge)?;
        let dy_squared = arithmetic(&dy, &dy, '*', &mut charge)?;
        let product = arithmetic(&dx, &dy, '*', &mut charge)?;
        xx = arithmetic(&xx, &dx_squared, '+', &mut charge)?;
        yy = arithmetic(&yy, &dy_squared, '+', &mut charge)?;
        xy = arithmetic(&xy, &product, '+', &mut charge)?;
    }
    Ok(PairedMoments {
        left_variance: arithmetic(&xx, &denominator, '/', &mut charge)?,
        right_variance: arithmetic(&yy, &denominator, '/', &mut charge)?,
        covariance: arithmetic(&xy, &denominator, '/', &mut charge)?,
        left_sum_squares: xx, right_sum_squares: yy, cross_product: xy,
    })
}

/// Two-pass sample variance of one column, with every rational operation
/// charged by the same owner used for paired moments.
pub fn sample_variance<E>(values: &[BigRational],
    mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<BigRational, StatisticsError<E>> {
    if values.len() < 2 { return Err(StatisticsError::TooFewSamples); }
    let n = BigRational::from_integer(BigInt::from(values.len()));
    let denominator = arithmetic(&n, &BigRational::one(), '-', &mut charge)?;
    let mut total = BigRational::zero();
    for value in values { total = arithmetic(&total, value, '+', &mut charge)?; }
    let mean = arithmetic(&total, &n, '/', &mut charge)?;
    let mut squared = BigRational::zero();
    for value in values {
        let delta = arithmetic(value, &mean, '-', &mut charge)?;
        let square = arithmetic(&delta, &delta, '*', &mut charge)?;
        squared = arithmetic(&squared, &square, '+', &mut charge)?;
    }
    arithmetic(&squared, &denominator, '/', &mut charge)
}

fn arithmetic<E>(a: &BigRational, b: &BigRational, op: char,
    charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<BigRational, StatisticsError<E>> {
    charge(&[a.numer(),a.denom(),b.numer(),b.denom()], &[]).map_err(StatisticsError::Resource)?;
    let result = match op { '+' => a+b, '-' => a-b, '*' => a*b, '/' => a/b, _ => unreachable!("closed moment operation") };
    charge(&[], &[result.numer(),result.denom()]).map_err(StatisticsError::Resource)?;
    Ok(result)
}

/// Exact rationality proof for a square root, used only by the exact owner.
fn rational_square_root<E>(value: &BigRational,
    mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<BigRational, StatisticsError<E>> {
    if value.is_negative() { return Err(StatisticsError::IrrationalResult); }
    charge(&[value.numer(),value.denom()], &[]).map_err(StatisticsError::Resource)?;
    let numerator = value.numer().sqrt(); let denominator = value.denom().sqrt();
    charge(&[&numerator,&denominator], &[]).map_err(StatisticsError::Resource)?;
    if &numerator * &numerator != *value.numer() || &denominator * &denominator != *value.denom() {
        return Err(StatisticsError::IrrationalResult);
    }
    let root = BigRational::new(numerator, denominator);
    charge(&[], &[root.numer(),root.denom()]).map_err(StatisticsError::Resource)?;
    Ok(root)
}

/// An operation whose declared result is 정확수 returns this owner, even when
/// its normalized mathematical value is rational. Dispatch and storage must
/// use the owner. The payload is deliberately private.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExactNumber {
    value: ExactValue,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ExactValue {
    Rational(BigRational),
    Radical {
        offset: BigRational,
        negative: bool,
        square: BigRational,
    },
    Sum(Box<ExactNumber>, Box<ExactNumber>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RationalConversionError {
    Irrational,
    Undecidable,
}

impl RationalConversionError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Irrational => "E_EXACT_TO_RATIONAL_IRRATIONAL",
            Self::Undecidable => "E_EXACT_TO_RATIONAL_UNDECIDABLE",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Irrational => "이 값은 나눔수로 정확히 나타낼 수 없습니다.",
            Self::Undecidable => "현재 계산으로는 이 값을 나눔수로 나타낼 수 있는지 판정할 수 없습니다.",
        }
    }
}

/// The versioned payload of a rational, or of a rational plus one square root
/// (RD v25.172.0). Exact expressions beyond a single root remain with their
/// MathIR owner. The tag follows the header:
/// 0 rational, 1 and 2 a positive or negative root alone, 3 and 4 a nonzero
/// rational plus a positive or negative root. Tags 3 and 4 hold the length of
/// the rational as a big-endian u64, the rational, then the radicand.
const EXACT_ROOT_HEADER: &[u8] = b"DDN-EXACT-ROOT\0\x01";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExactRootWireError {
    UnsupportedPayload,
    NonCanonical,
    Component(crate::exact_components::ComponentError),
}

impl From<crate::exact_components::ComponentError> for ExactRootWireError {
    fn from(error: crate::exact_components::ComponentError) -> Self {
        Self::Component(error)
    }
}

impl ExactNumber {
    pub const RESULT_TYPE: &'static str = "정확수";

    pub fn declared_result_type(&self) -> &'static str { Self::RESULT_TYPE }

    pub fn from_rational(value: BigRational) -> Self {
        Self { value: ExactValue::Rational(value) }
    }

    /// This is a conversion, not a type test. A positive proof of irrationality
    /// is different from a value outside the current decision procedure.
    pub fn to_rational(&self) -> Result<BigRational, RationalConversionError> {
        match &self.value {
            ExactValue::Rational(value) => Ok(value.clone()),
            ExactValue::Radical { .. } => Err(RationalConversionError::Irrational),
            ExactValue::Sum(..) => Err(RationalConversionError::Undecidable),
        }
    }

    pub fn add_rational<E>(&self, other: &BigRational,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        self.add_rational_charged(other, &mut charge)
    }

    fn add_rational_charged<E>(&self, other: &BigRational,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        match &self.value {
            ExactValue::Rational(value) => Ok(Self::from_rational(arithmetic(value, other, '+', charge)?)),
            ExactValue::Radical { offset, negative, square } => Ok(Self { value: ExactValue::Radical {
                offset: arithmetic(offset, other, '+', charge)?,
                negative: *negative,
                square: square.clone(),
            } }),
            ExactValue::Sum(left, right) => Ok(Self { value: ExactValue::Sum(
                Box::new(left.add_rational_charged(other, charge)?), right.clone(),
            ) }),
        }
    }

    pub fn add<E>(&self, other: &Self,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        match (&self.value, &other.value) {
            (ExactValue::Rational(value), _) => other.add_rational(value, charge),
            (_, ExactValue::Rational(value)) => self.add_rational(value, charge),
            (ExactValue::Radical { offset: left, negative: a, square: x },
             ExactValue::Radical { offset: right, negative: b, square: y }) if x == y => {
                let offset = arithmetic(left, right, '+', &mut charge)?;
                if a != b {
                    Ok(Self::from_rational(offset))
                } else {
                    let square = arithmetic(x, &BigRational::from_integer(4.into()), '*', &mut charge)?;
                    Ok(Self { value: ExactValue::Radical { offset, negative: *a, square } })
                }
            }
            // √8 is 2√2: roots whose ratio is a rational square are one root.
            (ExactValue::Radical { offset: left, negative: a, square: x },
             ExactValue::Radical { offset: right, negative: b, square: y }) => {
                let ratio = arithmetic(y, x, '/', &mut charge)?;
                let factor = match rational_square_root(&ratio, &mut charge) {
                    Ok(factor) => factor,
                    Err(StatisticsError::IrrationalResult) =>
                        return Ok(Self { value: ExactValue::Sum(Box::new(self.clone()), Box::new(other.clone())) }),
                    Err(error) => return Err(error),
                };
                let offset = arithmetic(left, right, '+', &mut charge)?;
                let one = BigRational::one();
                // Both signs are taken relative to the left root.
                let coefficient = arithmetic(&one, &factor, if a == b { '+' } else { '-' }, &mut charge)?;
                if coefficient.is_zero() { return Ok(Self::from_rational(offset)); }
                let squared = arithmetic(&coefficient, &coefficient, '*', &mut charge)?;
                let square = arithmetic(x, &squared, '*', &mut charge)?;
                Ok(Self { value: ExactValue::Radical { offset, negative: *a != coefficient.is_negative(), square } })
            }
            _ => Ok(Self { value: ExactValue::Sum(Box::new(self.clone()), Box::new(other.clone())) }),
        }
    }

    /// Scale a normalized exact value by a rational without rounding.
    pub fn scale<E>(&self, factor: &BigRational,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        self.scale_charged(factor, &mut charge)
    }

    fn scale_charged<E>(&self, factor: &BigRational,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        if factor.is_zero() {
            charge(&[factor.numer(), factor.denom()], &[]).map_err(StatisticsError::Resource)?;
            return Ok(Self::from_rational(BigRational::zero()));
        }
        match &self.value {
            ExactValue::Rational(value) =>
                Ok(Self::from_rational(arithmetic(value, factor, '*', charge)?)),
            ExactValue::Radical { offset, negative, square } => {
                let offset = arithmetic(offset, factor, '*', charge)?;
                let factor_square = arithmetic(factor, factor, '*', charge)?;
                let square = arithmetic(square, &factor_square, '*', charge)?;
                Ok(Self { value: ExactValue::Radical {
                    offset, negative: *negative != factor.is_negative(), square,
                } })
            }
            // A rational multiplies every term, so the sum stays exact.
            ExactValue::Sum(left, right) => Ok(Self { value: ExactValue::Sum(
                Box::new(left.scale_charged(factor, charge)?),
                Box::new(right.scale_charged(factor, charge)?),
            ) }),
        }
    }

    pub fn multiply<E>(&self, other: &Self,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        match (&self.value, &other.value) {
            (ExactValue::Rational(a), _) => other.scale(a, charge),
            (_, ExactValue::Rational(b)) => self.scale(b, charge),
            (ExactValue::Radical { offset: a, negative: left, square: x },
             ExactValue::Radical { offset: b, negative: right, square: y })
                if a.is_zero() && b.is_zero() => {
                let square = arithmetic(x, y, '*', &mut charge)?;
                signed_root(&square, *left != *right, charge)
            }
            _ => root_products::multiply(self, other, &mut charge),
        }
    }

    pub fn divide<E>(&self, other: &Self,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        match (&self.value, &other.value) {
            (_, ExactValue::Rational(b)) if b.is_zero() => Err(StatisticsError::DivisionByZero),
            (_, ExactValue::Rational(b)) => {
                let inverse = arithmetic(&BigRational::one(), b, '/', &mut charge)?;
                self.scale(&inverse, charge)
            }
            (ExactValue::Radical { offset: a, negative: left, square: x },
             ExactValue::Radical { offset: b, negative: right, square: y })
                if a.is_zero() && b.is_zero() => {
                let square = arithmetic(x, y, '/', &mut charge)?;
                signed_root(&square, *left != *right, charge)
            }
            (ExactValue::Rational(a), ExactValue::Radical { offset, negative, square })
                if offset.is_zero() => {
                let numerator = arithmetic(a, a, '*', &mut charge)?;
                let square = arithmetic(&numerator, square, '/', &mut charge)?;
                signed_root(&square, a.is_negative() != *negative, charge)
            }
            _ => root_products::divide(self, other, &mut charge),
        }
    }

    /// Equality is decided by the normalized rational or shifted single root.
    /// Different unreduced multi-root expressions need a separate MathIR proof.
    pub fn radical_parts(&self) -> Option<(bool, &BigRational)> {
        match &self.value {
            ExactValue::Radical { offset, negative, square } if offset.is_zero() => Some((*negative, square)),
            _ => None,
        }
    }

    pub fn checked_equal(&self, other: &Self) -> Option<bool> {
        if self == other { return Some(true); }
        if matches!(self.value, ExactValue::Sum(..)) || matches!(other.value, ExactValue::Sum(..)) { return None; }
        Some(false)
    }

    /// The value as one rational plus rational multiples of square roots, with
    /// no two roots a rational multiple of each other. Such roots and 1 are
    /// linearly independent over the rationals, so the value is zero exactly
    /// when the rational is zero and no root is left.
    fn independent_roots<E>(&self, minus: Option<&Self>,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<(BigRational, Vec<(BigRational, BigRational)>), StatisticsError<E>> {
        let mut offset = BigRational::zero();
        let mut roots = Vec::<(BigRational, BigRational)>::new();
        let mut pending = vec![(self, false)];
        pending.extend(minus.map(|value| (value, true)));
        while let Some((node, subtract)) = pending.pop() {
            let (part, negative, square) = match &node.value {
                ExactValue::Rational(value) => (value, false, None),
                ExactValue::Radical { offset, negative, square } => (offset, *negative, Some(square)),
                ExactValue::Sum(left, right) => {
                    pending.push((right, subtract)); pending.push((left, subtract));
                    continue;
                }
            };
            offset = arithmetic(&offset, part, if subtract { '-' } else { '+' }, charge)?;
            let Some(square) = square else { continue; };
            let mut coefficient = BigRational::one();
            if negative != subtract { coefficient = -coefficient; }
            let mut merged = false;
            for (known, root) in &mut roots {
                let quotient = arithmetic(square, root, '/', charge)?;
                match rational_square_root(&quotient, &mut *charge) {
                    Ok(factor) => {
                        let scaled = arithmetic(&coefficient, &factor, '*', charge)?;
                        *known = arithmetic(known, &scaled, '+', charge)?;
                        merged = true;
                        break;
                    }
                    Err(StatisticsError::IrrationalResult) => {}
                    Err(error) => return Err(error),
                }
            }
            if !merged { roots.push((coefficient, square.clone())); }
        }
        roots.retain(|(coefficient, _)| !coefficient.is_zero());
        Ok((offset, roots))
    }

    /// Rational bounds around the value. Each root is off by at most one unit
    /// in the last of `bits` binary places, before its coefficient.
    fn enclose<E>(offset: &BigRational, roots: &[(BigRational, BigRational)], bits: usize,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<(BigRational, BigRational), StatisticsError<E>> {
        let (mut low, mut high) = (offset.clone(), offset.clone());
        for (coefficient, square) in roots {
            charge(&[square.numer(), square.denom()], &[]).map_err(StatisticsError::Resource)?;
            let scaled: BigInt = (square.numer() * square.denom()) << (2 * bits);
            charge(&[&scaled], &[]).map_err(StatisticsError::Resource)?;
            let floor = scaled.sqrt();
            let denominator: BigInt = square.denom() << bits;
            let below = BigRational::new(floor.clone(), denominator.clone());
            let above = BigRational::new(floor + BigInt::one(), denominator);
            let a = arithmetic(coefficient, &below, '*', charge)?;
            let b = arithmetic(coefficient, &above, '*', charge)?;
            let (a, b) = if coefficient.is_negative() { (b, a) } else { (a, b) };
            low = arithmetic(&low, &a, '+', charge)?;
            high = arithmetic(&high, &b, '+', charge)?;
        }
        Ok((low, high))
    }

    /// Exact order of two values. The bounds separate every nonzero difference
    /// at some precision; `UndecidableOperation` only reports the fixed limit.
    pub fn exact_order<E>(&self, other: &Self,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<std::cmp::Ordering, StatisticsError<E>> {
        let (offset, roots) = self.independent_roots(Some(other), &mut charge)?;
        if roots.is_empty() { return Ok(offset.cmp(&BigRational::zero())); }
        for bits in Self::PRECISIONS {
            let (low, high) = Self::enclose(&offset, &roots, bits, &mut charge)?;
            if low.is_positive() { return Ok(std::cmp::Ordering::Greater); }
            if high.is_negative() { return Ok(std::cmp::Ordering::Less); }
        }
        Err(StatisticsError::UndecidableOperation)
    }

    const PRECISIONS: [usize; 6] = [64, 256, 1024, 4096, 16384, 65536];

    /// Nearest binary64 of the exact value, ties to even. No intermediate
    /// binary64 is formed: both exact bounds must round to the same result.
    pub fn nearest_binary64_bits<E>(&self,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Result<u64, crate::binary64_conversion::Binary64ConversionError>, StatisticsError<E>> {
        use crate::binary64_conversion::round_ratio_to_binary64_bits as round;
        let (offset, roots) = self.independent_roots(None, &mut charge)?;
        if roots.is_empty() { return Ok(round(&offset)); }
        for bits in Self::PRECISIONS {
            let (low, high) = Self::enclose(&offset, &roots, bits, &mut charge)?;
            if low.is_positive() == high.is_positive() && !low.is_zero() && !high.is_zero() {
                let nearest = round(&low);
                if nearest == round(&high) { return Ok(nearest); }
            }
        }
        Err(StatisticsError::UndecidableOperation)
    }

    /// A rational that lies on the same side of every step of `grid` as the
    /// exact value. `grid` must be monotone and constant between its steps.
    pub fn grid_representative<E>(&self, grid: impl Fn(&BigRational) -> BigRational,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<BigRational, StatisticsError<E>> {
        let (offset, roots) = self.independent_roots(None, &mut charge)?;
        if roots.is_empty() { return Ok(offset); }
        for bits in Self::PRECISIONS {
            let (low, high) = Self::enclose(&offset, &roots, bits, &mut charge)?;
            if grid(&low) == grid(&high) { return Ok(low); }
        }
        Err(StatisticsError::UndecidableOperation)
    }

    /// Count all exact magnitudes before creating an execution value. Unlike a
    /// stored root, an execution expression may contain multiple root nodes.
    pub fn magnitude_bytes(&self) -> Option<u64> {
        let mut pending = vec![self];
        let mut size = 0u64;
        while let Some(node) = pending.pop() {
            let add_ratio = |size: u64, ratio: &BigRational| {
                size.checked_add(ratio.numer().bits().div_ceil(8))?
                    .checked_add(ratio.denom().bits().div_ceil(8))
            };
            match &node.value {
                ExactValue::Rational(value) => size = add_ratio(size, value)?,
                ExactValue::Radical { offset, square, .. } => {
                    size = add_ratio(add_ratio(size, offset)?, square)?;
                }
                ExactValue::Sum(left, right) => { pending.push(right); pending.push(left); }
            }
        }
        Some(size)
    }

    /// Internal structural key for an expression that is not a stored root.
    /// It is never admitted by the persistence decoder.
    pub fn expression_key(&self) -> Vec<u8> {
        fn push_ratio(key: &mut Vec<u8>, value: &BigRational) {
            for number in [value.numer(), value.denom()] {
                let bytes = number.to_signed_bytes_be();
                key.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
                key.extend_from_slice(&bytes);
            }
        }
        let mut pending = vec![self];
        let mut key = Vec::new();
        while let Some(node) = pending.pop() {
            match &node.value {
                ExactValue::Rational(value) => { key.push(0); push_ratio(&mut key, value); }
                ExactValue::Radical { offset, negative, square } => {
                    key.extend([1, u8::from(*negative)]);
                    push_ratio(&mut key, offset); push_ratio(&mut key, square);
                }
                ExactValue::Sum(left, right) => { key.push(2); pending.push(right); pending.push(left); }
            }
        }
        key
    }

    /// Magnitude bytes of the normalized payload. A rational beside a root
    /// counts together with it.
    /// A general exact expression requires its own MathIR storage authority.
    pub fn root_magnitude_bytes(&self) -> Result<u64, ExactRootWireError> {
        let size = |value: &BigRational| value.numer().bits().div_ceil(8).checked_add(value.denom().bits().div_ceil(8));
        match &self.value {
            ExactValue::Rational(value) => size(value),
            ExactValue::Radical { offset, square, .. } if offset.is_zero() => size(square),
            ExactValue::Radical { offset, square, .. } => size(offset).zip(size(square)).and_then(|(offset, square)| offset.checked_add(square)),
            ExactValue::Sum(..) => return Err(ExactRootWireError::UnsupportedPayload),
        }.ok_or(ExactRootWireError::Component(crate::exact_components::ComponentError::Limit))
    }

    pub fn encode_root(&self) -> Result<Vec<u8>, ExactRootWireError> {
        self.encode_root_bounded(u64::MAX)
    }

    pub fn encode_root_bounded(&self, max_bytes: u64) -> Result<Vec<u8>, ExactRootWireError> {
        use crate::exact_components::{ComponentError, ExactComponents, ExactKind};
        let (tag, offset, value) = match &self.value {
            ExactValue::Rational(value) => (0, None, value),
            ExactValue::Radical { offset, negative, square } if offset.is_zero() => {
                (if *negative { 2 } else { 1 }, None, square)
            }
            ExactValue::Radical { offset, negative, square } => (if *negative { 4 } else { 3 }, Some(offset), square),
            ExactValue::Sum(..) => return Err(ExactRootWireError::UnsupportedPayload),
        };
        let mut out = EXACT_ROOT_HEADER.to_vec();
        out.push(tag);
        let ratio = |value: &BigRational, used: usize| {
            let remaining = max_bytes.checked_sub(used as u64).ok_or(ComponentError::Limit)?;
            ExactComponents::from_ratio_bounded(ExactKind::Rational, value, max_bytes)?.encode_for_storage(remaining, max_bytes)
        };
        if let Some(offset) = offset {
            if self.root_magnitude_bytes()? > max_bytes { return Err(ComponentError::Limit.into()); }
            let offset = ratio(offset, out.len() + 8)?;
            out.extend((offset.len() as u64).to_be_bytes());
            out.extend(offset);
        }
        let value = ratio(value, out.len())?;
        out.extend(value);
        Ok(out)
    }

    pub fn decode_root(bytes: &[u8], max_bytes: u64) -> Result<Self, ExactRootWireError> {
        use crate::exact_components::{ExactComponents, ExactKind};
        let (tag, payload) = bytes.strip_prefix(EXACT_ROOT_HEADER)
            .and_then(|payload| payload.split_first()).ok_or(ExactRootWireError::NonCanonical)?;
        let ratio = |payload: &[u8]| -> Result<BigRational, ExactRootWireError> {
            let components = ExactComponents::decode(payload, max_bytes)?;
            if components.kind() != ExactKind::Rational {
                return Err(ExactRootWireError::NonCanonical);
            }
            Ok(components.to_ratio(max_bytes)?)
        };
        let root = |square: &BigRational, negative: bool| {
            signed_root(square, negative, |_, _| Ok::<(), ()>(())).ok()
                .filter(|root| matches!(root.value, ExactValue::Radical { .. }))
                .ok_or(ExactRootWireError::NonCanonical)
        };
        let result = match tag {
            0 => Self::from_rational(ratio(payload)?),
            1 | 2 => root(&ratio(payload)?, *tag == 2)?,
            3 | 4 => {
                let (length, rest) = payload.split_first_chunk::<8>().ok_or(ExactRootWireError::NonCanonical)?;
                let (offset, square) = usize::try_from(u64::from_be_bytes(*length)).ok()
                    .and_then(|length| rest.split_at_checked(length)).ok_or(ExactRootWireError::NonCanonical)?;
                let offset = ratio(offset)?;
                // A root alone has its own tag, so one value has one payload.
                if offset.is_zero() { return Err(ExactRootWireError::NonCanonical); }
                let ExactValue::Radical { negative, square, .. } = root(&ratio(square)?, *tag == 4)?.value else {
                    return Err(ExactRootWireError::NonCanonical);
                };
                let value = Self { value: ExactValue::Radical { offset, negative, square } };
                if value.root_magnitude_bytes()? > max_bytes {
                    return Err(crate::exact_components::ComponentError::Limit.into());
                }
                value
            }
            _ => return Err(ExactRootWireError::NonCanonical),
        };
        if result.encode_root()? != bytes {
            return Err(ExactRootWireError::NonCanonical);
        }
        Ok(result)
    }
}

impl std::fmt::Display for ExactNumber {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.value {
            ExactValue::Rational(value) => write!(formatter, "{value}"),
            ExactValue::Radical { offset, negative, square } => {
                match (offset.is_zero(), *negative) {
                    (true, false) => {}
                    (true, true) => formatter.write_str("-")?,
                    (false, false) => write!(formatter, "{offset} + ")?,
                    (false, true) => write!(formatter, "{offset} - ")?,
                }
                write!(formatter, "√({square})")
            }
            ExactValue::Sum(left, right) => {
                let right = right.to_string();
                match right.strip_prefix('-') {
                    Some(right) => write!(formatter, "({left} - {right})"),
                    None => write!(formatter, "({left} + {right})"),
                }
            }
        }
    }
}

fn signed_root<E>(value: &BigRational, negative: bool,
    charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<ExactNumber, StatisticsError<E>> {
    if value.is_negative() { return Err(StatisticsError::NegativeRadicand); }
    match rational_square_root(value, charge) {
        Ok(root) => Ok(ExactNumber::from_rational(if negative { -root } else { root })),
        Err(StatisticsError::IrrationalResult) => Ok(ExactNumber { value: ExactValue::Radical {
            offset: BigRational::zero(), negative, square: value.clone(),
        } }),
        Err(error) => Err(error),
    }
}

/// Public numeric kernel for a declared exact result, including perfect squares.
pub fn exact_square_root<E>(value: &BigRational,
    charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<ExactNumber, StatisticsError<E>> {
    signed_root(value, false, charge)
}

pub fn exact_standard_deviation<E>(variance: &BigRational,
    charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<ExactNumber, StatisticsError<E>> {
    exact_square_root(variance, charge)
}

pub fn exact_correlation<E>(moments: &PairedMoments,
    mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<ExactNumber, StatisticsError<E>> {
    if moments.left_sum_squares.is_zero() || moments.right_sum_squares.is_zero() {
        return Err(StatisticsError::UndefinedCorrelation);
    }
    if moments.cross_product.is_zero() {
        return Ok(ExactNumber::from_rational(BigRational::zero()));
    }
    let product = arithmetic(&moments.left_sum_squares, &moments.right_sum_squares, '*', &mut charge)?;
    let square = arithmetic(&moments.cross_product, &moments.cross_product, '*', &mut charge)?;
    let radicand = arithmetic(&square, &product, '/', &mut charge)?;
    signed_root(&radicand, moments.cross_product.is_negative(), charge)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn values(xs: &[i64]) -> Vec<BigRational> { xs.iter().map(|x| BigRational::from_integer((*x).into())).collect() }
    fn work(_: &[&BigInt], _: &[&BigInt]) -> Result<(), ()> { Ok(()) }
    fn ratio(n: i64,d: i64) -> BigRational { BigRational::new(n.into(),d.into()) }
    #[test]
    fn exact_order_and_nearest_binary64_decide_sums_of_roots() {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let root = |n, d| exact_square_root(&ratio(n, d), work).unwrap();
        let whole = |n| ExactNumber::from_rational(ratio(n, 1));
        let sum = |a: &ExactNumber, b: &ExactNumber| a.add(b, work).unwrap();
        assert_eq!(root(2, 1).exact_order(&whole(1), work), Ok(Greater));
        assert_eq!(root(2, 1).exact_order(&root(3, 1), work), Ok(Less));
        assert_eq!(sum(&root(2, 1), &root(8, 1)).exact_order(&root(18, 1), work), Ok(Equal));
        assert_eq!(sum(&root(2, 1), &root(3, 1)).exact_order(&root(10, 1), work), Ok(Less));
        assert_eq!(sum(&root(1, 2), &root(1, 8)).exact_order(&root(9, 8), work), Ok(Equal));
        // sqrt(10^40 + 1) exceeds 10^20 by about 5e-21.
        let big = BigInt::from(10).pow(20);
        let near = exact_square_root(&BigRational::from_integer(&big * &big + 1), work).unwrap();
        assert_eq!(near.exact_order(&ExactNumber::from_rational(BigRational::from_integer(big)), work), Ok(Greater));
        for value in [2i64, 3, 5, 7, 10, 12345] {
            assert_eq!(root(value, 1).nearest_binary64_bits(work), Ok(Ok((value as f64).sqrt().to_bits())));
        }
        let golden = sum(&whole(1), &root(5, 1)).scale(&ratio(1, 2), work).unwrap();
        assert_eq!(golden.nearest_binary64_bits(work), Ok(Ok(1.618033988749895f64.to_bits())));
        let less = whole(0).add(&root(2, 1).scale(&ratio(-1, 1), work).unwrap(), work).unwrap();
        assert_eq!(less.nearest_binary64_bits(work), Ok(Ok((-(2f64.sqrt())).to_bits())));
    }

    #[test]
    fn t24_single_radical_preserves_exact_sign_and_equality() {
        let a = values(&[1,2,3]);
        let b = values(&[1,2,4]);
        let moments = paired_moments(&a, &b, work).unwrap();
        assert_eq!(exact_standard_deviation(&moments.right_variance, work).unwrap(),
            exact_square_root(&ratio(7,3), work).unwrap());
        assert_eq!(exact_correlation(&moments, work).unwrap(),
            exact_square_root(&ratio(27,28), work).unwrap());
        let reverse = paired_moments(&a, &values(&[-1,-2,-4]), work).unwrap();
        assert_eq!(exact_correlation(&reverse, work).unwrap(),
            signed_root(&ratio(27,28), true, work).unwrap());
        assert_eq!(exact_standard_deviation(&ratio(28,12), work).unwrap(), exact_standard_deviation(&ratio(7,3), work).unwrap());
        assert_eq!(exact_standard_deviation(&ratio(4,9), work).unwrap(), ExactNumber::from_rational(ratio(2,3)));
        let constant = paired_moments(&a, &values(&[5,5,5]), work).unwrap();
        assert_eq!(exact_correlation(&constant, work), Err(StatisticsError::UndefinedCorrelation));
    }

    #[test]
    fn roots_with_a_square_ratio_add_to_one_root() {
        let root = |n: i64, d: i64, sign: i64| exact_square_root(&ratio(n, d), work).unwrap().scale(&ratio(sign, 1), work).unwrap();
        let mut total = root(2, 1, 1);
        for step in 2..=5 {
            total = total.add(&root(2, 1, 1), work).unwrap();
            assert_eq!(total, root(2 * step * step, 1, 1));
            assert!(total.encode_root().is_ok());
        }
        assert_eq!(root(2, 1, 1).add(&root(8, 1, -1), work).unwrap(), root(2, 1, -1));
        assert_eq!(root(8, 1, -1).add(&root(2, 1, 1), work).unwrap(), root(2, 1, -1));
        assert_eq!(root(8, 1, 1).add(&root(2, 1, -1), work).unwrap(), root(2, 1, 1));
        assert_eq!(root(1, 2, 1).add(&root(2, 1, 1), work).unwrap(), root(9, 2, 1));
        // 1 + √2 and 3 - √2 meet at 4, and √2 + √3 stays a sum of two roots.
        let left = root(2, 1, 1).add_rational(&ratio(1, 1), work).unwrap();
        let right = root(2, 1, -1).add_rational(&ratio(3, 1), work).unwrap();
        assert_eq!(left.add(&right, work).unwrap(), ExactNumber::from_rational(ratio(4, 1)));
        assert!(root(2, 1, 1).add(&root(3, 1, 1), work).unwrap().encode_root().is_err());
    }

    #[test]
    fn declared_exact_result_survives_simplification_and_conversion() {
        let sum = exact_square_root(&ratio(9,4), work).unwrap()
            .add_rational(&ratio(5,1), work).unwrap();
        assert_eq!(ExactNumber::RESULT_TYPE, "정확수");
        assert_eq!(sum.to_string(), "13/2");
        assert_eq!(sum.to_rational(), Ok(ratio(13,2)));
        let irrational = exact_square_root(&ratio(7,3), work).unwrap()
            .add_rational(&ratio(5,1), work).unwrap();
        assert_eq!(irrational.to_rational(), Err(RationalConversionError::Irrational));
        let undecidable = exact_square_root(&ratio(2,1), work).unwrap()
            .add(&exact_square_root(&ratio(3,1), work).unwrap(), work).unwrap();
        assert_eq!(undecidable.to_rational(), Err(RationalConversionError::Undecidable));
        assert_ne!(RationalConversionError::Irrational.code(), RationalConversionError::Undecidable.code());
        assert_eq!(sum.declared_result_type(), irrational.declared_result_type());
        assert_eq!(sum.declared_result_type(), undecidable.declared_result_type());
        assert_eq!(undecidable.add_rational(&ratio(5,1), work).unwrap().to_rational(),
            Err(RationalConversionError::Undecidable));
        let positive = exact_square_root(&ratio(7,3), work).unwrap();
        let negative = signed_root(&ratio(7,3), true, work).unwrap();
        assert_eq!(positive.add(&negative, work).unwrap().to_rational(), Ok(ratio(0,1)));
        assert_eq!(positive.add(&positive, work).unwrap(), exact_square_root(&ratio(28,3), work).unwrap());
        assert_eq!(exact_square_root(&ratio(-1,1), work), Err(StatisticsError::NegativeRadicand));
    }

    #[test]
    fn exact_root_scaling_and_products_keep_normalized_identity() {
        let root = exact_square_root(&ratio(21, 1), work).unwrap();
        let denominator = ExactNumber::from_rational(ratio(3, 1));
        let divided = root.divide(&denominator, work).unwrap();
        let equivalent = exact_square_root(&ratio(7, 3), work).unwrap();
        assert_eq!(divided.checked_equal(&equivalent), Some(true));
        let shifted = divided.add_rational(&ratio(5, 1), work).unwrap();
        assert_eq!(shifted.to_rational(), Err(RationalConversionError::Irrational));
        let sqrt_two = exact_square_root(&ratio(2, 1), work).unwrap();
        assert_eq!(sqrt_two.multiply(&sqrt_two, work).unwrap().to_rational(), Ok(ratio(2, 1)));
        assert_eq!(sqrt_two.divide(&sqrt_two, work).unwrap().to_rational(), Ok(ratio(1, 1)));
        let zero = ExactNumber::from_rational(ratio(0, 1));
        assert_eq!(sqrt_two.divide(&zero, work), Err(StatisticsError::DivisionByZero));
        let sum = sqrt_two.add(&exact_square_root(&ratio(3, 1), work).unwrap(), work).unwrap();
        assert_eq!(sum.to_rational(), Err(RationalConversionError::Undecidable));
        assert_ne!(sum.expression_key(), shifted.expression_key());
        let half = sum.divide(&ExactNumber::from_rational(ratio(2, 1)), work).unwrap();
        assert_eq!(half.to_string(), "(√(1/2) + √(3/4))");
        assert_eq!(half.add(&half, work).unwrap().exact_order(&sum, work), Ok(std::cmp::Ordering::Equal));
        assert_eq!(sum.scale(&ratio(0, 1), work).unwrap().to_rational(), Ok(ratio(0, 1)));
    }

    #[test]
    fn exact_root_wire_uses_declared_owner_even_for_rational_payload() {
        use crate::exact_components::{ExactComponents, ExactKind};
        let root = exact_square_root(&ratio(9,4), work).unwrap()
            .add_rational(&ratio(5,1), work).unwrap();
        let irrational = exact_square_root(&ratio(7,3), work).unwrap();
        let negative = signed_root(&ratio(7,3), true, work).unwrap();
        let ordinary_rational = ExactComponents::from_ratio(ExactKind::Rational, &ratio(13,2)).unwrap().encode().unwrap();
        for value in [root, irrational, negative] {
            let bytes = value.encode_root().unwrap();
            assert!(bytes.starts_with(EXACT_ROOT_HEADER));
            assert_ne!(bytes, ordinary_rational);
            assert_eq!(ExactNumber::decode_root(&bytes, 4096), Ok(value));
            let mut invalid = bytes.clone();
            invalid.push(0);
            assert!(ExactNumber::decode_root(&invalid, 4096).is_err());
        }
        // A perfect square has a single canonical payload under the exact owner.
        let mut invalid = EXACT_ROOT_HEADER.to_vec();
        invalid.push(1);
        invalid.extend(ExactComponents::from_ratio(ExactKind::Rational, &ratio(9,4)).unwrap().encode().unwrap());
        assert_eq!(ExactNumber::decode_root(&invalid, 4096), Err(ExactRootWireError::NonCanonical));
    }

    #[test]
    fn a_rational_beside_one_root_has_one_payload() {
        use crate::exact_components::{ExactComponents, ExactKind};
        let root = |value: BigRational| exact_square_root(&value, work).unwrap();
        let part = |value: BigRational| ExactComponents::from_ratio(ExactKind::Rational, &value).unwrap().encode().unwrap();
        let wire = |tag: u8, offset: BigRational, square: BigRational| {
            let offset = part(offset);
            [EXACT_ROOT_HEADER, &[tag], &(offset.len() as u64).to_be_bytes(), &offset, &part(square)].concat()
        };
        // (1+√5)/2 and 1/2+√(5/4) are the same value with the same payload.
        let golden = root(ratio(5, 1)).add_rational(&ratio(1, 1), work).unwrap().scale(&ratio(1, 2), work).unwrap();
        let written = root(ratio(5, 4)).add_rational(&ratio(1, 2), work).unwrap();
        assert_eq!(golden.encode_root(), written.encode_root());
        assert_eq!(golden.encode_root().unwrap(), wire(3, ratio(1, 2), ratio(5, 4)));
        let below = root(ratio(2, 1)).scale(&ratio(-2, 1), work).unwrap().add_rational(&ratio(3, 1), work).unwrap();
        assert_eq!(below.encode_root().unwrap(), wire(4, ratio(3, 1), ratio(8, 1)));
        assert_eq!(below.to_string(), "3 - √(8)");
        for value in [golden, below] {
            let bytes = value.encode_root().unwrap();
            assert_eq!(ExactNumber::decode_root(&bytes, 4096), Ok(value));
            for length in 0..bytes.len() { assert!(ExactNumber::decode_root(&bytes[..length], 4096).is_err(), "{length}"); }
            assert!(ExactNumber::decode_root(&[bytes.as_slice(), &[0]].concat(), 4096).is_err());
        }
        // A zero rational, a radicand that has no root or a rational one, a
        // wrong length and an unknown tag are refused.
        for bytes in [wire(3, ratio(0, 1), ratio(2, 1)), wire(4, ratio(0, 1), ratio(2, 1)), wire(3, ratio(1, 1), ratio(0, 1)),
            wire(3, ratio(1, 1), ratio(-2, 1)), wire(4, ratio(1, 1), ratio(9, 4)), wire(5, ratio(1, 1), ratio(2, 1))] {
            assert_eq!(ExactNumber::decode_root(&bytes, 4096), Err(ExactRootWireError::NonCanonical));
        }
        let mut long = wire(3, ratio(1, 1), ratio(2, 1));
        let at = EXACT_ROOT_HEADER.len() + 1;
        long[at] = 0xff;
        assert_eq!(ExactNumber::decode_root(&long, 4096), Err(ExactRootWireError::NonCanonical));
        // The root alone keeps the payload that it had before.
        assert_eq!(root(ratio(8, 1)).encode_root().unwrap(), [EXACT_ROOT_HEADER, &[1], &part(ratio(8, 1))].concat());
        // Both parts count toward one limit.
        let wide = root(BigRational::from_integer(BigInt::from(2) << 800)).add_rational(&BigRational::from_integer((BigInt::one() << 800) + 1), work).unwrap();
        let size = wide.root_magnitude_bytes().unwrap();
        assert!(size > 200);
        assert_eq!(wide.encode_root_bounded(size - 1), Err(crate::exact_components::ComponentError::Limit.into()));
        // Two different roots are still not stored.
        let two = root(ratio(2, 1)).add(&root(ratio(3, 1)), work).unwrap();
        assert_eq!(two.encode_root(), Err(ExactRootWireError::UnsupportedPayload));
        assert_eq!(two.add(&root(ratio(3, 1)).scale(&ratio(-1, 1), work).unwrap(), work).unwrap().encode_root(), Err(ExactRootWireError::UnsupportedPayload));
    }

    #[test]
    fn t24_exact_and_undefined_edges() {
        let a=values(&[1,2,3]); let b=values(&[1,2,4]); let c=values(&[5,5,5]);
        let same=paired_moments(&a,&a,work).unwrap(); assert_eq!(same.left_variance,ratio(1,1));
        assert_eq!(exact_square_root(&same.left_variance,work).unwrap().to_rational(),Ok(ratio(1,1)));
        assert_eq!(exact_correlation(&same,work).unwrap().to_rational(),Ok(ratio(1,1)));
        let reverse=paired_moments(&a,&values(&[3,2,1]),work).unwrap(); assert_eq!(exact_correlation(&reverse,work).unwrap().to_rational(),Ok(ratio(-1,1)));
        let mixed=paired_moments(&a,&b,work).unwrap(); assert_eq!(mixed.right_variance,ratio(7,3));
        assert_eq!(&mixed.cross_product*&mixed.cross_product/(&mixed.left_sum_squares*&mixed.right_sum_squares),ratio(27,28));
        assert_eq!(exact_correlation(&mixed,work).unwrap().to_rational(),Err(RationalConversionError::Irrational));
        let orthogonal=paired_moments(&values(&[-1,0,1]),&values(&[1,-2,1]),work).unwrap();
        assert_eq!(exact_correlation(&orthogonal,work).unwrap().to_rational(),Ok(ratio(0,1)));
        let constant=paired_moments(&a,&c,work).unwrap(); assert_eq!(constant.right_variance,ratio(0,1));
        assert_eq!(exact_square_root(&constant.right_variance,work).unwrap().to_rational(),Ok(ratio(0,1)));
        assert_eq!(exact_correlation(&constant,work),Err(StatisticsError::UndefinedCorrelation));
        assert_eq!(paired_moments(&a,&[],work),Err(StatisticsError::PairLengthMismatch));
        assert_eq!(paired_moments(&[ratio(1,1)],&[ratio(1,1)],work),Err(StatisticsError::TooFewSamples));
        assert_eq!(paired_moments(&a,&b,|_,_|Err(7)),Err(StatisticsError::Resource(7)));
    }
}