//! Typed model-to-RK4 adapter. Public recipe admission is a separate boundary.
//! Reads real parsed owners/units/derivatives; does not rewrite source or issue identities.
use super::*;
use ddonirang_core::solver_rk4;
use ddonirang_core::signals::ArithmeticFaultKind;
use ddonirang_lang::model::{LoweredRelationNode, ModelEventKind};
use std::num::NonZeroU64;
use crate::work_cost::{WorkSliceBudget, WorkSlicePosition};
use sha2::{Digest, Sha256};
mod projection;
mod preparation;
use super::preparation::{PreparationSnapshot,TimeGridWire};

#[derive(Debug, Clone)]
struct Quantity { value:Fixed64, dimension:UnitDim }
#[cfg(test)]
#[derive(Debug)]
pub(super) struct TimeSample {pub step:u64,pub time:Fixed64,pub environment:BTreeMap<String,ExactQuantity>}
#[cfg(test)]
#[derive(Debug)]
pub(super) struct TimeRun {
    pub outcome:solver_rk4::Outcome,
    pub samples:Vec<TimeSample>,
    pub terminal:BTreeMap<String,ExactQuantity>,
    pub definition_identity:String,
    pub request_identity:String,
    pub source_hash:String,
    pub axis_owner:String,
    pub state_owners:Vec<String>,
    pub slice_renewals:u64,
}
type RawTimeSample = (u64, Fixed64, Vec<Fixed64>);

struct RawTimeRun {
    identity: Rk4SliceIdentity,
    outcome: solver_rk4::Outcome,
    samples: Vec<RawTimeSample>,
    budget: WorkSliceBudget,
    projection: Option<projection::ProjectionCheckpoint>,
    prepared: Option<Result<PreparationSnapshot,String>>,
}


#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Rk4SliceIdentity {
    source_hash: String,
    definition: String,
    request: String,
    grid_count: u64,
    start_raw: i64,
    interval_raw: i64,
    evaluation_ceiling: Option<u64>,
    observation_sha256: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Rk4SliceCheckpoint {
    identity: Rk4SliceIdentity,
    completed: u64,
    time_raw: i64,
    state_raw: Vec<i64>,
    evaluations: u64,
    observation_cursor: usize,
    sample_prefix_sha256: String,
    work_supply: Vec<u8>,
    slice_start: [u64;4],
    renewals: u64,
    projection: Option<projection::ProjectionCheckpoint>,
}

/// Retained samples already passed the solver's event and observation owner.
/// The private boundary binds their complete ordered raw prefix.
fn sample_prefix_sha256(samples: &[RawTimeSample]) -> String {
    let mut hash=Sha256::new();
    hash.update(b"ddn.model.rk4.sample_prefix.v1\0");
    hash.update((samples.len() as u64).to_be_bytes());
    for (step,time,state) in samples {
        hash.update(step.to_be_bytes());
        hash.update(time.raw_i64().to_be_bytes());
        hash.update((state.len() as u64).to_be_bytes());
        for value in state {hash.update(value.raw_i64().to_be_bytes());}
    }
    hex::encode(hash.finalize())
}

fn checkpoint_error(context:&ReceiptContext, span:ModelSpan, message:impl Into<String>) -> ModelExecutionError {
    failure("E_MODEL_WORK_SLICE_CUSTODY_CANDIDATE","model_work_slice",message,span,context)
}

/// A completed RK4 step is an atomic solver boundary. The next evaluation
/// uses a decoded cursor only after the exact source, work supply, and sample
/// prefix have been checked. This is private intra-run custody; the external
/// model result is still published only after the complete solve.
fn seal_rk4_slice(
    identity:&Rk4SliceIdentity, cursor:&solver_rk4::Outcome, samples:&[RawTimeSample],
    budget:&WorkSliceBudget, context:&ReceiptContext, span:ModelSpan,
) -> Result<(Vec<u8>, [u8;32]),ModelExecutionError> {
    let meter=context.work_cost.borrow();
    let position=budget.paused_position(&meter)
        .ok_or_else(||checkpoint_error(context,span,"실행조각의 한도 위치를 확인할 수 없습니다"))?;
    let work_supply=crate::unit_wire::resumable_complete_state::encode_work_receipt_supply(&meter.receipt())
        .map_err(|error|checkpoint_error(context,span,format!("작업량 봉인 실패: {error:?}")))?;
    let checkpoint=Rk4SliceCheckpoint{
        identity:identity.clone(),completed:cursor.steps,time_raw:cursor.time.raw_i64(),
        state_raw:cursor.state.iter().map(|v|v.raw_i64()).collect(),evaluations:cursor.evaluations,
        observation_cursor:samples.len(),sample_prefix_sha256:sample_prefix_sha256(samples),
        work_supply,slice_start:position.start,renewals:position.renewals,projection:None,
    };
    let bytes=serde_json::to_vec(&checkpoint)
        .map_err(|error|checkpoint_error(context,span,error.to_string()))?;
    let seal=Sha256::digest(&bytes).into();
    Ok((bytes,seal))
}

fn reopen_rk4_slice(
    identity:&Rk4SliceIdentity, observation_steps:&[u64], samples:&[RawTimeSample],
    expected_states:usize, bytes:&[u8], seal:&[u8;32], context:&ReceiptContext, span:ModelSpan,
) -> Result<(solver_rk4::Outcome,WorkSliceBudget),ModelExecutionError> {
    let reject=||checkpoint_error(context,span,"RK4 실행조각의 원문·계산 위치·관찰·작업량 봉인이 다릅니다");
    if &<[u8;32]>::from(Sha256::digest(bytes))!=seal {return Err(reject());}
    let record:Rk4SliceCheckpoint=serde_json::from_slice(bytes).map_err(|_|reject())?;
    reopen_rk4_record(identity, observation_steps, samples, expected_states, &record, context, span)
}

fn reopen_rk4_record(
    identity: &Rk4SliceIdentity, observation_steps: &[u64], samples: &[RawTimeSample],
    expected_states: usize, record: &Rk4SliceCheckpoint, context: &ReceiptContext, span: ModelSpan,
) -> Result<(solver_rk4::Outcome, WorkSliceBudget), ModelExecutionError> {
    let reject=||checkpoint_error(context,span,"RK4 실행조각의 원문·계산 위치·관찰·작업량 봉인이 다릅니다");
    let expected_time=i128::from(identity.start_raw)
        + i128::from(identity.interval_raw)*i128::from(record.completed);
    let observation_sha256=hex::encode(Sha256::digest(serde_json::to_vec(observation_steps).map_err(|_|reject())?));
    if &record.identity!=identity || record.completed>identity.grid_count
        || (record.projection.is_some() && record.completed != identity.grid_count)
        || record.completed.checked_mul(4)!=Some(record.evaluations)
        || expected_time!=i128::from(record.time_raw)
        || record.state_raw.len()!=expected_states
        || observation_sha256!=identity.observation_sha256
        || record.observation_cursor!=samples.len()
        || observation_steps.partition_point(|step|*step<=record.completed)!=samples.len()
        || !samples.iter().zip(observation_steps).all(|(sample,step)|{
            let time = i128::from(identity.start_raw) + i128::from(identity.interval_raw) * i128::from(*step);
            sample.0==*step && i128::from(sample.1.raw_i64())==time && sample.2.len()==expected_states
        })
        || record.sample_prefix_sha256!=sample_prefix_sha256(samples) {
        return Err(reject());
    }
    let meter=context.work_cost.borrow();
    crate::unit_wire::resumable_complete_state::check_replayed_work_supply(&record.work_supply,&meter.receipt())
        .map_err(|_|reject())?;
    let budget=WorkSliceBudget::restore_paused(WorkSlicePosition{
        start:record.slice_start,renewals:record.renewals
    },&meter).ok_or_else(reject)?;
    budget.renew(&meter);
    let cursor=solver_rk4::Outcome{time:Fixed64::from_raw_i64(record.time_raw),
        state:record.state_raw.iter().copied().map(Fixed64::from_raw_i64).collect(),
        steps:record.completed,evaluations:record.evaluations};
    Ok((cursor,budget))
}

