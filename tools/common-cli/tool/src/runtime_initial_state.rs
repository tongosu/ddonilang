//! Existing CLI scalar initial-state surface, shared by real consumers.
//! Numeric admission and file access remain explicit caller-owned providers.
use serde::{Deserialize,Serialize};

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum InitialStateValue { NumberRaw(i64), Text(String), Bool(bool), None }

/// Moved existing compatibility literal parser, not the current numeric kernel.
/// The old consumer retains its own saturation accounting through `clamp`.
pub fn parse_compatibility_fixed(text:&str,clamp:impl FnOnce(i128)->i64)->Option<i64> {
    let trimmed=text.trim();if trimmed.is_empty(){return None;}
    let negative=trimmed.starts_with('-');
    let digits=trimmed.strip_prefix('-').unwrap_or(trimmed);
    let mut parts=digits.splitn(2,'.');
    let int_part=parts.next().unwrap_or("");let frac_part=parts.next().unwrap_or("");
    let int_value=int_part.parse::<i128>().ok()?;
    let mut raw=int_value.saturating_mul((1i64<<32)as i128);
    if !frac_part.is_empty(){
        let mut frac_value:i128=0;let mut denom:i128=1;
        for ch in frac_part.chars(){
            if !ch.is_ascii_digit(){return None;}
            frac_value=frac_value.saturating_mul(10).saturating_add((ch as u8-b'0')as i128);
            denom=denom.saturating_mul(10);
        }
        raw=raw.saturating_add((frac_value<<32)/denom);
    }
    Some(clamp(if negative{-raw}else{raw}))
}

pub fn normalize_key(input:&str)->String {
    let trimmed=input.trim();
    trimmed.strip_prefix("살림.").or_else(||trimmed.strip_prefix("바탕."))
        .unwrap_or(trimmed).to_string()
}

pub fn assignment_parts(text:&str)->Result<(String,&str),String> {
    let (raw_key,raw_value)=text.split_once('=').ok_or("key=value 형식이 필요합니다")?;
    let key=normalize_key(raw_key);
    if key.is_empty(){return Err("키가 비었습니다".into());}
    Ok((key,raw_value.trim()))
}

pub fn parse_value(
    text:&str,parse_fixed:impl FnOnce(&str)->Option<i64>,
    read_file:impl FnOnce(&str)->Result<String,String>,
)->Result<InitialStateValue,String> {
    if text.is_empty(){return Ok(InitialStateValue::Text(String::new()));}
    if let Some(rest)=text.strip_prefix("@file:") {
        let path=rest.trim();if path.is_empty(){return Err("파일 경로가 비었습니다".into());}
        return read_file(path).map(InitialStateValue::Text);
    }
    let text=text.trim();
    match text {
        "참"=>return Ok(InitialStateValue::Bool(true)),
        "거짓"=>return Ok(InitialStateValue::Bool(false)),
        "없음"=>return Ok(InitialStateValue::None),
        _=>{},
    }
    for quote in ['"','\''] {
        if text.len()>=2 && text.starts_with(quote) && text.ends_with(quote) {
            return unescape(&text[1..text.len()-1]).map(InitialStateValue::Text);
        }
    }
    if let Some(raw)=parse_fixed(text){return Ok(InitialStateValue::NumberRaw(raw));}
    Ok(InitialStateValue::Text(text.to_string()))
}

fn unescape(text:&str)->Result<String,String> {
    let mut out=String::with_capacity(text.len());let mut chars=text.chars();
    while let Some(ch)=chars.next(){
        if ch!='\\'{out.push(ch);continue;}
        let escape=chars.next().ok_or("문자열 이스케이프가 끝나지 않았습니다")?;
        out.push(match escape {
            'n'=>'\n','t'=>'\t','r'=>'\r','\\'=>'\\','"'=>'"','\''=>'\'',
            other=>return Err(format!("지원하지 않는 이스케이프: \\{other}")),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn original_scalar_surface_and_equals_in_text(){
        assert_eq!(assignment_parts(" 살림.값 = a=b ").unwrap(),("값".into(),"a=b"));
        assert_eq!(assignment_parts("바탕.값=1").unwrap().0,"값");
        for (text,want) in [("",InitialStateValue::Text(String::new())),("참",InitialStateValue::Bool(true)),("거짓",InitialStateValue::Bool(false)),("없음",InitialStateValue::None),("'한글\\n🙂'",InitialStateValue::Text("한글\n🙂".into())),("1",InitialStateValue::NumberRaw(1i64<<32)),("숫자아님",InitialStateValue::Text("숫자아님".into()))] {
            assert_eq!(parse_value(text,|x|(x=="1").then_some(1i64<<32),|_|panic!("no file access")).unwrap(),want);
        }
    }
    #[test] fn original_escape_and_empty_key_rejections(){
        assert_eq!(assignment_parts("=1").unwrap_err(),"키가 비었습니다");
        assert_eq!(assignment_parts("값").unwrap_err(),"key=value 형식이 필요합니다");
        assert_eq!(parse_value("\"bad\\q\"",|_|None,|_|panic!()).unwrap_err(),"지원하지 않는 이스케이프: \\q");
    }
    #[test] fn actual_file_provider_and_error_propagation(){
        assert_eq!(parse_value("@file: 실제.txt",|_|panic!(),|path|{assert_eq!(path,"실제.txt");Ok("원문\r\n".into())}).unwrap(),InitialStateValue::Text("원문\r\n".into()));
        assert_eq!(parse_value("@file:없음",|_|panic!(),|_|Err("actual read refused".into())).unwrap_err(),"actual read refused");
    }
    #[test] fn numeric_provider_boundary_is_not_reinterpreted(){
        assert_eq!(parse_value("2147483648",|_|None,|_|panic!()).unwrap(),InitialStateValue::Text("2147483648".into()));
        assert_eq!(parse_value("2147483648",|_|Some(i64::MAX),|_|panic!()).unwrap(),InitialStateValue::NumberRaw(i64::MAX));
    }
}

// Shared seed literal admission; moved from the Native Worker, not a new numeric policy.
pub fn parse_seed(text:&str)->Result<u64,String>{
    let value=text.trim();
    match value.strip_prefix("0x").or_else(||value.strip_prefix("0X")){
        Some(hex)=>u64::from_str_radix(hex,16),None=>value.parse::<u64>()
    }.map_err(|_|format!("seed 파싱 실패: {text}"))
}
