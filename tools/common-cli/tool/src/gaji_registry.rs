mod download;
#[doc(hidden)]
pub mod mutation;
#[doc(hidden)]
pub mod query;

use std::cmp::Reverse;
use std::fs;
use std::path::Path;

use clap::Subcommand;
use download::DownloadOptions;
use mutation::RegistryMutationCommands;
use query::RegistryQueryCommands;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const VERIFY_DUPLICATE_RESOLUTION_POLICY: &str =
    "non_yanked_then_pin_score_then_normalized_entry_key";

#[derive(Clone, Debug)]
pub struct RegistryEntry {
    pub scope: String,
    pub name: String,
    pub version: String,
    pub archive_sha256: Option<String>,
    pub contract: Option<String>,
    pub detmath_seal_hash: Option<String>,
    pub min_runtime: Option<String>,
    pub dependencies: Option<Value>,
    pub download_url: Option<String>,
    pub published_at: Option<String>,
    pub summary: Option<String>,
    pub yanked: bool,
    pub yanked_at: Option<String>,
    pub yank_reason_code: Option<String>,
    pub yank_note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SnapshotMeta {
    pub snapshot_id: Option<String>,
    pub index_root_hash: Option<String>,
    pub trust_root_hash: Option<String>,
    pub trust_root_source: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ReadGuardOptions {
    pub frozen_lockfile: bool,
    pub expect_snapshot_id: Option<String>,
    pub expect_index_root_hash: Option<String>,
    pub expect_trust_root_hash: Option<String>,
    pub require_trust_root: bool,
}

impl ReadGuardOptions {
    fn is_enabled(&self) -> bool {
        self.frozen_lockfile
            || self.expect_snapshot_id.is_some()
            || self.expect_index_root_hash.is_some()
            || self.expect_trust_root_hash.is_some()
            || self.require_trust_root
    }
}

#[derive(Subcommand, Debug)]
pub enum RegistryVerifyCommands {
    Verify {
        #[arg(long)]
        index: std::path::PathBuf,
        #[arg(long)]
        lock: std::path::PathBuf,
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        #[arg(long = "frozen-lockfile")]
        frozen_lockfile: bool,
        #[arg(long = "expect-snapshot-id")]
        expect_snapshot_id: Option<String>,
        #[arg(long = "expect-index-root-hash")]
        expect_index_root_hash: Option<String>,
        #[arg(long = "expect-trust-root-hash")]
        expect_trust_root_hash: Option<String>,
        #[arg(long = "require-trust-root")]
        require_trust_root: bool,
        #[arg(long = "deny-yanked-locked")]
        deny_yanked_locked: bool,
        #[arg(long = "verify-audit")]
        verify_audit: bool,
        #[arg(long = "audit-log")]
        audit_log: Option<std::path::PathBuf>,
        #[arg(long = "audit-out")]
        audit_out: Option<std::path::PathBuf>,
        #[arg(long = "expect-audit-last-hash")]
        expect_audit_last_hash: Option<String>,
    },
    AuditVerify {
        #[arg(long = "audit-log")]
        audit_log: std::path::PathBuf,
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        #[arg(long = "expect-audit-last-hash")]
        expect_audit_last_hash: Option<String>,
    },
}

impl RegistryVerifyCommands {
    pub fn run(self) -> Result<(), String> {
        match self {
            Self::Verify {
                index,
                lock,
                out,
                frozen_lockfile,
                expect_snapshot_id,
                expect_index_root_hash,
                expect_trust_root_hash,
                require_trust_root,
                deny_yanked_locked,
                verify_audit,
                audit_log,
                audit_out,
                expect_audit_last_hash,
            } => {
                let guard = build_read_guard(
                    Some(lock.as_path()),
                    frozen_lockfile,
                    expect_snapshot_id,
                    expect_index_root_hash,
                    expect_trust_root_hash,
                    require_trust_root,
                )?;
                let report = run_verify_with_guard(&index, &lock, &guard, deny_yanked_locked)?;
                let out_path = out.unwrap_or_else(|| lock.with_extension("verify.report.json"));
                write_verify_report(&out_path, &report)?;
                if verify_audit {
                    let Some(audit_path) = audit_log.as_deref() else {
                        return Err(build_diag(
                            "E_REG_AUDIT_VERIFY_LOG_REQUIRED",
                            "--verify-audit requires --audit-log",
                            None,
                            Some("add --audit-log <path>".to_string()),
                        ));
                    };
                    let audit_report = run_audit_verify(audit_path)?;
                    ensure_expected_audit_last_hash(&audit_report, expect_audit_last_hash.as_deref())?;
                    let out_path =
                        audit_out.unwrap_or_else(|| lock.with_extension("audit.verify.report.json"));
                    write_audit_verify_report(&out_path, &audit_report)?;
                }
                Ok(())
            }
            Self::AuditVerify {
                audit_log,
                out,
                expect_audit_last_hash,
            } => {
                let report = run_audit_verify(&audit_log)?;
                ensure_expected_audit_last_hash(&report, expect_audit_last_hash.as_deref())?;
                let out_path = out.unwrap_or_else(|| audit_log.with_extension("verify.report.json"));
                write_audit_verify_report(&out_path, &report)?;
                Ok(())
            }
        }
    }
}

pub fn build_read_guard(
    lock_path: Option<&Path>,
    frozen_lockfile: bool,
    expect_snapshot_id: Option<String>,
    expect_index_root_hash: Option<String>,
    expect_trust_root_hash: Option<String>,
    require_trust_root: bool,
) -> Result<ReadGuardOptions, String> {
    let mut guard = ReadGuardOptions {
        frozen_lockfile,
        expect_snapshot_id,
        expect_index_root_hash,
        expect_trust_root_hash,
        require_trust_root,
    };

    if let Some(path) = lock_path {
        let lock = read_lock_guard_meta(path)?;
        if guard.expect_snapshot_id.is_none() {
            guard.expect_snapshot_id = lock.snapshot_id;
        }
        if guard.expect_index_root_hash.is_none() {
            guard.expect_index_root_hash = lock.index_root_hash;
        }
        if guard.expect_trust_root_hash.is_none() {
            guard.expect_trust_root_hash = lock.trust_root_hash;
        }
        if guard.frozen_lockfile
            && (guard.expect_snapshot_id.is_none() || guard.expect_index_root_hash.is_none())
        {
            return Err(build_diag(
                "E_REG_SNAPSHOT_MISSING",
                "frozen-lockfile requires ddn.lock registry_snapshot(snapshot_id/index_root_hash)",
                None,
                Some(
                    "ddn.lock에 registry_snapshot.snapshot_id/index_root_hash를 채우세요."
                        .to_string(),
                ),
            ));
        }
    }

    Ok(guard)
}

#[derive(Default)]
struct LockGuardMeta {
    snapshot_id: Option<String>,
    index_root_hash: Option<String>,
    trust_root_hash: Option<String>,
}

fn read_lock_guard_meta(path: &Path) -> Result<LockGuardMeta, String> {
    let value = read_lock_json(path)?;

    let snapshot = value.get("registry_snapshot");
    let trust_root = value.get("trust_root");

    Ok(LockGuardMeta {
        snapshot_id: snapshot
            .and_then(|v| v.get("snapshot_id"))
            .and_then(|v| v.as_str())
            .map(|v| v.to_string()),
        index_root_hash: snapshot
            .and_then(|v| v.get("index_root_hash"))
            .and_then(|v| v.as_str())
            .map(|v| v.to_string()),
        trust_root_hash: trust_root
            .and_then(|v| v.get("hash"))
            .and_then(|v| v.as_str())
            .map(|v| v.to_string()),
    })
}

fn read_lock_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| {
        build_diag(
            "E_REG_LOCK_READ",
            &format!("path={} {}", path.display(), e),
            None,
            Some("ddn.lock 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        build_diag(
            "E_REG_LOCK_PARSE",
            &format!("path={} {}", path.display(), e),
            Some("ddn.lock JSON 문법 오류".to_string()),
            Some("ddn.lock JSON을 정정하세요.".to_string()),
        )
    })?;
    let schema = value
        .get("schema_version")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if schema != "v1" {
        return Err(build_diag(
            "E_REG_LOCK_SCHEMA",
            &format!("schema_version={} (need v1)", schema),
            None,
            Some("ddn.lock schema_version을 v1로 맞추세요.".to_string()),
        ));
    }
    Ok(value)
}

#[derive(Clone, Debug)]
struct LockVerifyPackage {
    id: String,
    version: String,
    yanked: bool,
    archive_sha256: Option<String>,
    download_url: Option<String>,
    dependencies: Option<Value>,
    contract: Option<String>,
    min_runtime: Option<String>,
    detmath_seal_hash: Option<String>,
}

fn read_lock_verify_packages(path: &Path) -> Result<Vec<LockVerifyPackage>, String> {
    let root = read_lock_json(path)?;
    let rows = root
        .get("packages")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            build_diag(
                "E_REG_LOCK_PACKAGES",
                "packages 배열이 없습니다.",
                None,
                Some("ddn.lock에 packages[]를 채우세요.".to_string()),
            )
        })?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id = req_str(row, "id")?.to_string();
        let version = req_str(row, "version")?.to_string();
        let yanked = row.get("yanked").and_then(|v| v.as_bool()).unwrap_or(false);
        let archive_sha256 = row
            .get("archive_sha256")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        let download_url = row
            .get("download_url")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        let dependencies = row.get("dependencies").cloned();
        let contract = row
            .get("contract")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        let min_runtime = row
            .get("min_runtime")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        let detmath_seal_hash = row
            .get("detmath_seal_hash")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        out.push(LockVerifyPackage {
            id,
            version,
            yanked,
            archive_sha256,
            download_url,
            dependencies,
            contract,
            min_runtime,
            detmath_seal_hash,
        });
    }
    Ok(out)
}

