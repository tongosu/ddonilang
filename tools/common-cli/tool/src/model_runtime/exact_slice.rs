//! The exact solver seals completed relations and, once solving is complete,
//! the output projection prefix. Expression and observation work already
//! performed by the original owner is never repeated on protected reopen.
use super::*;
use crate::unit_wire::resumable_complete_state::{
    check_replayed_work_supply, decode_work_supply, encode_work_receipt_supply,
};
use crate::work_cost::{WorkSliceBudget, WorkSlicePosition};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CompletedRelation {
    target: String,
    numerator: String,
    denominator: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactCheckpoint {
    completed: Vec<CompletedRelation>,
    work_supply: Vec<u8>,
    slice_start: [u64; 4],
    renewals: u64,
    projection: Option<exact_projection::ExactProjectionState>,
}

#[derive(Serialize)]
struct ExactCheckpointRef<'a> {
    completed: &'a [CompletedRelation],
    work_supply: &'a [u8],
    slice_start: [u64; 4],
    renewals: u64,
    projection: Option<&'a exact_projection::ExactProjectionState>,
}

pub(super) struct ExactSolveProgress {
    pub(super) order: Vec<String>,
    pub(super) budget: WorkSliceBudget,
    pub(super) projection: Option<exact_projection::ExactProjectionState>,
    pub(super) prepared: Option<Result<preparation::PreparationSnapshot,String>>,
}

pub(super) fn custody_error(context: &ReceiptContext, span: ModelSpan) -> ModelExecutionError {
    failure(
        "E_MODEL_WORK_SLICE_CUSTODY_CANDIDATE", "model_work_slice",
        "정확 관계 실행조각의 계산 순서·결과 또는 누적 작업량 봉인이 다릅니다",
        span, context,
    )
}

fn checkpoint_bytes(
    order: &[String], environment: &BTreeMap<String, ExactQuantity>,
    work_supply: &[u8], position: WorkSlicePosition,
    projection: Option<&exact_projection::ExactProjectionState>,
) -> Result<Vec<u8>, String> {
    // Storage overhead is separate from logical execution work. Refuse an
    // oversized host packet before duplicating an arbitrarily large prefix;
    // the same live execution remains resumable locally.
    let too_large = || "E_MODEL_WORK_SLICE_ARCHIVE_LIMIT: 보호본의 크기 한도를 넘었습니다".to_string();
    let mut estimate = work_supply.len();
    let mut completed = Vec::new();
    for target in order {
        let value = &environment[target].base_value;
        let magnitude = value.numer().bits().checked_add(value.denom().bits()).ok_or_else(too_large)?;
        let encoded = usize::try_from(magnitude / 4 + 4).map_err(|_| too_large())?;
        estimate = estimate.checked_add(encoded).and_then(|n| n.checked_add(target.len() + 64)).ok_or_else(too_large)?;
        if estimate > slice_archive::ARCHIVE_LIMIT { return Err(too_large()); }
        completed.push(CompletedRelation {
            target: target.clone(),
            numerator: hex::encode(value.numer().to_signed_bytes_be()),
            denominator: hex::encode(value.denom().to_signed_bytes_be()),
        });
    }
    slice_archive::bounded_json_bytes(&ExactCheckpointRef {
        completed: &completed, work_supply,
        slice_start: position.start, renewals: position.renewals, projection,
    })
}

pub(super) async fn pause(
    solved: &ExactSolveProgress, environment: &BTreeMap<String, ExactQuantity>,
    projection: Option<&exact_projection::ExactProjectionState>,
    context: &ReceiptContext, span: ModelSpan, archive: Option<&ModelPassArchive<'_>>,
) -> Result<(), ModelExecutionError> {
    let budget = &solved.budget;
    let reject = || custody_error(context, span);
    let (position, supply) = {
        let meter = context.work_cost.borrow();
        let position = budget.paused_position(&meter).ok_or_else(reject)?;
        let supply = encode_work_receipt_supply(&meter.receipt()).map_err(|_| reject())?;
        (position, supply)
    };
    if let Some(archive) = archive {
        archive.capture_exact(|| checkpoint_bytes(&solved.order, environment, &supply, position, projection),solved.prepared.as_ref());
    }
    yield_model_slice().await;
    if let Some(archive) = archive { archive.clear(); }
    // The private future retains exclusive ownership of the ready graph,
    // completed order and exact values while suspended. Only its shared meter
    // can have an external observer; confirm its unchanged sealed supply.
    let meter = context.work_cost.borrow();
    check_replayed_work_supply(&supply, &meter.receipt()).map_err(|_| reject())?;
    let sealed = WorkSliceBudget::restore_paused(position, &meter).ok_or_else(reject)?;
    budget.resume_verified(sealed, &meter);
    Ok(())
}