fn reopen_authenticated_rk4_slice(
    archive: &ModelPassArchive<'_>, identity: &Rk4SliceIdentity, observation_steps: &[u64],
    expected_states: usize, context: &ReceiptContext, span: ModelSpan,
    prepared: Option<Result<PreparationSnapshot,String>>,
) -> Result<RawTimeRun, ModelExecutionError> {
    let reject = || checkpoint_error(context, span, "보호한 RK4 실행조각의 계산 위치 또는 누적 작업량이 다릅니다");
    let packet = archive.resume.ok_or_else(reject)?;
    if packet.backend_id != BACKEND_ID || packet.phase!=slice_archive::ModelArchivePhase::Solver {return Err(reject());}
    if <[u8;32]>::from(Sha256::digest(&packet.checkpoint)) != packet.checkpoint_sha256 {return Err(reject());}
    let data: Rk4SliceCheckpoint = serde_json::from_slice(&packet.checkpoint).map_err(|_| reject())?;
    let supplied = crate::unit_wire::resumable_complete_state::decode_work_supply(&data.work_supply)
        .map_err(|_| reject())?;
    let counters=&supplied.counters;let limits=supplied.limits;
    let preceding = identity.grid_count.checked_mul(4).and_then(|n| n.checked_mul(u64::from(archive.pass))).ok_or_else(reject)?;
    let previous=archive.first_report.map(|report|&report["work_cost_receipt"]["counters"]);
    let previous_evaluations=previous.map_or(Some(0),|v|v["solver_evaluations"].as_u64()).ok_or_else(reject)?;
    let previous_observations=previous.map_or(Some(0),|v|v["public_observation_samples"].as_u64()).ok_or_else(reject)?;
    if previous_evaluations!=preceding || counters.public_observation_samples!=previous_observations
        || limits != archive.binding.limits || !supplied.rd206_resource_capability || !supplied.slice_limits_enforced
        || counters.sealed_input_bytes != archive.binding.source_bytes
        || counters.call_depth_current != 0 || counters.call_depth_peak > limits.call_depth
        || counters.committed_madi != 0 || counters.external_events != 0
        || counters.created_identities != u64::from(archive.pass)
        || counters.public_observation_samples > limits.public_observation_samples
        || counters.result_artifact_bytes != 0 || counters.replay_capsule_bytes != 0
        || preceding.checked_add(data.evaluations) != Some(counters.solver_evaluations) {
        return Err(reject());
    }
    let samples = packet.samples.iter().map(|(step,time,values)| (
        *step, Fixed64::from_raw_i64(*time), values.iter().copied().map(Fixed64::from_raw_i64).collect(),
    )).collect::<Vec<_>>();
    let restored = supplied.into_meter();
    // Rebuild the typed plan without granting any archived state. Only after
    // the detached candidate passes the exact solver and meter checks does
    // its original cumulative meter replace the scratch preparation meter.
    let mut staged = context.clone();
    staged.work_cost = Rc::new(RefCell::new(restored));
    let (outcome,budget) = reopen_rk4_record(identity, observation_steps, &samples, expected_states, &data, &staged, span)?;
    *context.work_cost.borrow_mut() = staged.work_cost.borrow().clone();
    Ok(RawTimeRun { identity: identity.clone(), outcome, samples, budget, projection: data.projection, prepared })
}

struct PreparedTimePlan<'a> {
    plan: TimeModel<'a>,
    budget: WorkSliceBudget,
    snapshot: Option<Result<PreparationSnapshot,String>>,
    restored_grid: Option<TimeGridWire>,
}

pub(super) struct TimeModel<'a> {
    program:&'a ModelProgram,
    definition:&'a ModelDefinition,
    event_intervals: Vec<NonZeroU64>,
    request:&'a RunRequest,
    axis:&'a ModelDeclaration,
    states:Vec<&'a ModelDeclaration>,
    declarations:BTreeMap<&'a str,&'a ModelDeclaration>,
    algebraic:Vec<(&'a str,&'a LoweredRelationNode)>,
    derivatives:Vec<&'a LoweredRelationNode>,
    base:BTreeMap<String,Quantity>,
    initial:Vec<Fixed64>,
    context:&'a ReceiptContext,
}
fn time_error(message:impl Into<String>,span:ModelSpan,c:&ReceiptContext)->ModelExecutionError {
    failure("E_MODEL_TIME_SHAPE_UNSUPPORTED","model_time_binding",message,span,c)
}
fn checked(value:Result<Fixed64,ArithmeticFaultKind>,span:ModelSpan,c:&ReceiptContext)->Result<Fixed64,ModelExecutionError>{
    value.map_err(|fault|match fault {
        ArithmeticFaultKind::DivByZero=>arithmetic_failure("E_MODEL_DIVISION_BY_ZERO_CANDIDATE","0으로 나눌 수 없습니다",span,c),
        _=>arithmetic_failure("E_MODEL_ARITHMETIC_OVERFLOW_CANDIDATE","Fixed64 연산 범위를 벗어났습니다",span,c),
    })
}
fn dimension(left:UnitDim,right:UnitDim,subtract:bool,span:ModelSpan,c:&ReceiptContext)->Result<UnitDim,ModelExecutionError>{
    let mut values=[0;UnitDim::AXIS_COUNT];
    for (index,(a,b)) in left.exponents().into_iter().zip(right.exponents()).enumerate(){
        charge_model_elements(c,span,1)?;
        values[index]=if subtract{a.checked_sub(b)}else{a.checked_add(b)}
            .ok_or_else(||time_error("단위 지수 범위를 벗어났습니다",span,c))?;
    }
    Ok(UnitDim::from_exponents(values))
}
fn admit(value:BigRational,span:ModelSpan,c:&ReceiptContext)->Result<Fixed64,ModelExecutionError>{
    charge_model_ratio_operation(&[&value],&[],span,c)?;
    let raw=ddonirang_numeric::round_scaled_ratio_to_i64(&value, Fixed64::ONE_RAW as u64)
        .ok_or_else(||arithmetic_failure("E_MODEL_SOLVER_CONVERSION_UNREPRESENTABLE","정확한 입력을 Solver Fixed64로 변환할 수 없습니다",span,c))?;
    let raw_magnitude=BigInt::from(raw);
    let charged=c.work_cost.borrow_mut().charge_bigint_rational_primitive(&[],&[&raw_magnitude]);
    charged.map_err(|error|work_cost_failure(error,span,c))?;
    Ok(Fixed64::from_raw_i64(raw))
}
fn evaluate(node:&ModelExprNode,env:&BTreeMap<String,Quantity>,span:ModelSpan,c:&ReceiptContext)->Result<Quantity,ModelExecutionError>{
    let _registry_key=model_expr_registry_key(node);
    charge_model_dispatch(c,span)?;
    match node {
        ModelExprNode::Number{surface,unit,dimension}=>{
            let value=parse_decimal_rational(surface,span,c,|e|time_error(e,span,c))?;
            let scale=metered_unit_scale(unit.as_deref(),span,c,|e|time_error(e,span,c))?;
            let scaled=&value*&scale;
            charge_model_ratio_operation(&[&value,&scale],&[&scaled],span,c)?;
            Ok(Quantity{value:admit(scaled,span,c)?,dimension:*dimension})
        }
        ModelExprNode::Path(path)=>{
            charge_model_text(c,span,path)?;
            env.get(path).cloned().ok_or_else(||time_error(format!("현재 모형에서 준비되지 않은 값: {path}"),span,c))
        },
        ModelExprNode::Group(inner)=>evaluate(inner,env,span,c),
        ModelExprNode::Unary{operator,operand}=>{
            let mut q=evaluate(operand,env,span,c)?;
            match operator.as_str(){"+"=>{},"-"=>q.value=checked(Fixed64::ZERO.checked_sub(q.value),span,c)?,_=>return Err(time_error("지원하지 않는 단항 연산",span,c))};Ok(q)
        }
        ModelExprNode::Binary{operator,left,right}=>{
            let a=evaluate(left,env,span,c)?;let b=evaluate(right,env,span,c)?;
            let (value,dim)=match operator.as_str(){
                "+"|"-"=>{
                    if a.dimension!=b.dimension{return Err(arithmetic_failure("E_MODEL_UNIT_MISMATCH_CANDIDATE","덧셈·뺄셈 단위가 다릅니다",span,c));}
                    (checked(if operator=="+"{a.value.checked_add(b.value)}else{a.value.checked_sub(b.value)},span,c)?,a.dimension)
                }
                "*"=>(checked(a.value.checked_mul(b.value),span,c)?,dimension(a.dimension,b.dimension,false,span,c)?),
                "/"=>(checked(a.value.try_div(b.value),span,c)?,dimension(a.dimension,b.dimension,true,span,c)?),
                "^"=>{
                    if b.dimension!=UnitDim::NONE || b.value.raw_i64()%Fixed64::ONE_RAW!=0{return Err(time_error("지수는 단위 없는 정수여야 합니다",span,c));}
                    let exponent=b.value.raw_i64()/Fixed64::ONE_RAW;
                    if exponent.unsigned_abs()>16{return Err(time_error("이 시간 모형의 정수 지수 한도를 벗어났습니다",span,c));}
                    let mut value=Fixed64::ONE;let mut dim=UnitDim::NONE;
                    for _ in 0..exponent.unsigned_abs(){charge_model_elements(c,span,1)?;value=checked(value.checked_mul(a.value),span,c)?;dim=dimension(dim,a.dimension,false,span,c)?;}
                    if exponent<0{value=checked(Fixed64::ONE.try_div(value),span,c)?;dim=dimension(UnitDim::NONE,dim,true,span,c)?;}
                    (value,dim)
                }
                _=>return Err(time_error("이 시간 모형에서 지원하지 않는 연산",span,c)),
            };Ok(Quantity{value,dimension:dim})
        }
        _=>Err(time_error("시간 미분식은 해소된 값과 산술 관계여야 합니다",span,c)),
    }
}
fn expression(expr:&ModelExpr,env:&BTreeMap<String,Quantity>,c:&ReceiptContext)->Result<Quantity,ModelExecutionError>{
    evaluate(expr.node.as_ref().ok_or_else(||time_error("실제 typed 식이 없습니다",expr.span,c))?,env,expr.span,c)
}
fn fixed_raw_ratio(raw:i64,span:ModelSpan,c:&ReceiptContext)->Result<BigRational,ModelExecutionError>{
    let numerator=BigInt::from(raw);let denominator=BigInt::from(Fixed64::ONE_RAW);
    let charged=c.work_cost.borrow_mut().charge_bigint_rational_primitive(&[&numerator,&denominator],&[]);
    charged.map_err(|error|work_cost_failure(error,span,c))?;
    let ratio=BigRational::new(numerator,denominator);
    charge_model_ratio_operation(&[],&[&ratio],span,c)?;
    Ok(ratio)
}
fn validate_domain(q:&Quantity,decl:&ModelDeclaration,c:&ReceiptContext)->Result<(),ModelExecutionError>{
    let authored_scale=metered_unit_scale(decl.model_type.unit.as_deref(),decl.identity.span,c,|e|time_error(e,decl.identity.span,c))?;
    if !matches!(decl.model_type.name.as_str(), "바른수" | "큰바른수") {return Ok(());}
    let quantity=ExactQuantity{base_value:fixed_raw_ratio(q.value.raw_i64(),decl.identity.span,c)?,dimension:q.dimension,numeric_kind:NumericKind::FixedQ32,
        authored_scale,authored_unit:decl.model_type.unit.clone()};
    validate_exact_type_value(decl,&quantity,decl.identity.span,c)
}
fn exact_value(expr:&ModelExpr,decl:&ModelDeclaration,env:&BTreeMap<String,ExactQuantity>,c:&ReceiptContext)->Result<ExactQuantity,ModelExecutionError>{
    let node=expr.node.as_ref().ok_or_else(||time_error("입력의 typed 식이 없습니다",expr.span,c))?;
    let mut q=eval_node(node,env,Some(NumericKind::Exact),expr.span,c)?;
    if q.dimension!=decl.model_type.dimension.unwrap_or(UnitDim::NONE){return Err(arithmetic_failure("E_MODEL_UNIT_MISMATCH_CANDIDATE","입력·초기조건의 단위가 선언과 다릅니다",expr.span,c));}
    numeric_kind(decl).map_err(|e|time_error(e,expr.span,c))?;
    validate_exact_type_value(decl,&q,expr.span,c)?;
    q.authored_scale=metered_unit_scale(decl.model_type.unit.as_deref(),expr.span,c,|e|time_error(e,expr.span,c))?;
    q.authored_unit=decl.model_type.unit.clone();Ok(q)
}
impl<'a> TimeModel<'a> {
    #[cfg(test)]
    pub(super) fn prepare(program:&'a ModelProgram,request:&'a RunRequest,c:&'a ReceiptContext)->Result<Self,ModelExecutionError>{
        let budget=WorkSliceBudget::begin(&c.work_cost.borrow());
        finish_model_future(Self::prepare_async(program,request,c,budget,None)).map(|prepared|prepared.plan)
    }

