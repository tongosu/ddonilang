use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use blake3::hash as blake3_hash;
use ddonirang_core::platform::{
    DetNuri, InputSnapshot, InputSource, Patch, PatchOp, ResourceValue,
};
use ddonirang_core::{
    ExternalBoundaryFailure, ExternalBoundaryRequest, ExternalBoundaryResult, Fixed64, Nuri,
    ProcessLocalCapabilityStore, ResourceHandle, SealedBoundaryProvider, SealedExecutionLedger,
    SeulgiIntent, SeulgiPacket,
};
use ddonirang_lang::runtime::Value;
use ddonirang_lang::{ExecutionModeDecision, ParseMode};
use serde_json::{json, Map, Value as JsonValue};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::canon;

/// Whole authored source adapter for the existing M6 explicit recheck callback.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_math_notebook_observe_project(artifact: &str) -> Result<String, JsValue> {
    crate::math_notebook::observe_uniform_motion_project(artifact)
        .map_err(|message| JsValue::from_str(&message))
}

/// Explicit project model observer; no fallback or proof admission.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_math_notebook_observe_project_model(artifact: &str, model_kind: &str) -> Result<String, JsValue> {
    crate::math_notebook::observe_project_model(artifact,model_kind)
        .map_err(|message| JsValue::from_str(&message))
}

/// Same original-source observation producer used by Native. Not Proof.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_math_notebook_observe(source: &str, path: &str) -> Result<String, JsValue> {
    crate::math_notebook::observe_uniform_motion(source, path)
        .map_err(|message| JsValue::from_str(&message))
}
use crate::completion;
use crate::corpus_csv;
use crate::ddn_runtime::{
    resolve_supported_source_profile,
    DdnParseWarning, DdnProgram, DdnRunner,
};
use crate::deterministic_debug::{
    append_public_observation_surface, build_public_observation_table_projection,
    build_public_observation_trace, deterministic_debug_operation, public_observation_events_json,
    DebugEvaluator,
};
use crate::host_resource;
use crate::local_project;
use crate::module_directive_analysis;
use crate::project_authoring;
use crate::runtime_surface;
use crate::source_analysis;
pub(crate) use crate::unit_wire::json_to_fixed64;
use crate::unit_wire::{RESOURCE_SNAPSHOT_SCHEMA_V2, UNIT_VALUE_WIRE_SCHEMA_V2};

const DEFAULT_UPDATE_NAME: &str = "매마디";

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn authored_project_operation(operation: &str, artifact_json: &str) -> Result<String, JsValue> {
    if matches!(operation, "create" | "update" | "source_probe" | "source_prepare"
        | "public_callable_original_source_prepare" | "public_callable_source_prepare"
        | "public_callable_source_run" | "linked_callable_source_run") {
        return crate::authored_project::operate_for_cli(operation, artifact_json)
            .map_err(|(message, diagnostic)| JsValue::from_str(&diagnostic
                .map(|value| value.to_json_value().to_string()).unwrap_or(message)));
    }
    crate::authored_project::operate(operation, artifact_json).map_err(|error| JsValue::from_str(&error))
}

/// Recorded source readback only. No fresh registration/capture, VM, world,
/// runtime restoration, host first-use authority or publication capability.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_restore_recorded_source_revision(
    payload_utf8:&str,envelope:&[u8],project:&[u8],parent:&[u8],revision:&[u8],
    integrity:&[u8],profile:&[u8],pesi:&[u8],
)->Result<String,JsValue> {
    let integrity:&[u8;32]=integrity.try_into().map_err(|_|JsValue::from_str("E_SOURCE_REVISION_INTEGRITY_LENGTH"))?;
    let pesi:&[u8;32]=pesi.try_into().map_err(|_|JsValue::from_str("E_SOURCE_REVISION_PESI_LENGTH"))?;
    crate::unit_wire::project_runtime_attachment::source_only::PreparedSourceOnlyRevision::restore(
        project,parent,revision,integrity,profile,pesi,payload_utf8.as_bytes(),envelope,
    ).and_then(|source|source.owned().project().save()).map_err(|e|JsValue::from_str(&e))
}
const ENGINE_RESPONSE_SCHEMA: &str = "seamgrim.engine_response.v0";
const WASM_STATE_SNAPSHOT_SCHEMA_V2: &str = "ddn.wasm_state_snapshot.v2";

/// Live logical input uses the same transactional session as file replay.
/// Device mapping remains outside this VM; no raw-key/default-input fallback.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub struct DdnLogicalInputVm {
    execution: LogicalVmExecution,
    recording:crate::input_tape_v3::LiveRecording,
}

/// Single-file direct input. No saved-project, frontend queue or result
/// evidence methods are exposed by this read/recording owner.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub struct DdnCompactLogicalInputVm {
    execution: crate::logical_input_tape::compact::CompactRun,
    recording: crate::input_tape_v3::LiveRecording,
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
impl DdnCompactLogicalInputVm {
    #[wasm_bindgen(constructor)]
    pub fn new(source: &str, binding_json: &str, source_profile_identity: Option<String>) -> Result<Self, JsValue> {
        let binding = serde_json::from_str(binding_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let mut session = crate::logical_input_tape::LogicalInputSession::new_with_source_profile(
            source, binding, logical_source_profile(source_profile_identity.as_deref())?,
        ).map_err(|e| JsValue::from_str(&e))?;
        let recording = crate::input_tape_v3::LiveRecording::for_logical(&mut session)
            .map_err(|e| JsValue::from_str(&e))?;
        let execution = crate::logical_input_tape::compact::CompactRun::new(session)
            .map_err(|e| JsValue::from_str(&e))?;
        Ok(Self { execution, recording })
    }

    pub fn step_json(&mut self, snapshot_json: &str) -> Result<String, JsValue> {
        self.recording.ensure_running().map_err(|e| JsValue::from_str(&e))?;
        let snapshot = serde_json::from_str(snapshot_json).map_err(|_| {
            let reason = "E_LOGICAL_INPUT_SNAPSHOT: 논리 입력 필드가 올바르지 않습니다";
            self.execution.reject(reason.to_owned());
            JsValue::from_str(reason)
        })?;
        let result = self.execution.step(&snapshot).map_err(|e| JsValue::from_str(&e))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn observation_json(&self, madi: u32) -> Result<String, JsValue> {
        let result = self.execution.read(u64::from(madi)).map_err(|e| JsValue::from_str(&e))?;
        serde_json::to_string(&result["public_observation_table_projection"])
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    pub fn seal_json(&mut self) -> Result<String, JsValue> {
        let session = self.execution.materialize().map_err(|e| JsValue::from_str(&e))?;
        self.recording.finish_logical_json(session).map_err(|e| JsValue::from_str(&e))
    }
}

/// A one-use handoff between authored VMs in this host instance.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub struct DdnAuthoredMadiHandoff {
    packet: Option<Vec<u8>>,
    seal: Option<crate::logical_input_tape::LogicalMadiSeal>,
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
impl DdnAuthoredMadiHandoff {
    /// Remove the packet for host storage while retaining the original seal.
    pub fn take_packet(&mut self) -> Result<Vec<u8>, JsValue> {
        self.packet.take().ok_or_else(|| JsValue::from_str(
            "E_LOGICAL_INPUT_MADI_PACKET: 따로 저장할 마디 묶음이 없습니다"))
    }
}

#[cfg(not(feature = "web-course-starter"))]
mod browser_madi_archive;
#[cfg(not(feature = "web-course-starter"))]
pub use browser_madi_archive::{open_browser_madi_archive, open_ordinary_browser_madi_archive};

enum LogicalVmExecution {
    SingleFile(crate::logical_input_tape::LogicalInputSession),
    Authored(crate::unit_wire::resumable_complete_state::CheckpointedLogicalRunV1),
}

#[cfg(not(feature = "web-course-starter"))]
impl DdnLogicalInputVm {
    fn session(&self)->&crate::logical_input_tape::LogicalInputSession {
        match &self.execution {
            LogicalVmExecution::SingleFile(session)=>session,
            LogicalVmExecution::Authored(run)=>run.session(),
        }
    }

    fn reject_input(&mut self,reason:String) {
        match &mut self.execution {
            LogicalVmExecution::SingleFile(session)=>session.reject_input(reason),
            LogicalVmExecution::Authored(run)=>run.reject_input(reason),
        }
    }
}

#[cfg(not(feature = "web-course-starter"))]
fn logical_source_profile(identity: Option<&str>) -> Result<crate::ddn_runtime::SupportedSourceProfile, JsValue> {
    match identity {
        None => Ok(crate::ddn_runtime::SupportedSourceProfile::V1CoreV25),
        Some(id) => resolve_supported_source_profile(Some(id))
            .map_err(|error| JsValue::from_str(&format!("{}: {}", error.code, error.message))),
    }
}

#[cfg(not(feature = "web-course-starter"))]
fn check_logical_project_profile(actual: &str, requested: Option<&str>) -> Result<(), JsValue> {
    if let Some(id) = requested {
        if logical_source_profile(Some(id))? != logical_source_profile(Some(actual))? {
            return Err(JsValue::from_str("E_SOURCE_PROFILE_MISMATCH: 작품과 요청의 원문 글판이 다릅니다"));
        }
    }
    Ok(())
}

#[cfg(not(feature = "web-course-starter"))]
fn check_logical_authored_profile(authored: &str, requested: Option<&str>) -> Result<(), JsValue> {
    if requested.is_some() {
        let project = crate::authored_project::open(authored.as_bytes()).map_err(|e| JsValue::from_str(&e))?;
        check_logical_project_profile(&project.source_profile, requested)?;
    }
    Ok(())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
impl DdnLogicalInputVm {
    pub fn bind_source_json(source: &str, binding_json: &str, source_profile_identity: Option<String>) -> Result<String, JsValue> {
        let binding = serde_json::from_str(binding_json)
            .map_err(|error| JsValue::from_str(&format!("E_LOGICAL_INPUT_BINDING_JSON: {error}")))?;
        let bound = crate::logical_input_tape::LogicalInputSession::bind_with_source_profile(source, binding, logical_source_profile(source_profile_identity.as_deref())?)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&bound).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    #[wasm_bindgen(constructor)]
    pub fn new(source: &str, binding_json: &str, source_profile_identity: Option<String>) -> Result<DdnLogicalInputVm, JsValue> {
        let binding = serde_json::from_str(binding_json)
            .map_err(|_| JsValue::from_str("E_LOGICAL_INPUT_BINDING: 논리 입력 결속 필드가 올바르지 않습니다"))?;
        let mut session = crate::logical_input_tape::LogicalInputSession::new_with_source_profile(source, binding, logical_source_profile(source_profile_identity.as_deref())?)
            .map_err(|reason| JsValue::from_str(&reason))?;
        let recording=crate::input_tape_v3::LiveRecording::for_logical(&mut session).map_err(|reason|JsValue::from_str(&reason))?;
        Ok(Self { execution:LogicalVmExecution::SingleFile(session),recording })
    }

    /// Explicit project admission preserves modules and the named Start.
    /// No linked-text fallback or durable browser receipt is manufactured.
    pub fn from_authored_project(authored: &str,binding_json: &str, source_profile_identity: Option<String>)->Result<DdnLogicalInputVm,JsValue> {
        check_logical_authored_profile(authored, source_profile_identity.as_deref())?;
        let binding=serde_json::from_str(binding_json)
            .map_err(|_|JsValue::from_str("E_LOGICAL_INPUT_BINDING: 논리 입력 결속 필드가 올바르지 않습니다"))?;
        let mut run=runtime_surface::fresh_authored_logical_run(authored,binding)
            .map_err(|reason|JsValue::from_str(&reason))?;
        let recording=crate::input_tape_v3::LiveRecording::for_logical(run.session_mut_for_recording())
            .map_err(|reason|JsValue::from_str(&reason))?;
        Ok(Self {execution:LogicalVmExecution::Authored(run),recording})
    }

    pub fn bind_authored_project_json(authored: &str,binding_json: &str, source_profile_identity: Option<String>)->Result<String,JsValue> {
        check_logical_authored_profile(authored, source_profile_identity.as_deref())?;
        let mut binding:crate::logical_input_tape::LogicalInputBinding=serde_json::from_str(binding_json)
            .map_err(|_|JsValue::from_str("E_LOGICAL_INPUT_BINDING: 논리 입력 결속 필드가 올바르지 않습니다"))?;
        let owned=crate::project_revision_envelope_supply::admit_fresh_authored_project(authored.as_bytes())
            .map_err(|reason|JsValue::from_str(&reason))?;
        binding.source_revision=crate::logical_input_tape::saved_logical_source_revision(&owned)
            .map_err(|reason|JsValue::from_str(&reason))?;
        runtime_surface::fresh_authored_logical_run(authored,binding.clone())
            .map_err(|reason|JsValue::from_str(&reason))?;
        serde_json::to_string(&binding).map_err(|reason|JsValue::from_str(&reason.to_string()))
    }

    /// Existing source-bound carrier only; not a committed durable receipt.
    pub fn from_saved_project_checkpoint(
        artifact:&str,checkpoint:&[u8],parent:&[u8],revision:&[u8],binding_json:&str, source_profile_identity: Option<String>)->Result<DdnLogicalInputVm,JsValue> {
        use crate::unit_wire::project_runtime_attachment as attachment;
        let binding=serde_json::from_str(binding_json)
            .map_err(|_|JsValue::from_str("E_LOGICAL_INPUT_BINDING: 논리 입력 결속 필드가 올바르지 않습니다"))?;
        let checked=attachment::check_bytes(artifact.as_bytes()).map_err(|reason|JsValue::from_str(&reason))?;
        check_logical_project_profile(&checked.source_profile, source_profile_identity.as_deref())?;
        let owned=attachment::restore_saved_runtime_payload(&checked).map_err(|reason|JsValue::from_str(&reason))?;
        let context=attachment::check_saved_revision_context(&checked,&owned,parent,revision)
            .map_err(|reason|JsValue::from_str(&reason))?;
        let run=crate::unit_wire::resumable_complete_state::CheckpointedLogicalRunV1::restore_local_checkpoint(
            checkpoint,&context,&binding).map_err(|reason|JsValue::from_str(
                &format!("E_PROJECT_RUNTIME_LOGICAL: 저장된 입력·원문·실행 상태가 일치하지 않습니다 ({reason:?})")))?;
        Ok(Self {execution:LogicalVmExecution::Authored(run),recording:Default::default()})
    }

    /// Existing complete-state request bytes, paired with the RD-686 carrier.
    /// IndexedDB confirmation and Native durable receipts remain separate.
    pub fn export_project_checkpoint(&self,parent:&[u8],revision:&[u8])->Result<Vec<u8>,JsValue> {
        use crate::unit_wire::project_runtime_attachment as attachment;
        let LogicalVmExecution::Authored(run)=&self.execution else {
            return Err(JsValue::from_str("E_PROJECT_RUNTIME_LOGICAL: 명시적 프로젝트와 시작 정의가 필요합니다"));
        };
        run.check_checkpoint_channels().map_err(|reason|JsValue::from_str(&reason))?;
        let artifact=run.export_saved_artifact(parent,revision).map_err(|reason|JsValue::from_str(&format!("E_PROJECT_RUNTIME_LOGICAL: {reason:?}")))?;
        let checked=attachment::check_bytes(artifact.as_bytes()).map_err(|reason|JsValue::from_str(&reason))?;
        let owned=attachment::restore_saved_runtime_payload(&checked).map_err(|reason|JsValue::from_str(&reason))?;
        let context=attachment::check_saved_revision_context(&checked,&owned,parent,revision).map_err(|reason|JsValue::from_str(&reason))?;
        let world=run.encode_world_frame().map_err(|reason|JsValue::from_str(&format!("E_PROJECT_RUNTIME_LOGICAL: {reason:?}")))?;
        run.encode_checkpoint_request(&world,&context,parent,revision)
            .map_err(|reason|JsValue::from_str(&format!("E_PROJECT_RUNTIME_LOGICAL: {reason:?}")))
    }

    /// Existing source-bound carrier only; not a committed durable receipt.
    pub fn export_saved_project(&self,parent: &[u8],revision: &[u8])->Result<String,JsValue> {
        match &self.execution {
            LogicalVmExecution::Authored(run)=>{
                run.check_checkpoint_channels().map_err(|reason|JsValue::from_str(&reason))?;
                run.export_saved_artifact(parent,revision)
                    .map_err(|reason|JsValue::from_str(&format!("E_PROJECT_RUNTIME_LOGICAL: 저장 결속 실패 ({reason:?})")))
            },
            LogicalVmExecution::SingleFile(_)=>Err(JsValue::from_str(
                "E_PROJECT_RUNTIME_LOGICAL: 명시적 프로젝트와 시작 정의가 필요합니다")),
        }
    }

    pub fn step_json(&mut self, snapshot_json: &str) -> Result<String, JsValue> {
        self.recording.ensure_running().map_err(|e|JsValue::from_str(&e))?;
        let snapshot = serde_json::from_str(snapshot_json).map_err(|_| {
            let reason = "E_LOGICAL_INPUT_SNAPSHOT: 논리 입력 필드가 올바르지 않습니다";
            self.reject_input(reason.to_string());
            JsValue::from_str(reason)
        })?;
        let result = match &mut self.execution {
            LogicalVmExecution::SingleFile(session)=>session.step(&snapshot),
            LogicalVmExecution::Authored(run)=>run.step(&snapshot),
        }
            .map_err(|reason| JsValue::from_str(&reason))?;
        serde_json::to_string(&result).map_err(|reason| JsValue::from_str(&reason.to_string()))
    }

    /// Single-file logical input only. The authenticated recording and
    /// full summary remain owned by the same VM, not by the delta.
    pub fn step_json_delta_candidate(&mut self, snapshot_json: &str) -> Result<String, JsValue> {
        self.recording.ensure_running().map_err(|e| JsValue::from_str(&e))?;
        let LogicalVmExecution::SingleFile(session) = &mut self.execution else {
            return Err(JsValue::from_str("E_STEP_DELTA_OWNER_UNSUPPORTED"));
        };
        let snapshot = serde_json::from_str(snapshot_json).map_err(|_| {
            let reason = "E_LOGICAL_INPUT_SNAPSHOT: 논리 입력 필드가 올바르지 않습니다";
            session.reject_input(reason.to_owned());
            JsValue::from_str(reason)
        })?;
        let mut result = session.step_delta_candidate(&snapshot).map_err(|e| JsValue::from_str(&e))?;
        result["view_meta"] = build_view_meta(session.committed_world());
        result["done"] = json!(crate::ddn_runtime::work_ended(session.committed_world()));
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Run one budget-limited batch of authored input. On pause the caller
    /// can export the accepted project checkpoint and submit only the suffix.
    pub fn step_authored_work_slice_json(&mut self, snapshots_json: &str) -> Result<String, JsValue> {
        self.recording.ensure_running().map_err(|reason| JsValue::from_str(&reason))?;
        let LogicalVmExecution::Authored(run) = &mut self.execution else {
            return Err(JsValue::from_str("E_PROJECT_RUNTIME_LOGICAL: 명시적 프로젝트와 시작 정의가 필요합니다"));
        };
        let snapshots: Vec<crate::logical_input_tape::LogicalSnapshot> =
            serde_json::from_str(snapshots_json).map_err(|_| {
                let reason = "E_LOGICAL_INPUT_SNAPSHOT: 논리 입력 묶음이 올바르지 않습니다";
                run.reject_input(reason.to_owned());
                JsValue::from_str(reason)
            })?;
        let progress = run.step_work_slice(&snapshots).map_err(|reason| JsValue::from_str(&reason))?;
        serde_json::to_string(&progress).map_err(|reason| JsValue::from_str(&reason.to_string()))
    }

    /// Poll one authored madi. A pause retains its staged continuation in
    /// this VM, and the same input resumes it without committing another madi.
    pub fn poll_authored_madi_json(&mut self, snapshot_json: &str) -> Result<String, JsValue> {
        self.recording.ensure_running().map_err(|reason| JsValue::from_str(&reason))?;
        let LogicalVmExecution::Authored(run) = &mut self.execution else {
            return Err(JsValue::from_str("E_PROJECT_RUNTIME_LOGICAL: 명시적 프로젝트와 시작 정의가 필요합니다"));
        };
        let input = serde_json::from_str::<crate::logical_input_tape::LogicalSnapshot>(snapshot_json)
            .map_err(|_| JsValue::from_str("E_LOGICAL_INPUT_SNAPSHOT: 논리 입력 필드가 올바르지 않습니다"))?;
        let progress = run.poll_work_madi(&input).map_err(|reason| JsValue::from_str(&reason))?;
        serde_json::to_string(&progress).map_err(|reason| JsValue::from_str(&reason.to_string()))
    }

    /// Transfer the pending continuation out of this VM. The old VM can no
    /// longer advance, and the receiving VM must reopen the same checkpoint.
    pub fn hand_off_authored_madi(&mut self) -> Result<DdnAuthoredMadiHandoff, JsValue> {
        self.recording.ensure_running().map_err(|reason| JsValue::from_str(&reason))?;
        let LogicalVmExecution::Authored(run) = &mut self.execution else {
            return Err(JsValue::from_str("E_PROJECT_RUNTIME_LOGICAL: 명시적 프로젝트와 시작 정의가 필요합니다"));
        };
        let handoff = run.hand_off_madi().map_err(|reason| JsValue::from_str(&reason))?;
        let (packet, seal) = handoff.into_packet().map_err(JsValue::from_str)?;
        Ok(DdnAuthoredMadiHandoff { packet: Some(packet), seal: Some(seal) })
    }

    pub fn accept_authored_madi_handoff(&mut self, handoff: &mut DdnAuthoredMadiHandoff) -> Result<(), JsValue> {
        let packet = handoff.packet.take().ok_or_else(|| JsValue::from_str(
            "E_LOGICAL_INPUT_MADI_HANDED_OFF: 보관한 마디 묶음을 넣어 주세요"))?;
        let result = self.accept_authored_madi_packet(handoff, &packet);
        if result.is_err() {
            handoff.packet = Some(packet);
        }
        result
    }

    /// Reattach bytes from host storage with the still-live issuing witness.
    /// A byte array by itself cannot grant continuation.
    pub fn accept_authored_madi_packet(
        &mut self, handoff: &mut DdnAuthoredMadiHandoff, packet: &[u8],
    ) -> Result<(), JsValue> {
        self.recording.ensure_running().map_err(|reason| JsValue::from_str(&reason))?;
        let LogicalVmExecution::Authored(run) = &mut self.execution else {
            return Err(JsValue::from_str("E_PROJECT_RUNTIME_LOGICAL: 명시적 프로젝트와 시작 정의가 필요합니다"));
        };
        let seal = handoff.seal.as_ref().ok_or_else(|| JsValue::from_str(
            "E_LOGICAL_INPUT_MADI_HANDED_OFF: 이미 사용한 마디 이어가기입니다"))?;
        let restored = crate::logical_input_tape::LogicalMadiHandoff::from_verified_packet(packet, seal)
            .map_err(JsValue::from_str)?;
        run.accept_madi_handoff(&mut Some(restored)).map_err(|reason| JsValue::from_str(&reason))?;
        handoff.seal = None;
        handoff.packet = None;
        Ok(())
    }

    pub fn summary_json(&self) -> String {
        self.session().summary().to_string()
    }

    /// Display projection only. The shared accepted world is never mutated.
    pub fn view_json(&self) -> String {
        build_view_meta(self.session().committed_world()).to_string()
    }

    /// Host input loss is explicit failure, not a manufactured Release event.
    pub fn abort_input(&mut self, message: &str) {
        if self.recording.ensure_running().is_err(){return;}
        self.reject_input(format!("E_LOGICAL_INPUT_LOST: {message}"));
    }
    pub fn stop_recording_v3_json(&mut self)->Result<String,JsValue> {
        let session=match &self.execution {
            LogicalVmExecution::SingleFile(session)=>session,
            LogicalVmExecution::Authored(run)=>run.session(),
        };
        let (bytes,summary)=self.recording.stop_logical(session).map_err(|e|JsValue::from_str(&e))?;
        let outcome=if summary.get("outcome").and_then(serde_json::Value::as_str)==Some("ABORTED"){"ABORTED"}else{"INCOMPLETE"};
        Ok(json!({"outcome":outcome,"tape_bytes":bytes,"summary":summary}).to_string())
    }

    pub fn failed_prefix_v3_json(&self) -> Result<String,JsValue> {
        let (bytes,summary)=crate::input_tape_v3::failed_prefix_logical(self.session()).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"outcome":"ABORTED","tape_bytes":bytes,"summary":summary}).to_string())
    }

    pub fn register_input_producer_json(&mut self)->Result<String,JsValue> {
        let session=match &mut self.execution {
            LogicalVmExecution::SingleFile(session)=>session,
            LogicalVmExecution::Authored(run)=>run.session_mut_for_recording(),
        };
        self.recording.register_frontend_logical(session).map(|value|value.to_string()).map_err(|e|JsValue::from_str(&e))
    }
    pub fn preview_finish_pending_json(&mut self,packet:&str)->Result<String,JsValue> {
        let session=match &mut self.execution {
            LogicalVmExecution::SingleFile(session)=>session,
            LogicalVmExecution::Authored(run)=>run.session_mut_for_recording(),
        };
        let (bytes,summary)=self.recording.preview_logical_finish(session,packet).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
    }
    pub fn result_identity_json(&self)->Result<String,JsValue>{
        let result=self.session().borrow_result_boundary()
            .and_then(crate::replay_evidence::ResultPreimageV1::capture).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"result_identity":result.digest_label()}).to_string())
    }
    pub fn finish_pending_json(&mut self,packet:&str)->Result<String,JsValue> {
        let session=match &mut self.execution {
            LogicalVmExecution::SingleFile(session)=>session,
            LogicalVmExecution::Authored(run)=>run.session_mut_for_recording(),
        };
        let (bytes,summary)=self.recording.finish_logical(session,Some(packet)).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
    }
    pub fn finish_notice_json(&self)->Result<String,JsValue> {
        self.recording.finish_notice().map(|value|value.to_string()).map_err(|e|JsValue::from_str(&e))
    }
    pub fn seal_json(&mut self) -> Result<String, JsValue> {
        let session=match &mut self.execution {
            LogicalVmExecution::SingleFile(session)=>session,
            LogicalVmExecution::Authored(run)=>run.session_mut_for_recording(),
        };
        self.recording.finish_logical_json(session).map_err(|e|JsValue::from_str(&e))
    }
}

