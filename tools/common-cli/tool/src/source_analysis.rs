use std::collections::{BTreeMap, BTreeSet};

use ddonirang_lang::{
    CanonProgram, Expr, ExprKind, Lexer, Literal, ParseMode, Stmt, TokenKind, TopLevelItem, TypeRef,
};
use ddonirang_lang::source_types::{infix_result, literal_kind, static_types_compatible, type_ref_kind, StaticType};
use serde::{Deserialize, Serialize};

use crate::ddn_runtime::{
    resolve_supported_source_profile, DdnParseWarning, DdnProgram,
    V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
};

pub const SOURCE_ANALYSIS_SNAPSHOT_SCHEMA: &str = "ddn.source_analysis_snapshot.candidate.v1";
pub const STRICT_SOURCE_PROFILE_IDENTITY: &str = "strict";
pub const REPAIR_PROPOSAL_SCHEMA: &str = "ddn.source_analysis_repair_proposal.candidate.v1";
pub const REMOVE_SETUP_COLON_FIX_ID: &str = "FIX_SOURCE_REMOVE_SETUP_COLON";

fn is_range_expression(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Call { func, .. } if func == "표준.범위")
}

fn static_fixed_tuple_index(expr:&Expr)->Option<usize> {
    // Keep existing literal admission and use only closed arithmetic trees
    // for the additional compile-time case. No names, calls, world values or
    // input reads are evaluated here. Runtime arithmetic owns every operation.
    match &expr.kind {
        ExprKind::Literal(Literal::Int(n))=>return usize::try_from(*n).ok(),
        ExprKind::Literal(Literal::Fixed64(n)) if n.raw_i64()>=0 && n.frac_part()==0
            =>return usize::try_from(n.int_part()).ok(),
        ExprKind::Infix { .. }=>{},
        _=>return None,
    }
    use ddonirang_core::fixed64::Fixed64;
    enum Job<'a> { Evaluate(&'a Expr), Apply(&'a str) }
    let mut pending=vec![Job::Evaluate(expr)];
    let mut values=Vec::<Fixed64>::new();
    while let Some(job)=pending.pop() {
        match job {
            Job::Evaluate(expr)=>match &expr.kind {
                ExprKind::Literal(Literal::Int(n))=>values.push(Fixed64::from_i64(*n)),
                ExprKind::Literal(Literal::Fixed64(n))=>values.push(*n),
                ExprKind::Infix { left,op,right } if matches!(op.as_str(),"+"|"-"|"*"|"/")=>{
                    pending.push(Job::Apply(op));
                    pending.push(Job::Evaluate(right));
                    pending.push(Job::Evaluate(left));
                },
                _=>return None,
            },
            Job::Apply(op)=>{
                let right=values.pop()?;
                let left=values.pop()?;
                let value=match op {
                    "+"=>left.checked_add(right),
                    "-"=>left.checked_sub(right),
                    "*"=>left.checked_mul(right),
                    "/"=>left.try_div(right),
                    _=>return None,
                }.ok()?;
                values.push(value);
            },
        }
    }
    let value=values.pop()?;
    if !values.is_empty() || value.raw_i64()<0 || value.frac_part()!=0 { return None; }
    usize::try_from(value.int_part()).ok()
}

/// A V25 closed exact expression supplies a compile-time tuple position.
/// The fixed integer-only lane retains its existing overflow checks, and
/// non-V25 analysis retains the original fixed-point calculation.
pub(crate) fn static_tuple_index(expr: &Expr, epoch: ddonirang_lang::SourceEpoch) -> Option<usize> {
    use num_bigint::BigInt;
    use num_rational::BigRational;
    use num_traits::ToPrimitive;

    if epoch != ddonirang_lang::SourceEpoch::V25 {
        return static_fixed_tuple_index(expr);
    }

    // Exact decimals and division issue the rational family. Ordinary
    // integer-only trees still follow the current checked integer lane.
    let mut inspect = vec![expr];
    let mut rational = false;
    while let Some(node) = inspect.pop() {
        match &node.kind {
            ExprKind::Literal(Literal::ExactDecimal { .. } | Literal::ExactInteger { .. }) => rational = true,
            ExprKind::Literal(Literal::Int(_)) => {}
            ExprKind::Literal(Literal::Fixed64(value)) if value.frac_part() == 0 => {}
            ExprKind::Infix { left, op, right } if matches!(op.as_str(), "+" | "-" | "*" | "/") => {
                rational |= op == "/";
                inspect.extend([left.as_ref(), right.as_ref()]);
            }
            _ => return None,
        }
    }
    if !rational {
        return static_fixed_tuple_index(expr);
    }

    enum Job<'a> { Evaluate(&'a Expr), Apply(&'a str) }
    let mut pending = vec![Job::Evaluate(expr)];
    let mut values = Vec::<BigRational>::new();
    // Constant positions have no resumable execution slice. Limit their
    // own materialization by the same standard exact-number work envelope.
    let mut work = 0u64;
    let charge = |work: &mut u64, value: &BigRational| -> Option<()> {
        use crate::work_cost::{StandardResourceLimitsV1, WorkCostMeter};
        *work = work.checked_add(WorkCostMeter::canonical_signed_magnitude_bytes(value.numer()))?
            .checked_add(WorkCostMeter::canonical_signed_magnitude_bytes(value.denom()))?;
        (*work <= StandardResourceLimitsV1::CANDIDATE.slice_work_cost).then_some(())
    };
    while let Some(job) = pending.pop() {
        match job {
            Job::Evaluate(node) => match &node.kind {
                ExprKind::Literal(Literal::Int(value)) =>
                    values.push(BigRational::from_integer(BigInt::from(*value))),
                ExprKind::Literal(Literal::Fixed64(value)) if value.frac_part() == 0 =>
                    values.push(BigRational::from_integer(BigInt::from(value.int_part()))),
                ExprKind::Literal(Literal::ExactDecimal { value, .. } | Literal::ExactInteger { value, .. }) =>
                    values.push(value.ratio().clone()),
                ExprKind::Infix { left, op, right } if matches!(op.as_str(), "+" | "-" | "*" | "/") => {
                    pending.push(Job::Apply(op));
                    pending.push(Job::Evaluate(right));
                    pending.push(Job::Evaluate(left));
                }
                _ => return None,
            },
            Job::Apply(op) => {
                let right = values.pop()?;
                let left = values.pop()?;
                charge(&mut work, &left)?;
                charge(&mut work, &right)?;
                let value = ddonirang_numeric::exact_binary_ratio(op, &left, &right).ok()??;
                charge(&mut work, &value)?;
                values.push(value);
            }
        }
    }
    let value = values.pop()?;
    if !values.is_empty() || !value.is_integer() {
        return None;
    }
    value.to_integer().to_usize()
}

fn tuple_selection_type(items:&[StaticType],selectors:&[ddonirang_lang::TensorAxisSelector],location:&Expr,epoch:ddonirang_lang::SourceEpoch)->Result<StaticType,StaticDiagnostic> {
    let failure=||static_error("E_CHECK_TUPLE_SELECTION","위치형 값꾸러미는 범위 안의 정적 위치 또는 반열림 범위로 골라야 합니다",location);
    match selectors {
        [ddonirang_lang::TensorAxisSelector::Index(index)]=>{
            let index=static_tuple_index(index, epoch).ok_or_else(failure)?;
            items.get(index).cloned().ok_or_else(failure)
        }
        [ddonirang_lang::TensorAxisSelector::Range{start,end}]=>{
            let start=usize::try_from(*start).map_err(|_|failure())?;
            let end=usize::try_from(*end).map_err(|_|failure())?;
            if start>end||end>items.len(){return Err(failure());}
            Ok(StaticType::Tuple(items[start..end].to_vec()))
        }
        _=>Err(failure()),
    }
}

fn is_scalar_selection(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::SelectionPlace { index, .. } => !is_range_expression(index),
        ExprKind::MultiAxisSelection(selection) => matches!(selection.selectors.as_slice(),
            [ddonirang_lang::TensorAxisSelector::Index(index)] if !is_range_expression(index)),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct StaticDiagnostic {
    code: &'static str,
    message: String,
    start: usize,
    end: usize,
}

pub(crate) fn arithmetic_type_message(op: &str, left: &StaticType, right: &StaticType) -> String {
    format!("연산자 {op}의 피연산자 형식이 맞지 않습니다: {} {op} {}", left.label(), right.label())
}

fn static_error(code: &'static str, message: impl Into<String>, expr: &Expr) -> StaticDiagnostic {
    StaticDiagnostic {
        code,
        message: message.into(),
        start: expr.span.start,
        end: expr.span.end,
    }
}

fn check_logical_operand(
    operator: &str,
    kind: &StaticType,
    expr: &Expr,
) -> Result<(), StaticDiagnostic> {
    if matches!(kind, StaticType::Bool | StaticType::Unknown) {
        return Ok(());
    }
    Err(static_error(
        "E_CHECK_TYPE_MISMATCH",
        format!(
            "{operator}의 피연산자는 참거짓이어야 합니다: {}",
            kind.label()
        ),
        expr,
    ))
}

#[derive(Clone)]
struct StaticCallContext<'a> {
    results: BTreeMap<String, StaticType>,
    program: Option<&'a CanonProgram>,
    require_recovery_names: bool,
    /// World names that an 움직씨 body writes. A `안되면` body may read them.
    recovery_known: &'a BTreeSet<String>,
    branch_names: &'a crate::branch_names::BranchNames,
    /// Names that only a branch or loop of the root body writes.
    inner_names: &'a crate::branch_names::InnerNames,
}
impl std::ops::Deref for StaticCallContext<'_> {
    type Target=BTreeMap<String, StaticType>;
    fn deref(&self)->&Self::Target { &self.results }
}
fn overload_input_type(kind: &StaticType) -> Option<TypeRef> {
    let name = match kind {
        StaticType::Number => "수",
        StaticType::Text => "글",
        StaticType::Bytes => "바이트열",
        StaticType::Bool => "참거짓",
        StaticType::None => "없음",
        StaticType::Collection(_) => "차림",
        StaticType::Tuple(items) => return items.iter().map(overload_input_type)
            .collect::<Option<Vec<_>>>().map(TypeRef::Tuple),
        StaticType::Unknown | StaticType::Function => return None,
    };
    Some(TypeRef::Named(name.into()))
}fn contains_function_kind(kind:&StaticType)->bool {
    let mut pending=vec![kind];
    while let Some(kind)=pending.pop(){match kind {
        StaticType::Function=>return true,
        StaticType::Tuple(items)=>pending.extend(items),
        StaticType::Collection(item)=>pending.push(item),_=>{},
    }}
    false
}

// Source-kind evidence only. Inspect value-preserving constructors, never
// evaluate a selector/call or infer function identity from its spelling.
fn contains_function_data(expr:&Expr,kind:&StaticType,symbols:&BTreeMap<String,StaticType>,calls:&StaticCallContext<'_>)->bool {
    if contains_function_kind(kind){return true;}
    let mut pending=vec![expr];
    while let Some(expr)=pending.pop(){match &expr.kind {
        ExprKind::Var(name) if symbols.get(name).is_some_and(contains_function_kind)=>return true,
        ExprKind::CollectionConstructor{elements}|ExprKind::TupleConstructor{elements}=>pending.extend(elements),
        ExprKind::Call{func,..} if calls.get(func).is_some_and(contains_function_kind)=>return true,
        _=>{},
    }}
    false
}

fn checked_table_descriptor()->Result<ddonirang_lang::stdlib::CheckedResultTableDescriptor,String> {
    let (raw,digest)=ddonirang_lang::stdlib::result_table_registration_material(1).ok_or("등록 판본 없음")?;
    let material:serde_json::Value=serde_json::from_str(raw).map_err(|e|e.to_string())?;
    let id=|key:&str|->Result<[u8;32],String> {
        hex::decode(material[key].as_str().ok_or("등록 정체 없음")?).map_err(|e|e.to_string())?
            .try_into().map_err(|_|"등록 정체 크기 불일치".into())
    };
    ddonirang_lang::stdlib::lookup_result_table_registration(&id("owner")?,&id("definition")?,1,digest,&[])
}

fn check_known_collection_members(
    value: &Expr,
    expected: &StaticType,
    symbols: &BTreeMap<String, StaticType>,
    call_results: &StaticCallContext<'_>,
) -> Result<(), StaticDiagnostic> {
    let mut pending = vec![(value, expected)];
    while let Some((value, expected)) = pending.pop() {
        if let (ExprKind::CollectionConstructor { elements }, StaticType::Collection(element)) = (&value.kind, expected) {
            // Preserve authored order and report the first proven mismatch.
            // Unresolved members do not hide a later known incompatible value.
            for member in elements.iter().rev() {
                pending.push((member, element));
            }
        } else {
            let actual = infer_expr(value, symbols, call_results, false)?;
            if !static_types_compatible(expected, &actual) {
                return Err(static_error("E_CHECK_TYPE_MISMATCH",
                    format!("차림 원소의 씨가 맞지 않습니다: 기대 {}, 실제 {}",
                        expected.label(), actual.label()), value));
            }
        }
    }
    Ok(())
}

fn infer_expected_function(value:&Expr,kind:&TypeRef,symbols:&BTreeMap<String,StaticType>,calls:&StaticCallContext<'_>,unknown_names_allowed:bool)->Result<StaticType,StaticDiagnostic>{
    let TypeRef::Function{params,result}=kind else{return infer_expr(value,symbols,calls,unknown_names_allowed)};
    match &value.kind{
        ExprKind::SeedLiteral{param,body}=>{
            if calls.program.is_some_and(|p|p.source_epoch==ddonirang_lang::SourceEpoch::V25){
                let bound=param.split(',').map(str::trim).filter(|n|!n.is_empty()).map(str::to_owned).collect();
                anonymous_capture_free_names(body,&bound,&mut std::collections::HashSet::new()).map_err(|message|static_error("E_CHECK_FUNCTION_BODY",message,body))?;
            }
            let names:Vec<_>=param.split(',').map(str::trim).filter(|n|!n.is_empty()).collect();
            if names.len()!=params.len(){return Err(static_error("E_CHECK_FUNCTION_ARITY","함수씨와 받는자리 수가 다릅니다",value));}
            let mut nested=symbols.clone();for (name,kind) in names.iter().zip(params){nested.insert((*name).into(),type_ref_kind(kind));}
            let actual=infer_expr(body,&nested,calls,unknown_names_allowed)?;let expected=type_ref_kind(result);
            if actual!=StaticType::Unknown&&expected!=StaticType::Unknown&&!static_types_compatible(&expected,&actual){
                let site=if let ExprKind::FunctionBlock{result,..}=&body.kind{result.as_ref()}else{body.as_ref()};
                return Err(static_error("E_CHECK_FUNCTION_RESULT_TYPE","함수 결과씨가 다릅니다",site));
            }
            Ok(StaticType::Function)
        },
        ExprKind::Var(target) if !symbols.contains_key(target)=>{
            let program=calls.program.ok_or_else(||static_error("E_CHECK_FUNCTION_SOURCE","함수값의 실제 원문 문맥이 없습니다",value))?;
            ddonirang_lang::runtime::resolve_source_function_definition(program,target,kind).map_err(|message|static_error("E_CHECK_FUNCTION_SOURCE",message,value))?;
            Ok(StaticType::Function)
        },
        _=>{let actual=infer_expr(value,symbols,calls,unknown_names_allowed)?;
            if !matches!(actual,StaticType::Function|StaticType::Unknown){return Err(static_error("E_CHECK_FUNCTION_SOURCE","실제 함수값이 필요합니다",value));}Ok(actual)},
    }
}

fn explicit_niladic_form(program: &CanonProgram, name: &str) -> Option<String> {
    if program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
        return None;
    }
    let mut definitions = program.items.iter().map(|item| {
        let TopLevelItem::SeedDef(seed) = item;
        seed
    }).filter(|seed| seed.canonical_name == name);
    let seed = definitions.next()?;
    if definitions.next().is_some() || !seed.params.is_empty() || seed.body.is_none() {
        return None;
    }
    seed.rd714_first_call_forms().into_iter().next()
}

