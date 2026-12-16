use super::*;

use ddonirang_lang::module_directive::{DdlBundleSelection, ModuleTranslationRequest};

pub(super) const CATALOG_PATH: &str = "ddl/catalog.detjson";
const CATALOG_SCHEMA: &str = "ddn.gaji_ddl_catalog.v1";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema: String,
    bundles: Vec<Bundle>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    name: String,
    version: String,
    target_language: String,
    target_profile_version: String,
    path: String,
    content_sha256: String,
    #[serde(default)]
    registration_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LockedGajiDdl {
    consumer_module: String,
    consumer_source: String,
    #[serde(skip)]
    source_span: (usize, usize),
    target_language: String,
    target_profile_version: String,
    bundle: DdlBundleSelection,
    gaji_version: String,
    gaji_package_sha256: String,
    ddl_content_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    registration: Option<GajiDdlRegistration>,
    #[serde(skip)]
    binding: ddonirang_lang::module_directive::ModuleDirectiveEntry,
}

#[derive(Debug, Clone, Serialize)]
struct GajiDdlRegistration {
    path: String,
    sha256: String,
}

pub(super) fn resolve(
    graph: &LocalProjectGraph,
    texts: &BTreeMap<String, String>,
    packages: &[LocalGajiPin],
) -> Result<Vec<LockedGajiDdl>, LocalProjectError> {
    if packages.is_empty() { return Ok(Vec::new()); }
    let mut targets = graph.module_paths.keys().cloned().collect::<BTreeSet<_>>();
    for path in texts.keys() {
        targets.insert(path.clone());
        targets.insert(format!("./{path}"));
        if let Some(stem) = path.strip_suffix(".ddn") {
            targets.insert(stem.to_owned());
            targets.insert(format!("./{stem}"));
        }
    }

    let mut rows = Vec::new();
    let mut scopes = BTreeSet::new();
    for (module, sources) in &graph.module_sources {
        for path in sources {
            let source = &texts[path];
            if !source.contains("옮김") { continue; }
            let j1 = source.starts_with("#!日本語").then(|| {
                ddonirang_lang::ddl::CheckedJ1Profile::resolve(ddonirang_lang::ddl::J1_SOURCE_PROFILE)
            }).transpose().map_err(|error| LocalProjectError::with_path("E_DDL_ACTIVATION_PARSE", path, error.to_string()))?;
            let tokens = if let Some(profile) = j1 {
                Lexer::tokenize_j1_source(source, profile).map_err(|(error, span)| {
                    LocalProjectError::with_path_span("E_DDL_ACTIVATION_PARSE", path, error.message, (span.start, span.end))
                })?
            } else {
                Lexer::new(source).tokenize().map_err(|error| {
                    LocalProjectError::with_path("E_DDL_ACTIVATION_PARSE", path, error.message)
                })?
            };
            if !tokens.iter().any(|token| matches!(&token.kind, TokenKind::Ident(name) if name == "옮김")) {
                continue;
            }
            let lexical_public = tokens.iter().filter_map(|token| match &token.kind {
                TokenKind::Ident(name) | TokenKind::Josa(name) => Some(name.clone()),
                _ => None,
            });
            let context = ModuleDirectiveContext::default().with_known_imports(targets.clone())
                .with_public_definitions(lexical_public);
            let parsed = if let Some(profile) = j1 {
                ddonirang_lang::module_directive::parse_module_directive_prefix_with_j1_profile(source, path, &context, profile)
            } else {
                parse_module_directive_prefix(source, path, &context)
            };
            let directives = parsed.map_err(|error| {
                LocalProjectError::with_path_span("E_DDL_ACTIVATION_PARSE", path, error.message,
                    (error.span.start, error.span.end))
            })?;
            let Some(imports) = directives.imports else { continue; };
            let Some(request) = imports.translation else { continue; };
            let target = &imports.entries[0].target; // The directive parser requires exactly one entry.
            let pin = graph.gaji_aliases.get(target).and_then(|prefix| packages.iter().find(|pin| &pin.path == prefix))
                .or_else(|| {
                    let normalized = normalize_project_reference(target).ok()?;
                    graph.gaji_aliases.iter().find_map(|(alias, prefix)| {
                        (graph.module_paths.get(alias) == Some(&normalized))
                            .then(|| packages.iter().find(|pin| &pin.path == prefix)).flatten()
                    })
                });
            let Some(pin) = pin else {
                if request.bundle.as_ref().is_some_and(|bundle| packages.iter().any(|pin| pin.id == bundle.supplier)) {
                    return Err(at("E_GAJI_DDL_PROVIDER", path, &request, "지정한 가지 공급자가 이 쓰임의 대상과 다릅니다"));
                }
                continue;
            };
            let selected = request.bundle.as_ref().ok_or_else(|| at(
                "E_GAJI_DDL_SELECTION_REQUIRED", path, &request, "설치한 가지의 DDL 묶음을 하나 명시하세요",
            ))?;
            if selected.supplier != pin.id {
                return Err(at("E_GAJI_DDL_PROVIDER", path, &request, "지정한 공급자와 잠근 가지 ID가 다릅니다"));
            }
            if !scopes.insert((module, &pin.id, request.target_language.clone())) {
                return Err(at("E_GAJI_DDL_SELECTION_DUPLICATE", path, &request, "같은 모듬과 말씨에는 이 가지의 묶음을 하나만 고를 수 있습니다"));
            }
            let (content, registration) = resolve_bundle(texts, pin, selected, &request, path)?;
            rows.push(LockedGajiDdl {
                consumer_module: module.clone(), consumer_source: path.clone(),
                source_span: (request.span.start, request.span.end),
                target_language: request.target_language, target_profile_version: request.target_version,
                bundle: selected.clone(), gaji_version: pin.version.clone(),
                gaji_package_sha256: pin.package_sha256.clone(), ddl_content_sha256: content,
                registration, binding: imports.entries[0].clone(),
            });
        }
    }
    rows.sort_by(|left, right| (&left.consumer_module, &left.consumer_source, &left.bundle.supplier)
        .cmp(&(&right.consumer_module, &right.consumer_source, &right.bundle.supplier)));
    Ok(rows)
}

