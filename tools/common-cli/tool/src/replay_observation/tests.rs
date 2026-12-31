use super::*;
use ddonirang_core::{Nuri,Fixed64,InputSource};
use ddonirang_core::platform::{DetNuri,Patch,PatchOp};
fn fixture()->std::path::PathBuf{std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/replay_admission238/fixtures/w35")}
fn integer_world(a:i64,b:i64)->DetNuri{let mut world=DetNuri::new();let mut sink=ddonirang_core::signals::VecSignalSink::default();world.apply_patch(&Patch{ops:vec![PatchOp::SetResourceFixed64{tag:"카운트".into(),value:Fixed64::from_i64(a)},PatchOp::SetResourceFixed64{tag:"입력_합계".into(),value:Fixed64::from_i64(b)}],..Patch::default()},0,&mut sink);world}
#[test]fn original_w35_runs_one_common_owner_and_records_actual_hash_comparisons(){
 let p=fixture();let source=std::fs::read_to_string(p.join("entry.ddn")).unwrap();let path=p.join("entry.ddn");let observed=observe_recorded_replay(&p,&source,&path.to_string_lossy()).unwrap();let frames=observed["frames"].as_array().unwrap();assert_eq!(frames.len(),10);for(i,row)in frames.iter().enumerate(){assert_eq!(row["madi"],i as u64);assert!(row["stored_expected_hash"].as_str().unwrap().starts_with("blake3:"));assert!(row["common_world_state_hash"].as_str().unwrap().starts_with("blake3:"));}
 assert_eq!(observed["full_legacy_verify_completed"],false);
 let normal=crate::runtime_surface::run_summary_from_source_with_seed(&source,&path.to_string_lossy(),Some(10),0).unwrap();assert_eq!(frames.last().unwrap()["common_world_state_hash"],normal["state_hash"]);
 if let Some(path)=std::env::var_os("DDN_REPLAY_OBSERVATION_RESULT"){std::fs::write(path,serde_json::to_vec_pretty(&observed).unwrap()).unwrap();}
 println!("qualified_complete={} qualified_all_equal={} first_diverge={}",observed["qualified_comparison_complete"],observed["qualified_all_hashes_equal"],observed["first_qualified_diverge_madi"]);
}
#[test]fn integer_state_projection_matches_the_original_checkpoint_bytes(){
 let p=fixture();let world=integer_world(1,0);let bytes=legacy_integer_state(world.world()).unwrap();assert_eq!(bytes,std::fs::read(p.join("checkpoints/cp_000000.detbin")).unwrap());let source=std::fs::read(p.join("entry.ddn")).unwrap();let mut admitted=AdmittedReplayInput::open(&p,&source).unwrap();assert_eq!(*blake3::hash(&bytes).as_bytes(),admitted.read_input_frame(0).unwrap().expected_hash);
 let changed=legacy_integer_state(integer_world(2,0).world()).unwrap();assert_ne!(blake3::hash(&changed),blake3::hash(&bytes));
}
#[test]fn unqualified_values_are_not_dropped_to_force_a_hash_match(){
 let mut world=integer_world(1,0);let mut sink=ddonirang_core::signals::VecSignalSink::default();world.apply_patch(&Patch{ops:vec![PatchOp::SetResourceFixed64{tag:"추가".into(),value:Fixed64::from_ratio(1,2)}],..Patch::default()},0,&mut sink);let e=legacy_integer_state(world.world()).unwrap_err();assert!(e.starts_with("E_REPLAY_HASH_SCALAR_DOMAIN"));assert!(e.contains("추가"));
}
#[test]fn stored_rng_network_sources_and_explicit_edges_are_carried_without_reissuing(){
 let snapshot=InputSnapshotV1{madi:7,held_mask:2,pressed_mask:1,released_mask:16,rng_seed:0x1234,frame_source:InputSource::Relay,net_events:vec![crate::geoul_snapshot::NetEventV1{sender:"가".into(),seq:u64::MAX,order_key:"원순서".into(),payload:"{\"x\":1}".into(),source:InputSource::Person}]};let(input,edges)=recorded_input(&snapshot);assert_eq!(input.tick_id,7);assert_eq!(input.rng_seed,0x1234);assert_eq!(input.frame_source,snapshot.frame_source);assert_eq!(input.dt,crate::input_receipt::alpha_host_dt());assert_eq!(crate::input_tape::runtime_keys_to_tape_mask(input.keys_pressed),snapshot.held_mask);assert_eq!(crate::input_tape::runtime_keys_to_tape_mask(edges.0),snapshot.pressed_mask);assert_eq!(crate::input_tape::runtime_keys_to_tape_mask(edges.1),snapshot.released_mask);assert_eq!(input.net_events[0].seq,u64::MAX);assert_eq!(input.net_events[0].payload_detjson,snapshot.net_events[0].payload);assert_eq!(input.net_events[0].sender,"가");
}

