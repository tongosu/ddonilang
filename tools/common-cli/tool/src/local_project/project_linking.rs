//! 작품 모듈을 연결하는 기존 처리. 구조체 정체와 오류 처리는 부모와 동일하다.
// F5: 이 linker가 소유한 graph의 module_paths/module_sources는 함께 삽입한다.
// closure 경로는 같은 정규 원문 map에 존재하고 directives도 같은 모듈 키로 만든다.
// DFS는 없는 import/순환을 거부한 뒤 순서를 확정하므로 후속 키 접근은 그 집합 안이다.
// 시작 모듈은 checked get으로 확인하며 matches[0]은 len()!=1 단락 평가 뒤에만 읽는다.
// 원래 raw source.files에서 머리를 찾는 별도 조회는 이 map 근거로 보장되지 않는다.
// 보존한 legacy linker는 현재 호출이 없는 후보이며 새 기능/입구로 수용하지 않는다.
use ddonirang_lang::lexer::lesson_words::JA;
use super::*;
use crate::ddn_runtime::first_lifecycle_hook;

#[path = "embedded_gaji.rs"]
mod embedded_gaji;
#[path = "gaji_action.rs"]
mod gaji_action;

pub(super) fn prepare_logic_callable_authored_execution(source:VirtualProjectSource,syntax:ddonirang_lang::ddl::CheckedJ1Profile,
    context:Arc<ddonirang_lang::parser::RegisteredLogicCallableContext>,
)->Result<AuthoredPreparation,LocalProjectError>{
    let activation=context.activation().ok_or_else(||LocalProjectError::new("E_DDL_ACTIVATION_REQUIRED","명시 내장 모듈 결속이 없습니다"))?;
    if activation.target!="logic"||!context.profile().is_logic_builtin(){return Err(LocalProjectError::new("E_LOGIC_PROVIDER_REQUIRED","등록된 논리 builtin 공급이 필요합니다"));}
    let graph=build_project_graph_selected(source.clone(),Some(syntax))?;
    if graph.module_paths.contains_key(&activation.target){return Err(LocalProjectError::new("E_LOGIC_PROVIDER_COLLISION","같은 이름의 사용자 모듈과 builtin을 추측 선택하지 않습니다"));}
    if graph.module_sources.len()!=1||graph.module_sources.values().next().map(Vec::len)!=Some(1){
        return Err(LocalProjectError::new("E_LOGIC_SINGLE_ENTRY_SCOPE","첫 builtin 실행은 실제 단일 소비 모듈을 사용합니다"));
    }
    let path=&graph.entry_path;
    let file=source.files.iter().find(|f|&f.path==path).ok_or_else(||LocalProjectError::new("E_LOGIC_SOURCE_REQUIRED","소비 원문이 없습니다"))?;
    let program=ddonirang_lang::Parser::parse_with_logic_callable_context(&file.utf8_text,path,syntax,context)
        .map_err(|e|{
            let mut error=LocalProjectError::with_path_span(e.j1_source_code(),path,e.message,(e.span.start,e.span.end));
            error.phase=Some("lang_parse");error
        })?;
    let candidates=program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|(Some(&seed.canonical_name)==graph.start_definition.as_ref()).then_some(seed)).collect::<Vec<_>>();
    if !program.root_stmts.is_empty()||candidates.len()!=1||candidates[0].seed_kind!=ddonirang_lang::SeedKind::Umjikssi
        ||!candidates[0].params.is_empty()||candidates[0].body.is_none(){
        return Err(LocalProjectError::new("E_PROJECT_START_DEFINITION","시작은 같은 모듈의 인자 없는 움직씨 하나여야 합니다"));
    }
    Ok(AuthoredPreparation{source:file.utf8_text.clone(),linked_entry_source:None,target_path:path.clone(),start_definition:graph.start_definition,
        source_map:vec![LinkedSourceSegment{generated_start:0,generated_end:file.utf8_text.len(),source_path:path.clone(),source_boundaries:(0..=file.utf8_text.len()).collect()}],
        // Builtin identities are not imported authored-source declarations.
        imported_definitions:BTreeSet::new(),original_declarations:Vec::new()})
}

pub(super) fn build_linked_project(
    source: VirtualProjectSource,
    target_path_override: Option<&str>,
) -> Result<LinkedProject, LocalProjectError> {
    let project_asset_registry = project_asset_registry_from_source(&source)?;
    build_linked_project_with_options(source, target_path_override, true, project_asset_registry)
}

/// Links the modules and resolves the names without running the work. The
/// editor asks for this on every change, so a long or endless loop in the
/// source must not hold it. `value` and `output_rows` stay empty.
pub(super) fn build_linked_project_without_run(
    source: VirtualProjectSource,
) -> Result<LinkedProject, LocalProjectError> {
    let source_profile = project_source_profile(&source, None)?;
    let project_asset_registry = project_asset_registry_from_source(&source)?;
    let linked = build_linked_project_with_options(source.clone(), None, false, project_asset_registry)?;
    // A library without a start is not run by the other entry either.
    let Some(target) = linked.start_definition.as_deref() else { return Ok(linked) };
    // The same reading as the read-only preparation of a run
    // (`source_resolution`): the start's source is linked and prepared, and no
    // statement of it runs. A name error still reaches the editor; what only a
    // run finds (dividing by zero, a value of the wrong kind) waits for the run.
    let graph = build_project_graph_for_gaji(source.clone())?;
    let Some(target_path) = graph.targets.get(target).cloned() else { return Ok(linked) };
    let prepared = build_linked_project_with_options(source, Some(&target_path), false, None)?;
    // The start is named for the reading, as it is for a run.
    let _start = crate::branch_names::ProjectStart::named(Some(target));
    let registered_entry = prepared.entry_source.as_ref().filter(|entry| entry.gaji_ddl().is_some()).cloned();
    runtime_surface::execution_envelope_from_project_source(
        &prepared.execution_source, &target_path, Some(1), Some(source_profile), registered_entry,
    ).map_err(|error| LocalProjectError::from_execution_diagnostic(prepared.remap_execution_diagnostic(error)))?;
    Ok(linked)
}

pub(super) fn prepare_public_callable_authored_execution(
    source:VirtualProjectSource,artifact:&crate::authored_project::PublicCallableProjectArtifactV4,
)->Result<AuthoredPreparation,LocalProjectError>{
    let context=artifact.restore_context().map_err(|e|LocalProjectError::new("E_DDL_V4_SOURCE_OWNER",e))?;
    let snapshot=&artifact.source_snapshot;
    if snapshot.root_path.as_deref()!=Some(source.root_path.as_str())||snapshot.entry_path!=source.entry_path
        ||snapshot.files.len()!=source.files.len()||snapshot.files.iter().any(|file|!source.files.iter().any(|raw|raw.path==file.path&&raw.utf8_text.as_bytes()==file.text.as_bytes())){
        return Err(LocalProjectError::new("E_DDL_V4_SOURCE_OWNER","실제 소비 작품의 원자료와 공급이 다릅니다"));
    }
    if artifact.has_installed_gaji() {
        let graph = build_project_graph_for_gaji(source.clone())?;
        let lock = build_project_gaji_lock(source.clone(), true)?;
        let linked = super::gaji_ddl_lock::link(&source, &graph, &lock)?
            .ok_or_else(|| LocalProjectError::new("E_GAJI_DDL_SELECTION_REQUIRED", "저장된 가지 DDL 결속이 없습니다"))?;
        return Ok(AuthoredPreparation::from_linked_project(linked));
    }
    let graph = build_project_graph_selected(source.clone(), context.compiler_context().consumer_j1())?;
    let path=artifact.consumer_path();
    if graph.entry_path!=path||graph.module_sources.len()!=1||graph.module_sources.values().next().map(Vec::len)!=Some(1){
        return Err(LocalProjectError::new("E_DDL_NATIVE_SINGLE_ENTRY_SCOPE","소비 시작 원문은 실제 단일 모듈 원문을 사용합니다; 원본의 전체 공개 분모는 축소하지 않습니다"));
    }
    let file=source.files.iter().find(|file|file.path==path).ok_or_else(||LocalProjectError::new("E_DDL_CONSUMER_SOURCE_REQUIRED","소비 원문이 없습니다"))?;
    context.verify_runtime_activation(&file.utf8_text,path).map_err(|e|LocalProjectError::new("E_DDL_V4_SOURCE_OWNER",e))?;
    let program=ddonirang_lang::parser::Parser::parse_with_public_callable_context(&file.utf8_text,path,context.compiler_context().clone())
        .map_err(|e|LocalProjectError::with_path("E_DDL_NATIVE_SOURCE_PARSE",path,e.to_string()))?;
    if !program.root_stmts.is_empty(){return Err(LocalProjectError::with_path("E_PROJECT_TOP_LEVEL_EXECUTION",path,"실행 문장은 실제 시작 움직씨 본문에 작성해 주세요"));}
    let matches=program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|(Some(&seed.canonical_name)==graph.start_definition.as_ref()).then_some(seed)).collect::<Vec<_>>();
    if matches.len()!=1||matches[0].seed_kind!=ddonirang_lang::SeedKind::Umjikssi||!matches[0].params.is_empty()||matches[0].body.is_none(){
        return Err(LocalProjectError::new("E_PROJECT_START_DEFINITION","시작은 같은 모듈의 인자 없는 움직씨 정의 하나를 가리켜야 합니다"));
    }
    Ok(AuthoredPreparation{source:file.utf8_text.clone(),linked_entry_source:None,target_path:path.into(),start_definition:graph.start_definition,
        source_map:vec![LinkedSourceSegment{generated_start:0,generated_end:file.utf8_text.len(),source_path:path.into(),source_boundaries:(0..=file.utf8_text.len()).collect()}],
        imported_definitions:BTreeSet::new(),original_declarations:Vec::new()})
}

