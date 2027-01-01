// Actual unchanged public DDN source through the shared V25 parser/runner.
// Normal image calls must retain the real pending physical-review gate.
fn static_image_call_runner(code:&str,bundle:&str,attach:bool)->(DdnRunner,Arc<crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets>) {
    let program=DdnProgram::from_v25_source_with_mode(code,"main.ddn",ddonirang_lang::ParseMode::Strict).unwrap();
    let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
    let path="images/pixel.png";
    let bytes=include_bytes!("fixtures/배치방향_2x2.png").to_vec();
    let manifest=serde_json::json!({"version":"v0","bundle_id":bundle,"hash_algo":"blake3","entries":[{
        "path":path,"handle":ddonirang_core::asset_handle_from_bundle_path(bundle,path).to_hex(),
        "hash":blake3::hash(&bytes).to_hex().to_string(),"size":bytes.len(),"mime":"image/png"}]});
    let source=serde_json::json!({"schema":"ddn.virtual_project_source.v1","root_path":"main.ddn","entry_path":"main.ddn","files":[
        {"path":"main.ddn","role":"ddn_source","utf8_text":code},
        {"path":"ddn.asset.json","role":"asset_manifest","utf8_text":manifest.to_string()}]});
    let assets=Arc::new(crate::authored_bogae::xy::binary_assets::prepare_binary_assets(&source.to_string(),
        &HashMap::from([(path.into(),bytes)]),"main.ddn",runner.sealed_execution_source_capture().unwrap()).unwrap());
    if attach {runner.set_source_bound_binary_assets(assets.clone()).unwrap();}
    (runner,assets)
}
fn static_image_call_error(mut runner:DdnRunner)->String {
    runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).err().expect("public image call must refuse while physical review pending")
}
const STATIC_IMAGE_CALL_SOURCE:&str="((그림쓸감=@\"images/pixel.png\", 가로범위=차림[-2,2], 세로범위=차림[0,1]) 표준장면.그림) 보여주기.\n";

#[test]
fn static_image_call_named_source_reaches_real_gate_and_internal_candidate_preserves_material() {
    crate::work_cost::verify_stdlib_registry_totality().unwrap();
    let (runner,assets)=static_image_call_runner(STATIC_IMAGE_CALL_SOURCE,"binary-input-ui-fixture",true);
    let capture=runner.sealed_execution_source_capture().unwrap();
    let pair=|a,b|Value::List(vec![Value::Fixed64(Fixed64::from_i64(a)),Value::Fixed64(Fixed64::from_i64(b))]);
    let handle=assets.registry().resolve_handle("images/pixel.png").unwrap();
    let value=crate::authored_bogae::xy::runtime_static_png::construct_candidate(&assets,capture,handle,&pair(-2,2),&pair(0,1)).unwrap();
    let Value::SceneElement(element)=&value else {panic!("internal image candidate expected")};
    let projected=crate::scene_value::project_element(element);
    assert_eq!(projected["kind"],"image");
    assert_eq!(projected["asset"]["identity"],"3dd33cc47a9ecea11261d9bb3be6f316f7da41c5db20cca0ffc5f7778b0d7da9");
    assert_eq!(projected["asset"]["byte_size"],77);
    let mut runner=runner;
    let public_output=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).expect("exact physical review bound");
    let public_error=public_output.display_outputs.iter().map(|out|out.text.clone()).collect::<Vec<_>>().join("\n");
    eprintln!("STATIC_IMAGE_NAMED_ACTUAL {}",serde_json::json!({"source":STATIC_IMAGE_CALL_SOURCE,"internal_candidate":projected,"public_error":public_error}));
    assert_eq!(public_error,"<장면요소값>"); // Existing opaque display, not a picture-rendering oracle.
    // Current signature extension must not disable already supported calls.
    let (mut control,_)=static_image_call_runner("(@\"images/pixel.png\") 보여주기.\n","binary-input-ui-fixture",true);
    assert!(control.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).is_ok());
}

#[test]
fn static_image_call_invalid_ranges_reject_before_review_gate() {
    for code in [
        "((@\"images/pixel.png\",차림[0,0],차림[0,1]) 표준장면.그림) 보여주기.",
        "((@\"images/pixel.png\",차림[2,1],차림[0,1]) 표준장면.그림) 보여주기.",
        "((@\"images/pixel.png\",차림[0,1],차림[0,0]) 표준장면.그림) 보여주기.",
    ] {
        let (runner,_)=static_image_call_runner(code,"binary-input-ui-fixture",true);
        let error=static_image_call_error(runner);
        eprintln!("STATIC_IMAGE_RANGE_REFUSAL {}",serde_json::json!({"source":code,"error":error}));
        assert!(!error.contains("독립검토"),"{code}\n{error}");
        assert!(error.contains("E_STATIC_PNG_BOUNDS"),"{code}\n{error}");
    }
    let wrong_type="((@\"images/pixel.png\",\"0,1\",차림[0,1]) 표준장면.그림) 보여주기.";
    let error=DdnProgram::from_v25_source_with_mode(wrong_type,"main.ddn",ddonirang_lang::ParseMode::Strict)
        .err().expect("wrong source coordinate type must reject before runtime");
    assert!(error.contains("E_TYPE_MISMATCH") && error.contains("장면 좌표 쌍"),"{error}");
}

