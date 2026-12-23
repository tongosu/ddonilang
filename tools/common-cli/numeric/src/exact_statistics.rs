//! Exact statistical moments. Public names, return owners and failure
//! presentation are admitted separately by the language registration owner.
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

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

/// The versioned rational/single-root payload. Exact expressions beyond a
/// single root remain with their MathIR owner.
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
            _ => Ok(Self { value: ExactValue::Sum(Box::new(self.clone()), Box::new(other.clone())) }),
        }
    }

    /// Scale a normalized exact value by a rational without rounding.
    pub fn scale<E>(&self, factor: &BigRational,
        mut charge: impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        if factor.is_zero() {
            charge(&[factor.numer(), factor.denom()], &[]).map_err(StatisticsError::Resource)?;
            return Ok(Self::from_rational(BigRational::zero()));
        }
        match &self.value {
            ExactValue::Rational(value) =>
                Ok(Self::from_rational(arithmetic(value, factor, '*', &mut charge)?)),
            ExactValue::Radical { offset, negative, square } => {
                let offset = arithmetic(offset, factor, '*', &mut charge)?;
                let factor_square = arithmetic(factor, factor, '*', &mut charge)?;
                let square = arithmetic(square, &factor_square, '*', &mut charge)?;
                Ok(Self { value: ExactValue::Radical {
                    offset, negative: *negative != factor.is_negative(), square,
                } })
            }
            ExactValue::Sum(..) => Err(StatisticsError::UndecidableOperation),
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
            _ => Err(StatisticsError::UndecidableOperation),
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
            _ => Err(StatisticsError::UndecidableOperation),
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

    /// Magnitude bytes of the normalized rational or single radical payload.
    /// A general exact expression requires its own MathIR storage authority.
    pub fn root_magnitude_bytes(&self) -> Result<u64, ExactRootWireError> {
        let value = match &self.value {
            ExactValue::Rational(value) => value,
            ExactValue::Radical { offset, square, .. } if offset.is_zero() => square,
            _ => return Err(ExactRootWireError::UnsupportedPayload),
        };
        value.numer().bits().div_ceil(8).checked_add(value.denom().bits().div_ceil(8))
            .ok_or(ExactRootWireError::Component(crate::exact_components::ComponentError::Limit))
    }

    pub fn encode_root(&self) -> Result<Vec<u8>, ExactRootWireError> {
        self.encode_root_bounded(u64::MAX)
    }

    pub fn encode_root_bounded(&self, max_bytes: u64) -> Result<Vec<u8>, ExactRootWireError> {
        use crate::exact_components::{ComponentError, ExactComponents, ExactKind};
        let (tag, value) = match &self.value {
            ExactValue::Rational(value) => (0, value),
            ExactValue::Radical { offset, negative, square } if offset.is_zero() => {
                (if *negative { 2 } else { 1 }, square)
            }
            _ => return Err(ExactRootWireError::UnsupportedPayload),
        };
        let mut out = EXACT_ROOT_HEADER.to_vec();
        out.push(tag);
        let remaining = max_bytes.checked_sub(out.len() as u64).ok_or(ComponentError::Limit)?;
        out.extend(ExactComponents::from_ratio_bounded(ExactKind::Rational, value, max_bytes)?.encode_for_storage(remaining, max_bytes)?);
        Ok(out)
    }

    pub fn decode_root(bytes: &[u8], max_bytes: u64) -> Result<Self, ExactRootWireError> {
        use crate::exact_components::{ExactComponents, ExactKind};
        let (tag, payload) = bytes.strip_prefix(EXACT_ROOT_HEADER)
            .and_then(|payload| payload.split_first()).ok_or(ExactRootWireError::NonCanonical)?;
        let components = ExactComponents::decode(payload, max_bytes)?;
        if components.kind() != ExactKind::Rational {
            return Err(ExactRootWireError::NonCanonical);
        }
        let value = components.to_ratio(max_bytes)?;
        let result = match tag {
            0 => Self::from_rational(value),
            1 | 2 => {
                let root = signed_root(&value, *tag == 2, |_, _| Ok::<(), ()>(()))
                    .map_err(|_| ExactRootWireError::NonCanonical)?;
                if !matches!(root.value, ExactValue::Radical { .. }) {
                    return Err(ExactRootWireError::NonCanonical);
                }
                root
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
                if !offset.is_zero() { write!(formatter, "{offset} + ")?; }
                if *negative { formatter.write_str("-")?; }
                write!(formatter, "√({square})")
            }
            ExactValue::Sum(left, right) => write!(formatter, "({left} + {right})"),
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