/// Host snapshot recording and replay use the same Rust executor as Native.
/// These entrypoints do not accept old tape versions or raw device inputs.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn logical_input_record_v3(source:&str,request_json:&str, source_profile_identity: Option<String>)->Result<String,JsValue> {
    let request=serde_json::from_str(request_json).map_err(|_|JsValue::from_str("E_INPUT_TAPE_V3: 입력 요청 필드 오류"))?;
    let (bytes,summary)=crate::input_tape_v3::record_logical_with_profile(source,&request, logical_source_profile(source_profile_identity.as_deref())?).map_err(|e|JsValue::from_str(&e))?;
    Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn authored_logical_input_record_v3(authored:&str,request_json:&str, source_profile_identity: Option<String>)->Result<String,JsValue> {
        check_logical_authored_profile(authored, source_profile_identity.as_deref())?;
    let request=serde_json::from_str(request_json).map_err(|_|JsValue::from_str("E_INPUT_TAPE_V3: 작품 입력 요청 필드 오류"))?;
    let (bytes,summary)=crate::input_tape_v3::record_authored_logical(authored,&request).map_err(|e|JsValue::from_str(&e))?;
    Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
}
fn input_replay_mode(allow_partial: Option<bool>) -> crate::input_tape_v3::ReplayMode {
    if allow_partial == Some(true) { crate::input_tape_v3::ReplayMode::RecordedPrefix }
    else { crate::input_tape_v3::ReplayMode::CompleteOnly }
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn authored_logical_input_replay_v3(authored:&str,tape:&[u8],binding_json:&str,allow_partial:Option<bool>, source_profile_identity: Option<String>)->Result<String,JsValue> {
        check_logical_authored_profile(authored, source_profile_identity.as_deref())?;
    let binding=serde_json::from_str(binding_json).map_err(|_|JsValue::from_str("E_INPUT_TAPE_V3: 작품 기대 입력 계약 오류"))?;
    crate::input_tape_v3::replay_authored_logical_with_mode(authored,tape,&binding,input_replay_mode(allow_partial))
        .map(|summary|crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|e|JsValue::from_str(&e))
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn logical_input_replay_v3(source:&str,tape:&[u8],binding_json:&str,allow_partial:Option<bool>, source_profile_identity: Option<String>)->Result<String,JsValue> {
    let binding=serde_json::from_str(binding_json).map_err(|_|JsValue::from_str("E_INPUT_TAPE_V3: 기대 입력 계약 오류"))?;
    crate::input_tape_v3::replay_with_source_profile(source,tape,crate::input_tape_v3::ExpectedBinding::Logical(&binding),input_replay_mode(allow_partial),logical_source_profile(source_profile_identity.as_deref())?)
        .map(|summary|crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|e|JsValue::from_str(&e))
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn manipulation_input_record_v3(source:&str,request_json:&str)->Result<String,JsValue> {
    let request=serde_json::from_str(request_json).map_err(|_|JsValue::from_str("E_INPUT_TAPE_V3: 조작 입력 요청 필드 오류"))?;
    let (bytes,summary)=crate::input_tape_v3::record_manipulation(source,&request).map_err(|e|JsValue::from_str(&e))?;
    Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn manipulation_input_replay_v3(source:&str,tape:&[u8],binding_json:&str,allow_partial:Option<bool>)->Result<String,JsValue> {
    let binding=serde_json::from_str(binding_json).map_err(|_|JsValue::from_str("E_INPUT_TAPE_V3: 기대 조작 입력 계약 오류"))?;
    crate::input_tape_v3::replay_with_mode(source,tape,crate::input_tape_v3::ExpectedBinding::Manipulation(&binding),input_replay_mode(allow_partial))
        .map(|summary|crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|e|JsValue::from_str(&e))
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn logical_input_record(source: &str, request_json: &str, source_profile_identity: Option<String>) -> Result<String, JsValue> {
    let request = serde_json::from_str(request_json)
        .map_err(|_| JsValue::from_str("E_LOGICAL_INPUT_REQUEST: 입력 요청 필드가 올바르지 않습니다"))?;
    let (bytes, summary) = crate::input_tape_v3::record_logical_with_profile(source, &request, logical_source_profile(source_profile_identity.as_deref())?)
        .map_err(|error| JsValue::from_str(&error))?;
    Ok(json!({"tape_bytes": bytes, "summary": summary}).to_string())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn logical_input_replay(source: &str, tape: &[u8], binding_json: &str, source_profile_identity: Option<String>) -> Result<String, JsValue> {
    let binding = serde_json::from_str(binding_json)
        .map_err(|_| JsValue::from_str("E_LOGICAL_INPUT_BINDING: 입력 계약 필드가 올바르지 않습니다"))?;
    crate::input_tape_v3::replay_with_source_profile(source, tape, crate::input_tape_v3::ExpectedBinding::Logical(&binding), input_replay_mode(None), logical_source_profile(source_profile_identity.as_deref())?)
        .map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|error| JsValue::from_str(&error))
}
const SPACE2D_SCHEMA: &str = "seamgrim.space2d.v0";
/// WO15 provisional typed value intake; the V1 logical VM is unchanged.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub struct DdnManipulationVm { session: crate::manipulation_input::ManipulationSession,recording:crate::input_tape_v3::LiveRecording }
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
impl DdnManipulationVm {
    pub fn bind_source_json(source: &str, binding_json: &str) -> Result<String, JsValue> {
        let binding = serde_json::from_str(binding_json).map_err(|error| JsValue::from_str(&format!("E_MANIPULATION_BINDING_JSON: {error}")))?;
        let bound = crate::manipulation_input::ManipulationSession::bind_source_for_fresh_run(source,binding).map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&bound).map_err(|error| JsValue::from_str(&error.to_string()))
    }
    #[wasm_bindgen(constructor)]
    pub fn new(source: &str, binding_json: &str) -> Result<DdnManipulationVm, JsValue> {
        let binding = serde_json::from_str(binding_json).map_err(|error| JsValue::from_str(&format!("E_MANIPULATION_BINDING_JSON: {error}")))?;
        let mut session = crate::manipulation_input::ManipulationSession::new(source,binding).map_err(|error| JsValue::from_str(&error))?;
        let recording=crate::input_tape_v3::LiveRecording::for_manipulation(&mut session).map_err(|error|JsValue::from_str(&error))?;
        Ok(Self {session,recording})
    }
    pub fn step_json(&mut self, snapshot_json: &str) -> Result<String, JsValue> {
        self.recording.ensure_running().map_err(|e|JsValue::from_str(&e))?;
        let snapshot = serde_json::from_str(snapshot_json).map_err(|error| {
            let reason=format!("E_MANIPULATION_SNAPSHOT_JSON: {error}");self.session.reject_input(reason.clone());JsValue::from_str(&reason)
        })?;
        let result=self.session.step(&snapshot).map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result).map_err(|error| JsValue::from_str(&error.to_string()))
    }
    pub fn summary_json(&self) -> Result<String,JsValue> {
        self.session.checked_summary().map(|summary| summary.to_string()).map_err(|error| JsValue::from_str(&error))
    }
    pub fn view_json(&self) -> String {build_view_meta(self.session.committed_world()).to_string()}
    pub fn abort_input(&mut self,message: &str) {if self.recording.ensure_running().is_ok(){self.session.reject_input(format!("E_MANIPULATION_INPUT_LOST: {message}"));}}
    pub fn stop_recording_v3_json(&mut self)->Result<String,JsValue> {
        let (bytes,summary)=self.recording.stop_manipulation(&self.session).map_err(|e|JsValue::from_str(&e))?;
        let outcome=if summary.get("outcome").and_then(serde_json::Value::as_str)==Some("ABORTED"){"ABORTED"}else{"INCOMPLETE"};
        Ok(json!({"outcome":outcome,"tape_bytes":bytes,"summary":summary}).to_string())
    }
    pub fn failed_prefix_v3_json(&self)->Result<String,JsValue> {
        let (bytes,summary)=crate::input_tape_v3::failed_prefix_manipulation(&self.session).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"outcome":"ABORTED","tape_bytes":bytes,"summary":summary}).to_string())
    }
    pub fn register_input_producer_json(&mut self)->Result<String,JsValue> {
        self.recording.register_frontend_manipulation(&mut self.session)
            .map(|value|value.to_string()).map_err(|e|JsValue::from_str(&e))
    }
    pub fn finish_pending_json(&mut self,packet:&str)->Result<String,JsValue> {
        let (bytes,summary)=self.recording.finish_manipulation(&mut self.session,Some(packet)).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
    }
    pub fn finish_notice_json(&self)->Result<String,JsValue> {
        self.recording.finish_notice().map(|value|value.to_string()).map_err(|e|JsValue::from_str(&e))
    }
    pub fn seal_json(&mut self) -> Result<String, JsValue> {
        let (bytes,summary)=self.recording.finish_manipulation(&mut self.session,None).map_err(|e|JsValue::from_str(&e))?;
        Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
    }
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn manipulation_input_record(source: &str, request_json: &str) -> Result<String, JsValue> {
    let request=serde_json::from_str(request_json).map_err(|error| JsValue::from_str(&format!("E_MANIPULATION_REQUEST_JSON: {error}")))?;
    let (bytes,summary)=crate::input_tape_v3::record_manipulation(source,&request).map_err(|error| JsValue::from_str(&error))?;
    Ok(json!({"tape_bytes":bytes,"summary":summary}).to_string())
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn manipulation_input_replay(source: &str,tape: &[u8],binding_json: &str) -> Result<String, JsValue> {
    let binding=serde_json::from_str(binding_json).map_err(|error| JsValue::from_str(&format!("E_MANIPULATION_BINDING_JSON: {error}")))?;
    crate::input_tape_v3::replay(source,tape,crate::input_tape_v3::ExpectedBinding::Manipulation(&binding)).map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|error| JsValue::from_str(&error))
}
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn manipulation_value_raw(text: &str) -> Result<String, JsValue> {
    Fixed64::parse_decimal(text).map(|value|value.raw_i64().to_string())
        .ok_or_else(||JsValue::from_str("E_MANIPULATION_VALUE: 정확한 소수 표기가 필요합니다"))
}
const BOGAE_DRAWLIST_TAG: &str = "보개_그림판_목록";
const BOGAE_WIDTH_TAG: &str = "보개_그림판_가로";
const BOGAE_HEIGHT_TAG: &str = "보개_그림판_세로";

/// WASM adapter only: no bindgen export and no separate external-boundary
/// semantics. The public product surface remains unchanged.
pub(crate) fn wasm_execute_sealed_external_boundary(
    ledger: &mut SealedExecutionLedger,
    capability_store: &ProcessLocalCapabilityStore,
    provider: &dyn SealedBoundaryProvider,
    request: &ExternalBoundaryRequest,
) -> Result<ExternalBoundaryResult, ExternalBoundaryFailure> {
    runtime_surface::execute_sealed_external_boundary(ledger, capability_store, provider, request)
}
const BOGAE_SHOW_LINES_TAG: &str = "보개_출력_줄들";
const GRAPH_SCHEMA: &str = "seamgrim.graph.v0";
const WORKBENCH_RESULT_SET_SCHEMA: &str =
    "seamgrim.workbench.authoritative_result_set.v1_candidate";
const WORKBENCH_LINE_RESULT_SCHEMA: &str = "seamgrim.workbench.line_result.v1_candidate";
const WORKBENCH_PENDULUM_RESULT_SCHEMA: &str = "seamgrim.workbench.pendulum_result.v1_candidate";
const WORKBENCH_PROJECTILE_RESULT_SCHEMA: &str =
    "seamgrim.workbench.projectile_result.v1_candidate";
const WORKBENCH_GRID_RESULT_SCHEMA: &str = "seamgrim.workbench.grid_result.v1_candidate";
const DEFAULT_VIEW_PREFIXES: &[&str] = &["보개_", "__view_"];
const GRAPH_POINTS_TAGS: &[(&str, &str, &str)] = &[
    ("보개_그래프_점목록_f", "f", "f(x)"),
    ("그래프_점목록_f", "f", "f(x)"),
    ("그래프_점목록_df", "df", "f'(x)"),
    ("그래프_점목록_fi", "fi", "int(f)"),
    ("graph_points_f", "f", "f(x)"),
    ("graph_points_df", "df", "f'(x)"),
    ("graph_points_fi", "fi", "int(f)"),
];
fn parse_mode_from_str(mode: &str) -> Result<ParseMode, JsValue> {
    let normalized = mode.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "" => Ok(ParseMode::SuccessorDefault),
        "strict" | "successor-default" => Ok(ParseMode::SuccessorDefault),
        _ => Err(JsValue::from_str(&format!(
            "지원하지 않는 lang-mode: {mode} (strict|successor-default)"
        ))),
    }
}

// The VM retains the original source identity. Only returned metadata is public.
fn web_source_label(path: &str) -> Option<&str> {
    let text = path.trim();
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if !drive && !text.starts_with(['/', '\\']) && !text.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:")) {
        return None;
    }
    let tail = text.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = if drive && tail == text { &tail[2..] } else { tail };
    Some(if name.is_empty() || name == "." || name == ".." || name.contains(':') {
        "source.ddn"
    } else { name })
}

fn web_public_source_fields(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                if matches!(key.as_str(), "source_path" | "source_ref") {
                    if let serde_json::Value::String(text) = child {
                        if let Some(label) = web_source_label(text) {
                            *text = label.to_owned();
                        }
                    }
                }
                web_public_source_fields(child);
            }
        }
        serde_json::Value::Array(rows) => {
            for row in rows { web_public_source_fields(row); }
        }
        _ => {}
    }
}

fn web_public_diagnostic(mut value: serde_json::Value) -> JsValue {
    web_public_source_fields(&mut value);
    JsValue::from_str(&value.to_string())
}

fn web_public_run_summary(mut value: serde_json::Value) -> String {
    web_public_source_fields(&mut value);
    crate::unit_wire::SnapshotJsonOwner::from_value(value).compact_text()
}

fn require_wasm_source_path(source_path: &str) -> Result<&str, JsValue> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return Err(JsValue::from_str(
            "E_WASM_SOURCE_PATH_EMPTY: 공개 관찰 source_ref에 사용할 DDN 경로가 필요합니다",
        ));
    }
    Ok(trimmed)
}

fn canonicalize_for_wasm(source: &str) -> Result<canon::CanonOutput, JsValue> {
    runtime_surface::canonicalize_shared_source(source)
        .map_err(|err| JsValue::from_str(&format!("WASM canon 실패: {err}")))
}

/// Observation-only summary; this JSON cannot be imported as proof authority.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_verify_assumption_source_json(source: &str, source_path: &str) -> Result<String, JsValue> {
    let path = require_wasm_source_path(source_path)?;
    if let Some(report) = crate::proof_workflow::observe_card_goal(source, path).map_err(|e| JsValue::from_str(&e))? { return Ok(report); }
    let checked = crate::proof_workflow::verify_conditional_source(source, path)
        .map_err(|error| JsValue::from_str(&crate::proof_workflow::format_source_error(source, path, &error)))?;
    Ok(serde_json::json!({
        "source_path": path,
        "conditional_definition_count": checked.len(),
        "assumption_dependent": true,
        "unconditional_proof_issued": false,
        "message": "가정 의존 정의 검사 수용; 무가정 증명 발급 아님"
    }).to_string())
}

/// Read-only observations from the same conditional source checker.
/// This response never issues an unconditional theorem or a saved receipt.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_observe_assumption_source_json(source: &str, source_path: &str) -> Result<String, JsValue> {
    let path = require_wasm_source_path(source_path)?;
    let mut report = crate::proof_workflow::assumption_observation::observe_assumption_source(source, path);
    report.as_object_mut().expect("observation object").remove("contract_status");
    Ok(report.to_string())
}

fn canonicalize_for_wasm_with_supported_profile(
    source: &str,
    source_profile_identity: &str,
) -> Result<canon::CanonOutput, JsValue> {
    runtime_surface::canonicalize_shared_source_with_supported_profile(
        source,
        Some(source_profile_identity),
    )
    .map_err(|err| JsValue::from_str(&format!("WASM canon 실패: {err}")))
}

fn preprocess_program_source_for_wasm(source: &str) -> Result<String, JsValue> {
    runtime_surface::prepare_source_for_execution(source)
        .map(|prepared| prepared.execution_source)
        .map_err(|err| JsValue::from_str(&format!("WASM preprocess 실패: {err}")))
}

fn wasm_source_resource_error(failure: crate::work_cost::WorkCostFailure, source_path: &str) -> JsValue {
    let mut diagnostic = runtime_surface::execution_error_diagnostic(failure.into(), source_path);
    diagnostic.phase = "resource_preflight";
    web_public_diagnostic(diagnostic.to_json_value())
}

fn check_wasm_source_size(source: &str, source_path: &str) -> Result<(), JsValue> {
    crate::work_cost::WorkCostMeter::default().set_sealed_input_bytes(source.len())
        .map_err(|failure| wasm_source_resource_error(failure, source_path))
}

fn new_wasm_source_runner(
    program: DdnProgram, source: &str, source_path: &str,
) -> Result<DdnRunner, JsValue> {
    let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_bogae_activation();
    runner.set_sealed_input_bytes(source.len())
        .map_err(|failure| wasm_source_resource_error(failure, source_path))?;
    Ok(runner)
}

fn parse_program_for_wasm(
    source: &str,
    source_path: &str,
    mode: ParseMode,
) -> Result<(DdnProgram, ExecutionModeDecision), JsValue> {
    check_wasm_source_size(source, source_path)?;
    let prepared = runtime_surface::prepare_source_for_execution(source)
        .map_err(|err| JsValue::from_str(&format!("WASM preprocess 실패: {err}")))?;
    let mut program = DdnProgram::from_source_with_mode(source, source_path, mode)
        .map_err(|err| JsValue::from_str(&err))?;
    source_analysis::validate_program_for_execution(program.canonical_program())
        .map_err(|err| JsValue::from_str(&err))?;
    program.prepare_temporary_source_execution().map_err(|error|JsValue::from_str(&error))?;
    Ok((program, prepared.execution_mode_decision))
}

#[wasm_bindgen]
pub fn wasm_build_info() -> String {
    format!(
        "pkg={} version={} state_schema={} state_snapshot={} resource_schema={} unit_wire={} update={}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        ENGINE_RESPONSE_SCHEMA,
        WASM_STATE_SNAPSHOT_SCHEMA_V2,
        RESOURCE_SNAPSHOT_SCHEMA_V2,
        UNIT_VALUE_WIRE_SCHEMA_V2,
        DEFAULT_UPDATE_NAME
    )
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_deterministic_debug_json(operation: &str, input_json: &str) -> Result<String, JsValue> {
    let input: JsonValue = serde_json::from_str(input_json)
        .map_err(|err| JsValue::from_str(&format!("E_DEBUG_JSON_INVALID: {err}")))?;
    deterministic_debug_operation(operation, &input)
        .map(|value| value.to_string())
        .map_err(|err| JsValue::from_str(&err))
}

#[wasm_bindgen]
pub fn wasm_preprocess_source(source: &str) -> Result<String, JsValue> {
    preprocess_program_source_for_wasm(source)
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_source_analysis_snapshot_json(request_json: &str) -> Result<String, JsValue> {
    source_analysis::source_analysis_snapshot_json(request_json)
        .map_err(|err| JsValue::from_str(&err))
}

/// 낱말 카드의 자료. 원문만 읽고 아무것도 돌리지 않는다.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_help_cards_json(source: &str, source_path: &str) -> Result<String, JsValue> {
    crate::help_card::read_cards(source, source_path)
        .map(|cards| cards.to_string()).map_err(|err| JsValue::from_str(&err))
}

/// 낱말 하나의 `예`와 `틀린예`를 버리는 세계에서 돌린 카드.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_help_check_json(source: &str, source_path: &str, word: &str) -> Result<String, JsValue> {
    crate::help_card::check_card(source, source_path, word)
        .map(|cards| cards.to_string()).map_err(|err| JsValue::from_str(&err))
}

/// Additive internal candidate carrier for lexer-backed RD-457 metadata.
/// It deliberately does not alter the established source-analysis v1 export.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_module_directive_analysis_snapshot_json(request_json: &str) -> Result<String, JsValue> {
    module_directive_analysis::module_directive_analysis_snapshot_json(request_json)
        .map_err(|err| JsValue::from_str(&err))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_historical_async_migration_evidence_json(
    source: &str,
    source_path: &str,
) -> Result<String, JsValue> {
    let source_path = require_wasm_source_path(source_path)?;
    runtime_surface::historical_async_migration_evidence_json(source, source_path)
        .map_err(|err| JsValue::from_str(&err))
}

#[cfg(not(feature = "web-course-starter"))]
fn validate_requested_ticks(requested_ticks: i32) -> Result<Option<u32>, JsValue> {
    if requested_ticks == 0 {
        return Err(JsValue::from_str(
            "E_CLI_OPTION_VALUE_INVALID --마디수(--madi)=0: 양의 정수를 지정하세요",
        ));
    }
    Ok(u32::try_from(requested_ticks).ok())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_execution_envelope_json(source: &str, requested_ticks: i32) -> Result<String, JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    runtime_surface::execution_envelope_from_source(source, requested)
        .map(|envelope| envelope.to_string())
        .map_err(|err| JsValue::from_str(&format!("WASM execution envelope 실패: {err}")))
}

// Optional fresh-run transport reuses the same input/initial-state executor as Native.
// This is not a saved-world restore, capability, source-profile override, or file provider.
#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FreshRunInputs {
    #[serde(default)] initial_state: Vec<String>,
    #[serde(default)] seed: Option<String>,
    #[serde(default)] tape_bytes: Option<Vec<u8>>,
    #[serde(default)] source_profile: Option<String>,
}

const SOURCE_PROFILE_REQUIRED: &str =
    "E_SOURCE_PROFILE_REQUIRED: 글판을 함께 넘겨 주세요. 예: v1-core-v25";

#[wasm_bindgen]
pub fn wasm_diagnostic_display_ja_json(diagnostic_json: &str) -> Result<String, JsValue> {
    let diagnostic: serde_json::Value = serde_json::from_str(diagnostic_json)
        .map_err(|_| JsValue::from_str("E_DIAGNOSTIC_DISPLAY_INPUT: 진단 JSON을 읽을 수 없습니다"))?;
    let display = crate::diagnostic_display::japanese_presentation(&diagnostic)
        .map_err(JsValue::from_str)?;
    Ok(display.to_string())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_json(
    source: &str,
    source_path: &str,
    requested_ticks: i32,
    fresh_inputs_json: Option<String>,
) -> Result<String, JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    let source_path = require_wasm_source_path(source_path)?;
    let options: FreshRunInputs = serde_json::from_str(fresh_inputs_json.as_deref().unwrap_or("{}"))
        .map_err(|error| JsValue::from_str(&format!("E_FRESH_RUN_INPUT_INVALID: {error}")))?;
    let source_profile = options.source_profile.as_deref()
        .ok_or_else(|| JsValue::from_str(SOURCE_PROFILE_REQUIRED))?;
    let seed = options.seed.as_deref().map(crate::runtime_initial_state::parse_seed)
        .transpose().map_err(|error| JsValue::from_str(&error))?.unwrap_or(0);
    let tape = options.tape_bytes.as_deref().map(crate::input_tape::decode_input_tape)
        .transpose().map_err(|error| JsValue::from_str(&error))?;
    let summary = crate::native_run_request::execute_from_source(
        source, source_path, requested, seed, Some(source_profile), tape.as_ref(), &options.initial_state,
        |_| Err("E_INIT_STATE_FILE_UNAVAILABLE: 이 WASM 입구는 파일 읽기를 공급하지 않습니다".into()),
    );
    summary.map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text())
        .map_err(|err| JsValue::from_str(&format!("WASM run summary 실패: {err}")))
}

/// A project's linked source run with the start its linker named
/// (`prepare_link.target`). See `run_summary_from_linked_source_with_project_entry`.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_source_profile_and_project_entry_json(
    source: &str,
    source_path: &str,
    requested_ticks: i32,
    source_profile_identity: &str,
    project_entry: &str,
) -> Result<String, JsValue> {
    let _start = (!project_entry.is_empty()).then(|| crate::branch_names::HandedStart::named(project_entry));
    wasm_run_summary_with_source_profile_json(source, source_path, requested_ticks, source_profile_identity)
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_roles_with_source_profile_json(
    source: &str, source_path: &str, requested_ticks: i32, source_profile_identity: &str,
) -> Result<String, JsValue> {
    let (summary, calls) = crate::ddn_runtime::role_evidence::capture(|| {
        wasm_run_summary_with_source_profile_json(source, source_path, requested_ticks, source_profile_identity)
    });
    let summary: serde_json::Value = serde_json::from_str(&summary?)
        .map_err(|err| JsValue::from_str(&err.to_string()))?;
    let roles = if requested_ticks == 1 && summary["ticks_run"] == 1 && summary["state_hash"].is_string() {
        calls.map(|calls| serde_json::json!({
            "schema":"ddn.execution_roles.candidate.v1", "state_hash":summary["state_hash"], "calls":calls
        }))
    } else { None };
    Ok(serde_json::json!({"summary":summary,"roles":roles}).to_string())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_source_profile_json(
    source: &str,
    source_path: &str,
    requested_ticks: i32,
    source_profile_identity: &str,
) -> Result<String, JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    let source_path = require_wasm_source_path(source_path)?;
    if source_profile_identity==ddonirang_lang::ddl::J1_SOURCE_PROFILE{
        return runtime_surface::run_summary_from_supported_source_profile_diagnostic(source,source_path,requested,Some(source_profile_identity))
            .map(web_public_run_summary)
            .map_err(|error|web_public_diagnostic(error.to_json_value()));
    }
    runtime_surface::run_summary_from_supported_source_profile(
        source,
        source_path,
        requested,
        Some(source_profile_identity),
    )
    .map(web_public_run_summary)
    .map_err(|err| match serde_json::from_str::<serde_json::Value>(&err) {
        Ok(value) => web_public_diagnostic(value),
        Err(_) => JsValue::from_str(&err),
    })
}

/// Typed host-resource request entrypoint for RuntimeBridge/Workbench.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_bogae_entry_json(
    source:&str, source_path:&str, requested_ticks:i32, source_profile:&str, entry:&str,
) -> Result<String,JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    runtime_surface::run_summary_with_bogae_entry(source,require_wasm_source_path(source_path)?,requested,source_profile,entry)
        .map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|err|JsValue::from_str(&err))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_authored_bogae_json(
    source: &str, source_path: &str, requested_ticks: i32, source_profile: &str,
    artifact_json: &str, receipts_json: Option<String>, param_overrides_json: Option<String>,
) -> Result<String, JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    let receipts = receipts_json.as_deref().map(serde_json::from_str::<JsonValue>)
        .transpose().map_err(|error| JsValue::from_str(&format!("E_INPUT_RECEIPT_INVALID: {error}")))?;
    let params = param_overrides_json.as_deref().map(|text| {
        let json: JsonValue = serde_json::from_str(text)
            .map_err(|error| format!("E_WASM_STATE_PARAMS_INVALID: {error}"))?;
        parse_param_overrides(&json)
    }).transpose().map_err(|error| JsValue::from_str(&error))?;
    runtime_surface::run_summary_with_authored_bogae(
        source, require_wasm_source_path(source_path)?,
        requested,
        source_profile, artifact_json, receipts.as_ref(), params.as_ref(),
    ).map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|error| JsValue::from_str(&error))
}