pub fn run_verify_with_guard(
    index_path: &Path,
    lock_path: &Path,
    guard: &ReadGuardOptions,
    deny_yanked_locked: bool,
) -> Result<VerifyReport, String> {
    let entries = load_entries_with_guard(index_path, guard)?;
    let lock_packages = read_lock_verify_packages(lock_path)?;
    let mut matched = 0usize;
    let mut yanked_lock = 0usize;
    let mut yanked_index = 0usize;

    for pkg in &lock_packages {
        if pkg.version.trim().is_empty() {
            return Err(build_diag(
                "E_REG_INDEX_FIELD",
                &format!("version 누락 id={}", pkg.id),
                None,
                Some("ddn.lock packages[].version에 비어있지 않은 버전을 적으세요.".to_string()),
            ));
        }
        if pkg.version.trim() != pkg.version {
            return Err(build_diag(
                "E_REG_INDEX_FIELD",
                &format!("version 공백 포함 id={} version={}", pkg.id, pkg.version),
                None,
                Some("ddn.lock packages[].version의 앞뒤 공백을 제거하세요.".to_string()),
            ));
        }

        let Some((scope, name)) = pkg.id.split_once('/') else {
            return Err(build_diag(
                "E_REG_LOCK_PACKAGE_ID_INVALID",
                &format!("id={}", pkg.id),
                Some("lock package id must be scope/name".to_string()),
                Some("ddn.lock packages[].id를 '<scope>/<name>' 형식으로 고치세요.".to_string()),
            ));
        };
        if scope.trim().is_empty() || name.trim().is_empty() {
            return Err(build_diag(
                "E_REG_LOCK_PACKAGE_ID_INVALID",
                &format!("id={}", pkg.id),
                Some("scope/name must be non-empty".to_string()),
                Some("ddn.lock packages[].id에서 '/' 앞뒤를 비우지 마세요.".to_string()),
            ));
        }
        if scope.trim() != scope || name.trim() != name {
            return Err(build_diag(
                "E_REG_LOCK_PACKAGE_ID_INVALID",
                &format!("id={}", pkg.id),
                Some("scope/name must not contain surrounding spaces".to_string()),
                Some("ddn.lock packages[].id에서 '/' 앞뒤 공백을 제거하세요.".to_string()),
            ));
        }
        if scope.chars().any(|c| c.is_whitespace()) || name.chars().any(|c| c.is_whitespace()) {
            return Err(build_diag(
                "E_REG_LOCK_PACKAGE_ID_INVALID",
                &format!("id={}", pkg.id),
                Some("scope/name must not contain whitespace".to_string()),
                Some(
                    "ddn.lock packages[].id에서 공백문자(띄어쓰기/탭/개행)를 제거하세요."
                        .to_string(),
                ),
            ));
        }
        if name.contains('/') {
            return Err(build_diag(
                "E_REG_LOCK_PACKAGE_ID_INVALID",
                &format!("id={}", pkg.id),
                Some("id contains extra '/'".to_string()),
                Some("ddn.lock packages[].id에 '/'는 한 번만 쓰세요.".to_string()),
            ));
        }

        let Some(entry) = entries
            .iter()
            .filter(|e| e.scope == scope && e.name == name && e.version == pkg.version)
            // same pin duplicates can exist in dirty/merged snapshots.
            // Prefer non-yanked and the entry that matches more pinned metadata.
            .min_by_key(|e| verify_duplicate_entry_rank(e, pkg))
        else {
            return Err(build_diag(
                "E_REG_INDEX_NOT_FOUND",
                &format!("scope={} name={} version={}", scope, name, pkg.version),
                Some("lock pin not found in registry index snapshot".to_string()),
                Some(
                    "lock/index snapshot을 같은 기준으로 갱신하거나 pin 버전을 정정하세요."
                        .to_string(),
                ),
            ));
        };
        matched += 1;

        if pkg.yanked {
            yanked_lock += 1;
        }
        if entry.yanked {
            yanked_index += 1;
        }

        if deny_yanked_locked && (pkg.yanked || entry.yanked) {
            return Err(build_diag(
                "E_REG_YANKED_LOCKED",
                &format!("id={} version={}", pkg.id, pkg.version),
                None,
                Some(
                    "잠금 해소를 갱신하거나 --deny-yanked-locked 설정을 재검토하세요.".to_string(),
                ),
            ));
        }

        if let Some(expected) = pkg.archive_sha256.as_deref() {
            let actual = entry.archive_sha256.as_deref().unwrap_or("<missing>");
            if actual != expected {
                return Err(build_diag(
                    "E_REG_ARCHIVE_SHA256_MISMATCH",
                    &format!(
                        "id={} version={} expected={} actual={}",
                        pkg.id, pkg.version, expected, actual
                    ),
                    None,
                    Some(
                        "registry index의 archive_sha256 또는 lock pin을 다시 맞추세요."
                            .to_string(),
                    ),
                ));
            }
        }
        if let Some(expected) = pkg.download_url.as_deref() {
            let actual = entry.download_url.as_deref().unwrap_or("<missing>");
            if actual != expected {
                return Err(build_diag(
                    "E_REG_DOWNLOAD_URL_MISMATCH",
                    &format!(
                        "id={} version={} expected={} actual={}",
                        pkg.id, pkg.version, expected, actual
                    ),
                    None,
                    Some(
                        "registry index의 download_url 또는 lock pin을 다시 맞추세요.".to_string(),
                    ),
                ));
            }
        }
        if let Some(expected) = pkg.dependencies.as_ref() {
            let actual = entry.dependencies.as_ref().unwrap_or(&Value::Null);
            if normalized_json_text(expected)? != normalized_json_text(actual)? {
                return Err(build_diag(
                    "E_REG_DEPENDENCIES_MISMATCH",
                    &format!("id={} version={}", pkg.id, pkg.version),
                    None,
                    Some("lock의 dependencies와 index의 dependencies를 동기화하세요.".to_string()),
                ));
            }
        }

        if let Some(expected) = pkg.contract.as_deref() {
            let actual = entry.contract.as_deref().unwrap_or("<missing>");
            if actual != expected {
                return Err(build_diag(
                    "E_REG_CONTRACT_MISMATCH",
                    &format!(
                        "id={} version={} expected={} actual={}",
                        pkg.id, pkg.version, expected, actual
                    ),
                    None,
                    Some("lock의 contract pin과 index 값을 일치시키세요.".to_string()),
                ));
            }
        }
        if let Some(expected) = pkg.min_runtime.as_deref() {
            let actual = entry.min_runtime.as_deref().unwrap_or("<missing>");
            if actual != expected {
                return Err(build_diag(
                    "E_REG_MIN_RUNTIME_MISMATCH",
                    &format!(
                        "id={} version={} expected={} actual={}",
                        pkg.id, pkg.version, expected, actual
                    ),
                    None,
                    Some("lock의 min_runtime pin과 index 값을 일치시키세요.".to_string()),
                ));
            }
        }
        if let Some(expected) = pkg.detmath_seal_hash.as_deref() {
            let actual = entry.detmath_seal_hash.as_deref().unwrap_or("<missing>");
            if actual != expected {
                return Err(build_diag(
                    "E_REG_DETMATH_SEAL_MISMATCH",
                    &format!(
                        "id={} version={} expected={} actual={}",
                        pkg.id, pkg.version, expected, actual
                    ),
                    None,
                    Some("lock의 detmath_seal_hash pin과 index 값을 일치시키세요.".to_string()),
                ));
            }
        }
    }

    println!("registry_verify_ok=1");
    println!("registry_verify_packages={}", lock_packages.len());
    println!("registry_verify_matched={}", matched);
    println!("registry_verify_yanked_lock={}", yanked_lock);
    println!("registry_verify_yanked_index={}", yanked_index);
    println!(
        "registry_verify_duplicate_resolution_policy={}",
        VERIFY_DUPLICATE_RESOLUTION_POLICY
    );
    let index_hash = hash_file_sha256(index_path)?;
    let lock_hash = hash_file_sha256(lock_path)?;
    let source_provenance = json!({
        "schema": "ddn.registry.verify_report_source_provenance.v1",
        "source_kind": "registry_verify_inputs.v1",
        "index_file": index_path.display().to_string(),
        "index_hash": index_hash,
        "lock_file": lock_path.display().to_string(),
        "lock_hash": lock_hash,
    });
    let source_hash = build_source_hash(&source_provenance)?;
    Ok(VerifyReport {
        index_path: index_path.display().to_string(),
        lock_path: lock_path.display().to_string(),
        source_hash,
        source_provenance,
        packages: lock_packages.len(),
        matched,
        yanked_lock,
        yanked_index,
        duplicate_resolution_policy: VERIFY_DUPLICATE_RESOLUTION_POLICY,
    })
}

