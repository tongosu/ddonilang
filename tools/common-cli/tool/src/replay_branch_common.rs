//! Existing replay branch I/O; one common execution owner, no legacy evaluator.
use std::{fs,path::Path};
use crate::replay_admission::AdmittedReplayInput;
use crate::geoul_bundle::{checkpoint_path,GeoulBundleWriter,GeoulFramePayload,TraceTier,DEFAULT_CHECKPOINT_STRIDE};
use crate::artifact_output::{existing_file_identity, resolved_artifact_target_key};
use std::collections::HashSet;
use crate::replay_observation::{recorded_input,legacy_numeric_state};
pub(crate) fn run(dir:&Path,at:u64,inject:&Path,out:&Path,entry:Option<&Path>)->Result<(),String>{
 let entry=entry.map(Path::to_path_buf).unwrap_or_else(||dir.join("entry.ddn"));
 if !entry.exists(){return Err(format!("E_REPLAY_ENTRY_MISSING {}",entry.display()));}
 let source=fs::read_to_string(&entry).map_err(|e|format!("E_REPLAY_ENTRY_READ {} {}",entry.display(),e))?;
 let mut admitted=AdmittedReplayInput::open(dir,source.as_bytes())?;
 let count=admitted.frame_count();if count==0{return Err("E_REPLAY_EMPTY_LOG geoul 로그에 프레임이 없습니다".into());}
 if at>=count{return Err(format!("E_REPLAY_BRANCH_AT_RANGE at={} max={}",at,count-1));}
 let mut base=Vec::new();for madi in 0..count{base.push(admitted.read_input_frame(madi)?);}
 let tape=crate::input_tape::read_legacy_input_tape_v1(inject)?;
 let mut snapshots=base[..=at as usize].iter().map(|f|f.snapshot.clone()).collect::<Vec<_>>();
 let seed=base[0].snapshot.rng_seed;let mut last=snapshots.last().unwrap().held_mask;
 for (i,row)in tape.records.iter().enumerate(){
  if row.madi!=i as u32{return Err(format!("E_REPLAY_BRANCH_RECORD_ORDER_MISMATCH record.madi={} idx={}",row.madi,i));}
  let mask=crate::input_tape::mask_from_bytes(&row.held_mask)?;
  snapshots.push(crate::geoul_snapshot::snapshot_from_held_mask(at+1+i as u64,seed,mask,last));last=mask;
 }
 preflight_branch_output(dir, &entry, inject, out, admitted.input_files(), &snapshots)?;
 let(inputs,controls):(Vec<_>,Vec<_>)=snapshots.iter().map(recorded_input).unzip();
 let header=admitted.header().clone();let tier=TraceTier::from_u32(header.trace_tier).unwrap_or(TraceTier::Off);
 let lineage=admitted.lineage().clone();
 let mut writer=GeoulBundleWriter::create(out,header,DEFAULT_CHECKPOINT_STRIDE,&lineage.ssot_version,&lineage.toolchain_version).map_err(|e|format!("E_GEOUL_INIT {} {}",out.display(),e))?;
 fs::write(out.join("entry.ddn"),source.as_bytes()).map_err(|e|format!("E_GEOUL_ENTRY_WRITE {} {}",out.display(),e))?;
 writer.set_entry("entry.ddn",&format!("blake3:{}",blake3::hash(source.as_bytes()).to_hex()));
 let mut first=None;let mut last_hash=None;
 let mut observe=|input:&ddonirang_core::platform::InputSnapshot,world:&ddonirang_core::platform::NuriWorld|->Result<(),String>{
  let madi=input.tick_id;let i=usize::try_from(madi).map_err(|_|"E_REPLAY_TICK_RANGE")?;
  let state=legacy_numeric_state(world,true)?;let hash=*blake3::hash(&state).as_bytes();
  if madi<=at && hash!=base[i].expected_hash{return Err(format!("E_REPLAY_BRANCH_MISMATCH madi={} expected=blake3:{} actual=blake3:{}",madi,hex::encode(base[i].expected_hash),hex::encode(hash)));}
  if madi>at && i<base.len() && first.is_none() && hash!=base[i].expected_hash{first=Some(madi);}
  let snapshot=crate::geoul_snapshot::encode_input_snapshot(&snapshots[i]);
  let mut patch=Vec::new();let mut alrim=Vec::new();
  if matches!(tier,TraceTier::Patch|TraceTier::Alrim|TraceTier::Full){patch.extend_from_slice(&hash);if matches!(tier,TraceTier::Alrim|TraceTier::Full){alrim.extend_from_slice(blake3::hash(&snapshot).as_bytes());alrim.extend_from_slice(&hash);}}
  writer.record_frame(madi,&snapshot,&state,GeoulFramePayload{patch:(!patch.is_empty()).then_some(patch.as_slice()),alrim:(!alrim.is_empty()).then_some(alrim.as_slice()),full:if tier==TraceTier::Full{Some(state.as_slice())}else{None}}).map_err(|e|format!("E_GEOUL_RECORD {} {}",out.display(),e))?;
  last_hash=Some(format!("blake3:{}",hex::encode(hash)));Ok(())
 };
 crate::runtime_surface::run_observed_replay_input(&source,&entry.to_string_lossy(),&inputs,&controls,&mut observe)?;
 let summary=writer.finish().map_err(|e|format!("E_GEOUL_FINISH {} {}",out.display(),e))?;
 crate::replay_admission::seal_written_branch(out,&lineage)?;
 println!("verify_base_ok=true");println!("first_diverge_madi={}",first.map_or("null".into(),|m|m.to_string()));
 println!("branch_last_state_hash={}",last_hash.unwrap_or("null".into()));println!("branch_audit_hash={}",summary.audit_hash);Ok(())
}

