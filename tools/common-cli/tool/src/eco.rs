//! Shared product implementation for the `eco` command family.
//!
//! Both the `ddonirang-tool` binary and the public `teul eco` frontdoor call
//! this module.  Keeping the evaluator, sealed input, atomic commit and report
//! carrier here prevents the two CLIs from silently assigning different
//! meanings to the same Korean source.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use ddonirang_core::platform::{
    DetNuri, InputSnapshot, InputSource, NetEvent, NuriWorld, Origin, Patch, PatchOp, ResourceValue,
};
use ddonirang_core::{
    canonical_execution_binding_hash, AtomicCommitStatus, Fixed64, LegacySinglePatchEnvelope, Nuri,
    VecSignalSink,
};
use ddonirang_lang::runtime::Value;
use serde::Deserialize;
use serde_json::{Map, Value as JsonValue};

use crate::ddn_runtime::{DdnProgram, DdnRunner};
use crate::eco_atomic_wire;

#[derive(Debug, Deserialize)]
struct MacroMicroRunnerInput {
    schema: Option<String>,
    #[serde(default)]
    seed: u64,
    ticks: u64,
    #[serde(default)]
    shock: Option<ShockRaw>,
    models: ModelPaths,
    #[serde(default)]
    diagnostics: Vec<DiagnosticSpec>,
    #[serde(default)]
    report_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ShockRaw {
    #[serde(rename = "type")]
    kind: Option<String>,
    target: Option<String>,
    delta: Option<JsonValue>,
    #[serde(rename = "at_tick")]
    at_tick: Option<u64>,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelPaths {
    #[serde(rename = "거시")]
    macro_model: String,
    #[serde(rename = "미시")]
    micro_model: String,
}

#[derive(Debug, Deserialize)]
struct DiagnosticSpec {
    name: String,
    lhs: String,
    rhs: String,
    #[serde(default)]
    threshold: Option<JsonValue>,
    #[serde(default, rename = "허용오차")]
    tolerance: Option<JsonValue>,
}

struct ModelSnapshot {
    fixed: BTreeMap<String, Fixed64>,
    values: BTreeMap<String, ResourceValue>,
    commit_log: Vec<JsonValue>,
}

struct ModelSeries {
    snapshots: Vec<BTreeMap<String, Fixed64>>,
    commit_log: Vec<JsonValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShockScope {
    Both,
    MacroOnly,
    MicroOnly,
}

impl ShockScope {
    fn applies_macro(self) -> bool {
        matches!(self, Self::Both | Self::MacroOnly)
    }

    fn applies_micro(self) -> bool {
        matches!(self, Self::Both | Self::MicroOnly)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Both => "양쪽",
            Self::MacroOnly => "거시",
            Self::MicroOnly => "미시",
        }
    }
}

#[derive(Clone, Debug)]
struct ShockSpec {
    kind: Option<String>,
    target: String,
    delta: Fixed64,
    at_tick: u64,
    scope: ShockScope,
}

pub fn run_macro_micro(input: &Path, out: Option<&Path>) -> Result<(), String> {
    let text = read_text(input, "E_ECO_RUNNER_READ")?;
    let spec: MacroMicroRunnerInput =
        serde_json::from_str(&text).map_err(|error| format!("E_ECO_RUNNER_PARSE {error}"))?;
    if spec.schema.as_deref() != Some("ddn.macro_micro_runner.v0") {
        return Err(
            "E_ECO_RUNNER_SCHEMA schema=ddn.macro_micro_runner.v0 이어야 합니다".to_string(),
        );
    }
    if spec.ticks == 0 {
        return Err("E_ECO_RUNNER_TICKS ticks는 1 이상이어야 합니다".to_string());
    }
    if spec.diagnostics.is_empty() {
        return Err("E_ECO_RUNNER_DIAG diagnostics는 최소 1개 이상이어야 합니다".to_string());
    }

    let base_dir = input.parent().unwrap_or_else(|| Path::new("."));
    let macro_path = resolve_model_path(base_dir, &spec.models.macro_model);
    let micro_path = resolve_model_path(base_dir, &spec.models.micro_model);
    let macro_source = read_text(&macro_path, "E_ECO_RUNNER_MODEL_READ")?;
    let micro_source = read_text(&micro_path, "E_ECO_RUNNER_MODEL_READ")?;
    let shock = parse_shock(spec.shock.as_ref(), spec.ticks)?;

    let mut macro_keys = collect_scope_keys(&spec.diagnostics, true);
    let mut micro_keys = collect_scope_keys(&spec.diagnostics, false);
    if let Some(shock) = shock.as_ref() {
        macro_keys.insert(shock.target.clone());
        micro_keys.insert(shock.target.clone());
    }

    let macro_series = run_model_series(
        &macro_source,
        spec.seed,
        spec.ticks,
        shock.as_ref(),
        true,
        &macro_keys,
    )?;
    let micro_series = run_model_series(
        &micro_source,
        spec.seed,
        spec.ticks,
        shock.as_ref(),
        false,
        &micro_keys,
    )?;

    let shock_tick = shock.as_ref().map(|value| value.at_tick);
    let mut rows = Vec::with_capacity(spec.diagnostics.len());
    for diagnostic in &spec.diagnostics {
        let threshold = parse_threshold(diagnostic)?;
        let mut divergence_tick = None;
        let mut max_delta = Fixed64::ZERO;
        let mut before_ok = true;
        let mut after_ok = true;
        let mut before_seen = false;
        let mut after_seen = false;

        for tick in 1..=spec.ticks {
            let macro_state = &macro_series.snapshots[(tick - 1) as usize];
            let micro_state = &micro_series.snapshots[(tick - 1) as usize];
            let lhs = resolve_reference(&diagnostic.lhs, macro_state, micro_state)?;
            let rhs = resolve_reference(&diagnostic.rhs, macro_state, micro_state)?;
            let delta = fixed64_abs(lhs.saturating_sub(rhs));
            if delta.raw_i64() > max_delta.raw_i64() {
                max_delta = delta;
            }
            let converged = delta.raw_i64() <= threshold.raw_i64();
            if !converged && divergence_tick.is_none() {
                divergence_tick = Some(tick);
            }
            if let Some(shock_tick) = shock_tick {
                if tick < shock_tick {
                    before_seen = true;
                    before_ok &= converged;
                } else {
                    after_seen = true;
                    after_ok &= converged;
                }
            } else {
                before_seen = true;
                before_ok &= converged;
                after_seen = true;
                after_ok &= converged;
            }
        }
        if !before_seen {
            before_ok = true;
        }
        if !after_seen {
            after_ok = true;
        }

        let mut row = Map::new();
        row.insert(
            "name".to_string(),
            JsonValue::String(diagnostic.name.clone()),
        );
        row.insert(
            "convergence_before_shock".to_string(),
            JsonValue::Bool(before_ok),
        );
        row.insert(
            "convergence_after_shock".to_string(),
            JsonValue::Bool(after_ok),
        );
        match divergence_tick {
            Some(value) => {
                row.insert(
                    "divergence_tick".to_string(),
                    JsonValue::Number(value.into()),
                );
                row.insert(
                    "max_delta".to_string(),
                    JsonValue::String(format_fixed64(max_delta)),
                );
                row.insert(
                    "error_code".to_string(),
                    JsonValue::String(infer_error_code(diagnostic).to_string()),
                );
            }
            None => {
                row.insert("divergence_tick".to_string(), JsonValue::Null);
            }
        }
        rows.push(JsonValue::Object(row));
    }

    let mut report = Map::new();
    report.insert(
        "schema".to_string(),
        JsonValue::String("ddn.runner_report.v0".to_string()),
    );
    report.insert("seed".to_string(), JsonValue::String(crate::input_receipt::exact_u64_text(spec.seed)));
    report.insert("ticks".to_string(), JsonValue::Number(spec.ticks.into()));
    report.insert(
        "shock_tick".to_string(),
        shock_tick
            .map(|value| JsonValue::Number(value.into()))
            .unwrap_or(JsonValue::Null),
    );
    if let Some(shock) = shock.as_ref() {
        report.insert(
            "shock_target".to_string(),
            JsonValue::String(shock.target.clone()),
        );
        report.insert(
            "shock_delta".to_string(),
            JsonValue::String(format_fixed64(shock.delta)),
        );
        report.insert(
            "shock_scope".to_string(),
            JsonValue::String(shock.scope.label().to_string()),
        );
        if let Some(kind) = shock.kind.as_ref() {
            report.insert("shock_type".to_string(), JsonValue::String(kind.clone()));
        }
    }
    report.insert(
        "commit_logs".to_string(),
        serde_json::json!({
            "거시": macro_series.commit_log,
            "미시": micro_series.commit_log,
        }),
    );
    report.insert("results".to_string(), JsonValue::Array(rows));

    let out_path = resolve_macro_report_path(input, spec.report_path.as_deref(), out);
    write_report(
        &out_path,
        JsonValue::Object(report),
        "E_ECO_RUNNER_REPORT_DIR",
        "E_ECO_RUNNER_REPORT_JSON",
        "E_ECO_RUNNER_REPORT_WRITE",
    )?;
    println!("eco_runner_report={}", out_path.display());
    Ok(())
}

pub fn run_network_flow(
    input: &Path,
    ticks: u64,
    seed: u64,
    threshold_raw_i64: i64,
    out: Option<&Path>,
) -> Result<(), String> {
    if ticks == 0 {
        return Err("E_ECO_NETWORK_FLOW ticks는 1 이상이어야 합니다".to_string());
    }
    let threshold = Fixed64::from_raw_i64(threshold_raw_i64);
    let source = read_text(input, "E_ECO_NETWORK_FLOW_READ")?;
    let preload = ["총수입", "총지출", "임금", "이전소득", "소비", "세금"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let snapshot = run_model_snapshot(&source, "eco/network-flow", seed, ticks, &preload)?;
    let lhs = resolve_network_income(&snapshot.fixed)?;
    let rhs = resolve_network_spending(&snapshot.fixed)?;
    let delta = fixed64_abs(lhs.saturating_sub(rhs));
    let converged = delta.raw_i64() <= threshold.raw_i64();

    let mut report = Map::new();
    report.insert(
        "schema".to_string(),
        JsonValue::String("ddn.eco.network_flow_report.v0".to_string()),
    );
    report.insert("seed".to_string(), JsonValue::String(crate::input_receipt::exact_u64_text(seed)));
    report.insert("ticks".to_string(), JsonValue::Number(ticks.into()));
    report.insert("lhs".to_string(), JsonValue::String(format_fixed64(lhs)));
    report.insert("rhs".to_string(), JsonValue::String(format_fixed64(rhs)));
    report.insert(
        "delta".to_string(),
        JsonValue::String(format_fixed64(delta)),
    );
    report.insert(
        "threshold".to_string(),
        JsonValue::String(format_fixed64(threshold)),
    );
    report.insert(
        "result".to_string(),
        JsonValue::String(if converged { "수렴" } else { "발산" }.to_string()),
    );
    report.insert(
        "commit_log".to_string(),
        JsonValue::Array(snapshot.commit_log),
    );
    if !converged {
        report.insert(
            "error_code".to_string(),
            JsonValue::String("E_SFC_IDENTITY_VIOLATION".to_string()),
        );
    }

    let out_path = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| build_dir().join("eco").join("network_flow.report.detjson"));
    write_report(
        &out_path,
        JsonValue::Object(report),
        "E_ECO_NETWORK_FLOW_DIR",
        "E_ECO_NETWORK_FLOW_JSON",
        "E_ECO_NETWORK_FLOW_WRITE",
    )?;
    println!("eco_network_flow_report={}", out_path.display());
    if converged {
        Ok(())
    } else {
        Err("E_SFC_IDENTITY_VIOLATION".to_string())
    }
}

pub fn run_abm_spatial(
    input: &Path,
    ticks: u64,
    seed: u64,
    out: Option<&Path>,
) -> Result<(), String> {
    if ticks == 0 {
        return Err("E_ECO_ABM_SPATIAL ticks는 1 이상이어야 합니다".to_string());
    }
    let source = read_text(input, "E_ECO_ABM_SPATIAL_READ")?;
    let preload = ["지니계수", "평균부", "최대부", "분위90", "부목록"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let snapshot = run_model_snapshot(&source, "eco/abm-spatial", seed, ticks, &preload)?;
    let wealth = extract_wealth(&snapshot.values);
    let gini = snapshot
        .fixed
        .get("지니계수")
        .copied()
        .or_else(|| wealth.as_ref().map(|values| eco_gini(values)))
        .unwrap_or(Fixed64::ZERO);
    let mean = snapshot
        .fixed
        .get("평균부")
        .copied()
        .or_else(|| wealth.as_ref().map(|values| eco_mean(values)))
        .unwrap_or(Fixed64::ZERO);
    let max = snapshot
        .fixed
        .get("최대부")
        .copied()
        .or_else(|| wealth.as_ref().map(|values| eco_max(values)))
        .unwrap_or(Fixed64::ZERO);
    let p90 = snapshot
        .fixed
        .get("분위90")
        .copied()
        .or_else(|| {
            wealth.as_ref().map(|values| {
                eco_quantile_linear(
                    values,
                    Fixed64::parse_decimal("0.9").unwrap_or(Fixed64::ZERO),
                )
            })
        })
        .unwrap_or(Fixed64::ZERO);

    let mut report = Map::new();
    report.insert(
        "schema".to_string(),
        JsonValue::String("ddn.eco.abm_spatial_report.v0".to_string()),
    );
    report.insert("seed".to_string(), JsonValue::String(crate::input_receipt::exact_u64_text(seed)));
    report.insert("ticks".to_string(), JsonValue::Number(ticks.into()));
    report.insert("gini".to_string(), JsonValue::String(format_fixed64(gini)));
    report.insert(
        "mean_wealth".to_string(),
        JsonValue::String(format_fixed64(mean)),
    );
    report.insert(
        "max_wealth".to_string(),
        JsonValue::String(format_fixed64(max)),
    );
    report.insert(
        "p90_wealth".to_string(),
        JsonValue::String(format_fixed64(p90)),
    );
    if let Some(wealth) = wealth.as_ref() {
        report.insert(
            "agent_count".to_string(),
            JsonValue::Number((wealth.len() as u64).into()),
        );
    }
    report.insert(
        "commit_log".to_string(),
        JsonValue::Array(snapshot.commit_log),
    );

    let out_path = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| build_dir().join("eco").join("abm_spatial.report.detjson"));
    write_report(
        &out_path,
        JsonValue::Object(report),
        "E_ECO_ABM_SPATIAL_DIR",
        "E_ECO_ABM_SPATIAL_JSON",
        "E_ECO_ABM_SPATIAL_WRITE",
    )?;
    println!("eco_abm_spatial_report={}", out_path.display());
    Ok(())
}

fn run_model_series(
    source: &str,
    seed: u64,
    ticks: u64,
    shock: Option<&ShockSpec>,
    is_macro: bool,
    resource_keys: &BTreeSet<String>,
) -> Result<ModelSeries, String> {
    let execution_source = prepare_eco_execution_source(source);
    let program = DdnProgram::from_source(&execution_source, "<eco_runner>")
        .map_err(|error| format!("E_ECO_RUNNER_MODEL_PARSE {error}"))?;
    let mut runner = DdnRunner::new(program, "매마디");
    let mut nuri = DetNuri::new();
    let mut defaults = HashMap::new();
    for key in resource_keys {
        defaults.insert(key.clone(), Value::Fixed64(Fixed64::ZERO));
    }
    defaults.insert(
        "__wasm_start_once".to_string(),
        Value::Fixed64(Fixed64::ZERO),
    );
    let mut snapshots = Vec::with_capacity(ticks as usize);
    let mut commit_log = Vec::with_capacity(ticks as usize);
    let route = if is_macro { "eco/macro" } else { "eco/micro" };

    for tick in 1..=ticks {
        let applicable_shock = shock.filter(|shock| {
            shock.at_tick == tick
                && ((is_macro && shock.scope.applies_macro())
                    || (!is_macro && shock.scope.applies_micro()))
        });
        let input = input_snapshot(tick.saturating_sub(1), seed, applicable_shock)?;
        let mut evaluation_world = nuri.world().clone();
        let mut patch_ops = Vec::new();
        if let Some(shock) = applicable_shock {
            patch_ops.push(apply_shock_to_evaluation_world(
                &mut evaluation_world,
                shock,
            ));
        }
        let output = runner
            .run_update(&evaluation_world, &input, &defaults)
            .map_err(|error| format!("E_ECO_RUNNER_MODEL_EXEC {error}"))?;
        patch_ops.extend(output.patch.ops);
        append_persisted_resources(&mut patch_ops, output.resources);

        commit_log.push(commit_atomic_frame(
            source,
            route,
            &input,
            Patch {
                ops: patch_ops,
                origin: Origin::system("eco_runner"),
            },
            &mut nuri,
        )?);
        snapshots.push(
            nuri.world()
                .resource_fixed64_entries()
                .into_iter()
                .collect(),
        );
    }
    Ok(ModelSeries {
        snapshots,
        commit_log,
    })
}

fn run_model_snapshot(
    source: &str,
    route: &str,
    seed: u64,
    ticks: u64,
    resource_keys: &BTreeSet<String>,
) -> Result<ModelSnapshot, String> {
    let execution_source = prepare_eco_execution_source(source);
    let program = DdnProgram::from_source(&execution_source, "<eco_single>")
        .map_err(|error| format!("E_ECO_MODEL_PARSE {error}"))?;
    let mut runner = DdnRunner::new(program, "매마디");
    let mut nuri = DetNuri::new();
    let mut defaults = HashMap::new();
    for key in resource_keys {
        defaults.insert(key.clone(), Value::Fixed64(Fixed64::ZERO));
    }
    defaults.insert(
        "__wasm_start_once".to_string(),
        Value::Fixed64(Fixed64::ZERO),
    );
    let mut commit_log = Vec::with_capacity(ticks as usize);
    for tick in 1..=ticks {
        let input = input_snapshot(tick.saturating_sub(1), seed, None)?;
        let output = runner
            .run_update(nuri.world(), &input, &defaults)
            .map_err(|error| format!("E_ECO_MODEL_EXEC {error}"))?;
        let mut patch_ops = output.patch.ops;
        append_persisted_resources(&mut patch_ops, output.resources);
        commit_log.push(commit_atomic_frame(
            source,
            route,
            &input,
            Patch {
                ops: patch_ops,
                origin: Origin::system("eco"),
            },
            &mut nuri,
        )?);
    }
    Ok(ModelSnapshot {
        fixed: nuri
            .world()
            .resource_fixed64_entries()
            .into_iter()
            .collect(),
        values: nuri.world().resource_value_entries().into_iter().collect(),
        commit_log,
    })
}

fn append_persisted_resources(patch_ops: &mut Vec<PatchOp>, resources: HashMap<String, Value>) {
    let mut persisted = BTreeMap::new();
    for (key, value) in resources {
        match value {
            Value::Fixed64(number) => {
                persisted.insert(key, number);
            }
            Value::Unit(unit) if unit.is_dimensionless() => {
                persisted.insert(key, unit.value);
            }
            _ => {}
        }
    }
    patch_ops.extend(
        persisted
            .into_iter()
            .map(|(tag, value)| PatchOp::SetResourceFixed64 { tag, value }),
    );
}

fn input_snapshot(
    tick_id: u64,
    seed: u64,
    shock: Option<&ShockSpec>,
) -> Result<InputSnapshot, String> {
    let net_events = shock
        .map(|shock| -> Result<Vec<NetEvent>, String> {
            let payload = BTreeMap::from([
                (
                    "at_tick".to_string(),
                    JsonValue::Number(shock.at_tick.into()),
                ),
                (
                    "delta_raw_i64".to_string(),
                    JsonValue::Number(shock.delta.raw_i64().into()),
                ),
                (
                    "kind".to_string(),
                    shock
                        .kind
                        .as_ref()
                        .map(|value| JsonValue::String(value.clone()))
                        .unwrap_or(JsonValue::Null),
                ),
                (
                    "schema".to_string(),
                    JsonValue::String("ddn.eco_shock_input.v0".to_string()),
                ),
                (
                    "scope".to_string(),
                    JsonValue::String(shock.scope.label().to_string()),
                ),
                (
                    "target".to_string(),
                    JsonValue::String(shock.target.clone()),
                ),
            ]);
            let payload_detjson = serde_json::to_string(&payload)
                .map_err(|error| format!("E_ECO_RUNNER_SHOCK_INPUT_JSON {error}"))?;
            Ok(vec![NetEvent {
                sender: "eco_runner".to_string(),
                seq: 0,
                order_key: format!("eco_shock/{}", shock.target),
                payload_detjson,
                source: InputSource::Schedule,
            }])
        })
        .transpose()?
        .unwrap_or_default();
    Ok(InputSnapshot {
        tick_id,
        dt: Fixed64::from_i64(1),
        keys_pressed: 0,
        last_key_name: String::new(),
        pointer_x_i32: 0,
        pointer_y_i32: 0,
        ai_injections: Vec::new(),
        net_events,
        frame_source: if shock.is_some() {
            InputSource::Schedule
        } else {
            InputSource::Person
        },
        rng_seed: seed,
    })
}

fn apply_shock_to_evaluation_world(world: &mut NuriWorld, shock: &ShockSpec) -> PatchOp {
    let base = world
        .get_resource_fixed64(&shock.target)
        .unwrap_or(Fixed64::ZERO);
    let next = base.saturating_add(shock.delta);
    world.set_resource_fixed64(shock.target.clone(), next);
    PatchOp::SetResourceFixed64 {
        tag: shock.target.clone(),
        value: next,
    }
}

fn commit_atomic_frame(
    source: &str,
    route: &str,
    input: &InputSnapshot,
    patch: Patch,
    nuri: &mut DetNuri,
) -> Result<JsonValue, String> {
    let binding = eco_atomic_wire::execution_binding_for_raw_source(source, route, input);
    let binding_digest = canonical_execution_binding_hash(&binding);
    let envelope =
        LegacySinglePatchEnvelope::new_with_execution_binding(input.tick_id, patch, binding_digest);
    let input_record = envelope.input_record();
    let mut sink = VecSignalSink::default();
    let receipt = envelope.commit(nuri.world_mut(), &mut sink);
    let frame = serde_json::json!({
        "schema": "ddn.atomic_commit_frame.v0",
        "execution_binding": eco_atomic_wire::atomic_execution_binding_json(&binding),
        "input_snapshot": eco_atomic_wire::input_snapshot_json(input, Some(input.rng_seed)),
        "input": eco_atomic_wire::atomic_commit_input_json(&input_record),
        "receipt": eco_atomic_wire::atomic_commit_receipt_json(&receipt),
        "emissions": eco_atomic_wire::atomic_emission_payload_json(&sink)?,
    });
    if receipt.status != AtomicCommitStatus::Committed {
        let code = receipt
            .error
            .map(|error| error.code())
            .unwrap_or("E_ATOMIC_COMMIT_REJECTED");
        return Err(format!("E_ECO_ATOMIC_COMMIT {route} {code}"));
    }
    Ok(frame)
}

fn parse_shock(shock: Option<&ShockRaw>, ticks: u64) -> Result<Option<ShockSpec>, String> {
    let Some(shock) = shock else {
        return Ok(None);
    };
    let at_tick = shock
        .at_tick
        .ok_or_else(|| "E_ECO_RUNNER_SHOCK at_tick이 필요합니다".to_string())?;
    if at_tick == 0 || at_tick > ticks {
        return Err(format!(
            "E_ECO_RUNNER_SHOCK at_tick 범위 오류 at_tick={at_tick} ticks={ticks}"
        ));
    }
    let target = shock
        .target
        .as_ref()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "E_ECO_RUNNER_SHOCK target이 필요합니다".to_string())?
        .to_string();
    let delta = parse_fixed64_json("E_ECO_RUNNER_SHOCK delta", shock.delta.as_ref())?;
    let scope = parse_shock_scope(shock.scope.as_deref())?;
    Ok(Some(ShockSpec {
        kind: shock.kind.clone(),
        target,
        delta,
        at_tick,
        scope,
    }))
}

fn parse_shock_scope(scope: Option<&str>) -> Result<ShockScope, String> {
    let Some(scope) = scope else {
        return Ok(ShockScope::Both);
    };
    match scope.trim() {
        "" | "양쪽" | "both" | "Both" | "BOTH" => Ok(ShockScope::Both),
        "거시" | "macro" | "Macro" | "MACRO" => Ok(ShockScope::MacroOnly),
        "미시" | "micro" | "Micro" | "MICRO" => Ok(ShockScope::MicroOnly),
        other => Err(format!(
            "E_ECO_RUNNER_SHOCK scope 지원값이 아닙니다: {other}"
        )),
    }
}

fn parse_threshold(diagnostic: &DiagnosticSpec) -> Result<Fixed64, String> {
    parse_fixed64_json(
        "E_ECO_RUNNER_THRESHOLD",
        diagnostic
            .tolerance
            .as_ref()
            .or(diagnostic.threshold.as_ref()),
    )
}

fn parse_fixed64_json(prefix: &str, value: Option<&JsonValue>) -> Result<Fixed64, String> {
    let Some(value) = value else {
        return Ok(Fixed64::ZERO);
    };
    let text = match value {
        JsonValue::Number(number) => number.to_string(),
        JsonValue::String(text) => text.clone(),
        _ => return Err(format!("{prefix} 값은 숫자/문자열이어야 합니다")),
    };
    Fixed64::parse_decimal(text.trim())
        .ok_or_else(|| format!("{prefix} 실수 파싱 실패: {}", text.trim()))
}

fn resolve_reference(
    reference: &str,
    macro_state: &BTreeMap<String, Fixed64>,
    micro_state: &BTreeMap<String, Fixed64>,
) -> Result<Fixed64, String> {
    let trimmed = reference.trim();
    if let Some(literal) = Fixed64::parse_decimal(trimmed) {
        return Ok(literal);
    }
    let Some((scope, key)) = trimmed.split_once('.') else {
        return Err(format!(
            "E_ECO_RUNNER_REF {trimmed} 참조는 <거시|미시>.<키> 형식이어야 합니다"
        ));
    };
    let key = key.trim();
    if key.is_empty() {
        return Err(format!("E_ECO_RUNNER_REF {trimmed} 키가 비었습니다"));
    }
    let target = match scope.trim() {
        "거시" | "macro" | "Macro" | "MACRO" => macro_state,
        "미시" | "micro" | "Micro" | "MICRO" => micro_state,
        _ => {
            return Err(format!(
                "E_ECO_RUNNER_REF {trimmed} scope는 거시/미시여야 합니다"
            ))
        }
    };
    target
        .get(key)
        .copied()
        .ok_or_else(|| format!("E_ECO_RUNNER_REF {trimmed} 키를 찾을 수 없습니다"))
}

fn collect_scope_keys(diagnostics: &[DiagnosticSpec], is_macro: bool) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for diagnostic in diagnostics {
        collect_key(&diagnostic.lhs, is_macro, &mut keys);
        collect_key(&diagnostic.rhs, is_macro, &mut keys);
    }
    keys
}

