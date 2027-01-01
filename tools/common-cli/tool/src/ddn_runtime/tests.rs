
    use super::*;

    #[test]
    fn completed_range_record_assertion_survive_one_or_many_work_slices() {
        let prefix = r#"
            (처음:바른수) 더하기:바른수:셈씨 := {
                (항목) 차림[1,2,3]에 대해 {
                    길잇값:바른수 := ((("abcdefgh", 20) 되풀이하기) 코드점수).
                }.
                더하기 <- 처음 + 3.
            }.
        "#;
        let cases = [
            "범위값 := (시작=8, 끝앞=0, 간격=-2) 범위짓기. ((처음=1) 더하기) 보여주기. 범위값 보여주기.",
            "(짝:(바른수,바른수), 수:바른수) 포장:묶음씨 := {}. 포장값 := (짝=(1,2), 수=7) 포장. ((처음=1) 더하기) 보여주기. 포장값.짝 보여주기.",
            "판정 := 세움{ { 1 >= 0 }인것 바탕으로(물림) 아니면 { 없음. }. }. ((처음=1) 더하기) 보여주기. 판정 보여주기.",
        ];
        for body in cases {
            let source = format!("{prefix}\n{body}");
            let program = DdnProgram::from_v25_source(&source, "paused-completed-values.ddn").unwrap();
            let world = NuriWorld::new();
            let input = empty_input();
            let defaults = HashMap::new();
            let mut whole = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME);
            let reference = whole.run_update(&world, &input, &defaults).unwrap();
            assert_eq!(whole.ordinary_slice_budget.as_ref().unwrap().renewals(), 0);
            let limits = StandardResourceLimitsV1 { slice_work_cost: 30, ..StandardResourceLimitsV1::CANDIDATE };
            let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
            let resumed = sliced.run_update(&world, &input, &defaults).unwrap();
            assert!(sliced.ordinary_slice_budget.as_ref().unwrap().renewals() > 1, "{body}");
            assert_eq!(reference.work_cost.cost_table, resumed.work_cost.cost_table);
            assert_eq!(reference.work_cost.counters, resumed.work_cost.counters);
            assert_eq!(reference.display_outputs, resumed.display_outputs);
            assert_eq!(format!("{:?}", reference.patch.ops), format!("{:?}", resumed.patch.ops));
        }
    }
    #[test]
    fn a_selected_item_reads_the_named_collection_without_changing_answers_or_work() {
        let cases = [
            "가로 := 차림[2, 0, 1]. 가로[가로[가로[0]]] 보여주기.",
            "장부 := (\"가\", 1, \"나\", 2) 짝맞춤. 장부[\"나\"] 보여주기.",
            "꾸 := (3, 1, 4). 꾸[2] 보여주기.",
            "묶 := 차림[차림[1, 2], 차림[3, 4]]. 묶[1][0] 보여주기.",
            "채비 { 가로 := 차림[2, 0, 1]. }. 가로[가로[0]] <- 가로[1] + 5. 가로 보여주기.",
        ];
        for body in cases {
            let program = DdnProgram::from_v25_source(body, "shared-selection.ddn").unwrap();
            let (world, input, defaults) = (NuriWorld::new(), empty_input(), HashMap::new());
            let reference = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME).run_update(&world, &input, &defaults).unwrap();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
            let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
            let resumed = sliced.run_update(&world, &input, &defaults).unwrap();
            assert!(sliced.ordinary_slice_budget.as_ref().unwrap().renewals() > 1, "{body}");
            assert_eq!(reference.work_cost.counters, resumed.work_cost.counters, "{body}");
            assert_eq!(reference.display_outputs, resumed.display_outputs, "{body}");
            assert_eq!(format!("{:?}", reference.patch.ops), format!("{:?}", resumed.patch.ops), "{body}");
        }
    }

    #[test]
    fn adding_to_a_list_keeps_other_names_the_work_and_a_resumed_run_the_same() {
        for (source, wanted) in [
            ("처음 := 차림[1, 2]. 별칭 := 처음. 처음 <- (처음, 3) 추가. 별칭 보여주기. 처음 보여주기.", vec!["차림[1, 2]", "차림[1, 2, 3]"]),
            ("처음 := 차림[1, 2]. 다음 := (처음, 3) 추가. 처음 보여주기. 다음 보여주기.", vec!["차림[1, 2]", "차림[1, 2, 3]"]),
            ("처음 := 차림[1, 2]. (처음, 3) 추가. 처음 보여주기.", vec!["차림[1, 2]"]),
            ("빈것:(바른수)차림 := 차림[]. 빈것 <- (빈것, 7) 추가. 빈것 보여주기.", vec!["차림[7]"]),
            ("안 := 차림[1]. 밖 := 차림[안]. 밖 <- (밖, 안) 추가. 안 <- (안, 2) 추가. 밖 보여주기. 안 보여주기.", vec!["차림[차림[1], 차림[1]]", "차림[1, 2]"]),
            ("글들 := 차림[\"가\"]. 글들 <- (요소=\"나\", 차림=글들) 추가. 글들 보여주기.", vec!["차림[가, 나]"]),
            ("채비 { 줄 := 차림[1]. }. (수:바른수) 늘리기:움직씨 := { 마치면 (((줄) 길이) < 3) 아니면 물림. 줄 <- (줄, 수) 추가. }. (3) 늘리기. (4) 늘리기 안되면 { \"못\" 보여주기. }. 줄 보여주기.", vec!["못", "차림[1, 3]"]),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(wanted), "{source}");
        }
        // The guard and the copy still count each item: two visits an item, one for the list, one for the new value.
        let visits = |length: usize, line: &str| {
            let items = (0..length).map(|item| item.to_string()).collect::<Vec<_>>().join(", ");
            let program = DdnProgram::from_v25_source(&format!("줄 := 차림[{items}]. {line} 0 보여주기."), "list-add-work.ddn").unwrap();
            DdnRunner::new(program, DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
                .unwrap().work_cost.counters.collection_tensor_element_visits
        };
        for (length, wanted) in [(8, 18), (40, 82)] {
            assert_eq!(visits(length, "줄 <- (줄, 7) 추가.") - visits(length, "줄 <- 줄."), wanted);
        }
        let program = DdnProgram::from_v25_source("채비 { 줄 := 차림[1]. }. 줄 <- (줄, 2) 추가. 줄 <- (줄, 3) 추가. 줄 보여주기.", "list-add-slices.ddn").unwrap();
        let (world, input, defaults) = (NuriWorld::new(), empty_input(), HashMap::new());
        let whole = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME).run_update(&world, &input, &defaults).unwrap();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
        let resumed = sliced.run_update(&world, &input, &defaults).unwrap();
        assert!(sliced.ordinary_slice_budget.as_ref().unwrap().renewals() > 1);
        assert_eq!(whole.work_cost.counters, resumed.work_cost.counters);
        assert_eq!(whole.display_outputs, resumed.display_outputs);
        assert_eq!(format!("{:?}", whole.patch.ops), format!("{:?}", resumed.patch.ops));
    }

    #[test]
    fn reading_a_list_item_still_visits_every_item_for_the_scene_refusal() {
        let visits = |length: usize| {
            let items = (0..length).map(|item| item.to_string()).collect::<Vec<_>>().join(", ");
            let work = |tail: &str| {
                let program = DdnProgram::from_v25_source(&format!("가로 := 차림[{items}]. {tail} 보여주기."), "list-item-work.ddn").unwrap();
                DdnRunner::new(program, DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
                    .unwrap().work_cost.counters.collection_tensor_element_visits
            };
            work("가로[0]") - work("0")
        };
        assert_eq!(visits(40) - visits(8), 32);
        let refused = "점 := (중심=차림[1, 2], 반지름=1) 표준장면.원. 점들 := 차림[점, 점]. 하나 := 점들[0].";
        let program = DdnProgram::from_v25_source(refused, "list-item-scene.ddn").unwrap();
        let error = DdnRunner::new(program, DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err().expect("a scene is not read out of a list");
        assert!(format!("{error:?}").contains("E_SCENE_OPERATION_UNSUPPORTED"));
    }

    #[test]
    fn registered_pause_value_requires_the_actual_source_catalog() {
        use super::paused_view::PausedViewSource;
        use super::value_bridge::save_paused_runtime_value;
        let source = "명찰:이름씨 := { 이름:글. }. ((이름=\"철수\")인 명찰) 보여주기.";
        let mut program = DdnProgram::from_v25_source(source, "registered-source.ddn").unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let expression = program.program.root_stmts.iter().find_map(|statement| match statement {
            Stmt::Show { expr, .. } => Some(expr),
            _ => None,
        }).expect("actual source-owned constructor");
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let value = context.eval_expr(&mut ValueBindings::default(), expression).unwrap();
        assert!(matches!(value, Value::NominalValueV1(_)));
        let saved = save_paused_runtime_value(&value).unwrap();
        let owner = PausedViewSource { program: Some(&program), ordinary: false, assets: None, subject: None };
        assert_eq!(owner.restore(&saved).unwrap(), value);
        assert!(PausedViewSource::default().restore(&saved).is_err());
        let mut other = DdnProgram::from_v25_source(
            "명찰:이름씨 := { 번호:바른수. }. 표 := (번호=3)인 명찰.", "registered-source.ddn",
        ).unwrap();
        other.prepare_temporary_source_execution().unwrap();
        let foreign = PausedViewSource { program: Some(&other), ordinary: false, assets: None, subject: None };
        assert!(foreign.restore(&saved).is_err());
    }

    #[test]
    fn registered_values_without_subjects_survive_work_slice_handoffs() {
        let prefix = r#"
            명찰:이름씨 := { 이름:글. }.
            (명찰값:명찰) 포장:묶음씨 := {}.
            (처음:바른수) 더하기:바른수:셈씨 := {
                (항목) 차림[1,2,3]에 대해 {
                    길잇값:바른수 := ((("abcdefgh", 20) 되풀이하기) 코드점수).
                }.
                더하기 <- 처음 + 3.
            }.
        "#;
        let cases = [
            "표:명찰 := (이름=\"철수\")인 명찰. ((처음=1) 더하기) 보여주기. 표.이름 보여주기.",
            "매마디:움직씨 := { 표:명찰 := (이름=\"철수\")인 명찰. 묶음 := (명찰값=표) 포장. ((처음=1) 더하기) 보여주기. 묶음.명찰값.이름 보여주기. }.",
            "매마디:움직씨 := { 이름표 := #철수. ((처음=1) 더하기) 보여주기. 이름표 보여주기. }.",
        ];
        for body in cases {
            let source = format!("{prefix}\n{body}");
            let mut program = DdnProgram::from_v25_source(&source, "registered-slice.ddn").unwrap();
            program.prepare_temporary_source_execution().unwrap();
            assert!(program.temporary_subject_bootstrap.is_none());
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = empty_input();
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let reference = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME).run_update(&world, &input, &defaults).unwrap();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 30, ..StandardResourceLimitsV1::CANDIDATE };
            let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
            let mut pauses = 0;
            let output = loop {
                if let Some(candidate) = sliced.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    break sliced.commit_prepared_update(candidate, None).unwrap();
                }
                pauses += 1;
                assert!(pauses < 300);
                assert_eq!(world.state_hash(), parent);
            };
            assert!(pauses > 1);
            assert_eq!(reference.display_outputs, output.display_outputs);
            assert_eq!(reference.work_cost.cost_table, output.work_cost.cost_table);
            assert_eq!(reference.work_cost.counters, output.work_cost.counters);
            assert_eq!(format!("{:?}", reference.patch.ops), format!("{:?}", output.patch.ops));
        }
    }

    #[test]
    fn subject_frozen_view_and_retirement_survive_work_slice_handoffs() {
        let prefix = r#"
            병사:임자 := { 이름:글. }.
            (처음:바른수) 더하기:바른수:셈씨 := {
                (항목) 차림[1,2,3]에 대해 {
                    길잇값:바른수 := ((("abcdefgh", 20) 되풀이하기) 코드점수).
                }.
                더하기 <- 처음 + 3.
            }.
        "#;
        for retire in ["", "(대상=표적) 폐기하기."] {
            let source = format!(r#"{prefix}
                매마디:움직씨 := {{
                    철수:병사 := (이름="철수")인 병사.
                    표적:(병사)가리킴 := 철수 가리키기.
                    읽은것:(병사,가리킴안됨)맺음 := 표적 읽기.
                    {retire}
                    읽은것에 따라 {{
                        (병사,가리킴안됨)맺음.$잘됨(값)이면 {{ ((처음=1) 더하기) 보여주기. 값.이름 보여주기. }}.
                        (병사,가리킴안됨)맺음.$안됨(까닭)이면 {{ "실패" 보여주기. }}.
                    }}.
                }}.
            "#);
            let mut program = DdnProgram::from_v25_source(&source, "subject-slice.ddn").unwrap();
            program.prepare_temporary_source_execution().unwrap();
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = empty_input();
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let reference = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME).run_update(&world, &input, &defaults).unwrap();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 30, ..StandardResourceLimitsV1::CANDIDATE };
            let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
            let mut pauses = 0;
            let output = loop {
                if let Some(candidate) = sliced.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    break sliced.commit_prepared_update(candidate, None).unwrap();
                }
                pauses += 1;
                assert!(pauses < 300);
                assert_eq!(world.state_hash(), parent);
            };
            assert!(pauses > 1);
            assert_eq!(reference.display_outputs, output.display_outputs);
            assert_eq!(reference.work_cost.cost_table, output.work_cost.cost_table);
            assert_eq!(reference.work_cost.counters, output.work_cost.counters);
            assert_eq!(format!("{:?}", reference.patch.ops), format!("{:?}", output.patch.ops));
        }
    }

    #[test]
    fn source_provider_reference_survives_one_or_many_work_slices() {
        let prefix = r#"
            (처음:바른수) 더하기:바른수:셈씨 := {
                (항목) 차림[1,2,3]에 대해 {
                    길잇값:바른수 := ((("abcdefgh", 20) 되풀이하기) 코드점수).
                }.
                더하기 <- 처음 + 3.
            }.
        "#;
        let cases = [
            "((고정본=(() 원문고정본.현재), 자리=((처음=1) 더하기)) 원문고정본.바이트) 보여주기.",
            "((자리=((처음=1) 더하기), 고정본=(() 원문고정본.현재)) 원문고정본.바이트) 보여주기.",
            "((고정본=(() 원문고정본.현재)) 원문고정본.바이트길이) 보여주기. ((처음=1) 더하기) 보여주기.",
        ];
        for body in cases {
            let source = format!("{prefix}\n{body}");
            let program = DdnProgram::from_v25_source(&source, "source-provider-slice.ddn").unwrap();
            let world = NuriWorld::new();
            let input = empty_input();
            let defaults = HashMap::new();
            let mut whole = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME);
            let reference = whole.run_update(&world, &input, &defaults).unwrap();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 30, ..StandardResourceLimitsV1::CANDIDATE };
            let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
            let resumed = sliced.run_update(&world, &input, &defaults).unwrap();
            assert!(sliced.ordinary_slice_budget.as_ref().unwrap().renewals() > 1, "{body}");
            assert_eq!(reference.work_cost.cost_table, resumed.work_cost.cost_table);
            assert_eq!(reference.work_cost.counters, resumed.work_cost.counters);
            assert_eq!(reference.display_outputs, resumed.display_outputs);
            assert_eq!(format!("{:?}", reference.patch.ops), format!("{:?}", resumed.patch.ops));
        }
    }

    #[test]
    fn equation_inputs_same_helper_checks_both_sides_and_constants() {
        let helper=include_str!("../../tests/fixtures/lib/tool/student_equation_helper.ddn");
        for (left,right,answer) in [("2*x","x+3","3"),("5*x","x+2","1/2"),
            ("y+3","7","4"),("7","x+3","4"),("x-x+2*x","4","2"),("3*x","1","1/3")] {
            let source=format!("{helper}\n((수식{{{left}}} =:= 수식{{{right}}}) 풀어검산하기) 보여주기.");
            let program=DdnProgram::from_v25_source(&source,"equation-inputs.ddn").unwrap();
            let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
            let text=&output.display_outputs.last().unwrap().text;
            assert!(text.contains("검산: 참")&&text.contains(&format!("값={answer}")),"{source}\n{text}");
        }
    }

    #[test]
    fn equation_inputs_preserve_exact_values_and_required_variable_sets() {
        let formula=|raw:&str|Formula{raw:raw.into(),dialect:FormulaDialect::Ascii,explicit_tag:true};
        for (left,right,name,num,den,left_has,right_has) in [
            ("2*x","x+3","x",3,1,true,true), ("y+3","7","y",4,1,true,false),
            ("7","x+3","x",4,1,false,true),("x-x+2*x","4","x",2,1,true,false),
            ("3*x","1","x",1,3,true,false)] {
            let Value::Pack(ref relation)=make_relation_pack(formula(left),formula(right)) else{unreachable!()};
            let Value::Pack(ref result)=eval_relation_solve_result(&[relation.clone()]).unwrap() else{unreachable!()};
            for (field,present) in [("왼쪽입력",left_has),("오른쪽입력",right_has)] {
                let Value::Pack(inputs)=&result[field] else{panic!("{field}")};
                assert_eq!(inputs.len(),usize::from(present));
                if present {
                    let exact=exact_numeric_from_value(&inputs[name]).unwrap().unwrap();
                    assert_eq!(exact.value,BigRational::new(BigInt::from(num),BigInt::from(den)));
                }
            }
        }
        for (left,right) in [("x+1","x+2"),("x+1","x+1"),("x^3","1")] {
            let Value::Pack(ref relation)=make_relation_pack(formula(left),formula(right)) else{unreachable!()};
            let Value::Pack(ref result)=eval_relation_solve_result(&[relation.clone()]).unwrap() else{unreachable!()};
            assert!(!result.contains_key("왼쪽입력")&&!result.contains_key("오른쪽입력"));
        }
    }
    #[test]
    fn equation_inputs_saved_project_restores_only_with_source_custody() {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        let root = "(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\")], 시작=(모듈=앱, 정의=실행)) 얽음.\n";
        let body="채비 { 관계 := 수식{3*x} =:= 수식{1}. 결과 := (관계) 방정식풀기. }. 실행:움직씨 := { 결과 보여주기. }.";
        let artifact=ProjectArtifact::create("v1-core-v25".into(),SourceSnapshot{
            root_path:Some("root.ddn".into()),entry_path:"app/main.ddn".into(),files:vec![
                SourceFile{path:"root.ddn".into(),text:root.into()},SourceFile{path:"app/main.ddn".into(),text:body.into()}]
        },String::new()).unwrap();
        let saved=artifact.save().unwrap();
        let owned=crate::project_revision_envelope_supply::admit_fresh_authored_project(saved.as_bytes()).unwrap();
        let make_runner=|| {
            let program=DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(),ParseMode::Strict,AgeTarget::Age3).unwrap();
            let mut runner=DdnRunner::new(program,"실행");runner.configure_project_entry("실행").unwrap();runner
        };
        let mut runner=make_runner();
        assert!(runner.tuple_type_plan.equation_result("결과"),"{:?}; {:?}",runner.tuple_type_plan,runner.program.numeric_constraint_plan);
        let output=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        let mut world=DetNuri::new();
        world.apply_patch(&output.patch,0,&mut ddonirang_core::signals::VecSignalSink::default());
        let snapshot=crate::runtime_surface::runtime_state_snapshot(&world,Vec::new(),1)["resources"].clone();
        let raw=crate::unit_wire::serialize_resource_snapshot_json(&snapshot);
        let parsed=crate::unit_wire::parse_snapshot_json(&raw).unwrap();
        let mut restored=NuriWorld::new();
        assert!(crate::unit_wire::restore_world_resources_snapshot(&mut restored,&parsed).is_err());
        let mut reopened=make_runner();
        let plan=reopened.saved_tuple_restore_plan().unwrap();
        crate::unit_wire::restore_world_resources_with_tuple_plan(&mut restored,&parsed,Some(&plan)).unwrap();
        assert_eq!(restored.state_hash(),world.world().state_hash());
        let output=reopened.run_update(&restored,&empty_input(),&HashMap::new()).unwrap();
        assert!(output.display_outputs.last().unwrap().text.contains("값=1/3"));
        let value=world.world().get_resource_value("결과").unwrap();
        let unrelated=SavedTupleRestorePlan{plan:crate::tuple_saved_type_plan::TupleSavedTypePlan::default(),source_records:Vec::new(), ordinary_scalar_only:false, allows_work_end:false};
        assert!(unrelated.admit_resource("결과",&value).is_err());
        let mut altered=equation_saved_value::decode(&value).unwrap();
        let Value::Pack(fields)=&mut altered else{panic!("result")};
        let Some(Value::Pack(inputs))=fields.get_mut("왼쪽입력") else{panic!("inputs")};
        inputs.insert("x".into(),make_rational_pack_from_big_rational(&BigRational::from_integer(2.into())));
        assert!(equation_saved_value::encode(&altered).is_err());
    }

    #[test]
    fn learning_formula_errors_preserve_innermost_source_range() {
        for newline in ["\n","\r\n"] {
            for (body,marker,reason) in [
                ("(수식{x+1} 해서 () 풀기) 보여주기.","() 풀기","주입 키가 누락"),
                ("(수식{7} 해서 (x=4) 풀기) 보여주기.","(x=4) 풀기","수식에 없는 이름"),
                ("((수식{sin(x)} =:= 수식{0}) 방정식풀기) 보여주기.","방정식풀기","E_SYMBOLIC_PARSE"),
                ("결과 := (수식{x} =:= 수식{1}) 방정식풀기.\n(수식{1/(x-x)} 해서 (주입=결과.왼쪽입력) 풀기) 보여주기.","(주입=결과.왼쪽입력) 풀기","0"),
            ] {
                let source=format!("// 한글 🍎{newline}{newline}{}",body.replace('\n',newline));
                let program=DdnProgram::from_v25_source(&source,"학습_진단.ddn").unwrap();
                let error=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                    .run_update_diagnostic(&NuriWorld::new(),&empty_input(),&HashMap::new()).err().expect("actual runtime rejection");
                let (_,message,span)=error.diagnostic_parts();
                assert!(message.contains(reason),"{message}");
                let (start,end)=span.expect("source range retained");
                let slice=source.get(start..end).expect("UTF-8 boundary");
                assert!(slice.contains(marker),"{slice:?}: {message}");
                assert!(!slice.contains("보여주기")&&!slice.contains("🍎"),"outer call must not replace inner source: {slice}");
            }
        }
    }

    // The authored helper is ordinary DDN; no test-side lowering.
    const EXACT_FORMULA_STUDENT_HELPER:&str=r#"
(관계:묶음~을) 풀어검산하다{풀어검산하}:묶음:셈씨 := {
    결과 := (관계) 방정식풀기.
    (결과.__풀이결과종류 == "성공")이면 {
        확인 := (관계.왼쪽 해서 (x=결과.값) 풀기) == (관계.오른쪽 해서 () 풀기).
        풀어검산하다 <- (풀이: 결과, 검산: 확인).
    } 아니면 {
        풀어검산하다 <- (풀이: 결과).
    }.
}.
"#;
    #[test]
    fn exact_formula_student_helper_preserves_fraction_answers() {
        let helper=EXACT_FORMULA_STUDENT_HELPER;
        for (left,right,answer) in [("2*x","1","1/2"),("3*x","1","1/3"),("x+3","7","4")] {
            let source=format!("{helper}\n((수식{{{left}}} =:= 수식{{{right}}}) 풀어검산하기) 보여주기.");
            let program=DdnProgram::from_v25_source(&source,"exact-formula-student.ddn").unwrap();
            assert_eq!(program.numeric_constraint_plan.as_ref().unwrap().exact_formula_calls.len(),2,"{source}\n{:#?}",program.program);
            let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
            let text=&output.display_outputs.last().unwrap().text;
            assert!(text.contains("검산: 참"),"{text}");
            assert!(text.contains(&format!("값={answer}")),"{text}");
        }
    }
    #[test]
    fn a_formula_takes_an_exact_number() {
        let run = |body: &str| DdnProgram::from_v25_source(body, "exact-number-formula.ddn").map_err(|error| error.to_string())
            .and_then(|program| DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).map_err(|error| format!("{error:?}")))
            .map(|output| output.display_outputs.last().unwrap().text.trim_end_matches("/1").to_string());
        for (body, expected) in [
            ("((x=((2) 제곱근)) 수식{x + 1}) 보여주기.", "1 + √(2)"),
            ("((x=((4) 제곱근)) 수식{x + 1}) 보여주기.", "3"),
            ("((x=((2) 제곱근)) 수식{x^2}) 보여주기.", "2"),
            ("((x=((2) 제곱근), y=((8) 제곱근)) 수식{x * y}) 보여주기.", "4"),
            ("((x=((2) 제곱근)) 수식{round(x)}) 보여주기.", "1"),
            ("((x=(0 - ((2) 제곱근))) 수식{abs(x)}) 보여주기.", "√(2)"),
            ("ㄱ:정확수 := 3. ((x=ㄱ) 수식{x/2}) 보여주기.", "3/2"),
            ("((x=5) 수식{abs(x)/7}) 보여주기.", "5/7"),
            ("((x=(1 - ((2) 제곱근))) 수식{abs(x)}) 보여주기.", "-1 + √(2)"),
            ("((2 - ((2) 제곱근)) 절댓값) 보여주기.", "2 - √(2)"),
            ("((x=((4) 제곱근), y=2) 수식{sqrt(x*y)}) 보여주기.", "2"),
        ] { assert_eq!(run(body).as_deref(), Ok(expected), "{body}"); }
        assert!(run("((x=((2) 제곱근)) 수식{x^x}) 보여주기.").unwrap_err().contains("셈수로"));
        assert!(run("((x=((2) 제곱근), y=1/3) 수식{sin(x)*y}) 보여주기.").unwrap_err().contains("셈수로"));
    }

    #[test]
    fn a_long_integer_literal_fits_an_exact_place() {
        for (body, expected) in [
            ("ㄱ:정확수 := 3000000000. ㄱ 보여주기.", "3000000000"),
            ("ㄱ:정확수 := 1. ㄱ <- 3000000000. ㄱ 보여주기.", "3000000000"),
            ("(ㄱ:정확수) 두배:정확수:셈씨 := { 두배 <- ㄱ * 2. }. ((ㄱ=3000000000) 두배) 보여주기.", "6000000000"),
            ("(ㄱ:정확수) 두배:정확수:셈씨 := { 두배 <- ㄱ * 2. }. ((ㄱ=3000000000/7) 두배) 보여주기.", "6000000000/7"),
            ("(ㄱ:정확수) 두배:정확수:셈씨 := { 두배 <- ㄱ * 2. }. ((ㄱ=(0 - 2147483648)) 두배) 보여주기.", "-4294967296"),
        ] {
            let program = DdnProgram::from_v25_source(body, "long-integer.ddn").unwrap_or_else(|error| panic!("{body}: {error}"));
            let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap_or_else(|error| panic!("{body}: {error}"));
            assert_eq!(output.display_outputs.last().unwrap().text.trim_end_matches("/1"), expected, "{body}");
        }
        // A long integer is still not a 셈수.
        assert!(DdnProgram::from_v25_source("ㄱ:셈수 := 3000000000. ㄱ 보여주기.", "long-integer.ddn").is_err()
            || DdnRunner::new(DdnProgram::from_v25_source("ㄱ:셈수 := 3000000000. ㄱ 보여주기.", "long-integer.ddn").unwrap(), DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).is_err());
    }

    #[test]
    fn formula_of_known_exact_inputs_answers_exactly() {
        for (body,expected) in [
            ("((x=10) 수식{x*0.1}) 보여주기.","1/1"),
            ("((x=1000000000) 수식{x*0.1}) 보여주기.","100000000/1"),
            ("((x=2) 수식{x/5}) 보여주기.","2/5"),
            ("((x=1) 수식{x/3}) 보여주기.","1/3"),
            ("((x=2, y=0.1) 수식{x*y}) 보여주기.","1/5"),
            ("ㄱ := 3. ((x=ㄱ) 수식{x*0.1}) 보여주기.","3/10"),
            ("ㄱ := 3. ㄴ := ((x=ㄱ) 수식{x/7}). ㄴ 보여주기.","3/7"),
            // The written formula decides the kind, whatever the value is.
            ("((x=3) 수식{x/2}) 보여주기.","3/2"),
            ("ㄴ := ((x=3) 수식{x*2}). ㄴ 보여주기.","6"),
            ("ㄴ := 차림[((x=3) 수식{x/2})]. ㄴ 보여주기.","차림[3/2]"),
            ("ㄴ := 차림[((x=3) 수식{x*0.1}), 1]. ㄴ 보여주기.","차림[3/10, 1/1]"),
            ("ㄴ := (() 수식{3/2}). ㄴ 보여주기.","3/2"),
            ("ㄴ := (((x=3) 수식{x/2}) 절댓값). ㄴ 보여주기.","3/2"),
            ("ㄴ := ((y=3) 수식{y/2}). ((x=ㄴ) 수식{x*2}) 보여주기.","3/1"),
            ("ㄴ := ((y=3) 수식{y/2}). ((x=ㄴ) 수식{sqrt(x)}) 보여주기.","1.224745"),
            ("ㄱ:바른수 := 3. ㄴ := ((y=3) 수식{y/2}). ((x=ㄴ, z=ㄱ) 수식{x*z}) 보여주기.","9/2"),
            ("ㅅ := 수식{x*0.1}. (ㅅ 해서 (x=10) 풀기) 보여주기.","1/1"),
            ("ㅅ := 수식{x/2}. ㄴ := (ㅅ 해서 (x=3) 풀기). ㄴ 보여주기.","3/2"),
            ("ㅅ := 수식{x/7}. ㄴ := (ㅅ 해서 (x=3) 풀기). ㄴ 보여주기.","3/7"),
            ("ㄴ := 1. (((x=3) 수식{x*0.1}, ㄴ) 최댓값) 보여주기.","1/1"),
            ("ㄴ := (((x=3) 수식{x/2}), 1) 최댓값. ㄴ 보여주기.","3/2"),
            ("ㄴ := 차림[1]. ㄴ <- (ㄴ, ((x=3) 수식{x/2})) 추가. ㄴ 보여주기.","차림[1/1, 3/2]"),
            ("(참)이면 { ㄴ <- ((x=3) 수식{x*2}). } 아니면 { ㄴ <- ((x=3) 수식{x/2}). }. ㄴ 보여주기.","6/1"),
            ("ㄴ := ((x=3) 수식{x*2}). ㄴ <- ((x=3) 수식{x/2}). ㄴ 보여주기.","3/2"),
            ("ㄴ := 1. (((x=30) 수식{x*0.1}, ㄴ) 최솟값) 보여주기.","1/1"),
            ("(참)이면 { ㄴ <- ((x=3) 수식{x/2}). } 아니면 { ㄴ <- 1. }. ㄴ 보여주기.","3/2"),
            ("(거짓)이면 { ㄴ <- ((x=3) 수식{x/2}). } 아니면 { ㄴ <- 0.5. }. ㄴ 보여주기.","1/2"),
            ("(((x=3) 수식{x/7}, 1) 최솟값) 보여주기.","3/7"),
            ("ㄱ := ((x=3) 수식{x/7}). ㄴ := ((x=3) 수식{x*2}). (ㄱ < ㄴ) 보여주기.","참"),
            ("ㄱ := ((x=3) 수식{x*0.1}). ㄴ := ((x=6) 수식{x*0.05}). (ㄱ == ㄴ) 보여주기.","참"),
            ("ㄱ := ((x=1) 수식{x/3}). ㄴ := ((x=3333333333) 수식{x/10000000000}). (ㄱ > ㄴ) 보여주기.","참"),
            ("((x=3) 수식{x*2}) 보여주기.","6"),
            ("((x=4) 수식{sqrt(x)/2}) 보여주기.","1"),
            ("((x=-9) 수식{pow(0.1, x)}) 보여주기.","1000000000/1"),
            ("((x=2291) 수식{x % 0.1}) 보여주기.","0/1"),
            ("((x=2, y=3) 수식{pow(x, y)}) 보여주기.","8/1"),
            ("((x=4) 수식{pow(x, 0.5)}) 보여주기.","2"),
            ("ㄱ:바른수 := 3. ((x=ㄱ) 수식{x*0.1}) 보여주기.","3/10"),
            // An approximate input keeps its approximate arithmetic.
            ("ㄱ := (3) 셈수로. ((x=ㄱ) 수식{x*0.1}) 보여주기.","0.30000000000000004"),
        ] {
            let program=DdnProgram::from_v25_source(body,"exact-formula-known.ddn").unwrap_or_else(|error|panic!("{body}: {error}"));
            let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap_or_else(|error|panic!("{body}: {error}"));
            assert_eq!(output.display_outputs.last().unwrap().text,expected,"{body}");
        }
    }
    #[test]
    fn exact_formula_student_helper_preserves_solver_failure_reasons() {
        let helper=EXACT_FORMULA_STUDENT_HELPER;
        for (left,right,reason) in [("x+1","x+2","no_solution"),("x+1","x+1","non_unique"),("x^3","1","unsupported")] {
            let source=format!("{helper}\n((수식{{{left}}} =:= 수식{{{right}}}) 풀어검산하기) 보여주기.");
            let program=DdnProgram::from_v25_source(&source,"exact-formula-failure.ddn").unwrap();
            let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
            let text=&output.display_outputs.last().unwrap().text;
            assert!(text.contains(reason),"{text}");
            assert!(!text.contains("검산:"),"{text}");
        }
        // DDN admission succeeds; the solver's symbolic parser rejects this
        // expression during execution. Preserve that actual error boundary.
        let source=format!("{helper}\n((수식{{sin(x)}} =:= 수식{{0}}) 풀어검산하기) 보여주기.");
        let program=DdnProgram::from_v25_source(&source,"exact-formula-syntax.ddn").unwrap();
        let error=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).err().expect("symbolic parse rejection during execution");
        assert!(error.contains("E_SYMBOLIC_PARSE"),"{error}");
    }
    #[test]
    fn exact_formula_pack_fields_do_not_forge_source_relation_ownership() {
        let helper=EXACT_FORMULA_STUDENT_HELPER;
        let fake="((왼쪽: 수식{2*x}, 오른쪽: 수식{1}) 풀어검산하기) 보여주기.";
        let source=format!("{helper}\n{fake}");
        let program=DdnProgram::from_v25_source(&source,"exact-formula-fake.ddn").unwrap();
        assert!(program.numeric_constraint_plan.as_ref().unwrap().exact_formula_calls.is_empty());
        let source=format!("{helper}\n((수식{{2*x}} =:= 수식{{1}}) 풀어검산하기) 보여주기.\n{fake}");
        let error=DdnProgram::from_v25_source(&source,"exact-formula-mixed.ddn").err().expect("mixed provenance rejected");
        assert!(error.contains("방정식 생성자"),"{error}");
    }
    #[test]
    fn vc04_read_snapshot_runtime_backstop_walks_deep_values_and_captures(){
        let table=Arc::new(ddonirang_core::nominal::NominalSlotTableV1::from_slots([1;32],&[],2_000_000,1_000_000).unwrap());
        let view=Arc::new(ddonirang_lang::runtime::FrozenSubjectViewV1::from_resolved_slots(table,BTreeMap::new()));
        let program=DdnProgram::from_v25_source("","guard-only.ddn").unwrap();
        let world=NuriWorld::new();let defaults=HashMap::new();
        let mut ctx=EvalContext::new(&program,&world,&defaults,None,InputState::new(0,0),0,0,None);
        let mut nested=Value::FrozenSubjectViewV1(view.clone());
        for _ in 0..20_000{nested=Value::List(vec![nested]);}
        let captured=Value::Lambda(LambdaValue{ captured_sources:Default::default(), captured_storage:Default::default(), anonymous_target:None,named_target:None,id:0,param:"값".into(),body:Expr::new(0,ddonirang_lang::Span{start:0,end:0},ExprKind::Literal(Literal::Bool(true))),
            captured:HashMap::from([("보관".into(),Value::FrozenSubjectViewV1(view.clone()))])});
        let source_captured=Value::Lambda(LambdaValue{captured_sources:Arc::new(BTreeMap::from([(0,Value::FrozenSubjectViewV1(view))])),captured_storage:Default::default(),anonymous_target:None,named_target:None,id:1,param:"값".into(),body:Expr::new(0,ddonirang_lang::Span{start:0,end:0},ExprKind::Literal(Literal::Bool(true))),captured:HashMap::new()});
        for value in [nested,captured,source_captured] {
            assert!(value.contains_transient_subject_view());
            let error=ctx.set_source_resource("보관",value,0).unwrap_err();
            assert!(error.message().contains("E_VC04_READ_SNAPSHOT_ESCAPE"));
            assert!(ctx.patch_ops.is_empty());assert!(ctx.get_resource("보관").is_none());
        }
    }
    use crate::runtime_surface::DEFAULT_UPDATE_NAME;
    use ddonirang_core::platform::DetNuri;
    use ddonirang_core::{Nuri, KEY_A, KEY_D};
    use ddonirang_lang::runtime::Value as RuntimeValue;
    use std::sync::{Mutex, MutexGuard};

    const INPUT_KEY_Z: u64 = 1 << 7;

    #[test]
    fn vc13_tuple_raw_source_preserves_alias_and_static_positions() {
        let source=r#"검사:참거짓:셈씨 := {
            값 := (1, "글", 참). 복사 := 값.
            값[0] <- 2.
            범위값 := 값[0..2]. 빈값 := 값[1..1].
            검사 <- 복사[0] == 1 그리고 값[0] == 2 그리고 범위값[1] == "글" 그리고 빈값 == ().
        }.
        채비 { 결과 := () 검사. }."#;
        let program=DdnProgram::from_v25_source(source,"vc13-tuple.ddn").unwrap();
        let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.resources["결과"],Value::Bool(true));
    }

    #[test]
    fn b01_inferred_absence_adopts_source_numeric_owner() {
        for (kind,initial,expected) in [("바른수","1","2"),("셈수","(1.5 셈수로)","2.5"),("나눔수","1/2","3/2")] {
            let one=if kind=="셈수" {"(1 셈수로)"} else {"1"};
            let source=format!("계산:{kind}:셈씨 := {{ 값 := 없음. 값 <- {initial}. 계산 <- 값 + {one}. }}. (() 계산) 보여주기.");
            let program=DdnProgram::from_v25_source(&source,"first-none.ddn").unwrap();
            let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
            assert_eq!(output.display_outputs.iter().map(|row|row.text.as_str()).collect::<Vec<_>>(),vec![expected],"{source}");
        }
        let source="계산:바른수:셈씨 := { 값 := 없음. 값 <- 1. 값 <- 1.5. 계산 <- 값. }. (() 계산) 보여주기.";
        assert!(DdnProgram::from_v25_source(source,"first-none-conflict.ddn").is_err(),"later canonical kinds must not be retagged");
    }

    #[test]
    fn bounded_recursion_failed_madi_does_not_publish_a_patch() {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| {
                let source = r#"
                    (남은:바른수) 내려가기:바른수:셈씨 := {
                      (남은 > 0)이면 { 내려가기 <- ((남은=(남은 - 1)) 내려가기). } 아니면 { 내려가기 <- 0. }.
                    }.
                    채비 { 값:바른수 := 0. }.
                    (시작)할때 { 값 <- 10. }.
                    (매마디)마다 {
                      값 <- 값 + 1.
                      값 보여주기.
                      (값 == 12)이면 { ((남은=512) 내려가기) 보여주기. } 아니면 { ((남은=0) 내려가기) 보여주기. }.
                    }.
                "#;
                let program = DdnProgram::from_supported_source_profile_with_mode(
                    source, "bounded-recursion.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
                ).unwrap();
                let limits = StandardResourceLimitsV1 {
                    call_depth: 8,
                    ..StandardResourceLimitsV1::CANDIDATE
                };
                let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
                let mut world = DetNuri::new();
                let mut input = empty_input();
                input.dt = crate::input_receipt::alpha_host_dt();
                let mut signals = ddonirang_core::signals::VecSignalSink::default();
                let defaults = HashMap::new();

                let first = runner.run_update_diagnostic(world.world(), &input, &defaults).unwrap();
                let output: Vec<_> = first.display_outputs.iter().map(|row| row.text.as_str()).collect();
                assert_eq!(output, ["11", "0"]);
                world.apply_patch(&first.patch, input.tick_id, &mut signals);
                let committed_hash = world.world().state_hash();
                let committed_resources = crate::runtime_surface::serialize_world_resources(world.world());
                let committed_madi = runner.work_cost_receipt().counters.committed_madi;

                input.tick_id += 1;
                for _ in 0..2 {
                    let error = runner.run_update_diagnostic(world.world(), &input, &defaults)
                        .err().expect("the second madi must not publish an output patch");
                    assert_eq!(
                        error.diagnostic_parts().0,
                        crate::work_cost::E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE,
                    );
                    let receipt = runner.work_cost_receipt();
                    assert_eq!(receipt.counters.call_depth_current, 0);
                    assert_eq!(receipt.counters.call_depth_peak, 8);
                    assert_eq!(receipt.counters.committed_madi, committed_madi);
                    assert_eq!(world.world().state_hash(), committed_hash);
                    assert_eq!(crate::runtime_surface::serialize_world_resources(world.world()), committed_resources);
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn v1_24a_failed_madi_preserves_the_committed_output_and_world() {
        let source = std::str::from_utf8(include_bytes!("../../tests/fixtures/lib/tool/v1_24a.ddn")).unwrap();
        let program = DdnProgram::from_supported_source_profile_with_mode(
            source, "V1-24A.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
        ).unwrap();
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        let mut world = DetNuri::new();
        let mut input = empty_input();
        input.dt = crate::input_receipt::alpha_host_dt();
        let defaults = HashMap::new();
        let mut signals = ddonirang_core::signals::VecSignalSink::default();

        let first = runner.run_update_diagnostic(world.world(), &input, &defaults).unwrap();
        assert_eq!(first.resources["값"], Value::Fixed64(Fixed64::from_i64(11)));
        let first_texts: Vec<_> = first.display_outputs.iter().map(|row| row.text.as_str()).collect();
        assert_eq!(first_texts, ["11", "14/1"]);
        world.apply_patch(&first.patch, input.tick_id, &mut signals);
        let committed_hash = world.world().state_hash();
        let committed_resources = crate::runtime_surface::serialize_world_resources(world.world());

        input.tick_id += 1;
        for _ in 0..2 {
            let error = runner.run_update_diagnostic(world.world(), &input, &defaults)
                .err().expect("the second madi must fail without an output patch");
            let diagnostic = crate::runtime_surface::execution_error_diagnostic(error, "V1-24A.ddn");
            assert_eq!(diagnostic.message, "0으로 나눌 수 없습니다");
            assert_eq!(world.world().state_hash(), committed_hash);
            assert_eq!(crate::runtime_surface::serialize_world_resources(world.world()), committed_resources);
        }
    }

    #[test]
    fn b01_r1_2_host_scene_and_collection_source_bridge() {
        let source="(매마디)마다 { 프레임수 <- 프레임수 + 1. 프레임수 보여주기. }.";
        assert!(DdnProgram::from_v25_source(source,"unhosted.ddn").is_err(),"plain source factory must not invent a host");
        let hosted=|source:&str|DdnProgram::from_supported_source_profile_with_mode(source,"hosted.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25);
        let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
        let mut runner=DdnRunner::new(hosted(source).unwrap(),DEFAULT_UPDATE_NAME);
        let mut world=DetNuri::new();
        for tick in 0..2 {
            let output=runner.run_update(world.world(),&empty_input(),&defaults).unwrap();
            assert_eq!(output.resources["프레임수"],Value::Fixed64(Fixed64::from_i64(tick+1)));
            world.apply_patch(&output.patch,tick as u64,&mut ddonirang_core::signals::VecSignalSink::default());
        }
        for source in [
            "채비 { 프레임수:셈수 := (0 셈수로). }. 프레임수 <- 프레임수 + (1.5 셈수로). 프레임수 보여주기.",
            "(프레임수:셈수) 더함:셈수:셈씨 := { 더함 <- 프레임수 + (1.5 셈수로). }. ((프레임수=(0 셈수로)) 더함) 보여주기.",
        ] {let output=DdnRunner::new(hosted(source).unwrap(),DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).unwrap();assert_eq!(output.display_outputs.last().unwrap().text,"1.5");}
        // The existing runner prepares root 채비 before root statements.
        // Preserve that source initialization, rather than invent host-first.
        let prepared="프레임수 보여주기. 채비 { 프레임수:셈수 := (0 셈수로). }.";
        let output=DdnRunner::new(hosted(prepared).unwrap(),DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).unwrap();
        assert_eq!(output.display_outputs[0].text,"0.0");
        for bad in ["(참)이면 { 프레임수 <- 0.5. }. 프레임수 보여주기.",
            "(참)이면 { 채비 { 프레임수:나눔수 := 0.5. }. }. 프레임수 보여주기."] {
            assert!(hosted(bad).is_err(),"incompatible possible world source must not borrow a host kind: {bad}");
        }
        assert!(hosted("값:바른수 := 2147483648. 값 보여주기.").is_err(),"constant overflow must fail before a saturating carrier constructor");
        let mut maximal=DetNuri::new();
        let mut patch=Patch::default();patch.ops.push(PatchOp::SetResourceFixed64{tag:"프레임수".into(),value:Fixed64::from_raw_i64(2147483647i64<<32)});
        maximal.apply_patch(&patch,0,&mut ddonirang_core::signals::VecSignalSink::default());let before=maximal.world().state_hash();
        assert!(DdnRunner::new(hosted(source).unwrap(),DEFAULT_UPDATE_NAME).run_update(maximal.world(),&empty_input(),&defaults).is_err());assert_eq!(maximal.world().state_hash(),before);
        let good="그림:장면요소값:셈씨 := { n := 0. t := n/10. 그림 <- (중심=차림[t,0],반지름=1) 표준장면.원. }. (() 그림) 보여주기.";
        DdnRunner::new(hosted(good).unwrap(),DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).unwrap();
        let good="계산:바른수:셈씨 := { 결과 := (차림=차림[0],시작=0,끝=0) 토막내기. 결과 <- (결과,1) 추가. 계산 <- 결과[0]+1. }. (() 계산) 보여주기.";
        let output=DdnRunner::new(hosted(&good).unwrap(),DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).unwrap();assert_eq!(output.display_outputs.last().unwrap().text,"2");
        for bad in [
            "계산:바른수:셈씨 := { 결과 := () 차림. 결과 <- (결과,1) 추가. 계산 <- 결과[0]+1. }. (() 계산) 보여주기.",
            "계산:바른수:셈씨 := { 근사:셈수 := (1 셈수로). 결과 := (차림=차림[0],시작=0,끝=0) 토막내기. 결과 <- (결과,근사) 추가. 계산 <- 결과[0]+1. }. (() 계산) 보여주기.",
        ] {assert!(hosted(bad).is_err(),"independent source T required: {bad}");}
    }

    #[test]
    fn rounding_the_root_of_a_loop_element_is_a_whole_number() {
        let run=|source:&str|{
            let program=DdnProgram::from_supported_source_profile_with_mode(source,"rounded-root.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25)?;
            DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).map_err(|error|error.to_string())
        };
        for (source,shown) in [
            ("(ㄴ) 5..=6에 대해 { ((((ㄴ) 제곱근) 바닥) + 1) 보여주기. }.",vec!["3","3"]),
            ("(ㄴ) 5..=6에 대해 { ((((ㄴ) 제곱근) 천장) + 1) 보여주기. }.",vec!["4","4"]),
            ("(ㄴ) 5..=6에 대해 { ((((ㄴ) 제곱근) 반올림) * ㄴ) 보여주기. }.",vec!["10","12"]),
            ("(ㄴ) 5..=6에 대해 { (ㄷ) 2..=(((ㄴ) 제곱근) 바닥)에 대해 { (ㄴ + ㄷ) 보여주기. }. }.",vec!["7","8"]),
            ("(ㄴ) (2..=7)에 대해 { 나뉨 := 0. (ㄷ) 2..<(((ㄴ) 제곱근) 바닥 + 1)에 대해 { (ㄴ % ㄷ == 0)이면 { 나뉨 <- 1. }. }. (나뉨 == 0)이면 { ㄴ 보여주기. }. }.",vec!["2","3","5","7"]),
        ] {
            let output=run(source).unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(output.display_outputs.iter().map(|output|output.text.as_str()).collect::<Vec<_>>(),shown,"{source}");
        }
        assert!(run("(ㄴ) 차림[\"가\", \"나\"]에 대해 { ((((ㄴ) 제곱근) 바닥) + 1) 보여주기. }.").is_err());
        // A range without a step climbs; a start above the end is refused (RD-541).
        for source in ["(ㄴ) 5..=3에 대해 { ㄴ 보여주기. }.","(ㄴ) 5..<3에 대해 { ㄴ 보여주기. }.","남 := 0. (ㄴ) 1..=남에 대해 { ㄴ 보여주기. }."] {
            let error=match run(source) { Err(error)=>error, Ok(_)=>panic!("{source}: 거부되지 않음") };
            assert!(error.contains("E_RANGE_STEP_DIRECTION"),"{source}: {error}");
        }
        match run("남 := 0. (ㄴ) 0..<남에 대해 { ㄴ 보여주기. }. ((5, 3) 범위) 보여주기.") { Ok(output)=>assert_eq!(output.display_outputs.len(),1), Err(error)=>panic!("빈 범위: {error}") }
    }

    #[test]
    fn the_root_of_a_loop_element_is_read_by_sine_and_cosine() {
        for (source,shown) in [
            ("(ㄴ) 5..=6에 대해 { (((ㄴ) 제곱근) 사인) 보여주기. }.",["0.786749","0.638158"]),
            ("(ㄴ) 5..=6에 대해 { (((ㄴ) 제곱근) 코사인) 보여주기. }.",["-0.617273","-0.769906"]),
            ("(ㄴ) 차림[0.5, 1.5]에 대해 { (((ㄴ) 제곱근) 사인) 보여주기. }.",["0.649637","0.940719"]),
            ("(ㄴ) 5..=6에 대해 { ((ㄴ) 제곱근) 보여주기. }.",["√(5)","√(6)"]),
        ] {
            let program=DdnProgram::from_supported_source_profile_with_mode(source,"range-root.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25).unwrap();
            let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(output.display_outputs.iter().map(|output|output.text.as_str()).collect::<Vec<_>>(),shown,"{source}");
        }
    }

    #[test]
    fn a_root_is_read_by_tangent_and_the_inverse_functions() {
        let run=|source:&str|{
            let program=DdnProgram::from_supported_source_profile_with_mode(source,"root-inverse.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25)?;
            DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).map_err(|error|error.to_string())
                .map(|output|output.display_outputs.iter().map(|output|output.text.clone()).collect::<Vec<_>>())
        };
        for (source,shown) in [
            ("(((5) 제곱근) atan) 보여주기.",vec!["1.150262"]),
            ("ㄱ := ((5) 제곱근). ((ㄱ) 탄젠트) 보여주기. ㄱ 보여주기.",vec!["-1.274556","√(5)"]),
            ("(((1/2) 제곱근) asin) 보여주기. (((1/2) 제곱근) acos) 보여주기.",vec!["0.785398","0.785398"]),
            ("(ㄴ) 5..=6에 대해 { (((ㄴ) 제곱근) atan) 보여주기. }.",vec!["1.150262","1.1832"]),
            ("(ㄴ) 차림[5, 6]에 대해 { (((ㄴ) 제곱근) 탄젠트) 보여주기. }.",vec!["-1.274556","-0.828878"]),
        ] {assert_eq!(run(source).unwrap_or_else(|error|panic!("{source}: {error}")),shown,"{source}");}
        for source in ["((0.5) atan) 보여주기.","((1/2) 탄젠트) 보여주기."] {assert!(run(source).is_err(),"{source}");}
    }

    #[test]
    fn circle_radius_reports_center_units_before_plane_axes_exist() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "circle.ddn", Some(1), Some("v1-core-v25"),
        );
        for (center, radius) in [("s", "m"), ("m", "s")] {
            let circle = format!(
                "원 := (중심=차림[1@{center}, 2@{center}], 반지름=1@{radius}) 표준장면.원."
            );
            let plane = format!(
                "{circle} 장면 := (요소들=차림[원], 가로범위=차림[0@m,6@m], 세로범위=차림[0@m,6@m]) 표준장면.평면. 보기 := (장면=장면) 표준보기.장면."
            );
            for source in [&circle, &plane] {
                let error: serde_json::Value = serde_json::from_str(&run(source).unwrap_err()).unwrap();
                assert_eq!(error["code"], "E_RUNTIME_EXECUTION", "{source}");
                let message = error["message"].as_str().unwrap();
                assert!(message.starts_with("E_SCENE_UNIT: "), "{message}");
                assert!(message.contains(&format!("반지름의 단위({radius})와 중심의 단위({center})")), "{message}");
                assert!(!message.contains("축의 단위"), "{message}");
            }
        }
        let compatible = "원 := (중심=차림[1@m, 2@m], 반지름=20@cm) 표준장면.원.";
        run(compatible).unwrap();
    }

    #[test]
    fn measured_plane_checks_each_axis_and_keeps_the_source_quantities() {
        use super::paused_view::PausedViewSource;
        use super::value_bridge::save_paused_runtime_value;
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "axis.ddn", Some(1), Some("v1-core-v25"),
        );
        let good = "원 := (중심=차림[3@m,3@cm],반지름=1@cm) 표준장면.원. 장면 := (요소들=차림[원],가로범위=차림[0@m,5@m],세로범위=차림[0@cm,500@cm]) 표준장면.평면. 보기 := (장면=장면) 표준보기.장면.";
        run(good).unwrap();
        // The source-level list check can reject a mixed dimension before
        // the plane constructor is called. Check its structured fields here.
        let mixed = good.replace("3@cm", "3@s");
        let error: serde_json::Value = serde_json::from_str(&run(&mixed).unwrap_err()).unwrap();
        assert_eq!(error["code"], "E_RUNTIME_TYPE_MISMATCH");
        assert_eq!(error["expected"], "수@m");
        assert_eq!(error["actual"], "수@s");
        assert!(error["message"].as_str().unwrap().contains("m 단위가 필요합니다"));
        for bad in [
            good.replace("5@m", "5@s"),
            good.replace("3@cm", "3"),
            good.replace("1@cm", "1@s"),
            good.replace("0@m,5@m", "0,5"),
        ] {
            let error = run(&bad).unwrap_err();
            assert!(error.contains("E_SCENE_UNIT") || error.contains("E_RUNTIME_TYPE_MISMATCH"),
                "{bad}: {error}");
        }
        let old = "원 := (중심=차림[3,3],반지름=1) 표준장면.원. 장면 := (요소들=차림[원],가로범위=차림[0,5],세로범위=차림[0,5]) 표준장면.평면. 보기 := (장면=장면) 표준보기.장면.";
        run(old).unwrap();
        let unit = |n: i64, name: &str| Value::ExactUnit(ddonirang_core::exact_unit::ExactUnitValue::from_unit(
            &BigRational::from_integer(n.into()), ddonirang_core::unit_spec_from_symbol(name).unwrap(),
        ).unwrap());
        let position = |a, b| Value::List(vec![a, b]);
        let element = crate::scene_value::construct("표준장면.원",
            &[position(unit(3,"m"), unit(3,"cm")),unit(1,"cm")]).unwrap();
        // Exercise the actual axis check independently of list type inference.
        for (horizontal, vertical, axis) in [
            (position(unit(0,"s"), unit(5,"s")), position(unit(0,"cm"), unit(500,"cm")), "가로"),
            (position(unit(0,"m"), unit(5,"m")), position(unit(0,"s"), unit(5,"s")), "세로"),
        ] {
            let error = crate::scene_value::construct("표준장면.평면", &[
                Value::List(vec![element.clone()]), horizontal, vertical,
            ]).unwrap_err();
            assert!(error.starts_with(&format!("E_SCENE_UNIT: {axis} 축의 단위는 s입니다.")), "{error}");
            assert!(error.contains("자리의 단위 m와 맞지 않습니다"), "{error}");
        }
        let plane = crate::scene_value::construct("표준장면.평면", &[
            Value::List(vec![element]), position(unit(0,"m"),unit(5,"m")),
            position(unit(0,"cm"),unit(500,"cm")),
        ]).unwrap();
        let saved = save_paused_runtime_value(&plane).unwrap();
        assert_eq!(PausedViewSource::default().restore(&saved).unwrap(), plane);
        let Value::Scene(scene) = &plane else { panic!("scene"); };
        let view = crate::scene_value::project_view(&ddonirang_lang::runtime::ViewValue::Scene(scene.clone()));
        assert_eq!(view["axis_units"], serde_json::json!(["m","m"]));
        assert_eq!(view["elements"][0]["center"][0], (Fixed64::ONE_RAW * 3).to_string());
        assert_eq!(view["elements"][0]["center"][1], (Fixed64::ONE_RAW * 3 / 100).to_string());
    }

    #[test]
    fn scene_reads_fractions_and_leaves_the_kind_of_each_name() {
        let run=|source:&str|{
            let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
            let program=DdnProgram::from_supported_source_profile_with_mode(source,"scene-fraction.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25)?;
            DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).map_err(|error|error.to_string())
        };
        for (source,kept) in [
            ("값:나눔수 := 1/3. ((중심=차림[값,0],반지름=1) 표준장면.원) 보여주기. (값 * 3 == 1) 보여주기.","참"),
            ("n:바른수 := 1. t := n/10. ((중심=차림[t,0],반지름=1) 표준장면.원) 보여주기. (t * 30 == 3) 보여주기.","참"),
            ("값:나눔수 := 1/3. ((중심=차림[0,0],반지름=값) 표준장면.원) 보여주기. (값 * 3 == 1) 보여주기.","참"),
            ("값:나눔수 := 1/3. ((중심=차림[(값 * 2),((1) 코사인)],반지름=1) 표준장면.원) 보여주기. (값 * 3 == 1) 보여주기.","참"),
            ("값:나눔수 := 1/3. 어림:셈수 := (0.5) 셈수로. ((처음=차림[어림,0],끝=차림[값,어림]) 표준장면.선분) 보여주기. (값 * 3 == 1) 보여주기.","참"),
        ] {
            let output=run(source).unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(output.display_outputs.last().unwrap().text,kept,"{source}");
        }
        // A nested list of exact coordinates also has a single inferred element kind.
        assert!(run("값:나눔수 := 0.5. 점들 := 차림[차림[값,0]]. ((중심=점들[0],반지름=1) 표준장면.원) 보여주기.").is_ok());
        assert!(run("값:나눔수 := 10000000000/3. ((중심=차림[값,0],반지름=1) 표준장면.원) 보여주기.").err().unwrap().contains("E_SCENE_COORDINATE_RANGE"));
    }

    #[test]
    fn b01_r1_2_scene_preserves_issued_kinds_and_all_uses() {
        let hosted=|source:&str|DdnProgram::from_supported_source_profile_with_mode(source,"scene-profile.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25);
        let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
        let good="값:바른수 := 2147483647. ((반지름=1,중심=차림[값,0]) 표준장면.원) 보여주기.";
        let program=hosted(good).unwrap();
        assert!(program.numeric_constraint_plan.as_ref().unwrap().bindings.values().any(|kind|kind==&TypeRef::Named("바른수".into())));
        DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).unwrap();
        for bad in [
            "값 := 1@m. ((중심=차림[값,0],반지름=1) 표준장면.원) 보여주기.",
            "값 := 1@m. 점들 := 차림[차림[값,0]]. 점들 <- (점들,차림[0,값]) 추가. 번호:바른수 := 1. ((중심=점들[번호],반지름=1) 표준장면.원) 보여주기.",
            "그림:장면요소값:셈씨 := { 번호 := 0. 자료 := 차림[1]. 값 := 자료[번호]. x:셈수 := 번호+0. 그림 <- (중심=차림[x,0],반지름=1) 표준장면.원. }. (() 그림) 보여주기.",
        ] {
            let error=hosted(bad).err().expect("unsupported typed kinds or conflicting source uses must reject");
            assert!(error.contains("E_TYPE_MISMATCH"),"{bad}: {error}");
        }
        let mixed_pair="정수:바른수 := 1. 근사:나눔수 := 1.5. 점들 := 차림[차림[정수,근사]]. 점들 <- (점들,차림[근사,정수]) 추가. 번호:바른수 := 1. ((중심=점들[번호],반지름=1) 표준장면.원) 보여주기.";
        DdnRunner::new(hosted(mixed_pair).unwrap(),DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&defaults).unwrap();
    }

    #[test]
    fn b01_r1_2_collection_seed_loop_role_order_and_bounds() {
        let hosted=|source:&str|DdnProgram::from_supported_source_profile_with_mode(source,"collection-profile.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25);
        let good="계산:바른수:셈씨 := { 값 := (끝=0,차림=차림[0],시작=0) 토막내기. 번호 := 0. { 번호 < 3 }인 동안 { 값 <- (요소=번호,차림=값) 추가. 번호 <- 번호+1. }. 계산 <- 값[2]. }. (() 계산) 보여주기.";
        let output=DdnRunner::new(hosted(good).unwrap(),DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.display_outputs.last().unwrap().text,"2");
        for range in ["시작=0,끝=3","시작=2,끝=1"] {
            let source=format!("9 보여주기. ((차림=차림[1,2],{range}) 토막내기) 보여주기.");
            let world=NuriWorld::new();let before=world.state_hash();
            let error=DdnRunner::new(hosted(&source).unwrap(),DEFAULT_UPDATE_NAME).run_update(&world,&empty_input(),&HashMap::new()).err().expect("slice must not clip or publish");
            assert!(error.contains("E_SELECTION_BOUNDS"),"{error}");assert_eq!(world.state_hash(),before);
        }
        let bad="계산:바른수:셈씨 := { 값 := (차림=차림[0],시작=0,끝=0) 토막내기. 근사:셈수 := 1. (참)이면 { 값 <- (값,근사) 추가. }. 계산 <- 값[0]. }. (() 계산) 보여주기.";
        assert!(hosted(bad).is_err(),"all possible incoming element owners must match, not just the initial seed");
    }

    #[test]
    fn b01_r1_2_append_all_incoming_kinds_not_only_initial_list() {
        let source="계산:참거짓:셈씨 := { 근사:셈수 := 1. 값 <- 차림[1]. 값 <- (값,근사) 추가. 위치:바른수 := 1. 계산 <- 값[위치] == 1. }. (() 계산) 보여주기.";
        let world=NuriWorld::new();let before=world.state_hash();
        let result=DdnProgram::from_supported_source_profile_with_mode(source,"append-owner.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25)
            .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&world,&empty_input(),&HashMap::new()));
        assert!(result.is_err(),"a typed 셈수 append must not inherit the initial 바른수 list's owner at a dynamic selection");
        assert_eq!(world.state_hash(),before);
    }

    #[test]
    fn b01_r1_2_collection_flow_survives_alias_branch_and_cached_call() {
        for source in [
            "계산:참거짓:셈씨 := { 근사:셈수 := (1 셈수로). 값 := 차림[1]. 별칭 := 값. (참)이면 { 값 <- (값,근사) 추가. }. 위치:바른수 := 0. 계산 <- 별칭[위치] == 1. }. (() 계산) 보여주기.",
            "(자료:차림, 위치:바른수) 검사:참거짓:셈씨 := { 검사 <- 자료[위치] == 1. }. 근사:셈수 := (1 셈수로). 처음 := 차림[1]. (처음,0) 검사 보여주기. 다음 := (처음,근사) 추가. (다음,1) 검사 보여주기.",
            "계산:참거짓:셈씨 := { 근사:셈수 := (1 셈수로). 값 := 차림[1]. 위치:바른수 := 0. 앞 := 값[위치]. 값 <- (값,근사) 추가. 계산 <- 앞 == 1. }. (() 계산) 보여주기.",
        ] {
            let world=NuriWorld::new();let before=world.state_hash();
            let result=DdnProgram::from_v25_source(source,"all-incoming.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&world,&empty_input(),&HashMap::new()));
            assert!(result.is_err(),"all independent incoming kinds must survive cached reads: {source}");
            assert_eq!(world.state_hash(),before);
        }
        // A collection need not issue homogeneous T merely to be displayed.
        let source="계산:차림:셈씨 := { 값 := 차림[1]. 근사:셈수 := (1.5 셈수로). 값 <- (값,근사) 추가. 계산 <- 값. }. (() 계산) 보여주기.";
        let program=DdnProgram::from_v25_source(source,"heterogeneous-display.ddn").unwrap();
        DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        let source="계산:참거짓:셈씨 := { 값 := 차림[1]. 근사:셈수 := (1 셈수로). (값,근사) 추가. 위치:바른수 := 0. 계산 <- 값[위치] == 1. }. (() 계산) 보여주기.";
        let program=DdnProgram::from_v25_source(source,"discarded-append.ddn").unwrap();
        let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.display_outputs.last().unwrap().text,"참","a discarded pure append is not a binding write");
        let source="계산:글:셈씨 := { 값 := 차림[\"가\"]. 값 <- (값,\"나\") 추가. 위치:바른수 := 1. 계산 <- 값[위치]+\"!\". }. (() 계산) 보여주기.";
        let program=DdnProgram::from_v25_source(source,"text-collection.ddn").unwrap();
        let output=DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.display_outputs.last().unwrap().text,"나!");
    }

    #[test]
    fn b01_required_labs_admit_unmodified_authored_modules() {
        // Exact repository raw modules also compared byte-for-byte with R44
        // by the release CLI3/WASM gate. No test-only source transformation.
        for (entry,project,raw,root) in [
            ("alpha3_double_pendulum_lab.ddn","alpha3_double_pendulum_lab.project.ddn",
             include_str!("../../../../../solutions/seamgrim_ui_mvp/samples/alpha3_double_pendulum_lab.ddn"),
             include_str!("../../../../../solutions/seamgrim_ui_mvp/samples/alpha3_double_pendulum_lab.project.ddn")),
            ("alpha4_lrl_lab.ddn","alpha4_lrl_lab.project.ddn",
             include_str!("../../../../../solutions/seamgrim_ui_mvp/samples/alpha4_lrl_lab.ddn"),
             include_str!("../../../../../solutions/seamgrim_ui_mvp/samples/alpha4_lrl_lab.project.ddn")),
        ] {
            let request=serde_json::json!({"source_profile":"v1-core-v25","module_name":"",
                "source_snapshot":{"root_path":project,"entry_path":entry,"files":[
                    {"path":project,"text":root},{"path":entry,"text":raw},
                    {"path":"alpha4_drawing_common.ddn","text":include_str!("../../../../../solutions/seamgrim_ui_mvp/samples/alpha4_drawing_common.ddn")}]}});
            let authored=crate::authored_project::operate("create",&request.to_string()).unwrap();
            let owned=crate::project_revision_envelope_supply::admit_fresh_authored_project(authored.as_bytes()).unwrap();
            let program=DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(),ParseMode::Strict,default_age_target())
                .unwrap_or_else(|error|panic!("{entry}: {error}"));
            let mut runner=DdnRunner::new(program,owned.sources().entry_declaration().name());
            runner.configure_project_entry(owned.sources().entry_declaration().name()).unwrap();
            let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
            let mut world=DetNuri::new();
            for tick in 0..40 {
                let output=runner.run_update(world.world(),&empty_input(),&defaults).unwrap_or_else(|error|panic!("{entry} tick{tick}: {error}"));
                world.apply_patch(&output.patch,tick,&mut ddonirang_core::signals::VecSignalSink::default());
            }
        }
    }

    #[test]
    fn b01_tetris_integer_exception_keeps_wrong_kind_rejection() {
        // Owner's narrow source exception does not widen the numeric language.
        let raw=include_str!("../../../../../solutions/seamgrim_ui_mvp/samples/alpha2_logical_tetris.ddn");
        for wrong in ["가로값:셈수 := 1.","가로값:나눔수 := 0.5.","가로값 := 0.5."] {
            let source=format!("{raw}\n{wrong} ((칸들=차림[차림[0,0]],가로=가로값,세로=0) 칸옮김) 보여주기.");
            let error=DdnProgram::from_supported_source_profile_with_mode(&source,"tetris-wrong-kind.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25)
                .err().expect("real Tetris integer pin must reject wrong-kind/fraction");
            assert!(error.contains("E_TYPE_MISMATCH"),"{error}");
        }
    }

    #[test]
    fn v25_scale_numeric_tuples_without_choosing_a_dot_product() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "candidate.ddn", Some(1), Some("v1-core-v25"),
        );
        for (source, expected) in [
            ("((1, 2) * 3) 보여주기.", "(3, 6)"),
            ("(3 * (1, 2)) 보여주기.", "(3, 6)"),
            ("방향 := (1, 2). 배율 := 3. 답 := 방향 * 배율. 답 보여주기.", "(3, 6)"),
            ("((1, 2, 3) * 0) 보여주기.", "(0, 0, 0)"),
            ("((-2) * (1, 2)) 보여주기.", "(-2, -4)"),
            ("((1/2, 2/3) * 3) 보여주기.", "(3/2, 2/1)"),
            ("((2147483647, 2) * 3) 보여주기.", "(6442450941, 6)"),
        ] {
            let result = run(source).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(result["output_log_texts"], serde_json::json!([expected]), "{source}");
        }
        assert_eq!(v141_human_texts("((1/2, 2/3) * 3) 보여주기.").unwrap(),
            serde_json::json!(["(3/2, 2)"]));
        for (source, reason) in [
            ("((1@m, 2@m) * 3) 보여주기.", "단위"),
            ("(3 * (1@m, 2@m)) 보여주기.", "단위"),
            ("((1@m/s, 2@m/s) * 3@s) 보여주기.", "단위"),
            ("((1, 2) * 3@s) 보여주기.", "단위"),
            ("((1, 2) * (3, 4)) 보여주기.", "내적"),
        ] {
            let error = run(source).unwrap_err().to_string();
            assert!(error.contains(reason), "{source}: {error}");
        }
        assert!(run("(차림[1, 2] * 3) 보여주기.").is_err());
    }

    #[test]
    fn b01_literal_tuple_source_defaults_and_canon_roundtrip() {
        use ddonirang_core::platform::RecordFieldType as R;
        let source = "채비 { 정수묶음 := (1,\"글\",참). 소수묶음 := ((1.0 셈수로),\"글\",참). 합묶음 := (1+2,(0.1 셈수로)+(0.2 셈수로)). 복사 := 정수묶음[0..2]. }. 정수묶음[0] <- 2. 정수묶음[0] 보여주기.";
        for source in [source.to_owned(), ddonirang_lang::parse_v25_and_normalize(
            source, "b01.ddn", ddonirang_lang::NormalizationLevel::N1).unwrap()] {
            let program = DdnProgram::from_v25_source(&source, "b01.ddn").unwrap();
            let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
            let mut world = DetNuri::new();
            world.apply_patch(&output.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
            for (name, kinds) in [("정수묶음", vec!["바른수","글","참거짓"]),
                ("소수묶음",vec!["8셈수","글","참거짓"]), ("합묶음",vec!["바른수","8셈수"]), ("복사",vec!["바른수","글"])] {
                let Some(ResourceValue::Tuple { ref element_types, .. }) = world.world().get_resource_value(name) else { panic!("{name}"); };
                assert_eq!(*element_types, kinds.into_iter().map(|name| R::Named { name:name.into() }).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn n1_rational_integral_arithmetic_keeps_issued_owner() {
        let source="채비 { 값:나눔수 := 0. 합:나눔수 := 값+0. 곱:나눔수 := 값*5. 차:나눔수 := 값-값. 결과:나눔수 := 0. }. (h:나눔수) 통과:나눔수:셈씨 := { 통과 <- h. }. 결과 <- (h=10*값-5*값*값) 통과.";
        let output=DdnRunner::new(DdnProgram::from_v25_source(source,"rational-integral-owner.ddn").unwrap(),DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        for name in ["값","합","곱","차","결과"] {
            assert!(matches!(&output.resources[name],Value::Rational(_)),"{name}: {:?}",output.resources[name]);
            let exact=exact_numeric_from_value(&output.resources[name]).unwrap().unwrap();
            assert_eq!(exact.value,BigRational::from_integer(BigInt::from(0)));
        }
    }

    #[test]
    fn approximate_members_have_the_same_human_mark_as_scalars() {
        use ddonirang_core::{binary64::Binary64Value, UnitDim};
        let half = BigRational::new(1.into(), 2.into());
        let value = Value::List(vec![Value::Binary64(Binary64Value::from_exact(&half, UnitDim::NONE).unwrap()),
            Value::String("0.5".into())]);
        let (structured, human) = super::value_bridge::format_value_display(&value, false, true);
        assert_eq!(structured, "차림[0.5, 0.5]");
        assert_eq!(human.as_deref(), Some("차림[≈0.5, 0.5]"));
        assert_eq!(super::value_bridge::format_value_display(&value, false, false), (structured, None));
    }

    #[test]
    fn composite_display_intents_preserve_structured_text_and_occurrences() {
        use ddonirang_core::saved_rational::{ExactDisplayIntent, NormalizedRationalValueV1};
        let half = |intent| Value::Rational(NormalizedRationalValueV1::from_ratio_with_intent(
            BigRational::new(1.into(), 2.into()), intent));
        let value = Value::Tuple(vec![half(ExactDisplayIntent::Decimal),
            Value::List(vec![half(ExactDisplayIntent::Fraction), Value::String("1/2".into())]),
            half(ExactDisplayIntent::Legacy)]);
        let (structured, human) = super::value_bridge::format_value_display(&value, false, true);
        assert_eq!(structured, "(1/2, 차림[1/2, 1/2], 1/2)");
        assert_eq!(human.as_deref(), Some("(0.5, 차림[1/2, 1/2], 1/2)"));
        assert_eq!(super::value_bridge::format_value_display(&value, false, false), (structured, None));
    }

    #[test]
    fn degree_rejections_point_to_the_actual_operation_or_type_position() {
        for (source, advice) in [
            ("(15@도 * 2) 보여주기.", "곱할 수 없습니다"),
            ("(60@도 / 2) 보여주기.", "나눌 수 없습니다"),
            ("(30@도 < 45@도) 보여주기.", "크기를 견줄 수 없습니다"),
            ("(30@도 + 1) 보여주기.", "도 단위의 값끼리만"),
            ("(30@도 + 1@rad) 보여주기.", "도와 라디안"),
            ("각:도 := 30@도.", "도를 씨 이름으로"),
            ("(각:도) 높이:셈씨 := { 높이 <- 각. }.", "도를 씨 이름으로"),
            ("((20@도) 셈수로) 보여주기.", "라디안"),
            ("(((20@도) 사인) 셈수로) 보여주기.", "3.141592653589793 / 180"),
            ("((차림[30@도, 60@도]) 합계) 보여주기.", "차림의 합계"),
        ] {
            let error = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "degree.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap_err();
            assert!(error.contains(advice), "{source}: {error}");
            if source.contains(" * ") || source.contains(" / ") || source.contains(" < ") {
                assert!(!error.contains("라디안"), "{source}: {error}");
            }
        }
    }

    #[test]
    fn degree_formulas_are_not_numeric_comparisons_or_storable_root_sums() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "exact.ddn", Some(1), Some("v1-core-v25"),
        );
        for source in [
            "(((20@도) 사인) == ((20@도) 사인)) 보여주기.",
            "(((20@도) 사인) == ((380@도) 사인)) 보여주기.",
        ] {
            let error = run(source).unwrap_err();
            assert!(error.contains("E_VALUE_EQUALITY_UNSUPPORTED"), "{error}");
        }
        let order = run("(((20@도) 사인) < ((25@도) 사인)) 보여주기.").unwrap_err();
        assert!(order.contains("수치가 필요합니다"), "{order}");
        let sum = run("채비 { 합 := √(2) + √(3). }. (매마디)마다 { 합 보여주기. }.").unwrap_err();
        assert!(sum.contains("E_EXACT_STORAGE_UNSUPPORTED"), "{sum}");
    }

    #[test]
    fn v25_degree_angles_have_exact_results_or_preserve_a_formula() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "candidate.ddn", Some(1), Some("v1-core-v25"),
        );
        for (source, expected) in [
            ("30@도 보여주기.", "30@도"),
            ("((30@도) 사인) 보여주기.", "1/2"),
            ("((150@도) 사인) 보여주기.", "1/2"),
            ("(((-30)@도) 사인) 보여주기.", "-1/2"),
            ("(((1/2)@도 + (59/2)@도) 사인) 보여주기.", "1/2"),
            ("((750@도) 사인) 보여주기.", "1/2"),
            ("((240@도) 코사인) 보여주기.", "-1/2"),
            ("((135@도) 탄젠트) 보여주기.", "-1"),
            ("각 := 15@도. ((각 + 각) 사인) 보여주기.", "1/2"),
            ("((((45@도) 사인) * ((45@도) 사인)) == 1/2) 보여주기.", "참"),
            ("((((30@도) 탄젠트) * ((30@도) 탄젠트)) == 1/3) 보여주기.", "참"),
            ("((0) 사인) 보여주기.", "0"),
            ("(각:바른수~도) 사인:바른수:셈씨 := { 사인 <- 각. }. ((30도) 사인) 보여주기.", "30"),
        ] {
            let output = run(source).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(output["output_log_texts"], serde_json::json!([expected]), "{source}");
        }
        for name in ["사인", "코사인", "탄젠트"] {
            let source = format!("((22.5@도) {name}) 보여주기.");
            let output = run(&source).unwrap();
            let text = output["output_log_texts"][0].as_str().unwrap();
            assert!(text.contains("pi") && text.contains("180"), "{text}");
            let error = run(&format!("값:정확수 := (22.5@도) {name}.")).unwrap_err().to_string();
            assert!(error.contains("셈수로"), "{error}");
        }
        for source in ["((90@도) 탄젠트) 보여주기.", "((270@도) 탄젠트) 보여주기.",
                       "((450@도) 탄젠트) 보여주기.", "((30@도 + 1@rad)) 보여주기.",
                       "((30도) 사인) 보여주기."] {
            assert!(run(source).is_err(), "{source}");
        }
    }

    #[test]
    fn v25_counted_repeat_has_no_visible_counter() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "candidate.ddn", Some(1), Some("v1-core-v25"),
        );
        let parsed = ddonirang_lang::parse_v25("3번 되풀이 { 1 보여주기. }.", "count.ddn").unwrap();
        let [Stmt::ForEach { item, iterable, .. }] = parsed.root_stmts.as_slice() else {
            panic!("expected one count loop");
        };
        assert!(item.contains('#'));
        assert!(matches!(&iterable.kind, ddonirang_lang::ast::ExprKind::Call { func, .. }
            if func == ddonirang_lang::ast::PROGRESSION_RANGE_FORM));
        use ddonirang_lang::normalizer::{NormalizationLevel, Normalizer};
        for (source, expected) in [
            ("0번 되풀이 { (1 / 0) 보여주기. }. 7 보여주기.", vec!["7"]),
            ("3번 되풀이 { 5 보여주기. }.", vec!["5", "5", "5"]),
            ("번 := 9. 2번 되풀이 { 3번 되풀이 { 번 보여주기. }. }. 번 보여주기.", vec!["9"; 7]),
            ("3번 되풀이 { 1 보여주기. 멈추기. }.", vec!["1"]),
            ("3번 되풀이 { 1 보여주기. 건너뛰기. 2 보여주기. }.", vec!["1"; 3]),
            ("되풀이 { 1 보여주기. 멈추기. }.", vec!["1"]),
        ] {
            let original = ddonirang_lang::parse_v25(source, "count.ddn").unwrap();
            let text = Normalizer::normalize_reparseable_source(&original, NormalizationLevel::N1);
            assert!(!text.contains("횟수#"), "{text}");
            if source.contains("번 되풀이") { assert!(text.contains("번 되풀이"), "{text}"); }
            ddonirang_lang::parse_v25(&text, "normalized.ddn").unwrap();
            let normalized = run(&text).unwrap_or_else(|error| panic!("{text}: {error}"));
            let summary = run(source).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(normalized["output_log_texts"], summary["output_log_texts"], "{text}");
            assert_eq!(summary["output_log_texts"], serde_json::json!(expected), "{source}");
        }
        for source in ["-1번 되풀이 { 1 보여주기. }.", "1.5번 되풀이 { 1 보여주기. }.",
                       "3번 되풀이 { 1 보여주기. }. 멈추기."] {
            assert!(run(source).is_err(), "{source}");
        }
    }

    #[test]
    fn exact_root_product_preserves_static_number_and_conversion_contract() {
        for (source, expected) in [
            ("(√(9/4) + 5) 보여주기.", "13/2"),
            ("값:정확수 := (√(9/4) + 5). 값 보여주기.", "13/2"),
            ("((√(9/4) + 5) 나눔수로) 보여주기.", "13/2"),
            ("(√2 * √2) 보여주기.", "2"),
            ("(√(7/3) == √21/3) 보여주기.", "참"),
            ("값:정확수 := 13/2. 값 보여주기.", "13/2"),
            ("값:바른수 := √4 바른수로. 값 보여주기.", "2"),
        ] {
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "exact-root-contract.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(summary["output_log_texts"], serde_json::json!([expected]), "{source}");
        }
        for (source, expected) in [
            ("((√21/3 + 5) 나눔수로) 보여주기.", "E_EXACT_TO_RATIONAL_IRRATIONAL"),
            ("((√2 + √3) 나눔수로) 보여주기.", "E_EXACT_TO_RATIONAL_UNDECIDABLE"),
            ("(√(-1)) 보여주기.", "E_EXACT_SQRT_NEGATIVE"),
            ("((√(9/4)+5) 바른수로) 보여주기.", "E_EXACT_TO_INTEGER_NONINTEGER"),
            ("((√2+√3) 바른수로) 보여주기.", "E_EXACT_TO_INTEGER_UNDECIDABLE"),
        ] {
            let error = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "exact-root-rejection.ddn", Some(1), Some("v1-core-v25"),
            ).expect_err(source);
            assert!(error.to_string().contains(expected), "{source}: {error}");
        }
    }

    #[test]
    fn research107_mean_preserves_exact_values_and_existing_approximate_owner() {
        for (source, expected) in [
            ("((차림[0,0,1]) 평균) 보여주기.", vec!["1/3"]),
            ("((차림[0.00000000001,0.00000000003]) 평균) 보여주기.", vec!["1/50000000000"]),
            ("((차림[0.1@m,0.2@m]) 평균) 보여주기.", vec!["3/20@m"]),
            ("(((차림[0.1@m,0.2@m]) 평균) + 0.1@m) 보여주기.", vec!["1/4@m"]),
            ("자료 := 차림[0.1@m,0.2@m]. 결과 := (자료) 평균. (결과 + 0.1@m) 보여주기.", vec!["1/4@m"]),
            ("(((차림[0.1@m,0.2@m]) 합계) + 0.1@m) 보여주기.", vec!["2/5@m"]),
            ("자료 := 차림[5.05,5.15,5.25,5.15]. ((자료) 합계) / 4 보여주기.", vec!["103/20"]),
            ("자료 := 차림[4,5,6]. ((자료) 평균) >= 5 보여주기.", vec!["참"]),
            ("((차림[((2) 제곱근),((3) 제곱근)]) 평균) 보여주기.", vec!["(√(1/2) + √(3/4))"]),
            ("((차림[((4) 제곱근),((9) 제곱근)]) 평균) 보여주기.", vec!["5/2"]),
            ("((차림[1,2,3]) 합계) 보여주기.", vec!["6"]),
        ] {
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "research107-mean.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(summary["output_log_texts"], serde_json::json!(expected), "{source}");
        }
        for source in [
            "자료:(바른수)차림 := 차림[]. ((자료) 평균) >= 5 보여주기.",
            "자료:(나눔수)차림 := 차림[]. ((자료) 합계) == 0 보여주기.",
        ] {
            assert!(crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "research107-empty.ddn", Some(1), Some("v1-core-v25"),
            ).is_err(), "{source}");
        }
    }

    #[test]
    fn b01_exact_expected_decimal_uses_original_digits_and_retains_rational_owner() {
        let source = "채비 { 합:나눔수 := 0.1+0.2. 자리:나눔수 := 0.10000000001. 정수몫:나눔수 := 4/2. }. 합 보여주기. 자리 보여주기. 정수몫 보여주기.";
        let output = DdnRunner::new(DdnProgram::from_v25_source(source,"b01-exact.ddn").unwrap(), DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        for (name, numerator, denominator) in [("합","3","10"),("자리","10000000001","100000000000"),("정수몫","2","1")] {
            let value=&output.resources[name];
            assert_eq!(numeric_pack_kind(value),Some(NUMERIC_KIND_RATIONAL));
            let exact=exact_numeric_from_value(value).unwrap().unwrap();
            assert_eq!(exact.value.numer().to_string(),numerator);
            assert_eq!(exact.value.denom().to_string(),denominator);
        }
        let bad="근사:셈수 := 0.1. 정확:나눔수 := 근사.";
        let world=NuriWorld::new(); let before=world.state_hash();
        let error=DdnProgram::from_v25_source(bad,"b01-no-retag.ddn")
            .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                .run_update(&world,&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
            .err().expect("a canonical approximate value must not become rational");
        assert!(error.contains("E_TYPE_MISMATCH"),"{error}");
        assert_eq!(world.state_hash(),before);
    }

    #[test]
    fn proposed_exact_scalar_comparisons_keep_their_source_kinds() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "candidate.ddn", Some(1), Some("v1-core-v25"),
        );
        for (left, right, order) in [
            ("정수", "분수", 1), ("분수", "정수", -1),
            ("정수", "뿌리", 1), ("뿌리", "정수", -1),
            ("분수", "뿌리", 1), ("뿌리", "분수", -1),
            ("정수", "같은분수", 0), ("같은분수", "정수", 0),
            ("정수", "같은정확", 0), ("같은정확", "분수", 1),
            ("정수", "1.5", 1), ("1.5", "정수", -1),
            ("정수", "(3/2)", 1), ("분수", "2", -1),
            ("큰값", "큰분수", 1), ("큰분수", "큰값", -1),
        ] {
            for (op, result) in [
                ("==", order == 0), ("!=", order != 0), ("<", order < 0),
                ("<=", order <= 0), (">", order > 0), (">=", order >= 0),
            ] {
                let source = format!("정수:바른수 := 2. 분수:나눔수 := 3/2. 뿌리:정확수 := √(2).                     같은분수:나눔수 := 2/1. 같은정확:정확수 := 2.                     큰값:바른수 := 9007199254740993. 큰분수:나눔수 := 9007199254740992/1.                     ({left} {op} {right}) 보여주기.");
                let output = run(&source).unwrap_or_else(|error| panic!("{source}: {error}"));
                let expected = if result { "참" } else { "거짓" };
                assert_eq!(output["output_log_texts"], serde_json::json!([expected]), "{source}");
            }
        }
    }

    #[test]
    fn b01_typed_numeric_comparisons_reject_cross_kind_without_publication() {
        for op in ["==", "!=", "<", "<=", ">", ">="] {
            for (left, right) in [("정확", "근사"), ("근사", "정확"), ("정수", "근사")] {
                let source = format!("채비 {{ 정확:나눔수 := 1.0. 근사:셈수 := (1.0 셈수로). 정수:바른수 := 1. }}. 9 보여주기. ({left} {op} {right}) 보여주기.");
                let world = NuriWorld::new(); let before = world.state_hash();
                // N1 can prove this contradiction at source admission. Keep
                // the same explicit cross-kind rejection and no-publication
                // invariant, without requiring an invalid VM to be created.
                let diagnostic = DdnProgram::from_v25_source(&source, "typed-compare.ddn")
                    .and_then(|program|DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                        .run_update(&world,&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
                    .err().expect(&source);
                assert!(diagnostic.contains("E_NUMERIC_COMPARISON_TYPE_MISMATCH"), "{source}: {diagnostic}");
                assert!(diagnostic.contains("자동 변환"), "{diagnostic}");
                assert_eq!(world.state_hash(), before);
            }
        }
    }

    #[test]
    fn b01_typed_numeric_comparisons_keep_parameter_result_and_tuple_owners() {
        for source in [
            "(왼값:나눔수,오른값:셈수) 비교:참거짓:셈씨 := { 비교 <- 왼값 == 오른값. }. 정확:나눔수 := 0.5. 근사:셈수 := (0.5 셈수로). ((왼값=정확,오른값=근사) 비교) 보여주기.",
            "(원값:나눔수) 정확값:나눔수:셈씨 := { 정확값 <- 원값. }. 정확:나눔수 := 0.5. 근사:셈수 := (0.5 셈수로). (((원값=정확) 정확값) == 근사) 보여주기.",
            "정수:바른수 := 1. 근사:셈수 := (1.0 셈수로). 묶음 := (정수,근사). (묶음[0] == 묶음[1]) 보여주기.",
            "근사:셈수 := (0.5 셈수로). (((1,2) 나눔수) == 근사) 보여주기.",
            "(((2,1) 나눔수) == ((\"2\") 바른수)) 보여주기.",
        ] {
            let diagnostic=DdnProgram::from_v25_source(source,"compare-owner.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                    .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
                .err().expect(source);
            assert!(diagnostic.contains("E_NUMERIC_COMPARISON_TYPE_MISMATCH"), "{source}: {diagnostic}");
        }
    }

    #[test]
    fn b01_typed_numeric_negation_preserves_comparison_owner_and_canon() {
        for op in ["==", "!=", "<", "<=", ">", ">="] {
            for (left,right) in [("(-정확)","(-근사)"),("정확","(-근사)"),("(-정확)","근사"),("(-(-정확))","근사")] {
                let source=format!("정확:나눔수 := 0.5. 근사:셈수 := (0.5 셈수로). 9 보여주기. ({left} {op} {right}) 보여주기.");
                let canon=ddonirang_lang::parse_v25_and_normalize(&source,"negative-owner.ddn",ddonirang_lang::NormalizationLevel::N1).unwrap();
                assert_eq!(ddonirang_lang::parse_v25_and_normalize(&canon,"negative-owner.ddn",ddonirang_lang::NormalizationLevel::N1).unwrap(),canon);
                for text in [&source,&canon] {
                    let error=DdnProgram::from_v25_source(text,"negative-owner.ddn")
                        .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                            .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
                        .err().expect(text);
                    assert!(error.contains("E_NUMERIC_COMPARISON_TYPE_MISMATCH"),"{text}: {error}");
                }
            }
        }
        for source in [
            "정확:나눔수 := 0.5. 근사:셈수 := (0.5 셈수로). 복사 := 근사. (정확 == (-복사)) 보여주기.",
            "정확:나눔수 := 0.5. 근사:셈수 := (0.5 셈수로). 복사 := 근사. 복사 <- 근사. (정확 == (-복사)) 보여주기.",
        ] {
            let error=DdnProgram::from_v25_source(source,"alias-owner.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                    .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
                .err().expect(source);
            assert!(error.contains("E_NUMERIC_COMPARISON_TYPE_MISMATCH"),"{source}: {error}");
        }
        for source in [
            "왼값:셈수 := (0.5 셈수로). 오른값:셈수 := (0.5 셈수로). ((-왼값) == (-오른값)) 보여주기.",
            "왼값:나눔수 := 0.5. 오른값:나눔수 := 0.5. ((-왼값) == (-오른값)) 보여주기.",
            "원본:나눔수 := 1. 음수:나눔수 := -원본. 복사 := -원본. (음수 == 복사) 보여주기.",
            "((-1) == (-1.0)) 보여주기. ((-(1/2)) == (-0.5)) 보여주기.",
        ] {
            DdnRunner::new(DdnProgram::from_v25_source(source,"negative-controls.ddn").unwrap(),DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        }
    }

    #[test]
    fn b01_static_plan_bag_transports_independent_source_kind_and_seeded_loops() {
        for (source,expected) in [
            ("가방 := (0,차림[2]) 무작위가방.만들기. 뽑음 := (가방) 무작위가방.꺼내기. (뽑음.값+1) 보여주기.",serde_json::json!(["3"])),
            ("가방 := (0,차림[2]) 무작위가방.만들기. 미리 := (가방,1) 무작위가방.미리보기. (미리[0]+1) 보여주기.",serde_json::json!(["3"])),
            ("가방 := (0,차림[0]) 무작위가방.만들기. 별칭 := 가방. 자료 := 차림[7]. 반복수 := 0. { 반복수 < 3 }인 동안 { 뽑음 := (별칭) 무작위가방.꺼내기. 별칭 <- 뽑음.가방. 자료[뽑음.값] 보여주기. 반복수 <- 반복수+1. }.",serde_json::json!(["7","7","7"])),
            ("가방 := (0,차림[\"가\"]) 무작위가방.만들기. 뽑음 := (가방) 무작위가방.꺼내기. (뽑음.값+\"나\") 보여주기. (뽑음.값==\"가\") 보여주기. (뽑음.값==1) 보여주기.",serde_json::json!(["가나","참","거짓"])),
            ("가방 := (0,차림[참]) 무작위가방.만들기. 뽑음 := (가방) 무작위가방.꺼내기. (뽑음.값==참) 보여주기.",serde_json::json!(["참"])),
        ] {
            let result=crate::runtime_surface::run_summary_from_supported_source_profile(source,"bag-source-kind.ddn",Some(1),Some("v1-core-v25"))
                .unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(result["output_display"]["texts"],expected,"{source}");
        }
    }

    #[test]
    fn b01_static_plan_bag_never_infers_candidates_from_consumer_or_fake_fields() {
        for source in [
            "정수:바른수 := 1. 근사:셈수 := (1 셈수로). 가방 := (0,차림[정수,근사]) 무작위가방.만들기. 뽑음 := (가방) 무작위가방.꺼내기. (뽑음.값+1) 보여주기.",
            "가방 := (0,차림[1]) 무작위가방.만들기. 뽑음 := (가방) 무작위가방.꺼내기. 결과:셈수 := 뽑음.값.",
            "가방 := (0,차림[1]) 무작위가방.만들기. (거짓)이면 { 가방 <- (0,차림[0.5]) 무작위가방.만들기. }. 뽑음 := (가방) 무작위가방.꺼내기. (뽑음.값+1) 보여주기.",
            "채비 { 가방:무작위가방. }. 뽑음 := (가방) 무작위가방.꺼내기. (뽑음.값+1) 보여주기.",
            "뽑음:무작위가방 := (값:1,가방:없음). (뽑음.값+1) 보여주기.",
            "가방 := (0,차림[1]) 무작위가방.만들기. 뽑음 := (가방) 무작위가방.꺼내기. 근사:셈수 := (1 셈수로). (뽑음.값==근사) 보여주기.",
        ] {
            assert!(DdnProgram::from_v25_source(source,"bag-no-forged-kind.ddn").is_err(),"{source}");
        }
        // General legacy operation is not banned just because these candidates
        // cannot supply one numeric element type to a later consumer.
        let source="정수:바른수 := 1. 근사:나눔수 := 1.5. 가방 := (0,차림[정수,근사]) 무작위가방.만들기. 가방 보여주기.";
        crate::runtime_surface::run_summary_from_supported_source_profile(source,"bag-general-legacy.ddn",Some(1),Some("v1-core-v25")).unwrap();
    }

    #[test]
    fn b01_static_plan_selection_uses_all_source_candidates_without_consumer_retyping() {
        for (source,expected) in [
            ("자료 := 차림[1,2]. 위치 := 1. (자료[위치]+1) 보여주기.",vec!["3"]),
            ("판 := 차림[차림[1,2],차림[3,4]]. 행 := 1. 열 := 0. (판[행][열]+1) 보여주기.",vec!["4"]),
            ("자료 := 차림[1,2,3]. 처음 := 1. 끝 := 3. 조각 := 자료[처음..끝]. 위치 := 0. (조각[위치]+1) 보여주기.",vec!["3"]),
            ("자료 := 차림[차림[1,2],차림[3,4]]. 위치 := 0. 선택 := 자료[위치]. 선택 <- 자료[위치]. (선택[1]+1) 보여주기.",vec!["3"]),
            ("(자료:(바른수)차림) 늘림:(바른수)차림:셈씨 := { 결과 := (자료,3) 추가. 늘림 <- 결과. }. 값 := (자료=차림[1]) 늘림. 위치 := 1. (값[위치]+1) 보여주기.",vec!["4"]),
        ] {
            let result=crate::runtime_surface::run_summary_from_supported_source_profile(source,"n1-selection-source.ddn",Some(1),Some("v1-core-v25")).unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(result["output_display"]["texts"],serde_json::json!(expected),"{source}");
        }
        let mixed="자료 := 차림[1,0.5]. 위치 := 0. 값:셈수 := 자료[위치].";
        assert!(DdnProgram::from_v25_source(mixed,"n1-no-consumer-retag.ddn").is_err(),"an expected result must not retype the source candidates");
        let mixed_nested="자료 := 차림[차림[1,2],차림[0.5,1.5]]. 위치 := 0. 선택 := 자료[위치]. 선택 <- 자료[위치].";
        assert!(DdnProgram::from_v25_source(mixed_nested,"n1-no-nested-consumer-retag.ddn").is_err());
    }

    #[test]
    fn b01_static_plan_registered_unit_owner_keeps_dimensioned_overloads() {
        for (source,expected) in [
            ("면적 := 2@m * 3@m. 면적 보여주기.",vec!["6@m^2"]),
            ("각 := (0@rad 셈수로). (각) sin 보여주기.",vec!["0.0"]),
            ("면적 := 4@m * 4@m. ((면적 셈수로)) sqrt 보여주기.",vec!["4.0@m"]),
            ("비율 := 1@m / 1@m. 비율 보여주기.",vec!["1/1"]),
            ("비율:나눔수 := 6@m / 4@m. 비율 보여주기.",vec!["3/2"]),
            ("면적 := 2@m * 3@m. 길이 := 면적 / 3@m. 비율 := 길이 / 2@m. 비율 보여주기.",vec!["1/1"]),
        ] {
            let result=crate::runtime_surface::run_summary_from_supported_source_profile(source,"n1-unit-owner.ddn",Some(1),Some("v1-core-v25")).unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(result["output_display"]["texts"],serde_json::json!(expected),"{source}");
        }
        for source in ["((1@m 셈수로)) sin 보여주기.","((1@m 셈수로)) sqrt 보여주기.","값:나눔수 := (0@rad) sin."] {
            assert!(crate::runtime_surface::run_summary_from_supported_source_profile(source,"n1-unit-wrong.ddn",Some(1),Some("v1-core-v25")).is_err(),"{source}");
        }
        let root=crate::runtime_surface::run_summary_from_supported_source_profile("면적 := 4@m * 4@m. (면적) sqrt 보여주기.","n1-unit-root.ddn",Some(1),Some("v1-core-v25")).unwrap();
        assert_eq!(root["output_display"]["texts"],serde_json::json!(["(4)@m"]));
        for source in ["각 := 0@rad. (각) sin 보여주기."] {
            let error = crate::runtime_surface::run_summary_from_supported_source_profile(source,"n1-unit-exact.ddn",Some(1),Some("v1-core-v25")).unwrap_err();
            assert!(error.contains("E_TYPE_MISMATCH") && error.contains("셈수로"), "{source}: {error}");
        }
    }

    #[test]
    fn b01_static_plan_common_frontdoor_issues_before_execution() {
        for (source, expected) in [
            ("값:나눔수 := 0.1+0.2. (값 == (3/10)) 보여주기.", vec!["참"]),
            ("분자값 := 3. 분모값 := 10. (분자값/분모값) 보여주기.", vec!["3/10"]),
            ("시간:셈수 := (0 셈수로). 간격:셈수 := (0.02 셈수로). 시간 <- 시간+간격. 시간 보여주기.", vec!["0.02"]),
        ] {
            let program = DdnProgram::from_v25_source(source,"numeric-frontdoor.ddn").unwrap();
            assert!(program.numeric_constraint_plan.is_some());
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(source,"numeric-frontdoor.ddn",Some(1),Some("v1-core-v25")).unwrap();
            assert_eq!(summary["output_display"]["texts"],serde_json::json!(expected),"{source}");
        }
    }

    #[test]
    fn b01_static_plan_declared_su_and_scalar_math_share_owner() {
        for (source,expected) in [
            ("값:나눔수 := 0.1. 값 보여주기.",vec!["1/10"]),
            ("값:바른수 := 1. 값 보여주기.",vec!["1"]),
            ("(0 셈수로) sin 보여주기. (0 셈수로) cos 보여주기. (4 셈수로) sqrt 보여주기.",vec!["0.0","1.0","2.0"]),
            ("(값:나눔수) sin:나눔수:셈씨 := { sin <- 값. }. 정확:나눔수 := 0.1. (정확) sin 보여주기.",vec!["1/10"]),
            ("(값:나눔수) 제곱근:나눔수:셈씨 := { 제곱근 <- 값. }. 정확:나눔수 := 0.1. (정확) 제곱근 보여주기.",vec!["1/10"]),
        ] {
            let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"scalar-owner.ddn",Some(1),Some("v1-core-v25"))
                .unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(summary["output_display"]["texts"],serde_json::json!(expected),"{source}");
        }
        for source in [
            "값:나눔수 := 0.1. 99 보여주기. (값) sin 보여주기.",
            "값:바른수 := 4. 99 보여주기. (값) sin 보여주기.",
            "(0,1) cos 보여주기.",
        ] {
            let error=DdnProgram::from_v25_source(source,"scalar-rejected.ddn").err().expect(source);
            assert!(error.to_string().contains("E_TYPE_MISMATCH"),"{source}: {error}");
        }
        let domain="((-1) 셈수로) sqrt 보여주기.";
        let program=DdnProgram::from_v25_source(domain,"scalar-domain.ddn").unwrap();
        let error=DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).err().unwrap();
        assert!(error.to_string().contains("정의역"),"{error}");
    }

    #[test]
    fn b01_static_plan_coarse_collection_uses_source_call_and_return_positions() {
        for (source,expected) in [
            ("(자료:차림) 첫합:나눔수:셈씨 := { 첫합 <- 자료[0]+자료[1]. }. ((차림[0.5,1.0])) 첫합 보여주기.","3/2"),
            ("(자료:차림) 전달:차림:셈씨 := { 전달 <- 차림[자료[0],자료[1]]. }. (자료:차림) 계산:나눔수:셈씨 := { 중간 := (자료) 전달. 계산 <- 중간[0]+중간[1]. }. ((차림[0.5,1.0])) 계산 보여주기.","3/2"),
        ] {
            let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"collection-call-owner.ddn",Some(1),Some("v1-core-v25"))
                .unwrap_or_else(|error|panic!("{source}: {error}"));
            assert_eq!(summary["output_display"]["texts"],serde_json::json!([expected]));
        }
        let source="(자료:차림) 계산:나눔수:셈씨 := { 계산 <- 자료[0]+자료[1]. }. 정수값:셈수 := (1 셈수로). ((차림[0.5,정수값])) 계산 보여주기.";
        assert!(DdnProgram::from_v25_source(source,"collection-issued-conflict.ddn").is_err());
        let wrong="(값:바른수~의) 두배:바른수:셈씨 := { 두배 <- 값*2. }. 실행:움직씨 := { 99 보여주기. \"가\"의 두배 보여주기. }. () 실행하기.";
        let error=DdnProgram::from_v25_source(wrong,"course-08A-static.ddn").err().unwrap();
        assert!(error.contains("E_RUNTIME_TYPE_MISMATCH"),"{error}");
        assert!(error.contains("실행 전 원문"),"{error}");
    }

    #[test]
    fn b01_static_plan_atan2_result_requires_independent_scalar_owners() {
        use crate::numeric_constraint_plan::NumericKind;
        for (source,expected) in [
            ("((0 셈수로),(1 셈수로)) atan2 보여주기.","0.0"),
            ("((1 셈수로),(0 셈수로)) atan2 보여주기.","1.5707963267948966"),
            ("((0 셈수로),(-1 셈수로)) atan2 보여주기.","3.141592653589793"),
            ("((0 셈수로),(0 셈수로)) atan2 보여주기.","0.0"),
        ] {
            let program=DdnProgram::from_v25_source(source,"atan2-positive.ddn").unwrap();
            let Stmt::Show{expr,..}=&program.program.root_stmts[0] else {panic!("show");};
            let plan=program.numeric_constraint_plan.as_ref().unwrap();
            assert_eq!(plan.expressions.get(&expr.id),Some(&TypeRef::Named("8셈수".into())));
            let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"atan2-positive.ddn",Some(1),Some("v1-core-v25")).unwrap();
            assert_eq!(summary["output_display"]["texts"],serde_json::json!([expected]));
        }
        for source in [
            "(0,1) atan2 보여주기.",
            "값:바른수 := 1. (값,값) atan2 보여주기.",
            "값:나눔수 := 0.5. (값,값) atan2 보여주기.",
            "(1.0@rad,1.0@rad) atan2 보여주기.",
        ] {
            let program=DdnProgram::from_v25_source(source,"atan2-no-supplier.ddn").unwrap();
            let expr=program.program.root_stmts.iter().find_map(|statement|match statement {Stmt::Show{expr,..}=>Some(expr),_=>None}).unwrap();
            let plan=program.numeric_constraint_plan.as_ref().unwrap();
            assert!(plan.expressions.get(&expr.id).is_none(),"no atan2 result supplier: {source}");
            if source=="(0,1) atan2 보여주기." {assert!(plan.literals.values().all(|kind|*kind==NumericKind::Integer));}
        }
        let shadow="(y:나눔수,x:나눔수) atan2:나눔수:셈씨 := { atan2 <- y+x. }. (0.1,0.2) atan2 보여주기.";
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(shadow,"atan2-user.ddn",Some(1),Some("v1-core-v25")).unwrap();
        assert_eq!(summary["output_display"]["texts"],serde_json::json!(["3/10"]));
        for source in ["99 보여주기. ((0,1) atan2)+0.1 보여주기.","99 보여주기. (0.0) atan2 보여주기."] {
            assert!(DdnProgram::from_v25_source(source,"atan2-atomic-reject.ddn").is_err(),"{source}");
        }
        assert!(DdnProgram::from_v25_source("값 <- 0. 값 <- (값,값) atan2. 값 보여주기.","atan2-self-certification.ddn").is_err(),"atan2 output must not certify integer-default pins");
    }

    #[test]
    fn b01_static_plan_tuple_world_uses_same_position_owners() {
        let source="채비 { 묶음값 := (1,(0.5 셈수로),참). }. 묶음값[1] 보여주기.";
        let program=DdnProgram::from_v25_source(source,"numeric-tuple.ddn").unwrap();
        let runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let expected=runner.tuple_type_plan.expected("묶음값").expect("same static positional supplier");
        assert_eq!(expected,&ddonirang_core::platform::RecordFieldType::Tuple{items:["바른수","8셈수","참거짓"].into_iter()
            .map(|name|ddonirang_core::platform::RecordFieldType::Named{name:name.into()}).collect()});
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"numeric-tuple.ddn",Some(1),Some("v1-core-v25")).unwrap();
        assert_eq!(summary["output_display"]["texts"],serde_json::json!(["0.5"]));
        let rejected="채비 { 원값:바른수 := 1. 묶음값 := (원값,참). }. 묶음값[0] <- 0.5.";
        assert!(DdnProgram::from_v25_source(rejected,"numeric-tuple-wrong.ddn").is_err());
    }

    #[test]
    fn b01_static_plan_rational_tuple_uses_approved_genuine_carrier() {
        let local="묶음값 := (1,1/3,참). 묶음값[1] 보여주기.";
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(local,"numeric-tuple-local.ddn",Some(1),Some("v1-core-v25")).unwrap();
        assert_eq!(summary["output_display"]["texts"],serde_json::json!(["1/3"]));
        // S tag10 now supplies the numeric owner, not a Map/Pack shape.
        let stored="묶음값 := (1,1/3,참). 묶음값[1] 보여주기.";
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(stored,"numeric-tuple-storage.ddn",Some(1),Some("v1-core-v25")).unwrap();
        assert_eq!(summary["output_display"]["texts"],serde_json::json!(["1/3"]));
        let numeric=make_rational_pack_from_big_rational(&BigRational::new(1.into(),3.into()));
        let kind=ddonirang_core::platform::RecordFieldType::Named{name:"나눔수".into()};
        assert!(matches!(resource_value_from_typed_value(&numeric,&kind).unwrap(),ResourceValue::RationalV1(_)));
        assert!(resource_value_from_value(&numeric).is_err(),"no source-less persistence");
        let fake=make_numeric_pack(NUMERIC_KIND_RATIONAL,BTreeMap::new());
        assert_eq!(numeric_pack_kind(&fake),None);
        assert!(resource_value_from_typed_value(&fake,&kind).is_err(),"shape is not a numeric owner");
    }

    #[test]
    fn b01_static_plan_chaebi_and_hook_share_authored_global_owner() {
        let source="채비 { 시간 := 0. 간격 := 0.02. }. (매마디)마다 { 시간 <- 시간+간격. 시간 보여주기. }.";
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"numeric-chaebi.ddn",Some(1),Some("v1-core-v25")).unwrap();
        assert_eq!(summary["output_display"]["texts"],serde_json::json!(["1/50"]));
    }

    #[test]
    fn b01_static_plan_declared_field_and_element_execute_through_frontdoor() {
        for (source, expected) in [
            ("(가로:셈수, 세로:나눔수) 좌표:묶음씨 := {}. (점:좌표) 계산:셈수:셈씨 := { 계산 <- 점.가로 + (1 셈수로). }. (점=(가로=(0.5 셈수로),세로=1/3) 좌표) 계산 보여주기.", "1.5"),
            ("(값들:(셈수)차림, 번호:바른수) 계산:셈수:셈씨 := { 계산 <- 값들[번호] + (1 셈수로). }. (값들=차림[(0.5 셈수로),(1.5 셈수로)],번호=1) 계산 보여주기.", "2.5"),
        ] {
            let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"numeric-owned-fields.ddn",Some(1),Some("v1-core-v25")).unwrap();
            assert_eq!(summary["output_display"]["texts"],serde_json::json!([expected]),"{source}");
        }
    }

    #[test]
    fn b01_static_plan_conflict_is_admission_failure_not_partial_output() {
        let source = "(입력값:셈수) 근사값:셈수:셈씨 := { 근사값 <- 입력값. }. (입력값:나눔수) 정확값:나눔수:셈씨 := { 정확값 <- 입력값. }. 변수 := 1. 9 보여주기. (변수) 근사값 보여주기. (변수) 정확값 보여주기.";
        let error = DdnProgram::from_v25_source(source,"numeric-conflict.ddn").err().expect("conflict before runner exists");
        assert!(error.contains("서로 다른 씨"),"{error}");
        assert!(crate::runtime_surface::run_summary_from_supported_source_profile(source,"numeric-conflict.ddn",Some(1),Some("v1-core-v25")).is_err());
    }

    #[test]
    fn b01_original_direct_comparison_uses_static_rational_expectation() {
        let mut positives = vec![("값:나눔수 := 0.1 + 0.2.\n(값 == (3/10)) 보여주기.\n".to_string(),vec!["참"])];
        for op in ["==", "!=", "<", "<=", ">", ">="] {
            for (left,right) in [("값","(3/10)"),("(3/10)","값"),("(-값)","(-(3/10))")] {
                positives.push((format!("값:나눔수 := 0.1+0.2. 9 보여주기. ({left} {op} {right}) 보여주기."),
                    vec!["9",if matches!(op,"=="|"<="|">="){"참"}else{"거짓"}]));
            }
        }
        for source in [
            "값:나눔수 := 0.1+0.2. 복사 := 3/10. (값 == 복사) 보여주기.",
            "값:나눔수 := 0.1+0.2. ((값,참) == (3/10,참)) 보여주기.",
            "값:나눔수 := 0.1+0.2. (차림[값] == 차림[3/10]) 보여주기.",
            "(((3,10) 나눔수) == (3/10)) 보여주기.",
        ] {
            // The approved N1 integer-division/default supplier now issues
            // these exact owners before evaluation, including nested values.
            positives.push((source.to_string(),vec!["참"]));
        }
        for source in [
            "(분자값:바른수,분모값:바른수) 몫:셈수:셈씨 := { 몫 <- (분자값/분모값) 셈수로. }. 값:나눔수 := 0.1+0.2. (값 == (분자값=3,분모값=10) 몫) 보여주기.",
        ] {
            let canon=ddonirang_lang::parse_v25_and_normalize(source,"original-direct.ddn",ddonirang_lang::NormalizationLevel::N1)
                .unwrap_or_else(|error|panic!("{source}: {error}"));
            for text in [source,canon.as_str()] {
                let world=NuriWorld::new(); let before=world.state_hash();
                let error=DdnProgram::from_v25_source(text,"original-direct.ddn")
                    .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                        .run_update(&world,&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
                    .err().expect(text);
                assert!(error.contains("E_NUMERIC_COMPARISON_TYPE_MISMATCH"),"{text}: {error}");
                assert!(error.contains("자동 변환"),"{error}");
                assert_eq!(world.state_hash(),before);
            }
        }
        for source in [
            "값:나눔수 := 0.1+0.2. (값 == ((3/10)+0)) 보여주기.",
            "값:나눔수 := 0.1+0.2. (값 == (0.1+0.2)) 보여주기.",
            "값:나눔수 := 1. (값 == (2/2)) 보여주기.",
            "값:나눔수 := 0.1+0.2. 비교값:나눔수 := 3/10. (값 == 비교값) 보여주기.",
            "값:나눔수 := 0.1+0.2. (값 == ((3,10) 나눔수)) 보여주기.",
            "값:나눔수 := 0.5. (값 == 0.5) 보여주기.",
        ] {
            positives.push((source.to_string(),vec!["참"]));
        }
        // A separate uncontextualized integer division now has N1's rational
        // default; preserve its exact representation instead of Fixed64 text.
        positives.push(("((3/10) == 0.3) 보여주기. (3/10) 보여주기.".into(),vec!["참","3/10"]));
        for (source,expected) in positives {
            let canon=ddonirang_lang::parse_v25_and_normalize(&source,"original-positive.ddn",ddonirang_lang::NormalizationLevel::N1).unwrap();
            for text in [&source,&canon] {
                let summary=crate::runtime_surface::run_summary_from_supported_source_profile(text,"original-positive.ddn",Some(1),Some("v1-core-v25")).unwrap();
                assert_eq!(summary["output_display"]["texts"],serde_json::json!(expected),"{text}");
            }
        }
    }

    #[test]
    fn b01_typed_numeric_comparison_preserves_same_kind_and_pending_literals() {
        for source in [
            "왼값:나눔수 := 0.1. 오른값:나눔수 := 0.1. (왼값 == 오른값) 보여주기.",
            "왼값:셈수 := (1.0 셈수로). 오른값:셈수 := (1.0 셈수로). (왼값 == 오른값) 보여주기.",
            "(1 == 1.0) 보여주기. ((1/2) == 0.5) 보여주기.",
        ] {
            let program = DdnProgram::from_v25_source(source, "compare-compatible.ddn").unwrap();
            DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        }
    }

    #[test]
    fn b01_pending_literal_mixing_preserves_existing_scalar_execution() {
        let source="채비 { 실수:셈수 := (1 셈수로). 혼합:셈수 := (1 셈수로)+(0.2 셈수로). }. 실수 보여주기. 혼합 보여주기.";
        let output=DdnRunner::new(DdnProgram::from_v25_source(source,"pending-mixed.ddn").unwrap(),DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.resources["실수"],Value::Binary64(ddonirang_core::binary64::Binary64Value::from_bits((1f64).to_bits(), ddonirang_core::UnitDim::NONE).unwrap()));
        assert_eq!(output.resources["혼합"],Value::Binary64(ddonirang_core::binary64::Binary64Value::from_bits(1.2f64.to_bits(), ddonirang_core::UnitDim::NONE).unwrap()));
    }

    #[test]
    fn vc13_tuple_declared_callable_results_propagate_without_literal_defaults() {
        let source = r#"
            (원값:바른수) 정수전달:바른수:셈씨 := { 정수전달 <- 원값. }.
            (원값:셈수) 실수전달:셈수:셈씨 := { 실수전달 <- 원값. }.
            채비 { 정수:바른수 := 7. 실수:셈수 := (7 셈수로). 글값:글 := "가".
            정수묶음 := ((원값=정수) 정수전달,글값).
            소수묶음 := ((원값=실수) 실수전달,글값).
            복사묶음 := 정수묶음[0..2]. }.
            정수묶음[0] <- (원값=정수) 정수전달.
            정수묶음[0] 보여주기.
        "#;
        let program = DdnProgram::from_v25_source(source, "tuple-declared-call.ddn").unwrap();
        let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let mut world = DetNuri::new();
        world.apply_patch(&output.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
        let a = world.world().get_resource_value("정수묶음").unwrap();
        let b = world.world().get_resource_value("소수묶음").unwrap();
        let (ResourceValue::Tuple { element_types: a_types, items: a_items }, ResourceValue::Tuple { element_types: b_types, items: b_items }) = (&a, &b) else { panic!("typed call Tuple"); };
        assert_eq!(a_items[0], ResourceValue::Fixed64(Fixed64::from_i64(7)));
        assert!(matches!(&b_items[0], ResourceValue::Binary64V1(value) if value.number_text() == "7.0"));
        assert_eq!(&a_items[1..], &b_items[1..]);
        assert_ne!(a_types, b_types);
        assert_eq!(a_types[0], ddonirang_core::platform::RecordFieldType::Named { name: "바른수".into() });
        assert_eq!(b_types[0], ddonirang_core::platform::RecordFieldType::Named { name: "8셈수".into() });
        let bad = source.replace("정수묶음[0] <- (원값=정수) 정수전달", "정수묶음[0] <- (원값=실수) 실수전달");
        let before = world.world().state_hash();
        let error=DdnProgram::from_v25_source(&bad, "tuple-wrong-call.ddn")
            .and_then(|program|DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(world.world(), &empty_input(), &HashMap::new()).map_err(|error|error.to_string()))
            .err().expect("known incompatible callable result must not be published");
        assert!(error.contains("E_TUPLE_REPLACEMENT"),"{error}");
        assert_eq!(world.world().state_hash(), before);
        // Owner-approved literal source defaults now supply the ordered
        // child identities; the earlier no-supplier expectation is obsolete.
        let program = DdnProgram::from_v25_source("채비 { 값 := (1,\"글\",참). }. 값[0] 보여주기.", "b01-open.ddn").unwrap();
        let plan = crate::tuple_saved_type_plan::TupleSavedTypePlan::compile(
            &program.program, Some(DEFAULT_UPDATE_NAME), true,
            &program.top_level_decl_names, &program.record_schemas, program.numeric_constraint_plan.as_deref(),&program.nominal_type_ids());
        assert_eq!(plan.expected("값"), Some(&ddonirang_core::platform::RecordFieldType::Tuple {
            items: ["바른수", "글", "참거짓"].into_iter().map(|name|
                ddonirang_core::platform::RecordFieldType::Named { name: name.into() }).collect(),
        }));
    }

    #[test]
    fn vc13_tuple_source_declared_types_reach_world_without_shape_inference() {
        // A separately authored runnable product example, not a lowering of
        // the design fixture (whose standalone `가` is NAME-LINT-01).
        let source = "채비 { 정수:바른수 := 7. 실수:셈수 := (7 셈수로). 글값:글 := \"가\". 논값:참거짓 := 참. 정수묶음 := (정수,글값,논값). 소수묶음 := (실수,글값,논값). 빈묶음 := (). 중첩묶음 := (정수묶음,소수묶음). 범위묶음 := 정수묶음[0..2]. 선택묶음 := (정수묶음[1],논값). }. 정수묶음 <- (정수,글값,논값).";
        let program = DdnProgram::from_v25_source(source, "tuple-source.ddn").unwrap();
        let plan = crate::tuple_saved_type_plan::TupleSavedTypePlan::compile(&program.program, Some(DEFAULT_UPDATE_NAME), true, &program.top_level_decl_names, &program.record_schemas, program.numeric_constraint_plan.as_deref(),&program.nominal_type_ids());
        assert!(plan.expected("정수묶음").is_some(), "{plan:#?}; functions={:?}; declarations={:?}", program.functions.keys(), program.top_level_decl_names);
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let mut world = DetNuri::new();
        world.apply_patch(&output.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
        let a = world.world().get_resource_value("정수묶음").unwrap();
        let b = world.world().get_resource_value("소수묶음").unwrap();
        let (ResourceValue::Tuple { element_types: a_types, items: a_items }, ResourceValue::Tuple { element_types: b_types, items: b_items }) = (&a, &b) else { panic!("typed tuples"); };
        assert_eq!(a_items[0], ResourceValue::Fixed64(Fixed64::from_i64(7)));
        assert!(matches!(&b_items[0], ResourceValue::Binary64V1(value) if value.number_text() == "7.0"));
        assert_eq!(&a_items[1..], &b_items[1..]);
        assert_ne!(a_types, b_types);
        let mut a_bytes = Vec::new(); a.encode_canon(&mut a_bytes);
        let mut b_bytes = Vec::new(); b.encode_canon(&mut b_bytes);
        assert_ne!(a_bytes, b_bytes);
        for name in ["빈묶음", "중첩묶음", "범위묶음", "선택묶음"] { assert!(matches!(world.world().get_resource_value(name), Some(ResourceValue::Tuple { .. })), "{name}"); }
    }

    #[test]
    fn vc13_tuple_saved_project_restore_requires_same_source_type_and_is_atomic() {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        let root = "(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"app/main.ddn\", 원문=\"app/main.ddn\")], 시작=(모듈=앱, 정의=실행)) 얽음.\n";
        let body = "정수:바른수 := 7. 실수:셈수 := (7 셈수로). 글값:글 := \"가\". 논값:참거짓 := 참. 정수묶음 := (정수,글값,논값). 소수묶음 := (실수,글값,논값). 실행:움직씨 := { 정수묶음[0] <- 정수. 정수묶음[1] 보여주기. }.\n";
        let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("root.ddn".into()), entry_path: "app/main.ddn".into(), files: vec![
                SourceFile { path: "root.ddn".into(), text: root.into() },
                SourceFile { path: "app/main.ddn".into(), text: body.into() },
            ],
        }, String::new()).unwrap();
        let saved = artifact.save().unwrap();
        let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(saved.as_bytes()).unwrap();
        let make_runner = || {
            let program = DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(), ParseMode::Strict, AgeTarget::Age3).unwrap();
            let mut runner = DdnRunner::new(program, "실행");
            runner.configure_project_entry("실행").unwrap(); runner
        };
        let mut runner = make_runner();
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let mut world = DetNuri::new();
        world.apply_patch(&output.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
        let snapshot = crate::runtime_surface::runtime_state_snapshot(&world, Vec::new(), 1)["resources"].clone();
        let raw = crate::unit_wire::serialize_resource_snapshot_json(&snapshot);
        let parsed = crate::unit_wire::parse_snapshot_json(&raw).unwrap();
        // No source owner is explicit rejection, even for valid bytes/hashes.
        let mut restored = NuriWorld::new();
        restored.set_resource_value("보존".into(), ResourceValue::Bool(true));
        let before = restored.state_hash();
        assert!(crate::unit_wire::restore_world_resources_snapshot(&mut restored, &parsed).is_err());
        assert_eq!(restored.state_hash(), before);
        // A fresh compiler re-resolves the saved closure and exact entry.
        let mut reopened = make_runner();
        let plan = reopened.saved_tuple_restore_plan().unwrap();
        crate::unit_wire::restore_world_resources_with_tuple_plan(&mut restored, &parsed, Some(&plan)).unwrap();
        assert_eq!(restored.state_hash(), world.world().state_hash());
        let baseline = runner.run_update(world.world(), &empty_input(), &HashMap::new()).unwrap();
        let resumed = reopened.run_update(&restored, &empty_input(), &HashMap::new()).unwrap();
        assert_eq!(baseline.patch.ops, resumed.patch.ops);
        // Valid foreign bytes + recomputed length/hash are not type custody:
        // same raw values, declared element0 differs (바른수 versus 셈수).
        let mut forged = snapshot.clone();
        forged["value_det"]["정수묶음"] = snapshot["value_det"]["소수묶음"].clone();
        let before = restored.state_hash();
        assert!(crate::unit_wire::restore_world_resources_with_tuple_plan(&mut restored, &forged, Some(&plan)).is_err());
        assert_eq!(restored.state_hash(), before);
    }

    #[test]
    fn vc13_tuple_missing_or_conflicting_source_evidence_rejects_without_a_patch() {
        let changed = DdnProgram::from_v25_source("채비 { 처음값:바른수 := 0. 바꿀값:바른수 := 8. 상태묶음 := (처음값,). }. 상태묶음[0] <- 바꿀값.", "tuple-change.ddn").unwrap();
        let changed = DdnRunner::new(changed, DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let last = changed.patch.ops.iter().rev().find_map(|op| match op {
            PatchOp::SetResourceValue { tag, value: ResourceValue::Tuple { items, .. } } if tag == "상태묶음" => Some(items), _ => None,
        }).unwrap();
        assert_eq!(last, &vec![ResourceValue::Fixed64(Fixed64::from_i64(8))]);
        let absolute = DdnProgram::from_v25_source("채비 { 묶음값 := ((4) abs, \"가\"). }.", "tuple-absolute.ddn").unwrap();
        let absolute = DdnRunner::new(absolute, DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        assert!(absolute.patch.ops.iter().any(|op| matches!(op, PatchOp::SetResourceValue { tag, value: ResourceValue::Tuple { element_types, items } }
            if tag == "묶음값" && element_types[0] == ddonirang_core::platform::RecordFieldType::Named { name: "바른수".into() }
                && items[0] == ResourceValue::Fixed64(Fixed64::from_i64(4)))));
        for (source,code) in [
            ("채비 { 원정수:바른수 := 7. 원수:셈수 := (7 셈수로). 글값:글 := \"가\". 묶음값 := (원정수,글값). }. 묶음값 <- (원수,글값).","E_TYPE_MISMATCH"),
        ] {
            let world = NuriWorld::new(); let before = world.state_hash();
            let error=DdnProgram::from_v25_source(source, "tuple-unsupported.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
                    .run_update(&world,&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
                .err().expect("unsupported or conflicting owner must reject");
            assert!(error.contains(code), "{error}");
            assert_eq!(world.state_hash(), before);
        }
        // Source provenance, not
        // the limited reference Python's whitelist, owns the declared type.
        let program = DdnProgram::from_v25_source("채비 { 입력수:바른수 := 7. 묶음값 := (입력수,). }.", "tuple-su.ddn").unwrap();
        let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        assert!(output.patch.ops.iter().any(|op| matches!(op, PatchOp::SetResourceValue { tag, value: ResourceValue::Tuple { element_types, .. } }
            if tag == "묶음값" && element_types == &vec![ddonirang_core::platform::RecordFieldType::Named { name: "바른수".into() }])));
    }

    #[test]
    fn vc13_tuple_constant_arithmetic_selection_preserves_positions_and_alias() {
        // RD-352 requires compile-time static positions, not literal-only
        // positions. This uses the unchanged raw source frontdoor.
        let source = r#"검사:참거짓:셈씨 := {
            값 := (1, "글", 참). 이전 := 값.
            값[(1 + 0)] <- "바뀜".
            검사 <- 값[(2 / 2)] == "바뀜"
                그리고 이전[(1.5 - 0.5)] == "글"
                그리고 값[(0.5 * 4)] == 참.
        }. 채비 { 결과 := 거짓. }. 결과 <- () 검사."#;
        let analysis = crate::source_analysis::analyze_source(crate::source_analysis::SourceAnalysisRequest {
            source_text: source.into(), path: "tuple-constant-expression.ddn".into(),
            analysis_generation: 0, source_profile_identity: V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),
        });
        assert!(analysis.diagnostics.is_empty(), "{:?}", analysis.diagnostics);
        let program = DdnProgram::from_v25_source(source, "tuple-constant-expression.ddn").unwrap();
        let world = NuriWorld::new();
        let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
            .run_update(&world, &empty_input(), &HashMap::new()).unwrap();
        assert_eq!(output.resources["결과"], Value::Bool(true));
        let saved_source = "채비 { 정수:바른수 := 7. 글값:글 := \"가\". 위치값 := (정수,글값). 선택값 := (위치값[(1 - 1)],글값). }. 위치값[(2 / 2)] <- 글값.";
        let program = DdnProgram::from_v25_source(saved_source, "tuple-static-source-type.ddn").unwrap();
        let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
            .run_update(&world, &empty_input(), &HashMap::new()).unwrap();
        assert!(output.patch.ops.iter().any(|op| matches!(op,
            PatchOp::SetResourceValue { tag, value:ResourceValue::Tuple { element_types, .. } }
                if tag=="선택값" && element_types==&vec![
                    ddonirang_core::platform::RecordFieldType::Named { name:"바른수".into() },
                    ddonirang_core::platform::RecordFieldType::Named { name:"글".into() },
                ])));
    }

    #[test]
    fn vc13_tuple_conditional_selection_write_keeps_source_bound_positions() {
        let source = r#"채비 { 정수:바른수 := 7. 글값:글 := "가". 위치값 := (정수, 글값). }.
            실행:움직씨 := { (참)이면 { 위치값[(1.5 - 0.5)] <- "나". } 아니면 { 위치값[0] <- 8. }. }."#;
        let program = DdnProgram::from_v25_source(source, "tuple-conditional-write.ddn").unwrap();
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        runner.configure_project_entry("실행").unwrap();
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        assert_eq!(output.resources["위치값"], Value::Tuple(vec![
            Value::Fixed64(Fixed64::from_i64(7)), Value::String("나".into()),
        ]));
        assert!(output.patch.ops.iter().any(|op| matches!(op,
            PatchOp::SetResourceValue { tag, value: ResourceValue::Tuple { element_types, .. } }
                if tag == "위치값" && element_types == &vec![
                    ddonirang_core::platform::RecordFieldType::Named { name: "바른수".into() },
                    ddonirang_core::platform::RecordFieldType::Named { name: "글".into() },
                ])));
    }

    #[test]
    fn vc13_tuple_rejects_dynamic_wrong_type_and_unbound_persistence() {
        for (body,code) in [
            ("위치 := 0. 값 := (1, \"글\"). 검사 <- 값[위치].","E_CHECK_TUPLE_SELECTION"),
            ("값 := (1, \"글\"). 값[0] <- \"잘못된씨\". 검사 <- 1.","E_TUPLE_REPLACEMENT"),
            ("값 := (1, \"글\"). 값[0..2] <- (2, 참). 검사 <- 1.","E_TUPLE_REPLACEMENT"),
            ("값 := (1, \"글\"). 검사 <- 값[2].","E_CHECK_TUPLE_SELECTION"),
        ] {
            let source=format!("검사:바른수:셈씨 := {{ {body} }}. 결과 := () 검사.");
            let world=NuriWorld::new();let before=world.state_hash();
            let error=DdnProgram::from_v25_source(&source,"vc13-error.ddn").and_then(|program|
                DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&world,&empty_input(),&HashMap::new()))
                .err().expect("invalid selection must fail before output publication");
            assert!(error.contains(code),"{body}: {error}");
            assert_eq!(world.state_hash(),before);
        }
        let value=Value::Tuple(vec![Value::Bool(true)]);
        assert!(resource_value_from_value(&value).err().unwrap().to_string().contains("E_TUPLE_PERSISTENCE_UNBOUND"));
    }

    #[test]
    fn beta1_text_bool_resources_use_typed_committed_values() {
        let program=DdnProgram::from_v25_source("채비 { 글값 := \"참\". 참값 := 참. 거짓값 := 거짓. }.","글참거짓.ddn").unwrap();
        let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let output=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert!(output.patch.ops.iter().all(|op| !matches!(op,PatchOp::SetResourceJson {..})));
        let mut world=DetNuri::new();
        world.apply_patch(&output.patch,0,&mut ddonirang_core::signals::VecSignalSink::default());
        assert!(world.world().resource_json_entries().is_empty());
        assert_eq!(world.world().get_resource_value("글값"),Some(ResourceValue::String("참".into())));
        assert_eq!(world.world().get_resource_value("참값"),Some(ResourceValue::Bool(true)));
        assert_eq!(world.world().get_resource_value("거짓값"),Some(ResourceValue::Bool(false)));
        let copy=DdnProgram::from_v25_source("채비 { 글복사 := 글값. 참복사 := 참값. }.","복사.ddn").unwrap();
        let output=DdnRunner::new(copy,DEFAULT_UPDATE_NAME).run_update(world.world(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.resources["글복사"],Value::String("참".into()));
        assert_eq!(output.resources["참복사"],Value::Bool(true));
    }

    #[test]
    fn beta1_typed_resource_admission_rejects_legacy_and_cross_lane_without_change() {
        let mut legacy=NuriWorld::new();legacy.set_resource_json("글값".into(),"참".into());
        let mut duplicate=NuriWorld::new();duplicate.set_resource_fixed64("글값".into(),Fixed64::from_i64(1));
        duplicate.set_resource_value("글값".into(),ResourceValue::String("참".into()));
        for world in [legacy,duplicate] {
            let before=format!("{world:?}");
            let program=DdnProgram::from_v25_source("복사 := 글값.","거부.ddn").unwrap();
            let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
            assert!(runner.run_update(&world,&empty_input(),&HashMap::new()).err().unwrap().contains("E_RESOURCE_SNAPSHOT_INVALID"));
            assert_eq!(format!("{world:?}"),before);
        }
        let program=DdnProgram::from_v25_source("같은값 := 1. 같은값 <- 참.","이중통로.ddn").unwrap();
        assert!(DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).is_err());
    }

    #[test]
    fn beta1_typed_bool_restore_rejects_text_substitution_for_declared_binding() {
        let program=DdnProgram::from_source("채비 { 고정:참거짓 <- 거짓. }. 고정 보여주기.","형결속.ddn").unwrap();
        let runner=DdnRunner::new(program,"매틱");
        let mut world=NuriWorld::new();world.set_resource_value("고정".into(),ResourceValue::String("참".into()));
        let before=format!("{world:?}");
        assert!(runner.validate_persisted_records(&world).is_err());
        assert_eq!(format!("{world:?}"),before);
        world.set_resource_value("고정".into(),ResourceValue::Bool(true));
        runner.validate_persisted_records(&world).unwrap();
    }

    #[test]
    fn beta1_reference_admitted_world_tuple_survives_actual_source_copy_and_patch(){
        let saved=ResourceValue::IdentityReference(ddonirang_core::platform::IdentityReferenceValueV1{
            profile_version:1,target_type_identity:vec![0x11,0],owner_space_identity:vec![2;32],target_identity:vec![3;32],generation:0,
            temporary_scope: None,
        }.into());
        let runtime=value_from_resource_value(&saved);assert_eq!(resource_value_from_value(&runtime).unwrap(),saved);
        let mut world=NuriWorld::new();world.set_resource_value("원래".into(),saved.clone());
        let program=DdnProgram::from_v25_source("채비 { 복사 := 원래. }.","참조값.ddn").unwrap();
        let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let output=runner.run_update(&world,&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.resources["복사"],runtime);
        assert!(output.patch.ops.iter().any(|op|matches!(op,PatchOp::SetResourceValue{tag,value} if tag=="복사"&&value==&saved)));
        assert_eq!(world.get_resource_value("원래"),Some(saved));
    }

    #[test]
    fn beta1_atom_admitted_world_value_survives_actual_source_copy_and_patch() {
        let (_,contract)=crate::registered_atom_contract::RecordedAtomContract::record(b"owner",&[vec![1]]).unwrap();
        let saved=ResourceValue::RegisteredAtom(contract.admitted_value(b"owner",&[1]).unwrap().into());
        let runtime=value_from_resource_value(&saved);
        assert_eq!(resource_value_from_value(&runtime).unwrap(),saved);
        let mut world=NuriWorld::new();world.set_resource_value("원래".into(),saved.clone());
        let program=DdnProgram::from_v25_source("채비 { 복사 := 원래. }.","등록값.ddn").unwrap();
        let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let output=runner.run_update(&world,&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.resources["복사"],runtime);
        assert!(output.patch.ops.iter().any(|op| matches!(op,PatchOp::SetResourceValue {tag,value} if tag=="복사" && value==&saved)));
        assert_eq!(world.get_resource_value("원래"),Some(saved));
    }

    #[test]
    fn vc04_atom_semantic_equality_is_consistent_inside_containers() {
        let (_, first) = crate::registered_atom_contract::RecordedAtomContract::record(
            b"owner", &[vec![1]],
        ).unwrap();
        let (_, extended) = crate::registered_atom_contract::RecordedAtomContract::record(
            b"owner", &[vec![1], vec![2]],
        ).unwrap();
        let left = ResourceValue::RegisteredAtom(first.admitted_value(b"owner", &[1]).unwrap().into());
        let right = ResourceValue::RegisteredAtom(extended.admitted_value(b"owner", &[1]).unwrap().into());
        // 저장 근거는 다르지만, 등록 owner와 원자의 의미 정체는 같다.
        assert_ne!(left, right);
        let mut world = NuriWorld::new();
        world.set_resource_value("원래".into(), left.clone());
        world.set_resource_value("다른출처".into(), right.clone());
        let before = world.state_hash();
        let source = "채비 { 직접 := 원래 == 다른출처. 목록 := 차림[원래] == 차림[다른출처]. 묶음 := (원래,) == (다른출처,). }.";
        let program = DdnProgram::from_v25_source(source, "등록원자비교.ddn").unwrap();
        let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
            .run_update(&world, &empty_input(), &HashMap::new()).unwrap();
        for name in ["직접", "목록", "묶음"] {
            assert_eq!(output.resources[name], Value::Bool(true), "{name}");
        }
        let left_value = value_from_resource_value(&left);
        let right_value = value_from_resource_value(&right);
        assert_eq!(left_value, right_value, "공유 Value 의미 비교");
        assert!(values_equal(
            &Value::Tuple(vec![left_value.clone()]),
            &Value::Tuple(vec![right_value.clone()]),
        ), "Tuple 보조 비교도 같은 원자 정체를 사용해야 한다");
        assert_eq!(Value::List(vec![left_value]), Value::List(vec![right_value]));
        let different_atom = value_from_resource_value(&ResourceValue::RegisteredAtom(
            extended.admitted_value(b"owner", &[2]).unwrap().into(),
        ));
        let (_, other_owner) = crate::registered_atom_contract::RecordedAtomContract::record(
            b"other-owner", &[vec![1]],
        ).unwrap();
        let different_owner = value_from_resource_value(&ResourceValue::RegisteredAtom(
            other_owner.admitted_value(b"other-owner", &[1]).unwrap().into(),
        ));
        for other in [different_atom, different_owner] {
            let original = value_from_resource_value(&left);
            assert!(!values_equal(&original, &other));
            assert_ne!(original.clone(), other.clone());
            assert!(!values_equal(&Value::Tuple(vec![original]), &Value::Tuple(vec![other])));
        }
        assert_eq!(world.get_resource_value("원래"), Some(left));
        assert_eq!(world.get_resource_value("다른출처"), Some(right));
        assert_eq!(world.state_hash(), before);
    }

    #[test]
    fn beta1_bytes_explicit_nfc_provenance_uses_the_same_byte_owner() {
        let source="채비 { 보존 := (글=\"가\") UTF8바이트열로. }. (바이트열=보존) UTF8NFC글로 보여주기.";
        let program=DdnProgram::from_v25_source(source,"바이트열.ddn").unwrap();
        let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let output=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        let bytes=ddonirang_core::bytes::ByteSequence::encode_utf8_exact("가");
        assert!(matches!(output.resources.get("보존"),Some(Value::Bytes(value)) if value==&bytes));
        assert_eq!(output.explicit_nfc_provenance.len(),1);
        let provenance=&output.explicit_nfc_provenance[0].1;
        assert_eq!(provenance.unicode_version,(17,0,0));
        assert_eq!(provenance.source_bytes_storage_sha256,bytes.storage_sha256());
        assert_eq!(provenance.decoded_text,"가");
    }

    #[test]
    fn alpha3_tensor_named_source_roundtrip_and_distinct_identity() {
        // RD-385/386/389/510/674/682/683, not tensor_v0 compatibility evidence.
        let source = r#"
채비 {
벡터 := (차림=차림[1,2],원소씨=셈수,모양=(2,)) 텐서로.
목록 := (텐서=벡터) 차림으로.
영차원 := (차림=7,원소씨=셈수,모양=()) 텐서로.
빈판 := (차림=() 차림,원소씨=셈수,모양=(0,3)) 텐서로.
빈결과 := (텐서=빈판) 차림으로.
행렬:(원소씨=셈수,모양=(2,2)) 텐서씨 := (차림=차림[차림[1,2],차림[3,4]],원소씨=셈수,모양=(2,2)) 텐서로.
확인 := 행렬.
}.
벡터 <- (차림=차림[3,4],원소씨=셈수,모양=(2,)) 텐서로.
"#;
        let program = DdnProgram::from_v25_source(source, "tensor.ddn").unwrap();
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let RuntimeValue::Tensor(vector) = &output.resources["벡터"] else { panic!("typed Tensor"); };
        assert_eq!(vector.shape(), &[2]);
        assert_eq!(vector.elements(), &[Fixed64::from_i64(3),Fixed64::from_i64(4)]);
        let RuntimeValue::Tensor(scalar) = &output.resources["영차원"] else { panic!("rank 0"); };
        assert!(scalar.shape().is_empty());
        assert!(!values_equal(&output.resources["영차원"], &RuntimeValue::Fixed64(Fixed64::from_i64(7))));
        assert!(!values_equal(&output.resources["벡터"], &output.resources["목록"]));
        assert!(matches!(&output.resources["빈결과"], RuntimeValue::List(items) if items.is_empty()));
        let restored = crate::unit_wire::resource_value_from_detjson(
            &crate::unit_wire::resource_value_to_detjson(&crate::unit_wire::tensor_to_resource(vector).unwrap())).unwrap();
        assert_eq!(value_canon(&value_from_resource_value(&restored)), value_canon(&output.resources["벡터"]));
        assert!(matches!(&output.resources["확인"], RuntimeValue::Tensor(value) if value.shape() == [2,2]));
    }

    #[test]
    fn alpha3_tensor_source_single_axis_selection_and_persistent_update() {
        // RD-388/391: this is actual source, not harness lowering.
        let source = r#"
채비 {
판 := (차림=차림[차림[1,2],차림[3,4]],원소씨=셈수,모양=(2,2)) 텐서로.
옛판 := 판.
둘째줄 := 판[1].
마지막 := 판[1][1].
바꾼값 := 0.
옛값 := 0.
}.
판[1][0] <- 9.
바꾼값 <- 판[1][0].
옛값 <- 옛판[1][0].
"#;
        let program = DdnProgram::from_v25_source(source,"tensor-selection.ddn").unwrap();
        let mut runner = DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let output = runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert!(matches!(&output.resources["둘째줄"],RuntimeValue::Tensor(t) if t.shape() == [2]));
        assert_eq!(output.resources["마지막"],RuntimeValue::Fixed64(Fixed64::from_i64(4)));
        assert_eq!(output.resources["바꾼값"],RuntimeValue::Fixed64(Fixed64::from_i64(9)));
        assert_eq!(output.resources["옛값"],RuntimeValue::Fixed64(Fixed64::from_i64(3)));
    }

    #[test]
    fn alpha3_tensor_multi_axis_source_slices_and_result_flow() {
        // RD-388/391: one bracket group is not nested list selection.
        let source = r#"
채비 {
판 := (차림=차림[차림[1,2,3],차림[4,5,6]],원소씨=셈수,모양=(2,3)) 텐서로.
옛판 := 판.
마지막 := 판[1,2].
가운데 := 판[:,1..2].
빈판 := 판[2..2,:].
새열 := (차림=차림[차림[8],차림[9]],원소씨=셈수,모양=(2,1)) 텐서로.
뒤 := 0.
이전 := 0.
}.
판[:,1..2] <- 새열.
판[1,2] <- 7.
판[0..1,:][0][0] <- 10.
새열 -> 판[:,1..2].
뒤 <- 판[0,0].
이전 <- 옛판[0,0].
"#;
        let program = DdnProgram::from_v25_source(source,"tensor-multi.ddn").unwrap();
        let mut runner = DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let output = runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).unwrap();
        assert_eq!(output.resources["마지막"],RuntimeValue::Fixed64(Fixed64::from_i64(6)));
        assert_eq!(output.resources["뒤"],RuntimeValue::Fixed64(Fixed64::from_i64(10)));
        assert_eq!(output.resources["이전"],RuntimeValue::Fixed64(Fixed64::from_i64(1)));
        assert!(matches!(&output.resources["가운데"],RuntimeValue::Tensor(t) if t.shape() == [2,1] && t.elements() == [Fixed64::from_i64(2),Fixed64::from_i64(5)]));
        assert!(matches!(&output.resources["빈판"],RuntimeValue::Tensor(t) if t.shape() == [0,3] && t.elements().is_empty()));
        assert!(matches!(&output.resources["판"],RuntimeValue::Tensor(t) if t.elements() == [10,8,3,4,9,7].map(Fixed64::from_i64)));
    }

    // Two rejections say how to fix the source instead of naming inner nodes.
    #[test]
    fn rejections_of_untyped_unit_lists_and_formula_answers_say_the_fix() {
        let run = |source: &str| DdnProgram::from_v25_source(source,"fix.ddn")
            .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()));
        let error = run("x := 차림[1@m, 2@m].\n(x[0] + 1@m) 보여주기.").err().expect("unit list").to_string();
        assert!(error.contains("E_TYPE_MISMATCH") && error.contains("`x:(바른수@m)차림`") && !error.contains("가방"), "{error}");
        for source in [
            "번 := 2. 답:나눔수 := 0.\n답 <- ((x=번) 수식{x/3}). 답 보여주기.",
            "번 := 2.\n(((x=번) 수식{x/3}) + 1) 보여주기.",
        ] {
            let error = run(source).err().expect(source).to_string();
            assert!(error.contains("E_TYPE_MISMATCH") && error.contains("`나눔수로`") && !error.contains("owner"), "{source}: {error}");
        }
        for valid in [
            "x:(바른수@m)차림 := 차림[1@m, 2@m].\n(x[0] + 1@m) 보여주기.",
            "번 := 2. 답:나눔수 := 0.\n답 <- ((x=번) 수식{x/3}) 나눔수로. 답 보여주기.",
            "번 := 2.\n((((x=번) 수식{x/3}) 나눔수로) + 1) 보여주기.",
        ] { run(valid).unwrap_or_else(|error|panic!("{valid}: {error}")); }
    }

    #[test]
    fn declared_list_keeps_its_element_kind_and_inferred_list_accepts_exact_numbers() {
        let run = |source: &str| DdnProgram::from_v25_source(source,"list.ddn")
            .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()));
        for source in [
            "ㄱ := 차림[0.5, 1].", "ㄱ := 차림[1, 0.5].",
            "ㄱ := 차림[1, 2]. ㄱ[0] <- 1/2.",
            "ㄱ := 차림[1/2, 2/3]. ㄱ[0] <- 1.",
            "ㄱ:(나눔수)차림 := 차림[0.5, 1.0].",
            "ㄱ:(바른수)차림 := 차림[1, 2].",
        ] {
            assert!(run(source).is_ok(), "{source}");
        }
        for source in [
            "ㄱ:(바른수)차림 := 차림[1, 1/2].",
            "ㄱ:(나눔수)차림 := 차림[1/2, 1].",
            "ㄱ:(바른수)차림 := 차림[1, 2]. ㄱ[0] <- 1/2.",
            "ㄱ:(나눔수)차림 := 차림[1/2, 2/3]. ㄱ[0] <- 1.",
            "ㄱ:(바른수)차림 := 차림[1, 2]. ㄱ <- 차림[1, 1/2].",
            "ㄱ:(나눔수)차림 := 차림[1/2, 2/3]. ㄱ <- 차림[1/2, 1].",
            "ㄱ := 차림[1, (1 셈수로)].",
        ] {
            assert!(run(source).is_err(), "{source}");
        }
        let error = run("ㄱ := 차림[\"가\", 1].\nㄱ 보여주기.").err().expect("text").to_string();
        assert!(error.contains("기대=글") && error.contains("실제=바른수") && !error.contains("(나눔수)차림"), "{error}");
        for valid in ["ㄱ := 차림[0.5, 1.0].\nㄱ 보여주기.", "ㄱ := 차림[1, 2].\nㄱ 보여주기."] {
            assert!(run(valid).is_ok(), "{valid}");
        }
    }

    #[test]
    fn alpha3_tensor_rejects_ragged_mismatched_element_and_replacement() {
        let prefix = "판 <- (차림=차림[1,2],원소씨=셈수,모양=(2,)) 텐서로.\n";
        for invalid in [
            "판 <- (차림=차림[1,2,3],원소씨=셈수,모양=(3,)) 텐서로.",
            "판 <- 차림[1,2].",
            "판 <- (차림=차림[1,\"가\"],원소씨=셈수,모양=(2,)) 텐서로.",
            "다른판 <- (차림=차림[차림[1,2],차림[3]],원소씨=셈수,모양=(2,2)) 텐서로.",
            "다른판:(원소씨=셈수,모양=(3,)) 텐서씨 := (차림=차림[1,2],원소씨=셈수,모양=(2,)) 텐서로.",
            "다른판 <- (텐서=차림[1,2]) 차림으로.",
            "판[2] <- 9.",
            "판[0.5] <- 9.",
            "값 <- 판[-1].",
            "값 <- 판[0.5].",
            "값 <- 판[:,0].",
            "값 <- 판[0,0].",
            "판[:] <- 9.",
            "판[:] <- (차림=차림[1],원소씨=셈수,모양=(1,)) 텐서로.",
        ] {
            let world = NuriWorld::new();
            let before = format!("{world:?}");
            // Known numeric conflicts are rejected before VM construction;
            // shape/bounds failures still exercise the runtime owner below.
            let outcome=DdnProgram::from_v25_source(&format!("{prefix}{invalid}"),"bad-tensor.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&world,&empty_input(),&HashMap::new()));
            assert!(outcome.is_err(), "must reject: {invalid}");
            assert_eq!(format!("{world:?}"),before);
        }
    }

    #[test]
    fn source_without_statements_says_there_is_nothing_to_run() {
        for source in ["(ㄱ:바른수) 두배:바른수:셈씨 := { 두배 <- ㄱ * 2. }.\n", "", "// 주석만\n"] {
            let error = DdnProgram::from_v25_source(source,"empty.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()))
                .err().expect(source).to_string();
            assert!(error.contains("실행할 문장이 없습니다") && !error.contains("매마디"), "{source:?}: {error}");
        }
    }

    #[test]
    fn exact_unit_powers_keep_the_spelling_boundary_and_root() {
        let run = |source: &str| {
            let program = DdnProgram::from_v25_source(source, "unit-power.ddn")?;
            DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
        };
        for (source, expected) in [
            ("2@m ^ 2 보여주기.", "4@m^2"),
            ("2@m^2 보여주기.", "2@m^2"),
            ("(2@m)^2 보여주기.", "4@m^2"),
            ("길이 := 2@m. (길이 ^ 2) 보여주기.", "4@m^2"),
            ("((2@m ^ 2) 제곱근) 보여주기.", "(2)@m"),
            ("((4@m^2) 제곱근) 보여주기.", "(2)@m"),
            ("(2@m ^ (1 + 2)) 보여주기.", "8@m^3"),
            ("(2@m ^ 1) 보여주기.", "2@m"),
            ("(2@m ^ 0) 보여주기.", "1/1"),
            ("(2 ^ 2) 보여주기.", "4/1"),
            ("(2@m/m ^ 0) 보여주기.", "1/1"),
            ("(2@m/m ^ 1) 보여주기.", "2/1"),
            ("(2@m/m ^ 2) 보여주기.", "4/1"),
            ("(2@m/m ^ 3) 보여주기.", "8/1"),
            ("(1@m/m ^ 129) 보여주기.", "1/1"),
            ("(1@1/m ^ 128) 보여주기.", "1@1/m^128"),
            ("1@1/m^128 보여주기.", "1@1/m^128"),
            ("(((-2@m) ^ 2) 제곱근) 보여주기.", "(2)@m"),
        ] {
            let output = run(source).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(output.display_outputs.len(), 1);
            assert_eq!(output.display_outputs[0].text, expected, "{source}");
        }
        assert_eq!(v141_human_texts("(2@m ^ 0) 보여주기.").unwrap(), serde_json::json!(["1"]));
        for source in [
            "(1@1/m ^ 129) 보여주기.", "(2@m ^ 2.0) 보여주기.", "(2@m ^ (1.0 + 1)) 보여주기.",
            "(0@m ^ 0) 보여주기.", "(2@m ^ 128) 보여주기.", "(2@m^2 ^ 64) 보여주기.",
            "(2@m ^ (0 - 1)) 보여주기.", "(2@m ^ (1 / 2)) 보여주기.", "(2@m ^ 2@s) 보여주기.",
        ] {
            assert!(run(source).is_err(), "{source}");
        }
    }

    #[test]
    fn exact_unit_power_resumes_without_repeating_the_work() {
        let source = "넓이 := 2@m ^ 2. 넓이 보여주기. ((넓이) 제곱근) 보여주기. (2@m ^ 7) 보여주기. (2@m/m ^ 2) 보여주기. (2@m/m ^ 3) 보여주기.";
        let program = DdnProgram::from_v25_source(source, "unit-power-slice.ddn").unwrap();
        let (world, input, defaults) = (NuriWorld::new(), empty_input(), HashMap::new());
        let whole = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME)
            .run_update(&world, &input, &defaults).unwrap();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
        let resumed = sliced.run_update(&world, &input, &defaults).unwrap();
        assert!(sliced.ordinary_slice_budget.as_ref().unwrap().renewals() > 1);
        assert_eq!(whole.work_cost.counters, resumed.work_cost.counters);
        assert_eq!(whole.display_outputs, resumed.display_outputs);
        assert_eq!(format!("{:?}", whole.patch.ops), format!("{:?}", resumed.patch.ops));
        assert_eq!(whole.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["4@m^2", "(2)@m", "128@m^7", "4/1", "8/1"]);
    }

    #[test]
    fn power_exponent_fraction_rejection_names_the_integer_conversion() {
        let run = |source: &str| DdnProgram::from_v25_source(source,"power.ddn")
            .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()));
        for invalid in ["(2 ^ (3 ^ 2)) 보여주기.", "(2 ^ 3 ^ 2) 보여주기.", "ㄱ := 3 ^ 2.\n(2 ^ ㄱ) 보여주기.", "(2 ^ (6 / 3)) 보여주기."] {
            let error = run(invalid).err().expect(invalid).to_string();
            assert!(error.contains("`2 ^ ((3 ^ 2) 바른수로)`"), "{invalid}: {error}");
        }
        for valid in ["(2 ^ ((3 ^ 2) 바른수로)) 보여주기.", "(2 ^ (3 + 2)) 보여주기.", "((2 ^ 3) ^ 2) 보여주기.", "(2 ^ (0 - 1)) 보여주기."] {
            assert!(run(valid).is_ok(), "{valid}");
        }
    }

    // The picture of a madi is the engine's own resource. An exact 나눔수 in a
    // drawn position must not stop the next madi for want of a source kind.
    #[test]
    fn a_shape_at_an_exact_fraction_does_not_stop_the_next_madi() {
        let hosted=|source:&str|DdnProgram::from_supported_source_profile_with_mode(source,"shape.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25);
        for (source, shown) in [
            ("채비 { x:나눔수 := 0. }.\n(매마디)마다 { x <- x + 1/2. x 보여주기. }.\n모양 { 원(x, 0, r=0.2, 색=\"#f59e0b\"). }.", "5/1"),
            ("채비 { x:나눔수 := 0. }.\n(매마디)마다 { x <- x + 0.5. x 보여주기. }.\n모양 { 원(x, 0, r=0.2, 색=\"#f59e0b\"). }.", "5/1"),
            ("채비 { 반:나눔수 := 1/5. }.\n(매마디)마다 { 반 보여주기. }.\n모양 { 원(0, 0, r=반, 색=\"#f59e0b\"). }.", "1/5"),
        ] {
            let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
            let mut runner=DdnRunner::new(hosted(source).unwrap(),DEFAULT_UPDATE_NAME);
            let mut world=DetNuri::new();
            let mut last=String::new();
            for tick in 0..10 {
                let output=runner.run_update(world.world(),&empty_input(),&defaults).unwrap_or_else(|error|panic!("{source}\nmadi {tick}: {error}"));
                assert!(output.resources.contains_key(super::BOGAE_DRAWLIST_RESOURCE),"{source}");
                // Every entry of a drawn item is filed under its own key,
                // or the saved form of the item is refused when read back.
                let Some(Value::List(items))=output.resources.get(super::BOGAE_DRAWLIST_RESOURCE) else {panic!("{source}")};
                for item in items {
                    let Value::Map(entries)=item else {panic!("{source}")};
                    assert!(entries.iter().all(|(filed,entry)|*filed==super::map_key_canon(&entry.key)),"{source}");
                }
                last=output.display_outputs.last().unwrap().text.clone();
                world.apply_patch(&output.patch,tick as u64,&mut ddonirang_core::signals::VecSignalSink::default());
            }
            assert_eq!(last,shown,"{source}");
        }
    }

    // Drawing writes the picture alone. A hook that draws must keep every world
    // name's stored kind, exactly as the same hook without the drawing does.
    #[test]
    fn a_hook_that_draws_stores_what_the_same_hook_stores_without_it() {
        let shown=|source:&str|{
            let program=DdnProgram::from_supported_source_profile_with_mode(source,"shape.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25).unwrap();
            let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
            let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);let mut world=DetNuri::new();
            (0..8).map(|tick|{
                let output=runner.run_update(world.world(),&empty_input(),&defaults).unwrap_or_else(|error|panic!("{source}\nmadi {tick}: {error}"));
                world.apply_patch(&output.patch,tick as u64,&mut ddonirang_core::signals::VecSignalSink::default());
                output.display_outputs.iter().map(|shown|shown.text.clone()).collect::<Vec<_>>()
            }).collect::<Vec<_>>()
        };
        let shape="모양 { 원(x, 0, r=0.2, 색=\"#f59e0b\"). }. ";
        for (setup,body) in [
            ("x:나눔수 := 0.","x <- x + 1/2. @x 보여주기."),
            ("x:나눔수 := 0.","@x <- x + 1/2. x 보여주기."),
            ("x:나눔수 := 0.","x <- x + 1/2. (x > 1)이면 { @}. x 보여주기."),
            ("x:나눔수 := 0.","(x < 9)이면 { x <- x + 1/2. @}. x 보여주기."),
            ("x:나눔수 := 0.","(ㅎ) 차림[1, 2]에 대해 { x <- x + 1/3. @}. x 보여주기."),
            ("x:나눔수 := 0.","ㄱ := x + 1/4. x <- x + 1/2. @ㄱ 보여주기. x 보여주기."),
            ("x := 2147483645.","x <- x + 1. @x 보여주기."),
            ("x := (0 - 2147483646).","x <- x - 1. @x 보여주기."),
            ("x := 2147483649.","@x <- x - 1. x 보여주기."),
        ] {
            let source=|drawn:&str|format!("채비 {{ {setup} }}.\n(매마디)마다 {{ {} }}.",body.replace('@',drawn));
            assert_eq!(shown(&source(shape)),shown(&source("")),"{setup} {body}");
        }
    }

    // A 짝맞춤 whose kinds are written holds an exact 나눔수 like the one written
    // without kinds, and carries it to the next madi.
    #[test]
    fn a_typed_map_holds_an_exact_fraction_across_madis() {
        let hosted=|source:&str|DdnProgram::from_supported_source_profile_with_mode(source,"typed-map.ddn",ParseMode::Strict,SupportedSourceProfile::V1CoreV25);
        for (source, shown) in [
            ("채비 { x:(글, 나눔수)짝맞춤 := (\"가\", 1/2) 짝맞춤. }.\n(매마디)마다 { (x[\"가\"]) 보여주기. }.", "1/2"),
            ("채비 { x := (\"가\", 1/2) 짝맞춤. }.\n(매마디)마다 { (x[\"가\"]) 보여주기. }.", "1/2"),
            ("채비 { x:(글, 바른수)짝맞춤 := (\"가\", 2) 짝맞춤. }.\n(매마디)마다 { (x[\"가\"]) 보여주기. }.", "2"),
        ] {
            let mut defaults=HashMap::new();crate::runtime_surface::seed_bogae_defaults(&mut defaults);
            let mut runner=DdnRunner::new(hosted(source).unwrap(),DEFAULT_UPDATE_NAME);
            let mut world=DetNuri::new();
            let mut last=String::new();
            for tick in 0..3 {
                let output=runner.run_update(world.world(),&empty_input(),&defaults).unwrap_or_else(|error|panic!("{source}\nmadi {tick}: {error}"));
                last=output.display_outputs.last().unwrap().text.clone();
                world.apply_patch(&output.patch,tick as u64,&mut ddonirang_core::signals::VecSignalSink::default());
            }
            assert_eq!(last,shown,"{source}");
        }
        // The kinds still bind: a value of another kind is refused.
        let wrong="채비 { x:(글, 나눔수)짝맞춤 := (\"가\", \"나\") 짝맞춤. }.\nx 보여주기.";
        let refused=hosted(wrong).map_err(|error|error.to_string()).and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).map(|_|()).map_err(|error|error.to_string()));
        assert!(refused.is_err(),"{wrong}");
    }

    #[test]
    fn tensor_fixed_real_mixing_rejections_name_the_conversion() {
        // RD-682: the tensor element 셈수 is the fixed-point profile, not the binary64 default.
        let prefix = "판 := (차림=차림[1,2],원소씨=셈수,모양=(2,)) 텐서로.\nㄴ:셈수 := (2 셈수로).\n";
        for invalid in [
            "ㄱ:셈수 := 판[1].",
            "(판[1] + ㄴ) 보여주기.",
            "(판[1] == ㄴ) 보여주기.",
            "(판[1] + 0.5) 보여주기.",
            "다른판 := (차림=차림[0.1,0.2],원소씨=셈수,모양=(2,)) 텐서로.",
            "다른판 := (차림=차림[ㄴ,ㄴ],원소씨=셈수,모양=(2,)) 텐서로.",
            // The old integer entry of 사인 answers in the same fixed-point 셈수.
            "ㄷ := (1) 사인.\n(ㄷ + ㄴ) 보여주기.",
            "ㄷ := (1) 사인.\n(ㄷ + 0.5) 보여주기.",
            "ㄷ:셈수 := (1) 사인.",
            "ㄷ := 1/3.\nㄷ <- (1) 사인.",
        ] {
            let error = DdnProgram::from_v25_source(&format!("{prefix}{invalid}"),"tensor-real.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()))
                .err().expect(invalid).to_string();
            assert!(error.contains("옛 셈수") && error.contains("`(값) 셈수로`") && error.contains("`1/10`"), "{invalid}: {error}");
        }
        // The ordinary 셈수 advice is unchanged and carries no tensor sentence.
        let error = DdnProgram::from_v25_source("ㄱ:셈수 := 0.5.\nㄱ 보여주기.","real.ddn")
            .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()))
            .err().expect("ordinary").to_string();
        assert!(error.contains("(값 셈수로)를 쓰세요") && !error.contains("옛 셈수"), "{error}");
        // The named conversion works.
        for valid in ["(((판[1]) 셈수로) + ㄴ) 보여주기.", "ㄷ := ((1) 사인) 셈수로.\n(ㄷ + ㄴ) 보여주기."] {
            assert!(DdnProgram::from_v25_source(&format!("{prefix}{valid}"),"tensor-real.ddn")
                .and_then(|program|DdnRunner::new(program,DEFAULT_UPDATE_NAME).run_update(&NuriWorld::new(),&empty_input(),&HashMap::new())).is_ok(), "{valid}");
        }
    }

    #[test]
    fn pure_scalar_snapshot_rhs_whitelist_and_rollback() {
        let skipped = format!("값 := 참 또는 ({}).", vec!["1"; 80].join(" + "));
        let skipped_program = DdnProgram::from_v25_source(&skipped, "skipped.ddn").unwrap();
        let (Stmt::Mutate { value, .. } | Stmt::Definition { value, .. }) = &skipped_program.root_stmts[0] else { panic!("assignment"); };
        assert!(!expression_preserves_local_bindings(value), "deep skipped RHS must use full snapshot");
        for (statement, preserves) in [
            ("값 := 2.", true),
            ("값 := 값 + 1.", true),
            ("값 := 1 / 0.", true),
            ("값 := 참.", true),
            ("값 := 차림[1, 2].", true),
            ("값 := 차림[1, 1 / 0].", true),
            ("값 := 차림[차림[값, 2], 차림[3]].", true),
            ("값 := (첫째:1, 둘째:값).", true),
            ("값 := 차림[(차림[1]) 길이].", false),
            ("값 := (차림[1]) 길이.", false),
        ] {
            // Compile each RHS under an actual typed input owner. The private
            // frame assignment below is a defensive evaluator test, not a
            // claim that statically invalid assignments enter a public VM.
            let rhs=statement.strip_prefix("값 := ").unwrap().strip_suffix('.').unwrap();
            let source = format!("(값:바른수) 계산:바른수:셈씨 := {{ 임시 := {rhs}. 계산 <- 1. }}.");
            let program = DdnProgram::from_v25_source(&source, "snapshot.ddn").unwrap();
            let seed=program.program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed)
                .find(|seed|seed.canonical_name=="계산").expect("declared test callable");
            let Stmt::Definition{id,span,mood,value,..}=&seed.body.as_ref().unwrap().stmts[0] else {panic!("RHS definition");};
            let statement_ast=Stmt::Mutate{id:*id,span:*span,mood:mood.clone(),
                target:Expr::new(*id,*span,ExprKind::Var("값".into())),value:value.clone(),deferred:false,deferred_span:None,keep_on_failure:None,right_arrow:false};
            let stmt=&statement_ast;
            let Stmt::Mutate { value, .. } = stmt else { panic!("assignment: {statement}: {stmt:?}"); };
            assert_eq!(expression_preserves_local_bindings(value), preserves);
            let world = NuriWorld::new();
            let defaults = HashMap::new();
            let mut context = EvalContext::new(&program, &world, &defaults, None,
                InputState::new(0, 0), 0, 0, None);
            context.current_seed_name = Some("계산".into());
            context.active_callable_name = Some("계산".into());
            assert!(context.owns_pure_local_bindings());
            let initial=make_big_int_pack_from_bigint(&BigInt::from(1));
            context.declare_binding_type("값", &inferred_binding_type(&initial));
            let mut locals = ValueBindings::from([
                ("값".into(), initial),
                ("판".into(), Value::List(vec![Value::List(vec![Value::Fixed64(Fixed64::ZERO); 10]); 20])),
            ]);
            let full = context.capture_frame_snapshot(&locals);
            let sparse = context.capture_frame_snapshot_with_locals(&locals, false);
            assert!(full.locals.is_some());
            assert!(sparse.locals.is_none());
            let before = format!("{:?}", locals);
            let evaluated = context.eval_expr(&mut locals, value);
            if preserves {
                assert_eq!(format!("{:?}", locals), before, "RHS must not write locals");
                context.restore_frame_snapshot(&mut locals, &sparse);
                assert_eq!(format!("{:?}", locals), before);
            }
            context.restore_frame_snapshot(&mut locals, &full);
            assert_eq!(format!("{:?}", locals), before);
            if statement == "값 := 1 / 0." { assert!(evaluated.is_err()); }
            let result = context.eval_stmt(&mut locals, stmt);
            if !matches!(statement, "값 := 2." | "값 := 값 + 1."
                | "값 := (차림[1]) 길이.") {
                assert!(result.is_err(), "failure must not publish: {statement}");
                assert_eq!(format!("{:?}", locals), before);
            } else {
                assert!(result.is_ok(), "expected successful assignment: {statement}");
            }
        }
    }

    #[test]
    fn local_snapshot_proof_is_bounded_and_checks_every_container_child() {
        for (source, expected) in [
            ("값 := 차림[1, 차림[2, 3]].".to_string(), true),
            ("값 := 차림[1, (차림[2]) 길이].".to_string(), false),
            ("값 := (첫째:1, 둘째:((차림[2]) 길이)).".to_string(), false),
            (format!("값 := 차림[{}].", vec!["1"; 129].join(",")), false),
        ] {
            let program = DdnProgram::from_v25_source(&source, "snapshot-container.ddn").unwrap();
            let (Stmt::Mutate { value, .. } | Stmt::Definition { value, .. }) = &program.root_stmts[0] else { panic!("assignment"); };
            assert_eq!(expression_preserves_local_bindings(value), expected, "{source}");
            // A field lookup itself cannot mutate, but must not hide an
            // effectful/deep base expression from the bounded proof.
            let lookup = Expr::new(value.id, value.span, ExprKind::FieldAccess {
                target: Box::new(value.clone()), field: "첫째".into(), field_span: value.span,
            });
            assert_eq!(expression_preserves_local_bindings(&lookup), expected, "field: {source}");
        }
    }

    #[test]
    fn body_snapshot_proof_keeps_calls_indexed_writes_and_compound_statements() {
        for (source, expected) in [
            ("값 := 차림[1,2].", true),
            ("값 := (첫째:1,둘째:2).", true),
            ("값 := 1 / 0.", true), // ordinary Err; never a successful abort
            ("값 := (차림[1,2]) 길이.", false),
            ("값[0] <- 1.", false),
            ("(참)이면 { 값 := 1. }.", false),
            ("(값 > 0)이면 { 값 <- 값 + 1. }.", true),
            ("(값 > 0)이면 { 값 <- 값 + 1. } 아니면 { 값 <- 0. }.", true),
            ("(참)이면 { 값 <- 1. } 아니면 { 값[0] <- 0. }.", false),
            ("(참)이면 { 값 <- 1. } 아니면 { 값 <- (차림[1,2]) 길이. }.", false),
            ("(참)이면 { 값[0] <- 1. }.", false),
            ("(참)이면 { 값 <- (차림[1,2]) 길이. }.", false),
            ("(참)이면 { 값 <- 1. 값 <- 2. }.", false),
            ("(참)이면 { (참)이면 { 값 <- 1. }. }.", false),
            ("{ 참 }인 동안 { 멈추기. }.", false),
            ("값 보여주기.", true),
            ("(차림[1,2]) 길이 보여주기.", false),
        ] {
            let program=DdnProgram::from_v25_source(source,"body-snapshot.ddn").unwrap();
            assert_eq!(statement_cannot_abort(&program.root_stmts[0]),expected,"{source}");
        }
        let source=format!("값 := 차림[{}].",vec!["1";129].join(","));
        let program=DdnProgram::from_v25_source(&source,"body-snapshot-bound.ddn").unwrap();
        assert!(!statement_cannot_abort(&program.root_stmts[0]));
    }

    #[test]
    fn source_span_cache_preserves_unicode_crlf_and_invalid_offsets() {
        let source = "// 위치 🧪\r\n1 보여주기.\r\n";
        let program = DdnProgram::from_v25_source(source, "위치.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let context = EvalContext::new(&program, &world, &defaults, None,
            InputState::new(0, 0), 0, 0, None);
        // Include non-character-boundary byte offsets: preserve the old
        // projection exactly rather than silently changing its convention.
        for start in 0..=source.len() {
            let end = source.len();
            let (start_line, start_col) = position_to_line_col(source, start);
            let (end_line, end_col) = position_to_line_col(source, end);
            let expected = Some(SourceSpan {
                file: program.program.origin.file_path.clone(),
                start_line, start_col: Some(start_col),
                end_line, end_col: Some(end_col),
            });
            let span = ddonirang_lang::Span { start, end };
            assert_eq!(context.source_span_from_span(&span), expected);
            assert_eq!(context.source_span_from_span(&span), expected);
        }
        assert_eq!(context.source_span_cache.borrow().len(), source.len() + 1);
        for span in [
            ddonirang_lang::Span { start: source.len() + 1, end: 0 },
            ddonirang_lang::Span { start: 0, end: source.len() + 1 },
        ] {
            assert_eq!(context.source_span_from_span(&span), None);
        }
        assert_eq!(context.source_span_cache.borrow().len(), source.len() + 1);
        let empty = DdnProgram::from_v25_source("", "empty.ddn").unwrap();
        let empty_context = EvalContext::new(&empty, &world, &defaults, None,
            InputState::new(0, 0), 0, 0, None);
        assert_eq!(empty_context.source_span_from_span(&ddonirang_lang::Span { start: 0, end: 0 }), None);
        assert!(empty_context.source_span_cache.borrow().is_empty());
    }

    #[test]
    fn wo09_formula_number_reentry_preserves_exact_signed_raw() {
        for raw in [i64::MIN, -1, 0, 1, 1i64 << 25, i64::MAX] {
            let value = Fixed64::from_raw_i64(raw);
            let text = format_formula_expr(&FormulaExpr::Number(
                ddonirang_core::UnitValue { value, dim: ddonirang_core::UnitDim::NONE }), 0);
            assert_eq!(Fixed64::parse_decimal_exact(&text).unwrap().raw_i64(), raw);
            let fields = BTreeMap::from([("값".to_string(), Value::Fixed64(value))]);
            assert_eq!(endpoint_boundary_value_number(&fields).unwrap().formula_text, text);
        }
    }

    #[test]
    fn wo09_exact_value_canon_keeps_adjacent_keys_and_signed_units() {
        let a = Value::Fixed64(Fixed64::from_raw_i64(-1));
        let b = Value::Fixed64(Fixed64::ZERO);
        assert_ne!(value_canon(&a), value_canon(&b));
        assert_eq!(value_canon(&a), "-0.00000000023283064365386962890625");
        assert_eq!(value_canon(&Value::Fixed64(Fixed64::from_raw_i64(-(1i64 << 31)))), "-0.5");
        let unit = Value::Unit(ddonirang_core::UnitValue::new(
            Fixed64::from_raw_i64(-1), ddonirang_core::Unit::Second));
        assert_eq!(value_canon(&Value::List(vec![a, unit])),
            "차림[-0.00000000023283064365386962890625, -0.00000000023283064365386962890625@s]");
    }

    #[test]
    fn wo09_value_bindings_snapshot_replace_remove_restore_matches_deep_map() {
        let mut original = HashMap::from([
            ("output_log".to_string(), Value::List(vec![Value::String("prefix".into())])),
            ("값".to_string(), Value::Fixed64(Fixed64::from_i64(1))),
        ]);
        let mut shared = ValueBindings::from(original.clone());
        let old_deep = original.clone();
        let old_shared = shared.clone();
        assert!(Arc::ptr_eq(shared.0.get("output_log").unwrap(), old_shared.0.get("output_log").unwrap()));
        let mut old_list = match &mut original.remove("output_log").unwrap() {
            Value::List(items) => std::mem::take(items), _ => panic!("list"),
        };
        let mut new_list = match &mut shared.remove("output_log").unwrap() {
            Value::List(items) => std::mem::take(items), _ => panic!("list"),
        };
        old_list.push(Value::String("next".into()));
        new_list.push(Value::String("next".into()));
        original.insert("output_log".into(), Value::List(old_list));
        shared.insert("output_log".into(), Value::List(new_list));
        let previous = original.insert("값".into(), Value::Fixed64(Fixed64::from_i64(2)));
        let shared_previous = shared.replace("값".into(), Value::Fixed64(Fixed64::from_i64(2)));
        assert_eq!(previous, shared_previous);
        let canonical = |values: &HashMap<String, Value>| values.iter().map(|(key, value)|
            (key.clone(), resource_value_from_value(value).unwrap())).collect::<BTreeMap<_, _>>();
        assert_eq!(canonical(&original), canonical(&shared.clone().into_owned()));
        assert_eq!(canonical(&old_deep), canonical(&old_shared.clone().into_owned()));
        original = old_deep;
        shared = old_shared;
        assert_eq!(canonical(&original), canonical(&shared.into_owned()));
    }

    // Same-control-flow replay only: both contexts use shared bindings/PatchLog.
    // Separate deep-storage tests and the official baseline cover old bytes.
    fn wo09_output_snapshot_replay_body(
        ctx: &mut EvalContext<'_>,
        locals: &mut ValueBindings,
        body: &Body,
    ) -> Result<FlowControl, EvalError> {
        if ctx.aborted { return Ok(FlowControl::Continue); }
        for stmt in &body.stmts {
            if ctx.aborted { return Ok(FlowControl::Continue); }
            let _registry_key = stmt_registry_key(stmt);
            ctx.work_cost.borrow_mut().charge_dispatch()?;
            let snapshot = ctx.capture_frame_snapshot(locals);
            match ctx.eval_stmt(locals, stmt)? {
                FlowControl::Continue => {}
                other => return Ok(other),
            }
            if ctx.aborted {
                ctx.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
                return Ok(FlowControl::Continue);
            }
        }
        Ok(FlowControl::Continue)
    }

    fn wo09_output_snapshot_compare(
        program: &DdnProgram,
        body: &Body,
        initial: HashMap<String, Value>,
        counters: crate::work_cost::WorkCostCounters,
    ) -> (HashMap<String, Value>, Vec<PatchOp>, bool, Option<String>) {
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut fast = EvalContext::new(program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let mut legacy = EvalContext::new(program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        for ctx in [&mut fast, &mut legacy] {
            ctx.resources = initial.clone().into();
            *ctx.work_cost.borrow_mut() = WorkCostMeter::from_receipt_parts(
                counters.clone(), StandardResourceLimitsV1::CANDIDATE, false, false,
            );
        }
        let mut fast_locals = ValueBindings::default();
        let mut legacy_locals = ValueBindings::default();
        // This comparator feeds the program root statement list, not a lexical child block.
        let fast_error = fast.eval_body_unscoped(&mut fast_locals, body).err().map(|e| e.message());
        let legacy_error = wo09_output_snapshot_replay_body(&mut legacy, &mut legacy_locals, body)
            .err().map(|e| e.message());
        assert_eq!(fast_error, legacy_error);
        assert_eq!(fast.patch_ops, legacy.patch_ops);
        assert_eq!(fast.aborted, legacy.aborted);
        assert_eq!(fast.guard_rejected, legacy.guard_rejected);
        assert_eq!(fast.input_reads.borrow().clone(), legacy.input_reads.borrow().clone());
        assert_eq!(fast.work_cost.borrow().receipt(), legacy.work_cost.borrow().receipt());
        let convert = |values: &HashMap<String, Value>| values.iter().map(|(key, value)|
            (key.clone(), resource_value_from_value(value).expect("test scalar/list resource"))
        ).collect::<BTreeMap<_, _>>();
        assert_eq!(convert(&fast.resources.clone().into_owned()), convert(&legacy.resources.clone().into_owned()));
        assert_eq!(convert(&fast_locals.clone().into_owned()), convert(&legacy_locals.clone().into_owned()));
        let mut fast_world = DetNuri::new();
        let mut legacy_world = DetNuri::new();
        fast_world.apply_patch(&Patch { ops: fast.patch_ops.clone().into_owned(), ..Patch::default() }, 0,
            &mut ddonirang_core::signals::VecSignalSink::default());
        legacy_world.apply_patch(&Patch { ops: legacy.patch_ops.clone().into_owned(), ..Patch::default() }, 0,
            &mut ddonirang_core::signals::VecSignalSink::default());
        assert_eq!(fast_world.state_hash(), legacy_world.state_hash());
        (fast.resources.into_owned(), fast.patch_ops.into_owned(), fast.guard_rejected, fast_error)
    }

    fn wo09_output_snapshot_body(program: &DdnProgram) -> Body {
        Body { id: 0, span: ddonirang_lang::Span { start: 0, end: 0 },
            stmts: program.root_stmts.clone() }
    }

    #[test]
    fn repeated_name_display_matches_full_statement_snapshots() {
        let program = DdnProgram::from_v25_source(
            "(ㄱ) 1..=64에 대해 { ㄱ 보여주기. }.", "many-lines.ddn",
        ).unwrap();
        let (resources, _, _, error) = wo09_output_snapshot_compare(
            &program, &wo09_output_snapshot_body(&program), HashMap::new(), Default::default(),
        );
        assert!(error.is_none(), "{error:?}");
        let Value::List(log) = &resources["output_log"] else { panic!("output_log"); };
        assert_eq!(log.len(), 64);
    }

    #[test]
    fn wo09_output_snapshot_plain_literals_and_vars_match_replay() {
        let mut program = DdnProgram::from_v25_source(
            r#"값 := 3. 값 보여주기. "표" 보여주기. 1 보여주기. 0.5 보여주기. 참 보여주기. 없음 보여주기."#,
            "wo09-output-snapshot.ddn",
        ).unwrap();
        let Stmt::Show { id, span, mood, expr } = program.root_stmts[2].clone() else {
            panic!("string output");
        };
        program.root_stmts[2] = Stmt::Inspect { id, span, mood, expr };
        let (_, patch, _, error) = wo09_output_snapshot_compare(&program,
            &wo09_output_snapshot_body(&program), HashMap::new(), Default::default());
        assert!(error.is_none());
        assert_eq!(patch.iter().filter(|p| matches!(p,
            PatchOp::SetResourceValue { tag, .. } if tag == "output_log")).count(), 6);
    }

    #[test]
    fn a3_p2_local_derived_unit_rebinding_rejects_another_dimension() {
        // A3-P2: actual V25 source through the shared product parser/runtime.
        let source = "검산:움직씨 := { 면적 := 2@m * 3@m. 면적 <- 1@s. }.\n() 검산하기.";
        let program = DdnProgram::from_v25_source(source, "unit-local.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err().expect("dimension-changing rebinding must fail");
        assert!(error.to_string().contains("씨 불일치") || error.to_string().contains("TYPE_MISMATCH"), "{error}");
    }

    #[test]
    fn a3_p2_local_derived_unit_rebinding_keeps_same_dimension() {
        let source = "검산:움직씨 := { 면적 := 2@m * 3@m. 면적 <- 4@m * 5@m. 면적 보여주기. }.\n() 검산하기.";
        let program = DdnProgram::from_v25_source(source, "unit-local-same.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        assert!(output.display_outputs.iter().any(|row| row.text == "20@m^2"), "{:?}", output.display_outputs);
    }

    #[test]
    fn bare_template_does_not_emit_unfilled_placeholders() {
        let program = DdnProgram::from_v25_source("1 보여주기.", "placeholder.ddn").unwrap();
        let defaults = HashMap::new();
        let world = NuriWorld::new();
        let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let text = DdnProgram::from_v25_source(r#"글무늬{"점수 {점수}"} 보여주기."#, "template.ddn").unwrap();
        let Stmt::Show { expr, .. } = &text.root_stmts[0] else { panic!("show") };
        let ExprKind::Template(template) = &expr.kind else { panic!("template") };
        let error = ctx.append_output_log(Value::Template(template.clone())).unwrap_err();
        assert!(error.to_string().contains("주입 키가 누락되었습니다: 점수"));
        assert!(ctx.display_outputs.is_empty());
        assert!(!ctx.patch_ops.stored("output_log"));
    }

    #[test]
    fn previous_madi_output_is_shared_until_the_commit_boundary() {
        let program = DdnProgram::from_v25_source("1 보여주기.", "output-prefix.ddn").unwrap();
        let defaults = HashMap::new();
        let mut world = NuriWorld::new();
        let mut locals = ValueBindings::default();
        let previous = {
            let mut first = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            first.append_output_log(Value::String("지난 줄".into())).unwrap();
            first.settle_output_log().unwrap();
            first.patch_ops.last_value("output_log").unwrap().clone()
        };
        world.set_resource_value("output_log".into(), previous.clone());
        let mut next = EvalContext::new(&program, &world, &defaults, None, InputState::new(1, 0), 1, 0, None);
        next.append_output_log(Value::String("앞줄".into())).unwrap();
        let saved = next.capture_frame_snapshot(&locals);
        next.append_output_log(Value::String("물릴 줄".into())).unwrap();
        next.restore_frame_snapshot(&mut locals, &saved);
        next.append_output_log(Value::String("뒷줄".into())).unwrap();
        assert!(matches!(next.resources.get("output_log"), Some(Value::List(rows)) if rows.len() == 2));
        assert!(matches!(next.get_resource("output_log"), Some(Value::List(rows)) if rows.len() == 3));
        assert_eq!(next.display_outputs.iter().map(|row| row.structured.line_no).collect::<Vec<_>>(), [2, 3]);
        let (old_log, _) = next.output_log_for_export().unwrap();
        let expected = resource_value_from_value(&old_log).unwrap();
        next.settle_output_log().unwrap();
        assert_eq!(next.patch_ops.last_value("output_log"), Some(&expected));
        assert_eq!(next.resources.get("output_log"), Some(&old_log));
        assert_eq!(world.get_resource_value("output_log"), Some(previous));
        assert!(matches!(next.patch_ops.last_value("output_log"), Some(ResourceValue::List(rows)) if rows.len() == 3));
        let writes = next.patch_ops.iter().filter_map(|op| match op {
            PatchOp::SetResourceValue { tag, value: ResourceValue::List(rows) } if tag == "output_log" => Some(rows.len()),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(writes, [2, 3]);
        assert!(next.patch_ops.output_start.is_none());
    }

    #[test]
    fn a3_p1_output_display_snapshot_rollback_preserves_world_text() {
        let program = DdnProgram::from_v25_source("1 보여주기.", "display-snapshot.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let mut locals = ValueBindings::default();
        ctx.append_output_log(Value::String("19.019999999".into())).unwrap();
        let saved = ctx.capture_frame_snapshot(&locals);
        ctx.append_output_log(Value::Fixed64(Fixed64::parse_decimal_exact("19.02").unwrap())).unwrap();
        assert_eq!(ctx.display_outputs[1].structured.text, "19.02");
        ctx.restore_frame_snapshot(&mut locals, &saved);
        assert_eq!(ctx.display_outputs, saved.display_outputs);
        assert_eq!(ctx.display_outputs.len(), 1);
        assert_eq!(ctx.display_outputs[0].structured.text, "19.019999999");
        assert_eq!(ctx.patch_ops, saved.patch_ops);
        assert_eq!(ctx.resources.clone().into_owned(), saved.resources.clone().into_owned());
    }

    #[test]
    fn wo09_output_snapshot_complex_call_abort_keeps_rollback() {
        let mut program = DdnProgram::from_v25_source(
            r#"고장:움직씨 := {
                99 보여주기.
                { 거짓 }인것 바탕으로(물림) 아니면 { 없음. }
            }
            7 보여주기. 1 보여주기. 8 보여주기."#,
            "wo09-output-call-abort.ddn",
        ).unwrap();
        let callable = program.functions.values().find(|seed| seed.body.as_ref()
            .is_some_and(|body| body.stmts.iter().any(|stmt| matches!(stmt, Stmt::Contract { .. }))))
            .expect("parsed aborting callable must be registered").canonical_name.clone();
        let Stmt::Show { expr, .. } = &mut program.root_stmts[1] else { panic!("call output"); };
        // Existing normalized Call AST; no test-only source lowering/frontdoor.
        expr.kind = ExprKind::Call { func: callable, args: Vec::new() };
        let (resources, patch, _, error) = wo09_output_snapshot_compare(&program,
            &wo09_output_snapshot_body(&program), HashMap::new(), Default::default());
        assert!(error.is_none(), "complex call error: {error:?}");
        let Value::List(log) = resources.get("output_log").unwrap() else { panic!("prior output"); };
        assert_eq!(log.len(), 1, "aborted callable must not publish its output or following output");
        assert!(matches!(patch.first(), Some(PatchOp::SetResourceValue { tag, .. }) if tag == "output_log"));
        assert!(matches!(patch.last(), Some(PatchOp::EmitSignal { signal: Signal::Diag { event }, .. })
            if event.rule_id == "L0-CONTRACT-01" && event.mode.as_deref() == Some("물림")));
    }

    #[test]
    fn wo09_output_snapshot_guard_failure_keeps_prefix_clear() {
        let mut program = DdnProgram::from_v25_source("7 보여주기. 8 보여주기.", "wo09-output-guard.ddn").unwrap();
        let mut body = wo09_output_snapshot_body(&program);
        let span = ddonirang_lang::Span { start: 0, end: 0 };
        body.stmts[1] = Stmt::Guard {
            id: 900, span, mood: ddonirang_lang::Mood::Declarative,
            condition: Expr::new(901, span, ExprKind::Literal(Literal::Bool(true))),
            body: Body { id: 902, span, stmts: Vec::new() },
        };
        program.root_stmts = body.stmts.clone();
        let (_, patch, rejected, error) = wo09_output_snapshot_compare(&program, &body,
            HashMap::new(), Default::default());
        assert!(error.is_none());
        assert!(rejected);
        assert!(!patch.iter().any(|p| matches!(p, PatchOp::SetResourceValue { tag, .. } if tag == "output_log")));
        assert!(patch.iter().any(|p| matches!(p, PatchOp::GuardViolation { .. })));
    }

    #[test]
    fn wo09_output_snapshot_meter_overflow_matches_replay_error() {
        let program = DdnProgram::from_v25_source("1 보여주기.", "wo09-output-meter.ddn").unwrap();
        let counters = crate::work_cost::WorkCostCounters {
            work_cost: u64::MAX - 1, ..Default::default()
        };
        let (_, patch, _, error) = wo09_output_snapshot_compare(&program,
            &wo09_output_snapshot_body(&program), HashMap::new(), counters);
        assert!(error.unwrap().contains("E_WORK_COST_OVERFLOW_CANDIDATE"));
        assert!(patch.is_empty());
    }

    #[test]
    fn wo09_output_snapshot_var_keeps_input_read_tracking() {
        let program = DdnProgram::from_v25_source("입력키 보여주기.", "wo09-output-input.ddn").unwrap();
        let initial = HashMap::from([("입력키".to_string(), Value::String("ArrowLeft".to_string()))]);
        wo09_output_snapshot_compare(&program, &wo09_output_snapshot_body(&program), initial,
            Default::default());
        let mut runner = DdnRunner::new(program, "매마디");
        let mut input = empty_input();
        input.last_key_name = "ArrowLeft".to_string();
        let output = runner.run_update(&NuriWorld::new(), &input, &HashMap::new()).unwrap();
        assert!(output.input_reads.contains("last_key_name"));
    }


    fn wo09_patch_bytes(ops: Vec<PatchOp>) -> Vec<u8> {
        ddonirang_core::canonical_patch_ops_text(&Patch { ops, ..Patch::default() }).into_bytes()
    }

    #[test]
    fn wo09_patch_log_snapshot_append_restore_matches_deep_vec_bytes() {
        let mut old = Vec::new();
        let mut log = PatchLog::default();
        for value in 0..4 {
            let op = PatchOp::SetResourceValue {
                tag: "output_log".to_string(),
                value: ResourceValue::List(vec![ResourceValue::String("가".repeat(1000)); value + 1]),
            };
            old.push(op.clone());
            log.push(op);
        }
        let deep_snapshot = old.clone();
        let snapshot = log.clone();
        assert!(Arc::ptr_eq(&log.last[0], &snapshot.last[0]), "snapshot must share immutable payload");
        let op = PatchOp::SetResourceFixed64 { tag: "x".to_string(), value: Fixed64::ONE };
        old.push(op.clone()); log.push(op);
        assert_eq!(wo09_patch_bytes(log.clone().into_owned()), wo09_patch_bytes(old.clone()));
        old.clear(); log.clear();
        assert!(log.is_empty());
        old = deep_snapshot; log = snapshot;
        assert_eq!(wo09_patch_bytes(log.into_owned()), wo09_patch_bytes(old));
    }

    #[test]
    fn wo09_patch_log_guard_clear_then_snapshot_restore_retains_prefix() {
        let program = DdnProgram::from_v25_source("7 보여주기.", "wo09-patch-guard.ddn").unwrap();
        let world = NuriWorld::new(); let defaults = HashMap::new();
        let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let mut locals = ValueBindings::default();
        ctx.eval_body(&mut locals, &wo09_output_snapshot_body(&program)).unwrap();
        let deep_prefix = ctx.patch_ops.clone().into_owned();
        let snapshot = ctx.capture_frame_snapshot(&locals);
        let span = ddonirang_lang::Span { start: 0, end: 0 };
        let guard = Stmt::Guard { id: 900, span, mood: ddonirang_lang::Mood::Declarative,
            condition: Expr::new(901, span, ExprKind::Literal(Literal::Bool(true))),
            body: Body { id: 902, span, stmts: Vec::new() } };
        ctx.eval_stmt(&mut locals, &guard).unwrap();
        assert!(ctx.guard_rejected);
        assert!(ctx.patch_ops.iter().all(|op| !matches!(op, PatchOp::SetResourceValue { tag, .. } if tag == "output_log")));
        ctx.restore_frame_snapshot(&mut locals, &snapshot);
        assert!(!ctx.guard_rejected);
        assert_eq!(wo09_patch_bytes(ctx.patch_ops.into_owned()), wo09_patch_bytes(deep_prefix));
    }

    #[test]
    fn wo09_patch_log_child_success_and_failure_keep_parent_prefix_isolated() {
        for (body, fails) in [
            ("입력키 보여주기. 값 <- 3.", false),
            ("입력키 보여주기. 값 <- 3. { 거짓 }인것 바탕으로(물림) 아니면 { 없음. }", true),
        ] {
            let source = format!("채비 {{ 값 := 0. }}. 조치:움직씨 := {{ {body} }} 7 보여주기.");
            let program = DdnProgram::from_v25_source(&source, "wo09-patch-child.ddn").unwrap();
            let seed = program.functions.values().find(|seed| seed.body.as_ref()
                .is_some_and(|body| body.stmts.iter().any(|stmt| matches!(stmt, Stmt::Mutate { .. }))))
                .expect("parsed action");
            let world = NuriWorld::new(); let defaults = HashMap::new();
            let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            ctx.resources.insert("입력키".to_string(), Value::String("ArrowLeft".to_string()));
            let mut locals = ValueBindings::default();
            ctx.eval_body(&mut locals, &wo09_output_snapshot_body(&program)).unwrap();
            let prefix = ctx.patch_ops.clone();
            let old_bytes = wo09_patch_bytes(prefix.clone().into_owned());
            let before_cost = ctx.work_cost.borrow().receipt();
            let result = ctx.eval_state_machine_transition_action(&seed.canonical_name, &HashMap::new());
            assert_eq!(result.is_err(), fails, "child result: {result:?}");
            assert_eq!(wo09_patch_bytes(prefix.into_owned()), old_bytes, "child cannot mutate captured prefix");
            assert_ne!(ctx.work_cost.borrow().receipt(), before_cost, "child work remains accounted");
            assert!(ctx.input_reads.borrow().contains("last_key_name"), "child input reads remain accounted");
            if fails {
                assert!(result.err().unwrap().message().contains("E_STATE_TRANSITION_ACTION_ABORTED"));
                assert_eq!(wo09_patch_bytes(ctx.patch_ops.into_owned()), old_bytes);
                assert!(!ctx.resources.contains_key("값"));
            } else {
                assert!(ctx.resources.contains_key("값"));
                assert!(ctx.patch_ops.len() > 1);
                assert!(matches!(ctx.patch_ops.iter().next(), Some(PatchOp::SetResourceValue { tag, .. }) if tag == "output_log"));
            }
        }
    }

    static AGE_TARGET_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct AgeTargetTestGuard {
        _lock: MutexGuard<'static, ()>,
        previous: AgeTarget,
    }

    impl AgeTargetTestGuard {
        fn new(age: AgeTarget) -> Self {
            let lock = AGE_TARGET_TEST_LOCK
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let previous = default_age_target();
            set_default_age_target(age);
            Self {
                _lock: lock,
                previous,
            }
        }
    }

    impl Drop for AgeTargetTestGuard {
        fn drop(&mut self) {
            set_default_age_target(self.previous);
        }
    }

    struct FactorizationTestOverrideGuard {
        previous_iters: usize,
        previous_trial_limit: u64,
    }

    impl FactorizationTestOverrideGuard {
        fn new(iter_limit: usize, trial_limit: u64) -> Self {
            Self {
                previous_iters: swap_factor_pollard_max_iters_for_test(iter_limit),
                previous_trial_limit: swap_factor_trial_fallback_limit_for_test(trial_limit),
            }
        }
    }

    impl Drop for FactorizationTestOverrideGuard {
        fn drop(&mut self) {
            swap_factor_pollard_max_iters_for_test(self.previous_iters);
            swap_factor_trial_fallback_limit_for_test(self.previous_trial_limit);
        }
    }

    fn empty_input() -> InputSnapshot {
        InputSnapshot {
            tick_id: 0,
            dt: Fixed64::from_i64(1),
            keys_pressed: 0,
            last_key_name: String::new(),
            pointer_x_i32: 0,
            pointer_y_i32: 0,
            ai_injections: Vec::new(),
            net_events: Vec::new(),
            frame_source: ddonirang_core::InputSource::Person,
            rng_seed: 0,
        }
    }

    #[test]
    fn i1_input_reads_follow_execution_not_source_presence() {
        for (source, read) in [
            ("1 보여주기.", false),
            ("입력키 보여주기.", true),
            ("검사값 := 거짓 그리고 (입력키 == \"ArrowLeft\"). 검사값 보여주기.", false),
            ("검사값 := 참 그리고 (입력키 == \"ArrowLeft\"). 검사값 보여주기.", true),
        ] {
            let program = DdnProgram::from_v25_source(source, "i1-input.ddn").unwrap();
            let mut runner = DdnRunner::new(program, "매마디");
            let mut input = empty_input();
            input.last_key_name = "ArrowLeft".into();
            let output = runner.run_update(&NuriWorld::new(), &input, &HashMap::new()).unwrap();
            assert_eq!(output.input_reads.contains("last_key_name"), read, "{source}");
            assert_eq!(crate::input_receipt::validate_tape_v1_reads(&output.input_reads).is_err(), read);
        }
    }

    #[test]
    fn i1_builtin_resource_access_tracks_input_read() {
        let program = DdnProgram::from_v25_source("1 보여주기.", "i1.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None,
            InputState::new(0, 0), 0, 0, None);
        context.resources.insert("입력키".into(), Value::String("ArrowLeft".into()));
        // 내장 보개 값 해소의 내부 자원 읽기. 새 테스트 전용 접근 경로를 만들지 않는다.
        let value = context.parse_bogae_value_token(&mut ValueBindings::default(), "입력키");
        assert!(matches!(value, Some(Value::String(ref value)) if value == "ArrowLeft"));
        assert!(crate::input_receipt::validate_tape_v1_reads(&context.input_reads.borrow()).is_err());
    }

    #[test]
    fn d9_explicit_entry_sees_initial_values_and_does_not_repeat_on_finish() {
        let program = DdnProgram::from_v25_source(
            "채비 { 중력:나눔수 := 9.8. }. 실행:움직씨 := { 중력 보여주기. }", "entry.ddn",
        ).unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        assert!(runner.configure_project_entry("없는시작").is_err());
        runner.configure_project_entry("실행").unwrap();
        let world = DetNuri::new();
        let output = runner.run_update(world.world(), &empty_input(), &HashMap::new()).unwrap();
        assert!(output.resources.contains_key("중력"));
        let finish = runner.run_finish(world.world(), &empty_input(), &HashMap::new()).unwrap();
        assert!(finish.patch.ops.is_empty());
        assert!(!finish.resources.contains_key("중력"));
    }

    fn answers_over_ticks(source: &str, name: &str) -> Vec<RuntimeValue> {
        let program = DdnProgram::from_v25_source(source, "ticks.ddn").expect(source);
        let mut runner = DdnRunner::new(program, "매마디");
        let mut world = DetNuri::new();
        (0..4).map(|tick_id| {
            let mut input = empty_input(); input.tick_id = tick_id;
            let output = runner.run_update(world.world(), &input, &HashMap::new()).expect(source);
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
            output.resources[name].clone()
        }).collect()
    }

    // A fraction written in a 에 따라 branch or a (N마디)마다 body is stored like one
    // written in an 이면 branch or a (매마디)마다 body.
    #[test]
    fn a_fraction_written_in_a_sum_branch_or_an_interval_hook_is_stored() {
        let sum = "고:고름씨 := { $빔. $수(ㅎ:바른수). }.\n";
        let plain = |body: &str| format!("{sum}채비 {{ ㄴ:나눔수 := 0. }}.\n(매마디)마다 {{ (1 == 1)이면 {{ {body} }}. }}.");
        let branch = |body: &str| format!("{sum}채비 {{ ㄴ:나눔수 := 0. }}.\n(매마디)마다 {{ 고.$빔 에 따라 {{ 고.$빔이면 {{ {body} }}. 고.$수(ㅎ)이면 {{ }}. }}. }}.");
        let interval = |body: &str| format!("{sum}채비 {{ ㄴ:나눔수 := 0. }}.\n(1마디)마다 {{ {body} }}.");
        for body in ["ㄴ <- 7 / 2.", "ㄴ <- ㄴ + 1/2.", "ㄴ <- 3."] {
            let expected = answers_over_ticks(&plain(body), "ㄴ");
            assert_eq!(answers_over_ticks(&branch(body), "ㄴ"), expected, "{body}");
            assert_eq!(answers_over_ticks(&interval(body), "ㄴ"), expected, "{body}");
        }
    }

    // The bodies of 해보고, 해보고 안되면 and 바탕으로 … 아니면 store a fraction the same way.
    #[test]
    fn a_fraction_written_in_a_try_or_a_contract_body_is_stored() {
        let shrink = "(ㅈ:바른수) 줄임:(바른수,글)맺음:셈씨 := { (ㅈ > 3)이면 { 줄임 <- (바른수,글)맺음.$잘됨(값=ㅈ - 2). } 아니면 { 줄임 <- (바른수,글)맺음.$안됨(까닭=\"작음\"). }. }.\n";
        let around = |open: &str, body: &str| format!("{shrink}채비 {{ ㄴ:나눔수 := 0. }}.\n(매마디)마다 {{ {open} {{ {body} }}. }}.");
        for body in ["ㄴ <- 7 / 2.", "ㄴ <- ㄴ + 1/2."] {
            let expected = answers_over_ticks(&around("(1 == 1)이면", body), "ㄴ");
            for open in ["((ㅈ=9) 줄임) 해보고:", "((ㅈ=1) 줄임) 안되면", "{ 1 == 2 }인것 바탕으로(알림) 아니면"] {
                assert_eq!(answers_over_ticks(&around(open, body), "ㄴ"), expected, "{open} {body}");
            }
        }
    }

    // A required block is one more body: a fraction written inside it is stored
    // like the same write in a branch.
    #[test]
    fn a_fraction_written_in_a_required_block_is_stored() {
        let around = |open: &str, body: &str| format!("채비 {{ ㄴ:나눔수 := 0. }}.\n(매마디)마다 {{ {open} {{ {body} }}. }}.");
        for body in ["ㄴ <- 7 / 2.", "ㄴ <- ㄴ + 1/2."] {
            assert_eq!(answers_over_ticks(&around("꼭", body), "ㄴ"), answers_over_ticks(&around("(1 == 1)이면", body), "ㄴ"), "{body}");
        }
    }

    // The body that answers an alert writes the world like any other 움직씨 body.
    #[test]
    fn v16_a_fraction_written_where_an_alert_is_received_is_stored() {
        let received = |setup: &str, body: &str| format!("채비 {{ {setup} }}.\n(값:바른수, 몫:나눔수) 물소식:알림씨 := {{ 없음. }}.\n\
            다솜:임자 := {{ (받은:물소식) 접수:움직씨 {{물소식을 받으면}} := {{ {body} }}. }}.\n\
            (매마디)마다 {{ (미리)의 ((값=1, 몫=1/3) 물소식) ~> 다솜. }}.");
        let direct = |setup: &str, body: &str| format!("채비 {{ {setup} }}.\n(매마디)마다 {{ {body} }}.");
        for (body, same) in [("ㄴ <- ㄴ + 받은.몫.", "ㄴ <- ㄴ + 1/3."), ("ㄴ <- 7 / 2.", "ㄴ <- 7 / 2."),
            ("(받은.값 == 1)이면 { ㄴ <- ㄴ + 받은.몫. }.", "ㄴ <- ㄴ + 1/3."),
            ("새몫:나눔수 := 받은.몫. ㄴ <- ㄴ + 새몫.", "ㄴ <- ㄴ + 1/3.")] {
            let setup = "ㄴ:나눔수 := 0.";
            assert_eq!(answers_over_ticks(&received(setup, body), "ㄴ"), answers_over_ticks(&direct(setup, same), "ㄴ"), "{body}");
        }
        // An integer that outgrows its first storage is the same kind of write.
        let setup = "ㄴ := 2147483646.";
        assert_eq!(answers_over_ticks(&received(setup, "ㄴ <- ㄴ + 받은.값."), "ㄴ"), answers_over_ticks(&direct(setup, "ㄴ <- ㄴ + 1."), "ㄴ"));
        let setup = "ㄴ := 2147483649.";
        assert_eq!(answers_over_ticks(&received(setup, "ㄴ <- ㄴ - 받은.값. ㄴ <- ㄴ - 0."), "ㄴ"), answers_over_ticks(&direct(setup, "ㄴ <- ㄴ - 1."), "ㄴ"));
        // Sending an alert does not take the stored kind from any other write.
        let send = "(미리)의 ((값=1, 몫=1/3) 물소식) ~> 다솜.";
        let sent = received("ㄴ:나눔수 := 0. ㅅ := 0.", "ㅅ <- ㅅ + 받은.값.").replace(send, &format!("ㄴ <- ㄴ + 1/3. {send}"));
        assert_eq!(answers_over_ticks(&sent, "ㄴ"), answers_over_ticks(&direct("ㄴ:나눔수 := 0.", "ㄴ <- ㄴ + 1/3."), "ㄴ"));
        let nested = received("ㄴ:나눔수 := 0. ㅅ := 0.", "ㅅ <- ㅅ + 받은.값.").replace(send, &format!("(1 == 1)이면 {{ ㄴ <- ㄴ + 1/3. {send} }}."));
        assert_eq!(answers_over_ticks(&nested, "ㄴ"), answers_over_ticks(&direct("ㄴ:나눔수 := 0.", "ㄴ <- ㄴ + 1/3."), "ㄴ"));
        // The alert's own name is not the world's.
        let hidden = received("ㄴ:나눔수 := 0. 받은:나눔수 := 1/2.", "ㄴ <- ㄴ + 받은.몫.");
        assert_eq!(answers_over_ticks(&hidden, "받은"), answers_over_ticks(&direct("받은:나눔수 := 1/2.", "없는일 := 1."), "받은"));
    }

    // An integer moves to another storage when it passes 2^31, and back. What a
    // receiving body writes must leave no older copy behind to be read again.
    #[test]
    fn v16_an_integer_crossing_its_storage_where_an_alert_is_received_keeps_counting() {
        let alert = "(값:바른수) 물소식:알림씨 := { 없음. }.\n";
        let receiver = |name: &str, body: &str| format!("{name}:임자 := {{ (받은:물소식) 접수:움직씨 {{물소식을 받으면}} := {{ {body} }}. }}.\n");
        let send = |name: &str| format!("(미리)의 ((값=1) 물소식) ~> {name}. ");
        for start in ["2147483645", "2147483646", "2147483647", "2147483648", "2147483649", "(0 - 2147483647)", "(0 - 2147483648)", "(0 - 2147483650)", "0"] {
            for (body, same) in [("ㄴ <- ㄴ + 받은.값.", "ㄴ <- ㄴ + 1."), ("ㄴ <- ㄴ - 받은.값.", "ㄴ <- ㄴ - 1."),
                ("ㄴ <- ㄴ + 받은.값. ㄴ <- ㄴ + 받은.값.", "ㄴ <- ㄴ + 1. ㄴ <- ㄴ + 1."),
                ("ㄴ <- ㄴ + 3. ㄴ <- ㄴ - 3. ㄴ <- ㄴ + 받은.값.", "ㄴ <- ㄴ + 1."),
                ("(ㄴ > 2147483647)이면 { ㄴ <- 5. } 아니면 { ㄴ <- 2147483650. }.", "(ㄴ > 2147483647)이면 { ㄴ <- 5. } 아니면 { ㄴ <- 2147483650. }.")] {
                let setup = format!("채비 {{ ㄴ := {start}. }}.\n");
                let direct = answers_over_ticks(&format!("{setup}(매마디)마다 {{ {same} }}."), "ㄴ");
                let once = format!("{setup}{alert}{}(매마디)마다 {{ {}}}.", receiver("다솜", body), send("다솜"));
                assert_eq!(answers_over_ticks(&once, "ㄴ"), direct, "{once}");
                let direct = answers_over_ticks(&format!("{setup}(매마디)마다 {{ {same} {same} }}."), "ㄴ");
                let twice = format!("{setup}{alert}{}(매마디)마다 {{ {}{}}}.", receiver("다솜", body), send("다솜"), send("다솜"));
                assert_eq!(answers_over_ticks(&twice, "ㄴ"), direct, "{twice}");
                let mixed = format!("{setup}{alert}{}(매마디)마다 {{ {same} {}}}.", receiver("다솜", body), send("다솜"));
                assert_eq!(answers_over_ticks(&mixed, "ㄴ"), direct, "{mixed}");
            }
        }
    }

    // A branch value elsewhere in the source does not withdraw the stored kind of
    // an unrelated name.
    #[test]
    fn a_sum_branch_value_leaves_other_names_stored() {
        let with = "고:고름씨 := { $빔. $수(ㅎ:바른수). }.\n채비 { ㄴ:나눔수 := 0. }.\nㅈ := 고.$빔.\n(매마디)마다 { ㄴ <- ㄴ + 1/2. }.";
        let without = "채비 { ㄴ:나눔수 := 0. }.\n(매마디)마다 { ㄴ <- ㄴ + 1/2. }.";
        assert_eq!(answers_over_ticks(with, "ㄴ"), answers_over_ticks(without, "ㄴ"));
    }

    #[test]
    fn the_possessive_particle_reaches_the_only_pin() {
        let define = "(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.\n";
        for truth in ["(3의 두배) == 6", "((-3)의 두배) == (-6)", "((-7)의 절댓값) == 7", "((-7)을 절댓값) == 7", "((7.5)의 반올림) == 8",
            "((차림[4, 5])의 첫번째) == ((차림[4, 5]) 첫번째)", "((차림[4, 5])의 마지막) == ((차림[4, 5]) 마지막)"] {
            let source = format!("{define}채비 {{ 답:참거짓 := 거짓. }}.\n(매마디)마다 {{ 답 <- ({truth}). }}.");
            assert_eq!(answers_over_ticks(&source, "답"), vec![Value::Bool(true); 4], "{source}");
        }
    }

    #[test]
    fn callable_writes_across_integer_storage_boundary() {
        for (start, expected) in [(2147483646, "2147483647"), (2147483647, "2147483648")] {
            let source = format!("채비 {{ 돈 := {start}. }}. 벌기:움직씨 := {{ 돈 <- 돈 + 1. }}. () 벌기하기. 돈 보여주기.");
            let program = DdnProgram::from_supported_source_profile_with_mode(
                &source, "money.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
            ).unwrap();
            let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
            assert_eq!(output.display_outputs.last().unwrap().text, expected);
        }
    }

    #[test]
    fn factor_bit_count_supplies_integer_assignment_and_arithmetic() {
        for (source, expected) in [
            ("f := (12) 곱수. ㄱ := 0. ㄱ <- f.분해비트수. ㄱ 보여주기.", "4"),
            ("f := (12) 곱수. (f.분해비트수 + 1) 보여주기.", "5"),
        ] {
            let program = DdnProgram::from_supported_source_profile_with_mode(
                source, "bits.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
            ).unwrap();
            let output = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
            assert_eq!(output.display_outputs.last().unwrap().text, expected);
        }
    }

    #[test]
    fn an_untyped_pack_stays_a_pack_through_the_saved_world() {
        use ddonirang_core::platform::ResourceValue;
        let pack = Value::Pack([("가로".into(), Value::Bool(true)), ("이름".into(), Value::String("가".into()))].into());
        let nested = Value::List(vec![pack.clone(), Value::Pack([("안".into(), pack.clone())].into())]);
        let set = Value::Set([(map_key_canon(&pack), pack.clone())].into());
        for value in [pack.clone(), nested, set] {
            let saved = resource_value_from_value(&value).unwrap();
            assert_eq!(value_from_resource_value(&saved), value);
            let mut bytes = Vec::new();
            saved.encode_canon(&mut bytes);
            assert_eq!(crate::unit_wire::decode_saved_resource_value(&bytes).unwrap(), saved);
            let json = crate::unit_wire::resource_value_to_detjson(&saved);
            assert_eq!(crate::unit_wire::resource_value_from_detjson(&json).unwrap(), saved);
        }
        // Reading the saved bytes again must order a 모음 by the same text.
        let saved = resource_value_from_value(&pack).unwrap();
        assert_eq!(saved.canon_key(), map_key_canon(&pack));
        assert!(matches!(&saved, ResourceValue::Record { field_types, .. } if field_types.is_empty()));
        // A 짝맞춤 with the same names is still a 짝맞춤.
        let rows = saved.pack_rows().into_owned();
        assert!(matches!(value_from_resource_value(&rows), Value::Map(_)));
    }

    #[test]
    fn a_kept_pack_equals_the_same_pack_on_every_tick() {
        for (pack, other) in [
            ("(가로:1, 세로:2)", "(가로:1, 세로:3)"),
            ("(겉:(가로:1, 세로:2), 이름:\"가\")", "(겉:(가로:1, 세로:3), 이름:\"가\")"),
            ("차림[(가로:1), (가로:2)]", "차림[(가로:1), (가로:3)]"),
            ("(가로:1/3, 세로:2)", "(가로:2/3, 세로:2)"),
            ("(가로:100000000000000000000001)", "(가로:100000000000000000000002)"),
            ("(겉:(가로:1/3), 이름:\"가\")", "(겉:(가로:1/2), 이름:\"가\")"),
            ("차림[(가로:1/3), (가로:2)]", "차림[(가로:1/2), (가로:2)]"),
        ] {
            let source = format!("채비 {{ 물 := {pack}. 답:참거짓 := 거짓. 다른답:참거짓 := 참. }}.\n(매마디)마다 {{ 답 <- (물 == {pack}). 다른답 <- (물 == {other}). }}.");
            assert_eq!(answers_over_ticks(&source, "답"), vec![Value::Bool(true); 4], "{source}");
            assert_eq!(answers_over_ticks(&source, "다른답"), vec![Value::Bool(false); 4], "{source}");
        }
    }

    #[test]
    fn a3_p12_project_entry_keeps_top_level_setup_across_ticks() {
        let program = DdnProgram::from_v25_source(
            "채비 { 진행:바른수 := 0. }. 실행:움직씨 := { (매마디)마다 { 진행 <- 진행 + 1. }. }.",
            "project-setup.ddn",
        ).unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        runner.configure_project_entry("실행").unwrap();
        let mut world = DetNuri::new();
        for tick_id in 0..3 {
            let mut input = empty_input(); input.tick_id = tick_id;
            let output = runner.run_update(world.world(), &input, &HashMap::new()).unwrap();
            assert_eq!(extract_fixed(&output.resources, "진행"), Fixed64::from_i64(tick_id as i64 + 1));
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
        }
    }

    #[test]
    fn a3_p12_project_setup_does_not_invoke_other_tick_or_callable_locals() {
        let program = DdnProgram::from_v25_source(
            "채비 { 진행:바른수 := 0. }. 매마디:움직씨 := { 채비 { 지역값:바른수 := 9. }. 진행 <- 999. }. 채비 { 뒤값:바른수 := 7. }. 실행:움직씨 := { 진행 <- 진행 + 뒤값. }.",
            "project-other-tick.ddn",
        ).unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        runner.configure_project_entry("실행").unwrap();
        let output = runner.run_update(DetNuri::new().world(), &empty_input(), &HashMap::new()).unwrap();
        assert_eq!(extract_fixed(&output.resources, "진행"), Fixed64::from_i64(7));
        assert!(!output.resources.contains_key("지역값"));
    }

    #[test]
    fn wo03_v25_arithmetic_failure_is_not_a_successful_signal() {
        for source in [
            "(1 / 0) 보여주기.",
            "값 := (1 / 0). 값 보여주기.",
            "값 := (1 / 0). 값 보여주기.",
            "(매마디)마다 { (1 / 0) 보여주기. }.",
            "(매마디)마다 { 값 := (1 / 0). 값 보여주기. }.",
            "고장:움직씨 := { (1 / 0) 보여주기. } () 고장.",
        ] {
            let program = DdnProgram::from_v25_source(source, "wo03.ddn").expect(source);
            let mut runner = DdnRunner::new(program, "매마디");
            let result = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new());
            assert!(result.is_err(), "must fail instead of publishing a frame: {source}");
            assert!(result.err().unwrap().contains("0으로 나눌 수 없습니다"), "{source}");
        }
    }

    #[test]
    fn wo02_short_circuit_skips_only_the_unneeded_operand() {
        for (expression, expected) in [
            ("거짓 그리고 ((1 / 0) == 0)", false),
            ("참 또는 ((1 / 0) == 0)", true),
        ] {
            let source = format!("채비 {{ 검사값 := {expression}. }}.");
            let program = DdnProgram::from_v25_source(&source, "wo02.ddn").expect(&source);
            let mut runner = DdnRunner::new(program, "매마디");
            let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect(&source);
            assert!(matches!(output.resources.get("검사값"), Some(RuntimeValue::Bool(v)) if *v == expected), "{source}: {:?}", output.resources);
        }
        for expression in ["참 그리고 ((1 / 0) == 0)", "거짓 또는 ((1 / 0) == 0)"] {
            let source = format!("결과 := {expression}.");
            let program = DdnProgram::from_v25_source(&source, "wo02.ddn").expect(&source);
            let mut runner = DdnRunner::new(program, "매마디");
            assert!(runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).is_err(), "{source}");
        }
    }

    #[test]
    fn wo02_short_circuit_does_not_publish_rhs_effects() {
        let source = "채비 { 검사값 := 참. }. 부작용:움직씨 := { 99 보여주기. } 검사값 <- (거짓 그리고 (() 부작용)).";
        let program = DdnProgram::from_v25_source(source, "wo02.ddn").expect("source");
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect("skip effect");
        assert!(matches!(output.resources.get("검사값"), Some(RuntimeValue::Bool(false))));
        assert!(!output.resources.contains_key("output_log"));
    }

    #[test]
    fn wo02_foreach_type_rejection_restores_outer_binding() {
        let rejected="항목 := \"바깥\". (항목) (1, 2) 차림에 대해 { 항목 <- \"가\". }.";
        assert!(DdnProgram::from_v25_source(rejected,"wo02-static.ddn").is_err(),"authored type conflict must still reject");
        let source = "항목 := \"바깥\". 자료 := 차림[\"안\",\"둘\"]. (항목) 자료에 대해 { 항목 <- \"가\". }.";
        let program = DdnProgram::from_v25_source(source, "wo02.ddn").expect("source");
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let mut locals = ValueBindings::default();
        ctx.eval_stmt(&mut locals, &program.root_stmts[0]).expect("outer binding");
        // Deliberately corrupt only this private evaluator fixture after
        // static admission. Runtime defenses must restore the outer scope,
        // even for an impossible source-level iteration value.
        locals.insert("자료".into(),Value::List(vec![Value::Fixed64(Fixed64::from_i64(1))]));
        let before = ctx.binding_type_scopes.clone();
        let error = ctx.eval_stmt(&mut locals, &program.root_stmts[2]).err().expect("different iteration type");
        assert!(error.to_string().contains("TYPE_MISMATCH"), "{error}");
        assert_eq!(ctx.binding_type_scopes, before);
    }

    #[test]
    fn wo02_internal_call_ast_uses_short_circuit_without_new_surface() {
        for (op, expected) in [("그리고", false), ("또는", true)] {
            let literal = if expected { "참" } else { "거짓" };
            let first = if expected { "거짓" } else { "참" };
            let source = format!("채비 {{ 검사값 := {first}. }}. 검사값 <- {literal} {op} ((1 / 0) == 0).");
            let mut program = DdnProgram::from_v25_source(&source, "wo02.ddn").expect("infix source");
            let mut infix_runner = DdnRunner::new(program.clone(), "매마디");
            infix_runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect("infix run");
            let infix_cost = infix_runner.work_cost_receipt().counters.base_dispatches;
            let Stmt::Mutate { value, .. } = &mut program.root_stmts[0] else { panic!("binding") };
            let ExprKind::Infix { left, right, .. } = value.kind.clone() else { panic!("infix") };
            value.kind = ExprKind::Call {
                func: op.to_string(),
                args: [*left, *right].into_iter().map(|expr| ddonirang_lang::ArgBinding {
                    id: expr.id, span: expr.span, expr, josa: None, resolved_pin: None,
                    binding_reason: ddonirang_lang::BindingReason::Positional,
                }).collect(),
            };
            let mut runner = DdnRunner::new(program, "매마디");
            let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect("internal call short circuit");
            assert!(matches!(output.resources.get("검사값"), Some(RuntimeValue::Bool(v)) if *v == expected));
            // Existing call dispatch has one charge; an infix node does not.
            // No RHS division dispatch or RHS error is observed in either path.
            assert_eq!(runner.work_cost_receipt().counters.base_dispatches, infix_cost + 1);
        }
    }

    #[test]
    fn wo02_inferred_collection_category_does_not_claim_element_type_inference() {
        let source = "값 := (1, 2) 차림. 값 <- (\"가\", \"나\") 차림. 값 보여주기.";
        let program = DdnProgram::from_v25_source(source, "wo02.ddn").expect("source");
        let mut runner = DdnRunner::new(program, "매마디");
        runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect("existing collection-level category");
    }

    #[test]
    fn wo02_inferred_local_and_first_binding_types_are_fixed() {
        for source in ["검산:움직씨 := { 값 := 1. 값 <- \"가\". }", "채비 { 값 := 0. }. 검산:움직씨 := { 값 <- 1. 값 <- \"가\". }"] {
            let program = DdnProgram::from_v25_source(&source, "wo02.ddn").expect(&source);
            let mut runner = DdnRunner::new(program, "검산");
            let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().expect("reject different type");
            assert!(error.to_string().contains("TYPE_MISMATCH"), "{error}");
        }
    }

    #[test]
    fn wo03_list_lookup_is_zero_based_and_preserves_absence() {
        for (index, present) in [(0, true), (1, true), (2, false), (-1, false)] {
            let source = format!("채비 {{ 목록 := (10, 20) 차림. p := ((목록, {index}) 찾기) 있는가. }}.");
            let program = DdnProgram::from_v25_source(&source, "wo03.ddn").expect("parse");
            let output = DdnRunner::new(program, "매마디")
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect("lookup");
            assert!(matches!(output.resources.get("p"), Some(RuntimeValue::Bool(value)) if *value == present));
        }
        for source in [
            "목록 := (10, 20) 차림. (목록, 0.5) 찾기 보여주기.",
            "목록 := (없음, 20) 차림. (목록, 0) 찾기 보여주기.",
        ] {
            let program = DdnProgram::from_v25_source(source, "wo03.ddn").expect("parse");
            assert!(DdnRunner::new(program, "매마디")
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).is_err());
        }
    }

    #[test]
    fn research100_exact_formula_condition_does_not_take_false_equivalence_branch() {
        for formula in ["0.00000000001", "1/(1000000*100000)"] {
            let source = format!("((수식{{{formula}}}, 수식{{0}}) 동치인가)이면 {{ 3 보여주기. }} 아니면 {{ 0 보여주기. }}.");
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                &source, "research100-exact-condition.ddn", Some(1), Some("v1-core-v25"),
            ).expect("exact formula condition");
            assert_eq!(summary["output_log_texts"], serde_json::json!(["0"]));
        }
    }

    #[test]
    fn wo03_text_lookup_never_substitutes_codepoints_or_legacy_substring() {
        let source = "글값 := \"앞e\u{301}👍🏽\". ((글값, 1) 찾기) 보여주기. ((글값, 2) 찾기) 보여주기. (((글값, 3) 찾기) 없는가) 보여주기. (((글값, -1) 찾기) 없는가) 보여주기.";
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "wo03.ddn", Some(1), Some("v1-core-v25"),
        ).expect("exact grapheme or absence");
        assert_eq!(summary["output_log_texts"], serde_json::json!(["e\u{301}", "👍🏽", "참", "참"]));

        for (index, cause) in [("\"나\"", "E_RUNTIME_TEXT_LOOKUP_UNSUPPORTED"), ("0.5", "정수 값이 필요합니다")] {
            let source = format!("((\"가나\", {index}) 찾기) 보여주기.");
            let program = DdnProgram::from_v25_source(&source, "wo03.ddn").expect("parse");
            let error = DdnRunner::new(program, "매마디")
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().expect("invalid index");
            assert!(error.contains(cause), "{error}");
        }
    }

    #[test]
    fn wo02_stored_none_lookup_fails_closed_but_missing_key_remains_absent() {
        for function in ["찾기", "짝맞춤.값"] {
            let source = format!("채비 {{ m := (\"a\", 없음) 짝맞춤. p := ((m, \"a\") {function}) 있는가. }}.");
            let program = DdnProgram::from_v25_source(&source, "wo02.ddn").expect(&source);
            let mut runner = DdnRunner::new(program, "매마디");
            let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().expect("stored None must not become absent");
            assert!(error.to_string().contains("E_RUNTIME_NESTED_OPTIONAL_UNSUPPORTED"), "{error}");
        }
        let source = "채비 { m := (\"a\", 없음) 짝맞춤. p := ((m, \"zz\") 찾기) 있는가. }.";
        let program = DdnProgram::from_v25_source(source, "wo02.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).expect("missing key");
        assert!(matches!(output.resources.get("p"), Some(RuntimeValue::Bool(false))));
    }

    #[test]
    fn v25_definition_then_rebinding_executes_as_distinct_local_operations() {
        let script = crate::self_contained_test_sources::V25_DEFINITION_AND_BINDING;
        let program = DdnProgram::from_v25_source(script, "pc01_runtime.ddn")
            .expect("V25 product runtime parser");
        let mut runner = DdnRunner::new(program, "검산");
        let world = NuriWorld::new();
        let output = runner
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("V25 definition/binding execution");
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("output_log must be list");
        };
        let RuntimeValue::Map(map) = entries.first().expect("output log entry") else {
            panic!("output log entry must be map");
        };
        let text = map
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|entry| match &entry.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("7"));
    }

    #[test]
    fn v25_root_binding_rebinding_executes_without_a_synthetic_callable() {
        let source = "채비 { 값 := 0. }.\n값 <- 값 + 1.\n값 보여주기.\n";
        let program = DdnProgram::from_v25_source(source, "root_binding.ddn")
            .expect("V25 root program parses");
        assert!(program.has_root_program());
        // 채비가 있으면 마디 움직씨 `매마디`와 그 활용 꼴만 생긴다. 그 밖의 부를 것은 없다.
        assert!(program.functions.keys().all(|name| name.starts_with("매마디")), "{:?}", program.functions.keys().collect::<Vec<_>>());

        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("root binding program executes");
        assert_eq!(extract_fixed(&output.resources, "값"), Fixed64::from_i64(1));

        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("root show must publish an output log entry");
        };
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn alpha3_rd136_admits_time_tokens_without_text_or_namespace_heuristics() {
        for source in [
            "글 := \"표준시간.고정마디\".",
            "결과 := () 다른.표준시간.고정마디.",
        ] {
            DdnProgram::from_v25_source(source,"text-time.ddn").expect("no token-level time guard");
        }
        for source in [
            "시간 := (번호=2) 표준시간.고정마디.",
            "시간 := (차이=-1) 표준시간.상대마디.",
        ] {
            DdnProgram::from_v25_source(source, "time.ddn").expect("RD-136 constructors now admitted by Alpha3");
        }
    }

    #[test]
    fn alpha2_primary_relation_accepts_only_a_typed_view() {
        let source = "보기:보기값 := () 표준보기.결과표. 기본:으뜸보개관계값 := (보기=보기) 표준보개.으뜸. 기본 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_primary.ddn")
            .expect("official V25 named-pin source");
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("typed primary constructor");
        let Some(RuntimeValue::List(rows)) = output.resources.get("output_log") else {
            panic!("show must publish a text row");
        };
        let RuntimeValue::Map(row) = &rows[0] else { panic!("output row"); };
        assert!(row.values().any(|entry| matches!((&entry.key, &entry.value),
            (RuntimeValue::String(key), RuntimeValue::String(text))
                if key == "text" && text == "<으뜸보개관계값>")));
        assert!(output.patch.ops.iter().all(|op| !matches!(op,
            PatchOp::SetResourceJson { tag, .. }
            | PatchOp::SetResourceFixed64 { tag, .. }
            | PatchOp::SetResourceValue { tag, .. } if tag == "기본")));

        let program = DdnProgram::from_v25_source(
            "기본 := (보기=\"결과표\") 표준보개.으뜸.", "alpha2_fake_primary.ddn")
            .expect("source parses without a test-only rewrite");
        let mut runner = DdnRunner::new(program, "매마디");
        let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err().expect("plain string rejected");
        assert!(error.to_string().contains("보기값"), "{error}");
    }

    #[test]
    fn alpha2_composition_accepts_typed_flat_relations_without_world_publication() {
        let source = "보기 := () 표준보기.결과표. 기본 := (보기=보기) 표준보개.으뜸. 짜임:보개짜임값 := (관계들=차림[기본]) 표준보개.짜임. 짜임 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_composition.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let Some(RuntimeValue::List(rows)) = output.resources.get("output_log") else { panic!("output row"); };
        let RuntimeValue::Map(row) = &rows[0] else { panic!("output row map"); };
        assert!(row.values().any(|entry| matches!((&entry.key, &entry.value),
            (RuntimeValue::String(key), RuntimeValue::String(text))
                if key == "text" && text == "<보개짜임값>")));
        assert!(output.patch.ops.iter().all(|op| !matches!(op,
            PatchOp::SetResourceJson { tag, .. }
            | PatchOp::SetResourceFixed64 { tag, .. }
            | PatchOp::SetResourceValue { tag, .. } if tag == "짜임")));
    }

    #[test]
    fn alpha2_collection_search_compares_nested_coordinates() {
        let source = "칸들 := 차림[차림[0, 1], 차림[2, 3]]. ((칸들, 차림[2, 3]) 들어있나) 보여주기. ((칸들, 차림[2, 3]) 찾아보기) 보여주기. ((칸들, 차림[3, 2]) 들어있나) 보여주기. ((칸들, 차림[3, 2]) 찾아보기) 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_coordinate_search.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let Some(RuntimeValue::List(rows)) = output.resources.get("output_log") else { panic!("output rows"); };
        assert_eq!(rows.len(), 4);
        for (row, expected) in rows.iter().zip(["참", "1", "거짓", ""]) {
            let RuntimeValue::Map(row) = row else { panic!("output row"); };
            assert!(row.values().any(|entry| matches!((&entry.key, &entry.value),
                (RuntimeValue::String(key), RuntimeValue::String(text)) if key == "text" && text == expected)));
        }
    }

    #[test]
    fn alpha2_collection_search_rejects_nested_resource_equality() {
        let program = DdnProgram::from_v25_source("", "alpha2_search.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let candidate = Value::List(vec![Value::ResourceHandle(ResourceHandle::from_raw(1))]);
        let error = context.eval_collection_search_equality(&candidate, &candidate).unwrap_err().to_string();
        assert!(error.contains("E_VALUE_EQUALITY_UNSUPPORTED"), "{error}");
        assert!(error.contains("왼쪽$[0]"), "{error}");
    }

    #[test]
    fn alpha2_exact_equality_compares_nested_ordered_values() {
        let program = DdnProgram::from_v25_source("", "alpha2_equality.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let runner = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let value = Value::List(vec![Value::List(vec![Value::Bool(true), Value::Bool(false)])]);
        let reversed = Value::List(vec![Value::List(vec![Value::Bool(false), Value::Bool(true)])]);
        assert!(runner.eval_exact_value_equality(&value, &value).unwrap());
        assert!(!runner.eval_exact_value_equality(&value, &reversed).unwrap());
        assert!(!runner.eval_exact_value_equality(&value, &Value::List(vec![])).unwrap());
        for wrap in [0, 1, 2] {
            let fields = BTreeMap::from([("가".to_string(), value.clone())]);
            let wrapped = match wrap {
                0 => Value::Pack(fields),
                1 => Value::Set(fields),
                _ => Value::Map(BTreeMap::from([("가".to_string(), MapEntry {
                    key: Value::String("가".to_string()), value: value.clone(),
                })])),
            };
            assert!(runner.eval_exact_value_equality(&wrapped, &wrapped).unwrap());
        }
    }

    #[test]
    fn alpha2_exact_equality_rejects_unread_later_incomparable_values() {
        let program = DdnProgram::from_v25_source("", "alpha2_equality.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let runner = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let bad = Value::List(vec![Value::Bool(true), Value::List(vec![
            Value::ResourceHandle(ResourceHandle::from_raw(1)),
        ])]);
        let other = Value::List(vec![Value::Bool(false)]);
        for (left, right, operand) in [(&bad, &other, "왼쪽"), (&other, &bad, "오른쪽")] {
            let error = runner.eval_exact_value_equality(left, right).unwrap_err().to_string();
            assert!(error.contains("E_VALUE_EQUALITY_UNSUPPORTED"), "{error}");
            assert!(error.contains(&format!("{operand}$[1][0]")), "{error}");
        }
    }

    #[test]
    fn alpha2_exact_equality_preserves_nested_diagnostic_paths() {
        let program = DdnProgram::from_v25_source("", "alpha2_equality.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let runner = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let bad = Value::ResourceHandle(ResourceHandle::from_raw(1));
        let field = "칸\"이름".to_string();
        let packed = Value::Pack(BTreeMap::from([(field.clone(), bad.clone())]));
        let cases = [
            (Value::List(vec![packed.clone()]), format!("[0][{}]", serde_json::to_string(&field).unwrap())),
            (Value::Set(BTreeMap::from([("가".into(), packed)])), format!("[모음:0][{}]", serde_json::to_string(&field).unwrap())),
            (Value::Map(BTreeMap::from([("가".into(), MapEntry { key: bad.clone(), value: Value::Bool(true) })])), "[짝:0].열쇠".into()),
            (Value::Map(BTreeMap::from([("가".into(), MapEntry { key: Value::String("가".into()), value: bad })])), "[짝:0].값".into()),
        ];
        for (value, path) in cases {
            let error = runner.validate_exact_comparison_value(&value, "오른쪽").unwrap_err().to_string();
            assert_eq!(error, format!("E_VALUE_EQUALITY_UNSUPPORTED: 오른쪽${path}의 값은 기본 동등성 비교를 지원하지 않습니다"));
        }
    }

    #[test]
    fn alpha2_exact_equality_uses_official_source_operators() {
        let source = "판 := 차림[차림[1, 2], 차림[3, 4]]. (판 == 판) 보여주기. (판 != 차림[차림[1, 2], 차림[4, 3]]) 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_equality.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let Some(RuntimeValue::List(rows)) = output.resources.get("output_log") else { panic!("output rows"); };
        assert_eq!(rows.len(), 2);
        for row in rows {
            let RuntimeValue::Map(row) = row else { panic!("output row"); };
            assert!(row.values().any(|entry| matches!((&entry.key, &entry.value),
                (RuntimeValue::String(key), RuntimeValue::String(text)) if key == "text" && text == "참")));
        }
    }

    #[test]
    fn alpha2_scene_elements_append_without_comparison_but_equality_rejects() {
        let prefix = "() 원그림:장면값:셈씨 := { 원 := (중심=차림[0,0],반지름=1) 표준장면.원. 요소들 := 차림[원]. 요소들 <- (요소들,원) 추가. 원그림 <- (요소들=요소들,가로범위=차림[-2,2],세로범위=차림[-2,2]) 표준장면.평면. }. 장면 := () 원그림.";
        let program = DdnProgram::from_v25_source(prefix, "scene_append.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let program = DdnProgram::from_v25_source(&format!("{prefix}(장면 == 장면) 보여주기."), "scene_equality.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().expect("scene equality rejected");
        assert!(error.to_string().contains("E_SCENE_OPERATION_UNSUPPORTED"));
    }

    #[test]
    fn a3_rd136_timed_view_cannot_bypass_scene_comparison_guard() {
        let source = "원 := (중심=차림[0,0],반지름=1) 표준장면.원. 장면 := (요소들=차림[원],가로범위=차림[-2,2],세로범위=차림[-2,2]) 표준장면.평면. 보기 := (장면=장면,시간=() 표준시간.공통) 표준보기.장면. (보기 == 보기) 보여주기.";
        let program=DdnProgram::from_v25_source(source,"timed-scene-guard.ddn").unwrap();
        let mut runner=DdnRunner::new(program,"매마디");
        let error=runner.run_update(&NuriWorld::new(),&empty_input(),&HashMap::new()).err().expect("timed scene must still reject comparison");
        assert!(error.to_string().contains("E_SCENE_OPERATION_UNSUPPORTED"),"{error}");
    }

    #[test]
    fn alpha2_nested_selection_rebuilds_only_the_named_root() {
        let source = "판 := 차림[차림[0, 0], 차림[0, 0]]. 이전 := 판. 행 := 1. 열 := 0. 판[행][열] <- 7. (이전[1][0]) 보여주기. (판[1][0]) 보여주기. (판[0][0]) 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_nested_write.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let Some(RuntimeValue::List(rows)) = output.resources.get("output_log") else { panic!("output rows"); };
        assert_eq!(rows.len(), 3);
        for (row, expected) in rows.iter().zip(["0", "7", "0"]) {
            let RuntimeValue::Map(row) = row else { panic!("output row map"); };
            assert!(row.values().any(|entry| matches!((&entry.key, &entry.value),
                (RuntimeValue::String(key), RuntimeValue::String(text)) if key == "text" && text == expected)));
        }
    }

    #[test]
    fn j1_sum_declaration_keeps_its_profile_during_temporary_registration() {
        let source = r#"#!日本語
매마디:手続き := {
    선택:選択型 := { $예. }.
    선택.$예 に応じて { 선택.$예なら { 7 表示. }. }.
}.
"#;
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "j1-sum-registration.ddn", Some(1), Some("v1-core-v25-ja-base-r1"),
        ).unwrap();
        assert_eq!(summary["output_log_texts"], serde_json::json!(["7"]));
        let old_source = source.replace("選択型", "選別種");
        let err = crate::runtime_surface::run_summary_from_supported_source_profile(
            &old_source, "j1-sum-registration.ddn", Some(1), Some("v1-core-v25-ja-base-r1"),
        ).unwrap_err();
        assert!(err.contains("E_J1_RETIRED_TERM") && err.contains("選択型"), "{err}");
    }

    #[test]
    fn vc13_sum_original_negative_frontdoor_contracts(){
        for (name,source,code) in [("vc08_duplicate.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $예. }.
}
"#,"E_SUM"),
("vc08_unknown.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$미지.
}
"#,"E_SUM_BRANCH_UNKNOWN"),
("vc08_match_duplicate.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$예. 값에 따라 { 선택.$예이면 { }. 선택.$예이면 { }. 아니면 { }. }.
}
"#,"E_SUM_MATCH_BRANCH_DUPLICATE"),
("vc08_nonexhaustive.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$예. 값에 따라 { 선택.$예이면 { }. }.
}
"#,"E_SUM_MATCH_EXHAUSTIVE_REQUIRED"),
("vc08_duplicate_default.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$예. 값에 따라 { 선택.$예이면 { }. 아니면 { }. 아니면 { }. }.
}
"#,"E_SUM_MATCH"),
("vc08_nontrailing.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$예. 값에 따라 { 아니면 { }. 선택.$예이면 { }. }.
}
"#,"E_SUM_MATCH"),
("vc08_nonsum.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 3. 값에 따라 { 선택.$예이면 { }. 아니면 { }. }.
}
"#,"E_SUM_MATCH_SUBJECT_TYPE"),
("vc08_crossowner.ddn",r#"매마디:움직씨 := {
첫째:고름씨 := { $예. }. 둘째:고름씨 := { $예. }. 값 := 첫째.$예. 값에 따라 { 둘째.$예이면 { "금지" 보여주기. }. 아니면 { "금지" 보여주기. }. }.
}
"#,"E_SUM_MATCH_OWNER_MISMATCH"),
("vc08_payload_type.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$수(값="글").
}
"#,"E_RUNTIME_TYPE_MISMATCH"),
("vc08_bare.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := $예.
}
"#,"E_SUM_BRANCH_OWNER_REQUIRED"),
("vc08_split.ddn",r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$ 예.
}
"#,"$")]{
            let error=crate::runtime_surface::run_summary_from_supported_source_profile(source,name,Some(1),Some("v1-core-v25")).err().expect("original invalid owned category must reject without a summary");
            assert!(error.to_string().contains(code),"{name}: expected {code}: {error}");
        }
    }

    #[test]
    fn vc13_sum_payload_and_match_failures_preserve_the_world(){
        let source=r#"매마디:움직씨 := {
선택:고름씨 := { $수(받은값:바른수). }.
진행 := 1. "게시 금지" 보여주기.
값 := 선택.$수(받은값=3).
값에 따라 { 선택.$수(받은값)이면 { 목록 := 차림[1]. 위치 := 2. (목록[위치]) 보여주기. }. }.
}"#;
        let program=DdnProgram::from_v25_source(source,"sum-atomic.ddn").unwrap();
        let mut runner=DdnRunner::new(program,DEFAULT_UPDATE_NAME);
        let world=NuriWorld::new();let before=format!("{world:?}");
        let error=runner.run_update(&world,&empty_input(),&HashMap::new()).err().expect("late match failure must return no successful update");
        assert!(error.contains("CHARIM_INDEX_OUT_OF_RANGE"),"{error:?}");
        assert_eq!(format!("{world:?}"),before);
        assert!(crate::runtime_surface::run_summary_from_supported_source_profile(source,"sum-atomic.ddn",Some(1),Some("v1-core-v25")).is_err());
    }

    #[test]
    fn vc13_sum_is_not_product_or_numeric_selection(){
        // RD-348/357: OwnedBranchIdentity is not a field or ordinal slot.
        for access in ["값.값", "값[0]"] {
            let source=format!("매마디:움직씨 := {{ 선택:고름씨 := {{ $수(값:수). }}. 값 <- 선택.$수(값=3). ({access}) 보여주기. }}");
            assert!(crate::runtime_surface::run_summary_from_supported_source_profile(&source,"sum-role.ddn",Some(1),Some("v1-core-v25")).is_err(),"branch payload must not be decomposed through {access}");
        }
    }


    #[test]
    fn rd439_source_decrease_does_not_grant_proof_admission() {
        let source = r#"
목록꼴:고름씨 := { $빔. $붙임(꼬리:목록꼴). }.
(되부름=$짜임(기준=앞)) 두고
(앞:목록꼴~을)
길이다{길이}:바른수:셈씨 := {
    앞에 따라 {
        목록꼴.$빔이면 { 길이다 <- 0. }.
        목록꼴.$붙임(꼬리)이면 { 길이다 <- 1 + ((앞=꼬리) 길이기). }.
    }.
}.
자료 := 목록꼴.$붙임(꼬리=목록꼴.$붙임(꼬리=목록꼴.$빔)).
((앞=자료) 길이기) 보여주기.
"#;
        let product = DdnProgram::from_v25_source(source, "structural-recursion.ddn").unwrap();
        let seed = product.functions.get("길이기").unwrap();
        let evidence = ddonirang_lang::checked_structural_recursion(&product.program).unwrap();
        let [edge] = evidence.as_slice() else { panic!("one certified source edge") };
        assert_eq!(edge.caller(), seed.id);
        assert_eq!(edge.callee(), seed.id);
        let plan = product.numeric_constraint_plan.as_ref().unwrap();
        let error = crate::function_call_graph::FunctionGraphs::closed_source_definitions(
            &product.program, seed, plan,
        ).unwrap_err();
        assert!(error.contains("E_PROOF_RECURSOR_REQUIRED"), "{error}");
        assert!(error.contains(&format!("{}..{}", edge.span().start, edge.span().end)), "{error}");
        let result = DdnRunner::new(product, DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        assert_eq!(result.display_outputs.iter().map(|line| line.text.as_str()).collect::<Vec<_>>(), ["2"]);
    }

    #[test]
    fn vc13_sum_pattern_binder_restores_its_lexical_value_and_type(){
        let cases:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/lib/tests/fixtures/vc13_sum_pattern_scope_cases.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let source=case["source"].as_str().unwrap();
            let result=crate::runtime_surface::run_summary_from_supported_source_profile(source,"sum-binder.ddn",Some(1),Some("v1-core-v25"));
            if let Some(code)=case["code"].as_str() {
                let error=result.err().unwrap_or_else(||panic!("{}: invalid payload pattern/type must reject",case["id"]));
                assert!(error.contains(code),"{}: {error}",case["id"]);
            } else {
                let summary=result.expect("a scoped pattern binder must not acquire a world write or leak its type");
                assert_eq!(summary["output_display"]["texts"],case["texts"],"{}",case["id"]);
            }
        }
    }

    #[test]
    fn a_sum_value_in_setup_is_refused_with_a_way_to_keep_it() {
        for setup in ["x := 결.$켬.", "x:결 := 결.$켬.", "x := 차림[결.$켬]."] {
            let source = format!("결:고름씨 := {{ $켬. $끔. }}.\n채비 {{ {setup} }}.\n(매마디)마다 {{ x 보여주기. }}.");
            let error = crate::runtime_surface::run_summary_from_supported_source_profile(&source, "setup-sum.ddn", Some(1), Some("v1-core-v25")).unwrap_err();
            assert!(error.contains("`채비`의 이름에 담을 수 없습니다") && error.contains("글로 바꿔 담으세요"), "{error}");
        }
        let kept = "채비 { x := 참. }.\n(매마디)마다 { x 보여주기. x <- 거짓. }.";
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(kept, "setup-truth.ddn", Some(2), Some("v1-core-v25")).unwrap();
        assert_eq!(summary["output_display"]["texts"], serde_json::json!(["참", "거짓"]));
    }

    #[test]
    fn vc13_sum_deep_payload_uses_existing_heap_owners(){
        std::thread::Builder::new().stack_size(128*1024).spawn(||{
            let mut value=Value::Bool(true);
            for _ in 0..20000 {value=Value::SumBranch{owner:"선택".into(),branch:"다음".into(),payload:BTreeMap::from([("값".into(),value)]).into()};}
            let copy=value.clone();assert!(value==copy);
            let key=map_key_canon(&copy);assert!(key.starts_with("선택.$다음(값="));
            let display=value_to_display_text(&copy);assert!(display.starts_with("선택.$다음("));
            assert!(display.contains("참"));drop(copy);drop(value);
        }).unwrap().join().unwrap();
    }

    #[test]
    fn vc13_sum_value_generation_and_current_match_execute_shared_frontdoor(){
        for (source,expected) in [(r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$수(값=3). 값 보여주기.
}
"#,vec!["선택.$수(3)"]),(r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(내용:바른수). }.
값 := 선택.$수(내용=3). 값에 따라 { 선택.$예이면 { "예" 보여주기. }. 선택.$수(내용)이면 { 내용 보여주기. }. }.
}
"#,vec!["3"]),(r#"매마디:움직씨 := {
선택:고름씨 := { $예. $수(값:바른수). }.
값 := 선택.$수(값=3). 값에 따라 { 선택.$예이면 { "예" 보여주기. }. 아니면 { "기본" 보여주기. }. }.
}
"#,vec!["기본"])]{
            let summary=crate::runtime_surface::run_summary_from_supported_source_profile(source,"sum-category.ddn",Some(1),Some("v1-core-v25")).expect("approved owned branch source executes");
            assert_eq!(summary["output_display"]["texts"],serde_json::json!(expected));
        }
    }
    #[test]
    fn beta1_target_owned_selection_map_read_and_persistent_nested_update() {
        // RD-353/355: strict selection, immutable replacement, retained alias.
        let source = "자료 := (\"행\", 차림[2, 3]) 짝맞춤. 이전 := 자료. 자료[\"행\"][1] <- 7. (이전[\"행\"][1]) 보여주기. (자료[\"행\"][1]) 보여주기.";
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "map-selection.ddn", Some(1), Some("v1-core-v25"),
        ).expect("typed map selection runs through the product frontdoor");
        assert_eq!(summary["output_display"]["texts"], serde_json::json!(["3", "7"]));
    }

    #[test]
    fn beta1_list_range_runtime_bounds_are_half_open_and_replacement_is_persistent() {
        let source = "자료 := 차림[10,20,30,40]. 처음 := 1. 끝 := 3. 이전 := 자료. 조각 := 자료[처음..끝]. 자료[처음..끝] <- 차림[7,8]. 조각 보여주기. 이전 보여주기. 자료 보여주기. (자료[4..4]) 보여주기. 자료[4..4] <- 자료[0..0]. 자료 보여주기.";
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(
            source,"list-range.ddn",Some(1),Some("v1-core-v25"),
        ).expect("runtime list bounds and exact replacement through product frontdoor");
        assert_eq!(summary["output_display"]["texts"],serde_json::json!([
            "차림[20, 30]","차림[10, 20, 30, 40]","차림[10, 7, 8, 40]","차림[]","차림[10, 7, 8, 40]",
        ]));
    }

    #[test]
    fn j1_extrema_accept_a_list_without_changing_two_number_pins() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "extrema.ddn", Some(1), Some(ddonirang_lang::ddl::J1_SOURCE_PROFILE),
        );
        let source = "#!日本語\n((列[9, 2]) 最小値) 表示. ((列[9, 2]) 最大値) 表示. ((8, 3) 最小値) 表示. ((8, 3) 最大値) 表示.";
        assert_eq!(run(source).unwrap()["output_log_texts"], serde_json::json!(["2", "9", "3", "8"]));
        for source in ["#!日本語\n((左の値=9) 最小値) 表示.", "#!日本語\n((1, 2, 3) 最大値) 表示."] {
            assert!(run(source).is_err(), "{source}");
        }
    }

    #[test]
    fn j1_short_promises_run_the_six_intermediate_bank_examples() {
        for (page, source, expected) in [
            ("13_02", r#"#!日本語
準備 { 残高:整数 := 3. }.
() 使う:手続き := {
    마치면 (残高 >= 0) そうでなければ 물림.
    残高 <- 残高 - 4.
}.
() 使う 안되면 { "お金が足りません" 表示. }.
残高 表示."#, &["お金が足りません", "3"][..]),
            ("13_05", r#"#!日本語
準備 { 残高:整数 := 3. }.
() 使う:手続き := {
    마치면 (残高 >= 0) そうでなければ 물림.
    残高 <- 残高 - 3.
}.
() 使う 안되면 { "お金が足りません" 表示. }.
残高 表示."#, &["0"][..]),
            ("13_07", r#"#!日本語
準備 {
    残高:整数 := 10.
    回数:整数 := 0.
}.
(金額:整数) 使う:手続き := {
    마치면 (残高 >= 0) そうでなければ "お金が足りません"로 물림.
    残高 <- 残高 - 金額.
    回数 <- 回数 + 1.
}.
(3) 使う 안되면 { "お金が足りません" 表示. }.
残高 表示.
回数 表示.
(8) 使う 안되면 { "お金が足りません" 表示. }.
残高 表示.
回数 表示."#, &["7", "1", "お金が足りません", "7", "1"][..]),
            ("13_10", r#"#!日本語
準備 { 残高:整数 := 3. }.
(金額:整数) 使う:手続き := {
    먼저 (金額 > 0) そうでなければ 물림.
    마치면 (残高 >= 0) そうでなければ 물림.
    残高 <- 残高 - 金額.
}.
(-2) 使う 안되면 { "使えません" 表示. }.
残高 表示.
(2) 使う 안되면 { "使えません" 表示. }.
残高 表示."#, &["使えません", "3", "1"][..]),
            ("13_13", r#"#!日本語
準備 {
    残高:整数 := 10.
    回数:整数 := 0.
}.
(金額:整数) 使う:手続き := {
    마치면 (残高 >= 0) そうでなければ "お金が足りません"로 물림.
    残高 <- 残高 - 金額.
    回数 <- 回数 + 1.
}.
(3) 使う 안되면 { "お金が足りません" 表示. }.
残高 表示.
回数 表示.
(7) 使う 안되면 { "お金が足りません" 表示. }.
残高 表示.
回数 表示."#, &["7", "1", "0", "2"][..]),
            ("13_16", r#"#!日本語
準備 { 残高:整数 := 3. }.
(金額:整数) 使う:手続き := {
    먼저 (金額 > 0) そうでなければ "0より大きい数を入力してください"로 물림.
    마치면 (残高 >= 0) そうでなければ "お金が足りません"로 물림.
    残高 <- 残高 - 金額.
}.
(値) 列[0, 5, 2] について: {
    (値) 使う 안되면 {
        까닭 に応じて {
            까닭.$물림(理由)なら { 理由 表示. }.
            까닭.$안됨(理由)なら { 理由 表示. }.
        }.
    }.
    残高 表示.
}."#, &["0より大きい数を入力してください", "3", "お金が足りません", "3", "1"][..]),
        ] {
            let result = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "bank.ddn", Some(1), Some(ddonirang_lang::ddl::J1_SOURCE_PROFILE),
            ).unwrap_or_else(|error| panic!("{page}: {error}"));
            assert_eq!(result["output_log_texts"], serde_json::json!(expected), "{page}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn ctrl_c_preserves_the_last_committed_madi_and_output() {
        let source = r#"채비 { 값:바른수 := 0. }.
(매마디)마다 { 값 <- 값 + 1. 값 보여주기. (값 == 2)이면 { ((10 ^ 3000000) % 7) 보여주기. }. }."#;
        let program = DdnProgram::from_supported_source_profile_with_mode(
            source, "large.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
        ).unwrap();
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        let mut world = DetNuri::new();
        let mut input = empty_input();
        input.dt = crate::input_receipt::alpha_host_dt();
        let defaults = HashMap::new();
        let first = runner.run_update_diagnostic(world.world(), &input, &defaults).unwrap();
        world.apply_patch(&first.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
        let parent = world.world().state_hash();
        let committed = runner.work_cost_receipt().counters.committed_madi;
        input.tick_id += 1;
        let error = crate::work_cost::cli_interrupt::with_requested_interrupt(|| {
            runner.run_update_diagnostic(world.world(), &input, &defaults)
                .err().expect("interruption before the second commit")
        });
        assert_eq!(error.diagnostic_parts().0, "E_EXECUTION_CANCELLED");
        assert_eq!(world.world().state_hash(), parent);
        assert_eq!(runner.work_cost_receipt().counters.committed_madi, committed);
        assert_eq!(first.display_outputs.len(), 1);
        assert_eq!(first.display_outputs[0].text, "1");
    }

    #[test]
    fn cancelled_text_is_separate_from_committed_output() {
        let source = r#"() 하기:움직씨 := { 마치면 (1 > 2) 아니면 물림. "첫째" 보여주기. "둘째" 보여주기. }.
"앞" 보여주기. () 하기 안되면 { "못" 보여주기. }. "뒤" 보여주기."#;
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "cancelled.ddn", Some(1), Some("v1-core-v25"),
        ).unwrap();
        assert_eq!(summary["output_log_texts"], serde_json::json!(["앞", "못", "뒤"]));
        assert_eq!(summary["cancelled_output_texts"], serde_json::json!([["첫째", "둘째"]]));
        assert!(summary["engine_state"].get("cancelled_output_texts").is_none());
    }

    #[test]
    fn short_promise_unwinds_only_to_the_receiving_body() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(source, "short-promise.ddn", Some(1), Some("v1-core-v25"));
        for (name, source, expected) in [
            ("b02", r#"채비 { 답:바른수 := 7. }.
() 꺼내기일:(바른수,글)맺음:움직씨 := { 꺼내기일 <- (바른수,글)맺음.$안됨(까닭="빔"). }.
() 하기:움직씨 := { 답 <- () 꺼내기일 안되면 그대로둠. }.
() 하기.
답 보여주기.
"#, &["7"][..]),
            ("b03", r#"채비 { 답:바른수 := 7. }.
() 꺼내기일:(바른수,글)맺음:움직씨 := { 먼저 (답 < 0) 아니면 "빔"으로 물림. 꺼내기일 <- (바른수,글)맺음.$잘됨(값=1). }.
() 하기:움직씨 := { 답 <- () 꺼내기일 안되면 그대로둠. }.
() 하기.
답 보여주기.
"#, &["7"][..]),
            ("b04", r#"채비 { 답:바른수 := 7. }.
(ㄱ:바른수) 해보기:(바른수,글)맺음:셈씨 := { 먼저 (ㄱ < 9) 아니면 "큼"으로 물림. 해보기 <- (바른수,글)맺음.$잘됨(값=ㄱ). }.
(매마디)마다 { 답 <- ((9) 해보기) 안되면 그대로둠. 답 보여주기. }.
"#, &["7"][..]),
            ("b05", r#"채비 { 답:바른수 := 7. }.
() 꺼내기일:(바른수,글)맺음:움직씨 := { 먼저 (답 < 0) 아니면 "빔"으로 물림. 꺼내기일 <- (바른수,글)맺음.$잘됨(값=1). }.
() 꺼내기일 안되면 { 까닭 보여주기. }.
답 보여주기.
"#, &["까닭.$물림(빔)", "7"][..]),
            ("d04", r#"채비 { 물:바른수 := 0. }.
(ㄱ:바른수) 두곱:바른수:셈씨 := { 먼저 (ㄱ != 0) 아니면 "영"으로 물림. 두곱 <- ㄱ * 2. }.
() 하기:움직씨 := { 물 <- 5. (((물 - 5) 두곱) > 0)이면 { "큼" 보여주기. } 아니면 { "작음" 보여주기. }. }.
() 하기 안되면 { 까닭 보여주기. }.
물 보여주기.
"#, &["까닭.$물림(영)", "0"][..]),
            ("g05", r#"채비 { 물:바른수 := 0. }.
(ㄱ:바른수) 두곱:바른수:셈씨 := { 먼저 (ㄱ != 0) 아니면 "영"으로 물림. 두곱 <- ㄱ * 2. }.
() 하기:움직씨 := { 물 <- ((0) 두곱) + ((1, 1000000) 무작위정수). }.
() 하기 안되면 { 까닭 보여주기. }.
((1, 1000000) 무작위정수) 보여주기.
"#, &["까닭.$물림(영)", "911277"][..]),
            ("g12", r#"(ㄱ:바른수) 줄:(바른수)차림:셈씨 := { 먼저 (ㄱ != 0) 아니면 "빈줄"로 물림. 줄 <- 차림[ㄱ, ㄱ]. }.
() 하기:움직씨 := { (((0) 줄) 합계) 보여주기. }.
() 하기 안되면 { 까닭 보여주기. }.
"#, &["까닭.$물림(빈줄)"][..]),
            ("p01", r#"(ㄱ:바른수) 넣기:움직씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. }.
() 하기:움직씨 := { 답 := { (5) 넣기 안되면 { "안쪽" 보여주기. }. 7. }한것. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["안쪽", "7"][..]),
            ("p03", r#"(ㄱ:바른수) 칸값:(바른수,글)맺음:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- (바른수,글)맺음.$잘됨(값=ㄱ). }.
() 하기:움직씨 := { 답 := { ((5) 칸값) 안되면 { "안쪽" 보여주기. }. 7. }한것. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["안쪽", "7"][..]),
            ("q01", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 답:바른수 := (5) 칸값. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["바깥"][..]),
            ("q02", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 답 := (5) 칸값. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["바깥"][..]),
            ("q03", r#"채비 { 줄 := 차림[1, 2]. }.
(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 줄[0] <- (5) 칸값. }.
() 하기 안되면 { "바깥" 보여주기. }.
줄 보여주기.
"#, &["바깥", "차림[1, 2]"][..]),
            ("q04", r#"채비 { 줄 := 차림[1, 2]. }.
(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 줄[(5) 칸값] <- 9. }.
() 하기 안되면 { "바깥" 보여주기. }.
줄 보여주기.
"#, &["바깥", "차림[1, 2]"][..]),
            ("s02", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 마치면 (((5) 칸값) > 0) 아니면 "밖"으로 물림. "일" 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["바깥"][..]),
            ("s03", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
(ㄱ:바른수) 겉:바른수:셈씨 := { 겉 <- ((ㄱ) 칸값) + 1. }.
() 하기:움직씨 := { (((5) 겉) > 0)이면 { "큼" 보여주기. }. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["바깥"][..]),
            ("s04", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 수:바른수 := 0. (((수) 칸값) < 9)인 동안 { 수 <- 수 + 1. }. "끝" 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["바깥"][..]),
            ("p06", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { 답 := { (((5) 칸값) > 0)이면 { 1. } 아니면 { 2. }. }한것. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["바깥"][..]),
            ("p07", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 살피기:움직씨 := { (((5) 칸값) > 0)이면 { "큼" 보여주기. }. }.
() 하기:움직씨 := { 답 := { () 살피기 안되면 { "안쪽" 보여주기. }. 7. }한것. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["안쪽", "7"][..]),
            ("p08", r#"(ㄱ:바른수) 넣기:움직씨 := { 먼저 (ㄱ < 2) 아니면 "큼"으로 물림. ㄱ 보여주기. }.
() 하기:움직씨 := { 답 := { (ㄴ) 차림[1, 5, 0]에 대해 { (ㄴ) 넣기 안되면 { "안쪽" 보여주기. }. }. 7. }한것. 답 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
"#, &["1", "안쪽", "0", "7"][..]),
            ("p09", r#"(ㄱ:바른수) 칸값:(바른수,글)맺음:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- (바른수,글)맺음.$잘됨(값=ㄱ). }.
답 := { ((5) 칸값) 안되면 { "안쪽" 보여주기. }. 7. }한것.
답 보여주기.
"#, &["안쪽", "7"][..]),
            ("s05", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { (수식{x+1} 해서 (x=((5) 칸값)) 풀기) 보여주기. }.
() 하기 안되면 { "바깥" 보여주기. }.
(수식{x+1} 해서 (x=((2) 칸값)) 풀기) 보여주기.
"#, &["바깥", "3"][..]),
            ("s06", r#"(ㄱ:바른수) 칸값:바른수:셈씨 := { 먼저 (ㄱ < 3) 아니면 "큼"으로 물림. 칸값 <- ㄱ. }.
() 하기:움직씨 := { (수식{x+1} 해서 (x=((5) 칸값)) 풀기) 보여주기. }.
(ㄴ) 차림[1, 2, 3]에 대해 { () 하기 안되면 { "바깥" 보여주기. }. }.
"#, &["바깥", "바깥", "바깥"][..]),
        ] {
            let result = run(source).unwrap_or_else(|error| panic!("{name}: {error:?}"));
            assert_eq!(result["output_display"]["texts"], serde_json::json!(expected), "{name}");
        }
        for (name, source) in [
            ("213", r#"채비 { 물:나눔수 := 0. }.
() 하기:움직씨 := { 먼저 (물 == 0) 아니면 물림. 물 <- 6 / 물. }.
() 하기 안되면 { "받음" 보여주기. }.
물 보여주기.
"#),
            ("214", r#"채비 { 값들:(바른수)차림 := 차림[1]. 물:바른수 := 0. }.
() 하기:움직씨 := { 먼저 (물 == 0) 아니면 물림. 물 <- 값들[5]. }.
() 하기 안되면 { "받음" 보여주기. }.
"#),
        ] {
            assert!(run(source).is_err(), "{name}");
        }
    }

    #[test]
    fn a_range_counts_to_an_exact_whole_root_and_rounds_nothing() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(source, "range-root.ddn", Some(1), Some("v1-core-v25"));
        for source in [
            "(하나) (1..=(9) 제곱근)에 대해 { 하나 보여주기. }.",
            "끝 := (9) 제곱근. (하나) ((1) 제곱근..=끝)에 대해 { 하나 보여주기. }.",
            "(하나) (1..(16) 제곱근)에 대해 { 하나 보여주기. }.",
        ] {
            let root = run(source).unwrap_or_else(|error| panic!("{source}: {error:?}"));
            assert_eq!(root["output_display"]["texts"], serde_json::json!(["1", "2", "3"]), "{source}");
        }
        let error = run("(하나) (1..=(10) 제곱근)에 대해 { 하나 보여주기. }.").unwrap_err();
        assert!(error.contains("바닥"), "{error}");
    }

    #[test]
    fn beta1_list_range_rejects_overflow_reversed_and_size_changing_replacement() {
        for (operation,code) in [
            ("(자료[1..5]) 보여주기.","E_SELECTION_RANGE_BOUNDS"),
            ("처음 := 3. 끝 := 1. (자료[처음..끝]) 보여주기.","E_SELECTION_RANGE_BOUNDS"),
            ("자료[1..3] <- 차림[7].","E_SELECTION_RANGE_REPLACEMENT"),
            ("자료[1..3] <- 차림[7,8,9].","E_SELECTION_RANGE_REPLACEMENT"),
            ("자료[1..3] <- 7.","E_SELECTION_RANGE_REPLACEMENT"),
            ("자료[4..4] <- 차림[7].","E_SELECTION_RANGE_REPLACEMENT"),
        ] {
            let source=format!("자료 := 차림[10,20,30,40]. {operation}");
            let error=crate::runtime_surface::run_summary_from_supported_source_profile(
                &source,"list-range-invalid.ddn",Some(1),Some("v1-core-v25"),
            ).err().expect("invalid range must reject without publishing a summary");
            assert!(error.to_string().contains(code),"{operation}: {error}");
        }
    }

    #[test]
    fn beta1_list_range_nested_root_rebuild_keeps_alias_and_tensor_static_contract() {
        let source="자료 := (\"행\",차림[10,20,30]) 짝맞춤. 이전 := 자료. 처음 := 1. 끝 := 3. 자료[\"행\"][처음..끝] <- 차림[7,8]. (이전[\"행\"]) 보여주기. (자료[\"행\"]) 보여주기.";
        let summary=crate::runtime_surface::run_summary_from_supported_source_profile(
            source,"nested-range.ddn",Some(1),Some("v1-core-v25"),
        ).unwrap();
        assert_eq!(summary["output_display"]["texts"],serde_json::json!(["차림[10, 20, 30]","차림[10, 7, 8]"]));
        let tensor="판 := (차림=차림[10,20,30],원소씨=셈수,모양=(3,)) 텐서로. 처음 := 0. 끝 := 2. (판[처음..끝]) 보여주기.";
        let error=crate::runtime_surface::run_summary_from_supported_source_profile(
            tensor,"tensor-dynamic-range.ddn",Some(1),Some("v1-core-v25"),
        ).err().expect("runtime list allowance cannot relax RD388 Tensor bounds");
        assert!(error.to_string().contains("E_TENSOR_STATIC_RANGE"),"{error}");
    }

    #[test]
    fn beta1_target_owned_selection_rejects_missing_without_insertion() {
        for operation in ["(자료[\"없음\"]) 보여주기.", "자료[\"없음\"] <- 7.",
            "자료[\"행\"][\"없음\"] <- 7."] {
            let source = format!("자료 := (\"행\", (\"칸\", 2) 짝맞춤) 짝맞춤. {operation}");
            let program = DdnProgram::from_v25_source(&source, "map-missing.ddn").unwrap();
            let mut runner = DdnRunner::new(program, "매마디");
            let before = NuriWorld::new();
            let error = runner.run_update(&before, &empty_input(), &HashMap::new())
                .err().expect("missing key cannot insert or return None");
            assert!(error.to_string().contains("E_SELECTION_KEY_MISSING"), "{error}");
        }
    }

    #[test]
    fn work_cost_range_replacement_charges_nested_text_copies() {
        let program = DdnProgram::from_v25_source("0 보여주기.", "range-cost.ddn").unwrap();
        let Stmt::Show { expr: location, .. } = &program.program.root_stmts[0] else {
            panic!("expected a display expression");
        };
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None,
            InputState::new(0, 0), 0, 0, None);
        let nested = |text: &str| Value::List(vec![Value::List(vec![Value::String(text.into())])]);
        let result = context.replace_indexed_selection(
            &mut ValueBindings::default(), nested("가"),
            &EvaluatedIndexedSelection::Range { start: 0, end: 1, dynamic: false },
            nested("교체"), location,
        ).unwrap();
        assert!(matches!(&result, Value::List(rows) if matches!(rows.as_slice(),
            [Value::List(row)] if matches!(row.as_slice(), [Value::String(text)] if text == "교체"))));
        let receipt = context.work_cost.borrow().receipt();
        assert_eq!(receipt.counters.canonical_utf8_byte_visits, 9);
        assert_eq!(receipt.counters.collection_tensor_element_visits, 4);
    }

    #[test]
    fn work_cost_associative_keys_charge_the_canonical_size_on_lookup() {
        let utf8_visits = |key: &str, lookup: bool| {
            let mut source = format!("자료 := (\"{key}\", 차림[1,2]) 짝맞춤.");
            if lookup {
                source.push_str(&format!(" ((자료, \"{key}\") 짝맞춤.값) 보여주기."));
            }
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                &source, "associative-key-cost.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap();
            if lookup {
                assert_eq!(summary["output_log_texts"], serde_json::json!(["차림[1, 2]"]));
            }
            summary["work_cost_receipt"]["counters"]["canonical_utf8_byte_visits"].as_u64().unwrap()
        };
        let incremental = |key| utf8_visits(key, true) - utf8_visits(key, false);
        let short = "열쇠";
        let long = "열쇠".repeat(12);
        assert!(incremental(short) >= short.len() as u64);
        assert!(incremental(&long) - incremental(short) >= (long.len() - short.len()) as u64);
    }

    #[test]
    fn beta1_target_owned_selection_does_not_change_optional_map_provider() {
        let source = "자료 := (\"칸\", 2) 짝맞춤. (((자료, \"없음\") 짝맞춤.값) 없는가) 보여주기. 자료 <- (자료, \"새칸\", 7) 짝맞춤.바꾼값. (자료[\"새칸\"]) 보여주기.";
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "map-provider.ddn", Some(1), Some("v1-core-v25"),
        ).expect("explicit existing provider remains independent of strict selection");
        assert_eq!(summary["output_display"]["texts"], serde_json::json!(["참", "7"]));
    }

    #[test]
    fn beta1_target_owned_selection_text_does_not_fallback_to_codepoints() {
        assert_eq!(unicode_segmentation::UNICODE_VERSION, (17, 0, 0));
        assert_eq!(unicode_normalization::UNICODE_VERSION, (17, 0, 0));
        for (text, expected) in [
            ("👨‍👩‍👧‍👦끝", "👨‍👩‍👧‍👦"),
            ("👍🏽끝", "👍🏽"),
            ("🇰🇷끝", "🇰🇷"),
            ("e\u{301}끝", "e\u{301}"), // 글 값의 결합문자 bytes를 바꾸지 않는다.
            ("가끝", "가"),
        ] {
            let source = format!("글값 := \"{text}\". 위치 := 0. (글값[위치]) 보여주기. (글값[1]) 보여주기.");
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                &source, "text-selection.ddn", Some(1), Some("v1-core-v25"),
            ).expect("글 선택은 확장 글자 경계를 사용해야 한다");
            assert_eq!(summary["output_display"]["texts"], serde_json::json!([expected, "끝"]));
        }
    }

    #[test]
    fn beta1_target_owned_selection_text_rejects_invalid_positions() {
        for source in [
            "글값 := \"👨‍👩‍👧‍👦\". (글값[1]) 보여주기.",
            "글값 := \"\". (글값[0]) 보여주기.",
            "글값 := \"가\". 위치 := -1. (글값[위치]) 보여주기.",
            "글값 := \"가\". 위치 := 0.5. (글값[위치]) 보여주기.",
        ] {
            let error = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "text-selection-bad.ddn", Some(1), Some("v1-core-v25"),
            ).err().expect("범위 밖이나 정수가 아닌 위치는 거부해야 한다");
            assert!(error.to_string().contains("E_SELECTION_TEXT_"), "{error}");
        }
    }

    #[test]
    fn beta1_text_selection_replacement_preserves_graphemes_and_immutable_alias() {
        for value in ["👨‍👩‍👧‍👦", "👍🏽", "🇰🇷", "e\u{301}"] {
            let source=format!("원본 := \"앞가끝\". 글값 := 원본. 글값[1] <- \"{value}\". 원본 보여주기. 글값 보여주기. (글값[1]) 보여주기.");
            let summary=crate::runtime_surface::run_summary_from_supported_source_profile(
                &source,"text-replacement.ddn",Some(1),Some("v1-core-v25")).unwrap();
            assert_eq!(summary["output_display"]["texts"],serde_json::json!(["앞가끝",format!("앞{value}끝"),value]));
        }
    }

    #[test]
    fn beta1_text_selection_replacement_rejects_insert_delete_and_neighbour_merge() {
        for (source,code) in [
            ("글값 := \"앞가끝\". 글값[1] <- \"\".","E_SELECTION_TEXT_REPLACEMENT"),
            ("글값 := \"앞가끝\". 글값[1] <- \"두글\".","E_SELECTION_TEXT_REPLACEMENT"),
            ("글값 := \"앞가끝\". 글값[3] <- \"나\".","E_SELECTION_TEXT_BOUNDS"),
            ("글값 := \"ab\". 글값[1] <- \"\u{301}\".","E_SELECTION_TEXT_REPLACEMENT"),
        ] {
            let error=crate::runtime_surface::run_summary_from_supported_source_profile(
                source,"text-replacement-bad.ddn",Some(1),Some("v1-core-v25")).err().expect("replacement must reject");
            assert!(error.to_string().contains(code),"{error}");
        }
    }

    #[test]
    fn alpha2_nested_selection_rejects_every_missing_level() {
        // Admit a well-typed, in-bounds authored statement first. Inject an
        // invalid integer index only into this private evaluator fixture, so
        // runtime bounds checks are tested independently of static rejection.
        for (indices, index) in [("[쪽][0]",2),("[0][쪽]",2),
                                 ("[쪽][0]",-1),("[0][쪽]",-1)] {
            let source = format!("채비 {{ 쪽 := 0. 판 := 차림[차림[\"\",\"\"],차림[\"\",\"\"]]. }}. 쪽 <- 0. 판 <- 차림[차림[\"가\",\"나\"],차림[\"다\",\"라\"]]. 판{indices} <- \"새\".");
            let program = DdnProgram::from_v25_source(&source, "alpha2_nested_bounds.ddn").unwrap();
            let runner = DdnRunner::new(program, "매마디");
            let world=NuriWorld::new();let defaults=HashMap::new();
            let mut context=EvalContext::new(&runner.program,&world,&defaults,None,
                InputState::new(0,0),0,0,None);
            context.tuple_type_plan=Rc::clone(&runner.tuple_type_plan);
            let mut locals=ValueBindings::default();
            for statement in &runner.program.program.root_stmts[..2] {
                context.eval_stmt(&mut locals,statement).unwrap();
            }
            assert!(matches!(context.get_resource("쪽"),Some(Value::Fixed64(_))),
                "private legacy numeric fixture must keep its original resource lane");
            context.set_resource("쪽",Value::Fixed64(Fixed64::from_i64(index))).unwrap();
            let before=format!("{:?}",context.patch_ops);
            let error=context.eval_stmt(&mut locals,&runner.program.program.root_stmts[2])
                .err().expect("missing existing selection rejected");
            assert!(error.to_string().contains("INDEX_OUT_OF_RANGE")
                || error.to_string().contains("음수")
                || error.to_string().contains("인덱스는 0 이상이어야 합니다"), "{indices}: {error}");
            assert_eq!(format!("{:?}",context.patch_ops),before,"failed replacement must not stage a partial board");
        }
        // Original invalid raw sources must still fail without publication;
        // static rejection is not misreported as runtime execution evidence.
        for indices in ["[2][0]","[0][2]","[-1][0]","[0][-1]"] {
            let source=format!("판 := 차림[차림[0, 0], 차림[0, 0]]. 판{indices} <- 7.");
            let world=NuriWorld::new();let before=format!("{world:?}");
            let rejected=DdnProgram::from_v25_source(&source,"negative-literal.ddn")
                .and_then(|program|DdnRunner::new(program,"매마디").run_update(&world,&empty_input(),&HashMap::new()));
            let error=rejected.err().expect("invalid authored selection must not publish success");
            assert!(error.contains("INDEX_OUT_OF_RANGE") || error.contains("음수")
                || error.contains("인덱스는 0 이상이어야 합니다")
                || (error.contains("E_TYPE_MISMATCH") && error.contains("어떤 씨의 값을 써야 하는지")),
                "unrelated rejection must not satisfy the bounds regression: {indices}: {error}");
            assert_eq!(format!("{world:?}"),before);
        }
    }

    #[test]
    fn alpha2_typed_constructor_errors_keep_the_authored_call_location() {
        for newline in ["\n", "\r\n"] {
            let body = "기본 := (보기=(() 표준보기.결과표)) 표준보개.으뜸.\n짜임 := (관계들=차림[기본,기본]) 표준보개.짜임.";
            let source = format!("{newline}{newline}{}", body.replace('\n', newline));
            let program = DdnProgram::from_v25_source(&source, "한글_진단.ddn").unwrap();
            let mut runner = DdnRunner::new(program, "매마디");
            let error = runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &HashMap::new())
                .err().expect("duplicate primary rejected");
            let (code, message, span) = error.diagnostic_parts();
            assert_eq!(code, "E_RUNTIME_EXECUTION", "existing classification preserved");
            assert!(message.contains("E_BOGAE_PRIMARY_COUNT"));
            assert!(message.contains("(4:"), "{message}");
            let (start,end) = span.expect("structured source span");
            assert!(source[start..end].contains("표준보개.짜임"));
        }
    }

    #[test]
    fn alpha2_nested_typed_constructor_error_keeps_inner_location() {
        let source = "\n\n그림 := (장면=((요소들=차림[\n  (중심=차림[0,0], 반지름=0) 표준장면.원\n], 가로범위=차림[-1,1], 세로범위=차림[-1,1]) 표준장면.평면)) 표준보기.장면.";
        let program = DdnProgram::from_v25_source(source, "중첩.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        let error = runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err().expect("nonpositive radius rejected");
        let (_,message,span)=error.diagnostic_parts();
        assert!(message.contains("E_SCENE_RADIUS"));
        assert!(message.contains("(4:"), "{message}");
        let (start,end)=span.unwrap();
        assert!(source[start..end].contains("표준장면.원"));
        assert!(!source[start..end].contains("표준장면.평면"));
    }

    #[test]
    fn alpha2_composition_rejects_primary_count_and_nonflat_carriers() {
        let prefix = "보기 := () 표준보기.결과표. 기본 := (보기=보기) 표준보개.으뜸. ";
        let empty_source = format!("{prefix}짜임 := (관계들=차림[]) 표준보개.짜임.");
        let error = DdnProgram::from_v25_source(&empty_source, "alpha2_empty_composition.ddn")
            .err().expect("untyped empty list rejected by canonical parser");
        assert!(error.contains("E_COLLECTION_CONSTRUCTOR_ELEMENT_TYPE_REQUIRED"));
        for (relations, code) in [
            ("차림[기본, 기본]", "E_BOGAE_PRIMARY_COUNT"),
            ("차림[차림[기본]]", "E_BOGAE_UNSUPPORTED"),
            ("차림[\"으뜸\"]", "E_BOGAE_UNSUPPORTED"),
            ("기본", "E_BOGAE_UNSUPPORTED"),
        ] {
            let source = format!("{prefix}짜임 := (관계들={relations}) 표준보개.짜임.");
            let program = DdnProgram::from_v25_source(&source, "alpha2_invalid_composition.ddn").unwrap();
            let mut runner = DdnRunner::new(program, "매마디");
            let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().expect("invalid composition rejected");
            assert!(error.to_string().contains(code), "{relations}: {error}");
        }
    }

    #[test]
    fn alpha2_composition_identity_operations_remain_unresolved() {
        let prefix = "보기 := () 표준보기.결과표. 기본 := (보기=보기) 표준보개.으뜸. 짜임 := (관계들=차림[기본]) 표준보개.짜임. ";
        for operation in [
            "(짜임 == 짜임) 보여주기.",
            "결과 := 모음{짜임, 짜임}.",
            "결과 := (짜임, 1) 짝맞춤.",
            "결과 := (차림[짜임], 짜임) 찾아보기.",
            "결과 := (관계들=차림[짜임]) 표준보개.짜임.",
        ] {
            let source = format!("{prefix}{operation}");
            let program = DdnProgram::from_v25_source(&source, "alpha2_unresolved_composition.ddn").unwrap();
            let mut runner = DdnRunner::new(program, "매마디");
            let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().expect("unresolved composition rejected");
            assert!(error.to_string().contains("정체 해소 전")
                || error.to_string().contains("E_BOGAE_UNSUPPORTED"), "{operation}: {error}");
        }
    }

    #[test]
    fn alpha2_relation_guard_counts_repeated_visits_and_map_keys() {
        let value = Value::List(vec![Value::Bool(false); 64]);
        let mut meter = WorkCostMeter::default();
        for _ in 0..3 {
            assert!(!contains_unresolved_bogae_relation(&value, &mut meter).unwrap());
        }
        assert_eq!(meter.receipt().counters.collection_tensor_element_visits, 195);
        let map = Value::Map(BTreeMap::from([("key".to_string(), MapEntry {
            key: Value::List(vec![Value::Bool(true)]),
            value: Value::Bool(false),
        })]));
        assert!(!contains_unresolved_bogae_relation(&map, &mut meter).unwrap());
        assert_eq!(meter.receipt().counters.collection_tensor_element_visits, 199);
    }

    #[test]
    fn alpha2_relation_guard_is_iterative_for_deep_values() {
        let mut value = Value::Bool(false);
        for _ in 0..4096 {
            value = Value::List(vec![value]);
        }
        let mut meter = WorkCostMeter::default();
        assert!(!contains_unresolved_bogae_relation(&value, &mut meter).unwrap());
        assert_eq!(meter.receipt().counters.collection_tensor_element_visits, 4097);
        // 검사뿐 아니라 시험 값 폐기도 Rust 재귀를 사용하지 않는다.
        drop(value);
    }

    #[test]
    fn alpha2_relation_guard_propagates_meter_overflow() {
        let mut counters = crate::work_cost::WorkCostCounters::default();
        counters.work_cost = u64::MAX;
        let mut meter = WorkCostMeter::from_receipt_parts(
            counters, StandardResourceLimitsV1::CANDIDATE, false, false);
        let error = contains_unresolved_bogae_relation(&Value::Bool(false), &mut meter)
            .err().expect("guard must not ignore accounting failure");
        assert!(error.to_string().contains("E_WORK_COST_OVERFLOW_CANDIDATE"));
    }

    #[test]
    fn alpha2_unresolved_relations_do_not_merge_as_collection_keys() {
        let prefix = "보기 := () 표준보기.결과표. 기본 := (보기=보기) 표준보개.으뜸. ";
        for operation in [
            "결과 := 모음{기본, 기본}.",
            "결과 := (기본, 1) 짝맞춤.",
            "결과 := (차림[기본], 기본) 들어있나.",
            "결과 := (차림[기본], 기본) 찾아보기.",
            "결과 := 모음{차림[기본], 차림[기본]}.",
        ] {
            let source = format!("{prefix}{operation}");
            let program = DdnProgram::from_v25_source(&source, "alpha2_relation_collection.ddn")
                .expect("official source parses");
            let mut runner = DdnRunner::new(program, "매마디");
            let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
                .err().expect("unresolved relation must not silently merge or search");
            assert!(error.to_string().contains("E_BOGAE_RELATION_UNRESOLVED"), "{operation}: {error}");
        }

        let source = format!("{prefix}관계들 := 차림[기본, 기본].");
        let program = DdnProgram::from_v25_source(&source, "alpha2_relation_list.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "매마디");
        runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("ordered authored transport is not identity-based merging");
    }

    #[test]
    fn alpha2_unresolved_relation_comparison_fails_closed() {
        let source = "보기 := () 표준보기.결과표. 기본 := (보기=보기) 표준보개.으뜸. (기본 == 기본) 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_relation_compare.ddn")
            .expect("official source frontdoor");
        let mut runner = DdnRunner::new(program, "매마디");
        let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err().expect("unresolved identity is not view-content equality");
        assert!(error.to_string().contains("정체 해소 전"), "{error}");
    }

    #[test]
    fn alpha2_result_table_is_a_typed_non_world_view_binding() {
        let source = "보기:보기값 := () 표준보기.결과표. 보기 보여주기.";
        let program = DdnProgram::from_v25_source(source, "alpha2_result_table.ddn")
            .expect("official V25 frontdoor");
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("shared runtime constructor");
        let Some(RuntimeValue::List(rows)) = output.resources.get("output_log") else {
            panic!("show must publish a text row");
        };
        let RuntimeValue::Map(row) = &rows[0] else { panic!("output row"); };
        assert!(row.values().any(|entry| matches!((&entry.key, &entry.value),
            (RuntimeValue::String(key), RuntimeValue::String(text))
                if key == "text" && text == "<보기값:결과표>")));
        assert!(output.patch.ops.iter().all(|op| !matches!(op,
            PatchOp::SetResourceJson { tag, .. }
            | PatchOp::SetResourceFixed64 { tag, .. }
            | PatchOp::SetResourceValue { tag, .. } if tag == "보기")));
    }

    #[test]
    fn alpha2_view_type_rejects_a_plain_string_in_actual_source() {
        let program = DdnProgram::from_v25_source(
            "보기:보기값 := \"결과표\".", "alpha2_fake_view.ddn")
            .expect("typed source parses");
        let mut runner = DdnRunner::new(program, "매마디");
        let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err().expect("plain text is not a view");
        assert!(error.to_string().contains("보기값"), "{error}");
    }

    #[test]
    fn v25_root_rebinding_type_mismatch_fails_before_any_run_output_is_published() {
        let source = "채비 { 값 := 0. }.\n값 <- \"글\".\n값 보여주기.\n";
        let program = DdnProgram::from_v25_source(source, "root_binding_type_mismatch.ddn")
            .expect("V25 root program parses");
        let mut runner = DdnRunner::new(program, "매마디");
        let error = match runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("root rebinding type mismatch must fail closed"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("E_RUNTIME_TYPE_MISMATCH"), "{error}");
    }

    #[test]
    fn pg_cli_text_and_number_addition_fails_typed_before_output_publication() {
        let source = "점수 := 7.\n\"점수: \" + 점수 보여주기.\n";
        let world = NuriWorld::new();
        let before=world.state_hash();
        // Known operand kinds now fail at source admission, before creating
        // a VM; do not demand that invalid code reach runtime dispatch.
        let error=DdnProgram::from_v25_source(source,"pg_cli_text_number_addition.ddn")
            .and_then(|program|DdnRunner::new(program,"매마디")
                .run_update(&world,&empty_input(),&HashMap::new()).map_err(|error|error.to_string()))
            .err().expect("implicit text-number addition must fail closed");
        assert!(error.contains("E_CHECK_TYPE_MISMATCH"),"{error}");
        assert_eq!(world.state_hash(),before);
        assert!(world.get_resource_value("output_log").is_none());
        assert!(world.get_resource_value("점수").is_none());
    }

    #[test]
    fn pg_cli_text_addition_uses_the_existing_glro_conversion_owner() {
        let source = "점수 := 7.\n\"점수: \" + (점수) 글로 보여주기.\n";
        let program = DdnProgram::from_v25_source(source, "pg_cli_explicit_text_conversion.ddn")
            .expect("the explicit current conversion surface parses");
        let mut runner = DdnRunner::new(program, "매마디");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("explicit 글로 conversion must reach normal string addition");
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("the successful explicit conversion must publish one output entry");
        };
        let RuntimeValue::Map(entry) = entries.first().expect("one output entry") else {
            panic!("output entry must be a map");
        };
        let text = entry
            .values()
            .find(|field| matches!(&field.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|field| match &field.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("점수: 7"));
    }

    // 메모리를 묶은 프로그램에서만 돌린다. 묶지 않으면 host 메모리를 다 쓸 때까지 늘어난다.
    #[test]
    #[ignore = "메모리 한도를 건 프로그램에서만 실행"]
    fn text_growth_ends_with_the_named_host_failure() {
        for join in ["글 + 글"] {
            let source = format!("글 := \"가\". 해 <- 0. {{ 해 < 60 }}인 동안 {{ 글 <- {join}. 해 <- 해 + 1. }}. 해 보여주기.");
            let program = DdnProgram::from_v25_source(&source, "text_growth.ddn").expect("원문");
            let error = DdnRunner::new(program, "매마디")
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
                .err().map(|error| format!("{error:?}")).expect("메모리 부족은 실패로 끝난다");
            assert!(error.contains("E_STANDARD_RESOURCE_PREFLIGHT_REJECTED_CANDIDATE"), "{join}: {error}");
        }
    }

    #[test]
    fn pg_cli_collection_constructor_executes_in_authored_order() {
        let source = r#"검산:움직씨 := {
    목록:(바른수)차림 := 차림[1, 2, 3].
    목록 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(source, "collection_constructor.ddn")
            .expect("current collection source parses");
        let mut runner = DdnRunner::new(program, "검산");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("collection constructor executes");
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("successful show must publish the output log");
        };
        let RuntimeValue::Map(entry) = entries.first().expect("one output entry") else {
            panic!("output entry must be a map");
        };
        let text = entry
            .values()
            .find(|field| matches!(&field.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|field| match &field.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("차림[1, 2, 3]"));
    }

    #[test]
    fn pg_cli_collection_constructor_type_failure_has_no_output_publication() {
        let source = r#"검산:움직씨 := {
    목록 := 차림[1, "글"].
    목록 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(source, "collection_constructor_mixed.ddn")
            .expect("mixed source reaches the typed runtime boundary");
        let mut runner = DdnRunner::new(program, "검산");
        let world = NuriWorld::new();
        let error = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("mixed element types must fail closed"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("차림") || error.to_string().contains("타입"));
        assert!(world.get_resource_value("output_log").is_none());
        assert!(world.get_resource_value("목록").is_none());
    }

    #[test]
    fn local_append_preserves_aliases_charges_and_slice_boundaries() {
        use super::statement_execution::LOCAL_APPEND_COMMITS;
        for length in [8, 40] {
            let items = (0..length).map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
            for alias in [false, true] {
                let (before, after) = if alias { ("어제 := 줄.", "어제 보여주기.") } else { ("", "") };
                let text = format!("검산:움직씨 := {{ 줄 := 차림[{items}]. {before} 줄 <- (줄, 7) 추가. {after} 줄 보여주기. }}.");
                let program = DdnProgram::from_v25_source(&text, "local-append.ddn").unwrap();
                let run = |program| DdnRunner::new(program, "검산")
                    .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
                LOCAL_APPEND_COMMITS.with(|counter| counter.set(Some(0)));
                let fast = run(program.clone());
                let commits = LOCAL_APPEND_COMMITS.with(|counter| counter.replace(None));
                let slow = run(program.clone());
                LOCAL_APPEND_COMMITS.with(|counter| counter.set(Some(0)));
                assert_eq!(commits, Some(1), "{text}");
                assert_eq!(fast.display_outputs, slow.display_outputs);
                assert_eq!(fast.work_cost.counters, slow.work_cost.counters);
                assert_eq!(format!("{:?}", fast.patch.ops), format!("{:?}", slow.patch.ops));
                if alias {
                    assert_eq!(fast.display_outputs[0].text, format!("차림[{items}]"));
                }
                let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
                let mut runner = DdnRunner::new(program, "검산").with_standard_resource_limits(limits);
                let resumed = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
                assert!(runner.ordinary_slice_budget.as_ref().unwrap().renewals() > 1);
                assert_eq!(resumed.work_cost.counters, slow.work_cost.counters);
                assert_eq!(resumed.display_outputs, slow.display_outputs);
                assert_eq!(format!("{:?}", resumed.patch.ops), format!("{:?}", slow.patch.ops));
            }
        }
    }

    #[test]
    fn local_append_keeps_the_promise_rollback_boundary() {
        let source = r#"채비 { 답 := 차림[1]. }. (수:바른수) 늘리기:움직씨 := { 마치면 (((답) 길이) < 3) 아니면 물림. 줄 := 답. 줄 <- (줄, 3) 추가. 답 <- (줄, 수) 추가. }. (3) 늘리기 안되면 { "못" 보여주기. }. 답 보여주기."#;
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["못", "차림[1]"]));
    }

    #[test]
    fn local_cell_commit_preserves_alias_and_matches_the_original_charges() {
        let text = "검산:움직씨 := { 위치 := 차림[1, 2, 3]. 어제위치 := 위치. 위치[0] <- 10. 위치[1] <- 위치[1] + 1. 어제위치 보여주기. 위치 보여주기. }.";
        let program = DdnProgram::from_v25_source(text, "local-cell.ddn").unwrap();
        let run = |program| DdnRunner::new(program, "검산")
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        super::statement_execution::LOCAL_CELL_COMMITS.with(|counter| counter.set(Some(0)));
        let fast = run(program.clone());
        super::statement_execution::LOCAL_CELL_COMMITS.with(|counter| assert_eq!(counter.get(), Some(2)));
        assert_eq!(fast.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(),
            ["차림[1, 2, 3]", "차림[10, 3, 3]"]);
        // Disable only the optimization for this test, with identical source,
        // owner, operand evaluation and work meter.
        super::statement_execution::LOCAL_CELL_COMMITS.with(|counter| counter.set(None));
        let slow = run(program);
        super::statement_execution::LOCAL_CELL_COMMITS.with(|counter| counter.set(Some(0)));
        assert_eq!(fast.display_outputs, slow.display_outputs);
        assert_eq!(fast.work_cost.counters, slow.work_cost.counters);
        assert_eq!(format!("{:?}", fast.patch.ops), format!("{:?}", slow.patch.ops));
    }

    #[test]
    fn a_local_cell_write_rolls_back_inside_the_same_call() {
        let source = r#"채비 { 위치 := 차림[1, 2, 3]. }.
            () 검산:움직씨 := {
                마치면 (위치[0] == 1) 아니면 "위치"로 물림.
                위치[0] <- 10. 위치[1] <- 20.
            }.
            () 검산 안되면 { 위치 보여주기. }."#;
        let program = DdnProgram::from_v25_source(source, "local-cell-rollback.ddn").unwrap();
        let body = program.functions["검산"].body.as_ref().unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None,
            InputState::new(0, 0), 0, 0, None);
        context.current_seed_name = Some("검산".into());
        let mut locals = ValueBindings::default();
        let initial = Arc::new(Value::List([1, 2, 3].into_iter()
            .map(|n| Value::Fixed64(Fixed64::from_i64(n))).collect()));
        // Supply a lexical name rather than initializing the world's 채비.
        // Both names deliberately own the same allocation at entry.
        for name in ["위치", "어제위치"] {
            locals.0.insert(name.into(), Arc::clone(&initial));
            context.declare_binding_type(name, &TypeRef::Named("차림".into()));
        }
        assert!(!context.resource_exists("위치"));
        super::statement_execution::LOCAL_CELL_COMMITS.with(|counter| counter.set(Some(0)));
        context.eval_body_unscoped(&mut locals, body).unwrap();
        super::statement_execution::LOCAL_CELL_COMMITS.with(|counter| assert_eq!(counter.get(), Some(2)));
        assert!(context.aborted);
        assert!(locals.1.is_empty());
        for name in ["위치", "어제위치"] {
            assert!(Arc::ptr_eq(locals.lookup(name).unwrap(), &initial));
            assert_eq!(locals.get(name), Some(initial.as_ref()));
        }
        assert_eq!(initial.as_ref(), &Value::List(vec![
            Value::Fixed64(Fixed64::from_i64(1)), Value::Fixed64(Fixed64::from_i64(2)),
            Value::Fixed64(Fixed64::from_i64(3)),
        ]));
    }

    #[test]
    fn a_later_failed_cell_write_keeps_the_previous_madi_and_its_record() {
        let text = "채비 { 위치 := 차림[1, 2, 3]. 차례 := 0. }. (매마디)마다 { 새위치 := 위치. 어제위치 := 새위치. 새위치[0] <- 10. 위치 <- 새위치. 어제위치 보여주기. 차례 <- 차례 + 1. (차례 > 1)이면 { 새위치[차례 + 3] <- 9. }. }.";
        let program = DdnProgram::from_v25_source(text, "cell-rollback.ddn").unwrap();
        let mut runner = DdnRunner::new(program, DEFAULT_UPDATE_NAME);
        let mut world = DetNuri::new();
        let mut input = empty_input();
        let defaults = HashMap::new();
        let first = runner.run_update_diagnostic(world.world(), &input, &defaults).unwrap();
        assert_eq!(first.display_outputs[0].text, "차림[1, 2, 3]");
        world.apply_patch(&first.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
        let before = world.world().state_hash();
        let resources = crate::runtime_surface::serialize_world_resources(world.world());
        let record = format!("{:?}", first.patch.ops);
        let work = first.work_cost.counters.clone();
        input.tick_id += 1;
        assert!(runner.run_update_diagnostic(world.world(), &input, &defaults).is_err());
        assert_eq!(world.world().state_hash(), before);
        assert_eq!(crate::runtime_surface::serialize_world_resources(world.world()), resources);
        assert_eq!(format!("{:?}", first.patch.ops), record);
        assert_eq!(first.work_cost.counters, work);
    }

    #[test]
    fn pg_cli_selection_place_rebinds_the_root_once() {
        let source = r#"검산:움직씨 := {
    목록:(바른수)차림 := 차림[1, 2, 3].
    목록[1] <- 9.
    목록 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(source, "selection_place.ddn")
            .expect("current selection source parses");
        let mut runner = DdnRunner::new(program, "검산");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("indexed replacement executes");
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("successful show must publish the output log");
        };
        let RuntimeValue::Map(entry) = entries.first().expect("one output entry") else {
            panic!("output entry must be a map");
        };
        let text = entry
            .values()
            .find(|field| matches!(&field.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|field| match &field.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("차림[1, 9, 3]"));
    }

    #[test]
    fn pg_cli_selection_place_failure_has_no_partial_root_or_output_publication() {
        let source = r#"검산:움직씨 := {
    목록:(바른수)차림 := 차림[1, 2, 3].
    목록[3] <- 9.
    목록 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(source, "selection_place_range.ddn")
            .expect("current selection source parses");
        let mut runner = DdnRunner::new(program, "검산");
        let world = NuriWorld::new();
        let error = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("out-of-range indexed replacement must fail closed"),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains("CHARIM_INDEX_OUT_OF_RANGE"),
            "unexpected selection failure: {}",
            error
        );
        assert!(world.get_resource_value("목록").is_none());
        assert!(world.get_resource_value("output_log").is_none());
    }

    #[test]
    fn v25_typed_legacy_equals_fails_before_runtime_state_exists() {
        let script = "계산:움직씨 := {\n    값:수 = 1.\n}\n";
        let error = match DdnProgram::from_v25_source(script, "pc01_typed_legacy_equals.ddn") {
            Ok(_) => panic!("typed legacy equals must fail before a runtime program exists"),
            Err(error) => error,
        };
        assert!(error.contains("E_V25_DEFINITION_MIGRATION_REQUIRED"));
    }

    #[test]
    fn pg_cli_rd406_named_single_expression_callable_runs_and_checks_its_result_type() {
        let source = r#"자리번호 (가로:셈수, 세로:셈수 --> 셈수) := 세로 * 10 + 가로.

검산:움직씨 := {
    ((4 셈수로), (3 셈수로)) 자리번호 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(source, "pg_cli_pure_callable.ddn")
            .expect("named callable source parses through the shared runtime frontdoor");
        let mut runner = DdnRunner::new(program, "검산");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("typed named callable executes");
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("successful show must publish the output log");
        };
        let RuntimeValue::Map(entry) = entries.first().expect("one output entry") else {
            panic!("output entry must be a map");
        };
        let text = entry
            .values()
            .find(|field| matches!(&field.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|field| match &field.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("34.0"));

        let wrong_result = r#"자리번호 (가로:셈수 --> 셈수) := "글".
검산:움직씨 := { ((4 셈수로)) 자리번호 보여주기. }
"#;
        let program = DdnProgram::from_v25_source(wrong_result, "pg_cli_pure_callable_bad.ddn")
            .expect("result type failure reaches the runtime boundary");
        let mut runner = DdnRunner::new(program, "검산");
        let world = NuriWorld::new();
        let error = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("wrong typed callable result must fail closed"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("자리번호 결과"));
        assert!(world.get_resource_value("output_log").is_none());
    }

    #[test]
    fn pg_cli_result_flow_updates_a_selection_only_after_the_candidate_is_ready() {
        let source = r#"검산:움직씨 := {
    판:(바른수)차림 := 차림[0, 0].
    1 -> 판[0].
    판 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(source, "pg_cli_result_flow.ddn")
            .expect("result-flow source parses through the shared runtime frontdoor");
        let mut runner = DdnRunner::new(program, "검산");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("a valid immutable selection replacement runs");
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("successful result-flow show must publish one output entry");
        };
        let RuntimeValue::Map(entry) = entries.first().expect("one output entry") else {
            panic!("output entry must be a map");
        };
        let text = entry
            .values()
            .find(|field| matches!(&field.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|field| match &field.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("차림[1, 0]"));

        let invalid = r#"검산:움직씨 := {
    판:(바른수)차림 := 차림[0].
    1 -> 판[2].
    판 보여주기.
}
"#;
        let program = DdnProgram::from_v25_source(invalid, "pg_cli_result_flow_bounds.ddn")
            .expect("invalid index is a runtime candidate failure, not parser lowering");
        let mut runner = DdnRunner::new(program, "검산");
        let world = NuriWorld::new();
        let error = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("out-of-range result-flow must fail closed"),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains("FATAL:CHARIM_INDEX_OUT_OF_RANGE"),
            "unexpected result-flow failure: {error}"
        );
        assert!(world.get_resource_value("output_log").is_none());
    }

    #[test]
    fn raw_ddn_simplify_rejects_definedness_losing_cancellation() {
        let source = r#"
정의역검산:움직씨 = {
  결과 <- ((#ascii) 수식{(x^2 - 1)/(x - 1)}) 정리하기.
  결과 보여주기.
}
"#;
        let program = DdnProgram::from_source(source, "definedness_containment.ddn")
            .expect("raw DDN fixture must parse");
        let mut runner = DdnRunner::new(program, "정의역검산");
        let world = NuriWorld::new();
        let error = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("정리하기가 전제 없이 정의역을 축소하면 안 됨"),
            Err(error) => error,
        };
        assert!(
            error.contains("E_SYMBOLIC_DEFINEDNESS_OBLIGATION_REQUIRED"),
            "unexpected raw DDN error: {}",
            error
        );
    }

    fn extract_fixed(resources: &HashMap<String, RuntimeValue>, key: &str) -> Fixed64 {
        match resources.get(key) {
            Some(RuntimeValue::Fixed64(value)) => *value,
            Some(other) => panic!("{} must be Fixed64, got {:?}", key, other),
            None => panic!("{} missing", key),
        }
    }

    fn foreach_fixture(body_source: &str) -> (DdnProgram, Stmt) {
        let source = format!(
            r#"
매틱:움직씨 = {{
  (항목) 대상에 대해 {{
    {body_source}
  }}.
}}
"#
        );
        let program = DdnProgram::from_source(&source, "foreach_scope_fixture.ddn").expect("parse");
        let seed = program.functions.get("매틱").expect("매틱 seed");
        let stmt = seed
            .body
            .as_ref()
            .expect("매틱 body")
            .stmts
            .first()
            .expect("foreach statement")
            .clone();
        assert!(matches!(stmt, Stmt::ForEach { .. }));
        (program, stmt)
    }

    fn foreach_error_fixture() -> (DdnProgram, Stmt) {
        foreach_fixture("없는값 보여주기.")
    }

    fn foreach_call_error_fixture() -> (DdnProgram, Stmt) {
        let source = r#"
실패:움직씨 = {
  없는값 보여주기.
}

매틱:움직씨 = {
  (항목) 대상에 대해 {
    () 실패.
  }.
}
"#;
        let program =
            DdnProgram::from_source(source, "foreach_scope_call_error.ddn").expect("parse");
        let stmt = program.functions["매틱"].body.as_ref().expect("body").stmts[0].clone();
        (program, stmt)
    }

    fn foreach_error_locals() -> ValueBindings {
        ValueBindings::from([
            (
                "대상".to_string(),
                RuntimeValue::List(vec![
                    RuntimeValue::String("첫째".to_string()),
                    RuntimeValue::String("둘째".to_string()),
                ]),
            ),
            ("항목".to_string(), RuntimeValue::String("바깥".to_string())),
        ])
    }

    fn assignment_stmt_fixture(assignment: &str, function_body: &str) -> (DdnProgram, Stmt) {
        let source = format!(
            r#"
원천:셈씨 = {{
  {function_body}
}}.

매틱:움직씨 = {{
  {assignment}
}}.
"#
        );
        let program = DdnProgram::from_source(&source, "assignment_arrow_fixture.ddn")
            .expect("assignment fixture parse");
        let stmt = program.functions["매틱"]
            .body
            .as_ref()
            .expect("매틱 body")
            .stmts[0]
            .clone();
        assert!(matches!(stmt, Stmt::Mutate { .. }));
        (program, stmt)
    }

    #[test]
    fn bidirectional_assignment_has_same_shared_runtime_state() {
        let left_source = "채비 { 값:수 <- 0. }.\n값 <- 3.\n";
        let right_source = "채비 { 값:수 <- 0. }.\n3 -> 값.\n";
        let mut left = DdnRunner::new(
            DdnProgram::from_source(left_source, "assignment_left.ddn").expect("left parse"),
            "매틱",
        );
        let mut right = DdnRunner::new(
            DdnProgram::from_source(right_source, "assignment_right.ddn").expect("right parse"),
            "매틱",
        );
        let world = NuriWorld::new();
        let left_output = left
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("left run");
        let right_output = right
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("right run");
        assert_eq!(left_output.resources, right_output.resources);
        assert_eq!(
            extract_fixed(&right_output.resources, "값"),
            Fixed64::from_i64(3)
        );
    }

    #[test]
    fn right_assignment_evaluates_source_once_in_shared_runtime() {
        let (program, stmt) =
            assignment_stmt_fixture("() 원천 -> 값.", "횟수 <- 횟수 + 1.\n  3 돌려줘.");
        let world = NuriWorld::new();
        let defaults = HashMap::from([("횟수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO))]);
        let mut ctx = EvalContext::new(
            &program,
            &world,
            &defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut locals = ValueBindings::from([
            ("횟수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO)),
            ("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO)),
        ]);
        ctx.eval_stmt(&mut locals, &stmt)
            .expect("right assignment run");
        assert_eq!(
            ctx.resources.get("횟수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1)))
        );
        assert_eq!(
            locals.get("값"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(3)))
        );
    }

    #[test]
    fn bidirectional_assignment_source_failure_is_atomic_in_shared_runtime() {
        for assignment in ["값 <- () 원천.", "() 원천 -> 값."] {
            let (program, stmt) =
                assignment_stmt_fixture(assignment, "횟수 <- 횟수 + 1.\n  없는값 돌려줘.");
            let world = NuriWorld::new();
            let defaults =
                HashMap::from([("횟수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO))]);
            let mut ctx = EvalContext::new(
                &program,
                &world,
                &defaults,
                None,
                InputState::new(0, 0),
                0,
                0,
                None,
            );
            let mut locals = ValueBindings::from([
                ("횟수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO)),
                ("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO)),
            ]);
            let err = match ctx.eval_stmt(&mut locals, &stmt) {
                Err(err) => err,
                Ok(_) => panic!("failing source must fail assignment"),
            };
            assert!(err.to_string().contains("없는값"), "{err}");
            assert!(!ctx.resources.contains_key("횟수"));
            assert!(ctx.patch_ops.is_empty());
            assert_eq!(
                locals.get("값"),
                Some(&RuntimeValue::Fixed64(Fixed64::ZERO))
            );
        }
    }

    #[test]
    fn foreach_body_error_restores_shadowed_binding_in_flow_runtime() {
        let (program, stmt) = foreach_error_fixture();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(
            &program,
            &world,
            &defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut locals = foreach_error_locals();

        let err = match ctx.eval_stmt(&mut locals, &stmt) {
            Err(err) => err,
            Ok(_) => panic!("foreach body must preserve the original error"),
        };

        assert!(err.to_string().contains("없는값"), "{err}");
        assert_eq!(
            locals.get("항목"),
            Some(&RuntimeValue::String("바깥".to_string()))
        );
    }

    #[test]
    fn natural_iteration_current_item_runs_through_existing_foreach_runtime() {
        let source = r#"
채비 { 목록:(바른수)차림 := 차림[1, 2, 3]. 합:바른수 := 0. }.
(값:바른수) 누적:움직씨 := {
  합 <- 합 + 값.
}.

매틱:움직씨 := {

  목록마다 {
    () 누적하기.
  }.
}.
"#;
        let program = DdnProgram::from_v25_source(source, "natural_iteration_runtime.ddn")
            .unwrap_or_else(|err| {
                let prepared = crate::preprocess::preprocess_source_for_parse(source)
                    .unwrap_or_else(|pre_err| format!("preprocess failed: {pre_err}"));
                panic!("shared parser must lower natural iteration: {err}\n--- prepared ---\n{prepared}")
            });
        assert!(program.canonical_ddn().contains("(목록:바른수) 목록에 대해"));
        assert!(program.canonical_ddn().contains("(목록):값 누적"));
        assert!(!program.canonical_ddn().contains("목록마다"));

        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("natural iteration runtime");
        let sum=exact_numeric_from_value(&output.resources["합"]).unwrap().unwrap();
        assert_eq!(sum.value, BigRational::from_integer(6.into()));
        assert!(matches!(
            output.resources.get("목록"),
            Some(RuntimeValue::List(values)) if values.len() == 3
        ));
    }

    #[test]
    fn foreach_iterable_expression_is_observably_evaluated_once() {
        let source = r#"
() 목록생성:셈씨 = {
  "ITERABLE_EVAL" 보여주기.
  평가횟수 <- 평가횟수 + 1.
  목록 돌려줘.
}

매틱:움직씨 = {
  채비 {
    평가횟수:수 <- 0.
    합:수 <- 0.
    목록:(수)차림 <- (1, 2, 3) 차림.
  }.
  (항목:수) () 목록생성하기에 대해 {
    합 <- 합 + 항목.
  }.
}
"#;
        let program = DdnProgram::from_source(source, "foreach_iterable_once.ddn")
            .expect("observable iterable expression");
        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("foreach iterable execution");
        assert_eq!(
            extract_fixed(&output.resources, "평가횟수"),
            Fixed64::from_i64(1)
        );
        assert_eq!(extract_fixed(&output.resources, "합"), Fixed64::from_i64(6));
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("output_log must be list");
        };
        let marker_count = entries
            .iter()
            .filter(|entry| {
                let RuntimeValue::Map(map) = entry else {
                    return false;
                };
                map.values().any(|entry| {
                    matches!(&entry.key, RuntimeValue::String(key) if key == "text")
                        && matches!(&entry.value, RuntimeValue::String(value) if value == "ITERABLE_EVAL")
                })
            })
            .count();
        assert_eq!(marker_count, 1, "iterable expression must emit once");
    }

    #[test]
    fn natural_iteration_handles_zero_one_and_1001_items_without_a_second_runtime_path() {
        for count in [0_i64, 1, 1001] {
            let items = (1..=count)
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let source = format!(
                r#"
(값:수) 누적:움직씨 = {{
  합 <- 합 + 값.
}}

매틱:움직씨 = {{
  채비 {{
    목록:(수)차림 <- ({items}) 차림.
    합:수 <- 0.
  }}.
  목록마다 {{ () 누적하기. }}.
}}
"#
            );
            let program = DdnProgram::from_source(&source, "natural_iteration_cardinality.ddn")
                .unwrap_or_else(|err| panic!("count={count}: {err}"));
            let mut runner = DdnRunner::new(program, "매틱");
            let output = runner
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
                .unwrap_or_else(|err| panic!("count={count}: {err}"));
            let expected = count * (count + 1) / 2;
            assert_eq!(
                extract_fixed(&output.resources, "합"),
                Fixed64::from_i64(expected),
                "count={count}"
            );
            assert!(matches!(
                output.resources.get("목록"),
                Some(RuntimeValue::List(values)) if values.len() == count as usize
            ));
        }
    }

    #[test]
    fn foreach_body_error_restores_shadowed_binding_in_value_runtime() {
        let (program, stmt) = foreach_error_fixture();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(
            &program,
            &world,
            &defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut locals = foreach_error_locals();

        let err = match ctx.eval_stmt_for_value(&mut locals, &stmt) {
            Err(err) => err,
            Ok(_) => panic!("foreach body must preserve the original error"),
        };

        assert!(err.to_string().contains("없는값"), "{err}");
        assert_eq!(
            locals.get("항목"),
            Some(&RuntimeValue::String("바깥".to_string()))
        );
    }

    #[test]
    fn foreach_body_call_error_restores_shadowed_binding_in_both_eval_paths() {
        for value_path in [false, true] {
            let (program, stmt) = foreach_call_error_fixture();
            let world = NuriWorld::new();
            let defaults = HashMap::new();
            let mut ctx = EvalContext::new(
                &program,
                &world,
                &defaults,
                None,
                InputState::new(0, 0),
                0,
                0,
                None,
            );
            let mut locals = foreach_error_locals();

            let err = if value_path {
                match ctx.eval_stmt_for_value(&mut locals, &stmt) {
                    Err(err) => err,
                    Ok(_) => panic!("call error must propagate from value path"),
                }
            } else {
                match ctx.eval_stmt(&mut locals, &stmt) {
                    Err(err) => err,
                    Ok(_) => panic!("call error must propagate from flow path"),
                }
            };

            assert!(err.to_string().contains("없는값"), "{err}");
            assert_eq!(
                locals.get("항목"),
                Some(&RuntimeValue::String("바깥".to_string()))
            );
        }
    }

    #[test]
    fn failed_foreach_run_keeps_world_hash_and_returns_no_committed_output() {
        let (program, _) = foreach_call_error_fixture();
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let before_hash = world.state_hash();
        let defaults = HashMap::from([
            (
                "대상".to_string(),
                RuntimeValue::List(vec![RuntimeValue::String("첫째".to_string())]),
            ),
            ("항목".to_string(), RuntimeValue::String("바깥".to_string())),
        ]);

        let first = runner.run_update(&world, &empty_input(), &defaults);
        assert!(
            first.is_err(),
            "failed foreach must not return a patch or receipt"
        );
        assert_eq!(world.state_hash(), before_hash);

        let second = runner.run_update(&world, &empty_input(), &defaults);
        assert!(
            second.is_err(),
            "rerun must fail again without stale success"
        );
        assert_eq!(world.state_hash(), before_hash);
    }

    #[test]
    fn foreach_scope_restores_or_removes_binding_for_container_matrix() {
        let containers = vec![
            ("empty_list", RuntimeValue::List(Vec::new())),
            (
                "single_list",
                RuntimeValue::List(vec![RuntimeValue::String("하나".to_string())]),
            ),
            (
                "multi_list",
                RuntimeValue::List(vec![
                    RuntimeValue::String("하나".to_string()),
                    RuntimeValue::String("둘".to_string()),
                ]),
            ),
            (
                "set",
                RuntimeValue::Set(BTreeMap::from([
                    ("a".to_string(), RuntimeValue::String("하나".to_string())),
                    ("b".to_string(), RuntimeValue::String("둘".to_string())),
                ])),
            ),
            (
                "map",
                RuntimeValue::Map(BTreeMap::from([
                    (
                        "a".to_string(),
                        ddonirang_lang::runtime::MapEntry {
                            key: RuntimeValue::String("a".to_string()),
                            value: RuntimeValue::String("하나".to_string()),
                        },
                    ),
                    (
                        "b".to_string(),
                        ddonirang_lang::runtime::MapEntry {
                            key: RuntimeValue::String("b".to_string()),
                            value: RuntimeValue::String("둘".to_string()),
                        },
                    ),
                ])),
            ),
        ];

        for (name, container) in containers {
            for had_outer_binding in [false, true] {
                let (program, stmt) = foreach_fixture("항목 보여주기.");
                let world = NuriWorld::new();
                let defaults = HashMap::new();
                let mut ctx = EvalContext::new(
                    &program,
                    &world,
                    &defaults,
                    None,
                    InputState::new(0, 0),
                    0,
                    0,
                    None,
                );
                let mut locals = ValueBindings::from([("대상".to_string(), container.clone())]);
                if had_outer_binding {
                    locals.insert("항목".to_string(), RuntimeValue::String("바깥".to_string()));
                }

                match ctx.eval_stmt(&mut locals, &stmt) {
                    Ok(FlowControl::Continue) => {}
                    _ => panic!("{name}: normal foreach must continue"),
                }
                if had_outer_binding {
                    assert_eq!(
                        locals.get("항목"),
                        Some(&RuntimeValue::String("바깥".to_string())),
                        "{name}"
                    );
                } else {
                    assert!(!locals.contains_key("항목"), "{name}");
                }
            }
        }
    }

    #[test]
    fn foreach_scope_restores_binding_for_flow_matrix() {
        for (name, body) in [
            ("normal", "항목 보여주기."),
            ("continue", "건너뛰기."),
            ("break", "멈추기."),
            ("return", "항목 되돌림."),
        ] {
            let (program, stmt) = foreach_fixture(body);
            let world = NuriWorld::new();
            let defaults = HashMap::new();
            let mut ctx = EvalContext::new(
                &program,
                &world,
                &defaults,
                None,
                InputState::new(0, 0),
                0,
                0,
                None,
            );
            let mut locals = foreach_error_locals();

            let result = ctx.eval_stmt(&mut locals, &stmt);
            assert!(result.is_ok(), "{name}: foreach must preserve flow");
            assert_eq!(
                locals.get("항목"),
                Some(&RuntimeValue::String("바깥".to_string())),
                "{name}"
            );
        }
    }

    #[test]
    fn foreach_scope_removes_new_binding_after_body_error() {
        let (program, stmt) = foreach_error_fixture();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(
            &program,
            &world,
            &defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut locals = ValueBindings::from([(
            "대상".to_string(),
            RuntimeValue::List(vec![RuntimeValue::String("첫째".to_string())]),
        )]);

        assert!(ctx.eval_stmt(&mut locals, &stmt).is_err());
        assert!(!locals.contains_key("항목"));
    }

    #[test]
    fn foreach_scope_does_not_create_binding_for_invalid_iterable() {
        let (program, stmt) = foreach_fixture("항목 보여주기.");
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(
            &program,
            &world,
            &defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut locals = ValueBindings::from([(
            "대상".to_string(),
            RuntimeValue::String("순회불가".to_string()),
        )]);

        assert!(ctx.eval_stmt(&mut locals, &stmt).is_err());
        assert!(!locals.contains_key("항목"));
    }

    #[test]
    fn foreach_scope_restores_binding_after_abort() {
        let (program, stmt) =
            foreach_fixture("{ 거짓 }인것 바탕으로(물림) 아니면 {\n      없음.\n    }.");
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(
            &program,
            &world,
            &defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut locals = foreach_error_locals();

        assert!(ctx.eval_stmt(&mut locals, &stmt).is_ok());
        assert!(ctx.aborted);
        assert_eq!(
            locals.get("항목"),
            Some(&RuntimeValue::String("바깥".to_string()))
        );
    }

    #[test]
    fn nested_foreach_error_restores_same_name_and_distinct_outer_bindings() {
        for (outer_name, inner_name) in [("항목", "항목"), ("바깥항목", "안쪽항목")] {
            let source = format!(
                r#"
매틱:움직씨 = {{
  ({outer_name}) 바깥대상에 대해 {{
    ({inner_name}) 안쪽대상에 대해 {{
      없는값 보여주기.
    }}.
  }}.
}}
"#
            );
            let program =
                DdnProgram::from_source(&source, "nested_foreach_scope_error.ddn").expect("parse");
            let stmt = program.functions["매틱"].body.as_ref().expect("body").stmts[0].clone();
            let world = NuriWorld::new();
            let defaults = HashMap::new();
            let mut ctx = EvalContext::new(
                &program,
                &world,
                &defaults,
                None,
                InputState::new(0, 0),
                0,
                0,
                None,
            );
            let mut locals = ValueBindings::from([
                (
                    "바깥대상".to_string(),
                    RuntimeValue::List(vec![RuntimeValue::String("바깥현재".to_string())]),
                ),
                (
                    "안쪽대상".to_string(),
                    RuntimeValue::List(vec![RuntimeValue::String("안쪽현재".to_string())]),
                ),
                (
                    outer_name.to_string(),
                    RuntimeValue::String("바깥원본".to_string()),
                ),
                (
                    inner_name.to_string(),
                    RuntimeValue::String("안쪽원본".to_string()),
                ),
            ]);
            if outer_name == inner_name {
                locals.insert(
                    outer_name.to_string(),
                    RuntimeValue::String("공유원본".to_string()),
                );
            }

            assert!(ctx.eval_stmt(&mut locals, &stmt).is_err());
            if outer_name == inner_name {
                assert_eq!(
                    locals.get(outer_name),
                    Some(&RuntimeValue::String("공유원본".to_string()))
                );
            } else {
                assert_eq!(
                    locals.get(outer_name),
                    Some(&RuntimeValue::String("바깥원본".to_string()))
                );
                assert_eq!(
                    locals.get(inner_name),
                    Some(&RuntimeValue::String("안쪽원본".to_string()))
                );
            }
        }
    }

    fn linear_inequality_test_condition(body: &str, compare: &str, boundary: i64) -> RuntimeValue {
        let mut fields = BTreeMap::new();
        fields.insert(
            "식".to_string(),
            RuntimeValue::Formula(Formula {
                raw: body.to_string(),
                dialect: FormulaDialect::Ascii,
                explicit_tag: true,
            }),
        );
        fields.insert(
            "비교".to_string(),
            RuntimeValue::String(compare.to_string()),
        );
        fields.insert(
            "경계".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(boundary)),
        );
        RuntimeValue::Pack(fields)
    }

    #[test]
    fn double_arrow_is_rendezvous_and_never_dispatches_legacy_async_handler() {
        let script = r#"
채비 {
  받은:글 <- "".
}.

(값:수) 첫알림:알림씨 = {
  없음.
}

관제탑:임자 = {
  첫알림을 받으면 {
    받은 <- "ok".
  }.
}

매틱:움직씨 = {
  ((값=1) 첫알림) ~~> 관제탑.
}
"#;
        let program = DdnProgram::from_source(script, "imja_signal.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("받은".to_string(), RuntimeValue::String(String::new()));
        let error = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("rendezvous runtime remains product-open"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("E_RENDEZVOUS_PRODUCT_OPEN"));
    }

    #[test]
    fn successor_async_send_uses_exactly_one_endpoint_route() {
        let script = r#"
채비 {
  받은:글 <- "".
}.

(값:수) 첫알림:알림씨 = { 없음. }

관제탑:임자 = {
  (받은알림:첫알림)를 받으면 { 받은 <- "async-ok". }.
}

매틱:움직씨 = {
  (철수)의 ((값=1) 첫알림) ~> 관제탑.
}
"#;
        let program = DdnProgram::from_source(script, "successor_async_one.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("받은".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("받은"),
            Some(&RuntimeValue::String("async-ok".to_string()))
        );
    }

    #[test]
    fn a3_rd293_signal_payload_checks_declared_pin_before_reaction() {
        // A3-P4: typed alert admission is independent of whether a provider reads it.
        let source = r#"
(값:바른수) 첫알림:알림씨 := { 없음. }.
관제탑:임자 := {
  (받은:첫알림) 첫반응:움직씨 {첫알림을 받으면} := { 성공 <- 7. }.
}.
매틱:움직씨 := { (철수)의 ((값=3) 첫알림) ~> 관제탑. }.
"#;
        let run = |text: &str| {
            let program = DdnProgram::from_v25_source(text, "알림씨_받는자리.ddn")?;
            DdnRunner::new(program, "매틱").run_update(
                &NuriWorld::new(), &empty_input(), &HashMap::new())
        };
        assert_eq!(run(source).unwrap().resources["성공"], Value::Fixed64(Fixed64::from_i64(7)));
        for wrong in ["\"틀린씨\"", "참"] {
            let invalid = source.replace("값=3", &format!("값={wrong}"));
            let error = run(&invalid).err().expect("wrong payload must fail before dispatch");
            assert!(error.contains("E_TYPE_MISMATCH"), "{error}");
        }
        let text_pin = source.replace("값:바른수", "값:글").replace("값=3", "값=\"정상\"");
        assert!(run(&text_pin).is_ok());
        assert!(run(&text_pin.replace("값=\"정상\"", "값=3")).is_err());
    }

    #[test]
    fn a3_rd445_authored_providers_share_snapshot_and_fail_on_conflict() {
        // A3-P4 provisional header placement; actual V25 product parse/run.
        let source=r#"
채비 { 합계:바른수 := 2. 관찰값:바른수 := 0. 수신값:바른수 := 0. }.
(값:바른수) 첫알림:알림씨 := { 없음. }.
관제탑:임자 := {
  (받은:첫알림) 첫반응:움직씨 {첫알림을 받으면} := { 합계 <- 합계 + 받은.값. }.
  (받은:첫알림) 둘반응:움직씨 {첫알림을 받으면} := { 관찰값 <- 합계 + 10. }.
}.
매틱:움직씨 := { (철수)의 ((값=1) 첫알림) ~> 관제탑. }.
"#;
        let defaults=HashMap::from([("합계".into(),Value::Fixed64(Fixed64::from_i64(2))),
            ("관찰값".into(),Value::Fixed64(Fixed64::from_i64(0)))]);
        let run=|text:&str| {
            let program=DdnProgram::from_v25_source(text,"반응.ddn").unwrap();
            DdnRunner::new(program,"매틱").run_update(&NuriWorld::new(),&empty_input(),&defaults)
        };
        let output=run(source).unwrap();
        assert_eq!(output.resources["합계"],Value::Fixed64(Fixed64::from_i64(3)));
        assert_eq!(output.resources["관찰값"],Value::Fixed64(Fixed64::from_i64(12)),"second provider observed first provider's write");
        let repeated=source.replace("합계 <- 합계 + 받은.값.","합계 <- 합계 + 0. 합계 <- 합계 + 받은.값.");
        assert_eq!(run(&repeated).unwrap().resources,output.resources,"one provider's sequential writes are not cross-provider conflicts");
        let conflict=source.replace("관찰값 <- 합계 + 10","합계 <- 합계 + 10");
        assert!(run(&conflict).err().unwrap().contains("E_REACTION_PATCH_CONFLICT"));
        let equal=source.replace("관찰값 <- 합계 + 10","합계 <- 합계 + 받은.값");
        assert!(run(&equal).err().unwrap().contains("E_REACTION_PATCH_CONFLICT"),"equal values are still two writes");
        let printed=source.replace("관찰값 <- 합계 + 10","\"하나\" 보여주기").replace("합계 <- 합계 + 받은.값","\"하나\" 보여주기");
        assert!(run(&printed).is_ok(),"the print log is not an authored resource");
        let failure=source.replace("관찰값 <- 합계 + 10","관찰값 <- 1 / 0");
        assert!(run(&failure).is_err());
        let combined=source.replace("관제탑:임자 := {", "관제탑:임자 := { (받은:첫알림)를 받으면 { 수신값 <- 합계 + 20. }.");
        assert_eq!(run(&combined).unwrap().resources["수신값"],Value::Fixed64(Fixed64::from_i64(22)),"consuming route must see the same settled snapshot as providers");
        let ambiguous=combined.replace("수신값 <- 합계 + 20. }.","수신값 <- 합계 + 20. }. (받은:첫알림)를 받으면 { 없음. }.");
        assert!(run(&ambiguous).err().unwrap().contains("E_ASYNC_ENDPOINT_AMBIGUOUS"));
        for mutation in ["받은 <- 없음.", "받은.값 <- 7.", "받는이 <- \"다른이\"."] {
            let immutable=source.replace("합계 <- 합계 + 받은.값.",mutation);
            assert!(run(&immutable).is_err(), "RD-293 immutable payload/receiver accepted: {mutation}");
        }
        let receiver=source.replace("관찰값 <- 합계 + 10.","수신이름 <- 받는이.");
        assert_eq!(run(&receiver).unwrap().resources["수신이름"],Value::String("관제탑".into()));
    }

    #[test]
    fn successor_async_send_fails_for_zero_and_multiple_routes() {
        let zero = r#"
(값:수) 첫알림:알림씨 = { 없음. }
(값:수) 둘알림:알림씨 = { 없음. }
관제탑:임자 = { (받은알림:둘알림)를 받으면 { 없음. }. }
매틱:움직씨 = { (철수)의 ((값=1) 첫알림) ~> 관제탑. }
"#;
        let program = DdnProgram::from_source(zero, "successor_async_zero.ddn").expect("parse");
        let error = match DdnRunner::new(program, "매틱").run_update(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("zero route must fail"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("E_ASYNC_ENDPOINT_UNHANDLED"));

        let multiple = r#"
(값:수) 첫알림:알림씨 = { 없음. }
관제탑:임자 = {
  (받은알림:첫알림)를 받으면 { 없음. }.
  (받은알림:첫알림)를 받으면 { 없음. }.
}
매틱:움직씨 = { (철수)의 ((값=1) 첫알림) ~> 관제탑. }
"#;
        let program =
            DdnProgram::from_source(multiple, "successor_async_multiple.ddn").expect("parse");
        let error = match DdnRunner::new(program, "매틱").run_update(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("multiple routes must fail"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("E_ASYNC_ENDPOINT_AMBIGUOUS"));
    }

    #[test]
    fn successor_async_error_clears_pending_and_waiting_tail() {
        let source = r#"
관제탑:임자 = {
  (받은수:수)를 받으면 { 받은수 보여주기. }.
}
매틱:움직씨 = { 없음. }
"#;
        let program = DdnProgram::from_source(source, "successor_async_failed_tail.ddn").expect("parse");
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(
            &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
        );
        context.pending_async_signals = LogicalAsyncQueue::with_capacity(2);
        let envelope = |receiver: &str, value: i64| PendingAsyncSignal {
            receiver_name: receiver.to_string(),
            event_kind: "알림".to_string(),
            sender_name: "철수".to_string(),
            event_payload: Value::Fixed64(Fixed64::from_i64(value)),
            source_span: ddonirang_lang::Span { start: 0, end: 0 },
            reaction: 1,
        };
        context.admit_async_envelopes(vec![
            envelope("없는대상", 1),
            envelope("관제탑", 2),
            envelope("관제탑", 3),
        ]);
        assert_eq!(context.pending_async_signals.len(), 2);
        assert_eq!(context.pending_async_signals.waiting_len(), 1);
        let mut locals = ValueBindings::default();
        let error = context.drain_async_queue(&mut locals).expect_err("unknown receiver");
        assert!(error.to_string().contains("E_ASYNC_ENDPOINT_RECEIVER_UNKNOWN"));
        assert!(context.pending_async_signals.is_empty());
        assert!(context.display_outputs.is_empty());

        context.admit_async_envelopes(vec![envelope("관제탑", 4)]);
        context.drain_async_queue(&mut locals).expect("queue accepts a fresh signal");
        assert_eq!(
            context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            vec!["4"],
        );
    }

    #[test]
    fn successor_async_nested_send_runs_at_queue_tail_without_reentry() {
        let script = r#"
채비 { 순서:수 <- 0. }.
(값:수) 첫알림:알림씨 = { 없음. }
(값:수) 둘알림:알림씨 = { 없음. }
관제탑:임자 = {
  (받은알림:첫알림)를 받으면 {
    순서 <- 순서 * 10 + 1.
    ((값=0) 둘알림) ~> 제.
    순서 <- 순서 * 10 + 2.
  }.
  (받은알림:둘알림)를 받으면 { 순서 <- 순서 * 10 + 3. }.
}
매틱:움직씨 = { (철수)의 ((값=1) 첫알림) ~> 관제탑. }
"#;
        let program = DdnProgram::from_source(script, "successor_async_tail.ddn").expect("parse");
        let mut defaults = HashMap::new();
        defaults.insert(
            "순서".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        let output = DdnRunner::new(program, "매틱")
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("순서"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(123)))
        );
    }

    #[test]
    fn successor_async_bounded_full_wait_resumes_fifo_without_drop() {
        let script = r#"
채비 { 순서:수 <- 0. }.
(값:수) 첫알림:알림씨 = { 없음. }
(값:수) 둘알림:알림씨 = { 없음. }
(값:수) 셋알림:알림씨 = { 없음. }
관제탑:임자 = {
  (받은알림:첫알림)를 받으면 {
    순서 <- 순서 * 10 + 1.
    ((값=0) 둘알림) ~> 제.
    ((값=0) 셋알림) ~> 제.
    순서 <- 순서 * 10 + 2.
  }.
  (받은알림:둘알림)를 받으면 { 순서 <- 순서 * 10 + 3. }.
  (받은알림:셋알림)를 받으면 { 순서 <- 순서 * 10 + 4. }.
}
매틱:움직씨 = { (철수)의 ((값=1) 첫알림) ~> 관제탑. }
"#;
        let program = DdnProgram::from_source(script, "successor_async_wait.ddn").expect("parse");
        let mut defaults = HashMap::new();
        defaults.insert(
            "순서".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        let output = DdnRunner::new(program, "매틱")
            .with_async_queue_capacity(1)
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("bounded WAIT resumes");
        assert_eq!(
            output.resources.get("순서"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1234)))
        );
    }

    #[test]
    fn nested_possessive_in_a_message_reaches_the_receiver_in_both_directions() {
        let cases = [
            ("<~ 길이", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. 솔 <~ ((양=((차림[5, 6])의 길이)) 요청). }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "2"),
            ("<~ 합계", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. 솔 <~ ((양=((ㄱ)의 합계)) 요청). }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "11"),
            ("<~ 이름의", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. 솔 <~ ((양=(ㄱ의 길이)) 요청). }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "2"),
            ("<~ 보낸이와 안쪽 의", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. 솔 <~ (다솜)의 ((양=((차림[5, 6])의 길이)) 요청). }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "2"),
            ("<~ 두 겹", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. 솔 <~ ((양=((차림[((차림[5, 6])의 길이), 7])의 합계)) 요청). }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "9"),
            ("~> 길이", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. ((양=((차림[5, 6])의 길이)) 요청) ~> 솔. }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "2"),
            ("~> 보낸이와 안쪽 의", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. (다솜)의 ((양=((차림[5, 6])의 길이)) 요청) ~> 솔. }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "2"),
            ("~> 안쪽 의 없음", r#"(양:바른수) 요청:알림씨 := { 없음. }.
(값:바른수) 물소식:알림씨 := { 없음. }.
솔:임자 := { (받은:요청) 받기:움직씨 {요청을 받으면} := { 받은.양 보여주기. }. }.
다솜:임자 := { (받은:물소식) 접수:움직씨 {물소식을 받으면} := { ㄱ := 차림[5, 6]. ((양=4) 요청) ~> 솔. }. }.
(매마디)마다 { (미리)의 ((값=3) 물소식) ~> 다솜. }.
"#, "4"),
        ];
        for (name, source, expected) in cases {
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "message.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(summary["output_display"]["texts"], serde_json::json!([expected]), "{name}");
        }
    }

    #[test]
    fn successor_sender_filter_matches_exact_identity_and_typed_payload() {
        let script = r#"
채비 { 받은:수 <- 0. }.
관제탑:임자 = {
  철수에게서 (받은수:수)를 받으면 { 받은 <- 받은수. }.
}
매틱:움직씨 = { (철수)의 7 ~> 관제탑. }
"#;
        let program = DdnProgram::from_source(script, "successor_sender_exact.ddn").expect("parse");
        let mut defaults = HashMap::new();
        defaults.insert(
            "받은".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        let output = DdnRunner::new(program, "매틱")
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("exact sender route");
        assert_eq!(
            output.resources.get("받은"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(7)))
        );
    }

    #[test]
    fn successor_sender_filter_mismatch_is_unhandled() {
        let script = r#"
관제탑:임자 = {
  철수에게서 (받은수:수)를 받으면 { 없음. }.
}
매틱:움직씨 = { (영희)의 7 ~> 관제탑. }
"#;
        let program =
            DdnProgram::from_source(script, "successor_sender_mismatch.ddn").expect("parse");
        let error = match DdnRunner::new(program, "매틱").run_update(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("sender mismatch must not deliver"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("E_ASYNC_ENDPOINT_UNHANDLED"));
    }

    #[test]
    fn successor_sender_and_message_type_predicates_select_exactly_one() {
        let script = r#"
채비 { 받은:수 <- 0. }.
관제탑:임자 = {
  철수에게서 (받은수:수)를 받으면 { 받은 <- 1. }.
  영희에게서 (받은수:수)를 받으면 { 받은 <- 2. }.
  철수에게서 (받은글:글)를 받으면 { 받은 <- 3. }.
}
매틱:움직씨 = { (철수)의 7 ~> 관제탑. }
"#;
        let program =
            DdnProgram::from_source(script, "successor_sender_type_matrix.ddn").expect("parse");
        let mut defaults = HashMap::new();
        defaults.insert(
            "받은".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        let output = DdnRunner::new(program, "매틱")
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("one semantic sender/type route");
        assert_eq!(
            output.resources.get("받은"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1)))
        );
    }

    #[test]
    fn successor_owner_context_supplies_sender_identity() {
        let script = r#"
채비 { 받은:수 <- 0. }.
중계소:임자 = {
  철수에게서 (받은수:수)를 받으면 { 받은수 ~> 관제탑. }.
}
관제탑:임자 = {
  중계소에게서 (받은수:수)를 받으면 { 받은 <- 받은수. }.
}
매틱:움직씨 = { (철수)의 7 ~> 중계소. }
"#;
        let program = DdnProgram::from_source(script, "successor_owner_sender.ddn").expect("parse");
        let mut defaults = HashMap::new();
        defaults.insert(
            "받은".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        let output = DdnRunner::new(program, "매틱")
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("owner context sender");
        assert_eq!(
            output.resources.get("받은"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(7)))
        );
    }

    #[test]
    fn successor_historical_receive_hook_is_not_auto_migrated() {
        let script = r#"
(값:수) 첫알림:알림씨 = { 없음. }
관제탑:임자 = { 첫알림을 받으면 { 없음. }. }
매틱:움직씨 = { (철수)의 ((값=1) 첫알림) ~> 관제탑. }
"#;
        let program = DdnProgram::from_source(script, "successor_no_historical_auto_migration.ddn")
            .expect("parse");
        let error = match DdnRunner::new(program, "매틱").run_update(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("historical receive hook must not become a successor route"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("E_ASYNC_ENDPOINT_UNHANDLED"));
    }

    #[test]
    fn successor_top_level_send_without_sender_identity_fails_closed() {
        let script = r#"
관제탑:임자 = { (받은수:수)를 받으면 { 없음. }. }
매틱:움직씨 = { 7 ~> 관제탑. }
"#;
        let program =
            DdnProgram::from_source(script, "successor_sender_missing.ddn").expect("parse");
        let error = match DdnRunner::new(program, "매틱").run_update(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("missing sender identity must fail closed"),
            Err(error) => error,
        };
        assert!(error
            .to_string()
            .contains("E_ASYNC_SENDER_IDENTITY_UNRESOLVED_CANDIDATE"));
    }

    #[test]
    fn top_level_param_override_drives_start_hook() {
        let source = r#"
채비 {
  __wasm_start_once: 수 <- 0.
  초기속도x: 수 <- 8.
}.

(시작)할때 {
  vx <- 초기속도x.
}.

(매마디)마다 {
  x <- vx.
}.
"#;
        let program = DdnProgram::from_source(source, "param_override_start.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut overrides = BTreeMap::new();
        overrides.insert(
            "초기속도x".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(19)),
        );
        let output = runner
            .run_update_with_param_overrides(
                &NuriWorld::new(),
                &empty_input(),
                &HashMap::new(),
                &overrides,
            )
            .expect("run with setup override");
        assert_eq!(
            extract_fixed(&output.resources, "초기속도x"),
            Fixed64::from_i64(19)
        );
        assert_eq!(
            extract_fixed(&output.resources, "vx"),
            Fixed64::from_i64(19)
        );
        assert_eq!(extract_fixed(&output.resources, "x"), Fixed64::from_i64(19));
    }

    #[test]
    fn top_level_setup_initializes_once_across_committed_ticks() {
        let source = r#"
채비 {
  t: 수 <- 0.
}.

(매마디)마다 {
  t <- t + 1.
  t 보여주기.
}.
"#;
        let program = DdnProgram::from_source(source, "setup_once.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut world = DetNuri::new();
        let mut observed = Vec::new();

        for tick_id in 0..3 {
            let mut input = empty_input();
            input.tick_id = tick_id;
            let output = runner
                .run_update(world.world(), &input, &HashMap::new())
                .expect("run update");
            observed.push(extract_fixed(&output.resources, "t"));
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
        }

        assert_eq!(
            observed,
            vec![
                Fixed64::from_i64(1),
                Fixed64::from_i64(2),
                Fixed64::from_i64(3),
            ]
        );
    }

    #[test]
    fn v25_pure_callable_bindings_do_not_leak_to_same_named_world_resources() {
        let source = r#"
(값:바른수) 지역계산:바른수:셈씨 := {
    값 <- 값 + 1.
    임시 := 20.
    임시 <- 임시 + 1.
    지역계산 <- 값 + 임시.
}.
채비 { 값 := 100. 임시 := 300. 결과 := 0. }.
(매마디)마다 { 결과 <- (값=2) 지역계산. }.
"#;
        let program = DdnProgram::from_v25_source(source, "pure_local_resource.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut world = DetNuri::new();
        for tick_id in 0..3 {
            let mut input = empty_input(); input.tick_id = tick_id;
            let output = runner.run_update(world.world(), &input, &HashMap::new()).expect("run");
            assert_eq!(extract_fixed(&output.resources, "결과"), Fixed64::from_i64(24));
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
            let resources = crate::runtime_surface::serialize_world_resources(world.world());
            assert_eq!(resources["fixed64"]["값"], "100");
            assert_eq!(resources["fixed64"]["임시"], "300");
        }
    }

    #[test]
    fn v25_resultless_pure_callable_bindings_remain_local() {
        let source = r#"
(값:바른수) 지역계산:셈씨 := { 값 <- 값 + 1. 임시 := 20. }.
채비 { 값 := 100. 임시 := 300. }.
(매마디)마다 { (값=2) 지역계산. }.
"#;
        let program = DdnProgram::from_v25_source(source, "resultless_local.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut world = DetNuri::new();
        for tick_id in 0..3 {
            let mut input = empty_input(); input.tick_id = tick_id;
            let output = runner.run_update(world.world(), &input, &HashMap::new()).expect("run");
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
            let resources = crate::runtime_surface::serialize_world_resources(world.world());
            assert_eq!(resources["fixed64"]["값"], "100");
            assert_eq!(resources["fixed64"]["임시"], "300");
        }
    }

    #[test]
    fn v25_result_flow_to_ordinary_pin_is_not_world_alias() {
        let source = r#"
(판:(바른수)차림) 지역계산:바른수:셈씨 := { 7 -> 판[0]. 지역계산 <- 판[0]. }.
채비 { 판 := 차림[100,300]. 결과 := 0. }.
(매마디)마다 { 결과 <- (판=차림[2,3]) 지역계산. }.
"#;
        let program = DdnProgram::from_v25_source(source, "resultflow_local.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut world = DetNuri::new();
        for tick_id in 0..3 {
            let mut input = empty_input(); input.tick_id = tick_id;
            let output = runner.run_update(world.world(), &input, &HashMap::new()).expect("run");
            assert_eq!(extract_fixed(&output.resources, "결과"), Fixed64::from_i64(7));
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
            let resources = crate::runtime_surface::serialize_world_resources(world.world());
            assert_eq!(resources["value_json"]["판"][0].as_f64(), Some(100.0));
            assert_eq!(resources["value_json"]["판"][1].as_f64(), Some(300.0));
        }
    }

    #[test]
    fn v25_definition_binding_initializes_top_level_state_for_periodic_hook() {
        let source = r#"
채비 {
  t: 바른수 := 0.
}.

(매마디)마다 {
  t <- t + 1.
}.
"#;
        let program = DdnProgram::from_v25_source(source, "v25_definition_hook.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut world = DetNuri::new();
        let mut observed = Vec::new();

        for tick_id in 0..3 {
            let mut input = empty_input();
            input.tick_id = tick_id;
            let output = runner
                .run_update(world.world(), &input, &HashMap::new())
                .expect("run periodic hook");
            observed.push(extract_fixed(&output.resources, "t"));
            let mut sink = ddonirang_core::signals::VecSignalSink::default();
            world.apply_patch(&output.patch, tick_id, &mut sink);
        }

        assert_eq!(
            observed,
            vec![
                Fixed64::from_i64(1),
                Fixed64::from_i64(2),
                Fixed64::from_i64(3),
            ]
        );
    }

    fn contract_diag_events(output: &DdnRunOutput) -> Vec<&DiagEvent> {
        output
            .patch
            .ops
            .iter()
            .filter_map(|op| match op {
                PatchOp::EmitSignal {
                    signal: Signal::Diag { event },
                    ..
                } if event.rule_id == "L0-CONTRACT-01" => Some(event),
                _ => None,
            })
            .collect()
    }

    fn assertion_diag_events(output: &DdnRunOutput) -> Vec<&DiagEvent> {
        output
            .patch
            .ops
            .iter()
            .filter_map(|op| match op {
                PatchOp::EmitSignal {
                    signal: Signal::Diag { event },
                    ..
                } if event.rule_id == "L1-ASSERT-01" => Some(event),
                _ => None,
            })
            .collect()
    }

    fn state_transition_diag_events(output: &DdnRunOutput) -> Vec<&DiagEvent> {
        output
            .patch
            .ops
            .iter()
            .filter_map(|op| match op {
                PatchOp::EmitSignal {
                    signal: Signal::Diag { event },
                    ..
                } if event.rule_id == "L1-STATE-01" => Some(event),
                _ => None,
            })
            .collect()
    }

    fn numeric_diag_events(output: &DdnRunOutput) -> Vec<&DiagEvent> {
        output
            .patch
            .ops
            .iter()
            .filter_map(|op| match op {
                PatchOp::EmitSignal {
                    signal: Signal::Diag { event },
                    ..
                } if event.rule_id == NUMERIC_DIAG_RULE_ID_FACTOR_DECOMP_DEFERRED => Some(event),
                _ => None,
            })
            .collect()
    }

    fn numeric_factor_route_summary_diag_events(output: &DdnRunOutput) -> Vec<&DiagEvent> {
        output
            .patch
            .ops
            .iter()
            .filter_map(|op| match op {
                PatchOp::EmitSignal {
                    signal: Signal::Diag { event },
                    ..
                } if event.rule_id == NUMERIC_DIAG_RULE_ID_FACTOR_ROUTE_SUMMARY => Some(event),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn from_source_rejects_legacy_header_frontdoor() {
        let source = "#이름: legacy\nx <- 1.\n";
        let err = match DdnProgram::from_source(source, "legacy_header.ddn") {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_FRONTDOOR_LEGACY_HEADER_FORBIDDEN"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn from_source_rejects_legacy_boim_surface_frontdoor() {
        let source = "보임 {\n  x: 1.\n}.\n";
        let err = match DdnProgram::from_source(source, "boim.ddn") {
            Ok(_) => panic!("legacy must fail"),
            Err(err) => err,
        };
        assert!(err.contains("E_BOIM_LEGACY_REMOVED"), "{err}");
    }

    #[test]
    fn setting_madi_is_extracted_from_program() {
        let source = r#"
설정 {
  제목: 마디수_시험.
  마디수: 3.
}.

채비 {
  t: 수 <- 0.
}.
"#;
        let program = DdnProgram::from_source(source, "<test>").expect("program");
        assert_eq!(program.configured_madi(), Some(3));
    }

    #[test]
    fn setting_madi_rejects_non_positive_value() {
        let source = r#"
설정 {
  마디수: 0.
}.

채비 {
  t: 수 <- 0.
}.
"#;
        let err = match DdnProgram::from_source(source, "<test>") {
            Ok(_) => panic!("bad madi must fail"),
            Err(err) => err,
        };
        assert!(err.contains("E_SETTING_MADI_BAD_VALUE"), "{err}");
    }

    #[test]
    fn from_source_accepts_decl_item_maegim_suffix_frontdoor() {
        let source = r#"
매틱:움직씨 = {
  채비 {
    데이터길이:수 <- (12) 매김 {
      범위: 4..40.
      간격: 1.
    }.
  }.
}.
"#;
        let _program = DdnProgram::from_source(source, "decl_item_maegim.ddn")
            .expect("decl item maegim must parse");
    }

    #[test]
    fn from_source_accepts_legacy_bogae_draw_shorthand_frontdoor() {
        let source = r#"
채비 {
  데이터길이:수 <- (12) 매김 {
    범위: 4..40.
    간격: 1.
  }.
}.

(시작)할때 {
  t <- 0.
}.

(매마디)마다 {
  t <- t + 1.
}.

보개로 그려.
"#;
        let _program = DdnProgram::from_source(source, "legacy_bogae_draw_frontdoor.ddn")
            .expect("legacy bogae draw shorthand must parse");
    }

    #[test]
    fn keyboard_alias_resources_track_hold_press_release() {
        let script = r#"
매틱:움직씨 = {
}.
"#;
        let program = DdnProgram::from_source(script, "keyboard_alias_flags.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults = HashMap::new();

        let mut first = empty_input();
        first.keys_pressed = KEY_A;
        first.last_key_name = "ArrowLeft".to_string();
        let first_out = runner
            .run_update(&world, &first, &defaults)
            .expect("first run update");
        assert_eq!(
            extract_fixed(&first_out.resources, "샘.키보드.누르고있음.왼쪽화살표"),
            Fixed64::from_i64(1)
        );
        assert_eq!(
            extract_fixed(&first_out.resources, "샘.키보드.눌림.왼쪽화살표"),
            Fixed64::from_i64(1)
        );
        assert_eq!(
            extract_fixed(&first_out.resources, "샘.키보드.뗌.왼쪽화살표"),
            Fixed64::from_i64(0)
        );
        assert_eq!(
            extract_fixed(&first_out.resources, "입력상태.키_눌림.왼쪽화살표"),
            Fixed64::from_i64(1)
        );
        assert_eq!(
            extract_fixed(&first_out.resources, "샘.키보드.눌림.Z키"),
            Fixed64::from_i64(0)
        );

        let mut second = empty_input();
        second.keys_pressed = 0;
        let second_out = runner
            .run_update(&world, &second, &defaults)
            .expect("second run update");
        assert_eq!(
            extract_fixed(&second_out.resources, "샘.키보드.누르고있음.왼쪽화살표"),
            Fixed64::from_i64(0)
        );
        assert_eq!(
            extract_fixed(&second_out.resources, "샘.키보드.눌림.왼쪽화살표"),
            Fixed64::from_i64(0)
        );
        assert_eq!(
            extract_fixed(&second_out.resources, "샘.키보드.뗌.왼쪽화살표"),
            Fixed64::from_i64(1)
        );

        let mut third = empty_input();
        third.keys_pressed = INPUT_KEY_Z;
        third.last_key_name = "KeyZ".to_string();
        let third_out = runner
            .run_update(&world, &third, &defaults)
            .expect("third run update");
        assert_eq!(
            extract_fixed(&third_out.resources, "샘.키보드.눌림.Z키"),
            Fixed64::from_i64(1)
        );
        assert_eq!(
            extract_fixed(&third_out.resources, "입력상태.키_눌림.Z키"),
            Fixed64::from_i64(1)
        );
    }

    #[test]
    fn bogae_omitted_numeric_defaults_are_exact_fixed64_raw_values() {
        assert_eq!(BOGAE_DEFAULT_STROKE_WIDTH.raw_i64(), 85_899_345);
        assert_eq!(BOGAE_DEFAULT_CIRCLE_RADIUS.raw_i64(), 343_597_383);
        assert_eq!(BOGAE_DEFAULT_POINT_SIZE.raw_i64(), 193_273_528);
        assert_eq!(BOGAE_DEFAULT_RECT_WIDTH.raw_i64(), 858_993_459);
        assert_eq!(BOGAE_DEFAULT_RECT_HEIGHT.raw_i64(), 515_396_075);
        assert_eq!(BOGAE_DEFAULT_TEXT_SIZE.raw_i64(), 343_597_383);
    }

    #[test]
    fn bogae_omitted_shape_fields_publish_exact_fixed64_defaults() {
        let script = r##"
매틱:움직씨 = {
    모양: {
        선(0, 0, 1, 1).
        원(0, 0).
        점(0, 0).
        사각형(0, 0).
        글(0, 0, "x").
    }.
}
"##;
        let program = DdnProgram::from_source(script, "bogae_defaults.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("run omitted-default shapes");
        let Some(RuntimeValue::List(items)) = output.resources.get("보개_그림판_목록") else {
            panic!("drawlist must be present");
        };
        let value = |item: &RuntimeValue, key: &str| {
            let RuntimeValue::Map(map) = item else {
                panic!("draw item must be a map");
            };
            map.values()
                .find(|entry| matches!(&entry.key, RuntimeValue::String(name) if name == key))
                .map(|entry| entry.value.clone())
                .expect("draw field")
        };
        assert_eq!(value(&items[0], "width"), RuntimeValue::Fixed64(Fixed64::from_raw_i64(85_899_345)));
        assert_eq!(value(&items[1], "r"), RuntimeValue::Fixed64(Fixed64::from_raw_i64(343_597_383)));
        assert_eq!(value(&items[2], "size"), RuntimeValue::Fixed64(Fixed64::from_raw_i64(193_273_528)));
        assert_eq!(value(&items[3], "w"), RuntimeValue::Fixed64(Fixed64::from_raw_i64(858_993_459)));
        assert_eq!(value(&items[3], "h"), RuntimeValue::Fixed64(Fixed64::from_raw_i64(515_396_075)));
        assert_eq!(value(&items[4], "size"), RuntimeValue::Fixed64(Fixed64::from_raw_i64(343_597_383)));
    }

    #[test]
    fn bogae_shape_block_emits_drawlist() {
        let script = r##"
매틱:움직씨 = {
    bob_x <- 0.5.
    bob_y <- -0.8.
    모양: {
        선(0, 0, bob_x, bob_y, 색="#9ca3af", 굵기=0.02).
        polyline(0, 0, 0.25, 0.2, 0.4, -0.1, 색="#22c55e", 굵기=0.03, 층=2, 그룹="pendulum.path").
        polygon(-0.1, -0.05, 0.1, -0.05, 0.0, 0.16, 채움색="#f59e0b", 선색="#7c2d12", 굵기=0.01, 레이어=5, group="pendulum.body").
        사각형(-0.2, -0.1, 0.4, 0.2, 채움색="#1e293b", 선색="#38bdf8", 굵기=0.01).
        글(-0.1, 0.25, "추", 크기=0.09, 색="#f8fafc").
        원(bob_x, bob_y, r=0.08, 색="#38bdf8", 선색="#0ea5e9", 굵기=0.02).
        점(0, 0, 크기=0.045, 색="#f59e0b").
    }.
}
"##;
        let program = DdnProgram::from_source(script, "bogae_shape.ddn").expect("parse");
        let seed = program.functions.get("매틱").expect("매틱 seed");
        let body = seed.body.as_ref().expect("매틱 body");
        let Stmt::MetaBlock { entries, .. } = &body.stmts[2] else {
            panic!("모양 meta block expected");
        };
        assert_eq!(entries.len(), 7, "entries={entries:?}");
        let world = NuriWorld::new();
        let preview_defaults = HashMap::new();
        let mut preview_ctx = EvalContext::new(
            &program,
            &world,
            &preview_defaults,
            None,
            InputState::new(0, 0),
            0,
            0,
            None,
        );
        let mut preview_locals = ValueBindings::default();
        preview_locals.insert(
            "bob_x".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_f64_lossy(0.5)),
        );
        preview_locals.insert(
            "bob_y".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_f64_lossy(-0.8)),
        );
        assert!(
            preview_ctx
                .bogae_entry_to_draw_item(&mut preview_locals, &entries[1])
                .is_some(),
            "polyline entry must render: {}",
            entries[1]
        );
        assert!(
            preview_ctx
                .bogae_entry_to_draw_item(&mut preview_locals, &entries[2])
                .is_some(),
            "polygon entry must render: {}",
            entries[2]
        );
        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("run update");
        let drawlist = output.resources.get("보개_그림판_목록");
        let Some(RuntimeValue::List(items)) = drawlist else {
            panic!("보개_그림판_목록 must be list, got {:?}", drawlist);
        };
        assert_eq!(items.len(), 7);

        let kinds: Vec<String> = items
            .iter()
            .map(|item| {
                let RuntimeValue::Map(map) = item else {
                    panic!("도형은 map 이어야 합니다");
                };
                map.values()
                    .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "kind"))
                    .and_then(|entry| match &entry.value {
                        RuntimeValue::String(value) => Some(value.clone()),
                        _ => None,
                    })
                    .expect("kind string")
            })
            .collect();
        assert_eq!(
            kinds,
            vec!["line", "polyline", "polygon", "rect", "text", "circle", "point"]
        );

        let RuntimeValue::Map(polyline) = &items[1] else {
            panic!("꺾은선은 map 이어야 합니다");
        };
        let polyline_points = polyline
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "points"))
            .map(|entry| entry.value.clone());
        let Some(RuntimeValue::List(poly_points)) = &polyline_points else {
            panic!("꺾은선 points must be list");
        };
        assert_eq!(poly_points.len(), 3);
        let polyline_layer = polyline
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "layer_index"))
            .map(|entry| entry.value.clone());
        assert_eq!(
            polyline_layer,
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(2)))
        );
        let polyline_group = polyline
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "group_id"))
            .map(|entry| entry.value.clone());
        assert_eq!(
            polyline_group,
            Some(RuntimeValue::String("pendulum.path".to_string()))
        );

        let RuntimeValue::Map(polygon) = &items[2] else {
            panic!("다각형은 map 이어야 합니다");
        };
        let polygon_fill = polygon
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "fill"))
            .map(|entry| entry.value.clone());
        assert_eq!(
            polygon_fill,
            Some(RuntimeValue::String("#f59e0b".to_string()))
        );
        let polygon_layer = polygon
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "layer_index"))
            .map(|entry| entry.value.clone());
        assert_eq!(
            polygon_layer,
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(5)))
        );
        let polygon_group = polygon
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "group_id"))
            .map(|entry| entry.value.clone());
        assert_eq!(
            polygon_group,
            Some(RuntimeValue::String("pendulum.body".to_string()))
        );

        let RuntimeValue::Map(rect) = &items[3] else {
            panic!("사각형은 map 이어야 합니다");
        };
        let rect_fill = rect
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "fill"))
            .map(|entry| entry.value.clone());
        assert_eq!(rect_fill, Some(RuntimeValue::String("#1e293b".to_string())));

        let RuntimeValue::Map(text) = &items[4] else {
            panic!("글은 map 이어야 합니다");
        };
        let text_value = text
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(k) if k == "text"))
            .map(|entry| entry.value.clone());
        assert_eq!(text_value, Some(RuntimeValue::String("추".to_string())));
    }

    #[test]
    fn bogae_shape_helpers_parse_polyline_and_polygon() {
        let polyline = parse_bogae_shape_call(
            r##"polyline(0, 0, 0.25, 0.2, 0.4, -0.1, 색="#22c55e", 굵기=0.03)"##,
        )
        .expect("polyline parse");
        assert_eq!(polyline.positional.len(), 6);
        assert!(polyline.named.contains_key("색"));

        let polygon = parse_bogae_shape_call(
            r##"polygon(-0.1, -0.05, 0.1, -0.05, 0.0, 0.16, 채움색="#f59e0b", 선색="#7c2d12", 굵기=0.01)"##,
        )
        .expect("polygon parse");
        assert_eq!(polygon.positional.len(), 6);
        assert!(polygon.named.contains_key("채움색"));
    }

    #[test]
    fn map_dot_access_existing_key_runs() {
        let script = r#"
매틱:움직씨 = {
    m <- ("a", 1) 짝맞춤.
    값 <- m.a.
}
"#;
        let program = DdnProgram::from_source(script, "test.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        runner
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("run update");
    }

    #[test]
    fn map_dot_access_missing_key_is_fatal() {
        let script = r#"
매틱:움직씨 = {
    m <- ("a", 1) 짝맞춤.
    값 <- m.b.
}
"#;
        let program = DdnProgram::from_source(script, "test.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let err = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("missing key must fail"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_FIELD_MISSING") && err.contains("`b`"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn map_optional_lookup_returns_none_when_missing() {
        let script = r#"
매틱:움직씨 = {
    m <- ("a", 1) 짝맞춤.
    있음 <- (m, "a") 찾기.
    없음인가 <- ((m, "b") 찾기) 없는가.
}
"#;
        let program = DdnProgram::from_source(script, "test.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("있음".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("없음인가".to_string(), RuntimeValue::Bool(false));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            extract_fixed(&output.resources, "있음"),
            Fixed64::from_i64(1)
        );
        match output.resources.get("없음인가") {
            Some(RuntimeValue::Bool(true)) => {}
            other => panic!("없음인가 must be true, got {:?}", other),
        }
    }

    #[test]
    fn optional_presence_checks_do_not_use_payload_truthiness() {
        // RD-088 observes absence, not the truthiness of the contained value.
        let source = r#"
매틱:움직씨 = {
    m <- ("zero", 0, "false", 거짓) 짝맞춤.
    a <- ((m, "zero") 찾기) 있는가.
    b <- ((m, "false") 찾기) 있는가.
    c <- ((m, "missing") 찾기) 있는가.
    d <- ((m, "zero") 찾기) 없는가.
    e <- ((m, "missing") 찾기) 없는가.
}
"#;
        let program = DdnProgram::from_source(source, "presence.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("presence checks");
        for (name, expected) in [("a", true), ("b", true), ("c", false), ("d", false), ("e", true)] {
            assert!(matches!(output.resources.get(name), Some(RuntimeValue::Bool(value)) if *value == expected), "{name}");
        }
    }

    #[test]
    fn gini_and_quantile_builtins_support_aliases() {
        let script = r#"
매틱:움직씨 = {
    값목록 <- (1, 2, 3, 4) 차림.
    지니1 <- (값목록) 지니.
    지니2 <- (값목록) 지니계수.
    분위1 <- (값목록, 0.75, "선형보간") 분위수.
    분위2 <- (값목록, 0.75, "최근순위") 백분위수.
}
"#;
        let program = DdnProgram::from_source(script, "stats.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["지니1", "지니2", "분위1", "분위2"] {
            defaults.insert(key.to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(
            extract_fixed(&output.resources, "지니1"),
            Fixed64::from_f64_lossy(0.25)
        );
        assert_eq!(
            extract_fixed(&output.resources, "지니2"),
            Fixed64::from_f64_lossy(0.25)
        );
        assert_eq!(
            extract_fixed(&output.resources, "분위1"),
            Fixed64::from_f64_lossy(3.25)
        );
        assert_eq!(
            extract_fixed(&output.resources, "분위2"),
            Fixed64::from_i64(3)
        );
    }

    #[test]
    fn gini_overflow_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    값목록 <- (1073741824, 1) 차림.
    결과 <- (값목록) 지니.
}
"#;
        let program = DdnProgram::from_source(script, "gini_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
        {
            Ok(_) => panic!("gini overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn quantile_rejects_unknown_mode() {
        let script = r#"
매틱:움직씨 = {
    값목록 <- (1, 2, 3, 4) 차림.
    분위 <- (값목록, 0.5, "linear") 분위수.
}
"#;
        let program = DdnProgram::from_source(script, "stats_bad_mode.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let err = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("unknown mode must fail"),
            Err(err) => err,
        };
        assert!(
            err.contains("분위수 mode는 선형보간 또는 최근순위여야 합니다"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn linear_quantile_extreme_interpolation_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    값목록 <- (-2147483647, 2147483647.99999999976716935634613037109375) 차림.
    결과 <- (값목록, 0.5, "선형보간") 분위수.
}
"#;
        let program = DdnProgram::from_source(script, "quantile_extreme.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
        {
            Ok(_) => panic!("unrepresentable interpolation must reject"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn stdlib_l1_integrator_and_interpolation_builtins() {
        let script = r#"
매틱:움직씨 = {
    값1 <- (1, 2, 0.5) 적분.오일러.
    쌍값 <- (1, 0, -1, 0.25) 적분.반암시적오일러.
    x2 <- (쌍값, 0) 차림.값.
    v2 <- (쌍값, 1) 차림.값.
    보간1 <- (0, 10, 0.25) 보간.선형.
    보간2 <- (0, 10, 0.25, 0.5) 보간.계단.
    보간3 <- (0, 10, 0.75, 0.5) 보간.계단.
}
"#;
        let program = DdnProgram::from_source(script, "stdlib_l1_integrators.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["값1", "x2", "v2", "보간1", "보간2", "보간3"] {
            defaults.insert(key.to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(
            extract_fixed(&output.resources, "값1"),
            Fixed64::from_i64(2)
        );
        assert_eq!(
            extract_fixed(&output.resources, "x2"),
            Fixed64::from_f64_lossy(0.9375)
        );
        assert_eq!(
            extract_fixed(&output.resources, "v2"),
            Fixed64::from_f64_lossy(-0.25)
        );
        assert_eq!(
            extract_fixed(&output.resources, "보간1"),
            Fixed64::from_f64_lossy(2.5)
        );
        assert_eq!(extract_fixed(&output.resources, "보간2"), Fixed64::ZERO);
        assert_eq!(
            extract_fixed(&output.resources, "보간3"),
            Fixed64::from_i64(10)
        );
    }

    #[test]
    fn stdlib_l1_filter_builtins() {
        let script = r#"
매틱:움직씨 = {
    창0 <- () 차림.
    결과1 <- (창0, 1) 필터.이동평균.
    창1 <- (결과1, 0) 차림.값.
    평균1 <- (결과1, 1) 차림.값.
    결과2 <- (창1, 2) 필터.이동평균.
    창2 <- (결과2, 0) 차림.값.
    평균2 <- (결과2, 1) 차림.값.
    결과3 <- (창2, 3) 필터.이동평균.
    창3 <- (결과3, 0) 차림.값.
    평균3 <- (결과3, 1) 차림.값.
    결과4 <- (창3, 4) 필터.이동평균.
    평균4 <- (결과4, 1) 차림.값.
    y1 <- (0, 1, 0.5) 필터.지수평활.
    y2 <- (y1, 1, 0.5) 필터.지수평활.
}
"#;
        let program = DdnProgram::from_source(script, "stdlib_l1_filters.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["평균1", "평균2", "평균3", "평균4", "y1", "y2"] {
            defaults.insert(key.to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(
            extract_fixed(&output.resources, "평균1"),
            Fixed64::from_i64(1)
        );
        assert_eq!(
            extract_fixed(&output.resources, "평균2"),
            Fixed64::from_f64_lossy(1.5)
        );
        assert_eq!(
            extract_fixed(&output.resources, "평균3"),
            Fixed64::from_i64(2)
        );
        assert_eq!(
            extract_fixed(&output.resources, "평균4"),
            Fixed64::from_f64_lossy(2.5)
        );
        assert_eq!(
            extract_fixed(&output.resources, "y1"),
            Fixed64::from_f64_lossy(0.5)
        );
        assert_eq!(
            extract_fixed(&output.resources, "y2"),
            Fixed64::from_f64_lossy(0.75)
        );
    }

    #[test]
    fn exponential_smoothing_preserves_fixed64_max_endpoint() {
        let script = r#"
매틱:움직씨 = {
    y <- (2147483647.99999999976716935634613037109375, 2147483647.99999999976716935634613037109375, 0.5) 필터.지수평활.
}
"#;
        let program = DdnProgram::from_source(script, "exponential_smoothing_max.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("y".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("representable endpoint must run");

        assert_eq!(extract_fixed(&output.resources, "y"), Fixed64::MAX);
    }

    #[test]
    fn exponential_smoothing_rounds_the_combined_weighted_value_once() {
        let script = r#"
매틱:움직씨 = {
    y <- (-0.000000004656612873077392578125, -0.00000000442378222942352294921875, 0.12500000023283064365386962890625) 필터.지수평활.
}
"#;
        let program = DdnProgram::from_source(script, "exponential_smoothing_tie.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("y".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("exact weighted blend must run");

        assert_eq!(
            extract_fixed(&output.resources, "y"),
            Fixed64::from_raw_i64(-20),
            "component-wise rounded products would produce -19 instead"
        );
    }

    #[test]
    fn moving_average_overflow_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    창 <- (1073741824) 차림.
    결과 <- (창, 1073741824) 필터.이동평균.
}
"#;
        let program = DdnProgram::from_source(script, "moving_average_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("결과".to_string(), RuntimeValue::List(Vec::new()));
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
        {
            Ok(_) => panic!("moving-average overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn fixed64_min_abs_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    결과 <- (값) abs.
}
"#;
        let program = DdnProgram::from_source(script, "fixed64_min_abs.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::MIN));
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
        {
            Ok(_) => panic!("Fixed64 minimum abs must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn fixed64_ceil_and_round_reject_unrepresentable_integer_results() {
        for operation in [fixed64_ceil, fixed64_round_even] {
            let error = operation(Fixed64::MAX)
                .expect_err("rounding a positive fractional maximum must reject");
            assert_eq!(error, ArithmeticFaultKind::Overflow);
        }

        assert_eq!(
            fixed64_ceil(Fixed64::from_raw_i64(Fixed64::ONE.raw_i64() + 1)),
            Ok(Fixed64::from_i64(2))
        );
        assert_eq!(
            fixed64_round_even(Fixed64::from_raw_i64(
                Fixed64::ONE.raw_i64() + (Fixed64::ONE.raw_i64() / 2),
            )),
            Ok(Fixed64::from_i64(2))
        );
    }

    #[test]
    fn fixed64_rounding_runtime_overflow_publishes_nothing() {
        for method in ["천장", "반올림"] {
            let script = format!(
                "매틱:움직씨 = {{\n    결과 <- (값) {method}.\n}}\n"
            );
            let program = DdnProgram::from_source(&script, "fixed64_rounding_overflow.ddn")
                .expect("parse rounding program");
            let mut runner = DdnRunner::new(program, "매틱");
            let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
            defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::MAX));
            defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

            let error = match runner.run_update_diagnostic(
                &NuriWorld::new(),
                &empty_input(),
                &defaults,
            ) {
                Err(error) => error,
                Ok(_) => panic!("rounding overflow must reject before publication"),
            };
            assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
        }
    }

    #[test]
    fn fixed64_powi_overflow_is_typed_and_does_not_saturate() {
        let error = unit_powi(
            UnitValue {
                value: Fixed64::MAX,
                dim: UnitDim::NONE,
            },
            2,
        )
        .expect_err("Fixed64 powi overflow must reject");
        assert!(matches!(error, EvalError::ArithmeticFault(ArithmeticFaultKind::Overflow)));
    }

    #[test]
    fn fixed64_power_runtime_overflow_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    결과 <- (값, 2) 거듭제곱.
}
"#;
        let program = DdnProgram::from_source(script, "fixed64_power_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::MAX));
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
        {
            Ok(_) => panic!("Fixed64 power overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn fixed64_infix_multiply_overflow_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    결과 <- 값 * 값.
}
"#;
        let program = DdnProgram::from_source(script, "fixed64_infix_mul_overflow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::MAX));
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
        {
            Ok(_) => panic!("Fixed64 infix multiply overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn fixed64_infix_add_sub_overflow_publish_nothing() {
        for (operator, lhs, rhs) in [
            ("+", Fixed64::MAX, Fixed64::ONE),
            ("-", Fixed64::MIN, Fixed64::ONE),
        ] {
            let script = format!(
                "매틱:움직씨 = {{\n    결과 <- 값 {operator} 다른값.\n}}\n"
            );
            let program = DdnProgram::from_source(&script, "fixed64_infix_add_sub_overflow.ddn")
                .expect("parse");
            let mut runner = DdnRunner::new(program, "매틱");
            let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
            defaults.insert("값".to_string(), RuntimeValue::Fixed64(lhs));
            defaults.insert("다른값".to_string(), RuntimeValue::Fixed64(rhs));
            defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

            let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults)
            {
                Ok(_) => panic!("Fixed64 infix {operator} overflow must reject before publication"),
                Err(error) => error,
            };
            assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
        }
    }

    #[test]
    fn fixed64_infix_division_overflow_is_not_misreported_as_zero_division() {
        let script = r#"
매틱:움직씨 = {
    결과 <- 값 / 작은값.
}
"#;
        let program = DdnProgram::from_source(script, "fixed64_infix_div_overflow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::MAX));
        defaults.insert(
            "작은값".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_raw_i64(1)),
        );
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));

        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults) {
            Ok(_) => panic!("nonzero tiny divisor must report overflow before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn fixed64_unit_suffix_overflow_rejects_before_publication() {
        let script = r#"
매틱:움직씨 = {
    결과 <- 2147483647@C == 0@K.
}
"#;
        let program = DdnProgram::from_source(script, "fixed64_unit_suffix_overflow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("결과".to_string(), RuntimeValue::Bool(false));

        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &defaults) {
            Ok(_) => panic!("unit suffix overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(
            error.diagnostic_parts().0,
            "E_UNIT_VALUE_TOO_LARGE",
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn fixed64_formula_pow_overflow_is_typed_and_does_not_saturate() {
        let error = eval_formula_pow(
            UnitValue {
                value: Fixed64::MAX,
                dim: UnitDim::NONE,
            },
            UnitValue {
                value: Fixed64::from_i64(2),
                dim: UnitDim::NONE,
            },
        )
        .expect_err("Fixed64 formula power overflow must reject");
        assert!(matches!(error, EvalError::ArithmeticFault(ArithmeticFaultKind::Overflow)));
    }

    #[test]
    fn fixed64_formula_unary_neg_min_is_typed_overflow() {
        let expr = FormulaExpr::Unary {
            op: FormulaOp::Sub,
            expr: Box::new(FormulaExpr::Number(UnitValue {
                value: Fixed64::MIN,
                dim: UnitDim::NONE,
            })),
        };
        let error = eval_formula_expr(&expr, &BTreeMap::new())
            .expect_err("Fixed64 formula unary negation of minimum must reject");
        assert!(matches!(
            error,
            EvalError::ArithmeticFault(ArithmeticFaultKind::Overflow)
        ));
    }

    #[test]
    fn fixed64_formula_nonfinite_host_results_must_not_publish_as_numbers() {
        assert_eq!(
            eval_formula_func(
                "sin",
                vec![UnitValue {
                    value: Fixed64::ZERO,
                    dim: UnitDim::NONE,
                }],
            )
            .expect("finite host result remains supported")
            .value,
            Fixed64::ZERO
        );

        for (name, value) in [
            ("asin", Fixed64::from_i64(2)),
            ("acos", Fixed64::from_i64(2)),
            ("acosh", Fixed64::ZERO),
            ("acosh", Fixed64::from_i64(-9330)),
            ("acosh", Fixed64::from_raw_i64(Fixed64::ONE_RAW - 1)),
            ("atanh", Fixed64::ONE),
        ] {
            let error = eval_formula_func(
                name,
                vec![UnitValue {
                    value,
                    dim: UnitDim::NONE,
                }],
            )
            .expect_err("non-finite host result must fail closed");
            assert!(matches!(
                error,
                EvalError::ArithmeticFault(ArithmeticFaultKind::Overflow)
            ));
        }
    }

    #[test]
    fn fixed64_finite_host_ingress_rounds_half_ulp_to_even() {
        let half_ulp = 0.5 / Fixed64::SCALE_F64;
        assert_eq!(
            fixed64_from_host_f64_checked(half_ulp),
            Ok(Fixed64::ZERO),
            "zero is the even neighbor at +0.5 raw"
        );
        assert_eq!(
            fixed64_from_host_f64_checked(3.0 * half_ulp),
            Ok(Fixed64::from_raw_i64(2)),
            "two is the even neighbor at +1.5 raw"
        );
        assert_eq!(
            fixed64_from_host_f64_checked(-half_ulp),
            Ok(Fixed64::ZERO),
            "zero is the even neighbor at -0.5 raw"
        );
        assert_eq!(
            fixed64_from_host_f64_checked(-3.0 * half_ulp),
            Ok(Fixed64::from_raw_i64(-2)),
            "negative ties retain the same even-neighbor rule"
        );
    }

    #[test]
    fn formula_constants_use_the_checked_host_fixed64_ingress() {
        let env = BTreeMap::new();
        let pi = eval_formula_expr(&FormulaExpr::Var("pi".to_string()), &env)
            .expect("pi constant must evaluate");
        let e = eval_formula_expr(&FormulaExpr::Var("e".to_string()), &env)
            .expect("e constant must evaluate");

        assert_eq!(pi.dim, UnitDim::NONE);
        assert_eq!(pi.value, Fixed64::from_raw_i64(13_493_037_705));
        assert_eq!(e.dim, UnitDim::NONE);
        assert_eq!(e.value, Fixed64::from_raw_i64(11_674_931_555));
    }

    #[test]
    fn formula_derivative_log_constants_use_checked_host_fixed64_ingress() {
        let FormulaExpr::Number(ln10) = num_ln10().expect("ln10 constant") else {
            panic!("ln10 must be a numeric formula expression");
        };
        let FormulaExpr::Number(ln2) = num_ln2().expect("ln2 constant") else {
            panic!("ln2 must be a numeric formula expression");
        };

        assert_eq!(ln10.dim, UnitDim::NONE);
        assert_eq!(ln10.value, Fixed64::from_raw_i64(9_889_527_671));
        assert_eq!(ln2.dim, UnitDim::NONE);
        assert_eq!(ln2.value, Fixed64::from_raw_i64(2_977_044_472));
    }

    #[test]
    fn numeric_calculus_v1_builtins_return_value_error_method() {
        let script = r#"
매틱:움직씨 = {
    미분묶음 <- (((#ascii) 수식{x^3}), "x", 1, 0.5) 미분.중앙차분.
    미분값 <- (미분묶음, 0) 차림.값.
    미분오차 <- (미분묶음, 1) 차림.값.
    미분방법 <- (미분묶음, 2) 차림.값.

    적분묶음 <- (((#ascii) 수식{x^2}), "x", 0, 1, 0.5) 적분.사다리꼴.
    적분값 <- (적분묶음, 0) 차림.값.
    적분오차 <- (적분묶음, 1) 차림.값.
    적분방법 <- (적분묶음, 2) 차림.값.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_calculus_v1.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("미분값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("미분오차".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("미분방법".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("적분값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("적분오차".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("적분방법".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(
            extract_fixed(&output.resources, "미분값"),
            Fixed64::from_f64_lossy(3.0)
        );
        assert_eq!(
            extract_fixed(&output.resources, "미분오차"),
            Fixed64::from_f64_lossy(0.25)
        );
        match output.resources.get("미분방법") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "중앙차분"),
            other => panic!("미분방법 must be string, got {:?}", other),
        }
        assert_eq!(
            extract_fixed(&output.resources, "적분값"),
            Fixed64::from_raw_i64(1_431_655_765)
        );
        assert_eq!(
            extract_fixed(&output.resources, "적분오차"),
            Fixed64::from_raw_i64(44_739_243)
        );
        match output.resources.get("적분방법") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "사다리꼴"),
            other => panic!("적분방법 must be string, got {:?}", other),
        }
        assert_eq!(output.work_cost.counters.solver_evaluations, 12);
        assert_eq!(output.work_cost.counters.call_depth_peak, 2);
    }

    #[test]
    fn numeric_calculus_v1_rejects_zero_step() {
        let script = r#"
매틱:움직씨 = {
    d <- (((#ascii) 수식{x^2}), "x", 1, 0) 미분.중앙차분.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_calculus_v1_bad_step.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let err = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_CALC_NUMERIC_BAD_STEP"),
            "expected numeric step guard, got {err}"
        );
    }

    #[test]
    fn numeric_central_difference_overflow_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    d <- (((#ascii) 수식{x}), "x", 2147483647.99999999976716935634613037109375, 1) 미분.중앙차분.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_central_difference_overflow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("central-difference overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn numeric_central_difference_checked_path_preserves_the_supported_result() {
        let script = r#"
매틱:움직씨 = {
    d <- (((#ascii) 수식{x^3}), "x", 1, 0.5) 미분.중앙차분.
    값 <- (d, 0) 차림.값.
    오차 <- (d, 1) 차림.값.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_central_difference_checked.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("오차".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("checked central difference must preserve the supported result");
        assert_eq!(extract_fixed(&output.resources, "값"), Fixed64::from_i64(3));
        assert_eq!(
            extract_fixed(&output.resources, "오차"),
            Fixed64::from_f64_lossy(0.25)
        );
    }

    #[test]
    fn numeric_trapezoid_integral_overflow_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    i <- (((#ascii) 수식{x - x}), "x", -2147483647, 2147483647, 2147483647) 적분.사다리꼴.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_trapezoid_integral_overflow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("trapezoid interval overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(
            error.diagnostic_parts().0,
            "E_RUNTIME_ARITH_OVERFLOW",
            "unexpected diagnostic: {error:?}"
        );
    }

    #[test]
    fn numeric_trapezoid_integral_checked_path_preserves_the_supported_result() {
        let script = r#"
매틱:움직씨 = {
    i <- (((#ascii) 수식{x^2}), "x", 0, 1, 0.5) 적분.사다리꼴.
    값 <- (i, 0) 차림.값.
    오차 <- (i, 1) 차림.값.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_trapezoid_integral_checked.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("오차".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("checked trapezoid path must preserve the supported result");
        assert_eq!(
            extract_fixed(&output.resources, "값"),
            Fixed64::from_raw_i64(1_431_655_765)
        );
        assert_eq!(
            extract_fixed(&output.resources, "오차"),
            Fixed64::from_raw_i64(44_739_243)
        );
    }

    #[test]
    fn numeric_root_finding_v1_bisection_returns_root_residual_iteration_method() {
        let script = r#"
매틱:움직씨 = {
    r <- (((#ascii) 수식{x - 2}), "x", 0, 4, 8) 수치해.이분법.
    근 <- (r, 0) 차림.값.
    잔차 <- (r, 1) 차림.값.
    반복값 <- (r, 2) 차림.값.
    방법 <- (r, 3) 차림.값.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_root_finding_v1.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("근".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("잔차".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("반복값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("방법".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(extract_fixed(&output.resources, "근"), Fixed64::from_i64(2));
        assert_eq!(extract_fixed(&output.resources, "잔차"), Fixed64::ZERO);
        assert_eq!(
            extract_fixed(&output.resources, "반복값"),
            Fixed64::from_i64(1)
        );
        match output.resources.get("방법") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "이분법"),
            other => panic!("방법 must be string, got {:?}", other),
        }
        assert_eq!(output.work_cost.counters.solver_evaluations, 3);
        assert_eq!(output.work_cost.counters.call_depth_peak, 2);
    }

    #[test]
    fn numeric_root_finding_v1_rejects_unbracketed_root() {
        let script = r#"
매틱:움직씨 = {
    r <- (((#ascii) 수식{x^2 + 1}), "x", -1, 1, 8) 수치해.이분법.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_root_finding_v1_bad.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let err = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_CALC_NUMERIC_BRACKET_SIGN"),
            "expected bracket sign guard, got {err}"
        );
        assert_eq!(runner.work_cost_receipt().counters.solver_evaluations, 2);
        assert_eq!(runner.work_cost_receipt().counters.call_depth_current, 0);
        assert_eq!(runner.work_cost_receipt().counters.call_depth_peak, 2);
    }

    #[test]
    fn numeric_bisection_midpoint_overflow_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    r <- (((#ascii) 수식{x - 2000000000}), "x", 1500000000, 2147483647, 1) 수치해.이분법.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_bisection_midpoint_overflow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("bisection midpoint overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn range_step_overflow_is_typed_and_publishes_nothing() {
        let script = r#"
매틱:움직씨 = {
    r <- (2147483646, 2147483647, 2) 범위.
}
"#;
        let program = DdnProgram::from_source(script, "range_step_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(&NuriWorld::new(), &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("range step overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn range_endpoint_at_fixed64_max_stops_without_saturation_loop() {
        let script = r#"
매틱:움직씨 = {
    r <- (2147483647, 2147483647, 1) 범위.
}
"#;
        let program = DdnProgram::from_source(script, "range_endpoint_max.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("r".to_string(), RuntimeValue::List(Vec::new()));
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("endpoint range must complete");
        assert_eq!(
            output.resources.get("r"),
            Some(&RuntimeValue::List(vec![RuntimeValue::Fixed64(Fixed64::from_i64(2_147_483_647))]))
        );
    }

    #[test]
    fn polynomial_solve_minimum_v1_reuses_exact_quadratic_relation_solver() {
        let script = r#"
매틱:움직씨 = {
    f <- (#ascii) 수식{x^2 - 4*x + 4}.
    결과 <- (f, "x") 다항식.풀기.
    미지수 <- 결과.미지수.
    값 <- 결과.값.
}
"#;
        let program =
            DdnProgram::from_source(script, "polynomial_solve_minimum_v1.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("미지수".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        match output.resources.get("미지수") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "x"),
            other => panic!("미지수 must be string, got {:?}", other),
        }
        assert_eq!(output.resources.get("값"), Some(&make_integer_value(&BigInt::from(2))));
    }

    #[test]
    fn polynomial_solve_minimum_v1_preserves_non_unique_boundary() {
        let script = r#"
매틱:움직씨 = {
    f <- (#ascii) 수식{x^2 - 5*x + 6}.
    결과 <- (f, "x") 다항식.풀기.
    사유 <- 결과.사유.
}
"#;
        let program = DdnProgram::from_source(script, "polynomial_solve_minimum_v1_non_unique.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("사유".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        match output.resources.get("사유") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "non_unique"),
            other => panic!("사유 must be string, got {:?}", other),
        }
    }

    #[test]
    fn linear_inequality_solve_minimum_v1_returns_bounded_interval() {
        let conditions = Value::List(vec![
            linear_inequality_test_condition("2*x + 1", "이하", 9),
            linear_inequality_test_condition("x - 1", "이상", 2),
        ]);
        let work_cost = Rc::new(RefCell::new(WorkCostMeter::default()));
        let solved =
            eval_linear_inequality_solve(&[conditions, Value::String("x".to_string())], &work_cost)
                .expect("solve");
        let Value::Pack(output) = &solved else {
            panic!("solution must be pack");
        };
        match output.get("상태") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "구간"),
            other => panic!("상태 must be string, got {:?}", other),
        }
        assert_eq!(
            output.get("하한"),
            Some(&make_rational_pack_from_big_rational(&BigRational::from_integer(3.into())))
        );
        assert_eq!(
            output.get("상한"),
            Some(&make_rational_pack_from_big_rational(&BigRational::from_integer(4.into())))
        );
        assert_eq!(output.get("하한포함"), Some(&RuntimeValue::Bool(true)));
        assert_eq!(output.get("상한포함"), Some(&RuntimeValue::Bool(true)));
    }

    #[test]
    fn linear_inequality_solve_minimum_v1_detects_empty_interval() {
        let conditions = Value::List(vec![
            linear_inequality_test_condition("x", "미만", 1),
            linear_inequality_test_condition("x", "초과", 1),
        ]);
        let work_cost = Rc::new(RefCell::new(WorkCostMeter::default()));
        let solved =
            eval_linear_inequality_solve(&[conditions, Value::String("x".to_string())], &work_cost)
                .expect("solve");
        let Value::Pack(output) = &solved else {
            panic!("solution must be pack");
        };
        match output.get("상태") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "공집합"),
            other => panic!("상태 must be string, got {:?}", other),
        }
    }

    #[test]
    fn linear_inequality_degree_and_order_are_exact() {
        let solve = |rows: Vec<RuntimeValue>| eval_linear_inequality_solve(
            &[Value::List(rows), Value::String("x".to_string())], &Rc::new(RefCell::new(WorkCostMeter::default())));
        let row = linear_inequality_test_condition;
        // The three points 0, 1 and 2 lie on a line, but the cubic does not.
        let error = solve(vec![row("x*(x-1)*(x-2) + x", "미만", 10)]).expect_err("cubic");
        assert!(error.to_string().contains("E_LINEAR_INEQUALITY_NONLINEAR"));
        let field = |value: RuntimeValue, name: &str| { let Value::Pack(ref fields) = value else { panic!("pack") }; fields[name].clone() };
        assert_eq!(field(solve(vec![row("x/3", "미만", 1)]).expect("x/3"), "상한"),
            make_rational_pack_from_big_rational(&BigRational::from_integer(3.into())));
        assert_eq!(field(solve(vec![row("3*x", "미만", 1)]).expect("3x"), "상한"),
            make_rational_pack_from_big_rational(&BigRational::new(1.into(), 3.into())));
        // Endpoints that share one carrier value are still ordered exactly.
        assert_eq!(field(solve(vec![row("679752703*x", "이상", 615825679), row("893032208*x", "이하", 809047413)]).expect("empty"), "상태"),
            Value::String("공집합".to_string()));
    }

    #[test]
    fn linear_inequality_rhs_overflow_is_typed_and_publishes_nothing() {
        let conditions = Value::List(vec![linear_inequality_test_condition(
            "x - 2147483647",
            "이하",
            2_147_483_647,
        )]);
        let work_cost = Rc::new(RefCell::new(WorkCostMeter::default()));
        let error = eval_linear_inequality_solve(
            &[conditions, Value::String("x".to_string())],
            &work_cost,
        )
        .expect_err("unrepresentable RHS must reject before solution publication");
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn contract_pre_abort_restores_state_before_else_body() {
        let script = r#"
매틱:움직씨 = {
    x <- 5.
    { x > 10 }인것 바탕으로(물림) 아니면 {
        x <- x + 1.
    }
    y <- 1.
}
"#;
        let program = DdnProgram::from_source(script, "contract_pre_abort.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("x".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("y".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(extract_fixed(&output.resources, "x"), Fixed64::from_i64(5));
        assert!(!output.resources.contains_key("y"));
        let events = contract_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].mode.as_deref(), Some("물림"));
        assert_eq!(events[0].contract_kind.as_deref(), Some("pre"));
    }

    #[test]
    fn contract_post_abort_restores_state_before_repair_body() {
        let script = r#"
매틱:움직씨 = {
    y <- 5.
    { y < 5 }인것 다짐하고(물림) 아니면 {
        y <- y + 1.
    }
    z <- 1.
}
"#;
        let program = DdnProgram::from_source(script, "contract_post_abort.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("y".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("z".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(extract_fixed(&output.resources, "y"), Fixed64::from_i64(5));
        assert!(!output.resources.contains_key("z"));
        let events = contract_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].mode.as_deref(), Some("물림"));
        assert_eq!(events[0].contract_kind.as_deref(), Some("post"));
    }

    #[test]
    fn contract_alert_keeps_else_body_state_changes() {
        let script = r#"
매틱:움직씨 = {
    z <- 5.
    { z > 10 }인것 바탕으로(알림) 아니면 {
        z <- z + 1.
    }
    확인 <- z.
}
"#;
        let program = DdnProgram::from_source(script, "contract_alert.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("z".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("확인".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        assert_eq!(extract_fixed(&output.resources, "z"), Fixed64::from_i64(6));
        assert_eq!(
            extract_fixed(&output.resources, "확인"),
            Fixed64::from_i64(6)
        );
        let events = contract_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].mode.as_deref(), Some("알림"));
        assert_eq!(events[0].contract_kind.as_deref(), Some("pre"));
    }

    #[test]
    fn tailed_call_alias_registers_myeonseo_variant() {
        let script = r#"
(왼:수~을~를, 오른:수~에) 더하:셈씨 = {
    왼 + 오른 돌려줘.
}

매틱:움직씨 = {
    합 <- (3을, 1에) 더하면서.
}
"#;
        let program = DdnProgram::from_source(script, "tail_alias_myeonseo.ddn").expect("parse");
        assert!(program.functions.contains_key("더하면서"));

        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("합".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(extract_fixed(&output.resources, "합"), Fixed64::from_i64(4));
    }

    #[test]
    fn state_machine_builtins_progress_and_store_value() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    전이_안전 <- 세움{
        { 현재상태 != 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록, 노랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로.
        초록 에서 노랑 으로.
        노랑 에서 빨강 으로.
        바뀔때마다 전이_안전 살피기.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
    확인 <- (기계, 다음) 지금상태.
}
"#;
        let program = DdnProgram::from_source(script, "state_machine.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("현재".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("다음".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("확인".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("기계") {
            Some(RuntimeValue::StateMachine(machine)) => {
                assert_eq!(machine.initial, "빨강");
                assert_eq!(machine.transitions.len(), 3);
            }
            other => panic!("기계 must be state machine, got {:?}", other),
        }
        match output.resources.get("현재") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "빨강"),
            other => panic!("현재 must be string, got {:?}", other),
        }
        match output.resources.get("다음") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "초록"),
            other => panic!("다음 must be string, got {:?}", other),
        }
        match output.resources.get("확인") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "초록"),
            other => panic!("확인 must be string, got {:?}", other),
        }
        let events = state_transition_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].reason, "STATE_TRANSITION");
        assert_eq!(events[0].sub_reason.as_deref(), Some("NEXT"));
        assert_eq!(
            events[0].message.as_deref(),
            Some("상태 전이: 빨강 -> 초록")
        );
        assert_eq!(output.state_transitions.len(), 1);
        assert_eq!(output.state_transitions[0].madi, 0);
        assert_eq!(output.state_transitions[0].from, "빨강");
        assert_eq!(output.state_transitions[0].to, "초록");
        assert_eq!(
            output.state_transitions[0].message,
            "상태 전이: 빨강 -> 초록"
        );
    }

    #[test]
    fn state_machine_transition_check_failure_aborts_next_state() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    전이_실패 <- 세움{
        { 현재상태 == 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로.
        바뀔때마다 전이_실패 살피기.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program = DdnProgram::from_source(script, "state_machine_fail.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("transition check must fail"),
            Err(err) => err,
        };
        let text = err.to_string();
        assert!(
            text.contains("E_STATE_TRANSITION_CHECK_FAILED: 전이_실패"),
            "unexpected error: {text}"
        );
    }

    #[test]
    fn state_machine_transition_check_requires_resolved_assertion() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    기계 <- 상태머신{
        빨강, 초록 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로.
        바뀔때마다 전이_안전 살피기.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program =
            DdnProgram::from_source(script, "state_machine_unresolved.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("missing transition assertion must fail"),
            Err(err) => err,
        };
        let text = err.to_string();
        assert!(
            text.contains("E_STATE_TRANSITION_CHECK_UNRESOLVED: 전이_안전"),
            "unexpected error: {text}"
        );
    }

    #[test]
    fn state_machine_guard_selects_only_passing_transition_and_runs_action() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
(현재상태:글, 다음상태:글) 기록:움직씨 = {
    횟수 <- 횟수 + 1.
    마지막 <- 다음상태.
}

매틱:움직씨 = {
    거짓_거름 <- 세움{
        { 현재상태 == 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    참_거름 <- 세움{
        { 현재상태 != 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록, 파랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로 걸러서 거짓_거름 하고 기록.
        빨강 에서 파랑 으로 걸러서 참_거름 하고 기록.
        바뀔때마다 참_거름 살피기.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program =
            DdnProgram::from_source(script, "state_machine_guard_action.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("현재".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("다음".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("마지막".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("횟수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("다음") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "파랑"),
            other => panic!("다음 must be string, got {:?}", other),
        }
        match output.resources.get("마지막") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "파랑"),
            other => panic!("마지막 must be string, got {:?}", other),
        }
        assert_eq!(
            extract_fixed(&output.resources, "횟수"),
            Fixed64::from_i64(1)
        );
        assert_eq!(output.state_transitions.len(), 1);
        assert_eq!(output.state_transitions[0].from, "빨강");
        assert_eq!(output.state_transitions[0].to, "파랑");
        assert_eq!(
            output.state_transitions[0].guard_name.as_deref(),
            Some("참_거름")
        );
        assert_eq!(
            output.state_transitions[0].action_name.as_deref(),
            Some("기록")
        );
    }

    #[test]
    fn state_machine_guard_rejects_multiple_passing_transitions_without_action_publish() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
(현재상태:글, 다음상태:글) 기록:움직씨 = {
    횟수 <- 횟수 + 1.
    마지막 <- 다음상태.
}

매틱:움직씨 = {
    참_거름 <- 세움{
        { 현재상태 != 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록, 파랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로 걸러서 참_거름 하고 기록.
        빨강 에서 파랑 으로 걸러서 참_거름 하고 기록.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program =
            DdnProgram::from_source(script, "state_machine_guard_ambiguous.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("현재".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("다음".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("마지막".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("횟수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("multiple passing transitions must fail closed"),
            Err(err) => err,
        };
        assert!(
            err.to_string()
                .contains("E_STATE_TRANSITION_GUARD_REJECTED: 빨강"),
            "unexpected error: {err}"
        );
        assert_eq!(
            defaults.get("횟수"),
            Some(&RuntimeValue::Fixed64(Fixed64::ZERO))
        );
        assert_eq!(
            defaults.get("마지막"),
            Some(&RuntimeValue::String(String::new()))
        );
    }

    #[test]
    fn state_machine_guard_evaluates_whole_set_before_selecting_transition() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    참_거름 <- 세움{
        { 현재상태 != 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록, 파랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로 걸러서 참_거름.
        빨강 에서 파랑 으로 걸러서 없는_거름.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program =
            DdnProgram::from_source(script, "state_machine_guard_whole_set.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("unresolved guard anywhere in the eligible set must abort selection"),
            Err(err) => err,
        };
        assert!(
            err.to_string()
                .contains("E_STATE_TRANSITION_GUARD_UNRESOLVED: 없는_거름"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn state_machine_guard_fault_aborts_whole_candidate_set_without_selection() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    깨진_거름 <- 세움{
        { 없는값 > 0 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    참_거름 <- 세움{
        { 현재상태 != 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록, 파랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로 걸러서 깨진_거름.
        빨강 에서 파랑 으로 걸러서 참_거름.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program =
            DdnProgram::from_source(script, "state_machine_guard_fault.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("a guard evaluation fault must abort the complete candidate set"),
            Err(err) => err,
        };
        assert!(
            err.to_string()
                .contains("E_STATE_TRANSITION_GUARD_REJECTED: 깨진_거름"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn state_machine_guard_rejected_when_all_candidates_fail() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    거짓_거름 <- 세움{
        { 현재상태 == 다음상태 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    기계 <- 상태머신{
        빨강, 초록, 파랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로 걸러서 거짓_거름.
        빨강 에서 파랑 으로 걸러서 거짓_거름.
    }.
    현재 <- (기계) 처음으로.
    다음 <- (기계, 현재) 다음으로.
}
"#;
        let program =
            DdnProgram::from_source(script, "state_machine_guard_rejected.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("guard reject expected"),
            Err(err) => err,
        };
        let text = err.to_string();
        assert!(
            text.contains("E_STATE_TRANSITION_GUARD_REJECTED: 빨강"),
            "unexpected error: {text}"
        );
    }

    #[test]
    fn state_machine_is_age1_feature_gated() {
        let script = r#"
매틱:움직씨 = {
    기계 <- 상태머신{
        빨강, 초록, 노랑 으로 이뤄짐.
        빨강 으로 시작.
        빨강 에서 초록 으로.
        초록 에서 노랑 으로.
        노랑 에서 빨강 으로.
    }.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age0);
        let err = match DdnProgram::from_source(script, "state_machine_age0.ddn") {
            Ok(_) => panic!("age gate"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_AGE_NOT_AVAILABLE"),
            "expected age gate, got {err}"
        );
        assert!(
            err.contains("state_machine_literal"),
            "expected state machine feature, got {err}"
        );
    }

    #[test]
    fn assertion_check_returns_true_and_stores_value() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    검사 <- 세움{
        { 거리 > 0 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    결과 <- (거리=3)인 검사 살피기.
}
"#;
        let program = DdnProgram::from_source(script, "assertion_ok.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("결과".to_string(), RuntimeValue::Bool(false));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("검사") {
            Some(RuntimeValue::Assertion(assertion)) => {
                assert!(assertion.canon.starts_with("세움{"));
            }
            other => panic!("검사 must be assertion, got {:?}", other),
        }
        match output.resources.get("결과") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("결과 must be bool, got {:?}", other),
        }
    }

    #[test]
    fn assertion_check_failure_emits_diag_and_keeps_state_clean() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    x <- 1.
    검사 <- 세움{
        { 거리 > 0 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    결과 <- (거리=0)인 검사 살피기.
}
"#;
        let program = DdnProgram::from_source(script, "assertion_fail.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("x".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("결과".to_string(), RuntimeValue::Bool(true));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(extract_fixed(&output.resources, "x"), Fixed64::from_i64(1));
        match output.resources.get("결과") {
            Some(RuntimeValue::Bool(value)) => assert!(!*value),
            other => panic!("결과 must be bool, got {:?}", other),
        }
        let events = assertion_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].reason, "ASSERTION_FAILED");
    }

    #[test]
    fn assertion_is_age1_feature_gated() {
        let script = r#"
매틱:움직씨 = {
    검사 <- 세움{
        { 거리 > 0 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    결과 <- (거리=3)인 검사 살피기.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age0);
        let err = match DdnProgram::from_source(script, "assertion_age0.ddn") {
            Ok(_) => panic!("age gate"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_AGE_NOT_AVAILABLE"),
            "expected age gate, got {err}"
        );
        assert!(
            err.contains("assertion_literal") || err.contains("assertion_api"),
            "expected assertion feature, got {err}"
        );
    }

    #[test]
    fn seumssi_v1b_surface_alias_runs_as_canonical_seum() {
        let _age = AgeTargetTestGuard::new(AgeTarget::Age1);
        let script = r#"
매틱:움직씨 = {
    검사 <- 세움씨{
        { 거리 > 0 }인것 바탕으로(물림) 아니면 {
            없음.
        }.
    }.
    결과 <- (거리=3)인 검사 살피기.
}
"#;
        let program = DdnProgram::from_source(script, "seumssi_v1b.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let output = runner
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("run update");
        match output.resources.get("검사") {
            Some(RuntimeValue::Assertion(assertion)) => {
                assert!(assertion.canon.starts_with("세움{"));
                assert!(!assertion.canon.starts_with("세움씨{"));
            }
            other => panic!("검사 must be assertion, got {:?}", other),
        }
        match output.resources.get("결과") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("결과 must be bool, got {:?}", other),
        }
    }

    #[test]
    fn regex_builtins_run_deterministically() {
        let script = r#"
매틱:움직씨 = {
    맞음 <- ("ab12", 정규식{"^[A-Z]{2}[0-9]+$", "i"}) 정규맞추기.
    첫매치 <- ("x12y34", 정규식{"[0-9]+"}) 정규찾기.
    캡처 <- ("ab-12", 정규식{"([a-z]+)-([0-9]+)", "i"}) 정규캡처하기.
    이름캡처 <- ("ab-12", 정규식{"(?P<word>[a-z]+)-(?P<num>[0-9]+)", "i"}) 정규이름캡처하기.
    이름선택캡처 <- ("ab", 정규식{"(?P<word>[a-z]+)(?:-(?P<num>[0-9]+))?", "i"}) 정규이름캡처하기.
    이름캡처없음 <- ("12", 정규식{"(?P<word>[a-z]+)", "i"}) 정규이름캡처하기.
    바꿈 <- ("a1b2", 정규식{"[0-9]+"}, "_") 정규바꾸기.
    재바꿈 <- ("ab-12", 정규식{"([a-z]+)-([0-9]+)", "i"}, "$2:$1") 정규바꾸기.
    이름재바꿈 <- ("ab-12", 정규식{"(?P<word>[a-z]+)-(?P<num>[0-9]+)", "i"}, "${num}:${word}") 정규바꾸기.
    이름짧은재바꿈 <- ("ab-12", 정규식{"(?P<word>[a-z]+)-(?P<num>[0-9]+)", "i"}, "$num:$word") 정규바꾸기.
    조각 <- ("a1b22c", 정규식{"[0-9]+"}) 정규나누기.
    캡처조각 <- ("ab-12-cd", 정규식{"(-)([0-9]+)(-)"}) 정규나누기.
    줄매치 <- ("x\nAB\ny", 정규식{"^ab$", "mi"}) 정규찾기.
    점맞음 <- ("A\nb", 정규식{"a.b", "si"}) 정규맞추기.
    조각수 <- (조각) 길이.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age3);
        let program = DdnProgram::from_source(script, "regex.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("맞음".to_string(), RuntimeValue::Bool(false));
        defaults.insert("첫매치".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("캡처".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("이름캡처".to_string(), RuntimeValue::Map(BTreeMap::new()));
        defaults.insert(
            "이름선택캡처".to_string(),
            RuntimeValue::Map(BTreeMap::new()),
        );
        defaults.insert(
            "이름캡처없음".to_string(),
            RuntimeValue::Map(BTreeMap::new()),
        );
        defaults.insert("바꿈".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("재바꿈".to_string(), RuntimeValue::String(String::new()));
        defaults.insert(
            "이름재바꿈".to_string(),
            RuntimeValue::String(String::new()),
        );
        defaults.insert(
            "이름짧은재바꿈".to_string(),
            RuntimeValue::String(String::new()),
        );
        defaults.insert("캡처조각".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("줄매치".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("점맞음".to_string(), RuntimeValue::Bool(false));
        defaults.insert("조각수".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("맞음") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("맞음 must be bool, got {:?}", other),
        }
        match output.resources.get("첫매치") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "12"),
            other => panic!("첫매치 must be string, got {:?}", other),
        }
        match output.resources.get("캡처") {
            Some(RuntimeValue::List(items)) => {
                let strings: Vec<String> = items
                    .iter()
                    .map(|item| match item {
                        RuntimeValue::String(value) => value.clone(),
                        other => panic!("캡처 item must be string, got {:?}", other),
                    })
                    .collect();
                assert_eq!(strings, vec!["ab-12", "ab", "12"]);
            }
            other => panic!("캡처 must be list, got {:?}", other),
        }
        match output.resources.get("이름캡처") {
            Some(RuntimeValue::Map(entries)) => {
                assert_eq!(entries.len(), 2);
                let word = entries.get("\"word\"").expect("word capture");
                let num = entries.get("\"num\"").expect("num capture");
                assert_eq!(value_canon(&word.value), "\"ab\"");
                assert_eq!(value_canon(&num.value), "\"12\"");
            }
            other => panic!("이름캡처 must be map, got {:?}", other),
        }
        match output.resources.get("이름선택캡처") {
            Some(RuntimeValue::Map(entries)) => {
                assert_eq!(entries.len(), 2);
                let word = entries.get("\"word\"").expect("word optional capture");
                let num = entries.get("\"num\"").expect("num optional capture");
                assert_eq!(value_canon(&word.value), "\"ab\"");
                assert_eq!(value_canon(&num.value), "\"\"");
            }
            other => panic!("이름선택캡처 must be map, got {:?}", other),
        }
        match output.resources.get("이름캡처없음") {
            Some(RuntimeValue::Map(entries)) => assert!(entries.is_empty()),
            other => panic!("이름캡처없음 must be map, got {:?}", other),
        }
        match output.resources.get("바꿈") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "a_b_"),
            other => panic!("바꿈 must be string, got {:?}", other),
        }
        match output.resources.get("재바꿈") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "12:ab"),
            other => panic!("재바꿈 must be string, got {:?}", other),
        }
        match output.resources.get("이름재바꿈") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "12:ab"),
            other => panic!("이름재바꿈 must be string, got {:?}", other),
        }
        match output.resources.get("이름짧은재바꿈") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "12:ab"),
            other => panic!("이름짧은재바꿈 must be string, got {:?}", other),
        }
        match output.resources.get("캡처조각") {
            Some(RuntimeValue::List(items)) => {
                let strings: Vec<String> = items
                    .iter()
                    .map(|item| match item {
                        RuntimeValue::String(value) => value.clone(),
                        other => panic!("캡처조각 item must be string, got {:?}", other),
                    })
                    .collect();
                assert_eq!(strings, vec!["ab".to_string(), "cd".to_string()]);
            }
            other => panic!("캡처조각 must be list, got {:?}", other),
        }
        match output.resources.get("줄매치") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "AB"),
            other => panic!("줄매치 must be string, got {:?}", other),
        }
        match output.resources.get("점맞음") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("점맞음 must be bool, got {:?}", other),
        }
        assert_eq!(
            extract_fixed(&output.resources, "조각수"),
            Fixed64::from_i64(3)
        );
    }

    #[test]
    fn stream_stdlib_push_and_read_order() {
        let script = r#"
매틱:움직씨 = {
    흐름 <- (3) 흐름.만들기.
    흐름 <- (흐름, "a") 흐름.밀어넣기.
    흐름 <- (흐름, "b") 흐름.밀어넣기.
    흐름 <- (흐름, "c") 흐름.밀어넣기.
    흐름 <- (흐름, "d") 흐름.밀어넣기.
    값들 <- (흐름) 흐름.차림.
    최근 <- (흐름) 흐름.최근값.
    길이 <- (흐름) 흐름.길이.
    용량 <- (흐름) 흐름.용량.
}
"#;
        let program = DdnProgram::from_source(script, "stream_stdlib.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("흐름".to_string(), RuntimeValue::Map(BTreeMap::new()));
        defaults.insert("값들".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("최근".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("길이".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("용량".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        match output.resources.get("값들") {
            Some(RuntimeValue::List(items)) => {
                let rendered = items
                    .iter()
                    .map(|value| value_to_string(value))
                    .collect::<Vec<_>>();
                assert_eq!(
                    rendered,
                    vec!["b".to_string(), "c".to_string(), "d".to_string()]
                );
            }
            other => panic!("값들 must be list, got {:?}", other),
        }
        match output.resources.get("최근") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "d"),
            other => panic!("최근 must be string, got {:?}", other),
        }
        assert_eq!(
            extract_fixed(&output.resources, "길이"),
            Fixed64::from_i64(3)
        );
        assert_eq!(
            extract_fixed(&output.resources, "용량"),
            Fixed64::from_i64(3)
        );
        match output.resources.get("흐름") {
            Some(RuntimeValue::Map(entries)) => {
                let schema = entries.get("\"__schema\"").expect("__schema");
                assert_eq!(value_canon(&schema.value), "\"ddn.stream.v1\"");
            }
            other => panic!("흐름 must be map, got {:?}", other),
        }
    }

    #[test]
    fn stream_stdlib_aliases_are_supported() {
        let script = r#"
매틱:움직씨 = {
    흐름 <- (2) 흐름만들기.
    흐름 <- (흐름, 1) 흐름추가.
    흐름 <- (흐름, 2) 흐름넣기.
    흐름 <- (흐름, 3) 흐름추가.
    값들 <- (흐름) 흐름값들.
    최근 <- (흐름) 흐름최근.
    최근하나 <- (흐름, 1) 흐름잘라보기.
    최근둘 <- (흐름, 2) 흐름최근N.
    흐름 <- (흐름) 흐름비우기.
    비운길이 <- (흐름) 흐름길이.
}
"#;
        let program = DdnProgram::from_source(script, "stream_stdlib_alias.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("흐름".to_string(), RuntimeValue::Map(BTreeMap::new()));
        defaults.insert("값들".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("최근".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("최근하나".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("최근둘".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("비운길이".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        match output.resources.get("값들") {
            Some(RuntimeValue::List(items)) => {
                let rendered = items
                    .iter()
                    .map(|value| value_to_i64(value).expect("integer"))
                    .collect::<Vec<_>>();
                assert_eq!(rendered, vec![2, 3]);
            }
            other => panic!("값들 must be list, got {:?}", other),
        }
        assert_eq!(
            extract_fixed(&output.resources, "최근"),
            Fixed64::from_i64(3)
        );
        match output.resources.get("최근하나") {
            Some(RuntimeValue::List(items)) => {
                let rendered = items
                    .iter()
                    .map(|value| value_to_i64(value).expect("integer"))
                    .collect::<Vec<_>>();
                assert_eq!(rendered, vec![3]);
            }
            other => panic!("최근하나 must be list, got {:?}", other),
        }
        match output.resources.get("최근둘") {
            Some(RuntimeValue::List(items)) => {
                let rendered = items
                    .iter()
                    .map(|value| value_to_i64(value).expect("integer"))
                    .collect::<Vec<_>>();
                assert_eq!(rendered, vec![2, 3]);
            }
            other => panic!("최근둘 must be list, got {:?}", other),
        }
        assert_eq!(extract_fixed(&output.resources, "비운길이"), Fixed64::ZERO);
    }

    #[test]
    fn stream_stdlib_clear_and_slice_work() {
        let script = r#"
매틱:움직씨 = {
    흐름 <- (3) 흐름.만들기.
    흐름 <- (흐름, 1) 흐름.밀어넣기.
    흐름 <- (흐름, 2) 흐름.밀어넣기.
    흐름 <- (흐름, 3) 흐름.밀어넣기.
    흐름 <- (흐름, 4) 흐름.밀어넣기.
    최근둘 <- (흐름, 2) 흐름.잘라보기.
    흐름 <- (흐름) 흐름.비우기.
    비운길이 <- (흐름) 흐름.길이.
    비운값들 <- (흐름) 흐름.차림.
}
"#;
        let program =
            DdnProgram::from_source(script, "stream_stdlib_clear_slice.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("흐름".to_string(), RuntimeValue::Map(BTreeMap::new()));
        defaults.insert("최근둘".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("비운길이".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("비운값들".to_string(), RuntimeValue::List(Vec::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        match output.resources.get("최근둘") {
            Some(RuntimeValue::List(items)) => {
                let rendered = items
                    .iter()
                    .map(|value| value_to_i64(value).expect("integer"))
                    .collect::<Vec<_>>();
                assert_eq!(rendered, vec![3, 4]);
            }
            other => panic!("최근둘 must be list, got {:?}", other),
        }
        assert_eq!(extract_fixed(&output.resources, "비운길이"), Fixed64::ZERO);
        match output.resources.get("비운값들") {
            Some(RuntimeValue::List(items)) => assert!(items.is_empty()),
            other => panic!("비운값들 must be list, got {:?}", other),
        }
    }

    #[test]
    fn stream_stdlib_reports_consistent_stream_value_label() {
        let script = r#"
매틱:움직씨 = {
    길이 <- (흐름) 흐름.길이.
}
"#;
        let program =
            DdnProgram::from_source(script, "stream_stdlib_label_error.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("흐름".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("길이".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        assert!(
            err.to_string()
                .contains("흐름(흐름.만들기 결과) 인자가 필요합니다"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn regex_replacement_invalid_returns_dedicated_error() {
        let script = r#"
매틱:움직씨 = {
    바꿈 <- ("ab-12", 정규식{"(?P<word>[a-z]+)-(?P<num>[0-9]+)", "i"}, "${missing}") 정규바꾸기.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age3);
        let program =
            DdnProgram::from_source(script, "regex_replacement_invalid.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("바꿈".to_string(), RuntimeValue::String(String::new()));
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        assert!(
            err.to_string().contains("E_REGEX_REPLACEMENT_INVALID"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn regex_replacement_numeric_backref_is_greedy_and_invalid_when_missing() {
        let script = r#"
매틱:움직씨 = {
    바꿈 <- ("ab-12", 정규식{"([a-z]+)-([0-9]+)", "i"}, "$10") 정규바꾸기.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age3);
        let program = DdnProgram::from_source(script, "regex_replacement_numeric_invalid.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("바꿈".to_string(), RuntimeValue::String(String::new()));
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        assert!(
            err.to_string().contains("E_REGEX_REPLACEMENT_INVALID"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn regex_replacement_invalid_subcases_return_dedicated_error() {
        let cases = [
            (
                "regex_replacement_empty_ref_invalid.ddn",
                r#"
매틱:움직씨 = {
    바꿈 <- ("ab-12", 정규식{"(?P<word>[a-z]+)-(?P<num>[0-9]+)", "i"}, "${}") 정규바꾸기.
}
"#,
            ),
            (
                "regex_replacement_dangling_dollar_invalid.ddn",
                r#"
매틱:움직씨 = {
    바꿈 <- ("ab-12", 정규식{"(?P<word>[a-z]+)-(?P<num>[0-9]+)", "i"}, "$") 정규바꾸기.
}
"#,
            ),
            (
                "regex_replacement_numeric_overflow_invalid.ddn",
                r#"
매틱:움직씨 = {
    바꿈 <- ("ab-12", 정규식{"([a-z]+)-([0-9]+)", "i"}, "$999999999999999999999999") 정규바꾸기.
}
"#,
            ),
        ];
        for (file_name, script) in cases {
            let _age = AgeTargetTestGuard::new(AgeTarget::Age3);
            let program = DdnProgram::from_source(script, file_name).expect("parse");
            let mut runner = DdnRunner::new(program, "매틱");
            let world = NuriWorld::new();
            let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
            defaults.insert("바꿈".to_string(), RuntimeValue::String(String::new()));
            let err = match runner.run_update(&world, &empty_input(), &defaults) {
                Ok(_) => panic!("must fail: {file_name}"),
                Err(err) => err,
            };
            assert!(
                err.to_string().contains("E_REGEX_REPLACEMENT_INVALID"),
                "unexpected error for {file_name}: {err}"
            );
        }
    }

    #[test]
    fn temperature_literals_compare_after_kelvin_normalization() {
        let script = r#"
매틱:움직씨 = {
    같음 <- 25@C == 77@F.
}
"#;
        let program = DdnProgram::from_source(script, "temperature_compare.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("같음".to_string(), RuntimeValue::Bool(false));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("같음") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("같음 must be bool, got {:?}", other),
        }
    }

    #[test]
    fn temperature_literals_subtract_to_kelvin_difference() {
        let script = r#"
매틱:움직씨 = {
    같음 <- (30@C - 20@C) == 10@K.
}
"#;
        let program = DdnProgram::from_source(script, "temperature_subtract.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("같음".to_string(), RuntimeValue::Bool(false));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("같음") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("같음 must be bool, got {:?}", other),
        }
    }

    #[test]
    fn std_grid_closure_runtime_pathfind_and_physics_smoke() {
        let script = r##"
매틱:움직씨 = {
    길 <- ".".
    벽 <- "#".
    격0 <- (4, 3, 길) 격자.만들기.
    격1 <- (격0, 1, 0, 벽) 격자.바꾼값.
    격2 <- (격1, 1, 1, 벽) 격자.바꾼값.
    격3 <- (격2, 3, 1, 벽) 격자.바꾼값.
    경로 <- (격3, 0, 0, 3, 2, (벽) 차림) 격자.길찾기.
    경로길이 <- (경로) 길이.
    다음위치 <- (10, 2, 3) 물리1d.위치갱신.
}
"##;
        let program = DdnProgram::from_source(script, "std_grid_closure.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "경로길이".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        defaults.insert(
            "다음위치".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(0)),
        );
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            extract_fixed(&output.resources, "경로길이"),
            Fixed64::from_i64(6)
        );
        assert_eq!(
            extract_fixed(&output.resources, "다음위치"),
            Fixed64::from_i64(16)
        );
    }

    #[test]
    fn physics_position_update_overflow_is_typed_and_publishes_nothing() {
        let script = r##"
매틱:움직씨 = {
    다음위치 <- (2147483647.99999999976716935634613037109375, 1, 1) 물리1d.위치갱신.
}
"##;
        let program = DdnProgram::from_source(script, "physics_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "다음위치".to_string(),
            RuntimeValue::Fixed64(Fixed64::ZERO),
        );

        let error = match runner.run_update_diagnostic(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("overflow must reject before publication"),
            Err(error) => error,
        };
        let (code, _message, _span) = error.diagnostic_parts();
        assert_eq!(code, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn physics_velocity_update_overflow_is_typed_and_publishes_nothing() {
        let script = r##"
매틱:움직씨 = {
    다음속도 <- (2147483647.99999999976716935634613037109375, 1, 1) 물리1d.속도갱신.
}
"##;
        let program = DdnProgram::from_source(script, "physics_velocity_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "다음속도".to_string(),
            RuntimeValue::Fixed64(Fixed64::ZERO),
        );

        let error = match runner.run_update_diagnostic(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("overflow must reject before publication"),
            Err(error) => error,
        };
        let (code, _message, _span) = error.diagnostic_parts();
        assert_eq!(code, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn physics_elastic_collision_uses_checked_fixed64_and_rejects_overflow() {
        let normal_script = r##"
매틱:움직씨 = {
    충돌 <- (1, 2, 1, 0) 물리1d.탄성충돌1d.
}
"##;
        let normal_program =
            DdnProgram::from_source(normal_script, "physics_collision.ddn").expect("parse");
        let mut normal_runner = DdnRunner::new(normal_program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("충돌".to_string(), RuntimeValue::List(Vec::new()));
        let output = normal_runner
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .expect("normal collision");
        let collision = match output.resources.get("충돌") {
            Some(RuntimeValue::List(items)) => items,
            other => panic!("collision must be a pair, got {other:?}"),
        };
        assert_eq!(collision.len(), 2);
        assert_eq!(collision[0], RuntimeValue::Fixed64(Fixed64::ZERO));
        assert_eq!(collision[1], RuntimeValue::Fixed64(Fixed64::from_i64(2)));

        let overflow_script = r##"
매틱:움직씨 = {
    충돌 <- (1073741824, 1, 0, 0) 물리1d.탄성충돌1d.
}
"##;
        let overflow_program =
            DdnProgram::from_source(overflow_script, "physics_collision_overflow.ddn")
                .expect("parse");
        let mut overflow_runner = DdnRunner::new(overflow_program, "매틱");
        let error = match overflow_runner.run_update_diagnostic(
            &NuriWorld::new(),
            &empty_input(),
            &defaults,
        ) {
            Ok(_) => panic!("overflow must reject before publication"),
            Err(error) => error,
        };
        assert_eq!(error.diagnostic_parts().0, "E_RUNTIME_ARITH_OVERFLOW");
    }

    #[test]
    fn std_grid_that_cannot_be_held_is_a_named_error() {
        let script = "매틱:움직씨 = {\n    판 <- (2000000000, 2000000000, 0) 격자.만들기.\n}\n";
        let program = DdnProgram::from_source(script, "std_grid_capacity.ddn").expect("parse");
        let error = DdnRunner::new(program, "매틱")
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .err()
            .expect("a grid of 4e18 cells cannot be held");
        assert!(format!("{error:?}").contains("grid_capacity"), "{error:?}");
    }

    #[test]
    fn key_state_words_refuse_a_key_they_cannot_read() {
        let run = |call: &str, keys_pressed: u64| {
            let program = DdnProgram::from_v25_source(&format!("({call}) 보여주기."), "key-name.ddn").expect("parse");
            let mut input = empty_input();
            input.keys_pressed = keys_pressed;
            DdnRunner::new(program, "매마디").run_update(&NuriWorld::new(), &input, &HashMap::new())
        };
        for word in ["눌렸나", "막눌렸나"] {
            for key in ["w", "ArrowLeft", "right"] {
                run(&format!("(\"{key}\") {word}"), ddonirang_core::KEY_A).unwrap_or_else(|error| panic!("{key} {word}: {error:?}"));
            }
            for key in ["Enter", "왼쪽화살표", "아무거나", ""] {
                let error = run(&format!("(\"{key}\") {word}"), 1 << 4).err().unwrap_or_else(|| panic!("{key} {word}"));
                assert!(format!("{error:?}").contains("E_INPUT_KEY_UNSUPPORTED"), "{error:?}");
            }
        }
        for word in ["눌렸나", "막눌렸나"] {
            for (mask, expected) in [(0, "거짓"), (1 << 4, "참"), (KEY_A | (1 << 4), "참")] {
                let output = run(&format!("(\"Space\") {word}"), mask).unwrap();
                assert_eq!(output.display_outputs[0].text, expected);
            }
        }
        // The action map keeps its own aliases, readable or not.
        run("((() 입력사상.만들기), \"확인\") 입력사상.동작", 1 << 4).expect("action map");
        let old = Value::String("Space".into());
        assert!(super::builtin_calls::pollable_key(&old, ddonirang_lang::SourceEpoch::PreV25).is_ok());
    }

    #[test]
    fn stream_counts_are_compared_before_they_are_narrowed() {
        assert!(stream_new(0).is_err());
        assert!(stream_new(1 + (1_i64 << 32)).is_err());
        assert_eq!(stream_new(3).expect("stream").capacity, 3);
    }

    #[test]
    fn moved_grid_coordinate_stays_within_a_stored_number() {
        let (low, high) = (i64::from(i32::MIN), i64::from(i32::MAX));
        assert_eq!(moved_grid_coordinate(0, low).ok(), Some(low));
        assert_eq!(moved_grid_coordinate(1, high - 1).ok(), Some(high));
        for (from, by) in [(0, low - 1), (1, high), (1, i64::MAX), (-1, i64::MIN)] {
            assert!(moved_grid_coordinate(from, by).is_err(), "{from} {by}");
        }
    }

    #[test]
    fn std_block_piece_move_keeps_every_cell_or_overflows() {
        let overflow = Err(EvalError::from(ddonirang_core::ArithmeticFaultKind::Overflow).to_string());
        let moved = |first: &str, second: &str| falling_piece_result(&format!(
            "    먼저 <- (조각, {first}, 0) 블록조각.이동.\n    답 <- ((먼저, {second}, 0) 블록조각.이동) 블록조각.칸목록.\n"));
        assert_eq!(moved("-2147483647", "-2"), Ok("차림[차림[-2147483648, 0]]".to_string()));
        assert_eq!(moved("-2147483647", "-3"), overflow);
        assert_eq!(moved("2147483645", "1"), Ok("차림[차림[2147483647, 0]]".to_string()));
        assert_eq!(moved("2147483645", "2"), overflow);
    }

    fn falling_piece_result(body: &str) -> Result<String, String> {
        let script = format!("매틱:움직씨 = {{\n    조각 <- (((1, 0) 차림) 차림) 블록조각.만들기.\n{body}}}\n");
        let program = DdnProgram::from_source(&script, "std_falling_piece.ddn").expect("parse");
        let defaults = HashMap::from([("답".to_string(), RuntimeValue::None)]);
        DdnRunner::new(program, "매틱")
            .run_update(&NuriWorld::new(), &empty_input(), &defaults)
            .map(|output| value_to_string(output.resources.get("답").expect("답")))
    }

    #[test]
    fn std_falling_piece_move_and_placement_keep_every_cell_or_overflow() {
        let overflow = Err(EvalError::from(ddonirang_core::ArithmeticFaultKind::Overflow).to_string());
        let moved = |first: &str, second: &str, read: &str| falling_piece_result(&format!(
            "    낙 <- (조각, 0, 0) 낙하조각.만들기.\n    먼저 <- (낙, {first}, 0) 낙하조각.이동.\n    답 <- ((먼저, {second}, 0) 낙하조각.이동) 낙하조각.{read}.\n"));
        assert_eq!(moved("-2147483647", "-1", "위치"), Ok("차림[-2147483648, 0]".to_string()));
        assert_eq!(moved("-2147483647", "-2", "위치"), overflow);
        assert_eq!(moved("2147483645", "1", "배치"), Ok("차림[차림[2147483647, 0]]".to_string()));
        assert_eq!(moved("2147483645", "2", "배치"), overflow);
    }

    #[test]
    fn std_grid_game_ghost_of_a_piece_without_cells_is_an_error() {
        let ghost = |piece: &str| falling_piece_result(&format!(
            "    격 <- (4, 4, \".\") 격자.만들기.\n    가방 <- (0, (\"O\", \"I\") 차림) 무작위가방.만들기.\n    \
             진행 <- () 격자게임상태.초기화.\n    점 <- () 격자게임점수.초기화.\n    \
             낙 <- ({piece}, 0, 0) 낙하조각.만들기.\n    세션 <- (격, 가방, 진행, 점, 낙) 격자게임세션.만들기.\n    \
             답 <- ((세션, (\"X\") 차림) 격자게임보기.유령조각) 낙하조각.위치.\n"));
        assert_eq!(ghost("조각"), Ok("차림[0, 3]".to_string()));
        let error = ghost("((() 차림) 블록조각.만들기)").expect_err("an empty piece has no place to land");
        assert!(error.contains("유령조각을 찾으려면"), "{error}");
    }

    #[test]
    fn std_block_piece_geometry_moves_and_rotates() {
        let script = r#"
매틱:움직씨 = {
    조각 <- (((0, 0) 차림, (1, 0) 차림, (0, 1) 차림) 차림) 블록조각.만들기.
    원본 <- (조각) 블록조각.칸목록.
    이동 <- ((조각, 2, 1) 블록조각.이동) 블록조각.칸목록.
    오른쪽 <- ((조각, "오른쪽") 블록조각.회전) 블록조각.칸목록.
    왼쪽 <- ((조각, "왼쪽") 블록조각.회전) 블록조각.칸목록.
    뒤집기 <- ((조각, "뒤집기") 블록조각.회전) 블록조각.칸목록.
}
"#;
        let program =
            DdnProgram::from_source(script, "std_block_piece_geometry.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["원본", "이동", "오른쪽", "왼쪽", "뒤집기"] {
            defaults.insert(key.to_string(), RuntimeValue::List(Vec::new()));
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("원본").map(value_to_string),
            Some("차림[차림[0, 0], 차림[1, 0], 차림[0, 1]]".to_string())
        );
        assert_eq!(
            output.resources.get("이동").map(value_to_string),
            Some("차림[차림[2, 1], 차림[3, 1], 차림[2, 2]]".to_string())
        );
        assert_eq!(
            output.resources.get("오른쪽").map(value_to_string),
            Some("차림[차림[-1, 0], 차림[0, 0], 차림[0, 1]]".to_string())
        );
        assert_eq!(
            output.resources.get("왼쪽").map(value_to_string),
            Some("차림[차림[0, -1], 차림[0, 0], 차림[1, 0]]".to_string())
        );
        assert_eq!(
            output.resources.get("뒤집기").map(value_to_string),
            Some("차림[차림[0, -1], 차림[-1, 0], 차림[0, 0]]".to_string())
        );
    }

    #[test]
    fn std_block_piece_grid_bridge_collides_and_locks() {
        let script = r##"
매틱:움직씨 = {
    빈칸 <- ".".
    벽 <- "#".
    격0 <- (4, 3, 빈칸) 격자.만들기.
    격1 <- (격0, 3, 1, 벽) 격자.바꾼값.
    조각 <- (((0, 0) 차림, (1, 0) 차림, (0, 1) 차림) 차림) 블록조각.만들기.
    안쪽 <- (조각, 1, 1) 블록조각.이동.
    벽쪽 <- (조각, 2, 1) 블록조각.이동.
    바깥 <- (조각, -1, 0) 블록조각.이동.
    안쪽충돌 <- (안쪽, 격1, (벽) 차림) 블록조각.충돌?.
    벽충돌 <- (벽쪽, 격1, (벽) 차림) 블록조각.충돌?.
    밖충돌 <- (바깥, 격1, (벽) 차림) 블록조각.충돌?.
    고정격 <- (안쪽, 격1, "X") 블록조각.고정.
    고정값 <- (고정격, 1, 1) 격자.값.
    원래벽 <- (고정격, 3, 1) 격자.값.
}
"##;
        let program =
            DdnProgram::from_source(script, "std_block_piece_grid_bridge.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["안쪽충돌", "벽충돌", "밖충돌"] {
            defaults.insert(key.to_string(), RuntimeValue::Bool(false));
        }
        defaults.insert("고정값".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("원래벽".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("안쪽충돌"),
            Some(&RuntimeValue::Bool(false))
        );
        assert_eq!(
            output.resources.get("벽충돌"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("밖충돌"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("고정값"),
            Some(&RuntimeValue::String("X".to_string()))
        );
        assert_eq!(
            output.resources.get("원래벽"),
            Some(&RuntimeValue::String("#".to_string()))
        );
    }

    #[test]
    fn std_random_bag_draws_refills_and_previews() {
        let script = r#"
매틱:움직씨 = {
    가방0 <- (0, ("I", "O", "T") 차림) 무작위가방.만들기.
    미리 <- (가방0, 5) 무작위가방.미리보기.
    뽑1 <- (가방0) 무작위가방.꺼내기.
    값1 <- 뽑1.값.
    가방1 <- 뽑1.가방.
    뽑2 <- (가방1) 무작위가방.꺼내기.
    값2 <- 뽑2.값.
    가방2 <- 뽑2.가방.
    뽑3 <- (가방2) 무작위가방.꺼내기.
    값3 <- 뽑3.값.
    가방3 <- 뽑3.가방.
    빈가 <- (가방3) 무작위가방.비었나.
    남은3 <- (가방3) 무작위가방.남은것.
    뽑4 <- (가방3) 무작위가방.꺼내기.
    값4 <- 뽑4.값.
    남은4 <- (뽑4.가방) 무작위가방.남은것.
}
"#;
        let program = DdnProgram::from_source(script, "std_random_bag.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("미리".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("값1".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("값2".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("값3".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("값4".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("빈가".to_string(), RuntimeValue::Bool(false));
        defaults.insert("남은3".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("남은4".to_string(), RuntimeValue::List(Vec::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("미리").map(value_to_string),
            Some("차림[O, I, T, O, T]".to_string())
        );
        assert_eq!(
            output.resources.get("값1"),
            Some(&RuntimeValue::String("O".to_string()))
        );
        assert_eq!(
            output.resources.get("값2"),
            Some(&RuntimeValue::String("I".to_string()))
        );
        assert_eq!(
            output.resources.get("값3"),
            Some(&RuntimeValue::String("T".to_string()))
        );
        assert_eq!(
            output.resources.get("빈가"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("남은3").map(value_to_string),
            Some("차림[]".to_string())
        );
        assert_eq!(
            output.resources.get("값4"),
            Some(&RuntimeValue::String("O".to_string()))
        );
        assert_eq!(
            output.resources.get("남은4").map(value_to_string),
            Some("차림[I, T]".to_string())
        );
    }

    #[test]
    fn std_grid_game_state_lifecycle_pause_resume() {
        let script = r#"
매틱:움직씨 = {
    초기 <- () 격자게임상태.초기화.
    상태0 <- (초기) 격자게임상태.상태.
    틱0 <- (초기) 격자게임상태.틱.
    진행 <- (초기, "진행") 격자게임상태.바꾸기.
    진행인가 <- (진행, "진행") 격자게임상태.상태인가.
    멈춤 <- (진행) 격자게임상태.멈춤.
    멈춤상태 <- (멈춤) 격자게임상태.상태.
    재개 <- (멈춤) 격자게임상태.재개.
    재개상태 <- (재개) 격자게임상태.상태.
    재개틱 <- (재개) 격자게임상태.틱.
}
"#;
        let program = DdnProgram::from_source(script, "std_grid_game_state.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("상태0".to_string(), RuntimeValue::String(String::new()));
        defaults.insert(
            "틱0".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
        );
        defaults.insert("진행인가".to_string(), RuntimeValue::Bool(false));
        defaults.insert("멈춤상태".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("재개상태".to_string(), RuntimeValue::String(String::new()));
        defaults.insert(
            "재개틱".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
        );
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("상태0"),
            Some(&RuntimeValue::String("준비".to_string()))
        );
        assert_eq!(
            output.resources.get("틱0"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(0)))
        );
        assert_eq!(
            output.resources.get("진행인가"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("멈춤상태"),
            Some(&RuntimeValue::String("멈춤".to_string()))
        );
        assert_eq!(
            output.resources.get("재개상태"),
            Some(&RuntimeValue::String("진행".to_string()))
        );
        assert_eq!(
            output.resources.get("재개틱"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(3)))
        );
    }

    #[test]
    fn std_grid_game_playable_catalog_lines_falling_score_and_tick() {
        let script = r#"
매틱:움직씨 = {
    이름들 <- () 테트로미노.이름목록.
    아이 <- ("I") 테트로미노.만들기.
    아이칸 <- (아이) 블록조각.칸목록.
    빈 <- ".".
    격0 <- (4, 3, 빈) 격자.만들기.
    격1 <- (격0, 1, 1, "P") 격자.바꾼값.
    격2 <- (격1, 0, 2, "X") 격자.바꾼값.
    격3 <- (격2, 1, 2, "X") 격자.바꾼값.
    격4 <- (격3, 2, 2, "X") 격자.바꾼값.
    격5 <- (격4, 3, 2, "X") 격자.바꾼값.
    찬줄 <- (격5, 빈) 격자줄.찬줄목록.
    지움 <- (격5, 빈) 격자줄.지우기.
    지운수 <- 지움.지운줄수.
    격후 <- 지움.격자.
    아래중 <- (격후, 1, 2) 격자.값.
    오 <- ("O") 테트로미노.만들기.
    낙0 <- (오, 2, 3) 낙하조각.만들기.
    배치0 <- (낙0) 낙하조각.배치.
    점0 <- () 격자게임점수.초기화.
    점1 <- (점0, 4) 격자게임점수.더하기.
    점2 <- (점1, 4) 격자게임점수.더하기.
    점3 <- (점2, 2) 격자게임점수.더하기.
    점4 <- (점3, 1) 격자게임점수.더하기.
    점수4 <- (점4) 격자게임점수.점수.
    줄4 <- (점4) 격자게임점수.줄수.
    레벨4 <- (점4) 격자게임점수.레벨.
    격 <- (4, 4, 빈) 격자.만들기.
    가방 <- (0, ("O", "I") 차림) 무작위가방.만들기.
    상태0 <- () 격자게임상태.초기화.
    진행상태 <- (상태0, "진행") 격자게임상태.바꾸기.
    낙 <- (오, 1, 0) 낙하조각.만들기.
    세션 <- (격, 가방, 진행상태, 점0, 낙) 격자게임세션.만들기.
    조작맵 <- () 입력사상.만들기.
    틱 <- (세션, 조작맵) 격자게임.한틱.
    고정 <- 틱.고정됐나.
    다음세션 <- 틱.세션.
    다음낙 <- (다음세션) 격자게임세션.낙하조각.
    위치 <- (다음낙) 낙하조각.위치.
}
"#;
        let program = DdnProgram::from_source(script, "std_grid_game_playable.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["이름들", "아이칸", "찬줄", "배치0", "위치"] {
            defaults.insert(key.to_string(), RuntimeValue::List(Vec::new()));
        }
        for key in ["지운수", "점수4", "줄4", "레벨4"] {
            defaults.insert(
                key.to_string(),
                RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
            );
        }
        defaults.insert("아래중".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("고정".to_string(), RuntimeValue::Bool(true));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("이름들").map(value_to_string),
            Some("차림[I, O, T, S, Z, J, L]".to_string())
        );
        assert_eq!(
            output.resources.get("아이칸").map(value_to_string),
            Some("차림[차림[-1, 0], 차림[0, 0], 차림[1, 0], 차림[2, 0]]".to_string())
        );
        assert_eq!(
            output.resources.get("찬줄").map(value_to_string),
            Some("차림[2]".to_string())
        );
        assert_eq!(
            output.resources.get("지운수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1)))
        );
        assert_eq!(
            output.resources.get("아래중"),
            Some(&RuntimeValue::String("P".to_string()))
        );
        assert_eq!(
            output.resources.get("배치0").map(value_to_string),
            Some("차림[차림[2, 3], 차림[3, 3], 차림[2, 4], 차림[3, 4]]".to_string())
        );
        assert_eq!(
            output.resources.get("점수4"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(2100)))
        );
        assert_eq!(
            output.resources.get("줄4"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(11)))
        );
        assert_eq!(
            output.resources.get("레벨4"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(2)))
        );
        assert_eq!(
            output.resources.get("고정"),
            Some(&RuntimeValue::Bool(false))
        );
        assert_eq!(
            output.resources.get("위치").map(value_to_string),
            Some("차림[1, 1]".to_string())
        );
    }

    #[test]
    fn std_grid_game_view_projects_text_cells_and_summary() {
        let script = r#"
매틱:움직씨 = {
    빈 <- ".".
    격0 <- (4, 4, 빈) 격자.만들기.
    격1 <- (격0, 0, 3, "X") 격자.바꾼값.
    가방 <- (0, ("O", "I") 차림) 무작위가방.만들기.
    상태0 <- () 격자게임상태.초기화.
    진행 <- (상태0, "진행") 격자게임상태.바꾸기.
    점 <- () 격자게임점수.초기화.
    오 <- ("O") 테트로미노.만들기.
    낙 <- (오, 1, 0) 낙하조각.만들기.
    세션 <- (격1, 가방, 진행, 점, 낙) 격자게임세션.만들기.
    칸목록 <- (세션, 빈, "O") 격자게임보기.칸목록.
    칸수 <- (칸목록) 길이.
    칸0 <- (칸목록, 0) 차림.값.
    칸1 <- (칸목록, 1) 차림.값.
    칸12 <- (칸목록, 12) 차림.값.
    원천0 <- 칸0.원천.
    원천1 <- 칸1.원천.
    원천12 <- 칸12.원천.
    값1 <- 칸1.값.
    문자판 <- (세션, 빈, "O") 격자게임보기.문자판.
    요약 <- (세션) 격자게임보기.상태요약.
    요약종류 <- 요약.__종류.
    요약틱 <- 요약.틱.
    요약점수 <- 요약.점수.
    요약줄수 <- 요약.줄수.
    요약레벨 <- 요약.레벨.
    요약위치 <- 요약.낙하조각위치.
}
"#;
        let program = DdnProgram::from_source(script, "std_grid_game_view.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "칸수".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
        );
        for key in ["원천0", "원천1", "원천12", "값1", "문자판", "요약종류"] {
            defaults.insert(key.to_string(), RuntimeValue::String(String::new()));
        }
        for key in ["요약틱", "요약점수", "요약줄수", "요약레벨"] {
            defaults.insert(
                key.to_string(),
                RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
            );
        }
        defaults.insert("요약위치".to_string(), RuntimeValue::List(Vec::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("칸수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(16)))
        );
        assert_eq!(
            output.resources.get("원천0"),
            Some(&RuntimeValue::String("빈칸".to_string()))
        );
        assert_eq!(
            output.resources.get("원천1"),
            Some(&RuntimeValue::String("낙하".to_string()))
        );
        assert_eq!(
            output.resources.get("원천12"),
            Some(&RuntimeValue::String("고정".to_string()))
        );
        assert_eq!(
            output.resources.get("값1"),
            Some(&RuntimeValue::String("O".to_string()))
        );
        assert_eq!(
            output.resources.get("문자판"),
            Some(&RuntimeValue::String(".OO.\n.OO.\n....\nX...".to_string()))
        );
        assert_eq!(
            output.resources.get("요약종류"),
            Some(&RuntimeValue::String(
                "std_grid_game_view_summary".to_string()
            ))
        );
        assert_eq!(
            output.resources.get("요약틱"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1)))
        );
        assert_eq!(
            output.resources.get("요약점수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(0)))
        );
        assert_eq!(
            output.resources.get("요약줄수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(0)))
        );
        assert_eq!(
            output.resources.get("요약레벨"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1)))
        );
        assert_eq!(
            output.resources.get("요약위치").map(value_to_string),
            Some("차림[1, 0]".to_string())
        );
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("요약") else {
            panic!("요약 must be pack");
        };
        assert_eq!(
            fields.get("상태"),
            Some(&RuntimeValue::String("진행".to_string()))
        );
    }

    #[test]
    fn std_grid_game_bogae_projects_rect_drawlist_and_size() {
        let script = r##"
매틱:움직씨 = {
    빈 <- ".".
    격0 <- (4, 4, 빈) 격자.만들기.
    격1 <- (격0, 0, 3, "X") 격자.바꾼값.
    가방 <- (0, ("O", "I") 차림) 무작위가방.만들기.
    상태0 <- () 격자게임상태.초기화.
    진행 <- (상태0, "진행") 격자게임상태.바꾸기.
    점 <- () 격자게임점수.초기화.
    오 <- ("O") 테트로미노.만들기.
    낙 <- (오, 1, 0) 낙하조각.만들기.
    세션 <- (격1, 가방, 진행, 점, 낙) 격자게임세션.만들기.
    목록 <- (세션, 빈, "O", 8) 격자게임보기.보개목록.
    크기 <- (세션, 8) 격자게임보기.보개크기.
    칸수 <- (목록) 길이.
    첫 <- (목록, 0) 차림.값.
    둘 <- (목록, 1) 차림.값.
    고정 <- (목록, 12) 차림.값.
    첫id <- 첫.id.
    첫결 <- 첫.결.
    첫x <- 첫.x.
    첫색 <- 첫.채움색.
    둘id <- 둘.id.
    둘x <- 둘.x.
    둘색 <- 둘.채움색.
    고정id <- 고정.id.
    고정y <- 고정.y.
    고정색 <- 고정.채움색.
    가로 <- 크기.가로.
    세로 <- 크기.세로.
}
"##;
        let program = DdnProgram::from_source(script, "std_grid_game_bogae.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "칸수".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
        );
        for key in ["첫id", "첫결", "첫색", "둘id", "둘색", "고정id", "고정색"] {
            defaults.insert(key.to_string(), RuntimeValue::String(String::new()));
        }
        for key in ["첫x", "둘x", "고정y", "가로", "세로"] {
            defaults.insert(
                key.to_string(),
                RuntimeValue::Fixed64(Fixed64::from_i64(-1)),
            );
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("칸수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(16)))
        );
        assert_eq!(
            output.resources.get("첫id"),
            Some(&RuntimeValue::String("격자게임셀_0_0".to_string()))
        );
        assert_eq!(
            output.resources.get("첫결"),
            Some(&RuntimeValue::String("#보개/2D.Rect".to_string()))
        );
        assert_eq!(
            output.resources.get("첫x"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(0)))
        );
        assert_eq!(
            output.resources.get("첫색"),
            Some(&RuntimeValue::String("#111111ff".to_string()))
        );
        assert_eq!(
            output.resources.get("둘id"),
            Some(&RuntimeValue::String("격자게임셀_0_1".to_string()))
        );
        assert_eq!(
            output.resources.get("둘x"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(8)))
        );
        assert_eq!(
            output.resources.get("둘색"),
            Some(&RuntimeValue::String("#ffcc00ff".to_string()))
        );
        assert_eq!(
            output.resources.get("고정id"),
            Some(&RuntimeValue::String("격자게임셀_3_0".to_string()))
        );
        assert_eq!(
            output.resources.get("고정y"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(24)))
        );
        assert_eq!(
            output.resources.get("고정색"),
            Some(&RuntimeValue::String("#4a90e2ff".to_string()))
        );
        assert_eq!(
            output.resources.get("가로"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(32)))
        );
        assert_eq!(
            output.resources.get("세로"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(32)))
        );
    }

    #[test]
    fn std_grid_game_rules_hold_ghost_and_wall_kick_helpers() {
        let script = r##"
매틱:움직씨 = {
    빈 <- ".".
    막힘 <- ("X") 차림.
    격 <- (4, 6, 빈) 격자.만들기.
    가방0 <- (0, ("I", "O") 차림) 무작위가방.만들기.
    상태0 <- () 격자게임상태.초기화.
    진행 <- (상태0, "진행") 격자게임상태.바꾸기.
    점 <- () 격자게임점수.초기화.
    티 <- ("T") 테트로미노.만들기.
    오 <- ("O") 테트로미노.만들기.
    낙T <- (티, 0, 1) 낙하조각.만들기.
    낙O <- (오, 1, 0) 낙하조각.만들기.
    홀드0 <- () 격자게임홀드.초기화.
    안씀 <- (홀드0) 격자게임홀드.썼나.
    교체1 <- (홀드0, 낙T, 가방0, 2, 0) 격자게임홀드.교체.
    홀드1 <- 교체1.홀드.
    홀드1칸 <- (홀드1) 격자게임홀드.칸.
    홀드1씀 <- (홀드1) 격자게임홀드.썼나.
    낙1 <- 교체1.낙하조각.
    낙1위치 <- (낙1) 낙하조각.위치.
    홀드2준비 <- (홀드1) 격자게임홀드.초기화턴.
    홀드2씀 <- (홀드2준비) 격자게임홀드.썼나.
    세션 <- (격, 가방0, 진행, 점, 낙O) 격자게임세션.만들기.
    유령 <- (세션, 막힘) 격자게임보기.유령조각.
    유령위치 <- (유령) 낙하조각.위치.
    유령보개 <- (세션, 빈, "O", "G", 4, 막힘) 격자게임보기.유령보개목록.
    낙하칸 <- (유령보개, 1) 차림.값.
    유령칸 <- (유령보개, 17) 차림.값.
    낙하색 <- 낙하칸.채움색.
    유령색 <- 유령칸.채움색.
    회전 <- (낙T, 격, 막힘, "오른쪽") 격자게임.회전시도.
    회전성공 <- 회전.성공.
    회전오프셋 <- 회전.오프셋.
    회전낙 <- 회전.낙하조각.
    회전위치 <- (회전낙) 낙하조각.위치.
}
"##;
        let program = DdnProgram::from_source(script, "std_grid_game_rules.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["홀드1칸", "낙1위치", "유령위치", "회전오프셋", "회전위치"] {
            defaults.insert(key.to_string(), RuntimeValue::None);
        }
        for key in ["안씀", "홀드1씀", "홀드2씀", "회전성공"] {
            defaults.insert(key.to_string(), RuntimeValue::Bool(false));
        }
        for key in ["낙하색", "유령색"] {
            defaults.insert(key.to_string(), RuntimeValue::String(String::new()));
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("안씀"),
            Some(&RuntimeValue::Bool(false))
        );
        assert_eq!(
            output.resources.get("홀드1칸").map(value_to_string),
            Some("(__종류: std_block_piece, 칸들: 차림[차림[-1, 0], 차림[0, 0], 차림[1, 0], 차림[0, 1]])".to_string())
        );
        assert_eq!(
            output.resources.get("홀드1씀"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("낙1위치").map(value_to_string),
            Some("차림[2, 0]".to_string())
        );
        assert_eq!(
            output.resources.get("홀드2씀"),
            Some(&RuntimeValue::Bool(false))
        );
        assert_eq!(
            output.resources.get("유령위치").map(value_to_string),
            Some("차림[1, 4]".to_string())
        );
        assert_eq!(
            output.resources.get("낙하색"),
            Some(&RuntimeValue::String("#ffcc00ff".to_string()))
        );
        assert_eq!(
            output.resources.get("유령색"),
            Some(&RuntimeValue::String("#88ffffff".to_string()))
        );
        assert_eq!(
            output.resources.get("회전성공"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("회전오프셋").map(value_to_string),
            Some("차림[1, 0]".to_string())
        );
        assert_eq!(
            output.resources.get("회전위치").map(value_to_string),
            Some("차림[1, 1]".to_string())
        );
    }

    #[test]
    fn std_unit_closure_temperature_smoke() {
        let script = r#"
매틱:움직씨 = {
    온도동치 <- 25@C == 77@F.
    온도차이확인 <- (30@C - 20@C) == 10@K.
}
"#;
        let program = DdnProgram::from_source(script, "std_unit_closure.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("온도동치".to_string(), RuntimeValue::Bool(false));
        defaults.insert("온도차이확인".to_string(), RuntimeValue::Bool(false));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        for key in ["온도동치", "온도차이확인"] {
            match output.resources.get(key) {
                Some(RuntimeValue::Bool(value)) => assert!(*value, "{key}"),
                other => panic!("{key} must be bool, got {:?}", other),
            }
        }
    }

    #[test]
    fn std_input_map_closure_runtime_maps_explicit_and_default_keys() {
        let explicit_map = make_std_input_map(BTreeMap::from([
            (
                "왼쪽".to_string(),
                RuntimeValue::String("ArrowLeft".to_string()),
            ),
            (
                "오른쪽".to_string(),
                RuntimeValue::String("ArrowRight".to_string()),
            ),
            (
                "위".to_string(),
                RuntimeValue::String("ArrowUp".to_string()),
            ),
            (
                "아래".to_string(),
                RuntimeValue::String("ArrowDown".to_string()),
            ),
            (
                "확인".to_string(),
                RuntimeValue::String("Space".to_string()),
            ),
        ]));
        let explicit_fields = std_input_map_fields(&explicit_map).expect("input map fields");
        let input_state = InputState::new(KEY_D, 0);
        assert!(input_map_action_pressed(
            &input_state,
            &explicit_fields,
            "오른쪽"
        ));
        assert!(!input_map_action_pressed(
            &input_state,
            &explicit_fields,
            "확인"
        ));

        let script = r#"
매틱:움직씨 = {
    기본 <- () 입력사상.만들기.
    방향 <- (기본) 입력사상.방향.
    오른쪽 <- (기본, "오른쪽") 입력사상.동작.
    확인 <- (기본, "확인") 입력사상.동작.
}
"#;
        let program = DdnProgram::from_source(script, "std_input_map_closure.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut input = empty_input();
        input.keys_pressed = KEY_D;
        input.last_key_name = "ArrowRight".to_string();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("방향".to_string(), RuntimeValue::List(Vec::new()));
        defaults.insert("오른쪽".to_string(), RuntimeValue::Bool(false));
        defaults.insert("확인".to_string(), RuntimeValue::Bool(true));
        let output = runner
            .run_update(&world, &input, &defaults)
            .expect("run update");
        assert_eq!(
            output.resources.get("방향").map(value_to_string),
            Some("차림[1, 0]".to_string())
        );
        assert_eq!(
            output.resources.get("오른쪽"),
            Some(&RuntimeValue::Bool(true))
        );
        assert_eq!(
            output.resources.get("확인"),
            Some(&RuntimeValue::Bool(false))
        );
    }

    #[test]
    fn template_format_can_render_temperature_in_celsius_and_fahrenheit() {
        let script = r#"
매틱:움직씨 = {
    섭씨텍스트 <- (t=298.15@K) 글무늬{"섭씨={t|@.1C}"}.
    화씨텍스트 <- (t=298.15@K) 글무늬{"화씨={t|@.1F}"}.
}
"#;
        let program =
            DdnProgram::from_source(script, "temperature_template_unit.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "섭씨텍스트".to_string(),
            RuntimeValue::String(String::new()),
        );
        defaults.insert(
            "화씨텍스트".to_string(),
            RuntimeValue::String(String::new()),
        );
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("섭씨텍스트") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "섭씨=25.0@C"),
            other => panic!("섭씨텍스트 must be string, got {:?}", other),
        }
        match output.resources.get("화씨텍스트") {
            Some(RuntimeValue::String(value)) => assert_eq!(value, "화씨=77.0@F"),
            other => panic!("화씨텍스트 must be string, got {:?}", other),
        }
    }

    #[test]
    fn template_format_defaults_temperature_display_to_kelvin() {
        let script = r#"
매틱:움직씨 = {
    기본텍스트 <- (t=25@C) 글무늬{"온도={t}"}.
}
"#;
        let program =
            DdnProgram::from_source(script, "temperature_template_default.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert(
            "기본텍스트".to_string(),
            RuntimeValue::String(String::new()),
        );
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("기본텍스트") {
            Some(RuntimeValue::String(value)) => {
                assert!(value.ends_with("@K"), "unexpected value: {}", value)
            }
            other => panic!("기본텍스트 must be string, got {:?}", other),
        }
    }

    #[test]
    fn regex_is_age3_feature_gated() {
        let script = r#"
매틱:움직씨 = {
    결과 <- ("a1", 정규식{"[0-9]+"}) 정규찾기.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age2);
        let err = match DdnProgram::from_source(script, "regex_age2.ddn") {
            Ok(_) => panic!("age gate"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_AGE_NOT_AVAILABLE"),
            "expected age gate code, got {err}"
        );
        assert!(
            err.contains("regex_api"),
            "expected regex feature, got {err}"
        );
    }

    #[test]
    fn quantifier_is_age4_feature_gated() {
        let script = r#"
매틱:움직씨 = {
    n 이 자연수 낱낱에 대해 {
        없음.
    }.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age3);
        let err = match DdnProgram::from_source(script, "quantifier_age3.ddn") {
            Ok(_) => panic!("age gate"),
            Err(err) => err,
        };
        assert!(
            err.contains("E_AGE_NOT_AVAILABLE"),
            "expected age gate code, got {err}"
        );
        assert!(
            err.contains("logic_quantifier"),
            "expected quantifier feature, got {err}"
        );
    }

    #[test]
    fn quantifier_statement_runs_as_proof_only_noop() {
        let script = r#"
매틱:움직씨 = {
    결과 <- 3.
    n 이 자연수 낱낱에 대해 {
        없음.
    }.
}
"#;
        let _age = AgeTargetTestGuard::new(AgeTarget::Age4);
        let program = DdnProgram::from_source(script, "quantifier_age4.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("결과".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        assert_eq!(
            extract_fixed(&output.resources, "결과"),
            Fixed64::from_i64(3)
        );
    }

    #[test]
    fn numeric_family_constructors_render_and_normalize() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    큰 := ("123456789012345678901234567890") 바른수.
    나눔 := (2, 4) 나눔수.
    곱 := (84) 곱수.
    요약 <- (큰=큰, 나눔=나눔, 곱=곱) 글무늬{"{큰}|{나눔}|{곱}"}.
}
"#;
        let program = DdnProgram::from_v25_source(script, "numeric_family_ctor.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("큰".to_string(), RuntimeValue::None);
        defaults.insert("나눔".to_string(), RuntimeValue::None);
        defaults.insert("곱".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "123456789012345678901234567890|1/2|2^2 * 3 * 7");
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_alias_constructors_are_supported() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    수값 := (3.25 셈수로).
    정 := ("3") int.
    큰 := ("9007199254740993") 바른수.
    나눔 := (6, 9) rational.
    곱 := (72) factor.
    요약 <- (수값=수값, 정=정, 큰=큰, 나눔=나눔, 곱=곱) 글무늬{"{수값}|{정}|{큰}|{나눔}|{곱}"}.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_alias_ctor.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("수값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("정".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("큰".to_string(), RuntimeValue::None);
        defaults.insert("나눔".to_string(), RuntimeValue::None);
        defaults.insert("곱".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "3.25|3|9007199254740993|2/3|2^3 * 3^2");
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn relation_solve_surface_parses_and_runs() {
        let script = r#"
매틱:움직씨 = {
    rel <- ((#ascii) 수식{2*x + 3}) =:= ((#ascii) 수식{7}).
    결과 <- (rel) 방정식풀기.
}
"#;
        let program = DdnProgram::from_source(script, "relation_solve.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("rel".to_string(), RuntimeValue::None);
        defaults.insert("결과".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("결과") else {
            panic!("결과 must be relation solve pack");
        };
        assert_eq!(
            fields.get(RELATION_SOLVE_RESULT_KIND_FIELD),
            Some(&RuntimeValue::String(
                RELATION_SOLVE_RESULT_SUCCESS.to_string()
            ))
        );
        assert_eq!(
            fields.get(RELATION_SOLVE_VAR_FIELD),
            Some(&RuntimeValue::String("x".to_string()))
        );
        assert_eq!(output.work_cost.counters.solver_evaluations, 1);
    }

    #[test]
    fn relation_eq_infix_runtime_stores_relation_pack() {
        let script = r#"
매틱:움직씨 = {
    관계 <- ((#ascii) 수식{2*x + 3}) =:= ((#ascii) 수식{7}).
}
"#;
        let program = DdnProgram::from_source(script, "relation_eq_pack.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("관계") else {
            panic!("관계 must be relation pack");
        };
        assert_eq!(
            fields.get(RELATION_KIND_FIELD),
            Some(&RuntimeValue::String(RELATION_KIND_EQUATION.to_string()))
        );
        assert!(matches!(
            fields.get(RELATION_LEFT_FIELD),
            Some(RuntimeValue::Formula(_))
        ));
        assert!(matches!(
            fields.get(RELATION_RIGHT_FIELD),
            Some(RuntimeValue::Formula(_))
        ));
    }

    #[test]
    fn connect_jitgi_runtime_matches_relation_eq_pack() {
        let script = r#"
매틱:움직씨 = {
    잇기관계 <- ((#ascii) 수식{2*x + 3}, (#ascii) 수식{7}) 잇기.
    직접관계 <- ((#ascii) 수식{2*x + 3}) =:= ((#ascii) 수식{7}).
}
"#;
        let program = DdnProgram::from_source(script, "connect_jitgi_pack.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("잇기관계".to_string(), RuntimeValue::None);
        defaults.insert("직접관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(jitgi)) = output.resources.get("잇기관계") else {
            panic!("잇기관계 must be relation pack");
        };
        let Some(RuntimeValue::Pack(direct)) = output.resources.get("직접관계") else {
            panic!("직접관계 must be relation pack");
        };
        assert_eq!(jitgi, direct);
        assert_eq!(
            jitgi.get(RELATION_KIND_FIELD),
            Some(&RuntimeValue::String(RELATION_KIND_EQUATION.to_string()))
        );
    }

    #[test]
    fn connect_endpoint_equal_runtime_stores_endpoint_relation_pack() {
        let script = r#"
매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}
"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_equal.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint relation pack");
        };
        assert_eq!(
            fields.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_equality".to_string()))
        );
        assert_eq!(
            fields.get("왼쪽"),
            Some(&RuntimeValue::String("전지.양극.전압".to_string()))
        );
        assert_eq!(
            fields.get("오른쪽"),
            Some(&RuntimeValue::String("전구.왼핀.전압".to_string()))
        );
        assert_eq!(
            fields.get("규칙"),
            Some(&RuntimeValue::String("같게".to_string()))
        );
        assert_eq!(
            fields.get("채널"),
            Some(&RuntimeValue::String("전압".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_flow_runtime_stores_endpoint_flow_pack() {
        let script = r#"
매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전류는 흐르게) 잇기.
}
"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_flow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint flow pack");
        };
        assert_eq!(
            fields.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_flow".to_string()))
        );
        assert_eq!(
            fields.get("왼쪽"),
            Some(&RuntimeValue::String("전지.양극.전류".to_string()))
        );
        assert_eq!(
            fields.get("오른쪽"),
            Some(&RuntimeValue::String("전구.왼핀.전류".to_string()))
        );
        assert_eq!(
            fields.get("규칙"),
            Some(&RuntimeValue::String("흐르게".to_string()))
        );
        assert_eq!(
            fields.get("채널"),
            Some(&RuntimeValue::String("전류".to_string()))
        );
        assert_eq!(
            fields.get("부호규약"),
            Some(&RuntimeValue::String("left_plus_right_zero".to_string()))
        );
        assert_eq!(
            fields.get("방향"),
            Some(&RuntimeValue::String("왼쪽에서오른쪽".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_reverse_flow_runtime_stores_endpoint_flow_pack() {
        let script = r#"
매틱:움직씨 = {
    이음관계 <- 가계1.구매끝과 장터.소매끝을 (돈은 거슬러 흐르게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_reverse_flow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint reverse flow pack");
        };
        assert_eq!(
            fields.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_flow".to_string()))
        );
        assert_eq!(
            fields.get("왼쪽"),
            Some(&RuntimeValue::String("가계1.구매끝.돈".to_string()))
        );
        assert_eq!(
            fields.get("오른쪽"),
            Some(&RuntimeValue::String("장터.소매끝.돈".to_string()))
        );
        assert_eq!(
            fields.get("규칙"),
            Some(&RuntimeValue::String("거슬러 흐르게".to_string()))
        );
        assert_eq!(
            fields.get("채널"),
            Some(&RuntimeValue::String("돈".to_string()))
        );
        assert_eq!(
            fields.get("부호규약"),
            Some(&RuntimeValue::String("left_plus_right_zero".to_string()))
        );
        assert_eq!(
            fields.get("방향"),
            Some(&RuntimeValue::String("오른쪽에서왼쪽".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_rejects_carried_property_runtime_surface() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (재화가 돈에 실리게) 잇기.
}"#;
        assert!(DdnProgram::from_source(script, "connect_endpoint_carried.ddn").is_err());
    }

    #[test]
    fn connect_endpoint_carried_property_forward_runtime_stores_relation_set_pack() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 은행.대출창구와 기업1.차입끝을 (대출금은 흐르게, 위험이 대출금에 실리게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_carried_forward.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint relation set pack");
        };
        assert_eq!(
            fields.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_relation_set".to_string()))
        );
        let Some(RuntimeValue::List(relations)) = fields.get("관계들") else {
            panic!("관계들 must be a list");
        };
        assert_eq!(relations.len(), 2);
        let RuntimeValue::Pack(carried) = &relations[1] else {
            panic!("carried relation must be a pack");
        };
        assert_eq!(
            carried.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_carried_property".to_string()
            ))
        );
        assert_eq!(
            carried.get("왼쪽운반자"),
            Some(&RuntimeValue::String("은행.대출창구.대출금".to_string()))
        );
        assert_eq!(
            carried.get("오른쪽운반자"),
            Some(&RuntimeValue::String("기업1.차입끝.대출금".to_string()))
        );
        assert_eq!(
            carried.get("속성"),
            Some(&RuntimeValue::String("위험".to_string()))
        );
        assert_eq!(
            carried.get("운반채널"),
            Some(&RuntimeValue::String("대출금".to_string()))
        );
        assert_eq!(
            carried.get("운반규칙"),
            Some(&RuntimeValue::String("흐르게".to_string()))
        );
        assert_eq!(
            carried.get("운반방향"),
            Some(&RuntimeValue::String("왼쪽에서오른쪽".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_carried_property_reverse_runtime_stores_relation_set_pack() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 가계1.구매끝과 장터.소매끝을 (돈은 거슬러 흐르게, 재화가 돈에 실리게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_carried_reverse.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint relation set pack");
        };
        let Some(RuntimeValue::List(relations)) = fields.get("관계들") else {
            panic!("관계들 must be a list");
        };
        assert_eq!(relations.len(), 2);
        let RuntimeValue::Pack(carried) = &relations[1] else {
            panic!("carried relation must be a pack");
        };
        assert_eq!(
            carried.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_carried_property".to_string()
            ))
        );
        assert_eq!(
            carried.get("속성"),
            Some(&RuntimeValue::String("재화".to_string()))
        );
        assert_eq!(
            carried.get("운반채널"),
            Some(&RuntimeValue::String("돈".to_string()))
        );
        assert_eq!(
            carried.get("운반규칙"),
            Some(&RuntimeValue::String("거슬러 흐르게".to_string()))
        );
        assert_eq!(
            carried.get("운반방향"),
            Some(&RuntimeValue::String("오른쪽에서왼쪽".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_multi_inner_runtime_stores_relation_set_pack() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 전류는 흐르게) 잇기.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_multi.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint relation set pack");
        };
        assert_eq!(
            fields.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_relation_set".to_string()))
        );
        assert_eq!(
            fields.get("왼쪽끝"),
            Some(&RuntimeValue::String("전지.양극".to_string()))
        );
        assert_eq!(
            fields.get("오른쪽끝"),
            Some(&RuntimeValue::String("전구.왼핀".to_string()))
        );
        let Some(RuntimeValue::List(relations)) = fields.get("관계들") else {
            panic!("관계들 must be a list");
        };
        assert_eq!(relations.len(), 2);
        let RuntimeValue::Pack(first) = &relations[0] else {
            panic!("first relation must be a pack");
        };
        let RuntimeValue::Pack(second) = &relations[1] else {
            panic!("second relation must be a pack");
        };
        assert_eq!(
            first.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_equality".to_string()))
        );
        assert_eq!(
            first.get("채널"),
            Some(&RuntimeValue::String("전압".to_string()))
        );
        assert_eq!(
            second.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_flow".to_string()))
        );
        assert_eq!(
            second.get("채널"),
            Some(&RuntimeValue::String("전류".to_string()))
        );
        assert_eq!(
            second.get("방향"),
            Some(&RuntimeValue::String("왼쪽에서오른쪽".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_multi_inner_econ_runtime_preserves_source_order() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 가계1.구매끝과 장터.소매끝을 (체결값은 같게, 재화는 흐르게, 돈은 거슬러 흐르게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_multi_econ.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint relation set pack");
        };
        let Some(RuntimeValue::List(relations)) = fields.get("관계들") else {
            panic!("관계들 must be a list");
        };
        assert_eq!(relations.len(), 3);
        let channels = relations
            .iter()
            .map(|item| {
                let RuntimeValue::Pack(fields) = item else {
                    panic!("relation item must be a pack");
                };
                fields.get("채널").cloned()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            channels,
            vec![
                Some(RuntimeValue::String("체결값".to_string())),
                Some(RuntimeValue::String("재화".to_string())),
                Some(RuntimeValue::String("돈".to_string()))
            ]
        );
    }

    #[test]
    fn connect_endpoint_statement_append_same_pair_runtime_stores_statement_set_pack() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    이음관계 <- 전지.양극과 전구.왼핀을 (전류는 흐르게) 잇기.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_statement_append_same.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint statement set pack");
        };
        assert_eq!(
            fields.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_statement_set".to_string()))
        );
        assert_eq!(
            fields.get("대상"),
            Some(&RuntimeValue::String("이음관계".to_string()))
        );
        let Some(RuntimeValue::List(items)) = fields.get("이음들") else {
            panic!("이음들 must be a list");
        };
        assert_eq!(items.len(), 2);
        let RuntimeValue::Pack(first) = &items[0] else {
            panic!("first statement must be a pack");
        };
        let RuntimeValue::Pack(second) = &items[1] else {
            panic!("second statement must be a pack");
        };
        assert_eq!(
            first.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_equality".to_string()))
        );
        assert_eq!(
            second.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_flow".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_statement_append_mixed_pair_runtime_stores_statement_set_pack() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    이음관계 <- 은행.대출창구와 기업1.차입끝을 (대출금은 흐르게, 위험이 대출금에 실리게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_statement_append_mixed.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("이음관계") else {
            panic!("이음관계 must be endpoint statement set pack");
        };
        let Some(RuntimeValue::List(items)) = fields.get("이음들") else {
            panic!("이음들 must be a list");
        };
        assert_eq!(items.len(), 2);
        let RuntimeValue::Pack(second) = &items[1] else {
            panic!("second statement must be a pack");
        };
        assert_eq!(
            second.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_relation_set".to_string()))
        );
        let Some(RuntimeValue::List(relations)) = second.get("관계들") else {
            panic!("mixed second statement 관계들 must be a list");
        };
        assert_eq!(relations.len(), 2);
        let RuntimeValue::Pack(carried) = &relations[1] else {
            panic!("carried relation must be a pack");
        };
        assert_eq!(
            carried.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_carried_property".to_string()
            ))
        );
    }

    #[test]
    fn connect_endpoint_normalize_single_runtime_returns_one_relation() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    목록 <- (이음관계) 이음관계.관계목록.
    정규 <- (이음관계) 이음관계.정규화.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_normalize_single.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        defaults.insert("목록".to_string(), RuntimeValue::None);
        defaults.insert("정규".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::List(list)) = output.resources.get("목록") else {
            panic!("목록 must be a list");
        };
        assert_eq!(list.len(), 1);
        let RuntimeValue::Pack(first) = &list[0] else {
            panic!("first relation must be a pack");
        };
        assert_eq!(
            first.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_equality".to_string()))
        );
        let Some(RuntimeValue::Pack(normalized)) = output.resources.get("정규") else {
            panic!("정규 must be a pack");
        };
        assert_eq!(
            normalized.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_relation_flat_set".to_string()
            ))
        );
        assert!(matches!(
            normalized.get("개수"),
            Some(RuntimeValue::Fixed64(value)) if value.int_part() == 1
        ));
    }

    #[test]
    fn connect_endpoint_normalize_statement_set_flattens_nested_relation_set() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    이음관계 <- 은행.대출창구와 기업1.차입끝을 (대출금은 흐르게, 위험이 대출금에 실리게) 잇기.
    목록 <- (이음관계) 이음관계.관계목록.
    정규 <- (이음관계) 이음관계.정규화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_normalize_statement_set.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        defaults.insert("목록".to_string(), RuntimeValue::None);
        defaults.insert("정규".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::List(list)) = output.resources.get("목록") else {
            panic!("목록 must be a list");
        };
        assert_eq!(list.len(), 3);
        let kinds = list
            .iter()
            .map(|item| {
                let RuntimeValue::Pack(fields) = item else {
                    panic!("relation item must be a pack");
                };
                fields.get("__이음관계종류").cloned()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            kinds,
            vec![
                Some(RuntimeValue::String("endpoint_equality".to_string())),
                Some(RuntimeValue::String("endpoint_flow".to_string())),
                Some(RuntimeValue::String(
                    "endpoint_carried_property".to_string()
                )),
            ]
        );
        let Some(RuntimeValue::Pack(normalized)) = output.resources.get("정규") else {
            panic!("정규 must be a pack");
        };
        assert!(matches!(
            normalized.get("개수"),
            Some(RuntimeValue::Fixed64(value)) if value.int_part() == 3
        ));
        let Some(RuntimeValue::List(relations)) = normalized.get("관계들") else {
            panic!("normalized 관계들 must be a list");
        };
        assert_eq!(relations.len(), 3);
    }

    #[test]
    fn connect_endpoint_formula_relation_bridge_maps_endpoint_paths_to_ascii_vars() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 전압은 흐르게) 잇기.
    관계들 <- (이음관계) 이음관계.방정식목록.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_formula_relation_bridge.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        defaults.insert("관계들".to_string(), RuntimeValue::None);
        defaults.insert("방정식묶음".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::List(relations)) = output.resources.get("관계들") else {
            panic!("관계들 must be a list");
        };
        assert_eq!(relations.len(), 2);
        let RuntimeValue::Pack(first_relation) = &relations[0] else {
            panic!("first formula relation must be a pack");
        };
        assert_eq!(
            first_relation.get("__관계종류"),
            Some(&RuntimeValue::String("방정식".to_string()))
        );
        let Some(RuntimeValue::Formula(left)) = first_relation.get("왼쪽") else {
            panic!("first left must be formula");
        };
        let Some(RuntimeValue::Formula(right)) = first_relation.get("오른쪽") else {
            panic!("first right must be formula");
        };
        assert_eq!(left.raw, "ep_001");
        assert_eq!(right.raw, "ep_002");

        let Some(RuntimeValue::Pack(set)) = output.resources.get("방정식묶음") else {
            panic!("방정식묶음 must be a pack");
        };
        assert_eq!(
            set.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_formula_relation_set".to_string()
            ))
        );
        let Some(RuntimeValue::List(mappings)) = set.get("변수사상") else {
            panic!("변수사상 must be a list");
        };
        assert_eq!(mappings.len(), 2);
        let RuntimeValue::Pack(first_mapping) = &mappings[0] else {
            panic!("first mapping must be a pack");
        };
        assert_eq!(
            first_mapping.get("변수"),
            Some(&RuntimeValue::String("ep_001".to_string()))
        );
        assert_eq!(
            first_mapping.get("경로"),
            Some(&RuntimeValue::String("전지.양극.전압".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_formula_relation_solve_uses_explicit_relation_list() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 전압은 흐르게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
    관계들 <- 방정식묶음.관계들.
    결과 <- (관계들) 방정식풀기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_formula_relation_solve.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        defaults.insert("방정식묶음".to_string(), RuntimeValue::None);
        defaults.insert("관계들".to_string(), RuntimeValue::None);
        defaults.insert("결과".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(result)) = output.resources.get("결과") else {
            panic!("결과 must be a pack");
        };
        assert_eq!(
            result.get("__풀이결과종류"),
            Some(&RuntimeValue::String("성공".to_string()))
        );
        let Some(RuntimeValue::Pack(bindings)) = result.get("해") else {
            panic!("해 must be a pack");
        };
        assert!(bindings.contains_key("ep_001"));
        assert!(bindings.contains_key("ep_002"));
    }

    #[test]
    fn connect_endpoint_formula_relation_rejects_carried_property_metadata() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 은행.대출창구와 기업1.차입끝을 (대출금은 흐르게, 위험이 대출금에 실리게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_formula_relation_unsupported.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        defaults.insert("방정식묶음".to_string(), RuntimeValue::None);
        assert!(runner
            .run_update(&world, &empty_input(), &defaults)
            .is_err());
    }

    #[test]
    fn connect_endpoint_boundary_value_injection_appends_relation_packs() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_boundary_value_injection.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let formula_set = output
            .resources
            .get("방정식묶음")
            .expect("방정식묶음")
            .clone();
        let value_list = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let injected_relation_list =
            eval_endpoint_boundary_value_relation_list(&[formula_set.clone(), value_list.clone()])
                .expect("value relation list");
        let RuntimeValue::List(injected_relations) = &injected_relation_list else {
            panic!("값관계들 must be a list");
        };
        assert_eq!(injected_relations.len(), 1);
        let RuntimeValue::Pack(injected_relation) = &injected_relations[0] else {
            panic!("injected relation must be a pack");
        };
        assert_eq!(
            injected_relation.get("__관계종류"),
            Some(&RuntimeValue::String("방정식".to_string()))
        );
        let Some(RuntimeValue::Formula(left)) = injected_relation.get("왼쪽") else {
            panic!("injected left must be formula");
        };
        let Some(RuntimeValue::Formula(right)) = injected_relation.get("오른쪽") else {
            panic!("injected right must be formula");
        };
        assert_eq!(left.raw, "ep_001");
        assert_eq!(right.raw, "5");

        let injected_set =
            eval_endpoint_boundary_value_injection(&[formula_set, value_list]).expect("inject");
        let RuntimeValue::Pack(set) = &injected_set else {
            panic!("주입묶음 must be a pack");
        };
        assert_eq!(
            set.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_formula_relation_set_with_values".to_string()
            ))
        );
        assert_eq!(
            set.get("개수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(2)))
        );
        assert_eq!(
            set.get("주입개수"),
            Some(&RuntimeValue::Fixed64(Fixed64::from_i64(1)))
        );
        let Some(RuntimeValue::List(all_relations)) = set.get("관계들") else {
            panic!("combined 관계들 must be a list");
        };
        assert_eq!(all_relations.len(), 2);
    }

    #[test]
    fn connect_endpoint_boundary_value_solve_remap_accepts_injected_formula_set() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_boundary_value_solve.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let formula_set = output
            .resources
            .get("방정식묶음")
            .expect("방정식묶음")
            .clone();
        let value_list = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let injected_set =
            eval_endpoint_boundary_value_injection(&[formula_set.clone(), value_list])
                .expect("inject");
        let RuntimeValue::Pack(injected_fields) = &injected_set else {
            panic!("주입묶음 must be a pack");
        };
        let relations_value = injected_fields.get("관계들").expect("관계들").clone();
        let relations = expect_equation_relations(&[relations_value]).expect("relations");
        let solve = eval_relation_solve_result(&relations).expect("solve");
        let remapped = eval_endpoint_solve_result_remap(&[injected_set, solve]).expect("remap");
        let RuntimeValue::Pack(remap) = &remapped else {
            panic!("원복 must be a pack");
        };
        assert_eq!(
            remap.get("풀이결과종류"),
            Some(&RuntimeValue::String("성공".to_string()))
        );
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        assert_eq!(values.len(), 2);
        let RuntimeValue::Pack(first) = &values[0] else {
            panic!("first value must be a pack");
        };
        assert_eq!(
            first.get("경로"),
            Some(&RuntimeValue::String("전지.양극.전압".to_string()))
        );
        assert_eq!(first.get("값").map(value_to_string).as_deref(), Some("5"));
    }

    #[test]
    fn connect_endpoint_boundary_value_rejects_unsupported_inputs() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_boundary_value_bad_base.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for key in ["이음관계", "방정식묶음"] {
            defaults.insert(key.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let formula_set = output
            .resources
            .get("방정식묶음")
            .expect("방정식묶음")
            .clone();

        let duplicate =
            endpoint_boundary_test_values(&[("전지.양극.전압", 5), ("전지.양극.전압", 6)]);
        let err = eval_endpoint_boundary_value_injection(&[formula_set.clone(), duplicate])
            .expect_err("duplicate must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_value_duplicate_path"),
            "{err}"
        );

        let unknown = endpoint_boundary_test_values(&[("없는.끝.전압", 5)]);
        let err = eval_endpoint_boundary_value_injection(&[formula_set.clone(), unknown])
            .expect_err("unknown must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_value_unknown_path"),
            "{err}"
        );

        let bad_value = endpoint_boundary_test_values_raw(vec![(
            "전지.양극.전압",
            RuntimeValue::String("5".to_string()),
        )]);
        let err = eval_endpoint_boundary_value_injection(&[formula_set, bad_value])
            .expect_err("non numeric must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_value_non_numeric"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_explicit_solve_equal_value_returns_endpoint_values() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_explicit_solve_equal.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let values = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let remapped = eval_endpoint_explicit_solve(&[relation, values]).expect("explicit solve");
        let RuntimeValue::Pack(remap) = &remapped else {
            panic!("원복 must be a pack");
        };
        assert_eq!(
            remap.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_solve_result".to_string()))
        );
        assert_eq!(
            remap.get("풀이결과종류"),
            Some(&RuntimeValue::String("성공".to_string()))
        );
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        assert_eq!(values.len(), 2);
        let RuntimeValue::Pack(first) = &values[0] else {
            panic!("first value must be a pack");
        };
        let RuntimeValue::Pack(second) = &values[1] else {
            panic!("second value must be a pack");
        };
        assert_eq!(first.get("값").map(value_to_string).as_deref(), Some("5"));
        assert_eq!(second.get("값").map(value_to_string).as_deref(), Some("5"));
    }

    #[test]
    fn connect_endpoint_explicit_solve_flow_value_returns_opposite_endpoint_value() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전류는 흐르게) 잇기.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_explicit_solve_flow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let values = endpoint_boundary_test_values(&[("전지.양극.전류", 5)]);
        let remapped = eval_endpoint_explicit_solve(&[relation, values]).expect("explicit solve");
        let RuntimeValue::Pack(remap) = &remapped else {
            panic!("원복 must be a pack");
        };
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        let RuntimeValue::Pack(left) = &values[0] else {
            panic!("left value must be a pack");
        };
        let RuntimeValue::Pack(right) = &values[1] else {
            panic!("right value must be a pack");
        };
        assert_eq!(left.get("값").map(value_to_string).as_deref(), Some("5"));
        assert_eq!(right.get("값").map(value_to_string).as_deref(), Some("-5"));
    }

    #[test]
    fn connect_endpoint_explicit_solve_flat_set_skips_public_normalize_step() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    정규 <- (이음관계) 이음관계.정규화.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_explicit_solve_flat.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "정규"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let flat = output.resources.get("정규").expect("정규").clone();
        let values = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let remapped = eval_endpoint_explicit_solve(&[flat, values]).expect("explicit solve");
        let RuntimeValue::Pack(remap) = &remapped else {
            panic!("원복 must be a pack");
        };
        assert_eq!(
            remap.get("풀이결과종류"),
            Some(&RuntimeValue::String("성공".to_string()))
        );
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        assert_eq!(values.len(), 2);
    }

    #[test]
    fn connect_endpoint_explicit_solve_rejects_unsupported_and_boundary_errors() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 은행.대출창구와 기업1.차입끝을 (대출금은 흐르게, 위험이 대출금에 실리게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_explicit_solve_unsupported.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        assert!(eval_endpoint_explicit_solve(&[relation, RuntimeValue::List(vec![])]).is_err());

        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_explicit_solve_duplicate.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let duplicate =
            endpoint_boundary_test_values(&[("전지.양극.전압", 5), ("전지.양극.전압", 6)]);
        let err =
            eval_endpoint_explicit_solve(&[relation, duplicate]).expect_err("duplicate must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_value_duplicate_path"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_unit_boundary_injection_records_unit_metadata() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_unit_boundary_injection.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let formula_set = output
            .resources
            .get("방정식묶음")
            .expect("방정식묶음")
            .clone();
        let value_list = endpoint_boundary_test_values_unit(&[("전지.양극.전압", 5, UnitDim::KRW)]);
        let injected_relation_list =
            eval_endpoint_boundary_value_relation_list(&[formula_set.clone(), value_list.clone()])
                .expect("value relation list");
        let RuntimeValue::List(injected_relations) = &injected_relation_list else {
            panic!("값관계들 must be a list");
        };
        let RuntimeValue::Pack(relation) = &injected_relations[0] else {
            panic!("injected relation must be a pack");
        };
        let Some(RuntimeValue::Formula(right)) = relation.get("오른쪽") else {
            panic!("injected right must be formula");
        };
        assert_eq!(right.raw, "5");

        let injected_set =
            eval_endpoint_boundary_value_injection(&[formula_set, value_list]).expect("inject");
        let RuntimeValue::Pack(set) = &injected_set else {
            panic!("주입묶음 must be a pack");
        };
        let Some(RuntimeValue::List(injected)) = set.get("주입값들") else {
            panic!("주입값들 must be a list");
        };
        let RuntimeValue::Pack(first) = &injected[0] else {
            panic!("injected value must be a pack");
        };
        assert_eq!(
            first.get("값").map(value_to_string).as_deref(),
            Some("5@KRW")
        );
        assert_eq!(
            first.get("단위차원"),
            Some(&RuntimeValue::String("KRW".to_string()))
        );
        assert_eq!(
            first.get("단위기호"),
            Some(&RuntimeValue::String("KRW".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_unit_boundary_solve_remap_restores_unit_values() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전류는 흐르게) 잇기.
}"#;
        let program = DdnProgram::from_source(script, "connect_endpoint_unit_boundary_solve.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let values = endpoint_boundary_test_values_unit(&[("전지.양극.전류", 5, UnitDim::KRW)]);
        let remapped = eval_endpoint_explicit_solve(&[relation, values]).expect("explicit solve");
        let RuntimeValue::Pack(remap) = &remapped else {
            panic!("원복 must be a pack");
        };
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        let RuntimeValue::Pack(left) = &values[0] else {
            panic!("left value must be a pack");
        };
        let RuntimeValue::Pack(right) = &values[1] else {
            panic!("right value must be a pack");
        };
        assert_eq!(
            left.get("값").map(value_to_string).as_deref(),
            Some("5@KRW")
        );
        assert_eq!(
            right.get("값").map(value_to_string).as_deref(),
            Some("-5@KRW")
        );
    }

    #[test]
    fn connect_endpoint_unit_boundary_rejects_dim_and_currency_conflicts() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_unit_boundary_conflict.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let formula_set = output
            .resources
            .get("방정식묶음")
            .expect("방정식묶음")
            .clone();

        let dim_values = endpoint_boundary_test_values_unit(&[
            ("전지.양극.전압", 1, UnitDim::LENGTH),
            ("전구.왼핀.전압", 1, UnitDim::FORCE),
        ]);
        let injected = eval_endpoint_boundary_value_injection(&[formula_set.clone(), dim_values])
            .expect("inject dim conflict");
        let err = eval_endpoint_solve_result_remap(&[injected, endpoint_fake_solve_result()])
            .expect_err("dimension conflict must fail");
        assert!(
            err.to_string()
                .contains("connect_unit_boundary_dim_conflict"),
            "{err}"
        );

        let currency_values = endpoint_boundary_test_values_unit(&[
            ("전지.양극.전압", 1, UnitDim::KRW),
            ("전구.왼핀.전압", 1, UnitDim::USD),
        ]);
        let injected = eval_endpoint_boundary_value_injection(&[formula_set, currency_values])
            .expect("inject currency conflict");
        let err = eval_endpoint_solve_result_remap(&[injected, endpoint_fake_solve_result()])
            .expect_err("currency conflict must fail");
        assert!(
            err.to_string()
                .contains("connect_unit_boundary_incompatible_unit"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_boundary_range_check_pass_and_violation() {
        let remap = endpoint_range_solved_result("전압", 5, None);
        let pass = endpoint_range_test_values_raw(vec![(
            "전지.양극.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let checked =
            eval_endpoint_boundary_range_check(&[remap.clone(), pass]).expect("range check");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_range_check".to_string()))
        );
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("통과".to_string()))
        );
        assert_eq!(check.get("위반개수"), Some(&fixed_value(0)));

        let fail = endpoint_range_test_values_raw(vec![(
            "전지.양극.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(4))),
        )]);
        let checked = eval_endpoint_boundary_range_check(&[remap, fail]).expect("range check");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        let Some(RuntimeValue::List(violations)) = check.get("위반들") else {
            panic!("위반들 must be a list");
        };
        let RuntimeValue::Pack(first) = &violations[0] else {
            panic!("violation must be a pack");
        };
        assert_eq!(
            first.get("이유"),
            Some(&RuntimeValue::String("above_max".to_string()))
        );
        assert_eq!(first.get("값").map(value_to_string).as_deref(), Some("5"));
    }

    #[test]
    fn connect_endpoint_explicit_solve_range_pass_and_fail() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_explicit_solve_range_pass.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let values = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let checked =
            eval_endpoint_explicit_solve_range_check(&[relation.clone(), values.clone(), ranges])
                .expect("explicit solve range");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_solve_range_check".to_string()
            ))
        );
        assert_eq!(
            check.get("풀이결과종류"),
            Some(&RuntimeValue::String("성공".to_string()))
        );
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("통과".to_string()))
        );
        assert_eq!(check.get("위반개수"), Some(&fixed_value(0)));
        let ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(4))),
        )]);
        let checked =
            eval_endpoint_explicit_solve_range_check(&[relation, values, ranges]).expect("fail");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        let Some(RuntimeValue::Pack(range_check)) = check.get("범위검사") else {
            panic!("범위검사 must be a pack");
        };
        let Some(RuntimeValue::List(violations)) = range_check.get("위반들") else {
            panic!("위반들 must be a list");
        };
        let RuntimeValue::Pack(first) = &violations[0] else {
            panic!("violation must be a pack");
        };
        assert_eq!(
            first.get("이유"),
            Some(&RuntimeValue::String("above_max".to_string()))
        );
    }

    #[test]
    fn connect_endpoint_explicit_solve_range_missing_and_error_propagation() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_explicit_solve_range_missing.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let checked = eval_endpoint_explicit_solve_range_check(&[
            relation.clone(),
            RuntimeValue::List(vec![]),
            ranges,
        ])
        .expect("missing value check");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        let Some(RuntimeValue::Pack(range_check)) = check.get("범위검사") else {
            panic!("범위검사 must be a pack");
        };
        let Some(RuntimeValue::List(violations)) = range_check.get("위반들") else {
            panic!("위반들 must be a list");
        };
        let RuntimeValue::Pack(first) = &violations[0] else {
            panic!("violation must be a pack");
        };
        assert_eq!(
            first.get("이유"),
            Some(&RuntimeValue::String("missing_value".to_string()))
        );
        assert!(!first.contains_key("값"));

        let duplicate_range = endpoint_range_test_values_raw(vec![
            (
                "전구.왼핀.전압",
                Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
                None,
            ),
            (
                "전구.왼핀.전압",
                None,
                Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
            ),
        ]);
        let err = eval_endpoint_explicit_solve_range_check(&[
            relation,
            endpoint_boundary_test_values(&[("전지.양극.전압", 5)]),
            duplicate_range,
        ])
        .expect_err("duplicate range path must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_range_duplicate_path"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_solve_range_report_pass_rows_are_endpoint_ordered() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_solve_range_report_pass.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let values = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let report =
            eval_endpoint_solve_range_report(&[relation.clone(), values.clone(), ranges.clone()])
                .expect("report");
        let rows =
            eval_endpoint_solve_range_report_rows(&[relation, values, ranges]).expect("rows");
        let RuntimeValue::Pack(report) = &report else {
            panic!("report must be a pack");
        };
        assert_eq!(
            report.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_solve_range_report".to_string()
            ))
        );
        assert_eq!(
            report.get("검사결과"),
            Some(&RuntimeValue::String("통과".to_string()))
        );
        assert_eq!(report.get("행개수"), Some(&fixed_value(2)));
        assert_eq!(report.get("값개수"), Some(&fixed_value(2)));
        assert_eq!(report.get("누락개수"), Some(&fixed_value(0)));
        let Some(RuntimeValue::List(report_rows)) = report.get("행들") else {
            panic!("행들 must be a list");
        };
        let RuntimeValue::List(row_list) = &rows else {
            panic!("rows must be a list");
        };
        assert_eq!(report_rows.len(), 2);
        assert_eq!(row_list.len(), 2);
        let RuntimeValue::Pack(left) = &report_rows[0] else {
            panic!("left row must be a pack");
        };
        let RuntimeValue::Pack(right) = &report_rows[1] else {
            panic!("right row must be a pack");
        };
        assert_eq!(
            left.get("범위상태"),
            Some(&RuntimeValue::String("범위없음".to_string()))
        );
        assert_eq!(
            right.get("범위상태"),
            Some(&RuntimeValue::String("통과".to_string()))
        );
        assert_eq!(right.get("하한").map(value_to_string).as_deref(), Some("0"));
        assert_eq!(
            right.get("상한").map(value_to_string).as_deref(),
            Some("10")
        );
    }

    #[test]
    fn connect_endpoint_solve_range_report_missing_rows_distinguish_range_presence() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_solve_range_report_missing.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let ranges = endpoint_range_test_values_raw(vec![(
            "전지.양극.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let report =
            eval_endpoint_solve_range_report(&[relation, RuntimeValue::List(vec![]), ranges])
                .expect("report");
        let RuntimeValue::Pack(report) = &report else {
            panic!("report must be a pack");
        };
        assert_eq!(
            report.get("풀이결과종류"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        assert_eq!(
            report.get("검사결과"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        assert_eq!(report.get("누락개수"), Some(&fixed_value(2)));
        let Some(RuntimeValue::List(rows)) = report.get("행들") else {
            panic!("행들 must be a list");
        };
        let RuntimeValue::Pack(left) = &rows[0] else {
            panic!("left row must be a pack");
        };
        let RuntimeValue::Pack(right) = &rows[1] else {
            panic!("right row must be a pack");
        };
        assert_eq!(
            left.get("값상태"),
            Some(&RuntimeValue::String("누락".to_string()))
        );
        assert_eq!(
            left.get("범위상태"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        let Some(RuntimeValue::List(violations)) = left.get("위반들") else {
            panic!("violations must be a list");
        };
        let RuntimeValue::Pack(first) = &violations[0] else {
            panic!("violation must be a pack");
        };
        assert_eq!(
            first.get("이유"),
            Some(&RuntimeValue::String("missing_value".to_string()))
        );
        assert!(!first.contains_key("값"));
        assert_eq!(
            right.get("값상태"),
            Some(&RuntimeValue::String("누락".to_string()))
        );
        assert_eq!(
            right.get("범위상태"),
            Some(&RuntimeValue::String("범위없음".to_string()))
        );
        assert_eq!(right.get("위반개수"), Some(&fixed_value(0)));
    }

    #[test]
    fn connect_endpoint_solve_range_text_report_formats_tsv_rows() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_solve_range_text_report.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let relation = output.resources.get("이음관계").expect("이음관계").clone();
        let values = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let report =
            eval_endpoint_solve_range_report(&[relation.clone(), values.clone(), ranges.clone()])
                .expect("report");
        let text = eval_endpoint_solve_range_text_report(&[report]).expect("text");
        let direct = eval_endpoint_explicit_solve_range_text_report(&[relation, values, ranges])
            .expect("direct text");
        let RuntimeValue::String(text) = &text else {
            panic!("text report must be a string");
        };
        let RuntimeValue::String(direct) = &direct else {
            panic!("direct text report must be a string");
        };
        assert_eq!(text, direct);
        assert!(text.starts_with("변수\t경로\t값상태\t값\t범위상태\t하한\t상한\t위반"));
        assert!(text.contains("ep_001\t전지.양극.전압\t값있음\t5\t범위없음\t\t\t"));
        assert!(text.contains("ep_002\t전구.왼핀.전압\t값있음\t5\t통과\t0\t10\t"));
        assert!(!text.ends_with('\n'));
    }

    #[test]
    fn connect_endpoint_solve_range_text_report_rejects_non_report_input() {
        let mut fields = BTreeMap::new();
        fields.insert(
            "아무것".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(1)),
        );
        let err = eval_endpoint_solve_range_text_report(&[RuntimeValue::Pack(fields)])
            .expect_err("non report must fail");
        assert!(
            err.to_string()
                .contains("connect_report_text_expected_solve_range_report"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_records_expectation_matrix() {
        let pass_script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let pass_program =
            DdnProgram::from_source(pass_script, "connect_endpoint_case_suite_pass.ddn")
                .expect("parse");
        let mut pass_runner = DdnRunner::new(pass_program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let pass_output = pass_runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let pass_relation = pass_output
            .resources
            .get("이음관계")
            .expect("이음관계")
            .clone();

        let fail_script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전류는 흐르게) 잇기.
}"#;
        let fail_program =
            DdnProgram::from_source(fail_script, "connect_endpoint_case_suite_fail.ddn")
                .expect("parse");
        let mut fail_runner = DdnRunner::new(fail_program, "매틱");
        let fail_output = fail_runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let fail_relation = fail_output
            .resources
            .get("이음관계")
            .expect("이음관계")
            .clone();

        let pass_values = endpoint_boundary_test_values(&[("전지.양극.전압", 5)]);
        let pass_ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let fail_values = endpoint_boundary_test_values(&[("전지.양극.전류", 5)]);
        let fail_ranges = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전류",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);

        fn case(
            name: &str,
            relation: RuntimeValue,
            values: RuntimeValue,
            ranges: RuntimeValue,
            expected: Option<&str>,
        ) -> RuntimeValue {
            let mut fields = BTreeMap::new();
            fields.insert("이름".to_string(), RuntimeValue::String(name.to_string()));
            fields.insert("이음관계".to_string(), relation);
            fields.insert("값들".to_string(), values);
            fields.insert("범위들".to_string(), ranges);
            if let Some(expected) = expected {
                fields.insert(
                    "기대검사결과".to_string(),
                    RuntimeValue::String(expected.to_string()),
                );
            }
            RuntimeValue::Pack(fields)
        }

        let work_cost = Rc::new(RefCell::new(WorkCostMeter::default()));
        let suite = eval_endpoint_solve_range_case_suite_with_meter(
            &[RuntimeValue::List(vec![
                case(
                    "pass-default",
                    pass_relation.clone(),
                    pass_values.clone(),
                    pass_ranges.clone(),
                    None,
                ),
                case(
                    "expected-fail",
                    fail_relation.clone(),
                    fail_values.clone(),
                    fail_ranges.clone(),
                    Some("실패"),
                ),
                case(
                    "unexpected-fail",
                    fail_relation,
                    fail_values,
                    fail_ranges,
                    None,
                ),
                case(
                    "unexpected-success",
                    pass_relation,
                    pass_values,
                    pass_ranges,
                    Some("실패"),
                ),
            ])],
            Some(&work_cost),
        )
        .expect("suite");
        assert_eq!(work_cost.borrow().receipt().counters.solver_evaluations, 4);
        let RuntimeValue::Pack(suite_pack) = &suite else {
            panic!("suite must be a pack");
        };
        assert_eq!(
            suite_pack.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_solve_range_case_suite".to_string()
            ))
        );
        assert_eq!(suite_pack.get("전체통과"), Some(&RuntimeValue::Bool(false)));
        assert_eq!(suite_pack.get("통과개수"), Some(&fixed_value(2)));
        assert_eq!(suite_pack.get("실패개수"), Some(&fixed_value(2)));
        let text = eval_endpoint_solve_range_case_suite_text(&[suite]).expect("suite text");
        let RuntimeValue::String(text) = &text else {
            panic!("suite text must be a string");
        };
        assert!(text.starts_with("이름\t기대\t실제\t통과"));
        assert!(text.contains("pass-default\t통과\t통과\t참"));
        assert!(text.contains("expected-fail\t실패\t실패\t참"));
        assert!(text.contains("unexpected-fail\t통과\t실패\t거짓"));
        assert!(text.contains("unexpected-success\t실패\t통과\t거짓"));
        assert!(!text.ends_with('\n'));
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_rejects_bad_inputs() {
        let mut bad_expected = BTreeMap::new();
        bad_expected.insert("이름".to_string(), RuntimeValue::String("bad".to_string()));
        bad_expected.insert("이음관계".to_string(), RuntimeValue::None);
        bad_expected.insert("값들".to_string(), RuntimeValue::List(Vec::new()));
        bad_expected.insert("범위들".to_string(), RuntimeValue::List(Vec::new()));
        bad_expected.insert(
            "기대검사결과".to_string(),
            RuntimeValue::String("모름".to_string()),
        );
        let err = eval_endpoint_solve_range_case(&[RuntimeValue::Pack(bad_expected)])
            .expect_err("bad expected result must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_invalid_expected_result"),
            "{err}"
        );

        let mut not_suite = BTreeMap::new();
        not_suite.insert(
            "아무것".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(1)),
        );
        let err = eval_endpoint_solve_range_case_suite_text(&[RuntimeValue::Pack(not_suite)])
            .expect_err("non suite must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_text_expected_suite"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_detail_formats_sections() {
        let pass_script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게) 잇기.
}"#;
        let pass_program =
            DdnProgram::from_source(pass_script, "connect_endpoint_case_suite_detail_pass.ddn")
                .expect("parse");
        let mut pass_runner = DdnRunner::new(pass_program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("이음관계".to_string(), RuntimeValue::None);
        let pass_output = pass_runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let pass_relation = pass_output
            .resources
            .get("이음관계")
            .expect("이음관계")
            .clone();

        let flow_script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전류는 흐르게) 잇기.
}"#;
        let flow_program =
            DdnProgram::from_source(flow_script, "connect_endpoint_case_suite_detail_flow.ddn")
                .expect("parse");
        let mut flow_runner = DdnRunner::new(flow_program, "매틱");
        let flow_output = flow_runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let flow_relation = flow_output
            .resources
            .get("이음관계")
            .expect("이음관계")
            .clone();

        fn case(
            name: &str,
            relation: RuntimeValue,
            values: RuntimeValue,
            ranges: RuntimeValue,
        ) -> RuntimeValue {
            let mut fields = BTreeMap::new();
            fields.insert("이름".to_string(), RuntimeValue::String(name.to_string()));
            fields.insert("이음관계".to_string(), relation);
            fields.insert("값들".to_string(), values);
            fields.insert("범위들".to_string(), ranges);
            RuntimeValue::Pack(fields)
        }

        let cases = RuntimeValue::List(vec![
            case(
                "voltage-pass",
                pass_relation,
                endpoint_boundary_test_values(&[("전지.양극.전압", 5)]),
                endpoint_range_test_values_raw(vec![(
                    "전구.왼핀.전압",
                    Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
                    Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
                )]),
            ),
            case(
                "flow-pass",
                flow_relation,
                endpoint_boundary_test_values(&[("전지.양극.전류", 5)]),
                endpoint_range_test_values_raw(vec![(
                    "전구.왼핀.전류",
                    Some(RuntimeValue::Fixed64(Fixed64::from_i64(-10))),
                    Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
                )]),
            ),
        ]);
        let suite = eval_endpoint_solve_range_case_suite(&[cases.clone()]).expect("suite");
        let detail =
            eval_endpoint_solve_range_case_suite_detail_text(&[suite]).expect("detail text");
        let direct =
            eval_endpoint_solve_range_case_suite_run_detail_text(&[cases]).expect("direct detail");
        let RuntimeValue::String(detail) = &detail else {
            panic!("detail must be a string");
        };
        let RuntimeValue::String(direct) = &direct else {
            panic!("direct detail must be a string");
        };
        assert_eq!(detail, direct);
        assert!(detail.starts_with("이름\t기대\t실제\t통과"));
        assert!(
            detail.contains("\n\n## voltage-pass\n기대\t통과\n실제\t통과\n통과\t참\n변수\t경로")
        );
        assert!(detail.contains("\n\n## flow-pass\n기대\t통과\n실제\t통과\n통과\t참\n변수\t경로"));
        assert!(detail.contains("ep_002\t전구.왼핀.전류\t값있음\t-5\t통과\t-10\t0\t"));
        assert!(!detail.ends_with('\n'));
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_detail_rejects_bad_inputs() {
        let mut not_suite = BTreeMap::new();
        not_suite.insert(
            "아무것".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(1)),
        );
        let err =
            eval_endpoint_solve_range_case_suite_detail_text(&[RuntimeValue::Pack(not_suite)])
                .expect_err("non suite must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_detail_expected_suite"),
            "{err}"
        );

        let mut bad_result = BTreeMap::new();
        bad_result.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_range_case_result".to_string()),
        );
        bad_result.insert("이름".to_string(), RuntimeValue::String("bad".to_string()));
        bad_result.insert(
            "기대검사결과".to_string(),
            RuntimeValue::String("통과".to_string()),
        );
        bad_result.insert(
            "실제검사결과".to_string(),
            RuntimeValue::String("통과".to_string()),
        );
        bad_result.insert("통과여부".to_string(), RuntimeValue::Bool(true));
        let mut suite = BTreeMap::new();
        suite.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_range_case_suite".to_string()),
        );
        suite.insert(
            "결과들".to_string(),
            RuntimeValue::List(vec![RuntimeValue::Pack(bad_result)]),
        );
        let err = eval_endpoint_solve_range_case_suite_detail_text(&[RuntimeValue::Pack(suite)])
            .expect_err("malformed case result must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_detail_malformed_case_result"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_summary_records_mismatch_lists() {
        fn case_result(name: &str, expected: &str, actual: &str, passed: bool) -> RuntimeValue {
            let mut fields = BTreeMap::new();
            fields.insert(
                "__이음관계종류".to_string(),
                RuntimeValue::String("endpoint_solve_range_case_result".to_string()),
            );
            fields.insert("이름".to_string(), RuntimeValue::String(name.to_string()));
            fields.insert(
                "기대검사결과".to_string(),
                RuntimeValue::String(expected.to_string()),
            );
            fields.insert(
                "실제검사결과".to_string(),
                RuntimeValue::String(actual.to_string()),
            );
            fields.insert("통과여부".to_string(), RuntimeValue::Bool(passed));
            RuntimeValue::Pack(fields)
        }

        let suite = endpoint_solve_range_case_suite_pack(
            vec![
                case_result("expected-pass-actual-pass", "통과", "통과", true),
                case_result("expected-fail-actual-fail", "실패", "실패", true),
                case_result("expected-pass-actual-fail", "통과", "실패", false),
                case_result("expected-fail-actual-pass", "실패", "통과", false),
            ],
            2,
        );
        let summary =
            eval_endpoint_solve_range_case_suite_summary(&[suite]).expect("suite summary");
        let RuntimeValue::Pack(summary_pack) = &summary else {
            panic!("summary must be a pack");
        };
        assert_eq!(
            summary_pack.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_solve_range_case_suite_summary".to_string()
            ))
        );
        assert_eq!(summary_pack.get("개수"), Some(&fixed_value(4)));
        assert_eq!(summary_pack.get("통과개수"), Some(&fixed_value(2)));
        assert_eq!(summary_pack.get("실패개수"), Some(&fixed_value(2)));
        assert_eq!(
            summary_pack.get("전체통과"),
            Some(&RuntimeValue::Bool(false))
        );
        assert_eq!(
            summary_pack.get("통과케이스들"),
            Some(&RuntimeValue::List(vec![
                RuntimeValue::String("expected-pass-actual-pass".to_string()),
                RuntimeValue::String("expected-fail-actual-fail".to_string()),
            ]))
        );
        assert_eq!(
            summary_pack.get("실패케이스들"),
            Some(&RuntimeValue::List(vec![
                RuntimeValue::String("expected-pass-actual-fail".to_string()),
                RuntimeValue::String("expected-fail-actual-pass".to_string()),
            ]))
        );
        assert_eq!(
            summary_pack.get("기대실패통과케이스들"),
            Some(&RuntimeValue::List(vec![RuntimeValue::String(
                "expected-fail-actual-pass".to_string()
            )]))
        );
        assert_eq!(
            summary_pack.get("기대통과실패케이스들"),
            Some(&RuntimeValue::List(vec![RuntimeValue::String(
                "expected-pass-actual-fail".to_string()
            )]))
        );
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_summary_rejects_bad_inputs() {
        let mut not_suite = BTreeMap::new();
        not_suite.insert(
            "아무것".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(1)),
        );
        let err = eval_endpoint_solve_range_case_suite_summary(&[RuntimeValue::Pack(not_suite)])
            .expect_err("non suite must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_summary_expected_suite"),
            "{err}"
        );

        let mut bad_result = BTreeMap::new();
        bad_result.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_range_case_result".to_string()),
        );
        bad_result.insert("이름".to_string(), RuntimeValue::String("bad".to_string()));
        bad_result.insert(
            "기대검사결과".to_string(),
            RuntimeValue::String("통과".to_string()),
        );
        bad_result.insert(
            "실제검사결과".to_string(),
            RuntimeValue::String("통과".to_string()),
        );
        let mut suite = BTreeMap::new();
        suite.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_range_case_suite".to_string()),
        );
        suite.insert(
            "결과들".to_string(),
            RuntimeValue::List(vec![RuntimeValue::Pack(bad_result)]),
        );
        let err = eval_endpoint_solve_range_case_suite_summary(&[RuntimeValue::Pack(suite)])
            .expect_err("malformed result must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_summary_malformed_case_result"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_check_records_pass_fail() {
        let mut summary = BTreeMap::new();
        summary.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_range_case_suite_summary".to_string()),
        );
        summary.insert("개수".to_string(), fixed_value(4));
        summary.insert("통과개수".to_string(), fixed_value(2));
        summary.insert("실패개수".to_string(), fixed_value(2));
        summary.insert("전체통과".to_string(), RuntimeValue::Bool(false));
        summary.insert(
            "실패케이스들".to_string(),
            RuntimeValue::List(vec![
                RuntimeValue::String("expected-pass-actual-fail".to_string()),
                RuntimeValue::String("expected-fail-actual-pass".to_string()),
            ]),
        );
        summary.insert(
            "기대실패통과케이스들".to_string(),
            RuntimeValue::List(vec![RuntimeValue::String(
                "expected-fail-actual-pass".to_string(),
            )]),
        );
        summary.insert(
            "기대통과실패케이스들".to_string(),
            RuntimeValue::List(vec![RuntimeValue::String(
                "expected-pass-actual-fail".to_string(),
            )]),
        );

        let check = eval_endpoint_solve_range_case_suite_check(&[RuntimeValue::Pack(summary)])
            .expect("suite check");
        let RuntimeValue::Pack(check_pack) = &check else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check_pack.get("__이음관계종류"),
            Some(&RuntimeValue::String(
                "endpoint_solve_range_case_suite_check".to_string()
            ))
        );
        assert_eq!(
            check_pack.get("판정"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        assert_eq!(check_pack.get("개수"), Some(&fixed_value(4)));
        assert_eq!(check_pack.get("통과개수"), Some(&fixed_value(2)));
        assert_eq!(check_pack.get("실패개수"), Some(&fixed_value(2)));
        assert_eq!(check_pack.get("전체통과"), Some(&RuntimeValue::Bool(false)));
        assert_eq!(
            check_pack.get("기대실패통과케이스들"),
            Some(&RuntimeValue::List(vec![RuntimeValue::String(
                "expected-fail-actual-pass".to_string()
            )]))
        );
        assert_eq!(
            check_pack.get("기대통과실패케이스들"),
            Some(&RuntimeValue::List(vec![RuntimeValue::String(
                "expected-pass-actual-fail".to_string()
            )]))
        );
    }

    #[test]
    fn connect_endpoint_solve_range_case_suite_check_rejects_bad_inputs() {
        let mut not_summary = BTreeMap::new();
        not_summary.insert(
            "아무것".to_string(),
            RuntimeValue::Fixed64(Fixed64::from_i64(1)),
        );
        let err = eval_endpoint_solve_range_case_suite_check(&[RuntimeValue::Pack(not_summary)])
            .expect_err("non summary must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_check_expected_summary"),
            "{err}"
        );

        let mut malformed = BTreeMap::new();
        malformed.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_range_case_suite_summary".to_string()),
        );
        malformed.insert("전체통과".to_string(), RuntimeValue::Bool(true));
        let err = eval_endpoint_solve_range_case_suite_check(&[RuntimeValue::Pack(malformed)])
            .expect_err("malformed summary must fail");
        assert!(
            err.to_string()
                .contains("connect_case_suite_check_malformed_summary"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_boundary_range_missing_value_is_soft_violation() {
        let remap = endpoint_partial_range_solve_result();
        let range = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
        )]);
        let checked = eval_endpoint_boundary_range_check(&[remap, range]).expect("range check");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("실패".to_string()))
        );
        let Some(RuntimeValue::List(violations)) = check.get("위반들") else {
            panic!("위반들 must be a list");
        };
        let RuntimeValue::Pack(first) = &violations[0] else {
            panic!("violation must be a pack");
        };
        assert_eq!(
            first.get("이유"),
            Some(&RuntimeValue::String("missing_value".to_string()))
        );
        assert!(!first.contains_key("값"));
        assert_eq!(first.get("하한").map(value_to_string).as_deref(), Some("0"));
        assert_eq!(
            first.get("상한").map(value_to_string).as_deref(),
            Some("10")
        );
    }

    #[test]
    fn connect_endpoint_boundary_range_unit_policy_and_errors() {
        let remap = endpoint_range_solved_result("전류", 5, Some(UnitDim::KRW));
        let pass = endpoint_range_test_values_raw(vec![(
            "전구.왼핀.전류",
            Some(RuntimeValue::Unit(UnitValue {
                value: Fixed64::from_i64(-10),
                dim: UnitDim::KRW,
            })),
            Some(RuntimeValue::Unit(UnitValue {
                value: Fixed64::from_i64(0),
                dim: UnitDim::KRW,
            })),
        )]);
        let checked =
            eval_endpoint_boundary_range_check(&[remap.clone(), pass]).expect("range check");
        let RuntimeValue::Pack(check) = &checked else {
            panic!("check must be a pack");
        };
        assert_eq!(
            check.get("검사결과"),
            Some(&RuntimeValue::String("통과".to_string()))
        );

        let incompatible = endpoint_range_test_values_raw(vec![(
            "전지.양극.전류",
            None,
            Some(RuntimeValue::Unit(UnitValue {
                value: Fixed64::from_i64(10),
                dim: UnitDim::USD,
            })),
        )]);
        let err = eval_endpoint_boundary_range_check(&[remap.clone(), incompatible])
            .expect_err("incompatible unit must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_range_incompatible_unit"),
            "{err}"
        );

        let dim_conflict = endpoint_range_test_values_raw(vec![(
            "전지.양극.전류",
            None,
            Some(RuntimeValue::Unit(UnitValue {
                value: Fixed64::from_i64(10),
                dim: UnitDim::LENGTH,
            })),
        )]);
        let err = eval_endpoint_boundary_range_check(&[remap, dim_conflict])
            .expect_err("dimension conflict must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_range_dim_conflict"),
            "{err}"
        );
    }

    #[test]
    fn connect_endpoint_boundary_range_rejects_unsupported_inputs() {
        let remap = endpoint_range_solved_result("전압", 5, None);
        let duplicate = endpoint_range_test_values_raw(vec![
            (
                "전지.양극.전압",
                Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
                None,
            ),
            (
                "전지.양극.전압",
                None,
                Some(RuntimeValue::Fixed64(Fixed64::from_i64(10))),
            ),
        ]);
        let err = eval_endpoint_boundary_range_check(&[remap.clone(), duplicate])
            .expect_err("duplicate path must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_range_duplicate_path"),
            "{err}"
        );

        let unknown = endpoint_range_test_values_raw(vec![(
            "없는.끝.전압",
            Some(RuntimeValue::Fixed64(Fixed64::from_i64(0))),
            None,
        )]);
        let err = eval_endpoint_boundary_range_check(&[remap.clone(), unknown])
            .expect_err("unknown path must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_range_unknown_path"),
            "{err}"
        );

        let mut bad = BTreeMap::new();
        bad.insert(
            "경로".to_string(),
            RuntimeValue::String("전지.양극.전압".to_string()),
        );
        bad.insert("최소".to_string(), RuntimeValue::String("0".to_string()));
        let err = eval_endpoint_boundary_range_check(&[
            remap,
            RuntimeValue::List(vec![RuntimeValue::Pack(bad)]),
        ])
        .expect_err("non numeric must fail");
        assert!(
            err.to_string()
                .contains("connect_boundary_range_non_numeric"),
            "{err}"
        );
    }

    fn endpoint_boundary_test_values(items: &[(&str, i64)]) -> RuntimeValue {
        endpoint_boundary_test_values_raw(
            items
                .iter()
                .map(|(path, value)| (*path, RuntimeValue::Fixed64(Fixed64::from_i64(*value))))
                .collect(),
        )
    }

    fn endpoint_range_solved_result(
        channel: &str,
        left_value: i64,
        unit: Option<UnitDim>,
    ) -> RuntimeValue {
        let left_path = format!("전지.양극.{channel}");
        let right_path = format!("전구.왼핀.{channel}");
        let left = match unit {
            Some(dim) => RuntimeValue::Unit(UnitValue {
                value: Fixed64::from_i64(left_value),
                dim,
            }),
            None => RuntimeValue::Fixed64(Fixed64::from_i64(left_value)),
        };
        let right = match unit {
            Some(dim) => RuntimeValue::Unit(UnitValue {
                value: Fixed64::from_i64(-left_value),
                dim,
            }),
            None => RuntimeValue::Fixed64(Fixed64::from_i64(left_value)),
        };
        endpoint_range_solve_result_from_values(vec![
            ("ep_001", &left_path, Some(left)),
            ("ep_002", &right_path, Some(right)),
        ])
    }

    fn endpoint_partial_range_solve_result() -> RuntimeValue {
        endpoint_range_solve_result_from_values(vec![
            (
                "ep_001",
                "전지.양극.전압",
                Some(RuntimeValue::Fixed64(Fixed64::from_i64(5))),
            ),
            ("ep_002", "전구.왼핀.전압", None),
        ])
    }

    fn endpoint_range_solve_result_from_values(
        entries: Vec<(&str, &str, Option<RuntimeValue>)>,
    ) -> RuntimeValue {
        let mut mappings = Vec::new();
        let mut values = Vec::new();
        let mut missing = Vec::new();
        for (variable, path, value) in entries {
            let mut mapping = BTreeMap::new();
            mapping.insert(
                "변수".to_string(),
                RuntimeValue::String(variable.to_string()),
            );
            mapping.insert("경로".to_string(), RuntimeValue::String(path.to_string()));
            mappings.push(RuntimeValue::Pack(mapping));
            if let Some(value) = value {
                let mut item = BTreeMap::new();
                item.insert(
                    "변수".to_string(),
                    RuntimeValue::String(variable.to_string()),
                );
                item.insert("경로".to_string(), RuntimeValue::String(path.to_string()));
                item.insert("값".to_string(), value);
                values.push(RuntimeValue::Pack(item));
            } else {
                missing.push(RuntimeValue::String(variable.to_string()));
            }
        }
        let mut fields = BTreeMap::new();
        fields.insert(
            "__이음관계종류".to_string(),
            RuntimeValue::String("endpoint_solve_result".to_string()),
        );
        fields.insert(
            "풀이결과종류".to_string(),
            RuntimeValue::String(if missing.is_empty() {
                "성공".to_string()
            } else {
                "부분성공".to_string()
            }),
        );
        fields.insert("값들".to_string(), RuntimeValue::List(values));
        fields.insert("누락변수들".to_string(), RuntimeValue::List(missing));
        fields.insert("변수사상".to_string(), RuntimeValue::List(mappings));
        fields.insert("원래풀이".to_string(), endpoint_fake_solve_result());
        RuntimeValue::Pack(fields)
    }

    fn endpoint_range_test_values_raw(
        items: Vec<(&str, Option<RuntimeValue>, Option<RuntimeValue>)>,
    ) -> RuntimeValue {
        RuntimeValue::List(
            items
                .into_iter()
                .map(|(path, min, max)| {
                    let mut fields = BTreeMap::new();
                    fields.insert("경로".to_string(), RuntimeValue::String(path.to_string()));
                    if let Some(min) = min {
                        fields.insert("최소".to_string(), min);
                    }
                    if let Some(max) = max {
                        fields.insert("최대".to_string(), max);
                    }
                    RuntimeValue::Pack(fields)
                })
                .collect(),
        )
    }

    fn endpoint_fake_solve_result() -> RuntimeValue {
        let mut bindings = BTreeMap::new();
        bindings.insert("ep_001".to_string(), fixed_value(1));
        bindings.insert("ep_002".to_string(), fixed_value(1));
        let mut result = BTreeMap::new();
        result.insert(
            RELATION_SOLVE_RESULT_KIND_FIELD.to_string(),
            RuntimeValue::String(RELATION_SOLVE_RESULT_SUCCESS.to_string()),
        );
        result.insert(
            RELATION_SOLVE_BINDINGS_FIELD.to_string(),
            RuntimeValue::Pack(bindings),
        );
        RuntimeValue::Pack(result)
    }

    fn endpoint_boundary_test_values_unit(items: &[(&str, i64, UnitDim)]) -> RuntimeValue {
        endpoint_boundary_test_values_raw(
            items
                .iter()
                .map(|(path, value, dim)| {
                    (
                        *path,
                        RuntimeValue::Unit(UnitValue {
                            value: Fixed64::from_i64(*value),
                            dim: *dim,
                        }),
                    )
                })
                .collect(),
        )
    }

    fn endpoint_boundary_test_values_raw(items: Vec<(&str, RuntimeValue)>) -> RuntimeValue {
        RuntimeValue::List(
            items
                .into_iter()
                .map(|(path, value)| {
                    let mut fields = BTreeMap::new();
                    fields.insert("경로".to_string(), RuntimeValue::String(path.to_string()));
                    fields.insert("값".to_string(), value);
                    RuntimeValue::Pack(fields)
                })
                .collect(),
        )
    }

    #[test]
    fn connect_endpoint_solve_result_remap_success_returns_endpoint_values() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 전압은 흐르게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
    관계들 <- 방정식묶음.관계들.
    풀이 <- (관계들) 방정식풀기.
    원복 <- (방정식묶음, 풀이) 이음관계.풀이원복.
    값들 <- (방정식묶음, 풀이) 이음관계.풀이값목록.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_solve_result_remap_success.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음", "관계들", "풀이", "원복", "값들"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(remap)) = output.resources.get("원복") else {
            panic!("원복 must be a pack");
        };
        assert_eq!(
            remap.get("__이음관계종류"),
            Some(&RuntimeValue::String("endpoint_solve_result".to_string()))
        );
        assert_eq!(
            remap.get("풀이결과종류"),
            Some(&RuntimeValue::String("성공".to_string()))
        );
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        assert_eq!(values.len(), 2);
        let RuntimeValue::Pack(first) = &values[0] else {
            panic!("first value must be a pack");
        };
        assert_eq!(
            first.get("변수"),
            Some(&RuntimeValue::String("ep_001".to_string()))
        );
        assert_eq!(
            first.get("경로"),
            Some(&RuntimeValue::String("전지.양극.전압".to_string()))
        );
        let Some(RuntimeValue::List(value_list)) = output.resources.get("값들") else {
            panic!("풀이값목록 must be a list");
        };
        assert_eq!(value_list.len(), 2);
    }

    #[test]
    fn connect_endpoint_solve_result_remap_partial_records_missing_variables() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 전압은 흐르게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
    부분관계 <- ((#ascii) 수식{ep_001}) =:= ((#ascii) 수식{0}).
    부분풀이 <- (부분관계) 방정식풀기.
    원복 <- (방정식묶음, 부분풀이) 이음관계.풀이원복.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_solve_result_remap_partial.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음", "부분관계", "부분풀이", "원복"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(remap)) = output.resources.get("원복") else {
            panic!("원복 must be a pack");
        };
        assert_eq!(
            remap.get("풀이결과종류"),
            Some(&RuntimeValue::String("부분성공".to_string()))
        );
        let Some(RuntimeValue::List(values)) = remap.get("값들") else {
            panic!("값들 must be a list");
        };
        assert_eq!(values.len(), 1);
        let Some(RuntimeValue::List(missing)) = remap.get("누락변수들") else {
            panic!("누락변수들 must be a list");
        };
        assert_eq!(missing, &vec![RuntimeValue::String("ep_002".to_string())]);
    }

    #[test]
    fn connect_endpoint_solve_result_remap_rejects_unknown_solver_binding() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 전압은 흐르게) 잇기.
    방정식묶음 <- (이음관계) 이음관계.방정식화.
    나쁜관계 <- ((#ascii) 수식{ep_999}) =:= ((#ascii) 수식{0}).
    나쁜풀이 <- (나쁜관계) 방정식풀기.
    원복 <- (방정식묶음, 나쁜풀이) 이음관계.풀이원복.
}"#;
        let program =
            DdnProgram::from_source(script, "connect_endpoint_solve_result_remap_bad.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        for name in ["이음관계", "방정식묶음", "나쁜관계", "나쁜풀이", "원복"] {
            defaults.insert(name.to_string(), RuntimeValue::None);
        }
        assert!(runner
            .run_update(&world, &empty_input(), &defaults)
            .is_err());
    }

    #[test]
    fn connect_endpoint_rejects_unsupported_multi_inner_sentence_runtime_surface() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, 재화가 돈에 실리게) 잇기.
}"#;
        assert!(DdnProgram::from_source(script, "connect_endpoint_multi_unsupported.ddn").is_err());
    }

    #[test]
    fn connect_endpoint_rejects_duplicate_carrier_flow_runtime_surface() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 가계1.구매끝과 장터.소매끝을 (돈은 흐르게, 돈은 거슬러 흐르게, 재화가 돈에 실리게) 잇기.
}"#;
        assert!(DdnProgram::from_source(script, "connect_endpoint_duplicate_carrier.ddn").is_err());
    }

    #[test]
    fn connect_endpoint_rejects_empty_multi_inner_sentence_runtime_surface() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전지.양극과 전구.왼핀을 (전압은 같게, ) 잇기.
}"#;
        assert!(DdnProgram::from_source(script, "connect_endpoint_multi_empty.ddn").is_err());
    }

    #[test]
    fn connect_endpoint_rejects_whole_object_shorthand_runtime_surface() {
        let script = r#"매틱:움직씨 = {
    이음관계 <- 전구와 전지를 (전압은 같게) 잇기.
}"#;
        assert!(DdnProgram::from_source(script, "connect_endpoint_unsupported.ddn").is_err());
    }

    #[test]
    fn relation_solve_surface_handles_quadratic_single_root() {
        let script = r#"
매틱:움직씨 = {
    rel <- ((#ascii) 수식{x^2 - 4*x + 4}) =:= ((#ascii) 수식{0}).
    결과 <- (rel) 방정식풀기.
}
"#;
        let program =
            DdnProgram::from_source(script, "relation_solve_quadratic.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("rel".to_string(), RuntimeValue::None);
        defaults.insert("결과".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("결과") else {
            panic!("결과 must be relation solve pack");
        };
        assert_eq!(
            fields.get(RELATION_SOLVE_RESULT_KIND_FIELD),
            Some(&RuntimeValue::String(
                RELATION_SOLVE_RESULT_SUCCESS.to_string()
            ))
        );
        assert_eq!(
            fields.get(RELATION_SOLVE_VALUE_FIELD),
            Some(&make_integer_value(&BigInt::from(2)))
        );
    }

    #[test]
    fn relation_solve_surface_handles_linear_system_2x2() {
        let script = r#"
매틱:움직씨 = {
    rel1 <- ((#ascii) 수식{x + y}) =:= ((#ascii) 수식{5}).
    rel2 <- ((#ascii) 수식{x - y}) =:= ((#ascii) 수식{1}).
    rels <- (rel1, rel2) 차림.
    결과 <- (rels) 방정식풀기.
}
"#;
        let program = DdnProgram::from_source(script, "relation_solve_system.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("rel1".to_string(), RuntimeValue::None);
        defaults.insert("rel2".to_string(), RuntimeValue::None);
        defaults.insert("rels".to_string(), RuntimeValue::None);
        defaults.insert("결과".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let Some(RuntimeValue::Pack(fields)) = output.resources.get("결과") else {
            panic!("결과 must be relation solve pack");
        };
        assert_eq!(
            fields.get(RELATION_SOLVE_RESULT_KIND_FIELD),
            Some(&RuntimeValue::String(
                RELATION_SOLVE_RESULT_SUCCESS.to_string()
            ))
        );
        let Some(RuntimeValue::Pack(bindings)) = fields.get(RELATION_SOLVE_BINDINGS_FIELD) else {
            panic!("결과.해 must be pack");
        };
        assert_eq!(
            bindings.get("x"),
            Some(&make_integer_value(&BigInt::from(3)))
        );
        assert_eq!(
            bindings.get("y"),
            Some(&make_integer_value(&BigInt::from(2)))
        );
    }

    #[test]
    fn butbak_decl_reassignment_fails_in_runtime() {
        let script = r#"
채비 {
    상수:수 = 1.
}.

상수 <- 2.
"#;
        let program = DdnProgram::from_source(script, "butbak_reassign_fail.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let err = match runner.run_update(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("butbak reassignment must fail"),
            Err(err) => err,
        };
        assert!(
            err.to_string().contains("붙박이는 재대입할 수 없습니다"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn non_butbak_decl_reassignment_still_runs_in_runtime() {
        let script = r#"
채비 {
    점수:수 <- 0.
}.

점수 <- 1.
"#;
        let program =
            DdnProgram::from_source(script, "non_butbak_reassign_runs.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let output = runner
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("run update");
        assert_eq!(
            extract_fixed(&output.resources, "점수"),
            Fixed64::from_i64(1)
        );
    }

    #[test]
    fn numeric_family_sized_variant_aliases_are_supported() {
        let script = r#"
매틱:움직씨 = {
    a <- ("1.5") 셈수4.
    b <- ("7") 바른수8.
    c <- (a) 셈수2.
    d <- (b) 바른수4.
    요약 <- (c=c, d=d) 글무늬{"{c}|{d}"}.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_sized_variant_alias.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("b".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("c".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("d".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "1.5|7");
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_sized_variant_type_pins_in_decl_block_are_supported() {
        let script = r#"
채비 {
    값:셈수2 <- 1.5.
    정:바른수4 <- 7.
}.

매틱:움직씨 = {
    요약 <- (값=값, 정=정) 글무늬{"{값}|{정}"}.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_sized_variant_type_pin.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("정".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "1.5|7"),
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_english_alias_type_pins_in_decl_block_are_supported() {
        let script = r#"
채비 {
    실수형:fixed64 <- 1.5.
    정수형:int64 <- 7.
    큰:바른수 <- ("9007199254740993") 바른수.
    유리:rational <- (6, 9) 나눔수.
    인수:factorized <- (72) 곱수.
}.

매틱:움직씨 = {
    요약 <- (실수형=실수형, 정수형=정수형, 큰=큰, 유리=유리, 인수=인수)
        글무늬{"{실수형}|{정수형}|{큰}|{유리}|{인수}"}.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_english_alias_type_pin.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("실수형".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("정수형".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("큰".to_string(), RuntimeValue::None);
        defaults.insert("유리".to_string(), RuntimeValue::None);
        defaults.insert("인수".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert!(text.starts_with("1.5|7|9007199254740993|2/3|"));
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_fixed64_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:fixed64) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_alias_diag_fixed64.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=셈수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("fixed64"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_int64_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:int64) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    1.5:x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_alias_diag_int64.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=바른수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("int64"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_bigint_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:bigint) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_alias_diag_bigint.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=큰바른수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("bigint"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_rational_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:rational) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_alias_diag_rational.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=나눔수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("rational"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_factorized_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:factorized) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_alias_diag_factorized.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=곱수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("factorized"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_big_int_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:big_int) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_alias_diag_big_int.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=큰바른수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("big_int"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_ratio_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:ratio) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_alias_diag_ratio.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=나눔수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("ratio"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_frac_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:frac) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_alias_diag_frac.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=나눔수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("frac"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_factor_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:factor) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_alias_diag_factor.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=곱수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("factor"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_primepow_alias_type_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:primepow) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_alias_diag_primepow.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=곱수"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("primepow"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_boolean_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:boolean) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    1:x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "type_alias_diag_boolean.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=참거짓"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("boolean"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_list_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:list) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_list.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=차림"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("list"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_set_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:set) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_set.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=모음"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("set"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_map_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:map) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_map.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=짝맞춤"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("map"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_pack_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:pack) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_pack.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=묶음"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("pack"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_string_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:string) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    1:x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_string.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=글"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("string"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_none_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:none) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    1:x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_none.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=없음"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("none"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_non_keyword_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:non) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    1:x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "type_alias_diag_non_keyword.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=없음"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("non"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_non_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:논) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    1:x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_non.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=참거짓"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("논"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_mokrok_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:목록) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_mokrok.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=차림"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("목록"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_modum_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:모둠) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program = DdnProgram::from_source(script, "type_alias_diag_modum.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=모음"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("모둠"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_geurimpyo_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:그림표) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "type_alias_diag_geurimpyo.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=짝맞춤"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("그림표"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn type_alias_valuepack_mismatch_uses_canonical_expected_name() {
        let script = r#"
(x:값꾸러미) 통과:셈씨 = {
    x 돌려줘.
}

매틱:움직씨 = {
    "글":x 통과하기.
}
"#;
        let program =
            DdnProgram::from_source(script, "type_alias_diag_valuepack.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err.to_string(),
        };
        assert!(
            err.contains("기대=묶음"),
            "expected canonical type name in error, got: {err}"
        );
        assert!(
            !err.contains("값꾸러미"),
            "alias name should not leak in canonical mismatch message: {err}"
        );
    }

    #[test]
    fn numeric_family_exact_infix_rational_addition() {
        let script = r#"
매틱:움직씨 = {
    a <- (1, 3) 나눔수.
    b <- (1, 6) 나눔수.
    c <- a + b.
    요약 <- (c=c) 글무늬{"{c}"}.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_exact_rational_add.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("b".to_string(), RuntimeValue::None);
        defaults.insert("c".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "1/2"),
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_exact_infix_bigint_multiplication_and_division() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    a := ("10000000000000000000") 바른수.
    b := ("3") 바른수.
    mul := a * b.
    rat := a / b.
    요약 <- (mul=mul, rat=rat) 글무늬{"{mul}|{rat}"}.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_exact_bigint_ops.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("b".to_string(), RuntimeValue::None);
        defaults.insert("mul".to_string(), RuntimeValue::None);
        defaults.insert("rat".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "30000000000000000000|10000000000000000000/3")
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_exact_infix_bigint_over_i128_boundary() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    a := ("340282366920938463463374607431768211456") 바른수.
    b := ("1") 바른수.
    c := a + b.
    요약 <- (c=c) 글무늬{"{c}"}.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_bigint_over_i128.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("b".to_string(), RuntimeValue::None);
        defaults.insert("c".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "340282366920938463463374607431768211457")
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_rational_accepts_bigint_operands() {
        let script = r#"
매틱:움직씨 = {
    n <- ("680564733841876926926749214863536422912", "2") 나눔수.
    기대 <- ("340282366920938463463374607431768211456", "1") 나눔수.
    같음 <- n == 기대.
    요약 <- (같음=같음) 글무늬{"{같음}"}.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_rational_bigint_operands.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("기대".to_string(), RuntimeValue::None);
        defaults.insert("같음".to_string(), RuntimeValue::Bool(false));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "참"),
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_factor_constructor_accepts_bigint_within_i64() {
        let script = r#"
매틱:움직씨 = {
    n <- ("84") 바른수.
    f <- (n) 곱수.
    표식 <- f.분해상태.
    경로 <- f.분해경로.
    요약 <- (표식=표식, 경로=경로, f=f) 글무늬{"{표식}|{경로}|{f}"}.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_factor_from_bigint_ok.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("경로".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "완료|i64|2^2 * 3 * 7"),
            other => panic!("요약 must be string, got {:?}", other),
        }
        assert!(numeric_diag_events(&output).is_empty());
    }

    #[test]
    fn numeric_family_factor_route_metrics_resource_is_emitted() {
        let huge = format!("1{}", "0".repeat(160));
        let script = format!(
            r#"
매틱:움직씨 := {{
    a := ("84") 바른수.
    fa := (a) 곱수.
    b := ("{huge}") 바른수.
    fb := (b) 곱수.
    c := ("16000000064000000063") 바른수.
    fc := (c) 곱수.
}}
"#
        );
        let program = DdnProgram::from_v25_source(&script, "numeric_family_factor_route_metrics.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("b".to_string(), RuntimeValue::None);
        defaults.insert("c".to_string(), RuntimeValue::None);
        defaults.insert("fa".to_string(), RuntimeValue::None);
        defaults.insert("fb".to_string(), RuntimeValue::None);
        defaults.insert("fc".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        let summary = match output
            .resources
            .get(NUMERIC_FACTOR_ROUTE_SUMMARY_RESOURCE_KEY)
        {
            Some(RuntimeValue::String(text)) => text.clone(),
            other => panic!("route summary must be string, got {:?}", other),
        };
        assert!(
            summary.contains("i64=1"),
            "summary must include i64 route: {summary}"
        );
        assert!(
            summary.contains("deferred:bitlimit=1"),
            "summary must include deferred bitlimit route: {summary}"
        );
        assert!(
            summary.contains("bigint:pollard=1"),
            "summary must include pollard route: {summary}"
        );
        let total = extract_fixed(&output.resources, NUMERIC_FACTOR_ROUTE_TOTAL_RESOURCE_KEY);
        assert_eq!(total.int_part(), 3);
        let bits_min = extract_fixed(&output.resources, NUMERIC_FACTOR_BITS_MIN_RESOURCE_KEY);
        let bits_max = extract_fixed(&output.resources, NUMERIC_FACTOR_BITS_MAX_RESOURCE_KEY);
        let bits_sum = extract_fixed(&output.resources, NUMERIC_FACTOR_BITS_SUM_RESOURCE_KEY);
        let policy = match output.resources.get(NUMERIC_FACTOR_POLICY_RESOURCE_KEY) {
            Some(RuntimeValue::String(text)) => text.clone(),
            other => panic!("factor policy must be string, got {:?}", other),
        };
        println!("numeric_factor_policy={policy}");
        assert!(
            policy.contains("bit_limit=512"),
            "policy must expose bit_limit: {policy}"
        );
        assert!(
            policy.contains("pollard_iters=200000"),
            "policy must expose pollard iters: {policy}"
        );
        assert!(
            policy.contains("fallback_limit=1000000"),
            "policy must expose fallback limit: {policy}"
        );
        assert!(
            policy.contains("small_prime_max=101"),
            "policy must expose small-prime max: {policy}"
        );
        assert_eq!(bits_min.int_part(), 7);
        assert!(bits_max.int_part() > FACTOR_BIGINT_FACTOR_BITS_LIMIT as i64);
        assert!(bits_sum.int_part() >= bits_min.int_part() * 3);
    }

    #[test]
    fn numeric_family_factor_route_metrics_diag_event_is_emitted() {
        let script = r#"
매틱:움직씨 := {
    a := ("84") 바른수.
    fa := (a) 곱수.
    c := ("16000000064000000063") 바른수.
    fc := (c) 곱수.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_factor_route_metrics_diag.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("c".to_string(), RuntimeValue::None);
        defaults.insert("fa".to_string(), RuntimeValue::None);
        defaults.insert("fc".to_string(), RuntimeValue::None);
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        let summary = match output
            .resources
            .get(NUMERIC_FACTOR_ROUTE_SUMMARY_RESOURCE_KEY)
        {
            Some(RuntimeValue::String(text)) => text.clone(),
            other => panic!("route summary must be string, got {:?}", other),
        };
        let total = extract_fixed(&output.resources, NUMERIC_FACTOR_ROUTE_TOTAL_RESOURCE_KEY);
        let total_int = total.int_part();
        let policy = match output.resources.get(NUMERIC_FACTOR_POLICY_RESOURCE_KEY) {
            Some(RuntimeValue::String(text)) => text.clone(),
            other => panic!("factor policy must be string, got {:?}", other),
        };

        let events = numeric_factor_route_summary_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].reason, NUMERIC_DIAG_REASON_FACTOR_ROUTE_SUMMARY);
        assert_eq!(
            events[0].expr.as_ref().map(|trace| trace.tag.as_str()),
            Some(NUMERIC_DIAG_TAG_FACTOR_ROUTE_SUMMARY)
        );
        let bits_min = extract_fixed(&output.resources, NUMERIC_FACTOR_BITS_MIN_RESOURCE_KEY);
        let bits_max = extract_fixed(&output.resources, NUMERIC_FACTOR_BITS_MAX_RESOURCE_KEY);
        let bits_sum = extract_fixed(&output.resources, NUMERIC_FACTOR_BITS_SUM_RESOURCE_KEY);
        let expected_trace = format!(
            "routes={summary};total={total_int};bit_min={};bit_max={};bit_sum={};policy={policy}",
            bits_min.int_part(),
            bits_max.int_part(),
            bits_sum.int_part()
        );
        assert_eq!(
            events[0]
                .expr
                .as_ref()
                .and_then(|trace| trace.text.as_deref()),
            Some(expected_trace.as_str())
        );
        let expected_message = format!(
            "곱수 분해경로 집계: {summary} (총 {total_int}, 비트 최소={}, 최대={}, 합={}, 정책={policy})",
            bits_min.int_part(),
            bits_max.int_part(),
            bits_sum.int_part()
        );
        assert_eq!(
            events[0].message.as_deref(),
            Some(expected_message.as_str())
        );
    }

    #[test]
    fn numeric_family_factor_constructor_deferred_for_bigint_out_of_i64() {
        let huge = format!("1{}", "0".repeat(160));
        let script = format!(
            r#"
채비 {{ 요약 := "". 비트 := 0. }}.
매틱:움직씨 := {{
    n := ("{huge}") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    원인 := f.지연사유.
    경로 := f.분해경로.
    비트 <- f.분해비트수.
    요약 <- (표식=표식, 원인=원인, 경로=경로, f=f) 글무늬{{"{{표식}}|{{원인}}|{{경로}}|{{f}}"}}.
}}
"#
        );
        let program =
            DdnProgram::from_v25_source(&script, "numeric_family_factor_from_bigint_overflow.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("원인".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("경로".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("비트".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        let expected_summary = format!("지연|비트한계초과|deferred:bitlimit|{huge}");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, expected_summary.as_str()),
            other => panic!("요약 must be string, got {:?}", other),
        }
        let bits = extract_fixed(&output.resources, "비트");
        assert!(bits.int_part() > FACTOR_BIGINT_FACTOR_BITS_LIMIT as i64);
        let events = numeric_diag_events(&output);
        assert_eq!(events.len(), 1);
        let expected_agg_routes = format!("{}=1", FACTOR_DECOMP_ROUTE_DEFERRED_BIT_LIMIT);
        let expected_trace = format!(
            "route={};bits={};agg_routes={};agg_total=1",
            FACTOR_DECOMP_ROUTE_DEFERRED_BIT_LIMIT,
            bits.int_part(),
            expected_agg_routes
        );
        assert_eq!(
            events[0]
                .expr
                .as_ref()
                .and_then(|trace| trace.text.as_deref()),
            Some(expected_trace.as_str())
        );
        assert_eq!(events[0].reason, NUMERIC_DIAG_REASON_FACTOR_DECOMP_DEFERRED);
        assert_eq!(
            events[0].sub_reason.as_deref(),
            Some(FACTOR_DECOMP_DEFERRED_REASON_BIT_LIMIT)
        );
        let expected_message = format!("곱수 분해를 지연했습니다(비트한계초과): {huge}");
        assert_eq!(
            events[0].message.as_deref(),
            Some(expected_message.as_str())
        );
        assert_eq!(
            events[0].expr.as_ref().map(|trace| trace.tag.as_str()),
            Some(NUMERIC_DIAG_TAG_FACTOR_DECOMP_DEFERRED)
        );
        let span = events[0]
            .source_span
            .as_ref()
            .expect("deferred factor diag must carry source_span");
        assert_eq!(span.file, "numeric_family_factor_from_bigint_overflow.ddn");
        assert!(span.start_line >= 1);
    }

    #[test]
    fn numeric_family_factor_constructor_deferred_for_factor_failure_reason() {
        let _guard = FactorizationTestOverrideGuard::new(0, 1);
        let n = "9223372036854775809";
        let script = format!(
            r#"
채비 {{ 요약 := "". }}.
매틱:움직씨 := {{
    n := ("{n}") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    원인 := f.지연사유.
    경로 := f.분해경로.
    요약 <- (표식=표식, 원인=원인, 경로=경로, f=f) 글무늬{{"{{표식}}|{{원인}}|{{경로}}|{{f}}"}}.
}}
"#
        );
        let program = DdnProgram::from_v25_source(
            &script,
            "numeric_family_factor_from_bigint_factor_failed.ddn",
        )
        .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("원인".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("경로".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(
                    text,
                    "지연|분해실패|deferred:factorfailed|9223372036854775809"
                )
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
        let events = numeric_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0]
                .expr
                .as_ref()
                .and_then(|trace| trace.text.as_deref()),
            Some("route=deferred:factorfailed;bits=64;agg_routes=deferred:factorfailed=1;agg_total=1")
        );
        assert_eq!(
            events[0].sub_reason.as_deref(),
            Some(FACTOR_DECOMP_DEFERRED_REASON_FACTOR_FAILED)
        );
        assert_eq!(
            events[0].message.as_deref(),
            Some("곱수 분해를 지연했습니다(분해실패): 9223372036854775809")
        );
    }

    #[test]
    fn numeric_family_factor_constructor_uses_trial_fallback_when_pollard_disabled() {
        let _guard = FactorizationTestOverrideGuard::new(0, 1_000_000);
        let n = "9223372036854775809";
        let script = format!(
            r#"
채비 {{ 요약 := "". }}.
매틱:움직씨 := {{
    n := ("{n}") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    경로 := f.분해경로.
    요약 <- (표식=표식, 경로=경로, f=f) 글무늬{{"{{표식}}|{{경로}}|{{f}}"}}.
}}
"#
        );
        let program = DdnProgram::from_v25_source(
            &script,
            "numeric_family_factor_from_bigint_trial_fallback.ddn",
        )
        .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("경로".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert!(
                text.starts_with("완료|bigint:mixed|"),
                "unexpected summary: {text}"
            ),
            other => panic!("요약 must be string, got {:?}", other),
        }
        assert!(numeric_diag_events(&output).is_empty());
    }

    #[test]
    fn numeric_family_factor_constructor_strips_small_prime_without_pollard_or_fallback() {
        let _guard = FactorizationTestOverrideGuard::new(0, 1);
        let n = "510423550381407695195061911147652317181";
        let script = format!(
            r#"
채비 {{ 요약 := "". }}.
매틱:움직씨 := {{
    n := ("{n}") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    경로 := f.분해경로.
    요약 <- (표식=표식, 경로=경로, f=f) 글무늬{{"{{표식}}|{{경로}}|{{f}}"}}.
}}
"#
        );
        let program = DdnProgram::from_v25_source(
            &script,
            "numeric_family_factor_from_bigint_small_prime_strip.ddn",
        )
        .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("경로".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(
                text,
                "완료|bigint:smallprime|3 * 170141183460469231731687303715884105727"
            ),
            other => panic!("요약 must be string, got {:?}", other),
        }
        assert!(numeric_diag_events(&output).is_empty());
    }

    #[test]
    fn numeric_family_factor_constructor_uses_pollard_route_for_large_semiprime() {
        let n = "16000000064000000063";
        let script = format!(
            r#"
채비 {{ 요약 := "". }}.
매틱:움직씨 := {{
    n := ("{n}") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    경로 := f.분해경로.
    요약 <- (표식=표식, 경로=경로, f=f) 글무늬{{"{{표식}}|{{경로}}|{{f}}"}}.
}}
"#
        );
        let program = DdnProgram::from_v25_source(
            &script,
            "numeric_family_factor_from_bigint_pollard_route.ddn",
        )
        .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("경로".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "완료|bigint:pollard|4000000007 * 4000000009")
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
        assert!(numeric_diag_events(&output).is_empty());
    }

    #[test]
    fn numeric_family_factor_deferred_diag_keeps_source_span_via_eval_callable() {
        let huge = format!("1{}", "0".repeat(160));
        let script = format!(
            r##"
매틱:움직씨 = {{
    함수 <- "#곱수".
    값들 <- ("{huge}") 차림.
    결과 <- (값들, 함수) 변환.
    첫 <- (결과) 첫번째.
    표식 <- 첫.분해상태.
    요약 <- (표식=표식) 글무늬{{"{{표식}}"}}.
}}
"##
        );
        let program = DdnProgram::from_source(
            &script,
            "numeric_family_factor_deferred_eval_callable_span.ddn",
        )
        .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("함수".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("값들".to_string(), RuntimeValue::None);
        defaults.insert("결과".to_string(), RuntimeValue::None);
        defaults.insert("첫".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");

        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "지연"),
            other => panic!("요약 must be string, got {:?}", other),
        }
        let events = numeric_diag_events(&output);
        assert_eq!(events.len(), 1);
        assert!(
            events[0]
                .expr
                .as_ref()
                .and_then(|trace| trace.text.as_deref())
                .map(|text| {
                    text.starts_with("route=deferred:bitlimit;bits=")
                        && text.contains(";agg_routes=deferred:bitlimit=1;agg_total=1")
                })
                .unwrap_or(false),
            "deferred diag must expose route/bits/agg in expr.text"
        );
        assert_eq!(
            events[0].sub_reason.as_deref(),
            Some(FACTOR_DECOMP_DEFERRED_REASON_BIT_LIMIT)
        );
        assert_eq!(
            events[0].expr.as_ref().map(|trace| trace.tag.as_str()),
            Some(NUMERIC_DIAG_TAG_FACTOR_DECOMP_DEFERRED)
        );
        let span = events[0]
            .source_span
            .as_ref()
            .expect("eval_callable path must keep source_span");
        assert_eq!(
            span.file,
            "numeric_family_factor_deferred_eval_callable_span.ddn"
        );
        assert!(span.start_line >= 1);
    }

    #[test]
    fn numeric_family_i64_path_accepts_bigint_in_range() {
        let script = r#"
매틱:움직씨 = {
    최소 <- ("1") 바른수.
    최대 <- ("3") 바른수.
    값 <- (최소, 최대) 무작위정수.
    유효 <- (값 >= 최소) 그리고 (값 <= 최대).
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_i64_path_in_range.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("최소".to_string(), RuntimeValue::None);
        defaults.insert("최대".to_string(), RuntimeValue::None);
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        defaults.insert("유효".to_string(), RuntimeValue::Bool(false));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("유효") {
            Some(RuntimeValue::Bool(flag)) => assert!(*flag),
            other => panic!("유효 must be bool, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_factor_deferred_value_participates_exact_infix_kernel() {
        let huge = BigInt::from(10u8).pow(160);
        let (factor, _) = make_factor_value(&make_integer_value(&huge)).expect("factor");
        let result = eval_exact_numeric_infix("+", &factor, &make_integer_value(&BigInt::from(1)))
            .expect("exact infix").expect("exact result");
        assert_eq!(value_to_string(&result), (&huge + BigInt::from(1)).to_string());
    }

    #[test]
    fn numeric_family_factor_constructor_handles_bigint_over_i128_when_prime() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    n := ("170141183460469231731687303715884105727") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    요약 <- (표식=표식, f=f) 글무늬{"{표식}|{f}"}.
}
"#;
        let program = DdnProgram::from_v25_source(
            script,
            "numeric_family_factor_from_bigint_over_i128_prime.ddn",
        )
        .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "완료|170141183460469231731687303715884105727")
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
        assert!(numeric_diag_events(&output).is_empty());
    }

    #[test]
    fn numeric_family_factor_constructor_handles_bigint_over_i128_when_factorable() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    n := ("1361129467683753853853498429727072845824") 바른수.
    f := (n) 곱수.
    표식 := f.분해상태.
    요약 <- (표식=표식, f=f) 글무늬{"{표식}|{f}"}.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_factor_from_bigint_over_i128.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("n".to_string(), RuntimeValue::None);
        defaults.insert("f".to_string(), RuntimeValue::None);
        defaults.insert("표식".to_string(), RuntimeValue::String(String::new()));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "완료|2^130"),
            other => panic!("요약 must be string, got {:?}", other),
        }
        assert!(numeric_diag_events(&output).is_empty());
    }

    #[test]
    fn numeric_family_i64_path_rejects_bigint_out_of_range() {
        let script = r#"
매틱:움직씨 := {
    최소 := ("9223372036854775808") 바른수.
    최대 := ("9223372036854775810") 바른수.
    값 := (최소, 최대) 무작위정수.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_i64_path_overflow.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("최소".to_string(), RuntimeValue::None);
        defaults.insert("최대".to_string(), RuntimeValue::None);
        defaults.insert("값".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("정수 값(i64 범위)이 필요합니다"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn numeric_family_exact_infix_comparison_and_equality() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    a := ("10000000000000000000") 바른수.
    b := ("9999999999999999999") 바른수.
    r1 := (1, 3) 나눔수.
    r2 := (2, 5) 나눔수.
    같음 := (2, 1) 나눔수 == (4, 2) 나눔수.
    큼 := a > b.
    작음 := r1 < r2.
    요약 <- (같음=같음, 큼=큼, 작음=작음) 글무늬{"{같음}|{큼}|{작음}"}.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_exact_compare.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("b".to_string(), RuntimeValue::None);
        defaults.insert("r1".to_string(), RuntimeValue::None);
        defaults.insert("r2".to_string(), RuntimeValue::None);
        defaults.insert("같음".to_string(), RuntimeValue::Bool(false));
        defaults.insert("큼".to_string(), RuntimeValue::Bool(false));
        defaults.insert("작음".to_string(), RuntimeValue::Bool(false));
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "참|참|참"),
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_exact_infix_modulo_for_integer_family() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    a := ("10000000000000000003") 바른수.
    b := ("7") 바른수.
    m := a % b.
    요약 <- (m=m) 글무늬{"{m}"}.
}
"#;
        let program =
            DdnProgram::from_v25_source(script, "numeric_family_exact_modulo.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("a".to_string(), RuntimeValue::None);
        defaults.insert("b".to_string(), RuntimeValue::None);
        defaults.insert("m".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => assert_eq!(text, "6"),
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_integer_types_reject_fractional_value() {
        let script = r#"
매틱:움직씨 = {
    정 <- (1.5) 바른수.
}
"#;
        let program =
            DdnProgram::from_source(script, "numeric_family_int_reject.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("정".to_string(), RuntimeValue::Fixed64(Fixed64::ZERO));
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("정수 값이 필요합니다"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn numeric_family_grouped_integer_strings_are_supported() {
        let script = r#"
채비 { 요약 := "". }.
매틱:움직씨 := {
    큰 := ("9_223_372_036_854_775_808") 바른수.
    다음 := 큰 + ("1") 바른수.
    나눔 := ("1_000", "4") 나눔수.
    곱 := ("84_000") 곱수.
    요약 <- (다음=다음, 나눔=나눔, 곱=곱) 글무늬{"{다음}|{나눔}|{곱}"}.
}
"#;
        let program = DdnProgram::from_v25_source(script, "numeric_family_grouped_integer_strings.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("큰".to_string(), RuntimeValue::None);
        defaults.insert("다음".to_string(), RuntimeValue::None);
        defaults.insert("나눔".to_string(), RuntimeValue::None);
        defaults.insert("곱".to_string(), RuntimeValue::None);
        defaults.insert("요약".to_string(), RuntimeValue::String(String::new()));
        let output = runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run update");
        match output.resources.get("요약") {
            Some(RuntimeValue::String(text)) => {
                assert_eq!(text, "9223372036854775809|250|2^5 * 3 * 5^3 * 7")
            }
            other => panic!("요약 must be string, got {:?}", other),
        }
    }

    #[test]
    fn numeric_family_grouped_integer_string_rejects_invalid_format() {
        let script = r#"
매틱:움직씨 = {
    큰 <- ("1__000") 바른수.
}
"#;
        let program = DdnProgram::from_source(script, "numeric_family_grouped_integer_invalid.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let mut defaults: HashMap<String, RuntimeValue> = HashMap::new();
        defaults.insert("큰".to_string(), RuntimeValue::None);
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("정수 문자열 형식이 아닙니다"),
            "unexpected error: {message}"
        );
    }

    #[test]
    fn decl_block_typecheck_rejects_mismatched_exact_numeric_initializer() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        값:나눔수 <- (12) 곱수.
    }.
}
"#;
        let program =
            DdnProgram::from_source(script, "decl_type_mismatch_exact_numeric.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("E_RUNTIME_TYPE_MISMATCH"),
            "unexpected error: {message}"
        );
        assert!(message.contains("핀=값"), "unexpected error: {message}");
        assert!(
            message.contains("기대=나눔수"),
            "unexpected error: {message}"
        );
        assert!(message.contains("실제=곱수"), "unexpected error: {message}");
    }

    #[test]
    fn decl_block_type_alias_mismatch_uses_canonical_expected_name() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        값:rational <- (12) 곱수.
    }.
}
"#;
        let program = DdnProgram::from_source(script, "decl_type_alias_mismatch_rational.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("E_RUNTIME_TYPE_MISMATCH"),
            "unexpected error: {message}"
        );
        assert!(
            message.contains("기대=나눔수"),
            "unexpected error: {message}"
        );
        assert!(
            !message.contains("기대=rational"),
            "expected canonical type name, got: {message}"
        );
    }

    #[test]
    fn decl_block_type_alias_accepts_collection_and_string_none_aliases() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        글값:string <- "또니".
        없음값:none <- 없음.
        비움값:non <- 없음.
        목록값:목록 <- (1, 2) 차림.
        모둠값:모둠 <- (1, 2, 2) 모음.
        그림표값:그림표 <- ("x", 1) 짝맞춤.
    }.
}
"#;
        let program =
            DdnProgram::from_source(script, "decl_type_alias_accepts_collection_string_none.ddn")
                .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run should succeed");
    }

    #[test]
    fn decl_block_type_alias_none_mismatch_uses_canonical_expected_name() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        값:none <- 1.
    }.
}
"#;
        let program =
            DdnProgram::from_source(script, "decl_type_alias_none_mismatch.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("기대=없음"),
            "expected canonical type name, got: {message}"
        );
        assert!(
            !message.contains("기대=none"),
            "alias name should not leak in canonical mismatch message: {message}"
        );
    }

    #[test]
    fn decl_block_type_alias_non_keyword_mismatch_uses_canonical_expected_name() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        값:non <- 1.
    }.
}
"#;
        let program =
            DdnProgram::from_source(script, "decl_type_alias_non_mismatch.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        let err = match runner.run_update(&world, &empty_input(), &defaults) {
            Ok(_) => panic!("must fail"),
            Err(err) => err,
        };
        let message = err.to_string();
        assert!(
            message.contains("기대=없음"),
            "expected canonical type name, got: {message}"
        );
        assert!(
            !message.contains("기대=non"),
            "alias name should not leak in canonical mismatch message: {message}"
        );
    }

    #[test]
    fn decl_block_infer_type_skips_runtime_typecheck() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        값:_ <- (12) 곱수.
    }.
}
"#;
        let program =
            DdnProgram::from_source(script, "decl_type_infer_skips_typecheck.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let defaults: HashMap<String, RuntimeValue> = HashMap::new();
        runner
            .run_update(&world, &empty_input(), &defaults)
            .expect("run should succeed");
    }

    #[test]
    fn numeric_kernel_factor_complete_large_power_shared_crate() {
        let input: BigInt = (BigInt::from(1u8) << 520) * BigInt::from(9u8);
        let outcome =
            ddonirang_numeric::complete_factor(&input.to_string()).expect("numeric kernel factor");
        assert_eq!(outcome.result.status, "done");
        assert_eq!(outcome.result.canonical.as_deref(), Some("2^520 * 3^2"));
        assert!(outcome.result.certificate.product_matches_input);
    }

    #[test]
    fn parse_warnings_include_block_header_colon_deprecation() {
        let script = r#"
매틱:움직씨 = {
    채비: { 값:수 <- 0. }.
}
"#;
        let program = DdnProgram::from_source(script, "warn_block_header.ddn").expect("parse");
        assert!(program
            .parse_warnings()
            .iter()
            .any(|w| w.code == "W_BLOCK_HEADER_COLON_DEPRECATED"));
    }

    #[test]
    fn parse_warnings_include_chaebi_reassign_warning() {
        let script = r#"
매틱:움직씨 = {
    채비 { 값:수 <- 0. }.
    값 <- 1.
}
"#;
        let program = DdnProgram::from_source(script, "warn_chaebi_reassign.ddn").expect("parse");
        assert!(program
            .parse_warnings()
            .iter()
            .any(|w| w.code == "W_CHAEBI_REDUNDANT_TOP_REASSIGN"));
    }

    #[test]
    fn parse_warnings_skip_chaebi_derived_reassign_warning() {
        let script = r#"
매틱:움직씨 = {
    채비 {
        점수:수 <- 72.
        통과함:참거짓 <- 거짓.
    }.
    통과함 <- 점수 >= 70.
    통과함 보여주기.
}
"#;
        let program = DdnProgram::from_source(script, "warn_chaebi_derived.ddn").expect("parse");
        assert!(!program
            .parse_warnings()
            .iter()
            .any(|w| w.code == "W_CHAEBI_REDUNDANT_TOP_REASSIGN"));
    }

    #[test]
    fn top_level_chaebi_assignment_updates_resource_and_show_log() {
        let script = r#"
채비 {
  점수: 수 <- 72.
  통과함: 참거짓 <- 거짓.
}.

통과함 <- 점수 >= 70.

통과함 보여주기.
"#;
        let program = DdnProgram::from_source(script, "top_level_show.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let output = runner
            .run_update(&world, &empty_input(), &HashMap::new())
            .expect("run update");
        match output.resources.get("통과함") {
            Some(RuntimeValue::Bool(value)) => assert!(*value),
            other => panic!("통과함 must be true, got {:?}", other),
        }
        let Some(RuntimeValue::List(entries)) = output.resources.get("output_log") else {
            panic!("output_log must be list");
        };
        let first = entries.first().expect("first output log entry");
        let RuntimeValue::Map(map) = first else {
            panic!("output log entry must be map");
        };
        let text = map
            .values()
            .find(|entry| matches!(&entry.key, RuntimeValue::String(key) if key == "text"))
            .and_then(|entry| match &entry.value {
                RuntimeValue::String(value) => Some(value.as_str()),
                _ => None,
            });
        assert_eq!(text, Some("참"));
    }

    #[test]
    fn public_observation_emits_ordered_committed_rust_events_without_state_or_graph_inference() {
        let script = r#"
채비 {
  시간 <- 0.
  각도 <- 15.
  각속도 <- 2.
}.

(매마디)마다 {
  시간 <- 시간 + 1.
  각도 <- 각도 + 각속도.
  (시간: 시간 * 1@s, 각도: 각도 * 1@rad, 각속도: 각속도) 내보임.
}.
"#;
        let program = DdnProgram::from_source(script, "관찰/진자.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매마디");
        let mut input = empty_input();
        input.tick_id = 7;
        let output = runner
            .run_update(&NuriWorld::new(), &input, &HashMap::new())
            .expect("run update");

        assert_eq!(
            output
                .public_observations
                .iter()
                .map(|event| event.name.as_str())
                .collect::<Vec<_>>(),
            vec!["시간", "각도", "각속도"]
        );
        assert!(output
            .public_observations
            .iter()
            .all(|event| event.committed_madi == 7));
        assert_eq!(
            output
                .public_observations
                .iter()
                .map(|event| event.unit.as_str())
                .collect::<Vec<_>>(),
            vec!["s", "rad", ""]
        );
        assert_eq!(
            output
                .public_observations
                .iter()
                .map(|event| event.value_text.as_str())
                .collect::<Vec<_>>(),
            vec!["1@s", "17@rad", "2"]
        );
        assert_eq!(
            output
                .public_observations
                .iter()
                .map(|event| event.starts_observation_event)
                .collect::<Vec<_>>(),
            vec![true, false, false]
        );
        for event in &output.public_observations {
            assert!(event.source_ref.starts_with("관찰/진자.ddn#bytes="));
            assert_eq!(
                &script[event.source_start..event.source_end],
                event.name.as_str()
            );
            assert_eq!(event.format, "ddn-canonical");
            assert!(!event.source_ref.contains("project.obs."));
            assert!(!event.source_ref.contains("output_"));
        }
        assert!(!output.resources.contains_key("__view_public_observations"));
        assert!(!output.resources.contains_key("보개_그래프_점목록_f"));
        assert!(!output.resources.contains_key("보개_출력_줄들"));
    }

    fn sealed_dataset_registry_fixture() -> Arc<gate0_registry::ProjectAssetRegistry> {
        use crate::sealed_domain_dataset::{
            canonical_sealed_domain_dataset_json, seal_domain_dataset, DatasetColumn, DatasetDtype,
            DatasetPayload, DatasetRow, DatasetScalar, DatasetSource, SealedDomainDataset,
            SEALED_DOMAIN_DATASET_SCHEMA,
        };

        let payload = b"month,expense\n1,700\n2,\n".to_vec();
        let dataset = seal_domain_dataset(
            SealedDomainDataset {
                schema: SEALED_DOMAIN_DATASET_SCHEMA.to_string(),
                artifact_id: "fixture.runtime-open".to_string(),
                artifact_version: "v1".to_string(),
                source: DatasetSource::ExternalSnapshot {
                    provider: "W1 fixture provider".to_string(),
                    title: "runtime open fixture".to_string(),
                    canonical_uri: "https://example.invalid/ddn/runtime-open".to_string(),
                    published_or_version: "fixture-v1".to_string(),
                    retrieved_at: "2026-07-27".to_string(),
                    license_id: "LicenseRef-W1-fixture".to_string(),
                    attribution: "W1 runtime fixture".to_string(),
                },
                payload: DatasetPayload {
                    object_ref: "datasets/runtime-open/payload.csv".to_string(),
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
                ordered_rows: vec![
                    DatasetRow {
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
                    },
                    DatasetRow {
                        source_ordinal: 1,
                        cells: vec![
                            DatasetCell::Present {
                                value: DatasetScalar::String {
                                    value: "2월".to_string(),
                                },
                            },
                            DatasetCell::Missing {
                                reason: MissingReason::SourceUnavailable,
                            },
                        ],
                    },
                ],
                content_sha256: String::new(),
                schema_sha256: String::new(),
            },
            &payload,
        )
        .expect("seal runtime fixture");
        let envelope = canonical_sealed_domain_dataset_json(&dataset).expect("canonical envelope");
        let bundle_id = "ddn.w1.runtime-open";
        let envelope_path = "datasets/runtime-open/envelope.json";
        let payload_path = "datasets/runtime-open/payload.csv";
        let envelope_handle =
            ddonirang_core::asset_handle_from_bundle_path(bundle_id, envelope_path).raw();
        let payload_handle =
            ddonirang_core::asset_handle_from_bundle_path(bundle_id, payload_path).raw();
        let manifest = serde_json::to_vec(&serde_json::json!({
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
                    "hash": blake3::hash(&payload).to_hex().to_string(),
                    "size": payload.len(),
                    "mime": "text/csv"
                }
            ]
        }))
        .expect("manifest");
        let files = HashMap::from([
            (envelope_path.to_string(), envelope.into_bytes()),
            (payload_path.to_string(), payload),
        ]);
        Arc::new(
            gate0_registry::build_project_asset_registry_from_manifest(&manifest, &files, true)
                .expect("asset registry"),
        )
    }

    #[test]
    fn dataset_open_uses_verified_handle_and_preserves_ordered_cells_in_product_runtime() {
        let script = r#"
매틱:움직씨 = {
  자료값 <- (@"datasets/runtime-open/envelope.json") 자료.열기.
  첫행 <- (자료값.행, 0) 차림.값.
  월셀 <- (첫행.cells, 0) 차림.값.
  지출셀 <- (첫행.cells, 1) 차림.값.
  (월: 월셀.value, 지출: 지출셀.value) 내보임.
}
"#;
        let program = DdnProgram::from_source(script, "dataset_open.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱")
            .with_project_asset_registry(sealed_dataset_registry_fixture());
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("dataset open runtime");
        assert_eq!(output.public_observations.len(), 2);
        assert_eq!(output.public_observations[0].name, "월");
        assert_eq!(output.public_observations[0].dtype, "string");
        assert_eq!(output.public_observations[0].unit, "");
        assert_eq!(output.public_observations[0].value_text, "1월");
        assert_eq!(
            output.public_observations[0].dataset_target,
            Some(PublicObservationDatasetTarget {
                dataset_content_sha256:
                    "0e2ddf25d6a41f22a561b93232faa63e2048059ed4e2c0ac3d91387236badbdd".to_string(),
                row_source_ordinal: 0,
                column_name: "월".to_string(),
            })
        );
        assert_eq!(output.public_observations[1].name, "지출");
        assert_eq!(output.public_observations[1].dtype, "integer");
        assert_eq!(output.public_observations[1].unit, "원");
        assert_eq!(output.public_observations[1].value_canon, "700");

        let unverified_script = r#"
매틱:움직씨 = {
  자료값 <- (가짜) 자료.열기.
}
"#;
        let program = DdnProgram::from_source(unverified_script, "dataset_open_unverified.ddn")
            .expect("parse");
        let mut runner = DdnRunner::new(program, "매틱")
            .with_project_asset_registry(sealed_dataset_registry_fixture());
        let defaults = HashMap::from([(
            "가짜".to_string(),
            RuntimeValue::ResourceHandle(ResourceHandle::from_path(
                "datasets/runtime-open/envelope.json",
            )),
        )]);
        let error = match runner.run_update(&NuriWorld::new(), &empty_input(), &defaults) {
            Ok(_) => panic!("unverified handle must fail"),
            Err(error) => error,
        };
        assert!(error.contains("E_DATASET_HANDLE_UNVERIFIED"), "{error}");
    }

    #[test]
    fn dataset_scalar_mol_is_numeric_only_for_exact_mol_metadata() {
        let mol_column = DatasetColumn {
            name: "초기 물질량".to_string(),
            dtype: DatasetDtype::Fixed64,
            unit: Some("mol".to_string()),
            source_locator: "csv:column:5".to_string(),
        };
        let mol = dataset_scalar_runtime_value(
            &DatasetScalar::Fixed64 {
                value: "2".to_string(),
            },
            &mol_column,
            &"a".repeat(64),
            0,
        );
        assert_eq!(
            unit_value_from_value(&mol).expect("exact mol dataset scalar"),
            UnitValue {
                value: Fixed64::from_i64(2),
                dim: UnitDim::AMOUNT_OF_SUBSTANCE,
            }
        );

        let coefficient_column = DatasetColumn {
            name: "계수".to_string(),
            dtype: DatasetDtype::Integer,
            unit: None,
            source_locator: "csv:column:4".to_string(),
        };
        let coefficient = dataset_scalar_runtime_value(
            &DatasetScalar::Integer { value: 2 },
            &coefficient_column,
            &"b".repeat(64),
            0,
        );
        assert_eq!(
            unit_value_from_value(&coefficient).expect("dimensionless coefficient"),
            UnitValue {
                value: Fixed64::from_i64(2),
                dim: UnitDim::NONE,
            }
        );

        for tampered_unit in ["kg", "mol/L", "MOL", ""] {
            let mut tampered = mol_column.clone();
            tampered.unit = Some(tampered_unit.to_string());
            let value = dataset_scalar_runtime_value(
                &DatasetScalar::Fixed64 {
                    value: "2".to_string(),
                },
                &tampered,
                &"c".repeat(64),
                0,
            );
            assert!(
                unit_value_from_value(&value).is_err(),
                "unexpected dataset unit became numeric: {tampered_unit}"
            );
        }
    }

    #[test]
    fn standard_observation_limit_failure_keeps_candidate_state_uncommitted() {
        let source = r#"
매틱:움직씨 = {
  임시 <- 7.
  (첫째: 임시, 둘째: 2) 내보임.
}
"#;
        let program = DdnProgram::from_source(source, "work_cost_atomic.ddn").expect("parse");
        let limits = StandardResourceLimitsV1 {
            public_observation_samples: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut runner = DdnRunner::new(program, "매틱").with_standard_resource_limits(limits);
        let world = NuriWorld::new();
        let error = match runner.run_update_diagnostic(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("two samples must exceed the one-sample ceiling"),
            Err(error) => error,
        };
        let (code, message, _) = error.diagnostic_parts();
        assert_eq!(
            code,
            crate::work_cost::E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE
        );
        assert!(message.contains("public_observation_samples"), "{message}");
        assert!(message.contains("work_cost_receipt="), "{message}");
        assert_eq!(
            runner
                .work_cost_receipt()
                .counters
                .public_observation_samples,
            0
        );
        assert_eq!(runner.work_cost_receipt().counters.committed_madi, 0);
        assert!(world.get_resource_value("임시").is_none());
    }

    #[test]
    fn work_cost_exact_numeric_charges_constructor_and_infix_operand_result_bytes() {
        let source = r#"
매틱:움직씨 = {
  a <- ("1000") 바른수.
  b <- ("1") 바른수.
  c <- a + b.
}
"#;
        let program =
            DdnProgram::from_source(source, "work_cost_exact_numeric.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("run update");

        // The textual constructors issue compact 바른수 values, charging
        // 3 + 2 encoded bytes. Their small integer addition uses fixed-size
        // arithmetic, with no additional big integer byte visits.
        assert_eq!(
            output
                .work_cost
                .counters
                .bigint_rational_signed_magnitude_byte_visits,
            5
        );
        assert_eq!(output.work_cost.counters.call_depth_current, 0);
        assert_eq!(output.work_cost.counters.call_depth_peak, 1);
    }

    #[test]
    fn callback_error_charges_only_executed_collection_prefix_and_unwinds_depth() {
        let source = r#"
매틱:움직씨 = {
  목록 <- (1, 0, 3) 차림.
  결과 <- (목록, {값| 없는값}) 변환.
}
"#;
        let program =
            DdnProgram::from_source(source, "work_cost_callback_prefix.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let world = NuriWorld::new();
        let error = match runner.run_update_diagnostic(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("first callback must fail"),
            Err(error) => error,
        };
        assert!(error.message().contains("없는값"), "{error:?}");
        let receipt = runner.work_cost_receipt();
        // 기존 연산: 생성 3 + 첫 callback 1. 뒤 callback은 실행되지 않는다.
        // 관계 보호 검사는 먼저 차림 자체와 3요소, callback 값까지 방문한다.
        let relation_guard_visits = 1 + 3 + 1;
        assert_eq!(receipt.counters.collection_tensor_element_visits, 4 + relation_guard_visits);
        assert_eq!(receipt.counters.call_depth_current, 0);
        assert_eq!(receipt.counters.call_depth_peak, 2);
        assert_eq!(receipt.counters.committed_madi, 0);
        assert!(world.get_resource_value("결과").is_none());
    }

    #[test]
    fn collection_search_and_point_access_charge_only_actual_visits() {
        let source = r#"
매틱:움직씨 = {
  목록 <- (10, 20, 30) 차림.
  첫값 <- (목록) 첫번째.
  있나 <- (목록, 20) 들어있나.
  위치 <- (목록, 99) 찾아보기.
  조각 <- (목록, 1, 3) 토막내기.
}
"#;
        let program =
            DdnProgram::from_source(source, "work_cost_collection_visits.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let output = runner
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
            .expect("run update");

        // 기존 연산: 생성 3 + 첫번째 1 + 검색 2 + 없음 검색 3 + slice 복사 2.
        // 각 호출의 관계 보호: 목록(1+3), 추가 scalar 받는자리(0/1/1/2).
        let relation_guard_visits = 4 + 5 + 5 + 6;
        assert_eq!(
            output.work_cost.counters.collection_tensor_element_visits,
            11 + relation_guard_visits
        );
    }

    #[test]
    fn join_type_error_charges_only_validated_prefix() {
        let source = r#"
매틱:움직씨 = {
  목록 <- ("가", "b", 3) 차림.
  결과 <- (목록, ",") 합치기.
}
"#;
        let program = DdnProgram::from_source(source, "work_cost_join_prefix.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("third join item must fail"),
            Err(error) => error,
        };
        assert!(error.message().contains("차림<글>"), "{error:?}");
        let receipt = runner.work_cost_receipt();
        // 기존 연산: 생성 3 + join 방문 3. 관계 보호: 목록(1+3) + 구분 글 1.
        let relation_guard_visits = 4 + 1;
        assert_eq!(receipt.counters.collection_tensor_element_visits, 6 + relation_guard_visits);
        // literal 생성 5 bytes + join prefix의 "가" 3, separator 1, "b" 1.
        // 실패한 셋째 앞에는 separator를 쓰지 않는다.
        assert_eq!(receipt.counters.canonical_utf8_byte_visits, 10);
        assert_eq!(receipt.counters.committed_madi, 0);
    }

    #[test]
    fn string_conversion_follow_up_error_preserves_executed_utf8_visit() {
        let source = r#"
매틱:움직씨 = {
  결과 <- ("abc") 숫자로.
}
"#;
        let program =
            DdnProgram::from_source(source, "work_cost_string_error_prefix.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("none assignment after invalid numeric text must fail"),
            Err(error) => error,
        };
        assert!(error.message().contains("대입"), "{error:?}");
        let receipt = runner.work_cost_receipt();
        // literal construction 3 bytes + 숫자로 conversion visit 3 bytes.
        assert_eq!(receipt.counters.canonical_utf8_byte_visits, 6);
        assert_eq!(receipt.counters.committed_madi, 0);
    }

    #[test]
    fn aggregate_type_error_charges_only_executed_collection_prefix() {
        let source = r#"
매틱:움직씨 = {
  목록 <- (1, "아님", 3) 차림.
  결과 <- (목록) 합계.
}
"#;
        let program =
            DdnProgram::from_source(source, "work_cost_aggregate_error_prefix.ddn").expect("parse");
        let mut runner = DdnRunner::new(program, "매틱");
        let error = match runner.run_update_diagnostic(
            &NuriWorld::new(),
            &empty_input(),
            &HashMap::new(),
        ) {
            Ok(_) => panic!("second aggregate element must fail"),
            Err(error) => error,
        };
        assert!(
            error.message().contains("수") || error.message().contains("타입"),
            "{error:?}"
        );
        let receipt = runner.work_cost_receipt();
        // 기존 연산: 생성 3 + 합계 prefix 2. 관계 보호는 목록(1+3)을 먼저 검사한다.
        let relation_guard_visits = 1 + 3;
        assert_eq!(receipt.counters.collection_tensor_element_visits, 5 + relation_guard_visits);
        assert_eq!(receipt.counters.committed_madi, 0);
    }

    #[test]
    fn callback_call_depth_boundary_plus_one_is_atomic() {
        let source = r#"
매틱:움직씨 = {
  목록 <- (1) 차림.
  결과 <- (목록, {값| 값}) 변환.
}
"#;
        let program = DdnProgram::from_source(source, "work_cost_call_depth.ddn").expect("parse");
        let limits = StandardResourceLimitsV1 {
            call_depth: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut runner = DdnRunner::new(program, "매틱").with_standard_resource_limits(limits);
        let world = NuriWorld::new();
        let error = match runner.run_update_diagnostic(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("callback depth two must exceed limit one"),
            Err(error) => error,
        };
        assert_eq!(
            error.diagnostic_parts().0,
            crate::work_cost::E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE
        );
        let receipt = runner.work_cost_receipt();
        assert_eq!(receipt.counters.call_depth_current, 0);
        assert_eq!(receipt.counters.call_depth_peak, 1);
        assert_eq!(receipt.counters.committed_madi, 0);
        assert!(world.get_resource_value("결과").is_none());
    }

    #[test]
    fn created_identity_boundary_plus_one_is_atomic() {
        let source = r#"
매틱:움직씨 = {
  첫째 <- {값| 값}.
  둘째 <- {값| 값}.
}
"#;
        let program = DdnProgram::from_source(source, "work_cost_identity.ddn").expect("parse");
        let limits = StandardResourceLimitsV1 {
            created_identities: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut runner = DdnRunner::new(program, "매틱").with_standard_resource_limits(limits);
        let world = NuriWorld::new();
        let error = match runner.run_update_diagnostic(&world, &empty_input(), &HashMap::new()) {
            Ok(_) => panic!("second lambda identity must exceed limit one"),
            Err(error) => error,
        };
        assert_eq!(
            error.diagnostic_parts().0,
            crate::work_cost::E_STANDARD_RESOURCE_LIMIT_EXCEEDED_CANDIDATE
        );
        let receipt = runner.work_cost_receipt();
        assert_eq!(receipt.counters.created_identities, 1);
        assert_eq!(receipt.counters.call_depth_current, 0);
        assert_eq!(receipt.counters.committed_madi, 0);
        assert!(world.get_resource_value("첫째").is_none());
        assert!(world.get_resource_value("둘째").is_none());
    }

include!("../../tests/bogae_xy/static_png_runtime_context.rs");

include!("../../tests/bogae_xy/static_image_call.rs");

    #[test]
    fn j1_consumer_keeps_embedded_korean_boolean_literals_separate() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "j1-gaji.ddn", Some(1), Some("v1-core-v25-ja-base-r1"),
        );
        for (source, expected) in [
            ("#!日本語\n((시작=1, 개수=6, 표본=2) 분포.정수눈금) 表示.", "(바른수, 글)맺음.$잘됨(3)"),
            ("#!日本語\n((분할수=2, 표본들=列[0,1,4]) 적분.심프슨가중합) 表示.", "(값: 8, 문제: )"),
        ] {
            let result = run(source).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(result["output_log_texts"], serde_json::json!([expected]));
            for word in ["참", "거짓"] {
                let mixed = format!("{source} {word} 表示.");
                let error = run(&mixed).unwrap_err();
                assert!(error.contains("E_J1_UNREGISTERED_SURFACE"), "{error}");
            }
        }
        for source in ["#!日本語\n참 表示.", "#!日本語\n거짓 表示."] {
            assert!(run(source).unwrap_err().contains("E_J1_UNREGISTERED_SURFACE"));
        }
        assert!(run("#!日本語\n真 表示. 偽 表示.").is_ok());
    }

    #[test]
    fn v12_default_gaji_exact_and_approximate_boundaries() {
        // Exercise the same runtime depth the CLI gives to published programs.
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                    for (source, expected) in [
                        ("((시행들=차림[참, 거짓, 참]) 분포.참개수) 보여주기.", "2"),
                        ("((왼쪽=(1, 2), 오른쪽=(3, 4)) 선형.더하기2) 보여주기.", "(4/1, 6/1)"),
                        ("((분할수=2, 표본들=차림[0,1,4]) 적분.심프슨가중합) 보여주기.", "(값: 8, 문제: )"),
                        ("((벡터=(3 셈수로, 4 셈수로)) 선형.크기2) 보여주기.", "5.0"),
                        ("((벡터=(1 셈수로, 2 셈수로, 2 셈수로)) 선형.크기3) 보여주기.", "3.0"),
                        ("((벡터=(1e-300 셈수로, 1e-300 셈수로)) 선형.크기2) 보여주기.", "1.4142135623730952e-300"),
                        ("((벡터=(1e308 셈수로, 1e308 셈수로)) 선형.크기2) 보여주기.", "1.4142135623730951e308"),
                    ] {
                        let program = DdnProgram::from_supported_source_profile_with_mode(
                            source, "default-gaji.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
                        ).unwrap_or_else(|error| panic!("{source}\n{error}"));
                        let result = DdnRunner::new(program, DEFAULT_UPDATE_NAME)
                            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
                        let output = result.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>();
                        assert_eq!(output, [expected], "{source}");
                    }
            })
            .expect("start runtime regression thread")
            .join()
            .expect("runtime regression thread");
    }

    #[test]
    fn research106_nested_iteration_preserves_rational_position_owners() {
        let source = "(영점) 차림[0.2, 0.4]에 대해 { (흔들림) 차림[0.05, 0.1]에 대해 { 처음물 := 7.2 + 영점 + 흔들림. 처음물 보여주기. }. }.";
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "nested-iteration.ddn", Some(1), Some("v1-core-v25"),
        ).expect("nested iteration retains each exact rational position owner");
        assert_eq!(summary["output_log_texts"], serde_json::json!(["149/20", "15/2", "153/20", "77/10"]));
    }

    #[test]
    fn record_field_write_keeps_other_fields_and_rejects_invalid_destinations() {
        let head = r#"(등불:바른수, 이름:글) 인물:묶음씨 := {}.
            다솜 := (등불=1, 이름="샘") 인물. 별도 := 다솜."#;
        let read = "다솜.등불 보여주기. 다솜.이름 보여주기. 별도.등불 보여주기.";
        assert_eq!(v141_texts(&format!("{head} 다솜.등불 <- 3. {read}")).unwrap(),
            serde_json::json!(["3", "샘", "1"]));
        for bad in [r#"다솜.등불 <- "셋"."#, "다솜.없는칸 <- 3.", "다솜.등불.빛 <- 3.",
            "다솜.등불 := 3.", "다솜.등불 +<- 3.", "별도.등불[0] <- 3."] {
            assert!(v141_texts(&format!("{head} {bad} {read}")).is_err(), "{bad}");
        }
        let seed = r#"(값:바른수) 새인물:인물:셈씨 := { 새인물 <- (등불=1, 이름="샘") 인물. 새인물.등불 <- 값. }."#;
        let call = "결과 := (3) 새인물. 결과.등불 보여주기. 결과.이름 보여주기.";
        assert_eq!(v141_texts(&format!("{head} {seed} {call}")).unwrap(), serde_json::json!(["3", "샘"]));
        let wrong = seed.replace("새인물.등불 <- 값.", r#"새인물.등불 <- "글"."#);
        let error = v141_texts(&format!("{head} {wrong} {call}")).unwrap_err();
        assert!(error.contains("E_TYPE_MISMATCH"), "{error}");
        let read_result = seed.replace("새인물.등불 <- 값.", "새인물.등불 <- 새인물.등불.");
        assert!(v141_texts(&format!("{head} {read_result} {call}"))
            .unwrap_err().contains("E_RESULTPLACE_READ_FORBIDDEN"));
        let show_result = seed.replace("새인물.등불 <- 값.", "새인물.등불 보여주기.");
        assert!(v141_texts(&format!("{head} {show_result} {call}")).is_err());
        let missing = seed.replace(r#"새인물 <- (등불=1, 이름="샘") 인물."#, "");
        assert!(v141_texts(&format!("{head} {missing} {call}")).is_err());
    }

    #[test]
    fn record_field_write_rolls_back_with_the_enclosing_promise() {
        let source = r#"(등불:바른수) 인물:묶음씨 := {}.
            채비 { 다솜:인물 := (등불=1) 인물. }.
            () 켜기:움직씨 := { 마치면 (다솜.등불 < 2) 아니면 물림. 다솜.등불 <- 3. }.
            (매마디)마다 { () 켜기 안되면 { "물림" 보여주기. }. 다솜.등불 보여주기. }."#;
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["물림", "1"]));
    }

    #[test]
    fn record_field_write_roundtrips_through_saved_resources() {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="app/main.ddn", 원문="app/main.ddn")], 시작=(모듈=앱, 정의=실행)) 얽음."#;
        let body = r#"(등불:바른수, 이름:글) 인물:묶음씨 := {}.
            채비 { 다솜:인물 := (등불=1, 이름="샘") 인물. }.
            실행:움직씨 := { 다솜.등불 <- 다솜.등불 + 2. 다솜.등불 보여주기. }."#;
        let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("root.ddn".into()), entry_path: "app/main.ddn".into(), files: vec![
                SourceFile { path: "root.ddn".into(), text: root.into() },
                SourceFile { path: "app/main.ddn".into(), text: body.into() },
            ],
        }, String::new()).unwrap();
        let saved = artifact.save().unwrap();
        let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(saved.as_bytes()).unwrap();
        let make_runner = || {
            let program = DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(), ParseMode::Strict, AgeTarget::Age3).unwrap();
            let mut runner = DdnRunner::new(program, "실행");
            runner.configure_project_entry("실행").unwrap();
            runner
        };
        let mut runner = make_runner();
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let mut world = DetNuri::new();
        world.apply_patch(&output.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
        let snapshot = crate::runtime_surface::runtime_state_snapshot(&world, Vec::new(), 1)["resources"].clone();
        let raw = crate::unit_wire::serialize_resource_snapshot_json(&snapshot);
        let parsed = crate::unit_wire::parse_snapshot_json(&raw).unwrap();
        let mut restored = NuriWorld::new();
        let mut reopened = make_runner();
        let plan = reopened.saved_tuple_restore_plan().unwrap();
        crate::unit_wire::restore_world_resources_with_tuple_plan(&mut restored, &parsed, Some(&plan)).unwrap();
        assert_eq!(restored.state_hash(), world.world().state_hash());
        let baseline = runner.run_update(world.world(), &empty_input(), &HashMap::new()).unwrap();
        let resumed = reopened.run_update(&restored, &empty_input(), &HashMap::new()).unwrap();
        assert_eq!(baseline.patch.ops, resumed.patch.ops);
    }

    // The structured log keeps the exact ratio. The reader sees a sparse
    // presentation layer anchored to the same committed result.
    fn v141_human_texts(source: &str) -> Result<serde_json::Value, String> {
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "v141.ddn", Some(1), Some("v1-core-v25"),
        ).map_err(|error| error.to_string())?;
        let mut texts = summary["output_log_texts"].clone();
        let human = &summary["human_output_display"];
        if let Some(rows) = human["rows"].as_array() {
            assert_eq!(human["state_hash"], summary["state_hash"]);
            for row in rows {
                let index = row["line_no"].as_u64().unwrap() as usize - 1;
                texts[index] = row["text"].clone();
            }
        }
        Ok(texts)
    }

    fn saved_end_runner(text: &str) -> DdnRunner {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        let root = r#"(글판="v25", 모듬=차림[(이름=앱, 머리="app/main.ddn", 원문="app/main.ddn")], 시작=(모듈=앱, 정의=실행)) 얽음."#;
        let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("root.ddn".into()), entry_path: "app/main.ddn".into(), files: vec![
                SourceFile { path: "root.ddn".into(), text: root.into() },
                SourceFile { path: "app/main.ddn".into(), text: text.into() },
            ],
        }, String::new()).unwrap();
        let saved = artifact.save().unwrap();
        let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(saved.as_bytes()).unwrap();
        let program = DdnProgram::from_saved_v25_project_with_mode(
            owned.sources().clone(), ParseMode::Strict, AgeTarget::Age3,
        ).unwrap();
        let mut runner = DdnRunner::new(program, "실행");
        runner.configure_project_entry("실행").unwrap();
        runner
    }

    #[test]
    fn work_end_survives_resource_reopening() {
        let make_runner = || saved_end_runner("실행:움직씨 := { 작품끝내기. 7 보여주기. }.");
        let mut runner = make_runner();
        let output = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let mut world = DetNuri::new();
        world.apply_patch(&output.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
        assert!(work_ended(world.world()));
        let snapshot = crate::runtime_surface::runtime_state_snapshot(&world, Vec::new(), 1)["resources"].clone();
        let raw = crate::unit_wire::serialize_resource_snapshot_json(&snapshot);
        let parsed = crate::unit_wire::parse_snapshot_json(&raw).unwrap();
        let mut restored = NuriWorld::new();
        let mut reopened = make_runner();
        let plan = reopened.saved_tuple_restore_plan().unwrap();
        crate::unit_wire::restore_world_resources_with_tuple_plan(&mut restored, &parsed, Some(&plan)).unwrap();
        assert_eq!(restored.state_hash(), world.world().state_hash());
        assert!(work_ended(&restored));
        assert!(reopened.run_update(&restored, &empty_input(), &HashMap::new()).err().unwrap().contains("E_WORK_ALREADY_ENDED"));
    }

    #[test]
    fn selected_start_cleanup_runs_once_after_resume_or_rolls_back_the_whole_madi() {
        for fail in [false, true] {
            let cleanup = if fail { "9 보여주기. (1 / (수 - 2)) 보여주기." } else { "수 보여주기." };
            let source = format!(r#"채비 {{ 수:바른수 := 0. }}.
실행:움직씨 := {{
    (마무리)할때 {{ {cleanup} }}.
    (매마디)마다 {{ 수 <- 수 + 1. (수 == 2)이면 {{ 작품끝내기. }}. 7 보여주기. }}.
}}."#);
            let mut input = empty_input();
            input.dt = crate::input_receipt::alpha_host_dt();
            let defaults = HashMap::new();
            let mut runner = saved_end_runner(&source);
            let mut world = DetNuri::new();
            let first = runner.run_update(world.world(), &input, &defaults).unwrap();
            assert_eq!(first.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["7"]);
            world.apply_patch(&first.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
            assert!(!work_ended(world.world()));
            let before = world.world().state_hash();
            let snapshot = crate::runtime_surface::runtime_state_snapshot(&world, Vec::new(), 1)["resources"].clone();
            let raw = crate::unit_wire::serialize_resource_snapshot_json(&snapshot);
            let parsed = crate::unit_wire::parse_snapshot_json(&raw).unwrap();
            let mut reopened = saved_end_runner(&source);
            let plan = reopened.saved_tuple_restore_plan().unwrap();
            let mut restored = DetNuri::new();
            crate::unit_wire::restore_world_resources_with_tuple_plan(restored.world_mut(), &parsed, Some(&plan)).unwrap();
            assert_eq!(restored.world().state_hash(), before);
            input.tick_id += 1;
            if fail {
                for _ in 0..2 {
                    let error = reopened.run_update_diagnostic(restored.world(), &input, &defaults).err().unwrap();
                    let diagnostic = crate::runtime_surface::execution_error_diagnostic(error, "app/main.ddn");
                    assert_eq!(diagnostic.message, "0으로 나눌 수 없습니다");
                    assert_eq!(reopened.work_cost_receipt().counters.committed_madi, 0);
                    assert_eq!(restored.world().state_hash(), before);
                    assert!(!work_ended(restored.world()));
                }
            } else {
                let resumed = reopened.run_update(restored.world(), &input, &defaults).unwrap();
                let direct = runner.run_update(world.world(), &input, &defaults).unwrap();
                for result in [&resumed, &direct] {
                    assert_eq!(result.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["7", "2"]);
                }
                restored.apply_patch(&resumed.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
                world.apply_patch(&direct.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
                assert_eq!(restored.world().state_hash(), world.world().state_hash());
                assert!(work_ended(restored.world()));
                input.tick_id += 1;
                assert!(reopened.run_update(restored.world(), &input, &defaults).err().unwrap().contains("E_WORK_ALREADY_ENDED"));
            }
        }
    }

    #[test]
    fn cleanup_in_an_unselected_definition_is_not_an_entry_hook() {
        let source = "일:움직씨 := { (마무리)할때 { 9 보여주기. }. }. 실행:움직씨 := { 작품끝내기. }.";
        let program = DdnProgram::from_v25_source(source, "end.ddn").unwrap();
        let mut runner = DdnRunner::new(program, "실행").with_named_entry_after_definitions();
        let error = runner.run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).err().unwrap();
        assert!(error.contains("E_PROJECT_HOOK_OUTSIDE_SELECTED_START"), "{error}");
    }

    #[test]
    fn work_end_completes_the_current_madi_once() {
        let source = "(매마디)마다 { 1 보여주기. 작품끝내기. 2 보여주기. }. (마무리)할때 { 3 보여주기. }.";
        let run = |text: &str, ticks| crate::runtime_surface::run_summary_from_supported_source_profile(
            text, "end.ddn", Some(ticks), Some("v1-core-v25"),
        ).unwrap();
        let first = run(source, 1);
        let longer = run(source, 4);
        assert_eq!(longer["output_log_texts"], serde_json::json!(["1", "2", "3"]));
        assert_eq!(longer["done"], true);
        assert_eq!(first["state_hash"], longer["state_hash"]);
        let not_ended = run("(매마디)마다 { 1 보여주기. }. (마무리)할때 { 3 보여주기. }.", 2);
        assert_eq!(not_ended["output_log_texts"], serde_json::json!(["1", "1"]));
        assert_ne!(not_ended["done"], true);
    }

    #[test]
    fn discarded_failure_notifies_without_changing_the_answer() {
        let seed = r#"(금액:바른수) 사기:(바른수,글)맺음:셈씨 := {
            (금액 < 5)이면 { 사기 <- (바른수,글)맺음.$안됨(까닭="모자라요"). }
            아니면 { 사기 <- (바른수,글)맺음.$잘됨(값=금액 - 5). }.
        }."#;
        for (line, notices) in [
            ("(3) 사기.", 1),
            ("(7) 사기.", 0),
            ("받은값 := (3) 사기.", 0),
            ("(3) 사기 안되면 { \"복구\" 보여주기. }.", 0),
        ] {
            let source = format!("{seed} {line} \"끝\" 보여주기.");
            let result = crate::runtime_surface::run_summary_from_supported_source_profile(
                &source, "discard.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{line}: {error}"));
            let expected = if line.contains("안되면") {
                serde_json::json!(["복구", "끝"])
            } else {
                serde_json::json!(["끝"])
            };
            assert_eq!(result["output_log_texts"], expected);
            let alerts = result["promise_alerts"].as_array();
            assert_eq!(alerts.map_or(0, Vec::len), notices);
            if let Some(alert) = alerts.and_then(|rows| rows.first()) {
                assert!(alert.as_str().unwrap().contains("안됨"));
            }
        }
    }

    fn v141_texts(source: &str) -> Result<serde_json::Value, String> {
        crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "v141.ddn", Some(1), Some("v1-core-v25"),
        ).map(|summary| summary["output_log_texts"].clone()).map_err(|error| error.to_string())
    }

    #[test]
    fn remaining_advice_preserves_refusals_and_reads_the_suggested_forms() {
        for (source, code, advice) in [
            ("(매마디)마다 { 없는값. }.", "E_UNUSED_EXPRESSION", "정의되지 않은 이름입니다: 없는값"),
            ("(x) 1..=2에 대해 { 없는값. }.", "E_UNUSED_EXPRESSION", "정의되지 않은 이름입니다: 없는값"),
            ("(매마디)마다 { 없는값 보여주기. }.", "E_CHECK_UNKNOWN_NAME", "먼저 이름에 값을 담거나"),
            ("(x) 1..=2에 대해 { 없는값 보여주기. }.", "E_CHECK_UNKNOWN_NAME", "먼저 이름에 값을 담거나"),
            ("그침.", "E_CHECK_UNKNOWN_NAME", "멈추기로 바뀌었습니다"),
            ("2. 보여주기.", "E_UNUSED_EXPRESSION", "2 보여주기."),
            ("2.e3 보여주기.", "E_UNUSED_EXPRESSION", "2e3 보여주기."),
            ("붓기.", "E_CHECK_UNKNOWN_NAME", "정의되지 않은 이름입니다: 붓기"),
            ("시작하기.", "E_UNUSED_EXPRESSION", "정의되지 않은 이름입니다: 시작하기"),
            ("넘어가기.", "E_UNUSED_EXPRESSION", "정의되지 않은 이름입니다: 넘어가기"),
            ("(수:바른수) 붓기:움직씨 := { 수 보여주기. }. 붓기.", "E_UNUSED_EXPRESSION", "받는자리에 값을"),
            ("2@m*(s) 보여주기.", "E_UNIT_OPERATOR_SPACING", "2@(m*s)"),
        ] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains(code) && error.contains(advice), "{source}: {error}");
            assert!(!error.contains("이름에 담거나 식 뒤에"), "{source}: {error}");
        }
        for (source, answer) in [
            ("2 보여주기.", "2"), ("2e3 보여주기.", "2000"),
            ("2@(m*s) 보여주기.", "2@(m*s)"), ("2@m * (3) 보여주기.", "6@m"),
            ("(수:바른수) 붓기:움직씨 := { 수 보여주기. }. (2) 붓기.", "2"),
        ] {
            assert_eq!(v141_human_texts(source).unwrap(), serde_json::json!([answer]), "{source}");
        }
        assert_eq!(v141_texts("2@(m*s) 보여주기.").unwrap(), serde_json::json!(["2@m*s"]));
        assert!(v141_texts("2@m*(s) 보여주기.").unwrap_err().contains("2@m * (s)"));
        let ordinary = v141_texts("값 := 2. (매마디)마다 { 값. }.").unwrap_err();
        assert!(ordinary.contains("E_UNUSED_EXPRESSION") && !ordinary.contains("정의되지 않은 이름"));
        let old = v141_texts("그침 := 1. 그침 보여주기.").unwrap();
        assert_eq!(old, serde_json::json!(["1"]));
        assert!(v141_texts("멈추기.").unwrap_err().contains("E_LOOP_CONTROL_SCOPE"));
        assert!(v141_texts("되풀이: { 멈추기. }.").is_ok());
    }

    #[test]
    fn japanese_value_position_advises_the_explicit_call() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "j1.ddn", Some(1), Some("v1-core-v25-ja-base-r1"),
        );
        let error = run("#!日本語\n一日:手続き := { 1 表示. }. 一日 表示.").unwrap_err().to_string();
        assert!(error.contains("E_CHECK_NILADIC_CALL_REQUIRED") && error.contains("() 一日."), "{error}");
        assert!(!error.contains("一日하기"));
        let summary = run("#!日本語\n一日:手続き := { 1 表示. }. () 一日.").unwrap();
        assert_eq!(summary["output_log_texts"], serde_json::json!(["1"]));
    }

    #[test]
    fn discarded_names_must_resolve_to_a_niladic_call() {
        // 설명서 3장 3의 첫 예.
        let first = "채비 { 날:바른수 := 0. }. 하루:움직씨 := { 날 <- 날 + 1. }. () 하루. 하루하기. 날 보여주기.";
        assert_eq!(v141_texts(first).unwrap(), serde_json::json!(["2"]));
        const DAY: &str = "채비 { 날:바른수 := 0. }. 하루:움직씨 := { 날 <- 날 + 1. }. ";
        for body in [
            "(날 == 0)이면 { 하루하기. }.",
            "(하루하기).",
            "(ㄴ) 차림[1]에 대해 { 하루하기. }.",
            "{ 하루하기. }한것.",
            "보냄:움직씨 := { 하루하기. }. () 보냄.",
            "(매마디)마다 { 하루하기. }.",
            "{ 하루하기. 없음. }한것.",
            "((날 == 0)이면 하루하기 아니면 없음).",
        ] {
            let source = format!("{DAY}{body} 날 보여주기.");
            assert_eq!(v141_texts(&source).unwrap_or_else(|error| panic!("{source}: {error}")),
                serde_json::json!(["1"]), "{body}");
        }
        let later = "채비 { 날:바른수 := 0. }. 하루하기. 하루:움직씨 := { 날 <- 날 + 1. }. 날 보여주기.";
        assert_eq!(v141_texts(later).unwrap(), serde_json::json!(["1"]));
        // 답변 2031이 확정한 단독 문장과 값 자리의 이름을 구별한다.
        assert_eq!(v141_texts(&format!("{DAY}작품끝내기. 날 보여주기.")).unwrap(),
            serde_json::json!(["0"]));
        let value = v141_texts(&format!("{DAY}작품끝내기 보여주기.")).unwrap_err();
        assert!(value.contains("정의되지 않은 이름입니다: 작품끝내기"), "{value}");
        for name in ["하루허기", "없는일하기"] {
            let source = format!("{DAY}{name}.");
            let error = v141_texts(&source).expect_err(&source);
            assert!(error.contains(&format!("정의되지 않은 이름입니다: {name}")), "{source}: {error}");
        }
        let bare = v141_texts(&format!("{DAY}하루.")).unwrap_err();
        assert!(bare.contains("() 하루."), "{bare}");
        for source in [
            "물 := 1. 물.", "물 := 1. 물 + 1.", "남길이름기 := 3. 남길이름기.",
            "하루하기 := 1. 하루하기.",
            "(수:바른수) 하루:움직씨 := { 수 보여주기. }. 하루하기.",
            "하루:움직씨 := { 1 보여주기. }. 하루.",
            "하루:움직씨 := { 1 보여주기. }. (매마디)마다 { 하루하기 := 3. 하루하기. }.",
            "{ 물. 없음. }한것.",
        ] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains("E_UNUSED_EXPRESSION"), "{source}: {error}");
        }
    }

    #[test]
    fn v25_offset_temperature_arithmetic_guides_to_mean() {
        assert_eq!(v141_human_texts("(차림[20@C,10@C]) 평균 보여주기.").unwrap(), serde_json::json!(["288.15@K"]));
        for source in [
            "(20@C + 10@C) 보여주기.",
            "날 := 20@C. 밤 := 50@F. (날 + 밤) 보여주기.",
            "날 := 68@F. 밤 := 50@F. (날 + 밤) 보여주기.",
            "((차림[20@C, 10@C]) 합계) 보여주기.",
            "날 := 20@C. 밤 := 50@F. (차림[날, 밤]) 합계 보여주기.",
        ] {
            let error = v141_texts(source).unwrap_err();
            assert!(error.contains("E_OFFSET_TEMPERATURE_ARITHMETIC"), "{source}: {error}");
            assert!(error.contains("기온들의 평균"), "{source}: {error}");
        }
        for (source, expected) in [
            ("(20@C * 2) 보여주기.", "5863/10@K"),
            ("날 := 32@F. (2 * 날) 보여주기.", "5463/10@K"),
            ("(20@C / 2) 보여주기.", "5863/40@K"),
            ("(차림[20@K, 10@K]) 합계 보여주기.", "30@K"),
            ("(20@K + 10@K) 보여주기.", "30@K"),
            ("((30@C - 20@C) == 10@K) 보여주기.", "참"),
            ("(차림[20@C,10@C]) 평균 보여주기.", "5763/20@K"),
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([expected]));
        }
    }

    #[test]
    fn list_extrema_and_two_number_extrema() {
        assert_eq!(v141_human_texts("(차림[0.3, 0.1, 0.2]) 최솟값 보여주기.").unwrap(), serde_json::json!(["0.1"]));
        for (name, expected) in [("최솟값", "1"), ("최댓값", "3")] {
            let source = format!("값들 := 차림[3, 1, 2]. 답:바른수 := (값들) {name}. 답 보여주기. (차림[3, 1, 2]) {name} 보여주기. (3, 1) {name} 보여주기.");
            assert_eq!(v141_texts(&source).unwrap(), serde_json::json!([expected, expected, expected]));
            let empty = format!("빈:(바른수)차림 := 차림[]. (빈) {name} 보여주기.");
            let error = v141_texts(&empty).unwrap_err();
            assert!(error.contains("빈 차림"), "{error}");
            let text = format!("(차림[\"가\", \"나\"]) {name} 보여주기.");
            let error = v141_texts(&text).unwrap_err();
            assert!(error.contains(format!("{name}에는 글 대신 수를 넣으세요.").as_str()), "{error}");
            for bad in ["차림[\"글\"]", "차림[1@m, 2@s]"] {
                assert!(v141_texts(&format!("({bad}) {name} 보여주기.")).is_err());
            }
        }
        for (source, expected) in [
            ("(차림[7]) 최솟값 보여주기.", "7"),
            ("(차림[-4, -2, -7]) 최댓값 보여주기.", "-2"),
            ("(차림[0.3, 0.1, 0.2]) 최솟값 보여주기.", "1/10"),
            ("(차림[1@m, 3@m]) 최댓값 보여주기.", "3@m"),
            ("(차림[3, 1, 3]) 최댓값 보여주기.", "3"),
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([expected]), "{source}");
        }
    }

    #[test]
    fn root_in_a_list_preserves_each_rational_leaf_spelling() {
        let source = "차림[0.5, 1/2, √(2)] 보여주기.";
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["차림[1/2, 1/2, √(2)]"]));
        assert_eq!(v141_human_texts(source).unwrap(), serde_json::json!(["차림[0.5, 1/2, √(2)]"]));
        let named = "값들 := 차림[0.5, √(2)]. 값들 보여주기.";
        assert_eq!(v141_human_texts(named).unwrap(), serde_json::json!(["차림[0.5, √(2)]"]));
    }

    #[test]
    fn decimal_initializer_can_receive_an_exact_root_without_retyping_other_values() {
        for source in [
            "물 := 0.5. 물 <- √(2). 물 보여주기.",
            "물 := 1/2. 물 <- √(2). 물 보여주기.",
            "물:정확수 := 0.5. 물 <- √(2). 물 보여주기.",
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["√(2)"]), "{source}");
        }
        assert!(v141_texts("물:나눔수 := 0.5. 물 <- √(2). 물 보여주기.").is_err());
        let decimal = "물 := 0.5. 물 <- 0.25. 물 보여주기.";
        assert_eq!(v141_texts(decimal).unwrap(), serde_json::json!(["1/4"]));
        assert_eq!(v141_human_texts(decimal).unwrap(), serde_json::json!(["0.25"]));
        let mixed = "차림[0.5, 1/2] 보여주기.";
        assert_eq!(v141_texts(mixed).unwrap(), serde_json::json!(["차림[1/2, 1/2]"]));
        assert_eq!(v141_human_texts(mixed).unwrap(), serde_json::json!(["차림[0.5, 1/2]"]));
    }

    #[test]
    fn result_record_field_update_keeps_other_owners_and_shared_list_cells() {
        let source = r#"(등불:바른수, 이름:글) 인물:묶음씨 := {}.
            (값:바른수) 새인물:인물:셈씨 := {
                원본 := (등불=1, 이름="샘") 인물.
                새인물 <- 원본.
                새인물.등불 <- 값.
            }.
            결과 := (3) 새인물. 결과.등불 보여주기. 결과.이름 보여주기.
            위치 := 차림[1, 2, 3]. 어제위치 := 위치.
            위치[0] <- 10. 위치[0] 보여주기. 어제위치[0] 보여주기."#;
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["3", "샘", "10", "1"]));
        let missing = source.replace("새인물 <- 원본.", "");
        assert!(v141_texts(&missing).is_err());
        let read = source.replace("새인물.등불 <- 값.", "새인물.등불 <- 새인물.등불.");
        assert!(v141_texts(&read).unwrap_err().contains("E_RESULTPLACE_READ_FORBIDDEN"));
        let output = source.replace("새인물.등불 <- 값.", "새인물.등불 보여주기.");
        assert!(v141_texts(&output).unwrap_err().contains("E_SEMSSI_OUTPUT_EFFECT"));
    }

    #[test]
    fn blank_setup_name_has_its_own_read_error() {
        let empty = v141_texts("채비 { 물:바른수. }. 물 보여주기.").unwrap_err();
        assert!(empty.contains("아직 값을 담지 않았습니다"), "{empty}");
        let unknown = v141_texts("채비 { 물:바른수. }. 불 보여주기.").unwrap_err();
        assert!(!unknown.contains("아직 값을 담지 않았습니다"), "{unknown}");
        assert_eq!(v141_texts("채비 { 물:바른수. }. 물 <- 3. 물 보여주기.").unwrap(), serde_json::json!(["3"]));
    }

    #[test]
    fn power_particles_bind_base_and_exponent_in_either_order() {
        for source in [
            "2를 10으로 거듭제곱 보여주기.",
            "10으로 2를 거듭제곱 보여주기.",
            "(2를 10으로 거듭제곱) 보여주기.",
            "(10으로 2를 거듭제곱) 보여주기.",
            "바탕값 := 2. 횟수 := 10. (횟수로 바탕값을 거듭제곱) 보여주기.",
            "((1 + 1)를 (5 + 5)로 거듭제곱) 보여주기.",
            "((2, 10) 거듭제곱) 보여주기.",
            "((지수=10, 밑=2) 거듭제곱) 보여주기.",
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["1024"]), "{source}");
        }
        assert_eq!(v141_texts("((10, 2) 거듭제곱) 보여주기.").unwrap(), serde_json::json!(["100"]));
    }

    #[test]
    fn power_particles_preserve_the_positional_unit_rules() {
        let positional = v141_texts("((2@m, 10) 거듭제곱) 보여주기.");
        let bound = v141_texts("((2@m)를 10으로 거듭제곱) 보여주기.");
        match positional {
            Ok(value) => assert_eq!(bound.unwrap(), value),
            Err(_) => assert!(bound.is_err()),
        }
    }

    #[test]
    fn a_line_that_only_calculates_is_refused_and_a_line_that_calls_is_kept() {
        const 앞: &str = "채비 { 물:바른수 := 5. }. (얼마:바른수) 붓기:움직씨 := { 물 <- 물 + 얼마. }. (수:바른수) 두배:바른수:셈씨 := { 두배 <- 수 * 2. }. ";
        for (line, wanted) in [
            ("(2) 붓기.", "7"),
            ("((2) 붓기).", "7"),
            ("((물 > 3)이면 (2) 붓기 아니면 (3) 붓기).", "7"),
            ("((물 > 3)이면 (2) 붓기 아니면 없음).", "7"),
            ("((물 > 3)이면 ((물 > 9)이면 (1) 붓기 아니면 (2) 붓기) 아니면 (3) 붓기).", "7"),
            ("{ (2) 붓기. }한것.", "7"),
            ("{ (물 > 3)이면 { (2) 붓기. } 아니면 { (3) 붓기. }. }한것.", "7"),
            ("{ (2) 붓기. 없음. }한것.", "7"),
            ("{ (물 > 3)이면 { (2) 붓기. 없음. } 아니면 { 없음. }. }한것.", "7"),
            ("{ { (2) 붓기. 없음. }한것. }한것.", "7"),
            ("(3) 두배 해서 (1) 붓기.", "6"),
            ("(2) 붓기 안되면 { \"못\" 보여주기. }.", "7"),
        ] {
            let source = format!("{앞}{line} 물 보여주기.");
            assert_eq!(v141_texts(&source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!([wanted]), "{source}");
        }
        for line in ["물 + 1.", "물.", "((물 > 3)이면 1 아니면 2).", "((물 > 3)이면 없음 아니면 없음).",
            "{ 1. 2. 3. }한것.", "{ (2) 붓기. 물. }한것.", "{ 물 > 3. }인것.", "{ 없음. }한것.",
            "{ 물 + 1. 없음. }한것.", "{ 없음. 없음. }한것.", "{ 없음. (2) 붓기. }한것."] {
            let source = format!("{앞}{line} 물 보여주기.");
            let error = v141_texts(&source).expect_err(&source);
            assert!(error.contains("E_UNUSED_EXPRESSION"), "{source}\n{error}");
        }
    }

    #[test]
    fn declared_kinds_inside_collections_records_and_functions_use_the_program_table() {
        const 과일: &str = "과일:이름씨 := { 이름:글. 값:바른수. }. 물건:이름씨 := { 이름:글. 값:바른수. }. 감 := (이름=\"감\", 값=5)인 과일. ";
        for (rest, wanted) in [
            ("것들:(과일)차림 := 차림[감, 감]. ((것들) 길이) 보여주기.", "2"),
            ("것들:((과일)차림)차림 := 차림[차림[감]]. ((것들) 길이) 보여주기.", "1"),
            ("(값:바른수) 만듦:(과일)차림:셈씨 := { 만듦 <- 차림[(이름=\"배\", 값=값)인 과일]. }. (((3) 만듦) 길이) 보여주기.", "1"),
            ("(든것:과일) 바구니:묶음씨 := { }. 큰것:바구니 := (든것=감) 바구니. 큰것.든것.값 보여주기.", "5"),
            ("(규칙:(과일 --> 바른수), 것:과일) 재보기:움직씨 := { ((것) 규칙) 보여주기. }. (ㄱ |-> ㄱ.값 + 1, 감) 재보기.", "6"),
        ] {
            assert_eq!(v141_texts(&format!("{과일}{rest}")).unwrap(), serde_json::json!([wanted]), "{rest}");
        }
        let other = format!("{과일}것들:(과일)차림 := 차림[(이름=\"공책\", 값=5)인 물건].");
        assert!(format!("{:?}", v141_texts(&other).unwrap_err()).contains("물건"));
    }

    #[test]
    fn v16_json_and_csv_aliases_match_the_korean_names() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "v16.ddn", Some(1), Some("v1-core-v25")).map_err(|error| error.to_string());
        let columns = r#"열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓), (이름:"값", 씨이름:"바른수", 비울수있음:참)]"#;
        for source in [
            r#"(이름:글, 나이:바른수) 사람:묶음씨 := {}. ((글="{\"이름\":\"가\",\"나이\":3}", 씨=사람) 제이슨.읽기) 보여주기."#.to_string(),
            r#"(이름:글) 사람:묶음씨 := {}. ((글="{\"이름\":3}", 씨=사람) 제이슨.읽기) 보여주기."#.to_string(),
            r#"(이름:글) 사람:묶음씨 := {}. ((글="{\"이름\":", 씨=사람) 제이슨.읽기) 보여주기."#.to_string(),
            r#"((글="8", 씨=바른수) 제이슨.읽기) 보여주기."#.to_string(),
            r#"("8"~을 바른수~로 제이슨.읽기) 보여주기."#.to_string(),
            r#"((값=(이름:"가", 나이:3)) 제이슨.쓰기) 보여주기."#.to_string(),
            format!(r#"((글="이름,값\n가,1\n", {columns}) 씨에스브이.읽기) 보여주기."#),
            format!(r#"((글="이름,값\n가\n", {columns}) 씨에스브이.읽기) 보여주기."#),
            r#"((열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓)], 행들=차림[(이름:"가,나")]) 씨에스브이.쓰기) 보여주기."#.to_string(),
        ] {
            let alias = source.replace("제이슨.", "json.").replace("씨에스브이.", "csv.");
            let (korean, english) = (run(&source).expect(&source), run(&alias).expect(&alias));
            assert_eq!(english["output_log_texts"], korean["output_log_texts"], "{alias}");
            assert!(korean["state_hash"].is_string());
            assert_eq!(english["state_hash"], korean["state_hash"], "{alias}");
        }
        // 틀린 받는자리도 같은 까닭으로 거부한다.
        for source in [r#"("8") 제이슨.읽기 보여주기."#, r#"((글="8", 글="9") 제이슨.읽기) 보여주기."#, r#"((열들=차림[]) 씨에스브이.쓰기) 보여주기."#] {
            let alias = source.replace("제이슨.", "json.").replace("씨에스브이.", "csv.");
            let code = |source: &str| run(source).unwrap_err().split(':').next().unwrap().to_string();
            assert_eq!(code(&alias), code(source), "{alias}");
        }
        // 사람이 지은 이름은 그대로 쓴다.
        assert_eq!(v141_texts("json := 3. csv := 4. (json + csv) 보여주기.").unwrap(), serde_json::json!(["7"]));
        assert!(v141_texts("((글=\"8\", 씨=바른수) JSON.읽기) 보여주기.").is_err());
    }

    #[test]
    fn v141_square_keeps_the_kind_of_an_undecided_or_iterated_base() {
        for (source, expected) in [
            ("물 := 3. (((물) 제곱) + 1) 보여주기.", vec!["10"]),
            ("(((-3) 제곱) + 1) 보여주기.", vec!["10"]),
            ("(((1/2) 제곱) + 1) 보여주기.", vec!["5/4"]),
            ("물 := 2. (((물, 3) 거듭제곱) + 1) 보여주기.", vec!["9"]),
            ("(번) 차림[1,2,3]에 대해 { (((번) 제곱) + 1) 보여주기. }.", vec!["2", "5", "10"]),
            ("표 := 차림[1,2,3]. (((표[1]) 제곱) + 1) 보여주기.", vec!["5"]),
            // A shown square does not settle its list; the list may change kind.
            ("표 := 차림[1,2]. ((표[1]) 제곱) 보여주기. 표 <- 차림[0.5]. ((표[0]) 제곱) 보여주기.", vec!["4", "1/4"]),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(expected), "{source}");
        }
        assert!(v141_texts("(((2) 제곱) + \"글\") 보여주기.").is_err());
    }

    #[test]
    fn supplied_data_text_sources_keep_their_answers() {
        // The supplied CSV and JSON sources are checked and run only through these calls.
        for (source, shown) in [
            (r#"(이름:글, 나이:바른수, 별명:(글)차림) 사람:묶음씨 := {}. ((글="{\"이름\":\"가\",\"나이\":3,\"별명\":[\"나\",\"\\u0041\"]}", 씨=사람) 제이슨.읽기) 보여주기."#,
                r#"(사람, 자료글실패씨)맺음.$잘됨((나이: 3, 별명: 차림[나, A], 이름: 가))"#),
            (r#"(이름:글) 사람:묶음씨 := {}. ((글="{\"이름\":3}", 씨=사람) 제이슨.읽기) 보여주기."#,
                r#"(사람, 자료글실패씨)맺음.$안됨(자료글실패씨.$씨불일치((끝: 11, 시작: 10)))"#),
            (r#"(이름:글) 사람:묶음씨 := {}. ((글="{\"이름\":", 씨=사람) 제이슨.읽기) 보여주기."#,
                r#"(사람, 자료글실패씨)맺음.$안됨(자료글실패씨.$형식오류((끝: 10, 시작: 10)))"#),
            (r#"((글="이름,값\n가,1\n\"나,다\",\n", 열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓), (이름:"값", 씨이름:"바른수", 비울수있음:참)]) 씨에스브이.읽기) 보여주기."#,
                r#"(씨에스브이읽기씨, 자료글실패씨)맺음.$잘됨(씨에스브이읽기씨.$표(열들=차림[(비울수있음: 거짓, 씨이름: 글, 이름: 이름), (비울수있음: 참, 씨이름: 바른수, 이름: 값)], 행들=차림[(값: 1, 이름: 가), (값: , 이름: 나,다)]))"#),
            (r#"((글="이름,값\n가\n", 열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓), (이름:"값", 씨이름:"바른수", 비울수있음:참)]) 씨에스브이.읽기) 보여주기."#,
                r#"(씨에스브이읽기씨, 자료글실패씨)맺음.$안됨(자료글실패씨.$칸수불일치((끝: 14, 시작: 11)))"#),
            // A repeated header name points at its first repetition, whatever the spelling order.
            (r#"((글="이름,값,이름\n가,1,나\n", 열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓), (이름:"값", 씨이름:"글", 비울수있음:거짓), (이름:"이름", 씨이름:"글", 비울수있음:거짓)]) 씨에스브이.읽기) 보여주기."#,
                r#"(씨에스브이읽기씨, 자료글실패씨)맺음.$안됨(자료글실패씨.$중복열((끝: 17, 시작: 11)))"#),
            (r#"((글="값,이름,이름,값\n", 열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓), (이름:"값", 씨이름:"글", 비울수있음:거짓), (이름:"이름", 씨이름:"글", 비울수있음:거짓)]) 씨에스브이.읽기) 보여주기."#,
                r#"(씨에스브이읽기씨, 자료글실패씨)맺음.$안됨(자료글실패씨.$중복열((끝: 17, 시작: 11)))"#),
            (r#"((글="값,이름,값,이름\n", 열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓), (이름:"값", 씨이름:"글", 비울수있음:거짓), (이름:"이름", 씨이름:"글", 비울수있음:거짓)]) 씨에스브이.읽기) 보여주기."#,
                r#"(씨에스브이읽기씨, 자료글실패씨)맺음.$안됨(자료글실패씨.$중복열((끝: 14, 시작: 11)))"#),
            (r#"((열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓)], 행들=차림[차림["가,나"]]) 씨에스브이.쓰기) 보여주기."#,
                r#"(글, 자료글실패씨)맺음.$안됨(자료글실패씨.$씨불일치())"#),
            (r#"((열들=차림[(이름:"이름", 씨이름:"글", 비울수있음:거짓)], 행들=차림[(이름:"가,나")]) 씨에스브이.쓰기) 보여주기."#,
                r#"(글, 자료글실패씨)맺음.$잘됨(이름
"가,나"
)"#),
            (r#"((값=(앞:차림[1, 2], 뒤:"\"")) 제이슨.쓰기) 보여주기."#,
                r#"(글, 자료글실패씨)맺음.$잘됨({"뒤":"\"","앞":[1,2]})"#),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!([shown]), "{source}");
        }
    }

    #[test]
    fn labelled_arguments_of_a_sort_may_be_written_in_any_order() {
        let key = "(ㄱ:바른수) 뒤집은값:바른수:셈씨 := { 뒤집은값 <- 0 - ㄱ. }. ";
        for call in ["(차림[3, 1, 2], 뒤집은값)", "(차림=차림[3, 1, 2], 기준=뒤집은값)", "(기준=뒤집은값, 차림=차림[3, 1, 2])"] {
            let source = format!("{key}({call} 정렬) 보여주기.");
            assert_eq!(v141_texts(&source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(["차림[3, 2, 1]"]), "{source}");
        }
        // A callable is still no value to put in order.
        for call in ["(차림[뒤집은값], 뒤집은값)", "(기준=뒤집은값, 차림=차림[뒤집은값])"] {
            let source = format!("{key}({call} 정렬) 보여주기.");
            let error = v141_texts(&source).unwrap_err();
            assert!(error.contains("E_CHECK_UNKNOWN_NAME") && error.contains("뒤집은값"), "{source}\n{error}");
        }
    }

    #[test]
    fn v15_collection_and_map_results_supply_their_element_kind() {
        for (source, expected) in [
            ("표 := (\"가\", 80) 짝맞춤. (표[\"가\"] + 1) 보여주기.", vec!["81"]),
            ("표 := (\"가\", 1/2) 짝맞춤. (((표, \"가\") 짝맞춤.필수값) + 1) 보여주기.", vec!["3/2"]),
            ("표 := (\"가\", 0) 짝맞춤. (하나) 차림[1,2,3]에 대해 { 표[\"가\"] <- 표[\"가\"] + 1. }. 표[\"가\"] 보여주기.", vec!["3"]),
            ("고른 := (차림[1,3]) 뒤집기. (고른[0] + 1) 보여주기.", vec!["4"]),
            ("값들 := 차림[1,2]. 값들 <- (값들) 뒤집기. (값들[0] + 1) 보여주기.", vec!["3"]),
            ("고른 := (차림[차림[4], 차림[1]]) 펼치기. (고른[0] + 1) 보여주기.", vec!["5"]),
            ("고른 := (\"3,4\", \",\") 자르기. (고른[0] + \"ㄱ\") 보여주기.", vec!["3ㄱ"]),
            // Only a consumer needs one kind; a mixed map can still be shown.
            ("표 := (\"이름\", \"빵\", \"수\", 3) 짝맞춤. 표[\"이름\"] 보여주기. 표[\"수\"] 보여주기.", vec!["빵", "3"]),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(expected), "{source}");
        }
        for source in [
            "표 := (\"가\", \"빵\") 짝맞춤. (표[\"가\"] + 1) 보여주기.",
            // A later write, also later in the loop body, is another source.
            "표 := (\"가\", 3) 짝맞춤. (하나) 차림[1,2]에 대해 { (표[\"가\"] + 1) 보여주기. 표 <- (\"가\", \"글\") 짝맞춤. }.",
            "표 := (\"가\", 1) 짝맞춤. 표[\"가\"] <- 표[\"가\"] / 2.",
        ] {
            assert!(v141_texts(source).unwrap_err().contains("TYPE_MISMATCH"), "{source}");
        }
    }

    #[test]
    fn v141_fraction_first_written_in_a_block_has_a_saved_type() {
        for (source, expected) in [
            ("(1 == 1)이면 { 평균 := 90 / 4. 평균 보여주기. }.", vec!["45/2"]),
            ("(1 == 2)이면 { 평균 <- 1/2. 평균 보여주기. } 아니면 { 평균 <- 1/3. 평균 보여주기. }.", vec!["1/3"]),
            ("번 := 0. { 번 < 1 }인 동안 { 번 <- 번 + 1. 평균 := 90 / 4. 평균 보여주기. }.", vec!["45/2"]),
            ("(하나값) 차림[1, 2]에 대해 { (하나값 > 1)이면 { 평균 := 90 / 4. 평균 보여주기. }. }.", vec!["45/2"]),
            ("(매마디)마다 { (1 == 1)이면 { 평균 := 90 / 4. 평균 보여주기. }. }.", vec!["45/2"]),
            ("합 := 0. 번 := 0. { 번 < 3 }인 동안 { 번 <- 번 + 1. 합 <- 합 + 0.5. }. 합 보여주기.", vec!["3/2"]),
            ("(1 == 1)이면 { 평균 := 90 / 4. 평균 보여주기. }.", vec!["45/2"]),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(expected), "{source}");
        }
        for source in [
            "(1 == 1)이면 { 평균 := 1/2. }. 평균 보여주기.",
            "(1 == 1)이면 { 평균 := 1/2. 평균 <- \"가\". }.",
            "채비 { 물값:바른수 := 1. }. (1 == 1)이면 { 물값 <- 1/2. }.",
        ] {
            assert!(v141_texts(source).is_err(), "{source}");
        }
    }

    #[test]
    fn v141_blocks_and_later_writes_share_one_fraction_slot() {
        for (source, expected) in [
            ("수 := 4. (수 > 0)이면 { 평균 <- 90 / 수. 평균 보여주기. } 아니면 { 평균 <- 0. 평균 보여주기. }.", vec!["45/2"]),
            ("수 := 4. (수 == 0)이면 { 평균 <- 0. } 아니면 { 평균 <- 90 / 수. 평균 보여주기. }.", vec!["45/2"]),
            ("평균 := 0. (참)이면 { 평균 <- 1/2. }. 평균 <- 1/3. 평균 보여주기.", vec!["1/3"]),
            ("평균 := 0. (거짓)이면 { 평균 <- 1/2. }. 평균 <- 1/3. 평균 보여주기.", vec!["1/3"]),
            ("평균 := 0. (참)이면 { 평균 <- 2. }. 평균 <- 1/2. 평균 보여주기.", vec!["1/2"]),
            ("(거짓)이면 { 자리 <- 1/2. } 아니면 { 자리 <- 1. ((차림[\"가\", \"나\"])[자리]) 보여주기. }.", vec!["나"]),
            // An integer that is needed as an integer keeps its kind.
            ("(참)이면 { 칸 <- 3. (하나) 1..=칸에 대해 { 하나 보여주기. }. } 아니면 { 칸 <- 1/2. }.", vec!["1", "2", "3"]),
            ("(참)이면 { 칸 <- 2. 다음 := 칸 + 1. ((\"가\", 다음) 되풀이하기) 보여주기. } 아니면 { 칸 <- 1/2. }.", vec!["가가가"]),
            ("(참)이면 { 칸 <- 3. 덤:바른수 := 1. 칸 보여주기. } 아니면 { 칸 <- 1/2. }.", vec!["3"]),
            ("(참)이면 { 칸 <- 2. 몫 <- 1/2. ((\"가\", 칸) 되풀이하기) 보여주기. } 아니면 { 칸 <- 1/2. 몫 <- 0. }.", vec!["가가"]),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(expected), "{source}");
        }
    }

    #[test]
    fn v141_guidance_names_the_replacement_and_a_split_arrow_only_warns() {
        for (source, expected) in [
            ("첫거리 := 3. 첫거리 보여줘.", "`보여주기`를 쓰세요"),
            ("(3 + 4) 출력.", "`보여주기`를 쓰세요"),
            ("3 보여주기。", "`。`를 `.`로 바꿔 주세요"),
            ("（3 + 4） 보여주기.", "`（`를 `(`로 바꿔 주세요"),
            ("접수계획:일묶음씨 := { 3 보여주기. }.", "아직 지원하지 않습니다"),
        ] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains(expected), "{source}\n{error}");
        }
        // An authored name with the same spelling is not touched.
        assert_eq!(v141_texts("출력 := 3. 출력 보여주기.").unwrap(), serde_json::json!(["3"]));
        for (source, warned) in [
            ("첫거리 := 1. 첫거리 < - 5. 첫거리 보여주기.", true),
            ("첫거리 := 1. 첫거리 <- - 5. 첫거리 보여주기.", false),
            ("첫거리 := 1. (첫거리 < - 5) 보여주기.", false),
            ("첫거리 := 1. (첫거리 < -5)이면 { 1 보여주기. }.", false),
        ] {
            let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "v141.ddn", Some(1), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{source}\n{error}"));
            assert_eq!(summary["parse_warnings"].to_string().contains("W_SPLIT_ARROW"), warned, "{source}");
        }
    }

    #[test]
    fn v141_setup_ignores_quotes_and_braces_in_comments() {
        for source in [
            "채비 {\n높이:바른수 := 3. // \"큰 높이\n}.\n높이 보여주기.",
            "채비 {\n높이:바른수 := 3. // } 닫는 괄호\n}.\n높이 보여주기.",
            "채비 { 말:글 := \"가\\\\\". 높이:바른수 := 3. }. 높이 보여주기.",
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(["3"]), "{source}");
        }
    }

    #[test]
    fn v141_setup_rejects_a_name_already_in_the_top_level() {
        for source in [
            "채비 { 첫값:바른수 := 3. 첫값:바른수 := 4. }.",
            "채비 { 첫값:바른수 := 3. }. 채비 { 첫값:바른수 := 4. }.",
            "첫값 := 1. 채비 { 첫값 := 1 + 1. }.",
        ] {
            assert!(v141_texts(source).expect_err(source).contains("같은 이름을 중복"), "{source}");
        }
        assert_eq!(v141_texts("채비 { 첫값:바른수 := 3. }. (1 == 1)이면 { 첫값 := 5. }. 첫값 보여주기.").unwrap(), serde_json::json!(["3"]));
    }

    #[test]
    fn v141_true_and_false_cannot_be_defined_or_written() {
        for source in [
            "참 := 거짓.",
            "참 := 거짓.",
            "채비 { 참:바른수 := 3. }.",
            "(참:바른수) 두배:바른수:셈씨 := { 두배 <- 참 * 2. }.",
            "(참) 차림[1,2]에 대해 { 참 보여주기. }.",
            "(매마디)마다 { 거짓 := 1. }.",
        ] {
            assert!(v141_texts(source).expect_err(source).contains("값이라서 이름으로 쓸 수 없습니다"), "{source}");
        }
        assert_eq!(v141_texts("맞음 := 참. 참외 := 3. 맞음 보여주기. 참외 보여주기.").unwrap(), serde_json::json!(["참", "3"]));
    }

    #[test]
    fn v141_unknown_type_names_are_rejected_before_running() {
        for (source, message) in [
            ("첫거리:바른스 := 3.", "`바른스`라는 씨는 없습니다"),
            ("(물:바른수) 두배:바른손:셈씨 := { 두배 <- 물. }.", "`바른손`이라는 씨는 없습니다"),
            ("계획:없는계획씨 := { 3 보여주기. }.", "`없는계획씨`라는 씨는 없습니다"),
            ("값들:(바른스)차림 := 차림[1].", "`바른스`라는 씨는 없습니다"),
            ("높이:글 := \"가\". 다른:높이 := 3.", "`높이`라는 씨는 없습니다"),
            ("(물:바른수) 두배:바른수:셈씨 := { 두배 <- 물 * 2. }. 다른:두배 := 3.", "`두배`라는 씨는 없습니다"),
            ("(원소:씨자리)두고 (물:원소) 그대로:원소:셈씨 := { 그대로 <- 물. }. 다른:원소 := 3.", "`원소`라는 씨는 없습니다"),
        ] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains(message), "{source}\n{error}");
        }
        assert_eq!(v141_texts("값들:(바른수)차림 := 차림[1]. 거리:나눔수@m := 3@m. 장부:이름씨 := { 단가:바른수. }. 첫장부:장부 := (단가=3)인 장부. 첫장부.단가 보여주기.").unwrap(), serde_json::json!(["3"]));
    }

    #[test]
    fn sized_number_names_are_refused_in_every_type_slot() {
        for name in ["셈수2", "셈수4", "셈수8", "fixed64", "sim_num"] {
            for source in [
                format!("무게:{name} := (1.5 셈수로). 3 보여주기."),
                format!("채비 {{ 무게:{name} := (1.5 셈수로). }}. 3 보여주기."),
                format!("(양:{name}) 두배:바른수:셈씨 := {{ 두배 <- 2. }}. 3 보여주기."),
                format!("(양:바른수) 두배:{name}:셈씨 := {{ 두배 <- (양 셈수로). }}. 3 보여주기."),
                format!("장부:이름씨 := {{ 단가:{name}. }}. 3 보여주기."),
                format!("값들:({name})차림 := 차림[]. 3 보여주기."),
                format!("표:(글, {name})짝맞춤 := () 짝맞춤. 3 보여주기."),
                format!("길이:{name}@m := (1.5@m 셈수로). 3 보여주기."),
            ] {
                let error = v141_texts(&source).expect_err(&source);
                assert!(error.contains("없는 이름입니다. `셈수`나 `8셈수`로 적으세요"), "{source}\n{error}");
            }
        }
        for name in ["바른수1", "바른수2", "바른수4", "바른수8", "int64"] {
            for source in [
                format!("무게:{name} := 300. 3 보여주기."),
                format!("채비 {{ 무게:{name} := 300. }}. 3 보여주기."),
                format!("(양:{name}) 두배:바른수:셈씨 := {{ 두배 <- 2. }}. 3 보여주기."),
                format!("(양:바른수) 두배:{name}:셈씨 := {{ 두배 <- 양. }}. 3 보여주기."),
                format!("장부:이름씨 := {{ 단가:{name}. }}. 3 보여주기."),
                format!("값들:({name})차림 := 차림[300]. 3 보여주기."),
                format!("표:(글, {name})짝맞춤 := () 짝맞춤. 3 보여주기."),
                format!("길이:{name}@m := 3@m. 3 보여주기."),
            ] {
                let error = v141_texts(&source).expect_err(&source);
                assert!(error.contains("바른수에는 크기가 없습니다. `바른수`로 적으세요"), "{source}\n{error}");
            }
        }
        // 바꾸기와 셈씨 넘기기에서도 적은 크기를 말없이 버리지 않는다.
        for name in ["셈수2", "셈수4", "셈수8", "fixed64", "sim_num", "바른수1", "바른수2", "바른수4", "바른수8", "int64"] {
            for source in [
                format!("((300) {name}) 보여주기."),
                format!("(시작)할때 {{ ((300) {name}) 보여주기. }}."),
                format!("(양:바른수) 옮김:바른수:셈씨 := {{ 옮김 <- ((양) {name}) 바른수. }}. ((양=3) 옮김) 보여주기."),
                format!("((차림[300], {name}) 변환) 보여주기."),
            ] {
                let error = v141_texts(&source).expect_err(&source);
                assert!(error.contains("없는 이름입니다") || error.contains("정의되지 않은 이름입니다"), "{source}\n{error}");
            }
        }
        // 값의 이름과 사용자가 만든 셈씨는 막지 않는다.
        for (source, shown) in [
            ("셈수8 := 3. 셈수8 보여주기.", "3"),
            ("바른수2 := 3. 바른수2 보여주기.", "3"),
            ("(값:바른수) 바른수2:바른수:셈씨 := { 바른수2 <- 값 * 2. }. ((값=3) 바른수2) 보여주기.", "6"),
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([shown]), "{source}");
        }
    }

    #[test]
    fn canonical_text_of_a_declared_number_is_read_again() {
        use ddonirang_lang::normalizer::{NormalizationLevel, Normalizer};
        let source = "(양:바른수) 두배:바른수:셈씨 := { 두배 <- 양 * 2. }. 채비 { 무게:바른수 := 1. }. 값들:(바른수)차림 := 차림[1]. ((양=무게) 두배) 보여주기.";
        let program = ddonirang_lang::parse_v25(source, "수.ddn").expect("program");
        let text = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
        assert_eq!(v141_texts(&text).unwrap(), v141_texts(source).unwrap(), "{text}");
    }

    // 정하지 않음: 지금 이렇게 됨. 선택 전에는 일반 시험의 통과 기준으로 쓰지 않는다.
    #[test]
    #[ignore = "정하지 않음: 시험판의 연쇄와 오른쪽 셈 범위"]
    fn observed_absence_grouping() {
        for (source, expected) in [
            (r#"값표 := ("떡", 4) 짝맞춤. (((값표, "빵") 찾기) 없으면 ((값표, "떡") 찾기) 없으면 (1 / 0)) 보여주기."#, "4"),
            (r#"값표 := ("떡", 4) 짝맞춤. (((값표, "빵") 찾기) 없으면 1 + 2) 보여주기."#, "3"),
            (r#"값표 := ("떡", 4) 짝맞춤. (((값표, "떡") 찾기) 없으면 1 + 2) 보여주기."#, "4"),
        ] {
            let original = ddonirang_lang::parse_v25(source, "lookup.ddn").unwrap();
            let text = ddonirang_lang::normalizer::Normalizer::normalize_reparseable_source(
                &original, ddonirang_lang::normalizer::NormalizationLevel::N1,
            );
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([expected]), "{source}");
            assert_eq!(v141_texts(&text).unwrap(), serde_json::json!([expected]), "{text}");
        }
    }

    #[test]
    #[ignore = "정하지 않음: v1.8.0에서 읽던 동명 셈씨"]
    fn observed_absence_callable_name() {
        for (source, expected) in [
            ("(ㄱ:바른수) 없으면:바른수:셈씨 := { 없으면 <- ㄱ. }. ((3) 없으면) 보여주기.", "3"),
            ("(ㄱ:바른수) 없으면:바른수:셈씨 := { 없으면 <- ㄱ. }. ((3) 없으면 + 1) 보여주기.", "4"),
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([expected]), "{source}");
        }
    }

    #[test]
    #[ignore = "정하지 않음: v1.8.0도 거부한 섞인 벡터 곱"]
    fn observed_mixed_tuple_scale() {
        let error = v141_texts("((1, 1/2) * 3) 보여주기.").unwrap_err();
        assert!(error.contains("같은"), "{error}");
    }

    #[test]
    fn cleanup_outputs_and_indexed_update_run_once() {
        for (source, expected) in [
            (r#"채비 { 점수:바른수 := 3. 줄 := 차림[1, 2]. }.
(매마디)마다 { 점수 <- 점수 + 1. 작품끝내기. }.
(마무리)할때 { ((점=점수) 글무늬{"점수 {점}"}) 보여주기. }.
"#, "점수 4"),
            (r#"채비 { 점수:바른수 := 3. 줄 := 차림[1, 2]. }.
(매마디)마다 { 점수 <- 점수 + 1. 작품끝내기. }.
(마무리)할때 { (점수 > 3)이면 { "이겼어요" 보여주기. }. }.
"#, "이겼어요"),
            (r#"채비 { 점수:바른수 := 3. 줄 := 차림[1, 2]. }.
(매마디)마다 { 점수 <- 점수 + 1. 작품끝내기. }.
(마무리)할때 { ((줄) 합계) 보여주기. }.
"#, "3"),
            (r#"채비 { 점수:바른수 := 3. 줄 := 차림[1, 2]. }.
(매마디)마다 { 점수 <- 점수 + 1. 작품끝내기. }.
(마무리)할때 { 줄[0] <- 0. 줄 보여주기. }.
"#, "차림[0, 2]"),
        ] {
            let result = crate::runtime_surface::run_summary_from_supported_source_profile(
                source, "cleanup.ddn", Some(3), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(result["output_log_texts"], serde_json::json!([expected]), "{source}");
        }
    }

    #[test]
    fn failed_cleanup_does_not_commit_the_last_madi_or_the_end() {
        let source = r#"채비 { 분모:바른수 := 0. }.
(매마디)마다 {
    분모 <- 분모 + 1. 분모 보여주기.
    (분모 == 2)이면 { 작품끝내기. }.
}.
(마무리)할때 { 9 보여주기. (1 / (분모 - 2)) 보여주기. }."#;
        let make_runner = || DdnRunner::new(
            DdnProgram::from_v25_source(source, "end.ddn").unwrap(), DEFAULT_UPDATE_NAME,
        );
        let mut runner = make_runner();
        let mut world = DetNuri::new();
        let mut input = empty_input();
        input.dt = crate::input_receipt::alpha_host_dt();
        let defaults = HashMap::new();
        let first = runner.run_update_diagnostic(world.world(), &input, &defaults).unwrap();
        assert_eq!(first.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["1"]);
        world.apply_patch(&first.patch, input.tick_id, &mut ddonirang_core::signals::VecSignalSink::default());
        let before = world.world().state_hash();
        let resources = crate::runtime_surface::serialize_world_resources(world.world());
        let committed = runner.work_cost_receipt().counters.committed_madi;

        input.tick_id += 1;
        for _ in 0..2 {
            let error = runner.run_update_diagnostic(world.world(), &input, &defaults)
                .err().expect("마무리의 나눗셈이 실패하면 확정할 출력과 패치가 없어야 한다");
            let diagnostic = crate::runtime_surface::execution_error_diagnostic(error, "end.ddn");
            assert_eq!(diagnostic.message, "0으로 나눌 수 없습니다");
            assert_eq!(runner.work_cost_receipt().counters.committed_madi, committed);
            assert_eq!(world.world().state_hash(), before);
            assert_eq!(crate::runtime_surface::serialize_world_resources(world.world()), resources);
            assert!(!work_ended(world.world()));
        }

        let snapshot = crate::runtime_surface::runtime_state_snapshot(&world, Vec::new(), 1)["resources"].clone();
        let raw = crate::unit_wire::serialize_resource_snapshot_json(&snapshot);
        let parsed = crate::unit_wire::parse_snapshot_json(&raw).unwrap();
        let mut restored = NuriWorld::new();
        let reopened = make_runner();
        // This is a single source, not a sealed project. Use the runner's
        // actual source plan for this in-memory test of the resource snapshot.
        let plan = SavedTupleRestorePlan {
            plan: reopened.tuple_type_plan.as_ref().clone(),
            source_records: Vec::new(),
            ordinary_scalar_only: false,
            allows_work_end: reopened.program.program.origin.has_work_end_request,
        };
        crate::unit_wire::restore_world_resources_with_tuple_plan(&mut restored, &parsed, Some(&plan)).unwrap();
        assert_eq!(restored.state_hash(), before);
        assert!(!work_ended(&restored));
        assert_eq!(reopened.work_cost_receipt().counters.committed_madi, 0);
    }

    #[test]
    fn absence_default_keeps_the_callers_map_for_the_next_statement() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "lookup.ddn", Some(1), Some("v1-core-v25"),
        ).unwrap()["output_log_texts"].clone();
        for (source, expected) in [
            (r#"ㄱ := ("",0) 짝맞춤. ㄴ := ((ㄱ,"") 찾기) 없으면 1. ㄷ := ((ㄱ,"") 찾기) 없으면 1. ㄴ 보여주기. ㄷ 보여주기."#, ["0", "0"]),
            (r#"장부 := ("a",0) 짝맞춤. (((장부,"a") 찾기) 없으면 (1 / 0)) 보여주기. (((장부,"b") 찾기) 없으면 (-1)) 보여주기."#, ["0", "-1"]),
            (r#"장부 := ("a",0) 짝맞춤. (((장부,"b") 찾기) 없으면 1) 보여주기. 장부["a"] 보여주기."#, ["1", "0"]),
            (r#"장부 := ("a",0) 짝맞춤. (((장부,"b") 찾기) 없으면 1) 보여주기. (((장부,"a") 찾기) 없으면 (1 / 0)) 보여주기."#, ["1", "0"]),
        ] {
            assert_eq!(run(source), serde_json::json!(expected), "{source}");
        }
    }

    #[test]
    fn v25_absence_default_is_lazy_and_preserves_present_values() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "candidate.ddn", Some(1), Some("v1-core-v25"),
        );
        use ddonirang_lang::ast::ExprKind;
        let parsed = ddonirang_lang::parse_v25(
            r#"값표 := ("떡", 4) 짝맞춤. 답 := ((값표, "떡") 찾기) 없으면 0."#, "lookup.ddn",
        ).unwrap();
        let Stmt::Definition { value, .. } = &parsed.root_stmts[1] else { panic!("answer"); };
        let ExprKind::FunctionBlock { statements, result } = &value.kind else { panic!("local"); };
        let [Stmt::Definition { name, value, .. }] = statements.stmts.as_slice() else { panic!("one lookup"); };
        assert!(matches!(&value.kind, ExprKind::Call { .. }));
        let ExprKind::Choice { condition, else_value, .. } = &result.kind else { panic!("choice"); };
        assert!(matches!(&condition.kind, ExprKind::Call { func, args } if func == "없는가"
            && matches!(&args[0].expr.kind, ExprKind::Var(key) if key == name)));
        assert!(matches!(&else_value.kind, ExprKind::Var(key) if key == name));
        use ddonirang_lang::normalizer::{NormalizationLevel, Normalizer};
        assert!(ddonirang_lang::parse_v25("없으면 := 3. 없으면 보여주기.", "reserved.ddn").is_err());
        let program = ddonirang_lang::parse_v25("없으면값 := 4. 없으면값 보여주기.", "name.ddn").unwrap();
        let text = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
        ddonirang_lang::parse_v25(&text, "name-again.ddn").unwrap();
        for (source, expected) in [
            ("없으면값 := 4. 없으면값 보여주기.", "4"),
            (r#"값표 := ("떡", 4) 짝맞춤. 답 := ((값표, "떡") 찾기) 없으면 0. 답 보여주기."#, "4"),
            (r#"값표 := ("떡", 4) 짝맞춤. 답 := ((값표, "빵") 찾기) 없으면 0. 답 보여주기."#, "0"),
            (r#"값표 := ("떡", 0) 짝맞춤. (((값표, "떡") 찾기) 없으면 (1 / 0)) 보여주기."#, "0"),
        ] {
            let original = ddonirang_lang::parse_v25(source, "lookup.ddn").unwrap();
            let text = Normalizer::normalize_reparseable_source(&original, NormalizationLevel::N1);
            assert!(!text.contains("없으면#"), "{text}");
            if source.contains(" 찾기) 없으면 ") { assert!(text.contains(" 없으면 "), "{text}"); }
            ddonirang_lang::parse_v25(&text, "normalized.ddn").unwrap();
            let normalized = run(&text).unwrap_or_else(|error| panic!("{text}: {error}"));
            let summary = run(source).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(normalized["output_log_texts"], summary["output_log_texts"], "{text}");
            assert_eq!(summary["output_log_texts"], serde_json::json!([expected]), "{source}");
        }
        for source in [
            r#"값표 := ("떡", 4) 짝맞춤. (((값표, "빵") 찾기) 없으면 (1 / 0)) 보여주기."#,
            r#"값표 := ("떡", 4) 짝맞춤. 답 := ((값표, "떡") 찾기) 없으면."#,

        ] {
            assert!(run(source).is_err(), "{source}");
        }
    }

    #[test]
    fn canonical_text_keeps_a_grouped_comparison() {
        use ddonirang_lang::normalizer::{NormalizationLevel, Normalizer};
        let source = "((5 == 5) == 참) 보여주기. (참 == (5 != 5)) 보여주기. ((1 < 2) != 거짓) 보여주기.";
        let program = ddonirang_lang::parse_v25(source, "견줌.ddn").expect("program");
        let text = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
        assert_eq!(v141_texts(&text).unwrap(), serde_json::json!(["참", "거짓", "참"]), "{text}");
    }

    // 답변 2074: a project's linked source, run as the workbench runs it (as a plain
    // source), and the project run as a whole.
    fn project_two_ways(lib: &str, app: &str) -> (Result<serde_json::Value, String>, Result<(), String>) {
        project_ways("운동", "lib/helper.ddn", "앱", lib, app)
    }

    fn project_json(module: &str, lib_path: &str, start: &str, lib: &str, app: &str) -> String {
        let root = format!("(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"app/main.ddn\",원문=\"app/main.ddn\"),(이름={module},머리=\"{lib_path}\",원문=\"{lib_path}\")], 시작=(모듈=앱,정의={start})) 얽음.\n");
        serde_json::json!({"schema": "ddn.virtual_project_source.v1", "kind": "seamgrim.local_project_tree.v0",
            "root_path": "root.ddn", "entry_path": "app/main.ddn", "files": [
                {"path": "root.ddn", "role": "ddn_source", "utf8_text": root},
                {"path": "app/main.ddn", "role": "ddn_source", "utf8_text": app},
                {"path": lib_path, "role": "ddn_source", "utf8_text": lib}]}).to_string()
    }

    /// The linked source, its path and the start the linker named.
    fn linked(project: &str) -> Result<(String, String, String), String> {
        let linked = crate::local_project::build_project_prepare_link_json(project, "", true, true)
            .map_err(|error| format!("{}: {}", error.code, error.message))?;
        let linked: serde_json::Value = serde_json::from_str(&linked).unwrap();
        let text = |key: &str| linked[key].as_str().unwrap().to_owned();
        Ok((text("linked_execution_source"), text("target_path"), text("target")))
    }

    fn project_ways(module: &str, lib_path: &str, start: &str, lib: &str, app: &str) -> (Result<serde_json::Value, String>, Result<(), String>) {
        let project = project_json(module, lib_path, start, lib, app);
        let whole = crate::local_project::build_project_run_summary_with_supported_profile_json(&project, "", true, true)
            .map(|_| ()).map_err(|error| format!("{}: {}", error.code, error.message));
        (linked(&project).and_then(|(source, path, _)| v141_texts_at(&source, &path)), whole)
    }

    fn linked_texts_with_entry(source: &str, path: &str, entry: &str) -> Result<serde_json::Value, String> {
        crate::runtime_surface::run_summary_from_linked_source_with_project_entry(source, path, Some(1), Some("v1-core-v25"), entry)
            .map(|summary| summary["output_log_texts"].clone())
    }

    // 답변 2085: the engine that runs a linked source is not the one that linked it
    // (the workbench), and another project may have been linked in between. The
    // start handed over with the source decides, not what an engine remembers.
    #[test]
    fn a_linked_source_runs_with_the_start_it_is_handed() {
        let app = "(운동=운동) 쓰임.\n앱:움직씨 := { 운동.속도 보여주기. }.\n";
        let lib = |speed: i64| format!("(속도=속도) 드러냄.\n속도:바른수 := {speed}.\n");
        let (first, path, start) = linked(&project_json("운동", "lib/helper.ddn", "앱", &lib(7), app)).unwrap();
        assert_eq!(start, "앱");
        // Linked and run at once.
        assert!(linked_texts_with_entry(&first, &path, &start).is_ok());
        // Another project linked in between.
        let (second, _, _) = linked(&project_json("운동", "lib/helper.ddn", "앱", &lib(9), app)).unwrap();
        assert!(v141_texts_at(&first, &path).unwrap_err().contains("E_SEED_NAME_UNMADE"));
        assert!(linked_texts_with_entry(&first, &path, &start).is_ok());
        assert!(linked_texts_with_entry(&second, &path, &start).is_ok());
        // An engine that linked nothing.
        crate::branch_names::remember_linked_start("", "", None);
        assert!(v141_texts_at(&first, &path).unwrap_err().contains("E_SEED_NAME_UNMADE"));
        assert!(linked_texts_with_entry(&first, &path, &start).is_ok());
    }

    // No start, or a start the source does not define as a 움직씨, is refused as a
    // single source is. A name nobody makes is refused whatever start is handed.
    #[test]
    fn a_handed_start_lets_nothing_else_through() {
        crate::branch_names::remember_linked_start("", "", None);
        let source = "속도:바른수 := 7.\n셈하기:바른수:셈씨 := { 셈하기 <- 1. }.\n앱:움직씨 := { 속도 보여주기. }.\n";
        assert!(linked_texts_with_entry(source, "app/main.ddn", "앱").is_ok());
        for entry in ["", "없는시작", "셈하기", "속도"] {
            let error = linked_texts_with_entry(source, "app/main.ddn", entry).unwrap_err();
            assert!(error.contains("E_SEED_NAME_UNMADE"), "{entry}: {error}");
        }
        for body in ["속도 보여주기. 모르는것 보여주기.", "모르는것 <- 1. 속도 보여주기."] {
            let source = format!("속도:바른수 := 7.\n앱:움직씨 := {{ {body} }}.\n");
            assert!(linked_texts_with_entry(&source, "app/main.ddn", "앱").is_err(), "{body}");
        }
        let source = "속도:바른수 := 7.\n딴일:움직씨 := { 모르는것 보여주기. }.\n앱:움직씨 := { 속도 보여주기. }.\n";
        assert!(linked_texts_with_entry(source, "app/main.ddn", "앱").is_err());
        // The handed start is gone with the run it came with.
        let error = v141_texts_at("속도:바른수 := 7.\n앱:움직씨 := { 속도 보여주기. }.\n", "app/main.ddn").unwrap_err();
        assert!(error.contains("E_SEED_NAME_UNMADE"), "{error}");
    }

    // The workbench's own "새 작품" physics template, as it is made, and the six
    // cases 집중3 keeps (`없는이름모듬.mjs`): a name that is there runs both ways,
    // a name that is not is refused both ways.
    #[test]
    fn the_new_project_template_and_the_six_name_cases_agree_both_ways() {
        let main = "(힘=힘) 쓰임.\n\n실행:움직씨 := {\n초기속도x:나눔수 := 0.\n초기속도y:나눔수 := 20.\n시간간격:나눔수 := 0.1.\n중력가속도:나눔수 := 힘.중력.\n속도:나눔수 := 초기속도y - 중력가속도 * 시간간격.\n위치:나눔수 := 초기속도x + 속도 * 시간간격.\n위치 보여주기.\n속도 보여주기.\n힘.중력 보여주기.\n}.\n";
        let (linked, whole) = project_ways("힘", "lib/힘.ddn", "실행", "(중력=중력) 드러냄.\n\n중력:나눔수 := 9.8.\n", main);
        assert!(whole.is_ok(), "{whole:?}");
        assert!(linked.is_ok(), "{linked:?}");
        let (uses, shows) = ("(운동=운동) 쓰임.\n", "(속도=속도) 드러냄.\n");
        for (name, runs, app, lib) in [
            ("드러낸 이름", true, format!("{uses}앱:움직씨 := {{ 운동.속도 보여주기. }}.\n"), format!("{shows}속도:바른수 := 7.\n")),
            ("앱의 맨 바깥 이름", true, format!("{uses}제것:바른수 := 3.\n앱:움직씨 := {{ 제것 보여주기. 운동.속도 보여주기. }}.\n"), format!("{shows}속도:바른수 := 7.\n")),
            ("앱이 모르는 이름", false, format!("{uses}앱:움직씨 := {{ 운동.속도 보여주기. 모르는것 보여주기. }}.\n"), format!("{shows}속도:바른수 := 7.\n")),
            ("다른 파일의 숨은 이름을 그냥 읽음", false, format!("{uses}앱:움직씨 := {{ 운동.속도 보여주기. 숨은것 보여주기. }}.\n"), format!("{shows}속도:바른수 := 7.\n숨은것:바른수 := 5.\n")),
            ("부르지 않는 움직씨 안", false, format!("{uses}딴일:움직씨 := {{ 모르는것 보여주기. }}.\n앱:움직씨 := {{ 운동.속도 보여주기. }}.\n"), format!("{shows}속도:바른수 := 7.\n")),
            ("없는 이름에 <-", false, format!("{uses}앱:움직씨 := {{ 모르는것 <- 1. 운동.속도 보여주기. }}.\n"), format!("{shows}속도:바른수 := 7.\n")),
        ] {
            let (linked, whole) = project_two_ways(&lib, &app);
            assert_eq!(whole.is_ok(), runs, "{name}: 묶음째 {whole:?}");
            assert_eq!(linked.is_ok(), runs, "{name}: 이은 원문 {linked:?}");
        }
    }

    fn v141_texts_at(source: &str, path: &str) -> Result<serde_json::Value, String> {
        crate::runtime_surface::run_summary_from_supported_source_profile(source, path, Some(1), Some("v1-core-v25"))
            .map(|summary| summary["output_log_texts"].clone()).map_err(|error| error.to_string())
    }

    // A module's outermost `:=` is a name its seeds read, whichever way the linked source is run.
    #[test]
    fn a_linked_source_run_plainly_reads_a_module_root_name() {
        let lib = "(속도=속도) 드러냄.\n속도:바른수 := 7.\n";
        let (linked, whole) = project_two_ways(lib, "(운동=운동) 쓰임.\n앱:움직씨 := { 운동.속도 보여주기. }.\n");
        assert!(whole.is_ok(), "{whole:?}");
        assert!(linked.is_ok(), "{linked:?}");
        // The module's own seed reads it too.
        let lib = "(빠름=빠름) 드러냄.\n속도:바른수 := 7.\n() 빠름:바른수:셈씨 := { 빠름 <- 속도 * 2. }.\n";
        let (linked, whole) = project_two_ways(lib, "(운동=운동) 쓰임.\n앱:움직씨 := { (() 운동.빠름) 보여주기. }.\n");
        assert_eq!(linked.is_ok(), whole.is_ok(), "{linked:?} {whole:?}");
    }

    // Nothing else is let through: a name nobody makes is refused both ways, and a
    // single source is read as before even after a project was linked.
    #[test]
    fn a_linked_source_run_plainly_still_refuses_an_unmade_name() {
        let lib = "(속도=속도) 드러냄.\n속도:바른수 := 7.\n";
        for app in [
            "(운동=운동) 쓰임.\n앱:움직씨 := { 운동.속도 보여주기. 없는것 보여주기. }.\n",
            "(운동=운동) 쓰임.\n돕기:움직씨 := { 새것 <- 1. }.\n앱:움직씨 := { () 돕기. 운동.속도 보여주기. }.\n",
            "(운동=운동) 쓰임.\n돕기:움직씨 := { 없는것 보여주기. }.\n앱:움직씨 := { () 돕기. 운동.속도 보여주기. }.\n",
        ] {
            let (linked, whole) = project_two_ways(lib, app);
            assert!(whole.is_err(), "{app}: {whole:?}");
            assert!(linked.is_err(), "{app}: {linked:?}");
        }
        let _ = project_two_ways(lib, "(운동=운동) 쓰임.\n앱:움직씨 := { 운동.속도 보여주기. }.\n");
        let error = v141_texts("속도:바른수 := 7.\n앱:움직씨 := { 속도 보여주기. }.\n() 앱.").unwrap_err();
        assert!(error.contains("E_SEED_NAME_UNMADE"), "{error}");
    }

    // 새 것 69: `먼저 (조건) 아니면 물림.` is the braced promise with a new spelling.
    #[test]
    fn a_first_promise_runs_as_the_braced_promise_does() {
        let around = |promise: &str, water: i64| format!(
            "채비 {{ 통:바른수 := 0. }}.\n(물:바른수) 붓기:움직씨 := {{ {promise} 통 <- 통 + 물. }}.\n(매마디)마다 {{ (물={water}) 붓기. 통 보여주기. }}.");
        for water in [3, 0, -2] {
            let new = v141_texts(&around("먼저 (물 > 0) 아니면 물림.", water));
            let old = v141_texts(&around("{ 물 > 0 }인것 바탕으로(물림) 아니면 { }.", water));
            assert_eq!(new, old, "{water}");
            // A kept promise lets the work go on; a broken one stops the run.
            assert_eq!(new.is_ok(), water > 0, "{new:?}");
        }
        assert_eq!(v141_texts(&around("먼저 (물 > 0) 아니면 물림.", 3)).unwrap(), serde_json::json!(["3"]));
        let error = v141_texts(&around("먼저 (물 > 0) 아니면 물림.", 0)).unwrap_err();
        assert!(error.contains("E_ROOT_PROGRAM_ABORTED"), "{error}");
    }

    // RD-042: `아니면 알림.` is the braced promise with `(알림)`: the work goes on.
    #[test]
    fn a_first_promise_that_only_tells_runs_as_the_braced_one_does() {
        use ddonirang_lang::normalizer::{NormalizationLevel, Normalizer};
        let around = |promise: &str, water: i64| format!(
            "채비 {{ 통:바른수 := 0. }}.\n(물:바른수) 붓기:움직씨 := {{ {promise} 통 <- 통 + 물. }}.\n(매마디)마다 {{ (물={water}) 붓기. 통 보여주기. }}.");
        for water in [3, 0, -2] {
            let source = around("먼저 (물 > 0) 아니면 알림.", water);
            let new = v141_texts(&source);
            assert_eq!(new, v141_texts(&around("{ 물 > 0 }인것 바탕으로(알림) 아니면 { }.", water)), "{water}");
            assert_eq!(new.unwrap(), serde_json::json!([water.to_string()]));
            let program = ddonirang_lang::parse_v25(&source, "알림.ddn").expect("program");
            let text = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
            assert!(text.contains("먼저 (물 > 0) 아니면 알림."), "{text}");
            assert_eq!(v141_texts(&text).unwrap(), serde_json::json!([water.to_string()]), "{text}");
        }
    }

    // What a condition may not do is said by its own name.
    #[test]
    fn a_condition_that_shows_or_draws_is_refused_by_name() {
        let around = |body: &str| format!("채비 {{ 통:바른수 := 0. }}.\n(매마디)마다 {{ {body} 통 보여주기. }}.");
        for (body, code) in [
            ("먼저 ((1) 보여주기) 아니면 물림.", "E_CONDITION_SHOW"),
            ("((통 > 0) 보여주기)이면 { 통 <- 1. }.", "E_CONDITION_SHOW"),
            ("먼저 (((1, 6) 무작위정수) > 0) 아니면 물림.", "E_CONDITION_RANDOM"),
            ("(((1, 6) 무작위정수) > 0)이면 { 통 <- 1. }.", "E_CONDITION_RANDOM"),
            ("{ ((1, 6) 무작위정수) > 0 }인것 바탕으로(물림) 아니면 { }.", "}인것 안에서는 무작위"),
        ] {
            let error = v141_texts(&around(body)).unwrap_err();
            assert!(error.contains(code), "{body}: {error}");
        }
    }

    #[test]
    fn a_first_promise_is_read_inside_a_loop_and_a_branch() {
        let source = "채비 { 합:바른수 := 0. }.\n(매마디)마다 { (번) (1)..=(3)에 대해 { (번 > 0)이면 { 먼저 (번 < 9) 아니면 물림. 합 <- 합 + 번. }. }. 합 보여주기. }.";
        assert!(v141_texts(source).unwrap_err().contains("약속은 셈씨·움직씨·매마디의 맨 앞"));
        let valid = "채비 { 합:바른수 := 0. }.\n(매마디)마다 { 먼저 (합 < 9) 아니면 물림. (번) (1)..=(3)에 대해 { (번 > 0)이면 { 합 <- 합 + 번. }. }. 합 보여주기. }.";
        assert_eq!(v141_texts(valid).unwrap(), serde_json::json!(["6"]));
    }

    #[test]
    fn a_first_promise_takes_only_the_decided_ending() {
        for tail in ["{ 통 <- 0. }", "멈춤", "물림 맞으면 { }", "알림 { 통 <- 0. }"] {
            let source = format!("채비 {{ 통:바른수 := 0. }}.\n(매마디)마다 {{ 먼저 (통 >= 0) 아니면 {tail}. 통 보여주기. }}.");
            let error = v141_texts(&source).unwrap_err();
            assert!(error.contains("E_PROMISE_FIRST_SURFACE") || error.contains("물림의 이유에는 글이나 고름의 갈래") || error.contains("물림의 이유 뒤에는 로"), "{tail}: {error}");
        }
        // Without `아니면` right after the parenthesis, `먼저` is an ordinary name.
        assert_eq!(v141_texts("먼저 := 2. (먼저 + 1) 보여주기.").unwrap(), serde_json::json!(["3"]));
        for condition in ["", "통 <- 1"] {
            let source = format!("채비 {{ 통:바른수 := 0. }}.\n(매마디)마다 {{ 먼저 ({condition}) 아니면 물림. }}.");
            assert!(v141_texts(&source).is_err(), "{condition}");
        }
    }

    // The condition of a promise only looks: a call that reaches an 움직씨 is refused before the run.
    #[test]
    fn a_first_promise_condition_does_not_act() {
        let head = "채비 { 통:바른수 := 0. }.\n() 채움:바른수:움직씨 := { 통 <- 통 + 1. 채움 <- 통. }.\n() 거쳐:바른수:움직씨 := { 거쳐 <- () 채움. }.\n";
        for call in ["() 채움", "() 거쳐"] {
            let source = format!("{head}(매마디)마다 {{ 먼저 (({call}) > 0) 아니면 물림. 통 보여주기. }}.");
            let error = v141_texts(&source).unwrap_err();
            assert!(error.contains("E_CONDITION_ACTION_CALL"), "{call}: {error}");
        }
    }

    // Nor does it draw a random number through a 셈씨. A value drawn before it may be looked at.
    #[test]
    fn a_promise_condition_does_not_draw_through_a_seed() {
        let head = "채비 { 통:바른수 := 0. }.\n() 뽑기:바른수:셈씨 := { 뽑기 <- (1, 6) 무작위정수. }.\n() 거쳐뽑기:바른수:셈씨 := { 거쳐뽑기 <- (() 뽑기) + 1. }.\n";
        for promise in ["먼저 ((() 뽑기) > 0) 아니면 물림.", "먼저 ((() 거쳐뽑기) > 0) 아니면 물림.", "{ (() 뽑기) > 0 }인것 바탕으로(물림) 아니면 { }."] {
            let error = v141_texts(&format!("{head}(매마디)마다 {{ {promise} 통 보여주기. }}.")).unwrap_err();
            assert!(error.contains("E_PROMISE_CONDITION_RANDOM"), "{promise}: {error}");
        }
        for body in ["먼저 (통 == 0) 아니면 물림. 뽑은 := () 뽑기. (뽑은 > 0)이면 { 통 보여주기. }.", "((() 뽑기) > 0)이면 { 통 보여주기. }."] {
            assert_eq!(v141_texts(&format!("{head}(매마디)마다 {{ {body} }}.")).unwrap(), serde_json::json!(["0"]), "{body}");
        }
    }

    #[test]
    fn canonical_text_keeps_a_first_promise() {
        use ddonirang_lang::normalizer::{NormalizationLevel, Normalizer};
        let source = "채비 { 통:바른수 := 0. }.\n(물:바른수) 붓기:움직씨 := { 먼저 (물 > 0 그리고 통 < 9) 아니면 물림. 통 <- 통 + 물. }.\n(매마디)마다 { (물=3) 붓기. { 통 > 0 }인것 바탕으로(물림) 아니면 { }. 통 보여주기. }.";
        let program = ddonirang_lang::parse_v25(source, "먼저.ddn").expect("program");
        let text = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
        assert!(text.contains("먼저 (물 > 0 그리고 통 < 9) 아니면 물림."), "{text}");
        assert!(text.contains("바탕으로"), "{text}");
        assert_eq!(v141_texts(&text).unwrap(), v141_texts(source).unwrap(), "{text}");
        let again = ddonirang_lang::parse_v25(&text, "먼저.ddn").expect("program");
        assert_eq!(Normalizer::normalize_reparseable_source(&again, NormalizationLevel::N1), text);
    }

    /// A bell that says so and counts each time it hears that the door opened.
    const BELL: &str = "채비 { 울림:바른수 := 0. 불:바른수 := 0. }.\n문열림:알림씨 := { 없음. }.\n켜라:알림씨 := { 없음. }.\n종:임자 := { (받은:문열림) 울리기:움직씨 {문열림을 받으면} := { \"딩동\" 보여주기. 울림 <- 울림 + 1. }. }.\n등:임자 := { (받은:켜라) 켜기:움직씨 {켜라를 받으면} := { \"불\" 보여주기. 불 <- 불 + 1. }. }.\n";

    fn bell_says(rest: &str, madis: u32) -> Result<String, String> {
        crate::runtime_surface::run_summary_from_supported_source_profile(
            &format!("{BELL}{rest}"), "bell.ddn", Some(madis), Some("v1-core-v25"),
        ).map(|summary| summary["output_log_texts"].as_array().unwrap().iter()
            .map(|text| text.as_str().unwrap()).collect::<Vec<_>>().join(" ")).map_err(|error| error.to_string())
    }

    #[test]
    fn a_message_is_received_when_the_hook_that_sent_it_has_ended() {
        for (rest, madis, said) in [
            ("(매마디)마다 { (문)의 (() 문열림) ~> 종. (문)의 (() 문열림) ~> 종. 울림 보여주기. }.\n(매마디)마다 { 울림 보여주기. }.", 2, "0 딩동 딩동 2 2 딩동 딩동 4"),
            // The 움직씨 that sends is not the end: the hook around it is.
            ("() 열기:움직씨 := { (문)의 (() 문열림) ~> 종. \"열림\" 보여주기. }.\n(매마디)마다 { () 열기. \"뒤\" 보여주기. }.", 1, "열림 뒤 딩동"),
            ("(시작)할때 { (문)의 (() 문열림) ~> 종. \"시작\" 보여주기. }.\n(매마디)마다 { 울림 보여주기. }.", 2, "시작 딩동 1 1"),
            // A line outside the hooks reads what the hook above it led to.
            ("(매마디)마다 { (문)의 (() 문열림) ~> 종. }.\n울림 보여주기.", 2, "딩동 1 딩동 2"),
            ("() 열기:움직씨 := { (문)의 (() 문열림) ~> 종. }.\n() 열기.\n울림 보여주기.", 1, "딩동 1"),
            // Hooks that share a sample are one turn. The second looks at the next madi.
            ("(매마디)마다 { (문)의 (() 문열림) ~> 종. }.\n(울림 >= 1)이 될때 { (문)의 (() 문열림) ~> 종. 울림 보여주기. }.\n(울림 >= 2)이 될때 { \"둘\" 보여주기. }.", 2, "딩동 1 딩동 딩동 둘"),
        ] {
            assert_eq!(bell_says(rest, madis).unwrap(), said, "{rest}");
        }
    }

    #[test]
    fn a_reply_waits_behind_the_messages_sent_before_it() {
        let source = "채비 { 수 := 0. }.\n하나:알림씨 := { 없음. }.\n둘:알림씨 := { 없음. }.\n종:임자 := { (받은:하나) 울리기:움직씨 {하나를 받으면} := { (종)의 (() 둘) ~> 등. \"종\" 보여주기. }. }.\n등:임자 := { (받은:둘) 켜기:움직씨 {둘을 받으면} := { \"불\" 보여주기. }. }.\n(매마디)마다 { (문)의 (() 하나) ~> 종. (문)의 (() 하나) ~> 종. \"뒤\" 보여주기. }.";
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["뒤", "종", "종", "불", "불"]));
    }

    #[test]
    fn work_that_was_taken_back_sent_nothing() {
        let ring = "() 열기:움직씨 := { 마치면 (1 > 2) 아니면 물림. (문)의 (() 문열림) ~> 종. }.\n";
        for (rest, madis, said) in [
            ("(매마디)마다 { () 열기 안되면 { \"못\" 보여주기. }. 울림 보여주기. }.", 2, "못 0 못 0"),
            // What was sent before the failed call still arrives, and so does what follows.
            ("() 켜줘:움직씨 := { (문)의 (() 켜라) ~> 등. }.\n(매마디)마다 { () 켜줘. () 열기 안되면 { () 켜줘. }. () 켜줘. }.\n(매마디)마다 { 불 보여주기. 울림 보여주기. }.", 1, "불 불 불 3 0"),
        ] {
            assert_eq!(bell_says(&format!("{ring}{rest}"), madis).unwrap(), said, "{rest}");
        }
        // The same inside a reaction, where messages wait in its outbox.
        let inside = "채비 { 불 := 0. }.\n하나:알림씨 := { 없음. }.\n둘:알림씨 := { 없음. }.\n() 부르기:움직씨 := { 마치면 (1 > 2) 아니면 물림. (종)의 (() 둘) ~> 등. }.\n등:임자 := { (받은:둘) 켜기:움직씨 {둘을 받으면} := { 불 <- 불 + 1. }. }.\n종:임자 := { (받은:하나) 울리기:움직씨 {하나를 받으면} := { (종)의 (() 둘) ~> 등. () 부르기 안되면 { \"못\" 보여주기. }. }. }.\n(매마디)마다 { (문)의 (() 하나) ~> 종. }.\n불 보여주기.";
        assert_eq!(v141_texts(inside).unwrap(), serde_json::json!(["못", "1"]));
    }

    #[test]
    fn the_sender_cannot_catch_what_fails_at_the_receiver() {
        let source = |receive: &str| format!("채비 {{ 통:바른수 := 5. }}.\n(몇:바른수) 물소식:알림씨 := {{ 없음. }}.\n(몇:바른수) 붓기:움직씨 := {{ 마치면 (통 <= 10) 아니면 물림. 통 <- 통 + 몇. }}.\n그릇:임자 := {{ (받은:물소식) 담기:움직씨 {{물소식을 받으면}} := {{ {receive} }}. }}.\n() 보내기:움직씨 := {{ (비)의 ((몇=9) 물소식) ~> 그릇. }}.\n(매마디)마다 {{ () 보내기 안되면 {{ \"못\" 보여주기. }}. \"뒤\" 보여주기. }}.\n통 보여주기.");
        let stopped = v141_texts(&source("(받은.몇) 붓기.")).unwrap_err();
        assert!(stopped.contains("E_REACTION_ABORTED") && stopped.contains("`그릇`") && stopped.contains("`물소식`"), "{stopped}");
        let caught = v141_texts(&source("(받은.몇) 붓기 안되면 { \"넘침\" 보여주기. }.")).unwrap();
        assert_eq!(caught, serde_json::json!(["뒤", "넘침", "5"]));
        // An explicit start says the same, with the reason, and not that it gave up itself.
        let started = |receive: &str| {
            let plain = source(receive);
            let (before, hook) = plain.split_once("(매마디)마다").unwrap();
            let hook = hook.strip_suffix("\n통 보여주기.").unwrap();
            let program = DdnProgram::from_v25_source(&format!("{before}() 장사:움직씨 := {{ (매마디)마다{hook} }}."), "start.ddn").unwrap();
            DdnRunner::new(program, "장사").with_named_entry_after_definitions()
                .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new())
        };
        let stopped = started("(받은.몇) 붓기.").err().expect("the receiver gave up").to_string();
        assert!(stopped.contains("E_REACTION_ABORTED") && stopped.contains("`그릇`") && stopped.contains("물린 까닭"), "{stopped}");
        assert!(!stopped.contains("E_ROOT_PROGRAM_ABORTED"), "{stopped}");
        let shown = started("(받은.몇) 붓기 안되면 { \"넘침\" 보여주기. }.").unwrap();
        assert_eq!(shown.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["뒤", "넘침"]);
    }

    #[test]
    fn endless_replies_stop_the_madi_and_long_ones_do_not() {
        let relay = |each: &str, first: u32| format!("채비 {{ 수:바른수 := 0. }}.\n(몇:바른수) 짝:알림씨 := {{ 없음. }}.\n가람:임자 := {{ (받은:짝) 치기:움직씨 {{짝을 받으면}} := {{ 수 <- 수 + 1. (받은.몇 > 1)이면 {{ {each} }}. }}. }}.\n(매마디)마다 {{ (심판)의 ((몇={first}) 짝) ~> 가람. }}.\n수 보여주기.");
        let one = "(가람)의 ((몇=받은.몇 - 1) 짝) ~> 가람.";
        assert_eq!(v141_texts(&relay(one, 1_000)).unwrap(), serde_json::json!(["1000"]));
        let deep = v141_texts(&relay(one, 1_001)).unwrap_err();
        assert!(deep.contains("E_REACTION_LIMIT") && deep.contains("1000번") && deep.contains("`가람`"), "{deep}");
        // Two replies each time: 2^12 - 1 messages end, 2^14 - 1 are too many.
        let two = format!("{one} {one}");
        assert_eq!(v141_texts(&relay(&two, 12)).unwrap(), serde_json::json!(["4095"]));
        let many = v141_texts(&relay(&two, 14)).unwrap_err();
        assert!(many.contains("E_REACTION_LIMIT") && many.contains("10000개"), "{many}");
        // Both of these would have ended, so the words must not say otherwise.
        assert!(!many.contains("끝나지") && !deep.contains("끝나지"), "{many} {deep}");
    }

    #[test]
    fn a_run_cut_into_slices_receives_the_same_messages() {
        let source = format!("{BELL}() 여러번:움직씨 := {{ (번) 1..=6에 대해 {{ (문)의 (() 문열림) ~> 종. }}. }}.
(매마디)마다 {{ () 여러번. 울림 보여주기. }}.
(매마디)마다 {{ (번) 1..=20에 대해 {{ 불 <- 불 + 울림. }}. 불 보여주기. }}.");
        let program = DdnProgram::from_v25_source(&source, "sliced-bell.ddn").unwrap();
        let (world, input, defaults) = (NuriWorld::new(), empty_input(), HashMap::new());
        let whole = DdnRunner::new(program.clone(), DEFAULT_UPDATE_NAME).run_update(&world, &input, &defaults).unwrap();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 30, ..StandardResourceLimitsV1::CANDIDATE };
        let mut sliced = DdnRunner::new(program, DEFAULT_UPDATE_NAME).with_standard_resource_limits(limits);
        let resumed = sliced.run_update(&world, &input, &defaults).unwrap();
        assert!(sliced.ordinary_slice_budget.as_ref().unwrap().renewals() > 1);
        assert_eq!(whole.display_outputs, resumed.display_outputs);
        assert_eq!(whole.work_cost.counters, resumed.work_cost.counters);
        assert_eq!(format!("{:?}", whole.patch.ops), format!("{:?}", resumed.patch.ops));
        assert_eq!(whole.display_outputs.last().unwrap().text, "120");
    }

    #[test]
    fn the_hooks_of_an_explicit_start_are_turns_too() {
        let source = format!("{BELL}() 장사:움직씨 := {{ (문)의 (() 문열림) ~> 종. \"앞\" 보여주기. (매마디)마다 {{ 울림 보여주기. (문)의 (() 문열림) ~> 종. }}. 울림 보여주기. (문)의 (() 문열림) ~> 종. \"끝\" 보여주기. }}.");
        let program = DdnProgram::from_v25_source(&source, "start.ddn").unwrap();
        let output = DdnRunner::new(program, "장사").with_named_entry_after_definitions()
            .run_update(&NuriWorld::new(), &empty_input(), &HashMap::new()).unwrap();
        let said = output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>().join(" ");
        assert_eq!(said, "앞 딩동 1 딩동 2 끝 딩동");
        assert_eq!(output.resources["울림"], make_integer_value(&BigInt::from(3)));
    }

    #[test]
    fn reactions_to_one_signal_keep_every_shown_line_in_each_tick() {
        const HEAD: &str = "(값:바른수) 첫알림:알림씨 := { 없음. }. 관제탑:임자 := { (받은:첫알림) 나반응:움직씨 {첫알림을 받으면} := { \"같음\" 보여주기. }. (받은:첫알림) 가반응:움직씨 {첫알림을 받으면} := { \"같음\" 보여주기. }. }. ";
        // 그 마디의 첫 줄이 반응 안에서 나와도 앞 마디의 줄이 섞이지 않는다.
        for (lead, rows) in [("\"시작\" 보여주기. ", vec!["시작", "같음", "같음"]), ("", vec!["같음", "같음"])] {
            let source = format!("{HEAD}매마디:움직씨 := {{ {lead}(철수)의 ((값=7) 첫알림) ~> 관제탑. }}.");
            let shown = crate::runtime_surface::run_summary_from_supported_source_profile(
                &source, "reactions.ddn", Some(3), Some("v1-core-v25"),
            ).unwrap_or_else(|error| panic!("{source}\n{error}"))["output_log_texts"].clone();
            assert_eq!(shown, serde_json::json!(rows.repeat(3)), "{source}");
        }
    }

    #[test]
    fn attached_units_and_arithmetic_have_distinct_boundaries() {
        let pre = "g := 10@m/s^2. s := 2@s. 시간 := 2@s. ";
        let show = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "unit-operators.ddn", Some(1), Some("v1-core-v25"),
        ).map(|summary| {
            let mut texts = summary["output_display"]["texts"].clone();
            if let Some(rows) = summary["human_output_display"]["rows"].as_array() {
                for row in rows {
                    let index = row["line_no"].as_u64().unwrap() as usize - 1;
                    texts[index] = row["text"].clone();
                }
            }
            texts
        }).map_err(|e| e.to_string());
        for (expr, answer) in [
            ("2@kg * g", "20@N"), ("2@(kg*g)", "0.002@kg^2"),
            ("5@(kg*m/s^2)", "5@N"), ("10@m / s", "5@m/s"),
            ("10@m/s", "10@m/s"), ("3@m * 2@s", "6@(m*s)"),
            ("6@(m*s)", "6@(m*s)"), ("6@(m*s) * 3", "18@(m*s)"),
            ("6@m / 2@s", "3@m/s"), ("2@kg * 3@m/s^2", "6@N"),
            ("(6@m/s)*3", "18@m/s"), ("(6@m/s)/2", "3@m/s"),
            ("5@m+3@m", "8@m"), ("10@m　/　2", "5@m"),
            ("2@1/s", "2@1/s"), ("3 / 1@s", "3@1/s"),
            ("8@(kg*m^2/(s^2*K*mol))", "8@(kg*m^2/(s^2*K*mol))"),
        ] {
            let source = format!("{pre}({expr}) 보여주기.");
            let result = show(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert_eq!(result, serde_json::json!([answer]), "{source}");
            let canon = ddonirang_lang::parse_v25_and_normalize(
                &source, "unit-operators.ddn", ddonirang_lang::NormalizationLevel::N1).unwrap();
            assert_eq!(show(&canon).unwrap(), result, "{canon}");
        }
        for (expr, expected) in [
            ("(1/3)@(kg*m)", "(1 / 3)@(kg*m)"),
            ("(-1/3)@m", "(-(1) / 3)@m"),
            ("(1+2)@m", "(1 + 2)@m"),
            ("(2^3)@m", "(2 ^ 3)@m"),
            ("(1/3)@m/s", "(1 / 3)@m/s"),
            ("(1/3)@m^2", "(1 / 3)@m^2"),
            ("(1/3)@m * 2@s", "(1 / 3)@m * 2@s"),
            ("(1+2)@m * 3", "(1 + 2)@m * 3"),
            ("((1/3)@m) / 2", "(1 / 3)@m / 2"),
            ("(2@m + 3@m) / 2", "(2@m + 3@m) / 2"),
            ("2@m / 3", "2@m / 3"),
            ("2@m * 3@s", "2@m * 3@s"),
            ("값@m", "값@m"),
        ] {
            let source = format!("값 := 2. ({expr}) 보여주기.");
            let original = show(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
            let canon = crate::runtime_surface::canonicalize_shared_source_with_supported_profile(
                &source, Some("v1-core-v25")).unwrap().ddn;
            assert!(canon.contains(expected), "{expr}: {canon}");
            assert_eq!(show(&canon).unwrap(), original, "{source}: {canon}");
            let again = crate::runtime_surface::canonicalize_shared_source_with_supported_profile(
                &canon, Some("v1-core-v25")).unwrap().ddn;
            assert_eq!(again, canon, "{source}");
        }
        for expr in ["6@m/s", "1@cm/(s*s)", "6@m^3/(kg*s^2)", "차림[2@m, 3@m]",
            "(6@(m*s))", "차림[6@(m*s), 1@(m*s)]", "(1/3)@(kg*m)", "(2@(kg*m)) 셈수로",
            "2@m *\n3", "2@m\n* 3", "2@m // 메모\n* 3", "2@m-1@m", "2@m -1@m",
            "2@m+ 1@m", "3*2@m", "3 *2@m", "6@(m*s)"] {
            let source = format!("{pre}({expr}) 보여주기.");
            let original = show(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
            let canon = ddonirang_lang::parse_v25_and_normalize(
                &source, "unit-operators.ddn", ddonirang_lang::NormalizationLevel::N1).unwrap();
            assert_eq!(show(&canon).unwrap(), original, "{source}");
        }
        for source in ["10@m/s 보여주기.", "6@(m*s) 보여주기.",
            "길이 := 2@m. (길이 *3) 보여주기. (길이/3) 보여주기.",
            "ㄱ := 2. (ㄱ@(kg*m)) 보여주기.",
            "힘:나눔수@kg*m/s^2 := 5@N. 힘 보여주기.",
            "힘:나눔수@(kg*m/s^2) := 5@N. 힘 보여주기."] {
            assert!(show(source).is_ok(), "{source}");
        }
        for (expr, corrected) in [
            ("2@kg*g", "2@kg * g"), ("5@kg*m/s^2", "5@(kg*m/s^2)"),
            ("10@m /s", "10@m / s"), ("10@m/ s", "10@m / s"),
            ("2@kg *g", "2@kg * g"), ("2@kg* g", "2@kg * g"),
            ("10@m /2", "10@m / 2"), ("10@m/2", "10@m / 2"),
            ("10@m/시간", "10@m / 시간"), ("6@m/s*3", "6@m/s * 3"),
            ("6@m/s/2", "6@m/s / 2"), ("6@(m*s)*3", "6@(m*s) * 3"),
            ("6@(kg*m)/s^2", "6@(kg*m/s^2)"), ("2@m*3", "2@m * 3"),
            ("2@kg*3@m", "2@kg * 3@m"), ("10@m*-2", "10@m * -2"),
            ("2@m*(1 + 2)", "2@m * (1 + 2)"),
            ("10@m/(2@s)", "10@m / (2@s)"), ("10@m/(2)", "10@m / (2)"),
            ("10@m/2@s", "10@m / 2@s"), ("(1/3)@kg*3", "(1/3)@kg * 3"),
        ] {
            let error = show(&format!("{pre}({expr}) 보여주기.")).unwrap_err();
            assert!(error.contains("양쪽을 띄우세요") && error.contains(corrected), "{expr}: {error}");
            if expr == "2@kg*g" { assert!(error.contains("2@(kg*g)")); }
        }
        let error = show("(2@kg*g) 보여주기.").unwrap_err();
        assert!(error.contains("2@kg * g") && error.contains("2@(kg*g)"));
        assert!(show("(10@m / s) 보여주기.").unwrap_err().contains("s"));
        assert!(show("ㄱ := 2. (ㄱ@m*3) 보여주기.").unwrap_err().contains("ㄱ@m * 3"));
    }

    #[test]
    fn unit_presentation_does_not_change_saved_output_text() {
        // Fixed Windows bundle 13, 6e38ae65. The human spelling alone
        // may change: the committed rows and their state hash must match.
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(
            "(1@m / 2) 보여주기. 0.5@m 보여주기. (3@m * 2@s) 보여주기. ((2@kg * 1@m) 셈수로) 보여주기.",
            "unit-display.ddn", Some(1), Some("v1-core-v25"),
        ).unwrap();
        let stored = ["1/2@m", "1/2@m", "6@m*s", "2.0@kg*m"];
        assert_eq!(summary["output_display"]["texts"], serde_json::json!(stored));
        assert_eq!(summary["output_log_texts"], serde_json::json!(stored));
        let rows = summary["engine_state"]["resources"]["value_json"]["output_log"].as_array().unwrap();
        assert_eq!(rows.len(), stored.len());
        for (i, (row, text)) in rows.iter().zip(stored).enumerate() {
            assert_eq!(row["kind"], "output");
            assert_eq!(row["tick"].as_f64(), Some(0.0));
            assert_eq!(row["line_no"].as_f64(), Some((i + 1) as f64));
            assert_eq!(row["text"], text);
        }
        assert_eq!(summary["state_hash"],
            "blake3:dc2143fca6dda43341c18762d8e58c70e861eec258a3a8d3c68c5ed9adf1ae6d");
        let human = &summary["human_output_display"]["rows"];
        assert_eq!(human[0]["text"], "(1/2)@m");
        assert_eq!(human[1]["text"], "0.5@m");
        assert_eq!(human[2]["text"], "6@(m*s)");
        assert_eq!(human[3]["text"], "≈2@(kg*m)");
    }

    #[test]
    fn unit_power_distinguishes_attached_dimensions_and_spaced_powers() {
        for (source, expected) in [
            ("2@m^2 보여주기.", "2@m^2"),
            ("2@m ^ 2 보여주기.", "4@m^2"),
            ("(2@m)^2 보여주기.", "4@m^2"),
            ("길이 := 2@m. (길이 ^ 3) 보여주기.", "8@m^3"),
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([expected]), "{source}");
        }
        for source in ["(2@m ^ 2.0) 보여주기.", "(2@m ^ (1 / 2)) 보여주기."] {
            assert!(v141_texts(source).is_err(), "{source}");
        }
        // The scalar power has its own baseline, independent of unit cancellation.
        let scalar = "(2 ^ 2) 보여주기.";
        assert_eq!(v141_texts(scalar).unwrap(), serde_json::json!(["4/1"]));
        assert_eq!(v141_human_texts(scalar).unwrap(), serde_json::json!(["4"]));
        let source = "(2@m/m ^ 2) 보여주기. (2@m/m ^ 3) 보여주기.";
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["4/1", "8/1"]));
        assert_eq!(v141_human_texts(source).unwrap(), serde_json::json!(["4", "8"]));
    }

    #[test]
    fn unit_types_are_read_after_the_number_type() {
        const TWICE: &str = "(ㅁ:나눔수@kg) 겹:나눔수@kg:셈씨 := { 겹 <- ㅁ * 2. }. ";
        for (source, shown) in [
            (format!("{TWICE}((ㅁ=2@kg) 겹) 보여주기."), "4@kg"),
            (format!("{TWICE}((ㅁ=2.5@kg) 겹) 보여주기."), "5@kg"),
            (format!("{TWICE}((ㅁ=2000@g) 겹) 보여주기."), "4@kg"),
            ("속도:나눔수@m/s := 3@m/s. 속도 보여주기.".into(), "3@m/s"),
            ("힘:나눔수@kg*m/s^2 := (3@kg) * (2@m/s^2). 힘 보여주기.".into(), "6@N"),
            ("사과:바른수@kg := 2000@g. 사과 보여주기.".into(), "2@kg"),
            ("사과:바른수@g := 0.5@kg. (사과 * 2) 보여주기.".into(), "1@kg"),
            ("힘:나눔수@N := (3@kg) * (2@m/s^2). 힘 보여주기.".into(), "6@N"),
            ("넓이:나눔수@m^2 := (3@m) * (2@m). 넓이 보여주기.".into(), "6@m^2"),
            ("상수:나눔수@m^3/(kg*s^2) := (3@m) * (1@m) * (1@m) / (1@kg) / (1@s) / (1@s). (상수 * (2@kg) / (1@m) / (1@m)) 보여주기.".into(), "6@m/s^2"),
            ("거리:나눔수@km := 3@m. 거리 보여주기.".into(), "3@m"),
            ("무게:셈수@kg := (2@kg) 셈수로. 무게 보여주기.".into(), "2.0@kg"),
            ("변:정확수@m := ((2@m) * (1@m)) 제곱근. 변 보여주기.".into(), "(√(2))@m"),
            ("길이들:(나눔수@m)차림 := 차림[1@m, 2@m]. (길이들[1]) 보여주기.".into(), "2@m"),
            ("채비 { 거리:나눔수@m := 3@m. }. 거리 <- 거리 + 1@m. 거리 보여주기.".into(), "4@m"),
        ] {
            assert_eq!(v141_texts(&source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!([shown]), "{source}");
        }
    }

    #[test]
    fn unit_types_refuse_other_units_and_the_retired_form() {
        for (source, message) in [
            ("거리:나눔수@m := 3@s. 거리 보여주기.", "나눔수@m"),
            ("거리:나눔수@m := 3. 거리 보여주기.", "나눔수@m"),
            ("속도:나눔수@m/s := 3@m/s^2. 속도 보여주기.", "나눔수@m/s"),
            ("거리:나눔수@m := (3@m) 셈수로. 거리 보여주기.", "나눔수@m"),
            ("무게:셈수@kg := 2@kg. 무게 보여주기.", "8셈수@kg"),
            ("사과:바른수@kg := 2.5@kg. 사과 보여주기.", "바른수@kg"),
            ("사과:바른수@kg := 500@g. 사과 보여주기.", "바른수@kg"),
            ("사과:(kg)바른수 := 2@kg. 사과 보여주기.", "`바른수@kg`처럼"),
            ("거리:나눔수 := 3@m. 거리 보여주기.", "나눔수"),
            ("(ㅁ:나눔수@kg) 겹:나눔수@kg:셈씨 := { 겹 <- ㅁ * 2. }. ((ㅁ=2@s) 겹) 보여주기.", "나눔수@kg"),
            ("(ㅁ:나눔수@kg) 겹:나눔수@m:셈씨 := { 겹 <- ㅁ * 2. }. ((ㅁ=2@kg) 겹) 보여주기.", "나눔수@m"),
            ("거리:(m)수 := 3@m. 거리 보여주기.", "`나눔수@m`처럼"),
            ("거리:(m)나눔수 := 3@m. 거리 보여주기.", "`나눔수@m`처럼"),
            ("거리:(m)정확수 := 3@m. 거리 보여주기.", "`정확수@m`처럼"),
            ("거리:(m)셈수 := 3@m. 거리 보여주기.", "`셈수@m`처럼"),
            ("(ㅁ:(kg)수) 겹:(kg)수:셈씨 := { 겹 <- ㅁ * 2. }. 3 보여주기.", "`나눔수@kg`처럼"),
            ("값:나눔수@원 := 3. 값 보여주기.", "E_UNIT_UNKNOWN"),
            ("값:나눔수@m^3/kg*s^2 := 3. 값 보여주기.", "E_UNIT_DENOMINATOR"),
            ("값:나눔수@ := 3. 값 보여주기.", "`나눔수@kg`"),
            ("이름:글@kg := \"가\". 이름 보여주기.", "E_TYPE_UNIT_KIND"),
        ] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains(message), "{source}\n{error}");
        }
    }

    #[test]
    fn only_the_used_result_of_a_value_block_requires_a_value() {
        const POUR: &str = "채비 { 물:바른수 := 5. }. (얼마:바른수) 붓기:움직씨 := { 물 <- 물 + 얼마. }. ";
        for line in [
            "{ (2) 붓기. }한것 보여주기.",
            "답 := { (2) 붓기. }한것. 답 보여주기.",
            "물 <- { (2) 붓기. }한것.",
            "물 <- ((물 > 3)이면 ({ (2) 붓기. }한것) 아니면 7).",
            "물 <- ((물 > 3)이면 7 아니면 { (2) 붓기. }한것).",
            "() 하기:바른수:움직씨 := { 하기 <- ((물 > 3)이면 7 아니면 { (2) 붓기. }한것). }. (() 하기) 보여주기.",
            "차림[{ (2) 붓기. }한것] 보여주기.",
            "{ { (2) 붓기. }한것. }한것 보여주기.",
            "{ (물 > 3)이면 { (2) 붓기. } 아니면 { (3) 붓기. }. }한것 보여주기.",
            "{ ((물 > 3)이면 (2) 붓기 아니면 (3) 붓기). }한것 보여주기.",
        ] {
            let source = format!("{POUR}{line}");
            let error = v141_texts(&source).expect_err(&source);
            assert!(error.contains("E_MOVEMENT_NO_RESULT") && error.contains("`붓기`"), "{source}
{error}");
        }
        for line in [
            "{ (2) 붓기. }한것. 물 보여주기.",
            "((물 > 3)이면 ({ (2) 붓기. }한것) 아니면 (3) 붓기). 물 보여주기.",
            "물 <- ((물 > 3)이면 7 아니면 8). 물 보여주기.",
            "{ { (2) 붓기. }한것. }한것. 물 보여주기.",
            "{ (2) 붓기. 없음. }한것. 물 보여주기.",
            "{ (2) 붓기. 물. }한것 보여주기.",
            "{ { (2) 붓기. }한것. 물. }한것 보여주기.",
            "{ (물 > 3)이면 { (2) 붓기. } 아니면 { (3) 붓기. }. }한것. 물 보여주기.",
            "() 하기:바른수:움직씨 := { (2) 붓기. 하기 <- 물. }. { () 하기. }한것 보여주기.",
        ] {
            let source = format!("{POUR}{line}");
            assert_eq!(v141_texts(&source).unwrap_or_else(|error| panic!("{source}
{error}")),
                serde_json::json!(["7"]), "{source}");
        }
        let disjoint = "(ㄱ:글) 절댓값:움직씨 := { ㄱ 보여주기. }. { (-3) 절댓값. }한것 보여주기.";
        assert_eq!(v141_texts(disjoint).unwrap(), serde_json::json!(["3"]));
    }

    #[test]
    fn a_movement_without_a_result_is_refused_where_a_value_is_needed() {
        const POUR: &str = "채비 { 물:바른수 := 5. }. (얼마:바른수) 붓기:움직씨 := { 물 <- 물 + 얼마. }. ";
        for line in [
            "((2) 붓기) 보여주기.", "(2) 붓기 보여주기.", "(차림[(2) 붓기]) 보여주기.", "ㅁ := (칸: (2) 붓기). ㅁ 보여주기.",
            "ㅅ := 차림[1]. ㅅ <- (ㅅ, (2) 붓기) 추가. ㅅ 보여주기.", "(((2) 붓기) 글로) 보여주기.",
            "((물 > 3)이면 (2) 붓기 아니면 (3) 붓기) 보여주기.", "답 := ((물 > 3)이면 (2) 붓기 아니면 (3) 붓기). 답 보여주기.",
            "(답:((2) 붓기)) 내보임.", "(ㄱ) 차림[(2) 붓기]에 대해 { ㄱ 보여주기. }.",
        ] {
            let source = format!("{POUR}{line}");
            let error = v141_texts(&source).expect_err(&source);
            assert!(error.contains("E_MOVEMENT_NO_RESULT") && error.contains("`붓기`"), "{source}\n{error}");
        }
        for (line, shown) in [
            ("(2) 붓기. 물 보여주기.", "7"), ("((2) 붓기). 물 보여주기.", "7"),
            // 값을 쓰지 않는 고르기는 부르기만 하는 줄이다.
            ("((물 > 3)이면 (2) 붓기 아니면 (3) 붓기). 물 보여주기.", "7"),
            ("((물 > 3)이면 ((물 > 4)이면 (1) 붓기 아니면 (2) 붓기) 아니면 (3) 붓기). 물 보여주기.", "6"),
            ("(2) 붓기 안되면 { \"못\" 보여주기. }. 물 보여주기.", "7"),
            ("() 하기:움직씨 := { (2) 붓기. }. () 하기. 물 보여주기.", "7"),
            ("() 하기:바른수:움직씨 := { (2) 붓기. 하기 <- 물. }. (() 하기) 보여주기.", "7"),
        ] {
            let source = format!("{POUR}{line}");
            assert_eq!(v141_texts(&source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!([shown]), "{source}");
        }
        // 이름이 같아도 넣은 값으로 가른다. 기본 셈씨가 불리면 두고, 만든 움직씨가 불리면 막는다.
        for line in ["답 := (3) 절댓값. 답 보여주기.", "((3) 절댓값) 보여주기.", "(차림[(3) 절댓값]) 보여주기."] {
            let source = format!("(ㄱ:바른수) 절댓값:움직씨 := {{ ㄱ 보여주기. }}. {line}");
            assert!(v141_texts(&source).expect_err(&source).contains("E_MOVEMENT_NO_RESULT"), "{source}");
        }
        for source in ["(ㄱ:글) 절댓값:움직씨 := { ㄱ 보여주기. }. ((-3) 절댓값) 보여주기.",
            "(ㄱ:글) 절댓값:움직씨 := { ㄱ 보여주기. }. 답 := (-3) 절댓값. 답 보여주기."] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}")), serde_json::json!(["3"]), "{source}");
        }
        // 답을 내는 정의가 하나라도 있으면 어느 것이 불릴지 여기서 정하지 않는다.
        let source = "(ㄱ:바른수) 넣기:움직씨 := { ㄱ 보여주기. }. (ㄱ:글) 넣기:바른수:움직씨 := { 넣기 <- 3. }. ((\"가\") 넣기) 보여주기.";
        assert_eq!(v141_texts(source).unwrap(), serde_json::json!(["3"]));
    }

    #[test]
    fn first_approximate_value_and_mixed_operands_keep_distinct_advice() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "candidate.ddn", Some(1), Some("v1-core-v25"),
        );
        for (id, owner, source) in [
            ("설명서_58", None, r#"(((2) 셈수로) + 1/2) 보여주기."#),
            ("설명서_61", Some("길이"), r#"길이 := 3.
길이 <- (0.5) 셈수로.
길이 보여주기."#),
            ("T0385", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:(셈수값 + (3/2))) 내보임.
(셈수값 + (3/2)) 보여주기.
"#),
            ("T0386", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:(셈수값 - (3/2))) 내보임.
(셈수값 - (3/2)) 보여주기.
"#),
            ("T0387", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:(셈수값 * (3/2))) 내보임.
(셈수값 * (3/2)) 보여주기.
"#),
            ("T0388", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:(셈수값 / (3/2))) 내보임.
(셈수값 / (3/2)) 보여주기.
"#),
            ("T0397", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (셈수값 + (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0400", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (셈수값 - (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0403", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (셈수값 * (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0406", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (셈수값 / (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0517", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 + 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0520", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 - 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0523", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 * 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0526", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 / 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0541", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 + (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0544", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 - (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0547", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 * (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0550", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (2 / (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0625", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:((3/2) + 셈수값)) 내보임.
((3/2) + 셈수값) 보여주기.
"#),
            ("T0626", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:((3/2) - 셈수값)) 내보임.
((3/2) - 셈수값) 보여주기.
"#),
            ("T0627", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:((3/2) * 셈수값)) 내보임.
((3/2) * 셈수값) 보여주기.
"#),
            ("T0628", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
(답:((3/2) / 셈수값)) 내보임.
((3/2) / 셈수값) 보여주기.
"#),
            ("T0637", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) + 셈수값).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0640", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) - 셈수값).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0643", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) * 셈수값).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0646", None, r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) / 셈수값).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0661", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) + 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0664", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) - 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0667", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) * 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0670", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) / 2).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0685", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) + (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0688", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) - (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0691", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) * (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0694", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := ((3/2) / (3/2)).
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0876", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := 2.
(답:결과) 내보임.
결과 보여주기.
"#),
            ("T0879", Some("결과"), r#"정수값:바른수 := 2.
분수값:나눔수 := 3/2.
셈수값:셈수 := ((3/2) 셈수로).
결과:셈수 := (3/2).
(답:결과) 내보임.
결과 보여주기.
"#),
        ] {
            let error = run(source).unwrap_err();
            assert!(error.contains("E_TYPE_MISMATCH"), "{id}: {error}");
            if let Some(name) = owner {
                assert!(error.contains("이름의 처음 값부터") && error.contains(name), "{id}: {error}");
            } else {
                assert!(error.contains("셈수로 계산할 때는 함께 쓰는 수도 셈수로 바꾸세요. 예: ((5/3) 셈수로)."),
                    "{id}: {error}");
            }
        }
    }

    #[test]
    fn approximate_assignment_guides_the_initial_value_even_with_explicit_conversion() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "initial-value.ddn", Some(1), Some("v1-core-v25"),
        );
        for source in [
            "물 := 3. 물 <- (3) 셈수로. 물 보여주기.",
            "물 := 3. 물 <- (3 셈수로). 물 보여주기.",
        ] {
            let error = run(source).unwrap_err();
            assert!(error.contains("처음 값부터") && error.contains("물 := (3) 셈수로."), "{error}");
        }
        let result = run("물 := (3) 셈수로. 물 보여주기.").unwrap();
        assert_eq!(result["output_log_texts"], serde_json::json!(["≈3"]));
    }

    #[test]
    fn exact_input_guidance_shows_how_to_write_the_approximate_value() {
        for source in ["((0.5) 탄젠트) 보여주기.", "((1/2) asin) 보여주기.", "((0.5) acos) 보여주기.",
            "ㅁ := 0.5. ((ㅁ) atan) 보여주기."] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains("셈수가 필요합니다. `(((0.5) 셈수로) "), "{source}\n{error}");
        }
        let error = v141_texts("((0.5, 1) atan2) 보여주기.").expect_err("atan2");
        assert!(error.contains("`((((0.5) 셈수로), ((2) 셈수로)) 방향각)`"), "{error}");
        let error = v141_texts("(\"가\") atan 보여주기.").expect_err("text");
        assert!(!error.contains("셈수로"), "{error}");
        for (source, shown) in [
            ("(((0.5) 셈수로) 아크탄젠트) 보여주기.", "0.4636476090008061"),
            ("((((0.5) 셈수로), ((2) 셈수로)) 방향각) 보여주기.", "0.24497866312686414"),
        ] {
            assert_eq!(v141_texts(source).unwrap(), serde_json::json!([shown]), "{source}");
        }
        for (source, shown) in [("((1) atan) 보여주기.", "0.785398"), ("((1, 2) atan2) 보여주기.", "0.46364")] {
            let texts = v141_texts(source).unwrap();
            assert!(texts[0].as_str().is_some_and(|text| text.starts_with(shown)), "{source} {texts}");
        }
    }

    #[test]
    fn sine_and_cosine_do_not_turn_a_fraction_into_an_approximate_value() {
        for source in ["((1/2)의 사인) 보여주기.", "((1/2 + 1/3) 코사인) 보여주기.", "((수=1/2) sin) 보여주기.",
            "ㄱ := 1/2. ((ㄱ)의 사인) 보여주기.", "ㄱ := 1/2. ((ㄱ * 2)의 코사인) 보여주기."] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains("E_TYPE_MISMATCH") && error.contains("셈수가 필요합니다. ") && !error.contains("원문 노드"), "{source}\n{error}");
        }
        for (source, advised) in [("((1/2)의 사인) 보여주기.", "`(((1/2) 셈수로) 사인)`"),
            ("ㄱ := 1/2. ((ㄱ)의 코사인) 보여주기.", "`((ㄱ 셈수로) 코사인)`"),
            ("ㄱ := 1/2. ((ㄱ * 2)의 코사인) 보여주기.", "`(((ㄱ * 2) 셈수로) 코사인)`"),
            ("ㄱ := 1/2. (((ㄱ) * (2)) 사인) 보여주기.", "`((((ㄱ) * (2)) 셈수로) 사인)`"),
            ("((0.5) 사인) 보여주기.", "`(((0.5) 셈수로) 사인)`")] {
            let error = v141_texts(source).expect_err(source);
            assert!(error.contains(advised), "{source}\n{error}");
            let head = source.strip_suffix(" 보여주기.").unwrap().rsplit_once(". ").map_or(String::new(), |(head, _)| format!("{head}. "));
            v141_texts(&format!("{head}{} 보여주기.", advised.trim_matches('`'))).unwrap_or_else(|error| panic!("{advised}\n{error}"));
        }
        // A swinging work needs the change in both places, and the refusal names both.
        let swing = |height: &str, time: &str| v141_texts(&format!(
            "때 := 0. 높이 := {height}. 때 <- 때 + 0.1. 높이 <- ({time}) 사인. 높이 보여주기."));
        for height in ["0", "(0) 사인"] {
            let error = swing(height, "때").expect_err(height);
            assert!(error.contains("`((때 셈수로) 사인)`") && error.contains("`높이 := (0) 셈수로.`"), "{height}\n{error}");
        }
        let texts = swing("(0) 셈수로", "(때 셈수로)").unwrap();
        assert!(texts[0].as_str().is_some_and(|text| text.starts_with("0.0998334166468281")), "{texts}");
        for (source, shown) in [
            ("(((1/2) 셈수로)의 사인) 보여주기.", "0.479425538604203"),
            ("ㄱ := ((1/2) 셈수로). ((ㄱ)의 사인) 보여주기.", "0.479425538604203"),
            ("(1의 사인) 보여주기.", "0.84147098"),
            ("(((4) 제곱근)의 사인) 보여주기.", "0.90929742"),
        ] {
            let texts = v141_texts(source).unwrap_or_else(|error| panic!("{source}\n{error}"));
            assert!(texts[0].as_str().is_some_and(|text| text.starts_with(shown)), "{source} {texts}");
        }
    }

    #[test]
    fn exact_input_guidance_offers_a_unit_type_that_can_hold_the_value() {
        let error = v141_texts("사과:바른수@kg := 500@g. 사과 보여주기.").expect_err("half");
        assert!(error.contains("`나눔수@kg`") && error.contains("`바른수@g`"), "{error}");
        let error = v141_texts("길이:바른수@m := 2.5@m. 길이 보여주기.").expect_err("m");
        assert!(error.contains("`나눔수@m`") && !error.contains("바른수@g"), "{error}");
        let error = v141_texts("사과:바른수@kg := 3@m. 사과 보여주기.").expect_err("other dimension");
        assert!(!error.contains("나눔수@kg"), "{error}");
    }

    #[test]
    fn unit_types_are_read_in_japanese_source() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "単位.ddn", Some(1), Some("v1-core-v25-ja-base-r1"),
        ).map(|summary| summary["output_log_texts"].clone()).map_err(|error| error.to_string());
        assert_eq!(run("#!日本語\n速さ:有理数@m/s := 3@m/s. 速さ 表示.").unwrap(), serde_json::json!(["3@m/s"]));
        let error = run("#!日本語\n重さ:(kg)数 := 3@kg. 重さ 表示.").expect_err("retired form");
        assert!(error.contains("`有理数@kg`"), "{error}");
    }

    #[test]
    fn unit_types_keep_their_text_and_saved_identity() {
        use ddonirang_lang::{normalizer::{NormalizationLevel, Normalizer}, runtime::record_type_identity, TypeRef};
        let source = "속도:나눔수@m^3/(kg*s^2) := (3@m) * (1@m) * (1@m) / (1@kg) / (1@s) / (1@s).\n";
        let program = ddonirang_lang::parse_v25(source, "단위.ddn").expect("program");
        let text = Normalizer::normalize_reparseable_source(&program, NormalizationLevel::N1);
        assert!(text.contains("나눔수@m^3/(kg*s^2)"), "{text}");
        let identity = |kind: TypeRef| record_type_identity(&kind, &Default::default()).expect("identity");
        let old = TypeRef::Applied { name: "수".into(), args: vec![TypeRef::Named("kg".into())] };
        assert_eq!(identity(TypeRef::Named("나눔수@kg".into())), identity(old));
        assert_eq!(identity(TypeRef::Named("나눔수@g".into())), identity(TypeRef::Named("나눔수@kg".into())));
    }

    #[test]
    fn v141_text_of_an_integral_ratio_has_no_denominator() {
        assert_eq!(v141_texts("((144 / 2) 글로) 보여주기. ((-6 / 3) 글로) 보여주기. ((1/3) 글로) 보여주기. \"6/1\" 보여주기.").unwrap(),
            serde_json::json!(["72", "-2", "1/3", "6/1"]));
    }

    #[test]
    fn v141_labels_without_a_registered_name_are_rejected() {
        for source in [
            r#"((끝="c", 글="abc") 끝나나) 보여주기."#,
            "((dt=3, 속도=2, 위치=0) 물리1d.위치갱신) 보여주기.",
            "((값=4) 제곱근) 보여주기.",
            "((엉뚱=2) 표준시간.고정마디) 보여주기.",
            "((번호=2) 표준시간.상대마디) 보여주기.",
            "((엉뚱=참) 아님) 보여주기.",
            "((엉뚱=참) 아니다) 보여주기.",
            "((엉뚱=3) 셈수) 보여주기.",
            "((엉뚱=3) 있는가) 보여주기.",
        ] {
            assert!(v141_texts(source).expect_err(source).contains("E_CALL_PIN_UNKNOWN"), "{source}");
        }
        assert_eq!(v141_texts("((값=거짓) 아님) 보여주기. ((번호=2) 표준시간.고정마디) 보여주기. ((3) 있는가) 보여주기.").unwrap(),
            serde_json::json!(["참", "<보개시간값:고정마디:2>", "참"]));
        assert_eq!(v141_texts(r#"(("abc", "c") 끝나나) 보여주기. ((수=4) 제곱) 보여주기. ((조각="b", 글="abc") 포함하나) 보여주기. ((x=2)인 (#ascii) 수식{x + 3} 풀기) 보여주기."#).unwrap(),
            serde_json::json!(["참", "16", "참", "5"]));
    }

    #[test]
    fn rounding_a_quantity_asks_for_the_unit_instead_of_using_metres() {
        for source in [
            "(14.6@cm) 반올림 보여주기.", "(499@g) 반올림 보여주기.", "(14.6@cm) 바닥 보여주기.",
            "(14.6@cm) 천장 보여주기.", "(14.6@m) 반올림 보여주기.", "(수=14.678@cm, 소수아래=2) 반올림 보여주기.",
        ] {
            assert!(v141_texts(source).expect_err(source).contains("E_ROUND_UNIT"), "{source}");
        }
        // The named way uses a unit of the same dimension.
        for (source, unit) in [("(14.6@cm) 반올림 보여주기.", "1@cm"), ("(499@g) 바닥 보여주기.", "1@g"), ("(1234.5@KRW) 천장 보여주기.", "1@KRW")] {
            assert!(v141_texts(source).expect_err(source).contains(unit), "{source}");
        }
        for (source, shown) in [
            ("길이 := 14.6@cm. ((길이 / 1@cm) 반올림 * 1@cm) 보여주기.", "3/20@m"),
            ("길이 := 14.6@cm. ((길이 / 1@cm) 바닥 * 1@cm) 보여주기.", "7/50@m"),
            ("((14.6@cm) / (1@cm)) 천장 보여주기.", "15"),
            ("(14.6) 반올림 보여주기.", "15"),
            ("값 := 1234.5@KRW. ((값 / 1@KRW) 반올림 * 1@KRW) 보여주기.", "1235@KRW"),
        ] {
            assert_eq!(v141_texts(source).expect(source), serde_json::json!([shown]), "{source}");
        }
    }

    #[test]
    fn an_exact_number_receives_an_integer_literal_of_any_size() {
        let double = "(값:정확수) 두배:정확수:셈씨 := { 두배 <- 값 * 2. }.\n";
        for (source, shown) in [
            ("ㄱ:정확수 := 2147483647. ㄱ 보여주기.".to_string(), "2147483647"),
            ("ㄱ:정확수 := 2147483648. ㄱ 보여주기.".to_string(), "2147483648"),
            ("ㄱ:정확수 := 28382112863442260015610972286/5. ㄱ 보여주기.".to_string(), "28382112863442260015610972286/5"),
            ("ㄱ:정확수 := (0 - 2147483648). ㄱ 보여주기.".to_string(), "-2147483648"),
            (format!("{double}((값=2147483648) 두배) 보여주기."), "4294967296"),
            (format!("{double}((값=2147483648 + 1) 두배) 보여주기."), "4294967298"),
            ("ㄱ:정확수 := √2. ㄱ <- 2147483648. ㄱ 보여주기.".to_string(), "2147483648"),
            ("ㄱ := 2147483648. ㄱ 보여주기.".to_string(), "2147483648"),
        ] {
            assert_eq!(v141_texts(&source).expect(&source), serde_json::json!([shown]), "{source}");
        }
    }

    #[test]
    fn v141_a_fraction_beside_an_integer_stays_exact() {
        for (source, shown) in [
            ("고른 := 차림[3, 5]. 고른 <- (고른, 4) 추가. ((고른[0] + 1/3) == 10/3) 보여주기.", "참"),
            ("고른 := 차림[3, 5]. 고른 <- (고른, 4) 추가. ((1/2 + 고른[0]) == 7/2) 보여주기.", "참"),
            ("고른 := 차림[3, 5]. 고른 <- (고른, 4) 추가. (고른[0] + 1) 보여주기.", "4"),
            ("고른 := 차림[3, 5]. 고른 <- (고른, 4) 추가. (차림[1, 2, 3, 4, 5][고른[0] + (2/2) 바른수로]) 보여주기.", "5"),
        ] {
            assert_eq!(v141_texts(source).expect(source), serde_json::json!([shown]), "{source}");
        }
        // 수체계 v25.169.0, RD-083: `2/2`는 나누어떨어져도 나눔수라 차례 번호가 되지 못한다.
        let whole = "고른 := 차림[3, 5]. 고른 <- (고른, 4) 추가. (차림[1, 2, 3, 4, 5][고른[0] + 2/2]) 보여주기.";
        assert!(v141_texts(whole).unwrap_err().contains("E_TYPE_MISMATCH"), "{whole}");
    }

    /// 등록하지 않은 작품: 뿌리와 모듬 파일로 (상태 지문, 임시 정체를 받았는가)를 낸다.
    fn unregistered_project_run(modules: &[(&str, &str)], ticks: usize) -> Result<(String, bool), String> {
        use crate::authored_project::{ProjectArtifact, SourceSnapshot, SourceFile};
        let rows = modules.iter().map(|(name, _)| format!("(이름={name}, 머리=\"{name}.ddn\", 원문=\"{name}.ddn\")")).collect::<Vec<_>>().join(", ");
        let mut files = vec![SourceFile { path: "뿌리.ddn".into(), text: format!("(글판=\"v25\", 모듬=차림[{rows}], 시작=(모듈=앱, 정의=앱일)) 얽음.\n") }];
        files.extend(modules.iter().map(|(name, text)| SourceFile { path: format!("{name}.ddn"), text: format!("{text}\n") }));
        let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("뿌리.ddn".into()), entry_path: "앱.ddn".into(), files,
        }, String::new())?.save()?;
        let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(artifact.as_bytes())?;
        let mut program = DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(), ParseMode::Strict, AgeTarget::Age3)?;
        program.bind_registered_project_context(&owned)?;
        program.prepare_temporary_source_execution()?;
        program.prepare_temporary_source_execution()?;
        let temporary = program.has_temporary_registration();
        let mut runner = DdnRunner::new(program, owned.sources().entry_declaration().name());
        runner.configure_project_entry(owned.sources().entry_declaration().name())?;
        let mut world = DetNuri::new();
        for tick in 0..ticks {
            let output = runner.run_update(world.world(), &empty_input(), &HashMap::new()).map_err(|error| format!("{error:?}"))?;
            world.apply_patch(&output.patch, tick as u64, &mut ddonirang_core::signals::VecSignalSink::default());
        }
        Ok((world.world().state_hash().to_hex(), temporary))
    }

    #[test]
    fn v16_saved_project_knows_a_sum_from_a_later_file() {
        use crate::authored_project::{ProjectArtifact, SourceFile, SourceSnapshot};
        let run = |files: &[(&str, &str)]| -> Result<String, String> {
            let listed = files.iter().map(|(path, _)| format!("\"{path}\"")).collect::<Vec<_>>().join(", ");
            let mut sources = vec![SourceFile { path: "뿌리.ddn".into(), text: format!("(글판=\"v25\", 모듬=차림[(이름=앱, 머리=\"앱.ddn\", 원문=차림[{listed}])], 시작=(모듈=앱, 정의=앱일)) 얽음.\n") }];
            sources.extend(files.iter().map(|(path, text)| SourceFile { path: (*path).into(), text: format!("{text}\n") }));
            let artifact = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
                root_path: Some("뿌리.ddn".into()), entry_path: "앱.ddn".into(), files: sources,
            }, String::new())?.save()?;
            let owned = crate::project_revision_envelope_supply::admit_fresh_authored_project(artifact.as_bytes())?;
            let mut program = DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(), ParseMode::Strict, AgeTarget::Age3)?;
            program.bind_registered_project_context(&owned)?;
            program.prepare_temporary_source_execution()?;
            let mut runner = DdnRunner::new(program, owned.sources().entry_declaration().name());
            runner.configure_project_entry(owned.sources().entry_declaration().name())?;
            let output = runner.run_update(DetNuri::new().world(), &empty_input(), &HashMap::new()).map_err(|error| format!("{error:?}"))?;
            Ok(format!("{:?}", output.patch))
        };
        let work = "채비 { 답 := 0. }.\n앱일:움직씨 := { 할일 := 일감.$사기(값=3). 할일에 따라 { 일감.$사기(값)이면 { 답 <- 값. }. 일감.$쉬기이면 { 답 <- 9. }. }. }.";
        let sum = "일감:고름씨 := { $사기(값:바른수). $쉬기. }.";
        let together = run(&[("앱.ddn", &format!("{sum}\n{work}"))]).unwrap();
        assert_eq!(run(&[("앱.ddn", &format!("{work}\n{sum}"))]).unwrap(), together);
        assert_eq!(run(&[("앱.ddn", work), ("하.ddn", sum)]).unwrap(), together);
        assert_eq!(run(&[("앱.ddn", &format!("{V16_STUDENT}\n{work}")), ("하.ddn", sum)]).unwrap(), together);
    }

    const V16_STUDENT: &str = "학생:이름씨 := { 번호:바른수. }.";

    #[test]
    fn v16_unregistered_project_nominal_atom_and_two_modules_run_with_source_identity() {
        let one = format!("{V16_STUDENT}\n채비 {{ 미리 := (번호=3)인 학생. }}.\n앱일:움직씨 := {{ 번 := 미리.번호. 번 보여주기. }}.");
        let provider = format!("(발급=발급) 드러냄.\n{V16_STUDENT}\n(수:바른수) 발급:학생:셈씨 := {{ 발급 <- (번호=수)인 학생. }}.");
        for modules in [
            vec![("앱", one.as_str())],
            vec![("앱", "앱일:움직씨 := { 이름표 := #철수. (이름표 == #철수) 보여주기. }.")],
            vec![("앱", "(ㄱ=딴) 쓰임.\n앱일:움직씨 := { 미리 := (수=3) ㄱ.발급. 미리.번호 보여주기. }."), ("딴", provider.as_str())],
        ] {
            let first = unregistered_project_run(&modules, 2).expect(modules[0].1);
            // 새로 만든 작품은 작품 번호가 달라도 같은 원문이면 같은 정체와 상태다.
            let second = unregistered_project_run(&modules, 2).unwrap();
            assert!(first.1, "{}", modules[0].1);
            assert_eq!(first, second, "{}", modules[0].1);
        }
    }

    #[test]
    fn v16_unregistered_project_without_registered_value_keeps_saveable_execution() {
        let declared = format!("{V16_STUDENT}\n앱일:움직씨 := {{ 3 보여주기. }}.");
        let other = format!("(셋=셋) 드러냄.\n{V16_STUDENT}\n() 셋:바른수:셈씨 := {{ 셋 <- 3. }}.");
        for modules in [
            vec![("앱", declared.as_str())],
            vec![("앱", "일감:고름씨 := { $사기. $팔기. }.\n앱일:움직씨 := { 지금 := 일감.$사기. 지금에 따라 { 일감.$사기이면 { 1 보여주기. }. 일감.$팔기이면 { 2 보여주기. }. }. }.")],
            vec![("앱", "(ㄱ=딴) 쓰임.\n앱일:움직씨 := { () ㄱ.셋 보여주기. }."), ("딴", other.as_str())],
        ] {
            assert!(!unregistered_project_run(&modules, 1).expect(modules[0].1).1, "{}", modules[0].1);
        }
    }

    #[test]
    fn v25_restored_nominal_value_keeps_its_overload_owner() {
        use super::paused_view::PausedViewSource;
        use super::value_bridge::save_paused_runtime_value;
        let source = "물건:이름씨 := { 값:바른수. }. 과일:이름씨 := { 값:바른수. }. (ㄱ:물건) 셈:바른수:셈씨 := { 셈 <- ㄱ.값 + 10. }. (ㄱ:과일) 셈:바른수:셈씨 := { 셈 <- ㄱ.값 + 20. }. ((값=3)인 물건) 보여주기. ((값=3)인 과일) 보여주기.";
        let mut program = DdnProgram::from_v25_source(source, "nominal.ddn").unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let owner = PausedViewSource { program: Some(&program), ordinary: false, assets: None, subject: None };
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let constructors = program.program.root_stmts.iter().filter_map(|stmt| match stmt {
            Stmt::Show { expr, .. } => Some(expr), _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(constructors.len(), 2);
        for (expr, name) in constructors.into_iter().zip(["물건", "과일"]) {
            let value = context.eval_expr(&mut ValueBindings::default(), expr).unwrap();
            let saved = save_paused_runtime_value(&value).unwrap();
            let restored = owner.restore(&saved).unwrap();
            assert_eq!(value, restored);
            assert!(PausedViewSource::default().restore(&saved).is_err());
            let chosen = context.resolve_ordinary_callable_overload("셈", &[restored]).unwrap().unwrap();
            assert_eq!(chosen.params[0].type_ref, TypeRef::Named(name.into()));
        }
    }

    #[test]
    fn v25_distinct_nominal_pins_select_their_source_owner() {
        let definitions = "물건:이름씨 := { 값:바른수. }. 과일:이름씨 := { 값:바른수. }.";
        let goods = "(ㄱ:물건) 셈:바른수:셈씨 := { 셈 <- ㄱ.값 + 10. }.";
        let fruit = "(ㄱ:과일) 셈:바른수:셈씨 := { 셈 <- ㄱ.값 + 20. }.";
        let calls = "상자 := (값=3)인 물건. 감 := (값=3)인 과일. ((상자) 셈) 보여주기. ((감) 셈) 보여주기.";
        for body in [format!("{goods} {fruit}"), format!("{fruit} {goods}")] {
            let source = format!("{definitions} {body} {calls}");
            let program = ddonirang_lang::parse_v25(&source, "nominal.ddn").unwrap();
            let rows = ddonirang_lang::validate_ordinary_callable_admission(&program).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].reason, "DISJOINT_NOMINAL_PARAMETER");
            assert_eq!(v141_texts(&source).unwrap(), serde_json::json!(["13", "23"]));
            let wrong = format!("{source} ((3) 셈) 보여주기.");
            assert!(v141_texts(&wrong).is_err());
        }
        for other in [
            goods.to_string(), fruit.replace("과일", "모르는씨"),
            fruit.replace("ㄱ:과일", "다른핀:과일").replace("ㄱ.값", "다른핀.값"),
            fruit.replace("과일", "값"),
        ] {
            let source = format!("{definitions} {goods} {other}");
            assert!(ddonirang_lang::parse_v25(&source, "ambiguous.ddn").is_err(), "{source}");
        }
        let structural = "물건:묶음씨 := {}. 과일:묶음씨 := {}.";
        let source = format!("{structural} {goods} {fruit}");
        assert!(ddonirang_lang::parse_v25(&source, "structural.ddn").is_err());
    }

    #[test]
    fn v16_same_spelling_nominals_of_two_modules_stay_distinct() {
        let user = format!("(ㄱ=딴) 쓰임.\n{V16_STUDENT}\n앱일:움직씨 := {{ 미리 := (번호=3)인 학생. ((받은=미리) ㄱ.번호재기) 보여주기. }}.");
        let other = format!("(번호재기=번호재기) 드러냄.\n{V16_STUDENT}\n(받은:학생) 번호재기:바른수:셈씨 := {{ 번호재기 <- 받은.번호. }}.");
        let error = unregistered_project_run(&[("앱", user.as_str()), ("딴", other.as_str())], 1).unwrap_err();
        assert!(error.contains("E_CHECK_TYPE_MISMATCH"), "{error}");
    }

    // RD-085: a function argument takes the bare name of an authored 셈씨.
    #[test]
    fn v16_builtin_takes_a_named_function_by_its_bare_name() {
        let head = "(수량:바른수) 고름:바른수:셈씨 := { 고름 <- 수량 * 3. }.\n\
            (수량:바른수) 큰가:참거짓:셈씨 := { 큰가 <- 수량 > 2. }.\n\
            (앞:바른수, 뒤:바른수) 더함:바른수:셈씨 := { 더함 <- 앞 + 뒤. }.\n";
        for (call, held) in [
            ("(차림[4, 2, 5], 고름) 바꾸기", "(차림[4, 2, 5], 셈법) 바꾸기"),
            ("(차림[4, 2, 5], 고름) 변환", "(차림[4, 2, 5], 셈법) 변환"),
            ("(차림[4, 2, 5], 고름) 정렬", "(차림[4, 2, 5], 셈법) 정렬"),
            ("(함수=고름, 차림=차림[4, 2, 5]) 바꾸기", "(차림[4, 2, 5], 셈법) 바꾸기"),
            ("(차림[4, 2, 5], 큰가) 거르기", "(차림[4, 2, 5], 가름) 거르기"),
            ("(차림[4, 2, 5], 0, 더함) 합치기", "(차림[4, 2, 5], 0, 모음법) 합치기"),
        ] {
            let bare = v141_texts(&format!("{head}({call}) 보여주기."));
            let named = v141_texts(&format!("{head}셈법:바른수 --> 바른수 := 고름.\n가름:바른수 --> 참거짓 := 큰가.\n\
                모음법:(바른수, 바른수) --> 바른수 := 더함.\n({held}) 보여주기.")).unwrap();
            assert_eq!(bare.unwrap_or_else(|error| panic!("{call}: {error}")), named, "{call}");
        }
        // The call may stand inside another 셈씨, and may follow a held list.
        v141_texts(&format!("{head}(줄:(바른수)차림) 모두:(바른수)차림:셈씨 := {{ 모두 <- (줄, 고름) 변환. }}.\n((차림[4, 2]) 모두) 보여주기.")).unwrap();
    }

    #[test]
    fn v16_sort_without_a_key_orders_numbers_only() {
        for (source, expected) in [
            ("((차림[3, 1, 2])의 정렬) 보여주기.", "차림[1, 2, 3]"),
            ("((차림=차림[3, 1, 2]) 정렬) 보여주기.", "차림[1, 2, 3]"),
            ("((차림[1/2, 1/3, 1/4]) 정렬) 보여주기.", "차림[1/4, 1/3, 1/2]"),
            ("((차림=차림[3, 1, 2], 기준=작은순) 정렬) 보여주기.", "차림[1, 2, 3]"),
            ("((기준=큰순, 차림=차림[3, 1, 2]) 정렬) 보여주기.", "차림[3, 2, 1]"),
            ("((차림[3, 1, 2], 큰순) 정렬) 보여주기.", "차림[3, 2, 1]"),
            ("빈것:(바른수)차림 := 차림[].\n((빈것) 정렬) 보여주기.", "차림[]"),
            // A definition of the same name is the one that is used.
            ("(ㄱ:바른수) 큰순:바른수:셈씨 := { 큰순 <- ㄱ % 3. }.\n((차림[5, 3, 4], 큰순) 정렬) 보여주기.", "차림[3, 4, 5]"),
        ] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}: {error}")), serde_json::json!([expected]), "{source}");
        }
        // Equal sizes keep the written order both ways, as a negated key does.
        let head = "(ㄱ:나눔수@m) 제값:나눔수@m:셈씨 := { 제값 <- ㄱ. }.\n(ㄱ:나눔수@m) 거꿀:나눔수@m:셈씨 := { 거꿀 <- 0@m - ㄱ. }.\n";
        for (order, key) in [("작은순", "제값"), ("큰순", "거꿀")] {
            let of = |name: &str| v141_texts(&format!("{head}((차림[1@m, 200@cm, 100@cm, 2@m], {name}) 정렬) 보여주기."));
            assert_eq!(of(order).unwrap(), of(key).unwrap(), "{order}");
        }
        for list in ["차림[\"나\", \"가\"]", "차림[참, 거짓]", "차림[차림[2], 차림[1]]", "차림[(값:2), (값:1)]"] {
            for call in [format!("({list}) 정렬"), format!("({list}, 큰순) 정렬")] {
                let error = v141_texts(&format!("({call}) 보여주기.")).unwrap_err();
                assert!(error.contains("기준"), "{call}: {error}");
            }
        }
        // A hook and a 움직씨 have name checks of their own.
        for source in ["채비 { 줄 := 차림[3, 1, 2]. }.\n(매마디)마다 { 줄 <- (줄, 큰순) 정렬. 줄 보여주기. }.",
            "(시작)할때 { ((기준=큰순, 차림=차림[3, 1, 2]) 정렬) 보여주기. }.",
            "실행:움직씨 := { ((차림[3, 1, 2], 큰순) 정렬) 보여주기. }.\n실행하기."] {
            assert_eq!(v141_texts(source).unwrap_or_else(|error| panic!("{source}: {error}")), serde_json::json!(["차림[3, 2, 1]"]), "{source}");
        }
        // A 셈씨 that sorts so may itself be handed over by name.
        let head = "(줄:(바른수)차림) 세움:(바른수)차림:셈씨 := { 세움 <- (줄, 큰순) 정렬. }.\n";
        assert_eq!(v141_texts(&format!("{head}((차림[차림[1, 2], 차림[3, 4]], 세움) 변환) 보여주기.")).unwrap(),
            serde_json::json!(["차림[차림[2, 1], 차림[4, 3]]"]));
        assert!(v141_texts("실행:움직씨 := { 큰순 보여주기. }.\n실행하기.").is_err());
        // The names mean an order in that one place only.
        assert!(v141_texts("큰순 보여주기.").unwrap_err().contains("E_CHECK_UNKNOWN_NAME"));
    }

    #[test]
    fn v16_function_argument_keeps_values_first_and_refuses_an_action() {
        // An ordinary value of the same spelling is not replaced by a definition.
        let error = v141_texts("(수량:바른수) 고름:바른수:셈씨 := { 고름 <- 수량 * 3. }.\n((차림[4], 없음이) 변환) 보여주기.").unwrap_err();
        assert!(error.contains("E_CHECK_UNKNOWN_NAME"), "{error}");
        for name in ["바꾸기", "변환", "정렬", "거르기", "각각돌며"] {
            // Quoting the name gets the same advice: without the quotes it is refused as well.
            for written in ["고름", "\"고름\""] {
                let error = v141_texts(&format!("채비 {{ 횟수 := 0. }}.\n(수량:바른수) 고름:바른수:움직씨 := {{ 횟수 <- 횟수 + 1. 고름 <- 수량. }}.\n\
                    ((차림[4, 2], {written}) {name}) 보여주기.")).unwrap_err();
                assert!(error.contains("E_CHECK_FUNCTION_SOURCE: 함수 자리에는 셈씨를 넘깁니다. 움직씨는 넘길 수 없습니다: 고름"), "{name} {written}: {error}");
            }
        }
    }

    // Applying a held function value: a root name, a pin, and a captured pin.
    #[test]
    fn v16_held_function_value_is_applied_by_its_name() {
        let head = "계산:바른수 --> 바른수 := 수량 |-> 수량 * 3.\n할인:바른수 --> 바른수 := 금액 |-> 금액 - 2.\n";
        for (source, expected) in [
            ("셈법:바른수 --> 바른수 := 수량 |-> 수량 * 3.\n(2) 셈법 보여주기.", vec!["6"]),
            ("셈법:바른수 --> 바른수 := (수량 |-> 수량 * 3).\n((2) 셈법) + 1 보여주기.", vec!["7"]),
            ("(수량:바른수) 고름:바른수:셈씨 := { 고름 <- 수량 * 3. }.\n셈법:바른수 --> 바른수 := 고름.\n((2) 셈법) 보여주기.", vec!["6"]),
            ("(값:바른수, 단계:바른수 --> 바른수) 결과:바른수:셈씨 := { 결과 <- (값) 단계. }.\n(4, 계산) 결과 보여주기.", vec!["12"]),
            ("(단계:바른수 --> 바른수) 한가지:(바른수 --> 바른수):셈씨 := { 한가지 <- 값 |-> (값) 단계. }.\n방법:바른수 --> 바른수 := (계산) 한가지.\n\
                (차림[2, 4, 5], 방법) 바꾸기 보여주기.", vec!["차림[6, 12, 15]"]),
            ("(앞:바른수 --> 바른수, 뒤:바른수 --> 바른수) 이은셈:(바른수 --> 바른수):셈씨 := { 이은셈 <- 값 |-> ((값) 앞) 뒤. }.\n\
                묶은셈:바른수 --> 바른수 := (계산, 할인) 이은셈.\n(차림[2, 4, 5], 묶은셈) 바꾸기 보여주기.", vec!["차림[4, 10, 13]"]),
        ] {
            let text = format!("{head}{source}");
            let shown = v141_texts(&text).unwrap_or_else(|error| panic!("{source}: {error}"));
            assert_eq!(shown, serde_json::json!(expected), "{source}");
        }
        for (source, code) in [
            ("(2, 3) 계산 보여주기.", "E_CHECK_FUNCTION_ARITY"),
            ("(수량=2) 계산 보여주기.", "E_CHECK_FUNCTION_ARITY"),
            ("(\"둘\") 계산 보여주기.", "E_CHECK_TYPE_MISMATCH"),
            ("(1/2) 계산 보여주기.", "E_TYPE_MISMATCH"),
        ] {
            let error = v141_texts(&format!("{head}{source}")).unwrap_err();
            assert!(error.contains(code), "{source}: {error}");
        }
    }

    // The names of a later root setup are known inside bodies, and the answer does not depend on where it is written.
    #[test]
    fn v16_bodies_know_the_names_of_a_setup_written_later() {
        let setup = "채비 { 글들 := 차림[\"가\", \"다\"]. 돈:바른수 := 3. 줄:(바른수)차림 := 차림[1, 2]. }.\n";
        let mut wrong = Vec::new();
        for (body, expected) in [
            ("글들마다 { 글들 보여주기. }.", vec!["가", "다"]),
            ("(하나) 줄에 대해 { 하나 보여주기. }.", vec!["1", "2"]),
            ("((돈) 있는가) 보여주기.", vec!["참"]),
        ] {
            for work in [format!("(매마디)마다 {{ {body} }}.\n"), format!("(시작)할때 {{ {body} }}.\n")] {
                let first = v141_texts(&format!("{setup}{work}"));
                let later = v141_texts(&format!("{work}{setup}"));
                if first != later || first != Ok(serde_json::json!(expected)) {
                    wrong.push(format!("{work}: 앞 {first:?} / 뒤 {later:?}"));
                }
            }
        }
        // Root statements still read names in written order.
        for source in [
            format!("글들마다 {{ 글들 보여주기. }}.\n{setup}"),
            format!("돈 <- 9 해보고 안되면 그대로둠.\n{setup}"),
        ] {
            if let Ok(shown) = v141_texts(&source) { wrong.push(format!("{source}: {shown}")); }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    // A call begins where its first argument does. A 채비 name there is no
    // reason to ask whether the call's own name was made (답변 2047).
    #[test]
    fn v16_seed_calls_on_a_prepared_name_without_parentheses() {
        let head = "병사:임자 := { 이름:글. }.\n(수량:바른수) 곱절:바른수:셈씨 := { 곱절 <- 수량 * 2. }.\n\
            채비 { 기록:병사 := (이름=\"철수\")인 병사. 셈 := 3. }.\n";
        let mut wrong = Vec::new();
        for (body, expected) in [
            ("첫 := 기록 가리키기. (첫 == (기록 가리키기)) 보여주기.", "참"),
            ("첫 := (기록) 가리키기. (첫 == (기록 가리키기)) 보여주기.", "참"),
            ("첫 := 기록 가리키기. 본:(병사,가리킴안됨)맺음 := 첫 읽기. 1 보여주기.", "1"),
            ("첫 := (셈) 곱절. 첫 보여주기.", "6"),
            ("첫 := (셈) 곱절하기. 첫 보여주기.", "6"),
            ("첫 := (셈) 절댓값. 첫 보여주기.", "3"),
        ] {
            match v141_texts(&format!("{head}장날:움직씨 := {{ {body} }}.\n장날하기.")) {
                Ok(shown) if shown == serde_json::json!([expected]) => {}
                other => wrong.push(format!("{body}: {other:?}")),
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        // A name nothing made is still refused, called or read.
        for body in ["첫 := (셈) 없는셈. 첫 보여주기.", "첫 := (없는값) 곱절. 첫 보여주기.", "첫 := 없는값 가리키기. 1 보여주기."] {
            let error = v141_texts(&format!("{head}장날:움직씨 := {{ {body} }}.\n장날하기.")).unwrap_err();
            assert!(error.contains("E_SEED_NAME_UNMADE") || error.contains("E_CHECK_UNKNOWN_NAME") || error.contains("없는셈"), "{body}: {error}");
        }
    }

    #[test]
    fn v16_linked_observations_name_the_file_and_bytes_their_author_wrote() {
        use crate::authored_project::{ProjectArtifact, SourceFile, SourceSnapshot};
        let app = "// 앱\n(도움=도움) 쓰임.\nㄱ := 0.\n앱일:움직씨 := { ㄱ <- ㄱ + 1. (겉:ㄱ) 내보임. (수=ㄱ) 도움.말하기. }.\n";
        let help = "(말하기=말하기) 드러냄.\n(수:바른수) 말하기:움직씨 := { (안쪽:수) 내보임. }.\n";
        let file = |path: &str, text: &str| SourceFile { path: path.into(), text: text.into() };
        let project = ProjectArtifact::create("v1-core-v25".into(), SourceSnapshot {
            root_path: Some("작품머리.ddn".into()), entry_path: "앱.ddn".into(), files: vec![
                file("작품머리.ddn", "(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"앱.ddn\",원문=차림[\"앱.ddn\"]), (이름=도움,머리=\"도움.ddn\",원문=차림[\"도움.ddn\"])], 시작=(모듈=앱,정의=앱일)) 얽음.\n"),
                file("앱.ddn", app), file("도움.ddn", help),
            ],
        }, String::new()).unwrap();
        let owned = crate::project_revision_envelope_supply::admit_fresh_precanon_authored_source(
            project.save().unwrap().as_bytes()).unwrap();
        let program = DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(),
            ddonirang_lang::ParseMode::Strict, crate::ddn_runtime::default_age_target()).unwrap();
        let mut places = program.public_observation_source_refs.keys()
            .map(|id| program.public_observation_source_ref(*id).unwrap().0).collect::<Vec<_>>();
        places.sort();
        let place = |path: &str, text: &str, name: &str| {
            let start = text.find(&format!("({name}:")).unwrap() + 1;
            format!("{path}#bytes={start}:{}", start + name.len())
        };
        assert_eq!(places, [place("도움.ddn", help, "안쪽"), place("앱.ddn", app, "겉")]);
    }

    #[test]
    fn v16_a_name_nothing_made_is_refused_at_its_own_place() {
        let head = "채비 { ㄱ := 0. ㄴ := 0. }.\n";
        let view = "(앞:ㄱ, 뒤:ㄴ) 내보임.\n점 := (가로=관찰.앞, 세로=관찰.뒤) 표준보기.흩어진점.\n";
        let mut wrong = Vec::new();
        for (source, place, text) in [
            (format!("{head}(매마디)마다 {{ ㄴ <- (ㄱ) 없는셈. }}.\n{view}"), "없는셈", "E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: 없는셈"),
            (format!("{head}(매마디)마다 {{ ㄴ <- ((ㄱ) 없는셈) + 1. }}.\n{view}"), "없는셈", "E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: 없는셈"),
            (format!("{head}ㄷ:셈수 := (값=왼쪽) 두배.\nㄷ 보여주기."), "왼쪽", "E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: 왼쪽"),
            (format!("{head}ㄷ <<- ㄱ + 누게.\nㄷ 보여주기."), "누게", "E_DERIVED_DEPENDENCY_REQUIRED: 누게:"),
            (format!("{head}ㄷ <<- (ㄱ) 없는셈.\nㄷ 보여주기."), "(ㄱ) 없는셈", "E_DERIVED_EFFECT: 없는셈:"),
            (format!("{head}(값:바른수) 더한:바른수:셈씨 := {{ 더한 <- 값 + 누게. }}.\nㄷ <<- (ㄱ) 더한.\nㄷ 보여주기."), "누게", "E_DERIVED_DEPENDENCY_REQUIRED: 누게:"),
        ] {
            let failure = DdnProgram::from_supported_source_profile_diagnostic(&source, "place.ddn", ParseMode::Strict,
                SupportedSourceProfile::V1CoreV25, AgeTarget::Age3).err();
            let start = source.find(place).unwrap();
            if !failure.as_ref().is_some_and(|found| found.message.contains(text)
                && found.span == Some((start, start + place.len()))) {
                wrong.push(format!("{source}\n{failure:?}"));
            }
            // The check command says the same place, under the code its text starts with.
            let checked = crate::source_analysis::analyze_source(crate::source_analysis::SourceAnalysisRequest {
                source_text: source.clone(), path: "place.ddn".into(), analysis_generation: 0,
                source_profile_identity: "v1-core-v25".into(),
            });
            if !checked.diagnostics.first().is_some_and(|found| text.starts_with(&found.code)
                && found.span.as_ref().is_some_and(|span| (span.start, span.end) == (start, start + place.len()))) {
                wrong.push(format!("{source}\n{:?}", checked.diagnostics));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    // A local name, a pin and a result pass a function value on; the world does not keep one.
    #[test]
    fn v16_world_state_refuses_a_function_value_before_running() {
        let mut missed = Vec::new();
        let head = "계산:바른수 --> 바른수 := 수량 |-> 수량 * 3.\n";
        for source in [
            "채비 { 보관 := 0. }.\n장날:움직씨 := { 1 보여주기. 셈법:바른수 --> 바른수 := 수량 |-> 수량 * 3. 보관 <- 셈법. }.\n장날하기.",
            "채비 { 보관 := 0. }.\n(매마디)마다 { 1 보여주기. 보관 <- 계산. }.",
            "채비 { 보관 := 0. }.\n(매마디)마다 { 1 보여주기. 보관 <- 차림[계산]. }.",
            "채비 { 보관:바른수 --> 바른수 := 계산. }.\n1 보여주기.",
            "채비 { 회차 := 0. 보관 := 0. }.\n(매마디)마다 { 회차 <- 회차 + 1. (회차 == 9)이면 { 보관 <- 계산. }. 회차 보여주기. }.",
        ] {
            match v141_texts(&format!("{head}{source}")) {
                Err(error) if error.contains("E_FUNCTION_WORLD_STORE") => {}
                other => missed.push(format!("{source}: {other:?}")),
            }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
        // A 움직씨 does not read a root function value: it is refused before the store is.
        let unread = v141_texts(&format!("{head}채비 {{ 보관 := 0. }}.\n장날:움직씨 := {{ 1 보여주기. 보관 <- 계산. }}.\n장날하기.")).unwrap_err();
        assert!(unread.contains("E_SEED_NAME_UNMADE"), "{unread}");
        // A named body sees a root function value no more than a root number.
        for (source, code) in [
            ("(수량:바른수) 고름:바른수:셈씨 := { 고름 <- ((수량) 계산) + 1. }.\n(2) 고름 보여주기.", "E_CHECK_UNKNOWN_NAME"),
            ("장날:움직씨 := { 1 보여주기. 보관 := ((2) 계산) + 1. }.\n장날하기.", "E_SEED_NAME_UNMADE"),
        ] {
            let error = v141_texts(&format!("{head}{source}")).unwrap_err();
            assert!(error.contains(code), "{source}: {error}");
        }
        for (source, expected) in [
            ("사본:바른수 --> 바른수 := 계산.\n(차림[2], 사본) 바꾸기 보여주기.", "차림[6]"),
            ("장날:움직씨 := { 셈법:바른수 --> 바른수 := 수량 |-> 수량 * 3. 보관 := (차림[2], 셈법) 바꾸기. 보관 보여주기. }.\n장날하기.", "차림[6]"),
            ("(매마디)마다 { (차림[2], 계산) 바꾸기 보여주기. }.", "차림[6]"),
            ("(매마디)마다 { ((2) 계산) + 1 보여주기. }.", "7"),
            ("장날:움직씨 := { 셈법:바른수 --> 바른수 := 수량 |-> 수량 * 3. 보관 := ((2) 셈법) + 1. 보관 보여주기. }.\n장날하기.", "7"),
        ] {
            let shown = v141_texts(&format!("{head}{source}"));
            if shown.as_ref().ok() != Some(&serde_json::json!([expected])) { missed.push(format!("{source}: {shown:?}")); }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    // A function value may call builtins whose answer depends on their arguments alone.
    #[test]
    fn v16_function_value_calls_pure_builtins_only() {
        let number = |body: &str| format!("(ㅎ:바른수) 일:바른수:셈씨 := {{ 일 <- {body}. }}.\n");
        let mut missed = Vec::new();
        for (source, expected) in [
            (number("(ㅎ) 제곱") + "(차림[4, 2], 일) 변환 보여주기.", "차림[16, 4]"),
            (number("(ㅎ) 절댓값") + "(차림[4, -2], 일) 변환 보여주기.", "차림[4, 2]"),
            (number("(ㅎ, 3) 최댓값") + "(차림[4, 2], 일) 바꾸기 보여주기.", "차림[4, 3]"),
            (number("(차림[ㅎ, ㅎ]) 길이") + "(차림[4, 2], 일) 변환 보여주기.", "차림[2, 2]"),
            ("(말:글) 재기:바른수:셈씨 := { 재기 <- (말) 길이. }.\n(차림[\"사과나무\", \"배\"], 재기) 정렬 보여주기.".into(), "차림[배, 사과나무]"),
            ("(앞:바른수, 뒤:바른수) 큰쪽:바른수:셈씨 := { 큰쪽 <- (앞, 뒤) 최댓값. }.\n(차림[1, 9, 3], 0, 큰쪽) 합치기 보여주기.".into(), "9"),
            ("셈법:바른수 --> 바른수 := ㅎ |-> ((ㅎ) 제곱) + 1.\n((3) 셈법) 보여주기.".into(), "10"),
            // An authored definition inside the body still answers its own calls.
            ("(ㅎ:바른수) 곱절:바른수:셈씨 := { 곱절 <- ㅎ * 2. }.\n".to_string() + &number("((ㅎ) 곱절, 5) 최댓값") + "(차림[4, 2], 일) 변환 보여주기.", "차림[8, 5]"),
        ] {
            let shown = v141_texts(&source);
            if shown.as_ref().ok() != Some(&serde_json::json!([expected])) { missed.push(format!("{source}: {shown:?}")); }
        }
        for body in ["(1, 6) 무작위정수", "(ㅎ, 1) 없는셈"] {
            let shown = v141_texts(&(number(body) + "(차림[4, 2], 일) 변환 보여주기."));
            if shown.is_ok() { missed.push(format!("{body}: {shown:?}")); }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    // Every builtin without an effect answers inside a function value as it does outside one.
    #[test]
    fn v16_function_value_body_makes_what_a_plain_call_makes() {
        let mut missed = Vec::new();
        for value in [
            r#"("ab", 3) 되풀이하기"#,
            r#"(글="가") UTF8바이트열로"#,
            r#"(바이트열=((글="가") UTF8바이트열로)) UTF8NFC글로"#,
            r#"(1, 5) 범위"#,
            r#"((물:1, 불:2), "불") 묶음값"#,
            r#"12의 곱수"#,
            r#"(차림[1, 2, 3, 4])의 지니"#,
            r#"(0, 10, 1) 보간.선형"#,
            r#"(0, 10, 1/2) 보간.선형"#,
            r#"(10, 20, 1) 필터.지수평활"#,
            r#"(참) 아님"#,
            r#"(이름="철수") 글무늬{"안녕 {이름}"}"#,
            r#"(차림[1, 2, 3], 차림[1, 2, 4]) 짝자료통계"#,
            r#"(차림[1, 2], 차림[1]) 짝자료통계"#,
            r#"(차림[1, 2, 3], 차림[1, 2, 4]) 짝자료통계셈수"#,
            r#"(수식{x + x})의 정리하기"#,
            r#"(수식{x + x}, 수식{2*x}) 잇기"#,
            r#"(수식{x^2 - 2}, "x", 0, 2, 20) 수치해.이분법"#,
            r#"(1, 2) 차림"#,
            r#"(1, 2) 목록"#,
            r#"모음{2, 1, 2} == 모음{1, 2}"#,
            r#"모음{3, 1}"#,
            r#"(중심=차림[1, 1], 반지름=1) 표준장면.원"#,
            r#"(꼭짓점들=차림[차림[0, 0], 차림[2, 0], 차림[1, 2]]) 표준장면.다각형"#,
            r#"(자리=차림[1, 1], 내용="안녕") 표준장면.글"#,
            r#"(요소들=차림[(중심=차림[1, 1], 반지름=1) 표준장면.원], 가로범위=차림[0, 5], 세로범위=차림[0, 5]) 표준장면.평면"#,
            r#"(장면=(요소들=차림[(중심=차림[1, 1], 반지름=1) 표준장면.원], 가로범위=차림[0, 5], 세로범위=차림[0, 5]) 표준장면.평면) 표준보기.장면"#,
            r#"() 표준보기.결과표"#,
            r#"(보기=() 표준보기.결과표) 표준보개.으뜸"#,
            r#"(관계들=차림[(보기=() 표준보기.결과표) 표준보개.으뜸]) 표준보개.짜임"#,
            r#"() 표준시간.공통"#,
            r#"(1) 표준시간.고정마디"#,
            r#"(1) 표준시간.상대마디"#,
        ] {
            let source = format!("(ㄴ:바른수) 몸셈:바른수:셈씨 := {{ 버릴값 := ({value}). 몸셈 <- ㄴ. }}.\n(차림[1, 2], 몸셈) 바꾸기 보여주기.");
            let shown = v141_texts(&source);
            if shown.as_ref().ok() != Some(&serde_json::json!(["차림[1, 2]"])) { missed.push(format!("{value}: {shown:?}")); }
        }
        let head = "(점수:바른수) 학생:묶음씨 := {}. 판정:고름씨 := { $합격(점:바른수). $불합격. }.\n채비 { 바깥차림 := 차림[1, 2]. }.\n";
        for (seed, expected) in [
            ("(ㅎ:바른수) 일:글:셈씨 := { 일 <- (값=ㅎ) 글무늬{\"{값}번\"}. }.", "차림[4번, 2번]"),
            ("(ㅎ:바른수) 일:글:셈씨 := { 일 <- (\"#\", ㅎ) 되풀이하기. }.", "차림[####, ##]"),
            ("(ㅎ:바른수) 일:바른수:셈씨 := { 일 <- ((1, ㅎ) 범위)의 합계. }.", "차림[10, 3]"),
            ("(ㅎ:바른수) 일:학생:셈씨 := { 일 <- (점수=ㅎ) 학생. }.", "차림[(점수: 4), (점수: 2)]"),
            ("(ㅎ:바른수) 일:판정:셈씨 := { 일 <- 판정.$합격(점=ㅎ). }.", "차림[판정.$합격(4), 판정.$합격(2)]"),
            ("(ㅎ:바른수) 일:바른수:셈씨 := { ㄱ := 판정.$합격(점=ㅎ). ㄱ에 따라 { 판정.$합격(점)이면 { 일 <- 점 + 1. }. 판정.$불합격이면 { 일 <- 0. }. }. }.", "차림[5, 3]"),
            ("(ㅎ:바른수) 일:바른수:셈씨 := { ㅊ := 차림[0, 0]. ㅊ[1] <- ㅎ. 일 <- ㅊ[1] + ㅊ[0]. }.", "차림[4, 2]"),
            ("(ㅎ:바른수) 일:바른수:셈씨 := { ㅅ := ((x=ㅎ) 수식{x + 1}). 일 <- ㅎ. }.", "차림[4, 2]"),
        ] {
            let shown = v141_texts(&format!("{head}{seed}\n(차림[4, 2], 일) 변환 보여주기."));
            if shown.as_ref().ok() != Some(&serde_json::json!([expected])) { missed.push(format!("{seed}: {shown:?}")); }
        }
        // What reads or changes more than its arguments is refused, and says why.
        for (value, reason) in [
            ("() 무작위", "뽑을 때마다 답이 달라집니다"), ("(1, 6) 무작위정수", "뽑을 때마다"), ("(차림[4]) 무작위선택", "뽑을 때마다"),
            ("(\"그림/여우.png\") 자원", "작품의 자료를 엽니다"),
        ] {
            let shown = v141_texts(&format!("(ㅎ:바른수) 일:바른수:셈씨 := {{ 버릴값 := ({value}). 일 <- ㅎ. }}.\n(차림[4, 2], 일) 변환 보여주기."));
            if !shown.as_ref().is_err_and(|error| error.contains(reason)) { missed.push(format!("{value}: {shown:?}")); }
        }
        let outer = v141_texts(&format!("{head}(ㅎ:바른수) 일:바른수:셈씨 := {{ 바깥차림[0] <- ㅎ. 일 <- ㅎ. }}.\n(차림[4, 2], 일) 변환 보여주기."));
        if outer.is_ok() { missed.push(format!("outer write: {outer:?}")); }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    // A definition handed over by name calls itself as deep as a plain call does.
    #[test]
    fn v16_function_value_recursion_meets_the_call_limit() {
        let down = "(ㅎ:바른수) 일:바른수:셈씨 := { (ㅎ < 1)이면 { 일 <- 0. } 아니면 { 일 <- ((ㅎ - 1) 일) + 1. }. }.\n";
        // The answer of one call is the argument of the next.
        let inside = "(ㅎ:바른수) 일:바른수:셈씨 := { (ㅎ < 1)이면 { 일 <- 0. } 아니면 { 일 <- (((ㅎ - 1) 일) - ((ㅎ - 1) 일)) 일. }. }.\n";
        let two = "(앞:바른수, 뒤:바른수) 일:바른수:셈씨 := { (앞 < 1)이면 { 일 <- 뒤. } 아니면 { 일 <- (뒤=(뒤 + 1), 앞=(앞 - 1)) 일. }. }.\n";
        let mut missed = Vec::new();
        for (source, expected) in [
            (format!("{down}(차림[400, 3], 일) 변환 보여주기."), "차림[400, 3]"),
            (format!("{down}(차림[3, 400], 일) 정렬 보여주기."), "차림[3, 400]"),
            (format!("{inside}(차림[4], 일) 변환 보여주기."), "차림[0]"),
            (format!("{two}(차림[200, 100], 0, 일) 합치기 보여주기."), "300"),
        ] {
            let shown = v141_texts(&source);
            if shown.as_ref().ok() != Some(&serde_json::json!([expected])) { missed.push(format!("{source}: {shown:?}")); }
        }
        let deep = v141_texts(&format!("{down}(차림[600], 일) 변환 보여주기."));
        if !deep.as_ref().is_err_and(|error| error.contains("resource=call_depth")) { missed.push(format!("{deep:?}")); }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    // An exact answer goes straight into the next word, and into 채비.
    #[test]
    fn v18_an_exact_answer_is_taken_by_the_next_word() {
        let mut missed = Vec::new();
        for (source, expected) in [
            ("(((\"7\") 숫자로, 5) 최댓값) 보여주기.", "7"),
            ("(((\"0.5\") 숫자로, 2) 최댓값) 보여주기.", "2"),
            ("(((\"0.5\") 숫자로, 2) 최솟값) 보여주기.", "0.5"),
            ("((2, (\"3\") 숫자로) 거듭제곱) 보여주기.", "8"),
            ("(((\"0.5\") 숫자로, 1, 1) 물리1d.위치갱신) 보여주기.", "3/2"),
            ("((1, 1, (\"0.5\") 숫자로) 물리1d.속도갱신) 보여주기.", "3/2"),
            ("((0, 1, (\"0.5\") 숫자로) 필터.지수평활) 보여주기.", "1/2"),
            ("((1, (\"0.5\") 숫자로, 1, 0) 물리1d.탄성충돌1d) 보여주기.", "차림[0, 1/2]"),
            ("((차림[((차림[1, 1, 2]) 지니), 1]) 합계) 보여주기.", "7/6"),
            ("((차림[(\"0.5\") 숫자로, 2, 3], 1) 분위수) 보여주기.", "3"),
            ("(((\"0.5\") 숫자로, 1, 0, 1) 보간.계단) 보여주기.", "0.5"),
            ("채비 { ㄱ := ((\"0.5\") 숫자로). }. ㄱ 보여주기.", "0.5"),
        ] {
            let shown = v141_texts(source);
            if shown.as_ref().ok() != Some(&serde_json::json!([expected])) { missed.push(format!("{source}: {shown:?}")); }
        }
        // An angle still asks for a 셈수.
        let angle = v141_texts("((((\"0.5\") 숫자로)) 탄젠트) 보여주기.");
        if !angle.as_ref().is_err_and(|error| error.contains("셈수가 필요합니다")) { missed.push(format!("{angle:?}")); }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    // The text decides whether `숫자로` answers with a 바른수 or a 나눔수.
    #[test]
    fn v18_a_name_holds_each_exact_answer_in_turn() {
        assert_eq!(v141_texts("ㄱ := (\"7\") 숫자로. ㄱ <- (\"0.5\") 숫자로. ㄱ 보여주기.").unwrap(), serde_json::json!(["1/2"]));
        let mut missed = Vec::new();
        for (source, expected) in [
            ("ㄱ := (\"7\") 숫자로. ㄱ <- (\"0.5\") 숫자로. ㄱ 보여주기.", vec!["0.5"]),
            ("ㄱ := (\"0.5\") 숫자로. ㄱ <- (\"7\") 숫자로. ㄱ <- (\"0.5\") 숫자로. ㄱ 보여주기.", vec!["0.5"]),
            ("ㄱ := (\"0.5\") 숫자로. (글) 차림[\"7\", \"0.5\", \"3\"]에 대해 { ㄱ <- (글) 숫자로. ㄱ 보여주기. }.", vec!["7", "0.5", "3"]),
            ("채비 { ㄱ := (\"7\") 숫자로. }. ㄱ <- (\"0.5\") 숫자로. ㄱ 보여주기.", vec!["0.5"]),
            ("ㄱ := (\"7\") 숫자로. ㄱ <- (차림[1, 1, 2]) 지니. ㄱ <- (\"3\") 숫자로. ㄱ 보여주기.", vec!["3"]),
            ("(글:글, 다른:글) 담기:움직씨 := { ㄴ := (글) 숫자로. ㄴ <- (다른) 숫자로. ㄴ 보여주기. }. (\"7\", \"0.5\") 담기.", vec!["0.5"]),
        ] {
            let shown = v141_human_texts(source);
            if shown.as_ref().ok() != Some(&serde_json::json!(expected)) { missed.push(format!("{source}: {shown:?}")); }
        }
        // Another kind of value, and a kind that the source tells, are still refused.
        for source in [
            "ㄱ := (\"7\") 숫자로. ㄱ <- \"0.5\".", "ㄱ := (\"7\") 숫자로. ㄱ <- 2@m.",
            "채비 { ㄱ:바른수 := 1. }. ㄱ <- (\"0.5\") 숫자로.", "채비 { ㄱ:나눔수 := 1/2. }. ㄱ <- (차림[1, 1, 2]) 지니.",
        ] {
            let shown = v141_texts(source);
            if shown.is_ok() { missed.push(format!("{source}: {shown:?}")); }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }

    // RD-085: a text is never looked up as a definition.
    #[test]
    fn v16_function_argument_refuses_a_name_written_as_text() {
        let head = "(수량:바른수) 고름:바른수:셈씨 := { 고름 <- 수량 * 3. }.\n채비 { 횟수 := 0. }.\n(수량:바른수) 물값:바른수:움직씨 := { 횟수 <- 횟수 + 1. 물값 <- 수량. }.\n";
        let mut missed = Vec::new();
        for source in [
            "(차림[4, 2], \"고름\") 변환 보여주기.", "(차림[4, 2], \"고름\") 정렬 보여주기.", "(차림[4, 2], \"고름\") 거르기 보여주기.",
            "(차림[4, 2], 0, \"max\") 합치기 보여주기.", "(차림[4, 2], \"제곱\") 변환 보여주기.",
            "이름표 := \"고름\". (차림[4, 2], 이름표) 변환 보여주기.", "(차림[4, 2], \"고\" + \"름\") 변환 보여주기.",
        ] {
            match v141_texts(&format!("{head}{source}")) {
                Err(error) if error.contains("함수 자리에는 글이 아니라 셈씨") => {}
                other => missed.push(format!("{source}: {other:?}")),
            }
        }
        // 따옴표를 빼도 움직씨는 넘길 수 없다.
        let action = v141_texts(&format!("{head}(차림[4, 2], \"물값\") 변환 보여주기."));
        if !action.as_ref().is_err_and(|error| error.contains("움직씨는 넘길 수 없습니다: 물값")) { missed.push(format!("{action:?}")); }
        for (source, expected) in [("(차림[4, 2], 고름) 변환 보여주기.", "차림[12, 6]"), ("(차림[\"가\", \"나\"], \", \") 합치기 보여주기.", "가, 나")] {
            let shown = v141_texts(&format!("{head}{source}"));
            if shown.as_ref().ok() != Some(&serde_json::json!([expected])) { missed.push(format!("{source}: {shown:?}")); }
        }
        assert!(missed.is_empty(), "{}", missed.join("\n"));
    }
