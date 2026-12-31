use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Subcommand, ValueEnum};
use serde_json::{json, Value};

use super::{build_diag, build_read_guard, duplicate_entry_rank, index_entry_json, load_entries_and_meta,
    load_entries_with_guard, ReadGuardOptions, RegistryEntry};

pub const FEDERATED_SEARCH_RESOLUTION_POLICY_SOURCE_PRIORITY: &str =
    "source_priority_then_latest_version";
pub const FEDERATED_SEARCH_RESOLUTION_POLICY_LATEST_VERSION: &str =
    "latest_version_then_source_priority";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FederatedSearchPolicy {
    SourcePriority,
    LatestVersion,
}

impl FederatedSearchPolicy {
    fn label(self) -> &'static str {
        match self {
            Self::SourcePriority => FEDERATED_SEARCH_RESOLUTION_POLICY_SOURCE_PRIORITY,
            Self::LatestVersion => FEDERATED_SEARCH_RESOLUTION_POLICY_LATEST_VERSION,
        }
    }
}

#[derive(Clone, Debug)]
struct FederatedSource {
    source_index: usize,
    source_path: String,
    snapshot_id: Option<String>,
    index_root_hash: Option<String>,
    trust_root_hash: Option<String>,
    entries: Vec<RegistryEntry>,
}

#[derive(Clone, Debug)]
struct FederatedSearchPick {
    source_index: usize,
    source_path: String,
    snapshot_id: Option<String>,
    index_root_hash: Option<String>,
    trust_root_hash: Option<String>,
    entry: RegistryEntry,
}

#[derive(Subcommand, Debug)]
pub enum RegistryQueryCommands {
    Versions {
        #[arg(long)]
        index: std::path::PathBuf,
        #[arg(long)]
        lock: Option<std::path::PathBuf>,
        #[arg(long)]
        scope: String,
        #[arg(long)]
        name: String,
        #[arg(long = "include-yanked")]
        include_yanked: bool,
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
    Entry {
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
    Search {
        #[arg(long)]
        index: std::path::PathBuf,
        #[arg(long)]
        lock: Option<std::path::PathBuf>,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long = "include-yanked")]
        include_yanked: bool,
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
    FederatedSearch {
        #[arg(long = "index")]
        indexes: Vec<std::path::PathBuf>,
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long = "include-yanked")]
        include_yanked: bool,
        #[arg(long = "policy", value_enum, default_value_t = FederatedSearchPolicy::SourcePriority)]
        policy: FederatedSearchPolicy,
    },
}

impl RegistryQueryCommands {
    pub fn run(self) -> Result<(), String> {
        match self {
            Self::Versions {
                index,
                lock,
                scope,
                name,
                include_yanked,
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
                run_versions_with_guard(&index, &scope, &name, include_yanked, &guard)
            }
            Self::Entry {
                index,
                lock,
                scope,
                name,
                version,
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
                run_entry_with_guard(&index, &scope, &name, &version, &guard)
            }
            Self::Search {
                index,
                lock,
                query,
                limit,
                include_yanked,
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
                run_search_with_guard(&index, &query, limit, include_yanked, &guard)
            }
            Self::FederatedSearch {
                indexes,
                query,
                limit,
                include_yanked,
                policy,
            } => run_federated_search(&indexes, &query, limit, include_yanked, policy),
        }
    }
}

pub fn run_versions(
    index_path: &Path,
    scope: &str,
    name: &str,
    include_yanked: bool,
) -> Result<(), String> {
    run_versions_with_guard(
        index_path,
        scope,
        name,
        include_yanked,
        &ReadGuardOptions::default(),
    )
}

pub fn run_versions_with_guard(
    index_path: &Path,
    scope: &str,
    name: &str,
    include_yanked: bool,
    guard: &ReadGuardOptions,
) -> Result<(), String> {
    let entries = load_entries_with_guard(index_path, guard)?;
    let payload = build_versions_response(&entries, scope, name, include_yanked)?;
    let text = serde_json::to_string_pretty(&payload).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("versions response serialize failed: {}", e),
            None,
            Some("versions 응답 payload를 점검하세요.".to_string()),
        )
    })?;
    println!("{}", text);
    Ok(())
}

