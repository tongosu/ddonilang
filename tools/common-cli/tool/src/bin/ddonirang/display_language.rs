//! CLI presentation preference only. Never forwarded to source/profile,
//! execution, machine schemas, identities, replay, or storage admission.
use std::ffi::{OsStr, OsString};
use std::path::Path;

pub(super) const PREFERENCE_ENV: &str = "DDN_DISPLAY_LANGUAGE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Language { Ko, Ja, En }

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) language: Language,
    pub(super) args: Vec<String>,
}

fn parse_language(value: &str) -> Result<Language, String> {
    match value {
        "ko" => Ok(Language::Ko),
        "ja" => Ok(Language::Ja),
        "en" => Ok(Language::En),
        _ => Err("표시 말씨는 ko, ja 또는 en만 지원합니다. 원문 글판은 바뀌지 않습니다.".into()),
    }
}

/// Global options are accepted only before the command. After that boundary,
/// option-looking paths and all private request values belong to their owner.
pub(super) fn select(args: Vec<String>, preference: Option<OsString>) -> Result<Selection, String> {
    select_for_executable(args, preference, None)
}

/// The executable name supplies only the last presentation default. Exact
/// comparison avoids normalization, fuzzy aliases, or executable authority.
pub(super) fn select_for_executable(
    args: Vec<String>, preference: Option<OsString>, executable: Option<&Path>,
) -> Result<Selection, String> {
    let mut cursor = 0;
    let mut explicit = None;
    while let Some(argument) = args.get(cursor) {
        let (name, inline) = argument.split_once('=').map_or((argument.as_str(), None),
            |(name, value)| (name, Some(value)));
        if !matches!(name, "--표시말씨" | "--display-language") { break; }
        if explicit.is_some() { return Err("표시 말씨 옵션은 언어별 철자를 합쳐 한 번만 지정하세요.".into()); }
        cursor += 1;
        let value = if let Some(value) = inline { value } else {
            let value = args.get(cursor).filter(|value| !value.starts_with("--"))
                .ok_or("표시 말씨 옵션 뒤에 ko, ja 또는 en를 지정하세요.")?;
            cursor += 1;
            value
        };
        explicit = Some(parse_language(value)?);
    }
    let language = match explicit {
        Some(language) => language,
        None => match preference {
            Some(value) => parse_language(&value.into_string()
                .map_err(|_| "표시 말씨 환경 설정은 ko, ja 또는 en 문자열이어야 합니다.")?)?,
            None => if executable.and_then(Path::file_name) == Some(OsStr::new("トニラン.exe")) {
                Language::Ja
            } else { Language::Ko },
        },
    };
    Ok(Selection { language, args: args[cursor..].to_vec() })
}


#[derive(serde::Deserialize)]
struct KoreanWords { id:String, codes:Vec<String>, contains:Vec<String>, category:String, what:String, why:String, how:String }
fn capture(pattern:&str,text:&str)->Option<String>{regex::Regex::new(pattern).ok()?.captures(text)?.get(1).map(|m|m.as_str().to_owned())}
fn named(value:Option<&str>)->Option<String>{let value=value?;if let Some(v)=value.strip_prefix("Named(\"").and_then(|s|s.strip_suffix("\")")){return Some(v.into());}if value.contains('(')||value.contains('{'){None}else{Some(value.into())}}
fn beginner_hint(message: &str) -> Option<&str> {
    let detail = message.strip_prefix("파싱 실패: ").unwrap_or(message);
    let (first, rest) = detail.split_once('\n')?;
    if !matches!(first, "문장 종결" | ")") { return None; }
    let hint = rest.lines().next()?;
    if !hint.starts_with("이름에는 빈칸을 넣지 않습니다.") && !hint.starts_with("곱하려면 x 대신 *를 쓰세요.")
        && !hint.starts_with("名前に空白は入れられません。") && !hint.starts_with("掛け算には x ではなく * を使います。")
    {
        return None;
    }
    Some(hint)
}

