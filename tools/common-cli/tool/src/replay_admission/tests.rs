use super::*;
use std::sync::atomic::{AtomicU64,Ordering};
#[path="original_snapshot.rs"] mod original_snapshot;
static NEXT:AtomicU64=AtomicU64::new(1);
fn fixture()->PathBuf{PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/replay_admission238/fixtures/w35")}
fn copy_dir(a:&Path,b:&Path){fs::create_dir_all(b).unwrap();for entry in fs::read_dir(a).unwrap(){let entry=entry.unwrap();let q=b.join(entry.file_name());if entry.file_type().unwrap().is_dir(){copy_dir(&entry.path(),&q)}else{fs::copy(entry.path(),q).unwrap();}}}
fn scratch(label:&str)->PathBuf{let root=std::env::var_os("DDN_REPLAY_ADMISSION_TEST_OUTPUT").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);let tick=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();let p=root.join(format!("replay-admission-{}-{}-{}-{}",std::process::id(),tick,NEXT.fetch_add(1,Ordering::Relaxed),label));copy_dir(&fixture(),&p);p}
fn read_manifest(p:&Path)->GeoulBundleManifest{serde_json::from_slice(&fs::read(p.join("manifest.detjson")).unwrap()).unwrap()}
fn write_manifest(p:&Path,mut m:GeoulBundleManifest){m.bundle_sha256=geoul_manifest_sha256(&m).unwrap();fs::write(p.join("manifest.detjson"),serde_json::to_vec_pretty(&m).unwrap()).unwrap();}
fn error(p:&Path,source:&[u8])->String{match AdmittedReplayInput::open(p,source){Ok(_)=>panic!("unexpected admission"),Err(e)=>e}}
fn reseal_audit(p:&Path){let mut m=read_manifest(p);for row in &mut m.file_seals{if row.path==m.audit_file{*row=build_file_seal(p,&m.audit_file).unwrap();}}m.audit_size=fs::metadata(p.join(&m.audit_file)).unwrap().len();m.audit_hash=audit_hash(&p.join(&m.audit_file)).unwrap();write_manifest(p,m);}

