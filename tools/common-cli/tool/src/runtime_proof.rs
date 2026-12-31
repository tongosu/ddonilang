// 기존 실행기가 발급한 증명 기록의 직렬화·인증서 부속 출력만 담당한다.
// 명제 검사나 verified/state/trace 값의 발급·대체는 수행하지 않는다.
use std::path::{Path, PathBuf};
use serde_json::{json, Value as JsonValue};
use crate::artifact_output::{existing_input_output_alias, write_artifact_set_atomic, ArtifactPayload};
use crate::cert;

pub fn sidecar_proof_output_path(path: &Path, label: &str) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("proof.detjson");
    let stem = file_name.strip_suffix(".detjson").unwrap_or(file_name);
    path.with_file_name(format!("{stem}.{label}.detjson"))
}

fn required_json_string_field(root: &JsonValue, key: &str) -> Result<String, String> {
    root.get(key)
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| format!("E_PROOF_CERT_FIELD_MISSING {}", key))
}

fn required_json_bool_field(root: &JsonValue, key: &str) -> Result<bool, String> {
    root.get(key)
        .and_then(JsonValue::as_bool)
        .ok_or_else(|| format!("E_PROOF_CERT_FIELD_MISSING {}", key))
}

fn required_json_u64_field(root: &JsonValue, key: &str) -> Result<u64, String> {
    root.get(key)
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| format!("E_PROOF_CERT_FIELD_MISSING {}", key))
}

/// The execution path supplies its actual evidence and lineage.
#[doc(hidden)]
pub struct RuntimeProofEvidence<'a> {
    pub entry: &'a str,
    pub seed: u64,
    pub ticks: u64,
    pub ssot_version: &'a str,
    pub toolchain_version: &'a str,
    pub canonical_hash: &'a str,
    pub canonical_hash_method: &'a str,
    pub state_hash: &'a str,
    pub trace_hash: &'a str,
    pub trace_log_count: usize,
    pub contract_diags: Vec<JsonValue>,
    pub diagnostic_failures: Vec<JsonValue>,
    pub solver_translation: JsonValue,
    pub proof_runtime_events: Vec<JsonValue>,
    pub runtime_error: Option<JsonValue>,
}

#[doc(hidden)]
pub fn build_runtime_proof_document(evidence: RuntimeProofEvidence<'_>) -> Result<JsonValue, String> {
    let solver_translation_hash = proof_json_sha256(&evidence.solver_translation)?;
    let proof_runtime_count = evidence.proof_runtime_events.len();
    let proof_runtime = build_proof_runtime(&evidence.proof_runtime_events);
    let proof_runtime_hash = proof_json_sha256(&proof_runtime)?;
    let verified = evidence.contract_diags.is_empty()
        && evidence.diagnostic_failures.is_empty()
        && evidence.runtime_error.is_none();
    let mut root = json!({
        "schema": "ddn.proof.detjson.v0",
        "kind": "run_contract_certificate_v1",
        "entry": evidence.entry,
        "seed": crate::input_receipt::exact_u64_text(evidence.seed),
        "ticks": evidence.ticks,
        "ssot_version": evidence.ssot_version,
        "toolchain_version": evidence.toolchain_version,
        "canonical_body_hash": evidence.canonical_hash,
        "canonical_body_hash_method": evidence.canonical_hash_method,
        "solver_translation_hash": solver_translation_hash,
        "proof_runtime_hash": proof_runtime_hash,
        "state_hash": evidence.state_hash,
        "trace_hash": evidence.trace_hash,
        "verified": verified,
        "contract_diag_count": evidence.contract_diags.len(),
        "diagnostic_failure_count": evidence.diagnostic_failures.len(),
        "trace_log_count": evidence.trace_log_count,
        "proof_runtime_count": proof_runtime_count,
        "contract_diags": evidence.contract_diags,
        "diagnostic_failures": evidence.diagnostic_failures,
        "solver_translation": evidence.solver_translation,
        "proof_runtime": proof_runtime,
    });
    if let Some(runtime_error) = evidence.runtime_error {
        root["runtime_error"] = runtime_error;
    }
    Ok(root)
}

