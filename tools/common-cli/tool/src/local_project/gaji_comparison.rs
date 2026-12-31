use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Comparison {
    source: VirtualProjectSource,
    expected_source_sha256: String,
    expected_lock_sha256: String,
    alias: String,
    artifact: LocalGajiArtifact,
    #[serde(default)]
    examples: Vec<VirtualProjectSource>,
    #[serde(default)]
    last: Option<JsonValue>,
}

pub fn build_gaji_comparison_json(input: &str) -> Result<String, LocalProjectError> {
    let request: Comparison = serde_json::from_str(input)
        .map_err(|e| LocalProjectError::new("E_GAJI_COMPARE_JSON", e.to_string()))?;
    Ok(to_canonical_json_line(&compare(request, || false)?))
}

// The plan owns the copy. Never return an installable source or change the lock
// of the caller. The previous answer comes from the supplied run, not a rerun.
fn preview(
    source: &VirtualProjectSource, alias: &str, artifact: &LocalGajiArtifact,
    expected_source: &str, expected_lock: &str,
) -> Result<(GajiLifecyclePlan, LocalGajiArtifact), LocalProjectError> {
    let graph = build_project_graph(source.clone())?;
    let path = graph.gaji_aliases.get(alias)
        .ok_or_else(|| LocalProjectError::new("E_GAJI_ALIAS_MISSING", "설치한 가지 이름을 확인하세요."))?;
    let old = installed_artifact_from_source(source, gaji_id_from_vendor_path(path)?)?;
    if old.gaji_id != artifact.gaji_id || old.version == artifact.version {
        return Err(LocalProjectError::new("E_GAJI_COMPARE_VERSION", "같은 가지의 다른 판을 골라 주세요."));
    }
    let lock = build_project_gaji_lock(source.clone(), true)?;
    if lock.lock_sha256 != expected_lock {
        return Err(LocalProjectError::new("E_GAJI_LIFECYCLE_LOCK_STALE", "작품의 잠금이 달라졌습니다."));
    }
    let plan = build_gaji_lifecycle_plan(GajiLifecyclePlanRequest {
        schema: GAJI_LIFECYCLE_PLAN_SCHEMA.into(),
        source: source.clone(), expected_source_sha256: expected_source.into(),
        expected_lock_sha256: Some(expected_lock.into()),
        operation: GajiLifecycleOperation::Update { alias: alias.into(), artifact: artifact.clone() },
    })?;
    Ok((plan, old))
}

fn result_view(summary: &JsonValue) -> Option<JsonValue> {
    if summary["schema"].as_str()? != LOCAL_PROJECT_RUN_SUMMARY_SCHEMA
        || !summary["runtime_final_row"].is_object()
        || !summary["runtime_output_log_texts"].as_array()?.iter().all(JsonValue::is_string)
        || !summary["output_rows"].is_array()
        || !summary["runtime_state_hash"].as_str()?.starts_with("blake3:")
        || !summary["host_resource_receipt"].is_null()
    { return None; }
    Some(json!({
        "final_row": summary["runtime_final_row"],
        "texts": summary["runtime_output_log_texts"],
        "rows": summary["output_rows"],
        "state_hash": summary["runtime_state_hash"],
    }))
}

fn run_copy(source: VirtualProjectSource) -> Result<JsonValue, LocalProjectError> {
    let run = build_project_run_summary_with_supported_profile(source, "", false, true)?;
    result_view(&json!(run)).ok_or_else(|| LocalProjectError::new(
        "E_GAJI_COMPARE_RESULT", "마지막 결과를 읽지 못했습니다."))
}

fn pair(before: JsonValue, after: JsonValue) -> JsonValue {
    // The state hash is evidence, not a substitute for the observed answers.
    let equal = ["final_row", "texts", "rows"].iter().all(|k| before[*k] == after[*k]);
    json!({"before":before, "after":after, "equal":equal})
}