#[derive(Clone, Debug)]
pub struct VerifyReport {
    index_path: String,
    lock_path: String,
    source_hash: String,
    source_provenance: Value,
    packages: usize,
    matched: usize,
    yanked_lock: usize,
    yanked_index: usize,
    duplicate_resolution_policy: &'static str,
}

pub fn write_verify_report(path: &Path, report: &VerifyReport) -> Result<(), String> {
    let root = json!({
        "schema": "ddn.registry.verify_report.v1",
        "ok": true,
        "index_path": report.index_path,
        "lock_path": report.lock_path,
        "source_hash": report.source_hash,
        "source_provenance": report.source_provenance,
        "packages": report.packages,
        "matched": report.matched,
        "yanked_lock": report.yanked_lock,
        "yanked_index": report.yanked_index,
        "duplicate_resolution_policy": report.duplicate_resolution_policy,
    });
    let text = serde_json::to_string_pretty(&root).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("verify report serialize failed: {}", e),
            None,
            Some("report payload를 점검하세요.".to_string()),
        )
    })?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            build_diag(
                "E_REG_REPORT_WRITE",
                &format!("path={} {}", path.display(), e),
                None,
                Some("report 출력 경로를 확인하세요.".to_string()),
            )
        })?;
    }
    fs::write(path, text).map_err(|e| {
        build_diag(
            "E_REG_REPORT_WRITE",
            &format!("path={} {}", path.display(), e),
            None,
            Some("report 파일 쓰기 권한/경로를 확인하세요.".to_string()),
        )
    })
}

