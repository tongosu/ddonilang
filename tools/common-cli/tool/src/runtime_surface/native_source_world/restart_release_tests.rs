//! A new run that stops before its save begins gives the permit back. After a
//! save has begun, or when an owner simply disappears, the project stays shut.
use super::*;
use super::tests::fixture;

struct Work{root:std::path::PathBuf,project:Vec<u8>,locator:String,current:String}
impl Work{
    fn main(body:&str)->String{format!("{body}\n")}
    fn started(body:&str)->Self{
        let(root,current,saved)=fixture(&Self::main(body));let locator=saved.grant_locator.clone().unwrap();
        drop(begin_first_authored_source_native(&root,&saved.project_identity,&locator,&saved.revision_identity,&saved.revision_integrity).unwrap()
            .execute(1,0,None,None).unwrap().prepare(&[2]).unwrap().write_prepared().unwrap().commit().unwrap());
        Self{root,project:saved.project_identity,locator,current}
    }
    fn selection(&self)->Result<NativeAuthoringSelection,String>{native_authoring_selection(&self.root,&self.project,&self.locator,&self.current)}
    fn edit(&mut self,body:&str,revision:u8)->Result<(),String>{
        let selected=self.selection()?;
        let parsed:crate::authored_project::ProjectArtifact=serde_json::from_str(&self.current).unwrap();let mut snapshot=parsed.source_snapshot;
        snapshot.files.iter_mut().find(|f|f.path=="main.ddn").unwrap().text=Self::main(body);
        let edited=crate::authored_project::operate("update",&json!({"original_json":self.current,"source_snapshot":snapshot}).to_string()).unwrap();
        save_changed_authored_source_native(&edited,&self.current,&[revision],&self.root,&self.locator,&selected)?;
        self.current=edited;Ok(())
    }
    fn begin(&self,selected:&NativeAuthoringSelection)->Result<NativeRestartSourceWorldSession,String>{
        begin_new_authored_source_native(&self.root,&self.project,&self.locator,&self.current,selected)
    }
    /// New run to a committed world, then a cold restore one madi further.
    fn runs(&self,parent:u8,revision:u8)->(JsonValue,JsonValue){
        let run=self.begin(&self.selection().unwrap()).unwrap().execute(1,0,None,None).unwrap()
            .prepare(&[revision]).unwrap().write_prepared().unwrap().commit().unwrap();
        let summary=run.summary().unwrap()["output_display"]["texts"].clone();let world=run.saved_runtime_artifact().unwrap().to_owned();drop(run);
        let cold=resume_first_saved_source_world_native(&world,&[parent],&[revision],&self.root,&self.locator,1).unwrap();
        (summary,cold["output_display"]["texts"].clone())
    }
    fn payloads(&self)->Vec<(Vec<u8>,Vec<u8>)>{
        let db=rusqlite::Connection::open_with_flags(self.root.join("vc04_snapshot_v2.sqlite3"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut rows=db.prepare("SELECT new_history_revision_identity,canonical_snapshot_v2_bytes FROM vc04_prepared_payloads ORDER BY 1").unwrap();
        let out=rows.query_map([],|r|Ok((r.get(0)?,r.get::<_,Option<Vec<u8>>>(1)?.unwrap_or_default()))).unwrap().map(Result::unwrap).collect();out
    }
}
const TEXT:&str="채비 { 말:글 := \"가\". }. 실행:움직씨 := { (매마디)마다 { 말 보여주기. }. }.";
const BROKEN:&str="채비 { 말:글 := \"가\". }. 실행:움직씨 := { (매마디)마다 { ㄴ := 0. (1 / ㄴ) 보여주기. }. }.";
const FIXED:&str="채비 { 말:글 := \"나\". }. 실행:움직씨 := { (매마디)마다 { 말 보여주기. }. }.";

#[test]
fn restart_release_source_error_keeps_the_project_editable(){
    let mut work=Work::started(TEXT);work.edit(BROKEN,3).unwrap();
    let ready=work.selection().unwrap();let before=work.payloads();
    for _ in 0..2 {
        let cause=work.begin(&ready).unwrap().execute(1,0,None,None).err().unwrap();
        assert!(cause.contains("0으로 나눌 수 없습니다"),"the run's own error is reported: {cause}");
        assert_eq!(work.selection().unwrap(),ready,"same source, same head");
        assert_eq!(work.payloads(),before,"a stopped run writes no world");
    }
    work.edit(FIXED,4).unwrap();
    assert_eq!(work.runs(4,5),(json!(["나"]),json!(["나","나"])));
    // The next edit after that world is an ordinary cycle again.
    work.edit(TEXT,6).unwrap();
    assert_eq!(work.runs(6,7),(json!(["가"]),json!(["가","가"])));
}

#[test]
fn restart_release_prepare_error_returns_the_permit(){
    let mut work=Work::started(TEXT);work.edit(FIXED,3).unwrap();
    let ready=work.selection().unwrap();let before=work.payloads();
    // A save without a revision identity is refused while it is prepared.
    let cause=work.begin(&ready).unwrap().execute(1,0,None,None).unwrap().prepare(&[]).err().unwrap();
    assert!(cause.contains("E_PROJECT_RUNTIME_IDENTITY_LIMIT"),"{cause}");
    assert_eq!(work.selection().unwrap(),ready);assert_eq!(work.payloads(),before);
    assert_eq!(work.runs(3,4),(json!(["나"]),json!(["나","나"])));
}

#[test]
fn restart_release_only_the_failed_owner_reopens_a_shared_project(){
    let mut work=Work::started(TEXT);work.edit(BROKEN,3).unwrap();let ready=work.selection().unwrap();
    let first=work.begin(&ready).unwrap();
    assert!(work.begin(&ready).is_err(),"a second window is refused while the first runs");
    assert!(work.selection().is_err(),"its refusal does not give the first permit back");
    assert!(first.execute(1,0,None,None).is_err());
    let second=work.begin(&ready).expect("the first owner ended without a save");
    assert!(work.begin(&ready).is_err());
    assert!(second.execute(1,0,None,None).is_err());
    assert_eq!(work.selection().unwrap(),ready);
}

#[test]
fn restart_release_never_follows_a_begun_save_or_a_vanished_owner(){
    for stage in ["owner vanished","executed","prepared","cache","pending"]{
        let mut work=Work::started(TEXT);work.edit(FIXED,3).unwrap();let ready=work.selection().unwrap();
        let session=work.begin(&ready).unwrap();
        match stage{
            "owner vanished"=>drop(session),
            "executed"=>drop(session.execute(1,0,None,None).unwrap()),
            "prepared"=>drop(session.execute(1,0,None,None).unwrap().prepare(&[4]).unwrap()),
            "cache"=>{let prepared=session.execute(1,0,None,None).unwrap().prepare(&[4]).unwrap();
                assert!(prepared.stage_restore_cache(|_,_|Err("disk".into())).is_err());drop(prepared);},
            _=>drop(session.execute(1,0,None,None).unwrap().prepare(&[4]).unwrap().write_prepared().unwrap()),
        }
        assert!(work.selection().is_err(),"{stage}");assert!(work.begin(&ready).is_err(),"{stage}");
    }
}

#[test]
fn restart_new_run_binds_every_value_kind_held_by_the_world(){
    for (kind,cells,shown) in [
        ("바른수","ㄱ:바른수 := 7.","7"),("음수","ㄱ:바른수 := -3.","-3"),("바른수 차림","ㄱ:(바른수)차림 := 차림[1, 2].","차림[1, 2]"),
        ("나눔수","ㄱ:나눔수 := 1/2.","1/2"),("셈수","ㄱ:셈수 := (0.5 셈수로).","0.5"),("글","ㄱ:글 := \"가\".","가"),("참거짓","ㄱ:참거짓 := 참.","참"),
        ("글 차림","ㄱ:(글)차림 := 차림[\"가\", \"나\"].",""),("묶음","ㄱ := (수:3, 말:\"가\").",""),("단위","ㄱ:나눔수@m := 3@m.",""),
        ("단위 바른수","ㄱ:바른수@m := 3@m.",""),("큰 바른수","ㄱ:바른수 := 123456789012345678901234567890.","123456789012345678901234567890"),
        ("바른수와 글","ㄴ:글 := \"가\". ㄱ:바른수 := 7.","7"),
    ]{
        let body=|tail:&str|format!("채비 {{ {cells} }}. 실행:움직씨 := {{ (매마디)마다 {{ ㄱ 보여주기. {tail} }}. }}.");
        let mut work=Work::started(&body(""));work.edit(&body("2 보여주기."),3).unwrap();
        let(texts,cold)=work.runs(3,4);
        assert_eq!(texts.as_array().unwrap().len(),2,"{kind}: {texts}");assert_eq!(texts[1],json!("2"),"{kind}");
        if !shown.is_empty(){assert_eq!(texts[0],json!(shown),"{kind}");}
        assert_eq!(cold.as_array().unwrap()[..2],texts.as_array().unwrap()[..],"{kind}");assert_eq!(cold[2],texts[0],"{kind}");
    }
}
