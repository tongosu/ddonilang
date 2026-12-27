//! Volatile cold parent custody, obtained only from protected Native restore.
//! No first-commit witness, new Run permit, or durable branch is fabricated.
use super::*;

pub(crate) trait NativeBranchSession {
    fn open_readonly_branch(&mut self,authored:&str,madi:u64,parent:&str,state:&str)->Result<JsonValue,String>;
    fn step_readonly_branch(&mut self,authored:&str,run:&str,generation:u64,input:&InputSnapshot)->Result<JsonValue,String>;
    fn advance_readonly_branch(&mut self,authored:&str,run:&str,generation:u64,input:Option<(u64,String,i32,i32)>)->Result<JsonValue,String>;
    fn close_readonly_branch(&mut self,authored:&str,run:&str,generation:u64)->Result<(),String>;
}
impl NativeBranchSession for NativeFirstSourceWorldRetained {
    fn open_readonly_branch(&mut self,a:&str,m:u64,p:&str,s:&str)->Result<JsonValue,String>{Self::open_readonly_branch(self,a,m,p,s)}
    fn step_readonly_branch(&mut self,a:&str,r:&str,g:u64,i:&InputSnapshot)->Result<JsonValue,String>{Self::step_readonly_branch(self,a,r,g,i)}
    fn advance_readonly_branch(&mut self,a:&str,r:&str,g:u64,i:Option<(u64,String,i32,i32)>)->Result<JsonValue,String>{Self::advance_readonly_branch(self,a,r,g,i)}
    fn close_readonly_branch(&mut self,a:&str,r:&str,g:u64)->Result<(),String>{Self::close_readonly_branch(self,a,r,g)}
}
pub(crate) struct NativeColdBranchParent {
    run:VerifiedGeneralNativeRun,
    summary:crate::unit_wire::SnapshotJsonOwner,
    child:Option<super::super::execution_branch_owner::OwnedExecutionBranch>,
    generation:u64,
}
pub(crate) fn resume_cold_branch_parent_native(artifact:&str,parent:&[u8],revision:&[u8],root:&std::path::Path,locator:&str,ticks:u32)
    ->Result<(JsonValue,NativeColdBranchParent),String>{
    let mut adapter=crate::snapshot_v2_durable_transaction::native::SqliteAdapterV1::open_source_revision(root)
        .map_err(|cause|format!("E_SOURCE_WORLD_COLD_OPEN: {cause:?}"))?;
    let (summary,run)=resume_first_saved_source_world_with_retained_owner(artifact,parent,revision,&mut adapter,locator,ticks)?;
    let retained=NativeColdBranchParent{run,summary:crate::unit_wire::SnapshotJsonOwner::clone_from_value(&summary),child:None,generation:0};
    Ok((summary,retained))
}
impl NativeColdBranchParent {
    fn source(&self,authored:&str)->Result<(),String>{
        if self.run.owned.project().save()?!=authored {return Err("E_EXECUTION_BRANCH_SOURCE: 실제 cold 실행 원문과 선택 원문이 다릅니다".into());}
        Ok(())
    }
    fn selected(&mut self,authored:&str,run:&str,generation:u64)->Result<&mut super::super::execution_branch_owner::OwnedExecutionBranch,String>{
        self.source(authored)?;
        let child=self.child.as_mut().ok_or("E_EXECUTION_BRANCH_CLOSED")?;
        if self.generation!=generation||child.run_id()!=run{return Err("E_EXECUTION_BRANCH_SELECTION: 현재 갈래 실행이 아닙니다".into());}
        Ok(child)
    }
}
impl NativeBranchSession for NativeColdBranchParent {
    fn open_readonly_branch(&mut self,authored:&str,madi:u64,parent:&str,state:&str)->Result<JsonValue,String>{
        self.source(authored)?;
        let child=super::super::execution_branch_owner::branch_from_native_cold(&self.run,&self.summary,madi)?;
        child.check_parent_selection(parent,state)?;
        let generation=super::super::execution_branch_owner::next_branch_generation()?;
        let mut observation=child.current_observation()?;observation["branch_session"]=json!(generation);
        self.child=Some(child);self.generation=generation;Ok(observation)
    }
    fn step_readonly_branch(&mut self,a:&str,r:&str,g:u64,i:&InputSnapshot)->Result<JsonValue,String>{self.selected(a,r,g)?.step(i)}
    fn advance_readonly_branch(&mut self,a:&str,r:&str,g:u64,i:Option<(u64,String,i32,i32)>)->Result<JsonValue,String>{self.selected(a,r,g)?.advance_person(i)}
    fn close_readonly_branch(&mut self,a:&str,r:&str,g:u64)->Result<(),String>{self.selected(a,r,g)?;self.child=None;Ok(())}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cold_parent_actual_reopened_prefix_branch_and_stale_epoch(){
        for raw in [
            "채비 { 값:바른수 := 1. }. 실행:움직씨 := { (매마디)마다 { 값 <- 값 + 1. }. }. (거리:값 * 1@m,시각:값 * 1@s) 내보임. 보기 := (가로=관찰.시각,세로=관찰.거리) 표준보기.좌표선.",
            "병사:임자 := { 이름:글. }. 채비 { 횟수:바른수 := 0. }. 실행:움직씨 := { (매마디)마다 { 횟수 <- 횟수 + 1. 표적 := (이름=\"철수\")인 병사. }. }.",
            "병사:임자 := { 이름:글. }. 채비 { 횟수:바른수 := 0. }. 실행:움직씨 := { (매마디)마다 { 횟수 <- 횟수 + 1. 표적 := (이름=\"철수\")인 병사. 횟수 보여주기. }. }."
        ] {
            let (root,authored,saved)=super::super::tests::fixture(raw);
            let locator=saved.grant_locator.as_deref().unwrap();
            let warm=begin_first_authored_source_native(&root,&saved.project_identity,locator,
                &saved.revision_identity,&saved.revision_integrity).unwrap().execute(4,0,None,None).unwrap()
                .prepare(&[2]).unwrap().write_prepared().unwrap().commit().unwrap();
            let artifact=warm.saved_runtime_artifact().unwrap().to_owned();drop(warm);
            let (summary,mut owner)=resume_cold_branch_parent_native(&artifact,&[1],&[2],&root,locator,2).unwrap();
            assert_eq!(summary["next_tick_id"],6);
            let parent=summary["public_observation_trace"]["run_id"].as_str().unwrap();
            let anchor=summary["public_observation_frames"][3]["state_hash"].as_str().unwrap();
            let opened=owner.open_readonly_branch(&authored,3,parent,anchor).unwrap();
            let run=opened["run_id"].as_str().unwrap();let generation=opened["branch_session"].as_u64().unwrap();
            let input=owner.run.rows[4].input.clone();
            let child=owner.step_readonly_branch(&authored,run,generation,&input).unwrap();
            if raw.contains("보여주기") {
                assert_eq!(child["display_outputs"][0]["text"],"5");
                println!("COLD_PARENT_TYPED_OUTPUT {}",child["display_outputs"]);
            }
            assert_eq!(child["state_hash"],summary["public_observation_frames"][4]["state_hash"]);
            assert!(owner.open_readonly_branch(&authored,3,"wrong-parent",anchor).is_err());
            assert!(owner.close_readonly_branch("wrong-source",run,generation).is_err());
            assert_eq!(owner.child.as_ref().unwrap().current_observation().unwrap()["state_hash"],child["state_hash"]);
            let durable=resume_first_saved_source_world_native(&artifact,&[1],&[2],&root,locator,0).unwrap();
            assert_eq!(durable["next_tick_id"],4,"private child never saves a world");
            assert!(resume_cold_branch_parent_native(&artifact,&[1],&[2],&root,"wrong-locator",2).is_err());
            let (_,mut replacement)=resume_cold_branch_parent_native(&artifact,&[1],&[2],&root,locator,2).unwrap();
            let next=replacement.open_readonly_branch(&authored,3,parent,anchor).unwrap();
            assert_eq!(next["run_id"],opened["run_id"]);
            assert!(next["branch_session"].as_u64().unwrap()>generation);
            assert!(replacement.close_readonly_branch(&authored,run,generation).unwrap_err().contains("E_EXECUTION_BRANCH_SELECTION"));
            println!("COLD_PARENT_BRANCH_RAW {}",child);
        }
    }
}