fn decode_integer(surface: &str) -> Option<BigInt> {
    let bytes = hex::decode(surface).ok()?;
    let value = BigInt::from_signed_bytes_be(&bytes);
    (hex::encode(value.to_signed_bytes_be()) == surface).then_some(value)
}

fn decode_value(record: &CompletedRelation) -> Option<BigRational> {
    let numerator = decode_integer(&record.numerator)?;
    let denominator = decode_integer(&record.denominator)?;
    if !denominator.is_positive() { return None; }
    let value = BigRational::new(numerator.clone(), denominator.clone());
    (value.numer() == &numerator && value.denom() == &denominator).then_some(value)
}

pub(super) fn reopen(
    archive: &ModelPassArchive<'_>, definition: &ModelDefinition,
    declarations: &BTreeMap<&str, &ModelDeclaration>, ready: &mut ReadyRelationGraph<'_>,
    environment: &mut BTreeMap<String, ExactQuantity>, context: &ReceiptContext,
    prepared: Option<Result<preparation::PreparationSnapshot,String>>,
) -> Result<ExactSolveProgress, ModelExecutionError> {
    let reject = || custody_error(context, definition.span);
    let packet = archive.resume.ok_or_else(reject)?;
    if packet.backend_id != MODEL_BACKEND_ID || packet.phase!=slice_archive::ModelArchivePhase::Solver || !packet.samples.is_empty() { return Err(reject()); }
    let checkpoint: ExactCheckpoint = serde_json::from_slice(&packet.checkpoint).map_err(|_| reject())?;
    let completed = checkpoint.completed.len();
    if completed > definition.relations.len()
        || checkpoint.projection.as_ref().is_some_and(|projection| completed != definition.relations.len() || !projection.owners_indexed) { return Err(reject()); }

    let supplied = decode_work_supply(&checkpoint.work_supply).map_err(|_| reject())?;
    let counters=&supplied.counters;let limits=supplied.limits;
    let previous = archive.first_report.map(|report| &report["work_cost_receipt"]["counters"]);
    let previous_evaluations = previous.map_or(Some(0), |value| value["solver_evaluations"].as_u64()).ok_or_else(reject)?;
    let previous_observations = previous.map_or(Some(0), |value| value["public_observation_samples"].as_u64()).ok_or_else(reject)?;
    let expected_preceding = (definition.relations.len() as u64).checked_mul(u64::from(archive.pass)).ok_or_else(reject)?;
    if previous_evaluations != expected_preceding || limits != archive.binding.limits || !supplied.rd206_resource_capability || !supplied.slice_limits_enforced
        || counters.sealed_input_bytes != archive.binding.source_bytes
        || counters.call_depth_current != 0 || counters.call_depth_peak > limits.call_depth
        || counters.committed_madi != 0 || counters.external_events != 0
        || counters.created_identities != u64::from(archive.pass) + 1
        || counters.public_observation_samples != previous_observations
        || counters.public_observation_samples > limits.public_observation_samples
        || counters.result_artifact_bytes != 0 || counters.replay_capsule_bytes != 0
        || previous_evaluations.checked_add(completed as u64) != Some(counters.solver_evaluations) {
        return Err(reject());
    }
    let restored = supplied.into_meter();
    let budget = WorkSliceBudget::restore_paused(WorkSlicePosition {
        start: checkpoint.slice_start, renewals: checkpoint.renewals,
    }, &restored).ok_or_else(reject)?;

    // Rebuild just the dependency index from the source. Reinsert the
    // authenticated results in the exact ready-key order, without evaluating
    // their expressions again. The scratch preparation meter is replaced
    // only after the entire prefix and original work supply are admitted.
    let mut order = Vec::with_capacity(completed);
    for record in checkpoint.completed {
        let (target, relation) = ready.pop(context)?.ok_or_else(reject)?;
        if target != record.target { return Err(reject()); }
        let declaration = declarations.get(target).ok_or_else(reject)?;
        let base_value = decode_value(&record).ok_or_else(reject)?;
        let value = ExactQuantity {
            base_value,
            dimension: declaration.model_type.dimension.unwrap_or(UnitDim::NONE),
            numeric_kind: numeric_kind(declaration).map_err(|_| reject())?,
            authored_scale: BigRational::one(), authored_unit: None,
        };
        let value = assign_to_declaration(value, declaration, relation.provenance, context).map_err(|_| reject())?;
        environment.insert(record.target.clone(), value);
        order.push(record.target);
        ready.satisfy(target, relation.provenance, context)?;
    }
    budget.renew(&restored);
    *context.work_cost.borrow_mut() = restored;
    Ok(ExactSolveProgress { order, budget, projection: checkpoint.projection, prepared })
}
