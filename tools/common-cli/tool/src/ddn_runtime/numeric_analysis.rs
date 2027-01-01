//! Unit suffixes and numerical analysis; unchanged implementations.
use super::*;
use super::numeric_values::ExactNumeric;
// F5-GA[NUMERIC_ARGS] Each numeric argument reader rejects its wrong exact arity before indexing this immutable slice: List1, quantile2/3 (index2 only under len3), derivative4, integral/bisection5, polynomial/inequality2. No helper mutates the slice between guard and access.

pub(super) fn apply_suffix_value(value: Value, suffix: &AtSuffix) -> Result<Value, EvalError> {
    match suffix {
        AtSuffix::Unit(unit) => apply_unit_suffix(value, unit),
        AtSuffix::Asset(path) => {
            let handle = gate0_registry::resolve_asset_handle(path)?;
            Ok(Value::ResourceHandle(handle))
        }
    }
}

pub(super) fn is_offset_temperature(value: &Value) -> bool {
    matches!(value, Value::ExactUnit(unit) if unit.is_offset_temperature())
}

pub(super) fn offset_temperature_addition_error() -> EvalError {
    EvalError::from(
        "E_OFFSET_TEMPERATURE_ARITHMETIC: 섭씨나 화씨로 적은 온도끼리는 더할 수 없습니다. 평균을 구하려면 기온들의 평균을 쓰세요."
            .to_owned(),
    )
}

pub(super) fn exact_unit_error(error: ddonirang_core::exact_unit::ExactUnitError) -> EvalError {
    use ddonirang_core::exact_unit::ExactUnitError;
    match error {
        ExactUnitError::DimensionMismatch { left, right } => unit_error(UnitError::DimensionMismatch { left, right }),
        ExactUnitError::DimensionOverflow => ArithmeticFaultKind::Overflow.into(),
        ExactUnitError::DivisionByZero => unit_error(UnitError::DivisionByZero),
    }
}

/// Small integers share Fixed64 storage with approximate values. The caller
/// must establish integer ownership before using the exact unit path.
pub(super) fn apply_integer_unit_suffix(number: Fixed64, unit: &str) -> Result<Value, EvalError> {
    if number.frac_part() != 0 {
        return Err("E_TYPE_MISMATCH: 바른수 자리에는 정수가 필요합니다".to_owned().into());
    }
    let Some(spec) = unit_spec_from_symbol(unit) else {
        return apply_unit_suffix(Value::Fixed64(number), unit);
    };
    let magnitude = BigRational::from_integer(BigInt::from(number.int_part()));
    ddonirang_core::exact_unit::ExactUnitValue::from_unit_with_intent(
        &magnitude, spec, ddonirang_core::saved_rational::ExactDisplayIntent::Neutral,
    ).map(Value::ExactUnit).map_err(exact_unit_error)
}

// A degree has no rational scale to rad. Keep its rational coefficient
// in a tagged symbolic value, outside the nine-axis unit wire.
pub(super) fn degree_value(value: &Value) -> Result<Value, EvalError> {
    if degree_coefficient(value)?.is_some() { return Err("E_UNIT_ALREADY_ATTACHED: 도 단위가 이미 있습니다".to_string().into()); }
    let ratio = match value {
        Value::ExactNumber(number) if number.dim().is_dimensionless() =>
            number.number().to_rational().map_err(|_| EvalError::from("도에는 유리수를 넣으세요".to_string()))?,
        _ => super::numeric_values::exact_numeric_from_value(value)?
            .ok_or_else(|| EvalError::from("도에는 단위가 없는 유리수를 넣으세요".to_string()))?.value,
    };
    Ok(degree_from_ratio(ratio))
}

fn degree_from_ratio(ratio: BigRational) -> Value {
    Value::Formula(Formula {
        raw: format!("{ratio}@도"), dialect: FormulaDialect::Other("ddn-degree-v1".into()), explicit_tag: false,
    })
}

fn degree_coefficient(value: &Value) -> Result<Option<BigRational>, EvalError> {
    let Value::Formula(formula) = value else { return Ok(None); };
    if !formula.is_degree() { return Ok(None); }
    formula.raw.strip_suffix("@도").and_then(|raw| raw.parse::<BigRational>().ok())
        .filter(|ratio| ratio.denom() > &BigInt::from(0))
        .map(Some).ok_or_else(|| EvalError::from("도 단위의 값이 잘못되었습니다".to_string()))
}

pub(super) fn degree_infix(left: &Value, right: &Value, op: &str, negated: bool)
    -> Result<Option<Value>, EvalError>
{
    if !matches!(left, Value::Formula(_)) && !matches!(right, Value::Formula(_)) { return Ok(None); }
    let a = degree_coefficient(left)?;
    let b = degree_coefficient(right)?;
    if a.is_none() && b.is_none() { return Ok(None); }
    let value = match (a, b, op) {
        (None, Some(b), "-") if negated => degree_from_ratio(-b),
        (Some(a), Some(b), "+") => degree_from_ratio(a + b),
        (Some(a), Some(b), "-") => degree_from_ratio(a - b),
        (Some(a), Some(b), "==") => Value::Bool(a == b),
        (Some(a), Some(b), "!=") => Value::Bool(a != b),
        _ => {
            let has_radian = [left, right].iter().any(|value| match value {
                Value::Unit(unit) => unit.dim == UnitDim::ANGLE,
                Value::ExactUnit(unit) => unit.dim() == UnitDim::ANGLE,
                Value::Binary64(unit) => unit.dim() == UnitDim::ANGLE,
                _ => false,
            });
            return Err(crate::numeric_constraint_plan::degree_infix_advice(op, has_radian).to_string().into());
        }
    };
    Ok(Some(value))
}

