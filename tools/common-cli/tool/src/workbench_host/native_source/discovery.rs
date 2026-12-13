//! Local discovery is a read, never a grant, migration or execution request.
use super::*;
use crate::snapshot_v2_durable_transaction::native::SqliteAdapterV1;

type Retained=BTreeMap<String,crate::runtime_surface::NativeFirstSourceWorldRetained>;

fn source_reply(path:&Path,id:&str,retained:&mut Retained)->Result<serde_json::Value,String>{
    let project:[u8;32]=identity(id)?.try_into().map_err(|_|"E_NATIVE_SOURCE_PROJECT_IDENTITY")?;
    // Do not repair/provision a half-created directory while browsing it.
    if !path.join("vc04_adapter.lock").is_file(){return Err("E_NATIVE_SOURCE_DISCOVERY_INCOMPLETE".into());}
    let public = path.join(PUBLIC_CALLABLE_LOCATOR).is_file();
    let ordinary = path.join("source.locator.json").is_file();
    if public {
        if ordinary {
            return Err("E_NATIVE_SOURCE_DISCOVERY_LOCATOR_KIND".into());
        }
        // The protected edition reader checks the schema, locator and history.
        let (_adapter, head, _) = selected_public_edition_at_path(path, id, EditionSelection::Current)?;
        let authored = head.owned().sources().public_callable_artifact()
            .ok_or("E_DDL_V4_RECORDED_CONTEXT_REQUIRED")?.save()?;
        return Ok(serde_json::json!({"kind":"native_source_current","source_kind":"REGISTERED_SOURCE_ONLY",
            "authored_project_json_utf8":authored,"requires_new_run":true}));
    }
    let version=SqliteAdapterV1::source_profile_hint(path).map_err(|e|format!("E_NATIVE_SOURCE_DISCOVERY_PROFILE: {e:?}"))?;
    match version {
        3=>{
            let mut adapter=SqliteAdapterV1::open_model_source(path).map_err(|e|format!("E_MODEL_SOURCE_STORAGE_VERSION_OR_ACCESS: {e:?}"))?;
            let source=adapter.read_model_source(&project)?;
            Ok(serde_json::json!({"kind":"native_source_current","source_kind":"MODEL_SOURCE_ONLY",
                "authored_project_json_utf8":source.authored_project_json_utf8,"model_source_selection":source.anchor()?,"requires_new_run":true}))
        },
        4=>{
            let mut adapter=SqliteAdapterV1::open_code_source(path).map_err(|e|format!("E_CODE_SOURCE_STORAGE_VERSION_OR_ACCESS: {e:?}"))?;
            let source=adapter.read_code_source(&project)?;
            Ok(serde_json::json!({"kind":"native_source_current","source_kind":"CODE_SOURCE_ONLY",
                "authored_project_json_utf8":source.authored_project_json_utf8,"code_source_selection":source.anchor()?,"requires_new_run":true}))
        },
        5=>{
            let mut adapter=SqliteAdapterV1::open_nominal_source(path).map_err(|e|format!("E_NOMINAL_SOURCE_STORAGE_VERSION_OR_ACCESS: {e:?}"))?;
            let source=adapter.read_nominal_source(&project)?;
            Ok(serde_json::json!({"kind":"native_source_current","source_kind":"NOMINAL_SOURCE_ONLY",
                "authored_project_json_utf8":source.authored_project_json_utf8,"nominal_source_selection":source.anchor()?,"requires_new_run":true}))
        },
        2=>{
            if !ordinary {
                return Err("E_NATIVE_SOURCE_DISCOVERY_LOCATOR_KIND".into());
            }
            source_world_reply(path,id,retained)
        },
        _=>Err("E_NATIVE_SOURCE_DISCOVERY_STORAGE_UNSUPPORTED".into()),
    }
}

fn source_world_reply(path:&Path,id:&str,retained:&mut Retained)->Result<serde_json::Value,String>{
    use crate::runtime_surface as runtime;
    let locator:SourceLocator=read(&path.join("source.locator.json"))?;
    if locator.project_hex!=id{return Err("E_NATIVE_SOURCE_READBACK_PROJECT".into());}
    let project=identity(id)?;
    // The existing failed-first-use reader proves Aborted/uncommitted state.
    // A listing never retries or resets Started and cannot issue a new permit.
    if let Ok((source,selection,_))=runtime::read_failed_first_source_native(path,&project,&locator.grant_locator){
        return projected_source(source,Some(selection),true,"RECOVERABLE_SOURCE_ONLY");
    }
    let ready=if let Some(owner)=retained.get_mut(id){owner.current_authoring_source(&project,&locator.grant_locator)?}
        else{runtime::current_authoring_source_native(path,&project,&locator.grant_locator)?};
    if let Some((source,selection))=ready{return projected_source(source,Some(selection),true,"AUTHORED_SOURCE_ONLY");}
    if path.join("world.locator.json").is_file(){
        let digest=if let Some(owner)=retained.get_mut(id){owner.current_digest(&project,&locator.grant_locator)?}
            else{runtime::native_source_current_digest(path,&project,&locator.grant_locator)?};
        let cache:WorldLocator=read_world_locator(&path.join(format!("world-{}.json",hex::encode(digest))))?;
        let bytes=crate::unit_wire::project_runtime_attachment::check_bytes(cache.saved_artifact_json_utf8.as_bytes())?;
        let candidate=crate::unit_wire::project_runtime_attachment::restore_saved_runtime_payload(&bytes)?;
        let authored=candidate.project().save()?;
        // Cache bytes are a candidate only. Existing protected-head admission
        // must bind the actual root, source and world before returning a locator.
        let selection=selected_head(path,id,&locator.grant_locator,&authored,retained)?;
        return Ok(serde_json::json!({"kind":"native_source_current","source_kind":"SOURCE_WITH_WORLD",
            "authored_project_json_utf8":authored,"authoring_selection":selection,"requires_new_run":false}));
    }
    let source=runtime::read_authored_source_native(path,&project,&locator.grant_locator)?;
    projected_source(source,None,false,"AUTHORED_SOURCE_ONLY")
}

