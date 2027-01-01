//! Preparation is part of the same execution slice as solving. Its checkpoint
//! retains completed source-ordered bindings and the original cumulative meter.
//! Restoring a prepared environment never evaluates a completed expression.
use super::*;
use crate::unit_wire::resumable_complete_state::{check_replayed_work_supply, decode_work_supply, encode_work_receipt_supply};
use crate::work_cost::{WorkSliceBudget, WorkSlicePosition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use slice_archive::ModelArchivePhase;

pub(super) type Environment = BTreeMap<String, ExactQuantity>;

/// Source data and model values share one table, but not one name. A binding
/// whose name the model also declares is kept as `자료::이름`, which no model
/// path can spell. Every other binding keeps its plain name, so an environment
/// without such a clash is unchanged.
pub(super) fn source_key(name: &str, declarations: &BTreeMap<&str, &ModelDeclaration>) -> String {
    if declarations.contains_key(name) { outside_name(name) } else { name.to_owned() }
}
fn outside_name(name: &str) -> String { format!("자료::{name}") }

/// The expression as read outside the model: `처음=(위치: 위치)` starts from
/// the source value `위치`, not from the model's own `위치`.
pub(super) fn outside_expression<'a>(expr: &'a ModelExpr, values: &Environment) -> std::borrow::Cow<'a, ModelExpr> {
    fn rename(node: &mut ModelExprNode, values: &Environment) {
        match node {
            ModelExprNode::Path(path) => {
                let outside = outside_name(path);
                if values.contains_key(&outside) { *path = outside; }
            }
            ModelExprNode::Unary { operand, .. } | ModelExprNode::Group(operand) => rename(operand, values),
            ModelExprNode::Binary { left, right, .. } => { rename(left, values); rename(right, values); }
            _ => {}
        }
    }
    if !expr.references.iter().any(|name| values.contains_key(&outside_name(name))) {
        return std::borrow::Cow::Borrowed(expr);
    }
    let mut outside = expr.clone();
    if let Some(node) = &mut outside.node { rename(node, values); }
    std::borrow::Cow::Owned(outside)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) enum PreparationStage { Prelude, Fixed, Inputs, Required, Overrides, Admit, Complete }

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreparationCursor {
    pub(super) stage: PreparationStage,
    pub(super) next: usize,
}

impl PreparationCursor {
    pub(super) const START: Self = Self { stage: PreparationStage::Prelude, next: 0 };
    pub(super) const COMPLETE: Self = Self { stage: PreparationStage::Complete, next: 0 };

    pub(super) fn advance(&mut self) {
        self.stage = match self.stage {
            PreparationStage::Prelude => PreparationStage::Fixed,
            PreparationStage::Fixed => PreparationStage::Inputs,
            PreparationStage::Inputs => PreparationStage::Required,
            PreparationStage::Required => PreparationStage::Overrides,
            PreparationStage::Overrides | PreparationStage::Admit | PreparationStage::Complete => PreparationStage::Complete,
        };
        self.next = 0;
    }

    pub(super) fn advance_time(&mut self) {
        match self.stage {
            PreparationStage::Inputs => { self.stage=PreparationStage::Overrides; self.next=0; }
            PreparationStage::Overrides => { self.stage=PreparationStage::Admit; self.next=0; }
            _ => self.advance(),
        }
    }

