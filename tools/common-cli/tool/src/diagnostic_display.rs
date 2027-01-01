use serde_json::{json, Value};

/// Presentation only. Shared diagnostic codes, source ranges and program
/// values are produced by the runtime and are never replaced with translations.
// Match only rejected, unambiguous forms. Do not change the source or the span.
const FIRST_HINTS: &[(&str, &str, &str)] = &[
    ("이름 안의 빈칸을 없애세요. 다른 줄에 쓴 이름과 똑같이 적으세요.", "Remove spaces inside the name. Match the spelling on the other line.", "名前の中の空白を取り、別の行と同じ名前を書いてください。"),
    ("값 뒤에 보여주기를 붙여 쓰고 마침표를 찍으세요.", "Write 보여주기. after the value, with no spaces inside the word.", "値の後に、途中で空白を入れずに 보여주기. と書いてください。"),
    ("print나 console.log 대신 값 뒤에 보여주기를 쓰고 마침표를 찍으세요.", "Put 보여주기. after the value instead of using print or console.log.", "print や console.log の代わりに、値の後に 보여주기. と書いてください。"),
    ("문장 끝에는 점(.)을 하나 찍으세요.", "End the statement with a period (.).", "文の末尾に半角のピリオド (.) を一つ書いてください。"),
    ("계산 기호를 확인하세요. 곱하기는 *, 나누기는 /, 더하기는 +, 빼기는 -로 써요.", "Check the operator. Use * to multiply, / to divide, + to add and - to subtract.", "計算記号を確認してください。掛け算は *、割り算は /、足し算は +、引き算は - です。"),
    ("계산식 앞뒤의 괄호가 짝을 이루는지 확인하세요.", "Check that each opening parenthesis has a closing one around the calculation.", "計算式を囲む括弧が対になっているか確認してください。"),
    ("글의 앞뒤에 곧은 큰따옴표를 하나씩 쓰세요.", "Put a straight double quote at each end of the text.", "文字列の前後を半角の二重引用符で囲んでください。"),
    ("처음 값을 담을 때는 :=를 쓰세요. 이미 만든 이름의 값을 바꿀 때는 <-를 쓰세요.", "Use := to give a name its first value. Use <- to change an existing value.", "初めて値を入れるときは :=、既にある名前の値を変えるときは <- を使ってください。"),
    ("이 이름을 찾지 못했어요. 앞에서 만든 이름과 글자 하나씩 비교해 보세요.", "This name was not found. Compare it letter by letter with the name you defined.", "この名前が見つかりません。先に定義した名前と一文字ずつ比べてください。"),
    ("수와 단위는 @로 붙여 쓰세요. 더할 때는 길이와 시간처럼 종류가 다른 단위를 섞지 마세요.", "Join the number and unit with @ and no spaces. Do not add quantities of different kinds, such as length and time.", "数と単位は空白を入れずに @ でつないでください。長さと時間のように種類の違う量は足せません。"),
    ("옛은 이제 정한 말입니다. 이름에는 다른 낱말을 쓰세요.", "옛 is now a reserved word. Choose another name.", "옛 は予約語です。別の名前を使ってください。"),
    ("평균을 구하려면 값 뒤에 평균을 쓰세요. 예: (점수) 평균", "Put 평균 after the list, as in (점수) 평균.", "平均はリストの後に書きます。例: (점수) 평균"),
    ("곱하기는 x 대신 *를 쓰세요. 예: (가로 * 세로)", "Use * for multiplication, as in (가로 * 세로).", "掛け算には x の代わりに * を使います。例: (가로 * 세로)"),
    ("제곱은 ² 대신 ^ 2를 쓰세요. 예: (반지름 ^ 2)", "Use ^ 2 to square a value, as in (반지름 ^ 2).", "二乗には ² の代わりに ^ 2 を使います。例: (반지름 ^ 2)"),
    ("숫자와 단위 사이에 @를 쓰세요. 예: 3@cm", "Put @ between the number and the unit, as in 3@cm.", "数と単位の間に @ を書きます。例: 3@cm"),
];