/// Typed host-resource request entrypoint for RuntimeBridge/Workbench.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_source_profile_input_receipts_json(
    source: &str, source_path: &str, requested_ticks: i32,
    source_profile_identity: &str, receipts_json: &str,
    param_overrides_json: Option<String>,
    bogae_entry: Option<String>,
) -> Result<String, JsValue> {
    let ticks = validate_requested_ticks(requested_ticks)?;
    let receipts: JsonValue = serde_json::from_str(receipts_json)
        .map_err(|error| JsValue::from_str(&format!("E_INPUT_RECEIPT_INVALID: {error}")))?;
    let rows = receipts.as_array()
        .ok_or_else(|| JsValue::from_str("E_INPUT_RECEIPT_INVALID: 입력 영수증 목록이 필요합니다"))?;
    for row in rows {
        let input = crate::input_receipt::parse_receipt_snapshot(row)
            .map_err(|error| JsValue::from_str(&error))?;
        crate::input_receipt::validate_alpha_host_dt(input.dt)
            .map_err(|error| JsValue::from_str(&error))?;
    }
    let path = require_wasm_source_path(source_path)?;
    let params = param_overrides_json.as_deref().map(|text| {
        let json: JsonValue = serde_json::from_str(text)
            .map_err(|error| format!("E_WASM_STATE_PARAMS_INVALID: {error}"))?;
        parse_param_overrides(&json)
    }).transpose().map_err(|error| JsValue::from_str(&error))?;
    runtime_surface::run_summary_with_receipts_and_bogae_entry(
        source, path, ticks, Some(source_profile_identity), &receipts, params.as_ref(), bogae_entry.as_deref(),
    ).map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|error| JsValue::from_str(&error))
}

/// Existing Tape V1 bytes only; no full-input receipt file replay format.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_export_input_tape_v1(receipts_json: &str, madi_hz: u32) -> Result<Vec<u8>, JsValue> {
    let receipts: JsonValue = serde_json::from_str(receipts_json)
        .map_err(|error| JsValue::from_str(&format!("E_INPUT_RECEIPT_INVALID: {error}")))?;
    crate::input_receipt::encode_tape_v1_from_receipts(&receipts, madi_hz)
        .map_err(|error| JsValue::from_str(&error))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_source_profile_tape_v1_json(
    source: &str, source_path: &str, source_profile_identity: &str, tape_bytes: &[u8],
) -> Result<String, JsValue> {
    let tape = crate::input_tape::decode_input_tape(tape_bytes)
        .map_err(|error| JsValue::from_str(&error))?;
    if tape.version != 1 {
        return Err(JsValue::from_str("E_SAM_TAPE_VERSION_UNSUPPORTED: 이 입구는 Tape V1만 받습니다"));
    }
    let path = require_wasm_source_path(source_path)?;
    runtime_surface::run_summary_from_supported_source_profile_with_input_tape(
        source, path, None, Some(source_profile_identity), &tape,
    ).map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text()).map_err(|error| JsValue::from_str(&error))
}

/// Typed host-resource request entrypoint for RuntimeBridge/Workbench.
/// The bridge supplies sealed text payloads for record or a sealed transcript
/// for replay; it never interprets their semantic identity itself.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_run_summary_with_source_profile_host_resources_json(
    source: &str,
    source_path: &str,
    requested_ticks: i32,
    source_profile_identity: &str,
    host_resource_request_json: &str,
) -> Result<String, JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    let source_path = require_wasm_source_path(source_path)?;
    let request = host_resource::parse_request_json(host_resource_request_json)
        .map_err(|error| JsValue::from_str(&error))?;
    let prepared = host_resource::prepare_request(&request)
        .map_err(|error| JsValue::from_str(&error))?;
    runtime_surface::run_summary_from_supported_source_profile_with_host_resources(
        source,
        source_path,
        requested,
        Some(source_profile_identity),
        &prepared,
    )
    .map(|summary| crate::unit_wire::SnapshotJsonOwner::from_value(summary).compact_text())
    .map_err(|error| JsValue::from_str(&error))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_model_prepared_state_json(source: &str, source_path: &str) -> Result<String, JsValue> {
    let source_path = require_wasm_source_path(source_path)?;
    runtime_surface::model_prepared_state_from_source(source, source_path)
        .map(|state| state.to_string())
        .map_err(|err| JsValue::from_str(&format!("WASM model prepared state 실패: {err}")))
}