pub fn run_entry(index_path: &Path, scope: &str, name: &str, version: &str) -> Result<(), String> {
    run_entry_with_guard(
        index_path,
        scope,
        name,
        version,
        &ReadGuardOptions::default(),
    )
}

pub fn run_entry_with_guard(
    index_path: &Path,
    scope: &str,
    name: &str,
    version: &str,
    guard: &ReadGuardOptions,
) -> Result<(), String> {
    let entries = load_entries_with_guard(index_path, guard)?;
    let payload = build_entry_response(&entries, scope, name, version)?;
    let text = serde_json::to_string_pretty(&payload).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("entry response serialize failed: {}", e),
            None,
            Some("entry 응답 payload를 점검하세요.".to_string()),
        )
    })?;
    println!("{}", text);
    Ok(())
}

pub fn run_search(
    index_path: &Path,
    query: &str,
    limit: usize,
    include_yanked: bool,
) -> Result<(), String> {
    run_search_with_guard(
        index_path,
        query,
        limit,
        include_yanked,
        &ReadGuardOptions::default(),
    )
}

pub fn run_search_with_guard(
    index_path: &Path,
    query: &str,
    limit: usize,
    include_yanked: bool,
    guard: &ReadGuardOptions,
) -> Result<(), String> {
    let entries = load_entries_with_guard(index_path, guard)?;
    let payload = build_search_response(&entries, query, limit, include_yanked)?;
    let text = serde_json::to_string_pretty(&payload).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("search response serialize failed: {}", e),
            None,
            Some("search 응답 payload를 점검하세요.".to_string()),
        )
    })?;
    println!("{}", text);
    Ok(())
}

fn run_federated_search(
    indexes: &[PathBuf],
    query: &str,
    limit: usize,
    include_yanked: bool,
    policy: FederatedSearchPolicy,
) -> Result<(), String> {
    if indexes.len() < 2 {
        return Err(build_diag(
            "E_REG_FEDERATION_SOURCE_COUNT",
            &format!("need>=2 actual={}", indexes.len()),
            None,
            Some("--index를 최소 2개 이상 지정하세요.".to_string()),
        ));
    }

    let mut sources = Vec::with_capacity(indexes.len());
    for (source_index, index_path) in indexes.iter().enumerate() {
        let (entries, meta) = load_entries_and_meta(index_path)?;
        sources.push(FederatedSource {
            source_index,
            source_path: normalize_index_path(index_path),
            snapshot_id: meta.snapshot_id,
            index_root_hash: meta.index_root_hash,
            trust_root_hash: meta.trust_root_hash,
            entries,
        });
    }

    let payload = build_federated_search_response(&sources, query, limit, include_yanked, policy)?;
    let text = serde_json::to_string_pretty(&payload).map_err(|e| {
        build_diag(
            "E_REG_JSON",
            &format!("federated-search response serialize failed: {}", e),
            None,
            Some("federated-search 응답 payload를 점검하세요.".to_string()),
        )
    })?;
    println!("{}", text);
    Ok(())
}

fn build_versions_response(
    entries: &[RegistryEntry],
    scope: &str,
    name: &str,
    include_yanked: bool,
) -> Result<Value, String> {
    let mut by_version: BTreeMap<String, &RegistryEntry> = BTreeMap::new();
    for entry in entries
        .iter()
        .filter(|e| e.scope == scope && e.name == name)
        .filter(|e| include_yanked || !e.yanked)
    {
        match by_version.get(&entry.version) {
            Some(prev) => {
                if duplicate_entry_rank(entry) < duplicate_entry_rank(prev) {
                    by_version.insert(entry.version.clone(), entry);
                }
            }
            None => {
                by_version.insert(entry.version.clone(), entry);
            }
        }
    }
    let mut versions: Vec<&RegistryEntry> = by_version.values().copied().collect();
    versions.sort_by(|a, b| compare_versions_desc(&a.version, &b.version));
    if versions.is_empty() {
        return Err(build_diag(
            "E_REG_INDEX_NOT_FOUND",
            &format!(
                "scope={} name={} include_yanked={}",
                scope,
                name,
                if include_yanked { 1 } else { 0 }
            ),
            None,
            Some(
                "해당 scope/name이 인덱스에 있는지 확인하거나 include-yanked 조건을 조정하세요."
                    .to_string(),
            ),
        ));
    }
    let rows: Vec<Value> = versions.iter().map(|entry| version_json(entry)).collect();
    Ok(json!({
        "schema": "ddn.registry.package_versions.v1",
        "scope": scope,
        "name": name,
        "versions": rows
    }))
}

