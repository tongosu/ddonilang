//! Adopted v2 explicit user-callable dependency. Stored facts never activate DDL.
use super::{RecordedRegistrationBlob,RegistrationDraft};
use crate::authored_project::{ProjectArtifact,PublicCallableOriginalRecordV4,PublicCallableAuthoredContext};
use sha2::{Digest,Sha256};
use std::sync::Arc;
pub(crate) const ROLE:&str="public-callable-dependency-r1";
pub(crate) const PATH:&str=".ddn/registration/public-callable-dependency.r1.json";
#[derive(Clone,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JointRegistration {
    pub(crate) original_record_json_utf8:String,
    pub(crate) consumer_source_path:String,
    pub(crate) logic_consumer_source_path:String,
}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {schema:String,original_record_json_utf8:String,consumer_project_id:String,consumer_module_id:String,consumer_source_path:String}
#[derive(Clone,Debug)]
pub(crate) struct CheckedPublicDependency {raw:String}
fn fail(s:&str)->String{format!("E_PUBLIC_CALLABLE_DEPENDENCY: {s}")}
impl CheckedPublicDependency {
    pub(crate) fn create(project:&ProjectArtifact,input:&JointRegistration)->Result<Self,String>{
        if input.consumer_source_path==input.logic_consumer_source_path{return Err(fail("두 소비 모듈을 구분하세요"));}
        let owners=project.authored_identity.modules.iter().filter(|m|m.sources.contains(&input.consumer_source_path)).collect::<Vec<_>>();
        if owners.len()!=1{return Err(fail("소비 모듈 소유가 다릅니다"));}
        let record=Record{schema:"ddn.public_callable_dependency.r1".into(),original_record_json_utf8:input.original_record_json_utf8.clone(),consumer_project_id:project.authored_identity.logical_dependency_id.as_str().into(),consumer_module_id:owners[0].id.as_str().into(),consumer_source_path:input.consumer_source_path.clone()};
        let raw=crate::authored_project::public_json(&record)?;let checked=Self::read(&raw)?;checked.context(project)?;Ok(checked)
    }
    pub(crate) fn read(raw:&str)->Result<Self,String>{
        if raw.is_empty()||raw.len()>1_000_000{return Err(fail("기록 한도"));}
        let record:Record=crate::authored_project::public_read(raw)?;
        if record.schema!="ddn.public_callable_dependency.r1"||crate::authored_project::public_json(&record)?!=raw{return Err(fail("기록 판본·정본 바이트"));}
        Ok(Self{raw:raw.into()})
    }
    fn record(&self)->Result<Record,String>{crate::authored_project::public_read(&self.raw)}
    pub(crate) fn path(&self)->Result<String,String>{Ok(self.record()?.consumer_source_path)}
    pub(crate) fn material(&self)->Result<serde_json::Value,String>{serde_json::from_str(&self.raw).map_err(|_|fail("기록 JSON"))}
    pub(crate) fn context(&self,project:&ProjectArtifact)->Result<Arc<PublicCallableAuthoredContext>,String>{
        let r=self.record()?;
        if r.consumer_project_id!=project.authored_identity.logical_dependency_id.as_str(){return Err(fail("작품 소유"));}
        let owners=project.authored_identity.modules.iter().filter(|m|m.sources.contains(&r.consumer_source_path)).collect::<Vec<_>>();
        if owners.len()!=1||owners[0].id.as_str()!=r.consumer_module_id{return Err(fail("소비 모듈 소유"));}
        let original=PublicCallableOriginalRecordV4::open(&r.original_record_json_utf8)?.restore()?;
        original.activate_for_consumer_selected(project,&r.consumer_module_id,&r.consumer_source_path,true,None).map(|(context,_)|Arc::new(context))
    }
    pub(crate) fn from_blob(row:&RecordedRegistrationBlob)->Result<Self,String>{
        if row.role.as_deref()!=Some(ROLE)||row.logical_path!=PATH||row.byte_length==0||row.byte_length>1_000_000||row.raw_hex.len()!=row.byte_length as usize*2||!row.raw_hex.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(fail("의존 역할·길이·경로"));}
        let raw=hex::decode(&row.raw_hex).map_err(|_|fail("기록 바이트"))?;
        if hex::encode(Sha256::digest(&raw))!=row.sha256{return Err(fail("기록 무결성"));}
        Self::read(std::str::from_utf8(&raw).map_err(|_|fail("기록 UTF8"))?)
    }
    pub(crate) fn reserved(&self,project:&ProjectArtifact)->Result<Vec<[u8;32]>,String>{
        let c=self.context(project)?;let mut ids=Vec::new();
        let r=self.record()?;
        let original=crate::authored_project::open(PublicCallableOriginalRecordV4::open(&r.original_record_json_utf8)?.original_project_json_utf8.as_bytes())?;
        for raw in std::iter::once(original.authored_identity.logical_dependency_id.as_str()).chain(original.authored_identity.modules.iter().map(|m|m.id.as_str())){
            ids.push(hex::decode(raw).map_err(|_|fail("원본 소유 정체"))?.try_into().map_err(|_|fail("원본 소유 정체 크기"))?);
        }
        for b in c.compiler_context().bindings(){
            for raw in std::iter::once(&b.definition).chain(b.pin_identities.iter()){
                let value=raw.rsplit(':').next().unwrap_or(raw);
                let id:[u8;32]=hex::decode(value).map_err(|_|fail("정의/핀 정체"))?.try_into().map_err(|_|fail("정체 크기"))?;ids.push(id);
            }
        }Ok(ids)
    }
}
impl RegistrationDraft {
    pub(crate) fn attach_public_dependency(&mut self,source:&crate::project_revision_envelope_supply::PreCanonAuthoredSourceV1)->Result<(),String>{
        self.verify_precanon_binding(source)?;
        let record=source.sources().joint_public_dependency().ok_or("E_MULTILANG_JOINT_STORAGE_FORMAT_REQUIRED")?;
        if self.artifacts.iter().any(|b|b.role==Some(ROLE)||b.path.eq_ignore_ascii_case(PATH))||source.project().source_snapshot.files.iter().any(|f|f.path.eq_ignore_ascii_case(PATH)){return Err(fail("역할·경로 중복"));}
        let bytes=record.raw.as_bytes().to_vec();
        if self.artifacts.len()>=257||self.artifacts.iter().map(|b|b.bytes.len()).sum::<usize>()+bytes.len()>2_000_000{return Err(fail("등록 자료 합계 한도"));}
        self.artifacts.push(super::RegistrationBlob{path:PATH.into(),role:Some(ROLE),sha:Sha256::digest(&bytes).into(),bytes});self.artifacts.sort_by(|a,b|a.path.cmp(&b.path));self.verify_public_dependency(source)
    }
    pub(crate) fn verify_public_dependency(&self,source:&crate::project_revision_envelope_supply::PreCanonAuthoredSourceV1)->Result<(),String>{
        let expected=source.sources().joint_public_dependency().ok_or("E_MULTILANG_JOINT_STORAGE_FORMAT_REQUIRED")?;
        self.verify_precanon_binding(source)?;
        let rows=self.artifacts.iter().filter(|b|b.role==Some(ROLE)).collect::<Vec<_>>();
        if rows.len()!=1||rows[0].path!=PATH||rows[0].bytes!=expected.raw.as_bytes(){return Err(fail("사용자 원본 기록 불일치"));}
        let public=expected.context(source.project())?;
        let expected_nodes=public.compiler_context().bindings().iter().map(|b|b.original.id).collect::<std::collections::BTreeSet<_>>();
        if expected_nodes.is_empty()||expected_nodes.iter().any(|id|!source.sources().linked_public_seed(*id)){return Err(fail("연결 원본 노드 불일치"));}
        let logic=self.artifacts.iter().filter(|b|b.role==Some(super::logic_dependency::ROLE)).collect::<Vec<_>>();
        if logic.len()!=1{return Err(fail("B1 기록 누락·중복"));}
        let logic=super::logic_dependency::CheckedLogicDependency::read(&logic[0].bytes)?;
        logic.verify_production_profile()?;
        let actual=logic.restore_context(source.project(),&expected.reserved(source.project())?)?;
        if source.sources().linked_logic_path()!=Some(logic.consumer_source_path())||expected.path()?==logic.consumer_source_path(){return Err(fail("두 소비 모듈 연결"));}
        let held=source.sources().logic_callable_context().ok_or_else(||fail("B1 공급 누락"))?;
        if actual.profile().content()!=held.profile().content()||actual.builtin_owner()!=held.builtin_owner(){return Err(fail("B1 공급 불일치"));}Ok(())
    }
}

pub(crate) fn optional_joint<'de,D:serde::Deserializer<'de>>(d:D)->Result<Option<JointRegistration>,D::Error>{<JointRegistration as serde::Deserialize>::deserialize(d).map(Some)}