#[derive(Clone, Debug)]
pub struct AuditVerifyReport {
    audit_log_path: String,
    source_hash: String,
    source_provenance: Value,
    pub rows: usize,
    pub last_hash: Option<String>,
}

impl AuditVerifyReport {
    pub fn last_hash(&self) -> Option<&str> {
        self.last_hash.as_deref()
    }
}

pub fn run_audit_verify(audit_log_path: &Path) -> Result<AuditVerifyReport, String> {
    let text = fs::read_to_string(audit_log_path).map_err(|e| {
        build_diag(
            "E_REG_AUDIT_READ",
            &format!("path={} {}", audit_log_path.display(), e),
            None,
            Some("감사로그 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let mut rows = 0usize;
    let mut prev_hash: Option<String> = None;

    for (line_idx, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let row: Value = serde_json::from_str(line).map_err(|e| {
            build_diag(
                "E_REG_AUDIT_PARSE",
                &format!(
                    "path={} line={} {}",
                    audit_log_path.display(),
                    line_idx + 1,
                    e
                ),
                Some("감사로그 줄 JSON 파싱 실패".to_string()),
                Some("손상된 줄을 수정하거나 감사로그를 다시 생성하세요.".to_string()),
            )
        })?;
        let body = row.get("body").ok_or_else(|| {
            build_diag(
                "E_REG_AUDIT_ROW_FIELD",
                &format!(
                    "path={} line={} body 누락",
                    audit_log_path.display(),
                    line_idx + 1
                ),
                None,
                Some("각 줄에 body 필드를 포함하세요.".to_string()),
            )
        })?;
        let schema = body.get("schema").and_then(|v| v.as_str()).unwrap_or("");
        if schema != "ddn.registry.audit.v1" {
            return Err(build_diag(
                "E_REG_AUDIT_SCHEMA",
                &format!(
                    "path={} line={} schema={} (need ddn.registry.audit.v1)",
                    audit_log_path.display(),
                    line_idx + 1,
                    schema
                ),
                None,
                Some("감사로그 body.schema를 ddn.registry.audit.v1로 맞추세요.".to_string()),
            ));
        }
        let row_hash = row
            .get("row_hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                build_diag(
                    "E_REG_AUDIT_ROW_FIELD",
                    &format!(
                        "path={} line={} row_hash 누락",
                        audit_log_path.display(),
                        line_idx + 1
                    ),
                    None,
                    Some("각 줄에 row_hash 필드를 포함하세요.".to_string()),
                )
            })?;
        let body_text = serde_json::to_string(body).map_err(|e| {
            build_diag(
                "E_REG_JSON",
                &format!(
                    "audit verify body serialize failed path={} line={} {}",
                    audit_log_path.display(),
                    line_idx + 1,
                    e
                ),
                None,
                Some("감사로그 body JSON을 점검하세요.".to_string()),
            )
        })?;
        let expected_hash = format!("blake3:{}", blake3::hash(body_text.as_bytes()).to_hex());
        if row_hash != expected_hash {
            return Err(build_diag(
                "E_REG_AUDIT_ROW_HASH_MISMATCH",
                &format!(
                    "path={} line={} expected={} actual={}",
                    audit_log_path.display(),
                    line_idx + 1,
                    expected_hash,
                    row_hash
                ),
                None,
                Some("해당 줄 body/row_hash를 재생성하세요.".to_string()),
            ));
        }

        let declared_prev = body
            .get("prev_hash")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string());
        if rows == 0 {
            if declared_prev.is_some() {
                return Err(build_diag(
                    "E_REG_AUDIT_CHAIN_BROKEN",
                    &format!(
                        "path={} line={} expected_prev=<none> actual_prev={}",
                        audit_log_path.display(),
                        line_idx + 1,
                        declared_prev.as_deref().unwrap_or("<none>")
                    ),
                    None,
                    Some("감사로그 체인을 처음 줄부터 다시 생성하세요.".to_string()),
                ));
            }
        } else if declared_prev.as_deref() != prev_hash.as_deref() {
            return Err(build_diag(
                "E_REG_AUDIT_CHAIN_BROKEN",
                &format!(
                    "path={} line={} expected_prev={} actual_prev={}",
                    audit_log_path.display(),
                    line_idx + 1,
                    prev_hash.as_deref().unwrap_or("<none>"),
                    declared_prev.as_deref().unwrap_or("<none>")
                ),
                None,
                Some("감사로그 체인을 끊긴 지점부터 복구하거나 다시 생성하세요.".to_string()),
            ));
        }

        prev_hash = Some(row_hash.to_string());
        rows += 1;
    }

    if rows == 0 {
        return Err(build_diag(
            "E_REG_AUDIT_EMPTY",
            &format!(
                "path={} 감사로그가 비어 있습니다.",
                audit_log_path.display()
            ),
            None,
            Some("감사 이벤트를 기록한 뒤 다시 검증하세요.".to_string()),
        ));
    }

    println!("audit_verify_ok=1");
    println!("audit_verify_rows={}", rows);
    println!(
        "audit_verify_last_hash={}",
        prev_hash.as_deref().unwrap_or("<none>")
    );
    let audit_log_hash = hash_file_sha256(audit_log_path)?;
    let source_provenance = json!({
        "schema": "ddn.registry.audit_verify_report_source_provenance.v1",
        "source_kind": "registry_audit_log.v1",
        "audit_log_file": audit_log_path.display().to_string(),
        "audit_log_hash": audit_log_hash,
    });
    let source_hash = build_source_hash(&source_provenance)?;
    Ok(AuditVerifyReport {
        audit_log_path: audit_log_path.display().to_string(),
        source_hash,
        source_provenance,
        rows,
        last_hash: prev_hash,
    })
}

pub fn write_audit_verify_report(path: &Path, report: &AuditVerifyReport) -> Result<(), String> {
    let root = json!({
        "schema": "ddn.registry.audit_verify_report.v1",
        "ok": true,
        "audit_log_path": report.audit_log_path,
        "source_hash": report.source_hash,
        "source_provenance": report.source_provenance,
        "rows": report.rows,
        "last_hash": report.last_hash,
    });
    let text = serde_json::to_string_pretty(&root).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("audit verify report serialize failed: {}", e),
            None,
            Some("audit verify report payload를 점검하세요.".to_string()),
        )
    })?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            build_diag(
                "E_REG_REPORT_WRITE",
                &format!("path={} {}", path.display(), e),
                None,
                Some("report 출력 경로를 확인하세요.".to_string()),
            )
        })?;
    }
    fs::write(path, text).map_err(|e| {
        build_diag(
            "E_REG_REPORT_WRITE",
            &format!("path={} {}", path.display(), e),
            None,
            Some("report 파일 쓰기 권한/경로를 확인하세요.".to_string()),
        )
    })
}

