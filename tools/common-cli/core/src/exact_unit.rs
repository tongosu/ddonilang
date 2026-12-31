use crate::saved_rational::{ExactDisplayIntent, NormalizedRationalValueV1};
use crate::units::{UnitDim, UnitSpec};
use num_rational::BigRational;
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExactUnitError {
    DimensionMismatch { left: UnitDim, right: UnitDim },
    DimensionOverflow,
    DivisionByZero,
}

/// The canonical magnitude is exact and independent of the spelling or
/// display unit. The legacy Fixed64 unit carrier remains separate.
#[derive(Clone, Debug)]
pub struct ExactUnitValue {
    magnitude: Arc<NormalizedRationalValueV1>,
    dim: UnitDim,
    // Input provenance for expression checks, separate from canonical identity.
    offset_temperature: bool,
}

impl PartialEq for ExactUnitValue {
    fn eq(&self, other: &Self) -> bool {
        self.dim == other.dim && self.magnitude == other.magnitude
    }
}

impl Eq for ExactUnitValue {}

impl ExactUnitValue {
    pub fn is_offset_temperature(&self) -> bool {
        self.offset_temperature
    }

    pub const RESOURCE_TAG: u8 = 0x14;
    pub const RESOURCE_VERSION: u16 = 1;
    pub const OFFSET_TEMPERATURE_VERSION: u16 = 2;

    pub fn resource_version(&self) -> u16 {
        if self.offset_temperature {
            Self::OFFSET_TEMPERATURE_VERSION
        } else {
            Self::RESOURCE_VERSION
        }
    }

    pub fn from_canonical(magnitude: BigRational, dim: UnitDim) -> Result<Self, ExactUnitError> {
        Self::from_canonical_with_intent(magnitude, dim, ExactDisplayIntent::Neutral)
    }

    pub fn from_canonical_with_intent(magnitude: BigRational, dim: UnitDim, intent: ExactDisplayIntent) -> Result<Self, ExactUnitError> {
        let magnitude = NormalizedRationalValueV1::from_ratio_with_intent(magnitude, intent);
        Ok(Self { magnitude, dim, offset_temperature: false })
    }

    pub fn from_saved_version(
        magnitude: Arc<NormalizedRationalValueV1>,
        dim: UnitDim,
        version: u16,
    ) -> Option<Self> {
        let offset_temperature = match version {
            Self::RESOURCE_VERSION => false,
            Self::OFFSET_TEMPERATURE_VERSION if dim == UnitDim::TEMPERATURE => true,
            _ => return None,
        };
        Some(Self { magnitude, dim, offset_temperature })
    }

    pub fn from_saved(magnitude: Arc<NormalizedRationalValueV1>, dim: UnitDim) -> Result<Self, ExactUnitError> {
        Ok(Self { magnitude, dim, offset_temperature: false })
    }

    pub fn from_unit(magnitude: &BigRational, spec: UnitSpec) -> Result<Self, ExactUnitError> {
        Self::from_unit_with_intent(magnitude, spec, ExactDisplayIntent::Neutral)
    }

    pub fn from_unit_with_intent(magnitude: &BigRational, spec: UnitSpec, intent: ExactDisplayIntent) -> Result<Self, ExactUnitError> {
        let mut value = Self::from_canonical_with_intent(
            Self::canonical_magnitude(magnitude, spec), spec.dim, intent,
        )?;
        value.offset_temperature = matches!(spec.symbol, "C" | "F");
        Ok(value)
    }

    pub fn canonical_magnitude(magnitude: &BigRational, spec: UnitSpec) -> BigRational {
        let (scale, offset) = unit_transform(spec);
        magnitude * scale + offset
    }

    pub fn to_unit(&self, spec: UnitSpec) -> Result<BigRational, ExactUnitError> {
        self.require_dimension(spec.dim)?;
        let (scale, offset) = unit_transform(spec);
        let result = (self.magnitude() - offset) / scale;
        Ok(result)
    }

