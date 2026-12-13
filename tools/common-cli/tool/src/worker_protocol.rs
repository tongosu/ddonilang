// Existing native CLI Worker framing and JSON-RPC; no language evaluation.
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};

pub fn jsonrpc_result(id: Value, result: Value) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("jsonrpc".to_string(), Value::String("2.0".to_string()));
    obj.insert("id".to_string(), id);
    obj.insert("result".to_string(), result);
    Value::Object(obj)
}

pub fn jsonrpc_error(id: Value, code: i64, message: &str) -> Value {
    let mut err = serde_json::Map::new();
    err.insert("code".to_string(), Value::Number(code.into()));
    err.insert("message".to_string(), Value::String(message.to_string()));
    let mut obj = serde_json::Map::new();
    obj.insert("jsonrpc".to_string(), Value::String("2.0".to_string()));
    obj.insert("id".to_string(), id);
    obj.insert("error".to_string(), Value::Object(err));
    Value::Object(obj)
}

pub fn read_frame(reader: &mut BufReader<impl Read>) -> Result<Option<Vec<u8>>, String> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if bytes == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(|ch| ch == '\r' || ch == '\n');
        if trimmed.is_empty() {
            break;
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("content-length:") {
            let value = rest
                .trim()
                .parse::<usize>()
                .map_err(|_| "content-length 값이 숫자가 아닙니다".to_string())?;
            content_length = Some(value);
        }
    }
    let length = content_length.ok_or_else(|| "content-length 헤더가 없습니다".to_string())?;
    let mut buf = vec![0u8; length];
    reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
    Ok(Some(buf))
}

pub fn write_frame(writer: &mut impl Write, value: &Value) -> Result<(), String> {
    let json = detjson_string(value);
    let header = format!("Content-Length: {}\r\n\r\n", json.as_bytes().len());
    writer
        .write_all(header.as_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(json.as_bytes())
        .map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn detjson_string(value: &Value) -> String {
    let ordered = order_value(value);
    serde_json::to_string(&ordered).unwrap_or_else(|_| "{}".to_string())
}

fn order_value(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(order_value).collect()),
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort();
            let mut ordered = serde_json::Map::new();
            for key in keys {
                if let Some(value) = map.get(key) {
                    ordered.insert(key.to_string(), order_value(value));
                }
            }
            Value::Object(ordered)
        }
        _ => value.clone(),
    }
}