fn ensure_expected_audit_last_hash(
    report: &AuditVerifyReport,
    expected: Option<&str>,
) -> Result<(), String> {
    let Some(expected_hash) = expected else {
        return Ok(());
    };
    let actual = report.last_hash().unwrap_or("<none>");
    if actual != expected_hash {
        return Err(build_diag(
            "E_REG_AUDIT_LAST_HASH_MISMATCH",
            &format!("expected={} actual={}", expected_hash, actual),
            Some("audit log last_hash does not match expected pin".to_string()),
            Some("update expected hash to current audit last_hash".to_string()),
        ));
    }
    Ok(())
}

fn normalized_json_text(value: &Value) -> Result<String, String> {
    let normalized = normalize_json_value(value);
    serde_json::to_string(&normalized).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("normalized json serialize failed: {}", e),
            None,
            Some("의존성 JSON 구조를 점검하세요.".to_string()),
        )
    })
}

fn build_source_hash(value: &Value) -> Result<String, String> {
    let normalized = normalized_json_text(value)?;
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    Ok(format!("sha256:{:x}", hasher.finalize()))
}

fn hash_file_sha256(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| {
        build_diag(
            "E_REG_REPORT_SOURCE_READ",
            &format!("path={} {}", path.display(), e),
            None,
            Some("source report 입력 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("sha256:{:x}", hasher.finalize()))
}

fn normalize_json_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for key in keys {
                let next = map.get(key).unwrap_or(&Value::Null);
                out.insert(key.clone(), normalize_json_value(next));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(normalize_json_value).collect()),
        _ => value.clone(),
    }
}

pub fn load_entries(index_path: &Path) -> Result<Vec<RegistryEntry>, String> {
    load_entries_with_guard(index_path, &ReadGuardOptions::default())
}

pub fn load_entries_and_meta(index_path: &Path) -> Result<(Vec<RegistryEntry>, SnapshotMeta), String> {
    let text = fs::read_to_string(index_path).map_err(|e| {
        build_diag(
            "E_REG_INDEX_READ",
            &format!("path={} {}", index_path.display(), e),
            None,
            Some("registry index 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        build_diag(
            "E_REG_INDEX_PARSE",
            &format!("path={} {}", index_path.display(), e),
            Some("registry index JSON 파싱 실패".to_string()),
            Some("registry index JSON을 정정하세요.".to_string()),
        )
    })?;
    let entries = load_entries_from_value(&value)?;
    let meta = snapshot_meta_from_root(&value);
    Ok((entries, meta))
}

pub fn load_entries_with_guard(
    index_path: &Path,
    guard: &ReadGuardOptions,
) -> Result<Vec<RegistryEntry>, String> {
    let text = fs::read_to_string(index_path).map_err(|e| {
        build_diag(
            "E_REG_INDEX_READ",
            &format!("path={} {}", index_path.display(), e),
            None,
            Some("registry index 파일 경로/권한을 확인하세요.".to_string()),
        )
    })?;
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        build_diag(
            "E_REG_INDEX_PARSE",
            &format!("path={} {}", index_path.display(), e),
            Some("registry index JSON 파싱 실패".to_string()),
            Some("registry index JSON을 정정하세요.".to_string()),
        )
    })?;
    validate_index_read_guard(&value, guard)?;
    load_entries_from_value(&value)
}

