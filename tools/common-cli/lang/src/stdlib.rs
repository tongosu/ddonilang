pub mod vc17;
pub mod vc17_callable_ref;
// B1 physical material only; typed Bool admission remains a separate checked consumer.
pub mod logic_callable_registration_r1;
// Reviewed fixed XY pack; no runtime identity issuance.
pub mod xy_registration_r1;
pub(crate) mod bh_trial_registration;
#[derive(Debug, Clone)]
pub struct FunctionSig {
    pub name: &'static str,
    pub params: &'static [&'static str],
    pub ret: &'static str,
}

#[doc(hidden)]
pub mod builtin_registry;
pub mod source_snapshot;
use builtin_registry as builtin;

pub fn canonicalize_stdlib_alias(name: &str) -> &str {
    builtin::canonicalize_alias(name)
}

/// Removed public integer spellings. Old source remains available through
/// the pinned old release or the migration-evidence parser.
pub fn is_retired_integer_spelling(name: &str) -> bool {
    matches!(name, "큰바른수" | "bigint" | "big_int" | "大整数")
}

pub(crate) fn integer_migration_message(name: &str) -> String {
    let replacement = if name == "大整数" { "整数(바른수)" } else { "바른수" };
    format!("E_INTEGER_MIGRATION_REQUIRED: '{name}'{particle_2} 바른수에 통합되었습니다. 이 원문의 씨나 호출을 '{replacement}'{particle} 명시적으로 옮겨 주세요.",
        particle_2 = crate::name_particle(&name, "은"),
        particle = crate::name_particle(&replacement, "로"))
}

/// Existing fixed-arity public receiving roles with an unambiguous name.
/// FunctionSig entries that only describe a type, repeat a name, or advertise
/// optional/variadic inputs are not automatically pin registries.
pub fn fixed_named_builtin_pins(name: &str, args: &[crate::ast::ArgBinding]) -> Option<&'static [&'static str]> {
    let canonical = canonicalize_stdlib_alias(name);
    if canonical == builtin::반올림 {
        let has = |pin| args.iter().any(|arg| arg.resolved_pin.as_deref() == Some(pin));
        return Some(match (has("소수아래"), has("방식")) {
            (false, false) => &["수"],
            (true, false) => &["수", "소수아래"],
            (false, true) => &["수", "방식"],
            (true, true) => &["수", "소수아래", "방식"],
        });
    }
    if canonical == builtin::합치기 && args.iter().any(|arg| matches!(arg.resolved_pin.as_deref(), Some("앞" | "뒤"))) {
        return Some(&["앞", "뒤"]);
    }
    if let Some(contract) = bh_trial_registration::contract(canonical) {
        return Some(contract.roles);
    }
    Some(match canonical {
        // Keep the single request and the two-formula call distinct.
        builtin::방정식풀기 => &["관계"],
        builtin::증명하기 if args.len() == 2 => &["왼쪽", "오른쪽"],
        builtin::증명하기 => &["증명요청"],
        builtin::표준보개_돋 if args.len() == 3 => &["대상", "보기법", "시간"],
        builtin::표준보개_돋 => &["대상", "보기법"],
        // 묶여 나가는 가지(json, csv)가 서명의 이름으로 부른다. 새 정체는 만들지 않는다.
        // Without `기준` the numbers themselves are put in order.
        "정렬" if args.len() == 1 => &["차림"],
        "정렬" => &["차림", "기준"],
        builtin::표본분산 | builtin::표준편차 | builtin::표준편차셈수 => &["자료"],
        builtin::상관계수 | builtin::상관계수셈수 | builtin::짝자료통계 | builtin::짝자료통계셈수 => &["왼자료", "오른자료"],
        builtin::짝맞춤_값 | builtin::짝맞춤_필수값 => &["짝맞춤", "열쇠"],
        // The ordinary two-input transform has its own existing signature.
        // The explicitly bound VC17 callable and text replacement keep their
        // separate owners. Never reinterpret an unknown pin as a position.
        builtin::바꾸기 if args.len() <= 2
            && !args.iter().any(|arg| arg.resolved_pin.as_deref() == Some("바꿀셈씨")) =>
            &["차림", "함수"],
        // RD-675 supplies one TextOrSequence pin for both length carriers.
        builtin::길이 => &["대상"],
        // These legacy positional calls have no admitted named pin supply.
        // The proposed names/variadic layouts do not issue physical pins.
        builtin::목록 | builtin::차림 | builtin::범위 | builtin::펼치기
        | builtin::지니 | builtin::짝맞춤 => &[],
        _ => return None,
    })
}

#[derive(Debug)]
pub struct FixedNamedPinError {
    pub code: &'static str,
    pub message: String,
    pub argument: Option<usize>,
}

/// 받는자리 이름이 등록되지 않은 표준 셈씨에 이름표를 붙이면 거부한다.
/// 전에는 이름표를 버리고 적은 차례로 넣어 말없이 다른 답이 나왔다.
/// 이름표를 스스로 읽는 셈씨와 `풀기`·`채우기`의 변수는 여기서 보지 않는다.
pub(crate) fn unregistered_pin(name: &str, written: &str, args: &[crate::ast::ArgBinding]) -> Option<(usize, String)> {
    let canonical = canonicalize_stdlib_alias(name);
    // 이름표가 하나뿐인 셈씨. 다른 이름은 받지 않는다.
    let only_pin = match canonical {
        "절댓값" | "제곱근" | "제곱" | "바닥" | "천장" => Some("수"),
        "아님" | "아니다" => Some("값"),
        "표준시간.고정마디" => Some("번호"),
        "표준시간.상대마디" => Some("차이"),
        "표준보개.짜임" => Some("관계들"),
        _ => None,
    };
    let (index, pin) = args.iter().enumerate().find_map(|(index, arg)|
        arg.resolved_pin.as_deref().filter(|pin| only_pin != Some(*pin)).map(|pin| (index, pin)))?;
    let reads_pins = matches!(canonical, "추가" | "토막내기" | "묶음값" | "살피기" | "풀기" | "채우기"
            | "증명하기" | "방정식풀기" | "조작단계" | "가리키기" | "읽기" | "폐기하기" | "입력사상.알림결속" | "입력사상.만들기"
            | "씨에스브이.읽기" | "씨에스브이.쓰기" | "제이슨.읽기" | "제이슨.쓰기")
        || ["결정난수.", "표준보기.", "표준장면.", "표준보개.", "표준시간."].iter()
            .any(|owner| canonical.starts_with(owner))
        // 등록된 이름을 쓴 `붙이기`는 여기 오기 전에 풀린다. 남은 이름은 아무도 읽지 않는다.
        || (vc17::is_surface(canonical) && canonical != "붙이기")
        || source_snapshot::resolve(canonical).is_some()
        || crate::bytes::BytesConversion::from_registered_surface(canonical).is_some()
        || fixed_named_builtin_pins(canonical, args).is_some();
    let known = is_call_without_signature(canonical)
        || minimal_stdlib_sigs().iter().any(|sig| sig.name == canonical);
    if (reads_pins && only_pin.is_none()) || !known { return None; }
    // `((물 = 1) 아님)`: 같은지 물으려던 `=`가 이름표로 읽힌 것이다.
    let guide = if matches!(canonical, "아님" | "아니다") {
        format!("같은지 물으려던 것이면 `=`를 `==`로 바꾸세요: `(({pin} == 값) {written})`. 이름표를 적으려던 것이면 `값`이라고 쓰거나 이름표를 빼세요") }
        else if let Some(only) = only_pin { format!("`{only}`{} 쓰거나 이름표를 빼세요", crate::name_particle(only, "라고")) }
        else if canonical == "붙이기" { "`앞차림`과 `뒤차림`, 또는 `글차림`과 `사이글`이라고 쓰거나 이름표를 빼세요".into() }
        else { "이름표를 빼고 값만 차례로 쓰세요".into() };
    Some((index, format!("E_CALL_PIN_UNKNOWN: `{written}`에는 `{pin}`{} 이름표가 없습니다. {guide}", crate::name_particle(pin, "라는"))))
}

/// 서명표에는 없지만 원문에서 부를 수 있는 셈씨. 작품을 잇는 쪽도 이 답을 쓴다.
pub fn is_call_without_signature(canonical: &str) -> bool {
    matches!(canonical, "셈수" | "있는가" | "없는가" | "가리키기" | "읽기" | "폐기하기")
}

/// A standard callable that needs exactly one value, whatever it may also take.
pub fn has_sole_required_pin(canonical: &str) -> bool {
    // The signature table is sealed with its cost rules, so it keeps `기준` as written.
    canonical == builtin::정렬 || minimal_stdlib_sigs().iter().any(|sig| sig.name == canonical
        && sig.params.iter().filter(|pin| !pin.ends_with('?')).count() == 1)
}

/// `((30도) 사인)`의 `도`는 조사로 읽혀 말없이 30라디안이 되었다. 수를 바로 적고 `도`를 붙인
/// 꼴만 거부하고, 이 판에서 도는 라디안 식을 알려 준다. 이름에 붙은 조사는 건드리지 않는다.
pub(crate) fn degree_argument(name: &str, written: &str, value: &str, particle: Option<&str>) -> Option<String> {
    if particle != Some("도")
        || !matches!(canonicalize_stdlib_alias(name), builtin::SIN | builtin::COS | builtin::TAN) { return None; }
    let number = value.trim_matches(|ch: char| ch.is_whitespace() || ch == '(' || ch == ')');
    let digits = number.strip_prefix('-').unwrap_or(number).trim_start();
    if !digits.starts_with(|ch: char| ch.is_ascii_digit())
        || !digits.chars().all(|ch| ch.is_ascii_digit() || ch == '.') { return None; }
    Some(format!("E_CALL_PARTICLE_UNREGISTERED: `{number}도`는 각도로 읽지 않습니다. `{written}`에는 라디안을 넣습니다. `(({number} * 3.141592653589793 / 180) 셈수로) {written}`처럼 고치세요"))
}

