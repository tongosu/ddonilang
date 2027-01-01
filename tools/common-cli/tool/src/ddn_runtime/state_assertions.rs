//! State-machine transitions and assertion evaluation; unchanged implementations.
use super::*;

pub(super) fn ensure_declared_state(machine: &StateMachine, state: &str) -> Result<(), EvalError> {
    if machine.states.iter().any(|name| name == state) {
        Ok(())
    } else {
        Err(format!("E_STATE_UNDECLARED: {}", state).into())
    }
}

pub(super) fn build_state_machine_transition_bindings(from: &str, to: &str) -> HashMap<String, Value> {
    let from_value = Value::String(from.to_string());
    let to_value = Value::String(to.to_string());
    HashMap::from([
        ("현재".to_string(), from_value.clone()),
        ("다음".to_string(), to_value.clone()),
        ("현재상태".to_string(), from_value.clone()),
        ("다음상태".to_string(), to_value.clone()),
        ("출발상태".to_string(), from_value),
        ("도착상태".to_string(), to_value),
    ])
}

pub(super) fn state_machine_transition_action_args(
    seed: &SeedDef,
    bindings: &HashMap<String, Value>,
) -> Result<Vec<Value>, EvalError> {
    let mut args = Vec::with_capacity(seed.params.len());
    for param in &seed.params {
        let value = bindings.get(&param.pin_name).cloned().ok_or_else(|| {
            EvalError::from(format!(
                "E_STATE_TRANSITION_ACTION_ARG_UNRESOLVED: {}:{}",
                seed.canonical_name, param.pin_name
            ))
        })?;
        args.push(value);
    }
    Ok(args)
}

pub(super) fn assertion_bindings_from_value(value: &Value) -> Result<HashMap<String, Value>, EvalError> {
    match value {
        Value::Pack(pack) => Ok(pack
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()),
        Value::Map(entries) => {
            let mut out = HashMap::new();
            for entry in entries.values() {
                let Value::String(key) = &entry.key else {
                    return Err("살피기 값들은 글 키를 가진 묶음/짝맞춤이어야 합니다"
                        .to_string()
                        .into());
                };
                out.insert(key.clone(), entry.value.clone());
            }
            Ok(out)
        }
        _ => Err("살피기 값들은 묶음 또는 짝맞춤이어야 합니다"
            .to_string()
            .into()),
    }
}

pub(super) fn parse_assertion_body(assertion: &Assertion) -> Result<Body, EvalError> {
    let wrapped = format!("검사:셈씨 = {{{}}}", assertion.body_source);
    let program = parse_with_mode(&wrapped, "#assertion", ParseMode::Strict).map_err(|err| {
        EvalError::Message(format!(
            "세움 본문 파싱 실패: {}",
            format_parse_error(&wrapped, &err)
        ))
    })?;
    let Some(TopLevelItem::SeedDef(seed)) = program.items.first() else {
        return Err("세움 본문을 찾을 수 없습니다".to_string().into());
    };
    let Some(body) = &seed.body else {
        return Err("세움 본문이 비어 있습니다".to_string().into());
    };
    Ok(body.clone())
}