fn collect_key(reference: &str, is_macro: bool, keys: &mut BTreeSet<String>) {
    let Some((scope, key)) = reference.trim().split_once('.') else {
        return;
    };
    let matches = match scope.trim() {
        "거시" | "macro" | "Macro" | "MACRO" => is_macro,
        "미시" | "micro" | "Micro" | "MICRO" => !is_macro,
        _ => false,
    };
    if matches && !key.trim().is_empty() {
        keys.insert(key.trim().to_string());
    }
}

fn infer_error_code(diagnostic: &DiagnosticSpec) -> &'static str {
    if diagnostic.name.to_ascii_uppercase().contains("SFC")
        || ((diagnostic.lhs.contains("총수입") && diagnostic.rhs.contains("총지출"))
            || (diagnostic.lhs.contains("총지출") && diagnostic.rhs.contains("총수입")))
    {
        "E_SFC_IDENTITY_VIOLATION"
    } else {
        "E_ECO_DIVERGENCE_DETECTED"
    }
}

fn resolve_network_income(fixed: &BTreeMap<String, Fixed64>) -> Result<Fixed64, String> {
    if let Some(value) = fixed.get("총수입") {
        return Ok(*value);
    }
    let wage = fixed
        .get("임금")
        .copied()
        .ok_or_else(|| "E_ECO_NETWORK_FLOW 총수입 계산 키 누락(임금)".to_string())?;
    let transfer = fixed
        .get("이전소득")
        .copied()
        .ok_or_else(|| "E_ECO_NETWORK_FLOW 총수입 계산 키 누락(이전소득)".to_string())?;
    Ok(wage.saturating_add(transfer))
}