pub(super) fn prepare_first_callable_authored_execution(
    source:VirtualProjectSource,first:&crate::authored_project::FirstCallableAuthoredContext,
)->Result<AuthoredPreparation,LocalProjectError>{
    let (path,text)=first.checked_native_source(&source).map_err(|e|LocalProjectError::new("E_DDL_NATIVE_SOURCE_OWNER",e))?;
    let graph=build_project_graph(source.clone())?;
    if graph.entry_path!=path||graph.module_sources.len()!=1||graph.module_sources.values().next().map(Vec::len)!=Some(1){return Err(LocalProjectError::new("E_DDL_NATIVE_SINGLE_ENTRY_SCOPE","한정 일본어 호출은 실제 시작 원문 하나를 사용합니다"));}
    let program=first.parse_consumer_owned_program(text,path).map_err(|e|LocalProjectError::with_path("E_DDL_NATIVE_SOURCE_PARSE",path,e))?;
    if !program.root_stmts.is_empty(){return Err(LocalProjectError::with_path("E_PROJECT_TOP_LEVEL_EXECUTION",path,"실행 문장은 실제 시작 움직씨 본문에 작성해 주세요"));}
    let matches=program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|(Some(&seed.canonical_name)==graph.start_definition.as_ref()).then_some(seed)).collect::<Vec<_>>();
    if matches.len()!=1||matches[0].seed_kind!=ddonirang_lang::SeedKind::Umjikssi||!matches[0].params.is_empty()||matches[0].body.is_none(){return Err(LocalProjectError::new("E_PROJECT_START_DEFINITION","시작은 같은 모듈의 인자 없는 움직씨 정의 하나를 가리켜야 합니다"));}
    Ok(AuthoredPreparation{source:text.into(),linked_entry_source:None,target_path:path.into(),start_definition:graph.start_definition,
        source_map:vec![LinkedSourceSegment{generated_start:0,generated_end:text.len(),source_path:path.into(),source_boundaries:(0..=text.len()).collect()}],
        imported_definitions:BTreeSet::new(),original_declarations:Vec::new()})
}

pub(super) fn build_linked_project_with_options(
    source: VirtualProjectSource,
    target_path_override: Option<&str>,
    run_for_symbol_values: bool,
    project_asset_registry: Option<Arc<ProjectAssetRegistry>>,
) -> Result<LinkedProject, LocalProjectError> {
    build_linked_project_selected(source,target_path_override,run_for_symbol_values,project_asset_registry,None,None,None)
}
pub(super) fn build_linked_project_with_j1_profile(source:VirtualProjectSource,target_path_override:Option<&str>,run_for_symbol_values:bool,project_asset_registry:Option<Arc<ProjectAssetRegistry>>,profile:ddonirang_lang::ddl::CheckedJ1Profile)->Result<LinkedProject,LocalProjectError>{
    build_linked_project_selected(source,target_path_override,run_for_symbol_values,project_asset_registry,Some(profile),None,None)
}
/// Link an explicitly checked B1 module through the ordinary project graph.
pub(super) fn link_checked_logic_module(
    source: VirtualProjectSource,
    path: &str,
    syntax: ddonirang_lang::ddl::CheckedJ1Profile,
    context: Arc<ddonirang_lang::parser::RegisteredLogicCallableContext>,
) -> Result<(AuthoredPreparation, ddonirang_lang::CanonProgram), LocalProjectError> {
    let file = source.files.iter().find(|file| file.path == path)
        .ok_or_else(|| LocalProjectError::with_path("E_LOGIC_SOURCE_REQUIRED", path, "소비 원문이 없습니다"))?;
    let original = ddonirang_lang::Parser::parse_with_logic_callable_context(&file.utf8_text, path, syntax, context)
        .map_err(|error| LocalProjectError::with_path_span(error.j1_source_code(), path, error.message, (error.span.start, error.span.end)))?;
    let linked = build_linked_project_selected(source, None, false, None, Some(syntax), Some((path, &original)), None)?;
    let preparation = AuthoredPreparation::from_linked_project(linked);
    let mut program = ddonirang_lang::Parser::parse_j1_v25_with_mode(
        &preparation.source, &preparation.target_path, syntax, ParseMode::Strict,
    ).map_err(|error| LocalProjectError::with_path_span(error.j1_source_code(), &preparation.target_path, error.message, (error.span.start, error.span.end)))?;
    carry_linked_logic(&preparation, &mut program, path, &original)?;
    Ok((preparation, program))
}

fn carry_linked_logic(
    preparation: &AuthoredPreparation, program: &mut ddonirang_lang::CanonProgram,
    path: &str, original: &ddonirang_lang::CanonProgram,
) -> Result<(), LocalProjectError> {
    let segment = preparation.source_map.iter().find(|segment| segment.source_path == path)
        .ok_or_else(|| LocalProjectError::with_path("E_LOGIC_SOURCE_REQUIRED", path, "링크한 소비 원문이 없습니다"))?;
    let range = Span::new(segment.generated_start, segment.generated_end);
    program.carry_logic_module_calls(original, range, |span| {
        let (owner, span) = preparation.original_span(span).ok()?;
        (owner == path).then_some(span)
    }).map_err(|error| LocalProjectError::with_path("E_LOGIC_LINKED_SOURCE_SITE_MISMATCH", path, error.message))
}

/// Link the local graph and bind both providers at their verified call sites.
/// The runtime still checks the admitted project captures and B1 proofs.
pub(super) fn link_checked_multilang_modules(
    project: &crate::authored_project::ProjectArtifact,
    public: &crate::authored_project::PublicCallableAuthoredContext,
    logic: &crate::authored_project::registration::logic_dependency::CheckedLogicDependency,
) -> Result<LinkedMultilangProgram, LocalProjectError> {
    let (public_path, prefix) = public.linked_module_prefix(project).map_err(|error|
        LocalProjectError::new("E_DDL_CONSUMER_SOURCE_OWNER_REQUIRED", error))?;
    let logic_path = logic.consumer_source_path();
    if public_path == logic_path {
        return Err(LocalProjectError::with_path("E_LOGIC_SOURCE_CONTEXT_CONFLICT", public_path,
            "한 모듈에 두 외부 등록을 결속할 수 없습니다"));
    }
    let syntax = public.compiler_context().consumer_j1().ok_or_else(|| LocalProjectError::new("E_J1_PROFILE_REQUIRED", "J1 판본이 필요합니다"))?;
    logic.verify_production_profile().map_err(|error| LocalProjectError::with_path(
        "E_LOGIC_DEPENDENCY_PAYLOAD", logic_path, error))?;
    let logic_context = logic.restore_context(project, &[]).map_err(|error| LocalProjectError::with_path(
        "E_LOGIC_DEPENDENCY_PAYLOAD", logic_path, error))?;
    let logic_file = project.source_snapshot.files.iter().find(|file| file.path == logic_path)
        .ok_or_else(|| LocalProjectError::with_path("E_LOGIC_SOURCE_REQUIRED", logic_path, "등록 원문이 없습니다"))?;
    let logic_program = ddonirang_lang::Parser::parse_with_logic_callable_context(
        &logic_file.text, logic_path, syntax, logic_context.clone(),
    ).map_err(|error| LocalProjectError::with_path_span(
        error.j1_source_code(), logic_path, error.message, (error.span.start, error.span.end),
    ))?;
    let source = crate::authored_project::snapshot_source_selected(&project.source_snapshot, Some(syntax))
        .map_err(|error| LocalProjectError::new("E_PROJECT_SOURCE_ADMISSION", error))?;
    let linked = build_linked_project_selected(
        source, None, false, None, Some(syntax),
        Some((logic_path, &logic_program)), Some((public_path, &prefix)),
    )?;
    let preparation = AuthoredPreparation::from_linked_project(linked);
    let mut program = ddonirang_lang::Parser::parse_j1_linked_public_consumer(
        &preparation.source, &preparation.target_path, syntax, public.compiler_context(),
    ).map_err(|error| linked_multilang_parse_error(&preparation, error))?;
    carry_linked_logic(&preparation, &mut program, logic_path, &logic_program)?;

    let public_file = project.source_snapshot.files.iter().find(|file| file.path == public_path)
        .ok_or_else(|| LocalProjectError::with_path("E_DDL_CONSUMER_SOURCE_REQUIRED", public_path, "등록 원문이 없습니다"))?;
    let original = ddonirang_lang::Parser::parse_unlinked_j1_module(&public_file.text, public_path, syntax)
        .map_err(|error| LocalProjectError::with_path_span(
            error.j1_source_code(), public_path, error.message, (error.span.start, error.span.end),
        ))?;
    let [TopLevelItem::SeedDef(original_seed)] = original.items.as_slice() else {
        return Err(LocalProjectError::with_path("E_MULTILANG_PUBLIC_CALLER_SCOPE", public_path,
            "사용자 DDL을 호출하는 로컬 함수 하나가 필요합니다"));
    };
    let mut linked_seeds = program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)| {
        let (path, span) = preparation.original_span(seed.span).ok()?;
        (path == public_path && span == original_seed.span).then_some(seed)
    });
    let mismatch = || LocalProjectError::with_path_span(
        "E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH", public_path,
        "링크 전후의 등록 호출 원문이 다릅니다", (original_seed.span.start, original_seed.span.end),
    );
    let linked_seed = linked_seeds.next().ok_or_else(&mismatch)?;
    if linked_seeds.next().is_some()
        || !public_consumer_seed_preserved(&preparation, public_file, original_seed, linked_seed)
    {
        return Err(mismatch());
    }
    let linked_span = linked_seed.span;
    ddonirang_lang::canonicalizer::bind_linked_public_callable_seed(
        &mut program, linked_span, public.compiler_context(),
    ).map_err(|error| linked_multilang_parse_error(&preparation, error))?;
    Ok(LinkedMultilangProgram { preparation, program, logic_context })
}