fn build_entry_response(
    entries: &[RegistryEntry],
    scope: &str,
    name: &str,
    version: &str,
) -> Result<Value, String> {
    let Some(entry) = select_entry(entries, scope, name, version) else {
        return Err(build_diag(
            "E_REG_INDEX_NOT_FOUND",
            &format!("scope={} name={} version={}", scope, name, version),
            None,
            Some("요청 version이 인덱스에 존재하는지 확인하세요.".to_string()),
        ));
    };
    Ok(index_entry_json(entry))
}

pub fn select_entry<'a>(
    entries: &'a [RegistryEntry],
    scope: &str,
    name: &str,
    version: &str,
) -> Option<&'a RegistryEntry> {
    entries
        .iter()
        .filter(|e| e.scope == scope && e.name == name && e.version == version)
        .min_by_key(|e| duplicate_entry_rank(e))
}

fn build_search_response(
    entries: &[RegistryEntry],
    query: &str,
    limit: usize,
    include_yanked: bool,
) -> Result<Value, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Err(build_diag(
            "E_REG_SEARCH_QUERY",
            "query가 비어 있습니다.",
            None,
            Some("--query <text>를 지정하세요.".to_string()),
        ));
    }
    let mut latest: BTreeMap<(String, String), &RegistryEntry> = BTreeMap::new();
    for entry in entries
        .iter()
        .filter(|e| include_yanked || !e.yanked)
        .filter(|e| {
            format!("{}/{}", e.scope, e.name)
                .to_lowercase()
                .contains(&q)
        })
    {
        let key = (entry.scope.clone(), entry.name.clone());
        match latest.get(&key) {
            Some(prev) => match compare_versions_desc(&entry.version, &prev.version) {
                Ordering::Greater => {
                    continue;
                }
                Ordering::Equal => {
                    if duplicate_entry_rank(entry) < duplicate_entry_rank(prev) {
                        latest.insert(key, entry);
                    }
                }
                Ordering::Less => {
                    latest.insert(key, entry);
                }
            },
            None => {
                latest.insert(key, entry);
            }
        }
    }

    let mut rows: Vec<&RegistryEntry> = latest.values().copied().collect();
    rows.sort_by(|a, b| {
        a.scope
            .cmp(&b.scope)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| compare_versions_desc(&a.version, &b.version))
    });
    if limit > 0 && rows.len() > limit {
        rows.truncate(limit);
    }
    let items: Vec<Value> = rows
        .iter()
        .map(|entry| {
            json!({
                "scope": entry.scope,
                "name": entry.name,
                "latest_version": entry.version,
                "contract": entry.contract,
                "summary": entry.summary.clone().unwrap_or_else(|| format!("{}/{}", entry.scope, entry.name)),
                "yanked": entry.yanked
            })
        })
        .collect();
    Ok(json!({
        "schema": "ddn.registry.search_result.v1",
        "items": items
    }))
}

