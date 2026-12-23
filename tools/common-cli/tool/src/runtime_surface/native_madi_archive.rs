use super::{checkpoint_logical_project_native, NativeLogicalCheckpoint};
use crate::logical_input_tape::{LogicalMadiHandoff, LogicalMadiProgress, LogicalRecordRequest, LogicalWorkSliceOutcome};
use crate::project_revision_envelope_supply::admit_fresh_authored_project;
use crate::unit_wire::resumable_complete_state::CheckpointedLogicalRunV1;
use sha2::{Digest, Sha256};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

pub enum NativeMadiArchiveProgress {
    Paused { next_madi: u64, archive: Vec<u8> },
    Saved(NativeLogicalCheckpoint),
}

/// An archive is bound to the original request and this Windows account.
/// Its paused evaluator is opened after rebuilding and checking its parent.
pub fn record_or_reopen_native_madi_archive(
    authored: &str, input: &LogicalRecordRequest, parent: &[u8], revision: &[u8],
    storage_root: &Path, initialize_store: bool, expected_project_receipt: Option<&[u8]>,
    reopen: Option<&[u8]>, stop_at_pause: bool,
) -> Result<NativeMadiArchiveProgress, String> {
    let root = storage_root.canonicalize().map_err(|error|
        format!("E_LOGICAL_INPUT_MADI_STORE: 저장소 경로를 확인할 수 없습니다 ({error})"))?;
    let root_name: Vec<u16> = root.as_os_str().encode_wide().collect();
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, &(
        "ddn.native.logical-madi-request.v1", &root_name, parent, revision,
        initialize_store, expected_project_receipt,
        <[u8; 32]>::from(Sha256::digest(authored.as_bytes())), input,
    )).map_err(|_| "E_LOGICAL_INPUT_MADI_PACKET: 원 실행 요청을 묶을 수 없습니다")?;
    let binding = digest.finalize().into();
    let paused = reopen.map(|bytes| LogicalMadiHandoff::from_native_archive(bytes, &binding)).transpose()?;
    let start = paused.as_ref().map_or(0, |(index, _)| *index);
    if start > input.snapshots.len() || (paused.is_some() && start == input.snapshots.len()) {
        return Err("E_LOGICAL_INPUT_MADI_PACKET: 봉인본의 마디가 원 실행 요청 안에 없습니다".into());
    }

    let owned = admit_fresh_authored_project(authored.as_bytes())?;
    let mut run = CheckpointedLogicalRunV1::fresh(&owned, input.binding.clone(), crate::ddn_runtime::default_age_target())
        .map_err(|failure| format!("E_PROJECT_RUNTIME_NATIVE: 저장·복원 확인 실패 ({failure:?})"))?;
    if let Some((_, handoff)) = paused {
        // Rebuild the committed prefix through the same local slice owner.
        // The authenticated handoff checks the reconstructed parent and
        // restores the original tentative meter and paused slice position.
        for snapshot in &input.snapshots[..start] {
            run.step(snapshot)?;
        }
        run.accept_native_madi_archive(handoff)?;
    }

    let mut progress = LogicalWorkSliceOutcome::Completed { consumed: input.snapshots.len() };
    for (index, snapshot) in input.snapshots.iter().enumerate().skip(start) {
        let before = run.session().work_slice_before_madi();
        loop {
            match run.poll_work_madi(snapshot)? {
                LogicalMadiProgress::Paused { next_madi } if stop_at_pause => {
                    let handoff = run.hand_off_madi()?;
                    let archive = handoff.into_native_archive(index, &binding)?;
                    return Ok(NativeMadiArchiveProgress::Paused { next_madi, archive });
                }
                LogicalMadiProgress::Paused { .. } => {}
                LogicalMadiProgress::Completed { result } => {
                    drop(crate::unit_wire::SnapshotJsonOwner::from_value(result));
                    break;
                }
            }
        }
        let consumed = index + 1;
        let finished = if stop_at_pause {
            // A protected mid-madi pause was already handed to the caller.
            run.session().work_slice_boundary_reached()
        } else {
            run.session().work_slice_finished_after_madi(before)
        };
        if consumed < input.snapshots.len() && finished {
            progress = LogicalWorkSliceOutcome::Paused { consumed, next_madi: consumed as u64 };
            break;
        }
    }
    checkpoint_logical_project_native(
        &mut run, &owned, parent, revision, &root, initialize_store, expected_project_receipt, progress,
    ).map(NativeMadiArchiveProgress::Saved)
}
