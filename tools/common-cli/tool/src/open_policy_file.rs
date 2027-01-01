//! Policy file discovery and validation shared by Native command entry points.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use serde_json::Value as JsonValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    Deny,
    Record,
    Replay,
}

#[derive(Clone, Debug)]
pub struct OpenPolicy {
    default_mode: OpenMode,
    allow: BTreeMap<String, ()>,
    deny: BTreeMap<String, ()>,
}

impl OpenPolicy {
    pub fn new(default_mode: OpenMode, allow: Vec<String>, deny: Vec<String>) -> Self {
        Self {
            default_mode,
            allow: allow
                .into_iter()
                .map(|item| (item, ()))
                .collect::<BTreeMap<_, _>>(),
            deny: deny
                .into_iter()
                .map(|item| (item, ()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    pub fn default_mode(&self) -> OpenMode {
        self.default_mode
    }

    pub fn allows(&self, open_kind: &str) -> bool {
        if self.deny.contains_key(open_kind) {
            return false;
        }
        self.allow.contains_key(open_kind)
    }
}

pub fn normalize_open_kind(text: &str) -> Option<&'static str> {
    let collapsed: String = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    match collapsed.as_str() {
        "시각" => Some("clock"),
        "파일읽기" | "파일_읽기" | "파일" => Some("file_read"),
        "입력" | "사용자입력" | "키보드입력" => Some("input"),
        "난수" | "랜덤" => Some("rand"),
        "네트워크" => Some("net"),
        "호스트FFI" | "호스트_FFI" => Some("ffi"),
        "풀이" | "해찾기" => Some("solver"),
        _ => {
            let lower = collapsed.to_ascii_lowercase();
            match lower.as_str() {
                "clock" => Some("clock"),
                "file_read" | "file" => Some("file_read"),
                "input" | "user_input" | "keyboard_input" => Some("input"),
                "rand" | "random" => Some("rand"),
                "net" | "network" => Some("net"),
                "ffi" | "host_ffi" | "hostffi" => Some("ffi"),
                "solver" => Some("solver"),
                "gpu" => Some("gpu"),
                _ => None,
            }
        }
    }
}

pub fn load_open_policy(input_path: &Path) -> Result<Option<OpenPolicy>, String> {
    let policy_path = find_open_policy_path(input_path)?;
    let Some(policy_path) = policy_path else {
        return Ok(None);
    };
    let text = fs::read_to_string(&policy_path)
        .map_err(|e| format!("open.policy 읽기 실패: {} ({})", policy_path.display(), e))?;
    let policy = if policy_path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
    {
        parse_open_policy_json(&text, &policy_path)?
    } else {
        parse_open_policy_toml(&text, &policy_path)?
    };
    Ok(Some(policy))
}

fn find_open_policy_path(input_path: &Path) -> Result<Option<PathBuf>, String> {
    let start_dir = input_path
        .parent()
        .map(|dir| dir.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let root_dir = find_project_root(&start_dir);
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut dir = Some(start_dir.as_path());
    while let Some(current) = dir {
        for name in ["open.policy.toml", "open.policy.json"] {
            let candidate = current.join(name);
            if !candidate.exists() {
                continue;
            }
            let key = candidate.to_string_lossy().to_string();
            if seen.insert(key) {
                candidates.push(candidate);
            }
        }
        if current == root_dir.as_path() {
            break;
        }
        dir = current.parent();
    }
    if candidates.len() > 1 {
        let mut list = candidates
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>();
        list.sort();
        return Err(format!(
            "open.policy 파일이 여러 개입니다: {}",
            list.join(", ")
        ));
    }
    Ok(candidates.pop())
}

pub fn find_project_root(start_dir: &Path) -> PathBuf {
    let mut dir = start_dir;
    loop {
        if dir.join("ddn.project.json").exists() {
            return dir.to_path_buf();
        }
        let Some(parent) = dir.parent() else {
            break;
        };
        dir = parent;
    }
    start_dir
        .ancestors()
        .last()
        .unwrap_or(start_dir)
        .to_path_buf()
}

fn parse_open_policy_json(text: &str, path: &Path) -> Result<OpenPolicy, String> {
    let value: JsonValue = serde_json::from_str(text)
        .map_err(|e| format!("open.policy JSON 파싱 실패: {} ({})", path.display(), e))?;
    let obj = value
        .as_object()
        .ok_or_else(|| format!("open.policy JSON은 객체여야 합니다: {}", path.display()))?;
    let default_value = obj
        .get("default")
        .and_then(|value| value.as_str())
        .ok_or_else(|| format!("open.policy default 누락: {}", path.display()))?;
    let default_mode = parse_open_mode_value(default_value)
        .map_err(|message| format!("open.policy default 오류: {} ({})", message, path.display()))?;
    let allow_value = obj
        .get("allow")
        .ok_or_else(|| format!("open.policy allow 누락: {}", path.display()))?;
    let allow_raw = parse_json_string_array(allow_value, "allow")?;
    let allow = normalize_open_kind_list("allow", allow_raw)?;
    let deny_raw = match obj.get("deny") {
        Some(value) => parse_json_string_array(value, "deny")?,
        None => Vec::new(),
    };
    let deny = normalize_open_kind_list("deny", deny_raw)?;
    ensure_open_policy_no_conflict(&allow, &deny, path)?;
    Ok(OpenPolicy::new(default_mode, allow, deny))
}

fn parse_json_string_array(value: &JsonValue, label: &str) -> Result<Vec<String>, String> {
    let Some(array) = value.as_array() else {
        return Err(format!("open.policy {}{particle} 배열이어야 합니다", label, particle = ddonirang_lang::name_particle(&label, "는")));
    };
    let mut out = Vec::new();
    for item in array {
        let Some(text) = item.as_str() else {
            return Err(format!("open.policy {} 항목은 문자열이어야 합니다", label));
        };
        out.push(text.to_string());
    }
    Ok(out)
}

fn parse_open_policy_toml(text: &str, path: &Path) -> Result<OpenPolicy, String> {
    let mut default_value: Option<String> = None;
    let mut allow_raw: Option<Vec<String>> = None;
    let mut deny_raw: Option<Vec<String>> = None;
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim_start_matches('\u{feff}');
        let trimmed = strip_toml_comment(trimmed).trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            return Err(format!(
                "open.policy TOML 파싱 실패: {}:{}",
                path.display(),
                idx + 1
            ));
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "default" => {
                let parsed = parse_toml_string(value).map_err(|message| {
                    format!(
                        "open.policy TOML default 오류: {} ({}:{})",
                        message,
                        path.display(),
                        idx + 1
                    )
                })?;
                default_value = Some(parsed);
            }
            "allow" => {
                let parsed = parse_toml_string_array(value).map_err(|message| {
                    format!(
                        "open.policy TOML allow 오류: {} ({}:{})",
                        message,
                        path.display(),
                        idx + 1
                    )
                })?;
                allow_raw = Some(parsed);
            }
            "deny" => {
                let parsed = parse_toml_string_array(value).map_err(|message| {
                    format!(
                        "open.policy TOML deny 오류: {} ({}:{})",
                        message,
                        path.display(),
                        idx + 1
                    )
                })?;
                deny_raw = Some(parsed);
            }
            _ => {}
        }
    }
    let default_value =
        default_value.ok_or_else(|| format!("open.policy default 누락: {}", path.display()))?;
    let default_mode = parse_open_mode_value(&default_value)
        .map_err(|message| format!("open.policy default 오류: {} ({})", message, path.display()))?;
    let allow_raw =
        allow_raw.ok_or_else(|| format!("open.policy allow 누락: {}", path.display()))?;
    let allow = normalize_open_kind_list("allow", allow_raw)?;
    let deny = normalize_open_kind_list("deny", deny_raw.unwrap_or_default())?;
    ensure_open_policy_no_conflict(&allow, &deny, path)?;
    Ok(OpenPolicy::new(default_mode, allow, deny))
}

fn parse_open_mode_value(value: &str) -> Result<OpenMode, String> {
    match value.trim() {
        "deny" => Ok(OpenMode::Deny),
        "record" => Ok(OpenMode::Record),
        "replay" => Ok(OpenMode::Replay),
        other => Err(format!("알 수 없는 mode: {}", other)),
    }
}

fn normalize_open_kind_list(label: &str, items: Vec<String>) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let Some(kind) = normalize_open_kind(&item) else {
            return Err(format!(
                "open.policy {} 알 수 없는 open_kind: {}",
                label, item
            ));
        };
        if !out.iter().any(|entry| entry == kind) {
            out.push(kind.to_string());
        }
    }
    Ok(out)
}

