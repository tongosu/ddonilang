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

/// 새 판에서 없앤 씨 이름. 엔진 안쪽의 서명과 옛 기록은 이 이름을 그대로 쓴다.
const RETIRED_NUMBER: &str = "수";
/// 받지 않는 셈수와 바른수의 크기 이름. 받으면 적은 크기를 말없이 버린다.
/// 엔진 안쪽의 이름과 저장 꼴은 그대로다.
pub(crate) fn absent_number_message(name: &str) -> Option<String> {
    let (particle, integer) = match name {
        "셈수8" | "sim_num" => ("은", false),
        "셈수2" | "셈수4" | "fixed64" => ("는", false),
        "바른수1" | "바른수8" => ("은", true),
        "바른수2" | "바른수4" | "int64" => ("는", true),
        _ => return None,
    };
    Some(if integer {
        format!("`{name}`{particle} 없는 이름입니다. 바른수에는 크기가 없습니다. `바른수`로 적으세요")
    } else {
        format!("`{name}`{particle} 없는 이름입니다. `셈수`나 `8셈수`로 적으세요")
    })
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

/// Match the Korean workbench's display rules without changing the name.
#[doc(hidden)]
pub fn name_particle(name: &str, original: &'static str) -> &'static str {
    use unicode_normalization::UnicodeNormalization;
    let Some(last) = name.nfc().last() else { return original };
    let last = last.to_ascii_lowercase();
    let closed = has_final_consonant(last) || matches!(last, 'ㄱ'..='ㅎ' | '0' | '1' | '3' | '6' | '7' | '8'
        | 'f' | 'l' | 'm' | 'n' | 'r' | 's' | 'x' | 'z');
    let liquid = matches!(last, 'ㄹ' | '1' | '7' | '8' | 'l' | 'r')
        || (('가'..='힣').contains(&last) && (last as u32 - '가' as u32) % 28 == 8);
    let (with, without) = match original {
        "이" | "가" => ("이", "가"),
        "은" | "는" => ("은", "는"),
        "을" | "를" => ("을", "를"),
        "과" | "와" => ("과", "와"),
        "이라는" | "라는" => ("이라는", "라는"),
        "이라고" | "라고" => ("이라고", "라고"),
        "으로" | "로" => ("으로", "로"),
        _ => return original,
    };
    if closed && !(with == "으로" && liquid) { with } else { without }
}

#[test]
fn diagnostic_particles_follow_the_name() {
    for (open, closed) in [("가", "이"), ("는", "은"), ("를", "을"), ("와", "과"), ("로", "으로")] {
        for fallback in [open, closed] {
            assert_eq!(name_particle("높이", fallback), open);
            assert_eq!(name_particle("둘째거리", fallback), open);
            assert_eq!(name_particle("점수값", fallback), closed);
            assert_eq!(name_particle("x", fallback), closed);
            assert_eq!(name_particle("한2", fallback), open);
            assert_eq!(name_particle("", fallback), fallback);
        }
    }
    for name in ["길", "ㄹ", "한1", "L", "길"] {
        assert_eq!(name_particle(name, "으로"), "로");
        assert_eq!(name_particle(name, "가"), "이");
    }
}

/// 앞말의 받침에 맞춘 안내.
pub(crate) fn unknown_message(name: &str, japanese: bool) -> String {
    if name == RETIRED_NUMBER {
        return if japanese {
            "`数`という型はありません。`整数`か`有理数`を選んで書いてください"
        } else {
            "`수`라는 씨는 없습니다. 바른수(정수)·나눔수(분수)·정확수(정확한 수)·셈수(어림한 수) 중에서 골라 쓰세요"
        }.to_owned();
    }
    if let Some(message) = absent_number_message(name) { return message; }
    format!("`{name}`{} 씨는 없습니다. 씨 이름을 확인하세요", name_particle(name, "라는"))
}

/// 원문 차례로 처음 나오는 없는 씨 이름. 값이나 셈씨의 이름은 씨로 보지 않는다.
pub(crate) fn first_unknown<'a>(
    program: &'a CanonProgram, sum_names: impl Iterator<Item = &'a String>, sites: &[(String, Span, bool)],
) -> Option<(Span, String)> {
    // 단위를 붙인 `(m)수`는 `named`가 거짓이다. 바꿔 적을 이름이 아직 없어 그대로 둔다.
    let mut unknown: Vec<_> = sites.iter()
        .filter(|(name, _, named)| name != "_" && (!is_known(name) || (*named && name == RETIRED_NUMBER)))
        .collect();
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

#[cfg(test)]
mod retired_number_tests {
    fn refusal(source: &str) -> Option<(String, String)> {
        let program = crate::parse_v25(source, "su.ddn").expect(source);
        program.origin.unknown_type_name()
            .map(|(span, message)| (source[span.start..span.end].to_owned(), message.clone()))
    }

    #[test]
    fn bare_number_type_is_refused_in_every_type_slot() {
        for source in [
            "물:수 := 3.",
            "채비 { 물:수 := 3. }.",
            "(양:수) 두배:바른수:셈씨 := { 두배 <- 양 * 2. }.",
            "(양:바른수) 두배:수:셈씨 := { 두배 <- 양 * 2. }.",
            "값들:(수)차림 := 차림[1, 2].",
            "표:(글, 수)짝맞춤 := (\"하나\", 1) 짝맞춤.",
            "(양:수?) 세기:바른수:셈씨 := { 세기 <- 1. }.",
            "(함:(수 --> 바른수)) 부름:바른수:셈씨 := { 부름 <- 1. }.",
            "장부:이름씨 := { 단가:수. }.",
            "(하나:수) 차림[1, 2]에 대해 { 하나 보여주기. }.",
        ] {
            let (authored, message) = refusal(source).expect(source);
            assert_eq!(authored, "수", "{source}");
            for name in ["바른수", "나눔수", "정확수", "셈수"] {
                assert!(message.contains(name), "{source}\n{message}");
            }
        }
    }

    #[test]
    fn other_uses_of_the_word_remain() {
        for source in [
            "첫거리 <- 3.",
            "수 := 3. 수 보여주기.",
            "((수=2.5) 반올림) 보여주기.",
            "((3) 수) 보여주기.",
            "\"물:수\" 보여주기.",
            "(내용:글) 수:묶음씨 := {}. (값:수) 그대로:수:셈씨 := { 그대로 <- 값. }.",
            "거리:나눔수@m := 3@m.",
        ] {
            assert_eq!(refusal(source), None, "{source}");
        }
        let old = crate::parse_v25("거리:(m)수 := 3@m.", "su.ddn").expect_err("retired unit form");
        assert!(old.message.contains("나눔수@m"), "{}", old.message);
    }
}
