#[cfg(not(target_arch = "wasm32"))]
use crate::artifact_output::write_text_artifact_atomic;
use crate::ddn_runtime::PublicObservationEvent;
use serde_json::{json, Map, Value as JsonValue};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use crate::unit_wire::SnapshotJsonOwner as OwnedJson;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

pub const PUBLIC_OBSERVATION_TRACE_SCHEMA: &str = "ddn.public_observation_trace.v1";
pub const PUBLIC_OBSERVATION_TABLE_PROJECTION_SCHEMA: &str =
    "ddn.public_observation_table_projection.v2";
pub const DEBUG_PLAN_SCHEMA: &str = "seamgrim.ddn_debug_plan.candidate.v1";
pub const DEBUG_DIFF_SCHEMA: &str = "seamgrim.ddn_committed_diff.candidate.v1";
pub const DEBUG_EVIDENCE_SCHEMA: &str = "seamgrim.ddn_debug_evidence.candidate.v1";

fn sha256_json(value: &JsonValue) -> String {
    // F5-GA[DEBUG_VEC]: Compact writer handles containers iteratively and only serializes JSON scalars/string keys into Vec<u8>; allocation failure is a separate boundary.
    let canonical = crate::unit_wire::SnapshotJsonOwner::canonical_from_value(value);
    let mut bytes = Vec::new();
    crate::unit_wire::write_compact_json(&mut bytes, &canonical).expect("JSON Vec writer");
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

pub fn canonical_json(value: &JsonValue) -> JsonValue {
    crate::unit_wire::SnapshotJsonOwner::canonical_from_value(value).into_parent_value()
}

fn text(value: Option<&JsonValue>) -> String {
    value
        .and_then(JsonValue::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn require_text(obj: &Map<String, JsonValue>, key: &str) -> Result<String, String> {
    let value = text(obj.get(key));
    if value.is_empty() {
        Err(format!("E_DEBUG_REQUIRED_IDENTITY: {key}{particle} 비어 있습니다", particle = ddonirang_lang::name_particle(&key, "가")))
    } else {
        Ok(value)
    }
}

fn canonical_dataset_target(value: &JsonValue) -> Result<JsonValue, String> {
    let obj = value.as_object().ok_or_else(|| {
        "E_PUBLIC_OBSERVATION_DATASET_TARGET_BAD_TYPE: dataset_target은 object여야 합니다"
            .to_string()
    })?;
    if obj.len() != 3
        || !obj.contains_key("dataset_content_sha256")
        || !obj.contains_key("row_source_ordinal")
        || !obj.contains_key("column_name")
    {
        return Err(
            "E_PUBLIC_OBSERVATION_DATASET_TARGET_FIELDS: dataset target은 content hash, row ordinal, column name만 가져야 합니다"
                .to_string(),
        );
    }
    let dataset_content_sha256 = require_text(obj, "dataset_content_sha256")?;
    if dataset_content_sha256.len() != 64
        || !dataset_content_sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(
            "E_PUBLIC_OBSERVATION_DATASET_TARGET_HASH: dataset content hash가 올바르지 않습니다"
                .to_string(),
        );
    }
    let row_source_ordinal = obj
        .get("row_source_ordinal")
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_DATASET_TARGET_ROW: row_source_ordinal은 u64여야 합니다"
                .to_string()
        })?;
    let column_name = require_text(obj, "column_name")?;
    Ok(canonical_json(&json!({
        "dataset_content_sha256": dataset_content_sha256,
        "row_source_ordinal": row_source_ordinal,
        "column_name": column_name,
    })))
}

fn canonical_observation(row: JsonValue) -> Result<OwnedJson, String> {
    let mut row = OwnedJson::from_value(row);
    let obj = row
        .value_mut().as_object_mut()
        .ok_or_else(|| "E_DEBUG_OBSERVATION_BAD_ROW: 공개 관찰은 object여야 합니다".to_string())?;
    if obj.contains_key("observation_id") || obj.contains_key("declaration_index") {
        return Err(
            "E_BOIM_SYNTHETIC_ID_REMOVED: 공개 관찰 정체성은 DDN 이름과 source_ref입니다"
                .to_string(),
        );
    }
    for key in ["name", "dtype", "source_ref", "value_canon"] {
        require_text(obj, key)?;
    }
    if !obj
        .get("starts_observation_event")
        .is_some_and(JsonValue::is_boolean)
    {
        return Err(
            "E_DEBUG_OBSERVATION_EVENT_BOUNDARY_MISSING: 공개 관찰문 시작 경계가 필요합니다"
                .to_string(),
        );
    }
    obj.entry("unit".to_string()).or_insert_with(|| json!(""));
    obj.entry("format".to_string())
        .or_insert_with(|| json!("ddn-canonical"));
    obj.entry("value_text".to_string())
        .or_insert_with(|| json!(""));
    if let Some(previous) = obj.insert("status".to_string(), json!("present")) {
        drop(OwnedJson::from_value(previous));
    }
    if let Some(dataset_target) = obj.get("dataset_target") {
        let canonical = canonical_dataset_target(dataset_target)?;
        if let Some(previous) = obj.insert("dataset_target".to_string(), canonical) {
            drop(OwnedJson::from_value(previous));
        }
    }
    Ok(OwnedJson::canonical_from_value(&row))
}

pub fn canonical_public_observation_events(
    rows: impl IntoIterator<Item = JsonValue>,
) -> Result<Vec<JsonValue>, String> {
    let mut out = Vec::new();
    let mut rows = rows.into_iter();
    while let Some(row) = rows.next() {
        match canonical_observation(row) {
            Ok(canonical) => out.push(canonical),
            Err(error) => {
                // 실패 뒤 iterator가 아직 소유한 행도 같은 반복형 해제 경로로 보낸다.
                // 남은 행을 검증하거나 게시하지 않고 최초 진단을 그대로 반환한다.
                for remaining in rows {
                    drop(OwnedJson::from_value(remaining));
                }
                return Err(error);
            }
        }
    }
    Ok(out.into_iter().map(OwnedJson::into_parent_value).collect())
}

pub fn public_observation_events_json(
    events: &[PublicObservationEvent],
) -> Result<Vec<JsonValue>, String> {
    // F5-GA[DEBUG_EVENT]: Each row below is a new object; its root is not replaced before optional dataset insertion.
    canonical_public_observation_events(events.iter().map(|event| {
        let mut row = json!({
            "committed_madi": event.committed_madi,
            "starts_observation_event": event.starts_observation_event,
            "name": event.name,
            "source_ref": event.source_ref,
            "source_start": event.source_start,
            "source_end": event.source_end,
            "dtype": event.dtype,
            "unit": event.unit,
            "format": event.format,
            "value_canon": event.value_canon,
            "value_text": event.value_text,
        });
        if let Some(target) = &event.dataset_target {
            row.as_object_mut()
                .expect("public observation event")
                .insert(
                    "dataset_target".to_string(),
                    json!({
                        "dataset_content_sha256": target.dataset_content_sha256,
                        "row_source_ordinal": target.row_source_ordinal,
                        "column_name": target.column_name,
                    }),
                );
        }
        row
    }))
}

fn observation_identity_key(row: &JsonValue) -> Result<String, String> {
    let obj = row
        .as_object()
        .ok_or_else(|| "E_DEBUG_OBSERVATION_BAD_ROW: 공개 관찰은 object여야 합니다".to_string())?;
    Ok(format!(
        "{}\0{}",
        require_text(obj, "name")?,
        require_text(obj, "source_ref")?
    ))
}

fn observation_identity(row: &JsonValue) -> JsonValue {
    json!({
        "name": text(row.get("name")),
        "source_ref": text(row.get("source_ref")),
    })
}

fn canonical_sparse_status(row: JsonValue) -> Result<OwnedJson, String> {
    let mut row = OwnedJson::from_value(row);
    let obj = row
        .value_mut().as_object_mut()
        .ok_or_else(|| "E_DEBUG_STATUS_BAD_ROW: 희소 표본 상태는 object여야 합니다".to_string())?;
    if obj.contains_key("observation_id") || obj.contains_key("declaration_index") {
        return Err(
            "E_BOIM_SYNTHETIC_ID_REMOVED: 희소 표본 정체성은 DDN 이름과 source_ref입니다"
                .to_string(),
        );
    }
    for key in ["name", "source_ref", "status"] {
        require_text(obj, key)?;
    }
    if !obj
        .get("starts_observation_event")
        .is_some_and(JsonValue::is_boolean)
    {
        return Err(
            "E_DEBUG_STATUS_EVENT_BOUNDARY_MISSING: 희소 관찰문 시작 경계가 필요합니다".to_string(),
        );
    }
    let status = text(obj.get("status"));
    match status.as_str() {
        "gap" | "pruned" => {
            if obj.get("reason").is_some() {
                return Err(format!(
                    "E_DEBUG_STATUS_REASON_FORBIDDEN: {status}에는 missing 이유를 붙일 수 없습니다"
                ));
            }
        }
        "missing" => {
            let reason = require_text(obj, "reason")?;
            if !matches!(reason.as_str(), "#계산실패" | "#원천없음" | "#기록손상") {
                return Err(format!("E_DEBUG_MISSING_REASON_UNSUPPORTED: {reason}"));
            }
        }
        "present" => {
            return Err(
                "E_DEBUG_PRESENT_EVENT_REQUIRED: present는 Rust 공개 관찰 사건으로만 기록합니다"
                    .to_string(),
            )
        }
        _ => return Err(format!("E_DEBUG_STATUS_UNSUPPORTED: {status}")),
    }
    obj.entry("dtype".to_string())
        .or_insert_with(|| json!("unknown"));
    obj.entry("unit".to_string()).or_insert_with(|| json!(""));
    obj.entry("format".to_string())
        .or_insert_with(|| json!("ddn-canonical"));
    Ok(OwnedJson::canonical_from_value(&row))
}

fn canonical_frame(
    frame: &JsonValue,
    inherited: &Map<String, JsonValue>,
) -> Result<OwnedJson, String> {
    // F5-GA[DEBUG_FRAME]: The result root is constructed as an object and only child fields change before as_object_mut.
    let obj = frame
        .as_object()
        .ok_or_else(|| "E_DEBUG_FRAME_BAD_ROW: committed frame은 object여야 합니다".to_string())?;
    let madi = obj
        .get("committed_madi")
        .or_else(|| obj.get("madi"))
        .or_else(|| obj.get("tick_id"))
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| "E_DEBUG_FRAME_MADI_MISSING: committed_madi가 필요합니다".to_string())?;
    let state_hash = require_text(obj, "state_hash")?;
    let observations = OwnedJson::from_value(JsonValue::Array(match obj.get("public_observations") {
        Some(JsonValue::Array(rows)) => canonical_public_observation_events(rows.iter().map(|row| OwnedJson::clone_from_value(row).into_parent_value()))?,
        Some(_) => {
            return Err(
                "E_DEBUG_OBSERVATIONS_BAD_TYPE: public_observations는 array여야 합니다".to_string(),
            )
        }
        None => Vec::new(),
    }));
    let sparse_statuses = match obj.get("public_observation_statuses") {
        Some(JsonValue::Array(rows)) => rows
            .iter()
            .map(|row| OwnedJson::clone_from_value(row).into_parent_value())
            .map(canonical_sparse_status)
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => {
            return Err(
                "E_DEBUG_STATUSES_BAD_TYPE: public_observation_statuses는 array여야 합니다"
                    .to_string(),
            )
        }
        None => Vec::new(),
    };
    let sparse_statuses = OwnedJson::from_value(JsonValue::Array(sparse_statuses.into_iter().map(OwnedJson::into_parent_value).collect()));
    let input = OwnedJson::canonical_from_value(
        obj.get("input_snapshot")
            .or_else(|| obj.get("input"))
            .unwrap_or(&JsonValue::Null),
    );
    let mut result = OwnedJson::from_value(json!({
        "committed_madi": madi,
        "input_snapshot": null,
        "public_observations": null,
        "public_observation_statuses": null,
        "state_hash": state_hash,
        "checkpoint": null,
        "retention": text(obj.get("retention")).to_lowercase(),
    }));
    result.value_mut()["input_snapshot"] = input.into_parent_value();
    result.value_mut()["public_observations"] = observations.into_parent_value();
    result.value_mut()["public_observation_statuses"] = sparse_statuses.into_parent_value();
    result.value_mut()["checkpoint"] = OwnedJson::clone_from_value(obj.get("checkpoint").unwrap_or(&JsonValue::Null)).into_parent_value();
    let out = result.value_mut().as_object_mut().expect("frame object");
    for key in [
        "run_id",
        "source_identity",
        "revision_identity",
        "lock_identity",
    ] {
        let value = text(obj.get(key)).to_string();
        let inherited_value = text(inherited.get(key));
        out.insert(
            key.to_string(),
            json!(if value.is_empty() {
                inherited_value
            } else {
                value
            }),
        );
    }
    Ok(OwnedJson::canonical_from_value(&result))
}

pub fn build_public_observation_trace(input: &JsonValue) -> Result<JsonValue, String> {
    build_observation_trace_for_views(input, None)
}