fn snapshot_meta_from_root(root: &Value) -> SnapshotMeta {
    let snapshot = root.get("registry_snapshot");
    let trust_root = root.get("trust_root");
    SnapshotMeta {
        snapshot_id: root
            .get("snapshot_id")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string())
            .or_else(|| {
                snapshot
                    .and_then(|v| v.get("snapshot_id"))
                    .and_then(|v| v.as_str())
                    .map(|v| v.to_string())
            }),
        index_root_hash: root
            .get("index_root_hash")
            .and_then(|v| v.as_str())
            .map(|v| v.to_string())
            .or_else(|| {
                snapshot
                    .and_then(|v| v.get("index_root_hash"))
                    .and_then(|v| v.as_str())
                    .map(|v| v.to_string())
            }),
        trust_root_hash: trust_root
            .and_then(|v| v.get("hash"))
            .and_then(|v| v.as_str())
            .map(|v| v.to_string()),
        trust_root_source: trust_root
            .and_then(|v| v.get("source"))
            .and_then(|v| v.as_str())
            .map(|v| v.to_string()),
    }
}

fn validate_index_read_guard(root: &Value, guard: &ReadGuardOptions) -> Result<(), String> {
    if !guard.is_enabled() {
        return Ok(());
    }

    let snapshot = root.get("registry_snapshot");
    let snapshot_id = root
        .get("snapshot_id")
        .and_then(|v| v.as_str())
        .or_else(|| {
            snapshot
                .and_then(|v| v.get("snapshot_id"))
                .and_then(|v| v.as_str())
        });
    let index_root_hash = root
        .get("index_root_hash")
        .and_then(|v| v.as_str())
        .or_else(|| {
            snapshot
                .and_then(|v| v.get("index_root_hash"))
                .and_then(|v| v.as_str())
        });

    if guard.frozen_lockfile && (snapshot_id.is_none() || index_root_hash.is_none()) {
        return Err(build_diag(
            "E_REG_SNAPSHOT_MISSING",
            "frozen-lockfile requires registry_snapshot(snapshot_id/index_root_hash)",
            None,
            Some("index에 snapshot_id/index_root_hash를 포함시키세요.".to_string()),
        ));
    }

    if let Some(expected) = guard.expect_snapshot_id.as_deref() {
        let Some(actual) = snapshot_id else {
            return Err(build_diag(
                "E_REG_SNAPSHOT_MISSING",
                "registry_snapshot.snapshot_id is missing",
                None,
                Some("index snapshot_id를 채우세요.".to_string()),
            ));
        };
        if actual != expected {
            return Err(build_diag(
                "E_REG_SNAPSHOT_MISMATCH",
                &format!("expected={} actual={}", expected, actual),
                None,
                Some("요구 snapshot_id와 index snapshot_id를 일치시키세요.".to_string()),
            ));
        }
    }

    if let Some(expected) = guard.expect_index_root_hash.as_deref() {
        let Some(actual) = index_root_hash else {
            return Err(build_diag(
                "E_REG_INDEX_ROOT_HASH_MISMATCH",
                "expected=<given> actual=<missing>",
                None,
                Some("index_root_hash를 index에 포함시키세요.".to_string()),
            ));
        };
        if actual != expected {
            return Err(build_diag(
                "E_REG_INDEX_ROOT_HASH_MISMATCH",
                &format!("expected={} actual={}", expected, actual),
                None,
                Some("요구 index_root_hash와 실제 값을 일치시키세요.".to_string()),
            ));
        }
    }

    let trust_root_hash = root
        .get("trust_root")
        .and_then(|v| v.get("hash"))
        .and_then(|v| v.as_str());

    if guard.require_trust_root && trust_root_hash.is_none() {
        return Err(build_diag(
            "E_REG_TRUST_ROOT_INVALID",
            "trust_root.hash is missing",
            None,
            Some("index에 trust_root.hash를 포함시키세요.".to_string()),
        ));
    }
    if let Some(expected) = guard.expect_trust_root_hash.as_deref() {
        let Some(actual) = trust_root_hash else {
            return Err(build_diag(
                "E_REG_TRUST_ROOT_INVALID",
                "trust_root.hash is missing",
                None,
                Some("index에 trust_root.hash를 포함시키세요.".to_string()),
            ));
        };
        if actual != expected {
            return Err(build_diag(
                "E_REG_TRUST_ROOT_INVALID",
                &format!("expected={} actual={}", expected, actual),
                None,
                Some("요구 trust_root_hash와 index trust_root.hash를 일치시키세요.".to_string()),
            ));
        }
    }

    Ok(())
}