#[test]fn original_sealed_w35_input_frames_are_read_only(){
 let p=fixture();let source=fs::read(p.join("entry.ddn")).unwrap();let original=fs::read(p.join("manifest.detjson")).unwrap();let mut input=AdmittedReplayInput::open(&p,&source).unwrap();assert_eq!(input.frame_count(),10);
 for madi in 0..10{let frame=input.read_input_frame(madi).unwrap();assert_eq!(frame.snapshot.madi,madi);let raw=input.reader.read_frame(madi).unwrap();assert_eq!(frame.expected_hash,raw.header.state_hash);assert_eq!(frame.patch_blob.is_some(),raw.header.patch_bytes>0);let oracle=original_snapshot::decode_input_snapshot(&raw.snapshot_detbin).unwrap();assert_eq!(format!("{:?}",frame.snapshot),format!("{:?}",oracle));}
 assert_eq!(fs::read(p.join("manifest.detjson")).unwrap(),original);
}
#[test]fn selected_source_bytes_are_bound_after_seal_admission(){
 let p=fixture();let mut source=fs::read(p.join("entry.ddn")).unwrap();source.extend_from_slice(b"\n");let e=error(&p,&source);assert!(e.starts_with("E_GEOUL_ENTRY_HASH_MISMATCH"),"{e}");
}
#[test]fn existing_seal_lineage_and_path_rejections_are_preserved(){
 let cases=["json","kind","version","seal","order","required","unsafe","audit","entry","index_count","header"];
 for case in cases{let p=scratch(case);let source=fs::read(p.join("entry.ddn")).unwrap();let mut m=read_manifest(&p);
  let expected=match case{
   "json"=>{fs::write(p.join("manifest.detjson"),b"{").unwrap();"E_GEOUL_MANIFEST_JSON"},
   "kind"=>{m.kind="other".into();write_manifest(&p,m);"E_GEOUL_MANIFEST_KIND"},
   "version"=>{m.lineage.ssot_version="20.6.6".into();write_manifest(&p,m);"E_ARTIFACT_SSOT_VERSION_MISMATCH"},
   "seal"=>{m.bundle_sha256="sha256:0".into();fs::write(p.join("manifest.detjson"),serde_json::to_vec(&m).unwrap()).unwrap();"E_GEOUL_BUNDLE_SEAL_MISMATCH"},
   "order"=>{m.file_seals.insert(1,m.file_seals[0].clone());write_manifest(&p,m);"E_GEOUL_FILE_SEAL_ORDER"},
   "required"=>{m.file_seals.retain(|s|s.path!=m.audit_file);write_manifest(&p,m);"E_GEOUL_FILE_SEAL_MISSING"},
   "unsafe"=>{m.file_seals[0].path="../outside".into();write_manifest(&p,m);"E_GEOUL_FILE_PATH_UNSAFE"},
   "audit"=>{let q=p.join(&m.audit_file);let mut b=fs::read(&q).unwrap();b.push(0);fs::write(q,b).unwrap();"E_GEOUL_FILE_SEAL_MISMATCH"},
   "entry"=>{m.entry_hash=Some("blake3:0".into());write_manifest(&p,m);"E_GEOUL_ENTRY_HASH_MISMATCH"},
   "index_count"=>{m.frame_count+=1;write_manifest(&p,m);"E_GEOUL_FRAME_COUNT_MISMATCH"},
   "header"=>{m.det_tier+=1;write_manifest(&p,m);"E_GEOUL_HEADER_MANIFEST_MISMATCH"},_=>unreachable!()};
  let e=error(&p,&source);assert!(e.starts_with(expected),"case={case}, expected={expected}, actual={e}");
 }
}
#[test]fn common_snapshot_decoder_matches_original_success_and_failure_bytes(){
 let p=fixture();let source=fs::read(p.join("entry.ddn")).unwrap();let mut input=AdmittedReplayInput::open(&p,&source).unwrap();let raw=input.reader.read_frame(0).unwrap().snapshot_detbin;
 let mut bad_magic=raw.clone();bad_magic[0]^=1;let mut extra=raw.clone();extra.push(0);let ext=raw.windows(4).position(|v|v==b"ISRC").unwrap();let mut bad_version=raw.clone();bad_version[ext+4]=2;let mut bad_source=raw.clone();bad_source[ext+5]=255;
 for bytes in [raw.clone(),raw[..ext].to_vec(),Vec::new(),raw[..3].to_vec(),bad_magic,extra,raw[..raw.len()-1].to_vec(),bad_version,bad_source]{let a=decode_input_snapshot(&bytes).map(|v|format!("{:?}",v));let b=original_snapshot::decode_input_snapshot(&bytes).map(|v|format!("{:?}",v));assert_eq!(a,b);}
}
#[test]fn frame_and_snapshot_madi_must_match_the_recorded_position(){
 for case in ["frame","snapshot"]{let p=scratch(case);let source=fs::read(p.join("entry.ddn")).unwrap();let mut bytes=fs::read(p.join("audit.ddni")).unwrap();
  let offset=if case=="frame"{let idx=fs::read(p.join("audit.idx")).unwrap();u64::from_le_bytes(idx[..8].try_into().unwrap())as usize}else{bytes.windows(11).position(|v|v==b"DDN_SAM_V1\n").unwrap()+11};
  bytes[offset..offset+8].copy_from_slice(&1u64.to_le_bytes());fs::write(p.join("audit.ddni"),bytes).unwrap();reseal_audit(&p);
  let mut input=AdmittedReplayInput::open(&p,&source).unwrap();let e=match input.read_input_frame(0){Ok(_)=>panic!("unexpected frame"),Err(e)=>e};let expected=if case=="frame"{"E_REPLAY_FRAME_MADI_MISMATCH"}else{"E_REPLAY_SNAPSHOT_MADI_MISMATCH"};assert!(e.starts_with(expected),"{e}");
 }
}