fn infer_expr(
    expr: &Expr,
    symbols: &BTreeMap<String, StaticType>,
    call_results: &StaticCallContext<'_>,
    unknown_names_allowed: bool,
) -> Result<StaticType, StaticDiagnostic> {
    match &expr.kind {
        ExprKind::SumBranchValue {payload,..} => {
            for value in payload {infer_expr(&value.value,symbols,call_results,unknown_names_allowed)?;}
            Ok(StaticType::Unknown)
        }
        ExprKind::Literal(value) => Ok(literal_kind(value)),
        ExprKind::Var(name) => match name.as_str() {
            "참" | "거짓" => Ok(StaticType::Bool),
            "없음" => Ok(StaticType::None),
            _ => symbols
                .get(name)
                .cloned()
                .map(|kind| if unknown_names_allowed && kind == StaticType::None { StaticType::Unknown } else { kind })
                .or_else(|| (unknown_names_allowed
                    && (!call_results.require_recovery_names || call_results.recovery_known.contains(name))
                    && !call_results.inner_names.contains_key(name)).then_some(StaticType::Unknown))
                .ok_or_else(|| {
                    if let Some(form) = call_results.program.and_then(|program| explicit_niladic_form(program, name)) {
                        if call_results.program.is_some_and(|program| {
                            program.origin.source.trim_start_matches('\u{feff}').lines().next() == Some("#!日本語")
                        }) {
                            return static_error(
                                "E_CHECK_NILADIC_CALL_REQUIRED",
                                format!("「{name}」は値ではありません。手続きを呼ぶには「() {name}.」と書いてください。"),
                                expr,
                            );
                        }
                        return static_error(
                            "E_CHECK_NILADIC_CALL_REQUIRED",
                            format!("'{name}'{particle} 값 자리가 아닙니다. 받을 값이 없는 일을 부를 때는 '{form}'처럼 명시하세요.",
                                particle = ddonirang_lang::name_particle(&name, "은")),
                            expr,
                        );
                    }
                    static_error(
                        "E_CHECK_UNKNOWN_NAME",
                        match call_results.inner_names.get(name) {
                            Some(place) => format!("정의되지 않은 이름입니다: {name} ({})", crate::branch_names::advice(*place)),
                            None if name == "그침" => "정의되지 않은 이름입니다: 그침 (되풀이를 끝내는 말은 멈추기로 바뀌었습니다. 되풀이 안에서 `멈추기.`를 쓰세요.)".to_owned(),
                            None => format!("정의되지 않은 이름입니다: {name}"),
                        },
                        expr,
                    )
                }),
        },
        ExprKind::Choice { condition, then_value, else_value } => {
            infer_expr(condition, symbols, call_results, unknown_names_allowed)?;
            let chosen = infer_expr(then_value, symbols, call_results, unknown_names_allowed)?;
            let other = infer_expr(else_value, symbols, call_results, unknown_names_allowed)?;
            if chosen != StaticType::Unknown && other != StaticType::Unknown && chosen != other {
                return Err(static_error("E_CHECK_TYPE_MISMATCH",
                    format!("값을 고르는 식의 두 값은 씨가 같아야 합니다: {} / {}", chosen.label(), other.label()), expr));
            }
            Ok(if chosen == StaticType::Unknown { other } else { chosen })
        }
        ExprKind::Infix { left, op, right } => {
            let left_type = infer_expr(left, symbols, call_results, unknown_names_allowed)?;
            let right_type = infer_expr(right, symbols, call_results, unknown_names_allowed)?;
            // The coarse source check cannot settle the per-position numeric
            // owners. Leave those and the tuple-pair diagnostic to vector_scale.
            if op == "*" && call_results.program.is_some_and(|program|
                program.source_epoch == ddonirang_lang::SourceEpoch::V25)
            {
                match (&left_type, &right_type) {
                    (StaticType::Tuple(_), StaticType::Tuple(_)) => return Ok(StaticType::Unknown),
                    (StaticType::Tuple(_), StaticType::Number | StaticType::Unknown) => return Ok(left_type),
                    (StaticType::Number | StaticType::Unknown, StaticType::Tuple(_)) => return Ok(right_type),
                    _ => {}
                }
            }
            use ddonirang_lang::source_types::InfixTypeMismatch::*;
            infix_result(&left_type, op, &right_type).map_err(|mismatch| {
                let (message, location) = match mismatch {
                    LogicalLeft => (format!("{op}의 피연산자는 참거짓이어야 합니다: {}", left_type.label()), &**left),
                    LogicalRight => (format!("{op}의 피연산자는 참거짓이어야 합니다: {}", right_type.label()), &**right),
                    Arithmetic => (arithmetic_type_message(op, &left_type, &right_type), expr),
                };
                static_error("E_CHECK_TYPE_MISMATCH", message, location)
            })
        }
        ExprKind::MultiAxisSelection(selection) => {
            let target_type = infer_expr(&selection.target, symbols, call_results, unknown_names_allowed)?;
            if let StaticType::Tuple(items)=&target_type {
                return tuple_selection_type(items,&selection.selectors,expr,call_results.program.map_or(ddonirang_lang::SourceEpoch::PreV25,|program|program.source_epoch));
            }
            for selector in &selection.selectors {
                if let ddonirang_lang::TensorAxisSelector::Index(index) = selector {
                    let index_type = infer_expr(index, symbols, call_results, unknown_names_allowed)?;
                    if matches!(target_type, StaticType::Collection(_) | StaticType::Text)
                        && index_type != StaticType::Number && index_type != StaticType::Unknown {
                        return Err(static_error("E_CHECK_TYPE_MISMATCH",
                            format!("차림 위치는 수여야 합니다: {}", index_type.label()), index));
                    }
                }
            }
            // RD-352/354: scalar List selection returns its element type;
            // half-open ranges retain the List type. Tensor and unknown target
            // contracts remain owned by their existing common-runtime checks.
            match (target_type, selection.selectors.as_slice()) {
                (StaticType::Text, [ddonirang_lang::TensorAxisSelector::Index(_)]) => Ok(StaticType::Text),
                (StaticType::Collection(element), [ddonirang_lang::TensorAxisSelector::Index(index)]) => {
                    if is_range_expression(index) {
                        Ok(StaticType::Collection(element))
                    } else { Ok(*element) }
                }
                (collection @ StaticType::Collection(_), [ddonirang_lang::TensorAxisSelector::Range { .. }]) => Ok(collection),
                _ => Ok(StaticType::Unknown),
            }
        }
        ExprKind::Call { args, func } => {
            let expected_call=call_results.program.map(|program|crate::function_call_graph::SourceCall::expected_arguments(program,expr,symbols.contains_key(func)))
                .transpose().map_err(|message|static_error("E_CHECK_FUNCTION_SOURCE",message,expr))?.flatten();
            let expected_types=expected_call.as_ref().map(|binding|binding.authored_types()).transpose()
                .map_err(|message|static_error("E_CHECK_FUNCTION_SOURCE",message,expr))?;
            let named_function=call_results.program.map(|program|crate::function_call_graph::named_builtin_function(program,expr,|name|symbols.contains_key(name)))
                .transpose().map_err(|message|static_error("E_CHECK_FUNCTION_SOURCE",message,expr))?.flatten();
            let number_order=call_results.program.and_then(|program|crate::function_call_graph::sort_number_order(program,expr,|name|symbols.contains_key(name)));
            let mut selected_argument=None;
            if func=="표준보기.결과표" && args.iter().any(|arg|arg.resolved_pin.as_deref()==Some("열들")) {
                if let Some(program)=call_results.program {
                    if symbols.contains_key("관찰") {return Err(static_error("E_CHECK_TABLE_SELECTION","가려진 관찰 이름은 공개 참조가 아닙니다",expr));}
                    let registration=checked_table_descriptor().map_err(|message|static_error("E_CHECK_TABLE_SELECTION",message,expr))?;
                    let shadowed=symbols.contains_key(func)||symbols.contains_key("표준보기");
                    if let Some(admitted)=crate::numeric_constraint_plan::resolve_registered_result_table_call(program,expr,&registration,shadowed)
                        .map_err(|message|static_error("E_CHECK_TABLE_SELECTION",message,expr))? {
                        admitted.into_parts(program,expr).map_err(|message|static_error("E_CHECK_TABLE_SELECTION",message,expr))?;
                        selected_argument=args.iter().position(|arg|arg.resolved_pin.as_deref()==Some("열들"));
                    }
                }
            }
            if func == ddonirang_lang::stdlib::builtin_registry::표준보기_막대 {
                if let Some(program) = call_results.program {
                    let shadowed = symbols.contains_key(func) || symbols.contains_key("표준보기");
                    if let Some(admitted) = crate::authored_bogae::bar::resolve_call(program, expr, shadowed)
                        .map_err(|message| static_error("E_CHECK_BAR_SELECTION", message, expr))?
                    {
                        if symbols.contains_key("관찰") {
                            return Err(static_error("E_CHECK_BAR_SELECTION", "가려진 관찰 이름은 공개 참조가 아닙니다", expr));
                        }
                        selected_argument = Some(admitted.columns_index);
                    }
                }
            }
            let mut xy_arguments=std::collections::BTreeSet::new();
            if matches!(func.as_str(),"표준보기.흩어진점"|"표준보기.좌표선"|"표준보기.시간선") {
                if let Some(program)=call_results.program {
                    if symbols.contains_key("관찰") {return Err(static_error("E_CHECK_XY_SELECTION","가려진 관찰 이름은 공개 참조가 아닙니다",expr));}
                    let shadowed=symbols.contains_key(func)||symbols.contains_key("표준보기");
                    if let Some((_,display))=crate::authored_bogae::xy::resolve_call(program,expr,shadowed)
                        .map_err(|failure| StaticDiagnostic {
                            code:"E_CHECK_XY_SELECTION",message:failure.message,
                            start:failure.span.start,end:failure.span.end,
                        })? {
                        xy_arguments.extend(args.iter().enumerate().filter_map(|(i,arg)|
                            display.is_none_or(|unit|unit.id!=arg.expr.id).then_some(i)));
                    }
                }
            }
            let builtin_json_read = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func) == ddonirang_lang::stdlib::builtin_registry::제이슨_읽기
                && !symbols.contains_key(func)
                && call_results.program.is_some_and(|program| {
                    !program.origin.authored_call_candidates.contains_key(&expr.id)
                        && !program.origin.registered_call_candidates.contains_key(&expr.id)
                });
            let mut overload_inputs = vec![None; args.len()];
            for (index,arg) in args.iter().enumerate() {
                if selected_argument==Some(index)||xy_arguments.contains(&index) {continue;}
                if builtin_json_read && ddonirang_lang::stdlib::json_read_argument_pin(arg) == Some("씨") {
                    if !matches!(&arg.expr.kind, ExprKind::Var(_)) {
                        return Err(static_error("E_DATA_TEXT_TYPE",
                            "씨 받는자리에는 정적으로 해소할 씨 이름이 필요합니다", &arg.expr));
                    }
                    // The runtime's JSON schema resolver owns this type name.
                    continue;
                }
                // RD-520: the recipe pin refers to an authored named callable,
                // not a world variable. Only this exact pin admits a definition
                // reference; its type and capture-free seal are checked by the
                // shared runtime. Ordinary unknown variable errors stay intact.
                if func=="표준보개.돋" && (arg.resolved_pin.as_deref()==Some("보기법")
                    || (arg.resolved_pin.is_none() && index==1)) {
                    if let ExprKind::Var(name)=&arg.expr.kind {
                        if !symbols.contains_key(name) && call_results.contains_key(name) {continue;}
                    }
                }
                if number_order.is_some_and(|(slot,_)|slot==index) {continue;}
                let kind=if let Some((_,kind))=named_function.as_ref().filter(|(slot,_)|*slot==index){
                    infer_expected_function(&arg.expr,kind,symbols,call_results,unknown_names_allowed)?
                }else if let Some(kind)=expected_types.as_ref().and_then(|types|types.get(index)).filter(|kind|matches!(kind,TypeRef::Function{..})){
                    infer_expected_function(&arg.expr,kind,symbols,call_results,unknown_names_allowed)?
                }else{infer_expr(&arg.expr,symbols,call_results,unknown_names_allowed)?};
                if !matches!(&arg.expr.kind, ExprKind::Literal(ddonirang_lang::Literal::Atom(_))) {
                    overload_inputs[index] = overload_input_type(&kind);
                }
                let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                // Labelled arguments may be written in any order; the check is about the place, not the order.
                let place=ddonirang_lang::stdlib::fixed_named_builtin_order(func,args).ok().flatten()
                    .and_then(|order|order.iter().position(|written|*written==index)).unwrap_or(index);
                let data_key=match canonical {"모음"=>true,"짝맞춤"=>place%2==0,
                    "짝맞춤.값"|"짝맞춤.바꾼값"=>place==1,"정렬"=>place==0,_=>false};
                if data_key && contains_function_data(&arg.expr,&kind,symbols,call_results) {
                    return Err(static_error("E_TYPE_MISMATCH",
                        "함수값은 모음 원소·짝맞춤 열쇠·일반 정렬 대상이 아닙니다",&arg.expr));
                }
                if matches!(func.as_str(), "그리고" | "또는") {
                    check_logical_operand(func, &kind, &arg.expr)?;
                }
            }
            if matches!(func.as_str(), "그리고" | "또는") {
                return Ok(StaticType::Bool);
            }
            if let Some(binding) = call_results.program.and_then(|program| {
                crate::function_call_graph::SourceCall::resolve_typed_overload(
                    program, expr, &overload_inputs, symbols.contains_key(func))
            }) {
                return Ok(binding.definition().result_type.as_ref().map(type_ref_kind).unwrap_or(StaticType::Unknown));
            }
            Ok(call_results
                .get(func)
                .cloned()
                .unwrap_or(StaticType::Unknown))
        }
        ExprKind::TupleConstructor { elements } => {
            Ok(StaticType::Tuple(elements.iter().map(|element|
                infer_expr(element,symbols,call_results,unknown_names_allowed)).collect::<Result<Vec<_>,_>>()?))
        }
        ExprKind::CollectionConstructor { elements } => {
            let mut element_type = None;
            for element in elements {
                let actual = infer_expr(element, symbols, call_results, unknown_names_allowed)?;
                element_type = Some(match element_type {
                    None => actual,
                    Some(previous) if previous == actual => previous,
                    // Do not manufacture a heterogeneous positional Tuple from
                    // a List constructor. Its unsupported type inference stays
                    // conservative and its value contract stays runtime-owned.
                    Some(_) => StaticType::Unknown,
                });
            }
            Ok(StaticType::Collection(Box::new(element_type.unwrap_or(StaticType::Unknown))))
        }
        ExprKind::SelectionPlace { target, index } => {
            let target_type = infer_expr(target, symbols, call_results, unknown_names_allowed)?;
            if let StaticType::Tuple(items)=&target_type {
                return tuple_selection_type(items,&[ddonirang_lang::TensorAxisSelector::Index(Box::new((**index).clone()))],expr,call_results.program.map_or(ddonirang_lang::SourceEpoch::PreV25,|program|program.source_epoch));
            }
            let index_type = infer_expr(index, symbols, call_results, unknown_names_allowed)?;
            // RD-351/353: only a known positional target requires a numeric
            // selector. Map keys are owned by the target, not by list syntax.
            // Unknown target typing is checked by the common runtime; it is
            // not permission to insert a missing key or default a failed read.
            if matches!(target_type, StaticType::Collection(_) | StaticType::Text)
                && index_type != StaticType::Number && index_type != StaticType::Unknown {
                return Err(static_error(
                    "E_CHECK_TYPE_MISMATCH",
                    format!("차림 위치는 수여야 합니다: {}", index_type.label()),
                    index,
                ));
            }
            // RD-354: a single grapheme remains Text, not an unknown scalar.
            Ok(match target_type {
                StaticType::Text => StaticType::Text,
                StaticType::Collection(element) if is_range_expression(index) => StaticType::Collection(element),
                StaticType::Collection(element) => *element,
                _ => StaticType::Unknown,
            })
        }
        ExprKind::FieldAccess { target, .. } => {
            if call_results.program.is_some_and(|program|program.source_epoch==ddonirang_lang::SourceEpoch::PreV25)
                && !symbols.contains_key("샘")
                && crate::geoul_snapshot::legacy_keyboard_query(expr).is_some() {
                return Ok(StaticType::Number);
            }
            infer_expr(target, symbols, call_results, unknown_names_allowed)?;
            Ok(StaticType::Unknown)
        }
        ExprKind::Suffix { value, .. } | ExprKind::Nuance { expr: value, .. } => {
            infer_expr(value, symbols, call_results, unknown_names_allowed)
        }
        ExprKind::ProductConstruction { fields, .. } => {
            for field in fields {
                infer_expr(&field.expr, symbols, call_results, unknown_names_allowed)?;
            }
            Ok(StaticType::Unknown)
        }
        ExprKind::Pack { fields } => {
            for (_, value) in fields {
                infer_expr(value, symbols, call_results, unknown_names_allowed)?;
            }
            Ok(StaticType::Unknown)
        }
        ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } => {
            for (_, value) in inject {
                infer_expr(value, symbols, call_results, unknown_names_allowed)?;
            }
            Ok(StaticType::Unknown)
        }
        ExprKind::SeedLiteral { param, body } => {
            let mut local = symbols.clone();
            local.insert(param.clone(), StaticType::Unknown);
            infer_expr(body, &local, call_results, true)?;
            Ok(StaticType::Function)
        }
        ExprKind::FunctionBlock{statements,result}=>{
            let mut nested=symbols.clone();
            validate_root_statements(&statements.stmts,&mut nested,call_results,unknown_names_allowed)?;
            infer_expr(result,&nested,call_results,unknown_names_allowed)
        }
        ExprKind::Thunk(body) => {
            validate_root_statements(&body.stmts, &mut symbols.clone(), call_results, true)?;
            Ok(StaticType::Unknown)
        }
        ExprKind::Eval { thunk, mode } => {
            infer_expr(thunk, symbols, call_results, unknown_names_allowed)?;
            // D6's braced condition is represented as a Bool-evaluated thunk.
            // Preserve the existing static rejection of known non-Bool values.
            if matches!(mode, ddonirang_lang::ThunkEvalMode::Bool | ddonirang_lang::ThunkEvalMode::Not) {
                if let ExprKind::Thunk(body) = &thunk.kind {
                    let mut local = symbols.clone();
                    validate_root_statements(&body.stmts, &mut local, call_results, true)?;
                    if let Some(Stmt::Expr { expr: result, .. }) = body.stmts.last() {
                        let actual = infer_expr(result, &local, call_results, true)?;
                        if actual != StaticType::Bool && actual != StaticType::Unknown {
                            return Err(static_error("E_CHECK_TYPE_MISMATCH",
                                format!("조건은 참거짓이어야 합니다: {}", actual.label()), result));
                        }
                    }
                }
                return Ok(StaticType::Bool);
            }
            Ok(StaticType::Unknown)
        }
        ExprKind::Pipe { stages } => {
            for stage in stages {
                infer_expr(stage, symbols, call_results, unknown_names_allowed)?;
            }
            Ok(StaticType::Unknown)
        }
        _ => Ok(StaticType::Unknown),
    }
}

