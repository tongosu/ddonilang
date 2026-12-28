//! Live, crate-private parent-to-child custody. Neither archived JSON nor a
//! cursor label can construct this owner. No durable/fresh-start grant is made.
use super::*;
use crate::authored_bogae::xy::{BranchContext,ExecutionBranch};

/// Volatile response epoch, not execution identity or a storage authority.
/// A parent replacement may replay the same deterministic run id; epochs must
/// therefore be unique across warm/cold owner replacement in this process.
pub(super) fn next_branch_generation()->Result<u64,String>{
    static NEXT:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_update(std::sync::atomic::Ordering::Relaxed,std::sync::atomic::Ordering::Relaxed,
        |value|value.checked_add(1)).map(|previous|previous+1).map_err(|_|"E_EXECUTION_BRANCH_SESSION_LIMIT".into())
}

pub(crate) struct OwnedExecutionBranch {
    run: GeneralSuccessfulInputPrefix,
    context: ExecutionBranch,
    frames: Vec<JsonValue>,
    failed: bool,
    outputs:crate::replay_evidence::ResultEmissionSinkV1,
}

impl Drop for OwnedExecutionBranch {
    fn drop(&mut self){crate::unit_wire::clear_retained_json_rows(&mut self.frames);}
}

impl GeneralSuccessfulInputPrefix {
    pub(crate) fn branch_from_committed(&self,madi:u64)->Result<OwnedExecutionBranch,String> {
        if self.summary["execution_envelope"]["execution_mode_decision"]["mode"]!="live" {
            return Err("E_EXECUTION_BRANCH_BOUNDARY: 실시간 마디 실행에서만 갈래를 계속할 수 있습니다".into());
        }
        ActualBranchParent {owned:&self.owned,rows:&self.rows,execution:&self.execution,
            base_seed:self.base_seed,age:self.construction.age,subject_bootstrap:self.construction.subject_bootstrap.as_ref(),
            bindings:ParentFrameBindings::Inline,
            frames:self.summary["engine_state"]["state"]["snapshot_v2"]["public_observation_frames"].as_array()
                .ok_or("E_EXECUTION_BRANCH_BOUNDARY")?,trace:&self.summary["public_observation_trace"]}.branch_from_committed(madi)
    }
}

/// Only borrowed actual runner/input owners can take this route. The summary
/// below is produced together with that same Native continuation, never read
/// back from a request or used to reconstruct its execution authority.
#[cfg(windows)]
pub(super) fn branch_from_native_continuation(parent:&VerifiedGeneralNativeRun,summary:&JsonValue,
    initial:&GeneralSuccessfulInputPrefix,madi:u64)->Result<OwnedExecutionBranch,String> {
    if parent.owned.project().save()?!=initial.owned.project().save()?
        || initial.summary["execution_envelope"]["execution_mode_decision"]["mode"]!="live" {
        return Err("E_EXECUTION_BRANCH_SOURCE: 이어 실행과 처음 실행의 원문·실행 방식이 다릅니다".into());
    }
    let canonical=initial.summary["execution_envelope"]["canonical_ddn_sha256"].as_str()
        .ok_or("E_EXECUTION_BRANCH_SOURCE")?;
    branch_from_verified_native(parent,summary,canonical,initial.construction.subject_bootstrap.as_ref(),madi)
}

/// Cold entry borrows the same typed owner produced by protected Native
/// restore. It neither accepts archived frame JSON nor mints initial subjects.
#[cfg(windows)]
pub(super) fn branch_from_native_cold(parent:&VerifiedGeneralNativeRun,summary:&JsonValue,madi:u64)->Result<OwnedExecutionBranch,String> {
    if parent.execution.runner.saved_program_execution_mode().mode.as_str()!="live" {
        return Err("E_EXECUTION_BRANCH_BOUNDARY: 실시간 마디 실행에서만 갈래를 계속할 수 있습니다".into());
    }
    let canonical=sha256_hex(parent.execution.runner.saved_program_canonical_ddn().as_bytes());
    branch_from_verified_native(parent,summary,&canonical,parent.execution.runner.saved_subject_bootstrap_for_private_replay(),madi)
}

