//! Approved A: same v2 payload, explicit original and two consumer modules.
use super::{Source,Prepare,Probe,bytes};
use crate::authored_project::{self as authored,registration::{public_dependency::CheckedPublicDependency,logic_dependency::CheckedLogicDependency}};
fn request<T:serde::de::DeserializeOwned>(raw:&str)->Result<T,String>{
    if raw.len()>16_000_000{return Err("E_SOURCE_SAVE_REQUEST_LIMIT".into());}
    let v:authored::StrictValue=serde_json::from_str(raw).map_err(|_|"E_SOURCE_SAVE_REQUEST_FIELDS")?;
    serde_json::from_value(v.0).map_err(|_|"E_SOURCE_SAVE_REQUEST_FIELDS".into())
}
pub(super) fn selected(raw:&str)->Result<bool,String>{
    if raw.len()>16_000_000{return Err("E_SOURCE_SAVE_REQUEST_LIMIT".into());}
    let value:authored::StrictValue=serde_json::from_str(raw).map_err(|_|"E_SOURCE_SAVE_REQUEST_FIELDS")?;
    Ok(value.0.get("joint_registration").is_some())
}
fn source(project:&str,input:&authored::registration::public_dependency::JointRegistration)->Result<crate::project_revision_envelope_supply::PreCanonAuthoredSourceV1,String>{
    let p=authored::open(project.as_bytes())?;
    let public=CheckedPublicDependency::create(&p,input)?;
    let logic=CheckedLogicDependency::for_project(&p,&input.logic_consumer_source_path,super::logic_consumer::DDL,super::logic_consumer::DDL_PATH)?;
    crate::project_revision_envelope_supply::admit_recorded_multilang_project(project.as_bytes(),std::sync::Arc::new(public),&logic,None)
}
pub(super) fn probe(raw:&str)->Result<String,String>{
    let req:Probe=request(raw)?;let input=req.joint_registration.ok_or("E_PUBLIC_CALLABLE_DEPENDENCY: 공동 등록 문맥 누락")?;
    source(&req.artifact_json_utf8,&input)?;Ok("true".into())
}
pub(crate) fn prepare(raw:&str)->Result<String,String>{
    let req:Prepare=request(raw)?;let input=req.joint_registration.ok_or("E_PUBLIC_CALLABLE_DEPENDENCY: 공동 등록 문맥 누락")?;
    let parent=bytes(&req.expected_parent_hex,true)?;let revision=bytes(&req.revision_hex,false)?;
    let source=source(&req.artifact_json_utf8,&input)?;
    if let Some(raw)=req.previous_source_artifact_utf8{
        let old=Source::from_artifact_logic_private(&raw)?;
        if old.project()!=hex::decode(source.project().authored_identity.logical_dependency_id.as_str()).map_err(|_|"E_SOURCE_SAVE_PROJECT_IDENTITY")?||old.revision()!=parent{return Err("E_SOURCE_SAVE_PARENT".into());}
        let expected=source.sources().joint_public_dependency().ok_or("E_MULTILANG_JOINT_STORAGE_FORMAT_REQUIRED")?.material()?;
        let actual=old.owned().sources().joint_public_dependency().ok_or("E_PUBLIC_CALLABLE_DEPENDENCY: 이전 공동 등록 누락")?.material()?;
        if old.owned().project().save()?==req.artifact_json_utf8&&actual==expected{return old.artifact();}
        return Err("E_SOURCE_SAVE_PARENT: 공동 등록의 변경 저장은 기존 부모 계약을 만족해야 합니다".into());
    }
    if !parent.is_empty(){return Err("E_SOURCE_SAVE_PARENT_REQUIRED".into());}
    let mut calls=0;
    let mut draft=authored::registration::prepare_precanon_under_candidate_owner(&source,None,&mut |_|{calls+=1;Err("E_MULTILANG_JOINT_IDENTITY_ISSUE_FORBIDDEN".into())})?;
    draft.attach_logic_dependency(&source,&input.logic_consumer_source_path)?;
    draft.attach_public_dependency(&source)?;
    let owned=crate::project_revision_envelope_supply::finalize_registered_authored_source(source,draft)?;
    Source::prepare_logic_private(&owned,&parent,&revision)?.artifact()
}