pub(super) fn link(
    source: &VirtualProjectSource,
    graph: &LocalProjectGraph,
    lock: &LocalGajiLock,
) -> Result<Option<LinkedProject>, LocalProjectError> {
    let Some(selection) = lock.ddl_selections.first() else { return Ok(None); };
    let located = |code, message| LocalProjectError::with_path_span(
        code, &selection.consumer_source, message, selection.source_span,
    );
    let registration = selection.registration.as_ref().ok_or_else(|| located(
        "E_DDL_ACTIVATION_SUPPLY_REQUIRED", "잠근 가지의 DDL 묶음을 실행하려면 등록 실행 문맥이 필요합니다",
    ))?;
    let provider = graph.module_paths.iter().find(|(module, _)| {
        graph.gaji_aliases.get(*module)
            .and_then(|prefix| gaji_id_from_vendor_path(prefix).ok()) == Some(selection.bundle.supplier.as_str())
    }).ok_or_else(|| located("E_GAJI_DDL_PROVIDER", "잠근 가지가 작품에서 사라졌습니다"))?;
    // This reuses the registered V4 single-entry interpreter: reject additional
    // sources until their checked call sites can be linked without dropping code.
    if lock.ddl_selections.len() != 1 || graph.module_sources.len() != 2
        || graph.entry_path != selection.consumer_source
        || graph.module_sources.get(&selection.consumer_module).map(Vec::as_slice) != Some(std::slice::from_ref(&selection.consumer_source)) {
        return Err(located("E_GAJI_DDL_ENTRY_SCOPE", "등록 DDL 실행에는 단일 시작 원문과 그 공급 가지가 필요합니다"));
    }
    let files = source.files.iter().map(|file| {
        Ok((normalize_project_path(&file.path)?, file.utf8_text.as_str()))
    }).collect::<Result<BTreeMap<_, _>, LocalProjectError>>()?;
    let raw = files.get(&registration.path).ok_or_else(|| located(
        "E_GAJI_DDL_REGISTRATION_MISSING", "잠근 등록 자료가 없습니다",
    ))?;
    if sha256_hex(raw.as_bytes()) != registration.sha256 {
        return Err(located("E_GAJI_DDL_REGISTRATION_HASH", "잠근 등록 자료의 내용이 바뀌었습니다"));
    }
    let provider_text = files.get(provider.1).ok_or_else(|| located("E_GAJI_DDL_PROVIDER", "설치 가지 원문이 없습니다"))?;
    let source_text = files.get(&graph.entry_path).ok_or_else(|| located("E_GAJI_DDL_ENTRY_SCOPE", "시작 원문이 없습니다"))?;
    let context = crate::authored_project::PublicCallableOriginalRecordV4::open_installed_gaji_context(
        raw, provider_text, &selection.bundle, &selection.target_language,
        &selection.target_profile_version, &selection.ddl_content_sha256, selection.binding.clone(),
    ).map_err(|message| LocalProjectError::with_path_span(
        "E_GAJI_DDL_REGISTRATION", &selection.consumer_source, message, selection.source_span,
    ))?;
    let program = ddonirang_lang::parser::Parser::parse_with_public_callable_context(source_text, &graph.entry_path, context.clone())
        .map_err(|error| LocalProjectError::with_path_span(
            error.code(), &graph.entry_path, error.message, (error.span.start, error.span.end),
        ))?;
    let start = graph.start_definition.as_ref().ok_or_else(|| located("E_PROJECT_START_REQUIRED", "시작 없는 작품은 실행할 수 없습니다"))?;
    if !program.root_stmts.is_empty() || !program.items.iter().any(|item| {
        let TopLevelItem::SeedDef(seed) = item;
        seed.canonical_name == *start && seed.seed_kind == ddonirang_lang::SeedKind::Umjikssi
            && seed.params.is_empty() && seed.body.is_some()
    }) {
        return Err(located("E_PROJECT_START_DEFINITION", "시작은 인자 없는 움직씨 정의 하나를 가리켜야 합니다"));
    }
    let declarations = program.items.iter().filter_map(|item| {
        let TopLevelItem::SeedDef(seed)=item;
        (seed.canonical_name == *start).then(|| (graph.entry_path.clone(), seed.clone()))
    }).collect::<Vec<_>>();
    let imports = vec![ResolvedImport {
        importer_path: graph.entry_path.clone(), alias: selection.binding.local_name.clone(),
        source: selection.binding.target.clone(), resolved_path: provider.1.clone(),
    }];
    let exports = context.profile().surfaces().iter().filter_map(|surface| {
        context.bindings().iter().find(|binding| binding.definition == surface.identity).map(|binding| {
            ResolvedExport { module_path: provider.1.clone(), external_name: surface.surface.clone(), internal_name: binding.original.canonical_name.clone() }
        })
    }).collect::<Vec<_>>();
    let hash = sha256_hex(serde_json::to_string(&json!({
        "graph": graph.project_graph_sha256, "lock": lock.lock_sha256, "imports": imports, "exports": exports,
    })).expect("registered project boundary serializes").as_bytes());
    let map = vec![LinkedSourceSegment {
        generated_start: 0, generated_end: source_text.len(), source_path: graph.entry_path.clone(),
        source_boundaries: (0..=source_text.len()).collect(),
    }];
    let entry = LinkedEntrySource {
        entry_path: graph.entry_path.clone(),
        files: BTreeMap::from([
            (graph.entry_path.clone(), (selection.consumer_module.clone(), (*source_text).to_owned())),
            (provider.1.clone(), (provider.0.clone(), (*provider_text).to_owned())),
        ]),
        source_map: map.clone(), declarations: declarations.clone(), embedded_paths: BTreeSet::new(),
        j1: None, gaji_ddl: Some(context), captures: std::sync::OnceLock::new(),
    };
    Ok(Some(LinkedProject {
        entry_source: Some(Arc::new(entry)),
        original_declarations: declarations,
        requires_registered_nominal_owner: false,
        execution_source: (*source_text).to_owned(),
        execution_source_map: map,
        start_definition: Some(start.clone()),
        symbol_boundary: LocalProjectSymbolBoundary {
            schema: PROJECT_SYMBOL_BOUNDARY_SCHEMA, entry_path: graph.entry_path.clone(),
            module_graph_order: vec![provider.1.clone(), graph.entry_path.clone()],
            module_graph_sha256: hash.clone(), imports, exports, resolved_symbols: Vec::new(),
            output_rows: Vec::new(), symbol_boundary_sha256: hash, diagnostics: Vec::new(),
        },
    }))
}

