// Canon sidecars are projections of the shared lexer/term registry and shared
// canon result. This module contains no parser, evaluator or source rewriting.
use std::path::{Path,PathBuf};
use serde_json::json;
use ddonirang_lang::lexer::{Lexer, TokenKind};
#[derive(Default)]
pub struct Paths {pub fixits:Option<PathBuf>,pub diagnostic:Option<PathBuf>,pub metadata:Option<PathBuf>}
pub(crate) fn position(source:&str,byte:usize)->Result<(usize,usize),String>{
    let prefix=source.get(..byte).ok_or("E_CANON_FIXIT_SPAN: 공통 어휘 위치가 원문 범위를 벗어났습니다")?;
    Ok((prefix.bytes().filter(|b|*b==b'\n').count()+1,prefix.rsplit('\n').next().unwrap_or("").chars().count()+1))
}
pub fn term_fixits(source:&str,path:&Path)->Result<String,String>{
    let text=source.strip_prefix('\u{feff}').unwrap_or(source);let prefix=source.len()-text.len();
    let tokens=match Lexer::new(text).tokenize(){Ok(v)=>v,Err(_)=>return Ok("[]\n".into())};
    let mut rows=Vec::new();
    if let Some(proposal) = legacy_declaration_header_fixit(source, text, prefix, path, &tokens)? {
        rows.push(proposal);
    }
    for token in tokens{
        let lexeme=source.get(prefix+token.span.start..prefix+token.span.end).ok_or("E_CANON_FIXIT_SPAN")?;
        let Some(term)=ddonirang_lang::term_map::find_legacy_term(lexeme)else{continue};
        // Preserve the existing document CLI's concrete replacement label.
        // The common registry's broader description is not executable source.
        let replacement=if term.input=="변수" && term.canonical=="이름/이름씨"{"이름"}else{term.canonical};
        let(start_line,start_col)=position(source,prefix+token.span.start)?;
        let(end_line,end_col)=position(source,prefix+token.span.end)?;
        rows.push(json!({"code":term.code,"message":format!("레거시 용어를 정본으로 교체하세요: {}",replacement),
          "span":{"file":path.to_string_lossy(),"start_line":start_line,"start_col":start_col,"end_line":end_line,"end_col":if end_line==start_line{end_col.saturating_sub(1)}else{end_col}},
          "suggestion":{"kind":"replace","old":term.input,"new":replacement}}));
    }
    serde_json::to_string_pretty(&rows).map(|v|v+"\n").map_err(|e|format!("E_CANON_FIXIT_JSON: {e}"))
}
fn legacy_declaration_header_fixit(
    source: &str,
    text: &str,
    prefix: usize,
    path: &Path,
    tokens: &[ddonirang_lang::lexer::Token],
) -> Result<Option<serde_json::Value>, String> {
    let declaration_headers = tokens.windows(3).filter(|window| {
        matches!(window[0].kind, TokenKind::Ident(_))
            && matches!(window[1].kind, TokenKind::Colon)
            && matches!(window[2].kind, TokenKind::LBrace)
    });
    let mut declaration_headers = declaration_headers.peekable();
    if declaration_headers.peek().is_none() {
        return Ok(None);
    }
    let Err(error) = ddonirang_lang::parse_v25(text, &path.to_string_lossy()) else {
        return Ok(None);
    };
    for window in declaration_headers {
        let head = &window[0];
        if head.span.start != error.span.start || head.span.end != error.span.end {
            continue;
        }
        // The parser decides admission. Match its existing declaration-specific
        // error at the original token, so other colon-led structures stay intact.
        if error.message != format!(
            "`{}:`는 더 이상 허용하지 않습니다. 선언 블록은 `채비`만 사용합니다",
            head.raw
        ) {
            continue;
        }
        let start = prefix + head.span.start;
        let end = prefix + window[1].span.end;
        let old = source.get(start..end).ok_or("E_CANON_FIXIT_SPAN")?;
        let (start_line, start_col) = position(source, start)?;
        let (end_line, end_col) = position(source, end)?;
        return Ok(Some(json!({
            "code": "E_BLOCK_HEADER_COLON_FORBIDDEN",
            "message": "레거시 선언 머리를 `채비`로 바꾸세요",
            "span": {"file": path.to_string_lossy(), "start_line": start_line,
                "start_col": start_col, "end_line": end_line, "end_col": end_col - 1},
            "suggestion": {"kind": "replace", "old": old, "new": "채비"}
        })));
    }
    Ok(None)
}