impl EvalContext<'_> {
    pub(super) fn degree_trig(&self, func: &str, input: &Value) -> Result<Option<Value>, EvalError> {
        use ddonirang_core::exact_number::RuntimeExactNumber;
        use ddonirang_core::exact_statistics::{ExactNumber, exact_square_root, StatisticsError};
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        let Some(angle) = degree_coefficient(input)? else { return Ok(None); };
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
            &[angle.numer(), angle.denom()], &[angle.numer(), angle.denom()])?;
        let period = angle.denom() * BigInt::from(360);
        let degrees = ((angle.numer() % &period) + &period) % &period;
        let n = if &degrees % angle.denom() == BigInt::from(0) {
            u16::try_from(&degrees / angle.denom()).ok()
        } else { None };
        let exact = degree_trig_coefficients(func, n)?;
        let Some((sign, radicand, denominator)) = exact else {
            let name = match func { builtin::SIN => "sin", builtin::COS => "cos", _ => "tan" };
            return Ok(Some(Value::Formula(Formula {
                raw: format!("{name}(({angle}) * pi / 180)"), dialect: FormulaDialect::Ascii, explicit_tag: false,
            })));
        };
        let value = if radicand == 1 {
            ExactNumber::from_rational(BigRational::new(sign.into(), denominator.into()))
        } else {
            let square = BigRational::new(radicand.into(), BigInt::from(denominator * denominator));
            let root = exact_square_root(&square, |before, after|
                self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after))
                .map_err(|error| match error {
                    StatisticsError::Resource(error) => EvalError::from(error),
                    _ => EvalError::from("도 단위의 정확한 제곱근을 계산할 수 없습니다".to_string()),
                })?;
            if sign < 0 {
                root.scale(&BigRational::from_integer((-1).into()), |before, after|
                    self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after))
                    .map_err(|error| match error {
                        StatisticsError::Resource(error) => EvalError::from(error),
                        _ => EvalError::from("도 단위의 부호를 바꿀 수 없습니다".to_string()),
                    })?
            } else { root }
        };
        let result = RuntimeExactNumber::from_number(value, 64 * 1024 * 1024)
            .map_err(|_| EvalError::from("정확수의 자원 한도를 넘었습니다".to_string()))?;
        Ok(Some(Value::ExactNumber(std::sync::Arc::new(result))))
    }
}

pub(crate) fn degree_trig_coefficients(func: &str, n: Option<u16>) -> Result<Option<(i32, i32, i32)>, EvalError> {
    use ddonirang_lang::stdlib::builtin_registry as builtin;
    Ok(match (func, n) {
            (builtin::SIN, Some(n)) => sine_degree(n),
            (builtin::COS, Some(n)) => sine_degree((n + 90) % 360),
            (builtin::TAN, Some(n)) => match n % 180 {
                0 => Some((0, 1, 1)), 30 => Some((1, 3, 3)), 45 => Some((1, 1, 1)),
                60 => Some((1, 3, 1)),
                90 => return Err("E_TAN_UNDEFINED: 90도와 270도의 탄젠트는 정의되지 않습니다".to_string().into()),
                120 => Some((-1, 3, 1)), 135 => Some((-1, 1, 1)), 150 => Some((-1, 3, 3)),
                _ => None,
            },
            _ => None,
        })
}

// (sign, radicand, denominator) denotes sign * sqrt(radicand) / denominator.
fn sine_degree(n: u16) -> Option<(i32, i32, i32)> {
    let sign = if n >= 180 { -1 } else { 1 };
    let acute = n % 180;
    match acute.min(180 - acute) {
        0 => Some((0, 1, 1)), 30 => Some((sign, 1, 2)),
        45 => Some((sign, 2, 2)), 60 => Some((sign, 3, 2)),
        90 => Some((sign, 1, 1)), _ => None,
    }
}

pub(super) fn apply_unit_suffix(value: Value, unit: &str) -> Result<Value, EvalError> {
    if unit == "도" { return degree_value(&value); }
    let Some(spec) = unit_spec_from_symbol(unit) else {
        let (dim, scale) = ddonirang_core::units::linear_unit_expression(unit)
            .ok_or_else(|| EvalError::from(format!("단위 '{}'{particle} 알 수 없습니다", unit,
                particle = ddonirang_lang::name_particle(&unit, "를"))))?;
        use ddonirang_core::{exact_unit::ExactUnitValue, saved_rational::ExactDisplayIntent};
        let (magnitude, intent) = match &value {
            Value::Integer(number) => (number.ratio().clone(), ExactDisplayIntent::Neutral),
            Value::Rational(number) => (number.ratio().clone(), number.display_intent()),
            Value::Fixed64(number) => (BigRational::new(number.raw_i64().into(), (1_i64 << 32).into()), ExactDisplayIntent::Neutral),
            Value::ExactUnit(number) if number.dim() == dim => return Ok(value),
            Value::ExactUnit(number) => return Err(unit_error(UnitError::DimensionMismatch { left: number.dim(), right: dim })),
            Value::Unit(number) if number.dim == dim => return Ok(value),
            Value::Unit(number) => return Err(unit_error(UnitError::DimensionMismatch { left: number.dim, right: dim })),
            _ => return Err("단위는 수치에만 붙일 수 있습니다".to_string().into()),
        };
        return ExactUnitValue::from_canonical_with_intent(magnitude * scale, dim, intent)
            .map(Value::ExactUnit).map_err(exact_unit_error);
    };
    match value {
        Value::Fixed64(v) => Ok(Value::Unit(UnitValue::try_from_spec(v, spec).map_err(unit_error)?)),
        Value::Integer(ref value) => ddonirang_core::exact_unit::ExactUnitValue::from_unit_with_intent(value.ratio(), spec,
            ddonirang_core::saved_rational::ExactDisplayIntent::Neutral)
            .map(Value::ExactUnit).map_err(exact_unit_error),
        Value::Rational(ref value) => ddonirang_core::exact_unit::ExactUnitValue::from_unit_with_intent(value.ratio(), spec, value.display_intent())
            .map(Value::ExactUnit).map_err(exact_unit_error),
        Value::ExactUnit(ref existing) => {
            if existing.dim() != spec.dim {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: existing.dim(), right: spec.dim,
                }));
            }
            Ok(value)
        }
        Value::Unit(existing) => {
            if existing.dim != spec.dim {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: existing.dim,
                    right: spec.dim,
                }));
            }
            Ok(Value::Unit(existing))
        }
        _ => Err("단위는 수치에만 붙일 수 있습니다".to_string().into()),
    }
}

pub(super) fn parse_resource_unit_tag(tag: &str) -> Option<ddonirang_core::UnitSpec> {
    let (name, unit) = tag.rsplit_once('@')?;
    if name.is_empty() {
        return None;
    }
    unit_spec_from_symbol(unit)
}

pub(super) fn unit_value_from_value(value: &Value) -> Result<UnitValue, EvalError> {
    match value {
        Value::Fixed64(v) => Ok(UnitValue {
            value: *v,
            dim: UnitDim::NONE,
        }),
        Value::Unit(unit) => Ok(*unit),
        Value::Pack(_) => {
            if let Some(value) = exact_dataset_scalar_unit_value(value) {
                return Ok(value);
            }
            let Some(v) = numeric_pack_approx(value) else {
                return Err("수치가 필요합니다".to_string().into());
            };
            Ok(UnitValue {
                value: v,
                dim: UnitDim::NONE,
            })
        }
        _ => Err("수치가 필요합니다".to_string().into()),
    }
}