fn ensure_open_policy_no_conflict(
    allow: &[String],
    deny: &[String],
    path: &Path,
) -> Result<(), String> {
    if allow.is_empty() || deny.is_empty() {
        return Ok(());
    }
    let allow_set: std::collections::BTreeSet<&str> =
        allow.iter().map(|item| item.as_str()).collect();
    let deny_set: std::collections::BTreeSet<&str> =
        deny.iter().map(|item| item.as_str()).collect();
    if let Some(kind) = allow_set.intersection(&deny_set).next() {
        return Err(format!(
            "open.policy allow/deny 충돌: {} ({})",
            kind,
            path.display()
        ));
    }
    Ok(())
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_string = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_string = !in_string,
            '#' if !in_string => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_toml_string(value: &str) -> Result<String, String> {
    let value = value.trim();
    let Some(value) = value.strip_prefix('"') else {
        return Err("문자열은 \"...\" 형식이어야 합니다".to_string());
    };
    let Some(value) = value.strip_suffix('"') else {
        return Err("문자열은 \"...\" 형식이어야 합니다".to_string());
    };
    Ok(value.to_string())
}

fn parse_toml_string_array(value: &str) -> Result<Vec<String>, String> {
    let value = value.trim();
    if !value.starts_with('[') || !value.ends_with(']') {
        return Err("배열은 [\"...\"] 형식이어야 합니다".to_string());
    }
    let inner = &value[1..value.len() - 1];
    let inner = inner.trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in inner.split(',') {
        let item = parse_toml_string(part.trim())?;
        out.push(item);
    }
    Ok(out)
}

