use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::artifact_output::{
    existing_input_output_alias, require_file_artifact_target, write_text_artifact_atomic,
};
use crate::canon;
use crate::preprocess::validate_no_legacy_frontdoor_surface;

#[derive(Serialize)]
struct SourceSnapshot {
    path: String,
    canonical_source_hash: String,
    control_plan_hash: String,
    warning_count: usize,
}

#[derive(Serialize)]
struct DiffValue {
    canon: String,
}

#[derive(Serialize)]
struct SemanticChange {
    id: String,
    axis: String,
    role: String,
    subject: String,
    before: DiffValue,
    after: DiffValue,
    korean: String,
    applies_as: String,
}

#[derive(Serialize)]
struct Coverage {
    control_init: &'static str,
    control_range: &'static str,
    control_step: &'static str,
    settings: &'static str,
    seum_relations: &'static str,
    solveplan: &'static str,
    mageum: &'static str,
    first_state_hash_divergence: &'static str,
}

#[derive(Serialize)]
pub struct RunSnapshot {
    pub state_hash: String,
    pub trace_hash: String,
}

#[derive(Serialize)]
struct ExecutionPreview {
    engine: &'static str,
    madi: u64,
    baseline: RunSnapshot,
    candidate: RunSnapshot,
    state_hash_equal: bool,
    trace_hash_equal: bool,
    first_divergence_madi: Option<u64>,
    first_divergence_status: &'static str,
}

#[derive(Serialize)]
struct ReviewBoundary {
    requires_human_confirmation: bool,
    approval_event_required: bool,
    rejection_event_supported: bool,
    auto_apply: bool,
    file_write: bool,
    runtime_ast_persisted: bool,
}

#[derive(Serialize)]
struct FalseClaims {
    ai_call: bool,
    automatic_authority: bool,
    automatic_apply: bool,
    file_write: bool,
    full_ast_diff: bool,
    solveplan_diff: bool,
    first_divergence_madi: bool,
}

#[derive(Serialize)]
struct WorldDiffArtifact {
    schema: &'static str,
    status: &'static str,
    authority: &'static str,
    world_id: String,
    candidate_origin: String,
    baseline: SourceSnapshot,
    candidate: SourceSnapshot,
    coverage: Coverage,
    change_count: usize,
    changes: Vec<SemanticChange>,
    summary_ko: Vec<String>,
    execution_preview: Option<ExecutionPreview>,
    review: ReviewBoundary,
    false_claims: FalseClaims,
}

struct CanonSnapshot {
    source: SourceSnapshot,
    controls: BTreeMap<String, Value>,
}

fn sha256_text(text: &str) -> String {
    format!("sha256:{:x}", Sha256::digest(text.as_bytes()))
}

fn normalized_path(path: &Path) -> String {
    let display = if path.is_absolute() {
        std::env::current_dir()
            .ok()
            .and_then(|cwd| path.strip_prefix(cwd).ok().map(Path::to_path_buf))
            .unwrap_or_else(|| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    display.to_string_lossy().replace('\\', "/")
}

fn canon_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "-".to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => serde_json::to_string(other).unwrap_or_else(|_| "-".to_string()),
    }
}

#[doc(hidden)]
pub struct CanonicalWorldSource {
    pub ddn: String,
    pub control_plan_json: String,
    pub warning_count: usize,
}

fn canonicalize(source: &str) -> Result<CanonicalWorldSource, String> {
    let output = canon::canonicalize_v25_with_maegim_plan(source).map_err(|err| err.to_string())?;
    Ok(CanonicalWorldSource {
        ddn: output.ddn,
        control_plan_json: output.maegim_control_json,
        warning_count: output.warnings.len(),
    })
}

