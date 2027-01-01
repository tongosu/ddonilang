//! Standard-call dispatch; arm bodies, early exits and charges moved unchanged.
use super::*;
use super::evaluation_context::NumberKeyIndex;
use ddonirang_lang::stdlib::builtin_registry as builtin;
use ddonirang_lang::stdlib::vc17;

/// The key-state words answer only for keys that have a runtime bit. Any other
/// name used to read as "not pressed", even while that key was down. Older
/// source keeps that answer so its recorded runs replay unchanged.
pub(super) fn pollable_key(name: &Value, epoch: ddonirang_lang::SourceEpoch) -> Result<String, EvalError> {
    let key = value_to_string(name);
    if epoch == ddonirang_lang::SourceEpoch::V25 && key != "Space" && ddonirang_core::key_bit_from_name(&key).is_none() {
        return Err(format!(
            "E_INPUT_KEY_UNSUPPORTED: 눌렸나와 막눌렸나가 읽지 못하는 키 이름입니다: \"{key}\". \
             ArrowUp, ArrowDown, ArrowLeft, ArrowRight와 w, a, s, d, Space를 읽습니다. \
             다른 키는 `() 입력키`로 마지막에 누른 키의 이름을 읽어 주세요"
        ).into());
    }
    Ok(key)
}

// Space is already bit four in the input tape and runtime mask.
const SPACE_BIT: u64 = 1 << 4;

fn space_state(key: &str, epoch: ddonirang_lang::SourceEpoch, mask: u64) -> Option<Value> {
    (epoch == ddonirang_lang::SourceEpoch::V25 && key == "Space")
        .then(|| Value::Bool(mask & SPACE_BIT != 0))
}

/// RD-071: only numbers, with or without a unit, have an order of their own.
fn is_ordered_number(value: &Value) -> bool {
    value_rank(value) == value_rank(&Value::Fixed64(Fixed64::ZERO))
}

pub(super) fn sort_metered<T>(
    items: &mut [T],
    mut compare: impl FnMut(&T, &T) -> Result<std::cmp::Ordering, EvalError>,
    mut charge: impl FnMut(&T, &T) -> Result<(), EvalError>,
) -> Result<(), EvalError> {
    // Fix the stable merge order so the comparison count does not depend on
    // the standard library's choice of sorting algorithm for this target.
    let mut order: Vec<_> = (0..items.len()).collect();
    let mut merged = vec![0; items.len()];
    let mut width = 1;
    while width < items.len() {
        let run = width.saturating_mul(2);
        for start in (0..items.len()).step_by(run) {
            let middle = start.saturating_add(width).min(items.len());
            let end = start.saturating_add(run).min(items.len());
            let (mut left, mut right) = (start, middle);
            for destination in &mut merged[start..end] {
                let take_left = if left == middle {
                    false
                } else if right == end {
                    true
                } else {
                    let (a, b) = (&items[order[left]], &items[order[right]]);
                    charge(a, b)?;
                    !compare(a, b)?.is_gt()
                };
                if take_left {
                    *destination = order[left];
                    left += 1;
                } else {
                    *destination = order[right];
                    right += 1;
                }
            }
        }
        std::mem::swap(&mut order, &mut merged);
        width = run;
    }
    // Invert the permutation. Resolve each cycle without cloning its values.
    for (destination, original) in order.into_iter().enumerate() {
        merged[original] = destination;
    }
    for index in 0..items.len() {
        while merged[index] != index {
            let destination = merged[index];
            items.swap(index, destination);
            merged.swap(index, destination);
        }
    }
    Ok(())
}

fn list_position_error(error: RuntimeError, list: &Value, position: &Value, operation: &'static str) -> EvalError {
    let (RuntimeError::IndexOutOfRange, Value::List(items)) = (&error, list) else {
        return runtime_error(error);
    };
    let position = match position {
        Value::Fixed64(value) => value.int_part(),
        Value::Unit(value) if value.is_dimensionless() => value.value.int_part(),
        _ => return runtime_error(error),
    };
    EvalError::CharimIndexOutOfRange {
        original_span: None,
        bounds: Some(CharimIndexBounds { operation, position, length: items.len() }),
    }
}

fn validate_vc17_collection_elements<'a>(mut values: impl Iterator<Item = &'a Value>) -> Result<(), EvalError> {
    let Some(first) = values.next() else { return Ok(()); };
    let expected = collection_element_type_key(first);
    for value in values {
        let actual = collection_element_type_key(value);
        if expected != actual {
            return Err(type_mismatch_error("차림 원소", &collection_element_type_label(first), &collection_element_type_label(value)));
        }
    }
    Ok(())
}

pub(super) enum OrdinaryBodyOwner {
    Definition(String),
    Overload { surface: String, definition: NodeId },
}

pub(super) struct FunctionMapExecution {
    pub(super) call: NodeId,
    pub(super) input: Option<StorageProducer>,
}

pub(super) enum PreparedRuntimeCall {
    Ready(Value),
    ReadyStorage(Value, StorageProducer),
    Authored {
        seed: SeedDef,
        arguments: Vec<Value>,
        argument_producers: Vec<Option<StorageProducer>>,
        result_rule: Option<BuiltinWorkCostRule>,
        ordinary_body_owner: Option<OrdinaryBodyOwner>,
    },
}

impl PreparedRuntimeCall {
    pub(super) fn with_argument_producers(mut self, producers: Vec<Option<StorageProducer>>) -> Self {
        if let Self::Authored { arguments, argument_producers, .. } = &mut self {
            if arguments.len() == producers.len() { *argument_producers = producers; }
        }
        self
    }
}

fn exact_builtin_operand(value: &Value, kind: Option<crate::numeric_constraint_plan::NumericKind>) -> bool {
    match value {
        Value::Integer(_) => true,
        // Opened by `open_exact_answers`: every number of the call is exact.
        Value::Rational(_) => kind == Some(crate::numeric_constraint_plan::NumericKind::Integer),
        Value::Fixed64(n) => kind == Some(crate::numeric_constraint_plan::NumericKind::Integer) && n.frac_part() == 0,
        _ => false,
    }
}

/// The numbers of a call: each argument, or each element of a 차림.
fn number_leaves(args: &mut [Value]) -> impl Iterator<Item = &mut Value> {
    args.iter_mut().flat_map(|arg| match arg {
        Value::List(items) => items.iter_mut(),
        other => std::slice::from_mut(other).iter_mut(),
    })
}

/// A 바른수 or 나눔수 for a word that only computes with the small carrier.
fn narrow_exact(value: &mut Value) -> Result<(), EvalError> {
    let ratio = match &*value {
        Value::Integer(number) => number.ratio(),
        Value::Rational(number) => number.ratio(),
        _ => return Ok(()),
    };
    let fixed = super::numeric_values::ratio_to_fixed64(ratio).ok_or(ArithmeticFaultKind::Overflow)?;
    *value = Value::Fixed64(fixed);
    Ok(())
}

impl<'a> EvalContext<'a> {
    /// A 정확수 that is an ordinary fraction, as a 바른수 or 나눔수.
    fn ordered_extremum(&self, name: &str, left: &Value, right: &Value) -> Result<Value, EvalError> {
        // A pair of strings reaches the unit fallback without an error from
        // ordered_number_selection. Give the same advice for a single list item.
        if matches!(left, Value::String(_)) || matches!(right, Value::String(_)) {
            return Err(EvalError::Message(format!("{name}에는 글 대신 수를 넣으세요.")));
        }
        let selected = self.ordered_number_selection(name, &[left.clone(), right.clone()])?;
        if let Some(value) = selected {
            return Ok(value);
        }
        let left = unit_value_from_value(left)?;
        let right = unit_value_from_value(right)?;
        if left.dim != right.dim {
            return Err(unit_error(UnitError::DimensionMismatch { left: left.dim, right: right.dim }));
        }
        let take_left = if name == builtin::MIN { left.value <= right.value } else { left.value >= right.value };
        Ok(unit_value_to_value(if take_left { left } else { right }))
    }

