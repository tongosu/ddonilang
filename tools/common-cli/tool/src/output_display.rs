//! A3-P1: presentation only. Never stored in world resources or canonical tapes.
use ddonirang_lang::runtime::Value;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ddonirang_core::saved_rational::NormalizedRationalValueV1;
use num_rational::BigRational;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OutputDisplay {
    pub madi: u64,
    pub line_no: i64,
    pub text: String,
}

/// Captured only while a typed output is being produced. It is not a wire
/// type and cannot be reconstructed from the formatted text of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CapturedExactNumber {
    Scalar(Arc<NormalizedRationalValueV1>),
    Quantity(ddonirang_core::exact_unit::ExactUnitValue),
    Approximate(ddonirang_core::binary64::Binary64Value),
    Composite(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CapturedOutput {
    pub(crate) structured: OutputDisplay,
    pub(crate) rational: Option<CapturedExactNumber>,
}

impl CapturedOutput {
    pub(crate) fn from_value(madi: u64, line_no: i64, text: String, value: &Value, human_composite: Option<String>) -> Self {
        let rational = match value {
            Value::Rational(value) => Some(CapturedExactNumber::Scalar(Arc::clone(value))),
            Value::ExactUnit(value) => Some(CapturedExactNumber::Quantity(value.clone())),
            Value::Binary64(value) => Some(CapturedExactNumber::Approximate(*value)),
            _ => human_composite.map(CapturedExactNumber::Composite),
        };
        Self { structured: OutputDisplay { madi, line_no, text }, rational }
    }
}

pub(crate) fn promise_alert(event: &ddonirang_core::signals::DiagEvent) -> Option<&str> {
    if matches!(event.rule_id.as_str(), "L0-CONTRACT-01" | "W_DISCARDED_FAILURE" | "W_FORMULA_UNFACTORED" | "W_NEGATIVE_REMAINDER")
        && event.mode.as_deref() == Some("알림")
    {
        event.message.as_deref()
    } else {
        None
    }
}

pub(crate) fn human_approximate(value: &ddonirang_core::binary64::Binary64Value) -> String {
    let number = value.number_text();
    let human = number.strip_suffix(".0").unwrap_or(&number);
    match value.canonical_unit() {
        Some(unit) => format!("≈{human}@{}", ddonirang_core::units::unit_for_display(&unit)),
        None => format!("≈{human}"),
    }
}

pub(crate) fn human_quantity(value: &ddonirang_core::exact_unit::ExactUnitValue) -> String {
    let number = ddonirang_numeric::rational_display::human_text_with_intent(
        value.magnitude(), value.saved_magnitude().display_intent());
    let unit = value.human_unit();
    if number.contains('/') { format!("({number})@{unit}") } else { format!("{number}@{unit}") }
}

pub(crate) fn record_rational_overrides(
    rows: &mut BTreeMap<(u64, i64), String>,
    display_outputs: &[OutputDisplay],
    rational_outputs: &[Option<CapturedExactNumber>],
    include_approximate: bool,
    present: impl Fn(&BigRational) -> Option<String>,
) {
    for (row, value) in display_outputs.iter().zip(rational_outputs) {
        let key = (row.madi, row.line_no);
        let presentation = match value {
            Some(CapturedExactNumber::Scalar(value)) if include_approximate => Some(
                ddonirang_numeric::rational_display::human_text_with_intent(value.ratio(), value.display_intent())),
            Some(CapturedExactNumber::Scalar(value)) => present(value.ratio()),
            Some(CapturedExactNumber::Quantity(value)) if include_approximate => Some(human_quantity(value)),
            Some(CapturedExactNumber::Quantity(value)) => present(value.magnitude())
                .map(|number| format!("{number}@{}", value.canonical_unit())),
            Some(CapturedExactNumber::Approximate(value)) if include_approximate =>
                Some(human_approximate(value)),
            Some(CapturedExactNumber::Composite(text)) if include_approximate => Some(text.clone()),
            Some(CapturedExactNumber::Approximate(_) | CapturedExactNumber::Composite(_)) | None => None,
        };
        match presentation {
            Some(text) => { rows.insert(key, text); }
            None => { rows.remove(&key); }
        }
    }
}

pub(crate) fn retain_rational_overrides(
    rows: &mut BTreeMap<(u64, i64), String>,
    retained: &[OutputDisplay],
) {
    if rows.is_empty() { return; }
    let current: BTreeSet<_> = retained.iter().map(|row| (row.madi, row.line_no)).collect();
    rows.retain(|key, _| current.contains(key));
}

pub(crate) fn rational_overrides_by_line(
    rows: &BTreeMap<(u64, i64), String>,
    retained: &[OutputDisplay],
) -> BTreeMap<i64, String> {
    let mut overrides = BTreeMap::new();
    for row in retained {
        if let Some(text) = rows.get(&(row.madi, row.line_no)) {
            overrides.insert(row.line_no, text.clone());
        } else {
            overrides.remove(&row.line_no);
        }
    }
    overrides
}

pub fn text(value: &Value) -> String {
    // Recursively formats typed numbers even in solver results/record packs.
    // Text, exact rationals and integers keep their original representation.
    crate::ddn_runtime::value_to_display_text(value)
}

fn exact_log_integer(value: &serde_json::Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        // World Value JSON renders Fixed64 log indices as integral floats.
        // Only exact safe integers are accepted; never round an index.
        let number = value.as_f64()?;
        (number.is_finite() && number.fract() == 0.0
            && number.abs() <= 9_007_199_254_740_991.0).then_some(number as i64)
    })
}

