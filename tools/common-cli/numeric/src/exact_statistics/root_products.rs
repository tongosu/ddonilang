//! Products, rational multiples and quotients of values that carry several
//! square roots. The parent keeps deciding order, equality and rounding; this
//! file only rewrites a result back into the parent's existing shapes, so no
//! storage form is added. No radicand is factored: gcds are enough.
use super::{arithmetic, rational_square_root, ExactNumber, ExactValue, StatisticsError};
use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

/// Independent roots allowed in one intermediate value. Products can double
/// the count at each step, so a fixed stop keeps the work bounded.
const MAX_ROOTS: usize = 64;

/// `coefficient * sqrt(square)`; the coefficient is nonzero.
type Root = (BigRational, BigRational);

/// A rational plus roots with no two a rational multiple of each other.
struct Parts { offset: BigRational, roots: Vec<Root> }

impl Parts {
    fn of<E>(value: &ExactNumber,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        let (offset, roots) = value.independent_roots(None, charge)?;
        Ok(Self { offset, roots })
    }

    /// Add `coefficient * sqrt(square)` and keep the roots independent.
    fn push<E>(&mut self, coefficient: BigRational, square: BigRational,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<(), StatisticsError<E>> {
        if coefficient.is_zero() || square.is_zero() { return Ok(()); }
        if let Some(root) = rational_root(&square, charge)? {
            let whole = arithmetic(&coefficient, &root, '*', charge)?;
            self.offset = arithmetic(&self.offset, &whole, '+', charge)?;
            return Ok(());
        }
        for index in 0..self.roots.len() {
            let quotient = arithmetic(&square, &self.roots[index].1, '/', charge)?;
            let Some(factor) = rational_root(&quotient, charge)? else { continue; };
            let scaled = arithmetic(&coefficient, &factor, '*', charge)?;
            let merged = arithmetic(&self.roots[index].0, &scaled, '+', charge)?;
            if merged.is_zero() { self.roots.remove(index); } else { self.roots[index].0 = merged; }
            return Ok(());
        }
        if self.roots.len() == MAX_ROOTS { return Err(StatisticsError::UndecidableOperation); }
        self.roots.push((coefficient, square));
        Ok(())
    }

    fn times<E>(&self, other: &Self,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<Self, StatisticsError<E>> {
        let mut result = Self {
            offset: arithmetic(&self.offset, &other.offset, '*', charge)?, roots: Vec::new(),
        };
        for (left, right) in [(self, other), (other, self)] {
            if right.offset.is_zero() { continue; }
            for (coefficient, square) in &left.roots {
                let scaled = arithmetic(coefficient, &right.offset, '*', charge)?;
                result.push(scaled, square.clone(), charge)?;
            }
        }
        for (a, x) in &self.roots {
            for (b, y) in &other.roots {
                let coefficient = arithmetic(a, b, '*', charge)?;
                let square = arithmetic(x, y, '*', charge)?;
                result.push(coefficient, square, charge)?;
            }
        }
        Ok(result)
    }

    /// Back to the shapes the parent already owns: a rational, one shifted
    /// root, or a sum of those.
    fn into_number<E>(self,
        charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
    ) -> Result<ExactNumber, StatisticsError<E>> {
        let mut offset = self.offset;
        let mut result: Option<ExactNumber> = None;
        for (coefficient, square) in self.roots {
            let factor = arithmetic(&coefficient, &coefficient, '*', charge)?;
            let next = ExactNumber { value: ExactValue::Radical {
                // The first root carries the rational part.
                offset: std::mem::replace(&mut offset, BigRational::zero()),
                negative: coefficient.is_negative(),
                square: arithmetic(&square, &factor, '*', charge)?,
            } };
            result = Some(match result {
                None => next,
                Some(sum) => ExactNumber { value: ExactValue::Sum(Box::new(sum), Box::new(next)) },
            });
        }
        Ok(result.unwrap_or_else(|| ExactNumber::from_rational(offset)))
    }
}

pub(super) fn multiply<E>(left: &ExactNumber, right: &ExactNumber,
    charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<ExactNumber, StatisticsError<E>> {
    let (left, right) = (Parts::of(left, charge)?, Parts::of(right, charge)?);
    left.times(&right, charge)?.into_number(charge)
}

/// Each step multiplies above and below by the value in which one member of a
/// coprime base of the radicands has its root negated. The lower side loses
/// that member, so the loop ends with a rational below.
pub(super) fn divide<E>(left: &ExactNumber, right: &ExactNumber,
    charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<ExactNumber, StatisticsError<E>> {
    let (mut upper, mut lower) = (Parts::of(left, charge)?, Parts::of(right, charge)?);
    if lower.offset.is_zero() && lower.roots.is_empty() { return Err(StatisticsError::DivisionByZero); }
    while !lower.roots.is_empty() {
        // sqrt(p/q) and sqrt(p*q) differ by a rational factor.
        let mut radicands = Vec::with_capacity(lower.roots.len());
        for (_, square) in &lower.roots {
            charge(&[square.numer(), square.denom()], &[]).map_err(StatisticsError::Resource)?;
            radicands.push(square.numer() * square.denom());
        }
        let base = nonsquare_coprime_base(radicands.clone(), charge)?;
        let mut flips = Vec::new();
        for member in &base {
            flips.clear();
            for radicand in &radicands { flips.push(odd_power(radicand, member, charge)?); }
            if flips.contains(&true) { break; }
        }
        // Independent nonsquare radicands always contain such a member.
        if !flips.contains(&true) { return Err(StatisticsError::UndecidableOperation); }
        let conjugate = Parts {
            offset: lower.offset.clone(),
            roots: lower.roots.iter().zip(&flips)
                .map(|((c, square), flip)| (if *flip { -c.clone() } else { c.clone() }, square.clone())).collect(),
        };
        upper = upper.times(&conjugate, charge)?;
        lower = lower.times(&conjugate, charge)?;
    }
    if lower.offset.is_zero() { return Err(StatisticsError::DivisionByZero); }
    let inverse = arithmetic(&BigRational::one(), &lower.offset, '/', charge)?;
    upper.times(&Parts { offset: inverse, roots: Vec::new() }, charge)?.into_number(charge)
}

fn rational_root<E>(value: &BigRational,
    charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<Option<BigRational>, StatisticsError<E>> {
    match rational_square_root(value, &mut *charge) {
        Ok(root) => Ok(Some(root)),
        Err(StatisticsError::IrrationalResult) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether the member divides the radicand an odd number of times.
fn odd_power<E>(radicand: &BigInt, member: &BigInt,
    charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<bool, StatisticsError<E>> {
    let (mut rest, mut odd) = (radicand.clone(), false);
    loop {
        charge(&[&rest, member], &[]).map_err(StatisticsError::Resource)?;
        let (quotient, remainder) = rest.div_rem(member);
        if !remainder.is_zero() { return Ok(odd); }
        rest = quotient;
        odd = !odd;
    }
}

/// Pairwise coprime integers whose products give every input. Perfect squares
/// are dropped because they never carry a root.
fn nonsquare_coprime_base<E>(mut pending: Vec<BigInt>,
    charge: &mut impl FnMut(&[&BigInt], &[&BigInt]) -> Result<(), E>,
) -> Result<Vec<BigInt>, StatisticsError<E>> {
    let mut base: Vec<BigInt> = Vec::new();
    'next: while let Some(value) = pending.pop() {
        if value.is_one() { continue; }
        for index in 0..base.len() {
            charge(&[&base[index], &value], &[]).map_err(StatisticsError::Resource)?;
            let common = base[index].gcd(&value);
            if common.is_one() { continue; }
            if base[index] == value { continue 'next; }
            let known = base.swap_remove(index);
            pending.push(&known / &common);
            pending.push(&value / &common);
            pending.push(common);
            continue 'next;
        }
        base.push(value);
    }
    let mut nonsquare = Vec::with_capacity(base.len());
    for value in base {
        let value = BigRational::from_integer(value);
        if rational_root(&value, charge)?.is_none() { nonsquare.push(value.to_integer()); }
    }
    Ok(nonsquare)
}

#[cfg(test)]
mod tests {
    use super::super::{exact_square_root, ExactNumber, StatisticsError};
    use num_bigint::BigInt;
    use num_rational::BigRational;
    use std::cmp::Ordering::Equal;

    fn work(_: &[&BigInt], _: &[&BigInt]) -> Result<(), ()> { Ok(()) }
    fn whole(n: i64) -> ExactNumber { ExactNumber::from_rational(BigRational::from_integer(n.into())) }
    fn root(n: i64) -> ExactNumber { exact_square_root(&BigRational::from_integer(n.into()), work).unwrap() }
    fn sum(values: &[ExactNumber]) -> ExactNumber {
        values.iter().skip(1).fold(values[0].clone(), |total, value| total.add(value, work).unwrap())
    }
    fn times(n: i64, value: &ExactNumber) -> ExactNumber { value.scale(&BigRational::from_integer(n.into()), work).unwrap() }
    fn same(a: &ExactNumber, b: &ExactNumber) { assert_eq!(a.exact_order(b, work), Ok(Equal), "{a} and {b}"); }

    #[test]
    fn sums_of_roots_multiply_divide_and_scale() {
        let x = sum(&[whole(1), root(2)]);
        same(&x.multiply(&x, work).unwrap(), &sum(&[whole(3), times(2, &root(2))]));
        same(&whole(1).divide(&x, work).unwrap(), &sum(&[root(2), whole(-1)]));
        let conjugates = sum(&[whole(7), root(5)]).multiply(&sum(&[whole(7), times(-1, &root(5))]), work).unwrap();
        assert_eq!(conjugates.to_rational(), Ok(BigRational::from_integer(44.into())));
        // Radicands that share factors pairwise still have a conjugate.
        let y = sum(&[root(6), root(10), root(15)]);
        same(&y.divide(&y, work).unwrap(), &whole(1));
        same(&times(-2, &y), &sum(&[root(24), root(40), root(60)]).scale(&BigRational::from_integer((-1).into()), work).unwrap());
    }

    #[test]
    fn a_hidden_zero_is_reported_as_division_by_zero() {
        let zero = sum(&[root(2), root(8), times(-1, &root(18)), root(3), times(-1, &root(3))]);
        assert_eq!(whole(1).divide(&zero, work), Err(StatisticsError::DivisionByZero));
    }

    #[test]
    fn every_step_asks_the_work_owner() {
        // Whatever the allowance, the operation stops at it and never panics.
        let x = sum(&[whole(1), root(2), root(3), root(5)]);
        let count = |limit: usize, divide: bool| {
            let mut used = 0;
            let charge = |_: &[&BigInt], _: &[&BigInt]| { used += 1; if used > limit { Err(()) } else { Ok(()) } };
            let result = if divide { whole(1).divide(&x, charge) } else { x.multiply(&x, charge) };
            (result.is_ok(), used)
        };
        for divide in [false, true] {
            let (done, needed) = count(usize::MAX, divide);
            assert!(done && needed > 40);
            for limit in 0..needed { assert_eq!(count(limit, divide), (false, limit + 1)); }
            assert_eq!(count(needed, divide), (true, needed));
        }
    }

    #[test]
    fn too_many_roots_stop_instead_of_growing() {
        let primes = [2, 3, 5, 7, 11, 13, 17];
        let mut product = whole(1);
        let mut stopped = false;
        for prime in primes {
            match product.multiply(&sum(&[whole(1), root(prime)]), work) {
                Ok(next) => product = next,
                Err(error) => { assert_eq!(error, StatisticsError::UndecidableOperation); stopped = true; }
            }
        }
        assert!(stopped);
    }
}