    async fn prepare_async(program:&'a ModelProgram,request:&'a RunRequest,c:&'a ReceiptContext,budget:WorkSliceBudget,
        archive:Option<&ModelPassArchive<'_>>)->Result<PreparedTimePlan<'a>,ModelExecutionError>{
        let mut found=false;
        for item in &program.ir.requests {charge_model_elements(c,request.span,1)?;if item.identity==request.identity {found=true;break;}}
        if !found{return Err(time_error("다른 모형 원문의 실행 요청입니다",request.span,c));}
        if let Some(d)=program.ir.diagnostics.first(){
            // The common source analysis already identified this unit failure.
            // Keep its code, phase and source range; only unsupported shapes use time_error.
            if d.candidate_code == "E_MODEL_UNIT_MISMATCH_CANDIDATE" {
                return Err(failure(d.candidate_code,d.phase,d.message.clone(),d.provenance,c));
            }
            return Err(time_error(d.message.clone(),d.provenance,c));
        }
        let mut selected=None;
        for item in &program.ir.definitions {charge_model_elements(c,request.span,1)?;if Some(item.name.as_str())==request.instance_binding.as_deref(){selected=Some(item);break;}}
        let definition=selected.ok_or_else(||time_error("요청이 실제 모형 정의에 결속되지 않았습니다",request.span,c))?;
        if !definition.connections.is_empty() {
            return Err(time_error("사건·충돌·연결 모형은 이 시간 실행 범위 밖입니다", definition.span, c));
        }
        let event_intervals = definition.events.iter().map(|event| {
            charge_model_elements(c,event.identity.span,1)?;
            let interval = match event.kind {
                ModelEventKind::EveryMadi(interval) => NonZeroU64::new(interval),
                _ => None,
            };
            interval.ok_or_else(|| time_error(
                "고정 RK4는 양의 마디 간격 사건만 실행합니다",
                event.identity.span,
                c,
            ))
        }).collect::<Result<Vec<_>, _>>()?;
        charge_model_elements(c,definition.span,definition.declarations.len())?;
        let axes=definition.declarations.iter().filter(|d|d.role==PrimaryRole::Axis).collect::<Vec<_>>();
        if axes.len()!=1 || axes[0].model_type.dimension!=Some(UnitDim::TIME){return Err(time_error("명시한 시간 차원의 축 하나가 필요합니다",definition.span,c));}
        let axis=axes[0];
        charge_model_elements(c,definition.span,definition.declarations.len())?;
        let states=definition.declarations.iter().filter(|d|d.role==PrimaryRole::Continuous).collect::<Vec<_>>();
        if states.is_empty(){return Err(time_error("직접 1차 미분의 이어감 상태가 필요합니다",definition.span,c));}
        for decl in &definition.declarations {
            charge_model_elements(c,decl.identity.span,1)?;
            if decl.role==PrimaryRole::Discrete {return Err(time_error("직접 1차 미분의 이어감 상태가 필요합니다",definition.span,c));}
        }
        charge_model_elements(c,definition.span,definition.declarations.len())?;
        let declarations=definition.declarations.iter().map(|d|(d.name.as_str(),d)).collect::<BTreeMap<_,_>>();
        let prepared=preparation::prepare_values(program,definition,request,&declarations,c,budget,archive).await?;
        let base=prepared.base;
        let mut remaining=BTreeMap::new();let mut rules=BTreeMap::new();
        for relation in &definition.relations{
            charge_model_elements(c,relation.identity.span,1)?;
            let lowered=relation.lowered.as_ref().ok_or_else(||time_error("직접 해소되지 않은 미분·대수 관계입니다",relation.identity.span,c))?;
            match &lowered.target{
                LoweredRelationTarget::Derivative(id)=>{
                    if id.order!=1 || id.axis.as_deref()!=Some(axis.name.as_str()) || !declarations.get(id.base.as_str()).is_some_and(|d|d.role==PrimaryRole::Continuous){return Err(time_error("현재 축·이어감 소유자의 직접 1차 미분이어야 합니다",relation.identity.span,c));}
                    if rules.insert(id.base.as_str(),lowered).is_some(){return Err(time_error("같은 상태에 미분 관계가 중복됐습니다",relation.identity.span,c));}
                }
                LoweredRelationTarget::Algebraic(name)=>{
                    let decl=declarations.get(name.as_str()).ok_or_else(||time_error("대수 target의 선언 소유자가 없습니다",relation.identity.span,c))?;
                    if decl.role!=PrimaryRole::Algebraic || !decl.unknown || remaining.insert(name.as_str(),lowered).is_some(){return Err(time_error("대수 관계 소유·중복을 확인하세요",relation.identity.span,c));}
                }
            }
        }
        let mut ready=ReadyRelationGraph::new(remaining,|name|base.contains_key(name),c)?;
        let mut algebraic=Vec::new();
        while !ready.is_empty(){
            let (name,rule)=ready.pop(c)?.ok_or_else(||time_error("대수 관계가 순환하거나 현재 모형 밖의 값을 참조합니다",definition.span,c))?;
            ready.satisfy(name,rule.provenance,c)?;
            algebraic.push((name,rule));
        }
        let derivatives=states.iter().map(|d|{
            charge_model_elements(c,d.identity.span,1)?;
            rules.remove(d.name.as_str()).ok_or_else(||time_error(format!("미분 관계가 없는 상태: {}",d.name),d.identity.span,c))
        }).collect::<Result<Vec<_>,_>>()?;
        charge_model_elements(c,definition.span,states.len())?;
        let initial=states.iter().map(|d|base[&d.name].value).collect();
        Ok(PreparedTimePlan {
            plan:Self{program,definition,event_intervals,request,axis,states,declarations,algebraic,derivatives,base,initial,context:c},
            budget:prepared.budget,snapshot:prepared.snapshot,restored_grid:prepared.restored_grid,
        })
    }
    pub(super) fn initial_time(&self)->Fixed64{self.base[&self.axis.name].value}
    fn environment(&self,time:Fixed64,state:&[Fixed64])->Result<BTreeMap<String,Quantity>,ModelExecutionError>{
        if state.len()!=self.states.len(){return Err(time_error("상태 벡터 길이가 모형 소유자 목록과 다릅니다",self.request.span,self.context));}
        charge_model_elements(self.context,self.request.span,self.base.len())?;
        let mut env=self.base.clone();env.get_mut(&self.axis.name).expect("prepared axis").value=time;
        validate_domain(&env[&self.axis.name],self.axis,self.context)?;
        for (decl,value) in self.states.iter().zip(state){charge_model_elements(self.context,decl.identity.span,1)?;let slot=env.get_mut(&decl.name).expect("prepared state");slot.value=*value;validate_domain(slot,decl,self.context)?;}
        for (name,rule) in &self.algebraic{
            charge_model_elements(self.context,rule.provenance,1)?;
            let q=expression(&rule.expression,&env,self.context)?;
            let decl=self.declarations.get(name).expect("prepared algebraic owner");
            if q.dimension!=decl.model_type.dimension.unwrap_or(UnitDim::NONE){return Err(arithmetic_failure("E_MODEL_UNIT_MISMATCH_CANDIDATE","대수 관계의 계산 단위가 선언과 다릅니다",rule.provenance,self.context));}
            validate_domain(&q,decl,self.context)?;
            env.insert((*name).into(),q);
        }Ok(env)
    }
    /// Evaluate a group selected by the caller at a specific time.
    fn apply_scheduled_resets(
        &self,
        time: Fixed64,
        state: &[Fixed64],
        due: &[bool],
    ) -> Result<Vec<Fixed64>, event_batch::EventBatchFailure<ModelExecutionError>> {
        event_batch::apply_due_event_resets(
            &self.definition.events,
            due,
            &self.states,
            state,
            |event, before_event| {
                let env = self.environment(time, before_event)?;
                event.resets.iter().map(|reset| {
                    charge_model_elements(self.context,reset.provenance,1)?;
                    let target = self.declarations.get(reset.target.as_str())
                        .expect("event batch preflights unique reset owners");
                    let quantity = expression(&reset.value, &env, self.context)?;
                    if quantity.dimension != target.model_type.dimension.unwrap_or(UnitDim::NONE) {
                        return Err(arithmetic_failure(
                            "E_MODEL_UNIT_MISMATCH_CANDIDATE",
                            "사건 갱신값의 단위가 지정 상태와 다릅니다",
                            reset.value.span,
                            self.context,
                        ));
                    }
                    validate_domain(&quantity, target, self.context)?;
                    Ok(quantity.value)
                }).collect()
            },
            |visits|charge_model_elements(self.context,self.request.span,visits),
        )
    }

    fn apply_event_group(
        &self,
        step: u64,
        time: Fixed64,
        state: &mut [Fixed64],
        due: &[bool],
    ) -> Result<(), ModelExecutionError> {
        use event_batch::EventBatchFailure::*;

        let events = &self.definition.events;
        let (mut error, event, before, first_write) =
            match self.apply_scheduled_resets(time, state, due) {
                Ok(updated) => {
                    charge_model_elements(self.context,self.request.span,updated.len())?;
                    state.copy_from_slice(&updated);
                    return Ok(());
                }
                Err(Charge(error)) => return Err(error),
                Err(ConflictingReset { first, second }) => {
                    let reset = &events[second.0].resets[second.1];
                    let error = failure(
                        "E_MODEL_EVENT_RESET_CONFLICT_CANDIDATE",
                        "model_event_candidate",
                        format!("같은 마디에 상태 '{}'{particle} 두 번 놓을 수 없습니다", reset.target,
                            particle = ddonirang_lang::name_particle(&reset.target, "를")),
                        reset.provenance,
                        self.context,
                    );
                    (error, second.0, state.to_vec(), Some(events[first.0].resets[first.1].provenance))
                }
                Err(UnknownResetOwner { event, reset }) => {
                    let reset = &events[event].resets[reset];
                    let error = time_error("사건이 현재 모형의 이어감 상태를 지정해야 합니다", reset.provenance, self.context);
                    (error, event, state.to_vec(), None)
                }
                Err(Evaluation { event, before_event, cause }) => (cause, event, before_event, None),
                Err(_) => return Err(time_error("사건 묶음과 현재 모형이 일치하지 않습니다", self.request.span, self.context)),
            };

        let prior_state: Vec<_> = self.states.iter().zip(before).map(|(owner, value)| {
            json!({
                "declaration_owner": owner.identity.stable_id,
                "name": owner.name,
                "unit": owner.model_type.unit,
                "q32_base_raw_decimal": value.raw_i64().to_string(),
            })
        }).collect();
        error.cause = Some(json!({
            "event_identity": events[event].identity.stable_id,
            "source_hash": self.program.source_hash,
            "request_identity": self.request.identity,
            "completed_solver_step": step.to_string(),
            "madi": step.to_string(),
            "time_raw": time.raw_i64().to_string(),
            "canonical_time_unit": "s",
            "before_event_states": prior_state,
            "first_write_span": first_write.map(|span| [span.start, span.end]),
            "inner": error.cause,
        }));
        Err(error)
    }

    fn derivatives(&self,time:Fixed64,state:&[Fixed64])->Result<Vec<Fixed64>,ModelExecutionError>{
        let charged=self.context.work_cost.borrow_mut().charge_solver_evaluations(1);
        charged.map_err(|e|work_cost_failure(e,self.request.span,self.context))?;
        let env=self.environment(time,state)?;
        self.states.iter().zip(&self.derivatives).map(|(decl,rule)|{
            charge_model_elements(self.context,rule.provenance,1)?;
            let q=expression(&rule.expression,&env,self.context)?;
            let required=dimension(decl.model_type.dimension.unwrap_or(UnitDim::NONE),self.axis.model_type.dimension.unwrap(),true,rule.provenance,self.context)?;
            if q.dimension!=required{return Err(arithmetic_failure("E_MODEL_UNIT_MISMATCH_CANDIDATE","미분 결과의 단위가 상태/시간과 다릅니다",rule.provenance,self.context));}Ok(q.value)
        }).collect()
    }
    fn output_environment(&self,time:Fixed64,state:&[Fixed64])->Result<BTreeMap<String,ExactQuantity>,ModelExecutionError>{
        let env=self.environment(time,state)?;let mut out=BTreeMap::new();
        for decl in &self.definition.declarations{
            charge_model_elements(self.context,decl.identity.span,1)?;
            if let Some(q)=env.get(&decl.name){out.insert(decl.name.clone(),ExactQuantity{
                base_value:fixed_raw_ratio(q.value.raw_i64(),decl.identity.span,self.context)?,dimension:q.dimension,numeric_kind:NumericKind::FixedQ32,
                authored_scale:metered_unit_scale(decl.model_type.unit.as_deref(),decl.identity.span,self.context,|e|time_error(e,decl.identity.span,self.context))?,authored_unit:decl.model_type.unit.clone(),
            });}
        }Ok(out)
    }
    #[cfg(test)]
    pub(super) fn run_typed_rk4(
        &self,
        grid: solver_rk4::ForwardGrid,
        evaluation_ceiling: Option<u64>,
        observation_steps: &[u64],
    ) -> Result<TimeRun, ModelExecutionError> {
        finish_model_future(async {
            let budget=WorkSliceBudget::begin(&self.context.work_cost.borrow());
            let mut raw = self.run_typed_rk4_async(grid, evaluation_ceiling, observation_steps, budget, None, None).await?;
            let mut projected = projection::ProjectionState::restore(self, &mut raw)?;
            projected.materialize_environments(self, &raw, None).await?;
            let terminal = projected.terminal.take().expect("materialized terminal");
            let samples = raw.samples.into_iter().zip(projected.environments).map(|((step,time,_),environment)|TimeSample{step,time,environment}).collect();
            Ok(TimeRun { outcome:raw.outcome, samples, terminal,
                definition_identity:raw.identity.definition, request_identity:raw.identity.request,
                source_hash:raw.identity.source_hash, axis_owner:self.axis.identity.stable_id.clone(),
                state_owners:self.states.iter().map(|d|d.identity.stable_id.clone()).collect(),
                slice_renewals:raw.budget.renewals() })
        })
    }

    async fn run_typed_rk4_async(
        &self,
        grid: solver_rk4::ForwardGrid,
        evaluation_ceiling: Option<u64>,
        observation_steps: &[u64],
        budget: WorkSliceBudget,
        prepared: Option<Result<PreparationSnapshot,String>>,
        archive: Option<&ModelPassArchive<'_>>,
    ) -> Result<RawTimeRun, ModelExecutionError> {
        charge_model_elements(self.context,self.request.span,self.event_intervals.len())?;
        let mut due = vec![false; self.event_intervals.len()];
        let mut prior=None;
        for step in observation_steps {
            charge_model_elements(self.context,self.request.span,1)?;
            if prior.is_some_and(|p|p>=*step) || *step>grid.count(){return Err(time_error("관찰 계산 단계는 중복 없이 증가하며 실제 계산 범위 안이어야 합니다",self.request.span,self.context));}
            prior=Some(*step);
        }
        let identity=Rk4SliceIdentity{
            source_hash:self.program.source_hash.clone(),definition:self.definition.identity.clone(),
            request:self.request.identity.clone(),grid_count:grid.count(),start_raw:self.initial_time().raw_i64(),interval_raw:grid.interval().raw_i64(),
            evaluation_ceiling,observation_sha256:hex::encode(Sha256::digest(serde_json::to_vec(observation_steps)
                .map_err(|error|checkpoint_error(self.context,self.request.span,error.to_string()))?)),
        };
        let map_error=|error:solver_rk4::Failure<ModelExecutionError>|match error{
                solver_rk4::Failure::Callback{step,stage,mut cause}=>{cause.cause=Some(json!({"solver_step":step,"solver_stage":format!("{stage:?}"),"inner":cause.cause}));cause},
                solver_rk4::Failure::Arithmetic{fault,..}=>checked(Err(fault),self.request.span,self.context).unwrap_err(),
                solver_rk4::Failure::ResourceCeilingRequired=>time_error("solver.resource_ceiling_required: 평가 한도가 필요합니다",self.request.span,self.context),
                solver_rk4::Failure::EvaluationCeiling{required,provided}=>time_error(format!("solver.evaluation_ceiling_exhausted: 필요{required}, 공급{provided}"),self.request.span,self.context),
                _=>time_error("Solver의 상태 길이·간격·단계 입력을 확인하세요",self.request.span,self.context),
            };
        let mut run = if let Some(archive) = archive.filter(|a|a.resume.is_some_and(|p|p.phase==slice_archive::ModelArchivePhase::Solver)) {
            reopen_authenticated_rk4_slice(archive,&identity,observation_steps,self.initial.len(),self.context,self.request.span,prepared)?
        } else {
            charge_model_elements(self.context,self.request.span,self.initial.len())?;
            let cursor=grid.start_cursor::<ModelExecutionError>(&self.initial,evaluation_ceiling).map_err(map_error)?;
            budget.validate_live_execution(&self.context.work_cost.borrow())
                .map_err(|error|work_cost_failure(error,self.request.span,self.context))?;
            RawTimeRun { identity, outcome:cursor, samples:Vec::new(), budget, projection:None, prepared }
        };
        if run.projection.is_some(){return Ok(run);}
        let next=std::cell::Cell::new(run.samples.len());
        if run.outcome.steps==0 && run.outcome.state!=self.initial {return Err(checkpoint_error(self.context,self.request.span,"RK4 처음 상태 봉인이 다릅니다"));}
        if run.outcome.steps==0 && run.samples.is_empty() && observation_steps.first()==Some(&0) {
            charge_model_elements(self.context,self.request.span,run.outcome.state.len())?;
            run.samples.push((0,run.outcome.time,run.outcome.state.clone()));
            next.set(next.get()+1);
        }
        self.pause_solver_if_reached(&mut run,observation_steps,archive).await?;
        while run.outcome.steps<grid.count() {
            run.outcome=grid.advance_cursor_with_component_visits(run.outcome,evaluation_ceiling,
                |t,y|self.derivatives(t,y),
                |step, time, state| {
                    // Completed steps are absolute, including after a pause.
                    let mut any_due=false;
                    for (due, interval) in due.iter_mut().zip(&self.event_intervals) {
                        charge_model_elements(self.context,self.request.span,1)?;
                        *due = step % interval.get() == 0;
                        any_due|=*due;
                    }
                    if any_due {self.apply_event_group(step, time, state, &due)?;}
                    if observation_steps.get(next.get())==Some(&step){charge_model_elements(self.context,self.request.span,state.len())?;}
                    Ok(())
                },
                |i,t,y|{if observation_steps.get(next.get())==Some(&i){run.samples.push((i,t,y.to_vec()));next.set(next.get()+1);}},
                |_,_,_|run.budget.reached(&self.context.work_cost.borrow()),
                ||charge_model_elements(self.context,self.request.span,1),
            ).map_err(map_error)?;
            // Even the final step may end a slice before terminal projection.
            self.pause_solver_if_reached(&mut run,observation_steps,archive).await?;
        }
        Ok(run)
    }

    async fn pause_solver_if_reached(&self,run:&mut RawTimeRun,observation_steps:&[u64],archive:Option<&ModelPassArchive<'_>>)->Result<(),ModelExecutionError>{
        if !run.budget.reached(&self.context.work_cost.borrow()){return Ok(());}
        let (bytes,seal)=seal_rk4_slice(&run.identity,&run.outcome,&run.samples,&run.budget,self.context,self.request.span)?;
        if let Some(archive)=archive {archive.capture(&bytes,&seal,&run.samples,run.prepared.as_ref());}
        yield_model_slice().await;
        if let Some(archive)=archive {archive.clear();}
        (run.outcome,run.budget)=reopen_rk4_slice(&run.identity,observation_steps,&run.samples,self.initial.len(),
            &bytes,&seal,self.context,self.request.span)?;
        Ok(())
    }
}
#[cfg(test)]mod tests{
 use super::*;
 const SOURCE:&str=include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니");
 #[test]
 fn periodic_events_reject_duplicate_owner_at_first_shared_madi() {
    let source = SOURCE.replace("}.", "    1마디마다 { 위치 <- 2@m. }.\n    2마디마다 { 위치 <- 3@m. }.\n}.")
        .replace("끝=4@s", "끝=0.25@s");
    let program = ddonirang_lang::parse_model_program(&source).unwrap();
    let request = &program.ir.requests[0];
    let recipe = &program.ir.recipes[0];
    let error = execute(&program, request, recipe, context()).unwrap_err();
    assert_eq!(error.candidate_code, "E_MODEL_EVENT_RESET_CONFLICT_CANDIDATE");
    assert_eq!(error.pre_state_hash, error.post_state_hash);
    let cause = &error.cause.unwrap()["inner"];
    assert_eq!(cause["madi"], "2");
    assert_eq!(cause["completed_solver_step"], "2");
    assert_eq!(cause["time_raw"], "134217728");
    assert_eq!(cause["before_event_states"][0]["name"], "위치");
    assert_eq!(&source[error.provenance.start..error.provenance.end], "위치 <- 3@m");
 }