fn positions(resources: &serde_json::Value) -> BTreeSet<(u64, i64)> {
    resources.pointer("/value_json/output_log").and_then(|v| v.as_array())
        .into_iter().flatten().filter_map(|row| {
            exact_log_integer(&row["tick"]).and_then(|n| u64::try_from(n).ok())
                .zip(exact_log_integer(&row["line_no"]))
        }).collect()
}

/// Place of one row exactly as `보여주기` stores it: an ordinary madi and line,
/// a kind and a text. Anything else is `None` and takes the general reader.
pub(crate) fn plain_log_row(row: &ddonirang_core::platform::ResourceValue) -> Option<(u64, i64)> {
    use ddonirang_core::platform::ResourceValue;
    let ResourceValue::Map(fields) = row else { return None; };
    let (mut madi, mut line, mut texts) = (None, None, 0);
    for field in fields.values() {
        let ResourceValue::String(name) = &field.key else { return None; };
        match (name.as_str(), &field.value) {
            ("tick" | "line_no", ResourceValue::Fixed64(number)) => {
                let raw = number.raw_i64();
                if raw < 0 || raw % ddonirang_core::Fixed64::ONE_RAW != 0 { return None; }
                let place = raw / ddonirang_core::Fixed64::ONE_RAW;
                if name == "tick" { madi = u64::try_from(place).ok(); } else { line = Some(place); }
            }
            ("kind" | "text", ResourceValue::String(_)) => texts += 1,
            _ => return None,
        }
    }
    if fields.len() != 4 || texts != 2 { return None; }
    madi.zip(line)
}

