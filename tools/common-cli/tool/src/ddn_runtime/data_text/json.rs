use super::*;
use ddonirang_core::platform::RecordFieldType;

const PATH: &str = "gaji/json/ddn/구조.ddn";
const SOURCE: &str = include_str!("../../../../gaji/json/ddn/구조.ddn");

thread_local! {
    static JSON: OnceCell<Result<DdnProgram, String>> = const { OnceCell::new() };
}

pub(super) fn owns_scalar_provider(program: &DdnProgram) -> bool {
    JSON.with(|slot| slot.get().and_then(|value| value.as_ref().ok())
        .is_some_and(|owner| std::ptr::eq(owner, program)))
}

#[derive(PartialEq)]
enum JsonShape {
    Null,
    Text,
    Boolean,
    Integer,
    Object(BTreeMap<String, JsonShape>, Option<BTreeMap<String, RecordFieldType>>),
    Array(Box<JsonShape>),
}

impl JsonShape {
    fn kind(&self) -> &'static str {
        match self {
            Self::Null => "없음",
            Self::Text => "글",
            Self::Boolean => "참거짓",
            Self::Integer => "바른수",
            Self::Object(..) => "객체",
            Self::Array(_) => "배열",
        }
    }

    fn register(&self, table: &mut Vec<Value>) -> Result<i32, EvalError> {
        let slot = table.len();
        let number = i32::try_from(slot).map_err(|_| protocol("씨표가 너무 큽니다"))?;
        table.push(Value::None);
        let mut fields = Vec::new();
        let mut element = 0;
        match self {
            Self::Object(members, _) => {
                for (name, member) in members {
                    fields.push(pack([("이름", text(name)), ("씨번호", integer(member.register(table)?))]));
                }
            }
            Self::Array(item) => element = item.register(table)?,
            _ => {}
        }
        table[slot] = pack([
            ("종류", text(self.kind())),
            ("필드들", Value::List(fields)),
            ("원소씨번호", integer(element)),
        ]);
        Ok(number)
    }

    fn from_type(
        ty: &TypeRef,
        schemas: &ddonirang_lang::runtime::RecordSchemas,
        ancestors: &mut BTreeSet<String>,
    ) -> Option<Self> {
        match ty {
            TypeRef::Named(name) => match ddonirang_lang::stdlib::canonicalize_type_alias(name) {
                "없음" => Some(Self::Null),
                "글" => Some(Self::Text),
                "참거짓" => Some(Self::Boolean),
                "바른수" => Some(Self::Integer),
                name => {
                    let members = schemas.get(name)?;
                    if !ancestors.insert(name.to_owned()) {
                        return None;
                    }
                    let projected = members.iter().map(|(name, ty)| {
                        Some((name.clone(), Self::from_type(ty, schemas, ancestors)?))
                    }).collect::<Option<BTreeMap<_, _>>>();
                    ancestors.remove(name);
                    let identity = ddonirang_lang::runtime::record_type_identity(ty, schemas).ok()?;
                    let RecordFieldType::Record { fields } = &identity else { return None; };
                    Some(Self::Object(projected?, Some(fields.clone())))
                }
            },
            TypeRef::Applied { name, args }
                if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "차림" => {
                    let [item] = args.as_slice() else { return None; };
                    Some(Self::Array(Box::new(Self::from_type(item, schemas, ancestors)?)))
                }
            _ => None,
        }
    }
}

fn atom(kind: &str, string: &str, boolean: bool, number: Value) -> Value {
    pack([("종류", text(kind)), ("글값", text(string)), ("논값", Value::Bool(boolean)), ("수값", number)])
}

fn marker(kind: &str) -> Value {
    atom(kind, "", false, integer(0))
}