pub(crate) struct GajiDdlSourceOwner {
    pub(crate) lock_sha256: String,
    pub(crate) registration: String,
    pub(crate) context: Arc<ddonirang_lang::parser::RegisteredPublicCallableContext>,
    pub(crate) path: String,
    pub(crate) evidence: JsonValue,
}

pub(crate) fn saved_source_owner(source: &VirtualProjectSource) -> Result<GajiDdlSourceOwner, LocalProjectError> {
    let graph = build_project_graph(source.clone())?;
    let lock = build_project_gaji_lock(source.clone(), true)?;
    let linked = link(source, &graph, &lock)?.ok_or_else(|| LocalProjectError::new(
        "E_GAJI_DDL_SELECTION_REQUIRED", "저장할 가지 DDL 선택이 없습니다",
    ))?;
    let selection = lock.ddl_selections.first().ok_or_else(|| LocalProjectError::new(
        "E_GAJI_DDL_SELECTION_REQUIRED", "저장할 가지 DDL 선택이 없습니다",
    ))?;
    let registration = selection.registration.as_ref().and_then(|pin| {
        source.files.iter().find(|file| file.path == pin.path)
    }).ok_or_else(|| LocalProjectError::new("E_GAJI_DDL_REGISTRATION_MISSING", "잠근 등록 자료가 없습니다"))?;
    let context = linked.entry_source.as_ref().and_then(|entry| entry.gaji_ddl()).cloned()
        .ok_or_else(|| LocalProjectError::new("E_DDL_ACTIVATION_SUPPLY_REQUIRED", "잠근 등록 문맥이 없습니다"))?;
    Ok(GajiDdlSourceOwner {
        lock_sha256: lock.lock_sha256.clone(),
        registration: registration.utf8_text.clone(),
        context,
        path: selection.consumer_source.clone(),
        evidence: json!({"lock_sha256":lock.lock_sha256, "packages":lock.packages,
            "ddl_selections":lock.ddl_selections}),
    })
}

