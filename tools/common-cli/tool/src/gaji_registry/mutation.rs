use std::fs;
use std::io::{Cursor, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Subcommand;
use serde_json::{json, Value};
use zip::write::FileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use super::query::compare_versions_desc;
use super::{build_diag, index_entry_json, load_entries_and_meta, sha256_hex_prefixed, RegistryEntry, SnapshotMeta};

#[derive(Subcommand, Debug)]
pub enum RegistryMutationCommands {
    Publish {
        #[arg(long)]
        index: std::path::PathBuf,
        #[arg(long = "audit-log")]
        audit_log: Option<String>,
        #[arg(long = "auth-policy")]
        auth_policy: Option<std::path::PathBuf>,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        version: String,
        #[arg(long = "archive-sha256", default_value = "")]
        archive_sha256: String,
        #[arg(long = "package-dir")]
        package_dir: Option<std::path::PathBuf>,
        #[arg(long = "archive-out")]
        archive_out: Option<std::path::PathBuf>,
        #[arg(long)]
        contract: Option<String>,
        #[arg(long = "detmath-seal-hash")]
        detmath_seal_hash: Option<String>,
        #[arg(long = "min-runtime")]
        min_runtime: Option<String>,
        #[arg(long = "download-url")]
        download_url: Option<String>,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        token: String,
        #[arg(long)]
        role: String,
        #[arg(long = "at")]
        at: Option<String>,
    },
    Yank {
        #[arg(long)]
        index: std::path::PathBuf,
        #[arg(long = "audit-log")]
        audit_log: Option<String>,
        #[arg(long = "auth-policy")]
        auth_policy: Option<std::path::PathBuf>,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        version: String,
        #[arg(long = "reason-code")]
        reason_code: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        token: String,
        #[arg(long)]
        role: String,
        #[arg(long = "at")]
        at: Option<String>,
    },
}

impl RegistryMutationCommands {
    pub fn run(self) -> Result<(), String> {
        match self {
            Self::Publish {
                index,
                audit_log,
                auth_policy,
                scope,
                name,
                version,
                archive_sha256,
                package_dir,
                archive_out,
                contract,
                detmath_seal_hash,
                min_runtime,
                download_url,
                summary,
                token,
                role,
                at,
            } => {
                let options = PublishOptions {
                    audit_log,
                    scope,
                    name,
                    version,
                    archive_sha256,
                    contract,
                    detmath_seal_hash,
                    min_runtime,
                    download_url,
                    summary,
                    token,
                    role,
                    at,
                };
                run_publish_resolved(
                    &index,
                    &options,
                    auth_policy.as_deref(),
                    package_dir.as_deref(),
                    archive_out.as_deref(),
                )
            }
            Self::Yank {
                index,
                audit_log,
                auth_policy,
                scope,
                name,
                version,
                reason_code,
                note,
                token,
                role,
                at,
            } => {
                let options = YankOptions {
                    audit_log,
                    scope,
                    name,
                    version,
                    reason_code,
                    note,
                    token,
                    role,
                    at,
                };
                run_yank_with_auth_policy(&index, &options, auth_policy.as_deref())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct PublishOptions {
    pub audit_log: Option<String>,
    pub scope: String,
    pub name: String,
    pub version: String,
    pub archive_sha256: String,
    pub contract: Option<String>,
    pub detmath_seal_hash: Option<String>,
    pub min_runtime: Option<String>,
    pub download_url: Option<String>,
    pub summary: Option<String>,
    pub token: String,
    pub role: String,
    pub at: Option<String>,
}

#[derive(Clone, Debug)]
pub struct YankOptions {
    pub audit_log: Option<String>,
    pub scope: String,
    pub name: String,
    pub version: String,
    pub reason_code: String,
    pub note: Option<String>,
    pub token: String,
    pub role: String,
    pub at: Option<String>,
}

pub fn run_publish(index_path: &Path, options: &PublishOptions) -> Result<(), String> {
    run_publish_with_auth_policy(index_path, options, None)
}

pub fn run_publish_with_auth_policy(
    index_path: &Path,
    options: &PublishOptions,
    auth_policy: Option<&Path>,
) -> Result<(), String> {
    run_publish_resolved(index_path, options, auth_policy, None, None)
}

fn run_publish_resolved(
    index_path: &Path,
    options: &PublishOptions,
    auth_policy: Option<&Path>,
    package_dir: Option<&Path>,
    archive_out: Option<&Path>,
) -> Result<(), String> {
    let package_id = format!("{}/{}@{}", options.scope, options.name, options.version);
    if let Some(path) = auth_policy {
        if let Err(err) = validate_auth_policy(path, &options.token, &options.role, &options.scope)
        {
            append_audit(
                index_path,
                options.audit_log.as_deref(),
                "publish",
                &package_id,
                &options.role,
                &options.token,
                false,
                Some(error_code_from(&err)),
                options.at.as_deref(),
            )?;
            return Err(err);
        }
    }
    if let Err(err) = ensure_role(
        &options.token,
        &options.role,
        &["publisher", "scope_admin", "registry_admin"],
    ) {
        append_audit(
            index_path,
            options.audit_log.as_deref(),
            "publish",
            &package_id,
            &options.role,
            &options.token,
            false,
            Some(error_code_from(&err)),
            options.at.as_deref(),
        )?;
        return Err(err);
    }
    let (mut entries, mut meta) = if index_path.exists() {
        load_entries_and_meta(index_path)?
    } else {
        (Vec::new(), SnapshotMeta::default())
    };
    if entries
        .iter()
        .any(|e| e.scope == options.scope && e.name == options.name && e.version == options.version)
    {
        append_audit(
            index_path,
            options.audit_log.as_deref(),
            "publish",
            &format!("{}/{}@{}", options.scope, options.name, options.version),
            &options.role,
            &options.token,
            false,
            Some("E_REG_IMMUTABLE_EXISTS"),
            options.at.as_deref(),
        )?;
        return Err(build_diag(
            "E_REG_IMMUTABLE_EXISTS",
            &format!(
                "scope={} name={} version={}",
                options.scope, options.name, options.version
            ),
            None,
            Some("기존 버전을 수정하지 말고 새 버전을 발행하세요.".to_string()),
        ));
    }
    let mut archive_sha256 = options.archive_sha256.clone();
    let mut download_url = options.download_url.clone();
    let mut archive_path = None;
    if let Some(package_dir) = package_dir {
        let out = archive_out
            .map(Path::to_path_buf)
            .unwrap_or_else(|| default_publish_archive_path(index_path, options));
        let bytes = build_package_archive_bytes(package_dir)?;
        archive_sha256 = sha256_hex_prefixed(&bytes);
        if download_url.is_none() {
            download_url = Some(download_url_for_archive(index_path, &out));
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                build_diag(
                    "E_REG_PUBLISH_ARCHIVE_WRITE",
                    &format!("path={} {}", out.display(), e),
                    None,
                    Some("archive-out parent 경로/권한을 확인하세요.".to_string()),
                )
            })?;
        }
        fs::write(&out, &bytes).map_err(|e| {
            build_diag(
                "E_REG_PUBLISH_ARCHIVE_WRITE",
                &format!("path={} {}", out.display(), e),
                None,
                Some("archive-out 파일 경로/권한을 확인하세요.".to_string()),
            )
        })?;
        archive_path = Some(out);
    } else if archive_sha256.trim().is_empty() {
        append_audit(
            index_path,
            options.audit_log.as_deref(),
            "publish",
            &package_id,
            &options.role,
            &options.token,
            false,
            Some("E_REG_ARCHIVE_SHA256_REQUIRED"),
            options.at.as_deref(),
        )?;
        return Err(build_diag(
            "E_REG_ARCHIVE_SHA256_REQUIRED",
            &format!(
                "scope={} name={} version={}",
                options.scope, options.name, options.version
            ),
            None,
            Some("--archive-sha256 또는 --package-dir를 지정하세요.".to_string()),
        ));
    }
    entries.push(RegistryEntry {
        scope: options.scope.clone(),
        name: options.name.clone(),
        version: options.version.clone(),
        archive_sha256: Some(archive_sha256.clone()),
        contract: options.contract.clone(),
        detmath_seal_hash: options.detmath_seal_hash.clone(),
        min_runtime: options.min_runtime.clone(),
        dependencies: Some(json!({})),
        download_url: download_url.clone(),
        published_at: Some(now_or(options.at.as_deref())),
        summary: options.summary.clone(),
        yanked: false,
        yanked_at: None,
        yank_reason_code: None,
        yank_note: None,
    });
    meta.snapshot_id = Some(now_or(options.at.as_deref()));
    meta.index_root_hash = None;
    write_snapshot_with_meta(index_path, &entries, &meta)?;
    append_audit(
        index_path,
        options.audit_log.as_deref(),
        "publish",
        &format!("{}/{}@{}", options.scope, options.name, options.version),
        &options.role,
        &options.token,
        true,
        None,
        options.at.as_deref(),
    )?;
    println!(
        "registry_publish_ok={}/{}@{}",
        options.scope, options.name, options.version
    );
    if let Some(path) = archive_path.as_deref() {
        println!("registry_publish_archive_out={}", path.display());
        println!("registry_publish_archive_sha256={}", archive_sha256);
        if let Some(url) = download_url.as_deref() {
            println!("registry_publish_download_url={}", url);
        }
    }
    Ok(())
}

pub fn run_yank(index_path: &Path, options: &YankOptions) -> Result<(), String> {
    run_yank_with_auth_policy(index_path, options, None)
}

pub fn run_yank_with_auth_policy(
    index_path: &Path,
    options: &YankOptions,
    auth_policy: Option<&Path>,
) -> Result<(), String> {
    let package_id = format!("{}/{}@{}", options.scope, options.name, options.version);
    if let Some(path) = auth_policy {
        if let Err(err) = validate_auth_policy(path, &options.token, &options.role, &options.scope)
        {
            append_audit(
                index_path,
                options.audit_log.as_deref(),
                "yank",
                &package_id,
                &options.role,
                &options.token,
                false,
                Some(error_code_from(&err)),
                options.at.as_deref(),
            )?;
            return Err(err);
        }
    }
    if let Err(err) = ensure_role(
        &options.token,
        &options.role,
        &["scope_admin", "registry_admin"],
    ) {
        append_audit(
            index_path,
            options.audit_log.as_deref(),
            "yank",
            &package_id,
            &options.role,
            &options.token,
            false,
            Some(error_code_from(&err)),
            options.at.as_deref(),
        )?;
        return Err(err);
    }
    let (mut entries, mut meta) = load_entries_and_meta(index_path)?;
    let mut found = false;
    for entry in &mut entries {
        if entry.scope == options.scope
            && entry.name == options.name
            && entry.version == options.version
        {
            entry.yanked = true;
            entry.yanked_at = Some(now_or(options.at.as_deref()));
            entry.yank_reason_code = Some(options.reason_code.clone());
            entry.yank_note = options.note.clone();
            found = true;
            break;
        }
    }
    if !found {
        append_audit(
            index_path,
            options.audit_log.as_deref(),
            "yank",
            &format!("{}/{}@{}", options.scope, options.name, options.version),
            &options.role,
            &options.token,
            false,
            Some("E_REG_INDEX_NOT_FOUND"),
            options.at.as_deref(),
        )?;
        return Err(build_diag(
            "E_REG_INDEX_NOT_FOUND",
            &format!(
                "scope={} name={} version={}",
                options.scope, options.name, options.version
            ),
            None,
            Some("yank 대상 scope/name/version이 인덱스에 있는지 확인하세요.".to_string()),
        ));
    }
    meta.snapshot_id = Some(now_or(options.at.as_deref()));
    meta.index_root_hash = None;
    write_snapshot_with_meta(index_path, &entries, &meta)?;
    append_audit(
        index_path,
        options.audit_log.as_deref(),
        "yank",
        &format!("{}/{}@{}", options.scope, options.name, options.version),
        &options.role,
        &options.token,
        true,
        None,
        options.at.as_deref(),
    )?;
    println!(
        "registry_yank_ok={}/{}@{}",
        options.scope, options.name, options.version
    );
    Ok(())
}

fn build_package_archive_bytes(package_dir: &Path) -> Result<Vec<u8>, String> {
    if !package_dir.is_dir() {
        return Err(build_diag(
            "E_REG_PUBLISH_PACKAGE_DIR",
            &format!("package_dir={} is not a directory", package_dir.display()),
            None,
            Some("--package-dir가 실제 gaji package 디렉터리인지 확인하세요.".to_string()),
        ));
    }
    let manifest = package_dir.join("gaji.toml");
    if !manifest.is_file() {
        return Err(build_diag(
            "E_REG_PUBLISH_PACKAGE_META",
            &format!("package_dir={} missing gaji.toml", package_dir.display()),
            None,
            Some(
                "metadata 없는 디렉터리는 발행하지 말고 gaji.toml 설계 후 진행하세요.".to_string(),
            ),
        ));
    }

    let files = collect_package_archive_files(package_dir)?;
    let cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let options = FileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(fixed_registry_zip_datetime())
        .unix_permissions(0o644);

    for rel in files {
        let rel_unix = archive_rel_path_to_unix(&rel)?;
        let source = package_dir.join(&rel);
        let bytes = fs::read(&source).map_err(|e| {
            build_diag(
                "E_REG_PUBLISH_ARCHIVE_READ",
                &format!("path={} {}", source.display(), e),
                None,
                Some("package-dir 안의 파일 읽기 권한/경로를 확인하세요.".to_string()),
            )
        })?;
        zip.start_file(rel_unix, options).map_err(|e| {
            build_diag(
                "E_REG_PUBLISH_ARCHIVE_WRITE",
                &format!("zip entry write failed: {}", e),
                None,
                Some("패키지 아카이브 작성 로직을 점검하세요.".to_string()),
            )
        })?;
        zip.write_all(&bytes).map_err(|e| {
            build_diag(
                "E_REG_PUBLISH_ARCHIVE_WRITE",
                &format!("zip bytes write failed: {}", e),
                None,
                Some("패키지 아카이브 작성 로직을 점검하세요.".to_string()),
            )
        })?;
    }

    let cursor = zip.finish().map_err(|e| {
        build_diag(
            "E_REG_PUBLISH_ARCHIVE_WRITE",
            &format!("zip finish failed: {}", e),
            None,
            Some("패키지 아카이브 작성 로직을 점검하세요.".to_string()),
        )
    })?;
    Ok(cursor.into_inner())
}

fn collect_package_archive_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    fn walk(root: &Path, current: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
        let entries = fs::read_dir(current).map_err(|e| {
            build_diag(
                "E_REG_PUBLISH_ARCHIVE_READ",
                &format!("path={} {}", current.display(), e),
                None,
                Some("package-dir 안의 디렉터리 읽기 권한/경로를 확인하세요.".to_string()),
            )
        })?;
        let mut rows = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| {
                build_diag(
                    "E_REG_PUBLISH_ARCHIVE_READ",
                    &format!("path={} {}", current.display(), e),
                    None,
                    Some("package-dir 안의 디렉터리 항목을 확인하세요.".to_string()),
                )
            })?;
            rows.push(entry);
        }
        rows.sort_by_key(|entry| entry.file_name());
        for entry in rows {
            let path = entry.path();
            let file_type = entry.file_type().map_err(|e| {
                build_diag(
                    "E_REG_PUBLISH_ARCHIVE_READ",
                    &format!("path={} {}", path.display(), e),
                    None,
                    Some("package-dir 안의 파일 타입을 확인하세요.".to_string()),
                )
            })?;
            if file_type.is_dir() {
                if should_skip_package_archive_dir(&path) {
                    continue;
                }
                walk(root, &path, out)?;
            } else if file_type.is_file() {
                let rel = path.strip_prefix(root).map_err(|e| {
                    build_diag(
                        "E_REG_PUBLISH_ARCHIVE_PATH",
                        &format!("path={} {}", path.display(), e),
                        None,
                        Some("package-dir 상대 경로 계산을 확인하세요.".to_string()),
                    )
                })?;
                out.push(rel.to_path_buf());
            }
        }
        Ok(())
    }

    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    files.sort_by_key(|path| archive_rel_path_to_unix(path).unwrap_or_default());
    Ok(files)
}

