//! A first run that stops before its save begins gives the permit back, as a
//! new run does. After a save has begun, or when an owner simply disappears,
//! the project stays shut.
use super::*;
use super::tests::fixture;

struct Work{root:std::path::PathBuf,project:Vec<u8>,locator:String,current:String,revision:Vec<u8>,integrity:[u8;32]}
impl Work{
    fn saved(body:&str)->Self{
        let(root,current,saved)=fixture(&format!("{body}\n"));
        Self{root,project:saved.project_identity,locator:saved.grant_locator.unwrap(),current,revision:saved.revision_identity,integrity:saved.revision_integrity}
    }
    fn begin(&self)->Result<NativeFirstSourceWorldSession,String>{
        begin_first_authored_source_native(&self.root,&self.project,&self.locator,&self.revision,&self.integrity)
    }
    /// The ordinary save of a corrected source that has never had a world.
    fn edit(&mut self,body:&str,revision:u8)->Result<(),String>{
        let parsed:crate::authored_project::ProjectArtifact=serde_json::from_str(&self.current).unwrap();let mut snapshot=parsed.source_snapshot;
        snapshot.files.iter_mut().find(|f|f.path=="main.ddn").unwrap().text=format!("{body}\n");
        let edited=crate::authored_project::operate("update",&json!({"original_json":self.current,"source_snapshot":snapshot}).to_string()).unwrap();
        let saved=update_authored_source_native(&edited,&[revision],&self.root,&self.project,&self.locator,&self.revision,&self.integrity)?;
        self.current=edited;self.revision=saved.revision_identity;self.integrity=saved.revision_integrity;Ok(())
    }
    fn failed(&self)->bool{read_failed_first_source_native(&self.root,&self.project,&self.locator).is_ok()}
    /// First run to a committed world, then a cold restore one madi further.
    fn runs(&self,revision:u8)->(JsonValue,JsonValue){
        let run=self.begin().unwrap().execute(1,0,None,None).unwrap().prepare(&[revision]).unwrap().write_prepared().unwrap().commit().unwrap();
        let summary=run.summary().unwrap()["output_display"]["texts"].clone();let world=run.saved_runtime_artifact().unwrap().to_owned();drop(run);
        let cold=resume_first_saved_source_world_native(&world,&self.revision,&[revision],&self.root,&self.locator,1).unwrap();
        (summary,cold["output_display"]["texts"].clone())
    }
    fn worlds(&self)->i64{
        let db=rusqlite::Connection::open_with_flags(self.root.join("vc04_snapshot_v2.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        db.query_row("SELECT COUNT(*) FROM vc04_prepared_payloads",[],|r|r.get(0)).unwrap()
    }
}
const DIVIDES:&str="채비 { 말:글 := \"가\". }. 실행:움직씨 := { (매마디)마다 { ㄴ := 0. (1 / ㄴ) 보여주기. }. }.";
const UNKNOWN:&str="채비 { 말:글 := \"가\". }. 실행:움직씨 := { (매마디)마다 { 없는것 보여주기. }. }.";
const ASKS_INPUT:&str="채비 { 말:글 := \"가\". }. 실행:움직씨 := { (매마디)마다 { 사건들 := () 입력사상.사건들. 말 보여주기. }. }.";
const FIXED:&str="채비 { 말:글 := \"나\". }. 실행:움직씨 := { (매마디)마다 { 말 보여주기. }. }.";

#[test]
fn first_release_source_error_keeps_the_project_editable(){
    for (body,told) in [(DIVIDES,"0으로 나눌 수 없습니다"),(UNKNOWN,"없는것"),(ASKS_INPUT,"E_LOGICAL_INPUT_PROFILE_REQUIRED")] {
        let mut work=Work::saved(body);let before=work.worlds();
        for _ in 0..2 {
            let cause=work.begin().expect("the permit is back").execute(1,0,None,None).err().unwrap();
            assert!(cause.contains(told),"the run's own error is reported: {cause}");
            assert!(!work.failed(),"nothing is left to recover");
            assert_eq!(work.worlds(),before,"a stopped run writes no world");
        }
        work.edit(FIXED,3).expect("the corrected source is saved");
        assert_eq!(work.runs(4),(json!(["나"]),json!(["나","나"])));
    }
}

#[test]
fn first_release_prepare_error_returns_the_permit(){
    let work=Work::saved(FIXED);let before=work.worlds();
    // A save without a revision identity is refused while it is prepared.
    let cause=work.begin().unwrap().execute(1,0,None,None).unwrap().prepare(&[]).err().unwrap();
    assert!(cause.contains("E_PROJECT_RUNTIME_IDENTITY_LIMIT"),"{cause}");
    assert!(!work.failed());assert_eq!(work.worlds(),before);
    assert_eq!(work.runs(2),(json!(["나"]),json!(["나","나"])));
}

#[test]
fn first_release_only_the_failed_owner_reopens_a_shared_project(){
    let work=Work::saved(DIVIDES);
    let first=work.begin().unwrap();
    assert!(work.begin().is_err(),"a second window is refused while the first runs");
    assert!(first.execute(1,0,None,None).is_err());
    let second=work.begin().expect("the first owner ended without a save");
    assert!(work.begin().is_err(),"and the permit is single again");
    assert!(second.execute(1,0,None,None).is_err());
    assert!(work.begin().is_ok());
}

#[test]
fn first_release_keeps_shut_what_a_run_did_not_end(){
    // An owner that disappears without an answer proves nothing.
    let mut gone=Work::saved(DIVIDES);
    drop(gone.begin().unwrap());
    assert!(gone.begin().is_err());assert!(gone.failed());
    assert!(gone.edit(FIXED,3).is_err(),"the source head is not reopened");
    // A retry of that closed attempt keeps its history, so it is not undone.
    let(_,selection,_)=read_failed_first_source_native(&gone.root,&gone.project,&gone.locator).unwrap();
    let retry=begin_retry_first_source_native(&gone.root,&gone.project,&gone.locator,&gone.current,&selection).unwrap();
    assert!(retry.execute(1,0,None,None).is_err());
    assert!(gone.begin().is_err());assert!(gone.failed());
    // A save that had begun stays under custody.
    let mut writing=Work::saved(FIXED);
    drop(writing.begin().unwrap().execute(1,0,None,None).unwrap().prepare(&[2]).unwrap().write_prepared().unwrap());
    assert!(writing.begin().is_err());assert!(!writing.failed());
    assert!(writing.edit(DIVIDES,3).is_err());
}