/// Only an actual view owner can identify a height as a missing bar sample.
/// The serialized frame stays intact; conversion occurs at its existing event position.
pub(crate) fn build_observation_trace_for_views(
    input: &JsonValue,
    views: Option<&crate::bogae_projection::BoundTableSelections>,
) -> Result<JsonValue, String> {
    let root = input
        .as_object()
        .ok_or_else(|| "E_DEBUG_RUN_BAD_INPUT: run record input은 object여야 합니다".to_string())?;
    let run_id = require_text(root, "run_id")?;
    let source_identity = require_text(root, "source_identity")?;
    let revision_identity = require_text(root, "revision_identity")?;
    let frames = root
        .get("frames")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| "E_DEBUG_RUN_FRAMES_MISSING: frames가 필요합니다".to_string())?;
    let mut committed = frames
        .iter()
        .map(|frame| canonical_frame(frame, root))
        .collect::<Result<Vec<_>, _>>()?;
    committed.sort_by_key(|frame| {
        frame
            .get("committed_madi")
            .and_then(JsonValue::as_u64)
            .unwrap_or(u64::MAX)
    });
    let mut seen = BTreeSet::new();
    for frame in &committed {
        let madi = frame
            .get("committed_madi")
            .and_then(JsonValue::as_u64)
            .unwrap_or(u64::MAX);
        if !seen.insert(madi) {
            return Err(format!("E_DEBUG_RUN_MADI_DUPLICATE: committed madi {madi}"));
        }
        if text(frame.get("run_id")) != run_id
            || text(frame.get("source_identity")) != source_identity
            || text(frame.get("revision_identity")) != revision_identity
        {
            return Err(
                "E_DEBUG_RUN_IDENTITY_MIXED: 다른 run/source/revision frame을 섞을 수 없습니다"
                    .to_string(),
            );
        }
    }
    let run_status = require_text(root, "run_status")?;
    if !matches!(run_status.as_str(), "running" | "completed" | "failed") {
        return Err(format!("E_DEBUG_RUN_STATUS_UNSUPPORTED: {run_status}"));
    }
    let run_failure = if run_status == "failed" {
        let failure = root
            .get("run_failure")
            .and_then(JsonValue::as_object)
            .ok_or_else(|| {
                "E_DEBUG_RUN_FAILURE_MISSING: failed 실행에는 run_failure가 필요합니다".to_string()
            })?;
        json!({
            "code": require_text(failure, "code")?,
            "message": require_text(failure, "message")?,
        })
    } else {
        if root.get("run_failure").is_some() {
            return Err(
                "E_DEBUG_RUN_FAILURE_FORBIDDEN: 실패하지 않은 실행에는 run_failure를 붙일 수 없습니다"
                    .to_string(),
            );
        }
        JsonValue::Null
    };

    use ddonirang_lang::runtime::ResultTableColumnType;
    let heights: BTreeMap<String, Option<String>> = views.into_iter()
        .flat_map(|views| views.bar_selections())
        .filter(|selection| selection.source() == source_identity)
        .map(|selection| {
            let height = &selection.columns()[1];
            let base_unit = match height.kind {
                ResultTableColumnType::Unit(dim) => Some(ddonirang_core::base_unit_symbol_for_dim(dim)
                    .map(str::to_owned).unwrap_or_else(|| dim.format())),
                ResultTableColumnType::Existing(_) => None,
            };
            (format!("{}\0{}", height.name, height.source_ref), base_unit)
        }).collect();
    let mut emitted_height_bindings = BTreeMap::new();
    if !heights.is_empty() {
        // An absent height borrows the representation from a quantity emitted
        // by this same field, even when the first sample is missing.
        for cell in committed.iter()
            .flat_map(|frame| frame["public_observations"].as_array().into_iter().flatten())
            .filter(|cell| matches!(cell["dtype"].as_str(), Some("unit" | "exact_unit_v1"))) {
            let key = observation_identity_key(cell)?;
            if heights.contains_key(&key) {
                emitted_height_bindings.entry(key)
                    .or_insert_with(|| (text(cell.get("dtype")), text(cell.get("unit"))));
            }
        }
    }

    let mut columns: Vec<JsonValue> = Vec::new();
    let mut column_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut non_integer_columns = BTreeSet::new();
    let mut samples = Vec::with_capacity(committed.len());
    for frame in &committed {
        let mut cells = Vec::new();
        let mut sample_identities = BTreeSet::new();
        let present = frame
            .get("public_observations")
            .and_then(JsonValue::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let sparse = frame
            .get("public_observation_statuses")
            .and_then(JsonValue::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let frame_has_no_events = present.is_empty() && sparse.is_empty();
        for cell in present.iter().chain(sparse) {
            let starts_observation_event = cell
                .get("starts_observation_event")
                .and_then(JsonValue::as_bool)
                .ok_or_else(|| {
                    "E_DEBUG_OBSERVATION_EVENT_BOUNDARY_MISSING: starts_observation_event가 필요합니다"
                        .to_string()
                })?;
            if starts_observation_event && !cells.is_empty() {
                samples.push(owned_observation_sample(frame, std::mem::take(&mut cells)));
                sample_identities.clear();
            } else if !starts_observation_event && cells.is_empty() {
                return Err(
                    "E_DEBUG_OBSERVATION_EVENT_BOUNDARY_INVALID: 관찰 사건의 첫 필드가 경계를 열어야 합니다"
                        .to_string(),
                );
            }
            let identity_key = observation_identity_key(&cell)?;
            if sample_identities.contains(&identity_key) {
                return Err(format!(
                    "E_DEBUG_OBSERVATION_EVENT_IDENTITY_DUPLICATE: {} @ {}",
                    text(cell.get("name")),
                    text(cell.get("source_ref"))
                ));
            }
            let recorded_status = text(cell.get("status"));
            let selected_height = heights.get(&identity_key);
            let missing_height = selected_height.is_some()
                && recorded_status == "present" && cell["dtype"] == "none"
                && cell["value_canon"] == "없음"
                && cell.get("dataset_target").is_none();
            let (dtype, unit) = if missing_height {
                emitted_height_bindings.get(&identity_key).cloned()
                    .or_else(|| selected_height.and_then(Option::as_ref)
                        .map(|unit| ("unit".into(), unit.clone())))
                    .unwrap_or_else(|| (text(cell.get("dtype")), text(cell.get("unit"))))
            } else {
                (text(cell.get("dtype")), text(cell.get("unit")))
            };
            let column = json!({
                "identity": observation_identity(cell),
                "dtype": dtype,
                "unit": unit,
                "format": text(cell.get("format")),
            });
            if recorded_status == "present" && !is_integer_cell(cell) {
                non_integer_columns.insert(identity_key.clone());
            }
            if let Some(index) = column_index.get(&identity_key).copied() {
                if columns.get(index) != Some(&column) {
                    if non_integer_columns.contains(&identity_key)
                        || !differs_only_in_integer_width(&columns[index], &column) {
                        return Err(format!(
                            "E_DEBUG_OBSERVATION_BINDING_CHANGED: {} @ {}",
                            text(cell.get("name")),
                            text(cell.get("source_ref"))
                        ));
                    }
                    columns[index]["dtype"] = json!(LARGE_INTEGER_DTYPE);
                }
            } else {
                column_index.insert(identity_key.clone(), columns.len());
                columns.push(column);
            }
            // F5-GA[DEBUG_SAMPLE]: Sample is a fresh object; both present and missing branches only insert child fields.
            let mut sample = OwnedJson::from_value(json!({
                "identity": observation_identity(&cell),
                "status": if missing_height { "missing" } else { recorded_status.as_str() },
            }));
            if missing_height {
                sample.value_mut().as_object_mut().expect("sample object")
                    .insert("reason".into(), json!("#원천없음"));
            } else if recorded_status == "present" {
                let out = sample.value_mut().as_object_mut().expect("sample object");
                out.insert(
                    "value_canon".to_string(),
                    OwnedJson::clone_from_value(cell.get("value_canon").unwrap_or(&JsonValue::Null)).into_parent_value(),
                );
                out.insert(
                    "value_text".to_string(),
                    OwnedJson::clone_from_value(cell.get("value_text").unwrap_or(&JsonValue::Null)).into_parent_value(),
                );
                if let Some(dataset_target) = cell.get("dataset_target") {
                    out.insert(
                        "dataset_target".to_string(),
                        canonical_dataset_target(dataset_target)?,
                    );
                }
            } else if recorded_status == "missing" {
                sample.value_mut().as_object_mut().expect("sample object").insert(
                    "reason".to_string(),
                    OwnedJson::clone_from_value(cell.get("reason").unwrap_or(&JsonValue::Null)).into_parent_value(),
                );
            }
            cells.push(sample);
            sample_identities.insert(identity_key);
        }
        if !cells.is_empty() || frame_has_no_events {
            samples.push(owned_observation_sample(frame, cells));
        }
    }

    let mut trace = OwnedJson::from_value(json!({
        "schema": PUBLIC_OBSERVATION_TRACE_SCHEMA,
        "project_id": text(root.get("project_id")),
        "revision_identity": revision_identity,
        "source_identity": source_identity,
        "lock_identity": text(root.get("lock_identity")),
        "run_id": run_id,
        "parent_run_id": text(root.get("parent_run_id")),
        "branch_madi": null,
        "branch_state_hash": text(root.get("branch_state_hash")),
        "run_status": run_status,
        "run_failure": run_failure,
        "retention": null,
        "columns": columns,
        "samples": null,
    }));
    trace.value_mut()["branch_madi"] = OwnedJson::clone_from_value(root.get("branch_madi").unwrap_or(&JsonValue::Null)).into_parent_value();
    trace.value_mut()["retention"] = root.get("retention").map(|value|
        OwnedJson::clone_from_value(value).into_parent_value()).unwrap_or_else(|| json!({"limit":2000}));
    trace.value_mut()["samples"] = JsonValue::Array(samples.into_iter().map(OwnedJson::into_parent_value).collect());
    let trace = OwnedJson::canonical_from_value(&trace);
    let trace_hash = public_observation_trace_hash(&trace);
    let mut result = OwnedJson::from_value(json!({
        "trace": null,
        "trace_hash": trace_hash,
    }));
    result.value_mut()["trace"] = trace.into_parent_value();
    Ok(result.into_parent_value())
}

fn owned_observation_sample(frame: &JsonValue, cells: Vec<OwnedJson>) -> OwnedJson {
    let mut sample = OwnedJson::from_value(json!({
        "committed_madi": frame.get("committed_madi").cloned().unwrap_or(JsonValue::Null),
        "state_hash": text(frame.get("state_hash")),
        "cells": null,
    }));
    sample.value_mut()["cells"] = JsonValue::Array(cells.into_iter().map(OwnedJson::into_parent_value).collect());
    sample
}

pub fn public_observation_trace_hash(trace: &JsonValue) -> String {
    let mut projection = crate::unit_wire::SnapshotJsonOwner::clone_from_value(trace);
    if let Some(samples) = projection
        .value_mut().get_mut("samples")
        .and_then(JsonValue::as_array_mut)
    {
        for sample in samples {
            if let Some(obj) = sample.as_object_mut() {
                if let Some(removed) = obj.remove("state_hash") {
                    drop(crate::unit_wire::SnapshotJsonOwner::from_value(removed));
                }
            }
        }
    }
    sha256_json(&projection)
}

pub fn public_observation_table_projection_hash(projection: &JsonValue) -> String {
    let mut hash_input = crate::unit_wire::SnapshotJsonOwner::clone_from_value(projection);
    if let Some(object) = hash_input.value_mut().as_object_mut() {
        if let Some(removed) = object.remove("projection_hash") {
            drop(crate::unit_wire::SnapshotJsonOwner::from_value(removed));
        }
    }
    sha256_json(&hash_input)
}

fn seal_public_observation_table_projection(projection: JsonValue) -> JsonValue {
    // F5-GA[DEBUG_SEAL]: Private callers pass constructed/validated root objects, and canonicalization preserves the root type.
    let input = crate::unit_wire::SnapshotJsonOwner::from_value(projection);
    let mut projection = crate::unit_wire::SnapshotJsonOwner::canonical_from_value(&input);
    let projection_hash = public_observation_table_projection_hash(&projection);
    let previous = projection
        .value_mut().as_object_mut()
        .expect("public observation table projection")
        .insert("projection_hash".to_string(), json!(projection_hash));
    if let Some(previous) = previous {
        drop(crate::unit_wire::SnapshotJsonOwner::from_value(previous));
    }
    canonical_json(&projection)
}

/// Produce a selected table under the same existing projection schema. Only
/// checked typed selections and the original validated trace enter this path;
/// callers cannot submit arbitrary replacement JSON for sealing.
pub(crate) fn build_selected_public_observation_table_projection(
    trace:&JsonValue, expected_run_id:&str,
    selection:&ddonirang_lang::runtime::ResultTableSelection,
)->Result<JsonValue,String> {
    let candidate=crate::authored_bogae::produce_selected_table_candidate(selection,trace,expected_run_id)?;
    let mut selected=OwnedJson::from_value(candidate.full_projection);
    let previous=selected.value_mut().as_object_mut()
        .ok_or("E_PUBLIC_OBSERVATION_TABLE_INVALID: 실제 표 생산 결과가 object가 아닙니다")?
        .insert("tables".into(),JsonValue::Array(candidate.tables));
    if let Some(previous)=previous {drop(OwnedJson::from_value(previous));}
    // Retain original source_trace_hash/run. The private sealer computes a
    // fresh content hash over the selected columns/cells; no full-table seal
    // is copied onto altered contents.
    Ok(seal_public_observation_table_projection(selected.into_parent_value()))
}

pub(crate) fn build_bar_observation_projection(
    trace: &JsonValue,
    run: &str,
    selection: &ddonirang_lang::runtime::BarSelection,
    branch: Option<&crate::authored_bogae::xy::BranchContext>,
) -> Result<(ddonirang_lang::runtime::PlaneScene, JsonValue), String> {
    let (scene, candidate) = crate::authored_bogae::bar::project_scene(selection, trace, run, branch)?;
    let tables = crate::authored_bogae::xy::selected_tables(&candidate)?;
    let mut table = OwnedJson::from_value(candidate.full_projection);
    let previous = table.value_mut().as_object_mut()
        .ok_or("E_AUTHORED_BOGAE: 막대 표가 object가 아닙니다")?
        .insert("tables".into(), JsonValue::Array(tables));
    if let Some(value) = previous { drop(OwnedJson::from_value(value)); }
    Ok((scene, seal_public_observation_table_projection(table.into_parent_value())))
}

pub(crate) struct XyPointLinks {
    pub(crate) table_projection_hash: String,
    pub(crate) points: Vec<crate::authored_bogae::xy::XyPointEvent>,
}

pub(crate) fn build_xy_public_observation_projection(trace:&JsonValue,run:&str,
    selection:&ddonirang_lang::runtime::XySelection,
    expected_branch:Option<&crate::authored_bogae::xy::BranchContext>)
    ->Result<(ddonirang_lang::runtime::PlaneScene,JsonValue),String> {
    let (scene, table, _) = build_xy_projection_with_point_links(trace,run,selection,expected_branch)?;
    Ok((scene,table))
}

pub(crate) fn build_xy_projection_with_point_links(trace:&JsonValue,run:&str,
    selection:&ddonirang_lang::runtime::XySelection,
    expected_branch:Option<&crate::authored_bogae::xy::BranchContext>)
    ->Result<(ddonirang_lang::runtime::PlaneScene,JsonValue,XyPointLinks),String> {
    let (scene,candidate)=crate::authored_bogae::xy::project_joint(selection,trace,run,expected_branch)?;
    let tables=crate::authored_bogae::xy::selected_tables(&candidate)?;
    let mut table=OwnedJson::from_value(candidate.full_projection);
    let previous=table.value_mut().as_object_mut().ok_or("E_AUTHORED_BOGAE: XY 표가 object가 아닙니다")?.insert("tables".into(),JsonValue::Array(tables));
    if let Some(value)=previous {drop(OwnedJson::from_value(value));}
    let table = seal_public_observation_table_projection(table.into_parent_value());
    let table_projection_hash = table["projection_hash"].as_str()
        .ok_or("E_AUTHORED_BOGAE: XY 표 봉인 해시가 없습니다")?.to_owned();
    let links = XyPointLinks { table_projection_hash, points: candidate.point_events };
    Ok((scene,table,links))
}

/// Appends one or more newly committed frames to an already sealed public
/// observation surface. The result is byte-equivalent to rebuilding the trace
/// and table projection from the complete frame history, while avoiding a
/// second semantic projection pass over every older frame.
pub fn append_public_observation_surface(
    current_trace: &JsonValue,
    current_projection: &JsonValue,
    delta_input: &JsonValue,
) -> Result<(JsonValue, String, JsonValue), String> {
    // F5-GA[DEBUG_DELTA]: Delta builders return root objects and constructed object rows; this does NOT validate current_projection table rows (separate open panic).
    let delta_bundle = OwnedJson::from_value(build_public_observation_trace(delta_input)?);
    let delta_trace = delta_bundle
        .get("trace")
        .ok_or_else(|| "E_PUBLIC_OBSERVATION_DELTA_TRACE_MISSING: trace가 없습니다".to_string())?;
    let delta_run_id = require_text(
        delta_trace.as_object().ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_DELTA_TRACE_BAD_INPUT: trace는 object여야 합니다".to_string()
        })?,
        "run_id",
    )?;
    let delta_projection = OwnedJson::from_value(build_public_observation_table_projection(delta_trace, &delta_run_id)?);

    let mut trace = OwnedJson::clone_from_value(current_trace);
    let trace_root = trace.value_mut().as_object_mut().ok_or_else(|| {
        "E_PUBLIC_OBSERVATION_APPEND_TRACE_BAD_INPUT: current trace는 object여야 합니다".to_string()
    })?;
    let delta_trace_root = delta_trace.as_object().expect("validated delta trace");
    if text(trace_root.get("schema")) != PUBLIC_OBSERVATION_TRACE_SCHEMA {
        return Err(format!(
            "E_PUBLIC_OBSERVATION_APPEND_TRACE_SCHEMA: {}",
            text(trace_root.get("schema"))
        ));
    }
    for key in [
        "project_id",
        "source_identity",
        "revision_identity",
        "lock_identity",
        "parent_run_id",
        "branch_state_hash",
    ] {
        if text(trace_root.get(key)) != text(delta_trace_root.get(key)) {
            return Err(format!(
                "E_PUBLIC_OBSERVATION_APPEND_IDENTITY_MISMATCH: {key}"
            ));
        }
    }
    if !optional_json_equal(trace_root.get("branch_madi"), delta_trace_root.get("branch_madi")) {
        return Err("E_PUBLIC_OBSERVATION_APPEND_IDENTITY_MISMATCH: branch_madi".to_string());
    }

    let delta_columns = delta_trace_root
        .get("columns")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_COLUMNS_MISSING: columns가 필요합니다".to_string()
        })?;
    let current_samples = current_trace.get("samples");
    let delta_samples_for_width = delta_trace_root.get("samples");
    let columns = trace_root
        .get_mut("columns")
        .and_then(JsonValue::as_array_mut)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_COLUMNS_MISSING: current columns가 필요합니다".to_string()
        })?;
    let mut widened_columns = BTreeSet::new();
    let mut column_index = BTreeMap::new();
    for (index, column) in columns.iter().enumerate() {
        column_index.insert(trace_identity_key(column)?.0, index);
    }
    for column in delta_columns {
        let key = trace_identity_key(column)?.0;
        if let Some(index) = column_index.get(&key).copied() {
            if !optional_json_equal(columns.get(index), Some(column)) {
                if !differs_only_in_integer_width(&columns[index], column)
                    || ![current_samples, delta_samples_for_width].into_iter()
                        .all(|samples| trace_cells_are_integers(samples, &key)) {
                    return Err(format!(
                        "E_DEBUG_OBSERVATION_BINDING_CHANGED: {}",
                        key.replace('\0', " @ ")
                    ));
                }
                columns[index]["dtype"] = json!(LARGE_INTEGER_DTYPE);
                widened_columns.insert(key);
            }
        } else {
            column_index.insert(key, columns.len());
            columns.push(OwnedJson::clone_from_value(column).into_parent_value());
        }
    }
    let delta_samples = delta_trace_root
        .get("samples")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_SAMPLES_MISSING: samples가 필요합니다".to_string()
        })?;
    trace_root
        .get_mut("samples")
        .and_then(JsonValue::as_array_mut)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_SAMPLES_MISSING: current samples가 필요합니다".to_string()
        })?
        .extend(delta_samples.iter().map(|value| OwnedJson::clone_from_value(value).into_parent_value()));
    for key in ["run_id", "run_status", "run_failure", "retention"] {
        let previous = trace_root.insert(
            key.to_string(),
            delta_trace_root
                .get(key)
                .map(|value| OwnedJson::clone_from_value(value).into_parent_value())
                .unwrap_or(JsonValue::Null),
        );
        if let Some(previous) = previous { drop(OwnedJson::from_value(previous)); }
    }
    let trace = OwnedJson::canonical_from_value(&trace);
    let trace_hash = public_observation_trace_hash(&trace);

    let mut projection = OwnedJson::clone_from_value(current_projection);
    let projection_root = projection.value_mut().as_object_mut().ok_or_else(|| {
        "E_PUBLIC_OBSERVATION_APPEND_PROJECTION_BAD_INPUT: current projection은 object여야 합니다"
            .to_string()
    })?;
    if text(projection_root.get("schema")) != PUBLIC_OBSERVATION_TABLE_PROJECTION_SCHEMA {
        return Err(format!(
            "E_PUBLIC_OBSERVATION_APPEND_PROJECTION_SCHEMA: {}",
            text(projection_root.get("schema"))
        ));
    }
    if let Some(previous) = projection_root.remove("projection_hash") { drop(OwnedJson::from_value(previous)); }
    let delta_projection_root = delta_projection
        .as_object()
        .expect("built delta projection object");
    let delta_run = delta_projection_root
        .get("run")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_PROJECTION_RUN_MISSING: run이 필요합니다".to_string()
        })?;
    let current_run = projection_root
        .get("run")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_PROJECTION_RUN_MISSING: current run이 필요합니다"
                .to_string()
        })?;
    for key in ["source_identity", "revision_identity", "lock_identity"] {
        if text(current_run.get(key)) != text(delta_run.get(key)) {
            return Err(format!(
                "E_PUBLIC_OBSERVATION_APPEND_PROJECTION_IDENTITY_MISMATCH: {key}"
            ));
        }
    }
    if let Some(previous) = projection_root.insert("run".to_string(),
        OwnedJson::clone_from_value(&delta_projection["run"]).into_parent_value()) { drop(OwnedJson::from_value(previous)); }
    if let Some(previous) = projection_root.insert("source_trace_hash".to_string(), json!(trace_hash)) {
        drop(OwnedJson::from_value(previous));
    }

    let display_event_offset = projection_root
        .get("tables")
        .and_then(JsonValue::as_array)
        .into_iter()
        .flatten()
        .map(|table| {
            table
                .get("rows")
                .and_then(JsonValue::as_array)
                .map_or(0, Vec::len)
        })
        .sum::<usize>();
    let tables = projection_root
        .get_mut("tables")
        .and_then(JsonValue::as_array_mut)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_APPEND_PROJECTION_TABLES_MISSING: tables가 필요합니다".to_string()
        })?;
    // The rebuilt-from-history projection has one column identity per name, so
    // widen the already projected tables before matching the new rows to them.
    for table in tables.iter_mut() {
        widen_table_columns(table, &widened_columns)?;
    }
    for delta_table in delta_projection_root
        .get("tables")
        .and_then(JsonValue::as_array)
        .into_iter()
        .flatten()
    {
        let _delta_columns = delta_table
            .get("columns")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| {
                "E_PUBLIC_OBSERVATION_APPEND_TABLE_COLUMNS_MISSING: columns가 필요합니다"
                    .to_string()
            })?;
        let mut delta_header = OwnedJson::from_value(json!({
            "columns": OwnedJson::clone_from_value(&delta_table["columns"]).into_parent_value(),
        }));
        widen_table_columns(delta_header.value_mut(), &widened_columns)?;
        let table_index = tables.iter().position(|table| {
            optional_json_equal(table.get("columns"), delta_header.get("columns"))
        });
        let target_index = if let Some(index) = table_index {
            index
        } else {
            let mut table = OwnedJson::from_value(json!({"columns":null,"rows":[]}));
            table.value_mut()["columns"] = OwnedJson::clone_from_value(&delta_header["columns"]).into_parent_value();
            tables.push(table.into_parent_value());
            tables.len() - 1
        };
        let target_rows = tables[target_index]
            .get_mut("rows")
            .and_then(JsonValue::as_array_mut)
            .expect("projection table rows");
        for delta_row in delta_table
            .get("rows")
            .and_then(JsonValue::as_array)
            .into_iter()
            .flatten()
        {
            let mut row = OwnedJson::clone_from_value(delta_row);
            let local_index = row
                .get("display_event_index")
                .and_then(JsonValue::as_u64)
                .ok_or_else(|| "E_PUBLIC_OBSERVATION_APPEND_DISPLAY_INDEX_MISSING".to_string())?;
            row.value_mut().as_object_mut().expect("projection row").insert(
                "display_event_index".to_string(),
                json!(display_event_offset + local_index as usize),
            );
            target_rows.push(row.into_parent_value());
        }
    }
    let has_rows = tables.iter().any(|table| {
        table
            .get("rows")
            .and_then(JsonValue::as_array)
            .is_some_and(|rows| !rows.is_empty())
    });
    let previous = projection_root.insert(
        "presentation_state".to_string(),
        json!(if has_rows { "ready" } else { "no_opportunity" }),
    );
    if let Some(previous) = previous { drop(OwnedJson::from_value(previous)); }
    let projection = OwnedJson::from_value(seal_public_observation_table_projection(projection.into_parent_value()));
    Ok((trace.into_parent_value(), trace_hash, projection.into_parent_value()))
}

