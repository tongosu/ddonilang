use ddonirang_tool::runtime_surface::run_summary_from_supported_source_profile_with_project_assets_diagnostic;
// Actual existing Native source API, not a fake VM or public success oracle.
fn native_static_png_registry(strict:bool)->std::sync::Arc<ddonirang_tool::gate0_registry::ProjectAssetRegistry> {
    native_static_png_registry_with(strict,"binary-input-ui-fixture",false)
}
fn native_static_png_registry_with(strict:bool,bundle:&str,tamper:bool)->std::sync::Arc<ddonirang_tool::gate0_registry::ProjectAssetRegistry> {
    let path="images/pixel.png";
    let mut bytes=include_bytes!("fixtures/배치방향_2x2.png").to_vec();
    if tamper {bytes[40]^=1;}
    let manifest=serde_json::json!({"version":"v0","bundle_id":bundle,"hash_algo":"blake3","entries":[{
        "path":path,"handle":ddonirang_core::asset_handle_from_bundle_path(bundle,path).to_hex(),
        "hash":blake3::hash(&bytes).to_hex().to_string(),"size":bytes.len(),"mime":"image/png"}]});
    std::sync::Arc::new(ddonirang_tool::gate0_registry::build_project_asset_registry_from_manifest(
        &serde_json::to_vec(&manifest).unwrap(),&std::collections::HashMap::from([(path.into(),bytes)]),strict).unwrap())
}
const NATIVE_STATIC_PNG_SOURCE:&str="((그림쓸감=@\"images/pixel.png\", 가로범위=차림[-2,2], 세로범위=차림[0,1]) 표준장면.그림) 보여주기.\n";
#[test]
fn native_static_png_current_public_source_api_reaches_material_review_gate() {
    let summary=run_summary_from_supported_source_profile_with_project_assets_diagnostic(
        NATIVE_STATIC_PNG_SOURCE,"그림확인.또니",Some(1),Some("v1-core-v25"),native_static_png_registry(true))
        .expect("same exact material has a bound limited physical review");
    eprintln!("NATIVE_STATIC_PNG_REVIEW_BOUND {}",summary);
    assert!(summary.to_string().contains("image"));
}
#[test]
fn native_static_png_existing_resource_literal_still_reads_scoped_registry() {
    let summary=run_summary_from_supported_source_profile_with_project_assets_diagnostic(
        "(@\"images/pixel.png\") 보여주기.\n","자원확인.또니",Some(1),Some("v1-core-v25"),native_static_png_registry(true))
        .expect("existing Native resource lookup must remain supported");
    assert!(summary.to_string().contains("59a44d51684ff9e7"));
}
#[test]
fn native_static_png_permissive_registry_never_becomes_verified_by_source_binding() {
    let error=run_summary_from_supported_source_profile_with_project_assets_diagnostic(
        NATIVE_STATIC_PNG_SOURCE,"그림확인.또니",Some(1),Some("v1-core-v25"),native_static_png_registry(false))
        .expect_err("source association cannot upgrade permissive byte authority");
    eprintln!("NATIVE_STATIC_PNG_UNVERIFIED {error:?}");
    assert!(error.message.contains("E_ASSET_BYTES_UNVERIFIED"),"{error:?}");
    assert!(!error.message.contains("고정 물리자료 독립검토"));
}

