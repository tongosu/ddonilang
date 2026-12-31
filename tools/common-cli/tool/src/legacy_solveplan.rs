use ddonirang_lang::ast::{CanonProgram, ExprKind, Stmt, TopLevelItem};
use serde_json::{json, Value as JsonValue};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "ddn.solveplan.v1";
const MAX_S1_UNKNOWNS: usize = 8;

#[derive(Clone, Debug)]
struct RelationRow {
    id: String,
    source_order: usize,
    text: String,
    lhs: String,
    rhs: String,
    defines: Option<String>,
    depends_on: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegratorMethod {
    Euler,
    SemiImplicitEuler,
}

impl IntegratorMethod {
    pub fn from_source(source: &str) -> Self {
        if source.contains("적분.반암시적오일러") || source.contains("반암시적오일러") {
            Self::SemiImplicitEuler
        } else {
            Self::Euler
        }
    }

    fn solveplan_method(self) -> &'static str {
        match self {
            Self::Euler => "ode_explicit_euler_v1",
            Self::SemiImplicitEuler => "ode_semi_implicit_euler_v1",
        }
    }

    fn surface(self) -> &'static str {
        match self {
            Self::Euler => "적분.오일러",
            Self::SemiImplicitEuler => "적분.반암시적오일러",
        }
    }
}

// Compatibility artifact for one admitted, top-level assertion in the common AST.
pub(crate) fn from_program(program: &CanonProgram) -> Result<String, String> {
    let statements = match (program.root_stmts.as_slice(), program.items.as_slice()) {
        ([], [TopLevelItem::SeedDef(seed)]) if seed.canonical_name == "매틱" => {
            seed.body.as_ref().map(|body| body.stmts.as_slice())
        }
        (root, []) => Some(root),
        _ => None,
    };
    let assertion = match statements {
        Some([Stmt::Mutate { value, .. }]) => match &value.kind {
            ExprKind::Assertion(assertion) => Some(assertion),
            _ => None,
        },
        _ => None,
    }.ok_or("실행 AST에서 단일 세움 대입이 필요합니다")?;
    let plan = build_solveplan_for_assertion(&assertion.body_source, IntegratorMethod::Euler);
    encode_solveplans(vec![plan])
}

