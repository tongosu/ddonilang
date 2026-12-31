use std::collections::HashSet;

use ddonirang_core::{base_unit_symbol_for_dim, unit_spec_from_symbol, Fixed64, UnitValue};
use ddonirang_lang::runtime::{
    BarSelection, PlaneElement, PlaneScene, ResultTableColumn, ResultTableColumnType,
};
use ddonirang_lang::stdlib::builtin_registry::표준보기_막대;
use ddonirang_lang::{Expr, ExprKind, Stmt, TopLevelItem, TypeRef};
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};
use serde_json::Value;

use super::xy::{exact_observation_unit, produce_joint_candidate, BranchContext, JointXyCandidate, ResolvedXyAxes};
use crate::numeric_constraint_plan::{direct_observation_pair, ObservationSource, TableColumnKind};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BarHeight {
    Present(Fixed64),
    Exact(BigRational),
    Missing(Option<String>),
}

impl BarHeight {
    fn magnitude(&self) -> Option<BigRational> {
        match self {
            Self::Present(value) => Some(BigRational::new(
                value.raw_i64().into(),
                Fixed64::ONE_RAW.into(),
            )),
            Self::Exact(value) => Some(value.clone()),
            Self::Missing(_) => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BarRow {
    pub(crate) category: String,
    pub(crate) display_event_index: u64,
    pub(crate) height: BarHeight,
}

pub(crate) fn resolve_columns<'a>(
    source: impl Into<ObservationSource<'a>>,
    category: &Expr,
    height: &Expr,
) -> Result<ResolvedXyAxes, String> {
    let (source, axes) = direct_observation_pair(source.into(), category, height, false)?;
    if !matches!(&axes[0].kind, TableColumnKind::Existing(TypeRef::Named(name))
        if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "글")
    {
        return Err("E_AUTHORED_BOGAE: 막대의 첫 열은 글 범주여야 합니다".into());
    }
    Ok(ResolvedXyAxes { source, axes })
}

pub(crate) struct BarCall {
    pub(crate) columns_index: usize,
    pub(crate) unit_index: usize,
    pub(crate) title_index: usize,
    columns: ResolvedXyAxes,
}

impl BarCall {
    pub(crate) fn bind(self, unit: String, title: String) -> Result<BarSelection, String> {
        let columns = self.columns.axes.map(|field| ResultTableColumn {
            declaration: field.declaration,
            observation: field.observation,
            name: field.name,
            source_ref: field.source_ref,
            kind: match field.kind {
                TableColumnKind::Existing(kind) => ResultTableColumnType::Existing(kind),
                TableColumnKind::Unit(dim) => ResultTableColumnType::Unit(dim),
            },
        });
        BarSelection::from_resolved_source(self.columns.source, columns, unit, title)
    }
}

pub(crate) fn resolve_call<'a>(
    source: impl Into<ObservationSource<'a>>,
    call: &Expr,
    shadowed: bool,
) -> Result<Option<BarCall>, String> {
    let ExprKind::Call { func, args } = &call.kind else {
        return Ok(None);
    };
    let source = source.into();
    let program = source.program();
    let masked = |name: &str| name == func || name == "표준보기";
    if func != 표준보기_막대
        || shadowed
        || program.items.iter().any(|TopLevelItem::SeedDef(seed)| {
            seed.callable_surface_names()
                .iter()
                .any(|name| masked(name))
        })
        || program.root_stmts.iter().any(|stmt| match stmt {
            Stmt::Definition { name, .. } => masked(name),
            Stmt::DeclBlock { items, .. } => items.iter().any(|item| masked(&item.name)),
            _ => false,
        })
    {
        return Ok(None);
    }
    let mut slots = [None; 3];
    for (index, arg) in args.iter().enumerate() {
        let slot = match arg.resolved_pin.as_deref() {
            Some("열들") => 0,
            Some("단위") => 1,
            Some("이름") => 2,
            _ => {
                return Err(
                    "E_CALL_PIN_UNKNOWN: 막대에는 열들·단위·이름 받는자리가 필요합니다".into(),
                )
            }
        };
        if slots[slot].replace(index).is_some() {
            return Err("E_CALL_PIN_DUPLICATE: 막대의 같은 받는자리가 겹칩니다".into());
        }
    }
    let [Some(columns_index), Some(unit_index), Some(title_index)] = slots else {
        return Err("E_CALL_ARGUMENT_COUNT: 막대에는 열들·단위·이름이 모두 필요합니다".into());
    };
    let pair = match &args[columns_index].expr.kind {
        ExprKind::CollectionConstructor { elements } => match elements.as_slice() {
            [category, height] => Some((category, height)),
            _ => None,
        },
        ExprKind::Call { func, args }
            if func == ddonirang_lang::stdlib::builtin_registry::차림
                && !program.items.iter().any(|TopLevelItem::SeedDef(seed)| {
                    seed.callable_surface_names()
                        .iter()
                        .any(|name| name == func)
                }) =>
        {
            match args.as_slice() {
                [category, height]
                    if category.josa.is_none()
                        && height.josa.is_none()
                        && category.resolved_pin.is_none()
                        && height.resolved_pin.is_none() =>
                {
                    Some((&category.expr, &height.expr))
                }
                _ => None,
            }
        }
        _ => None,
    };
    let (category, height) =
        pair.ok_or("E_AUTHORED_BOGAE: 막대의 열들에는 직접 관찰한 범주와 높이 두 열이 필요합니다")?;
    let columns = resolve_columns(source, category, height)?;
    Ok(Some(BarCall {
        columns_index,
        unit_index,
        title_index,
        columns,
    }))
}

// Registration uses the same checked constructor as runtime evaluation.
// Require the new direct authored form to fix the display inputs at registration;
// a deferred expression may still be evaluated in the ordinary runtime view.
pub(super) fn validate_registration(program: &ddonirang_lang::CanonProgram, view: &Expr) -> Result<(), String> {
    let admitted = resolve_call(program, view, false)?
        .ok_or("E_AUTHORED_BOGAE: 표준 막대의 실제 공급자를 해소할 수 없습니다")?;
    let ExprKind::Call { args, .. } = &view.kind else {
        return Err("E_AUTHORED_BOGAE: 실제 막대 호출이 필요합니다".into());
    };
    let text_pin = |index: usize, pin: &str| match &args[index].expr.kind {
        ExprKind::Literal(ddonirang_lang::Literal::String(text)) => Ok(text.clone()),
        _ => Err(format!("E_AUTHORED_BOGAE: 등록할 막대의 {pin} 받는자리에 명시한 글 값을 써 주세요")),
    };
    let unit = text_pin(admitted.unit_index, "단위")?;
    let title = text_pin(admitted.title_index, "이름")?;
    let selection = admitted.bind(unit, title)?;
    let target = unit_spec_from_symbol(selection.unit())
        .ok_or("E_BOGAE_BAR_UNIT_MISMATCH: 알 수 없는 축 단위")?;
    match &selection.columns()[1].kind {
        ResultTableColumnType::Unit(dim) if *dim == target.dim => Ok(()),
        ResultTableColumnType::Unit(_) => Err("E_BOGAE_BAR_UNIT_MISMATCH: 높이의 공급 단위와 표시 단위의 차원이 다릅니다".into()),
        ResultTableColumnType::Existing(TypeRef::Named(name)) if name == "없음" => Ok(()),
        _ => Err("E_BOGAE_BAR_UNIT_MISMATCH: 높이는 단위가 확인된 공개 관찰값이나 없음이어야 합니다".into()),
    }
}

/// Read only the rows of the actual shared emission. Heights are in the
/// requested display unit, while the observation trace keeps the base values.
#[cfg(test)]
fn produce_rows(
    columns: &ResolvedXyAxes,
    trace: &Value,
    run: &str,
    branch: Option<&BranchContext>,
    display_unit: &str,
) -> Result<Vec<BarRow>, String> {
    let joint = produce_joint_candidate(columns, trace, run, branch)?;
    project_rows(columns, &joint, display_unit)
}

fn project_rows(
    columns: &ResolvedXyAxes,
    joint: &JointXyCandidate,
    display_unit: &str,
) -> Result<Vec<BarRow>, String> {
    let Some(target) = unit_spec_from_symbol(display_unit) else {
        return Err(format!(
            "E_BOGAE_BAR_UNIT_MISMATCH: 알 수 없는 축 단위 {display_unit}"
        ));
    };
    if !joint.samples.is_empty() && joint.axis_columns[0]["dtype"] != "string" {
        return Err("E_AUTHORED_BOGAE: 범주 열의 실제 공급은 글이어야 합니다".into());
    }
    let supplied_unit = joint.axis_columns[1]["unit"].as_str().unwrap_or_default();
    let supplied_dim = match joint.axis_types[1] {
        TableColumnKind::Unit(dim) => Some(dim),
        TableColumnKind::Existing(_) => unit_spec_from_symbol(supplied_unit).map(|unit| unit.dim),
    };
    let mut categories = HashSet::with_capacity(joint.samples.len());
    let mut rows = Vec::with_capacity(joint.samples.len());
    for sample in &joint.samples {
        let [category, height] = &sample.cells;
        let event = sample.display_event_index;
        let key = category["value_canon"]
            .as_str()
            .filter(|_| category["status"] == "present")
            .ok_or("E_AUTHORED_BOGAE: 범주 열에는 실제 글 값이 필요합니다")?;
        if !categories.insert(key.to_owned()) {
            return Err(format!(
                "E_BOGAE_BAR_DUPLICATE_CATEGORY: 사건 {event}, {}",
                columns.axes[0].source_ref
            ));
        }
        let category = category["value_text"]
            .as_str()
            .ok_or("E_AUTHORED_BOGAE: 범주의 글 원형이 없습니다")?
            .to_owned();
        let quantity_error = |reason: &str| {
            format!(
                "E_BOGAE_BAR_UNIT_MISMATCH: {reason} (사건 {event}), {}",
                columns.axes[1].source_ref
            )
        };
        let height = match height["status"].as_str() {
            Some("missing") => BarHeight::Missing(Some(
                height["reason"]
                    .as_str()
                    .ok_or("E_AUTHORED_BOGAE: 결측 이유가 없습니다")?
                    .to_owned(),
            )),
            Some("present")
                if joint.axis_columns[1]["dtype"] == "none" && height["value_canon"] == "없음" =>
            {
                BarHeight::Missing(None)
            }
            Some("present") => {
                let dim = supplied_dim.ok_or_else(|| quantity_error("높이의 공급 단위를 확인할 수 없습니다"))?;
                if dim != target.dim {
                    return Err(quantity_error("높이의 공급 단위와 표시 단위의 차원이 다릅니다"));
                }
                let invalid_quantity = || quantity_error("높이의 정확값과 공급 단위가 일치하지 않습니다");
                let canonical = height["value_canon"].as_str().ok_or_else(invalid_quantity)?;
                let (number, suffix) = canonical.rsplit_once('@').ok_or_else(invalid_quantity)?;
                let base_unit = base_unit_symbol_for_dim(dim)
                    .map(str::to_owned)
                    .unwrap_or_else(|| dim.format());
                if suffix != supplied_unit || suffix != base_unit {
                    return Err(invalid_quantity());
                }
                match joint.axis_columns[1]["dtype"].as_str() {
                    Some("unit") => {
                        let value = Fixed64::parse_decimal_exact(number)
                            .filter(|value| value.canonical_decimal_text() == number)
                            .ok_or_else(invalid_quantity)?;
                        BarHeight::Present(
                            UnitValue { value, dim }
                                .to_unit(target)
                                .map_err(|_| invalid_quantity())?,
                        )
                    }
                    Some("exact_unit_v1") => BarHeight::Exact(
                        exact_observation_unit(canonical, dim)
                            .ok_or_else(invalid_quantity)?
                            .to_unit(target)
                            .map_err(|_| invalid_quantity())?,
                    ),
                    _ => return Err(invalid_quantity()),
                }
            }
            _ => {
                return Err(format!(
                    "E_AUTHORED_BOGAE: 사건 {event}의 높이 자료를 읽을 수 없습니다"
                ))
            }
        };
        rows.push(BarRow {
            category,
            display_event_index: event,
            height,
        });
    }
    Ok(rows)
}

pub(crate) fn project_scene(
    selection: &BarSelection,
    trace: &Value,
    run: &str,
    branch: Option<&BranchContext>,
) -> Result<(PlaneScene, JointXyCandidate), String> {
    let columns = ResolvedXyAxes {
        source: selection.source().into(),
        axes: selection.columns().clone().map(|column| {
            crate::numeric_constraint_plan::TableSelectionField {
                declaration: column.declaration,
                observation: column.observation,
                name: column.name,
                source_ref: column.source_ref,
                kind: match column.kind {
                    ResultTableColumnType::Existing(kind) => TableColumnKind::Existing(kind),
                    ResultTableColumnType::Unit(dim) => TableColumnKind::Unit(dim),
                },
            }
        }),
    };
    let joint = produce_joint_candidate(&columns, trace, run, branch)?;
    let rows = project_rows(&columns, &joint, selection.unit())?;
    Ok((
        render_rows(&rows, selection.unit(), selection.title()),
        joint,
    ))
}

fn render_rows(rows: &[BarRow], unit: &str, title: &str) -> PlaneScene {
    let zero = BigRational::zero();
    let (mut min, mut max) = (zero.clone(), zero.clone());
    let magnitudes: Vec<_> = rows.iter().map(|row| row.height.magnitude()).collect();
    for value in magnitudes.iter().flatten() {
        if value < &min {
            min.clone_from(value);
        }
        if value > &max {
            max.clone_from(value);
        }
    }
    let span = max - &min;
    let screen_scale = num_bigint::BigInt::from(Fixed64::ONE_RAW);
    let fraction = |value: &BigRational| {
        if span.is_zero() {
            return Fixed64::ZERO;
        }
        let raw = (((value - &min) / &span) * &screen_scale)
            .to_integer()
            .to_i64()
            .expect("bar coordinate is normalized between zero and one");
        Fixed64::from_raw_i64(raw)
    };
    let baseline = fraction(&zero);
    let stripe = Fixed64::from_ratio(1, 250);
    let rect = |x1, x2, y1, y2| PlaneElement::Polygon {
        vertices: vec![[x1, y1], [x2, y1], [x2, y2], [x1, y2]],
    };
    let note = |x, y, content| PlaneElement::Text {
        position: [x, y],
        content,
    };
    let mut elements = vec![note(
        Fixed64::ZERO,
        Fixed64::from_ratio(11, 10),
        format!("{title} [{unit}]"),
    )];
    if magnitudes.iter().any(Option::is_some) {
        elements.push(rect(
            Fixed64::ZERO,
            Fixed64::ONE,
            baseline - stripe,
            baseline + stripe,
        ));
    }
    let count = rows.len() as i64;
    for (index, row) in rows.iter().enumerate() {
        let center = Fixed64::from_ratio(2 * index as i64 + 1, 2 * count);
        let half_width = Fixed64::from_ratio(1, 3 * count);
        let label_height = magnitudes[index].as_ref().map_or(baseline, fraction);
        if label_height != baseline {
            elements.push(rect(
                center - half_width,
                center + half_width,
                baseline.min(label_height),
                baseline.max(label_height),
            ));
        }
        let value_label = match &row.height {
            BarHeight::Present(value) => format!("{}@{unit}", value.canonical_decimal_text()),
            BarHeight::Exact(value) => format!("{}@{unit}", ddonirang_numeric::rational_display::human_text(value)),
            BarHeight::Missing(_) => "없음".into(),
        };
        elements.push(note(
            center,
            label_height + Fixed64::from_ratio(1, 30),
            value_label,
        ));
        elements.push(note(
            center,
            Fixed64::from_ratio(-1, 10),
            row.category.clone(),
        ));
    }
    PlaneScene {
        measured_bounds: None,
        elements,
        horizontal: [Fixed64::from_ratio(-1, 10), Fixed64::from_ratio(11, 10)],
        vertical: [Fixed64::from_ratio(-1, 5), Fixed64::from_ratio(6, 5)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ddonirang_lang::ExprKind;
    use serde_json::json;

    const SOURCE: &str = r#"
채비 { 차례:바른수 := -1. }.
(매마디)마다 { 차례 <- 차례 + 1. }.
범주열 := 차림["양수", "음수", "실제 0", "결측"].
높이자료 := ("양수", 2@m, "음수", -2@m, "실제 0", 0@m) 짝맞춤.
(범주: 범주열[차례], 높이: ((높이자료, 범주열[차례]) 찾기)) 내보임.
"#;

    fn run_rows(source: &str, ticks: u32) -> (ResolvedXyAxes, Value) {
        let mut program = ddonirang_lang::parse_v25(source, "bar.ddn").unwrap();
        ddonirang_lang::canonicalize(&mut program).unwrap();
        let selection =
            ddonirang_lang::parse_v25("열선택 := 차림[관찰.범주, 관찰.높이].", "columns.ddn")
                .unwrap();
        let ddonirang_lang::Stmt::Definition { value, .. } = selection.root_stmts.last().unwrap()
        else {
            panic!("열 선택 선언이 필요합니다")
        };
        let ExprKind::CollectionConstructor { elements } = &value.kind else {
            panic!("열 선택 차림이 필요합니다")
        };
        let columns = resolve_columns(&program, &elements[0], &elements[1]).unwrap();
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            source,
            "bar.ddn",
            Some(ticks),
            Some("v1-core-v25"),
        )
        .unwrap();
        (columns, result["public_observation_trace"].clone())
    }

    #[test]
    fn bar_public_call_supplies_scene_and_sealed_observations() {
        let source = format!("{SOURCE}\n보기 := (열들=(관찰.범주, 관찰.높이) 차림, 단위=\"m\", 이름=\"높이 비교\") 표준보기.막대.");
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            &source,
            "bar.ddn",
            Some(3),
            Some("v1-core-v25"),
        )
        .unwrap();
        let view = &result["bogae_projection"]["candidates"][0]["artifact"]["view"];
        assert_eq!(view["kind"], "scene");
        let elements = view["elements"].as_array().unwrap();
        assert_eq!(
            elements
                .iter()
                .filter(|element| element["kind"] == "polygon")
                .count(),
            3
        );
        assert!(elements
            .iter()
            .any(|element| element["text"] == "0@m" || element["content"] == "0@m"));
        let table = &view["table_projection"];
        assert_eq!(
            table["projection_hash"],
            crate::deterministic_debug::public_observation_table_projection_hash(table)
        );
        assert_eq!(
            table["tables"][0]["rows"][0]["cells"][1]["value_canon"],
            "2@m"
        );
    }

    #[test]
    fn bar_exact_unit_preserves_sealed_height_when_display_unit_changes() {
        let source = r#"(범주: "실측", 높이: 0.125@m) 내보임.
보기 := (열들=(관찰.범주, 관찰.높이) 차림, 단위="cm", 이름="높이") 표준보기.막대."#;
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "bar-exact.ddn", Some(1), Some("v1-core-v25"),
        ).unwrap();
        let view = &result["bogae_projection"]["candidates"][0]["artifact"]["view"];
        assert_eq!(view["table_projection"]["tables"][0]["rows"][0]["cells"][1]["value_canon"], "1/8@m");
        assert!(view["elements"].as_array().unwrap().iter().any(|element| {
            element["text"] == "12.5@cm" || element["content"] == "12.5@cm"
        }));
    }

