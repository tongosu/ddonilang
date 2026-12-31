//! Execution and report production for already-admitted historical diagnostics.
use std::fs;
use std::path::Path;

use crate::runtime_compatibility_number::Fixed64;
use crate::state_trace_wire::escape_json_string_contents;

#[derive(Clone, Debug)]
pub struct DiagnosticRecord {
    pub tick: u64,
    pub name: String,
    pub lhs: String,
    pub rhs: String,
    pub delta: String,
    pub threshold: String,
    pub result: String,
    pub error_code: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiagnosticOp {
    Approx,
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

impl DiagnosticOp {
    fn as_str(self) -> &'static str {
        match self {
            DiagnosticOp::Approx => "≈",
            DiagnosticOp::Eq => "=",
            DiagnosticOp::Lt => "<",
            DiagnosticOp::Le => "<=",
            DiagnosticOp::Gt => ">",
            DiagnosticOp::Ge => ">=",
        }
    }
}

#[derive(Clone, Debug)]
struct DiagnosticCondition {
    lhs_raw: String,
    rhs_raw: String,
    op: DiagnosticOp,
}

pub fn evaluate_diagnostic<E>(
    args: &str,
    tick: u64,
    resolve: impl Fn(&str) -> Result<Fixed64, E>,
    pack_error: impl Fn(String) -> E,
) -> Result<DiagnosticRecord, E> {
    let parts = split_top_level_args(args);
    if parts.is_empty() {
        return Err(pack_error("#진단 인자가 비었습니다".to_string()));
    }

    let condition = parse_diagnostic_condition(&parts[0]).map_err(&pack_error)?;
    let mut threshold: Option<Fixed64> = None;
    let mut custom_name: Option<String> = None;
    let mut error_code_override: Option<String> = None;

    for part in parts.iter().skip(1) {
        let Some((raw_key, raw_value)) = split_option_pair(part) else {
            continue;
        };
        let key = raw_key.trim();
        let value = raw_value.trim();
        match key {
            "허용오차" | "threshold" => {
                let Some(parsed) = Fixed64::parse_literal(value) else {
                    return Err(pack_error(format!("#진단 허용오차 파싱 실패: {}", value)));
                };
                threshold = Some(parsed);
            }
            "이름" | "name" => {
                custom_name = Some(parse_string_option(value));
            }
            "오류코드" | "error_code" => {
                let parsed = parse_string_option(value);
                if !is_supported_diagnostic_error_code(&parsed) {
                    return Err(pack_error(format!(
                            "#진단 오류코드는 E_ECO_DIVERGENCE_DETECTED 또는 E_SFC_IDENTITY_VIOLATION만 허용됩니다: {}",
                            parsed
                    )));
                }
                error_code_override = Some(parsed);
            }
            _ => {}
        }
    }

    let threshold = match condition.op {
        DiagnosticOp::Approx => threshold.unwrap_or(Fixed64::zero()),
        DiagnosticOp::Eq => threshold.unwrap_or(Fixed64::zero()),
        _ => threshold.unwrap_or(Fixed64::zero()),
    };
    let lhs = resolve(&condition.lhs_raw)?;
    let rhs = resolve(&condition.rhs_raw)?;
    let delta = fixed64_abs(lhs.saturating_sub(rhs));
    let passed = match condition.op {
        DiagnosticOp::Approx => delta.raw() <= threshold.raw(),
        DiagnosticOp::Eq => delta.raw() <= threshold.raw(),
        DiagnosticOp::Lt => lhs.raw() < rhs.raw(),
        DiagnosticOp::Le => lhs.raw() <= rhs.raw(),
        DiagnosticOp::Gt => lhs.raw() > rhs.raw(),
        DiagnosticOp::Ge => lhs.raw() >= rhs.raw(),
    };
    let name = custom_name.unwrap_or_else(|| {
        format!(
            "{} {} {}",
            condition.lhs_raw,
            condition.op.as_str(),
            condition.rhs_raw
        )
    });
    let failure_code = if passed {
        None
    } else {
        Some(infer_diagnostic_failure_code(
            error_code_override.as_deref(),
            &name,
            &condition,
        ))
    };

    Ok(DiagnosticRecord {
        tick,
        name,
        lhs: lhs.format(),
        rhs: rhs.format(),
        delta: delta.format(),
        threshold: threshold.format(),
        result: if passed {
            "수렴".to_string()
        } else {
            "발산".to_string()
        },
        error_code: failure_code,
    })
}

pub fn parse_pragma_invocation(name: &str, args: &str) -> (String, String) {
    let trimmed_name = name.trim();
    let trimmed_args = args.trim();
    if !trimmed_args.is_empty() {
        return (
            trimmed_name.to_string(),
            trim_outer_parens(trimmed_args).to_string(),
        );
    }
    if let Some(open) = trimmed_name.find('(') {
        if trimmed_name.ends_with(')') && open < trimmed_name.len() - 1 {
            let head = trimmed_name[..open].trim();
            let body = &trimmed_name[open + 1..trimmed_name.len() - 1];
            return (head.to_string(), body.trim().to_string());
        }
    }
    (trimmed_name.to_string(), trimmed_args.to_string())
}

fn trim_outer_parens(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.starts_with('(') && trimmed.ends_with(')') && trimmed.len() >= 2 {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn split_top_level_args(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut in_quote = false;
    let mut escaped = false;
    let chars: Vec<char> = text.chars().collect();
    for (idx, ch) in chars.iter().enumerate() {
        if in_quote {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '"' => in_quote = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => in_quote = true,
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            ',' if depth == 0 => {
                let part: String = chars[start..idx].iter().collect();
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed.to_string());
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < chars.len() {
        let part: String = chars[start..].iter().collect();
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            parts.push(trimmed.to_string());
        }
    }
    parts
}

fn split_option_pair(text: &str) -> Option<(&str, &str)> {
    let mut in_quote = false;
    let mut escaped = false;
    for (idx, ch) in text.char_indices() {
        if in_quote {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                '"' => in_quote = false,
                _ => {}
            }
            continue;
        }
        if ch == '"' {
            in_quote = true;
            continue;
        }
        if ch == '=' {
            return Some((&text[..idx], &text[idx + 1..]));
        }
    }
    None
}

fn parse_string_option(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        return trimmed[1..trimmed.len() - 1].replace("\\\"", "\"");
    }
    trimmed.to_string()
}

fn parse_diagnostic_condition(
    text: &str,
) -> Result<DiagnosticCondition, String> {
    let trimmed = text.trim();
    let operators = [
        ("≈", DiagnosticOp::Approx),
        ("<=", DiagnosticOp::Le),
        (">=", DiagnosticOp::Ge),
        ("=", DiagnosticOp::Eq),
        ("<", DiagnosticOp::Lt),
        (">", DiagnosticOp::Gt),
    ];
    for (token, op) in operators {
        if let Some((lhs, rhs)) = trimmed.split_once(token) {
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            if lhs.is_empty() || rhs.is_empty() {
                break;
            }
            return Ok(DiagnosticCondition {
                lhs_raw: lhs.to_string(),
                rhs_raw: rhs.to_string(),
                op,
            });
        }
    }
    Err(format!("#진단 조건 해석 실패: {}", text))
}

fn infer_diagnostic_failure_code(
    override_code: Option<&str>,
    name: &str,
    condition: &DiagnosticCondition,
) -> String {
    if let Some(code) = override_code {
        let trimmed = code.trim();
        if is_supported_diagnostic_error_code(trimmed) {
            return trimmed.to_string();
        }
    }
    if matches!(condition.op, DiagnosticOp::Eq) && is_sfc_condition(name, condition) {
        "E_SFC_IDENTITY_VIOLATION".to_string()
    } else {
        "E_ECO_DIVERGENCE_DETECTED".to_string()
    }
}

fn is_sfc_condition(name: &str, condition: &DiagnosticCondition) -> bool {
    let upper_name = name.to_ascii_uppercase();
    if upper_name.contains("SFC") {
        return true;
    }
    let lhs = condition.lhs_raw.as_str();
    let rhs = condition.rhs_raw.as_str();
    (lhs.contains("총수입") && rhs.contains("총지출"))
        || (lhs.contains("총지출") && rhs.contains("총수입"))
}

fn fixed64_abs(value: Fixed64) -> Fixed64 {
    if value.raw() < 0 {
        Fixed64::from_raw(value.raw().saturating_neg())
    } else {
        value
    }
}

fn is_supported_diagnostic_error_code(code: &str) -> bool {
    matches!(
        code.trim(),
        "E_ECO_DIVERGENCE_DETECTED" | "E_SFC_IDENTITY_VIOLATION"
    )
}

pub fn write_diagnostic_report(
    path: &Path,
    seed: u64,
    tick: u64,
    diagnostics: &[DiagnosticRecord],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut out = String::new();
    out.push_str("{\"schema\":\"ddn.diagnostic_report.v0\",\"seed\":");
    out.push_str(&seed.to_string());
    out.push_str(",\"tick\":");
    out.push_str(&tick.to_string());
    out.push_str(",\"diagnostics\":[");
    for (idx, diag) in diagnostics.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_str("\"tick\":");
        out.push_str(&diag.tick.to_string());
        out.push(',');
        out.push_str("\"name\":\"");
        out.push_str(&escape_json_string_contents(&diag.name));
        out.push_str("\",\"lhs\":");
        out.push_str(&diag.lhs);
        out.push_str(",\"rhs\":");
        out.push_str(&diag.rhs);
        out.push_str(",\"delta\":");
        out.push_str(&diag.delta);
        out.push_str(",\"threshold\":");
        out.push_str(&diag.threshold);
        out.push_str(",\"result\":\"");
        out.push_str(&escape_json_string_contents(&diag.result));
        out.push('"');
        if let Some(error_code) = diag.error_code.as_ref() {
            out.push_str(",\"error_code\":\"");
            out.push_str(&escape_json_string_contents(error_code));
            out.push('"');
        }
        out.push('}');
    }
    out.push_str("]}\n");
    fs::write(path, out).map_err(|e| e.to_string())
}

