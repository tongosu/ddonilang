use crate::fixed64::Fixed64;
use crate::signals::ArithmeticFaultKind;
use std::collections::HashSet;
use std::sync::OnceLock;

static UNIT_SYMBOLS: OnceLock<HashSet<String>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitDim {
    length: i8,
    time: i8,
    mass: i8,
    angle: i8,
    pixel: i8,
    temperature: i8,
    krw: i8,
    usd: i8,
    amount_of_substance: i8,
}

impl UnitDim {
    pub const AXIS_COUNT: usize = 9;
    pub const WIRE_SCHEMA_V2: &'static str = "ddn.unit_dimension_wire.v2";
    pub const AXIS_ORDER_V2: [&'static str; Self::AXIS_COUNT] = [
        "length",
        "time",
        "mass",
        "angle",
        "pixel",
        "temperature",
        "krw",
        "usd",
        "amount_of_substance",
    ];

    pub const fn from_exponents(exponents: [i8; Self::AXIS_COUNT]) -> Self {
        Self {
            length: exponents[0],
            time: exponents[1],
            mass: exponents[2],
            angle: exponents[3],
            pixel: exponents[4],
            temperature: exponents[5],
            krw: exponents[6],
            usd: exponents[7],
            amount_of_substance: exponents[8],
        }
    }

    pub const fn exponents(self) -> [i8; Self::AXIS_COUNT] {
        [
            self.length,
            self.time,
            self.mass,
            self.angle,
            self.pixel,
            self.temperature,
            self.krw,
            self.usd,
            self.amount_of_substance,
        ]
    }