fn native_static_png_error(source:&str,registry:std::sync::Arc<ddonirang_tool::gate0_registry::ProjectAssetRegistry>)->String {
    let error=run_summary_from_supported_source_profile_with_project_assets_diagnostic(
        source,"그림확인.또니",Some(1),Some("v1-core-v25"),registry).expect_err("review gate or exact input refusal expected");
    let text=format!("{error:?}");
    eprintln!("NATIVE_STATIC_PNG_SOURCE {}",serde_json::json!({"source":source,"diagnostic":text}));text
}
#[test]
fn native_static_png_bad_geometry_refuses_before_review() {
    for code in [
        "((그림쓸감=@\"images/pixel.png\",가로범위=차림[0,0],세로범위=차림[0,1]) 표준장면.그림) 보여주기.",
        "((그림쓸감=@\"images/pixel.png\",가로범위=차림[2,1],세로범위=차림[0,1]) 표준장면.그림) 보여주기.",
        "((그림쓸감=@\"images/pixel.png\",가로범위=차림[0,1],세로범위=차림[0,0]) 표준장면.그림) 보여주기.",
    ] {
        let error=native_static_png_error(code,native_static_png_registry(true));
        assert!(error.contains("E_STATIC_PNG_BOUNDS"),"{error}");assert!(!error.contains("독립검토"));
    }
    let error=native_static_png_error("((그림쓸감=@\"images/pixel.png\",가로범위=\"0,1\",세로범위=차림[0,1]) 표준장면.그림) 보여주기.",native_static_png_registry(true));
    assert!(error.contains("E_TYPE_MISMATCH")&&error.contains("장면 좌표 쌍"),"{error}");
}
#[test]
fn native_static_png_no_context_or_foreign_bundle_cannot_claim_asset() {
    let error=ddonirang_tool::runtime_surface::run_summary_from_supported_source_profile(
        NATIVE_STATIC_PNG_SOURCE,"그림확인.또니",Some(1),Some("v1-core-v25")).expect_err("no registry is not image admission");
    assert!(error.contains("결속된 그림 바이트가 없습니다"),"{error:?}");
    let error=native_static_png_error(NATIVE_STATIC_PNG_SOURCE,native_static_png_registry_with(true,"actual-other-bundle",false));
    assert!(error.contains("고정 소유자·자산 판본 공급이 없습니다"),"{error}");assert!(!error.contains("독립검토"));
}
#[test]
fn native_static_png_actual_ordinary_callable_keeps_source_context() {
    let source=format!("검산:움직씨 := {{ {NATIVE_STATIC_PNG_SOURCE} }}.\n() 검산하기.");
    assert!(run_summary_from_supported_source_profile_with_project_assets_diagnostic(&source,"그림확인.또니",Some(1),Some("v1-core-v25"),native_static_png_registry(true)).is_ok());
}
#[test]
fn native_static_png_actual_named_roles_reorder_and_reject_missing_duplicate_unknown() {
    let reordered="((세로범위=차림[0,1],그림쓸감=@\"images/pixel.png\",가로범위=차림[-2,2]) 표준장면.그림) 보여주기.";
    assert!(run_summary_from_supported_source_profile_with_project_assets_diagnostic(reordered,"그림확인.또니",Some(1),Some("v1-core-v25"),native_static_png_registry(true)).is_ok());
    for (code,expected) in [
        ("((가로범위=차림[0,1],세로범위=차림[0,1]) 표준장면.그림) 보여주기.","E_CALL_REQUIRED_PIN_MISSING"),
        ("((그림쓸감=@\"images/pixel.png\",가로범위=차림[0,1]) 표준장면.그림) 보여주기.","E_CALL_REQUIRED_PIN_MISSING"),
        ("((그림쓸감=@\"images/pixel.png\",가로범위=차림[0,1],세로범위=차림[0,1],모르는자리=1) 표준장면.그림) 보여주기.","E_CALL_PIN_UNKNOWN"),
        ("((그림쓸감=@\"images/pixel.png\",가로범위=차림[0,1],가로범위=차림[0,1]) 표준장면.그림) 보여주기.","DUPLICATE"),
    ] {
        let error=native_static_png_error(code,native_static_png_registry(true));
        let actual_parser_duplicate=expected=="DUPLICATE"&&ddonirang_lang::parse_with_mode(code,"그림확인.또니",ddonirang_lang::ParseMode::Strict)
            .err().is_some_and(|error|error.code()=="E_PARSE_CALL_PIN_DUPLICATE");
        assert!(error.contains(expected)||actual_parser_duplicate,"{expected}\n{error}");assert!(!error.contains("독립검토"));
    }
}
#[test]
fn native_static_png_corrected_pin_keeps_global_fatal_and_reserved_rules() {
    for (label,expected) in [("자산","TERM-FATAL-001"),("쓸감","NAME-LINT-01")] {
        let source=format!("(({label}=@\"images/pixel.png\",가로범위=차림[-2,2],세로범위=차림[0,1]) 표준장면.그림) 보여주기.");
        let error=native_static_png_error(&source,native_static_png_registry(true));assert!(error.contains(expected),"{error}");
    }
}
#[test]
fn native_static_png_registry_verified_other_bytes_do_not_create_asset_version() {
    // Deliberate byte mutation + valid registry digest, not a supported new PNG
    // or asset version. The immutable physical record must still refuse it.
    let error=native_static_png_error(NATIVE_STATIC_PNG_SOURCE,native_static_png_registry_with(true,"binary-input-ui-fixture",true));
    assert!(error.contains("E_STATIC_PNG_MATERIAL")&&error.contains("등록된 PNG 원자료와 일치하지 않습니다"),"{error}");
    assert!(!error.contains("독립검토"));
}