#[cfg(windows)]
fn branch_from_verified_native(parent:&VerifiedGeneralNativeRun,summary:&JsonValue,canonical:&str,
    subject_bootstrap:Option<&crate::unit_wire::subject_execution::SubjectExecutionStage>,madi:u64)->Result<OwnedExecutionBranch,String> {
    let actual=parent.execution.saved_runtime.as_ref().and_then(|r|
        r.pointer("/state/snapshot_v2/public_observation_frames")).ok_or("E_EXECUTION_BRANCH_OWNER")?;
    if actual!=&summary["public_observation_frames"] {
        return Err("E_EXECUTION_BRANCH_OWNER: 이어 실행의 내부 관찰과 반환 관찰이 다릅니다".into());
    }
    if summary["public_observation_trace"]["revision_identity"]!=format!("sha256:{canonical}") {
        return Err("E_EXECUTION_BRANCH_SOURCE: 이어 실행의 정본 원문 판본이 다릅니다".into());
    }
    ActualBranchParent {owned:&parent.owned,rows:&parent.rows,execution:&parent.execution,
        base_seed:parent.base,age:parent.age,subject_bootstrap,
        bindings:ParentFrameBindings::NativeContinuation{canonical_sha256:canonical.into()},
        frames:summary["public_observation_frames"].as_array().ok_or("E_EXECUTION_BRANCH_BOUNDARY")?,
        trace:&summary["public_observation_trace"]}.branch_from_committed(madi)
}

enum ParentFrameBindings { Inline, NativeContinuation{canonical_sha256:String} }