fn encode(
    value: &Value,
    out: &mut Vec<Value>,
    work: &Rc<RefCell<WorkCostMeter>>,
    depth: u64,
) -> Result<Option<JsonShape>, EvalError> {
    if depth >= StandardResourceLimitsV1::CANDIDATE.call_depth {
        return Ok(None);
    }
    work.borrow_mut().charge_element_visits(1)?;
    let nested = depth + 1;
    let kind = match value {
        Value::None => { out.push(marker("없음")); JsonShape::Null }
        Value::String(value) => {
            work.borrow_mut().charge_canonical_utf8_bytes(value)?;
            out.push(atom("글", value, false, integer(0)));
            JsonShape::Text
        }
        Value::Bool(value) => {
            out.push(atom("참거짓", "", *value, integer(0)));
            JsonShape::Boolean
        }
        value if data_text_integer(value) => {
            out.push(atom("바른수", "", false, value.clone()));
            JsonShape::Integer
        }
        // 곱수 is carried in a pack, but it is a number and not a group of fields.
        Value::Pack(_) if numeric_pack_kind(value).is_some() => return Ok(None),
        Value::Pack(members) | Value::Record {fields: members, ..} => {
            let mut schema = BTreeMap::new();
            out.push(marker("객체"));
            for (name, value) in members {
                work.borrow_mut().charge_canonical_utf8_bytes(name)?;
                out.push(atom("키", name, false, integer(0)));
                let Some(shape) = encode(value, out, work, nested)? else { return Ok(None); };
                schema.insert(name.clone(), shape);
            }
            out.push(marker("끝"));
            JsonShape::Object(schema, None)
        }
        Value::List(items) => {
            let mut item_shape = None;
            out.push(marker("배열"));
            for item in items {
                let Some(shape) = encode(item, out, work, nested)? else { return Ok(None); };
                if item_shape.as_ref().is_some_and(|earlier| earlier != &shape) {
                    return Ok(None);
                }
                item_shape = Some(shape);
            }
            out.push(marker("끝"));
            JsonShape::Array(Box::new(item_shape.unwrap_or(JsonShape::Null)))
        }
        _ => return Ok(None),
    };
    Ok(Some(kind))
}

fn decode(
    shape: &JsonShape,
    items: &mut std::slice::Iter<'_, Value>,
    work: &Rc<RefCell<WorkCostMeter>>,
) -> Result<Value, EvalError> {
    let item = items.next().and_then(fields).ok_or_else(|| protocol("JSON 값 조각이 없습니다"))?;
    work.borrow_mut().charge_element_visits(1)?;
    if string(item.get("종류")) != Some(shape.kind()) {
        return Err(protocol("JSON 조각이 해소한 씨와 다릅니다"));
    }
    Ok(match shape {
        JsonShape::Null => Value::None,
        JsonShape::Text => {
            let value = string(item.get("글값")).ok_or_else(|| protocol("JSON 글 조각이 잘못됐습니다"))?;
            work.borrow_mut().charge_canonical_utf8_bytes(value)?;
            text(value)
        }
        JsonShape::Boolean => item.get("논값").filter(|v| matches!(v, Value::Bool(_)))
            .ok_or_else(|| protocol("JSON 참거짓 조각이 잘못됐습니다"))?.clone(),
        JsonShape::Integer => item.get("수값").filter(|v| data_text_integer(v))
            .ok_or_else(|| protocol("JSON 정수 조각이 잘못됐습니다"))?.clone(),
        JsonShape::Object(schema, identity) => {
            let mut members = BTreeMap::new();
            loop {
                let key = items.next().and_then(fields).ok_or_else(|| protocol("JSON 객체가 끝나지 않았습니다"))?;
                work.borrow_mut().charge_element_visits(1)?;
                match string(key.get("종류")) {
                    Some("끝") => break,
                    Some("키") => {}
                    _ => return Err(protocol("JSON 객체 키 조각이 잘못됐습니다")),
                }
                let key = string(key.get("글값")).ok_or_else(|| protocol("JSON 객체 키가 없습니다"))?;
                let member = schema.get(key).ok_or_else(|| protocol("JSON 객체 키가 씨표에 없습니다"))?;
                if members.insert(key.to_owned(), decode(member, items, work)?).is_some() {
                    return Err(protocol("JSON 공급자가 중복 키를 결과에 남겼습니다"));
                }
            }
            if members.len() != schema.len() {
                return Err(protocol("JSON 공급자가 필수 필드를 결과에서 누락했습니다"));
            }
            match identity {
                Some(fields) => Value::Record { field_types: fields.clone(), fields: members },
                None => Value::Pack(members),
            }
        }
        JsonShape::Array(item) => {
            let mut values = Vec::new();
            loop {
                let next = items.as_slice().first().and_then(fields)
                    .ok_or_else(|| protocol("JSON 배열이 끝나지 않았습니다"))?;
                if string(next.get("종류")) == Some("끝") {
                    items.next();
                    break;
                }
                values.push(decode(item, items, work)?);
            }
            Value::List(values)
        }
    })
}