#[test]
fn replay_root_boundary243_original_w35_matches_all_ten_unmodified_hashes() {
 let p=fixture();let source=std::fs::read_to_string(p.join("entry.ddn")).unwrap();
 let observed=observe_recorded_replay(&p,&source,&p.join("entry.ddn").to_string_lossy()).unwrap();
 if let Some(path)=std::env::var_os("DDN_REPLAY_ROOT243_RESULT") {std::fs::write(path,serde_json::to_vec_pretty(&observed).unwrap()).unwrap();}
 assert_eq!(observed["frames"].as_array().unwrap().len(),10);
 assert_eq!(observed["qualified_comparison_complete"],true);
 assert_eq!(observed["qualified_all_hashes_equal"],true,"{observed}");
 assert!(observed["first_qualified_diverge_madi"].is_null());
 assert_eq!(observed["full_legacy_verify_completed"],false);
 println!("W35_ROOT243 frozen10/10 integer-state hashes equal; full replay verify still not claimed");
}
#[test]
fn replay_root_boundary243_periodic_interval_keeps_initialization_outside_hook() {
 let source="값 <- 0. 입력_합계 <- 0. (3마디)마다 { 값 <- 값 + 1. 입력_합계 <- 샘.키보드.누르고있음.오른쪽화살표. }";
 let inputs=(0..5).map(|tick|ddonirang_core::platform::InputSnapshot{tick_id:tick,dt:crate::input_receipt::alpha_host_dt(),keys_pressed:0,last_key_name:String::new(),pointer_x_i32:0,pointer_y_i32:0,ai_injections:vec![],net_events:vec![],frame_source:InputSource::Person,rng_seed:0}).collect::<Vec<_>>();
 let controls=vec![(0,0);5];let mut values=vec![];
 let mut callback=|_:&ddonirang_core::platform::InputSnapshot,world:&ddonirang_core::platform::NuriWorld|->Result<(),String>{values.push(world.get_resource_fixed64("값").unwrap().raw_i64());Ok(())};
 crate::runtime_surface::run_observed_replay_input(source,"periodic-root243.ddn",&inputs,&controls,&mut callback).unwrap();
 assert_eq!(values,[1,1,1,2,2].map(|n|Fixed64::from_i64(n).raw_i64()));
}

#[test]fn replay_verify259_original_output_and_seek_until_use_actual_recorded_owner(){
 let p=fixture();let(output,error)=verify_recorded_replay(&p,None,Some(2),Some(1)).unwrap();
 assert_eq!(output,"verify_ok=true\nfirst_diverge_madi=null\n");assert!(error.is_none());
}
#[test]fn replay_verify259_rejects_original_range_and_missing_entry_without_success(){
 let p=fixture();assert!(verify_recorded_replay(&p,None,Some(10),None).unwrap_err().starts_with("E_REPLAY_UNTIL_RANGE until=10 max=9"));
 assert!(verify_recorded_replay(&p,None,Some(2),Some(3)).unwrap_err().starts_with("E_REPLAY_SEEK_RANGE seek=3 until=2"));
 assert!(verify_recorded_replay(&p,Some(&p.join("missing.ddn")),None,None).unwrap_err().starts_with("E_REPLAY_ENTRY_MISSING"));
}

#[test]fn replay_cause264_original_sealed_source_values_and_state_bytes_match(){
 let p=std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/replay_cause264/fixture260");
 let source=std::fs::read_to_string(p.join("entry.ddn")).unwrap();
 let prepared=crate::preprocess::preprocess_source_for_parse(&source).unwrap();assert!(prepared.contains("(매마디)마다"));assert!(!prepared.contains("매마디:움직씨"));
 let observed=observe_recorded_replay_range(&p,&source,&p.join("entry.ddn").to_string_lossy(),None,None,true).unwrap();
 let frames=observed["frames"].as_array().unwrap();assert_eq!(frames.len(),2);assert_eq!(frames[0]["actual_resources"]["fixed64"]["값"],"1");assert_eq!(frames[1]["actual_resources"]["fixed64"]["값"],"1.5");
 assert_eq!(observed["qualified_all_hashes_equal"],true,"{observed}");
 assert_eq!(verify_recorded_replay(&p,None,None,None).unwrap(),("verify_ok=true\nfirst_diverge_madi=null\n".into(),None));
 if let Some(path)=std::env::var_os("DDN_CAUSE264_RESULT"){std::fs::write(path,serde_json::to_vec_pretty(&observed).unwrap()).unwrap();}
}
#[test]fn replay_cause264_legacy_scalar_bytes_and_integer_guard_stay_distinct(){
 assert_eq!(crate::state_trace_wire::legacy_fixed64_state_text(3i64<<31),"1.5");
 assert_eq!(crate::state_trace_wire::legacy_fixed64_state_text(-1),"-0.0000000002");
 assert_eq!(crate::state_trace_wire::legacy_fixed64_state_text(i64::MAX),"2147483647.9999999997");
 assert_eq!(crate::state_trace_wire::legacy_fixed64_state_text(i64::MIN),"-2147483648");
 let mut world=integer_world(1,0);let mut sink=ddonirang_core::signals::VecSignalSink::default();world.apply_patch(&Patch{ops:vec![PatchOp::SetResourceFixed64{tag:"추가".into(),value:Fixed64::from_ratio(1,2)}],..Patch::default()},0,&mut sink);
 assert!(legacy_integer_state(world.world()).unwrap_err().starts_with("E_REPLAY_HASH_SCALAR_DOMAIN"));
 let bytes=legacy_numeric_state(world.world(),true).unwrap();assert!(String::from_utf8(bytes).unwrap().contains("추가\t0.5\n"));
}
