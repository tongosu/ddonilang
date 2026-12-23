use super::*;
use std::cell::OnceCell;
use std::thread::LocalKey;
use ddonirang_lang::sum_owner::{CSV_READ_RESULT, DATA_TEXT_FAILURE};

pub(super) fn builtin_result_value(value_type: &str, error_type: &str, succeeded: bool, value: Value) -> Result<Value, EvalError> {
    let value_type = TypeRef::Named(value_type.into());
    let error_type = TypeRef::Named(error_type.into());
    let applied = TypeRef::Applied { name: "맺음".into(), args: vec![value_type, error_type] };
    let owner = ddonirang_lang::sum_owner::resolve_applied_sum_owner(
        &applied, ddonirang_lang::Span { start: 0, end: 0 },
    ).map_err(EvalError::from)?;
    let (branch, pin) = if succeeded { ("잘됨", "값") } else { ("안됨", ddonirang_lang::sum_owner::RESULT_FAILURE_PIN) };
    Ok(Value::SumBranch { owner: owner.key, branch: branch.into(), payload: BTreeMap::from([(pin.into(), value)]).into() })
}

pub(super) fn data_text_result(value_type: &str, result: Result<Value, EvalError>) -> Result<Value, EvalError> {
    let value = result?;
    let succeeded = !matches!(&value, Value::SumBranch { owner, .. } if owner == DATA_TEXT_FAILURE);
    builtin_result_value(value_type, DATA_TEXT_FAILURE, succeeded, value)
}

mod json;

const CSV_PATH: &str = "gaji/csv/ddn/칸.ddn";
const CSV_SOURCE: &str = include_str!("../../../gaji/csv/ddn/칸.ddn");

thread_local! {
    static CSV: OnceCell<Result<DdnProgram, String>> = const { OnceCell::new() };
}

fn protocol(detail: &str) -> EvalError {
    format!("E_DATA_TEXT_PRODUCER: {detail}").into()
}

fn shape(detail: &str) -> EvalError {
    format!("E_DATA_TEXT_ARGUMENT: {detail}").into()
}

fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn integer(value: i32) -> Value {
    Value::Fixed64(Fixed64::from_raw_i64(i64::from(value) << 32))
}

fn data_text_integer(value: &Value) -> bool {
    matches!(value, Value::Integer(_)) || matches!(value, Value::Fixed64(number) if number.frac_part() == 0)
}