/// Only the existing linker may relocate a local callable. Compare the
/// executable result expression at its exact mapped range before rebinding
/// the external call, even when the local name/result slot was relocated.
fn public_consumer_seed_preserved(
    preparation: &AuthoredPreparation,
    file: &crate::authored_project::SourceFile,
    original: &ddonirang_lang::SeedDef,
    linked: &ddonirang_lang::SeedDef,
) -> bool {
    let same_bytes = |a: Span, b: Span| {
        preparation.original_span(b).is_ok_and(|(path, span)| path == file.path && span == a)
            && file.text.get(a.start..a.end).is_some_and(|raw|
                preparation.source.get(b.start..b.end) == Some(raw))
    };
    if same_bytes(original.span, linked.span) {
        return true;
    }

    fn result(seed: &ddonirang_lang::SeedDef) -> Option<(&ddonirang_lang::ast::Expr, Option<Span>)> {
        if seed.seed_kind != ddonirang_lang::SeedKind::Semssi || !seed.params.is_empty()
            || !seed.type_params.is_empty() || !seed.alternate_forms.is_empty()
            || !seed.modifiers.is_empty() || seed.proof_header.is_some()
        {
            return None;
        }
        match seed.body.as_ref()?.stmts.as_slice() {
            [Stmt::Return { value, .. }] => Some((value, None)),
            [Stmt::Mutate { target, value, deferred: false, .. }]
                if matches!(&target.kind, ddonirang_lang::ast::ExprKind::Var(name)
                    if name == &seed.canonical_name) => Some((value, Some(target.span))),
            _ => None,
        }
    }

    let (Some((before, before_target)), Some((after, after_target))) = (result(original), result(linked))
    else { return false; };
    if linked.canonical_name == original.canonical_name || original.result_type != linked.result_type
        || !same_bytes(before.span, after.span)
    {
        return false;
    }
    match (before_target, after_target) {
        (None, None) => true,
        (Some(a), Some(b)) => preparation.original_span(b)
            .is_ok_and(|(path, span)| path == file.path && span == a),
        _ => false,
    }
}

fn linked_multilang_parse_error(
    preparation: &AuthoredPreparation, error: ddonirang_lang::ParseError,
) -> LocalProjectError {
    let code = match error.message.as_str() {
        "E_MULTILANG_LINKED_DEFINITION_COLLISION" => "E_MULTILANG_LINKED_DEFINITION_COLLISION",
        "E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH" => "E_MULTILANG_LINKED_SOURCE_SITE_MISMATCH",
        _ => error.j1_source_code(),
    };
    let mut diagnostic = match preparation.original_span(error.span) {
        Ok((path, span)) if span.start < span.end => {
            LocalProjectError::with_path_span(code, path, error.message, (span.start, span.end))
        }
        _ => LocalProjectError::new(code, error.message),
    };
    diagnostic.phase = Some("project_link_parse");
    diagnostic
}

fn external_provider_directives(prefix: &ddonirang_lang::ModuleDirectiveDocument) -> ProjectModuleDirectives {
    // Verified providers do not become local graph nodes. Only real local
    // declarations from the checked prefix enter the public symbol table.
    let exports = prefix.exports.iter().flat_map(|directive| &directive.entries)
        .map(|entry| ParsedExport {
            external_name: entry.local_name.clone(),
            internal_name: entry.target.clone(),
        }).collect();
    ProjectModuleDirectives { imports: Vec::new(), exports, typed_current: true }
}

fn build_linked_project_selected(source:VirtualProjectSource,target_path_override:Option<&str>,run_for_symbol_values:bool,project_asset_registry:Option<Arc<ProjectAssetRegistry>>,j1:Option<ddonirang_lang::ddl::CheckedJ1Profile>,
    logic: Option<(&str, &ddonirang_lang::CanonProgram)>,
    public: Option<(&str, &ddonirang_lang::ModuleDirectiveDocument)>,
)->Result<LinkedProject,LocalProjectError>{
    let graph = build_project_graph_selected(source.clone(),j1)?;
    let texts = source.files.iter().map(|file| {
        Ok((normalize_project_path(&file.path)?, file.utf8_text.clone()))
    }).collect::<Result<BTreeMap<_, _>, LocalProjectError>>()?;
    connect_modules(graph, texts, Some(&source), None, target_path_override,
        run_for_symbol_values, project_asset_registry, j1, logic, public)
}

pub(super) fn prepare_embedded_gaji_source(
    text: &str, path: &str, j1: Option<ddonirang_lang::ddl::CheckedJ1Profile>,
)
    -> Result<Option<(AuthoredPreparation, String, String)>, LocalProjectError>
{
    if !embedded_gaji::may_have_call(text) {
        return Ok(None);
    }
    let discovered = match j1 {
        Some(profile) => ddonirang_lang::Parser::parse_unlinked_j1_source(text, path, profile),
        None => parse_unlinked_work_module_with_headers(text, path, None, &Default::default()),
    };
    let Ok(program) = discovered else {
        // The ordinary frontdoor reports original syntax failures.
        return Ok(None);
    };
    if !embedded_gaji::has_call(&program, text) {
        return Ok(None);
    }
    let graph = LocalProjectGraph {
        schema: PROJECT_GRAPH_SCHEMA,
        project_name: String::new(),
        root_path: path.into(),
        entry_path: path.into(),
        targets: BTreeMap::new(),
        module_paths: BTreeMap::from([("__ddn_single_source".into(), path.into())]),
        gaji_aliases: BTreeMap::new(),
        module_sources: BTreeMap::from([("__ddn_single_source".into(), vec![path.into()])]),
        start_definition: None,
        file_count: 1,
        files: Vec::new(),
        project_graph_sha256: String::new(),
        diagnostics: Vec::new(),
    };
    let canonical = ddonirang_lang::normalize(&program, ddonirang_lang::NormalizationLevel::N1);
    let reparseable = ddonirang_lang::Normalizer::normalize_reparseable_source(&program, ddonirang_lang::NormalizationLevel::N1);
    let linked = connect_modules(graph, BTreeMap::from([(path.into(), text.into())]),
        None, Some(program), None, false, None, j1, None, None)?;
    Ok(Some((AuthoredPreparation::from_linked_project(linked), canonical, reparseable)))
}

