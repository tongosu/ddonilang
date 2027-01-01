//! Runner lifecycle and per-madi execution; implementations moved unchanged.
use super::*;
use super::expression_execution::{SealedEvaluatorPause, SeedSliceOutcome};

#[derive(Clone, Copy)]
enum MadiHandoff<'a> {
    Local,
    Poll { resume: Option<&'a SealedEvaluatorPause> },
}

impl<'a> MadiHandoff<'a> {
    fn resume(self) -> Option<&'a SealedEvaluatorPause> {
        match self {
            Self::Local => None,
            Self::Poll { resume } => resume,
        }
    }
}

enum PreparedMadiProgress {
    Complete(PreparedDdnUpdate),
    Paused(SealedEvaluatorPause),
}

fn encode_host_bindings(
    defaults: &HashMap<String, Value>, params: Option<&BTreeMap<String, Value>>,
) -> Result<Vec<u8>, crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1> {
    use crate::unit_wire::resumable_complete_state::{encode_paused_locals_supply, FrameLocalValues};
    use super::value_bridge::save_paused_runtime_value;
    let default_rows = defaults.iter().map(|(key, value)| Ok((key.clone(), save_paused_runtime_value(value)?)))
        .collect::<Result<FrameLocalValues, crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1>>()?;
    let parameter_rows = params.into_iter().flat_map(|values| values.iter())
        .map(|(key, value)| Ok((key.clone(), save_paused_runtime_value(value)?)))
        .collect::<Result<FrameLocalValues, crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1>>()?;
    encode_paused_locals_supply(&[default_rows, parameter_rows])
}

// Legacy execution already selects the compiled 매틱 body when the implicit
// 매마디 entry is absent. The write plan must use that same declaration owner.
fn implicit_update_seed<'a>(program: &'a DdnProgram, requested: &str) -> Option<&'a SeedDef> {
    program.functions.get(requested).or_else(|| {
        if requested == "매마디" {
            program.functions.get("매틱")
        } else {
            None
        }
    })
}

fn compile_runner_tuple_plan(
    program: &DdnProgram,
    requested: &str,
    named_entry_after_definitions: bool,
) -> crate::tuple_saved_type_plan::TupleSavedTypePlan {
    let entry = if !named_entry_after_definitions && program.root_stmts.is_empty() {
        implicit_update_seed(program, requested)
            .map_or(requested, |seed| seed.canonical_name.as_str())
    } else {
        requested
    };
    crate::tuple_saved_type_plan::TupleSavedTypePlan::compile(
        &program.program,
        Some(entry),
        !named_entry_after_definitions,
        &program.top_level_decl_names,
        &program.record_schemas,
        program.numeric_constraint_plan.as_deref(),
        &program.nominal_type_ids(),
    )
}

impl DdnRunner {
    #[cfg(feature = "wasm")]
    pub(crate) fn ordinary_scalar_restore_plan(&self) -> Option<SavedTupleRestorePlan> {
        if self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25
            || self.program.sealed_project_sources().is_some() { return None; }
        Some(SavedTupleRestorePlan {
            plan: self.tuple_type_plan.as_ref().clone(),
            source_records: Vec::new(),
            allows_work_end: false,
            ordinary_scalar_only: true,
        })
    }

    pub(crate) fn saved_tuple_restore_plan(&self) -> Option<SavedTupleRestorePlan> {
        let saved = self.program.sealed_project_sources()?;
        if !self.named_entry_after_definitions || self.update_name != saved.entry_declaration().name() { return None; }
        let nominals = self.program.nominal_type_ids();
        let source_records = self.program.record_schemas.keys().filter_map(|name| {
            ddonirang_lang::runtime::record_type_identity(&TypeRef::Named(name.clone()), &self.program.record_schemas)
                .ok().map(|kind| crate::tuple_saved_type_plan::resolve_nominal_type(&kind, &nominals))
        }).collect();
        Some(SavedTupleRestorePlan {
            plan: crate::tuple_saved_type_plan::TupleSavedTypePlan::compile(
                &self.program.program, Some(&self.update_name), false, &self.program.top_level_decl_names, &self.program.record_schemas,
                self.program.numeric_constraint_plan.as_deref(), &nominals),
            source_records,
            ordinary_scalar_only: false,
            allows_work_end: self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                && self.program.program.origin.has_work_end_request,
        })
    }