fn json_failure(result: &BTreeMap<String, Value>, source: Option<&str>, problem: &str) -> Result<Value, EvalError> {
    let branch = match problem {
        "중복 키" => "중복키",
        "받을 씨 불일치" | "선언에 없는 필드" => "씨불일치",
        "필수 필드 누락" => "필수누락",
        "바른수 범위" => "범위초과",
        "지원하지 않는 씨" => "지원하지않는씨",
        "값 뒤에 남은 글" | "값 뒤에 남은 항목" | "값 필요" | "값 형식"
        | "객체 구분 필요" | "객체 키 필요" | "고립 하위 코드 단위"
        | "글 안의 제어 문자" | "끝나지 않은 값" | "닫히지 않은 글" | "문자 이스케이프"
        | "배열 구분 필요" | "쌍에 필요한 하위 코드 단위 없음" | "유니코드 이스케이프"
        | "잘못 닫힌 구조" | "콜론 필요" | "키를 둘 위치가 아님" => "형식오류",
        "유니코드 글 해소 필요" | "씨 번호 범위" => return Err(protocol(problem)),
        _ => return Err(protocol(&format!("등록하지 않은 JSON 실패: {problem}"))),
    };
    Ok(failure(branch, failure_location(result, source)?))
}

impl EvalContext<'_> {
    pub(in crate::ddn_runtime) fn read_json(&self, args: &[Value]) -> Result<Value, EvalError> {
        let [Value::String(source), Value::String(type_name)] = args else {
            return Err(shape("제이슨.읽기는 글과 정적으로 해소한 씨를 받습니다"));
        };
        let Some(schema) = JsonShape::from_type(&TypeRef::Named(type_name.clone()), &self.program.record_schemas, &mut BTreeSet::new()) else {
            return Ok(failure("지원하지않는씨", Value::None));
        };
        let mut table = Vec::new();
        schema.register(&mut table)?;
        self.work_cost.borrow_mut().charge_element_visits(table.len())?;
        let result = self.call_producer(&JSON, SOURCE, PATH, "공급읽기", vec![text(source), Value::List(table)])?;
        let result = fields(&result).ok_or_else(|| protocol("JSON 읽기 결과 묶음이 없습니다"))?;
        let problem = string(result.get("문제")).ok_or_else(|| protocol("JSON 실패 표시가 없습니다"))?;
        if !problem.is_empty() {
            return json_failure(result, Some(source), problem);
        }
        let Some(Value::List(items)) = result.get("값들") else { return Err(protocol("JSON 값 차림이 없습니다")); };
        let mut items = items.iter();
        let value = decode(&schema, &mut items, &self.work_cost)?;
        if !items.as_slice().is_empty() {
            return Err(protocol("JSON 읽기 결과에 남은 조각이 있습니다"));
        }
        Ok(value)
    }

    pub(in crate::ddn_runtime) fn write_json(&self, args: &[Value]) -> Result<Value, EvalError> {
        let [value] = args else { return Err(shape("제이슨.쓰기는 값을 하나 받습니다")); };
        let mut items = Vec::new();
        let Some(schema) = encode(value, &mut items, &self.work_cost, 0)? else {
            return Ok(failure("지원하지않는씨", Value::None));
        };
        let mut table = Vec::new();
        schema.register(&mut table)?;
        self.work_cost.borrow_mut().charge_element_visits(table.len())?;
        let value = pack([("값들", Value::List(items)), ("씨표", Value::List(table))]);
        let result = self.call_producer(&JSON, SOURCE, PATH, "공급쓰기", vec![value])?;
        let result = fields(&result).ok_or_else(|| protocol("JSON 쓰기 결과 묶음이 없습니다"))?;
        let problem = string(result.get("문제")).ok_or_else(|| protocol("JSON 실패 표시가 없습니다"))?;
        if !problem.is_empty() {
            return json_failure(result, None, problem);
        }
        Ok(text(string(result.get("글값")).ok_or_else(|| protocol("JSON 결과 글이 없습니다"))?))
    }
}