fn at(code: &'static str, path: &str, request: &ModuleTranslationRequest, message: &str) -> LocalProjectError {
    LocalProjectError::with_path_span(code, path, message, (request.span.start, request.span.end))
}

fn resolve_bundle(
    texts: &BTreeMap<String, String>,
    pin: &LocalGajiPin,
    selected: &DdlBundleSelection,
    request: &ModuleTranslationRequest,
    consumer: &str,
) -> Result<(String, Option<GajiDdlRegistration>), LocalProjectError> {
    let artifact_path = format!("{}/artifact.detjson", pin.path);
    let missing = || at("E_GAJI_DDL_BUNDLE_MISSING", consumer, request, "정확히 지정한 DDL 묶음이 설치 가지에 없습니다");
    let raw = texts.get(&artifact_path).ok_or_else(missing)?;
    // Graph admission has already verified these artifact bytes against the installed files.
    let artifact: LocalGajiArtifact = serde_json::from_str(raw)
        .map_err(|_| at("E_GAJI_DDL_CATALOG", consumer, request, "설치 가지 자료를 읽을 수 없습니다"))?;
    let catalog = artifact.files.iter().find(|file| file.path == CATALOG_PATH).ok_or_else(missing)?;
    let catalog: Catalog = serde_json::from_str(&catalog.utf8_text)
        .map_err(|_| at("E_GAJI_DDL_CATALOG", consumer, request, "가지의 DDL 목록 형식이 다릅니다"))?;
    if catalog.schema != CATALOG_SCHEMA {
        return Err(at("E_GAJI_DDL_CATALOG", consumer, request, "가지의 DDL 목록 판이 다릅니다"));
    }
    let mut found = catalog.bundles.iter().filter(|bundle| {
        bundle.name == selected.name && bundle.version == selected.version
    });
    let bundle = found.next().ok_or_else(missing)?;
    if found.next().is_some() {
        return Err(at("E_GAJI_DDL_BUNDLE_DUPLICATE", consumer, request, "같은 이름·판본의 DDL 묶음이 둘 이상입니다"));
    }
    if bundle.target_language != request.target_language || bundle.target_profile_version != request.target_version {
        return Err(at("E_GAJI_DDL_PROFILE", consumer, request, "선택한 묶음과 원문의 말씨·글판 판본이 다릅니다"));
    }
    let file = artifact.files.iter().find(|file| {
        bundle.path.starts_with("ddl/") && bundle.path.ends_with(".ddl") && file.path == bundle.path
    }).ok_or_else(missing)?;
    if file.sha256 != bundle.content_sha256 {
        return Err(at("E_GAJI_DDL_CONTENT", consumer, request, "선택한 DDL 파일과 묶음 목록의 내용 해시가 다릅니다"));
    }
    let registration = bundle.registration_path.as_ref().map(|path| {
        let member = artifact.files.iter().find(|file| {
            path.starts_with("ddl/") && path.ends_with(".detjson") && path != CATALOG_PATH && file.path == *path
        }).ok_or_else(|| at("E_GAJI_DDL_REGISTRATION_MISSING", consumer, request, "목록에 지정한 등록 자료가 가지에 없습니다"))?;
        Ok::<_,LocalProjectError>(GajiDdlRegistration { path: format!("{}/{}", pin.path, path), sha256: member.sha256.clone() })
    }).transpose()?;
    Ok((file.sha256.clone(), registration))
}