fn prepare_v25_assertion(
    assertion: &Assertion,
    input_types: &BTreeMap<String, TypeRef>,
    outer: &DdnProgram,
) -> Result<(DdnProgram, Body), String> {
    const PATH: &str = "#assertion";
    let mut pins = Vec::new();
    for (name, kind) in input_types {
        let TypeRef::Named(kind) = kind else { continue };
        if !matches!(kind.as_str(), "바른수" | "셈수" | "나눔수" | "참거짓" | "글") {
            continue;
        }
        let tokens = ddonirang_lang::Lexer::new(name).tokenize()
            .map_err(|_| "세움 입력 이름을 확인할 수 없습니다".to_owned())?;
        if !tokens.first().is_some_and(|token| {
            matches!(&token.kind, ddonirang_lang::TokenKind::Ident(value) if value == name)
                && token.span.start == 0 && token.span.end == name.len()
        }) {
            // A pack can contain keys that have no local identifier spelling.
            continue;
        }
        pins.push(format!("{name}:{kind}"));
    }
    let inputs = if pins.is_empty() {
        String::new()
    } else {
        format!("({}) ", pins.join(", "))
    };
    let mut entry = "세움본문".to_owned();
    while outer.functions.contains_key(&entry) || assertion.body_source.contains(&entry) {
        entry.push('본');
    }
    let mut source = format!("{inputs}{entry}:움직씨 := {{\n{}\n}}.", assertion.body_source);
    let fragment = parse_v25_with_mode(&source, PATH, ParseMode::Strict)
        .map_err(|error| format_parse_error(&source, &error))?;
    let [TopLevelItem::SeedDef(seed)] = fragment.items.as_slice() else {
        return Err("세움 본문은 독립 선언을 포함할 수 없습니다".to_owned());
    };
    if !fragment.root_stmts.is_empty() || seed.canonical_name != entry {
        return Err("세움 본문은 독립 선언을 포함할 수 없습니다".to_owned());
    }
    let body = seed.body.as_ref().ok_or("세움 본문이 비어 있습니다")?;
    let definition_count = append_assertion_callables(&mut source, body, outer)?;
    let owner = DdnProgram::from_v25_source_with_mode(&source, PATH, ParseMode::Strict)?;
    if owner.program.items.len() != definition_count + 1 || !owner.program.root_stmts.is_empty() {
        return Err("E_ASSERTION_CALL_OWNER: 세움 본문과 확인한 함수 정의가 다릅니다".to_owned());
    }
    let body = owner.functions.get(&entry).and_then(|seed| seed.body.clone())
        .ok_or("세움 본문이 비어 있습니다")?;
    // 세움의 답은 약속 문장이 정한다. 맨 식의 값은 버리므로, 약속이 하나도 없으면
    // `세움{ 무게 > 10. }`이 거짓일 때도 통과한다. 부르는 셈씨 안의 약속도 약속으로 본다.
    let promised = owner.program.items.iter().any(|TopLevelItem::SeedDef(seed)|
        seed.body.as_ref().is_some_and(has_contract));
    if !promised {
        return Err("E_ASSERTION_CONTRACT_REQUIRED: 세움에 약속 문장이 없어 살필 것이 없습니다. `{ 조건 }인것 바탕으로(물림) 아니면 { 없음. }.`처럼 적으세요".to_owned());
    }
    Ok((owner, body))
}

fn has_contract(body: &Body) -> bool {
    body.stmts.iter().any(|stmt| matches!(stmt, Stmt::Contract { .. })
        || super::persistent_dependencies::nested_bodies(stmt).into_iter().any(has_contract))
}

fn append_assertion_callables(source: &mut String, body: &Body, outer: &DdnProgram) -> Result<usize, String> {
    let names = outer.functions.keys().map(|name| (name.clone(), name.clone())).collect();
    let mut calls = BTreeSet::new();
    super::source_validation::collect_v1_core_named_calls_body(body, &names, &mut calls);
    if calls.is_empty() {
        return Ok(0);
    }
    if outer.first_callable_context.is_some() || outer.public_callable_context.is_some()
        || outer.saved_project_sources.is_some() || outer.logic_source_scopes.is_some()
        || outer.temporary_registration.is_some() || outer.nominal_source_registration.is_some()
    {
        return Err("E_ASSERTION_CALL_OWNER: 등록된 작품 정의에는 기존 등록 소유 문맥이 필요합니다".to_owned());
    }
    let program = &outer.program;
    let plan = outer.numeric_constraint_plan.as_deref()
        .ok_or("E_ASSERTION_CALL_OWNER: 바깥 정의의 정적 타입 계획이 없습니다")?;
    let mut definitions = BTreeSet::new();
    for TopLevelItem::SeedDef(seed) in &program.items {
        if seed.callable_surface_names().iter().any(|name| calls.contains(name)) {
            let closure = crate::function_call_graph::FunctionGraphs::closed_source_definitions(program, seed, plan)?;
            definitions.extend(closure);
        }
    }
    if definitions.is_empty() {
        return Err("E_ASSERTION_CALL_OWNER: 실제 원문 함수 선언을 확인할 수 없습니다".to_owned());
    }
    // The detached body receives the exact closed declaration spans. It
    // never receives outer root statements, captured values or registration.
    for TopLevelItem::SeedDef(seed) in &program.items {
        if definitions.contains(&seed.id) {
            let text = program.origin.source.get(seed.span.start..seed.span.end)
                .ok_or("E_ASSERTION_CALL_OWNER: 실제 원문 함수 선언의 바이트 범위가 없습니다")?;
            source.push('\n');
            source.push_str(text);
        }
    }
    Ok(definitions.len())
}