/// 거부 글이 권하는 받는자리. 서명표는 씨와 비용도 정하므로, 실제로 부르는 꼴과 다른 것은 여기서만 고쳐 적는다.
/// 빈칸이 든 말은 이름표가 아니라 그 자리에 넣을 것의 설명이다.
fn recommended_labels(canonical: &str, pins: &[&'static str], given: usize) -> Vec<&'static str> {
    match canonical {
        builtin::포함하나 => return vec!["글", "조각"],
        builtin::합치기 if given == 2 => return vec!["앞", "뒤"],
        builtin::짝맞춤 => return vec!["첫 열쇠", "첫 값", "다음 열쇠", "다음 값"],
        builtin::분위수 => return vec!["차림", "0부터 1까지의 수"],
        builtin::찾기 => return vec!["차림이나 짝맞춤", "자리 번호나 열쇠"],
        builtin::표준보기_장면 | builtin::표준보개_으뜸 if given < 2 => return vec![pins[0]],
        _ => {}
    }
    // 꼭 넣을 것과, 적은 값이 더 있으면 그 수만큼만 권한다.
    pins.iter().enumerate().filter(|(index, pin)| !pin.ends_with('?') || *index < given)
        .map(|(_, pin)| pin.trim_end_matches('?')).collect()
}

// 받는자리 순서와 이름은 기존 표준 등록에서 읽는다. 조사만 같은 차례로 적는다.
type ParticleSlots = &'static [&'static [&'static str]];
const BUILTIN_PARTICLES: &[(&str, ParticleSlots)] = &[
    (builtin::POWI, &[&["을", "를"], &["으로", "로"]]),
];

pub(crate) fn bind_builtin_particles(
    name: &str,
    written: &str,
    args: &mut [crate::ast::ArgBinding],
) -> bool {
    let Some((_, slots)) = BUILTIN_PARTICLES.iter().find(|(key, _)| {
        *key == written && *key == canonicalize_stdlib_alias(name)
    }) else { return false };
    if args.len() != slots.len() || args.iter().any(|arg| arg.resolved_pin.is_some()) {
        return false;
    }
    let Some(pins) = fixed_named_builtin_pins(name, args) else { return false };
    if pins.len() != slots.len() {
        return false;
    }

    // 모두 맞을 때만 바꾼다. 중복·누락은 원래 조사 위치에서 진단한다.
    let mut assigned = vec![false; slots.len()];
    let mut bindings = Vec::with_capacity(args.len());
    for arg in args.iter() {
        let Some(particle) = arg.josa.as_deref() else { return false };
        let Some(index) = slots.iter().position(|slot| slot.contains(&particle)) else {
            return false;
        };
        if assigned[index] {
            return false;
        }
        assigned[index] = true;
        bindings.push(pins[index]);
    }
    for (arg, pin) in args.iter_mut().zip(bindings) {
        arg.resolved_pin = Some(pin.to_owned());
        arg.josa = None;
        arg.binding_reason = crate::ast::BindingReason::UserFixed;
    }
    true
}

/// 조사가 등록되지 않은 여러 자리 표준 셈씨는 거부한다.
/// 조사를 스스로 읽는 `제이슨.읽기`는 그대로 둔다. `범위짓기`는 파서가 따로 읽어 여기 오지 않는다.
pub(crate) fn unregistered_particle(name: &str, written: &str, args: &[crate::ast::ArgBinding]) -> Option<(usize, String)> {
    let index = args.iter().position(|arg| arg.josa.is_some())?;
    let canonical = canonicalize_stdlib_alias(name);
    if canonical == builtin::제이슨_읽기 { return None; }
    let signatures = minimal_stdlib_sigs();
    let mut forms = signatures.iter().filter(|sig| sig.name == canonical).peekable();
    forms.peek()?;
    let forms = forms.collect::<Vec<_>>();
    // 받는자리가 하나인 꼴에는 바뀔 차례가 없다.
    if args.len() == 1 && forms.iter().any(|sig| sig.params.len() == 1) { return None; }
    // `(7.5의 반올림)`: only one pin must be given, so `~의` can mean nothing else.
    let sole = args.len() == 1 && has_sole_required_pin(canonical);
    if sole && args[index].josa.as_deref() == Some("의") { return None; }
    let pins = fixed_named_builtin_pins(canonical, args).filter(|pins| pins.len() > 1)
        .or_else(|| forms.iter().map(|sig| sig.params).find(|pins| pins.len() == args.len()))
        .or_else(|| forms.iter().map(|sig| sig.params).max_by_key(|pins| pins.len()))?;
    let labels = recommended_labels(canonical, pins, args.len());
    // 이름표를 받지 않는 `범위`·`짝맞춤`에는 차례만 권한다.
    let takes_labels = fixed_named_builtin_pins(canonical, args).is_none_or(|pins| !pins.is_empty())
        && !labels.iter().any(|label| label.contains(' '));
    let named = args.iter().zip(&labels).map(|(arg, pin)| {
        let mut arg = arg.clone();
        arg.josa = None;
        arg.resolved_pin = Some((*pin).to_owned());
        arg
    }).collect::<Vec<_>>();
    let guide = if canonical == builtin::무작위 && args.len() == 2 {
        "두 정수 사이에서 뽑으려면 (1, 6) 무작위정수처럼 최소와 최대를 적으세요. 무작위는 () 무작위처럼 값을 넣지 않습니다.".into()
    } else if sole { format!("`(값의 {written})`처럼 `의`로 쓰세요") }
        else if labels.len() < args.len().min(2) { format!("조사를 빼고 `(값, 값) {written}`처럼 값만 차례로 쓰세요") }
        else if takes_labels && unregistered_pin(canonical, written, &named).is_none() {
            format!("`({}) {written}`처럼 받는자리 이름을 쓰세요", labels.iter().map(|pin| format!("{pin}=값")).collect::<Vec<_>>().join(", "))
        } else { format!("조사를 빼고 `({}) {written}`의 차례로 값만 쓰세요", labels.join(", ")) };
    let particle = args[index].josa.as_deref().unwrap_or("");
    Some((index, format!("E_CALL_PARTICLE_UNREGISTERED: `{written}`에는 조사 `{particle}`의 받는자리가 정해져 있지 않습니다. {guide}")))
}

/// Return the canonical slot order without changing authored evaluation order.
/// Positional calls retain the existing admission and execution path.
pub fn fixed_named_builtin_order(name: &str, args: &[crate::ast::ArgBinding])
    -> Result<Option<Vec<usize>>, FixedNamedPinError>
{
    let Some(pins) = fixed_named_builtin_pins(name, args) else { return Ok(None) };
    if !args.iter().any(|arg| arg.resolved_pin.is_some()) {
        if canonicalize_stdlib_alias(name) == builtin::반올림 && args.len() != 1 {
            return Err(FixedNamedPinError { code:"E_CALL_ARGUMENT_COUNT", message:"E_CALL_ARGUMENT_COUNT: 반올림은 수 한 개를 받습니다. 추가 인자는 소수아래·방식 이름을 밝혀 주세요".into(), argument:None });
        }
        return Ok(None);
    }
    let ordinary = bh_trial_registration::contract(canonicalize_stdlib_alias(name))
        .filter(|contract| contract.roles == pins);
    if ordinary.is_some() && !bh_trial_registration::valid() {
        return Err(FixedNamedPinError { code: "E_DDL_PUBLIC_PROJECTION",
            message: "E_DDL_PUBLIC_PROJECTION: 표준 함수 등록의 정체와 받는자리가 일치하지 않습니다".into(), argument: None });
    }
    if pins.is_empty() {
        let canonical = canonicalize_stdlib_alias(name);
        if matches!(canonical, builtin::목록 | builtin::차림 | builtin::범위 | builtin::펼치기 | builtin::지니 | builtin::짝맞춤) {
            let argument = args.iter().position(|arg| arg.resolved_pin.is_some());
            let pin = argument.and_then(|index| args[index].resolved_pin.as_deref()).unwrap_or("");
            return Err(FixedNamedPinError { code: "E_CALL_PIN_UNKNOWN",
                message: format!("E_CALL_PIN_UNKNOWN: {name}의 '{pin}' 받는자리 이름이 등록되지 않았습니다. 이름을 빼고 원래 순서대로 위치 인자를 넘겨 주세요"),
                argument });
        }
        return Err(FixedNamedPinError { code:"E_CALL_PIN_UNKNOWN",
            message:format!("E_CALL_PIN_UNKNOWN: {name}의 고정 받는자리 이름이 아직 공급되지 않았습니다. 이름을 빼고 원래 순서대로 위치 인자를 넘겨 주세요"),
            argument:args.iter().position(|arg| arg.resolved_pin.is_some()) });
    }
    let example = pins.iter().map(|pin| format!("{pin}=값")).collect::<Vec<_>>().join(", ");
    let fail = |code, reason: String, argument| FixedNamedPinError {
        code, message: format!("{code}: {name}: {reason}. ({example})처럼 받는자리 이름을 쓰세요"), argument,
    };
    let mut slots = vec![None; pins.len()];
    for (index, arg) in args.iter().enumerate() {
        let Some(pin) = arg.resolved_pin.as_deref().filter(|_| arg.josa.is_none()) else {
            return Err(fail("E_CALL_PIN_MIXED", "위치·조사 인자와 이름 있는 인자를 섞을 수 없습니다".into(), Some(index)));
        };
        let slot = match ordinary {
            Some(contract) => contract.slot(pin),
            None => pins.iter().position(|name| *name == pin),
        };
        let Some(slot) = slot else {
            return Err(fail("E_CALL_PIN_UNKNOWN", format!("'{pin}' 받는자리가 없습니다"), Some(index)));
        };
        if slots[slot].replace(index).is_some() {
            return Err(fail("E_CALL_PIN_DUPLICATE", format!("'{pin}' 받는자리가 중복되었습니다"), Some(index)));
        }
    }
    if let Some(slot) = slots.iter().position(Option::is_none) {
        return Err(fail("E_CALL_REQUIRED_PIN_MISSING", format!("필수 받는자리 '{}'{particle} 빠졌습니다", pins[slot],
            particle = crate::name_particle(&pins[slot], "가")), None));
    }
    Ok(Some(slots.into_iter().map(Option::unwrap).collect()))
}

pub fn canonicalize_type_alias(name: &str) -> &str {
    let canonical = canonicalize_stdlib_alias(name.trim());
    match canonical {
        "논" | "bool" | "boolean" => "참거짓",
        "string" => "글",
        "목록" | "list" => "차림",
        "모둠" | "set" => "모음",
        "그림표" | "map" => "짝맞춤",
        "값꾸러미" | "pack" => "묶음",
        "none" | "non" => "없음",
        other => other,
    }
}

pub fn text_boundary_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::글자수, params: &["글"], ret: "정수" },
        FunctionSig { name: builtin::코드점수, params: &["글"], ret: "정수" },
        FunctionSig { name: builtin::코드점들, params: &["글"], ret: "(글)차림" },
    ]
}