fn build_federated_search_response(
    sources: &[FederatedSource],
    query: &str,
    limit: usize,
    include_yanked: bool,
    policy: FederatedSearchPolicy,
) -> Result<Value, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Err(build_diag(
            "E_REG_SEARCH_QUERY",
            "query가 비어 있습니다.",
            None,
            Some("--query <text>를 지정하세요.".to_string()),
        ));
    }
    let mut latest: BTreeMap<(String, String), FederatedSearchPick> = BTreeMap::new();
    for source in sources {
        for entry in source
            .entries
            .iter()
            .filter(|e| include_yanked || !e.yanked)
        {
            if !format!("{}/{}", entry.scope, entry.name)
                .to_lowercase()
                .contains(&q)
            {
                continue;
            }
            let key = (entry.scope.clone(), entry.name.clone());
            let candidate = FederatedSearchPick {
                source_index: source.source_index,
                source_path: source.source_path.clone(),
                snapshot_id: source.snapshot_id.clone(),
                index_root_hash: source.index_root_hash.clone(),
                trust_root_hash: source.trust_root_hash.clone(),
                entry: entry.clone(),
            };
            match latest.get(&key) {
                Some(prev) => {
                    if prefer_federated_candidate(&candidate, prev, policy) {
                        latest.insert(key, candidate);
                    }
                }
                None => {
                    latest.insert(key, candidate);
                }
            }
        }
    }
    let mut rows: Vec<FederatedSearchPick> = latest.values().cloned().collect();
    rows.sort_by(|a, b| {
        a.entry
            .scope
            .cmp(&b.entry.scope)
            .then_with(|| a.entry.name.cmp(&b.entry.name))
            .then_with(|| compare_versions_desc(&a.entry.version, &b.entry.version))
            .then_with(|| a.source_index.cmp(&b.source_index))
            .then_with(|| a.source_path.cmp(&b.source_path))
    });
    if limit > 0 && rows.len() > limit {
        rows.truncate(limit);
    }

    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "scope": row.entry.scope,
                "name": row.entry.name,
                "latest_version": row.entry.version,
                "contract": row.entry.contract,
                "summary": row.entry.summary.clone().unwrap_or_else(|| format!("{}/{}", row.entry.scope, row.entry.name)),
                "yanked": row.entry.yanked,
                "source_index": row.source_index,
                "source_path": row.source_path,
                "source_snapshot_id": row.snapshot_id,
                "source_index_root_hash": row.index_root_hash,
                "source_trust_root_hash": row.trust_root_hash,
            })
        })
        .collect();
    Ok(json!({
        "schema": "ddn.registry.federated_search_result.v1",
        "source_count": sources.len(),
        "resolution_policy": policy.label(),
        "items": items
    }))
}

fn prefer_federated_candidate(
    candidate: &FederatedSearchPick,
    current: &FederatedSearchPick,
    policy: FederatedSearchPolicy,
) -> bool {
    let version_order = compare_versions_desc(&candidate.entry.version, &current.entry.version);
    match policy {
        FederatedSearchPolicy::SourcePriority => {
            if candidate.source_index != current.source_index {
                return candidate.source_index < current.source_index;
            }
            if version_order != Ordering::Equal {
                return version_order == Ordering::Less;
            }
        }
        FederatedSearchPolicy::LatestVersion => {
            if version_order != Ordering::Equal {
                return version_order == Ordering::Less;
            }
            if candidate.source_index != current.source_index {
                return candidate.source_index < current.source_index;
            }
        }
    }
    let rank_candidate = duplicate_entry_rank(&candidate.entry);
    let rank_current = duplicate_entry_rank(&current.entry);
    if rank_candidate != rank_current {
        return rank_candidate < rank_current;
    }
    candidate.source_path < current.source_path
}

fn normalize_index_path(path: &Path) -> String {
    let raw = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .replace('\\', "/");
    if cfg!(windows) {
        raw.to_ascii_lowercase()
    } else {
        raw
    }
}

fn version_json(entry: &RegistryEntry) -> Value {
    json!({
        "version": entry.version,
        "archive_sha256": entry.archive_sha256,
        "contract": entry.contract,
        "detmath_seal_hash": entry.detmath_seal_hash,
        "min_runtime": entry.min_runtime,
        "dependencies": entry.dependencies,
        "download_url": entry.download_url,
        "published_at": entry.published_at,
        "yanked": entry.yanked,
        "yanked_at": entry.yanked_at,
        "yank_reason_code": entry.yank_reason_code,
        "yank_note": entry.yank_note
    })
}