pub(crate) fn with_surface_fixits(
    source: &str,
    path: &Path,
    terms: &str,
    historical_display: bool,
) -> Result<String, String> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let prefix = source.len() - text.len();
    let repair = crate::canon::document_parser_repair(text);
    let terms = if historical_display {
        with_legacy_token_fixits(source, text, prefix, path, terms)?
    } else {
        terms.to_owned()
    };
    let Some(repair) = repair.filter(|(kind, _, _)| historical_display || guidance(*kind).is_some()) else {
        return Ok(terms);
    };
    let mut proposals: Vec<serde_json::Value> =
        serde_json::from_str(&terms).map_err(|error| format!("E_CANON_FIXIT_JSON {error}"))?;
    append_document_repair(source, path, text, prefix, repair, &mut proposals)?;
    format_proposals(proposals)
}

fn with_legacy_token_fixits(
    source: &str, text: &str, prefix: usize, path: &Path, terms: &str,
) -> Result<String, String> {
    let Ok(tokens) = Lexer::new(text).tokenize() else {
        return Ok(terms.to_owned());
    };
    let mut proposals: Vec<serde_json::Value> =
        serde_json::from_str(terms).map_err(|error| format!("E_CANON_FIXIT_JSON {error}"))?;
    let original_count = proposals.len();
    for token in tokens {
        let (old, canonical, code) = match token.kind {
            TokenKind::JjaimBlock(_) if token.raw.starts_with("구성") =>
                ("구성", "짜임", "W_JJAIM_ALIAS_DEPRECATED"),
            TokenKind::BogeaJangmyeonBlock(_) =>
                ("보개장면", "보개마당", "W_BOGAE_MADANG_ALIAS_DEPRECATED"),
            _ => continue,
        };
        let start = prefix + token.span.start;
        let end = start + old.len();
        if source.get(start..end) != Some(old) {
            continue;
        }
        let (line, column) = position(source, start)?;
        let (_, end_col) = position(source, end)?;
        proposals.push(json!({
            "code": code,
            "message": format!("`{old}`{particle_2} 별칭입니다. 정본 키워드 `{canonical}`{particle} 사용하세요",
                particle_2 = ddonirang_lang::name_particle(&old, "은"),
                particle = ddonirang_lang::name_particle(&canonical, "을")),
            "span": {"file": path.to_string_lossy(), "start_line": line, "start_col": column,
                "end_line": line, "end_col": end_col - 1},
            "suggestion": {"kind": "replace", "old": old, "new": canonical}
        }));
    }
    if let Some(spans) = crate::source_analysis::raw_chaebi_header_colon_spans(text) {
        for (start, end) in spans {
            if text.get(start..end) != Some(":") {
                continue;
            }
            let (line, column) = position(source, prefix + start)?;
            proposals.push(json!({
                "code": "W_BLOCK_HEADER_COLON_DEPRECATED",
                "message": "블록 헤더의 `채비:` 표기를 `채비 {`로 바꾸세요",
                "span": {"file": path.to_string_lossy(), "start_line": line, "start_col": column,
                    "end_line": line, "end_col": column},
                "suggestion": {"kind": "delete", "old": ":",
                    "note": "블록 헤더에서는 콜론을 제거하고 공백 뒤 `{`를 사용하세요."}
            }));
        }
    }
    if proposals.len() == original_count {
        return Ok(terms.to_owned());
    }
    format_proposals(proposals)
}

fn format_proposals(mut proposals: Vec<serde_json::Value>) -> Result<String, String> {
    proposals.sort_by_key(|entry| (entry["span"]["start_line"].as_u64(), entry["span"]["start_col"].as_u64()));
    serde_json::to_string_pretty(&proposals)
        .map(|text| text + "\n")
        .map_err(|error| format!("E_CANON_FIXIT_JSON {error}"))
}