fn resolve_network_spending(fixed: &BTreeMap<String, Fixed64>) -> Result<Fixed64, String> {
    if let Some(value) = fixed.get("총지출") {
        return Ok(*value);
    }
    let consume = fixed
        .get("소비")
        .copied()
        .ok_or_else(|| "E_ECO_NETWORK_FLOW 총지출 계산 키 누락(소비)".to_string())?;
    let tax = fixed
        .get("세금")
        .copied()
        .ok_or_else(|| "E_ECO_NETWORK_FLOW 총지출 계산 키 누락(세금)".to_string())?;
    Ok(consume.saturating_add(tax))
}

fn extract_wealth(values: &BTreeMap<String, ResourceValue>) -> Option<Vec<Fixed64>> {
    let ResourceValue::List(items) = values.get("부목록")? else {
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            ResourceValue::Fixed64(value) => out.push(*value),
            ResourceValue::Unit(unit) if unit.is_dimensionless() => out.push(unit.value),
            _ => return None,
        }
    }
    Some(out)
}

fn fixed64_abs(value: Fixed64) -> Fixed64 {
    let raw = value.raw_i64();
    Fixed64::from_raw_i64(if raw == i64::MIN { i64::MAX } else { raw.abs() })
}

fn format_fixed64(value: Fixed64) -> String {
    let raw = value.raw_i64();
    if raw == 0 {
        return "0".to_string();
    }
    let negative = raw < 0;
    let absolute = if raw == i64::MIN {
        (i64::MAX as i128) + 1
    } else {
        raw.abs() as i128
    };
    let integer = absolute >> 32;
    let mut fraction = absolute & ((1_i128 << 32) - 1);
    let mut out = integer.to_string();
    if fraction != 0 {
        let mut digits = String::new();
        for _ in 0..10 {
            fraction *= 10;
            let digit = (fraction >> 32) as u8;
            fraction &= (1_i128 << 32) - 1;
            digits.push((b'0' + digit) as char);
        }
        while digits.ends_with('0') {
            digits.pop();
        }
        if !digits.is_empty() {
            out.push('.');
            out.push_str(&digits);
        }
    }
    if negative {
        out.insert(0, '-');
    }
    out
}