#[test]
fn static_image_call_missing_context_and_same_bytes_foreign_bundle_do_not_gain_owner() {
    let (runner,_)=static_image_call_runner(STATIC_IMAGE_CALL_SOURCE,"binary-input-ui-fixture",false);
    assert!(static_image_call_error(runner).contains("결속된 그림 바이트가 없습니다"));
    let (runner,_)=static_image_call_runner(STATIC_IMAGE_CALL_SOURCE,"actual-other-bundle",true);
    let error=static_image_call_error(runner);
    assert!(error.contains("고정 소유자·자산 판본 공급이 없습니다"),"{error}");
    assert!(!error.contains("독립검토"));
}

#[test]
fn static_image_call_nested_actual_callable_inherits_source_bound_context() {
    let source=format!("검산:움직씨 := {{ {STATIC_IMAGE_CALL_SOURCE} }}.\n() 검산하기.");
    let (runner,_)=static_image_call_runner(&source,"binary-input-ui-fixture",true);
    let mut runner=runner;assert!(runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).is_ok());
}

#[test]
fn static_image_call_reordered_names_and_required_unique_known_pins() {
    let reordered="((세로범위=차림[0,1], 그림쓸감=@\"images/pixel.png\", 가로범위=차림[-2,2]) 표준장면.그림) 보여주기.";
    let (runner,_)=static_image_call_runner(reordered,"binary-input-ui-fixture",true);
    let mut runner=runner;assert!(runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).is_ok());
    for (code,expected) in [
        ("((가로범위=차림[0,1], 세로범위=차림[0,1]) 표준장면.그림) 보여주기.","E_CALL_REQUIRED_PIN_MISSING"),
        ("((그림쓸감=@\"images/pixel.png\", 가로범위=차림[0,1]) 표준장면.그림) 보여주기.","E_CALL_REQUIRED_PIN_MISSING"),
        ("((그림쓸감=@\"images/pixel.png\", 가로범위=차림[0,1], 세로범위=차림[0,1], 모르는자리=1) 표준장면.그림) 보여주기.","E_CALL_PIN_UNKNOWN"),
        ("((그림쓸감=@\"images/pixel.png\", 가로범위=차림[0,1], 가로범위=차림[0,1]) 표준장면.그림) 보여주기.","DUPLICATE"),
    ] {
        let error=match DdnProgram::from_v25_source_with_mode(code,"main.ddn",ddonirang_lang::ParseMode::Strict) {
            Err(error)=>error,
            Ok(_)=>{let (runner,_)=static_image_call_runner(code,"binary-input-ui-fixture",true);static_image_call_error(runner)},
        };
        eprintln!("STATIC_IMAGE_PIN_REFUSAL {}",serde_json::json!({"source":code,"expected":expected,"error":error}));
        let exact_parser_duplicate=expected=="DUPLICATE" && ddonirang_lang::parse_with_mode(code,"main.ddn",ddonirang_lang::ParseMode::Strict)
            .err().is_some_and(|error|error.code()=="E_PARSE_CALL_PIN_DUPLICATE");
        assert!(error.contains(expected) || exact_parser_duplicate,"{expected}\n{code}\n{error}");
        assert!(!error.contains("독립검토"));
    }
}

#[test]
fn static_image_call_owner_pin_correction_names_the_registered_pin() {
    for (label,code) in [("자산","E_CALL_PIN_UNKNOWN"),("쓸감","E_CALL_PIN_UNKNOWN")] {
        let source=format!("(({label}=@\"images/pixel.png\", 가로범위=차림[-2,2], 세로범위=차림[0,1]) 표준장면.그림) 보여주기.");
        let error=DdnProgram::from_v25_source_with_mode(&source,"main.ddn",ddonirang_lang::ParseMode::Strict)
            .err().expect("an unregistered label remains rejected");
        eprintln!("STATIC_IMAGE_OLD_PIN_REFUSAL {}",serde_json::json!({"source":source,"expected":code,"error":error}));
        assert!(error.contains(code),"{source}\n{error}");
        assert!(error.contains("그림쓸감="),"{source}\n{error}");
    }
    let unwrapped="그림값 := (자산=@\"images/pixel.png\", 가로범위=차림[(1+1),2], 세로범위=차림[0,1]) 표준장면.그림.";
    let error=DdnProgram::from_v25_source_with_mode(unwrapped,"main.ddn",ddonirang_lang::ParseMode::Strict)
        .err().expect("unregistered label");
    assert!(error.contains("그림쓸감="),"{error}");
    // Any other call keeps the general wording: its pin name is not known here.
    let error=DdnProgram::from_v25_source_with_mode("((자산=1) 길이) 보여주기.","main.ddn",ddonirang_lang::ParseMode::Strict)
        .err().expect("unregistered label");
    assert!(error.contains("E_CALL_PIN_UNKNOWN") && !error.contains("그림쓸감"),"{error}");
}

#[test]
fn static_image_call_actual_full_default_and_side_projection() {
    let source=include_str!("그림확인.또니");
    let (runner,_)=static_image_call_runner(source,"binary-input-ui-fixture",true);
    let mut runner=runner.with_bogae_activation();
    runner.configure_bogae_entry("보기").unwrap();
    let output=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).expect("full public source execution");
    let projection=output.bogae_projection.expect("actual projection");
    eprintln!("FULL_STATIC_PNG_NATIVE_PROJECTION {}",projection);
    assert_eq!(projection["status"],"ready");
    let artifact=&projection["candidates"][0]["artifact"];
    assert_eq!(artifact["view"]["elements"][0]["kind"],"image");
    assert_eq!(artifact["view"]["elements"][0]["asset"]["byte_size"],77);
    assert!(artifact["relations"].as_array().unwrap().iter().any(|relation|relation["view"]["elements"][0]["kind"]=="image"));
}