fn guidance(kind: crate::canon::DocumentParserRepair) -> Option<(&'static str, &'static str)> {
    use crate::canon::DocumentParserRepair::*;
    match kind {
        UnexpectedToken => Some(("E_PARSE_UNEXPECTED_TOKEN", "토큰 순서를 확인하고 문장의 끝을 확인하세요.")),
        MissingAssignmentValue => Some(("E_PARSE_EXPECTED_EXPR", "마침표 앞에 대입할 식을 적으세요.")),
        ExpectedTarget => Some(("E_PARSE_EXPECTED_TARGET", "대입 대상은 이름 또는 경로여야 합니다.")),
        ReceiveOutsideImja => Some(("E_RECEIVE_OUTSIDE_IMJA", "`받으면` 블록은 `임자` 안으로 옮기세요.")),
        _ => None,
    }
}

fn append_document_repair(
    source: &str,
    path: &Path,
    text: &str,
    prefix: usize,
    (repair, start, end): (crate::canon::DocumentParserRepair, usize, usize),
    proposals: &mut Vec<serde_json::Value>,
) -> Result<(), String> {
    use crate::canon::DocumentParserRepair;
    let (code, suggestion) = match repair {
        DocumentParserRepair::CloseParen => ("E_PARSE_EXPECTED_RPAREN", json!({
            "kind": "insert", "new": ")", "note": "열린 괄호를 닫아 식을 완결하세요."
        })),
        DocumentParserRepair::CloseBrace => ("E_PARSE_EXPECTED_RBRACE", json!({
            "kind": "insert", "new": "}", "note": "열린 블록을 닫아 문장을 완결하세요."
        })),
        DocumentParserRepair::UnexpectedToken
        | DocumentParserRepair::MissingAssignmentValue
        | DocumentParserRepair::ExpectedTarget
        | DocumentParserRepair::ReceiveOutsideImja => {
            let (code, note) = guidance(repair).ok_or("E_CANON_FIXIT_GUIDANCE")?;
            let old = text.get(start..end).ok_or("E_CANON_FIXIT_SPAN")?;
            (code, json!({"kind": "replace", "old": old, "note": note}))
        }
        DocumentParserRepair::GroupDeclValue => {
            let value = text.get(start..end).ok_or("E_CANON_FIXIT_SPAN")?;
            ("E_CANON_MAEGIM_GROUPED_VALUE_REQUIRED", json!({
                "kind": "replace", "old": value, "new": format!("({value})"),
                "note": "매김 값은 괄호로 감싸서 적어야 합니다."
            }))
        }
    };
    let (start_line, start_col) = position(source, prefix + start)?;
    let (end_line, end_col) = position(source, prefix + end)?;
    let end_col = if start_line == end_line { end_col.saturating_sub(1) } else { end_col };
    proposals.push(json!({
        "code": code,
        "message": format!("{code} fix-it 제안"),
        "span": {"file": path.to_string_lossy(), "start_line": start_line, "start_col": start_col,
            "end_line": end_line, "end_col": end_col},
        "suggestion": suggestion
    }));
    Ok(())
}

pub fn write(path:&Path,text:&str)->Result<(),String>{
    if let Some(parent)=path.parent(){if !parent.as_os_str().is_empty(){std::fs::create_dir_all(parent).map_err(|e|format!("E_CLI_WRITE {e}"))?;}}
    std::fs::write(path,text).map_err(|e|format!("E_CLI_WRITE {e}"))
}
// Preserve the original canon JSONL field order and escaping for the legacy command.
#[doc(hidden)]
pub fn legacy_diag_ok_line() -> String {
    format!(
        "{{\"kind\":\"canon\",\"level\":\"info\",\"code\":\"OK\",\"message\":\"{}\"}}",
        json_escape("정본화 완료")
    )
}

#[doc(hidden)]
pub fn legacy_diag_error_line(err: &crate::canon::CanonError) -> String {
    format!(
        "{{\"kind\":\"canon\",\"level\":\"error\",\"code\":\"{}\",\"message\":\"{}\"}}",
        err.code(),
        json_escape(&err.to_string())
    )
}