 fn context()->ReceiptContext{ReceiptContext{source_path:"용수철_시간_선언_v25.또니".into(),..Default::default()}}
 #[test]
 fn historical_method_pin_is_rejected() {
  let historical = include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언.또니");
  let failure = ddonirang_lang::parse_model_program(historical).unwrap_err();
  assert_eq!(failure.candidate_code, "E_MODEL_RUN_PIN_UNKNOWN_CANDIDATE");
  assert!(failure.message.contains("방법"));
 }
 fn spring_grid(plan: &TimeModel<'_>) -> solver_rk4::ForwardGrid {
    solver_rk4::ForwardGrid::new(plan.initial_time(), Fixed64::ONE, Fixed64::parse_decimal("0.015625").unwrap()).unwrap()
 }
 #[test]fn actual_parsed_spring_drives_typed_rk4_with_owned_units_samples_and_counts(){
  let program=ddonirang_lang::parse_model_program_with_source_file(SOURCE,"용수철_시간_선언_v25.또니").unwrap();let c=context();let plan=TimeModel::prepare(&program,&program.ir.requests[0],&c).unwrap();
  let observations=(0..=8).map(|i|i*8).collect::<Vec<_>>();let run=plan.run_typed_rk4(spring_grid(&plan),Some(256),&observations).unwrap();
  assert_eq!(run.outcome.time,Fixed64::ONE);assert_eq!(run.samples.len(),9);assert_eq!(run.samples[1].time,Fixed64::parse_decimal("0.125").unwrap());assert_eq!(run.samples[1].step,8);
  assert!((run.terminal["위치"].base_value.to_f64().unwrap()-2f64.cos()).abs()<0.000001);assert!((run.terminal["속도"].base_value.to_f64().unwrap()+2.0*2f64.sin()).abs()<0.000001);
  assert_eq!(run.samples[0].environment["힘"].base_value,BigRational::from_integer((-4).into()));
  assert_eq!(run.definition_identity,program.ir.definitions[0].identity);assert_eq!(run.request_identity,program.ir.requests[0].identity);assert_eq!(run.source_hash,program.source_hash);assert_eq!(run.state_owners.len(),2);assert_eq!(run.axis_owner,program.ir.definitions[0].declarations[0].identity.stable_id);
  assert_eq!(c.work_cost.borrow().receipt().counters.solver_evaluations,256);
 }
 #[test]
 fn rk4_model_local_slices_preserve_temporal_samples_events_cost_and_failure() {
    let source=SOURCE.replace("}.","    5마디마다 { 위치 <- 2@m. }.\n}.").replace("끝=4@s","끝=1@s");
    let program=ddonirang_lang::parse_model_program(&source).unwrap();
    let request=&program.ir.requests[0];
    let normal=context();
    let mut sliced=context();
    sliced.work_cost=Rc::new(RefCell::new(WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1{
        slice_solver_evaluations:8,..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
    })));
    let a=TimeModel::prepare(&program,request,&normal).unwrap();
    let b=TimeModel::prepare(&program,request,&sliced).unwrap();
    let steps=(0..=8).map(|i|i*8).collect::<Vec<_>>();
    let whole=a.run_typed_rk4(spring_grid(&a),Some(256),&steps).unwrap();
    let split=b.run_typed_rk4(spring_grid(&b),Some(256),&steps).unwrap();
    assert_eq!(split.slice_renewals,32);
    assert_eq!(whole.outcome,split.outcome);
    let values=|run:&TimeRun|run.samples.iter().map(|sample|(sample.step,sample.time,
        sample.environment.iter().map(|(k,v)|(k.clone(),v.base_value.clone(),v.dimension)).collect::<Vec<_>>())).collect::<Vec<_>>();
    assert_eq!(values(&whole),values(&split));
    assert_eq!(normal.work_cost.borrow().receipt().counters,sliced.work_cost.borrow().receipt().counters);
    let conflict=source.replace("    5마디마다 { 위치 <- 2@m. }.","    1마디마다 { 위치 <- 2@m. }.\n    5마디마다 { 위치 <- 3@m. }.");
    let program=ddonirang_lang::parse_model_program(&conflict).unwrap();
    let normal=context();let mut sliced=context();
    sliced.work_cost=Rc::new(RefCell::new(WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1{
        slice_solver_evaluations:8,..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
    })));
    let a=TimeModel::prepare(&program,&program.ir.requests[0],&normal).unwrap();
    let b=TimeModel::prepare(&program,&program.ir.requests[0],&sliced).unwrap();
    let e=a.run_typed_rk4(spring_grid(&a),Some(256),&steps).unwrap_err();
    let f=b.run_typed_rk4(spring_grid(&b),Some(256),&steps).unwrap_err();
    assert_eq!(e.candidate_code,f.candidate_code);
    assert_eq!(e.cause,f.cause);
    assert_eq!(e.provenance,f.provenance);
    assert_eq!(normal.work_cost.borrow().receipt().counters,sliced.work_cost.borrow().receipt().counters);
 }

 #[test]
 fn rk4_local_seal_rejects_changed_cursor_prefix_and_cost_supply() {
    let program=ddonirang_lang::parse_model_program(SOURCE).unwrap();
    let mut c=context();
    c.work_cost=Rc::new(RefCell::new(WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1{
        slice_solver_evaluations:4,..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
    })));
    let plan=TimeModel::prepare(&program,&program.ir.requests[0],&c).unwrap();
    let grid=spring_grid(&plan);
    let steps=[0,1,64];
    let identity=Rk4SliceIdentity{source_hash:program.source_hash.clone(),definition:plan.definition.identity.clone(),
        request:plan.request.identity.clone(),grid_count:grid.count(),start_raw:plan.initial_time().raw_i64(),interval_raw:grid.interval().raw_i64(),
        evaluation_ceiling:Some(256),observation_sha256:hex::encode(Sha256::digest(serde_json::to_vec(&steps).unwrap()))};
    let budget=WorkSliceBudget::begin(&c.work_cost.borrow());
    let initial=grid.start_cursor::<ModelExecutionError>(&plan.initial,Some(256)).unwrap();
    let mut prefix=vec![(0,initial.time,initial.state.clone())];
    let cursor=grid.advance_cursor(initial,Some(256),|t,y|plan.derivatives(t,y),
        |_,_,_|Ok(()),|n,t,y|prefix.push((n,t,y.to_vec())),|_,_,_|budget.reached(&c.work_cost.borrow())).unwrap();
    assert_eq!(cursor.steps,1);
    let (bytes,seal)=seal_rk4_slice(&identity,&cursor,&prefix,&budget,&c,plan.request.span).unwrap();
    let (decoded,renewed)=reopen_rk4_slice(&identity,&steps,&prefix,plan.initial.len(),&bytes,&seal,&c,plan.request.span).unwrap();
    assert_eq!(decoded,cursor);assert_eq!(renewed.renewals(),1);
    let mut wrong=bytes.clone();wrong[0]^=1;
    assert!(reopen_rk4_slice(&identity,&steps,&prefix,plan.initial.len(),&wrong,&seal,&c,plan.request.span).is_err());
    let mut wrong_prefix=prefix.clone();wrong_prefix[1].2[0]=Fixed64::ZERO;
    assert_ne!(wrong_prefix,prefix);
    assert!(reopen_rk4_slice(&identity,&steps,&wrong_prefix,plan.initial.len(),&bytes,&seal,&c,plan.request.span).is_err());
    c.work_cost.borrow_mut().charge_dispatch().unwrap();
    assert!(reopen_rk4_slice(&identity,&steps,&prefix,plan.initial.len(),&bytes,&seal,&c,plan.request.span).is_err());
 }
 #[test]fn one_changed_mass_changes_motion_not_the_model_ownership(){
  let source=SOURCE.replace("질량: 1@kg","질량: 4@kg");assert_ne!(source,SOURCE);let program=ddonirang_lang::parse_model_program(&source).unwrap();let c=context();let plan=TimeModel::prepare(&program,&program.ir.requests[0],&c).unwrap();let run=plan.run_typed_rk4(spring_grid(&plan),Some(256),&[0,64]).unwrap();
  assert!((run.terminal["위치"].base_value.to_f64().unwrap()-1f64.cos()).abs()<0.000001);assert!((run.terminal["속도"].base_value.to_f64().unwrap()+1f64.sin()).abs()<0.000001);assert_eq!(run.samples[0].environment["가속도"].base_value,BigRational::from_integer((-1).into()));
 }
 #[test]fn budget_and_wrong_sample_selection_fail_before_solver_callbacks(){
  let program=ddonirang_lang::parse_model_program(SOURCE).unwrap();let c=context();let plan=TimeModel::prepare(&program,&program.ir.requests[0],&c).unwrap();
  let grid = spring_grid(&plan);
  for (ceiling, message) in [(None, "solver.resource_ceiling_required"), (Some(255), "solver.evaluation_ceiling_exhausted")] {
      let error = plan.run_typed_rk4(grid, ceiling, &[0, 64]).err().expect("budget refusal");
      assert!(error.message.starts_with(message));
      assert_eq!(c.work_cost.borrow().receipt().counters.solver_evaluations, 0);
  }
  assert!(plan.run_typed_rk4(grid, Some(256), &[1, 0]).is_err());
  assert_eq!(c.work_cost.borrow().receipt().counters.solver_evaluations, 0);
  let run = plan.run_typed_rk4(grid, Some(256), &[0, 64]).unwrap();
  assert_eq!(run.outcome.evaluations, 256);
 }
 #[test]fn missing_initial_and_wrong_units_are_not_guessed(){
  let missing=SOURCE.replace("처음::고정=1@m, ","");let p=ddonirang_lang::parse_model_program(&missing).unwrap();let c=context();assert!(TimeModel::prepare(&p,&p.ir.requests[0],&c).is_err());
  let wrong=SOURCE.replace("위치' =:= 속도","위치' =:= 시간");let p=ddonirang_lang::parse_model_program(&wrong).unwrap();assert!(TimeModel::prepare(&p,&p.ir.requests[0],&c).is_err());
 }
 #[test]fn solver_admission_rounds_once_and_preserves_conversion_failure(){
  let c=context();let span=ModelSpan{start:0,end:1};assert_eq!(admit(BigRational::new(1.into(),3.into()),span,&c).unwrap().raw_i64(),1431655765);
  assert_eq!(admit(BigRational::new(1.into(),BigInt::from(1u64<<33)),span,&c).unwrap().raw_i64(),0);
  assert_eq!(admit(BigRational::new((-3).into(),BigInt::from(1u64<<33)),span,&c).unwrap().raw_i64(),-2);
  assert_eq!(admit(BigRational::from_integer(BigInt::from(i64::MAX)),span,&c).unwrap_err().candidate_code,"E_MODEL_SOLVER_CONVERSION_UNREPRESENTABLE");
 }
 #[test]
 fn temporal_sample_budget_applies_without_public_view_columns() {
    use crate::work_cost::StandardResourceLimitsV1;

    let (without_view, _) = SOURCE.split_once("\n(시간: 실험결과.시간").unwrap();
    let program = ddonirang_lang::parse_model_program(without_view).unwrap();
    assert!(program.ir.views.is_empty());
    let request = &program.ir.requests[0];
    let recipe = &program.ir.recipes[0];
    let make_context = |limit| {
        let mut context = context();
        context.work_cost = Rc::new(RefCell::new(WorkCostMeter::new(StandardResourceLimitsV1 {
            public_observation_samples: limit,
            ..StandardResourceLimitsV1::CANDIDATE
        })));
        context
    };

    let context = make_context(32);
    let plan = TimeModel::prepare(&program, request, &context).unwrap();
    let rejected = time_grid(&plan, recipe).err().expect("33 retained samples exceed the limit");
    assert!(rejected.message.contains("기존 표준 관찰 한도"));
    assert_eq!(context.work_cost.borrow().receipt().counters.solver_evaluations, 0);

    let context = make_context(33);
    let plan = TimeModel::prepare(&program, request, &context).unwrap();
    let grid = time_grid(&plan, recipe).unwrap();
    assert_eq!(grid.observations.len(), 33);
    assert_eq!(grid.observations.first(), Some(&0));
    assert_eq!(grid.observations.last(), Some(&256));
 }

 #[test]
 fn retained_temporal_rows_without_views_use_one_cumulative_budget() {
    use crate::work_cost::StandardResourceLimitsV1;
    let (source,_)=SOURCE.split_once("\n(시간: 실험결과.시간").unwrap();
    let program=ddonirang_lang::parse_model_program(source).unwrap();
    let meter=|limit|Rc::new(RefCell::new(WorkCostMeter::new(StandardResourceLimitsV1{
        public_observation_samples:limit,..StandardResourceLimitsV1::CANDIDATE
    })));
    let rejected=meter(65);
    let error=super::super::execute_program(&program,rejected.clone(),"spring.ddn").unwrap_err();
    assert_eq!(error.candidate_code,crate::work_cost::E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE);
    assert_eq!(rejected.borrow().receipt().counters.public_observation_samples,33);
    assert_eq!(rejected.borrow().receipt().counters.solver_evaluations,1024);
    let exact=meter(66);let report=super::super::execute_program(&program,exact.clone(),"spring.ddn").unwrap();
    assert_eq!(report["committed_state"]["temporal_samples"].as_array().unwrap().len(),33);
    assert_eq!(exact.borrow().receipt().counters.public_observation_samples,66);
    assert_eq!(exact.borrow().receipt().counters.solver_evaluations,2048);
 }

 #[test]
 fn verified_rk4_replay_checks_remaining_observations_before_evaluation() {
    use crate::work_cost::StandardResourceLimitsV1;

    let program = ddonirang_lang::parse_model_program(SOURCE).unwrap();
    let make_meter = |limit| Rc::new(RefCell::new(WorkCostMeter::new(StandardResourceLimitsV1 {
        public_observation_samples: limit,
        ..StandardResourceLimitsV1::CANDIDATE
    })));

    // Each pass evaluates 256 steps × 4 stages and emits 33 rows × 5 cells.
    let meter = make_meter(329);
    let failure = super::super::execute_program(&program, meter.clone(), "spring.ddn")
        .err().expect("the second pass would exceed the cumulative limit");
    assert_eq!(failure.candidate_code, crate::work_cost::E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE);
    let spent = meter.borrow().receipt().counters;
    assert_eq!(spent.public_observation_samples, 165);
    assert_eq!(spent.solver_evaluations, 1024, "the replay must not evaluate after preflight rejection");

    let meter = make_meter(330);
    let result = super::super::execute_program(&program, meter.clone(), "spring.ddn").unwrap();
    assert_eq!(result["verified_replay"]["capsule"]["result_and_identity_verified"], true);
    assert_eq!(result["public_observations"].as_array().unwrap().len(), 165);
    let spent = meter.borrow().receipt().counters;
    assert_eq!(spent.public_observation_samples, 330);
    assert_eq!(spent.solver_evaluations, 2048);
 }
}

