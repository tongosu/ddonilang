//! Ordinary native execution uses the same checked evaluator and protected
//! continuation packet as the authored logical input path.
use super::*;
use crate::ddn_runtime::{DdnRunOutput, DdnRunner};
use ddonirang_core::platform::NuriWorld;
use crate::logical_input_tape::{LogicalMadiSeal, MadiPacket, MadiPacketKind};
use sha2::{Digest, Sha256};

const BOUNDARY: &[u8] = b"ddn.ordinary-committed-boundary.v1";

pub(super) struct OrdinaryArchiveReopen {
    pub(super) index: u64,
    pub(super) kind: MadiPacketKind,
    pub(super) packet: Vec<u8>,
    pub(super) seal: LogicalMadiSeal,
}

pub(super) struct OrdinaryArchivePaused {
    pub(super) index: u64,
    pub(super) kind: MadiPacketKind,
    pub(super) packet: Vec<u8>,
    pub(super) report: JsonValue,
}

pub(super) struct OrdinaryArchiveControl {
    pub(super) request: [u8; 32],
    pub(super) reopen: Option<OrdinaryArchiveReopen>,
    pub(super) stop_at_pause: bool,
    pub(super) paused: Option<OrdinaryArchivePaused>,
}

impl OrdinaryArchiveControl {
    pub(super) fn validate_count(&self, ticks: u64) -> Result<(), String> {
        if self.reopen.as_ref().is_some_and(|reopen| reopen.index >= ticks) {
            return Err("E_WORK_SLICE_ARCHIVE_PACKET: 원 실행 요청에 없는 마디입니다".into());
        }
        Ok(())
    }

    fn save_pause(&mut self, runner: &DdnRunner, world: &NuriWorld, index: u64, kind: MadiPacketKind, packet: Vec<u8>) {
        let capsule_bytes = packet.len();
        let capsule_sha256 = hex::encode(Sha256::digest(&packet));
        self.paused = Some(OrdinaryArchivePaused { index, kind, packet, report: json!({
            "schema": "ddn.ordinary-work-slice.v1",
            "status": "paused", "next_madi": index,
            "boundary": kind == MadiPacketKind::OrdinaryBoundary,
            "replay_capsule_bytes": capsule_bytes,
            "replay_capsule_sha256": capsule_sha256,
            "state_hash": current_state_hash(world),
            "committed_work_cost_receipt": runner.work_cost_receipt(),
        }) });
    }

    pub(super) fn step(
        &mut self, index: u64, runner: &mut DdnRunner, world: &NuriWorld,
        input: &InputSnapshot, defaults: &HashMap<String, Value>,
        input_receipts: &[JsonValue], observations: &[JsonValue], display: &[crate::output_display::OutputDisplay],
        file_path: &str,
    ) -> Result<Option<DdnRunOutput>, ExecutionDiagnostic> {
        let archive_error = |message: String| {
            let code = if message.starts_with("E_WORK_SLICE_ARCHIVE_PACKET") { "E_WORK_SLICE_ARCHIVE_PACKET" }
                else { "E_WORK_SLICE_RESUME_STATE" };
            run_summary_diagnostic(code, message, file_path, "work_slice_archive")
        };
        if self.reopen.as_ref().is_some_and(|reopen| index < reopen.index) {
            // The original committed prefix is re-executed through the same
            // runtime; no bytes in the archive can grant a committed world.
            return runner.run_update_diagnostic_with_control_edges(world, input, defaults, None, None)
                .map(Some).map_err(|error| execution_error_diagnostic(error, file_path));
        }
        let params = BTreeMap::new();
        let parent = |runner: &DdnRunner| -> Result<([u8; 32], [u8; 32]), ExecutionDiagnostic> {
            let binding = runner.ordinary_archive_binding(world, input, defaults, &params).map_err(&archive_error)?;
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &(
                "ddn.native.ordinary-madi-parent.v1", binding, input_receipts, observations,
                display, runner.scene_history_snapshot(),
            )).map_err(|error| archive_error(format!("E_WORK_SLICE_ARCHIVE_PACKET: {error}")))?;
            Ok((hash.finalize().into(), binding))
        };
        if let Some(reopen) = self.reopen.take() {
            let (parent, binding) = parent(runner)?;
            if reopen.index != index { return Err(archive_error("봉인한 마디와 실행 순서가 다릅니다".into())); }
            if reopen.kind == MadiPacketKind::OrdinaryBoundary {
                let packet = MadiPacket::decode(&reopen.packet, &reopen.seal, reopen.kind)
                    .map_err(|reason| archive_error(reason.into()))?;
                if packet.parent != parent || packet.input != binding || packet.instance != self.request
                    || packet.depth != 0 || packet.capsule != BOUNDARY {
                    return Err(archive_error("봉인한 마디 경계와 재열기한 상태가 다릅니다".into()));
                }
            } else {
                runner.accept_ordinary_madi(&reopen.packet, &reopen.seal, parent, binding, &self.request)
                    .map_err(&archive_error)?;
            }
        } else if self.stop_at_pause && runner.ordinary_slice_boundary_reached() {
            let (parent, binding) = parent(runner)?;
            let (packet, _) = MadiPacket { parent, input: binding, instance: self.request.to_vec(), capsule: BOUNDARY.to_vec(),
                capsule_hash: Sha256::digest(BOUNDARY).into(), depth: 0 }.encode(MadiPacketKind::OrdinaryBoundary)
                .map_err(|reason| archive_error(reason.into()))?;
            self.save_pause(runner, world, index, MadiPacketKind::OrdinaryBoundary, packet);
            return Ok(None);
        }
        loop {
            match runner.poll_ordinary_update_for_host(world, input, defaults, &params)
                .map_err(|error| execution_error_diagnostic(error, file_path))? {
                Some(candidate) => return runner.commit_prepared_update(candidate, None)
                    .map(Some).map_err(|error| execution_error_diagnostic(error, file_path)),
                None if self.stop_at_pause => {
                    let (parent, binding) = parent(runner)?;
                    runner.bind_ordinary_pause_parent(parent).map_err(&archive_error)?;
                    let (packet, _) = runner.hand_off_ordinary_madi(parent, binding, self.request.to_vec()).map_err(&archive_error)?;
                    self.save_pause(runner, world, index, MadiPacketKind::Ordinary, packet);
                    return Ok(None);
                }
                None => {}
            }
        }
    }
}

