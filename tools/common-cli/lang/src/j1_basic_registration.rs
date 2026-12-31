//! Collision-checked J1 basic callable surfaces for the selected trial profile.
use crate::lexer::lesson_words::{JA, KO};
use crate::stdlib::{bh_trial_registration, canonicalize_stdlib_alias, minimal_stdlib_sigs, vc17};

/// Trial J1 basic-module registration. Each row retains the original builtin
/// signature; only the call name and its pins are projected.
pub(crate) struct J1BasicCallable {
    pub surface: &'static str,
    pub original: &'static str,
    pub pins: &'static [(&'static str, &'static str)],
    pub result: &'static str,
}

const J1_BASIC_CALLABLES: &[J1BasicCallable] = &[
    J1BasicCallable { surface: JA.key_held, original: KO.key_held, pins: &[("キー", "키")], result: "참거짓" },
    // Astra R2 B4–B6, B21–B23: first non-overlapping text stage.
    J1BasicCallable { surface: "大文字にする", original: "대문자로바꾸기", pins: &[("文字列", "글")], result: "글" },
    J1BasicCallable { surface: "小文字にする", original: "소문자로바꾸기", pins: &[("文字列", "글")], result: "글" },
    J1BasicCallable { surface: "前後の空白を除く", original: "다듬기", pins: &[("文字列", "글")], result: "글" },
    J1BasicCallable { surface: "文字数", original: "글자수", pins: &[("文字列", "글")], result: "정수" },
    J1BasicCallable { surface: "コードポイント数", original: "코드점수", pins: &[("文字列", "글")], result: "정수" },
    J1BasicCallable { surface: "コードポイント列", original: "코드점들", pins: &[("文字列", "글")], result: "(글)차림" },
    // Stage two: unique single-pin signatures, excluding conflicting type roles.
    J1BasicCallable { surface: "UTF8バイト列へ", original: "UTF8바이트열로", pins: &[("文字列", "글")], result: "바이트열" },
    J1BasicCallable { surface: "UTF8からNFC文字列へ", original: "UTF8NFC글로", pins: &[("バイト列", "바이트열")], result: "글" },
    J1BasicCallable { surface: "数値にする", original: "숫자로", pins: &[("文字列", "글")], result: "수?" },
    J1BasicCallable { surface: "文字列にする", original: "글로", pins: &[("値", "값")], result: "글" },
    J1BasicCallable { surface: "先頭", original: "첫번째", pins: &[("配列", "차림")], result: "T?" },
    J1BasicCallable { surface: "末尾", original: "마지막", pins: &[("配列", "차림")], result: "T?" },
    J1BasicCallable { surface: "逆順にする", original: "뒤집기", pins: &[("配列", "차림")], result: "(T)차림" },
    J1BasicCallable { surface: "床関数", original: "바닥", pins: &[("数", "수")], result: "수" },
    J1BasicCallable { surface: "天井関数", original: "천장", pins: &[("数", "수")], result: "수" },
    J1BasicCallable { surface: "丸める", original: "반올림", pins: &[("数", "수"), ("小数以下", "소수아래"), ("方式", "방식")], result: "수" },
    J1BasicCallable { surface: "合計", original: "합계", pins: &[("配列", "차림")], result: "수" },
    J1BasicCallable { surface: "平均", original: "평균", pins: &[("配列", "차림")], result: "수?" },
    J1BasicCallable { surface: "絶対値", original: "절댓값", pins: &[("数", "수")], result: "수" },
    J1BasicCallable { surface: "平方根", original: "제곱근", pins: &[("数", "수")], result: "수" },
    J1BasicCallable { surface: "二乗", original: "제곱", pins: &[("数", "수")], result: "수" },
    J1BasicCallable { surface: "素因数表示", original: "곱수", pins: &[("値", "값")], result: "곱수" },
    // Stage three: distinct fixed-arity text signatures.
    J1BasicCallable { surface: "繰り返す", original: "되풀이하기", pins: &[("文字列", "글"), ("回数", "횟수")], result: "글" },
    J1BasicCallable { surface: "始まる", original: "시작하나", pins: &[("文字列", "글"), ("パターン", "패턴")], result: "참거짓" },
    J1BasicCallable { surface: "終わる", original: "끝나나", pins: &[("文字列", "글"), ("パターン", "패턴")], result: "참거짓" },
    J1BasicCallable { surface: "分割する", original: "자르기", pins: &[("文字列", "글"), ("区切り", "구분")], result: "(글)차림" },
    J1BasicCallable { surface: "文字を取り出す", original: "글자뽑기", pins: &[("文字列", "글"), ("位置", "번째")], result: "글?" },
    J1BasicCallable { surface: "指定位置を書き換える", original: "글바꾸기", pins: &[("文字列", "글"), ("位置", "인덱스"), ("新しい_文字列", "새글")], result: "글" },
    // Stage three: distinct fixed-arity collection and numerical signatures.
    J1BasicCallable { surface: "切り出す", original: "토막내기", pins: &[("配列", "차림"), ("開始", "시작"), ("終了", "끝")], result: "(T)차림" },
    J1BasicCallable { surface: "位置を探す", original: "찾아보기", pins: &[("配列", "차림"), ("値", "값")], result: "정수" },
    J1BasicCallable { surface: "番目", original: "번째", pins: &[("配列", "차림"), ("位置", "인덱스")], result: "T?" },
    J1BasicCallable { surface: "追加する", original: "추가", pins: &[("配列", "차림"), ("要素", "요소")], result: "(T)차림" },
    J1BasicCallable { surface: "削除する", original: "제거", pins: &[("配列", "차림"), ("位置", "인덱스")], result: "(T)차림" },
    J1BasicCallable { surface: "並べ替える", original: "정렬", pins: &[("配列", "차림"), ("並べ替え基準", "기준")], result: "(T)차림" },
    J1BasicCallable { surface: "絞り込む", original: "거르기", pins: &[("配列", "차림"), ("条件", "조건")], result: "(T)차림" },
    J1BasicCallable { surface: "階段補間", original: "보간.계단", pins: &[("開始", "시작"), ("終了", "끝"), ("t", "t"), ("しきい値", "문턱")], result: "값" },
    J1BasicCallable { surface: "移動平均", original: "필터.이동평균", pins: &[("窓", "창"), ("新しい_値", "새값")], result: "(창, 평균)" },
    J1BasicCallable { surface: "中心差分", original: "미분.중앙차분", pins: &[("数式", "수식값"), ("変数", "변수"), ("点", "점"), ("間隔", "스텝")], result: "(근사값, 오차추정, 사용한방법)" },
    J1BasicCallable { surface: "二分法", original: "수치해.이분법", pins: &[("数式", "수식값"), ("変数", "변수"), ("下限", "하한"), ("上限", "상한"), ("回数", "반복횟수")], result: "(근, 잔차, 반복횟수, 사용한방법)" },
    J1BasicCallable { surface: "多項式を解く", original: "다항식.풀기", pins: &[("数式", "수식값"), ("変数", "변수")], result: "풀이결과" },
    // Stage four: qualified names preserve their exact namespace owner.
    J1BasicCallable { surface: "配列.値", original: "차림.값", pins: &[("対象", "대상"), ("i", "i")], result: "T?" },
    J1BasicCallable { surface: "配列.値を替えた配列", original: "차림.바꾼값", pins: &[("対象", "대상"), ("i", "i"), ("値", "값")], result: "(T)차림" },
    J1BasicCallable { surface: "標準.範囲", original: "표준.범위", pins: &[("開始", "시작"), ("終了", "끝"), ("終端を含む", "끝포함")], result: "(수)차림" },
    J1BasicCallable { surface: "マップ.値", original: "짝맞춤.값", pins: &[("マップ", "짝맞춤"), ("キー", "열쇠")], result: "값?" },
    J1BasicCallable { surface: "マップ.値を替えたマップ", original: "짝맞춤.바꾼값", pins: &[("マップ", "짝맞춤"), ("キー", "열쇠"), ("値", "값")], result: "(K, V)짝맞춤" },
    // Scene stage: existing typed scene constructors only. Optional trailing
    // time pins are admitted by `j1_basic_has_optional_tail`.
    J1BasicCallable { surface: "押したキー", original: "누른키들", pins: &[], result: "(글)차림" },
    J1BasicCallable { surface: "標準場面.円", original: "표준장면.원", pins: &[("中心", "중심"), ("半径", "반지름")], result: "장면요소값" },
    J1BasicCallable { surface: "標準場面.平面", original: "표준장면.평면", pins: &[("要素", "요소들"), ("横範囲", "가로범위"), ("縦範囲", "세로범위")], result: "장면값" },
    J1BasicCallable { surface: "標準ビュー.場面", original: "표준보기.장면", pins: &[("場面", "장면"), ("時間", "시간")], result: "보기값" },
    J1BasicCallable { surface: "標準画面.メイン", original: "표준보개.으뜸", pins: &[("ビュー", "보기"), ("時間", "시간")], result: "으뜸보개관계값" },
    J1BasicCallable { surface: "標準画面.構成", original: "표준보개.짜임", pins: &[("関係", "관계들")], result: "보개짜임값" },
    // Stage five: a shared spelling is admitted only through an exact,
    // complete and disjoint named-pin set.
    J1BasicCallable { surface: "連結する", original: "합치기", pins: &[("前", "앞"), ("後", "뒤")], result: "글" },
    J1BasicCallable { surface: "含む", original: "들어있나", pins: &[("配列", "차림"), ("値", "값")], result: "참거짓" },
];