#[doc(hidden)]
pub fn contract_diagnostic_proof_row(
    kind: &str, mode: &str, message: &str, line: u64, col: u64,
) -> JsonValue {
    json!({ "kind": kind, "mode": mode, "message": message, "line": line, "col": col })
}

pub(crate) fn projected_contract_proof_rows(diagnostics: &[JsonValue]) -> Option<Vec<JsonValue>> {
    diagnostics.iter().map(|diag| {
        let kind = match diag["contract_kind"].as_str()? {
            "pre" => "pre",
            "post" => "post",
            _ => return None,
        };
        let mode = match diag["mode"].as_str()? {
            "알림" => "alert",
            "물림" => "abort",
            _ => return None,
        };
        let message = diag["message"].as_str()?;
        let position = &diag["legacy_condition_position"];
        Some(contract_diagnostic_proof_row(kind, mode, message, position["line"].as_u64()?, position["col"].as_u64()?))
    }).collect()
}

pub(crate) fn contract_evidence_rows(
    original: &str,
    runtime: Option<&str>,
    events: &[crate::runtime_surface::CommittedContractDiagnostic],
) -> Vec<JsonValue> {
    use crate::lsp::{byte_range_to_lsp_range, range_to_byte_range, ByteRange, LspPosition, LspRange, PositionEncoding};
    let locations = runtime.and_then(|text| crate::preprocess::LegacyCommentLocations::for_contract_evidence(original, text));
    let project = |span: &ddonirang_core::signals::SourceSpan| -> Option<(usize, usize)> {
        let text = runtime?;
        let range = range_to_byte_range(text, LspRange {
            start: LspPosition { line: span.start_line.checked_sub(1)?, character: span.start_col? },
            end: LspPosition { line: span.end_line.checked_sub(1)?, character: span.end_col? },
        }, PositionEncoding::Utf16).ok()?;
        let (start, end) = if text == original {
            (range.start, range.end)
        } else {
            locations.as_ref()?.project(ddonirang_lang::Span::new(range.start, range.end))?
        };
        if original.get(start..end)? != text.get(range.start..range.end)? {
            return None;
        }
        Some((start, end))
    };
    events.iter().map(|evidence| {
        let projected = (|| {
            let span = evidence.event.source_span.as_ref()?;
            let (start, end) = project(span)?;
            let position = byte_range_to_lsp_range(original, ByteRange::new(start, end).ok()?, PositionEncoding::Utf16).ok()?;
            Some(json!({
                "file": span.file,
                "byte_start": start,
                "byte_end": end,
                "start_line": position.start.line + 1,
                "start_col": position.start.character,
                "end_line": position.end.line + 1,
                "end_col": position.end.character,
            }))
        })();
        let legacy_position = (|| {
            let span = evidence.condition_expression.as_ref()?;
            let (start, end) = project(span)?;
            // The historical lexer counted characters and started at column one.
            let position = byte_range_to_lsp_range(original, ByteRange::new(start, end).ok()?, PositionEncoding::Utf32).ok()?;
            Some(json!({
                "file": span.file,
                "byte_start": start,
                "byte_end": end,
                "line": position.start.line + 1,
                "col": position.start.character + 1,
            }))
        })();
        let mut row = crate::eco_atomic_wire::diag_event_json(&evidence.event);
        row["original_source_span"] = json!(projected);
        row["legacy_condition_position"] = json!(legacy_position);
        row
    }).collect()
}

#[doc(hidden)]
pub fn build_solver_translation_document(items: Vec<JsonValue>) -> JsonValue {
    let quantifier_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("quantifier".to_string()))
        .count();
    let case_analysis_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("case_analysis".to_string()))
        .count();
    let solver_open_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("solver_open".to_string()))
        .count();
    let proof_check_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("proof_check".to_string()))
        .count();
    json!({
        "schema": "ddn.proof.solver_translation.v0",
        "item_count": items.len(),
        "quantifier_count": quantifier_count,
        "case_analysis_count": case_analysis_count,
        "solver_open_count": solver_open_count,
        "proof_check_count": proof_check_count,
        "items": items,
    })
}

