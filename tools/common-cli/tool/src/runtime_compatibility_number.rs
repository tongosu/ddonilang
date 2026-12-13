//! Existing PreV25 CLI numeric policy, moved without arithmetic changes.
//! This is not the checked current Fixed64 kernel or permission to select a
//! fallback policy. The original consumer, counter and truncation stay explicit.
use std::sync::atomic::{AtomicU64, Ordering};

static SATURATION_COUNT: AtomicU64 = AtomicU64::new(0);

pub fn saturation_count() -> u64 {
    SATURATION_COUNT.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn reset_saturation_count() {
    SATURATION_COUNT.store(0, Ordering::Relaxed);
}

fn record_saturation() {
    SATURATION_COUNT.fetch_add(1, Ordering::Relaxed);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fixed64 {
    raw: i64,
}

impl Fixed64 {
    pub const SCALE_BITS: u32 = 32;
    pub const SCALE: i64 = 1_i64 << Self::SCALE_BITS;

    pub fn from_raw(raw: i64) -> Self {
        Self { raw }
    }

    pub fn raw(self) -> i64 {
        self.raw
    }

    #[allow(dead_code)]
    pub fn zero() -> Self {
        Self::from_raw(0)
    }

    pub fn one() -> Self {
        Self::from_raw(Self::SCALE)
    }

    #[allow(dead_code)]
    pub fn from_int(value: i64) -> Self {
        match value.checked_mul(Self::SCALE) {
            Some(raw) => Self::from_raw(raw),
            None => {
                record_saturation();
                Self::from_raw(if value.is_negative() {
                    i64::MIN
                } else {
                    i64::MAX
                })
            }
        }
    }

    #[allow(dead_code)]
    pub fn from_ratio(num: i64, den: i64) -> Self {
        if den == 0 {
            record_saturation();
            return Self::from_raw(i64::MAX);
        }
        let value = ((num as i128) << Self::SCALE_BITS) / (den as i128);
        Self::from_raw(saturate_i128(value))
    }

    pub fn saturating_add(self, other: Self) -> Self {
        match self.raw.checked_add(other.raw) {
            Some(raw) => Self::from_raw(raw),
            None => {
                record_saturation();
                Self::from_raw(if self.raw.is_negative() {
                    i64::MIN
                } else {
                    i64::MAX
                })
            }
        }
    }

    pub fn saturating_sub(self, other: Self) -> Self {
        match self.raw.checked_sub(other.raw) {
            Some(raw) => Self::from_raw(raw),
            None => {
                record_saturation();
                Self::from_raw(if self.raw.is_negative() {
                    i64::MIN
                } else {
                    i64::MAX
                })
            }
        }
    }

    pub fn saturating_mul(self, other: Self) -> Self {
        let raw = mul_raw(self.raw, other.raw);
        Self::from_raw(raw)
    }

    pub fn checked_div(self, other: Self) -> Option<Self> {
        if other.raw == 0 {
            return None;
        }
        let raw = div_raw(self.raw, other.raw);
        Some(Self::from_raw(raw))
    }

    pub fn powi(self, exp: i32) -> Self {
        if exp == 0 {
            return Self::one();
        }
        let mut acc = Self::one();
        for _ in 0..exp.abs() {
            acc = acc.saturating_mul(self);
        }
        if exp < 0 {
            match Self::one().checked_div(acc) {
                Some(value) => value,
                None => Self::from_raw(i64::MAX),
            }
        } else {
            acc
        }
    }

    pub fn format(self) -> String {
        format_fixed64(self.raw)
    }

    pub fn parse_literal(text: &str) -> Option<Self> {
        parse_fixed64(text).map(Self::from_raw)
    }

    pub fn sqrt(self) -> Option<Self> {
        if self.raw < 0 {
            return None;
        }
        let scaled = (self.raw as i128) << Self::SCALE_BITS;
        let root = int_sqrt(scaled);
        Some(Self::from_raw(saturate_i128(root)))
    }
}

fn mul_raw(a: i64, b: i64) -> i64 {
    let prod = (a as i128) * (b as i128);
    let shifted = prod >> Fixed64::SCALE_BITS;
    saturate_i128(shifted)
}

fn div_raw(a: i64, b: i64) -> i64 {
    let num = (a as i128) << Fixed64::SCALE_BITS;
    let quot = num / (b as i128);
    saturate_i128(quot)
}

fn saturate_i128(value: i128) -> i64 {
    if value > i64::MAX as i128 {
        record_saturation();
        i64::MAX
    } else if value < i64::MIN as i128 {
        record_saturation();
        i64::MIN
    } else {
        value as i64
    }
}

fn parse_fixed64(text: &str) -> Option<i64> {
    crate::runtime_initial_state::parse_compatibility_fixed(text, saturate_i128)
}

fn format_fixed64(raw: i64) -> String {
    if raw == 0 {
        return "0".to_string();
    }

    let negative = raw < 0;
    let abs = if raw == i64::MIN {
        (i64::MAX as i128 + 1) as i128
    } else {
        raw.abs() as i128
    };

    let int_part = abs >> Fixed64::SCALE_BITS;
    let mut frac = abs & ((1_i128 << Fixed64::SCALE_BITS) - 1);

    let mut out = int_part.to_string();
    if frac != 0 {
        let mut digits = String::new();
        for _ in 0..10 {
            frac *= 10;
            let digit = (frac >> Fixed64::SCALE_BITS) as u8;
            frac &= (1_i128 << Fixed64::SCALE_BITS) - 1;
            digits.push((b'0' + digit) as char);
        }
        while digits.ends_with('0') {
            digits.pop();
        }
        if !digits.is_empty() {
            out.push('.');
            out.push_str(&digits);
        }
    }

    if negative {
        out.insert(0, '-');
    }
    out
}

fn int_sqrt(value: i128) -> i128 {
    if value <= 0 {
        return 0;
    }
    let mut x = value;
    let mut y = (x + 1) >> 1;
    while y < x {
        x = y;
        y = (x + value / x) >> 1;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::{reset_saturation_count, saturation_count, Fixed64};

    #[test]
    fn compatibility_rounding_and_failures_are_not_checked_policy_aliases() {
        assert_eq!(Fixed64::parse_literal("0.1").unwrap().raw(), 429496729);
        assert_eq!(Fixed64::from_raw(-1).saturating_mul(Fixed64::from_raw(1 << 31)).raw(), -1);
        assert_eq!(Fixed64::from_raw(-1).checked_div(Fixed64::from_int(2)).unwrap().raw(), 0);
        assert_eq!(Fixed64::from_int(1).checked_div(Fixed64::zero()), None);
        assert_eq!(Fixed64::from_int(-1).sqrt(), None);
        assert_eq!(Fixed64::from_int(4).sqrt(), Some(Fixed64::from_int(2)));
        assert_eq!(Fixed64::from_int(2).powi(-2), Fixed64::from_ratio(1, 4));
        assert_eq!(Fixed64::from_raw(i64::MAX).format(), "2147483647.9999999997");
        assert_eq!(Fixed64::from_raw(i64::MIN).format(), "-2147483648");
    }

    #[test]
    fn saturation_count_only_increments_on_clamp() {
        reset_saturation_count();
        let _ = Fixed64::from_int(1);
        assert_eq!(saturation_count(), 0);

        let _ = Fixed64::from_int(i64::MAX);
        assert_eq!(saturation_count(), 1);

        let _ = Fixed64::from_raw(i64::MAX).saturating_add(Fixed64::from_raw(1));
        assert_eq!(saturation_count(), 2);
    }
}