fn should_skip_package_archive_dir(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        name,
        ".git" | "target" | "build" | "out" | "dist" | "node_modules" | ".cargo"
    )
}

fn archive_rel_path_to_unix(path: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => parts.push(part.to_string_lossy().to_string()),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) | Component::ParentDir => {
                return Err(build_diag(
                    "E_REG_PUBLISH_ARCHIVE_PATH",
                    &format!("invalid archive path={}", path.display()),
                    None,
                    Some("아카이브 내부 경로는 package-dir 상대 경로여야 합니다.".to_string()),
                ));
            }
        }
    }
    Ok(parts.join("/"))
}

fn fixed_registry_zip_datetime() -> DateTime {
    DateTime::from_date_and_time(1980, 1, 1, 0, 0, 0).unwrap_or_default()
}

fn default_publish_archive_path(index_path: &Path, options: &PublishOptions) -> PathBuf {
    let file_name = format!(
        "{}__{}__{}.zip",
        sanitize_archive_component(&options.scope),
        sanitize_archive_component(&options.name),
        sanitize_archive_component(&options.version)
    );
    index_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("archives")
        .join(file_name)
}

fn sanitize_archive_component(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_control()
            || matches!(
                ch,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '@'
            )
            || ch.is_whitespace()
        {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "package".to_string()
    } else {
        out
    }
}