fn projected_source(source:crate::runtime_surface::NativeSourceRevisionReadback,
    selection:Option<crate::runtime_surface::NativeAuthoringSelection>,fresh:bool,kind:&str)->Result<serde_json::Value,String>{
    let payload:serde_json::Value=serde_json::from_str(&source.project_payload_utf8).map_err(|_|"E_NATIVE_SOURCE_SOURCE_PAYLOAD")?;
    let authored=payload["authored_project_json_utf8"].as_str().ok_or("E_NATIVE_SOURCE_SOURCE_PAYLOAD")?;
    Ok(serde_json::json!({"kind":"native_source_current","source_kind":kind,
        "authored_project_json_utf8":authored,"authoring_selection":selection,"requires_new_run":fresh}))
}

fn located_source(id:&str,retained:&mut Retained)->Result<serde_json::Value,String>{
    if id.len()!=64||!id.bytes().all(|v|v.is_ascii_digit()||(b'a'..=b'f').contains(&v)){
        return Err("E_NATIVE_SOURCE_PROJECT_IDENTITY".into());
    }
    let path=local_source_base()?.join(id); // No directory creation and no caller path.
    let reply=source_reply(&path,id,retained)?;
    let raw=reply["authored_project_json_utf8"].as_str().ok_or("E_NATIVE_SOURCE_SOURCE_PAYLOAD")?;
    let artifact:serde_json::Value=serde_json::from_str(raw).map_err(|_|"E_NATIVE_SOURCE_SOURCE_PAYLOAD")?;
    if artifact["authored_identity"]["logical_dependency_id"].as_str()!=Some(id){return Err("E_NATIVE_SOURCE_READBACK_PROJECT".into());}
    let title=artifact["source_snapshot"]["entry_path"].as_str().filter(|s|!s.is_empty()).unwrap_or("Native 저장 원문");
    let mut locator=serde_json::json!({"native_source_project_id":id,"authored_project_json_utf8":raw,
        "requires_new_run":reply["requires_new_run"]});
    for key in ["authoring_selection","model_source_selection","code_source_selection","nominal_source_selection"]{
        if let Some(value)=reply.get(key).filter(|value|!value.is_null()){locator[key]=value.clone();}
    }
    Ok(serde_json::json!({"project_hex":id,"title":title,"source_kind":reply["source_kind"],"locator":locator.to_string()}))
}