    pub fn canonical_text(&self) -> String {
        let magnitude = self.magnitude();
        let mut units = String::new();
        if self.dim.append_source_for_compound_denominator(&mut units) {
            return format!("(({}e0 / {}e0){units})", magnitude.numer(), magnitude.denom());
        }
        let magnitude = if magnitude.denom() == &1.into() {
            magnitude.numer().to_string()
        } else {
            format!("{}/{}", magnitude.numer(), magnitude.denom())
        };
        format!("{magnitude}@{}", self.canonical_unit())
    }

    pub fn canonical_unit(&self) -> String {
        crate::units::base_unit_symbol_for_dim(self.dim)
            .map_or_else(|| self.dim.format(), str::to_owned)
    }

    pub fn human_unit(&self) -> String {
        crate::units::unit_for_display(&self.canonical_unit())
    }

    pub fn dim(&self) -> UnitDim { self.dim }
    pub fn magnitude(&self) -> &BigRational { self.magnitude.ratio() }
    pub fn saved_magnitude(&self) -> &NormalizedRationalValueV1 { &self.magnitude }
    pub fn with_display_intent(&self, intent: ExactDisplayIntent) -> Self {
        Self {
            magnitude: self.magnitude.with_display_intent(intent),
            dim: self.dim,
            offset_temperature: self.offset_temperature,
        }
    }

    pub fn add(&self, other: &Self) -> Result<Self, ExactUnitError> {
        self.require_dimension(other.dim)?;
        Self::from_canonical_with_intent(self.magnitude() + other.magnitude(), self.dim,
            self.magnitude.display_intent().combine(other.magnitude.display_intent(), false))
    }

    pub fn sub(&self, other: &Self) -> Result<Self, ExactUnitError> {
        self.require_dimension(other.dim)?;
        Self::from_canonical_with_intent(self.magnitude() - other.magnitude(), self.dim,
            self.magnitude.display_intent().combine(other.magnitude.display_intent(), false))
    }

    pub fn mul(&self, other: &Self) -> Result<Self, ExactUnitError> {
        let dim = self.combine_dimensions(other.dim, i8::checked_add)?;
        Self::from_canonical_with_intent(self.magnitude() * other.magnitude(), dim,
            self.magnitude.display_intent().combine(other.magnitude.display_intent(), false))
    }

    pub fn div(&self, other: &Self) -> Result<Self, ExactUnitError> {
        if other.magnitude().numer().bits() == 0 {
            return Err(ExactUnitError::DivisionByZero);
        }
        let dim = self.combine_dimensions(other.dim, i8::checked_sub)?;
        Self::from_canonical_with_intent(self.magnitude() / other.magnitude(), dim,
            self.magnitude.display_intent().combine(other.magnitude.display_intent(), true))
    }

    pub fn compare(&self, other: &Self) -> Result<Ordering, ExactUnitError> {
        self.require_dimension(other.dim)?;
        Ok(self.magnitude().cmp(other.magnitude()))
    }

    fn require_dimension(&self, dim: UnitDim) -> Result<(), ExactUnitError> {
        if self.dim != dim {
            return Err(ExactUnitError::DimensionMismatch { left: self.dim, right: dim });
        }
        Ok(())
    }

    fn combine_dimensions(
        &self,
        other: UnitDim,
        combine: fn(i8, i8) -> Option<i8>,
    ) -> Result<UnitDim, ExactUnitError> {
        let mut exponents = self.dim.exponents();
        for (left, right) in exponents.iter_mut().zip(other.exponents()) {
            *left = combine(*left, right).ok_or(ExactUnitError::DimensionOverflow)?;
        }
        Ok(UnitDim::from_exponents(exponents))
    }
}

fn ratio(numerator: i64, denominator: i64) -> BigRational {
    BigRational::new(numerator.into(), denominator.into())
}