pub fn load_entries_from_value(root: &Value) -> Result<Vec<RegistryEntry>, String> {
    let schema = root.get("schema").and_then(|v| v.as_str()).unwrap_or("");
    match schema {
        "ddn.registry.snapshot.v1" => {
            let rows = root
                .get("entries")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    build_diag(
                        "E_REG_INDEX_SCHEMA",
                        "entries 배열이 없습니다.",
                        None,
                        Some("snapshot 인덱스에 entries[]를 추가하세요.".to_string()),
                    )
                })?;
            let mut out = Vec::with_capacity(rows.len());
            for row in rows {
                out.push(parse_index_entry(row)?);
            }
            Ok(out)
        }
        "ddn.registry.package_versions.v1" => {
            let scope = req_str(root, "scope")?;
            let name = req_str(root, "name")?;
            let rows = root
                .get("versions")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    build_diag(
                        "E_REG_INDEX_SCHEMA",
                        "versions 배열이 없습니다.",
                        None,
                        Some("package_versions 인덱스에 versions[]를 추가하세요.".to_string()),
                    )
                })?;
            let mut out = Vec::with_capacity(rows.len());
            for row in rows {
                out.push(parse_version_entry(row, scope, name)?);
            }
            Ok(out)
        }
        "ddn.registry.index_entry.v1" => Ok(vec![parse_index_entry(root)?]),
        _ => {
            if let Some(rows) = root.get("entries").and_then(|v| v.as_array()) {
                let mut out = Vec::with_capacity(rows.len());
                for row in rows {
                    out.push(parse_index_entry(row)?);
                }
                return Ok(out);
            }
            Err(build_diag(
                "E_REG_INDEX_SCHEMA",
                &format!(
                    "schema={} (need ddn.registry.snapshot.v1|ddn.registry.package_versions.v1|ddn.registry.index_entry.v1)",
                    schema
                ),
                None,
                Some("인덱스 schema를 지원 형식으로 맞추세요.".to_string()),
            ))
        }
    }
}