fn beginner_hint(code: &str, source: &str) -> Option<usize> {
    let lines: Vec<_> = source.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let last = *lines.last()?;
    let word = |name: &str| !name.is_empty() && name.chars().all(|c| ('가'..='힣').contains(&c));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let defined = lines[0].split_once(":=").and_then(|(name, value)| {
        let name = name.trim();
        (word(&compact(name)) && digits(value.trim().strip_suffix('.')?)).then_some(name)
    });
    if code == "E_PARSE" && !source.contains('"') && !source.contains("//") {
        let value = last.strip_suffix(" 보여주기.").unwrap_or(last);
        if let Some(name) = value.strip_prefix("평균(").and_then(|x| x.strip_suffix(')')) {
            if word(name) { return Some(11); }
        }
        if let Some((left, right)) = value.strip_prefix('(').and_then(|x| x.strip_suffix(')'))
            .and_then(|x| x.split_once(" x ")) {
            if word(left) && word(right) { return Some(12); }
        }
        if value.strip_suffix('²').is_some_and(word) { return Some(13); }
        let number = value.split_once(":=").map_or(value, |(_, rhs)| rhs.trim().trim_end_matches('.'));
        if number.strip_suffix("cm").is_some_and(digits) { return Some(14); }
    }
    let shown = last.strip_suffix(" 보여주기.").map(str::trim);
    if code == "E_PARSE" && lines[0].starts_with("옛 :=") { return Some(10); }
    if !matches!(code, "E_PARSE" | "E_CHECK_UNKNOWN_NAME" | "E_UNIT_MISMATCH" | "E_RESULT_FLOW_DESTINATION_PLACE_REQUIRED")
        || lines.len() > 3 || source.contains("//") || source.contains('#') { return None; }
    if let Some(reference) = shown {
        if lines.len() == 2 {
            if let Some(name) = defined {
                if name != reference && compact(name) == compact(reference) { return Some(0); }
                if code == "E_CHECK_UNKNOWN_NAME" && word(reference) { return Some(8); }
            }
            if code == "E_CHECK_UNKNOWN_NAME" && word(reference)
                && lines[0].strip_prefix(reference).is_some_and(|s|s.trim().starts_with("<-")) { return Some(7); }
        }
        if word(reference) && lines[..lines.len()-1].iter().any(|line|
            !line.ends_with('.') && line.starts_with(reference) && (line.contains(":=") || line.contains("<-"))) {
            return Some(3);
        }
        if lines.len() == 3 && defined == Some(reference) {
            if let Some(middle) = lines[1].strip_prefix(reference).map(str::trim) {
                if middle == "++." || middle.starts_with("+=") || middle.starts_with(":=")
                    || middle.strip_prefix("->").is_some_and(|s| digits(s.trim().trim_end_matches('.'))) {
                    return Some(7);
                }
            }
        }
        if lines.len() == 1 {
            if let Some(inner) = reference.strip_prefix('(').and_then(|s|s.strip_suffix(')')) {
                for op in ['×','÷','X','＋','−'] {
                    if inner.split_once(op).is_some_and(|(a,b)|digits(a.trim()) && digits(b.trim())) {
                        return Some(4);
                    }
                }
            }
            if reference.chars().all(|c|c.is_ascii_digit() || matches!(c, '(' | ')' | '+' | ' '))
                && reference.contains('+') && reference.matches('(').count().abs_diff(reference.matches(')').count()) == 1 {
                return Some(5);
            }
            if matches!(reference.chars().next(), Some('"' | '“' | '‘' | '\'')) &&
                word(reference.trim_matches(['"','“','”','‘','’','\''])) { return Some(6); }
        }
    }
    if lines.len() == 3 {
        if let (Some(name), Some((target, _))) = (defined, lines[1].split_once("<-")) {
            if name != target.trim() && name == compact(target) && shown == Some(name) {
                return Some(0);
            }
        }
    }
    let output = if last.starts_with('(') { last.rsplit_once(") ") } else { last.split_once(' ') };
    if let Some((value, verb)) = output {
        let short = compact(verb);
        if (matches!(short.as_str(), "보여줘." | "보이기.") || (short == "보여주기." && verb != short))
            && (defined == Some(value) || (last.starts_with('(') && last.contains(')'))) {
            return Some(1);
        }
    }
    if lines.len() == 1 {
        let call = last.trim_end_matches(';');
        if let Some(args) = call.strip_prefix("print(").or_else(||call.strip_prefix("console.log("))
            .and_then(|s|s.strip_suffix(')')) {
            if digits(args.trim()) || args.split_once('+').is_some_and(|(a,b)|digits(a.trim()) && digits(b.trim())) {
                return Some(2);
            }
        }
    }
    if code == "E_PARSE" && matches!(last.chars().last(),Some(';'|'。'|','))
        && last.contains(" 보여주기") && !last.contains('{') { return Some(3); }
    let text = if lines.len() == 2 { lines[0] } else { last };
    // Only a misplaced or missing separator between a number and the
    // supported units. A fraction, a compound unit or an exponent may
    // already have a specific diagnosis; do not replace that diagnosis.
    let missing = text.char_indices().any(|(i, ch)| {
        if !ch.is_ascii_digit() { return false; }
        let after = &text[i+1..];
        let unit = after.trim_start();
        let spaced = after.len() != unit.len();
        let unit = if let Some(right) = unit.strip_prefix('@') {
            if !spaced && !right.starts_with(char::is_whitespace) { return false; }
            right.trim_start()
        } else { unit };
        ["cm","m","s"].iter().any(|name| unit.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '.', ')', '+', '-', '*', '/'])))
    });
    if !text.contains(['"', '{', '^']) &&
        ((code == "E_PARSE" && missing)
            || (code == "E_UNIT_MISMATCH" && text.contains('+') && text.contains("@m") && text.contains("@s"))) {
        return Some(9);
    }
    None
}

pub(crate) fn add_beginner_hint(mut error: crate::preprocess::ExecutionDiagnostic, source: &str)
    -> crate::preprocess::ExecutionDiagnostic {
    if let Some(i) = beginner_hint(error.code, source) {
        let hint = FIRST_HINTS[i].0;
        let message = &mut error.message;
        // The presentation layer only removes a trailing location, source
        // line and caret. Leave those bytes together at the end.
        let location = message.rsplit_once('\n').and_then(|(before, caret)| {
            if caret.trim() != "^" { return None; }
            let (head, _) = before.rsplit_once('\n')?;
            let (reason, coords) = head.rsplit_once(" (")?;
            let (line, col) = coords.strip_suffix(')')?.split_once(':')?;
            if line.parse::<usize>().is_err() || col.parse::<usize>().is_err() { return None; }
            Some(reason.len())
        });
        if let Some(index) = location {
            message.insert_str(index, &format!(" {hint}"));
        } else {
            message.push('\n');
            message.push_str(hint);
        }
    }
    error
}

fn has_first_hint(message: &str, hint: &str) -> bool {
    message.lines().any(|line| {
        let body = line.rsplit_once(" (").filter(|(_, tail)| tail.ends_with(')'))
            .map_or(line, |(body, _)| body);
        body == hint || body.strip_suffix(hint).is_some_and(|prefix| prefix.ends_with(' '))
    })
}

fn approved_guidance(code: &str, message: &str) -> Option<(&'static str, &'static str)> {
    if code == "E_PARSE" && message.contains("이름 안의 전각 빈칸을 지우고 ") {
        return Some(("Remove the full-width space inside the name and write it as one word.",
            "名前の中の全角スペースを取り、続けて書いてください。"));
    }
    if let Some((_, en, ja)) = FIRST_HINTS.iter().find(|(ko, _, _)| has_first_hint(message, ko)) {
        return Some((*en, *ja));
    }
    if !matches!(code, "E_PARSE" | "E_RUNTIME_EXECUTION" | "E_RENDEZVOUS_PRODUCT_OPEN" | "E_TYPE_MISMATCH") {
        return None;
    }
    let detail = message.strip_prefix("파싱 실패: ").unwrap_or(message);
    let first = detail.lines().next().unwrap_or("");
    let text = first.strip_prefix("NAME-LINT-01: ").unwrap_or(first);
    let text = text.strip_prefix("E_RENDEZVOUS_PRODUCT_OPEN: ").unwrap_or(text);
    let text = text.strip_prefix("E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: ").unwrap_or(text);
    for (ko, en, ja) in [
        ("도 단위가 든 차림의 합계는 구할 수 없습니다. 도끼리 더할 때는 +를 쓰세요.", "You cannot sum a list containing angles in degrees. Use + to add angles in degrees.", "度を単位とする値を含むリストの合計は求められません。度どうしの加算には + を使ってください。"),
        ("동기 알림(<~~, ~~>)은 실행할 수 없습니다.", "Synchronous notifications (<~~, ~~>) cannot be executed.", "同期通知（<~~, ~~>）は実行できません。"),
        ("도 단위가 있는 값의 크기는 견줄 수 없습니다.", "You cannot compare the magnitudes of values in degrees.", "度を単位とする値の大小は比較できません。"),
        ("도 단위에 이 연산을 쓸 수 없습니다.", "This operation cannot be used with degrees.", "度を単位とする値にはこの演算を使えません。"),
        ("도를 씨 이름으로 쓸 수 없습니다. 각도 값에 30@도처럼 단위를 붙이세요.", "You cannot use 도 as a type name. Add the unit to the angle, as in 30@도.", "型名に 도 は使えません。30@도 のように角度の値に単位を付けてください。"),
        ("이름에는 빈칸을 넣지 않습니다. 첫거리처럼 붙여 쓰세요.", "A name cannot contain spaces. Write 첫거리 as one word.", "名前に空白は入れられません。첫거리 のように続けて書いてください。"),
        ("곱하려면 x 대신 *를 쓰세요. 3 * 4 보여주기.", "To multiply, use * instead of x. For example, 3 * 4.", "掛け算には x ではなく * を使います。例 3 * 4"),
    ] {
        if text == ko || text.strip_prefix(ko).is_some_and(|tail| tail.starts_with(" ("))
            || (code == "E_PARSE" && matches!(first, "문장 종결" | ")") && detail.lines().nth(1).is_some_and(|line| line.starts_with(ko)))
        {
            return Some((en, ja));
        }
    }
    if code == "E_PARSE" && matches!(first, "문장 종결" | ")") {
        let hint = detail.lines().nth(1)?;
        if hint.starts_with("이름에는 빈칸을 넣지 않습니다.") {
            return Some(("A name cannot contain spaces. Write it as one word.", "名前に空白は入れられません。続けて書いてください。"));
        }
        if hint.starts_with("곱하려면 x 대신 *를 쓰세요.") {
            return Some(("To multiply, use * instead of x.", "掛け算には x ではなく * を使います。"));
        }
    }
    None
}