impl EvalContext<'_> {
    fn exact_collection_total(&self, items: &[Value]) -> Result<(BigRational, UnitDim), EvalError> {
        let mut total = BigRational::from_integer(BigInt::from(0));
        let mut dimension = None;
        for item in items {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            let (magnitude, dim): (BigRational, UnitDim) = match item {
                Value::ExactUnit(value) => (value.magnitude().clone(), value.dim()),
                Value::Unit(value) => (ExactNumeric::from_fixed64(value.value).value, value.dim),
                _ => {
                    if let Some(exact) = exact_numeric_from_value(item)? {
                        (exact.value, UnitDim::NONE)
                    } else if let Some(value) = exact_dataset_scalar_unit_value(item) {
                        (ExactNumeric::from_fixed64(value.value).value, value.dim)
                    } else {
                        return Err("차림의 합계·평균에는 정확한 수 또는 같은 차원의 단위값을 넣어 주세요".to_owned().into());
                    }
                }
            };
            if let Some(expected) = dimension {
                if expected != dim {
                    return Err(unit_error(UnitError::DimensionMismatch { left: expected, right: dim }));
                }
            } else {
                dimension = Some(dim);
            }
            let mut meter = self.work_cost.borrow_mut();
            meter.charge_bigint_rational_primitive(
                &[total.numer(), total.denom(), magnitude.numer(), magnitude.denom()],
                &[],
            )?;
            total += magnitude;
            meter.charge_bigint_rational_primitive(&[], &[total.numer(), total.denom()])?;
        }
        Ok((total, dimension.unwrap_or(UnitDim::NONE)))
    }

    fn exact_collection_result(&self, value: BigRational, dim: UnitDim) -> Result<Value, EvalError> {
        if dim.is_dimensionless() {
            Ok(make_rational_pack_from_big_rational(&value))
        } else {
            ddonirang_core::exact_unit::ExactUnitValue::from_canonical(value, dim)
                .map(Value::ExactUnit)
                .map_err(exact_unit_error)
        }
    }

    pub(super) fn exact_collection_sum(&self, items: &[Value]) -> Result<Value, EvalError> {
        let (total, dim) = self.exact_collection_total(items)?;
        self.exact_collection_result(total, dim)
    }

    pub(super) fn exact_collection_mean(&self, items: &[Value]) -> Result<Value, EvalError> {
        if items.is_empty() {
            return Ok(Value::None);
        }
        let (total, dim) = self.exact_collection_total(items)?;
        let count = BigInt::from(items.len());
        let mut meter = self.work_cost.borrow_mut();
        meter.charge_bigint_rational_primitive(&[total.numer(), total.denom(), &count], &[])?;
        let average = total / count;
        meter.charge_bigint_rational_primitive(&[], &[average.numer(), average.denom()])?;
        drop(meter);
        self.exact_collection_result(average, dim)
    }
}

pub(super) fn numeric_value(value: &Value) -> Option<UnitValue> {
    match value {
        Value::Fixed64(v) => Some(UnitValue {
            value: *v,
            dim: UnitDim::NONE,
        }),
        Value::Unit(unit) => Some(*unit),
        Value::Pack(_) => exact_dataset_scalar_unit_value(value).or_else(|| {
            numeric_pack_approx(value).map(|v| UnitValue {
                value: v,
                dim: UnitDim::NONE,
            })
        }),
        _ => None,
    }
}

pub(super) fn exact_dataset_scalar_unit_value(value: &Value) -> Option<UnitValue> {
    let Value::Pack(fields) = value else {
        return None;
    };
    if fields.len() != 7 {
        return None;
    }
    let kind = match fields.get("kind")? {
        Value::String(value) => value.as_str(),
        _ => return None,
    };
    if !matches!(kind, "integer" | "fixed64") {
        return None;
    }
    let raw = match fields.get("value")? {
        Value::String(value) => value,
        _ => return None,
    };
    let parsed = Fixed64::parse_decimal_exact(raw)?;
    let dim = match fields.get("unit")? {
        Value::None => UnitDim::NONE,
        Value::String(unit) if unit == "mol" => UnitDim::AMOUNT_OF_SUBSTANCE,
        _ => return None,
    };
    match fields.get("name")? {
        Value::String(name) if !name.is_empty() => {}
        _ => return None,
    }
    match fields.get("source_locator")? {
        Value::String(locator) if !locator.is_empty() => {}
        _ => return None,
    }
    match fields.get("content_sha256")? {
        Value::String(hash)
            if hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) => {}
        _ => return None,
    }
    match fields.get("row_source_ordinal")? {
        Value::String(value) if value.parse::<u64>().is_ok() => {}
        _ => return None,
    }
    Some(UnitValue { value: parsed, dim })
}

pub(super) fn unit_value_to_value(value: UnitValue) -> Value {
    if value.is_dimensionless() {
        Value::Fixed64(value.value)
    } else {
        Value::Unit(value)
    }
}

pub(super) fn unit_error(err: UnitError) -> EvalError {
    EvalError::from(err)
}

pub(super) fn fixed64_floor(value: Fixed64) -> Fixed64 {
    Fixed64::from_i64(value.int_part())
}

pub(super) fn fixed64_to_f64(value: Fixed64) -> f64 {
    value.raw_i64() as f64 / Fixed64::SCALE_F64
}

pub(super) fn fixed64_from_host_f64_checked(value: f64) -> Result<Fixed64, ArithmeticFaultKind> {
    let raw = value * Fixed64::SCALE_F64;
    let rounded = raw.round_ties_even();
    if !rounded.is_finite() || rounded < i64::MIN as f64 || rounded >= i64::MAX as f64 {
        return Err(ArithmeticFaultKind::Overflow);
    }
    Ok(Fixed64::from_raw_i64(rounded as i64))
}

pub(super) fn fixed64_ceil(value: Fixed64) -> Result<Fixed64, ArithmeticFaultKind> {
    if value.frac_part() == 0 {
        Ok(Fixed64::from_raw_i64(
            value.raw_i64() & !((1_i64 << Fixed64::FRAC_BITS) - 1),
        ))
    } else {
        Fixed64::from_raw_i64(value.raw_i64() & !((1_i64 << Fixed64::FRAC_BITS) - 1))
            .checked_add(Fixed64::ONE)
    }
}

pub(super) fn fixed64_round_even(value: Fixed64) -> Result<Fixed64, ArithmeticFaultKind> {
    let raw = value.raw_i64() as i128;
    if raw == 0 {
        return Ok(Fixed64::ZERO);
    }
    let sign = if raw < 0 { -1 } else { 1 };
    let abs = raw.abs();
    let frac_mask = (1_i128 << Fixed64::FRAC_BITS) - 1;
    let int_part = abs >> Fixed64::FRAC_BITS;
    let frac = abs & frac_mask;
    let half = 1_i128 << (Fixed64::FRAC_BITS - 1);
    let mut rounded = int_part;
    if frac > half || (frac == half && (int_part & 1) != 0) {
        rounded += 1;
    }
    let raw = (rounded * sign) << Fixed64::FRAC_BITS;
    i64::try_from(raw)
        .map(Fixed64::from_raw_i64)
        .map_err(|_| ArithmeticFaultKind::Overflow)
}