fn json_escape(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

pub fn sidecars(paths:&Paths,fixits:&str,code:&str,message:&str,meta:Option<&crate::file_meta::FileMeta>)->Result<(),String>{
    if let Some(path)=&paths.fixits{write(path,fixits)?;}
    if let Some(path)=&paths.diagnostic{let level=if code=="OK"{"info"}else{"error"};
      write(path,&(json!({"kind":"canon","level":level,"code":code,"message":message}).to_string()+"\n"))?;}
    if let(Some(path),Some(meta))=(&paths.metadata,meta){write(path,&crate::file_meta::file_meta_to_json(meta))?;}
    Ok(())
}

pub fn protect_source(paths:&Paths,input:&Path)->Result<(),String>{
    let actual=std::fs::canonicalize(input).map_err(|e|format!("E_CLI_READ {e}"))?;
    for output in [&paths.fixits,&paths.diagnostic,&paths.metadata].into_iter().flatten(){
        if std::fs::canonicalize(output).ok().as_ref()==Some(&actual)
            || crate::artifact_output::existing_file_identity_alias(input, output)
        {
            return Err("E_CANON_ARTIFACT_SOURCE_CONFLICT 원문에 교정 제안·진단·메타자료를 덮어쓸 수 없습니다.".into());
        }
    }
    Ok(())
}

pub fn error_sidecars(paths:&Paths,fixits:&str,error:&crate::canon::CanonError,source:&str,path:&Path)->Result<(),String>{
    write_error_sidecars(paths, fixits, error, source, path, true)
}

pub(crate) fn v25_plan_error_sidecars(
    paths: &Paths, fixits: &str, error: &crate::canon::CanonError, source: &str, path: &Path,
) -> Result<(), String> {
    write_error_sidecars(paths, fixits, error, source, path, false)
}

fn write_error_sidecars(
    paths: &Paths, fixits: &str, error: &crate::canon::CanonError, source: &str, path: &Path,
    use_document_parser_repair: bool,
) -> Result<(), String> {
    let mut entries:Vec<serde_json::Value>=serde_json::from_str(fixits).map_err(|e|format!("E_CANON_FIXIT_JSON {e}"))?;
    let span=error.diagnostic_span(source);
    const GROUP_VALUE_CODE: &str = "E_CANON_MAEGIM_GROUPED_VALUE_REQUIRED";
    if use_document_parser_repair && paths.fixits.is_some() && error.code() == GROUP_VALUE_CODE
        && !entries.iter().any(|entry| entry["code"] == GROUP_VALUE_CODE)
    {
        let text = source.strip_prefix('\u{feff}').unwrap_or(source);
        if let Some(repair @ (crate::canon::DocumentParserRepair::GroupDeclValue, _, _)) =
            crate::canon::document_parser_repair(text)
        {
            append_document_repair(source, path, text, source.len() - text.len(), repair, &mut entries)?;
            entries.sort_by_key(|entry| (entry["span"]["start_line"].as_u64(), entry["span"]["start_col"].as_u64()));
        }
    }
    let fixit_code=match error.code(){
      "E_CANON_HOOK_EVERY_N_MADI_INTERVAL_INVALID"=>Some("E_PARSE_HOOK_EVERY_N_MADI_INTERVAL_INVALID"),
      "E_CANON_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED"=>Some("E_PARSE_HOOK_EVERY_N_MADI_UNIT_UNSUPPORTED"),
      "E_CANON_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED"=>Some("E_PARSE_HOOK_EVERY_N_MADI_SUFFIX_UNSUPPORTED"),_=>None};
    if let(Some((start,end)),Some(code))=(span,fixit_code){
        let(sl,sc)=position(source,start)?;let(el,ec)=position(source,end)?;
        entries.push(json!({"code":code,"message":format!("{code} fix-it 제안"),
          "span":{"file":path.to_string_lossy(),"start_line":sl,"start_col":sc,"end_line":el,"end_col":if el==sl{ec.saturating_sub(1)}else{ec}},
          "suggestion":{"kind":"note","old":source.get(start..end),"note":error.to_string()}}));
    }
    let fixed=serde_json::to_string_pretty(&entries).map_err(|e|format!("E_CANON_FIXIT_JSON {e}"))?+"\n";
    sidecars(paths,&fixed,error.code(),&error.to_string(),None)?;
    if let Some(destination)=&paths.diagnostic{
        let span=span.map(|(start,end)|json!({"start":start,"end":end}));
        write(destination,&(json!({"kind":"canon","level":"error","code":error.code(),"message":error.to_string(),"source_path":path.to_string_lossy(),"source_span":span}).to_string()+"\n"))?;
    }
    Ok(())
}