pub fn japanese_message<'a>(code: &str, message: &'a str) -> Option<&'a str> {
    if code == "E_PARSE" {
        let detail = message.strip_prefix("파싱 실패: ").unwrap_or(message);
        if let Some((first, rest)) = detail.split_once('\n') {
            if matches!(first, "문장 종결" | ")") {
                let hint = rest.lines().next().unwrap_or("");
                if hint.starts_with("名前に空白は入れられません。") || hint.starts_with("掛け算には x ではなく * を使います。") {
                    return Some(hint.rsplit_once(" (").map_or(hint, |(text, _)| text));
                }
            }
        }
    }
    if let Some(pair) = approved_guidance(code, message) { return Some(pair.1); }
    if code == "E_WORK_SLICE_RESUME_STATE" && message.contains("자원 변경 기록이 보관 한도를 넘었습니다 (LimitExceeded)") {
        return Some("資源の変更記録が保存上限を超え、この刻みは完了していません。一度に変更する項目を減らすか、複数の刻みに分けてください。風邪の例では最初の刻みが2,470人で完了し、2,480人で停止しました。人数は作品によって異なります。");
    }
    let first_line = message.lines().next().unwrap_or("");
    let detail = first_line.strip_prefix("파싱 실패: ").unwrap_or(first_line);
    if code == "E_RUNTIME_EXECUTION" && detail == "0으로 나눌 수 없습니다" {
        return Some("0で割ることはできません。割る数を確認してください。");
    }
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
    if matches!(code, "E_SELECTION_TEXT_INDEX" | "E_RUNTIME_EXECUTION" | "E_PARSE")
        && detail.starts_with("E_SELECTION_TEXT_INDEX: 글 위치는 0 이상의 정수")
    {
        return Some("文字の番号は0以上の整数で書いてください。");
    }
    if matches!(code, "E_SELECTION_TEXT_BOUNDS" | "E_RUNTIME_EXECUTION" | "E_PARSE")
        && detail.starts_with("E_SELECTION_TEXT_BOUNDS: 글 위치가 글자 수 범위")
    {
        return Some("その番号の文字はありません。最初の文字は[0]、最後の文字は[長さ - 1]です。");
    }
    if matches!(code, "E_TYPE_MISMATCH" | "E_RUNTIME_EXECUTION")
        && detail.contains("도 단위의 삼각함수 값은 식으로 남을 수 있습니다")
    {
        return Some("三角関数の値は式のまま残ることがあります。近似値が必要なときは、角度を度からラジアンに変換して `셈수로` を使ってください。");
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_TYPE_MISMATCH" | "E_CHECK_UNKNOWN_NAME" | "E_PARSE") {
        if detail.contains("셈수를 담으려면") {
            return Some("初めから近似数として定義してください。例: 물:셈수 := (3) 셈수로.");
        }
        if detail.contains("첫번째·마지막의 답은 없음일 수 있습니다") {
            return Some("先頭や末尾の値がない場合があります。空でないことを確認して番号で取り出してください。");
        }
        if detail.contains("채우기: 주입 키가 누락되었습니다:") {
            return Some("文字列の空欄に入れる値を指定してください。");
        }
        if detail.contains("거르기에는 한 값만 받는 셈씨") {
            return Some("絞り込みには引数を一つ取る関数を使ってください。外側の値との比較は繰り返しの中で行ってください。");
        }
        if detail.contains("최솟값에는 글 대신 수") {
            return Some("最小値には文字列ではなく数を使ってください。");
        }
        if detail.contains("최댓값에는 글 대신 수") {
            return Some("最大値には文字列ではなく数を使ってください。");
        }
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_TYPE_MISMATCH")
        && detail.starts_with("E_TYPE_MISMATCH: 셈수로 계산할 때는 함께 쓰는 수도")
    {
        return Some("近似数の計算では、相手の数も近似数にしてください。例: (値) 셈수로");
    }
    if matches!(code, "E_PARSE" | "E_UNUSED_EXPRESSION")
        && detail.starts_with("E_UNUSED_EXPRESSION: 이 식의 값을 쓰는 곳이 없습니다")
    {
        return Some("式の値が使われていません。名前に入れるか、式の後に「表示」を書いてください。");
    }
    if matches!(code, "E_MODEL_TICK_POLICY" | "E_MODEL_ONESHOT_TICKS_CANDIDATE")
        && detail.starts_with("E_MODEL_ONESHOT_TICKS_CANDIDATE:")
    {
        return Some("モデルを解くのは1回だけです。--마디수 1 で実行してください。計算の間隔と終わりの時刻はプログラムの中に書きます。");
    }
    if code == "E_PARSE" && detail.starts_with("送り手を示すときは「の」") {
        return Some("送り手を示すときは「の」ではなく「의」を使ってください。例: (扉)의 (() 開扉) ~> 店.");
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
    // Japanese draft, pending native-speaker review.
    // Japanese draft, pending native-speaker review.
    if (code == "E_PARSE" && detail.starts_with("E_UNIT_FRACTION_GROUP:"))
        || code == "E_UNIT_FRACTION_GROUP"
    {
        return Some("分数全体に単位を付けるときは分数を括弧で囲んでください。単位の付いた数で割るときは数と単位を括弧で囲んでください。");
    }
    let cause = detail.split_once(':').map(|(name, _)| name).unwrap_or(code);
    if code == "E_TYPE_MISMATCH" && detail.starts_with(
        "E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: E_MOVEMENT_NO_RESULT:"
    ) || code == "E_MOVEMENT_NO_RESULT" {
        return Some(if detail.contains("값이 있어야 하는 자리에 쓸 수 없습니다") {
            // Japanese draft, pending native-speaker review.
            "手続きは値を返さないので、値が必要な場所には書けません。呼び出しだけを一行に書き、変わった値は次の行で確かめてください。"
        } else {
            "手続きは値を返しません。名前に代入せず、呼び出しだけを書いてください。"
        });
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_PARSE") || code == cause {
        match cause {
            "E_HOOK_WRITE_CLASH" => return Some("同じステップで二つの「になったとき」が同じ名前の値を変えようとしました。一つにまとめてください。"),
            "E_OFFSET_TEMPERATURE_ARITHMETIC" => return Some("摂氏や華氏の温度どうしは足せません。"),
            "E_UNIT_ALREADY_ATTACHED" => return Some("この値にはもう単位があります。単位をもう一度付けることはできません。"),
            "E_MAP_DUPLICATE_KEY" => return Some("同じキーが二度出ています。キーごとに値は一つだけ書いてください。"),
            "E_TEXT_INDEX_OUT_OF_RANGE" => return Some("指定した番号の文字はありません。最初の文字は0番です。"),
            _ => {}
        }
    }
    Some(match code {
        "E_PARSE" if message.contains("일본어 표시 명령을 쓰려면 원문 첫 줄에 #!日本語") => "日本語のソースは先頭に「#!日本語」と書き、日本語プロファイルで実行してください。",
        "E_PARSE" if detail.starts_with("같은 지역 범위에 같은 이름을 중복 결속할 수 없습니다") =>
            "同じ範囲に同じ名前がすでにあります。値を変えるときは「<-」を使います。例: 水 <- 4.",
        "E_PARSE" if detail.starts_with("`数`という型はありません。") =>
            "「数」という型はありません。「整数」か「有理数」を選んでください。",
        "E_PARSE" if message.contains("괄호 안 값 사이에 연산자·쉼표 또는 호출 조사가 필요합니다") => "括弧内の値と値の間には演算子、コンマ、または呼び出しの助詞が必要です。",
        "E_PARSE" if message.contains("핀 '") && (message.contains("'을 찾을 수 없습니다") || message.contains("'를 찾을 수 없습니다")) => "指定された引数名が見つかりません。呼び出す関数の宣言で引数名を確認してください。",
        "E_PARSE" if detail.starts_with("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT:")
            && detail.contains("의 별칭입니다.") && detail.contains("같은 종류의 값을 받을 수 있습니다") =>
            "二つの名前は別名によって同じ定義名になります。受け取る値の範囲が重なっています。元の診断に示された名前または引数を区別してください。",
        "E_PARSE" if detail.starts_with("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT:")
            && detail.contains("의 별칭입니다.") =>
            "二つの名前は別名によって同じ定義名になります。受け取る値の範囲が重ならないことを確認できません。元の診断に示された名前または引数を区別してください。",
        "E_PARSE" if message.contains("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT") && message.contains("같은 종류의 값을 받을 수 있습니다") => "同じ名前の二つの定義は受け取る値の範囲が重なっています。定義名または引数を区別してください。",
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
        "E_PARSE" if detail.starts_with("E_COLLECTION_CONSTRUCTOR_ELEMENT_TYPE_REQUIRED: 빈 `") =>
            "空の列で始めるときは、何を入れるかを名前のあとに書いてください。例: 点数:(整数)配列 := 列[].",
        "E_PARSE" if detail.starts_with("짝맞춤은 `:` 없이") =>
            "マップには「:」を使わず、キーと値をコンマで順に並べます。例: (\"a\", 1, \"b\", 2) マップ",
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
        "E_V25_END_HOOK_NOT_READY" | "E_PARSE" if message.contains("조건이나 다른 묶음 밖으로 옮기세요") =>
            "「(마무리)할때」を条件やブロックの外に移してください。作品の開始手続きの直下か、ソースの最上位に書きます。",
        "E_V25_END_HOOK_NOT_READY" =>
            "作品が終わるときの処理は「(마무리)할때」と書きます。",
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
        "E_RUNTIME_EXECUTION" if message.starts_with("함수 '") && (message.ends_with("'를 찾을 수 없습니다") || message.ends_with("'을 찾을 수 없습니다")) =>
            "呼び出した関数が見つかりません。関数名と引数を確認してください。例: (1, 1) 有理数 表示.",
        "E_RUNTIME_EXECUTION" if message.starts_with("실행할 문장이 없습니다") =>
            "実行する文がありません。定義したものを呼び出すか、表示する文を書いてください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("업데이트 함수 '") && (message.ends_with("'를 찾을 수 없습니다") || message.ends_with("'을 찾을 수 없습니다")) =>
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
        "E_TYPE_MISMATCH" if (message.starts_with("E_TYPE_MISMATCH: 하나의 수 결속에 서로 다른 씨가 요구됩니다:")
            || message.starts_with("E_TYPE_MISMATCH: 같은 자리에 서로 다른 수의 씨가 필요합니다:")) && message.contains("(값 나눔수로)") =>
            "正確な数と近似数の型が一致しません。近似数には「(値 셈수로)」、正確な数には「(値 나눔수로)」で明示的に変換するか、同じ数の型を使ってください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_TUPLE_PERSISTENCE_UNBOUND:") =>
            "値の組を保存するための、ソースで確定した各位置の型を確認できません。宣言と代入の型を確認してください。",
        "E_CHECK_TUPLE_SELECTION" =>
            "位置ごとに型が異なる値の組では、範囲内で実行前に確定できる整数の位置、または終点を含まない範囲を指定してください。",
        "E_PROJECT_RUNTIME_SOURCE" if message.starts_with("E_CHECK_TUPLE_SELECTION:") =>
            "位置ごとに型が異なる値の組では、範囲内で実行前に確定できる整数の位置、または終点を含まない範囲を指定してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_TYPE_MISMATCH: 이미 셈수로 바꾼 값입니다") =>
            "すでに近似値に変換されています。代入先の型を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("E_TYPE_MISMATCH: 어림한 수로 쓰려면 수 뒤에 셈수로를 붙이세요. 예: (0.5 셈수로)") =>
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
        "E_CHECK_XY_SELECTION" if message.contains("하나의 수 결속에 서로 다른 씨가 요구됩니다")
            || message.contains("같은 자리에 서로 다른 수의 씨가 필요합니다") =>
            "位置の指定に使う数の型が一致しません。元の診断に示された数の型を確認し、必要な変換を明示してください。",
        "E_EXACT_RATIONAL_VALUE_LIMIT" =>
            "約分した分子または分母が現在の上限を超えています。元の診断に示された上限を確認してください。",
        "E_RUNTIME_EXECUTION" if message.starts_with("차림의 합계·평균에는 정확한 수 또는 같은 차원의 단위값을 넣어 주세요") =>
            "列の合計・平均には、正確な数または同じ次元の単位を持つ値を入れてください。",
        "E_TYPE_MISMATCH" if message.contains("나눗셈의 답은 나누어떨어져도 나눔수입니다") =>
            "割り算の結果は、割り切れても有理数です。分数をそのまま使うなら、名前の型を「有理数」にしてください。",
        "E_TYPE_MISMATCH" if message.starts_with("E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다:") =>
            "数の型を実行前に確定できません。候補の値や呼び出す関数の引数の型を確認してください。自動変換はされません。",
        "E_RUNTIME_EXECUTION" | "E_SELECTION_RANGE_BOUNDS" if message.contains("E_SELECTION_RANGE_BOUNDS: 빈 차림이라") =>
            "空の列なので、選べる値がありません。先に値を入れてください。",
        "E_RUNTIME_EXECUTION" | "E_SELECTION_RANGE_BOUNDS" if message.contains("E_SELECTION_RANGE_BOUNDS: 칸이 ") =>
            "範囲の終わりに書けるのは、列の値の個数までです。始まりは終わりより大きくできません。例: 値が三つなら [0..<3]",
        "E_RUNTIME_EXECUTION" if message.starts_with("소수점 앞과 뒤에 모두 숫자가 있어야") =>
            "小数点の前と後ろの両方に数字が必要です。例: 1.0、0.5",
        "E_VC17_ADMISSION" if message.starts_with("직접 만든 셈씨(‘") && message.contains("変換する") =>
            "自分で作った関数は「変換する」で使ってください。例: (列[1, 2], 二倍) 変換する",
        "E_VC17_ADMISSION" if message.starts_with("직접 만든 셈씨(‘") =>
            "自分で作った関数は、名札を付けずに順に入れてください。例: (차림[1, 2], 두배) 바꾸기",
        "E_RUNTIME_EXECUTION" if message.starts_with("범위의 처음과 끝에는 정수가 필요합니다") =>
            "範囲の始まりと終わりには整数が必要です。平方根が整数にならないときは、整数に変えてから書いてください。",
        "E_RUNTIME_EXECUTION" if message == "최솟값에는 글 대신 수를 넣으세요." =>
            "最小値には文字列ではなく数を渡してください。",
        "E_RUNTIME_EXECUTION" if message == "최댓값에는 글 대신 수를 넣으세요." =>
            "最大値には文字列ではなく数を渡してください。",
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
        "E_MULTILANG_PARTICLE_UNREGISTERED" => "この関数ではその助詞を使えません。登録された助詞を確認するか、引数名を指定してください。",
        "E_MULTILANG_PARTICLE_AMBIGUOUS" => "同じ助詞に対応する引数が複数あります。引数名を指定してください。",
        "E_MULTILANG_PIN_UNREGISTERED" => "この関数の登録内容で引数名を確認してください。別の関数で使える名前は指定できないことがあります。",
        "E_LOGIC_CALL_PIN_OWNER" => "呼び出した論理関数で使える引数名を確認してください。",
        "E_J1_UNREGISTERED_SURFACE" => "指定したソースのプロファイルに登録された表記を使ってください。",
        "E_J1_ROLE_AMBIGUOUS" => "この位置で表記の役割を一つに決められません。宣言や参照が区別できるように修正してください。",
        "E_MULTILANG_FULLWIDTH_SYNTAX" => "全角の構文記号や数字は使えません。示された位置の記号を半角に直してください。",
        "E_REACTION_LIMIT" => "通知を受けて通知を送る回数が多すぎるため、止めました。このステップの変更はすべて取り消されます。終わりがない場合は、いつまで送るかを「なら」で決めてください。終わりがある場合は、いくつかのステップに分けて送ってください。",
        "E_REACTION_ABORTED" => "通知を受ける側で約束が守られなかったため、このステップの変更はすべて取り消されました。通知を送る側では、この失敗を受け取れません。通知を受ける動作の中で処理してください。",
        "E_LOGIC_CALL_ARITY" => "引数の数が一致しません。登録された引数の不足・余分を確認してください。",
        "E_DDL_ACTIVATION_REQUIRED" => "ソースに翻訳の結び付きを明示してください。表示言語の設定とは別です。",
        "E_DDL_PUBLIC_BODY_SCOPE" => "公開関数の本体では、必須の有理数引数・加算・乗算・正確な有理数定数を使えます。",
        _ => return None,
    })
}

