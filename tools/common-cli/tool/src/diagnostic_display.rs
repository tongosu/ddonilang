use serde_json::{json, Value};

/// Presentation only. Shared diagnostic codes, source ranges and program
/// values are produced by the runtime and are never replaced with translations.
pub fn japanese_message<'a>(code: &str, message: &'a str) -> Option<&'a str> {
    let first_line = message.lines().next().unwrap_or("");
    let detail = first_line.strip_prefix("파싱 실패: ").unwrap_or(first_line);
    if matches!(code, "E_PARSE" | "E_J1_RETIRED_TERM") {
        if let Some(notice) = detail.strip_prefix("E_J1_RETIRED_TERM: ") {
            if let Some((replacement, suffix)) = notice.split_once("に変わりました") {
                if replacement.starts_with('「') && replacement.ends_with('」')
                    && (suffix.is_empty() || suffix.starts_with(" ("))
                {
                    return Some(&notice[..notice.len() - suffix.len()]);
                }
            }
        }
    }
    if code == "E_PARSE" && detail.starts_with("文の最後に半角のピリオド") {
        return Some("文の最後に半角のピリオドを付けてください。例: 1 表示.");
    }
    if code == "E_PARSE" && detail.starts_with("値を表示するには「表示」") {
        return Some("値を表示するには「表示」を使います。例: 1 表示.");
    }
    if code == "E_MULTILANG_FULLWIDTH_SYNTAX" {
        if let Some(advice) = detail.strip_prefix("E_MULTILANG_FULLWIDTH_SYNTAX: ") {
            if advice.starts_with("文字列は半角の二重引用符") {
                return Some("文字列は半角の二重引用符で囲みます。例: \"こんにちは\" 表示.");
            }
            if advice.starts_with("全角の「") {
                if let Some((hint, _)) = advice.split_once("に直してください。") {
                    return Some(&advice[..hint.len() + "に直してください。".len()]);
                }
            }
        }
    }
    if code == "E_J1_UNREGISTERED_SURFACE" && detail.contains("ブロックの名前を確認") {
        return Some("ブロックの名前を確認してください。例: 準備 { 高さ:整数 := 1. }.");
    }
    Some(match code {
        "E_PARSE" if message.contains("일본어 표시 명령을 쓰려면 원문 첫 줄에 #!日本語") => "日本語のソースは先頭に「#!日本語」と書き、日本語プロファイルで実行してください。",
        "E_PARSE" if detail.starts_with("같은 지역 범위에 같은 이름을 중복 결속할 수 없습니다") =>
            "同じ範囲に同じ名前がすでにあります。値を変えるときは「<-」を使います。例: 水 <- 4.",
        "E_PARSE" if detail.starts_with("`数`という型はありません。") =>
            "「数」という型はありません。「整数」か「有理数」を選んでください。",
        "E_PARSE" if message.contains("괄호 안 값 사이에 연산자·쉼표 또는 호출 조사가 필요합니다") => "括弧内の値と値の間には演算子、コンマ、または呼び出しの助詞が必要です。",
        "E_PARSE" if message.contains("핀 '") && message.contains("'을 찾을 수 없습니다") => "指定された引数名が見つかりません。呼び出す関数の宣言で引数名を確認してください。",
        "E_PARSE" if detail.starts_with("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT:")
            && detail.contains("의 별칭입니다.") && detail.contains("disposition=KNOWN_OVERLAP") =>
            "二つの名前は別名によって同じ定義名になります。受け取る値の範囲が重なっています。元の診断に示された名前または引数を区別してください。",
        "E_PARSE" if detail.starts_with("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT:")
            && detail.contains("의 별칭입니다.") =>
            "二つの名前は別名によって同じ定義名になります。受け取る値の範囲が重ならないことを確認できません。元の診断に示された名前または引数を区別してください。",
        "E_PARSE" if message.contains("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT") && message.contains("disposition=KNOWN_OVERLAP") => "同じ名前の二つの定義は受け取る値の範囲が重なっています。定義名または引数を区別してください。",
        "E_PARSE" if message.contains("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT") => "同じ名前の定義の入力範囲が重ならないことを確認できません。定義名や引数を区別してください。",
        "E_PARSE" if message.contains("파싱 실패: )") => "閉じ括弧「)」がありません。括弧の内側の式を確認してください。",
        "E_PARSE" if message.contains(ddonirang_lang::parser::MISSING_STMT_PERIOD_MESSAGE) =>
            "文末のピリオド「.」が抜けているようです。",
        "E_PARSE" | "E_RUNTIME_EXECUTION" if message.contains("값을 보이려면 `表示`를 쓰세요") =>
            "値を表示するには「表示」を使ってください。",
        "E_PARSE" if message.contains("라는 씨는 없습니다. 씨 이름을 확인하세요") =>
            "この名前の型はありません。型の名前を確認してください。",
        "E_PARSE" if message.contains("문장 종결: 짝이 없는 `)`") =>
            "対応する開き括弧「(」のない「)」があります。前に「(」が抜けていないか確認してください。",
        "E_PARSE" if message.contains("문장 종결: 짝이 없는 `]`") =>
            "対応する開き角括弧「[」のない「]」があります。前に「[」が抜けていないか確認してください。",
        "E_PARSE" if message.contains("문장 종결") =>
            "文がここで終わらず、別の語が続いています。この位置の前に抜けている記号や名前がないか確認してください。",
        "E_PARSE" if detail.starts_with("알 수 없는 문자: `×`") =>
            "掛け算には半角の「*」を使ってください。",
        "E_PARSE" if detail.starts_with("알 수 없는 문자: `“`") || detail.starts_with("알 수 없는 문자: `”`") =>
            "文字列には半角の二重引用符（\"）を使ってください。",
        "E_PARSE" if message.contains("문자열이 닫히지") => "文字列を閉じる引用符がありません。例: \"水\" 表示.",
        "E_PARSE" if detail == "표현식" || detail.starts_with("표현식 (") => "この位置には値か式が必要です。",
        "E_PARSE" if detail == "파라미터" || detail.starts_with("파라미터 (") =>
            "引数の書き方が正しくありません。括弧の中の式や、引数の区切りを確認してください。",
        "E_PARSE" if (detail.starts_with("조사 '") && detail.contains("'에 해당하는 핀이 없습니다"))
            || detail.contains("로 받는 자리가 없습니다. ") || detail.contains("조사로 부를 수 없습니다. ") =>
            "この助詞に対応する引数がありません。呼び出す関数の宣言を確認してください。",
        "E_PARSE" if detail.starts_with("길잡이말(#...)은 더 이상 허용하지 않습니다.") =>
            "この旧式の「#」で始まる指示は使えません。現在のソース例に合わせてください。",
        "E_PARSE" if message.contains("E_SUM_BRANCH_OWNER_REQUIRED") =>
            "「$」で始まる分岐名の前には、その分岐を宣言した選択型の名前が必要です。",
        "E_PARSE" if detail.starts_with("E_SUM_MATCH_ARM_CONDITION:") =>
            "選択型の分岐条件には「なら」を使ってください。",
        "E_PARSE" if detail.starts_with("E_SUM_MATCH_DEFAULT_RAW:") =>
            "選択型の既定の分岐には「そうでなければ」を使ってください。",
        "E_PARSE" if detail.starts_with("NAME-LINT-01:") && detail.contains("예약어") && detail.contains("별칭입니다") =>
            "この名前は予約語の別名なので識別子に使えません。元の診断に示された名前と予約語を確認し、別の名前を使ってください。",
        "E_PARSE" if detail.starts_with("NAME-LINT-01:") && detail.contains("예약어") =>
            "予約語は識別子として使えません。別の名前を使ってください。",
        "E_PARSE" if detail.starts_with("TERM-LINT-01:") && detail.contains("치명 금지어") =>
            "使用できない用語が含まれています。元の診断に示された現在の正規の用語に直してください。",
        "E_PARSE" if detail.starts_with("E_CALLABLE_SURFACE_SET_UNCLOSED:") =>
            "明示した呼び出し表記を閉じる「}」がありません。",
        "E_PARSE" if detail.starts_with("E_CALL_TAIL_NO_SEED:") =>
            "呼び出しの末尾に対応する定義が見つかりません。名前と定義を確認してください。",
        "E_PARSE" if detail.starts_with("E_VC04_READ_SNAPSHOT_ESCAPE:") && detail.contains("최상위 정의") =>
            "所有者から読み取った一時的な値を最上位の定義に保持できません。現在の実行内で使ってください。",
        "E_PARSE" if detail.starts_with("E_PACK_MIXED_SHAPE:") && detail.contains("위치형 값꾸러미에는") =>
            "位置ごとに型が異なる値の組に助詞や固定の引数名を混ぜることはできません。値の組と呼び出しを区別してください。",
        "E_PARSE" if detail.contains("`채비`의 이름 도입에는 `:=`") =>
            "準備ブロックで名前を初めて定義するときは「:=」、定義済みの名前に値を入れ直すときは「<-」を使ってください。",
        "E_PARSE" if detail.starts_with("`그릇채비:`는 더 이상 허용하지 않습니다.") =>
            "旧式の宣言ブロック見出し「그릇채비:」は使えません。現在の「채비」を使用してください。",
        "E_PARSE" if detail == "명시 꼴바꿈" || detail.starts_with("명시 꼴바꿈 (") =>
            "呼び出し表記の明示的な変更の書き方を確認してください。",
        "E_PARSE" if detail.starts_with("상태머신: 해석할 수 없는 절입니다:") =>
            "状態機械の節を解析できません。診断が示す節の書き方を確認してください。",
        "E_PARSE" if detail.starts_with("받는 자리는 `(이름:씨)`로 적습니다") =>
            "引数は「(名前:型)」の形で書きます。",
        "E_PARSE" if detail == "호출가능 매개변수" || detail.starts_with("호출가능 매개변수 (") =>
            "呼び出し可能な定義の引数の宣言が正しくありません。引数名と型の書き方を確認してください。",
        "E_PARSE" if detail.starts_with("접미 순서는 값@단위/자원:핀~조사 여야 합니다") =>
            "接尾の記号は「値@単位/資源:引数名~助詞」の順に書いてください。「~助詞」は最後です。",
        "E_PARSE" => "構文を解析できません。診断が示す位置の括弧・演算子・文末を確認してください。",
        "E_V1_MOOD_UNSUPPORTED" =>
            "「$!」で表すニュアンスは言語仕様にありますが、現在の実行環境ではまだ使用できません。",
        "E_EXEC_POLICY_MIGRATION_REQUIRED" =>
            "旧式の実行方針ブロックは実行契約に置き換わりました。現在の実行環境の既定の実行契約を使用する場合に限り、このブロックを削除してください。",
        "E_V1_RESERVED_BLOCK_UNSUPPORTED" =>
            "この予約済みのブロック見出しは、現在の実行環境ではまだ使用できません。",
        "E_V25_IF_SURFACE" if detail.contains("중괄호") || detail.contains("조건문은") =>
            "条件全体を丸かっこで囲んでください。例: (高さ <= 0)なら { 高さ <- 0. }.",
        "E_CHECK_UNKNOWN_NAME" | "E_STATIC_VALIDATION" if message.contains("`<-`와 `->`") =>
            "初めて使う名前に「<-」や「->」は使えません。最初の値は「:=」で決めてください。例: 高さ := 3.",
        "E_CHECK_UNKNOWN_NAME" | "E_STATIC_VALIDATION" if message.contains("정의되지 않은 이름입니다") =>
            "この名前が見つかりません。前に決めた名前と同じ文字か確かめてください。",
        "E_CHECK_UNKNOWN_NAME" => "定義されていない名前です。例: 高さ := 1. 高さ 表示.",
        "E_RUNTIME_EXECUTION" if message.starts_with("정의되지 않은 변수: ") =>
            "定義されていない名前を参照しています。元の診断に示された名前の定義と使用できる範囲を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_RUNTIME_UNSUPPORTED_STMT:") && message.contains("끝 훅") =>
            "終了時のフックは現在の実行環境ではまだ使用できません。",
        "E_V25_END_HOOK_NOT_READY" =>
            "作品が終わるときの処理を書くフックは開発中です。この版ではまだ使用できません。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_STATE_SPEC_INSTANCE_REQUIRED:") =>
            "状態機械を実行するにはイベントと実行対象の結び付けが必要です。",
        "E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID" =>
            "繰り返しの間隔は1以上の整数のステップ数を指定してください。",
        "E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED" =>
            "この繰り返しの単位は「ステップ」です。秒などは使用できません。",
        "E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED" =>
            "指定したステップ数で繰り返すには「ごと」を使ってください。",
        "E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED" =>
            "すべての正常終了経路で関数の結果を指定してください。元の診断に示された結果の名前を確認してください。",
        "E_STATE_SPEC_EVENT" =>
            "状態遷移のイベントにはソース内で一意に宣言された通知型を指定してください。",
        "E_STATE_SPEC_GUARD" =>
            "条件の関数は真偽を返し、引数がある場合は通知型を一つ受け取る形にしてください。",
        "E_PRODUCT_FIELD_UNKNOWN" =>
            "指定されたフィールドはこの型にありません。型の定義にあるフィールド名を確認してください。",
        "E_RUNTIME_EXECUTION" if message.contains("0으로 나눌 수 없습니다") =>
            "0で割ることはできません。割る数が0になる条件を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("함수 '") && message.ends_with("'를 찾을 수 없습니다") =>
            "呼び出した関数が見つかりません。関数名と引数を確認してください。例: (1, 1) 有理数 表示.",
        "E_RUNTIME_EXECUTION" if message.starts_with("실행할 문장이 없습니다") =>
            "実行する文がありません。定義したものを呼び出すか、表示する文を書いてください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("업데이트 함수 '") && message.ends_with("'를 찾을 수 없습니다") =>
            "実行を進める関数が見つかりません。実行の入口に指定した名前と定義を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("FATAL:CHARIM_INDEX_OUT_OF_RANGE")
            || message.contains("(FATAL:CHARIM_INDEX_OUT_OF_RANGE") =>
            "指定した番号が列の範囲外です。列の長さと番号を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("단위 차원이 다릅니다:") =>
            "単位の次元が一致しません。元の診断に示された単位を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_SOURCE_SNAPSHOT_REFERENCE_ESCAPE:") =>
            "ソース参照は現在の呼び出しの中でだけ使えます。",
        "E_RUNTIME_EXECUTION" if message.starts_with("길이는 차림/글에만 적용됩니다") =>
            "長さを求められるのは列と文字列です。",
        "E_RECURSION_DECREASE_VIOLATION" =>
            "再帰の基準値が小さくなっていないか、新しい値が負になっています。",
        "E_RECURSION_DECREASE_UNPROVED" =>
            "二つの値が0以上の整数で、新しい値が厳密に小さいことを確認できません。分岐の条件を確認してください。",
        "E_RECURSION_RELATION_PIN_TYPE" =>
            "再帰の既定の減少関係には、整数型の引数が必要です。",
        "E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE" if message.starts_with("E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE: resource=call_depth,") =>
            "呼び出しの深さが上限を超えました。元の診断に示された上限を確認してください。",
        "E_BINARY64_DOMAIN" =>
            "近似数の関数に渡した値または単位の次元が定義域の外にあります。",
        "E_SOURCE_SNAPSHOT_BOUNDS" =>
            "封印されたソースのバイト範囲を超えています。",
        "E_WORK_COST_REGISTRY_MISSING_CANDIDATE" =>
            "この処理に必要な作業量の規則が登録されていません。元の診断に示された処理を確認してください。",
        "E_TYPE_MISMATCH" if message.contains("에는 셈수가 필요합니다. ") =>
            "この関数には近似数が必要です。値を明示的に変換してください。例えば「(0.5 셈수로)」と書きます。",
        "E_TYPE_MISMATCH" if message.starts_with("E_TYPE_MISMATCH: 하나의 수 결속에 서로 다른 씨가 요구됩니다:") && message.contains("(값 나눔수로)") =>
            "正確な数と近似数の型が一致しません。近似数には「(値 셈수로)」、正確な数には「(値 나눔수로)」で明示的に変換するか、同じ数の型を使ってください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_TUPLE_PERSISTENCE_UNBOUND:") =>
            "値の組を保存するための、ソースで確定した各位置の型を確認できません。宣言と代入の型を確認してください。",
        "E_CHECK_TUPLE_SELECTION" =>
            "位置ごとに型が異なる値の組では、範囲内で実行前に確定できる整数の位置、または終点を含まない範囲を指定してください。",
        "E_PROJECT_RUNTIME_SOURCE" if message.starts_with("E_CHECK_TUPLE_SELECTION:") =>
            "位置ごとに型が異なる値の組では、範囲内で実行前に確定できる整数の位置、または終点を含まない範囲を指定してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_TYPE_MISMATCH: 셈수 리터럴에는 명시 셈수로가 필요합니다") =>
            "近似数の型には明示的な変換が必要です。数値リテラルを近似数に変換してください。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("값을 넣을 때는 `<-`를 씁니다") =>
            "値を代入するときは「<-」を使います。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("이름을 처음 정하면 `:=`를, 이미 있는 이름에 값을 넣으면 `<-`를 씁니다") =>
            "名前を初めて定めるときは「:=」を、すでにある名前に値を代入するときは「<-」を使います。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("크거나 같은지 볼 때는 `>=`") =>
            "以上かどうかを比べるには「>=」を使います。不等号を先に書いてください。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("작거나 같은지 볼 때는 `<=`") =>
            "以下かどうかを比べるには「<=」を使います。不等号を先に書いてください。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("같은지 볼 때는 `==`") =>
            "等しいかどうかを調べるときは「==」を使います。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("처음 정할 때는") && message.contains(" = ") =>
            "初めて使う名前に「=」は使えません。最初の値は「:=」で決めてください。例: 高さ := 3.",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("처음 정할 때는 `:=`") || message.contains("처음 정의할 때는 `:=`") =>
            "名前や定義を初めて定めるときは「:=」を使います。",
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("V25 정의에는 `:=`가 필요") =>
            "V25の定義には「:=」が必要です。旧式の「=」を使ったソースは明示的な移行の対象です。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_SYMBOLIC_FORMULA_UNSUPPORTED:")
            && message.contains("E_SYMBOLIC_DEFINEDNESS_OBLIGATION_REQUIRED_INTERNAL") =>
            "この式の変形には、式が定義されるための条件の確認が必要です。元の診断に示された条件を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_LOGICAL_INPUT_PROFILE_REQUIRED:") =>
            "この処理には論理入力のプロファイルが必要です。入力を指定した作品で実行してください。",
        "E_NUMERIC_COMPARISON_TYPE_MISMATCH" =>
            "比較する数の型が一致しません。双方の型を合わせてください。異なる数の型は自動変換されません。",
        "E_CHECK_XY_SELECTION" if message.contains("하나의 수 결속에 서로 다른 씨가 요구됩니다") =>
            "位置の指定に使う数の型が一致しません。元の診断に示された数の型を確認し、必要な変換を明示してください。",
        "E_EXACT_RATIONAL_VALUE_LIMIT" =>
            "約分した分子または分母が現在の上限を超えています。元の診断に示された上限を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("차림의 합계·평균에는 정확한 수 또는 같은 차원의 단위값을 넣어 주세요") =>
            "列の合計・平均には、正確な数または同じ次元の単位を持つ値を入れてください。",
        "E_TYPE_MISMATCH" if message.contains("나눗셈의 답은 나누어떨어져도 나눔수입니다") =>
            "割り算の結果は、割り切れても有理数です。分数をそのまま使うなら、名前の型を「有理数」にしてください。",
        "E_TYPE_MISMATCH" if message.starts_with("E_TYPE_MISMATCH: 수 종류의 정적 공급을 확정할 수 없습니다:") =>
            "数の型を実行前に確定できません。候補の値や呼び出す関数の引数の型を確認してください。自動変換はされません。",
        "E_RUNTIME_EXECUTION" if message.starts_with("범위의 처음과 끝에는 정수가 필요합니다") =>
            "範囲の始まりと終わりには整数が必要です。平方根が整数にならないときは、整数に変えてから書いてください。",
        "E_RUNTIME_EXECUTION" if message == "수치가 필요합니다"
            || message.starts_with("글은 크기 비교에 쓸 수 없습니다.") =>
            "数値が必要です。渡した値の型を確認してください。",
        "E_PARTICLE_NAME_AMBIGUOUS" =>
            "名前と助詞の境界を一つに決められません。助詞の境界を「~」で明示してください。",
        "E_FRONTDOOR_LEGACY_HEADER_FORBIDDEN" =>
            "この旧式のヘッダーは使えません。現在のソース例に合わせてください。",
        "E_J1_HEADER_PROFILE_MISMATCH" =>
            "ソース先頭の言語指定と実行時のプロファイルが一致しません。日本語の例では先頭に「#!日本語」と書きます。",
        "E_CHECK_TYPE_MISMATCH" if message.contains("연산자 +의 피연산자 형식이 맞지 않습니다: 글 + 수") =>
            "文字列と数は「+」で足せません。別々に表示するなら、\"水\" 表示. と 3 表示. のように書きます。",
        "E_CHECK_TYPE_MISMATCH" | "E_RUNTIME_TYPE_MISMATCH" =>
            "値の型が合いません。元の診断に示された型と値を確認してください。",
        "E_PARSE_CALL_PIN_DUPLICATE" => "同じ引数に値が二つ指定されています。",
        "E_SELECTION_BOUNDS" => "指定した位置が配列などの範囲外です。",
        "E_SOURCE_PROFILE_REQUIRED" => "ソースのプロファイルを明示してください。表示言語の設定とは別です。",
        "E_SOURCE_PROFILE_UNSUPPORTED" => "指定されたソースのプロファイルには対応していません。",
        "E_CALL_PIN_UNKNOWN" => "指定された引数名が見つかりません。元の診断にある引数名を使ってください。",
        "E_CALL_PIN_DUPLICATE" => "同じ引数名が二度指定されています。一度だけ指定してください。",
        "E_CALL_PIN_MIXED" => "位置で渡す引数と名前で渡す引数を混ぜず、どちらかの形式を使ってください。",
        "E_FIELD_MISSING" => "指定したキーがマップにありません。元の診断にあるキーを確認してください。",
        "E_CALL_REQUIRED_PIN_MISSING" => "必須の引数が不足しています。呼び出した関数の引数名と値を確認してください。",
        "E_CALL_TAIL_MISSING_STMT" => "呼び出し文の末尾を、現在の構文例と照合してください。",
        "E_BOIM_LEGACY_REMOVED" => "この旧式の書き方には対応していません。現在の例題の書式を確認してください。",
        "E_MULTILANG_CALL_UNREGISTERED" => "翻訳宣言のモジュール別名と、その版に登録された関数名を確認してください。",
        "E_MULTILANG_PIN_UNREGISTERED" => "この関数の登録内容で引数名を確認してください。別の関数で使える名前は指定できないことがあります。",
        "E_LOGIC_CALL_PIN_OWNER" => "呼び出した論理関数で使える引数名を確認してください。",
        "E_J1_UNREGISTERED_SURFACE" => "指定したソースのプロファイルに登録された表記を使ってください。",
        "E_J1_ROLE_AMBIGUOUS" => "この位置で表記の役割を一つに決められません。宣言や参照が区別できるように修正してください。",
        "E_MULTILANG_FULLWIDTH_SYNTAX" => "全角の構文記号や数字は使えません。示された位置の記号を半角に直してください。",
        "E_LOGIC_CALL_ARITY" => "引数の数が一致しません。登録された引数の不足・余分を確認してください。",
        "E_DDL_ACTIVATION_REQUIRED" => "ソースに翻訳の結び付きを明示してください。表示言語の設定とは別です。",
        "E_DDL_PUBLIC_BODY_SCOPE" => "公開関数の本体では、必須の有理数引数・加算・乗算・正確な有理数定数を使えます。",
        _ => return None,
    })
}