struct ActualBranchParent<'a> {
    owned:&'a crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1,
    rows:&'a [crate::unit_wire::resumable_complete_state::GeneralProcessedInputRow],
    execution:&'a GeneralCompletedExecution,
    base_seed:u64,age:AgeTarget,
    subject_bootstrap:Option<&'a crate::unit_wire::subject_execution::SubjectExecutionStage>,
    frames:&'a [JsonValue],trace:&'a JsonValue,
    bindings:ParentFrameBindings,
}
impl ActualBranchParent<'_> {
    fn branch_from_committed(&self,madi:u64)->Result<OwnedExecutionBranch,String> {
        let count=madi.checked_add(1).and_then(|n|u32::try_from(n).ok())
            .ok_or("E_EXECUTION_BRANCH_BOUNDARY: 갈래 마디가 범위를 넘었습니다")?;
        if self.rows.len()!=self.execution.next_tick as usize || count as usize>self.rows.len()
            || self.rows.iter().any(|r|r.edges.is_some() || r.input.frame_source!=InputSource::Person
                || !r.input.ai_injections.is_empty() || !r.input.net_events.is_empty()) {
            return Err("E_EXECUTION_BRANCH_BOUNDARY: 확정된 기본 입력 경계가 필요합니다".into());
        }
        let source_supply=crate::unit_wire::resumable_complete_state::encode_source_capture_supply(self.owned.sources())
            .map_err(|_|"E_EXECUTION_BRANCH_SOURCE")?;
        let actual_sources=self.execution.runner.saved_program_sources().ok_or("E_EXECUTION_BRANCH_SOURCE")?;
        crate::unit_wire::resumable_complete_state::check_source_capture_supply(&source_supply,actual_sources)
            .map_err(|_|"E_EXECUTION_BRANCH_SOURCE")?;
        let parent_frames=self.frames;
        if parent_frames.len()!=self.rows.len()
            || parent_frames.last().and_then(|f|f["state_hash"].as_str())!=Some(current_state_hash(self.execution.world.world()).as_str()) {
            return Err("E_EXECUTION_BRANCH_BOUNDARY: 보유 세계와 확정 관찰 끝점이 다릅니다".into());
        }
        let inputs=self.rows[..count as usize].iter().map(|r|r.input.clone()).collect::<Vec<_>>();
        let artifact=self.owned.project().save()?;
        let child=run_general_input_prefix_from_owned_with_subject(self.owned.clone(),&artifact,count,self.base_seed,
            Some(&inputs),None,self.age,self.subject_bootstrap,None)?;
        let child_frames=child.summary["engine_state"]["state"]["snapshot_v2"]["public_observation_frames"]
            .as_array().ok_or("E_EXECUTION_BRANCH_BOUNDARY")?;
        let parent_trace=self.trace;
        let source=parent_trace["source_identity"].as_str().ok_or("E_EXECUTION_BRANCH_SOURCE")?;
        let revision=parent_trace["revision_identity"].as_str().ok_or("E_EXECUTION_BRANCH_SOURCE")?;
        let parent_run=parent_trace["run_id"].as_str().ok_or("E_EXECUTION_BRANCH_RUN")?;
        // The general summary's revision hashes canonical text plus its
        // dataset closure, whereas the established Native checkpoint surface
        // carries canonical text SHA alone. Do not rename either identity.
        // This Native-only adapter compares the actual canonical material and
        // the exact same verified saved artifact used to construct the replay.
        let replay_revision_matches=match &self.bindings {
            ParentFrameBindings::Inline=>child.summary["public_observation_trace"]["revision_identity"]==revision,
            ParentFrameBindings::NativeContinuation{canonical_sha256}=>
                child.summary["execution_envelope"]["canonical_ddn_sha256"].as_str()==Some(canonical_sha256.as_str()),
        };
        if child_frames.len()!=count as usize {return Err("E_EXECUTION_BRANCH_REPLAY".into());}
        for (index,(actual,expected)) in child_frames.iter().zip(parent_frames).enumerate() {
            let row=&self.rows[index];
            // Native's actual checkpoint producer deliberately carries these
            // fields in its enclosing trace. Do not alter/relabel the frames.
            // Only that typed continued owner may supply absent inline tags;
            // any present conflicting tag is still rejected.
            let owned_tags=match &self.bindings {
                ParentFrameBindings::Inline=>expected["source_identity"]==source
                    && expected["revision_identity"]==revision && expected["run_id"]==parent_run,
                ParentFrameBindings::NativeContinuation{..}=>[
                    ("source_identity",source),("revision_identity",revision),("run_id",parent_run)
                ].iter().all(|(key,value)|expected.get(*key).is_none_or(|tag|tag.as_str()==Some(*value))),
            };
            if actual["committed_madi"]!=index as u64 || expected["committed_madi"]!=index as u64
                || actual["state_hash"]!=expected["state_hash"] || actual["input_snapshot"]!=expected["input_snapshot"]
                || actual["public_observations"]!=expected["public_observations"]
                || !owned_tags || child.rows[index].input!=row.input
                || actual["source_identity"]!=source || !replay_revision_matches {
                #[cfg(test)]
                eprintln!("BRANCH_REPLAY_MISMATCH {}",json!({"index":index,"actual":actual,"expected":expected,
                    "owned_tags":owned_tags,"typed_input_equal":child.rows[index].input==row.input,
                    "source":source,"revision":revision,"parent_run":parent_run}));
                return Err("E_EXECUTION_BRANCH_REPLAY: 부모의 확정 원문·입력·상태와 재실행이 다릅니다".into());
            }
        }
        let anchor=child_frames.last().ok_or("E_EXECUTION_BRANCH_BOUNDARY")?;
        let state=anchor["state_hash"].as_str().ok_or("E_EXECUTION_BRANCH_BOUNDARY")?;
        if current_state_hash(child.execution.world.world())!=state {return Err("E_EXECUTION_BRANCH_REPLAY".into());}
        let context=ExecutionBranch{source_identity:source.into(),revision_identity:revision.into(),
            run_id:format!("run:{}",sha256_hex(child.execution.runner.execution_instance_owner_bytes())),
            lock_identity:self.owned.sources().saved().manifest().lock_sha256.clone().unwrap_or_default(),
            parent:BranchContext{parent_run_id:parent_run.into(),madi,state_hash:state.into()}};
        // A new child-owned observation of the verified anchor, not relabelled
        // parent frames. All replay proof rows remain retained inside `run`.
        let first=owned_frame(&context,madi,state,anchor["input_snapshot"].clone(),anchor["public_observations"].clone());
        context.check_request(source,revision,madi)?;
        let outputs=crate::replay_evidence::ResultEmissionSinkV1::for_private_continuation_cursor(child.execution.next_tick);
        Ok(OwnedExecutionBranch{run:child,context,frames:vec![first],failed:false,outputs})
    }
}

