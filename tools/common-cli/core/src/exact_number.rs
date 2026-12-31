//! Versioned, immutable exact-number storage owner. The outer resource tag
//! retains 정확수 even when the normalized mathematical payload is rational.
use crate::units::UnitDim;
use ddonirang_numeric::exact_components::ComponentError;
use ddonirang_numeric::exact_statistics::{ExactNumber, ExactRootWireError};

#[derive(Clone, Debug)]
pub struct ExactNumberValueV1 {
    number: ExactNumber,
    dimension: UnitDim,
    payload: Vec<u8>,
    // Presentation of a widened initializer, separate from the canonical value.
    decimal_display: bool,
}

impl PartialEq for ExactNumberValueV1 {
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number && self.dimension == other.dimension && self.payload == other.payload
    }
}
impl Eq for ExactNumberValueV1 {}

impl ExactNumberValueV1 {
    pub const RESOURCE_TAG: u8 = 0x17;
    pub const RESOURCE_VERSION: u16 = 1;
    pub const QUANTITY_RESOURCE_VERSION: u16 = 2;

    pub fn from_number(number: ExactNumber, max_bytes: u64) -> Result<Self, ExactRootWireError> {
        Self::from_quantity(number, UnitDim::NONE, max_bytes)
    }

    pub fn from_quantity(number: ExactNumber, dimension: UnitDim, max_bytes: u64) -> Result<Self, ExactRootWireError> {
        if number.root_magnitude_bytes()? > max_bytes {
            return Err(ComponentError::Limit.into());
        }
        let payload = number.encode_root_bounded(max_bytes)?;
        if payload.len() as u64 > max_bytes {
            return Err(ComponentError::Limit.into());
        }
        Ok(Self { number, dimension, payload, decimal_display: false })
    }

    pub fn decode(payload: &[u8], max_bytes: u64) -> Result<Self, ExactRootWireError> {
        Self::decode_quantity(payload, UnitDim::NONE, max_bytes)
    }

    pub fn decode_quantity(payload: &[u8], dimension: UnitDim, max_bytes: u64) -> Result<Self, ExactRootWireError> {
        if payload.len() as u64 > max_bytes {
            return Err(ComponentError::Limit.into());
        }
        let number = ExactNumber::decode_root(payload, max_bytes)?;
        if number.root_magnitude_bytes()? > max_bytes {
            return Err(ComponentError::Limit.into());
        }
        Ok(Self { number, dimension, payload: payload.to_vec(), decimal_display: false })
    }

    pub fn number(&self) -> &ExactNumber { &self.number }
    pub fn payload(&self) -> &[u8] { &self.payload }
    pub fn decimal_display(&self) -> bool { self.decimal_display }
    pub fn mark_decimal_display(&mut self) { self.decimal_display = true; }
    pub fn dim(&self) -> UnitDim { self.dimension }
    pub fn resource_version(&self) -> u16 {
        if self.dimension.is_dimensionless() { Self::RESOURCE_VERSION } else { Self::QUANTITY_RESOURCE_VERSION }
    }
    pub fn type_name(&self) -> String { exact_number_type_name(self.dimension) }
    pub fn magnitude_bytes(&self) -> u64 {
        self.number.root_magnitude_bytes().expect("validated root payload")
    }
}

/// Execution value with a static 정확수 identity. The existing storage owner
/// admits just its versioned subset; unreduced expressions remain execution-only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeExactNumber {
    Stored(std::sync::Arc<ExactNumberValueV1>),
    Expression(ExactNumber, UnitDim),
}

impl RuntimeExactNumber {
    pub fn from_number(number: ExactNumber, max_bytes: u64) -> Result<Self, ExactRootWireError> {
        Self::from_quantity(number, UnitDim::NONE, max_bytes)
    }

    pub fn from_quantity(number: ExactNumber, dimension: UnitDim, max_bytes: u64) -> Result<Self, ExactRootWireError> {
        if number.magnitude_bytes().map_or(true, |size| size > max_bytes) {
            return Err(ComponentError::Limit.into());
        }
        match number.root_magnitude_bytes() {
            Ok(_) => ExactNumberValueV1::from_quantity(number, dimension, max_bytes)
                .map(|value| Self::Stored(std::sync::Arc::new(value))),
            Err(ExactRootWireError::UnsupportedPayload) => Ok(Self::Expression(number, dimension)),
            Err(error) => Err(error),
        }
    }

    pub fn number(&self) -> &ExactNumber {
        match self {
            Self::Stored(value) => value.number(),
            Self::Expression(number, _) => number,
        }
    }

    pub fn dim(&self) -> UnitDim {
        match self { Self::Stored(value) => value.dim(), Self::Expression(_, dim) => *dim }
    }

    pub fn type_name(&self) -> String { exact_number_type_name(self.dim()) }

    pub fn canonical_text(&self) -> String {
        if self.dim().is_dimensionless() { return self.number().to_string(); }
        let mut factors = String::new();
        if self.dim().append_source_for_compound_denominator(&mut factors) {
            return format!("(({}){factors})", self.number());
        }
        let unit = crate::units::base_unit_symbol_for_dim(self.dim()).map(str::to_owned)
            .unwrap_or_else(|| self.dim().format());
        format!("({})@{unit}", self.number())
    }

    pub fn saved(&self) -> Option<&std::sync::Arc<ExactNumberValueV1>> {
        match self { Self::Stored(value) => Some(value), Self::Expression(..) => None }
    }

    pub fn canon_key(&self) -> String {
        match self {
            Self::Stored(value) => crate::platform::ResourceValue::ExactNumberV1(value.clone()).canon_key(),
            Self::Expression(number, dim) => format!("exact-expression:{}:{}", dim.format(), crate::commit_canon::carrier_base64url(&number.expression_key())),
        }
    }
}

pub fn exact_number_type_name(dim: UnitDim) -> String {
    if dim.is_dimensionless() { "정확수".into() } else { format!("정확수@{}", dim.format()) }
}