#[doc(hidden)]
pub fn encode_solveplans(plans: Vec<JsonValue>) -> Result<String, String> {
    let payload = match plans.as_slice() {
        [single] => single.clone(),
        _ => json!({
            "schema": "ddn.solveplan.bundle.v1",
            "plans": plans,
        }),
    };
    serde_json::to_string_pretty(&payload)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

pub fn init_plan_from_base(body_source: &str, mut plan: JsonValue) -> JsonValue {
    let stage = plan
        .get("stage")
        .and_then(JsonValue::as_str)
        .unwrap_or("S3");
    if matches!(stage, "S0" | "S1") {
        if let Some(object) = plan.as_object_mut() {
            object.insert("init_plan".to_string(), init_plan_marker());
        }
        return plan;
    }

    let rows = parse_relation_rows(body_source);
    let unknowns = collect_unknowns(&rows);
    let mut unsupported = diagnostic_plan(
        body_source,
        "S3",
        "init_unsupported_v1",
        &rows,
        unknowns,
        "E_INIT_UNSUPPORTED",
        "채비 안 세움 초기화는 S0/S1 SolvePlan만 허용합니다",
    );
    if let Some(object) = unsupported.as_object_mut() {
        object.insert("init_plan".to_string(), init_plan_marker());
    }
    unsupported
}

fn init_plan_marker() -> JsonValue {
    json!({
        "kind": "t0_one_shot",
        "source": "chaebi_inner_seum",
        "apply": "before_madi_0",
        "allowed_stages": [
            "S0",
            "S1"
        ]
    })
}

pub fn build_solveplan_for_assertion(
    body_source: &str,
    integrator_method: IntegratorMethod,
) -> JsonValue {
    let rows = parse_relation_rows(body_source);
    if rows.is_empty() {
        return unsupported_plan(body_source, Vec::new(), "E_SEUM_UNSUPPORTED", "no relation rows");
    }
    if rows.iter().any(|row| derivative_slot(&row.lhs).is_some()) {
        return s2_plan(body_source, &rows, integrator_method);
    }
    let unknowns = collect_unknowns(&rows);
    if unknowns.len() > MAX_S1_UNKNOWNS {
        return unsupported_plan(
            body_source,
            unknowns,
            "E_SEUM_UNSUPPORTED",
            "S1 linear SolvePlan supports at most 8 unknowns",
        );
    }
    if let Some(conflict) = find_assign_conflict(&rows) {
        return diagnostic_plan(body_source, "S3", "unsupported_deferred_v1", &rows, unknowns, "E_SEUM_ASSIGN_CONFLICT", &format!("duplicate definition: {conflict}"));
    }
    if rows.iter().all(|row| row.defines.is_some()) {
        match causal_order(&rows) {
            Ok(order) => return s0_plan(body_source, &rows, unknowns, order),
            Err(code) => {
                return diagnostic_plan(
                    body_source,
                    "S3",
                    "unsupported_deferred_v1",
                    &rows,
                    unknowns,
                    code,
                    "cyclic or unsupported explicit algebra",
                )
            }
        }
    }
    if rows.len() < unknowns.len() {
        return diagnostic_plan(
            body_source,
            "S3",
            "unsupported_deferred_v1",
            &rows,
            unknowns,
            "E_SEUM_UNDERDETERMINED",
            "S1 linear SolvePlan has fewer relations than unknowns",
        );
    }
    if rows.len() > unknowns.len() {
        return diagnostic_plan(
            body_source,
            "S3",
            "unsupported_deferred_v1",
            &rows,
            unknowns,
            "E_SEUM_OVERDETERMINED",
            "S1 linear SolvePlan has more relations than unknowns",
        );
    }
    s1_plan(body_source, &rows, unknowns)
}

fn parse_relation_rows(body_source: &str) -> Vec<RelationRow> {
    split_relation_statements(body_source)
        .into_iter()
        .enumerate()
        .filter_map(|(idx, line)| parse_relation_row(idx, &line))
        .collect()
}

fn split_relation_statements(body_source: &str) -> Vec<String> {
    let normalized = body_source.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in normalized.char_indices() {
        let split_here = if ch == '.' {
            normalized[idx + ch.len_utf8()..]
                .chars()
                .next()
                .map(|next| next.is_whitespace())
                .unwrap_or(true)
        } else {
            ch == '\n'
        };
        if split_here {
            let line = normalized[start..idx].trim();
            if !line.is_empty() {
                out.push(line.to_string());
            }
            start = idx + ch.len_utf8();
        }
    }
    let line = normalized[start..].trim().trim_end_matches('.').trim();
    if !line.is_empty() {
        out.push(line.to_string());
    }
    out
}

fn parse_relation_row(idx: usize, line: &str) -> Option<RelationRow> {
    let (lhs, rhs) = line.split_once("=:= " ).or_else(|| line.split_once("=:="))?;
    let lhs = lhs.trim().to_string();
    let rhs = rhs.trim().to_string();
    let defines = is_simple_symbol(&lhs).then(|| lhs.clone());
    let define_set = defines.iter().cloned().collect::<BTreeSet<_>>();
    let depends_on = tokens_from_expr(&rhs)
        .into_iter()
        .filter(|token| !define_set.contains(token))
        .collect::<Vec<_>>();
    Some(RelationRow {
        id: format!("r{}", idx + 1),
        source_order: idx,
        text: format!("{lhs} =:= {rhs}"),
        lhs,
        rhs,
        defines,
        depends_on,
    })
}

fn derivative_slot(symbol: &str) -> Option<(String, usize)> {
    let apostrophes = symbol.chars().rev().take_while(|ch| *ch == '\'').count();
    if apostrophes == 0 || apostrophes > 2 {
        return None;
    }
    let base_len = symbol.len().checked_sub(apostrophes)?;
    let base = symbol[..base_len].trim();
    if base.is_empty() || !is_simple_symbol(base) {
        return None;
    }
    Some((base.to_string(), apostrophes))
}

fn is_simple_symbol(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first.is_ascii_digit() {
        return false;
    }
    text.chars()
        .all(|ch| ch == '_' || ch == '\'' || ch.is_alphanumeric())
}

fn tokens_from_expr(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch == '_' || ch == '\'' || ch == '.' || ch.is_alphanumeric() {
            current.push(ch);
        } else {
            push_token(&mut out, &mut current);
        }
    }
    push_token(&mut out, &mut current);
    let mut seen = BTreeSet::new();
    out.into_iter()
        .filter(|token| seen.insert(token.clone()))
        .collect()
}