/// Keep the producer's example or index when the Japanese display needs it.
pub fn japanese_display_text(code: &str, message: &str) -> Option<String> {
    if let Some((_, _, ja)) = FIRST_HINTS.iter().find(|(ko, _, _)| has_first_hint(message, ko)) {
        return Some((*ja).to_owned());
    }
    let first = message.lines().next().unwrap_or("");
    let detail = first.strip_prefix("파싱 실패: ").unwrap_or(first);
    if code == "E_SCENE_UNIT" || (code == "E_RUNTIME_EXECUTION" && detail.starts_with("E_SCENE_UNIT: ")) {
        let reason = detail.strip_prefix("E_SCENE_UNIT: ").unwrap_or(detail);
        if reason.starts_with("축에 단위가 있으면 모든 자리에도 단위를 붙이세요") {
            return Some("軸に単位がある場合は、すべての位置にも単位を付けてください。".into());
        }
        if reason.starts_with("자리에 단위가 있으면 가로범위와 세로범위에도 단위를 붙이세요") {
            return Some("位置に単位がある場合は、横と縦の範囲にも単位を付けてください。".into());
        }
        if reason.starts_with("축과 자리에는 모두 단위를 붙이세요. 예: 3@m") {
            return Some("軸と位置のすべてに単位を付けてください。例: 3@m".into());
        }
        if let Some(pair) = reason.strip_prefix("반지름의 단위(") {
            let (radius, center) = pair.split_once(")와 중심의 단위(")?;
            let (center, _) = center.split_once(")가 다릅니다.")?;
            return Some(format!("半径の単位 {radius} と中心の単位 {center} が合いません。同じ種類の単位を使ってください。"));
        }
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_TAN_UNDEFINED") &&
        (code == "E_TAN_UNDEFINED" || detail.starts_with("E_TAN_UNDEFINED:"))
    {
        return Some("90度と270度のタンジェントは定義されていません。".into());
    }
    if matches!(code, "E_TYPE_MISMATCH" | "E_RUNTIME_EXECUTION") &&
        detail.contains("도와 라디안은 바로 더하거나 뺄 수 없습니다")
    {
        return Some("度とラジアンはそのまま足したり引いたりできません。度どうしで計算してください。".into());
    }
    if matches!(code, "E_PARSE" | "E_UNIT_UNKNOWN") {
        let reason = detail.strip_prefix("E_UNIT_UNKNOWN: ").unwrap_or(detail);
        if let Some((name, _)) = reason.strip_prefix("단위 '").and_then(|tail| tail.split_once('\'')) {
            return Some(format!("単位「{name}」が分かりません。単位の名前を確かめてください。"));
        }
    }
    if matches!(code, "E_EMPTY_COLLECTION" | "E_RUNTIME_EXECUTION") {
        let reason = detail.strip_prefix("E_EMPTY_COLLECTION: ").unwrap_or(detail);
        for (prefix, name) in [("빈 차림에는 최솟값이 없습니다", "最小値"), ("빈 차림에는 최댓값이 없습니다", "最大値")] {
            if reason.starts_with(prefix) {
                return Some(format!("空の列には{name}がありません。数を1つ以上入れてください。"));
            }
        }
    }
    if matches!(code, "E_PARSE" | "E_UNIT_MISMATCH") {
        let reason = detail.strip_prefix("E_UNIT_MISMATCH: ").unwrap_or(detail);
        if let Some(units) = reason.strip_prefix("단위 차원이 다릅니다: ") {
            let (left, right) = units.split_once(" vs ")?;
            return Some(format!("単位の種類が違うので計算できません: {left} と {right}"));
        }
    }
    if code == "E_CHECK_NILADIC_CALL_REQUIRED" {
        let advice = detail.strip_prefix("E_CHECK_NILADIC_CALL_REQUIRED: ").unwrap_or(detail);
        if advice.contains("手続きを呼ぶには「() ") {
            return Some(advice.split(" (").next()?.to_owned());
        }
    }
    if matches!(code, "E_PARSE" | "E_UNUSED_EXPRESSION") {
        if let Some(advice) = detail.strip_prefix("E_UNUSED_EXPRESSION: ") {
            if advice.starts_with("手続き「") || advice.starts_with("手続きを呼ぶには「() ") || advice.starts_with("式の値が使われていません。") {
                return Some(advice.to_owned());
            }
        }
    }
    if matches!(code, "E_PARSE" | "E_CHECK_UNKNOWN_NAME") {
        if let Some(name) = detail.strip_prefix("E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: ") {
            let name = name.split_whitespace().next()?;
            return Some(format!("定義されていない名前です: {name}"));
        }
    }
    if message.contains("E_UNIT_OPERATOR_SPACING:") {
        let mut examples = message.lines().next()?.split('`');
        let expression = examples.nth(1)?;
        let mut text = format!("単位の後にある演算子の両側を空けてください。例：`{expression}`");
        if let Some(unit) = examples.nth(1) {
            text.push_str(&format!("。単位をまとめる場合は `{unit}` と書きます。"));
        }
        return Some(text);
    }
    if message.contains("단위가 있는 값은 아직 거듭제곱할 수 없습니다.") {
        let mut text = "単位のある値はまだ累乗できません。".to_owned();
        if let Some(square) = message.lines().next()?.split('`').nth(1) {
            text.push_str(&format!("二乗は `{square}` のように掛け算で書いてください。"));
        } else {
            text.push_str("同じ値を繰り返し掛けてください。");
        }
        return Some(text);
    }
    let text = japanese_message(code, message)?;
    let mut text = text.to_owned();
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_MAP_DUPLICATE_KEY") {
        if let Some(detail) = message.strip_prefix("E_MAP_DUPLICATE_KEY: ") {
            let key = detail.split_once("열쇠는 ‘").and_then(|(_, rest)| rest.split_once("’입니다."))
                .or_else(|| detail.split_once("열쇠 ‘").and_then(|(_, rest)| rest.split_once("’가 두 번")));
            if let Some((key, _)) = key { text.push_str(&format!(" キー: 「{key}」")); }
        }
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_HOOK_WRITE_CLASH") {
        if let Some(detail) = message.strip_prefix("E_HOOK_WRITE_CLASH: ") {
            if let Some((_, names)) = detail.split_once("같은 이름을 바꾸려고 합니다: ") {
                let names = names.split_once(". ").map_or(names, |(names, _)| names);
                text.push_str(&format!(" 名前: {names}"));
            }
        }
    }
    if matches!(code, "E_PARSE" | "E_UNIT_FRACTION_GROUP") {
        let detail = message.strip_prefix("파싱 실패: ").unwrap_or(message);
        if let Some(advice) = detail.strip_prefix("E_UNIT_FRACTION_GROUP: ") {
            let mut examples = advice.lines().next()?.split('`');
            if let (Some(fraction), Some(division)) = (examples.nth(1), examples.nth(1)) {
                return Some(format!("分数全体に単位を付けるときは `{fraction}` のように括弧で囲んでください。単位の付いた数で割るときは `{division}` と書いてください。"));
            }
        }
    }
    if code == "E_RUNTIME_EXECUTION" || code == "E_HOOK_WRITE_CLASH" {
        if let Some(detail) = message.strip_prefix("E_HOOK_WRITE_CLASH: ") {
            if let Some((_, example)) = detail.split_once(". 例: ") {
                return Some(format!("{text} 例: {example}"));
            }
            if let Some((_, advice)) = detail.split_once(". 同じ条件の ") {
                return Some(format!("{text} 同じ条件の {advice}"));
            }
        }
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_TEXT_INDEX_OUT_OF_RANGE") {
        if let Some(index) = message.strip_prefix("E_TEXT_INDEX_OUT_OF_RANGE: 글바꾸기에서 ")
            .and_then(|detail| detail.split_once("번 글자가 없습니다"))
            .and_then(|(number, _)| number.parse::<usize>().ok())
        {
            return Some(format!("{index}番の文字はありません。最初の文字は0番です。"));
        }
    }
    Some(text.to_owned())
}

