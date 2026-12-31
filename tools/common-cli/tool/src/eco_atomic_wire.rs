//! Compatibility report projection consumed by the existing eco frontdoor.
use ddonirang_core::platform::InputSnapshot;
use ddonirang_core::signals::DiagEvent;
use ddonirang_core::{
    candidate_disposition_name, canonical_commit_receipt_text, canonical_execution_binding_hash,
    canonical_execution_binding_text, canonical_input_snapshot_hash, ArithmeticFaultKind,
    AtomicCommitInputKind, AtomicCommitInputRecord, AtomicCommitReceipt, AtomicCommitStatus,
    CandidateIdentityScope, CanonicalExecutionBindingRecord, ExprTrace, InputSource,
    SeulgiIntent, Signal, SourceSpan, VecSignalSink,
};
use serde_json::{json, Map, Value as JsonValue};

use crate::runtime_surface::sha256_identity;

pub fn execution_binding_for_raw_source(
    source: &str,
    route: impl Into<String>,
    input: &InputSnapshot,
) -> CanonicalExecutionBindingRecord {
    CanonicalExecutionBindingRecord {
        route: route.into(),
        source_revision_digest: sha256_identity(source.as_bytes()),
        input_snapshot_digest: canonical_input_snapshot_hash(input),
    }
}

pub fn atomic_commit_input_json(record: &AtomicCommitInputRecord) -> JsonValue {
    let kind = match record.kind {
        AtomicCommitInputKind::LegacySinglePatchCompat => "legacy_single_patch_compat",
        AtomicCommitInputKind::CandidateBatch => "candidate_batch",
    };
    let identity_scope = match record.identity_scope {
        CandidateIdentityScope::PatchContentAndMadiCompat => "PatchContentAndMadiCompat",
        CandidateIdentityScope::PatchContentMadiAndExecutionBinding => {
            "PatchContentMadiAndExecutionBinding"
        }
        CandidateIdentityScope::DeclaredCandidateEnvelope => "DeclaredCandidateEnvelope",
    };
    let mut payload = json!({
        "schema": "ddn.atomic_commit_input.v0",
        "kind": kind,
        "identity_scope": identity_scope,
        "madi": record.madi,
        "candidate_ids": record.candidate_ids,
    });
    if let (Some(digest), Some(map)) = (
        record.execution_binding_digest.as_ref(),
        payload.as_object_mut(),
    ) {
        map.insert(
            "execution_binding_digest".to_string(),
            JsonValue::String(digest.clone()),
        );
    }
    payload
}

pub fn atomic_execution_binding_json(record: &CanonicalExecutionBindingRecord) -> JsonValue {
    json!({
        "schema": "ddn.atomic_execution_binding.v0",
        "route": record.route,
        "source_revision_digest": record.source_revision_digest,
        "input_snapshot_digest": record.input_snapshot_digest,
        "execution_binding_digest": canonical_execution_binding_hash(record),
        "canonical_detjson": canonical_execution_binding_text(record),
    })
}

pub fn atomic_commit_receipt_json(receipt: &AtomicCommitReceipt) -> JsonValue {
    let candidate_decisions = receipt
        .candidate_decisions
        .iter()
        .map(|decision| {
            json!({
                "candidate_id": decision.candidate_id,
                "disposition": candidate_disposition_name(decision.disposition),
            })
        })
        .collect::<Vec<_>>();
    let status = match receipt.status {
        AtomicCommitStatus::Committed => "committed",
        AtomicCommitStatus::Rejected => "rejected",
    };
    let diagnostic_sequence_range = receipt
        .diagnostic_sequence_range
        .map(|(start, end)| json!({"start": start, "end": end}))
        .unwrap_or(JsonValue::Null);
    json!({
        "schema": "ddn.atomic_commit_receipt.v0",
        "state_hash_scope": "full_nuri_world_v0",
        "madi": receipt.madi,
        "commit_id": receipt.commit_id,
        "initial_state_hash": format!("blake3:{}", receipt.initial_state_hash.to_hex()),
        "candidate_set_hash": receipt.candidate_set_hash,
        "ordered_candidate_ids": receipt.ordered_candidate_ids,
        "candidate_decisions": candidate_decisions,
        "status": status,
        "error": receipt.error.map(|error| error.code()),
        "conflict_keys": receipt.conflict_keys,
        "committed_state_hash": format!("blake3:{}", receipt.committed_state_hash.to_hex()),
        "diagnostic_sequence_range": diagnostic_sequence_range,
        "released_domain_emissions": receipt.released_domain_emissions,
        "emission_digest": receipt.emission_digest,
        "failure_consequence_ids": receipt.failure_consequence_ids,
        "receipt_hash": receipt.receipt_hash,
        "canonical_hashes_verified": receipt.canonical_hashes_verified,
        "canonical_detjson": canonical_commit_receipt_text(&receipt.canonical_record()),
    })
}

fn source_span_json(span: &SourceSpan) -> JsonValue {
    json!({
        "file": span.file,
        "start_line": span.start_line,
        "start_col": span.start_col,
        "end_line": span.end_line,
        "end_col": span.end_col,
    })
}

fn expr_trace_json(expr: &ExprTrace) -> JsonValue {
    json!({
        "tag": expr.tag,
        "text": expr.text,
    })
}