fn snapshot(
    path: &Path,
    source: &str,
    canonicalize_source: fn(&str) -> Result<CanonicalWorldSource, String>,
) -> Result<CanonSnapshot, String> {
    validate_no_legacy_frontdoor_surface(source)?;
    let output = canonicalize_source(source)?;
    let plan: Value = serde_json::from_str(&output.control_plan_json)
        .map_err(|err| format!("E_WORLD_DIFF_CONTROL_PLAN {}", err))?;
    let controls = plan
        .get("controls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row.get("name")?.as_str()?.trim();
            (!name.is_empty()).then(|| (name.to_string(), row.clone()))
        })
        .collect();
    Ok(CanonSnapshot {
        source: SourceSnapshot {
            path: normalized_path(path),
            canonical_source_hash: sha256_text(&output.ddn),
            control_plan_hash: sha256_text(&output.control_plan_json),
            warning_count: output.warning_count,
        },
        controls,
    })
}

fn push_change(
    changes: &mut Vec<SemanticChange>,
    axis: &str,
    role: &str,
    subject: &str,
    before: String,
    after: String,
    korean_axis: &str,
    applies_as: &str,
) {
    if before == after {
        return;
    }
    changes.push(SemanticChange {
        id: format!("{}:{}", axis, subject),
        axis: axis.to_string(),
        role: role.to_string(),
        subject: subject.to_string(),
        before: DiffValue {
            canon: before.clone(),
        },
        after: DiffValue {
            canon: after.clone(),
        },
        korean: format!("채비 {} {}: {} -> {}", subject, korean_axis, before, after),
        applies_as: applies_as.to_string(),
    });
}

fn semantic_changes(
    baseline: &BTreeMap<String, Value>,
    candidate: &BTreeMap<String, Value>,
) -> Vec<SemanticChange> {
    let names: BTreeSet<String> = baseline.keys().chain(candidate.keys()).cloned().collect();
    let mut changes = Vec::new();
    for name in names {
        let before = baseline.get(&name);
        let after = candidate.get(&name);
        if before.is_none() || after.is_none() {
            push_change(
                &mut changes,
                if before.is_none() {
                    "control_added"
                } else {
                    "control_removed"
                },
                "control",
                &name,
                if before.is_none() {
                    "-".to_string()
                } else {
                    "있음".to_string()
                },
                if after.is_none() {
                    "-".to_string()
                } else {
                    "있음".to_string()
                },
                "존재",
                "control_structure",
            );
            continue;
        }
        let before = before.expect("checked");
        let after = after.expect("checked");
        push_change(
            &mut changes,
            "control_init",
            "constant",
            &name,
            canon_text(before.get("init_expr_canon")),
            canon_text(after.get("init_expr_canon")),
            "기본값",
            "control_value",
        );
        push_change(
            &mut changes,
            "control_range",
            "range",
            &name,
            canon_text(before.get("range")),
            canon_text(after.get("range")),
            "범위",
            "control_contract",
        );
        push_change(
            &mut changes,
            "control_step",
            "step",
            &name,
            canon_text(before.get("step_expr_canon")),
            canon_text(after.get("step_expr_canon")),
            "간격",
            "control_contract",
        );
        let before_type = format!(
            "{}:{}",
            canon_text(before.get("decl_kind")),
            canon_text(before.get("type_name"))
        );
        let after_type = format!(
            "{}:{}",
            canon_text(after.get("decl_kind")),
            canon_text(after.get("type_name"))
        );
        push_change(
            &mut changes,
            "control_type",
            "type",
            &name,
            before_type,
            after_type,
            "자료형",
            "control_contract",
        );
    }
    changes
}