// The legacy signature list describes these overloads coarsely. Their named
// pins are owned by the existing immutable VC17 export instead.
const J1_BASIC_VC17_CALLABLES: &[(vc17::Definition, J1BasicCallable)] = &[
    (vc17::Definition::Pohamhana, J1BasicCallable {
        surface: "含む", original: "포함하나",
        pins: &[("文字列", "글"), ("パターン", "조각")], result: "참거짓",
    }),
    (vc17::Definition::TextJoin, J1BasicCallable {
        surface: "区切ってつなぐ", original: "붙이기",
        pins: &[("文字列_配列", "글차림"), ("区切り", "사이글")], result: "글",
    }),
    (vc17::Definition::TextReplace, J1BasicCallable {
        surface: "置換する", original: "바꾸기",
        pins: &[("文字列", "글"), ("元", "찾을글"), ("置換先", "바꿀글")], result: "글",
    }),
    (vc17::Definition::SequenceConcat, J1BasicCallable {
        surface: "連結する", original: "붙이기",
        pins: &[("左", "앞차림"), ("右", "뒤차림")], result: "(T)차림",
    }),
    (vc17::Definition::Giri, J1BasicCallable {
        surface: "長さ", original: "길이", pins: &[("対象", "대상")], result: "정수",
    }),
    (vc17::Definition::CollectionTransform, J1BasicCallable {
        surface: "各要素を変える", original: "바꾸기",
        pins: &[("配列", "차림"), ("関数", "바꿀셈씨")], result: "(U)차림",
    }),
];