fn connect_modules(
    mut graph: LocalProjectGraph,
    mut texts: BTreeMap<String, String>,
    source: Option<&VirtualProjectSource>,
    mut direct: Option<ddonirang_lang::CanonProgram>,
    target_path_override: Option<&str>,
    run_for_symbol_values: bool,
    project_asset_registry: Option<Arc<ProjectAssetRegistry>>,
    j1: Option<ddonirang_lang::ddl::CheckedJ1Profile>,
    logic: Option<(&str, &ddonirang_lang::CanonProgram)>,
    public: Option<(&str, &ddonirang_lang::ModuleDirectiveDocument)>,
) -> Result<LinkedProject, LocalProjectError> {
    let is_direct = direct.is_some();
    if let Some((path, _)) = public {
        if !graph.module_paths.values().any(|head| head == path) {
            return Err(LocalProjectError::with_path("E_DDL_CONSUMER_SOURCE_OWNER_REQUIRED", path,
                "사용자 DDL은 선언된 모듈의 머리 원문에 결속해야 합니다"));
        }
    }
    if let Some((path, _)) = logic {
        if graph.module_paths.contains_key("logic") {
            return Err(LocalProjectError::new("E_LOGIC_PROVIDER_COLLISION", "같은 이름의 사용자 모듈과 builtin을 추측 선택하지 않습니다"));
        }
        if !graph.module_paths.values().any(|head| head == path) {
            return Err(LocalProjectError::with_path("E_LOGIC_SOURCE_MODULE_REQUIRED", path, "B1은 선언된 모듈의 머리 원문에 결속해야 합니다"));
        }
    }
    if target_path_override.is_some_and(|path| path != graph.entry_path) {
        return Err(LocalProjectError::new("E_PROJECT_START_OVERRIDE", "호출자가 얽음의 시작을 덮을 수 없습니다"));
    }
    let mut module_definitions = BTreeMap::<String,BTreeSet<String>>::new();
    let mut programs = BTreeMap::new();
    let mut directives = BTreeMap::new();
    for (module, paths) in &graph.module_sources {
        let module_headers = source.map(|source| module_headers(source, &graph, module, paths, j1))
            .transpose()?.unwrap_or_default();
        let mut names = BTreeSet::new();
        for path in paths {
            let masked = if j1.is_some(){texts[path].clone()}else{source_resolution::mask_project_module_metadata(&texts[path], path)?};
            if masked.trim().is_empty() { continue; }
            if ddonirang_lang::has_model_surface(&masked) {
                let model = ddonirang_lang::parse_model_program_with_source_file(&masked, path)
                    .map_err(|error| LocalProjectError::with_path_span(error.candidate_code, path,
                        error.message, (error.span.start, error.span.end)))?;
                names.extend(model.ir.definitions.into_iter().map(|definition| definition.name));
                continue;
            }
            if source.map(|source| is_model_recipe_dependency(source, &graph, module))
                .transpose()?.unwrap_or(false) {
                let recipes = ddonirang_lang::parse_model_recipe_library_with_source_file(&masked, path)
                    .map_err(|error| LocalProjectError::with_path_span(error.candidate_code, path,
                        error.message, (error.span.start, error.span.end)))?;
                names.extend(recipes.into_iter().map(|recipe| recipe.name));
                continue;
            }
            let program = match (direct.take(), logic) {
                (Some(program), _) => program,
                (_, Some((owner, checked))) if path == owner => checked.clone(),
                _ => parse_unlinked_work_module_with_headers(&masked,path,j1,&module_headers)
                    .map_err(|error| {
                        let mut failure = LocalProjectError::with_path_span(
                            if error.code() == "E_PARSE" { "E_PROJECT_MODULE_PARSE" } else { error.code() },
                            path, &error.message, (error.span.start, error.span.end),
                        );
                        if j1.is_some() && matches!(error.j1_source_code(), "E_J1_ROLE_AMBIGUOUS" | "E_FIXED64_LITERAL_RANGE") {
                            // Keep the legacy project error and carry the actual J1 parser failure.
                            let mut cause = failure.clone().into_execution_diagnostic();
                            cause.code = error.j1_source_code();
                            cause.phase = "lang_parse";
                            failure.cause = Some(Box::new(cause));
                        }
                        failure
                    })?,
            };
            // Only siblings in this source may share a callable name here.
            // A previous file, a schema or an unproven family still conflicts.
            let mut local_callables = BTreeSet::new();
            let mut admitted = None;
            for item in &program.items {
                let TopLevelItem::SeedDef(seed) = item;
                let setup=seed.body.as_ref().is_some_and(|body|seed.span==body.span&&body.stmts.iter().all(|s|matches!(s,Stmt::DeclBlock{..})));
                if setup {continue;}
                let ordinary = ddonirang_lang::is_v1_ordinary_callable(seed);
                if !names.insert(seed.canonical_name.clone()) {
                    if ordinary && local_callables.contains(&seed.canonical_name) {
                        let pairs = admitted.get_or_insert_with(|| ddonirang_lang::validate_ordinary_callable_admission(&program));
                        if pairs.as_ref().is_ok_and(|rows| {
                            let mut family = rows.iter().filter(|row| row.effective_set == seed.canonical_name).peekable();
                            family.peek().is_some() && family.all(|row| row.reason == "DISJOINT_NOMINAL_PARAMETER")
                        }) { continue; }
                    }
                    return Err(LocalProjectError::with_path("E_PROJECT_DEFINITION_DUPLICATE", path,
                        format!("모듈 {module}의 정의가 중복됩니다: {}", seed.canonical_name)));
                }
                if ordinary { local_callables.insert(seed.canonical_name.clone()); }
            }
            for statement in &program.root_stmts {
                // RD-346~349: a sum schema is a Definition, not an executable
                // root statement. Keep it in the same module namespace checks.
                if let Stmt::Definition { name, .. } | Stmt::SumDefinition { name, .. } = statement {
                    if !names.insert(name.clone()) {
                        return Err(LocalProjectError::with_path("E_PROJECT_DEFINITION_DUPLICATE", path, name));
                    }
                } else if let Stmt::DerivedBinding {name,..}=statement {
                    // A world relation owns a destination, not a callable or
                    // exported DefinitionIdentity. It may refine a typed slot.
                    names.insert(name.clone());
                } else if let Stmt::DeclBlock { items, .. } = statement {
                    names.extend(items.iter().map(|item| item.name.clone()));
                } else if is_direct || matches!(statement, Stmt::PublicObservation { .. })
                    && graph.module_paths[module] == graph.entry_path {
                    // The existing read-only observation declaration belongs
                    // to this executable module. It is evaluated by the runner
                    // after settlement, not as an extra module-start action.
                    // Imported/nested observation ownership is not inferred.
                } else {
                    // 읽지 못한 `쓰임`과 `드러냄`도 여기까지 남는다. 그때는 그 까닭을 알린다.
                    // 머리가 아닌 파일에 적은 것도 같은 함수가 거부한다.
                    if let Some(source) = source {
                        resolve_work_project_module_directives_in_graph(source, &graph.module_paths[module], j1, &graph)?;
                    }
                    return Err(LocalProjectError::with_path("E_PROJECT_TOP_LEVEL_EXECUTION", path,
                        "정식 모듈의 실행 문장은 시작에 지정한 움직씨 본문에 작성해 주세요"));
                }
            }
            programs.insert(path.clone(), program);
        }
        module_definitions.insert(module.clone(),names);
        let head = &graph.module_paths[module];
        let module_directives = match (public,logic,j1) {
            (Some((owner,prefix)),_,_) if head == owner => external_provider_directives(prefix),
            (_,Some((owner,_)),Some(syntax)) if head == owner => {
                let prefix = ddonirang_lang::Parser::logic_callable_module_prefix(&texts[head], head, syntax)
                    .map_err(|error| LocalProjectError::with_path_span(error.j1_source_code(), head, error.message, (error.span.start, error.span.end)))?;
                external_provider_directives(&prefix)
            }
            _ if is_direct => ProjectModuleDirectives { imports: Vec::new(), exports: Vec::new(), typed_current: true },
            _ => resolve_work_project_module_directives_selected(
                source.ok_or_else(|| LocalProjectError::new("E_PROJECT_SOURCE_NOT_FOUND", "작품 원문이 필요합니다"))?, head, j1,
            )?,
        };
        directives.insert(module.clone(), module_directives);
    }
    let authored_module_count = graph.module_sources.len();
    let embedded_calls = if logic.is_none() && public.is_none() {
        embedded_gaji::include_requested(
            &mut graph, &mut texts, &mut programs, &mut directives, &mut module_definitions,
        )?
    } else {
        BTreeMap::new()
    };
    let embedded_paths = embedded_calls.values().flatten()
        .map(|call| graph.module_paths[&call.provider].clone())
        .collect::<BTreeSet<_>>();
    // Product-supplied sources were parsed in the Korean grammar. Do not
    // apply the caller's header or source-coordinate rules to those files.
    let authored_profile = |path: &str| {
        if embedded_paths.contains(path) { None } else { j1 }
    };
    // Actual per-module declaration owners remain distinct. Only ambiguous
    // flat-runtime spellings need compiler-private link addresses.
    let mut forms_by_module=BTreeMap::<String,BTreeMap<String,String>>::new();
    let mut ambiguous_form_modules=BTreeSet::new();
    let mut facts_by_path=BTreeMap::new();
    for (module,paths) in &graph.module_sources {
        let mut forms=BTreeMap::new();
        for program in paths.iter().filter_map(|path|programs.get(path)) {for item in &program.items {
            let TopLevelItem::SeedDef(seed)=item;
            for surface in seed.callable_surface_names().into_iter().chain(seed.rd714_first_call_forms()) {
                if let Some(prior)=forms.insert(surface.clone(),seed.canonical_name.clone()) {if prior!=seed.canonical_name {
                    ambiguous_form_modules.insert(module.clone());
                }}
            }
        }}
        // 짧은 꼴이 먼저다. 한 모듬의 `두배`와 `두배하`는 이은 뒤 E_SEED_NAME_CONFLICT_HA가 거부한다.
        for program in paths.iter().filter_map(|path|programs.get(path)) {for item in &program.items {
            let TopLevelItem::SeedDef(seed)=item;
            if let Some(surface)=seed.hagi_call_form() {
                forms.entry(surface).or_insert_with(||seed.canonical_name.clone());
            }
        }}
        forms_by_module.insert(module.clone(),forms);
    }
    for (module,paths) in &graph.module_sources {for path in paths {
        if let Some(program)=programs.get(path) {
            let facts=crate::project_authoring::module_link_facts(program,&texts[path],path,&forms_by_module[module],authored_profile(path))?;
            module_definitions.get_mut(module).unwrap().extend(facts.globals.iter().cloned());facts_by_path.insert(path.clone(),facts);
        }
    }}
    // Admit bare authored calls against the source module before composing the
    // executable text. An installed module or an export alone adds no name.
    if !is_direct && logic.is_none() && public.is_none() {
        let builtins = ddonirang_lang::stdlib::minimal_stdlib_sigs().into_iter()
            .map(|signature| ddonirang_lang::stdlib::canonicalize_stdlib_alias(signature.name))
            .collect::<BTreeSet<_>>();
        for (module, paths) in &graph.module_sources {
            for path in paths {
                let Some(facts) = facts_by_path.get(path) else { continue };
                for (name, span) in &facts.free_calls {
                    if module_definitions[module].contains(name) || forms_by_module[module].contains_key(name)
                        || builtins.contains(ddonirang_lang::stdlib::canonicalize_stdlib_alias(name))
                        || ddonirang_lang::stdlib::is_call_without_signature(ddonirang_lang::stdlib::canonicalize_stdlib_alias(name))
                        // 옛 정수 이름은 여기서 "없는 이름"이라 하지 않고, 읽는 이가 옮길 이름을 알려 주며 거부하게 둔다.
                        || ddonirang_lang::stdlib::is_retired_integer_spelling(name)
                        // 읽는 이가 붙인 안쪽 이름(`:rd618-…`, `@…`)은 원문에 적을 수 없는 꼴이다.
                        || name.starts_with([':', '@'])
                        || ddonirang_lang::ast::is_deferred_static_call_surface(name) {
                        continue;
                    }
                    if let Some((alias, _)) = name.split_once('.') {
                        if directives[module].imports.iter().any(|import| import.alias == alias)
                            || module_definitions[module].contains(alias)
                            || embedded_calls.get(path).is_some_and(|calls| calls.iter().any(|call| call.span == (span.start, span.end))) {
                            continue;
                        }
                        let mut error = LocalProjectError::with_path_span(
                            "E_ALIAS_UNKNOWN", path,
                            format!("쓰임에서 정하지 않은 모듬 이름입니다: {alias}. 쓰임으로 모듬을 선택한 뒤 공개 이름을 한정해서 부르세요."),
                            (span.start, span.end),
                        );
                        error.phase = Some("project_prepare");
                        return Err(error);
                    }
                    if let Some(base) = name.strip_suffix('기') {
                        let preferred = format!("{base}하기");
                        if forms_by_module[module].get(&preferred).is_some_and(|owner| owner == base) {
                            return Err(LocalProjectError::with_path_span(
                                "E_REGISTERED_FORM_REQUIRED", path, format!("{name} 대신 {preferred}{particle} 쓰세요",
                                    particle = ddonirang_lang::name_particle(&preferred, "를")),
                                (span.start, span.end)));
                        }
                    }
                    let mut error = LocalProjectError::with_path_span(
                        "E_CHECK_UNKNOWN_NAME", path,
                        format!("이 모듬에서 정의되지 않은 호출 이름입니다: {name}. 이 모듬에 정의하거나 드러낸 이름을 쓰임 별칭으로 한정해서 부르세요."),
                        (span.start, span.end),
                    );
                    error.phase = Some("project_prepare");
                    return Err(error);
                }
            }
        }
    }
    fn visit_module(name: &str, directives: &BTreeMap<String, ProjectModuleDirectives>,
        active: &mut BTreeSet<String>, done: &mut BTreeSet<String>, order: &mut Vec<String>) -> Result<(), LocalProjectError> {
        if done.contains(name) { return Ok(()); }
        if !active.insert(name.to_string()) {
            return Err(LocalProjectError::new("E_IMPORT_CYCLE", format!("모듬을 이어 불러오다가 다시 같은 모듬을 만났습니다. 쓰임을 확인하세요: {name}")));
        }
        let module = directives.get(name).ok_or_else(|| LocalProjectError::new("E_MODULE_MISSING", name))?;
        for import in &module.imports { visit_module(&import.source, directives, active, done, order)?; }
        active.remove(name);
        done.insert(name.to_string());
        order.push(name.to_string());
        Ok(())
    }
    let mut module_order = Vec::new();
    let mut done = BTreeSet::new();
    for module in graph.module_sources.keys() {
        visit_module(module, &directives, &mut BTreeSet::new(), &mut done, &mut module_order)?;
    }
    // RD-473: 다시 드러낸 이름은 드러낸 모듬의 것이지만, 정의는 처음 만든 모듬에 그대로 있다.
    let mut export_origins = BTreeMap::<(String, String), (String, String)>::new();
    for module in &module_order {
        for export in &directives[module].exports {
            let origin = match export.internal_name.split_once('.') {
                None => (module.clone(), export.internal_name.clone()),
                Some((alias, symbol)) => directives[module].imports.iter().find(|row| row.alias == alias)
                    .and_then(|import| export_origins.get(&(import.source.clone(), symbol.to_string())).cloned())
                    .ok_or_else(|| LocalProjectError::with_path("E_SYMBOL_NOT_EXPORTED", &graph.module_paths[module],
                        format!("`드러냄`에 적은 `{}`{particle} 그 모듬이 드러낸 이름이 아닙니다", export.internal_name,
                            particle = ddonirang_lang::name_particle(&export.internal_name, "는"))))?,
            };
            export_origins.insert((module.clone(), export.external_name.clone()), origin);
        }
    }
    let export_origin = |source: &str, external: &str| &export_origins[&(source.to_string(), external.to_string())];
    // 들이지 않은 모듬의 값을 `모듬.이름`으로 읽으면 없는 이름이 아니라 `쓰임`이 빠진 것이다.
    if !is_direct {
        for (module, paths) in &graph.module_sources {
            for path in paths {
                let Some(facts) = facts_by_path.get(path) else { continue };
                for request in collect_alias_symbol_requests_selected(&texts[path], authored_profile(path))? {
                    let alias = &request.alias;
                    if alias == module || !graph.module_paths.contains_key(alias)
                        || embedded_paths.contains(&graph.module_paths[alias])
                        || directives[module].imports.iter().any(|row| &row.alias == alias)
                        || facts.readable_locals.contains(alias) || module_definitions[module].contains(alias) { continue; }
                    let mut error = LocalProjectError::with_path_span("E_ALIAS_UNKNOWN", path,
                        format!("모듬 `{alias}`{particle} 아직 들이지 않았습니다. 머리 파일에 `({alias}={alias}) 쓰임.`을 적으세요",
                            particle = ddonirang_lang::name_particle(&alias, "를")),
                        request.source_span.unwrap_or((0, 0)));
                    error.phase = Some("project_prepare");
                    return Err(error);
                }
            }
        }
    }
    let connected = gaji_action::Connected::from_graph(&graph, &directives);
    let mut qualified_uses = BTreeMap::new();
    let mut protected_exports = BTreeMap::<String, BTreeSet<String>>::new();
    for module in &module_order {
        let imports = &directives[module].imports;
        if imports.is_empty() { continue; }
        for path in &graph.module_sources[module] {
            // 별칭과 같은 이름을 이 파일이 정하면 `별칭.이름`이 어느 쪽인지 정해지지
            // 않는다. 남의 값을 읽거나 고치지 않도록 돌리기 전에 거부한다.
            if let Some(facts) = facts_by_path.get(path) {
                if let Some(import) = imports.iter().find(|row|
                    facts.readable_locals.contains(&row.alias) || facts.globals.contains(&row.alias)) {
                    return Err(LocalProjectError::with_path("E_IMPORT_ALIAS_DUPLICATE", path, format!(
                        "쓰임 별칭 `{}`{particle} 같은 이름을 이 파일에서 정했습니다. 별칭이나 이름 가운데 하나를 바꾸세요", import.alias,
                        particle = ddonirang_lang::name_particle(&import.alias, "와"))));
                }
            }
            let mut uses = Vec::new();
            for request in collect_alias_symbol_requests_selected(&texts[path], j1)? {
                let Some(import) = imports.iter().find(|row| row.alias == request.alias) else { continue };
                let exports = &directives[&import.source].exports;
                // A generated call form is useful for a hint, never for granting access.
                let export = exports.iter().find(|row| row.external_name == request.symbol)
                    .ok_or_else(|| {
                        let hint = exports.iter().find(|row| {
                            let (origin, internal) = export_origin(&import.source, &row.external_name);
                            forms_by_module[origin].get(&request.symbol) == Some(internal)
                                || ddonirang_lang::SeedDef::rd714_generated_forms(&row.external_name)
                                    .contains(&request.symbol)
                        }).map(|row| format!(" 이 이름으로 부르려면 드러냄에 `{}={}`{particle} 적으세요.",
                            request.symbol, row.internal_name,
                            particle = ddonirang_lang::name_particle(&row.internal_name, "를"))).unwrap_or_default();
                        LocalProjectError::with_path_span(
                            "E_SYMBOL_NOT_EXPORTED", path,
                            format!("공개하지 않은 이름입니다: {}.{}.{}", request.alias, request.symbol, hint),
                            request.source_span.unwrap_or((0, 0)),
                        )
                    })?;
                let (origin, internal_name) = export_origin(&import.source, &export.external_name);
                if let Some(span) = request.write_span.filter(|_| origin != module) {
                    return Err(LocalProjectError::with_path_span(
                        "E_PROJECT_FOREIGN_WORLD_WRITE", path,
                        format!("다른 모듬의 `{}.{}` 값은 여기서 바꿀 수 없습니다. 값을 만든 모듬의 움직씨에서 바꾸세요.",
                            request.alias, request.symbol),
                        span,
                    ));
                }
                // Check the original owner before flattening or evaluating symbol values.
                // A re-export cannot confer the intermediary's identity on the callable.
                if connected.multiple() && graph.gaji_aliases.contains_key(origin)
                    && graph.module_sources[origin].iter().filter_map(|path| programs.get(path))
                        .flat_map(|program| program.items.iter()).any(|item| {
                            let TopLevelItem::SeedDef(seed) = item;
                            seed.canonical_name == *internal_name
                                && seed.seed_kind == ddonirang_lang::SeedKind::Umjikssi
                        })
                {
                    connected.check_call(module, origin, internal_name).map_err(|error| {
                        LocalProjectError::with_path_span(error.code, path, error.message,
                            request.source_span.unwrap_or((0, 0)))
                    })?;
                }
                let surface = internal_name.clone();
                // The qualified use already selected an exported definition.
                // Keep the authored local name; only the provider's executable
                // address needs protection from capture in the flat program.
                if facts_by_path.get(path).is_some_and(|facts| {
                    facts.local_bindings.contains(internal_name) || facts.local_bindings.contains(&surface)
                }) {
                    protected_exports.entry(origin.clone()).or_default().insert(internal_name.clone());
                }
                uses.push((request, import, origin, internal_name, surface));
            }
            qualified_uses.insert(path, uses);
        }
    }
    // A distinct canonical name can still generate an occupied call form.
    // Index the actual owner of each finite spelling before flattening modules;
    // same-module ambiguity remains with the existing parser/owner guard.
    let mut owners=BTreeMap::<String,BTreeSet<(String,String)>>::new();
    for (module,names) in &module_definitions {for name in names {
        owners.entry(name.clone()).or_default().insert((module.clone(),name.clone()));
    }}
    for (module,forms) in &forms_by_module {for (surface,canonical) in forms {
        owners.entry(surface.clone()).or_default().insert((module.clone(),canonical.clone()));
    }}
    let mut colliding=owners.values().filter(|owners|
        owners.iter().map(|(module,_)|module).collect::<BTreeSet<_>>().len()>1)
        .flat_map(|owners|owners.iter().map(|(_,canonical)|canonical.clone())).collect::<BTreeSet<_>>();
    // A free name belongs to its source module's scope. A declaration in a
    // different module must not capture it when the execution text is joined.
    // Qualified imports have their own rewrite and can still reach the owner.
    for (module, paths) in &graph.module_sources {
        for facts in paths.iter().filter_map(|path| facts_by_path.get(path)) {
            for occurrence in &facts.occurrences {
                if let Some(spelling_owners) = owners.get(&occurrence.name) {
                    for (provider, canonical) in spelling_owners {
                        if provider != module {
                            protected_exports.entry(provider.clone()).or_default().insert(canonical.clone());
                        }
                    }
                }
            }
        }
    }
    for calls in embedded_calls.values() {
        for call in calls {
            colliding.extend(module_definitions[&call.provider].iter().cloned());
        }
    }
    // Every type in a real multi-module source has its own namespace, even
    // when its spelling is unique. Otherwise an unqualified foreign private
    // type could become visible solely because the files were flattened.
    // Single-module raw source keeps its existing temporary execution scope.
    if authored_module_count > 1 {
        for program in programs.values(){for TopLevelItem::SeedDef(seed)in &program.items{
            if matches!(seed.seed_kind,ddonirang_lang::SeedKind::Schema(_)){colliding.insert(seed.canonical_name.clone());}
        }}
    }
    let needs_private_address = |module: &str, name: &str| {
        colliding.contains(name) || protected_exports.get(module).is_some_and(|names| names.contains(name))
    };
    // Original AST declarations, retained before private executable names are
    // assigned. The registration producer consumes these exact source owners;
    // private names never become canonical labels or physical type identities.
    let original_declarations = programs.iter()
        .filter(|(path, _)| !embedded_paths.contains(*path))
        .flat_map(|(path, program)| program.items.iter().map(move |item| {
            let TopLevelItem::SeedDef(seed) = item;
            (path.clone(), seed.clone())
        })).collect::<Vec<_>>();
    let module_types=graph.module_sources.iter().map(|(module,paths)|{
        let names=paths.iter().filter_map(|path|programs.get(path)).flat_map(|program|program.items.iter()).filter_map(|item|{
            let TopLevelItem::SeedDef(seed)=item;
            matches!(seed.seed_kind,ddonirang_lang::SeedKind::Schema(_)).then_some(seed.canonical_name.clone())
        }).collect::<BTreeSet<_>>();(module.clone(),names)
    }).collect::<BTreeMap<_,_>>();
    for(module,paths)in &graph.module_sources{for path in paths{if let Some(facts)=facts_by_path.get(path){
        if facts.unmapped_type_names.iter().any(|name|colliding.contains(name)&&module_types[module].contains(name)){
            return Err(LocalProjectError::with_path("E_PROJECT_NOMINAL_TYPE_REFERENCE_UNSUPPORTED",path,
                "해당 타입 참조의 정확한 문법 범위와 소유를 확인하지 못했습니다"));
        }
    }}}
    // Compiler addresses must remain one identifier in the selected lexer.
    // J1 original Japanese words have their own closed token admission; do
    // not broaden it merely to append an ASCII namespace prefix.
    let private_name=|prefix:&str,surface:&str| {
        if j1.is_none(){return format!("{prefix}{surface}");}
        let mut encoded=String::from(prefix);
        for ch in surface.chars(){
            if ch.is_ascii()||matches!(ch,'가'..='힣'|'ㄱ'..='ㅎ'|'ㅏ'..='ㅣ'){encoded.push(ch);}
            else {encoded.push_str(&format!("u{:x}_",ch as u32));}
        }
        encoded
    };
    let mut prefixes=BTreeMap::<String,String>::new();
    if !colliding.is_empty() || !protected_exports.is_empty() {
        let mut tokens_in_source=BTreeSet::new();
        for (path, text) in &texts {
            let mut lexer=match authored_profile(path) {Some(profile)=>Lexer::with_j1_profile(text,profile),None=>Ok(Lexer::new(text))}
                .map_err(|e|LocalProjectError::new("E_PROJECT_NAMESPACE_LEX",e.message))?;
            for token in lexer.tokenize().map_err(|e|LocalProjectError::new("E_PROJECT_NAMESPACE_LEX",e.message))? {if let Some(name)=token_name(&token){tokens_in_source.insert(name.to_string());}}}
        for (module,names) in &module_definitions {
            if !names.iter().any(|name| needs_private_address(module, name)) { continue; }
            if ambiguous_form_modules.contains(module){return Err(LocalProjectError::new("E_PROJECT_NAMESPACE_CALL_COLLISION","모듈 호출 꼴의 정의 소유가 모호합니다"));}
            // This is a private executable address, not ModuleLogicalIdentity,
            // generated source semantics, a registration ID or a public alias.
            let prefix=format!("__ddn_mod_{}_",&sha256_hex(module.as_bytes())[..24]);
            for name in names.iter().filter(|name| needs_private_address(module, name)) {
                let forms=&forms_by_module[module];
                if std::iter::once(name).chain(forms.iter().filter_map(|(surface,canonical)|(canonical==name).then_some(surface)))
                    .any(|surface|tokens_in_source.contains(&private_name(&prefix,surface))){return Err(LocalProjectError::new("E_PROJECT_NAMESPACE_INTERNAL_COLLISION","내부 실행 주소와 작성 이름이 충돌합니다"));}
                let declaration=graph.module_sources[module].iter().filter_map(|p|facts_by_path.get(p)).any(|facts|facts.globals.contains(name));
                if !declaration{return Err(LocalProjectError::new("E_PROJECT_NAMESPACE_LOWERING_UNSUPPORTED","해당 선언 종류의 실제 바인딩 범위가 아직 공급되지 않았습니다"));}
                for p in &graph.module_sources[module] {if let Some(program)=programs.get(p){for item in &program.items {let TopLevelItem::SeedDef(seed)=item;
                    if seed.canonical_name==*name&&!matches!(seed.seed_kind,ddonirang_lang::SeedKind::Umjikssi|ddonirang_lang::SeedKind::Semssi|ddonirang_lang::SeedKind::ValueFunc|ddonirang_lang::SeedKind::Schema(_)){return Err(LocalProjectError::new("E_PROJECT_NAMESPACE_LOWERING_UNSUPPORTED","명목·구조 씨의 동명 타입 결속은 기존 typed 소유 공급을 유지해야 합니다"));}
                }}}
            }
            // Escape-looking authored names cannot collide with another
            // definition's private address. Same-owner finite forms coalesce.
            let mut address_owners=BTreeMap::new();
            for name in names.iter().filter(|name| needs_private_address(module, name)) {
                for surface in std::iter::once(name).chain(forms_by_module[module].iter().filter_map(|(s,c)|(c==name).then_some(s))){
                    if let Some(prior)=address_owners.insert(private_name(&prefix,surface),name){
                        if prior!=name{return Err(LocalProjectError::new("E_PROJECT_NAMESPACE_INTERNAL_COLLISION","서로 다른 정의의 내부 실행 주소가 충돌합니다"));}
                    }
                }
            }
            prefixes.insert(module.clone(),prefix);
        }
    }
    let linked_surface = |module: &str, name: &str, surface: &str| {
        if needs_private_address(module, name) {
            private_name(prefixes.get(module).map(String::as_str).unwrap_or(""), surface)
        } else { surface.into() }
    };
    let linked_name = |module: &str, name: &str| linked_surface(module, name, name);
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut resolved_symbols = Vec::new();
    let mut source_text = if j1.is_some(){format!("{}\n", JA.header)}else{String::new()};
    let mut source_map = Vec::new();
    for module in &module_order {
        let paths = &graph.module_sources[module];
        let head = &graph.module_paths[module];
        let mut rewrites = BTreeMap::new();
        for import in &directives[module].imports {
            let imported_head = graph.module_paths.get(&import.source).ok_or_else(||
                LocalProjectError::with_path("E_PROJECT_IMPORT_MODULE_UNKNOWN", head, &import.source))?;
            let imported = &directives[&import.source];
            for export in &imported.exports {
                let (origin, internal_name) = export_origin(&import.source, &export.external_name);
                rewrites.insert(format!("{}.{}", import.alias, export.external_name), linked_name(origin, internal_name));
            }
            imports.push(ResolvedImport { importer_path: head.clone(), alias: import.alias.clone(),
                source: import.source.clone(), resolved_path: imported_head.clone() });
        }
        for export in &directives[module].exports {
            exports.push(ResolvedExport { module_path: head.clone(), external_name: export.external_name.clone(),
                internal_name: export.internal_name.clone() });
        }
        for path in paths {
            for (request, import, origin, internal_name, surface) in qualified_uses.get(path).into_iter().flatten() {
                rewrites.insert(format!("{}.{}", import.alias, request.symbol),
                    linked_surface(origin, internal_name, surface));
                resolved_symbols.push(ResolvedSymbol {
                    alias: request.alias.clone(), symbol: request.symbol.clone(),
                    module_path: graph.module_paths[*origin].clone(),
                    internal_name: internal_name.to_string(), value: String::new(),
                });
            }
            let source_profile = authored_profile(path);
            let mut mapped = match source_profile {
                Some(_) if is_direct && path == &graph.entry_path => {
                    let source = &texts[path];
                    let header_len = source.split_once('\n').map_or(source.len(), |(header, _)| header.len());
                    let mut text = source.clone();
                    text.replace_range(..header_len, &" ".repeat(header_len));
                    MappedSourceText { text, source_boundaries: (0..=source.len()).collect() }
                }
                Some(profile) => source_resolution::strip_j1_module_metadata_mapped(&texts[path], profile)?,
                None => strip_module_metadata_blocks_mapped(&texts[path])?,
            };
            if let Some(prefix)=prefixes.get(module) {
                let facts=facts_by_path.get(path).ok_or_else(||LocalProjectError::new("E_PROJECT_NAMESPACE_BINDINGS_REQUIRED","원문 바인딩이 없습니다"))?;
                if facts.unsupported{return Err(LocalProjectError::with_path("E_PROJECT_NAMESPACE_LOWERING_UNSUPPORTED",path,"내부 원문을 가진 식/분기 바인더의 결속은 추측하지 않습니다"));}
                let mut edits=Vec::new();
                for occurrence in facts.occurrences.iter().filter(|o| needs_private_address(module, &o.name) && module_definitions[module].contains(&o.name)) {
                    let start=mapped.source_boundaries.binary_search(&occurrence.start).map_err(|_|LocalProjectError::new("E_PROJECT_NAMESPACE_SPAN","시작 범위가 다릅니다"))?;
                    let end=mapped.source_boundaries.binary_search(&occurrence.end).map_err(|_|LocalProjectError::new("E_PROJECT_NAMESPACE_SPAN","끝 범위가 다릅니다"))?;
                    let value=private_name(prefix,&occurrence.surface);
                    edits.push((start,end,occurrence.label.as_ref().map_or(value.clone(),|label|format!("{label}:{value}"))));
                }
                // Type references use their separate grammar/AST sites and
                // actual module schema namespace. A value binder or field
                // spelling must never stand in for a type Definition owner.
                for(name,span)in facts.type_occurrences.iter().filter(|(name,_)|colliding.contains(name)&&module_types[module].contains(name)){
                    let start=mapped.source_boundaries.binary_search(&span.start).map_err(|_|LocalProjectError::new("E_PROJECT_NAMESPACE_SPAN","타입 시작 범위가 다릅니다"))?;
                    let end=mapped.source_boundaries.binary_search(&span.end).map_err(|_|LocalProjectError::new("E_PROJECT_NAMESPACE_SPAN","타입 끝 범위가 다릅니다"))?;
                    edits.push((start,end,private_name(prefix,name)));
                }
                edits.sort();edits.dedup();mapped=source_resolution::rewrite_mapped_source_ranges(mapped,edits)?;
            }
            let mut rewritten = source_resolution::rewrite_alias_refs_in_mapped_source_selected(mapped,&rewrites,source_profile)?;
            if let Some(calls) = embedded_calls.get(path) {
                let edits = calls.iter().map(|call| {
                    let start = rewritten.source_boundaries.binary_search(&call.span.0)
                        .map_err(|_| LocalProjectError::with_path("E_PROJECT_NAMESPACE_SPAN", path, "기본 갖춤 호출의 시작 범위가 다릅니다"))?;
                    let end = rewritten.source_boundaries.binary_search(&call.span.1)
                        .map_err(|_| LocalProjectError::with_path("E_PROJECT_NAMESPACE_SPAN", path, "기본 갖춤 호출의 끝 범위가 다릅니다"))?;
                    Ok((start, end, linked_name(&call.provider, &call.target)))
                }).collect::<Result<Vec<_>, LocalProjectError>>()?;
                rewritten = source_resolution::rewrite_mapped_source_ranges(rewritten, edits)?;
            }
            let start = source_text.len();
            source_text.push_str(&rewritten.text);
            source_map.push(LinkedSourceSegment { generated_start: start, generated_end: source_text.len(),
                source_path: path.clone(), source_boundaries: rewritten.source_boundaries });
            source_text.push('\n');
        }
    }
    let mut resolved_start_definition = graph.start_definition.clone();
    if let Some(start_name) = &graph.start_definition {
        // A definition named with an alias word keeps its authored spelling, so
        // the written name wins. Only a name without such a definition reuses
        // the lexical normalization; never add generated call aliases.
        let dialect = ddonirang_lang::dialect::DialectConfig::from_source(&texts[&graph.entry_path]);
        let module = graph.module_paths.iter().find(|(_, head)| **head == graph.entry_path).map(|(name, _)| name).unwrap();
        let defined = |name: &str| graph.module_sources[module].iter().filter_map(|path| programs.get(path)).flat_map(|program| program.items.iter())
            .filter_map(|item| { let TopLevelItem::SeedDef(seed) = item; (seed.canonical_name == name).then_some(seed) })
            .collect::<Vec<_>>();
        let mut matches = defined(start_name);
        if matches.is_empty() && j1.is_none() {
            if let Some(canonical) = dialect.canonicalize_keyword(start_name) { matches = defined(canonical); }
        }
        let selected = match matches.as_slice() {
            [seed] if seed.seed_kind == ddonirang_lang::SeedKind::Umjikssi
                && seed.params.is_empty() && seed.body.is_some() => Ok(*seed),
            [] => Err("missing_definition"),
            [_] => Err("invalid_signature"),
            _ => Err("ambiguous_definition"),
        }.map_err(|actual| {
            let mut error = LocalProjectError::new(
                "E_PROJECT_START_DEFINITION",
                "시작은 같은 모듈의 인자 없는 움직씨 정의 하나를 가리켜야 합니다",
            );
            if let Some(root) = texts.get(&graph.root_path) {
                let directive = match j1 {
                    Some(profile) => ddonirang_lang::work_root::parse_work_root_with_j1_profile(root, profile),
                    None => ddonirang_lang::work_root::parse_work_root(root),
                };
                if let Some(start) = directive.ok().and_then(|d| d.typed_start().ok().flatten()) {
                    error.path = Some(graph.root_path.clone());
                    error.source_span = Some((start.span.start, start.span.end));
                }
            }
            error.offending_field = Some("start_definition".into());
            error.expected = Some("unique_parameterless_movement_body".into());
            error.actual = Some(actual.into());
            error
        })?;
        if j1.is_none() {
            for (path, program) in &programs {
                for TopLevelItem::SeedDef(seed) in &program.items {
                    if std::ptr::eq(seed, selected) {
                        continue;
                    }
                    if let Some((start, body_start)) = seed.body.as_ref().and_then(first_lifecycle_hook) {
                        let end = texts[path].get(start..body_start)
                            .map_or(body_start, |header| start + header.trim_end().len());
                        let mut error = LocalProjectError::with_path_span(
                            "E_PROJECT_HOOK_OUTSIDE_SELECTED_START",
                            path,
                            "실행 훅은 얽음에서 선택한 시작 정의 본문에만 작성해 주세요",
                            (start, end),
                        );
                        error.phase = Some("project_link_parse");
                        return Err(error);
                    }
                }
            }
        }
        resolved_start_definition = Some(linked_name(module,&selected.canonical_name));
    }
    let files = graph.module_sources.iter().flat_map(|(module, paths)| {
        let texts = &texts;
        paths.iter().map(move |path| (path.clone(), (module.clone(), texts[path].clone())))
    }).collect::<BTreeMap<_, _>>();
    if files.len() != graph.module_sources.values().map(Vec::len).sum::<usize>() {
        return Err(LocalProjectError::new("E_PROJECT_SOURCE_OWNER_AMBIGUOUS",
            "원문의 소유 모듈이 유일하지 않습니다"));
    }
    let entry_source = Arc::new(LinkedEntrySource {
        entry_path: graph.entry_path.clone(),
        files,
        source_map: source_map.clone(),
        declarations: original_declarations.clone(),
        embedded_paths,
        j1,
        gaji_ddl: None,
        registered_ddl_call_order: None,
        captures: std::sync::OnceLock::new(),
    });
    let output_rows = if run_for_symbol_values && resolved_start_definition.is_some() {
        let target = resolved_start_definition.as_deref().ok_or_else(|| LocalProjectError::new(
            "E_PROJECT_START_REQUIRED", "시작 없는 라이브러리는 실행할 수 없습니다"))?;
        let result = runtime_surface::run_summary_from_linked_project_entry(
            &source_text, &graph.entry_path, Some(1),
            match j1 {
                Some(profile) => profile.identity(),
                None => project_source_profile(
                    source.ok_or_else(|| LocalProjectError::new("E_PROJECT_SOURCE_NOT_FOUND", "작품 원문이 필요합니다"))?, None,
                )?,
            },
            target, project_asset_registry, entry_source.clone(),
        )
            .map_err(|error| LocalProjectError::from_execution_diagnostic(remap_execution_diagnostic(&source_map, error)))?;
        json_string_array(result.get("output_log_texts"))
    } else { Vec::new() };
    let order = graph.module_sources.values().flatten().cloned().collect::<Vec<_>>();
    let hash = sha256_hex(serde_json::to_string(&json!({"modules": graph.module_sources,
        "imports": imports, "exports": exports, "source": source_text})).unwrap().as_bytes());
    Ok(LinkedProject { entry_source: Some(entry_source), symbol_boundary: LocalProjectSymbolBoundary {
        schema: PROJECT_SYMBOL_BOUNDARY_SCHEMA, entry_path: graph.entry_path,
        module_graph_order: order, module_graph_sha256: hash.clone(), imports, exports,
        resolved_symbols, output_rows, symbol_boundary_sha256: hash,
        diagnostics: Vec::new(),
    }, execution_source: source_text, execution_source_map: source_map,
        start_definition:resolved_start_definition,original_declarations })
}