#[cfg(windows)]
pub enum NativeOrdinaryArchiveProgress {
    Paused { report: JsonValue, archive: Vec<u8> },
    Completed(JsonValue),
}

#[cfg(windows)]
pub fn run_ordinary_native_archive(
    source: &str, file_path: &str, requested_ticks: Option<u32>, source_profile_identity: &str,
    reopen: Option<&[u8]>, stop_at_pause: bool,
) -> Result<NativeOrdinaryArchiveProgress, String> {
    let profile = resolve_supported_source_profile(Some(source_profile_identity)).map_err(|error| error.message)?;
    if ddonirang_lang::has_model_surface(source) {
        if profile != SupportedSourceProfile::V1CoreV25 {
            return Err("E_MODEL_SOURCE_PROFILE: 모형 원문의 지원 글판을 명시하세요".into());
        }
        validate_model_oneshot_ticks(requested_ticks)?;
        return run_model_native_archive(source,file_path,reopen,stop_at_pause,StandardResourceLimitsV1::CANDIDATE);
    }
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, &(
        "ddn.native.ordinary-madi-request.v1", crate::logical_source_path::for_evidence(file_path)?,
        <[u8; 32]>::from(Sha256::digest(source.as_bytes())), requested_ticks, source_profile_identity,
        crate::reproduction_identity::engine(),
    )).map_err(|error| format!("E_WORK_SLICE_ARCHIVE_BINDING: {error}"))?;
    let request = hash.finalize().into();
    let reopened = reopen.map(|archive| {
        let mut plain = crate::snapshot_v2_durable_transaction::native::transform_ordinary_madi_archive(archive, false, &request)
            .map_err(|cause| format!("E_WORK_SLICE_ARCHIVE_PACKET: 보호한 실행조각을 열 수 없습니다 ({cause:?})"))?;
        let parsed = (|| {
            let (index, body) = plain.split_first_chunk::<8>().ok_or("E_WORK_SLICE_ARCHIVE_PACKET: 마디 번호가 없습니다")?;
            let (tag, packet) = body.split_first().ok_or("E_WORK_SLICE_ARCHIVE_PACKET: 실행조각 종류가 없습니다")?;
            let kind = match tag { 0 => MadiPacketKind::Ordinary, 1 => MadiPacketKind::OrdinaryBoundary,
                _ => return Err("E_WORK_SLICE_ARCHIVE_PACKET: 알 수 없는 실행조각 종류입니다") };
            let seal = LogicalMadiSeal::for_authenticated_packet(packet);
            Ok(OrdinaryArchiveReopen { index: u64::from_be_bytes(*index), kind, packet: packet.to_vec(), seal })
        })();
        plain.fill(0);
        parsed.map_err(str::to_owned)
    }).transpose()?;
    let mut control = OrdinaryArchiveControl { request, reopen: reopened, stop_at_pause, paused: None };
    let summary = run_summary_with_general_input_supplier(source,file_path,requested_ticks,None,None,None,Some(profile),None,
        0,DEFAULT_UPDATE_NAME,None,false,None,None,None,None,None,None,None,None,None,LegacyCliEvidence::None,None,None,None,Some(&mut control))
        .map_err(|error| error.to_json_value().to_string())?;
    if let Some(paused) = control.paused {
        let mut plain = paused.index.to_be_bytes().to_vec();
        plain.push(if paused.kind == MadiPacketKind::OrdinaryBoundary { 1 } else { 0 });
        plain.extend_from_slice(&paused.packet);
        let archive = crate::snapshot_v2_durable_transaction::native::transform_ordinary_madi_archive(&plain, true, &request)
            .map_err(|cause| format!("E_WORK_SLICE_ARCHIVE_PACKET: 실행조각을 보호할 수 없습니다 ({cause:?})"));
        plain.fill(0);
        return Ok(NativeOrdinaryArchiveProgress::Paused { report: paused.report, archive: archive? });
    }
    Ok(NativeOrdinaryArchiveProgress::Completed(summary))
}