fn optional_json_equal(left: Option<&JsonValue>, right: Option<&JsonValue>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => OwnedJson::canonical_from_value(left).equals_json(&OwnedJson::canonical_from_value(right)),
        (None, None) => true,
        _ => false,
    }
}

const LARGE_INTEGER_DTYPE: &str = "integer_v1";

/// Small and large integers are one 바른수; only their storage width differs.
fn is_integer_cell(cell: &JsonValue) -> bool {
    match cell.get("dtype").and_then(JsonValue::as_str) {
        Some(LARGE_INTEGER_DTYPE) => true,
        Some("fixed64") => is_integer_text(cell.get("value_canon")),
        _ => false,
    }
}

fn is_integer_text(value: Option<&JsonValue>) -> bool {
    match value {
        Some(JsonValue::String(text)) => {
            let digits = text.strip_prefix('-').unwrap_or(text);
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        }
        Some(JsonValue::Number(number)) => number.is_i64() || number.is_u64(),
        _ => false,
    }
}

fn differs_only_in_integer_width(left: &JsonValue, right: &JsonValue) -> bool {
    matches!(
        (text(left.get("dtype")).as_str(), text(right.get("dtype")).as_str()),
        ("fixed64", LARGE_INTEGER_DTYPE) | (LARGE_INTEGER_DTYPE, "fixed64")
    ) && ["identity", "unit", "format"].into_iter()
        .all(|key| optional_json_equal(left.get(key), right.get(key)))
}

fn trace_cells_are_integers(samples: Option<&JsonValue>, key: &str) -> bool {
    samples.and_then(JsonValue::as_array).into_iter().flatten()
        .flat_map(|sample| sample.get("cells").and_then(JsonValue::as_array).into_iter().flatten())
        .filter(|cell| trace_identity_key(cell).is_ok_and(|identity| identity.0 == key))
        .filter(|cell| text(cell.get("status")) == "present")
        .all(|cell| is_integer_text(cell.get("value_canon")))
}

fn widen_table_columns(table: &mut JsonValue, widened: &BTreeSet<String>) -> Result<(), String> {
    if widened.is_empty() {
        return Ok(());
    }
    for column in table.get_mut("columns").and_then(JsonValue::as_array_mut).into_iter().flatten() {
        if widened.contains(&trace_identity_key(column)?.0) {
            column["dtype"] = json!(LARGE_INTEGER_DTYPE);
        }
    }
    Ok(())
}