pub(super) fn build_legacy_linked_project_with_options(
    source: VirtualProjectSource,
    target_path_override: Option<&str>,
    run_for_symbol_values: bool,
    project_asset_registry: Option<Arc<ProjectAssetRegistry>>,
) -> Result<LinkedProject, LocalProjectError> {
    let source_profile = project_source_profile(&source, None)?;
    let graph = build_project_graph(source.clone())?;
    let entry_path = target_path_override
        .unwrap_or(&graph.entry_path)
        .to_string();
    let mut text_by_path = BTreeMap::new();
    for file in source.files {
        let path = normalize_project_path(&file.path)?;
        text_by_path.insert(path, file.utf8_text);
    }
    let entry_text = text_by_path.get(&entry_path).ok_or_else(|| {
        LocalProjectError::with_path(
            "E_PROJECT_ENTRY_MISSING",
            entry_path.clone(),
            "entry 파일이 없습니다",
        )
    })?;
    let mut modules = BTreeMap::new();
    collect_module_info(
        &entry_path,
        &entry_path,
        &text_by_path,
        &mut modules,
        &mut Vec::new(),
    )?;
    for path in modules.keys() {
        if let Some(text) = text_by_path.get(path) {
            validate_rd203_field_surface_before_link(text, path)?;
        }
    }

    let mut resolved_imports = Vec::new();
    let mut resolved_exports = Vec::new();
    for info in modules.values() {
        resolved_imports.extend(info.imports.iter().cloned());
        for (external_name, internal_name) in &info.exports {
            resolved_exports.push(ResolvedExport {
                module_path: info.path.clone(),
                external_name: external_name.clone(),
                internal_name: internal_name.clone(),
            });
        }
    }
    resolved_imports.sort_by(|a, b| {
        (&a.importer_path, &a.alias, &a.resolved_path).cmp(&(
            &b.importer_path,
            &b.alias,
            &b.resolved_path,
        ))
    });
    resolved_exports.sort_by(|a, b| {
        (&a.module_path, &a.external_name, &a.internal_name).cmp(&(
            &b.module_path,
            &b.external_name,
            &b.internal_name,
        ))
    });

    let mut show_requests = collect_alias_show_requests_from_ast(entry_text, &entry_path)?;
    let entry_info = modules.get(&entry_path).expect("entry info exists");
    for request in collect_alias_symbol_requests_from_tokens(entry_text)? {
        if entry_info
            .imports
            .iter()
            .any(|item| item.alias == request.alias)
        {
            if let Some(existing) = show_requests
                .iter_mut()
                .find(|item| item.alias == request.alias && item.symbol == request.symbol)
            {
                existing.write_span = existing.write_span.or(request.write_span);
                if existing.source_span.is_none() {
                    existing.source_span = request.source_span;
                }
            } else {
                show_requests.push(request);
            }
        }
    }
    let mut resolved_symbols = Vec::new();
    let mut entry_rewrites = BTreeMap::new();
    for request in show_requests {
        let import = entry_info
            .imports
            .iter()
            .find(|item| item.alias == request.alias)
            .ok_or_else(|| {
                LocalProjectError::with_path(
                    "E_ALIAS_UNKNOWN",
                    entry_path.clone(),
                    format!("알 수 없는 쓰임 alias입니다: {}", request.alias),
                )
            })?;
        if let Some(span) = request.write_span {
            return Err(LocalProjectError::with_path_span(
                "E_PROJECT_FOREIGN_WORLD_WRITE", &entry_path,
                format!("다른 모듬의 `{}.{}` 값은 여기서 바꿀 수 없습니다. 값을 만든 모듬의 움직씨에서 바꾸세요.",
                    request.alias, request.symbol),
                span,
            ));
        }
        let (resolved, rewritten_symbol) = resolve_imported_symbol_surface(
            &modules,
            &import.resolved_path,
            &request.symbol,
            request.source_span,
        )
        .map_err(|err| {
            if err.code == "E_SYMBOL_NOT_EXPORTED"
                && err.path.as_deref() == Some(import.resolved_path.as_str())
            {
                if let Some(span) = request.source_span {
                    return LocalProjectError::with_path_span(
                        err.code,
                        entry_path.clone(),
                        err.message,
                        span,
                    );
                }
            }
            err
        })?;
        entry_rewrites.insert(
            format!("{}.{}", request.alias, request.symbol),
            rewritten_symbol,
        );
        resolved_symbols.push(ResolvedSymbol {
            alias: request.alias,
            symbol: request.symbol,
            module_path: resolved.module_path,
            internal_name: resolved.internal_name,
            value: String::new(),
        });
    }

    let mut module_graph_order = modules.keys().cloned().collect::<Vec<_>>();
    module_graph_order.sort();
    let module_graph_sha256 = sha256_hex(
        serde_json::to_string(&json!({
            "schema": "ddn.local_project.module_graph.hash_input.v1",
            "order": module_graph_order.clone(),
            "imports": resolved_imports.clone(),
            "exports": resolved_exports.clone(),
        }))
        .expect("module graph hash input serialization")
        .as_bytes(),
    );

    let linked_execution_source = build_execution_source(
        &entry_path,
        &module_graph_order,
        &modules,
        &text_by_path,
        &entry_rewrites,
    )?;
    let output_rows = if run_for_symbol_values {
        let runtime = match project_asset_registry {
            Some(registry) => {
                runtime_surface::run_summary_from_supported_source_profile_with_project_assets_diagnostic(
                    &linked_execution_source.text,
                    &entry_path,
                    Some(1),
                    Some(source_profile),
                    registry,
                )
            }
            None => runtime_surface::run_summary_from_supported_source_profile_diagnostic(
                &linked_execution_source.text,
                &entry_path,
                Some(1),
                Some(source_profile),
            ),
        }
        .map_err(|err| {
            LocalProjectError::from_execution_diagnostic(remap_execution_diagnostic(
                &linked_execution_source.source_map,
                err,
            ))
        })?;
        let output_rows = json_string_array(runtime.get("output_log_texts"));
        let final_row = runtime
            .get("final_row")
            .and_then(JsonValue::as_object)
            .cloned()
            .unwrap_or_default();
        for symbol in &mut resolved_symbols {
            symbol.value = final_row
                .get(&symbol.internal_name)
                .map(json_scalar_to_output_text)
                .unwrap_or_default();
        }
        output_rows
    } else {
        Vec::new()
    };

    let hash_input = serde_json::to_string(&json!({
        "schema": "ddn.local_project_symbol_boundary.hash_input.v1",
        "entry_path": entry_path,
        "module_graph_order": module_graph_order.clone(),
        "module_graph_sha256": module_graph_sha256.clone(),
        "imports": resolved_imports.clone(),
        "exports": resolved_exports.clone(),
        "resolved_symbols": resolved_symbols.clone(),
        "output_rows": output_rows.clone(),
    }))
    .expect("symbol boundary hash input serialization");
    let symbol_boundary_sha256 = sha256_hex(hash_input.as_bytes());
    Ok(LinkedProject {
        entry_source: None,
        symbol_boundary: LocalProjectSymbolBoundary {
            schema: PROJECT_SYMBOL_BOUNDARY_SCHEMA,
            entry_path,
            module_graph_order,
            module_graph_sha256,
            imports: resolved_imports,
            exports: resolved_exports,
            resolved_symbols,
            output_rows,
            symbol_boundary_sha256,
            diagnostics: Vec::new(),
        },
        execution_source: linked_execution_source.text,
        execution_source_map: linked_execution_source.source_map,
        start_definition: graph.start_definition,
        original_declarations:Vec::new(),
    })
}

