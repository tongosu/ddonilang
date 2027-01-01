//! Source-bound read-only model execution state used by the ordinary VM API.
//! The existing shared model producer owns all parsing, solving and projection.
//! No world capability, source rewriting, evaluator or saved kind is created.
use serde_json::Value;
use crate::ddn_runtime::SupportedSourceProfile;
use crate::work_cost::StandardResourceLimitsV1;
use crate::logical_input_tape::LogicalMadiSeal;
use super::slice_archive::{ModelArchiveBinding, ModelArchiveSlot, ModelResumePacket, take_archive};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

type PendingModelExecution = Pin<Box<dyn Future<Output=Result<Value,String>>>>;

pub(crate) struct ModelSourceSession {
    source:String,path:String,canonical:String,prepared:Value,state:Value,executed:bool,
    pending:Option<PendingModelExecution>,
    archive:ModelArchiveSlot,
    handed_off:bool,
}
impl ModelSourceSession {
    pub(crate) fn prepare(source:&str,path:&str,profile:SupportedSourceProfile)->Result<Self,String> {
        if profile!=SupportedSourceProfile::V1CoreV25 {return Err("E_MODEL_SOURCE_PROFILE: 모형 원문의 지원 글판을 명시하세요".into());}
        if !ddonirang_lang::has_model_surface(source) {return Err("E_MODEL_SOURCE_REQUIRED: 실제 모형 원문이 필요합니다".into());}
        let parsed=ddonirang_lang::parse_model_program_with_source_file(source,path)
            .map_err(|e|format!("E_MODEL_FRONTDOOR: {e}"))?;
        let prepared=crate::runtime_surface::model_prepared_state_from_source(source,path)?;
        Ok(Self{source:source.into(),path:path.into(),canonical:parsed.canonical_ddn,
            state:prepared.clone(),prepared,executed:false,pending:None,archive:Default::default(),handed_off:false})
    }
    pub(crate) fn canonical(&self)->&str {&self.canonical}
    pub(crate) fn state(&self)->&Value {&self.state}
    pub(crate) fn reset(&mut self) {
        self.pending=None;
        self.archive.borrow_mut().take();
        self.handed_off=false;
        self.state=self.prepared.clone();self.executed=false;
    }
    fn begin_execution(&mut self, limits: Option<StandardResourceLimitsV1>) {
        self.begin_execution_with_resume(limits,None);
    }
    fn begin_execution_with_resume(&mut self, limits: Option<StandardResourceLimitsV1>, resume: Option<ModelResumePacket>) {
        let source=self.source.clone();
        let path=self.path.clone();
        self.archive.borrow_mut().take();
        let archive=self.archive.clone();
        self.pending=Some(Box::pin(async move {
            crate::runtime_surface::model_run_summary_controlled_async(&source,&path,None,limits,Some(archive),resume)
                .await.map_err(|error|error.to_json_value().to_string())
        }));
    }
    pub(crate) fn hand_off(&mut self) -> Result<(Vec<u8>,LogicalMadiSeal),String> {
        if self.handed_off || self.executed || self.pending.is_none() {
            return Err("E_MODEL_WORK_SLICE_ARCHIVE: 멈춘 모형 실행조각이 없습니다".into());
        }
        let packet=take_archive(&self.archive)?;
        if packet.is_empty() {return Err("E_MODEL_WORK_SLICE_ARCHIVE: 빈 실행조각입니다".into());}
        let seal=LogicalMadiSeal::for_authenticated_packet(&packet);
        self.pending=None;
        self.archive.borrow_mut().take();
        self.handed_off=true;
        Ok((packet,seal))
    }
    pub(crate) fn accept_handoff(&mut self, packet:&[u8], seal:&LogicalMadiSeal) -> Result<(),String> {
        self.accept_handoff_with_limits(packet,seal,StandardResourceLimitsV1::CANDIDATE)
    }
    fn accept_handoff_with_limits(&mut self, packet:&[u8], seal:&LogicalMadiSeal, limits:StandardResourceLimitsV1) -> Result<(),String> {
        if self.executed || self.pending.is_some() || self.handed_off || self.state!=self.prepared || !seal.matches_packet(packet) {
            return Err("E_MODEL_WORK_SLICE_ARCHIVE: 보호본 또는 새 실행의 부모 상태가 다릅니다".into());
        }
        let binding=ModelArchiveBinding::new(&self.source,&self.path,limits)?;
        let resume=ModelResumePacket::decode_authenticated(packet,&binding)?;
        self.begin_execution_with_resume(Some(limits),Some(resume));
        Ok(())
    }
    pub(crate) fn poll(&mut self)->Result<bool,String> {
        if self.handed_off {return Err("E_WORK_SLICE_HANDED_OFF: 모형 실행조각을 이미 넘겼습니다".into());}
        if self.executed {return Err("E_MODEL_ONESHOT_COMPLETED: 모형 실험은 완료됐습니다. 새 실험은 명시적으로 다시 시작하세요".into());}
        if self.pending.is_none() {self.begin_execution(None);}
        let mut context=Context::from_waker(Waker::noop());
        let polled=self.pending.as_mut().expect("started model execution").as_mut().poll(&mut context);
        let Poll::Ready(result)=polled else {return Ok(false);};
        self.pending=None;
        self.archive.borrow_mut().take();
        let summary=result?;
        let state=summary.get("engine_state").filter(|s|s.is_object())
            .ok_or("E_MODEL_STATE_PROJECTION: 공통 모형 실행 상태가 없습니다")?.clone();
        self.commit_candidate(state)?;
        Ok(true)
    }
    pub(crate) fn step(&mut self)->Result<(),String> {
        while !self.poll()? {}
        Ok(())
    }

