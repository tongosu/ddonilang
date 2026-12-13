//! Intersection of linear inequalities, independent of Fixed64 policy.
use std::cmp::Ordering::{Greater, Less};

#[derive(Clone, Copy)]
pub struct Bound<T> {
    pub value: T,
    pub inclusive: bool,
}

pub struct LinearInterval<T> {
    pub lower: Option<Bound<T>>,
    pub upper: Option<Bound<T>>,
    impossible: bool,
}

impl<T> Default for LinearInterval<T> {
    fn default() -> Self {
        Self { lower: None, upper: None, impossible: false }
    }
}

pub enum LinearIntervalError {
    Division,
    Comparison,
}

impl LinearIntervalError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Division => "E_LINEAR_INEQUALITY_DIV_ZERO: 선형부등식 경계 계산 중 0으로 나눌 수 없습니다",
            Self::Comparison => "E_LINEAR_INEQUALITY_BAD_COMPARE: 비교는 이하, 미만, 이상, 초과 중 하나여야 합니다",
        }
    }
}

impl<T: Copy + Ord> LinearInterval<T> {
    pub fn constrain(
        &mut self,
        zero: T,
        slope: T,
        rhs: T,
        comparison: &str,
        divide: impl FnOnce(T, T) -> Option<T>,
    ) -> Result<(), LinearIntervalError> {
        let relation = match comparison {
            "<=" | "이하" => Some((Less, true)),
            "<" | "미만" => Some((Less, false)),
            ">=" | "이상" => Some((Greater, true)),
            ">" | "초과" => Some((Greater, false)),
            _ => None,
        };
        if slope == zero {
            let satisfied = relation.is_some_and(|(order, inclusive)| {
                zero.cmp(&rhs) == order || (inclusive && zero == rhs)
            });
            self.impossible |= !satisfied;
            return Ok(());
        }

        let value = divide(rhs, slope).ok_or(LinearIntervalError::Division)?;
        let (order, inclusive) = relation.ok_or(LinearIntervalError::Comparison)?;
        let upper = (order == Less) == (slope > zero);
        let (slot, tighter) = if upper {
            (&mut self.upper, Less)
        } else {
            (&mut self.lower, Greater)
        };
        if slot.is_none_or(|prior| {
            value.cmp(&prior.value) == tighter
                || (value == prior.value && !inclusive && prior.inclusive)
        }) {
            *slot = Some(Bound { value, inclusive });
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.impossible || matches!(
            (self.lower, self.upper),
            (Some(lower), Some(upper)) if lower.value > upper.value
                || (lower.value == upper.value && (!lower.inclusive || !upper.inclusive))
        )
    }
}
