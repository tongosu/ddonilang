//! Existing tests; namespace and included source bytes preserved.
    #[test]
    fn wo24_model_head_missing_raw_record_returns_existing_error() {
        let raw = include_str!("../../tests/fixtures/lib/local_project/wo24_model_head_missing_raw.json");
        let source: VirtualProjectSource = serde_json::from_str(raw).unwrap();
        let before = serde_json::to_vec(&source).unwrap();
        let error = build_project_symbol_boundary(source.clone()).unwrap_err();
        assert_eq!(error.code, "E_PROJECT_MODULE_SOURCE_MISSING");
        assert_eq!(error.path.as_deref(), Some("lib/머리.ddn"));
        assert_eq!(serde_json::to_vec(&source).unwrap(), before);
    }

    #[test]
    fn wo24_model_head_control_preserves_r95_result_bytes() {
        let raw = include_str!("../../tests/fixtures/lib/local_project/wo24_model_head_control_raw.json");
        let expected = include_str!("../../tests/fixtures/lib/local_project/wo24_model_head_control_expected.json");
        let actual = build_project_symbol_boundary_json(raw).unwrap();
        assert_eq!(actual.as_bytes(), expected.as_bytes());
    }

    #[test]
    #[cfg(not(any(feature = "beta-project-features", feature = "v2-shared-modules")))]
    fn alpha_scope_rejects_gaji_lifecycle_without_source_or_lock_changes() {
        let mut source = sample_multifile_source();
        source.files.push(VirtualProjectFileSource {
            path: "ddn.lock".into(), role: "lock".into(), utf8_text: "보존-lock-bytes".into(),
        });
        let artifact = build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let before = serde_json::to_vec(&source).unwrap();
        for operation in [
            GajiLifecycleOperation::Install { alias: "힘".into(), artifact: artifact.clone() },
            GajiLifecycleOperation::Update { alias: "힘".into(), artifact: artifact.clone() },
            GajiLifecycleOperation::Remove { alias: "힘".into() },
        ] {
            let error = build_gaji_lifecycle_plan(lifecycle_request(source.clone(), operation)).unwrap_err();
            assert_eq!(error.code, "E_ALPHA_GAJI_LIFECYCLE_UNSUPPORTED");
            assert_eq!(serde_json::to_vec(&source).unwrap(), before);
        }
    }

    #[test]
    #[cfg(not(feature = "beta-project-features"))]
    fn alpha_scope_rejects_model_project_without_source_changes() {
        let source = sample_bounded_model_source();
        let before = serde_json::to_vec(&source).unwrap();
        let error = build_project_graph(source.clone()).unwrap_err();
        assert_eq!(error.code, "E_ALPHA_MODEL_PROJECT_UNSUPPORTED");
        assert_eq!(serde_json::to_vec(&source).unwrap(), before);
    }

    #[test]
    #[cfg(not(feature = "beta-project-features"))]
    fn alpha_scope_rejects_dataset_and_recipe_without_source_changes() {
        let source = sample_sealed_dataset_project();
        let before = serde_json::to_vec(&source).unwrap();
        assert_eq!(normalize_virtual_project_source(source.clone()).unwrap_err().code, "E_ALPHA_DATASET_UNSUPPORTED");
        assert_eq!(project_asset_registry_from_source(&source).unwrap_err().code, "E_ALPHA_DATASET_UNSUPPORTED");
        assert_eq!(build_project_execution_recipe(ProjectExecutionRecipeRequest {
            schema: PROJECT_EXECUTION_RECIPE_REQUEST_SCHEMA.into(),
            prepare_link_sha256: "0".repeat(64), recipe_version: 1, setup: json!({}),
        }).unwrap_err().code, "E_ALPHA_DATASET_UNSUPPORTED");
        assert_eq!(serde_json::to_vec(&source).unwrap(), before);
    }
    use super::*;

    #[test]
    #[cfg(not(feature = "beta-project-features"))]
    fn alpha_scope_rejects_each_dataset_role_and_keeps_unknown_role_rejection() {
        for role in ["asset_manifest", "sealed_dataset_envelope", "dataset_payload", "transform_recipe", "domain_evidence_manifest"] {
            let mut source = sample_source();
            source.files.push(VirtualProjectFileSource { path:"datasets/input.json".into(), role:role.into(), utf8_text:"{}".into() });
            let before = serde_json::to_vec(&source).unwrap();
            assert_eq!(normalize_virtual_project_source(source.clone()).unwrap_err().code, "E_ALPHA_DATASET_UNSUPPORTED");
            assert_eq!(serde_json::to_vec(&source).unwrap(), before);
        }
        let mut source = sample_source();
        source.files.push(VirtualProjectFileSource { path:"other.json".into(), role:"dataset_compat_fallback".into(), utf8_text:"{}".into() });
        assert_eq!(normalize_virtual_project_source(source).unwrap_err().code, "E_PROJECT_FILE_ROLE");
    }

    fn d9_source(root: &str, entry: &str, files: &[(&str, &str)]) -> VirtualProjectSource {
        let mut inputs = vec![VirtualProjectFileSource { path: "chosen-root.ddn".into(), role: "root".into(), utf8_text: root.into() }];
        inputs.extend(files.iter().map(|(path, text)| VirtualProjectFileSource {
            path: (*path).into(), role: "ddn_source".into(), utf8_text: (*text).into(),
        }));
        VirtualProjectSource { schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.into(), kind: Some(LOCAL_PROJECT_TREE_KIND.into()),
            package_hash: None, root_path: "chosen-root.ddn".into(), entry_path: entry.into(), files: inputs }
    }

    #[test]
    fn project_file_limit_reports_required_and_allowed_counts() {
        let mut source = d9_source(
            r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=하기)) 얽음."#,
            "앱.ddn",
            &[("앱.ddn", "하기:움직씨 := { 3 보여주기. }.")],
        );
        for n in 2..=MAX_PROJECT_FILES + 4 {
            if n > 2 {
                source.files.push(VirtualProjectFileSource {
                    path: format!("자료/{n}.txt"),
                    role: "metadata".into(),
                    utf8_text: "3".into(),
                });
            }
            if n == MAX_PROJECT_FILES {
                assert_eq!(normalize_virtual_project_source(source.clone()).unwrap().file_count, n);
            } else if n > MAX_PROJECT_FILES {
                let error = normalize_virtual_project_source(source.clone()).unwrap_err();
                assert_eq!(error.code, "E_PROJECT_FILE_COUNT_LIMIT");
                assert!(error.message.contains(&format!("필요 {n}개, 허용 {MAX_PROJECT_FILES}개")));
            }
        }
    }

    // RD-473: 들인 이름을 다시 드러내면 드러낸 모듬의 이름이 되고, 정의는 처음 만든 모듬에 남는다.
    #[test]
    fn v16_reexported_names_reach_their_first_definition() {
        let run = |modules: &[&str], files: &[(&str, &str)]| {
            let rows = modules.iter().map(|name| format!(r#"(이름={name}, 머리="{name}.ddn", 원문="{name}.ddn")"#)).collect::<Vec<_>>().join(", ");
            let root = format!(r#"(글판="v25", 모듬=차림[{rows}], 시작=(모듈=앱, 정의=앱일)) 얽음."#);
            build_project_run_summary(d9_source(&root, "앱.ddn", files), "앱일", false, false)
                .map(|summary| summary.runtime_output_log_texts.join(" ")).map_err(|error| format!("{}: {}", error.code, error.message))
        };
        let store = "(재고=재고, 두배=두배, 학생=학생) 드러냄.\n채비 { 재고 := 7. 숨김 := 1. }.\n(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.\n학생:이름씨 := { 점수:바른수. }.";
        let shop = "(곳간=곳간) 쓰임.\n(남은것=곳간.재고, 곱=곳간.두배, 손님=곳간.학생) 드러냄.";
        let all = "((값=4) 가게.곱) 보여주기. 가게.남은것 보여주기. ㅎ:가게.손님 := (점수=9)인 가게.손님. ㅎ.점수 보여주기.";
        let app = |body: &str| format!("(가게=가게) 쓰임.\n앱일:움직씨 := {{ {body} }}.");
        assert_eq!(run(&["앱", "가게", "곳간"], &[("앱.ddn", &app(all)), ("가게.ddn", shop), ("곳간.ddn", store)]).as_deref(), Ok("8 7 9"));
        // 같은 이름을 쓰는 다른 모듬이 있어도, 두 번 거쳐 드러내도 처음 것을 읽는다.
        let own = "(곳간=곳간) 쓰임.\n(남은것=곳간.재고, 재고=재고) 드러냄.\n채비 { 재고 := 3. }.";
        assert_eq!(run(&["앱", "가게", "곳간"], &[("앱.ddn", &app("가게.남은것 보여주기. 가게.재고 보여주기.")), ("가게.ddn", own), ("곳간.ddn", store)]).as_deref(), Ok("7 3"));
        let far = "(ㄱ=중간) 쓰임.\n(남은것=ㄱ.둘째, 곱=ㄱ.곱) 드러냄.";
        let middle = "(곳간=곳간) 쓰임.\n(둘째=곳간.재고, 곱=곳간.두배) 드러냄.";
        assert_eq!(run(&["앱", "가게", "중간", "곳간"], &[("앱.ddn", &app("가게.남은것 보여주기. ((값=5) 가게.곱) 보여주기.")), ("가게.ddn", far), ("중간.ddn", middle), ("곳간.ddn", store)]).as_deref(), Ok("7 10"));
        // 활용형도 드러낸 이름으로만 부른다. 이름을 바꿔 드러내도, 여러 번 거쳐도 같다.
        let acts = "(두배=두배, 키우다=키우다, 돕다=돕다, 알림=알림, 열다=열다) 드러냄.\n(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.\n(값:바른수) 키우다:바른수:셈씨 := { 키우다 <- 값 * 3. }.\n(값:바른수) 돕다{거들}:바른수:셈씨 := { 돕다 <- 값 * 4. }.\n알림:움직씨 := { 7 보여주기. }.\n열다:움직씨 := { 8 보여주기. }.";
        let pass = "(곳간=곳간) 쓰임.\n(곱하기=곳간.두배, 더하기=곳간.키우다, 돕기=곳간.돕다, 거들기=곳간.돕다, 알림하기=곳간.알림, 트기=곳간.열다) 드러냄.";
        let calls = "((값=1) 가게.곱하기) 보여주기. ((값=1) 가게.더하기) 보여주기. ((값=1) 가게.돕기) 보여주기. ((값=1) 가게.거들기) 보여주기. 가게.알림하기. 가게.트기.";
        let missing = run(&["앱", "가게", "곳간"], &[
            ("앱.ddn", &app("가게.없는일하기.")), ("가게.ddn", pass), ("곳간.ddn", acts),
        ]);
        assert!(missing.is_err(), "{missing:?}");
        let names = "두배 := 100. ";
        for body in [calls.to_string(), format!("{names}{calls}")] {
            assert_eq!(run(&["앱", "가게", "곳간"], &[("앱.ddn", &app(&body)), ("가게.ddn", pass), ("곳간.ddn", acts)]).as_deref(), Ok("2 3 4 4 7 8"), "{body}");
        }
        for (call, wanted) in [("곱기", "E_SYMBOL_NOT_EXPORTED"), ("더다", "E_SYMBOL_NOT_EXPORTED"), ("두배하기", "E_SYMBOL_NOT_EXPORTED")] {
            let result = run(&["앱", "가게", "곳간"], &[("앱.ddn", &app(&format!("((값=1) 가게.{call}) 보여주기."))), ("가게.ddn", pass), ("곳간.ddn", acts)]);
            assert!(result.as_ref().is_err_and(|error| error.contains(wanted)), "{call}: {result:?}");
        }
        for (shop, body, code) in [
            ("(곳간=곳간) 쓰임.\n(남은것=곳간.숨김) 드러냄.", "1 보여주기.", "E_SYMBOL_NOT_EXPORTED"),
            ("(남은것=곳간.재고) 드러냄.", "1 보여주기.", "E_CURRENT_MODULE_DIRECTIVE"),
            ("(곳간=곳간) 쓰임.\n(남은것=재고) 드러냄.", "1 보여주기.", "E_CURRENT_MODULE_DIRECTIVE"),
            ("(곳간=곳간) 쓰임.\n(남은것=곳간.재고) 드러냄.", "가게.재고 보여주기.", "E_SYMBOL_NOT_EXPORTED"),
        ] {
            let result = run(&["앱", "가게", "곳간"], &[("앱.ddn", &app(body)), ("가게.ddn", shop), ("곳간.ddn", store)]);
            assert!(result.as_ref().is_err_and(|error| error.starts_with(code)), "{shop} {body}: {result:?}");
        }
    }

    // RD-457: 읽지 못한 `쓰임`과 `드러냄`은 "실행 문장"이 아니라 그 까닭으로 알린다.
    #[test]
    fn v16_module_directive_refusals_name_their_cause() {
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn"), (이름=곳간, 머리="곳간.ddn", 원문="곳간.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let run = |app: &str, store: &str| build_project_run_summary(
            d9_source(root, "앱.ddn", &[("앱.ddn", app), ("곳간.ddn", store)]), "앱일", false, false)
            .map(|summary| summary.runtime_output_log_texts.join(" ")).map_err(|error| format!("{}: {}", error.code, error.message));
        let store = "(재고=재고) 드러냄.\n채비 { 재고 := 7. }.";
        let show = "앱일:움직씨 := { ㄱ.재고 보여주기. }.";
        for (app, store, wanted) in [
            (format!("(ㄱ=곳간) 쓰임.\n(ㄴ=곳간) 쓰임.\n{show}"), store, "`쓰임`은 한 모듬에 한 번만"),
            (format!("(ㄱ=곳간) 쓰임.\n{show}"), "(재고=재고) 드러냄.\n(남은것=재고) 드러냄.\n채비 { 재고 := 7. }.", "`드러냄`은 한 모듬에 한 번만"),
            ("앱일:움직씨 := { 곳간.재고 보여주기. }.".to_string(), store, "`(곳간=곳간) 쓰임.`을 적으세요"),
            (format!("(ㄱ=곳간) 쓰임.\n3 보여주기.\n{show}"), store, "E_PROJECT_TOP_LEVEL_EXECUTION"),
        ] {
            let result = run(&app, store);
            assert!(result.as_ref().is_err_and(|error| error.contains(wanted)), "{app}: {result:?}");
        }
        // 모듬과 이름이 같은 제 이름은 제 것이다.
        for app in ["앱일:움직씨 := { 곳간 := (재고:5). 곳간.재고 보여주기. }.",
            "(곳간:묶음) 읽음:움직씨 := { 곳간.재고 보여주기. }.\n앱일:움직씨 := { (곳간=(재고:5)) 읽음하기. }.",
            "채비 { 곳간 := (재고:5). }.\n앱일:움직씨 := { 곳간.재고 보여주기. }."] {
            assert_eq!(run(app, store).as_deref(), Ok("5"), "{app}");
        }
    }

    // The editor's name lookup must not run the work: an endless loop in the
    // source would hold every later request of the same window.
    #[test]
    fn symbol_boundary_without_run_does_not_execute_the_work() {
        let root = r#"(글판="v25", 모듬=차림[(이름=앱,머리="main.ddn",원문="main.ddn")], 시작=(모듈=앱,정의=실행)) 얽음."#;
        let endless = d9_source(root, "main.ddn", &[("main.ddn",
            "실행:움직씨 := { 횟수 := 0. (1 == 1)인 동안 { 횟수 <- 횟수 + 1. }. }")]);
        let raw = serde_json::to_string(&endless).unwrap();
        let boundary: serde_json::Value =
            serde_json::from_str(&build_project_symbol_boundary_without_run_json(&raw).unwrap()).unwrap();
        assert_eq!(boundary["output_rows"], serde_json::json!([]));

        let shown = d9_source(root, "main.ddn", &[("main.ddn", "실행:움직씨 := { 7 보여주기. }")]);
        let raw = serde_json::to_string(&shown).unwrap();
        let ran: serde_json::Value = serde_json::from_str(&build_project_symbol_boundary_json(&raw).unwrap()).unwrap();
        let quiet: serde_json::Value =
            serde_json::from_str(&build_project_symbol_boundary_without_run_json(&raw).unwrap()).unwrap();
        assert_eq!(ran["output_rows"], serde_json::json!(["7"]));
        assert_eq!(quiet["output_rows"], serde_json::json!([]));
        // Apart from what one run adds, the two answers are the same.
        for key in ["entry_path", "module_graph_order", "module_graph_sha256", "imports", "exports"] {
            assert_eq!(ran[key], quiet[key], "{key}");
        }
        assert_eq!(ran["resolved_symbols"].as_array().map(Vec::len), quiet["resolved_symbols"].as_array().map(Vec::len));

        // A work that uses another module's name through its alias still links.
        let modules = include_str!("../../tests/fixtures/lib/local_project/wo24_model_head_control_raw.json");
        let ran: serde_json::Value = serde_json::from_str(&build_project_symbol_boundary_json(modules).unwrap()).unwrap();
        let quiet: serde_json::Value =
            serde_json::from_str(&build_project_symbol_boundary_without_run_json(modules).unwrap()).unwrap();
        assert_eq!(ran["imports"], quiet["imports"]);
        assert_eq!(ran["exports"], quiet["exports"]);
        assert_eq!(quiet["output_rows"], serde_json::json!([]));

        // What a check finds without running still comes back; what only a
        // run finds does not.
        let unknown = d9_source(root, "main.ddn", &[("main.ddn", "실행:움직씨 := { 없는것 보여주기. }")]);
        let error = build_project_symbol_boundary_without_run_json(&serde_json::to_string(&unknown).unwrap()).unwrap_err();
        assert!(error.message.contains("없는것"), "{}", error.message);
        let divide = d9_source(root, "main.ddn", &[("main.ddn", "실행:움직씨 := { ㄱ := 0. (1 / ㄱ) 보여주기. }")]);
        assert!(build_project_symbol_boundary_without_run_json(&serde_json::to_string(&divide).unwrap()).is_ok());
    }

    // RD-457, RD-527, RD-574: 이름씨와 고름씨도 드러낼 정의이고, 쓰는 모듬은 별칭으로 한정해 부른다.
    #[test]
    fn v25_imported_nominal_overloads_keep_module_owners() {
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn"), (이름=딴, 머리="딴.ddn", 원문="딴.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let provider = "(물건=물건, 과일=과일, 셈=셈) 드러냄. 물건:이름씨 := { 값:바른수. }. 과일:이름씨 := { 값:바른수. }. (ㄱ:물건) 셈:바른수:셈씨 := { 셈 <- ㄱ.값 + 10. }. (ㄱ:과일) 셈:바른수:셈씨 := { 셈 <- ㄱ.값 + 20. }.";
        let app = "(ㄱ=딴) 쓰임. 앱일:움직씨 := { 상자 := (값=3)인 ㄱ.물건. 감 := (값=3)인 ㄱ.과일. ((상자) ㄱ.셈) 보여주기. ((감) ㄱ.셈) 보여주기. }.";
        let run = |app: &str| build_project_run_summary(
            d9_source(root, "앱.ddn", &[("앱.ddn", app), ("딴.ddn", provider)]), "앱일", false, false);
        let summary = run(app).unwrap();
        assert_eq!(summary.runtime_output_log_texts.join(" "), "13 23");
        let foreign = app.replace("앱일:움직씨", "과일:이름씨 := { 값:바른수. }. 앱일:움직씨")
            .replace("인 ㄱ.과일", "인 과일");
        assert!(run(&foreign).is_err());
    }

    #[test]
    fn v16_exported_nominal_and_sum_types_are_used_through_the_import_alias() {
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn"), (이름=딴, 머리="딴.ddn", 원문="딴.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let run = |app: &str, provider: &str| build_project_run_summary(
            d9_source(root, "앱.ddn", &[("앱.ddn", app), ("딴.ddn", provider)]), "앱일", false, false)
            .map(|summary| summary.runtime_output_log_texts.join(" ")).map_err(|error| format!("{}: {}", error.code, error.message));
        let goods = "(물건=물건, 발급=발급) 드러냄.\n물건:이름씨 := { 값:바른수. }.\n(수:바른수) 발급:물건:셈씨 := { 발급 <- (값=수)인 물건. }.";
        let work = "(일감=일감) 드러냄.\n일감:고름씨 := { $사기. $팔기(몇:바른수). }.";
        let arms = "지금에 따라 { ㄱ.일감.$사기이면 { \"산다\" 보여주기. }. ㄱ.일감.$팔기(몇)이면 { 몇 보여주기. }. }.";
        let mut missed = Vec::new();
        for (app, provider, shown) in [
            ("(ㄱ=딴) 쓰임.\n앱일:움직씨 := { 것 := (값=3)인 ㄱ.물건. 것.값 보여주기. }.".to_string(), goods, "3"),
            ("(ㄱ=딴) 쓰임.\n(것:ㄱ.물건) 값재기:바른수:셈씨 := { 값재기 <- 것.값. }.\n앱일:움직씨 := { 것 := (수=4) ㄱ.발급. ((것) 값재기) 보여주기. }.".to_string(), goods, "4"),
            ("(ㄱ=딴) 쓰임.\n(수:바른수) 짓기:ㄱ.물건:셈씨 := { 짓기 <- (값=수)인 ㄱ.물건. }.\n앱일:움직씨 := { 것 := (5) 짓기. 것.값 보여주기. }.".to_string(), goods, "5"),
            (format!("(ㄱ=딴) 쓰임.\n앱일:움직씨 := {{ 지금 := ㄱ.일감.$사기. {arms} }}."), work, "산다"),
            (format!("(ㄱ=딴) 쓰임.\n앱일:움직씨 := {{ 지금 := ㄱ.일감.$팔기(몇=7). {arms} }}."), work, "7"),
            ("(ㄱ=딴) 쓰임.\n채비 { 것:ㄱ.물건 := (값=8)인 ㄱ.물건. }.\n앱일:움직씨 := { 것.값 보여주기. }.".to_string(), goods, "8"),
            (format!("(ㄱ=딴) 쓰임.\n앱일:움직씨 := {{ 지금 := ㄱ.일감.$사기. {arms} }}.").replace("ㄱ.일감", "ㄱ.할일"),
                "(할일=일감) 드러냄.\n일감:고름씨 := { $사기. $팔기(몇:바른수). }.", "산다"),
            // 고름씨의 값 자리에도 가져온 씨를 적는다. 고름씨가 쓰는 줄보다 뒤에 있어도 같다.
            ("(ㄱ=딴) 쓰임.\n앱일:움직씨 := { 것 := (값=6)인 ㄱ.물건. 곳 := 상자.$담기(속=것). 곳에 따라 { 상자.$비움이면 { \"빔\" 보여주기. }. 상자.$담기(속)이면 { 속.값 보여주기. }. }. }.\n상자:고름씨 := { $비움. $담기(속:ㄱ.물건). }.".to_string(), goods, "6"),
        ] {
            let answer = run(&app, provider);
            if answer.as_deref() != Ok(shown) { missed.push(format!("{app}: {answer:?}")); }
        }
        // 첫머리와 다른 파일의 고름씨도 그 별칭을 쓴다.
        let fragments = root.replace(r#"원문="앱.ddn")"#, r#"원문=차림["앱.ddn", "앱둘.ddn"])"#);
        let answer = build_project_run_summary(d9_source(&fragments, "앱.ddn", &[
            ("앱.ddn", "(ㄱ=딴) 쓰임.\n앱일:움직씨 := { 곳 := 상자.$담기(속=((값=6)인 ㄱ.물건)). 곳에 따라 { 상자.$비움이면 { \"빔\" 보여주기. }. 상자.$담기(속)이면 { 속.값 보여주기. }. }. }."),
            ("앱둘.ddn", "상자:고름씨 := { $비움. $담기(속:ㄱ.물건). }."), ("딴.ddn", goods)]), "앱일", false, false)
            .map(|summary| summary.runtime_output_log_texts.join(" ")).map_err(|error| format!("{}: {}", error.code, error.message));
        if answer.as_deref() != Ok("6") { missed.push(format!("두 파일 모듬: {answer:?}")); }
        // 드러내지 않은 이름, 없는 갈래, 빠진 갈래, 빠진 값은 이은 뒤에도 거부한다.
        let hidden = "(발급=발급) 드러냄.\n물건:이름씨 := { 값:바른수. }.\n(수:바른수) 발급:물건:셈씨 := { 발급 <- (값=수)인 물건. }.\n일감:고름씨 := { $사기. }.";
        for (body, provider, code) in [
            ("것 := (값=3)인 ㄱ.물건. 3 보여주기.", hidden, "E_SYMBOL_NOT_EXPORTED"),
            ("지금 := ㄱ.일감.$사기. 3 보여주기.", hidden, "E_SYMBOL_NOT_EXPORTED"),
            ("지금 := ㄱ.일감.$없음. 3 보여주기.", work, "E_SUM_BRANCH_UNKNOWN"),
            ("지금 := ㄱ.일감.$팔기. 3 보여주기.", work, "E_SUM_BRANCH_PAYLOAD_REQUIRED"),
            ("지금 := ㄱ.일감.$사기. 지금에 따라 { ㄱ.일감.$사기이면 { 3 보여주기. }. }.", work, "E_SUM_MATCH_EXHAUSTIVE_REQUIRED"),
            ("3 보여주기.", "(없음=없음) 드러냄.\n일감:고름씨 := { $사기. }.", "E_RD457_EXPORT_TARGET_PRIVATE_OR_UNKNOWN"),
        ] {
            let error = run(&format!("(ㄱ=딴) 쓰임.\n앱일:움직씨 := {{ {body} }}."), provider);
            if !error.as_ref().is_err_and(|error| error.contains(code)) { missed.push(format!("{body}: {error:?}")); }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    #[test]
    fn v16_project_run_gives_unregistered_nominals_a_source_identity() {
        let one = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let two = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn"), (이름=딴, 머리="딴.ddn", 원문="딴.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let provider = "(발급=발급) 드러냄.\n학생:이름씨 := { 번호:바른수. }.\n(수:바른수) 발급:학생:셈씨 := { 발급 <- (번호=수)인 학생. }.";
        for (root, files, shown) in [
            (one, vec![("앱.ddn", "학생:이름씨 := { 번호:바른수. }.\n앱일:움직씨 := { 미리 := (번호=3)인 학생. 미리.번호 보여주기. }.")], "3"),
            (one, vec![("앱.ddn", "병사:임자 := { 이름:글. }.\n앱일:움직씨 := { 표적 := (이름=\"가\")인 병사. 첫 := 표적 가리키기. (첫 == (표적 가리키기)) 보여주기. }.")], "참"),
            (one, vec![("앱.ddn", "앱일:움직씨 := { 이름표 := #철수. (이름표 == #철수) 보여주기. }.")], "참"),
            (two, vec![("앱.ddn", "(ㄱ=딴) 쓰임.\n앱일:움직씨 := { 미리 := (수=3) ㄱ.발급. 미리.번호 보여주기. }."), ("딴.ddn", provider)], "3"),
            (two, vec![("앱.ddn", "표:이름씨 := { 번호:바른수. }.\n앱일:움직씨 := { ((번호=3)인 표) 보여주기. }."), ("딴.ddn", provider)], "표(번호=3)"),
            (two, vec![("앱.ddn", "(ㄱ=딴) 쓰임.\n앱일:움직씨 := { 미리 := (수=3) ㄱ.발급. 미리 보여주기. }."), ("딴.ddn", provider)], "학생(번호=3)"),
            (two, vec![("앱.ddn", "(ㄱ=딴) 쓰임.\n학생:이름씨 := { 번호:바른수. }.\n앱일:움직씨 := { 내것 := (번호=5)인 학생. 미리 := (수=3) ㄱ.발급. (내것.번호 + 미리.번호) 보여주기. }."), ("딴.ddn", provider)], "8"),
        ] {
            let summary = build_project_run_summary(d9_source(root, "앱.ddn", &files), "", false, false).expect(files[0].1);
            assert_eq!(summary.runtime_output_log_texts, [shown], "{}", files[0].1);
        }
    }

    #[test]
    fn v16_project_calls_every_builtin_without_a_signature() {
        let one = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let two_files = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문=차림["앱.ddn", "하.ddn"])], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let state = "채비 { 밑:(바른수)있없 := 3. }.";
        let with_state = |body: &str| format!("{state}\n앱일:움직씨 := {{ {body} }}.");
        let run = |root: &str, files: &[(&str, &str)]| build_project_run_summary(d9_source(root, "앱.ddn", files), "", false, false);
        for (text, shown) in [
            (with_state("((밑) 있는가) 보여주기."), "참"),
            (with_state("((밑) 없는가) 보여주기."), "거짓"),
            ("앱일:움직씨 := { ((3) 셈수) 보여주기. }.".into(), "3"),
            ("앱일:움직씨 := { 칸들 := (시작=0, 끝앞=3) 범위짓기. \"됨\" 보여주기. }.".into(), "됨"),
            ("앱일:움직씨 := { 칸들 := (0부터 5전까지 2씩 범위짓기). \"됨\" 보여주기. }.".into(), "됨"),
            ("병사:임자 := { 이름:글. }.\n앱일:움직씨 := { 표적 := (이름=\"가\")인 병사. 첫 := 표적 가리키기. (대상=첫) 폐기하기. 1 보여주기. }.".into(), "1"),
            ("병사:임자 := { 이름:글. }.\n앱일:움직씨 := { 표적 := (이름=\"가\")인 병사. 첫 := (표적) 가리키기. 읽은:(병사,가리킴안됨)맺음 := (첫) 읽기. 읽은에 따라 { (병사,가리킴안됨)맺음.$잘됨(값)이면 { 값.이름 보여주기. }. (병사,가리킴안됨)맺음.$안됨(까닭)이면 { \"못읽음\" 보여주기. }. }. }.".into(), "가"),
        ] {
            assert_eq!(run(one, &[("앱.ddn", &text)]).expect(&text).runtime_output_log_texts, [shown], "{text}");
        }
        let split = run(two_files, &[("앱.ddn", "앱일:움직씨 := { ((밑) 있는가) 보여주기. }."), ("하.ddn", state)]).unwrap();
        assert_eq!(split.runtime_output_log_texts, ["참"]);
        for (text, code) in [
            ("앱일:움직씨 := { ((값=9) 세배) 보여주기. }.".to_string(), "E_CHECK_UNKNOWN_NAME"),
            (with_state("((엉뚱=밑) 있는가) 보여주기."), "E_CALL_PIN_UNKNOWN"),
            ("앱일:움직씨 := { ((3) 큰바른수) 보여주기. }.".to_string(), "E_INTEGER_MIGRATION_REQUIRED"),
            ("앱일:움직씨 := { ((3) 셈수8) 보여주기. }.".to_string(), "`셈수8`은 없는 이름입니다"),
            ("앱일:움직씨 := { ((300) 바른수1) 보여주기. }.".to_string(), "`바른수1`은 없는 이름입니다"),
        ] {
            let error = run(one, &[("앱.ddn", &text)]).expect_err(&text);
            assert!(format!("{error:?}").contains(code), "{text}: {error:?}");
        }
    }

    #[test]
    fn v16_project_retirement_requires_the_bound_command_site() {
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let body = r#"병사:임자 := { 이름:글. }. 앱일:움직씨 := { 표적 := (이름="가")인 병사. 첫 := 표적 가리키기."#;
        for (extra, command, code) in [
            ("", "() 폐기하기.", "E_VC04_RETIRE_PIN"),
            ("", "(다른=첫) 폐기하기.", "E_VC04_RETIRE_PIN"),
            ("", "결과 := (대상=첫) 폐기하기.", "E_VC04_COMMAND_VALUE"),
            ("(대상:(병사)가리킴) 폐기하기:움직씨 := { 1 보여주기. }.", "(대상=첫) 폐기하기.", "E_VC04_RETIRE_AMBIGUOUS"),
        ] {
            let text = format!("{extra} {body} {command} }}.");
            let source = d9_source(root, "앱.ddn", &[("앱.ddn", &text)]);
            let error = build_project_run_summary(source, "", false, false).expect_err(&text);
            assert!(format!("{error:?}").contains(code), "{text}: {error:?}");
        }
    }

    #[test]
    fn v16_project_calls_hagi_form_like_one_file() {
        let one = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let two_files = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문=차림["앱.ddn", "하.ddn"])], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let two = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn"), (이름=딴, 머리="딴.ddn", 원문="딴.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let arrow = "두배 (값:바른수 --> 바른수) := 값 * 2.";
        let double = "(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.";
        let shown = |calls: &str| format!("앱일:움직씨 := {{ {calls} }}.");
        let call = |name: &str| shown(&format!("((값=9) {name}) 보여주기."));
        let run = |root: &str, files: &[(&str, &str)]| build_project_run_summary(d9_source(root, "앱.ddn", files), "", false, false);
        for definition in [arrow, double] { for name in ["두배", "두배하기"] {
            let text = format!("{definition}\n{}", call(name));
            assert_eq!(run(one, &[("앱.ddn", &text)]).expect(&text).runtime_output_log_texts, ["18"], "{text}");
        }}
        let split = run(two_files, &[("앱.ddn", &call("두배하기")), ("하.ddn", double)]).unwrap();
        assert_eq!(split.runtime_output_log_texts, ["18"]);
        // The form stays with the caller's own module.
        let own = format!("(ㄱ=딴) 쓰임.\n{double}\n{}", shown("((값=9) 두배하기) 보여주기. ((값=9) ㄱ.두배) 보여주기."));
        let other = "(두배=두배) 드러냄.\n(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 100. }.";
        assert_eq!(run(two, &[("앱.ddn", &own), ("딴.ddn", other)]).unwrap().runtime_output_log_texts, ["18", "900"]);
        for (provider, form, expected) in [
            (format!("(두배하기=두배) 드러냄.\n{arrow}"), "두배하기", "18"),
            (other.replace("두배=두배", "두배하기=두배"), "두배하기", "900"),
            ("(키우기=키우다) 드러냄. (값:바른수) 키우다:바른수:셈씨 := { 키우다 <- 값 * 2. }.".to_string(), "키우기", "18"),
            ("(알림하기=알림) 드러냄. 알림:움직씨 := { 7 보여주기. }.".to_string(), "알림하기", "7"),
        ] {
            let invoke = if form == "알림하기" { shown("ㄱ.알림하기.") } else { call(&format!("ㄱ.{form}")) };
            let app = format!("(ㄱ=딴) 쓰임.\n{invoke}");
            assert_eq!(run(two, &[("앱.ddn", &app), ("딴.ddn", &provider)]).expect(form).runtime_output_log_texts, [expected]);
        }
        let bad = format!("(ㄱ=딴) 쓰임.\n{}", call("ㄱ.두배하기"));
        let error = run(two, &[("앱.ddn", &bad), ("딴.ddn", other)]).unwrap_err();
        assert_eq!(error.code, "E_SYMBOL_NOT_EXPORTED");
        assert!(error.message.contains("두배하기=두배"), "{error:?}");
        for (root, files) in [
            (one, vec![("앱.ddn", call("세배하기"))]),
            (two, vec![("앱.ddn", format!("(ㄱ=딴) 쓰임.\n{}", call("두배하기"))), ("딴.ddn", other.to_string())]),
        ] {
            let files = files.iter().map(|(path, text)| (*path, text.as_str())).collect::<Vec<_>>();
            let error = run(root, &files).expect_err(files[0].1);
            assert!(format!("{error:?}").contains("E_CHECK_UNKNOWN_NAME"), "{}: {error:?}", files[0].1);
        }
    }

    #[test]
    fn v16_module_knows_a_sum_written_later() {
        let one = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let two_files = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문=차림["앱.ddn", "하.ddn"])], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let sum = "일감:고름씨 := { $사기(값:바른수). $쉬기. }.";
        let work = "앱일:움직씨 := { ((할일=일감.$사기(값=3)) 이름) 보여주기. ((할일=일감.$쉬기) 이름) 보여주기. 들:(일감)차림 := 차림[]. (들 길이) 보여주기. }.";
        let name = "(할일:일감) 이름:글:셈씨 := { 할일에 따라 { 일감.$사기(값)이면 { 이름 <- \"사기\". }. 일감.$쉬기이면 { 이름 <- \"쉬기\". }. }. }.";
        let run = |root: &str, files: &[(&str, &str)]| build_project_run_summary(d9_source(root, "앱.ddn", files), "", false, false);
        let shown = ["사기", "쉬기", "0"];
        for text in [format!("{sum}\n{name}\n{work}"), format!("{work}\n{name}\n{sum}")] {
            assert_eq!(run(one, &[("앱.ddn", &text)]).expect(&text).runtime_output_log_texts, shown, "{text}");
        }
        let first = format!("{work}\n{name}");
        for files in [[("앱.ddn", first.as_str()), ("하.ddn", sum)], [("앱.ddn", work), ("하.ddn", &format!("{name}\n{sum}"))]] {
            assert_eq!(run(two_files, &files).unwrap().runtime_output_log_texts, shown);
        }
        for (work, sum, code) in [
            ("앱일:움직씨 := { 할일 := 일감.$팔기. 1 보여주기. }.", sum, "E_SUM_BRANCH_UNKNOWN"),
            ("앱일:움직씨 := { 할일 := 일깜.$쉬기. 1 보여주기. }.", sum, "E_SUM_OWNER_UNKNOWN"),
            ("앱일:움직씨 := { 할일 := 일감.$사기(갑=3). 1 보여주기. }.", sum, "E_SUM_"),
            ("앱일:움직씨 := { 1 보여주기. }.", "일감:고름씨 := { $쉬기. $쉬기. }.", "E_SUM_BRANCH_DUPLICATE"),
        ] {
            let error = run(two_files, &[("앱.ddn", work), ("하.ddn", sum)]).expect_err(work);
            assert!(format!("{error:?}").contains(code), "{work}: {error:?}");
        }
    }

    #[test]
    fn v16_module_body_knows_a_setup_written_later_or_in_another_file() {
        let one = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn")], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let two_files = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문=차림["앱.ddn", "하.ddn"])], 시작=(모듈=앱, 정의=앱일)) 얽음."#;
        let run = |root: &str, files: &[(&str, &str)]| build_project_run_summary(d9_source(root, "앱.ddn", files), "", false, false)
            .map(|summary| summary.runtime_output_log_texts.join(" ")).map_err(|error| format!("{}: {}", error.code, error.message));
        let setup = "채비 { 글들 := 차림[\"가\", \"다\"]. 줄:(바른수)차림 := 차림[1, 2]. }.";
        let mut wrong = Vec::new();
        for (body, expected) in [
            ("글들마다 { 글들 보여주기. }.", "가 다"),
            ("(하나) 줄에 대해 { 하나 보여주기. }.", "1 2"),
        ] {
            let work = format!("앱일:움직씨 := {{ {body} }}.");
            for (place, answer) in [
                ("앞", run(one, &[("앱.ddn", &format!("{setup}\n{work}"))])),
                ("뒤", run(one, &[("앱.ddn", &format!("{work}\n{setup}"))])),
                ("다른 파일", run(two_files, &[("앱.ddn", &work), ("하.ddn", setup)])),
            ] {
                if answer.as_deref() != Ok(expected) { wrong.push(format!("{body} {place}: {answer:?}")); }
            }
            // A name that no setup declares stays unknown.
            let other = "채비 { 딴것 := 1. }.";
            if let Ok(shown) = run(two_files, &[("앱.ddn", &work), ("하.ddn", other)]) { wrong.push(format!("{body} 없는 이름: {shown}")); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn v16_root_body_still_reads_a_sum_in_order() {
        let parse = |source: &str| {
            let (mut lexer, _) = ddonirang_lang::Lexer::with_korean_source_header(source).unwrap();
            ddonirang_lang::Parser::new_v25_with_mode(lexer.tokenize().unwrap(), ddonirang_lang::ParseMode::Strict)
                .parse_program(source.into(), "case.ddn".into())
        };
        let sum = "일감:고름씨 := { $쉬기. }.";
        let later = parse(&format!("할일 := 일감.$쉬기.\n{sum}")).unwrap_err();
        assert!(later.message.contains("E_SUM_OWNER_UNKNOWN"), "{}", later.message);
        // Looking ahead leaves the reading itself unchanged.
        let source = format!("{sum}\n담기:움직씨 := {{ 할일 := 일감.$쉬기. }}.");
        let program = parse(&source).unwrap();
        let ids = program.root_stmts.iter().filter(|statement| matches!(statement, Stmt::SumDefinition { .. })).count();
        assert_eq!(ids, 1);
    }

    #[test]
    fn foreign_callable_does_not_capture_unqualified_module_reference() {
        let provider = "(합계=합계) 드러냄.\n(대상:(바른수)차림) 합계:바른수:셈씨 := { 합계 <- 99. }.";
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="앱.ddn", 원문="앱.ddn"), (이름=계산, 머리="계산.ddn", 원문="계산.ddn")], 시작=(모듈=앱, 정의=물보기)) 얽음."#;
        let bare = "물보기:움직씨 := { ((차림[5,2]) 합계) 보여주기. }.";
        let source = d9_source(root, "앱.ddn", &[("앱.ddn", bare), ("계산.ddn", provider)]);
        let summary = build_project_run_summary(source, "", false, false).unwrap();
        assert_eq!(summary.runtime_output_log_texts, ["7"]);
        let qualified = "(계산=계산) 쓰임.\n물보기:움직씨 := { ((차림[5,2]) 합계) 보여주기. ((차림[5,2]) 계산.합계) 보여주기. }.";
        let source = d9_source(root, "앱.ddn", &[("앱.ddn", qualified), ("계산.ddn", provider)]);
        let summary = build_project_run_summary(source, "", false, false).unwrap();
        assert_eq!(summary.runtime_output_log_texts, ["7", "99"]);
    }

    #[test]
    fn bare_call_admission_does_not_depend_on_unimported_module_membership() {
        let caller = "물보기:움직씨 := { ((5) 눈금) 보여주기. }.";
        let hidden = "(물:바른수) 눈금:바른수:셈씨 := { 눈금 <- 물 + 1. }.";
        let public = format!("(눈금=눈금) 드러냄.\n{hidden}");
        let alone = r#"(글판="v25", 모듬=차림[(이름=마을, 머리="마을.ddn", 원문="마을.ddn")], 시작=(모듈=마을, 정의=물보기)) 얽음."#;
        let two = r#"(글판="v25", 모듬=차림[(이름=마을, 머리="마을.ddn", 원문="마을.ddn"), (이름=미리, 머리="미리.ddn", 원문="미리.ddn")], 시작=(모듈=마을, 정의=물보기)) 얽음."#;
        let cases = [
            d9_source(alone, "마을.ddn", &[("마을.ddn", caller)]),
            d9_source(two, "마을.ddn", &[("마을.ddn", caller), ("미리.ddn", hidden)]),
            d9_source(two, "마을.ddn", &[("마을.ddn", caller), ("미리.ddn", &public)]),
        ];
        let start = caller.find("눈금").unwrap();
        for source in cases {
            let prepared = build_project_prepare_link(source.clone(), "", false, false).unwrap_err();
            let executed = build_project_run_summary(source, "", false, false).unwrap_err();
            for error in [prepared, executed] {
                assert_eq!(error.code, "E_CHECK_UNKNOWN_NAME");
                assert_eq!(error.path.as_deref(), Some("마을.ddn"));
                assert_eq!(error.source_span, Some((start, start + "눈금".len())));
            }
        }
        let unbound = "물보기:움직씨 := { ((5) 미리.눈금) 보여주기. }.";
        let source = d9_source(two, "마을.ddn", &[("마을.ddn", unbound), ("미리.ddn", &public)]);
        let error = build_project_prepare_link(source, "", false, false).unwrap_err();
        assert_eq!(error.code, "E_ALIAS_UNKNOWN");
        let start = unbound.find("미리.눈금").unwrap();
        assert_eq!(error.source_span, Some((start, start + "미리.눈금".len())));
        let qualified = "(샘터=미리) 쓰임. 물보기:움직씨 := { ((5) 샘터.눈금) 보여주기. }.";
        let source = d9_source(two, "마을.ddn", &[("마을.ddn", qualified), ("미리.ddn", &public)]);
        assert_eq!(build_project_run_summary(source, "", false, false).unwrap().runtime_output_log_texts, ["6"]);
        let same_module = r#"(글판="v25", 모듬=차림[(이름=마을, 머리="마을.ddn", 원문=차림["마을.ddn","미리.ddn"])], 시작=(모듈=마을, 정의=물보기)) 얽음."#;
        let source = d9_source(same_module, "마을.ddn", &[("마을.ddn", caller), ("미리.ddn", hidden)]);
        assert_eq!(build_project_run_summary(source, "", false, false).unwrap().runtime_output_log_texts, ["6"]);
    }

    fn g10_text_project(path: &str, text: &str) -> VirtualProjectSource {
        let mut source = d9_source(
            "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\")], 시작=(모듈=앱,정의=실행)) 얽음.",
            "app/main.ddn",
            &[("app/main.ddn", "실행:움직씨 := { 본문 := (@\"data/성적.csv\") 자료.열기. 본문 보여주기. }")],
        );
        let bundle = "g10-text-example";
        let handle = ddonirang_core::asset_handle_from_bundle_path(bundle, path);
        let manifest = serde_json::json!({
            "version":"v0", "bundle_id":bundle, "hash_algo":"blake3",
            "entries":[{"path":path,"handle":handle.to_hex(),
                "hash":blake3::hash(text.as_bytes()).to_hex().to_string(),
                "size":text.len(),"mime":"text/csv"}]
        });
        source.files.extend([
            VirtualProjectFileSource { path: "ddn.asset.json".into(), role: "asset_manifest".into(), utf8_text: manifest.to_string() },
            VirtualProjectFileSource { path: path.into(), role: "metadata".into(), utf8_text: text.into() },
        ]);
        source
    }

    #[test]
    fn g10_sealed_project_text_reads_the_exact_utf8_and_binds_revision() {
        let path = "data/성적.csv";
        let text = "이름,점수\r\n가,42\r\n";
        let before = build_project_run_summary(g10_text_project(path, text), "", false, false).unwrap();
        let after = build_project_run_summary(g10_text_project(path, "이름,점수\r\n나,33\r\n"), "", false, false).unwrap();
        assert_eq!(before.runtime_output_log_texts, [text]);
        assert_ne!(before.project_observation_trace["revision_identity"],
            after.project_observation_trace["revision_identity"]);
    }

    #[test]
    fn g10_sealed_project_text_refuses_tampering_missing_and_parent_paths() {
        let original = g10_text_project("data/성적.csv", "가,42\n");
        let mut tampered = original.clone();
        tampered.files.last_mut().unwrap().utf8_text = "나,43\n".into();
        assert!(build_project_run_summary(tampered, "", false, false).unwrap_err()
            .message.contains("RESOURCE_HASH_MISMATCH"));
        let mut missing = original.clone();
        missing.files.pop();
        assert!(build_project_run_summary(missing, "", false, false).unwrap_err()
            .message.contains("RESOURCE_HASH_MISMATCH: missing"));
        let mut unregistered = original.clone();
        unregistered.files[1].utf8_text = unregistered.files[1].utf8_text.replace("data/성적.csv", "data/없는.csv");
        assert!(build_project_run_summary(unregistered, "", false, false).unwrap_err()
            .message.contains("RESOURCE_NOT_FOUND"));
        let outside = g10_text_project("../성적.csv", "가,42\n");
        assert_eq!(build_project_run_summary(outside, "", false, false).unwrap_err().code,
            "E_PROJECT_PATH_SEGMENT");
    }

    #[test]
    fn g10_project_text_export_roundtrips_run_output_and_protects_the_project() {
        let source = g10_text_project("data/성적.csv", "이름,점수\r\n가,42\r\n");
        let original_bytes = serde_json::to_vec(&source).unwrap();
        let output = build_project_run_summary(source.clone(), "", false, false).unwrap();
        let mut request = serde_json::json!({
            "schema": PROJECT_EDIT_PLAN_SCHEMA,
            "source": &source,
            "expected_source_sha256": virtual_project_source_sha256(&source).unwrap(),
            "operation": {
                "kind": "add_file", "role": "metadata",
                "path": "결과/성적.txt", "utf8_text": output.runtime_output_log_texts[0],
            },
        });
        let plan_json = build_project_text_export_plan_json(&request.to_string()).unwrap();
        let plan: serde_json::Value = serde_json::from_str(&plan_json).unwrap();
        assert_eq!(plan["affected_files"], serde_json::json!(["결과/성적.txt"]));
        assert_eq!(plan["atomic_apply"], true);
        let reopened: VirtualProjectSource = serde_json::from_value(plan["project_source"].clone()).unwrap();
        assert_eq!(reopened.files.len(), source.files.len() + 1);
        for file in &source.files {
            let preserved = reopened.files.iter().find(|candidate| candidate.path == file.path).unwrap();
            assert_eq!(preserved.role, file.role);
            assert_eq!(preserved.utf8_text, file.utf8_text);
        }
        let saved = reopened.files.iter().find(|file| file.path == "결과/성적.txt").unwrap();
        assert_eq!(saved.utf8_text, output.runtime_output_log_texts[0]);
        let reopened_output = build_project_run_summary(reopened, "", false, false).unwrap();
        assert_eq!(reopened_output.runtime_output_log_texts, output.runtime_output_log_texts);

        for (path, code) in [
            ("../성적.txt", "E_PROJECT_PATH_SEGMENT"),
            ("data/성적.csv", "E_PROJECT_PATH_DUPLICATE"),
            ("결과/DDN.LOCK", "E_PROJECT_TEXT_EXPORT_ROLE"),
        ] {
            request["operation"]["path"] = serde_json::json!(path);
            assert_eq!(build_project_text_export_plan_json(&request.to_string()).unwrap_err().code, code);
        }
        request["operation"]["path"] = serde_json::json!("결과/성적.txt");
        request["expected_source_sha256"] = serde_json::json!("stale");
        assert_eq!(
            build_project_text_export_plan_json(&request.to_string()).unwrap_err().code,
            "E_PROJECT_EDIT_SOURCE_CONFLICT",
        );
        assert_eq!(serde_json::to_vec(&source).unwrap(), original_bytes);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn g10_disk_export_accepts_only_equivalent_source_line_endings() {
        let root = "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\")], 시작=(모듈=앱,정의=실행)) 얽음.\n";
        let main = "실행:움직씨 := {\n    7 보여주기.\n}.\n";
        let source = d9_source(root, "main.ddn", &[("main.ddn", main)]);
        let temp = std::env::temp_dir().join(format!("ddn-text-eol-{}-{}",
            std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&temp).unwrap();
        let disk_root = temp.join(&source.root_path);
        let disk_main = temp.join("main.ddn");
        std::fs::write(&disk_root, root.replace('\n', "\r\n")).unwrap();
        std::fs::write(&disk_main, main.replace('\n', "\r\n")).unwrap();
        let request = |source: &VirtualProjectSource, path: &str| serde_json::json!({
            "schema": PROJECT_EDIT_PLAN_SCHEMA,
            "source": source,
            "expected_source_sha256": virtual_project_source_sha256(source).unwrap(),
            "operation": {"kind":"add_file","role":"metadata","path":path,"utf8_text":"가,7\r\n"}
        }).to_string();
        let disk = build_virtual_project_source_from_disk(&disk_root, None).unwrap();
        let plan: serde_json::Value = serde_json::from_str(
            &export_project_text_to_disk_json(&request(&source, "결과.csv"), &disk_root).unwrap(),
        ).unwrap();
        assert_eq!(plan["before_source_sha256"], virtual_project_source_sha256(&disk).unwrap());
        assert_eq!(std::fs::read(temp.join("결과.csv")).unwrap(), "가,7\r\n".as_bytes());
        assert_eq!(std::fs::read(&disk_main).unwrap(), main.replace('\n', "\r\n").as_bytes());
        assert_eq!(std::fs::read(&disk_root).unwrap(), root.replace('\n', "\r\n").as_bytes());

        std::fs::write(&disk_main, main.replace('7', "8").replace('\n', "\r\n")).unwrap();
        let failure = export_project_text_to_disk_json(&request(&source, "충돌.csv"), &disk_root).unwrap_err();
        assert_eq!(failure.code, "E_PROJECT_EDIT_SOURCE_CONFLICT");
        assert!(!temp.join("충돌.csv").exists());

        let with_literal = d9_source(root, "main.ddn", &[("main.ddn",
            "실행:움직씨 := { \"가\n나\" 보여주기. }.\n")]);
        std::fs::write(&disk_main, with_literal.files.iter().find(|file| file.path == "main.ddn")
            .unwrap().utf8_text.replace('\n', "\r\n")).unwrap();
        // A line break inside a text value reads as LF in a CRLF file too, so
        // this is the same source. Exporting still leaves its bytes alone.
        let literal_on_disk = std::fs::read(&disk_main).unwrap();
        assert!(literal_on_disk.windows(2).any(|pair| pair == b"\r\n"));
        export_project_text_to_disk_json(&request(&with_literal, "값충돌.csv"), &disk_root).unwrap();
        assert!(temp.join("값충돌.csv").exists());
        assert_eq!(std::fs::read(&disk_main).unwrap(), literal_on_disk);
    }

    #[test]
    fn a_start_named_with_an_alias_word_is_found_by_its_written_name() {
        for name in ["시작", "보통", "문자열", "처음"] {
            let source = d9_source(&format!("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\")], 시작=(모듈=앱,정의={name})) 얽음."),
                "app/main.ddn", &[("app/main.ddn", &format!("{name}:움직씨 := {{ 0 보여주기. }}"))]);
            assert_eq!(build_project_prepare_link(source, "", false, false).unwrap().target, name);
        }
    }

    #[test]
    fn an_alias_is_told_apart_from_fields_and_names_with_its_spelling() {
        let root = "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름=창고,머리=\"lib/창고.ddn\",원문=\"lib/창고.ddn\")], 시작=(모듈=앱,정의=앱일)) 얽음.";
        let library = "(값=값) 드러냄.\n채비 { 값:바른수 := 70. }.\n";
        let run = |outside: &str, body: &str| build_project_run_summary(d9_source(root, "app/main.ddn", &[
            ("app/main.ddn", &format!("(곳=창고) 쓰임.\n{outside}앱일:움직씨 := {{ {body} }}.\n")),
            ("lib/창고.ddn", library),
        ]), "", false, false);
        // 셈을 싼 괄호 뒤의 점은 문장의 끝이다.
        assert_eq!(run("", "ㄹ := (1 + 3).곳.값 보여주기. ㄹ 보여주기.").unwrap().runtime_output_log_texts, vec!["70", "4"]);
        // 묶음씨의 칸 이름은 별칭과 같아도 된다.
        assert_eq!(run("(곳:바른수) 상자:묶음씨 := {}.\n", "ㅅ := (곳=5) 상자. (ㅅ.곳) 보여주기. 곳.값 보여주기.")
            .unwrap().runtime_output_log_texts, vec!["5", "70"]);
        // 이 파일이 정한 셈씨 이름과 받는자리는 별칭과 가를 수 없다.
        for outside in ["() 곳:바른수:셈씨 := { 곳 <- 3. }.\n", "(곳:바른수) 늘린값:바른수:셈씨 := { 늘린값 <- 곳 + 1. }.\n"] {
            assert_eq!(run(outside, "곳.값 보여주기.").unwrap_err().code, "E_IMPORT_ALIAS_DUPLICATE");
        }
    }

    #[test]
    fn d9_canonical_named_start_runs_without_a_hidden_wrapper() {
        let source = d9_source("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\")], 시작=(모듈=앱,정의=실행)) 얽음.",
            "app/main.ddn", &[("app/main.ddn", "실행:움직씨 := { 0 보여주기. }")]);
        let prepared = build_project_prepare_link(source.clone(), "", false, false).unwrap();
        assert_eq!(prepared.target, "실행");
        assert!(!prepared.linked_execution_source.contains("매마디:움직씨"));
        let run = build_project_run_summary(source, "", false, false).unwrap();
        assert_eq!(run.runtime_output_log_texts, vec!["0"]);
    }

    #[test]
    fn d9_multisource_exports_bind_after_all_definitions_are_collected() {
        let source = d9_source("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\"),(이름=힘,머리=\"head.ddn\",원문=차림[\"head.ddn\",\"value.ddn\"])], 시작=(모듈=앱,정의=실행)) 얽음.",
            "main.ddn", &[("main.ddn", "(힘=힘) 쓰임. 실행:움직씨 := { 힘.중력 보여주기. }"),
                ("head.ddn", "(중력=중력) 드러냄."), ("value.ddn", "중력:나눔수 := 9.8.")]);
        let run = build_project_run_summary(source, "", false, false).unwrap();
        assert_eq!(run.runtime_output_log_texts.len(), 1);
        assert_eq!(run.runtime_output_log_texts[0], "49/5");
    }

    #[test]
    fn module_directives_outside_the_head_are_refused() {
        let run = |head: &str, value: &str| build_project_run_summary(d9_source(
            "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\"),(이름=힘,머리=\"head.ddn\",원문=차림[\"head.ddn\",\"value.ddn\"])], 시작=(모듈=앱,정의=실행)) 얽음.",
            "main.ddn", &[("main.ddn", "(힘=힘) 쓰임. 실행:움직씨 := { 힘.중력 보여주기. }"),
                ("head.ddn", head), ("value.ddn", value)]), "", false, false);
        for (value, name, span) in [
            ("(중력=중력) 드러냄. 중력:바른수 := 9.", "드러냄", 0),
            ("(앱=앱) 쓰임. 중력:바른수 := 9.", "쓰임", 0),
            ("중력:바른수 := 9. (중력=중력) 드러냄.", "드러냄", "중력:바른수 := 9. ".len()),
        ] {
            let error = run("(중력=중력) 드러냄.", value).expect_err(value);
            assert_eq!(error.code, "E_MODULE_DIRECTIVE_OUTSIDE_HEAD", "{value}: {error:?}");
            assert_eq!(error.path.as_deref(), Some("value.ddn"));
            assert_eq!(error.source_span.map(|(start, _)| start), Some(span), "{value}");
            assert!(error.message.contains(&format!("`{name}`은 모듬의 머리 파일에만 적습니다. `head.ddn`에 적으세요")), "{}", error.message);
        }
        for value in ["중력:바른수 := 9.", "// (중력=중력) 드러냄.\n중력:바른수 := 9.", "안내 := \"(중력=중력) 드러냄.\". 중력:바른수 := 9."] {
            assert_eq!(run("(중력=중력) 드러냄.", value).expect(value).runtime_output_log_texts, ["9"], "{value}");
        }
    }

    #[test]
    fn d9_head_membership_and_startless_library_are_explicit() {
        let missing = d9_source("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"head.ddn\",원문=\"value.ddn\")]) 얽음.", "value.ddn",
            &[("head.ddn", ""), ("value.ddn", "값:바른수 := 1.")]);
        assert_eq!(build_project_graph(missing).unwrap_err().code, "E_PROJECT_HEAD_OUTSIDE_SOURCE_CLOSURE");
        let library = d9_source("(글판=\"v25\", 모듬=차림[(이름=도구,머리=\"lib.ddn\",원문=\"lib.ddn\")]) 얽음.", "lib.ddn", &[("lib.ddn", "값:바른수 := 1.")]);
        build_project_symbol_boundary(library.clone()).unwrap();
        assert_eq!(build_project_run_summary(library, "", false, false).unwrap_err().code, "E_PROJECT_START_REQUIRED");
    }

    #[test]
    fn d9_nested_root_directory_closure_and_rename_preserve_membership() {
        let mut source = d9_source("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"src/main.ddn\",원문=\"src\")], 시작=(모듈=앱,정의=실행)) 얽음.",
            "nested/src/main.ddn", &[("nested/src/main.ddn", "실행:움직씨 := { 0 보여주기. }"),
                ("nested/src/value.ddn", "값 := 1.")]);
        source.root_path = "nested/custom.ddn".into();
        source.files[0].path = source.root_path.clone();
        let graph = build_project_graph(source.clone()).unwrap();
        assert_eq!(graph.module_sources["앱"].len(), 2);
        let hash = virtual_project_source_sha256(&source).unwrap();
        let plan = build_rename_file_plan(source, &hash, "nested/src/main.ddn", "nested/src/entry.ddn").unwrap();
        let graph = build_project_graph(plan.project_source).unwrap();
        assert_eq!(graph.entry_path, "nested/src/entry.ddn");
    }

    #[test]
    fn d9_import_cycles_are_rejected_before_execution() {
        let source = d9_source("(글판=\"v25\", 모듬=차림[(이름=도구,머리=\"a.ddn\",원문=\"a.ddn\"),(이름=자료,머리=\"b.ddn\",원문=\"b.ddn\")]) 얽음.", "a.ddn",
            &[("a.ddn", "(자료=자료) 쓰임."), ("b.ddn", "(도구=도구) 쓰임.")]);
        let error = build_project_symbol_boundary(source).unwrap_err();
        assert_eq!(error.code, "E_IMPORT_CYCLE", "{error:?}");
    }

    #[test]
    fn wo03_project_epoch_is_owned_by_root_not_source_content() {
        for text in ["값 := 1. 값 보여주기.", "값 <- 1. 값 보여주기."] {
            let mut source = sample_source();
            source.files[0].utf8_text = text.to_string();
            assert_eq!(project_source_profile(&source, None).unwrap_err().code,
                "E_PROJECT_ROOT_PARSE");
            // This exercises epoch extraction only; module resolution is a separate gate.
            // D9: package version is not the source epoch; only 글판 owns it.
            source.files[1].utf8_text = "(가지=로컬.검사, 판본=\"1.0\", 글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\")]) 얽음.".to_string();
            assert_eq!(project_source_profile(&source, None).unwrap(),
                crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY);
            assert_eq!(project_source_profile(&source, Some("legacy")).unwrap_err().code,
                "E_PROJECT_SOURCE_PROFILE_CONFLICT");
        }
    }

    #[test]
    fn wo03_project_epoch_rejects_unknown_duplicate_and_nonfield_values() {
        // D9 moves these failures into the common typed root parser. Preserve
        // each negative purpose by checking its specific underlying cause.
        for (root, cause) in [
            ("(글판=\"v24\") 얽음.", "E_WORK_ROOT_SOURCE_EPOCH"),
            ("(글판=\"v25\", 글판=\"v25\") 얽음.", "E_WORK_ROOT_DUPLICATE_FIELD"),
            ("(글판=v25) 얽음.", "E_WORK_ROOT_SOURCE_EPOCH"),
            ("() 얽음.", "E_WORK_ROOT_SOURCE_EPOCH"),
            ("프로젝트 { 판본: \"v25\". }.", "E_WORK_ROOT_SURFACE"),
            ("(가지=검사, 판본=\"v25\") 얽음.", "E_WORK_ROOT_SOURCE_EPOCH"),
            ("(글판=\"v25\") 얼개.", "E_WORK_ROOT_SURFACE"),
        ] {
            let mut source = sample_source();
            source.files[1].utf8_text = root.to_string();
            let error = project_source_profile(&source, None).unwrap_err();
            assert_eq!(error.code, "E_PROJECT_ROOT_PARSE", "{root}");
            assert!(error.message.contains(cause), "{root}: {error:?}");
        }
    }

    #[test]
    fn wo03_bom_source_is_rejected_without_changing_original_offsets() {
        let text = "\u{feff}값 := 1.\n값 보여주기.\n";
        let error = mask_module_metadata_blocks(text).expect_err("RD-534 rejects BOM");
        assert_eq!(error.code, "E_SOURCE_UTF8_BOM_FORBIDDEN");
        assert_eq!(error.source_span, Some((0, 3)));
        assert_eq!(error.phase, Some("source_ingress"));
        assert_eq!(text.find('값'), Some(3));
        assert_eq!(text.as_bytes().get(..3), Some(&[0xef, 0xbb, 0xbf][..]));
    }

    #[test]
    fn wo03_bom_project_root_and_module_are_rejected_at_ingress() {
        for role in ["root", "ddn_source"] {
            let mut source = sample_source();
            let file = source
                .files
                .iter_mut()
                .find(|file| file.role == role)
                .unwrap();
            file.utf8_text.insert(0, '\u{feff}');
            let path = file.path.clone();
            let error = normalize_virtual_project_source(source).expect_err("BOM rejected");
            assert_eq!(error.code, "E_SOURCE_UTF8_BOM_FORBIDDEN");
            assert_eq!(error.path.as_deref(), Some(path.as_str()));
            assert_eq!(error.source_span, Some((0, 3)));
        }
    }

    #[test]
    fn wo03_bom_free_metadata_mask_preserves_unicode_offsets_and_newlines() {
        for newline in ["\n", "\r\n"] {
            let text = format!("드러냄 {{ 값. }}{newline}값 <- 1.{newline}");
            let masked = mask_module_metadata_blocks(&text).expect("BOM-free source");
            assert_eq!(masked.len(), text.len());
            assert_eq!(masked.find("값 <-"), text.find("값 <-"));
            assert!(masked.ends_with(&format!("값 <- 1.{newline}")));
        }
        // U+FEFF inside a string is data, not a byte-ingress BOM.
        let text = "값 <- \"\u{feff}\".";
        assert_eq!(mask_module_metadata_blocks(text).unwrap(), text);
    }

    #[test]
    fn rd203_prelink_validation_keeps_entry_path_and_exact_field_segment() {
        let entry = "앱:움직씨 := {\n사람 := (이름: \"또니\").\n나이 := 사람.나이.\n(나이: 나이) 내보임.\n}.\n";
        let source = VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: PROJECT_ROOT_FILE.to_string(),
            entry_path: "main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: PROJECT_ROOT_FILE.to_string(),
                    role: "root".to_string(),
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: entry.to_string(),
                },
            ],
        };
        let err = build_project_run_summary(source, "앱", true, false)
            .expect_err("missing field must fail before linked execution");
        assert_eq!(err.code, "E_FIELD_MISSING");
        assert_eq!(err.path.as_deref(), Some("main.ddn"));
        let span = err.source_span.expect("field span");
        assert_eq!(&entry[span.0..span.1], "나이");
        let field_start = entry.find("사람.나이").unwrap() + "사람.".len();
        assert_eq!(span, (field_start, field_start + "나이".len()));
    }

    #[test]
    fn canonicalizes_disk_crlf_without_changing_lf_or_lone_cr() {
        assert_eq!(canonicalize_disk_text("a\r\nb\r\n".to_string()), "a\nb\n");
        assert_eq!(canonicalize_disk_text("a\nb\n".to_string()), "a\nb\n");
        assert_eq!(canonicalize_disk_text("a\rb\n".to_string()), "a\rb\n");
    }

    fn sample_source() -> VirtualProjectSource {
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "\"안녕\" 보여주기.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "프로젝트 { 이름: \"샘\". }.".to_string(),
                },
            ],
        }
    }

    #[test]
    fn empty_project_current_callable_runs_through_the_shared_frontdoor() {
        let mut source = sample_source();
        source
            .files
            .iter_mut()
            .find(|file| file.path == "뿌리.ddn")
            .expect("empty-project root")
            .utf8_text = "(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\")], 시작=(모듈=앱, 정의=실행)) 얽음.".to_string();
        source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("empty-project entry")
            .utf8_text = "실행:움직씨 := {\n  값:바른수 := 0.\n  값 보여주기.\n}.\n".to_string();

        let first =
            build_project_run_summary_with_supported_profile(source.clone(), "", false, false)
                .expect("current empty-project callable runs");
        let second = build_project_run_summary_with_supported_profile(source, "", false, false)
            .expect("repeated current empty-project callable runs");
        assert_eq!(first.runtime_output_log_texts, vec!["0"]);
        assert_eq!(first.runtime_state_hash, second.runtime_state_hash);
        assert_eq!(first.summary_sha256, second.summary_sha256);
    }

    #[test]
    fn current_workbench_physics_body_runs_through_the_shared_frontdoor() {
        // D9: use the authored Workbench template, not a hidden callable wrapper.
        let source = VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\"), (이름=힘, 머리=\"lib/힘.ddn\", 원문=\"lib/힘.ddn\")], 시작=(모듈=앱, 정의=실행)) 얽음.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(힘=힘) 쓰임.\n\n실행:움직씨 := {\n초기속도x:나눔수 := 0.\n초기속도y:나눔수 := 20.\n시간간격:나눔수 := 0.1.\n중력가속도:나눔수 := 힘.중력.\n속도:나눔수 := 초기속도y - 중력가속도 * 시간간격.\n위치:나눔수 := 초기속도x + 속도 * 시간간격.\n위치 보여주기.\n속도 보여주기.\n힘.중력 보여주기.\n}.\n".to_string(),
                },
                VirtualProjectFileSource {
                    path: "lib/힘.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(중력=중력) 드러냄.\n\n중력:나눔수 := 9.8.\n".to_string(),
                },
            ],
        };

        let prepared = build_project_prepare_link(source.clone(), "", true, false)
            .expect("current Workbench physics body prepares through the shared frontdoor");
        assert_eq!(prepared.target, "실행");
        assert!(!prepared.linked_execution_source.contains("매마디:움직씨"));

        let first = build_project_run_summary_with_supported_profile(
            source.clone(),
            "",
            false,
            false,
        )
        .expect("current Workbench physics body runs");
        let second = build_project_run_summary_with_supported_profile(source, "", false, false)
            .expect("repeated current Workbench physics body runs");
        assert_eq!(first.runtime_state_hash, second.runtime_state_hash);
        assert_eq!(first.summary_sha256, second.summary_sha256);
        assert!(!first.runtime_output_log_texts.is_empty());
    }

    #[test]
    fn current_project_run_rejects_legacy_l11_before_runtime_publication() {
        let source = VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름=운동,머리=\"lib/운동.ddn\",원문=\"lib/운동.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "쓰임 { 운동: \"./lib/운동\". }\n".to_string(),
                },
                VirtualProjectFileSource {
                    path: "lib/운동.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(속도=속도) 드러냄.\n\n속도:바른수 := 7.\n".to_string(),
                },
            ],
        };

        let error = build_project_run_summary_with_supported_profile(source, "앱", false, false)
            .expect_err("legacy brace directives must fail before a run summary exists");
        assert_eq!(error.code, "E_V25_DEFINITION_MIGRATION_REQUIRED");
        assert_eq!(error.path.as_deref(), Some("app/main.ddn"));

        let comment_only = VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "앱:움직씨 := { 값:바른수 := 1. // 쓰임 { 드러냄 { 공개 { 는 주석입니다\n값 보여주기.\n}.".to_string(),
                },
            ],
        };
        let summary = build_project_run_summary_with_supported_profile(comment_only, "앱", false, false)
            .expect("comment text must not trigger a legacy L11 rejection");
        assert_eq!(summary.runtime_output_log_texts, vec!["1"]);
    }

    #[test]
    fn supported_project_run_binds_declared_host_resource_before_execution() {
        let text = "프로젝트 입력\n";
        let request = HostResourceRequest {
            schema: host_resource::HOST_RESOURCE_REQUEST_SCHEMA.to_string(),
            mode: "record".to_string(),
            resources: vec![host_resource::HostResourcePayload {
                logical_resource_id: "caption".to_string(),
                sha256: sha256_hex(text.as_bytes()),
                byte_length: text.len() as u64,
                media_type: host_resource::V1_TEXT_MEDIA_TYPE.to_string(),
                utf8_text: text.to_string(),
            }],
            transcript: None,
        };
        let summary = build_project_run_summary_with_supported_profile_and_host_resources(
            current_typed_multifile_source(),
            "앱",
            false,
            false,
            &request,
        )
        .expect("project host resource run");
        assert!(summary.host_resource_receipt.is_some());
        assert_ne!(
            summary.summary_sha256,
            build_project_run_summary_with_supported_profile(
                current_typed_multifile_source(),
                "앱",
                false,
                false
            )
            .expect("ordinary project run")
            .summary_sha256
        );

        let invalid = HostResourceRequest {
            schema: host_resource::HOST_RESOURCE_REQUEST_SCHEMA.to_string(),
            mode: "record".to_string(),
            resources: vec![host_resource::HostResourcePayload {
                logical_resource_id: "caption".to_string(),
                sha256: sha256_hex(text.as_bytes()),
                byte_length: 0,
                media_type: host_resource::V1_TEXT_MEDIA_TYPE.to_string(),
                utf8_text: text.to_string(),
            }],
            transcript: None,
        };
        let error = build_project_run_summary_with_supported_profile_and_host_resources(
            current_typed_multifile_source(),
            "앱",
            false,
            false,
            &invalid,
        )
        .expect_err("invalid declaration must stop before project execution");
        assert_eq!(error.code, "E_HOST_RESOURCE_PREFLIGHT");
    }

    fn sample_multifile_source() -> VirtualProjectSource {
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    // D9: explicit module membership and authored executable definition.
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름=운동,머리=\"lib/운동.ddn\",원문=\"lib/운동.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(운동=운동) 쓰임.\n앱:움직씨 := { 운동.속도 보여주기. }.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "lib/운동.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(속도=속도) 드러냄.\n속도:바른수 := 7.".to_string(),
                },
            ],
        }
    }

    fn current_typed_multifile_source() -> VirtualProjectSource {
        let mut source = sample_multifile_source();
        source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("current entry")
            .utf8_text = "(운동=운동) 쓰임.\n\n앱:움직씨 := { 운동.속도 보여주기. }.".to_string();
        source
            .files
            .iter_mut()
            .find(|file| file.path == "lib/운동.ddn")
            .expect("current module")
            .utf8_text = "(속도=속도) 드러냄.\n\n속도:바른수 := 7.".to_string();
        source
    }

    #[test]
    fn current_project_graph_rejects_duplicate_export_at_second_name() {
        let mut source = current_typed_multifile_source();
        let module = source.files.iter_mut().find(|file| file.path == "lib/운동.ddn").unwrap();
        let distinct = "(속도=속도, 빠르기=속도) 드러냄.\n\n속도:바른수 := 7.";
        let duplicate = "(속도=속도, 속도=속도) 드러냄.\n\n속도:바른수 := 7.";
        module.utf8_text = duplicate.to_string();
        let error = build_project_symbol_boundary(source.clone()).unwrap_err();
        let second = duplicate.find(", 속도=").unwrap() + ", ".len();
        assert_eq!(error.code, "E_EXPORT_DUPLICATE");
        assert_eq!(error.path.as_deref(), Some("lib/운동.ddn"));
        assert_eq!(error.source_span, Some((second, second + "속도".len())));

        source.files.iter_mut().find(|file| file.path == "lib/운동.ddn").unwrap()
            .utf8_text = distinct.to_string();
        assert!(build_project_symbol_boundary(source).is_ok());
    }

    fn sample_natural_iteration_multifile_source() -> VirtualProjectSource {
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름=계산,머리=\"lib/계산.ddn\",원문=\"lib/계산.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: r#"(계산=계산) 쓰임.
앱:움직씨 := {
  채비 {
    목록:(바른수)차림 := (1, 2, 3) 차림.
  }.
  목록마다 { () 계산.누적하기. }.
  (합: 합) 내보임.
}"#.to_string(),
                },
                VirtualProjectFileSource {
                    path: "lib/계산.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: r#"(누적=누적) 드러냄.
(값:바른수) 누적:움직씨 := {
  채비 { 합:바른수 := 0. }.
  합 <- 합 + 값.
}"#.to_string(),
                },
            ],
        }
    }

    #[test]
    fn natural_iteration_current_item_runs_after_multifile_linking() {
        let mut source = sample_natural_iteration_multifile_source();
        for file in &mut source.files {
            if file.path == "app/main.ddn" {
                file.utf8_text = file.utf8_text
                    .replace("목록:(바른수)차림 := (1, 2, 3) 차림.", "목록:(바른수)차림 := 차림[1, 2, 3]. 합:바른수 := 0.")
                    .replace("목록마다 { () 계산.누적하기. }.", "목록마다 { 합 <- 합 + (() 계산.누적). }.");
            } else if file.path == "lib/계산.ddn" {
                file.utf8_text = "(누적=누적) 드러냄.\n(값:바른수) 누적:바른수:셈씨 := { 누적 <- 값. }.".into();
            }
        }
        let summary = build_project_run_summary(
            source,
            "앱",
            true,
            false,
        )
        .expect("linked natural iteration run");
        assert_eq!(summary.runtime_final_row["합"], json!(6.0));
        assert_eq!(
            summary.project_observation_trace["samples"][0]["cells"][0]["value_text"],
            json!("6")
        );
        assert_eq!(
            summary.project_observation_table_projection["tables"][0]["rows"][0]["cells"][0]
                ["value_text"],
            json!("6")
        );
        assert_eq!(
            summary.runtime_engine_state["state"]["snapshot_v2"]["schema"],
            json!("ddn.wasm_state_snapshot.v2")
        );
        assert!(summary.linked_execution_source.contains("목록마다"));
        assert!(summary
            .linked_execution_canonical_ddn
            .contains("(목록):값 누적기."), "{}", summary.linked_execution_canonical_ddn);
        assert!(!summary.linked_execution_canonical_ddn.contains("목록마다"));
    }

    #[test]
    fn current_item_diagnostic_preserves_primary_code_path_and_span_at_project_boundary() {
        let mut source = sample_natural_iteration_multifile_source();
        let helper = source
            .files
            .iter_mut()
            .find(|file| file.path == "lib/계산.ddn")
            .expect("helper module");
        helper.utf8_text = helper
            .utf8_text
            .replace("(값:바른수) 누적:움직씨", "(왼:바른수, 오른:바른수) 누적:움직씨");
        let entry_text = source
            .files
            .iter()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry module")
            .utf8_text
            .clone();

        let err = build_project_prepare_link(source, "앱", true, false)
            .expect_err("ambiguous current item must fail before execution");
        assert_eq!(err.code, "E_CURRENT_ITEM_AMBIGUOUS");
        assert_eq!(err.path.as_deref(), Some("app/main.ddn"));
        assert!(
            err.source_span.is_some(),
            "source span must cross project boundary"
        );
        let (start, end) = err.source_span.expect("source span");
        assert!(entry_text[start..end].contains("계산.누적하기"));
        let wire = err.to_json_value();
        assert_eq!(wire["code"], "E_CURRENT_ITEM_AMBIGUOUS");
        assert_eq!(wire["source_path"], "app/main.ddn");
        assert!(wire["source_span"]["start"].is_u64());
        assert!(wire["source_span"]["end"].is_u64());
        assert_eq!(wire["phase"], "execution_mode_decision");
        assert_eq!(wire["cause"]["code"], "E_CURRENT_ITEM_AMBIGUOUS");
    }

    #[test]
    fn outside_iteration_required_pin_matches_shared_primary_diagnostic() {
        let mut source = sample_natural_iteration_multifile_source();
        let entry = source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry module");
        entry.utf8_text = entry
            .utf8_text
            .replace("목록마다 { () 계산.누적하기. }.", "() 계산.누적하기.");
        let entry_text = entry.utf8_text.clone();

        let err = build_project_prepare_link(source, "앱", true, false)
            .expect_err("outside-iteration required pin must fail");
        assert_eq!(err.code, "E_CALL_REQUIRED_PIN_MISSING", "{err:?}");
        assert_eq!(err.path.as_deref(), Some("app/main.ddn"));
        assert!(
            err.source_span.is_some(),
            "source span must cross project boundary"
        );
        let (start, end) = err.source_span.expect("source span");
        assert!(entry_text[start..end].contains("계산.누적하기"));
    }

    #[test]
    fn run_summary_preserves_the_same_structured_current_item_diagnostic_as_prepare_link() {
        runtime_surface::reset_run_summary_diagnostic_invocations();
        let mut source = sample_natural_iteration_multifile_source();
        let entry = source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry module");
        entry.utf8_text = entry
            .utf8_text
            .replace("목록마다 { () 계산.누적하기. }.", "() 계산.누적하기.");
        let entry_text = entry.utf8_text.clone();

        let prepare = build_project_prepare_link(source.clone(), "앱", true, false)
            .expect_err("prepare/link must reject outside-iteration current item");
        let run = build_project_run_summary(source, "앱", true, false)
            .expect_err("run-summary must reject outside-iteration current item");

        assert_eq!(run.code, prepare.code);
        assert_eq!(run.message, prepare.message);
        assert_eq!(run.path, prepare.path);
        assert_eq!(run.source_span, prepare.source_span);
        assert_eq!(run.phase, prepare.phase);
        assert_eq!(run.cause, prepare.cause);
        assert_eq!(run.code, "E_CALL_REQUIRED_PIN_MISSING");
        let (start, end) = run.source_span.expect("run-summary source span");
        assert!(entry_text[start..end].contains("계산.누적하기"));

        let wire = run.to_json_value();
        assert_eq!(wire["code"], "E_CALL_REQUIRED_PIN_MISSING");
        assert_eq!(wire["source_path"], "app/main.ddn");
        assert_eq!(wire["phase"], "execution_mode_decision");
        assert_eq!(wire["cause"]["code"], "E_CALL_REQUIRED_PIN_MISSING");
        assert!(wire["source_span"]["start"].is_u64());
        assert!(wire["source_span"]["end"].is_u64());
        assert_eq!(
            runtime_surface::run_summary_diagnostic_invocations(),
            1,
            "a failed project run must not retry through another runtime"
        );
    }

    #[test]
    fn run_summary_preserves_ambiguous_current_item_diagnostic_and_is_deterministic() {
        let mut source = sample_natural_iteration_multifile_source();
        let helper = source
            .files
            .iter_mut()
            .find(|file| file.path == "lib/계산.ddn")
            .expect("helper module");
        helper.utf8_text = helper
            .utf8_text
            .replace("(값:바른수) 누적:움직씨", "(왼:바른수, 오른:바른수) 누적:움직씨");

        let prepare = build_project_prepare_link(source.clone(), "앱", true, false)
            .expect_err("prepare/link must reject ambiguous current item");
        let first = build_project_run_summary(source.clone(), "앱", true, false)
            .expect_err("run-summary must reject ambiguous current item");
        let second = build_project_run_summary(source, "앱", true, false)
            .expect_err("repeated run-summary must reject without fallback");

        assert_eq!(first.code, "E_CURRENT_ITEM_AMBIGUOUS");
        assert_eq!(first.code, prepare.code);
        assert_eq!(first.path, prepare.path);
        assert_eq!(first.source_span, prepare.source_span);
        assert_eq!(first.phase, prepare.phase);
        assert_eq!(first.cause, prepare.cause);
        assert_eq!(first.to_json_value(), second.to_json_value());
        assert_eq!(
            first.to_json_value()["cause"]["code"],
            "E_CURRENT_ITEM_AMBIGUOUS"
        );
    }

    fn sample_bounded_model_source() -> VirtualProjectSource {
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "프로젝트 { 이름: \"정확한 관계 모형\". 첫글: \"./app/main.ddn\". 목표 { 앱: \"./app/main.ddn\". } }.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: crate::self_contained_test_sources::EXACT_ACYCLIC_MODEL.to_string(),
                },
            ],
        }
    }

    #[test]
    #[cfg(feature = "beta-project-features")]
    fn prepares_bounded_model_project_without_legacy_preprocess() {
        let prepared = build_project_prepare_link(sample_bounded_model_source(), "앱", true, false)
            .expect("typed model project prepare/link");
        assert_eq!(
            prepared.runtime_execution_envelope["backend_descriptor"]["backend_id"],
            crate::model_runtime::MODEL_BACKEND_ID
        );
        assert_eq!(
            prepared.runtime_execution_envelope["execution_mode_decision"]["mode"],
            "oneshot"
        );
        assert!(prepared.linked_execution_source.contains("검산 := 모형"));
        assert!(prepared.symbol_boundary.imports.is_empty());
        assert!(prepared.symbol_boundary.exports.is_empty());
    }

    fn sample_sealed_dataset_project() -> VirtualProjectSource {
        use crate::sealed_domain_dataset::{
            canonical_sealed_domain_dataset_json, seal_domain_dataset, DatasetCell, DatasetColumn,
            DatasetDtype, DatasetPayload, DatasetRow, DatasetScalar, DatasetSource,
            SealedDomainDataset, SEALED_DOMAIN_DATASET_SCHEMA,
        };

        let payload = "month,expense\n1,700\n2,\n";
        let dataset = seal_domain_dataset(
            SealedDomainDataset {
                schema: SEALED_DOMAIN_DATASET_SCHEMA.to_string(),
                artifact_id: "fixture.project-runtime".to_string(),
                artifact_version: "v1".to_string(),
                source: DatasetSource::ExternalSnapshot {
                    provider: "W1 fixture provider".to_string(),
                    title: "project runtime fixture".to_string(),
                    canonical_uri: "https://example.invalid/ddn/project-runtime".to_string(),
                    published_or_version: "fixture-v1".to_string(),
                    retrieved_at: "2026-07-27".to_string(),
                    license_id: "LicenseRef-W1-fixture".to_string(),
                    attribution: "W1 project runtime fixture".to_string(),
                },
                payload: DatasetPayload {
                    object_ref: "datasets/project-runtime/payload.csv".to_string(),
                    media_type: "text/csv".to_string(),
                    byte_length: 0,
                    sha256: String::new(),
                },
                ordered_columns: vec![
                    DatasetColumn {
                        name: "월".to_string(),
                        dtype: DatasetDtype::String,
                        unit: None,
                        source_locator: "csv:column:1".to_string(),
                    },
                    DatasetColumn {
                        name: "지출".to_string(),
                        dtype: DatasetDtype::Integer,
                        unit: Some("원".to_string()),
                        source_locator: "csv:column:2".to_string(),
                    },
                ],
                ordered_rows: vec![DatasetRow {
                    source_ordinal: 0,
                    cells: vec![
                        DatasetCell::Present {
                            value: DatasetScalar::String {
                                value: "1월".to_string(),
                            },
                        },
                        DatasetCell::Present {
                            value: DatasetScalar::Integer { value: 700 },
                        },
                    ],
                }],
                content_sha256: String::new(),
                schema_sha256: String::new(),
            },
            payload.as_bytes(),
        )
        .expect("seal project dataset");
        let envelope = canonical_sealed_domain_dataset_json(&dataset).expect("canonical envelope");
        let bundle_id = "ddn.w1.project-runtime";
        let envelope_path = "datasets/project-runtime/envelope.json";
        let payload_path = "datasets/project-runtime/payload.csv";
        let envelope_handle =
            ddonirang_core::asset_handle_from_bundle_path(bundle_id, envelope_path).raw();
        let payload_handle =
            ddonirang_core::asset_handle_from_bundle_path(bundle_id, payload_path).raw();
        let manifest = serde_json::to_string(&json!({
            "version": "v0",
            "bundle_id": bundle_id,
            "hash_algo": "blake3",
            "entries": [
                {
                    "path": envelope_path,
                    "handle": format!("0x{envelope_handle:016x}"),
                    "hash": blake3::hash(envelope.as_bytes()).to_hex().to_string(),
                    "size": envelope.len(),
                    "mime": "application/vnd.ddn.sealed-domain-dataset+json"
                },
                {
                    "path": payload_path,
                    "handle": format!("0x{payload_handle:016x}"),
                    "hash": blake3::hash(payload.as_bytes()).to_hex().to_string(),
                    "size": payload.len(),
                    "mime": "text/csv"
                }
            ]
        }))
        .expect("asset manifest");
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "프로젝트 { 이름: \"봉인 자료\". 첫글: \"./app/main.ddn\". 목표 { 앱: \"./app/main.ddn\". } }.".to_string(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: r#"
매틱:움직씨 = {
  자료값 <- (@"datasets/project-runtime/envelope.json") 자료.열기.
  첫행 <- (자료값.행, 0) 차림.값.
  첫셀 <- (첫행.cells, 0) 차림.값.
  (월: 첫셀.value.value) 내보임.
}
"#
                    .to_string(),
                },
                VirtualProjectFileSource {
                    path: "ddn.asset.json".to_string(),
                    role: "asset_manifest".to_string(),
                    utf8_text: manifest,
                },
                VirtualProjectFileSource {
                    path: envelope_path.to_string(),
                    role: "sealed_dataset_envelope".to_string(),
                    utf8_text: envelope,
                },
                VirtualProjectFileSource {
                    path: payload_path.to_string(),
                    role: "dataset_payload".to_string(),
                    utf8_text: payload.to_string(),
                },
            ],
        }
    }

    fn sample_boim_multifile_source() -> VirtualProjectSource {
        VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.to_string(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.to_string()),
            package_hash: None,
            root_path: "뿌리.ddn".to_string(),
            entry_path: "app/main.ddn".to_string(),
            files: vec![
                VirtualProjectFileSource {
                    path: "뿌리.ddn".to_string(),
                    role: "root".to_string(),
                    utf8_text: "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름=도움,머리=\"lib/도움.ddn\",원문=\"lib/도움.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".into(),
                },
                VirtualProjectFileSource {
                    path: "app/main.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(도움=도움) 쓰임.\n시간 := 0.\n각도 := 도움.시작값.\n앱:움직씨 := {\n(매마디)마다 {\n시간 <- 시간 + 1.\n각도 <- 각도 + 도움.증가값.\n(경과: 시간 * 1@s, 각도: 각도 * 1@rad, 증가량: 도움.증가값) 내보임.\n}.\n}.".into(),
                },
                VirtualProjectFileSource {
                    path: "lib/도움.ddn".to_string(),
                    role: "ddn_source".to_string(),
                    utf8_text: "(시작값=시작값, 증가값=증가값) 드러냄.\n시작값 := 20.\n증가값 := 3.".into(),
                },
            ],
        }
    }

    #[test]
    fn normalizes_paths_and_hashes_deterministically() {
        let first = normalize_virtual_project_source(sample_source()).expect("normalize");
        let second = normalize_virtual_project_source(sample_source()).expect("normalize");
        assert_eq!(
            first.canonical_manifest_sha256,
            second.canonical_manifest_sha256
        );
        assert_eq!(first.files[0].path, "app/main.ddn");
    }

    #[test]
    fn accepts_current_portable_package_hash_without_using_it_as_execution_identity() {
        let baseline =
            normalize_virtual_project_source(sample_source()).expect("baseline project source");
        let mut portable = sample_source();
        portable.package_hash = Some(String::new());
        let reopened =
            normalize_virtual_project_source(portable).expect("current portable project source");
        assert_eq!(
            reopened.canonical_manifest_sha256,
            baseline.canonical_manifest_sha256
        );
    }

    #[test]
    #[cfg(feature = "beta-project-features")]
    fn accepts_only_the_sealed_dataset_portable_file_roles_added_by_w1() {
        let mut source = sample_source();
        source.files.extend([
            VirtualProjectFileSource {
                path: "ddn.asset.json".to_string(),
                role: "asset_manifest".to_string(),
                utf8_text: "{}".to_string(),
            },
            VirtualProjectFileSource {
                path: "datasets/economy/envelope.json".to_string(),
                role: "sealed_dataset_envelope".to_string(),
                utf8_text: "{}".to_string(),
            },
            VirtualProjectFileSource {
                path: "datasets/economy/payload.csv".to_string(),
                role: "dataset_payload".to_string(),
                utf8_text: "month,expense\n1,700\n".to_string(),
            },
            VirtualProjectFileSource {
                path: "datasets/economy/recipe.json".to_string(),
                role: "transform_recipe".to_string(),
                utf8_text: "{}".to_string(),
            },
        ]);
        let normalized =
            normalize_virtual_project_source(source.clone()).expect("sealed portable roles");
        assert!(normalized
            .files
            .iter()
            .any(|file| file.role == "asset_manifest"));
        assert!(normalized
            .files
            .iter()
            .any(|file| file.role == "sealed_dataset_envelope"));
        assert!(normalized
            .files
            .iter()
            .any(|file| file.role == "dataset_payload"));
        assert!(normalized
            .files
            .iter()
            .any(|file| file.role == "transform_recipe"));

        source.files.push(VirtualProjectFileSource {
            path: "datasets/economy/compat.json".to_string(),
            role: "dataset_compat_fallback".to_string(),
            utf8_text: "{}".to_string(),
        });
        let err = normalize_virtual_project_source(source).expect_err("unknown role must fail");
        assert_eq!(err.code, "E_PROJECT_FILE_ROLE");
    }

    #[test]
    #[cfg(feature = "beta-project-features")]
    fn project_normalize_validates_domain_evidence_role_against_dataset_rows_and_columns() {
        use crate::domain_evidence_manifest::{
            seal_domain_evidence_manifest, DomainEvidenceManifest,
        };

        let mut source = sample_sealed_dataset_project();
        let envelope = source
            .files
            .iter()
            .find(|file| file.role == "sealed_dataset_envelope")
            .expect("dataset envelope");
        let dataset: SealedDomainDataset =
            serde_json::from_str(&envelope.utf8_text).expect("dataset");
        let evidence_context = vec![EvidenceDatasetTarget {
            dataset_content_sha256: dataset.content_sha256.clone(),
            project_revision_ref: None,
            column_names: dataset
                .ordered_columns
                .iter()
                .map(|column| column.name.clone())
                .collect(),
            rows: dataset
                .ordered_rows
                .iter()
                .map(|row| EvidenceDatasetRowTarget {
                    source_ordinal: row.source_ordinal,
                    cell_statuses: row
                        .cells
                        .iter()
                        .map(|_| EvidenceCellStatus::Present)
                        .collect(),
                })
                .collect(),
        }];
        let zero_hash = "0".repeat(64);
        let manifest = json!({
            "schema": "ddn.domain_evidence_manifest.v1",
            "subject": {
                "dataset_content_sha256": dataset.content_sha256,
                "project_revision_ref": "revision:project-normalize"
            },
            "sources": [
                {
                    "source_ref": "source:budget",
                    "title": "예산 원자료",
                    "provider": "W1 fixture provider",
                    "canonical_identifier": "https://example.invalid/ddn/budget-source",
                    "published_or_version": "fixture-v1",
                    "retrieved_at": "2026-07-28",
                    "rights": {
                        "license_id": "LicenseRef-W1-fixture",
                        "holder": "W1 fixture holder",
                        "reuse_mode": "reference"
                    },
                    "payload_mode": "reference"
                }
            ],
            "claims": [
                {
                    "target": {
                        "dataset_content_sha256": dataset.content_sha256,
                        "row_source_ordinal": 0,
                        "column_name": "지출"
                    },
                    "relation": "direct_source",
                    "source_ref": "source:budget",
                    "source_locator": "csv:row:1:column:2"
                }
            ],
            "activities": [],
            "hashes": {
                "evidence_manifest_sha256": zero_hash,
                "content_binding_sha256": zero_hash
            }
        });
        let typed_manifest: DomainEvidenceManifest =
            serde_json::from_value(manifest).expect("typed evidence manifest");
        let sealed_manifest = seal_domain_evidence_manifest(typed_manifest, &evidence_context)
            .expect("seal evidence");
        source.files.push(VirtualProjectFileSource {
            path: "evidence/budget.manifest.json".to_string(),
            role: "domain_evidence_manifest".to_string(),
            utf8_text: serde_json::to_string(&sealed_manifest).expect("manifest"),
        });

        let normalized =
            normalize_virtual_project_source(source.clone()).expect("valid evidence project");
        assert!(normalized
            .files
            .iter()
            .any(|file| file.role == "domain_evidence_manifest"));
        let prepared =
            build_project_prepare_link(source.clone(), "앱", true, true).expect("prepare evidence");
        assert_eq!(prepared.domain_evidence_manifests.len(), 1);
        assert_eq!(
            prepared.runtime_execution_envelope["domain_evidence_manifests"][0]
                ["content_binding_sha256"],
            prepared.domain_evidence_manifests[0].content_binding_sha256
        );
        let run =
            build_project_run_summary(source.clone(), "앱", true, true).expect("run evidence");
        assert_eq!(
            run.domain_evidence_manifests,
            prepared.domain_evidence_manifests
        );
        assert_eq!(
            run.execution_preparation["domain_evidence_manifests"][0]["evidence_manifest_sha256"],
            prepared.domain_evidence_manifests[0].evidence_manifest_sha256
        );

        let mut evidence_changed = source.clone();
        let changed_file = evidence_changed
            .files
            .iter_mut()
            .find(|file| file.role == "domain_evidence_manifest")
            .expect("changed evidence file");
        let mut changed_manifest: DomainEvidenceManifest =
            serde_json::from_str(&changed_file.utf8_text).expect("changed manifest");
        changed_manifest.claims[0].note = Some("evidence-only revision".to_string());
        changed_manifest =
            seal_domain_evidence_manifest(changed_manifest, &evidence_context).expect("reseal");
        changed_file.utf8_text =
            serde_json::to_string(&changed_manifest).expect("changed manifest JSON");
        let changed_prepared =
            build_project_prepare_link(evidence_changed.clone(), "앱", true, true)
                .expect("changed prepare");
        let changed_run =
            build_project_run_summary(evidence_changed, "앱", true, true).expect("changed run");
        assert_ne!(
            changed_prepared.domain_evidence_manifests[0].evidence_manifest_sha256,
            prepared.domain_evidence_manifests[0].evidence_manifest_sha256
        );
        assert_ne!(
            changed_prepared.domain_evidence_manifests[0].content_binding_sha256,
            prepared.domain_evidence_manifests[0].content_binding_sha256
        );
        assert_ne!(
            changed_prepared.project_graph.project_graph_sha256,
            prepared.project_graph.project_graph_sha256
        );
        assert_ne!(
            changed_prepared.prepare_link_sha256,
            prepared.prepare_link_sha256
        );
        assert_ne!(changed_run.summary_sha256, run.summary_sha256);
        assert_eq!(changed_run.runtime_state_hash, run.runtime_state_hash);
        assert_eq!(changed_run.bounded_state_sha256, run.bounded_state_sha256);

        let evidence_file = source
            .files
            .iter_mut()
            .find(|file| file.role == "domain_evidence_manifest")
            .expect("evidence file");
        let mut invalid: JsonValue =
            serde_json::from_str(&evidence_file.utf8_text).expect("manifest value");
        invalid["claims"][0]["target"]["row_source_ordinal"] = json!(999);
        evidence_file.utf8_text = serde_json::to_string(&invalid).expect("invalid manifest");
        let error =
            normalize_virtual_project_source(source).expect_err("missing row must fail product");
        assert_eq!(error.code, "E_EVIDENCE_ROW_NOT_FOUND");
        assert_eq!(error.path.as_deref(), Some("evidence/budget.manifest.json"));
    }

    #[test]
    fn prepare_link_returns_linked_source_without_runtime_summary() {
        let prepared = build_project_prepare_link(sample_multifile_source(), "앱", true, true)
            .expect("prepare/link");
        assert_eq!(prepared.schema, "ddn.local_project.prepare_link.v1");
        assert_eq!(prepared.frontdoor, "wasm_project_prepare_link_json");
        assert_eq!(prepared.target_path, "app/main.ddn");
        // The exported name is now an authored D9 Definition, not a legacy binding.
        assert!(prepared.linked_execution_source.contains("속도:바른수 := 7."));
        assert!(prepared.linked_execution_source.contains("속도 보여주기."));
        assert!(!prepared.linked_execution_source_sha256.is_empty());
        assert!(prepared.symbol_boundary.output_rows.is_empty());
        assert!(prepared.state_hash_formula_change == false);
        assert!(!prepared.prepare_link_sha256.is_empty());
        assert_eq!(
            prepared.runtime_execution_envelope["execution_mode_decision"]["mode"],
            "oneshot"
        );
        assert_eq!(
            prepared.runtime_execution_envelope["execution_mode_decision"]["authority"],
            "parsed_program"
        );
    }

    #[test]
    fn authored_preparation_single_graph_keeps_metadata_maps_and_diagnostics() {
        let source=sample_multifile_source();
        let graph=build_project_graph(source.clone()).unwrap();
        let linked=build_linked_project_with_options(source.clone(),None,false,None).unwrap();
        let prepared=prepare_authored_execution(source.clone()).unwrap();
        assert_eq!(prepared.source,linked.execution_source);
        assert_eq!(prepared.target_path,graph.entry_path);
        assert_eq!(prepared.start_definition,graph.start_definition);
        let mut imports=BTreeSet::new();
        for symbol in &linked.symbol_boundary.resolved_symbols {
            for import in &linked.symbol_boundary.imports {
                if import.alias==symbol.alias && import.resolved_path==symbol.module_path {
                    imports.insert((import.importer_path.clone(),symbol.module_path.clone(),symbol.internal_name.clone()));
                }
            }
        }
        assert_eq!(prepared.imported_definitions,imports);
        for segment in &linked.execution_source_map {
            if segment.generated_start==segment.generated_end {continue;}
            let expected=Span::new(segment.source_boundaries[0],*segment.source_boundaries.last().unwrap());
            assert_eq!(prepared.original_span(Span::new(segment.generated_start,segment.generated_end)).unwrap(),
                (segment.source_path.clone(),expected));
        }
        for fault in 0..3 {
            let mut invalid=source.clone();
            match fault {
                0=>{let root=invalid.root_path.clone();invalid.files.retain(|file|file.path!=root);}
                1=>{invalid.files.push(invalid.files[0].clone());}
                _=>{invalid.files.iter_mut().find(|file|file.path=="app/main.ddn").unwrap()
                    .utf8_text="앱:움직씨 := { (".into();}
            }
            // Exact former two-pass path, not a source rewrite or new parser.
            let former=build_project_graph(invalid.clone()).and_then(|_|
                build_linked_project_with_options(invalid.clone(),None,false,None)).unwrap_err();
            let current=prepare_authored_execution(invalid).unwrap_err();
            assert_eq!(current.to_string(),former.to_string());
            assert_eq!(current.path,former.path);
            assert_eq!(current.source_span,former.source_span);
            assert_eq!(current.phase,former.phase);
            assert_eq!(current.offending_field,former.offending_field);
            assert_eq!(current.expected,former.expected);
            assert_eq!(current.actual,former.actual);
        }
    }

    #[test]
    fn module_sum_schema_is_a_definition_not_top_level_execution() {
        let mut source = sample_multifile_source();
        let main = source.files.iter_mut().find(|file| file.path == "app/main.ddn").unwrap();
        main.utf8_text = "선택:고름씨 := { $수(내용:바른수). }. 앱:움직씨 := { 자료 := 선택.$수(내용=4). 자료에 따라 { 선택.$수(내용)이면 { 내용 보여주기. }. }. }.".into();
        let summary = build_project_run_summary(source.clone(), "앱", false, false).unwrap();
        assert_eq!(summary.runtime_output_log_texts, vec!["4"]);
        let main = source.files.iter_mut().find(|file| file.path == "app/main.ddn").unwrap();
        main.utf8_text.push_str(" 선택:고름씨 := { $다른값. }.");
        // Same-file duplicate schemas are rejected by the existing parser
        // before the linker's cross-file namespace check is reached.
        assert_eq!(prepare_authored_execution(source).unwrap_err().code, "E_PROJECT_MODULE_PARSE");
    }

    #[test]
    fn module_sum_schema_does_not_allow_ordinary_top_level_execution() {
        let mut source = sample_multifile_source();
        let main = source.files.iter_mut().find(|file| file.path == "app/main.ddn").unwrap();
        main.utf8_text = "선택:고름씨 := { $수(내용:수). }. 4 보여주기. 앱:움직씨 := {}.".into();
        assert_eq!(prepare_authored_execution(source).unwrap_err().code, "E_PROJECT_TOP_LEVEL_EXECUTION");
    }

    #[test]
    #[cfg(feature = "beta-project-features")]
    fn prepare_link_and_project_run_bind_verified_dataset_identity_to_execution() {
        let source = sample_sealed_dataset_project();
        let symbols =
            build_project_symbol_boundary(source.clone()).expect("asset-aware symbol boundary");
        assert!(!symbols.symbol_boundary_sha256.is_empty());
        let prepared =
            build_project_prepare_link(source.clone(), "앱", true, false).expect("prepare dataset");
        assert_eq!(prepared.sealed_dataset_assets.len(), 1);
        let identity = &prepared.sealed_dataset_assets[0];
        assert_eq!(identity.artifact_id, "fixture.project-runtime");
        assert!(!identity.asset_manifest_sha256.is_empty());
        assert!(!identity.envelope_sha256.is_empty());
        assert!(!identity.payload_sha256.is_empty());
        assert_eq!(
            serde_json::to_value(&identity.source).expect("dataset source identity"),
            json!({
                "kind": "external_snapshot",
                "provider": "W1 fixture provider",
                "title": "project runtime fixture",
                "canonical_uri": "https://example.invalid/ddn/project-runtime",
                "published_or_version": "fixture-v1",
                "retrieved_at": "2026-07-27",
                "license_id": "LicenseRef-W1-fixture",
                "attribution": "W1 project runtime fixture"
            })
        );
        assert_eq!(
            prepared.runtime_execution_envelope["sealed_dataset_assets"][0]["content_sha256"],
            identity.content_sha256
        );

        let summary =
            build_project_run_summary(source.clone(), "앱", true, false).expect("run dataset");
        assert_eq!(
            summary.sealed_dataset_assets,
            prepared.sealed_dataset_assets
        );
        assert_eq!(
            summary.project_observation_trace["samples"][0]["cells"][0]["value_text"],
            "1월"
        );
        assert_eq!(
            summary.runtime_execution_envelope["sealed_dataset_assets"][0]["payload_sha256"],
            identity.payload_sha256
        );
        assert!(summary.runtime_state_hash.starts_with("blake3:"));

        let mut tampered = source;
        tampered
            .files
            .iter_mut()
            .find(|file| file.path == "datasets/project-runtime/payload.csv")
            .expect("payload")
            .utf8_text
            .push('x');
        let error = build_project_prepare_link(tampered, "앱", true, false).unwrap_err();
        assert_eq!(error.code, "E_PROJECT_ASSET_REGISTRY");
        assert!(error.message.contains("RESOURCE_HASH_MISMATCH"));
    }

    #[test]
    fn linked_multifile_tick_hook_uses_parsed_live_execution_mode() {
        let mut source = sample_multifile_source();
        let entry = source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry file");
        entry.utf8_text =
            "(운동=운동) 쓰임.\n앱:움직씨 := { (매마디)마다 {\n  운동.속도 보여주기.\n}. }.".to_string();
        let prepared = build_project_prepare_link(source, "앱", true, true).expect("prepare/link");
        assert_eq!(
            prepared.runtime_execution_envelope["execution_mode_decision"]["mode"],
            "live"
        );
        assert_eq!(
            prepared.runtime_execution_envelope["execution_mode_decision"]["live_hook_count"],
            1
        );
    }

    #[test]
    fn linked_multifile_boim_preserves_alias_meaning_and_successor_trace() {
        let source = sample_boim_multifile_source();
        let raw_entry = source
            .files
            .iter()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry file")
            .utf8_text
            .clone();
        let raw_error =
            runtime_surface::run_summary_from_source(&raw_entry, "app/main.ddn", Some(1))
                .expect_err("raw entry must not bypass the project linker");
        assert!(
            raw_error.contains("E_RUNTIME_UNSUPPORTED_STMT")
                || raw_error.contains("E_RUNTIME_VAR")
                || raw_error.contains("파싱 실패"),
            "unexpected raw-entry refusal: {raw_error}"
        );

        let prepared =
            build_project_prepare_link(source.clone(), "앱", true, false).expect("prepare/link");
        assert_eq!(prepared.target_path, "app/main.ddn");
        assert_eq!(
            prepared.runtime_execution_envelope["execution_mode_decision"]["mode"],
            "live"
        );
        assert!(prepared.linked_execution_source.contains("시작값 := 20."));
        assert!(prepared.linked_execution_source.contains("증가값 := 3."));
        assert!(
            prepared.linked_execution_source.contains("증가량: 증가값"),
            "{}",
            prepared.linked_execution_source
        );
        assert!(prepared.linked_execution_source.contains(") 내보임."));
        assert!(!prepared.linked_execution_source.contains("도움.증가값"));

        let summary =
            build_project_run_summary(source, "앱", true, false).expect("linked project run");
        assert_eq!(
            summary.project_observation_trace["schema"],
            "ddn.public_observation_trace.v1"
        );
        assert!(summary
            .project_observation_trace_hash
            .starts_with("sha256:"));
        assert_eq!(
            summary.project_observation_trace["columns"]
                .as_array()
                .expect("columns")
                .iter()
                .map(|column| column["identity"]["name"].as_str().unwrap_or_default())
                .collect::<Vec<_>>(),
            vec!["경과", "각도", "증가량"]
        );
        assert_eq!(
            summary.project_observation_trace["samples"][0]["cells"]
                .as_array()
                .expect("cells")
                .iter()
                .map(|cell| cell["value_text"].as_str().unwrap_or_default())
                .collect::<Vec<_>>(),
            vec!["1@s", "23@rad", "3"]
        );
        assert_eq!(summary.output_rows.len(), 1);
        assert_eq!(summary.runtime_output_log_texts, Vec::<String>::new());
        assert_eq!(
            summary.work_cost_receipt.counters.sealed_input_bytes,
            summary.linked_execution_source.len() as u64
        );
        assert_eq!(
            summary.work_cost_receipt.counters.result_artifact_bytes,
            serde_json::to_vec(&summary)
                .expect("project summary bytes")
                .len() as u64
        );
        assert!(summary.work_cost_receipt.slice_limits_enforced);
        assert!(!summary.work_cost_receipt.rd206_resource_capability);
        assert_eq!(
            summary.output_rows[0]["cells"]
                .as_array()
                .expect("output cells")
                .iter()
                .map(|cell| cell["identity"]["name"].as_str().unwrap_or_default())
                .collect::<Vec<_>>(),
            vec!["경과", "각도", "증가량"]
        );
    }

    #[test]
    fn rename_edit_plan_updates_only_structural_references() {
        let mut source = sample_multifile_source();
        let main = source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .unwrap();
        main.utf8_text =
            "(운동=운동) 쓰임.\n앱:움직씨 := { \"./lib/운동\" 보여주기. }.\n# ./lib/운동은 설명 문자열"
                .to_string();
        let before_hash = virtual_project_source_sha256(&source).expect("hash");
        let plan = build_project_edit_plan(ProjectEditPlanRequest {
            schema: PROJECT_EDIT_PLAN_SCHEMA.to_string(),
            source,
            operation: ProjectEditOperation::RenameFile {
                from_path: "lib/운동.ddn".to_string(),
                to_path: "lib/힘.ddn".to_string(),
            },
            expected_source_sha256: before_hash.clone(),
        })
        .expect("rename plan");
        assert_eq!(plan.before_source_sha256, before_hash);
        assert!(plan.atomic_apply);
        assert!(plan.lock_stale);
        assert!(plan
            .project_source
            .files
            .iter()
            .any(|file| file.path == "lib/힘.ddn"));
        let main = plan
            .project_source
            .files
            .iter()
            .find(|file| file.path == "app/main.ddn")
            .unwrap();
        assert!(main.utf8_text.contains("(운동=운동) 쓰임."));
        assert!(main.utf8_text.contains("\"./lib/운동\" 보여주기."));
        assert!(main.utf8_text.contains("# ./lib/운동은 설명 문자열"));
        let root = plan
            .project_source
            .files
            .iter()
            .find(|file| file.path == PROJECT_ROOT_FILE)
            .unwrap();
        assert!(root.utf8_text.contains("머리=\"lib/힘.ddn\""));
        assert!(root.utf8_text.contains("원문=\"lib/힘.ddn\""));
        assert!(!root.utf8_text.contains("lib/운동.ddn"));
    }

    #[test]
    fn rename_edit_plan_rejects_stale_hash_without_change() {
        let source = sample_multifile_source();
        let original = serde_json::to_string(&source).unwrap();
        let error = build_project_edit_plan(ProjectEditPlanRequest {
            schema: PROJECT_EDIT_PLAN_SCHEMA.to_string(),
            source: source.clone(),
            operation: ProjectEditOperation::RenameFile {
                from_path: "lib/운동.ddn".to_string(),
                to_path: "lib/힘.ddn".to_string(),
            },
            expected_source_sha256: "stale".to_string(),
        })
        .unwrap_err();
        assert_eq!(error.code, "E_PROJECT_EDIT_SOURCE_CONFLICT");
        assert_eq!(serde_json::to_string(&source).unwrap(), original);
    }

    #[test]
    fn rename_edit_plan_rejects_root_and_duplicate_target() {
        let source = sample_multifile_source();
        let hash = virtual_project_source_sha256(&source).unwrap();
        let root_error = build_project_edit_plan(ProjectEditPlanRequest {
            schema: PROJECT_EDIT_PLAN_SCHEMA.to_string(),
            source: source.clone(),
            operation: ProjectEditOperation::RenameFile {
                from_path: PROJECT_ROOT_FILE.to_string(),
                to_path: "root.ddn".to_string(),
            },
            expected_source_sha256: hash.clone(),
        })
        .unwrap_err();
        assert_eq!(root_error.code, "E_PROJECT_ROOT_RENAME_FORBIDDEN");
        let duplicate_error = build_project_edit_plan(ProjectEditPlanRequest {
            schema: PROJECT_EDIT_PLAN_SCHEMA.to_string(),
            source,
            operation: ProjectEditOperation::RenameFile {
                from_path: "lib/운동.ddn".to_string(),
                to_path: "app/main.ddn".to_string(),
            },
            expected_source_sha256: hash,
        })
        .unwrap_err();
        assert_eq!(duplicate_error.code, "E_PROJECT_PATH_DUPLICATE");
    }

    fn edit_request(
        source: VirtualProjectSource,
        operation: ProjectEditOperation,
    ) -> ProjectEditPlanRequest {
        let expected_source_sha256 = virtual_project_source_sha256(&source).unwrap();
        ProjectEditPlanRequest {
            schema: PROJECT_EDIT_PLAN_SCHEMA.to_string(),
            source,
            operation,
            expected_source_sha256,
        }
    }

    #[test]
    fn structural_module_add_rejects_duplicate_names_injection_and_root_escape() {
        for (path, name) in [
            ("lib/새.ddn", "앱"),
            ("lib/새.ddn", "\"새\""),
            ("lib/새.ddn", "새, 머리=\"lib/새.ddn\""),
        ] {
            let source = sample_multifile_source();
            let before = virtual_project_source_sha256(&source).unwrap();
            assert!(build_project_edit_plan(edit_request(source.clone(),
                ProjectEditOperation::AddModule { path: path.into(), module_name: name.into() })).is_err());
            assert_eq!(virtual_project_source_sha256(&source).unwrap(), before);
        }
        let mut source = sample_multifile_source();
        source.root_path = "work/뿌리.ddn".into();
        source.entry_path = "work/app/main.ddn".into();
        for file in &mut source.files { file.path = format!("work/{}", file.path); }
        let error = build_project_edit_plan(edit_request(source,
            ProjectEditOperation::AddModule { path: "outside.ddn".into(), module_name: "밖".into() }))
            .expect_err("cannot add a module outside the root directory");
        assert_eq!(error.code, "E_PROJECT_PATH_ESCAPE");
    }

    #[test]
    fn both_source_extensions_share_file_edits_and_folder_sources() {
        for ext in ["ddn", "또니"] {
            let file = |path: String, role: &str, text: String| VirtualProjectFileSource {
                path, role: role.into(), utf8_text: text,
            };
            let source = VirtualProjectSource {
                schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.into(), kind: Some(LOCAL_PROJECT_TREE_KIND.into()),
                package_hash: None, root_path: format!("뿌리.{ext}"), entry_path: format!("앱.{ext}"),
                files: vec![
                    file(format!("뿌리.{ext}"), "root", format!("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"앱.{ext}\",원문=\"앱.{ext}\"),(이름=ㄴ,머리=\"ㄴ/머리.{ext}\",원문=\"ㄴ\")], 시작=(모듈=앱,정의=실행)) 얽음.")),
                    file(format!("앱.{ext}"), "ddn_source", "(ㄴ=ㄴ) 쓰임.\n실행:움직씨 := { ((5) ㄴ.두배) 보여주기. }.".into()),
                    file(format!("ㄴ/머리.{ext}"), "ddn_source", "(두배=두배) 드러냄.\n(물:바른수) 두배:바른수:셈씨 := { 두배 <- 물 * 2. }.".into()),
                ],
            };
            let folder = std::env::temp_dir().join(format!("ddn-ext-{ext}-{}-{}", std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            std::fs::create_dir_all(folder.join("ㄴ")).unwrap();
            for row in &source.files { std::fs::write(folder.join(&row.path), &row.utf8_text).unwrap(); }
            let disk = build_virtual_project_source_from_disk(&folder, Some(&folder.join(&source.root_path)));
            std::fs::remove_dir_all(&folder).unwrap();
            let disk = disk.unwrap_or_else(|error| panic!("{ext}: {error:?}"));
            assert!(disk.files.iter().any(|row| row.path == format!("ㄴ/머리.{ext}")), "{ext}");

            let renamed = build_project_edit_plan(edit_request(source.clone(), ProjectEditOperation::RenameFile {
                from_path: format!("앱.{ext}"), to_path: format!("새/앱.{ext}"),
            })).unwrap_or_else(|error| panic!("{ext}: {error:?}"));
            assert!(renamed.project_source.files[0].utf8_text.contains(&format!("새/앱.{ext}")));
            let added = build_project_edit_plan(edit_request(source.clone(), ProjectEditOperation::AddModule {
                path: format!("ㄷ.{ext}"), module_name: "ㄷ".into(),
            })).unwrap_or_else(|error| panic!("{ext}: {error:?}"));
            assert!(added.project_source.files.iter().any(|row| row.path == format!("ㄷ.{ext}")));
            let error = build_project_edit_plan(edit_request(source, ProjectEditOperation::AddModule {
                path: "ㄷ.txt".into(), module_name: "ㄷ".into(),
            })).expect_err("other extensions stay closed");
            assert_eq!(error.code, "E_PROJECT_DDN_EXTENSION");
        }
    }

    #[test]
    fn structural_edit_adds_declared_module_and_rejects_implicit_membership_and_start() {
        let source = sample_multifile_source();
        let added = build_project_edit_plan(edit_request(
            source,
            ProjectEditOperation::AddModule {
                path: "lib/힘.ddn".to_string(),
                module_name: "힘".to_string(),
            },
        ))
        .expect("add module");
        assert_eq!(added.operation, "add_module");
        assert!(added.atomic_apply);
        assert_eq!(added.patches.len(), 2);
        assert!(added.project_source.files.iter().any(|file| {
            file.path == "lib/힘.ddn"
                && file.utf8_text.contains("(값=값) 드러냄.")
                && file.utf8_text.contains("값:바른수 := 0.")
                && !file.utf8_text.contains("드러냄 {")
                && !file.utf8_text.contains("채비 {")
        }));

        let generated_texts = added
            .project_source
            .files
            .iter()
            .map(|file| (file.path.clone(), file.utf8_text.clone()))
            .collect::<BTreeMap<_, _>>();
        let generated_directives = current_module_directives(
            generated_texts
                .get("lib/힘.ddn")
                .expect("generated module text"),
            "lib/힘.ddn",
            &generated_texts,
        )
        .expect("generated current module directives")
        .expect("generated current module directive surface");
        assert_eq!(
            generated_directives
                .exports
                .iter()
                .map(|entry| (entry.external_name.as_str(), entry.internal_name.as_str()))
                .collect::<Vec<_>>(),
            vec![("값", "값")]
        );

        let mut cross_module = added.project_source.clone();
        cross_module
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry file")
            .utf8_text = "(힘=힘) 쓰임.\n앱:움직씨 := { 힘.값 보여주기. }.\n".to_string();
        let boundary = build_linked_project_with_options(cross_module, None, false, None)
            .expect("generated current module must resolve through the local-project linker")
            .symbol_boundary;
        assert!(boundary.exports.iter().any(|export| {
            export.module_path == "lib/힘.ddn"
                && export.external_name == "값"
                && export.internal_name == "값"
        }));
        assert!(boundary.resolved_symbols.iter().any(|symbol| {
            symbol.alias == "힘"
                && symbol.symbol == "값"
                && symbol.module_path == "lib/힘.ddn"
                && symbol.internal_name == "값"
        }));

        // D9: a copied file does not become a module without an authored
        // declaration, and a file path does not identify an executable definition.
        let duplicated = build_project_edit_plan(edit_request(
            added.project_source.clone(),
            ProjectEditOperation::DuplicateFile {
                from_path: "lib/힘.ddn".to_string(),
                to_path: "lib/힘_복사.ddn".to_string(),
            },
        ))
        .expect_err("undeclared duplicate must not silently enter the module closure");
        assert_eq!(duplicated.code, "E_PROJECT_UNDECLARED_SOURCE");

        let entry = build_project_edit_plan(edit_request(
            added.project_source,
            ProjectEditOperation::SetEntry {
                path: "lib/힘.ddn".to_string(),
            },
        ))
        .expect_err("path-only start must not infer a definition");
        assert_eq!(entry.code, "E_PROJECT_START_REFERENCE_REQUIRED");
    }

    #[test]
    #[cfg(feature = "beta-project-features")]
    fn sealed_dataset_binding_edit_uses_verified_handle_and_real_runtime_call() {
        let mut source = sample_sealed_dataset_project();
        source
            .files
            .iter_mut()
            .find(|file| file.path == "app/main.ddn")
            .expect("entry")
            .utf8_text = "앱:움직씨 := {\n  값:바른수 := 1.\n  값 보여주기.\n}\n".to_string();
        let handle = project_asset_registry_from_source(&source)
            .expect("asset registry")
            .expect("asset registry present")
            .sealed_dataset_identities()
            .expect("sealed identities")[0]
            .handle
            .clone();
        let plan = build_project_edit_plan(edit_request(
            source.clone(),
            ProjectEditOperation::BindSealedDataset {
                binding_name: "자료값".to_string(),
                dataset_handle: handle.clone(),
            },
        ))
        .expect("verified dataset binding plan");
        assert_eq!(plan.operation, "bind_sealed_dataset");
        assert!(plan.atomic_apply);
        assert_eq!(plan.affected_symbols, vec!["자료값"]);
        let entry = plan
            .project_source
            .files
            .iter()
            .find(|file| file.path == "app/main.ddn")
            .expect("bound entry");
        let binding = "자료값:묶음 := (@\"datasets/project-runtime/envelope.json\") 자료.열기.";
        assert!(entry.utf8_text.contains(binding));
        assert!(
            entry.utf8_text.find(binding).expect("binding")
                < entry
                    .utf8_text
                    .find("값:바른수 := 1.")
                    .expect("current consumer")
        );
        let summary =
            build_project_run_summary(plan.project_source, "앱", true, false).expect("project run");
        assert_eq!(summary.sealed_dataset_assets.len(), 1);
        assert_eq!(summary.sealed_dataset_assets[0].handle, handle);
        assert_eq!(summary.output_rows.len(), 1);

        let unverified = build_project_edit_plan(edit_request(
            source,
            ProjectEditOperation::BindSealedDataset {
                binding_name: "다른자료".to_string(),
                dataset_handle: "0000000000000000".to_string(),
            },
        ))
        .expect_err("unverified handle must fail closed");
        assert_eq!(unverified.code, "E_PROJECT_DATASET_HANDLE_UNVERIFIED");
    }

    #[test]
    #[cfg(feature = "beta-project-features")]
    fn execution_recipe_identity_binds_prepare_link_and_setup_without_state_hash_changes() {
        let prepared =
            build_project_prepare_link(sample_sealed_dataset_project(), "앱", true, false)
                .expect("prepare sealed project");
        let first = build_project_execution_recipe(ProjectExecutionRecipeRequest {
            schema: PROJECT_EXECUTION_RECIPE_REQUEST_SCHEMA.to_string(),
            prepare_link_sha256: prepared.prepare_link_sha256.clone(),
            recipe_version: 1,
            setup: json!({"seed": "w1", "ticks": 1}),
        })
        .expect("execution recipe");
        let reordered = build_project_execution_recipe(ProjectExecutionRecipeRequest {
            schema: PROJECT_EXECUTION_RECIPE_REQUEST_SCHEMA.to_string(),
            prepare_link_sha256: prepared.prepare_link_sha256.clone(),
            recipe_version: 1,
            setup: json!({"ticks": 1, "seed": "w1"}),
        })
        .expect("reordered execution recipe");
        assert_eq!(
            first.execution_recipe_sha256,
            reordered.execution_recipe_sha256
        );
        let changed_setup = build_project_execution_recipe(ProjectExecutionRecipeRequest {
            schema: PROJECT_EXECUTION_RECIPE_REQUEST_SCHEMA.to_string(),
            prepare_link_sha256: prepared.prepare_link_sha256.clone(),
            recipe_version: 1,
            setup: json!({"seed": "w1", "ticks": 2}),
        })
        .expect("changed setup");
        assert_ne!(
            first.execution_recipe_sha256,
            changed_setup.execution_recipe_sha256
        );
        let changed_prepare = build_project_execution_recipe(ProjectExecutionRecipeRequest {
            schema: PROJECT_EXECUTION_RECIPE_REQUEST_SCHEMA.to_string(),
            prepare_link_sha256: "a".repeat(64),
            recipe_version: 1,
            setup: json!({"seed": "w1", "ticks": 1}),
        })
        .expect("changed prepare");
        assert_ne!(
            first.execution_recipe_sha256,
            changed_prepare.execution_recipe_sha256
        );
        assert!(!prepared.state_hash_formula_change);
    }

    #[test]
    fn delete_edit_plan_rejects_referenced_module_without_mutation() {
        let source = sample_multifile_source();
        let original = serde_json::to_string(&source).unwrap();
        let error = build_project_edit_plan(edit_request(
            source.clone(),
            ProjectEditOperation::DeleteFile {
                path: "lib/운동.ddn".to_string(),
            },
        ))
        .unwrap_err();
        assert_eq!(error.code, "E_PROJECT_FILE_REFERENCED");
        assert_eq!(serde_json::to_string(&source).unwrap(), original);
    }

    #[test]
    fn delete_edit_plan_removes_unreferenced_file_atomically() {
        let mut source = sample_multifile_source();
        source.files.push(VirtualProjectFileSource {
            path: "lib/안씀.ddn".to_string(),
            role: "ddn_source".to_string(),
            utf8_text: "드러냄 { 값. }\n값 <- 1.".to_string(),
        });
        let plan = build_project_edit_plan(edit_request(
            source,
            ProjectEditOperation::DeleteFile {
                path: "lib/안씀.ddn".to_string(),
            },
        ))
        .expect("delete");
        assert!(plan.atomic_apply);
        assert!(!plan
            .project_source
            .files
            .iter()
            .any(|file| file.path == "lib/안씀.ddn"));
    }

    #[test]
    fn alias_show_token_fallback_does_not_cross_statement_line() {
        let requests = collect_alias_show_requests_from_tokens(
            "속도 <- 속도 - 9.8 * dt.\n위치 보여주기.\n힘.중력가속도 보여주기.",
        )
        .expect("token requests");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].alias, "힘");
        assert_eq!(requests[0].symbol, "중력가속도");
    }

    fn extraction_request(source: VirtualProjectSource) -> GajiExtractionPlanRequest {
        GajiExtractionPlanRequest {
            schema: GAJI_EXTRACTION_PLAN_SCHEMA.to_string(),
            source,
            selected_modules: vec!["lib/운동.ddn".to_string()],
            gaji_id: "운동".to_string(),
            version: "1.0.0".to_string(),
            description: "운동 helper".to_string(),
            tags: vec!["물리".to_string()],
            profile: "내".to_string(),
            origin_project_ref: Some("project:test".to_string()),
            origin_gaji: None,
            relation: "extracted".to_string(),
        }
    }

    #[test]
    fn gaji_extraction_plan_uses_structural_exports_and_dependency_closure() {
        let mut source = sample_multifile_source();
        source.files.iter_mut().find(|file| file.path == "뿌리.ddn").unwrap().utf8_text =
            "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름=운동,머리=\"lib/운동.ddn\",원문=\"lib/운동.ddn\"),(이름=수치,머리=\"lib/수치.ddn\",원문=\"lib/수치.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".into();
        source.files.iter_mut().find(|file| file.path == "lib/운동.ddn").unwrap().utf8_text =
            "(수치=수치) 쓰임.\n(속도=속도) 드러냄.\n// 드러냄 { 가짜. }\n설명 := \"드러냄 { 문자열가짜. }\".\n속도 := 수치.기본값.".to_string();
        source.files.push(VirtualProjectFileSource {
            path: "lib/수치.ddn".to_string(),
            role: "ddn_source".to_string(),
            utf8_text: "(기본값=기본값) 드러냄.\n기본값 := 7.".to_string(),
        });
        let first = build_gaji_extraction_plan(extraction_request(source.clone())).expect("plan");
        let second = build_gaji_extraction_plan(extraction_request(source)).expect("plan repeat");
        assert_eq!(first.included_modules, vec!["lib/수치.ddn", "lib/운동.ddn"]);
        assert_eq!(first.public_symbols.len(), 2);
        assert!(!first
            .public_symbols
            .iter()
            .any(|item| item.external_name.contains("가짜")));
        assert_eq!(first.content_sha256, second.content_sha256);
        assert!(first.publishable);
    }

    #[test]
    fn gaji_extraction_plan_rejects_private_only_module() {
        let mut source = sample_multifile_source();
        source
            .files
            .iter_mut()
            .find(|file| file.path == "lib/운동.ddn")
            .unwrap()
            .utf8_text = "비공개값 <- 7.".to_string();
        let error = build_gaji_extraction_plan(extraction_request(source)).unwrap_err();
        assert_eq!(error.code, "E_GAJI_PUBLIC_API_EMPTY");
    }

    #[test]
    fn local_gaji_artifact_is_deterministic_and_rejects_tamper() {
        let first = build_local_gaji_artifact(extraction_request(sample_multifile_source()))
            .expect("artifact");
        let second = build_local_gaji_artifact(extraction_request(sample_multifile_source()))
            .expect("artifact repeat");
        assert_eq!(first.package_sha256, second.package_sha256);
        assert_eq!(first.manifest_path, "gaji.toml");
        assert!(first
            .files
            .iter()
            .any(|file| file.path == "ddn/lib/운동.ddn"));
        let mut tampered = first;
        let source = tampered
            .files
            .iter_mut()
            .find(|file| file.path.starts_with("ddn/"))
            .unwrap();
        source.utf8_text.push_str("\n변조 <- 1.");
        assert_eq!(
            verify_local_gaji_artifact(&tampered).unwrap_err().code,
            "E_GAJI_ARTIFACT_FILE_HASH"
        );
    }

    #[test]
    fn local_gaji_remix_preserves_origin_and_requires_explicit_lineage() {
        let original =
            build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let mut remix_request = extraction_request(sample_multifile_source());
        remix_request.gaji_id = "운동-내버전".to_string();
        remix_request.origin_gaji = Some(format!("{}@{}", original.gaji_id, original.version));
        remix_request.relation = "remix".to_string();
        let remix = build_local_gaji_artifact(remix_request).unwrap();
        assert_eq!(remix.provenance.origin_gaji.as_deref(), Some("운동@1.0.0"));
        assert_eq!(remix.provenance.relation, "remix");
        assert_eq!(original.provenance.origin_gaji, None);
        let mut missing = extraction_request(sample_multifile_source());
        missing.relation = "remix".to_string();
        assert_eq!(
            build_local_gaji_artifact(missing).unwrap_err().code,
            "E_GAJI_REMIX_ORIGIN_REQUIRED"
        );
    }

    #[test]
    fn local_gaji_artifact_enforces_path_hash_and_size_bounds() {
        let base =
            build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let mut manifest_mismatch = base.clone();
        manifest_mismatch.content_sha256 = "0".repeat(64);
        assert_eq!(
            verify_local_gaji_artifact(&manifest_mismatch)
                .unwrap_err()
                .code,
            "E_GAJI_MANIFEST_CONTENT_HASH"
        );

        let mut case_duplicate = base.clone();
        let mut duplicate = case_duplicate
            .files
            .iter()
            .find(|file| file.path.starts_with("ddn/"))
            .unwrap()
            .clone();
        duplicate.path = duplicate.path.to_uppercase();
        case_duplicate.files.push(duplicate);
        case_duplicate.package_sha256 = local_gaji_artifact_package_hash(&case_duplicate.files);
        assert_eq!(
            verify_local_gaji_artifact(&case_duplicate)
                .unwrap_err()
                .code,
            "E_GAJI_ARTIFACT_PATH_DUPLICATE"
        );

        let mut oversized = base.clone();
        oversized.files.push(local_gaji_artifact_file(
            "ddn/lib/큰파일.ddn",
            "가".repeat(GAJI_ARTIFACT_MAX_SINGLE_FILE_BYTES),
        ));
        oversized.package_sha256 = local_gaji_artifact_package_hash(&oversized.files);
        assert_eq!(
            verify_local_gaji_artifact(&oversized).unwrap_err().code,
            "E_GAJI_ARTIFACT_FILE_BOUND"
        );

        let mut too_many = base;
        while too_many.files.len() <= GAJI_ARTIFACT_MAX_FILES {
            let index = too_many.files.len();
            too_many.files.push(local_gaji_artifact_file(
                &format!("ddn/lib/파일{index}.ddn"),
                "값 <- 1.".to_string(),
            ));
        }
        too_many.package_sha256 = local_gaji_artifact_package_hash(&too_many.files);
        assert_eq!(
            verify_local_gaji_artifact(&too_many).unwrap_err().code,
            "E_GAJI_ARTIFACT_FILE_COUNT_BOUND"
        );
    }

    #[test]
    fn local_gotgan_publish_is_immutable_and_searches_public_metadata() {
        let artifact = build_local_gaji_artifact(extraction_request(sample_multifile_source()))
            .expect("artifact");
        let empty = LocalGotganStore {
            schema: LOCAL_GOTGAN_STORE_SCHEMA.to_string(),
            artifacts: Vec::new(),
        };
        let store = publish_local_gotgan(empty, artifact.clone()).expect("publish");
        let repeated =
            publish_local_gotgan(store.clone(), artifact.clone()).expect("idempotent same bytes");
        assert_eq!(repeated.artifacts.len(), 1);
        let rows = search_local_gotgan(&store, "속도", &["내".to_string()]).expect("search");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].gaji_id, "운동");
        // 봉인까지 맞춘 다른 내용은 같은 판본을 덮어쓰지 못한다.
        let mut other = sample_multifile_source();
        other.files.iter_mut().find(|file| file.path == "lib/운동.ddn").unwrap()
            .utf8_text.push_str("\n다른값 <- 1.");
        let other = build_local_gaji_artifact(extraction_request(other)).expect("other artifact");
        assert_ne!(other.package_sha256, artifact.package_sha256);
        assert_eq!(
            publish_local_gotgan(store.clone(), other).unwrap_err().code,
            "E_GOTGAN_VERSION_IMMUTABLE"
        );
        // 봉인을 그대로 두고 내용만 바꾼 것은 올리기 전에 거부한다.
        let mut conflicting = artifact;
        let file = conflicting
            .files
            .iter_mut()
            .find(|file| file.path.starts_with("ddn/"))
            .unwrap();
        file.utf8_text.push_str("\n다른값 <- 1.");
        file.byte_length = file.utf8_text.len();
        file.sha256 = sha256_hex(file.utf8_text.as_bytes());
        conflicting.package_sha256 = local_gaji_artifact_package_hash(&conflicting.files);
        assert_eq!(
            publish_local_gotgan(store, conflicting).unwrap_err().code,
            "E_GAJI_MANIFEST_CONTENT_HASH"
        );
    }

    #[test]
    fn local_gotgan_search_orders_one_hundred_artifacts_deterministically() {
        let mut store = LocalGotganStore {
            schema: LOCAL_GOTGAN_STORE_SCHEMA.to_string(),
            artifacts: Vec::new(),
        };
        for index in (0..105).rev() {
            let mut request = extraction_request(sample_multifile_source());
            request.gaji_id = format!("도구-{index:03}");
            request.description = "결정적 검색 도구".to_string();
            store =
                publish_local_gotgan(store, build_local_gaji_artifact(request).unwrap()).unwrap();
        }
        let first = search_local_gotgan(&store, "검색", &["내".to_string()]).unwrap();
        let second = search_local_gotgan(&store, "검색", &["내".to_string()]).unwrap();
        assert_eq!(first.len(), 105);
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        assert_eq!(first.first().unwrap().gaji_id, "도구-000");
        assert_eq!(first.last().unwrap().gaji_id, "도구-104");
    }

    fn lifecycle_request(
        source: VirtualProjectSource,
        operation: GajiLifecycleOperation,
    ) -> GajiLifecyclePlanRequest {
        GajiLifecyclePlanRequest {
            schema: GAJI_LIFECYCLE_PLAN_SCHEMA.to_string(),
            expected_source_sha256: virtual_project_source_sha256(&source).unwrap(),
            expected_lock_sha256: None,
            source,
            operation,
        }
    }

    fn gaji_consumer_source(import_alias: Option<&str>) -> VirtualProjectSource {
        let mut source = sample_multifile_source();
        source.files.retain(|file| file.path != "lib/운동.ddn");
        source.files.iter_mut().find(|file| file.path == "뿌리.ddn").unwrap().utf8_text =
            "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".into();
        source.files.iter_mut().find(|file| file.path == "app/main.ddn").unwrap().utf8_text =
            match import_alias {
                Some(alias) => format!("({alias}={alias}) 쓰임.\n앱:움직씨 := {{ {alias}.속도 보여주기. }}."),
                None => "앱:움직씨 := { 1 보여주기. }.".into(),
            };
        source
    }

    #[test]
    #[cfg(any(feature = "beta-project-features", feature = "v2-shared-modules"))]
    fn gaji_lifecycle_installs_with_lock_and_removes_unused_atomically() {
        let artifact =
            build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let installed = build_gaji_lifecycle_plan(lifecycle_request(
            gaji_consumer_source(None),
            GajiLifecycleOperation::Install {
                alias: "힘".to_string(),
                artifact,
            },
        ))
        .expect("install");
        assert!(installed.atomic_apply);
        assert!(installed.after_lock_sha256.is_some());
        assert!(installed
            .project_source
            .files
            .iter()
            .any(|file| file.path == "vendor/운동/gaji.toml"));
        build_project_gaji_lock(installed.project_source.clone(), true)
            .expect("installed lock verifies");
        let removed = build_gaji_lifecycle_plan(lifecycle_request(
            installed.project_source,
            GajiLifecycleOperation::Remove {
                alias: "힘".to_string(),
            },
        ))
        .expect("remove unused");
        assert!(removed.after_lock_sha256.is_none());
        assert!(!removed
            .project_source
            .files
            .iter()
            .any(|file| file.path.starts_with("vendor/운동/")));
    }

    #[test]
    #[cfg(any(feature = "beta-project-features", feature = "v2-shared-modules"))]
    fn gaji_lifecycle_rejects_stale_source_and_referenced_remove_without_mutation() {
        let source = sample_multifile_source();
        let artifact = build_local_gaji_artifact(extraction_request(source.clone())).unwrap();
        let mut stale = lifecycle_request(
            gaji_consumer_source(None),
            GajiLifecycleOperation::Install {
                alias: "힘".to_string(),
                artifact: artifact.clone(),
            },
        );
        stale.expected_source_sha256 = "0".repeat(64);
        assert_eq!(
            build_gaji_lifecycle_plan(stale).unwrap_err().code,
            "E_GAJI_LIFECYCLE_SOURCE_STALE"
        );
        let installed = build_gaji_lifecycle_plan(lifecycle_request(
            gaji_consumer_source(Some("운동")),
            GajiLifecycleOperation::Install {
                alias: "운동".to_string(),
                artifact,
            },
        ))
        .unwrap();
        let before = serde_json::to_string(&installed.project_source).unwrap();
        let error = build_gaji_lifecycle_plan(lifecycle_request(
            installed.project_source.clone(),
            GajiLifecycleOperation::Remove {
                alias: "운동".to_string(),
            },
        ))
        .unwrap_err();
        assert_eq!(error.code, "E_GAJI_REMOVE_REFERENCED");
        assert_eq!(
            serde_json::to_string(&installed.project_source).unwrap(),
            before
        );
    }

    #[test]
    #[cfg(any(feature = "beta-project-features", feature = "v2-shared-modules"))]
    fn gaji_lifecycle_updates_with_diff_and_rolls_back_to_retained_bytes() {
        let source = sample_multifile_source();
        let artifact_v1 = build_local_gaji_artifact(extraction_request(source.clone())).unwrap();
        let installed = build_gaji_lifecycle_plan(lifecycle_request(
            source.clone(),
            GajiLifecycleOperation::Install {
                alias: "힘".to_string(),
                artifact: artifact_v1.clone(),
            },
        ))
        .unwrap();
        let v1_lock = installed.after_lock_sha256.clone();

        let mut changed_source = source;
        changed_source
            .files
            .iter_mut()
            .find(|file| file.path == "lib/운동.ddn")
            .unwrap()
            .utf8_text = "(추가힘=추가힘) 드러냄.\n추가힘:바른수 := 2.".to_string();
        let mut request_v2 = extraction_request(changed_source);
        request_v2.version = "2.0.0".to_string();
        let artifact_v2 = build_local_gaji_artifact(request_v2).unwrap();
        let updated = build_gaji_lifecycle_plan(lifecycle_request(
            installed.project_source,
            GajiLifecycleOperation::Update {
                alias: "힘".to_string(),
                artifact: artifact_v2,
            },
        ))
        .unwrap();
        let diff = updated.version_diff.as_ref().expect("version diff");
        assert_eq!(diff.from_version.as_deref(), Some("1.0.0"));
        assert_eq!(diff.to_version.as_deref(), Some("2.0.0"));
        assert!(diff
            .changed_files
            .iter()
            .any(|path| path == "ddn/lib/운동.ddn"));
        assert!(diff
            .added_public_symbols
            .iter()
            .any(|symbol| symbol.ends_with(":추가힘")));
        assert!(diff
            .removed_public_symbols
            .iter()
            .any(|symbol| symbol.ends_with(":속도")));
        assert!(diff.risky);

        let rolled_back = build_gaji_lifecycle_plan(lifecycle_request(
            updated.project_source,
            GajiLifecycleOperation::Update {
                alias: "힘".to_string(),
                artifact: artifact_v1,
            },
        ))
        .unwrap();
        assert_eq!(rolled_back.after_lock_sha256, v1_lock);
        let rollback_diff = rolled_back.version_diff.as_ref().unwrap();
        assert_eq!(rollback_diff.from_version.as_deref(), Some("2.0.0"));
        assert_eq!(rollback_diff.to_version.as_deref(), Some("1.0.0"));
        assert!(rollback_diff.risky);
    }

    #[test]
    #[cfg(feature = "v2-shared-modules")]
    fn comparison_keeps_the_original_even_on_missing_evidence_change_and_stop() {
        let producer = sample_multifile_source();
        let old = build_local_gaji_artifact(extraction_request(producer.clone())).unwrap();
        let installed = build_gaji_lifecycle_plan(lifecycle_request(
            gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install { alias: "힘".into(), artifact: old },
        )).unwrap().project_source;
        let saved = to_canonical_json_line(&installed);
        let lock = build_project_gaji_lock(installed.clone(), true).unwrap();
        let last = build_project_run_summary_with_supported_profile(
            installed.clone(), "", false, true).unwrap();
        let mut revised = producer.clone();
        revised.files.iter_mut().find(|f| f.path == "lib/운동.ddn").unwrap().utf8_text =
            "(속도=속도) 드러냄.\n속도:바른수 := 9.".into();
        let candidate = |source| {
            let mut request = extraction_request(source);
            request.version = "2.0.0".into();
            build_local_gaji_artifact(request).unwrap()
        };
        let mut input = json!({
            "source": installed, "expected_source_sha256": virtual_project_source_sha256(&installed).unwrap(),
            "expected_lock_sha256": lock.lock_sha256, "alias":"힘", "artifact":candidate(revised),
            "last":last, "examples":[installed]
        });
        let compare_json = |value: &JsonValue| -> JsonValue {
            serde_json::from_str(&build_gaji_comparison_json(&value.to_string()).unwrap()).unwrap()
        };
        let changed = compare_json(&input);
        assert_eq!(changed["status"], "different");
        assert_eq!(changed["work"]["before"]["texts"], json!(["7"]));
        assert_eq!(changed["work"]["after"]["texts"], json!(["9"]));
        assert_eq!(changed["examples"][0]["equal"], false);
        assert!(changed.get("project_source").is_none());
        let mut checks = 0;
        let stopped = super::gaji_comparison::compare(serde_json::from_value(input.clone()).unwrap(), || {
            checks += 1;
            checks == 2
        }).unwrap();
        assert_eq!(stopped["status"], "stopped");
        assert!(stopped["work"].is_null());
        assert_eq!(stopped["examples"][0]["before"]["texts"], json!(["7"]));
        assert!(stopped["examples"][0]["after"].is_null());
        input["artifact"] = json!(candidate(producer));
        assert_eq!(compare_json(&input)["status"], "same");
        input["last"]["project_graph_sha256"] = json!("old");
        assert!(compare_json(&input)["work"].is_null());
        input["last"] = JsonValue::Null;
        input["examples"] = json!([]);
        assert_eq!(compare_json(&input)["status"], "incomplete");
        input["expected_lock_sha256"] = json!("old");
        assert!(build_gaji_comparison_json(&input.to_string()).is_err());
        assert_eq!(to_canonical_json_line(&installed), saved);
        let reopened: VirtualProjectSource = serde_json::from_str(&saved).unwrap();
        let rerun = build_project_run_summary_with_supported_profile(reopened, "", false, true).unwrap();
        assert_eq!(rerun.runtime_output_log_texts, vec!["7"]);
        assert_eq!(rerun.runtime_state_hash, last.runtime_state_hash);
        assert_eq!(rerun.lock_sha256, last.lock_sha256);
    }

    #[test]
    #[cfg(feature = "v2-shared-modules")]
    fn gaji_lifecycle_v2_ab_explicit_update_preserves_other_project_and_roundtrip() {
        let producer = sample_multifile_source();
        let first = build_local_gaji_artifact(extraction_request(producer.clone())).unwrap();
        let install = |source| build_gaji_lifecycle_plan(lifecycle_request(source,
            GajiLifecycleOperation::Install { alias: "힘".into(), artifact: first.clone() })).unwrap().project_source;
        let a1 = install(gaji_consumer_source(Some("힘")));
        let mut b_source = gaji_consumer_source(Some("힘"));
        b_source.files.iter_mut().find(|f| f.path == "app/main.ddn").unwrap().utf8_text =
            "(힘=힘) 쓰임.\n앱:움직씨 := { (힘.속도 + 1) 보여주기. }.".into();
        let b1 = install(b_source);
        let run = |source| build_project_run_summary_with_supported_profile(source, "", false, true).unwrap();
        assert_eq!(run(a1.clone()).runtime_output_log_texts, vec!["7"]);
        assert_eq!(run(b1.clone()).runtime_output_log_texts, vec!["8"]);
        let saved = serde_json::to_string(&a1).unwrap();
        let reopened = serde_json::from_str::<VirtualProjectSource>(&saved).unwrap();
        assert_eq!(run(a1.clone()).runtime_state_hash, run(reopened).runtime_state_hash);
        let mut revised = producer;
        revised.files.iter_mut().find(|f| f.path == "lib/운동.ddn").unwrap().utf8_text =
            "(속도=속도) 드러냄.\n속도:바른수 := 9.".into();
        let mut request = extraction_request(revised); request.version = "2.0.0".into();
        let second = build_local_gaji_artifact(request).unwrap();
        let b_before = serde_json::to_string(&b1).unwrap();
        let update = |source| build_gaji_lifecycle_plan(lifecycle_request(source,
            GajiLifecycleOperation::Update { alias: "힘".into(), artifact: second.clone() })).unwrap().project_source;
        let a2 = update(a1);
        assert_eq!(run(a2).runtime_output_log_texts, vec!["9"]);
        assert_eq!(serde_json::to_string(&b1).unwrap(), b_before);
        assert_eq!(run(b1.clone()).runtime_output_log_texts, vec!["8"]);
        assert_eq!(run(update(b1)).runtime_output_log_texts, vec!["10"]);
    }

    #[test]
    #[cfg(feature = "v2-shared-modules")]
    fn gaji_lifecycle_v2_refuses_local_module_capture_and_modified_vendor_bytes() {
        let producer = sample_multifile_source();
        let artifact = build_local_gaji_artifact(extraction_request(producer.clone())).unwrap();
        let error = build_gaji_lifecycle_plan(lifecycle_request(producer,
            GajiLifecycleOperation::Install { alias: "운동".into(), artifact: artifact.clone() })).unwrap_err();
        assert_eq!(error.code, "E_GAJI_ALIAS_EXISTS");
        let mut installed = build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(None),
            GajiLifecycleOperation::Install { alias: "힘".into(), artifact })).unwrap().project_source;
        let vendor = installed.files.iter_mut().find(|f| f.path.ends_with("ddn/lib/운동.ddn")).unwrap();
        vendor.utf8_text.push_str("\n// edited without version update");
        let before = serde_json::to_string(&installed).unwrap();
        assert_eq!(build_project_gaji_lock(installed.clone(), true).unwrap_err().code,
            "E_GAJI_ARTIFACT_FILE_HASH");
        assert_eq!(serde_json::to_string(&installed).unwrap(), before);
    }

    #[test]
    #[cfg(feature = "v2-shared-modules")]
    fn gaji_lifecycle_v2_native_authored_and_disk_custody_roundtrip() {
        use crate::authored_project::{self, ProjectArtifact, SourceSnapshot, SourceFile};
        let artifact = build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let installed = build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install { alias: "힘".into(), artifact })).unwrap().project_source;
        let snapshot = |source: &VirtualProjectSource| SourceSnapshot {
            root_path: Some(source.root_path.clone()), entry_path: source.entry_path.clone(),
            files: source.files.iter().map(|f| SourceFile { path: f.path.clone(), text: f.utf8_text.clone() }).collect(),
        };
        let project = ProjectArtifact::create(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),
            snapshot(&installed), String::new()).unwrap();
        let saved = project.save().unwrap();
        let reopened = authored_project::open(saved.as_bytes()).unwrap();
        assert_eq!(reopened.save().unwrap(), saved);
        let folder = std::env::temp_dir().join(format!("ddn-wo27-custody-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&folder).unwrap();
        for f in &installed.files {
            let path = folder.join(&f.path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &f.utf8_text).unwrap();
        }
        let disk = build_virtual_project_source_from_disk(&folder, Some(&folder.join(&installed.root_path))).unwrap();
        let run = build_project_run_summary_with_supported_profile(disk, "", false, false).unwrap();
        assert_eq!(run.runtime_output_log_texts, vec!["7"]);
        let mut missing = installed.clone(); missing.files.retain(|f| f.path != "ddn.lock");
        assert!(build_project_run_summary_with_supported_profile(missing, "", false, false).is_err());
        // Keep the exact on-disk project as inspection evidence; never touch a shared folder.
    }

    #[test]
    fn rejects_traversal_and_backslash() {
        assert_eq!(
            normalize_project_path("../x").unwrap_err().code,
            "E_PROJECT_PATH_SEGMENT"
        );
        assert_eq!(
            normalize_project_path("lib\\x.ddn").unwrap_err().code,
            "E_PROJECT_PATH_BACKSLASH"
        );
    }

    #[test]
    fn missing_module_diagnostic_points_to_importing_alias() {
        let mut source = sample_multifile_source();
        source.files.retain(|file| file.path != "lib/운동.ddn");
        source.files.iter_mut().find(|file| file.path == "뿌리.ddn").unwrap().utf8_text =
            "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\")], 시작=(모듈=앱,정의=앱)) 얽음.".into();
        let entry_text = source.files.iter().find(|file| file.path == "app/main.ddn")
            .unwrap().utf8_text.clone();
        let error = build_project_symbol_boundary(source).unwrap_err();
        assert_eq!(error.code, "E_MODULE_MISSING");
        assert_eq!(error.path.as_deref(), Some("app/main.ddn"));
        let (start, end) = error.source_span.expect("import alias span");
        assert_eq!(
            &entry_text[start..end],
            "운동"
        );
        let json = error.to_json_value();
        assert_eq!(json["source_ref"], "app/main.ddn");
        assert_eq!(json["severity"], "fatal");
    }

    #[test]
    fn project_block_detection_ignores_title_strings_and_comments() {
        assert!(!contains_project_block(
            "설정 { 제목: \"내 프로젝트\". }.\n# 프로젝트 { 가짜. }"
        ));
        assert!(contains_project_block("프로젝트 { 이름: \"정본\". }."));
    }

    #[test]
    fn discovers_only_explicit_virtual_root_without_project_json_fallback() {
        let request = ProjectRootDiscoveryRequest {
            schema: PROJECT_ROOT_DISCOVERY_REQUEST_SCHEMA.to_string(),
            start_path: "chosen.ddn".to_string(),
            explicit_project_path: None,
            files: vec![
                ProjectRootDiscoveryFile {
                    path: "chosen.ddn".to_string(),
                    utf8_text: Some("(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\")]) 얽음.".into()),
                },
                ProjectRootDiscoveryFile {
                    path: PROJECT_JSON_FILE.to_string(),
                    utf8_text: None,
                },
                ProjectRootDiscoveryFile {
                    path: "app/main.ddn".to_string(),
                    utf8_text: None,
                },
            ],
        };
        let result = discover_virtual_project_root(request).expect("discover");
        assert_eq!(result.root_kind, "explicit_work_root");
        assert_eq!(result.root_marker_path.as_deref(), Some("chosen.ddn"));
        assert!(!result.used_fallback);
        assert!(result.project_json_path.is_none());
    }

    #[test]
    fn misspelled_file_names_are_not_called_symlink_escapes() {
        let folder = std::env::temp_dir().join(format!("ddn-missing-name-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&folder).unwrap();
        let head = folder.join("작품머리.ddn");
        std::fs::write(&head, "(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"압.ddn\", 원문=\"압.ddn\")], 시작=(모듈=앱, 정의=하기)) 얽음.").unwrap();
        std::fs::write(folder.join("앱.ddn"), "하기:움직씨 := { 1 보여주기. }.").unwrap();
        let missing = build_virtual_project_source_from_disk(&head, None).unwrap_err();
        let absent = build_virtual_project_source_from_disk(&folder.join("없음.ddn"), None).unwrap_err();
        let directory = build_virtual_project_source_from_disk(&folder, None).unwrap_err();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((missing.code, missing.path.as_deref()), ("E_PROJECT_FILE_READ", Some("압.ddn")));
        assert!(missing.message.contains("`압.ddn`"), "{}", missing.message);
        assert_eq!((absent.code, directory.code), ("E_PROJECT_ROOT_EXPLICIT_REQUIRED", "E_PROJECT_ROOT_EXPLICIT_REQUIRED"));
        assert!(absent.message.contains("찾지 못했습니다: `없음.ddn`") && directory.message.contains("폴더입니다"));
    }

    #[test]
    fn virtual_root_discovery_rejects_legacy_only() {
        let request = ProjectRootDiscoveryRequest {
            schema: PROJECT_ROOT_DISCOVERY_REQUEST_SCHEMA.to_string(),
            start_path: "app/main.ddn".to_string(),
            explicit_project_path: None,
            files: vec![
                ProjectRootDiscoveryFile {
                    path: "프로젝트.ddn".to_string(),
                    utf8_text: None,
                },
                ProjectRootDiscoveryFile {
                    path: "app/main.ddn".to_string(),
                    utf8_text: None,
                },
            ],
        };
        assert_eq!(
            discover_virtual_project_root(request).unwrap_err().code,
            // A3/RD526: reject absent explicit root before examining filenames.
            "E_PROJECT_ROOT_EXPLICIT_REQUIRED"
        );
    }

    #[test]
    #[cfg(feature = "v2-shared-modules")]
    fn saved_helper_metadata_roles_survive_fresh_and_recorded_source_admission() {
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        use crate::project_revision_envelope_supply as supply;
        let artifact=build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let installed=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        let snapshot=SourceSnapshot {root_path:Some(installed.root_path.clone()),entry_path:installed.entry_path.clone(),
            files:installed.files.iter().map(|file|SourceFile {path:file.path.clone(),text:file.utf8_text.clone()}).collect()};
        let project=ProjectArtifact::create(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),snapshot,String::new()).unwrap();
        let raw=project.save().unwrap();
        let owned=supply::admit_fresh_authored_project(raw.as_bytes()).unwrap();
        let saved=owned.sources().saved();
        assert!(saved.source().files.iter().any(|file|file.path=="ddn.lock" && file.role=="lock"));
        assert!(saved.source().files.iter().any(|file|file.path.ends_with("/artifact.detjson") && file.role=="metadata"));
        assert!(saved.source().files.iter().any(|file|file.path.ends_with("/gaji.toml") && file.role=="gaji_manifest"));
        assert!(owned.sources().captures().iter().all(|(path,_)|!path.ends_with(".toml") && !path.ends_with(".detjson") && path!="ddn.lock"));
        assert_eq!(saved.source().files.len(),project.source_snapshot.files.len());
        for file in &saved.source().files {
            assert_eq!(file.utf8_text,project.source_snapshot.files.iter().find(|f|f.path==file.path).unwrap().text);
        }
        let declaration=supply::CanonicalIdentityBytesV1::from_owner_bytes(owned.definition_identity().as_bytes()).unwrap();
        let blobs:Vec<_>=saved.source().files.iter().map(|file|supply::SavedSourceBlobV1 {
            path:&file.path,role:&file.role,bytes:file.utf8_text.as_bytes()}).collect();
        let reopened=std::sync::Arc::new(supply::restore_saved_v25_sources(
            supply::collect_saved_source_supply(&installed.root_path,&installed.entry_path,&declaration,&blobs).unwrap(),
            &owned.sources().recorded_capture_catalog_json().unwrap()).unwrap());
        let reopened=supply::admit_saved_authored_project(reopened,raw.as_bytes()).unwrap();
        assert_eq!(reopened.definition_identity().as_bytes(),owned.definition_identity().as_bytes());
        assert_eq!(reopened.sources().saved().manifest().canonical_manifest_sha256,saved.manifest().canonical_manifest_sha256);
        // Source metadata custody is not verified dependency/PESI admission.
        let error=crate::project_snapshot_identity::current::issue_saved_local_project(&owned).err().unwrap();
        assert!(error.starts_with("E_SAVED_PROJECT_EXTERNAL_SUPPLY_REQUIRED"),"{error}");
    }

    #[test]
    #[cfg(feature = "v2-shared-modules")]
    fn saved_helper_metadata_cannot_silently_use_missing_or_stale_packages() {
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        let artifact=build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let installed=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        let serialize=|source:&VirtualProjectSource| {
            ProjectArtifact::create(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),
                SourceSnapshot {root_path:Some(source.root_path.clone()),entry_path:source.entry_path.clone(),
                    files:source.files.iter().map(|file|SourceFile {path:file.path.clone(),text:file.utf8_text.clone()}).collect()},String::new())
                .and_then(|project|project.save())
        };
        // Creating a fresh authored ProjectArtifact assigns a fresh identity.
        // Preserve the actual original source object, not two new project IDs.
        let original=serde_json::to_vec(&installed).unwrap();
        for stale in [false,true] {
            let mut changed=installed.clone();
            if stale { changed.files.iter_mut().find(|file|file.path=="ddn.lock").unwrap().utf8_text.push_str("\n{}"); }
            else { changed.files.retain(|file|!file.path.ends_with("/artifact.detjson")); }
            let result=serialize(&changed).and_then(|raw|
                crate::project_revision_envelope_supply::admit_fresh_authored_project(raw.as_bytes())
                    .and_then(|owned|crate::project_snapshot_identity::current::issue_saved_local_project(&owned).map(|_|())));
            assert!(result.is_err(),"missing/stale package must never become local-only");
        }
        assert_eq!(serde_json::to_vec(&installed).unwrap(),original);
    }

    #[cfg(feature="v2-shared-modules")]
    fn saved_helper_test_owner(source:&VirtualProjectSource) -> Result<crate::project_revision_envelope_supply::VerifiedSavedAuthoredProjectV1,String> {
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        let snapshot=SourceSnapshot {root_path:Some(source.root_path.clone()),entry_path:source.entry_path.clone(),
            files:source.files.iter().map(|f|SourceFile {path:f.path.clone(),text:f.utf8_text.clone()}).collect()};
        let project=ProjectArtifact::create(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),snapshot,String::new())?;
        crate::project_revision_envelope_supply::admit_fresh_authored_project(project.save()?.as_bytes())
    }

    #[test]
    #[cfg(feature="v2-shared-modules")]
    fn saved_helper_verified_supply_binds_nodes_content_profile_and_definition() {
        let artifact=build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let source=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        let owned=saved_helper_test_owner(&source).unwrap();
        let supply=verify_saved_dependency_supply(&owned).unwrap();
        supply.verify_source_binding(&owned).unwrap();
        let pesi=crate::project_snapshot_identity::current::issue_saved_project(&owned).unwrap();
        assert_eq!(pesi.dependency_identity(),Some(pesi.constituents()[2]));
        assert_ne!(pesi.constituents()[2].as_raw(),&[0;32]);
        assert_eq!(supply.nodes().len(),1);
        assert_eq!(supply.nodes()[0].kind,crate::project_snapshot_identity::DependencyNodeKind::DdnGaji);
        assert_eq!(supply.nodes()[0].node_identity,serde_json::to_vec(&["운동","1.0.0","v1-core-v25"]).unwrap());
        let lock=build_project_gaji_lock(source.clone(),true).unwrap();
        assert_eq!(supply.nodes()[0].content_identity,hex::decode(&lock.packages[0].package_sha256).unwrap());
        assert_eq!(supply.requirements(),&[("힘".to_owned(),supply.nodes()[0].node_identity.clone())]);
        assert_eq!(supply.verified_graph_identity(),crate::project_snapshot_identity::issue_verified_dependency_resolution_identity_v1(
            &crate::project_snapshot_identity::VerifiedDependencyResolutionInput {graph_verified:true,nodes:supply.nodes().to_vec()}).unwrap().identity);
        let different_project=saved_helper_test_owner(&source).unwrap();
        assert!(supply.verify_source_binding(&different_project).is_err(),"same bytes with a new authored owner is a different save request");
    }

    #[test]
    #[cfg(feature="v2-shared-modules")]
    fn saved_helper_verified_supply_rejects_stale_lock_and_forged_public_boundary() {
        let artifact=build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let mut resealed=artifact.clone();
        let source=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        let before=serde_json::to_vec(&source).unwrap();
        let mut stale=source.clone();
        stale.files.iter_mut().find(|f|f.path=="ddn.lock").unwrap().utf8_text.push_str("\n{}");
        let stale=saved_helper_test_owner(&stale).unwrap();
        assert!(verify_saved_dependency_supply(&stale).unwrap_err().starts_with("E_LOCK_HASH_MISMATCH"));
        // 설치한 봉인의 공개 이름만 바꾸면 잠그기 전에 내용 지문이 거부한다.
        let mut forged=source.clone();
        let metadata=forged.files.iter_mut().find(|f|f.path.ends_with("/artifact.detjson")).unwrap();
        let mut value:serde_json::Value=serde_json::from_str(&metadata.utf8_text).unwrap();
        value["public_symbols"][0]["external_name"]="없는공개값".into();
        metadata.utf8_text=serde_json::to_string(&value).unwrap();
        forged.files.retain(|f|f.path!="ddn.lock");
        assert_eq!(build_project_gaji_lock(forged,false).unwrap_err().code,"E_GAJI_MANIFEST_CONTENT_HASH");
        // 지문까지 다시 맞춘 봉인은 실제 원문의 드러냄과 견주어 거부한다.
        assert!(resealed.dependencies.is_empty());
        resealed.public_symbols[0].external_name="없는공개값".into();
        let content=gaji_lifecycle::gaji_content_sha256(&resealed.gaji_id,&resealed.version,
            &gaji_lifecycle::gaji_content_files(&resealed).unwrap(),&resealed.public_symbols,&BTreeMap::new(),&BTreeMap::new());
        let sealed=std::mem::replace(&mut resealed.content_sha256,content);
        let manifest=resealed.files.iter_mut().find(|f|f.path=="gaji.toml").unwrap();
        manifest.utf8_text=manifest.utf8_text.replace(&sealed,&resealed.content_sha256);
        manifest.byte_length=manifest.utf8_text.len();manifest.sha256=sha256_hex(manifest.utf8_text.as_bytes());
        resealed.package_sha256=local_gaji_artifact_package_hash(&resealed.files);
        let forged=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact:resealed})).unwrap().project_source;
        let forged=saved_helper_test_owner(&forged).unwrap();
        let error=verify_saved_dependency_supply(&forged).unwrap_err();
        assert!(error.contains("공개 경계"),"{error}");
        assert_eq!(serde_json::to_vec(&source).unwrap(),before);
    }

    #[test]
    #[cfg(all(windows,feature="v2-shared-modules"))]
    fn saved_helper_native_source_world_cold_matches_uninterrupted_run() {
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        use crate::runtime_surface as runtime;
        let artifact=build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let mut source=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        source.files.iter_mut().find(|f|f.path=="app/main.ddn").unwrap().utf8_text=
            "(힘=힘) 쓰임. 채비 { 횟수:바른수 := 0. }. 앱:움직씨 := { (매마디)마다 { 횟수 <- 횟수 + 1. 힘.속도 보여주기. 횟수 보여주기. }. }.".into();
        // The explicit consumer edit changes the graph, so generate the new
        // frozen lock with the existing owner before storing this fixture.
        source.files.retain(|f|f.path!="ddn.lock");
        let lock=build_project_gaji_lock(source.clone(),false).unwrap();
        source.files.push(VirtualProjectFileSource {path:"ddn.lock".into(),role:"lock".into(),utf8_text:to_canonical_json_line(&lock)});
        let project=ProjectArtifact::create(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),
            SourceSnapshot {root_path:Some(source.root_path.clone()),entry_path:source.entry_path.clone(),
                files:source.files.iter().map(|f|SourceFile {path:f.path.clone(),text:f.utf8_text.clone()}).collect()},String::new()).unwrap();
        let authored=project.save().unwrap();
        let mut nonce=[0;32];getrandom::fill(&mut nonce).unwrap();
        let root=std::env::temp_dir().join(format!("ddn-v2-helper-cold-{}",hex::encode(nonce)));
        std::fs::create_dir(&root).unwrap();
        let saved=runtime::save_initial_authored_source_native(&authored,&[1],&root).unwrap();
        let locator=saved.grant_locator.as_deref().unwrap();
        let session=runtime::begin_first_authored_source_native(&root,&saved.project_identity,locator,&saved.revision_identity,&saved.revision_integrity).unwrap();
        let mut retained=session.execute(1,0,None,None).unwrap().prepare(&[2]).unwrap().write_prepared().unwrap().commit().unwrap();
        let world=retained.saved_runtime_artifact().unwrap().to_owned();
        let bytes=crate::unit_wire::project_runtime_attachment::check_bytes(world.as_bytes()).unwrap();
        let restored=crate::unit_wire::project_runtime_attachment::restore_saved_runtime_payload(&bytes).unwrap();
        let baseline=runtime::run_authored_general_input_prefix(&restored.project().save().unwrap(),3,0,None,None).unwrap();
        let expected=baseline.summary()["state_hash"].clone();
        drop(baseline);drop(restored);drop(retained);
        let cold=runtime::resume_first_saved_source_world_native(&world,&[1],&[2],&root,locator,2).unwrap();
        assert_eq!(cold["state_hash"],expected);
        // The SQLite/raw source custody remains available without the original
        // folder, a package search, a network lookup, or a live source owner.
        assert!(root.join("source.sqlite3").exists() || std::fs::read_dir(&root).unwrap().next().is_some());
        println!("helper_cold_evidence={} state_hash={}",root.display(),expected);
    }

    #[test]
    #[cfg(feature="v2-shared-modules")]
    fn saved_helper_same_version_content_update_preserves_original() {
        let producer=sample_multifile_source();
        let artifact=build_local_gaji_artifact(extraction_request(producer.clone())).unwrap();
        let installed=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        let before=serde_json::to_vec(&installed).unwrap();
        let mut revised=producer;
        revised.files.iter_mut().find(|f|f.path=="lib/운동.ddn").unwrap().utf8_text="(속도=속도) 드러냄. 속도:바른수 := 9.".into();
        let changed=build_local_gaji_artifact(extraction_request(revised)).unwrap();
        let error=build_gaji_lifecycle_plan(lifecycle_request(installed.clone(),
            GajiLifecycleOperation::Update {alias:"힘".into(),artifact:changed})).unwrap_err();
        assert_eq!(error.code,"E_GAJI_ARTIFACT_PACKAGE_HASH");
        assert_eq!(serde_json::to_vec(&installed).unwrap(),before);
    }

    #[test]
    #[cfg(all(windows,feature="v2-shared-modules"))]
    fn saved_helper_native_ab_explicit_revision_update_preserves_other_branch() {
        use crate::authored_project::{self,ProjectArtifact,SourceSnapshot,SourceFile};
        use crate::runtime_surface as runtime;
        let producer=sample_multifile_source();
        let first=build_local_gaji_artifact(extraction_request(producer.clone())).unwrap();
        let make_source=|offset| {
            let mut source=gaji_consumer_source(Some("힘"));
            source.files.iter_mut().find(|f|f.path=="app/main.ddn").unwrap().utf8_text=format!(
                "(힘=힘) 쓰임. 앱:움직씨 := {{ (매마디)마다 {{ (힘.속도 + {offset}) 보여주기. }} }}.");
            build_gaji_lifecycle_plan(lifecycle_request(source,
                GajiLifecycleOperation::Install {alias:"힘".into(),artifact:first.clone()})).unwrap().project_source
        };
        let a1=make_source(0);let b1=make_source(1);
        let snapshot=|source:&VirtualProjectSource|SourceSnapshot {root_path:Some(source.root_path.clone()),entry_path:source.entry_path.clone(),
            files:source.files.iter().map(|f|SourceFile {path:f.path.clone(),text:f.utf8_text.clone()}).collect()};
        let authored=|source:&VirtualProjectSource|ProjectArtifact::create(crate::ddn_runtime::V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),snapshot(source),String::new()).unwrap().save().unwrap();
        let a_raw=authored(&a1);let b_raw=authored(&b1);
        let mut nonce=[0;32];getrandom::fill(&mut nonce).unwrap();
        let root=std::env::temp_dir().join(format!("ddn-v2-helper-ab-{}",hex::encode(nonce)));
        let a_root=root.join("A");let b_root=root.join("B");std::fs::create_dir_all(&a_root).unwrap();std::fs::create_dir_all(&b_root).unwrap();
        let a_saved=runtime::save_initial_authored_source_native(&a_raw,&[1],&a_root).unwrap();
        let b_saved=runtime::save_initial_authored_source_native(&b_raw,&[1],&b_root).unwrap();
        assert_ne!(a_saved.project_identity,b_saved.project_identity);
        let a_locator=a_saved.grant_locator.as_deref().unwrap();let b_locator=b_saved.grant_locator.as_deref().unwrap();
        let execute=|root:&std::path::Path,saved:&runtime::NativeSourceRevisionReadback| {
            let mut run=runtime::begin_first_authored_source_native(root,&saved.project_identity,saved.grant_locator.as_deref().unwrap(),&saved.revision_identity,&saved.revision_integrity)
                .unwrap().execute(1,0,None,None).unwrap().prepare(&[2]).unwrap().write_prepared().unwrap().commit().unwrap();
            let world=run.saved_runtime_artifact().unwrap().to_owned();let summary=run.summary().unwrap().clone();(world,summary)
        };
        let (a_world,a_summary)=execute(&a_root,&a_saved);let (b_world,b_summary)=execute(&b_root,&b_saved);
        assert_eq!(a_summary["output_display"]["texts"],serde_json::json!(["7"]));
        assert_eq!(b_summary["output_display"]["texts"],serde_json::json!(["8"]));
        let before_b=serde_json::to_vec(&b1).unwrap();
        let mut revised=producer;
        revised.files.iter_mut().find(|f|f.path=="lib/운동.ddn").unwrap().utf8_text="(속도=속도) 드러냄. 속도:바른수 := 9.".into();
        let mut request=extraction_request(revised);request.version="2.0.0".into();
        let second=build_local_gaji_artifact(request).unwrap();
        let a2=build_gaji_lifecycle_plan(lifecycle_request(a1,
            GajiLifecycleOperation::Update {alias:"힘".into(),artifact:second.clone()})).unwrap().project_source;
        let updated=authored_project::operate("update",&serde_json::json!({"original_json":a_raw,"source_snapshot":snapshot(&a2)}).to_string()).unwrap();
        let selection=runtime::native_authoring_selection(&a_root,&a_saved.project_identity,a_locator,&a_raw).unwrap();
        let mut stale=a2.clone();stale.files.iter_mut().find(|f|f.path=="ddn.lock").unwrap().utf8_text.push_str("\n{}");
        let stale=authored_project::operate("update",&serde_json::json!({"original_json":a_raw,"source_snapshot":snapshot(&stale)}).to_string()).unwrap();
        let error=runtime::save_changed_authored_source_native(&stale,&a_raw,&[3],&a_root,a_locator,&selection).err().unwrap();
        assert_eq!(runtime::native_authoring_selection(&a_root,&a_saved.project_identity,a_locator,&a_raw).unwrap(),selection);
        let a_new=runtime::save_changed_authored_source_native(&updated,&a_raw,&[3],&a_root,a_locator,&selection).unwrap();
        let reopened=runtime::read_changed_authored_source_native(&a_root,&a_saved.project_identity,a_locator,&updated).unwrap();
        assert_eq!(a_new.revision_integrity,reopened.revision_integrity);
        let new_selection=runtime::native_authoring_selection(&a_root,&a_saved.project_identity,a_locator,&updated).unwrap();
        let mut a_new_world=runtime::begin_new_authored_source_native(&a_root,&a_saved.project_identity,a_locator,&updated,&new_selection).unwrap()
            .execute(1,0,None,None).unwrap().prepare(&[4]).unwrap().write_prepared().unwrap().commit().unwrap();
        assert_eq!(a_new_world.summary().unwrap()["output_display"]["texts"],serde_json::json!(["9"]));
        let a_new_artifact=a_new_world.saved_runtime_artifact().unwrap().to_owned();drop(a_new_world);
        let a_cold=runtime::resume_first_saved_source_world_native(&a_new_artifact,&[3],&[4],&a_root,a_locator,1).unwrap();
        assert_eq!(a_cold["output_display"]["texts"],serde_json::json!(["9","9"]));
        let b_cold=runtime::resume_first_saved_source_world_native(&b_world,&[1],&[2],&b_root,b_locator,1).unwrap();
        assert_eq!(b_cold["output_display"]["texts"],serde_json::json!(["8","8"]));
        assert_eq!(serde_json::to_vec(&b1).unwrap(),before_b);
        let b2=build_gaji_lifecycle_plan(lifecycle_request(b1,
            GajiLifecycleOperation::Update {alias:"힘".into(),artifact:second})).unwrap().project_source;
        let b_updated=authored_project::operate("update",&serde_json::json!({"original_json":b_raw,"source_snapshot":snapshot(&b2)}).to_string()).unwrap();
        let b_selection=runtime::native_authoring_selection(&b_root,&b_saved.project_identity,b_locator,&b_raw).unwrap();
        runtime::save_changed_authored_source_native(&b_updated,&b_raw,&[3],&b_root,b_locator,&b_selection).unwrap();
        let b_selection=runtime::native_authoring_selection(&b_root,&b_saved.project_identity,b_locator,&b_updated).unwrap();
        let b_new=runtime::begin_new_authored_source_native(&b_root,&b_saved.project_identity,b_locator,&b_updated,&b_selection).unwrap()
            .execute(1,0,None,None).unwrap().prepare(&[4]).unwrap().write_prepared().unwrap().commit().unwrap();
        assert_eq!(b_new.summary().unwrap()["output_display"]["texts"],serde_json::json!(["10"]));
        assert!(!a_world.is_empty());
        println!("helper_AB_native_evidence={} A=7->9 B=8->8->10 stale_save_head_unchanged=true cause={}",root.display(),error);
    }

    #[test]
    #[cfg(feature="v2-shared-modules")]
    fn saved_helper_unknown_requirements_remain_explicitly_unsupported() {
        let mut artifact=build_local_gaji_artifact(extraction_request(sample_multifile_source())).unwrap();
        let manifest=artifact.files.iter_mut().find(|file|file.path=="gaji.toml").unwrap();
        manifest.utf8_text=manifest.utf8_text.replace("D-STRICT","UNKNOWN");
        manifest.byte_length=manifest.utf8_text.len();manifest.sha256=sha256_hex(manifest.utf8_text.as_bytes());
        artifact.package_sha256=local_gaji_artifact_package_hash(&artifact.files);
        let source=build_gaji_lifecycle_plan(lifecycle_request(gaji_consumer_source(Some("힘")),
            GajiLifecycleOperation::Install {alias:"힘".into(),artifact})).unwrap().project_source;
        let owned=saved_helper_test_owner(&source).unwrap();
        let error=verify_saved_dependency_supply(&owned).unwrap_err();
        assert!(error.starts_with("E_SAVED_PROJECT_EXTERNAL_SUPPLY_REQUIRED"),"{error}");
        assert!(error.contains("추가 요구"),"{error}");
        assert!(crate::project_snapshot_identity::current::issue_saved_project(&owned).is_err());
    }

    #[test]
    fn c3_entry_public_observation_is_a_declaration_not_startup_execution() {
        let mut source=sample_multifile_source();
        let main=source.files.iter_mut().find(|file|file.path=="app/main.ddn").unwrap();
        main.utf8_text="채비 { 값:바른수 := 1. }. 앱:움직씨 := { 값 <- 값 + 1. 7 보여주기. }. (거리:값 * 1@m, 완료:거짓) 내보임. 보기 := (열들=차림[관찰.완료,관찰.거리]) 표준보기.결과표.".into();
        let prepared=prepare_authored_execution(source.clone()).unwrap();
        assert!(prepared.source.contains("(거리:값 * 1@m, 완료:거짓) 내보임."));
        let actual=build_project_run_summary(source.clone(),"앱",false,false).unwrap();
        assert_eq!(actual.runtime_output_log_texts,vec!["7"]);
        source.files.iter_mut().find(|file|file.path=="app/main.ddn").unwrap().utf8_text.push_str(" 9 보여주기.");
        assert_eq!(prepare_authored_execution(source).unwrap_err().code,"E_PROJECT_TOP_LEVEL_EXECUTION");
    }
    #[test]
    fn c3_dependency_observation_cannot_become_entry_owned_by_linking() {
        let mut source=sample_multifile_source();
        let dependency=source.files.iter_mut().find(|file|file.path!="app/main.ddn"&&file.role=="ddn_source").unwrap();
        dependency.utf8_text.push_str(" (거리:2@m) 내보임.");
        assert_eq!(prepare_authored_execution(source).unwrap_err().code,"E_PROJECT_TOP_LEVEL_EXECUTION");
    }

    #[test]
    fn lock_admission_is_independent_of_inspection_and_build_features() {
        // Exact existing LSP project input; do not regenerate its lock to pass.
        let artifact: serde_json::Value = serde_json::from_str(include_str!("../../tests/fixtures/v2_helper_source.json")).unwrap();
        let snapshot = &artifact["source_snapshot"];
        let root = snapshot["root_path"].as_str().unwrap();
        let root_text = snapshot["files"].as_array().unwrap().iter().find(|f| f["path"].as_str() == Some(root)).unwrap()["text"].as_str().unwrap();
        let metadata = v25_package_metadata_roles(root_text).unwrap();
        let source = VirtualProjectSource {
            schema: VIRTUAL_PROJECT_SOURCE_SCHEMA.into(),
            kind: Some(LOCAL_PROJECT_TREE_KIND.into()), package_hash: None,
            root_path: root.into(), entry_path: snapshot["entry_path"].as_str().unwrap().into(),
            files: snapshot["files"].as_array().unwrap().iter().map(|file| {
                let path = file["path"].as_str().unwrap();
                VirtualProjectFileSource { path: path.into(),
                    role: if path == root { "root".into() } else { metadata.get(path).cloned().unwrap_or_else(|| "ddn_source".into()) },
                    utf8_text: file["text"].as_str().unwrap().into() }
            }).collect(),
        };
        let original = serde_json::to_vec(&source).unwrap();
        let expected_lock = build_project_gaji_lock(source.clone(), true).unwrap();
        let mut stale = source.clone();
        let entry = stale.files.iter_mut().find(|f| f.path == snapshot["entry_path"].as_str().unwrap()).unwrap();
        assert!(entry.utf8_text.contains("횟수 + 1"));
        entry.utf8_text = entry.utf8_text.replace("횟수 + 1", "횟수 + 2");
        let mut missing = source.clone(); missing.files.retain(|f| f.path != "ddn.lock");
        // 가지의 고정을 손댄 잠금은 언제나 막는다.
        let mut forged = source.clone();
        let lock_file = forged.files.iter_mut().find(|f| f.path == "ddn.lock").unwrap();
        let pin = &expected_lock.packages[0].package_sha256;
        assert!(lock_file.utf8_text.contains(pin.as_str()));
        lock_file.utf8_text = lock_file.utf8_text.replace(pin.as_str(), &"0".repeat(64));
        for inspect in [false, true] {
            let prepared = build_project_prepare_link(source.clone(), "", false, inspect).unwrap();
            assert!(prepared.lock_required);
            assert_eq!(prepared.lock_inspected, inspect);
            assert_eq!(prepared.verified_lock.as_ref().unwrap().lock_sha256, expected_lock.lock_sha256);
            build_project_run_summary(source.clone(), "", false, inspect).unwrap();
            // 내 원문을 고친 것은 실행이 받고, 답은 다시 잠근 것과 같다. 잠금검사는 막는다.
            if !inspect {
                let mut relocked = stale.clone(); relocked.files.retain(|f| f.path != "ddn.lock");
                let fresh = build_project_gaji_lock(relocked, false).unwrap();
                let prepared = build_project_prepare_link(stale.clone(), "", false, false).unwrap();
                assert_eq!(prepared.verified_lock.as_ref().unwrap().lock_sha256, fresh.lock_sha256);
                build_project_run_summary(stale.clone(), "", false, false).unwrap();
            }
            for (candidate, code) in [(if inspect { &stale } else { &forged }, "E_LOCK_HASH_MISMATCH"), (&missing, "E_LOCK_MISSING")] {
                let before = serde_json::to_vec(candidate).unwrap();
                assert_eq!(build_project_prepare_link(candidate.clone(), "", false, inspect).unwrap_err().code, code);
                assert_eq!(build_project_run_summary(candidate.clone(), "", false, inspect).unwrap_err().code, code);
                assert_eq!(serde_json::to_vec(candidate).unwrap(), before);
            }
        }
        assert_eq!(serde_json::to_vec(&source).unwrap(), original);
    }