/// English guidance for this diagnostic, without selecting a source profile.
pub fn english_message(code: &str, message: &str) -> Option<&'static str> {
    if let Some(pair) = approved_guidance(code, message) { return Some(pair.0); }
    if code == "E_WORK_SLICE_RESUME_STATE" && message.contains("자원 변경 기록이 보관 한도를 넘었습니다 (LimitExceeded)") {
        return Some("The resource change log exceeded its storage limit. This step did not finish. Change fewer cells per step or split the changes over several steps. In the cold simulation, the first step finished with 2,470 people and stopped with 2,480. The limit varies by program.");
    }
    let detail = message.strip_prefix("파싱 실패: ").unwrap_or(message);
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_TYPE_MISMATCH" | "E_CHECK_UNKNOWN_NAME" | "E_PARSE") {
        if detail.contains("셈수를 담으려면") {
            return Some("Declare the name as approximate from its first value. Example: 물:셈수 := (3) 셈수로.");
        }
        if detail.contains("첫번째·마지막의 답은 없음일 수 있습니다") {
            return Some("The first or last value may be absent. Check that the list is nonempty and select by index.");
        }
        if detail.contains("채우기: 주입 키가 누락되었습니다:") {
            return Some("Supply the missing value for the placeholder in the text.");
        }
        if detail.contains("거르기에는 한 값만 받는 셈씨") {
            return Some("Use a one-argument function for filtering. Compare with an outside value inside a loop.");
        }
        if detail.contains("최솟값에는 글 대신 수") {
            return Some("Use numbers, not text, for the minimum.");
        }
        if detail.contains("최댓값에는 글 대신 수") {
            return Some("Use numbers, not text, for the maximum.");
        }
    }
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_TYPE_MISMATCH")
        && detail.starts_with("E_TYPE_MISMATCH: 셈수로 계산할 때는 함께 쓰는 수도")
    {
        return Some("When calculating with an approximate number, convert the other number too. For example, `((5/3) 셈수로)`.");
    }
    if matches!(code, "E_PARSE" | "E_UNUSED_EXPRESSION")
        && detail.starts_with("E_UNUSED_EXPRESSION: 이 식의 값을 쓰는 곳이 없습니다")
    {
        return Some("The value of this expression is unused. Assign it to a name or write `보여주기` after the expression.");
    }
    if matches!(code, "E_MODEL_TICK_POLICY" | "E_MODEL_ONESHOT_TICKS_CANDIDATE")
        && detail.starts_with("E_MODEL_ONESHOT_TICKS_CANDIDATE:")
    {
        return Some("Solve the model once. Run it with `--마디수 1`. Set the calculation interval and end time in the program.");
    }
    if code == "E_RUNTIME_EXECUTION" && detail == "최솟값에는 글 대신 수를 넣으세요." {
        return Some("Use numbers, not text, to find the minimum.");
    }
    if code == "E_RUNTIME_EXECUTION" && detail == "최댓값에는 글 대신 수를 넣으세요." {
        return Some("Use numbers, not text, to find the maximum.");
    }
    if matches!(code, "E_TYPE_MISMATCH" | "E_RUNTIME_EXECUTION")
        && detail.contains("도 단위의 삼각함수 값은 식으로 남을 수 있습니다")
    {
        return Some("The trigonometric value may remain an exact expression. For an approximation, convert the angle from degrees to radians and use `셈수로`.");
    }
    const TEMPERATURE: &str = "E_OFFSET_TEMPERATURE_ARITHMETIC";
    if code == TEMPERATURE || (code == "E_RUNTIME_EXECUTION"
        && message.split_once(':').is_some_and(|(cause, _)| cause == TEMPERATURE))
    {
        return Some("You cannot add Celsius or Fahrenheit temperatures. To find the average, use the mean of the temperatures.");
    }
    None
}