// Certify that the admitted AST cannot execute a solver or proof operator.
pub(crate) fn admits_contract_only_proof(program: &ddonirang_lang::ast::CanonProgram) -> bool {
    use ddonirang_lang::ast::{Expr, ExprKind, Literal, SeedKind, Stmt, ThunkEvalMode, TopLevelItem};

    fn value(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Literal(Literal::Int(_) | Literal::Fixed64(_) | Literal::Bool(_) | Literal::String(_))
            | ExprKind::Var(_) => true,
            ExprKind::Infix { left, op, right } => {
                matches!(op.as_str(), "+" | "-" | "*" | "==" | "!=" | "<" | "<=" | ">" | ">=")
                    && value(left) && value(right)
            }
            _ => false,
        }
    }

    fn statements(stmts: &[Stmt]) -> bool {
        stmts.iter().all(|stmt| match stmt {
            Stmt::Mutate { target, value: assigned, deferred: false, .. } =>
                matches!(&target.kind, ExprKind::Var(_)) && value(assigned),
            Stmt::Show { expr, .. } => value(expr),
            Stmt::Contract { condition, then_body, else_body, .. } => {
                let ExprKind::Eval { thunk, mode: ThunkEvalMode::Bool } = &condition.kind else {
                    return false;
                };
                let ExprKind::Thunk(body) = &thunk.kind else { return false; };
                matches!(body.stmts.as_slice(), [Stmt::Expr { expr, .. }] if value(expr))
                    && then_body.as_ref().is_none_or(|body| statements(&body.stmts))
                    && statements(&else_body.stmts)
            }
            _ => false,
        })
    }

    match (program.root_stmts.as_slice(), program.items.as_slice()) {
        (root, []) => statements(root),
        ([], [TopLevelItem::SeedDef(seed)]) if seed.canonical_name == "매틱"
            && matches!(seed.seed_kind, SeedKind::Umjikssi)
            && seed.proof_header.is_none() && seed.params.is_empty() && seed.type_params.is_empty()
            && seed.modifiers.is_empty() && seed.alternate_forms.is_empty() && seed.result_type.is_none() =>
            seed.body.as_ref().is_some_and(|body| statements(&body.stmts)),
        _ => false,
    }
}

fn build_proof_runtime(items: &[JsonValue]) -> JsonValue {
    let proof_check_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("proof_check".to_string()))
        .count();
    let proof_block_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("proof_block".to_string()))
        .count();
    let solver_check_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("solver_check".to_string()))
        .count();
    let solver_search_count = items
        .iter()
        .filter(|item| item["kind"] == JsonValue::String("solver_search".to_string()))
        .count();
    json!({
        "schema": "ddn.proof.runtime.v0",
        "item_count": items.len(),
        "proof_block_count": proof_block_count,
        "proof_check_count": proof_check_count,
        "solver_check_count": solver_check_count,
        "solver_search_count": solver_search_count,
        "items": items,
    })
}

#[doc(hidden)]
pub fn proof_json_sha256(value: &JsonValue) -> Result<String, String> {
    let text = serde_json::to_string(value).map_err(|e| format!("E_PROOF_JSON {}", e))?;
    Ok(format!("sha256:{}", crate::detjson::sha256_hex(text.as_bytes())))
}

#[doc(hidden)]
pub fn encode_proof_json(value: &JsonValue) -> Result<String, String> {
    let text = serde_json::to_string_pretty(value).map_err(|err| format!("E_PROOF_JSON {err}"))?;
    Ok(format!("{text}\n"))
}