fn validate_root_statements(
    statements: &[Stmt],
    symbols: &mut BTreeMap<String, StaticType>,
    call_results: &StaticCallContext<'_>,
    unknown_names_allowed: bool,
) -> Result<(), StaticDiagnostic> {
    for statement in statements {
        match statement {
            Stmt::SumDefinition {..} => {},
            Stmt::SumMatch {subject,arms,default_body,..} => {
                infer_expr(subject,symbols,call_results,unknown_names_allowed)?;
                for arm in arms {
                    let mut scoped=symbols.clone();
                    for binder in &arm.binder {scoped.insert(binder.pin.clone(),StaticType::Unknown);}
                    validate_root_statements(&arm.body.stmts,&mut scoped,call_results,unknown_names_allowed)?;
                }
                if let Some(body)=default_body {validate_root_statements(&body.stmts,&mut symbols.clone(),call_results,unknown_names_allowed)?;}
            }
            Stmt::Definition {
                name,
                type_ref,
                value,
                ..
            } => {
                if matches!(type_ref,TypeRef::Infer) && matches!(value.kind,ExprKind::SeedLiteral{..})
                    && call_results.program.is_some_and(|p|p.source_epoch==ddonirang_lang::SourceEpoch::V25) {
                    return Err(static_error("E_CHECK_FUNCTION_TYPE_REQUIRED","보관할 함수값의 함수씨를 명시하세요",value));
                }
                let actual=if matches!(type_ref,TypeRef::Function{..}){
                    infer_expected_function(value,type_ref,symbols,call_results,unknown_names_allowed)?
                }else{infer_expr(value,symbols,call_results,unknown_names_allowed)?};
                let expected = type_ref_kind(type_ref);
                if !unknown_names_allowed && matches!(expected, StaticType::Collection(_)) {
                    check_known_collection_members(value, &expected, symbols, call_results)?;
                }
                // Existing callable-body declared-type diagnostics are emitted
                // by the runtime with pin/expected/actual fields. Keep that
                // contract; this conservative body pass adds logical checking.
                if !unknown_names_allowed && !matches!(expected,StaticType::Unknown|StaticType::Function)
                    && actual != StaticType::Unknown
                    && !static_types_compatible(&expected, &actual)
                {
                    return Err(static_error(
                        "E_CHECK_TYPE_MISMATCH",
                        format!(
                            "{name}의 정의 형식이 맞지 않습니다: 기대 {}, 실제 {}",
                            expected.label(),
                            actual.label()
                        ),
                        value,
                    ));
                }
                symbols.insert(
                    name.clone(),
                    if expected == StaticType::Unknown {
                        actual
                    } else {
                        expected
                    },
                );
            }
            Stmt::DerivedBinding{name,value,..}=>{
                let actual=infer_expr(value,symbols,call_results,unknown_names_allowed)?;
                symbols.insert(name.clone(),actual);
            }
            Stmt::Mutate { target, value, .. } => {
                let actual = infer_expr(value, symbols, call_results, unknown_names_allowed)?;
                if let ExprKind::Var(name) = &target.kind {
                    if let Some(previous) = symbols.get(name).cloned() {
                        if !unknown_names_allowed && matches!(previous, StaticType::Collection(_)) {
                            check_known_collection_members(value, &previous, symbols, call_results)?;
                        }
                        // 첫 없음의 후속 씨 고정 정책은 이 변경에서 결정하지 않는다.
                        if unknown_names_allowed && previous == StaticType::None {
                            continue;
                        }
                        if previous != StaticType::Unknown
                            && actual != StaticType::Unknown
                            && !static_types_compatible(&previous, &actual)
                        {
                            return Err(static_error(
                                "E_CHECK_TYPE_MISMATCH",
                                format!(
                                    "{name}의 재결속 형식이 맞지 않습니다: 기대 {}, 실제 {}",
                                    previous.label(),
                                    actual.label()
                                ),
                                value,
                            ));
                        }
                        // 동적으로만 알 수 있는 중간 값이 이미 추론한 씨를 지우지 않는다.
                        if previous != StaticType::Unknown {
                            continue;
                        }
                    }
                    symbols.insert(name.clone(), actual);
                } else {
                    let expected = infer_expr(target, symbols, call_results, unknown_names_allowed)?;
                    if !unknown_names_allowed && is_scalar_selection(target)
                        && matches!(expected, StaticType::Collection(_)) {
                        check_known_collection_members(value, &expected, symbols, call_results)?;
                    }
                    // Preserve the admitted runtime range-replacement family:
                    // size, target and selector failures are checked together.
                    if (is_scalar_selection(target) || matches!(expected,StaticType::Tuple(_)))
                        && !static_types_compatible(&expected, &actual) {
                        return Err(static_error("E_CHECK_TYPE_MISMATCH",
                            format!("선택 위치의 교체 형식이 맞지 않습니다: 기대 {}, 실제 {}",
                                expected.label(), actual.label()), value));
                    }
                }
            }
            Stmt::ResultFlow {
                producer,
                destination,
                ..
            } => {
                let actual = infer_expr(producer, symbols, call_results, unknown_names_allowed)?;
                let expected = if call_results.require_recovery_names && unknown_names_allowed {
                    if let ExprKind::Var(name) = &destination.kind {
                        symbols.get(name).cloned().unwrap_or(StaticType::Unknown)
                    } else {
                        infer_expr(destination, symbols, call_results, unknown_names_allowed)?
                    }
                } else {
                    infer_expr(destination, symbols, call_results, unknown_names_allowed)?
                };
                if !unknown_names_allowed && is_scalar_selection(destination)
                    && matches!(expected, StaticType::Collection(_)) {
                    check_known_collection_members(producer, &expected, symbols, call_results)?;
                }
                if is_scalar_selection(destination)
                    && !static_types_compatible(&expected, &actual) {
                    return Err(static_error("E_CHECK_TYPE_MISMATCH",
                        format!("선택 결과 자리의 형식이 맞지 않습니다: 기대 {}, 실제 {}",
                            expected.label(), actual.label()), producer));
                }
            }
            Stmt::Expr { expr, .. }
                if call_results.program.is_some_and(|p| p.source_epoch == ddonirang_lang::SourceEpoch::V25)
                    && expr.is_work_end_request() => {}
            Stmt::Expr { expr, .. }
            | Stmt::Show { expr, .. }
            | Stmt::Inspect { expr, .. }
            | Stmt::Return { value: expr, .. } => {
                infer_expr(expr, symbols, call_results, unknown_names_allowed)?;
            }
            Stmt::If {
                id,
                condition,
                then_body,
                else_body,
                ..
            } => {
                let condition_type =
                    infer_expr(condition, symbols, call_results, unknown_names_allowed)?;
                if condition_type != StaticType::Bool && condition_type != StaticType::Unknown {
                    return Err(static_error(
                        "E_CHECK_TYPE_MISMATCH",
                        format!(
                            "만약 조건은 참거짓이어야 합니다: {}",
                            condition_type.label()
                        ),
                        condition,
                    ));
                }
                let mut then_symbols = symbols.clone();
                validate_root_statements(
                    &then_body.stmts,
                    &mut then_symbols,
                    call_results,
                    unknown_names_allowed,
                )?;
                let mut bodies = vec![then_symbols];
                if let Some(else_body) = else_body {
                    let mut else_symbols = symbols.clone();
                    validate_root_statements(
                        &else_body.stmts,
                        &mut else_symbols,
                        call_results,
                        unknown_names_allowed,
                    )?;
                    bodies.push(else_symbols);
                }
                bind_merged_names(*id, &bodies, symbols, call_results, unknown_names_allowed);
            }
            Stmt::DeclBlock { items, .. } => {
                for item in items {
                    if matches!(item.type_ref, TypeRef::Function { .. }) {
                        return Err(StaticDiagnostic {
                            code: "E_FUNCTION_WORLD_STORE", message: crate::function_call_graph::world_store_message(Some(&item.name)),
                            start: item.span.start, end: item.span.end,
                        });
                    }
                    let actual = item
                        .value
                        .as_ref()
                        .map(|value| {
                            infer_expr(value, symbols, call_results, unknown_names_allowed)
                        })
                        .transpose()?
                        .unwrap_or(StaticType::Unknown);
                    let declared = type_ref_kind(&item.type_ref);
                    symbols.insert(
                        item.name.clone(),
                        if declared == StaticType::Unknown {
                            if unknown_names_allowed && actual == StaticType::None {
                                StaticType::Unknown
                            } else {
                                actual
                            }
                        } else {
                            declared
                        },
                    );
                }
            }
            Stmt::While {
                condition, body, ..
            }
            | Stmt::Guard {
                condition, body, ..
            }
            | Stmt::HookWhenBecomes {
                condition, body, ..
            }
            | Stmt::HookWhile {
                condition, body, ..
            } => {
                infer_expr(condition, symbols, call_results, true)?;
                validate_root_statements(&body.stmts, &mut symbols.clone(), call_results, true)?;
            }
            Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } | Stmt::Hook { body, .. } => {
                validate_root_statements(&body.stmts, &mut symbols.clone(), call_results, true)?;
            }
            Stmt::ForEach {
                item,
                item_type,
                iterable,
                body,
                ..
            } => {
                let collection = infer_expr(iterable, symbols, call_results, unknown_names_allowed)?;
                let mut nested = symbols.clone();
                let declared = item_type.as_ref().map(type_ref_kind);
                let actual = match collection {
                    StaticType::Collection(element) => *element,
                    _ => StaticType::Unknown,
                };
                if let Some(expected) = &declared {
                    if actual != StaticType::Unknown && !static_types_compatible(expected, &actual) {
                        return Err(static_error("E_CHECK_TYPE_MISMATCH",
                            format!("반복 이름 {item}의 씨와 차림 원소의 씨가 다릅니다"), iterable));
                    }
                }
                nested.insert(item.clone(), declared.unwrap_or(actual));
                validate_root_statements(&body.stmts, &mut nested, call_results, true)?;
            }
            Stmt::Quantifier {
                variable,
                domain,
                body,
                ..
            } => {
                let mut nested = symbols.clone();
                nested.insert(variable.clone(), type_ref_kind(domain));
                validate_root_statements(&body.stmts, &mut nested, call_results, true)?;
            }
            Stmt::Choose {
                id,
                branches,
                else_body,
                ..
            } => {
                let mut bodies = Vec::new();
                for branch in branches {
                    infer_expr(
                        &branch.condition,
                        symbols,
                        call_results,
                        unknown_names_allowed,
                    )?;
                    let mut branch_symbols = symbols.clone();
                    validate_root_statements(
                        &branch.body.stmts,
                        &mut branch_symbols,
                        call_results,
                        true,
                    )?;
                    bodies.push(branch_symbols);
                }
                let mut else_symbols = symbols.clone();
                validate_root_statements(
                    &else_body.stmts,
                    &mut else_symbols,
                    call_results,
                    true,
                )?;
                bodies.push(else_symbols);
                bind_merged_names(*id, &bodies, symbols, call_results, unknown_names_allowed);
            }
            Stmt::Try { action, mode, body, .. } => {
                infer_expr(action, symbols, call_results, unknown_names_allowed)?;
                let mut nested = symbols.clone();
                match mode {
                    ddonirang_lang::TryMode::Probe => {
                        nested.insert("그것".into(), StaticType::Unknown);
                        validate_root_statements(&body.stmts, &mut nested, call_results, true)?;
                    }
                    ddonirang_lang::TryMode::Recovery { cause_span } => {
                        if cause_span.is_some() {
                            nested.insert("까닭".into(), StaticType::Unknown);
                        }
                        let mut recovery = (*call_results).clone();
                        recovery.require_recovery_names = true;
                        validate_root_statements(&body.stmts, &mut nested, &recovery, true)?;
                    }
                }
            }
            Stmt::Contract {
                condition,
                then_body,
                else_body,
                ..
            } => {
                infer_expr(condition, symbols, call_results, unknown_names_allowed)?;
                if let Some(body) = then_body {
                    validate_root_statements(
                        &body.stmts,
                        &mut symbols.clone(),
                        call_results,
                        true,
                    )?;
                }
                validate_root_statements(
                    &else_body.stmts,
                    &mut symbols.clone(),
                    call_results,
                    true,
                )?;
            }
            Stmt::Receive {
                sender,
                condition,
                binding,
                body,
                ..
            } => {
                for expr in sender.iter().chain(condition.iter()) {
                    infer_expr(expr, symbols, call_results, true)?;
                }
                let mut nested = symbols.clone();
                if let Some(name) = binding {
                    nested.insert(name.clone(), StaticType::Unknown);
                }
                validate_root_statements(&body.stmts, &mut nested, call_results, true)?;
            }
            Stmt::Send {
                sender,
                payload,
                receiver,
                ..
            } => {
                for expr in sender.iter().chain([payload, receiver]) {
                    infer_expr(expr, symbols, call_results, unknown_names_allowed)?;
                }
            }
            Stmt::PublicObservation { fields, .. } => {
                for field in fields {
                    infer_expr(&field.value, symbols, call_results, unknown_names_allowed)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// A name that every normally ending branch writes with one type continues
/// after the condition. Different known types leave it unbound.
fn bind_merged_names(
    condition: ddonirang_lang::NodeId, bodies: &[BTreeMap<String, StaticType>],
    symbols: &mut BTreeMap<String, StaticType>, calls: &StaticCallContext<'_>, unknown_names_allowed: bool,
) {
    for name in calls.branch_names.merged(condition) {
        if symbols.contains_key(name) { continue; }
        let mut kinds = bodies.iter().enumerate()
            .filter(|(branch, _)| calls.branch_names.branch_ends(condition, *branch))
            .filter_map(|(_, body)| body.get(name));
        let Some(first) = kinds.next() else { continue; };
        let mut merged = first.clone();
        let mut same = true;
        for kind in kinds {
            if merged == StaticType::Unknown || *kind == StaticType::Unknown { merged = StaticType::Unknown; }
            else if !static_types_compatible(&merged, kind) { same = false; }
        }
        if same {
            symbols.insert(name.clone(), if unknown_names_allowed { StaticType::Unknown } else { merged });
        }
    }
}

// Lifecycle bodies can bind world resources before authored root views read
// them. Admit those names, not arbitrary unknown names or callable locals.
// Their value/type remains runtime-checked; this does not initialize a resource.
pub(crate) fn collect_world_bindings(
    statements: &[Stmt],
    locals: &BTreeSet<String>,
    names: &mut BTreeSet<String>,
) {
    let mut locals = locals.clone();
    for statement in statements {
        // `{ … }하고` runs in place, also where a value is read. `한것`,
        // `인것`, `아닌것` and `해서` bodies must not write themselves, but a
        // `{ … }하고` wrapped in one of their expressions does, so they are
        // entered too; what they define stays theirs. A function value is a
        // callable whose locals do not become names visible in a root
        // authored view.
        for (_, _, body) in inplace_bodies(statement) { collect_world_bindings(&body.stmts, &locals, names); }
        match statement {
            Stmt::Definition { name, .. } => { locals.insert(name.clone()); }
            Stmt::DeclBlock { items, .. } => {
                for item in items { locals.insert(item.name.clone()); }
            }
            Stmt::Mutate { target, .. } => {
                if let ExprKind::Var(name) = &target.kind {
                    if !locals.contains(name) { names.insert(name.clone()); }
                }
            }
            Stmt::If { then_body, else_body, .. } => {
                collect_world_bindings(&then_body.stmts, &locals, names);
                if let Some(body) = else_body { collect_world_bindings(&body.stmts, &locals, names); }
            }
            Stmt::While { body, .. } | Stmt::Guard { body, .. }
            | Stmt::HookWhenBecomes { body, .. } | Stmt::HookWhile { body, .. }
            | Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. }
            | Stmt::Hook { body, .. } => collect_world_bindings(&body.stmts, &locals, names),
            Stmt::ForEach { item, body, .. } => {
                let mut nested = locals.clone(); nested.insert(item.clone());
                collect_world_bindings(&body.stmts, &nested, names);
            }
            Stmt::Quantifier { variable, body, .. } => {
                let mut nested = locals.clone(); nested.insert(variable.clone());
                collect_world_bindings(&body.stmts, &nested, names);
            }
            Stmt::Choose { branches, else_body, .. } => {
                for branch in branches { collect_world_bindings(&branch.body.stmts, &locals, names); }
                collect_world_bindings(&else_body.stmts, &locals, names);
            }
            // An arm of `에 따라` is a branch like `이면`: a plain write in it
            // binds the same world name. What the arm receives stays its own.
            Stmt::SumMatch { arms, default_body, .. } => {
                for arm in arms {
                    let mut nested = locals.clone();
                    nested.extend(arm.binder.iter().map(|binder| binder.pin.clone()));
                    collect_world_bindings(&arm.body.stmts, &nested, names);
                }
                if let Some(body) = default_body { collect_world_bindings(&body.stmts, &locals, names); }
            }
            Stmt::Try { mode, body, .. } => {
                let mut nested = locals.clone();
                match mode {
                    ddonirang_lang::TryMode::Probe => { nested.insert("그것".into()); }
                    ddonirang_lang::TryMode::Recovery { cause_span: Some(_) } => { nested.insert("까닭".into()); }
                    ddonirang_lang::TryMode::Recovery { cause_span: None } => {}
                }
                collect_world_bindings(&body.stmts, &nested, names);
            }
            Stmt::Contract { then_body, else_body, .. } => {
                if let Some(body) = then_body { collect_world_bindings(&body.stmts, &locals, names); }
                collect_world_bindings(&else_body.stmts, &locals, names);
            }
            // `식 -> 이름.` binds the name as `이름 <- 식.` does.
            Stmt::ResultFlow { destination, .. } => {
                if let ExprKind::Var(name) = &destination.kind {
                    if !locals.contains(name) { names.insert(name.clone()); }
                }
            }
            // A message handler binds world names; what it receives is its own.
            Stmt::Receive { binding, body, .. } => {
                let mut nested = locals.clone();
                nested.extend(binding.iter().cloned());
                collect_world_bindings(&body.stmts, &nested, names);
            }
            // These statements hold no body and bind no world name by a plain
            // write. Every statement is named here on purpose: a new kind of
            // statement must say whether its body is entered before it compiles.
            Stmt::DerivedBinding { .. } | Stmt::SumDefinition { .. } | Stmt::Send { .. } | Stmt::Expr { .. } | Stmt::Show { .. }
            | Stmt::Inspect { .. } | Stmt::PublicObservation { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. }
            | Stmt::Finish { .. } | Stmt::Return { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
        }
    }
}

/// The bodies in a statement's expressions that run where they stand.
pub(crate) use ddonirang_lang::effect_blocks::{inplace_bodies, inplace_children};

/// What a hook is written inside, by the words the author wrote.
enum Around { Branch(String), Arms(String), Loop(String), Hook(String), Other(String) }

/// The head of a statement as written: its text up to the body.
fn written_head(source: &str, span: &ddonirang_lang::Span) -> String {
    let text = source.get(span.start..span.end).unwrap_or_default();
    text.split('{').next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// RD-718: a hook stands only in a body that the run enters directly, the root
/// of a source or the start 움직씨 of a project. Inside a branch, a loop or
/// another hook it would work once per pass or only in one madi, without a
/// word. It is refused before the run, whether or not that branch would run.
fn reject_nested_hooks(source: &str, statements: &[Stmt], around: Option<&Around>) -> Result<(), StaticDiagnostic> {
    for statement in statements {
        let hook = match statement {
            Stmt::Hook { span, .. } | Stmt::HookWhenBecomes { span, .. } => Some((written_head(source, span), span)),
            _ => None,
        };
        if let (Some((head, span)), Some(around)) = (&hook, around) {
            let (outer, way) = match around {
                Around::Branch(word) => (word, format!("때를 정한 일을 밖에 두고 조건을 그 안에 적으세요: `{head} {{ (조건)이면 {{ … }}. }}.`")),
                Around::Arms(word) => {
                    // The example ends as the author's own branch does.
                    let tail = ["해보고 안되면", "해보고", "바탕으로"].into_iter()
                        .find(|tail| word.contains(tail)).unwrap_or("에 따라");
                    (word, format!("때를 정한 일을 밖에 두고 갈래를 그 안에 적으세요: `{head} {{ … {tail} {{ … }}. }}.`"))
                }
                Around::Loop(word) => (word, format!("때를 정한 일을 밖에 두고 되풀이를 그 안에 적으세요: `{head} {{ (번) 1..=3에 대해 {{ … }}. }}.`")),
                Around::Hook(word) => (word, "두 일을 나란히 적으세요. 바깥 일이 도는 때에만 할 일이면 안쪽에서 때를 적은 말을 빼고 그 일만 적으세요".to_string()),
                Around::Other(word) => (word, "때를 정한 일을 그 밖으로 옮겨 적으세요".to_string()),
            };
            return Err(StaticDiagnostic {
                code: "E_HOOK_NESTED",
                message: format!("`{outer}` 안에 `{head}`로 시작하는 일이 있습니다. 때를 정한 일은 원문의 맨 바깥이나 작품의 시작 움직씨 바로 안에만 적습니다. {way}"),
                start: span.start,
                end: span.end,
            });
        }
        for (_, _, body) in inplace_bodies(statement) {
            reject_nested_hooks(source, &body.stmts, Some(&Around::Other("{ … } 덩이".to_string())))?;
        }
        let inside = |body: &ddonirang_lang::Body, around: Around| reject_nested_hooks(source, &body.stmts, Some(&around));
        let head = |span: &ddonirang_lang::Span| written_head(source, span);
        match statement {
            Stmt::If { span, then_body, else_body, .. } => {
                inside(then_body, Around::Branch(head(span)))?;
                if let Some(body) = else_body { inside(body, Around::Branch("아니면".to_string()))?; }
            }
            Stmt::Choose { branches, else_body, .. } => {
                for branch in branches { inside(&branch.body, Around::Branch("고르기".to_string()))?; }
                inside(else_body, Around::Branch("고르기".to_string()))?;
            }
            Stmt::SumMatch { span, arms, default_body, .. } => {
                for arm in arms { inside(&arm.body, Around::Arms(head(span)))?; }
                if let Some(body) = default_body { inside(body, Around::Arms(head(span)))?; }
            }
            Stmt::Try { span, body, .. } => inside(body, Around::Arms(head(span)))?,
            Stmt::Contract { span, then_body, else_body, .. } => {
                if let Some(body) = then_body { inside(body, Around::Arms(head(span)))?; }
                inside(else_body, Around::Arms(head(span)))?;
            }
            Stmt::While { span, body, .. } | Stmt::Repeat { span, body, .. }
            | Stmt::ForEach { span, body, .. } | Stmt::Quantifier { span, body, .. } => inside(body, Around::Loop(head(span)))?,
            Stmt::Hook { span, body, .. } | Stmt::HookWhenBecomes { span, body, .. } => inside(body, Around::Hook(head(span)))?,
            Stmt::Guard { span, body, .. } | Stmt::RequiredBlock { span, body, .. }
            | Stmt::Receive { span, body, .. } => inside(body, Around::Other(head(span)))?,
            // A `(조건)인 동안` hook form and the older beat and lifecycle
            // units keep their own rules. A model event is not a statement.
            Stmt::HookWhile { .. } | Stmt::BeatBlock { .. } | Stmt::LifecycleBlock { .. } => {}
            Stmt::Definition { .. } | Stmt::DeclBlock { .. } | Stmt::Mutate { .. } | Stmt::ResultFlow { .. }
            | Stmt::DerivedBinding { .. } | Stmt::SumDefinition { .. } | Stmt::Send { .. } | Stmt::Expr { .. } | Stmt::Show { .. }
            | Stmt::Inspect { .. } | Stmt::PublicObservation { .. } | Stmt::MetaBlock { .. } | Stmt::Pragma { .. }
            | Stmt::Finish { .. } | Stmt::Return { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } => {}
        }
    }
    Ok(())
}

fn nested_hook_diagnostic(program: &CanonProgram) -> Result<(), StaticDiagnostic> {
    reject_nested_hooks(&program.origin.source, &program.root_stmts, None)?;
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if let Some(body) = &seed.body { reject_nested_hooks(&program.origin.source, &body.stmts, None)?; }
    }
    Ok(())
}

/// The same refusal for a program that is made without the static check, so
/// that every way into the engine says it before the run.
pub(crate) fn nested_hook(program: &CanonProgram) -> Option<(ddonirang_lang::Span, String)> {
    let error = nested_hook_diagnostic(program).err()?;
    Some((ddonirang_lang::Span { start: error.start, end: error.end }, format!("{}: {}", error.code, error.message)))
}

fn validate_minimal_root_program(program: &CanonProgram) -> Result<(), StaticDiagnostic> {
    nested_hook_diagnostic(program)?;
    if let Some(span) = program.origin.name_resolution()
        .and_then(|names| names.named_callable_root_value_reads().first())
    {
        let name = program.origin.source.get(span.start..span.end).unwrap_or_default();
        return Err(StaticDiagnostic {
            code: "E_CHECK_UNKNOWN_NAME",
            message: format!(
                "이 셈씨에서 바깥 실행값 '{name}'{particle} 직접 읽을 수 없습니다. 셈씨 안에서 정하세요. 거르기에는 한 값만 받는 셈씨를 쓰고, 바깥 값과 비교하려면 되풀이 안에서 직접 비교하세요.",
                particle = ddonirang_lang::name_particle(&name, "을")
            ),
            start: span.start,
            end: span.end,
        });
    }
    let mut call_results = BTreeMap::new();
    for TopLevelItem::SeedDef(seed) in &program.items {
        let result = seed.result_type.as_ref().map(type_ref_kind).unwrap_or(StaticType::Unknown);
        call_results.entry(seed.canonical_name.clone()).and_modify(|previous| {
            if *previous != result { *previous = StaticType::Unknown; }
        }).or_insert(result);
    }
    let branch_names = crate::branch_names::BranchNames::of_root(program);
    let inner_names = if program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
        crate::branch_names::root_inner_names(program, &branch_names)
    } else { BTreeMap::new() };
    let no_names = BTreeMap::new();
    let no_known = BTreeSet::new();
    let call_results=StaticCallContext {results:call_results,program:Some(program),require_recovery_names:false,recovery_known:&no_known,
        branch_names:&branch_names,inner_names:&inner_names};
    let mut symbols = BTreeMap::new();
    // The parser relocates authored top-level setup into a tick seed. The
    // runtime executes that setup before root statements; analysis must keep
    // its names and declared types visible there without exporting locals
    // from an ordinary callable's own declaration block.
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if !matches!(seed.canonical_name.as_str(), "매마디" | "매틱") { continue; }
        let Some(body) = &seed.body else { continue; };
        for statement in &body.stmts {
            if seed.is_relocated_top_level_setup(statement) {
                validate_root_statements(std::slice::from_ref(statement), &mut symbols, &call_results, false)?;
            }
        }
    }
    // One list for the check before the run and for the run itself: a name
    // that a lifecycle body sets is a world name wherever that body sits.
    let world_names = crate::branch_names::root_world_names(program);
    for name in world_names {
        symbols.entry(name).or_insert(StaticType::Unknown);
    }
    for statement in &program.root_stmts {
        if let Some(role)=ddonirang_lang::proof_authoring::identity_declaration_role(program,statement) {
            // Exact static carrier/operation references are not runtime values.
            // Ordinary unknown names and calls still use the unchanged pass.
            symbols.insert(role.name().to_string(),StaticType::Unknown);
        } else {
            validate_root_statements(std::slice::from_ref(statement),&mut symbols,&call_results,false)?;
        }
    }
    // A `안되면` body must know its names before it runs. Inside a callable
    // body, a world name that an 움직씨 writes is known there. Root bodies
    // keep the stricter rule: a name first bound there stays in that body.
    let mut recovery_known = BTreeSet::new();
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        if !matches!(seed.seed_kind, ddonirang_lang::SeedKind::Umjikssi) { continue; }
        if matches!(seed.canonical_name.as_str(), "매마디" | "매틱") { continue; }
        if let Some(body) = &seed.body {
            let params = seed.params.iter().map(|param| param.pin_name.clone()).collect();
            collect_world_bindings(&body.stmts, &params, &mut recovery_known);
        }
    }
    let call_results=StaticCallContext {inner_names:&no_names,..call_results};
    let callable_results=StaticCallContext {recovery_known:&recovery_known,..call_results.clone()};
    for item in &program.items {
        let TopLevelItem::SeedDef(seed) = item;
        let mut local = symbols.clone();
        for param in &seed.params {
            local.insert(param.pin_name.clone(), type_ref_kind(&param.type_ref));
        }
        let root_seed = matches!(seed.canonical_name.as_str(), "매마디" | "매틱");
        if let Some(body) = &seed.body {
            validate_root_statements(&body.stmts, &mut local, if root_seed { &call_results } else { &callable_results }, true)?;
        }
    }
    Ok(())
}

pub(crate) fn validate_program_for_execution(program: &CanonProgram) -> Result<(), String> {
    validate_minimal_root_program(program)
        .map_err(|error| format!("{}: {}", error.code, error.message))
}

/// A rejected numeric projection must not mask a more precise existing
/// source-category diagnostic. This never retries or admits execution.
pub(crate) fn existing_static_rejection(program:&CanonProgram)->Option<String> {
    existing_static_rejection_diagnostic(program, "", None).map(|diagnostic| diagnostic.message)
}

// The parser already replaces metadata lines with their original newlines.
// Reuse those exact capture facts; never recover a position from diagnostic prose.
pub(crate) fn static_span_in_original_source(program:&CanonProgram,source:&str,start:usize,end:usize)->Option<(usize,usize)> {
    let mapped=if source==program.origin.source {(start,end)}else{
        let meta=crate::file_meta::split_file_meta(source);
        if meta.stripped!=program.origin.source {return None;}
        (crate::file_meta::captured_source_offset(source,meta.meta_lines,start),
         crate::file_meta::captured_source_offset(source,meta.meta_lines,end))
    };
    source.get(mapped.0..mapped.1).map(|_|mapped)
}

/// Typed facts from the same canonical program and static checker invocation.
/// No source reparse or formatted-message recovery is used by the consumer.
pub(crate) fn existing_static_rejection_diagnostic(program:&CanonProgram,path:&str,original_source:Option<&str>)->Option<crate::preprocess::ExecutionDiagnostic> {
    let error=validate_minimal_root_program(program).err()?;
    let source=original_source.unwrap_or(&program.origin.source);
    // Invalid coordinates must remove only the location, never the rejection.
    // The checker remains the sole producer of code/message/span facts.
    let span=static_span_in_original_source(program,source,error.start,error.end);
    let diagnostic = render_static_diagnostic(error, path, source, span);
    // Only the caller's own source can be checked again in its spaced form.
    Some(match original_source {
        Some(source) if program.source_epoch==ddonirang_lang::SourceEpoch::V25 =>
            crate::attached_call_hint::explain(diagnostic,source,path),
        _ => diagnostic,
    })
}

pub(crate) fn authored_static_rejection(
    program: &DdnProgram, path: &str, source: &str,
) -> Option<crate::preprocess::ExecutionDiagnostic> {
    let canonical = program.canonical_program();
    let error = validate_minimal_root_program(canonical).err()?;
    let span = ddonirang_lang::Span::new(error.start, error.end);
    if let Some((original_path, original, text)) = program.embedded_original_site(span) {
        return Some(render_static_diagnostic(
            error, &original_path, text, Some((original.start, original.end)),
        ));
    }
    let span = static_span_in_original_source(canonical, source, error.start, error.end);
    let diagnostic = render_static_diagnostic(error, path, source, span);
    Some(if canonical.source_epoch == ddonirang_lang::SourceEpoch::V25 {
        crate::attached_call_hint::explain(diagnostic, source, path)
    } else { diagnostic })
}

fn render_static_diagnostic(
    error: StaticDiagnostic, path: &str, source: &str, span: Option<(usize, usize)>,
) -> crate::preprocess::ExecutionDiagnostic {
    let message=if let Some((start,_))=span {
        let prefix=&source[..start];
        let line=prefix.bytes().filter(|byte|*byte==b'\n').count()+1;
        let line_start=prefix.rfind('\n').map_or(0,|offset|offset+1);
        let column=prefix[line_start..].chars().count()+1;
        let line_end=source[line_start..].find('\n').map_or(source.len(),|offset|line_start+offset);
        format!("{}: {} ({}:{})\n{}\n{}^",error.code,error.message,line,column,&source[line_start..line_end]," ".repeat(column-1))
    }else{format!("{}: {}",error.code,error.message)};
    let diagnostic=crate::preprocess::ExecutionDiagnostic {
        code:error.code,message,source_path:path.into(),span,phase:"source_type_check",
        cause:None,offending_field:None,expected:None,actual:None,
    };
    diagnostic
}

/// The last check before execution, for a caller that needs no message.
pub(crate) fn passes_static_checks(program:&CanonProgram)->bool { validate_minimal_root_program(program).is_ok() }

#[derive(Clone, Debug, Deserialize)]
pub struct SourceAnalysisRequest {
    pub source_text: String,
    #[serde(default = "default_path")]
    pub path: String,
    pub analysis_generation: u64,
    #[serde(default = "default_profile")]
    pub source_profile_identity: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceAnalysisSpan {
    pub encoding: &'static str,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceAnalysisOriginalSourceSpan {
    pub coordinate_space: &'static str,
    pub encoding: &'static str,
    pub half_open: bool,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceAnalysisRepairProposal {
    pub schema: &'static str,
    pub fix_id: &'static str,
    pub source_revision_identity: String,
    pub analysis_generation: u64,
    pub diagnostic_identity: String,
    pub original_source_span: SourceAnalysisOriginalSourceSpan,
    pub expected_text: String,
    pub replacement_text: String,
    pub proposal_identity: String,
    pub explanation: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceAnalysisDiagnostic {
    pub code: String,
    pub severity: &'static str,
    pub message: String,
    pub path: String,
    pub span: Option<SourceAnalysisSpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic_identity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair_proposal: Option<SourceAnalysisRepairProposal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AccessName {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AccessSide {
    pub known: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<&'static str>,
    pub names: Vec<AccessName>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WordAccess {
    pub name: String,
    pub line: usize,
    pub column: usize,
    pub reads: AccessSide,
    pub writes: AccessSide,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SourceAnalysisSnapshot {
    pub schema: &'static str,
    pub source_revision_identity: String,
    pub analysis_generation: u64,
    pub source_profile_identity: String,
    pub outcome: &'static str,
    pub diagnostics: Vec<SourceAnalysisDiagnostic>,
    /// Read-only parsed-source fact; absence means unknown, never proved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof_source_present: Option<bool>,
    /// Names found in the source, independent of whether their values are ready.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_world_names: Option<Vec<String>>,
    /// Static effects by authored definition. No execution or example checking.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_access: Option<Vec<WordAccess>>,
}

fn parsed_proof_source_present(program: &CanonProgram) -> bool {
    fn proof_type(ty: &TypeRef) -> bool {
        match ty {
            TypeRef::AlgebraEquality { .. } | TypeRef::CardCallEquality { .. } | TypeRef::AlgebraNonzero { .. }
                | TypeRef::StructureLaw { .. } | TypeRef::PropositionConjunction(_) => true,
            TypeRef::Tuple(items) => items.iter().any(proof_type),
            TypeRef::Applied { args, .. } => args.iter().any(proof_type),
            TypeRef::Function { params, result } => params.iter().any(proof_type) || proof_type(result),
            TypeRef::Tensor { element, .. } => proof_type(element),
            _ => false,
        }
    }
    program.items.iter().any(|item| {
        let TopLevelItem::SeedDef(seed) = item;
        seed.proof_header.is_some() || seed.result_type.as_ref().is_some_and(proof_type)
            || seed.params.iter().any(|pin| proof_type(&pin.type_ref))
    })
}

fn default_path() -> String {
    "lesson.ddn".to_string()
}

fn default_profile() -> String {
    String::new()
}

fn source_revision_identity(source: &str) -> String {
    format!("blake3:{}", blake3::hash(source.as_bytes()).to_hex())
}

fn deterministic_identity(domain: &str, parts: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    for part in parts {
        hasher.update(&(part.len() as u64).to_be_bytes());
        hasher.update(part);
    }
    format!("{domain}:blake3:{}", hasher.finalize().to_hex())
}

pub(crate) fn raw_chaebi_header_colon_spans(source: &str) -> Option<Vec<(usize, usize)>> {
    let tokens = Lexer::new(source).tokenize().ok()?;
    let mut spans = Vec::new();
    for window in tokens.windows(3) {
        let is_chaebi = match &window[0].kind {
            TokenKind::Ident(name) | TokenKind::Josa(name) => name == "채비",
            _ => false,
        };
        if is_chaebi
            && matches!(window[1].kind, TokenKind::Colon)
            && matches!(window[2].kind, TokenKind::LBrace)
        {
            spans.push((window[1].span.start, window[1].span.end));
        }
    }
    Some(spans)
}

fn is_chaebi_header_warning(warning: &DdnParseWarning) -> bool {
    warning.code == "W_BLOCK_HEADER_COLON_DEPRECATED" && warning.message.contains("`채비:`")
}

fn authoritative_repair_proposal(
    source: &str,
    revision: &str,
    generation: u64,
    occurrence_index: usize,
    original_span: (usize, usize),
) -> Option<(String, SourceAnalysisRepairProposal)> {
    let (start, end) = original_span;
    if source.get(start..end)? != ":" {
        return None;
    }
    let generation_bytes = generation.to_be_bytes();
    let occurrence_bytes = (occurrence_index as u64).to_be_bytes();
    let start_bytes = (start as u64).to_be_bytes();
    let end_bytes = (end as u64).to_be_bytes();
    let diagnostic_identity = deterministic_identity(
        "ddn.source_analysis_diagnostic.candidate.v1",
        &[
            revision.as_bytes(),
            &generation_bytes,
            b"W_BLOCK_HEADER_COLON_DEPRECATED",
            &occurrence_bytes,
            &start_bytes,
            &end_bytes,
        ],
    );
    let proposal_identity = deterministic_identity(
        "ddn.source_analysis_repair_proposal.candidate.v1",
        &[
            revision.as_bytes(),
            diagnostic_identity.as_bytes(),
            &start_bytes,
            &end_bytes,
            b":",
            b"",
        ],
    );
    let proposal = SourceAnalysisRepairProposal {
        schema: REPAIR_PROPOSAL_SCHEMA,
        fix_id: REMOVE_SETUP_COLON_FIX_ID,
        source_revision_identity: revision.to_string(),
        analysis_generation: generation,
        diagnostic_identity: diagnostic_identity.clone(),
        original_source_span: SourceAnalysisOriginalSourceSpan {
            coordinate_space: "original-source",
            encoding: "utf-8-byte",
            half_open: true,
            start,
            end,
        },
        expected_text: ":".to_string(),
        replacement_text: String::new(),
        proposal_identity,
        explanation: "비권장 블록 헤더의 콜론을 제거합니다.",
    };
    Some((diagnostic_identity, proposal))
}

fn accepted_diagnostics(
    source: &str,
    path: &str,
    revision: &str,
    generation: u64,
    warnings: &[DdnParseWarning],
) -> Vec<SourceAnalysisDiagnostic> {
    let repairable_count = warnings
        .iter()
        .filter(|warning| is_chaebi_header_warning(warning))
        .count();
    let raw_spans =
        raw_chaebi_header_colon_spans(source).filter(|spans| spans.len() == repairable_count);
    let mut repairable_ordinal = 0usize;

    warnings
        .iter()
        .map(|warning| {
            let repair = if is_chaebi_header_warning(warning) {
                let ordinal = repairable_ordinal;
                repairable_ordinal += 1;
                raw_spans.as_ref().and_then(|spans| {
                    spans.get(ordinal).and_then(|span| {
                        authoritative_repair_proposal(source, revision, generation, ordinal, *span)
                    })
                })
            } else {
                None
            };
            let (diagnostic_identity, repair_proposal) = match repair {
                Some((identity, proposal)) => (Some(identity), Some(proposal)),
                None => (None, None),
            };
            SourceAnalysisDiagnostic {
                code: warning.code.clone(),
                severity: "warning",
                message: warning.message.clone(),
                path: path.to_string(),
                span: Some(SourceAnalysisSpan {
                    encoding: "utf-8-byte",
                    start: warning.span_start,
                    end: warning.span_end,
                }),
                diagnostic_identity,
                repair_proposal,
            }
        })
        .collect()
}

fn diagnostic_code(message: &str) -> String {
    let Some(start) = message.find("E_") else {
        return "E_PARSE".to_string();
    };
    let tail = &message[start..];
    let end = tail
        .char_indices()
        .find_map(|(index, ch)| {
            if index > 0 && !(ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') {
                Some(index)
            } else {
                None
            }
        })
        .unwrap_or(tail.len());
    tail[..end].to_string()
}

fn byte_offset_for_line_column(source: &str, target_line: usize, target_column: usize) -> Option<usize> {
    let mut line = 1usize;
    let mut column = 1usize;
    for (offset, ch) in source.char_indices() {
        if line == target_line && column == target_column {
            return Some(offset);
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line == target_line && column == target_column).then_some(source.len())
}

pub(crate) fn formatted_error_span(source: &str, message: &str) -> Option<SourceAnalysisSpan> {
    let (start, end) = if message.starts_with("E_BOIM_LEGACY_REMOVED:") {
        let span = ddonirang_lang::frontdoor::legacy_boim_surface_span(source)?;
        (span.start, span.end)
    } else if message.starts_with("E_SOURCE_UTF8_BOM_FORBIDDEN:") {
        let bom = '\u{feff}';
        source.starts_with(bom).then_some((0, bom.len_utf8()))?
    } else if let Some((_, rest)) = message.split_once("Some(Span { start: ") {
        let (start, rest) = rest.split_once(", end: ")?;
        let (end, _) = rest.split_once(" }")?;
        (start.parse::<usize>().ok()?, end.parse::<usize>().ok()?)
    } else {
        let (prefix, _) = message.split_once(")\n")?;
        let (_, location) = prefix.rsplit_once('(')?;
        let (line, column) = location.split_once(':')?;
        let start = byte_offset_for_line_column(source, line.parse().ok()?, column.parse().ok()?)?;
        let end = source[start..].chars().next().map_or(start, |ch| start + ch.len_utf8());
        (start, end)
    };
    source.get(start..end)?;
    Some(SourceAnalysisSpan { encoding: "utf-8-byte", start, end })
}

pub fn analyze_source(request: SourceAnalysisRequest) -> SourceAnalysisSnapshot {
    let revision = source_revision_identity(&request.source_text);
    // Model syntax has its own existing typed frontdoor. Do not send its
    // '= 모형' declaration through the ordinary v25 definition migration check.
    if request.source_profile_identity == V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY
        && ddonirang_lang::has_model_surface(&request.source_text)
    {
        return analyze_model_source(request, revision);
    }
    let program = if request.source_profile_identity == STRICT_SOURCE_PROFILE_IDENTITY {
        // Keep classified modern syntax failures in the exact authored bytes.
        // Successful parses and generic legacy syntax misses still use the
        // existing strict lifecycle; this does not change profile admission.
        if let Err(error) = crate::preprocess::raw_frontdoor_execution_mode_decision(
            &request.source_text, &request.path)
        {
            return finish_source_analysis_diagnostic(request, revision, error);
        }
        DdnProgram::from_source_with_mode(&request.source_text, &request.path, ParseMode::Strict)
    } else {
        let profile = match resolve_supported_source_profile(Some(&request.source_profile_identity))
        {
            Ok(profile) => profile,
            Err(error) => {
                return SourceAnalysisSnapshot {
                    schema: SOURCE_ANALYSIS_SNAPSHOT_SCHEMA,
                    source_revision_identity: revision,
                    analysis_generation: request.analysis_generation,
                    source_profile_identity: request.source_profile_identity,
                    outcome: "UNSUPPORTED",
                    proof_source_present: None, new_world_names: None, word_access: None,
                    diagnostics: vec![SourceAnalysisDiagnostic {
                        code: error.code.to_string(),
                        severity: "error",
                        message: error.message,
                        path: request.path,
                        span: None,
                        diagnostic_identity: None,
                        repair_proposal: None,
                    }],
                };
            }
        };
        let program=DdnProgram::from_supported_source_profile_diagnostic_with_host(
            &request.source_text,&request.path,ParseMode::Strict,profile,
            crate::ddn_runtime::default_age_target(),None);
        return finish_typed_source_analysis(request,revision,program);
    };

    finish_source_analysis(request, revision, program)
}

fn analyze_model_source(request: SourceAnalysisRequest, revision: String) -> SourceAnalysisSnapshot {
    let diagnostics = match ddonirang_lang::parse_model_program_with_source_file(&request.source_text, &request.path) {
        Ok(program) => program.ir.diagnostics.iter().map(|item| SourceAnalysisDiagnostic {
            code: item.candidate_code.to_string(), severity: match item.severity {
                "error_candidate" => "error",
                severity => severity,
            },
            message: item.message.clone(), path: request.path.clone(),
            span: Some(SourceAnalysisSpan { encoding: "utf-8-byte", start: item.provenance.start, end: item.provenance.end }),
            diagnostic_identity: None, repair_proposal: None,
        }).collect::<Vec<_>>(),
        Err(error) => vec![SourceAnalysisDiagnostic {
            code: error.candidate_code.to_string(), severity: "error", message: error.message,
            path: request.path.clone(),
            span: Some(SourceAnalysisSpan { encoding: "utf-8-byte", start: error.span.start, end: error.span.end }),
            diagnostic_identity: None, repair_proposal: None,
        }],
    };
    let outcome = if diagnostics.iter().any(|item| item.severity == "error") { "REJECTED" } else { "ACCEPTED" };
    SourceAnalysisSnapshot { schema: SOURCE_ANALYSIS_SNAPSHOT_SCHEMA, source_revision_identity: revision,
        analysis_generation: request.analysis_generation, source_profile_identity: request.source_profile_identity,
        new_world_names: None, word_access: None, proof_source_present: if outcome == "ACCEPTED" { Some(false) } else { None }, outcome, diagnostics }
}

/// Compilation-local facts stay bound to the actual supplied context. The
/// existing snapshot wire contains no durable language/profile authority.
pub struct FirstCallableSourceAnalysis {
    snapshot: SourceAnalysisSnapshot,
    context: std::sync::Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>,
}

impl FirstCallableSourceAnalysis {
    pub fn snapshot(&self) -> &SourceAnalysisSnapshot { &self.snapshot }
    pub fn is_current_for(&self, source: &str, generation: u64,
        context: &std::sync::Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>) -> bool {
        self.snapshot.source_revision_identity == source_revision_identity(source)
            && self.snapshot.analysis_generation == generation
            && std::sync::Arc::ptr_eq(&self.context, context)
    }
    pub fn original_declaration(&self) -> Result<ddonirang_lang::ddl::FirstCallableJaDeclarationBinding<'_>, ddonirang_lang::ddl::DdlError> {
        let registration = ddonirang_lang::ddl::FIRST_CALLABLE_JA_REGISTRATION;
        ddonirang_lang::ddl::bind_first_callable_ja_declaration(self.context.original_public(),
            registration.language_profile_identity, registration.registration_revision)
    }
}

pub fn analyze_source_with_first_callable_context(request: SourceAnalysisRequest,
    context: std::sync::Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>) -> FirstCallableSourceAnalysis {
    let snapshot = if resolve_supported_source_profile(Some(&request.source_profile_identity)).is_err() {
        analyze_source(request)
    } else {
        let revision = source_revision_identity(&request.source_text);
        let program = DdnProgram::from_first_callable_registered_source(&request.source_text, &request.path, context.clone());
        finish_source_analysis(request, revision, program)
    };
    FirstCallableSourceAnalysis { snapshot, context }
}

/// Analyze only the exact consumer admitted by the existing general public
/// callable owner. URI/version selection stays with the LSP snapshot owner;
/// request.path is that selection's verified stored consumer path, not a URI guess.
/// This internal entry neither issues registration nor falls back to plain parsing.
pub(crate) fn analyze_source_with_public_callable_owner(
    request: SourceAnalysisRequest,
    owner: std::sync::Arc<crate::authored_project::PublicCallableAuthoredContext>,
) -> SourceAnalysisSnapshot {
    let revision=source_revision_identity(&request.source_text);
    if request.source_profile_identity != owner.consumer_source_profile() {
        return finish_source_analysis(request,revision,Err("E_DDL_CONSUMER_STALE: 선택한 등록 원문의 프로필과 분석 요청이 다릅니다".into()));
    }
    let mut diagnostic=None;
    let program=DdnProgram::from_public_callable_authored_source_diagnostic(
        &request.source_text,&request.path,owner,Some(&mut diagnostic));
    match diagnostic {
        Some(error)=>finish_source_analysis_diagnostic(request,revision,error),
        None=>finish_source_analysis(request,revision,program),
    }
}

fn finish_typed_source_analysis(request:SourceAnalysisRequest,revision:String,
    program:Result<DdnProgram,crate::preprocess::ExecutionDiagnostic>)->SourceAnalysisSnapshot {
    match program {
        Err(error)=>finish_source_analysis_diagnostic(request,revision,error),
        Ok(program)=>finish_source_analysis(request,revision,Ok(program)),
    }
}

fn finish_source_analysis_diagnostic(request:SourceAnalysisRequest,revision:String,
    error:crate::preprocess::ExecutionDiagnostic)->SourceAnalysisSnapshot {
    if let Some((start,end))=error.span.filter(|&(start,end)|request.source_text.get(start..end).is_some()) {
        let mut diagnostics = Vec::new();
        // Generic unification has two competing required inputs. Its typed
        // execution envelope represents the first as the related location.
        // Source analysis retains the established two rows in source order.
        if error.code == "E_GENERIC_UNIFY_CONFLICT" {
            if let Some(related) = error.cause.as_deref().filter(|cause| {
                cause.code == error.code && cause.source_path == request.path
            }) {
                if let Some((first_start, first_end)) = related.span.filter(|&(a, b)| {
                    (a, b) != (start, end) && request.source_text.get(a..b).is_some()
                }) {
                    diagnostics.push(SourceAnalysisDiagnostic {
                        code: related.code.into(), severity: "error", message: related.message.clone(),
                        path: related.source_path.clone(), span: Some(SourceAnalysisSpan {
                            encoding: "utf-8-byte", start: first_start, end: first_end,
                        }), diagnostic_identity: None, repair_proposal: None,
                    });
                }
            }
        }
        // A refused derived expression keeps the code that its own text starts with.
        let code=if error.code=="E_PARSE"&&error.message.starts_with("E_DERIVED_"){diagnostic_code(&error.message)}else{error.code.into()};
        diagnostics.push(SourceAnalysisDiagnostic {code,severity:"error",message:error.message,
            path:error.source_path,span: Some(SourceAnalysisSpan{encoding:"utf-8-byte",start,end}),
            diagnostic_identity:None,repair_proposal:None});
        SourceAnalysisSnapshot {schema:SOURCE_ANALYSIS_SNAPSHOT_SCHEMA,
            source_revision_identity:revision,analysis_generation:request.analysis_generation,
            source_profile_identity:request.source_profile_identity,outcome:"REJECTED",proof_source_present:None,new_world_names:None,word_access:None,
            diagnostics}
    } else {
        finish_source_analysis(request,revision,Err(error.message))
    }
}

fn finish_source_analysis(request: SourceAnalysisRequest, revision: String,
    program: Result<DdnProgram, String>) -> SourceAnalysisSnapshot {
    match program {
        Ok(program) => {
            let mut diagnostics = accepted_diagnostics(
                &request.source_text,
                &request.path,
                &revision,
                request.analysis_generation,
                &program.entry_source_parse_warnings(),
            );
            // 다른 이름씨끼리의 같음은 늘 거짓이다. 실행은 그대로 두고 여기서만 알린다.
            for (span, left, right) in program.distinct_nominal_comparisons() {
                let (left, right) = (crate::condition_hooks::without_addresses(left), crate::condition_hooks::without_addresses(right));
                let (start, end) = static_span_in_original_source(program.canonical_program(), &request.source_text, span.start, span.end)
                    .unwrap_or((span.start, span.end));
                diagnostics.push(SourceAnalysisDiagnostic {
                    code: "W_NOMINAL_COMPARE_DISTINCT".to_string(),
                    severity: "warning",
                    message: format!("`{left}`{particle_2} `{right}`{particle} 서로 다른 이름씨입니다. 둘을 `==`로 견주면 늘 거짓이고 `!=`로 견주면 늘 참입니다. 칸의 값을 견주려면 `.칸이름`으로 꺼내 견주세요.",
                        particle_2 = ddonirang_lang::name_particle(&left, "와"),
                        particle = ddonirang_lang::name_particle(&right, "는")),
                    path: request.path.clone(),
                    span: request.source_text.get(start..end).map(|_| SourceAnalysisSpan { encoding: "utf-8-byte", start, end }),
                    diagnostic_identity: None,
                    repair_proposal: None,
                });
            }
            let mut outcome = "ACCEPTED";
            if request.source_profile_identity == V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY {
                if let Err(mut error) = validate_minimal_root_program(program.canonical_program()) {
                    if let Some((start,end))=static_span_in_original_source(program.canonical_program(),&request.source_text,error.start,error.end){error.start=start;error.end=end;}
                    outcome = "REJECTED";
                    diagnostics.push(SourceAnalysisDiagnostic {
                        code: error.code.to_string(),
                        severity: "error",
                        message: crate::attached_call_hint::explained(
                            error.code, error.message, &request.source_text, &request.path),
                        path: request.path.clone(),
                        span: Some(SourceAnalysisSpan {
                            encoding: "utf-8-byte",
                            start: error.start,
                            end: error.end,
                        }),
                        diagnostic_identity: None,
                        repair_proposal: None,
                    });
                }
            }
            SourceAnalysisSnapshot {
                schema: SOURCE_ANALYSIS_SNAPSHOT_SCHEMA,
                source_revision_identity: revision.clone(),
                analysis_generation: request.analysis_generation,
                source_profile_identity: request.source_profile_identity,
                outcome,
                new_world_names: (outcome == "ACCEPTED"
                    && program.canonical_program().source_epoch == ddonirang_lang::SourceEpoch::V25)
                    .then(|| crate::branch_names::new_world_names(program.canonical_program())),
                word_access: (outcome == "ACCEPTED"
                    && program.canonical_program().source_epoch == ddonirang_lang::SourceEpoch::V25)
                    .then(|| {
                        let mut words: Vec<_> = crate::branch_names::word_access(program.canonical_program())
                            .into_values().collect();
                        words.sort_by_key(|word| (word.line, word.column));
                        words
                    }),
                proof_source_present: Some(parsed_proof_source_present(program.canonical_program())),
                diagnostics,
            }
        }
        Err(message) => {
            let generic=crate::numeric_constraint_plan::generic_source_diagnostic(&request.source_text,&message);
            let code=generic.as_ref().map(|facts|facts.code.to_owned()).unwrap_or_else(||diagnostic_code(&message));
            let spans=generic.map(|facts|facts.spans.into_iter().map(|span|Some(SourceAnalysisSpan {
                encoding:"utf-8-byte",start:span.start,end:span.end,
            })).collect::<Vec<_>>()).filter(|spans| !spans.is_empty())
                .unwrap_or_else(||vec![formatted_error_span(&request.source_text,&message)]);
            SourceAnalysisSnapshot {
            schema: SOURCE_ANALYSIS_SNAPSHOT_SCHEMA,
            source_revision_identity: revision,
            analysis_generation: request.analysis_generation,
            source_profile_identity: request.source_profile_identity,
            outcome: if code == "E_MULTILANG_CONTEXT_REQUIRED" { "UNSUPPORTED" } else { "REJECTED" },
            proof_source_present: None, new_world_names: None, word_access: None,
            diagnostics: spans.into_iter().map(|span|SourceAnalysisDiagnostic {
                code: code.clone(),
                severity: "error",
                span,
                message: message.clone(),
                path: request.path.clone(),
                diagnostic_identity: None,
                repair_proposal: None,
            }).collect(),
        }},
    }
}

pub fn source_analysis_snapshot_json(request_json: &str) -> Result<String, String> {
    let request: SourceAnalysisRequest = serde_json::from_str(request_json)
        .map_err(|error| format!("E_SOURCE_ANALYSIS_REQUEST_INVALID {error}"))?;
    serde_json::to_string(&analyze_source(request))
        .map_err(|error| format!("E_SOURCE_ANALYSIS_SERIALIZE_FAILED {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparing_two_different_name_kinds_is_noted_without_rejecting() {
        let head = "학생번호:이름씨 := { 번호:바른수. }. 물건번호:이름씨 := { 번호:바른수. }. 미리 := (번호=3)인 학생번호. 등불 := (번호=3)인 물건번호. 둘째 := (번호=4)인 학생번호. ";
        let noted = analyze_source(request(&format!("{head}(미리 == 등불) 보여주기. (미리 != 등불) 보여주기."), 1, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(noted.outcome, "ACCEPTED");
        assert_eq!(noted.diagnostics.iter().map(|row| (row.code.as_str(), row.severity)).collect::<Vec<_>>(),
            vec![("W_NOMINAL_COMPARE_DISTINCT", "warning"); 2]);
        assert!(noted.diagnostics.iter().all(|row| row.message.contains("`학생번호`") && row.message.contains("`물건번호`") && row.span.is_some()));
        let quiet = analyze_source(request(&format!("{head}(미리 == 둘째) 보여주기. (미리.번호 == 등불.번호) 보여주기."), 2, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(quiet.outcome, "ACCEPTED");
        assert!(quiet.diagnostics.is_empty(), "{:?}", quiet.diagnostics.iter().map(|row| &row.code).collect::<Vec<_>>());
    }

    #[test]
    fn parsed_proof_presence_is_syntax_not_word_or_verdict() {
        let ordinary=analyze_source(request("글 := \"보임\". 글 보여주기.",7,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(ordinary.proof_source_present,Some(false));
        let proof=analyze_source(request("(값:나눔수~을, 근거:(값 =:= 값)보임~로) 확인:(값 =:= 값)보임:셈씨 := { 확인 <- 근거. }.",8,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(proof.proof_source_present,Some(true),"{:?}",proof.diagnostics);
        assert_eq!(proof.analysis_generation,8);
        let broken=analyze_source(request("(값:나눔수~을,",9,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(broken.proof_source_present,None);
    }

    #[test]
    fn vc13_tuple_static_selection_has_position_specific_types() {
        for source in [
            "묶음 := (1,\"가\",참). 결과 := 묶음[0] + 2.",
            "묶음 := (1,\"가\",참). 결과 := 묶음[1..2][0] + \"나\".",
            "묶음 := (1,\"가\"). 묶음[0..2] <- (2,\"나\").",
        ] {
            let snapshot=analyze_source(request(source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"ACCEPTED","{source}: {:?}",snapshot.diagnostics);
        }
        for source in [
            "묶음 := (1,\"가\"). 위치 := 0. 결과 := 묶음[위치].",
            "묶음 := (1,\"가\"). 결과 := 묶음[2].",
            "묶음 := (1,\"가\"). 결과 := 묶음[1] * 2.",
            "묶음 := (1,\"가\"). 묶음[0..2] <- (2,참).",
        ] {
            let snapshot=analyze_source(request(source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"REJECTED","{source}: {:?}",snapshot.diagnostics);
        }
    }

    #[test]
    fn vc13_tuple_constant_arithmetic_rejects_dynamic_or_failed_numbers() {
        for expression in ["1 + 0", "2 / 2", "1.5 - 0.5", "0.5 * 2", "1.0", "(1 / 3) * 3", "(1 / 3) * 3 + 0.0"] {
            let source=format!("묶음 := (1,\"가\"). 결과 := 묶음[({expression})] + \"나\".");
            let snapshot=analyze_source(request(&source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"ACCEPTED","{source}: {:?}",snapshot.diagnostics);
        }
        for expression in ["위치 + 0", "3 / 2", "1 - 2", "4 / 2", "2 / 0", "2147483647 + 1", "0.99999999999"] {
            let source=format!("위치 := 1. 묶음 := (1,\"가\"). 결과 := 묶음[({expression})].");
            let snapshot=analyze_source(request(&source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"REJECTED","{source}: {:?}",snapshot.diagnostics);
            assert_eq!(snapshot.diagnostics[0].code,"E_CHECK_TUPLE_SELECTION","{source}");
            assert!(snapshot.diagnostics[0].span.as_ref().unwrap().start>0,"selection diagnostic must not point to the document start");
        }
    }

    #[test]
    fn declared_collection_does_not_hide_known_mixed_members_as_unknown() {
        for source in [
            "목록:(바른수)차림 := 차림[1,\"가\"].",
            "목록:(바른수)차림 := 차림[1,2]. 목록 <- 차림[3,\"가\"].",
            "목록:((바른수)차림)차림 := 차림[차림[1,\"가\"]].",
            "목록:((바른수)차림)차림 := 차림[차림[1,2]]. 목록[0] <- 차림[3,\"가\"].",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "REJECTED", "{source}: {:?}", snapshot.diagnostics);
            assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH");
        }
        for source in [
            "목록:(바른수)차림 := 차림[1,2]. 목록 <- 차림[3,4].",
            "목록:((바른수)차림)차림 := 차림[차림[1,2]]. 목록[0] <- 차림[3,4].",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "ACCEPTED", "{source}: {:?}", snapshot.diagnostics);
        }
    }

    #[test]
    fn homogeneous_collection_selection_preserves_element_type() {
        for source in [
            "목록:(바른수)차림 := 차림[1,2]. 결과 := 목록[0] + \"가\".",
            "목록 := 차림[\"가\",\"나\"]. 결과 := 목록[0] * 2.",
            "목록 := 차림[차림[\"가\"]]. 결과 := 목록[0][0] * 2.",
            "(목록:(바른수)차림) 계산:바른수:셈씨 := { 계산 <- 목록[0] + \"가\". }.",
            "목록:(바른수)차림 := 차림[\"가\"].",
            "목록:(바른수)차림 := 차림[1,2]. 목록[0] <- \"가\".",
            "목록:(바른수)차림 := 차림[1,2]. \"가\" -> 목록[0].",
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 결과 := 부분[0] + \"가\".",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "REJECTED", "{source}: {:?}", snapshot.diagnostics);
            assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH");
        }
        for source in [
            "목록:(바른수)차림 := 차림[1,2]. 결과 := 목록[0] + 3.",
            "목록:(바른수)차림 := () 차림.",
            "목록 := 차림[차림[\"가\"]]. 결과 := 목록[0][0] + \"나\".",
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 결과 := 부분[0] + 3.",
            "목록:(바른수)차림 := 차림[1,2]. 목록[0] <- 3. 4 -> 목록[1].",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "ACCEPTED", "{source}: {:?}", snapshot.diagnostics);
        }
    }

    #[test]
    fn vc04_b01_range_preserves_live_homogeneous_element_owner() {
        for source in [
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 결과 := 부분[0] + 3. 결과 보여주기.",
            "목록 := 차림[1,2,3]. 별칭 := 목록. 부분 := 별칭[1..3]. 다시 := 부분[0..1]. 결과 := 다시[0] + 3. 결과 보여주기.",
            "목록 := 차림[차림[1,2],차림[3,4]]. 부분 := 목록[1..2]. 결과 := 부분[0][0] + 3. 결과 보여주기.",
            "목록 := 차림[\"가\",\"나\"]. 부분 := 목록[1..2]. 결과 := 부분[0] + \"다\". 결과 보여주기.",
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 결과 := 부분[0] + 0.2. 결과 보여주기.",
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 결과:나눔수 := 부분[0] + 1/3. 결과 보여주기.",
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. (부분[0] + 0.2) 보여주기.",
            "목록 := 차림[1,2]. 부분 := 목록[0..2]. 결과 := 부분[1] + 3. 결과 보여주기.",
            "목록 := 차림[10,20,30,40]. 부분 := 목록[1..4]. 결과 := 부분[2] + 3. 결과 보여주기.",
        ] {
            let snapshot=analyze_source(request(source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"ACCEPTED","{source}: {:?}",snapshot.diagnostics);
        }
        for source in [
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 결과 := 부분[0] + \"가\".",
            "목록 := 차림[1,\"가\"]. 부분 := 목록[1..2]. 결과 := 부분[0] + 3.",
            "목록 := 차림[1,2]. 부분 := 목록[0..1]. 목록 <- 차림[\"가\",\"나\"]. 결과 := 부분[0] + 3.",
            "목록 := 차림[]. 부분 := 목록[0..0]. 결과 := 부분[0] + 3.",
            "가방 <- (0,차림[1]) 무작위가방.만들기. 미리 <- (가방,1) 무작위가방.미리보기. 부분 := 미리[0..1]. 결과:셈수 := 부분[0].",
        ] {
            let snapshot=analyze_source(request(source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"REJECTED","{source}: {:?}",snapshot.diagnostics);
        }
    }

    #[test]
    fn text_grapheme_selection_preserves_known_result_type() {
        for source in [
            "글 := \"👨‍👩‍👧‍👦가\". 결과 := 글[0] + 1.",
            "글 := \"가\". 결과 := 글[0] 그리고 참.",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "REJECTED", "{source}: {:?}", snapshot.diagnostics);
            assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH");
        }
        for source in [
            "글 := \"👨‍👩‍👧‍👦가\". 결과 := 글[0] + \"나\".",
            "(외부값:값) 계산:움직씨 := { 결과 := 외부값[0]. }",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "ACCEPTED", "{source}: {:?}", snapshot.diagnostics);
        }
    }

    fn request(source: &str, generation: u64, profile: &str) -> SourceAnalysisRequest {
        SourceAnalysisRequest {
            source_text: source.to_string(),
            path: "lesson.ddn".to_string(),
            analysis_generation: generation,
            source_profile_identity: profile.to_string(),
        }
    }

    #[test]
    fn first_value_and_shadowed_pin_are_reported_before_execution() {
        let check = |source: &str| analyze_source(request(source, 1, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        let later = check("물 := 3. 물 <- (3) 셈수로. 물 보여주기.");
        assert_eq!(later.outcome, "REJECTED");
        assert!(later.diagnostics.iter().any(|d| d.message.contains("물:셈수")));
        let first = check("물 := (3) 셈수로. 물 보여주기.");
        assert_eq!(first.outcome, "ACCEPTED");
        let shadow = check("채비 { 물:바른수 := 5. }. (물:바른수) 덜은:바른수:셈씨 := { 물 <- 물 - 1. 덜은 <- 물. }. ((3) 덜은) 보여주기. 물 보여주기.");
        assert_eq!(shadow.outcome, "ACCEPTED");
        assert!(shadow.diagnostics.iter().any(|d| d.code == "W_LOCAL_WRITE_SHADOW" && d.message.contains("지역값")));
        let world = check("채비 { 물:바른수 := 5. }. () 덜은:바른수:셈씨 := { 물 <- 3. 덜은 <- 물. }. (() 덜은) 보여주기.");
        assert_eq!(world.outcome, "REJECTED");
    }

    #[test]
    fn check_lists_world_places_once_without_locals_or_implicit_start() {
        let source = "채비 { 물:바른수 := 0. }. 잠깐 := 1. (매마디)마다 { 물 <- 물 + 1. }.";
        let snapshot = analyze_source(request(source, 1, P1A_V1_CORE_PROFILE));
        assert_eq!(snapshot.outcome, "ACCEPTED");
        assert_eq!(snapshot.new_world_names.unwrap(), ["물"]);
        let bad = analyze_source(request("물 보여주기.", 2, P1A_V1_CORE_PROFILE));
        assert!(bad.new_world_names.is_none());
    }

    #[test]
    fn alpha3_rd136_time_constructors_are_not_rejected_by_retired_alpha2_guard() {
        for source in [
            "시간 := (2) 표준시간.고정마디.",
            "시간 := (-1) 표준시간.상대마디.",
            "시간 := (번호=2) 표준시간.고정마디.",
            "시간 := (차이=-1) 표준시간.상대마디.",
            "계산:움직씨 := { 시간 := (2) 표준시간.고정마디. }.",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_ne!(snapshot.outcome, "REJECTED", "{source}: {:?}",snapshot.diagnostics);
        }
        let text = analyze_source(request("글 := \"표준시간.고정마디\".", 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_ne!(text.outcome, "REJECTED");
    }

    #[test]
    fn logical_static_checks_do_not_skip_known_bad_rhs() {
        for source in [
            "결과 := (거짓 그리고 1).",
            "결과 := (참 또는 1).",
            "결과 := (1 그리고 참).",
            "결과 := (거짓 && 1).",
            "결과 := (참 || 1).",
            "계산:움직씨 := { 결과 := (거짓 그리고 1). }",
            "계산:움직씨 := { (참)이면 { 결과 := (참 또는 1). }. }",
            "(매마디)마다 { 결과 := (거짓 그리고 1). }",
        ] {
            let snapshot = analyze_source(request(
                source,
                0,
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
            ));
            assert_eq!(snapshot.outcome, "REJECTED", "{source}");
            assert_eq!(
                snapshot.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH",
                "{source}: {:?}",
                snapshot.diagnostics
            );
        }
    }

    #[test]
    fn logical_static_checks_accept_boolean_and_runtime_unknown_operands() {
        for source in [
            "결과 := (거짓 그리고 참).",
            "결과 := (참 또는 거짓).",
            "(외부값:값) 계산:움직씨 := { 결과 := (외부값 그리고 참). }",
            "(외부값:값) 계산:움직씨 := { 결과 := (외부값 또는 거짓). }",
        ] {
            let snapshot = analyze_source(request(
                source,
                0,
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
            ));
            assert_eq!(
                snapshot.outcome, "ACCEPTED",
                "{source}: {:?}",
                snapshot.diagnostics
            );
        }
    }

    #[test]
    fn logical_call_source_is_not_an_accepted_surface() {
        for source in ["결과 := (거짓, 참) 그리고.", "결과 := (참, 거짓) 또는."] {
            let snapshot = analyze_source(request(
                source,
                0,
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
            ));
            assert_eq!(snapshot.outcome, "REJECTED");
            assert_eq!(snapshot.diagnostics[0].code, "E_PARSE");
        }
    }

    #[test]
    fn logical_internal_call_ast_checks_both_operands() {
        use ddonirang_lang::{ArgBinding, BindingReason, Span};
        for operator in ["그리고", "또는"] {
            for (rhs, accepted) in [(Literal::Bool(true), true), (Literal::Int(1), false)] {
                let args = [Literal::Bool(false), rhs]
                    .into_iter()
                    .enumerate()
                    .map(|(id, literal)| ArgBinding {
                        id: id as u64,
                        span: Span::new(0, 0),
                        expr: Expr::new(id as u64, Span::new(0, 0), ExprKind::Literal(literal)),
                        josa: None,
                        resolved_pin: None,
                        binding_reason: BindingReason::Positional,
                    })
                    .collect();
                let expr = Expr::new(
                    3,
                    Span::new(0, 0),
                    ExprKind::Call {
                        args,
                        func: operator.to_string(),
                    },
                );
                let result = infer_expr(&expr, &BTreeMap::new(), &StaticCallContext {results:BTreeMap::new(),program:None,require_recovery_names:false,recovery_known:&BTreeSet::new(),branch_names:&Default::default(),inner_names:&BTreeMap::new()}, false);
                if accepted {
                    assert_eq!(result.unwrap(), StaticType::Bool);
                } else {
                    assert_eq!(result.unwrap_err().code, "E_CHECK_TYPE_MISMATCH");
                }
            }
        }
    }

    #[test]
    fn unknown_intermediate_rebind_does_not_erase_first_inferred_type() {
        for first in ["채비 { 값 := 1. }.", "값 := 1."] {
            let source = format!("{first} 값 <- (\"a\", 1) 짝맞춤. 값 <- \"가\".");
            let snapshot = analyze_source(request(
                &source,
                0,
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
            ));
            assert_eq!(snapshot.outcome, "REJECTED", "{source}");
            assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH");
        }
    }

    #[test]
    fn body_checks_preserve_first_none_and_local_definition_shadowing() {
        for source in [
            "계산:움직씨 := { 값 := 없음. 값 <- 1. }",
            "채비 { 값 := 없음. }. 계산:움직씨 := { 값 <- 없음. 값 <- 1. }",
            "채비 { 값 := 없음. }. 계산:움직씨 := { 값 <- 없음. 값 <- 1. 값 <- \"가\". }",
            "값 := 1. 계산:움직씨 := { 값 := \"가\". 값 <- \"나\". }",
        ] {
            let snapshot = analyze_source(request(
                source,
                0,
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
            ));
            assert_eq!(
                snapshot.outcome, "ACCEPTED",
                "{source}: {:?}",
                snapshot.diagnostics
            );
        }
        let root = analyze_source(request(
            "값 := 없음. 값 <- 1.",
            0,
            V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
        ));
        assert_eq!(root.outcome, "REJECTED");
        assert_eq!(root.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH");
    }

    #[test]
    fn current_minimal_root_program_rejects_mixed_addition_before_execution() {
        let snapshot = analyze_source(request(
            "\"점수: \" + 10 보여주기.\n",
            0,
            V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
        ));
        assert_eq!(snapshot.outcome, "REJECTED");
        assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_TYPE_MISMATCH");
    }

    #[test]
    fn lifecycle_world_bindings_are_visible_without_callable_local_leaks() {
        for source in [
            "채비 { 초기화됨 := 0. 시간 := 0. x := 0. }. (매마디)마다 { (초기화됨 == 0)이면 { 시간 <- 0. 초기화됨 <- 1. }. 시간 <- 시간 + 1. x <- 시간 * 2. }. x 보여주기.",
            "채비 { x := 0. }. (시작)할때 { x <- 1. }. x 보여주기.",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "ACCEPTED", "{source}: {:?}", snapshot.diagnostics);
        }
        for source in [
            "계산:움직씨 := { 지역값 := 1. }. 지역값 보여주기.",
            "(매마디)마다 { 지역값 := 1. }. 지역값 보여주기.",
            "(매마디)마다 { x := 1. }. 없는값 보여주기.",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "REJECTED", "{source}");
            assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_UNKNOWN_NAME", "{source}: {:?}", snapshot.diagnostics);
        }
    }

    #[test]
    fn current_minimal_root_program_rejects_unknown_name_before_execution() {
        let snapshot = analyze_source(request(
            "없는값 보여주기.\n",
            0,
            V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
        ));
        assert_eq!(snapshot.outcome, "REJECTED");
        assert_eq!(snapshot.diagnostics[0].code, "E_CHECK_UNKNOWN_NAME");
    }

    #[test]
    fn unknown_numeric_operand_precedes_dependent_observation_and_view() {
        let prefix = "설정 { 제목: \"여울마을 물통\". 마디수: 3. }.\n채비 { 차례:바른수 := 0. 물:바른수 := 0. 한몫:바른수 := 3. }.\n(매마디)마다 {\n    차례 <- 차례 + 1.\n    물 <- 물 + 한목.\n    물 보여주기.\n}.\n";
        let observation = "(시각:차례,물높이:물) 내보임.\n";
        let view = "보기 := (가로=관찰.시각,세로=관찰.물높이) 표준보기.좌표선.\n";
        let composition = "짜임 { 형식: 점_틀. 입력 { 시작점: (수,수) <- (0.0,0.0). }. 출력 { 끝점: (수,수) <- (0.0,0.0). }. }.\n";
        for suffix in [String::new(), observation.to_owned(), format!("{observation}{view}"), composition.to_owned(), format!("{observation}{view}{composition}")] {
            let source = format!("{prefix}{suffix}");
            let snapshot = analyze_source(request(&source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome,"REJECTED","{:?}",snapshot.diagnostics);
            let diagnostic=&snapshot.diagnostics[0];
            assert_eq!(diagnostic.code,"E_CHECK_UNKNOWN_NAME","{:?}",snapshot.diagnostics);
            let span=diagnostic.span.as_ref().unwrap();
            assert_eq!(&source[span.start..span.end],"한목");
            assert_eq!(span.start,source.find("한목").unwrap());
        }
        let repeated=prefix.replace("물 <- 물 + 한목.","한목 보여주기.\n    물 <- 물 + 한목.");
        let source=format!("{repeated}{observation}{view}");
        let snapshot=analyze_source(request(&source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(snapshot.outcome,"REJECTED");
        let diagnostic=&snapshot.diagnostics[0];
        assert_eq!(diagnostic.code,"E_CHECK_UNKNOWN_NAME");
        assert_eq!(diagnostic.span.as_ref().unwrap().start,source.find("한목").unwrap());
        let source = format!("{}{observation}{}",prefix.replace("한목","한몫"),view.replace("관찰.물높이","관찰.없는열"));
        let snapshot=analyze_source(request(&source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(snapshot.outcome,"REJECTED");
        assert_eq!(snapshot.diagnostics[0].code,"E_CHECK_XY_SELECTION");
        let source=format!("{}{observation}{view}{composition}",prefix.replace("한목","한몫"));
        let snapshot=analyze_source(request(&source,0,V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        assert_eq!(snapshot.outcome,"ACCEPTED","{:?}",snapshot.diagnostics);
    }

    #[test]
    fn current_minimal_root_program_accepts_checked_arithmetic() {
        let snapshot = analyze_source(request(
            "결과 := 3 + 4.\n결과 보여주기.\n",
            0,
            V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
        ));
        assert_eq!(snapshot.outcome, "ACCEPTED", "{:?}", snapshot.diagnostics);
    }

    #[test]
    fn root_program_reads_parser_relocated_top_level_setup() {
        // A3-P3: top-level setup remains world-owned after the parser moves
        // its declaration block into the tick seed. It is not a local name.
        for source in [
            "채비 { r:나눔수 := (6,9) 나눔수. f:곱수 := (72) 곱수. }. r 보여주기. f 보여주기.",
            "채비 { 값:바른수 := 2. }. (매마디)마다 { 값 <- 값 + 1. }. 값 보여주기.",
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "ACCEPTED", "{:?}", snapshot.diagnostics);
        }
    }

    #[test]
    fn root_setup_preserves_types_and_does_not_export_callable_locals() {
        for (source, code) in [
            ("채비 { 값:글 := \"가\". }. (값 + 1) 보여주기.", "E_CHECK_TYPE_MISMATCH"),
            ("실행:움직씨 := { 채비 { 숨김:바른수 := 2. }. }. 숨김 보여주기.", "E_CHECK_UNKNOWN_NAME"),
        ] {
            let snapshot = analyze_source(request(source, 0, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "REJECTED", "{:?}", snapshot.diagnostics);
            assert_eq!(snapshot.diagnostics[0].code, code);
        }
    }

    #[test]
    fn current_minimal_root_program_recognizes_runtime_builtin_values() {
        for source in [
            "(참)이면 { 100 보여주기. } 아니면 { 200 보여주기. }.",
            "(거짓)이면 { 100 보여주기. } 아니면 { 200 보여주기. }.",
            "없음 보여주기.",
        ] {
            let snapshot = analyze_source(request(
                source,
                0,
                V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY,
            ));
            assert_eq!(
                snapshot.outcome, "ACCEPTED",
                "{source}: {:?}",
                snapshot.diagnostics
            );
        }
    }

    #[test]
    fn recovery_shadow_is_reported_once_at_the_recovery_word() {
        let source = "까닭 := \"바깥\".\n(금액:바른수) 사기:(바른수,글)맺음:셈씨 := {\n    (금액 < 5)이면 { 사기 <- (바른수,글)맺음.$안됨(까닭=\"모자라요\"). } 아니면 { 사기 <- (바른수,글)맺음.$잘됨(값=금액 - 5). }.\n}.\n(3) 사기 안되면 { 까닭 보여주기. }.";
        for (text, expected) in [(source, 1), (source.split_once('\n').unwrap().1, 0)] {
            let result = analyze_source(request(text, 1, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(result.outcome, "ACCEPTED");
            let warnings: Vec<_> = result.diagnostics.iter()
                .filter(|d| d.code == "W_RECOVERY_CAUSE_SHADOW").collect();
            assert_eq!(warnings.len(), expected);
            for warning in warnings {
                let span = warning.span.as_ref().unwrap();
                assert_eq!(&text[span.start..span.end], "안되면");
                assert_eq!(warning.severity, "warning");
            }
        }
    }

    #[test]
    fn bare_range_warns_at_its_end_marker_but_adjustment_and_steps_do_not() {
        let source = "(ㄱ) 0..3에 대해 { ㄱ 보여주기. }.";
        let result = analyze_source(request(source, 1, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
        let warning = result.diagnostics.iter().find(|d| d.code == "W_RANGE_END_MARK").unwrap();
        let span = warning.span.as_ref().unwrap();
        assert_eq!(&source[span.start..span.end], "..");
        for source in [
            "(ㄱ) 0..<3에 대해 { ㄱ 보여주기. }.",
            "(ㄱ) 0..=3에 대해 { ㄱ 보여주기. }.",
            "(ㄱ) 0..1..=3에 대해 { ㄱ 보여주기. }.",
            "채비 { 물 := (1) 매김 { 범위: 0..3. 간격: 1. }. }. 물 보여주기.",
        ] {
            let result = analyze_source(request(source, 1, V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY));
            assert_eq!(result.outcome, "ACCEPTED", "{source}");
            assert!(!result.diagnostics.iter().any(|d| d.code == "W_RANGE_END_MARK"));
        }
    }

    #[test]
    fn accepted_snapshot_preserves_identity_generation_and_utf8_warning_span() {
        let source = "매틱:움직씨 = {\n  채비: { 값:수 <- 0. }.\n}";
        let snapshot = analyze_source(request(source, 7, STRICT_SOURCE_PROFILE_IDENTITY));
        assert_eq!(snapshot.outcome, "ACCEPTED");
        assert_eq!(snapshot.analysis_generation, 7);
        assert_eq!(snapshot.source_profile_identity, "strict");
        assert!(snapshot.source_revision_identity.starts_with("blake3:"));
        let warning = snapshot
            .diagnostics
            .iter()
            .find(|row| row.code == "W_BLOCK_HEADER_COLON_DEPRECATED")
            .expect("authoritative warning");
        assert_eq!(warning.severity, "warning");
        assert_eq!(warning.span.as_ref().unwrap().encoding, "utf-8-byte");
        assert!(warning.span.as_ref().unwrap().end > warning.span.as_ref().unwrap().start);
        let proposal = warning
            .repair_proposal
            .as_ref()
            .expect("authoritative repair proposal");
        let original_colon = source.find("채비:").unwrap() + "채비".len();
        assert_eq!(proposal.original_source_span.start, original_colon);
        assert_eq!(proposal.original_source_span.end, original_colon + 1);
        assert_eq!(
            proposal.original_source_span.coordinate_space,
            "original-source"
        );
        assert_eq!(proposal.expected_text, ":");
        assert_eq!(proposal.replacement_text, "");
        assert_eq!(
            warning.diagnostic_identity.as_deref(),
            Some(proposal.diagnostic_identity.as_str())
        );
    }

    fn proposal_spans(snapshot: &SourceAnalysisSnapshot) -> Vec<(usize, usize)> {
        snapshot
            .diagnostics
            .iter()
            .filter_map(|row| row.repair_proposal.as_ref())
            .map(|proposal| {
                (
                    proposal.original_source_span.start,
                    proposal.original_source_span.end,
                )
            })
            .collect()
    }

    #[test]
    fn authoritative_repair_proposals_match_original_a_to_h() {
        let cases: Vec<(&str, String, Vec<usize>)> = vec![
            (
                "A_ASCII",
                "매틱:움직씨 = { 채비: { 값:수 <- 1. }. }".to_string(),
                Vec::new(),
            ),
            (
                "B_KOREAN_COMMENT",
                "// 앞한글\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }".to_string(),
                Vec::new(),
            ),
            (
                "C_NON_BMP_COMMENT",
                "// 😀\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }".to_string(),
                Vec::new(),
            ),
            (
                "D_COMBINING_COMMENT",
                "// e\u{301}\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }".to_string(),
                Vec::new(),
            ),
            (
                "E_MULTIPLE",
                "매틱:움직씨 = { 채비: { 값:수 <- 1. }. 채비: { 둘:수 <- 2. }. }"
                    .to_string(),
                Vec::new(),
            ),
            (
                "F_STRING_DECOY",
                "설정 { 제목: \"채비: {\". }.\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }"
                    .to_string(),
                Vec::new(),
            ),
            (
                "G_COMMENT_DECOY",
                "// 채비: { 주석 decoy\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }"
                    .to_string(),
                Vec::new(),
            ),
            (
                "H_OPAQUE_DECOY",
                "매틱:움직씨 = { 채비 { 이름:글 <- (x=1) 글무늬{\"채비:\"}. }. 채비: { 값:수 <- 1. }. }"
                    .to_string(),
                Vec::new(),
            ),
        ];

        for (case_id, source, _) in cases {
            let expected = if case_id == "E_MULTIPLE" {
                source
                    .match_indices("채비:")
                    .map(|(start, _)| start + "채비".len())
                    .collect::<Vec<_>>()
            } else {
                vec![source.rfind("채비:").unwrap() + "채비".len()]
            };
            let snapshot = analyze_source(request(&source, 41, STRICT_SOURCE_PROFILE_IDENTITY));
            assert_eq!(snapshot.outcome, "ACCEPTED", "{case_id}");
            assert_eq!(
                proposal_spans(&snapshot),
                expected
                    .iter()
                    .map(|start| (*start, *start + 1))
                    .collect::<Vec<_>>(),
                "{case_id}"
            );
            for diagnostic in snapshot
                .diagnostics
                .iter()
                .filter(|row| row.code == "W_BLOCK_HEADER_COLON_DEPRECATED")
            {
                let proposal = diagnostic.repair_proposal.as_ref().expect(case_id);
                assert_eq!(
                    source.get(
                        proposal.original_source_span.start..proposal.original_source_span.end
                    ),
                    Some(":"),
                    "{case_id}"
                );
            }
        }
    }

    #[test]
    fn multiple_occurrence_identities_are_unique_and_deterministic() {
        let source = "매틱:움직씨 = { 채비: { 값:수 <- 1. }. 채비: { 둘:수 <- 2. }. }";
        let first = analyze_source(request(source, 42, STRICT_SOURCE_PROFILE_IDENTITY));
        let repeated = analyze_source(request(source, 42, STRICT_SOURCE_PROFILE_IDENTITY));
        assert_eq!(first, repeated);
        let diagnostics = first
            .diagnostics
            .iter()
            .filter(|row| row.repair_proposal.is_some())
            .collect::<Vec<_>>();
        assert_eq!(diagnostics.len(), 2);
        assert_ne!(
            diagnostics[0].diagnostic_identity,
            diagnostics[1].diagnostic_identity
        );
        assert_ne!(
            diagnostics[0]
                .repair_proposal
                .as_ref()
                .unwrap()
                .proposal_identity,
            diagnostics[1]
                .repair_proposal
                .as_ref()
                .unwrap()
                .proposal_identity
        );
        let first_span = &diagnostics[0]
            .repair_proposal
            .as_ref()
            .unwrap()
            .original_source_span;
        let second_span = &diagnostics[1]
            .repair_proposal
            .as_ref()
            .unwrap()
            .original_source_span;
        assert_ne!(first_span, second_span);
        assert_eq!(source.get(first_span.start..first_span.end), Some(":"));
        assert_eq!(source.get(second_span.start..second_span.end), Some(":"));
        assert!(first_span.start < second_span.start);
        let next_generation = analyze_source(request(source, 43, STRICT_SOURCE_PROFILE_IDENTITY));
        assert_ne!(
            diagnostics[0].diagnostic_identity,
            next_generation.diagnostics[0].diagnostic_identity
        );
    }

    #[test]
    fn string_decoy_is_not_mutated_and_reanalysis_advances_revision() {
        let source = "설정 { 제목: \"채비: {\". }.\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }";
        let snapshot = analyze_source(request(source, 44, STRICT_SOURCE_PROFILE_IDENTITY));
        let proposal = snapshot.diagnostics[0].repair_proposal.as_ref().unwrap();
        let mut edited = source.to_string();
        edited.replace_range(
            proposal.original_source_span.start..proposal.original_source_span.end,
            &proposal.replacement_text,
        );
        assert!(edited.contains("제목: \"채비: {\""));
        assert!(edited.contains("매틱:움직씨 = { 채비 {"));
        assert!(!edited.contains("매틱:움직씨 = { 채비: {"));
        let reanalyzed = analyze_source(request(&edited, 45, STRICT_SOURCE_PROFILE_IDENTITY));
        assert_ne!(
            snapshot.source_revision_identity,
            reanalyzed.source_revision_identity
        );
        assert!(!reanalyzed
            .diagnostics
            .iter()
            .any(|row| row.code == "W_BLOCK_HEADER_COLON_DEPRECATED"));
    }

    #[test]
    fn native_payload_matches_t4h_cross_projection_seal() {
        let source = "설정 { 제목: \"채비: {\". }.\n매틱:움직씨 = { 채비: { 값:수 <- 1. }. }";
        let snapshot = analyze_source(request(source, 270, STRICT_SOURCE_PROFILE_IDENTITY));
        let diagnostic = &snapshot.diagnostics[0];
        let proposal = diagnostic.repair_proposal.as_ref().unwrap();
        assert_eq!(
            snapshot.source_revision_identity,
            "blake3:3159cfef3cdbeeeb74ed267fe9cae2a12944661234c0a942b38c1339057abaab"
        );
        assert_eq!(
            diagnostic.diagnostic_identity.as_deref(),
            Some("ddn.source_analysis_diagnostic.candidate.v1:blake3:9ac895408889cb0cd9b7b2aaf73a98eb72637242512f8204fbdc9649c6e79e1f")
        );
        assert_eq!(
            proposal.proposal_identity,
            "ddn.source_analysis_repair_proposal.candidate.v1:blake3:b36a7c471fdcb01548dd56902ec27e449faeaf9bac72da74a7c67c5a248f7158"
        );
        assert_eq!(proposal.original_source_span.start, 60);
        assert_eq!(proposal.original_source_span.end, 61);
        assert_eq!(proposal.expected_text, ":");
        assert_eq!(proposal.replacement_text, "");
    }

    #[test]
    fn association_mismatch_preserves_diagnostic_without_proposal() {
        let source = "매틱:움직씨 = { 채비: { 값:수 <- 1. }. 채비: { 둘:수 <- 2. }. }";
        let warnings = vec![DdnParseWarning {
            code: "W_BLOCK_HEADER_COLON_DEPRECATED".to_string(),
            message: "블록 헤더의 `채비:` 표기는 예정된 비권장입니다.".to_string(),
            span_start: 0,
            span_end: 1,
        }];
        let diagnostics =
            accepted_diagnostics(source, "lesson.ddn", "blake3:mismatch", 46, &warnings);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].diagnostic_identity.is_none());
        assert!(diagnostics[0].repair_proposal.is_none());
    }

    #[test]
    fn rejected_snapshot_is_fail_closed() {
        let snapshot = analyze_source(request(
            "매틱:움직씨 = { 값:수 <- . }",
            8,
            STRICT_SOURCE_PROFILE_IDENTITY,
        ));
        assert_eq!(snapshot.outcome, "REJECTED");
        assert_eq!(snapshot.diagnostics.len(), 1);
        assert_eq!(snapshot.diagnostics[0].severity, "error");
        assert_eq!(snapshot.diagnostics[0].span.as_ref().unwrap().encoding, "utf-8-byte");
    }

    #[test]
    fn unsupported_profile_is_not_downgraded() {
        let snapshot = analyze_source(request("값:수 <- 1.", 9, "unknown-profile"));
        assert_eq!(snapshot.outcome, "UNSUPPORTED");
        assert_eq!(snapshot.diagnostics[0].code, "E_SOURCE_PROFILE_UNSUPPORTED");
    }

    const P1A_V1_CORE_PROFILE: &str = "v1-core-v25";

    #[test]
    fn p1a_v1_core_profile_accepts_definition_and_rebinding() {
        let source = "계산:움직씨 := {\n    값:바른수 := 1.\n    값 <- 2.\n    값 보여주기.\n}\n";
        let snapshot = analyze_source(request(source, 101, P1A_V1_CORE_PROFILE));
        assert_eq!(snapshot.outcome, "ACCEPTED");
        assert!(snapshot.diagnostics.is_empty());
    }

    #[test]
    fn p1a_v1_core_profile_reports_exact_legacy_definition_migration() {
        let source = "계산:움직씨 = {\n}\n";
        let snapshot = analyze_source(request(source, 102, P1A_V1_CORE_PROFILE));
        assert_eq!(snapshot.outcome, "REJECTED");
        assert_eq!(
            snapshot.diagnostics[0].code,
            "E_V25_DEFINITION_MIGRATION_REQUIRED"
        );
    }

    #[test]
    fn p1a_v1_core_profile_admits_direct_and_mutual_recursion_without_execution() {
        let direct = "첫계산:움직씨 := {\n    () 첫계산하기.\n}\n";
        let mutual = "첫계산:움직씨 := {\n    () 둘계산하기.\n}\n둘계산:움직씨 := {\n    () 첫계산하기.\n}\n";
        for source in [direct, mutual] {
            let first = analyze_source(request(source, 103, P1A_V1_CORE_PROFILE));
            let repeated = analyze_source(request(source, 103, P1A_V1_CORE_PROFILE));
            assert_eq!(first, repeated);
            assert_eq!(first.outcome, "ACCEPTED");
            assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
        }
    }

    #[test]
    fn p1a_v1_core_profile_omission_fails_closed_without_default_or_retry() {
        let request_json = serde_json::json!({
            "source_text": "계산:움직씨 := {\n    값:수 := 1.\n}\n",
            "path": "omitted-profile.ddn",
            "analysis_generation": 104
        })
        .to_string();
        let response = source_analysis_snapshot_json(&request_json).expect("structured response");
        let snapshot: serde_json::Value =
            serde_json::from_str(&response).expect("snapshot response");
        assert_eq!(snapshot["outcome"], "UNSUPPORTED");
        assert_eq!(
            snapshot["diagnostics"][0]["code"],
            "E_SOURCE_PROFILE_REQUIRED"
        );
    }
    #[test]
    fn model_current_surface_analysis_reaches_the_existing_shared_result_table() {
        let source = include_str!("../tests/fixtures/model_current_surface.또니");
        let snapshot = analyze_source(request(source, 301, P1A_V1_CORE_PROFILE));
        assert_eq!(snapshot.outcome, "ACCEPTED", "{:?}", snapshot.diagnostics);
        assert_eq!(snapshot.source_revision_identity, source_revision_identity(source));
        assert_eq!(snapshot.analysis_generation, 301);
        let summary = crate::runtime_surface::run_summary_from_supported_source_profile(source, "example.ddn", Some(1), Some(P1A_V1_CORE_PROFILE)).expect("same source, shared runtime");
        let projection = &summary["public_observation_table_projection"];
        assert_eq!(projection["tables"].as_array().expect("real result tables").len(), 1);
    }

    #[test]
    fn model_current_surface_keeps_real_unit_and_parse_diagnostics() {
        let source = "계산:=모형{입력:수@m::(들임). 결과:수@s::(그자리,내줌). 결과::구함. 결과 =:= 입력.}.";
        let snapshot = analyze_source(request(source, 302, P1A_V1_CORE_PROFILE));
        assert_eq!(snapshot.outcome, "REJECTED");
        assert!(snapshot.diagnostics.iter().any(|item| item.code == "E_MODEL_UNIT_MISMATCH_CANDIDATE"));
        for item in &snapshot.diagnostics { assert!(item.span.as_ref().unwrap().end <= source.len()); }
        let broken = "계산 := 모형 {";
        let snapshot = analyze_source(request(broken, 303, P1A_V1_CORE_PROFILE));
        assert_eq!(snapshot.outcome, "REJECTED");
        assert!(snapshot.diagnostics.iter().all(|item| item.code != "E_V25_DEFINITION_MIGRATION_REQUIRED"));
    }

    #[test]
    fn model_current_surface_does_not_relax_ordinary_definition_or_profile_guards() {
        let ordinary = analyze_source(request("계산:움직씨 = { }", 304, P1A_V1_CORE_PROFILE));
        assert_eq!(ordinary.outcome, "REJECTED");
        assert_eq!(ordinary.diagnostics[0].code, "E_V25_DEFINITION_MIGRATION_REQUIRED");
        let unsupported = analyze_source(request("계산:=모형{}.", 305, "unsupported-profile"));
        assert_eq!(unsupported.outcome, "UNSUPPORTED");
    }

}

#[cfg(test)]
mod function_data_same_attempt_span_tests {
 use super::*;
 const BASE:&str="기준요금 (사용량:나눔수~을 --> 나눔수) := 조건별 { 정의역:0 <= 사용량 <= 6. 10 * 사용량:0 <= 사용량 <= 3. 30 + 20 * (사용량 - 3):3 < 사용량 <= 6. }.\n함수:(나눔수 --> 나눔수) := 기준요금.\n";
 #[test]
 fn function_data_key_rejection_uses_actual_original_utf8_expression(){
  for prefix in ["","안내 := \"한글😀\".\n","#제목: 한글 머리\r\n"] {
   for tail in ["모음{함수} 보여주기.","(함수,3) 짝맞춤 보여주기."] {
    let source=format!("{prefix}{BASE}{tail}");
    let snapshot=analyze_source(SourceAnalysisRequest{source_text:source.clone(),path:"원문위치.또니".into(),source_profile_identity:V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),analysis_generation:17});
    assert_eq!(snapshot.outcome,"REJECTED","{:?}",snapshot.diagnostics);
    let d=&snapshot.diagnostics[0];assert_eq!(d.code,"E_TYPE_MISMATCH");assert_eq!(d.path,"원문위치.또니");
    assert_eq!(&source[d.span.as_ref().unwrap().start..d.span.as_ref().unwrap().end],"함수","{source}: {d:?}");
    let expected=source.len()-tail.len()+tail.find("함수").unwrap();assert_eq!((d.span.as_ref().unwrap().start,d.span.as_ref().unwrap().end),(expected,expected+"함수".len()));
    assert_eq!(snapshot.analysis_generation,17);
   }
  }
 }
 #[test]
 fn corrected_source_and_new_generation_do_not_reuse_the_old_failure(){
  let source=format!("{BASE}([2,4],함수) 바꾸기 보여주기.");
  let snapshot=analyze_source(SourceAnalysisRequest{source_text:source,path:"새원문.또니".into(),source_profile_identity:V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY.into(),analysis_generation:18});
  assert_eq!(snapshot.outcome,"ACCEPTED","{:?}",snapshot.diagnostics);assert_eq!(snapshot.analysis_generation,18);assert!(snapshot.diagnostics.iter().all(|d|d.severity!="error"));
 }
}

// Static lexical capture/effect admission, shared with actual value creation.
// This never issues IDs or evaluates source; runtime captures real resolved values.
pub(crate) fn anonymous_capture_free_names(expr:&Expr,bound:&std::collections::HashSet<String>,out:&mut std::collections::HashSet<String>)->Result<(),String>{
    collect_anonymous_inventory(expr,bound,out,&mut BTreeSet::new(),&mut BTreeMap::new())
}
pub(crate) fn function_expression_inventory(expr:&Expr,bound:&std::collections::HashSet<String>)->Result<(std::collections::HashSet<String>,BTreeSet<ddonirang_lang::NodeId>),String>{
    let mut free=std::collections::HashSet::new();let mut calls=BTreeSet::new();collect_anonymous_inventory(expr,bound,&mut free,&mut calls,&mut BTreeMap::new())?;Ok((free,calls))
}
pub(crate) fn function_statement_inventory(stmts:&[Stmt],bound:&std::collections::HashSet<String>)->Result<(std::collections::HashSet<String>,BTreeSet<ddonirang_lang::NodeId>),String>{
    let mut free=std::collections::HashSet::new();let mut calls=BTreeSet::new();anonymous_block_capture_names(stmts,&mut bound.clone(),&mut free,&mut calls,&mut BTreeMap::new())?;Ok((free,calls))
}
pub(crate) fn function_statement_capture_sites(stmts:&[Stmt],bound:&std::collections::HashSet<String>)->Result<(BTreeMap<ddonirang_lang::NodeId,String>,BTreeSet<ddonirang_lang::NodeId>),String>{
    let mut free=std::collections::HashSet::new();let mut calls=BTreeSet::new();let mut reads=BTreeMap::new();
    anonymous_block_capture_names(stmts,&mut bound.clone(),&mut free,&mut calls,&mut reads)?;reads.retain(|site,_|!calls.contains(site));Ok((reads,calls))
}
/// Names called in a function body which are not its own pins or locals. The
/// caller decides which of them are held function values: those are captured.
pub(crate) fn applied_free_names(body:&Expr,bound:&std::collections::HashSet<String>,is_value:impl Fn(ddonirang_lang::NodeId,&str)->bool)->Result<Vec<String>,String>{
    let mut calls=BTreeSet::new();let mut reads=BTreeMap::new();
    collect_anonymous_inventory(body,bound,&mut std::collections::HashSet::new(),&mut calls,&mut reads)?;
    Ok(reads.into_iter().filter(|(site,name)|calls.contains(site)&&is_value(*site,name)).map(|(_,name)|name).collect())
}
fn collect_anonymous_inventory(expr:&Expr,bound:&std::collections::HashSet<String>,out:&mut std::collections::HashSet<String>,calls:&mut BTreeSet<ddonirang_lang::NodeId>,reads:&mut BTreeMap<ddonirang_lang::NodeId,String>)->Result<(),String>{
    match &expr.kind{
        ExprKind::Literal(Literal::Resource(_))|ExprKind::Suffix{at:ddonirang_lang::AtSuffix::Asset(_),..}=>return Err("E_FUNCTION_BODY_EFFECT: 자원 접근의 실제 효과·권한 공급이 필요합니다".into()),
        ExprKind::Literal(_)=>{},
        ExprKind::Var(name)=>{if !bound.contains(name) && !matches!(name.as_str(),"참"|"거짓"|"없음"){out.insert(name.clone());reads.insert(expr.id,name.clone());}},
        ExprKind::Choice { condition, then_value, else_value } => { collect_anonymous_inventory(condition,bound,out,calls,reads)?; collect_anonymous_inventory(then_value,bound,out,calls,reads)?; collect_anonymous_inventory(else_value,bound,out,calls,reads)?; }
        ExprKind::Infix{left,right,..}=>{collect_anonymous_inventory(left,bound,out,calls,reads)?;collect_anonymous_inventory(right,bound,out,calls,reads)?;},
        ExprKind::Suffix{value,..}=>collect_anonymous_inventory(value,bound,out,calls,reads)?,
        ExprKind::FieldAccess{target,..}=>collect_anonymous_inventory(target,bound,out,calls,reads)?,
        ExprKind::SelectionPlace{target,index}=>{collect_anonymous_inventory(target,bound,out,calls,reads)?;collect_anonymous_inventory(index,bound,out,calls,reads)?;},
        ExprKind::MultiAxisSelection(selection)=>for child in selection.children(){collect_anonymous_inventory(child,bound,out,calls,reads)?;},
        ExprKind::CollectionConstructor{elements}|ExprKind::TupleConstructor{elements}=>for e in elements{collect_anonymous_inventory(e,bound,out,calls,reads)?;},
        ExprKind::Pack{fields}=>for (_,e) in fields{collect_anonymous_inventory(e,bound,out,calls,reads)?;},
        ExprKind::Call{args,func}=>{calls.insert(expr.id);if !bound.contains(func){reads.insert(expr.id,func.clone());}for arg in args{collect_anonymous_inventory(&arg.expr,bound,out,calls,reads)?;}},
        ExprKind::FunctionBlock{statements,result}=>{let mut nested=bound.clone();anonymous_block_capture_names(&statements.stmts,&mut nested,out,calls,reads)?;collect_anonymous_inventory(result,&nested,out,calls,reads)?;},
        ExprKind::Eval{thunk,..}=>{if let ExprKind::Thunk(body)=&thunk.kind{anonymous_block_capture_names(&body.stmts,&mut bound.clone(),out,calls,reads)?;}else{collect_anonymous_inventory(thunk,bound,out,calls,reads)?;}},
        ExprKind::SeedLiteral{param,body}=>{let mut nested=bound.clone();nested.extend(param.split(',').map(str::trim).filter(|n|!n.is_empty()).map(str::to_owned));collect_anonymous_inventory(body,&nested,out,calls,reads)?;},
        _ if crate::function_call_graph::is_value_step(expr)=>{calls.insert(expr.id);match &expr.kind{
            ExprKind::TemplateRender{inject,..}|ExprKind::FormulaEval{inject,..}=>for (_,e) in inject{collect_anonymous_inventory(e,bound,out,calls,reads)?;},
            ExprKind::Pipe{stages}=>for e in stages{collect_anonymous_inventory(e,bound,out,calls,reads)?;},
            ExprKind::Nuance{expr:e,..}=>collect_anonymous_inventory(e,bound,out,calls,reads)?,
            ExprKind::SumBranchValue{payload,..}=>for argument in payload{collect_anonymous_inventory(&argument.value,bound,out,calls,reads)?;},
            ExprKind::ProductConstruction{fields,..}=>for field in fields{collect_anonymous_inventory(&field.expr,bound,out,calls,reads)?;},
            _=>{},
        }},
        _=>return Err("E_FUNCTION_CAPTURE_EXPRESSION_UNSUPPORTED: 이 함수 본문의 자유변수·효과 연결은 아직 지원하지 않습니다".into()),
    }Ok(())
}
fn written_root(mut place:&Expr)->&Expr{
    loop{match &place.kind{
        ExprKind::SelectionPlace{target,..}|ExprKind::FieldAccess{target,..}=>place=target,
        ExprKind::MultiAxisSelection(selection)=>place=&selection.target,
        _=>return place,
    }}
}
fn anonymous_block_capture_names(stmts:&[Stmt],bound:&mut std::collections::HashSet<String>,out:&mut std::collections::HashSet<String>,calls:&mut BTreeSet<ddonirang_lang::NodeId>,reads:&mut BTreeMap<ddonirang_lang::NodeId,String>)->Result<(),String>{
    for stmt in stmts{match stmt{
        Stmt::Definition{name,value,reaction:None,..}=>{collect_anonymous_inventory(value,bound,out,calls,reads)?;bound.insert(name.clone());},
        Stmt::DeclBlock{items,..}=>for item in items{if let Some(value)=&item.value{collect_anonymous_inventory(value,bound,out,calls,reads)?;}bound.insert(item.name.clone());},
        Stmt::Mutate{id,target,value,deferred:false,..}=>{
            // A place inside the function's own value is as local as its name.
            if !matches!(target.kind,ExprKind::Var(_)){calls.insert(*id);collect_anonymous_inventory(target,bound,out,calls,reads)?;}
            let ExprKind::Var(name)=&written_root(target).kind else{return Err("E_FUNCTION_BODY_EFFECT: 지역 이름 밖의 수정은 명시 효과·권한 공급이 필요합니다".into())};
            if !bound.contains(name){return Err("E_FUNCTION_CAPTURE_MUTATION: 갈무리한 바깥 값은 수정할 수 없습니다".into());}
            collect_anonymous_inventory(value,bound,out,calls,reads)?;
        },
        Stmt::Expr{expr,..}|Stmt::Return{value:expr,..}=>collect_anonymous_inventory(expr,bound,out,calls,reads)?,
        Stmt::If{condition,then_body,else_body,..}=>{
            collect_anonymous_inventory(condition,bound,out,calls,reads)?;
            anonymous_block_capture_names(&then_body.stmts,&mut bound.clone(),out,calls,reads)?;
            if let Some(body)=else_body{anonymous_block_capture_names(&body.stmts,&mut bound.clone(),out,calls,reads)?;}
        },
        Stmt::While{condition,body,..}=>{collect_anonymous_inventory(condition,bound,out,calls,reads)?;anonymous_block_capture_names(&body.stmts,&mut bound.clone(),out,calls,reads)?;},
        Stmt::Repeat{body,..}=>anonymous_block_capture_names(&body.stmts,&mut bound.clone(),out,calls,reads)?,
        Stmt::ForEach{item,iterable,body,..}=>{collect_anonymous_inventory(iterable,bound,out,calls,reads)?;let mut nested=bound.clone();nested.insert(item.clone());anonymous_block_capture_names(&body.stmts,&mut nested,out,calls,reads)?;},
        Stmt::SumMatch{id,subject,arms,default_body,..}=>{
            calls.insert(*id);collect_anonymous_inventory(subject,bound,out,calls,reads)?;
            for arm in arms{let mut nested=bound.clone();nested.extend(arm.binder.iter().map(|binder|binder.pin.clone()));anonymous_block_capture_names(&arm.body.stmts,&mut nested,out,calls,reads)?;}
            if let Some(body)=default_body{anonymous_block_capture_names(&body.stmts,&mut bound.clone(),out,calls,reads)?;}
        },
        Stmt::Finish{..}|Stmt::Break{..}|Stmt::ContinueLoop{..}=>{},
        _=>return Err("E_FUNCTION_BODY_EFFECT: 이 함수 본문 문장의 효과·호출 공급은 아직 지원하지 않습니다".into()),
    }}Ok(())
}

#[cfg(all(test,not(target_arch="wasm32")))]
#[path="source_analysis/public_owner244_tests.rs"]
mod public_callable_owner244_tests;