fn parse_index_entry(value: &Value) -> Result<RegistryEntry, String> {
    Ok(RegistryEntry {
        scope: req_str(value, "scope")?.to_string(),
        name: req_str(value, "name")?.to_string(),
        version: req_str(value, "version")?.to_string(),
        archive_sha256: opt_str(value, "archive_sha256"),
        contract: opt_str(value, "contract"),
        detmath_seal_hash: opt_str(value, "detmath_seal_hash"),
        min_runtime: opt_str(value, "min_runtime"),
        dependencies: value.get("dependencies").cloned(),
        download_url: opt_str(value, "download_url"),
        published_at: opt_str(value, "published_at"),
        summary: opt_str(value, "summary").or_else(|| opt_str(value, "description")),
        yanked: value
            .get("yanked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        yanked_at: opt_str(value, "yanked_at"),
        yank_reason_code: opt_str(value, "yank_reason_code"),
        yank_note: opt_str(value, "yank_note"),
    })
}

fn parse_version_entry(value: &Value, scope: &str, name: &str) -> Result<RegistryEntry, String> {
    Ok(RegistryEntry {
        scope: scope.to_string(),
        name: name.to_string(),
        version: req_str(value, "version")?.to_string(),
        archive_sha256: opt_str(value, "archive_sha256"),
        contract: opt_str(value, "contract"),
        detmath_seal_hash: opt_str(value, "detmath_seal_hash"),
        min_runtime: opt_str(value, "min_runtime"),
        dependencies: value.get("dependencies").cloned(),
        download_url: opt_str(value, "download_url"),
        published_at: opt_str(value, "published_at"),
        summary: opt_str(value, "summary").or_else(|| opt_str(value, "description")),
        yanked: value
            .get("yanked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        yanked_at: opt_str(value, "yanked_at"),
        yank_reason_code: opt_str(value, "yank_reason_code"),
        yank_note: opt_str(value, "yank_note"),
    })
}

pub fn index_entry_json(entry: &RegistryEntry) -> Value {
    json!({
        "schema": "ddn.registry.index_entry.v1",
        "scope": entry.scope,
        "name": entry.name,
        "version": entry.version,
        "archive_sha256": entry.archive_sha256,
        "contract": entry.contract,
        "detmath_seal_hash": entry.detmath_seal_hash,
        "min_runtime": entry.min_runtime,
        "dependencies": entry.dependencies,
        "download_url": entry.download_url,
        "published_at": entry.published_at,
        "summary": entry.summary,
        "yanked": entry.yanked,
        "yanked_at": entry.yanked_at,
        "yank_reason_code": entry.yank_reason_code,
        "yank_note": entry.yank_note
    })
}

pub fn duplicate_entry_rank(entry: &RegistryEntry) -> (bool, String) {
    // Full normalized JSON key makes duplicate resolution stable even when optional fields differ.
    let normalized = normalize_json_value(&index_entry_json(entry));
    let key = serde_json::to_string(&normalized).unwrap_or_else(|_| {
        format!(
            "{}|{}|{}|{}",
            entry.scope, entry.name, entry.version, entry.yanked
        )
    });
    (entry.yanked, key)
}

fn verify_pin_match_score(entry: &RegistryEntry, pkg: &LockVerifyPackage) -> usize {
    let mut score = 0usize;
    if let Some(expected) = pkg.archive_sha256.as_deref() {
        if entry.archive_sha256.as_deref() == Some(expected) {
            score += 1;
        }
    }
    if let Some(expected) = pkg.download_url.as_deref() {
        if entry.download_url.as_deref() == Some(expected) {
            score += 1;
        }
    }
    if let Some(expected) = pkg.dependencies.as_ref() {
        let actual = entry.dependencies.as_ref().unwrap_or(&Value::Null);
        if let (Ok(a), Ok(b)) = (normalized_json_text(expected), normalized_json_text(actual)) {
            if a == b {
                score += 1;
            }
        }
    }
    if let Some(expected) = pkg.contract.as_deref() {
        if entry.contract.as_deref() == Some(expected) {
            score += 1;
        }
    }
    if let Some(expected) = pkg.min_runtime.as_deref() {
        if entry.min_runtime.as_deref() == Some(expected) {
            score += 1;
        }
    }
    if let Some(expected) = pkg.detmath_seal_hash.as_deref() {
        if entry.detmath_seal_hash.as_deref() == Some(expected) {
            score += 1;
        }
    }
    score
}

fn verify_duplicate_entry_rank(
    entry: &RegistryEntry,
    pkg: &LockVerifyPackage,
) -> (bool, Reverse<usize>, String) {
    let (_, tie_key) = duplicate_entry_rank(entry);
    (
        entry.yanked,
        Reverse(verify_pin_match_score(entry, pkg)),
        tie_key,
    )
}

fn req_str<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value.get(key).and_then(|v| v.as_str()).ok_or_else(|| {
        build_diag(
            "E_REG_INDEX_FIELD",
            &format!("{} 누락", key),
            None,
            Some(format!("인덱스 항목에 '{}' 필드를 추가하세요.", key)),
        )
    })
}

fn opt_str(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .map(|v| v.to_string())
}

pub fn build_diag(code: &str, detail: &str, hint: Option<String>, fix: Option<String>) -> String {
    let mut out = format!("{} {}", code, detail);
    if let Some(h) = hint {
        if !h.is_empty() {
            out.push_str(&format!(" hint={}", h));
        }
    }
    if let Some(f) = fix {
        if !f.is_empty() {
            out.push_str(&format!(" fix={}", f));
        }
    }
    out
}

pub fn sha256_hex_prefixed(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("sha256:{}", hex::encode(digest))
}

#[derive(Subcommand, Debug)]
pub enum RegistryCommands {
    #[command(flatten)]
    Query(RegistryQueryCommands),
    Download {
        #[arg(long)]
        index: std::path::PathBuf,
        #[arg(long)]
        lock: Option<std::path::PathBuf>,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        version: String,
        #[arg(long)]
        out: std::path::PathBuf,
        #[arg(long = "include-yanked")]
        include_yanked: bool,
        #[arg(long = "cache-dir")]
        cache_dir: Option<std::path::PathBuf>,
        #[arg(long = "offline")]
        offline: bool,
        #[arg(long = "allow-http")]
        allow_http: bool,
        #[arg(long = "vendor-out")]
        vendor_out: Option<std::path::PathBuf>,
        #[arg(long = "frozen-lockfile")]
        frozen_lockfile: bool,
        #[arg(long = "expect-snapshot-id")]
        expect_snapshot_id: Option<String>,
        #[arg(long = "expect-index-root-hash")]
        expect_index_root_hash: Option<String>,
        #[arg(long = "expect-trust-root-hash")]
        expect_trust_root_hash: Option<String>,
        #[arg(long = "require-trust-root")]
        require_trust_root: bool,
    },
    #[command(flatten)]
    Mutation(RegistryMutationCommands),
    #[command(flatten)]
    Verification(RegistryVerifyCommands),
}

impl RegistryCommands {
    pub fn run(self) -> Result<(), String> {
        match self {
            Self::Query(command) => command.run(),
            Self::Download {
                index,
                lock,
                scope,
                name,
                version,
                out,
                include_yanked,
                cache_dir,
                offline,
                allow_http,
                vendor_out,
                frozen_lockfile,
                expect_snapshot_id,
                expect_index_root_hash,
                expect_trust_root_hash,
                require_trust_root,
            } => {
                let guard = build_read_guard(
                    lock.as_deref(),
                    frozen_lockfile,
                    expect_snapshot_id,
                    expect_index_root_hash,
                    expect_trust_root_hash,
                    require_trust_root,
                )?;
                download::run_download_with_options(
                    &index,
                    &scope,
                    &name,
                    &version,
                    &out,
                    &guard,
                    &DownloadOptions {
                        include_yanked,
                        cache_dir,
                        offline,
                        allow_http,
                        vendor_out,
                    },
                )
            }
            Self::Mutation(command) => command.run(),
            Self::Verification(command) => command.run(),
        }
    }
}