fn download_url_for_archive(index_path: &Path, archive_path: &Path) -> String {
    let base = index_path.parent().unwrap_or_else(|| Path::new("."));
    if let Ok(rel) = archive_path.strip_prefix(base) {
        return rel.to_string_lossy().replace('\\', "/");
    }
    archive_path.to_string_lossy().replace('\\', "/")
}

pub fn write_snapshot(index_path: &Path, entries: &[RegistryEntry]) -> Result<(), String> {
    write_snapshot_with_meta(index_path, entries, &SnapshotMeta::default())
}

fn write_snapshot_with_meta(
    index_path: &Path,
    entries: &[RegistryEntry],
    meta: &SnapshotMeta,
) -> Result<(), String> {
    let mut rows: Vec<Value> = entries.iter().map(index_entry_json).collect();
    rows.sort_by(|a, b| {
        let ascope = a.get("scope").and_then(|v| v.as_str()).unwrap_or("");
        let bscope = b.get("scope").and_then(|v| v.as_str()).unwrap_or("");
        let aname = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let bname = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let aver = a.get("version").and_then(|v| v.as_str()).unwrap_or("");
        let bver = b.get("version").and_then(|v| v.as_str()).unwrap_or("");
        ascope
            .cmp(bscope)
            .then_with(|| aname.cmp(bname))
            .then_with(|| compare_versions_desc(aver, bver))
    });
    let mut root = json!({
        "schema": "ddn.registry.snapshot.v1",
        "entries": rows
    });

    let snapshot_id = meta.snapshot_id.clone().unwrap_or_else(|| now_or(None));
    root["snapshot_id"] = Value::String(snapshot_id);

    let index_root_hash = match meta.index_root_hash.as_deref() {
        Some(value) => value.to_string(),
        None => {
            let entries_json = root.get("entries").cloned().unwrap_or_else(|| json!([]));
            let bytes = serde_json::to_vec(&entries_json).map_err(|e| {
                build_diag(
                    "E_REG_JSON",
                    &format!("entries hash serialize failed: {}", e),
                    None,
                    Some("entries payload를 점검하세요.".to_string()),
                )
            })?;
            format!("blake3:{}", blake3::hash(&bytes).to_hex())
        }
    };
    root["index_root_hash"] = Value::String(index_root_hash);

    if let Some(hash) = meta.trust_root_hash.as_deref() {
        root["trust_root"] = json!({
            "hash": hash,
            "source": meta
                .trust_root_source
                .as_deref()
                .unwrap_or("registry")
        });
    }

    let text = serde_json::to_string_pretty(&root).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("index serialize failed: {}", e),
            None,
            Some("snapshot payload를 점검하세요.".to_string()),
        )
    })?;
    if let Some(parent) = index_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            build_diag(
                "E_REG_INDEX_WRITE",
                &format!("path={} {}", index_path.display(), e),
                None,
                Some("index 출력 경로를 확인하세요.".to_string()),
            )
        })?;
    }
    fs::write(index_path, text).map_err(|e| {
        build_diag(
            "E_REG_INDEX_WRITE",
            &format!("path={} {}", index_path.display(), e),
            None,
            Some("index 파일 쓰기 권한/경로를 확인하세요.".to_string()),
        )
    })?;
    Ok(())
}

