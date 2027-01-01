//! Value text, canonical spelling and resource conversion; unchanged bodies.
use ddonirang_lang::lexer::lesson_words::{JA, KO};
use super::{
    ASSERTION_RESOURCE_KIND,
    Assertion,
    BTreeMap,
    BTreeSet,
    EvalError,
    FORMULA_RESOURCE_KIND,
    Fixed64,
    Formula,
    FormulaDialect,
    Lexer,
    MapEntry,
    NUMERIC_KIND_BIG_INT,
    NUMERIC_KIND_FACTOR,
    NUMERIC_KIND_RATIONAL,
    RELATION_KIND_EQUATION,
    RELATION_KIND_FIELD,
    RELATION_LEFT_FIELD,
    RELATION_RIGHT_FIELD,
    RELATION_SOLVE_BINDINGS_FIELD,
    RELATION_SOLVE_REASON_FIELD,
    RELATION_SOLVE_RESULT_FAILURE,
    RELATION_SOLVE_RESULT_KIND_FIELD,
    RELATION_SOLVE_RESULT_SUCCESS,
    RELATION_SOLVE_VALUE_FIELD,
    RELATION_SOLVE_VAR_FIELD,
    ResourceHandle,
    ResourceMapEntry,
    ResourceValue,
    STATE_MACHINE_RESOURCE_KIND,
    STD_BLOCK_PIECE_KIND,
    STD_FALLING_PIECE_KIND,
    STD_GRID_GAME_HOLD_KIND,
    STD_GRID_GAME_HOLD_SWAP_KIND,
    STD_GRID_GAME_NEXT_PIECE_KIND,
    STD_GRID_GAME_ROTATION_TRY_KIND,
    STD_GRID_GAME_SCORE_KIND,
    STD_GRID_GAME_SESSION_KIND,
    STD_GRID_GAME_STATE_KIND,
    STD_GRID_GAME_TICK_KIND,
    STD_GRID_GAME_VIEW_SUMMARY_KIND,
    STD_GRID_KIND,
    STD_GRID_LINE_CLEAR_KIND,
    STD_INPUT_MAP_KIND,
    STD_RANDOM_BAG_DRAW_KIND,
    STD_RANDOM_BAG_KIND,
    StateMachine,
    StateTransition,
    StorageProducer,
    TemplateFormat,
    TemplatePart,
    TokenKind,
    Value,
    extract_assertion_body_source,
    format_formula_body,
    map_key_canon,
    numeric_pack_kind,
    pow,
    token_observation_name,
    type_mismatch_error,
    unit_error,
    unit_spec_from_symbol,
};

pub(crate) fn value_to_string(value: &Value) -> String {
    format_value_text(value, false)
}

/// A table cell keeps its canonical value and type. The human spelling
/// follows the same exact display intent as 보여주기, including neutral
/// unit magnitudes and whole results of division.
pub(super) fn observation_text(value: &Value) -> String {
    exact_leaf_intention(value).unwrap_or_else(|| value_to_string(value))
}

pub(crate) fn value_to_display_text(value: &Value) -> String {
    format_value_text(value, true)
}

fn composite_display_leaf(value: &Value) -> Option<String> {
    match value {
        Value::Binary64(value) => Some(crate::output_display::human_approximate(value)),
        _ => exact_leaf_intention(value),
    }
}

pub(super) fn format_value_display(value: &Value, legacy_pack_display: bool, capture_intents: bool) -> (String, Option<String>) {
    let composite = matches!(value, Value::List(_) | Value::Tuple(_) | Value::Record { .. }
        | Value::SumBranch { .. } | Value::Pack(_));
    format_value(value, true, legacy_pack_display, false, false, (capture_intents && composite).then_some(&composite_display_leaf as LeafText))
}

/// `보여주기`의 글. 이름씨 값의 사람 글은 실행 쪽이 아는 이름으로 `nominal`이 짓는다.
/// 저장과 열쇠에 쓰는 구조 글은 그대로다.
pub(super) fn format_value_display_with_nominal(
    value: &Value, legacy_pack_display: bool, capture_intents: bool, japanese: bool, nominal: &dyn Fn(&Value) -> Option<String>,
) -> (String, Option<String>) {
    let composite = matches!(value, Value::List(_) | Value::Tuple(_) | Value::Record { .. }
        | Value::SumBranch { .. } | Value::Pack(_));
    let leaf = |leaf: &Value| match leaf {
        Value::NominalValueV1(_) => nominal(leaf),
        Value::ExactNumber(_) if capture_intents => exact_leaf_intention(leaf),
        _ if capture_intents && composite => composite_display_leaf(leaf),
        _ => None,
    };
    format_value(value, true, legacy_pack_display, japanese, false, Some(&leaf))
}

pub(super) fn format_value_text(value: &Value, display_only: bool) -> String {
    format_value(value, display_only, false, false, false, None).0
}

/// `글로`의 글. 저장과 열쇠의 글은 `6/1`을 그대로 쓰므로 그 길과 나눈다.
pub(super) fn value_to_readable_text(value: &Value) -> String {
    let (structured, readable) = format_value(value, false, false, false, false, Some(&|leaf: &Value| {
        exact_leaf_intention(leaf).or_else(|| match leaf {
            Value::ExactUnit(value) => Some(crate::output_display::human_quantity(value)),
            Value::Rational(value) if value.ratio().is_integer() => Some(value.ratio().numer().to_string()),
            _ => None,
        })
    }));
    readable.unwrap_or(structured)
}

type LeafText<'a> = &'a dyn Fn(&Value) -> Option<String>;

#[derive(Default)]
struct ValueText {
    structured: String,
    human: Option<String>,
}

impl ValueText {
    fn push_str(&mut self, text: &str) {
        self.structured.push_str(text);
        if let Some(human) = &mut self.human { human.push_str(text); }
    }

    fn push(&mut self, ch: char) {
        self.structured.push(ch);
        if let Some(human) = &mut self.human { human.push(ch); }
    }

    fn push_leaf(&mut self, structured: &str, human: Option<String>) {
        if let Some(human) = human.filter(|text| text != structured) {
            self.human.get_or_insert_with(|| self.structured.clone()).push_str(&human);
            self.structured.push_str(structured);
        } else {
            self.push_str(structured);
        }
    }
}

#[cfg(test)]
pub(super) fn english_trial_display(value: &Value) -> String {
    let (text, human) = format_value(value, true, false, false, true, Some(&exact_leaf_intention));
    human.unwrap_or(text)
}

fn format_value(value: &Value, display_only: bool, legacy_pack_display: bool, japanese: bool, english: bool, leaf_text: Option<LeafText>) -> (String, Option<String>) {
    // Restored saved values can be much deeper than the host call stack.
    // Preserve existing display spelling/rounding, but traverse containers
    // and the existing equation/solver carriers through heap jobs.
    use std::borrow::Cow;
    enum Job<'a> { Value(&'a Value, bool), Text(Cow<'a, str>) }
    let mut jobs = vec![Job::Value(value, display_only)];
    let mut out = ValueText::default();
    fn fields<'a>(jobs: &mut Vec<Job<'a>>, items: &'a BTreeMap<String, Value>, display: bool, separator: &'static str, close: &'static str) {
        jobs.push(Job::Text(Cow::Borrowed(close)));
        for (index, (name, value)) in items.iter().enumerate().rev() {
            jobs.push(Job::Value(value, display));
            jobs.push(Job::Text(Cow::Borrowed(separator)));
            jobs.push(Job::Text(Cow::Borrowed(name)));
            if index != 0 { jobs.push(Job::Text(Cow::Borrowed(", "))); }
        }
    }
    while let Some(job) = jobs.pop() {
        match job {
            Job::Text(text) => out.push_str(&text),
            Job::Value(Value::Bool(value), _) if english => {
                let words = &ddonirang_lang::lexer::lesson_words::ENGLISH_SHOW_TRIAL;
                out.push_str(if *value { words.yes } else { words.no });
            }
            Job::Value(Value::Bool(value), _) if japanese => {
                out.push_str(if *value { JA.yes } else { JA.no });
            }
            Job::Value(Value::SumBranch { owner, branch, .. }, _)
                if owner == ddonirang_lang::sum_owner::RNG_STATE
                    && branch == ddonirang_lang::sum_owner::RNG_STATE_INTERNAL_BRANCH => {
                out.push_str(owner);
            }
            Job::Value(Value::SumBranch {owner,branch,payload,..},display) => {
                out.push_str(owner);out.push_str(".$");out.push_str(branch);
                if payload.len()==1 {
                    out.push('(');jobs.push(Job::Text(Cow::Borrowed(")")));jobs.push(Job::Value(payload.values().next().expect("one payload"),display));
                } else if !payload.is_empty() {
                    out.push('(');fields(&mut jobs,payload,display,"=", ")");
                }
            }
            Job::Value(Value::List(items), display) => {
                out.push_str(if english {
                    ddonirang_lang::lexer::lesson_words::ENGLISH_SHOW_TRIAL.list
                } else if japanese { JA.list } else { KO.list });
                out.push('['); jobs.push(Job::Text(Cow::Borrowed("]")));
                for (index, value) in items.iter().enumerate().rev() {
                    jobs.push(Job::Value(value, display));
                    if index != 0 { jobs.push(Job::Text(Cow::Borrowed(", "))); }
                }
            }
            Job::Value(Value::Tuple(items), display) => {
                out.push('(');jobs.push(Job::Text(Cow::Borrowed(")")));
                if items.len()==1 {jobs.push(Job::Text(Cow::Borrowed(",")));}
                for (index,value) in items.iter().enumerate().rev() {
                    jobs.push(Job::Value(value,display));
                    if index!=0 {jobs.push(Job::Text(Cow::Borrowed(", ")));}
                }
            }
            // Historically Record children use value_to_string, not the
            // display-only six-place policy. Do not change that contract.
            Job::Value(Value::Record { fields: items, .. }, _) => {
                out.push('('); fields(&mut jobs, items, false, ": ", ")");
            }
            Job::Value(value @ Value::Pack(items), display) if numeric_pack_kind(value).is_none() => {
                if matches!(items.get(RELATION_KIND_FIELD), Some(Value::String(kind)) if kind == RELATION_KIND_EQUATION) {
                    for (name, separator) in [(RELATION_RIGHT_FIELD, Some(" =:= ")), (RELATION_LEFT_FIELD, None)] {
                        jobs.push(match items.get(name) { Some(value) => Job::Value(value, display),
                            None => Job::Text(Cow::Borrowed("[수식]")) });
                        if let Some(text) = separator { jobs.push(Job::Text(Cow::Borrowed(text))); }
                    }
                    continue;
                }
                if matches!(items.get(RELATION_SOLVE_RESULT_KIND_FIELD), Some(Value::String(kind)) if kind == RELATION_SOLVE_RESULT_SUCCESS) {
                    if let (Some(Value::String(variable)), Some(value)) = (items.get(RELATION_SOLVE_VAR_FIELD), items.get(RELATION_SOLVE_VALUE_FIELD)) {
                        out.push_str(&format!("#성공(미지수=\"{variable}\", 값="));
                        jobs.push(Job::Text(Cow::Borrowed(")"))); jobs.push(Job::Value(value, display));
                        continue;
                    }
                    if let Some(Value::Pack(bindings)) = items.get(RELATION_SOLVE_BINDINGS_FIELD) {
                        out.push_str("#성공(해=("); jobs.push(Job::Text(Cow::Borrowed(")")));
                        fields(&mut jobs, bindings, display, "=", ")"); continue;
                    }
                }
                if matches!(items.get(RELATION_SOLVE_RESULT_KIND_FIELD), Some(Value::String(kind)) if kind == RELATION_SOLVE_RESULT_FAILURE) {
                    let reason = match items.get(RELATION_SOLVE_REASON_FIELD) { Some(Value::String(text)) => text.as_str(), _ => "?" };
                    out.push_str(&format!("#실패(사유=\"{reason}\")")); continue;
                }
                if legacy_pack_display {
                    out.push_str("묶음{");
                    fields(&mut jobs, items, display, "=", "}");
                } else {
                    out.push('(');
                    fields(&mut jobs, items, display, ": ", ")");
                }
            }
            Job::Value(value, display) => {
                let structured = format_value_leaf_text(value, display);
                let human = leaf_text.and_then(|text| text(value));
                out.push_leaf(&structured, human);
            }
        }
    }
    (out.structured, out.human)
}

// This projection reads the actual typed occurrence, never its printed text.
// Legacy leaves retain their existing compound representation.
fn exact_leaf_intention(value: &Value) -> Option<String> {
    use ddonirang_core::saved_rational::ExactDisplayIntent;
    use ddonirang_numeric::rational_display::human_text_with_intent;
    match value {
        Value::ExactNumber(value) if value.saved().is_some_and(|saved| saved.decimal_display()) =>
            value.number().to_rational().ok().map(|ratio| human_text_with_intent(&ratio, ExactDisplayIntent::Decimal)),
        Value::Rational(value) if value.display_intent() != ExactDisplayIntent::Legacy =>
            Some(human_text_with_intent(value.ratio(), value.display_intent())),
        Value::ExactUnit(value) if value.saved_magnitude().display_intent() != ExactDisplayIntent::Legacy =>
            Some(crate::output_display::human_quantity(value)),
        Value::Binary64(value) => value.canonical_unit().filter(|unit| unit.contains('*')).map(|unit|
            format!("{}@{}", value.number_text(), ddonirang_core::units::unit_for_display(&unit))),
        Value::Unit(value) => {
            let unit = value.display_symbol().map(str::to_owned).unwrap_or_else(|| value.dim.format());
            unit.contains('*').then(|| format!("{}@{}", value.value, ddonirang_core::units::unit_for_display(&unit)))
        }
        _ => None,
    }
}