pub fn build_runtime_proof_certificate_candidate(
    proof_path: &Path,
    proof_bytes: &[u8],
    proof_doc: &JsonValue,
) -> Result<JsonValue, String> {
    let verified = required_json_bool_field(proof_doc, "verified")?;
    let profile = if verified { "clean" } else { "abort" };
    let contract_diag_count = required_json_u64_field(proof_doc, "contract_diag_count")?;
    let source_proof_schema = required_json_string_field(proof_doc, "schema")?;
    let source_proof_kind = required_json_string_field(proof_doc, "kind")?;
    let canonical_body_hash = required_json_string_field(proof_doc, "canonical_body_hash")?;
    let proof_runtime_hash = required_json_string_field(proof_doc, "proof_runtime_hash")?;
    let solver_translation_hash = required_json_string_field(proof_doc, "solver_translation_hash")?;
    let state_hash = required_json_string_field(proof_doc, "state_hash")?;
    let trace_hash = required_json_string_field(proof_doc, "trace_hash")?;
    let proof_subject_hash = format!("sha256:{}", crate::detjson::sha256_hex(proof_bytes));
    Ok(json!({
        "schema": "ddn.proof_certificate_v1_runtime_candidate.v1",
        "source_proof_path": proof_path.to_string_lossy().replace('\\', "/"),
        "source_proof_schema": source_proof_schema,
        "source_proof_kind": source_proof_kind,
        "profile": profile,
        "cert_manifest_schema": "ddn.cert_manifest.v1",
        "cert_algo": "sha256-proto",
        "verified": verified,
        "contract_diag_count": contract_diag_count,
        "proof_subject_hash": proof_subject_hash,
        "canonical_body_hash": canonical_body_hash,
        "proof_runtime_hash": proof_runtime_hash,
        "solver_translation_hash": solver_translation_hash,
        "state_hash": state_hash,
        "trace_hash": trace_hash,
    }))
}

pub fn build_runtime_proof_certificate_draft_artifact(
    proof_path: &Path,
    candidate: &JsonValue,
) -> Result<JsonValue, String> {
    let profile = required_json_string_field(candidate, "profile")?;
    let shared_shell = json!({
        "source_proof_schema": required_json_string_field(candidate, "source_proof_schema")?,
        "source_proof_kind": required_json_string_field(candidate, "source_proof_kind")?,
        "cert_manifest_schema": required_json_string_field(candidate, "cert_manifest_schema")?,
        "cert_algo": required_json_string_field(candidate, "cert_algo")?,
        "proof_runtime_hash": required_json_string_field(candidate, "proof_runtime_hash")?,
        "solver_translation_hash": required_json_string_field(candidate, "solver_translation_hash")?,
    });
    let state_delta = json!({
        "verified": required_json_bool_field(candidate, "verified")?,
        "contract_diag_count": required_json_u64_field(candidate, "contract_diag_count")?,
        "proof_subject_hash": required_json_string_field(candidate, "proof_subject_hash")?,
        "canonical_body_hash": required_json_string_field(candidate, "canonical_body_hash")?,
        "state_hash": required_json_string_field(candidate, "state_hash")?,
        "trace_hash": required_json_string_field(candidate, "trace_hash")?,
    });
    Ok(json!({
        "schema": "ddn.proof_certificate_v1_runtime_draft_artifact.v1",
        "source_proof_path": proof_path.to_string_lossy().replace('\\', "/"),
        "profile": profile,
        "shared_shell_key_count": 6,
        "state_delta_key_count": 6,
        "candidate_manifest": candidate,
        "shared_shell": shared_shell,
        "state_delta": state_delta,
    }))
}