pub fn error_code_from(err: &str) -> &str {
    err.split_whitespace().next().unwrap_or("E_REG_UNKNOWN")
}

fn validate_auth_policy(path: &Path, token: &str, role: &str, scope: &str) -> Result<(), String> {
    if token.trim().is_empty() {
        return Err(build_diag(
            "E_REG_AUTH_REQUIRED",
            "token이 필요합니다.",
            None,
            Some("--token <value>를 지정하세요.".to_string()),
        ));
    }
    let text = fs::read_to_string(path).map_err(|e| {
        build_diag(
            "E_REG_AUTH_POLICY_READ",
            &format!("path={} {}", path.display(), e),
            None,
            Some("auth policy 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let root: Value = serde_json::from_str(&text).map_err(|e| {
        build_diag(
            "E_REG_AUTH_POLICY_PARSE",
            &format!("path={} {}", path.display(), e),
            Some("auth policy JSON 파싱 실패".to_string()),
            Some("auth policy JSON을 정정하세요.".to_string()),
        )
    })?;
    let schema = root.get("schema").and_then(|v| v.as_str()).unwrap_or("");
    if schema != "ddn.registry.auth_policy.v1" {
        return Err(build_diag(
            "E_REG_AUTH_POLICY_SCHEMA",
            &format!("schema={} (need ddn.registry.auth_policy.v1)", schema),
            None,
            Some("auth policy schema를 ddn.registry.auth_policy.v1로 맞추세요.".to_string()),
        ));
    }
    let rows = root
        .get("tokens")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            build_diag(
                "E_REG_AUTH_POLICY_SCHEMA",
                "tokens 배열이 필요합니다.",
                None,
                Some("auth policy에 tokens[]를 추가하세요.".to_string()),
            )
        })?;
    let token_hash = format!("blake3:{}", blake3::hash(token.as_bytes()).to_hex());

    let mut token_matched = false;
    let mut scope_forbidden = false;
    for row in rows {
        let token_ok = row
            .get("token")
            .and_then(|v| v.as_str())
            .map(|v| v == token)
            .unwrap_or(false)
            || row
                .get("token_hash")
                .and_then(|v| v.as_str())
                .map(|v| v == token_hash)
                .unwrap_or(false);
        if !token_ok {
            continue;
        }
        token_matched = true;
        if !auth_role_matches(row, role) {
            continue;
        }
        if !auth_scope_matches(row, scope) {
            scope_forbidden = true;
            continue;
        }
        return Ok(());
    }
    if !token_matched {
        return Err(build_diag(
            "E_REG_AUTH_TOKEN_UNKNOWN",
            "policy에 없는 token입니다.",
            None,
            Some("token 또는 token_hash를 auth policy tokens[]에 등록하세요.".to_string()),
        ));
    }
    if scope_forbidden {
        return Err(build_diag(
            "E_REG_AUTH_SCOPE_FORBIDDEN",
            &format!("scope={} role={}", scope, role),
            None,
            Some("해당 role에 scope 권한(scopes)을 부여하세요.".to_string()),
        ));
    }
    Err(build_diag(
        "E_REG_AUTH_ROLE_MISMATCH",
        &format!("role={}", role),
        None,
        Some("auth policy role/roles와 요청 role을 일치시키세요.".to_string()),
    ))
}