fn preflight_branch_output(
    parent: &Path,
    entry: &Path,
    tape: &Path,
    output: &Path,
    sealed_files: &[std::path::PathBuf],
    snapshots: &[crate::geoul_snapshot::InputSnapshotV1],
) -> Result<(), String> {
    let parent_key = resolved_artifact_target_key(parent)?;
    if parent_key == resolved_artifact_target_key(output)? {
        return Err(format!("E_GEOUL_OUTPUT_ALIAS {}", output.display()));
    }

    let identities: HashSet<_> = sealed_files.iter().map(std::path::PathBuf::as_path)
        .chain([entry, tape])
        .filter_map(existing_file_identity)
        .collect();
    let checkpoints = output.join("checkpoints");
    validate_output_directory(output)?;
    validate_output_directory(&checkpoints)?;
    let outputs = [
        ("audit.ddni", "E_GEOUL_INIT"),
        ("entry.ddn", "E_GEOUL_ENTRY_WRITE"),
        ("audit.idx", "E_GEOUL_FINISH"),
        ("manifest.detjson", "E_GEOUL_FINISH"),
    ]
    .into_iter()
    .map(|(name, error_code)| (output.join(name), error_code))
    .chain(
        snapshots
            .iter()
            .filter(|snapshot| snapshot.madi % DEFAULT_CHECKPOINT_STRIDE == 0)
            .map(|snapshot| (checkpoint_path(&checkpoints, snapshot.madi), "E_GEOUL_RECORD")),
    );
    for (target, error_code) in outputs {
        if existing_file_identity(&target).is_some_and(|identity| identities.contains(&identity)) {
            return Err(format!("E_GEOUL_OUTPUT_ALIAS {}", target.display()));
        }
        validate_output_file(&target, error_code).map_err(|message| {
            if error_code == "E_GEOUL_RECORD" {
                crate::runtime_surface::replay_observation_error(message, &entry.to_string_lossy())
                    .to_json_value()
                    .to_string()
            } else {
                message
            }
        })?;
    }
    Ok(())
}

fn validate_output_directory(path: &Path) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(format!("E_GEOUL_INIT {} 출력 폴더가 아닙니다", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("E_GEOUL_INIT {} {error}", path.display())),
    }
}

fn validate_output_file(path: &Path, error_code: &str) -> Result<(), String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => fs::OpenOptions::new()
            .write(true)
            .open(path)
            .map(drop)
            .map_err(|error| format!("{error_code} {} {error}", path.display())),
        Ok(_) => Err(format!("{error_code} {} 출력 파일이 아닙니다", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{error_code} {} {error}", path.display())),
    }
}
