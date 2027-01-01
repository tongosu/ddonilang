use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1;

/// Logical execution identity shared by Native and full WASM from the same source.
pub(crate) fn engine() -> Value {
    let nfc = ddonirang_core::bytes::UNICODE_VERSION;
    let grapheme = unicode_segmentation::UNICODE_VERSION;
    json!({
        "schema": "ddn.reproduction.engine.v1",
        "source_sha256": env!("DDN_RUNTIME_SOURCE_SHA256"),
        "numeric_profile": crate::ddn_runtime::EXECUTION_NUMERIC_PROFILE,
        "work_cost_table": crate::work_cost::WORK_COST_TABLE,
        "unicode": {
            "nfc": format!("{}.{}.{}", nfc.0, nfc.1, nfc.2),
            "grapheme": format!("{}.{}.{}", grapheme.0, grapheme.1, grapheme.2),
        },
        "capabilities": {
            "course_starter": cfg!(feature = "web-course-starter"),
            "beta_project": cfg!(feature = "beta-project-features"),
            "shared_modules": cfg!(feature = "v2-shared-modules"),
        },
    })
}

const CHECKPOINT_SCHEMA: &str = "ddn.reproduction.checkpoint.v2";
const SHARED_MODULES: &str = "shared_modules";

/// The checkpoint binds execution rules. Optional build capabilities are reported
/// separately and only the ones used by this checkpoint are required on reopen.
fn checkpoint_engine() -> Value {
    let mut identity = engine();
    identity.as_object_mut().expect("engine identity is an object").remove("capabilities");
    identity
}

pub(crate) fn verify_checkpoint_engine(manifest: &Value) -> Result<(), String> {
    let expected = checkpoint_engine();
    if manifest["schema"] == CHECKPOINT_SCHEMA
        && manifest["engine"]["work_cost_table"] != expected["work_cost_table"]
    {
        return Err("E_REPRODUCTION_WORK_COST_TABLE: 저장한 판과 지금 판의 작업량 계산 기준이 달라 여기서 이어 실행할 수 없습니다. 원본은 바뀌지 않았습니다. 저장할 때 쓴 판에서는 열 수 있습니다. 지금 판에서는 원문을 따로 열어 새 작품에서 처음부터 실행하세요.".into());
    }
    if manifest["schema"] != CHECKPOINT_SCHEMA {
        return Err("E_REPRODUCTION_ENGINE: 저장할 때 사용한 실행기·Unicode·수치 판과 다릅니다".into());
    }
    if manifest["engine"] != expected {
        return Err("E_REPRODUCTION_ENGINE: 저장할 때 사용한 실행기·Unicode·수치 판과 다릅니다. 이전 판에서 저장한 작품입니다. 원본은 바뀌지 않았습니다. 저장할 때 쓴 판에서는 열 수 있습니다.".into());
    }
    let features = manifest["required_features"].as_array()
        .ok_or("E_REPRODUCTION_FEATURES: 사용한 기능 목록을 읽을 수 없습니다")?;
    verify_features(features, cfg!(feature = "v2-shared-modules"))
}