fn trace_identity_key(row: &JsonValue) -> Result<(String, String, String), String> {
    let identity = row
        .get("identity")
        .and_then(JsonValue::as_object)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_TABLE_IDENTITY_MISSING: name과 source_ref가 필요합니다"
                .to_string()
        })?;
    let name = require_text(identity, "name")?;
    let source_ref = require_text(identity, "source_ref")?;
    Ok((format!("{name}\0{source_ref}"), name, source_ref))
}

fn projected_table_cell(cell: &JsonValue) -> Result<OwnedJson, String> {
    // F5-GA[DEBUG_CELL]: Projected cell is a fresh object, never an input root coerced by mutable indexing.
    let status = text(cell.get("status"));
    let mut projected = OwnedJson::from_value(json!({"status": status}));
    let out = projected.value_mut().as_object_mut().expect("projected table cell");
    match status.as_str() {
        "present" => {
            let value_canon = cell.get("value_canon").ok_or_else(|| {
                "E_PUBLIC_OBSERVATION_TABLE_PRESENT_VALUE_MISSING: present cell에는 value_canon이 필요합니다"
                    .to_string()
            })?;
            let value_text = cell.get("value_text").ok_or_else(|| {
                "E_PUBLIC_OBSERVATION_TABLE_PRESENT_TEXT_MISSING: present cell에는 value_text가 필요합니다"
                    .to_string()
            })?;
            out.insert("value_canon".to_string(), OwnedJson::clone_from_value(value_canon).into_parent_value());
            out.insert("value_text".to_string(), OwnedJson::clone_from_value(value_text).into_parent_value());
            if let Some(dataset_target) = cell.get("dataset_target") {
                out.insert(
                    "dataset_target".to_string(),
                    canonical_dataset_target(dataset_target)?,
                );
            }
        }
        "missing" => {
            let reason = text(cell.get("reason"));
            if !matches!(reason.as_str(), "#계산실패" | "#원천없음" | "#기록손상") {
                return Err(format!(
                    "E_PUBLIC_OBSERVATION_TABLE_MISSING_REASON_UNSUPPORTED: {reason}"
                ));
            }
            out.insert("reason".to_string(), json!(reason));
        }
        "gap" | "pruned" => {
            if cell.get("reason").is_some() {
                return Err(format!(
                    "E_PUBLIC_OBSERVATION_TABLE_REASON_FORBIDDEN: {status}에는 missing reason을 붙일 수 없습니다"
                ));
            }
        }
        _ => {
            return Err(format!(
                "E_PUBLIC_OBSERVATION_TABLE_STATUS_UNSUPPORTED: {status}"
            ))
        }
    }
    Ok(OwnedJson::canonical_from_value(&projected))
}

/// Projects the authoritative public-observation trace into ordered,
/// observation-statement-shaped Workbench/CLI/WASM tables. The returned value
/// is a derived presentation contract; it never replaces or mutates the trace.
pub fn build_public_observation_table_projection(
    trace: &JsonValue,
    expected_run_id: &str,
) -> Result<JsonValue, String> {
    let root = trace.as_object().ok_or_else(|| {
        "E_PUBLIC_OBSERVATION_TABLE_TRACE_BAD_INPUT: trace는 object여야 합니다".to_string()
    })?;
    if text(root.get("schema")) != PUBLIC_OBSERVATION_TRACE_SCHEMA {
        return Err(format!(
            "E_PUBLIC_OBSERVATION_TABLE_TRACE_SCHEMA: {}",
            text(root.get("schema"))
        ));
    }
    let run_id = require_text(root, "run_id")?;
    if expected_run_id.trim().is_empty() || run_id != expected_run_id.trim() {
        return Err(format!(
            "E_PUBLIC_OBSERVATION_TABLE_RUN_MISMATCH: expected={} actual={run_id}",
            expected_run_id.trim()
        ));
    }
    let source_identity = require_text(root, "source_identity")?;
    let revision_identity = require_text(root, "revision_identity")?;
    let run_status = require_text(root, "run_status")?;
    if !matches!(run_status.as_str(), "running" | "completed" | "failed") {
        return Err(format!(
            "E_PUBLIC_OBSERVATION_TABLE_RUN_STATUS_UNSUPPORTED: {run_status}"
        ));
    }
    let source_trace_hash = public_observation_trace_hash(trace);
    let columns = root
        .get("columns")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_TABLE_COLUMNS_MISSING: columns가 필요합니다".to_string()
        })?;
    let samples = root
        .get("samples")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| {
            "E_PUBLIC_OBSERVATION_TABLE_SAMPLES_MISSING: samples가 필요합니다".to_string()
        })?;

    if run_status == "failed" {
        let failure = root
            .get("run_failure")
            .and_then(JsonValue::as_object)
            .ok_or_else(|| {
                "E_PUBLIC_OBSERVATION_TABLE_RUN_FAILURE_MISSING: failed 실행에는 진단이 필요합니다"
                    .to_string()
            })?;
        let has_sample_cells = samples.iter().any(|sample| {
            sample
                .get("cells")
                .and_then(JsonValue::as_array)
                .is_some_and(|cells| !cells.is_empty())
        });
        if !columns.is_empty() || has_sample_cells {
            return Err(
                "E_PUBLIC_OBSERVATION_TABLE_FAILED_RUN_HAS_SAMPLES: 실패 실행을 정상 표본으로 표시할 수 없습니다"
                    .to_string(),
            );
        }
        return Ok(seal_public_observation_table_projection(json!({
            "schema": PUBLIC_OBSERVATION_TABLE_PROJECTION_SCHEMA,
            "source_schema": PUBLIC_OBSERVATION_TRACE_SCHEMA,
            "source_trace_hash": source_trace_hash,
            "presentation_state": "run_failed",
            "run": {
                "run_id": run_id,
                "source_identity": source_identity,
                "revision_identity": revision_identity,
                "lock_identity": text(root.get("lock_identity")),
                "status": run_status,
                "failure": {
                    "code": require_text(failure, "code")?,
                    "message": require_text(failure, "message")?,
                },
            },
            "tables": [],
        })));
    }
    if root
        .get("run_failure")
        .is_some_and(|value| !value.is_null())
    {
        return Err(
            "E_PUBLIC_OBSERVATION_TABLE_RUN_FAILURE_FORBIDDEN: 정상 실행에는 run_failure를 붙일 수 없습니다"
                .to_string(),
        );
    }

    let mut column_index = BTreeMap::new();
    let mut projected_columns = BTreeMap::new();
    for column in columns {
        let (identity_key, name, source_ref) = trace_identity_key(column)?;
        if column_index.insert(identity_key.clone(), ()).is_some() {
            return Err(format!(
                "E_PUBLIC_OBSERVATION_TABLE_COLUMN_DUPLICATE: {name} @ {source_ref}"
            ));
        }
        let dtype = text(column.get("dtype"));
        let format = text(column.get("format"));
        if dtype.is_empty() || format.is_empty() {
            return Err(format!(
                "E_PUBLIC_OBSERVATION_TABLE_COLUMN_TYPE_MISSING: {name} @ {source_ref}"
            ));
        }
        projected_columns.insert(
            identity_key,
            json!({
                "identity": {"name": name, "source_ref": source_ref},
                "label": name,
                "dtype": dtype,
                "unit": text(column.get("unit")),
                "format": format,
            }),
        );
    }

    let mut table_index = BTreeMap::new();
    let mut projected_tables: Vec<OwnedJson> = Vec::new();
    let mut display_event_index = 0usize;
    for sample in samples {
        let cells = sample
            .get("cells")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| {
                "E_PUBLIC_OBSERVATION_TABLE_SAMPLE_CELLS_MISSING: cells가 필요합니다".to_string()
            })?;
        if cells.is_empty() {
            continue;
        }
        let committed_madi = sample
            .get("committed_madi")
            .and_then(JsonValue::as_u64)
            .ok_or_else(|| {
                "E_PUBLIC_OBSERVATION_TABLE_SAMPLE_MADI_MISSING: committed_madi가 필요합니다"
                    .to_string()
            })?;
        let state_hash = text(sample.get("state_hash"));
        if state_hash.is_empty() {
            return Err(
                "E_PUBLIC_OBSERVATION_TABLE_SAMPLE_STATE_HASH_MISSING: state_hash가 필요합니다"
                    .to_string(),
            );
        }
        let mut row_cells = Vec::with_capacity(cells.len());
        let mut table_columns = Vec::with_capacity(cells.len());
        let mut signature_parts = Vec::with_capacity(cells.len());
        let mut seen = BTreeSet::new();
        for cell in cells {
            let (identity_key, name, source_ref) = trace_identity_key(cell)?;
            if !seen.insert(identity_key.clone()) {
                return Err(format!(
                    "E_PUBLIC_OBSERVATION_TABLE_SAMPLE_IDENTITY_DUPLICATE: {name} @ {source_ref}"
                ));
            }
            let column = projected_columns.get(&identity_key).ok_or_else(|| {
                format!("E_PUBLIC_OBSERVATION_TABLE_CELL_WITHOUT_COLUMN: {name} @ {source_ref}")
            })?;
            signature_parts.push(identity_key);
            table_columns.push(column.clone());
            row_cells.push(projected_table_cell(cell)?);
        }
        let signature = signature_parts.join("\u{1f}");
        let index = if let Some(index) = table_index.get(&signature).copied() {
            index
        } else {
            let index = projected_tables.len();
            table_index.insert(signature, index);
            projected_tables.push(OwnedJson::from_value(json!({
                "columns": table_columns,
                "rows": [],
            })));
            index
        };
        let mut row = OwnedJson::from_value(json!({
            "display_event_index": display_event_index,
            "committed_madi": committed_madi,
            "state_hash": state_hash,
            "cells": null,
        }));
        row.value_mut()["cells"] = JsonValue::Array(row_cells.into_iter().map(OwnedJson::into_parent_value).collect());
        // F5-GA[DEBUG_TABLE]: Signature indices are captured at push length; existing table roots/row arrays are never replaced or removed.
        projected_tables[index].value_mut()["rows"]
            .as_array_mut()
            .expect("projection table rows")
            .push(row.into_parent_value());
        display_event_index += 1;
    }

    let presentation_state = if projected_tables.is_empty() {
        "no_opportunity"
    } else {
        "ready"
    };
    let mut result = OwnedJson::from_value(json!({
        "schema": PUBLIC_OBSERVATION_TABLE_PROJECTION_SCHEMA,
        "source_schema": PUBLIC_OBSERVATION_TRACE_SCHEMA,
        "source_trace_hash": source_trace_hash,
        "presentation_state": presentation_state,
        "run": {
            "run_id": run_id,
            "source_identity": source_identity,
            "revision_identity": revision_identity,
            "lock_identity": text(root.get("lock_identity")),
            "status": run_status,
            "failure": JsonValue::Null,
        },
        "tables": null,
    }));
    result.value_mut()["tables"] = JsonValue::Array(projected_tables.into_iter().map(OwnedJson::into_parent_value).collect());
    Ok(seal_public_observation_table_projection(result.into_parent_value()))
}

type ObservationMap = BTreeMap<String, Vec<OwnedJson>>;

fn observation_map(frame: &JsonValue) -> Result<ObservationMap, String> {
    let mut observations = ObservationMap::new();
    for row in frame.get("public_observations").and_then(JsonValue::as_array).into_iter().flatten() {
        observations.entry(observation_identity_key(row)?)
            .or_default()
            .push(OwnedJson::clone_from_value(row));
    }
    Ok(observations)
}

fn check_debug_keys(obj: &Map<String, JsonValue>, allowed: &[&str]) -> Result<(), String> {
    if let Some(key) = obj.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("E_DEBUG_UNKNOWN_FIELD: 지원하지 않는 칸 {key}"));
    }
    Ok(())
}

fn check_debug_frame(frame: &JsonValue) -> Result<(), String> {
    let obj = frame.as_object().ok_or("E_DEBUG_FRAME_BAD_ROW: frame은 object여야 합니다")?;
    check_debug_keys(obj, &[
        "run_id", "source_identity", "revision_identity", "lock_identity",
        "committed_madi", "madi", "tick_id", "state_hash", "input_snapshot", "input",
        "public_observations", "public_observation_statuses", "checkpoint", "retention",
    ])?;
    require_text(obj, "run_id")?;
    Ok(())
}

pub fn diff_committed_frames(a: &JsonValue, b: &JsonValue) -> Result<JsonValue, String> {
    check_debug_frame(a)?;
    check_debug_frame(b)?;
    let inherited = Map::new();
    let a = canonical_frame(a, &inherited)?;
    let b = canonical_frame(b, &inherited)?;
    if a["committed_madi"].as_u64() > b["committed_madi"].as_u64() {
        return Err("E_DEBUG_MADI_ORDER: 마디가 거꾸로 되어 있습니다".to_string());
    }
    let a_map = observation_map(&a)?;
    let b_map = observation_map(&b)?;
    let mut changes = Vec::new();
    let mut seen = BTreeMap::<String, usize>::new();
    for row in a["public_observations"].as_array().into_iter().flatten()
        .chain(b["public_observations"].as_array().into_iter().flatten())
    {
        let identity = observation_identity_key(row)?;
        let index = seen.entry(identity.clone()).or_default();
        let before = a_map.get(&identity).and_then(|rows| rows.get(*index));
        let after = b_map.get(&identity).and_then(|rows| rows.get(*index));
        if before.is_none() && after.is_none() {
            continue;
        }
        *index += 1;
        let kind = match (before, after) {
            (None, Some(_)) => "added",
            (Some(_), None) => "removed",
            (Some(left), Some(right))
                if (text(left.get("dtype")) != text(right.get("dtype"))
                    && !(is_integer_cell(left) && is_integer_cell(right)))
                    || text(left.get("unit")) != text(right.get("unit")) =>
            {
                "type_or_unit_changed"
            }
            (Some(left), Some(right))
                if text(left.get("value_canon")) != text(right.get("value_canon")) =>
            {
                "value_changed"
            }
            _ => "unchanged",
        };
        if kind != "unchanged" {
            let mut change = OwnedJson::from_value(json!({
                "identity": before.or(after).map(|row| observation_identity(row)).unwrap_or(JsonValue::Null),
                "kind": kind,
                "before": null,
                "after": null,
            }));
            for (key, row) in [("before", before), ("after", after)] {
                if let Some(row) = row {
                    change.value_mut()[key] = row.clone().into_parent_value();
                }
            }
            changes.push(change);
        }
    }
    let same_source = text(a.get("source_identity")) == text(b.get("source_identity"))
        && text(a.get("revision_identity")) == text(b.get("revision_identity"));
    let mut diff = OwnedJson::from_value(json!({
        "schema": DEBUG_DIFF_SCHEMA,
        "a_madi": a.get("committed_madi").cloned().unwrap_or(JsonValue::Null),
        "b_madi": b.get("committed_madi").cloned().unwrap_or(JsonValue::Null),
        "same_run": text(a.get("run_id")) == text(b.get("run_id")),
        "same_source_revision": same_source,
        "input_changed": !optional_json_equal(a.get("input_snapshot"), b.get("input_snapshot")),
        "input_before": null,
        "input_after": null,
        "state_hash_changed": text(a.get("state_hash")) != text(b.get("state_hash")),
        "state_hash_before": text(a.get("state_hash")),
        "state_hash_after": text(b.get("state_hash")),
        "observation_changes": null,
    }));
    for (key, frame) in [("input_before", &a), ("input_after", &b)] {
        if let Some(input) = frame.get("input_snapshot") {
            diff.value_mut()[key] = OwnedJson::clone_from_value(input).into_parent_value();
        }
    }
    diff.value_mut()["observation_changes"] = JsonValue::Array(changes.into_iter().map(OwnedJson::into_parent_value).collect());
    Ok(canonical_json(&diff))
}