pub(super) fn extract_assertion_body_source(canon: &str) -> Option<String> {
    let start = canon.find('{')?;
    let end = canon.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(canon[start + 1..end].to_string())
}

pub(super) enum AssertionEvaluation {
    Passed,
    Rejected(String),
    Fault(String),
}

impl<'a> EvalContext<'a> {
    pub(super) fn resolve_named_assertion(
        &self,
        locals: &ValueBindings,
        name: &str,
    ) -> Option<Assertion> {
        if let Some(Value::Assertion(assertion)) = locals.get(name) {
            return Some(assertion.clone());
        }
        if let Some(Value::Assertion(assertion)) = self.resources.get(name) {
            return Some(assertion.clone());
        }
        if let Some(Value::Assertion(assertion)) = self.defaults.get(name) {
            return Some(assertion.clone());
        }
        None
    }

    pub(super) fn eval_state_machine_transition_checks(
        &mut self,
        locals: &ValueBindings,
        machine: &StateMachine,
        from: &str,
        to: &str,
    ) -> Result<(), EvalError> {
        if machine.on_transition_checks.is_empty() {
            return Ok(());
        }
        let bindings = build_state_machine_transition_bindings(from, to);
        for check_name in &machine.on_transition_checks {
            let assertion = self
                .resolve_named_assertion(locals, check_name)
                .ok_or_else(|| {
                    EvalError::from(format!(
                        "E_STATE_TRANSITION_CHECK_UNRESOLVED: {}",
                        check_name
                    ))
                })?;
            match self.eval_assertion_outcome(&assertion, bindings.clone()) {
                AssertionEvaluation::Passed => {}
                AssertionEvaluation::Rejected(message) | AssertionEvaluation::Fault(message) => {
                    self.emit_assertion_failure(&assertion, message);
                    return Err(format!("E_STATE_TRANSITION_CHECK_FAILED: {}", check_name).into());
                }
            }
        }
        Ok(())
    }

    pub(super) fn eval_state_machine_guard(
        &mut self,
        locals: &ValueBindings,
        guard_name: &str,
        bindings: &HashMap<String, Value>,
    ) -> Result<bool, EvalError> {
        let assertion = self
            .resolve_named_assertion(locals, guard_name)
            .ok_or_else(|| {
                EvalError::from(format!(
                    "E_STATE_TRANSITION_GUARD_UNRESOLVED: {}",
                    guard_name
                ))
            })?;
        match self.eval_assertion_outcome(&assertion, bindings.clone()) {
            AssertionEvaluation::Passed => Ok(true),
            AssertionEvaluation::Rejected(_) => Ok(false),
            // A malformed or unresolved guard is not a normal `false` guard
            // result.  Keep the established fail-closed diagnostic family
            // rather than introducing a new public diagnostic spelling here.
            AssertionEvaluation::Fault(_) => Err(EvalError::from(format!(
                "E_STATE_TRANSITION_GUARD_REJECTED: {}",
                guard_name
            ))),
        }
    }

