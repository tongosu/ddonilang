use super::*;
use std::sync::Arc;
use crate::authored_project::PublicCallableAuthoredContext;
fn restored() -> (Arc<PublicCallableAuthoredContext>,String,String,String) {
 let request:serde_json::Value=serde_json::from_str(include_str!("../../tests/source_analysis_owner244/v4-request.json")).unwrap();
 let saved=crate::unit_wire::project_runtime_attachment::source_only::PreparedSourceOnlyRevision::from_artifact(request["source_artifact_utf8"].as_str().unwrap()).unwrap();
 let owner=saved.owned().sources().public_callable_context().expect("existing general registered owner").clone();
 let path="시작.ddn".to_owned();let source=saved.owned().project().source_snapshot.files.iter().find(|f|f.path==path).unwrap().text.clone();let profile=saved.owned().project().source_profile.clone();(owner,source,path,profile)
}
fn request(source:&str,path:&str,profile:&str)->SourceAnalysisRequest {SourceAnalysisRequest{source_text:source.into(),path:path.into(),source_profile_identity:profile.into(),analysis_generation:17}}
fn emit(name:&str,value:serde_json::Value) {if let Some(out)=std::env::var_os("DDN_PUBLIC_OWNER244_RESULTS") {std::fs::create_dir_all(&out).unwrap();std::fs::write(std::path::PathBuf::from(out).join(name),serde_json::to_vec_pretty(&value).unwrap()).unwrap();}}
#[test]
fn public_callable_owner244_actual_registered_source_uses_same_diagnostics() {
 let(owner,source,path,profile)=restored();let actual=analyze_source_with_public_callable_owner(request(&source,&path,&profile),owner.clone());
 let mut diagnostic=None;let program=DdnProgram::from_public_callable_authored_source_diagnostic(&source,&path,owner,Some(&mut diagnostic));
 let direct=match diagnostic {Some(error)=>finish_source_analysis_diagnostic(request(&source,&path,&profile),source_revision_identity(&source),error),None=>finish_source_analysis(request(&source,&path,&profile),source_revision_identity(&source),program)};
 let plain=analyze_source(request(&source,&path,&profile));emit("NORMAL_AND_MISSING_CONTEXT.json",serde_json::json!({"registered":actual,"direct_same_owner":direct,"without_context":plain}));
 assert_eq!(serde_json::to_value(&actual).unwrap(),serde_json::to_value(&direct).unwrap());assert_eq!(actual.outcome,"ACCEPTED");assert_ne!(plain.outcome,"ACCEPTED");
}
#[test]
fn public_callable_owner244_stale_path_profile_and_mixed_edits_stay_rejected() {
 let(owner,source,path,profile)=restored();let changed=format!("{source}\n");let mixed=format!("{source}\n#!日本語\n");
 let wrong_profile=if profile=="v1-core-v25" {"v1-core-v25-ja-base-r1"}else{"v1-core-v25"};
 let variants=[("edited",request(&changed,&path,&profile)),("wrong_path",request(&source,"別.ddn",&profile)),("wrong_profile",request(&source,&path,wrong_profile)),("mixed_edit",request(&mixed,&path,&profile))];let mut results=vec![];
 for(name,request) in variants {let snapshot=analyze_source_with_public_callable_owner(request,owner.clone());results.push(serde_json::json!({"case":name,"snapshot":snapshot}));assert_eq!(snapshot.outcome,"REJECTED");assert_eq!(snapshot.diagnostics[0].code,"E_DDL_CONSUMER_STALE");}
 emit("STALE_AND_MIXED_EDIT.json",serde_json::json!(results));
}