fn validate_plan(
    plan: &JsonValue,
    actual_source_sha256: Option<&str>,
) -> Result<JsonValue, String> {
    let obj = plan
        .as_object()
        .ok_or_else(|| "E_DEBUG_PLAN_BAD_INPUT: plan은 object여야 합니다".to_string())?;
    let run_id = require_text(obj, "run_id")?;
    let source_identity = require_text(obj, "source_identity")?;
    let revision_identity = require_text(obj, "revision_identity")?;
    check_debug_keys(obj, &[
        "schema", "run_id", "source_identity", "revision_identity", "lock_identity",
        "source_bytes_sha256", "combine", "conditions",
    ])?;
    if obj.contains_key("schema") && text(obj.get("schema")) != DEBUG_PLAN_SCHEMA {
        return Err("E_DEBUG_PLAN_SCHEMA: 지원하지 않는 계획 형식입니다".to_string());
    }
    if obj.contains_key("combine") && text(obj.get("combine")) != "OR" {
        return Err("E_DEBUG_PLAN_COMBINE: OR만 지원합니다".to_string());
    }
    let source_bytes_sha256 = require_text(obj, "source_bytes_sha256")?;
    if let Some(actual) = actual_source_sha256 {
        if source_bytes_sha256 != actual {
            return Err(
                "E_DEBUG_PLAN_SOURCE_MISMATCH: plan과 실행 DDN source가 다릅니다".to_string(),
            );
        }
    }
    let conditions = obj
        .get("conditions")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| "E_DEBUG_PLAN_CONDITIONS_MISSING: conditions가 필요합니다".to_string())?;
    if conditions.is_empty() {
        return Err("E_DEBUG_PLAN_CONDITIONS_EMPTY: 한 개 이상의 조건이 필요합니다".to_string());
    }
    let mut condition_ids = BTreeSet::new();
    let mut normalized = Vec::with_capacity(conditions.len());
    for (index, condition) in conditions.iter().enumerate() {
        let row = condition.as_object().ok_or_else(|| {
            "E_DEBUG_CONDITION_BAD_ROW: condition은 object여야 합니다".to_string()
        })?;
        if row.contains_key("declaration_index")
            && row.get("declaration_index").and_then(JsonValue::as_u64) != Some(index as u64)
        {
            return Err("E_DEBUG_CONDITION_INDEX: 조건 순서가 다릅니다".to_string());
        }
        let condition_id = require_text(row, "condition_id")?;
        if !condition_ids.insert(condition_id.clone()) {
            return Err(format!("E_DEBUG_CONDITION_ID_DUPLICATE: {condition_id}"));
        }
        let kind = require_text(row, "kind")?;
        match kind.as_str() {
            "exact_madi" => {
                check_debug_keys(row, &["condition_id", "kind", "declaration_index", "madi"])?;
                let madi = row.get("madi").and_then(JsonValue::as_u64).ok_or_else(|| {
                    "E_DEBUG_CONDITION_MADI_MISSING: exact_madi에는 madi가 필요합니다".to_string()
                })?;
                normalized.push(json!({"declaration_index": index, "condition_id": condition_id, "kind": kind, "madi": madi}));
            }
            "observation_changed" => {
                let binding = row
                    .get("binding")
                    .and_then(JsonValue::as_object)
                    .ok_or_else(|| "E_DEBUG_CONDITION_BINDING_MISSING: observation_changed에는 binding이 필요합니다".to_string())?;
                check_debug_keys(row, &["condition_id", "kind", "declaration_index", "binding"])?;
                if binding.contains_key("observation_id") {
                    return Err(
                        "E_BOIM_SYNTHETIC_ID_REMOVED: debug binding은 DDN 이름과 source_ref를 사용합니다"
                            .to_string(),
                    );
                }
                check_debug_keys(binding, &["name", "dtype", "unit", "source_ref"])?;
                for key in ["name", "dtype", "source_ref"] {
                    require_text(binding, key)?;
                }
                normalized.push(json!({
                    "declaration_index": index,
                    "condition_id": condition_id,
                    "kind": kind,
                    "binding": {
                        "name": text(binding.get("name")),
                        "dtype": text(binding.get("dtype")),
                        "unit": text(binding.get("unit")),
                        "source_ref": text(binding.get("source_ref")),
                    }
                }));
            }
            _ => return Err(format!("E_DEBUG_CONDITION_UNSUPPORTED: {kind}")),
        }
    }
    let normalized = canonical_json(&json!({
        "schema": DEBUG_PLAN_SCHEMA,
        "run_id": run_id,
        "source_identity": source_identity,
        "revision_identity": revision_identity,
        "lock_identity": text(obj.get("lock_identity")),
        "source_bytes_sha256": source_bytes_sha256,
        "combine": "OR",
        "conditions": normalized,
    }));
    Ok(json!({"plan": normalized, "plan_hash": sha256_json(&normalized)}))
}

#[derive(Clone, Debug)]
pub struct DebugEvaluator {
    plan: JsonValue,
    plan_hash: String,
    previous: ObservationMap,
    previous_madi: Option<u64>,
}

impl DebugEvaluator {
    pub fn from_plan(plan: &JsonValue, actual_source_sha256: Option<&str>) -> Result<Self, String> {
        let normalized = validate_plan(plan, actual_source_sha256)?;
        Ok(Self {
            plan: normalized.get("plan").cloned().unwrap_or(JsonValue::Null),
            plan_hash: text(normalized.get("plan_hash")),
            previous: BTreeMap::new(),
            previous_madi: None,
        })
    }

    pub fn plan_hash(&self) -> &str {
        &self.plan_hash
    }

    pub fn reset_history(&mut self) {
        self.previous.clear();
        self.previous_madi = None;
    }

    pub fn evaluate_frame(&mut self, frame: &JsonValue) -> Result<JsonValue, String> {
        check_debug_frame(frame)?;
        let inherited = self.plan.as_object().cloned().unwrap_or_default();
        let frame = canonical_frame(frame, &inherited)?;
        for key in ["run_id", "source_identity", "revision_identity"] {
            if text(frame.get(key)) != text(self.plan.get(key)) {
                return Err(format!("E_DEBUG_FRAME_IDENTITY_MISMATCH: {key}"));
            }
        }
        let madi = frame
            .get("committed_madi")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        if self.previous_madi.is_some_and(|previous| madi <= previous) {
            return Err("E_DEBUG_MADI_ORDER: 마디는 앞 마디보다 커야 합니다".to_string());
        }
        let current = observation_map(&frame)?;
        let mut reasons = Vec::new();
        for condition in self
            .plan
            .get("conditions")
            .and_then(JsonValue::as_array)
            .into_iter()
            .flatten()
        {
            let kind = text(condition.get("kind"));
            let condition_id = text(condition.get("condition_id"));
            if kind == "exact_madi"
                && condition.get("madi").and_then(JsonValue::as_u64) == Some(madi)
            {
                reasons.push(
                    OwnedJson::from_value(json!({"condition_id": condition_id, "kind": kind, "committed_madi": madi})),
                );
            } else if kind == "observation_changed" {
                let binding = condition.get("binding").unwrap_or(&JsonValue::Null);
                let identity = observation_identity_key(binding)?;
                let now = current.get(&identity);
                let before = self.previous.get(&identity);
                if let Some(rows) = now {
                    for (index, now) in rows.iter().enumerate() {
                    let same_type = text(now.get("dtype")) == text(binding.get("dtype"))
                        || (is_integer_cell(now)
                            && matches!(text(binding.get("dtype")).as_str(), "fixed64" | LARGE_INTEGER_DTYPE));
                    let binding_matches = same_type
                        && text(now.get("unit")) == text(binding.get("unit"))
                        && text(now.get("source_ref")) == text(binding.get("source_ref"));
                    if !binding_matches {
                        return Err(format!(
                            "E_DEBUG_OBSERVATION_BINDING_STALE: {} @ {}",
                            text(binding.get("name")),
                            text(binding.get("source_ref"))
                        ));
                    }
                    if let Some(before) = before.and_then(|rows| rows.get(index)) {
                        if text(before.get("value_canon")) != text(now.get("value_canon")) {
                            let mut reason = OwnedJson::from_value(json!({
                                "condition_id": condition_id,
                                "kind": kind,
                                "committed_madi": madi,
                                "identity": observation_identity(now),
                                "before": null,
                                "after": null,
                            }));
                            reason.value_mut()["before"] = before.clone().into_parent_value();
                            reason.value_mut()["after"] = now.clone().into_parent_value();
                            reasons.push(reason);
                        }
                    }
                    }
                }
                if before.is_some_and(|rows| rows.len() > now.map_or(0, Vec::len)) {
                    return Err(format!(
                        "E_DEBUG_OBSERVATION_REMOVED: {} @ {}",
                        text(binding.get("name")),
                        text(binding.get("source_ref"))
                    ));
                }
            }
        }
        self.previous = current;
        self.previous_madi = Some(madi);
        let mut evidence = OwnedJson::from_value(json!({
            "schema": DEBUG_EVIDENCE_SCHEMA,
            "triggered": !reasons.is_empty(),
            "committed_madi": madi,
            "state_hash": text(frame.get("state_hash")),
            "debug_plan_hash": self.plan_hash,
            "reasons": null,
        }));
        evidence.value_mut()["reasons"] = JsonValue::Array(reasons.into_iter().map(OwnedJson::into_parent_value).collect());
        Ok(canonical_json(&evidence))
    }
}

pub fn evaluate_sealed_sequence(input: &JsonValue) -> Result<JsonValue, String> {
    let obj = input.as_object().ok_or("E_DEBUG_REPLAY_BAD_INPUT: replay는 object여야 합니다")?;
    check_debug_keys(obj, &["plan", "frames", "run_id", "source_identity", "revision_identity", "run_status", "retention"])?;
    let plan = input.get("plan").unwrap_or(&JsonValue::Null);
    let frames = input
        .get("frames")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| "E_DEBUG_REPLAY_FRAMES_MISSING: frames가 필요합니다".to_string())?;
    let mut evaluator = DebugEvaluator::from_plan(plan, None)?;
    let mut evaluated = Vec::new();
    let mut pauses = Vec::new();
    for frame in frames {
        let evidence = OwnedJson::from_value(evaluator.evaluate_frame(frame)?);
        if evidence.get("triggered").and_then(JsonValue::as_bool) == Some(true) {
            pauses.push(evidence.clone());
        }
        evaluated.push(evidence);
    }
    let mut result = OwnedJson::from_value(json!({
        "schema": "seamgrim.ddn_sealed_debug_replay.candidate.v1",
        "debug_plan_hash": evaluator.plan_hash(),
        "evaluated_prefix_length": frames.len(),
        "evaluated": null,
        "pause_sequence": null,
    }));
    result.value_mut()["evaluated"] = JsonValue::Array(evaluated.into_iter().map(OwnedJson::into_parent_value).collect());
    result.value_mut()["pause_sequence"] = JsonValue::Array(pauses.into_iter().map(OwnedJson::into_parent_value).collect());
    Ok(canonical_json(&result))
}

pub fn deterministic_debug_operation(
    operation: &str,
    input: &JsonValue,
) -> Result<JsonValue, String> {
    match operation.trim() {
        "trace" => build_public_observation_trace(input),
        "diff" => {
            let obj = input.as_object().ok_or("E_DEBUG_DIFF_BAD_INPUT: diff는 object여야 합니다")?;
            check_debug_keys(obj, &["a", "b"])?;
            diff_committed_frames(
            input.get("a").unwrap_or(&JsonValue::Null),
            input.get("b").unwrap_or(&JsonValue::Null),
        )
        },
        "plan" => validate_plan(input, None),
        "replay" => evaluate_sealed_sequence(input),
        other => Err(format!("E_DEBUG_OPERATION_UNSUPPORTED: {other}")),
    }
}

