//! Historical open.log admission and payload digest, without provider dispatch.

use serde_json::Value as JsonValue;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::env;

pub fn replay_payload_hash(value: &JsonValue) -> Result<String, serde_json::Error> {
    let text = serde_json::to_string(value)?;
    let digest = Sha256::digest(text.as_bytes());
    Ok(format!("sha256:{digest:x}"))
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct OpenKey {
    pub open_kind: String,
    pub site_id: String,
    pub key: String,
}

#[derive(Clone, Debug)]
pub struct OpenValue {
    pub value: JsonValue,
    pub detjson_hash: String,
}

#[derive(Debug)]
pub enum ReplayLookupError {
    Missing,
    Invalid(serde_json::Error),
    Tamper { expected: String, actual: String },
}

pub fn take_replay_value(
    replay: &mut BTreeMap<OpenKey, VecDeque<OpenValue>>,
    open_kind: &str,
    site_id: &str,
    key: &str,
) -> Result<OpenValue, ReplayLookupError> {
    let lookup = OpenKey {
        open_kind: open_kind.to_string(),
        site_id: site_id.to_string(),
        key: key.to_string(),
    };
    let queue = replay.get_mut(&lookup).ok_or(ReplayLookupError::Missing)?;
    let value = queue.pop_front().ok_or(ReplayLookupError::Missing)?;
    let actual = replay_payload_hash(&value.value).map_err(ReplayLookupError::Invalid)?;
    if actual != value.detjson_hash {
        return Err(ReplayLookupError::Tamper {
            expected: value.detjson_hash,
            actual,
        });
    }
    Ok(value)
}

#[derive(Clone, Debug)]
pub enum OpenLogError {
    Missing { message: String },
    Parse { message: String },
}

impl OpenLogError {
    pub fn code(&self) -> &'static str {
        match self {
            OpenLogError::Missing { .. } => "E_OPEN_LOG_MISSING",
            OpenLogError::Parse { .. } => "E_OPEN_LOG_PARSE",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            OpenLogError::Missing { message } => message,
            OpenLogError::Parse { message } => message,
        }
    }
}

pub fn load_replay_log(path: &Path) -> Result<BTreeMap<OpenKey, VecDeque<OpenValue>>, OpenLogError> {
    let file = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            OpenLogError::Missing {
                message: format!("open.log 없음: {}", path.display()),
            }
        } else {
            OpenLogError::Parse {
                message: format!("open.log 읽기 실패: {} ({})", path.display(), e),
            }
        }
    })?;
    let reader = BufReader::new(file);
    let mut map: BTreeMap<OpenKey, VecDeque<OpenValue>> = BTreeMap::new();
    for (idx, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| OpenLogError::Parse {
            message: format!("open.log 읽기 실패: {}", e),
        })?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let value: JsonValue = serde_json::from_str(trimmed).map_err(|e| OpenLogError::Parse {
            message: format!("open.log 파싱 실패 {}:{} ({})", path.display(), idx + 1, e),
        })?;
        let event_kind = value
            .get("event_kind")
            .and_then(|v| v.as_str())
            .ok_or_else(|| OpenLogError::Parse {
                message: format!("open.log event_kind 누락: {}:{}", path.display(), idx + 1),
            })?;
        if event_kind != "open" {
            continue;
        }
        let open_kind = value
            .get("open_kind")
            .and_then(|v| v.as_str())
            .ok_or_else(|| OpenLogError::Parse {
                message: format!("open.log open_kind 누락: {}:{}", path.display(), idx + 1),
            })?;
        let site_id = value
            .get("site_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| OpenLogError::Parse {
                message: format!("open.log site_id 누락: {}:{}", path.display(), idx + 1),
            })?;
        let key = value
            .get("key")
            .and_then(|v| v.as_str())
            .ok_or_else(|| OpenLogError::Parse {
                message: format!("open.log key 누락: {}:{}", path.display(), idx + 1),
            })?;
        let detjson_hash = value
            .get("detjson_hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| OpenLogError::Parse {
                message: format!("open.log detjson_hash 누락: {}:{}", path.display(), idx + 1),
            })?;
        let payload = value.get("value").ok_or_else(|| OpenLogError::Parse {
            message: format!("open.log value 누락: {}:{}", path.display(), idx + 1),
        })?;
        let key = if open_kind == "file_read" {
            normalize_open_key(key)
        } else {
            key.to_string()
        };
        let open_key = OpenKey {
            open_kind: open_kind.to_string(),
            site_id: site_id.to_string(),
            key,
        };
        let entry = OpenValue {
            value: payload.clone(),
            detjson_hash: detjson_hash.to_string(),
        };
        map.entry(open_key).or_default().push_back(entry);
    }
    Ok(map)
}

fn normalize_open_key(path: &str) -> String {
    let (key, _) = normalize_open_path(path);
    key
}

pub fn normalize_open_path(path: &str) -> (String, PathBuf) {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let input = Path::new(path);
    let abs = if input.is_absolute() {
        input.to_path_buf()
    } else {
        cwd.join(input)
    };
    let abs = normalize_path(&abs);
    let mut key = if let Ok(rel) = abs.strip_prefix(&cwd) {
        path_to_slash(rel)
    } else if let Some(rel) = strip_prefix_case_insensitive(&abs, &cwd) {
        rel
    } else {
        path_to_slash(&abs)
    };
    key = trim_dot_slash(&key);
    if cfg!(windows) {
        key = key.to_ascii_lowercase();
    }
    (key, abs)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut prefix: Option<std::ffi::OsString> = None;
    let mut has_root = false;
    let mut stack: Vec<std::ffi::OsString> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(prefix_component) => {
                prefix = Some(prefix_component.as_os_str().to_os_string());
            }
            Component::RootDir => {
                has_root = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if !stack.is_empty() {
                    stack.pop();
                }
            }
            Component::Normal(value) => {
                stack.push(value.to_os_string());
            }
        }
    }
    let mut out = PathBuf::new();
    if let Some(prefix) = prefix {
        out.push(prefix);
    }
    if has_root {
        out.push(Path::new(std::path::MAIN_SEPARATOR_STR));
    }
    for part in stack {
        out.push(part);
    }
    out
}


fn path_to_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn trim_dot_slash(path: &str) -> String {
    path.strip_prefix("./").unwrap_or(path).to_string()
}

fn strip_prefix_case_insensitive(path: &Path, base: &Path) -> Option<String> {
    let path_str = path_to_slash(path);
    let base_str = path_to_slash(base);
    let path_lower = path_str.to_ascii_lowercase();
    let base_lower = base_str.to_ascii_lowercase();
    let prefix = if base_lower.ends_with('/') {
        base_lower.clone()
    } else {
        format!("{}/", base_lower)
    };
    if path_lower.starts_with(&prefix) {
        let rel = &path_str[prefix.len()..];
        Some(trim_dot_slash(rel))
    } else {
        None
    }
}