fn build_artifact<F>(
    baseline_path: &Path,
    baseline_source: &str,
    candidate_path: &Path,
    candidate_source: &str,
    madi: Option<u64>,
    world_id: &str,
    candidate_origin: &str,
    canonicalize_source: fn(&str) -> Result<CanonicalWorldSource, String>,
    run_snapshot: &mut F,
) -> Result<WorldDiffArtifact, String>
where
    F: FnMut(&Path, &str, u64) -> Result<RunSnapshot, String>,
{
    let baseline = snapshot(baseline_path, baseline_source, canonicalize_source)?;
    let candidate = snapshot(candidate_path, candidate_source, canonicalize_source)?;
    let changes = semantic_changes(&baseline.controls, &candidate.controls);
    let summary_ko = if changes.is_empty() {
        vec!["세계 조절 규칙의 뜻 단위 변경이 없습니다.".to_string()]
    } else {
        changes.iter().map(|change| change.korean.clone()).collect()
    };
    let execution_preview = match madi {
        Some(madi) => {
            let baseline_run = run_snapshot(baseline_path, baseline_source, madi)?;
            let candidate_run = run_snapshot(candidate_path, candidate_source, madi)?;
            Some(ExecutionPreview {
                engine: "ddonirang-tool",
                madi,
                state_hash_equal: baseline_run.state_hash == candidate_run.state_hash,
                trace_hash_equal: baseline_run.trace_hash == candidate_run.trace_hash,
                baseline: baseline_run,
                candidate: candidate_run,
                first_divergence_madi: None,
                first_divergence_status: "not_computed",
            })
        }
        None => None,
    };
    Ok(WorldDiffArtifact {
        schema: "ddn.world_diff.v1",
        status: if changes.is_empty() {
            "no_change"
        } else {
            "candidate_preview"
        },
        authority: "none",
        world_id: world_id.trim().to_string(),
        candidate_origin: candidate_origin.trim().to_string(),
        baseline: baseline.source,
        candidate: candidate.source,
        coverage: Coverage {
            control_init: "landed",
            control_range: "landed",
            control_step: "landed",
            settings: "not_compared",
            seum_relations: "not_compared",
            solveplan: "not_compared",
            mageum: "not_compared",
            first_state_hash_divergence: "not_computed",
        },
        change_count: changes.len(),
        changes,
        summary_ko,
        execution_preview,
        review: ReviewBoundary {
            requires_human_confirmation: true,
            approval_event_required: true,
            rejection_event_supported: true,
            auto_apply: false,
            file_write: false,
            runtime_ast_persisted: false,
        },
        false_claims: FalseClaims {
            ai_call: false,
            automatic_authority: false,
            automatic_apply: false,
            file_write: false,
            full_ast_diff: false,
            solveplan_diff: false,
            first_divergence_madi: false,
        },
    })
}

pub fn run<F>(
    baseline: &Path,
    candidate: &Path,
    out: Option<&Path>,
    madi: Option<u64>,
    world_id: &str,
    candidate_origin: &str,
    run_snapshot: F,
) -> Result<(), String>
where
    F: FnMut(&Path, &str, u64) -> Result<RunSnapshot, String>,
{
    let text = render_world_diff(
        baseline, candidate, madi, world_id, candidate_origin, canonicalize, run_snapshot,
    )?;
    if let Some(path) = out {
        if existing_input_output_alias(baseline, path) || existing_input_output_alias(candidate, path) {
            return Err("E_CLI_OUTPUT_ALIASES_INPUT: 세계 차이의 출력 경로가 입력 파일과 같습니다".into());
        }
        require_file_artifact_target(path)?;
        write_text_artifact_atomic(path, &text)?;
    } else {
        print!("{text}");
    }
    Ok(())
}

#[doc(hidden)]
pub fn render_world_diff<F>(
    baseline: &Path,
    candidate: &Path,
    madi: Option<u64>,
    world_id: &str,
    candidate_origin: &str,
    canonicalize_source: fn(&str) -> Result<CanonicalWorldSource, String>,
    mut run_snapshot: F,
) -> Result<String, String>
where
    F: FnMut(&Path, &str, u64) -> Result<RunSnapshot, String>,
{
    let baseline_source = fs::read_to_string(baseline)
        .map_err(|err| format!("E_WORLD_DIFF_READ {}: {}", baseline.display(), err))?;
    let candidate_source = fs::read_to_string(candidate)
        .map_err(|err| format!("E_WORLD_DIFF_READ {}: {}", candidate.display(), err))?;
    let artifact = build_artifact(
        baseline,
        &baseline_source,
        candidate,
        &candidate_source,
        madi,
        world_id,
        candidate_origin,
        canonicalize_source,
        &mut run_snapshot,
    )?;
    let text = serde_json::to_string_pretty(&artifact)
        .map_err(|err| format!("E_WORLD_DIFF_JSON {}", err))?
        + "\n";
    Ok(text)
}