pub(super) const BACKEND_ID:&str=ddonirang_lang::model::FIXED_STEP_RK4_MODEL_BACKEND_ID;
pub(super) const NUMERIC_POLICY:&str="DDN-SOLVER-FIXED64-V1@1";
pub(super) const ACCEPTED_CLASS:&str="pure_deterministic_first_order_ode_with_acyclic_algebraic_relations";
pub(super) fn backend_descriptor_json()->JsonValue{
    let mut descriptor=json!({"schema":MODEL_BACKEND_DESCRIPTOR_SCHEMA,"backend_id":BACKEND_ID,"version":1,
        "algorithm_identity":"stdlib.solver.ddn-solver-fixed64-v1.rk4-fixed-step@1",
        "numeric_profile_identity":"DDN-SOLVER-FIXED64-V1","numeric_profile_version":1,
        "arithmetic_policy_id":NUMERIC_POLICY,"accepted_model_class":ACCEPTED_CLASS,
        "capabilities":["first_order_derivative","acyclic_algebraic_relation","fixed_step_rk4","checked_fixed64_ties_to_even","explicit_initial_conditions","explicit_output","verified_identical_input_replay"],
        "automatic_method_selection":false,"silent_fallback":false,"world_continuation":false});
    descriptor["descriptor_hash"]=json!(hash_json(&descriptor));descriptor
}
struct TimeGrid {solver:solver_rk4::ForwardGrid,stride:u64,observations:Vec<u64>,end_raw:i64}
impl TimeGrid {
    fn wire(&self)->TimeGridWire {TimeGridWire {end_raw:self.end_raw,interval_raw:self.solver.interval().raw_i64(),stride:self.stride}}
}
fn time_grid(plan:&TimeModel<'_>,recipe:&SolveRecipe)->Result<TimeGrid,ModelExecutionError>{
    let c=plan.context;
    if recipe.fields.len()!=3 || recipe.fields.iter().any(|f|!matches!(f.name.as_str(),"방식"|"간격"|"내줌간격")){
        return Err(time_error("#고정RK4 방법에는 방식·간격·내줌간격 세 필드가 필요합니다",recipe.span,c));
    }
    let field=|name:&str|recipe.fields.iter().find(|f|f.name==name).ok_or_else(||time_error(format!("방법의 {name} 필드가 없습니다"),recipe.span,c));
    let step_expr=&field("간격")?.value;let obs_expr=&field("내줌간격")?.value;
    let end_expr=plan.request.end.as_ref().ok_or_else(||time_error("시간 풀기에는 끝= 시각이 필요합니다",plan.request.span,c))?;
    let constants=BTreeMap::new();let step=expression(step_expr,&constants,c)?;let interval=expression(obs_expr,&constants,c)?;let end=expression(end_expr,&constants,c)?;
    if [step.dimension,interval.dimension,end.dimension].iter().any(|d|*d!=UnitDim::TIME){return Err(arithmetic_failure("E_MODEL_UNIT_MISMATCH_CANDIDATE","계산·관찰 간격과 끝은 시간 단위여야 합니다",recipe.span,c));}
    let h = step.value.raw_i64();
    let observed = interval.value.raw_i64();
    let invalid_grid = || time_error("계산·관찰 간격은 양수이며 끝은 시작보다 이르지 않아야 합니다", recipe.span, c);
    if observed <= 0 {
        return Err(invalid_grid());
    }
    let off_grid = |field: &str, expr: &ModelExpr, actual: i64| {
        let mut error = failure(
            "E_MODEL_TIME_GRID_MISMATCH",
            "model_time_grid",
            "끝·관찰 시각이 실제 Fixed64 계산 격자에 없습니다. 끝을 줄이거나 보간하지 않았습니다",
            expr.span,
            c,
        );
        error.offending_field = Some(field.into());
        error.expected = Some("Fixed64 계산 격자 위 시각·간격".into());
        error.actual = Some(actual.to_string());
        error
    };
    let solver = solver_rk4::ForwardGrid::new(plan.initial_time(), end.value, step.value)
        .map_err(|error| match error {
            solver_rk4::ForwardGridFailure::InvalidArgument => invalid_grid(),
            solver_rk4::ForwardGridFailure::EndOffGrid => off_grid("끝", end_expr, end.value.raw_i64()),
        })?;
    if observed % h != 0 {
        return Err(off_grid("내줌간격", obs_expr, observed));
    }
    let stride = (observed / h) as u64;
    finish_time_grid(plan,recipe,solver,stride,end.value.raw_i64(),true)
}