/// Keep the exact producer diagnostic alongside a separately labeled message.
/// An untranslated diagnostic carries no replacement text or inferred range.
pub fn japanese_presentation(diagnostic: &Value) -> Result<Value, &'static str> {
    let code = diagnostic.get("code").and_then(Value::as_str)
        .ok_or("E_DIAGNOSTIC_DISPLAY_INPUT: 진단 코드가 필요합니다")?;
    let original_message = diagnostic.get("message").and_then(Value::as_str)
        .ok_or("E_DIAGNOSTIC_DISPLAY_INPUT: 진단 문구가 필요합니다")?;
    let message = japanese_display_text(code, original_message);
    Ok(json!({"language":"ja","display_message":message,"diagnostic":diagnostic}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guidance_for_numeric_expression_unused_result_and_model_ticks() {
        for (code, message) in [
            ("E_RUNTIME_EXECUTION", "E_TYPE_MISMATCH: 셈수로 계산할 때는 함께 쓰는 수도 셈수로 바꾸세요."),
            ("E_PARSE", "파싱 실패: E_UNUSED_EXPRESSION: 이 식의 값을 쓰는 곳이 없습니다."),
            ("E_MODEL_TICK_POLICY", "E_MODEL_ONESHOT_TICKS_CANDIDATE: 모형은 한 번만 풉니다."),
        ] {
            assert!(english_message(code, message).is_some());
            assert!(japanese_display_text(code, message).is_some());
        }
        assert!(japanese_message("E_RUNTIME_EXECUTION", "E_TYPE_MISMATCH: 다른 오류").is_none());
    }

    #[test]
    fn japanese_scene_guidance_preserves_codes_ranges_and_units() {
        for (code, message, expected) in [
            ("E_RUNTIME_EXECUTION", "E_SCENE_UNIT: 축에 단위가 있으면 모든 자리에도 단위를 붙이세요 (2:6)",
                "軸に単位がある場合は、すべての位置にも単位を付けてください。"),
            ("E_RUNTIME_EXECUTION", "E_SCENE_UNIT: 자리에 단위가 있으면 가로범위와 세로범위에도 단위를 붙이세요 (2:6)",
                "位置に単位がある場合は、横と縦の範囲にも単位を付けてください。"),
            ("E_SCENE_UNIT", "축과 자리에는 모두 단위를 붙이세요. 예: 3@m",
                "軸と位置のすべてに単位を付けてください。例: 3@m"),
            ("E_RUNTIME_EXECUTION", "E_SCENE_UNIT: 반지름의 단위(m)와 중심의 단위(s)가 다릅니다. 같은 차원의 단위를 쓰세요 (1:5)",
                "半径の単位 m と中心の単位 s が合いません。同じ種類の単位を使ってください。"),
        ] {
            let original = json!({"code": code, "message": message, "source_span":{"start":7,"end":63}});
            let presented = japanese_presentation(&original).unwrap();
            assert_eq!(presented["diagnostic"], original);
            assert_eq!(presented["display_message"], expected);
        }
    }

    #[test]
    fn japanese_degree_diagnostics_preserve_the_source_message_and_unit_name() {
        for (code, message, expected) in [
            ("E_TAN_UNDEFINED", "90도와 270도의 탄젠트는 정의되지 않습니다",
                "90度と270度のタンジェントは定義されていません。"),
            ("E_RUNTIME_EXECUTION", "E_TAN_UNDEFINED: 90도와 270도의 탄젠트는 정의되지 않습니다",
                "90度と270度のタンジェントは定義されていません。"),
            ("E_TYPE_MISMATCH", "E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: 도와 라디안은 바로 더하거나 뺄 수 없습니다. 도끼리 계산하세요.",
                "度とラジアンはそのまま足したり引いたりできません。度どうしで計算してください。"),
            ("E_PARSE", "파싱 실패: E_UNIT_UNKNOWN: 단위 '度'를 알 수 없습니다.",
                "単位「度」が分かりません。単位の名前を確かめてください。"),
            ("E_UNIT_UNKNOWN", "단위 'mystery'를 알 수 없습니다.",
                "単位「mystery」が分かりません。単位の名前を確かめてください。"),
        ] {
            let original = json!({"code": code, "message": message, "source_span": {"start": 5, "end": 8}});
            let result = japanese_presentation(&original).unwrap();
            assert_eq!(result["diagnostic"], original);
            assert_eq!(result["display_message"], expected);
        }
    }

    #[test]
    fn japanese_empty_extrema_and_unit_mismatch_keep_the_original_diagnostic() {
        for (code, message, expected) in [
            ("E_EMPTY_COLLECTION", "빈 차림에는 최솟값이 없습니다. 수를 하나 이상 담아 주세요.",
                "空の列には最小値がありません。数を1つ以上入れてください。"),
            ("E_EMPTY_COLLECTION", "빈 차림에는 최댓값이 없습니다. 수를 하나 이상 담아 주세요.",
                "空の列には最大値がありません。数を1つ以上入れてください。"),
            ("E_PARSE", "파싱 실패: E_UNIT_MISMATCH: 단위 차원이 다릅니다: m vs s",
                "単位の種類が違うので計算できません: m と s"),
            ("E_UNIT_MISMATCH", "단위 차원이 다릅니다: kg*m/s^2 vs m/s",
                "単位の種類が違うので計算できません: kg*m/s^2 と m/s"),
        ] {
            let original = json!({"code": code, "message": message, "source_span": {"start": 3, "end": 12}});
            let presented = japanese_presentation(&original).unwrap();
            assert_eq!(presented["diagnostic"], original);
            assert_eq!(presented["display_message"], expected);
        }
    }

    #[test]
    fn offset_temperature_guidance_preserves_the_producer_diagnostic() {
        let message = "E_OFFSET_TEMPERATURE_ARITHMETIC: 섭씨나 화씨로 적은 온도끼리는 더할 수 없습니다.";
        for code in ["E_OFFSET_TEMPERATURE_ARITHMETIC", "E_RUNTIME_EXECUTION"] {
            let original = json!({"code":code,"message":message,"source_span":{"start":0,"end":13}});
            let presented = japanese_presentation(&original).unwrap();
            assert_eq!(presented["diagnostic"], original);
            assert_eq!(presented["display_message"], "摂氏や華氏の温度どうしは足せません。");
            assert!(english_message(code, message).unwrap().contains("average"));
        }
        assert!(english_message("E_RUNTIME_EXECUTION", "unrelated").is_none());
    }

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
    fn japanese_unused_line_keeps_the_actual_name_or_call_hint() {
        for code in ["E_PARSE", "E_CHECK_UNKNOWN_NAME"] {
            let msg = "파싱 실패: E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: 不明な名前 (2:1)";
            assert_eq!(japanese_display_text(code, msg).unwrap(), "定義されていない名前です: 不明な名前");
        }
        let msg = "파싱 실패: E_UNUSED_EXPRESSION: 手続きを呼ぶには「() 一日.」と書いてください。";
        assert_eq!(japanese_display_text("E_PARSE", msg).unwrap(), "手続きを呼ぶには「() 一日.」と書いてください。");
    }

    #[test]
    fn parse_diagnostic_guidance_uses_the_cause_in_either_envelope() {
        let cases = [
            ("NAME-LINT-01: 예약어 '누리'는 식별자로 사용할 수 없습니다", "予約語は識別子"),
            ("NAME-LINT-01: '자원' 표기는 예약어 '쓸감'의 별칭입니다. 식별자로 사용할 수 없습니다", "予約語の別名"),
            ("TERM-LINT-01: 치명 금지어 '상태'는 사용할 수 없습니다", "正規の用語"),
            ("E_ORDINARY_CALLABLE_ADMISSION_NOT_DISJOINT: 같은 종류의 값을 받을 수 있습니다 '남기기' 표기는 '기록'의 별칭입니다.", "範囲が重なっています"),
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
            ("E_RUNTIME_EXECUTION", "E_TYPE_MISMATCH: 어림한 수로 쓰려면 수 뒤에 셈수로를 붙이세요. 예: (0.5 셈수로)", "明示的な変換"),
            ("E_V25_DEFINITION_MIGRATION_REQUIRED", "V25 정의에는 `:=`가 필요", ":="),
            ("E_RUNTIME_EXECUTION", "E_SYMBOLIC_FORMULA_UNSUPPORTED: 정리하기 (E_SYMBOLIC_DEFINEDNESS_OBLIGATION_REQUIRED_INTERNAL nonzero(x - 1))", "定義されるための条件"),
            ("E_RUNTIME_EXECUTION", "E_LOGICAL_INPUT_PROFILE_REQUIRED: 사건 조회에는 논리 입력 프로필이 필요합니다", "論理入力"),
            ("E_NUMERIC_COMPARISON_TYPE_MISMATCH", "서로 다른 수 종류는 자동 변환하지 않습니다", "比較"),
            ("E_CHECK_XY_SELECTION", "하나의 수 결속에 서로 다른 씨가 요구됩니다", "位置の指定"),
            ("E_EXACT_RATIONAL_VALUE_LIMIT", "기약분자 또는 분모가 256비트를 넘었습니다", "分子または分母"),
            ("E_RUNTIME_EXECUTION", "차림의 합계·평균에는 정확한 수 또는 같은 차원의 단위값을 넣어 주세요", "合計・平均"),
            ("E_TYPE_MISMATCH", "E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: 상세", "実行前"),
            ("E_RUNTIME_EXECUTION", "수치가 필요합니다", "数値"),
            ("E_TYPE_MISMATCH", "아크탄젠트에는 셈수가 필요합니다. `(((0.5) 셈수로) 아크탄젠트)`처럼 쓰세요.", "近似数が必要"),
            ("E_RUNTIME_EXECUTION", "범위의 처음과 끝에는 정수가 필요합니다. 상세", "整数"),
            ("E_RUNTIME_EXECUTION", "정의되지 않은 변수: それぞれ", "定義されていない名前"),
            ("E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID", "간격", "1以上"),
            ("E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED", "단위", "ステップ"),
            ("E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED", "접미", "ごと"),
            ("E_RESULTPLACE_DEFINITE_ASSIGNMENT_REQUIRED", "결과자리", "正常終了経路"),
            ("E_RUNTIME_EXECUTION", "E_RUNTIME_UNSUPPORTED_STMT: 끝 훅", "終了時"),
            ("E_V25_END_HOOK_NOT_READY", "작품이 끝날 때 할 일은 `(마무리)할때`로 적습니다", "(마무리)할때"),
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