fn pack<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Pack(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

fn fields(value: &Value) -> Option<&BTreeMap<String, Value>> {
    match value {
        Value::Pack(fields) | Value::Record { fields, .. } => Some(fields),
        _ => None,
    }
}

fn string(value: Option<&Value>) -> Option<&str> {
    match value? {
        Value::String(value) => Some(value),
        _ => None,
    }
}

fn usize_field(fields: &BTreeMap<String, Value>, key: &str) -> Option<usize> {
    let Value::Fixed64(value) = fields.get(key)? else { return None; };
    let raw = value.raw_i64();
    if raw < 0 || raw & 0xffff_ffff != 0 {
        return None;
    }
    usize::try_from(raw >> 32).ok()
}

fn failure(branch: &str, location: Value) -> Value {
    Value::SumBranch {
        owner: DATA_TEXT_FAILURE.to_owned(),
        branch: branch.to_owned(),
        payload: BTreeMap::from([("위치".to_owned(), location)]).into(),
    }
}

fn csv_failure(
    result: &BTreeMap<String, Value>,
    source: Option<&str>,
    problem: &str,
) -> Result<Value, EvalError> {
    // These are exact private result tags of the sealed CSV source. The
    // public branch does not depend on rendered diagnostics or translations.
    let branch = match problem {
        "중복 열" => "중복열",
        "열 씨 불일치" => "씨불일치",
        "필수 칸 비었음" | "머리줄 없음" => "필수누락",
        "칸 수 불일치" | "열 정의 개수" => "칸수불일치",
        "열 이름 불일치" => "열이름불일치",
        "인용 형식" | "줄끝" | "바른수 형식" => "형식오류",
        "인용 미종결" => "인용미종결",
        "바른수 범위" => "범위초과",
        "지원하지 않는 열 씨" => "지원하지않는씨",
        _ => return Err(protocol("공급자가 등록되지 않은 CSV 실패를 반환했습니다")),
    };
    Ok(failure(branch, failure_location(result, source)?))
}

fn failure_location(result: &BTreeMap<String, Value>, source: Option<&str>) -> Result<Value, EvalError> {
    let location = if let Some(source) = source {
        match (usize_field(result, "자료시작"), usize_field(result, "자료끝")) {
            (Some(start), Some(end)) if start <= end && source.get(start..end).is_some() => {
                pack([("시작", result["자료시작"].clone()), ("끝", result["자료끝"].clone())])
            }
            (None, None) => Value::None,
            _ => return Err(protocol("공급자가 잘못된 UTF-8 범위를 반환했습니다")),
        }
    } else {
        Value::None
    };
    Ok(location)
}

impl EvalContext<'_> {
    pub(super) fn owns_data_text_scalar_provider(&self) -> bool {
        json::owns_scalar_provider(self.program)
    }

    pub(super) fn data_text_scalar(&self, value: &Value) -> Result<Value, EvalError> {
        let Value::Fixed64(number) = value else {
            return Err(protocol("유니코드 코드점은 바른수여야 합니다"));
        };
        let raw = number.raw_i64();
        let code_point = u32::try_from(raw >> 32).ok().filter(|_| raw & 0xffff_ffff == 0)
            .ok_or_else(|| protocol("유니코드 코드점이 정수 범위 밖입니다"))?;
        let value = ddonirang_core::bytes::text_from_unicode_scalar(code_point)
            .ok_or_else(|| protocol("유효한 유니코드 스칼라가 아닙니다"))?;
        self.work_cost.borrow_mut().charge_dispatch()?;
        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&value)?;
        Ok(Value::String(value))
    }

    fn call_producer(
        &self, cache: &'static LocalKey<OnceCell<Result<DdnProgram, String>>>,
        source: &str, path: &str, name: &str, args: Vec<Value>,
    ) -> Result<Value, EvalError> {
        cache.with(|slot| {
            let program = slot.get_or_init(|| {
                let body = crate::local_project::mask_module_metadata_blocks(source)
                    .map_err(|error| error.message)?;
                DdnProgram::from_v25_source_with_mode(&body, path, ParseMode::Strict)
            }).as_ref().map_err(|error| protocol(error))?;
            let seed = program.functions.get(name).ok_or_else(|| protocol("공급 정의가 없습니다"))?;
            let world = NuriWorld::new();
            let defaults = HashMap::new();
            let mut producer = EvalContext::new_with_work_cost(
                program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
                self.work_cost.clone(), ddonirang_lang::DEFAULT_ASYNC_QUEUE_CAPACITY,
                InternalDdnRunnerDispatchState::default(),
            );
            producer.live_slice = self.live_slice;
            let value = producer.eval_seed(seed, args)?;
            if !producer.patch_ops.is_empty() || !producer.display_outputs.is_empty() {
                return Err(protocol("자료글 원문이 세계 또는 화면 출력을 요청했습니다"));
            }
            Ok(value)
        })
    }

    fn csv_columns<'b>(&self, value: &'b Value) -> Result<Option<Vec<&'b str>>, EvalError> {
        let Value::List(columns) = value else { return Err(shape("열들은 차림이어야 합니다")); };
        self.work_cost.borrow_mut().charge_element_visits(columns.len())?;
        let names = columns.iter().map(|column| {
            let column = fields(column)?;
            string(column.get("씨이름"))?;
            if !matches!(column.get("비울수있음"), Some(Value::Bool(_))) {
                return None;
            }
            string(column.get("이름"))
        }).collect();
        Ok(names)
    }

    pub(super) fn read_csv(&self, args: &[Value]) -> Result<Value, EvalError> {
        let [Value::String(source), columns] = args else {
            return Err(shape("씨에스브이.읽기는 글과 열들을 받습니다"));
        };
        let Some(names) = self.csv_columns(columns)? else {
            return Ok(failure("씨불일치", Value::None));
        };
        let result = self.call_producer(&CSV, CSV_SOURCE, CSV_PATH, "공급읽기", args.to_vec())?;
        let result = fields(&result).ok_or_else(|| protocol("CSV 읽기 결과 묶음이 없습니다"))?;
        let problem = string(result.get("문제")).ok_or_else(|| protocol("CSV 실패 표시가 없습니다"))?;
        if !problem.is_empty() {
            return csv_failure(result, Some(source), problem);
        }
        let Some(Value::List(rows)) = result.get("줄들") else {
            return Err(protocol("CSV 읽기 결과에 행 차림이 없습니다"));
        };
        self.work_cost.borrow_mut().charge_element_visits(rows.len())?;
        let mut public_rows = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(Value::List(cells)) = fields(row).and_then(|row| row.get("칸들")) else {
                return Err(protocol("CSV 행에 칸 차림이 없습니다"));
            };
            if cells.len() != names.len() {
                return Err(protocol("CSV 결과의 행 너비가 열 정의와 다릅니다"));
            }
            self.work_cost.borrow_mut().charge_element_visits(cells.len())?;
            let mut public_row = BTreeMap::new();
            for (name, cell) in names.iter().zip(cells) {
                let cell = fields(cell).ok_or_else(|| protocol("CSV 칸 결과의 형태가 잘못됐습니다"))?;
                let value = match string(cell.get("종류")) {
                    Some("없음") => Value::None,
                    Some("글") => text(string(cell.get("글값")).ok_or_else(|| protocol("CSV 글값이 없습니다"))?),
                    Some("바른수") => cell.get("수값").filter(|v| data_text_integer(v))
                        .ok_or_else(|| protocol("CSV 수값이 없습니다"))?.clone(),
                    _ => return Err(protocol("CSV 결과에 알 수 없는 칸 씨가 있습니다")),
                };
                if public_row.insert((*name).to_owned(), value).is_some() {
                    return Ok(failure("중복열", Value::None));
                }
            }
            public_rows.push(Value::Pack(public_row));
        }
        Ok(Value::SumBranch {
            owner: CSV_READ_RESULT.into(),
            branch: "표".into(),
            payload: BTreeMap::from([("열들".into(), columns.clone()), ("행들".into(), Value::List(public_rows))]).into(),
        })
    }

    pub(super) fn write_csv(&self, args: &[Value]) -> Result<Value, EvalError> {
        let [columns, Value::List(rows)] = args else {
            return Err(shape("씨에스브이.쓰기는 열들과 행들을 받습니다"));
        };
        let Some(names) = self.csv_columns(columns)? else {
            return Ok(failure("씨불일치", Value::None));
        };
        if names.iter().collect::<BTreeSet<_>>().len() != names.len() {
            return Ok(failure("중복열", Value::None));
        }
        let mut producer_rows = Vec::with_capacity(rows.len());
        self.work_cost.borrow_mut().charge_element_visits(rows.len())?;
        for row in rows {
            let Some(row) = fields(row) else { return Ok(failure("씨불일치", Value::None)); };
            if row.len() != names.len() || names.iter().any(|name| !row.contains_key(*name)) {
                return Ok(failure("칸수불일치", Value::None));
            }
            self.work_cost.borrow_mut().charge_element_visits(row.len())?;
            let mut cells = Vec::with_capacity(row.len());
            for name in &names {
                let (kind, string, number) = match &row[*name] {
                    Value::None => ("없음", "", integer(0)),
                    Value::String(value) => ("글", value.as_str(), integer(0)),
                    value if data_text_integer(value) => ("바른수", "", value.clone()),
                    _ => return Ok(failure("씨불일치", Value::None)),
                };
                cells.push(pack([("종류", text(kind)), ("글값", text(string)), ("수값", number)]));
            }
            // The existing writer derives actual row width from the exact cells.
            producer_rows.push(pack([("칸들", Value::List(cells))]));
        }
        let result = self.call_producer(&CSV, CSV_SOURCE, CSV_PATH, "공급쓰기", vec![columns.clone(), Value::List(producer_rows)])?;
        let result = fields(&result).ok_or_else(|| protocol("CSV 쓰기 결과 묶음이 없습니다"))?;
        let problem = string(result.get("문제")).ok_or_else(|| protocol("CSV 실패 표시가 없습니다"))?;
        if !problem.is_empty() {
            return csv_failure(result, None, problem);
        }
        Ok(text(string(result.get("글값")).ok_or_else(|| protocol("CSV 결과 글이 없습니다"))?))
    }
}
