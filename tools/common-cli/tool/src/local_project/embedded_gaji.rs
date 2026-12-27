use super::*;

const SUPPLIES: &[(&str, &str, &str)] = &[
    ("분포", "distributions", include_str!("../../../../../gaji/distributions/ddn/exports.ddn")),
    ("선형", "linear_algebra", include_str!("../../../../../gaji/linear_algebra/ddn/exports.ddn")),
    ("상수", "physical_constants", include_str!("../../../../../gaji/physical_constants/ddn/exports.ddn")),
    ("적분", "numerical_integration", include_str!("../../../../../gaji/numerical_integration/ddn/exports.ddn")),
    ("진자", "phys/pendulum", include_str!("../../../../../gaji/phys/pendulum/ddn/exports.ddn")),
    ("시간", "time", include_str!("../../../../../gaji/time/ddn/exports.ddn")),
];

pub(super) fn may_have_call(source: &str) -> bool {
    SUPPLIES.iter().any(|(alias, _, _)| source.match_indices(alias).any(|(start, _)| {
        source.as_bytes().get(start + alias.len()) == Some(&b'.')
    }))
}

fn default_call_sites<'a>(program: &'a ddonirang_lang::CanonProgram, source: &'a str)
    -> impl Iterator<Item = (Span, &'a str, &'a str)> + 'a
{
    program.origin.authored_call_name_spans().filter_map(|span| {
        let (alias, symbol) = source.get(span.start..span.end)?.split_once('.')?;
        SUPPLIES.iter().any(|(name, _, _)| *name == alias).then_some((span, alias, symbol))
    })
}

pub(super) fn has_call(program: &ddonirang_lang::CanonProgram, source: &str) -> bool {
    default_call_sites(program, source).next().is_some()
}

pub(super) struct EmbeddedCall {
    pub span: (usize, usize),
    pub provider: String,
    pub target: String,
}

pub(super) fn include_requested(
    graph: &mut LocalProjectGraph,
    texts: &mut BTreeMap<String, String>,
    programs: &mut BTreeMap<String, ddonirang_lang::CanonProgram>,
    directives: &mut BTreeMap<String, ProjectModuleDirectives>,
    module_definitions: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<BTreeMap<String, Vec<EmbeddedCall>>, LocalProjectError> {
    let mut requests = Vec::new();
    for (module, paths) in &graph.module_sources {
        for path in paths {
            let Some(program) = programs.get(path) else { continue };
            for (span, alias, symbol) in default_call_sites(program, &texts[path]) {
                if !directives[module].imports.iter().any(|row| row.alias == alias) {
                    requests.push((path.clone(), (span.start, span.end), alias.to_string(), symbol.to_string()));
                }
            }
        }
    }
    requests.sort();
    requests.dedup();

    let mut calls = BTreeMap::<String, Vec<EmbeddedCall>>::new();
    for (alias, directory, source) in SUPPLIES {
        if !requests.iter().any(|(_, _, name, _)| name == alias) {
            continue;
        }
        let provider = format!("__ddn_builtin_{alias}");
        let path = format!("__ddn_builtin/{directory}/exports.ddn");
        if graph.module_paths.contains_key(&provider) || texts.contains_key(&path) {
            return Err(LocalProjectError::with_path(
                "E_PROJECT_NAMESPACE_INTERNAL_COLLISION", &path, "기본 갖춤 내부 주소와 작품 원문이 충돌합니다",
            ));
        }
        let masked = source_resolution::mask_project_module_metadata(source, &path)?;
        let program = parse_unlinked_work_module_with_headers(&masked, &path, None, &Default::default())
            .map_err(|error| LocalProjectError::with_path_span(
                error.code(), &path, error.message, (error.span.start, error.span.end),
            ))?;
        let definitions = program.items.iter().map(|item| {
            let TopLevelItem::SeedDef(seed) = item;
            seed.canonical_name.clone()
        }).collect::<BTreeSet<_>>();
        let context = ModuleDirectiveContext::default().with_public_definitions(definitions.iter().cloned());
        let prefix = parse_module_directive_prefix(source, &path, &context)
            .map_err(|error| LocalProjectError::with_path_span(
                error.code(), &path, error.message, (error.span.start, error.span.end),
            ))?;
        let supply = external_provider_directives(&prefix);
        for (caller, span, _, symbol) in requests.iter().filter(|(_, _, name, _)| name == alias) {
            let export = supply.exports.iter().find(|row| row.external_name == *symbol)
                .ok_or_else(|| LocalProjectError::with_path_span(
                    "E_SYMBOL_NOT_EXPORTED", caller, format!("공개하지 않은 이름입니다: {alias}.{symbol}"), *span,
                ))?;
            calls.entry(caller.clone()).or_default().push(EmbeddedCall {
                span: *span,
                provider: provider.clone(),
                target: export.internal_name.clone(),
            });
        }
        graph.module_paths.insert(provider.clone(), path.clone());
        graph.module_sources.insert(provider.clone(), vec![path.clone()]);
        texts.insert(path.clone(), (*source).to_string());
        programs.insert(path, program);
        directives.insert(provider.clone(), supply);
        module_definitions.insert(provider, definitions);
    }
    for sites in calls.values_mut() {
        sites.sort_by_key(|call| call.span);
    }
    Ok(calls)
}