    pub(super) fn eval_state_machine_transition_action(
        &mut self,
        action_name: &str,
        bindings: &HashMap<String, Value>,
    ) -> Result<(), EvalError> {
        let seed = self
            .program
            .functions
            .get(action_name)
            .ok_or_else(|| {
                EvalError::from(format!(
                    "E_STATE_TRANSITION_ACTION_UNRESOLVED: {}",
                    action_name
                ))
            })?
            .clone();
        let args = state_machine_transition_action_args(&seed, bindings)?;
        let mut child = EvalContext {
            compatibility_lifecycle:self.compatibility_lifecycle.clone(),
            active_function_graph:self.active_function_graph.clone(),
            source_root_values:Rc::new(RefCell::new(self.source_root_values.borrow().clone())),
            active_function_sources:self.active_function_sources.clone(),
            explicit_nfc_provenance: self.explicit_nfc_provenance.clone(),
            result_emissions: self.result_emissions.clone(),
            program: self.program,
            source_span_cache: Rc::clone(&self.source_span_cache),
            contract_condition_spans: self.contract_condition_spans.clone(),
            subject_stage:self.subject_stage.as_ref().map(Rc::clone),
            tuple_type_plan: Rc::clone(&self.tuple_type_plan),
            world: self.world,
            defaults: self.defaults,
            param_overrides: self.param_overrides,
            resources: self.resources.clone(),
            input: self.input,
            logical_input: self.logical_input.clone(),
            source_read_scope: None,
            control_pressed: self.control_pressed,
            control_released: self.control_released,
            input_reads: Rc::clone(&self.input_reads),
            patch_ops: self.patch_ops.clone(),
            guard_rejected: false,
            aborted: false,
            short_promise_abort: None,
            promise_values: Default::default(),
            cancelled_outputs: Vec::new(),
            current_seed_name: self.current_seed_name.clone(),
            pure_seed_depth: self.pure_seed_depth,
            active_callable_name: self.active_callable_name.clone(),
            project_entry_seed: self.project_entry_seed,
            work_end_requested: false,
            start_occurrences: None,
            invocation_ordinal: self.invocation_ordinal,
            result_place_frames: self.result_place_frames.clone(),
            current_owner_identity: self.current_owner_identity.clone(),
            pending_async_signals: self.pending_async_signals.clone(),
            async_outbox: self.async_outbox.clone(),
            async_wait_receipts: self.async_wait_receipts.clone(),
            rng_state: self.rng_state,
            flow_stack: self.flow_stack.clone(),
            tick_id: self.tick_id,
            const_scopes: self.const_scopes.clone(),
            binding_type_scopes: self.binding_type_scopes.clone(),
            completed_storage_producer: None,
            local_body_scopes: Vec::new(),
            pending_top_level_decl_names: self.pending_top_level_decl_names.clone(),
            factor_route_counts: self.factor_route_counts.clone(),
            factor_bits_total: self.factor_bits_total,
            factor_bits_min: self.factor_bits_min,
            factor_bits_max: self.factor_bits_max,
            public_observations: self.public_observations.clone(),
            root_program_active: self.root_program_active,
            derived_initialized: self.derived_initialized,
            display_outputs: self.display_outputs.clone(),
            root_binding_types: self.root_binding_types.clone(),
            sum_definitions: self.sum_definitions.clone(),
            sum_pattern_bindings: self.sum_pattern_bindings.clone(),
            project_asset_registry: self.project_asset_registry,
            source_bound_binary_assets: self.source_bound_binary_assets,
            work_cost: Rc::clone(&self.work_cost),
            live_slice: self.live_slice,
            slice_source: std::cell::OnceCell::new(),
            internal_dispatch: self.internal_dispatch.clone(),
        };
        child.eval_seed(&seed, args)?;
        if child.aborted || child.guard_rejected {
            return Err(EvalError::from(format!(
                "E_STATE_TRANSITION_ACTION_ABORTED: {}",
                action_name
            )));
        }
        self.resources = child.resources;
        self.patch_ops = child.patch_ops;
        self.rng_state = child.rng_state;
        self.const_scopes = child.const_scopes;
        self.binding_type_scopes = child.binding_type_scopes;
        self.factor_route_counts = child.factor_route_counts;
        self.factor_bits_total = child.factor_bits_total;
        self.factor_bits_min = child.factor_bits_min;
        self.factor_bits_max = child.factor_bits_max;
        self.public_observations = child.public_observations;
        self.explicit_nfc_provenance = child.explicit_nfc_provenance;
        self.display_outputs = child.display_outputs;
        self.root_binding_types = child.root_binding_types;
        self.result_emissions = child.result_emissions;
        self.pending_async_signals = child.pending_async_signals;
        self.async_outbox = child.async_outbox;
        self.async_wait_receipts = child.async_wait_receipts;
        self.internal_dispatch = child.internal_dispatch;
        Ok(())
    }