#[doc(hidden)]
pub fn build_runtime_proof_certificate_signed_bundle(
    proof_path: &Path,
    candidate: &JsonValue,
    artifact: &JsonValue,
    cert_manifest: &JsonValue,
) -> Result<JsonValue, String> {
    Ok(json!({
        "schema": "ddn.proof_certificate_v1.v1",
        "source_proof_path": proof_path.to_string_lossy().replace('\\', "/"),
        "source_proof_schema": required_json_string_field(candidate, "source_proof_schema")?,
        "source_proof_kind": required_json_string_field(candidate, "source_proof_kind")?,
        "profile": required_json_string_field(candidate, "profile")?,
        "cert_manifest_schema": required_json_string_field(candidate, "cert_manifest_schema")?,
        "cert_algo": required_json_string_field(candidate, "cert_algo")?,
        "verified": required_json_bool_field(candidate, "verified")?,
        "contract_diag_count": required_json_u64_field(candidate, "contract_diag_count")?,
        "proof_subject_hash": required_json_string_field(candidate, "proof_subject_hash")?,
        "canonical_body_hash": required_json_string_field(candidate, "canonical_body_hash")?,
        "proof_runtime_hash": required_json_string_field(candidate, "proof_runtime_hash")?,
        "solver_translation_hash": required_json_string_field(candidate, "solver_translation_hash")?,
        "state_hash": required_json_string_field(candidate, "state_hash")?,
        "trace_hash": required_json_string_field(candidate, "trace_hash")?,
        "cert_pubkey": required_json_string_field(cert_manifest, "pubkey")?,
        "cert_signature": required_json_string_field(cert_manifest, "signature")?,
        "cert_manifest": cert_manifest,
        "runtime_candidate": candidate,
        "runtime_draft_artifact": artifact,
    }))
}

const PROOF_DRAFT: &str = "proof_certificate_v1_draft_artifact";
const PROOF_CANDIDATE: &str = "proof_certificate_v1_candidate";
const CERT_MANIFEST: &str = "cert_manifest";
const SIGNED_PROOF: &str = "proof_certificate_v1";

pub(crate) fn runtime_proof_sidecar_paths(proof_path: &Path, signed: bool) -> impl Iterator<Item = PathBuf> + '_ {
    [PROOF_DRAFT, PROOF_CANDIDATE, CERT_MANIFEST, SIGNED_PROOF]
        .into_iter()
        .take(if signed { 4 } else { 2 })
        .map(move |label| sidecar_proof_output_path(proof_path, label))
}

pub(crate) fn prepare_runtime_proof(
    proof_path: &Path,
    proof_doc: &JsonValue,
    proof_cert_key: Option<&Path>,
) -> Result<Vec<(PathBuf, String)>, String> {
    let proof_text = encode_proof_json(proof_doc)?;
    let candidate =
        build_runtime_proof_certificate_candidate(proof_path, proof_text.as_bytes(), proof_doc)?;
    let artifact = build_runtime_proof_certificate_draft_artifact(proof_path, &candidate)?;
    let mut files = vec![
        (proof_path.to_path_buf(), proof_text),
        (
            sidecar_proof_output_path(proof_path, PROOF_DRAFT),
            encode_proof_json(&artifact)?,
        ),
        (
            sidecar_proof_output_path(proof_path, PROOF_CANDIDATE),
            encode_proof_json(&candidate)?,
        ),
    ];
    if let Some(key_path) = proof_cert_key {
        let cert_manifest =
            cert::build_signed_manifest_json(proof_path, files[0].1.as_bytes(), key_path)?;
        let bundle = build_runtime_proof_certificate_signed_bundle(
            proof_path, &candidate, &artifact, &cert_manifest,
        )?;
        files.extend([
            (
                sidecar_proof_output_path(proof_path, CERT_MANIFEST),
                encode_proof_json(&cert_manifest)?,
            ),
            (
                sidecar_proof_output_path(proof_path, SIGNED_PROOF),
                encode_proof_json(&bundle)?,
            ),
        ]);
        if let Some((output, _)) = files.iter().find(|(path, _)| existing_input_output_alias(key_path, path)) {
            return Err(format!(
                "E_PROOF_OUTPUT_ALIASES_KEY {} -> {}",
                key_path.display(),
                output.display()
            ));
        }
    }

    Ok(files)
}

/// Publish the proof and its sidecars as a set after all payloads have been prepared.
pub fn publish_runtime_proof(
    proof_path: &Path, proof_doc: &JsonValue, proof_cert_key: Option<&Path>,
) -> Result<(), String> {
    let files = prepare_runtime_proof(proof_path, proof_doc, proof_cert_key)?;
    let payloads: Vec<_> = files.iter().map(|(target, text)| ArtifactPayload {
        target,
        bytes: text.as_bytes(),
    }).collect();
    write_artifact_set_atomic(&payloads)
}