fn eco_mean(values: &[Fixed64]) -> Fixed64 {
    if values.is_empty() {
        return Fixed64::ZERO;
    }
    values
        .iter()
        .copied()
        .fold(Fixed64::ZERO, Fixed64::saturating_add)
        .try_div(Fixed64::from_i64(values.len() as i64))
        .unwrap_or(Fixed64::ZERO)
}

fn eco_max(values: &[Fixed64]) -> Fixed64 {
    values.iter().copied().max().unwrap_or(Fixed64::ZERO)
}

fn eco_gini(values: &[Fixed64]) -> Fixed64 {
    if values.is_empty() {
        return Fixed64::ZERO;
    }
    let mut total = Fixed64::ZERO;
    for value in values {
        if value.raw_i64() < 0 {
            return Fixed64::ZERO;
        }
        total = total.saturating_add(*value);
    }
    if total.raw_i64() == 0 {
        return Fixed64::ZERO;
    }
    let mut pair_sum = Fixed64::ZERO;
    for i in 0..values.len() {
        for j in (i + 1)..values.len() {
            pair_sum = pair_sum.saturating_add(fixed64_abs(values[i].saturating_sub(values[j])));
        }
    }
    pair_sum
        .try_div(Fixed64::from_i64(values.len() as i64).saturating_mul(total))
        .unwrap_or(Fixed64::ZERO)
}