    #[cfg(feature = "wasm")]
    // A direct public read of an explicit parameter can supply a replay
    // candidate. Bind it to the original declaration, not just its label.
    pub(crate) fn direct_parameter_observations(&self) -> HashMap<String, String> {
        let mut found = HashMap::new();
        let mut blocks = vec![self.program.program.root_stmts.as_slice()];
        for seed in self.program.functions.values() {
            if let Some(body) = &seed.body {
                blocks.push(&body.stmts);
            }
        }
        while let Some(stmts) = blocks.pop() {
            for stmt in stmts {
                match stmt {
                    Stmt::Hook { body, .. } => blocks.push(&body.stmts),
                    Stmt::If { then_body, else_body, .. } => {
                        blocks.push(&then_body.stmts);
                        if let Some(body) = else_body { blocks.push(&body.stmts); }
                    }
                    Stmt::PublicObservation { fields, .. } => {
                        for field in fields {
                            let ddonirang_lang::ExprKind::Var(name) = &field.value.kind else { continue };
                            if name != &field.name || !self.has_parameter_target(name) { continue; }
                            if let Ok((source_ref, _, _)) = self.program.public_observation_source_ref(field.id) {
                                found.insert(source_ref, name.clone());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        found
    }

    pub(crate) fn has_parameter_target(&self, key: &str) -> bool {
        self.program.top_level_decl_names.contains(key)
            || self.param_number_kind(key).is_some()
    }

    /// The number kind that the source gives a name, and whether its
    /// declaration writes that kind.
    #[cfg_attr(not(feature = "wasm"), allow(dead_code))]
    pub(crate) fn param_number_kind(&self, name: &str) -> Option<(String, bool)> {
        let update = self.program.functions.get(&self.update_name)
            .and_then(|seed| seed.body.as_ref()).map(|body| body.stmts.as_slice()).unwrap_or(&[]);
        for stmt in self.program.root_stmts.iter().chain(update.iter()) {
            let Stmt::DeclBlock { items, .. } = stmt else { continue };
            for item in items.iter().filter(|item| item.name == name && self.program.top_level_decl_names.contains(&item.name)) {
                if let TypeRef::Named(kind) = &item.type_ref {
                    return Some((ddonirang_lang::stdlib::canonicalize_type_alias(kind).to_owned(), true));
                }
            }
        }
        match self.tuple_type_plan.expected(name)? {
            ddonirang_core::platform::RecordFieldType::Named { name } => Some((name.clone(), false)),
            _ => None,
        }
    }

    pub(crate) fn validate_persisted_records(&self, world: &NuriWorld) -> Result<(), String> {
        world.validate_typed_resource_lanes().map_err(|reason|
            format!("E_RESOURCE_SNAPSHOT_INVALID: {reason}"))?;
        self.validate_derived_world(world,false)?;
        // The shared parser places top-level chaebi declarations in the
        // update body's prefix. Local declarations of other callables do not
        // constrain world resources and must not be collected here.
        let update_stmts = self.program.functions.get(&self.update_name)
            .and_then(|seed| seed.body.as_ref())
            .map(|body| body.stmts.as_slice()).unwrap_or(&[]);
        for (name, value) in world.resource_value_iter() {
            // Rows written by `보여주기` hold only whole numbers and texts, which
            // every check below accepts. Rebuilding all of them each madi made
            // a long run cost the square of its lines.
            if name == "output_log" && !self.program.top_level_decl_names.contains(name)
                && matches!(value, ddonirang_core::platform::ResourceValue::List(rows)
                    if rows.iter().all(|row| crate::output_display::plain_log_row(row).is_some())) {
                continue;
            }
            if crate::unit_wire::saved_resource_contains_tuple(value) {
                // Live madis use the current compiler-owned program. The
                // separate restore boundary requires SavedTupleRestorePlan.
                if self.tuple_type_plan.equation_result(&name) {
                    equation_saved_value::validate_saved(&value)?;
                } else if (self.tuple_type_plan.written_without_kind(&name) || name == super::BOGAE_DRAWLIST_RESOURCE)
                    && crate::unit_wire::saved_exact_only_in_entries(&value) {
                    // Each entry of a 짝맞춤 carries its own exact kind. So does each
                    // entry of a drawn shape, whose 나눔수 position stays exact.
                } else {
                let kind = self.tuple_type_plan.expected(&name).ok_or("E_TUPLE_PERSISTENCE_UNBOUND: 현재 원문의 유일한 위치씨 결속이 필요합니다")?;
                crate::unit_wire::validate_saved_value_type(&value, kind)
                    .map_err(|_| "E_TUPLE_PERSISTENCE_UNBOUND: 현재 원문의 위치씨와 세계 값이 다릅니다".to_owned())?;
                }
            }
            // This public world boundary precedes candidate/input mutation.
            // Validate while converting, without decoding admitted Tensor
            // values twice or turning a malformed carrier into a missing value.
            let restored = super::value_bridge::try_value_from_resource_value(&value)?;
            ddonirang_lang::runtime::validate_record_tree(&restored).map_err(|detail|
                type_mismatch_error(&name, &detail.expected, &detail.actual).to_string())?;
            for stmt in self.program.root_stmts.iter().chain(update_stmts.iter()) {
                if let Stmt::DeclBlock { items, .. } = stmt {
                    for item in items.iter().filter(|item| item.name == name
                        && self.program.top_level_decl_names.contains(&item.name)) {
                        if matches!(&restored, Value::Record { .. }|Value::NominalValueV1(_)|Value::SubjectHandleV1(_)) ||
                            matches!(&item.type_ref, TypeRef::Named(owner) if self.program.record_schemas.contains_key(owner)
                                || owner=="글" || owner=="참거짓") {
                            self.program.check_value_type(&restored,&item.type_ref)
                                .map_err(|detail| type_mismatch_error(&name, &detail.expected, &detail.actual).to_string())?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn new(program: DdnProgram, update_name: &str) -> Self {
        let temporary_subject_bootstrap = program.temporary_subject_bootstrap.as_ref()
            .map(crate::unit_wire::subject_execution::SubjectExecutionStage::for_new_temporary_runner);
        let tuple_type_plan = Rc::new(compile_runner_tuple_plan(&program, update_name, false));
        Self {
            subject_bootstrap:temporary_subject_bootstrap,
            capture_contract_conditions: false,
            coalesce_logical_cells: false,
            final_cells_for_step: false,
            tuple_type_plan,
            program,
            update_name: update_name.to_string(),
            named_entry_after_definitions: false,
            bogae_activation_requested: false,
            bogae_entry: None,
            authored_bogae: None,
            authored_bogae_archive_digest: None,
            bogae_history: crate::bogae_time::SceneHistory::default(),
            table_selection_history: None,
            prev_keys_pressed: 0,
            project_asset_registry: None,
            source_bound_binary_assets: None,
            work_cost: Rc::new(RefCell::new(WorkCostMeter::default())),
            ordinary_slice_budget: None,
            ordinary_pending_pause: None,
            ordinary_pause_parent: None,
            ordinary_handed_off: false,
            async_queue_capacity: ddonirang_lang::DEFAULT_ASYNC_QUEUE_CAPACITY,
            internal_dispatch: InternalDdnRunnerDispatchState::default(),
            lifecycle_active:(None,None),
            lifecycle_pending:None,
            legacy_condition_edges: None,
        }
    }

    pub(crate) fn request_final_cells_for_step(&mut self, enabled: bool) {
        self.final_cells_for_step = enabled;
    }

    pub(crate) fn for_single_file_logical_input(mut self) -> Self {
        self.coalesce_logical_cells = true;
        self
    }

    pub(crate) fn enable_legacy_condition_hooks(&mut self) {
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25
            && self.program.root_stmts.iter().any(|stmt| matches!(stmt,
                Stmt::HookWhenBecomes { .. } | Stmt::HookWhile { .. }))
        {
            self.legacy_condition_edges = Some(BTreeSet::new());
        }
    }

    /// Count only explicit RD-445 owned named providers. Historical receive
    /// hooks never become providers merely because they have matching bodies.
    pub fn public_provider_source_ingress_count(&self) -> usize {
        let mut identities = std::collections::BTreeSet::new();
        for seed in self.program.functions.values().filter(|seed|matches!(&seed.seed_kind,
            SeedKind::Named(kind) if kind=="임자")) {
            if let Some(body)=&seed.body {
                for stmt in &body.stmts {
                    if let Stmt::Definition {id,reaction:Some(_),..}=stmt {
                        identities.insert((seed.id,*id));
                    }
                }
            }
        }
        identities.len()
    }

    /// Public run frontdoors activate views; low-level constructor evaluation
    /// remains separate and does not manufacture an activation request.
    pub fn with_bogae_activation(mut self) -> Self {
        self.bogae_activation_requested = true;
        self
    }

    /// Product frontdoors supply an explicit authored definition, not a name
    /// heuristic. Value type is checked before commit by projection admission.
    pub fn configure_bogae_entry(&mut self, name: &str) -> Result<(), String> {
        if self.authored_bogae.as_ref().is_some_and(|activation| activation.entry_definition() != Some(name)) {
            return Err("E_AUTHORED_BOGAE_ENTRY: 저장된 시작 정체를 다른 이름으로 덮어쓸 수 없습니다".into());
        }
        if !self.program.root_stmts.iter().any(|stmt| matches!(stmt,
            Stmt::Definition {name:defined,..} if defined == name)) {
            return Err("E_BOGAE_ENTRY_UNRESOLVED: 보개 시작에 적은 이름을 찾지 못했습니다. 처음에 보여 줄 보기나 보개짜임의 이름을 확인하세요".into());
        }
        self.bogae_entry = Some(name.to_owned());
        Ok(())
    }

    /// Only an explicitly authored, sealed project can supply permanent IDs.
    /// Admission is atomic and never creates an identity while executing.
    pub fn configure_authored_bogae(&mut self, artifact_json: &str) -> Result<(), String> {
        let origin = &self.program.program.origin;
        let activation = crate::authored_bogae::Activation::from_artifact(
            artifact_json, &origin.source, &origin.file_path)?;
        let project = crate::authored_project::open(artifact_json.as_bytes())?;
        let (_, _, project_start) = project.execution_source()?;
        // Check both independent entry authorities before modifying the runner.
        // A supplied graph start must not be replaced by a host-chosen function.
        if let Some(start) = &project_start {
            let seed = self.program.functions.get(start)
                .ok_or_else(|| "E_PROJECT_START_DEFINITION: 저장된 시작 정의가 없습니다".to_string())?;
            if !seed.params.is_empty() || seed.body.is_none() || seed.seed_kind != SeedKind::Umjikssi {
                return Err("E_PROJECT_START_SIGNATURE: 저장된 시작은 인자 없는 움직씨여야 합니다".into());
            }
            if self.named_entry_after_definitions && self.update_name != *start {
                return Err("E_PROJECT_START_OVERRIDE: 저장된 작품 시작을 덮어쓸 수 없습니다".into());
            }
        }
        if let Some(entry) = activation.entry_definition() {
            let entry = entry.to_owned();
            self.configure_bogae_entry(&entry)?;
        } else if self.bogae_entry.is_some() {
            return Err("E_AUTHORED_BOGAE_ENTRY: 명시 저장 시작이 없는 자료에 임시 시작을 덧붙일 수 없습니다".into());
        }
        if let Some(start) = project_start {
            self.configure_project_entry(&start)?;
        }
        self.authored_bogae_archive_digest = Some(<sha2::Sha256 as sha2::Digest>::digest(artifact_json.as_bytes()).into());
        self.authored_bogae = Some(activation);
        Ok(())
    }

    /// Formal work startup evaluates authored root definitions before calling
    /// the explicitly resolved entry. This is not an implicit source wrapper.
    pub fn with_named_entry_after_definitions(mut self) -> Self {
        self.named_entry_after_definitions = true;
        for stmt in &self.program.root_stmts {
            if let Stmt::Definition { name, .. } = stmt {
                self.program.top_level_decl_names.insert(name.clone());
            }
        }
        self.refresh_tuple_type_plan();
        self
    }

    pub fn configure_project_entry(&mut self, name: &str) -> Result<(), String> {
        let entry = self.program.functions.get(name)
            .ok_or_else(|| format!("E_PROJECT_START_DEFINITION: 시작 정의가 없습니다: {name}"))?;
        if !entry.params.is_empty() || entry.body.is_none() || !matches!(entry.seed_kind, SeedKind::Umjikssi) {
            return Err("E_PROJECT_START_SIGNATURE: 시작은 인자 없는 실행 가능한 정의여야 합니다".into());
        }
        self.update_name = name.to_owned();
        self.named_entry_after_definitions = true;
        for stmt in &self.program.root_stmts {
            if let Stmt::Definition { name, .. } = stmt {
                self.program.top_level_decl_names.insert(name.clone());
            }
        }
        self.refresh_tuple_type_plan();
        Ok(())
    }

    pub(super) fn refresh_tuple_type_plan(&mut self) {
        self.tuple_type_plan = Rc::new(compile_runner_tuple_plan(
            &self.program, &self.update_name, self.named_entry_after_definitions,
        ));
    }

    /// Product-internal typed registry injection for W1-C2 integration
    /// evidence. No parser, CLI, environment, config, WASM, or Workbench path
    /// calls this method.
    pub(crate) fn with_internal_reaction_provider_registry(
        mut self,
        registry: ReactionProviderRegistry<InternalReactionProgram>,
        execution_identity: ExecutionInstanceIdentity,
    ) -> Self {
        self.internal_dispatch.provider_registry = registry;
        self.internal_dispatch.execution_identity = execution_identity;
        self
    }

    /// Overrides internal graph reachability only for typed Rust integration
    /// evidence (diamond paths and worker permutations). It is not public DDN
    /// input and is deliberately absent from every product frontdoor.
    pub(crate) fn with_internal_provider_reachability(
        mut self,
        reached: Vec<ProviderRegistrationIdentity>,
    ) -> Self {
        self.internal_dispatch.reached_registration_override = Some(reached);
        self
    }

    pub(crate) fn with_internal_reaction_runtime(
        mut self,
        runtime: InternalTypedReactionRuntime,
    ) -> Self {
        self.internal_dispatch.runtime = runtime;
        self
    }

    pub(crate) fn internal_reaction_runtime(&self) -> &InternalTypedReactionRuntime {
        &self.internal_dispatch.runtime
    }

    pub(crate) fn last_internal_reaction_success(&self) -> Option<&InternalReactionSuccess> {
        self.internal_dispatch.last_success.as_ref()
    }

    pub(crate) fn internal_reaction_commit_events(&self) -> &[String] {
        &self.internal_dispatch.commit_events
    }

    pub(crate) fn internal_effect_sink_observations(&self) -> Vec<InternalEffectSinkObservation> {
        self.internal_dispatch
            .effect_sink_observations
            .as_ref()
            .clone()
    }

    pub(crate) fn internal_provider_registry_len(&self) -> usize {
        self.internal_dispatch.provider_registry.internal_len()
    }

    pub fn with_standard_resource_limits(mut self, limits: StandardResourceLimitsV1) -> Self {
        self.work_cost = Rc::new(RefCell::new(WorkCostMeter::new(limits)));
        self.ordinary_slice_budget = None;
        self.ordinary_pending_pause = None;
        self.ordinary_pause_parent = None;
        self.ordinary_handed_off = false;
        self
    }

    /// Internal product capacity hook. Capacity is a runtime contract input;
    /// full admission remains logical WAIT and never becomes drop/success.
    pub fn with_async_queue_capacity(mut self, capacity: usize) -> Self {
        assert!(capacity > 0, "async queue capacity must be non-zero");
        self.async_queue_capacity = capacity;
        if self.internal_dispatch.runtime.revision() == 0 {
            self.internal_dispatch.runtime =
                InternalTypedReactionRuntime::with_world_and_queue_capacity(
                    BTreeMap::new(),
                    capacity,
                );
        }
        self
    }

    #[cfg(test)]
    pub(crate) fn begin_work_slice(&self) -> Result<WorkSliceBudget, String> {
        let meter = self.work_cost.borrow();
        let budget = WorkSliceBudget::begin(&meter);
        budget.validate_live_execution(&meter).map_err(|error| error.to_string())?;
        Ok(budget)
    }

    // Ordinary callers retain the transaction while reopening checked evaluator
    // slices. Keep the budget across committed madi boundaries as well.
    fn ordinary_work_slice(&mut self) -> Result<Rc<WorkSliceBudget>, EvalError> {
        if self.ordinary_handed_off {
            return Err(EvalError::Lifecycle { code: "E_WORK_SLICE_HANDED_OFF", message: "넘긴 실행조각은 이전 실행기에서 실행할 수 없습니다".into() });
        }
        let meter = self.work_cost.borrow();
        let budget = self.ordinary_slice_budget.get_or_insert_with(|| Rc::new(WorkSliceBudget::begin(&meter)));
        budget.validate_live_execution(&meter)?;
        if budget.reached(&meter) {
            budget.renew(&meter);
        }
        Ok(Rc::clone(budget))
    }

    pub(crate) fn ordinary_slice_boundary_reached(&self) -> bool {
        self.ordinary_slice_budget.as_ref().is_some_and(|budget| self.reached_work_slice(budget))
    }

    pub(crate) fn reached_work_slice(&self, budget: &WorkSliceBudget) -> bool {
        budget.reached(&self.work_cost.borrow())
    }

    pub fn work_cost_receipt(&self) -> WorkCostReceipt {
        self.work_cost.borrow().receipt()
    }

    pub(crate) fn work_cost_meter_snapshot(&self) -> WorkCostMeter {
        self.work_cost.borrow().clone()
    }

    pub(crate) fn ordinary_slice_renewals(&self) -> u64 {
        self.ordinary_slice_budget.as_ref().map_or(0, |budget| budget.renewals())
    }

    /// Borrow the actual compiled source admission; no adapter-chosen tuple.
    pub(crate) fn sealed_execution_source_capture(&self) -> Option<&crate::source_snapshot_admission::SourceCapture> {
        self.program.sealed_source_capture()
    }

    pub(crate) fn saved_program_sources(&self) -> Option<&crate::project_revision_envelope_supply::VerifiedSavedV25Sources> {
        self.program.sealed_project_sources()
    }

    pub(crate) fn capture_contract_conditions(&mut self) {
        self.capture_contract_conditions = true;
    }

    #[cfg(feature = "wasm")]
    pub(crate) fn replay_control_source(&self) -> &str {
        &self.program.program.origin.source
    }

    pub(crate) fn uses_exact_runtime_source(&self, source: &str, path: &str) -> bool {
        let origin = &self.program.program.origin;
        origin.file_path == path && origin.source == source
    }

    /// Existing dispatch owner encoding, not a new resume identity issuer.
    pub(crate) fn execution_instance_owner_bytes(&self) -> &[u8] {
        self.internal_dispatch.execution_identity.as_str().as_bytes()
    }

    pub(crate) fn configured_saved_start(&self) -> Option<&str> {
        self.named_entry_after_definitions.then_some(self.update_name.as_str())
    }

    pub fn set_sealed_input_bytes(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        self.work_cost.borrow_mut().set_sealed_input_bytes(bytes)
    }

    pub fn set_result_artifact_bytes(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        self.work_cost.borrow_mut().set_result_artifact_bytes(bytes)
    }

    pub fn set_replay_capsule_bytes(&mut self, bytes: usize) -> Result<(), WorkCostFailure> {
        self.work_cost.borrow_mut().set_replay_capsule_bytes(bytes)
    }

    pub fn host_preflight_rejected(&self, fact: impl Into<String>) -> WorkCostFailure {
        self.work_cost.borrow().host_preflight_rejected(fact)
    }

    pub fn with_project_asset_registry(
        mut self,
        registry: Arc<gate0_registry::ProjectAssetRegistry>,
    ) -> Self {
        self.source_bound_binary_assets = None;
        self.project_asset_registry = Some(registry);
        self
    }

    pub fn set_project_asset_registry(
        &mut self,
        registry: Option<Arc<gate0_registry::ProjectAssetRegistry>>,
    ) {
        self.source_bound_binary_assets = None;
        self.project_asset_registry = registry;
    }

    /// Attach only bytes admitted for this exact program capture. Replacement
    /// fails closed; equal source text is not an execution-source capability.
    pub(crate) fn set_source_bound_binary_assets(&mut self, assets: Arc<crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets>) -> Result<(), String> {
        self.set_project_asset_registry(None);
        let capture = self.program.sealed_source_capture()
            .ok_or_else(|| "E_AUTHORED_BOGAE: 실제 원문 캡처 없는 그림 바이트는 실행에 연결하지 않습니다".to_string())?;
        if !assets.matches_source(assets.source_path(), capture) {
            return Err("E_AUTHORED_BOGAE: 그림 바이트와 실행 원문 판본이 다릅니다".to_string());
        }
        self.project_asset_registry = Some(assets.registry().clone());
        self.source_bound_binary_assets = Some(assets);
        Ok(())
    }

    pub fn run_update(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
    ) -> Result<DdnRunOutput, String> {
        let update_name = self.update_name.clone();
        self.run_named_seed(world, input, defaults, None, &update_name, false)
            .map_err(|err| err.to_string())
    }

    /// Shared logical-profile execution. Physical key/device inputs are absent,
    /// not back-filled from actions. The caller owns admitted source/binding
    /// identity; the returned receipt binds the logical snapshot, not a V1 tape.
    pub fn run_update_logical(
        &mut self,
        world: &NuriWorld,
        binding: &crate::logical_input_tape::LogicalInputBinding,
        snapshot: &crate::logical_input_tape::LogicalSnapshot,
        defaults: &HashMap<String, Value>,
    ) -> Result<(DdnRunOutput, serde_json::Value), String> {
        self.run_update_logical_with_initial_held(world, binding, snapshot, defaults, None)
    }

    pub(crate) fn run_update_logical_with_initial_held(
        &mut self, world: &NuriWorld,
        binding: &crate::logical_input_tape::LogicalInputBinding,
        snapshot: &crate::logical_input_tape::LogicalSnapshot,
        defaults: &HashMap<String, Value>,
        initial_held: Option<&BTreeMap<String, bool>>,
    ) -> Result<(DdnRunOutput, serde_json::Value), String> {
        let (output, receipt, _) = self.run_update_logical_retaining_input(
            world, binding, snapshot, defaults, initial_held,
        )?;
        Ok((output, receipt))
    }

    /// Return the actual core input passed to execution, never a reconstructed history.
    pub(crate) fn run_update_logical_retaining_input(
        &mut self, world: &NuriWorld,
        binding: &crate::logical_input_tape::LogicalInputBinding,
        snapshot: &crate::logical_input_tape::LogicalSnapshot,
        defaults: &HashMap<String, Value>,
        initial_held: Option<&BTreeMap<String, bool>>,
    ) -> Result<(DdnRunOutput, serde_json::Value, InputSnapshot), String> {
        let mut pause = None;
        loop {
            match self.poll_logical_madi(world, binding, snapshot, defaults, initial_held, pause.as_ref())? {
                LogicalMadiPoll::Complete(result) => return Ok(*result),
                LogicalMadiPoll::Paused(saved) => pause = Some(saved),
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn run_logical_update_with_budget(
        &mut self,
        world: &NuriWorld,
        binding: &crate::logical_input_tape::LogicalInputBinding,
        snapshot: &crate::logical_input_tape::LogicalSnapshot,
        defaults: &HashMap<String, Value>,
        initial_held: Option<&BTreeMap<String, bool>>,
        budget: Option<&WorkSliceBudget>,
    ) -> Result<(DdnRunOutput, serde_json::Value, InputSnapshot), String> {
        let mut pause = None;
        loop {
            match self.poll_logical_madi_with_budget(world, binding, snapshot, defaults, initial_held, budget, pause.as_ref())? {
                LogicalMadiPoll::Complete(result) => return Ok(*result),
                LogicalMadiPoll::Paused(saved) => pause = Some(saved),
            }
        }
    }

    pub(crate) fn poll_logical_madi(
        &mut self,
        world: &NuriWorld,
        binding: &crate::logical_input_tape::LogicalInputBinding,
        snapshot: &crate::logical_input_tape::LogicalSnapshot,
        defaults: &HashMap<String, Value>,
        initial_held: Option<&BTreeMap<String, bool>>,
        pause: Option<&LogicalMadiPause>,
    ) -> Result<LogicalMadiPoll, String> {
        // A paused evaluator seals its tentative meter and slice start. The
        // committed meter alone cannot reconstruct that position on reentry.
        let budget = if pause.is_some() {
            Rc::new(WorkSliceBudget::begin(&self.work_cost.borrow()))
        } else {
            self.ordinary_work_slice().map_err(|error| error.to_string())?
        };
        let progress = self.poll_logical_madi_with_budget(world, binding, snapshot,
            defaults, initial_held, Some(&budget), pause);
        match &progress {
            Ok(LogicalMadiPoll::Complete(_)) => self.ordinary_slice_budget = Some(budget),
            Err(_) => self.ordinary_slice_budget = None,
            Ok(LogicalMadiPoll::Paused(_)) => {},
        }
        progress
    }

    fn poll_logical_madi_with_budget(
        &mut self,
        world: &NuriWorld,
        binding: &crate::logical_input_tape::LogicalInputBinding,
        snapshot: &crate::logical_input_tape::LogicalSnapshot,
        defaults: &HashMap<String, Value>,
        initial_held: Option<&BTreeMap<String, bool>>,
        budget: Option<&WorkSliceBudget>,
        pause: Option<&LogicalMadiPause>,
    ) -> Result<LogicalMadiPoll, String> {
        let query = crate::logical_input_tape::query(binding, snapshot)?;
        let query = if let Some(initial) = initial_held {
            query.with_initial_held(initial.clone()).map_err(|_| "E_LOGICAL_INPUT_STATE: 사건 전후 눌림 상태가 다릅니다".to_string())?
        } else { query };
        let input = InputSnapshot {
            tick_id: snapshot.madi,
            dt: Fixed64::from_raw_i64(binding.dt_raw),
            rng_seed: ddonirang_core::deterministic_mix::tick_seed(binding.initial_rng, snapshot.madi),
            keys_pressed: 0, last_key_name: String::new(),
            pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![],
            frame_source: ddonirang_core::InputSource::Person,
        };
        let update_name = self.update_name.clone();
        let snapshot_digest = crate::logical_input_tape::snapshot_digest(snapshot)?;
        let slice = budget.map(|budget| {
            let digest = crate::logical_input_tape::slice_input_digest(binding, &snapshot_digest, initial_held)?;
            Ok::<_, String>(RequestedWorkSlice { budget, logical_digest: Some(digest) })
        }).transpose()?;
        let handoff = if slice.is_some() {
            MadiHandoff::Poll { resume: pause.map(|pause| &pause.0) }
        } else if pause.is_some() {
            return Err("E_WORK_SLICE_RESUME_STATE: 일시정지한 마디에는 같은 실행조각 한도가 필요합니다".into());
        } else {
            MadiHandoff::Local
        };
        let candidate = match self.poll_named_seed_with_input(
            world, &input, defaults, None, &update_name, false, None, Some(&query), slice, handoff,
        ).map_err(|error| error.to_string())? {
            PreparedMadiProgress::Complete(candidate) => candidate,
            PreparedMadiProgress::Paused(saved) => return Ok(LogicalMadiPoll::Paused(LogicalMadiPause(saved))),
        };
        let output = self.commit_prepared_update(candidate, None).map_err(|error| error.to_string())?;
        let receipt = serde_json::json!({
            "input_profile": binding.source_profile,
            "input_binding": binding,
            "numeric_profile": crate::ddn_runtime::EXECUTION_NUMERIC_PROFILE,
            "input_snapshot": snapshot,
            "input_snapshot_sha256": snapshot_digest,
            "input_reads": output.input_reads,
        });
        Ok(LogicalMadiPoll::Complete(Box::new((output, receipt, input))))
    }

    // WO15 provisional typed manipulation intake. The common codec validates
    // exact payloads; DOM/renderers never write world resources directly.
    pub(crate) fn prepare_update_manipulation_with_initial_held(
        &mut self, world: &NuriWorld,
        binding: &crate::manipulation_input::ManipulationBinding,
        snapshot: &crate::manipulation_input::ManipulationSnapshot,
        defaults: &HashMap<String, Value>,
        initial_held: Option<&BTreeMap<String, bool>>,
    ) -> Result<(PreparedDdnUpdate, serde_json::Value), String> {
        let query = crate::manipulation_input::query(binding, snapshot)?;
        let query = if let Some(initial) = initial_held {
            query.with_initial_held(initial.clone()).map_err(|_|
                "E_MANIPULATION_INPUT_STATE: 사건 전후 눌림 상태가 다릅니다".to_string())?
        } else { query };
        let input = InputSnapshot {
            tick_id: snapshot.madi, dt: Fixed64::from_raw_i64(binding.dt_raw),
            rng_seed: ddonirang_core::deterministic_mix::tick_seed(binding.initial_rng, snapshot.madi), keys_pressed: 0, last_key_name: String::new(),
            pointer_x_i32: 0, pointer_y_i32: 0, ai_injections: vec![], net_events: vec![],
            frame_source: ddonirang_core::InputSource::Person,
        };
        let update_name = self.update_name.clone();
        let snapshot_digest = crate::manipulation_input::snapshot_digest(snapshot)?;
        let digest = crate::manipulation_input::slice_input_digest(binding, &snapshot_digest, initial_held)?;
        let budget = self.ordinary_work_slice().map_err(|error| error.to_string())?;
        let candidate = self.prepare_named_seed_with_input(world, &input, defaults, None,
            &update_name, false, None, Some(&query),
            Some(RequestedWorkSlice { budget: &budget, logical_digest: Some(digest) }))
            .map_err(|error| error.to_string())?;
        let receipt = serde_json::json!({
            "input_profile": binding.source_profile, "input_binding": binding,
            "numeric_profile": crate::ddn_runtime::EXECUTION_NUMERIC_PROFILE,
            "input_snapshot": snapshot,
            "input_snapshot_sha256": snapshot_digest,
            "input_reads": candidate.output.input_reads,
        });
        Ok((candidate, receipt))
    }

    pub(crate) fn run_update_diagnostic(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
    ) -> Result<DdnRunOutput, EvalError> {
        let update_name = self.update_name.clone();
        self.run_named_seed(world, input, defaults, None, &update_name, false)
    }

    pub(crate) fn run_update_diagnostic_with_control_edges(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        edges: Option<(u64, u64)>,
        param_overrides: Option<&BTreeMap<String, Value>>,
    ) -> Result<DdnRunOutput, EvalError> {
        let update_name = self.update_name.clone();
        self.run_named_seed_with_control_edges(world, input, defaults, param_overrides, &update_name, false, edges)
    }

    #[cfg(feature = "wasm")]
    pub(crate) fn prepare_update_for_host(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: &BTreeMap<String, Value>,
    ) -> Result<PreparedDdnUpdate, EvalError> {
        let update_name = self.update_name.clone();
        let budget = self.ordinary_work_slice()?;
        self.prepare_named_seed_with_input(
            world, input, defaults, Some(param_overrides), &update_name, false, None, None,
            Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
        )
    }

    /// A host may receive the tentative continuation without publishing a world
    /// patch. The same runner owns that continuation until a later poll.
    pub(crate) fn poll_ordinary_update_for_host(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: &BTreeMap<String, Value>,
    ) -> Result<Option<PreparedDdnUpdate>, EvalError> {
        let update_name = self.update_name.clone();
        let pause = self.ordinary_pending_pause.take();
        let budget = if pause.is_some() {
            // The committed meter was restored when the candidate paused.
            // Resume validates the retained meter before restoring its budget.
            Rc::new(WorkSliceBudget::begin(&self.work_cost.borrow()))
        } else {
            self.ordinary_work_slice()?
        };
        let progress = self.poll_named_seed_with_input(
            world, input, defaults, Some(param_overrides), &update_name, false, None, None,
            Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
            MadiHandoff::Poll { resume: pause.as_ref() },
        );
        match progress {
            Ok(PreparedMadiProgress::Complete(candidate)) => {
                self.ordinary_slice_budget = Some(budget);
                self.ordinary_pause_parent = None;
                Ok(Some(candidate))
            }
            Ok(PreparedMadiProgress::Paused(saved)) => {
                self.ordinary_pending_pause = Some(saved);
                Ok(None)
            }
            Err(error) => {
                self.ordinary_pending_pause = pause;
                self.ordinary_slice_budget = None;
                Err(error)
            }
        }
    }

    #[cfg(feature = "wasm")]
    pub(crate) fn ordinary_update_paused(&self) -> bool {
        self.ordinary_pending_pause.is_some()
    }

    #[cfg(feature = "wasm")]
    pub(crate) fn ordinary_capsule_bytes(&self) -> Option<usize> {
        self.ordinary_pending_pause.as_ref().and_then(|pause| pause.bytes.len().checked_add(
            crate::logical_input_tape::ORDINARY_CAPSULE_LIMIT - crate::logical_input_tape::ORDINARY_PAYLOAD_LIMIT))
    }

    /// Bind the ordinary continuation to the same typed input and execution
    /// owner. A reconstructed parent must admit exactly this binding.
    pub(crate) fn ordinary_archive_binding(
        &self, world: &NuriWorld, input: &InputSnapshot, defaults: &HashMap<String, Value>,
        params: &BTreeMap<String, Value>,
    ) -> Result<[u8; 32], String> {
        use sha2::{Digest, Sha256};
        let bindings = encode_host_bindings(defaults, Some(params)).map_err(|_| "E_WORK_SLICE_ARCHIVE_BINDING: 입력 값을 봉인할 수 없습니다".to_string())?;
        let asset = self.project_asset_registry.as_ref().map(|registry| (registry.bundle_id(), registry.manifest_sha256()));
        let binary = self.source_bound_binary_assets.as_ref().map(|assets| assets.source_snapshot_identity());
        let mut digest = Sha256::new();
        serde_json::to_writer(&mut digest, &(
            "ddn.ordinary-madi-binding.v1", &self.program.source_identity, &self.update_name,
            self.named_entry_after_definitions, &self.bogae_entry, self.bogae_activation_requested,
            self.authored_bogae_archive_digest, asset, binary, self.prev_keys_pressed,
            world.state_hash().as_bytes(), crate::input_receipt::snapshot_sha256(input),
            Sha256::digest(&bindings).to_vec(), self.work_cost_receipt(), crate::reproduction_identity::engine(),
        )).map_err(|_| "E_WORK_SLICE_ARCHIVE_BINDING: 실행 조건을 봉인할 수 없습니다".to_string())?;
        Ok(digest.finalize().into())
    }

    pub(crate) fn bind_ordinary_pause_parent(&mut self, parent: [u8; 32]) -> Result<(), String> {
        if self.ordinary_pending_pause.is_none() || self.ordinary_pause_parent.is_some_and(|previous| previous != parent) {
            return Err("E_WORK_SLICE_RESUME_STATE: 일시정지한 마디의 확정 상태가 다릅니다".into());
        }
        self.ordinary_pause_parent = Some(parent);
        Ok(())
    }

    pub(crate) fn hand_off_ordinary_madi(
        &mut self, parent: [u8; 32], input: [u8; 32], instance: Vec<u8>,
    ) -> Result<(Vec<u8>, crate::logical_input_tape::LogicalMadiSeal), String> {
        use crate::logical_input_tape::{MadiPacket, MadiPacketKind};
        let pause = self.ordinary_pending_pause.as_ref().filter(|_| self.ordinary_pause_parent == Some(parent))
            .ok_or_else(|| "E_WORK_SLICE_RESUME_STATE: 넘길 일시정지 마디와 확정 상태가 다릅니다".to_string())?;
        if pause.live_promises.is_some() {
            return Err("E_WORK_SLICE_ARCHIVE_PACKET: 옛값을 쓰는 몸이 끝난 뒤 보관하세요.".into());
        }
        let packet = MadiPacket::encode_parts(MadiPacketKind::Ordinary, &parent, &input, pause.depth,
            &pause.seal, &instance, &pause.bytes)
            .map_err(|reason| format!("E_WORK_SLICE_ARCHIVE_PACKET: {reason}"))?;
        self.ordinary_pending_pause = None;
        self.ordinary_pause_parent = None;
        self.ordinary_slice_budget = None;
        self.ordinary_handed_off = true;
        Ok(packet)
    }

    pub(crate) fn accept_ordinary_madi(
        &mut self, packet: &[u8], seal: &crate::logical_input_tape::LogicalMadiSeal,
        parent: [u8; 32], input: [u8; 32], instance: &[u8],
    ) -> Result<(), String> {
        use crate::logical_input_tape::{MadiPacket, MadiPacketKind};
        if self.ordinary_handed_off || self.ordinary_pending_pause.is_some() {
            return Err("E_WORK_SLICE_RESUME_STATE: 이미 실행조각을 가진 실행기는 다시 받을 수 없습니다".into());
        }
        let decoded = MadiPacket::decode(packet, seal, MadiPacketKind::Ordinary).map_err(|reason| format!("E_WORK_SLICE_ARCHIVE_PACKET: {reason}"))?;
        if decoded.parent != parent || decoded.input != input || decoded.instance != instance {
            return Err("E_WORK_SLICE_RESUME_STATE: 봉인한 실행 조건과 재열기한 실행 조건이 다릅니다".into());
        }
        self.ordinary_pending_pause = Some(SealedEvaluatorPause {
            bytes: decoded.capsule, seal: decoded.capsule_hash, depth: decoded.depth,
            live_promises: None,
        });
        self.ordinary_pause_parent = Some(parent);
        self.ordinary_slice_budget = None;
        Ok(())
    }

    pub fn run_update_with_param_overrides(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: &BTreeMap<String, Value>,
    ) -> Result<DdnRunOutput, String> {
        let update_name = self.update_name.clone();
        self.run_named_seed(
            world,
            input,
            defaults,
            Some(param_overrides),
            &update_name,
            false,
        )
        .map_err(|err| err.to_string())
    }

    pub fn run_finish(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
    ) -> Result<DdnRunOutput, String> {
        self.run_named_seed(world, input, defaults, None, "끝", true)
            .map_err(|err| err.to_string())
    }

    pub(crate) fn run_finish_diagnostic(
        &mut self, world:&NuriWorld, input:&InputSnapshot,
        defaults:&HashMap<String,Value>, param_overrides:Option<&BTreeMap<String,Value>>,
    )->Result<DdnRunOutput,EvalError> {
        self.run_named_seed(world,input,defaults,param_overrides,"끝",true)
    }

    pub fn run_finish_with_param_overrides(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: &BTreeMap<String, Value>,
    ) -> Result<DdnRunOutput, String> {
        self.run_named_seed(world, input, defaults, Some(param_overrides), "끝", true)
            .map_err(|err| err.to_string())
    }

    pub(super) fn run_named_seed(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: Option<&BTreeMap<String, Value>>,
        seed_name: &str,
        missing_is_noop: bool,
    ) -> Result<DdnRunOutput, EvalError> {
        self.run_named_seed_with_control_edges(world, input, defaults, param_overrides, seed_name, missing_is_noop, None)
    }

    pub(super) fn run_named_seed_with_control_edges(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: Option<&BTreeMap<String, Value>>,
        seed_name: &str,
        missing_is_noop: bool,
        control_edges: Option<(u64, u64)>,
    ) -> Result<DdnRunOutput, EvalError> {
        let budget = self.ordinary_work_slice()?;
        let prepared = self.prepare_named_seed_with_input(
            world, input, defaults, param_overrides, seed_name, missing_is_noop, control_edges, None,
            Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
        )?;
        self.commit_prepared_update(prepared, None)
    }

    fn prepare_named_seed_with_input(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: Option<&BTreeMap<String, Value>>,
        seed_name: &str,
        missing_is_noop: bool,
        control_edges: Option<(u64, u64)>,
        logical_input: Option<&ddonirang_core::input::LogicalInputQuery<String>>,
        // The local slice restarts on the retained transaction. Public callers
        // still need an independently admissible, durable continuation.
        requested_slice: Option<RequestedWorkSlice<'_>>,
    ) -> Result<PreparedDdnUpdate, EvalError> {
        match self.poll_named_seed_with_input(
            world, input, defaults, param_overrides, seed_name, missing_is_noop,
            control_edges, logical_input, requested_slice, MadiHandoff::Local,
        )? {
            PreparedMadiProgress::Complete(candidate) => Ok(candidate),
            PreparedMadiProgress::Paused(_) => unreachable!("a local update retains the evaluator until completion"),
        }
    }

    fn poll_named_seed_with_input(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: Option<&BTreeMap<String, Value>>,
        seed_name: &str,
        missing_is_noop: bool,
        control_edges: Option<(u64, u64)>,
        logical_input: Option<&ddonirang_core::input::LogicalInputQuery<String>>,
        // The local slice restarts on the retained transaction. Public callers
        // still need an independently admissible, durable continuation.
        requested_slice: Option<RequestedWorkSlice<'_>>,
        handoff: MadiHandoff<'_>,
    ) -> Result<PreparedMadiProgress, EvalError> {
        // A pause owns a tentative meter rather than publishing its counters
        // as a completed update.
        let committed = matches!(handoff, MadiHandoff::Poll { .. }).then(|| self.work_cost.borrow().clone());
        let progress = self.prepare_named_seed_transaction(
            world, input, defaults, param_overrides, seed_name, missing_is_noop,
            control_edges, logical_input, requested_slice, handoff,
        );
        if let Some(meter) = committed.filter(|_| !matches!(progress, Ok(PreparedMadiProgress::Complete(_)))) {
            *self.work_cost.borrow_mut() = meter;
        }
        progress
    }

    /// A hook stands at the root of a source or directly in the start of a
    /// work. The start is known here and not when the source is read.
    fn check_hook_places(&self) -> Result<(), EvalError> {
        let hooked = self.program.hooked_seeds();
        if hooked.is_empty() { return Ok(()); }
        let start = if self.named_entry_after_definitions {
            Some(self.update_name.as_str())
        } else if self.program.root_stmts.is_empty() {
            implicit_update_seed(&self.program, &self.update_name).map(|seed| seed.canonical_name.as_str())
        } else {
            None
        };
        for (name, called) in hooked {
            let shown = crate::condition_hooks::without_addresses(name);
            if Some(name.as_str()) != start {
                return Err(EvalError::Lifecycle {
                    code: "E_PROJECT_HOOK_OUTSIDE_SELECTED_START",
                    message: format!("`{shown}` 안에 `(매마디)마다`나 `이 될때` 같은 훅이 있습니다. 훅은 원문의 맨 바깥이나 작품의 시작 움직씨 바로 안에만 적습니다. 그 훅을 맨 바깥으로 옮기세요"),
                });
            }
            if *called {
                return Err(EvalError::Lifecycle {
                    code: "E_PROJECT_HOOK_START_ORDINARY_CALL",
                    message: format!("시작 움직씨 `{shown}`에는 훅이 있어 다른 곳에서 부를 수 없습니다. 함께 쓸 일은 훅이 없는 움직씨로 빼서 부르세요"),
                });
            }
        }
        Ok(())
    }

    fn prepare_named_seed_transaction(
        &mut self,
        world: &NuriWorld,
        input: &InputSnapshot,
        defaults: &HashMap<String, Value>,
        param_overrides: Option<&BTreeMap<String, Value>>,
        seed_name: &str,
        missing_is_noop: bool,
        control_edges: Option<(u64, u64)>,
        logical_input: Option<&ddonirang_core::input::LogicalInputQuery<String>>,
        // The local slice restarts on the retained transaction. Public callers
        // still need an independently admissible, durable continuation.
        requested_slice: Option<RequestedWorkSlice<'_>>,
        handoff: MadiHandoff<'_>,
    ) -> Result<PreparedMadiProgress, EvalError> {
        if self.lifecycle_pending.is_some() {
            return Err(EvalError::Lifecycle{code:"E_RUNTIME_LIFECYCLE_COMMIT_REQUIRED",message:"이전 전환 후보를 확정하거나 폐기한 뒤 실행하세요".into()});
        }
        if work_ended(world) {
            return Err(EvalError::Lifecycle {
                code: "E_WORK_ALREADY_ENDED", message: "작품이 끝났습니다. 처음부터 새로 실행하세요".into(),
            });
        }
        verify_stdlib_registry_totality()?;
        self.check_hook_places()?;
        let resume = handoff.resume();
        let host_candidate = matches!(handoff, MadiHandoff::Poll { .. }) && requested_slice.is_some()
            && (self.program.root_stmts.is_empty() || self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25)
            && !missing_is_noop && self.internal_dispatch.provider_registry.internal_len() == 0
            && !(self.program.legacy_recording_root_once && seed_name == self.update_name && input.tick_id != 0);
        let host_bindings = host_candidate.then(|| encode_host_bindings(defaults, param_overrides)).and_then(Result::ok);
        let host_step = host_bindings.is_some();
        if resume.is_some() && !host_step {
            return Err(EvalError::Lifecycle {
                code: "E_WORK_SLICE_RESUME_STATE",
                message: "다른 마디 실행 경로의 이어가기를 적용할 수 없습니다".into(),
            });
        }
        let live_slice = if let Some(RequestedWorkSlice { budget, logical_digest }) = requested_slice {
            use sha2::{Digest, Sha256};
            if resume.is_none() {
                budget.validate_live_execution(&self.work_cost.borrow())?;
            }
            if logical_input.is_some() != logical_digest.is_some() {
                return Err(EvalError::Lifecycle {
                    code: "E_WORK_SLICE_INPUT_BINDING_REQUIRED",
                    message: "실행조각에는 봉인한 논리 입력이 필요합니다".into(),
                });
            }
            let execution = Sha256::digest(serde_json::to_vec(&(
                "ddn.resume.local-madi.v4",
                &self.program.source_identity,
                seed_name,
                missing_is_noop,
                crate::input_receipt::snapshot_sha256(input),
                logical_digest,
                self.prev_keys_pressed,
                control_edges,
                host_bindings.as_ref().map(|bytes| Sha256::digest(bytes).to_vec()),
            )).expect("local slice custody fields are serializable")).into();
            Some(LiveMadiSlice { budget, execution, parent: *world.state_hash().as_bytes(), ordinary: logical_digest.is_none() })
        } else {
            None
        };
        // Validate committed record evidence before creating a candidate frame
        // or advancing input state. A malformed record is never a missing value.
        self.validate_persisted_records(world)?;
        if let (Some(slice), None) = (live_slice, resume) {
            self.work_cost.borrow_mut().admit_work_slice(slice.budget)?;
        }
        if resume.is_none() {
            self.work_cost.borrow_mut().note_external_events(input.ai_injections.len())?;
            self.work_cost.borrow_mut().note_external_events(input.net_events.len())?;
            if let Some(logical_input) = logical_input {
                self.work_cost.borrow_mut().note_external_events(logical_input.events().len())?;
            }
        }
        let prev_keys_pressed = self.prev_keys_pressed;
        let input_state = InputState::new(input.keys_pressed, prev_keys_pressed);

        let mut ctx = EvalContext::new_with_work_cost(
            &self.program,
            world,
            defaults,
            param_overrides,
            input_state,
            input.rng_seed,
            input.tick_id,
            self.project_asset_registry.as_deref(),
            Rc::clone(&self.work_cost),
            self.async_queue_capacity,
            self.internal_dispatch.clone(),
        );
        ctx.live_slice = live_slice;
        ctx.patch_ops.coalesce_logical_cells = if logical_input.is_some() {
            self.coalesce_logical_cells
        } else {
            // An explicitly compact step also uses ordinary work slices. Its
            // pause export settles a copy; restore retains the selected mode.
            self.final_cells_for_step && live_slice.is_none_or(|slice| slice.ordinary)
        };
        if self.capture_contract_conditions {
            ctx.contract_condition_spans = Some(Rc::new(RefCell::new(Vec::new())));
        }
        // The linked start owns its hooks for the whole frame, including finish.
        // Compare the resolved definition id at ordinary dispatch, not the call spelling.
        let project_entry = self.named_entry_after_definitions
            && !missing_is_noop && seed_name == self.update_name;
        if self.named_entry_after_definitions && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            ctx.project_entry_seed = self.program.functions.get(&self.update_name);
        }
        ctx.source_bound_binary_assets = self.source_bound_binary_assets.as_deref();
        ctx.compatibility_lifecycle.active=self.lifecycle_active;
        ctx.logical_input = logical_input.cloned();
        if let Some(bootstrap)=&self.subject_bootstrap {
            let staged=match world.subject_world().map(|snapshot|bootstrap.stage_committed(snapshot)).transpose() {
                Ok(stage)=>stage.unwrap_or_else(||bootstrap.clone()),
                Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
            };
            ctx.subject_stage=Some(Rc::new(RefCell::new(staged)));
        } else if world.subject_world().is_some() {
            self.prev_keys_pressed=prev_keys_pressed;
            return Err("E_VC04_SUBJECT_CONTEXT_REQUIRED: 실제 실행 소유자 없는 대상 상태는 실행하지 않습니다".to_string().into());
        }
        ctx.tuple_type_plan = Rc::clone(&self.tuple_type_plan);
        if logical_input.is_none() {
        ctx.resources.insert(
            "입력키".to_string(),
            Value::String(input.last_key_name.clone()),
        );
        seed_keyboard_state_resources(&mut ctx.resources, prev_keys_pressed, input.keys_pressed);
        }
        if let Some((pressed, released)) = control_edges {
            ctx.control_pressed = Some(pressed);
            ctx.control_released = Some(released);
            for entry in project_keyboard_state(
                runtime_keys_to_tape_mask(input.keys_pressed),
                runtime_keys_to_tape_mask(pressed),
                runtime_keys_to_tape_mask(released),
            ) {
                if let SnapshotStateValue::Number(value) = entry.value {
                    ctx.resources.insert(entry.key, Value::Fixed64(Fixed64::from_i64(value)));
                }
            }
        }
        // Every statement that stores a value keeps a copy of this table to roll
        // back to. The names of all keys need not be in each copy.
        ctx.resources.share_current();
        let mut root_bogae_projection = None;
        let mut executed_entry = None;
        let mut legacy_condition_edges = self.legacy_condition_edges.clone();
        if resume.is_none() && self.named_entry_after_definitions && seed_name == self.update_name {
            // The parser places authored top-level setup in the tick seed.
            // An explicit project start must initialize those declarations,
            // but must not implicitly invoke an unrelated tick function.
            let mut locals = ValueBindings::default();
            for item in &ctx.program.program.items {
                let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
                if seed.canonical_name == seed_name { continue; }
                let Some(body) = &seed.body else { continue; };
                let synthetic_setup = seed.span == body.span
                    && body.stmts.iter().all(|stmt| matches!(stmt, Stmt::DeclBlock { .. }));
                for stmt in &body.stmts {
                    let Stmt::DeclBlock { span, .. } = stmt else { continue; };
                    if synthetic_setup || span.start < seed.span.start || span.end > seed.span.end {
                        if let Err(error) = ctx.eval_root_stmt(&mut locals, stmt) {
                            self.prev_keys_pressed = prev_keys_pressed;
                            return Err(error);
                        }
                    }
                }
            }
        }
        let compatibility_finish = missing_is_noop && seed_name == "끝"
            && ctx.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25
            && ctx.program.root_stmts.iter().any(|stmt|matches!(stmt,
                Stmt::Hook{kind:ddonirang_lang::HookKind::End,..}));
        if compatibility_finish {
            ctx.root_program_active = true;
            // Explicit completion runs only the authored End bodies. Setup,
            // periodic hooks and root effects are not an extra final tick.
            let mut locals=ValueBindings::default();
            for stmt in &ctx.program.root_stmts {
                let Stmt::Hook{kind:ddonirang_lang::HookKind::End,body,..}=stmt else{continue;};
                let snapshot=ctx.capture_frame_snapshot(&locals);
                match ctx.charge_statement_dispatch(stmt).and_then(|()| ctx.eval_body(&mut locals, body)) {
                    Ok(FlowControl::Continue) if !ctx.aborted => {},
                    Ok(_) => {
                        ctx.restore_frame_snapshot(&mut locals,&snapshot);
                        self.prev_keys_pressed=prev_keys_pressed;
                        return Err("E_RUNTIME_LIFECYCLE_CONTROL_FLOW: 끝 훅에서 실행을 벗어날 수 없습니다".to_string().into());
                    },
                    Err(error) => {
                        ctx.restore_frame_snapshot(&mut locals,&snapshot);
                        self.prev_keys_pressed=prev_keys_pressed;
                        return Err(error);
                    },
                }
            }
            if let Err(error)=ctx.settle_derived(&mut locals){self.prev_keys_pressed=prev_keys_pressed;return Err(error);}
        } else if !ctx.program.root_stmts.is_empty()
            && (!self.named_entry_after_definitions || seed_name == self.update_name)
            && !(missing_is_noop && seed_name=="끝" && ctx.compatibility_lifecycle.has_units()) {
            ctx.root_program_active = true;
            let mut locals = ValueBindings::default();
            // V25 canonicalization moves a top-level `채비` block into the
            // `매마디` seed while leaving lifecycle hooks at the root.  Run
            // that setup seed first so the root hooks see the same persistent
            // initial state as the author's source promised.
            if resume.is_none() {
                if let Some(setup) = ctx.program.functions.get(seed_name).filter(|_| !self.named_entry_after_definitions) {
                    if let Err(error) = ctx.eval_seed(setup, Vec::new())
                        .and_then(|_| ctx.drain_async_queue(&mut locals))
                    {
                        self.prev_keys_pressed = prev_keys_pressed;
                        return Err(error);
                    }
                }
                ctx.dispatch_logical_input_reactions()?;
            }
            // The existing pre-v25 periodic program owns top-level writes as
            // initialization, not part of each hook invocation. Only the real
            // root AST is selected here; nested hook writes still run normally.
            // Keep static-root and v25/named-entry behavior outside this slice.
            let periodic_root_initialization = !self.named_entry_after_definitions
                && ctx.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25
                && ctx.program.root_stmts.iter().any(|stmt| matches!(stmt,
                    Stmt::Hook { kind: ddonirang_lang::HookKind::EveryMadi
                        | ddonirang_lang::HookKind::EveryNMadi(_), .. }));
            let conditional_schedule = legacy_condition_edges.is_some();
            let mut root_schedule = Vec::new();
            if conditional_schedule {
                root_schedule.extend(ctx.program.root_stmts.iter());
                // Finite legacy batches initialize once, then run start,
                // every-madi and interval hooks before sampling conditions.
                root_schedule.retain(|stmt| !matches!(stmt,
                    Stmt::HookWhenBecomes { .. } | Stmt::HookWhile { .. }));
                root_schedule.sort_by_key(|stmt| match stmt {
                    Stmt::Hook { kind: ddonirang_lang::HookKind::Start, .. } => 1,
                    Stmt::Hook { kind: ddonirang_lang::HookKind::EveryMadi, .. } => 2,
                    Stmt::Hook { kind: ddonirang_lang::HookKind::EveryNMadi(_), .. } => 3,
                    _ => 0,
                });
            }
            let root_schedule = root_schedule.into_iter().chain(
                ctx.program.root_stmts.iter().filter(|_| !conditional_schedule))
                .filter(|stmt| {
                    let skip_initialization = (periodic_root_initialization || legacy_condition_edges.is_some())
                        && input.tick_id != 0 && matches!(stmt, Stmt::Mutate { .. });
                    let skip_observation = (self.named_entry_after_definitions || !ctx.program.derived_plan.bindings.is_empty())
                        && (crate::bogae_projection::is_observation_definition(stmt) || matches!(stmt, Stmt::PublicObservation { .. }));
                    let after_entry = self.named_entry_after_definitions && crate::condition_hooks::ends_madi(stmt);
                    !skip_initialization && !skip_observation && !after_entry
                }).collect::<Vec<_>>();
            if host_step {
                match ctx.poll_root_madi(&mut locals, &root_schedule, live_slice.expect("admitted work budget"), resume) {
                    Ok(SeedSliceOutcome::Paused(pause)) => return Ok(PreparedMadiProgress::Paused(pause)),
                    Ok(SeedSliceOutcome::Complete) => {},
                    Err(error) => { self.prev_keys_pressed = prev_keys_pressed; return Err(error); }
                }
            } else {
                for stmt in root_schedule {
                    let snapshot = ctx.capture_frame_snapshot(&locals);
                    if let Err(error) = ctx.eval_root_stmt(&mut locals, stmt) {
                        ctx.restore_frame_snapshot(&mut locals, &snapshot);
                        self.prev_keys_pressed = prev_keys_pressed;
                        return Err(error);
                    }
                    if ctx.aborted {
                        ctx.restore_frame_snapshot_preserving_abort_contract_diag(&mut locals, &snapshot);
                        self.prev_keys_pressed = prev_keys_pressed;
                        return Err(ctx.root_abort_error());
                    }
                    if let Err(error) = ctx.finish_root_turn(&mut locals, stmt) {
                        ctx.restore_frame_snapshot(&mut locals, &snapshot);
                        self.prev_keys_pressed = prev_keys_pressed;
                        return Err(error);
                    }
                }
            }
            if let Some(edges) = legacy_condition_edges.as_mut() {
                let result = ctx.settle_derived(&mut locals)
                    .and_then(|_| ctx.eval_legacy_condition_hooks(&mut locals, edges));
                if let Err(error) = result {
                    self.prev_keys_pressed = prev_keys_pressed;
                    return Err(error);
                }
            }
            if self.named_entry_after_definitions {
                let entry = ctx.program.functions.get(seed_name).ok_or_else(|| {
                    EvalError::Message(format!("시작 정의를 찾을 수 없습니다: {seed_name}"))
                })?;
                executed_entry = Some(entry);
                let result = if project_entry {
                    ctx.eval_project_entry(entry)
                } else {
                    ctx.eval_seed(entry, Vec::new())
                };
                if let Err(error) = result {
                    self.prev_keys_pressed = prev_keys_pressed;
                    return Err(error);
                }
                if project_entry && ctx.aborted {
                    self.prev_keys_pressed = prev_keys_pressed;
                    return Err(ctx.root_abort_error());
                }
                for stmt in ctx.program.root_stmts.iter().filter(|stmt| crate::condition_hooks::ends_madi(stmt)) {
                    if let Err(error) = ctx.eval_root_stmt(&mut locals, stmt) {
                        self.prev_keys_pressed = prev_keys_pressed;
                        return Err(error);
                    }
                }
            }
            // An explicit start may have sent after its last hook.
            if let Err(error) = ctx.drain_async_queue(&mut locals) {
                self.prev_keys_pressed = prev_keys_pressed;
                return Err(error);
            }
            if let Err(error)=ctx.settle_derived(&mut locals){self.prev_keys_pressed=prev_keys_pressed;return Err(error);}
            if self.named_entry_after_definitions || !ctx.program.derived_plan.bindings.is_empty() {
                for stmt in &ctx.program.root_stmts {
                    if crate::bogae_projection::is_observation_definition(stmt)
                        || matches!(stmt,Stmt::PublicObservation{..}) {
                        if let Err(error) = ctx.eval_root_stmt(&mut locals, stmt) {
                            self.prev_keys_pressed = prev_keys_pressed;
                            return Err(error);
                        }
                    }
                }
            }
            ctx.finish_requested_work(&mut locals, executed_entry)?;
            root_bogae_projection = match crate::bogae_projection::resolve_selected_with_tables(
                &ctx.program.program, &ctx.program.source_identity, &locals.into_owned(), self.bogae_entry.as_deref()) {
                Ok(packet) if packet.has_projection()=>Some(packet),
                Ok(_)=>None,
                Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
            };
        } else {
        let update = if let Some(update) = implicit_update_seed(ctx.program, seed_name) {
            update
        } else if missing_is_noop && seed_name != "매마디" {
            let output = DdnRunOutput {
                start_occurrences: None,
                contract_condition_spans: Vec::new(),
                result_emissions: Default::default(),
                display_outputs: Vec::new(),
                cancelled_output_texts: Vec::new(),
                rational_outputs: Vec::new(),
                bogae_projection: None,
                table_selections: Default::default(),
                patch: Patch {
                    ops: Vec::new(),
                    origin: Origin::system("ddn"),
                },
                resources: ctx.resources.into_owned(),
                input_reads: ctx.input_reads.borrow().clone(),
                public_observations: Vec::new(),
                explicit_nfc_provenance: Vec::new(),
                state_transitions: Vec::new(),
                work_cost: self.work_cost.borrow().receipt(),
            };
            return Ok(PreparedMadiProgress::Complete(PreparedDdnUpdate {
                output, keys_pressed: input.keys_pressed, commit: None,
            }));
        } else {
            // A source with definitions only (or nothing at all) has no implicit 매마디 to run.
            if seed_name == "매마디" {
                return Err("실행할 문장이 없습니다. 정의한 것을 부르거나 `보여주기`를 적으세요".to_string().into());
            }
            return Err(format!("업데이트 함수 '{}'{particle} 찾을 수 없습니다", seed_name,
                particle = ddonirang_lang::name_particle(&seed_name, "를")).into());
        };
        let replay_root_already_initialized = ctx.program.legacy_recording_root_once
            && seed_name == self.update_name
            && input.tick_id != 0;
        if !replay_root_already_initialized {
            executed_entry = Some(update);
            let result = if host_step {
                match ctx.poll_seed_madi(update, project_entry, live_slice.expect("admitted work budget"), resume) {
                    Ok(SeedSliceOutcome::Paused(pause)) => return Ok(PreparedMadiProgress::Paused(pause)),
                    Ok(SeedSliceOutcome::Complete) => Ok(()),
                    Err(error) => Err(error),
                }
            } else if project_entry {
                ctx.eval_project_entry(update).map(|_| ())
            } else {
                ctx.eval_seed(update, Vec::new()).map(|_| ())
            };
            if let Err(error) = result {
                self.prev_keys_pressed = prev_keys_pressed;
                return Err(error);
            }
            if project_entry && ctx.aborted {
                self.prev_keys_pressed = prev_keys_pressed;
                return Err(ctx.root_abort_error());
            }
        }
        }
        if !ctx.root_program_active {
            let mut locals = ValueBindings::default();
            if let Err(error) = ctx.drain_async_queue(&mut locals) {
                self.prev_keys_pressed = prev_keys_pressed;
                return Err(error);
            }
            if let Err(error)=ctx.settle_derived(&mut locals){self.prev_keys_pressed=prev_keys_pressed;return Err(error);}
        }
        if !ctx.root_program_active {
            ctx.finish_requested_work(&mut ValueBindings::default(), executed_entry)?;
        }
        if logical_input.is_some() && ctx.input_reads.borrow().contains("logical.forbidden_physical") {
            self.prev_keys_pressed = prev_keys_pressed;
            return Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 논리 입력 원문은 물리 입력 자원을 읽지 않습니다".to_string().into());
        }
        ctx.flush_factor_route_metrics_resource();
        ctx.emit_factor_route_summary_diag();
        if let Some(stage)=&ctx.subject_stage {
            let snapshot=match stage.borrow().committed_snapshot() {
                Ok(value)=>value,Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
            };
            if world.subject_world()!=Some(&snapshot) {ctx.patch_ops.push(PatchOp::SetSubjectWorld{value:snapshot});}
        }
        if let Err(error)=ctx.settle_output_log() {self.prev_keys_pressed=prev_keys_pressed;return Err(error);}
        if let Err(error) = ctx.patch_ops.settle_fixed_cells(&ctx.resources) {
            self.prev_keys_pressed = prev_keys_pressed;
            return Err(error.into());
        }
        let patch = Patch {
            ops: ctx.patch_ops.into_owned(),
            origin: Origin::system("ddn"),
        };
        let state_transitions = collect_state_transition_records(&patch.ops);
        let input_reads = ctx.input_reads.borrow().clone();
        let resources = ctx.resources.into_owned();
        let packet=match root_bogae_projection {
            Some(packet)=>packet,
            None=>match crate::bogae_projection::resolve_selected_with_tables(
                &ctx.program.program,&ctx.program.source_identity,&resources,self.bogae_entry.as_deref()) {
                Ok(packet)=>packet,
                Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
            },
        };
        let (bogae_projection,table_selections)=match packet.activate(self.authored_bogae.as_ref()) {
            Ok(result)=>result,
            Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
        };
        let authored_projection=bogae_projection.clone();
        let mut table_selections=table_selections;
        let mut staged_table_history=self.table_selection_history.clone();
        let mut bogae_projection=bogae_projection;
        if self.bogae_activation_requested {
            if let Err(error) = crate::bogae_projection::admit_activation(bogae_projection.as_ref()) {
                self.prev_keys_pressed = prev_keys_pressed;
                return Err(error.into());
            }
            if let Some(projection)=bogae_projection.as_ref() {
                match self.bogae_history.preview(input.tick_id,projection) {
                    Ok(resolved)=>bogae_projection=Some(resolved),
                    Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
                }
            }
        }
        if self.bogae_activation_requested && (!table_selections.is_empty() || staged_table_history.is_some()) {
            let timeline=staged_table_history.get_or_insert_with(Default::default);
            let resolved=(|| -> Result<_,String> {
                let frame=timeline.capture(table_selections.clone())?;
                let projection=bogae_projection.as_ref().ok_or("E_AUTHORED_BOGAE: 선택표의 해소된 보기가 없습니다")?;
                let selected=timeline.resolve(input.tick_id,projection,&frame)?;
                timeline.commit(input.tick_id,frame)?;
                Ok(selected)
            })();
            match resolved {
                Ok(selected)=>table_selections=selected,
                Err(error)=>{self.prev_keys_pressed=prev_keys_pressed;return Err(error.into());}
            }
        }
        let scene = if self.bogae_activation_requested {
            authored_projection.map(|projection| {
                let bytes = self.bogae_history.storage_bytes_after(input.tick_id, &projection)?;
                Ok::<_, String>((projection, bytes))
            }).transpose()?
        } else {
            None
        };
        let work_cost = ctx.work_cost.borrow().receipt();
        let lifecycle = if ctx.compatibility_lifecycle.has_units() {
            let mut pending=DdnRunner::staged_lifecycle_candidate(world,&patch,input.tick_id,ctx.compatibility_lifecycle.active);
            pending.previous_keys=Some(prev_keys_pressed);
            Some(pending)
        } else { None };
        let (display_outputs, rational_outputs) = ctx.display_outputs.into_iter()
            .map(|row| (row.structured, row.rational))
            .unzip();
        let output = DdnRunOutput {
            start_occurrences: ctx.start_occurrences,
            contract_condition_spans: ctx.contract_condition_spans.as_ref()
                .map(|spans| spans.take()).unwrap_or_default(),
            result_emissions: ctx.result_emissions,
            cancelled_output_texts: ctx.cancelled_outputs.into_iter()
                .filter(|group| !group.is_empty())
                .map(|group| group.into_iter().map(|row| row.structured.text).collect())
                .collect(),
            display_outputs,
            rational_outputs,
            bogae_projection,
            table_selections,
            patch,
            resources,
            input_reads,
            public_observations: ctx.public_observations,
            explicit_nfc_provenance: ctx.explicit_nfc_provenance,
            state_transitions,
            work_cost,
        };
        Ok(PreparedMadiProgress::Complete(PreparedDdnUpdate {
            output,
            keys_pressed: input.keys_pressed,
            commit: Some(PreparedDdnCommit {
                madi: input.tick_id,
                scene,
                table_selection_history: staged_table_history,
                internal_dispatch: ctx.internal_dispatch.clone(),
                legacy_condition_edges,
                lifecycle,
            }),
        }))
    }

    pub(crate) fn preview_host_update_meter(
        &self, prepared: &PreparedDdnUpdate,
    ) -> Result<WorkCostMeter, EvalError> {
        let mut meter = self.work_cost.borrow().clone();
        if let Some(commit) = &prepared.commit {
            if let Some((_, bytes)) = &commit.scene {
                meter.set_result_artifact_bytes(*bytes)?;
            }
            meter.note_committed_madi()?;
        }
        Ok(meter)
    }

    pub(crate) fn preview_host_scene_history(&self, prepared: &PreparedDdnUpdate) -> serde_json::Value {
        if let Some(commit) = &prepared.commit {
            if let Some((projection, _)) = &commit.scene {
                let mut history = self.bogae_history.clone();
                history.commit(commit.madi, crate::unit_wire::SnapshotJsonOwner::clone_from_value(projection).into_parent_value());
                return history.snapshot();
            }
        }
        self.bogae_history.snapshot()
    }

    pub(crate) fn commit_prepared_update(
        &mut self,
        prepared: PreparedDdnUpdate,
        accepted_world: Option<&NuriWorld>,
    ) -> Result<DdnRunOutput, EvalError> {
        self.commit_prepared_update_with_artifact(prepared, accepted_world, None)
    }

    pub(crate) fn commit_prepared_update_with_artifact(
        &mut self,
        prepared: PreparedDdnUpdate,
        accepted_world: Option<&NuriWorld>,
        artifact_bytes: Option<usize>,
    ) -> Result<DdnRunOutput, EvalError> {
        if let (Some(world), Some(commit)) = (accepted_world, prepared.commit.as_ref()) {
            if let Some(pending) = commit.lifecycle.as_ref() {
                pending.verify_world(world, commit.madi)?;
            }
        }
        let mut meter = self.preview_host_update_meter(&prepared)?;
        if let Some(bytes) = artifact_bytes {
            meter.set_result_artifact_bytes(bytes)?;
        }
        let PreparedDdnUpdate { mut output, keys_pressed, commit } = prepared;
        let Some(PreparedDdnCommit {
            madi, scene, table_selection_history,
            internal_dispatch, legacy_condition_edges, lifecycle,
        }) = commit else {
            if artifact_bytes.is_some() {
                output.work_cost = meter.receipt();
                *self.work_cost.borrow_mut() = meter;
            }
            self.prev_keys_pressed = keys_pressed;
            return Ok(output);
        };

        output.work_cost = meter.receipt();
        *self.work_cost.borrow_mut() = meter;
        if let Some((projection, _)) = scene {
            self.bogae_history.commit(madi, projection);
        }
        self.prev_keys_pressed = keys_pressed;
        self.table_selection_history = table_selection_history;
        self.internal_dispatch = internal_dispatch;
        self.legacy_condition_edges = legacy_condition_edges;
        if accepted_world.is_some() {
            if let Some(pending) = lifecycle {
                self.lifecycle_active = pending.active;
            }
        } else {
            self.lifecycle_pending = lifecycle;
        }
        Ok(output)
    }

    pub(crate) fn reset_work_cost_for_new_run(&mut self) {
        self.work_cost.borrow_mut().reset_for_new_run();
    }

    #[allow(dead_code)]
    pub fn reset_transient_state(&mut self) {
        self.ordinary_pending_pause = None;
        self.ordinary_pause_parent = None;
        self.ordinary_handed_off = false;
        self.ordinary_slice_budget = None;
        self.prev_keys_pressed = 0;
        if let Some(edges) = self.legacy_condition_edges.as_mut() {
            edges.clear();
        }
        self.lifecycle_active=(None,None);self.lifecycle_pending=None;
        self.bogae_history.clear();
    }

    pub(crate) fn bind_subject_bootstrap(&mut self,stage:crate::unit_wire::subject_execution::SubjectExecutionStage) {
        self.subject_bootstrap=Some(stage);
    }
    pub(crate) fn has_temporary_registration(&self)->bool{self.program.has_temporary_registration()}
    pub(crate) fn saved_program_canonical_ddn(&self)->String{self.program.canonical_ddn()}
    pub(crate) fn saved_program_execution_mode(&self)->ddonirang_lang::ExecutionModeDecision{self.program.execution_mode_decision()}
    /// Borrow the actual recorded initial stage for private checked replay.
    /// This cannot issue a fresh subject world or a Native execution permit.
    pub(crate) fn saved_subject_bootstrap_for_private_replay(&self)->Option<&crate::unit_wire::subject_execution::SubjectExecutionStage> {
        self.subject_bootstrap.as_ref()
    }
    pub(crate) fn saved_initial_subject_world(&self)->Result<Option<ddonirang_core::platform::SubjectWorldStateV1>,String>{
        self.subject_bootstrap.as_ref().map(|stage|stage.committed_snapshot()).transpose()
    }

    pub fn scene_history_snapshot(&self) -> serde_json::Value { self.bogae_history.snapshot() }

    pub(crate) fn bogae_history_for_resume(&self)->&crate::bogae_time::SceneHistory { &self.bogae_history }

    // A3-P11: consumed input history is distinct from a newer host snapshot.
    pub(crate) fn consumed_keys_pressed(&self) -> u64 { self.prev_keys_pressed }
    // A private presentation replay starts from the installed program and
    // its activation, never from the live meter, world or pending work.
    pub(crate) fn fresh_view_replay(&self) -> Self {
        let mut runner = Self::new(self.program.clone(), &self.update_name);
        runner.named_entry_after_definitions = self.named_entry_after_definitions;
        runner.coalesce_logical_cells = self.coalesce_logical_cells;
        runner.tuple_type_plan = self.tuple_type_plan.clone();
        runner.bogae_activation_requested = self.bogae_activation_requested;
        runner.bogae_entry = self.bogae_entry.clone();
        runner.authored_bogae = self.authored_bogae.clone();
        runner.authored_bogae_archive_digest = self.authored_bogae_archive_digest;
        runner.project_asset_registry = self.project_asset_registry.clone();
        runner.source_bound_binary_assets = self.source_bound_binary_assets.clone();
        runner
    }

    /// An isolated observation cursor, never a saved-project or result owner.
    pub(crate) fn fork_for_observation(&self) -> Result<Self, String> {
        if self.ordinary_pending_pause.is_some() || self.ordinary_pause_parent.is_some()
            || self.ordinary_handed_off || self.lifecycle_pending.is_some()
            || self.subject_bootstrap.is_some() || self.capture_contract_conditions
            || self.legacy_condition_edges.is_some() {
            return Err("E_RESUME_EXECUTION_STATE_UNSUPPORTED".into());
        }
        let mut cursor = self.fresh_view_replay();
        cursor.work_cost = Rc::new(RefCell::new(self.work_cost_meter_snapshot()));
        cursor.ordinary_slice_budget = self.ordinary_slice_budget.as_ref()
            .map(|budget| Rc::new(budget.as_ref().clone()));
        cursor.prev_keys_pressed = self.prev_keys_pressed;
        cursor.bogae_history = self.bogae_history.clone();
        cursor.table_selection_history = self.table_selection_history.clone();
        cursor.internal_dispatch = self.internal_dispatch.clone();
        cursor.lifecycle_active = self.lifecycle_active;
        cursor.async_queue_capacity = self.async_queue_capacity;
        Ok(cursor)
    }

    pub(crate) fn table_selection_history_for_rollback(&self)->Option<crate::bogae_time::TableSelectionTimeline> {
        self.table_selection_history.clone()
    }
    pub(crate) fn restore_table_selection_history_after_rollback(&mut self,history:Option<crate::bogae_time::TableSelectionTimeline>) {
        self.table_selection_history=history;
    }

    pub(crate) fn restore_consumed_keys_pressed(&mut self, keys: u64) {
        self.prev_keys_pressed = keys;
    }

    pub fn restore_scene_history(&mut self, history: crate::bogae_time::SceneHistory) {
        self.bogae_history = history;
        self.table_selection_history = None;
    }
}

impl EvalContext<'_> {
    fn finish_requested_work(
        &mut self, locals: &mut ValueBindings, entry: Option<&SeedDef>,
    ) -> Result<(), EvalError> {
        if !self.work_end_requested { return Ok(()); }
        let program = self.program;
        // Only the entry run in this frame can own a closing hook.
        let entry_stmts = entry.and_then(|seed| seed.body.as_ref())
            .into_iter().flat_map(|body| body.stmts.iter());
        for stmt in program.root_stmts.iter().chain(entry_stmts) {
            let Stmt::Hook { kind: ddonirang_lang::HookKind::End, body, .. } = stmt else { continue; };
            self.charge_statement_dispatch(stmt)?;
            if !matches!(self.eval_body(locals, body)?, FlowControl::Continue) || self.aborted {
                return Err("E_WORK_END_CLEANUP: 마무리를 끝내지 못했습니다".to_string().into());
            }
        }
        self.set_resource(WORK_ENDED, Value::Bool(true))
    }

    fn eval_legacy_condition_hooks(
        &mut self,
        locals: &mut ValueBindings,
        edges: &mut BTreeSet<NodeId>,
    ) -> Result<(), EvalError> {
        for edge in [true, false] {
            for stmt in &self.program.root_stmts {
                let (id, condition, body) = match stmt {
                    Stmt::HookWhenBecomes { id, condition, body, .. } if edge => (id, condition, body),
                    Stmt::HookWhile { id, condition, body, .. } if !edge => (id, condition, body),
                    _ => continue,
                };
                self.charge_statement_dispatch(stmt)?;
                let value = self.eval_expr(locals, condition)?;
                let current = match value {
                    Value::Bool(value) => value,
                    Value::None => false,
                    other => {
                        let quantity = unit_value_from_value(&other).map_err(|_| EvalError::ConditionType)?;
                        if !quantity.is_dimensionless() { return Err(EvalError::ConditionType); }
                        quantity.value.raw_i64() != 0
                    }
                };
                // Record the sample taken before the body. A body change can
                // only affect the same hook's next sample, never re-fire it.
                let due = if !edge {
                    current
                } else if current {
                    edges.insert(*id)
                } else {
                    edges.remove(id);
                    false
                };
                if due {
                    match self.eval_body(locals, body)? {
                        FlowControl::Continue if !self.aborted => {},
                        FlowControl::ContinueLoop(span) => return Err(self.continue_outside_loop(span)),
                        _ => return Err("E_RUNTIME_HOOK_CONTROL_FLOW: 조건 훅 밖으로 실행을 벗어날 수 없습니다".to_owned().into()),
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod temporary_runner_tests {
    use super::*;

    #[test]
    fn host_result_artifact_preflight_preserves_parent_and_committed_budget() {
        let text = "매마디:움직씨 := { 2 보여주기. }.";
        let program = DdnProgram::from_v25_source(text, "host-result-artifact.ddn").unwrap();
        let world = NuriWorld::new();
        let parent = world.state_hash();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let limits = StandardResourceLimitsV1 { result_artifact_bytes: 128, ..StandardResourceLimitsV1::CANDIDATE };
        let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        runner.set_sealed_input_bytes(text.len()).unwrap();
        let candidate = runner.poll_ordinary_update_for_host(&world, &input, &HashMap::new(), &BTreeMap::new())
            .unwrap().expect("small execution completes");
        let before = runner.work_cost_receipt();
        let preview = runner.preview_host_update_meter(&candidate).unwrap().receipt();
        assert_eq!(before.counters.committed_madi, 0);
        assert_eq!(preview.counters.committed_madi, 1);
        assert!(matches!(runner.commit_prepared_update_with_artifact(candidate, Some(&world), Some(129)),
            Err(EvalError::WorkCost(failure)) if failure.resource == "result_artifact_bytes"));
        assert_eq!(runner.work_cost_receipt(), before);
        assert_eq!(world.state_hash(), parent);

        let candidate = runner.poll_ordinary_update_for_host(&world, &input, &HashMap::new(), &BTreeMap::new())
            .unwrap().expect("same parent remains executable");
        let accepted = runner.commit_prepared_update_with_artifact(candidate, Some(&world), Some(128)).unwrap();
        assert_eq!(accepted.work_cost.counters.result_artifact_bytes, 128);
        assert_eq!(accepted.work_cost.counters.committed_madi, 1);
        runner.reset_transient_state();
        runner.reset_work_cost_for_new_run();
        let reset = runner.work_cost_receipt();
        assert_eq!(reset.counters, crate::work_cost::WorkCostCounters {
            sealed_input_bytes: text.len() as u64, ..Default::default()
        });
        assert_eq!(reset.limits, limits);
        assert_eq!(reset.cost_table, accepted.work_cost.cost_table);
    }

    #[test]
    fn polled_update_keeps_its_parent_and_commits_output_once_after_reopen() {
        let text = "매마디:움직씨 := { 2 보여주기. 3 보여주기. (4 + 5) 보여주기. }.";
        let program = DdnProgram::from_v25_source(text, "poll-update.ddn").unwrap();
        assert!(program.root_stmts.is_empty());
        let world = NuriWorld::new();
        let parent = world.state_hash();
        let defaults = HashMap::new();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 3, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0, ai_injections: vec![],
            net_events: vec![ddonirang_core::platform::NetEvent {
                sender: "검증".into(), seq: 0, order_key: "검증".into(), payload_detjson: "{}".into(),
                source: ddonirang_core::InputSource::Person,
            }],
            frame_source: ddonirang_core::InputSource::Person,
        };
        let limits = StandardResourceLimitsV1 { slice_work_cost: 2, ..StandardResourceLimitsV1::CANDIDATE };
        let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
        let sealed = {
            let mut first = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
            let budget = first.begin_work_slice().unwrap();
            let progress = first.poll_named_seed_with_input(
                &world, &input, &defaults, None, "매마디", false, None, None,
                Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
                MadiHandoff::Poll { resume: None },
            ).unwrap();
            assert_eq!(first.work_cost_receipt().counters, Default::default());
            assert_eq!(world.state_hash(), parent);
            let PreparedMadiProgress::Paused(sealed) = progress else { panic!("expected a paused update"); };
            sealed
        };

        let mut reopened = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        let budget = reopened.begin_work_slice().unwrap();
        let request = Some(RequestedWorkSlice { budget: &budget, logical_digest: None });
        let mut wrong = input.clone();
        wrong.rng_seed += 1;
        assert!(matches!(reopened.poll_named_seed_with_input(
            &world, &wrong, &defaults, None, "매마디", false, None, None, request, MadiHandoff::Poll { resume: Some(&sealed) },
        ), Err(EvalError::Lifecycle { code: "E_WORK_SLICE_RESUME_STATE", .. })));
        assert_eq!(reopened.work_cost_receipt().counters, Default::default());

        let mut pause = sealed;
        let mut candidate = None;
        for _ in 0..40 {
            match reopened.poll_named_seed_with_input(
                &world, &input, &defaults, None, "매마디", false, None, None, request, MadiHandoff::Poll { resume: Some(&pause) },
            ).unwrap() {
                PreparedMadiProgress::Paused(saved) => {
                    assert_eq!(reopened.work_cost_receipt().counters, Default::default());
                    assert_eq!(world.state_hash(), parent);
                    pause = saved;
                }
                PreparedMadiProgress::Complete(prepared) => {
                    candidate = Some(prepared);
                    break;
                }
            }
        }
        assert_eq!(reopened.work_cost_receipt().counters.committed_madi, 0);
        let accepted = reopened.commit_prepared_update(candidate.expect("resumed to completion"), None).unwrap();
        assert_eq!(accepted.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["2", "3", "9"]);
        assert_eq!(accepted.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", accepted.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(accepted.work_cost, baseline.work_cost);
        assert_eq!(accepted.work_cost.counters.external_events, 1);
        assert_eq!(accepted.work_cost.counters.committed_madi, 1);
    }

    #[test]
    fn ordinary_host_poll_rejects_changed_parameters_and_resumes_once() {
        let text = "매마디:움직씨 := { 2 보여주기. 3 보여주기. (4 + 5) 보여주기. }.";
        let program = DdnProgram::from_v25_source(text, "ordinary-poll.ddn").unwrap();
        let world = NuriWorld::new();
        let parent = world.state_hash();
        let defaults = HashMap::from([("기본".to_string(), Value::Fixed64(Fixed64::from_i64(2)))]);
        let parameters = BTreeMap::from([("정한값".to_string(), Value::Fixed64(Fixed64::from_i64(1)))]);
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 3, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let limits = StandardResourceLimitsV1 { slice_work_cost: 2, ..StandardResourceLimitsV1::CANDIDATE };
        let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = baseline.run_update_with_param_overrides(&world, &input, &defaults, &parameters).unwrap();
        let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        assert!(runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap().is_none());
        assert_eq!(runner.work_cost_receipt().counters, Default::default());
        assert_eq!(world.state_hash(), parent);
        let different = BTreeMap::from([("정한값".to_string(), Value::Fixed64(Fixed64::from_i64(9)))]);
        assert!(matches!(runner.poll_ordinary_update_for_host(&world, &input, &defaults, &different),
            Err(EvalError::Lifecycle { code: "E_WORK_SLICE_RESUME_STATE", .. })));
        assert_eq!(runner.work_cost_receipt().counters, Default::default());
        let mut accepted = None;
        for _ in 0..40 {
            if let Some(candidate) = runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                accepted = Some(candidate);
                break;
            }
            assert_eq!(world.state_hash(), parent);
            assert_eq!(runner.work_cost_receipt().counters, Default::default());
        }
        let output = runner.commit_prepared_update(accepted.expect("completed madi"), None).unwrap();
        assert_eq!(output.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(output.work_cost, baseline.work_cost);
        assert_eq!(output.work_cost.counters.committed_madi, 1);
    }

    #[test]
    fn ordinary_root_host_poll_preserves_prefix_and_parent() {
        let text = "2 보여주기. 값:바른수 := 3. (값 + 6) 보여주기. 10 보여주기.";
        let program = DdnProgram::from_v25_source(text, "ordinary-root-poll.ddn").unwrap();
        assert!(!program.root_stmts.is_empty());
        let world = NuriWorld::new();
        let parent = world.state_hash();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let defaults = HashMap::new();
        let parameters = BTreeMap::new();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
        let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        let mut pauses = 0;
        let mut accepted = None;
        for _ in 0..60 {
            match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                Some(candidate) => { accepted = Some(candidate); break; }
                None => { pauses += 1; }
            }
            assert_eq!(runner.work_cost_receipt().counters, Default::default());
            assert_eq!(world.state_hash(), parent);
        }
        assert!(pauses > 0);
        let output = runner.commit_prepared_update(accepted.expect("completed root program"), None).unwrap();
        assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["2", "9", "10"]);
        assert_eq!(output.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(output.work_cost, baseline.work_cost);
    }

    #[test]
    fn ordinary_root_call_host_pause_rebuilds_recursive_frames_and_output() {
        let text = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. (5 + ((남은=4) 합)) 보여주기.";
        let program = DdnProgram::from_v25_source(text, "root-call-host-poll.ddn").unwrap();
        let world = NuriWorld::new();
        let parent = world.state_hash();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let defaults = HashMap::new();
        let parameters = BTreeMap::new();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
        let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        let mut deepest_pause = 0;
        let mut accepted = None;
        for _ in 0..300 {
            match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                Some(candidate) => { accepted = Some(candidate); break; }
                None => { deepest_pause = deepest_pause.max(runner.ordinary_pending_pause.as_ref().unwrap().depth); }
            }
            assert_eq!(runner.work_cost_receipt().counters, Default::default());
            assert_eq!(world.state_hash(), parent);
        }
        assert!(deepest_pause >= 2, "an open recursive call must cross the host boundary");
        let output = runner.commit_prepared_update(accepted.expect("completed root call"), None).unwrap();
        assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["15"]);
        assert_eq!(output.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(output.work_cost, baseline.work_cost);
    }

    #[test]
    fn ordinary_expression_operand_children_cross_the_host_boundary() {
        let declaration = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. \
            (앞:바른수, 뒤:바른수) 합치기값:바른수:셈씨 := { 합치기값 <- 앞 + 뒤. }. ";
        for body in [
            "((앞=2, 뒤=((남은=4) 합)) 합치기값) 보여주기.",
            "차림[2, ((남은=4) 합), 4] 보여주기.",
            "(2, ((남은=4) 합), 4) 보여주기.",
            "((0 - ((남은=4) 합))) 절댓값 보여주기.",
            "((값=((남은=4) 합)) 제이슨.쓰기) 보여주기.",
            "((시작=0, 끝앞=((남은=4) 합), 간격=2) 범위짓기) 보여주기.",
            "(남은:바른수) 목록바꿈:글:셈씨 := { 자료 := (차림=차림[((남은=남은) 합)], 바꿀셈씨=글로) 바꾸기. 목록바꿈 <- 자료[0]. }. ((남은=4) 목록바꿈) 보여주기.",
            "값:나눔수 := ((남은=4) 합). 값 보여주기.",
            "차림[((남은=4) 합), 2][0] 보여주기.",
            "(앞:바른수, 뒤:바른수) 포장기록:묶음씨 := {}. 자료 := (앞=2, 뒤=((남은=4) 합)) 포장기록. 자료.뒤 보여주기.",
            "포장씨:고름씨 := { $값(앞:바른수, 뒤:바른수). }. 포장씨.$값(앞=2, 뒤=((남은=4) 합)) 보여주기.",
        ] {
            let program = DdnProgram::from_v25_source(&format!("{declaration}{body}"), "operand-child-poll.ddn").unwrap();
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = InputSnapshot {
                tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
                last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
                ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
            };
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 5, ..StandardResourceLimitsV1::CANDIDATE };
            let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
            let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
            let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
            let mut deepest_pause = 0;
            let mut accepted = None;
            for _ in 0..300 {
                match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    Some(candidate) => { accepted = Some(candidate); break; }
                    None => { deepest_pause = deepest_pause.max(runner.ordinary_pending_pause.as_ref().unwrap().depth); }
                }
                assert_eq!(runner.work_cost_receipt().counters, Default::default());
                assert_eq!(world.state_hash(), parent);
            }
            assert!(deepest_pause >= 2, "an open operand's call must suspend: {body}");
            let output = runner.commit_prepared_update(accepted.expect("completed operand child"), None).unwrap();
            assert_eq!(output.display_outputs, baseline.display_outputs);
            assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
            assert_eq!(output.work_cost, baseline.work_cost);
            assert_eq!(output.result_emissions.encode_paused(), baseline.result_emissions.encode_paused());
        }
    }

    #[test]
    fn ordinary_effect_bodies_cross_the_host_boundary() {
        let declaration = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. ";
        let retired="(남은:바른수) 실행:바른수:셈씨 := { 실행 <- 3. (참)이면 { ((남은=남은) 합) 보여주기. }. 실행 <- 4. }. ((남은=4) 실행) 보여주기.";
        let rejected=DdnProgram::from_v25_source(&format!("{declaration}{retired}"),"effect-body-poll.ddn").err().expect("셈씨 출력 금지");
        assert!(rejected.contains("E_SEMSSI_OUTPUT_EFFECT"));
        for body in [
            "(참)이면 { ((남은=4) 합) 보여주기. }.",
            "(참)이면 { 정한값:바른수 := 7. (참)이면 { ((남은=4) 합) 보여주기. }. 정한값 보여주기. }.",
            "(남은:바른수) 실행:움직씨 := { (참)이면 { ((남은=남은) 합) 보여주기. }. }. (남은=4) 실행.",
        ] {
            let program = DdnProgram::from_v25_source(&format!("{declaration}{body}"), "effect-body-poll.ddn").unwrap();
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = InputSnapshot {
                tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
                last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
                ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
            };
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 5, ..StandardResourceLimitsV1::CANDIDATE };
            let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
            let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
            let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
            let mut deepest_pause = 0;
            let mut accepted = None;
            for _ in 0..300 {
                match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    Some(candidate) => { accepted = Some(candidate); break; }
                    None => { deepest_pause = deepest_pause.max(runner.ordinary_pending_pause.as_ref().unwrap().depth); }
                }
                assert_eq!(runner.work_cost_receipt().counters, Default::default());
                assert_eq!(world.state_hash(), parent);
            }
            assert!(deepest_pause >= 2, "an open effect's call must suspend: {body}");
            let output = runner.commit_prepared_update(accepted.expect("completed effect body"), None).unwrap();
            assert_eq!(output.display_outputs, baseline.display_outputs);
            assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
            assert_eq!(output.work_cost, baseline.work_cost);
            assert_eq!(output.result_emissions.encode_paused(), baseline.result_emissions.encode_paused());
        }
    }

    #[test]
    fn ordinary_view_values_cross_the_host_boundary() {
        let declaration = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. ";
        for body in [
            "(범주:\"가\", 높이:2@m) 내보임. \
             (값:바른수) 제목값:글:셈씨 := { 제목값 <- \"높이\". }. \
             보기 := (열들=차림[관찰.범주,관찰.높이], 단위=\"m\", 이름=((값=((남은=4) 합)) 제목값)) 표준보기.막대.",
            "(경과:0.125@s, 위치:0.25@m) 내보임. \
             표 := (열들=차림[관찰.경과,관찰.위치], 시간=((번호=0) 표준시간.고정마디)) 표준보기.결과표. \
             선 := (열들=차림[관찰.경과,관찰.위치], 단위=차림[\"ms\",\"cm\"]) 표준보기.시간선. \
             ((남은=4) 합) 보여주기.",
            "(대상:장면요소값) 자세히:보기값:셈씨 := { 장면 := (요소들=차림[대상],가로범위=차림[-2,2],세로범위=차림[-2,2]) 표준장면.평면. 자세히 <- (장면=장면) 표준보기.장면. }. \
             점 := (중심=차림[0,0],반지름=1) 표준장면.원. \
             자세한보기 := (대상=점,보기법=자세히,시간=((번호=((남은=4) 합) - 10) 표준시간.고정마디)) 표준보개.돋. \
             기본 := (보기=((대상=점) 자세히)) 표준보개.으뜸. \
             짜임 := (관계들=차림[기본,자세한보기]) 표준보개.짜임. ((남은=4) 합) 보여주기.",
        ] {
            let program = DdnProgram::from_v25_source(&format!("{declaration}{body}"), "view-value-poll.ddn").unwrap();
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = InputSnapshot {
                tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
                last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
                ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
            };
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 5, ..StandardResourceLimitsV1::CANDIDATE };
            let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
            let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
            let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
            let mut deepest_pause = 0;
            let mut accepted = None;
            for _ in 0..500 {
                match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    Some(candidate) => { accepted = Some(candidate); break; }
                    None => { deepest_pause = deepest_pause.max(runner.ordinary_pending_pause.as_ref().unwrap().depth); }
                }
                assert_eq!(runner.work_cost_receipt().counters, Default::default());
                assert_eq!(world.state_hash(), parent);
            }
            assert!(deepest_pause >= 2, "an open view operand must suspend");
            let output = runner.commit_prepared_update(accepted.expect("completed view body"), None).unwrap();
            assert_eq!(output.display_outputs, baseline.display_outputs);
            assert_eq!(output.public_observations, baseline.public_observations);
            assert_eq!(output.bogae_projection, baseline.bogae_projection);
            assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
            assert_eq!(output.work_cost, baseline.work_cost);
        }
    }

    #[test]
    fn ordinary_statement_requests_cross_the_host_boundary() {
        let declaration = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. ";
        for (body, expected) in [
            ("(((남은=4) 합) == 10)이면 { 7 보여주기. } 아니면 { 0 보여주기. }.", vec!["7"]),
            ("(거짓)이면 { 0 보여주기. } 아니면 (((남은=4) 합) == 10)이면 { 7 보여주기. } 아니면 { 1 보여주기. }.", vec!["7"]),
            ("정한값:바른수 := ((남은=4) 합). 정한값 보여주기.", vec!["10"]),
            ("{ ((남은=4) 합) == 10 }인 동안 { 7 보여주기. 멈추기. }.", vec!["7"]),
            ("((남은=4) 합) 보여주기. (((남은=3) 합) == 6)이면 { 7 보여주기. }.", vec!["10", "7"]),
        ] {
            let program = DdnProgram::from_v25_source(&format!("{declaration}{body}"), "statement-child-poll.ddn").unwrap();
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = InputSnapshot {
                tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
                last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
                ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
            };
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 5, ..StandardResourceLimitsV1::CANDIDATE };
            let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
            let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
            let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
            let mut deepest_pause = 0;
            let mut accepted = None;
            for _ in 0..300 {
                match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    Some(candidate) => { accepted = Some(candidate); break; }
                    None => { deepest_pause = deepest_pause.max(runner.ordinary_pending_pause.as_ref().unwrap().depth); }
                }
                assert_eq!(runner.work_cost_receipt().counters, Default::default());
                assert_eq!(world.state_hash(), parent);
            }
            assert!(deepest_pause >= 2, "open call must suspend: {body}");
            let output = runner.commit_prepared_update(accepted.expect("completed statement"), None).unwrap();
            assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), expected);
            assert_eq!(output.display_outputs, baseline.display_outputs);
            assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
            assert_eq!(output.work_cost, baseline.work_cost);
            assert_eq!(output.result_emissions.encode_paused(), baseline.result_emissions.encode_paused());
        }
    }

    #[test]
    fn ordinary_value_body_child_calls_cross_the_host_boundary() {
        let declaration = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. ";
        for (body, expected) in [
            ("({ ((남은=4) 합). }한것) 보여주기.", "10"),
            ("({ ({ ((남은=4) 합). }한것). }한것) 보여주기.", "10"),
            ("({ (((남은=4) 합) == 10)이면 { 7. } 아니면 { 0. }. }한것) 보여주기.", "7"),
            ("({ 정한값:바른수 := ((남은=4) 합). 정한값. }한것) 보여주기.", "10"),
        ] {
            let program = DdnProgram::from_v25_source(&format!("{declaration}{body}"), "value-body-child-poll.ddn").unwrap();
            let world = NuriWorld::new();
            let parent = world.state_hash();
            let input = InputSnapshot {
                tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
                last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
                ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
            };
            let defaults = HashMap::new();
            let parameters = BTreeMap::new();
            let limits = StandardResourceLimitsV1 { slice_work_cost: 5, ..StandardResourceLimitsV1::CANDIDATE };
            let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
            let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
            let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
            let mut deepest_pause = 0;
            let mut accepted = None;
            for _ in 0..300 {
                match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                    Some(candidate) => { accepted = Some(candidate); break; }
                    None => { deepest_pause = deepest_pause.max(runner.ordinary_pending_pause.as_ref().unwrap().depth); }
                }
                assert_eq!(runner.work_cost_receipt().counters, Default::default());
                assert_eq!(world.state_hash(), parent);
            }
            assert!(deepest_pause >= 2, "open child call must suspend: {body}");
            let output = runner.commit_prepared_update(accepted.expect("completed value-body child"), None).unwrap();
            assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), [expected]);
            assert_eq!(output.display_outputs, baseline.display_outputs);
            assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
            assert_eq!(output.work_cost, baseline.work_cost);
        }
    }

    #[test]
    fn ordinary_root_value_body_host_pause_rebuilds_nested_iteration() {
        let text = "({ (항목) 차림[1, 2, 3, 4, 5, 6]에 대해 { (항목 + 1). }. 9. }한것) 보여주기.";
        let program = DdnProgram::from_v25_source(text, "value-body-host-poll.ddn").unwrap();
        let world = NuriWorld::new();
        let parent = world.state_hash();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let defaults = HashMap::new();
        let parameters = BTreeMap::new();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 15, ..StandardResourceLimitsV1::CANDIDATE };
        let mut baseline = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = baseline.run_update(&world, &input, &defaults).unwrap();
        let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        let mut pauses = 0;
        let mut accepted = None;
        for _ in 0..60 {
            match runner.poll_ordinary_update_for_host(&world, &input, &defaults, &parameters).unwrap() {
                Some(candidate) => { accepted = Some(candidate); break; }
                None => { pauses += 1; }
            }
            assert_eq!(runner.work_cost_receipt().counters, Default::default());
            assert_eq!(world.state_hash(), parent);
        }
        assert!(pauses > 0, "the only root statement must suspend before publishing its result");
        let output = runner.commit_prepared_update(accepted.expect("completed value body"), None).unwrap();
        assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["9"]);
        assert_eq!(output.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(output.work_cost, baseline.work_cost);
    }

    #[test]
    fn rational_plus_root_values_survive_every_madi_handoff() {
        let text = "ㄱ := (3 - ((8) 제곱근)). ㄴ := (1 + ((5) 제곱근)). ㄷ := ((2) 제곱근). 1 보여주기. ㄱ 보여주기. (ㄴ / 2) 보여주기. ㄷ 보여주기.";
        let program = DdnProgram::from_v25_source(text, "root-archive.ddn").unwrap();
        let world = NuriWorld::new();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let defaults = HashMap::new();
        let params = BTreeMap::new();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let fresh = || DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = fresh().run_update(&world, &input, &defaults).unwrap();
        let texts = baseline.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>();
        assert_eq!(texts, ["1", "3 - √(8)", "1/2 + √(5/4)", "√(2)"]);
        let parent = [8; 32];
        let instance = b"root-test-source";
        let mut runner = fresh();
        let mut handoffs = 0;
        let mut prepared = None;
        for _ in 0..200 {
            if let Some(candidate) = runner.poll_ordinary_update_for_host(&world, &input, &defaults, &params).unwrap() {
                prepared = Some(candidate);
                break;
            }
            let binding = runner.ordinary_archive_binding(&world, &input, &defaults, &params).unwrap();
            runner.bind_ordinary_pause_parent(parent).unwrap();
            let (packet, seal) = runner.hand_off_ordinary_madi(parent, binding, instance.to_vec()).unwrap();
            runner = fresh();
            runner.accept_ordinary_madi(&packet, &seal, parent, binding, instance).unwrap();
            handoffs += 1;
        }
        assert!(handoffs > 3, "handoffs={handoffs}");
        let output = runner.commit_prepared_update(prepared.unwrap(), None).unwrap();
        assert_eq!(output.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(output.work_cost, baseline.work_cost);
    }

    #[test]
    fn second_madi_archive_keeps_the_previous_line_and_replays_the_suffix_once() {
        let text = r#"설정 { 마디수: 2. }.
            채비 { 글월:글 := "가". 헛:바른수 := 0. 합:바른수 := 0. 차례:바른수 := 0. }.
            (매마디)마다 {
                (차례 == 0)이면 { 100 보여주기. } 아니면 {
                    (두) 1..=16에 대해 { 글월 <- 글월 + 글월. }.
                    (번) 1..=12에 대해 {
                        합 <- 합 + 1. 합 보여주기.
                        (ㅁ) 1..=150에 대해 { (글월 == "나")이면 { 헛 <- 헛 + 1. }. }.
                    }.
                }.
                차례 <- 차례 + 1.
            }."#;
        let program = DdnProgram::from_v25_source(text, "two-madi-output.ddn").unwrap();
        let defaults = HashMap::new();
        let params = BTreeMap::new();
        let mut input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let fresh = || DdnRunner::new(program.clone(), "매마디");
        let mut world = ddonirang_core::DetNuri::new();
        let mut continuous = fresh();
        let first = continuous.run_update(world.world(), &input, &defaults).unwrap();
        assert_eq!(first.display_outputs.len(), 1);
        assert_eq!(first.display_outputs[0].text, "100");
        world.apply_patch(&first.patch, 0, &mut ddonirang_core::signals::VecSignalSink::default());
        let before = world.world().state_hash();
        input.tick_id = 1;
        let baseline = continuous.run_update(world.world(), &input, &defaults).unwrap();

        // Repeat the same handoff from the same parent. Compare the unwrapped
        // packet, not account-specific protection bytes.
        let replay = || {
            let mut runner = fresh();
            let mut packets = Vec::new();
            let parent = [8; 32];
            let instance = b"two-madi-output";
            for _ in 0..64 {
                let progress = runner.poll_ordinary_update_for_host(
                    world.world(), &input, &defaults, &params,
                ).unwrap();
                assert_eq!(world.world().state_hash(), before);
                if let Some(candidate) = progress {
                    let output = runner.commit_prepared_update(candidate, None).unwrap();
                    return (packets, output);
                }
                let binding = runner.ordinary_archive_binding(world.world(), &input, &defaults, &params).unwrap();
                runner.bind_ordinary_pause_parent(parent).unwrap();
                let (packet, seal) = runner.hand_off_ordinary_madi(parent, binding, instance.to_vec()).unwrap();
                let mut reopened = fresh();
                assert_eq!(reopened.ordinary_archive_binding(world.world(), &input, &defaults, &params).unwrap(), binding);
                reopened.accept_ordinary_madi(&packet, &seal, parent, binding, instance).unwrap();
                packets.push(packet);
                runner = reopened;
            }
            panic!("second madi did not finish");
        };
        let (packets, resumed) = replay();
        assert!(!packets.is_empty(), "second madi must actually pause");
        assert_eq!(packets, replay().0);
        let check = |output: &DdnRunOutput| {
            let writes = output.patch.ops.iter().filter_map(|op| match op {
                PatchOp::SetResourceValue { tag, value: ResourceValue::List(rows) } if tag == "output_log" => Some(rows.len()),
                _ => None,
            }).collect::<Vec<_>>();
            assert_eq!(writes.len(), 12);
            assert_eq!((writes[0], writes[11]), (2, 13));
            assert_eq!(output.display_outputs.len(), 12);
            for (i, row) in output.display_outputs.iter().enumerate() {
                assert_eq!(row.madi, 1);
                assert_eq!(row.line_no, i as i64 + 2);
                assert_eq!(row.text, (i + 1).to_string());
            }
            let mut result = ddonirang_core::DetNuri::new();
            *result.world_mut() = world.world().clone();
            result.apply_patch(&output.patch, 1, &mut ddonirang_core::signals::VecSignalSink::default());
            let resources = crate::runtime_surface::serialize_world_resources(result.world());
            let log = resources["value_json"]["output_log"].as_array().unwrap();
            assert_eq!(log.len(), 13);
            for (i, row) in log.iter().enumerate() {
                // The JSON view projects Fixed64 fields as floating-point numbers.
                assert_eq!(row["tick"].as_f64(), Some(if i == 0 { 0.0 } else { 1.0 }));
                assert_eq!(row["line_no"].as_f64(), Some((i + 1) as f64));
                assert_eq!(row["text"], if i == 0 { "100".to_string() } else { i.to_string() });
            }
            result.world().state_hash()
        };
        assert_eq!(check(&resumed), check(&baseline));
        assert_eq!(resumed.display_outputs, baseline.display_outputs);
    }

    #[test]
    fn ordinary_madi_handoff_reopens_exact_parent_with_protected_packet() {
        let text = "2 보여주기. 값:바른수 := 3. (값 + 6) 보여주기. 10 보여주기.";
        let program = DdnProgram::from_v25_source(text, "ordinary-archive.ddn").unwrap();
        let world = NuriWorld::new();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let defaults = HashMap::new();
        let params = BTreeMap::new();
        let limits = StandardResourceLimitsV1 { slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let fresh = || DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let baseline = fresh().run_update(&world, &input, &defaults).unwrap();
        let mut outgoing = fresh();
        assert!(outgoing.poll_ordinary_update_for_host(&world, &input, &defaults, &params).unwrap().is_none());
        let binding = outgoing.ordinary_archive_binding(&world, &input, &defaults, &params).unwrap();
        let parent = [8; 32];
        let instance = b"ordinary-test-source";
        outgoing.bind_ordinary_pause_parent(parent).unwrap();
        let (packet, seal) = outgoing.hand_off_ordinary_madi(parent, binding, instance.to_vec()).unwrap();
        assert!(matches!(outgoing.poll_ordinary_update_for_host(&world, &input, &defaults, &params),
            Err(EvalError::Lifecycle { code: "E_WORK_SLICE_HANDED_OFF", .. })));
        assert!(crate::logical_input_tape::MadiPacket::decode(&packet, &seal,
            crate::logical_input_tape::MadiPacketKind::Logical).is_err());
        // The Windows account authenticates stored bytes before providing a new witness.
        #[cfg(windows)]
        let (packet, seal) = {
            let protected = crate::snapshot_v2_durable_transaction::native::transform_madi_archive(&packet, true, &binding).unwrap();
            let mut wrong = binding; wrong[0] ^= 1;
            assert!(crate::snapshot_v2_durable_transaction::native::transform_madi_archive(&protected, false, &wrong).is_err());
            let reopened = crate::snapshot_v2_durable_transaction::native::transform_madi_archive(&protected, false, &binding).unwrap();
            let witness = crate::logical_input_tape::LogicalMadiSeal::for_authenticated_packet(&reopened);
            (reopened, witness)
        };
        let mut incoming = fresh();
        assert_eq!(incoming.ordinary_archive_binding(&world, &input, &defaults, &params).unwrap(), binding);
        assert!(incoming.accept_ordinary_madi(&packet, &seal, [9; 32], binding, instance).is_err());
        incoming.accept_ordinary_madi(&packet, &seal, parent, binding, instance).unwrap();
        assert!(incoming.accept_ordinary_madi(&packet, &seal, parent, binding, instance).is_err());
        let mut prepared = None;
        for _ in 0..60 {
            if let Some(candidate) = incoming.poll_ordinary_update_for_host(&world, &input, &defaults, &params).unwrap() {
                prepared = Some(candidate); break;
            }
        }
        let output = incoming.commit_prepared_update(prepared.unwrap(), None).unwrap();
        assert_eq!(output.display_outputs, baseline.display_outputs);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", baseline.patch.ops));
        assert_eq!(output.work_cost, baseline.work_cost);
    }

    #[test]
    fn prepared_madi_live_slices_keep_one_commit_and_one_external_event() {
        let source = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. 값 := ((남은=4) 합). 값 보여주기.";
        let program = DdnProgram::from_v25_source(source, "prepared-slices.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let input = InputSnapshot {
            tick_id: 0,
            dt: crate::input_receipt::alpha_host_dt(),
            rng_seed: 0,
            keys_pressed: 0,
            last_key_name: String::new(),
            pointer_x_i32: 0,
            pointer_y_i32: 0,
            ai_injections: vec![],
            net_events: vec![ddonirang_core::platform::NetEvent {
                sender: "검증".into(), seq: 0, order_key: "검증".into(),
                payload_detjson: "{}".into(), source: ddonirang_core::InputSource::Person,
            }],
            frame_source: ddonirang_core::InputSource::Person,
        };
        let limits = StandardResourceLimitsV1 {
            slice_work_cost: 3,
            slice_external_events: 1,
            ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut whole = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let prepared = whole.prepare_named_seed_with_input(
            &world, &input, &defaults, None, "매마디", false, None, None, None,
        ).unwrap();
        let whole = whole.commit_prepared_update(prepared, None).unwrap();
        let mut ordinary = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let output = ordinary.run_update(&world, &input, &defaults).unwrap();
        assert!(ordinary.ordinary_slice_budget.as_ref().unwrap().renewals() > 1);
        assert!(!whole.work_cost.slice_limits_enforced);
        let mut admitted_receipt = whole.work_cost.clone();
        admitted_receipt.slice_limits_enforced = true;
        assert_eq!(output.work_cost, admitted_receipt);
        assert_eq!(format!("{:?}", output.patch.ops), format!("{:?}", whole.patch.ops));
        assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["10"]);

        let mut sliced = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
        let candidate = sliced.prepare_named_seed_with_input(
            &world, &input, &defaults, None, "매마디", false, None, None,
            Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
        ).unwrap();
        assert!(budget.renewals() > 1);
        assert_eq!(sliced.work_cost_receipt().counters.committed_madi, 0);
        let sliced = sliced.commit_prepared_update(candidate, None).unwrap();
        assert_eq!(sliced.work_cost, admitted_receipt);
        assert_eq!(sliced.work_cost.counters.committed_madi, 1);
        assert_eq!(sliced.work_cost.counters.external_events, 1);
        assert_eq!(sliced.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["10"]);
        assert_eq!(format!("{:?}", sliced.patch.ops), format!("{:?}", whole.patch.ops));

        let zero = StandardResourceLimitsV1 { slice_work_cost: 0, ..limits };
        let mut refused = DdnRunner::new(program, "매마디").with_standard_resource_limits(zero);
        let budget = WorkSliceBudget::begin(&refused.work_cost.borrow());
        let result = refused.prepare_named_seed_with_input(
            &world, &input, &defaults, None, "매마디", false, None, None,
            Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
        );
        assert!(matches!(result, Err(EvalError::WorkCost(error)) if error.resource == "slice_work_cost"));
        assert_eq!(refused.work_cost_receipt().counters, Default::default());
    }

    #[test]
    fn ordinary_madi_slice_budget_carries_committed_madi_across_updates() {
        let source = "(매마디)마다 { 1 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "ordinary-slice-madi.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let mut input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![], frame_source: ddonirang_core::InputSource::Person,
        };
        let limits = StandardResourceLimitsV1 { slice_committed_madi: 1, ..StandardResourceLimitsV1::CANDIDATE };
        let mut runner = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        runner.run_update(&world, &input, &defaults).unwrap();
        let budget = Rc::clone(runner.ordinary_slice_budget.as_ref().unwrap());
        assert_eq!(budget.renewals(), 0);
        assert!(runner.reached_work_slice(&budget));
        input.tick_id = 1;
        let output = runner.run_update(&world, &input, &defaults).unwrap();
        assert!(Rc::ptr_eq(&budget, runner.ordinary_slice_budget.as_ref().unwrap()));
        assert_eq!(budget.renewals(), 1);
        assert_eq!(output.work_cost.counters.committed_madi, 2);
        assert!(runner.reached_work_slice(&budget));
    }

    #[test]
    fn prepared_madi_slice_keeps_selection_target_and_evaluated_range_bound() {
        let source = "(시작값:바른수) 끝구하기:바른수:셈씨 := { 끝구하기 <- 시작값 + 1 + 1. }. \
            자료 := 차림[11,22,33]. 처음 := 1. \
            자료[((시작값=0) 끝구하기)] 보여주기. \
            조각 := 자료[처음..((시작값=1) 끝구하기)]. 조각[0] 보여주기.";
        let program = DdnProgram::from_v25_source(source, "selection-slice.ddn").unwrap();
        let input = InputSnapshot {
            tick_id: 0, dt: crate::input_receipt::alpha_host_dt(), rng_seed: 0, keys_pressed: 0,
            last_key_name: String::new(), pointer_x_i32: 0, pointer_y_i32: 0,
            ai_injections: vec![], net_events: vec![],
            frame_source: ddonirang_core::InputSource::Person,
        };
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let limits = StandardResourceLimitsV1 {
            slice_work_cost: 1, ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut whole = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let whole = whole.run_update(&world, &input, &defaults).unwrap();
        let mut sliced = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        let budget = sliced.begin_work_slice().unwrap();
        let candidate = sliced.prepare_named_seed_with_input(
            &world, &input, &defaults, None, "매마디", false, None, None,
            Some(RequestedWorkSlice { budget: &budget, logical_digest: None }),
        ).unwrap();
        assert!(budget.renewals() > 1);
        let sliced = sliced.commit_prepared_update(candidate, None).unwrap();
        assert_eq!(sliced.work_cost, whole.work_cost);
        assert_eq!(sliced.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["33", "22"]);
    }

    #[test]
    fn prepared_logical_madi_binds_order_and_held_state_across_slices() {
        use crate::logical_input_tape::{ChannelKind, EventKind, LogicalEvent, LogicalInputBinding, LogicalSnapshot};
        let source = "(매마디)마다 { 사건들 := () 입력사상.사건들. (사건들) 길이 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "logical-slices.ddn").unwrap();
        let world = NuriWorld::new();
        let defaults = HashMap::new();
        let held = BTreeMap::from([("왼쪽".into(), false)]);
        let binding = LogicalInputBinding {
            source_profile: crate::logical_input_tape::LOGICAL_INPUT_PROFILE.into(),
            input_schema: "test.schema@1".into(),
            channel_registry: "test.channels@1".into(),
            source_revision: program.source_identity.clone(),
            initial_world: world.state_hash().to_hex(),
            initial_rng: 7,
            recording_policy: "test.recording@1".into(),
            integrity_policy: "test.integrity@1".into(),
            madi_hz: crate::input_receipt::alpha2_host_madi_hz(),
            dt_raw: crate::input_receipt::alpha_host_dt().raw_i64(),
            channels: BTreeMap::from([("왼쪽".into(), ChannelKind::Control)]),
            initial_held: held.clone(),
        };
        let snapshot = LogicalSnapshot {
            madi: 0, held: held.clone(), events: vec![
                LogicalEvent { ordinal: 0, channel: "왼쪽".into(), event: EventKind::Press },
                LogicalEvent { ordinal: 1, channel: "왼쪽".into(), event: EventKind::Release },
            ],
        };
        let digest = |binding, snapshot, held| crate::logical_input_tape::slice_input_digest(
            binding, &crate::logical_input_tape::snapshot_digest(snapshot).unwrap(), held,
        ).unwrap();
        let sealed = digest(&binding, &snapshot, Some(&held));
        assert_ne!(sealed, digest(&binding, &snapshot, None));
        let mut foreign = binding.clone();
        foreign.channel_registry.push('2');
        assert_ne!(sealed, digest(&foreign, &snapshot, Some(&held)));
        let mut changed = snapshot.clone();
        changed.events[1].ordinal = 2;
        assert_ne!(sealed, digest(&binding, &changed, Some(&held)));

        let limits = StandardResourceLimitsV1 {
            slice_work_cost: 3, slice_external_events: 1, ..StandardResourceLimitsV1::CANDIDATE
        };
        let mut whole = DdnRunner::new(program.clone(), "매마디").with_standard_resource_limits(limits);
        let (whole, whole_input, _) = whole.run_logical_update_with_budget(
            &world, &binding, &snapshot, &defaults, Some(&held), None,
        ).unwrap();
        let mut sliced = DdnRunner::new(program, "매마디").with_standard_resource_limits(limits);
        let budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
        let invalid_held = BTreeMap::new();
        let Err(refused) = sliced.run_logical_update_with_budget(
            &world, &binding, &snapshot, &defaults, Some(&invalid_held), Some(&budget),
        ) else { panic!("논리 입력이 이전 눌림 상태 없이 승인됐습니다"); };
        assert!(refused.contains("E_LOGICAL_INPUT_STATE"), "{refused}");
        assert_eq!(sliced.work_cost_receipt().counters, Default::default());

        let (sliced, sliced_input, _) = sliced.run_logical_update_with_budget(
            &world, &binding, &snapshot, &defaults, Some(&held), Some(&budget),
        ).unwrap();
        assert!(budget.renewals() > 1);
        assert_eq!(sliced_input, whole_input);
        assert!(!whole.work_cost.slice_limits_enforced);
        let mut admitted_receipt = whole.work_cost.clone();
        admitted_receipt.slice_limits_enforced = true;
        assert_eq!(sliced.work_cost, admitted_receipt);
        assert_eq!(sliced.work_cost.counters.committed_madi, 1);
        assert_eq!(sliced.work_cost.counters.external_events, 2);
        assert_eq!(sliced.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["2"]);
        assert_eq!(format!("{:?}", sliced.patch.ops), format!("{:?}", whole.patch.ops));
    }

    #[test]
    fn root_statement_and_function_body_charge_one_dispatch_per_statement() {
        for (source, entry, expected_dispatches) in [
            ("1 보여주기. 2 보여주기.", "매마디", 4),
            ("실행:움직씨 := { 1 보여주기. 2 보여주기. }.", "실행", 5),
        ] {
            let program = DdnProgram::from_v25_source(source, "statement-dispatch.ddn").unwrap();
            let mut runner = DdnRunner::new(program, entry);
            let input = InputSnapshot {
                tick_id: 0,
                dt: crate::input_receipt::alpha_host_dt(),
                rng_seed: 0,
                keys_pressed: 0,
                last_key_name: String::new(),
                pointer_x_i32: 0,
                pointer_y_i32: 0,
                ai_injections: vec![],
                net_events: vec![],
                frame_source: ddonirang_core::InputSource::Person,
            };
            let output = runner.run_update(&NuriWorld::new(), &input, &HashMap::new()).unwrap();
            assert_eq!(output.display_outputs.iter().map(|row| row.text.as_str()).collect::<Vec<_>>(), ["1", "2"]);
            assert_eq!(output.work_cost.counters.base_dispatches, expected_dispatches);
        }
    }

    #[test]
    fn rd698_cloned_program_starts_independent_runners() {
        let mut program = DdnProgram::from_v25_source("병사:임자 := { 이름:글. }.", "병사.ddn").unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let first = DdnRunner::new(program.clone(), "매마디");
        let second = DdnRunner::new(program, "매마디");
        let a = first.subject_bootstrap.as_ref().unwrap();
        let b = second.subject_bootstrap.as_ref().unwrap();
        let first_frame = a.committed_snapshot().unwrap();
        let second_frame = b.committed_snapshot().unwrap();
        assert_eq!(first_frame.subject_custody, second_frame.subject_custody);
        assert_ne!(first_frame.temporary_scope, second_frame.temporary_scope);
        assert!(a.stage_committed(&first_frame).is_ok());
        assert!(b.stage_committed(&second_frame).is_ok());
        assert!(a.stage_committed(&second_frame).is_err());
        assert!(b.stage_committed(&first_frame).is_err());
    }
}

#[cfg(test)]
mod malformed_resource_admission_tests {
    use super::*;

    fn input() -> InputSnapshot {
        InputSnapshot {tick_id:0,dt:Fixed64::from_i64(1),keys_pressed:0,last_key_name:String::new(),
            pointer_x_i32:0,pointer_y_i32:0,ai_injections:Vec::new(),net_events:Vec::new(),
            frame_source:ddonirang_core::InputSource::Person,rng_seed:0}
    }

    #[test]
    fn malformed_tensor_world_is_rejected_before_candidate_without_panic() {
        for value in [ResourceValue::BasicTensorV1(Vec::new()),
            ResourceValue::BasicTensorV1(vec![255]),
            ResourceValue::List(vec![ResourceValue::BasicTensorV1(vec![255])])] {
            let program=DdnProgram::from_source("매틱:움직씨 = { }","tensor-admission.ddn").unwrap();
            let mut runner=DdnRunner::new(program,"매틱");
            let mut world=NuriWorld::new();world.set_resource_value("표본".into(),value);
            let before=world.state_hash();
            let error=runner.run_update(&world,&input(),&HashMap::new()).err().expect("reject malformed carrier");
            assert!(error.to_string().starts_with("E_RESOURCE_SNAPSHOT_INVALID: Tensor 복원 검증 실패:"));
            assert_eq!(world.state_hash(),before);
        }
    }

    #[test]
    fn normal_resource_world_keeps_existing_runner_conversion() {
        for value in [None,Some(ResourceValue::String("정상".into()))] {
            let program=DdnProgram::from_source("매틱:움직씨 = { }","tensor-control.ddn").unwrap();
            let mut runner=DdnRunner::new(program,"매틱");let mut world=NuriWorld::new();
            if let Some(value)=value {world.set_resource_value("표본".into(),value);}
            let before=world.state_hash();runner.run_update(&world,&input(),&HashMap::new()).unwrap();
            assert_eq!(world.state_hash(),before);
        }
    }

    #[test]
    fn subject_payload_in_ordinary_resource_is_rejected_without_world_change() {
        let slots=ddonirang_core::nominal::NominalSlotTableV1::from_slots([1;32],&[],8192,100).unwrap();
        let payload=ResourceValue::SubjectPayloadV1(std::sync::Arc::new(slots));
        for value in [payload.clone(),ResourceValue::List(vec![payload])] {
            let program=DdnProgram::from_source("매틱:움직씨 = { }","subject-resource-admission.ddn").unwrap();
            let mut runner=DdnRunner::new(program,"매틱");let mut world=NuriWorld::new();
            world.set_resource_value("표본".into(),value);let before=world.state_hash();
            let error=runner.run_update(&world,&input(),&HashMap::new()).err().expect("reject ordinary-resource payload");
            assert!(error.to_string().starts_with("E_RESOURCE_SNAPSHOT_INVALID:"));
            assert_eq!(world.state_hash(),before);
        }
    }
}