fn push_token(out: &mut Vec<String>, current: &mut String) {
    if current.is_empty() {
        return;
    }
    if !current
        .chars()
        .all(|ch| ch.is_ascii_digit() || ch == '.')
    {
        out.push(current.clone());
    }
    current.clear();
}

fn collect_unknowns(rows: &[RelationRow]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        if let Some(name) = row.defines.as_ref() {
            if seen.insert(name.clone()) {
                out.push(name.clone());
            }
        }
        for token in tokens_from_expr(&row.lhs)
            .into_iter()
            .chain(tokens_from_expr(&row.rhs).into_iter())
        {
            if seen.insert(token.clone()) {
                out.push(token);
            }
        }
    }
    out
}

fn find_assign_conflict(rows: &[RelationRow]) -> Option<String> {
    let mut seen = BTreeSet::new();
    for row in rows {
        let Some(name) = row.defines.as_ref() else {
            continue;
        };
        if !seen.insert(name.clone()) {
            return Some(name.clone());
        }
    }
    None
}

fn causal_order(rows: &[RelationRow]) -> Result<Vec<String>, &'static str> {
    let defined = rows
        .iter()
        .filter_map(|row| row.defines.as_ref().map(|name| (name.clone(), row.id.clone())))
        .collect::<BTreeMap<_, _>>();
    let mut emitted = BTreeSet::new();
    let mut order = Vec::new();
    loop {
        let before = order.len();
        for row in rows {
            if emitted.contains(&row.id) {
                continue;
            }
            let ready = row.depends_on.iter().all(|dep| {
                defined
                    .get(dep)
                    .map(|dep_row| emitted.contains(dep_row))
                    .unwrap_or(true)
            });
            if ready {
                emitted.insert(row.id.clone());
                order.push(row.id.clone());
            }
        }
        if order.len() == rows.len() {
            return Ok(order);
        }
        if order.len() == before {
            return Err("E_SEUM_CYCLE");
        }
    }
}