/// `retain_current` for a live world. Only the log decides what stays.
pub(crate) fn retain_current_in_world(
    outputs: &mut Vec<OutputDisplay>, world: &ddonirang_core::platform::NuriWorld,
) {
    use ddonirang_core::platform::ResourceValue;
    if outputs.is_empty() { return; }
    let Some((_, ResourceValue::List(rows))) =
        world.resource_value_iter().find(|(name, _)| *name == "output_log")
    else {
        return retain_current(outputs, &crate::runtime_surface::serialize_world_resources(world));
    };
    // The common append-only path needs no position vector. A reordered,
    // deleted or repeated row must still take the original last-wins path.
    let mut previous = None;
    if rows.len() == outputs.len() && rows.iter().zip(outputs.iter()).all(|(row, output)| {
        let position = (output.madi, output.line_no);
        let matches = plain_log_row(row) == Some(position)
            && previous.map_or(true, |old| old < position);
        previous = Some(position);
        matches
    }) {
        return;
    }
    let Some(places) = rows.iter().map(plain_log_row).collect::<Option<BTreeSet<_>>>() else {
        return retain_current(outputs, &crate::runtime_surface::serialize_world_resources(world));
    };
    retain_places(outputs, &places);
}

// A3-P1: metadata follows retained world rows, including explicit log clearing.
// A candidate can borrow the previous display allocation only when
// retaining the world log would leave the old rows in exactly this order.
pub(crate) fn can_append_display(
    previous: &[OutputDisplay], added: &[OutputDisplay], resources: &serde_json::Value,
) -> bool {
    if previous.is_empty() { return false; }
    let current = positions(resources);
    previous.iter().chain(added)
        .map(|row| (row.madi, row.line_no)).eq(current.iter().copied())
}

pub fn retain_current(outputs: &mut Vec<OutputDisplay>, resources: &serde_json::Value) {
    if !outputs.is_empty() { retain_places(outputs, &positions(resources)); }
}

fn retain_places(outputs: &mut Vec<OutputDisplay>, current: &BTreeSet<(u64, i64)>) {
    // The order and multiplicity must already match the canonical set.
    // A duplicate, a deleted row or a reorder still needs the old last-wins path.
    if outputs.iter().map(|row| (row.madi, row.line_no)).eq(current.iter().copied()) {
        return;
    }
    let retained: BTreeMap<_, _> = std::mem::take(outputs).into_iter()
        .filter(|row| current.contains(&(row.madi, row.line_no)))
        .map(|row| ((row.madi, row.line_no), row)).collect();
    *outputs = retained.into_values().collect();
}

pub fn restore(payload: &serde_json::Value) -> Result<Vec<OutputDisplay>, String> {
    let Some(display) = payload.get("output_display") else { return Ok(Vec::new()); };
    if display["schema"] != "ddn.output-display.v1"
        || display["rounding"] != "roundTiesToEven"
        || display["fraction_digits"] != 6
        || display["world_hash_participation"] != false
        || display["world_state_hash"] != payload["state_hash"] {
        return Err("E_OUTPUT_DISPLAY_SNAPSHOT: 수 표시 정보의 판 또는 세계 결속이 다릅니다.".into());
    }
    let rows: Vec<OutputDisplay> = serde_json::from_value(display["rows"].clone())
        .map_err(|_| "E_OUTPUT_DISPLAY_SNAPSHOT: 수 표시 줄 정보가 올바르지 않습니다.".to_string())?;
    let resources = payload.get("resources").or_else(|| payload.pointer("/state/resources"))
        .ok_or_else(|| "E_OUTPUT_DISPLAY_SNAPSHOT: 출력 자원이 없습니다.".to_string())?;
    let current = positions(resources);
    let mut seen = BTreeSet::new();
    for row in &rows {
        let key = (row.madi, row.line_no);
        if !current.contains(&key) || !seen.insert(key) {
            return Err("E_OUTPUT_DISPLAY_SNAPSHOT: 표시 줄이 현재 출력과 대응하지 않습니다.".into());
        }
    }
    Ok(rows)
}