pub(super) fn compare(request: Comparison, mut stopped: impl FnMut() -> bool)
    -> Result<JsonValue, LocalProjectError>
{
    let (plan, old) = preview(&request.source, &request.alias, &request.artifact,
        &request.expected_source_sha256, &request.expected_lock_sha256)?;
    let graph = build_project_graph(request.source.clone())?;
    let mut report = json!({
        "schema":"ddn.gaji_comparison.v1", "alias":request.alias, "gaji_id":old.gaji_id,
        "current_version":old.version, "candidate_version":request.artifact.version,
        "source_sha256":plan.before_source_sha256, "lock_sha256":plan.before_lock_sha256,
        "candidate_source_sha256":plan.after_source_sha256,
        "candidate_lock_sha256":plan.after_lock_sha256,
        "example_count":request.examples.len(), "examples":[], "work":null,
        "line":"견주기를 마치지 못했습니다. 지금 판을 유지합니다.",
        "status":"incomplete", "unseen":[], "changed":false
    });
    let mut unseen = Vec::new();
    if request.examples.is_empty() { unseen.push("가지 예 없음"); }
    let previous = request.last.as_ref().and_then(|last| {
        if last["project_graph_sha256"].as_str()? != graph.project_graph_sha256
            || last["lock_sha256"].as_str()? != request.expected_lock_sha256
            || Some(last["target"].as_str()?) != graph.start_definition.as_deref()
        { return None; }
        result_view(last)
    });
    if previous.is_none() { unseen.push("이 작품의 마지막 결과 없음 또는 불일치"); }
    let mut different = false;
    let mut interrupted = false;
    for (index, source) in request.examples.iter().enumerate() {
        if stopped() { interrupted = true; break; }
        let example = (|| {
            let lock = build_project_gaji_lock(source.clone(), true)?;
            let (copy, installed) = preview(source, &request.alias, &request.artifact,
                &virtual_project_source_sha256(source)?, &lock.lock_sha256)?;
            if to_canonical_json_line(&installed) != to_canonical_json_line(&old) {
                return Err(LocalProjectError::new("E_GAJI_COMPARE_EXAMPLE", "예에 설치한 판이 다릅니다."));
            }
            let before = run_copy(source.clone())?;
            if stopped() { return Ok(json!({"before":before,"after":null})); }
            Ok(pair(before, run_copy(copy.project_source)?))
        })();
        match example {
            Ok(mut row) => {
                row["index"] = json!(index);
                if row["after"].is_null() { interrupted = true; }
                different |= row["equal"] == false;
                report["examples"].as_array_mut().expect("examples").push(row);
                if interrupted { break; }
            }
            Err(error) => { report["error"] = error.to_json_value(); break; }
        }
    }
    if report["examples"].as_array().expect("examples").len() != request.examples.len()
        || interrupted { unseen.push("끝까지 돌리지 못한 가지 예"); }
    if let Some(before) = previous {
        if !interrupted && report.get("error").is_none() && !stopped() {
            match run_copy(plan.project_source) {
                Ok(after) => {
                    report["work"] = pair(before, after);
                    different |= report["work"]["equal"] == false;
                }
                Err(error) => { report["error"] = error.to_json_value(); }
            }
        } else if report.get("error").is_none() { interrupted = true; }
        if report["work"].is_null() { unseen.push("새 판의 작품 결과"); }
    }
    if interrupted {
        report["status"] = json!("stopped");
        report["line"] = json!("견주기를 멈췄습니다. 지금 판을 유지합니다.");
    } else if different {
        report["status"] = json!("different");
        report["line"] = json!("견준 답이 다릅니다. 지금 판을 유지합니다.");
    } else if unseen.is_empty() {
        report["status"] = json!("same");
        report["line"] = json!("견준 답이 같습니다. 지금 판을 유지합니다.");
    }
    report["unseen"] = json!(unseen);
    Ok(report)
}