pub(super) fn fixed64_abs(value: Fixed64) -> Result<Fixed64, ArithmeticFaultKind> {
    let raw = value.raw_i64();
    if raw == i64::MIN {
        return Err(ArithmeticFaultKind::Overflow);
    }
    Ok(Fixed64::from_raw_i64(raw.abs()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PercentileMode {
    Linear,
    NearestRank,
}

pub(super) fn expect_numeric_list_arg(
    args: &[Value],
    func_name: &str,
    work_cost: &RefCell<WorkCostMeter>,
) -> Result<Vec<UnitValue>, EvalError> {
    if args.len() != 1 {
        return Err(format!("{func_name}{particle} 인자 1개를 받습니다", particle = ddonirang_lang::name_particle(&func_name, "는"))
            .to_string()
            .into());
    }
    let Value::List(items) = &args[0] else {
        return Err(format!("{func_name}{particle} 차림 인자를 받습니다", particle = ddonirang_lang::name_particle(&func_name, "는"))
            .to_string()
            .into());
    };
    let mut values = Vec::with_capacity(items.len());
    for item in items {
        work_cost.borrow_mut().charge_element_visits(1)?;
        values.push(unit_value_from_value(item)?);
    }
    if let Some(head) = values.first() {
        for item in values.iter().skip(1) {
            if item.dim != head.dim {
                return Err(unit_error(UnitError::DimensionMismatch {
                    left: head.dim,
                    right: item.dim,
                }));
            }
        }
    }
    Ok(values)
}

pub(super) fn expect_quantile_args(
    args: &[Value],
    work_cost: &RefCell<WorkCostMeter>,
) -> Result<(Vec<UnitValue>, Fixed64, PercentileMode), EvalError> {
    if args.len() != 2 && args.len() != 3 {
        return Err("분위수는 인자 2개 또는 3개를 받습니다".to_string().into());
    }
    let values = expect_numeric_list_arg(&args[..1], "분위수", work_cost)?;
    let percentile = unit_value_from_value(&args[1])?;
    if !percentile.is_dimensionless() {
        return Err(unit_error(UnitError::DimensionMismatch {
            left: percentile.dim,
            right: UnitDim::NONE,
        }));
    }
    if percentile.value.raw_i64() < 0 || percentile.value.raw_i64() > Fixed64::ONE.raw_i64() {
        return Err(EvalError::QuantileDomain {
            message: "분위수 p는 0..1 범위여야 합니다",
            original_span: None,
        });
    }
    let mode = if args.len() == 3 {
        parse_percentile_mode(&args[2])?
    } else {
        PercentileMode::Linear
    };
    Ok((values, percentile.value, mode))
}

pub(super) fn parse_percentile_mode(value: &Value) -> Result<PercentileMode, EvalError> {
    let Value::String(mode) = value else {
        return Err("분위수 mode는 글이어야 합니다".to_string().into());
    };
    match mode.trim() {
        "선형보간" => Ok(PercentileMode::Linear),
        "최근순위" => Ok(PercentileMode::NearestRank),
        _ => Err(EvalError::QuantileDomain {
            message: "분위수 mode는 선형보간 또는 최근순위여야 합니다",
            original_span: None,
        }),
    }
}

pub(super) fn fixed64_to_nonnegative_index(value: Fixed64) -> Result<usize, EvalError> {
    if value.raw_i64() < 0 || value.frac_part() != 0 {
        return Err("분위수 인덱스는 0 이상의 정수여야 합니다"
            .to_string()
            .into());
    }
    Ok(value.int_part() as usize)
}

pub(super) fn nearest_rank_index(p: Fixed64, len: usize) -> Result<usize, EvalError> {
    if len == 0 {
        return Err("분위수 입력 목록이 비어 있습니다".to_string().into());
    }
    let p_raw = p.raw_i64() as i128;
    let n = len as i128;
    let scale = Fixed64::ONE_RAW as i128;
    let rank = if p_raw <= 0 {
        1
    } else {
        ((p_raw * n) + (scale - 1)) / scale
    };
    let clamped_rank = rank.clamp(1, n);
    Ok((clamped_rank - 1) as usize)
}

pub(super) struct NumericFormulaPrepared {
    pub(super) parsed: ParsedFormula,
    pub(super) var_name: String,
}

pub(super) fn expect_numeric_derivative_args(
    args: &[Value],
    label: &'static str,
) -> Result<(Formula, String, UnitValue, UnitValue), EvalError> {
    if args.len() != 4 {
        return Err(format!("{label}{particle} 인자 4개를 받습니다", particle = ddonirang_lang::name_particle(&label, "는")).to_string().into());
    }
    let formula = match &args[0] {
        Value::Formula(value) => value.clone(),
        _ => {
            return Err(format!("{label}{particle} 수식값 인자가 필요합니다", particle = ddonirang_lang::name_particle(&label, "는"))
                .to_string()
                .into())
        }
    };
    let raw_var = match &args[1] {
        Value::String(text) => text.clone(),
        _ => {
            return Err(format!("{label} 변수 이름이 글이어야 합니다")
                .to_string()
                .into())
        }
    };
    let var_name = raw_var.trim().trim_start_matches('#').to_string();
    if var_name.is_empty() {
        return Err(
            format!("E_CALC_NUMERIC_BAD_VAR: {label} 변수 이름이 비어 있습니다")
                .to_string()
                .into(),
        );
    }
    let point = unit_value_from_value(&args[2])?;
    let step = unit_value_from_value(&args[3])?;
    if point.dim != step.dim {
        return Err(unit_error(UnitError::DimensionMismatch {
            left: point.dim,
            right: step.dim,
        }));
    }
    if step.value.raw_i64() == 0 {
        return Err(EvalError::NumericStepDomain {
            label,
            reason: "스텝은 0이 될 수 없습니다",
            original_span: None,
        });
    }
    Ok((formula, var_name, point, step))
}

pub(super) fn expect_numeric_integral_args(
    args: &[Value],
    label: &'static str,
) -> Result<(Formula, String, UnitValue, UnitValue, UnitValue), EvalError> {
    if args.len() != 5 {
        return Err(format!("{label}{particle} 인자 5개를 받습니다", particle = ddonirang_lang::name_particle(&label, "는")).to_string().into());
    }
    let formula = match &args[0] {
        Value::Formula(value) => value.clone(),
        _ => {
            return Err(format!("{label}{particle} 수식값 인자가 필요합니다", particle = ddonirang_lang::name_particle(&label, "는"))
                .to_string()
                .into())
        }
    };
    let raw_var = match &args[1] {
        Value::String(text) => text.clone(),
        _ => {
            return Err(format!("{label} 변수 이름이 글이어야 합니다")
                .to_string()
                .into())
        }
    };
    let var_name = raw_var.trim().trim_start_matches('#').to_string();
    if var_name.is_empty() {
        return Err(
            format!("E_CALC_NUMERIC_BAD_VAR: {label} 변수 이름이 비어 있습니다")
                .to_string()
                .into(),
        );
    }
    let start = unit_value_from_value(&args[2])?;
    let end = unit_value_from_value(&args[3])?;
    let step = unit_value_from_value(&args[4])?;
    if start.dim != end.dim {
        return Err(unit_error(UnitError::DimensionMismatch {
            left: start.dim,
            right: end.dim,
        }));
    }
    if start.dim != step.dim {
        return Err(unit_error(UnitError::DimensionMismatch {
            left: start.dim,
            right: step.dim,
        }));
    }
    if step.value.raw_i64() <= 0 {
        return Err(EvalError::NumericStepDomain {
            label,
            reason: "스텝은 0보다 커야 합니다",
            original_span: None,
        });
    }
    Ok((formula, var_name, start, end, step))
}

pub(super) fn expect_numeric_bisection_args(
    args: &[Value],
    label: &'static str,
) -> Result<(Formula, String, UnitValue, UnitValue, usize), EvalError> {
    if args.len() != 5 {
        return Err(format!("{label}{particle} 인자 5개를 받습니다", particle = ddonirang_lang::name_particle(&label, "는")).to_string().into());
    }
    let formula = match &args[0] {
        Value::Formula(value) => value.clone(),
        _ => {
            return Err(format!("{label}{particle} 수식값 인자가 필요합니다", particle = ddonirang_lang::name_particle(&label, "는"))
                .to_string()
                .into())
        }
    };
    let raw_var = match &args[1] {
        Value::String(text) => text.clone(),
        _ => {
            return Err(format!("{label} 변수 이름이 글이어야 합니다")
                .to_string()
                .into())
        }
    };
    let var_name = raw_var.trim().trim_start_matches('#').to_string();
    if var_name.is_empty() {
        return Err(
            format!("E_CALC_NUMERIC_BAD_VAR: {label} 변수 이름이 비어 있습니다")
                .to_string()
                .into(),
        );
    }
    let lower = unit_value_from_value(&args[2])?;
    let upper = unit_value_from_value(&args[3])?;
    let iterations = unit_value_from_value(&args[4])?;
    if lower.dim != upper.dim {
        return Err(unit_error(UnitError::DimensionMismatch {
            left: lower.dim,
            right: upper.dim,
        }));
    }
    if iterations.dim != UnitDim::NONE {
        return Err(unit_error(UnitError::DimensionMismatch {
            left: iterations.dim,
            right: UnitDim::NONE,
        }));
    }
    let iteration_count = fixed64_to_nonnegative_index(iterations.value)?;
    if iteration_count == 0 {
        return Err(
            "E_CALC_NUMERIC_BAD_ITERATION: 수치해.이분법 반복횟수는 1 이상이어야 합니다"
                .to_string()
                .into(),
        );
    }
    Ok((formula, var_name, lower, upper, iteration_count))
}

pub(super) fn expect_polynomial_solve_args(
    args: &[Value],
    label: &'static str,
) -> Result<(Formula, String), EvalError> {
    if args.len() != 2 {
        return Err(format!("{label}{particle} 인자 2개를 받습니다", particle = ddonirang_lang::name_particle(&label, "는")).into());
    }
    let formula = match &args[0] {
        Value::Formula(value) => value.clone(),
        _ => return Err(format!("{label} 첫 번째 인자는 수식값이어야 합니다").into()),
    };
    let var_name = match &args[1] {
        Value::String(value) => value.trim().trim_start_matches('#').to_string(),
        _ => return Err(format!("{label} 두 번째 인자는 변수 글이어야 합니다").into()),
    };
    if var_name.is_empty() {
        return Err(format!("E_CALC_NUMERIC_BAD_VAR: {label} 변수 이름이 비어 있습니다").into());
    }
    Ok((formula, var_name))
}

pub(super) fn prepare_numeric_formula(
    formula: &Formula,
    var_name: &str,
    label: &'static str,
) -> Result<NumericFormulaPrepared, EvalError> {
    if !matches!(formula.dialect, FormulaDialect::Ascii) {
        return Err(format!(
            "E_CALC_NUMERIC_DIALECT_UNSUPPORTED: {label}{particle} #ascii 수식만 지원합니다",
            particle = ddonirang_lang::name_particle(&label, "는")
        )
        .to_string()
        .into());
    }
    ensure_formula_ident(var_name, &formula.dialect, label)?;
    let parsed = parse_formula_value(formula)?;
    if !parsed.vars.contains(var_name) {
        return Err(format!(
            "E_CALC_NUMERIC_FREEVAR_NOT_FOUND: {label} 변수 '{}'{particle} 수식에 없습니다",
            var_name,
            particle = ddonirang_lang::name_particle(&var_name, "가")
        )
        .to_string()
        .into());
    }
    if parsed.vars.len() != 1 {
        return Err(
            format!("E_CALC_NUMERIC_FREEVAR_AMBIGUOUS: {label} 변수 이름이 여러 개입니다")
                .to_string()
                .into(),
        );
    }
    Ok(NumericFormulaPrepared {
        parsed,
        var_name: var_name.to_string(),
    })
}

pub(super) fn eval_polynomial_solve_result_with_meter(
    args: &[Value],
    work_cost: Option<&Rc<RefCell<WorkCostMeter>>>,
) -> Result<Value, EvalError> {
    let (formula, var_name) = expect_polynomial_solve_args(args, "다항식.풀기")?;
    let _prepared = prepare_numeric_formula(&formula, &var_name, "다항식.풀기")?;
    let zero = Formula {
        raw: "0".to_string(),
        dialect: formula.dialect.clone(),
        explicit_tag: formula.explicit_tag,
    };
    let mut relation_value = make_relation_pack(formula, zero);
    let Value::Pack(relation) = &mut relation_value else {
        return Err("다항식.풀기 relation pack 생성 실패".to_string().into());
    };
    eval_relation_solve_result_with_meter(&[std::mem::take(relation)], work_cost)
}

#[cfg(test)]
pub(super) fn eval_polynomial_solve_result(args: &[Value]) -> Result<Value, EvalError> {
    eval_polynomial_solve_result_with_meter(args, None)
}

pub(super) fn linear_inequality_pack_string_field(
    fields: &BTreeMap<String, Value>,
    field: &str,
) -> Result<String, EvalError> {
    match fields.get(field) {
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(format!("선형부등식 조건 {field} 필드는 글이어야 합니다").into()),
        None => Err(format!("선형부등식 조건에 {field} 필드가 필요합니다").into()),
    }
}

pub(super) fn linear_inequality_pack_formula_field(
    fields: &BTreeMap<String, Value>,
    field: &str,
) -> Result<Formula, EvalError> {
    match fields.get(field) {
        Some(Value::Formula(value)) => Ok(value.clone()),
        Some(_) => Err(format!("선형부등식 조건 {field} 필드는 수식값이어야 합니다").into()),
        None => Err(format!("선형부등식 조건에 {field} 필드가 필요합니다").into()),
    }
}

/// 바른수 and 나눔수 keep their exact value; an older carrier keeps what it holds.
pub(super) fn linear_inequality_pack_boundary_field(
    fields: &BTreeMap<String, Value>,
    field: &str,
) -> Result<BigRational, EvalError> {
    match fields.get(field) {
        Some(Value::Rational(value)) => Ok(value.ratio().clone()),
        Some(Value::Integer(value)) => Ok(value.ratio().clone()),
        Some(value) => {
            let boundary = unit_value_from_value(value)?;
            if boundary.dim != UnitDim::NONE {
                return Err(unit_error(UnitError::DimensionMismatch { left: UnitDim::NONE, right: boundary.dim }));
            }
            Ok(ExactNumeric::from_fixed64(boundary.value).value)
        }
        None => Err(format!("선형부등식 조건에 {field} 필드가 필요합니다").into()),
    }
}

pub(super) fn eval_linear_inequality_solve(
    args: &[Value],
    work_cost: &Rc<RefCell<WorkCostMeter>>,
) -> Result<Value, EvalError> {
    if args.len() != 2 {
        return Err("선형부등식.풀기는 인자 2개를 받습니다".to_string().into());
    }
    let conditions = match &args[0] {
        Value::List(items) => items,
        _ => {
            return Err("선형부등식.풀기 첫 번째 인자는 조건 차림이어야 합니다"
                .to_string()
                .into())
        }
    };
    let var_name = match &args[1] {
        Value::String(value) => value.trim().trim_start_matches('#').to_string(),
        _ => {
            return Err("선형부등식.풀기 두 번째 인자는 변수 글이어야 합니다"
                .to_string()
                .into())
        }
    };
    if var_name.is_empty() {
        return Err("E_LINEAR_INEQUALITY_BAD_VAR: 변수 이름이 비어 있습니다"
            .to_string()
            .into());
    }

    let mut interval = ddonirang_numeric::linear_interval::LinearInterval::<BigRational>::default();
    // Every endpoint is a 나눔수, whatever its value is. The range is as before.
    let published = |value: &BigRational| -> Result<Value, EvalError> {
        super::numeric_values::ratio_to_fixed64(value).ok_or(ArithmeticFaultKind::Overflow)?;
        Ok(super::numeric_values::make_rational_pack_from_big_rational(value))
    };
    for condition in conditions {
        let Value::Pack(fields) = condition else {
            return Err("선형부등식 조건은 묶음이어야 합니다".to_string().into());
        };
        let formula = linear_inequality_pack_formula_field(fields, "식")?;
        let compare = linear_inequality_pack_string_field(fields, "비교")?;
        let boundary = linear_inequality_pack_boundary_field(fields, "경계")?;
        let prepared = prepare_numeric_formula(&formula, &var_name, "선형부등식.풀기")?;
        // The exact polynomial decides the degree and the order of the endpoints.
        let expression = super::formula_values::format_symbolic_formula_expr(&prepared.parsed.expr);
        let Some((slope, constant)) = ddonirang_symbolic::linear_coefficients(&expression, &var_name).ok().flatten() else {
            return Err("E_LINEAR_INEQUALITY_NONLINEAR: V1은 1변수 선형 부등식만 지원합니다".to_string().into());
        };
        work_cost.borrow_mut().charge_bigint_rational_primitive(
            &[slope.numer(), slope.denom(), constant.numer(), constant.denom(), boundary.numer(), boundary.denom()], &[])?;
        interval.constrain(BigRational::zero(), slope, boundary - constant, compare.trim(), |rhs, slope| Some(rhs / slope))
            .map_err(|error| error.message().to_owned())?;
    }

    let mut fields = BTreeMap::new();
    fields.insert(
        "__종류".to_string(),
        Value::String("linear_inequality_solution".to_string()),
    );
    fields.insert("변수".to_string(), Value::String(var_name));
    fields.insert(
        "제약개수".to_string(),
        unit_value_to_value(UnitValue {
            value: Fixed64::from_i64(conditions.len() as i64),
            dim: UnitDim::NONE,
        }),
    );
    if interval.is_empty() {
        fields.insert("상태".to_string(), Value::String("공집합".to_string()));
    } else {
        fields.insert(
            "상태".to_string(),
            Value::String(
                if interval.lower.is_none() && interval.upper.is_none() {
                    "전체"
                } else {
                    "구간"
                }
                .to_string(),
            ),
        );
        if let Some(lower) = interval.lower {
            fields.insert(
                "하한".to_string(),
                published(&lower.value)?,
            );
            fields.insert("하한포함".to_string(), Value::Bool(lower.inclusive));
        }
        if let Some(upper) = interval.upper {
            fields.insert(
                "상한".to_string(),
                published(&upper.value)?,
            );
            fields.insert("상한포함".to_string(), Value::Bool(upper.inclusive));
        }
    }
    Ok(Value::Pack(fields))
}

pub(super) fn eval_numeric_formula_at(
    prepared: &NumericFormulaPrepared,
    x: UnitValue,
    label: &'static str,
) -> Result<UnitValue, EvalError> {
    let mut env = BTreeMap::new();
    env.insert(prepared.var_name.clone(), unit_value_to_value(x));
    eval_formula_expr(&prepared.parsed.expr, &env).map_err(|err| {
        EvalError::Message(format!(
            "E_CALC_NUMERIC_EVAL_FAIL: {label} 수식 평가 실패 ({err})"
        ))
    })
}

pub(super) fn eval_numeric_formula_at_metered(
    prepared: &NumericFormulaPrepared,
    x: UnitValue,
    label: &'static str,
    work_cost: &Rc<RefCell<WorkCostMeter>>,
) -> Result<UnitValue, EvalError> {
    work_cost.borrow_mut().charge_solver_evaluations(1)?;
    work_cost.borrow_mut().enter_call()?;
    let result = eval_numeric_formula_at(prepared, x, label);
    work_cost.borrow_mut().exit_call();
    result
}

pub(super) struct CheckedNumericalArithmetic;

impl crate::fixed_trapezoid::Arithmetic for CheckedNumericalArithmetic {
    type Scalar = Fixed64;
    type Error = EvalError;

    fn integer(&self, number: i64) -> Fixed64 {
        Fixed64::from_i64(number)
    }

    fn abs(&self, value: Fixed64) -> Result<Fixed64, EvalError> {
        Ok(fixed64_abs(value)?)
    }

    fn add(&self, left: Fixed64, right: Fixed64) -> Result<Fixed64, EvalError> {
        Ok(left.checked_add(right)?)
    }

    fn sub(&self, left: Fixed64, right: Fixed64) -> Result<Fixed64, EvalError> {
        Ok(left.checked_sub(right)?)
    }

    fn mul(&self, left: Fixed64, right: Fixed64) -> Result<Fixed64, EvalError> {
        Ok(left.checked_mul(right)?)
    }

    fn div(&self, left: Fixed64, right: Fixed64) -> Result<Fixed64, EvalError> {
        Ok(left.try_div(right)?)
    }
}

pub(super) fn numeric_trapezoid_integral(
    prepared: &NumericFormulaPrepared,
    start: UnitValue,
    end: UnitValue,
    segments: usize,
    work_cost: &Rc<RefCell<WorkCostMeter>>,
) -> Result<UnitValue, EvalError> {
    let (value, y_dim) = crate::fixed_trapezoid::integrate(
        &CheckedNumericalArithmetic, start.value, end.value, segments,
        |value| {
            let x = UnitValue { value, dim: start.dim };
            let y = eval_numeric_formula_at_metered(prepared, x, "적분.사다리꼴", work_cost)?;
            Ok((y.value, y.dim))
        },
        |left, right| unit_error(UnitError::DimensionMismatch { left, right }),
        || "E_CALC_NUMERIC_BAD_STEP: 적분.사다리꼴 구간 수가 0입니다".to_string().into(),
    )?;
    Ok(UnitValue { value, dim: y_dim.unwrap_or(UnitDim::NONE).add(start.dim) })
}

pub(super) fn numeric_bisection_root(
    prepared: &NumericFormulaPrepared,
    lower: UnitValue,
    upper: UnitValue,
    iterations: usize,
    work_cost: &Rc<RefCell<WorkCostMeter>>,
) -> Result<(UnitValue, UnitValue, usize), EvalError> {
    let ((root, root_dim), (residual, residual_dim), used) = crate::fixed_trapezoid::bisection(
        &CheckedNumericalArithmetic,
        (lower.value, lower.dim),
        (upper.value, upper.dim),
        iterations,
        |(value, dim)| {
            let sampled = eval_numeric_formula_at_metered(
                prepared, UnitValue { value, dim }, "수치해.이분법", work_cost,
            )?;
            Ok((sampled.value, sampled.dim))
        },
        |left, right| unit_error(UnitError::DimensionMismatch { left, right }),
        || EvalError::NumericBracketDomain { original_span: None },
    )?;
    Ok((UnitValue { value: root, dim: root_dim }, UnitValue { value: residual, dim: residual_dim }, used))
}

pub(super) fn fixed64_sqrt(value: Fixed64) -> Option<Fixed64> {
    if value.raw_i64() < 0 {
        return None;
    }
    let scaled = (value.raw_i64() as i128) << Fixed64::FRAC_BITS;
    let floor_root = int_sqrt(scaled);
    // An integer radicand cannot equal (floor_root + 1/2)^2.
    let root = if scaled - floor_root * floor_root > floor_root {
        floor_root + 1
    } else {
        floor_root
    };
    let capped = if root > i64::MAX as i128 {
        i64::MAX
    } else {
        root as i64
    };
    Some(Fixed64::from_raw_i64(capped))
}

pub(super) fn int_sqrt(value: i128) -> i128 {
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

pub(super) fn unit_powi(base: UnitValue, exp: i64) -> Result<UnitValue, EvalError> {
    if exp == 0 {
        return Ok(UnitValue {
            value: Fixed64::from_i64(1),
            dim: UnitDim::NONE,
        });
    }
    if exp == i64::MIN {
        return Err(ArithmeticFaultKind::Overflow.into());
    }
    let mut result = base;
    let abs_exp = exp.unsigned_abs();
    for _ in 1..abs_exp {
        result = UnitValue {
            value: result.value.checked_mul(base.value)?,
            dim: result.dim.add(base.dim),
        };
    }
    if exp < 0 {
        let one = UnitValue {
            value: Fixed64::from_i64(1),
            dim: UnitDim::NONE,
        };
        return one.div(result).map_err(unit_error);
    }
    Ok(result)
}


// T24 delegates all exact arithmetic to the shared metered numeric owner.
// Data-domain failures belong to the statically issued result owner; actual
// work/resource failures retain their existing engine diagnostic.
enum T24Failure {
    Cause(String),
    Engine(EvalError),
}

impl From<WorkCostFailure> for T24Failure {
    fn from(error: WorkCostFailure) -> Self { Self::Engine(error.into()) }
}

impl From<ddonirang_core::exact_statistics::StatisticsError<WorkCostFailure>> for T24Failure {
    fn from(error: ddonirang_core::exact_statistics::StatisticsError<WorkCostFailure>) -> Self {
        use ddonirang_core::exact_statistics::StatisticsError as Error;
        match error {
            Error::Resource(error) => Self::Engine(error.into()),
            Error::TooFewSamples => Self::Cause("E_T24_TOO_FEW_SAMPLES: 표본이 두 개 이상 있어야 합니다".into()),
            Error::PairLengthMismatch => Self::Cause("E_T24_PAIR_LENGTH_MISMATCH: 왼자료와 오른자료의 짝 개수가 다릅니다".into()),
            Error::UndefinedCorrelation => Self::Cause("E_T24_CORRELATION_UNDEFINED: 상관계수가 정의되지 않음: 한쪽 또는 양쪽 자료의 분산이 0입니다".into()),
            _ => Self::Cause("E_T24_NUMERIC_DOMAIN: 통계 계산의 정확한 값이 정의되지 않았습니다".into()),
        }
    }
}

impl EvalContext<'_> {
    fn t24_column(&self, value: &Value, expected: UnitDim) -> Result<Vec<BigRational>, T24Failure> {
        let Value::List(items) = value else {
            return Err(T24Failure::Cause("E_T24_DATA_TYPE: 통계 자료는 차림이어야 합니다".into()));
        };
        let mut values = Vec::new();
        values.try_reserve_exact(items.len()).map_err(|_| T24Failure::Engine(EvalError::ExactNumeric {
            code: "E_EXACT_NUMBER_RESOURCE_LIMIT", message: "통계 자료를 담을 공간이 부족합니다".into(),
        }))?;
        for item in items {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            let (ratio, dim) = match item {
                Value::Integer(value) => (value.ratio().clone(), UnitDim::NONE),
                Value::Fixed64(value) if value.frac_part() == 0 => (BigRational::from_integer(BigInt::from(value.int_part())), UnitDim::NONE),
                Value::Rational(value) => (value.ratio().clone(), UnitDim::NONE),
                Value::ExactUnit(value) => (value.magnitude().clone(), value.dim()),
                Value::ExactNumber(value) => (value.number().to_rational().map_err(|_| T24Failure::Cause(
                    "E_T24_NOT_RATIONAL: 현재 통계에는 정확한 유리수 자료가 필요합니다".into()))?, value.dim()),
                _ => return Err(T24Failure::Cause("E_T24_NOT_RATIONAL: 현재 통계에는 정확한 유리수 자료가 필요합니다".into())),
            };
            if dim != expected {
                return Err(T24Failure::Cause(format!("E_T24_COLUMN_DIMENSION: 통계 자료 한 열의 단위 차원이 다릅니다: {}와 {}", expected.format(), dim.format())));
            }
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[ratio.numer(), ratio.denom()], &[])?;
            values.push(ratio);
        }
        Ok(values)
    }

    fn t24_variance_value(&self, value: BigRational, dimension: UnitDim) -> Result<Value, T24Failure> {
        let square_dim = dimension.checked_combine(dimension, false).ok_or_else(|| T24Failure::Cause(
            "E_T24_DIMENSION_OVERFLOW: 분산의 단위 차원 지수 범위를 넘었습니다".into()))?;
        self.exact_collection_result(value, square_dim).map_err(T24Failure::Engine)
    }

    fn t24_root_value(&self, number: ddonirang_core::exact_statistics::ExactNumber,
        dim: UnitDim, approximate: bool) -> Result<Value, T24Failure> {
        use ddonirang_core::{binary64::Binary64Value, exact_number::RuntimeExactNumber};
        if approximate {
            let value = if let Ok(ratio) = number.to_rational() {
                self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[ratio.numer(), ratio.denom()], &[])?;
                Binary64Value::from_exact(&ratio, dim)
            } else if let Some((negative, square)) = number.radical_parts() {
                self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[square.numer(), square.denom()], &[])?;
                Binary64Value::from_exact_root(square, negative, dim)
            } else {
                return Err(T24Failure::Cause("E_T24_NUMERIC_DOMAIN: 근삿값을 결정할 정확한 단일근호가 필요합니다".into()));
            };
            return value.map(Value::Binary64).map_err(|error| T24Failure::Engine(EvalError::Binary64Conversion(error)));
        }
        RuntimeExactNumber::from_quantity(number, dim, 64 * 1024 * 1024)
            .map(|value| Value::ExactNumber(std::sync::Arc::new(value)))
            .map_err(|_| T24Failure::Engine(EvalError::ExactNumeric {
                code: "E_EXACT_NUMBER_RESOURCE_LIMIT", message: "정확수 표현에 필요한 자원 한도를 넘었습니다".into(),
            }))
    }

    fn t24_calculate(&self, name: &str, args: &[Value], plan: &crate::numeric_constraint_plan::T24CallPlan)
        -> Result<Value,T24Failure> {
        use ddonirang_core::exact_statistics::{sample_variance, paired_moments, exact_correlation, exact_standard_deviation};
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        if args.len() != plan.dimensions.len() {
            return Err(T24Failure::Engine(EvalError::ExactNumeric { code: "E_CALL_ARGUMENT_COUNT", message: "통계 호출의 필수 자료 받는자리 수가 다릅니다".into() }));
        }
        let charge = |before: &[&BigInt], after: &[&BigInt]| self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after);
        let dim = plan.dimensions[0];
        let left = self.t24_column(&args[0], dim)?;
        let approximate = matches!(name, builtin::표준편차셈수 | builtin::상관계수셈수 | builtin::짝자료통계셈수);
        if args.len() == 1 {
            let variance = sample_variance(&left, charge)?;
            if name == builtin::표본분산 { return self.t24_variance_value(variance, dim); }
            return self.t24_root_value(exact_standard_deviation(&variance, charge)?, dim, approximate);
        }
        let right_dim = plan.dimensions[1];
        let right = self.t24_column(&args[1], right_dim)?;
        let moments = paired_moments(&left, &right, charge)?;
        let correlation = self.t24_root_value(exact_correlation(&moments, charge)?, UnitDim::NONE, approximate)?;
        if matches!(name, builtin::상관계수 | builtin::상관계수셈수) { return Ok(correlation); }

        let left_deviation = self.t24_root_value(exact_standard_deviation(&moments.left_variance, charge)?, dim, approximate)?;
        let right_deviation = self.t24_root_value(exact_standard_deviation(&moments.right_variance, charge)?, right_dim, approximate)?;
        let left_variance = self.t24_variance_value(moments.left_variance, dim)?;
        let right_variance = self.t24_variance_value(moments.right_variance, right_dim)?;
        let entries = [
            ("왼표본분산", left_variance),
            ("오른표본분산", right_variance),
            ("왼표준편차", left_deviation),
            ("오른표준편차", right_deviation),
            ("상관계수", correlation),
        ];
        let field_contract = plan.pair_fields.as_ref().ok_or_else(|| T24Failure::Engine(EvalError::ExactNumeric {
            code: "E_T24_SOURCE_TYPE_REQUIRED", message: "짝자료통계의 결과 필드 씨가 공급되지 않았습니다".into(),
        }))?;
        let mut fields = BTreeMap::new();
        let mut field_types = BTreeMap::new();
        for (name, value) in entries {
            let Some(ddonirang_lang::ast::TypeRef::Named(kind)) = field_contract.get(name) else {
                return Err(T24Failure::Engine(EvalError::ExactNumeric {
                    code: "E_T24_SOURCE_TYPE_REQUIRED", message: format!("짝자료통계 결과 필드 '{name}'의 씨가 없습니다"),
                }));
            };
            fields.insert(name.into(), value);
            field_types.insert(name.into(), ddonirang_core::platform::RecordFieldType::Named { name: kind.clone() });
        }
        Ok(Value::Record { field_types, fields })
    }

    pub(super) fn eval_t24_statistics(&self, name: &str, args: &[Value], plan: Option<&crate::numeric_constraint_plan::T24CallPlan>) -> Result<Value, EvalError> {
        let plan = plan.ok_or_else(|| EvalError::ExactNumeric { code: "E_T24_SOURCE_TYPE_REQUIRED", message: "통계 호출의 원문 자료 씨와 단위 결속이 필요합니다".into() })?;
        let owner = ddonirang_lang::sum_owner::resolve_applied_sum_owner(&plan.result, ddonirang_lang::Span { start: 0, end: 0 }).map_err(EvalError::from)?;
        let (branch, pin, value) = match self.t24_calculate(name, args, plan) {
            Ok(value) => ("잘됨", "값", value),
            Err(T24Failure::Cause(cause)) => ("안됨", ddonirang_lang::sum_owner::RESULT_FAILURE_PIN, Value::String(cause)),
            Err(T24Failure::Engine(error)) => return Err(error),
        };
        Ok(Value::SumBranch { owner: owner.key, branch: branch.into(), payload: BTreeMap::from([(pin.into(), value)]).into() })
    }
}