fn restore_time_grid(plan:&TimeModel<'_>,recipe:&SolveRecipe,wire:TimeGridWire)->Result<TimeGrid,ModelExecutionError>{
    let reject=||checkpoint_error(plan.context,recipe.span,"보호한 시간 격자의 간격·끝·관찰 위치가 다릅니다");
    if wire.stride==0 || wire.interval_raw<=0 || i128::from(wire.stride)*i128::from(wire.interval_raw)>i128::from(i64::MAX){return Err(reject());}
    let solver=solver_rk4::ForwardGrid::new(plan.initial_time(),Fixed64::from_raw_i64(wire.end_raw),Fixed64::from_raw_i64(wire.interval_raw)).map_err(|_|reject())?;
    finish_time_grid(plan,recipe,solver,wire.stride,wire.end_raw,false)
}

fn finish_time_grid(plan:&TimeModel<'_>,recipe:&SolveRecipe,solver:solver_rk4::ForwardGrid,stride:u64,end_raw:i64,meter:bool)->Result<TimeGrid,ModelExecutionError>{
    let c=plan.context;
    let count = solver.count();
    let expected=(count/stride).checked_add(1).and_then(|n|n.checked_add(u64::from(count%stride!=0))).ok_or_else(||time_error("표본 개수가 범위를 벗어났습니다",recipe.span,c))?;
    let column_count=plan.program.ir.views.iter().map(|v|v.fields.len() as u64).sum::<u64>();
    // The committed temporal samples are returned even without a view.
    let predicted=expected.checked_mul(column_count.max(1)).ok_or_else(||time_error("표본 크기가 범위를 벗어났습니다",recipe.span,c))?;
    if predicted>c.work_cost.borrow().receipt().limits.public_observation_samples{return Err(time_error("요청한 표본이 기존 표준 관찰 한도를 넘습니다",recipe.span,c));}
    // Both verified passes share the cumulative observation ceiling, including
    // retained temporal rows when no public view columns are declared.
    let cells = usize::try_from(predicted)
        .map_err(|_| time_error("표본 크기가 범위를 벗어났습니다", recipe.span, c))?;
    if meter {
        let mut preflight=c.work_cost.borrow().clone();
        preflight.note_public_observation_samples(cells).map_err(|error|work_cost_failure(error,plan.request.span,c))?;
    }
    let mut observations=Vec::new();observations.try_reserve(usize::try_from(expected).map_err(|_|time_error("표본 개수 범위를 벗어났습니다",recipe.span,c))?).map_err(|_|time_error("표본 영역을 확보할 수 없습니다",recipe.span,c))?;
    let mut index=0;loop{if meter{charge_model_elements(c,recipe.span,1)?;}observations.push(index);if count-index<stride{break;}index+=stride;}
    if observations.last()!=Some(&count){if meter{charge_model_elements(c,recipe.span,1)?;}observations.push(count);}
    Ok(TimeGrid{solver,stride,observations,end_raw})
}
#[cfg(test)]
pub(super) fn execute(program:&ModelProgram,request:&RunRequest,recipe:&SolveRecipe,c:ReceiptContext)->Result<JsonValue,ModelExecutionError>{
    let budget=WorkSliceBudget::begin(&c.work_cost.borrow());
    finish_model_future(execute_async(program,request,recipe,c,budget,None)).map(|(report,_,_)|report)
}