pub(super) fn validate_rd203_field_surface_before_link(
    source: &str,
    path: &str,
) -> Result<(), LocalProjectError> {
    const WRAPPER_PREFIX: &str = "매틱:움직씨 := {\n";
    const WRAPPER_SUFFIX: &str = "}\n";
    let masked = mask_module_metadata_blocks(source)?;
    match ddonirang_lang::parse_v25_with_mode(&masked, path, ddonirang_lang::ParseMode::Strict) {
        Ok(_) => return Ok(()),
        Err(err) if is_rd203_field_diagnostic(err.code()) => {
            let mut diagnostic = LocalProjectError::with_path_span(
                err.code(),
                path,
                err.message,
                (err.span.start, err.span.end.min(source.len())),
            );
            diagnostic.phase = Some("lang_parse");
            return Err(diagnostic);
        }
        Err(_) => {}
    }

    let mut wrapped =
        String::with_capacity(WRAPPER_PREFIX.len() + masked.len() + WRAPPER_SUFFIX.len() + 1);
    wrapped.push_str(WRAPPER_PREFIX);
    wrapped.push_str(&masked);
    if !masked.ends_with('\n') {
        wrapped.push('\n');
    }
    wrapped.push_str(WRAPPER_SUFFIX);
    if let Err(err) =
        ddonirang_lang::parse_v25_with_mode(&wrapped, path, ddonirang_lang::ParseMode::Strict)
    {
        if is_rd203_field_diagnostic(err.code()) {
            let span = if err.span.start >= WRAPPER_PREFIX.len()
                && err.span.end >= WRAPPER_PREFIX.len()
                && err.span.end - WRAPPER_PREFIX.len() <= source.len()
            {
                (
                    err.span.start - WRAPPER_PREFIX.len(),
                    err.span.end - WRAPPER_PREFIX.len(),
                )
            } else {
                (0, 0)
            };
            let mut diagnostic =
                LocalProjectError::with_path_span(err.code(), path, err.message, span);
            diagnostic.phase = Some("lang_parse");
            return Err(diagnostic);
        }
    }
    Ok(())
}

pub(super) fn is_rd203_field_diagnostic(code: &str) -> bool {
    matches!(
        code,
        "E_FIELD_MISSING" | "E_FIELD_TARGET_TYPE" | "E_FIELD_POSSESSIVE_SURFACE_FORBIDDEN"
    )
}

