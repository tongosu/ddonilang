//! A completed time step and a completed output row are separate safe
//! boundaries. Retain the original order of all environment evaluations,
//! the terminal result, and then the sample/observation projections.
use super::*;
use crate::unit_wire::resumable_complete_state::{check_replayed_work_supply,encode_work_receipt_supply};
use serde::{Deserialize, Serialize};

type Environment = BTreeMap<String, ExactQuantity>;
type RawEnvironment = BTreeMap<String, i64>;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectionCheckpoint {
    terminal: Option<RawEnvironment>,
    environments: Vec<RawEnvironment>,
    result_pack: Option<JsonValue>,
    samples: Vec<JsonValue>,
    observations: Vec<JsonValue>,
}

#[derive(Default)]
pub(super) struct ProjectionState {
    pub(super) terminal: Option<Environment>,
    pub(super) environments: Vec<Environment>,
    pub(super) result_pack: Option<JsonValue>,
    pub(super) samples: Vec<JsonValue>,
    pub(super) observations: Vec<JsonValue>,
}

fn invalid(plan: &TimeModel<'_>) -> ModelExecutionError {
    checkpoint_error(plan.context, plan.request.span, "시간 모형 출력 실행조각의 원자료·결과·관찰 위치가 다릅니다")
}

fn archive_limit() -> String {
    "E_MODEL_WORK_SLICE_ARCHIVE_LIMIT: 보호본의 크기 한도를 넘었습니다".into()
}

fn reserve(remaining: &mut usize, bytes: usize) -> Result<(), String> {
    *remaining = remaining.checked_sub(bytes).ok_or_else(archive_limit)?;
    Ok(())
}

fn raw_environment(environment: &Environment, remaining: &mut usize) -> Result<RawEnvironment, String> {
    let mut raw = BTreeMap::new();
    for (name, quantity) in environment {
        reserve(remaining, name.len().saturating_add(32))?;
        let scaled = &quantity.base_value * BigInt::from(Fixed64::ONE_RAW);
        if !scaled.denom().is_one() || quantity.numeric_kind != NumericKind::FixedQ32 {
            return Err("E_MODEL_WORK_SLICE_ARCHIVE: 시간 모형의 원자료가 정확한 Fixed64 값이 아닙니다".into());
        }
        let value = scaled.numer().to_i64().ok_or_else(|| "E_MODEL_WORK_SLICE_ARCHIVE: 시간 모형 원자료의 범위가 다릅니다".to_string())?;
        raw.insert(name.clone(), value);
    }
    Ok(raw)
}

fn restore_environment(plan: &TimeModel<'_>, raw: RawEnvironment, time: Fixed64, state: &[Fixed64]) -> Result<Environment, ModelExecutionError> {
    let reject = || invalid(plan);
    // All known values have exactly the prepared declaration owners. The
    // axis, states and constant input values must match the solver boundary.
    if raw.len() != plan.base.len() + plan.algebraic.len() || raw.get(&plan.axis.name) != Some(&time.raw_i64()) {
        return Err(reject());
    }
    for (decl, value) in plan.states.iter().zip(state) {
        if raw.get(&decl.name) != Some(&value.raw_i64()) { return Err(reject()); }
    }
    for (name, quantity) in &plan.base {
        let decl = plan.declarations.get(name.as_str()).ok_or_else(reject)?;
        if !raw.contains_key(name) || (decl.role == PrimaryRole::Input && raw[name] != quantity.value.raw_i64()) {
            return Err(reject());
        }
    }
    for (name, _) in &plan.algebraic {
        if !raw.contains_key(*name) { return Err(reject()); }
    }
    raw.into_iter().map(|(name, raw)| {
        let decl = plan.declarations.get(name.as_str()).ok_or_else(reject)?;
        let quantity = ExactQuantity {
            base_value:BigRational::new(BigInt::from(raw),BigInt::from(Fixed64::ONE_RAW)),
            dimension:decl.model_type.dimension.unwrap_or(UnitDim::NONE), numeric_kind:NumericKind::FixedQ32,
            authored_scale:unit_scale(decl.model_type.unit.as_deref()).map_err(|_| reject())?, authored_unit:decl.model_type.unit.clone(),
        };
        Ok((name, quantity))
    }).collect()
}

fn pack_matches(plan: &TimeModel<'_>, pack: &JsonValue) -> bool {
    pack["schema"] == "ddn.model_result_pack.candidate.v1"
        && pack["ordered_fields"].as_array().is_some_and(|fields| {
            fields.len() == plan.request.output_selection.len()
                && fields.iter().zip(&plan.request.output_selection).all(|(field,name)| field["name"] == *name)
        })
}