pub(super) async fn execute_async(program:&ModelProgram,request:&RunRequest,recipe:&SolveRecipe,mut c:ReceiptContext,budget:WorkSliceBudget,archive:Option<&ModelPassArchive<'_>>)->Result<(JsonValue,ReceiptContext,WorkSliceBudget),ModelExecutionError>{
    c.backend=ModelBackendKind::FixedRk4;
    c.recipe_identity=Some(recipe.identity.clone());c.recipe_hash=Some(recipe.source_hash.clone());c.public_solve_method=Some("#고정RK4".into());
    let PreparedTimePlan{plan,budget,mut snapshot,restored_grid}=TimeModel::prepare_async(program,request,&c,budget,archive).await?;
    let definition:ModelDefinition=(*plan.definition).clone();
    let grid=if let Some(wire)=restored_grid{restore_time_grid(&plan,recipe,wire)?}else{time_grid(&plan,recipe)?};
    if let Some(Ok(prepared))=&mut snapshot{prepared.time_grid=Some(grid.wire());}
    let evaluations=grid.solver.count().checked_mul(4).ok_or_else(||time_error("Solver 평가 한도가 범위를 벗어났습니다",recipe.span,&c))?;
    // The exact finite request is an admission ceiling, while the runtime
    // work slice is renewed only at completed and observed RK4 boundaries.
    let mut run=plan.run_typed_rk4_async(grid.solver,Some(evaluations),&grid.observations,budget,snapshot,archive).await?;
    let mut projected=projection::ProjectionState::restore(&plan,&mut run)?;
    projected.materialize_environments(&plan,&run,archive).await?;
    projected.project_result(&plan,&run,archive).await?;
    let result_pack=projected.result_pack.take().expect("completed terminal result");
    let samples=std::mem::take(&mut projected.samples);
    let observations=std::mem::take(&mut projected.observations);
    drop(projected);
    let state_owners=plan.states.iter().map(|d|d.identity.stable_id.clone()).collect::<Vec<_>>();
    let time=json!({"algorithm_identity":"stdlib.solver.ddn-solver-fixed64-v1.rk4-fixed-step@1","numeric_profile_identity":"DDN-SOLVER-FIXED64-V1","numeric_profile_version":1,
        "rounding_identity":"DDN-SOLVER-FIXED64-V1/ROUND-TIES-TO-EVEN-V1","initial_time_raw":plan.initial_time().raw_i64().to_string(),"end_time_raw":run.outcome.time.raw_i64().to_string(),
        "calculation_step_raw":grid.solver.interval().raw_i64().to_string(),"observation_stride_steps":grid.stride,"steps":run.outcome.steps.to_string(),"evaluations":run.outcome.evaluations.to_string(),"evaluation_ceiling":evaluations.to_string(),
        "sample_count":samples.len(),"time_unit":"s","samples_hash":hash_json(&json!(samples)),"endpoint_shortened":false,"interpolation":false,"terminal_fields_are_scalars":true,
        "definition_identity":definition.identity,"request_identity":request.identity,"source_hash":program.source_hash,"axis_owner":plan.axis.identity.stable_id,"state_owners":state_owners});
    let committed=json!({"schema":"ddn.model_committed_state.candidate.v1","bindings":[{"name":request.binding_name,"value":result_pack}],"temporal_samples":samples});
    let post=hash_json(&committed);
    let dependency_order=plan.algebraic.iter().map(|(n,_)|(*n).to_owned()).collect::<Vec<_>>();
    drop(plan);
    // Preparation borrows the context; all typed owner values are captured
    // before final receipt metadata is updated.
    let initial_map=request.initial_overrides.iter().map(|f|(f.name.clone(),f.value.clone())).collect();
    let instance=ModelInstance::candidate(definition.identity.clone(),format!("{}#{}",definition.name,request.binding_name),BTreeMap::new(),initial_map,request.span);
    c.instance_identity=Some(instance.identity);c.instance_binding_hash=Some(instance.source_hash);c.input_snapshot_hash=Some(input_snapshot_hash(request));c.unit_registry_hash=Some(unit_registry_hash(&definition)?);
    c.dependency_order_hash=Some(hash_json(&json!(dependency_order)));
    let charged=c.work_cost.borrow_mut().note_created_identity();
    charged.map_err(|e|work_cost_failure(e,request.span,&c))?;
    let retained_count=if observations.is_empty(){run.samples.len()}else{observations.len()};
    let observation_charge = c.work_cost.borrow_mut().note_public_observation_samples(retained_count);
    observation_charge.map_err(|error| work_cost_failure(error, request.span, &c))?;
    let mut receipt=success_receipt(&c,&empty_state_hash(),&post,&hash_json(&result_pack));
    receipt.as_object_mut().expect("owned receipt").remove("receipt_hash");receipt["time_execution"]=time.clone();receipt=seal_receipt(receipt);
    let ir=ddonirang_lang::model_ir_candidate_json(program);
    let find=|key:&str,name:&str,value:&str|ir[key].as_array().and_then(|v|v.iter().find(|v|v[name].as_str()==Some(value))).cloned().unwrap_or(JsonValue::Null);
    let report=json!({"schema":MODEL_EXECUTION_SCHEMA,"wire_status":"candidate_non_public","status":"completed","backend_descriptor":backend_descriptor_json(),"canonical_ddn":program.canonical_ddn,
        "model_ir_semantic_hash":program.ir.semantic_hash,"work_cost_receipt":c.work_cost.borrow().receipt(),"pre_state_hash":empty_state_hash(),"post_state_hash":post,"atomic_commit":"committed",
        "dependency_order":[],"result_binding":request.binding_name,"result_pack":result_pack,"public_observations":observations,"committed_state":committed,"time_execution":time,
        "execution_bindings":{"schema":"ddn.model_execution_bindings.candidate.v1","wire_status":"candidate_non_public","model_ir_schema":ir["schema"],"program_source_hash":program.source_hash,
            "canonical_program_hash":hash_bytes(program.canonical_ddn.as_bytes()),"model_ir_semantic_hash":ir["semantic_hash"],"model_definition_artifact":find("definitions","identity",&definition.identity),
            "solve_recipe":find("recipes","identity",&recipe.identity),"run_request":find("requests","identity",&request.identity)},"receipt":receipt});
    Ok((report,c,run.budget))
}

pub(super) fn capability_matrix_json(contract:&ExecutionContractProfile)->JsonValue{
    let mut value=super::execution_contract_capability_matrix_json(contract);
    if let Some(rows)=value["rows"].as_array_mut(){for row in rows{
        if row["field"]==EXECUTION_CONTRACT_FIELD_RESULT{row["evidence"]=json!("checked Fixed64 RK4 owner profile, terminal result and actual sample hashes");}
        if row["field"]==EXECUTION_CONTRACT_FIELD_PERFORMANCE{row["evidence"]=json!("fixed grid and explicit selected method; adaptive steps, hidden endpoint adjustment and fallback absent");}
    }}value
}