    fn commit_candidate(&mut self, state: Value) -> Result<(), String> {
        let execution = &state["model_execution"];
        if !execution["time_execution"].is_null() {
            let verified = super::verify_execution_report(execution);
            if verified["ok"] != true || verified["post_state_hash"] != state["state_hash"] {
                return Err(format!("E_MODEL_TIME_COMMIT_REJECTED: {verified}"));
            }
        }
        self.state = state;
        self.executed = true;
        Ok(())
    }
}
#[cfg(test)]mod tests {
    use super::*;
    use crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY;
    const SOURCE:&str=include_str!("../../tests/fixtures/model_vm_source_r1/용수철_관계.또니");
    #[test]fn prepare_and_reset_do_not_execute_model(){
        let mut s=ModelSourceSession::prepare(SOURCE,"용수철.또니",SupportedSourceProfile::V1CoreV25).unwrap();
        assert!(s.state()["model_execution"].is_null());assert_eq!(s.state()["tick_id"],0);
        s.reset();assert!(s.state()["output_rows"].as_array().unwrap().is_empty());
    }
    #[test]fn explicit_step_equals_same_shared_summary(){
        let mut s=ModelSourceSession::prepare(SOURCE,"용수철.또니",SupportedSourceProfile::V1CoreV25).unwrap();
        let expected=crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(SOURCE,"용수철.또니",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY)).unwrap();
        s.step().unwrap();assert_eq!(s.state(),&expected["engine_state"]);
        let rows=s.state()["public_observation_table_projection"]["tables"][0]["rows"].as_array().unwrap();assert_eq!(rows.len(),1);
        let values=rows[0]["cells"].as_array().unwrap().iter().map(|c|c["value_canon"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!(values,vec!["-1@m","4@kg/s^2","1@kg","4@kg*m/s^2","4@m/s^2"]);
    }
    #[test]fn completed_session_needs_explicit_restart(){
        let mut s=ModelSourceSession::prepare(SOURCE,"용수철.또니",SupportedSourceProfile::V1CoreV25).unwrap();s.step().unwrap();let prior=s.state().clone();
        assert!(s.step().unwrap_err().contains("E_MODEL_ONESHOT_COMPLETED"));assert_eq!(s.state(),&prior);
        s.reset();assert_eq!(s.state()["tick_id"],0);s.step().unwrap();assert_eq!(s.state(),&prior);
    }
    #[test]fn failed_model_never_commits_a_result(){
        let zero=SOURCE.replace("질량: 1@kg","질량: 0@kg");assert_ne!(zero,SOURCE);
        let mut s=ModelSourceSession::prepare(&zero,"영질량.또니",SupportedSourceProfile::V1CoreV25).unwrap();let prior=s.state().clone();
        assert!(s.step().is_err());assert_eq!(s.state(),&prior);
    }
    #[test]
    fn one_spring_step_publishes_state_and_samples_together() {
        let source = include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니");
        let source = source
            .replace("0.015625@s", "0.25@s")
            .replace("0.125@s", "0.25@s")
            .replace("끝=4@s", "끝=0.25@s");
        let mut session = ModelSourceSession::prepare(
            &source, "spring.ddn", SupportedSourceProfile::V1CoreV25
        ).unwrap();
        let before = session.state().clone();
        let mut committed = crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
            &source, "spring.ddn", Some(1), Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY)
        ).unwrap()["engine_state"].clone();
        assert_eq!(committed["model_execution"]["time_execution"]["steps"], "1");
        let samples = committed["model_execution"]["committed_state"]["temporal_samples"].as_array_mut().unwrap();
        assert_eq!(samples.len(), 2);
        samples.pop();
        assert!(session.commit_candidate(committed).unwrap_err().contains("E_MODEL_TIME_COMMIT_REJECTED"));
        assert_eq!(session.state(), &before);
        assert!(!session.executed);

        session.step().unwrap();
        let state = session.state();
        let execution = &state["model_execution"];
        assert_ne!(state["state_hash"], before["state_hash"]);
        assert_eq!(state["state_hash"], execution["post_state_hash"]);
        assert_eq!(execution["committed_state"]["temporal_samples"].as_array().unwrap().len(), 2);
    }
    #[test]
    fn model_poll_yields_before_commit_and_resumes_both_verified_passes() {
        let source = include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("끝=4@s", "끝=0.25@s")
            .replace("}.", "    5마디마다 { 위치 <- 2@m. }.\n}.");
        let limits = StandardResourceLimitsV1 { slice_solver_evaluations: 8, ..StandardResourceLimitsV1::CANDIDATE };
        let expected = super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
            &source, "spring.ddn", None, Some(limits),
        )).unwrap();
        let mut session = ModelSourceSession::prepare(&source,"spring.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let parent = session.state().clone();
        session.begin_execution(Some(limits));
        let mut pauses = 0;
        while !session.poll().unwrap() {
            pauses += 1;
            assert_eq!(session.state(), &parent);
            assert!(pauses <= 16);
        }
        assert_eq!(pauses, 16);
        assert_eq!(session.state(), &expected["engine_state"]);
        assert_eq!(session.state()["model_execution"]["work_cost_receipt"]["counters"]["solver_evaluations"], 128);
        let whole = crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
            &source,"spring.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
        ).unwrap();
        assert_eq!(session.state()["state_hash"], whole["state_hash"]);
        let mut sliced_counters=session.state()["model_execution"]["work_cost_receipt"]["counters"].clone();
        let mut whole_counters=whole["work_cost_receipt"]["counters"].clone();
        // Different limit digits change the canonical artifact's receipt length.
        // Under identical limits the entire response already matched above.
        sliced_counters.as_object_mut().unwrap().remove("result_artifact_bytes");
        whole_counters.as_object_mut().unwrap().remove("result_artifact_bytes");
        assert_eq!(sliced_counters,whole_counters);
        session.reset();
        session.begin_execution(Some(limits));
        assert!(!session.poll().unwrap());
        session.reset();
        assert!(session.pending.is_none());
        assert_eq!(session.state(), &parent);
        session.step().unwrap();
        assert_eq!(session.state(), &whole["engine_state"]);
    }

    #[test]
    fn model_examples_resume_at_each_solver_step_without_publishing_a_partial_state() {
        let spring = include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("끝=4@s", "끝=0.25@s");
        for source in [
            include_str!("../../tests/fixtures/model_time_r1/떨어지는물체.또니"),
            include_str!("../../tests/fixtures/model_time_r1/식는물.또니"),
            spring.as_str(),
        ] {
            let start = || {
                ModelSourceSession::prepare(source, "model.ddn", SupportedSourceProfile::V1CoreV25)
                    .unwrap()
            };
            let mut whole = start();
            whole.step().unwrap();

            let limits = StandardResourceLimitsV1 {
                slice_solver_evaluations: 4,
                ..StandardResourceLimitsV1::CANDIDATE
            };
            let mut running = start();
            let parent = running.state().clone();
            running.begin_execution(Some(limits));
            let mut pauses = 0;
            while !running.poll().unwrap() {
                pauses += 1;
                assert!(pauses <= 16);
                assert_eq!(running.state(), &parent);
                let (packet, seal) = running.hand_off().unwrap();
                let mut next = start();
                next.accept_handoff_with_limits(&packet, &seal, limits).unwrap();
                assert_eq!(next.state(), &parent);
                running = next;
            }
            assert!(pauses > 0);
            assert_eq!(running.state(), whole.state());
            assert!(running.step().unwrap_err().contains("E_MODEL_ONESHOT_COMPLETED"));
            assert_eq!(running.state(), whole.state());
        }
    }

    #[test]
    fn protected_model_packet_reopens_fresh_owner_at_every_solver_pause() {
        let source=include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("끝=4@s","끝=0.25@s")
            .replace("}.", "    5마디마다 { 위치 <- 2@m. }.\n}.");
        let limits=StandardResourceLimitsV1{slice_solver_evaluations:8,..StandardResourceLimitsV1::CANDIDATE};
        let expected=super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
            &source,"spring.ddn",None,Some(limits),
        )).unwrap();
        let start=||ModelSourceSession::prepare(&source,"spring.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut current=start();let parent=current.state().clone();
        current.begin_execution(Some(limits));let mut pauses=0;
        while !current.poll().unwrap(){
            pauses+=1;assert!(pauses<=16);assert_eq!(current.state(),&parent);
            let (packet,seal)=current.hand_off().unwrap();
            assert!(current.poll().unwrap_err().contains("E_WORK_SLICE_HANDED_OFF"));
            let mut next=start();
            let mut altered=packet.clone();altered[0]^=1;
            assert!(next.accept_handoff_with_limits(&altered,&seal,limits).is_err());
            assert!(next.accept_handoff_with_limits(&packet,&seal,StandardResourceLimitsV1::CANDIDATE).is_err());
            let mut different=ModelSourceSession::prepare(&source,"different.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
            assert!(different.accept_handoff_with_limits(&packet,&seal,limits).is_err());
            assert_eq!(next.state(),&parent);
            next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();
            assert!(next.accept_handoff_with_limits(&packet,&seal,limits).is_err());
            current=next;
        }
        assert_eq!(pauses,16);
        assert_eq!(current.state(),&expected["engine_state"]);
    }

    #[test]
    fn exact_model_protected_prefix_reopens_both_passes() {
        let limits = StandardResourceLimitsV1 { slice_solver_evaluations: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let start = || ModelSourceSession::prepare(SOURCE, "exact.ddn", SupportedSourceProfile::V1CoreV25).unwrap();
        let expected = super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
            SOURCE, "exact.ddn", None, Some(limits),
        )).unwrap();
        let mut local = start();
        let parent = local.state().clone();
        local.begin_execution(Some(limits));
        let mut local_pauses = 0;
        while !local.poll().unwrap() {
            local_pauses += 1;
            assert!(local_pauses <= 4);
            assert_eq!(local.state(), &parent);
        }
        assert_eq!(local_pauses, 4);
        assert_eq!(local.state(), &expected["engine_state"]);

        let mut current = start();
        current.begin_execution(Some(limits));
        let mut pauses = 0;
        while !current.poll().unwrap() {
            pauses += 1;
            assert!(pauses <= 4);
            assert_eq!(current.state(), &parent);
            let (packet, seal) = current.hand_off().unwrap();
            assert!(current.poll().unwrap_err().contains("E_WORK_SLICE_HANDED_OFF"));
            let mut next = start();
            let mut altered = packet.clone();
            altered[0] ^= 1;
            assert!(next.accept_handoff_with_limits(&altered, &seal, limits).is_err());
            assert!(next.accept_handoff_with_limits(&packet, &seal, StandardResourceLimitsV1::CANDIDATE).is_err());
            let mut wrong = ModelSourceSession::prepare(SOURCE, "other.ddn", SupportedSourceProfile::V1CoreV25).unwrap();
            assert!(wrong.accept_handoff_with_limits(&packet, &seal, limits).is_err());
            next.accept_handoff_with_limits(&packet, &seal, limits).unwrap();
            assert!(next.accept_handoff_with_limits(&packet, &seal, limits).is_err());
            current = next;
        }
        assert_eq!(pauses, 4);
        assert_eq!(current.state(), &expected["engine_state"]);
        let whole = crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
            SOURCE, "exact.ddn", Some(1), Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
        ).unwrap();
        assert_eq!(current.state()["state_hash"], whole["state_hash"]);
        assert_eq!(current.state()["public_observation_trace_hash"], whole["public_observation_trace_hash"]);
        let mut sliced = current.state()["model_execution"]["work_cost_receipt"]["counters"].clone();
        let mut unsliced = whole["work_cost_receipt"]["counters"].clone();
        sliced.as_object_mut().unwrap().remove("result_artifact_bytes");
        unsliced.as_object_mut().unwrap().remove("result_artifact_bytes");
        assert_eq!(sliced, unsliced);
    }

    #[test]
    fn exact_model_failure_after_a_protected_prefix_preserves_parent() {
        let source = SOURCE.replace("질량: 1@kg", "질량: 0@kg");
        let limits = StandardResourceLimitsV1 { slice_solver_evaluations: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let start = || ModelSourceSession::prepare(&source, "exact.ddn", SupportedSourceProfile::V1CoreV25).unwrap();
        let mut local = start();
        let parent = local.state().clone();
        local.begin_execution(Some(limits));
        assert!(!local.poll().unwrap());
        let expected = local.poll().unwrap_err();
        assert!(expected.contains("E_MODEL_DIVISION_BY_ZERO_CANDIDATE"));
        assert_eq!(local.state(), &parent);
        let mut first = start();
        first.begin_execution(Some(limits));
        assert!(!first.poll().unwrap());
        let (packet, seal) = first.hand_off().unwrap();
        let mut next = start();
        next.accept_handoff_with_limits(&packet, &seal, limits).unwrap();
        assert_eq!(next.poll().unwrap_err(), expected);
        assert_eq!(next.state(), &parent);
    }

    const PREPARATION_SOURCE:&str=r#"입력자료 := 3 / 2.
배수자료 := 입력자료 * 2.
관계계산 := 모형 {
입력값:나눔수 :: (들임, 내줌).
고정값:나눔수 :: (들임, 처음::고정=배수자료, 처음받음, 내줌).
결과값:나눔수 :: (그자리, 내줌).
결과값::구함.
결과값 =:= 입력값 * 고정값.
}.
계산 := (대상=관계계산, 들임=(입력값: 입력자료), 처음=(고정값: 4), 내줌=(결과값, 고정값)) 풀기.
(결과: 계산.결과값) 내보임.
"#;

    #[test]
    fn negative_integers_reopen_at_every_pause() {
        let source="장부 := 모형 {\n가진물:바른수 :: (들임, 내줌).\n빚:바른수@m :: (들임, 처음::고정=0@m - 2@m, 처음받음, 내줌).\n차이값:바른수 :: (그자리, 내줌).\n차이값::구함.\n차이값 =:= 가진물 - 8.\n}.\n답 := (대상=장부, 들임=(가진물: -7), 처음=(빚: -3@m), 내줌=(차이값, 가진물, 빚)) 풀기.\n(차이: 답.차이값) 내보임.\n";
        let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let whole=crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
            source,"negative.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
        ).unwrap();
        let start=||ModelSourceSession::prepare(source,"negative.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut current=start();current.begin_execution(Some(limits));
        let mut phases=std::collections::BTreeSet::new();let mut pauses=0;
        while !current.poll().unwrap(){
            pauses+=1;assert!(pauses<=128);
            let (packet,seal)=current.hand_off().unwrap();let wire:Value=serde_json::from_slice(&packet).unwrap();
            phases.insert(wire["phase"].as_str().unwrap().to_string());
            let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
        }
        assert!(phases.contains("Preparation")&&phases.contains("Solver"),"{phases:?}");
        assert_eq!(current.state()["state_hash"],whole["state_hash"]);
        assert_eq!(current.state()["public_observation_trace_hash"],whole["public_observation_trace_hash"]);
        let fields=&current.state()["model_execution"]["result_pack"]["ordered_fields"];
        assert_eq!([&fields[0]["value_canon"],&fields[1]["value_canon"],&fields[2]["value_canon"]],["-15","-7","-3@m"],"{fields}");
    }

    #[test]
    fn exact_preparation_prefix_reopens_all_source_ordered_stages() {
        let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let expected=super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
            PREPARATION_SOURCE,"exact-preparation.ddn",None,Some(limits),
        )).unwrap();
        let whole=crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
            PREPARATION_SOURCE,"exact-preparation.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
        ).unwrap();
        let start=||ModelSourceSession::prepare(PREPARATION_SOURCE,"exact-preparation.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut current=start();let parent=current.state().clone();current.begin_execution(Some(limits));
        let mut pauses=0;let mut stages=std::collections::BTreeSet::new();let mut passes=std::collections::BTreeSet::new();
        while !current.poll().unwrap(){
            pauses+=1;assert!(pauses<=128);assert_eq!(current.state(),&parent);
            let (packet,seal)=current.hand_off().unwrap();let wire:Value=serde_json::from_slice(&packet).unwrap();
            if wire["phase"]=="Preparation" {
                stages.insert(wire["preparation"]["cursor"]["stage"].as_str().unwrap().to_string());
                passes.insert(wire["pass"].as_u64().unwrap());
            }
            assert!(current.poll().unwrap_err().contains("E_WORK_SLICE_HANDED_OFF"));
            let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
        }
        assert_eq!(stages,["Complete","Fixed","Inputs","Overrides","Prelude","Required"].into_iter().map(str::to_string).collect());
        assert_eq!(passes,[0,1].into_iter().collect());
        assert_eq!(current.state(),&expected["engine_state"]);
        assert_eq!(current.state()["state_hash"],whole["state_hash"]);
        assert_eq!(current.state()["public_observation_trace_hash"],whole["public_observation_trace_hash"]);
        let mut sliced=current.state()["model_execution"]["work_cost_receipt"]["counters"].clone();
        let mut unsliced=whole["work_cost_receipt"]["counters"].clone();
        sliced.as_object_mut().unwrap().remove("result_artifact_bytes");unsliced.as_object_mut().unwrap().remove("result_artifact_bytes");
        assert_eq!(sliced,unsliced);
    }

    #[test]
    fn verification_passes_share_the_same_execution_slice() {
        let time = time_preparation_source();
        for (source, path) in [(PREPARATION_SOURCE, "exact-combined.ddn"), (time.as_str(), "time-combined.ddn")] {
            let whole = crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
                source, path, Some(1), Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
            ).unwrap();
            let work = whole["work_cost_receipt"]["counters"]["work_cost"].as_u64().unwrap();
            let bound = work * 3 / 4;
            let limits = StandardResourceLimitsV1 { slice_work_cost: bound, ..StandardResourceLimitsV1::CANDIDATE };
            let expected = super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
                source, path, None, Some(limits),
            )).unwrap();
            let start = || ModelSourceSession::prepare(source, path, SupportedSourceProfile::V1CoreV25).unwrap();
            let mut current = start();
            let parent = current.state().clone();
            current.begin_execution(Some(limits));
            assert!(!current.poll().unwrap(), "{path}: combined work must pause");
            assert_eq!(current.state(), &parent);
            let (packet, seal) = current.hand_off().unwrap();
            let wire: Value = serde_json::from_slice(&packet).unwrap();
            assert_eq!(wire["pass"], 1);
            let first_work = wire["first_report"]["work_cost_receipt"]["counters"]["work_cost"].as_u64().unwrap();
            assert!(first_work < bound && work - first_work < bound);
            let mut next = start();
            next.accept_handoff_with_limits(&packet, &seal, limits).unwrap();
            assert!(next.poll().unwrap(), "{path}: only one pause is required");
            assert_eq!(next.state(), &expected["engine_state"]);
            assert_eq!(next.state()["state_hash"], whole["state_hash"]);
            assert_eq!(next.state()["public_observation_trace_hash"], whole["public_observation_trace_hash"]);
            let mut sliced = next.state()["model_execution"]["work_cost_receipt"]["counters"].clone();
            let mut unsliced = whole["work_cost_receipt"]["counters"].clone();
            sliced.as_object_mut().unwrap().remove("result_artifact_bytes");
            unsliced.as_object_mut().unwrap().remove("result_artifact_bytes");
            assert_eq!(sliced, unsliced);
        }
    }

    #[test]
    fn exact_preparation_failure_reopens_without_losing_parent() {
        let source=PREPARATION_SOURCE.replace("입력자료 * 2","입력자료 / 0");
        let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let start=||ModelSourceSession::prepare(&source,"exact-preparation-failure.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut local=start();let parent=local.state().clone();local.begin_execution(Some(limits));
        let expected=local.step().unwrap_err();assert!(expected.contains("E_MODEL_DIVISION_BY_ZERO_CANDIDATE"));
        let mut current=start();current.begin_execution(Some(limits));let mut completed_prelude=false;
        let error=loop{match current.poll(){
            Ok(false)=>{
                assert_eq!(current.state(),&parent);let (packet,seal)=current.hand_off().unwrap();
                let wire:Value=serde_json::from_slice(&packet).unwrap();assert_eq!(wire["phase"],"Preparation");
                completed_prelude|=wire["preparation"]["quantities"].get("입력자료").is_some();
                let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
            }
            Err(error)=>break error,
            Ok(true)=>panic!("failed preparation committed"),
        }};
        assert!(completed_prelude);assert_eq!(error,expected);assert_eq!(current.state(),&parent);
    }

    #[test]
    fn exact_projection_reopens_result_and_observation_prefixes() {
        let zero="단순 := 모형 { 값:나눔수 :: (들임, 내줌). }.\n결과 := (대상=단순, 들임=(값: 1), 내줌=(값)) 풀기.\n(값: 결과.값) 내보임.\n";
        for source in [SOURCE,zero] {
            let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
            let whole=crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
                source,"exact-output.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
            ).unwrap();
            let expected=super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
                source,"exact-output.ddn",None,Some(limits),
            )).unwrap();
            let start=||ModelSourceSession::prepare(source,"exact-output.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
            let mut current=start();let parent=current.state().clone();current.begin_execution(Some(limits));
            let mut pauses=0;let mut result_prefixes=0;let mut observation_prefixes=0;
            while !current.poll().unwrap(){
                pauses+=1;assert!(pauses<=64);assert_eq!(current.state(),&parent);
                let (packet,seal)=current.hand_off().unwrap();
                let wire:Value=serde_json::from_slice(&packet).unwrap();
                let checkpoint:Value=serde_json::from_slice(&serde_json::from_value::<Vec<u8>>(wire["checkpoint"].clone()).unwrap()).unwrap();
                let projection=&checkpoint["projection"];
                if !projection.is_null(){
                    if projection["fields"].as_array().is_some_and(|fields|!fields.is_empty()){result_prefixes+=1;}
                    if projection["observations"].as_array().is_some_and(|cells|!cells.is_empty()){observation_prefixes+=1;}
                }
                assert!(current.poll().unwrap_err().contains("E_WORK_SLICE_HANDED_OFF"));
                let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
            }
            assert!(result_prefixes>0 && observation_prefixes>0);
            assert_eq!(current.state(),&expected["engine_state"]);
            assert_eq!(current.state()["state_hash"],whole["state_hash"]);
            assert_eq!(current.state()["public_observation_trace_hash"],whole["public_observation_trace_hash"]);
            let mut sliced=current.state()["model_execution"]["work_cost_receipt"]["counters"].clone();
            let mut unsliced=whole["work_cost_receipt"]["counters"].clone();
            sliced.as_object_mut().unwrap().remove("result_artifact_bytes");
            unsliced.as_object_mut().unwrap().remove("result_artifact_bytes");
            assert_eq!(sliced,unsliced);
        }
    }

    #[test]
    fn exact_projection_failure_after_protected_prefix_preserves_parent() {
        let source=SOURCE.replace("계산.가속도","계산.누락");
        assert_ne!(source,SOURCE);
        let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let start=||ModelSourceSession::prepare(&source,"exact-output-failure.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut local=start();let parent=local.state().clone();local.begin_execution(Some(limits));
        let expected=local.step().unwrap_err();assert!(expected.contains("E_MODEL_VIEW_OUTPUT_UNAVAILABLE_CANDIDATE"));assert_eq!(local.state(),&parent);
        let mut current=start();current.begin_execution(Some(limits));let mut pauses=0;let mut observed_prefix=false;
        let error=loop{
            match current.poll(){
                Ok(false)=>{
                    pauses+=1;assert!(pauses<=64);assert_eq!(current.state(),&parent);
                    let (packet,seal)=current.hand_off().unwrap();let wire:Value=serde_json::from_slice(&packet).unwrap();
                    let checkpoint:Value=serde_json::from_slice(&serde_json::from_value::<Vec<u8>>(wire["checkpoint"].clone()).unwrap()).unwrap();
                    observed_prefix|=checkpoint["projection"]["observations"].as_array().is_some_and(|cells|!cells.is_empty());
                    let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
                }
                Err(error)=>break error,
                Ok(true)=>panic!("invalid view committed"),
            }
        };
        assert!(observed_prefix);assert_eq!(error,expected);assert_eq!(current.state(),&parent);
    }

    fn time_preparation_source()->String {
        let source=include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("처음::고정=1@m","처음::고정=첫자료").replace("질량: 1@kg","질량: 질량자료")
            .replace("푸는법=고정시간방법,","처음=(위치: 2@m),\n    푸는법=고정시간방법,")
            .replace("내줌간격: 0.125@s","내줌간격: 0.015625@s").replace("끝=4@s","끝=0.015625@s");
        format!("첫자료 := 1@m.\n질량자료 := 1@kg.\n{source}")
    }

    /// Source data may share a name with the model's own value. `처음=(ㅅ: ㅅ)`
    /// starts from the data, and a run reopened at every pause agrees.
    #[test]
    fn source_data_sharing_a_model_name_reopens_and_supplies_the_initial_value() {
        let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let time="ㅅ := 5.\n셈 := 모형 {\n 시간:셈수@s :: (축, 처음::고정=0@s, 내줌).\n ㅅ:셈수 :: (이어감, 처음::고정=0, 처음받음, 내줌).\n ㅅ' =:= 1/1@s.\n}.\n방법값 := (방식: #고정RK4, 간격: 0.25@s, 내줌간격: 1@s).\n결과 := (대상=셈, 처음=(ㅅ: ㅅ), 푸는법=방법값, 내줌=(시간, ㅅ), 끝=1@s) 풀기.\n(ㅅ: 결과.ㅅ) 내보임.\n";
        let exact="ㄱ := 5.\n셈 := 모형 {\n ㄱ:나눔수 :: (들임, 내줌).\n ㄴ:나눔수 :: (그자리, 내줌).\n ㄴ::구함.\n ㄴ =:= ㄱ * 2.\n}.\n방법값 := (방식: #정밀).\n결과 := (대상=셈, 들임=(ㄱ: ㄱ + 1), 푸는법=방법값, 내줌=(ㄴ)) 풀기.\n(ㄴ: 결과.ㄴ) 내보임.\n";
        for (source,answers) in [(time,&["5","6"][..]),(exact,&["12"][..])] {
            let whole=crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(source,"same-name.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY)).unwrap();
            let seen=whole["model_execution"]["public_observations"].as_array().unwrap().iter().map(|seen|seen["value_canon"].as_str().unwrap()).collect::<Vec<_>>();
            assert_eq!(seen,answers);
            let start=||ModelSourceSession::prepare(source,"same-name.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
            let mut current=start();current.begin_execution(Some(limits));let mut kept_apart=false;let mut pauses=0;
            while !current.poll().unwrap(){
                pauses+=1;assert!(pauses<=256);
                let (packet,seal)=current.hand_off().unwrap();kept_apart|=std::str::from_utf8(&packet).unwrap().contains("자료::");
                let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
            }
            assert!(kept_apart);assert_eq!(current.state()["state_hash"],whole["state_hash"]);
            assert_eq!(current.state()["public_observation_trace_hash"],whole["public_observation_trace_hash"]);
        }
    }

    #[test]
    fn time_preparation_reopens_exact_and_admitted_values_before_solver() {
        let source=time_preparation_source();let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let expected=super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(&source,"time-preparation.ddn",None,Some(limits))).unwrap();
        let whole=crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(&source,"time-preparation.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY)).unwrap();
        let start=||ModelSourceSession::prepare(&source,"time-preparation.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut current=start();let parent=current.state().clone();current.begin_execution(Some(limits));
        let mut pauses=0;let mut stages=std::collections::BTreeSet::new();let mut passes=std::collections::BTreeSet::new();let mut prepared_solver=false;
        while !current.poll().unwrap(){
            pauses+=1;assert!(pauses<=128);assert_eq!(current.state(),&parent);
            let (packet,seal)=current.hand_off().unwrap();let wire:Value=serde_json::from_slice(&packet).unwrap();
            if wire["phase"]=="Preparation"{
                stages.insert(wire["preparation"]["cursor"]["stage"].as_str().unwrap().to_string());passes.insert(wire["pass"].as_u64().unwrap());
            }else{
                assert_eq!(wire["preparation"]["cursor"]["stage"],"Complete");assert!(wire["preparation"]["time_grid"].is_object());
                assert!(wire["preparation"]["time_base"].as_object().is_some_and(|v|v.len()==5));prepared_solver=true;
            }
            assert!(current.poll().unwrap_err().contains("E_WORK_SLICE_HANDED_OFF"));
            let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
        }
        assert_eq!(stages,["Admit","Complete","Fixed","Inputs","Overrides","Prelude"].into_iter().map(str::to_string).collect());
        assert_eq!(passes,[0,1].into_iter().collect());assert!(prepared_solver);
        assert_eq!(current.state(),&expected["engine_state"]);assert_eq!(current.state()["state_hash"],whole["state_hash"]);assert_eq!(current.state()["public_observation_trace_hash"],whole["public_observation_trace_hash"]);
        let mut sliced=current.state()["model_execution"]["work_cost_receipt"]["counters"].clone();let mut unsliced=whole["work_cost_receipt"]["counters"].clone();
        sliced.as_object_mut().unwrap().remove("result_artifact_bytes");unsliced.as_object_mut().unwrap().remove("result_artifact_bytes");assert_eq!(sliced,unsliced);
    }

    #[test]
    fn time_preparation_failure_after_protected_prefix_preserves_parent() {
        let source=time_preparation_source().replace("질량자료 := 1@kg.","질량자료 := 첫자료 / 0.");let limits=StandardResourceLimitsV1{slice_work_cost:1,..StandardResourceLimitsV1::CANDIDATE};
        let start=||ModelSourceSession::prepare(&source,"time-preparation-failure.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut local=start();let parent=local.state().clone();local.begin_execution(Some(limits));let expected=local.step().unwrap_err();assert!(expected.contains("E_MODEL_DIVISION_BY_ZERO_CANDIDATE"));
        let mut current=start();current.begin_execution(Some(limits));let mut prefix=false;let mut pauses=0;
        let error=loop { match current.poll(){
            Ok(false)=>{
                pauses+=1;assert!(pauses<=16);assert_eq!(current.state(),&parent);let (packet,seal)=current.hand_off().unwrap();
                let wire:Value=serde_json::from_slice(&packet).unwrap();assert_eq!(wire["phase"],"Preparation");prefix|=wire["preparation"]["quantities"].get("첫자료").is_some();
                let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
            }
            Err(error)=>break error,
            Ok(true)=>panic!("invalid time preparation committed"),
        }};
        assert!(prefix);assert_eq!(error,expected);assert_eq!(current.state(),&parent);
    }

    #[test]
    fn time_projection_reopens_environment_and_result_prefixes() {
        let source = include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("내줌간격: 0.125@s", "내줌간격: 0.015625@s")
            .replace("끝=4@s", "끝=0.0625@s");
        for (source, limit) in [(source.clone(), 200), (source.replace("끝=0.0625@s", "끝=0@s"), 20)] {
            let limits = StandardResourceLimitsV1 { slice_work_cost: limit, ..StandardResourceLimitsV1::CANDIDATE };
            let expected = super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
                &source,"projection.ddn",None,Some(limits),
            )).unwrap();
            let whole = crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
                &source,"projection.ddn",Some(1),Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY),
            ).unwrap();
            let start = || ModelSourceSession::prepare(&source,"projection.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
            let mut current = start();
            let parent = current.state().clone();
            current.begin_execution(Some(limits));
            let mut pauses = 0;
            let mut environment_pauses = 0;
            let mut result_pauses = 0;
            while !current.poll().unwrap() {
                pauses += 1;
                assert!(pauses <= 64);
                assert_eq!(current.state(),&parent);
                let (packet,seal) = current.hand_off().unwrap();
                let wire:Value = serde_json::from_slice(&packet).unwrap();
                let checkpoint:Value = serde_json::from_value::<Vec<u8>>(wire["checkpoint"].clone())
                    .ok().and_then(|bytes|serde_json::from_slice(&bytes).ok()).unwrap();
                let projected = &checkpoint["projection"];
                if !projected.is_null() {
                    if projected["result_pack"].is_null() {environment_pauses+=1;}
                    if projected["samples"].as_array().is_some_and(|rows|!rows.is_empty()) {result_pauses+=1;}
                }
                assert!(current.poll().unwrap_err().contains("E_WORK_SLICE_HANDED_OFF"));
                let mut next = start();
                next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();
                current=next;
            }
            assert!(environment_pauses > 0, "environment prefix must actually pause");
            assert!(result_pauses > 0, "projected result prefix must actually pause");
            assert_eq!(current.state(),&expected["engine_state"]);
            assert_eq!(current.state()["state_hash"],whole["state_hash"]);
            assert_eq!(current.state()["public_observation_trace_hash"],whole["public_observation_trace_hash"]);
            let mut sliced=current.state()["model_execution"]["work_cost_receipt"]["counters"].clone();
            let mut unsliced=whole["work_cost_receipt"]["counters"].clone();
            sliced.as_object_mut().unwrap().remove("result_artifact_bytes");
            unsliced.as_object_mut().unwrap().remove("result_artifact_bytes");
            assert_eq!(sliced,unsliced);
        }
    }

    #[test]
    fn time_projection_failure_after_protected_prefix_keeps_parent() {
        let source=include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("끝=4@s","끝=0@s")
            .replace("위치: 실험결과.위치","위치: 실험결과.누락");
        let limits=StandardResourceLimitsV1 {slice_work_cost:20,..StandardResourceLimitsV1::CANDIDATE};
        let start=||ModelSourceSession::prepare(&source,"projection-failure.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let mut local=start();let parent=local.state().clone();local.begin_execution(Some(limits));
        assert!(!local.poll().unwrap());
        let expected=local.step().unwrap_err();
        assert!(expected.contains("E_MODEL_VIEW_OUTPUT_UNAVAILABLE_CANDIDATE"));
        assert_eq!(local.state(),&parent);
        let mut current=start();current.begin_execution(Some(limits));let mut pauses=0;
        let error=loop {
            match current.poll() {
                Ok(false)=>{
                    pauses+=1;assert!(pauses<=16);assert_eq!(current.state(),&parent);
                    let (packet,seal)=current.hand_off().unwrap();
                    let mut next=start();next.accept_handoff_with_limits(&packet,&seal,limits).unwrap();current=next;
                }
                Err(error)=>break error,
                Ok(true)=>panic!("invalid view committed"),
            }
        };
        assert!(pauses>=2);assert_eq!(error,expected);assert_eq!(current.state(),&parent);
    }

    #[test]
    fn model_result_artifact_limit_does_not_publish_a_partial_result() {
        let mut session=ModelSourceSession::prepare(SOURCE,"모형.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let parent=session.state().clone();
        session.begin_execution(Some(StandardResourceLimitsV1 {
            result_artifact_bytes:128, ..StandardResourceLimitsV1::CANDIDATE
        }));
        let failure=session.poll().unwrap_err();
        assert!(failure.contains("E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE"));
        assert!(failure.contains("result_artifact_bytes"));
        assert_eq!(session.state(),&parent);
        assert!(session.pending.is_none());
    }

    #[test]
    fn model_poll_failure_after_a_pause_preserves_parent() {
        let source = include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("끝=4@s", "끝=0.25@s")
            .replace("}.", "    1마디마다 { 위치 <- 2@m. }.\n    2마디마다 { 위치 <- 3@m. }.\n}.");
        let limits = StandardResourceLimitsV1 { slice_solver_evaluations: 4, ..StandardResourceLimitsV1::CANDIDATE };
        let expected = super::super::finish_model_future(crate::runtime_surface::model_run_summary_async(
            &source,"spring.ddn",None,Some(limits),
        )).unwrap_err().to_json_value().to_string();
        let mut session = ModelSourceSession::prepare(&source,"spring.ddn",SupportedSourceProfile::V1CoreV25).unwrap();
        let parent = session.state().clone();
        session.begin_execution(Some(limits));
        assert!(!session.poll().unwrap());
        assert_eq!(session.state(), &parent);
        let error=session.poll().unwrap_err();
        assert_eq!(error, expected);
        assert!(error.contains("E_MODEL_EVENT_RESET_CONFLICT_CANDIDATE"));
        assert_eq!(session.state(), &parent);
        assert!(session.pending.is_none());
    }

    #[test]fn profile_and_invalid_source_are_not_rewritten(){
        assert!(ModelSourceSession::prepare(SOURCE,"용수철.또니",SupportedSourceProfile::V1CoreV25JaBaseR1).is_err());
        assert!(ModelSourceSession::prepare("1 보여주기.","값.또니",SupportedSourceProfile::V1CoreV25).is_err());
        assert!(ModelSourceSession::prepare(&SOURCE.replace(":= 모형","= 모형"),"변형.또니",SupportedSourceProfile::V1CoreV25).is_err());
    }
}
