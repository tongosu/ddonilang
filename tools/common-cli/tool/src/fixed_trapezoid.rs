//! Fixed-point calculus shared by the checked and legacy workflows.

pub trait Arithmetic {
    type Scalar: Copy;
    type Error;

    fn integer(&self, number: i64) -> Self::Scalar;
    fn abs(&self, value: Self::Scalar) -> Result<Self::Scalar, Self::Error>;
    fn add(&self, left: Self::Scalar, right: Self::Scalar) -> Result<Self::Scalar, Self::Error>;
    fn sub(&self, left: Self::Scalar, right: Self::Scalar) -> Result<Self::Scalar, Self::Error>;
    fn mul(&self, left: Self::Scalar, right: Self::Scalar) -> Result<Self::Scalar, Self::Error>;
    fn div(&self, left: Self::Scalar, right: Self::Scalar) -> Result<Self::Scalar, Self::Error>;
}

pub fn refine_second_order<A: Arithmetic>(
    arithmetic: &A,
    fine: A::Scalar,
    coarse: A::Scalar,
) -> Result<(A::Scalar, A::Scalar), A::Error> {
    let three = arithmetic.integer(3);
    let delta = arithmetic.sub(fine, coarse)?;
    let correction = arithmetic.div(delta, three)?;
    let refined = arithmetic.add(fine, correction)?;
    let error = arithmetic.div(arithmetic.abs(delta)?, three)?;
    Ok((refined, error))
}

pub fn central_difference<A, D>(
    arithmetic: &A,
    point: A::Scalar,
    step: A::Scalar,
    mut sample: impl FnMut(A::Scalar) -> Result<(A::Scalar, D), A::Error>,
    mut mismatch: impl FnMut(D, D) -> A::Error,
) -> Result<(A::Scalar, A::Scalar, D), A::Error>
where
    A: Arithmetic,
    D: Copy + PartialEq,
{
    let two = arithmetic.integer(2);
    let mut slope = |step| {
        let plus = arithmetic.add(point, step)?;
        let minus = arithmetic.sub(point, step)?;
        let (upper, upper_dim) = sample(plus)?;
        let (lower, lower_dim) = sample(minus)?;
        if upper_dim != lower_dim {
            return Err(mismatch(upper_dim, lower_dim));
        }
        let denominator = arithmetic.mul(step, two)?;
        Ok((arithmetic.div(arithmetic.sub(upper, lower)?, denominator)?, upper_dim))
    };
    let (fine, dimension) = slope(step)?;
    // The second sample width is a separate operation in both callers.
    // The legacy policy counts saturation at each operation.
    let wide_step = arithmetic.mul(step, two)?;
    let (coarse, _) = slope(wide_step)?;
    let (value, error) = refine_second_order(arithmetic, fine, coarse)?;
    Ok((value, error, dimension))
}

pub fn integrate<A, D>(
    arithmetic: &A,
    start: A::Scalar,
    end: A::Scalar,
    segments: usize,
    mut sample: impl FnMut(A::Scalar) -> Result<(A::Scalar, D), A::Error>,
    mismatch: impl FnOnce(D, D) -> A::Error,
    zero_segments: impl FnOnce() -> A::Error,
) -> Result<(A::Scalar, Option<D>), A::Error>
where
    A: Arithmetic,
    D: Copy + PartialEq,
{
    if segments == 0 {
        return Err(zero_segments());
    }
    let interval = arithmetic.sub(end, start)?;
    let step = arithmetic.div(interval, arithmetic.integer(segments as i64))?;
    let mut dimension = None;
    let mut sum = arithmetic.integer(0);
    for index in 0..=segments {
        let offset = arithmetic.mul(step, arithmetic.integer(index as i64))?;
        let (value, unit) = sample(arithmetic.add(start, offset)?)?;
        if let Some(expected) = dimension {
            if unit != expected {
                return Err(mismatch(expected, unit));
            }
        } else {
            dimension = Some(unit);
        }
        let weight = arithmetic.integer(if index == 0 || index == segments { 1 } else { 2 });
        sum = arithmetic.add(sum, arithmetic.mul(value, weight)?)?;
    }
    let weighted = arithmetic.mul(sum, step)?;
    Ok((arithmetic.div(weighted, arithmetic.integer(2))?, dimension))
}

pub const BISECTION_BRACKET_MESSAGE: &str =
    "E_CALC_NUMERIC_BRACKET_SIGN: 수치해.이분법 하한/상한 함수값의 부호가 달라야 합니다";

pub fn bisection<A, D>(
    arithmetic: &A,
    lower: (A::Scalar, D),
    upper: (A::Scalar, D),
    iterations: usize,
    mut sample: impl FnMut((A::Scalar, D)) -> Result<(A::Scalar, D), A::Error>,
    mismatch: impl Fn(D, D) -> A::Error,
    same_sign: impl FnOnce() -> A::Error,
) -> Result<((A::Scalar, D), (A::Scalar, D), usize), A::Error>
where
    A: Arithmetic,
    A::Scalar: Ord,
    D: Copy + PartialEq,
{
    let (mut lower, mut upper) = if upper.0 < lower.0 { (upper, lower) } else { (lower, upper) };
    let mut f_lower = sample(lower)?;
    let mut f_upper = sample(upper)?;
    let zero = arithmetic.integer(0);
    let same_dimension = |left, right| {
        if left == right { Ok(()) } else { Err(mismatch(left, right)) }
    };
    same_dimension(f_lower.1, f_upper.1)?;
    if f_lower.0 == zero {
        return Ok((lower, f_lower, 0));
    }
    if f_upper.0 == zero {
        return Ok((upper, f_upper, 0));
    }
    if f_lower.0.cmp(&zero) == f_upper.0.cmp(&zero) {
        return Err(same_sign());
    }

    let two = arithmetic.integer(2);
    let (mut root, mut residual, mut used) = (lower, f_lower, 0);
    for index in 1..=iterations {
        let mid = (arithmetic.div(arithmetic.add(lower.0, upper.0)?, two)?, lower.1);
        let f_mid = sample(mid)?;
        same_dimension(f_lower.1, f_mid.1)?;
        root = mid;
        residual = (arithmetic.abs(f_mid.0)?, f_mid.1);
        used = index;
        if f_mid.0 == zero {
            break;
        }
        if f_lower.0.cmp(&zero) != f_mid.0.cmp(&zero) {
            upper = mid;
            f_upper = f_mid;
        } else {
            lower = mid;
            f_lower = f_mid;
        }
        same_dimension(f_lower.1, f_upper.1)?;
    }
    Ok((root, residual, used))
}