#[cfg(windows)]
fn run_model_native_archive(
    source:&str, path:&str, reopen:Option<&[u8]>, stop_at_pause:bool, limits:StandardResourceLimitsV1,
) -> Result<NativeOrdinaryArchiveProgress,String> {
    use crate::model_runtime::slice_archive::{ModelArchiveBinding,ModelArchiveSlot,ModelResumePacket,take_archive};
    use std::future::Future;
    use std::task::{Context,Poll,Waker};
    let binding=ModelArchiveBinding::new(source,path,limits)?;
    let request=binding.protection_binding()?;
    let resumed=reopen.map(|archive| {
        let mut plain=crate::snapshot_v2_durable_transaction::native::transform_madi_archive(archive,false,&request)
            .map_err(|_|"E_MODEL_WORK_SLICE_ARCHIVE: 보호한 모형 실행조각을 열 수 없습니다".to_string())?;
        let decoded=ModelResumePacket::decode_authenticated(&plain,&binding);
        plain.fill(0);
        decoded
    }).transpose()?;
    let slot=ModelArchiveSlot::default();
    let capture=stop_at_pause.then(||slot.clone());
    let mut pending=std::pin::pin!(model_run_summary_controlled_async(source,path,None,Some(limits),capture,resumed));
    let mut cx=Context::from_waker(Waker::noop());
    loop {
        match pending.as_mut().poll(&mut cx) {
            Poll::Ready(result)=>return result.map(NativeOrdinaryArchiveProgress::Completed)
                .map_err(|error|error.to_json_value().to_string()),
            Poll::Pending if stop_at_pause=>{
                let mut packet=take_archive(&slot)?;
                let protected=crate::snapshot_v2_durable_transaction::native::transform_madi_archive(&packet,true,&request)
                    .map_err(|_|"E_MODEL_WORK_SLICE_ARCHIVE: 모형 실행조각을 보호할 수 없습니다".to_string());
                packet.fill(0);
                return Ok(NativeOrdinaryArchiveProgress::Paused{report:json!({
                    "schema":"ddn.ordinary-work-slice.v1","status":"paused","next_madi":0,
                    "state_hash":crate::model_runtime::empty_state_hash(),"committed_work_cost_receipt":JsonValue::Null,
                }),archive:protected?});
            }
            Poll::Pending=>{}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn native_model_archive_reopens_both_verified_passes_with_account_protection() {
        let source=include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니")
            .replace("끝=4@s","끝=0.25@s");
        let limits=StandardResourceLimitsV1{slice_solver_evaluations:16,..StandardResourceLimitsV1::CANDIDATE};
        let expected=crate::model_runtime::finish_model_future(model_run_summary_async(&source,"spring.ddn",None,Some(limits))).unwrap();
        let mut current=None;let mut pauses=0;
        loop {
            match run_model_native_archive(&source,"spring.ddn",current.as_deref(),true,limits).unwrap() {
                NativeOrdinaryArchiveProgress::Paused{report,archive}=>{
                    pauses+=1;assert!(pauses<=8);assert_eq!(report["state_hash"],crate::model_runtime::empty_state_hash());
                    if pauses==1 {
                        let mut altered=archive.clone();let at=altered.len()/2;altered[at]^=1;
                        assert!(run_model_native_archive(&source,"spring.ddn",Some(&altered),true,limits).is_err());
                        assert!(run_model_native_archive(&source,"different.ddn",Some(&archive),true,limits).is_err());
                    }
                    current=Some(archive);
                }
                NativeOrdinaryArchiveProgress::Completed(summary)=>{assert_eq!(summary,expected);break;}
            }
        }
        assert_eq!(pauses,8);
    }

    #[cfg(windows)]
    #[test]
    fn native_time_projection_archives_reopen_both_verified_passes() {
        let source=include_str!("../../tests/fixtures/model_time_r1/용수철_시간_선언_v25.또니").replace("끝=4@s","끝=0@s");
        let limits=StandardResourceLimitsV1{slice_work_cost:20,..StandardResourceLimitsV1::CANDIDATE};
        let expected=crate::model_runtime::finish_model_future(model_run_summary_async(&source,"projection.ddn",None,Some(limits))).unwrap();
        let max_pauses=expected["work_cost_receipt"]["counters"]["work_cost"].as_u64().unwrap()/limits.slice_work_cost;
        let mut current=None;let mut pauses=0;
        loop {
            match run_model_native_archive(&source,"projection.ddn",current.as_deref(),true,limits).unwrap(){
                NativeOrdinaryArchiveProgress::Paused{report,archive}=>{
                    pauses+=1;assert!(pauses<=max_pauses);assert_eq!(report["state_hash"],crate::model_runtime::empty_state_hash());
                    if pauses==1 {
                        let mut wrong=archive.clone();let at=wrong.len()/2;wrong[at]^=1;
                        assert!(run_model_native_archive(&source,"projection.ddn",Some(&wrong),true,limits).is_err());
                    }
                    current=Some(archive);
                }
                NativeOrdinaryArchiveProgress::Completed(summary)=>{assert_eq!(summary,expected);break;}
            }
        }
        assert!(pauses>=4);
    }

    #[cfg(windows)]
    #[test]
    fn native_exact_archive_reopens_both_verified_passes() {
        let source = include_str!("../../tests/fixtures/model_vm_source_r1/용수철_관계.또니");
        let limits = StandardResourceLimitsV1 { slice_solver_evaluations: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let expected = crate::model_runtime::finish_model_future(model_run_summary_async(source, "exact.ddn", None, Some(limits))).unwrap();
        let mut current = None;
        let mut pauses = 0;
        loop {
            match run_model_native_archive(source, "exact.ddn", current.as_deref(), true, limits).unwrap() {
                NativeOrdinaryArchiveProgress::Paused { report, archive } => {
                    pauses += 1;
                    assert!(pauses <= 4);
                    assert_eq!(report["state_hash"], crate::model_runtime::empty_state_hash());
                    if pauses == 1 {
                        let mut changed = archive.clone();
                        let index = changed.len() / 2;
                        changed[index] ^= 1;
                        assert!(run_model_native_archive(source, "exact.ddn", Some(&changed), true, limits).is_err());
                        assert!(run_model_native_archive(source, "wrong.ddn", Some(&archive), true, limits).is_err());
                    }
                    current = Some(archive);
                }
                NativeOrdinaryArchiveProgress::Completed(summary) => {
                    assert_eq!(summary, expected);
                    break;
                }
            }
        }
        assert_eq!(pauses, 4);
    }

    #[test]
    fn ordinary_native_archive_reopens_registered_display_intents() {
        let items=(1..=130).map(|n|n.to_string()).collect::<Vec<_>>().join(", ");
        let work=format!(r#"(항목) 차림[{items}]에 대해 {{
            통계 <- (차림[1,2,4]) 표준편차.
            길잇값:바른수 := ((("{}" ,500) 되풀이하기) 코드점수).
        }}."#,"a".repeat(1000));
        for subject in [false,true] {
            let source=if subject {
                format!(r#"병사:임자 := {{ 비율:나눔수. 분수:나눔수. }}.
실행:움직씨 := {{
 철수:병사 := (비율=0.5,분수=1/2)인 병사.
 표적:(병사)가리킴 := 철수 가리키기.
 읽은것:(병사,가리킴안됨)맺음 := 표적 읽기.
 읽은것에 따라 {{
  (병사,가리킴안됨)맺음.$잘됨(값)이면 {{
   값.비율 보여주기. 값.분수 보여주기.
   {work}
   값.비율 보여주기. 값.분수 보여주기.
  }}.
  (병사,가리킴안됨)맺음.$안됨(까닭)이면 {{ "실패" 보여주기. }}.
 }}.
}}.
() 실행하기."#)
            } else {
                format!(r#"명찰:이름씨 := {{ 비율:나눔수. 분수:나눔수. }}.
실행:움직씨 := {{
 카드:명찰 := (비율=0.5,분수=1/2)인 명찰.
 카드.비율 보여주기. 카드.분수 보여주기.
 {work}
 카드.비율 보여주기. 카드.분수 보여주기.
}}.
() 실행하기."#)
            };
            let run=|control:Option<&mut OrdinaryArchiveControl>, human:&mut BTreeMap<i64,String>|
                run_summary_with_general_input_supplier(&source,"registered-display.ddn",Some(1),None,
                None,None,Some(resolve_supported_source_profile(Some("v1-core-v25")).unwrap()),None,
                0,DEFAULT_UPDATE_NAME,None,false,None,None,None,None,None,None,None,None,None,LegacyCliEvidence::None,None,None,Some(human),control);
            let mut direct_human=BTreeMap::new();
            let expected=run(None,&mut direct_human).unwrap();
            let expected_display= BTreeMap::from([(1,"0.5".to_owned()),(2,"1/2".to_owned()),(3,"0.5".to_owned()),(4,"1/2".to_owned())]);
            // The override map may omit unchanged structured rows; use the
            // structured result to fill those rows without guessing values.
            let human_rows=|summary:&JsonValue,overrides:&BTreeMap<i64,String>| {
                summary["output_display"]["rows"].as_array().unwrap().iter().map(|row| {
                    let line=row["line_no"].as_i64().unwrap();
                    (line,overrides.get(&line).cloned().unwrap_or_else(||row["text"].as_str().unwrap().to_owned()))
                }).collect::<BTreeMap<_,_>>()
            };
            assert_eq!(human_rows(&expected,&direct_human),expected_display);
            let request=[13;32];
            let mut control=OrdinaryArchiveControl{request,reopen:None,stop_at_pause:true,paused:None};
            let mut pauses=0;
            loop {
                let mut human=BTreeMap::new();
                let result=run(Some(&mut control),&mut human).unwrap();
                if let Some(paused)=control.paused.take() {
                    pauses+=1;
                    assert!(pauses<=8);
                    let seal=LogicalMadiSeal::for_authenticated_packet(&paused.packet);
                    control=OrdinaryArchiveControl{request,reopen:Some(OrdinaryArchiveReopen{
                        index:paused.index,kind:paused.kind,packet:paused.packet,seal,
                    }),stop_at_pause:true,paused:None};
                } else {
                    assert!(pauses>0);
                    assert_eq!(result["state_hash"],expected["state_hash"]);
                    assert_eq!(result["output_log_texts"],expected["output_log_texts"]);
                    assert_eq!(result["work_cost_receipt"]["counters"]["work_cost"],expected["work_cost_receipt"]["counters"]["work_cost"]);
                    assert_eq!(human_rows(&result,&human),expected_display);
                    break;
                }
            }
        }
    }

    #[test]
    fn ordinary_native_archive_reopens_committed_madi_boundary() {
        let source = "매마디:움직씨 := { 1 보여주기. }.";
        let limits = StandardResourceLimitsV1 { slice_committed_madi: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let run = |control: Option<&mut OrdinaryArchiveControl>| run_summary_with_general_input_supplier(source,"archive-boundary.ddn",Some(2),None,
            Some(limits),None,Some(resolve_supported_source_profile(Some("v1-core-v25")).unwrap()),None,
            0,DEFAULT_UPDATE_NAME,None,false,None,None,None,None,None,None,None,None,None,LegacyCliEvidence::None,None,None,None,control);
        let expected = run(None).unwrap();
        let request = [7; 32];
        let mut first = OrdinaryArchiveControl { request, reopen: None, stop_at_pause: true, paused: None };
        let report = run(Some(&mut first)).unwrap();
        let paused = first.paused.unwrap();
        assert_eq!(paused.index, 1);
        assert!(paused.kind == MadiPacketKind::OrdinaryBoundary);
        assert_eq!(report["committed_work_cost_receipt"]["counters"]["committed_madi"], 1);
        let seal = LogicalMadiSeal::for_authenticated_packet(&paused.packet);
        let mut reopened = OrdinaryArchiveControl { request, reopen: Some(OrdinaryArchiveReopen {
            index: paused.index, kind: paused.kind, packet: paused.packet, seal,
        }), stop_at_pause: false, paused: None };
        let result = run(Some(&mut reopened)).unwrap();
        assert_eq!(result, expected);
        assert!(reopened.reopen.is_none());
    }
}