pub fn compare_versions_desc(left: &str, right: &str) -> Ordering {
    match (parse_semver(left), parse_semver(right)) {
        (Some(a), Some(b)) => b.cmp(&a).then_with(|| right.cmp(left)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => right.cmp(left),
    }
}

fn parse_semver(version: &str) -> Option<(u64, u64, u64)> {
    let clean = version.strip_prefix('v').unwrap_or(version);
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entries() -> Vec<RegistryEntry> {
        vec![
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: Some("sha256:a".to_string()),
                contract: Some("D-STRICT".to_string()),
                detmath_seal_hash: Some("sha256:seal".to_string()),
                min_runtime: Some("20.6.29".to_string()),
                dependencies: None,
                download_url: Some("https://registry/1".to_string()),
                published_at: Some("2026-02-19T00:00:00Z".to_string()),
                summary: Some("역학".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.31".to_string(),
                archive_sha256: Some("sha256:b".to_string()),
                contract: Some("D-STRICT".to_string()),
                detmath_seal_hash: Some("sha256:seal".to_string()),
                min_runtime: Some("20.6.29".to_string()),
                dependencies: None,
                download_url: Some("https://registry/2".to_string()),
                published_at: Some("2026-02-20T00:00:00Z".to_string()),
                summary: Some("역학".to_string()),
                yanked: true,
                yanked_at: Some("2026-02-21T00:00:00Z".to_string()),
                yank_reason_code: Some("broken".to_string()),
                yank_note: Some("test".to_string()),
            },
            RegistryEntry {
                scope: "나눔".to_string(),
                name: "파동".to_string(),
                version: "1.0.0".to_string(),
                archive_sha256: Some("sha256:c".to_string()),
                contract: Some("D-APPROX".to_string()),
                detmath_seal_hash: None,
                min_runtime: Some("20.6.29".to_string()),
                dependencies: None,
                download_url: Some("https://registry/3".to_string()),
                published_at: Some("2026-02-18T00:00:00Z".to_string()),
                summary: Some("파동".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
        ]
    }

    #[test]
    fn versions_excludes_yanked_by_default() {
        let out =
            build_versions_response(&sample_entries(), "표준", "역학", false).expect("versions");
        let rows = out
            .get("versions")
            .and_then(|v| v.as_array())
            .expect("versions array");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].get("version").and_then(|v| v.as_str()),
            Some("20.6.30")
        );
    }

    #[test]
    fn versions_include_yanked_deduplicates_same_version_prefers_non_yanked() {
        let entries = vec![
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: Some("sha256:a-y".to_string()),
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("역학".to_string()),
                yanked: true,
                yanked_at: Some("2026-02-20T00:00:00Z".to_string()),
                yank_reason_code: Some("policy".to_string()),
                yank_note: None,
            },
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: Some("sha256:a-n".to_string()),
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("역학".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
        ];
        let out = build_versions_response(&entries, "표준", "역학", true).expect("versions");
        let rows = out
            .get("versions")
            .and_then(|v| v.as_array())
            .expect("versions array");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].get("version").and_then(|v| v.as_str()),
            Some("20.6.30")
        );
        assert_eq!(rows[0].get("yanked").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            rows[0].get("archive_sha256").and_then(|v| v.as_str()),
            Some("sha256:a-n")
        );
    }

    #[test]
    fn versions_duplicate_same_version_same_state_is_order_independent() {
        let a = RegistryEntry {
            scope: "표준".to_string(),
            name: "역학".to_string(),
            version: "20.6.30".to_string(),
            archive_sha256: Some("sha256:a".to_string()),
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: Some("https://registry/a".to_string()),
            published_at: Some("2026-02-19T00:00:00Z".to_string()),
            summary: Some("가".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        };
        let b = RegistryEntry {
            scope: "표준".to_string(),
            name: "역학".to_string(),
            version: "20.6.30".to_string(),
            archive_sha256: Some("sha256:b".to_string()),
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: Some("https://registry/b".to_string()),
            published_at: Some("2026-02-19T00:00:00Z".to_string()),
            summary: Some("나".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        };

        let out_ab = build_versions_response(&vec![b.clone(), a.clone()], "표준", "역학", true)
            .expect("versions ab");
        let rows_ab = out_ab
            .get("versions")
            .and_then(|v| v.as_array())
            .expect("versions array");
        let out_ba = build_versions_response(&vec![a.clone(), b.clone()], "표준", "역학", true)
            .expect("versions ba");
        let rows_ba = out_ba
            .get("versions")
            .and_then(|v| v.as_array())
            .expect("versions array");

        assert_eq!(rows_ab.len(), 1);
        assert_eq!(rows_ba.len(), 1);
        assert_eq!(
            rows_ab[0].get("archive_sha256").and_then(|v| v.as_str()),
            Some("sha256:a")
        );
        assert_eq!(
            rows_ba[0].get("archive_sha256").and_then(|v| v.as_str()),
            Some("sha256:a")
        );
    }

    #[test]
    fn entry_lookup_returns_exact_version() {
        let out =
            build_entry_response(&sample_entries(), "표준", "역학", "20.6.31").expect("entry");
        assert_eq!(
            out.get("schema").and_then(|v| v.as_str()),
            Some("ddn.registry.index_entry.v1")
        );
        assert_eq!(out.get("yanked").and_then(|v| v.as_bool()), Some(true));
    }

    #[test]
    fn entry_lookup_prefers_non_yanked_when_duplicate_pin_exists() {
        let entries = vec![
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: Some("sha256:y".to_string()),
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("역학".to_string()),
                yanked: true,
                yanked_at: Some("2026-02-20T00:00:00Z".to_string()),
                yank_reason_code: Some("policy".to_string()),
                yank_note: None,
            },
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: Some("sha256:n".to_string()),
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("역학".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
        ];
        let out = build_entry_response(&entries, "표준", "역학", "20.6.30").expect("entry");
        assert_eq!(out.get("yanked").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(
            out.get("archive_sha256").and_then(|v| v.as_str()),
            Some("sha256:n")
        );
    }

    #[test]
    fn entry_lookup_same_state_duplicate_is_order_independent() {
        let a = RegistryEntry {
            scope: "표준".to_string(),
            name: "역학".to_string(),
            version: "20.6.30".to_string(),
            archive_sha256: Some("sha256:a".to_string()),
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: Some("https://registry/a".to_string()),
            published_at: Some("2026-02-19T00:00:00Z".to_string()),
            summary: Some("가".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        };
        let b = RegistryEntry {
            scope: "표준".to_string(),
            name: "역학".to_string(),
            version: "20.6.30".to_string(),
            archive_sha256: Some("sha256:b".to_string()),
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: Some("https://registry/b".to_string()),
            published_at: Some("2026-02-19T00:00:00Z".to_string()),
            summary: Some("나".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        };

        let out_ab = build_entry_response(&vec![b.clone(), a.clone()], "표준", "역학", "20.6.30")
            .expect("entry ab");
        let out_ba = build_entry_response(&vec![a.clone(), b.clone()], "표준", "역학", "20.6.30")
            .expect("entry ba");

        assert_eq!(
            out_ab.get("archive_sha256").and_then(|v| v.as_str()),
            Some("sha256:a")
        );
        assert_eq!(
            out_ba.get("archive_sha256").and_then(|v| v.as_str()),
            Some("sha256:a")
        );
    }

    #[test]
    fn search_builds_latest_items_with_limit() {
        let out = build_search_response(&sample_entries(), "학", 1, false).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].get("latest_version").and_then(|v| v.as_str()),
            Some("20.6.30")
        );
    }

    #[test]
    fn search_includes_yanked_latest_when_include_yanked_true() {
        let out = build_search_response(&sample_entries(), "학", 10, true).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        let row = items
            .iter()
            .find(|item| {
                item.get("scope").and_then(|v| v.as_str()) == Some("표준")
                    && item.get("name").and_then(|v| v.as_str()) == Some("역학")
            })
            .expect("표준/역학 row");
        assert_eq!(
            row.get("latest_version").and_then(|v| v.as_str()),
            Some("20.6.31")
        );
        assert_eq!(row.get("yanked").and_then(|v| v.as_bool()), Some(true));
    }

    #[test]
    fn search_limit_zero_means_unbounded() {
        let mut entries = sample_entries();
        entries.push(RegistryEntry {
            scope: "표준".to_string(),
            name: "화학".to_string(),
            version: "1.0.0".to_string(),
            archive_sha256: Some("sha256:d".to_string()),
            contract: Some("D-STRICT".to_string()),
            detmath_seal_hash: None,
            min_runtime: Some("20.6.29".to_string()),
            dependencies: None,
            download_url: Some("https://registry/4".to_string()),
            published_at: Some("2026-02-18T00:00:00Z".to_string()),
            summary: Some("화학".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        });

        let out = build_search_response(&entries, "학", 0, false).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn search_latest_version_prefers_higher_semver() {
        let entries = vec![
            RegistryEntry {
                scope: "표준".to_string(),
                name: "대수".to_string(),
                version: "1.2.0".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("대수".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
            RegistryEntry {
                scope: "표준".to_string(),
                name: "대수".to_string(),
                version: "1.10.0".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("대수".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
        ];
        let out = build_search_response(&entries, "대수", 10, false).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].get("latest_version").and_then(|v| v.as_str()),
            Some("1.10.0")
        );
    }

    #[test]
    fn search_same_latest_version_prefers_non_yanked() {
        let entries = vec![
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("역학".to_string()),
                yanked: true,
                yanked_at: Some("2026-02-20T00:00:00Z".to_string()),
                yank_reason_code: Some("policy".to_string()),
                yank_note: None,
            },
            RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "20.6.30".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("역학".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            },
        ];
        let out = build_search_response(&entries, "역", 20, true).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].get("latest_version").and_then(|v| v.as_str()),
            Some("20.6.30")
        );
        assert_eq!(
            items[0].get("yanked").and_then(|v| v.as_bool()),
            Some(false)
        );
    }

    #[test]
    fn search_same_latest_version_same_state_is_order_independent() {
        let a = RegistryEntry {
            scope: "표준".to_string(),
            name: "역학".to_string(),
            version: "20.6.30".to_string(),
            archive_sha256: Some("sha256:a".to_string()),
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: Some("https://registry/a".to_string()),
            published_at: Some("2026-02-19T00:00:00Z".to_string()),
            summary: Some("가".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        };
        let b = RegistryEntry {
            scope: "표준".to_string(),
            name: "역학".to_string(),
            version: "20.6.30".to_string(),
            archive_sha256: Some("sha256:b".to_string()),
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: Some("https://registry/b".to_string()),
            published_at: Some("2026-02-19T00:00:00Z".to_string()),
            summary: Some("나".to_string()),
            yanked: false,
            yanked_at: None,
            yank_reason_code: None,
            yank_note: None,
        };

        let out_ab =
            build_search_response(&vec![b.clone(), a.clone()], "역", 20, true).expect("search ab");
        let items_ab = out_ab
            .get("items")
            .and_then(|v| v.as_array())
            .expect("items");
        let out_ba =
            build_search_response(&vec![a.clone(), b.clone()], "역", 20, true).expect("search ba");
        let items_ba = out_ba
            .get("items")
            .and_then(|v| v.as_array())
            .expect("items");

        assert_eq!(items_ab.len(), 1);
        assert_eq!(items_ba.len(), 1);
        assert_eq!(
            items_ab[0].get("summary").and_then(|v| v.as_str()),
            Some("가")
        );
        assert_eq!(
            items_ba[0].get("summary").and_then(|v| v.as_str()),
            Some("가")
        );
    }

    #[test]
    fn search_yanked_only_returns_empty_items_without_include_yanked() {
        let entries = vec![RegistryEntry {
            scope: "표준".to_string(),
            name: "열역학".to_string(),
            version: "1.0.0".to_string(),
            archive_sha256: None,
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: None,
            published_at: None,
            summary: Some("열역학".to_string()),
            yanked: true,
            yanked_at: Some("2026-02-20T00:00:00Z".to_string()),
            yank_reason_code: Some("policy".to_string()),
            yank_note: None,
        }];
        let out = build_search_response(&entries, "열", 20, false).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert!(items.is_empty());
    }

    #[test]
    fn search_yanked_only_returns_item_with_include_yanked() {
        let entries = vec![RegistryEntry {
            scope: "표준".to_string(),
            name: "열역학".to_string(),
            version: "1.0.0".to_string(),
            archive_sha256: None,
            contract: None,
            detmath_seal_hash: None,
            min_runtime: None,
            dependencies: None,
            download_url: None,
            published_at: None,
            summary: Some("열역학".to_string()),
            yanked: true,
            yanked_at: Some("2026-02-20T00:00:00Z".to_string()),
            yank_reason_code: Some("policy".to_string()),
            yank_note: None,
        }];
        let out = build_search_response(&entries, "열", 20, true).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].get("yanked").and_then(|v| v.as_bool()), Some(true));
    }

    #[test]
    fn search_no_match_returns_empty_items() {
        let out =
            build_search_response(&sample_entries(), "없는꾸러미", 20, false).expect("search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert!(items.is_empty());
    }

    #[test]
    fn federated_search_source_priority_prefers_first_source() {
        let source_a = FederatedSource {
            source_index: 0,
            source_path: "a/index.json".to_string(),
            snapshot_id: Some("snap-a".to_string()),
            index_root_hash: Some("sha256:a".to_string()),
            trust_root_hash: Some("sha256:ta".to_string()),
            entries: vec![RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "1.0.0".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("A".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            }],
        };
        let source_b = FederatedSource {
            source_index: 1,
            source_path: "b/index.json".to_string(),
            snapshot_id: Some("snap-b".to_string()),
            index_root_hash: Some("sha256:b".to_string()),
            trust_root_hash: Some("sha256:tb".to_string()),
            entries: vec![RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "9.9.9".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("B".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            }],
        };

        let out = build_federated_search_response(
            &[source_a, source_b],
            "역",
            20,
            false,
            FederatedSearchPolicy::SourcePriority,
        )
        .expect("federated-search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].get("summary").and_then(|v| v.as_str()), Some("A"));
        assert_eq!(
            items[0].get("source_index").and_then(|v| v.as_u64()),
            Some(0)
        );
        assert_eq!(
            items[0].get("source_snapshot_id").and_then(|v| v.as_str()),
            Some("snap-a")
        );
    }

    #[test]
    fn federated_search_latest_version_prefers_higher_version() {
        let source_a = FederatedSource {
            source_index: 0,
            source_path: "a/index.json".to_string(),
            snapshot_id: None,
            index_root_hash: None,
            trust_root_hash: None,
            entries: vec![RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "1.0.0".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("A".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            }],
        };
        let source_b = FederatedSource {
            source_index: 1,
            source_path: "b/index.json".to_string(),
            snapshot_id: None,
            index_root_hash: None,
            trust_root_hash: None,
            entries: vec![RegistryEntry {
                scope: "표준".to_string(),
                name: "역학".to_string(),
                version: "2.0.0".to_string(),
                archive_sha256: None,
                contract: None,
                detmath_seal_hash: None,
                min_runtime: None,
                dependencies: None,
                download_url: None,
                published_at: None,
                summary: Some("B".to_string()),
                yanked: false,
                yanked_at: None,
                yank_reason_code: None,
                yank_note: None,
            }],
        };

        let out = build_federated_search_response(
            &[source_a, source_b],
            "역",
            20,
            false,
            FederatedSearchPolicy::LatestVersion,
        )
        .expect("federated-search");
        let items = out.get("items").and_then(|v| v.as_array()).expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].get("summary").and_then(|v| v.as_str()), Some("B"));
        assert_eq!(
            items[0].get("source_index").and_then(|v| v.as_u64()),
            Some(1)
        );
    }

}