fn auth_role_matches(row: &Value, role: &str) -> bool {
    if row
        .get("role")
        .and_then(|v| v.as_str())
        .map(|v| v == role)
        .unwrap_or(false)
    {
        return true;
    }
    if let Some(roles) = row.get("roles").and_then(|v| v.as_array()) {
        return roles.iter().any(|v| v.as_str() == Some(role));
    }
    false
}

fn auth_scope_matches(row: &Value, scope: &str) -> bool {
    let Some(scopes_value) = row.get("scopes") else {
        return true;
    };
    if let Some(single) = scopes_value.as_str() {
        return single == "*" || single == scope;
    }
    if let Some(scopes) = scopes_value.as_array() {
        for item in scopes {
            if let Some(s) = item.as_str() {
                if s == "*" || s == scope {
                    return true;
                }
            }
        }
        return false;
    }
    false
}

fn ensure_role(token: &str, role: &str, allowed: &[&str]) -> Result<(), String> {
    if token.trim().is_empty() {
        return Err(build_diag(
            "E_REG_AUTH_REQUIRED",
            "token이 필요합니다.",
            None,
            Some("--token <value>를 지정하세요.".to_string()),
        ));
    }
    if !allowed.contains(&role) {
        return Err(build_diag(
            "E_REG_SCOPE_FORBIDDEN",
            &format!("role={} (need one of: {})", role, allowed.join(",")),
            None,
            Some("허용 role 중 하나로 --role 값을 바꾸세요.".to_string()),
        ));
    }
    Ok(())
}