    pub(super) fn prefix(self, stage: PreparationStage, length: usize) -> usize {
        if self.stage > stage { length } else if self.stage == stage { self.next } else { 0 }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuantityWire {
    numerator: String,
    denominator: String,
    dimension: [i8; UnitDim::AXIS_COUNT],
    kind: NumericKind,
    scale_numerator: String,
    scale_denominator: String,
    unit: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreparationSnapshot {
    pub(super) cursor: PreparationCursor,
    quantities: BTreeMap<String, QuantityWire>,
    pub(super) time_base: Option<BTreeMap<String,i64>>,
    pub(super) time_grid: Option<TimeGridWire>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimeGridWire {
    pub(super) end_raw: i64,
    pub(super) interval_raw: i64,
    pub(super) stride: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreparationCheckpoint {
    work_supply: Vec<u8>,
    slice_start: [u64; 4],
    renewals: u64,
}

pub(super) struct PreparedEnvironment {
    pub(super) values: Environment,
    pub(super) budget: WorkSliceBudget,
}

fn archive_limit() -> String { "E_MODEL_WORK_SLICE_ARCHIVE_LIMIT: 준비한 값이 보호본의 크기 한도를 넘었습니다".into() }

pub(super) fn invalid(context: &ReceiptContext, span: ModelSpan) -> ModelExecutionError {
    failure("E_MODEL_WORK_SLICE_CUSTODY_CANDIDATE", "model_work_slice",
        "모형 준비 실행조각의 입력·계산 위치·누적 작업량 봉인이 다릅니다", span, context)
}

fn signed_hex(value: &BigInt) -> String { hex::encode(value.to_signed_bytes_be()) }

fn decode_integer(surface: &str) -> Option<BigInt> {
    let value = BigInt::from_signed_bytes_be(&hex::decode(surface).ok()?);
    (signed_hex(&value) == surface).then_some(value)
}

fn decode_ratio(numerator: &str, denominator: &str) -> Option<BigRational> {
    let numerator = decode_integer(numerator)?;
    let denominator = decode_integer(denominator)?;
    if !denominator.is_positive() { return None; }
    let value = BigRational::new(numerator.clone(), denominator.clone());
    (value.numer() == &numerator && value.denom() == &denominator).then_some(value)
}

impl PreparationSnapshot {
    pub(super) fn capture(cursor: PreparationCursor, values: &Environment) -> Result<Self,String> {
        let mut size = 0usize;
        let mut quantities = BTreeMap::new();
        for (name, value) in values {
            let bits = [value.base_value.numer(),value.base_value.denom(),value.authored_scale.numer(),value.authored_scale.denom()]
                .into_iter().try_fold(0u64, |sum,part|sum.checked_add(part.bits())).ok_or_else(archive_limit)?;
            let bytes = usize::try_from(bits / 4 + 16).map_err(|_|archive_limit())?;
            size = size.checked_add(bytes).and_then(|n|n.checked_add(name.len()+value.authored_unit.as_ref().map_or(0,String::len)+256)).ok_or_else(archive_limit)?;
            if size > slice_archive::ARCHIVE_LIMIT { return Err(archive_limit()); }
            quantities.insert(name.clone(),QuantityWire {
                numerator:signed_hex(value.base_value.numer()),denominator:signed_hex(value.base_value.denom()),
                dimension:value.dimension.exponents(),kind:value.numeric_kind,
                scale_numerator:signed_hex(value.authored_scale.numer()),scale_denominator:signed_hex(value.authored_scale.denom()),
                unit:value.authored_unit.clone(),
            });
        }
        Ok(Self { cursor, quantities, time_base:None, time_grid:None })
    }

    pub(super) fn capture_time(cursor: PreparationCursor, values: &Environment, base: &BTreeMap<String,i64>) -> Result<Self,String> {
        let mut snapshot=Self::capture(cursor,values)?;
        let size=base.keys().try_fold(0usize,|sum,name|sum.checked_add(name.len().saturating_add(32))).ok_or_else(archive_limit)?;
        if size>slice_archive::ARCHIVE_LIMIT{return Err(archive_limit());}
        snapshot.time_base=Some(base.clone());
        Ok(snapshot)
    }

    pub(super) fn fingerprint(&self) -> Result<[u8;32],String> {
        Ok(Sha256::digest(slice_archive::bounded_json_bytes(self)?).into())
    }

    pub(super) fn decode_values(&self, context: &ReceiptContext, span: ModelSpan) -> Result<Environment,ModelExecutionError> {
        let reject=||invalid(context,span);
        self.quantities.iter().map(|(name,value)| {
            let base_value=decode_ratio(&value.numerator,&value.denominator).ok_or_else(reject)?;
            let authored_scale=decode_ratio(&value.scale_numerator,&value.scale_denominator).ok_or_else(reject)?;
            if !authored_scale.is_positive(){return Err(reject());}
            Ok((name.clone(),ExactQuantity {base_value,dimension:UnitDim::from_exponents(value.dimension),numeric_kind:value.kind,authored_scale,authored_unit:value.unit.clone()}))
        }).collect()
    }
}

fn stage_length(stage: PreparationStage, program: &ModelProgram, definition: &ModelDefinition, request: &RunRequest) -> usize {
    match stage {
        PreparationStage::Prelude => program.ir.exact_prelude_bindings.len(),
        PreparationStage::Fixed | PreparationStage::Required => definition.declarations.len(),
        PreparationStage::Inputs => request.input_bindings.len(),
        PreparationStage::Overrides => request.initial_overrides.len(),
        PreparationStage::Admit | PreparationStage::Complete => 0,
    }
}

fn exact_snapshot_values(snapshot: &PreparationSnapshot, program: &ModelProgram, definition: &ModelDefinition,
    request: &RunRequest, declarations: &BTreeMap<&str,&ModelDeclaration>, context: &ReceiptContext) -> Result<Environment,ModelExecutionError> {
    let cursor=snapshot.cursor;let reject=||invalid(context,definition.span);
    if cursor.stage==PreparationStage::Admit || cursor.next>stage_length(cursor.stage,program,definition,request)
        || snapshot.time_base.is_some() || snapshot.time_grid.is_some() {return Err(reject());}
    // Reconstruct only the source-owned binding names and their last writer.
    // The authenticated values are not obtained by rerunning their expressions.
    let mut owners=BTreeMap::new();
    for binding in &program.ir.exact_prelude_bindings[..cursor.prefix(PreparationStage::Prelude,program.ir.exact_prelude_bindings.len())] {
        if owners.insert(source_key(&binding.name,declarations),None).is_some() != binding.rebind {return Err(reject());}
    }
    for declaration in &definition.declarations[..cursor.prefix(PreparationStage::Fixed,definition.declarations.len())] {
        if !declaration.unknown && matches!(declaration.initialization,Initialization::Fixed(_)){owners.insert(declaration.name.clone(),Some(declaration));}
    }
    for field in &request.input_bindings[..cursor.prefix(PreparationStage::Inputs,request.input_bindings.len())] {
        let declaration=declarations.get(field.name.as_str()).ok_or_else(reject)?;
        if declaration.role!=PrimaryRole::Input || declaration.unknown{return Err(reject());}
        owners.insert(field.name.clone(),Some(*declaration));
    }
    for declaration in &definition.declarations[..cursor.prefix(PreparationStage::Required,definition.declarations.len())] {
        if declaration.role==PrimaryRole::Input && !owners.contains_key(&declaration.name){return Err(reject());}
    }
    for field in &request.initial_overrides[..cursor.prefix(PreparationStage::Overrides,request.initial_overrides.len())] {
        let declaration=declarations.get(field.name.as_str()).ok_or_else(reject)?;
        if !declaration.accepts_initial_override || declaration.unknown{return Err(reject());}
        owners.insert(field.name.clone(),Some(*declaration));
    }
    let values=snapshot.decode_values(context,definition.span)?;
    if owners.len()!=values.len(){return Err(reject());}
    for (name,owner) in owners {
        let value=values.get(&name).ok_or_else(reject)?;
        if let Some(declaration)=owner {
            if value.dimension!=declaration.model_type.dimension.unwrap_or(UnitDim::NONE)
                || value.numeric_kind!=numeric_kind(declaration).map_err(|_|reject())?
                || value.authored_unit!=declaration.model_type.unit
                || value.authored_scale!=unit_scale(declaration.model_type.unit.as_deref()).map_err(|_|reject())? {return Err(reject());}
            ensure_fixed_exact(value,declaration.identity.span,context,false).map_err(|_|reject())?;
            if matches!(declaration.model_type.name.as_str(),"바른수"|"큰바른수") {
                let authored=&value.base_value/&value.authored_scale;
                if !authored.denom().is_one(){return Err(reject());}
            }
        } else if value.numeric_kind!=NumericKind::Exact {return Err(reject());}
    }
    Ok(values)
}

pub(super) async fn pause_if_reached(
    cursor: PreparationCursor, values: &Environment, budget: &WorkSliceBudget,
    context: &ReceiptContext, span: ModelSpan, backend: &'static str, archive: Option<&ModelPassArchive<'_>>,
) -> Result<(),ModelExecutionError> {
    pause_with_snapshot(budget,context,span,backend,archive,||PreparationSnapshot::capture(cursor,values)).await
}

pub(super) async fn pause_with_snapshot(
    budget: &WorkSliceBudget, context: &ReceiptContext, span: ModelSpan, backend: &'static str,
    archive: Option<&ModelPassArchive<'_>>, snapshot: impl FnOnce()->Result<PreparationSnapshot,String>,
) -> Result<(),ModelExecutionError> {
    let reject=||invalid(context,span);
    let (position,supply)={
        let meter=context.work_cost.borrow();
        if !budget.reached(&meter){return Ok(());}
        let position=budget.paused_position(&meter).ok_or_else(reject)?;
        let supply=encode_work_receipt_supply(&meter.receipt()).map_err(|_|reject())?;
        (position,supply)
    };
    if let Some(archive)=archive {
        archive.capture_preparation(backend, ||slice_archive::bounded_json_bytes(&PreparationCheckpoint {
            work_supply:supply.clone(),slice_start:position.start,renewals:position.renewals,
        }),snapshot);
    }
    yield_model_slice().await;
    if let Some(archive)=archive {archive.clear();}
    let meter=context.work_cost.borrow();
    check_replayed_work_supply(&supply,&meter.receipt()).map_err(|_|reject())?;
    let sealed=WorkSliceBudget::restore_paused(position,&meter).ok_or_else(reject)?;
    budget.resume_verified(sealed,&meter);
    Ok(())
}

pub(super) fn reopen_budget(archive: &ModelPassArchive<'_>, context: &ReceiptContext, span: ModelSpan, current_identities:u64) -> Result<WorkSliceBudget,ModelExecutionError> {
    let reject=||invalid(context,span);
    let packet=archive.resume.ok_or_else(reject)?;
    if packet.phase!=ModelArchivePhase::Preparation {return Err(reject());}
    let checkpoint:PreparationCheckpoint=serde_json::from_slice(&packet.checkpoint).map_err(|_|reject())?;
    let supplied=decode_work_supply(&checkpoint.work_supply).map_err(|_|reject())?;
    let counters=&supplied.counters;let limits=supplied.limits;
    let previous=archive.first_report.map(|report|&report["work_cost_receipt"]["counters"]);
    let previous_evaluations=previous.map_or(Some(0),|v|v["solver_evaluations"].as_u64()).ok_or_else(reject)?;
    let previous_observations=previous.map_or(Some(0),|v|v["public_observation_samples"].as_u64()).ok_or_else(reject)?;
    let previous_work=previous.map_or(Some(0),|v|v["work_cost"].as_u64()).ok_or_else(reject)?;
    if limits!=archive.binding.limits || !supplied.rd206_resource_capability || !supplied.slice_limits_enforced || counters.sealed_input_bytes!=archive.binding.source_bytes
        || counters.call_depth_current!=0 || counters.call_depth_peak>limits.call_depth
        || counters.committed_madi!=0 || counters.external_events!=0
        || counters.created_identities!=u64::from(archive.pass)+current_identities
        || counters.solver_evaluations!=previous_evaluations || counters.public_observation_samples!=previous_observations
        || counters.work_cost<previous_work || counters.result_artifact_bytes!=0 || counters.replay_capsule_bytes!=0 {
        return Err(reject());
    }
    let restored=supplied.into_meter();
    let budget=WorkSliceBudget::restore_paused(WorkSlicePosition{start:checkpoint.slice_start,renewals:checkpoint.renewals},&restored).ok_or_else(reject)?;
    budget.renew(&restored);
    *context.work_cost.borrow_mut()=restored;
    Ok(budget)
}

pub(super) async fn prepare_exact(program:&ModelProgram,definition:&ModelDefinition,request:&RunRequest,context:&ReceiptContext,
    mut budget:WorkSliceBudget,archive:Option<&ModelPassArchive<'_>>) -> Result<PreparedEnvironment,ModelExecutionError> {
    let declarations=definition.declarations.iter().map(|declaration|(declaration.name.as_str(),declaration)).collect::<BTreeMap<_,_>>();
    let (mut cursor,mut values)=if let Some(archive)=archive.filter(|a|a.resume.is_some()) {
        let packet=archive.resume.ok_or_else(||invalid(context,request.span))?;
        if packet.backend_id!=MODEL_BACKEND_ID{return Err(invalid(context,request.span));}
        let snapshot=packet.preparation.as_ref().ok_or_else(||invalid(context,request.span))?;
        let environment=exact_snapshot_values(snapshot,program,definition,request,&declarations,context)?;
        if packet.phase==ModelArchivePhase::Solver {
            if snapshot.cursor.stage!=PreparationStage::Complete{return Err(invalid(context,request.span));}
            // The relation owner verifies and restores the original solver
            // meter. Preparation is not evaluated again in the scratch run.
            return Ok(PreparedEnvironment{values:environment,budget});
        }
        budget=reopen_budget(archive,context,request.span,1)?;
        (snapshot.cursor,environment)
    } else {
        budget.validate_live_execution(&context.work_cost.borrow()).map_err(|error|work_cost_failure(error,request.span,context))?;
        charge_model_elements(context,definition.span,definition.declarations.len())?;
        let values=BTreeMap::new();let cursor=PreparationCursor::START;
        pause_if_reached(cursor,&values,&budget,context,definition.span,MODEL_BACKEND_ID,archive).await?;
        (cursor,values)
    };
    while cursor.stage!=PreparationStage::Complete {
        let length=stage_length(cursor.stage,program,definition,request);
        if cursor.next==length {cursor.advance();continue;}
        let span=match cursor.stage {
            PreparationStage::Prelude=>{
                let binding=&program.ir.exact_prelude_bindings[cursor.next];
                charge_model_elements(context,binding.span,1)?;
                let key=source_key(&binding.name,&declarations);
                if values.contains_key(&key) != binding.rebind {return Err(failure("E_MODEL_EXACT_PRELUDE_DUP_CANDIDATE","model_binding_candidate",format!("자료 바인딩 '{}'{particle} 중복되었습니다",binding.name,
                    particle = ddonirang_lang::name_particle(&binding.name, "이")),binding.span,context));}
                let expression=outside_expression(&binding.value,&values);
                let node=expression.node.as_ref().ok_or_else(||failure("E_MODEL_EXACT_PRELUDE_VALUE_CANDIDATE","model_binding_candidate","자료 바인딩은 exact 산술 값이어야 합니다",binding.span,context))?;
                let quantity=eval_node(node,&values,Some(NumericKind::Exact),binding.span,context)?;
                values.insert(key,quantity);binding.span
            }
            PreparationStage::Fixed=>{
                let declaration=&definition.declarations[cursor.next];
                let span=declaration.identity.span;charge_model_elements(context,span,1)?;
                if !declaration.unknown {
                    if let Initialization::Fixed(value)=&declaration.initialization {
                        let quantity=evaluate_for_declaration(value,declaration,&values,context)?;
                        values.insert(declaration.name.clone(),quantity);
                    } else if matches!(declaration.initialization,Initialization::Guess(_)|Initialization::Computed) {
                        return Err(failure("E_MODEL_INITIALIZATION_UNSUPPORTED_CANDIDATE","model_capability_candidate",format!("선언 '{}'의 어림/계산 초기화는 #정밀 풀이방법 범위 밖입니다",declaration.name),span,context));
                    }
                }
                span
            }
            PreparationStage::Inputs=>{
                let field=&request.input_bindings[cursor.next];charge_model_elements(context,field.span,1)?;
                let declaration=declarations.get(field.name.as_str()).ok_or_else(||failure("E_MODEL_INPUT_EXTRA_CANDIDATE","model_binding_candidate",format!("들임 '{}' 선언이 없습니다",field.name),field.span,context))?;
                if declaration.role!=PrimaryRole::Input || declaration.unknown{return Err(failure("E_MODEL_INPUT_AUTHORITY_CANDIDATE","model_binding_candidate",format!("'{}'{particle} 들임으로 공급할 수 없습니다",field.name,
                    particle = ddonirang_lang::name_particle(&field.name, "은")),field.span,context));}
                let quantity=evaluate_for_declaration(&outside_expression(&field.value,&values),declaration,&values,context)?;values.insert(field.name.clone(),quantity);field.span
            }
            PreparationStage::Required=>{
                let declaration=&definition.declarations[cursor.next];let span=declaration.identity.span;
                charge_model_elements(context,span,1)?;
                if declaration.role==PrimaryRole::Input && !values.contains_key(&declaration.name){return Err(failure("E_MODEL_INPUT_MISSING_CANDIDATE","model_binding_candidate",format!("들임 '{}' 값이 없습니다",declaration.name),span,context));}
                span
            }
            PreparationStage::Overrides=>{
                let field=&request.initial_overrides[cursor.next];charge_model_elements(context,field.span,1)?;
                let declaration=declarations.get(field.name.as_str()).ok_or_else(||failure("E_MODEL_INITIAL_OVERRIDE_TARGET_CANDIDATE","model_binding_candidate",format!("처음 대상 '{}' 선언이 없습니다",field.name),field.span,context))?;
                if !declaration.accepts_initial_override || declaration.unknown{return Err(failure("E_MODEL_INITIAL_OVERRIDE_UNAUTHORIZED_CANDIDATE","model_binding_candidate",format!("선언 '{}'에는 처음받음 권한이 없습니다",field.name),field.span,context));}
                let quantity=evaluate_for_declaration(&outside_expression(&field.value,&values),declaration,&values,context)?;values.insert(field.name.clone(),quantity);field.span
            }
            PreparationStage::Admit|PreparationStage::Complete=>unreachable!("exact preparation stage"),
        };
        cursor.next+=1;
        if cursor.next==length{cursor.advance();}
        pause_if_reached(cursor,&values,&budget,context,span,MODEL_BACKEND_ID,archive).await?;
    }
    Ok(PreparedEnvironment{values,budget})
}