    fn settle_exact(&self, value: &mut Value) -> Result<bool, EvalError> {
        let ratio = match &*value {
            Value::ExactNumber(number) if number.dim().is_dimensionless() => match number.number().to_rational() {
                Ok(ratio) => ratio,
                Err(_) => return Ok(false),
            },
            _ => return Ok(false),
        };
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[], &[ratio.numer(), ratio.denom()])?;
        *value = if ratio.is_integer() { super::numeric_values::make_integer_value(&ratio.to_integer()) }
            else { make_rational_pack_from_big_rational(&ratio) };
        Ok(true)
    }

    /// `숫자로`, `지니`, `물리1d.탄성충돌1d` and others answer with an exact
    /// number, and the answer may be written straight into the next word. Each
    /// word here takes it. The kind tells the word which arithmetic to use.
    fn open_exact_answers(
        &self, func: &str, args: &mut [Value], kind: Option<crate::numeric_constraint_plan::NumericKind>,
    ) -> Result<Option<crate::numeric_constraint_plan::NumericKind>, EvalError> {
        use crate::numeric_constraint_plan::NumericKind;
        let is_new = |value: &Value| matches!(value, Value::Integer(_) | Value::Rational(_) | Value::ExactNumber(_));
        let is_exact = |value: &Value| matches!(value, Value::Integer(_) | Value::Rational(_))
            || matches!(value, Value::Fixed64(number) if number.frac_part() == 0);
        match func {
            builtin::분위수 | builtin::백분위수 | builtin::보간_선형 | builtin::보간_계단
            | builtin::수 | builtin::셈수 | builtin::바른수 => {
                for leaf in number_leaves(args) { self.settle_exact(leaf)?; }
                Ok(kind)
            }
            builtin::합계 | builtin::평균 => {
                // A 차림 of only 정확수 keeps its own exact sum.
                if number_leaves(args).all(|leaf| matches!(leaf, Value::ExactNumber(_))) { return Ok(kind); }
                let mut opened = false;
                for leaf in number_leaves(args) { opened |= self.settle_exact(leaf)?; }
                let exact = opened && number_leaves(args).all(|leaf| is_exact(&*leaf));
                Ok(if exact { Some(NumericKind::Rational) } else { kind })
            }
            builtin::지니 | builtin::지니계수 | builtin::필터_이동평균 | builtin::필터_지수평활
            | builtin::물리1D_위치갱신 | builtin::물리1D_속도갱신 | builtin::물리1D_탄성충돌1D
            | builtin::미분_중앙차분 | builtin::수치해_이분법 => {
                // The formula and its variable come first.
                let first = if matches!(func, builtin::미분_중앙차분 | builtin::수치해_이분법) { 2 } else { 0 };
                let Some(numbers) = args.get_mut(first..) else { return Ok(kind); };
                if !number_leaves(numbers).any(|leaf| is_new(&*leaf)) { return Ok(kind); }
                for leaf in number_leaves(numbers) { self.settle_exact(leaf)?; }
                // 이분법 halves an interval and never had an exact answer.
                if func != builtin::수치해_이분법 && number_leaves(numbers).all(|leaf| is_exact(&*leaf)) {
                    return Ok(Some(NumericKind::Integer));
                }
                // Beside an older approximate number the answer is approximate too.
                for leaf in number_leaves(numbers) { narrow_exact(leaf)?; }
                Ok(None)
            }
            _ => Ok(kind),
        }
    }

    /// `처음 + 바뀜 * 동안`, without rounding.
    fn exact_motion_step(&self, args: &[Value]) -> Result<Value, EvalError> {
        let change = self.eval_exact_numeric_infix("*", &args[1], &args[2])?;
        self.eval_exact_numeric_infix("+", &args[0], &change)
    }

    fn exact_central_difference(
        &self, prepared: &super::numeric_analysis::NumericFormulaPrepared, point: &Value, step: &Value,
    ) -> Result<Value, EvalError> {
        let two = super::numeric_values::make_integer_value(&BigInt::from(2));
        let three = super::numeric_values::make_integer_value(&BigInt::from(3));
        let sample = |at: Value| {
            let inputs = BTreeMap::from([(prepared.var_name.clone(), at)]);
            self.eval_exact_number_formula(&prepared.parsed.expr, &inputs)
        };
        let slope = |width: &Value| {
            let upper = sample(self.eval_exact_numeric_infix("+", point, width)?)?;
            let lower = sample(self.eval_exact_numeric_infix("-", point, width)?)?;
            let difference = self.eval_exact_numeric_infix("-", &upper, &lower)?;
            let denominator = self.eval_exact_numeric_infix("*", width, &two)?;
            self.eval_exact_numeric_infix("/", &difference, &denominator)
        };
        let fine = slope(step)?;
        let coarse = slope(&self.eval_exact_numeric_infix("*", step, &two)?)?;
        let delta = self.eval_exact_numeric_infix("-", &fine, &coarse)?;
        let correction = self.eval_exact_numeric_infix("/", &delta, &three)?;
        let refined = self.eval_exact_numeric_infix("+", &fine, &correction)?;
        let error = self.exact_absolute(&correction)?
            .ok_or_else(|| EvalError::from("미분.중앙차분의 오차를 계산할 수 없습니다".to_owned()))?;
        Ok(Value::List(vec![refined, error, Value::String("중앙차분".to_owned())]))
    }

    fn exact_gini(&self, items: &[Value]) -> Result<Value, EvalError> {
        if items.is_empty() {
            return Ok(Value::None);
        }
        let zero = super::numeric_values::make_integer_value(&BigInt::from(0));
        for item in items {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            if matches!(self.eval_exact_numeric_infix("<", item, &zero)?, Value::Bool(true)) {
                return Err("지니 입력은 음수가 될 수 없습니다".to_string().into());
            }
        }
        let total = self.exact_collection_sum(items)?;
        if matches!(self.eval_exact_numeric_infix("==", &total, &zero)?, Value::Bool(true)) {
            return Ok(zero);
        }
        let mut pairs = zero;
        for (i, left) in items.iter().enumerate() {
            for right in &items[i + 1..] {
                self.work_cost.borrow_mut().charge_element_visits(2)?;
                let diff = self.eval_exact_numeric_infix("-", left, right)?;
                let magnitude = self.exact_absolute(&diff)?
                    .ok_or_else(|| EvalError::from("지니 입력은 정확한 수여야 합니다".to_owned()))?;
                pairs = self.eval_exact_numeric_infix("+", &pairs, &magnitude)?;
            }
        }
        let count = super::numeric_values::make_integer_value(&BigInt::from(items.len()));
        let denominator = self.eval_exact_numeric_infix("*", &count, &total)?;
        self.eval_exact_numeric_infix("/", &pairs, &denominator)
    }

    fn exact_elastic_collision(&self, args: &[Value]) -> Result<Value, EvalError> {
        let [m1, v1, m2, v2] = args else {
            return Err("물리1d.탄성충돌1d는 인자 4개를 받습니다".to_owned().into());
        };
        let sum = self.eval_exact_numeric_infix("+", m1, m2)?;
        let zero = super::numeric_values::make_integer_value(&BigInt::from(0));
        if matches!(self.eval_exact_numeric_infix("==", &sum, &zero)?, Value::Bool(true)) {
            return Err("물리1d.탄성충돌1d 질량 합은 0이 될 수 없습니다".to_owned().into());
        }
        let two = super::numeric_values::make_integer_value(&BigInt::from(2));
        let velocity = |mass: &Value, speed: &Value, other_mass: &Value, other_speed: &Value| {
            let difference = self.eval_exact_numeric_infix("-", mass, other_mass)?;
            let first = self.eval_exact_numeric_infix("*", &difference, speed)?;
            let twice = self.eval_exact_numeric_infix("*", &two, other_mass)?;
            let second = self.eval_exact_numeric_infix("*", &twice, other_speed)?;
            let numerator = self.eval_exact_numeric_infix("+", &first, &second)?;
            self.eval_exact_numeric_infix("/", &numerator, &sum)
        };
        Ok(Value::List(vec![velocity(m1, v1, m2, v2)?, velocity(m2, v2, m1, v1)?]))
    }

    /// The whole number at one side of an exact value.
    fn whole_part(&self, value: &ddonirang_core::exact_number::RuntimeExactNumber, side: fn(&BigRational) -> BigRational) -> Result<Value, EvalError> {
        use ddonirang_core::exact_statistics::StatisticsError;
        let ratio = match value.number().to_rational() {
            Ok(ratio) => ratio,
            Err(_) => value.number().grid_representative(side, |before, after|
                self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after)).map_err(|error| match error {
                    StatisticsError::Resource(error) => error.into(),
                    _ => EvalError::ExactNumeric { code: "E_EXACT_ROUND_UNDECIDABLE",
                        message: "현재 계산으로는 이 정확식의 정수 자리를 판정할 수 없습니다".into() },
                })?,
        };
        Ok(super::numeric_values::make_integer_value(&side(&ratio).to_integer()))
    }

    /// A quantity keeps only its base-unit magnitude, so `14.6@cm` would land on
    /// the metre grid and become 0. No target unit can be written yet; refuse
    /// and name the way that already works.
    fn require_unitless_rounding(&self, name: &str, args: &[Value]) -> Result<(), EvalError> {
        if self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Ok(()); }
        let dim = match args.first() {
            Some(Value::ExactUnit(value)) => value.dim(),
            Some(Value::Binary64(value)) => value.dim(),
            Some(Value::ExactNumber(value)) => value.dim(),
            Some(Value::Unit(value)) => value.dim,
            _ => return Ok(()),
        };
        if dim.is_dimensionless() { return Ok(()); }
        let base = dim.format();
        let unit = ddonirang_core::units::unit_for_display(
            match base.as_str() { "m" => "cm", "kg" => "g", other => other });
        Err(format!("E_ROUND_UNIT: 단위가 붙은 수는 어느 단위의 정수로 맞출지 알 수 없어 `{name}`{particle} 할 수 없습니다. 맞출 단위로 나눈 뒤에 하고 다시 곱해 주세요. 예: `((값 / 1@{unit}) {name} * 1@{unit})`",
            particle = ddonirang_lang::name_particle(&name, "을")).into())
    }

    /// Answer a formula that takes a 정확수. Written arithmetic stays exact and
    /// answers 정확수. Another function reads the 정확수 as the nearest 수. It
    /// still refuses 나눔수, as it does without a 정확수.
    fn eval_formula_with_exact_number(&self, parsed: &super::formula_values::ParsedFormula, inputs: &BTreeMap<String, Value>) -> Result<Value, EvalError> {
        use super::formula_values::{expression_arithmetic, FormulaArithmetic};
        if expression_arithmetic(&parsed.expr) != FormulaArithmetic::Other {
            return self.eval_exact_number_formula(&parsed.expr, inputs).map_err(|error| match error {
                EvalError::ExactNumeric { code, message } if code.ends_with("_UNDECIDABLE") => EvalError::ExactNumeric { code,
                    message: format!("{message}. 근삿값으로 셈하려면 수식에 넣는 정확수를 `(값 셈수로)`로 바꿔 주세요").into() },
                error => error,
            });
        }
        if let Some(result) = super::formula_values::publish_formula_root(parsed, inputs)? {
            return Ok(result);
        }
        let mut inputs = inputs.clone();
        for value in inputs.values_mut() {
            if !matches!(value, Value::ExactNumber(_) | Value::Integer(_) | Value::Rational(_)) { continue; }
            let Value::Binary64(nearest) = self.convert_number(value, true)? else { continue; };
            let raw = ddonirang_numeric::round_scaled_ratio_to_i64(&nearest.exact_ratio(), Fixed64::ONE_RAW as u64)
                .ok_or(ddonirang_core::ArithmeticFaultKind::Overflow)?;
            let number = Fixed64::from_raw_i64(raw);
            *value = if nearest.dim().is_dimensionless() { Value::Fixed64(number) }
                else { Value::Unit(UnitValue { value: number, dim: nearest.dim() }) };
        }
        super::formula_values::publish_formula_result(parsed, &inputs)
    }

    fn eval_exact_number_formula(&self, expr: &super::formula_values::FormulaExpr, inputs: &BTreeMap<String, Value>) -> Result<Value, EvalError> {
        use super::formula_values::{exact_formula_power, exact_function, exact_rounding, FormulaExpr, FormulaOp};
        let zero = || super::numeric_values::make_integer_value(&BigInt::from(0));
        let ratio = |value: &Value| match value {
            Value::ExactNumber(value) if value.dim().is_dimensionless() => value.number().to_rational().ok(),
            _ => None,
        };
        let binary = |op: &FormulaOp, left: &FormulaExpr, right: &FormulaExpr| {
            let left = self.eval_exact_number_formula(left, inputs)?;
            let right = self.eval_exact_number_formula(right, inputs)?;
            let sign = match op {
                FormulaOp::Add => "+", FormulaOp::Sub => "-", FormulaOp::Mul => "*", FormulaOp::Div => "/", FormulaOp::Mod => "%",
                FormulaOp::Pow => {
                    let exponent = ratio(&right).ok_or_else(|| EvalError::ExactNumeric { code: "E_EXACT_OPERATION_UNDECIDABLE",
                        message: "현재 계산으로는 이 정확식의 거듭제곱을 결정할 수 없습니다".into() })?;
                    if let Some(base) = ratio(&left) {
                        let power = make_rational_pack_from_big_rational(&exact_formula_power(&base, &exponent)?);
                        return self.eval_exact_numeric_infix("+", &power, &zero());
                    }
                    // The base is not zero here. A small base checks the size of the exponent.
                    exact_formula_power(&BigRational::from_integer(BigInt::from(2)), &exponent)?;
                    let exponent = num_traits::ToPrimitive::to_i64(&exponent.to_integer()).expect("checked exponent");
                    return self.eval_exact_number_power(&left, exponent);
                }
            };
            self.eval_exact_numeric_infix(sign, &left, &right)
        };
        match expr {
            FormulaExpr::ExactNumber { value, .. } =>
                self.eval_exact_numeric_infix("+", &make_rational_pack_from_big_rational(value), &zero()),
            FormulaExpr::Var(name) => {
                let value = inputs.get(name).ok_or_else(|| EvalError::from(format!("풀기: 키 '{name}'{particle} 없습니다",
                    particle = ddonirang_lang::name_particle(&name, "가"))))?;
                match value {
                    Value::ExactNumber(_) => Ok(value.clone()),
                    value => self.eval_exact_numeric_infix("*", value, &super::numeric_values::make_integer_value(&BigInt::from(1))),
                }
            }
            FormulaExpr::Unary { op: FormulaOp::Add, expr } => self.eval_exact_number_formula(expr, inputs),
            FormulaExpr::Unary { op: FormulaOp::Sub, expr } => {
                let value = self.eval_exact_number_formula(expr, inputs)?;
                self.eval_exact_numeric_infix("*", &value, &super::numeric_values::make_integer_value(&BigInt::from(-1)))
            }
            FormulaExpr::Binary { op, left, right } => binary(op, left, right),
            FormulaExpr::Func { name, args } => match (exact_function(name), exact_rounding(name), args.as_slice()) {
                (Some(op), _, [left, right]) => binary(op, left, right),
                (_, Some(side), [value]) => {
                    let value = self.eval_exact_number_formula(value, inputs)?;
                    let Value::ExactNumber(number) = &value else { return Err("정확 수식의 결과가 정확수가 아닙니다".to_string().into()); };
                    self.require_unitless_rounding(match name.as_str() { "floor" => "바닥", "ceil" => "천장", _ => "반올림" }, std::slice::from_ref(&value))?;
                    self.eval_exact_numeric_infix("+", &self.whole_part(number, side)?, &zero())
                }
                (_, _, [value]) if name == "abs" => {
                    let value = self.eval_exact_number_formula(value, inputs)?;
                    self.exact_absolute(&value)?.ok_or_else(|| "정확 수식의 결과가 정확수가 아닙니다".to_string().into())
                }
                _ => Err("정확 수식에서 지원하지 않는 함수입니다".to_string().into()),
            },
            _ => Err("정확 수식에서 지원하지 않는 연산입니다".to_string().into()),
        }
    }

    fn round_public_value(&self, args: &[Value]) -> Result<Value, EvalError> {
        use ddonirang_core::saved_rational::ExactDisplayIntent;
        let (source, places_arg, mode_arg) = match args {
            [source] => (source, None, None),
            [source, places, mode] => (source,
                (!matches!(places, Value::None)).then_some(places),
                (!matches!(mode, Value::None)).then_some(mode)),
            _ => return Err("E_CALL_ARGUMENT_COUNT: 반올림은 수와 선택 받는자리 소수아래·방식을 받습니다. 이름을 밝혀 주세요".to_owned().into()),
        };
        let ties_even = match mode_arg {
            None => false,
            Some(Value::String(mode)) if mode == "가까운짝수" => true,
            _ => return Err("E_ROUND_MODE: 방식은 #가까운짝수만 지정할 수 있습니다. 기본은 방식을 생략하세요".to_owned().into()),
        };
        let places = match places_arg {
            None => 0,
            Some(value @ (Value::Integer(_) | Value::Fixed64(_) | Value::Rational(_))) => {
                let digits = value_to_i64_strict(value)?;
                u32::try_from(digits).map_err(|_| EvalError::from(
                    "E_ROUND_PLACES: 소수아래는 0 이상이며 계산 가능한 바른수여야 합니다".to_owned()))?
            }
            _ => return Err("E_ROUND_PLACES: 소수아래는 0 이상의 바른수여야 합니다".to_owned().into()),
        };
        if places_arg.is_none() && matches!(source, Value::Integer(_)) {
            return Ok(source.clone());
        }
        let (ratio, dim) = match source {
            Value::Integer(value) => (value.ratio().clone(), UnitDim::NONE),
            Value::Rational(value) => (value.ratio().clone(), UnitDim::NONE),
            Value::ExactUnit(value) => (value.magnitude().clone(), value.dim()),
            Value::Binary64(value) => (value.exact_ratio(), value.dim()),
            Value::ExactNumber(value) => {
                let charge = |before: &[&BigInt], after: &[&BigInt]|
                    self.work_cost.borrow_mut().charge_bigint_rational_primitive(before, after);
                // The grid itself is only priced below, so an irrational value
                // is placed on a grid of ordinary size here.
                let undecidable = || EvalError::ExactNumeric {
                    code:"E_EXACT_ROUND_UNDECIDABLE", message:"현재 계산으로는 이 정확식의 반올림 격자 위치를 판정할 수 없습니다".into(),
                };
                let ratio = match value.number().to_rational() {
                    Ok(ratio) => ratio,
                    Err(_) if places > 1000 => return Err(undecidable()),
                    Err(_) => value.number().grid_representative(
                        |ratio| ddonirang_numeric::round_ratio_to_decimal_grid(ratio, places, ties_even), charge,
                    ).map_err(|error| match error {
                        ddonirang_core::exact_statistics::StatisticsError::Resource(error) => error.into(),
                        _ => undecidable(),
                    })?,
                };
                (ratio, value.dim())
            }
            _ => {
                let quantity = unit_value_from_value(source)?;
                (super::numeric_values::ExactNumeric::from_fixed64(quantity.value).value, quantity.dim)
            },
        };
        // Same conservative decimal materialization policy as the exact
        // literal frontdoor; check before allocating the decimal scale.
        if places_arg.is_some() && places > 0 {
            let bytes = u64::from(places).saturating_add(ratio.numer().bits().div_ceil(8))
                .saturating_add(ratio.denom().bits().div_ceil(8));
            let work = bytes.saturating_mul(bytes);
            if work > ddonirang_numeric::exact_decimal::STANDARD_EXACT_MATERIALIZATION_WORK {
                return Err("E_WORK_COST_LIMIT: 반올림의 소수 격자를 계산할 작업량 한도를 넘었습니다".to_owned().into());
            }
            self.work_cost.borrow_mut().charge_exact_magnitude_visits(work)?;
        }
        match source {
            Value::Fixed64(_) | Value::Unit(_) => {},
            Value::Integer(_) | Value::Rational(_) => self.charge_big_number_parts(&[source])?,
            _ => self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[ratio.numer(), ratio.denom()], &[])?,
        }
        let rounded = ddonirang_numeric::round_ratio_to_decimal_grid(&ratio, places, ties_even);
        if !dim.is_dimensionless() || matches!(source, Value::ExactUnit(_)) {
            if matches!(source, Value::Binary64(_)) {
                return ddonirang_core::binary64::Binary64Value::from_arithmetic(&rounded,dim)
                    .map(Value::Binary64).map_err(EvalError::Binary64Conversion);
            }
            return ddonirang_core::exact_unit::ExactUnitValue::from_canonical_with_intent(
                rounded,dim,if places_arg.is_some(){ExactDisplayIntent::Decimal}else{ExactDisplayIntent::Neutral})
                .map(Value::ExactUnit).map_err(super::numeric_analysis::exact_unit_error);
        }
        if places_arg.is_some() {
            Ok(super::numeric_values::make_rational_with_intent(&rounded,ExactDisplayIntent::Decimal))
        } else {
            Ok(super::numeric_values::make_integer_value(&rounded.to_integer()))
        }
    }

    pub(super) fn eval_call(
        &mut self,
        locals: &ValueBindings,
        func: &str,
        args: Vec<Value>,
        source_span: Option<SourceSpan>,
    ) -> Result<Value, EvalError> {
        self.eval_call_with_context(locals, func, args, source_span, None, None, None)
    }

    /// `차림.값` on a collection that stays where it is. The checks, charges and
    /// refusals are those of the call, in its order; only the copy is gone.
    pub(super) fn read_collection_item(
        &mut self, locals: &ValueBindings, collection: &Value, index: &Value, source_span: Option<SourceSpan>,
    ) -> Result<Value, EvalError> {
        let origin = &self.program.program.origin;
        let authored_site = source_span.as_ref().is_some_and(|site| {
            origin.registered_call_candidates.keys().any(|id| origin.node_spans.get(id)
                .and_then(|span| self.source_span_from_span(span)).is_some_and(|span| &span == site))
        });
        if authored_site {
            return self.eval_call(locals, builtin::차림_값, vec![collection.clone(), index.clone()], source_span);
        }
        let args = [collection, index];
        if args.iter().any(|value| value.contains_source_read_ref()) {
            return Err("E_SOURCE_SNAPSHOT_ESCAPE: 원문 참조는 원문고정본 받는자리에만 쓸 수 있습니다".to_string().into());
        }
        self.work_cost.borrow_mut().charge_dispatch()?;
        let rule = builtin_work_cost_rule(builtin::차림_값)?;
        if rule.is_some() {
            for arg in args {
                if contains_unresolved_bogae_relation_for_builtin(arg, &mut self.work_cost.borrow_mut(), false)? {
                    return Err("E_BOGAE_RELATION_UNRESOLVED: 보개관계 정체 해소 전에 이 내장 함수를 사용할 수 없습니다".to_string().into());
                }
            }
        }
        if rule.is_some_and(|rule| rule.bigint_rational_operand_and_result_bytes) {
            self.charge_big_number_parts(&args)?;
        }
        if let Value::Tensor(tensor) = collection {
            let index = value_to_tensor_index(index)?;
            self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
            return crate::unit_wire::tensor_select(tensor, &[crate::unit_wire::TensorSelector::Index(index as u64)])
                .map_err(Into::into);
        }
        let value = list_nth(collection, index)
            .map_err(|error| list_position_error(error, collection, index, "차림.값"))?;
        self.work_cost.borrow_mut().charge_element_visits(1)?;
        if let Some(rule) = rule {
            for arg in args { self.charge_builtin_value_visits(arg, rule)?; }
            if rule.bigint_rational_operand_and_result_bytes { self.charge_big_number_parts(&[&value])?; }
        }
        Ok(value)
    }

    /// Check the same call on borrowed arguments. The caller may commit a
    /// single cell only after all refusal paths and work charges have finished.
    pub(super) fn checked_local_list_write(
        &mut self, list: &Value, index: &Value, replacement: &Value,
    ) -> Result<usize, EvalError> {
        let args = [list, index, replacement];
        if args.iter().any(|arg| arg.contains_source_read_ref()) {
            return Err("E_SOURCE_SNAPSHOT_ESCAPE: 원문 참조는 원문고정본 받는자리에만 쓸 수 있습니다".to_string().into());
        }
        self.work_cost.borrow_mut().charge_dispatch()?;
        let rule = builtin_work_cost_rule(builtin::차림_바꾼값)?;
        if let Some(rule) = rule {
            for arg in args {
                if contains_unresolved_bogae_relation_for_builtin(arg, &mut self.work_cost.borrow_mut(), false)? {
                    return Err("E_BOGAE_RELATION_UNRESOLVED: 보개관계 정체 해소 전에 이 내장 함수를 사용할 수 없습니다".to_string().into());
                }
            }
            if rule.bigint_rational_operand_and_result_bytes { self.charge_big_number_parts(&args)?; }
        }
        let position = self.checked_list_position(list, index)?;
        if let Some(rule) = rule {
            // The ordinary call has moved both the list and the replacement
            // out of its argument vector before it charges the result.
            self.charge_runtime_call_result(&[Value::List(Vec::new()), index.clone(), Value::None], list, rule)?;
        }
        Ok(position)
    }

    fn checked_list_position(&self, list: &Value, index: &Value) -> Result<usize, EvalError> {
        let position = value_to_index(index)?;
        let Value::List(items) = list else {
            return Err("차림.바꾼값은 차림 인자를 받습니다".to_string().into());
        };
        if position >= items.len() {
            return Err(list_position_error(RuntimeError::IndexOutOfRange, list, index, "차림.바꾼값"));
        }
        self.work_cost.borrow_mut().charge_element_visits(items.len())?;
        Ok(position)
    }

    pub(super) fn eval_call_with_context(
        &mut self, locals:&ValueBindings, func:&str, args:Vec<Value>,
        source_span:Option<SourceSpan>, exact_formula_inputs:Option<super::formula_values::FormulaCallKind>,
        assertion_input_types:Option<&BTreeMap<String, TypeRef>>,
        vc17_definition: Option<ddonirang_lang::stdlib::vc17::Definition>,
    )->Result<Value,EvalError> {
        let call = self.prepare_contextual_call(
            locals, func, args, source_span, exact_formula_inputs,
            assertion_input_types, vc17_definition, None, None, None, None,
        )?;
        self.complete_prepared_call(call)
    }

    pub(super) fn prepare_contextual_call(
        &mut self, locals: &ValueBindings, func: &str, args: Vec<Value>,
        source_span: Option<SourceSpan>, exact_formula_inputs: Option<super::formula_values::FormulaCallKind>,
        assertion_input_types: Option<&BTreeMap<String, TypeRef>>,
        vc17_definition: Option<vc17::Definition>,
        collection_numeric_kind: Option<crate::numeric_constraint_plan::NumericKind>,
        t24_plan: Option<&crate::numeric_constraint_plan::T24CallPlan>,
        function_map: Option<&FunctionMapExecution>,
        source_call: Option<ddonirang_lang::NodeId>,
    ) -> Result<PreparedRuntimeCall, EvalError> {
        if args.iter().any(Value::contains_source_read_ref) {
            return Err("E_SOURCE_SNAPSHOT_ESCAPE: 원문 참조는 원문고정본 받는자리에만 쓸 수 있습니다".to_string().into());
        }
        if exact_formula_inputs.is_some() && func!=builtin::풀기 {
            return Err("정확 수식 문맥은 풀기 호출에만 사용할 수 있습니다".to_string().into());
        }
        use ddonirang_lang::ordinary_callable::{resolve_scalar_math_callable,ScalarMathCallableOwner};
        let builtin_selected = source_call.is_some_and(|id| {
            self.program.numeric_constraint_plan.as_ref()
                .is_some_and(|plan| plan.disjoint_builtin_calls.contains(&id))
        });
        let math_owner=if builtin_selected {
            ddonirang_lang::ordinary_callable::scalar_math_builtin(func).map(ScalarMathCallableOwner::Builtin)
        } else { resolve_scalar_math_callable(&self.program.program,func) };
        if !builtin_selected && !locals.contains_key(func) && matches!(math_owner,Some(ScalarMathCallableOwner::Declared(_))) {
            let (seed, owner) = self.select_ordinary_call_body(
                func, self.resolve_ordinary_callable_overload(func, &args)?,
            ).ok_or_else(|| EvalError::from(
                "E_ORDINARY_CALLABLE_NO_MATCH: 수학 함수와 동명인 원문 정의를 해소할 수 없습니다".to_string(),
            ))?;
            if let Some(call_span)=source_span.as_ref() {
                let origin=&self.program.program.origin;
                for (call_id,admitted) in &origin.registered_call_candidates {
                    if origin.node_spans.get(call_id).and_then(|span|self.source_span_from_span(span))
                        .is_some_and(|span|&span==call_span) && !admitted.contains(&seed.id) {
                        return Err("E_ORDINARY_CALLABLE_NO_MATCH: 등록 표면의 정의와 인자 타입이 일치하지 않습니다".to_string().into());
                    }
                }
            }
            return self.prepare_owned_authored_call(seed, args, Some(owner));
        }
        let func = match math_owner {
            Some(ScalarMathCallableOwner::Builtin(builtin))=>builtin.canonical_name(),
            _=>Self::canonicalize_stdlib_alias(func),
        };
        if matches!(func,builtin::표준시간_공통|builtin::표준시간_고정마디|builtin::표준시간_상대마디) {
            self.work_cost.borrow_mut().charge_dispatch()?;
            builtin_work_cost_rule(func)?;
            use ddonirang_lang::runtime::BogaeTimePolicy;
            if func==builtin::표준시간_공통 && args.is_empty() { return Ok(PreparedRuntimeCall::Ready(Value::TimePolicy(BogaeTimePolicy::Common))); }
            let [Value::Fixed64(number)]=args.as_slice() else {
                return Err("E_BOGAE_TIME_POLICY_INVALID: 고정·상대 마디는 정수 마디 하나를 받습니다".to_string().into());
            };
            let raw=number.raw_i64();
            if raw%(1i64<<32)!=0 {return Err("E_BOGAE_TIME_POLICY_INVALID: 마디는 정수여야 합니다".to_string().into());}
            let madi=raw/(1i64<<32);
            let policy=match func {
                builtin::표준시간_고정마디 if madi>=0=>BogaeTimePolicy::Fixed(madi as u64),
                builtin::표준시간_상대마디=>BogaeTimePolicy::Relative(madi),
                _=>return Err("E_BOGAE_TIME_POLICY_INVALID: 고정 마디는 음수가 될 수 없습니다".to_string().into()),
            };
            return Ok(PreparedRuntimeCall::Ready(Value::TimePolicy(policy)));
        }
        // A3-TIME-P1 provisional optional `시간` pin on existing constructors.
        let time_base_count=match func {builtin::표준보기_결과표=>Some(0),
            builtin::표준보기_장면|builtin::표준보개_으뜸=>Some(1),builtin::표준보개_곁=>Some(2),
            builtin::표준보개_겹=>Some(3),_=>None};
        let mut args=args;
        // F5-GA[OPTIONAL-TIME-POP]: count는 고정 0..3이고 len==count+1일 때만 pop한다.
        // F5-GA[OPTIONAL-TIME-POP]: 같은 소유 Vec를 검사한 뒤 pop 전에는 변경·외부 호출이 없다.
        let time_override=if time_base_count.is_some_and(|count|args.len()==count+1) {
            match args.pop().expect("one optional time argument") {
                Value::TimePolicy(policy)=>Some(policy),
                _=>return Err("E_BOGAE_TIME_POLICY_INVALID: 시간은 보개시간값이어야 합니다".to_string().into()),
            }
        }else{None};
        if self.logical_input.is_some() && matches!(func,
            builtin::눌렸나 | builtin::막눌렸나 | builtin::입력키 | builtin::입력키_질문 | builtin::입력키_감탄) {
            return Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 논리 입력 원문은 물리 키를 읽지 않습니다".to_string().into());
        }
        self.work_cost.borrow_mut().charge_dispatch()?;
        let collection_numeric_kind = if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && !locals.contains_key(func) && !self.program.functions.contains_key(func)
        {
            self.open_exact_answers(func, &mut args, collection_numeric_kind)?
        } else { collection_numeric_kind };
        self.prepare_runtime_call(
            locals, func, args, source_span, exact_formula_inputs,
            assertion_input_types, vc17_definition, time_override, collection_numeric_kind, t24_plan, function_map,
            builtin_selected,
        )
    }

    pub(super) fn prepare_authored_call(
        &mut self, seed: SeedDef, arguments: Vec<Value>,
    ) -> Result<PreparedRuntimeCall, EvalError> {
        self.prepare_owned_authored_call(seed, arguments, None)
    }

    pub(super) fn select_ordinary_call_body(
        &self, surface: &str, overload: Option<SeedDef>,
    ) -> Option<(SeedDef, OrdinaryBodyOwner)> {
        match overload {
            Some(seed) => {
                let owner = OrdinaryBodyOwner::Overload { surface: surface.to_owned(), definition: seed.id };
                Some((seed, owner))
            }
            None => self.program.functions.get(surface).map(|seed| {
                (seed.clone(), OrdinaryBodyOwner::Definition(surface.to_owned()))
            }),
        }
    }

    pub(super) fn prepare_owned_authored_call(
        &mut self, seed: SeedDef, arguments: Vec<Value>, ordinary_body_owner: Option<OrdinaryBodyOwner>,
    ) -> Result<PreparedRuntimeCall, EvalError> {
        self.work_cost.borrow_mut().charge_dispatch()?;
        Ok(PreparedRuntimeCall::Authored { seed, arguments, argument_producers: Vec::new(), result_rule: None, ordinary_body_owner })
    }

    pub(super) fn ordinary_body_for_owner(&self, owner: &OrdinaryBodyOwner) -> Option<&'a SeedDef> {
        match owner {
            OrdinaryBodyOwner::Definition(surface) => self.program.functions.get(surface),
            OrdinaryBodyOwner::Overload { surface, definition } => self.program.ordinary_overloads.get(surface)?
                .iter().find(|candidate| candidate.id == *definition),
        }
    }

    pub(super) fn complete_prepared_call(
        &mut self, call: PreparedRuntimeCall,
    ) -> Result<Value, EvalError> {
        match call {
            PreparedRuntimeCall::Ready(value) => Ok(value),
            PreparedRuntimeCall::ReadyStorage(value, producer) => {
                self.completed_storage_producer = Some((producer.source(), producer));
                Ok(value)
            },
            PreparedRuntimeCall::Authored { seed, arguments, argument_producers, result_rule, .. } => {
                self.work_cost.borrow_mut().enter_call()?;
                // Retain input values only when the builtin rule also charges
                // their visits after a successful return.
                let retained = result_rule.is_some().then(|| arguments.clone());
                let result = self.eval_seed_after_dispatch_with_producers(&seed, arguments, &argument_producers);
                self.work_cost.borrow_mut().exit_call();
                let value = result?;
                if let Some((arguments, rule)) = retained.zip(result_rule) {
                    self.charge_runtime_call_result(&arguments, &value, rule)?;
                }
                Ok(value)
            }
        }
    }

    // Return authored calls before entering their bodies so dispatch scratch does not stay on the stack.
    #[inline(never)]
    fn prepare_runtime_call(
        &mut self,
        locals: &ValueBindings,
        func: &str,
        mut args: Vec<Value>,
        source_span: Option<SourceSpan>,
        exact_formula_inputs: Option<super::formula_values::FormulaCallKind>,
        assertion_input_types: Option<&BTreeMap<String, TypeRef>>,
        vc17_definition: Option<vc17::Definition>,
        time_override: Option<ddonirang_lang::runtime::BogaeTimePolicy>,
        collection_numeric_kind: Option<crate::numeric_constraint_plan::NumericKind>,
        t24_plan: Option<&crate::numeric_constraint_plan::T24CallPlan>,
        function_map: Option<&FunctionMapExecution>,
        builtin_selected: bool,
    ) -> Result<PreparedRuntimeCall, EvalError> {
            let rule = builtin_work_cost_rule(func)?;
            // 아직 정체를 결속하지 않은 작성 관계는 순서 있는 차림으로만 운반한다.
            // 그 외 builtin의 열쇠·집합·검색은 내용/표시를 identity로 사용할 수 없다.
            if rule.is_some() && !matches!(func, builtin::차림 | builtin::목록 | builtin::표준보개_짜임 | builtin::표준보개_겹
                | builtin::표준보개_으뜸 | builtin::표준보개_곁 | builtin::표준장면_면 | builtin::표준장면_카메라 | builtin::표준장면_입체 | builtin::표준장면_그림 | builtin::표준장면_선분 | builtin::표준장면_원 | builtin::표준장면_다각형 | builtin::표준장면_글 | builtin::표준장면_평면 | builtin::표준보기_장면) {
                for arg in &args {
                    if contains_unresolved_bogae_relation_for_builtin(arg, &mut self.work_cost.borrow_mut(), func == builtin::추가)? {
                        return Err("E_BOGAE_RELATION_UNRESOLVED: 보개관계 정체 해소 전에 이 내장 함수를 사용할 수 없습니다".to_string().into());
                    }
                }
            }
            if self.program.program.source_epoch==ddonirang_lang::SourceEpoch::PreV25
                && matches!(func,builtin::시작하기|builtin::넘어가기|builtin::불러오기) {
                return self.eval_compatibility_lifecycle(locals,func,args).map(PreparedRuntimeCall::Ready);
            }
            let ordinary_overload = if rule.is_none() {
                self.resolve_ordinary_callable_overload(func, &args)?
            } else {
                None
            };
            if let Some(call_span) = source_span.as_ref().filter(|_| !builtin_selected) {
                let origin = &self.program.program.origin;
                for (call_id, admitted) in &origin.registered_call_candidates {
                    let matches_call = origin
                        .node_spans
                        .get(call_id)
                        .and_then(|span| self.source_span_from_span(span))
                        .is_some_and(|span| &span == call_span);
                    if matches_call {
                        let selected = ordinary_overload
                            .as_ref()
                            .or_else(|| self.program.functions.get(func));
                        if !selected.is_some_and(|seed| admitted.contains(&seed.id)) {
                            return Err("E_ORDINARY_CALLABLE_NO_MATCH: 등록 표면의 정의와 인자 타입이 일치하지 않습니다"
                                .to_string()
                                .into());
                        }
                    }
                }
            }
            if let Some(rule) = rule {
                if rule.bigint_rational_operand_and_result_bytes {
                    self.charge_big_number_parts(&args.iter().collect::<Vec<_>>())?;
                }
            }
            let value = match func {
                builtin::씨에스브이_읽기 => in_call_arm_frame(|| data_text::data_text_result(
                    ddonirang_lang::sum_owner::CSV_READ_RESULT, self.read_csv(&args))),
                builtin::씨에스브이_쓰기 => in_call_arm_frame(|| data_text::data_text_result("글", self.write_csv(&args))),
                builtin::제이슨_읽기 => in_call_arm_frame(|| {
                    let [_, Value::String(value_type)] = args.as_slice() else {
                        return Err("E_DATA_TEXT_TYPE: 제이슨.읽기에 받을 씨가 필요합니다".to_owned().into());
                    };
                    data_text::data_text_result(value_type, self.read_json(&args))
                }),
                builtin::제이슨_쓰기 => in_call_arm_frame(|| data_text::data_text_result("글", self.write_json(&args))),
                _ => return self.prepare_other_runtime_call(
                    locals, func, args, source_span, exact_formula_inputs, assertion_input_types,
                    vc17_definition, time_override, collection_numeric_kind, t24_plan, function_map,
                    ordinary_overload, rule,
                ),
            }?;
            if let Some(rule) = rule {
                self.charge_runtime_call_result(&args, &value, rule)?;
            }
            Ok(PreparedRuntimeCall::Ready(value))
    }

    #[inline(never)]
    fn prepare_other_runtime_call(
        &mut self, locals: &ValueBindings, func: &str, mut args: Vec<Value>,
        source_span: Option<SourceSpan>,
        exact_formula_inputs: Option<super::formula_values::FormulaCallKind>,
        assertion_input_types: Option<&BTreeMap<String, TypeRef>>,
        vc17_definition: Option<vc17::Definition>,
        time_override: Option<ddonirang_lang::runtime::BogaeTimePolicy>,
        collection_numeric_kind: Option<crate::numeric_constraint_plan::NumericKind>,
        t24_plan: Option<&crate::numeric_constraint_plan::T24CallPlan>,
        function_map: Option<&FunctionMapExecution>,
        ordinary_overload: Option<SeedDef>, rule: Option<BuiltinWorkCostRule>,
    ) -> Result<PreparedRuntimeCall, EvalError> {
            let mut mapped_storage = None;
            // F5-GA[BUILTIN-ARITY]: 감사한 분기는 첫 len!=N 조기 Err 뒤에만 N 미만의 상수 자리를 읽고, 소유 args의 길이를 바꾸거나 다시 가리지 않는다.
            // F5-GA[BUILTIN-ARITY]: 이 근거는 해당 args 첨자 경계에만 적용하며 값 형식·수 연산·동적 첨자의 안전성을 대신하지 않는다.
            let value = match func {
                builtin::표준보기_결과표 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("표준보기.결과표는 인자를 받지 않습니다".to_string().into());
                    }
                    let view=ddonirang_lang::runtime::ViewValue::ResultTable;
                    Ok(Value::View(match time_override {Some(policy)=>ddonirang_lang::runtime::ViewValue::Timed {view:Box::new(view),policy},None=>view}))
                }),
                builtin::표준보개_으뜸 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("표준보개.으뜸은 보기 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::View(view) = &args[0] else {
                        return Err("표준보개.으뜸의 보기는 보기값이어야 합니다".to_string().into());
                    };
                    self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(&args[0]))?;
                    let source_location = source_span.as_ref().map(|span|
                        [span.start_line, span.start_col.unwrap_or(0), span.end_line, span.end_col.unwrap_or(0)]);
                    Ok(Value::BogaeRelation(ddonirang_lang::runtime::BogaeRelationValue::Primary { view: view.clone(), source_location,time_override }))
                }),
                builtin::표준보개_짜임 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("표준보개.짜임은 관계들 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("E_BOGAE_UNSUPPORTED: 관계들은 평평한 보개관계값 차림이어야 합니다".to_string().into());
                    };
                    let mut relations = Vec::new();
                    for item in items {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let Value::BogaeRelation(relation) = item else {
                            return Err("E_BOGAE_UNSUPPORTED: 관계들은 평평한 보개관계값 차림이어야 합니다".to_string().into());
                        };
                        self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::view_clone_visits(relation.view()))?;
                        if let ddonirang_lang::runtime::BogaeRelationValue::Magnifier {target,..}=relation {
                            let (_,visits)=crate::bogae_recipe::project_target_with_visits(target).map_err(EvalError::from)?;
                            self.work_cost.borrow_mut().charge_element_visits(visits)?;
                        }
                        relations.push(relation.clone());
                    }
                    let composition = ddonirang_lang::runtime::BogaeCompositionValue::from_relations(relations)
                        .map_err(|error| EvalError::from(error.to_string()))?;
                    Ok(Value::BogaeComposition(composition))
                }),
                builtin::표준보개_겹 => in_call_arm_frame(|| {
                    use ddonirang_lang::runtime::BogaeRelationValue;
                    if args.len() != 3 { return Err("표준보개.겹은 보기·기준·순서 인자 3개를 받습니다".to_string().into()); }
                    let Value::View(view) = &args[0] else { return Err("겹의 보기는 보기값이어야 합니다".to_string().into()); };
                    self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(&args[0]))?;
                    let Value::BogaeRelation(BogaeRelationValue::Primary {source_location: basis_location,..}) = &args[1] else {
                        return Err("E_BOGAE_OVERLAY_BASIS_INVALID: 겹 기준은 으뜸 관계여야 합니다".to_string().into());
                    };
                    let order = expect_int_strict(&args[2])?;
                    let source_location = source_span.as_ref().map(|span|
                        [span.start_line, span.start_col.unwrap_or(0), span.end_line, span.end_col.unwrap_or(0)]);
                    Ok(Value::BogaeRelation(BogaeRelationValue::Overlay {view:view.clone(), basis_location:*basis_location, order, source_location,time_override}))
                }),
                builtin::표준보개_곁 => in_call_arm_frame(|| {
                    use ddonirang_lang::runtime::{BogaeRelationValue, SidePlacement};
                    if args.len() != 2 { return Err("표준보개.곁은 보기·자리 인자 2개를 받습니다".to_string().into()); }
                    let Value::View(view) = &args[0] else { return Err("곁의 보기는 보기값이어야 합니다".to_string().into()); };
                    self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(&args[0]))?;
                    let Value::String(place) = &args[1] else { return Err("E_BOGAE_UNSUPPORTED: 곁 자리는 왼쪽·오른쪽·위·아래·자동입니다".to_string().into()); };
                    let placement = SidePlacement::from_authored(place).ok_or_else(|| EvalError::from(
                        "E_BOGAE_UNSUPPORTED: 곁 자리는 왼쪽·오른쪽·위·아래·자동입니다".to_string()))?;
                    let source_location = source_span.as_ref().map(|span|
                        [span.start_line, span.start_col.unwrap_or(0), span.end_line, span.end_col.unwrap_or(0)]);
                    Ok(Value::BogaeRelation(BogaeRelationValue::Side {view:view.clone(), placement, source_location,time_override}))
                }),
                builtin::표준보개_돋 => in_call_arm_frame(|| {
                    Err("E_BOGAE_RECIPE_UNSEALED: 돋 보기법은 작성 정의 정체로 해소해야 합니다".to_string().into())
                }),
                builtin::표준장면_그림 => in_call_arm_frame(|| {
                    let [Value::ResourceHandle(handle),horizontal,vertical]=args.as_slice() else {
                        return Err("E_AUTHORED_BOGAE: 그림은 검증된 그림쓸감과 가로·세로 범위 3개를 받습니다".to_string().into());
                    };
                    let assets=self.source_bound_binary_assets.ok_or_else(||EvalError::from(
                        "E_AUTHORED_BOGAE: 현재 실행 원문에 결속된 그림 바이트가 없습니다".to_string()))?;
                    let capture=self.program.sealed_source_capture().ok_or_else(||EvalError::from(
                        "E_AUTHORED_BOGAE: 실제 원문 캡처가 없습니다".to_string()))?;
                    self.work_cost.borrow_mut().charge_element_visits(4)?;
                    let candidate=crate::authored_bogae::xy::runtime_static_png::construct_candidate(
                        assets,capture,*handle,horizontal,vertical).map_err(EvalError::from)?;
                    crate::authored_bogae::xy::runtime_static_png::require_independent_physical_review().map_err(EvalError::from)?;
                    Ok(candidate)
                }),
                builtin::표준장면_선분 | builtin::표준장면_원 | builtin::표준장면_다각형 | builtin::표준장면_글 | builtin::표준장면_평면 | builtin::표준장면_면 | builtin::표준장면_카메라 | builtin::표준장면_입체 | builtin::표준보기_장면 => in_call_arm_frame(|| {
                    for arg in &args {
                        self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(arg))?;
                    }
                    if func == builtin::표준장면_선분 {
                        for endpoint in &args {
                            if let Value::List(coordinates) = endpoint {
                                self.work_cost.borrow_mut().charge_element_visits(coordinates.len())?;
                            }
                        }
                    } else if let Some(Value::List(elements)) = args.first() {
                        self.work_cost.borrow_mut().charge_element_visits(elements.len())?;
                        if func == builtin::표준장면_다각형 {
                            let visits=elements.len().checked_mul(elements.len()).ok_or_else(||EvalError::from("E_SCENE_GEOMETRY: 꼭짓점 검사 비용이 범위를 넘습니다".to_string()))?;
                            self.work_cost.borrow_mut().charge_element_visits(visits)?;
                        } else {
                            for element in elements {self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(element))?;}
                        }
                    }
                    let mut value=crate::scene_value::construct_with_meter(func, &args,Some(&mut self.work_cost.borrow_mut())).map_err(EvalError::from)?;
                    match &mut value {
                        Value::SceneElement(ddonirang_lang::runtime::PlaneElement::Face3{source,..})=>*source=source_span.clone(),
                        Value::SceneElement(ddonirang_lang::runtime::PlaneElement::Camera3(camera))=>camera.source=source_span.clone(),
                        Value::SpaceScene(scene)=>scene.source=source_span.clone(), _=>{},
                    }
                    if let (Value::View(view),Some(policy))=(&mut value,time_override) {
                        let view=std::mem::replace(view,ddonirang_lang::runtime::ViewValue::ResultTable);
                        Ok(Value::View(ddonirang_lang::runtime::ViewValue::Timed {view:Box::new(view),policy}))
                    } else { Ok(value) }
                }),
                builtin::아님 | builtin::아니다 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("아님은 인자 1개를 받습니다".to_string().into());
                    }
                    let value = is_truthy(&args[0])?;
                    Ok(Value::Bool(!value))
                }),
                builtin::그리고 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("그리고는 인자 2개를 받습니다".to_string().into());
                    }
                    let left = is_truthy(&args[0])?;
                    let right = is_truthy(&args[1])?;
                    Ok(Value::Bool(left && right))
                }),
                builtin::또는 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("또는은 인자 2개를 받습니다".to_string().into());
                    }
                    let left = is_truthy(&args[0])?;
                    let right = is_truthy(&args[1])?;
                    Ok(Value::Bool(left || right))
                }),
                builtin::수 | builtin::셈수 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("셈수는 인자 1개를 받습니다".to_string().into());
                    }
                    if func == builtin::수 && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && matches!(&args[0], Value::Integer(_) | Value::Rational(_))
                    {
                        return Ok(args[0].clone());
                    }
                    let value = match (func, &args[0]) {
                        (builtin::셈수, Value::Rational(exact)) => {
                            let ratio = exact.ratio();
                            self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                                &[ratio.numer(), ratio.denom()],
                                &[],
                            )?;
                            ddonirang_numeric::round_scaled_ratio_to_i64(ratio, Fixed64::ONE_RAW as u64)
                                .map(Fixed64::from_raw_i64)
                                .ok_or(ArithmeticFaultKind::Overflow)?
                        }
                        _ => value_to_fixed64_coerce(&args[0])?,
                    };
                    Ok(Value::Fixed64(value))
                }),
                builtin::바른수 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("바른수는 인자 1개를 받습니다".to_string().into());
                    }
                    let textual = if let Value::String(text) = &args[0] {
                        let bytes = text.len() as u64;
                        let mut work = self.work_cost.borrow_mut();
                        work.preflight_exact_primitive_work(bytes.saturating_mul(bytes))?;
                        work.charge_canonical_utf8_bytes(text)?;
                        true
                    } else { false };
                    let value = super::numeric_values::bigint_from_value(&args[0])?;
                    if textual { self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[], &[&value])?; }
                    Ok(super::numeric_values::make_integer_value(&value))
                }),
                builtin::나눔수 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("나눔수는 인자 2개(분자, 분모)를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(make_rational_value(&args[0], &args[1])?)
                }),
                builtin::곱수 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("곱수는 인자 1개를 받습니다".to_string().into());
                    }
                    let (value, status) = make_factor_value(&args[0])?;
                    self.note_factor_route_from_value(&value);
                    if status == FACTOR_DECOMP_STATUS_DEFERRED {
                        self.emit_factor_decomposition_deferred_diag(&value, source_span);
                    }
                    Ok(value)
                }),
                builtin::차림 | builtin::목록 => in_call_arm_frame(|| {
                    self.work_cost
                        .borrow_mut()
                        .charge_element_visits(args.len())?;
                    Ok(list_new(args.clone()))
                }),
                builtin::모음 => in_call_arm_frame(|| {
                    let mut items = BTreeMap::new();
                    let mut index = NumberKeyIndex::default();
                    for item in &args {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        Self::refuse_formula_key(item)?;
                        let key = value_canon(item);
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&key)?;
                        if !items.contains_key(&key) && self.indexed_number_key(&mut index, &items, item, |item| item, value_canon)?.is_some() { continue; }
                        if let std::collections::btree_map::Entry::Vacant(entry) = items.entry(key) {
                            self.charge_value_walk([item])?;
                            entry.insert(item.clone());
                        }
                    }
                    Ok(Value::Set(items))
                }),
                builtin::짝맞춤 => in_call_arm_frame(|| {
                    if args.len() % 2 != 0 {
                        return Err("짝맞춤은 열쇠/값 쌍 인자를 받습니다".to_string().into());
                    }
                    let mut entries: BTreeMap<String, MapEntry> = BTreeMap::new();
                    let mut index = NumberKeyIndex::default();
                    for chunk in args.chunks(2) {
                        self.work_cost.borrow_mut().charge_element_visits(2)?;
                        let mut canonical = self.metered_map_key(&chunk[0])?;
                        if !entries.contains_key(&canonical) {
                            if let Some(name) = self.indexed_number_key(&mut index, &entries, &chunk[0], |entry| &entry.key, map_key_canon)? { canonical = name; }
                        }
                        self.charge_value_walk(chunk)?;
                        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                            && entries.contains_key(&canonical) {
                            let key = super::value_bridge::value_to_display_text(&chunk[0])
                                .replace('\r', "\\r").replace('\n', "\\n");
                            return Err(format!(
                                "E_MAP_DUPLICATE_KEY: 짝맞춤에 같은 열쇠가 두 번 나왔습니다. 열쇠는 ‘{key}’입니다. 열쇠마다 값 하나만 적으세요."
                            ).into());
                        }
                        let entry = entries.entry(canonical).or_insert_with(|| MapEntry { key: chunk[0].clone(), value: Value::None });
                        entry.value = chunk[1].clone();
                    }
                    Ok(Value::Map(entries))
                }),
                builtin::짝맞춤_값 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("짝맞춤.값은 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::Map(map) = &args[0] else {
                        return Err("짝맞춤.값은 짝맞춤 인자가 필요합니다".to_string().into());
                    };
                    self.checked_optional_map_get(map, &args[1])
                }),
                builtin::짝맞춤_필수값 => in_call_arm_frame(|| {
                    let [Value::Map(map), key] = args.as_slice() else {
                        return Err("짝맞춤.필수값은 짝맞춤과 열쇠를 받습니다".to_string().into());
                    };
                    let canonical = self.metered_stored_key(map, key)?;
                    let entry = map.get(&canonical).ok_or_else(|| EvalError::MapDotKeyMissing {
                        field: value_canon(key), original_span: None,
                    })?;
                    self.charge_value_walk([&entry.value])?;
                    Ok(entry.value.clone())
                }),
                builtin::짝맞춤_바꾼값 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("짝맞춤.바꾼값은 인자 3개를 받습니다".to_string().into());
                    }
                    let Value::Map(map) = &args[0] else {
                        return Err("짝맞춤.바꾼값은 짝맞춤 인자가 필요합니다"
                            .to_string()
                            .into());
                    };
                    let canonical = self.metered_stored_key(map, &args[1])?;
                    self.charge_map_entry_copies(map)?;
                    self.charge_value_walk([&args[1], &args[2]])?;
                    let mut entries = map.clone();
                    let entry = entries.entry(canonical).or_insert_with(|| MapEntry { key: args[1].clone(), value: Value::None });
                    entry.value = args[2].clone();
                    Ok(Value::Map(entries))
                }),
                builtin::흐름_만들기 => in_call_arm_frame(|| {
                    if args.len() != 1 && args.len() != 2 {
                        return Err(
                            "흐름.만들기는 인자 1개(용량) 또는 2개(용량, 초기값차림)를 받습니다"
                                .to_string()
                                .into(),
                        );
                    }
                    let capacity = value_to_i64(&args[0])?;
                    if capacity <= 0 {
                        return Err("흐름 용량은 1 이상이어야 합니다".to_string().into());
                    }
                    let mut stream = stream_new(capacity)?;
                    if args.len() == 2 {
                        let Value::List(initial) = &args[1] else {
                            return Err("흐름.만들기의 두 번째 인자는 차림이어야 합니다"
                                .to_string()
                                .into());
                        };
                        for item in initial {
                            stream = stream_push(stream, item.clone());
                        }
                    }
                    Ok(stream_to_value(&stream))
                }),
                builtin::흐름_밀어넣기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("흐름.밀어넣기는 인자 2개(흐름, 값)를 받습니다"
                            .to_string()
                            .into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    let stream = stream_push(stream, args[1].clone());
                    Ok(stream_to_value(&stream))
                }),
                builtin::흐름_차림 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("흐름.차림은 인자 1개(흐름)를 받습니다".to_string().into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    Ok(Value::List(stream_oldest_to_newest(&stream)))
                }),
                builtin::흐름_최근값 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("흐름.최근값은 인자 1개(흐름)를 받습니다".to_string().into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    if stream.len == 0 || stream.capacity == 0 {
                        Ok(Value::None)
                    } else {
                        Ok(stream.buffer[stream.head].clone())
                    }
                }),
                builtin::흐름_길이 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("흐름.길이는 인자 1개(흐름)를 받습니다".to_string().into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    Ok(Value::Fixed64(Fixed64::from_i64(stream.len as i64)))
                }),
                builtin::흐름_용량 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("흐름.용량은 인자 1개(흐름)를 받습니다".to_string().into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    Ok(Value::Fixed64(Fixed64::from_i64(stream.capacity as i64)))
                }),
                builtin::흐름_비우기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("흐름.비우기는 인자 1개(흐름)를 받습니다".to_string().into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    Ok(stream_to_value(&stream_clear(stream)))
                }),
                builtin::흐름_잘라보기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("흐름.잘라보기는 인자 2개(흐름, 개수)를 받습니다"
                            .to_string()
                            .into());
                    }
                    let stream = stream_from_value(&args[0])?;
                    let count = value_to_i64(&args[1])?;
                    if count < 0 {
                        return Err("흐름.잘라보기 개수는 0 이상이어야 합니다"
                            .to_string()
                            .into());
                    }
                    let ordered = stream_oldest_to_newest(&stream);
                    let take = usize::try_from(count).unwrap_or(usize::MAX).min(ordered.len());
                    let start = ordered.len().saturating_sub(take);
                    Ok(Value::List(ordered[start..].to_vec()))
                }),
                builtin::묶음값 => in_call_arm_frame(|| {
                    let [record, key] = args.as_slice() else {
                        return Err("묶음값은 묶음과 열쇠를 받습니다".to_string().into());
                    };
                    let (Value::Pack(fields) | Value::Record { fields, .. }) = record else {
                        return Err(type_mismatch_error("묶음", "묶음", &ddonirang_lang::runtime::value_type_name(record)));
                    };
                    let Value::String(key) = key else {
                        return Err(type_mismatch_error("열쇠", "글", &ddonirang_lang::runtime::value_type_name(key)));
                    };
                    let Some(value) = fields.get(key) else { return Ok(Value::None); };
                    self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(value))?;
                    Ok(value.clone())
                }),
                builtin::키목록 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("키목록은 인자 1개를 받습니다".to_string().into());
                    }
                    if super::numeric_values::numeric_pack_kind(&args[0]).is_some() {
                        return Err("키목록은 묶음 인자를 받습니다".to_string().into());
                    }
                    let (Value::Pack(pack) | Value::Record { fields: pack, .. }) = &args[0] else {
                        return Err("키목록은 묶음 인자를 받습니다".to_string().into());
                    };
                    let keys = pack.keys().cloned().map(Value::String).collect::<Vec<_>>();
                    Ok(Value::List(keys))
                }),
                builtin::값목록 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("값목록은 인자 1개를 받습니다".to_string().into());
                    }
                    if super::numeric_values::numeric_pack_kind(&args[0]).is_some() {
                        return Err("값목록은 묶음 인자를 받습니다".to_string().into());
                    }
                    let (Value::Pack(pack) | Value::Record { fields: pack, .. }) = &args[0] else {
                        return Err("값목록은 묶음 인자를 받습니다".to_string().into());
                    };
                    let values = pack.values().cloned().collect::<Vec<_>>();
                    Ok(Value::List(values))
                }),
                builtin::쌍목록 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("쌍목록은 인자 1개를 받습니다".to_string().into());
                    }
                    if super::numeric_values::numeric_pack_kind(&args[0]).is_some() {
                        return Err("쌍목록은 묶음 인자를 받습니다".to_string().into());
                    }
                    let (Value::Pack(pack) | Value::Record { fields: pack, .. }) = &args[0] else {
                        return Err("쌍목록은 묶음 인자를 받습니다".to_string().into());
                    };
                    let pairs = pack
                        .iter()
                        .map(|(key, value)| {
                            Value::List(vec![Value::String(key.clone()), value.clone()])
                        })
                        .collect::<Vec<_>>();
                    Ok(Value::List(pairs))
                }),
                builtin::격자_만들기 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자.만들기는 인자 3개를 받습니다".to_string().into());
                    }
                    let width = value_to_i64(&args[0])?;
                    let height = value_to_i64(&args[1])?;
                    make_std_grid(width, height, args[2].clone(), || {
                        EvalError::from(self.work_cost.borrow().host_preflight_rejected("grid_capacity"))
                    })
                }),
                builtin::격자_너비 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자.너비는 인자 1개를 받습니다".to_string().into());
                    }
                    let fields = std_grid_fields(&args[0])?;
                    let (width, _) = std_grid_dims(fields)?;
                    Ok(fixed_value(width))
                }),
                builtin::격자_높이 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자.높이는 인자 1개를 받습니다".to_string().into());
                    }
                    let fields = std_grid_fields(&args[0])?;
                    let (_, height) = std_grid_dims(fields)?;
                    Ok(fixed_value(height))
                }),
                builtin::격자_값 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자.값은 인자 3개를 받습니다".to_string().into());
                    }
                    let fields = std_grid_fields(&args[0])?;
                    let idx =
                        std_grid_index(fields, value_to_i64(&args[1])?, value_to_i64(&args[2])?)?;
                    let cells = std_grid_cells(fields)?;
                    Ok(cells.get(idx).cloned().unwrap_or(Value::None))
                }),
                builtin::격자_바꾼값 => in_call_arm_frame(|| {
                    if args.len() != 4 {
                        return Err("격자.바꾼값은 인자 4개를 받습니다".to_string().into());
                    }
                    let fields = std_grid_fields(&args[0])?;
                    let idx =
                        std_grid_index(fields, value_to_i64(&args[1])?, value_to_i64(&args[2])?)?;
                    let mut next = fields.clone();
                    let mut cells = std_grid_cells(fields)?.clone();
                    if idx >= cells.len() {
                        return Err("격자 칸 목록이 크기와 맞지 않습니다".to_string().into());
                    }
                    cells[idx] = args[3].clone();
                    next.insert("칸들".to_string(), Value::List(cells));
                    Ok(Value::Pack(next))
                }),
                builtin::격자_안인가 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자.안인가는 인자 3개를 받습니다".to_string().into());
                    }
                    Ok(Value::Bool(std_grid_inside(
                        &args[0],
                        value_to_i64(&args[1])?,
                        value_to_i64(&args[2])?,
                    )?))
                }),
                builtin::격자_막혔나 => {
                    if args.len() != 4 {
                        return Err("격자.막혔나는 인자 4개를 받습니다".to_string().into());
                    }
                    if !std_grid_inside(&args[0], value_to_i64(&args[1])?, value_to_i64(&args[2])?)?
                    {
                        return Ok(PreparedRuntimeCall::Ready(Value::Bool(true)));
                    }
                    let fields = std_grid_fields(&args[0])?;
                    let idx =
                        std_grid_index(fields, value_to_i64(&args[1])?, value_to_i64(&args[2])?)?;
                    let cell = std_grid_cells(fields)?
                        .get(idx)
                        .cloned()
                        .unwrap_or(Value::None);
                    Ok(Value::Bool(value_matches_any(&cell, &args[3])))
                }
                builtin::격자_길찾기 => in_call_arm_frame(|| {
                    if args.len() != 6 {
                        return Err("격자.길찾기는 인자 6개를 받습니다".to_string().into());
                    }
                    std_grid_pathfind(
                        &args[0],
                        value_to_i64(&args[1])?,
                        value_to_i64(&args[2])?,
                        value_to_i64(&args[3])?,
                        value_to_i64(&args[4])?,
                        &args[5],
                    )
                }),
                builtin::블록조각_만들기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("블록조각.만들기는 인자 1개를 받습니다".to_string().into());
                    }
                    let cells = std_block_piece_cells_from_value(&args[0])?;
                    Ok(make_std_block_piece(cells))
                }),
                builtin::블록조각_칸목록 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("블록조각.칸목록은 인자 1개를 받습니다".to_string().into());
                    }
                    let cells = std_block_piece_cells(&args[0])?;
                    Ok(std_block_piece_cells_value(&cells))
                }),
                builtin::블록조각_이동 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("블록조각.이동은 인자 3개를 받습니다".to_string().into());
                    }
                    let cells = std_block_piece_cells(&args[0])?;
                    let dx = value_to_i64(&args[1])?;
                    let dy = value_to_i64(&args[2])?;
                    Ok(make_std_block_piece(moved_grid_cells(cells, dx, dy)?))
                }),
                builtin::블록조각_회전 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("블록조각.회전은 인자 2개를 받습니다".to_string().into());
                    }
                    let cells = std_block_piece_cells(&args[0])?;
                    let Value::String(direction) = &args[1] else {
                        return Err("블록조각.회전은 글 방향을 받습니다".to_string().into());
                    };
                    let rotated = crate::grid_pieces::rotate_cells(cells, direction)
                        .ok_or_else(|| format!("블록조각 회전 방향을 지원하지 않습니다: {direction}"))?;
                    Ok(make_std_block_piece(rotated))
                }),
                builtin::블록조각_충돌_질문 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("블록조각.충돌?은 인자 3개를 받습니다".to_string().into());
                    }
                    Ok(Value::Bool(std_block_piece_collides(
                        &args[0], &args[1], &args[2],
                    )?))
                }),
                builtin::블록조각_고정 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("블록조각.고정은 인자 3개를 받습니다".to_string().into());
                    }
                    std_block_piece_lock(&args[0], &args[1], args[2].clone())
                }),
                builtin::물리1D_위치갱신 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("물리1d.위치갱신은 인자 3개를 받습니다".to_string().into());
                    }
                    if collection_numeric_kind.is_some() { return self.exact_motion_step(&args); }
                    let position = expect_unit_value(&args[0])?;
                    let velocity = expect_unit_value(&args[1])?;
                    let dt = expect_unit_value(&args[2])?;
                    ensure_dimensionless_unit(&dt)?;
                    ensure_same_unit_dim(&position, &velocity)?;
                    let displacement = velocity.value.checked_mul(dt.value)?;
                    let next_position = position.value.checked_add(displacement)?;
                    Ok(unit_value_to_runtime_value(UnitValue {
                        value: next_position,
                        dim: position.dim,
                    }))
                }),
                builtin::물리1D_속도갱신 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("물리1d.속도갱신은 인자 3개를 받습니다".to_string().into());
                    }
                    if collection_numeric_kind.is_some() { return self.exact_motion_step(&args); }
                    let velocity = expect_unit_value(&args[0])?;
                    let acceleration = expect_unit_value(&args[1])?;
                    let dt = expect_unit_value(&args[2])?;
                    ensure_dimensionless_unit(&dt)?;
                    ensure_same_unit_dim(&velocity, &acceleration)?;
                    let delta_velocity = acceleration.value.checked_mul(dt.value)?;
                    let next_velocity = velocity.value.checked_add(delta_velocity)?;
                    Ok(unit_value_to_runtime_value(UnitValue {
                        value: next_velocity,
                        dim: velocity.dim,
                    }))
                }),
                builtin::물리1D_탄성충돌1D => in_call_arm_frame(|| {
                    if args.len() != 4 {
                        return Err("물리1d.탄성충돌1d는 인자 4개를 받습니다".to_string().into());
                    }
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && args.iter().all(|item| exact_builtin_operand(item, collection_numeric_kind))
                    {
                        return self.exact_elastic_collision(&args);
                    }
                    let m1 = expect_unit_value(&args[0])?;
                    let v1 = expect_unit_value(&args[1])?;
                    let m2 = expect_unit_value(&args[2])?;
                    let v2 = expect_unit_value(&args[3])?;
                    ensure_dimensionless_unit(&m1)?;
                    ensure_dimensionless_unit(&m2)?;
                    ensure_same_unit_dim(&v1, &v2)?;
                    let denom = m1.value.checked_add(m2.value)?;
                    if denom.raw_i64() == 0 {
                        return Err("물리1d.탄성충돌1d 질량 합은 0이 될 수 없습니다"
                            .to_string()
                            .into());
                    }
                    let two = Fixed64::from_i64(2);
                    let next_v1_num = m1
                        .value
                        .checked_sub(m2.value)?
                        .checked_mul(v1.value)?
                        .checked_add(two.checked_mul(m2.value)?.checked_mul(v2.value)?)?;
                    let next_v2_num = two
                        .checked_mul(m1.value)?
                        .checked_mul(v1.value)?
                        .checked_add(m2.value.checked_sub(m1.value)?.checked_mul(v2.value)?)?;
                    let next_v1 = next_v1_num.try_div(denom)?;
                    let next_v2 = next_v2_num.try_div(denom)?;
                    Ok(Value::List(vec![
                        unit_value_to_runtime_value(UnitValue {
                            value: next_v1,
                            dim: v1.dim,
                        }),
                        unit_value_to_runtime_value(UnitValue {
                            value: next_v2,
                            dim: v1.dim,
                        }),
                    ]))
                }),
                builtin::채우기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("채우기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::Template(template) = &args[0] else {
                        return Err("채우기는 글무늬 인자가 필요합니다".to_string().into());
                    };
                    let Value::Pack(pack) = &args[1] else {
                        return Err("채우기는 묶음 주입 인자가 필요합니다".to_string().into());
                    };
                    let rendered = render_template(template, pack)?;
                    Ok(Value::String(rendered))
                }),
                builtin::풀기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("풀기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::Formula(formula) = &args[0] else {
                        return Err("풀기는 수식값 인자가 필요합니다".to_string().into());
                    };
                    let Value::Pack(pack) = &args[1] else {
                        return Err("풀기는 묶음 주입 인자가 필요합니다".to_string().into());
                    };
                    if matches!(
                        formula.dialect,
                        FormulaDialect::Latex | FormulaDialect::Other(_)
                    ) {
                        return Err("FATAL:FORMULA_DIALECT_UNSUPPORTED".to_string().into());
                    }
                    let parsed = parse_formula_value(formula)?;
                    let required = &parsed.vars;
                    let provided: BTreeSet<String> = pack.keys().cloned().collect();
                    let missing: Vec<String> = required.difference(&provided).cloned().collect();
                    if !missing.is_empty() {
                        return Err(format!(
                            "풀기: 주입 키가 누락되었습니다: {}",
                            missing.join(", ")
                        )
                        .into());
                    }
                    let extra: Vec<String> = provided.difference(&required).cloned().collect();
                    if !extra.is_empty() {
                        return Err(
                            format!("풀기: 수식에 없는 이름에 값을 주었습니다. 빼야 할 이름: {}", extra.join(", ")).into()
                        );
                    }
                    for (key, value) in pack {
                        if matches!(value, Value::None) {
                            return Err(format!("풀기: 키 '{}' 값이 없습니다", key).into());
                        }
                    }
                    self.work_cost.borrow_mut().charge_solver_evaluations(1)?;
                    if pack.values().any(|value| matches!(value, Value::Binary64(_))) {
                        return super::formula_values::eval_formula_binary64(&parsed, pack);
                    }
                    if !matches!(exact_formula_inputs, Some(super::formula_values::FormulaCallKind::Required(_)))
                        && pack.values().any(|value| matches!(value, Value::ExactNumber(_))) {
                        return self.eval_formula_with_exact_number(&parsed, pack);
                    }
                    if let Some(super::formula_values::FormulaCallKind::Settled(settled)) = &exact_formula_inputs {
                        return super::formula_values::eval_formula_settled(&parsed, pack, settled);
                    }
                    if let Some(super::formula_values::FormulaCallKind::Required(integer_inputs))=&exact_formula_inputs {
                        let mut exact_pack=pack.clone();
                        for (name,value) in &mut exact_pack {
                            if let Value::Fixed64(number)=value {
                                // Only the admitted integer source can widen.
                                // A fractional fixed-point carrier cannot be
                                // reconstructed into an exact rational input.
                                let scale=1i64<<32;
                                if !integer_inputs.contains(name) || number.raw_i64()%scale!=0 {
                                    return Err("정확 수식 입력의 정적 수 종류와 값 표현이 다릅니다".to_string().into());
                                }
                                *value=make_rational_pack_from_big_rational(&BigRational::from_integer(BigInt::from(number.raw_i64()/scale)));
                            }
                        }
                        return super::formula_values::eval_formula_exact(&parsed,&exact_pack);
                    }
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && pack.values().any(|value| matches!(value, Value::Rational(_)))
                    {
                        // An answer such as `숫자로` has no kind in the source plan.
                        let approximate = pack.values().any(|value| matches!(value, Value::Unit(_))
                            || matches!(value, Value::Fixed64(number) if number.frac_part() != 0));
                        if !approximate { return self.eval_formula_with_exact_number(&parsed, pack); }
                        let mut inputs = pack.clone();
                        for value in inputs.values_mut() { narrow_exact(value)?; }
                        return super::formula_values::publish_formula_result(&parsed, &inputs);
                    }
                    super::formula_values::publish_formula_result(&parsed, pack)
                }),
                builtin::살피기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("살피기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::Assertion(assertion) = &args[0] else {
                        return Err("살피기는 세움값 인자가 필요합니다".to_string().into());
                    };
                    let bindings = assertion_bindings_from_value(&args[1])?;
                    self.eval_assertion(assertion, bindings, assertion_input_types)
                }),
                builtin::처음으로 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("처음으로는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::StateMachine(machine) = &args[0] else {
                        return Err("처음으로는 상태머신값 인자가 필요합니다".to_string().into());
                    };
                    Ok(Value::String(machine.initial.clone()))
                }),
                builtin::지금상태 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("지금상태는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::StateMachine(machine) = &args[0] else {
                        return Err("지금상태는 상태머신값 인자가 필요합니다".to_string().into());
                    };
                    let Value::String(state) = &args[1] else {
                        return Err("지금상태는 글 상태 이름 인자가 필요합니다"
                            .to_string()
                            .into());
                    };
                    ensure_declared_state(machine, state)?;
                    Ok(Value::String(state.clone()))
                }),
                builtin::다음으로 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("다음으로는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::StateMachine(machine) = &args[0] else {
                        return Err("다음으로는 상태머신값 인자가 필요합니다".to_string().into());
                    };
                    let Value::String(state) = &args[1] else {
                        return Err("다음으로는 글 상태 이름 인자가 필요합니다"
                            .to_string()
                            .into());
                    };
                    ensure_declared_state(machine, state)?;
                    let mut candidates: Vec<&StateTransition> = machine
                        .transitions
                        .iter()
                        .filter(|t| t.from == *state)
                        .collect();
                    if candidates.is_empty() {
                        return Err(format!("E_STATE_TRANSITION_MISSING: {}", state).into());
                    }
                    candidates.sort_by_key(|transition| {
                        (
                            transition.from.as_str(),
                            transition.to.as_str(),
                            transition.guard_name.as_deref().unwrap_or(""),
                            transition.action_name.as_deref().unwrap_or(""),
                        )
                    });
                    use crate::state_machine_binding::{select_transition, TransitionSelection};
                    let next = match select_transition(candidates, |transition| {
                        let Some(guard) = &transition.guard_name else { return Ok(true); };
                        let bindings = build_state_machine_transition_bindings(
                            &transition.from, &transition.to,
                        );
                        self.eval_state_machine_guard(locals, guard, &bindings)
                    })? {
                        TransitionSelection::Unique(next) => next,
                        TransitionSelection::NoTransition | TransitionSelection::Ambiguous => {
                            return Err(format!("E_STATE_TRANSITION_GUARD_REJECTED: {}", state).into());
                        }
                    };
                    self.apply_state_machine_transition(locals, machine, next)?;
                    self.emit_state_machine_transition(
                        state,
                        &next.to,
                        next.guard_name.as_deref(),
                        next.action_name.as_deref(),
                    );
                    Ok(Value::String(next.to.clone()))
                }),
                builtin::정리하기 => in_call_arm_frame(|| {
                    let formula = expect_single_formula(&args, "정리하기")?;
                    let transformed = transform_formula_value(
                        formula,
                        FormulaTransformOptions::default(),
                        "simplify",
                        "정리하기",
                    )?;
                    Ok(Value::Formula(transformed))
                }),
                builtin::전개하기 => in_call_arm_frame(|| {
                    let formula = expect_single_formula(&args, "전개하기")?;
                    let transformed = transform_formula_value(
                        formula,
                        FormulaTransformOptions::default(),
                        "expand",
                        "전개하기",
                    )?;
                    Ok(Value::Formula(transformed))
                }),
                builtin::인수분해하기 => in_call_arm_frame(|| {
                    let formula = expect_single_formula(&args, "인수분해하기")?;
                    let (transformed, applied) = super::formula_values::transform_formula_with_status(
                        formula,
                        FormulaTransformOptions::default(),
                        "factor",
                        "인수분해하기",
                    )?;
                    if !applied {
                        self.notice_math_advice("W_FORMULA_UNFACTORED",
                            "이번 인수분해에서는 식을 묶지 못했습니다. 더 묶을 수 없다는 뜻은 아닙니다.", source_span);
                    }
                    Ok(Value::Formula(transformed))
                }),
                builtin::미분하기 => in_call_arm_frame(|| {
                    let (formula, options) = expect_formula_transform(&args, "미분하기")?;
                    let transformed =
                        transform_formula_value(formula, options, "diff", "미분하기")?;
                    Ok(Value::Formula(transformed))
                }),
                builtin::적분하기 => in_call_arm_frame(|| {
                    let (formula, options) = expect_formula_transform(&args, "적분하기")?;
                    let transformed = transform_formula_value(formula, options, "int", "적분하기")?;
                    Ok(Value::Formula(transformed))
                }),
                builtin::동치인가 => in_call_arm_frame(|| {
                    let (left, right) = expect_two_formulas(&args, "동치인가")?;
                    Ok(Value::Bool(symbolic_formulas_equivalent(&left, &right)?))
                }),
                builtin::잇기 => in_call_arm_frame(|| {
                    let (left, right) = expect_two_formulas(&args, "잇기")?;
                    Ok(make_relation_pack(left, right))
                }),
                builtin::이음관계_관계목록 => in_call_arm_frame(|| eval_endpoint_relation_list(&args)),
                builtin::이음관계_정규화 => in_call_arm_frame(|| eval_endpoint_relation_normalize(&args)),
                builtin::이음관계_방정식목록 => in_call_arm_frame(|| eval_endpoint_formula_relation_list(&args)),
                builtin::이음관계_방정식화 => in_call_arm_frame(|| eval_endpoint_formula_relation_set(&args)),
                builtin::이음관계_값관계목록 => in_call_arm_frame(|| eval_endpoint_boundary_value_relation_list(&args)),
                builtin::이음관계_값주입 => in_call_arm_frame(|| eval_endpoint_boundary_value_injection(&args)),
                builtin::이음관계_풀기 => in_call_arm_frame(|| {
                    eval_endpoint_explicit_solve_with_meter(&args, Some(&self.work_cost))
                }),
                builtin::이음관계_풀이값목록 => in_call_arm_frame(|| eval_endpoint_solve_result_value_list(&args)),
                builtin::이음관계_풀이원복 => in_call_arm_frame(|| eval_endpoint_solve_result_remap(&args)),
                builtin::이음관계_범위위반목록 => in_call_arm_frame(|| {
                    eval_endpoint_boundary_range_violation_list(&args)
                }),
                builtin::이음관계_범위검사 => in_call_arm_frame(|| eval_endpoint_boundary_range_check(&args)),
                builtin::이음관계_풀고범위위반목록 => in_call_arm_frame(|| {
                    eval_endpoint_explicit_solve_range_violation_list_with_meter(
                        &args,
                        Some(&self.work_cost),
                    )
                }),
                builtin::이음관계_풀고범위검사 => in_call_arm_frame(|| {
                    eval_endpoint_explicit_solve_range_check_with_meter(
                        &args,
                        Some(&self.work_cost),
                    )
                }),
                builtin::이음관계_풀고범위행목록 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_report_rows_with_meter(&args, Some(&self.work_cost))
                }),
                builtin::이음관계_풀고범위보고서 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_report_with_meter(&args, Some(&self.work_cost))
                }),
                builtin::이음관계_보고서문자표 => in_call_arm_frame(|| eval_endpoint_solve_range_text_report(&args)),
                builtin::이음관계_풀고범위문자표 => in_call_arm_frame(|| {
                    eval_endpoint_explicit_solve_range_text_report_with_meter(
                        &args,
                        Some(&self.work_cost),
                    )
                }),
                builtin::이음관계_풀고범위케이스 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_with_meter(&args, Some(&self.work_cost))
                }),
                builtin::이음관계_풀고범위스위트 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_with_meter(&args, Some(&self.work_cost))
                }),
                builtin::이음관계_풀고범위스위트문자표 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_text(&args)
                }),
                builtin::이음관계_풀고범위스위트상세문자표 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_detail_text(&args)
                }),
                builtin::이음관계_풀고범위실행상세문자표 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_run_detail_text_with_meter(
                        &args,
                        Some(&self.work_cost),
                    )
                }),
                builtin::이음관계_풀고범위스위트요약 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_summary(&args)
                }),
                builtin::이음관계_풀고범위실행요약 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_run_summary_with_meter(
                        &args,
                        Some(&self.work_cost),
                    )
                }),
                builtin::이음관계_풀고범위스위트판정 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_check(&args)
                }),
                builtin::이음관계_풀고범위실행판정 => in_call_arm_frame(|| {
                    eval_endpoint_solve_range_case_suite_run_check_with_meter(
                        &args,
                        Some(&self.work_cost),
                    )
                }),
                builtin::방정식풀기 => in_call_arm_frame(|| {
                    let relations = expect_equation_relations(&args)?;
                    eval_relation_solve_result_with_meter(&relations, Some(&self.work_cost))
                }),
                builtin::다항식_풀기 => in_call_arm_frame(|| {
                    eval_polynomial_solve_result_with_meter(&args, Some(&self.work_cost))
                }),
                builtin::증명하기 => in_call_arm_frame(|| {
                    let proof =
                        eval_symbolic_proof_tactic_with_meter(&args, Some(&self.work_cost))?;
                    Ok(Value::Pack(proof))
                }),
                builtin::번째 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("번째는 인자 2개를 받습니다".to_string().into());
                    }
                    let value = list_nth(&args[0], &args[1]).map_err(runtime_error)?;
                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                    Ok(value)
                }),
                builtin::차림_값 => {
                    if args.len() != 2 {
                        return Err("차림.값은 인자 2개를 받습니다".to_string().into());
                    }
                    if let Value::Tensor(tensor) = &args[0] {
                        let index = value_to_tensor_index(&args[1])?;
                        self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
                        return crate::unit_wire::tensor_select(tensor, &[crate::unit_wire::TensorSelector::Index(index as u64)])
                            .map(PreparedRuntimeCall::Ready).map_err(Into::into);
                    }
                    let value = list_nth(&args[0], &args[1]).map_err(|error| {
                        list_position_error(error, &args[0], &args[1], "차림.값")
                    })?;
                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                    Ok(value)
                }
                builtin::차림_바꾼값 => {
                    if args.len() != 3 {
                        return Err("차림.바꾼값은 인자 3개를 받습니다".to_string().into());
                    }
                    if let Value::Tensor(tensor) = &args[0] {
                        let index = value_to_tensor_index(&args[1])?;
                        self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
                        return crate::unit_wire::tensor_replace(tensor, &[crate::unit_wire::TensorSelector::Index(index as u64)], &args[2])
                            .map(Value::Tensor).map(PreparedRuntimeCall::Ready).map_err(Into::into);
                    }
                    let index = self.checked_list_position(&args[0], &args[1])?;
                    // This call owns the arguments. Keep the caller's snapshot
                    // intact and reuse only the checked, owned list.
                    let replacement = std::mem::replace(&mut args[2], Value::None);
                    let Value::List(items) = &mut args[0] else {
                        unreachable!("checked list argument")
                    };
                    let mut out = std::mem::take(items);
                    out[index] = replacement;
                    Ok(Value::List(out))
                }
                builtin::길이 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("길이는 인자 1개를 받습니다".to_string().into());
                    }
                    match args[0] {
                        Value::List(_) => list_len(&args[0]).map_err(runtime_error),
                        Value::String(_) => string_len(&args[0]).map_err(runtime_error),
                        _ => Err("길이는 차림/글에만 적용됩니다".to_string().into()),
                    }
                }),
                builtin::글자수 | builtin::코드점수 | builtin::코드점들 => in_call_arm_frame(|| {
                    let [text] = args.as_slice() else {
                        return Err(format!("{func}{particle} 글 인자 1개를 받습니다",
                            particle = ddonirang_lang::name_particle(&func, "는")).into());
                    };
                    let operation = match func {
                        builtin::코드점수 => ddonirang_lang::runtime::string_scalar_len,
                        builtin::코드점들 => ddonirang_lang::runtime::string_scalars,
                        _ => string_len,
                    };
                    operation(text).map_err(runtime_error)
                }),
                builtin::범위 => in_call_arm_frame(|| {
                    if let Some(value) = self.large_integer_range(&args, true)? { return Ok(value); }
                    let (start, end, step) = match args.len() {
                        2 => {
                            let start = unit_value_from_value(&args[0])?;
                            let end = unit_value_from_value(&args[1])?;
                            if start.dim != end.dim {
                                return Err(unit_error(UnitError::DimensionMismatch {
                                    left: start.dim,
                                    right: end.dim,
                                }));
                            }
                            let step = UnitValue {
                                value: Fixed64::from_i64(1),
                                dim: start.dim,
                            };
                            (start, end, step)
                        }
                        3 => {
                            let start = unit_value_from_value(&args[0])?;
                            let end = unit_value_from_value(&args[1])?;
                            let step = unit_value_from_value(&args[2])?;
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
                            (start, end, step)
                        }
                        _ => {
                            return Err("범위는 인자 2개 또는 3개를 받습니다".to_string().into());
                        }
                    };
                    if step.value.raw_i64() == 0 {
                        return Err(EvalError::RangeZeroStep { original_span: None });
                    }
                    let mut items = Vec::new();
                    let mut current = start.value;
                    let step_value = step.value;
                    if step_value.raw_i64() > 0 {
                        while current.raw_i64() <= end.value.raw_i64() {
                            items.push(unit_value_to_value(UnitValue {
                                value: current,
                                dim: start.dim,
                            }));
                            if current == end.value {
                                break;
                            }
                            current = current.checked_add(step_value)?;
                        }
                    } else {
                        while current.raw_i64() >= end.value.raw_i64() {
                            items.push(unit_value_to_value(UnitValue {
                                value: current,
                                dim: start.dim,
                            }));
                            if current == end.value {
                                break;
                            }
                            current = current.checked_add(step_value)?;
                        }
                    }
                    Ok(Value::List(items))
                }),
                builtin::표준_범위 => in_call_arm_frame(|| {
                    if args.len() == 5 {
                        // `시작..=끝 간격씩`: 시작, 끝, 끝포함, 간격 and the mark of this order.
                        let include_end = match &args[2] {
                            Value::Fixed64(flag) if flag.frac_part() == 0 && matches!(flag.int_part(), 0 | 1) => flag.int_part() == 1,
                            _ => return Err("끝포함은 0 또는 1이어야 합니다".to_string().into()),
                        };
                        return self.stepped_integer_range(&args[0], &args[1], &args[3], include_end);
                    }
                    if args.len() == 4 {
                        // `시작..간격..=끝`.
                        // The places follow the written order: 시작, 간격, 끝, 끝포함.
                        let include_end = match &args[3] {
                            Value::Fixed64(flag) if flag.frac_part() == 0 && matches!(flag.int_part(), 0 | 1) => flag.int_part() == 1,
                            _ => return Err("끝포함은 0 또는 1이어야 합니다".to_string().into()),
                        };
                        return self.stepped_integer_range(&args[0], &args[2], &args[1], include_end);
                    }
                    if args.len() != 3 {
                        return Err("표준.범위는 인자 3개를 받습니다".to_string().into());
                    }
                    // `5..=3`: with no step written the range climbs by one, so a start
                    // above the end is refused instead of running zero times (RD-541).
                    // The callable `(5, 3) 범위` has its own arm and keeps its meaning.
                    if let (Some(from), Some(to)) = (super::numeric_values::whole_range_bound(&args[0]), super::numeric_values::whole_range_bound(&args[1])) {
                        if from > to { return Err(super::numeric_values::backward_range_message(Some((from.to_string(), to.to_string()))).into()); }
                    }
                    if let Value::Fixed64(include) = &args[2] {
                        if include.frac_part() == 0 && matches!(include.int_part(), 0 | 1) {
                            if let Some(value) = self.large_integer_range(&args[..2], include.int_part() == 1)? { return Ok(value); }
                        }
                    }
                    let start = unit_value_from_value(&args[0])?;
                    let end = unit_value_from_value(&args[1])?;
                    if start.dim != end.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: start.dim,
                            right: end.dim,
                        }));
                    }
                    if start.value.raw_i64() > end.value.raw_i64() { return Err(super::numeric_values::backward_range_message(None).into()); }
                    let include = unit_value_from_value(&args[2])?;
                    if include.dim != UnitDim::NONE {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: include.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    let flag = include.value.raw_i64();
                    let one = Fixed64::from_i64(1).raw_i64();
                    if flag != 0 && flag != one {
                        return Err("끝포함은 0 또는 1이어야 합니다".to_string().into());
                    }
                    let include_end = flag == one;
                    let step = UnitValue {
                        value: Fixed64::from_i64(1),
                        dim: start.dim,
                    };
                    let mut items = Vec::new();
                    let mut current = start.value;
                    if start.value.raw_i64() <= end.value.raw_i64() {
                        if include_end {
                            while current.raw_i64() <= end.value.raw_i64() {
                                items.push(unit_value_to_value(UnitValue {
                                    value: current,
                                    dim: start.dim,
                                }));
                                if current == end.value {
                                    break;
                                }
                                current = current.checked_add(step.value)?;
                            }
                        } else {
                            while current.raw_i64() < end.value.raw_i64() {
                                items.push(unit_value_to_value(UnitValue {
                                    value: current,
                                    dim: start.dim,
                                }));
                                if current == end.value {
                                    break;
                                }
                                current = current.checked_add(step.value)?;
                            }
                        }
                    }
                    Ok(Value::List(items))
                }),
                builtin::대문자로바꾸기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("대문자로바꾸기는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("대문자로바꾸기는 글 인자를 받습니다".to_string().into());
                    };
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(text)?;
                    let output = text.to_uppercase();
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&output)?;
                    Ok(Value::String(output))
                }),
                builtin::소문자로바꾸기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("소문자로바꾸기는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("소문자로바꾸기는 글 인자를 받습니다".to_string().into());
                    };
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(text)?;
                    let output = text.to_lowercase();
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&output)?;
                    Ok(Value::String(output))
                }),
                builtin::다듬기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("다듬기는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("다듬기는 글 인자를 받습니다".to_string().into());
                    };
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(text)?;
                    let output = text.trim();
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(output)?;
                    Ok(Value::String(output.to_owned()))
                }),
                builtin::되풀이하기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("되풀이하기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("되풀이하기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let count = value_to_i64(&args[1])?;
                    if count < 0 {
                        return Err("되풀이하기 횟수는 0 이상이어야 합니다".to_string().into());
                    }
                    if count == 0 || text.is_empty() {
                        return Ok(Value::String(String::new()));
                    }
                    let host_capacity_error = || self.work_cost.borrow()
                        .host_preflight_rejected("text_repeat_capacity");
                    let count = usize::try_from(count).map_err(|_| host_capacity_error())?;
                    let bytes = text.len().checked_mul(count).ok_or_else(host_capacity_error)?;
                    let mut output = String::new();
                    output.try_reserve_exact(bytes).map_err(|_| host_capacity_error())?;
                    self.work_cost.borrow_mut().charge_utf8_byte_count(bytes)?;
                    for _ in 0..count {
                        output.push_str(text);
                    }
                    Ok(Value::String(output))
                }),
                builtin::글자뽑기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("글자뽑기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("글자뽑기는 글 인자를 받습니다".to_string().into());
                    };
                    let idx = value_to_index(&args[1])?;
                    // RD-354: count the same graphemes as 길이 and 글[자리].
                    let found = text.grapheme_indices(true).nth(idx);
                    let inspected = found.map_or(text.len(), |(offset, letter)| offset + letter.len());
                    self.work_cost.borrow_mut().charge_utf8_byte_count(inspected)?;
                    Ok(found.map_or(Value::None, |(_, letter)| Value::String(letter.to_string())))
                }),
                builtin::찾기 => {
                    if args.len() != 2 {
                        return Err("찾기는 인자 2개를 받습니다".to_string().into());
                    }
                    // RD-476: canonical safe lookup for maps; retain the existing
                    // text-pattern overload independently.
                    if let Value::Map(map) = &args[0] {
                        return self.checked_optional_map_get(map, &args[1]).map(PreparedRuntimeCall::Ready);
                    }
                    if let Value::List(items) = &args[0] {
                        let index = value_to_i64(&args[1])?;
                        let item = usize::try_from(index).ok().and_then(|index| items.get(index));
                        return match item {
                            Some(Value::None) => Err("E_RUNTIME_NESTED_OPTIONAL_UNSUPPORTED: 없음이 저장된 차림의 조회는 아직 지원하지 않습니다".to_string().into()),
                            Some(value) => Ok(value.clone()),
                            None => Ok(Value::None),
                        }.map(PreparedRuntimeCall::Ready);
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("찾기는 글 인자를 받습니다".to_string().into());
                    };
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        if matches!(&args[1], Value::String(_)) {
                            return Err("E_RUNTIME_TEXT_LOOKUP_UNSUPPORTED: 글 패턴 찾기는 v25에서 지원하지 않습니다".to_string().into());
                        }
                        let index = value_to_i64(&args[1])?;
                        let Ok(position) = usize::try_from(index) else {
                            return Ok(PreparedRuntimeCall::Ready(Value::None));
                        };
                        for (ordinal, grapheme) in text.graphemes(true).enumerate() {
                            let mut meter = self.work_cost.borrow_mut();
                            meter.charge_element_visits(1)?;
                            meter.charge_canonical_utf8_bytes(grapheme)?;
                            if ordinal == position {
                                return Ok(PreparedRuntimeCall::Ready(Value::String(grapheme.to_string())));
                            }
                        }
                        return Ok(PreparedRuntimeCall::Ready(Value::None));
                    }
                    if !matches!(&args[1], Value::String(_)) {
                        return Err("E_RUNTIME_TEXT_LOOKUP_UNSUPPORTED: 글 찾기는 아직 지원하지 않습니다. 고정된 유니코드 글자 경계 구현이 필요합니다".to_string().into());
                    }
                    let Value::String(pattern) = &args[1] else {
                        return Err("찾기는 글 인자를 받습니다".to_string().into());
                    };
                    let idx = text
                        .find(pattern)
                        .map(|byte_idx| text[..byte_idx].chars().count() as i64);
                    Ok(Value::Fixed64(Fixed64::from_i64(idx.unwrap_or(-1))))
                }
                builtin::있는가 | builtin::없는가 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err(format!("{func} 앞에는 확인할 값 하나만 쓰세요. 장부에서 찾은 값이 있는지 보려면 `((장부, \"소리\") 찾기) {func}`처럼 쓰세요.").into());
                    }
                    let absent = matches!(args[0], Value::None);
                    Ok(Value::Bool(if func == builtin::없는가 { absent } else { !absent }))
                }),
                builtin::정규맞추기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("정규맞추기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("정규맞추기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let Value::Regex(regex) = &args[1] else {
                        return Err("정규맞추기 둘째 인자는 정규식이어야 합니다"
                            .to_string()
                            .into());
                    };
                    Ok(Value::Bool(regex_is_full_match(text, regex)?))
                }),
                builtin::정규찾기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("정규찾기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("정규찾기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let Value::Regex(regex) = &args[1] else {
                        return Err("정규찾기 둘째 인자는 정규식이어야 합니다"
                            .to_string()
                            .into());
                    };
                    let matched = regex_find_first(text, regex)?;
                    Ok(matched.map(Value::String).unwrap_or(Value::None))
                }),
                builtin::정규캡처하기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("정규캡처하기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("정규캡처하기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let Value::Regex(regex) = &args[1] else {
                        return Err("정규캡처하기 둘째 인자는 정규식이어야 합니다"
                            .to_string()
                            .into());
                    };
                    Ok(Value::List(
                        regex_capture_first(text, regex)?
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ))
                }),
                builtin::정규이름캡처하기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("정규이름캡처하기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("정규이름캡처하기 첫 인자는 글이어야 합니다"
                            .to_string()
                            .into());
                    };
                    let Value::Regex(regex) = &args[1] else {
                        return Err("정규이름캡처하기 둘째 인자는 정규식이어야 합니다"
                            .to_string()
                            .into());
                    };
                    Ok(Value::Map(regex_named_capture_first(text, regex)?))
                }),
                builtin::정규바꾸기 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("정규바꾸기는 인자 3개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("정규바꾸기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let Value::Regex(regex) = &args[1] else {
                        return Err("정규바꾸기 둘째 인자는 정규식이어야 합니다"
                            .to_string()
                            .into());
                    };
                    let Value::String(replacement) = &args[2] else {
                        return Err("정규바꾸기 셋째 인자는 글이어야 합니다".to_string().into());
                    };
                    Ok(Value::String(regex_replace_all(text, regex, replacement)?))
                }),
                builtin::정규나누기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("정규나누기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(text) = &args[0] else {
                        return Err("정규나누기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let Value::Regex(regex) = &args[1] else {
                        return Err("정규나누기 둘째 인자는 정규식이어야 합니다"
                            .to_string()
                            .into());
                    };
                    Ok(Value::List(
                        regex_split(text, regex)?
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ))
                }),
                builtin::첫번째 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("첫번째는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("첫번째는 차림 인자를 받습니다".to_string().into());
                    };
                    if !items.is_empty() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                    }
                    Ok(items.first().cloned().unwrap_or(Value::None))
                }),
                builtin::마지막 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("마지막은 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("마지막은 차림 인자를 받습니다".to_string().into());
                    };
                    if !items.is_empty() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                    }
                    Ok(items.last().cloned().unwrap_or(Value::None))
                }),
                builtin::추가 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("추가는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("추가는 차림 인자를 받습니다".to_string().into());
                    };
                    self.check_append_elements(items, &args[1], vc17_definition == Some(vc17::Definition::Chuga))?;
                    // This call owns its arguments, and every check and charge is done.
                    // Reuse the checked list; the caller keeps its own copy.
                    let added = std::mem::replace(&mut args[1], Value::None);
                    let Value::List(items) = &mut args[0] else {
                        unreachable!("checked list argument")
                    };
                    let mut out = std::mem::take(items);
                    out.reserve_exact(1);
                    out.push(added);
                    Ok(Value::List(out))
                }),
                builtin::제거 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("제거는 인자 2개를 받습니다".to_string().into());
                    }
                    let _ = value_to_index(&args[1])?;
                    let Value::List(items) = &args[0] else {
                        return Err("제거는 차림 인자를 받습니다".to_string().into());
                    };
                    self.work_cost
                        .borrow_mut()
                        .charge_element_visits(items.len())?;
                    list_remove(&args[0], &args[1]).map_err(runtime_error)
                }),
                builtin::정렬 => in_call_arm_frame(|| {
                    let func = match args.as_slice() {
                        [_] => None,
                        [_, func] => Some(func.clone()),
                        _ => return Err("정렬은 차림 하나나, 차림과 기준을 받습니다".to_string().into()),
                    };
                    let Value::List(items) = &args[0] else {
                        return Err("정렬은 차림 인자를 받습니다".to_string().into());
                    };
                    let mut keyed = Vec::with_capacity(items.len());
                    for (idx, item) in items.iter().cloned().enumerate() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let key = match &func {
                            Some(func) => self.eval_callable(locals, func, vec![item.clone()], source_span.clone())?,
                            // RD-071: only numbers have an order of their own.
                            None if is_ordered_number(&item) => item.clone(),
                            None => return Err(format!("E_TYPE_MISMATCH: {}", crate::numeric_constraint_plan::SORT_NEEDS_KEY).into()),
                        };
                        keyed.push((idx, key, item));
                    }
                    sort_metered(
                        &mut keyed,
                        |a, b| Ok(self.sort_key_order(&a.1, &b.1)?.then_with(|| a.0.cmp(&b.0))),
                        |a, b| self.charge_value_walk([&a.1, &b.1]),
                    )?;
                    let items = keyed.into_iter().map(|(_, _, item)| item).collect();
                    Ok(Value::List(items))
                }),
                builtin::거르기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("거르기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("거르기는 차림 인자를 받습니다".to_string().into());
                    };
                    let func = args[1].clone();
                    let mut out = Vec::new();
                    for item in items.iter().cloned() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let verdict = self.eval_callable(
                            locals,
                            &func,
                            vec![item.clone()],
                            source_span.clone(),
                        )?;
                        if is_truthy(&verdict)? {
                            out.push(item);
                        }
                    }
                    Ok(Value::List(out))
                }),
                builtin::변환 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("변환은 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("변환은 차림 인자를 받습니다".to_string().into());
                    };
                    let func = args[1].clone();
                    let mut out = Vec::with_capacity(items.len());
                    for item in items.iter().cloned() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let mapped =
                            self.eval_callable(locals, &func, vec![item], source_span.clone())?;
                        out.push(mapped);
                    }
                    Ok(Value::List(out))
                }),
                builtin::바꾸기 => {
                    if args.len() == 3 {
                        let Value::String(text) = &args[0] else {
                            return Err("바꾸기 첫 인자는 글이어야 합니다".to_string().into());
                        };
                        let Value::String(from) = &args[1] else {
                            return Err("바꾸기 둘째 인자는 글이어야 합니다".to_string().into());
                        };
                        let Value::String(to) = &args[2] else {
                            return Err("바꾸기 셋째 인자는 글이어야 합니다".to_string().into());
                        };
                        let mut meter = self.work_cost.borrow_mut();
                        meter.charge_canonical_utf8_bytes(text)?;
                        meter.charge_canonical_utf8_bytes(from)?;
                        let output = if vc17_definition == Some(ddonirang_lang::stdlib::vc17::Definition::TextReplace) {
                            ddonirang_lang::stdlib::vc17::replace_text(text, from, to)
                                .map_err(|error| EvalError::from(error.to_string()))?
                        } else {
                            text.replace(from, to)
                        };
                        meter.charge_canonical_utf8_bytes(&output)?;
                        return Ok(PreparedRuntimeCall::Ready(Value::String(output)));
                    }
                    if args.len() != 2 {
                        return Err("바꾸기는 인자 2개 또는 3개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("바꾸기는 차림 인자를 받습니다".to_string().into());
                    };
                    let func = args[1].clone();
                    if self.program.program.source_epoch == ddonirang_lang::ast::SourceEpoch::V25
                        && matches!(&func, Value::String(_) | Value::RegisteredAtom(_)) {
                        // Text/atom spellings are not RD085's sealed function
                        // value. Never re-resolve a definition through that
                        // data value; a domain/type guard later is too late.
                        return Err("바꾸기의 함수 자리에는 봉인된 함수값이 필요합니다. 글·원자 이름은 함수 정체가 아닙니다".to_string().into());
                    }
                    let mapped_context = function_map.and_then(|context| {
                        let plan = self.program.numeric_constraint_plan.as_ref()?;
                        let expected = plan.function_map_sources.get(&context.call)?;
                        let TypeRef::Function { result, .. } = expected else { return None; };
                        if !super::evaluation_context::broad_storage_binding(self.program, result) { return None; }
                        let Value::Lambda(lambda) = &func else { return None; };
                        let target = if let Some(target) = &lambda.named_target {
                            if target.function_type() != expected || target.source_identity() != self.program.source_identity { return None; }
                            StorageFunctionTarget::Named(target.definition().id)
                        } else if let Some(target) = &lambda.anonymous_target {
                            if target.function_type() != expected || target.source_identity() != self.program.source_identity
                                || target.body_id() != lambda.body.id { return None; }
                            StorageFunctionTarget::Anonymous(target.body_id())
                        } else { return None; };
                        Some((context, target, lambda))
                    });
                    let mut proofs = mapped_context.as_ref().map(|_| Vec::with_capacity(items.len()));
                    let mut out = Vec::with_capacity(items.len());
                    for (index, item) in items.iter().cloned().enumerate() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let mapped = if let Some((context, _, lambda)) = mapped_context {
                            let input = self.function_map_argument_producer(context.input.as_ref(), index);
                            let mapped = self.eval_lambda_with_producers(lambda, &[item], &[input])?;
                            let proof = self.completed_storage_producer.take().map(|(_, producer)| Arc::new(producer));
                            proofs.as_mut().expect("admitted function map").push(proof);
                            mapped
                        } else {
                            self.eval_callable(locals, &func, vec![item], source_span.clone())?
                        };
                        out.push(mapped);
                    }
                    if let (Some((context, target, _)), Some(children)) = (mapped_context, proofs) {
                        let producer = StorageProducer::MappedSequence { call: context.call, target, children };
                        if super::evaluation_context::storage_producer_valid(self.program, &producer) {
                            mapped_storage = Some(producer);
                        }
                    }
                    Ok(Value::List(out))
                }
                builtin::토막내기 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("토막내기는 인자 3개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("토막내기는 차림 인자를 받습니다".to_string().into());
                    };
                    let start = value_to_index(&args[1])?;
                    let end = value_to_index(&args[2])?;
                    if start>end || end>items.len() {
                        return Err("E_SELECTION_BOUNDS: 토막내기 범위가 차림을 벗어나거나 뒤집혔습니다".to_string().into());
                    }
                    self.work_cost
                        .borrow_mut()
                        .charge_element_visits(end - start)?;
                    Ok(Value::List(items[start..end].to_vec()))
                }),
                builtin::들어있나 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("들어있나는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("들어있나는 차림 인자를 받습니다".to_string().into());
                    };
                    let target = &args[1];
                    let mut exists = false;
                    for item in items {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let exact = if collection_numeric_kind == Some(crate::numeric_constraint_plan::NumericKind::Integer)
                            && numeric_pack_kind(target) == Some(NUMERIC_KIND_RATIONAL)
                        {
                            match item {
                                Value::Fixed64(number) if number.frac_part() == 0 =>
                                    Some(make_rational_pack_from_big_rational(&BigRational::from_integer(BigInt::from(number.int_part())))),
                                _ => None,
                            }
                        } else { None };
                        if self.eval_collection_search_equality(exact.as_ref().unwrap_or(item), target)? {
                            exists = true;
                            break;
                        }
                    }
                    Ok(Value::Bool(exists))
                }),
                builtin::찾아보기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("찾아보기는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("찾아보기는 차림 인자를 받습니다".to_string().into());
                    };
                    let target = &args[1];
                    for (index, item) in items.iter().enumerate() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        if self.eval_collection_search_equality(item, target)? {
                            return Ok(Value::Fixed64(Fixed64::from_i64(index as i64)));
                        }
                    }
                    if vc17_definition == Some(vc17::Definition::Chajabogi) {
                        return Ok(Value::None);
                    }
                    Ok(Value::Fixed64(Fixed64::from_i64(-1)))
                }),
                builtin::뒤집기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("뒤집기는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("뒤집기는 차림 인자를 받습니다".to_string().into());
                    };
                    self.charge_value_walk(items)?;
                    let mut out = items.clone();
                    out.reverse();
                    Ok(Value::List(out))
                }),
                builtin::펼치기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("펼치기는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("펼치기는 차림 인자를 받습니다".to_string().into());
                    };
                    let mut out = Vec::new();
                    for item in items {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let Value::List(inner) = item else {
                            return Err("펼치기는 차림<차림> 인자를 받습니다".to_string().into());
                        };
                        self.charge_value_walk(inner)?;
                        out.extend(inner.iter().cloned());
                    }
                    Ok(Value::List(out))
                }),
                builtin::각각돌며 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("각각돌며는 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("각각돌며는 차림 인자를 받습니다".to_string().into());
                    };
                    let func = args[1].clone();
                    for item in items.iter().cloned() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let _ =
                            self.eval_callable(locals, &func, vec![item], source_span.clone())?;
                    }
                    Ok(Value::None)
                }),
                builtin::자르기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("자르기는 인자 2개를 받습니다".to_string().into());
                    }
                    let [Value::String(text), Value::String(delimiter)] = args.as_slice() else {
                        return string_split(&args[0], &args[1]).map_err(runtime_error);
                    };
                    {
                        let mut meter = self.work_cost.borrow_mut();
                        meter.charge_canonical_utf8_bytes(text)?;
                        meter.charge_canonical_utf8_bytes(delimiter)?;
                    }
                    let output = if vc17_definition == Some(ddonirang_lang::stdlib::vc17::Definition::Jareugi) {
                        Value::List(ddonirang_lang::stdlib::vc17::split_text(text, delimiter)
                            .map_err(|error| EvalError::from(error.to_string()))?)
                    } else {
                        string_split(&args[0], &args[1]).map_err(runtime_error)?
                    };
                    self.charge_value_walk([&output])?;
                    Ok(output)
                }),
                builtin::합치기 => {
                    if args.len() == 2 {
                        return match (&args[0], &args[1]) {
                            (Value::String(_), Value::String(_)) => {
                                let Value::String(left) = &args[0] else {
                                    unreachable!();
                                };
                                let Value::String(right) = &args[1] else {
                                    unreachable!();
                                };
                                self.work_cost
                                    .borrow_mut()
                                    .charge_canonical_utf8_bytes(left)?;
                                self.work_cost
                                    .borrow_mut()
                                    .charge_canonical_utf8_bytes(right)?;
                                self.concat_text(left, right)
                            }
                            (Value::List(_), Value::String(_)) => {
                                if let Value::List(items) = &args[0] {
                                    let Value::String(delimiter) = &args[1] else {
                                        unreachable!();
                                    };
                                    for (index, item) in items.iter().enumerate() {
                                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                                        let Value::String(text) = item else {
                                            return Err(runtime_error(
                                                RuntimeError::TypeMismatch {
                                                    expected: "차림<글>",
                                                },
                                            ));
                                        };
                                        if index > 0 {
                                            self.work_cost
                                                .borrow_mut()
                                                .charge_canonical_utf8_bytes(delimiter)?;
                                        }
                                        self.work_cost
                                            .borrow_mut()
                                            .charge_canonical_utf8_bytes(text)?;
                                    }
                                }
                                string_join(&args[0], &args[1]).map_err(runtime_error)
                            }
                            (Value::Pack(left), Value::Pack(right)) => {
                                for key in left.keys() {
                                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(key)?;
                                }
                                self.charge_value_walk(left.values())?;
                                let mut merged = left.clone();
                                for (key, value) in right {
                                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(key)?;
                                    self.charge_value_walk([value])?;
                                    merged.insert(key.clone(), value.clone());
                                }
                                Ok(Value::Pack(merged))
                            }
                            _ => Err("합치기는 글/차림/묶음 조합만 지원합니다".to_string().into()),
                        }.map(PreparedRuntimeCall::Ready);
                    }
                    if args.len() != 3 {
                        return Err("합치기는 인자 2개 또는 3개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("합치기는 차림 인자를 받습니다".to_string().into());
                    };
                    let func = args[2].clone();
                    let mut acc = args[1].clone();
                    for item in items.iter().cloned() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        acc = self.eval_callable(
                            locals,
                            &func,
                            vec![acc, item],
                            source_span.clone(),
                        )?;
                    }
                    Ok(acc)
                }
                builtin::붙이기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("붙이기는 인자 2개를 받습니다".to_string().into());
                    }
                    match (&args[0], &args[1]) {
                        (Value::List(items), Value::String(delimiter)) => {
                            for (index, item) in items.iter().enumerate() {
                                self.work_cost.borrow_mut().charge_element_visits(1)?;
                                let Value::String(text) = item else {
                                    return Err(runtime_error(RuntimeError::TypeMismatch {
                                        expected: "차림<글>",
                                    }));
                                };
                                if index > 0 {
                                    self.work_cost
                                        .borrow_mut()
                                        .charge_canonical_utf8_bytes(delimiter)?;
                                }
                                self.work_cost
                                    .borrow_mut()
                                    .charge_canonical_utf8_bytes(text)?;
                            }
                            string_join(&args[0], &args[1]).map_err(runtime_error)
                        }
                        (Value::List(left), Value::List(right)) => {
                            if vc17_definition == Some(vc17::Definition::SequenceConcat) {
                                vc17::check_concat(left, right).map_err(|error| EvalError::from(error.to_string()))?;
                                validate_vc17_collection_elements(left.iter().chain(right))
                                    .map_err(|error| self.program.name_nominal_mismatch(error))?;
                            }
                            self.charge_value_walk(left.iter().chain(right))?;
                            let mut out = left.clone();
                            out.extend(right.iter().cloned());
                            Ok(Value::List(out))
                        }
                        _ => Err("붙이기는 차림/글 조합 또는 차림/차림 조합만 지원합니다"
                            .to_string()
                            .into()),
                    }
                }),
                builtin::포함하나 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("포함하나는 인자 2개를 받습니다".to_string().into());
                    }
                    string_contains(&args[0], &args[1]).map_err(runtime_error)
                }),
                builtin::시작하나 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("시작하나는 인자 2개를 받습니다".to_string().into());
                    }
                    string_starts(&args[0], &args[1]).map_err(runtime_error)
                }),
                builtin::끝나나 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("끝나나는 인자 2개를 받습니다".to_string().into());
                    }
                    string_ends(&args[0], &args[1]).map_err(runtime_error)
                }),
                builtin::숫자로 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("숫자로는 인자 1개를 받습니다".to_string().into());
                    }
                    let parsed = string_to_number(&args[0]).map_err(runtime_error)?;
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        if let (Value::String(text), Value::Fixed64(number)) = (&args[0], &parsed) {
                            // A text written as a whole number stays a 바른수, so it
                            // still ends a range or raises a power.
                            if number.frac_part() == 0 && !text.contains(['.', 'e', 'E']) { return Ok(parsed.clone()); }
                            use ddonirang_numeric::exact_decimal::{parse_exact_decimal, ExactDecimalLimits};
                            let spelling = text.trim();
                            let bytes = spelling.len() as u64;
                            let mut meter = self.work_cost.borrow_mut();
                            meter.preflight_exact_primitive_work(bytes.saturating_mul(bytes))?;
                            meter.charge_canonical_utf8_bytes(spelling)?;
                            let ratio = parse_exact_decimal(spelling, ExactDecimalLimits::arbitrary_precision())
                                .map_err(|_| {
                                    let digits = spelling.trim_start_matches(['+', '-']);
                                    let bare_point = digits.starts_with('.') || digits.split_once('.')
                                        .is_some_and(|(_, after)| !after.starts_with(|digit: char| digit.is_ascii_digit()));
                                    EvalError::from(if bare_point {
                                        "소수점 앞과 뒤에 모두 숫자가 있어야 수로 읽습니다. 예: `1.0`, `0.5`"
                                    } else {
                                        "숫자로의 정확한 값을 읽을 수 없습니다"
                                    }.to_owned())
                                })?;
                            meter.charge_bigint_rational_primitive(&[], &[ratio.numer(), ratio.denom()])?;
                            return Ok(make_rational_pack_from_big_rational(&ratio));
                        }
                    }
                    Ok(parsed)
                }),
                builtin::글바꾸기 => {
                    if args.len() != 3 {
                        return Err("글바꾸기는 인자 3개를 받습니다".to_string().into());
                    }
                    let Value::String(base) = &args[0] else {
                        return Err("글바꾸기 첫 인자는 글이어야 합니다".to_string().into());
                    };
                    let idx = value_to_index(&args[1])?;
                    let Value::String(replacement) = &args[2] else {
                        return Err("글바꾸기 새글은 글이어야 합니다".to_string().into());
                    };
                    let mut meter = self.work_cost.borrow_mut();
                    // RD-354: count the same graphemes as 길이 and 글[자리].
                    let Some((start, letter)) = base.grapheme_indices(true).nth(idx) else {
                        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                            return Err(format!("E_TEXT_INDEX_OUT_OF_RANGE: 글바꾸기에서 {idx}번 글자가 없습니다. 첫 글자는 0번입니다. 글의 길이보다 작은 번호를 쓰세요.").into());
                        }
                        meter.charge_canonical_utf8_bytes(base)?;
                        meter.charge_canonical_utf8_bytes(base)?;
                        return Ok(PreparedRuntimeCall::Ready(Value::String(base.clone())));
                    };
                    let end = start + letter.len();
                    meter.charge_utf8_byte_count(end)?;
                    let prefix = &base[..start];
                    let suffix = &base[end..];
                    meter.charge_canonical_utf8_bytes(prefix)?;
                    meter.charge_canonical_utf8_bytes(replacement)?;
                    meter.charge_canonical_utf8_bytes(suffix)?;
                    let mut output = String::new();
                    output.push_str(prefix);
                    output.push_str(replacement);
                    output.push_str(suffix);
                    Ok(Value::String(output))
                }
                builtin::바닥 => in_call_arm_frame(|| {
                    self.require_unitless_rounding("바닥", &args)?;
                    if args.len() != 1 {
                        return Err("바닥은 인자 1개를 받습니다".to_string().into());
                    }
                    if let Value::ExactUnit(unit) = &args[0] {
                        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                            &[unit.magnitude().numer(), unit.magnitude().denom()], &[],
                        )?;
                        let rounded = unit.magnitude().floor();
                        return ddonirang_core::exact_unit::ExactUnitValue::from_canonical(rounded, unit.dim())
                            .map(Value::ExactUnit).map_err(super::numeric_analysis::exact_unit_error);
                    }
                    if let Value::Integer(_) = &args[0] { return Ok(args[0].clone()); }
                    if let Value::ExactNumber(value) = &args[0] {
                        if value.dim().is_dimensionless() { return self.whole_part(value, BigRational::floor); }
                    }
                    if let Value::Rational(value) = &args[0] {
                        self.charge_big_number_parts(&[&args[0]])?;
                        let result = value.ratio().floor().to_integer();
                        return Ok(super::numeric_values::make_integer_value(&result));
                    }
                    let qty = unit_value_from_value(&args[0])?;
                    let value = fixed64_floor(qty.value);
                    Ok(unit_value_to_value(UnitValue {
                        value,
                        dim: qty.dim,
                    }))
                }),
                builtin::천장 => in_call_arm_frame(|| {
                    self.require_unitless_rounding("천장", &args)?;
                    if args.len() != 1 {
                        return Err("천장은 인자 1개를 받습니다".to_string().into());
                    }
                    if let Value::ExactUnit(unit) = &args[0] {
                        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                            &[unit.magnitude().numer(), unit.magnitude().denom()], &[],
                        )?;
                        let rounded = unit.magnitude().ceil();
                        return ddonirang_core::exact_unit::ExactUnitValue::from_canonical(rounded, unit.dim())
                            .map(Value::ExactUnit).map_err(super::numeric_analysis::exact_unit_error);
                    }
                    if let Value::Integer(_) = &args[0] { return Ok(args[0].clone()); }
                    if let Value::ExactNumber(value) = &args[0] {
                        if value.dim().is_dimensionless() { return self.whole_part(value, BigRational::ceil); }
                    }
                    if let Value::Rational(value) = &args[0] {
                        self.charge_big_number_parts(&[&args[0]])?;
                        let result = value.ratio().ceil().to_integer();
                        return Ok(super::numeric_values::make_integer_value(&result));
                    }
                    let qty = unit_value_from_value(&args[0])?;
                    let value = fixed64_ceil(qty.value)?;
                    Ok(unit_value_to_value(UnitValue {
                        value,
                        dim: qty.dim,
                    }))
                }),
                builtin::반올림 => in_call_arm_frame(|| {
                    self.require_unitless_rounding("반올림", &args)?;
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        return self.round_public_value(&args);
                    }
                    if args.len() != 1 {
                        return Err("반올림은 인자 1개를 받습니다".to_string().into());
                    }
                    if let Value::ExactUnit(unit) = &args[0] {
                        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                            &[unit.magnitude().numer(), unit.magnitude().denom()], &[],
                        )?;
                        let rounded = BigRational::from_integer(
                            ddonirang_numeric::round_scaled_ratio_to_bigint(unit.magnitude(), 1));
                        return ddonirang_core::exact_unit::ExactUnitValue::from_canonical(rounded, unit.dim())
                            .map(Value::ExactUnit).map_err(super::numeric_analysis::exact_unit_error);
                    }
                    if let Value::Integer(_) = &args[0] { return Ok(args[0].clone()); }
                    if let Value::Rational(value) = &args[0] {
                        self.charge_big_number_parts(&[&args[0]])?;
                        let result = ddonirang_numeric::round_scaled_ratio_to_bigint(value.ratio(), 1);
                        return Ok(super::numeric_values::make_integer_value(&result));
                    }
                    let qty = unit_value_from_value(&args[0])?;
                    let value = fixed64_round_even(qty.value)?;
                    Ok(unit_value_to_value(UnitValue {
                        value,
                        dim: qty.dim,
                    }))
                }),
                builtin::합계 => {
                    if args.len() != 1 {
                        return Err("합계는 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("합계는 차림 인자를 받습니다".to_string().into());
                    };
                    // Only the authored sum is addition here. Mean and the
                    // internal total used by Gini have their own semantics.
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && items.iter().filter(|item| super::numeric_analysis::is_offset_temperature(item))
                            .nth(1).is_some()
                    {
                        return Err(super::numeric_analysis::offset_temperature_addition_error());
                    }
                    if items.is_empty() {
                        return Ok(PreparedRuntimeCall::Ready(Value::Fixed64(Fixed64::from_i64(0))));
                    }
                    if items.iter().all(|item| matches!(item, Value::ExactNumber(_))) {
                        let mut total = items[0].clone();
                        self.work_cost.borrow_mut().charge_element_visits(items.len())?;
                        for item in &items[1..] { total = self.eval_exact_numeric_infix("+", &total, item)?; }
                        return Ok(PreparedRuntimeCall::Ready(total));
                    }
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        use crate::numeric_constraint_plan::NumericKind;
                        if collection_numeric_kind == Some(NumericKind::Integer) {
                            let mut total = Value::Fixed64(Fixed64::from_i64(0));
                            for item in items {
                                self.work_cost.borrow_mut().charge_element_visits(1)?;
                                total = self.eval_barunsu_infix("+", &total, item)?;
                            }
                            return Ok(PreparedRuntimeCall::Ready(total));
                        }
                        let exact = match collection_numeric_kind {
                            Some(NumericKind::Rational) => true,
                            Some(_) => false,
                            None => {
                                let mut exact = false;
                                for item in items.iter() {
                                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                                    if matches!(item, Value::Rational(_) | Value::ExactUnit(_)) {
                                        exact = true;
                                        break;
                                    }
                                }
                                exact
                            }
                        };
                        if exact {
                            return self.exact_collection_sum(items).map(PreparedRuntimeCall::Ready);
                        }
                    }
                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                    let sum_operand = |item: &Value| {
                        unit_value_from_value(item).map_err(|error| match item {
                            Value::Formula(formula) if formula.is_degree() =>
                                EvalError::from("도 단위가 든 차림의 합계는 구할 수 없습니다. 도끼리 더할 때는 +를 쓰세요.".to_owned()),
                            _ => error,
                        })
                    };
                    let mut total = sum_operand(&items[0])?;
                    for item in items.iter().skip(1) {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let next = sum_operand(item)?;
                        total = checked_unit_add(total, next)?;
                    }
                    Ok(unit_value_to_value(total))
                }
                builtin::표본분산 | builtin::표준편차 | builtin::상관계수 | builtin::표준편차셈수
                | builtin::상관계수셈수 | builtin::짝자료통계 | builtin::짝자료통계셈수 =>
                    in_call_arm_frame(|| self.eval_t24_statistics(func, &args, t24_plan)),
                builtin::평균 => {
                    if args.len() != 1 {
                        return Err("평균은 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("평균은 차림 인자를 받습니다".to_string().into());
                    };
                    if items.is_empty() {
                        return Ok(PreparedRuntimeCall::Ready(Value::None));
                    }
                    // Exact roots add and divide by the count without rounding.
                    if items.iter().all(|item| matches!(item, Value::ExactNumber(_))) {
                        let mut total = items[0].clone();
                        self.work_cost.borrow_mut().charge_element_visits(items.len())?;
                        for item in &items[1..] { total = self.eval_exact_numeric_infix("+", &total, item)?; }
                        let count = super::numeric_values::make_integer_value(&BigInt::from(items.len()));
                        return self.eval_exact_numeric_infix("/", &total, &count).map(PreparedRuntimeCall::Ready);
                    }
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        use crate::numeric_constraint_plan::NumericKind;
                        let exact = match collection_numeric_kind {
                            Some(NumericKind::Approximate | NumericKind::Binary64) => false,
                            Some(_) => true,
                            None => {
                                let mut exact = true;
                                for item in items.iter() {
                                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                                    // No source type proves that old fixed-point
                                    // fractional values are exact measurements.
                                    if matches!(item, Value::Fixed64(value) if value.frac_part() != 0)
                                        || matches!(item, Value::Unit(_) | Value::Binary64(_))
                                    {
                                        exact = false;
                                        break;
                                    }
                                }
                                exact
                            }
                        };
                        if exact {
                            return self.exact_collection_mean(items).map(PreparedRuntimeCall::Ready);
                        }
                    }
                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                    let mut total = unit_value_from_value(&items[0])?;
                    for item in items.iter().skip(1) {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        let next = unit_value_from_value(item)?;
                        total = checked_unit_add(total, next)?;
                    }
                    let count = Fixed64::from_i64(items.len() as i64);
                    let avg = total.div_scalar(count).map_err(unit_error)?;
                    Ok(unit_value_to_value(avg))
                }
                builtin::지니 | builtin::지니계수 => {
                    if let [Value::List(items)] = args.as_slice() {
                        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                            && items.iter().all(|item| exact_builtin_operand(item, collection_numeric_kind))
                        {
                            return self.exact_gini(items).map(PreparedRuntimeCall::Ready);
                        }
                    }
                    let values = expect_numeric_list_arg(&args, "지니", self.work_cost.as_ref())?;
                    if values.is_empty() {
                        return Ok(PreparedRuntimeCall::Ready(Value::None));
                    }
                    let mut total = Fixed64::ZERO;
                    for value in &values {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        if value.value.raw_i64() < 0 {
                            return Err("지니 입력은 음수가 될 수 없습니다".to_string().into());
                        }
                        total = total.checked_add(value.value)?;
                    }
                    if total.raw_i64() == 0 {
                        return Ok(PreparedRuntimeCall::Ready(Value::Fixed64(Fixed64::ZERO)));
                    }
                    let mut pair_sum = Fixed64::ZERO;
                    for i in 0..values.len() {
                        for j in (i + 1)..values.len() {
                            self.work_cost.borrow_mut().charge_element_visits(2)?;
                            let diff = values[i].value.checked_sub(values[j].value)?;
                            pair_sum = pair_sum.checked_add(fixed64_abs(diff)?)?;
                        }
                    }
                    let count = Fixed64::from_i64(values.len() as i64);
                    let denom = count.checked_mul(total)?;
                    let gini = pair_sum.try_div(denom)?;
                    Ok(Value::Fixed64(gini))
                }
                builtin::분위수 | builtin::백분위수 => {
                    if let Some(value) = self.exact_quantile(&args)? { return Ok(PreparedRuntimeCall::Ready(value)); }
                    let (mut values, p, mode) =
                        expect_quantile_args(&args, self.work_cost.as_ref())?;
                    if values.is_empty() {
                        return Ok(PreparedRuntimeCall::Ready(Value::None));
                    }
                    if values.len() == 1 {
                        return Ok(PreparedRuntimeCall::Ready(unit_value_to_value(values[0])));
                    }
                    sort_metered(
                        &mut values,
                        |a, b| Ok(a.value.raw_i64().cmp(&b.value.raw_i64())),
                        |_, _| self.work_cost.borrow_mut().charge_element_visits(1).map_err(Into::into),
                    )?;
                    match mode {
                        PercentileMode::Linear => {
                            let max_index = Fixed64::from_i64((values.len() - 1) as i64);
                            let pos = p.checked_mul(max_index)?;
                            let low = fixed64_floor(pos);
                            let high = fixed64_ceil(pos)?;
                            let low_idx = fixed64_to_nonnegative_index(low)?;
                            let high_idx = fixed64_to_nonnegative_index(high)?;
                            if low_idx >= values.len() || high_idx >= values.len() {
                                return Err("분위수 인덱스가 범위를 벗어났습니다"
                                    .to_string()
                                    .into());
                            }
                            if low_idx == high_idx {
                                return Ok(PreparedRuntimeCall::Ready(unit_value_to_value(values[low_idx])));
                            }
                            let frac = pos.checked_sub(low)?;
                            let base = values[low_idx];
                            let next = values[high_idx];
                            let delta = next.value.checked_sub(base.value)?;
                            let step = delta.checked_mul(frac)?;
                            let interpolated = UnitValue {
                                value: base.value.checked_add(step)?,
                                dim: base.dim,
                            };
                            Ok(unit_value_to_value(interpolated))
                        }
                        PercentileMode::NearestRank => {
                            let idx = nearest_rank_index(p, values.len())?;
                            Ok(unit_value_to_value(values[idx]))
                        }
                    }
                }
                builtin::적분_오일러 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("적분.오일러는 인자 3개를 받습니다".to_string().into());
                    }
                    let value = unit_value_from_value(&args[0])?;
                    let rate = unit_value_from_value(&args[1])?;
                    let dt = unit_value_from_value(&args[2])?;
                    let delta = checked_unit_mul(rate, dt)?;
                    let out = checked_unit_add(value, delta)?;
                    Ok(unit_value_to_value(out))
                }),
                builtin::적분_반암시적오일러 => in_call_arm_frame(|| {
                    if args.len() != 4 {
                        return Err("적분.반암시적오일러는 인자 4개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let position = unit_value_from_value(&args[0])?;
                    let velocity = unit_value_from_value(&args[1])?;
                    let acceleration = unit_value_from_value(&args[2])?;
                    let dt = unit_value_from_value(&args[3])?;
                    let next_velocity = checked_unit_add(velocity, checked_unit_mul(acceleration, dt)?)?;
                    let next_position = checked_unit_add(position, checked_unit_mul(next_velocity, dt)?)?;
                    Ok(Value::List(vec![
                        unit_value_to_value(next_position),
                        unit_value_to_value(next_velocity),
                    ]))
                }),
                builtin::적분_속도베를레 => in_call_arm_frame(|| {
                    if args.len() != 5 {
                        return Err("적분.속도베를레는 인자 5개를 받습니다".to_string().into());
                    }
                    let position = unit_value_from_value(&args[0])?;
                    let velocity = unit_value_from_value(&args[1])?;
                    let acceleration = unit_value_from_value(&args[2])?;
                    let next_acceleration = unit_value_from_value(&args[3])?;
                    let dt = unit_value_from_value(&args[4])?;
                    ensure_same_unit_dim(&acceleration, &next_acceleration)?;
                    let half_dt = UnitValue {
                        value: dt.value.try_div(Fixed64::from_i64(2))?,
                        dim: dt.dim,
                    };
                    let half_velocity = checked_unit_add(velocity, checked_unit_mul(acceleration, half_dt)?)?;
                    let next_position = checked_unit_add(position, checked_unit_mul(half_velocity, dt)?)?;
                    let next_velocity = checked_unit_add(half_velocity, checked_unit_mul(next_acceleration, half_dt)?)?;
                    Ok(Value::List(vec![
                        unit_value_to_value(next_position),
                        unit_value_to_value(next_velocity),
                    ]))
                }),
                builtin::보간_선형 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("보간.선형은 인자 3개를 받습니다".to_string().into());
                    }
                    if let Some(value) = self.exact_linear_interpolation(&args)? { return Ok(value); }
                    let start = unit_value_from_value(&args[0])?;
                    let end = unit_value_from_value(&args[1])?;
                    let t = unit_value_from_value(&args[2])?;
                    if !t.is_dimensionless() {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: t.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    let delta = checked_unit_sub(end, start)?;
                    let out = checked_unit_add(start, checked_unit_mul(delta, t)?)?;
                    Ok(unit_value_to_value(out))
                }),
                builtin::보간_계단 => in_call_arm_frame(|| {
                    if args.len() != 4 {
                        return Err("보간.계단은 인자 4개를 받습니다".to_string().into());
                    }
                    if let Some(value) = self.exact_step_interpolation(&args)? { return Ok(value); }
                    let start = unit_value_from_value(&args[0])?;
                    let end = unit_value_from_value(&args[1])?;
                    if start.dim != end.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: start.dim,
                            right: end.dim,
                        }));
                    }
                    let t = unit_value_from_value(&args[2])?;
                    if !t.is_dimensionless() {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: t.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    let threshold = unit_value_from_value(&args[3])?;
                    if !threshold.is_dimensionless() {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: threshold.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    if t.value < threshold.value {
                        Ok(unit_value_to_value(start))
                    } else {
                        Ok(unit_value_to_value(end))
                    }
                }),
                builtin::필터_이동평균 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("필터.이동평균은 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::List(window) = &args[0] else {
                        return Err("필터.이동평균 첫 인자는 차림이어야 합니다"
                            .to_string()
                            .into());
                    };
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && window.iter().chain(std::iter::once(&args[1]))
                        .all(|item| exact_builtin_operand(item, collection_numeric_kind))
                    {
                        let mut next_window = window.to_vec();
                        next_window.push(args[1].clone());
                        let mean = self.exact_collection_mean(&next_window)?;
                        return Ok(Value::List(vec![Value::List(next_window), mean]));
                    }
                    let next = unit_value_from_value(&args[1])?;
                    let mut next_window = Vec::with_capacity(window.len() + 1);
                    let mut total = next.value;
                    for item in window {
                        let value = unit_value_from_value(item)?;
                        if value.dim != next.dim {
                            return Err(unit_error(UnitError::DimensionMismatch {
                                left: next.dim,
                                right: value.dim,
                            }));
                        }
                        total = total.checked_add(value.value)?;
                        next_window.push(unit_value_to_value(value));
                    }
                    next_window.push(unit_value_to_value(next));
                    let count = Fixed64::from_i64(next_window.len() as i64);
                    let avg = total
                        .try_div(count)
                        .map_err(|_| "필터.이동평균 계산 중 0으로 나눌 수 없습니다".to_string())?;
                    Ok(Value::List(vec![
                        Value::List(next_window),
                        unit_value_to_value(UnitValue {
                            value: avg,
                            dim: next.dim,
                        }),
                    ]))
                }),
                builtin::필터_지수평활 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("필터.지수평활은 인자 3개를 받습니다".to_string().into());
                    }
                    if collection_numeric_kind.is_some() {
                        let [prev, next, alpha] = args.as_slice() else { unreachable!("three arguments were checked") };
                        let zero = super::numeric_values::make_integer_value(&BigInt::from(0));
                        let one = super::numeric_values::make_integer_value(&BigInt::from(1));
                        if matches!(self.eval_exact_numeric_infix("<", alpha, &zero)?, Value::Bool(true))
                            || matches!(self.eval_exact_numeric_infix("<", &one, alpha)?, Value::Bool(true))
                        {
                            return Err("필터.지수평활 alpha는 0..1 범위여야 합니다".to_string().into());
                        }
                        let difference = self.eval_exact_numeric_infix("-", next, prev)?;
                        let change = self.eval_exact_numeric_infix("*", &difference, alpha)?;
                        return self.eval_exact_numeric_infix("+", prev, &change);
                    }
                    let prev = unit_value_from_value(&args[0])?;
                    let next = unit_value_from_value(&args[1])?;
                    if prev.dim != next.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: prev.dim,
                            right: next.dim,
                        }));
                    }
                    let alpha = unit_value_from_value(&args[2])?;
                    if !alpha.is_dimensionless() {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: alpha.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    if alpha.value.raw_i64() < 0 || alpha.value.raw_i64() > Fixed64::ONE.raw_i64() {
                        return Err("필터.지수평활 alpha는 0..1 범위여야 합니다"
                            .to_string()
                            .into());
                    }
                    let out = prev.value.checked_weighted_blend(next.value, alpha.value)?;
                    Ok(unit_value_to_value(UnitValue {
                        value: out,
                        dim: prev.dim,
                    }))
                }),
                builtin::미분_중앙차분 => in_call_arm_frame(|| {
                    // Exact numbers are used as they are below. These are only
                    // the checks and the approximate route.
                    let mut fixed = std::borrow::Cow::Borrowed(args.as_slice());
                    if args.iter().any(|value| matches!(value, Value::Integer(_) | Value::Rational(_))) {
                        for value in fixed.to_mut() { narrow_exact(value)?; }
                    }
                    let (formula, var_name, point, step) =
                        expect_numeric_derivative_args(&fixed, "미분.중앙차분")?;
                    let prepared = prepare_numeric_formula(&formula, &var_name, "미분.중앙차분")?;
                    if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && point.dim.is_dimensionless() && step.dim.is_dimensionless()
                        && args[2..].iter().all(|item| exact_builtin_operand(item, collection_numeric_kind))
                        && super::formula_values::expression_arithmetic(&prepared.parsed.expr)
                            != super::formula_values::FormulaArithmetic::Other
                    {
                        return self.exact_central_difference(&prepared, &args[2], &args[3]);
                    }
                    let (richardson_value, richardson_error, y_dim) =
                        crate::fixed_trapezoid::central_difference(
                            &CheckedNumericalArithmetic, point.value, step.value,
                            |value| {
                                let x = UnitValue { value, dim: point.dim };
                                let y = eval_numeric_formula_at_metered(
                                    &prepared, x, "미분.중앙차분", &self.work_cost,
                                )?;
                                Ok((y.value, y.dim))
                            },
                            |left, right| unit_error(UnitError::DimensionMismatch { left, right }),
                        )?;
                    let diff_dim = y_dim.sub(step.dim);
                    Ok(Value::List(vec![
                        unit_value_to_value(UnitValue {
                            value: richardson_value,
                            dim: diff_dim,
                        }),
                        unit_value_to_value(UnitValue {
                            value: richardson_error,
                            dim: diff_dim,
                        }),
                        Value::String("중앙차분".to_string()),
                    ]))
                }),
                builtin::적분_사다리꼴 => in_call_arm_frame(|| {
                    let (formula, var_name, start, end, step) =
                        expect_numeric_integral_args(&args, "적분.사다리꼴")?;
                    let prepared = prepare_numeric_formula(&formula, &var_name, "적분.사다리꼴")?;
                    let (lower, upper, sign) = if end.value < start.value {
                        (end, start, -1_i64)
                    } else {
                        (start, end, 1_i64)
                    };
                    let interval = upper.value.checked_sub(lower.value)?;
                    let n_est = interval.try_div(step.value)?;
                    let mut n = fixed64_to_nonnegative_index(fixed64_ceil(n_est)?)?;
                    if n == 0 {
                        n = 1;
                    }
                    let coarse =
                        numeric_trapezoid_integral(&prepared, lower, upper, n, &self.work_cost)?;
                    let refined = numeric_trapezoid_integral(
                        &prepared,
                        lower,
                        upper,
                        n.saturating_mul(2).max(2),
                        &self.work_cost,
                    )?;
                    if coarse.dim != refined.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: coarse.dim,
                            right: refined.dim,
                        }));
                    }
                    let (richardson_value, richardson_error) =
                        crate::fixed_trapezoid::refine_second_order(
                            &CheckedNumericalArithmetic, refined.value, coarse.value,
                        )?;
                    let mut approx = refined;
                    approx.value = richardson_value;
                    if sign < 0 {
                        approx.value = Fixed64::ZERO.checked_sub(approx.value)?;
                    }
                    let err = UnitValue {
                        value: richardson_error,
                        dim: coarse.dim,
                    };
                    Ok(Value::List(vec![
                        unit_value_to_value(approx),
                        unit_value_to_value(err),
                        Value::String("사다리꼴".to_string()),
                    ]))
                }),
                builtin::수치해_이분법 => in_call_arm_frame(|| {
                    let (formula, var_name, lower, upper, iterations) =
                        expect_numeric_bisection_args(&args, "수치해.이분법")?;
                    let prepared = prepare_numeric_formula(&formula, &var_name, "수치해.이분법")?;
                    let (root, residual, used_iterations) = numeric_bisection_root(
                        &prepared,
                        lower,
                        upper,
                        iterations,
                        &self.work_cost,
                    )?;
                    Ok(Value::List(vec![
                        unit_value_to_value(root),
                        unit_value_to_value(residual),
                        unit_value_to_value(UnitValue {
                            value: Fixed64::from_i64(used_iterations as i64),
                            dim: UnitDim::NONE,
                        }),
                        Value::String("이분법".to_string()),
                    ]))
                }),
                builtin::선형부등식_풀기 => in_call_arm_frame(|| eval_linear_inequality_solve(&args, &self.work_cost)),
                builtin::ABS => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("절댓값은 인자 1개를 받습니다".to_string().into());
                    }
                    if let Some(value) = self.exact_absolute(&args[0])? { return Ok(value); }
                    let qty = unit_value_from_value(&args[0])?;
                    let value = fixed64_abs(qty.value)?;
                    Ok(unit_value_to_value(UnitValue {
                        value,
                        dim: qty.dim,
                    }))
                }),
                builtin::MIN | builtin::MAX => in_call_arm_frame(|| {
                    match args.as_slice() {
                        [Value::List(items)] => {
                            let Some((first, rest)) = items.split_first() else {
                                return Err(EvalError::Lifecycle {
                                    code: "E_EMPTY_COLLECTION",
                                    message: format!("빈 차림에는 {func}{particle} 없습니다. 수를 하나 이상 담아 주세요.",
                                        particle = ddonirang_lang::name_particle(&func, "이")),
                                });
                            };
                            self.work_cost.borrow_mut().charge_element_visits(items.len())?;
                            let mut best = first.clone();
                            if rest.is_empty() {
                                return self.ordered_extremum(func, first, first);
                            }
                            for item in rest {
                                best = self.ordered_extremum(func, &best, item)?;
                            }
                            Ok(best)
                        }
                        [left, right] => self.ordered_extremum(func, left, right),
                        _ => Err(format!("{func}{particle} 차림 하나 또는 수 두 개를 받습니다",
                            particle = ddonirang_lang::name_particle(&func, "은")).into()),
                    }
                }),
                builtin::CLAMP => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("범위에맞추기는 인자 3개를 받습니다".to_string().into());
                    }
                    if let Some(value) = self.ordered_number_selection(builtin::CLAMP, &args)? { return Ok(value); }
                    let value = unit_value_from_value(&args[0])?;
                    let min = unit_value_from_value(&args[1])?;
                    let max = unit_value_from_value(&args[2])?;
                    if value.dim != min.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: value.dim,
                            right: min.dim,
                        }));
                    }
                    if value.dim != max.dim {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: value.dim,
                            right: max.dim,
                        }));
                    }
                    if min.value > max.value { return Err(super::numeric_values::reversed_clamp_bounds()); }
                    let clamped = if value.value < min.value {
                        min
                    } else if value.value > max.value {
                        max
                    } else {
                        value
                    };
                    Ok(unit_value_to_value(clamped))
                }),
                builtin::SQRT => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("제곱근은 인자 1개를 받습니다".to_string().into());
                    }
                    // `수` stays `수`; a whole number written without that kind is exact.
                    let fixed = matches!(&args[0], Value::Fixed64(input) if input.frac_part() != 0
                        || collection_numeric_kind.is_some_and(|kind| kind != crate::numeric_constraint_plan::NumericKind::Integer));
                    if let Value::Binary64(input) = &args[0] {
                        let ratio = input.exact_ratio();
                        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                            &[ratio.numer(), ratio.denom()], &[],
                        )?;
                        return input.sqrt().map(Value::Binary64).map_err(EvalError::Binary64Arithmetic);
                    }
                    if !fixed && matches!(&args[0], Value::Fixed64(_) | Value::Integer(_) | Value::Rational(_) | Value::ExactUnit(_) | Value::ExactNumber(_)) {
                        return self.evaluate_exact_root(&args[0]);
                    }
                    let qty = unit_value_from_value(&args[0])?;
                    if qty.value.raw_i64() < 0 {
                        return Err("음수의 제곱근은 지원하지 않습니다".to_string().into());
                    }
                    let Some(dim) = qty.dim.sqrt() else {
                        return Err("제곱근은 짝수 차원만 지원합니다".to_string().into());
                    };
                    let Some(value) = fixed64_sqrt(qty.value) else {
                        return Err("제곱근 계산 실패".to_string().into());
                    };
                    Ok(unit_value_to_value(UnitValue { value, dim }))
                }),
                builtin::SIN | builtin::COS | builtin::TAN => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err(format!("{}{particle} 인자 1개를 받습니다", func,
                            particle = ddonirang_lang::name_particle(&func, "는")).into());
                    }
                    if let Some(value) = self.degree_trig(func, &args[0])? { return Ok(value); }
                    if let Value::Binary64(input) = args[0] {
                        let operation = match func {
                            builtin::SIN => "sin",
                            builtin::COS => "cos",
                            _ => "tan",
                        };
                        return super::numeric_values::binary64_transcendental(operation, input).map(Value::Binary64);
                    }
                    if matches!(func, builtin::SIN | builtin::COS)
                        && matches!(&args[0], Value::ExactUnit(_) | Value::Rational(_))
                    {
                        return Err(EvalError::Lifecycle { code: "E_TYPE_MISMATCH",
                            message: format!("{func}에는 셈수가 필요합니다. 정확한 값은 (값 셈수로)로 바꿔 주세요.") });
                    }
                    let qty = trigonometric_input(func, &args, 0)?;
                    if !(qty.is_dimensionless() || qty.dim == UnitDim::ANGLE) {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: qty.dim,
                            right: UnitDim::ANGLE,
                        }));
                    }
                    let angle = fixed64_to_f64(qty.value);
                    let out = match func {
                        builtin::SIN => libm::sin(angle),
                        builtin::COS => libm::cos(angle),
                        _ => libm::tan(angle),
                    };
                    Ok(Value::Fixed64(fixed64_from_host_f64_checked(out)?))
                }),
                builtin::ASIN | builtin::ACOS | builtin::ATAN => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err(format!("{}{particle} 인자 1개를 받습니다", func,
                            particle = ddonirang_lang::name_particle(&func, "는")).into());
                    }
                    if let Value::Binary64(input) = args[0] {
                        let operation = match func { builtin::ASIN => "asin", builtin::ACOS => "acos", _ => "atan" };
                        return super::numeric_values::binary64_transcendental(operation, input).map(Value::Binary64);
                    }
                    let qty = trigonometric_input(func, &args, 0)?;
                    if !qty.is_dimensionless() {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: qty.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    let val = fixed64_to_f64(qty.value);
                    let out = match func {
                        builtin::ASIN => libm::asin(val),
                        builtin::ACOS => libm::acos(val),
                        _ => libm::atan(val),
                    };
                    Ok(Value::Fixed64(fixed64_from_host_f64_checked(out)?))
                }),
                builtin::ATAN2 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("방향각는 인자 2개를 받습니다".to_string().into());
                    }
                    if let [Value::Binary64(y), Value::Binary64(x)] = args.as_slice() {
                        if y.dim() != x.dim() {
                            return Err(unit_error(UnitError::DimensionMismatch { left:y.dim(), right:x.dim() }));
                        }
                        let out = libm::atan2(f64::from_bits(y.bits()), f64::from_bits(x.bits()));
                        return ddonirang_core::binary64::Binary64Value::from_bits(out.to_bits(), UnitDim::NONE)
                            .map(Value::Binary64).map_err(|_| EvalError::Binary64Arithmetic(ddonirang_core::binary64::Binary64ArithmeticError::Overflow));
                    }
                    let y = trigonometric_input(func, &args, 0)?;
                    let x = trigonometric_input(func, &args, 1)?;
                    let out = libm::atan2(fixed64_to_f64(y.value), fixed64_to_f64(x.value));
                    Ok(Value::Fixed64(fixed64_from_host_f64_checked(out)?))
                }),
                builtin::POWI | builtin::제곱 => {
                    let square_exponent = fixed_value(2);
                    let (base, exponent) = match (func, args.as_slice()) {
                        (builtin::제곱, [base]) => (base, &square_exponent),
                        (builtin::POWI, [base, exponent]) => (base, exponent),
                        (builtin::제곱, _) => return Err("제곱은 인자 1개를 받습니다".to_owned().into()),
                        _ => return Err("거듭제곱은 인자 2개를 받습니다".to_owned().into()),
                    };
                    if matches!(base, Value::ExactNumber(_)) {
                        if !matches!(exponent, Value::Fixed64(_)) && !is_exact_numeric_family_value(exponent) {
                            return Err("거듭제곱은 정수 지수만 지원합니다".to_owned().into());
                        }
                        let exponent = value_to_i64_strict(exponent)?;
                        return self.eval_exact_number_power(base, exponent).map(PreparedRuntimeCall::Ready);
                    }
                    if numeric_pack_kind(base) == Some(NUMERIC_KIND_RATIONAL) {
                        let exact = exact_numeric_from_value(base)?.expect("registered rational value");
                        if !matches!(exponent, Value::Fixed64(_) | Value::Unit(_))
                            && !is_exact_numeric_family_value(exponent)
                        {
                            return Err("거듭제곱은 정수 지수만 지원합니다".to_owned().into());
                        }
                        let exponent = value_to_i64_strict(exponent)?;
                        let result = self.eval_exact_rational_power(exact.value, exponent)?;
                        return Ok(PreparedRuntimeCall::Ready(make_rational_pack_from_big_rational(&result)));
                    }
                    if numeric_pack_kind(base) == Some(NUMERIC_KIND_FACTOR) {
                        let Some(base) = exact_numeric_from_value(base)? else {
                            return Err("곱수 값이 필요합니다".to_string().into());
                        };
                        if !base.is_integer() {
                            return Err("곱수 거듭제곱은 정수 값만 지원합니다".to_string().into());
                        }
                        let exp = value_to_i64_strict(exponent)?;
                        if base.value.is_zero() && exp == 0 {
                            return Err("0의 0제곱은 정의되지 않습니다".to_owned().into());
                        }
                        if exp < 0 {
                            return Err("곱수 거듭제곱은 음수 지수를 지원하지 않습니다"
                                .to_string()
                                .into());
                        }
                        let exp = u32::try_from(exp).map_err(|_| "거듭제곱의 지수가 너무 큽니다".to_string())?;
                        let raw = base.value.to_integer().pow(exp);
                        let (value, status) =
                            make_factor_value(&make_integer_value(&raw))?;
                        self.note_factor_route_from_value(&value);
                        if status == FACTOR_DECOMP_STATUS_DEFERRED {
                            self.emit_factor_decomposition_deferred_diag(&value, source_span);
                        }
                        return Ok(PreparedRuntimeCall::Ready(value));
                    }
                    let base = unit_value_from_value(base)?;
                    let exp = unit_value_from_value(exponent)?;
                    if !exp.is_dimensionless() {
                        return Err(unit_error(UnitError::DimensionMismatch {
                            left: exp.dim,
                            right: UnitDim::NONE,
                        }));
                    }
                    if exp.value.frac_part() != 0 {
                        return Err("거듭제곱은 정수 지수만 지원합니다".to_string().into());
                    }
                    if base.value.raw_i64() == 0 && exp.value.raw_i64() == 0 {
                        return Err("0의 0제곱은 정의되지 않습니다".to_owned().into());
                    }
                    let exponent = exp.value.int_part();
                    if base.is_dimensionless() && base.value.frac_part() == 0 {
                        let integer = BigRational::from_integer(BigInt::from(base.value.int_part()));
                        let result = self.eval_exact_rational_power(integer, exponent)?;
                        let scaled = result.numer() << Fixed64::FRAC_BITS;
                        if (&scaled % result.denom()).is_zero() {
                            if let Some(raw) = (&scaled / result.denom()).to_i64() {
                                return Ok(PreparedRuntimeCall::Ready(Value::Fixed64(Fixed64::from_raw_i64(raw))));
                            }
                        }
                        return Ok(PreparedRuntimeCall::Ready(if result.is_integer() {
                            make_integer_value(&result.to_integer())
                        } else {
                            make_rational_pack_from_big_rational(&result)
                        }));
                    }
                    let value = unit_powi(base, exponent)?;
                    Ok(unit_value_to_value(value))
                }
                builtin::글로 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("글로는 인자 1개를 받습니다".to_string().into());
                    }
                    Ok(Value::String(super::value_bridge::value_to_readable_text(&args[0])))
                }),
                builtin::자원 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("자원은 인자 1개를 받습니다".to_string().into());
                    }
                    match &args[0] {
                        Value::String(path) => {
                            Ok(Value::ResourceHandle(ResourceHandle::from_path(path)))
                        }
                        Value::ResourceHandle(handle) => Ok(Value::ResourceHandle(*handle)),
                        _ => Err("자원은 글 인자를 받습니다".to_string().into()),
                    }
                }),
                builtin::결정난수_만들기 | builtin::결정난수_범위정수 | builtin::결정난수_참거짓 | builtin::결정난수_하나뽑기 | builtin::결정난수_섞기 | builtin::결정난수_눈금값 => in_call_arm_frame(|| self.deterministic_random(func, &args)),
                builtin::씨에스브이_읽기 => in_call_arm_frame(|| data_text::data_text_result(
                    ddonirang_lang::sum_owner::CSV_READ_RESULT, self.read_csv(&args))),
                builtin::씨에스브이_쓰기 => in_call_arm_frame(|| data_text::data_text_result("글", self.write_csv(&args))),
                builtin::제이슨_읽기 => in_call_arm_frame(|| {
                    let [_, Value::String(value_type)] = args.as_slice() else {
                        return Err("E_DATA_TEXT_TYPE: 제이슨.읽기에 받을 씨가 필요합니다".to_owned().into());
                    };
                    data_text::data_text_result(value_type, self.read_json(&args))
                }),
                builtin::제이슨_쓰기 => in_call_arm_frame(|| data_text::data_text_result("글", self.write_json(&args))),
                builtin::자료_열기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("E_DATASET_OPEN_ARITY: 자료.열기는 자원핸들 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let handle = match args.first() {
                        Some(Value::ResourceHandle(handle)) => *handle,
                        _ => {
                            return Err(
                                "E_DATASET_OPEN_TYPE: 자료.열기는 검증된 자원핸들만 받습니다"
                                    .to_string()
                                    .into(),
                            )
                        }
                    };
                    if let Some(registry) = self.project_asset_registry {
                        if registry.is_project_text_only() {
                            let text = registry.read_project_text(handle).map_err(EvalError::from)?;
                            self.work_cost.borrow_mut().charge_canonical_utf8_bytes(text)?;
                            return Ok(Value::String(text.to_owned()));
                        }
                    }
                    let opened = match self.project_asset_registry {
                        Some(registry) => registry.open_sealed_dataset(handle),
                        None => gate0_registry::open_sealed_dataset(handle),
                    }
                    .map_err(EvalError::from)?;
                    Ok(sealed_dataset_runtime_value(&opened))
                }),
                builtin::입력키 | builtin::입력키_질문 | builtin::입력키_감탄 => {
                    if !args.is_empty() {
                        return Err(format!("{func}{particle} 인자를 받지 않습니다", particle = ddonirang_lang::name_particle(&func, "는")).into());
                    }
                    let name = ["샘.입력키", "입력상태.입력키", "입력키"]
                        .into_iter()
                        .find_map(|name| match self.get_resource(name) {
                            Some(Value::String(ref value)) if !value.is_empty() => Some(value.clone()),
                            _ => None,
                        });
                    let name = name.or_else(|| {
                        crate::input_tape::KEY_REGISTRY_KEYS.into_iter()
                            .find(|key| {
                                [format!("샘.키보드.눌림.{key}"), format!("입력상태.키_눌림.{key}")]
                                    .into_iter().any(|path| match self.get_resource(&path) {
                                        Some(Value::Bool(value)) => value,
                                        Some(Value::Fixed64(value)) => value != Fixed64::ZERO,
                                        Some(Value::Unit(value)) => value.value != Fixed64::ZERO,
                                        _ => false,
                                    })
                            })
                            .map(str::to_owned)
                    });
                    match (name, func) {
                        (Some(name), _) => Ok(Value::String(name)),
                        (None, "입력키?") => Ok(Value::None),
                        (None, "입력키!") => Err(EvalError::InputKeyMissing { original_span: None }),
                        (None, _) => Ok(Value::String(String::new())),
                    }
                }
                builtin::눌렸나 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("눌렸나는 인자 1개를 받습니다".to_string().into());
                    }
                    let key = pollable_key(&args[0], self.program.program.source_epoch)?;
                    Ok(space_state(&key, self.program.program.source_epoch, self.input.keys_pressed)
                        .unwrap_or_else(|| input_pressed(&self.input, &key)))
                }),
                builtin::막눌렸나 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("막눌렸나는 인자 1개를 받습니다".to_string().into());
                    }
                    let key = pollable_key(&args[0], self.program.program.source_epoch)?;
                    let edge = self.control_pressed.unwrap_or(self.input.keys_pressed & !self.input.prev_keys_pressed);
                    if let Some(value) = space_state(&key, self.program.program.source_epoch, edge) {
                        return Ok(value);
                    }
                    Ok(match self.control_pressed {
                        Some(pressed) => input_pressed(&InputState::new(pressed, 0), &key),
                        None => input_just_pressed(&self.input, &key),
                    })
                }),
                builtin::입력사상_만들기 => {
                    if self.logical_input.is_some() && !args.is_empty() {
                        return Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 키 사상은 호스트에서 결속합니다".to_string().into());
                    }
                    if args.is_empty() {
                        return Ok(PreparedRuntimeCall::Ready(make_std_input_map(BTreeMap::new())));
                    }
                    if args.len() != 1 {
                        return Err("입력사상.만들기는 인자 0개 또는 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let Value::Pack(fields) = &args[0] else {
                        return Err("입력사상.만들기는 묶음 인자를 받습니다".to_string().into());
                    };
                    Ok(make_std_input_map(fields.clone()))
                }
                builtin::입력사상_방향 => in_call_arm_frame(|| {
                    if self.logical_input.is_some() {
                        return Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 방향 키 사상 대신 결속된 행동을 조회하세요".to_string().into());
                    }
                    if args.len() != 1 {
                        return Err("입력사상.방향은 인자 1개를 받습니다".to_string().into());
                    }
                    let map = std_input_map_fields(&args[0])?;
                    let left = input_map_action_pressed(&self.input, &map, "왼쪽") as i64;
                    let right = input_map_action_pressed(&self.input, &map, "오른쪽") as i64;
                    let up = input_map_action_pressed(&self.input, &map, "위") as i64;
                    let down = input_map_action_pressed(&self.input, &map, "아래") as i64;
                    Ok(Value::List(vec![
                        fixed_value(right - left),
                        fixed_value(down - up),
                    ]))
                }),
                builtin::입력사상_동작 => {
                    if args.len() != 2 {
                        return Err("입력사상.동작은 인자 2개를 받습니다".to_string().into());
                    }
                    let map = std_input_map_fields(&args[0])?;
                    let action = value_to_string(&args[1]);
                    if let Some(input) = &self.logical_input {
                        if map.keys().any(|key| key != "__kind") {
                            return Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 논리 조회에 키 사상을 넘길 수 없습니다".to_string().into());
                        }
                        self.input_reads.borrow_mut().insert(format!("logical.held:{action}"));
                        return input.is_held(&action).map(Value::Bool)
                            .map(PreparedRuntimeCall::Ready).map_err(|_| "E_LOGICAL_INPUT_CHANNEL: 입력 계약에 없는 조작 채널입니다".to_string().into());
                    }
                    Ok(Value::Bool(input_map_action_pressed(
                        &self.input,
                        &map,
                        &action,
                    )))
                }
                builtin::입력사상_알림결속 => {
                    if self.logical_input.is_none() {
                        return Err("E_LOGICAL_INPUT_PROFILE_REQUIRED: 알림 결속에는 논리 입력 프로필이 필요합니다".to_string().into());
                    }
                    if args.len()!=3 || args.iter().any(|value|!matches!(value,Value::String(_))) {
                        return Err("E_LOGICAL_REACTION_BINDING: 채널·알림씨·받는이 이름을 글로 명시하세요".to_string().into());
                    }
                    if !self.root_program_active {return Err("E_LOGICAL_REACTION_BINDING: 알림 결속은 최상위에서만 선언합니다".to_string().into());}
                    let direct = self.program.root_stmts.iter().any(|stmt| {
                        let Stmt::Expr {expr,..}=stmt else {return false};
                        matches!(&expr.kind, ExprKind::Call {func,..} if func==builtin::입력사상_알림결속)
                            && source_span.is_some() && self.source_span_for_expr(expr)==source_span
                    });
                    if !direct {return Err("E_LOGICAL_REACTION_BINDING: 알림 결속은 최상위의 직접 선언이어야 합니다".to_string().into());}
                    Ok(Value::None)
                }
                builtin::누른키들 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("누른키들은 인자 없이 해당 마디의 새 누름만 읽습니다".to_string().into());
                    }
                    let input = self.logical_input.as_ref().ok_or_else(||
                        EvalError::from("E_LOGICAL_INPUT_PROFILE_REQUIRED: 누른키들에는 논리 입력 프로필이 필요합니다".to_string()))?;
                    self.input_reads.borrow_mut().insert("logical.events".into());
                    self.work_cost.borrow_mut().charge_element_visits(input.events().len())?;
                    let keys = input.events().iter()
                        .filter(|event| matches!(event.kind, ddonirang_core::input::LogicalInputEventKind::Press))
                        .map(|event| Value::String(event.channel.clone()))
                        .collect();
                    Ok(Value::List(keys))
                }),
                builtin::입력사상_사건들 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("입력사상.사건들은 인자 없이 해당 마디의 사건을 읽습니다".to_string().into());
                    }
                    let input = self.logical_input.as_ref().ok_or_else(||
                        EvalError::from("E_LOGICAL_INPUT_PROFILE_REQUIRED: 사건 조회에는 논리 입력 프로필이 필요합니다".to_string()))?;
                    self.input_reads.borrow_mut().insert("logical.events".into());
                    self.work_cost.borrow_mut().charge_element_visits(input.events().len())?;
                    let mut values = Vec::with_capacity(input.events().len());
                    for event in input.events() {
                        let kind = match event.kind {
                            ddonirang_core::input::LogicalInputEventKind::Press => "누름",
                            ddonirang_core::input::LogicalInputEventKind::Repeat => "반복",
                            ddonirang_core::input::LogicalInputEventKind::Release => "뗌",
                            ddonirang_core::input::LogicalInputEventKind::Number(..) => "수",
                            ddonirang_core::input::LogicalInputEventKind::Coordinate(..) => "좌표",
                            _ => return Err("E_LOGICAL_INPUT_TEXT_UNSUPPORTED: 알파2는 글자 입력을 지원하지 않습니다".to_string().into()),
                        };
                        let ordinal = i64::try_from(event.receive_ordinal).map_err(|_|
                            EvalError::from("E_LOGICAL_INPUT_ORDER: 사건 순서가 범위를 넘었습니다".to_string()))?;
                        let mut fields = BTreeMap::from([
                            ("채널".into(), Value::String(event.channel.clone())),
                            ("종류".into(), Value::String(kind.into())),
                            ("순서".into(), fixed_value(ordinal)),
                        ]);
                        match &event.kind {
                            ddonirang_core::input::LogicalInputEventKind::Number(raw,phase) => {
                                fields.insert("수값".into(), Value::Fixed64(Fixed64::from_raw_i64(*raw)));
                                fields.insert("단계".into(), Value::String(manipulation_phase_text(*phase).into()));
                            }
                            ddonirang_core::input::LogicalInputEventKind::Coordinate(raw,phase) => {
                                fields.insert("좌표값".into(), Value::List(raw.iter().map(|value|
                                    Value::Fixed64(Fixed64::from_raw_i64(*value))).collect()));
                                fields.insert("단계".into(), Value::String(manipulation_phase_text(*phase).into()));
                            }
                            _ => {}
                        }
                        values.push(Value::Pack(fields));
                    }
                    Ok(Value::List(values))
                }),
                builtin::무작위 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("무작위는 인자 0개를 받습니다".to_string().into());
                    }
                    Ok(Value::Fixed64(self.next_rng_fixed64()))
                }),
                builtin::무작위정수 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("무작위정수는 인자 2개를 받습니다".to_string().into());
                    }
                    let min = value_to_i64(&args[0])?;
                    let max = value_to_i64(&args[1])?;
                    if min > max {
                        return Err("무작위정수의 최소/최대가 올바르지 않습니다"
                            .to_string()
                            .into());
                    }
                    let range = (i128::from(max) - i128::from(min) + 1) as u128;
                    let offset = (u128::from(self.next_rng_u64()) % range) as i128;
                    let value = i128::from(min) + offset;
                    Ok(make_integer_value(&BigInt::from(value)))
                }),
                builtin::무작위선택 => {
                    if args.len() != 1 {
                        return Err("무작위선택은 인자 1개를 받습니다".to_string().into());
                    }
                    let Value::List(items) = &args[0] else {
                        return Err("무작위선택은 차림 인자를 받습니다".to_string().into());
                    };
                    if items.is_empty() {
                        return Ok(PreparedRuntimeCall::Ready(Value::None));
                    }
                    let idx = (self.next_rng_u64() % items.len() as u64) as usize;
                    Ok(items[idx].clone())
                }
                builtin::무작위가방_만들기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("무작위가방.만들기는 인자 2개를 받습니다".to_string().into());
                    }
                    let seed = value_to_i64(&args[0])? as u64;
                    let Value::List(candidates) = &args[1] else {
                        return Err("무작위가방.만들기는 후보 차림을 받습니다"
                            .to_string()
                            .into());
                    };
                    if candidates.is_empty() {
                        return Err("무작위가방 후보들은 비어 있을 수 없습니다"
                            .to_string()
                            .into());
                    }
                    Ok(make_std_random_bag(
                        seed,
                        seed,
                        candidates.clone(),
                        candidates.clone(),
                        0,
                    ))
                }),
                builtin::무작위가방_꺼내기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("무작위가방.꺼내기는 인자 1개를 받습니다".to_string().into());
                    }
                    let (value, bag) = std_random_bag_draw_once(&args[0])?;
                    let mut fields = BTreeMap::new();
                    fields.insert(
                        STD_RANDOM_BAG_KIND_FIELD.to_string(),
                        Value::String(STD_RANDOM_BAG_DRAW_KIND.to_string()),
                    );
                    fields.insert(STD_RANDOM_BAG_VALUE_FIELD.to_string(), value);
                    fields.insert(STD_RANDOM_BAG_BAG_FIELD.to_string(), bag);
                    Ok(Value::Pack(fields))
                }),
                builtin::무작위가방_미리보기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("무작위가방.미리보기는 인자 2개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let count = value_to_i64(&args[1])?;
                    if count < 0 {
                        return Err("무작위가방.미리보기 개수는 0 이상이어야 합니다"
                            .to_string()
                            .into());
                    }
                    let values = crate::random_bag::preview(args[0].clone(), count, std_random_bag_draw_once)?;
                    Ok(Value::List(values))
                }),
                builtin::무작위가방_남은것 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("무작위가방.남은것은 인자 1개를 받습니다".to_string().into());
                    }
                    let fields = std_random_bag_fields(&args[0])?;
                    Ok(Value::List(std_random_bag_list_field(
                        fields,
                        STD_RANDOM_BAG_REMAINING_FIELD,
                    )?))
                }),
                builtin::무작위가방_비었나 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("무작위가방.비었나는 인자 1개를 받습니다".to_string().into());
                    }
                    let fields = std_random_bag_fields(&args[0])?;
                    Ok(Value::Bool(
                        std_random_bag_list_field(fields, STD_RANDOM_BAG_REMAINING_FIELD)?
                            .is_empty(),
                    ))
                }),
                builtin::격자게임상태_초기화 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("격자게임상태.초기화는 인자 0개를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(make_std_grid_game_state("준비", Value::None, 0))
                }),
                builtin::격자게임상태_만들기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임상태.만들기는 인자 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let state = value_to_grid_game_state_name(&args[0])?;
                    Ok(make_std_grid_game_state(&state, Value::None, 0))
                }),
                builtin::격자게임상태_상태 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임상태.상태는 인자 1개를 받습니다".to_string().into());
                    }
                    Ok(Value::String(std_grid_game_state_state(
                        std_grid_game_state_fields(&args[0])?,
                    )?))
                }),
                builtin::격자게임상태_틱 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임상태.틱은 인자 1개를 받습니다".to_string().into());
                    }
                    Ok(fixed_value(std_grid_game_state_tick(
                        std_grid_game_state_fields(&args[0])?,
                    )?))
                }),
                builtin::격자게임상태_상태인가 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임상태.상태인가는 인자 2개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let current = std_grid_game_state_state(std_grid_game_state_fields(&args[0])?)?;
                    let expected = value_to_grid_game_state_name(&args[1])?;
                    Ok(Value::Bool(current == expected))
                }),
                builtin::격자게임상태_바꾸기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임상태.바꾸기는 인자 2개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let fields = std_grid_game_state_fields(&args[0])?;
                    let state = value_to_grid_game_state_name(&args[1])?;
                    Ok(make_std_grid_game_state(
                        &state,
                        Value::String(std_grid_game_state_state(fields)?),
                        std_grid_game_state_tick(fields)?.saturating_add(1),
                    ))
                }),
                builtin::격자게임상태_멈춤 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임상태.멈춤은 인자 1개를 받습니다".to_string().into());
                    }
                    let fields = std_grid_game_state_fields(&args[0])?;
                    let state = std_grid_game_state_state(fields)?;
                    let previous = if state == "멈춤" {
                        std_grid_game_state_previous(fields)
                    } else {
                        Value::String(state)
                    };
                    Ok(make_std_grid_game_state(
                        "멈춤",
                        previous,
                        std_grid_game_state_tick(fields)?.saturating_add(1),
                    ))
                }),
                builtin::격자게임상태_재개 => {
                    if args.len() != 1 {
                        return Err("격자게임상태.재개는 인자 1개를 받습니다".to_string().into());
                    }
                    let fields = std_grid_game_state_fields(&args[0])?;
                    let state = std_grid_game_state_state(fields)?;
                    if state != "멈춤" {
                        return Ok(PreparedRuntimeCall::Ready(args[0].clone()));
                    }
                    let previous_value = std_grid_game_state_previous(fields);
                    let previous = match &previous_value {
                        Value::String(candidate)
                            if is_allowed_grid_game_state(&candidate) && candidate != "멈춤" =>
                        {
                            candidate.clone()
                        }
                        _ => "진행".to_string(),
                    };
                    Ok(make_std_grid_game_state(
                        &previous,
                        Value::None,
                        std_grid_game_state_tick(fields)?.saturating_add(1),
                    ))
                }
                builtin::테트로미노_이름목록 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("테트로미노.이름목록은 인자 0개를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(Value::List(
                        // F5-GA[KNOWN-PIECE-LITERAL]: 고정 I/O/T/S/Z/J/L만 생성하며 cells가 모두 처리한다.
                        tetromino_names()
                            .into_iter()
                            .map(|name| Value::String(name.to_string()))
                            .collect(),
                    ))
                }),
                builtin::테트로미노_만들기 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("테트로미노.만들기는 인자 1개를 받습니다".to_string().into());
                    }
                    let name = value_to_tetromino_name(&args[0])?;
                    Ok(make_std_block_piece(tetromino_cells(&name)?))
                }),
                builtin::테트로미노_목록 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("테트로미노.목록은 인자 0개를 받습니다".to_string().into());
                    }
                    Ok(Value::List(
                        tetromino_names()
                            .into_iter()
                            .map(|name| {
                                make_std_block_piece(
                                    tetromino_cells(name).expect("known tetromino"),
                                )
                            })
                            .collect(),
                    ))
                }),
                builtin::격자줄_찬줄목록 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자줄.찬줄목록은 인자 2개를 받습니다".to_string().into());
                    }
                    Ok(Value::List(
                        std_grid_line_full_rows(&args[0], &args[1])?
                            .into_iter()
                            .map(fixed_value)
                            .collect(),
                    ))
                }),
                builtin::격자줄_지우기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자줄.지우기는 인자 2개를 받습니다".to_string().into());
                    }
                    std_grid_line_clear(&args[0], args[1].clone())
                }),
                builtin::낙하조각_만들기 | builtin::격자게임_스폰 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("낙하조각.만들기는 인자 3개를 받습니다".to_string().into());
                    }
                    let _ = std_block_piece_cells(&args[0])?;
                    let x = value_to_i64(&args[1])?;
                    let y = value_to_i64(&args[2])?;
                    Ok(make_std_falling_piece(args[0].clone(), x, y))
                }),
                builtin::낙하조각_조각 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("낙하조각.조각은 인자 1개를 받습니다".to_string().into());
                    }
                    let (piece, _, _) = std_falling_piece_parts(&args[0])?;
                    Ok(piece)
                }),
                builtin::낙하조각_위치 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("낙하조각.위치는 인자 1개를 받습니다".to_string().into());
                    }
                    let (_, x, y) = std_falling_piece_parts(&args[0])?;
                    Ok(Value::List(vec![fixed_value(x), fixed_value(y)]))
                }),
                builtin::낙하조각_배치 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("낙하조각.배치는 인자 1개를 받습니다".to_string().into());
                    }
                    Ok(std_block_piece_cells_value(&std_falling_piece_placement(
                        &args[0],
                    )?))
                }),
                builtin::낙하조각_이동 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("낙하조각.이동은 인자 3개를 받습니다".to_string().into());
                    }
                    let (piece, x, y) = std_falling_piece_parts(&args[0])?;
                    Ok(make_std_falling_piece(
                        piece,
                        moved_grid_coordinate(x, value_to_i64(&args[1])?)?,
                        moved_grid_coordinate(y, value_to_i64(&args[2])?)?,
                    ))
                }),
                builtin::낙하조각_회전 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("낙하조각.회전은 인자 2개를 받습니다".to_string().into());
                    }
                    let Value::String(direction) = &args[1] else {
                        return Err("낙하조각 회전 방향은 글이어야 합니다".to_string().into());
                    };
                    std_falling_piece_rotate(&args[0], direction)
                }),
                builtin::격자게임_놓을수있나 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자게임.놓을수있나는 인자 3개를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(Value::Bool(std_grid_game_placeable(
                        &args[0], &args[1], &args[2],
                    )?))
                }),
                builtin::격자게임_입력적용 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임.입력적용은 인자 2개를 받습니다".to_string().into());
                    }
                    std_grid_game_apply_input(&args[0], &args[1], &self.input)
                }),
                builtin::격자게임_중력틱 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임.중력틱은 인자 1개를 받습니다".to_string().into());
                    }
                    let (piece, x, y) = std_falling_piece_parts(&args[0])?;
                    Ok(make_std_falling_piece(piece, x, y + 1))
                }),
                builtin::격자게임_고정 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자게임.고정은 인자 3개를 받습니다".to_string().into());
                    }
                    std_block_piece_lock(
                        &std_falling_piece_block(&args[0])?,
                        &args[1],
                        args[2].clone(),
                    )
                }),
                builtin::격자게임_다음조각 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임.다음조각은 인자 1개를 받습니다".to_string().into());
                    }
                    std_grid_game_next_piece(&args[0])
                }),
                builtin::격자게임_한틱 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임.한틱은 인자 2개를 받습니다".to_string().into());
                    }
                    std_grid_game_tick(&args[0], &args[1], &self.input)
                }),
                builtin::격자게임_회전시도 => in_call_arm_frame(|| {
                    if args.len() != 4 {
                        return Err("격자게임.회전시도는 인자 4개를 받습니다".to_string().into());
                    }
                    let Value::String(direction) = &args[3] else {
                        return Err("격자게임.회전시도 방향은 글이어야 합니다"
                            .to_string()
                            .into());
                    };
                    std_grid_game_rotation_try(&args[0], &args[1], &args[2], direction)
                }),
                builtin::격자게임홀드_초기화 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("격자게임홀드.초기화는 인자 0개를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(make_std_grid_game_hold(Value::None, false))
                }),
                builtin::격자게임홀드_칸 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임홀드.칸은 인자 1개를 받습니다".to_string().into());
                    }
                    std_grid_game_hold_piece(std_grid_game_hold_fields(&args[0])?)
                }),
                builtin::격자게임홀드_썼나 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임홀드.썼나는 인자 1개를 받습니다".to_string().into());
                    }
                    Ok(Value::Bool(std_grid_game_hold_used(
                        std_grid_game_hold_fields(&args[0])?,
                    )?))
                }),
                builtin::격자게임홀드_교체 => in_call_arm_frame(|| {
                    if args.len() != 5 {
                        return Err("격자게임홀드.교체는 인자 5개를 받습니다".to_string().into());
                    }
                    std_grid_game_hold_swap(
                        &args[0],
                        &args[1],
                        &args[2],
                        value_to_i64(&args[3])?,
                        value_to_i64(&args[4])?,
                    )
                }),
                builtin::격자게임홀드_초기화턴 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임홀드.초기화턴은 인자 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let piece = std_grid_game_hold_piece(std_grid_game_hold_fields(&args[0])?)?;
                    Ok(make_std_grid_game_hold(piece, false))
                }),
                builtin::격자게임점수_초기화 => in_call_arm_frame(|| {
                    if !args.is_empty() {
                        return Err("격자게임점수.초기화는 인자 0개를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(make_std_grid_game_score(0, 0))
                }),
                builtin::격자게임점수_더하기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임점수.더하기는 인자 2개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_score_add(&args[0], value_to_i64(&args[1])?)
                }),
                builtin::격자게임점수_점수 | builtin::격자게임점수_줄수 | builtin::격자게임점수_레벨 =>
                in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임점수 접근자는 인자 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let field = match func {
                        builtin::격자게임점수_점수 => "점수",
                        builtin::격자게임점수_줄수 => "줄수",
                        _ => "레벨",
                    };
                    Ok(fixed_value(std_score_int_field(
                        std_grid_game_score_fields(&args[0])?,
                        field,
                    )?))
                }),
                builtin::격자게임세션_만들기 => in_call_arm_frame(|| {
                    if args.len() != 5 {
                        return Err("격자게임세션.만들기는 인자 5개를 받습니다"
                            .to_string()
                            .into());
                    }
                    Ok(make_std_grid_game_session(
                        args[0].clone(),
                        args[1].clone(),
                        args[2].clone(),
                        args[3].clone(),
                        args[4].clone(),
                    ))
                }),
                builtin::격자게임세션_격자
                | builtin::격자게임세션_가방
                | builtin::격자게임세션_상태
                | builtin::격자게임세션_점수
                | builtin::격자게임세션_낙하조각 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임세션 접근자는 인자 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let field = match func {
                        builtin::격자게임세션_격자 => "격자",
                        builtin::격자게임세션_가방 => "가방",
                        builtin::격자게임세션_상태 => "상태",
                        builtin::격자게임세션_점수 => "점수",
                        _ => "낙하조각",
                    };
                    std_session_field(std_grid_game_session_fields(&args[0])?, field)
                }),
                builtin::격자게임세션_바꾸기 => in_call_arm_frame(|| {
                    if args.len() != 6 {
                        return Err("격자게임세션.바꾸기는 인자 6개를 받습니다"
                            .to_string()
                            .into());
                    }
                    let _ = std_grid_game_session_fields(&args[0])?;
                    Ok(make_std_grid_game_session(
                        args[1].clone(),
                        args[2].clone(),
                        args[3].clone(),
                        args[4].clone(),
                        args[5].clone(),
                    ))
                }),
                builtin::격자게임보기_칸목록 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자게임보기.칸목록은 인자 3개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_view_cells(&args[0], &args[1], args[2].clone())
                }),
                builtin::격자게임보기_문자판 => in_call_arm_frame(|| {
                    if args.len() != 3 {
                        return Err("격자게임보기.문자판은 인자 3개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_view_text(&args[0], &args[1], args[2].clone())
                }),
                builtin::격자게임보기_상태요약 => in_call_arm_frame(|| {
                    if args.len() != 1 {
                        return Err("격자게임보기.상태요약은 인자 1개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_view_summary(&args[0])
                }),
                builtin::격자게임보기_유령조각 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임보기.유령조각은 인자 2개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_ghost_piece(&args[0], &args[1])
                }),
                builtin::격자게임보기_유령보개목록 => in_call_arm_frame(|| {
                    if args.len() != 6 {
                        return Err("격자게임보기.유령보개목록은 인자 6개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_ghost_bogae_drawlist(
                        &args[0],
                        &args[1],
                        args[2].clone(),
                        args[3].clone(),
                        &args[4],
                        &args[5],
                    )
                }),
                builtin::격자게임보기_보개목록 => in_call_arm_frame(|| {
                    if args.len() != 4 {
                        return Err("격자게임보기.보개목록은 인자 4개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_bogae_drawlist(&args[0], &args[1], args[2].clone(), &args[3])
                }),
                builtin::격자게임보기_보개크기 => in_call_arm_frame(|| {
                    if args.len() != 2 {
                        return Err("격자게임보기.보개크기는 인자 2개를 받습니다"
                            .to_string()
                            .into());
                    }
                    std_grid_game_bogae_size(&args[0], &args[1])
                }),

                _ => {
                    let (seed, owner) = self.select_ordinary_call_body(func, ordinary_overload)
                        .ok_or_else(|| match ddonirang_lang::parser::show_statement_hint(func) {
                            Some(hint) => format!("함수 '{func}'{particle} 찾을 수 없습니다: {hint}",
                                particle = ddonirang_lang::name_particle(&func, "를")),
                            None if func.ends_with('씩') && func.chars().count() > 1 => format!(
                                "함수 '{func}'{particle_2} 찾을 수 없습니다: 간격을 둔 범위에서 끝이 괄호로 끝나면 뒤의 `{func}`{particle} 셈씨 부름으로 읽힙니다. `시작..간격..=끝` 꼴로 적으세요",
                                particle_2 = ddonirang_lang::name_particle(&func, "를"),
                                particle = ddonirang_lang::name_particle(&func, "은")
                            ),
                            None => format!("함수 '{func}'{particle} 찾을 수 없습니다",
                                particle = ddonirang_lang::name_particle(&func, "를")),
                        })?;
                    return Ok(PreparedRuntimeCall::Authored {
                        seed, arguments: args, argument_producers: Vec::new(), result_rule: rule, ordinary_body_owner: Some(owner),
                    });
                }
            }?;
            if let Some(rule) = rule {
                self.charge_runtime_call_result(&args, &value, rule)?;
            }
            Ok(match mapped_storage {
                Some(producer) => PreparedRuntimeCall::ReadyStorage(value, producer),
                None => PreparedRuntimeCall::Ready(value),
            })
    }

    // The borrowed and owned routes use the same validation and visit costs.
    fn check_append_elements(&self, items: &[Value], added: &Value, vc17: bool) -> Result<(), EvalError> {
        if vc17 {
            validate_vc17_collection_elements(items.iter().chain(std::iter::once(added)))
                .map_err(|error| self.program.name_nominal_mismatch(error))?;
        }
        self.work_cost.borrow_mut().charge_element_visits(items.len())?;
        // Scalar numbers have no scene children. Keep the collection walk
        // charge, but avoid a RefCell borrow and a zero charge per number.
        for value in items.iter().chain(std::iter::once(added)) {
            if !matches!(value, Value::Fixed64(_)) {
                self.work_cost.borrow_mut().charge_element_visits(crate::scene_value::clone_visits(value))?;
            }
        }
        Ok(())
    }

    pub(super) fn check_local_append(&mut self, list: &Value, added: &Value) -> Result<(), EvalError> {
        let Value::List(items) = list else { unreachable!("checked local list") };
        self.work_cost.borrow_mut().charge_dispatch()?;
        let rule = builtin_work_cost_rule(builtin::추가)?;
        if let Some(rule) = rule {
            for arg in [list, added] {
                if contains_unresolved_bogae_relation_for_builtin(arg, &mut self.work_cost.borrow_mut(), true)? {
                    return Err("E_BOGAE_RELATION_UNRESOLVED: 보개관계 정체 해소 전에 이 내장 함수를 사용할 수 없습니다".to_string().into());
                }
            }
        }
        self.check_append_elements(items, added, false)?;
        if let Some(rule) = rule {
            self.charge_builtin_value_visits(list, rule)?;
            self.charge_builtin_value_visits(added, rule)?;
        }
        Ok(())
    }

    fn charge_runtime_call_result(
        &mut self, args: &[Value], value: &Value, rule: BuiltinWorkCostRule,
    ) -> Result<(), EvalError> {
        for argument in args {
            self.charge_builtin_value_visits(argument, rule)?;
        }
        if rule.bigint_rational_operand_and_result_bytes {
            self.charge_big_number_parts(&[value])?;
        }
        Ok(())
    }

}

/// Reads one angle or ratio for tan, asin, acos, atan and atan2. An exact number that these
/// functions do not take gets a message that shows how to write the approximate value.
fn trigonometric_input(func: &str, args: &[Value], index: usize) -> Result<UnitValue, EvalError> {
    unit_value_from_value(&args[index]).map_err(|error| {
        let exact = |value: &Value| is_exact_numeric_family_value(value)
            || matches!(value, Value::ExactUnit(_) | Value::ExactNumber(_));
        let number = |value: &Value| exact(value)
            || matches!(value, Value::Binary64(_) | Value::Fixed64(_) | Value::Unit(_));
        if !args.iter().all(number) {
            return error;
        }
        let example = if args.len() == 2 { "(((0.5) 셈수로), ((2) 셈수로))" } else { "((0.5) 셈수로)" };
        EvalError::Lifecycle { code: "E_TYPE_MISMATCH",
            message: format!("{func}에는 셈수가 필요합니다. `({example} {func})`처럼 쓰세요.") }
    })
}