// These existing constructors and collection operations keep their positional
// contracts, including variadic inputs and the range's optional step.
const J1_POSITIONAL_TRIAL_CALLABLES: &[J1BasicCallable] = &[
    J1BasicCallable { surface: "リスト", original: "목록", pins: &[], result: "(T)차림" },
    J1BasicCallable { surface: "配列", original: "차림", pins: &[], result: "(T)차림" },
    J1BasicCallable { surface: "範囲", original: "범위", pins: &[], result: "(수)차림" },
    J1BasicCallable { surface: "平らにする", original: "펼치기", pins: &[], result: "(T)차림" },
    J1BasicCallable { surface: "ジニ係数", original: "지니", pins: &[], result: "수?" },
    J1BasicCallable { surface: "マップ", original: "짝맞춤", pins: &[], result: "(K, V)짝맞춤" },
];

fn j1_basic_callables() -> impl Iterator<Item = &'static J1BasicCallable> {
    J1_BASIC_CALLABLES.iter().chain(J1_BASIC_VC17_CALLABLES.iter().map(|(_, row)| row))
        .chain(bh_trial_registration::CONTRACTS.iter().map(|contract| &contract.projected))
        .chain(J1_POSITIONAL_TRIAL_CALLABLES)
}

pub(crate) fn j1_basic_positional_only(row: &J1BasicCallable) -> bool {
    J1_POSITIONAL_TRIAL_CALLABLES.iter().any(|candidate| std::ptr::eq(candidate, row))
}

