//! 원문에 적은 씨 이름이 있는 씨인지 실행 전에 본다.
//! 씨의 정체나 저장 꼴은 만들지 않는다.
use crate::ast::*;
use std::collections::HashSet;
use std::sync::OnceLock;

/// 표준 셈씨의 결과씨에 나오지 않지만 엔진이 읽는 씨와 씨앗 종류.
const EXTRA_NAMES: &[&str] = &[
    "값", "수", "셈수", "8셈수", "바른수", "큰바른수", "나눔수", "정확수", "곱수", "글", "바이트열",
    "참거짓", "없음", "세움값", "상태머신값", "차림", "모음", "짝맞춤", "묶음", "자원", "자원핸들",
    "수식값", "글무늬", "글무늬값", "세움", "상태머신", "이음관계", "정규식", "텐서씨", "있없", "맺음", "가리킴", "가리킴안됨", "좌표값", "보임",
    "보개관계값", "움직씨", "셈씨", "이음씨", "갈래씨", "흐름씨", "맞물림씨", "일때씨", "어찌씨",
    "알림씨", "임자", "이름씨", "고름씨", "묶음씨", "바탕씨", "바꿀셈씨", "관계씨", "구조씨", "말씨",
    "세움씨", "씨앗", "샘",
    // 일본어 원문의 바탕 씨. `resolve_j1_type_roles`가 나중에 바꾼다.
    "有理数", "真偽", "整数",
];

/// 결과씨 자리에 적힌 칸 이름. 씨가 아니다.
const RESULT_FIELD_NAMES: &[&str] = &[
    "창", "평균", "위치", "속도", "다음위치", "다음속도", "근", "근사값", "잔차", "오차추정",
    "반복횟수", "사용한방법",
];

fn standard_names() -> &'static HashSet<&'static str> {
    static NAMES: OnceLock<HashSet<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names: HashSet<&'static str> = EXTRA_NAMES.iter().copied().collect();
        for sig in crate::stdlib::minimal_stdlib_sigs() {
            // `params`는 받는자리의 이름이라 씨가 아니다.
            names.extend(sig.ret.split(|c: char| !c.is_alphanumeric() && c != '_')
                .filter(|word| !word.is_empty() && !RESULT_FIELD_NAMES.contains(word)));
        }
        names.extend([crate::stdlib::source_snapshot::SNAPSHOT_TYPE,
            crate::stdlib::source_snapshot::RANGE_TYPE]);
        names
    })
}

/// 씨 자리에서 받지 않는 셈수의 옛 이름. 엔진 안쪽의 이름과 저장 꼴은 그대로다.
pub(crate) fn absent_number_message(name: &str) -> Option<String> {
    let particle = match name {
        "셈수8" | "sim_num" => "은",
        "셈수2" | "셈수4" | "fixed64" => "는",
        _ => return None,
    };
    Some(format!("`{name}`{particle} 없는 이름입니다. `셈수`나 `8셈수`로 적으세요"))
}

fn is_known(name: &str) -> bool {
    if absent_number_message(name).is_some() { return false; }
    let names = standard_names();
    names.contains(name) || names.contains(crate::stdlib::canonicalize_type_alias(name))
        || ddonirang_core::is_known_unit(name)
}

pub(crate) fn has_final_consonant(last: char) -> bool {
    ('가'..='힣').contains(&last) && (last as u32 - '가' as u32) % 28 != 0
}

/// 앞말의 받침에 맞춘 안내.
pub(crate) fn unknown_message(name: &str) -> String {
    let closed = name.chars().last().is_some_and(has_final_consonant);
    if let Some(message) = absent_number_message(name) { return message; }
    format!("`{name}`{}라는 씨는 없습니다. 씨 이름을 확인하세요", if closed { "이" } else { "" })
}

/// 원문 차례로 처음 나오는 없는 씨 이름. 값이나 셈씨의 이름은 씨로 보지 않는다.
pub(crate) fn first_unknown<'a>(
    program: &'a CanonProgram, sum_names: impl Iterator<Item = &'a String>, sites: &[(String, Span, bool)],
) -> Option<(Span, String)> {
    let mut unknown: Vec<_> = sites.iter().filter(|(name, ..)| name != "_" && !is_known(name)).collect();
    if unknown.is_empty() { return None; }
    let mut declared: HashSet<&str> = sum_names.map(String::as_str).collect();
    let mut type_params: Vec<(&str, Span)> = Vec::new();
    for TopLevelItem::SeedDef(seed) in &program.items {
        if seed.seed_kind.is_schema()
            || matches!(&seed.seed_kind, SeedKind::Named(kind) if matches!(kind.as_str(), "임자" | "알림씨")) {
            declared.insert(&seed.canonical_name);
            declared.extend(seed.alternate_forms.iter().map(String::as_str));
        }
        // 씨 받는자리의 이름은 그 정의 안에서만 씨다.
        type_params.extend(seed.type_params.iter().map(|param| (param.name.as_str(), seed.span)));
    }
    unknown.retain(|(name, span, _)| !declared.contains(name.as_str())
        && !type_params.iter().any(|(param, scope)| *param == name.as_str()
            && scope.start <= span.start && span.end <= scope.end));
    unknown.into_iter().min_by_key(|(_, span, _)| span.start)
        .map(|(name, span, _)| (*span, name.clone()))
}