impl ProjectionState {
    pub(super) fn restore(plan: &TimeModel<'_>, run: &mut RawTimeRun) -> Result<Self, ModelExecutionError> {
        let Some(wire) = run.projection.take() else { return Ok(Self::default()); };
        let reject = || invalid(plan);
        if wire.terminal.is_none() || wire.environments.len() > run.samples.len()
            || wire.samples.len() > wire.environments.len()
            || (wire.result_pack.is_some() && wire.environments.len() != run.samples.len())
            || (wire.result_pack.is_none() && !wire.samples.is_empty()) {
            return Err(reject());
        }
        let view_fields = plan.program.ir.views.iter().flat_map(|v| v.fields.iter()).collect::<Vec<_>>();
        if wire.samples.len().checked_mul(view_fields.len()) != Some(wire.observations.len()) {
            return Err(reject());
        }
        if wire.result_pack.as_ref().is_some_and(|pack| !pack_matches(plan,pack)) { return Err(reject()); }
        for (index,(item,(step,time,_))) in wire.samples.iter().zip(&run.samples).enumerate() {
            let mut body = item.clone();
            let declared = body.as_object_mut().and_then(|object| object.remove("model_state_hash"));
            if declared != Some(json!(hash_json(&body))) || item["step"] != step.to_string()
                || item["time_raw"] != time.raw_i64().to_string()
                || item["source_hash"] != plan.program.source_hash
                || item["definition_identity"] != plan.definition.identity
                || item["request_identity"] != plan.request.identity
                || item["axis_owner"] != plan.axis.identity.stable_id
                || !pack_matches(plan, &item["result_pack"]) { return Err(reject()); }
            let start = index * view_fields.len();
            for (cell, field) in wire.observations[start..start+view_fields.len()].iter().zip(&view_fields) {
                if cell["name"] != field.name || cell["source_start"] != field.span.start || cell["source_end"] != field.span.end
                    || cell["model_sample"]["step"] != *step || cell["model_sample"]["time_raw"] != time.raw_i64().to_string()
                    || cell["model_sample"]["model_state_hash"] != item["model_state_hash"]
                    || cell["model_sample"]["source_hash"] != plan.program.source_hash { return Err(reject()); }
            }
        }
        let terminal = wire.terminal.map(|raw| restore_environment(plan,raw,run.outcome.time,&run.outcome.state)).transpose()?;
        let environments = wire.environments.into_iter().zip(&run.samples).map(|(raw,(_,time,state))|restore_environment(plan,raw,*time,state)).collect::<Result<Vec<_>,_>>()?;
        Ok(Self { terminal, environments, result_pack:wire.result_pack, samples:wire.samples, observations:wire.observations })
    }

    fn checkpoint(&self) -> Result<ProjectionCheckpoint, String> {
        // The host has a finite protected-packet size. Check the prefix before
        // cloning it. The live owner can still continue an oversized packet.
        let mut remaining = slice_archive::ARCHIVE_LIMIT;
        for value in self.result_pack.iter().chain(&self.samples).chain(&self.observations) {
            reserve(&mut remaining, crate::runtime_surface::serialized_json_byte_count(value).map_err(|_|archive_limit())?)?;
        }
        let terminal = self.terminal.as_ref().map(|env|raw_environment(env,&mut remaining)).transpose()?;
        let environments = self.environments.iter().map(|env|raw_environment(env,&mut remaining)).collect::<Result<Vec<_>,_>>()?;
        Ok(ProjectionCheckpoint { terminal, environments, result_pack:self.result_pack.clone(), samples:self.samples.clone(), observations:self.observations.clone() })
    }

    async fn pause_if_reached(&self, plan: &TimeModel<'_>, run: &RawTimeRun, archive: Option<&ModelPassArchive<'_>>) -> Result<(),ModelExecutionError> {
        let (position,supply) = {
            let meter = plan.context.work_cost.borrow();
            if !run.budget.reached(&meter) { return Ok(()); }
            let position = run.budget.paused_position(&meter).ok_or_else(||invalid(plan))?;
            let supply = encode_work_receipt_supply(&meter.receipt()).map_err(|_|invalid(plan))?;
            (position,supply)
        };
        if let Some(archive) = archive {
            archive.capture_time_projection(|| {
                let checkpoint = Rk4SliceCheckpoint {
                    identity:run.identity.clone(), completed:run.outcome.steps, time_raw:run.outcome.time.raw_i64(),
                    state_raw:run.outcome.state.iter().map(|v|v.raw_i64()).collect(), evaluations:run.outcome.evaluations,
                    observation_cursor:run.samples.len(), sample_prefix_sha256:sample_prefix_sha256(&run.samples),
                    work_supply:supply.clone(), slice_start:position.start, renewals:position.renewals,
                    projection:Some(self.checkpoint()?),
                };
                slice_archive::bounded_json_bytes(&checkpoint)
            }, &run.samples,run.prepared.as_ref());
        }
        yield_model_slice().await;
        if let Some(archive) = archive { archive.clear(); }
        let meter = plan.context.work_cost.borrow();
        check_replayed_work_supply(&supply,&meter.receipt()).map_err(|_|invalid(plan))?;
        let sealed = WorkSliceBudget::restore_paused(position,&meter).ok_or_else(||invalid(plan))?;
        run.budget.resume_verified(sealed,&meter);
        Ok(())
    }