fn verify_features(features: &[Value], shared_modules: bool) -> Result<(), String> {
    let mut previous = "";
    for feature in features {
        let name = feature.as_str()
            .filter(|name| !name.is_empty() && name.len() <= 64
                && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_'))
            .ok_or("E_REPRODUCTION_FEATURES: 사용한 기능 이름이 올바르지 않습니다")?;
        if name <= previous {
            return Err("E_REPRODUCTION_FEATURES: 사용한 기능 목록의 순서가 다르거나 이름이 중복됩니다".into());
        }
        if name != SHARED_MODULES || !shared_modules {
            return Err(format!("E_REPRODUCTION_FEATURE_REQUIRED: 이 실행기에 필요한 기능이 없습니다: {name}"));
        }
        previous = name;
    }
    Ok(())
}

/// The existing runtime payload and revision seal are the authority for the
/// saved work. This companion binds the conditions used to write that checkpoint.
pub(crate) fn saved_conditions(
    owned: &VerifiedSavedAuthoredProjectV1,
    revision: &[u8],
    payload_sha256: &str,
) -> Result<Value, String> {
    let revision = crate::project_revision_envelope::verify_rd631_canonical_envelope_bytes(revision)
        .map_err(|_| "E_REPRODUCTION_REVISION: 저장 판의 정본 기록을 읽을 수 없습니다")?;
    let dependency = revision.get("dependency_resolution_identity")
        .ok_or("E_REPRODUCTION_REVISION: 의존 결속이 없습니다")?;
    let sources = owned.sources();
    let mut registered_ddl = Vec::new();
    if let Some(context) = sources.first_callable_context() {
        registered_ddl.push(registered("first_callable", context.compiler_context().ddl_source()));
    }
    if let Some(context) = sources.public_callable_context() {
        let mut row = registered("public_callable", context.compiler_context().ddl_source());
        if let Some(bundle) = context.selected_bundle() {
            row["bundle"] = serde_json::to_value(bundle).map_err(|_| "E_REPRODUCTION_MANIFEST_ENCODING")?;
        }
        registered_ddl.push(row);
    }
    if let Some(context) = sources.logic_callable_context() {
        registered_ddl.push(registered("logic_callable", context.ddl_source()));
    }
    let installed = sources.public_callable_artifact().map(|artifact| artifact.installed_gaji_evidence())
        .transpose()?.flatten();
    // RD-631 issues a dependency identity only for the verified saved dependency closure.
    // Its Installed DDL route is admitted on both builds without the optional helper gate.
    let required_features = if !dependency.is_null() && installed.is_none() {
        vec![SHARED_MODULES]
    } else {
        Vec::new()
    };
    let mut manifest = json!({
        "schema": CHECKPOINT_SCHEMA,
        "checkpoint_payload_sha256": payload_sha256,
        "engine": checkpoint_engine(),
        "required_features": required_features,
        "source_profile": owned.project().source_profile,
        "dependency_resolution_identity": dependency,
        "registered_ddl": registered_ddl,
    });
    if let Some(installed) = installed {
        manifest["installed_gaji"] = installed;
    }
    Ok(manifest)
}

fn registered(kind: &str, source: &str) -> Value {
    json!({"kind": kind, "content_sha256": hex::encode(Sha256::digest(source.as_bytes()))})
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_rejects_cost_table_change_even_when_engine_source_matches() {
        let current = json!({
            "schema": CHECKPOINT_SCHEMA,
            "engine": checkpoint_engine(),
            "required_features": [],
        });
        verify_checkpoint_engine(&current).unwrap();
        for (key, value) in [("revision", json!(0)), ("content_sha256", json!("0".repeat(64)))] {
            let mut changed = current.clone();
            changed["engine"]["work_cost_table"][key] = value;
            let error = verify_checkpoint_engine(&changed).unwrap_err();
            assert!(error.starts_with("E_REPRODUCTION_WORK_COST_TABLE:"));
            assert!(error.contains("원본은 바뀌지 않았습니다. 저장할 때 쓴 판에서는 열 수 있습니다."));
        }
    }

    #[test]
    fn checkpoint_engine_mismatch_explains_previous_version() {
        let mut saved = json!({
            "schema": CHECKPOINT_SCHEMA,
            "engine": checkpoint_engine(),
            "required_features": [],
        });
        saved["engine"]["source_sha256"] = json!("0".repeat(64));
        let error = verify_checkpoint_engine(&saved).unwrap_err();
        assert!(error.starts_with("E_REPRODUCTION_ENGINE:"));
        assert!(error.contains("원본은 바뀌지 않았습니다. 저장할 때 쓴 판에서는 열 수 있습니다."));
    }

    #[test]
    fn checkpoint_features_require_only_used_capabilities() {
        assert!(verify_features(&[], false).is_ok());
        assert!(verify_features(&[], true).is_ok());
        assert!(verify_features(&[json!(SHARED_MODULES)], true).is_ok());
        let error = verify_features(&[json!(SHARED_MODULES)], false).unwrap_err();
        assert_eq!(error, "E_REPRODUCTION_FEATURE_REQUIRED: 이 실행기에 필요한 기능이 없습니다: shared_modules");
        let unknown = verify_features(&[json!("future_helper")], true).unwrap_err();
        assert!(unknown.ends_with(": future_helper"));
        assert!(verify_features(&[json!(SHARED_MODULES), json!(SHARED_MODULES)], true)
            .unwrap_err().starts_with("E_REPRODUCTION_FEATURES:"));
    }
}