/// Keep the exact producer diagnostic alongside a separately labeled message.
/// An untranslated diagnostic carries no replacement text or inferred range.
pub fn japanese_presentation(diagnostic: &Value) -> Result<Value, &'static str> {
    let code = diagnostic.get("code").and_then(Value::as_str)
        .ok_or("E_DIAGNOSTIC_DISPLAY_INPUT: 진단 코드가 필요합니다")?;
    let original_message = diagnostic.get("message").and_then(Value::as_str)
        .ok_or("E_DIAGNOSTIC_DISPLAY_INPUT: 진단 문구가 필요합니다")?;
    let message = japanese_message(code, original_message);
    Ok(json!({"language":"ja","display_message":message,"diagnostic":diagnostic}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_japanese_term_preserves_the_actual_replacement() {
        let original = json!({
            "code": "E_PARSE",
            "message": "파싱 실패: E_J1_RETIRED_TERM: 「動詞」は「手続き」に変わりました (2:4)\n実行:動詞.\n^",
            "source_span": {"start": 19, "end": 25}
        });
        let localized = japanese_presentation(&original).unwrap();
        assert_eq!(localized["display_message"], "「動詞」は「手続き」に変わりました");
        assert_eq!(localized["diagnostic"], original);
    }

    #[test]
    fn parse_diagnostic_guidance_uses_the_cause_in_either_envelope() {
        let cases = [
            ("NAME-LINT-01: 예약어 '누리'는 식별자로 사용할 수 없습니다", "予約語は識別子"),
            ("NAME-LINT-01: '자원' 표기는 예약어 '쓸감'의 별칭입니다. 식별자로 사용할 수 없습니다", "予約語の別名"),
            ("TERM-LINT-01: 치명 금지어 '상태'는 사용할 수 없습니다", "正規の用語"),
            ("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT: disposition=KNOWN_OVERLAP '남기기' 표기는 '기록'의 별칭입니다.", "範囲が重なっています"),
            ("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT: disposition=UNRESOLVED '남기기' 표기는 '기록'의 별칭입니다.", "重ならないことを確認できません"),
            ("E_CALLABLE_SURFACE_SET_UNCLOSED: 명시 꼴바꿈은 `}`로 닫아야 합니다", "閉じる「}」"),
            ("E_CALL_TAIL_NO_SEED: 대응하는 씨앗이 없습니다", "定義が見つかりません"),
            ("E_VC04_READ_SNAPSHOT_ESCAPE: 최상위 정의에 임자 읽기값을 보존할 수 없습니다", "最上位の定義"),
            ("E_PACK_MIXED_SHAPE: 위치형 값꾸러미에는 조사나 고정 받는자리를 넣을 수 없습니다", "固定の引数名"),
            ("E_V25_DEFINITION_BINDING_CATEGORY: `채비`의 이름 도입에는 `:=`를 사용", "名前を初めて定義"),
            ("`그릇채비:`는 더 이상 허용하지 않습니다. 선언 블록은 `채비`만 사용합니다", "旧式の宣言ブロック"),
            ("명시 꼴바꿈", "明示的な変更"),
            ("상태머신: 해석할 수 없는 절입니다: 値", "状態機械"),
            ("호출가능 매개변수", "引数の宣言"),
            ("접미 순서는 값@단위/자원:핀~조사 여야 합니다 (~조사는 맨 끝)", "助詞」は最後"),
            ("파라미터", "引数の書き方"),
            ("조사 'と'에 해당하는 핀이 없습니다", "この助詞"),
            ("`남은물`에는 조사 `에`로 받는 자리가 없습니다. `전체`는 `에서`로 받습니다", "この助詞"),
            ("표현식", "値か式"),
            ("길잡이말(#...)은 더 이상 허용하지 않습니다. 설정:/보개:/슬기: 블록을 사용하세요", "旧式の「#」"),
        ];
        for (reason, expected) in cases {
            for message in [reason.to_owned(), format!("파싱 실패: {reason} (2:5)\n原文\n^")] {
                let original = json!({"code":"E_PARSE", "message":message, "source_span":{"start":6,"end":10}});
                let presented = japanese_presentation(&original).unwrap();
                assert_eq!(presented["diagnostic"], original);
                assert!(presented["display_message"].as_str().unwrap().contains(expected), "{reason}");
            }
        }
        let generic = japanese_message("E_PARSE", "파싱 실패: 未知の構文 (2:5)\nNAME-LINT-01: 예약어").unwrap();
        assert!(generic.starts_with("構文を解析できません"));
    }

    #[test]
    fn name_repair_and_receiving_place_advice_each_have_their_own_text() {
        const CODE: &str = "E_V25_DEFINITION_MIGRATION_REQUIRED";
        let cases = [
            (CODE, "E_V25_DEFINITION_MIGRATION_REQUIRED: 이름을 처음 정할 때는 `:=`를 씁니다. (1:1)\n물 = 10.\n^", "初めて使う名前に「=」は使えません。最初の値は「:=」で決めてください。例: 高さ := 3."),
            (CODE, "E_V25_DEFINITION_MIGRATION_REQUIRED: 값을 넣을 때는 `<-`를 씁니다. (1:9)\n물 := 1. 물 = 10.\n        ^", "値を代入するときは「<-」を使います。"),
            (CODE, "E_V25_DEFINITION_MIGRATION_REQUIRED: 이름을 처음 정하면 `:=`를, 이미 있는 이름에 값을 넣으면 `<-`를 씁니다. (1:9)\n물 보여주기. 물 = 10.\n        ^",
                "名前を初めて定めるときは「:=」を、すでにある名前に値を代入するときは「<-」を使います。"),
            ("E_PARSE", "파싱 실패: 받는 자리는 `(이름:씨)`로 적습니다. (1:3)\n(물) 붓기:움직씨 := { 물 보여주기. }.\n  ^", "引数は「(名前:型)」の形で書きます。"),
        ];
        for (code, message, expected) in cases {
            assert_eq!(japanese_message(code, message), Some(expected), "{message}");
        }
    }

    #[test]
    fn recently_observed_causes_preserve_the_producer_fields() {
        let cases = [
            ("E_RUNTIME_EXECUTION", "E_TUPLE_PERSISTENCE_UNBOUND: 원문에 결속된 위치별 씨를 확인할 수 없습니다: 위치값", "保存"),
            ("E_CHECK_TUPLE_SELECTION", "정적 위치", "実行前"),
            ("E_PROJECT_RUNTIME_SOURCE", "E_CHECK_TUPLE_SELECTION: 정적 위치", "実行前"),
            ("E_RUNTIME_EXECUTION", "E_TYPE_MISMATCH: 셈수 리터럴에는 명시 셈수로가 필요합니다", "明示的な変換"),
            ("E_V25_DEFINITION_MIGRATION_REQUIRED", "V25 정의에는 `:=`가 필요", ":="),
            ("E_RUNTIME_EXECUTION", "E_SYMBOLIC_FORMULA_UNSUPPORTED: 정리하기 (E_SYMBOLIC_DEFINEDNESS_OBLIGATION_REQUIRED_INTERNAL nonzero(x - 1))", "定義されるための条件"),
            ("E_RUNTIME_EXECUTION", "E_LOGICAL_INPUT_PROFILE_REQUIRED: 사건 조회에는 논리 입력 프로필이 필요합니다", "論理入力"),
            ("E_NUMERIC_COMPARISON_TYPE_MISMATCH", "서로 다른 수 종류는 자동 변환하지 않습니다", "比較"),
            ("E_CHECK_XY_SELECTION", "하나의 수 결속에 서로 다른 씨가 요구됩니다", "位置の指定"),
            ("E_EXACT_RATIONAL_VALUE_LIMIT", "기약분자 또는 분모가 256비트를 넘었습니다", "分子または分母"),
            ("E_RUNTIME_EXECUTION", "차림의 합계·평균에는 정확한 수 또는 같은 차원의 단위값을 넣어 주세요", "合計・平均"),
            ("E_TYPE_MISMATCH", "E_TYPE_MISMATCH: 수 종류의 정적 공급을 확정할 수 없습니다: 상세", "実行前"),
            ("E_RUNTIME_EXECUTION", "수치가 필요합니다", "数値"),
            ("E_TYPE_MISMATCH", "아크탄젠트에는 셈수가 필요합니다. `(((0.5) 셈수로) 아크탄젠트)`처럼 쓰세요.", "近似数が必要"),
            ("E_RUNTIME_EXECUTION", "범위의 처음과 끝에는 정수가 필요합니다. 상세", "整数"),
            ("E_RUNTIME_EXECUTION", "정의되지 않은 변수: それぞれ", "定義されていない名前"),
            ("E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID", "간격", "1以上"),
            ("E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED", "단위", "ステップ"),
            ("E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED", "접미", "ごと"),
            ("E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED", "결과자리", "正常終了経路"),
            ("E_RUNTIME_EXECUTION", "E_RUNTIME_UNSUPPORTED_STMT: 끝 훅", "終了時"),
            ("E_V25_END_HOOK_NOT_READY", "작품이 끝날 때 할 일은 `(마무리)할때`로 적습니다", "開発中"),
            ("E_RUNTIME_EXECUTION", "E_STATE_SPEC_INSTANCE_REQUIRED: 실행 대상", "状態機械"),
            ("E_STATE_SPEC_EVENT", "알림씨", "通知型"),
            ("E_STATE_SPEC_GUARD", "조건", "真偽"),
            ("E_PRODUCT_FIELD_UNKNOWN", "알 수 없는 필드", "フィールド名"),
            ("E_PARTICLE_NAME_AMBIGUOUS", "이름과 받는자리 경계가 둘 이상입니다", "境界"),
        ];
        for (code, message, expected) in cases {
            let diagnostic = json!({"code": code, "message": message,
                "source_span": {"start": 3, "end": 12}, "offending_field": "値"});
            let presented = japanese_presentation(&diagnostic).unwrap();
            assert_eq!(presented["diagnostic"], diagnostic);
            assert!(presented["display_message"].as_str().unwrap().contains(expected), "{code}");
        }
        for (code, message) in [
            ("E_PROJECT_RUNTIME_SOURCE", "unrelated source error"),
            ("E_CHECK_XY_SELECTION", "가려진 관찰 이름은 공개 참조가 아닙니다"),
            ("E_RUNTIME_EXECUTION", "E_SYMBOLIC_FORMULA_UNSUPPORTED: other"),
        ] {
            assert!(japanese_message(code, message).is_none());
        }
    }

    #[test]
    fn only_display_changes_and_unknown_causes_keep_the_producer_message() {
        let diagnostic = json!({"code":"E_PARSE","message":"문장 종결","source_span":{"start":3,"end":7},"offending_field":"値"});
        let localized = japanese_presentation(&diagnostic).unwrap();
        assert_eq!(localized["diagnostic"], diagnostic);
        assert_eq!(localized["display_message"],
            "文がここで終わらず、別の語が続いています。この位置の前に抜けている記号や名前がないか確認してください。");
        for (message, mark) in [("파싱 실패: 문장 종결: 짝이 없는 `)`가 있습니다", "「(」"), ("파싱 실패: 문장 종결: 짝이 없는 `]`가 있습니다", "「[」")] {
            assert!(japanese_message("E_PARSE", message).unwrap().contains(mark), "{message}");
        }
        let unknown = json!({"code":"E_RUNTIME_EXECUTION","message":"source-owned detail","source_span":null});
        let displayed = japanese_presentation(&unknown).unwrap();
        assert_eq!(displayed["diagnostic"], unknown);
        assert!(displayed["display_message"].is_null());
    }
}