pub(super) fn dispatch(request:&Request,retained:&mut Retained)->Result<String,String>{
    match request {
        Request::OpenSavedSource{project_hex}=>{
            let source=located_source(project_hex,retained)?;
            Ok(serde_json::json!({"kind":"native_saved_source_open","source":source}).to_string())
        },
        Request::ListSavedSources{..}=>{
            let mut ids=Vec::new();
            match fs::read_dir(local_source_base()?){
                Ok(entries)=>for entry in entries {
                    let entry=entry.map_err(|_|"E_NATIVE_SOURCE_DISCOVERY_READ")?;
                    let id=entry.file_name().to_string_lossy().into_owned();
                    if id.len()!=64||!id.bytes().all(|v|v.is_ascii_digit()||(b'a'..=b'f').contains(&v)){continue;}
                    if !entry.file_type().map_err(|_|"E_NATIVE_SOURCE_DISCOVERY_READ")?.is_dir(){continue;}
                    if ids.len()==256{return Err("E_NATIVE_SOURCE_DISCOVERY_LIMIT".into());}ids.push(id);
                },
                Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),
                Err(_)=>return Err("E_NATIVE_SOURCE_DISCOVERY_READ".into()),
            }
            ids.sort_unstable();let mut projects=Vec::new();
            for id in ids {
                match located_source(&id,retained){
                    Ok(mut source)=>{source.as_object_mut().unwrap().remove("locator");source["status"]="available".into();projects.push(source);},
                    Err(reason)=>projects.push(serde_json::json!({"project_hex":id,"title":"확인이 필요한 Native 저장 원문","status":"unavailable","reason":reason})),
                }
            }
            Ok(serde_json::json!({"kind":"native_saved_source_list","projects":projects}).to_string())
        },
        _=>Err("E_NATIVE_SOURCE_REQUEST_FIELDS".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(controller:&NativeSourceController,request:serde_json::Value)->serde_json::Value {
        serde_json::from_str(&controller.call(request.to_string()).unwrap()).unwrap()
    }
    #[test]
    fn native_discovery_code_model_nominal_current_head_and_incomplete_store(){
        use crate::unit_wire::project_runtime_attachment::{code_source,model_source,nominal_source};
        let code=code_source::tests::artifact(code_source::tests::SOURCE);
        let model=model_source::tests::artifact(model_source::tests::SOURCE);
        let nominal=nominal_source::tests::artifact(nominal_source::tests::SOURCE);
        let controller=NativeSourceController::start();let mut ids=Vec::new();
        for authored in [&code,&model,&nominal]{
            let saved=call(&controller,serde_json::json!({"operation":"save_source","authored_project_json_utf8":authored}));
            assert_eq!(saved["kind"],"native_source_saved");
            let artifact:serde_json::Value=serde_json::from_str(authored).unwrap();ids.push(artifact["authored_identity"]["logical_dependency_id"].as_str().unwrap().to_owned());
        }
        let bad=local_source_base().unwrap().join("f".repeat(64));fs::create_dir_all(&bad).unwrap();
        let listed=call(&controller,serde_json::json!({"operation":"list_saved_sources"}));
        for id in &ids {
            let row=listed["projects"].as_array().unwrap().iter().find(|row|row["project_hex"]==*id).unwrap();
            assert_eq!(row["status"],"available");assert!(row.get("locator").is_none());
            let opened=call(&controller,serde_json::json!({"operation":"open_saved_source","project_hex":id}));
            let locator:serde_json::Value=serde_json::from_str(opened["source"]["locator"].as_str().unwrap()).unwrap();
            assert_eq!(locator["native_source_project_id"],*id);
        }
        let rejected=listed["projects"].as_array().unwrap().iter().find(|row|row["project_hex"]=="f".repeat(64)).unwrap();
        assert_eq!(rejected["status"],"unavailable");assert_eq!(fs::read_dir(bad).unwrap().count(),0,"browsing must not provision/repair a missing database");
        // A wrong project cannot borrow an otherwise valid code container.
        assert!(source_reply(&local_source_base().unwrap().join(&ids[0]),&"e".repeat(64),&mut BTreeMap::new()).is_err());
        controller.close_for_cold_test();
    }
    #[test]
    fn native_discovery_source_world_listing_does_not_consume_first_use_or_change_parent(){
        let authored=crate::authored_project::operate("create",&serde_json::json!({"source_profile":"v1-core-v25","module_name":"",
            "source_snapshot":{"root_path":"root.ddn","entry_path":"main.ddn","files":[
                {"path":"root.ddn","text":"(글판=\"v25\",모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\")],시작=(모듈=앱,정의=실행)) 얽음."},
                {"path":"main.ddn","text":"실행:움직씨 := { (매마디)마다 { 7 보여주기. }. }."}]}}).to_string()).unwrap();
        let artifact:serde_json::Value=serde_json::from_str(&authored).unwrap();let id=artifact["authored_identity"]["logical_dependency_id"].as_str().unwrap();
        let controller=NativeSourceController::start();
        call(&controller,serde_json::json!({"operation":"save_source","authored_project_json_utf8":authored}));
        let unused=call(&controller,serde_json::json!({"operation":"open_saved_source","project_hex":id}));
        assert_eq!(unused["kind"],"native_saved_source_open");
        let run=call(&controller,serde_json::json!({"operation":"run","authored_project_json_utf8":authored,"ticks":1}));
        assert_eq!(run["summary"]["output_log_texts"],serde_json::json!(["7"]));
        let world=run["saved_artifact_json_utf8"].clone();
        let opened=call(&controller,serde_json::json!({"operation":"open_saved_source","project_hex":id}));
        assert_eq!(opened["source"]["source_kind"],"SOURCE_WITH_WORLD");
        let read=call(&controller,serde_json::json!({"operation":"load","authored_project_json_utf8":authored}));
        assert_eq!(read["saved_artifact_json_utf8"],world);assert_eq!(read["summary"]["next_tick_id"],1);
        controller.close_for_cold_test();
    }
    #[test]
    fn native_discovery_request_cannot_choose_paths_or_claim_permission(){
        for raw in [serde_json::json!({"operation":"list_saved_sources","path":"C:/elsewhere"}),
            serde_json::json!({"operation":"open_saved_source","project_hex":"../outside","permit":true})]{
            assert!(serde_json::from_value::<Request>(raw).is_err());
        }
        assert!(located_source("../outside",&mut BTreeMap::new()).is_err());
    }
}