    pub(super) async fn materialize_environments(&mut self, plan: &TimeModel<'_>, run: &RawTimeRun, archive: Option<&ModelPassArchive<'_>>) -> Result<(),ModelExecutionError> {
        if self.terminal.is_none() {
            self.terminal = Some(plan.output_environment(run.outcome.time,&run.outcome.state)?);
            self.pause_if_reached(plan,run,archive).await?;
        }
        for (_,time,state) in &run.samples[self.environments.len()..] {
            self.environments.push(plan.output_environment(*time,state)?);
            self.pause_if_reached(plan,run,archive).await?;
        }
        Ok(())
    }

    pub(super) async fn project_result(&mut self, plan: &TimeModel<'_>, run: &RawTimeRun, archive: Option<&ModelPassArchive<'_>>) -> Result<(),ModelExecutionError> {
        let request = plan.request;
        let context = plan.context;
        if self.result_pack.is_none() {
            self.result_pack = Some(build_result_pack(plan.definition,request,self.terminal.as_ref().expect("complete terminal"),context)?);
            self.pause_if_reached(plan,run,archive).await?;
        }
        let state_owners = plan.states.iter().map(|d|d.identity.stable_id.as_str()).collect::<Vec<_>>();
        for index in self.samples.len()..run.samples.len() {
            let (step,time,_) = &run.samples[index];
            let environment = &self.environments[index];
            charge_model_elements(context,request.span,1)?;
            let pack=build_result_pack(plan.definition,request,environment,context)?;
            let raw_fields=pack["ordered_fields"].as_array().expect("owned output fields").iter().map(|field|{
                let name=field["name"].as_str().expect("owned field name");
                charge_model_elements(context,request.span,1)?;
                let decl=plan.declarations.get(name).expect("selected output owner");
                let quantity=environment.get(name).expect("selected sample output");
                let authored=&quantity.base_value/&quantity.authored_scale;
                charge_model_ratio_operation(&[&quantity.base_value,&quantity.authored_scale],&[&authored],decl.identity.span,context)?;
                let factor=BigRational::from_integer(BigInt::from(Fixed64::ONE_RAW));
                let scaled=&authored*&factor;
                charge_model_ratio_operation(&[&authored,&factor],&[&scaled],decl.identity.span,context)?;
                if !scaled.denom().is_one(){return Err(arithmetic_failure("E_MODEL_TIME_OUTPUT_RAW_UNREPRESENTABLE","이 표시 단위의 출력 원자료를 정확한 Fixed64로 운반할 수 없습니다",decl.identity.span,context));}
                let raw=scaled.numer().to_i64().ok_or_else(||arithmetic_failure("E_MODEL_TIME_OUTPUT_RAW_UNREPRESENTABLE","출력 원자료 범위를 벗어났습니다",decl.identity.span,context))?;
                Ok(json!({"declaration_owner":decl.identity.stable_id,"name":name,"unit":field["unit"],"type":field["type"],"q32_raw_decimal":raw.to_string(),"value_text":field["value_text"]}))
            }).collect::<Result<Vec<_>,ModelExecutionError>>()?;
            let mut body=json!({"step":step.to_string(),"time_raw":time.raw_i64().to_string(),"time_text":format!("{}@s",time.canonical_decimal_text()),"canonical_time_unit":"s","raw_fields":raw_fields,
                "axis_owner":plan.axis.identity.stable_id,"state_owners":state_owners,"definition_identity":plan.definition.identity,"request_identity":request.identity,"source_hash":plan.program.source_hash,"result_pack":pack});
            let model_state_hash=hash_json(&body);
            let mut emitted=build_public_observations(plan.program,request,&pack,context)?;
            for cell in &mut emitted {
                charge_model_elements(context,request.span,1)?;
                cell["model_sample"]=json!({"step":step,"time_raw":time.raw_i64().to_string(),"canonical_time_unit":"s","model_state_hash":model_state_hash,"axis_owner":plan.axis.identity.stable_id,"source_hash":plan.program.source_hash});
            }
            self.observations.extend(emitted);
            body["model_state_hash"]=json!(model_state_hash);
            self.samples.push(body);
            self.pause_if_reached(plan,run,archive).await?;
        }
        Ok(())
    }
}