fn eco_quantile_linear(values: &[Fixed64], p: Fixed64) -> Fixed64 {
    if values.is_empty() {
        return Fixed64::ZERO;
    }
    if values.len() == 1 {
        return values[0];
    }
    let mut sorted = values.to_vec();
    sorted.sort();
    let position = p.saturating_mul(Fixed64::from_i64((sorted.len() - 1) as i64));
    let low = Fixed64::from_i64(position.int_part());
    let high = if position.frac_part() == 0 {
        low
    } else {
        low.saturating_add(Fixed64::from_i64(1))
    };
    let low_index = low.int_part().max(0) as usize;
    let high_index = high.int_part().max(0) as usize;
    if low_index >= sorted.len() {
        return *sorted.last().unwrap_or(&Fixed64::ZERO);
    }
    if high_index >= sorted.len() || low_index == high_index {
        return sorted[low_index];
    }
    let fraction = position.saturating_sub(low);
    sorted[low_index].saturating_add(
        sorted[high_index]
            .saturating_sub(sorted[low_index])
            .saturating_mul(fraction),
    )
}

fn read_text(path: &Path, code: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{code} {} {error}", path.display()))
}

fn prepare_eco_execution_source(source: &str) -> String {
    source
        .split_inclusive('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("#진단(")
                || trimmed.starts_with("보개_그림판_목록 <-")
                || trimmed.starts_with("보개로 그려.")
            {
                if line.ends_with('\n') {
                    "\n"
                } else {
                    ""
                }
            } else {
                line
            }
        })
        .collect()
}

fn resolve_model_path(base: &Path, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn resolve_macro_report_path(
    input: &Path,
    report_path: Option<&str>,
    out: Option<&Path>,
) -> PathBuf {
    if let Some(out) = out {
        return out.to_path_buf();
    }
    if let Some(report_path) = report_path {
        let path = Path::new(report_path);
        return if path.is_absolute() {
            path.to_path_buf()
        } else {
            input.parent().unwrap_or_else(|| Path::new(".")).join(path)
        };
    }
    build_dir()
        .join("eco")
        .join("macro_micro_runner.report.detjson")
}

fn write_report(
    path: &Path,
    report: JsonValue,
    dir_code: &str,
    json_code: &str,
    write_code: &str,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("{dir_code} {} {error}", parent.display()))?;
    }
    let text = serde_json::to_string(&report).map_err(|error| format!("{json_code} {error}"))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|error| format!("{write_code} {} {error}", path.display()))
}

fn build_dir() -> PathBuf {
    std::env::var_os("DDN_BUILD_ROOT")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| std::env::temp_dir().join("ddonilang"))
}