    pub(super) fn apply_state_machine_transition(
        &mut self,
        locals: &ValueBindings,
        machine: &StateMachine,
        transition: &StateTransition,
    ) -> Result<(), EvalError> {
        let bindings = build_state_machine_transition_bindings(&transition.from, &transition.to);
        let mut child = EvalContext {
            compatibility_lifecycle:self.compatibility_lifecycle.clone(),
            active_function_graph:self.active_function_graph.clone(),
            source_root_values:Rc::new(RefCell::new(self.source_root_values.borrow().clone())),
            active_function_sources:self.active_function_sources.clone(),
            explicit_nfc_provenance: self.explicit_nfc_provenance.clone(),
            result_emissions: self.result_emissions.clone(),
            program: self.program,
            source_span_cache: Rc::clone(&self.source_span_cache),
            contract_condition_spans: self.contract_condition_spans.clone(),
            // Keep subject allocation and retirement tentative until the
            // action and all transition checks have succeeded.
            subject_stage:self.subject_stage.as_ref().map(|stage|Rc::new(RefCell::new(stage.borrow().clone()))),
            tuple_type_plan: Rc::clone(&self.tuple_type_plan),
            world: self.world,
            defaults: self.defaults,
            param_overrides: self.param_overrides,
            resources: self.resources.clone(),
            input: self.input,
            logical_input: self.logical_input.clone(),
            source_read_scope: None,
            control_pressed: self.control_pressed,
            control_released: self.control_released,
            patch_ops: self.patch_ops.clone(),
            input_reads: Rc::clone(&self.input_reads),
            guard_rejected: self.guard_rejected,
            aborted: false,
            short_promise_abort: None,
            promise_values: Default::default(),
            cancelled_outputs: Vec::new(),
            current_seed_name: self.current_seed_name.clone(),
            pure_seed_depth: self.pure_seed_depth,
            active_callable_name: self.active_callable_name.clone(),
            project_entry_seed: self.project_entry_seed,
            work_end_requested: false,
            start_occurrences: None,
            invocation_ordinal: self.invocation_ordinal,
            result_place_frames: self.result_place_frames.clone(),
            current_owner_identity: self.current_owner_identity.clone(),
            pending_async_signals: self.pending_async_signals.clone(),
            async_outbox: self.async_outbox.clone(),
            async_wait_receipts: self.async_wait_receipts.clone(),
            rng_state: self.rng_state,
            flow_stack: self.flow_stack.clone(),
            tick_id: self.tick_id,
            const_scopes: self.const_scopes.clone(),
            binding_type_scopes: self.binding_type_scopes.clone(),
            completed_storage_producer: None,
            local_body_scopes: Vec::new(),
            pending_top_level_decl_names: self.pending_top_level_decl_names.clone(),
            factor_route_counts: self.factor_route_counts.clone(),
            factor_bits_total: self.factor_bits_total,
            factor_bits_min: self.factor_bits_min,
            factor_bits_max: self.factor_bits_max,
            public_observations: self.public_observations.clone(),
            root_program_active: self.root_program_active,
            derived_initialized: self.derived_initialized,
            display_outputs: self.display_outputs.clone(),
            root_binding_types: self.root_binding_types.clone(),
            sum_definitions: self.sum_definitions.clone(),
            sum_pattern_bindings: self.sum_pattern_bindings.clone(),
            project_asset_registry: self.project_asset_registry,
            source_bound_binary_assets: self.source_bound_binary_assets,
            work_cost: Rc::clone(&self.work_cost),
            live_slice: self.live_slice,
            slice_source: std::cell::OnceCell::new(),
            internal_dispatch: self.internal_dispatch.clone(),
        };
        if let Some(action_name) = &transition.action_name {
            child.eval_state_machine_transition_action(action_name, &bindings)?;
        }
        child.eval_state_machine_transition_checks(
            locals,
            machine,
            &transition.from,
            &transition.to,
        )?;
        if let (Some(parent), Some(staged)) = (&self.subject_stage, &child.subject_stage) {
            *parent.borrow_mut() = staged.borrow().clone();
        }
        self.resources = child.resources;
        self.patch_ops = child.patch_ops;
        self.guard_rejected = child.guard_rejected;
        self.rng_state = child.rng_state;
        self.const_scopes = child.const_scopes;
        self.binding_type_scopes = child.binding_type_scopes;
        self.factor_route_counts = child.factor_route_counts;
        self.factor_bits_total = child.factor_bits_total;
        self.factor_bits_min = child.factor_bits_min;
        self.factor_bits_max = child.factor_bits_max;
        self.public_observations = child.public_observations;
        self.explicit_nfc_provenance = child.explicit_nfc_provenance;
        self.display_outputs = child.display_outputs;
        self.pending_async_signals = child.pending_async_signals;
        self.result_emissions = child.result_emissions;
        self.async_outbox = child.async_outbox;
        self.async_wait_receipts = child.async_wait_receipts;
        self.internal_dispatch = child.internal_dispatch;
        Ok(())
    }

