// Actual runner/source-capture and strict-registry tests. This fixture is not
// public image admission, a new asset identity, or a product-screen test.
fn static_png_runtime_fixture() -> (DdnRunner, Arc<crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets>) {
    let code = "(@\"images/pixel.png\") 보여주기.\n";
    let program = DdnProgram::from_v25_source_with_mode(code,"main.ddn",ddonirang_lang::ParseMode::Strict).unwrap();
    let runner = DdnRunner::new(program,DEFAULT_UPDATE_NAME);
    let bytes = include_bytes!("fixtures/배치방향_2x2.png").to_vec();
    let path = "images/pixel.png";
    let handle = ddonirang_core::asset_handle_from_bundle_path("binary-input-ui-fixture",path);
    let manifest = serde_json::json!({"version":"v0","bundle_id":"binary-input-ui-fixture","hash_algo":"blake3","entries":[{
        "path":path,"handle":handle.to_hex(),"hash":blake3::hash(&bytes).to_hex().to_string(),"size":bytes.len(),"mime":"image/png"}]});
    let source = serde_json::json!({"schema":"ddn.virtual_project_source.v1","root_path":"main.ddn","entry_path":"main.ddn","files":[
        {"path":"main.ddn","role":"ddn_source","utf8_text":code},
        {"path":"ddn.asset.json","role":"asset_manifest","utf8_text":manifest.to_string()}]});
    let prepared = crate::authored_bogae::xy::binary_assets::prepare_binary_assets(&source.to_string(),&HashMap::from([(path.into(),bytes)]),"main.ddn",runner.sealed_execution_source_capture().unwrap()).unwrap();
    (runner,Arc::new(prepared))
}

#[test]
fn static_png_runtime_context_actual_resource_execution_and_replacement_clear() {
    let (mut runner,assets)=static_png_runtime_fixture();
    runner.set_source_bound_binary_assets(assets.clone()).unwrap();
    assert!(Arc::ptr_eq(runner.source_bound_binary_assets.as_ref().unwrap(),&assets));
    let output=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
    assert!(output.display_outputs.iter().any(|out|out.text.contains("59a44d51684ff9e7")));
    runner.set_project_asset_registry(Some(assets.registry().clone()));
    assert!(runner.source_bound_binary_assets.is_none());
    assert!(runner.project_asset_registry.is_some());
    runner.set_source_bound_binary_assets(assets).unwrap();
    runner.set_project_asset_registry(None);
    assert!(runner.source_bound_binary_assets.is_none());
    assert!(runner.project_asset_registry.is_none());
}

#[test]
fn static_png_runtime_context_equal_text_new_capture_fails_closed() {
    let (mut runner,assets)=static_png_runtime_fixture();
    let (other,foreign)=static_png_runtime_fixture();
    assert_eq!(runner.sealed_execution_source_capture().unwrap().content_digest(),other.sealed_execution_source_capture().unwrap().content_digest());
    assert_ne!(assets.source_snapshot_identity(),foreign.source_snapshot_identity());
    runner.set_source_bound_binary_assets(assets.clone()).unwrap();
    assert!(runner.set_source_bound_binary_assets(foreign).is_err());
    assert!(runner.source_bound_binary_assets.is_none());
    assert!(runner.project_asset_registry.is_none());
    let runner=runner.with_project_asset_registry(assets.registry().clone());
    assert!(runner.source_bound_binary_assets.is_none());
}