fn unit_transform(spec: UnitSpec) -> (BigRational, BigRational) {
    if let Some((numerator, denominator)) = spec.linear_scale_ratio() {
        return (ratio(numerator, denominator), ratio(0, 1));
    }
    let kelvin_offset = ratio(27_315, 100);
    if spec.symbol == "F" {
        let scale = ratio(5, 9);
        let offset = kelvin_offset - ratio(32, 1) * &scale;
        (scale, offset)
    } else {
        (ratio(1, 1), kelvin_offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::Unit;

    #[test]
    fn canonical_scale_matches_independent_of_unit_spelling() {
        let centimeters = ExactUnitValue::from_unit(&ratio(100, 1), Unit::Centimeter.spec()).unwrap();
        let meters = ExactUnitValue::from_unit(&ratio(1, 1), Unit::Meter.spec()).unwrap();
        assert_eq!(centimeters, meters);
        assert_eq!(meters.to_unit(Unit::Centimeter.spec()).unwrap(), ratio(100, 1));
        let speed = ExactUnitValue::from_unit(&ratio(37, 1), Unit::KilometerPerHour.spec()).unwrap();
        assert_eq!(speed.to_unit(Unit::MeterPerSecond.spec()).unwrap(), ratio(185, 18));
    }

    #[test]
    fn affine_transform_round_trips_absolute_temperature() {
        let celsius = ExactUnitValue::from_unit(&ratio(0, 1), Unit::Celsius.spec()).unwrap();
        let fahrenheit = ExactUnitValue::from_unit(&ratio(32, 1), Unit::Fahrenheit.spec()).unwrap();
        assert_eq!(celsius, fahrenheit);
        assert!(celsius.is_offset_temperature());
        assert!(fahrenheit.is_offset_temperature());
        let kelvin = ExactUnitValue::from_unit(&ratio(27_315, 100), Unit::Kelvin.spec()).unwrap();
        assert_eq!(celsius, kelvin);
        assert!(!kelvin.is_offset_temperature());
        assert!(celsius.clone().with_display_intent(ExactDisplayIntent::Neutral).is_offset_temperature());
        assert!(!celsius.sub(&fahrenheit).unwrap().is_offset_temperature());
        let restored = ExactUnitValue::from_saved(celsius.magnitude.clone(), celsius.dim()).unwrap();
        assert_eq!(restored, celsius);
        assert!(!restored.is_offset_temperature());
        assert_eq!(fahrenheit.magnitude(), &ratio(27_315, 100));
        assert_eq!(celsius.to_unit(Unit::Fahrenheit.spec()).unwrap(), ratio(32, 1));
    }

    #[test]
    fn arithmetic_keeps_small_magnitudes_and_rejects_mismatched_dimensions() {
        let distance = ExactUnitValue::from_unit(&ratio(1, 100_000_000_000), Unit::Meter.spec()).unwrap();
        let duration = ExactUnitValue::from_unit(&ratio(2, 1), Unit::Second.spec()).unwrap();
        let speed = distance.div(&duration).unwrap();
        assert_eq!(speed.dim(), UnitDim::SPEED);
        assert_eq!(speed.magnitude(), &ratio(1, 200_000_000_000));
        assert_eq!(speed.mul(&duration).unwrap().compare(&distance), Ok(Ordering::Equal));
        assert!(matches!(distance.add(&duration), Err(ExactUnitError::DimensionMismatch { .. })));
        assert_eq!(distance.sub(&distance).unwrap().magnitude(), &ratio(0, 1));
        let zero = ExactUnitValue::from_unit(&ratio(0, 1), Unit::Second.spec()).unwrap();
        assert_eq!(distance.div(&zero), Err(ExactUnitError::DivisionByZero));
    }

    #[test]
    fn arithmetic_preserves_large_exact_magnitude_and_bounds_dimension() {
        let tiny = ExactUnitValue::from_canonical(ratio(1, 10).pow(77), UnitDim::LENGTH).unwrap();
        let tenth = ExactUnitValue::from_canonical(ratio(1, 10), UnitDim::NONE).unwrap();
        assert_eq!(tiny.mul(&tenth).unwrap().magnitude(), &ratio(1, 10).pow(78));
        assert_eq!(tiny.div(&tiny).unwrap().magnitude(), &ratio(1, 1));
        let dim = UnitDim::from_exponents([127, 0, 0, 0, 0, 0, 0, 0, 0]);
        let high_axis = ExactUnitValue::from_canonical(ratio(1, 1), dim).unwrap();
        let meter = ExactUnitValue::from_unit(&ratio(1, 1), Unit::Meter.spec()).unwrap();
        assert_eq!(high_axis.mul(&meter), Err(ExactUnitError::DimensionOverflow));
    }
}