/// Runs the existing deterministic-debug file workflow through shared tool
/// authority. `Ok(Some(_))` is stdout output; `Ok(None)` means an artifact was
/// atomically published at `out_path`.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_deterministic_debug_file(
    operation: &str,
    input_path: &Path,
    out_path: Option<&Path>,
) -> Result<Option<String>, String> {
    let input_text = fs::read_to_string(input_path)
        .map_err(|error| format!("E_DEBUG_INPUT_READ: {} ({error})", input_path.display()))?;
    let input_json = OwnedJson::from_value(serde_json::from_str(&input_text)
        .map_err(|error| format!("E_DEBUG_JSON_INVALID: {error}"))?);
    let value = crate::runtime_surface::RuntimeJsonOutput::new(
        deterministic_debug_operation(operation, &input_json)?);
    let output = value.pretty_text()
        .map_err(|error| format!("E_DEBUG_OUTPUT_SERIALIZE: {error}"))? + "\n";

    let Some(out_path) = out_path else {
        return Ok(Some(output));
    };
    if out_path.exists() && !out_path.is_file() {
        return Err(format!(
            "E_DEBUG_OUTPUT_TARGET_NOT_FILE: {}",
            out_path.display()
        ));
    }
    write_text_artifact_atomic(out_path, &output)
        .map_err(|error| format!("E_DEBUG_OUTPUT_WRITE: {} ({error})", out_path.display()))?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    #[test]
    fn observation_rejection_cleans_unconsumed_owned_rows() {
        std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
            let mut tail = JsonValue::Bool(true);
            for _ in 0..20_000 { tail = JsonValue::Array(vec![tail]); }
            // 앞 행의 실패 뒤 남은 소유 값도 호출 스택에 의존하지 않고 해제해야 한다.
            let error = canonical_public_observation_events(vec![json!({}), tail]).unwrap_err();
            assert_eq!(error, "E_DEBUG_REQUIRED_IDENTITY: name가 비어 있습니다");
        }).unwrap().join().unwrap();
    }

    #[test]
    fn observation_trace_deep_staging_preserves_values_and_cleans_late_errors() {
        std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
            let mut deep = JsonValue::Bool(true);
            for _ in 0..20_000 { deep = JsonValue::Array(vec![deep]); }
            let deep = OwnedJson::from_value(deep);
            let mut valid_frame = OwnedJson::from_value(frame(0, "1"));
            valid_frame.value_mut()["input_snapshot"] = deep.clone().into_parent_value();
            valid_frame.value_mut()["checkpoint"] = deep.clone().into_parent_value();
            valid_frame.value_mut()["public_observations"][0]["value_text"] = deep.clone().into_parent_value();
            let make_root = |frames: Vec<OwnedJson>| {
                let mut root = OwnedJson::from_value(json!({"run_id":"run-1", "source_identity":"source-1",
                    "revision_identity":"revision-1", "run_status":"completed", "frames":null, "retention":null}));
                root.value_mut()["frames"] = JsonValue::Array(frames.into_iter().map(OwnedJson::into_parent_value).collect());
                root.value_mut()["retention"] = deep.clone().into_parent_value();
                root
            };
            let root = make_root(vec![valid_frame.clone()]);
            let result = OwnedJson::from_value(build_public_observation_trace(&root).unwrap());
            assert!(deep.equals_json(&result["trace"]["retention"]));
            assert!(deep.equals_json(&result["trace"]["samples"][0]["cells"][0]["value_text"]));
            assert_eq!(result["trace_hash"].as_str(), Some(public_observation_trace_hash(&result["trace"]).as_str()));
            let projection = OwnedJson::from_value(build_public_observation_table_projection(&result["trace"], "run-1").unwrap());
            assert!(deep.equals_json(&projection["tables"][0]["rows"][0]["cells"][0]["value_text"]));
            let mut next_frame = valid_frame.clone();
            next_frame.value_mut()["committed_madi"] = json!(1);
            next_frame.value_mut()["state_hash"] = json!("state-1");
            let mut changed_frame = next_frame.clone();
            changed_frame.value_mut()["public_observations"][0]["value_canon"] = json!("2");
            let diff = OwnedJson::from_value(diff_committed_frames(&valid_frame, &changed_frame).unwrap());
            assert_eq!(diff["input_changed"], json!(false));
            assert_eq!(diff["observation_changes"][0]["kind"], json!("value_changed"));
            assert!(deep.equals_json(&diff["observation_changes"][0]["after"]["value_text"]));
            let mut evaluator = DebugEvaluator::from_plan(&plan(), None).unwrap();
            let first = OwnedJson::from_value(evaluator.evaluate_frame(&valid_frame).unwrap());
            assert_eq!(first["triggered"], json!(false));
            let mut cloned_evaluator = evaluator.clone();
            let second = OwnedJson::from_value(cloned_evaluator.evaluate_frame(&changed_frame).unwrap());
            assert_eq!(second["triggered"], json!(true));
            assert!(deep.equals_json(&second["reasons"][0]["after"]["value_text"]));
            let mut stale = changed_frame.clone();
            stale.value_mut()["public_observations"][0]["dtype"] = json!("text");
            assert!(evaluator.evaluate_frame(&stale).unwrap_err().starts_with("E_DEBUG_OBSERVATION_BINDING_STALE"));
            let recovered = OwnedJson::from_value(evaluator.evaluate_frame(&changed_frame).unwrap());
            assert!(second.equals_json(&recovered));
            evaluator.reset_history();
            let reset = OwnedJson::from_value(evaluator.evaluate_frame(&changed_frame).unwrap());
            assert_eq!(reset["triggered"], json!(false));
            let mut replay_input = make_root(vec![valid_frame.clone(), changed_frame.clone()]);
            replay_input.value_mut()["plan"] = plan();
            let replay = OwnedJson::from_value(evaluate_sealed_sequence(&replay_input).unwrap());
            assert_eq!(replay["pause_sequence"].as_array().unwrap().len(), 1);
            assert!(second.equals_json(&replay["pause_sequence"][0]));
            replay_input.value_mut()["frames"].as_array_mut().unwrap().push(stale.into_parent_value());
            assert!(evaluate_sealed_sequence(&replay_input).is_err());
            drop(replay); drop(replay_input); drop(reset); drop(recovered); drop(second);
            drop(first); drop(cloned_evaluator); drop(evaluator); drop(diff); drop(changed_frame);
            let delta = make_root(vec![next_frame.clone()]);
            let full = make_root(vec![valid_frame.clone(), next_frame]);
            let rebuilt = OwnedJson::from_value(build_public_observation_trace(&full).unwrap());
            let rebuilt_projection = OwnedJson::from_value(build_public_observation_table_projection(&rebuilt["trace"], "run-1").unwrap());
            let (appended, hash, appended_projection) = append_public_observation_surface(&result["trace"], &projection, &delta).unwrap();
            let appended = OwnedJson::from_value(appended);
            let appended_projection = OwnedJson::from_value(appended_projection);
            assert!(appended.equals_json(&rebuilt["trace"]));
            assert_eq!(hash.as_str(), rebuilt["trace_hash"].as_str().unwrap());
            assert!(appended_projection.equals_json(&rebuilt_projection));
            let mut invalid_projection = projection.clone();
            invalid_projection.value_mut()["schema"] = json!("invalid");
            assert!(append_public_observation_surface(&result["trace"], &invalid_projection, &delta).is_err());
            let mut invalid_table = OwnedJson::clone_from_value(&result["trace"]);
            let invalid_cell = json!({"identity":{"name":"missing","source_ref":"missing.ddn"},"status":"present","value_canon":"1","value_text":"1"});
            invalid_table.value_mut()["samples"][0]["cells"].as_array_mut().unwrap().push(invalid_cell);
            assert!(build_public_observation_table_projection(&invalid_table, "run-1").is_err());
            let bad = OwnedJson::from_value(json!({"committed_madi":1}));
            let late_bad = make_root(vec![valid_frame.clone(), bad]);
            assert_eq!(build_public_observation_trace(&late_bad).unwrap_err(), "E_DEBUG_REQUIRED_IDENTITY: state_hash가 비어 있습니다");
            let duplicate = make_root(vec![valid_frame.clone(), valid_frame.clone()]);
            assert_eq!(build_public_observation_trace(&duplicate).unwrap_err(), "E_DEBUG_RUN_MADI_DUPLICATE: committed madi 0");
            let mut invalid_status = make_root(vec![valid_frame.clone()]);
            invalid_status.value_mut()["run_status"] = json!("invalid");
            assert_eq!(build_public_observation_trace(&invalid_status).unwrap_err(), "E_DEBUG_RUN_STATUS_UNSUPPORTED: invalid");
            let first = OwnedJson::clone_from_value(&valid_frame["public_observations"][0]);
            assert!(canonical_public_observation_events(vec![first.into_parent_value(), json!({})]).is_err());
            let mut bad_dataset = OwnedJson::clone_from_value(&valid_frame["public_observations"][0]);
            bad_dataset.value_mut()["dataset_target"] = deep.clone().into_parent_value();
            assert!(canonical_observation(bad_dataset.into_parent_value()).is_err());
            drop(invalid_table); drop(invalid_projection); drop(appended_projection); drop(appended);
            drop(rebuilt_projection); drop(rebuilt); drop(full); drop(delta); drop(projection);
            drop(invalid_status); drop(duplicate); drop(late_bad); drop(result); drop(root); drop(valid_frame); drop(deep);
        }).unwrap().join().unwrap();
    }

    #[test]
    fn canonical_observation_hashing_preserves_bytes_and_deep_cleanup() {
        use super::*;
        fn old(value: &JsonValue) -> JsonValue {
            match value {
                JsonValue::Object(map) => JsonValue::Object(map.iter().map(|(key, value)|
                    (key.clone(), old(value))).collect::<BTreeMap<_, _>>().into_iter().collect()),
                JsonValue::Array(items) => JsonValue::Array(items.iter().map(old).collect()),
                leaf => leaf.clone(),
            }
        }
        for value in [json!(null), json!({"z": [null, 1.25, "한글\n😀"], "a":{"z":[],"a":false}})] {
            assert_eq!(canonical_json(&value).to_string(), old(&value).to_string());
            assert_eq!(sha256_json(&value), format!("sha256:{}", hex::encode(Sha256::digest(serde_json::to_vec(&old(&value)).unwrap()))));
        }
        std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
            use crate::unit_wire::SnapshotJsonOwner;
            let mut deep = JsonValue::Bool(true);
            for _ in 0..20_000 { deep = JsonValue::Array(vec![deep]); }
            let deep = SnapshotJsonOwner::from_value(deep);
            let leaf_bytes = "[".repeat(20_000) + "true" + &"]".repeat(20_000);
            let root = SnapshotJsonOwner::from_value(JsonValue::Object([
                ("z".into(), json!(0)),
                ("samples".into(), JsonValue::Array(vec![JsonValue::Object([
                    ("extra".into(), deep.clone().into_parent_value()),
                    ("state_hash".into(), deep.clone().into_parent_value()),
                ].into_iter().collect())])),
            ].into_iter().collect()));
            let expected_trace_bytes = format!("{{\"samples\":[{{\"extra\":{leaf_bytes}}}],\"z\":0}}");
            assert_eq!(public_observation_trace_hash(&root), format!("sha256:{}", hex::encode(Sha256::digest(expected_trace_bytes.as_bytes()))));
            let input = SnapshotJsonOwner::from_value(JsonValue::Object([
                ("extra".into(), deep.clone().into_parent_value()),
                ("projection_hash".into(), deep.clone().into_parent_value()),
            ].into_iter().collect()));
            let expected_projection = format!("{{\"extra\":{leaf_bytes}}}");
            let expected_hash = format!("sha256:{}", hex::encode(Sha256::digest(expected_projection.as_bytes())));
            assert_eq!(public_observation_table_projection_hash(&input), expected_hash);
            let sealed = SnapshotJsonOwner::from_value(seal_public_observation_table_projection(input.into_parent_value()));
            assert_eq!(sealed["projection_hash"].as_str(), Some(expected_hash.as_str()));
            assert!(deep.equals_json(&sealed["extra"]));
            drop(sealed); drop(root); drop(deep);
        }).unwrap().join().unwrap();
    }

    use super::*;
    use std::path::PathBuf;
    use std::process;
    use std::sync::atomic::{AtomicU64, Ordering};

    static FILE_WORKFLOW_NONCE: AtomicU64 = AtomicU64::new(0);

    fn file_workflow_dir(label: &str) -> PathBuf {
        let nonce = FILE_WORKFLOW_NONCE.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "ddn_deterministic_debug_{label}_{}_{}",
            process::id(),
            nonce
        ))
    }

    fn observation(name: &str, source_ref: &str, value: &str) -> JsonValue {
        json!({
            "name": name,
            "dtype": "fixed64",
            "unit": "",
            "format": "ddn-canonical",
            "source_ref": source_ref,
            "value_canon": value,
            "value_text": value,
            "starts_observation_event": true,
        })
    }

    fn continuation_observation(name: &str, source_ref: &str, value: &str) -> JsonValue {
        let mut row = observation(name, source_ref, value);
        row["starts_observation_event"] = json!(false);
        row
    }

    fn frame(madi: u64, value: &str) -> JsonValue {
        json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "committed_madi": madi,
            "state_hash": format!("state-{madi}"),
            "input_snapshot": {"tick_id": madi},
            "public_observations": [observation("값", "main.ddn#bytes=10:13", value)],
        })
    }

    fn plan() -> JsonValue {
        json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "source_bytes_sha256": "abc",
            "conditions": [
                {"condition_id": "c1", "kind": "observation_changed", "binding": {
                    "name": "값", "dtype": "fixed64", "unit": "", "source_ref": "main.ddn#bytes=10:13"
                }},
                {"condition_id": "c2", "kind": "exact_madi", "madi": 2}
            ]
        })
    }

    #[test]
    fn file_workflow_stdout_and_atomic_artifact_are_identical() {
        let dir = file_workflow_dir("atomic");
        fs::create_dir_all(&dir).expect("create test dir");
        let input = dir.join("input.json");
        let output = dir.join("nested/result.detjson");
        fs::write(&input, serde_json::to_vec(&plan()).expect("serialize plan"))
            .expect("write input");

        let stdout = run_deterministic_debug_file("plan", &input, None)
            .expect("stdout workflow")
            .expect("stdout text");
        assert_eq!(
            run_deterministic_debug_file("plan", &input, Some(&output)),
            Ok(None)
        );
        assert_eq!(fs::read_to_string(&output).expect("read artifact"), stdout);
        assert_eq!(
            fs::read_dir(output.parent().expect("parent"))
                .expect("read output dir")
                .count(),
            1
        );

        fs::remove_dir_all(&dir).expect("remove test dir");
    }

    #[test]
    fn file_workflow_rejects_directory_target_without_publish() {
        let dir = file_workflow_dir("target_kind");
        fs::create_dir_all(&dir).expect("create test dir");
        let input = dir.join("input.json");
        let target = dir.join("blocked.detjson");
        fs::write(&input, serde_json::to_vec(&plan()).expect("serialize plan"))
            .expect("write input");
        fs::create_dir(&target).expect("create blocking directory");

        let error = run_deterministic_debug_file("plan", &input, Some(&target))
            .expect_err("directory target must fail closed");
        assert!(error.contains("E_DEBUG_OUTPUT_TARGET_NOT_FILE"));
        assert_eq!(fs::read_dir(&target).expect("read blocker").count(), 0);

        fs::remove_dir_all(&dir).expect("remove test dir");
    }

    #[test]
    fn trace_is_canonical_preserves_order_and_does_not_infer_missing_madi_status() {
        let input = json!({
            "project_id": "display-only",
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [frame(2, "2"), frame(0, "0")]
        });
        let first = build_public_observation_trace(&input).expect("trace");
        let second = build_public_observation_trace(&input).expect("trace");
        assert_eq!(first, second);
        assert_eq!(
            first["trace"]["schema"],
            json!(PUBLIC_OBSERVATION_TRACE_SCHEMA)
        );
        assert_eq!(
            first["trace"]["columns"][0]["identity"]["name"],
            json!("값")
        );
        assert_eq!(first["trace"]["samples"][0]["committed_madi"], json!(0));
        assert_eq!(first["trace"]["samples"][1]["committed_madi"], json!(2));
        assert!(first["trace"].get("gaps").is_none());
        assert!(text(first.get("trace_hash")).starts_with("sha256:"));
    }

    #[test]
    fn incremental_observation_surface_matches_full_rebuild_exactly() {
        let root = |run_id: &str, frames: Vec<JsonValue>| {
            json!({
                "project_id": "",
                "run_id": run_id,
                "source_identity": "source-1",
                "revision_identity": "revision-1",
                "run_status": "completed",
                "frames": frames,
            })
        };
        let wasm_frame = |madi: u64, value: &str| {
            let mut row = frame(madi, value);
            for key in ["run_id", "source_identity", "revision_identity"] {
                row.as_object_mut().expect("frame object").remove(key);
            }
            row
        };

        for (cells, widened) in [
            (vec![("fixed64", "0"), ("fixed64", "1"), ("fixed64", "2")], "fixed64"),
            (vec![("fixed64", "2"), ("integer_v1", "3000000000"), ("fixed64", "-5")], "integer_v1"),
            (vec![("integer_v1", "3000000000"), ("fixed64", "2")], "integer_v1"),
        ] {
        let empty =
            build_public_observation_trace(&root("run-0", Vec::new())).expect("empty trace");
        let mut incremental_trace = empty["trace"].clone();
        let mut incremental_projection =
            build_public_observation_table_projection(&incremental_trace, "run-0")
                .expect("empty projection");
        let mut all_frames = Vec::new();

        for (madi, (dtype, value)) in cells.into_iter().enumerate() {
            let mut next = wasm_frame(madi as u64, value);
            next["public_observations"][0]["dtype"] = json!(dtype);
            all_frames.push(next.clone());
            let run_id = format!("run-{}", all_frames.len());
            let (next_trace, incremental_hash, next_projection) =
                append_public_observation_surface(
                    &incremental_trace,
                    &incremental_projection,
                    &root(&run_id, vec![next]),
                )
                .expect("incremental append");
            incremental_trace = next_trace;
            incremental_projection = next_projection;

            let full = build_public_observation_trace(&root(&run_id, all_frames.clone()))
                .expect("full trace");
            let full_projection =
                build_public_observation_table_projection(&full["trace"], &run_id)
                    .expect("full projection");
            assert_eq!(incremental_trace, full["trace"]);
            assert_eq!(incremental_hash, text(full.get("trace_hash")));
            assert_eq!(incremental_projection, full_projection);
        }
            assert_eq!(incremental_trace["columns"][0]["dtype"], json!(widened));
            assert_eq!(incremental_projection["tables"].as_array().map(Vec::len), Some(1));
        }

        // A fraction beside a large integer is still a real change of type.
        let mut fraction = wasm_frame(0, "0.5");
        fraction["public_observations"][0]["dtype"] = json!("fixed64");
        let mut large = wasm_frame(1, "3000000000");
        large["public_observations"][0]["dtype"] = json!("integer_v1");
        assert!(build_public_observation_trace(&root("run-1", vec![fraction, large]))
            .unwrap_err().starts_with("E_DEBUG_OBSERVATION_BINDING_CHANGED"));
    }

    #[test]
    fn repeated_statement_emissions_become_ordered_rows_without_synthetic_identity() {
        let mut repeated = frame(4, "unused");
        repeated["public_observations"] = json!([
            observation("t", "main.ddn#bytes=100:101", "0"),
            continuation_observation("온도", "main.ddn#bytes=103:109", "80"),
            observation("t", "main.ddn#bytes=100:101", "1"),
            continuation_observation("온도", "main.ddn#bytes=103:109", "76")
        ]);
        let result = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [repeated]
        }))
        .expect("repeated statement emissions");
        let trace = &result["trace"];
        assert_eq!(trace["columns"].as_array().map(Vec::len), Some(2));
        assert_eq!(trace["samples"].as_array().map(Vec::len), Some(2));
        assert_eq!(trace["samples"][0]["committed_madi"], json!(4));
        assert_eq!(trace["samples"][1]["committed_madi"], json!(4));
        assert_eq!(trace["samples"][0]["cells"][0]["value_canon"], json!("0"));
        assert_eq!(trace["samples"][1]["cells"][0]["value_canon"], json!("1"));
        assert!(trace["columns"][0]["identity"]
            .get("observation_id")
            .is_none());
    }

    #[test]
    fn sparse_statuses_are_explicit_missing_requires_reason_and_no_interpolation_exists() {
        let mut sparse = frame(1, "1");
        sparse["public_observations"] = json!([]);
        sparse["public_observation_statuses"] = json!([
            {
                "name": "값",
                "source_ref": "main.ddn#bytes=10:13",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical",
                "status": "gap",
                "starts_observation_event": true
            },
            {
                "name": "다른값",
                "source_ref": "main.ddn#bytes=20:29",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical",
                "status": "missing",
                "reason": "#계산실패",
                "starts_observation_event": false
            },
            {
                "name": "지난값",
                "source_ref": "main.ddn#bytes=30:39",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical",
                "status": "pruned",
                "starts_observation_event": false
            }
        ]);
        let trace = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [sparse]
        }))
        .expect("sparse trace");
        let cells = trace["trace"]["samples"][0]["cells"]
            .as_array()
            .expect("cells");
        assert_eq!(
            cells
                .iter()
                .map(|cell| text(cell.get("status")))
                .collect::<Vec<_>>(),
            vec!["gap", "missing", "pruned"]
        );
        assert_eq!(cells[1]["reason"], json!("#계산실패"));
        assert!(trace["trace"].get("interpolation").is_none());

        let mut bad = frame(1, "1");
        bad["public_observations"] = json!([]);
        bad["public_observation_statuses"] = json!([{
            "name": "값",
            "source_ref": "main.ddn#bytes=10:13",
            "status": "missing",
            "starts_observation_event": true
        }]);
        let error = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [bad]
        }))
        .expect_err("missing reason required");
        assert!(error.contains("REQUIRED_IDENTITY"));
    }

    #[test]
    fn table_projection_preserves_authored_columns_events_and_same_name_source_refs() {
        let mut repeated = frame(4, "unused");
        repeated["public_observations"] = json!([
            observation("값", "app/main.ddn#bytes=100:103", "15"),
            continuation_observation("증가", "app/main.ddn#bytes=120:126", "2"),
            observation("값", "app/main.ddn#bytes=140:143", "2"),
            continuation_observation("다른", "app/main.ddn#bytes=150:156", "3"),
            observation("값", "app/main.ddn#bytes=100:103", "16"),
            continuation_observation("증가", "app/main.ddn#bytes=120:126", "2")
        ]);
        let bundle = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [repeated]
        }))
        .expect("trace");
        let trace = bundle["trace"].clone();
        let before = trace.clone();
        let trace_hash_before = public_observation_trace_hash(&trace);
        let table = build_public_observation_table_projection(&trace, "run-1").expect("table");

        assert_eq!(
            table["schema"],
            json!(PUBLIC_OBSERVATION_TABLE_PROJECTION_SCHEMA)
        );
        assert_eq!(table["presentation_state"], json!("ready"));
        assert_eq!(
            table["tables"][0]["columns"]
                .as_array()
                .expect("columns")
                .iter()
                .map(|column| text(column.pointer("/identity/name")))
                .collect::<Vec<_>>(),
            vec!["값", "증가"]
        );
        let same_name_refs = table["tables"]
            .as_array()
            .expect("tables")
            .iter()
            .map(|table| text(table.pointer("/columns/0/identity/source_ref")))
            .collect::<Vec<_>>();
        assert_eq!(
            same_name_refs,
            vec!["app/main.ddn#bytes=100:103", "app/main.ddn#bytes=140:143"]
        );
        assert_eq!(table["tables"].as_array().map(Vec::len), Some(2));
        let rows = table["tables"][0]["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["display_event_index"], json!(0));
        assert_eq!(rows[1]["display_event_index"], json!(2));
        assert_eq!(rows[0]["committed_madi"], json!(4));
        assert_eq!(rows[1]["committed_madi"], json!(4));
        assert_eq!(rows[0]["cells"][0]["value_text"], json!("15"));
        assert_eq!(rows[0]["cells"][1]["value_text"], json!("2"));
        assert_eq!(rows[1]["cells"][0]["value_text"], json!("16"));
        assert_eq!(rows[1]["cells"][1]["value_text"], json!("2"));
        assert_eq!(
            table["tables"][1]["rows"][0]["display_event_index"],
            json!(1)
        );
        assert_eq!(
            table["tables"][1]["rows"][0]["cells"][1]["value_text"],
            json!("3")
        );
        assert_eq!(table["source_trace_hash"], json!(trace_hash_before));
        let projection_hash = text(table.get("projection_hash"));
        assert!(projection_hash.starts_with("sha256:"));
        assert_eq!(
            projection_hash,
            public_observation_table_projection_hash(&table)
        );
        let mut synthetic_column_attack = table.clone();
        synthetic_column_attack["tables"][0]["columns"]
            .as_array_mut()
            .expect("columns")
            .push(json!({
                "identity": {"name": "output_9", "source_ref": "synthetic"},
                "label": "output_9",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical"
            }));
        assert_ne!(
            text(synthetic_column_attack.get("projection_hash")),
            public_observation_table_projection_hash(&synthetic_column_attack)
        );
        assert_eq!(trace, before);
        assert_eq!(public_observation_trace_hash(&trace), trace_hash_before);
        assert!(serde_json::to_string(&table)
            .expect("json")
            .find("project.obs.")
            .is_none());
        assert!(serde_json::to_string(&table)
            .expect("json")
            .find("output_")
            .is_none());
    }

    #[test]
    fn table_projection_ignores_project_and_sidecar_semantics_without_reordering_fields() {
        let mut authored = frame(3, "unused");
        authored["public_observations"] = json!([
            observation("x", "app/main.ddn#bytes=100:101", "1"),
            continuation_observation("y", "app/main.ddn#bytes=110:111", "2"),
            continuation_observation("vx", "app/main.ddn#bytes=120:122", "3"),
            continuation_observation("vy", "app/main.ddn#bytes=130:132", "4")
        ]);
        let base = json!({
            "project_id": "project-a",
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [authored]
        });
        let base_bundle = build_public_observation_trace(&base).expect("base trace");
        let base_table = build_public_observation_table_projection(&base_bundle["trace"], "run-1")
            .expect("base table");

        let mut attacked = base;
        attacked["project_id"] = json!("project-b");
        attacked["sidecar"] = json!({
            "units": {"x": "m", "y": "m", "vx": "m/s", "vy": "m/s"},
            "roles": {"x": "x-axis", "y": "y-axis"},
            "primary_view": "graph",
            "field_order": ["vy", "vx", "y", "x"]
        });
        let attacked_bundle = build_public_observation_trace(&attacked).expect("attacked trace");
        let attacked_table =
            build_public_observation_table_projection(&attacked_bundle["trace"], "run-1")
                .expect("attacked table");

        assert_ne!(
            base_bundle["trace_hash"], attacked_bundle["trace_hash"],
            "project lineage change must remain visible in the trace hash"
        );
        assert_eq!(
            base_table["tables"], attacked_table["tables"],
            "project id or sidecar changed authored table semantics"
        );
        let columns = attacked_table["tables"][0]["columns"]
            .as_array()
            .expect("columns");
        assert_eq!(
            columns
                .iter()
                .map(|column| text(column.pointer("/identity/name")))
                .collect::<Vec<_>>(),
            vec!["x", "y", "vx", "vy"]
        );
        assert!(columns
            .iter()
            .all(|column| text(column.get("unit")).is_empty()));
        assert!(attacked_bundle["trace"].get("sidecar").is_none());
    }

    #[test]
    fn table_projection_keeps_sparse_states_and_rejects_reason_forgery() {
        let mut sparse = frame(7, "unused");
        sparse["public_observations"] = json!([]);
        sparse["public_observation_statuses"] = json!([
            {
                "name": "틈",
                "source_ref": "main.ddn#bytes=10:13",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical",
                "status": "gap",
                "starts_observation_event": true
            },
            {
                "name": "빠짐",
                "source_ref": "main.ddn#bytes=20:26",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical",
                "status": "missing",
                "reason": "#원천없음",
                "starts_observation_event": false
            },
            {
                "name": "잘림",
                "source_ref": "main.ddn#bytes=30:36",
                "dtype": "fixed64",
                "unit": "",
                "format": "ddn-canonical",
                "status": "pruned",
                "starts_observation_event": false
            }
        ]);
        let bundle = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [sparse]
        }))
        .expect("sparse trace");
        let table = build_public_observation_table_projection(&bundle["trace"], "run-1")
            .expect("sparse table");
        let cells = table["tables"][0]["rows"][0]["cells"]
            .as_array()
            .expect("cells");
        assert_eq!(
            cells
                .iter()
                .map(|cell| text(cell.get("status")))
                .collect::<Vec<_>>(),
            vec!["gap", "missing", "pruned"]
        );
        assert!(cells[0].get("reason").is_none());
        assert_eq!(cells[1]["reason"], json!("#원천없음"));
        assert!(cells[2].get("reason").is_none());

        let mut forged = bundle["trace"].clone();
        forged["samples"][0]["cells"][1]["reason"] = json!("#임의이유");
        let error = build_public_observation_table_projection(&forged, "run-1")
            .expect_err("unsupported reason must fail");
        assert!(error.contains("MISSING_REASON_UNSUPPORTED"));

        let mut reason_on_gap = bundle["trace"].clone();
        reason_on_gap["samples"][0]["cells"][0]["reason"] = json!("#원천없음");
        let error = build_public_observation_table_projection(&reason_on_gap, "run-1")
            .expect_err("gap reason must fail");
        assert!(error.contains("REASON_FORBIDDEN"));
    }

    #[test]
    fn table_projection_preserves_all_three_approved_missing_reasons() {
        for reason in ["#계산실패", "#원천없음", "#기록손상"] {
            let projected = projected_table_cell(&json!({
                "status": "missing",
                "reason": reason,
            }))
            .expect("approved missing reason");
            assert_eq!(projected["status"], json!("missing"));
            assert_eq!(projected["reason"], json!(reason));
            assert!(projected.get("value_canon").is_none());
            assert!(projected.get("value_text").is_none());
        }
        let error = projected_table_cell(&json!({
            "status": "missing",
            "reason": "#임의이유",
        }))
        .expect_err("unsupported missing reason");
        assert!(error.contains("MISSING_REASON_UNSUPPORTED"));
    }

    #[test]
    fn table_projection_separates_no_opportunity_failure_and_cross_run() {
        let mut empty = frame(0, "unused");
        empty["public_observations"] = json!([]);
        let empty_bundle = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [empty]
        }))
        .expect("empty trace");
        let empty_table =
            build_public_observation_table_projection(&empty_bundle["trace"], "run-1")
                .expect("empty table");
        assert_eq!(empty_table["presentation_state"], json!("no_opportunity"));
        assert_eq!(empty_table["tables"], json!([]));

        let failed_bundle = build_public_observation_trace(&json!({
            "run_id": "run-failed",
            "source_identity": "source-failed",
            "revision_identity": "revision-failed",
            "run_status": "failed",
            "run_failure": {"code": "E_RUN", "message": "실행 실패"},
            "frames": []
        }))
        .expect("failed trace");
        let failed_table =
            build_public_observation_table_projection(&failed_bundle["trace"], "run-failed")
                .expect("failed table");
        assert_eq!(failed_table["presentation_state"], json!("run_failed"));
        assert_eq!(failed_table["run"]["failure"]["code"], json!("E_RUN"));
        assert_eq!(failed_table["tables"], json!([]));

        let mismatch =
            build_public_observation_table_projection(&empty_bundle["trace"], "run-other")
                .expect_err("cross-run projection must fail");
        assert!(mismatch.contains("RUN_MISMATCH"));

        let mut failed_with_sample = failed_bundle["trace"].clone();
        failed_with_sample["columns"] = json!([{
            "identity": {"name": "값", "source_ref": "main.ddn#bytes=1:4"},
            "dtype": "fixed64",
            "unit": "",
            "format": "ddn-canonical"
        }]);
        failed_with_sample["samples"] = json!([{
            "committed_madi": 0,
            "state_hash": "state-failed",
            "cells": [{
                "identity": {"name": "값", "source_ref": "main.ddn#bytes=1:4"},
                "status": "present",
                "value_canon": "1",
                "value_text": "1"
            }]
        }]);
        let error = build_public_observation_table_projection(&failed_with_sample, "run-failed")
            .expect_err("failed run samples must fail");
        assert!(error.contains("FAILED_RUN_HAS_SAMPLES"));
    }

    #[test]
    fn repeated_observations_preserve_earlier_changes() {
        let mut first = frame(0, "1");
        let mut second = frame(1, "2");
        for row in [&mut first, &mut second] {
            row["public_observations"].as_array_mut().unwrap()
                .push(observation("값", "main.ddn#bytes=10:13", "9"));
        }
        let diff = diff_committed_frames(&first, &second).unwrap();
        assert_eq!(diff["observation_changes"][0]["before"]["value_canon"], json!("1"));
        assert_eq!(diff["observation_changes"][0]["after"]["value_canon"], json!("2"));
        let mut evaluator = DebugEvaluator::from_plan(&plan(), None).unwrap();
        evaluator.evaluate_frame(&first).unwrap();
        assert_eq!(evaluator.evaluate_frame(&second).unwrap()["triggered"], json!(true));
    }

    #[test]
    fn rejects_unsupported_debug_input() {
        let mut bad = plan();
        bad["combine"] = json!("AND");
        assert!(validate_plan(&bad, None).is_err());
        bad = plan();
        bad["conditions"][0]["extra"] = json!(true);
        assert!(validate_plan(&bad, None).is_err());
        let mut missing = frame(1, "1");
        missing.as_object_mut().unwrap().remove("run_id");
        assert!(diff_committed_frames(&missing, &missing).is_err());
        let mut evaluator = DebugEvaluator::from_plan(&plan(), None).unwrap();
        assert!(evaluator.evaluate_frame(&missing).is_err());
        evaluator.evaluate_frame(&frame(1, "1")).unwrap();
        assert!(evaluator.evaluate_frame(&frame(0, "0")).is_err());
        assert!(evaluator.evaluate_frame(&frame(1, "1")).is_err());
    }

    #[test]
    fn diff_uses_public_observations_only() {
        let diff = diff_committed_frames(&frame(0, "0"), &frame(1, "1")).expect("diff");
        assert_eq!(
            diff["observation_changes"][0]["kind"],
            json!("value_changed")
        );
        assert_eq!(diff["state_hash_changed"], json!(true));
    }

    #[test]
    fn live_and_sealed_prefix_have_same_ordered_pause_sequence() {
        let frames = vec![frame(0, "0"), frame(1, "1"), frame(2, "2")];
        let replay =
            evaluate_sealed_sequence(&json!({"plan": plan(), "frames": frames})).expect("replay");
        assert_eq!(replay["pause_sequence"].as_array().map(Vec::len), Some(2));
        assert_eq!(replay["pause_sequence"][0]["committed_madi"], json!(1));
        assert_eq!(
            replay["pause_sequence"][1]["reasons"]
                .as_array()
                .map(Vec::len),
            Some(2)
        );
    }

    #[test]
    fn source_binding_and_unsupported_predicate_fail_closed() {
        assert!(DebugEvaluator::from_plan(&plan(), Some("other"))
            .unwrap_err()
            .contains("SOURCE_MISMATCH"));
        let mut unsupported = plan();
        unsupported["conditions"][0]["kind"] = json!("zero_crossing");
        assert!(DebugEvaluator::from_plan(&unsupported, None)
            .unwrap_err()
            .contains("UNSUPPORTED"));
    }

    #[test]
    fn cross_run_refusal_and_run_failure_are_not_sample_cells() {
        let mut mixed = frame(1, "1");
        mixed["run_id"] = json!("run-2");
        let error = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "completed",
            "frames": [frame(0, "0"), mixed]
        }))
        .expect_err("mixed run refused");
        assert!(error.contains("IDENTITY_MIXED"));

        let failed = build_public_observation_trace(&json!({
            "run_id": "run-1",
            "source_identity": "source-1",
            "revision_identity": "revision-1",
            "run_status": "failed",
            "run_failure": {"code": "E_RUNTIME", "message": "실행 실패"},
            "frames": []
        }))
        .expect("failed trace");
        assert_eq!(failed["trace"]["run_status"], json!("failed"));
        assert_eq!(failed["trace"]["run_failure"]["code"], json!("E_RUNTIME"));
        assert_eq!(failed["trace"]["samples"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn trace_hash_excludes_state_hash_but_includes_observation_value() {
        let base = |state_hash: &str, value: &str| {
            let mut row = frame(0, value);
            row["state_hash"] = json!(state_hash);
            build_public_observation_trace(&json!({
                "run_id": "run-1",
                "source_identity": "source-1",
                "revision_identity": "revision-1",
                "run_status": "completed",
                "frames": [row]
            }))
            .expect("trace")
        };
        assert_eq!(
            base("state-a", "1")["trace_hash"],
            base("state-b", "1")["trace_hash"]
        );
        assert_ne!(
            base("state-a", "1")["trace_hash"],
            base("state-a", "2")["trace_hash"]
        );
    }

    #[test]
    fn synthetic_observation_ids_are_rejected_without_migration_fallback() {
        let error = canonical_public_observation_events([json!({
            "observation_id": "project.obs.1",
            "name": "값",
            "source_ref": "main.ddn#bytes=10:13",
            "dtype": "fixed64",
            "value_canon": "1"
        })])
        .expect_err("synthetic id rejected");
        assert!(error.contains("SYNTHETIC_ID_REMOVED"));
    }
}

#[cfg(test)]
mod selected_table_seal_tests {
    use super::*;
    fn selection(source:&str,columns:&str)->ddonirang_lang::runtime::ResultTableSelection {
        use ddonirang_lang::{Stmt,stdlib::*};
        let mut program=ddonirang_lang::parse_v25(source,"selected-seal.ddn").unwrap();
        ddonirang_lang::canonicalize(&mut program).unwrap();
        // Internal selector input only; this does not claim public dispatch.
        let parsed=ddonirang_lang::parse_v25(&format!("선택 := {columns}."),"selector.ddn").unwrap();
        let Stmt::Definition{value,..}=&parsed.root_stmts[0] else{panic!("selector")};
        let candidate=crate::numeric_constraint_plan::table_selection_candidate(&program,value).unwrap();
        let (raw,digest)=result_table_registration_material(1).unwrap();
        let record:JsonValue=serde_json::from_str(raw).unwrap();
        let id=|key:&str|{let s=record[key].as_str().unwrap();std::array::from_fn(|i|u8::from_str_radix(&s[2*i..2*i+2],16).unwrap())};
        let checked=lookup_result_table_registration(&id("owner"),&id("definition"),1,digest,&[]).unwrap();
        candidate.into_typed(&checked).unwrap()
    }
    const SOURCE:&str="(거리: 2@m, 판정: \"도착\", 완료: 참) 내보임.";
    #[test]
    fn selected_table_seal_keeps_trace_and_changes_hash_for_actual_selected_content() {
        let run=crate::runtime_surface::run_summary_from_source(SOURCE,"selected-seal.ddn",Some(1)).unwrap();
        let trace=&run["public_observation_trace"];let before=trace.clone();let run_id=trace["run_id"].as_str().unwrap();
        let full=build_public_observation_table_projection(trace,run_id).unwrap();
        let selected=build_selected_public_observation_table_projection(trace,run_id,&selection(SOURCE,"차림[관찰.완료, 관찰.거리]")).unwrap();
        assert_eq!(trace,&before);assert_eq!(selected["schema"],full["schema"]);
        assert_eq!(selected["run"],full["run"]);assert_eq!(selected["source_trace_hash"],full["source_trace_hash"]);
        assert_ne!(selected["projection_hash"],full["projection_hash"]);
        assert_eq!(selected["projection_hash"],public_observation_table_projection_hash(&selected));
        assert_eq!(selected["tables"][0]["columns"][0],full["tables"][0]["columns"][2]);
        assert_eq!(selected["tables"][0]["columns"][1],full["tables"][0]["columns"][0]);
        assert_eq!(selected["tables"][0]["rows"][0]["cells"][0],full["tables"][0]["rows"][0]["cells"][2]);
        let reversed=build_selected_public_observation_table_projection(trace,run_id,&selection(SOURCE,"차림[관찰.거리, 관찰.완료]")).unwrap();
        assert_ne!(selected["projection_hash"],reversed["projection_hash"]);
    }
    #[test]
    fn selected_table_seal_rejects_run_source_and_preserves_absent_sample_states() {
        let run=crate::runtime_surface::run_summary_from_source(SOURCE,"selected-seal.ddn",Some(1)).unwrap();
        let trace=&run["public_observation_trace"];let run_id=trace["run_id"].as_str().unwrap();
        let chosen=selection(SOURCE,"차림[관찰.거리]");
        assert!(build_selected_public_observation_table_projection(trace,"other-run",&chosen).is_err());
        let stale=selection(&SOURCE.replace("2@m","3@m"),"차림[관찰.거리]");
        assert!(build_selected_public_observation_table_projection(trace,run_id,&stale).is_err());
        // Synthetic state mutations exercise preservation, not runtime production.
        for status in ["gap","missing","pruned"] {
            let mut synthetic=trace.clone();synthetic["samples"][0]["cells"][0]["status"]=json!(status);
            if status=="missing" {synthetic["samples"][0]["cells"][0]["reason"]=json!("#원천없음");}
            let selected=build_selected_public_observation_table_projection(&synthetic,run_id,&chosen).unwrap();
            let cell=&selected["tables"][0]["rows"][0]["cells"][0];
            assert_eq!(cell["status"],status);assert!(cell.get("value_canon").is_none());
            assert_eq!(selected["projection_hash"],public_observation_table_projection_hash(&selected));
        }
    }
}