/// Returns the bounded runtime-artifact primary-view decision for one run.
/// This is a candidate product ABI for the primary-only wave; callers must
/// render only a selected artifact and surface diagnostics for absent/ambiguous.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_primary_view_decision_json(
    source: &str,
    requested_ticks: i32,
) -> Result<String, JsValue> {
    let requested = validate_requested_ticks(requested_ticks)?;
    let summary =
        crate::unit_wire::SnapshotJsonOwner::from_value(runtime_surface::run_summary_from_source(source, "<wasm-primary-view>", requested)
            .map_err(|err| JsValue::from_str(&format!("WASM primary view 실패: {err}")))?);
    Ok(crate::unit_wire::SnapshotJsonOwner::clone_from_value(
        summary.get("primary_view_decision").unwrap_or(&JsonValue::Null)).compact_text())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_normalize_project_source_json(source_json: &str) -> Result<String, JsValue> {
    local_project::normalize_virtual_project_source_json(source_json).map_err(|err| {
        JsValue::from_str(&format!(
            "{} {}",
            err.code,
            serde_json::to_string(&err.to_json_value()).unwrap_or_else(|_| err.message.clone())
        ))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_discover_project_root_json(request_json: &str) -> Result<String, JsValue> {
    local_project::discover_virtual_project_root_json(request_json).map_err(|err| {
        JsValue::from_str(&format!(
            "{} {}",
            err.code,
            serde_json::to_string(&err.to_json_value()).unwrap_or_else(|_| err.message.clone())
        ))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_graph_json(source_json: &str) -> Result<String, JsValue> {
    local_project::build_project_graph_json(source_json).map_err(|err| {
        JsValue::from_str(&format!(
            "{} {}",
            err.code,
            serde_json::to_string(&err.to_json_value()).unwrap_or_else(|_| err.message.clone())
        ))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_edit_plan_json(request_json: &str) -> Result<String, JsValue> {
    local_project::build_project_edit_plan_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_export_text_json(request_json: &str) -> Result<String, JsValue> {
    local_project::build_project_text_export_plan_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_execution_recipe_json(request_json: &str) -> Result<String, JsValue> {
    local_project::build_project_execution_recipe_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_gaji_extraction_plan_json(request_json: &str) -> Result<String, JsValue> {
    local_project::build_gaji_extraction_plan_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_local_gaji_artifact_json(request_json: &str) -> Result<String, JsValue> {
    local_project::build_local_gaji_artifact_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_verify_local_gaji_artifact_json(artifact_json: &str) -> Result<String, JsValue> {
    local_project::verify_local_gaji_artifact_json(artifact_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_publish_local_gotgan_json(request_json: &str) -> Result<String, JsValue> {
    local_project::publish_local_gotgan_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_search_local_gotgan_json(request_json: &str) -> Result<String, JsValue> {
    local_project::search_local_gotgan_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_gaji_lifecycle_plan_json(request_json: &str) -> Result<String, JsValue> {
    local_project::build_gaji_lifecycle_plan_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_source_sha256_json(source_json: &str) -> Result<String, JsValue> {
    local_project::virtual_project_source_sha256_json(source_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_symbols_json(source_json: &str) -> Result<String, JsValue> {
    local_project::build_project_symbol_boundary_json(source_json).map_err(|err| {
        JsValue::from_str(&format!(
            "{} {}",
            err.code,
            serde_json::to_string(&err.to_json_value()).unwrap_or_else(|_| err.message.clone())
        ))
    })
}

/// For the editor: the same names and links, without running the work.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_symbols_without_run_json(source_json: &str) -> Result<String, JsValue> {
    local_project::build_project_symbol_boundary_without_run_json(source_json).map_err(|err| {
        JsValue::from_str(&format!(
            "{} {}",
            err.code,
            serde_json::to_string(&err.to_json_value()).unwrap_or_else(|_| err.message.clone())
        ))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_authoring_snapshot_json(request_json: &str) -> Result<String, JsValue> {
    project_authoring::build_project_authoring_snapshot_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_authoring_definition_json(request_json: &str) -> Result<String, JsValue> {
    project_authoring::build_project_authoring_definition_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_authoring_references_json(request_json: &str) -> Result<String, JsValue> {
    project_authoring::build_project_authoring_references_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_authoring_hover_json(request_json: &str) -> Result<String, JsValue> {
    project_authoring::build_project_authoring_hover_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_authoring_completion_json(request_json: &str) -> Result<String, JsValue> {
    let request_schema = serde_json::from_str::<Map<String, JsonValue>>(request_json)
        .ok()
        .and_then(|request| request.get("schema").and_then(JsonValue::as_str).map(str::to_owned));
    if request_schema.as_deref() == Some(completion::SHARED_COMPLETION_SCHEMA) {
        return completion::build_structured_completion_json(request_json)
            .map_err(|err| JsValue::from_str(&err));
    }
    project_authoring::build_project_authoring_completion_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_authoring_rename_preview_json(request_json: &str) -> Result<String, JsValue> {
    project_authoring::build_project_authoring_rename_preview_json(request_json)
        .map_err(|err| JsValue::from_str(&err.to_json_value().to_string()))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_corpus_csv_intake_json(request_json: &str) -> Result<String, JsValue> {
    corpus_csv::build_corpus_csv_intake_json(request_json).map_err(|err| {
        JsValue::from_str(&serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_corpus_columns_json(request_json: &str) -> Result<String, JsValue> {
    crate::corpus_authoring::build_corpus_columns_json(request_json).map_err(|err| {
        JsValue::from_str(&serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_corpus_sources_json(request_json: &str) -> Result<String, JsValue> {
    crate::corpus_authoring::build_corpus_sources_json(request_json).map_err(|err| {
        JsValue::from_str(&serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_corpus_evidence_json(request_json: &str) -> Result<String, JsValue> {
    crate::corpus_authoring::build_corpus_evidence_json(request_json).map_err(|err| {
        JsValue::from_str(&serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_corpus_review_json(request_json: &str) -> Result<String, JsValue> {
    crate::corpus_authoring::build_corpus_review_json(request_json).map_err(|err| {
        JsValue::from_str(&serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_corpus_seal_json(request_json: &str) -> Result<String, JsValue> {
    crate::corpus_authoring::build_corpus_seal_json(request_json).map_err(|err| {
        JsValue::from_str(&serde_json::to_string(&err).unwrap_or_else(|_| err.to_string()))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_gaji_lock_json(source_json: &str) -> Result<String, JsValue> {
    local_project::build_project_gaji_lock_json(source_json).map_err(|err| {
        JsValue::from_str(&format!(
            "{} {}",
            err.code,
            serde_json::to_string(&err.to_json_value()).unwrap_or_else(|_| err.message.clone())
        ))
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_prepare_link_json(
    source_json: &str,
    target: &str,
    inspect_graph: bool,
    inspect_lock: bool,
) -> Result<String, JsValue> {
    local_project::build_project_prepare_link_json(source_json, target, inspect_graph, inspect_lock)
        .map_err(|err| {
            JsValue::from_str(
                &serde_json::to_string(&err.to_json_value())
                    .unwrap_or_else(|_| err.message.clone()),
            )
        })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_run_summary_json(
    source_json: &str,
    target: &str,
    inspect_graph: bool,
    inspect_lock: bool,
) -> Result<String, JsValue> {
    local_project::build_project_run_summary_with_supported_profile_json(
        source_json,
        target,
        inspect_graph,
        inspect_lock,
    )
    .map_err(|err| {
            JsValue::from_str(
                &serde_json::to_string(&err.to_json_value())
                    .unwrap_or_else(|_| err.message.clone()),
            )
        })
}

/// Product-private original ordinary recording comparison. Native custody
/// must be checked separately; no VM, End, restore, or ReplayVerified leaks.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_compare_general_original_recording_json(bundle_bytes:&[u8])->Result<String,JsValue>{
    crate::unit_wire::resumable_complete_state::ReadOnlyGeneralReplayV1::check_running(bundle_bytes)
        .map(|checked|checked.report_json()).map_err(|cause|JsValue::from_str(&cause))
}

/// RuntimeBridge/Workbench local-project variant of the same shared
/// host-resource invocation algorithm used by the native product frontdoor.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_project_run_summary_with_host_resources_json(
    source_json: &str,
    target: &str,
    inspect_graph: bool,
    inspect_lock: bool,
    host_resource_request_json: &str,
) -> Result<String, JsValue> {
    local_project::build_project_run_summary_with_supported_profile_host_resources_json(
        source_json,
        target,
        inspect_graph,
        inspect_lock,
        host_resource_request_json,
    )
    .map_err(|err| {
        JsValue::from_str(
            &serde_json::to_string(&err.to_json_value())
                .unwrap_or_else(|_| err.message.clone()),
        )
    })
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_flat_json(source: &str) -> Result<String, JsValue> {
    canon::v25_guseong_plan(source)
        .map_err(|error| JsValue::from_str(&format!("WASM canon 실패: {error}")))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_ddn(source: &str) -> Result<String, JsValue> {
    let output = canonicalize_for_wasm(source)?;
    Ok(output.ddn)
}

/// 명시적 supported source profile용 내부 candidate canon entry다.
/// stable public WASM API 또는 V1 membership을 선언하지 않는다.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_ddn_with_source_profile(
    source: &str,
    source_profile_identity: &str,
) -> Result<String, JsValue> {
    let output =
        canonicalize_for_wasm_with_supported_profile(source, source_profile_identity)?;
    Ok(output.ddn)
}

/// 검사 전용 candidate projection이다. persistent public wire/ABI가 아니다.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_model_ir_candidate_json(source: &str) -> Result<String, JsValue> {
    runtime_surface::model_ir_candidate_json_from_source(source)
        .map_err(|err| JsValue::from_str(&format!("WASM model IR 실패: {err}")))
}

/// Owner-approved bounded backend execution. The JSON wire remains a
/// versioned candidate and is not a public stable ABI.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_model_run_candidate_json(source: &str) -> Result<String, JsValue> {
    crate::model_runtime::execute_source_pretty_json(source).map_err(|err| {
        JsValue::from_str(&format!("WASM model 실행 실패: {} {}", err, err.to_json()))
    })
}

/// Source labels are provenance only; they never participate in backend
/// selection. This candidate API lets project/CLI parity bind the same label.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_model_run_candidate_json_with_source_file(
    source: &str,
    source_file: &str,
) -> Result<String, JsValue> {
    crate::model_runtime::execute_source_pretty_json_with_source_file(source, source_file).map_err(
        |err| JsValue::from_str(&format!("WASM model 실행 실패: {} {}", err, err.to_json())),
    )
}

/// Stored candidate execution evidence verifier. It never executes a fallback
/// backend and returns a structured fail-closed verdict for content tampering.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_model_execution_verify_json(report_json: &str) -> Result<String, JsValue> {
    runtime_surface::model_execution_verify_json(report_json)
        .map_err(|err| JsValue::from_str(&format!("WASM model receipt 검증 실패: {err}")))
}

#[wasm_bindgen]
pub fn wasm_canon_maegim_plan(source: &str) -> Result<String, JsValue> {
    crate::preprocess::validate_no_legacy_frontdoor_surface(source)
        .map_err(|err| JsValue::from_str(&format!("WASM canon 실패: {err}")))?;
    canon::v25_maegim_control_plan(source)
        .map_err(|err| JsValue::from_str(&format!("WASM canon 실패: {err}")))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_maegim_source_plan(source: &str, source_path: &str) -> Result<String, JsValue> {
    canon::maegim_control_plan_with_source(source, source_path)
        .map_err(|err| JsValue::from_str(&format!("WASM 채비 source plan 실패: {err}")))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_apply_maegim_source_edit(
    source: &str,
    source_path: &str,
    control_name: &str,
    value_text: &str,
) -> Result<String, JsValue> {
    canon::apply_maegim_source_edit(source, source_path, control_name, value_text)
        .map_err(|err| JsValue::from_str(&format!("WASM 채비 원문 수정 실패: {err}")))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_alrim_plan(source: &str) -> Result<String, JsValue> {
    let _ = source;
    Err(JsValue::from_str(canon::V1_ALRIM_PLAN_UNSUPPORTED))
}

fn exec_policy_map_for_v25(source: &str) -> Result<String, String> {
    if canon::has_exec_policy_surface(source) {
        runtime_surface::canonicalize_shared_source_with_supported_profile(
            source, Some("v1-core-v25"),
        )?;
    }
    Ok("{}\n".to_string())
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_exec_policy_map(source: &str) -> Result<String, JsValue> {
    exec_policy_map_for_v25(source)
        .map_err(|error| JsValue::from_str(&format!("WASM canon 실패: {error}")))
}

#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_canon_block_editor_plan(source: &str) -> Result<String, JsValue> {
    let _ = source;
    Err(JsValue::from_str(canon::V1_BLOCK_EDITOR_PLAN_UNSUPPORTED))
}

type PublicObservationSurface = crate::unit_wire::runtime_checkpoint::PublicObservationSurface;

fn inactive_debug_evidence(committed_madi: u64, state_hash: &str) -> JsonValue {
    json!({
        "schema": crate::deterministic_debug::DEBUG_EVIDENCE_SCHEMA,
        "triggered": false,
        "committed_madi": committed_madi,
        "state_hash": state_hash,
        "debug_plan_hash": "",
        "reasons": [],
    })
}

fn restored_inactive_debug_evidence(payload: &JsonValue, next_tick: u64, state_hash: &str) -> JsonValue {
    // Do not restore a live plan, a breakpoint, or arbitrary saved evidence.
    if let Some(madi) = next_tick.checked_sub(1) {
        let expected = inactive_debug_evidence(madi, state_hash);
        if payload.get("debug_pause") == Some(&expected)
            && payload["state"].get("debug_pause") == Some(&expected)
        {
            return expected;
        }
    }
    json!({"triggered": false, "reasons": []})
}

fn build_wasm_state_snapshot_v2(
    resources: JsonValue,
    param_overrides: JsonValue,
    public_observation_frames: Vec<JsonValue>,
    next_tick_id: u64,
    scene_history: JsonValue,
) -> JsonValue {
    let mut snapshot = JsonValue::Object([
        ("schema".into(), WASM_STATE_SNAPSHOT_SCHEMA_V2.into()),
        ("resource_snapshot_schema".into(), RESOURCE_SNAPSHOT_SCHEMA_V2.into()),
        ("unit_wire_schema".into(), UNIT_VALUE_WIRE_SCHEMA_V2.into()),
        ("resources".into(), resources),
        ("param_overrides".into(), param_overrides),
        ("public_observation_frames".into(), JsonValue::Array(public_observation_frames)),
        ("next_tick_id".into(), next_tick_id.into()),
        ("scene_history".into(), scene_history),
    ].into_iter().collect());
    crate::unit_wire::runtime_checkpoint::bind_snapshot_numeric_profile(&mut snapshot);
    snapshot
}

fn last_committed_madi(frames: &[JsonValue]) -> JsonValue {
    frames
        .last()
        .and_then(|frame| frame.get("committed_madi"))
        .cloned()
        .unwrap_or(JsonValue::Null)
}

fn copy_wasm_json_rows(rows: &[JsonValue]) -> Vec<JsonValue> {
    rows.iter().map(|row| crate::unit_wire::SnapshotJsonOwner::clone_from_value(row)
        .into_parent_value()).collect()
}

/// Preserve the existing response keys; copy retained metadata only through
/// the common iterative owner, including optional top/state current values.
fn attach_wasm_observation_response(
    payload: &mut crate::unit_wire::SnapshotJsonOwner, vm: &DdnWasmVm,
) {
    attach_wasm_observation_parts(payload, &vm.public_observation_trace,
        &vm.public_observation_table_projection, &vm.last_public_observations,
        &vm.last_debug_evidence);
}

fn attach_wasm_observation_parts(
    payload: &mut crate::unit_wire::SnapshotJsonOwner,
    trace: &JsonValue, table_projection: &JsonValue,
    observations: &[JsonValue], debug_evidence: &JsonValue,
) {
    for (key, value) in [
        ("public_observation_trace", trace),
        ("public_observation_table_projection", table_projection),
    ] {
        payload.value_mut()[key] = crate::unit_wire::SnapshotJsonOwner::clone_from_value(value).into_parent_value();
    }
    attach_wasm_observation_tail(payload, trace, observations, debug_evidence);
}

// A display delta is not a sealed full table. The hashes refer to the
// complete engine-owned prefix, never to the one-madi transport below.
fn attach_wasm_observation_delta(
    payload: &mut crate::unit_wire::SnapshotJsonOwner,
    trace: &JsonValue, projection: &JsonValue, madi: u64,
) {
    let current = |rows: &JsonValue| -> Vec<JsonValue> {
        rows.as_array().into_iter().flatten().rev()
            .take_while(|row| row["committed_madi"].as_u64() == Some(madi))
            .map(|row| crate::unit_wire::SnapshotJsonOwner::clone_from_value(row).into_parent_value())
            .collect::<Vec<_>>().into_iter().rev().collect()
    };
    let tables = projection["tables"].as_array().into_iter().flatten().map(|table| {
        json!({"columns": table["columns"], "rows": current(&table["rows"])})
    }).collect::<Vec<_>>();
    let frame = payload.value_mut();
    frame["observation_columns"] = trace["columns"].clone();
    frame["output_rows"] = JsonValue::Array(current(&trace["samples"]));
    frame["observation_delta"] = json!({
        "schema": "ddn.observation-delta.candidate.v1",
        "committed_madi": madi,
        "run": projection["run"],
        "presentation_state": projection["presentation_state"],
        "source_trace_hash": projection["source_trace_hash"],
        "full_projection_hash": projection["projection_hash"],
        "tables": tables,
    });
}

fn attach_wasm_observation_tail(
    payload: &mut crate::unit_wire::SnapshotJsonOwner,
    trace: &JsonValue, observations: &[JsonValue], debug_evidence: &JsonValue,
) {
    for (key, trace_key) in [("observation_columns", "columns"), ("output_rows", "samples")] {
        payload.value_mut()[key] = trace.get(trace_key)
            .map(|value| crate::unit_wire::SnapshotJsonOwner::clone_from_value(value).into_parent_value())
            .unwrap_or_else(|| JsonValue::Array(Vec::new()));
    }
    for in_state in [false, true] {
        if in_state && payload.get("state").is_none() { continue; }
        let target = if in_state { &mut payload.value_mut()["state"] } else { payload.value_mut() };
        if target.get("public_observations").is_some() {
            crate::unit_wire::replace_retained_json(&mut target["public_observations"],
                JsonValue::Array(copy_wasm_json_rows(observations)));
        }
        if target.get("debug_pause").is_some() {
            crate::unit_wire::replace_retained_json(&mut target["debug_pause"],
                crate::unit_wire::SnapshotJsonOwner::clone_from_value(debug_evidence).into_parent_value());
        }
    }
}

fn build_wasm_public_observation_surface(
    source_path: &str,
    source_bytes_sha256: &str,
    canonical_ddn_sha256: &str,
    frames: &[JsonValue],
) -> Result<PublicObservationSurface, String> {
    crate::unit_wire::runtime_checkpoint::build_public_observation_surface(
        source_path,source_bytes_sha256,canonical_ddn_sha256,frames)
}

fn append_wasm_public_observation_surface(
    vm: &DdnWasmVm,
) -> Result<PublicObservationSurface, String> {
    let frame = vm.public_observation_frames.last().ok_or_else(|| {
        "E_WASM_OBSERVATION_APPEND_FRAME_MISSING: 최신 frame이 없습니다".to_string()
    })?;
    let source_identity = format!("sha256:{}", vm.source_bytes_sha256);
    let revision_identity = format!("sha256:{}", vm.canonical_ddn_sha256);
    let evidence_path = crate::logical_source_path::for_evidence(&vm.source_path)?;
    let run_id = format!(
        "run:{}",
        runtime_surface::sha256_hex(
            format!(
                "{}\0{}\0{}\0{}",
                evidence_path,
                source_identity,
                revision_identity,
                vm.public_observation_frames.len()
            )
            .as_bytes()
        )
    );
    let delta_input = json!({
        "project_id": "",
        "run_id": run_id,
        "source_identity": source_identity,
        "revision_identity": revision_identity,
        "run_status": "completed",
        "frames": [frame],
    });
    let (trace, trace_hash, table_projection) = append_public_observation_surface(
        &vm.public_observation_trace,
        &vm.public_observation_table_projection,
        &delta_input,
    )?;
    Ok(PublicObservationSurface {
        trace:crate::unit_wire::SnapshotJsonOwner::from_value(trace),
        trace_hash,
        table_projection:crate::unit_wire::SnapshotJsonOwner::from_value(table_projection),
    })
}

struct NativeSourceBinding {authored:String,checkpoint_tick:u64,first_frame_pending:bool,first_input_receipt:Option<crate::unit_wire::SnapshotJsonOwner>,initial_reset_pending:bool,authoring_selection:String}

// Fixed same-origin Native transport only. There is deliberately no public
// constructor accepting a caller-supplied frame, permit flag or HTTP URL.
fn native_source_exchange(request:&JsonValue,catalog:Option<&crate::authored_project::registration::SavedNominalCatalogV1>)->Result<crate::unit_wire::SnapshotJsonOwner,JsValue>{
    let xhr=web_sys::XmlHttpRequest::new().map_err(|_|JsValue::from_str("E_NATIVE_SOURCE_TRANSPORT_UNAVAILABLE"))?;
    xhr.open_with_async("POST","/__ddn/vc04/source",false)?;
    xhr.set_request_header("Content-Type","application/json")?;
    xhr.send_with_opt_str(Some(&request.to_string()))?;
    let text=xhr.response_text()?.ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_RESPONSE_EMPTY"))?;
    if text.len()>8*1024*1024{return Err(JsValue::from_str("E_NATIVE_SOURCE_RESPONSE_LIMIT"));}
    let parsed=crate::unit_wire::parse_native_source_reply_json(&text,catalog).map_err(|e|JsValue::from_str(&e))?;
    if xhr.status()?!=200{return Err(JsValue::from_str(parsed["error"].as_str().unwrap_or("E_NATIVE_SOURCE_REQUEST_REJECTED")));}
    Ok(parsed)
}

#[wasm_bindgen]
pub struct DdnWasmVm {
    #[cfg(not(feature = "web-course-starter"))]
    model_source: Option<crate::model_runtime::source_session::ModelSourceSession>,
    native_source_binding:Option<NativeSourceBinding>,
    runner: DdnRunner,
    /// False while the installed source was admitted without a source profile.
    /// Such a source may be parsed but never run under silently chosen old rules.
    source_profile_selected: bool,
    saved_project_owner: Option<Arc<crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1>>,
    saved_reproduction_status: Option<&'static str>,
    world: DetNuri,
    defaults: HashMap<String, Value>,
    param_overrides: BTreeMap<String, Value>,
    committed_parameters: JsonValue,
    tick_id: u64,
    rng_seed: u64,
    view_prefixes: Vec<String>,
    input_keys_pressed: u64,
    input_last_key_name: String,
    input_pointer_x_i32: i32,
    input_pointer_y_i32: i32,
    input_dt: Fixed64,
    last_patch: Option<Patch>,
    last_bogae_projection: Option<JsonValue>,
    // Ephemeral typed point addresses; never part of world or durable snapshots.
    last_bogae_xy_point_links: Option<JsonValue>,
    display_outputs: Vec<crate::output_display::OutputDisplay>,
    j1_human_output: bool,
    integer_rational_outputs: BTreeMap<(u64, i64), String>,
    human_rational_outputs: BTreeMap<(u64, i64), String>,
    pending_ai_injections: Vec<(String, String)>,
    lang_mode: ParseMode,
    parse_warnings: Vec<DdnParseWarning>,
    configured_madi: u64,
    execution_mode_decision: ExecutionModeDecision,
    source_path: String,
    source_bytes_sha256: String,
    canonical_ddn_sha256: String,
    debug_evaluator: Option<DebugEvaluator>,
    last_debug_evidence: JsonValue,
    last_public_observations: Vec<JsonValue>,
    public_observation_frames: Vec<JsonValue>,
    public_observation_trace: JsonValue,
    public_observation_trace_hash: String,
    public_observation_table_projection: JsonValue,
    project_asset_registry: Option<Arc<crate::gate0_registry::ProjectAssetRegistry>>,
    binary_project_assets: Option<Arc<crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets>>,
}

impl DdnWasmVm {
    // Scene history holds authored placeholders, not the actual typed
    // column selectors. Recover those from a checked, unpublished replay.
    fn restore_ordinary_table_views(
        &self, staged: &mut StagedWasmStateRestore,
    ) -> Result<(Option<crate::bogae_time::TableSelectionTimeline>, Option<JsonValue>), String> {
        let Some(projection) = staged.bogae_projection.as_ref() else { return Ok((None, None)) };
        if !crate::runtime_surface::projection_may_need_table_history(Some(projection)) {
            return Ok((None, None));
        }
        let frames = staged.public_observation_frames.as_array().expect("staged observation array");
        let mut replay = self.runner.fresh_view_replay();
        let mut world = DetNuri::new();
        let direct = if staged.param_overrides.is_empty() {
            HashMap::new()
        } else {
            self.runner.direct_parameter_observations()
        };
        let mismatch = || "E_WASM_TABLE_HISTORY_MISMATCH: 저장한 입력과 세계·관찰·보기 이력이 다릅니다".to_owned();
        let mut verified = HashMap::new();
        let recording = frames.iter().any(|frame| frame.get("parameter_changes").is_some());
        let mut recorded = BTreeMap::new();
        let mut prefix = Vec::new();
        let mut recovery_work = 0usize;
        let domain = if staged.param_overrides.len() == 1 {
            staged.param_overrides.iter().next().and_then(|(name, value)| {
                if !matches!(value, Value::Fixed64(_)) || !self.runner.has_parameter_target(name) {
                    return None;
                }
                let source = self.runner.replay_control_source();
                if runtime_surface::sha256_hex(source.as_bytes()) != self.source_bytes_sha256 {
                    return None;
                }
                let plan: JsonValue = serde_json::from_str(
                    &canon::maegim_control_plan_with_source(source, &self.source_path).ok()?
                ).ok()?;
                let mut matches = plan["controls"].as_array()?.iter().filter(|c| c["name"] == *name);
                let control = matches.next()?;
                if matches.next().is_some() { return None; }
                let number = |v: &JsonValue| Fixed64::parse_decimal_exact(v.as_str()?).map(|n| n.raw_i64());
                let range = &control["range"];
                let min = number(&range["min_expr_canon"])?;
                let max = number(&range["max_expr_canon"])?;
                let step = number(&control["step_expr_canon"])?;
                if step <= 0 || min > max { return None; }
                let mut values = Vec::new();
                let mut n = min;
                while n <= max {
                    if values.len() == 16 { return None; }
                    values.push(Fixed64::from_raw_i64(n));
                    n = n.checked_add(step)?;
                }
                Some((name, values))
            })
        } else { None };
        let advance = |runner: &mut DdnRunner, world: &mut DetNuri, input: &InputSnapshot,
                       params: &BTreeMap<String, Value>| -> Result<Vec<JsonValue>, String> {
            for (name, value) in params {
                let Value::Fixed64(next) = value else { continue };
                if !recording && !direct.values().any(|key| key == name) && domain.is_none() { continue; }
                if world.world().get_resource_fixed64(name) != Some(*next) {
                    apply_param_value(world.world_mut(), runner, name, value)?;
                }
            }
            let result = runner.run_update_with_param_overrides(world.world(), input, &self.defaults, params)?;
            world.apply_patch(&result.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
            public_observation_events_json(&result.public_observations)
        };
        for (index, frame) in frames.iter().enumerate() {
            let tick = index as u64;
            let raw = &frame["input_snapshot"];
            let saved = crate::unit_wire::runtime_checkpoint::parse_input(Some(raw))?;
            let input = InputSnapshot {
                tick_id: tick, dt: saved.dt, keys_pressed: saved.keys_pressed,
                last_key_name: saved.last_key_name, pointer_x_i32: saved.pointer_x_i32,
                pointer_y_i32: saved.pointer_y_i32, frame_source: InputSource::Person,
                rng_seed: ddonirang_core::deterministic_mix::tick_seed(saved.rng_seed, tick),
                ai_injections: Vec::new(), net_events: Vec::new(),
            };
            // Reject incomplete or unsupported deliveries instead of treating
            // missing injections or an unrecorded frame as an empty input.
            if frame["committed_madi"].as_u64() != Some(tick)
                || saved.rng_seed != staged.input.rng_seed
                || serialize_input_snapshot(&input, Some(saved.rng_seed)) != *raw
                || frame["input_snapshot_sha256"] != crate::input_receipt::snapshot_sha256(&input)
            {
                return Err(mismatch());
            }
            // A saved parameter map describes the final setting, not the
            // preceding settings. Only a direct, source-bound observation
            // supplies a candidate. The full replay below remains mandatory.
            let mut step_params = None;
            let mut seen = HashMap::new();
            for event in frame["public_observations"].as_array().into_iter().flatten() {
                let Some(name) = event["source_ref"].as_str().and_then(|site| direct.get(site)) else { continue };
                if event["name"].as_str() != Some(name.as_str()) || event["dtype"] != "fixed64"
                    || event["status"] != "present" || event["unit"] != "" { continue; }
                let Some(Value::Fixed64(saved)) = staged.param_overrides.get(name) else { continue };
                let raw = event["value_canon"].as_str().ok_or_else(mismatch)?;
                let value = Fixed64::parse_decimal_exact(raw).ok_or_else(mismatch)?;
                // Multiple direct reads in one frame must agree on the candidate.
                // The replay still compares every event, in order, including its source.
                if let Some(previous) = seen.insert(name, value) {
                    if previous != value { return Err(mismatch()); }
                    continue;
                }
                if value != *saved {
                    step_params.get_or_insert_with(|| staged.param_overrides.clone())
                        .insert(name.clone(), Value::Fixed64(value));
                }
            }
            // A new history uses only its own deltas. Never combine it
            // with guesses or observed values from an older history.
            let key = frame["state_hash"].as_str().ok_or_else(mismatch)?;
            if let Some(delta) = frame.get("parameter_changes") {
                if !recording { return Err(mismatch()); }
                let changes = parse_param_overrides(delta)?;
                if changes.is_empty() { return Err(mismatch()); }
                for (name, value) in changes {
                    if !self.runner.has_parameter_target(&name)
                        || recorded.get(&name) == Some(&value) { return Err(mismatch()); }
                    recorded.insert(name, value);
                }
            }
            let earlier = if seen.is_empty() { verified.get(key) } else { None };
            let params = if recording { &recorded } else {
                step_params.as_ref().or(earlier).unwrap_or(&staged.param_overrides)
            };
            let mut chosen = params.clone();
            let agrees = |world: &DetNuri, events: &Vec<JsonValue>| {
                frame["state_hash"] == current_state_hash(world, &self.view_prefixes)
                    && frame["public_observations"].as_array() == Some(events)
            };
            let observations = advance(&mut replay, &mut world, &input, params)?;
            if !agrees(&world, &observations) {
                if recording { return Err(mismatch()); }
                let Some((name, values)) = &domain else { return Err(mismatch()) };
                if !seen.is_empty() { return Err(mismatch()); }
                let mut match_result = None;
                for number in values {
                    if matches!(params.get(*name), Some(Value::Fixed64(n)) if n == number) { continue; }
                    recovery_work = recovery_work.saturating_add(index + 1);
                    if recovery_work > 256 { return Err(mismatch()); }
                    let mut candidate = self.runner.fresh_view_replay();
                    let mut candidate_world = DetNuri::new();
                    for (prior_input, prior_params) in &prefix {
                        advance(&mut candidate, &mut candidate_world, prior_input, prior_params)?;
                    }
                    let mut trial = params.clone();
                    trial.insert((*name).clone(), Value::Fixed64(*number));
                    let events = advance(&mut candidate, &mut candidate_world, &input, &trial)?;
                    if agrees(&candidate_world, &events) {
                        if match_result.is_some() { return Err(mismatch()); }
                        match_result = Some((candidate, candidate_world, trial));
                    }
                }
                let Some((runner, state, parameters)) = match_result else { return Err(mismatch()) };
                replay = runner;
                world = state;
                chosen = parameters;
            }
            prefix.push((input, chosen));
            if let Some(changed) = step_params {
                verified.insert(key, changed);
            }
        }
        if staged.tick_id != frames.len() as u64
            || world.world().state_hash() != staged.world.world().state_hash()
            || !replay.bogae_history_for_resume().same_execution_history(&staged.scene_history)
        {
            return Err(mismatch());
        }
        let Some(history) = replay.table_selection_history_for_rollback() else {
            // An ordinary empty plane can share the placeholder's shape.
            return Ok((None, None));
        };
        let cursor = staged.tick_id.checked_sub(1).ok_or_else(mismatch)?;
        let selected = history.resolve_committed(cursor, projection)?;
        if selected.is_empty() { return Ok((Some(history), None)); }
        let (resolved, links) = crate::bogae_time::resolve_typed_result_tables_with_point_links(
            projection, frames, &format!("sha256:{}", self.source_bytes_sha256),
            &format!("sha256:{}", self.canonical_ddn_sha256), &selected, None,
        )?;
        staged.bogae_projection = Some(crate::unit_wire::SnapshotJsonOwner::from_value(resolved));
        Ok((Some(history), links))
    }

    fn restore_runtime_state(&mut self, state_json: &str) -> Result<JsValue, JsValue> {
        self.require_ordinary_vm()?;
        if self.native_source_binding.is_some(){return Err(JsValue::from_str("E_NATIVE_SOURCE_RESTORE_REQUIRES_REOPEN"));}
        self.restore_state_with_complete_frame(state_json,None)
    }

    /// Same raw project, actual protected Native owner and the exact binary
    /// checkpoint. Standalone/Node source readback cannot take this route.
    fn from_native_project_connected(authored:&str,restore_only:bool)->Result<DdnWasmVm,JsValue>{
        let mut request=json!({"operation":"connect","authored_project_json_utf8":authored});
        if restore_only {request["restore_only"]=json!(true);}
        let reply=native_source_exchange(&request,None)?;
        if restore_only&&reply["first_frame_pending"].as_bool()!=Some(false) {
            return Err(JsValue::from_str("E_NATIVE_SOURCE_RESTORE_REPLY"));
        }
        Self::from_native_project_reply(authored,reply)
    }
    fn from_native_project_reply(authored:&str,reply:crate::unit_wire::SnapshotJsonOwner)->Result<DdnWasmVm,JsValue>{
        let text=|key:&str|reply[key].as_str().ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_RESPONSE_FIELDS"));
        let artifact=text("saved_artifact_json_utf8")?;
        let parent=decode_storage_lineage(text("parent_hex")?,false)?;
        let revision=decode_storage_lineage(text("revision_hex")?,false)?;
        let snapshot=hex::decode(text("snapshot_hex")?).map_err(|_|JsValue::from_str("E_NATIVE_SOURCE_FRAME"))?;
        let bytes=crate::unit_wire::project_runtime_attachment::check_bytes(artifact.as_bytes()).map_err(|e|JsValue::from_str(&e))?;
        let owned=crate::unit_wire::project_runtime_attachment::restore_saved_runtime_payload(&bytes).map_err(|e|JsValue::from_str(&e))?;
        if owned.project().save().map_err(|e|JsValue::from_str(&e))?!=authored{return Err(JsValue::from_str("E_NATIVE_SOURCE_SOURCE_CHANGED"));}
        let pesi=crate::project_snapshot_identity::current::issue_saved_project(&owned).map_err(|e|JsValue::from_str(&e))?;
        let layout=crate::unit_wire::check_resumable_complete_state_layout_v2(&snapshot,pesi.pesi().as_raw())
            .map_err(|e|JsValue::from_str(&format!("E_NATIVE_SOURCE_FRAME: {e:?}")))?;
        let context=crate::unit_wire::project_runtime_attachment::check_saved_revision_context_with_frame(&bytes,&owned,&parent,&revision,layout.world)
            .map_err(|e|JsValue::from_str(&e))?;
        let descriptor=crate::unit_wire::resumable_complete_state::rebuild_general_complete_state_source_candidate(&layout,&context)
            .map_err(|e|JsValue::from_str(&format!("E_NATIVE_SOURCE_SUPPLY: {e:?}")))?;
        let bootstrap=crate::unit_wire::subject_execution::SubjectExecutionStage::from_recorded_initial(&owned,&descriptor.initial_world)
            .map_err(|e|JsValue::from_str(&e))?;
        let mut candidate=build_saved_authored_project_vm(Arc::new(owned.clone()))?;
        if let Some(stage)=bootstrap{candidate.runner.bind_subject_bootstrap(stage);}
        candidate.restore_state_with_complete_frame(context.runtime_state(),Some(layout.world))?;
        if runtime_surface::projection_may_need_table_history(candidate.last_bogae_projection.as_ref()) {
            // A serialized scene is presentation data, never a typed selection
            // capability. Rebuild it from the already checked original source,
            // initial subject material and actual consumed Native input prefix.
            let rows=crate::unit_wire::resumable_complete_state::decode_general_processed_inputs(
                layout.supplies[4],descriptor.initial_tick,descriptor.base_rng_seed)
                .map_err(|e|JsValue::from_str(&format!("E_NATIVE_SOURCE_TABLE_HISTORY_INPUT: {e:?}")))?;
            let bootstrap=crate::unit_wire::subject_execution::SubjectExecutionStage::from_recorded_initial(&owned,&descriptor.initial_world)
                .map_err(|e|JsValue::from_str(&e))?;
            let history=runtime_surface::rebuild_native_table_history(&owned,&rows,descriptor.initial_tick,
                descriptor.base_rng_seed,descriptor.age,bootstrap.as_ref(),candidate.world.world(),
                candidate.runner.bogae_history_for_resume()).map_err(|e|JsValue::from_str(&e))?;
            if let (Some(history),Some(projection))=(&history,&candidate.last_bogae_projection) {
                let cursor=last_committed_madi(&candidate.public_observation_frames).as_u64()
                    .ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_TABLE_HISTORY_INPUT: 복원 마디가 없습니다"))?;
                let selections=history.resolve_committed(cursor,projection)
                    .map_err(|e|JsValue::from_str(&e))?;
                if !selections.is_empty() {
                    let (resolved,links)=crate::bogae_time::resolve_typed_result_tables_with_point_links(projection,
                        &candidate.public_observation_frames,
                        &format!("sha256:{}",candidate.source_bytes_sha256),
                        &format!("sha256:{}",candidate.canonical_ddn_sha256),&selections,None)
                        .map_err(|e|JsValue::from_str(&e))?;
                    candidate.last_bogae_xy_point_links = links;
                    if let Some(previous)=candidate.last_bogae_projection.replace(resolved) {
                        drop(crate::unit_wire::SnapshotJsonOwner::from_value(previous));
                    }
                }
            }
            candidate.runner.restore_table_selection_history_after_rollback(history);
        }
        let first_frame_pending=reply["first_frame_pending"].as_bool().ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_RESPONSE_FIELDS"))?;
        let first_input_receipt=if first_frame_pending {
            let receipt=&reply["first_input_receipt"];
            let delivered=crate::input_receipt::parse_receipt_snapshot(receipt).map_err(|e|JsValue::from_str(&e))?;
            let inputs=crate::unit_wire::resumable_complete_state::decode_general_processed_inputs(layout.supplies[4],descriptor.initial_tick,descriptor.base_rng_seed)
                .map_err(|e|JsValue::from_str(&format!("E_NATIVE_SOURCE_INPUT_RECEIPT: {e:?}")))?;
            let actual=inputs.last().ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_INPUT_RECEIPT"))?;
            if delivered.tick_id.checked_add(1)!=Some(candidate.tick_id)||crate::input_receipt::snapshot_sha256(&delivered)!=crate::input_receipt::snapshot_sha256(&actual.input) {
                return Err(JsValue::from_str("E_NATIVE_SOURCE_INPUT_RECEIPT"));
            }
            Some(crate::unit_wire::SnapshotJsonOwner::clone_from_value(receipt))
        }else{None};
        candidate.native_source_binding=Some(NativeSourceBinding{authored:authored.into(),checkpoint_tick:candidate.tick_id,
            first_frame_pending,first_input_receipt,initial_reset_pending:true,authoring_selection:reply["authoring_selection"].to_string()});
        Ok(candidate)
    }
    #[cfg(not(feature = "web-course-starter"))]
    fn install_model_source(&mut self, source: &str, path: &str, profile: crate::ddn_runtime::SupportedSourceProfile) -> Result<(), JsValue> {
        if self.native_source_binding.is_some() || self.saved_project_owner.is_some() {
            return Err(JsValue::from_str("E_MODEL_SOURCE_BOUND_WORLD: 세계 실행과 모형 원문 실험을 바꿔 연결할 수 없습니다"));
        }
        let candidate = crate::model_runtime::source_session::ModelSourceSession::prepare(source, path, profile)
            .map_err(|error| JsValue::from_str(&error))?;
        self.source_bytes_sha256 = runtime_surface::sha256_hex(source.as_bytes());
        self.canonical_ddn_sha256 = runtime_surface::sha256_hex(candidate.canonical().as_bytes());
        self.source_path = path.into();
        self.configured_madi = 1;
        self.parse_warnings.clear();
        self.debug_evaluator = None;
        self.binary_project_assets = None;
        self.project_asset_registry = None;
        self.clear_retained_observation_json();
        self.param_overrides.clear();
        self.pending_ai_injections.clear();
        self.tick_id = 0;
        self.rng_seed = 0;
        self.input_keys_pressed = 0;
        self.input_last_key_name.clear();
        self.input_pointer_x_i32 = 0;
        self.input_pointer_y_i32 = 0;
        self.input_dt = crate::input_receipt::alpha_host_dt();
        self.last_patch = None;
        self.display_outputs.clear();
        self.j1_human_output = false;
        self.integer_rational_outputs.clear();
        self.human_rational_outputs.clear();
        self.model_source = Some(candidate);
        Ok(())
    }

    fn retain_display_outputs(
        &mut self,
        rows: Vec<crate::output_display::OutputDisplay>,
        rationals: &[Option<crate::output_display::CapturedExactNumber>],
        resources: &JsonValue,
    ) {
        retain_wasm_display_outputs(self.j1_human_output, &mut self.display_outputs,
            &mut self.integer_rational_outputs, &mut self.human_rational_outputs,
            rows, rationals, resources);
    }

    fn attach_display_outputs(&self, payload: &mut JsonValue) {
        attach_wasm_display_outputs(payload, &self.display_outputs, &self.integer_rational_outputs);
    }
    fn require_ordinary_vm(&self) -> Result<(), JsValue> {
        #[cfg(not(feature = "web-course-starter"))]
        if self.model_source.is_some() {
            return Err(JsValue::from_str("E_MODEL_SOURCE_OPERATION_UNSUPPORTED: 모형 원문의 조건을 직접 고친 뒤 새 실험을 실행하세요. 세계 상태 저장은 지원하지 않습니다"));
        }
        Ok(())
    }
    fn clear_retained_observation_json(&mut self) {
        self.committed_parameters = json!({});
        crate::unit_wire::clear_retained_json_option(&mut self.last_bogae_projection);
        crate::unit_wire::clear_retained_json_option(&mut self.last_bogae_xy_point_links);
        crate::unit_wire::clear_retained_json_rows(&mut self.last_public_observations);
        crate::unit_wire::clear_retained_json_rows(&mut self.public_observation_frames);
        crate::unit_wire::replace_retained_json(&mut self.public_observation_trace, JsonValue::Null);
        crate::unit_wire::replace_retained_json(&mut self.public_observation_table_projection, JsonValue::Null);
    }
}

impl Drop for DdnWasmVm {
    fn drop(&mut self) {
        self.clear_retained_observation_json();
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence, JsonValue::Null);
    }
}

fn update_wasm_logic_with_supported_source_profile(
    vm: &mut DdnWasmVm,
    source: &str,
    source_profile_identity: &str,
    source_path: Option<&str>,
) -> Result<(), JsValue> {
    vm.runner.validate_lifecycle_source_replacement().map_err(|error|JsValue::from_str(&error))?;
    let profile = resolve_supported_source_profile(Some(source_profile_identity))
        .map_err(|error| JsValue::from_str(&format!("{}: {}", error.code, error.message)))?;
    let path=match source_path {Some(path)=>require_wasm_source_path(path)?.to_owned(),None=>vm.source_path.clone()};
    check_wasm_source_size(source, &path)?;
    if ddonirang_lang::has_model_surface(source) {
        #[cfg(not(feature = "web-course-starter"))]
        return vm.install_model_source(source, &path, profile);
        #[cfg(feature = "web-course-starter")]
        return Err(JsValue::from_str("E_WEB_FULL_RUNTIME_REQUIRED: 모형 원문은 전체 웹 실행기에서 열어 주세요"));
    }
    if let Some(error) = runtime_surface::maegim_execution_rejection(source, &path) {
        return Err(web_public_diagnostic(error.to_json_value()));
    }
    let mut program = DdnProgram::from_supported_source_profile_diagnostic(
        source, &path, vm.lang_mode, profile, crate::ddn_runtime::default_age_target(),
    ).map_err(|error|web_public_diagnostic(error.to_json_value()))?;
    if let Some(mut diagnostic) = source_analysis::authored_static_rejection(
        &program, &path, source,
    ) {
        diagnostic.phase = "source_type_check";
        return Err(web_public_diagnostic(diagnostic.to_json_value()));
    }
    program.prepare_temporary_source_execution().map_err(|error|JsValue::from_str(&error))?;
    let canonical_ddn = program.canonical_ddn();
    let configured_madi = program.configured_madi().unwrap_or(0);
    let execution_mode_decision = program.execution_mode_decision();
    let parse_warnings = program.parse_warnings().to_vec();
    let runner = new_wasm_source_runner(program, source, &path)?;
    #[cfg(not(feature = "web-course-starter"))]
    { vm.model_source = None; }
    vm.source_path=path;
    vm.configured_madi = configured_madi;
    vm.execution_mode_decision = execution_mode_decision;
    vm.parse_warnings = parse_warnings;
    if vm.binary_project_assets.take().is_some() { vm.project_asset_registry = None; }
    vm.runner = runner;
    vm.source_profile_selected = true;
    vm.j1_human_output = profile == crate::ddn_runtime::SupportedSourceProfile::V1CoreV25JaBaseR1;
    vm.saved_project_owner = None;
    vm.saved_reproduction_status = None;
    vm.runner
        .set_project_asset_registry(vm.project_asset_registry.clone());
    vm.source_bytes_sha256 = runtime_surface::sha256_hex(source.as_bytes());
    vm.canonical_ddn_sha256 = runtime_surface::sha256_hex(canonical_ddn.as_bytes());
    vm.debug_evaluator = None;
    crate::unit_wire::replace_retained_json(&mut vm.last_debug_evidence, json!({"triggered": false, "reasons": []}));
    reset_wasm_public_observation_surface(vm).map_err(|error| JsValue::from_str(&error))?;
    Ok(())
}

fn retain_wasm_display_outputs(
    j1_human_output: bool,
    display_outputs: &mut Vec<crate::output_display::OutputDisplay>,
    integer_rational_outputs: &mut BTreeMap<(u64, i64), String>,
    human_rational_outputs: &mut BTreeMap<(u64, i64), String>,
    rows: Vec<crate::output_display::OutputDisplay>,
    rationals: &[Option<crate::output_display::CapturedExactNumber>],
    resources: &JsonValue,
) {
    if j1_human_output {
        crate::output_display::record_rational_overrides(
            integer_rational_outputs, &rows, rationals, false,
            |ratio| ratio.is_integer().then(|| ratio.numer().to_string()),
        );
    }
    crate::output_display::record_rational_overrides(
        human_rational_outputs, &rows, rationals, true,
        |ratio| Some(ddonirang_numeric::rational_display::human_text(ratio)),
    );
    display_outputs.extend(rows);
    crate::output_display::retain_current(display_outputs, resources);
    if !integer_rational_outputs.is_empty() {
        crate::output_display::retain_rational_overrides(integer_rational_outputs, display_outputs);
    }
    if !human_rational_outputs.is_empty() {
        crate::output_display::retain_rational_overrides(human_rational_outputs, display_outputs);
    }
}

fn attach_wasm_display_outputs(
    payload: &mut JsonValue, display_outputs: &[crate::output_display::OutputDisplay],
    integer_rational_outputs: &BTreeMap<(u64, i64), String>,
) {
    if integer_rational_outputs.is_empty() {
        crate::output_display::attach(payload, display_outputs);
        return;
    }
    let mut rows = display_outputs.to_vec();
    for row in &mut rows {
        if let Some(text) = integer_rational_outputs.get(&(row.madi, row.line_no)) {
            row.text.clone_from(text);
        }
    }
    crate::output_display::attach(payload, &rows);
}

fn stage_wasm_public_observation_surface(
    vm: &DdnWasmVm,
    views: Option<&crate::bogae_projection::BoundTableSelections>,
) -> Result<PublicObservationSurface, String> {
    if views.is_some_and(|views| views.bar_selections().next().is_some()) {
        // Missing heights and their known unit belong to the entire owned prefix.
        // A delta containing only the missing row cannot supply that prior column.
        return crate::unit_wire::runtime_checkpoint::build_public_observation_surface_for_views(
            &vm.source_path,
            &vm.source_bytes_sha256,
            &vm.canonical_ddn_sha256,
            &vm.public_observation_frames,
            views,
        );
    }
    if vm.public_observation_frames.is_empty() {
        build_wasm_public_observation_surface(
            &vm.source_path,
            &vm.source_bytes_sha256,
            &vm.canonical_ddn_sha256,
            &vm.public_observation_frames,
        )
    } else {
        append_wasm_public_observation_surface(vm)
    }
}

fn publish_wasm_public_observation_surface(vm: &mut DdnWasmVm, surface: PublicObservationSurface) {
    crate::unit_wire::replace_retained_json(&mut vm.public_observation_trace, surface.trace.into_parent_value());
    vm.public_observation_trace_hash = surface.trace_hash;
    crate::unit_wire::replace_retained_json(&mut vm.public_observation_table_projection, surface.table_projection.into_parent_value());
}

fn reset_wasm_public_observation_surface(vm: &mut DdnWasmVm) -> Result<(), String> {
    vm.clear_retained_observation_json();
    vm.display_outputs.clear();
    vm.integer_rational_outputs.clear();
    vm.human_rational_outputs.clear();
    let surface = stage_wasm_public_observation_surface(vm, None)?;
    publish_wasm_public_observation_surface(vm, surface);
    Ok(())
}

struct RestoredInputState {
    keys_pressed: u64,
    last_key_name: String,
    pointer_x_i32: i32,
    pointer_y_i32: i32,
    rng_seed: u64,
    dt: Fixed64,
}

type StagedWasmStateRestore = crate::unit_wire::runtime_checkpoint::StagedRuntimeState;

fn require_schema(
    object: &Map<String, JsonValue>,
    key: &str,
    expected: &str,
    code: &str,
) -> Result<(), String> {
    let actual = object.get(key).and_then(JsonValue::as_str);
    if actual != Some(expected) {
        return Err(format!(
            "{code}: expected {expected}, got {}",
            actual.unwrap_or("<missing>")
        ));
    }
    Ok(())
}

fn parse_restored_input(payload: Option<&JsonValue>) -> Result<RestoredInputState, String> {
    let Some(payload) = payload else {
        return Err("E_INPUT_RECORD_LEGACY_UNSUPPORTED: 입력 기록이 없어 정확한 dt를 확인할 수 없습니다".into());
    };
    let JsonValue::Object(obj) = payload else {
        return Err("E_WASM_STATE_INPUT_INVALID: state.input은 object여야 합니다".to_string());
    };
    let parse_u64 = |key: &str| -> Result<Option<u64>, String> {
        obj.get(key)
            .map(|value| {
                json_to_u64(value)
                    .ok_or_else(|| format!("E_WASM_STATE_INPUT_INVALID: state.input.{key}"))
            })
            .transpose()
    };
    let parse_i32 = |key: &str| -> Result<Option<i32>, String> {
        obj.get(key)
            .map(|value| {
                json_to_i32(value)
                    .ok_or_else(|| format!("E_WASM_STATE_INPUT_INVALID: state.input.{key}"))
            })
            .transpose()
    };
    let last_key_name = match obj.get("last_key_name") {
        Some(JsonValue::String(value)) => value.clone(),
        Some(_) => {
            return Err(
                "E_WASM_STATE_INPUT_INVALID: state.input.last_key_name은 string이어야 합니다"
                    .to_string(),
            )
        }
        None => String::new(),
    };
    let dt = crate::input_receipt::parse_recorded_dt(payload)?;
    Ok(RestoredInputState {
        keys_pressed: parse_u64("keys_pressed")?.unwrap_or(0),
        last_key_name,
        pointer_x_i32: parse_i32("pointer_x_i32")?.unwrap_or(0),
        pointer_y_i32: parse_i32("pointer_y_i32")?.unwrap_or(0),
        rng_seed: obj.get("rng_base_seed").and_then(crate::input_receipt::parse_exact_u64_text)
            .ok_or("E_WASM_STATE_INPUT_INVALID: state.input.rng_base_seed는 정확한 정본 글이어야 합니다")?,
        dt,
    })
}

fn stage_wasm_state_restore(
    payload: &JsonValue,
    source_path: &str,
    source_bytes_sha256: &str,
    canonical_ddn_sha256: &str,
) -> Result<StagedWasmStateRestore, String> {
    crate::unit_wire::runtime_checkpoint::stage_runtime_state(
        payload,source_path,source_bytes_sha256,canonical_ddn_sha256)
}

fn build_wasm_vm_from_program(
    mut program: DdnProgram,
    source: &str,
    source_path: &str,
    execution_mode_decision: ExecutionModeDecision,
) -> Result<DdnWasmVm, JsValue> {
        program.prepare_temporary_source_execution().map_err(|error|JsValue::from_str(&error))?;
        let configured_madi = program.configured_madi().unwrap_or(0);
        let parse_warnings = program.parse_warnings().to_vec();
        let prepared = if program.sealed_project_sources().is_some() || program.nominal_source_registration().is_some() {
            runtime_surface::prepare_supported_source_for_execution_with_program(source,source_path,&program)
                .map_err(|error|JsValue::from_str(&format!("{}: {}",error.code,error.message)))?
        } else {
            runtime_surface::prepare_source_for_execution(source)
                .map_err(|err|JsValue::from_str(&format!("WASM preprocess 실패: {err}")))?
        };
        let source_bytes_sha256 = runtime_surface::sha256_hex(source.as_bytes());
        let canonical_ddn_sha256 = runtime_surface::sha256_hex(prepared.canonical_ddn.as_bytes());
        let observation_surface = build_wasm_public_observation_surface(
            source_path,
            &source_bytes_sha256,
            &canonical_ddn_sha256,
            &[],
        )
        .map_err(|err| JsValue::from_str(&err))?;
        let mut defaults = HashMap::new();
        seed_bogae_defaults(&mut defaults);
        Ok(DdnWasmVm {
            runner: new_wasm_source_runner(program, source, source_path)?,
            source_profile_selected: true,
            saved_project_owner: None,
            saved_reproduction_status: None,
            native_source_binding:None,
            #[cfg(not(feature = "web-course-starter"))]
            model_source:None,
            world: DetNuri::new(),
            defaults,
            param_overrides: BTreeMap::new(),
            committed_parameters: json!({}),
            tick_id: 0,
            rng_seed: 0,
            view_prefixes: DEFAULT_VIEW_PREFIXES
                .iter()
                .map(|prefix| (*prefix).to_string())
                .collect(),
            input_keys_pressed: 0,
            input_last_key_name: String::new(),
            input_pointer_x_i32: 0,
            input_pointer_y_i32: 0,
            input_dt: crate::input_receipt::alpha_host_dt(),
            last_patch: None,
            last_bogae_projection: None,
            last_bogae_xy_point_links: None,
            display_outputs: Vec::new(),
            j1_human_output: false,
            integer_rational_outputs: BTreeMap::new(),
            human_rational_outputs: BTreeMap::new(),
            pending_ai_injections: Vec::new(),
            lang_mode: ParseMode::Strict,
            parse_warnings,
            configured_madi,
            execution_mode_decision,
            source_path: source_path.to_string(),
            source_bytes_sha256,
            canonical_ddn_sha256,
            debug_evaluator: None,
            last_debug_evidence: json!({"triggered": false, "reasons": []}),
            last_public_observations: Vec::new(),
            public_observation_frames: Vec::new(),
            public_observation_trace: observation_surface.trace.into_parent_value(),
            public_observation_trace_hash: observation_surface.trace_hash,
            public_observation_table_projection: observation_surface.table_projection.into_parent_value(),
            project_asset_registry: None,
            binary_project_assets: None,
        })
}

/// Internal candidate restore: no public JSON admission or live-VM mutation.
/// The saved-source owner supplies the typed capture after revision admission.
pub(crate) fn restore_saved_v25_candidate(
    capture: crate::source_snapshot_admission::SourceCapture,
    source_path: &str,
    state_json: &str,
    resource_snapshot_json: &str,
) -> Result<DdnWasmVm, JsValue> {
    crate::unit_wire::project_runtime_attachment::check_runtime_resource_binding(
        state_json, resource_snapshot_json,
    ).map_err(|err| JsValue::from_str(&err))?;
    let source_path = require_wasm_source_path(source_path)?;
    let program = DdnProgram::from_sealed_supported_source_profile_with_mode(
        capture.clone(), source_path, ParseMode::Strict,
        crate::ddn_runtime::SupportedSourceProfile::V1CoreV25,
        crate::ddn_runtime::default_age_target(),
    ).map_err(|err| JsValue::from_str(&err))?;
    source_analysis::validate_program_for_execution(program.canonical_program())
        .map_err(|err| JsValue::from_str(&err))?;
    let prepared = runtime_surface::prepare_source_for_execution(capture.text())
        .map_err(|err| JsValue::from_str(&err))?;
    let mut candidate = build_wasm_vm_from_program(
        program, capture.text(), source_path, prepared.execution_mode_decision,
    )?;
    candidate.restore_runtime_state(state_json)?;
    crate::source_snapshot_admission::retain_verified_replay(&[&capture])
        .map_err(|error|JsValue::from_str(&format!("E_SOURCE_ADMISSION_CUSTODY: {error:?}")))?;
    Ok(candidate)
}

/// Project restore uses the linked execution unit and the root-resolved start.
/// The public artifact entrypoint calls this only after source, payload and
/// revision/PESI checks. No existing VM is mutated while building a candidate.
pub(crate) fn restore_saved_v25_project_candidate(
    context: &crate::unit_wire::project_runtime_attachment::SourceBoundSavedRuntimeAttachment<'_>,
) -> Result<DdnWasmVm, JsValue> {
    let owned=context.owned();
    let state_json=context.runtime_state();
    let resource_snapshot_json=context.resource_snapshot();
    let catalog=owned.registration().map(|registration|registration.saved_nominal_catalog(owned))
        .transpose().map_err(|err|JsValue::from_str(&err))?;
    crate::unit_wire::project_runtime_attachment::check_runtime_resource_binding_with_catalog(
        state_json,resource_snapshot_json,catalog.as_ref(),
    ).map_err(|err|JsValue::from_str(&err))?;
    let mut candidate=build_saved_authored_project_vm(Arc::new(owned.clone()))?;
    candidate.restore_runtime_state(state_json)?;
    candidate.saved_reproduction_status = Some(context.reproduction_status());
    // Saved presentation is only a hint that a graph existed. It cannot
    // authorize publishing a typed selection without checked input replay.
    if candidate.last_bogae_projection.as_ref().is_some_and(|restored| {
        crate::runtime_surface::projection_may_need_table_history(Some(restored))
    }) {
        let saved = context.parse_runtime().map_err(|error| JsValue::from_str(&error))?;
        if saved_xy_projection_lost(&saved.into_parent_value()["bogae_projection"], candidate.last_bogae_projection.as_ref()) {
            return Err(JsValue::from_str(
                "E_PROJECT_RUNTIME_XY_HISTORY_REQUIRED: 저장한 좌표 보기의 선택 이력을 복원할 수 없습니다. 원문을 열어 다시 실행하세요.",
            ));
        }
    }
    let captures=owned.sources().captures().iter().map(|(_,capture)|capture).collect::<Vec<_>>();
    crate::source_snapshot_admission::retain_verified_replay(&captures)
        .map_err(|error|JsValue::from_str(&format!("E_SOURCE_ADMISSION_CUSTODY: {error:?}")))?;
    Ok(candidate)
}

fn saved_xy_projection_lost(saved: &JsonValue, restored: Option<&JsonValue>) -> bool {
    if saved["status"] != "ready" {
        return false;
    }
    fn graph(owner: &JsonValue) -> bool {
        owner["view"]["spatial_profile"] == "plane2"
            && owner["view"]["table_projection"]["schema"] == "ddn.public_observation_table_projection.v2"
    }
    fn owners(projection: &JsonValue) -> impl Iterator<Item = &JsonValue> {
        projection["candidates"].as_array().into_iter().flatten().flat_map(|candidate| {
            let artifact = &candidate["artifact"];
            std::iter::once(artifact).chain(artifact["relations"].as_array().into_iter().flatten())
        })
    }
    owners(saved).filter(|owner| graph(owner)).any(|saved_owner| {
        !restored.into_iter().flat_map(owners).any(|restored_owner| {
            graph(restored_owner)
                && restored_owner["identity"] == saved_owner["identity"]
                && restored_owner["resolved_madi"] == saved_owner["resolved_madi"]
                && restored_owner["view"] == saved_owner["view"]
        })
    })
}

fn build_saved_authored_project_vm(
    owned:Arc<crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1>,
) -> Result<DdnWasmVm,JsValue> {
    // Prove the supported local-only closure before publishing any candidate.
    crate::project_snapshot_identity::current::issue_saved_project(&owned)
        .map_err(|error|JsValue::from_str(&error))?;
    let saved=owned.sources();
    let mut diagnostic = None;
    let mut program = DdnProgram::from_saved_v25_project_with_mode_diagnostic(
        saved.clone(), ParseMode::Strict, crate::ddn_runtime::default_age_target(),
        Some(&mut diagnostic),
    ).map_err(|message| {
        JsValue::from_str(&diagnostic.map(|error| error.to_json_value().to_string()).unwrap_or(message))
    })?;
    program.bind_registered_project_context(&owned)
        .map_err(|err|JsValue::from_str(&err))?;
    source_analysis::validate_program_for_execution(program.canonical_program())
        .map_err(|err|JsValue::from_str(&err))?;
    let source=&saved.preparation().source;
    let source_path=require_wasm_source_path(&saved.preparation().target_path)?;
    let prepared=runtime_surface::prepare_supported_source_for_execution_with_program(source,source_path,&program)
        .map_err(|error|JsValue::from_str(&format!("{}: {}",error.code,error.message)))?;
    let mut candidate=build_wasm_vm_from_program(
        program,source,source_path,prepared.execution_mode_decision,
    )?;
    candidate.configure_project_entry(saved.entry_declaration().name())?;
    let project=owned.project();
    if project.schema==crate::authored_project::SCHEMA_V2
        || project.authored_identity.modules.iter().any(|module|!module.compositions.is_empty()) {
        let artifact=project.save().map_err(|err|JsValue::from_str(&err))?;
        candidate.configure_authored_bogae(&artifact)?;
    }
    candidate.saved_project_owner=Some(owned);
    Ok(candidate)
}

fn decode_storage_lineage(text:&str,allow_empty:bool) -> Result<Vec<u8>,JsValue> {
    if (text.is_empty()&&!allow_empty) || text.len()>8192 || text.len()%2!=0
        || !text.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)) {
        return Err(JsValue::from_str("E_PROJECT_RUNTIME_STORAGE_LINEAGE: 저장 이력 정체가 정본이 아닙니다"));
    }
    hex::decode(text).map_err(|_|JsValue::from_str("E_PROJECT_RUNTIME_STORAGE_LINEAGE"))
}

#[wasm_bindgen]
impl DdnWasmVm {
    #[cfg(not(feature = "web-course-starter"))]
    pub fn from_native_project_json(authored:&str,restore_only:Option<bool>)->Result<DdnWasmVm,JsValue>{
        Self::from_native_project_connected(authored,restore_only.unwrap_or(false))
    }
    /// Only an explicit Run action requests consumption. Selection JSON is
    /// untrusted locator data; the Native protected owner issues the permit.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn from_native_project_json_for_new_run(authored:&str,selection_json:&str)->Result<DdnWasmVm,JsValue>{
        let selection:crate::runtime_surface::NativeAuthoringSelection=serde_json::from_str(selection_json)
            .map_err(|_|JsValue::from_str("E_NATIVE_SOURCE_SELECTION_FIELDS"))?;
        let reply=native_source_exchange(&json!({"operation":"new_run","authored_project_json_utf8":authored,
            "authoring_selection":selection,"seed":"0"}),None)?;
        Self::from_native_project_reply(authored,reply)
    }
    pub fn native_source_selection_json(&self)->String{
        self.native_source_binding.as_ref().map(|binding|binding.authoring_selection.clone()).unwrap_or_else(||"null".into())
    }
    /// Explicit project execution retains exactly the captures that this VM
    /// executes. Saving does not reread source or allocate replacement ordinals.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn from_authored_project_json(artifact_json:&str) -> Result<DdnWasmVm,JsValue> {
        let mut diagnostic=None;
        let owner=crate::project_revision_envelope_supply::admit_fresh_authored_project_with_diagnostic(artifact_json.as_bytes(),Some(&mut diagnostic))
            .map_err(|message|JsValue::from_str(&diagnostic.map(|d|d.to_json_value().to_string()).unwrap_or(message)))?;
        build_saved_authored_project_vm(Arc::new(owner))
    }

    pub fn is_native_source_bound(&self)->bool{self.native_source_binding.is_some()}

    #[cfg(not(feature = "web-course-starter"))]
    pub fn save_native_source_checkpoint(&self,authored:&str)->Result<String,JsValue>{
        self.require_ordinary_vm()?;
        let Some(binding)=self.native_source_binding.as_ref()else{return Ok("null".into())};
        if binding.authored!=authored||binding.first_frame_pending||!self.pending_ai_injections.is_empty(){
            return Err(JsValue::from_str("E_NATIVE_SOURCE_SAVE_CONTEXT: 현재 실행 원문과 처리 입력을 확인하세요"));
        }
        let catalog=self.saved_project_owner.as_ref().and_then(|owner|owner.registration().map(|registration|registration.saved_nominal_catalog(owner)))
            .transpose().map_err(|e|JsValue::from_str(&e))?;
        let result=native_source_exchange(&json!({"operation":"save_world","authored_project_json_utf8":binding.authored,
            "next_tick":self.tick_id.to_string(),"state_hash":format!("blake3:{}",self.world.state_hash().to_hex())}),catalog.as_ref())?;
        Ok(result.compact_text())
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn export_saved_project_artifact_json(
        &self,expected_parent_hex:&str,revision_hex:&str,
    ) -> Result<String,JsValue> {
        self.require_ordinary_vm()?;
        if self.runner.has_temporary_registration(){return Err(JsValue::from_str("E_VC04_TEMPORARY_SAVED_ESCAPE: 등록하지 않은 이름씨·임자·원자의 값이 있는 실행은 상태를 저장할 수 없습니다. 실행은 이어서 할 수 있습니다"))}
        if self.native_source_binding.is_some(){return Err(JsValue::from_str("E_NATIVE_SOURCE_FOLLOWUP_SAVE_UNSUPPORTED: 현재 Native 실행의 후속 저장 연결은 아직 지원하지 않습니다"));}
        if !self.pending_ai_injections.is_empty() {
            return Err(JsValue::from_str("E_PROJECT_RUNTIME_PENDING_INPUT: 아직 처리하지 않은 입력이 있어 실행 상태를 저장할 수 없습니다."));
        }
        let owner=self.saved_project_owner.as_ref()
            .ok_or_else(||JsValue::from_str("E_PROJECT_RUNTIME_OWNER_REQUIRED: 명시 작품으로 실행한 상태만 저장할 수 있습니다"))?;
        let parent=decode_storage_lineage(expected_parent_hex,true)?;
        let revision=decode_storage_lineage(revision_hex,false)?;
        let runtime = self.current_state_json_text();
        let catalog=owner.registration().map(|registration|registration.saved_nominal_catalog(owner)).transpose()
            .map_err(|error|JsValue::from_str(&error))?;
        let mut parsed=crate::unit_wire::parse_snapshot_json_with_catalog(&runtime,catalog.as_ref())
            .map_err(|error|JsValue::from_str(&error))?;
        crate::unit_wire::display_intent::attach_world_record(
            parsed.value_mut().pointer_mut("/state/snapshot_v2").ok_or_else(||JsValue::from_str("E_PROJECT_RUNTIME_RESOURCE_SCHEMA"))?,
            self.world.world(),self.runner.saved_tuple_restore_plan().as_ref(),Some(owner)).map_err(|error|JsValue::from_str(&error))?;
        crate::output_display::attach_saved_history(parsed.value_mut(), &self.human_rational_outputs)
            .map_err(|error|JsValue::from_str(&error))?;
        let runtime=parsed.compact_text();
        let resources=parsed.pointer("/state/snapshot_v2/resources")
            .ok_or_else(||JsValue::from_str("E_PROJECT_RUNTIME_RESOURCE_SCHEMA"))?;
        let resources=crate::unit_wire::serialize_resource_snapshot_json(resources);
        crate::unit_wire::project_runtime_attachment::encode_saved_runtime_artifact(
            owner,&runtime,&resources,&parent,&revision,
        ).map_err(|error|JsValue::from_str(&error))
    }

    /// Restores into a separate candidate. The host supplies the revision pair
    /// selected from its storage lineage; neither value is taken from the file.
    /// A failure leaves every existing VM untouched.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn from_saved_project_artifact_json(
        artifact_json: &str, expected_parent_hex: &str, revision_hex: &str,
    ) -> Result<DdnWasmVm,JsValue> {
        let parent=decode_storage_lineage(expected_parent_hex,true)?;
        let revision=decode_storage_lineage(revision_hex,false)?;
        let attachment=crate::unit_wire::project_runtime_attachment::check_bytes(artifact_json.as_bytes())
            .map_err(|error|JsValue::from_str(&error))?;
        let owned=crate::unit_wire::project_runtime_attachment::restore_saved_runtime_payload(&attachment)
            .map_err(|error|JsValue::from_str(&error))?;
        let context=crate::unit_wire::project_runtime_attachment::check_saved_revision_context(
            &attachment,&owned,&parent,&revision,
        ).map_err(|error|JsValue::from_str(&error))?;
        restore_saved_v25_project_candidate(&context)
    }

    /// Read-only source+registration restoration. No world, issuer or Start.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn from_nominal_source_artifact_json(artifact_json:&str,source:&str,source_path:&str,profile:&str)->Result<DdnWasmVm,JsValue>{
        let artifact=crate::unit_wire::project_runtime_attachment::nominal_source::NominalSource::decode(artifact_json)
            .map_err(|e|JsValue::from_str(&e))?;
        let context=artifact.fresh_context().map_err(|e|JsValue::from_str(&e))?;
        if artifact.profile!=profile||context.source()!=source||context.path()!=source_path{
            return Err(JsValue::from_str("E_NOMINAL_SOURCE_EXECUTION_CONTEXT: 보관한 등록자료와 실행 원문·경로·프로필이 다릅니다"));
        }
        let program=DdnProgram::from_nominal_source_context(std::sync::Arc::new(context)).map_err(|e|JsValue::from_str(&e))?;
        let decision=program.execution_mode_decision();
        build_wasm_vm_from_program(program,source,source_path,decision)
    }

    #[wasm_bindgen(constructor)]
    pub fn new(source: &str) -> Result<DdnWasmVm, JsValue> {
        let source_path = "<wasm>";
        let (program, execution_mode_decision) =
            parse_program_for_wasm(source, source_path, ParseMode::Strict)?;
        let mut vm = build_wasm_vm_from_program(program, source, source_path, execution_mode_decision)?;
        vm.source_profile_selected = false;
        Ok(vm)
    }

    pub fn new_with_mode(source: &str, mode: &str) -> Result<DdnWasmVm, JsValue> {
        let source_path = "<wasm>";
        let mode = parse_mode_from_str(mode)?;
        let (program, execution_mode_decision) = parse_program_for_wasm(source, source_path, mode)?;
        let configured_madi = program.configured_madi().unwrap_or(0);
        let parse_warnings = program.parse_warnings().to_vec();
        let prepared = runtime_surface::prepare_source_for_execution(source)
            .map_err(|err| JsValue::from_str(&format!("WASM preprocess 실패: {err}")))?;
        let source_bytes_sha256 = runtime_surface::sha256_hex(source.as_bytes());
        let canonical_ddn_sha256 = runtime_surface::sha256_hex(prepared.canonical_ddn.as_bytes());
        let observation_surface = build_wasm_public_observation_surface(
            source_path,
            &source_bytes_sha256,
            &canonical_ddn_sha256,
            &[],
        )
        .map_err(|err| JsValue::from_str(&err))?;
        let mut defaults = HashMap::new();
        seed_bogae_defaults(&mut defaults);
        Ok(DdnWasmVm {
            runner: new_wasm_source_runner(program, source, source_path)?,
            source_profile_selected: false,
            saved_project_owner: None,
            saved_reproduction_status: None,
            native_source_binding:None,
            #[cfg(not(feature = "web-course-starter"))]
            model_source:None,
            world: DetNuri::new(),
            defaults,
            param_overrides: BTreeMap::new(),
            committed_parameters: json!({}),
            tick_id: 0,
            rng_seed: 0,
            view_prefixes: DEFAULT_VIEW_PREFIXES
                .iter()
                .map(|prefix| (*prefix).to_string())
                .collect(),
            input_keys_pressed: 0,
            input_last_key_name: String::new(),
            input_pointer_x_i32: 0,
            input_pointer_y_i32: 0,
            input_dt: crate::input_receipt::alpha_host_dt(),
            last_patch: None,
            last_bogae_projection: None,
            last_bogae_xy_point_links: None,
            display_outputs: Vec::new(),
            j1_human_output: false,
            integer_rational_outputs: BTreeMap::new(),
            human_rational_outputs: BTreeMap::new(),
            pending_ai_injections: Vec::new(),
            lang_mode: mode,
            parse_warnings,
            configured_madi,
            execution_mode_decision,
            source_path: source_path.to_string(),
            source_bytes_sha256,
            canonical_ddn_sha256,
            debug_evaluator: None,
            last_debug_evidence: json!({"triggered": false, "reasons": []}),
            last_public_observations: Vec::new(),
            public_observation_frames: Vec::new(),
            public_observation_trace: observation_surface.trace.into_parent_value(),
            public_observation_trace_hash: observation_surface.trace_hash,
            public_observation_table_projection: observation_surface.table_projection.into_parent_value(),
            project_asset_registry: None,
            binary_project_assets: None,
        })
    }

    pub fn new_with_source_path(source: &str, source_path: &str) -> Result<DdnWasmVm, JsValue> {
        let source_path = require_wasm_source_path(source_path)?;
        check_wasm_source_size(source, source_path)?;
        let mut vm = DdnWasmVm::new(source)?;
        vm.update_logic_with_source_path(source, source_path)?;
        Ok(vm)
    }

    pub fn update_logic(&mut self, source: &str) -> Result<(), JsValue> {
        let source_path = self.source_path.clone();
        self.update_logic_with_source_path(source, &source_path)
    }

    pub fn update_logic_with_source_profile(
        &mut self,
        source: &str,
        source_profile_identity: &str,
        source_path: Option<String>,
    ) -> Result<(), JsValue> {
        update_wasm_logic_with_supported_source_profile(self, source, source_profile_identity,source_path.as_deref())
    }

    /// `update_logic_with_source_profile` for a project's linked source, with
    /// the start its linker named. This engine may not be the one that linked
    /// the source, so the caller hands the start over with it. Binding the
    /// entry stays `configure_project_entry`'s work.
    pub fn update_logic_with_source_profile_and_project_entry(
        &mut self,
        source: &str,
        source_profile_identity: &str,
        source_path: Option<String>,
        project_entry: &str,
    ) -> Result<(), JsValue> {
        let _start = (!project_entry.is_empty()).then(|| crate::branch_names::HandedStart::named(project_entry));
        update_wasm_logic_with_supported_source_profile(self, source, source_profile_identity, source_path.as_deref())
    }

    pub fn update_logic_with_source_path(
        &mut self,
        source: &str,
        source_path: &str,
    ) -> Result<(), JsValue> {
        self.runner.validate_lifecycle_source_replacement().map_err(|error|JsValue::from_str(&error))?;
        let source_path = require_wasm_source_path(source_path)?;
        let (program, execution_mode_decision) =
            parse_program_for_wasm(source, source_path, self.lang_mode)?;
        let prepared = runtime_surface::prepare_source_for_execution(source)
            .map_err(|err| JsValue::from_str(&format!("WASM preprocess 실패: {err}")))?;
        #[cfg(not(feature = "web-course-starter"))]
        { self.model_source = None; }
        self.configured_madi = program.configured_madi().unwrap_or(0);
        self.execution_mode_decision = execution_mode_decision;
        self.parse_warnings = program.parse_warnings().to_vec();
        if self.binary_project_assets.take().is_some() { self.project_asset_registry = None; }
        self.runner = new_wasm_source_runner(program, source, source_path)?;
        self.source_profile_selected = false;
        self.j1_human_output = false;
        self.saved_project_owner = None;
        self.saved_reproduction_status = None;
        self.runner
            .set_project_asset_registry(self.project_asset_registry.clone());
        self.source_path = source_path.to_string();
        self.source_bytes_sha256 = runtime_surface::sha256_hex(source.as_bytes());
        self.canonical_ddn_sha256 = runtime_surface::sha256_hex(prepared.canonical_ddn.as_bytes());
        self.debug_evaluator = None;
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence, json!({"triggered": false, "reasons": []}));
        reset_wasm_public_observation_surface(self).map_err(|err| JsValue::from_str(&err))?;
        Ok(())
    }

    pub fn get_configured_madi(&self) -> u64 {
        self.configured_madi
    }

    /// Bind the entry selected by the explicit work-root linker. Call again
    /// after installing a replacement program; no filename or name inference.
    pub fn configure_project_entry(&mut self, name: &str) -> Result<(), JsValue> {
        self.require_ordinary_vm()?;
        if let Some(owner) = &self.saved_project_owner {
            if name != owner.sources().entry_declaration().name() {
                return Err(JsValue::from_str("E_PROJECT_RUNTIME_ENTRY_CHANGED: 저장 원문의 시작 정의를 바꿀 수 없습니다."));
            }
        }
        self.runner.configure_project_entry(name).map_err(|err| JsValue::from_str(&err))
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn configure_bogae_entry(&mut self, name: &str) -> Result<(), JsValue> {
        self.require_ordinary_vm()?;
        self.runner.configure_bogae_entry(name).map_err(|err|JsValue::from_str(&err))
    }

    pub fn get_execution_mode_decision_json(&self) -> String {
        #[cfg(not(feature = "web-course-starter"))]
        if let Some(model) = self.model_source.as_ref() {
            return model.state()["model_execution_envelope"]["execution_mode_decision"].to_string();
        }
        runtime_surface::execution_mode_decision_json(self.execution_mode_decision).to_string()
    }

    pub fn update_logic_with_mode(&mut self, source: &str, mode: &str) -> Result<(), JsValue> {
        self.runner.validate_lifecycle_source_replacement().map_err(|error|JsValue::from_str(&error))?;
        let mode = parse_mode_from_str(mode)?;
        let (program, execution_mode_decision) =
            parse_program_for_wasm(source, &self.source_path, mode)?;
        let prepared = runtime_surface::prepare_source_for_execution(source)
            .map_err(|err| JsValue::from_str(&format!("WASM preprocess 실패: {err}")))?;
        #[cfg(not(feature = "web-course-starter"))]
        { self.model_source = None; }
        self.configured_madi = program.configured_madi().unwrap_or(0);
        self.execution_mode_decision = execution_mode_decision;
        self.parse_warnings = program.parse_warnings().to_vec();
        if self.binary_project_assets.take().is_some() { self.project_asset_registry = None; }
        self.runner = new_wasm_source_runner(program, source, &self.source_path)?;
        self.source_profile_selected = false;
        self.j1_human_output = false;
        self.saved_project_owner = None;
        self.saved_reproduction_status = None;
        self.runner
            .set_project_asset_registry(self.project_asset_registry.clone());
        self.lang_mode = mode;
        self.source_bytes_sha256 = runtime_surface::sha256_hex(source.as_bytes());
        self.canonical_ddn_sha256 = runtime_surface::sha256_hex(prepared.canonical_ddn.as_bytes());
        self.debug_evaluator = None;
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence, json!({"triggered": false, "reasons": []}));
        reset_wasm_public_observation_surface(self).map_err(|err| JsValue::from_str(&err))?;
        Ok(())
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn configure_project_assets(
        &mut self,
        project_source_json: &str,
    ) -> Result<String, JsValue> {
        self.require_ordinary_vm()?;
        let registry = local_project::project_asset_registry_from_json(project_source_json)
            .map_err(|err| JsValue::from_str(&err.to_string()))?;
        let identities = registry
            .as_deref()
            .map(crate::gate0_registry::ProjectAssetRegistry::sealed_dataset_identities)
            .transpose()
            .map_err(|err| JsValue::from_str(&err))?
            .unwrap_or_default();
        self.binary_project_assets = None;
        self.project_asset_registry = registry;
        self.runner
            .set_project_asset_registry(self.project_asset_registry.clone());
        Ok(json!({
            "schema": "ddn.wasm.project_asset_registry.v1",
            "sealed_dataset_assets": identities,
        })
        .to_string())
    }

    /// Transient binary companion input. Successful preparation does not grant
    /// an AssetRef, a physical identity, rights, public image admission or storage.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn configure_project_assets_binary(
        &mut self,
        project_source_json: &str,
        binary_files: &js_sys::Map,
    ) -> Result<js_sys::Map, JsValue> {
        self.require_ordinary_vm()?;
        if self.tick_id != 0 || self.saved_project_owner.is_some() {
            return Err(JsValue::from_str("E_PROJECT_BINARY_ASSETS_LIFECYCLE: 실행 시작 전 독립 원문 문맥에서만 그림 바이트를 연결할 수 있습니다"));
        }
        // A failed replacement cannot fall back to the preceding attachment.
        self.binary_project_assets = None;
        self.project_asset_registry = None;
        self.runner.set_project_asset_registry(None);
        let (prepared,verified_bytes) = (|| -> Result<_, String> {
            if !binary_files.is_instance_of::<js_sys::Map>() {
                return Err("E_PROJECT_BINARY_ASSETS: 실제 Map 입력이 필요합니다".into());
            }
            if binary_files.size() == 0 || binary_files.size() as usize > local_project::MAX_PROJECT_FILES {
                return Err("E_PROJECT_BINARY_ASSETS: 바이너리 입력 개수 한도".into());
            }
            let mut files = HashMap::new();let mut total = 0usize;
            let entries = js_sys::try_iter(binary_files.as_ref())
                .map_err(|_| "E_PROJECT_BINARY_ASSETS: 파일 Map을 읽지 못했습니다".to_owned())?
                .ok_or_else(|| "E_PROJECT_BINARY_ASSETS: 파일 Map이 필요합니다".to_owned())?;
            for entry in entries {
                // Enforce the budget while iterating too: a custom iterable on
                // a Map must not bypass its advertised size with empty files.
                if files.len() >= local_project::MAX_PROJECT_FILES {
                    return Err("E_PROJECT_BINARY_ASSETS: 파일 Map 순회 개수 한도".into());
                }
                let entry = entry.map_err(|_| "E_PROJECT_BINARY_ASSETS: 파일 Map 읽기 실패".to_owned())?;
                let pair = js_sys::Array::from(&entry);
                if pair.length() != 2 { return Err("E_PROJECT_BINARY_ASSETS: 파일 Map 항목".into()); }
                let path = pair.get(0).as_string().ok_or_else(|| "E_PROJECT_BINARY_ASSETS: 문자열 경로가 필요합니다".to_owned())?;
                let bytes = pair.get(1).dyn_into::<js_sys::Uint8Array>()
                    .map_err(|_| "E_PROJECT_BINARY_ASSETS: 원시 Uint8Array가 필요합니다".to_owned())?;
                if bytes.length() as usize > local_project::MAX_FILE_BYTES {
                    return Err("E_PROJECT_BINARY_ASSETS: 바이너리 파일 크기 한도".into());
                }
                total = total.checked_add(bytes.length() as usize).ok_or_else(|| "E_PROJECT_BINARY_ASSETS: 입력 크기 초과".to_owned())?;
                if total > local_project::MAX_PROJECT_TOTAL_UTF8_BYTES {
                    return Err("E_PROJECT_BINARY_ASSETS: 바이너리 합계 크기 한도".into());
                }
                if files.insert(path, bytes.to_vec()).is_some() {
                    return Err("E_PROJECT_BINARY_ASSETS: 중복 경로".into());
                }
            }
            let source_capture = self.runner.sealed_execution_source_capture()
                .ok_or_else(|| "E_PROJECT_BINARY_ASSETS_SOURCE_SNAPSHOT_REQUIRED: 실제 컴파일 원문 고정본이 필요합니다".to_owned())?;
            let prepared=crate::authored_bogae::xy::binary_assets::prepare_binary_assets(
                project_source_json, &files, &self.source_path, source_capture)?;
            let mut verified=Vec::new();
            for path in files.keys() {
                let handle=prepared.registry().resolve_handle(path)?;
                let read=prepared.registry().read_verified_asset_bytes(handle,prepared.registry().manifest_sha256())?;
                verified.push((handle.to_hex(),read.bytes.to_vec()));
            }
            Ok((prepared,verified))
        })().map_err(|err| JsValue::from_str(&err))?;
        let prepared = Arc::new(prepared);
        self.runner.set_source_bound_binary_assets(prepared.clone()).map_err(|error| JsValue::from_str(&error))?;
        self.project_asset_registry = Some(prepared.registry().clone());
        self.binary_project_assets = Some(prepared);
        let result=js_sys::Map::new();
        for (handle,bytes) in verified_bytes { result.set(&JsValue::from_str(&handle),&js_sys::Uint8Array::from(bytes.as_slice())); }
        Ok(result)
    }

    pub fn get_debug_source_identity_json(&self) -> String {
        json!({
            "source_bytes_sha256": self.source_bytes_sha256,
            "canonical_ddn_sha256": self.canonical_ddn_sha256,
        })
        .to_string()
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn configure_debug_plan(&mut self, plan_json: &str) -> Result<JsValue, JsValue> {
        self.require_ordinary_vm()?;
        let plan: JsonValue = serde_json::from_str(plan_json)
            .map_err(|err| JsValue::from_str(&format!("E_DEBUG_PLAN_JSON_INVALID: {err}")))?;
        let evaluator = DebugEvaluator::from_plan(&plan, Some(&self.source_bytes_sha256))
            .map_err(|err| JsValue::from_str(&err))?;
        let plan_hash = evaluator.plan_hash().to_string();
        self.debug_evaluator = Some(evaluator);
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence,
            json!({"triggered": false, "reasons": [], "debug_plan_hash": plan_hash}));
        Ok(JsValue::from_str(
            &json!({"ok": true, "debug_plan_hash": plan_hash}).to_string(),
        ))
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn clear_debug_plan(&mut self) -> JsValue {
        self.debug_evaluator = None;
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence, json!({"triggered": false, "reasons": []}));
        JsValue::from_str(&json!({"ok": true}).to_string())
    }

    pub fn get_build_info(&self) -> String {
        format!(
            "pkg={} version={} state_schema={} resource_schema={} unit_wire={} update={}",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION"),
            ENGINE_RESPONSE_SCHEMA,
            RESOURCE_SNAPSHOT_SCHEMA_V2,
            UNIT_VALUE_WIRE_SCHEMA_V2,
            DEFAULT_UPDATE_NAME
        )
    }

    pub fn get_parse_warnings(&self) -> JsValue {
        let warnings: Vec<JsonValue> = self
            .parse_warnings
            .iter()
            .map(|warning| {
                json!({
                    "code": warning.code,
                    "message": warning.message,
                    "span": {
                        "start": warning.span_start,
                        "end": warning.span_end,
                    }
                })
            })
            .collect();
        JsValue::from_str(&json!({ "warnings": warnings }).to_string())
    }

    pub fn set_rng_seed(&mut self, seed: u64) {
        self.rng_seed = seed;
    }

    pub fn add_view_prefix(&mut self, prefix: &str) {
        let trimmed = prefix.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.view_prefixes.iter().any(|p| p == trimmed) {
            return;
        }
        self.view_prefixes.push(trimmed.to_string());
    }

    pub fn clear_view_prefixes(&mut self) {
        self.view_prefixes.clear();
    }

    pub fn set_input_fixed64_v1(
        &mut self,
        keys_pressed: u32,
        last_key_name: &str,
        pointer_x_i32: i32,
        pointer_y_i32: i32,
        dt_high_i32: i32,
        dt_low_u32: u32,
    ) -> Result<JsValue, JsValue> {
        crate::input_receipt::validate_alpha_host_dt(fixed64_from_q31_32_parts(dt_high_i32, dt_low_u32))
            .map_err(|message| JsValue::from_str(&message))?;
        let dt = self.set_input_fixed64_parts(
            keys_pressed,
            last_key_name,
            pointer_x_i32,
            pointer_y_i32,
            dt_high_i32,
            dt_low_u32,
        );
        Ok(JsValue::from_str(&json!({
            "ok": true,
            "diag": [],
            "input_dt": fixed64_q31_32_parts(dt),
        }).to_string()))
    }

    /// Canonical textual admission for a Workbench frame duration.  JavaScript
    /// carries only this decimal text and the returned Q31.32 pair; the
    /// numeric conversion itself remains owned by Fixed64.
    pub fn fixed64_from_decimal_v1(&self, decimal: &str) -> Result<JsValue, JsValue> {
        let value = Fixed64::parse_decimal_exact(decimal).ok_or_else(|| {
            wasm_error(
                "E_FIXED64_UNREPRESENTABLE_CONVERSION",
                "Fixed64 decimal input is not exactly representable",
                "provide an exact Q31.32-compatible decimal value",
            )
        })?;
        Ok(JsValue::from_str(
            &json!({"ok": true, "diag": [], "value": fixed64_q31_32_parts(value)}).to_string(),
        ))
    }

    pub fn set_keys_pressed(&mut self, keys_pressed: u32) {
        self.input_keys_pressed = u64::from(keys_pressed);
    }

    pub fn set_last_key_name(&mut self, last_key_name: &str) {
        self.input_last_key_name = last_key_name.to_string();
    }

    pub fn set_pointer(&mut self, pointer_x_i32: i32, pointer_y_i32: i32) {
        self.input_pointer_x_i32 = pointer_x_i32;
        self.input_pointer_y_i32 = pointer_y_i32;
    }

    pub fn set_dt_fixed64_v1(
        &mut self,
        dt_high_i32: i32,
        dt_low_u32: u32,
    ) -> Result<JsValue, JsValue> {
        crate::input_receipt::validate_alpha_host_dt(fixed64_from_q31_32_parts(dt_high_i32, dt_low_u32))
            .map_err(|message| JsValue::from_str(&message))?;
        let dt = self.set_dt_fixed64_parts(dt_high_i32, dt_low_u32);
        Ok(JsValue::from_str(&json!({
            "ok": true,
            "diag": [],
            "input_dt": fixed64_q31_32_parts(dt),
        }).to_string()))
    }

    fn set_input_fixed64_parts(
        &mut self,
        keys_pressed: u32,
        last_key_name: &str,
        pointer_x_i32: i32,
        pointer_y_i32: i32,
        dt_high_i32: i32,
        dt_low_u32: u32,
    ) -> Fixed64 {
        let dt = fixed64_from_q31_32_parts(dt_high_i32, dt_low_u32);
        self.input_keys_pressed = u64::from(keys_pressed);
        self.input_last_key_name = last_key_name.to_string();
        self.input_pointer_x_i32 = pointer_x_i32;
        self.input_pointer_y_i32 = pointer_y_i32;
        self.input_dt = dt;
        dt
    }

    fn set_dt_fixed64_parts(&mut self, dt_high_i32: i32, dt_low_u32: u32) -> Fixed64 {
        let dt = fixed64_from_q31_32_parts(dt_high_i32, dt_low_u32);
        self.input_dt = dt;
        dt
    }

    pub fn columns(&self) -> JsValue {
        JsValue::from_str(&self.columns_json_text())
    }

    fn columns_json_text(&self) -> String {
        let mut payload = crate::unit_wire::SnapshotJsonOwner::from_value(json!({
            "observation_columns": null,
            "output_rows": null,
            "public_observation_trace": null,
            "public_observation_trace_hash": self.public_observation_trace_hash,
            "public_observation_table_projection": null,
            "deprecated": true,
            "use_instead": "step_one() 또는 get_state_json()의 public_observation_trace",
        }));
        attach_wasm_observation_response(&mut payload, self);
        payload.compact_text()
    }

    pub fn set_param(&mut self, key: &str, value: JsValue) -> Result<JsValue, JsValue> {
        self.require_ordinary_vm()?;
        let key = key.trim();
        if key.is_empty() {
            return Err(wasm_error(
                "PARAM_KEY_EMPTY",
                "set_param: key가 비어 있습니다",
                "변수 이름을 입력해 주세요. 예: set_param(\"속도\", 10)",
            ));
        }
        let parsed = js_scalar_to_runtime_value(&value).ok_or_else(|| {
            wasm_error(
                "PARAM_VALUE_INVALID",
                "set_param: Fixed64 수는 raw setter만 허용하며 참거짓/글만 직접 허용됩니다",
                "Fixed64는 set_param_fixed64_str 또는 versioned raw carrier를 사용해 주세요.",
            )
        })?;
        apply_param_value(self.world.world_mut(), &self.runner, key, &parsed).map_err(|err| {
            wasm_error(
                "PARAM_APPLY_FAILED",
                &err,
                "대상 변수 이름과 타입을 확인해 주세요.",
            )
        })?;
        self.param_overrides.insert(key.to_string(), parsed);

        let payload = json!({
            "ok": true,
            "state_hash": current_state_hash(&self.world, &self.view_prefixes),
            "diag": [],
        });
        Ok(JsValue::from_str(&payload.to_string()))
    }

    pub fn set_param_fixed64(&mut self, key: &str, raw_i64: i64) -> Result<JsValue, JsValue> {
        self.require_ordinary_vm()?;
        let key = key.trim();
        if key.is_empty() {
            return Err(wasm_error(
                "PARAM_KEY_EMPTY",
                "set_param_fixed64: key가 비어 있습니다",
                "변수 이름을 입력해 주세요. 예: set_param_fixed64(\"속도\", 4294967296)",
            ));
        }
        let parsed = Value::Fixed64(Fixed64::from_raw_i64(raw_i64));
        apply_param_value(self.world.world_mut(), &self.runner, key, &parsed).map_err(|err| {
            wasm_error(
                "PARAM_APPLY_FAILED",
                &err,
                "대상 변수 이름과 타입을 확인해 주세요.",
            )
        })?;
        self.param_overrides.insert(key.to_string(), parsed);
        let payload = json!({
            "ok": true,
            "state_hash": current_state_hash(&self.world, &self.view_prefixes),
            "diag": [],
            "raw_i64": raw_i64,
        });
        Ok(JsValue::from_str(&payload.to_string()))
    }

    /// Same exact value as writing this decimal in the source: 0.2 stays 1/5.
    /// The Fixed64 setters below can only hold its nearest binary fraction.
    pub fn set_param_decimal_v1(&mut self, key: &str, decimal: &str) -> Result<JsValue, JsValue> {
        self.require_ordinary_vm()?;
        let key = key.trim();
        if key.is_empty() {
            return Err(wasm_error(
                "PARAM_KEY_EMPTY",
                "set_param_decimal_v1: key가 비어 있습니다",
                "변수 이름을 입력해 주세요. 예: set_param_decimal_v1(\"속도\", \"0.2\")",
            ));
        }
        let value = exact_decimal_param(decimal).map(decimal_param_carrier).ok_or_else(|| wasm_error(
            "PARAM_DECIMAL_INVALID",
            "set_param_decimal_v1: 십진수 글이 아닙니다",
            "0.2나 -3처럼 적어 주세요.",
        ))?;
        apply_param_value(self.world.world_mut(), &self.runner, key, &value).map_err(|err| {
            wasm_error(
                "PARAM_APPLY_FAILED",
                &err,
                "대상 변수 이름과 타입을 확인해 주세요.",
            )
        })?;
        self.param_overrides.insert(key.to_string(), value);
        Ok(JsValue::from_str(&json!({
            "ok": true,
            "state_hash": current_state_hash(&self.world, &self.view_prefixes),
            "diag": [],
        }).to_string()))
    }

    pub fn set_param_fixed64_str(&mut self, key: &str, raw_i64: &str) -> Result<JsValue, JsValue> {
        self.require_ordinary_vm()?;
        let key = key.trim();
        if key.is_empty() {
            return Err(wasm_error(
                "PARAM_KEY_EMPTY",
                "set_param_fixed64_str: key가 비어 있습니다",
                "변수 이름을 입력해 주세요. 예: set_param_fixed64_str(\"속도\", \"4294967296\")",
            ));
        }
        let trimmed = raw_i64.trim();
        if trimmed.is_empty() {
            return Err(wasm_error(
                "PARAM_RAW_I64_EMPTY",
                "set_param_fixed64_str: raw_i64가 비어 있습니다",
                "raw_i64 정수 문자열을 입력해 주세요. 예: \"4294967296\"",
            ));
        }
        let parsed = trimmed.parse::<i64>().map_err(|_| {
            wasm_error(
                "PARAM_RAW_I64_INVALID",
                "set_param_fixed64_str: raw_i64는 i64 정수 문자열이어야 합니다",
                "정수 문자열만 허용됩니다. 예: -123, 4294967296",
            )
        })?;
        let value = Value::Fixed64(Fixed64::from_raw_i64(parsed));
        apply_param_value(self.world.world_mut(), &self.runner, key, &value).map_err(|err| {
            wasm_error(
                "PARAM_APPLY_FAILED",
                &err,
                "대상 변수 이름과 타입을 확인해 주세요.",
            )
        })?;
        self.param_overrides.insert(key.to_string(), value);
        let payload = json!({
            "ok": true,
            "state_hash": current_state_hash(&self.world, &self.view_prefixes),
            "diag": [],
            "raw_i64": trimmed,
        });
        Ok(JsValue::from_str(&payload.to_string()))
    }

    pub fn reset(&mut self, keep_params: Option<bool>) -> Result<JsValue, JsValue> {
        #[cfg(not(feature = "web-course-starter"))]
        if let Some(model) = self.model_source.as_mut() {
            model.reset();
            self.tick_id = 0;
            self.rng_seed = 0;
            self.input_keys_pressed = 0;
            self.input_last_key_name.clear();
            self.input_pointer_x_i32 = 0;
            self.input_pointer_y_i32 = 0;
            self.input_dt = crate::input_receipt::alpha_host_dt();
            self.pending_ai_injections.clear();
            return Ok(self.get_state_json());
        }

        if let Some(binding)=self.native_source_binding.as_mut(){
            if binding.initial_reset_pending{binding.initial_reset_pending=false;return Ok(self.get_state_json());}
            return Err(JsValue::from_str("E_NATIVE_SOURCE_RESTART_REQUIRES_REOPEN: 저장된 Native 작품을 다시 열어 실행하세요"));
        }
        let keep_params = keep_params.unwrap_or(false);
        self.world = DetNuri::new();
        self.tick_id = 0;
        self.rng_seed = 0;
        self.input_keys_pressed = 0;
        self.input_last_key_name.clear();
        self.input_pointer_x_i32 = 0;
        self.input_pointer_y_i32 = 0;
        self.input_dt = crate::input_receipt::alpha_host_dt();
        self.last_patch = None;
        self.pending_ai_injections.clear();
        self.runner.reset_transient_state();
        self.runner.reset_work_cost_for_new_run();
        if let Some(evaluator) = self.debug_evaluator.as_mut() {
            evaluator.reset_history();
        }
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence, json!({"triggered": false, "reasons": []}));
        reset_wasm_public_observation_surface(self).map_err(|err| JsValue::from_str(&err))?;

        if !keep_params {
            self.param_overrides.clear();
        } else {
            for (key, value) in &self.param_overrides {
                apply_param_value(self.world.world_mut(), &self.runner, key, value)
                    .map_err(|err| JsValue::from_str(&err))?;
            }
        }

        let (columns, row) = collect_columns_and_row(self.world.world());
        let mut payload = crate::unit_wire::SnapshotJsonOwner::from_value(json!({
            "ok": true,
            "tick": self.tick_id,
            "columns": columns,
            "row": row,
            "input": serialize_input_state(self),
            "observation_columns": null,
            "output_rows": null,
            "public_observation_trace": null,
            "public_observation_trace_hash": self.public_observation_trace_hash,
            "public_observation_table_projection": null,
            "state_hash": current_state_hash(&self.world, &self.view_prefixes),
            "diag": [],
        }));
        attach_wasm_observation_response(&mut payload, self);
        Ok(JsValue::from_str(&payload.compact_text()))
    }

    pub fn step_one_with_input_fixed64_v1(
        &mut self,
        keys_pressed: u32,
        last_key_name: &str,
        pointer_x_i32: i32,
        pointer_y_i32: i32,
        dt_high_i32: i32,
        dt_low_u32: u32,
    ) -> Result<JsValue, JsValue> {
        self.set_input_fixed64_v1(
            keys_pressed,
            last_key_name,
            pointer_x_i32,
            pointer_y_i32,
            dt_high_i32,
            dt_low_u32,
        )?;
        self.step_one()
    }

    /// Trial input path. Use the same setter and the same delta commit as
    /// the input-free candidate. Do not change the existing full entry.
    pub fn step_one_with_input_fixed64_v1_delta_candidate(
        &mut self,
        keys_pressed: u32,
        last_key_name: &str,
        pointer_x_i32: i32,
        pointer_y_i32: i32,
        dt_high_i32: i32,
        dt_low_u32: u32,
    ) -> Result<JsValue, JsValue> {
        self.require_delta_ordinary()?;
        self.set_input_fixed64_v1(
            keys_pressed, last_key_name, pointer_x_i32, pointer_y_i32,
            dt_high_i32, dt_low_u32,
        )?;
        self.step_one_with_response(false, true, true, false)
    }

    fn ordinary_input_snapshot(&self) -> InputSnapshot {
        let tick_seed = ddonirang_core::deterministic_mix::tick_seed(self.rng_seed, self.tick_id);
        let ai_injections = self
            .pending_ai_injections
            .iter()
            .enumerate()
            .map(|(idx, (key, value_json))| SeulgiPacket {
                agent_id: 0,
                recv_seq: idx as u64,
                accepted_madi: self.tick_id,
                target_madi: self.tick_id,
                source: InputSource::Seulgi,
                intent: SeulgiIntent::Say {
                    text: format!("{key}={value_json}"),
                },
            })
            .collect();
        InputSnapshot {
            tick_id: self.tick_id,
            dt: self.input_dt,
            keys_pressed: self.input_keys_pressed,
            last_key_name: self.input_last_key_name.clone(),
            pointer_x_i32: self.input_pointer_x_i32,
            pointer_y_i32: self.input_pointer_y_i32,
            ai_injections,
            net_events: Vec::new(),
            frame_source: InputSource::Person,
            rng_seed: tick_seed,
        }
    }

    #[cfg(not(feature = "web-course-starter"))]
    fn ordinary_archive_context(&self, input: &InputSnapshot) -> Result<([u8; 32], [u8; 32], Vec<u8>), JsValue> {
        use sha2::{Digest, Sha256};
        self.require_ordinary_vm()?;
        if self.native_source_binding.is_some() {
            return Err(JsValue::from_str("E_WORK_SLICE_ARCHIVE_BINDING: Native 작품은 원본 저장 소유자에서 이어가세요"));
        }
        let binding = self.runner.ordinary_archive_binding(self.world.world(), input, &self.defaults, &self.param_overrides)
            .map_err(|reason| JsValue::from_str(&reason))?;
        let project = self.saved_project_owner.as_ref().map(|owner| owner.authored_artifact_json()
            .map(|text| Sha256::digest(text.as_bytes()).to_vec())).transpose().map_err(|reason| JsValue::from_str(&reason))?;
        let instance = Sha256::digest(serde_json::to_vec(&(
            "ddn.ordinary-madi-source.v1", &self.source_path, &self.source_bytes_sha256, &self.canonical_ddn_sha256, project,
        )).map_err(|reason| JsValue::from_str(&reason.to_string()))?).to_vec();
        let mut parent = Sha256::new();
        parent.update(b"ddn.ordinary-madi-parent.v1\0");
        parent.update(&instance);
        parent.update(binding);
        parent.update(self.current_state_json_text().as_bytes());
        Ok((parent.finalize().into(), binding, instance))
    }

    /// Transfer a pending ordinary madi using the same protected packet owner as
    /// authored logical input. The issuing runner cannot advance afterwards.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn hand_off_ordinary_madi(&mut self) -> Result<DdnAuthoredMadiHandoff, JsValue> {
        if self.model_source.is_some() {
            self.check_model_slice_inputs()?;
            let (packet,seal)=self.model_source.as_mut().expect("model owner").hand_off()
                .map_err(|reason|JsValue::from_str(&reason))?;
            return Ok(DdnAuthoredMadiHandoff{packet:Some(packet),seal:Some(seal)});
        }
        let (parent, input, instance) = self.ordinary_archive_context(&self.ordinary_input_snapshot())?;
        let (packet, seal) = self.runner.hand_off_ordinary_madi(parent, input, instance)
            .map_err(|reason| JsValue::from_str(&reason))?;
        Ok(DdnAuthoredMadiHandoff { packet: Some(packet), seal: Some(seal) })
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn accept_ordinary_madi_handoff(&mut self, handoff: &mut DdnAuthoredMadiHandoff) -> Result<(), JsValue> {
        if self.model_source.is_some() {
            self.check_model_slice_inputs()?;
            let packet=handoff.packet.as_ref().ok_or_else(||JsValue::from_str("E_WORK_SLICE_HANDED_OFF: 이미 사용한 실행조각입니다"))?;
            let seal=handoff.seal.as_ref().ok_or_else(||JsValue::from_str("E_WORK_SLICE_HANDED_OFF: 이미 사용한 실행조각입니다"))?;
            self.model_source.as_mut().expect("model owner").accept_handoff(packet,seal)
                .map_err(|reason|JsValue::from_str(&reason))?;
            handoff.packet=None;
            handoff.seal=None;
            return Ok(());
        }
        let (parent, input, instance) = self.ordinary_archive_context(&self.ordinary_input_snapshot())?;
        let packet = handoff.packet.as_ref().ok_or_else(|| JsValue::from_str("E_WORK_SLICE_HANDED_OFF: 이미 사용한 실행조각입니다"))?;
        let seal = handoff.seal.as_ref().ok_or_else(|| JsValue::from_str("E_WORK_SLICE_HANDED_OFF: 이미 사용한 실행조각입니다"))?;
        self.runner.accept_ordinary_madi(packet, seal, parent, input, &instance).map_err(|reason| JsValue::from_str(&reason))?;
        handoff.packet = None;
        handoff.seal = None;
        Ok(())
    }

    pub fn step_one(&mut self) -> Result<JsValue, JsValue> {
        self.step_one_inner(false, false)
    }

    /// Poll a single ordinary madi. A paused response keeps the committed world
    /// unchanged; a later poll supplies the same input and resumes its candidate.
    pub fn poll_step_one(&mut self) -> Result<JsValue, JsValue> {
        self.step_one_inner(true, false)
    }

    #[cfg(not(feature = "web-course-starter"))]
    fn check_model_slice_inputs(&self) -> Result<(),JsValue> {
        if self.input_keys_pressed != 0 || !self.input_last_key_name.is_empty()
            || self.input_pointer_x_i32 != 0 || self.input_pointer_y_i32 != 0
            || self.input_dt != crate::input_receipt::alpha_host_dt() || self.rng_seed != 0
            || !self.pending_ai_injections.is_empty() || !self.param_overrides.is_empty() {
            return Err(JsValue::from_str("E_MODEL_SOURCE_INPUT_UNSUPPORTED: 이 모형 실험은 원문에 선언된 조건만 사용합니다"));
        }
        Ok(())
    }

    /// Trial only. Existing clients continue using the full step response.
    /// The complete committed state is available through get_state_json.
    pub fn step_one_delta_candidate(&mut self) -> Result<JsValue, JsValue> {
        self.require_delta_ordinary()?;
        self.step_one_inner(false, true)
    }

    fn require_delta_ordinary(&self) -> Result<(), JsValue> {
        #[cfg(not(feature = "web-course-starter"))]
        if self.model_source.is_some() {
            return Err(JsValue::from_str("E_STEP_DELTA_MODEL_UNSUPPORTED"));
        }
        if self.native_source_binding.is_some() || self.runner.has_temporary_registration() {
            return Err(JsValue::from_str("E_STEP_DELTA_OWNER_UNSUPPORTED"));
        }
        Ok(())
    }

    /// Trial only. This caller accepts final fixed-list patches rather than
    /// every intermediate cell write. Never switch modes on a suspended step.
    pub fn step_one_final_cells_candidate(&mut self) -> Result<JsValue, JsValue> {
        #[cfg(not(feature = "web-course-starter"))]
        if self.model_source.is_some() {
            return Err(JsValue::from_str("E_FINAL_CELLS_MODEL_UNSUPPORTED"));
        }
        if self.native_source_binding.is_some() || self.runner.has_temporary_registration()
            || self.runner.ordinary_update_paused()
        {
            return Err(JsValue::from_str("E_FINAL_CELLS_OWNER_UNSUPPORTED"));
        }
        self.runner.request_final_cells_for_step(true);
        let result = self.step_one_inner(false, false);
        self.runner.request_final_cells_for_step(false);
        result
    }

    /// The ordinary frame keeps every published operation in state.patch.
    /// Owners outside the ordinary path keep their existing response contract.
    pub fn step_one_single_candidate(&mut self) -> Result<JsValue, JsValue> {
        if self.require_delta_ordinary().is_err() || self.runner.ordinary_update_paused() {
            return self.step_one();
        }
        self.step_one_with_response(false, false, false, true)
    }

    fn step_one_inner(&mut self, expose_pause: bool, delta: bool) -> Result<JsValue, JsValue> {
        self.step_one_with_response(expose_pause, delta, false, false)
    }

    fn step_one_with_response(
        &mut self, expose_pause: bool, delta: bool, input_delta: bool, single_patch: bool,
    )
        -> Result<JsValue, JsValue>
    {
        #[cfg(not(feature = "web-course-starter"))]
        if self.model_source.is_some() {
            self.check_model_slice_inputs()?;
            let model=self.model_source.as_mut().expect("model owner");
            if expose_pause {
                if !model.poll().map_err(|error| JsValue::from_str(&error))? {
                    return Ok(JsValue::from_str(&json!({
                        "schema": "ddn.ordinary-work-slice.v1",
                        "status": "paused",
                        "next_madi": self.tick_id,
                        "state_hash": model.state()["state_hash"],
                        "committed_work_cost_receipt": JsonValue::Null,
                    }).to_string()));
                }
            } else {
                model.step().map_err(|error| JsValue::from_str(&error))?;
            }
            self.tick_id = 1;
            return Ok(self.get_state_json());
        }
        if !self.source_profile_selected {
            return Err(JsValue::from_str(SOURCE_PROFILE_REQUIRED));
        }

        let native_catalog=if self.native_source_binding.is_some(){self.saved_project_owner.as_ref()
            .map(|owner|owner.registration().map(|registration|registration.saved_nominal_catalog(owner)).transpose())
            .transpose().map_err(|e|JsValue::from_str(&e))?.flatten()}else{None};
        let native_expected=if let Some(binding)=self.native_source_binding.as_mut(){
            if self.input_keys_pressed!=0||!self.input_last_key_name.is_empty()||self.input_pointer_x_i32!=0||self.input_pointer_y_i32!=0
                ||!self.param_overrides.is_empty()||!self.pending_ai_injections.is_empty()||self.input_dt!=crate::input_receipt::alpha_host_dt(){
                return Err(JsValue::from_str("E_NATIVE_SOURCE_INPUT_UNSUPPORTED: 이 Native 원문 실행은 기본 입력만 지원합니다"));
            }
            if binding.first_frame_pending{
                let receipt=binding.first_input_receipt.take().ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_INPUT_RECEIPT"))?;
                binding.first_frame_pending=false;
                let mut frame=self.current_state_json_owner();
                frame.value_mut()["tick_id"]=receipt["input_snapshot"]["madi"].clone();
                frame.value_mut()["input_receipt"]=receipt.into_parent_value();
                return Ok(JsValue::from_str(&frame.compact_text()));
            }
            let next=self.tick_id.checked_add(1)
                .ok_or_else(||JsValue::from_str("E_NATIVE_SOURCE_MADI_LIMIT"))?;
            Some(native_source_exchange(&json!({"operation":"run_to","authored_project_json_utf8":binding.authored,"next_tick":next.to_string()}),native_catalog.as_ref())?)
        }else{None};
        let input = self.ordinary_input_snapshot();

        let preparation = if self.native_source_binding.is_none() && (expose_pause || self.runner.ordinary_update_paused()) {
            loop {
                match self.runner.poll_ordinary_update_for_host(
                    self.world.world(), &input, &self.defaults, &self.param_overrides,
                ) {
                    Ok(Some(candidate)) => break Ok(candidate),
                    Ok(None) if expose_pause => {
                        #[cfg(not(feature = "web-course-starter"))]
                        {
                            let (parent, _, _) = self.ordinary_archive_context(&input)?;
                            self.runner.bind_ordinary_pause_parent(parent).map_err(|reason| JsValue::from_str(&reason))?;
                        }
                        return Ok(JsValue::from_str(&json!({
                            "schema": "ddn.ordinary-work-slice.v1",
                            "status": "paused",
                            "next_madi": self.tick_id,
                            "state_hash": current_state_hash(&self.world, &self.view_prefixes),
                            "committed_work_cost_receipt": self.runner.work_cost_receipt(),
                            "replay_capsule_bytes": self.runner.ordinary_capsule_bytes(),
                        }).to_string()));
                    }
                    Ok(None) => continue,
                    Err(error) => break Err(error),
                }
            }
        } else {
            self.runner.prepare_update_for_host(self.world.world(), &input, &self.defaults, &self.param_overrides)
        };
        let prepared = preparation.map_err(|error| {
                let already_mapped = error.diagnostic_authored_path().is_some();
                let diagnostic = runtime_surface::execution_error_diagnostic(error, &self.source_path);
                let diagnostic = match (&self.saved_project_owner, already_mapped) {
                    (Some(owner), false) => owner.sources().preparation().mapped_step_diagnostic(diagnostic),
                    _ => diagnostic,
                };
                web_public_diagnostic(diagnostic.to_json_value())
            })?;
        self.finish_ordinary_step(input, prepared, native_expected.as_deref(), delta, input_delta, single_patch)
            .map(|text| JsValue::from_str(&text))
            .map_err(|error| JsValue::from_str(&error))
    }

    // Keep acceptance and rollback testable without constructing a JS value.
    fn finish_ordinary_step(
        &mut self, input: InputSnapshot, mut prepared: crate::ddn_runtime::PreparedDdnUpdate,
        native_expected: Option<&JsonValue>, delta: bool, input_delta: bool, single_patch: bool,
    ) -> Result<String, String> {
        let output = &mut prepared.output;
        let public_observations = crate::unit_wire::SnapshotJsonOwner::from_value(JsonValue::Array(
            public_observation_events_json(&output.public_observations)?));

        let mut sink = ddonirang_core::signals::VecSignalSink::default();
        // Observation and view resolution may fail even after evaluation succeeds.
        // Keep the world and runner history unpublished until both have been checked.
        let mut candidate = DetNuri::new();
        *candidate.world_mut() = self.world.world().clone();
        candidate.apply_patch(&output.patch, input.tick_id, &mut sink);
        if let Some(expected) = native_expected {
            if expected["summary"]["state_hash"]!=current_state_hash(&candidate,&self.view_prefixes)
                ||expected["summary"]["next_tick_id"]!=self.tick_id+1 {
                return Err("E_NATIVE_SOURCE_PARITY: Native·WASM 결과가 달라 게시하지 않았습니다".into());
            }
        }

        let state_hash = current_state_hash(&candidate, &self.view_prefixes);
        let mut next_projection = output.bogae_projection.take();
        let input_json = serialize_input_snapshot(&input, Some(self.rng_seed));
        let mut frame = crate::unit_wire::SnapshotJsonOwner::from_value(json!({
            "committed_madi": input.tick_id,
            "state_hash": state_hash,
            "input_snapshot": input_json,
            "public_observations": null,
            "input_snapshot_sha256": crate::input_receipt::snapshot_sha256(&input),
            "input_reads": output.input_reads,
            "tape_v1_recording_error": crate::input_receipt::validate_tape_v1_reads(&output.input_reads).err(),
        }));
        frame.value_mut()["public_observations"] = public_observations.clone().into_parent_value();
        let parameters = serialize_param_overrides(&self.param_overrides);
        if !self.committed_parameters.is_null() {
            let mut changes = serde_json::Map::new();
            for (name, value) in parameters.as_object().expect("parameter map") {
                if self.committed_parameters.get(name) != Some(value) {
                    changes.insert(name.clone(), value.clone());
                }
            }
            if !changes.is_empty() {
                frame.value_mut()["parameter_changes"] = JsonValue::Object(changes);
            }
        }
        self.public_observation_frames.push(frame.into_parent_value());
        let next_surface = (|| {
            let surface = stage_wasm_public_observation_surface(self, Some(&output.table_selections))?;
            let mut links = None;
            if let Some(projection) = next_projection.as_mut() {
                let source = format!("sha256:{}", self.source_bytes_sha256);
                let revision = format!("sha256:{}", self.canonical_ddn_sha256);
                if output.table_selections.is_empty() {
                    crate::bogae_time::resolve_result_tables_in_execution(
                        projection, &self.public_observation_frames, &source, &revision, None,
                    )?;
                } else {
                    let (selected, point_links) =
                        crate::bogae_time::resolve_typed_result_tables_with_point_links(
                            projection, &self.public_observation_frames, &source, &revision,
                            &output.table_selections, None,
                        )?;
                    crate::unit_wire::replace_retained_json(projection, selected);
                    links = point_links;
                }
            }
            Ok::<_, String>((surface, links))
        })();
        // Keep the prior allocation out of the candidate on non-append
        // paths. On the append path, a rejected candidate only truncates its
        // own suffix. The ordinary response still includes the entire log.
        let mut borrowed_prefix = None;
        let mut display_outputs = Vec::new();
        let accepted = next_surface.and_then(|(mut surface, links)| {
            let resources = crate::unit_wire::SnapshotJsonOwner::from_value(serialize_world_resources(candidate.world()));
            if crate::output_display::can_append_display(
                &self.display_outputs, &prepared.output.display_outputs, &resources,
            ) {
                borrowed_prefix = Some(self.display_outputs.len());
                display_outputs = std::mem::take(&mut self.display_outputs);
            } else {
                display_outputs = self.display_outputs.clone();
            }
            let mut integer_rational_outputs = self.integer_rational_outputs.clone();
            let mut human_rational_outputs = self.human_rational_outputs.clone();
            retain_wasm_display_outputs(self.j1_human_output, &mut display_outputs,
                &mut integer_rational_outputs, &mut human_rational_outputs,
                std::mem::take(&mut prepared.output.display_outputs), &prepared.output.rational_outputs, &resources);
            let next_tick = self.tick_id.saturating_add(1);
            let observations = public_observations.as_array().expect("observation rows");
            let mut debug_evaluator = self.debug_evaluator.clone();
            let debug_evidence = if let Some(evaluator) = debug_evaluator.as_mut() {
                let mut frame = crate::unit_wire::SnapshotJsonOwner::from_value(json!({
                    "committed_madi": input.tick_id,
                    "state_hash": state_hash,
                    "input_snapshot": input_json,
                    "public_observations": null,
                }));
                frame.value_mut()["public_observations"] = public_observations.clone().into_parent_value();
                evaluator.evaluate_frame(&frame)?
            } else {
                inactive_debug_evidence(input.tick_id, &state_hash)
            };
            let debug_evidence = crate::unit_wire::SnapshotJsonOwner::from_value(debug_evidence);
            let mut meter = self.runner.preview_host_update_meter(&prepared)
                .map_err(|error| runtime_surface::execution_error_diagnostic(error, &self.source_path).to_json_value().to_string())?;
            let (bytes, text) = if delta {
                let mut payload = crate::unit_wire::SnapshotJsonOwner::from_value(json!({
                    "schema": "ddn.step-delta.candidate.v1",
                    "tick_id": input.tick_id,
                    "committed_madi": input.tick_id,
                    "state_hash": state_hash,
                    "public_observation_trace_hash": surface.trace_hash,
                    "input_receipt": crate::input_receipt::receipt(&input, &prepared.output.input_reads),
                    "promise_alerts": sink.diag_events.iter().filter_map(crate::output_display::promise_alert).collect::<Vec<_>>(),
                    "public_observations": null,
                    "debug_pause": null,
                }));
                payload.value_mut()["public_observations"] = public_observations.clone().into_parent_value();
                payload.value_mut()["debug_pause"] = debug_evidence.clone().into_parent_value();
                attach_wasm_observation_delta(
                    &mut payload, &surface.trace, &surface.table_projection, input.tick_id,
                );
                if crate::ddn_runtime::work_ended(candidate.world()) {
                    payload.value_mut()["done"] = json!(true);
                }
                crate::bogae_projection::attach(payload.value_mut(), next_projection.as_ref());
                if let Some(links) = links.as_ref() {
                    payload.value_mut()["bogae_xy_point_links"] = crate::unit_wire::SnapshotJsonOwner::clone_from_value(links).into_parent_value();
                }
                let rows: Vec<_> = display_outputs.iter().filter(|row| row.madi == input.tick_id).cloned().collect();
                attach_wasm_display_outputs(payload.value_mut(), &rows, &integer_rational_outputs);
                if input_delta {
                    if input.tick_id == 0 {
                        payload.value_mut()["first_rng_base_seed"] =
                            json!(crate::input_receipt::exact_u64_text(self.rng_seed));
                    }
                    payload.value_mut()["done"] = json!(crate::ddn_runtime::work_ended(candidate.world()));
                    let human = crate::output_display::human_history_json(
                        &state_hash, &rows, &human_rational_outputs);
                    if human["rows"].as_array().is_some_and(|items| !items.is_empty()) {
                        payload.value_mut()["human_output_display"] = human;
                    }
                    // A successful prefix borrow proves that all earlier lines
                    // survived in order. Only send a replacement if that proof
                    // failed and the committed prefix actually changed.
                    if borrowed_prefix.is_none() && !self.display_outputs.is_empty()
                        && !display_outputs.starts_with(&self.display_outputs)
                    {
                        payload.value_mut()["output_replacement"] = json!(&display_outputs);
                    }
                }
                if !prepared.output.cancelled_output_texts.is_empty() {
                    payload.value_mut()["cancelled_output_texts"] = json!(&prepared.output.cancelled_output_texts);
                }
                let bytes = runtime_surface::seal_result_artifact_receipt(payload.value_mut(), &mut meter, &self.source_path)?;
                (bytes, payload.compact_text())
            } else {
                let (columns, row) = collect_columns_and_row(candidate.world());
                let streams = collect_streams(candidate.world());
                let view_meta = build_view_meta(candidate.world());
                let view_hash = hash_json_string(&view_meta);
                let primary_view_decision = crate::primary_view::decide(
                    &view_meta, &self.source_bytes_sha256, &self.canonical_ddn_sha256, &state_hash, &view_hash,
                );
                let snapshot_resources = crate::unit_wire::SnapshotJsonOwner::from_value(serialize_world_resources_snapshot(candidate.world()));
                let snapshot_params = serialize_param_overrides(&self.param_overrides);
                // The single response keeps the complete list only in state.patch.
                let patch_json = crate::unit_wire::SnapshotJsonOwner::from_value(
                    serialize_patch(&prepared.output.patch),
                );
                let snapshot = crate::unit_wire::SnapshotJsonOwner::from_value(build_wasm_state_snapshot_v2(
                    snapshot_resources.into_parent_value(), snapshot_params, Vec::new(),
                    next_tick, self.runner.preview_host_scene_history(&prepared)));
                let payload = json!({
                    "schema": ENGINE_RESPONSE_SCHEMA,
                    "tick_id": input.tick_id,
                    "committed_madi": input.tick_id,
                    "input_receipt": crate::input_receipt::receipt(&input, &prepared.output.input_reads),
                    "state_hash": state_hash,
                    "input": input_json.clone(),
                    "resources": null,
                    "channels": columns.clone(),
                    "row": row.clone(),
                    "observation_columns": null,
                    "output_rows": null,
                    "public_observation_trace": null,
                    "public_observation_trace_hash": surface.trace_hash.clone(),
                    "public_observation_table_projection": null,
                    "public_observations": null,
                    "debug_pause": null,
                    "streams": streams.clone(),
                    "patch": null,
                    "state": {
                        "tick_id": input.tick_id,
                        "committed_madi": input.tick_id,
                        "input": input_json,
                        "resources": null,
                        "channels": columns,
                        "row": row,
                        "public_observations": null,
                        "debug_pause": null,
                        "patch": null,
                        "streams": streams,
                        "snapshot_v2": null
                    },
                    "view_meta": view_meta,
                    "view_hash": view_hash,
                    "primary_view_decision": primary_view_decision,
                });
                let mut payload = crate::unit_wire::SnapshotJsonOwner::from_value(payload);
                payload.value_mut()["resources"] = resources.clone().into_parent_value();
                payload.value_mut()["state"]["resources"] = resources.into_parent_value();
                payload.value_mut()["state"]["snapshot_v2"] = snapshot.into_parent_value();
                if single_patch {
                    let frame = payload.value_mut().as_object_mut().expect("step response object");
                    frame.remove("patch");
                    frame.insert("engine_schema".into(), json!(ENGINE_RESPONSE_SCHEMA));
                    frame.insert("schema".into(), json!("ddn.step-compact.candidate.v1"));
                    frame.insert("patch_mode".into(), json!("single"));
                } else {
                    payload.value_mut()["patch"] = patch_json.clone().into_parent_value();
                }
                payload.value_mut()["state"]["patch"] = patch_json.into_parent_value();
                if crate::ddn_runtime::work_ended(candidate.world()) {
                    payload.value_mut()["done"] = json!(true);
                }
                attach_wasm_observation_tail(&mut payload, &surface.trace, observations, &debug_evidence);
                crate::bogae_projection::attach(payload.value_mut(), next_projection.as_ref());
                if let Some(links) = links.as_ref() {
                    payload.value_mut()["bogae_xy_point_links"] = crate::unit_wire::SnapshotJsonOwner::clone_from_value(links).into_parent_value();
                }
                attach_wasm_display_outputs(payload.value_mut(), &display_outputs, &integer_rational_outputs);
                if !prepared.output.cancelled_output_texts.is_empty() {
                    payload.value_mut()["cancelled_output_texts"] = json!(&prepared.output.cancelled_output_texts);
                }
                // Identifiers can repeat across invocations. An independent run-summary
                // cannot certify this VM's committed world or its reference authority.
                // Bind the actual first frame, input and work meter inside Rust; never
                // replace its hash with a replay's hash or promote it to saved custody.
                if self.runner.has_temporary_registration() && next_tick == 1 {
                    payload.value_mut()["temporary_committed_summary"] = json!({
                        "schema": "ddn.ddonirang_tool.shared_run_summary.v1",
                        "binding_scope": "temporary_same_vm_first_committed_frame",
                        "source_profile_identity": crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
                        "execution_envelope": {"source_bytes_sha256": self.source_bytes_sha256},
                        "state_hash": state_hash,
                        "input_receipts": [crate::input_receipt::receipt(&input, &prepared.output.input_reads)],
                        "input_record_sha256": crate::input_receipt::record_sha256(std::slice::from_ref(&input)),
                        "work_cost_receipt": null,
                        "output_log_texts": display_outputs.iter().map(|row|row.text.clone()).collect::<Vec<_>>(),
                    });
                }
                // The response still includes the entire prefix. Lend its owned
                // values to the serializer, then restore them before any refusal
                // can leave the candidate or roll back the newly appended frame.
                let exchange_history = |payload: &mut JsonValue, frames: &mut Vec<JsonValue>,
                                        surface: &mut PublicObservationSurface| {
                    std::mem::swap(frames, payload["state"]["snapshot_v2"]["public_observation_frames"]
                        .as_array_mut().expect("constructed observation frame array"));
                    std::mem::swap(surface.trace.value_mut(), &mut payload["public_observation_trace"]);
                    std::mem::swap(surface.table_projection.value_mut(), &mut payload["public_observation_table_projection"]);
                };
                exchange_history(payload.value_mut(), &mut self.public_observation_frames, &mut surface);
                let encoded = runtime_surface::seal_result_artifact_receipt(payload.value_mut(), &mut meter, &self.source_path)
                    .map(|bytes| (bytes, payload.compact_text()));
                exchange_history(payload.value_mut(), &mut self.public_observation_frames, &mut surface);
                encoded?
            };
            debug_assert_eq!(text.len(), bytes);
            let output = self.runner.commit_prepared_update_with_artifact(prepared, Some(candidate.world()), Some(bytes))
                .map_err(|error| runtime_surface::execution_error_diagnostic(error, &self.source_path).to_json_value().to_string())?;
            Ok((output, surface, links, integer_rational_outputs,
                human_rational_outputs, debug_evaluator, debug_evidence, next_tick, text))
        });
        let (output, surface, links, integer_rational_outputs,
            human_rational_outputs, debug_evaluator, debug_evidence, next_tick, text) = match accepted {
            Ok(accepted) => accepted,
            Err(error) => {
                if let Some(len) = borrowed_prefix {
                    display_outputs.truncate(len);
                    self.display_outputs = display_outputs;
                }
                crate::unit_wire::clear_retained_json_option(&mut next_projection);
                if let Some(frame) = self.public_observation_frames.pop() {
                    drop(crate::unit_wire::SnapshotJsonOwner::from_value(frame));
                }
                return Err(error);
            }
        };
        self.world = candidate;
        self.pending_ai_injections.clear();
        self.last_patch = Some(output.patch);
        publish_wasm_public_observation_surface(self, surface);
        crate::unit_wire::clear_retained_json_option(&mut self.last_bogae_projection);
        crate::unit_wire::clear_retained_json_option(&mut self.last_bogae_xy_point_links);
        self.last_bogae_projection = next_projection;
        self.last_bogae_xy_point_links = links;
        self.display_outputs = display_outputs;
        self.integer_rational_outputs = integer_rational_outputs;
        self.human_rational_outputs = human_rational_outputs;
        self.tick_id = next_tick;
        if !self.committed_parameters.is_null() { self.committed_parameters = parameters; }
        crate::unit_wire::clear_retained_json_rows(&mut self.last_public_observations);
        self.last_public_observations = copy_wasm_json_rows(public_observations.as_array().expect("observation rows"));
        self.debug_evaluator = debug_evaluator;
        crate::unit_wire::replace_retained_json(&mut self.last_debug_evidence, debug_evidence.into_parent_value());
        Ok(text)
    }

    pub fn run_ticks(&mut self, count: u32) -> Result<JsValue, JsValue> {
        #[cfg(not(feature = "web-course-starter"))]
        if self.model_source.is_some() {
            if count != 1 { return Err(JsValue::from_str("E_MODEL_ONESHOT_TICKS: 모형 실험은 한 번의 명시 실행만 받습니다")); }
            return self.step_one();
        }

        let count = count.max(1);
        let mut state = JsValue::NULL;
        for _ in 0..count {
            state = self.step_one()?;
            if self
                .last_debug_evidence
                .get("triggered")
                .and_then(JsonValue::as_bool)
                == Some(true)
            {
                break;
            }
        }

        if self
            .last_debug_evidence
            .get("triggered")
            .and_then(JsonValue::as_bool)
            == Some(true)
        {
            return Ok(state);
        }

        // As in the Native batch: without an authored End there is nothing to
        // finish, and running the source once more would add an extra madi.
        if !self.runner.has_compatibility_finish_hook() {
            return Ok(state);
        }

        let input = InputSnapshot {
            tick_id: self.tick_id.saturating_sub(1),
            dt: self.input_dt,
            keys_pressed: self.input_keys_pressed,
            last_key_name: self.input_last_key_name.clone(),
            pointer_x_i32: self.input_pointer_x_i32,
            pointer_y_i32: self.input_pointer_y_i32,
            ai_injections: Vec::new(),
            net_events: Vec::new(),
            frame_source: InputSource::Person,
            rng_seed: ddonirang_core::deterministic_mix::tick_seed(self.rng_seed, self.tick_id.saturating_sub(1)),
        };
        let output = self
            .runner
            .run_finish_with_param_overrides(
                self.world.world(),
                &input,
                &self.defaults,
                &self.param_overrides,
            )
            .map_err(|err| JsValue::from_str(&err))?;
        if !output.patch.ops.is_empty() || self.runner.has_pending_lifecycle_commit() {
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            if self.runner.has_pending_lifecycle_commit() {
                let mut candidate=DetNuri::new();*candidate.world_mut()=self.world.world().clone();
                candidate.apply_patch(&output.patch,input.tick_id,&mut sink);
                self.runner.commit_lifecycle_world(candidate.world(),input.tick_id).map_err(|error|JsValue::from_str(&error))?;
                self.world=candidate;
            }else{
                self.world.apply_patch(&output.patch, input.tick_id, &mut sink);
            }
            self.last_patch = Some(output.patch);
            let resources = serialize_world_resources(self.world.world());
            self.retain_display_outputs(output.display_outputs, &output.rational_outputs, &resources);
            state = self.get_state_json();
        }
        Ok(state)
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn apply_currentline_cell(
        &self,
        source: &str,
        context_json: Option<String>,
    ) -> Result<JsValue, JsValue> {
        self.apply_currentline_cell_with_source_profile(
            source, crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY, context_json,
        )
    }

    /// Execute a cell in isolation and return its committed context.
    #[cfg(not(feature = "web-course-starter"))]
    pub fn apply_currentline_cell_with_source_profile(
        &self,
        source: &str,
        source_profile_identity: &str,
        context_json: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let result = crate::currentline_workflow::execute_currentline_with_supported_profile(
            source, &self.source_path, context_json.as_deref(), source_profile_identity,
        ).map_err(|error| JsValue::from_str(&error.message))?;
        let mut payload = result.summary;
        if let Some(display) = result.human_output_display {
            payload["human_output_display"] = display;
        }
        payload["currentline_context"] = serde_json::from_str(&result.context_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(JsValue::from_str(&payload.to_string()))
    }

    pub fn get_state_hash(&self) -> String {
        #[cfg(not(feature = "web-course-starter"))]
        if let Some(model) = self.model_source.as_ref() { return model.state()["state_hash"].as_str().unwrap_or("").into(); }
        current_state_hash(&self.world, &self.view_prefixes)
    }

    pub fn get_state_json(&self) -> JsValue {
        let Some(status) = self.saved_reproduction_status else {
            return JsValue::from_str(&self.current_state_json_text());
        };
        let mut response = self.current_state_json_owner();
        response.value_mut()["reproduction_status"] = status.into();
        JsValue::from_str(&crate::unit_wire::serialize_resource_snapshot_json(&response))
    }

    /// The screen reads this separately from the structured state and any
    /// saved snapshot. Output rows retain the identity of the committed log.
    pub fn get_human_output_display_json(&self) -> String {
        crate::output_display::human_history_json(
            &self.get_state_hash(), &self.display_outputs, &self.human_rational_outputs,
        ).to_string()
    }

    /// Presentation only: the screen reads these after a committed step.
    /// Alerts are not ordinary output or part of the saved world.
    pub fn get_promise_alerts_json(&self) -> String {
        let alerts: Vec<_> = self.last_patch.iter().flat_map(|patch| patch.ops.iter())
            .filter_map(|op| match op {
                PatchOp::EmitSignal { signal: ddonirang_core::signals::Signal::Diag { event }, .. } =>
                    crate::output_display::promise_alert(event),
                _ => None,
            }).collect();
        json!(alerts).to_string()
    }

    // Keep the ordinary response bytes testable on Native without constructing
    // a wasm-bindgen JS value. This is the same product snapshot path.
    fn current_state_json_text(&self) -> String {
        crate::unit_wire::serialize_resource_snapshot_json(&self.current_state_json_owner())
    }
    fn current_state_json_owner(&self)->crate::unit_wire::SnapshotJsonOwner{
        #[cfg(not(feature = "web-course-starter"))]
        if let Some(model) = self.model_source.as_ref() { return crate::unit_wire::SnapshotJsonOwner::clone_from_value(model.state()); }
        let resources = crate::unit_wire::SnapshotJsonOwner::from_value(serialize_world_resources(self.world.world()));
        let (columns, row) = collect_columns_and_row(self.world.world());
        let streams = collect_streams(self.world.world());
        let view_meta = build_view_meta(self.world.world());
        let view_hash = hash_json_string(&view_meta);
        let state_hash = current_state_hash(&self.world, &self.view_prefixes);
        let primary_view_decision = crate::primary_view::decide(
            &view_meta,
            &self.source_bytes_sha256,
            &self.canonical_ddn_sha256,
            &state_hash,
            &view_hash,
        );
        let snapshot_resources = crate::unit_wire::SnapshotJsonOwner::from_value(serialize_world_resources_snapshot(self.world.world()));
        let snapshot_params = serialize_param_overrides(&self.param_overrides);
        let committed_madi = last_committed_madi(&self.public_observation_frames);
        let snapshot = crate::unit_wire::SnapshotJsonOwner::from_value(build_wasm_state_snapshot_v2(
            snapshot_resources.into_parent_value(), snapshot_params,
            self.public_observation_frames.iter().map(|frame|
                crate::unit_wire::SnapshotJsonOwner::clone_from_value(frame).into_parent_value()).collect(),
            self.tick_id, self.runner.scene_history_snapshot()));
        let payload = json!({
            "schema": ENGINE_RESPONSE_SCHEMA,
            "tick_id": self.tick_id,
            "committed_madi": committed_madi.clone(),
            "state_hash": state_hash,
            "input": serialize_input_state(self),
            "resources": null,
            "channels": columns.clone(),
            "row": row.clone(),
            "observation_columns": null,
            "output_rows": null,
            "public_observation_trace": null,
            "public_observation_trace_hash": self.public_observation_trace_hash.clone(),
            "public_observation_table_projection": null,
            "public_observations": null,
            "debug_pause": null,
            "streams": streams.clone(),
            "state": {
                "tick_id": self.tick_id,
                "committed_madi": committed_madi,
                "input": serialize_input_state(self),
                "resources": null,
                "channels": columns,
                "row": row,
                "public_observations": null,
                "debug_pause": null,
                "patch": JsonValue::Array(Vec::new()),
                "streams": streams,
                "snapshot_v2": null
            },
            "view_meta": view_meta,
            "view_hash": view_hash,
            "primary_view_decision": primary_view_decision,
        });
        let mut payload = crate::unit_wire::SnapshotJsonOwner::from_value(payload);
        payload.value_mut()["resources"] = resources.clone().into_parent_value();
        payload.value_mut()["state"]["resources"] = resources.into_parent_value();
        payload.value_mut()["state"]["snapshot_v2"] = snapshot.into_parent_value();
        if crate::ddn_runtime::work_ended(self.world.world()) {
            payload.value_mut()["done"] = json!(true);
        }
        attach_wasm_observation_response(&mut payload, self);
        crate::bogae_projection::attach(payload.value_mut(), self.last_bogae_projection.as_ref());
        if let Some(links) = self.last_bogae_xy_point_links.as_ref() {
            payload.value_mut()["bogae_xy_point_links"] = crate::unit_wire::SnapshotJsonOwner::clone_from_value(links).into_parent_value();
        }
        self.attach_display_outputs(payload.value_mut());
        // A3-P11: outside the closed resource/snapshot wire; full u64 text.
        payload.value_mut()["runner_input_history"] = json!({
            "schema": "ddn.runner_input_history.v1",
            "consumed_keys_decimal": self.runner.consumed_keys_pressed().to_string(),
        });
        payload
    }

    pub fn get_input_state_json(&self) -> JsValue {
        JsValue::from_str(&serialize_input_state(self).to_string())
    }

    #[cfg(not(feature = "web-course-starter"))]
    pub fn restore_state(&mut self, state_json: &str) -> Result<JsValue, JsValue> {
        self.restore_runtime_state(state_json)
    }
    fn restore_state_with_complete_frame(&mut self,state_json:&str,frame:Option<crate::unit_wire::CompleteStateFrameV1<'_>>)->Result<JsValue,JsValue>{
        self.runner.validate_lifecycle_restore().map_err(|error|JsValue::from_str(&error))?;
        let catalog=self.saved_project_owner.as_ref()
            .map(|owned|owned.registration().map(|registration|registration.saved_nominal_catalog(owned)).transpose())
            .transpose().map_err(|err|JsValue::from_str(&err))?.flatten();
        let payload = crate::unit_wire::parse_snapshot_json_with_catalog(state_json,catalog.as_ref())
            .map_err(|err| JsValue::from_str(&format!("restore_state: JSON 파싱 실패: {err}")))?;
        // Validate before publishing any staged world. Source-bound projects
        // cannot resume an older private artifact that omitted this history.
        let consumed_keys = match payload.get("runner_input_history") {
            Some(value) => {
                let invalid = || JsValue::from_str("E_PROJECT_RUNTIME_INPUT_HISTORY: 처리한 입력 이력이 올바르지 않습니다.");
                let object = value.as_object().ok_or_else(invalid)?;
                if object.len() != 2 || value["schema"] != "ddn.runner_input_history.v1" {
                    return Err(invalid());
                }
                let text = value["consumed_keys_decimal"].as_str().ok_or_else(invalid)?;
                let keys = text.parse::<u64>().map_err(|_| invalid())?;
                if keys.to_string() != text { return Err(invalid()); }
                keys
            }
            None if self.saved_project_owner.is_some() => return Err(JsValue::from_str(
                "E_PROJECT_RUNTIME_INPUT_HISTORY: 저장 작품에 처리한 입력 이력이 없습니다.")),
            None => 0,
        };
        let schema = payload
            .get("schema")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if schema != ENGINE_RESPONSE_SCHEMA {
            return Err(JsValue::from_str(&format!(
                "restore_state: 지원하지 않는 schema: {schema}"
            )));
        }

        let ordinary = frame.is_none() && self.saved_project_owner.is_none() && self.native_source_binding.is_none();
        let tuple_plan = self.runner.saved_tuple_restore_plan().or_else(|| {
            if ordinary { self.runner.ordinary_scalar_restore_plan() } else { None }
        });
        let mut staged = crate::unit_wire::runtime_checkpoint::stage_runtime_state_with_complete_frame(
            &payload,
            &self.source_path,
            &self.source_bytes_sha256,
            &self.canonical_ddn_sha256,
            tuple_plan.as_ref(),
            catalog.as_ref(),
            frame,
        )
        .map_err(|err| JsValue::from_str(&format!("restore_state: {err}")))?;
        self.runner.validate_persisted_records(staged.world.world())
            .map_err(|err| JsValue::from_str(&format!("restore_state: {err}")))?;
        if staged.tick_id>0 {
            self.runner.validate_restored_derived_world(staged.world.world())
                .map_err(|err|JsValue::from_str(&format!("restore_state: {err}")))?;
        }
        crate::input_receipt::validate_alpha_host_dt(staged.input.dt)
            .map_err(|message| JsValue::from_str(&message))?;
        let state_hash = current_state_hash(&staged.world, &self.view_prefixes);
        let view_hash = hash_json_string(&build_view_meta(staged.world.world()));
        let diag = restore_hash_diags(&payload, &state_hash, &view_hash);
        let display_outputs = crate::output_display::restore(&payload)
            .map_err(|err| JsValue::from_str(&err))?;
        let human_history = crate::output_display::restore_saved_history(&payload, &display_outputs)
            .map_err(|err| JsValue::from_str(&err))?;
        if payload.get("output_display").is_some()
            && payload["output_display"]["world_state_hash"] != state_hash {
            return Err(JsValue::from_str("E_OUTPUT_DISPLAY_SNAPSHOT: 표시 정보가 복원한 세계와 다릅니다."));
        }

        // Native and saved projects retain their separate checked owners.
        let (table_history, point_links) = if ordinary {
            self.restore_ordinary_table_views(&mut staged)
                .map_err(|error| JsValue::from_str(&error))?
        } else {
            (None, None)
        };
        self.world = staged.world;
        self.param_overrides = staged.param_overrides;
        self.tick_id = staged.tick_id;
        self.rng_seed = staged.input.rng_seed;
        self.input_keys_pressed = staged.input.keys_pressed;
        self.input_last_key_name = staged.input.last_key_name;
        self.input_pointer_x_i32 = staged.input.pointer_x_i32;
        self.input_pointer_y_i32 = staged.input.pointer_y_i32;
        self.input_dt = staged.input.dt;
        self.last_patch = None;
        self.pending_ai_injections.clear();
        self.runner.reset_transient_state();
        self.debug_evaluator = None;
        crate::unit_wire::replace_retained_json(
            &mut self.last_debug_evidence,
            restored_inactive_debug_evidence(&payload, self.tick_id, &state_hash),
        );
        self.clear_retained_observation_json();
        self.last_public_observations = match staged.last_public_observations.into_parent_value() {
            JsonValue::Array(values)=>values,_=>unreachable!("staged observations are an array"),
        };
        self.runner.restore_consumed_keys_pressed(consumed_keys);
        self.runner.restore_scene_history(staged.scene_history);
        self.runner.restore_table_selection_history_after_rollback(table_history);
        crate::unit_wire::clear_retained_json_option(&mut self.last_bogae_xy_point_links);
        self.last_bogae_xy_point_links = point_links;
        self.last_bogae_projection=staged.bogae_projection.map(crate::unit_wire::SnapshotJsonOwner::into_parent_value);
        // Restore the explicitly stored non-world projection, never guess from text.
        self.display_outputs = display_outputs;
        self.integer_rational_outputs.clear();
        self.human_rational_outputs = human_history;
        // A legacy prefix has no authority for a new delta history.
        self.committed_parameters = if staged.public_observation_frames.as_array()
            .is_some_and(|frames| frames.is_empty() || frames.iter().any(|f| f.get("parameter_changes").is_some())) {
            serialize_param_overrides(&self.param_overrides)
        } else { JsonValue::Null };
        self.public_observation_frames = match staged.public_observation_frames.into_parent_value() {
            JsonValue::Array(values)=>values,_=>unreachable!("staged frames are an array"),
        };
        self.public_observation_trace = staged.observation_surface.trace.into_parent_value();
        self.public_observation_trace_hash = staged.observation_surface.trace_hash;
        self.public_observation_table_projection = staged.observation_surface.table_projection.into_parent_value();

        let (columns, row) = collect_columns_and_row(self.world.world());
        let mut out = crate::unit_wire::SnapshotJsonOwner::from_value(json!({
            "ok": true,
            "tick": self.tick_id,
            "committed_madi": last_committed_madi(&self.public_observation_frames),
            "columns": columns,
            "row": row,
            "observation_columns": null,
            "output_rows": null,
            "public_observation_trace": null,
            "public_observation_trace_hash": self.public_observation_trace_hash,
            "public_observation_table_projection": null,
            "state_hash": state_hash,
            "view_hash": view_hash,
            "diag": diag,
        }));
        attach_wasm_observation_response(&mut out, self);
        Ok(JsValue::from_str(&out.compact_text()))
    }

    pub fn inject_ai_action(&mut self, key: &str, value_json: &str) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        self.pending_ai_injections
            .push((trimmed.to_string(), value_json.to_string()));
    }

    pub fn clear_ai_injections(&mut self) {
        self.pending_ai_injections.clear();
    }
}

mod observation_results;
use observation_results::*;

#[derive(Clone, Copy, Default)]
struct StreamMeta {
    capacity: Option<u64>,
    head: Option<u64>,
    len: Option<u64>,
}

impl StreamMeta {
    fn has_any(self) -> bool {
        self.capacity.is_some() || self.head.is_some() || self.len.is_some()
    }

    fn set_from_kind(&mut self, kind: &str, value: Option<u64>) {
        if value.is_none() {
            return;
        }
        match kind {
            "capacity" => self.capacity = value,
            "head" => self.head = value,
            "len" => self.len = value,
            _ => {}
        }
    }
}

mod stream_projection;
use stream_projection::*;

#[cfg(test)]
mod tests;

mod resource_projection;
use resource_projection::*;



/// Explicit observation opt-in. Default verification API remains unchanged.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_observe_algebra_source_json(source:&str,source_path:&str)->Result<String,JsValue> {
    let path=require_wasm_source_path(source_path)?;
    Ok(crate::proof_workflow::observe_algebra_source(source,path).to_string())
}

/// Whole authored artifact observation; saved success is never accepted.
#[cfg(not(feature = "web-course-starter"))]
#[wasm_bindgen]
pub fn wasm_observe_algebra_project_json(artifact:&str)->Result<String,JsValue> {
    Ok(crate::proof_workflow::observe_algebra_project(artifact).to_string())
}

#[cfg_attr(not(feature = "web-course-starter"), wasm_bindgen)]
impl DdnWasmVm {
    pub fn configure_authored_bogae(&mut self, artifact_json: &str) -> Result<(), JsValue> {
        self.require_ordinary_vm()?;
        if let Some(owner) = &self.saved_project_owner {
            let expected = owner.project().save().map_err(|err|JsValue::from_str(&err))?;
            if artifact_json != expected {
                return Err(JsValue::from_str("E_PROJECT_RUNTIME_OWNER_CHANGED: 실행 중인 저장 작품의 보개 정체를 다른 작품으로 바꿀 수 없습니다."));
            }
        }
        if self.tick_id != 0 {
            return Err(JsValue::from_str("E_AUTHORED_BOGAE_LIFECYCLE: 실행을 시작한 뒤 정체를 교체할 수 없습니다"));
        }
        self.runner.configure_authored_bogae(artifact_json).map_err(|err| JsValue::from_str(&err))
    }
}