    pub const NONE: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const LENGTH: UnitDim = UnitDim {
        length: 1,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const AREA: UnitDim = UnitDim {
        length: 2,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const TIME: UnitDim = UnitDim {
        length: 0,
        time: 1,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const MASS: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 1,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const ANGLE: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 1,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const PIXEL: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 1,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const TEMPERATURE: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 1,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const SPEED: UnitDim = UnitDim {
        length: 1,
        time: -1,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const ACCELERATION: UnitDim = UnitDim {
        length: 1,
        time: -2,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const FORCE: UnitDim = UnitDim {
        length: 1,
        time: -2,
        mass: 1,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const KRW: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 1,
        usd: 0,
        amount_of_substance: 0,
    };
    pub const USD: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 1,
        amount_of_substance: 0,
    };
    pub const AMOUNT_OF_SUBSTANCE: UnitDim = UnitDim {
        length: 0,
        time: 0,
        mass: 0,
        angle: 0,
        pixel: 0,
        temperature: 0,
        krw: 0,
        usd: 0,
        amount_of_substance: 1,
    };

    pub fn add(self, other: UnitDim) -> UnitDim {
        UnitDim {
            length: self.length + other.length,
            time: self.time + other.time,
            mass: self.mass + other.mass,
            angle: self.angle + other.angle,
            pixel: self.pixel + other.pixel,
            temperature: self.temperature + other.temperature,
            krw: self.krw + other.krw,
            usd: self.usd + other.usd,
            amount_of_substance: self.amount_of_substance + other.amount_of_substance,
        }
    }

    pub fn sub(self, other: UnitDim) -> UnitDim {
        UnitDim {
            length: self.length - other.length,
            time: self.time - other.time,
            mass: self.mass - other.mass,
            angle: self.angle - other.angle,
            pixel: self.pixel - other.pixel,
            temperature: self.temperature - other.temperature,
            krw: self.krw - other.krw,
            usd: self.usd - other.usd,
            amount_of_substance: self.amount_of_substance - other.amount_of_substance,
        }
    }

    /// Checked dimension arithmetic for exact and approximate numeric owners.
    pub fn checked_combine(self, other: UnitDim, divide: bool) -> Option<UnitDim> {
        let mut axes = self.exponents();
        for (left, right) in axes.iter_mut().zip(other.exponents()) {
            *left = if divide { left.checked_sub(right)? } else { left.checked_add(right)? };
        }
        Some(Self::from_exponents(axes))
    }

    /// Scale every axis before allocating a numeric result. Never narrow by wrapping.
    pub fn checked_whole_power(self, exponent: i64) -> Option<Self> {
        if exponent < 0 { return None; }
        let mut axes = self.exponents();
        for axis in &mut axes {
            *axis = i8::try_from(i64::from(*axis).checked_mul(exponent)?).ok()?;
        }
        Some(Self::from_exponents(axes))
    }

    pub fn parse_canonical(text: &str) -> Option<UnitDim> {
        let mut exponents = [0i8; Self::AXIS_COUNT];
        let mut halves = text.split('/');
        let numerator = halves.next()?;
        let denominator = halves.next();
        if halves.next().is_some() { return None; }
        for (part, sign) in [(Some(numerator), 1i16), (denominator, -1i16)] {
            let Some(part) = part else { continue; };
            if part == "1" && sign == 1 { continue; }
            for factor in part.split('*') {
                let mut pieces = factor.split('^');
                let symbol = pieces.next()?;
                let power = match pieces.next() { None => 1, Some(value) => value.parse::<i16>().ok()? };
                if pieces.next().is_some() || !(1..=128).contains(&power) { return None; }
                let axis = match symbol { "m"=>0, "s"=>1, "kg"=>2, "rad"=>3, "px"=>4, "K"=>5, "KRW"=>6, "USD"=>7, "mol"=>8, _=>return None };
                if exponents[axis] != 0 { return None; }
                exponents[axis] = i8::try_from(power * sign).ok()?;
            }
        }
        let dim = Self::from_exponents(exponents);
        (dim.format() == text).then_some(dim)
    }

    pub fn is_dimensionless(self) -> bool {
        self == UnitDim::NONE
    }

    pub fn sqrt(self) -> Option<UnitDim> {
        if self.length % 2 != 0
            || self.time % 2 != 0
            || self.mass % 2 != 0
            || self.angle % 2 != 0
            || self.pixel % 2 != 0
            || self.temperature % 2 != 0
            || self.krw % 2 != 0
            || self.usd % 2 != 0
            || self.amount_of_substance % 2 != 0
        {
            return None;
        }
        Some(UnitDim {
            length: self.length / 2,
            time: self.time / 2,
            mass: self.mass / 2,
            angle: self.angle / 2,
            pixel: self.pixel / 2,
            temperature: self.temperature / 2,
            krw: self.krw / 2,
            usd: self.usd / 2,
            amount_of_substance: self.amount_of_substance / 2,
        })
    }

    fn base_factors(self) -> [(&'static str, i8); 9] {
        [
            ("kg", self.mass),
            ("m", self.length),
            ("s", self.time),
            ("rad", self.angle),
            ("px", self.pixel),
            ("K", self.temperature),
            ("KRW", self.krw),
            ("USD", self.usd),
            ("mol", self.amount_of_substance),
        ]
    }

    pub(crate) fn append_source_for_compound_denominator(self, source: &mut String) -> bool {
        let factors = self.base_factors();
        if factors.iter().filter(|(_, exponent)| *exponent < 0).count() < 2 {
            return false;
        }
        // Use the existing arithmetic on unit quantities. Apply each base factor
        // separately so a denominator with exponent -128 never creates +128.
        for (unit, exponent) in factors {
            let operation = if exponent < 0 { " / 1e0@" } else { " * 1e0@" };
            for _ in 0..i16::from(exponent).abs() {
                source.push_str(operation);
                source.push_str(unit);
            }
        }
        true
    }

    pub fn format(self) -> String {
        if self.is_dimensionless() {
            return "1".to_string();
        }

        let mut numerator = Vec::new();
        let mut denominator = Vec::new();
        for (unit, exponent) in self.base_factors() {
            push_unit(&mut numerator, &mut denominator, unit, exponent);
        }

        let num = if numerator.is_empty() {
            "1".to_string()
        } else {
            numerator.join("*")
        };
        if denominator.is_empty() {
            num
        } else {
            format!("{num}/{}", denominator.join("*"))
        }
    }
}

fn push_unit(target: &mut Vec<String>, denom: &mut Vec<String>, symbol: &str, exp: i8) {
    if exp == 0 {
        return;
    }
    // A dimension exponent is a full i8: -128 is valid. Widen before abs so
    // formatting cannot panic in debug or wrap in release.
    let abs = i16::from(exp).abs();
    let text = if abs == 1 {
        symbol.to_string()
    } else {
        format!("{symbol}^{abs}")
    };
    if exp > 0 {
        target.push(text);
    } else {
        denom.push(text);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSpec {
    pub symbol: &'static str,
    pub dim: UnitDim,
    scale: (i64, i64),
}

impl UnitSpec {
    /// Exact multiplier from this linear unit into the canonical unit.
    /// Affine temperature units also require an offset, so they have no
    /// standalone multiplier for conversion of absolute temperatures.
    pub fn linear_scale_ratio(self) -> Option<(i64, i64)> {
        (!matches!(self.symbol, "C" | "F")).then_some(self.scale)
    }
}

pub fn unit_spec_from_symbol(symbol: &str) -> Option<UnitSpec> {
    if let Some(symbols) = UNIT_SYMBOLS.get() {
        if !symbols.contains(symbol) {
            return None;
        }
    }
    match symbol {
        "m" => Some(Unit::Meter.spec()),
        "mm" => Some(Unit::Millimeter.spec()),
        "cm" => Some(Unit::Centimeter.spec()),
        "km" => Some(Unit::Kilometer.spec()),
        "inch" => Some(Unit::Inch.spec()),
        "ft" => Some(Unit::Foot.spec()),
        "\u{D3C9}" => Some(Unit::Pyeong.spec()),
        "s" | "\u{CD08}" => Some(Unit::Second.spec()),
        "us" => Some(Unit::Microsecond.spec()),
        "ms" => Some(Unit::Millisecond.spec()),
        "min" => Some(Unit::Minute.spec()),
        "h" => Some(Unit::Hour.spec()),
        "kg" => Some(Unit::Kilogram.spec()),
        "g" => Some(Unit::Gram.spec()),
        "rad" => Some(Unit::Radian.spec()),
        "px" => Some(Unit::Pixel.spec()),
        "K" => Some(Unit::Kelvin.spec()),
        "C" => Some(Unit::Celsius.spec()),
        "F" => Some(Unit::Fahrenheit.spec()),
        "m/s" => Some(Unit::MeterPerSecond.spec()),
        "mps" => Some(Unit::MeterPerSecond.spec()),
        "m/s^2" => Some(Unit::MeterPerSecondSquared.spec()),
        "kmh" => Some(Unit::KilometerPerHour.spec()),
        "N" => Some(Unit::Newton.spec()),
        "KRW" => Some(Unit::Krw.spec()),
        "USD" => Some(Unit::Usd.spec()),
        "mol" => Some(Unit::Mole.spec()),
        _ => None,
    }
}

pub fn set_unit_registry_symbols(symbols: HashSet<String>) -> Result<(), String> {
    if UNIT_SYMBOLS.get().is_some() {
        return Ok(());
    }
    UNIT_SYMBOLS
        .set(symbols)
        .map_err(|_| "단위 곳간은 한 번만 초기화할 수 있습니다".to_string())
}

/// A source / display spelling. Stored dimensions keep UnitDim::format.
pub fn unit_for_display(unit: &str) -> String {
    let (numerator, denominator) = unit.split_once('/')
        .map_or((unit, None), |(above, below)| (above, Some(below)));
    let mut text = numerator.to_owned();
    if let Some(below) = denominator {
        text.push('/');
        if below.contains('*') && !below.starts_with('(') {
            text.push('(');
            text.push_str(below);
            text.push(')');
        } else {
            text.push_str(below);
        }
    }
    if numerator.contains('*') { format!("({text})") } else { text }
}

/// The dimension of a unit written in a type: a registered symbol, the
/// canonical text of a dimension, or an expression such as `kg*m/s^2`.
/// A denominator of several factors needs parentheses, as in `m^3/(kg*s^2)`.
pub fn unit_expression_dim(text: &str) -> Option<UnitDim> {
    if let Some(spec) = unit_spec_from_symbol(text) { return Some(spec.dim); }
    if let Some(dim) = UnitDim::parse_canonical(text) { return Some(dim); }
    parse_unit_expression(text).map(|(dim, _)| dim)
}

/// Registered symbols keep their own conversion rules. A compound literal
/// has an exact scale only when every factor is linear and nonmonetary.
pub fn linear_unit_expression(text: &str) -> Option<(UnitDim, num_rational::BigRational)> {
    if !text.contains(['*', '/', '^']) { return None; }
    // The signed minimum axis is representable only in a denominator.
    // Do not first construct a positive 128th power in an i8 axis.
    if let Some(symbol) = text.strip_prefix("1/").and_then(|tail| tail.strip_suffix("^128")) {
        let dim = UnitDim::parse_canonical(text)?;
        let spec = unit_spec_from_symbol(symbol)?;
        if matches!(spec.dim, UnitDim::KRW | UnitDim::USD) { return None; }
        let (n, d) = spec.linear_scale_ratio()?;
        if n == 0 { return None; }
        let inverse = num_rational::BigRational::new(d.into(), n.into());
        return Some((dim, inverse.pow(128)));
    }
    let (dim, scale) = parse_unit_expression(text)?;
    Some((dim, scale?))
}

pub fn unit_literal_dim(text: &str) -> Option<UnitDim> {
    unit_spec_from_symbol(text).map(|spec| spec.dim)
        .or_else(|| linear_unit_expression(text).map(|(dim, _)| dim))
}

fn parse_unit_expression(text: &str) -> Option<(UnitDim, Option<num_rational::BigRational>)> {
    use num_rational::BigRational;
    type Part = (UnitDim, Option<BigRational>);
    fn factor(rest: &mut &str, nested: bool) -> Option<Part> {
        if let Some(inner) = rest.strip_prefix('(') {
            if nested { return None; }
            *rest = inner;
            let part = product(rest, true)?;
            *rest = rest.strip_prefix(')')?;
            return Some(part);
        }
        let end = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
        let spec = unit_spec_from_symbol(&rest[..end])?;
        *rest = &rest[end..];
        let scale = spec.linear_scale_ratio()
            .filter(|_| !matches!(spec.dim, UnitDim::KRW | UnitDim::USD))
            .map(|(n, d)| BigRational::new(n.into(), d.into()));
        let Some(power) = rest.strip_prefix('^') else { return Some((spec.dim, scale)); };
        let end = power.find(|c: char| !c.is_ascii_digit()).unwrap_or(power.len());
        let count = power[..end].parse::<u8>().ok().filter(|count| (1..=127).contains(count))?;
        *rest = &power[end..];
        let dim = (1..count).try_fold(spec.dim, |dim, _| dim.checked_combine(spec.dim, false))?;
        Some((dim, scale.map(|value| value.pow(i32::from(count)))))
    }
    fn product(rest: &mut &str, nested: bool) -> Option<Part> {
        let (mut dim, mut scale) = match rest.strip_prefix("1/") {
            Some(_) => { *rest = &rest[1..]; (UnitDim::NONE, Some(BigRational::from_integer(1.into()))) }
            None => factor(rest, nested)?,
        };
        let mut divided = false;
        loop {
            let divide = match rest.chars().next() {
                Some('*') => false, Some('/') => true, _ => return Some((dim, scale)),
            };
            // A multi-factor denominator must be grouped explicitly.
            if divided { return None; }
            divided = divide;
            *rest = &rest[1..];
            let (next, multiplier) = factor(rest, nested)?;
            dim = dim.checked_combine(next, divide)?;
            scale = scale.zip(multiplier).map(|(a, b)| if divide { a / b } else { a * b });
        }
    }
    let mut rest = text;
    let result = product(&mut rest, false)?;
    rest.is_empty().then_some(result)
}

/// Whether a whole number of this unit can be told from the canonical
/// magnitude: a registered symbol, or an expression of canonical units only.
pub fn unit_expression_counts(text: &str) -> bool {
    unit_spec_from_symbol(text).is_some() || text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty() && !word.chars().all(|c| c.is_ascii_digit()))
        .all(|word| unit_spec_from_symbol(word).is_some_and(|spec| spec.linear_scale_ratio() == Some((1, 1))))
}

pub fn is_known_unit(symbol: &str) -> bool {
    unit_spec_from_symbol(symbol).is_some()
}

pub fn canonical_unit_symbol(symbol: &str) -> Option<&'static str> {
    unit_spec_from_symbol(symbol).map(|spec| spec.symbol)
}

pub fn base_unit_symbol_for_dim(dim: UnitDim) -> Option<&'static str> {
    if dim == UnitDim::NONE {
        return None;
    }
    if dim == UnitDim::LENGTH {
        return Some("m");
    }
    if dim == UnitDim::AREA {
        return Some("m^2");
    }
    if dim == UnitDim::TIME {
        return Some("s");
    }
    if dim == UnitDim::MASS {
        return Some("kg");
    }
    if dim == UnitDim::ANGLE {
        return Some("rad");
    }
    if dim == UnitDim::PIXEL {
        return Some("px");
    }
    if dim == UnitDim::TEMPERATURE {
        return Some("K");
    }
    if dim == UnitDim::SPEED {
        return Some("m/s");
    }
    if dim == UnitDim::ACCELERATION {
        return Some("m/s^2");
    }
    if dim == UnitDim::FORCE {
        return Some("N");
    }
    if dim == UnitDim::KRW {
        return Some("KRW");
    }
    if dim == UnitDim::USD {
        return Some("USD");
    }
    if dim == UnitDim::AMOUNT_OF_SUBSTANCE {
        return Some("mol");
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Meter,
    Millimeter,
    Centimeter,
    Kilometer,
    Inch,
    Foot,
    Pyeong,
    Second,
    Microsecond,
    Millisecond,
    Minute,
    Hour,
    Kilogram,
    Gram,
    Radian,
    Pixel,
    Kelvin,
    Celsius,
    Fahrenheit,
    MeterPerSecond,
    MeterPerSecondSquared,
    KilometerPerHour,
    Newton,
    Krw,
    Usd,
    Mole,
}

impl Unit {
    pub fn spec(self) -> UnitSpec {
        let (symbol, dim, scale) = match self {
            Unit::Meter => ("m", UnitDim::LENGTH, (1, 1)),
            Unit::Millimeter => ("mm", UnitDim::LENGTH, (1, 1_000)),
            Unit::Centimeter => ("cm", UnitDim::LENGTH, (1, 100)),
            Unit::Kilometer => ("km", UnitDim::LENGTH, (1_000, 1)),
            Unit::Inch => ("inch", UnitDim::LENGTH, (254, 10_000)),
            Unit::Foot => ("ft", UnitDim::LENGTH, (3_048, 10_000)),
            Unit::Pyeong => ("\u{D3C9}", UnitDim::AREA, (3_305_785, 1_000_000)),
            Unit::Second => ("s", UnitDim::TIME, (1, 1)),
            Unit::Microsecond => ("us", UnitDim::TIME, (1, 1_000_000)),
            Unit::Millisecond => ("ms", UnitDim::TIME, (1, 1_000)),
            Unit::Minute => ("min", UnitDim::TIME, (60, 1)),
            Unit::Hour => ("h", UnitDim::TIME, (3_600, 1)),
            Unit::Kilogram => ("kg", UnitDim::MASS, (1, 1)),
            Unit::Gram => ("g", UnitDim::MASS, (1, 1_000)),
            Unit::Radian => ("rad", UnitDim::ANGLE, (1, 1)),
            Unit::Pixel => ("px", UnitDim::PIXEL, (1, 1)),
            Unit::Kelvin => ("K", UnitDim::TEMPERATURE, (1, 1)),
            Unit::Celsius => ("C", UnitDim::TEMPERATURE, (1, 1)),
            Unit::Fahrenheit => ("F", UnitDim::TEMPERATURE, (5, 9)),
            Unit::MeterPerSecond => ("m/s", UnitDim::SPEED, (1, 1)),
            Unit::MeterPerSecondSquared => ("m/s^2", UnitDim::ACCELERATION, (1, 1)),
            Unit::KilometerPerHour => ("kmh", UnitDim::SPEED, (5, 18)),
            Unit::Newton => ("N", UnitDim::FORCE, (1, 1)),
            Unit::Krw => ("KRW", UnitDim::KRW, (1, 1)),
            Unit::Usd => ("USD", UnitDim::USD, (1, 1)),
            Unit::Mole => ("mol", UnitDim::AMOUNT_OF_SUBSTANCE, (1, 1)),
        };
        UnitSpec { symbol, dim, scale }
    }

    pub fn dim(self) -> UnitDim {
        self.spec().dim
    }

    pub fn symbol(self) -> &'static str {
        self.spec().symbol
    }

    pub fn scale_to_base(self) -> Fixed64 {
        let (numerator, denominator) = self.spec().scale;
        Fixed64::ONE
            .checked_mul_ratio(numerator, denominator)
            .expect("registered unit scale fits Q31.32")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitError {
    DimensionMismatch { left: UnitDim, right: UnitDim },
    DivisionByZero,
    Overflow,
    Underflow,
}

pub const UNIT_VALUE_TOO_SMALL: &str =
    "E_UNIT_VALUE_TOO_SMALL: 단위 붙은 값이 너무 작아 0으로 반올림됩니다.";
pub const UNIT_VALUE_TOO_LARGE: &str =
    "E_UNIT_VALUE_TOO_LARGE: 단위 붙은 값이 너무 커서 표현 범위를 벗어났습니다.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitValue {
    pub value: Fixed64,
    pub dim: UnitDim,
}

impl UnitValue {
    pub fn new(value: Fixed64, unit: Unit) -> Self {
        Self::from_spec(value, unit.spec())
    }

    pub fn from_spec(value: Fixed64, spec: UnitSpec) -> Self {
        if spec.dim == UnitDim::TEMPERATURE {
            return Self {
                value: temperature_to_kelvin(value, spec.symbol),
                dim: spec.dim,
            };
        }
        Self {
            value: value
                .checked_mul_ratio(spec.scale.0, spec.scale.1)
                .unwrap_or_else(|_| {
                    if value < Fixed64::ZERO { Fixed64::MIN } else { Fixed64::MAX }
                }),
            dim: spec.dim,
        }
    }

    pub fn try_from_spec(value: Fixed64, spec: UnitSpec) -> Result<Self, UnitError> {
        let value = if spec.dim == UnitDim::TEMPERATURE {
            try_temperature_to_kelvin(value, spec.symbol)?
        } else {
            let rounded = value
                .checked_mul_ratio(spec.scale.0, spec.scale.1)
                .map_err(unit_arithmetic_error)?;
            reject_unit_zero(value != Fixed64::ZERO && spec.scale.0 != 0, rounded)?
        };
        Ok(Self {
            value,
            dim: spec.dim,
        })
    }

    pub fn is_dimensionless(self) -> bool {
        self.dim.is_dimensionless()
    }

    pub fn add(self, other: UnitValue) -> Result<UnitValue, UnitError> {
        if self.dim != other.dim {
            return Err(UnitError::DimensionMismatch {
                left: self.dim,
                right: other.dim,
            });
        }
        Ok(UnitValue {
            value: self.value.checked_add(other.value).map_err(unit_arithmetic_error)?,
            dim: self.dim,
        })
    }

    pub fn sub(self, other: UnitValue) -> Result<UnitValue, UnitError> {
        if self.dim != other.dim {
            return Err(UnitError::DimensionMismatch {
                left: self.dim,
                right: other.dim,
            });
        }
        Ok(UnitValue {
            value: self.value.checked_sub(other.value).map_err(unit_arithmetic_error)?,
            dim: self.dim,
        })
    }

    pub fn mul(self, other: UnitValue) -> UnitValue {
        UnitValue {
            value: self.value * other.value,
            dim: self.dim.add(other.dim),
        }
    }

    pub fn checked_mul(self, other: UnitValue) -> Result<UnitValue, UnitError> {
        let rounded = self.value.checked_mul(other.value).map_err(unit_arithmetic_error)?;
        let dimensioned = !self.is_dimensionless() || !other.is_dimensionless();
        let nonzero = self.value != Fixed64::ZERO && other.value != Fixed64::ZERO;
        let value = reject_unit_zero(dimensioned && nonzero, rounded)?;
        Ok(UnitValue { value, dim: self.dim.add(other.dim) })
    }

    pub fn div(self, other: UnitValue) -> Result<UnitValue, UnitError> {
        let rounded = self.value.try_div(other.value).map_err(unit_arithmetic_error)?;
        let dimensioned = !self.is_dimensionless() || !other.is_dimensionless();
        let value = reject_unit_zero(dimensioned && self.value != Fixed64::ZERO, rounded)?;
        Ok(UnitValue {
            value,
            dim: self.dim.sub(other.dim),
        })
    }

    pub fn mul_scalar(self, scalar: Fixed64) -> UnitValue {
        UnitValue {
            value: self.value * scalar,
            dim: self.dim,
        }
    }

    pub fn div_scalar(self, scalar: Fixed64) -> Result<UnitValue, UnitError> {
        let rounded = self.value.try_div(scalar).map_err(unit_arithmetic_error)?;
        let value = reject_unit_zero(!self.is_dimensionless() && self.value != Fixed64::ZERO, rounded)?;
        Ok(UnitValue {
            value,
            dim: self.dim,
        })
    }

    pub fn to_unit(self, spec: UnitSpec) -> Result<Fixed64, UnitError> {
        if self.dim != spec.dim {
            return Err(UnitError::DimensionMismatch {
                left: self.dim,
                right: spec.dim,
            });
        }
        if spec.dim == UnitDim::TEMPERATURE {
            return try_kelvin_to_temperature(self.value, spec.symbol);
        }
        let rounded = self.value
            .checked_mul_ratio(spec.scale.1, spec.scale.0)
            .map_err(unit_arithmetic_error)?;
        reject_unit_zero(self.value != Fixed64::ZERO && spec.scale.1 != 0, rounded)
    }

    pub fn display_symbol(self) -> Option<&'static str> {
        base_unit_symbol_for_dim(self.dim)
    }
}

fn reject_unit_zero(nonzero: bool, rounded: Fixed64) -> Result<Fixed64, UnitError> {
    if nonzero && rounded == Fixed64::ZERO {
        return Err(UnitError::Underflow);
    }
    Ok(rounded)
}

fn unit_arithmetic_error(error: ArithmeticFaultKind) -> UnitError {
    match error {
        ArithmeticFaultKind::DivByZero => UnitError::DivisionByZero,
        ArithmeticFaultKind::Overflow => UnitError::Overflow,
        ArithmeticFaultKind::DimensionMismatch { .. } => UnitError::Overflow,
    }
}

pub fn resource_tag_with_unit(name: &str, unit: Unit) -> String {
    format!("{name}@{}", unit.symbol())
}

fn temperature_to_kelvin(value: Fixed64, symbol: &str) -> Fixed64 {
    match symbol {
        "C" => value + Fixed64::from_ratio(27_315, 100),
        "F" => {
            let shifted = value - Fixed64::from_i64(32);
            let scaled = (shifted * Fixed64::from_i64(5))
                .try_div(Fixed64::from_i64(9))
                .unwrap_or(Fixed64::MAX);
            scaled + Fixed64::from_ratio(27_315, 100)
        }
        _ => value,
    }
}

fn try_temperature_to_kelvin(value: Fixed64, symbol: &str) -> Result<Fixed64, UnitError> {
    match symbol {
        "C" => value
            .checked_add(Fixed64::from_ratio(27_315, 100))
            .map_err(unit_arithmetic_error),
        "F" => {
            let rounded = value
                .checked_sub(Fixed64::from_i64(32))
                .map_err(unit_arithmetic_error)?
                .checked_mul_ratio(5, 9)
                .map_err(unit_arithmetic_error)?
                .checked_add(Fixed64::from_ratio(27_315, 100))
                .map_err(unit_arithmetic_error)?;
            reject_unit_zero(value != Fixed64::from_ratio(-45_967, 100), rounded)
        }
        _ => Ok(value),
    }
}

fn try_kelvin_to_temperature(value: Fixed64, symbol: &str) -> Result<Fixed64, UnitError> {
    match symbol {
        "C" => value
            .checked_sub(Fixed64::from_ratio(27_315, 100))
            .map_err(unit_arithmetic_error),
        "F" => {
            let rounded = value
                .checked_sub(Fixed64::from_ratio(27_315, 100))
                .map_err(unit_arithmetic_error)?
                .checked_mul_ratio(9, 5)
                .map_err(unit_arithmetic_error)?
                .checked_add(Fixed64::from_i64(32))
                .map_err(unit_arithmetic_error)?;
            reject_unit_zero(value != Fixed64::from_ratio(45_967, 180), rounded)
        }
        _ => Ok(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimension_format_handles_minimum_exponent_without_overflow() {
        let symbols=["m","s","kg","rad","px","K","KRW","USD","mol"];
        for (axis,symbol) in symbols.iter().enumerate() {
            let mut exponents=[0;UnitDim::AXIS_COUNT];exponents[axis]=i8::MIN;
            let dim=UnitDim::from_exponents(exponents);
            assert_eq!(dim.format(),format!("1/{symbol}^128"));
        }
    }

    #[test]
    fn reciprocal_128_is_readable_without_a_positive_128th_power() {
        let dim = UnitDim::parse_canonical("1/m^128").unwrap();
        assert_eq!(dim.exponents()[0], i8::MIN);
        assert_eq!(linear_unit_expression(&dim.format()),
            Some((dim, num_rational::BigRational::from_integer(1.into()))));
        assert_eq!(unit_literal_dim("1/m^129"), None);
        assert_eq!(unit_literal_dim("m^128"), None);
        assert_eq!(unit_literal_dim("1/KRW^128"), None);
    }

    #[test]
    fn unit_add_cm_and_m_is_ok() {
        let a = UnitValue::new(Fixed64::from_i64(100), Unit::Centimeter);
        let b = UnitValue::new(Fixed64::from_i64(1), Unit::Meter);
        let sum = a.add(b).expect("unit add");
        assert_eq!(sum.dim, UnitDim::LENGTH);
        let expected = Fixed64::from_i64(2);
        assert_eq!(sum.value, expected);
    }

    #[test]
    fn exact_scaled_units_round_once_and_reject_range_loss() {
        let centimeters = Unit::Centimeter.spec();
        for (raw, expected) in [(0, 0), (150, 2), (-150, -2)] {
            let value = Fixed64::from_raw_i64(raw);
            let scaled = UnitValue::try_from_spec(value, centimeters).unwrap();
            assert_eq!(scaled.value.raw_i64(), expected);
            assert_eq!(UnitValue::from_spec(value, centimeters), scaled);
        }
        for raw in [50, -50] {
            let value = Fixed64::from_raw_i64(raw);
            assert_eq!(
                UnitValue::try_from_spec(value, centimeters),
                Err(UnitError::Underflow)
            );
        }
        let distance = UnitValue::new(Fixed64::from_i64(-2), Unit::Meter);
        assert_eq!(distance.to_unit(centimeters), Ok(Fixed64::from_i64(-200)));
        assert_eq!(
            UnitValue::try_from_spec(Fixed64::MAX, Unit::Kilometer.spec()),
            Err(UnitError::Overflow)
        );
        let long_distance = UnitValue::new(Fixed64::MAX, Unit::Meter);
        assert_eq!(long_distance.to_unit(centimeters), Err(UnitError::Overflow));
    }

    #[test]
    fn unit_add_length_and_time_is_error() {
        let a = UnitValue::new(Fixed64::from_i64(1), Unit::Meter);
        let b = UnitValue::new(Fixed64::from_i64(1), Unit::Second);
        let err = a.add(b).expect_err("dimension mismatch");
        assert_eq!(
            err,
            UnitError::DimensionMismatch {
                left: UnitDim::LENGTH,
                right: UnitDim::TIME
            }
        );
    }

    #[test]
    fn amount_of_substance_is_ninth_independent_axis() {
        assert_eq!(UnitDim::AXIS_COUNT, 9);
        assert_eq!(
            UnitDim::AXIS_ORDER_V2,
            [
                "length",
                "time",
                "mass",
                "angle",
                "pixel",
                "temperature",
                "krw",
                "usd",
                "amount_of_substance",
            ]
        );
        assert_eq!(
            UnitDim::AMOUNT_OF_SUBSTANCE.exponents(),
            [0, 0, 0, 0, 0, 0, 0, 0, 1]
        );
        assert_ne!(UnitDim::AMOUNT_OF_SUBSTANCE, UnitDim::NONE);
        assert_ne!(UnitDim::AMOUNT_OF_SUBSTANCE, UnitDim::MASS);
        assert_eq!(UnitDim::AMOUNT_OF_SUBSTANCE.format(), "mol");
        assert_eq!(
            unit_spec_from_symbol("mol").map(|spec| spec.dim),
            Some(UnitDim::AMOUNT_OF_SUBSTANCE)
        );
    }

    #[test]
    fn amount_of_substance_algebra_preserves_dimension() {
        let amount = UnitValue::new(Fixed64::from_i64(2), Unit::Mole);
        let other = UnitValue::new(Fixed64::from_i64(3), Unit::Mole);
        assert_eq!(
            amount.add(other).expect("same amount dimension").dim,
            UnitDim::AMOUNT_OF_SUBSTANCE
        );
        assert_eq!(
            amount.mul(other).dim.exponents(),
            [0, 0, 0, 0, 0, 0, 0, 0, 2]
        );
        assert_eq!(
            amount.div(other).expect("amount division").dim,
            UnitDim::NONE
        );
    }

    #[test]
    fn unit_division_builds_speed_dim() {
        let distance = UnitValue::new(Fixed64::from_i64(10), Unit::Meter);
        let time = UnitValue::new(Fixed64::from_i64(2), Unit::Second);
        let speed = distance.div(time).expect("div");
        assert_eq!(speed.dim, UnitDim::SPEED);
    }

    #[test]
    fn unit_division_preserves_overflow_instead_of_misclassifying_it_as_zero_division() {
        let max = UnitValue {
            value: Fixed64::MAX,
            dim: UnitDim::NONE,
        };
        let smallest = UnitValue {
            value: Fixed64::from_raw_i64(1),
            dim: UnitDim::NONE,
        };

        assert_eq!(max.div(smallest), Err(UnitError::Overflow));
        assert_eq!(
            max.div_scalar(Fixed64::from_raw_i64(1)),
            Err(UnitError::Overflow)
        );
    }

    #[test]
    fn compound_literal_scales_are_exact_and_exclude_offsets_and_money() {
        use num_rational::BigRational;
        for (text, n, d) in [
            ("cm/s", 1, 100), ("km/h", 5, 18), ("g/cm^3", 1000, 1),
            ("cm*cm", 1, 10000), ("cm/(s*s)", 1, 100),
        ] {
            let (dim, scale) = linear_unit_expression(text).unwrap();
            assert_eq!(Some(dim), unit_expression_dim(text));
            assert_eq!(scale, BigRational::new(n.into(), d.into()));
        }
        for text in ["C/s", "F*m", "KRW/s", "USD*kg", "xyz/s", "m/s/s", "m/s*kg", "cm^128"] {
            assert!(linear_unit_expression(text).is_none(), "{text}");
        }
    }

    #[test]
    fn unit_kmh_scales_to_mps() {
        let speed = UnitValue::new(Fixed64::from_i64(36), Unit::KilometerPerHour);
        let expected = Fixed64::from_i64(10);
        assert_eq!(speed.value, expected);
    }

    #[test]
    fn temperature_units_normalize_to_kelvin() {
        let celsius = UnitValue::new(Fixed64::from_i64(25), Unit::Celsius);
        let fahrenheit = UnitValue::new(Fixed64::from_i64(77), Unit::Fahrenheit);
        let kelvin = UnitValue::new(Fixed64::from_ratio(29_815, 100), Unit::Kelvin);
        let expected = Fixed64::from_ratio(29_815, 100);
        assert_eq!(celsius.dim, UnitDim::TEMPERATURE);
        assert_eq!(fahrenheit.dim, UnitDim::TEMPERATURE);
        assert_eq!(kelvin.dim, UnitDim::TEMPERATURE);
        assert!((celsius.value.raw_i64() - expected.raw_i64()).abs() <= 1);
        assert!((fahrenheit.value.raw_i64() - expected.raw_i64()).abs() <= 1);
        assert!((kelvin.value.raw_i64() - expected.raw_i64()).abs() <= 1);
    }

    #[test]
    fn temperature_units_convert_back_to_surface_units() {
        let kelvin = UnitValue::new(Fixed64::from_ratio(29_815, 100), Unit::Kelvin);
        let as_c = kelvin.to_unit(Unit::Celsius.spec()).expect("to celsius");
        let as_f = kelvin
            .to_unit(Unit::Fahrenheit.spec())
            .expect("to fahrenheit");
        assert!((as_c.raw_i64() - Fixed64::from_i64(25).raw_i64()).abs() <= 2);
        assert!((as_f.raw_i64() - Fixed64::from_i64(77).raw_i64()).abs() <= 2);
    }

    #[test]
    fn unit_currency_mismatch_is_error() {
        let a = UnitValue::new(Fixed64::from_i64(1), Unit::Krw);
        let b = UnitValue::new(Fixed64::from_i64(1), Unit::Usd);
        let err = a.add(b).expect_err("dimension mismatch");
        assert_eq!(
            err,
            UnitError::DimensionMismatch {
                left: UnitDim::KRW,
                right: UnitDim::USD
            }
        );
    }

    #[test]
    fn resource_tag_includes_unit_suffix() {
        let tag = resource_tag_with_unit("speed", Unit::Meter);
        assert_eq!(tag, "speed@m");
    }
}