fn s0_plan(
    body_source: &str,
    rows: &[RelationRow],
    unknowns: Vec<String>,
    causal_order: Vec<String>,
) -> JsonValue {
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(body_source),
        "stage": "S0",
        "method": "explicit_algebra_causalized_v1",
        "relations": relation_json(rows, true),
        "unknowns": unknowns,
        "lowering": {
            "causalization": "bipartite_matching_toposort_source_order_tiebreak",
            "causal_order": causal_order,
            "materialized_values": rows.iter().filter_map(|row| row.defines.clone()).collect::<Vec<_>>(),
            "phase": seum_phase_json(),
        },
        "diagnostics": [],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

fn s1_plan(body_source: &str, rows: &[RelationRow], unknowns: Vec<String>) -> JsonValue {
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(body_source),
        "stage": "S1",
        "method": "linear_system_bounded_exact_v1",
        "relations": relation_json(rows, false),
        "unknowns": unknowns,
        "lowering": {
            "bound": {
                "unknown_count_max": MAX_S1_UNKNOWNS,
                "unknown_count": collect_unknowns(rows).len(),
            },
            "causalization": "linear_system_source_order_tiebreak",
            "causal_order": rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>(),
            "phase": seum_phase_json(),
        },
        "diagnostics": [],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

fn s2_plan(
    body_source: &str,
    rows: &[RelationRow],
    integrator_method: IntegratorMethod,
) -> JsonValue {
    let slots = rows
        .iter()
        .filter_map(|row| {
            derivative_slot(&row.lhs).map(|(state, order)| {
                json!({
                    "source_order": row.source_order,
                    "slot": row.lhs,
                    "state": state,
                    "derivative_order": order,
                    "rhs": row.rhs,
                })
            })
        })
        .collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    let unknowns = slots
        .iter()
        .filter_map(|slot| slot.get("state").and_then(|value| value.as_str()))
        .filter(|state| seen.insert((*state).to_string()))
        .map(str::to_string)
        .collect::<Vec<_>>();
    let vector_components = vector_components_json(&slots);
    let mut lowering = json!({
        "derivative_lowering": "prime_slot_to_stdlib_integrator_v1",
        "integrator": {
            "surface": integrator_method.surface(),
            "stdlib_reference": integrator_method.surface(),
        },
        "state_slots": slots,
        "phase": seum_phase_json(),
    });
    if !vector_components.is_empty() {
        if let Some(object) = lowering.as_object_mut() {
            object.insert("vector_components".to_string(), JsonValue::Array(vector_components));
        }
    }
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(body_source),
        "stage": "S2",
        "method": integrator_method.solveplan_method(),
        "relations": relation_json(rows, false),
        "unknowns": unknowns,
        "lowering": lowering,
        "diagnostics": [],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

fn vector_components_json(slots: &[JsonValue]) -> Vec<JsonValue> {
    let mut groups: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for slot in slots {
        let Some(state) = slot.get("state").and_then(JsonValue::as_str) else {
            continue;
        };
        let Some((base, axis)) = state.rsplit_once('_') else {
            continue;
        };
        if !matches!(axis, "x" | "y" | "z") {
            continue;
        }
        let Some(slot_name) = slot.get("slot").and_then(JsonValue::as_str) else {
            continue;
        };
        groups
            .entry(base.to_string())
            .or_default()
            .insert(axis.to_string(), slot_name.to_string());
    }

    groups
        .into_iter()
        .map(|(base, axes)| {
            let present_components = ["x", "y", "z"]
                .into_iter()
                .filter(|axis| axes.contains_key(*axis))
                .collect::<Vec<_>>();
            let slots = ["x", "y", "z"]
                .into_iter()
                .filter_map(|axis| axes.get(axis).cloned())
                .collect::<Vec<_>>();
            json!({
                "base": base,
                "component_order": [
                    "x",
                    "y",
                    "z"
                ],
                "present_components": present_components,
                "slots": slots,
            })
        })
        .collect()
}

fn unsupported_plan(
    body_source: &str,
    unknowns: Vec<String>,
    code: &'static str,
    message: &str,
) -> JsonValue {
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(body_source),
        "stage": "S3",
        "method": "unsupported_deferred_v1",
        "relations": [],
        "unknowns": unknowns,
        "lowering": {
            "bound": {
                "unknown_count_max": MAX_S1_UNKNOWNS,
                "unknown_count": unknowns.len(),
            },
            "phase": seum_phase_json(),
        },
        "diagnostics": [{
            "code": code,
            "severity": "error",
            "message": message,
        }],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

fn diagnostic_plan(
    body_source: &str,
    stage: &'static str,
    method: &'static str,
    rows: &[RelationRow],
    unknowns: Vec<String>,
    code: &'static str,
    message: &str,
) -> JsonValue {
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(body_source),
        "stage": stage,
        "method": method,
        "relations": relation_json(rows, true),
        "unknowns": unknowns,
        "lowering": {
            "causalization": "bipartite_matching_toposort_source_order_tiebreak",
            "phase": seum_phase_json(),
        },
        "diagnostics": [{
            "code": code,
            "severity": "error",
            "message": message,
        }],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

#[doc(hidden)]
pub fn collect_connect_desugar_plans(source: &str) -> Vec<JsonValue> {
    source
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(|line| line.trim().trim_start_matches('\u{feff}').trim())
        .filter(|line| line.contains("잇기"))
        .map(|line| {
            if let Some((code, message)) = connect_diagnostic_for_surface(line) {
                return connect_diagnostic_plan(line, code, &message);
            }
            let Some(rows) = ddonirang_lang::connect_endpoint_relation_seum_rows(line) else {
                return connect_diagnostic_plan(
                    line,
                    "E_CONNECT_UNSUPPORTED_RULE",
                    "connect surface cannot lower to seum rows",
                );
            };
            connect_desugar_plan(line, &rows)
        })
        .collect()
}

fn connect_diagnostic_for_surface(surface: &str) -> Option<(&'static str, String)> {
    let rhs = surface
        .trim()
        .trim_end_matches('.')
        .split_once("<-")
        .map(|(_, expr)| expr.trim())
        .unwrap_or_else(|| surface.trim().trim_end_matches('.'));
    let (endpoints_part, rest) = rhs
        .split_once("을 (")
        .or_else(|| rhs.split_once("를 ("))?;
    let endpoints = split_connect_endpoint_names(endpoints_part)?;
    if endpoints.iter().any(|endpoint| !endpoint.contains('.')) {
        return Some((
            "E_CONNECT_NO_PORT",
            "connect endpoint must name an object and port".to_string(),
        ));
    }
    let inner = rest.split_once(") 잇기").map(|(inner, _)| inner)?;
    let mut channel_rules = BTreeMap::new();
    for sentence in inner.split(',').map(str::trim).filter(|it| !it.is_empty()) {
        let Some((channel, rule)) = parse_connect_inner_sentence(sentence) else {
            return Some((
                "E_CONNECT_UNSUPPORTED_RULE",
                format!("unsupported connect inner sentence: {sentence}"),
            ));
        };
        if let Some(previous) = channel_rules.insert(channel.to_string(), rule) {
            if previous != rule {
                return Some((
                    "E_CONNECT_CHANNEL_MISMATCH",
                    format!("conflicting connect rules for channel: {channel}"),
                ));
            }
        }
    }
    None
}

fn split_connect_endpoint_names(input: &str) -> Option<[String; 2]> {
    let (left, right) = input
        .split_once("과 ")
        .or_else(|| input.split_once("와 "))
        .or_else(|| input.split_once("과"))
        .or_else(|| input.split_once("와"))?;
    Some([left.trim().to_string(), right.trim().to_string()])
}

fn parse_connect_inner_sentence(sentence: &str) -> Option<(&str, &'static str)> {
    if sentence.contains("실리게") || sentence.contains("거슬러 흐르게") {
        return None;
    }
    let (channel, rest) = sentence
        .split_once("은 ")
        .or_else(|| sentence.split_once("는 "))
        .or_else(|| sentence.split_once("가 "))
        .or_else(|| sentence.split_once('은'))
        .or_else(|| sentence.split_once('는'))
        .or_else(|| sentence.split_once('가'))?;
    let rule = if rest.contains("같게") {
        "equality"
    } else if rest.contains("흐르게") {
        "flow"
    } else {
        return None;
    };
    Some((channel.trim(), rule))
}

pub fn connect_desugar_plan(surface: &str, rows: &[String]) -> JsonValue {
    let body_source = rows.join("\n");
    let relation_rows = parse_relation_rows(&body_source);
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(surface),
        "stage": "S1",
        "method": "connect_desugar_to_seum_rows_v1",
        "relations": relation_json(&relation_rows, false),
        "unknowns": collect_unknowns(&relation_rows),
        "lowering": {
            "connect_desugar": {
                "surface": surface,
                "rows": rows,
                "sign_convention": "incoming_positive_v1",
                "pure_desugar": true,
                "runtime_path": "seum_solveplan",
            },
            "phase": seum_phase_json(),
        },
        "diagnostics": [],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

pub fn connect_diagnostic_plan(surface: &str, code: &'static str, message: &str) -> JsonValue {
    json!({
        "schema": SCHEMA,
        "source_hash": sha256_prefixed(surface),
        "stage": "S3",
        "method": "connect_desugar_unsupported_v1",
        "relations": [],
        "unknowns": [],
        "lowering": {
            "connect_desugar": {
                "surface": surface,
                "rows": [],
                "sign_convention": "incoming_positive_v1",
                "pure_desugar": true,
                "runtime_path": "seum_solveplan",
            },
            "phase": seum_phase_json(),
        },
        "diagnostics": [{
            "code": code,
            "severity": "error",
            "message": message,
        }],
        "state_hash_inputs": default_state_hash_inputs(),
    })
}

fn relation_json(rows: &[RelationRow], include_defines: bool) -> Vec<JsonValue> {
    rows.iter()
        .map(|row| {
            if include_defines {
                json!({
                    "id": row.id,
                    "source_order": row.source_order,
                    "text": row.text,
                    "kind": if row.defines.is_some() { "explicit_algebra" } else { "linear" },
                    "defines": row.defines,
                    "depends_on": row.depends_on,
                })
            } else {
                json!({
                    "id": row.id,
                    "source_order": row.source_order,
                    "text": row.text,
                    "kind": "linear",
                    "depends_on": row.depends_on,
                })
            }
        })
        .collect()
}

fn default_state_hash_inputs() -> JsonValue {
    json!({
        "include": [
            "schema",
            "source_hash",
            "stage",
            "method",
            "relations",
            "unknowns",
            "lowering"
        ],
        "exclude": [
            "diagnostics",
            "execution_results"
        ]
    })
}

fn seum_phase_json() -> JsonValue {
    json!({
        "name": "seum_solve",
        "tick_order": [
            "state_read",
            "seum_solve",
            "state_write",
            "hook_next_segment"
        ],
        "writes_apply": "same_tick_before_hook_next_segment"
    })
}

fn sha256_prefixed(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    format!("sha256:{}", hex::encode(digest))
}