const HISTORY_SCHEMA: &str = "ddn.saved-output-presentation.v1";
const HISTORY_FIELD: &str = "saved_output_presentation";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedPresentationRow {
    structured: OutputDisplay,
    world_row_sha256: String,
    human: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedPresentation {
    schema: String,
    state_hash: String,
    rows: Vec<SavedPresentationRow>,
    sha256: String,
}

fn invalid_history() -> String {
    "E_OUTPUT_DISPLAY_SNAPSHOT: 저장한 출력 표시 이력의 판·위치·값 또는 해시가 다릅니다.".into()
}

impl SavedPresentation {
    fn content_hash(&self) -> Result<String, String> {
        let mut bytes = b"ddn.saved-output-presentation.v1\0".to_vec();
        bytes.extend(serde_json::to_vec(&(&self.schema, &self.state_hash, &self.rows))
            .map_err(|_| invalid_history())?);
        Ok(crate::runtime_surface::sha256_hex(&bytes))
    }
}

fn world_row_hashes(payload: &serde_json::Value) -> Result<BTreeMap<(u64, i64), String>, String> {
    let resources = payload.get("resources").or_else(|| payload.pointer("/state/resources"))
        .ok_or_else(invalid_history)?;
    let mut result = BTreeMap::new();
    for row in resources.pointer("/value_json/output_log").and_then(|log| log.as_array()).into_iter().flatten() {
        let madi = exact_log_integer(&row["tick"]).and_then(|n| u64::try_from(n).ok())
            .ok_or_else(invalid_history)?;
        let line = exact_log_integer(&row["line_no"]).ok_or_else(invalid_history)?;
        let text = row["text"].as_str().ok_or_else(invalid_history)?;
        let mut bytes = b"ddn.saved-output-world-row.v1\0".to_vec();
        bytes.extend(madi.to_le_bytes());
        bytes.extend(line.to_le_bytes());
        bytes.extend(text.as_bytes());
        if result.insert((madi, line), crate::runtime_surface::sha256_hex(&bytes)).is_some() {
            return Err(invalid_history());
        }
    }
    Ok(result)
}

/// Private checkpoint sidecar. Each retained structured row has an explicit
/// entry, including rows whose human presentation needs no override.
pub(crate) fn attach_saved_history(
    payload: &mut serde_json::Value,
    human: &BTreeMap<(u64, i64), String>,
) -> Result<(), String> {
    let structured = restore(payload)?;
    let positions: BTreeSet<_> = structured.iter().map(|row| (row.madi, row.line_no)).collect();
    if human.keys().any(|key| !positions.contains(key)) {
        return Err(invalid_history());
    }
    let world_rows = world_row_hashes(payload)?;
    if positions.len() != world_rows.len()
        || structured.windows(2).any(|pair| (pair[0].madi, pair[0].line_no) >= (pair[1].madi, pair[1].line_no)) {
        return Err(invalid_history());
    }
    let mut rows = Vec::with_capacity(structured.len());
    for structured in structured {
        let key = (structured.madi, structured.line_no);
        rows.push(SavedPresentationRow {
            world_row_sha256: world_rows.get(&key).ok_or_else(invalid_history)?.clone(),
            human: human.get(&key).cloned(),
            structured,
        });
    }
    let mut record = SavedPresentation {
        schema: HISTORY_SCHEMA.into(),
        state_hash: payload["state_hash"].as_str().ok_or_else(invalid_history)?.into(),
        rows,
        sha256: String::new(),
    };
    record.sha256 = record.content_hash()?;
    payload["saved_output_presentation_schema"] = HISTORY_SCHEMA.into();
    payload[HISTORY_FIELD] = serde_json::to_value(record).map_err(|_| invalid_history())?;
    Ok(())
}

pub(crate) fn restore_saved_history(
    payload: &serde_json::Value,
    structured: &[OutputDisplay],
) -> Result<BTreeMap<(u64, i64), String>, String> {
    let record = match (payload.get("saved_output_presentation_schema"), payload.get(HISTORY_FIELD)) {
        (None, None) => return Ok(BTreeMap::new()), // historical snapshot
        (Some(schema), Some(record)) if schema == HISTORY_SCHEMA => record,
        _ => return Err(invalid_history()),
    };
    let record: SavedPresentation = serde_json::from_value(record.clone()).map_err(|_| invalid_history())?;
    if record.schema != HISTORY_SCHEMA
        || payload["state_hash"] != record.state_hash
        || record.sha256 != record.content_hash()?
        || !record.rows.iter().map(|row| &row.structured).eq(structured.iter()) {
        return Err(invalid_history());
    }
    let world_rows = world_row_hashes(payload)?;
    if record.rows.len() != world_rows.len()
        || structured.windows(2).any(|pair| (pair[0].madi, pair[0].line_no) >= (pair[1].madi, pair[1].line_no))
        || record.rows.iter().any(|row| {
            world_rows.get(&(row.structured.madi, row.structured.line_no)) != Some(&row.world_row_sha256)
        }) {
        return Err(invalid_history());
    }
    Ok(record.rows.into_iter().filter_map(|row| {
        row.human.map(|human| ((row.structured.madi, row.structured.line_no), human))
    }).collect())
}

pub(crate) fn human_history_json(
    state_hash: &str,
    rows: &[OutputDisplay],
    human: &BTreeMap<(u64, i64), String>,
) -> serde_json::Value {
    if human.is_empty() {
        return serde_json::Value::Null;
    }
    let rows: Vec<_> = rows.iter().filter_map(|row| human.get(&(row.madi, row.line_no))
        .map(|text| OutputDisplay { madi: row.madi, line_no: row.line_no, text: text.clone() }))
        .collect();
    serde_json::json!({
        "schema": "ddn.human-output-display.v1", "state_hash": state_hash, "rows": rows,
    })
}

pub fn attach(payload: &mut serde_json::Value, outputs: &[OutputDisplay]) {
    if outputs.is_empty() { return; }
    // A3-P1: a long output log must not do a history scan for every row.
    // Later writes to the same logical line win, matching the world log.
    let by_position: BTreeMap<_, _> = outputs.iter()
        .map(|row| ((row.madi, row.line_no), row.text.as_str())).collect();
    let by_line: BTreeMap<_, _> = outputs.iter()
        .map(|row| (row.line_no, row.text.as_str())).collect();
    let texts = if let Some(log) = payload.pointer("/resources/value_json/output_log").and_then(|v| v.as_array()) {
        log.iter().map(|row| {
            exact_log_integer(&row["tick"]).and_then(|n| u64::try_from(n).ok())
                .zip(exact_log_integer(&row["line_no"]))
                .and_then(|key| by_position.get(&key))
                .map(|text| (*text).to_string())
                .unwrap_or_else(|| row["text"].as_str().unwrap_or_default().to_string())
        }).collect::<Vec<_>>()
    } else if let Some(log) = payload["output_log_texts"].as_array() {
        log.iter().enumerate().map(|(index, row)| by_line.get(&(index as i64 + 1))
            .map(|text| (*text).to_string())
            .unwrap_or_else(|| row.as_str().unwrap_or_default().to_string())).collect()
    } else { Vec::new() };
    payload["output_display"] = serde_json::json!({
        "schema": "ddn.output-display.v1",
        "rounding": "roundTiesToEven",
        "fraction_digits": 6,
        "world_hash_participation": false,
        "world_state_hash": payload["state_hash"],
        "rows": outputs,
        "texts": texts,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ddonirang_core::Fixed64;

    #[test]
    fn a3_p1_snapshot_display_binding_and_retention() {
        let mut payload = serde_json::json!({"state_hash":"fixed-world", "resources":{"value_json":{"output_log":[
            {"tick":2.0,"line_no":8.0,"text":"raw"}
        ]}}});
        let mut rows = vec![OutputDisplay{madi:2,line_no:8,text:"19.02".into()},
            OutputDisplay{madi:1,line_no:1,text:"old".into()}];
        retain_current(&mut rows, &payload["resources"]);
        assert_eq!(rows.len(),1);
        attach(&mut payload,&rows);
        assert_eq!(restore(&payload).unwrap(),rows);
        payload["state_hash"] = serde_json::json!("different-world");
        assert!(restore(&payload).unwrap_err().contains("E_OUTPUT_DISPLAY_SNAPSHOT"));
        retain_current(&mut rows,&serde_json::json!({"value_json":{"output_log":[]}}));
        assert!(rows.is_empty());
        assert!(restore(&serde_json::json!({"state_hash":"old snapshot"})).unwrap().is_empty());
    }

    #[test]
    fn append_display_keeps_the_committed_prefix_and_rejects_reordered_rows() {
        let old = OutputDisplay { madi: 0, line_no: 1, text: "앞".into() };
        let new = OutputDisplay { madi: 1, line_no: 2, text: "뒤".into() };
        let resources = serde_json::json!({"value_json":{"output_log":[
            {"tick":0,"line_no":1},{"tick":1,"line_no":2}
        ]}});
        assert!(can_append_display(std::slice::from_ref(&old), std::slice::from_ref(&new), &resources));
        assert!(!can_append_display(std::slice::from_ref(&new), std::slice::from_ref(&old), &resources));
        assert!(!can_append_display(std::slice::from_ref(&old), &[], &resources));
        let mut rows = Vec::with_capacity(8);
        rows.extend([old.clone(), new.clone()]);
        let ptr = rows.as_ptr();
        retain_current(&mut rows, &resources);
        assert_eq!(rows.as_ptr(), ptr);
        assert_eq!(rows.capacity(), 8);
        let mut replacement = old;
        replacement.text = "새 앞".into();
        rows.push(replacement.clone());
        retain_current(&mut rows, &resources);
        assert_eq!(rows, [replacement, new]);
    }

    #[test]
    fn saved_output_history_binds_every_retained_row_and_rejects_damage() {
        let mut payload = serde_json::json!({"state_hash":"world", "resources":{"value_json":{"output_log":[
            {"tick":0.0,"line_no":1.0,"text":"차림[1/2, 1/2]"},
            {"tick":1.0,"line_no":2.0,"text":"9"}
        ]}}});
        let rows = vec![OutputDisplay {madi:0,line_no:1,text:"차림[1/2, 1/2]".into()},
            OutputDisplay {madi:1,line_no:2,text:"9".into()}];
        let human = BTreeMap::from([((0,1),"차림[0.5, 1/2]".into())]);
        attach(&mut payload, &rows);
        assert!(restore_saved_history(&payload,&rows).unwrap().is_empty());
        let original_state = payload["resources"].clone();
        attach_saved_history(&mut payload, &human).unwrap();
        assert_eq!(restore_saved_history(&payload,&rows).unwrap(),human);
        assert_eq!(payload["resources"],original_state);
        assert_eq!(payload[HISTORY_FIELD]["rows"][1]["human"],serde_json::Value::Null);
        let mut missing = payload.clone();
        missing.as_object_mut().unwrap().remove(HISTORY_FIELD);
        assert!(restore_saved_history(&missing,&rows).is_err());
        let mut missing_marker = payload.clone();
        missing_marker.as_object_mut().unwrap().remove("saved_output_presentation_schema");
        assert!(restore_saved_history(&missing_marker,&rows).is_err());
        for kind in ["missing row","extra row","swapped","wrong value","wrong schema","wrong state"] {
            let mut record: SavedPresentation = serde_json::from_value(payload[HISTORY_FIELD].clone()).unwrap();
            match kind {
                "missing row" => {record.rows.pop();},
                "extra row" => record.rows.push(record.rows[0].clone()),
                "swapped" => record.rows.swap(0,1),
                "wrong value" => record.rows[0].world_row_sha256="0".repeat(64),
                "wrong schema" => record.schema="unknown".into(),
                "wrong state" => record.state_hash="another".into(),
                _ => unreachable!(),
            }
            record.sha256=record.content_hash().unwrap();
            let mut corrupt = payload.clone();
            corrupt[HISTORY_FIELD]=serde_json::to_value(record).unwrap();
            assert!(restore_saved_history(&corrupt,&rows).is_err(),"{kind}");
        }
        let mut changed = payload.clone();
        changed["resources"]["value_json"]["output_log"][0]["text"]="other".into();
        assert!(restore_saved_history(&changed,&rows).is_err());
        assert!(restore_saved_history(&payload,&rows[1..]).is_err());
        let mut empty = serde_json::json!({"state_hash":"empty","resources":{"value_json":{}}});
        attach_saved_history(&mut empty,&BTreeMap::new()).unwrap();
        assert_eq!(empty[HISTORY_FIELD]["rows"],serde_json::json!([]));
        assert!(restore_saved_history(&empty,&[]).unwrap().is_empty());
    }

    #[test]
    fn a_live_world_keeps_the_same_rows_as_its_json() {
        use ddonirang_core::platform::{NuriWorld, ResourceMapEntry, ResourceValue};
        let text = |value: &str| ResourceValue::String(value.into());
        let row = |tick: Fixed64, line: i64, extra: bool| {
            let mut fields = vec![("tick", ResourceValue::Fixed64(tick)),
                ("line_no", ResourceValue::Fixed64(Fixed64::from_i64(line))), ("kind", text("output")), ("text", text("값"))];
            if extra { fields.push(("more", text("x"))); }
            ResourceValue::Map(fields.into_iter()
                .map(|(key, value)| (key.to_string(), ResourceMapEntry { key: text(key), value })).collect())
        };
        let at = Fixed64::from_i64;
        let half = Fixed64::from_raw_i64(Fixed64::ONE_RAW + Fixed64::ONE_RAW / 2);
        let shown = |madi, line_no| OutputDisplay { madi, line_no, text: format!("{madi}:{line_no}") };
        let logs = [
            Some(vec![]), None,
            Some(vec![row(at(0), 1, false), row(at(1), 2, false), row(at(2), 3, false)]),
            Some(vec![row(at(0), 1, false), row(at(2), 3, false)]),
            Some(vec![row(at(2), 3, false), row(at(0), 1, false), row(at(0), 1, false)]),
            Some(vec![row(at(0), 1, true), row(at(1), 2, false)]),
            Some(vec![row(half, 1, false), row(at(1), 2, false), row(at(-1), 3, false)]),
            Some(vec![text("not a row"), row(at(1), 2, false)]),
        ];
        for log in logs {
            let mut world = NuriWorld::new();
            world.set_resource_value("다른 값".into(), text("기록이 아니다"));
            if let Some(rows) = log.clone() { world.set_resource_value("output_log".into(), ResourceValue::List(rows)); }
            for start in [vec![shown(0, 1), shown(1, 2), shown(2, 3)], vec![shown(1, 2), shown(0, 1), shown(1, 2)], vec![]] {
                let (mut live, mut json) = (start.clone(), start);
                retain_current_in_world(&mut live, &world);
                retain_current(&mut json, &crate::runtime_surface::serialize_world_resources(&world));
                assert_eq!(live, json, "{log:?}");
            }
        }
    }

    #[test]
    fn a3_p1_integral_world_log_indices_and_sparse_lines() {
        let mut payload = serde_json::json!({"resources":{"value_json":{"output_log":[
            {"tick":2.0,"line_no":8.0,"text":"raw"},
            {"tick":2.5,"line_no":9.0,"text":"do not guess"}
        ]}}});
        attach(&mut payload, &[OutputDisplay {madi:2,line_no:8,text:"19.02".into()}]);
        assert_eq!(payload["output_display"]["texts"],serde_json::json!(["19.02","do not guess"]));
        assert_eq!(payload["resources"]["value_json"]["output_log"][0]["text"],"raw");
    }

    #[test]
    fn shared_human_numbers_keep_intent_and_structured_units_stay_canonical() {
        use ddonirang_core::{binary64::Binary64Value, exact_unit::ExactUnitValue,
            saved_rational::ExactDisplayIntent, units::{Unit, UnitDim}};
        let half = BigRational::new(1.into(), 2.into());
        let decimal = NormalizedRationalValueV1::from_ratio_with_intent(
            half.clone(), ExactDisplayIntent::Decimal);
        let fraction = ExactUnitValue::from_unit_with_intent(
            &half, Unit::Meter.spec(), ExactDisplayIntent::Fraction).unwrap();
        let quantity = |n: i32, unit: Unit| ExactUnitValue::from_unit(
            &BigRational::from_integer(n.into()), unit.spec()).unwrap();
        let product = quantity(3, Unit::Meter).mul(&quantity(2, Unit::Second)).unwrap();
        let approximate = Binary64Value::from_exact(&half, UnitDim::NONE).unwrap();
        let values = [
            Some(CapturedExactNumber::Scalar(decimal)),
            Some(CapturedExactNumber::Quantity(fraction)),
            Some(CapturedExactNumber::Quantity(product)),
            Some(CapturedExactNumber::Approximate(approximate)),
            None,
        ];
        let rows: Vec<_> = ["1/2", "1/2@m", "6@m*s", "0.5", "1/2"].iter().enumerate()
            .map(|(i, text)| OutputDisplay { madi: 2, line_no: i as i64 + 1, text: (*text).into() })
            .collect();
        let mut human = BTreeMap::new();
        record_rational_overrides(&mut human, &rows, &values, true, |_| None);
        assert_eq!(human[&(2, 1)], "0.5");
        assert_eq!(human[&(2, 2)], "(1/2)@m");
        assert_eq!(human[&(2, 3)], "6@(m*s)");
        assert_eq!(human[&(2, 4)], "≈0.5");
        assert!(!human.contains_key(&(2, 5)));
        let mut structured = BTreeMap::new();
        record_rational_overrides(&mut structured, &rows, &values, false,
            |ratio| ratio.is_integer().then(|| ratio.numer().to_string()));
        assert_eq!(structured[&(2, 3)], "6@m*s");
        assert_eq!(rows[0].text, "1/2");
        assert_eq!(human_history_json("state", &rows, &human)["state_hash"], "state");
    }

    #[test]
    fn a3_p1_rounds_typed_numbers_not_text_and_preserves_raw() {
        let value = Fixed64::from_i64(20)
            - Fixed64::parse_decimal_exact("9.8").unwrap()
              * Fixed64::parse_decimal_exact("0.1").unwrap();
        let raw = value.raw_i64();
        assert_eq!(text(&Value::Fixed64(value)), "19.02");
        assert_eq!(value.raw_i64(), raw);
        assert_eq!(text(&Value::String("19.019999999".into())), "19.019999999");
        assert_eq!(text(&Value::List(vec![Value::Fixed64(value), Value::String("19.019999999".into())])),
                   "차림[19.02, 19.019999999]");
        let pack = Value::Pack(BTreeMap::from([
            ("수".into(), Value::Fixed64(value)),
            ("원문".into(), Value::String("19.019999999".into())),
        ]));
        assert_eq!(text(&pack), "(수: 19.02, 원문: 19.019999999)");
        assert_eq!(crate::ddn_runtime::value_to_string(&pack),
            "(수: 19.019999999, 원문: 19.019999999)");
        for (raw, expected) in [(1i64 << 25, "0.007812"), (3i64 << 25, "0.023438"),
                                (-(3i64 << 25), "-0.023438"), (-1, "0")] {
            assert_eq!(text(&Value::Fixed64(Fixed64::from_raw_i64(raw))), expected);
        }
    }
}