    #[test]
    fn bar_public_call_reports_the_observation_location_on_rejection() {
        let duplicate = SOURCE.replace("범주열[차례]", "범주열[0]");
        let call = |source: &str, unit: &str| {
            let source = format!("{source}\n보기 := (열들=(관찰.범주, 관찰.높이) 차림, 단위=\"{unit}\", 이름=\"높이 비교\") 표준보기.막대.");
            let diagnostic =
                crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
                    &source,
                    "bar.ddn",
                    Some(2),
                    Some("v1-core-v25"),
                )
                .unwrap_err();
            let (start, end) = diagnostic.span.unwrap();
            (diagnostic.code, source[start..end].to_owned())
        };
        assert_eq!(
            call(&duplicate, "m"),
            ("E_BOGAE_BAR_DUPLICATE_CATEGORY", "범주".into())
        );
        assert_eq!(
            call(SOURCE, "s"),
            ("E_BOGAE_BAR_UNIT_MISMATCH", "높이".into())
        );
    }

    #[test]
    fn bar_public_call_distinguishes_missing_unit_evidence_from_incompatible_dimension() {
        for (height, expected) in [
            ("1 + 1", "높이의 공급 단위를 확인할 수 없습니다"),
            ("1@s + 1@s", "높이의 공급 단위와 표시 단위의 차원이 다릅니다"),
        ] {
            let source = format!(
                "(범주: \"높이\", 높이: {height}) 내보임.\n보기 := (열들=차림[관찰.범주, 관찰.높이], 단위=\"m\", 이름=\"높이 비교\") 표준보기.막대."
            );
            let diagnostic =
                crate::runtime_surface::run_summary_from_supported_source_profile_diagnostic(
                    &source, "bar.ddn", Some(1), Some("v1-core-v25"),
                )
                .unwrap_err();
            assert_eq!(diagnostic.code, "E_BOGAE_BAR_UNIT_MISMATCH");
            assert!(diagnostic.message.contains(expected), "{}", diagnostic.message);
            let (start, end) = diagnostic.span.unwrap();
            assert_eq!(&source[start..end], "높이");
        }
    }

    #[test]
    fn bar_public_call_keeps_missing_in_its_original_same_madi_event() {
        let source = format!("{SOURCE}\n(다른: 차례) 내보임.\n보기 := (열들=(관찰.범주, 관찰.높이) 차림, 단위=\"m\", 이름=\"높이 비교\") 표준보기.막대.");
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            &source,
            "bar.ddn",
            Some(4),
            Some("v1-core-v25"),
        )
        .unwrap();
        let table =
            &result["bogae_projection"]["candidates"][0]["artifact"]["view"]["table_projection"];
        let rows = table["tables"][0]["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        for (row, value) in rows.iter().zip(["2@m", "-2@m", "0@m"]) {
            assert_eq!(row["cells"][1]["status"], "present");
            assert_eq!(row["cells"][1]["value_canon"], value);
        }
        assert_eq!(
            rows[3]["cells"][1],
            json!({"status":"missing","reason":"#원천없음"})
        );
        assert_eq!(rows[3]["committed_madi"], 3);
        assert_eq!(table["tables"][0]["columns"][1]["unit"], "m");
        let samples = result["public_observation_trace"]["samples"]
            .as_array()
            .unwrap();
        assert_eq!(samples.len(), 8);
        let last = &samples[6];
        assert_eq!(last["cells"][0]["value_text"], "결측");
        assert_eq!(last["cells"][1]["status"], "missing");
        assert_eq!(samples[7]["cells"][0]["identity"]["name"], "다른");
        assert_eq!(samples[7]["cells"][0]["value_canon"], "3");
        assert_eq!(samples[7]["cells"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn bar_public_call_all_missing_uses_requested_unit_without_numeric_bars() {
        let source = "채비 { 차례:바른수 := -1. }. (매마디)마다 { 차례 <- 차례 + 1. }. 범주열 := 차림[\"가\",\"나\"]. (범주:범주열[차례], 높이:없음) 내보임. 보기 := (열들=차림[관찰.범주,관찰.높이], 단위=\"cm\", 이름=\"결측\") 표준보기.막대.";
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            source,
            "bar.ddn",
            Some(2),
            Some("v1-core-v25"),
        )
        .unwrap();
        let view = &result["bogae_projection"]["candidates"][0]["artifact"]["view"];
        let elements = view["elements"].as_array().unwrap();
        assert!(elements.iter().all(|element| element["kind"] == "text"));
        assert!(elements
            .iter()
            .any(|element| element["content"] == "결측 [cm]"));
        let rows = view["table_projection"]["tables"][0]["rows"]
            .as_array()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .all(|row| row["cells"][1]["status"] == "missing"));
    }

    #[test]
    fn bar_rows_preserve_order_and_convert_base_units() {
        let (columns, trace) = run_rows(SOURCE, 3);
        let run = trace["run_id"].as_str().unwrap();
        let rows = produce_rows(&columns, &trace, run, None, "cm").unwrap();
        let expected = |n: i64| BarHeight::Exact(BigRational::from_integer(n.into()));
        assert_eq!(
            rows,
            [
                BarRow {
                    category: "양수".into(),
                    display_event_index: 0,
                    height: expected(200)
                },
                BarRow {
                    category: "음수".into(),
                    display_event_index: 1,
                    height: expected(-200)
                },
                BarRow {
                    category: "실제 0".into(),
                    display_event_index: 2,
                    height: expected(0)
                },
            ]
        );
        assert_eq!(trace["samples"][0]["cells"][1]["value_canon"], "2@m");
        let error = produce_rows(&columns, &trace, run, None, "s").unwrap_err();
        assert!(error.starts_with("E_BOGAE_BAR_UNIT_MISMATCH:"));
        assert!(error.contains("사건 0"));
    }

    #[test]
    fn bar_rows_keep_explicit_missing_distinct_from_zero() {
        let (columns, mut trace) = run_rows(SOURCE, 3);
        let cell = trace["samples"][1]["cells"][1].as_object_mut().unwrap();
        cell.remove("value_canon");
        cell.remove("value_text");
        cell.insert("status".into(), json!("missing"));
        cell.insert("reason".into(), json!("#원천없음"));
        let run = trace["run_id"].as_str().unwrap();
        let rows = produce_rows(&columns, &trace, run, None, "m").unwrap();
        assert_eq!(rows[1].height, BarHeight::Missing(Some("#원천없음".into())));
        assert_eq!(rows[2].height, BarHeight::Exact(BigRational::zero()));
    }

    #[test]
    fn bar_rows_reject_the_second_duplicate_category() {
        let source = SOURCE.replace("범주열[차례]", "범주열[0]");
        let (columns, trace) = run_rows(&source, 2);
        let run = trace["run_id"].as_str().unwrap();
        assert!(produce_rows(&columns, &trace, run, None, "m")
            .unwrap_err()
            .starts_with("E_BOGAE_BAR_DUPLICATE_CATEGORY: 사건 1"));
    }
}