pub fn diag_event_json(event: &DiagEvent) -> JsonValue {
    json!({
        "schema": "ddn.diag_event.v0",
        "madi": event.madi,
        "seq": event.seq,
        "fault_id": event.fault_id,
        "rule_id": event.rule_id,
        "reason": event.reason,
        "sub_reason": event.sub_reason,
        "mode": event.mode,
        "contract_kind": event.contract_kind,
        "origin": event.origin,
        "targets": event.targets,
        "sam_hash": event.sam_hash,
        "source_span": event.source_span.as_ref().map(source_span_json),
        "expr": event.expr.as_ref().map(expr_trace_json),
        "message": event.message,
    })
}

fn signal_json(signal: &Signal) -> Result<JsonValue, String> {
    Ok(match signal {
        Signal::ArithmeticFault { ctx, kind } => {
            let kind_json = match kind {
                ArithmeticFaultKind::Overflow => {
                    return Err("E_RUNTIME_ARITH_OVERFLOW: 기존 경제 기록에는 범위 초과 신호 표현이 없습니다".to_string());
                }
                ArithmeticFaultKind::DivByZero => json!({"kind": "div_by_zero"}),
                ArithmeticFaultKind::DimensionMismatch { left, right } => json!({
                    "kind": "dimension_mismatch",
                    "left": left.format(),
                    "right": right.format(),
                }),
            };
            json!({
                "schema": "ddn.signal.v0",
                "kind": "arithmetic_fault",
                "fault_kind": kind_json,
                "context": {
                    "madi": ctx.tick_id,
                    "location": ctx.location,
                    "source_span": ctx.source_span.as_ref().map(source_span_json),
                    "expr": ctx.expr.as_ref().map(expr_trace_json),
                }
            })
        }
        Signal::Alrim { name } => json!({
            "schema": "ddn.signal.v0",
            "kind": "alrim",
            "name": name,
        }),
        Signal::Diag { event } => json!({
            "schema": "ddn.signal.v0",
            "kind": "diag",
            "event": diag_event_json(event),
        }),
    })
}

pub fn atomic_emission_payload_json(sink: &VecSignalSink) -> Result<JsonValue, String> {
    let signals = sink.signals.iter().map(signal_json).collect::<Result<Vec<_>, _>>()?;
    Ok(json!({
        "schema": "ddn.atomic_emission_payload.v0",
        "signals": signals,
        "diagnostics": sink.diag_events.iter().map(diag_event_json).collect::<Vec<_>>(),
    }))
}

pub fn input_snapshot_json(input: &InputSnapshot, rng_base_seed: Option<u64>) -> JsonValue {
    let mut out = Map::new();
    out.insert("tick_id".to_string(), json!(input.tick_id));
    out.insert("keys_pressed".to_string(), json!(input.keys_pressed));
    out.insert("last_key_name".to_string(), json!(input.last_key_name));
    out.insert("pointer_x_i32".to_string(), json!(input.pointer_x_i32));
    out.insert("pointer_y_i32".to_string(), json!(input.pointer_y_i32));
    out.insert("dt".to_string(), json!(input.dt.to_string()));
    out.insert(
        "frame_source".to_string(),
        json!(input.frame_source.label()),
    );
    out.insert(
        "frame_source_code".to_string(),
        json!(input.frame_source.code_u8()),
    );
    out.insert("rng_seed".to_string(), json!(crate::input_receipt::exact_u64_text(input.rng_seed)));
    if let Some(base_seed) = rng_base_seed {
        out.insert("rng_base_seed".to_string(), json!(crate::input_receipt::exact_u64_text(base_seed)));
    }
    out.insert(
        "ai_injections".to_string(),
        JsonValue::Array(
            input
                .ai_injections
                .iter()
                .map(|packet| {
                    json!({
                        "agent_id": packet.agent_id,
                        "recv_seq": packet.recv_seq,
                        "accepted_madi": packet.accepted_madi,
                        "target_madi": packet.target_madi,
                        "source": packet.source.label(),
                        "source_code": packet.source.code_u8(),
                        "source_meta": input_source_json(packet.source),
                        "intent": seulgi_intent_json(&packet.intent),
                    })
                })
                .collect(),
        ),
    );
    out.insert(
        "net_events".to_string(),
        JsonValue::Array(
            input
                .net_events
                .iter()
                .map(|event| {
                    json!({
                        "sender": event.sender.as_str(),
                        "seq": event.seq,
                        "order_key": event.order_key.as_str(),
                        "payload_detjson": event.payload_detjson.as_str(),
                        "source": event.source.label(),
                        "source_code": event.source.code_u8(),
                        "source_meta": input_source_json(event.source),
                    })
                })
                .collect(),
        ),
    );
    JsonValue::Object(out)
}

fn input_source_json(source: InputSource) -> JsonValue {
    json!({
        "label": source.label(),
        "code": source.code_u8(),
    })
}

fn seulgi_intent_json(intent: &SeulgiIntent) -> JsonValue {
    match intent {
        SeulgiIntent::None => json!({
            "kind": "none",
            "kind_code": intent.kind_u32(),
        }),
        SeulgiIntent::MoveTo { x, y } => json!({
            "kind": "move_to",
            "kind_code": intent.kind_u32(),
            "x": x.to_string(),
            "y": y.to_string(),
            "x_raw_i64": x.raw_i64(),
            "y_raw_i64": y.raw_i64(),
        }),
        SeulgiIntent::Attack { target_id } => json!({
            "kind": "attack",
            "kind_code": intent.kind_u32(),
            "target_id": target_id,
        }),
        SeulgiIntent::Say { text } => json!({
            "kind": "say",
            "kind_code": intent.kind_u32(),
            "text": text.as_str(),
        }),
    }
}