    pub(super) fn emit_state_machine_transition(
        &mut self,
        from: &str,
        to: &str,
        guard_name: Option<&str>,
        action_name: Option<&str>,
    ) {
        let origin = self
            .current_seed_name
            .as_ref()
            .map(|name| format!("seed:{}", name))
            .unwrap_or_else(|| "#system:ddn".to_string());
        let event = DiagEvent {
            madi: self.tick_id,
            seq: 0,
            fault_id: "STATE_TRANSITION".to_string(),
            rule_id: "L1-STATE-01".to_string(),
            reason: "STATE_TRANSITION".to_string(),
            sub_reason: Some("NEXT".to_string()),
            mode: None,
            contract_kind: None,
            origin: origin.clone(),
            targets: vec![origin],
            sam_hash: None,
            source_span: None,
            expr: Some(ExprTrace {
                tag: format!("state_transition:{}->{}", from, to),
                text: Some(format!(
                    "guard={};action={}",
                    guard_name.unwrap_or("-"),
                    action_name.unwrap_or("-")
                )),
            }),
            message: Some(format!("상태 전이: {} -> {}", from, to)),
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::Diag { event },
            targets: Vec::new(),
        });
    }

    pub(super) fn eval_assertion_outcome(
        &mut self,
        assertion: &Assertion,
        bindings: HashMap<String, Value>,
    ) -> AssertionEvaluation {
        self.eval_assertion_outcome_with_types(assertion, bindings, None)
    }

    fn eval_assertion_outcome_with_types(
        &mut self,
        assertion: &Assertion,
        bindings: HashMap<String, Value>,
        input_types: Option<&BTreeMap<String, TypeRef>>,
    ) -> AssertionEvaluation {
        if let Some((left, right)) = parse_symbolic_equivalence_assertion(&assertion.body_source) {
            return match verify_symbolic_assertion(&left, &right) {
                Ok(true) => AssertionEvaluation::Passed,
                Ok(false) => AssertionEvaluation::Rejected(
                    "세움 symbolic equivalence proof failed".to_string(),
                ),
                Err(message) => AssertionEvaluation::Fault(message),
            };
        }
        if let Some((left, right)) = parse_symbolic_relation_assertion(&assertion.body_source) {
            let solve_bindings = match solve_bindings_from_hashmap(&bindings) {
                Ok(bindings) => bindings,
                Err(error) => return AssertionEvaluation::Fault(error.message()),
            };
            let left_text = match relation_formula_text(&left) {
                Ok(text) => text,
                Err(error) => return AssertionEvaluation::Fault(error.message()),
            };
            let right_text = match relation_formula_text(&right) {
                Ok(text) => text,
                Err(error) => return AssertionEvaluation::Fault(error.message()),
            };
            return match ddonirang_symbolic::relation_holds(
                &left_text,
                &right_text,
                &solve_bindings,
            ) {
                Ok(true) => AssertionEvaluation::Passed,
                Ok(false) => {
                    AssertionEvaluation::Rejected("세움 relation assertion failed".to_string())
                }
                Err(error) => {
                    AssertionEvaluation::Fault(symbolic_formula_error("equiv", error).message())
                }
            };
        }
        let assertion_owner = match input_types.map(|types| prepare_v25_assertion(assertion, types, self.program)).transpose() {
            Ok(owner) => owner,
            Err(message) => return AssertionEvaluation::Fault(message),
        };
        let body = if let Some((_, body)) = &assertion_owner {
            body.clone()
        } else {
            match parse_assertion_body(assertion) {
                Ok(body) => body,
                Err(error) => return AssertionEvaluation::Fault(error.message()),
            }
        };
        let mut child = EvalContext {
            compatibility_lifecycle:self.compatibility_lifecycle.clone(),
            active_function_graph: if assertion_owner.is_some() { None } else { self.active_function_graph.clone() },
            source_root_values:Rc::new(RefCell::new(self.source_root_values.borrow().clone())),
            active_function_sources: if assertion_owner.is_some() { Default::default() } else { self.active_function_sources.clone() },
            program: assertion_owner.as_ref().map_or(self.program, |(owner, _)| owner),
            result_emissions: Default::default(),
            source_span_cache: if assertion_owner.is_some() { Default::default() } else { Rc::clone(&self.source_span_cache) },
            contract_condition_spans: if assertion_owner.is_some() { None } else { self.contract_condition_spans.clone() },
            subject_stage:self.subject_stage.as_ref().map(Rc::clone),
            tuple_type_plan: if assertion_owner.is_some() { Default::default() } else { Rc::clone(&self.tuple_type_plan) },
            world: self.world,
            defaults: self.defaults,
            param_overrides: self.param_overrides,
            resources: self.resources.clone(),
            input: self.input,
            logical_input: self.logical_input.clone(),
            source_read_scope: None,
            control_pressed: self.control_pressed,
            control_released: self.control_released,
            patch_ops: PatchLog::default(),
            input_reads: Rc::clone(&self.input_reads),
            guard_rejected: false,
            aborted: false,
            short_promise_abort: None,
            promise_values: Default::default(),
            cancelled_outputs: Vec::new(),
            current_seed_name: self.current_seed_name.clone(),
            pure_seed_depth: self.pure_seed_depth,
            active_callable_name: self.active_callable_name.clone(),
            project_entry_seed: self.project_entry_seed,
            work_end_requested: false,
            start_occurrences: None,
            invocation_ordinal: self.invocation_ordinal,
            result_place_frames: self.result_place_frames.clone(),
            current_owner_identity: self.current_owner_identity.clone(),
            pending_async_signals: self.pending_async_signals.clone(),
            async_outbox: self.async_outbox.clone(),
            async_wait_receipts: self.async_wait_receipts.clone(),
            rng_state: self.rng_state,
            flow_stack: self.flow_stack.clone(),
            tick_id: self.tick_id,
            const_scopes: self.const_scopes.clone(),
            binding_type_scopes: self.binding_type_scopes.clone(),
            completed_storage_producer: None,
            local_body_scopes: Vec::new(),
            pending_top_level_decl_names: self.pending_top_level_decl_names.clone(),
            factor_route_counts: self.factor_route_counts.clone(),
            factor_bits_total: self.factor_bits_total,
            factor_bits_min: self.factor_bits_min,
            factor_bits_max: self.factor_bits_max,
            public_observations: Vec::new(),
            root_program_active: self.root_program_active,
            derived_initialized: self.derived_initialized,
            explicit_nfc_provenance: Vec::new(),
            display_outputs: Vec::new(),
            root_binding_types: self.root_binding_types.clone(),
            sum_definitions: self.sum_definitions.clone(),
            sum_pattern_bindings: self.sum_pattern_bindings.clone(),
            project_asset_registry: self.project_asset_registry,
            source_bound_binary_assets: self.source_bound_binary_assets,
            work_cost: Rc::clone(&self.work_cost),
            live_slice: self.live_slice,
            slice_source: std::cell::OnceCell::new(),
            internal_dispatch: self.internal_dispatch.clone(),
        };
        let mut locals = ValueBindings::from(bindings);
        match child.eval_body(&mut locals, &body) {
            Ok(_) if !child.aborted => AssertionEvaluation::Passed,
            Ok(_) => AssertionEvaluation::Rejected("세움 살피기가 실패했습니다".to_string()),
            Err(error) => AssertionEvaluation::Fault(error.message()),
        }
    }

    pub(super) fn eval_assertion(
        &mut self,
        assertion: &Assertion,
        bindings: HashMap<String, Value>,
        input_types: Option<&BTreeMap<String, TypeRef>>,
    ) -> Result<Value, EvalError> {
        match self.eval_assertion_outcome_with_types(assertion, bindings, input_types) {
            AssertionEvaluation::Passed => Ok(Value::Bool(true)),
            AssertionEvaluation::Rejected(message) => {
                self.emit_assertion_failure(assertion, message);
                Ok(Value::Bool(false))
            }
            AssertionEvaluation::Fault(message) => Err(message.into()),
        }
    }

    pub(super) fn emit_assertion_failure(&mut self, assertion: &Assertion, message: String) {
        let origin = self
            .current_seed_name
            .as_ref()
            .map(|name| format!("seed:{}", name))
            .unwrap_or_else(|| "#system:ddn".to_string());
        let event = DiagEvent {
            madi: self.tick_id,
            seq: 0,
            fault_id: "ASSERTION_FAILED".to_string(),
            rule_id: "L1-ASSERT-01".to_string(),
            reason: "ASSERTION_FAILED".to_string(),
            sub_reason: Some("CHECK_FAILED".to_string()),
            mode: None,
            contract_kind: None,
            origin: origin.clone(),
            targets: vec![origin],
            sam_hash: None,
            source_span: None,
            expr: Some(ExprTrace {
                tag: "assertion:check".to_string(),
                text: Some(assertion.canon.clone()),
            }),
            message: Some(message),
        };
        self.patch_ops.push(PatchOp::EmitSignal {
            signal: Signal::Diag { event },
            targets: Vec::new(),
        });
    }
}