fn append_audit(
    index_path: &Path,
    audit_log: Option<&str>,
    action: &str,
    package_id: &str,
    role: &str,
    token: &str,
    allowed: bool,
    error_code: Option<&str>,
    at: Option<&str>,
) -> Result<(), String> {
    let audit_path = if let Some(path) = audit_log {
        Path::new(path).to_path_buf()
    } else {
        index_path.with_extension("audit.jsonl")
    };
    if let Some(parent) = audit_path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            build_diag(
                "E_REG_AUDIT_WRITE",
                &format!("path={} {}", audit_path.display(), e),
                None,
                Some("audit 출력 경로를 확인하세요.".to_string()),
            )
        })?;
    }
    let prev_hash = read_last_audit_hash(&audit_path)?;
    let token_hash = format!("blake3:{}", blake3::hash(token.as_bytes()).to_hex());
    let ts = now_or(at);
    let body = json!({
        "schema": "ddn.registry.audit.v1",
        "ts": ts,
        "action": action,
        "package_id": package_id,
        "role": role,
        "token_hash": token_hash,
        "allowed": allowed,
        "error_code": error_code,
        "prev_hash": prev_hash
    });
    let body_text = serde_json::to_string(&body).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("audit body serialize failed: {}", e),
            None,
            Some("audit body payload를 점검하세요.".to_string()),
        )
    })?;
    let row_hash = format!("blake3:{}", blake3::hash(body_text.as_bytes()).to_hex());
    let row = json!({
        "body": body,
        "row_hash": row_hash
    });
    let line = serde_json::to_string(&row).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("audit row serialize failed: {}", e),
            None,
            Some("audit row payload를 점검하세요.".to_string()),
        )
    })?;
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&audit_path)
        .map_err(|e| {
            build_diag(
                "E_REG_AUDIT_WRITE",
                &format!("path={} {}", audit_path.display(), e),
                None,
                Some("audit 파일 쓰기 권한/경로를 확인하세요.".to_string()),
            )
        })?;
    writeln!(file, "{}", line).map_err(|e| {
        build_diag(
            "E_REG_AUDIT_WRITE",
            &format!("path={} {}", audit_path.display(), e),
            None,
            Some("audit 파일 쓰기 권한/경로를 확인하세요.".to_string()),
        )
    })?;
    Ok(())
}

fn read_last_audit_hash(path: &Path) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|e| {
        build_diag(
            "E_REG_AUDIT_READ",
            &format!("path={} {}", path.display(), e),
            None,
            Some("감사로그 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let mut last = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line).map_err(|e| {
            build_diag(
                "E_REG_AUDIT_PARSE",
                &format!("path={} {}", path.display(), e),
                Some("감사로그 줄 JSON 파싱 실패".to_string()),
                Some("감사로그 JSON 줄을 정정하세요.".to_string()),
            )
        })?;
        last = value
            .get("row_hash")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
    }
    Ok(last)
}

fn now_or(at: Option<&str>) -> String {
    if let Some(value) = at {
        return value.to_string();
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("unix:{}", secs)
}