/// Only the first pin is required; the remaining pins may be omitted.
pub(crate) fn j1_basic_has_optional_tail(row: &J1BasicCallable) -> bool {
    matches!(row.original, "반올림" | "표준보기.장면" | "표준보개.으뜸")
}

pub(crate) fn has_j1_basic_callable(surface: &str) -> bool {
    j1_basic_callables().any(|row| row.surface == surface)
}

pub(crate) fn j1_basic_callable(surface: &str, args: &[crate::ArgBinding]) -> Option<&'static J1BasicCallable> {
    let mut candidates = j1_basic_callables().filter(|row| row.surface == surface);
    let first = candidates.next()?;
    let Some(second) = candidates.next() else { return Some(first) };
    let mut matches = [first, second].into_iter().chain(candidates).filter(|row| {
        args.len() == row.pins.len() && row.pins.iter().all(|(pin, _)| args.iter().any(|argument|
            argument.josa.is_none() && argument.resolved_pin.as_deref() == Some(*pin)))
    });
    let selected = matches.next()?;
    matches.next().is_none().then_some(selected)
}

pub(crate) fn j1_basic_uses_vc17(row: &J1BasicCallable) -> bool {
    J1_BASIC_VC17_CALLABLES.iter().any(|(_, candidate)| std::ptr::eq(candidate, row))
}

pub(crate) fn j1_basic_registry_valid() -> bool {
    static VALID: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALID.get_or_init(|| {
        let signatures = minimal_stdlib_sigs();
        let dialect = crate::dialect::DialectConfig::from_source("#!日本語\n");
        let valid_surface = |row: &J1BasicCallable| {
            (row.surface == "有理数" && row.original == "나눔수"
                || row.surface.split('.').all(crate::lexer::is_registered_j1_name))
                && row.pins.iter().all(|(surface, original)| crate::lexer::is_registered_j1_name(surface)
                    || *surface == "関数" && matches!(*original, "함수" | "바꿀셈씨"))
                && row.pins.iter().map(|(surface, _)| surface).collect::<std::collections::HashSet<_>>().len() == row.pins.len()
                && row.pins.iter().map(|(_, original)| original).collect::<std::collections::HashSet<_>>().len() == row.pins.len()
                && dialect.canonicalize_keyword(row.surface).is_none()
                && dialect.canonicalize_josa(row.surface).is_none()
                && (canonicalize_stdlib_alias(row.surface) == row.surface
                    || canonicalize_stdlib_alias(row.surface) == row.original)
                && !signatures.iter().any(|signature| signature.name == row.surface && signature.name != row.original)
        };
        let valid_overloads = j1_basic_callables().all(|row| j1_basic_callables().filter(|other|
            other.surface == row.surface && !std::ptr::eq(*other, row)).all(|other|
            row.pins.len() != other.pins.len() || row.pins.iter().any(|(surface, _)|
                !other.pins.iter().any(|(pin, _)| pin == surface))));
        valid_overloads && bh_trial_registration::valid()
            && bh_trial_registration::CONTRACTS.iter().all(|row| valid_surface(&row.projected))
            && J1_POSITIONAL_TRIAL_CALLABLES.iter().all(|row| valid_surface(row)
                && signatures.iter().filter(|sig| sig.name == row.original && sig.ret == row.result).count() == 1)
            && J1_BASIC_CALLABLES.iter().all(|row| {
            valid_surface(row) && signatures.iter().filter(|signature| {
                    signature.name == row.original
                        && signature.params.iter().copied().map(|pin| pin.trim_end_matches('?')).eq(row.pins.iter().map(|(_, original)| *original))
                        && signature.ret == row.result
                }).count() == 1
        }) && J1_BASIC_VC17_CALLABLES.iter().all(|(definition, row)| {
            valid_surface(row) && signatures.iter().any(|signature|
                signature.name == row.original && signature.ret == row.result)
                && vc17::EXPORTS.iter().filter(|export| {
                export.definition == *definition && export.surface == row.original
                    && export.pins.iter().map(|pin| pin.name).eq(row.pins.iter().map(|(_, original)| *original))
            }).count() == 1
        })
    })
}