pub(super) fn format_value_leaf_text(value: &Value, display_only: bool) -> String {
    match value {
        Value::SourceReadRef(_) => "<호출 한정 원문 참조>".to_string(),
        Value::Rational(value) => format!("{}/{}", value.ratio().numer(), value.ratio().denom()),
        Value::Integer(value) => value.integer().to_string(),
        Value::ExactNumber(value) => value.canonical_text(),
        Value::Binary64(value) => value.display_text(),
        Value::ExactUnit(value) => value.canonical_text(),
        Value::SumBranch {..} => unreachable!("Sum payloads use the heap formatter"),
        Value::Tuple(_) => map_key_canon(value),
        Value::Tensor(_) => map_key_canon(value),
        Value::Record { fields, .. } => format!("({})", fields.iter()
            .map(|(name, value)| format!("{name}: {}", value_to_string(value)))
            .collect::<Vec<_>>().join(", ")),
        Value::String(s) => s.clone(),
        Value::RegisteredAtom(atom) => ResourceValue::RegisteredAtom(atom.clone()).canon_key(),
        Value::IdentityReference(value) => ResourceValue::IdentityReference(value.clone()).canon_key(),
        Value::NominalValueV1(value) => ResourceValue::NominalValueV1(value.clone()).canon_key(),
        Value::FrozenSubjectViewV1(_) => "<임자 읽기값: 읽기 전용>".into(),
        Value::SubjectHandleV1(value) => ResourceValue::SubjectHandleV1(value.clone()).canon_key(),
        Value::Bytes(bytes) => bytes.canonical_literal(),
        Value::Fixed64(n) => if display_only { n.display_rounded_six() }
            else { format_fixed64_for_display(*n) },
        Value::Unit(unit) => {
            let suffix = unit
                .display_symbol()
                .map(|s| s.to_string())
                .unwrap_or_else(|| unit.dim.format());
            format!("{}@{}", unit.value, suffix)
        }
        Value::Bool(b) => {
            if *b {
                "참".to_string()
            } else {
                "거짓".to_string()
            }
        }
        Value::ResourceHandle(handle) => format!("자원#{}", handle.to_hex()),
        Value::View(view) if view.bar_selection().is_some()=>format!("<선택막대:{:?}:시간={}>",view.bar_selection().unwrap(),view.time_policy().canonical_text()),
        Value::View(view) if view.xy_selection().is_some()=>format!("<선택XY:{:?}:시간={}>",view.xy_selection().unwrap(),view.time_policy().canonical_text()),
        Value::View(view) => match view.without_time() { ddonirang_lang::runtime::ViewValue::ResultTable | ddonirang_lang::runtime::ViewValue::SelectedResultTable(_) => "<보기값:결과표>", _ => "<보기값:장면>" }.to_string(),
        Value::SceneElement(_) => "<장면요소값>".to_string(),
        Value::Scene(_) | Value::SpaceScene(_) => "<장면값>".to_string(),
        Value::BogaeRelation(relation) => format!("<{}>", relation.kind_name()),
        Value::BogaeComposition(_) => "<보개짜임값>".to_string(),
        Value::TimePolicy(policy) => policy.canonical_text(),
        Value::ProgressionRange(range) => range.canonical_text(),
        Value::None => String::new(),
        Value::List(items) => {
            let rendered = items
                .iter()
                .map(|value| format_value_text(value, display_only))
                .collect::<Vec<_>>()
                .join(", ");
            format!("차림[{rendered}]")
        }
        Value::Set(_) => "[모음]".to_string(),
        Value::Map(_) => "[짝맞춤]".to_string(),
        Value::Pack(items) => {
            if let Some(kind) = numeric_pack_kind(value) {
                return match kind {
                    NUMERIC_KIND_BIG_INT => match items.get("값") {
                        Some(Value::String(text)) => text.clone(),
                        _ => "[큰바른수]".to_string(),
                    },
                    NUMERIC_KIND_RATIONAL => {
                        let num = items
                            .get("분자")
                            .and_then(|v| match v {
                                Value::String(text) => Some(text.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| "?".to_string());
                        let den = items
                            .get("분모")
                            .and_then(|v| match v {
                                Value::String(text) => Some(text.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| "?".to_string());
                        format!("{num}/{den}")
                    }
                    NUMERIC_KIND_FACTOR => items
                        .get("표기")
                        .and_then(|v| match v {
                            Value::String(text) => Some(text.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "[곱수]".to_string()),
                    _ => "[수형식]".to_string(),
                };
            }
            if let Some(Value::String(kind)) = items.get(RELATION_KIND_FIELD) {
                if kind == RELATION_KIND_EQUATION {
                    let lhs = items
                        .get(RELATION_LEFT_FIELD)
                        .map(|value| format_value_text(value, display_only))
                        .unwrap_or_else(|| "[수식]".to_string());
                    let rhs = items
                        .get(RELATION_RIGHT_FIELD)
                        .map(|value| format_value_text(value, display_only))
                        .unwrap_or_else(|| "[수식]".to_string());
                    return format!("{lhs} =:= {rhs}");
                }
            }
            if let Some(Value::String(kind)) = items.get(RELATION_SOLVE_RESULT_KIND_FIELD) {
                if kind == RELATION_SOLVE_RESULT_SUCCESS {
                    if let (Some(Value::String(variable)), Some(value)) = (
                        items.get(RELATION_SOLVE_VAR_FIELD),
                        items.get(RELATION_SOLVE_VALUE_FIELD),
                    ) {
                        return format!(
                            "#성공(미지수=\"{variable}\", 값={})",
                            format_value_text(value, display_only)
                        );
                    }
                    if let Some(Value::Pack(bindings)) = items.get(RELATION_SOLVE_BINDINGS_FIELD) {
                        let rendered = bindings
                            .iter()
                            .map(|(key, value)| format!("{key}={}", format_value_text(value, display_only)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        return format!("#성공(해=({rendered}))");
                    }
                }
                if kind == RELATION_SOLVE_RESULT_FAILURE {
                    let reason = items
                        .get(RELATION_SOLVE_REASON_FIELD)
                        .and_then(|v| match v {
                            Value::String(text) => Some(text.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| "?".to_string());
                    return format!("#실패(사유=\"{reason}\")");
                }
            }
            let mut out = String::from("(");
            let mut first = true;
            for (key, value) in items {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(key);
                out.push_str(": ");
                out.push_str(&format_value_text(value, display_only));
            }
            out.push(')');
            out
        }
        Value::Assertion(assertion) => assertion.canon.clone(),
        Value::StateMachine(machine) => state_machine_canon(machine),
        Value::Formula(formula) => formula_display_string(formula),
        Value::Template(template) => template.raw.clone(),
        Value::Regex(regex) => {
            if regex.flags.is_empty() {
                format!("정규식{{\"{}\"}}", regex.pattern)
            } else {
                format!("정규식{{\"{}\", \"{}\"}}", regex.pattern, regex.flags)
            }
        }
        Value::Lambda(lambda) => format!("<씨앗#{}>", lambda.id),
    }
}

fn format_fixed64_for_display(value: Fixed64) -> String {
    let raw = value.raw_i64();
    if raw == 0 {
        return "0".to_string();
    }
    let negative = raw < 0;
    let abs = if raw == i64::MIN {
        (i64::MAX as i128 + 1) as i128
    } else {
        raw.abs() as i128
    };
    let int_part = abs >> Fixed64::FRAC_BITS;
    let mut frac = abs & ((1_i128 << Fixed64::FRAC_BITS) - 1);
    let mut out = int_part.to_string();
    if frac != 0 {
        let mut digits = String::new();
        for _ in 0..10 {
            frac *= 10;
            let digit = (frac >> Fixed64::FRAC_BITS) as u8;
            frac &= (1_i128 << Fixed64::FRAC_BITS) - 1;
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

pub(super) fn state_machine_canon(machine: &StateMachine) -> String {
    let mut out = String::from("상태머신{ ");
    out.push_str(&machine.states.join(", "));
    out.push_str(" 으로 이뤄짐. ");
    out.push_str(&machine.initial);
    out.push_str(" 으로 시작.");
    for transition in &machine.transitions {
        out.push(' ');
        out.push_str(&transition.from);
        out.push_str(" 에서 ");
        out.push_str(&transition.to);
        out.push_str(" 으로");
        if let Some(guard_name) = &transition.guard_name {
            out.push_str(" 걸러서 ");
            out.push_str(guard_name);
        }
        if let Some(action_name) = &transition.action_name {
            out.push_str(" 하고 ");
            out.push_str(action_name);
        }
        out.push('.');
    }
    for check in &machine.on_transition_checks {
        out.push(' ');
        out.push_str("바뀔때마다 ");
        out.push_str(check);
        out.push_str(" 살피기.");
    }
    out.push_str(" }");
    out
}

fn state_machine_resource_value(machine: &StateMachine) -> ResourceValue {
    let mut converted = BTreeMap::new();
    let insert = |map: &mut BTreeMap<String, ResourceMapEntry>, key: &str, value: ResourceValue| {
        let entry_key = ResourceValue::String(key.to_string());
        map.insert(
            entry_key.canon_key(),
            ResourceMapEntry {
                key: entry_key,
                value,
            },
        );
    };
    insert(
        &mut converted,
        "__ddn_kind",
        ResourceValue::String(STATE_MACHINE_RESOURCE_KIND.to_string()),
    );
    insert(
        &mut converted,
        "states",
        ResourceValue::List(
            machine
                .states
                .iter()
                .map(|state| ResourceValue::String(state.clone()))
                .collect(),
        ),
    );
    insert(
        &mut converted,
        "initial",
        ResourceValue::String(machine.initial.clone()),
    );
    insert(
        &mut converted,
        "checks",
        ResourceValue::List(
            machine
                .on_transition_checks
                .iter()
                .map(|check| ResourceValue::String(check.clone()))
                .collect(),
        ),
    );
    insert(
        &mut converted,
        "transitions",
        ResourceValue::List(
            machine
                .transitions
                .iter()
                .map(|transition| {
                    let mut transition_map = BTreeMap::new();
                    let from_key = ResourceValue::String("from".to_string());
                    transition_map.insert(
                        from_key.canon_key(),
                        ResourceMapEntry {
                            key: from_key,
                            value: ResourceValue::String(transition.from.clone()),
                        },
                    );
                    let to_key = ResourceValue::String("to".to_string());
                    transition_map.insert(
                        to_key.canon_key(),
                        ResourceMapEntry {
                            key: to_key,
                            value: ResourceValue::String(transition.to.clone()),
                        },
                    );
                    if let Some(guard_name) = &transition.guard_name {
                        let guard_key = ResourceValue::String("guard".to_string());
                        transition_map.insert(
                            guard_key.canon_key(),
                            ResourceMapEntry {
                                key: guard_key,
                                value: ResourceValue::String(guard_name.clone()),
                            },
                        );
                    }
                    if let Some(action_name) = &transition.action_name {
                        let action_key = ResourceValue::String("action".to_string());
                        transition_map.insert(
                            action_key.canon_key(),
                            ResourceMapEntry {
                                key: action_key,
                                value: ResourceValue::String(action_name.clone()),
                            },
                        );
                    }
                    ResourceValue::Map(transition_map)
                })
                .collect(),
        ),
    );
    ResourceValue::Map(converted)
}

fn assertion_resource_value(assertion: &Assertion) -> ResourceValue {
    let mut converted = BTreeMap::new();
    let insert = |map: &mut BTreeMap<String, ResourceMapEntry>, key: &str, value: ResourceValue| {
        let entry_key = ResourceValue::String(key.to_string());
        map.insert(
            entry_key.canon_key(),
            ResourceMapEntry {
                key: entry_key,
                value,
            },
        );
    };
    insert(
        &mut converted,
        "__ddn_kind",
        ResourceValue::String(ASSERTION_RESOURCE_KIND.to_string()),
    );
    insert(
        &mut converted,
        "canon",
        ResourceValue::String(assertion.canon.clone()),
    );
    ResourceValue::Map(converted)
}

fn resource_map_lookup<'a>(
    entries: &'a BTreeMap<String, ResourceMapEntry>,
    key: &str,
) -> Option<&'a ResourceValue> {
    entries.values().find_map(|entry| match &entry.key {
        ResourceValue::String(value) if value == key => Some(&entry.value),
        _ => None,
    })
}

pub(super) fn resource_map_to_state_machine(
    entries: &BTreeMap<String, ResourceMapEntry>,
) -> Option<StateMachine> {
    let kind = match resource_map_lookup(entries, "__ddn_kind")? {
        ResourceValue::String(value) => value,
        _ => return None,
    };
    if kind != STATE_MACHINE_RESOURCE_KIND {
        return None;
    }
    let states = match resource_map_lookup(entries, "states")? {
        ResourceValue::List(items) => items
            .iter()
            .map(|item| match item {
                ResourceValue::String(value) => Some(value.clone()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    let initial = match resource_map_lookup(entries, "initial")? {
        ResourceValue::String(value) => value.clone(),
        _ => return None,
    };
    let checks = match resource_map_lookup(entries, "checks") {
        Some(value) => match value {
            ResourceValue::List(items) => items
                .iter()
                .map(|item| match item {
                    ResourceValue::String(value) => Some(value.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?,
            _ => return None,
        },
        None => Vec::new(),
    };
    let transitions = match resource_map_lookup(entries, "transitions")? {
        ResourceValue::List(items) => items
            .iter()
            .map(|item| match item {
                ResourceValue::Map(map) => {
                    let from = match resource_map_lookup(&map, "from")? {
                        ResourceValue::String(value) => value.clone(),
                        _ => return None,
                    };
                    let to = match resource_map_lookup(&map, "to")? {
                        ResourceValue::String(value) => value.clone(),
                        _ => return None,
                    };
                    let guard_name = match resource_map_lookup(&map, "guard") {
                        Some(ResourceValue::String(value)) => Some(value.clone()),
                        Some(_) => return None,
                        None => None,
                    };
                    let action_name = match resource_map_lookup(&map, "action") {
                        Some(ResourceValue::String(value)) => Some(value.clone()),
                        Some(_) => return None,
                        None => None,
                    };
                    Some(StateTransition {
                        from,
                        to,
                        guard_name,
                        action_name,
                    })
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    Some(StateMachine {
        states,
        initial,
        transitions,
        on_transition_checks: checks,
    })
}

fn resource_map_to_assertion(entries: &BTreeMap<String, ResourceMapEntry>) -> Option<Assertion> {
    let kind = match resource_map_lookup(entries, "__ddn_kind")? {
        ResourceValue::String(value) => value,
        _ => return None,
    };
    if kind != ASSERTION_RESOURCE_KIND {
        return None;
    }
    let canon = match resource_map_lookup(entries, "canon")? {
        ResourceValue::String(value) => value.clone(),
        _ => return None,
    };
    let body_source = extract_assertion_body_source(&canon)?;
    Some(Assertion { body_source, canon })
}

fn formula_resource_value(formula: &Formula) -> ResourceValue {
    let mut converted = BTreeMap::new();
    let insert = |map: &mut BTreeMap<String, ResourceMapEntry>, key: &str, value: ResourceValue| {
        let entry_key = ResourceValue::String(key.to_string());
        map.insert(
            entry_key.canon_key(),
            ResourceMapEntry {
                key: entry_key,
                value,
            },
        );
    };
    insert(
        &mut converted,
        "__ddn_kind",
        ResourceValue::String(FORMULA_RESOURCE_KIND.to_string()),
    );
    insert(
        &mut converted,
        "raw",
        ResourceValue::String(formula.raw.clone()),
    );
    let dialect = match &formula.dialect {
        FormulaDialect::Ascii => "ascii".to_string(),
        FormulaDialect::Ascii1 => "ascii1".to_string(),
        FormulaDialect::Latex => "latex".to_string(),
        FormulaDialect::Other(value) => format!("other:{value}"),
    };
    insert(&mut converted, "dialect", ResourceValue::String(dialect));
    insert(
        &mut converted,
        "explicit_tag",
        ResourceValue::Bool(formula.explicit_tag),
    );
    ResourceValue::Map(converted)
}

pub(crate) fn formula_from_resource_value(value: &ResourceValue) -> Option<Formula> {
    match value {
        ResourceValue::Map(entries) => resource_map_to_formula(entries),
        _ => None,
    }
}

pub(crate) fn formula_summary_parts(formula: &Formula) -> (String, String) {
    let raw = format_formula_body(&formula.raw, &formula.dialect)
        .unwrap_or_else(|_| formula.raw.trim().to_string());
    (formula_dialect_tag(&formula.dialect), raw)
}

pub(crate) fn formula_display_string(formula: &Formula) -> String {
    if formula.is_degree() { return formula.raw.clone(); }
    let (tag, raw) = formula_summary_parts(formula);
    if formula.explicit_tag {
        format!("({tag}) 수식{{ {raw} }}")
    } else {
        format!("수식{{ {raw} }}")
    }
}

fn formula_dialect_tag(dialect: &FormulaDialect) -> String {
    match dialect {
        FormulaDialect::Ascii => "#ascii".to_string(),
        FormulaDialect::Ascii1 => "#ascii1".to_string(),
        FormulaDialect::Latex => "#latex".to_string(),
        FormulaDialect::Other(value) => format!("#{value}"),
    }
}

fn resource_map_to_formula(entries: &BTreeMap<String, ResourceMapEntry>) -> Option<Formula> {
    let kind = match resource_map_lookup(entries, "__ddn_kind")? {
        ResourceValue::String(value) => value,
        _ => return None,
    };
    if kind != FORMULA_RESOURCE_KIND {
        return None;
    }
    let raw = match resource_map_lookup(entries, "raw")? {
        ResourceValue::String(value) => value.clone(),
        _ => return None,
    };
    let dialect = match resource_map_lookup(entries, "dialect")? {
        ResourceValue::String(value) if value == "ascii" => FormulaDialect::Ascii,
        ResourceValue::String(value) if value == "ascii1" => FormulaDialect::Ascii1,
        ResourceValue::String(value) if value == "latex" => FormulaDialect::Latex,
        ResourceValue::String(value) => FormulaDialect::Other(
            value
                .strip_prefix("other:")
                .unwrap_or(value.as_str())
                .to_string(),
        ),
        _ => return None,
    };
    let explicit_tag = match resource_map_lookup(entries, "explicit_tag") {
        Some(ResourceValue::Bool(value)) => *value,
        Some(_) => return None,
        None => false,
    };
    Some(Formula {
        raw,
        dialect,
        explicit_tag,
    })
}

pub(super) fn runtime_value_contains_tuple(root: &Value) -> bool {
    let mut pending = vec![root];
    while let Some(value) = pending.pop() {
        match value {
            Value::Tuple(_) | Value::Rational(_) | Value::Integer(_) | Value::ExactNumber(_) => return true,
            Value::List(items) => pending.extend(items.iter()),
            Value::Pack(fields) | Value::Set(fields) | Value::Record { fields, .. } => pending.extend(fields.values()),
            Value::Map(items) => for item in items.values() { pending.push(&item.key); pending.push(&item.value); },
            _ => {},
        }
    }
    false
}

/// Whether every exact value here can be saved without a kind from the source.
/// Entries of one 짝맞춤 may differ in kind, so the source gives them no common
/// kind. A 정확수 and a 나눔수 name their own kind wherever they are.
pub(super) fn exact_only_in_entries(root: &Value) -> bool {
    let mut pending = vec![(root, false)];
    while let Some((value, entry)) = pending.pop() {
        match value {
            Value::Tuple(_) => return false,
            Value::Integer(_) if !entry => return false,
            Value::List(items) => pending.extend(items.iter().map(|item| (item, entry))),
            Value::Set(fields) | Value::Record { fields, .. } => pending.extend(fields.values().map(|item| (item, entry))),
            Value::Pack(fields) => pending.extend(fields.values().map(|item| (item, true))),
            Value::Map(items) => for item in items.values() { pending.push((&item.key, true)); pending.push((&item.value, true)); },
            _ => {},
        }
    }
    true
}

pub(crate) fn resource_value_from_typed_value(value: &Value, kind: &ddonirang_core::platform::RecordFieldType) -> Result<ResourceValue, EvalError> {
    resource_value_from_typed_value_with_output(value,kind,None)
}
pub(crate) fn resource_value_from_typed_value_with_output(value:&Value,kind:&ddonirang_core::platform::RecordFieldType,
    output:Option<&crate::registered_atom_contract::output_evidence::OutputValueContextV1<'_>>)->Result<ResourceValue,EvalError>{
    if value.contains_transient_subject_view(){return Err("E_VC04_READ_SNAPSHOT_ESCAPE: 임자 읽기값에는 저장 형식이 없습니다".to_string().into());}
    use ddonirang_core::platform::RecordFieldType as R;
    enum Job<'a> { Pair(&'a Value, &'a R), Tuple(&'a [R], usize), List(usize), Map(Vec<String>), Record(&'a BTreeMap<String, R>) }
    let unbound = || EvalError::from("E_TUPLE_PERSISTENCE_UNBOUND: 위치별 씨와 평가값의 결속이 다릅니다".to_owned());
    let mut pending = vec![Job::Pair(value, kind)];
    let mut built = Vec::<ResourceValue>::new();
    while let Some(job) = pending.pop() {
        match job {
            Job::Pair(value,R::RegisteredAtomV1)=>{
                let context=output.ok_or_else(unbound)?;
                built.push(context.registered_atom(value).map_err(EvalError::from)?);
            },
            Job::Pair(Value::RegisteredAtom(_),_) if output.is_some()=>return Err(unbound()),
            Job::Pair(value, R::Named { name })
                if output.is_some()
                    && name == NUMERIC_KIND_BIG_INT
                    && numeric_pack_kind(value) == Some(NUMERIC_KIND_BIG_INT) =>
            {
                // The result descriptor supplies the type, and the evaluator
                // supplies an exact canonical big-integer pack. A generic map
                // round-trip discards the pack carrier used by the type check.
                if super::make_big_int_value(value).map_err(|_| unbound())? != *value {
                    return Err(unbound());
                }
                built.push(resource_value_from_value(value)?);
            }
            Job::Pair(Value::ExactNumber(value), R::Named { name }) if name == &value.type_name() => {
                let saved = value.saved().ok_or_else(|| EvalError::from("E_EXACT_STORAGE_UNSUPPORTED: 현재 저장 형식에는 이 복합 정확식을 담을 수 없습니다. 근삿값으로 담으려면 `(값 셈수로)`를 쓰고, 이름의 처음 값도 `(0) 셈수로`처럼 적으세요".to_string()))?;
                built.push(ResourceValue::ExactNumberV1(saved.clone()));
            }
            Job::Pair(Value::ExactNumber(_), _) => return Err(unbound()),
            Job::Pair(Value::Integer(value), R::Named { name }) if name == "바른수" => {
                built.push(ResourceValue::IntegerV1(value.clone()));
            }
            Job::Pair(Value::Integer(_), _) => return Err(unbound()),
            Job::Pair(Value::Rational(value), R::Named { name }) if name == "나눔수" => {
                built.push(ResourceValue::RationalV1(value.clone()));
            }
            Job::Pair(Value::Rational(_), _) => return Err(unbound()),
            Job::Pair(Value::Tuple(values), R::Tuple { items: types }) => {
                if values.len() != types.len() { return Err(unbound()); }
                pending.push(Job::Tuple(types, values.len()));
                pending.extend(values.iter().zip(types).rev().map(|(value, kind)| Job::Pair(value, kind)));
            }
            Job::Pair(Value::List(values), R::Applied { name, args }) if name == "차림" && args.len() == 1 => {
                pending.push(Job::List(values.len()));
                pending.extend(values.iter().rev().map(|value| Job::Pair(value, &args[0])));
            }
            // A 짝맞춤 written with its kinds: each key and each value is saved
            // under the kind the source gives it, as `check_saved_type` reads it.
            Job::Pair(Value::Map(entries), R::Applied { name, args }) if name == "짝맞춤" && args.len() == 2 => {
                pending.push(Job::Map(entries.keys().cloned().collect()));
                for entry in entries.values().rev() {
                    pending.push(Job::Pair(&entry.value, &args[1]));
                    pending.push(Job::Pair(&entry.key, &args[0]));
                }
            }
            Job::Pair(Value::Record { field_types, fields }, R::Record { fields: types }) => {
                if types != field_types || !types.keys().eq(fields.keys()) { return Err(unbound()); }
                pending.push(Job::Record(types));
                pending.extend(fields.values().zip(types.values()).rev().map(|(value, kind)| Job::Pair(value, kind)));
            }
            Job::Pair(Value::Tuple(_), _) | Job::Pair(_, R::Tuple { .. }) => return Err(unbound()),
            Job::Pair(value, kind) => {
                let converted = resource_value_from_value(value)?;
                crate::unit_wire::validate_saved_value_type(&converted, kind).map_err(|_| unbound())?;
                built.push(converted);
            }
            Job::Tuple(types, n) => {
                let items = built.split_off(built.len() - n);
                built.push(ResourceValue::Tuple { element_types: types.to_vec(), items });
            }
            Job::List(n) => { let items = built.split_off(built.len() - n); built.push(ResourceValue::List(items)); }
            Job::Map(keys) => {
                let mut values = built.split_off(built.len() - keys.len() * 2).into_iter();
                let entries = keys.into_iter().map(|index| (index, ResourceMapEntry {
                    key: values.next().expect("map key"), value: values.next().expect("map value"),
                })).collect();
                built.push(ResourceValue::Map(entries));
            }
            Job::Record(types) => {
                let items = built.split_off(built.len() - types.len());
                built.push(ResourceValue::Record { field_types: types.clone(), fields: types.keys().cloned().zip(items).collect() });
            }
        }
    }
    built.pop().ok_or_else(unbound)
}

pub(super) fn resource_value_from_value(value: &Value) -> Result<ResourceValue, EvalError> {
    resource_value_from_value_inner(value, false)
}

pub(super) fn resource_value_from_frame_value(value: &Value) -> Result<ResourceValue, EvalError> {
    resource_value_from_value_inner(value, true)
}

use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as ResumeFailure;

// Continuations keep the runtime representation where a world projection
// would erase it. The tags below live only inside the admitted slice payload.
pub(super) fn paused_resource_requires_registration(value: &ResourceValue) -> bool {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            ResourceValue::NominalValueV1(_) | ResourceValue::SubjectHandleV1(_)
            | ResourceValue::IdentityReference(_) | ResourceValue::RegisteredAtom(_)
            | ResourceValue::SubjectPayloadV1(_) => return true,
            ResourceValue::List(items) | ResourceValue::Tuple { items, .. } => pending.extend(items),
            ResourceValue::Set(fields) | ResourceValue::Record { fields, .. } => pending.extend(fields.values()),
            ResourceValue::Map(entries) => pending.extend(entries.values().flat_map(|entry| [&entry.key, &entry.value])),
            _ => {},
        }
    }
    false
}

pub(super) fn encode_paused_registered_resource(value: &ResourceValue) -> Result<ResourceValue, ResumeFailure> {
    let length = value.canonical_byte_length(2_000_000, 1_000_000).ok_or(ResumeFailure::LimitExceeded)?;
    let mut bytes = Vec::with_capacity(length);
    value.encode_canon(&mut bytes);
    let bytes=crate::unit_wire::display_intent::seal_paused_registered_value(value,bytes)?;
    Ok(ResourceValue::Bytes(ddonirang_core::bytes::ByteSequence::new(bytes)))
}

fn paused_text(value: impl Into<String>) -> ResourceValue { ResourceValue::String(value.into()) }
fn paused_row(kind: &str, content: ResourceValue) -> ResourceValue {
    ResourceValue::List(vec![paused_text(kind), content])
}
fn paused_fields<K: ToString>(keys: Vec<K>, values: Vec<ResourceValue>) -> ResourceValue {
    ResourceValue::List(keys.into_iter().zip(values).map(|(key, value)|
        ResourceValue::List(vec![paused_text(key.to_string()), value])).collect())
}
pub(super) fn read_paused_fields<K: Ord>(value: &ResourceValue, read_key: impl Fn(&str) -> Result<K, ResumeFailure>)
    -> Result<(Vec<K>, Vec<&ResourceValue>), ResumeFailure>
{
    let ResourceValue::List(fields) = value else { return Err(ResumeFailure::InvalidInput); };
    let mut keys = Vec::with_capacity(fields.len());
    let mut values = Vec::with_capacity(fields.len());
    for field in fields {
        let ResourceValue::List(pair) = field else { return Err(ResumeFailure::InvalidInput); };
        let [ResourceValue::String(key), value] = pair.as_slice() else { return Err(ResumeFailure::InvalidInput); };
        let key = read_key(key)?;
        if keys.last().is_some_and(|previous| previous >= &key) { return Err(ResumeFailure::InvalidInput); }
        keys.push(key);
        values.push(value);
    }
    Ok((keys, values))
}
fn paused_number(value: &str) -> Result<u64, ResumeFailure> {
    value.parse::<u64>().ok().filter(|n| n.to_string() == value).ok_or(ResumeFailure::InvalidInput)
}

fn save_lambda_target(lambda: &ddonirang_lang::runtime::LambdaValue) -> Result<ResourceValue, ResumeFailure> {
    use super::evaluation_context::encode_scope_type;
    Ok(match (&lambda.anonymous_target, &lambda.named_target) {
        (Some(target), None) => ResourceValue::List(vec![paused_text("anonymous"),
            paused_text(target.source_identity()), encode_scope_type(target.function_type())?]),
        (None, Some(target)) => ResourceValue::List(vec![paused_text("named"), paused_text(target.source_identity()),
            encode_scope_type(target.function_type())?, paused_text(target.definition().id.to_string())]),
        (None, None) => ResourceValue::None,
        _ => return Err(ResumeFailure::InvalidInput),
    })
}

fn lambda_paused_parts(parts: &[ResourceValue])
    -> Result<(&[ResourceValue], &ResourceValue, &ResourceValue, Option<&ResourceValue>), ResumeFailure> {
    match parts {
        [_, _, _, _, captured, sources] => Ok((&parts[..4], captured, sources, None)),
        [_, _, _, _, captured, sources, storage] => Ok((&parts[..4], captured, sources, Some(storage))),
        _ => Err(ResumeFailure::InvalidInput),
    }
}

fn decode_captured_storage(
    program: &super::DdnProgram, body: u64, named: bool, storage: Option<&ResourceValue>, names: &[String],
) -> Result<BTreeMap<String, StorageProducer>, ResumeFailure> {
    use super::evaluation_context::{broad_storage_binding, storage_producer_valid};
    let Some(storage) = storage else { return Ok(BTreeMap::new()); };
    if named { return Err(ResumeFailure::CustodyConflict); }
    let plan = program.numeric_constraint_plan.as_ref().ok_or(ResumeFailure::CustodyConflict)?;
    let bindings = plan.lambda_capture_bindings.get(&body).ok_or(ResumeFailure::CustodyConflict)?;
    let (keys, values) = read_paused_fields(storage, |name| Ok(name.to_owned()))?;
    if keys.is_empty() { return Err(ResumeFailure::InvalidInput); }
    let mut producers = BTreeMap::new();
    for (name, encoded) in keys.into_iter().zip(values) {
        let kind = bindings.get(&name).and_then(|owner| plan.bindings.get(owner))
            .ok_or(ResumeFailure::CustodyConflict)?;
        if names.binary_search(&name).is_err() || !broad_storage_binding(program, kind) {
            return Err(ResumeFailure::CustodyConflict);
        }
        let ResourceValue::Bytes(bytes) = encoded else { return Err(ResumeFailure::InvalidInput); };
        let producer = serde_json::from_slice(bytes.as_slice()).map_err(|_| ResumeFailure::InvalidInput)?;
        if !storage_producer_valid(program, &producer) { return Err(ResumeFailure::CustodyConflict); }
        producers.insert(name, producer);
    }
    Ok(producers)
}

fn save_captured_storage(lambda: &ddonirang_lang::runtime::LambdaValue) -> Result<Option<ResourceValue>, ResumeFailure> {
    if lambda.captured_storage.is_empty() { return Ok(None); }
    let mut keys = Vec::with_capacity(lambda.captured_storage.len());
    let mut bytes = Vec::with_capacity(lambda.captured_storage.len());
    for (name, producer) in lambda.captured_storage.iter() {
        if !lambda.captured.contains_key(name) { return Err(ResumeFailure::CustodyConflict); }
        keys.push(name.clone());
        let encoded = serde_json::to_vec(producer).map_err(|_| ResumeFailure::InvalidInput)?;
        bytes.push(ResourceValue::Bytes(ddonirang_core::bytes::ByteSequence::new(encoded)));
    }
    Ok(Some(paused_fields(keys, bytes)))
}

/// Match source types and source-bound function captures to the paused
/// wrapper. Both the declared role and the actual capture proof contribute;
/// the explicit jobs keep nested capture traversal off the language stack.
pub(super) fn paused_integer_positions<'a>(program: &'a super::DdnProgram, saved: &'a ResourceValue,
    kind: Option<&'a ddonirang_core::platform::RecordFieldType>) -> BTreeSet<usize> {
    paused_integer_positions_impl(program, saved, kind, true)
}

fn paused_integer_positions_impl<'a>(program: &'a super::DdnProgram, saved: &'a ResourceValue,
    kind: Option<&'a ddonirang_core::platform::RecordFieldType>, include_capture_storage: bool) -> BTreeSet<usize> {
    use ddonirang_core::platform::RecordFieldType as Type;
    use super::evaluation_context::{StorageLeaf, visit_storage_producer_leaves};
    use std::sync::Arc;
    enum Job<'a> {
        Value(&'a ResourceValue, Option<Arc<Type>>, bool),
        Captured(&'a ResourceValue, Option<Arc<Type>>, Vec<StorageLeaf<'a>>),
    }
    let plan = program.numeric_constraint_plan.as_ref();
    let share = |kind: &Type| Arc::new(kind.clone());
    let mut pending = vec![Job::Value(saved, kind.map(share), false)];
    let mut offset = 0;
    let mut positions = BTreeSet::new();
    while let Some(job) = pending.pop() {
        let (saved, kind, raw) = match job {
            Job::Value(saved, kind, raw) => (saved, kind, raw),
            Job::Captured(saved, kind, leaves) => {
                // Static fields still own their original roles. This inner
                // pass runs without dynamic proofs, keeping call depth fixed.
                positions.extend(paused_integer_positions_impl(program, saved, kind.as_deref(), false)
                    .into_iter().map(|position| offset + position));
                pending.extend(leaves.into_iter().rev().map(|leaf|
                    Job::Value(leaf.saved, leaf.kind.map(Arc::new), leaf.raw)));
                continue;
            }
        };
        if raw {
            let (count, found) = saved.saved_small_integer_layout_with_records(kind.as_deref(), |fields| record_schema_declared(program, fields));
            positions.extend(found.into_iter().map(|position| offset + position));
            offset += count;
            continue;
        }
        let wrapper = match saved {
            ResourceValue::List(row) => match row.as_slice() {
                [ResourceValue::String(tag), content] => Some((tag.as_str(), content)),
                _ => None,
            },
            _ => None,
        };
        match wrapper {
            Some(("value", content)) => {
                let (count, found) = content.saved_small_integer_layout_with_records(kind.as_deref(), |fields| record_schema_declared(program, fields));
                positions.extend(found.into_iter().map(|position| offset + position));
                offset += count;
            }
            Some(("list", ResourceValue::List(items))) => {
                let element = match kind.as_deref() { Some(Type::Applied { name, args }) if name == "차림" && args.len() == 1 => Some(share(&args[0])), _ => None };
                pending.extend(items.iter().rev().map(|item| Job::Value(item, element.clone(), false)));
            }
            Some(("tuple", ResourceValue::List(items))) => {
                let types = match kind.as_deref() { Some(Type::Tuple { items: types }) if items.len() == types.len() => Some(types), _ => None };
                pending.extend(items.iter().enumerate().rev().map(|(index, item)| Job::Value(item, types.map(|types| share(&types[index])), false)));
            }
            Some(("set", items)) => {
                let element = match kind.as_deref() { Some(Type::Applied { name, args }) if name == "모음" && args.len() == 1 => Some(share(&args[0])), _ => None };
                if let Ok((_, values)) = read_paused_fields(items, |name| Ok(name.to_owned())) {
                    pending.extend(values.into_iter().rev().map(|item| Job::Value(item, element.clone(), false)));
                } else { offset += saved.saved_small_integer_layout(None).0; }
            }
            Some(("map", items)) => {
                let types = match kind.as_deref() { Some(Type::Applied { name, args }) if name == "짝맞춤" && args.len() == 2 => Some(args), _ => None };
                let entries = read_paused_fields(items, |name| Ok(name.to_owned())).ok().and_then(|(_, values)| {
                    values.into_iter().map(|pair| match pair {
                        ResourceValue::List(pair) => match pair.as_slice() { [key, value] => Some((key, value)), _ => None },
                        _ => None,
                    }).collect::<Option<Vec<_>>>()
                });
                if let Some(entries) = entries {
                    let key_kind = types.map(|types| share(&types[0]));
                    let value_kind = types.map(|types| share(&types[1]));
                    for (key, value) in entries.into_iter().rev() {
                        pending.push(Job::Value(value, value_kind.clone(), false));
                        pending.push(Job::Value(key, key_kind.clone(), false));
                    }
                } else { offset += saved.saved_small_integer_layout(None).0; }
            }
            Some(("pack", fields)) => {
                let types = match kind.as_deref() { Some(Type::Record { fields }) => Some(fields), _ => None };
                if let Ok((names, values)) = read_paused_fields(fields, |name| Ok(name.to_owned())) {
                    pending.extend(names.into_iter().zip(values).rev().map(|(name, value)| Job::Value(value, types.and_then(|types| types.get(&name)).map(share), false)));
                } else { offset += saved.saved_small_integer_layout(None).0; }
            }
            Some(("sum", ResourceValue::List(parts))) => {
                if let [ResourceValue::String(owner), ResourceValue::String(branch), fields] = parts.as_slice() {
                    if let Ok((names, values)) = read_paused_fields(fields, |name| Ok(name.to_owned())) {
                        let schema = paused_sum_schema(program, owner, branch).ok().flatten().filter(|pins| pins.len() == names.len() && pins.iter().all(|pin| names.contains(&pin.binder)));
                        for (name, value) in names.into_iter().zip(values).rev() {
                            let kind = schema.as_ref().and_then(|pins| pins.iter().find(|pin| pin.binder == name))
                                .and_then(|pin| ddonirang_lang::runtime::record_type_identity(&pin.type_ref, &program.record_schemas).ok());
                            pending.push(Job::Value(value, kind.map(Arc::new), false));
                        }
                        continue;
                    }
                }
                offset += saved.saved_small_integer_layout(None).0;
            }
            Some(("registered-record", ResourceValue::List(parts))) => {
                if let [ResourceValue::Bytes(bytes), fields] = parts.as_slice() {
                    if let Ok((names, values)) = read_paused_fields(fields, |name| Ok(name.to_owned())) {
                        let schema = crate::unit_wire::decode_recorded_field_type(bytes.as_slice()).ok();
                        let types = match schema.as_ref() {
                            Some(Type::Record { fields }) if fields.keys().eq(names.iter()) && record_schema_declared(program, fields) => Some(fields),
                            _ => None,
                        };
                        pending.extend(names.into_iter().zip(values).rev().map(|(name, value)|
                            Job::Value(value, types.and_then(|types| types.get(&name)).map(share), false)));
                        continue;
                    }
                }
                offset += saved.saved_small_integer_layout(None).0;
            }
            Some(("lambda", ResourceValue::List(parts))) => {
                if let Ok((metadata, captures, sources, storage)) = lambda_paused_parts(parts) {
                    let [ResourceValue::String(_), ResourceValue::String(_), ResourceValue::String(body), target] = metadata
                        else { offset += saved.saved_small_integer_layout(None).0; continue; };
                    let root = match target {
                        ResourceValue::None => paused_number(body).ok().map(|id| (id, false)),
                        ResourceValue::List(parts) => match parts.as_slice() {
                            [ResourceValue::String(tag), ResourceValue::String(identity), _] if tag == "anonymous" && identity == &program.source_identity => paused_number(body).ok().map(|id| (id, false)),
                            [ResourceValue::String(tag), ResourceValue::String(identity), _, ResourceValue::String(id)] if tag == "named" && identity == &program.source_identity => paused_number(id).ok().map(|id| (id, true)),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let (Some((root, named)), Ok((names, values)), Ok((ids, source_values))) = (root,
                        read_paused_fields(captures, |name| Ok(name.to_owned())), read_paused_fields(sources, paused_number)) {
                        // Source captures are sealed by the checked graph as
                        // exact declaration IDs, direct captures by this body.
                        let direct = plan.filter(|_| !named).and_then(|plan| plan.lambda_capture_types.get(&root));
                        let allowed = plan.and_then(|plan| plan.function_graphs.get(root)).map(|graph| graph.globals().map(|binding| binding.declaration).collect::<BTreeSet<_>>());
                        let captured_storage = if include_capture_storage {
                            match decode_captured_storage(program, root, named, storage, &names) {
                                Ok(producers) => producers,
                                Err(_) => { offset += saved.saved_small_integer_layout(None).0; continue; }
                            }
                        } else { BTreeMap::new() };
                        let mut capture_jobs = Vec::with_capacity(names.len());
                        let mut invalid = false;
                        for (name, value) in names.into_iter().zip(values) {
                            let kind = direct.and_then(|types| types.get(&name)).map(share);
                            if let Some(producer) = captured_storage.get(&name) {
                                let mut leaves = Vec::new();
                                if visit_storage_producer_leaves(program, value, producer, |leaf| leaves.push(leaf)).is_err() {
                                    invalid = true;
                                    break;
                                }
                                capture_jobs.push(Job::Captured(value, kind, leaves));
                            } else {
                                capture_jobs.push(Job::Value(value, kind, false));
                            }
                        }
                        if invalid { offset += saved.saved_small_integer_layout(None).0; continue; }
                        for (id, value) in ids.into_iter().zip(source_values).rev() {
                            let kind = plan.filter(|_| allowed.as_ref().is_some_and(|allowed| allowed.contains(&id))).and_then(|plan| plan.lambda_source_types.get(&id));
                            pending.push(Job::Value(value, kind.map(share), false));
                        }
                        pending.extend(capture_jobs.into_iter().rev());
                        offset += target.saved_small_integer_layout(None).0;
                        continue;
                    }
                }
                offset += saved.saved_small_integer_layout(None).0;
            }
            // Other unproven wrappers still contribute their physical ordinals.
            _ => offset += saved.saved_small_integer_layout(None).0,
        }
    }
    positions
}

pub(super) fn save_paused_runtime_value(value: &Value) -> Result<ResourceValue, ResumeFailure> {
    enum Job<'a> {
        Value(&'a Value),
        Sequence(&'static str, usize),
        Pack(Vec<String>),
        Set(Vec<String>),
        Map(Vec<String>),
        Sum(&'a str, &'a str, Vec<String>),
        Lambda(&'a ddonirang_lang::runtime::LambdaValue, Vec<String>, Vec<u64>),
        RegisteredRecord(&'a BTreeMap<String, ddonirang_core::platform::RecordFieldType>, Vec<String>),
    }
    let mut pending = vec![Job::Value(value)];
    let mut built = Vec::new();
    while let Some(job) = pending.pop() {
        match job {
            Job::Value(Value::List(items)) => {
                pending.push(Job::Sequence("list", items.len()));
                pending.extend(items.iter().rev().map(Job::Value));
            }
            Job::Value(Value::Tuple(items)) => {
                pending.push(Job::Sequence("tuple", items.len()));
                pending.extend(items.iter().rev().map(Job::Value));
            }
            Job::Value(Value::Pack(fields)) => {
                pending.push(Job::Pack(fields.keys().cloned().collect()));
                pending.extend(fields.values().rev().map(Job::Value));
            }
            Job::Value(Value::Set(fields)) => {
                pending.push(Job::Set(fields.keys().cloned().collect()));
                pending.extend(fields.values().rev().map(Job::Value));
            }
            Job::Value(Value::Map(fields)) => {
                pending.push(Job::Map(fields.keys().cloned().collect()));
                for entry in fields.values().rev() {
                    pending.push(Job::Value(&entry.value));
                    pending.push(Job::Value(&entry.key));
                }
            }
            Job::Value(Value::SumBranch { owner, branch, payload }) => {
                pending.push(Job::Sum(owner, branch, payload.keys().cloned().collect()));
                pending.extend(payload.values().rev().map(Job::Value));
            }
            Job::Value(Value::String(value)) => {
                // The string carrier preserves UTF-8 bytes exactly. Avoid a
                // second full string just to check the round trip at a pause.
                let mut text = String::new();
                text.try_reserve_exact(value.len()).map_err(|_| ResumeFailure::LimitExceeded)?;
                text.push_str(value);
                built.push(paused_row("value", ResourceValue::String(text)));
            }
            Job::Value(Value::Template(template)) => {
                built.push(paused_row("template", ResourceValue::List(vec![paused_text(&template.raw),
                    template.tag.as_ref().map_or(ResourceValue::None, paused_text)])));
            }
            Job::Value(Value::ProgressionRange(range)) => {
                let (start, end, step) = range.bounds();
                built.push(paused_row("range", ResourceValue::List(vec![
                    paused_text(start.to_string()), paused_text(end.to_string()), paused_text(step.to_string()),
                ])));
            }
            Job::Value(Value::Assertion(assertion)) => {
                // A committed assertion stores canonical text. A live source
                // assertion must also retain its authored body for evaluation.
                if extract_assertion_body_source(&assertion.canon).as_ref() == Some(&assertion.body_source) {
                    built.push(paused_row("value", assertion_resource_value(assertion)));
                } else {
                    built.push(paused_row("assertion", ResourceValue::List(vec![
                        paused_text(&assertion.body_source), paused_text(&assertion.canon),
                    ])));
                }
            }
            Job::Value(Value::Lambda(lambda)) => {
                let mut keys = lambda.captured.keys().cloned().collect::<Vec<_>>();
                keys.sort();
                let ids = lambda.captured_sources.keys().copied().collect();
                pending.push(Job::Lambda(lambda, keys.clone(), ids));
                pending.extend(lambda.captured_sources.values().rev().map(Job::Value));
                pending.extend(keys.iter().rev().map(|key| Job::Value(&lambda.captured[key])));
            }
            Job::Value(Value::FrozenSubjectViewV1(view)) => {
                let payload = ResourceValue::SubjectPayloadV1(view.subject_table().clone());
                built.push(paused_row("subject-view", encode_paused_registered_resource(&payload)?));
            }
            Job::Value(value) => {
                if let Some(saved) = super::paused_view::save(value)? {
                    built.push(paused_row("bogae", saved));
                    continue;
                }
                let saved = resource_value_from_frame_value(value).or_else(|error| {
                    if let Value::Record { field_types, .. } = value {
                        // A record owns its field types even in a local frame.
                        // The existing typed value codec can preserve its tuples.
                        let kind = ddonirang_core::platform::RecordFieldType::Record { fields: field_types.clone() };
                        resource_value_from_typed_value(value, &kind)
                    } else {
                        Err(error)
                    }
                });
                if let Value::Record { field_types, fields } = value {
                    if saved.as_ref().map_or(true, paused_resource_requires_registration) {
                        if !field_types.keys().eq(fields.keys()) { return Err(ResumeFailure::InvalidInput); }
                        pending.push(Job::RegisteredRecord(field_types, fields.keys().cloned().collect()));
                        pending.extend(fields.values().rev().map(Job::Value));
                        continue;
                    }
                }
                let saved = saved.map_err(|_| ResumeFailure::InvalidInput)?;
                let restored = try_value_from_resource_value(&saved).map_err(|_| ResumeFailure::InvalidInput)?;
                if &restored != value { return Err(ResumeFailure::InvalidInput); }
                if paused_resource_requires_registration(&saved) {
                    built.push(paused_row("registered-value", encode_paused_registered_resource(&saved)?));
                } else {
                    built.push(paused_row("value", saved));
                }
            }
            Job::Sequence(kind, len) => {
                let values = built.split_off(built.len() - len);
                built.push(paused_row(kind, ResourceValue::List(values)));
            }
            Job::Pack(keys) => {
                let values = built.split_off(built.len() - keys.len());
                built.push(paused_row("pack", paused_fields(keys, values)));
            }
            Job::Set(keys) => {
                let values = built.split_off(built.len() - keys.len());
                built.push(paused_row("set", paused_fields(keys, values)));
            }
            Job::Map(keys) => {
                let values = built.split_off(built.len() - keys.len() * 2);
                let mut values = values.into_iter();
                let entries = keys.into_iter().map(|key| {
                    ResourceValue::List(vec![paused_text(key), ResourceValue::List(vec![
                        values.next().expect("saved map key"), values.next().expect("saved map value")])])
                }).collect();
                built.push(paused_row("map", ResourceValue::List(entries)));
            }
            Job::Sum(owner, branch, keys) => {
                let values = built.split_off(built.len() - keys.len());
                built.push(paused_row("sum", ResourceValue::List(vec![paused_text(owner), paused_text(branch), paused_fields(keys, values)])));
            }
            Job::RegisteredRecord(types, keys) => {
                let schema = ddonirang_core::platform::RecordFieldType::Record { fields: types.clone() };
                let (length, _) = schema.canonical_measure(4096, 1_000_000).ok_or(ResumeFailure::LimitExceeded)?;
                let mut bytes = Vec::with_capacity(length);
                schema.encode_canon(&mut bytes);
                let values = built.split_off(built.len() - keys.len());
                built.push(paused_row("registered-record", ResourceValue::List(vec![
                    ResourceValue::Bytes(ddonirang_core::bytes::ByteSequence::new(bytes)), paused_fields(keys, values),
                ])));
            }
            Job::Lambda(lambda, keys, ids) => {
                let sources = built.split_off(built.len() - ids.len());
                let captured = built.split_off(built.len() - keys.len());
                let mut parts = vec![paused_text(lambda.id.to_string()),
                    paused_text(&lambda.param), paused_text(lambda.body.id.to_string()), save_lambda_target(lambda)?,
                    paused_fields(keys, captured), paused_fields(ids, sources)];
                if let Some(storage) = save_captured_storage(lambda)? { parts.push(storage); }
                built.push(paused_row("lambda", ResourceValue::List(parts)));
            }
        }
    }
    built.pop().ok_or(ResumeFailure::InvalidInput)
}

// Resolve the sum payload once by the exact source owner and branch. Both role
// counting and reopening use this contract, including applied builtin owners.
fn paused_sum_schema(program: &super::DdnProgram, owner: &str, branch: &str)
    -> Result<Option<Vec<ddonirang_lang::SumBranchPayload>>, ResumeFailure>
{
    use ddonirang_lang::sum_owner::{resolve_applied_sum_owner, resolve_named_builtin_sum_owner, RNG_STATE};
    let mut declarations = program.program.root_stmts.iter().filter_map(|stmt| match stmt {
        ddonirang_lang::Stmt::SumDefinition { name, branches, .. } if name == owner => Some(branches),
        _ => None,
    });
    let schema = if let Some(branches) = declarations.next() {
        if declarations.next().is_some() { return Err(ResumeFailure::CustodyConflict); }
        branches.iter().find(|decl| decl.name == branch).map(|decl| decl.payload.clone())
    } else {
        if owner == RNG_STATE { return Ok(None); }
        let resolved = if let Some(builtin) = resolve_named_builtin_sum_owner(owner) { builtin } else {
            let tokens = Lexer::new(owner).tokenize().map_err(|_| ResumeFailure::InvalidInput)?;
            let (kind, _) = ddonirang_lang::Parser::parse_type_reference_prefix(owner, tokens).map_err(|_| ResumeFailure::InvalidInput)?;
            resolve_applied_sum_owner(&kind, ddonirang_lang::Span::new(0, 0)).map_err(|_| ResumeFailure::InvalidInput)?
        };
        if resolved.key != owner { return Err(ResumeFailure::CustodyConflict); }
        resolved.branches.into_iter().find(|decl| decl.name == branch).map(|decl| decl.payload)
    }.ok_or(ResumeFailure::CustodyConflict)?;
    Ok(Some(schema))
}

fn restore_sum(owner: &str, branch: &str, payload: BTreeMap<String, Value>, program: &super::DdnProgram)
    -> Result<Value, ResumeFailure>
{
    let value = Value::SumBranch { owner: owner.into(), branch: branch.into(), payload: payload.into() };
    let Value::SumBranch { payload, .. } = &value else { unreachable!() };
    let Some(schema) = paused_sum_schema(program, owner, branch)? else {
        return super::deterministic_random::validate_paused_state(&value).then_some(value).ok_or(ResumeFailure::InvalidInput);
    };
    if schema.len() != payload.len() || schema.iter().any(|pin| payload.get(&pin.binder)
        .is_none_or(|value| program.check_value_type(value, &pin.type_ref).is_err())) {
        return Err(ResumeFailure::CustodyConflict);
    }
    Ok(value)
}

fn restore_lambda(metadata: &[ResourceValue], captured: std::collections::HashMap<String, Value>,
    captured_sources: BTreeMap<u64, Value>, captured_storage: BTreeMap<String, StorageProducer>,
    program: &super::DdnProgram, index: &super::slice_source::SliceSource<'_>,
) -> Result<Value, ResumeFailure> {
    use ddonirang_lang::{ExprKind, SourceEpoch};
    use ddonirang_lang::runtime::{AnonymousFunctionTarget, LambdaValue, NamedFunctionTarget};
    use super::evaluation_context::decode_scope_type;
    use super::expression_execution::anonymous_capture_data_allowed;
    use std::sync::Arc;
    let [ResourceValue::String(id), ResourceValue::String(param), ResourceValue::String(body_id), target] = metadata else {
        return Err(ResumeFailure::InvalidInput);
    };
    if program.program.source_epoch != SourceEpoch::V25 { return Err(ResumeFailure::UnsupportedDurability); }
    let id = paused_number(id)?;
    if id == 0 || id == u64::MAX { return Err(ResumeFailure::InvalidInput); }
    let body_id = paused_number(body_id)?;
    let body = index.expression(body_id).ok_or(ResumeFailure::CustodyConflict)?;
    let (anonymous_target, named_target, root) = match target {
        ResourceValue::List(parts) if matches!(parts.first(), Some(ResourceValue::String(kind)) if kind == "named") => {
            let [_, ResourceValue::String(identity), kind, ResourceValue::String(definition_id)] = parts.as_slice() else { return Err(ResumeFailure::InvalidInput); };
            let ExprKind::Var(name) = &body.kind else { return Err(ResumeFailure::CustodyConflict); };
            if identity != &program.source_identity || !captured.is_empty() { return Err(ResumeFailure::CustodyConflict); }
            let kind = decode_scope_type(kind)?;
            let target = NamedFunctionTarget::from_expected(&program.program, identity, name, &kind).map_err(|_| ResumeFailure::CustodyConflict)?;
            let definition = target.definition();
            let root = paused_number(definition_id)?;
            if definition.id != root || definition.params.iter().map(|pin| pin.pin_name.as_str()).collect::<Vec<_>>().join(",") != *param {
                return Err(ResumeFailure::CustodyConflict);
            }
            if definition.body.is_some() && program.numeric_constraint_plan.as_ref().and_then(|plan| plan.function_graphs.get(root)).is_none() {
                return Err(ResumeFailure::CustodyConflict);
            }
            (None, Some(Arc::new(target)), root)
        }
        ResourceValue::None | ResourceValue::List(_) => {
            let literal = index.anonymous_literal(body_id, param).ok_or(ResumeFailure::CustodyConflict)?;
            let bound = param.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
            let mut free = std::collections::HashSet::new();
            crate::source_analysis::anonymous_capture_free_names(body, &bound, &mut free).map_err(|_| ResumeFailure::CustodyConflict)?;
            if let Some(plan) = program.numeric_constraint_plan.as_ref() {
                free.extend(crate::source_analysis::applied_free_names(body, &bound, |site, _| plan.value_applications.contains_key(&site))
                    .map_err(|_| ResumeFailure::CustodyConflict)?);
            }
            if free.len() != captured.len() || free.iter().any(|name| !captured.contains_key(name)) {
                return Err(ResumeFailure::CustodyConflict);
            }
            let (_, calls) = crate::source_analysis::function_expression_inventory(body, &bound).map_err(|_| ResumeFailure::CustodyConflict)?;
            if !calls.is_empty() && program.numeric_constraint_plan.as_ref().and_then(|plan| plan.function_graphs.get(body_id)).is_none() {
                return Err(ResumeFailure::CustodyConflict);
            }
            let typed = match target {
                ResourceValue::None => None,
                ResourceValue::List(parts) => {
                    let [ResourceValue::String(kind), ResourceValue::String(identity), expected] = parts.as_slice() else { return Err(ResumeFailure::InvalidInput); };
                    if kind != "anonymous" || identity != &program.source_identity { return Err(ResumeFailure::CustodyConflict); }
                    let expected = decode_scope_type(expected)?;
                    Some(Arc::new(AnonymousFunctionTarget::from_expected(identity, literal, &expected).map_err(|_| ResumeFailure::CustodyConflict)?))
                }
                _ => unreachable!(),
            };
            (typed, None, body_id)
        }
        _ => return Err(ResumeFailure::InvalidInput),
    };
    let graph = program.numeric_constraint_plan.as_ref().and_then(|plan| plan.function_graphs.get(root));
    let valid_sources = match graph {
        Some(graph) => {
            graph.globals().count() == captured_sources.len() && graph.globals().all(|binding|
                captured_sources.get(&binding.declaration).is_some_and(|value|
                    ddonirang_lang::runtime::check_value_type(value, &binding.kind).is_ok()))
        }
        None => captured_sources.is_empty(),
    };
    if !valid_sources || !captured.values().chain(captured_sources.values()).all(anonymous_capture_data_allowed) {
        return Err(ResumeFailure::CustodyConflict);
    }
    Ok(Value::Lambda(LambdaValue { id, param: param.clone(), body: body.clone(), captured,
        captured_sources: Arc::new(captured_sources), captured_storage:Arc::new(captured_storage), anonymous_target, named_target }))
}

pub(super) fn record_schema_matches(program: &super::DdnProgram, name: &str,
    expected: &BTreeMap<String, ddonirang_core::platform::RecordFieldType>) -> bool {
    use ddonirang_core::platform::RecordFieldType as R;
    ddonirang_lang::runtime::record_type_identity(&ddonirang_lang::ast::TypeRef::Named(name.to_owned()), &program.record_schemas)
        .is_ok_and(|identity| matches!(&identity, R::Record { fields } if fields == expected))
}

pub(super) fn record_schema_declared(program: &super::DdnProgram, expected: &BTreeMap<String, ddonirang_core::platform::RecordFieldType>) -> bool {
    program.record_schemas.keys().any(|name| record_schema_matches(program, name, expected))
}

fn restore_registered_record(
    fields: BTreeMap<String, Value>, field_types: BTreeMap<String, ddonirang_core::platform::RecordFieldType>,
    program: &super::DdnProgram,
) -> Result<Value, ResumeFailure> {
    if !field_types.keys().eq(fields.keys()) { return Err(ResumeFailure::InvalidInput); }
    let admitted = program.record_schemas.iter().any(|(name, types)| {
        record_schema_matches(program, name, &field_types)
            && types.keys().eq(fields.keys())
            && fields.iter().all(|(name, value)| program.check_value_type(value, &types[name]).is_ok())
    });
    if !admitted { return Err(ResumeFailure::CustodyConflict); }
    Ok(Value::Record { field_types, fields })
}

pub(super) fn restore_paused_runtime_value_with_source(
    value: &ResourceValue, source: super::paused_view::PausedViewSource<'_>,
) -> Result<Value, ResumeFailure> {
    enum Job<'a> {
        Value(&'a ResourceValue),
        Sequence(bool, usize),
        Pack(Vec<String>),
        Set(Vec<String>),
        Map(Vec<String>),
        Sum(&'a str, &'a str, Vec<String>),
        Lambda(&'a [ResourceValue], Vec<String>, Vec<u64>, BTreeMap<String, StorageProducer>),
        RegisteredRecord(BTreeMap<String, ddonirang_core::platform::RecordFieldType>, Vec<String>),
    }
    let mut pending = vec![Job::Value(value)];
    let mut built = Vec::new();
    let mut index = None;
    while let Some(job) = pending.pop() {
        match job {
            Job::Value(ResourceValue::List(fields)) => {
                let [ResourceValue::String(kind), content] = fields.as_slice() else { return Err(ResumeFailure::InvalidInput); };
                match (kind.as_str(), content) {
                    ("list" | "tuple", ResourceValue::List(items)) => {
                        pending.push(Job::Sequence(kind == "tuple", items.len()));
                        pending.extend(items.iter().rev().map(Job::Value));
                    }
                    ("pack" | "set", value) => {
                        let (keys, values) = read_paused_fields(value, |key| Ok(key.to_owned()))?;
                        pending.push(if kind == "pack" { Job::Pack(keys) } else { Job::Set(keys) });
                        pending.extend(values.into_iter().rev().map(Job::Value));
                    }
                    ("map", value) => {
                        let (keys, entries) = read_paused_fields(value, |key| Ok(key.to_owned()))?;
                        pending.push(Job::Map(keys));
                        for entry in entries.into_iter().rev() {
                            let ResourceValue::List(pair) = entry else { return Err(ResumeFailure::InvalidInput); };
                            let [key,value] = pair.as_slice() else { return Err(ResumeFailure::InvalidInput); };
                            pending.push(Job::Value(value));
                            pending.push(Job::Value(key));
                        }
                    }
                    ("sum", ResourceValue::List(parts)) => {
                        let [ResourceValue::String(owner), ResourceValue::String(branch), payload] = parts.as_slice() else { return Err(ResumeFailure::InvalidInput); };
                        let (keys, values) = read_paused_fields(payload, |key| Ok(key.to_owned()))?;
                        pending.push(Job::Sum(owner, branch, keys));
                        pending.extend(values.into_iter().rev().map(Job::Value));
                    }
                    ("template", ResourceValue::List(parts)) => {
                        let [ResourceValue::String(raw), tag] = parts.as_slice() else { return Err(ResumeFailure::InvalidInput); };
                        let tag = match tag { ResourceValue::None => None, ResourceValue::String(tag) => Some(tag.as_str()), _ => return Err(ResumeFailure::InvalidInput) };
                        let program = source.program.ok_or(ResumeFailure::UnsupportedDurability)?;
                        let index = index.get_or_insert_with(|| super::slice_source::SliceSource::new(&program.program));
                        let template = index.template(raw, tag).ok_or(ResumeFailure::CustodyConflict)?;
                        built.push(Value::Template(template.clone()));
                    }
                    ("range", ResourceValue::List(parts)) => {
                        let [ResourceValue::String(start), ResourceValue::String(end), ResourceValue::String(step)] = parts.as_slice() else {
                            return Err(ResumeFailure::InvalidInput);
                        };
                        let read = |text: &str| {
                            let number = text.parse::<i64>().map_err(|_| ResumeFailure::InvalidInput)?;
                            if number.to_string() != text { return Err(ResumeFailure::InvalidInput); }
                            Ok(number)
                        };
                        let range = ddonirang_lang::runtime::ProgressionRange::barunsu(read(start)?, read(end)?, read(step)?)
                            .map_err(|_| ResumeFailure::InvalidInput)?;
                        built.push(Value::ProgressionRange(range));
                    }
                    ("assertion", ResourceValue::List(parts)) => {
                        let [ResourceValue::String(body), ResourceValue::String(canon)] = parts.as_slice() else {
                            return Err(ResumeFailure::InvalidInput);
                        };
                        let program = source.program.ok_or(ResumeFailure::UnsupportedDurability)?;
                        let index = index.get_or_insert_with(|| super::slice_source::SliceSource::new(&program.program));
                        let assertion = index.assertion(body, canon).ok_or(ResumeFailure::CustodyConflict)?;
                        built.push(Value::Assertion(assertion.clone()));
                    }
                    ("lambda", ResourceValue::List(parts)) => {
                        let (metadata, captured, sources, storage) = lambda_paused_parts(parts)?;
                        let (keys, values) = read_paused_fields(captured, |key| Ok(key.to_owned()))?;
                        let (ids, source_values) = read_paused_fields(sources, paused_number)?;
                        let [_, _, ResourceValue::String(body), target] = metadata else { return Err(ResumeFailure::InvalidInput); };
                        let program = source.program.ok_or(ResumeFailure::UnsupportedDurability)?;
                        let named = matches!(target, ResourceValue::List(parts)
                            if matches!(parts.first(), Some(ResourceValue::String(tag)) if tag == "named"));
                        let producers = decode_captured_storage(program, paused_number(body)?, named, storage, &keys)?;
                        for (name, value) in keys.iter().zip(&values) {
                            if let Some(producer) = producers.get(name) {
                                super::evaluation_context::visit_storage_producer_leaves(program, value, producer, |_| {})?;
                            }
                        }
                        pending.push(Job::Lambda(metadata, keys, ids, producers));
                        pending.extend(source_values.into_iter().rev().map(Job::Value));
                        pending.extend(values.into_iter().rev().map(Job::Value));
                    }
                    ("registered-record", ResourceValue::List(parts)) => {
                        let [ResourceValue::Bytes(bytes), values] = parts.as_slice() else { return Err(ResumeFailure::InvalidInput); };
                        let mut schema = crate::unit_wire::decode_recorded_field_type(bytes.as_slice())?;
                        let ddonirang_core::platform::RecordFieldType::Record { fields } = &mut schema else { return Err(ResumeFailure::InvalidInput); };
                        let (keys, values) = read_paused_fields(values, |key| Ok(key.to_owned()))?;
                        pending.push(Job::RegisteredRecord(std::mem::take(fields), keys));
                        pending.extend(values.into_iter().rev().map(Job::Value));
                    }
                    ("subject-view", ResourceValue::Bytes(bytes)) => {
                        let stage = source.subject.ok_or(ResumeFailure::UnsupportedDurability)?;
                        built.push(stage.borrow().restore_paused_view(bytes.as_slice())?);
                    }
                    ("registered-value", ResourceValue::Bytes(bytes)) => {
                        let value = source.restore_registered_resource(bytes.as_slice())?;
                        if !paused_resource_requires_registration(&value) { return Err(ResumeFailure::InvalidInput); }
                        built.push(try_value_from_resource_value(&value).map_err(|_| ResumeFailure::InvalidInput)?);
                    }
                    ("bogae", value) => built.push(super::paused_view::restore(value, source)?),
                    ("value", value) => {
                        // Encoding always tags these execution containers explicitly.
                        let value = try_value_from_resource_value(value).map_err(|_| ResumeFailure::InvalidInput)?;
                        if matches!(value, Value::List(_) | Value::Tuple(_) | Value::Pack(_) | Value::Set(_) | Value::Map(_)) { return Err(ResumeFailure::InvalidInput); }
                        built.push(value);
                    }
                    _ => return Err(ResumeFailure::InvalidInput),
                }
            }
            Job::Value(_) => return Err(ResumeFailure::InvalidInput),
            Job::Sequence(tuple, len) => {
                let values = built.split_off(built.len() - len);
                built.push(if tuple { Value::Tuple(values) } else { Value::List(values) });
            }
            Job::Pack(keys) => {
                let values = built.split_off(built.len() - keys.len());
                built.push(Value::Pack(keys.into_iter().zip(values).collect()));
            }
            Job::Set(keys) => {
                let values = built.split_off(built.len() - keys.len());
                let fields: BTreeMap<_,_> = keys.into_iter().zip(values).collect();
                if fields.iter().any(|(key, value)| *key != value_canon(value)) { return Err(ResumeFailure::CustodyConflict); }
                built.push(Value::Set(fields));
            }
            Job::Map(keys) => {
                let values = built.split_off(built.len() - keys.len() * 2);
                let mut values = values.into_iter();
                let mut fields = BTreeMap::new();
                for key in keys {
                    let entry = MapEntry { key: values.next().ok_or(ResumeFailure::InvalidInput)?, value: values.next().ok_or(ResumeFailure::InvalidInput)? };
                    if key != map_key_canon(&entry.key) { return Err(ResumeFailure::CustodyConflict); }
                    fields.insert(key, entry);
                }
                built.push(Value::Map(fields));
            }
            Job::RegisteredRecord(types, keys) => {
                let values = built.split_off(built.len() - keys.len());
                let program = source.program.ok_or(ResumeFailure::UnsupportedDurability)?;
                built.push(restore_registered_record(keys.into_iter().zip(values).collect(), types, program)?);
            }
            Job::Sum(owner, branch, keys) => {
                let values = built.split_off(built.len() - keys.len());
                let program = source.program.ok_or(ResumeFailure::UnsupportedDurability)?;
                built.push(restore_sum(owner, branch, keys.into_iter().zip(values).collect(), program)?);
            }
            Job::Lambda(metadata, keys, ids, producers) => {
                let sources = built.split_off(built.len() - ids.len());
                let captured = built.split_off(built.len() - keys.len());
                let program = source.program.ok_or(ResumeFailure::UnsupportedDurability)?;
                let index = index.get_or_insert_with(|| super::slice_source::SliceSource::new(&program.program));
                built.push(restore_lambda(metadata, keys.into_iter().zip(captured).collect(),
                    ids.into_iter().zip(sources).collect(), producers, program, index)?);
            }
        }
    }
    built.pop().ok_or(ResumeFailure::InvalidInput)
}

fn resource_value_from_value_inner(value: &Value, frame_value: bool) -> Result<ResourceValue, EvalError> {
    enum Job<'a> {
        Value(&'a Value), List(usize), Set(Vec<String>), Map(Vec<String>), Pack(Vec<String>),
        Record(&'a BTreeMap<String, ddonirang_core::platform::RecordFieldType>, Vec<String>),
    }
    struct Built(Vec<ResourceValue>);
    impl Drop for Built {
        fn drop(&mut self) { for value in self.0.drain(..) { value.drop_stack_safe(); } }
    }
    let mut built = Built(Vec::new());
    let mut pending = vec![Job::Value(value)];
    while let Some(job) = pending.pop() {
        let value = match job {
            Job::Value(value) => value,
            Job::List(count) => {
                // A whole list already owns its finished buffer. Only a
                // nested list with earlier siblings needs a separate tail.
                let values = if count == built.0.len() {
                    std::mem::take(&mut built.0)
                } else {
                    built.0.split_off(built.0.len() - count)
                };
                built.0.push(ResourceValue::List(values)); continue;
            }
            Job::Set(keys) => {
                let values = built.0.split_off(built.0.len() - keys.len());
                built.0.push(ResourceValue::Set(keys.into_iter().zip(values).collect())); continue;
            }
            Job::Record(field_types, keys) => {
                let values = built.0.split_off(built.0.len() - keys.len());
                built.0.push(ResourceValue::Record { field_types: field_types.clone(), fields: keys.into_iter().zip(values).collect() }); continue;
            }
            Job::Map(keys) => {
                let values = built.0.split_off(built.0.len() - keys.len() * 2);
                let mut values = values.into_iter();
                let entries = keys.into_iter().map(|index| (index, ResourceMapEntry {
                    key: values.next().expect("map key"), value: values.next().expect("map value"),
                })).collect();
                built.0.push(ResourceValue::Map(entries)); continue;
            }
            Job::Pack(keys) => {
                let values = built.0.split_off(built.0.len() - keys.len());
                // Values the engine marks itself keep their existing saved rows.
                if !keys.iter().any(|key| key.starts_with("__")) {
                    built.0.push(ResourceValue::untyped_pack(keys.into_iter().zip(values).collect()));
                    continue;
                }
                let entries = keys.into_iter().zip(values).map(|(key, value)| {
                    let key = ResourceValue::String(key);
                    (key.canon_key(), ResourceMapEntry { key, value })
                }).collect();
                built.0.push(ResourceValue::Map(entries)); continue;
            }
        };
        let converted = match value {
        Value::SourceReadRef(_) => Err(super::source_snapshot_calls::reference_escape()),
        Value::FrozenSubjectViewV1(_) => Err("E_VC04_READ_SNAPSHOT_ESCAPE: 임자 읽기값에는 저장 형식이 없습니다".to_string().into()),
        Value::Tuple(_) => Err("E_TUPLE_PERSISTENCE_UNBOUND: 위치형 값꾸러미의 저장 계약이 결속되지 않았습니다".to_string().into()),
        Value::Record { field_types, fields } => {
            ddonirang_lang::runtime::validate_record_value(value).map_err(|detail|
                type_mismatch_error("묶음 복원", &detail.expected, &detail.actual))?;
            pending.push(Job::Record(field_types, fields.keys().cloned().collect()));
            pending.extend(fields.values().rev().map(Job::Value));
            continue;
        }
        Value::Tensor(value) => crate::unit_wire::tensor_to_resource(value).map_err(EvalError::from),
        Value::Rational(value) if frame_value => Ok(ResourceValue::RationalV1(value.clone())),
        Value::Integer(value) if frame_value => Ok(ResourceValue::IntegerV1(value.clone())),
        Value::ExactNumber(value) if frame_value => value.saved().cloned().map(ResourceValue::ExactNumberV1)
            .ok_or_else(|| "E_EXACT_STORAGE_UNSUPPORTED: 현재 저장 형식에는 이 복합 정확식을 담을 수 없습니다. 근삿값으로 담으려면 `(값 셈수로)`를 쓰고, 이름의 처음 값도 `(0) 셈수로`처럼 적으세요".to_string().into()),
        Value::ExactNumber(_) => Err("E_EXACT_NUMBER_SOURCE_TYPE_REQUIRED: 정확수 저장에는 원문에 결속된 씨가 필요합니다".to_string().into()),
        Value::Integer(_) => Err("E_INTEGER_SOURCE_TYPE_REQUIRED: 바른수 저장에는 원문에 결속된 씨가 필요합니다".to_string().into()),
        Value::Rational(_) => Err("E_RATIONAL_SOURCE_TYPE_REQUIRED: 나눔수 저장에는 원문에 결속된 씨가 필요합니다".to_string().into()),
        Value::None => Ok(ResourceValue::None),
        Value::Bool(value) => Ok(ResourceValue::Bool(*value)),
        Value::Fixed64(value) => Ok(ResourceValue::Fixed64(*value)),
        Value::Unit(value) => Ok(ResourceValue::Unit(*value)),
        Value::ExactUnit(value) => Ok(ResourceValue::ExactUnitV1(value.clone())),
        Value::Binary64(value) => Ok(ResourceValue::Binary64V1(*value)),
        Value::String(value) => Ok(ResourceValue::String(value.clone())),
        Value::RegisteredAtom(atom) => Ok(ResourceValue::RegisteredAtom(atom.clone())),
        Value::IdentityReference(value) => Ok(ResourceValue::IdentityReference(value.clone())),
        Value::NominalValueV1(value) => Ok(ResourceValue::NominalValueV1(value.clone())),
        Value::SubjectHandleV1(value) => Ok(ResourceValue::SubjectHandleV1(value.clone())),
        Value::Bytes(bytes) => Ok(ResourceValue::Bytes(bytes.clone())),
        Value::ResourceHandle(value) => Ok(ResourceValue::ResourceHandle(*value)),
        Value::List(items) => {
            pending.push(Job::List(items.len()));
            pending.extend(items.iter().rev().map(Job::Value));
            continue;
        }
        Value::Set(items) => {
            pending.push(Job::Set(items.keys().cloned().collect()));
            pending.extend(items.values().rev().map(Job::Value));
            continue;
        }
        Value::Map(entries) => {
            pending.push(Job::Map(entries.keys().cloned().collect()));
            for entry in entries.values().rev() {
                pending.push(Job::Value(&entry.value));
                pending.push(Job::Value(&entry.key));
            }
            continue;
        }
        Value::Pack(entries) => {
            pending.push(Job::Pack(entries.keys().cloned().collect()));
            pending.extend(entries.values().rev().map(Job::Value));
            continue;
        }
        Value::Assertion(assertion) => Ok(assertion_resource_value(assertion)),
        Value::StateMachine(machine) => Ok(state_machine_resource_value(machine)),
        Value::Formula(formula) => Ok(formula_resource_value(formula)),
        Value::Template(_) => Err("글무늬는 자원에 대입할 수 없습니다".to_string().into()),
        Value::Regex(_) => Err("정규식은 자원에 대입할 수 없습니다".to_string().into()),
        Value::Lambda(_) => Err("씨앗은 자원에 대입할 수 없습니다".to_string().into()),
        Value::SumBranch {..} => Err("고름씨나 맺음의 값은 아직 `채비`의 이름에 담을 수 없습니다. 참거짓이나 수, 글로 바꿔 담으세요".to_string().into()),
        Value::View(_) => Err("보기값은 세계 자원에 대입할 수 없습니다".to_string().into()),
        Value::SceneElement(_) | Value::Scene(_) | Value::SpaceScene(_) => Err("장면 값은 세계 자원에 대입할 수 없습니다".to_string().into()),
        Value::BogaeRelation(_) => Err("보개관계값은 세계 자원에 대입할 수 없습니다".to_string().into()),
        Value::BogaeComposition(_) => Err("보개짜임값은 세계 자원에 대입할 수 없습니다".to_string().into()),
        Value::TimePolicy(_) => Err("보개시간값은 세계 자원에 대입할 수 없습니다".to_string().into()),
        Value::ProgressionRange(_) => Err("범위값은 세계 자원에 대입할 수 없습니다".to_string().into()),
        }?;
        built.0.push(converted);
    }
    Ok(built.0.pop().expect("saved root"))
}

pub(super) fn public_observation_type(value: &Value) -> (&'static str, String) {
    match value {
        Value::SourceReadRef(_) => ("transient_source_read_ref", String::new()),
        Value::FrozenSubjectViewV1(_) => ("transient_subject_view",String::new()),
        Value::Rational(_) => ("rational_v1", String::new()),
        Value::Integer(_) => ("integer_v1", String::new()),
        Value::ExactNumber(value) => ("exact_number_v1", if value.dim().is_dimensionless() { String::new() } else { value.dim().format() }),
        Value::ExactUnit(value) => ("exact_unit_v1", value.dim().format()),
        Value::Binary64(value) => ("binary64_v1", value.canonical_unit().unwrap_or_default()),
        Value::SumBranch {..} => ("sum_branch",String::new()),
        Value::Tuple(_) => ("tuple", String::new()),
        Value::Tensor(_) => ("basic_tensor_v1", String::new()),
        Value::None => ("none", String::new()),
        Value::Bool(_) => ("bool", String::new()),
        Value::Fixed64(_) => ("fixed64", String::new()),
        Value::Unit(unit) => (
            "unit",
            unit.display_symbol()
                .map(str::to_string)
                .unwrap_or_else(|| unit.dim.format()),
        ),
        Value::String(_) => ("string", String::new()),
        Value::RegisteredAtom(_) => ("registered_atom_v1", String::new()),
        Value::IdentityReference(_) => ("identity_reference_v1",String::new()),
        Value::NominalValueV1(_) => ("nominal_value_v1",String::new()),
        Value::SubjectHandleV1(_) => ("subject_handle_v1",String::new()),
        Value::Bytes(_) => ("bytes", String::new()),
        Value::ResourceHandle(_) => ("resource_handle", String::new()),
        Value::List(_) => ("list", String::new()),
        Value::Set(_) => ("set", String::new()),
        Value::Map(_) => ("map", String::new()),
        Value::Pack(_) | Value::Record { .. } => ("pack", String::new()),
        Value::Assertion(_) => ("assertion", String::new()),
        Value::StateMachine(_) => ("state_machine", String::new()),
        Value::Formula(_) => ("formula", String::new()),
        Value::Template(_) => ("template", String::new()),
        Value::Regex(_) => ("regex", String::new()),
        Value::Lambda(_) => ("lambda", String::new()),
        Value::View(_) => ("view", String::new()),
        Value::SceneElement(_) => ("scene_element", String::new()),
        Value::Scene(_) | Value::SpaceScene(_) => ("scene", String::new()),
        Value::BogaeRelation(_) => ("bogae_relation", String::new()),
        Value::BogaeComposition(_) => ("bogae_composition", String::new()),
        Value::TimePolicy(_) => ("bogae_time", String::new()),
        Value::ProgressionRange(_) => ("progression_range", String::new()),
    }
}

pub(super) struct DatasetPublicObservationScalar {
    pub(super) name: String,
    pub(super) dtype: String,
    pub(super) unit: String,
    pub(super) value_canon: String,
    pub(super) value_text: String,
    pub(super) dataset_content_sha256: String,
    pub(super) row_source_ordinal: u64,
}

pub(super) fn dataset_public_observation_scalar(value: &Value) -> Option<DatasetPublicObservationScalar> {
    let Value::Pack(fields) = value else {
        return None;
    };
    if fields.len() != 7 {
        return None;
    }
    let name = match fields.get("name")? {
        Value::String(value) if !value.is_empty() => value.clone(),
        _ => return None,
    };
    let kind = match fields.get("kind")? {
        Value::String(value) => value.as_str(),
        _ => return None,
    };
    let unit = match fields.get("unit")? {
        Value::String(value) => value.clone(),
        Value::None => String::new(),
        _ => return None,
    };
    let _source_locator = match fields.get("source_locator")? {
        Value::String(value) if !value.is_empty() => value,
        _ => return None,
    };
    let content_sha256 = match fields.get("content_sha256")? {
        Value::String(value)
            if value.len() == 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) =>
        {
            value.clone()
        }
        _ => return None,
    };
    let row_source_ordinal = match fields.get("row_source_ordinal")? {
        Value::String(value) => value.parse::<u64>().ok()?,
        _ => return None,
    };
    let raw = fields.get("value")?;
    let (value_canon, value_text) = match (kind, raw) {
        ("integer" | "fixed64", Value::String(value)) => (value.clone(), value.clone()),
        ("string", Value::String(value)) => {
            (format!("\"{}\"", escape_canon_string(value)), value.clone())
        }
        ("boolean", Value::Bool(value)) => {
            let text = if *value { "참" } else { "거짓" }.to_string();
            (text.clone(), text)
        }
        _ => return None,
    };
    Some(DatasetPublicObservationScalar {
        name,
        dtype: kind.to_string(),
        unit,
        value_canon,
        value_text,
        dataset_content_sha256: content_sha256,
        row_source_ordinal,
    })
}

pub(super) fn canonical_dataset_observation_name(name: &str) -> Result<String, EvalError> {
    let tokens = Lexer::new(name)
        .tokenize()
        .map_err(|err| format!("E_DATASET_OBSERVATION_NAME: {}", err.message))?;
    if tokens.len() != 2 || !matches!(tokens[1].kind, TokenKind::Eof) {
        return Err(format!("E_DATASET_OBSERVATION_NAME: 자료 열 이름 {name}").into());
    }
    token_observation_name(&tokens[0], name)
        .ok_or_else(|| format!("E_DATASET_OBSERVATION_NAME: 자료 열 이름 {name}").into())
}

pub(crate) fn value_from_resource_value(value: &ResourceValue) -> Value {
    // Private callers consume resources already admitted by their codec or
    // runner boundary. Untrusted NuriWorld values use the fallible path below.
    try_value_from_resource_value(value).expect("resource admitted before runtime conversion")
}

pub(super) fn try_value_from_resource_value(value: &ResourceValue) -> Result<Value, String> {
    enum Job<'a> {
        Tuple(usize),
        Value(&'a ResourceValue), List(usize), Set(Vec<String>), Map(Vec<String>),
        Pack(Vec<String>), Record(&'a BTreeMap<String, ddonirang_core::platform::RecordFieldType>, Vec<String>),
    }
    struct Built(Vec<Value>);
    impl Drop for Built {
        fn drop(&mut self) {
            for value in self.0.drain(..) { value.drop_saved_tree_stack_safe(); }
        }
    }
    fn take_fields(keys: Vec<String>, built: &mut Vec<Value>) -> BTreeMap<String, Value> {
        let items = built.split_off(built.len() - keys.len());
        let mut fields = BTreeMap::new();
        for (key, value) in keys.into_iter().zip(items) {
            if let Some(previous) = fields.insert(key, value) { previous.drop_saved_tree_stack_safe(); }
        }
        fields
    }
    let mut pending = vec![Job::Value(value)];
    let mut built = Built(Vec::new());
    while let Some(job) = pending.pop() {
        let value = match job {
            Job::Value(value) => value,
            Job::Tuple(count) => {
                let items = built.0.split_off(built.0.len() - count);
                built.0.push(Value::Tuple(items)); continue;
            }
            Job::List(count) => {
                let items = if count == built.0.len() {
                    std::mem::take(&mut built.0)
                } else {
                    built.0.split_off(built.0.len() - count)
                };
                built.0.push(Value::List(items)); continue;
            }
            Job::Set(keys) => {
                let fields = take_fields(keys, &mut built.0);
                built.0.push(Value::Set(fields)); continue;
            }
            Job::Pack(keys) => {
                let fields = take_fields(keys, &mut built.0);
                built.0.push(Value::Pack(fields)); continue;
            }
            Job::Record(field_types, keys) => {
                let fields = take_fields(keys, &mut built.0);
                built.0.push(Value::Record { field_types: field_types.clone(), fields }); continue;
            }
            Job::Map(keys) => {
                let items = built.0.split_off(built.0.len() - keys.len() * 2);
                let mut items = items.into_iter();
                let converted = keys.into_iter().map(|key| (key, MapEntry {
                    key: items.next().expect("map key"), value: items.next().expect("map value"),
                })).collect();
                built.0.push(Value::Map(converted)); continue;
            }
        };
        let converted = match value {
        ResourceValue::RationalV1(value) => Value::Rational(value.clone()),
        ResourceValue::IntegerV1(value) => Value::Integer(value.clone()),
        ResourceValue::ExactNumberV1(value) => Value::ExactNumber(std::sync::Arc::new(
            ddonirang_core::exact_number::RuntimeExactNumber::Stored(value.clone()))),
        ResourceValue::ExactUnitV1(value) => Value::ExactUnit(value.clone()),
        ResourceValue::Binary64V1(value) => Value::Binary64(*value),
        ResourceValue::NominalValueV1(value) => Value::NominalValueV1(value.clone()),
        ResourceValue::SubjectHandleV1(value) => Value::SubjectHandleV1(value.clone()),
        ResourceValue::SubjectPayloadV1(_) => return Err(
            "E_RESOURCE_SNAPSHOT_INVALID: Subject payload is field05-only, not an ordinary resource".into()),
        ResourceValue::Tuple { items, .. } => {
            pending.push(Job::Tuple(items.len()));
            pending.extend(items.iter().rev().map(Job::Value));
            continue;
        }
        ResourceValue::BasicTensorV1(carrier) => Value::Tensor(
            crate::unit_wire::tensor_from_carrier(carrier)
                .map_err(|cause| format!("E_RESOURCE_SNAPSHOT_INVALID: {cause}"))?),
        ResourceValue::Record { fields, .. } if value.is_untyped_pack() => {
            pending.push(Job::Pack(fields.keys().cloned().collect()));
            pending.extend(fields.values().rev().map(Job::Value));
            continue;
        }
        ResourceValue::Record { field_types, fields } => {
            pending.push(Job::Record(field_types, fields.keys().cloned().collect()));
            pending.extend(fields.values().rev().map(Job::Value));
            continue;
        },
        ResourceValue::None => Value::None,
        ResourceValue::Bool(value) => Value::Bool(*value),
        ResourceValue::Fixed64(value) => Value::Fixed64(*value),
        ResourceValue::Unit(value) => Value::Unit(*value),
        ResourceValue::String(value) => Value::String(value.clone()),
        ResourceValue::RegisteredAtom(atom) => Value::RegisteredAtom(atom.clone()),
        ResourceValue::IdentityReference(value) => Value::IdentityReference(value.clone()),
        ResourceValue::Bytes(bytes) => Value::Bytes(bytes.clone()),
        ResourceValue::ResourceHandle(value) => Value::ResourceHandle(*value),
        ResourceValue::List(items) => {
            pending.push(Job::List(items.len()));
            pending.extend(items.iter().rev().map(Job::Value));
            continue;
        },
        ResourceValue::Set(items) => {
            pending.push(Job::Set(items.keys().cloned().collect()));
            pending.extend(items.values().rev().map(Job::Value));
            continue;
        }
        ResourceValue::Map(entries) => {
            if let Some(assertion) = resource_map_to_assertion(entries) {
                built.0.push(Value::Assertion(assertion)); continue;
            }
            if let Some(machine) = resource_map_to_state_machine(entries) {
                built.0.push(Value::StateMachine(machine)); continue;
            }
            if let Some(formula) = resource_map_to_formula(entries) {
                built.0.push(Value::Formula(formula)); continue;
            }
            // These existing standard-library records already carry their kind
            // in the committed resource map. Restore their Pack representation
            // structurally; otherwise a session accepted in one tick becomes an
            // incompatible ordinary Map at the next tick.
            let is_grid_record = entries.values().any(|entry| match (&entry.key, &entry.value) {
                (ResourceValue::String(key), ResourceValue::String(kind)) =>
                    (key == "__kind" && [STD_GRID_KIND, STD_INPUT_MAP_KIND].contains(&kind.as_str()))
                    || (key == "__종류" && [STD_BLOCK_PIECE_KIND, STD_RANDOM_BAG_KIND,
                STD_RANDOM_BAG_DRAW_KIND, STD_GRID_GAME_STATE_KIND, STD_GRID_LINE_CLEAR_KIND,
                STD_FALLING_PIECE_KIND, STD_GRID_GAME_SCORE_KIND, STD_GRID_GAME_SESSION_KIND,
                STD_GRID_GAME_TICK_KIND, STD_GRID_GAME_NEXT_PIECE_KIND, STD_GRID_GAME_VIEW_SUMMARY_KIND,
                STD_GRID_GAME_HOLD_KIND, STD_GRID_GAME_HOLD_SWAP_KIND, STD_GRID_GAME_ROTATION_TRY_KIND].contains(&kind.as_str())),
                _ => false,
            });
            if is_grid_record
                && entries.values().all(|entry| matches!(entry.key, ResourceValue::String(_))) {
                let keys = entries.values().map(|entry| match &entry.key {
                    ResourceValue::String(key) => key.clone(), _ => unreachable!("string keys"),
                }).collect();
                pending.push(Job::Pack(keys));
                pending.extend(entries.values().rev().map(|entry| Job::Value(&entry.value)));
                continue;
            }
            pending.push(Job::Map(entries.keys().cloned().collect()));
            for entry in entries.values().rev() {
                pending.push(Job::Value(&entry.value));
                pending.push(Job::Value(&entry.key));
            }
            continue;
        }
        };
        built.0.push(converted);
    }
    Ok(built.0.pop().expect("restored root"))
}


fn escape_canon_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn value_canon(value: &Value) -> String {
    match value {
        Value::SourceReadRef(_) => "<호출 한정 원문 참조>".to_string(),
        Value::FrozenSubjectViewV1(value) => format!("transient-subject-view:{:?}",value.canonical_body()),
        Value::Rational(value) => format!("나눔수{{{}/{}}}", value.ratio().numer(), value.ratio().denom()),
        Value::Integer(value) => value.integer().to_string(),
        Value::ExactNumber(value) => value.canonical_text(),
        Value::Binary64(value) => ResourceValue::Binary64V1(*value).canon_key(),
        Value::ExactUnit(value) => value.canonical_text(),
        Value::SumBranch {..} => map_key_canon(value),
        Value::Tuple(_) => map_key_canon(value),
        Value::Tensor(_) => map_key_canon(value),
        Value::None => "없음".to_string(),
        Value::Bool(true) => "참".to_string(),
        Value::Bool(false) => "거짓".to_string(),
        Value::Fixed64(n) => n.canonical_decimal_text(),
        Value::Unit(unit) => {
            let suffix = unit
                .display_symbol()
                .map(|s| s.to_string())
                .unwrap_or_else(|| unit.dim.format());
            format!("{}@{}", unit.value.canonical_decimal_text(), suffix)
        }
        Value::String(s) => format!("\"{}\"", escape_canon_string(s)),
        Value::RegisteredAtom(atom) => ResourceValue::RegisteredAtom(atom.clone()).canon_key(),
        Value::IdentityReference(value) => ResourceValue::IdentityReference(value.clone()).canon_key(),
        Value::NominalValueV1(value) => ResourceValue::NominalValueV1(value.clone()).canon_key(),
        Value::SubjectHandleV1(value) => ResourceValue::SubjectHandleV1(value.clone()).canon_key(),
        Value::Bytes(bytes) => bytes.canonical_literal(),
        Value::View(view) if view.bar_selection().is_some()=>format!("<선택막대:{:?}:시간={}>",view.bar_selection().unwrap(),view.time_policy().canonical_text()),
        Value::View(view) if view.xy_selection().is_some()=>format!("<선택XY:{:?}:시간={}>",view.xy_selection().unwrap(),view.time_policy().canonical_text()),
        Value::View(view) => match view.without_time() { ddonirang_lang::runtime::ViewValue::ResultTable | ddonirang_lang::runtime::ViewValue::SelectedResultTable(_) => "<보기값:결과표>", _ => "<보기값:장면>" }.to_string(),
        Value::SceneElement(_) => "<장면요소값>".to_string(),
        Value::Scene(_) | Value::SpaceScene(_) => "<장면값>".to_string(),
        Value::BogaeRelation(relation) => format!("<{}>", relation.kind_name()),
        Value::BogaeComposition(_) => "<보개짜임값>".to_string(),
        Value::TimePolicy(policy) => policy.canonical_text(),
        Value::ProgressionRange(_) => map_key_canon(value),
        Value::ResourceHandle(handle) => format!("자원#{}", handle.to_hex()),
        Value::List(items) => {
            let mut out = String::from("차림[");
            let mut first = true;
            for item in items {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(&value_canon(item));
            }
            out.push(']');
            out
        }
        Value::Set(items) => {
            let mut out = String::from("모음{");
            let mut first = true;
            for (_canon_key, value) in items {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(&value_canon(value));
            }
            out.push('}');
            out
        }
        Value::Map(entries) => {
            let mut out = String::from("짝맞춤{");
            let mut first = true;
            for (_canon_key, entry) in entries {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(&value_canon(&entry.key));
                out.push_str("=>");
                out.push_str(&value_canon(&entry.value));
            }
            out.push('}');
            out
        }
        Value::Pack(items) | Value::Record { fields: items, .. } => {
            if let Some(kind) = numeric_pack_kind(value) {
                return match kind {
                    NUMERIC_KIND_BIG_INT => {
                        let body = items
                            .get("값")
                            .and_then(|v| match v {
                                Value::String(text) => Some(text.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| "?".to_string());
                        format!("큰바른수{{{body}}}")
                    }
                    NUMERIC_KIND_RATIONAL => {
                        let num = items
                            .get("분자")
                            .and_then(|v| match v {
                                Value::String(text) => Some(text.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| "?".to_string());
                        let den = items
                            .get("분모")
                            .and_then(|v| match v {
                                Value::String(text) => Some(text.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| "?".to_string());
                        format!("나눔수{{{num}/{den}}}")
                    }
                    NUMERIC_KIND_FACTOR => {
                        let body = items
                            .get("표기")
                            .and_then(|v| match v {
                                Value::String(text) => Some(text.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| "?".to_string());
                        format!("곱수{{{body}}}")
                    }
                    _ => "수형식{}".to_string(),
                };
            }
            let mut out = String::from("묶음{");
            let mut first = true;
            for (key, value) in items {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(key);
                out.push('=');
                out.push_str(&value_canon(value));
            }
            out.push('}');
            out
        }
        Value::Assertion(assertion) => assertion.canon.clone(),
        Value::StateMachine(machine) => state_machine_canon(machine),
        Value::Formula(formula) => formula.raw.clone(),
        Value::Template(template) => template.raw.clone(),
        Value::Regex(regex) => {
            if regex.flags.is_empty() {
                format!("정규식{{\"{}\"}}", regex.pattern)
            } else {
                format!("정규식{{\"{}\", \"{}\"}}", regex.pattern, regex.flags)
            }
        }
        Value::Lambda(lambda) => format!("<씨앗#{}>", lambda.id),
    }
}

pub(super) fn render_template(
    template: &ddonirang_lang::Template,
    pack: &BTreeMap<String, Value>,
) -> Result<String, EvalError> {
    let mut required = BTreeSet::new();
    for part in &template.parts {
        let TemplatePart::Placeholder(placeholder) = part else {
            continue;
        };
        if let Some(root) = placeholder.path.first() {
            required.insert(root.clone());
        }
    }
    let provided: BTreeSet<String> = pack.keys().cloned().collect();
    let missing: Vec<String> = required.difference(&provided).cloned().collect();
    if !missing.is_empty() {
        return Err(format!("채우기: 주입 키가 누락되었습니다: {}", missing.join(", ")).into());
    }
    let extra: Vec<String> = provided.difference(&required).cloned().collect();
    if !extra.is_empty() {
        return Err(format!("채우기: 글무늬에 없는 이름에 값을 주었습니다. 빼야 할 이름: {}", extra.join(", ")).into());
    }
    let mut out = String::new();
    for part in &template.parts {
        match part {
            TemplatePart::Text(text) => out.push_str(text),
            TemplatePart::Placeholder(placeholder) => {
                let value = resolve_template_value(pack, &placeholder.path)?;
                let rendered = format_template_value(value, placeholder.format.as_ref())?;
                out.push_str(&rendered);
            }
        }
    }
    Ok(out)
}

fn resolve_template_value<'a>(
    pack: &'a BTreeMap<String, Value>,
    path: &[String],
) -> Result<&'a Value, EvalError> {
    let Some(root) = path.first() else {
        return Err("글무늬 자리표시자 경로가 비었습니다".to_string().into());
    };
    let mut current = pack
        .get(root)
        .ok_or_else(|| format!("채우기: 키 '{}'{particle} 없습니다", root, particle = ddonirang_lang::name_particle(&root, "가")))?;
    if matches!(current, Value::None) {
        return Err(format!("채우기: 키 '{}' 값이 없습니다", root).into());
    }
    let mut current_path = root.clone();
    for seg in path.iter().skip(1) {
        let next_path = format!("{}.{}", current_path, seg);
        let Value::Pack(map) = current else {
            return Err(format!("채우기: '{}'{particle} 묶음이 아닙니다", current_path,
                particle = ddonirang_lang::name_particle(&current_path, "는")).into());
        };
        current = map
            .get(seg)
            .ok_or_else(|| format!("채우기: 필드 '{}'{particle} 없습니다", next_path,
                particle = ddonirang_lang::name_particle(&next_path, "가")))?;
        if matches!(current, Value::None) {
            return Err(format!("채우기: 필드 '{}' 값이 없습니다", next_path).into());
        }
        current_path = next_path;
    }
    Ok(current)
}

fn format_template_value(
    value: &Value,
    format: Option<&TemplateFormat>,
) -> Result<String, EvalError> {
    let Some(format) = format else {
        if matches!(value, Value::None) {
            return Err("채우기: 자리표시자 값이 없습니다".to_string().into());
        }
        return Ok(value_to_readable_text(value));
    };
    let (number, suffix) = match value {
        Value::Fixed64(v) => {
            if format.unit.is_some() {
                return Err("글무늬 포맷 단위는 단위 값에만 적용됩니다"
                    .to_string()
                    .into());
            }
            (*v, None)
        }
        Value::Unit(unit) => {
            if let Some(unit_str) = &format.unit {
                let Some(spec) = unit_spec_from_symbol(unit_str) else {
                    return Err(format!("글무늬 포맷 단위 '{}'{particle} 알 수 없습니다", unit_str,
                        particle = ddonirang_lang::name_particle(&unit_str, "를")).into());
                };
                let converted = unit.to_unit(spec).map_err(unit_error)?;
                (converted, Some(unit_str.clone()))
            } else {
                let symbol = unit
                    .display_symbol()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| unit.dim.format());
                (unit.value, Some(ddonirang_core::units::unit_for_display(&symbol)))
            }
        }
        Value::None => {
            return Err("채우기: 자리표시자 값이 없습니다".to_string().into());
        }
        Value::ExactNumber(value) if value.dim().is_dimensionless() => {
            if format.unit.is_some() {
                return Err("글무늬 포맷 단위는 단위 값에만 적용됩니다"
                    .to_string()
                    .into());
            }
            let out = format_exact_number_with_precision(value.number(), format.precision.unwrap_or(0))?;
            return Ok(match format.width {
                Some(width) => apply_width(out, width, format.zero_pad),
                None => out,
            });
        }
        // The answer of a formula with a quotient or a decimal is a 나눔수.
        // Its digits come from the exact value, as those of a 정확수 do. A 셈수
        // gives the exact value of the binary number it holds.
        Value::Rational(_) | Value::Binary64(_) => {
            let ratio = match value {
                Value::Rational(value) => value.ratio().clone(),
                Value::Binary64(value) if value.dim().is_dimensionless() => value.exact_ratio(),
                _ => return Err("글무늬 포맷은 수치에만 적용됩니다".to_string().into()),
            };
            if format.unit.is_some() {
                return Err("글무늬 포맷 단위는 단위 값에만 적용됩니다"
                    .to_string()
                    .into());
            }
            let out = format_ratio_with_precision(&ratio, format.precision.unwrap_or(0));
            return Ok(match format.width {
                Some(width) => apply_width(out, width, format.zero_pad),
                None => out,
            });
        }
        _ => {
            return Err("글무늬 포맷은 수치에만 적용됩니다".to_string().into());
        }
    };
    let precision = format.precision.unwrap_or(0);
    let mut out = format_fixed64_with_precision(number, precision);
    if let Some(width) = format.width {
        out = apply_width(out, width, format.zero_pad);
    }
    if let Some(unit) = suffix {
        out.push('@');
        out.push_str(&unit);
    }
    Ok(out)
}

/// The digits of a 정확수, rounded from its exact value. A tie moves away from
/// zero, as for the other numbers in a 글무늬 and for `반올림`.
fn format_exact_number_with_precision(
    number: &ddonirang_core::exact_statistics::ExactNumber, precision: u8,
) -> Result<String, EvalError> {
    use num_rational::BigRational;
    let grid = |ratio: &BigRational| ddonirang_numeric::round_ratio_to_decimal_grid(ratio, u32::from(precision), false);
    let ratio = match number.to_rational() {
        Ok(ratio) => ratio,
        Err(_) => number.grid_representative(grid, |_, _| Ok::<(), std::convert::Infallible>(()))
            .map_err(|_| EvalError::ExactNumeric { code: "E_EXACT_ROUND_UNDECIDABLE",
                message: "현재 계산으로는 이 정확식의 반올림 격자 위치를 판정할 수 없습니다".into() })?,
    };
    Ok(format_ratio_with_precision(&ratio, precision))
}

/// The digits of an exact value. Every number in a 글무늬 comes here, and the
/// grid function is the one `반올림` uses: a tie moves away from zero.
fn format_ratio_with_precision(ratio: &num_rational::BigRational, precision: u8) -> String {
    use num_bigint::BigInt; use num_rational::BigRational; use num_traits::Signed;
    let places = u32::from(precision);
    let rounded = ddonirang_numeric::round_ratio_to_decimal_grid(ratio, places, false);
    let scaled = (rounded.abs() * BigRational::from_integer(BigInt::from(10).pow(places))).to_integer().to_string();
    let width = precision as usize;
    let digits = format!("{scaled:0>least$}", least = width + 1);
    let (whole, fraction) = digits.split_at(digits.len() - width);
    let sign = if ratio.is_negative() { "-" } else { "" };
    if width == 0 { format!("{sign}{whole}") } else { format!("{sign}{whole}.{fraction}") }
}

/// A fixed number is the exact binary value it holds, so only that value
/// decides whether it sits on a tie.
fn format_fixed64_with_precision(value: Fixed64, precision: u8) -> String {
    use num_bigint::BigInt; use num_rational::BigRational;
    let ratio = BigRational::new(BigInt::from(value.raw_i64()), BigInt::from(1u64 << 32));
    format_ratio_with_precision(&ratio, precision)
}

fn apply_width(value: String, width: usize, zero_pad: bool) -> String {
    let len = value.len();
    if len >= width {
        return value;
    }
    let pad_len = width - len;
    if zero_pad {
        if value.starts_with('-') {
            let digits = value[1..].to_string();
            format!("-{}{}", "0".repeat(pad_len), digits)
        } else {
            format!("{}{}", "0".repeat(pad_len), value)
        }
    } else {
        format!("{}{}", " ".repeat(pad_len), value)
    }
}


#[cfg(test)]
mod template_digit_tests {
    use ddonirang_lang::lexer::lesson_words::{JA, KO};
use super::{format_fixed64_with_precision, format_ratio_with_precision};
    use ddonirang_core::Fixed64;
    use num_rational::BigRational;

    /// A 글무늬 precision rounds as `반올림` does: a tie moves away from zero.
    #[test]
    fn a_tie_moves_away_from_zero_for_every_kind() {
        for (ratio, precision, expected) in [
            ("5/2", 0, "3"), ("-5/2", 0, "-3"), ("7/2", 0, "4"), ("1/2", 0, "1"),
            ("1/8", 2, "0.13"), ("-1/8", 2, "-0.13"), ("3/8", 2, "0.38"),
            ("1/200", 2, "0.01"), ("777/20", 1, "38.9"),
            ("1/3", 2, "0.33"), ("2/3", 2, "0.67"), ("-1/1000", 2, "-0.00"), ("0/1", 2, "0.00"),
        ] {
            assert_eq!(format_ratio_with_precision(&ratio.parse::<BigRational>().unwrap(), precision), expected, "{ratio} @.{precision}");
        }
        // A fixed number rounds from the binary value it holds.
        for (raw, precision, expected) in [
            (5i64 << 31, 0, "3"), (-(5i64 << 31), 0, "-3"), (1i64 << 29, 2, "0.13"), (-(1i64 << 29), 2, "-0.13"),
            (1i64 << 31, 0, "1"), ((1i64 << 31) - 1, 0, "0"), (3i64 << 32, 2, "3.00"),
        ] {
            assert_eq!(format_fixed64_with_precision(Fixed64::from_raw_i64(raw), precision), expected, "raw {raw} @.{precision}");
        }
    }
}