pub fn string_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::UTF8바이트열로, params: &["글"], ret: "바이트열" },
        FunctionSig { name: builtin::UTF8NFC글로, params: &["바이트열"], ret: "글" },
        FunctionSig {
            name: builtin::길이,
            params: &["글"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::대문자로바꾸기,
            params: &["글"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::소문자로바꾸기,
            params: &["글"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::다듬기,
            params: &["글"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::되풀이하기,
            params: &["글", "횟수"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::합치기,
            params: &["앞", "뒤"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::포함하나,
            params: &["글", "패턴"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::시작하나,
            params: &["글", "패턴"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::끝나나,
            params: &["글", "패턴"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::자르기,
            params: &["글", "구분"],
            ret: "(글)차림",
        },
        FunctionSig {
            name: builtin::붙이기,
            params: &["(글)차림", "구분"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::글자뽑기,
            params: &["글", "번째"],
            ret: "글?",
        },
        FunctionSig {
            name: builtin::숫자로,
            params: &["글"],
            ret: "수?",
        },
        FunctionSig {
            name: builtin::글로,
            params: &["값"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::찾기,
            params: &["글", "찾을글"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::바꾸기,
            params: &["글", "원본", "바꿀것"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::글바꾸기,
            params: &["글", "인덱스", "새글"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::글바꾸기_감탄,
            params: &["글", "인덱스", "새글"],
            ret: "글",
        },
    ]
}

pub fn regex_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::정규맞추기,
            params: &["대상", "패턴"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::정규찾기,
            params: &["대상", "패턴"],
            ret: "글?",
        },
        FunctionSig {
            name: builtin::정규캡처하기,
            params: &["대상", "패턴"],
            ret: "(글)차림",
        },
        FunctionSig {
            name: builtin::정규이름캡처하기,
            params: &["대상", "패턴"],
            ret: "(글, 글)짝맞춤",
        },
        FunctionSig {
            name: builtin::정규바꾸기,
            params: &["대상", "패턴", "바꿈"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::정규나누기,
            params: &["대상", "패턴"],
            ret: "(글)차림",
        },
    ]
}

pub fn language_core_collection_constructor_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::목록,
            params: &["요소들..."],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::차림,
            params: &["요소들..."],
            ret: "(T)차림",
        },
    ]
}

pub fn list_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::차림_값,
            params: &["대상", "i"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::차림_바꾼값,
            params: &["대상", "i", "값"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::토막내기,
            params: &["차림", "시작", "끝"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::들어있나,
            params: &["차림", "값"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::찾아보기,
            params: &["차림", "값"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::번째,
            params: &["차림", "인덱스"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::길이,
            params: &["차림"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::범위,
            params: &["시작", "끝", "간격?"],
            ret: "(수)차림",
        },
        FunctionSig {
            name: builtin::표준_범위,
            params: &["시작", "끝", "끝포함"],
            ret: "(수)차림",
        },
        FunctionSig {
            name: builtin::첫번째,
            params: &["차림"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::마지막,
            params: &["차림"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::뒤집기,
            params: &["차림"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::추가,
            params: &["차림", "요소"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::제거,
            params: &["차림", "인덱스"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::붙이기,
            params: &["(T)차림", "(T)차림"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::펼치기,
            params: &["((T)차림)차림"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::정렬,
            params: &["차림", "기준"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::거르기,
            params: &["차림", "조건"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::변환,
            params: &["차림", "함수"],
            ret: "(U)차림",
        },
        FunctionSig {
            name: builtin::바꾸기,
            params: &["차림", "함수"],
            ret: "(U)차림",
        },
        FunctionSig {
            name: builtin::각각돌며,
            params: &["차림", "함수"],
            ret: "공",
        },
        FunctionSig {
            name: builtin::합치기,
            params: &["차림", "초기", "함수"],
            ret: "U",
        },
    ]
}

pub fn container_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::모음,
            params: &["요소들..."],
            ret: "(T)모음",
        },
        FunctionSig {
            name: builtin::짝맞춤,
            params: &["열쇠", "값", "..."],
            ret: "(K, V)짝맞춤",
        },
        FunctionSig {
            name: builtin::짝맞춤_값,
            params: &["짝맞춤", "열쇠"],
            ret: "값?",
        },
        FunctionSig {
            name: builtin::짝맞춤_필수값,
            params: &["짝맞춤", "열쇠"],
            ret: "값",
        },
        FunctionSig {
            name: builtin::짝맞춤_바꾼값,
            params: &["짝맞춤", "열쇠", "값"],
            ret: "(K, V)짝맞춤",
        },
    ]
}

pub fn stream_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::흐름_만들기,
            params: &["용량", "초기값차림?"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름_밀어넣기,
            params: &["흐름", "값"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름_차림,
            params: &["흐름"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::흐름_최근값,
            params: &["흐름"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::흐름_길이,
            params: &["흐름"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::흐름_용량,
            params: &["흐름"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::흐름_비우기,
            params: &["흐름"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름_잘라보기,
            params: &["흐름", "개수"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::이력_만들기,
            params: &["용량", "초기값차림?"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::이력_밀어넣기,
            params: &["흐름", "값"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::이력_차림,
            params: &["흐름"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::이력_최근값,
            params: &["흐름"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::이력_길이,
            params: &["흐름"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::이력_용량,
            params: &["흐름"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::이력_비우기,
            params: &["흐름"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::이력_잘라보기,
            params: &["흐름", "개수"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::흐름만들기,
            params: &["용량", "초기값차림?"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름넣기,
            params: &["흐름", "값"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름추가,
            params: &["흐름", "값"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름값들,
            params: &["흐름"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::흐름최근,
            params: &["흐름"],
            ret: "T?",
        },
        FunctionSig {
            name: builtin::흐름길이,
            params: &["흐름"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::흐름용량,
            params: &["흐름"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::흐름비우기,
            params: &["흐름"],
            ret: "흐름",
        },
        FunctionSig {
            name: builtin::흐름잘라보기,
            params: &["흐름", "개수"],
            ret: "(T)차림",
        },
        FunctionSig {
            name: builtin::흐름최근N,
            params: &["흐름", "개수"],
            ret: "(T)차림",
        },
    ]
}

pub fn input_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::입력키,
            params: &[],
            ret: "글",
        },
        FunctionSig {
            name: builtin::입력키_질문,
            params: &[],
            ret: "글?",
        },
        FunctionSig {
            name: builtin::입력키_감탄,
            params: &[],
            ret: "글",
        },
        FunctionSig {
            name: builtin::눌렸나,
            params: &["키"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::막눌렸나,
            params: &["키"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::입력사상_만들기,
            params: &["묶음?"],
            ret: "입력사상",
        },
        FunctionSig {
            name: builtin::입력사상_방향,
            params: &["입력사상"],
            ret: "(정수)차림",
        },
        FunctionSig {
            name: builtin::입력사상_동작,
            params: &["입력사상", "이름"],
            ret: "참거짓",
        },
    ]
}

pub fn grid_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::격자_만들기,
            params: &["너비", "높이", "기본값"],
            ret: "격자",
        },
        FunctionSig {
            name: builtin::격자_너비,
            params: &["격자"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::격자_높이,
            params: &["격자"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::격자_값,
            params: &["격자", "x", "y"],
            ret: "값?",
        },
        FunctionSig {
            name: builtin::격자_바꾼값,
            params: &["격자", "x", "y", "값"],
            ret: "격자",
        },
        FunctionSig {
            name: builtin::격자_안인가,
            params: &["격자", "x", "y"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::격자_막혔나,
            params: &["격자", "x", "y", "막힌값들"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::격자_길찾기,
            params: &["격자", "시작x", "시작y", "목표x", "목표y", "막힌값들"],
            ret: "((정수)차림)차림",
        },
    ]
}

pub fn block_piece_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::블록조각_만들기,
            params: &["칸들"],
            ret: "블록조각",
        },
        FunctionSig {
            name: builtin::블록조각_칸목록,
            params: &["블록조각"],
            ret: "((정수)차림)차림",
        },
        FunctionSig {
            name: builtin::블록조각_이동,
            params: &["블록조각", "dx", "dy"],
            ret: "블록조각",
        },
        FunctionSig {
            name: builtin::블록조각_회전,
            params: &["블록조각", "방향"],
            ret: "블록조각",
        },
        FunctionSig {
            name: builtin::블록조각_충돌_질문,
            params: &["블록조각", "격자", "막힌값들"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::블록조각_고정,
            params: &["블록조각", "격자", "값"],
            ret: "격자",
        },
    ]
}

pub fn physics_1d_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::물리1D_위치갱신,
            params: &["위치", "속도", "dt"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::물리1D_속도갱신,
            params: &["속도", "가속도", "dt"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::물리1D_탄성충돌1D,
            params: &["질량1", "속도1", "질량2", "속도2"],
            ret: "(수)차림",
        },
    ]
}

pub fn resource_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::자원,
            params: &["글"],
            ret: "자원핸들",
        },
        FunctionSig {
            name: builtin::자료_열기,
            params: &["자원핸들"],
            ret: "묶음",
        },
    ]
}

/// The registered JSON read pins accept explicit labels and their particles.
#[doc(hidden)]
pub fn json_read_argument_pin(arg: &crate::ArgBinding) -> Option<&str> {
    arg.resolved_pin.as_deref().or_else(|| match arg.josa.as_deref() {
        Some("을" | "를") => Some("글"),
        Some("로" | "으로") => Some("씨"),
        _ => None,
    })
}

pub fn data_text_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::씨에스브이_읽기, params: &["글", "열들"], ret: "(씨에스브이읽기씨, 자료글실패씨)맺음" },
        FunctionSig { name: builtin::씨에스브이_쓰기, params: &["열들", "행들"], ret: "(글, 자료글실패씨)맺음" },
        FunctionSig { name: builtin::제이슨_읽기, params: &["글", "씨"], ret: "(값, 자료글실패씨)맺음" },
        FunctionSig { name: builtin::제이슨_쓰기, params: &["값"], ret: "(글, 자료글실패씨)맺음" },
    ]
}

pub fn deterministic_random_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::결정난수_만들기, params: &["씨앗", "흐름", "예산"], ret: "(결정난수상태씨, 결정난수실패씨)맺음" },
        FunctionSig { name: builtin::결정난수_범위정수, params: &["난수", "최소", "최대", "예산"], ret: "(결정난수결과씨, 결정난수실패씨)맺음" },
        FunctionSig { name: builtin::결정난수_참거짓, params: &["난수", "예산"], ret: "(결정난수결과씨, 결정난수실패씨)맺음" },
        FunctionSig { name: builtin::결정난수_하나뽑기, params: &["난수", "후보", "예산"], ret: "(결정난수결과씨, 결정난수실패씨)맺음" },
        FunctionSig { name: builtin::결정난수_섞기, params: &["난수", "차림", "예산"], ret: "(결정난수결과씨, 결정난수실패씨)맺음" },
        FunctionSig { name: builtin::결정난수_눈금값, params: &["난수", "시작", "눈금", "개수", "예산"], ret: "(결정난수결과씨, 결정난수실패씨)맺음" },
    ]
}

pub fn random_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::무작위,
            params: &[],
            ret: "수",
        },
        FunctionSig {
            name: builtin::무작위정수,
            params: &["최소", "최대"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::무작위선택,
            params: &["차림"],
            ret: "T",
        },
        FunctionSig {
            name: builtin::주사위씨_만들기,
            params: &["시앗"],
            ret: "주사위씨",
        },
        FunctionSig {
            name: builtin::주사위씨_뽑기,
            params: &["주사위씨", "최소", "최대"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::주사위씨_실수뽑기,
            params: &["주사위씨", "최소", "최대"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::주사위씨_골라뽑기,
            params: &["주사위씨", "후보"],
            ret: "T",
        },
        FunctionSig {
            name: builtin::무작위가방_만들기,
            params: &["시앗", "후보들"],
            ret: "무작위가방",
        },
        FunctionSig {
            name: builtin::무작위가방_꺼내기,
            params: &["무작위가방"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::무작위가방_미리보기,
            params: &["무작위가방", "개수"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::무작위가방_남은것,
            params: &["무작위가방"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::무작위가방_비었나,
            params: &["무작위가방"],
            ret: "참거짓",
        },
    ]
}

pub fn grid_game_state_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::격자게임상태_초기화,
            params: &[],
            ret: "격자게임상태",
        },
        FunctionSig {
            name: builtin::격자게임상태_만들기,
            params: &["상태"],
            ret: "격자게임상태",
        },
        FunctionSig {
            name: builtin::격자게임상태_상태,
            params: &["격자게임상태"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::격자게임상태_틱,
            params: &["격자게임상태"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::격자게임상태_상태인가,
            params: &["격자게임상태", "상태"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::격자게임상태_바꾸기,
            params: &["격자게임상태", "상태"],
            ret: "격자게임상태",
        },
        FunctionSig {
            name: builtin::격자게임상태_멈춤,
            params: &["격자게임상태"],
            ret: "격자게임상태",
        },
        FunctionSig {
            name: builtin::격자게임상태_재개,
            params: &["격자게임상태"],
            ret: "격자게임상태",
        },
    ]
}

pub fn grid_game_playable_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::테트로미노_이름목록,
            params: &[],
            ret: "(글)차림",
        },
        FunctionSig {
            name: builtin::테트로미노_만들기,
            params: &["이름"],
            ret: "블록조각",
        },
        FunctionSig {
            name: builtin::테트로미노_목록,
            params: &[],
            ret: "(블록조각)차림",
        },
        FunctionSig {
            name: builtin::격자줄_찬줄목록,
            params: &["격자", "빈값"],
            ret: "(정수)차림",
        },
        FunctionSig {
            name: builtin::격자줄_지우기,
            params: &["격자", "빈값"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::낙하조각_만들기,
            params: &["조각", "x", "y"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::낙하조각_조각,
            params: &["낙하조각"],
            ret: "블록조각",
        },
        FunctionSig {
            name: builtin::낙하조각_위치,
            params: &["낙하조각"],
            ret: "(정수)차림",
        },
        FunctionSig {
            name: builtin::낙하조각_배치,
            params: &["낙하조각"],
            ret: "((정수)차림)차림",
        },
        FunctionSig {
            name: builtin::낙하조각_이동,
            params: &["낙하조각", "dx", "dy"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::낙하조각_회전,
            params: &["낙하조각", "방향"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::격자게임_놓을수있나,
            params: &["낙하조각", "격자", "막힌값들"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::격자게임_입력적용,
            params: &["낙하조각", "입력사상"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::격자게임_중력틱,
            params: &["낙하조각"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::격자게임_고정,
            params: &["낙하조각", "격자", "값"],
            ret: "격자",
        },
        FunctionSig {
            name: builtin::격자게임_스폰,
            params: &["조각", "x", "y"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::격자게임_다음조각,
            params: &["무작위가방"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::격자게임_한틱,
            params: &["격자게임세션", "입력사상"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::격자게임_회전시도,
            params: &["낙하조각", "격자", "막힌값들", "방향"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::격자게임홀드_초기화,
            params: &[],
            ret: "격자게임홀드",
        },
        FunctionSig {
            name: builtin::격자게임홀드_칸,
            params: &["격자게임홀드"],
            ret: "블록조각|없음",
        },
        FunctionSig {
            name: builtin::격자게임홀드_썼나,
            params: &["격자게임홀드"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::격자게임홀드_교체,
            params: &["격자게임홀드", "낙하조각", "무작위가방", "x", "y"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::격자게임홀드_초기화턴,
            params: &["격자게임홀드"],
            ret: "격자게임홀드",
        },
        FunctionSig {
            name: builtin::격자게임점수_초기화,
            params: &[],
            ret: "격자게임점수",
        },
        FunctionSig {
            name: builtin::격자게임점수_더하기,
            params: &["격자게임점수", "지운줄수"],
            ret: "격자게임점수",
        },
        FunctionSig {
            name: builtin::격자게임점수_점수,
            params: &["격자게임점수"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::격자게임점수_줄수,
            params: &["격자게임점수"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::격자게임점수_레벨,
            params: &["격자게임점수"],
            ret: "정수",
        },
        FunctionSig {
            name: builtin::격자게임세션_만들기,
            params: &["격자", "가방", "상태", "점수", "낙하조각"],
            ret: "격자게임세션",
        },
        FunctionSig {
            name: builtin::격자게임세션_격자,
            params: &["격자게임세션"],
            ret: "격자",
        },
        FunctionSig {
            name: builtin::격자게임세션_가방,
            params: &["격자게임세션"],
            ret: "무작위가방",
        },
        FunctionSig {
            name: builtin::격자게임세션_상태,
            params: &["격자게임세션"],
            ret: "격자게임상태",
        },
        FunctionSig {
            name: builtin::격자게임세션_점수,
            params: &["격자게임세션"],
            ret: "격자게임점수",
        },
        FunctionSig {
            name: builtin::격자게임세션_낙하조각,
            params: &["격자게임세션"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::격자게임세션_바꾸기,
            params: &["격자게임세션", "격자", "가방", "상태", "점수", "낙하조각"],
            ret: "격자게임세션",
        },
        FunctionSig {
            name: builtin::격자게임보기_칸목록,
            params: &["격자게임세션", "빈값", "낙하값"],
            ret: "(묶음)차림",
        },
        FunctionSig {
            name: builtin::격자게임보기_문자판,
            params: &["격자게임세션", "빈값", "낙하값"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::격자게임보기_상태요약,
            params: &["격자게임세션"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::격자게임보기_유령조각,
            params: &["격자게임세션", "막힌값들"],
            ret: "낙하조각",
        },
        FunctionSig {
            name: builtin::격자게임보기_유령보개목록,
            params: &[
                "격자게임세션",
                "빈값",
                "낙하값",
                "유령값",
                "칸크기",
                "막힌값들",
            ],
            ret: "(묶음)차림",
        },
        FunctionSig {
            name: builtin::격자게임보기_보개목록,
            params: &["격자게임세션", "빈값", "낙하값", "칸크기"],
            ret: "(묶음)차림",
        },
        FunctionSig {
            name: builtin::격자게임보기_보개크기,
            params: &["격자게임세션", "칸크기"],
            ret: "묶음",
        },
    ]
}

pub fn list_extrema_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::MIN, params: &["차림"], ret: "수" },
        FunctionSig { name: builtin::MAX, params: &["차림"], ret: "수" },
    ]
}

pub fn scalar_math_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::ABS, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::MIN, params: &["수", "수"], ret: "수" },
        FunctionSig { name: builtin::MAX, params: &["수", "수"], ret: "수" },
        FunctionSig { name: builtin::CLAMP, params: &["수", "수", "수"], ret: "수" },
        FunctionSig { name: builtin::SQRT, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::SIN, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::COS, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::TAN, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::ASIN, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::ACOS, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::ATAN, params: &["수"], ret: "수" },
        FunctionSig { name: builtin::ATAN2, params: &["수", "수"], ret: "수" },
        FunctionSig { name: builtin::POWI, params: &["수", "수"], ret: "수" },
        FunctionSig { name: builtin::제곱, params: &["수"], ret: "수" },
    ]
}

/// T24 public statistical producers. Concrete result units are bound by the
/// caller's statically issued column dimensions, not by the runtime result.
pub fn is_t24_statistics(name: &str) -> bool {
    matches!(name, builtin::표본분산 | builtin::표준편차 | builtin::상관계수
        | builtin::표준편차셈수 | builtin::상관계수셈수 | builtin::짝자료통계 | builtin::짝자료통계셈수)
}

pub fn t24_statistics_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig { name: builtin::표본분산, params: &["차림"], ret: "(나눔수,글)맺음" },
        FunctionSig { name: builtin::표준편차, params: &["차림"], ret: "(정확수,글)맺음" },
        FunctionSig { name: builtin::상관계수, params: &["차림","차림"], ret: "(정확수,글)맺음" },
        FunctionSig { name: builtin::표준편차셈수, params: &["차림"], ret: "(8셈수,글)맺음" },
        FunctionSig { name: builtin::상관계수셈수, params: &["차림","차림"], ret: "(8셈수,글)맺음" },
        FunctionSig { name: builtin::짝자료통계, params: &["차림","차림"], ret: "(묶음,글)맺음" },
        FunctionSig { name: builtin::짝자료통계셈수, params: &["차림","차림"], ret: "(묶음,글)맺음" },
    ]
}

pub fn math_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::바닥,
            params: &["수"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::천장,
            params: &["수"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::반올림,
            params: &["수", "소수아래?", "방식?"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::합계,
            params: &["차림"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::평균,
            params: &["차림"],
            ret: "수?",
        },
        FunctionSig {
            name: builtin::지니,
            params: &["(수)차림"],
            ret: "수?",
        },
        FunctionSig {
            name: builtin::분위수,
            params: &["(수)차림", "p(0..1)", "mode?"],
            ret: "수?",
        },
        FunctionSig {
            name: builtin::적분_오일러,
            params: &["값", "변화율", "dt"],
            ret: "값",
        },
        FunctionSig {
            name: builtin::적분_반암시적오일러,
            params: &["위치", "속도", "가속도", "dt"],
            ret: "(위치, 속도)",
        },
        FunctionSig {
            name: builtin::적분_속도베를레,
            params: &["위치", "속도", "가속도", "다음가속도", "dt"],
            ret: "(다음위치, 다음속도)",
        },
        FunctionSig {
            name: builtin::적분_속도_베를레,
            params: &["위치", "속도", "가속도", "다음가속도", "dt"],
            ret: "(다음위치, 다음속도)",
        },
        FunctionSig {
            name: builtin::보간_선형,
            params: &["시작", "끝", "t(0..1)"],
            ret: "값",
        },
        FunctionSig {
            name: builtin::보간_계단,
            params: &["시작", "끝", "t", "문턱"],
            ret: "값",
        },
        FunctionSig {
            name: builtin::필터_이동평균,
            params: &["창", "새값"],
            ret: "(창, 평균)",
        },
        FunctionSig {
            name: builtin::필터_지수평활,
            params: &["이전", "새값", "alpha(0..1)"],
            ret: "값",
        },
        FunctionSig {
            name: builtin::미분_중앙차분,
            params: &["수식값", "변수", "점", "스텝"],
            ret: "(근사값, 오차추정, 사용한방법)",
        },
        FunctionSig {
            name: builtin::적분_사다리꼴,
            params: &["수식값", "변수", "시작", "끝", "스텝"],
            ret: "(근사값, 오차추정, 사용한방법)",
        },
        FunctionSig {
            name: builtin::수치해_이분법,
            params: &["수식값", "변수", "하한", "상한", "반복횟수"],
            ret: "(근, 잔차, 반복횟수, 사용한방법)",
        },
        FunctionSig {
            name: builtin::다항식_풀기,
            params: &["수식값", "변수"],
            ret: "풀이결과",
        },
        FunctionSig {
            name: builtin::선형부등식_풀기,
            params: &["조건들", "변수"],
            ret: "묶음",
        },
    ]
}

pub fn pack_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::묶음값,
            params: &["묶음", "열쇠"],
            ret: "값?",
        },
        FunctionSig {
            name: builtin::키목록,
            params: &["묶음"],
            ret: "(글)차림",
        },
        FunctionSig {
            name: builtin::값목록,
            params: &["묶음"],
            ret: "(값)차림",
        },
        FunctionSig {
            name: builtin::쌍목록,
            params: &["묶음"],
            ret: "(차림)차림",
        },
        FunctionSig {
            name: builtin::합치기,
            params: &["묶음", "묶음"],
            ret: "묶음",
        },
    ]
}

pub fn transform_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::채우기,
            params: &["무늬", "주입"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::풀기,
            params: &["식", "주입"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::정리하기,
            params: &["식"],
            ret: "식",
        },
        FunctionSig {
            name: builtin::전개하기,
            params: &["식"],
            ret: "식",
        },
        FunctionSig {
            name: builtin::인수분해하기,
            params: &["식"],
            ret: "식",
        },
        FunctionSig {
            name: builtin::미분하기,
            params: &["식", "옵션"],
            ret: "식",
        },
        FunctionSig {
            name: builtin::적분하기,
            params: &["식", "옵션"],
            ret: "식",
        },
        FunctionSig {
            name: builtin::동치인가,
            params: &["왼쪽", "오른쪽"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::잇기,
            params: &["왼쪽", "오른쪽"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::증명하기,
            params: &["증명요청"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::방정식풀기,
            params: &["관계"],
            ret: "묶음",
        },
    ]
}

pub fn connect_relation_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::이음관계_관계목록,
            params: &["이음관계"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_정규화,
            params: &["이음관계"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_방정식목록,
            params: &["이음관계"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_방정식화,
            params: &["이음관계"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_값관계목록,
            params: &["방정식묶음", "값들"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_값주입,
            params: &["방정식묶음", "값들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀기,
            params: &["이음관계", "값들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀이값목록,
            params: &["방정식묶음", "풀이결과"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_풀이원복,
            params: &["방정식묶음", "풀이결과"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_범위위반목록,
            params: &["풀이원복결과", "범위들"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_범위검사,
            params: &["풀이원복결과", "범위들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위위반목록,
            params: &["이음관계", "값들", "범위들"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위검사,
            params: &["이음관계", "값들", "범위들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위행목록,
            params: &["이음관계", "값들", "범위들"],
            ret: "차림",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위보고서,
            params: &["이음관계", "값들", "범위들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_보고서문자표,
            params: &["보고서"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위문자표,
            params: &["이음관계", "값들", "범위들"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위케이스,
            params: &["케이스"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위스위트,
            params: &["케이스들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위스위트문자표,
            params: &["스위트"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위스위트상세문자표,
            params: &["스위트"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위실행상세문자표,
            params: &["케이스들"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위스위트요약,
            params: &["스위트"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위실행요약,
            params: &["케이스들"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위스위트판정,
            params: &["요약"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::이음관계_풀고범위실행판정,
            params: &["케이스들"],
            ret: "묶음",
        },
    ]
}

pub fn logic_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::그리고,
            params: &["왼쪽", "오른쪽"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::또는,
            params: &["왼쪽", "오른쪽"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::아님,
            params: &["값"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::아니다,
            params: &["값"],
            ret: "참거짓",
        },
    ]
}

pub fn age1_runtime_function_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::살피기,
            params: &["세움", "값들"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::시작하기,
            params: &["대상?"],
            ret: "없음",
        },
        FunctionSig {
            name: builtin::넘어가기,
            params: &["대상?"],
            ret: "없음",
        },
        FunctionSig {
            name: builtin::불러오기,
            params: &["대상?"],
            ret: "없음",
        },
        FunctionSig {
            name: builtin::처음으로,
            params: &["상태머신"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::지금상태,
            params: &["상태머신", "상태"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::다음으로,
            params: &["상태머신", "상태"],
            ret: "글",
        },
        FunctionSig {
            name: builtin::열림_풀이_확인,
            params: &["질의"],
            ret: "참거짓",
        },
        FunctionSig {
            name: builtin::반례찾기,
            params: &["질의"],
            ret: "묶음",
        },
        FunctionSig {
            name: builtin::해찾기,
            params: &["질의"],
            ret: "묶음",
        },
    ]
}

pub fn numeric_type_constructor_sigs() -> Vec<FunctionSig> {
    vec![
        FunctionSig {
            name: builtin::수,
            params: &["값"],
            ret: "수",
        },
        FunctionSig {
            name: builtin::바른수,
            params: &["값"],
            ret: "바른수",
        },
        FunctionSig {
            name: builtin::나눔수,
            params: &["분자", "분모"],
            ret: "나눔수",
        },
        FunctionSig {
            name: builtin::곱수,
            params: &["값"],
            ret: "곱수",
        },
    ]
}

/// RD-123/RD-518: 기본 결과표 생성은 입력 받는자리가 없다.

// Owner-adopted D1 issuance policy A. Raw32 material was drawn once by the
// responsible standard-view owner; spelling/content hashes are NOT identities.
// Immutable v1: append successors; never replace this entry or resolve latest.
const RESULT_TABLE_D1_V1: &str = include_str!("stdlib/result_table_registration_r1.json");
const RESULT_TABLE_D1_V1_SHA256: &str = "0168cdc420b86e65ba4cfb62ad2e0cb185410b6b870143d5287bf8dbc19c2673";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultTablePinRole { Time, Columns }

/// Checked material only. This does not activate public dispatch or certify
/// independent review. No Deserialize or caller-supplied identity constructor.
#[derive(Clone, Debug)]
pub struct CheckedResultTableDescriptor {
    owner: [u8;32], definition: [u8;32], pins: [[u8;32];2], version: u32,
}
impl CheckedResultTableDescriptor {
    pub fn owner(&self) -> &[u8;32] { &self.owner }
    pub fn definition(&self) -> &[u8;32] { &self.definition }
    pub fn version(&self) -> u32 { self.version }
    pub fn pin(&self, role: ResultTablePinRole) -> &[u8;32] {
        &self.pins[match role { ResultTablePinRole::Time=>0, ResultTablePinRole::Columns=>1 }]
    }
    pub fn check_owned_pin(&self, definition: &[u8;32], pin: &[u8;32], role: ResultTablePinRole) -> bool {
        definition == &self.definition && pin == self.pin(role)
    }
    pub fn result_type(&self) -> crate::TypeRef { crate::TypeRef::Named("보기값".into()) }
    /// Both roles are optional and singular. No len-1 positional heuristic.
    pub fn argument_slots(&self, roles: &[ResultTablePinRole]) -> Result<[Option<usize>;2], String> {
        let mut slots=[None,None];
        for (index,role) in roles.iter().enumerate() {
            let slot=match role {ResultTablePinRole::Time=>0,ResultTablePinRole::Columns=>1};
            if slots[slot].replace(index).is_some() {return Err("결과표의 같은 받는자리를 두 번 지정했습니다".into());}
        }
        Ok(slots)
    }
}

/// Inspection bytes are not a capability and cannot mint a registry record.
pub fn result_table_registration_material(version:u32) -> Option<(&'static str,&'static str)> {
    match version {1=>Some((RESULT_TABLE_D1_V1,RESULT_TABLE_D1_V1_SHA256)),_=>None}
}
fn result_table_raw_id(text:&str) -> Result<[u8;32],String> {
    if text.len()!=64 || !text.bytes().all(|c|c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return Err("등록 정체는 정확한 소문자 raw32 표기여야 합니다".into());
    }
    let mut id=[0u8;32];
    for (i,pair) in text.as_bytes().chunks_exact(2).enumerate() {
        let digit=|b:u8| if b<=b'9' {b-b'0'} else {b-b'a'+10};
        id[i]=digit(pair[0])*16+digit(pair[1]);
    }
    if id==[0;32] {return Err("영 정체를 발급할 수 없습니다".into());}
    Ok(id)
}
fn validate_result_table_record(raw:&str, digest:&str, reserved:&[[u8;32]]) -> Result<CheckedResultTableDescriptor,String> {
    let fail=||"결과표 등록 자료의 소유·판본·역할·무결성이 맞지 않습니다".to_string();
    let hash=ddonirang_core::bytes::ByteSequence::new(raw.as_bytes().to_vec()).content_sha256();
    let actual=hash.iter().map(|b|format!("{b:02x}")).collect::<String>();
    if actual!=digest {return Err(fail());}
    let value:serde_json::Value=serde_json::from_str(raw).map_err(|_|fail())?;
    let object=value.as_object().ok_or_else(fail)?;
    if object.len()!=6 || value["version"]!=1 || value["callable"]!="표준보기.결과표" || value["result"]!="보기값" {return Err(fail());}
    let owner=result_table_raw_id(value["owner"].as_str().ok_or_else(fail)?)?;
    let definition=result_table_raw_id(value["definition"].as_str().ok_or_else(fail)?)?;
    let rows=value["pins"].as_array().ok_or_else(fail)?;
    if rows.len()!=2 {return Err(fail());}
    let mut pins=[[0;32];2];
    for (i,(role,spelling,expectation)) in [("time","시간","existing_time_policy"),("columns","열들","nonempty_ordered_direct_root_public_observations")].iter().enumerate() {
        let row=&rows[i];
        if row.as_object().ok_or_else(fail)?.len()!=6 || row["definition"]!=value["definition"]
            || row["role"]!=*role || row["spelling"]!=*spelling || row["optional"]!=true || row["expectation"]!=*expectation {return Err(fail());}
        pins[i]=result_table_raw_id(row["identity"].as_str().ok_or_else(fail)?)?;
    }
    let mut used=std::collections::BTreeSet::new();
    for id in [owner,definition,pins[0],pins[1]] {
        if reserved.contains(&id) || !used.insert(id) {return Err("등록 정체가 다른 역할·owner와 충돌합니다".into());}
    }
    Ok(CheckedResultTableDescriptor {owner,definition,pins,version:1})
}
/// Exact lookup only. The reserved set belongs to the integration owner; the
/// returned descriptor cannot authenticate an arbitrary AST/function spelling.
pub fn lookup_result_table_registration(owner:&[u8;32], definition:&[u8;32], version:u32,
    digest:&str, reserved:&[[u8;32]]) -> Result<CheckedResultTableDescriptor,String> {
    let (raw,fixed_digest)=result_table_registration_material(version).ok_or("결과표 등록 판본이 없습니다")?;
    if digest!=fixed_digest {return Err("결과표 등록 자료의 정확한 해시가 필요합니다".into());}
    let checked=validate_result_table_record(raw,fixed_digest,reserved)?;
    if checked.owner()!=owner || checked.definition()!=definition {return Err("결과표 등록 owner/정의가 다릅니다".into());}
    Ok(checked)
}

#[cfg(test)]
mod result_table_d1_tests {
    use super::*;
    fn checked()->CheckedResultTableDescriptor {validate_result_table_record(RESULT_TABLE_D1_V1,RESULT_TABLE_D1_V1_SHA256,&[]).unwrap()}
    fn altered(mut edit:impl FnMut(&mut serde_json::Value))->bool {
        let mut row:serde_json::Value=serde_json::from_str(RESULT_TABLE_D1_V1).unwrap();edit(&mut row);
        let raw=serde_json::to_string(&row).unwrap();
        let hash=ddonirang_core::bytes::ByteSequence::new(raw.as_bytes().to_vec()).content_sha256();
        let digest=hash.iter().map(|b|format!("{b:02x}")).collect::<String>();
        validate_result_table_record(&raw,&digest,&[]).is_err()
    }
    #[test] fn result_table_d1_exact_lookup_and_no_latest_fallback() {
        let c=checked();
        let v=lookup_result_table_registration(c.owner(),c.definition(),1,RESULT_TABLE_D1_V1_SHA256,&[]).unwrap();
        assert_eq!(v.definition(),c.definition());
        assert!(lookup_result_table_registration(c.owner(),c.definition(),2,RESULT_TABLE_D1_V1_SHA256,&[]).is_err());
        assert!(lookup_result_table_registration(c.owner(),c.definition(),1,"bad",&[]).is_err());
        assert!(lookup_result_table_registration(&[1;32],c.definition(),1,RESULT_TABLE_D1_V1_SHA256,&[]).is_err());
        assert!(lookup_result_table_registration(c.owner(),&[1;32],1,RESULT_TABLE_D1_V1_SHA256,&[]).is_err());
    }
    #[test] fn result_table_d1_owned_roles_and_independent_optional_slots() {
        let c=checked();use ResultTablePinRole::*;
        assert!(c.check_owned_pin(c.definition(),c.pin(Time),Time));
        assert!(!c.check_owned_pin(c.definition(),c.pin(Time),Columns));
        assert!(!c.check_owned_pin(&[1;32],c.pin(Time),Time));
        assert_eq!(c.argument_slots(&[]).unwrap(),[None,None]);
        assert_eq!(c.argument_slots(&[Columns]).unwrap(),[None,Some(0)]);
        assert_eq!(c.argument_slots(&[Columns,Time]).unwrap(),[Some(1),Some(0)]);
        assert!(c.argument_slots(&[Time,Time]).is_err());
        assert_eq!(c.result_type(),crate::TypeRef::Named("보기값".into()));
    }
    #[test] fn result_table_d1_rejects_zero_collision_and_reowned_pin() {
        assert!(altered(|r|r["owner"]=serde_json::json!("0".repeat(64))));
        assert!(altered(|r|r["pins"][1]["identity"]=r["pins"][0]["identity"].clone()));
        assert!(altered(|r|r["pins"][1]["definition"]=r["owner"].clone()));
        assert!(altered(|r|r["pins"][1]["optional"]=serde_json::json!(false)));
        let c=checked();
        for id in [*c.owner(),*c.definition(),*c.pin(ResultTablePinRole::Time),*c.pin(ResultTablePinRole::Columns)] {
            assert!(validate_result_table_record(RESULT_TABLE_D1_V1,RESULT_TABLE_D1_V1_SHA256,&[id]).is_err());
        }
        assert!(validate_result_table_record(RESULT_TABLE_D1_V1,"bad",&[]).is_err());
    }
}

pub fn view_function_sigs() -> Vec<FunctionSig> {
    vec![FunctionSig { name:builtin::표준보기_막대, params:&["열들","단위","이름"], ret:"보기값" },
    FunctionSig { name:builtin::표준보기_흩어진점, params:&["가로","세로"], ret:"보기값" },
    FunctionSig { name:builtin::표준보기_흩어진점, params:&["가로","세로","단위"], ret:"보기값" },
    FunctionSig { name:builtin::표준보기_시간선, params:&["열들","단위"], ret:"보기값" },
    FunctionSig { name:builtin::표준보기_좌표선, params:&["가로","세로"], ret:"보기값" },FunctionSig { name:builtin::표준장면_원, params:&["중심","반지름"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_선분, params:&["처음","끝"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_다각형, params:&["꼭짓점들"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_글, params:&["자리","내용"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_평면, params:&["요소들","가로범위","세로범위"], ret:"장면값" },
    FunctionSig { name:builtin::표준시간_공통, params:&[], ret:"보개시간값" },
    FunctionSig { name:builtin::표준시간_고정마디, params:&["번호"], ret:"보개시간값" },
    FunctionSig { name:builtin::표준시간_상대마디, params:&["차이"], ret:"보개시간값" },
    FunctionSig { name:builtin::표준보기_장면, params:&["장면","시간"], ret:"보기값" },
    FunctionSig {
        name: builtin::표준보기_결과표,
        params: &["시간"],
        ret: "보기값",
    }, FunctionSig {
        name: builtin::표준보개_으뜸,
        params: &["보기","시간"],
        ret: "으뜸보개관계값",
    }, FunctionSig {
        name: builtin::표준보개_겹,
        params: &["보기", "기준", "순서","시간"],
        ret: "겹보개관계값",
    }, FunctionSig {
        name: builtin::표준보개_곁,
        params: &["보기", "자리","시간"],
        ret: "곁보개관계값",
    }, FunctionSig {
        name: builtin::표준보개_돋,
        params: &["대상", "보기법","시간"],
        ret: "돋보개관계값",
    }, FunctionSig {
        name: builtin::표준보개_짜임,
        params: &["관계들"],
        ret: "보개짜임값",
    }, FunctionSig { name:builtin::표준장면_그림, params:&["그림쓸감","가로범위","세로범위"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_면, params:&["꼭짓점들"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_카메라, params:&["자리","바라봄","위","투영","시야각"], ret:"장면요소값" },
    FunctionSig { name:builtin::표준장면_입체, params:&["요소들","카메라"], ret:"장면값" }]
}

/// Alpha2 logical snapshot query. Legacy physical input signatures are unchanged.
pub fn logical_input_function_sigs() -> Vec<FunctionSig> {
    vec![FunctionSig { name: builtin::입력사상_사건들, params: &[], ret: "(묶음)차림" },
        // A3-P4 PROVISIONAL explicit source-owned logical delivery bridge.
        FunctionSig {name:builtin::입력사상_알림결속,params:&["채널","알림씨","받는이"],ret:"없음"},
        FunctionSig {name:builtin::조작단계,params:&["순서"],ret:"글"},
        FunctionSig { name: builtin::누른키들, params: &[], ret: "(글)차림" }]
}

pub fn minimal_stdlib_sigs() -> Vec<FunctionSig> {
    let mut out = Vec::new();
    out.extend(string_function_sigs());
    out.extend(text_boundary_function_sigs());
    out.extend(source_snapshot::EXPORTS.iter().map(|export| export.signature.clone()));
    out.extend(regex_function_sigs());
    out.extend(language_core_collection_constructor_sigs());
    out.extend(list_function_sigs());
    out.extend(container_function_sigs());
    out.extend(stream_function_sigs());
    out.extend(input_function_sigs());
    out.extend(grid_function_sigs());
    out.extend(block_piece_function_sigs());
    out.extend(physics_1d_function_sigs());
    out.extend(resource_function_sigs());
    out.extend(data_text_function_sigs());
    out.extend(random_function_sigs());
    out.extend(deterministic_random_function_sigs());
    out.extend(grid_game_state_function_sigs());
    out.extend(grid_game_playable_function_sigs());
    out.extend(math_function_sigs());
    out.extend(t24_statistics_function_sigs());
    out.extend(list_extrema_function_sigs());
    out.extend(scalar_math_function_sigs());
    out.extend(pack_function_sigs());
    out.extend(transform_function_sigs());
    out.extend(connect_relation_function_sigs());
    out.extend(logic_function_sigs());
    out.extend(age1_runtime_function_sigs());
    out.extend(numeric_type_constructor_sigs());
    out.extend(view_function_sigs());
    out.extend(logical_input_function_sigs());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdlib_includes_list_and_string() {
        let sigs = minimal_stdlib_sigs();
        assert!(sigs.iter().any(|s| s.name == "목록"));
        assert!(sigs.iter().any(|s| s.name == "차림"));
        assert!(sigs.iter().any(|s| s.name == "차림.값"));
        assert!(sigs.iter().any(|s| s.name == "흐름.만들기"));
        assert!(sigs.iter().any(|s| s.name == "흐름.밀어넣기"));
        assert!(sigs.iter().any(|s| s.name == "흐름.차림"));
        assert!(sigs.iter().any(|s| s.name == "흐름.비우기"));
        assert!(sigs.iter().any(|s| s.name == "흐름.잘라보기"));
        assert!(sigs.iter().any(|s| s.name == "이력.만들기"));
        assert!(sigs.iter().any(|s| s.name == "이력.밀어넣기"));
        assert!(sigs.iter().any(|s| s.name == "이력.차림"));
        assert!(sigs.iter().any(|s| s.name == "이력.비우기"));
        assert!(sigs.iter().any(|s| s.name == "이력.잘라보기"));
        assert!(sigs.iter().any(|s| s.name == "첫번째"));
        assert!(sigs.iter().any(|s| s.name == "정렬"));
        assert!(sigs.iter().any(|s| s.name == "포함하나"));
        assert!(sigs.iter().any(|s| s.name == "숫자로"));
        assert!(sigs.iter().any(|s| s.name == "지니"));
        assert!(sigs.iter().any(|s| s.name == "분위수"));
        assert!(sigs.iter().any(|s| s.name == "글바꾸기!"));
        assert!(sigs.iter().any(|s| s.name == "묶음값"));
        assert!(sigs.iter().any(|s| s.name == "키목록"));
        assert!(sigs.iter().any(|s| s.name == "주사위씨.만들기"));
        assert!(sigs.iter().any(|s| s.name == "주사위씨.뽑기"));
        assert!(sigs.iter().any(|s| s.name == "시작하기"));
        assert!(sigs.iter().any(|s| s.name == "넘어가기"));
        assert!(sigs.iter().any(|s| s.name == "불러오기"));
        assert!(sigs.iter().any(|s| s.name == "수"));
        assert!(sigs.iter().any(|s| s.name == "바른수"));
        assert!(!sigs.iter().any(|s| s.name == "큰바른수"));
        assert!(sigs.iter().any(|s| s.name == "나눔수"));
        assert!(sigs.iter().any(|s| s.name == "곱수"));
    }

    #[test]
    fn collection_constructor_is_language_core_not_stdlib_provider() {
        let list_sigs = list_function_sigs();
        assert!(!list_sigs.iter().any(|sig| sig.name == "목록"));
        assert!(!list_sigs.iter().any(|sig| sig.name == "차림"));

        let callable_surface = minimal_stdlib_sigs();
        assert!(callable_surface.iter().any(|sig| sig.name == "목록"));
        assert!(callable_surface.iter().any(|sig| sig.name == "차림"));
    }

    #[test]
    fn signature_types_use_canonical_applied_source_shape() {
        let sigs = minimal_stdlib_sigs();
        for sig in sigs {
            assert!(!sig.params.iter().any(|param| param.contains('<')), "{}", sig.name);
            assert!(!sig.ret.contains('<'), "{}", sig.name);
        }
    }

    #[test]
    fn numeric_root_finding_v1_stdlib_signature_is_preserved() {
        let sigs = minimal_stdlib_sigs();
        let sig = sigs
            .iter()
            .find(|sig| sig.name == "수치해.이분법")
            .expect("수치해.이분법 signature");
        assert_eq!(
            sig.params,
            &["수식값", "변수", "하한", "상한", "반복횟수"]
        );
        assert_eq!(sig.ret, "(근, 잔차, 반복횟수, 사용한방법)");
    }

    #[test]
    fn polynomial_solve_minimum_v1_stdlib_signature_is_preserved() {
        let sigs = minimal_stdlib_sigs();
        let sig = sigs
            .iter()
            .find(|sig| sig.name == "다항식.풀기")
            .expect("다항식.풀기 signature");
        assert_eq!(sig.params, &["수식값", "변수"]);
        assert_eq!(sig.ret, "풀이결과");
    }

    #[test]
    fn linear_inequality_solve_minimum_v1_stdlib_signature_is_preserved() {
        let sigs = minimal_stdlib_sigs();
        let sig = sigs
            .iter()
            .find(|sig| sig.name == "선형부등식.풀기")
            .expect("선형부등식.풀기 signature");
        assert_eq!(sig.params, &["조건들", "변수"]);
        assert_eq!(sig.ret, "묶음");
    }

    #[test]
    fn connect_jitgi_stdlib_signature_is_preserved() {
        let sigs = minimal_stdlib_sigs();
        let sig = sigs
            .iter()
            .find(|sig| sig.name == "잇기")
            .expect("잇기 signature");
        assert_eq!(sig.params, &["왼쪽", "오른쪽"]);
        assert_eq!(sig.ret, "묶음");
    }

    #[test]
    fn connect_endpoint_normalize_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.관계목록", &["이음관계"][..], "차림"),
            ("이음관계.정규화", &["이음관계"][..], "묶음"),
            ("이음관계.방정식목록", &["이음관계"][..], "차림"),
            ("이음관계.방정식화", &["이음관계"][..], "묶음"),
            ("이음관계.값관계목록", &["방정식묶음", "값들"][..], "차림"),
            ("이음관계.값주입", &["방정식묶음", "값들"][..], "묶음"),
            ("이음관계.풀기", &["이음관계", "값들"][..], "묶음"),
            (
                "이음관계.풀이값목록",
                &["방정식묶음", "풀이결과"][..],
                "차림",
            ),
            ("이음관계.풀이원복", &["방정식묶음", "풀이결과"][..], "묶음"),
            (
                "이음관계.범위위반목록",
                &["풀이원복결과", "범위들"][..],
                "차림",
            ),
            ("이음관계.범위검사", &["풀이원복결과", "범위들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_formula_relation_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.방정식목록", &["이음관계"][..], "차림"),
            ("이음관계.방정식화", &["이음관계"][..], "묶음"),
            ("이음관계.값관계목록", &["방정식묶음", "값들"][..], "차림"),
            ("이음관계.값주입", &["방정식묶음", "값들"][..], "묶음"),
            ("이음관계.풀기", &["이음관계", "값들"][..], "묶음"),
            (
                "이음관계.풀이값목록",
                &["방정식묶음", "풀이결과"][..],
                "차림",
            ),
            ("이음관계.풀이원복", &["방정식묶음", "풀이결과"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_result_remap_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "이음관계.풀이값목록",
                &["방정식묶음", "풀이결과"][..],
                "차림",
            ),
            ("이음관계.풀이원복", &["방정식묶음", "풀이결과"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_boundary_value_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.값관계목록", &["방정식묶음", "값들"][..], "차림"),
            ("이음관계.값주입", &["방정식묶음", "값들"][..], "묶음"),
            ("이음관계.풀기", &["이음관계", "값들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_explicit_solve_stdlib_signature_is_preserved() {
        let sigs = minimal_stdlib_sigs();
        let sig = sigs
            .iter()
            .find(|sig| sig.name == "이음관계.풀기")
            .expect("이음관계.풀기 signature");
        assert_eq!(sig.params, &["이음관계", "값들"]);
        assert_eq!(sig.ret, "묶음");
    }

    #[test]
    fn connect_endpoint_unit_boundary_stdlib_signatures_stay_existing_surface() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.값관계목록", &["방정식묶음", "값들"][..], "차림"),
            ("이음관계.값주입", &["방정식묶음", "값들"][..], "묶음"),
            ("이음관계.풀이원복", &["방정식묶음", "풀이결과"][..], "묶음"),
            ("이음관계.풀기", &["이음관계", "값들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_boundary_range_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "이음관계.범위위반목록",
                &["풀이원복결과", "범위들"][..],
                "차림",
            ),
            ("이음관계.범위검사", &["풀이원복결과", "범위들"][..], "묶음"),
            (
                "이음관계.풀고범위위반목록",
                &["이음관계", "값들", "범위들"][..],
                "차림",
            ),
            (
                "이음관계.풀고범위검사",
                &["이음관계", "값들", "범위들"][..],
                "묶음",
            ),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_explicit_solve_range_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "이음관계.풀고범위위반목록",
                &["이음관계", "값들", "범위들"][..],
                "차림",
            ),
            (
                "이음관계.풀고범위검사",
                &["이음관계", "값들", "범위들"][..],
                "묶음",
            ),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_range_report_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "이음관계.풀고범위행목록",
                &["이음관계", "값들", "범위들"][..],
                "차림",
            ),
            (
                "이음관계.풀고범위보고서",
                &["이음관계", "값들", "범위들"][..],
                "묶음",
            ),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_range_text_report_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.보고서문자표", &["보고서"][..], "글"),
            (
                "이음관계.풀고범위문자표",
                &["이음관계", "값들", "범위들"][..],
                "글",
            ),
            ("이음관계.풀고범위케이스", &["케이스"][..], "묶음"),
            ("이음관계.풀고범위스위트", &["케이스들"][..], "묶음"),
            ("이음관계.풀고범위스위트문자표", &["스위트"][..], "글"),
            ("이음관계.풀고범위스위트상세문자표", &["스위트"][..], "글"),
            ("이음관계.풀고범위실행상세문자표", &["케이스들"][..], "글"),
            ("이음관계.풀고범위스위트요약", &["스위트"][..], "묶음"),
            ("이음관계.풀고범위실행요약", &["케이스들"][..], "묶음"),
            ("이음관계.풀고범위스위트판정", &["요약"][..], "묶음"),
            ("이음관계.풀고범위실행판정", &["케이스들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.풀고범위케이스", &["케이스"][..], "묶음"),
            ("이음관계.풀고범위스위트", &["케이스들"][..], "묶음"),
            ("이음관계.풀고범위스위트문자표", &["스위트"][..], "글"),
            ("이음관계.풀고범위스위트상세문자표", &["스위트"][..], "글"),
            ("이음관계.풀고범위실행상세문자표", &["케이스들"][..], "글"),
            ("이음관계.풀고범위스위트요약", &["스위트"][..], "묶음"),
            ("이음관계.풀고범위실행요약", &["케이스들"][..], "묶음"),
            ("이음관계.풀고범위스위트판정", &["요약"][..], "묶음"),
            ("이음관계.풀고범위실행판정", &["케이스들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_detail_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.풀고범위스위트상세문자표", &["스위트"][..], "글"),
            ("이음관계.풀고범위실행상세문자표", &["케이스들"][..], "글"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_summary_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.풀고범위스위트요약", &["스위트"][..], "묶음"),
            ("이음관계.풀고범위실행요약", &["케이스들"][..], "묶음"),
            ("이음관계.풀고범위스위트판정", &["요약"][..], "묶음"),
            ("이음관계.풀고범위실행판정", &["케이스들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_check_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("이음관계.풀고범위스위트판정", &["요약"][..], "묶음"),
            ("이음관계.풀고범위실행판정", &["케이스들"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_grid_closure_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for name in [
            "격자.만들기",
            "격자.너비",
            "격자.높이",
            "격자.값",
            "격자.바꾼값",
            "격자.안인가",
            "격자.막혔나",
            "격자.길찾기",
        ] {
            assert!(sigs.iter().any(|sig| sig.name == name), "{name}");
        }
    }

    #[test]
    fn std_unit_closure_physics_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for name in ["물리1d.위치갱신", "물리1d.속도갱신", "물리1d.탄성충돌1d"] {
            assert!(sigs.iter().any(|sig| sig.name == name), "{name}");
        }
    }

    #[test]
    fn std_input_map_closure_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("입력키", &[][..], "글"),
            ("입력키?", &[][..], "글?"),
            ("입력키!", &[][..], "글"),
            ("입력사상.만들기", &["묶음?"][..], "입력사상"),
            ("입력사상.방향", &["입력사상"][..], "(정수)차림"),
            ("입력사상.동작", &["입력사상", "이름"][..], "참거짓"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_block_piece_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("블록조각.만들기", &["칸들"][..], "블록조각"),
            ("블록조각.칸목록", &["블록조각"][..], "((정수)차림)차림"),
            ("블록조각.이동", &["블록조각", "dx", "dy"][..], "블록조각"),
            ("블록조각.회전", &["블록조각", "방향"][..], "블록조각"),
            (
                "블록조각.충돌?",
                &["블록조각", "격자", "막힌값들"][..],
                "참거짓",
            ),
            ("블록조각.고정", &["블록조각", "격자", "값"][..], "격자"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_random_bag_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("무작위가방.만들기", &["시앗", "후보들"][..], "무작위가방"),
            ("무작위가방.꺼내기", &["무작위가방"][..], "묶음"),
            ("무작위가방.미리보기", &["무작위가방", "개수"][..], "차림"),
            ("무작위가방.남은것", &["무작위가방"][..], "차림"),
            ("무작위가방.비었나", &["무작위가방"][..], "참거짓"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_grid_game_state_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("격자게임상태.초기화", &[][..], "격자게임상태"),
            ("격자게임상태.만들기", &["상태"][..], "격자게임상태"),
            ("격자게임상태.상태", &["격자게임상태"][..], "글"),
            ("격자게임상태.틱", &["격자게임상태"][..], "정수"),
            (
                "격자게임상태.상태인가",
                &["격자게임상태", "상태"][..],
                "참거짓",
            ),
            (
                "격자게임상태.바꾸기",
                &["격자게임상태", "상태"][..],
                "격자게임상태",
            ),
            ("격자게임상태.멈춤", &["격자게임상태"][..], "격자게임상태"),
            ("격자게임상태.재개", &["격자게임상태"][..], "격자게임상태"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_tetromino_catalog_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("테트로미노.이름목록", &[][..], "(글)차림"),
            ("테트로미노.만들기", &["이름"][..], "블록조각"),
            ("테트로미노.목록", &[][..], "(블록조각)차림"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_grid_line_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("격자줄.찬줄목록", &["격자", "빈값"][..], "(정수)차림"),
            ("격자줄.지우기", &["격자", "빈값"][..], "묶음"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_falling_piece_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            ("낙하조각.만들기", &["조각", "x", "y"][..], "낙하조각"),
            ("낙하조각.조각", &["낙하조각"][..], "블록조각"),
            ("낙하조각.위치", &["낙하조각"][..], "(정수)차림"),
            ("낙하조각.배치", &["낙하조각"][..], "((정수)차림)차림"),
            ("낙하조각.이동", &["낙하조각", "dx", "dy"][..], "낙하조각"),
            ("낙하조각.회전", &["낙하조각", "방향"][..], "낙하조각"),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_grid_game_playable_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for name in [
            "격자게임.놓을수있나",
            "격자게임.입력적용",
            "격자게임.중력틱",
            "격자게임.고정",
            "격자게임.스폰",
            "격자게임.다음조각",
            "격자게임.한틱",
            "격자게임.회전시도",
            "격자게임홀드.초기화",
            "격자게임홀드.칸",
            "격자게임홀드.썼나",
            "격자게임홀드.교체",
            "격자게임홀드.초기화턴",
            "격자게임점수.초기화",
            "격자게임점수.더하기",
            "격자게임점수.점수",
            "격자게임점수.줄수",
            "격자게임점수.레벨",
            "격자게임세션.만들기",
            "격자게임세션.격자",
            "격자게임세션.가방",
            "격자게임세션.상태",
            "격자게임세션.점수",
            "격자게임세션.낙하조각",
            "격자게임세션.바꾸기",
            "격자게임보기.칸목록",
            "격자게임보기.문자판",
            "격자게임보기.상태요약",
            "격자게임보기.유령조각",
            "격자게임보기.유령보개목록",
            "격자게임보기.보개목록",
            "격자게임보기.보개크기",
        ] {
            assert!(sigs.iter().any(|sig| sig.name == name), "{name}");
        }
    }

    #[test]
    fn std_grid_game_view_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "격자게임보기.칸목록",
                &["격자게임세션", "빈값", "낙하값"][..],
                "(묶음)차림",
            ),
            (
                "격자게임보기.문자판",
                &["격자게임세션", "빈값", "낙하값"][..],
                "글",
            ),
            ("격자게임보기.상태요약", &["격자게임세션"][..], "묶음"),
            (
                "격자게임보기.보개목록",
                &["격자게임세션", "빈값", "낙하값", "칸크기"][..],
                "(묶음)차림",
            ),
            (
                "격자게임보기.보개크기",
                &["격자게임세션", "칸크기"][..],
                "묶음",
            ),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_grid_game_bogae_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "격자게임보기.보개목록",
                &["격자게임세션", "빈값", "낙하값", "칸크기"][..],
                "(묶음)차림",
            ),
            (
                "격자게임보기.보개크기",
                &["격자게임세션", "칸크기"][..],
                "묶음",
            ),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn std_grid_game_rules_stdlib_signatures_are_preserved() {
        let sigs = minimal_stdlib_sigs();
        for (name, params, ret) in [
            (
                "격자게임.회전시도",
                &["낙하조각", "격자", "막힌값들", "방향"][..],
                "묶음",
            ),
            ("격자게임홀드.초기화", &[][..], "격자게임홀드"),
            ("격자게임홀드.칸", &["격자게임홀드"][..], "블록조각|없음"),
            ("격자게임홀드.썼나", &["격자게임홀드"][..], "참거짓"),
            (
                "격자게임홀드.교체",
                &["격자게임홀드", "낙하조각", "무작위가방", "x", "y"][..],
                "묶음",
            ),
            (
                "격자게임홀드.초기화턴",
                &["격자게임홀드"][..],
                "격자게임홀드",
            ),
            (
                "격자게임보기.유령조각",
                &["격자게임세션", "막힌값들"][..],
                "낙하조각",
            ),
            (
                "격자게임보기.유령보개목록",
                &[
                    "격자게임세션",
                    "빈값",
                    "낙하값",
                    "유령값",
                    "칸크기",
                    "막힌값들",
                ][..],
                "(묶음)차림",
            ),
        ] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(sig.params, params, "{name} params");
            assert_eq!(sig.ret, ret, "{name} ret");
        }
    }

    #[test]
    fn velocity_verlet_stdlib_surface_acceptance_v1_signature_is_present() {
        let sigs = minimal_stdlib_sigs();
        for name in ["적분.속도베를레", "적분.속도_베를레"] {
            let sig = sigs
                .iter()
                .find(|sig| sig.name == name)
                .unwrap_or_else(|| panic!("{name} signature"));
            assert_eq!(
                sig.params,
                &["위치", "속도", "가속도", "다음가속도", "dt"],
                "{name} params"
            );
            assert_eq!(sig.ret, "(다음위치, 다음속도)", "{name} ret");
        }
        assert_eq!(
            canonicalize_stdlib_alias("적분.속도_베를레"),
            "적분.속도베를레"
        );
    }

    #[test]
    fn canonicalize_stdlib_aliases_map_to_single_canonical_names() {
        assert_eq!(canonicalize_stdlib_alias("길이세기"), "길이");
        assert_eq!(canonicalize_stdlib_alias("값뽑기"), "차림.값");
        assert_eq!(canonicalize_stdlib_alias("번째"), "차림.값");
        assert_eq!(canonicalize_stdlib_alias("흐름만들기"), "흐름.만들기");
        assert_eq!(canonicalize_stdlib_alias("흐름추가"), "흐름.밀어넣기");
        assert_eq!(canonicalize_stdlib_alias("흐름값들"), "흐름.차림");
        assert_eq!(canonicalize_stdlib_alias("흐름최근"), "흐름.최근값");
        assert_eq!(canonicalize_stdlib_alias("흐름비우기"), "흐름.비우기");
        assert_eq!(canonicalize_stdlib_alias("흐름잘라보기"), "흐름.잘라보기");
        assert_eq!(canonicalize_stdlib_alias("흐름최근N"), "흐름.잘라보기");
        assert_eq!(canonicalize_stdlib_alias("이력.만들기"), "흐름.만들기");
        assert_eq!(
            canonicalize_stdlib_alias("이력.밀어넣기"),
            "흐름.밀어넣기"
        );
        assert_eq!(canonicalize_stdlib_alias("이력.차림"), "흐름.차림");
        assert_eq!(canonicalize_stdlib_alias("이력.최근값"), "흐름.최근값");
        assert_eq!(canonicalize_stdlib_alias("이력.길이"), "흐름.길이");
        assert_eq!(canonicalize_stdlib_alias("이력.용량"), "흐름.용량");
        assert_eq!(canonicalize_stdlib_alias("이력.비우기"), "흐름.비우기");
        assert_eq!(
            canonicalize_stdlib_alias("이력.잘라보기"),
            "흐름.잘라보기"
        );
        assert_eq!(canonicalize_stdlib_alias("절댓값"), "절댓값");
        assert_eq!(canonicalize_stdlib_alias("최솟값"), "최솟값");
        assert_eq!(canonicalize_stdlib_alias("지니계수"), "지니");
        assert_eq!(canonicalize_stdlib_alias("백분위수"), "분위수");
        assert_eq!(
            canonicalize_stdlib_alias("적분.속도_베를레"),
            "적분.속도베를레"
        );
        for (alias, name) in [("json.읽기", "제이슨.읽기"), ("json.쓰기", "제이슨.쓰기"), ("csv.읽기", "씨에스브이.읽기"), ("csv.쓰기", "씨에스브이.쓰기")] {
            assert_eq!(canonicalize_stdlib_alias(alias), name);
        }
        assert_eq!(canonicalize_stdlib_alias("json"), "json");
        assert_eq!(canonicalize_stdlib_alias("fixed64"), "셈수");
        assert_eq!(canonicalize_stdlib_alias("sim_num"), "셈수");
        assert_eq!(canonicalize_stdlib_alias("셈수"), "셈수");
        assert_eq!(canonicalize_stdlib_alias("셈수2"), "셈수");
        assert_eq!(canonicalize_stdlib_alias("셈수4"), "셈수");
        assert_eq!(canonicalize_stdlib_alias("셈수8"), "셈수");
        assert_eq!(canonicalize_stdlib_alias("int"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("int64"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("정수"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("바른수1"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("바른수2"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("바른수4"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("바른수8"), "바른수");
        assert_eq!(canonicalize_stdlib_alias("bigint"), "bigint");
        assert_eq!(canonicalize_stdlib_alias("big_int"), "big_int");
        assert_eq!(canonicalize_stdlib_alias("유리수"), "나눔수");
        assert_eq!(canonicalize_stdlib_alias("rational"), "나눔수");
        assert_eq!(canonicalize_stdlib_alias("ratio"), "나눔수");
        assert_eq!(canonicalize_stdlib_alias("frac"), "나눔수");
        assert_eq!(canonicalize_stdlib_alias("factor"), "곱수");
        assert_eq!(canonicalize_stdlib_alias("factorized"), "곱수");
        assert_eq!(canonicalize_stdlib_alias("primepow"), "곱수");
        assert_eq!(canonicalize_stdlib_alias("쓸감"), "자원");
        assert_eq!(canonicalize_stdlib_alias("겹차림.형상"), "텐서.형상");
        assert_eq!(canonicalize_stdlib_alias("겹차림.자료"), "텐서.자료");
        assert_eq!(canonicalize_stdlib_alias("겹차림.배치"), "텐서.배치");
        assert_eq!(canonicalize_stdlib_alias("겹차림.값"), "텐서.값");
        assert_eq!(canonicalize_stdlib_alias("겹차림.바꾼값"), "텐서.바꾼값");
        assert_eq!(
            canonicalize_stdlib_alias("너머.시각.지금"),
            "열림.시각.지금"
        );
        assert_eq!(
            canonicalize_stdlib_alias("효과.호스트FFI.호출"),
            "열림.호스트FFI.호출"
        );
        assert_eq!(canonicalize_stdlib_alias("바깥.GPU.실행"), "열림.GPU.실행");
        assert_eq!(
            canonicalize_stdlib_alias("너머.풀이.확인"),
            "열림.풀이.확인"
        );
        assert_eq!(canonicalize_stdlib_alias("차림.값"), "차림.값");
    }

    #[test]
    fn canonicalize_type_aliases_map_to_single_canonical_names() {
        assert_eq!(canonicalize_type_alias(" bool "), "참거짓");
        assert_eq!(canonicalize_type_alias("논"), "참거짓");
        assert_eq!(canonicalize_type_alias("string"), "글");
        assert_eq!(canonicalize_type_alias("none"), "없음");
        assert_eq!(canonicalize_type_alias("non"), "없음");
        assert_eq!(canonicalize_type_alias("list"), "차림");
        assert_eq!(canonicalize_type_alias("목록"), "차림");
        assert_eq!(canonicalize_type_alias("set"), "모음");
        assert_eq!(canonicalize_type_alias("모둠"), "모음");
        assert_eq!(canonicalize_type_alias("map"), "짝맞춤");
        assert_eq!(canonicalize_type_alias("그림표"), "짝맞춤");
        assert_eq!(canonicalize_type_alias("pack"), "묶음");
        assert_eq!(canonicalize_type_alias("값꾸러미"), "묶음");
        assert_eq!(canonicalize_type_alias("fixed64"), "셈수");
        assert_eq!(canonicalize_type_alias("rational"), "나눔수");
        assert_eq!(canonicalize_type_alias("factorized"), "곱수");
    }
}

pub(crate) const V1_SOLVER_UNSUPPORTED_CODE: &str = "E_V1_PUBLIC_SOLVER_UNSUPPORTED";
pub(crate) const V1_SOLVER_UNSUPPORTED_MESSAGE: &str = "이 수치풀이 호출은 V1에서는 지원 안 함";

pub(crate) fn is_deferred_v1_solver(name: &str) -> bool {
    matches!(
        name,
        "수치풀이.브렌트구간근"
            | "수치풀이.룬게쿠타4고정풀이"
            | "수치풀이.심프슨적분"
            | "수치풀이.엘유연립풀이"
    )
}

#[cfg(test)]
mod fixed_named_pin_tests {
    use super::*;
    use crate::ast::{ExprKind, Stmt};

    fn order(source: &str) -> Result<Option<Vec<usize>>, FixedNamedPinError> {
        let program = crate::parse_v25_with_mode(source, "main.ddn", crate::parser::ParseMode::Strict).unwrap();
        let Stmt::Show { expr, .. } = program.root_stmts.last().unwrap() else { panic!("show") };
        let ExprKind::Call { args, func } = &expr.kind else { panic!("call") };
        fixed_named_builtin_order(func, args)
    }

    #[test]
    fn fixed_named_slots_keep_authored_order_separate() {
        assert_eq!(order("(7,2) 나눔수 보여주기.").unwrap(), None);
        assert_eq!(order("(분모=2, 분자=7) 나눔수 보여주기.").unwrap(), Some(vec![1,0]));
        assert_eq!(order("(t=1, 끝=10, 시작=0) 보간.선형 보여주기.").unwrap(), Some(vec![2,1,0]));
        assert_eq!(order("(대상=\"abc\") 길이 보여주기.").unwrap(), Some(vec![0]));
        assert_eq!(order("(대상=차림[1,2]) 길이 보여주기.").unwrap(), Some(vec![0]));
        assert_eq!(order("(1,5) 범위 보여주기.").unwrap(), None);
        assert_eq!(order("(차림[1,2], (값|-> 값)) 바꾸기 보여주기.").unwrap(), None);
        assert_eq!(order("(함수=(값|-> 값), 차림=차림[1,2]) 바꾸기 보여주기.").unwrap(), Some(vec![1,0]));
        assert_eq!(order("(차림=차림[1,2], 바꿀셈씨=글로) 바꾸기 보여주기.").unwrap(), None);
        assert_eq!(order("(글=\"aba\", 찾을글=\"a\", 바꿀글=\"X\") 바꾸기 보여주기.").unwrap(), None);
    }

    #[test]
    fn invalid_named_pins_fail_closed() {
        for (source, code) in [
            ("(여분=3) sin 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(분자=1, 분자=2) 나눔수 보여주기.", "E_CALL_PIN_DUPLICATE"),
            ("(분모=2) 나눔수 보여주기.", "E_CALL_REQUIRED_PIN_MISSING"),
            ("(분자=1,2) 나눔수 보여주기.", "E_CALL_PIN_MIXED"),
            ("(여분1=0,여분2=1) atan2 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(여분=\"abc\") 길이 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(글=\"abc\") 길이 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(여분=1) 목록 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(여분=1) 차림 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(여분=1,끝=5) 범위 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(여분=차림[차림[1]]) 펼치기 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(여분=차림[1,2,3]) 지니 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(열쇠=\"a\",값=1) 짝맞춤 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(차림=차림[1,2], 여분=(값|-> 값)) 바꾸기 보여주기.", "E_CALL_PIN_UNKNOWN"),
            ("(차림=차림[1,2], 차림=(값|-> 값)) 바꾸기 보여주기.", "E_CALL_PIN_DUPLICATE"),
            ("(차림=차림[1,2]) 바꾸기 보여주기.", "E_CALL_REQUIRED_PIN_MISSING"),
            ("(차림=차림[1,2], (값|-> 값)) 바꾸기 보여주기.", "E_CALL_PIN_MIXED"),
        ] {
            assert_eq!(order(source).unwrap_err().code, code, "{source}");
        }
    }
}