fn owned_frame(context:&ExecutionBranch,madi:u64,state:&str,input:JsonValue,observations:JsonValue)->JsonValue {
    json!({"source_identity":context.source_identity,"revision_identity":context.revision_identity,
        "run_id":context.run_id,"lock_identity":context.lock_identity,"committed_madi":madi,
        "state_hash":state,"input_snapshot":input,"public_observations":observations})
}

impl OwnedExecutionBranch {
    /// A returned locator identifies only this already-owned child. It cannot
    /// construct a parent, restore a world, or issue a durable save permit.
    pub(crate) fn run_id(&self)->&str { &self.context.run_id }

    pub(crate) fn check_parent_selection(&self,run:&str,state:&str)->Result<(),String> {
        if self.context.parent.parent_run_id!=run || self.context.parent.state_hash!=state {
            return Err("E_EXECUTION_BRANCH_SELECTION: 선택한 부모 실행 또는 확정 상태가 다릅니다".into());
        }
        Ok(())
    }

    pub(crate) fn current_observation(&self)->Result<JsonValue,String> {
        let frame=self.frames.last().ok_or("E_EXECUTION_BRANCH_BOUNDARY")?;
        Ok(json!({"run_id":self.context.run_id,"parent_run_id":self.context.parent.parent_run_id,
            "branch_madi":self.context.parent.madi,"branch_state_hash":self.context.parent.state_hash,
            "source_identity":self.context.source_identity,"revision_identity":self.context.revision_identity,
            "lock_identity":self.context.lock_identity,"committed_frame":frame,
            "state_hash":current_state_hash(self.run.execution.world.world()),
            "next_tick":self.run.execution.next_tick,"aborted":self.failed,
            "alpha_host_dt":crate::input_receipt::alpha_host_dt().to_string()}))
    }

    pub(crate) fn advance_person(&mut self,delivered:Option<(u64,String,i32,i32)>)->Result<JsonValue,String> {
        let mut input=self.run.rows.last().ok_or("E_EXECUTION_BRANCH_INPUT")?.input.clone();
        if input.frame_source!=InputSource::Person || !input.ai_injections.is_empty() || !input.net_events.is_empty() {
            return Err("E_EXECUTION_BRANCH_INPUT: 기본 사람 입력만 이어갈 수 있습니다".into());
        }
        input.tick_id=self.run.execution.next_tick;
        input.rng_seed=ddonirang_core::deterministic_mix::tick_seed(self.run.base_seed,input.tick_id);
        if let Some((keys,last_key,x,y))=delivered {
            input.keys_pressed=keys;input.last_key_name=last_key;input.pointer_x_i32=x;input.pointer_y_i32=y;
        }
        self.step(&input)
    }

    /// Child-only committed frames and the same runtime-owned context feed
    /// BOTH readers. The dedicated R2 remains responsible for XY semantics.
    fn resolve(&self,projection:&mut JsonValue,selections:&crate::bogae_projection::BoundTableSelections,
        frames:&[JsonValue])->Result<(),String> {
        crate::bogae_time::resolve_result_tables_in_execution(projection,frames,
            &self.context.source_identity,&self.context.revision_identity,Some(&self.context))?;
        if !selections.is_empty() {
            let typed=crate::bogae_time::resolve_typed_result_tables(projection,frames,
                &self.context.source_identity,&self.context.revision_identity,selections,Some(&self.context))?;
            drop(crate::unit_wire::SnapshotJsonOwner::from_value(std::mem::replace(projection,typed)));
        }
        Ok(())
    }

