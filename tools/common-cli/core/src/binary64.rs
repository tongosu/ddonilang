use crate::units::UnitDim;
use ddonirang_numeric::binary64_conversion::{
    binary64_bits_to_ratio, round_ratio_to_binary64_bits, round_sqrt_ratio_to_binary64_bits, sqrt_binary64_bits,
};
use num_rational::BigRational;
pub use ddonirang_numeric::binary64_conversion::Binary64ConversionError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binary64ArithmeticError {
    Overflow,
    DivisionByZero,
    Domain,
    DimensionMismatch { left: UnitDim, right: UnitDim },
    DimensionOverflow,
}

#[derive(Debug, Clone, Copy)]
pub enum Binary64Operation { Add, Subtract, Multiply, Divide }

/// Finite binary64 in the language's approximate numeric profile. The
/// canonical zero is positive. A quantity keeps its canonical dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binary64Value {
    bits: u64,
    dim: UnitDim,
}

impl Binary64Value {
    pub const RESOURCE_TAG: u8 = 0x15;
    pub const RESOURCE_VERSION: u16 = 1;

    pub fn from_bits(bits: u64, dim: UnitDim) -> Result<Self, Binary64ConversionError> {
        if bits & (0x7ff << 52) == 0x7ff << 52 {
            return Err(Binary64ConversionError::NonFiniteBits);
        }
        let bits = if bits == 1 << 63 { 0 } else { bits };
        Ok(Self { bits, dim })
    }

    pub fn from_exact(value: &BigRational, dim: UnitDim) -> Result<Self, Binary64ConversionError> {
        Self::from_bits(round_ratio_to_binary64_bits(value)?, dim)
    }

    pub fn from_exact_root(square: &BigRational, negative: bool, dim: UnitDim) -> Result<Self, Binary64ConversionError> {
        let bits = round_sqrt_ratio_to_binary64_bits(square)?;
        Self::from_bits(if negative && bits != 0 { bits | (1 << 63) } else { bits }, dim)
    }

    pub fn from_arithmetic(value: &BigRational, dim: UnitDim) -> Result<Self, Binary64ConversionError> {
        match round_ratio_to_binary64_bits(value) {
            Err(Binary64ConversionError::NonzeroRoundedToZero) => Self::from_bits(0, dim),
            result => Self::from_bits(result?, dim),
        }
    }

    pub fn arithmetic(self, other: Self, op: Binary64Operation) -> Result<Self, Binary64ArithmeticError> {
        use Binary64Operation::*;
        use Binary64ArithmeticError as Error;
        let dim = match op {
            Add | Subtract if self.dim != other.dim =>
                return Err(Error::DimensionMismatch { left: self.dim, right: other.dim }),
            Add | Subtract => self.dim,
            Multiply | Divide => {
                let mut axes = self.dim.exponents();
                for (left, right) in axes.iter_mut().zip(other.dim.exponents()) {
                    *left = if matches!(op, Multiply) { left.checked_add(right) } else { left.checked_sub(right) }
                        .ok_or(Error::DimensionOverflow)?;
                }
                UnitDim::from_exponents(axes)
            }
        };
        if matches!(op, Divide) && other.bits == 0 {
            return Err(Error::DivisionByZero);
        }
        let left = self.exact_ratio();
        let right = other.exact_ratio();
        let answer = match op {
            Add => left + right,
            Subtract => left - right,
            Multiply => left * right,
            Divide => left / right,
        };
        Self::from_arithmetic(&answer, dim).map_err(|_| Error::Overflow)
    }

    pub fn sqrt(self) -> Result<Self, Binary64ArithmeticError> {
        let dim = self.dim.sqrt().ok_or(Binary64ArithmeticError::Domain)?;
        let bits = sqrt_binary64_bits(self.bits).ok_or(Binary64ArithmeticError::Domain)?;
        Ok(Self { bits, dim })
    }

    pub fn negate(self) -> Self {
        if self.bits == 0 { self } else { Self { bits: self.bits ^ (1 << 63), dim: self.dim } }
    }

    pub fn bits(self) -> u64 { self.bits }
    pub fn dim(self) -> UnitDim { self.dim }

    pub fn exact_ratio(self) -> BigRational {
        binary64_bits_to_ratio(self.bits).expect("Binary64Value is finite")
    }

    pub fn number_text(self) -> String {
        format!("{:?}", f64::from_bits(self.bits)) // FIXED64_LINT_ALLOW: format sealed binary64 bits without arithmetic.
    }

    pub fn canonical_unit(self) -> Option<String> {
        (!self.dim.is_dimensionless()).then(|| {
            crate::units::base_unit_symbol_for_dim(self.dim)
                .map_or_else(|| self.dim.format(), str::to_owned)
        })
    }

    pub fn display_text(self) -> String {
        let number = self.number_text();
        self.canonical_unit().map_or_else(|| number.clone(), |unit| format!("{number}@{unit}"))
    }
}