#[cfg(test)]
mod rd448_subject_transaction_tests {
    use super::*;

    #[test]
    fn rd448_legacy_transition_preserves_subject_stage_until_all_checks_pass() {
        let source = r#"
병사:임자 := { 이름:글. }.
조치:움직씨 := {
    철수:병사 := (이름="철수")인 병사.
    "행동" 보여주기.
}.
7 보여주기.
"#;
        let mut program = DdnProgram::from_supported_source_profile_with_mode(
            source, "rd448-subject-transition.ddn", ParseMode::Strict, SupportedSourceProfile::V1CoreV25,
        ).unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let stage = Rc::new(RefCell::new(program.temporary_subject_bootstrap.clone().unwrap()));
        ctx.subject_stage = Some(Rc::clone(&stage));
        let mut locals = ValueBindings::default();
        ctx.eval_stmt(&mut locals, &program.program.root_stmts[0]).unwrap();
        let before = stage.borrow().committed_snapshot().unwrap();
        let before_ops = ctx.patch_ops.clone().into_owned();
        let before_outputs = ctx.display_outputs.clone();
        let transition = StateTransition {
            from:"닫힘".into(), to:"열림".into(), guard_name:None, action_name:Some("조치".into()),
        };
        let mut machine = StateMachine {
            states:vec!["닫힘".into(),"열림".into()],initial:"닫힘".into(),
            transitions:vec![transition.clone()],on_transition_checks:vec!["없는검사".into()],
        };
        let error = ctx.apply_state_machine_transition(&locals, &machine, &transition).unwrap_err();
        assert!(error.message().contains("E_STATE_TRANSITION_CHECK_UNRESOLVED"), "{error:?}");
        assert!(stage.borrow().committed_snapshot().unwrap() == before,
            "failed transition leaked a subject allocation into its parent stage");
        assert_eq!(ctx.patch_ops.clone().into_owned(), before_ops);
        assert_eq!(ctx.display_outputs, before_outputs);
        machine.on_transition_checks.clear();
        ctx.apply_state_machine_transition(&locals, &machine, &transition).unwrap();
        assert!(stage.borrow().committed_snapshot().unwrap() != before);
        assert!(ctx.patch_ops.len() > before_ops.len());
    }
}