    pub(crate) fn step(&mut self,input:&InputSnapshot)->Result<JsonValue,String> {
        if self.failed {return Err("E_EXECUTION_BRANCH_ABORTED: 중단된 갈래는 계속 실행할 수 없습니다".into());}
        let result=self.step_candidate(input);
        if result.is_err(){self.failed=true;}
        result
    }

    fn step_candidate(&mut self,input:&InputSnapshot)->Result<JsonValue,String> {
        if input.tick_id!=self.run.execution.next_tick || input.rng_seed!=ddonirang_core::deterministic_mix::tick_seed(self.run.base_seed,input.tick_id)
            || input.frame_source!=InputSource::Person || !input.ai_injections.is_empty() || !input.net_events.is_empty() {
            return Err("E_EXECUTION_BRANCH_INPUT: 갈래의 다음 실제 입력 경계가 다릅니다".into());
        }
        crate::input_receipt::validate_alpha_host_dt(input.dt)?;
        let next_tick=input.tick_id.checked_add(1).ok_or("E_EXECUTION_BRANCH_INPUT")?;
        let mut defaults=HashMap::new();seed_bogae_defaults(&mut defaults);
        let output=self.run.execution.runner.run_update_diagnostic_with_control_edges(
            self.run.execution.world.world(),input,&defaults,None,None)
            .map_err(|e|execution_error_diagnostic(e,&self.run.owned.sources().preparation().target_path).to_json_value().to_string())?;
        // Evaluator types/values and the actual madi stay intact. This sink
        // owns only the newly executed child suffix, never parent's outputs
        // or an invented zero-start/normal-end result proof.
        let prepared_output=self.outputs.prepare_madi(output.result_emissions,input.tick_id)?;
        self.outputs.require_exact(&prepared_output)?;
        let mut candidate=DetNuri::new();*candidate.world_mut()=self.run.execution.world.world().clone();
        let mut sink=ddonirang_core::signals::VecSignalSink::default();candidate.apply_patch(&output.patch,input.tick_id,&mut sink);
        let state=current_state_hash(candidate.world());
        let frame=owned_frame(&self.context,input.tick_id,&state,serialize_input_snapshot(input,Some(self.run.base_seed)),
            JsonValue::Array(public_observation_events_json(&output.public_observations)?));
        let mut staged=self.frames.clone();staged.push(frame);
        let mut projection=output.bogae_projection;
        if let Some(p)=projection.as_mut(){self.resolve(p,&output.table_selections,&staged)?;}
        let trace=build_public_observation_trace(&json!({"source_identity":self.context.source_identity,
            "revision_identity":self.context.revision_identity,"run_id":self.context.run_id,"lock_identity":self.context.lock_identity,
            "parent_run_id":self.context.parent.parent_run_id,"branch_madi":self.context.parent.madi,
            "branch_state_hash":self.context.parent.state_hash,"run_status":"completed","frames":staged}))?;
        let receipt=crate::input_receipt::receipt(input,&output.input_reads);
        let mut engine=crate::unit_wire::SnapshotJsonOwner::from_value(build_engine_state_json(
            &candidate,next_tick,serialize_input_snapshot(input,Some(self.run.base_seed)),&output.patch));
        // Match the existing step response's committed tick field. The next
        // input cursor is supplied separately by its actual Native owner.
        engine.value_mut()["tick_id"]=json!(input.tick_id);
        engine.value_mut()["state"]["tick_id"]=json!(input.tick_id);
        engine.value_mut()["next_tick_id"]=json!(next_tick);
        engine.value_mut()["input_receipt"]=receipt.clone();
        engine.value_mut()["public_observation_trace"]=trace["trace"].clone();
        engine.value_mut()["public_observation_trace_hash"]=trace["trace_hash"].clone();
        engine.value_mut()["public_observation_frames"]=json!(staged);
        engine.value_mut()["branch_provenance"]=json!({"read_only":true,"run_id":self.context.run_id,
            "parent_run_id":self.context.parent.parent_run_id,"branch_madi":self.context.parent.madi,
            "branch_state_hash":self.context.parent.state_hash,"source_identity":self.context.source_identity,
            "revision_identity":self.context.revision_identity,"lock_identity":self.context.lock_identity});
        crate::bogae_projection::attach(engine.value_mut(),projection.as_ref());
        crate::output_display::attach(engine.value_mut(),&output.display_outputs);
        // Commit output content only after every fallible candidate check.
        // A typed table/trace rejection leaves world, rows, frames and this
        // output owner at the preceding committed boundary together.
        self.outputs.require_exact(&prepared_output)?;
        self.outputs.commit_madi(prepared_output)?;
        // Publish only after both readers and trace validation succeed.
        self.run.execution.world=candidate;self.run.execution.next_tick=next_tick;
        self.run.rows.push(crate::unit_wire::resumable_complete_state::GeneralProcessedInputRow{input:input.clone(),edges:None});
        self.frames=staged;
        Ok(json!({"state_hash":state,"committed_madi":input.tick_id,"bogae_projection":projection,
            "public_observation_trace":trace["trace"],"trace_hash":trace["trace_hash"],
            "parent_run_id":self.context.parent.parent_run_id,"branch_madi":self.context.parent.madi,
            "branch_state_hash":self.context.parent.state_hash,"run_id":self.context.run_id,
            "input_receipt":receipt,"engine_state":engine.into_parent_value(),
            "display_outputs":output.display_outputs,"work_cost_receipt":self.run.execution.runner.work_cost_receipt()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parent()->GeneralSuccessfulInputPrefix {
        parent_with_view("보기 := (가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선.",false)
    }
    fn parent_with_view(view:&str,emit:bool)->GeneralSuccessfulInputPrefix {
        parent_with_output_type(view,emit,"바른수")
    }
    fn parent_with_output_type(view:&str,emit:bool,output_type:&str)->GeneralSuccessfulInputPrefix {
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        let (initial,metre,second)=if output_type=="셈수" {
            ("(1 셈수로)","1@m","1@s")
        } else {("1","1@m","1@s")};
        let source=SourceSnapshot{root_path:Some("root.ddn".into()),entry_path:"main.ddn".into(),files:vec![
            SourceFile{path:"root.ddn".into(),text:r#"(글판="v25",모듬=차림[(이름=앱,머리="main.ddn",원문="main.ddn")],시작=(모듈=앱,정의=실행)) 얽음."#.into()},
            SourceFile{path:"main.ddn".into(),text:format!("채비 {{ 값:{output_type} := {initial}. 축값:바른수 := 1. }}. 실행:움직씨 := {{ (매마디)마다 {{ 값 <- 값 + {initial}. 축값 <- 축값 + 1.{} }}. }}. (거리:축값 * {metre},시각:축값 * {second}) 내보임. {view}",if emit{" 값 보여주기."}else{""})}]};
        let artifact=ProjectArtifact::create("v1-core-v25".into(),source,String::new()).unwrap().save().unwrap();
        run_authored_general_input_prefix_with_age(&artifact,4,0,None,None,crate::ddn_runtime::default_age_target()).unwrap()
    }
    #[test] fn actual_owner_branch_continues_and_supplies_both_readers() {
        let parent=parent();let before=current_state_hash(parent.execution.world.world());
        let mut child=parent.branch_from_committed(1).unwrap();
        assert_eq!(child.frames.len(),1);assert_eq!(child.frames[0]["committed_madi"],1);
        assert_ne!(child.context.run_id,child.context.parent.parent_run_id);
        let result=child.step(&parent.rows[2].input).unwrap();
        assert_eq!(result["state_hash"],parent.summary["engine_state"]["state"]["snapshot_v2"]["public_observation_frames"][2]["state_hash"]);
        assert_eq!(result["public_observation_trace"]["branch_madi"],1);
        assert_eq!(current_state_hash(parent.execution.world.world()),before);
        assert_eq!(child.frames.len(),2);
        assert!(result["bogae_projection"].is_object());
        println!("BRANCH_ACTUAL_OWNER_RAW {}",result);
    }
    #[test] fn branch_continues_with_the_parents_random_draws() {
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        let source=SourceSnapshot{root_path:Some("root.ddn".into()),entry_path:"main.ddn".into(),files:vec![
            SourceFile{path:"root.ddn".into(),text:r#"(글판="v25",모듬=차림[(이름=앱,머리="main.ddn",원문="main.ddn")],시작=(모듈=앱,정의=실행)) 얽음."#.into()},
            SourceFile{path:"main.ddn".into(),text:"채비 { 값:바른수 := 1. }. 실행:움직씨 := { (매마디)마다 { 값 <- ((1, 1000000) 무작위정수). 값 보여주기. }. }. (거리:값 * 1@m,시각:값 * 1@s) 내보임. 보기 := (가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선.".into()}]};
        let artifact=ProjectArtifact::create("v1-core-v25".into(),source,String::new()).unwrap().save().unwrap();
        let parent=run_authored_general_input_prefix_with_age(&artifact,4,7,None,None,crate::ddn_runtime::default_age_target()).unwrap();
        let frames=&parent.summary["engine_state"]["state"]["snapshot_v2"]["public_observation_frames"];
        let mut child=parent.branch_from_committed(1).unwrap();let mut seen=Vec::new();
        for madi in 2..4 {
            let step=child.advance_person(None).unwrap();
            assert_eq!(step["state_hash"],frames[madi]["state_hash"]);
            seen.push(step["display_outputs"][0]["text"].clone());
        }
        assert_ne!(seen[0],seen[1]);
        // The earlier rule's seed is not a valid next boundary for this run.
        let mut old=parent.branch_from_committed(1).unwrap();let mut input=parent.rows[2].input.clone();input.rng_seed=7^2;
        assert!(old.step(&input).unwrap_err().contains("E_EXECUTION_BRANCH_INPUT"));
    }
    #[test] fn boundary_mismatch_and_aborted_child_do_not_change_parent_or_committed_world() {
        let parent=parent();assert!(parent.branch_from_committed(99).is_err());
        let mut child=parent.branch_from_committed(1).unwrap();
        let state=current_state_hash(child.run.execution.world.world());let mut wrong=parent.rows[2].input.clone();wrong.tick_id=0;
        assert!(child.step(&wrong).is_err());assert!(child.step(&parent.rows[2].input).is_err());
        assert_eq!(child.frames.len(),1);assert_eq!(current_state_hash(child.run.execution.world.world()),state);
    }
    #[test] fn typed_parent_past_selection_failure_is_not_committed_in_child() {
        let parent=parent_with_view("보기 := (관계들=차림[(보기=(가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선) 표준보개.으뜸,(보기=(열들=차림[관찰.거리]) 표준보기.결과표,자리=#오른쪽,시간=((번호=0) 표준시간.고정마디)) 표준보개.곁]) 표준보개.짜임.",false);
        let mut child=parent.branch_from_committed(1).unwrap();
        let before=current_state_hash(child.run.execution.world.world());
        let failure=child.step(&parent.rows[2].input).unwrap_err();
        assert!(failure.contains("E_BOGAE_TIME_OUT_OF_RANGE") || failure.contains("부모"),"{failure}");
        assert_eq!(current_state_hash(child.run.execution.world.world()),before);
        assert_eq!(child.frames.len(),1);assert_eq!(child.run.execution.next_tick,2);
        println!("BRANCH_TYPED_REFUSAL_RAW {failure}");
    }
    #[test] fn retained_parent_frame_tamper_is_not_an_owner_grant() {
        let mut parent=parent();parent.summary.0.value_mut()["engine_state"]["state"]["snapshot_v2"]["public_observation_frames"][1]["state_hash"]=json!("forged");
        assert!(parent.branch_from_committed(1).is_err());
    }
    #[test] fn branch_output_owner_accepts_typed_suffix_without_parent_backfill(){
        let parent=parent_with_view("보기 := (가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선.",true);
        let parent_hash=current_state_hash(parent.execution.world.world());
        let mut child=parent.branch_from_committed(1).unwrap();
        assert_eq!(child.outputs.next_madi(),2);
        assert_eq!(child.outputs.content_bytes().unwrap(),0u64.to_be_bytes());
        let first=child.step(&parent.rows[2].input).unwrap();
        assert_eq!(first["state_hash"],parent.summary["engine_state"]["state"]["snapshot_v2"]["public_observation_frames"][2]["state_hash"]);
        assert_eq!(first["display_outputs"][0]["text"],"4");
        let first_content=child.outputs.content_bytes().unwrap();
        assert_eq!(u64::from_be_bytes(first_content[..8].try_into().unwrap()),1);
        assert_eq!(u64::from_be_bytes(first_content[8..16].try_into().unwrap()),2);
        let second=child.step(&parent.rows[3].input).unwrap();
        assert_eq!(second["display_outputs"][0]["text"],"5");
        let content=child.outputs.content_bytes().unwrap();
        assert_eq!(u64::from_be_bytes(content[..8].try_into().unwrap()),2);
        assert_eq!(child.outputs.next_madi(),4);
        assert_eq!(current_state_hash(parent.execution.world.world()),parent_hash);
        assert!(child.run.borrow_general_result_boundary().is_err(),"a branch suffix is not an original zero-start result");
        println!("BRANCH_OUTPUT_OWNER_RAW {}",second);
    }
    #[test] fn branch_output_owner_reader_failure_commits_neither_output_nor_world(){
        let parent=parent_with_view("보기 := (관계들=차림[(보기=(가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선) 표준보개.으뜸,(보기=(열들=차림[관찰.거리]) 표준보기.결과표,자리=#오른쪽,시간=((번호=0) 표준시간.고정마디)) 표준보개.곁]) 표준보개.짜임.",true);
        let mut child=parent.branch_from_committed(1).unwrap();
        let hash=current_state_hash(child.run.execution.world.world());
        let content=child.outputs.content_bytes().unwrap();let inputs=child.run.rows.len();
        let failure=child.step(&parent.rows[2].input).unwrap_err();
        assert!(failure.contains("E_BOGAE_TIME_OUT_OF_RANGE")||failure.contains("부모"),"{failure}");
        assert_eq!(child.outputs.content_bytes().unwrap(),content);assert_eq!(child.outputs.next_madi(),2);
        assert_eq!(current_state_hash(child.run.execution.world.world()),hash);assert_eq!(child.frames.len(),1);
        assert_eq!(child.run.rows.len(),inputs);assert_eq!(child.run.execution.next_tick,2);
        assert!(child.step(&parent.rows[2].input).unwrap_err().contains("E_EXECUTION_BRANCH_ABORTED"));
        println!("BRANCH_OUTPUT_ATOMIC_REFUSAL {failure}");
    }

    #[test] fn branch_output_owner_retains_type_not_display_shape(){
        let view="보기 := (가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선.";
        let fixed=parent_with_output_type(view,true,"셈수");
        let integer=parent_with_output_type(view,true,"바른수");
        let mut a=fixed.branch_from_committed(1).unwrap();let mut b=integer.branch_from_committed(1).unwrap();
        let actual_a=a.step(&fixed.rows[2].input).unwrap();let actual_b=b.step(&integer.rows[2].input).unwrap();
        let a_text=actual_a["display_outputs"][0]["text"].as_str().unwrap();
        let b_text=actual_b["display_outputs"][0]["text"].as_str().unwrap();
        assert_eq!(a_text.strip_suffix(".0").unwrap_or(a_text),b_text);
        assert_ne!(a.outputs.content_bytes().unwrap(),b.outputs.content_bytes().unwrap(),"same displayed numeral must not erase the evaluator-owned result type");
    }

}