fn korean_words_details(code:&str,message:&str,expected:Option<&str>,actual:Option<&str>,pin:Option<&str>,fragment:Option<&str>)->Option<String>{
 if code == "E_PARSE" {
     if let Some(hint) = beginner_hint(message) {
         return Some(hint.rsplit_once(" (").map_or(hint, |(text, _)| text).to_owned());
     }
 }
 if code == "E_PARSE" && message.contains(ddonirang_lang::parser::MISSING_STMT_PERIOD_MESSAGE) {
     return Some(message.to_owned());
 }
 if (matches!(code, "E_PARSE" | "E_SELECTION_BOUNDS" | "E_RUNTIME_EXECUTION")
        && message.contains("CHARIM_INDEX_OUT_OF_RANGE") && message.contains("번 칸은 없습니다."))
    || (code == "E_V25_DEFINITION_MIGRATION_REQUIRED" && message.contains("부등호를 먼저 적으세요.")) {
     return Some(message.to_owned());
 }
 let rows:Vec<KoreanWords>=serde_json::from_str(include_str!("diagnostic_words_ko.json")).ok()?;
 let row=rows.iter().find(|r|r.codes.iter().any(|c|c==code)&&r.contains.iter().all(|s| {
     message.contains(s) || (r.id == "21" && s == "을 찾을 수 없습니다" && message.contains("'를 찾을 수 없습니다"))
 }))?;
 let mut what=row.what.clone();let mut facts:Vec<(&str,String)>=Vec::new();let m=message.lines().next().unwrap_or("");
 let mut expected=named(expected);let mut actual=named(actual);let mut pin=pin.map(str::to_owned);
 if row.id=="17"{expected=expected.or_else(||capture(r#"기대=Named\("([^"]+)"\)"#,m)).or_else(||capture(r"기대=([^ ]+) 실제=",m));actual=actual.or_else(||capture(r#"실제=Named\("([^"]+)"\)"#,m)).or_else(||capture(r"실제=([^ ]+)(?: |$)",m));pin=pin.or_else(||capture(r"핀=([^\s]+)",m));}
 if row.id=="30"{
  if let Some(pair)=regex::Regex::new(r"\(기대: ([^,]+), 실제: ([^)]+)\)").ok()?.captures(m){expected=expected.or_else(||Some(pair[1].into()));actual=actual.or_else(||Some(pair[2].into()));}
  if let Some(name)=capture(r"'([^']+)'의 재결속",m){facts.push(("이름",name));}
 }
 if row.id=="34"{expected=Some("수".into());actual=capture(r"차림 위치는 수여야 합니다: ([^\s]+)",m);pin=Some("자리 번호".into());}
 if matches!(row.id.as_str(),"17"|"30"|"34"){if let (Some(a),Some(b))=(&expected,&actual){what=format!("기대한 씨는 ‘{a}’이고 들어온 씨는 ‘{b}’입니다.");}}
 if row.id=="37"{pin=pin.or_else(||capture(r"알 수 없는 풀기 고정 핀: ([^\s]+)",m));}
 if let Some(p)=&pin{facts.push(("받는자리",p.clone()));}
 if row.id=="09"{if let Some(v)=capture(r"피연산자 형식이 맞지 않습니다: (.+?)(?: \(|$)",m){facts.push(("들어온 씨",v));}}
 if row.id=="07"{if let Some(name)=capture(r"정의되지 않은 이름입니다: ([^\s]+)",m){what=format!("‘{name}’라는 이름을 찾지 못했습니다.");}}
 if matches!(row.id.as_str(),"15"|"21"|"22"){
  let p=pin.clone().or_else(||capture(if row.id=="15"{r"필수 인자 '([^']+)'"}else{r"핀 '([^']+)'"},m));
  if let Some(p) = p {
      if pin.is_none() { facts.push(("받는자리", p.clone())); }
      if row.id == "21" {
          what = format!("받는자리 ‘{p}’{} 찾지 못했습니다.", ddonirang_lang::name_particle(&p, "를"));
      }
      if row.id == "22" { what = format!("받는자리 ‘{p}’에 값이 두 번 있습니다."); }
  }
 }
 if row.id=="16"{if let Some(v)=capture(r"조사 '([^']+)'",m){facts.push(("확인할 조사",v));}}
 if row.id=="25"{if let Some(v)=capture(r"`([^`]+)` 갈래가 선언되지",m){what=format!("선언에 없는 갈래입니다: ‘{v}’.");}}
 if row.id=="31"{if let Some(v)=capture(r"단위 '([^']+)'",m){facts.push(("확인할 단위",v));}}
 if row.id=="05"{if let Some(v)=fragment.filter(|s|!s.contains('\n')){what=format!("또니랑에서 쓰지 않는 기호입니다: ‘{v}’.");}}
 if row.id=="14"{if let Some(v)=capture(r"resource=runtime_builtin:([^,;\s]+)",m){facts.push(("확인할 호출",v));}}
 if row.id=="19"{if let Some(v)=capture(r"선언씨 ([^,\s)]+)",m){facts.push(("확인할 씨",v));}}
 if row.id=="33"{if let Some(v)=capture(r"위치 ([^\s]+)가 범위 밖",m){what=format!("차림 범위를 벗어난 자리 번호입니다: ‘{v}’.");}}
 // The engine names the exact replacement for these; do not hide it behind the general words.
 let (mut why,mut how)=(row.why.clone(),row.how.clone());
 if let Some(hint)=capture(r"(?:알 수 없는 문자|문장 종결): (.*`[^`]+`(?:로 바꿔 주세요|를 쓰세요))",m){
  if row.id=="03"{what="이 말은 값을 보이는 문장으로 읽히지 않습니다.".into();why.clear();}
  how=hint;
 }
 if row.id=="07"{if let Some(hint)=capture(r"정의되지 않은 이름입니다: [^\s]+ \((.+)\)$",m){why.clear();how=hint;}}
 let mut lines=vec![if row.category.is_empty(){what}else{format!("{} · {what}",row.category)}];
 if !why.is_empty(){lines.push(format!("이유 · {why}"));}
 for (label,value) in facts{lines.push(format!("{label} · {value}"));}
 if !how.is_empty(){lines.push(format!("고침 제안 · {how}"));}
 if let Some(fragment)=fragment.filter(|s|!s.is_empty()){lines.push(format!("이 자리\n{fragment}\n^"));}
 Some(lines.join("\n"))
}
pub(super) fn korean_words(code:&str,message:&str)->Option<String>{korean_words_details(code,message,None,None,None,None)}
fn korean_value(value:&serde_json::Value)->Option<String>{
 let code=value.get("code")?.as_str()?;let message=value.get("message")?.as_str()?;
 let words=korean_words_details(code,message,value.get("expected").and_then(|v|v.as_str()),value.get("actual").and_then(|v|v.as_str()),value.get("offending_field").and_then(|v|v.as_str()),None)?;
 let path=value.get("source_path").and_then(|v|v.as_str()).map(file_name).unwrap_or("출처 미공급");
 let position=match value.get("source_span").and_then(|s|Some((s.get("start")?.as_u64()?,s.get("end")?.as_u64()?))){Some((a,b))=>format!("UTF-8 바이트 {a}..{b}"),None=>"위치 정보 없음".into()};
 Some(format!("{words}\n어디 · {path} · {position}\n진단 번호 · {code}"))
}
pub(super) fn korean_diagnostic(d:&ddonirang_tool::preprocess::ExecutionDiagnostic)->Option<String>{korean_value(&d.to_json_value())}

fn english_reason(code: &str) -> Option<&'static str> {
    Some(match code {
        "E_CLI_COMMAND_UNKNOWN" => "Unknown command. Use --help to list commands.",
        "E_CLI_OPTION_UNKNOWN" => "Unknown option. Check the command's options.",
        "E_CLI_OPTION_DUPLICATE" => "Specify the option only once.",
        "E_CLI_OPTION_VALUE_INVALID" => "Check the value supplied to this option.",
        "E_CLI_OPTION_VALUE_REQUIRED" => "Supply a value after this option.",
        "E_CLI_POSITIONAL_UNEXPECTED" => "Remove the extra argument.",
        "E_CLI_SOURCE_REQUIRED" => "Supply a source file.",
        "E_PARSE" => "Check the syntax at the reported location.",
        "E_CHECK_UNKNOWN_NAME" => "Check the name and its declaration.",
        "E_CHECK_TYPE_MISMATCH" => "The value has a different type from the one required.",
        "E_CALL_PIN_DUPLICATE" => "Supply each named argument only once.",
        "E_CALL_PIN_MIXED" => "Use either named or positional arguments throughout this call.",
        "E_CALL_PIN_UNKNOWN" => "Check the argument name against the declaration.",
        "E_CALL_REQUIRED_PIN_MISSING" => "Supply the missing required argument.",
        "E_FIELD_MISSING" => "Check that the value has the requested field.",
        "E_EMPTY_COLLECTION" => "The collection is empty.",
        "E_SELECTION_BOUNDS" => "The selected position is outside the available range.",
        "E_J1_HEADER_PROFILE_MISMATCH" => "Match the Japanese source header to the source profile.",
        "E_MULTILANG_FULLWIDTH_SYNTAX" => "Use half-width syntax marks at the indicated position.",
        "E_BINARY64_DOMAIN" => "The input is outside the numeric operation's domain.",
        _ => return None,
    })
}

fn japanese_reason(code: &str, message: &str) -> Option<String> {
    if matches!(code, "E_RUNTIME_EXECUTION" | "E_SELECTION_BOUNDS" | "E_PARSE")
        && message.contains("CHARIM_INDEX_OUT_OF_RANGE") {
        if message.contains("빈 차림에는 선택할 칸이 없습니다") {
            return Some("列が空なので、選べる要素はありません。".into());
        }
        if message.contains("차림에 값이 하나 있습니다") {
            return Some("列の要素は1個だけです。[0]を使ってください。".into());
        }
        if let Some(parts) = regex::Regex::new(
            r"(-?[0-9]+)번 칸은 없습니다[.] 차림에 값이 ([0-9]+)개 있습니다[.] 첫 칸은 \[0\], 마지막 칸은 \[([0-9]+)\]"
        ).ok()?.captures(message) {
            return Some(format!("{}番の要素はありません。列の要素は{}個です。先頭は[0]、末尾は[{}]です。",
                &parts[1], &parts[2], &parts[3]));
        }
    }
    ddonirang_tool::diagnostic_display::japanese_display_text(code, message)
}

#[derive(Clone, Copy)]
pub(super) enum ErrorPhase { Command, Operation, Output }

/// A redirected stderr can contain an existing JSON error. Keep those bytes
/// intact, without guessing the protocol by parsing the error message text.
pub(super) fn error_text(language: Language, terminal: bool, phase: ErrorPhase, original: &str) -> String {
    if !terminal { return original.into(); }
    if language == Language::En {
        let code = serde_json::from_str::<serde_json::Value>(original).ok()
            .and_then(|data| data.get("code")?.as_str().map(str::to_owned));
        let reason = code.as_deref().and_then(english_reason).unwrap_or(match phase {
            ErrorPhase::Command => "Check the command and its arguments with --help.",
            ErrorPhase::Operation => "The operation failed. See the original diagnostic below.",
            ErrorPhase::Output => "The output could not be written.",
        });
        return format!("{reason}\n{original}");
    }
    if language == Language::Ko {
        if let Some(words) = matches!(phase, ErrorPhase::Command).then(|| korean_command_error(original)).flatten() {
            return words;
        }
        return serde_json::from_str::<serde_json::Value>(original).ok().and_then(|value| {
            korean_value(&value).or_else(|| {
                let message = value.get("message")?.as_str()?;
                value.get("code")?.as_str()?;
                (!message.trim().is_empty()).then(|| format!("{message}\n{original}"))
            })
        }).unwrap_or_else(||original.into());
    }
    if let Some(words) = matches!(phase, ErrorPhase::Command).then(|| japanese_command_error(original)).flatten() {
        return words;
    }
    if let Some(words) = matches!(phase, ErrorPhase::Operation).then(|| japanese_file_words(original)).flatten() {
        return format!("{words}\n{original}");
    }
    let guidance = match phase {
        ErrorPhase::Command => "コマンドと指定したオプションを確認してください。元の診断は次のとおりです。",
        ErrorPhase::Operation => "指定した操作を完了できませんでした。元の診断のコード・理由・位置を確認してください。",
        ErrorPhase::Output => "出力を完了できませんでした。元の診断は次のとおりです。",
    };
    format!("{guidance}\n{original}")
}

const EXTRA: &[(&str, &str)] = &[("--마디수", "--madi"), ("--실시간-입력", "--sam-live"),
    ("--실시간-입력-호스트", "--sam-live-host"), ("--실시간-입력-포트", "--sam-live-port"),
    ("--초당-마디", "--madi-hz"), ("--입력-테이프", "--sam"), ("--입력-테이프-기록", "--record-sam")];
const COMMANDS: &[(&str, &str)] = &[("실행", "run"), ("검사", "check"), ("짓기", "build")];

/// 명령을 잘못 적었을 때 터미널에 보이는 말. 도움말 전체가 뒤따라 까닭이 밀려 올라가므로
/// 도움말은 여는 법만 적는다. 파일로 받는 글은 `error_text`가 앞에서 그대로 돌려준다.
fn korean_command_error(original: &str) -> Option<String> {
    let head = original.strip_suffix(super::usage())?.trim_end();
    let (code, rest) = head.split_once(' ').unwrap_or((head, ""));
    let flag = |text: &str| {
        let typed = text.split([' ', '=', '(', ':']).next().unwrap_or(text);
        super::korean_surface::OPTIONS.iter().chain(EXTRA).find(|(_, english)| *english == typed)
            .map_or(typed, |(korean, _)| *korean).to_owned()
    };
    let command = |text: &str| {
        let typed = text.strip_prefix("command=").unwrap_or(text).split(' ').next().unwrap_or("");
        super::korean_surface::COMMANDS.iter().chain(COMMANDS).find(|(_, english)| *english == typed)
            .map_or(typed, |(korean, _)| *korean).to_owned()
    };
    let words = match code.trim_end_matches(':') {
        "E_CLI_OPTION_VALUE_REQUIRED" => format!("`{}` 뒤에 적을 것이 빠졌습니다.", flag(rest)),
        "E_CLI_OPTION_DUPLICATE" => format!("같은 선택을 두 번 적었습니다: `{}`", flag(rest)),
        "E_CLI_OPTION_UNKNOWN" => format!("이 명령에는 없는 선택입니다: `{}`", flag(rest)),
        "E_CLI_OPTION_VALUE_INVALID" => {
            let (value, reason) = rest.split_once(": ").unwrap_or((rest, ""));
            let value = value.split_once('=').map_or("", |(_, value)| value);
            let mut line = format!("`{}` 뒤에 쓸 수 없는 값입니다: `{value}`", flag(rest));
            if !reason.is_empty() { line.push_str(&format!("\n{reason}")); }
            line
        }
        "E_CLI_SOURCE_REQUIRED" => format!("파일 이름이 빠졌습니다. 예: `ddonilang {} 글.ddn`", command(rest)),
        "E_SOURCE_PROFILE_REQUIRED" => "파일의 글판을 고르지 못했습니다. `.ddn`이나 `.또니` 파일이 아니면 `--글판 v1-core-v25`를 적으세요.".into(),
        "E_CLI_POSITIONAL_UNEXPECTED" => {
            let value = rest.split_once("value=").map_or(rest, |(_, value)| value);
            format!("이 명령에 더 적을 수 없는 말입니다: `{value}`")
        }
        "E_CLI_COMMAND_UNKNOWN" if rest.ends_with(".ddn") || rest.ends_with(".또니") =>
            format!("명령이 빠졌습니다. 파일을 돌리려면 `ddonilang 실행 {rest}`처럼 적으세요."),
        "E_CLI_COMMAND_UNKNOWN" => format!("없는 명령입니다: `{rest}`"),
        _ => return Some(format!("{head}\n쓰는 법 · `ddonilang 도움`")),
    };
    Some(format!("{words}\n쓰는 법 · `ddonilang 도움`\n진단 번호 · {}", code.trim_end_matches(':')))
}

/// 일본어 화면에서 명령을 잘못 적었을 때의 말. 선택과 명령은 일본어 도움말처럼 영어 철자로 적고,
/// 원래 진단은 도움말을 뺀 첫머리만 뒤에 붙인다.
fn japanese_command_error(original: &str) -> Option<String> {
    let head = original.strip_suffix(super::usage())?.trim_end();
    let (code, rest) = head.split_once(' ').unwrap_or((head, ""));
    let code = code.trim_end_matches(':');
    let flag = |text: &str| {
        let typed = text.split([' ', '=', '(', ':']).next().unwrap_or(text);
        super::korean_surface::OPTIONS.iter().chain(EXTRA).find(|(korean, _)| *korean == typed)
            .map_or(typed, |(_, english)| *english).to_owned()
    };
    let words = match code {
        "E_CLI_OPTION_VALUE_REQUIRED" => format!("`{}` のあとに書くものが抜けています。", flag(rest)),
        "E_CLI_OPTION_DUPLICATE" => format!("同じオプションが二度あります: `{}`", flag(rest)),
        "E_CLI_OPTION_UNKNOWN" => format!("このコマンドにないオプションです: `{}`", flag(rest)),
        "E_CLI_OPTION_VALUE_INVALID" => {
            let value = rest.split_once(": ").map_or(rest, |(value, _)| value);
            let value = value.split_once('=').map_or("", |(_, value)| value);
            format!("`{}` には使えない値です: `{value}`", flag(rest))
        }
        "E_CLI_SOURCE_REQUIRED" => {
            let typed = rest.strip_prefix("command=").unwrap_or(rest).split(' ').next().unwrap_or("");
            let command = super::korean_surface::COMMANDS.iter().chain(COMMANDS)
                .find(|(korean, _)| *korean == typed).map_or(typed, |(_, english)| *english);
            format!("ファイル名が抜けています。例: `ddonilang {command} source.ddn`")
        }
        "E_SOURCE_PROFILE_REQUIRED" => "ファイルのプロファイルを選べませんでした。`.ddn` か `.또니` のファイルでなければ、`--source-profile v1-core-v25` を付けてください。".into(),
        "E_CLI_POSITIONAL_UNEXPECTED" => {
            let value = rest.split_once("value=").map_or(rest, |(_, value)| value);
            format!("このコマンドには書けない言葉です: `{value}`")
        }
        "E_CLI_COMMAND_UNKNOWN" if rest.ends_with(".ddn") || rest.ends_with(".또니") =>
            format!("コマンドが抜けています。ファイルを動かすには `ddonilang run {rest}` と書いてください。"),
        "E_CLI_COMMAND_UNKNOWN" => format!("そのようなコマンドはありません: `{rest}`"),
        _ => "コマンドと指定したオプションを確認してください。".into(),
    };
    Some(format!("{words}\n使い方 · `ddonilang help`\n元の診断 · {head}"))
}

/// 작품머리나 작품의 파일을 찾지 못했을 때 일본어 화면의 말. 모르는 말이면 없음.
pub(super) fn japanese_file_words(message: &str) -> Option<String> {
    let name = |pattern: &str| capture(pattern, message);
    if let Some(name) = name(r"작품머리 파일을 찾지 못했습니다: `([^`]+)`") {
        return Some(format!("作品の見出しのファイルが見つかりません: `{name}`。ファイル名と、今いるフォルダーを確かめてください。"));
    }
    if let Some(name) = name(r"파일을 찾지 못했습니다: `([^`]+)`[.] 작품머리에 적은 이름") {
        return Some(format!("ファイルが見つかりません: `{name}`。作品の見出しに書いた名前と、フォルダーの中のファイル名が同じか確かめてください。"));
    }
    if let Some(name) = name(r"`드러냄`에 적은 `([^`]+)`을\(를\) 이 모듬에서 찾지") {
        return Some(format!("`드러냄` に書いた `{name}` が、このモジュールに見つかりません。つづりと、このモジュールのファイルでその名前を作ったかを確かめてください。"));
    }
    if let Some(name) = name(r"`쓰임`에 적은 모듬 `([^`]+)`을\(를\) 찾지") {
        return Some(format!("`쓰임` に書いたモジュール `{name}` が見つかりません。作品の見出しの `모듬` にあるか、名前が同じかを確かめてください。"));
    }
    name(r"`([^`]+)`: 폴더입니다[.] 폴더 안의 작품머리")
        .map(|name| format!("`{name}` はフォルダーです。中にある作品の見出しのファイルまで書いてください。"))
}

/// `쓰임`이 든 글을 `실행`으로 돌렸을 때의 말. `실행`은 파일 하나만 읽는다.
pub(super) fn import_needs_project_words(language: Language, source: &str, path: &str) -> Option<String> {
    let mut rest = source;
    loop {
        rest = rest.trim_start();
        if !(rest.starts_with("//") || rest.starts_with('#')) { break; }
        rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
    }
    regex::Regex::new(r"^\([^()]*\)\s*(?:쓰임|使用)\s*\.").ok()?.find(rest)?;
    let line = source[..source.len() - rest.len()].matches('\n').count() + 1;
    let name = file_name(path);
    if language == Language::En {
        return Some(format!("What · This file imports another module.\nWhere · {name}:{line}\nHow to fix · Run the project root with ddonilang project-run."));
    }
    if language == Language::Ja {
        return Some(format!("`使用`（쓰임）は作品として動かすときだけ使えます。`run` はファイルを一つだけ読むので、ほかのファイルの名前は見つかりません。\n\
直し方 · このファイルを書いた作品の見出しを動かしてください。例: `ddonilang project-run 作品の見出し.ddn`\n\
場所 · {name} · {line}行"));
    }
    Some(format!("`쓰임`은 작품으로 돌릴 때만 씁니다. `실행`은 파일 하나만 읽어서 다른 파일의 이름을 찾지 못합니다.\n\
고침 제안 · 이 파일을 모듬에 적은 작품머리로 돌리세요. 예: `ddonilang 작품실행 작품머리.ddn`\n\
어디 · {name} · {line}줄"))
}

/// Only structured producer fields select a resource. No parsing of the
/// original message/JSON and no executable or saved-state authority.
pub(super) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Only project diagnostic locations at the output boundary. The captured
/// source identity, lookup path and byte ranges remain available to the producer.
pub(super) fn summary_text(text: &str) -> String {
    fn shorten(value: &mut serde_json::Value, field: &str) -> bool {
        let Some(path) = value.get(field).and_then(|item| item.as_str()) else { return false };
        // Project-relative paths are identifiers. Only shorten disk locations.
        if !Path::new(path).is_absolute() && !path.starts_with('/') && !path.starts_with('\\')
            && !path.as_bytes().get(1).is_some_and(|byte| *byte == b':') {
            return false;
        }
        let name = file_name(path);
        if name == path { return false; }
        let name = name.to_owned();
        if let Some(message) = value.get("message").and_then(|item| item.as_str()) {
            value["message"] = message.replace(path, &name).into();
        }
        value[field] = name.into();
        true
    }
    let (prefix, body) = match text.split_once("\n{") {
        Some((prefix, _)) if !text.trim_start().starts_with('{') => (prefix, &text[prefix.len()+1..]),
        _ => ("", text),
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(body) else { return text.into() };
    let mut changed = false;
    if value.get("schema").and_then(|v| v.as_str()) == Some("ddn.source_analysis_snapshot.candidate.v1") {
        if let Some(diagnostics) = value.get_mut("diagnostics").and_then(|v| v.as_array_mut()) {
            for diagnostic in diagnostics {
                changed |= shorten(diagnostic, "path");
            }
        }
    } else if value.get("code").is_some() && value.get("message").is_some() {
        let mut item = &mut value;
        loop {
            for field in ["source_path", "path", "source_ref"] {
                changed |= shorten(item, field);
            }
            let Some(cause) = item.get_mut("cause").filter(|cause| cause.is_object()) else { break };
            item = cause;
        }
    }
    if !changed { return text.into(); }
    let mut result = if body.trim_end().contains('\n') { serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()) } else { value.to_string() };
    if text.ends_with('\n') { result.push('\n'); }
    if prefix.is_empty() { result } else { format!("{prefix}\n{result}") }
}


/// Read-only terminal presentation. The producer's diagnostic and redirected
/// output are never rewritten. Use the first line only, not quoted source.
fn guidance_code<'a>(outer: &'a str, message: &'a str) -> &'a str {
    if !matches!(outer, "E_PARSE" | "E_RUNTIME_EXECUTION" | "E_TYPE_MISMATCH" |
        "E_CHECK_UNKNOWN_NAME" | "E_RUNTIME_TYPE_MISMATCH" | "E_RUNTIME" |
        "E_RUNTIME_PARSE" | "E_CHECK" | "E_RUNTIME_VALIDATION") {
        return outer;
    }
    let first = message.lines().next().unwrap_or_default();
    let Ok(pattern) = regex::Regex::new(r"\bE_[A-Z0-9_]+\b") else { return outer; };
    let code = pattern.find_iter(first).map(|m| m.as_str()).find(|s| *s != outer).unwrap_or(outer);
    code
}

fn guidance_location(language: Language, diagnostic: &serde_json::Value, message: &str) -> String {
    let name = diagnostic.get("path").or_else(|| diagnostic.get("source_path"))
        .and_then(|s| s.as_str()).map(file_name).filter(|s| !s.is_empty());
    let fallback = match language {
        Language::Ko => "실행한 글", Language::Ja => "実行したソース", Language::En => "Input source",
    };
    let name = name.unwrap_or(fallback);
    let first = beginner_hint(message).unwrap_or_else(|| message.lines().next().unwrap_or_default());
    if let Ok(pattern) = regex::Regex::new(r"\(([1-9][0-9]*):([1-9][0-9]*)\)") {
        if let Some(found) = pattern.captures(first) {
            return format!("{name} · {}:{}", &found[1], &found[2]);
        }
    }
    let span = diagnostic.get("span").or_else(|| diagnostic.get("source_span"));
    if let Some((a, b)) = span.and_then(|s| Some((s.get("start")?.as_u64()?, s.get("end")?.as_u64()?))) {
        if a <= b {
            return format!("{name} · UTF-8 {a}..{b}");
        }
    }
    name.to_owned()
}

fn failed_answer_promise(message: &str) -> Option<(&str, &str)> {
    let detail = message.strip_prefix("E_ROOT_PROGRAM_ABORTED: 물림: 마치면 조건이 맞지 않습니다 답은 ")?;
    let (answer, promise) = detail.split_once("입니다. 약속은 ")?;
    (!answer.is_empty() && promise.starts_with("마치면")).then_some((answer, promise))
}

pub(super) fn terminal_guidance(language: Language, terminal: bool, value: &serde_json::Value) -> Option<String> {
    if !terminal { return None; }
    let diagnostic = value.get("diagnostics").and_then(|v| v.as_array())
        .and_then(|rows| rows.iter().find(|row| row["severity"] == "error")).unwrap_or(value);
    let message = diagnostic.get("message")?.as_str()?;
    let code = guidance_code(diagnostic.get("code")?.as_str()?, message);
    let (index, what, where_, how) = match language {
        Language::Ko => (0, "무엇이", "어디서", "이렇게 고치기"),
        Language::Ja => (1, "何が", "場所", "直し方"),
        Language::En => (2, "What", "Where", "How to fix"),
    };
    let rows: std::collections::BTreeMap<String, [[String; 2]; 3]> =
        serde_json::from_str(include_str!("human_guidance.json")).ok()?;
    // A broad producer code can still have an actionable, specific cause.
    let specific = match code {
        "E_V25_DEFINITION_MIGRATION_REQUIRED" if message.contains("같은지 볼 때는 `==`") => Some([
            ["조건에서 같은지 비교하려고 =를 썼어요.", "같은지 비교할 때는 ==를 쓰세요. 예: (점수 == 3)이면"],
            ["条件の比較に = を使っています。", "等しいかを比べるには == を使ってください。"],
            ["The condition uses = for equality.", "Use == to compare two values."],
        ]),
        "E_CONTROL_MIXED_SEPARATOR" => Some([
            ["한 블록에서 :와 =를 섞어 썼어요.", "같은 블록의 항목에는 =를 일관되게 쓰세요."],
            ["同じブロックで : と = が混在しています。", "同じブロック内の項目には = を統一して使ってください。"],
            ["The same block mixes : and =.", "Use = consistently for the fields in this block."],
        ]),
        "E_CONTROL_DUPLICATE_FIELD" => Some([
            ["같은 항목을 두 번 적었어요.", "같은 블록에서 항목마다 한 번만 적으세요."],
            ["同じ項目が二度書かれています。", "同じブロックでは各項目を一度だけ書いてください。"],
            ["The same field appears twice.", "Write each field only once in the block."],
        ]),
        "E_RUNTIME_EXECUTION" if message.contains("0으로 나눌 수 없습니다") => Some([
            ["0으로 나누려고 했어요.", "나누는 값이 0인지 먼저 확인하고 0일 때는 따로 처리하세요."],
            ["ゼロで割ろうとしました。", "除数がゼロのときは別の処理を用意してください。"],
            ["The divisor is zero.", "Check the divisor and handle zero before dividing."],
        ]),
        "E_RUNTIME_EXECUTION" if message.contains("실행할 문장이 없습니다") => Some([
            ["실행할 문장이 없어요.", "정의한 낱말을 부르거나 결과를 보여주세요."],
            ["実行する文がありません。", "定義を呼び出すか、結果を表示してください。"],
            ["There is no statement to run.", "Call the definition or display a result."],
        ]),
        "E_PARSE" if message.contains("마침표(.)가 빠진") => Some([
            ["문장 끝의 마침표가 빠졌어요.", "이 줄의 문장 끝에 .을 넣으세요."],
            ["文末のピリオドがありません。", "この行の文末に . を入れてください。"],
            ["A final period is missing.", "Add a period at the end of this statement."],
        ]),
        "E_TYPE_MISMATCH" if message.contains("나눗셈의 답은") => Some([
            ["나눗셈의 답은 나눔수예요.", "나눔수로 받거나 정수로 정확하게 바뀔 때만 바른수로를 쓰세요."],
            ["除算の結果は分数です。", "分数で受けるか、整数に正確に変換できるときだけ変換してください。"],
            ["Division returns a rational number.", "Use a rational result or convert to an integer only when exact."],
        ]),
        _ => None,
    };
    let reason = message.lines().next().unwrap_or_default().trim();
    let detail = reason.strip_prefix("파싱 실패: ").unwrap_or(reason);
    let advice = detail.strip_prefix("E_UNUSED_EXPRESSION: ").unwrap_or(detail);
    let movement = code == "E_UNUSED_EXPRESSION" && (advice.starts_with("움직씨")
        || advice.starts_with("手続きを呼ぶには") || advice.starts_with("手続き「"));
    let location = guidance_location(language, diagnostic, message);
    if code == "E_PARSE" && language == Language::Ko {
        if let Some(hint) = beginner_hint(message) {
            let repair = hint.rsplit_once(" (").map_or(hint, |(text, _)| text);
            return Some(format!("{what} · 문장이 여기서 끝나지 않습니다. [{code}]\n{where_} · {location}\n{how} · {repair}"));
        }
    }
    if movement {
        let problem = ["움직씨 이름만 적었습니다.", "手続きの名前だけが書かれています。", "Only the procedure name was written."][index];
        let repair = match language {
            Language::Ko if advice.starts_with("움직씨") => advice.to_owned(),
            Language::Ja => japanese_reason(code, message).unwrap_or_else(|| {
                let call = advice.split('`').find(|part| part.starts_with("() ") || part.starts_with("(값) "));
                match call {
                    Some(call) => format!("手続きを呼ぶには「{}」と書いてください。", call.replace("(값)", "(値)")),
                    None => "名前の前に引数を書いて呼び出してください。引数がなければ () を使います。".into(),
                }
            }),
            _ => ["이름 앞에 받는 값을 적고, 값이 없으면 ()를 붙여 부르세요.", "",
                "Call the procedure with its arguments. Use () before its name if it takes none."][index].into(),
        };
        return Some(format!("{what} · {problem} [{code}]\n{where_} · {location}\n{how} · {repair}"));
    }
    let [problem, repair] = if let Some(pair) = specific {
        pair[index]
    } else {
        let fallback = &rows.get(code)?[index];
        [fallback[0].as_str(), fallback[1].as_str()]
    };
    if code == "E_ROOT_PROGRAM_ABORTED" {
        if let Some((answer, promise)) = failed_answer_promise(message) {
            let detail = match language {
                Language::Ko => format!("답은 {answer}입니다. 약속은 {promise}"),
                Language::Ja => format!("結果は {answer} です。約束は {promise}"),
                Language::En => format!("Result: {answer}. Promise: {promise}"),
            };
            return Some(format!("{what} · {problem} {detail} [{code}]\n{where_} · {location}\n{how} · {repair}"));
        }
    }

    let translated = if language == Language::Ja && specific.is_none() {
        japanese_reason(code, message)
            .or_else(|| japanese_reason(diagnostic["code"].as_str()?, message))
            .filter(|text| !text.trim().is_empty())
    } else if language == Language::En && specific.is_none() {
        ddonirang_tool::diagnostic_display::english_message(code, message)
            .or_else(|| ddonirang_tool::diagnostic_display::english_message(diagnostic["code"].as_str()?, message))
            .map(str::to_owned)
    } else { None };
    if language == Language::Ko {
        let advice = if code == "E_V25_IF_SURFACE" {
            Some(("조건의 소괄호를 확인하세요.", "조건을 (값 > 2)이면처럼 소괄호로 묶으세요."))
        } else if reason.contains("연산자 +의 피연산자") && reason.contains("글 + 수") {
            Some(("글과 수를 바로 더할 수 없습니다.", "수를 글로 바꾼 뒤 글끼리 이으세요."))
        } else if reason.contains("문자열이 닫히지 않았습니다") {
            Some(("글의 끝에 따옴표가 없습니다.", "글의 끝에 닫는 따옴표를 붙이세요."))
        } else if reason.contains("같은 이름을 중복 결속") {
            Some(("같은 자리에서 이름을 두 번 정했습니다.", "값을 바꾸려면 둘째 줄에 <-를 쓰세요. 다른 값이면 새 이름을 쓰세요."))
        } else if reason.contains("NAME-LINT-01") && reason.contains("조사") {
            Some(("조사는 혼자서 이름이 될 수 없습니다.", "조사가 아닌 다른 이름을 쓰세요."))
        } else if reason.contains("셈수를 담으려면") {
            Some(("처음 정한 값과 넣으려는 값의 씨가 다릅니다.", "처음부터 물:셈수 := (3) 셈수로.처럼 적으세요."))
        } else if reason.contains("셈수로 계산할 때는") {
            Some(("함께 쓰는 수의 씨가 다릅니다.", "셈수로 계산할 때는 함께 쓰는 수도 셈수로 바꾸세요. 예: 물 := (3) 셈수로."))
        } else if reason.contains("나눔수 차림에는 바른수") {
            Some(("나눔수 차림에 바른수를 넣었습니다.", "예를 들어 차림[5, 5, 5] 대신 차림[5.0, 5.0, 5.0]으로 적으세요."))
        } else if reason.contains("묶음에 `") && reason.contains("필드가 없습니다") {
            Some((reason, "칸 이름과 조사를 띄거나 (날.달)에 대해처럼 묶으세요."))
        } else { None };
        if let Some((problem, repair)) = advice {
            return Some(format!("{what} · {problem} [{code}]\n{where_} · {location}\n{how} · {repair}"));
        }
    }
    let problem = translated.as_deref().unwrap_or(problem);
    let repair = if language == Language::Ja && reason.contains("글 + 수") {
        "数を文字列に変換してから文字列同士を連結してください。"
    } else if language == Language::Ja && reason.contains("셈수로 계산할 때는") {
        "もう一方の数にも「셈수로」を付けてください。"
    } else if language == Language::Ja && reason.contains("셈수를 담으려면") {
        "初めから近似数として定義してください。"
    } else { repair };
    let detail = if matches!(code, "E_PARSE" | "E_RUNTIME_EXECUTION" | "E_TYPE_MISMATCH"
        | "E_RUNTIME_TYPE_MISMATCH" | "E_CHECK_UNKNOWN_NAME" | "E_CHECK_TYPE_MISMATCH")
        && specific.is_none() && !reason.is_empty() && language == Language::Ko {
        format!(" {reason}")
    } else { String::new() };
    Some(format!("{what} · {problem}{detail} [{code}]\n{where_} · {location}\n{how} · {repair}"))
}

// Use only the bytes already read for this attempt. Never reopen a file
// to reconstruct a position, or borrow another module's source.
pub(super) fn guidance_at_source(language: Language, original: &str, path: &str, source: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(original).ok()?;
    let diagnostic = value.get("diagnostics").and_then(|v| v.as_array())
        .and_then(|rows| rows.iter().find(|row| row["severity"] == "error")).unwrap_or(&value);
    if diagnostic.get("source_path").or_else(|| diagnostic.get("path"))?.as_str()? != path {
        return None;
    }
    let words = terminal_guidance(language, true, &value)?;
    let full_message = diagnostic["message"].as_str()?;
    let message = full_message.lines().next()?;
    let span = diagnostic.get("span").or_else(|| diagnostic.get("source_span"));
    let (line, col) = if let Some((_, promise)) = failed_answer_promise(full_message) {
        // A runtime abort may carry the exact promise but no span. Only show
        // a location when that promise identifies a single source position.
        let mut matches = source.match_indices(promise);
        let (start, _) = matches.next()?;
        if matches.next().is_some() { return None; }
        let prefix = &source[..start];
        (prefix.bytes().filter(|b| *b == b'\n').count()+1,
         prefix.rsplit('\n').next()?.chars().count()+1)
    } else if let Some(m) = regex::Regex::new(r"\(([1-9][0-9]*):([1-9][0-9]*)\)").ok()?.captures(message) {
        (m[1].parse::<usize>().ok()?, m[2].parse::<usize>().ok()?)
    } else {
        let span = span?;
        let start = usize::try_from(span["start"].as_u64()?).ok()?;
        let end = usize::try_from(span["end"].as_u64()?).ok()?;
        source.get(start..end)?;
        let prefix = source.get(..start)?;
        (prefix.bytes().filter(|b| *b == b'\n').count()+1,
         prefix.rsplit('\n').next()?.chars().count()+1)
    };
    let text = source.split('\n').nth(line.checked_sub(1)?)?.trim_end_matches('\r');
    if text.chars().any(char::is_control) || col > text.chars().count()+1 { return None; }
    let padding = text.chars().take(col-1).map(|ch| if ch.is_ascii() { " " } else { "  " }).collect::<String>();
    let place = match language {
        Language::Ko => format!("{line}줄 {col}칸"),
        Language::Ja => format!("{line}行 {col}列"),
        Language::En => format!("line {line}, column {col}"),
    };
    let mut rows = words.lines();
    let what = rows.next()?;
    let label = rows.next()?.split_once(" · ")?.0;
    let how = rows.next()?;
    Some(format!("{what}\n{label} · {} · {place}\n{text}\n{padding}^\n{how}", file_name(path)))
}

pub(super) fn terminal_guidance_text(language: Language, terminal: bool, original: &str) -> Option<String> {
    if !terminal { return None; }
    terminal_guidance(language, true, &serde_json::from_str(original).ok()?)
}

pub(super) fn analysis_guidance(language: Language, terminal: bool,
    snapshot: &ddonirang_tool::source_analysis::SourceAnalysisSnapshot) -> Option<String> {
    if !terminal || snapshot.outcome != "REJECTED" { return None; }
    if language == Language::En {
        let lines = snapshot.diagnostics.iter().filter(|d| d.severity == "error")
            .map(|d| format!("{}: {}", d.code, english_reason(&d.code).unwrap_or("Check the original diagnostic.")))
            .collect::<Vec<_>>();
        return (!lines.is_empty()).then(|| lines.join("\n"));
    }
    if language == Language::Ko {
        let mut lines=Vec::new();
        for d in snapshot.diagnostics.iter().filter(|d|d.severity=="error") {
            // A pathname is not source authority. Read an excerpt only when its
            // actual bytes still match the producer's captured source identity.
            let source=std::fs::read_to_string(&d.path).ok().filter(|s|format!("blake3:{}",blake3::hash(s.as_bytes()).to_hex())==snapshot.source_revision_identity);
            let span = d.span.as_ref();
            let fragment=span.and_then(|span|source.as_deref()?.get(span.start..span.end)).filter(|s|!s.is_empty());
            let mapped = korean_words_details(&d.code, &d.message, None, None, None, fragment);
            if let Some(mut words) = mapped.or_else(|| (!d.message.trim().is_empty()).then(|| d.message.clone())) {
                if fragment.is_some() {
                    if let Some(prefix)=span.and_then(|span|source.as_deref()?.get(..span.start))
                        .map(|s|s.rsplit('\n').next().unwrap_or("")).filter(|s|!s.is_empty()) {
                        words=words.replacen("이 자리\n",&format!("앞 원문\n{prefix}\n이 자리\n"),1);
                    }
                }
                if d.message.contains("이 식에 어떤 씨의 값을 써야 하는지") && d.message.contains("미공급") {
                    words.push_str("\n먼저 볼 곳 · 이 셈에 쓴 이름을 만든 앞의 줄입니다. 이 셈부터 아래를 빼고 돌리면 그 줄의 까닭이 나올 수 있습니다.");
                }
                let name = file_name(&d.path);
                let location = span.and_then(|span| source.as_deref()?.get(..span.start))
                    .map(|prefix| format!("\n어디 · {name} · {}줄", prefix.bytes().filter(|byte| *byte == b'\n').count() + 1))
                    .unwrap_or_else(|| format!("\n어디 · {name}"));
                lines.push(format!("{words}{location}\n진단 번호 · {}",d.code));
            }
        }
        return (!lines.is_empty()).then(||lines.join("\n"));
    }
    let mut lines = Vec::new();
    for diagnostic in snapshot.diagnostics.iter().filter(|item| item.severity == "error") {
        let reason = japanese_reason(&diagnostic.code, &diagnostic.message)
            .unwrap_or_else(|| format!("[ko] {}", diagnostic.message.lines().next().unwrap_or("")));
        let position = match diagnostic.span.as_ref() {
            Some(span) if span.encoding == "utf-8-byte" =>
                format!("（開始位置 {}、UTF-8バイト範囲 {}..{}）", span.start, span.start, span.end),
            Some(_) => "（位置の形式は元の診断を参照）".into(),
            None => String::new(),
        };
        lines.push(format!("{}: {reason}{position}", diagnostic.code));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub(super) fn error_text_with_analysis(language: Language, terminal: bool, phase: ErrorPhase, original: &str,
    analysis: Option<&ddonirang_tool::source_analysis::SourceAnalysisSnapshot>) -> String {
    if let Some(guidance) = analysis.and_then(|snapshot| analysis_guidance(language, terminal, snapshot)) {
        if language == Language::Ko { guidance } else { format!("{guidance}\n{original}") }
    } else { error_text(language, terminal, phase, original) }
}

/// The producer's same-attempt code/span selects presentation only. Unknown
/// custody errors get no invented source range or function-specific advice.
pub(super) fn error_text_with_diagnostic(language: Language, terminal: bool, original: &str,
    diagnostic: &ddonirang_tool::preprocess::ExecutionDiagnostic) -> String {
    if language == Language::En && terminal {
        let reason = english_reason(diagnostic.code).unwrap_or("Check the original diagnostic.");
        return format!("{}: {reason}\n{original}", diagnostic.code);
    }
    if language != Language::Ja || !terminal { return original.into(); }
    let Some(reason) = japanese_reason(diagnostic.code, &diagnostic.message) else {
        return error_text(language, terminal, ErrorPhase::Operation, original);
    };
    let location = match diagnostic.span {
        Some((start, end)) if !diagnostic.source_path.is_empty() =>
            format!("（{}、開始位置 {start}、UTF-8バイト範囲 {start}..{end}）", file_name(&diagnostic.source_path)),
        _ => String::new(),
    };
    format!("{}: {reason}{location}\n{original}", diagnostic.code)
}

/// Single-source execution reports JSON from its own diagnostic producer.
pub(super) fn runtime_summary_error_text_ja(original: &str) -> String {
    let display = || {
        let diagnostic: serde_json::Value = serde_json::from_str(original).ok()?;
        let code = diagnostic.get("code")?.as_str()?;
        let message = diagnostic.get("message")?.as_str()?;
        let reason = japanese_reason(code, message)
            .unwrap_or_else(|| format!("[ko] {message}"));
        let location = diagnostic.get("source_span").and_then(|span| {
            let start = span.get("start")?.as_u64()?;
            let end = span.get("end")?.as_u64()?;
            let path = file_name(diagnostic.get("source_path")?.as_str()?);
            (start <= end && !path.is_empty()).then(|| format!("（{path}、開始位置 {start}、UTF-8バイト範囲 {start}..{end}）"))
        }).unwrap_or_default();
        Some(format!("{code}: {reason}{location}\n{original}"))
    };
    display().unwrap_or_else(|| error_text(Language::Ja, true, ErrorPhase::Operation, original))
}

pub(super) fn help_text(language: Language, original: &str) -> String {
    if language == Language::Ko {
        return format!("표시 말씨 선택 순서: 명시 옵션 → DDN_DISPLAY_LANGUAGE → 저장된 설정 → 실행 파일 이름 → 한국어.\n현재 CLI는 저장된 설정보다 뒤의 단계로 바로 넘어갑니다.\n{original}");
    }
    if language == Language::En {
        return "Ddonilang: use --display-language en before the command.
  Order: option, DDN_DISPLAY_LANGUAGE, saved preference, executable name, Korean.
  This CLI currently skips the saved preference.
  ddonilang check source.ddn --source-profile v1-core-v25
  ddonilang run source.ddn --source-profile v1-core-v25
".into();
    }
    format!("또니랑 コマンドライン\n\
表示言語はソースの言語・実行結果・保存データを変更しません。\n\
表示言語: コマンドの前に --표시말씨 ko|ja|en または --display-language ko|ja|en を指定します。\n\
表示言語の優先順位: 明示オプション → DDN_DISPLAY_LANGUAGE → 保存済み設定 → 登録実行ファイル名の既定値 → 韓国語。\n\
保存済みの表示設定はCLIにはまだ接続されていません。\n\
例:\n\
  ddonilang --display-language ja check source.ddn --source-profile v1-core-v25\n\
  ddonilang --display-language ja run source.ddn --source-profile v1-core-v25\n\
日本語J1の単一ソースは、先頭行 #!日本語 と明示プロファイル v1-core-v25-ja-base-r1 を組み合わせます。\n\
  ddonilang --display-language ja check 日本語.ddn --source-profile v1-core-v25-ja-base-r1\n\
  ddonilang --display-language ja run 日本語.ddn --source-profile v1-core-v25-ja-base-r1\n\
J1の名前は現在の構文パックが受け付ける範囲に限られます。複数ファイルの作品は準備済み作品データのプロファイルで実行します。\n\
  ddonilang --display-language ja 작품자료 실행 <準備済み作品.json> --마디수 1\n\
非公開検証: ddonilang authored-project linked_callable_source_run <要求.json>\n\
  検証済みのユーザーDDLとB1を同じ作品で明示的に実行します。保存は行いません。\n\
作業台を開く: ddonilang --display-language ja workbench --port 8787\n\
ポートを明示的に選べます。--port 0 では空いているポートを選びます。\n\
同じブラウザーの「自分の作品」を開き直すときは、保存時と同じアドレスを使います。\n\
プログラムの出力とリダイレクトした診断は翻訳しません。端末では補助案内と元の診断を表示します。\n\
[ko] 以下は未翻訳の既存ヘルプです。コマンド・オプションの綴りと制限をそのまま示します。\n{original}")
}

pub(super) fn workbench_terminal(no_open: bool, stdout: bool, stderr: bool) -> bool {
    !no_open && stdout && stderr
}

pub(super) fn workbench_notice(language: Language, ready: bool) -> &'static str {
    match (language, ready) {
        (Language::En, false) => "Opening the workbench in your browser.",
        (Language::En, true) => "The workbench is ready. Press Enter to stop.",
        (Language::Ko, false) => "작업대를 여는 중입니다. 브라우저가 저절로 열립니다(30초쯤).",
        (Language::Ko, true) => "열렸습니다. 끝내려면 Enter.",
        (Language::Ja, false) => "作業台を開いています。ブラウザーが自動で開きます（約30秒）。",
        (Language::Ja, true) => "開きました。終了するには Enter を押してください。",
    }
}

pub(super) fn workbench_open_help(language: Language) -> &'static str {
    match language {
        Language::En => "Check your default browser. Press Enter to stop, then reopen the workbench.",
        Language::Ko => "기본 브라우저 설정을 확인하세요. Enter로 끝낸 뒤 작업대를 다시 여세요.",
        Language::Ja => "既定のブラウザーを確認してください。Enter で終了し、作業台を開き直してください。",
    }
}

pub(super) fn workbench_prompt(language: Language, terminal: bool) -> &'static str {
    if language == Language::En && terminal { return "Press Enter to stop."; }
    if language == Language::Ja && terminal {
        "セルグリムのサーバーを終了するには、この画面で Enter を押してください。ブラウザーを閉じてもサーバーは動作し続けます。"
    } else {
        "셈그림 서버를 종료하려면 이 창에서 Enter를 누르세요. 브라우저 창을 닫아도 서버는 계속 실행됩니다."
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn english_terminal_and_redirect() {
        let selected = select(words(&["--display-language", "en", "check", "a.ddn"]), None).unwrap();
        assert_eq!(selected.language, Language::En);
        assert_eq!(selected.args, words(&["check", "a.ddn"]));
        for code in ["E_CLI_COMMAND_UNKNOWN","E_CLI_OPTION_UNKNOWN","E_CLI_OPTION_DUPLICATE","E_CLI_OPTION_VALUE_INVALID","E_CLI_OPTION_VALUE_REQUIRED","E_CLI_POSITIONAL_UNEXPECTED","E_CLI_SOURCE_REQUIRED","E_PARSE","E_CHECK_UNKNOWN_NAME","E_CHECK_TYPE_MISMATCH","E_CALL_PIN_DUPLICATE","E_CALL_PIN_MIXED","E_CALL_PIN_UNKNOWN","E_CALL_REQUIRED_PIN_MISSING","E_FIELD_MISSING","E_EMPTY_COLLECTION","E_SELECTION_BOUNDS","E_J1_HEADER_PROFILE_MISMATCH","E_MULTILANG_FULLWIDTH_SYNTAX","E_BINARY64_DOMAIN"] {
            let original = format!(r#"{{"code":"{code}","message":"원문"}}"#);
            let shown = error_text(Language::En, true, ErrorPhase::Operation, &original);
            assert!(shown.starts_with(english_reason(code).unwrap()));
            assert!(shown.ends_with(&original));
            assert_eq!(error_text(Language::En, false, ErrorPhase::Operation, &original), original);
        }
    }

    use super::*;
    use super::*;
    fn words(values: &[&str]) -> Vec<String> { values.iter().map(|value| (*value).into()).collect() }

    #[test]
    fn explicit_environment_and_existing_default_precedence() {
        assert_eq!(select(words(&["run", "학습.ddn"]), None).unwrap().language, Language::Ko);
        assert_eq!(select(words(&["run"]), Some("ja".into())).unwrap().language, Language::Ja);
        assert_eq!(select(words(&["--표시말씨", "ko", "run"]), Some("ja".into())).unwrap().language, Language::Ko);
        assert_eq!(select(words(&["--display-language=ja", "check"]), Some("unsupported".into())).unwrap(),
            Selection { language: Language::Ja, args: words(&["check"]) });
    }

    #[test]
    fn localized_spellings_are_one_singleton() {
        for values in [
            words(&["--표시말씨=ja", "--표시말씨=ja", "run"]),
            words(&["--표시말씨", "ja", "--display-language", "ko", "run"]),
            words(&["--display-language=ko", "--표시말씨=ko"]),
        ] { assert!(select(values, None).is_err()); }
    }

    #[test]
    fn global_options_never_scan_command_owned_paths_or_private_values() {
        for args in [words(&["run", "--표시말씨", "ja"]), words(&["작품자료", "원문전이", "--display-language=ja"]),
            words(&["check", "--display-language=ja.ddn"]), words(&["--", "--표시말씨", "ja"])] {
            assert_eq!(select(args.clone(), None).unwrap().args, args);
        }
        assert_eq!(select(words(&["--표시말씨=ja", "run", "--display-language=ko"]), None).unwrap().args,
            words(&["run", "--display-language=ko"]));
    }

    #[test]
    fn invalid_effective_preferences_never_fall_back_silently() {
        for args in [words(&["--표시말씨"]), words(&["--표시말씨", "--help"]),
            words(&["--표시말씨="]), words(&["--표시말씨=JA"]), words(&["--display-language=ja "])] {
            assert!(select(args, None).is_err());
        }
        assert_eq!(select(words(&["run"]), Some("en".into())).unwrap().language, Language::En);
        assert!(select(words(&["run"]), Some("fr".into())).is_err());
    }

    #[test]
    fn missing_pin_guidance_recognizes_both_particles() {
        for (name, particle) in [("높이", "를"), ("둘째거리", "를"), ("값", "을"), ("길", "을")] {
            let message = format!("핀 '{name}'{particle} 찾을 수 없습니다");
            let words = korean_words("E_PARSE", &message).unwrap();
            assert!(words.contains(&format!("받는자리 ‘{name}’{particle} 찾지 못했습니다.")));
        }
    }

    #[test]
    fn source_guidance_needs_the_same_file_and_a_valid_utf8_boundary() {
        let text = "값 := 1.\n점슈 보여주기.";
        let mut value = serde_json::json!({"source_path":"글.ddn","code":"E_CHECK_UNKNOWN_NAME",
            "message":"정의되지 않은 이름입니다: 점슈","span":{"start":10,"end":16}});
        let words = guidance_at_source(Language::Ko, &value.to_string(), "글.ddn", text).unwrap();
        assert!(words.contains("2줄 1칸\n점슈 보여주기.\n^"));
        assert!(guidance_at_source(Language::Ko, &value.to_string(), "다른.ddn", text).is_none());
        value["span"]["start"] = 11.into();
        assert!(guidance_at_source(Language::Ko, &value.to_string(), "글.ddn", text).is_none());
    }

    #[test]
    fn console_preserves_specific_advice_without_changing_redirects() {
        for (language, message, expected) in [
            (Language::Ja, "手続きを呼ぶには「() 一日.」と書いてください。", "() 一日."),
            (Language::Ko, "움직씨를 부르려면 `() 하루.`처럼 적으세요.", "() 하루."),
        ] {
            let value = serde_json::json!({"code":"E_PARSE","message":format!("파싱 실패: E_UNUSED_EXPRESSION: {message}")});
            let shown = terminal_guidance(language, true, &value).unwrap();
            assert_eq!(shown.lines().count(), 3);
            assert!(shown.contains(expected) && !shown.contains("代入") && !shown.contains("이름에 담"));
            assert!(terminal_guidance(language, false, &value).is_none());
        }
        let value = serde_json::json!({"code":"E_PARSE","message":"파싱 실패: E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: 高さ"});
        let shown = terminal_guidance(Language::Ja, true, &value).unwrap();
        assert!(shown.starts_with("何が · 定義されていない名前です: 高さ"));
        assert!(!shown.contains("最初の文"));
    }

    #[test]
    fn human_guidance_keeps_machine_diagnostics_and_reports_a_location() {
        let original = r#"{"code":"E_PARSE","message":"파싱 실패: E_UNIT_FRACTION_GROUP: 분수 (2:3)","source_path":"folder/글.ddn"}"#;
        for language in [Language::Ko, Language::Ja, Language::En] {
            assert!(terminal_guidance_text(language, false, original).is_none());
            let shown = terminal_guidance_text(language, true, original).unwrap();
            assert_eq!(shown.lines().count(), 3);
            assert!(shown.contains("글.ddn · 2:3") && shown.contains("E_UNIT_FRACTION_GROUP"));
            assert!(!shown.contains("folder/"));
        }
        let rows: std::collections::BTreeMap<String, [[String; 2]; 3]> =
            serde_json::from_str(include_str!("human_guidance.json")).unwrap();
        assert_eq!(rows.len(), 60);
        for code in rows.keys() {
            let value = serde_json::json!({"code":code,"message":"test","source_path":"글.ddn"});
            for language in [Language::Ko, Language::Ja, Language::En] {
                assert_eq!(terminal_guidance(language, true, &value).unwrap().lines().count(), 3);
            }
        }
    }

    #[test]
    fn terminal_preserves_specific_repairs_and_first_message() {
        for message in ["파싱 실패: 알 수 없는 문자: `×`를 `*`로 바꿔 주세요",
                        "파싱 실패: 알 수 없는 문자: `“`를 `\"`로 바꿔 주세요"] {
            assert!(korean_words("E_PARSE", message).unwrap().contains("바꿔 주세요"));
            assert!(japanese_reason("E_PARSE", message).is_some());
        }
        let index = "3번 칸은 없습니다. 차림에 값이 3개 있습니다. 첫 칸은 [0], 마지막 칸은 [2]입니다. (FATAL:CHARIM_INDEX_OUT_OF_RANGE (2:10))";
        assert_eq!(korean_words("E_RUNTIME_EXECUTION", index).as_deref(), Some(index));
        assert!(japanese_reason("E_RUNTIME_EXECUTION", index).unwrap().contains("[2]"));
        for detail in ["차림에 값이 하나 있습니다. [0]을 쓰세요.", "빈 차림에는 선택할 칸이 없습니다."] {
            let message = format!("3번 칸은 없습니다. {detail} (FATAL:CHARIM_INDEX_OUT_OF_RANGE (2:10))");
            assert_eq!(korean_words("E_RUNTIME_EXECUTION", &message).as_deref(), Some(message.as_str()));
            assert!(japanese_reason("E_RUNTIME_EXECUTION", &message).is_some());
        }
        let original = r#"{"code":"E_RUNTIME_EXECUTION","message":"수치가 필요합니다"}"#;
        let shown = error_text(Language::Ko, true, ErrorPhase::Operation, original);
        assert!(shown.starts_with("수치가 필요합니다"));
        assert_eq!(error_text(Language::Ko, false, ErrorPhase::Operation, original), original);
    }

    #[test]
    fn command_mistakes_are_said_in_korean_only_on_a_terminal() {
        let usage = crate::usage();
        for (head, first) in [
            ("E_CLI_OPTION_VALUE_REQUIRED --summary-json", "`--요약파일` 뒤에 적을 것이 빠졌습니다."),
            ("E_CLI_OPTION_VALUE_REQUIRED --마디수(--madi): 값이 필요합니다", "`--마디수` 뒤에 적을 것이 빠졌습니다."),
            ("E_CLI_OPTION_UNKNOWN --없는것", "이 명령에는 없는 선택입니다: `--없는것`"),
            ("E_CLI_OPTION_VALUE_INVALID --마디수(--madi)=0: 양의 정수를 지정하세요", "`--마디수` 뒤에 쓸 수 없는 값입니다: `0`"),
            ("E_CLI_SOURCE_REQUIRED command=run", "파일 이름이 빠졌습니다. 예: `ddonilang 실행 글.ddn`"),
            ("E_CLI_COMMAND_UNKNOWN 셋.ddn", "명령이 빠졌습니다. 파일을 돌리려면 `ddonilang 실행 셋.ddn`처럼 적으세요."),
        ] {
            let original = format!("{head}\n{usage}");
            let shown = error_text(Language::Ko, true, ErrorPhase::Command, &original);
            assert_eq!(shown.lines().next(), Some(first));
            assert!(shown.contains(head.split(' ').next().unwrap()) && !shown.contains(usage));
            assert_eq!(error_text(Language::Ko, false, ErrorPhase::Command, &original), original);
        }
    }

    #[test]
    fn command_mistakes_are_said_in_japanese_only_on_a_terminal() {
        let usage = crate::usage();
        for (head, first) in [
            ("E_CLI_OPTION_VALUE_REQUIRED --summary-json", "`--summary-json` のあとに書くものが抜けています。"),
            ("E_CLI_OPTION_VALUE_REQUIRED --마디수(--madi): 값이 필요합니다", "`--madi` のあとに書くものが抜けています。"),
            ("E_CLI_OPTION_VALUE_INVALID --마디수(--madi)=0: 양의 정수를 지정하세요", "`--madi` には使えない値です: `0`"),
            ("E_CLI_SOURCE_REQUIRED command=run", "ファイル名が抜けています。例: `ddonilang run source.ddn`"),
            ("E_CLI_COMMAND_UNKNOWN 셋.ddn", "コマンドが抜けています。ファイルを動かすには `ddonilang run 셋.ddn` と書いてください。"),
        ] {
            let original = format!("{head}\n{usage}");
            let shown = error_text(Language::Ja, true, ErrorPhase::Command, &original);
            assert_eq!(shown.lines().next(), Some(first));
            assert!(shown.ends_with(head) && !shown.contains(usage));
            assert_eq!(error_text(Language::Ja, false, ErrorPhase::Command, &original), original);
        }
    }

    #[test]
    fn missing_project_files_are_said_in_japanese_with_the_original_kept() {
        for (original, first) in [
            ("파일을 찾지 못했습니다: `지값.ddn`. 작품머리에 적은 이름과 폴더 안의 파일 이름이 같은지 확인해 주세요", "ファイルが見つかりません: `지값.ddn`。"),
            ("작품머리 파일을 찾지 못했습니다: `없는머리.ddn`. 파일 이름과 지금 있는 폴더를 확인해 주세요", "作品の見出しのファイルが見つかりません: `없는머리.ddn`。"),
            ("`장사`: 폴더입니다. 폴더 안의 작품머리 파일까지 적어 주세요. 예: `장사/작품머리.ddn`", "`장사` はフォルダーです。"),
        ] {
            let shown = error_text(Language::Ja, true, ErrorPhase::Operation, original);
            assert!(shown.starts_with(first) && shown.ends_with(original));
        }
        assert!(japanese_file_words("E_RD457_EXPORT_TARGET_PRIVATE_OR_UNKNOWN: `드러냄`에 적은 `넣기`을(를) 이 모듬에서 찾지 못했습니다. 이름이").unwrap().contains("`넣기`"));
        assert!(japanese_file_words("E_PARSE 학습.ddn:2:9").is_none());
    }

    #[test]
    fn import_words_need_a_real_leading_import() {
        let shown = import_needs_project_words(Language::Ko, "#이름: 앱\n// 가져옴\n(지갑=지갑) 쓰임.\n", "장사/앱.ddn").unwrap();
        assert!(shown.contains("작품실행") && shown.ends_with("어디 · 앱.ddn · 3줄"));
        for source in ["합 := 1.", "// (지갑=지갑) 쓰임.\n합 := 1.", "(\"쓰임.\") 보여주기."] {
            assert!(import_needs_project_words(Language::Ko, source, "앱.ddn").is_none());
        }
        let shown = import_needs_project_words(Language::Ja, "(지갑=지갑) 쓰임.\n", "앱.ddn").unwrap();
        assert!(shown.contains("project-run") && shown.ends_with("場所 · 앱.ddn · 1行"));
    }

    #[test]
    fn redirected_json_and_utf8_diagnostics_are_exact_originals() {
        for original in ["{\"code\":\"E_실패\",\"range\":{\"start\":21,\"end\":25}}", "E_PARSE 학습.ddn:2:9\r\n원문 <값>"] {
            assert_eq!(error_text(Language::Ja, false, ErrorPhase::Operation, original).as_bytes(), original.as_bytes());
            assert_eq!(error_text(Language::Ko, true, ErrorPhase::Command, original).as_bytes(), original.as_bytes());
        }
    }

    #[test]
    fn terminal_guidance_keeps_code_original_and_position_as_suffix() {
        let original = "E_PARSE 학습.ddn:2:9\r\n원문 <값>";
        let shown = error_text(Language::Ja, true, ErrorPhase::Operation, original);
        assert!(shown.starts_with("指定した操作"));
        assert!(shown.ends_with(original));
        assert_eq!(shown.matches("E_PARSE").count(), 1);
    }

    #[test]
    fn workbench_notices_are_only_for_interactive_browser_launches() {
        for no_open in [false, true] {
            for stdout in [false, true] {
                for stderr in [false, true] {
                    assert_eq!(workbench_terminal(no_open, stdout, stderr),
                        !no_open && stdout && stderr);
                }
            }
        }
        assert_eq!(workbench_notice(Language::Ko, false),
            "작업대를 여는 중입니다. 브라우저가 저절로 열립니다(30초쯤).");
        assert_eq!(workbench_notice(Language::Ko, true), "열렸습니다. 끝내려면 Enter.");
        assert!(workbench_notice(Language::Ja, false).contains("30秒"));
        assert!(workbench_notice(Language::Ja, true).contains("Enter"));
    }

    #[test]
    fn help_marks_untranslated_material_and_prompt_preserves_redirects() {
        let original = "사용법: ddonilang run --source-profile v1-core-v25\n";
        let ko = help_text(Language::Ko, original);
        assert!(ko.starts_with("표시 말씨 선택 순서: "));
        assert!(ko.ends_with(original));
        let shown = help_text(Language::Ja, original);
        assert!(shown.contains("[ko]")); assert!(shown.ends_with(original));
        assert!(workbench_prompt(Language::Ja, true).contains("Enter"));
        assert_eq!(workbench_prompt(Language::Ja, false), workbench_prompt(Language::Ko, true));
    }
}


#[cfg(test)]
mod typed_analysis_tests {
    use super::*;
    use ddonirang_tool::source_frontdoor_workflow::validate_supported_source_for_execution;
    use std::path::Path;

    #[test]
    fn typed_display_uses_actual_code_and_span_without_changing_original_json() {
        let error = validate_supported_source_for_execution("합 := (2 + ).", Path::new("한글.ddn"), "v1-core-v25").unwrap_err();
        let analysis = error.analysis().unwrap();
        let shown = error_text_with_analysis(Language::Ja, true, ErrorPhase::Operation, error.message(), Some(analysis));
        assert!(shown.contains("E_PARSE: この位置には値か式が必要です。"));
        assert!(shown.contains(&format!("開始位置 {}", analysis.diagnostics[0].span.as_ref().unwrap().start)));
        assert!(shown.contains(&format!("{}..{}", analysis.diagnostics[0].span.as_ref().unwrap().start, analysis.diagnostics[0].span.as_ref().unwrap().end)));
        assert!(shown.ends_with(error.message()));
        assert_eq!(error_text_with_analysis(Language::Ja, false, ErrorPhase::Operation, error.message(), Some(analysis)), error.message());
        let korean = error_text_with_analysis(Language::Ko, true, ErrorPhase::Operation, error.message(), Some(analysis));
        assert!(korean.contains("값이나 계산식이 필요합니다."));
        assert_eq!(error_text_with_analysis(Language::Ko, false, ErrorPhase::Operation, error.message(), Some(analysis)), error.message());
    }

    #[test]
    fn opaque_message_never_selects_a_code_specific_translation() {
        let original = "{\"diagnostics\":[{\"code\":\"E_PARSE\"}]}";
        let shown = error_text_with_analysis(Language::Ja, true, ErrorPhase::Operation, original, None);
        assert!(shown.starts_with("指定した操作"));
        assert!(!shown.contains("構文を解析できません"));
        assert!(shown.ends_with(original));
    }

    #[test]
    fn unknown_codes_and_coordinates_are_explicit_and_accepted_is_not_an_error() {
        let error = validate_supported_source_for_execution("合 := (2 + ).", Path::new("sample.ddn"), "v1-core-v25").unwrap_err();
        let mut analysis = error.analysis().unwrap().clone();
        analysis.diagnostics[0].code = "E_FUTURE_DISPLAY_TEST".into();
        analysis.diagnostics[0].span.as_mut().unwrap().encoding = "unsupported-test-coordinate";
        let shown = analysis_guidance(Language::Ja, true, &analysis).unwrap();
        assert!(shown.contains("[ko]")); assert!(!shown.contains("UTF-8"));
        analysis.outcome = "ACCEPTED";
        assert!(analysis_guidance(Language::Ja, true, &analysis).is_none());
    }
    #[test]
    fn r20_help_matches_current_selection_and_discloses_saved_setting_gap() {
        let original="기존 한국어 도움말";
        assert!(help_text(Language::Ko,original).ends_with(original));
        let shown=help_text(Language::Ja,original);
        assert!(shown.contains("DDN_DISPLAY_LANGUAGE → 保存済み設定 → 登録実行ファイル名の既定値 → 韓国語"));
        assert!(shown.contains("保存済みの表示設定はCLIにはまだ接続されていません"));
        assert!(shown.ends_with(original));
    }
    #[test]
    fn r18_exact_filename_default_and_unknown_fallback() {
        assert_eq!(select_for_executable(vec![],None,Some(Path::new("folder/トニラン.exe"))).unwrap().language,Language::Ja);
        for name in ["ddonilang.exe","또니랑.exe","내도구.exe","トニラン.EXE","トニラン",
            "myトニラン.exe","トニラン.exe.bak","ﾄﾆﾗﾝ.exe","トニラン.ｅｘｅ","トニラン.exe/ddonilang.exe"] {
            let selected=select_for_executable(vec!["run".into()],None,Some(Path::new(name))).unwrap();
            assert_eq!(selected.language,Language::Ko,"{name}");
            assert_eq!(selected.args,vec!["run"]);
        }
        assert_eq!(select_for_executable(vec![],None,None).unwrap().language,Language::Ko);
    }
    #[test]
    fn r18_existing_option_and_environment_priority_over_filename() {
        let japanese=Some(Path::new("トニラン.exe"));
        assert_eq!(select_for_executable(vec![],Some("ko".into()),japanese).unwrap().language,Language::Ko);
        assert_eq!(select_for_executable(vec![],Some("ja".into()),Some(Path::new("unknown.exe"))).unwrap().language,Language::Ja);
        assert_eq!(select_for_executable(vec!["--표시말씨".into(),"ko".into()],Some("ja".into()),japanese).unwrap().language,Language::Ko);
        assert_eq!(select_for_executable(vec!["--display-language=ja".into()],Some("invalid".into()),japanese).unwrap().language,Language::Ja);
        assert!(select_for_executable(vec![],Some("invalid".into()),japanese).is_err());
    }
    #[test]
    fn r18_duplicate_option_refusal_and_command_tail_preserved() {
        let japanese=Some(Path::new("トニラン.exe"));
        let duplicate=vec!["--표시말씨".into(),"ko".into(),"--display-language=ja".into()];
        assert_eq!(select_for_executable(duplicate.clone(),None,japanese).unwrap_err(),select(duplicate,None).unwrap_err());
        let tail=vec!["run".into(),"--display-language=ko".into(),"トニラン.exe".into()];
        let selected=select_for_executable(tail.clone(),None,japanese).unwrap();
        assert_eq!(selected.language,Language::Ja);assert_eq!(selected.args,tail);
    }
    #[cfg(windows)]
    #[test]
    fn r18_non_unicode_filename_preserves_normal_admission() {
        use std::os::windows::ffi::OsStringExt;
        let invalid=OsString::from_wide(&[0xd800]);
        let selected=select_for_executable(vec!["run".into()],None,Some(Path::new(&invalid))).unwrap();
        assert_eq!(selected.language,Language::Ko);assert_eq!(selected.args,vec!["run"]);
    }
    #[test]
    fn required_pin_guidance_never_invents_a_tax_specific_owner(){
        let error=validate_supported_source_for_execution("合 := (2 + ).",Path::new("other.ddn"),"v1-core-v25").unwrap_err();
        let mut analysis=error.analysis().unwrap().clone();
        // This common code carries no pin owner. The presentation resource
        // must remain valid for another function, not just the tax example.
        analysis.diagnostics[0].code="E_CALL_REQUIRED_PIN_MISSING".into();
        let original="E_CALL_REQUIRED_PIN_MISSING: 두배하다의 값 누락";
        let shown=error_text_with_analysis(Language::Ja,true,ErrorPhase::Operation,original,Some(&analysis));
        assert!(shown.contains("必須の引数"));assert!(!shown.contains("金額"));assert!(!shown.contains("税額"));assert!(shown.ends_with(original));
        let korean = error_text_with_analysis(Language::Ko,true,ErrorPhase::Operation,original,Some(&analysis));
        assert!(korean.starts_with(&analysis.diagnostics[0].message));
        assert!(korean.contains("E_CALL_REQUIRED_PIN_MISSING"));
        assert!(!korean.contains("세액"));
        assert_eq!(error_text_with_analysis(Language::Ja,false,ErrorPhase::Operation,original,Some(&analysis)),original);
    }

    #[test]
    fn r31_cli_same_attempt_diagnostic_preserves_original_and_redirects() {
        let diagnostic = ddonirang_tool::preprocess::ExecutionDiagnostic {
            code: "E_MULTILANG_FULLWIDTH_SYNTAX", message: "original failure".into(),
            source_path: "main.ddn".into(), span: Some((36,39)), phase: "lang_parse",
            cause: None, offending_field: None, expected: None, actual: None,
        };
        let original = "original failure";
        let shown = error_text_with_diagnostic(Language::Ja, true, original, &diagnostic);
        assert!(shown.contains("36..39")); assert!(shown.contains("main.ddn"));
        assert!(shown.ends_with("\noriginal failure"));
        for (language, terminal) in [(Language::Ko,true),(Language::Ko,false),(Language::Ja,false)] {
            assert_eq!(error_text_with_diagnostic(language,terminal,original,&diagnostic),original);
        }
        let mut unlocated = diagnostic.clone(); unlocated.span=None; unlocated.source_path.clear();
        assert!(!error_text_with_diagnostic(Language::Ja,true,original,&unlocated).contains("36..39"));
        unlocated.code="E_SOURCE_SAVE_BEFORE_COMMIT";
        assert_eq!(error_text_with_diagnostic(Language::Ja,true,original,&unlocated),
            error_text(Language::Ja,true,ErrorPhase::Operation,original));
        unlocated.code="E_CALL_REQUIRED_PIN_MISSING";
        let generic = error_text_with_diagnostic(Language::Ja,true,original,&unlocated);
        assert!(!generic.contains("金額")); assert!(!generic.contains("税額"));
        unlocated.code="E_LOGIC_CALL_ARITY";
        let arity=error_text_with_diagnostic(Language::Ja,true,original,&unlocated);
        assert!(arity.contains("引数の数")); assert!(!arity.contains("不足しています"));
    }

}


#[cfg(test)]
mod authoring_diagnostic_tests {
    use super::*;
    use ddonirang_tool::{authored_project as authored,serde_json::{self,json,Value}};
    fn create_request()->Value{json!({
        "source_profile":"v1-core-v25-ja-base-r1","module_name":"",
        "source_snapshot":{"root_path":"root.ddn","entry_path":"main.ddn","files":[
            {"path":"root.ddn","text":"#!日本語\r\n(版=\"v25\", モジュール群=列[(名前=アプリ, 見出し=\"main.ddn\", 原文=\"main.ddn\")], 開始=(モジュール=アプリ, 定義=実行)) 構成.\r\n"},
            {"path":"main.ddn","text":"#!日本語\r\n実行:手続き := {\r\n  (真) 表示.\r\n}.\r\n"}
        ]}})}
    fn bad_snapshot(request:&Value)->Value{
        let mut snapshot=request["source_snapshot"].clone();
        let text=snapshot["files"][1]["text"].as_str().unwrap().replace("表示.","表示。");
        snapshot["files"][1]["text"]=text.into();snapshot
    }
    fn check_failure(operation:&str,request:&Value,source:&str){
        let raw=serde_json::to_string(request).unwrap();
        let original=authored::operate(operation,&raw).unwrap_err();
        let (message,diagnostic)=authored::operate_for_cli(operation,&raw).unwrap_err();
        assert_eq!(message,original);let diagnostic=diagnostic.unwrap();
        let start=source.find('。').unwrap();
        assert_eq!(diagnostic.code,"E_MULTILANG_FULLWIDTH_SYNTAX");
        assert_eq!(diagnostic.source_path,"main.ddn");assert_eq!(diagnostic.span,Some((start,start+3)));
        let shown=error_text_with_diagnostic(Language::Ja,true,&message,&diagnostic);
        assert!(shown.contains("全角"));assert!(shown.contains(&format!("{start}..{}",start+3)));
        assert!(shown.ends_with(&message));
        assert_eq!(error_text_with_diagnostic(Language::Ja,false,&message,&diagnostic),message);
    }
    #[test]
    fn r31_cli_authoring_create_uses_actual_utf8_crlf_failure(){
        let mut request=create_request();request["source_snapshot"]=bad_snapshot(&request);
        let source=request["source_snapshot"]["files"][1]["text"].as_str().unwrap();
        check_failure("create",&request,source);
    }
    #[test]
    fn r31_cli_authoring_update_keeps_owner_and_edited_source_range(){
        let create=create_request();let original=authored::operate_for_cli("create",&create.to_string()).unwrap();
        let mut bad=bad_snapshot(&create);
        let text=bad["files"][1]["text"].as_str().unwrap().replace("  (真)","\r\n    (偽)");
        bad["files"][1]["text"]=text.clone().into();
        let request=json!({"original_json":original,"source_snapshot":bad});check_failure("update",&request,&text);
        let mut corrected=request;corrected["source_snapshot"]["files"][1]["text"]=text.replace('。',".").into();
        let after=authored::operate_for_cli("update",&corrected.to_string()).unwrap();
        assert_eq!(after,authored::operate("update",&corrected.to_string()).unwrap());
        let before:Value=serde_json::from_str(corrected["original_json"].as_str().unwrap()).unwrap();
        let after:Value=serde_json::from_str(&after).unwrap();
        assert_eq!(before["authored_identity"],after["authored_identity"]);
        assert_eq!(after["source_snapshot"],corrected["source_snapshot"]);
        assert_eq!(after["schema"],before["schema"]);
    }
    #[test]
    fn r31_cli_authoring_unverified_original_never_borrows_new_source_span(){
        let create=create_request();let original=authored::operate("create",&create.to_string()).unwrap();
        let mut broken:Value=serde_json::from_str(&original).unwrap();broken["content_sha256"]="00".repeat(32).into();
        let request=json!({"original_json":broken.to_string(),"source_snapshot":bad_snapshot(&create)});
        let (message,diagnostic)=authored::operate_for_cli("update",&request.to_string()).unwrap_err();
        assert_eq!(message,authored::operate("update",&request.to_string()).unwrap_err());assert!(diagnostic.is_none());
        let mut extra=create;extra["trusted"]=true.into();
        let (message,diagnostic)=authored::operate_for_cli("create",&extra.to_string()).unwrap_err();
        assert_eq!(message,authored::operate("create",&extra.to_string()).unwrap_err());assert!(diagnostic.is_none());
    }
}
