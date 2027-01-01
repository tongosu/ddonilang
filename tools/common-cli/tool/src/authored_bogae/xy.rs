//! Source-local typed XY candidate. No public-call admission, registration
//! constructor, serialization, sample-ID issuance or final projection sealing.
mod branch_context;
pub(crate) use branch_context::{BranchContext, ExecutionBranch, FrameContext, check_optional_branch};
pub(crate) mod binary_assets;
pub(crate) mod runtime_static_png;
pub(crate) use ddonirang_lang::runtime::static_png_assets;
use crate::numeric_constraint_plan::{direct_observation_pair, ObservationSource, TableColumnKind, TableSelectionField};
use ddonirang_lang::{Expr, ExprKind, TypeRef};
use serde_json::Value;

fn fail(message:&str)->String {format!("E_AUTHORED_BOGAE: {message}")}

pub(crate) struct ResolvedXyAxes {
    pub(super) source:String,
    pub(super) axes:[TableSelectionField;2],
}
fn numeric(kind:&TableColumnKind)->bool {
    match kind {
        TableColumnKind::Unit(_)=>true,
        TableColumnKind::Existing(TypeRef::Named(name))=>matches!(
            ddonirang_lang::stdlib::canonicalize_type_alias(name),
            "바른수"|"셈수"|"나눔수"|"큰바른수"|"곱수"),
        _=>false,
    }
}
/// An explicit same-observation XY still has two axis roles.
pub(crate) fn resolve_axes<'a>(source:impl Into<ObservationSource<'a>>, x:&Expr, y:&Expr)->Result<ResolvedXyAxes,String> {
    let (source, [a, b]) = direct_observation_pair(source.into(), x, y, true)?;
    if !numeric(&a.kind)||!numeric(&b.kind) {return Err(fail("축에는 실제 수량 타입의 공개 관측이 필요합니다"));}
    Ok(ResolvedXyAxes{source,axes:[a,b]})
}

/// Existing provenance coordinates scoped by the candidate's source/run/trace
/// and branch. display_event_index is not a new global or persistent identity.
pub(crate) struct JointSample {
    pub(crate) display_event_index:u64,
    pub(crate) committed_madi:u64,
    pub(crate) state_hash:String,
    pub(crate) cells:[Value;2],
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct XyPointEvent {
    pub(crate) element_index: usize,
    pub(crate) display_event_index: u64,
}

pub(crate) struct JointXyCandidate {
    // Read-only geometry addresses; never serialized into a world/snapshot.
    pub(crate) point_events: Vec<XyPointEvent>,
    pub(crate) full_projection:Value,
    pub(crate) axis_columns:[Value;2],
    pub(crate) axis_types:[TableColumnKind;2],
    pub(crate) branch:Option<BranchContext>,
    pub(crate) samples:Vec<JointSample>,
}
/// An observation inside a hook may not have emitted yet. That is an empty
/// view, unlike a trace that supplies the name from another declaration.
pub(crate) fn awaits_first_emission<'a>(trace:&Value,mut names:impl Iterator<Item=&'a str>)->bool {
    trace["columns"].as_array().is_some_and(|columns|
        names.all(|name|columns.iter().all(|column|column["identity"]["name"]!=name)))
}
/// The final call/view owner must additionally be bound by the projection
/// producer. This function does not relabel the full projection as selected,
/// reuse its hash for changed content, or convert coordinates to floats.
pub(crate) fn produce_joint_candidate(axes:&ResolvedXyAxes, trace:&Value,
    expected_run:&str, expected_branch:Option<&BranchContext>)->Result<JointXyCandidate,String> {
    if trace["source_identity"].as_str()!=Some(axes.source.as_str()) {
        return Err(fail("축과 관측 실행의 원문 판본이 다릅니다"));
    }
    let branch=match expected_branch {
        Some(branch)=>{
            branch.check_metadata(trace["parent_run_id"].as_str(),trace["branch_madi"].as_u64(),
                trace["branch_state_hash"].as_str())?;
            Some(branch.clone())
        },
        None=>{
            if trace["parent_run_id"].as_str().is_some_and(|s|!s.is_empty())
                ||!trace["branch_madi"].is_null()
                ||trace["branch_state_hash"].as_str().is_some_and(|s|!s.is_empty()) {
                return Err(fail("branch 표본에는 명시된 부모 문맥이 필요합니다"));
            }
            None
        }
    };
    let full=crate::deterministic_debug::build_public_observation_table_projection(trace,expected_run)?;
    if full["presentation_state"]=="run_failed" {return Err(fail("실패 실행은 정상 XY 표본이 아닙니다"));}
    let matches=|column:&Value,axis:&TableSelectionField|column["identity"]["name"]==axis.name
        && column["identity"]["source_ref"]==axis.source_ref;
    let source_columns=trace["columns"].as_array().ok_or_else(||fail("관측 열 공급이 없습니다"))?;
    let column=|axis:&TableSelectionField|source_columns.iter().find(|c|matches(c,axis))
        .cloned().ok_or_else(||fail("해소된 축의 관측 열 공급이 없습니다"));
    let waiting=awaits_first_emission(trace,axes.axes.iter().map(|axis|axis.name.as_str()));
    let axis_columns=if waiting {
        // Only the names are known before the first emission. No type, unit
        // or value is supplied for a sample that does not exist.
        axes.axes.each_ref().map(|axis|serde_json::json!({
            "identity":{"name":axis.name,"source_ref":axis.source_ref},"label":axis.name,"dtype":"","unit":""}))
    } else {[column(&axes.axes[0])?,column(&axes.axes[1])?]};
    for (column,axis) in axis_columns.iter().zip(&axes.axes) {
        if waiting {continue;}
        if let TableColumnKind::Unit(expected)=axis.kind {
            let unit=column["unit"].as_str().ok_or_else(||fail("축 관측의 단위 공급이 없습니다"))?;
            // Reuse the core unit registry/dimension formatter. A consistent
            // trace label cannot override the source's checked UnitDim, and
            // admitting an equivalent symbol does not convert its values.
            if !matches!(column["dtype"].as_str(), Some("unit" | "exact_unit_v1"))
                || !(unit==expected.format()
                || ddonirang_core::unit_spec_from_symbol(unit).is_some_and(|spec|spec.dim==expected)) {
                return Err(fail("축 관측의 단위 차원이 원문 타입과 다릅니다"));
            }
        }
    }
    let mut samples=Vec::new();
    // The shared validator makes one row from one actual emission sample.
    // Select both cells from that same row, never zip rows from separate tables.
    for table in full["tables"].as_array().ok_or_else(||fail("공동 표본 표가 없습니다"))? {
        let columns=table["columns"].as_array().ok_or_else(||fail("표 열이 없습니다"))?;
        let indices=[columns.iter().position(|c|matches(c,&axes.axes[0])),
            columns.iter().position(|c|matches(c,&axes.axes[1]))];
        if indices==[None,None] {continue;}
        let [Some(x),Some(y)]=indices else {return Err(fail("가로와 세로에 쓸 두 칸을 같은 `내보임`에 적으세요"));};
        for row in table["rows"].as_array().ok_or_else(||fail("공동 표본 행이 없습니다"))? {
            let cells=row["cells"].as_array().ok_or_else(||fail("공동 표본 값이 없습니다"))?;
            let sample=JointSample{
                display_event_index:row["display_event_index"].as_u64().ok_or_else(||fail("실제 emission 순서가 없습니다"))?,
                committed_madi:row["committed_madi"].as_u64().ok_or_else(||fail("표본 commit이 없습니다"))?,
                state_hash:row["state_hash"].as_str().ok_or_else(||fail("표본 상태 출처가 없습니다"))?.into(),
                cells:[cells.get(x).cloned().ok_or_else(||fail("가로 표본이 없습니다"))?,
                    cells.get(y).cloned().ok_or_else(||fail("세로 표본이 없습니다"))?],
            };
            for (i,axis) in axes.axes.iter().enumerate() {
                if matches!(axis.kind,TableColumnKind::Unit(_)) && sample.cells[i]["status"]=="present" {
                    let suffix=sample.cells[i]["value_canon"].as_str().and_then(|value|value.rsplit_once('@'))
                        .map(|(_,unit)|unit);
                    if suffix!=axis_columns[i]["unit"].as_str() {
                        return Err(fail("축 정확값과 공급 열의 단위가 다릅니다"));
                    }
                }
            }
            samples.push(sample);
        }
    }
    // Table grouping is not sample order. Restore only the supplied global
    // emission order; no sorting by X/time, merging equal X, interpolation/join.
    samples.sort_by_key(|sample|sample.display_event_index);
    if samples.windows(2).any(|p|p[0].display_event_index==p[1].display_event_index) {
        return Err(fail("공동 emission 순서가 중복됐습니다"));
    }
    Ok(JointXyCandidate{point_events:Vec::new(),full_projection:full,axis_columns,
        axis_types:[axes.axes[0].kind.clone(),axes.axes[1].kind.clone()],branch,samples})
}


impl ResolvedXyAxes {
    fn into_columns(self) -> (String,[ddonirang_lang::runtime::ResultTableColumn;2]) {
        use ddonirang_lang::runtime::{ResultTableColumn,ResultTableColumnType};
        let axes=self.axes.map(|a|ResultTableColumn {declaration:a.declaration,observation:a.observation,
            name:a.name,source_ref:a.source_ref,kind:match a.kind {TableColumnKind::Existing(t)=>ResultTableColumnType::Existing(t),TableColumnKind::Unit(u)=>ResultTableColumnType::Unit(u)}});
        (self.source,axes)
    }
    pub(crate) fn into_typed(self,registration:&ddonirang_lang::stdlib::xy_registration_r1::CheckedXyDescriptor)
        ->Result<ddonirang_lang::runtime::XySelection,String> {
        let (source,axes)=self.into_columns();
        XySelection::from_resolved_source(registration,source,axes)
    }
}
fn transported_axes(selection:&ddonirang_lang::runtime::XySelection)->ResolvedXyAxes {
    use ddonirang_lang::runtime::ResultTableColumnType;
    let field=|c:&ddonirang_lang::runtime::ResultTableColumn|TableSelectionField {declaration:c.declaration,
        observation:c.observation,name:c.name.clone(),source_ref:c.source_ref.clone(),
        kind:match &c.kind {ResultTableColumnType::Existing(t)=>TableColumnKind::Existing(t.clone()),ResultTableColumnType::Unit(u)=>TableColumnKind::Unit(*u)}};
    ResolvedXyAxes {source:selection.source().into(),axes:[field(&selection.axes()[0]),field(&selection.axes()[1])]}
}
/// Source spelling only selects a checked entry of the reviewed immutable pack.
/// The same actual root owner/typed observation resolver supplies both axes.
pub(crate) struct XyCallError {
    pub(crate) message: String,
    pub(crate) span: ddonirang_lang::Span,
}
impl XyCallError {
    fn at(expression: &Expr, message: impl Into<String>) -> Self {
        Self { message: message.into(), span: expression.span }
    }
}

type XySelection = ddonirang_lang::runtime::XySelection;

pub(crate) fn resolve_call<'a, 'p>(source:impl Into<ObservationSource<'p>>,call:&'a Expr,shadowed:bool)
    ->Result<Option<(XySelection, Option<&'a Expr>)>,XyCallError> {
    use ddonirang_lang::stdlib::xy_registration_r1::{XyMode,AxisRole,checked_descriptor};
    let ExprKind::Call{func,args}=&call.kind else{return Ok(None)};
    let mode=match func.as_str() {
        "표준보기.흩어진점"=>Some(XyMode::Scatter),
        "표준보기.좌표선"=>Some(XyMode::Polyline),
        "표준보기.시간선"=>None,
        _=>return Ok(None),
    };
    let source = source.into();
    let program = source.program();
    let masks=|name:&str|name==func||name=="표준보기";
    if shadowed||program.items.iter().any(|ddonirang_lang::TopLevelItem::SeedDef(seed)|seed.callable_surface_names().iter().any(|n|masks(n)))
        ||program.root_stmts.iter().any(|s|match s {
            ddonirang_lang::Stmt::Definition{name,..}=>masks(name),
            ddonirang_lang::Stmt::DeclBlock{items,..}=>items.iter().any(|i|masks(&i.name)),
            _=>false,
        }) {return Ok(None)}
    let Some(mode)=mode else { return resolve_timeline_call(source,call,args).map(Some); };
    let located = |message| XyCallError::at(call, message);
    let descriptor=checked_descriptor(mode).map_err(located)?;
    let mut roles=Vec::new();
    let mut columns=Vec::new();
    let mut display=None;
    for arg in args {
        let role=match arg.resolved_pin.as_deref() {
            Some("가로") => AxisRole::X,
            Some("세로") => AxisRole::Y,
            Some("단위") if mode==XyMode::Scatter && display.is_none() => {
                display=Some(&arg.expr);
                continue;
            }
            _ => return Err(XyCallError::at(&arg.expr,"명시 가로·세로 축과 선택 단위 받는자리를 확인하세요")),
        };
        roles.push(role);
        columns.push(&arg.expr);
    }
    let [x,y]=descriptor.argument_slots(&roles).map_err(located)?;
    let selection=resolve_axes(source,columns[x],columns[y]).map_err(located)?
        .into_typed(&descriptor).map_err(located)?;
    if let Some(display)=display { check_literal_display_units(&selection,display)?; }
    Ok(Some((selection,display)))
}

fn resolve_timeline_call<'a>(source:ObservationSource<'_>,call:&Expr,args:&'a [ddonirang_lang::ArgBinding])
    ->Result<(XySelection,Option<&'a Expr>),XyCallError> {
    let [first,second]=args else {
        return Err(XyCallError::at(call,"시간선에는 열들·단위 받는자리가 각각 필요합니다"));
    };
    let (columns,display)=match (first.resolved_pin.as_deref(),second.resolved_pin.as_deref()) {
        (Some("열들"),Some("단위"))=>(&first.expr,&second.expr),
        (Some("단위"),Some("열들"))=>(&second.expr,&first.expr),
        _=>return Err(XyCallError::at(call,"시간선에는 명시 열들·단위 받는자리가 각각 필요합니다")),
    };
    let ExprKind::CollectionConstructor {elements}=&columns.kind else {
        return Err(XyCallError::at(columns,"시간선 열들에는 실제 공개 관측 두 열이 필요합니다"));
    };
    let [time,measure]=elements.as_slice() else {
        return Err(XyCallError::at(columns,"시간선 열들에는 실제 공개 관측 두 열이 필요합니다"));
    };
    let axes=resolve_axes(source,time,measure).map_err(|message|XyCallError::at(columns,message))?;
    if !matches!(&axes.axes[0].kind,TableColumnKind::Unit(dim) if *dim==ddonirang_core::UnitDim::TIME) {
        return Err(XyCallError::at(time,"시간선 가로축에는 시간 차원의 실제 관측 열이 필요합니다"));
    }
    if !matches!(&axes.axes[1].kind,TableColumnKind::Unit(_)) {
        return Err(XyCallError::at(measure,"시간선 세로축에는 단위 수량의 실제 관측 열이 필요합니다"));
    }
    let (source,axes)=axes.into_columns();
    let selection=XySelection::from_timeline_source(source,axes).map_err(|message|XyCallError::at(columns,message))?;
    check_literal_display_units(&selection,display)?;
    Ok((selection,Some(display)))
}

fn check_literal_display_units(selection:&XySelection, display:&Expr)->Result<(),XyCallError> {
    if let ExprKind::CollectionConstructor { elements }=&display.kind {
        let [x,y]=elements.as_slice() else {
            return Err(XyCallError::at(display,"단위에는 가로·세로의 두 글이 필요합니다"));
        };
        if let (ExprKind::Literal(ddonirang_lang::Literal::String(x)),
                ExprKind::Literal(ddonirang_lang::Literal::String(y)))=(&x.kind,&y.kind) {
            checked_display_units(selection, display, [x,y])?;
        }
    }
    Ok(())
}

fn checked_display_units(selection: &XySelection, expression: &Expr, symbols: [&str;2])
    -> Result<[ddonirang_core::UnitSpec;2],XyCallError> {
    use ddonirang_lang::runtime::ResultTableColumnType;
    let axis = |index: usize| {
        let site = match &expression.kind {
            ExprKind::CollectionConstructor { elements } => elements.get(index).unwrap_or(expression),
            _ => expression,
        };
        let unit=ddonirang_core::unit_spec_from_symbol(symbols[index])
            .ok_or_else(||XyCallError::at(site,"등록되지 않은 표시 단위입니다"))?;
        if !matches!(&selection.axes()[index].kind,ResultTableColumnType::Unit(dim) if *dim==unit.dim) {
            return Err(XyCallError::at(site,"표시 단위의 차원이 선택한 관측 열과 다릅니다"));
        }
        Ok(unit)
    };
    Ok([axis(0)?,axis(1)?])
}

pub(crate) fn bind_display_units(selection: XySelection, expression: &Expr, supplied: &ddonirang_lang::Value)
    -> Result<XySelection,XyCallError> {
    use ddonirang_lang::Value;
    let Value::List(items)=supplied else {
        return Err(XyCallError::at(expression,"단위에는 가로·세로의 두 글이 필요합니다"));
    };
    let [Value::String(x),Value::String(y)]=items.as_slice() else {
        return Err(XyCallError::at(expression,"단위에는 가로·세로의 두 글이 필요합니다"));
    };
    let units=checked_display_units(&selection,expression,[x,y])?;
    selection.with_display_units(units).map_err(|message|XyCallError::at(expression,message))
}

pub(super) fn exact_observation_unit(
    canonical: &str,
    dim: ddonirang_core::UnitDim,
) -> Option<ddonirang_core::exact_unit::ExactUnitValue> {
    use ddonirang_core::exact_unit::ExactUnitValue;

    let (text, _) = canonical.split_once('@')?;
    let magnitude = text.parse::<num_rational::BigRational>().ok()?;
    let value = ExactUnitValue::from_canonical(magnitude, dim).ok()?;
    (value.canonical_text() == canonical).then_some(value)
}

fn converted_display_bound(
    cell: &Value,
    dtype: Option<&str>,
    display: ddonirang_core::UnitSpec,
) -> Option<f64> {
    use ddonirang_core::{Fixed64, UnitValue};
    let canonical = cell["value_canon"].as_str()?;
    let (text, symbol) = canonical.split_once('@')?;
    let dim = display.dim;
    if dtype == Some("exact_unit_v1") {
        use num_traits::ToPrimitive;

        return exact_observation_unit(canonical, dim)?
            .to_unit(display).ok()?.to_f64().filter(|value| value.is_finite());
    }
    let value=Fixed64::parse_decimal_exact(text)?;
    let source = if ddonirang_core::units::base_unit_symbol_for_dim(dim)==Some(symbol) || dim.format()==symbol {
        UnitValue { value,dim }
    } else {
        let spec=ddonirang_core::unit_spec_from_symbol(symbol).filter(|spec|spec.dim==dim)?;
        UnitValue::try_from_spec(value,spec).ok()?
    };
    Some(source.to_unit(display).ok()?.raw_i64() as f64 / Fixed64::ONE_RAW as f64)
}

/// Private selected tables from one validated joint sample stream. No new wire
/// fields: preserve the existing v2 columns/rows, canonical cells and provenance.
pub(crate) fn selected_tables(candidate:&JointXyCandidate)->Result<Vec<Value>,String> {
    let same=|a:&Value,b:&Value|a["identity"]==b["identity"];
    let mut result=Vec::new();
    for table in candidate.full_projection["tables"].as_array().ok_or_else(||fail("표 공급 없음"))? {
        let columns=table["columns"].as_array().ok_or_else(||fail("열 공급 없음"))?;
        let x=columns.iter().position(|c|same(c,&candidate.axis_columns[0]));
        let y=columns.iter().position(|c|same(c,&candidate.axis_columns[1]));
        if x.is_none()&&y.is_none(){continue;}
        let (Some(x),Some(y))=(x,y)else{return Err(fail("두 축의 공동 표본 표가 없습니다"))};
        let indices=if x==y {vec![x]}else{vec![x,y]};
        let mut selected=table.clone();selected["columns"]=Value::Array(indices.iter().map(|i|columns[*i].clone()).collect());
        for row in selected["rows"].as_array_mut().ok_or_else(||fail("표본 행 없음"))? {
            let cells=row["cells"].as_array().ok_or_else(||fail("표본 값 없음"))?;
            row["cells"]=Value::Array(indices.iter().map(|i|cells[*i].clone()).collect());
        }
        result.push(selected);
    }
    Ok(result)
}
fn plot_number(cell:&Value,kind:&TableColumnKind)->Result<Option<f64>,String> {
    if cell["status"]!="present" {return Ok(None)}
    if !numeric(kind) {return Err(fail("축의 수량 타입이 다릅니다"))}
    let text=cell["value_canon"].as_str().ok_or_else(||fail("정확한 축 값이 없습니다"))?;
    // Typed quantities were admitted above. This conversion is only screen
    // projection; canonical cells/units are retained verbatim in the v2 table.
    let text=match kind {
        TableColumnKind::Unit(_)=>text.split_once('@')
            .ok_or_else(||fail("수량의 단위 canonical이 다릅니다"))?.0,
        TableColumnKind::Existing(TypeRef::Named(name))=>{
            let prefix=match ddonirang_lang::stdlib::canonicalize_type_alias(name) {
                "큰바른수"=>Some("큰바른수{"),
                "나눔수"=>Some("나눔수{"),
                _=>None,
            };
            match prefix {
                Some(prefix)=>text.strip_prefix(prefix).and_then(|t|t.strip_suffix('}'))
                    .ok_or_else(||fail("축 타입과 수량 canonical이 다릅니다"))?,
                None=>text,
            }
        },
        _=>text,
    };
    let parse=|s:&str|s.trim().parse::<f64>().map_err(|_|fail("축 값의 화면 투영 범위를 지원하지 않습니다"));
    let value=if let Some((a,b))=text.split_once('/') {
        let denominator=parse(b)?;
        if denominator==0.0{return Err(fail("축 분모가 영입니다"))}
        let numerator=parse(a)?;
        if numerator.is_finite() && denominator.is_finite() { numerator/denominator }
        else { screen_ratio(a,b)? }
    }else{parse(text)?};
    if !value.is_finite(){return Err(fail("축 값의 화면 투영 범위를 지원하지 않습니다"))}
    Ok(Some(value))
}
// Only project the ratio. Never round or rewrite the canonical observation.
fn screen_ratio(a:&str,b:&str)->Result<f64,String> {
    fn parts(input:&str)->Result<(f64,i64),String> {
        let raw=input.trim();
        let digits=raw.strip_prefix('-').or_else(||raw.strip_prefix('+')).unwrap_or(raw);
        if digits.is_empty() || !digits.bytes().all(|c|c.is_ascii_digit()) {
            return Err(fail("축 값의 화면 투영 범위를 지원하지 않습니다"))
        }
        let digits=digits.trim_start_matches('0');
        if digits.is_empty(){return Ok((0.0,0))}
        let prefix=&digits[..digits.len().min(17)];
        let value=prefix.parse::<f64>().map_err(|_|fail("축 값의 화면 투영 범위를 지원하지 않습니다"))?;
        let mantissa=value / 10f64.powi(prefix.len() as i32-1);
        Ok((if raw.starts_with('-'){-mantissa}else{mantissa},digits.len() as i64-1))
    }
    let (a,ae)=parts(a)?;
    let (b,be)=parts(b)?;
    if b==0.0{return Err(fail("축 분모가 영입니다"))}
    if a==0.0{return Ok(0.0)}
    let value=format!("{}e{}",a/b,ae-be).parse::<f64>()
        .map_err(|_|fail("축 값의 화면 투영 범위를 지원하지 않습니다"))?;
    if value==0.0 || !value.is_finite(){return Err(fail("축 값의 화면 투영 범위를 지원하지 않습니다"))}
    Ok(value)
}
fn axis_screen_fraction(value:f64,min:f64,max:f64)->f64 {
    if min==max {return 0.5;}
    let span=max-min;
    if span.is_finite() {
        (value-min)/span
    } else {
        // Opposite finite extremes can have an infinite difference. Scale
        // before subtracting so valid screen points do not become NaN/zero.
        let scale=min.abs().max(max.abs());
        (value/scale-min/scale)/(max/scale-min/scale)
    }
}
// Screen annotation only, never a canonical quantity or a unit conversion.
// Bound the text width for finite extremes without hiding their exponent.
fn screen_number(value:f64)->String {
    if value==0.0 {return "0".into();}
    if value.abs()>=1e6 || value.abs()<0.001 {
        let text=format!("{value:.2e}");
        let (mantissa,exponent)=text.split_once('e').expect("scientific formatter");
        format!("{}e{exponent}",mantissa.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{value:.3}").trim_end_matches('0').trim_end_matches('.').into()
    }
}
/// Final view is existing scene_plane2.v1. Canonical data never comes back from
/// screen coordinates: the separately sealed existing table owns exact values.
pub(crate) fn project_joint(selection:&ddonirang_lang::runtime::XySelection,trace:&Value,run:&str,expected_branch:Option<&BranchContext>)
    ->Result<(ddonirang_lang::runtime::PlaneScene,JointXyCandidate),String> {
    use ddonirang_core::Fixed64;
    use ddonirang_lang::runtime::{PlaneScene,PlaneElement};
    let mut candidate=produce_joint_candidate(&transported_axes(selection),trace,run,expected_branch)?;
    let mut points=Vec::new();
    let display_units=selection.display_units();
    let mut display_bounds=[(f64::INFINITY,f64::NEG_INFINITY);2];
    let mut display_overflow=[false;2];
    for sample in &candidate.samples {
        let x=plot_number(&sample.cells[0],&candidate.axis_types[0])?;
        let y=plot_number(&sample.cells[1],&candidate.axis_types[1])?;
        points.push(match (x,y) {
            (Some(x),Some(y)) => {
                if let Some(units)=display_units {
                    for i in 0..2 {
                        let dtype = candidate.axis_columns[i]["dtype"].as_str();
                        if let Some(value) = converted_display_bound(&sample.cells[i], dtype, units[i]) {
                            let (lo,hi)=&mut display_bounds[i];
                            *lo=lo.min(value);
                            *hi=hi.max(value);
                        } else {
                            display_overflow[i]=true;
                        }
                    }
                }
                Some([x,y])
            }
            _=>None,
        });
    }
    let mut min=[f64::INFINITY;2];let mut max=[f64::NEG_INFINITY;2];
    for p in points.iter().flatten(){for i in 0..2{min[i]=min[i].min(p[i]);max[i]=max[i].max(p[i]);}}
    let raw=|n:f64|Fixed64::from_raw_i64((n*Fixed64::ONE_RAW as f64).round() as i64);
    let normalized=|p:[f64;2]|-> [f64;2] {std::array::from_fn(|i|axis_screen_fraction(p[i],min[i],max[i]))};
    let mut elements=Vec::new();let mut previous:Option<[f64;2]>=None;
    for (point, sample) in points.into_iter().zip(&candidate.samples) {
        let Some(point)=point else{previous=None;continue};let p=normalized(point);
        if selection.connects_points() {if let Some(a)=previous {
            let dx=p[0]-a[0];let dy=p[1]-a[1];let length=dx.hypot(dy);
            if length>0.0 {let o=[-dy/length*0.003,dx/length*0.003];
                let vertices=[[a[0]+o[0],a[1]+o[1]],[p[0]+o[0],p[1]+o[1]],[p[0]-o[0],p[1]-o[1]],[a[0]-o[0],a[1]-o[1]]].map(|v|[raw(v[0]),raw(v[1])]).to_vec();elements.push(PlaneElement::Polygon{vertices});}
        }}
        candidate.point_events.push(XyPointEvent { element_index: elements.len(), display_event_index: sample.display_event_index });
        elements.push(PlaneElement::Circle{center:[raw(p[0]),raw(p[1])],radius:raw(0.012)});previous=Some(p);
    }
    let label=|i:usize| {
        let axis=if i==0{"가로"}else{"세로"};
        let name=candidate.axis_columns[i]["label"].as_str().unwrap_or(&selection.axes()[i].name);
        let requested=display_units.map(|units|units[i].symbol);
        let supplied=candidate.axis_columns[i]["unit"].as_str().filter(|unit|!unit.is_empty());
        let unit=requested.or(supplied).unwrap_or("단위 미표기");
        let full=format!("{axis}: {name} [{unit}]");
        // This is a conservative display budget, not a font metric or a
        // semantic name limit. Never truncate the supplied name or unit:
        // the sealed table keeps both in full, in selected-axis order.
        // Repeated X/Y has one table column, so first and last still agree.
        let columns=full.chars().map(|c|match c {
            'A'..='Z'|'m'|'w'|'@'|'%'=>2,
            c if c.is_ascii()=>1,
            _=>2,
        }).sum::<usize>();
        if columns<=24 {full}
        else {
            let column=if i==0{"첫"}else{"끝"};
            if let Some(unit)=requested {format!("{axis}: 표의 {column} 열 [{unit}]")}
            else {format!("{axis}: 표의 {column} 열")}
        }
    };
    let range=|i:usize| {
        let axis=if i==0{"가로"}else{"세로"};
        if !min[i].is_finite() {return format!("{axis}: 현재 표본 없음");}
        // Mark approximation even for integer-looking screen values. In
        // particular, f64 rounding must not claim equality of exact cells.
        let (low,high)=if display_units.is_some() {
            if display_overflow[i] {return format!("{axis}: 정확한 범위는 표");}
            display_bounds[i]
        } else {(min[i],max[i])};
        format!("{axis} ≈ {} … {}",screen_number(low),screen_number(high))
    };
    elements.push(PlaneElement::Text{position:[raw(0.02),raw(-0.12)],content:label(0)});
    elements.push(PlaneElement::Text{position:[raw(0.02),raw(-0.25)],content:range(0)});
    elements.push(PlaneElement::Text{position:[raw(0.02),raw(1.04)],content:label(1)});
    elements.push(PlaneElement::Text{position:[raw(0.02),raw(1.17)],content:range(1)});
    elements.push(PlaneElement::Text{position:[raw(0.02),raw(1.31)],content:"화면 근사 / 정확값은 표".into()});
    Ok((PlaneScene{measured_bounds:None,elements,horizontal:[raw(-0.2),raw(1.2)],vertical:[raw(-0.36),raw(1.47)]},candidate))
}

#[cfg(test)]
#[path = "xy/sparse_projection_tests.rs"]
mod sparse_projection_tests;

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) const SOURCE:&str="(경과: 1@s, 위치: 2@m, 완료: 참) 내보임.";
    #[test]
    fn long_fraction_is_approximated_only_for_screen() {
        let zeros="0".repeat(2424);
        assert_eq!(screen_ratio(&format!("1{zeros}"),&format!("2{zeros}")).unwrap(),0.5);
        assert_eq!(screen_ratio(&format!("-1{zeros}"),&format!("2{zeros}")).unwrap(),-0.5);
        assert!(screen_ratio(&format!("1{zeros}"),"0").is_err());
        assert!(screen_ratio("1",&format!("1{zeros}")).is_err());
        assert!(screen_ratio(&format!("1{zeros}"),"1").is_err());
    }
    #[test]
    fn screen_range_keeps_finite_extremes_ordered() {
        for (min,max) in [(-1e308,1e308),(-f64::MAX,f64::MAX)] {
            assert_eq!(axis_screen_fraction(min,min,max),0.0);
            assert_eq!(axis_screen_fraction(0.0,min,max),0.5);
            assert_eq!(axis_screen_fraction(max,min,max),1.0);
        }
        assert_eq!(axis_screen_fraction(-2.0,-2.0,6.0),0.0);
        assert_eq!(axis_screen_fraction(2.0,-2.0,6.0),0.5);
        assert_eq!(axis_screen_fraction(6.0,-2.0,6.0),1.0);
        assert_eq!(axis_screen_fraction(f64::MAX,f64::MAX,f64::MAX),0.5);
    }
    pub(super) fn axes(source:&str,x:&str,y:&str)->Result<ResolvedXyAxes,String> {
        let mut program=ddonirang_lang::parse_v25(source,"xy.ddn").map_err(|e|format!("{e:?}"))?;
        ddonirang_lang::canonicalize(&mut program).map_err(|e|format!("{e:?}"))?;
        // Internal resolver exercise, not public graph dispatch or source lowering.
        let parsed=ddonirang_lang::parse_v25(&format!("가로축 := {x}. 세로축 := {y}."),"axes.ddn").unwrap();
        let ddonirang_lang::Stmt::Definition{value:a,..}=&parsed.root_stmts[0] else {panic!("axis")};
        let ddonirang_lang::Stmt::Definition{value:b,..}=&parsed.root_stmts[1] else {panic!("axis")};
        resolve_axes(&program,a,b)
    }
    pub(super) fn trace()->Value {
        crate::runtime_surface::run_summary_from_supported_source_profile(SOURCE,"xy.ddn",Some(1),Some("v1-core-v25"))
            .unwrap()["public_observation_trace"].clone()
    }
    #[test]
    fn actual_trace_units_swap_same_axis_and_source_are_preserved() {
        let trace=trace();let before=trace.clone();let run=trace["run_id"].as_str().unwrap();
        let axes=axes(SOURCE,"관찰.경과","관찰.위치").unwrap();
        let joint=produce_joint_candidate(&axes,&trace,run,None).unwrap();
        assert_eq!(joint.samples.len(),1);assert_eq!(joint.axis_columns[0]["unit"],"s");assert_eq!(joint.axis_columns[1]["unit"],"m");
        assert!(matches!(joint.axis_types[0],TableColumnKind::Unit(_)));assert!(joint.branch.is_none());
        assert_eq!(joint.samples[0].cells[0]["value_canon"],"1@s");assert_eq!(joint.samples[0].cells[1]["value_canon"],"2@m");
        assert_eq!(joint.samples[0].committed_madi,0);assert_eq!(joint.samples[0].state_hash,trace["samples"][0]["state_hash"].as_str().unwrap());
        assert_eq!(joint.full_projection["source_trace_hash"],crate::deterministic_debug::public_observation_trace_hash(&trace));
        let swapped=super::tests::axes(SOURCE,"관찰.위치","관찰.경과").unwrap();
        let swap=produce_joint_candidate(&swapped,&trace,run,None).unwrap();
        assert_eq!(swap.samples[0].cells,[joint.samples[0].cells[1].clone(),joint.samples[0].cells[0].clone()]);
        let same=super::tests::axes(SOURCE,"관찰.위치","관찰.위치").unwrap();
        let same=produce_joint_candidate(&same,&trace,run,None).unwrap();assert_eq!(same.samples[0].cells[0],same.samples[0].cells[1]);
        assert_eq!(trace,before);
    }
    #[test]
    fn exact_unit_timeline_keeps_fractional_trace_and_converts_display_bounds() {
        let source = r#"(경과: 0.125@s, 위치: 0.25@m) 내보임. 높이보기 := (열들=차림[관찰.경과, 관찰.위치], 단위=차림["ms", "cm"]) 표준보기.시간선."#;
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "xy-exact.ddn", Some(1), Some("v1-core-v25"),
        ).unwrap();
        let trace = &result["public_observation_trace"];
        assert_eq!(trace["columns"][0]["dtype"], "exact_unit_v1");
        assert_eq!(trace["samples"][0]["cells"][0]["value_canon"], "1/8@s");
        assert_eq!(trace["samples"][0]["cells"][1]["value_canon"], "1/4@m");
        let cm = ddonirang_core::unit_spec_from_symbol("cm").unwrap();
        assert_eq!(
            converted_display_bound(&trace["samples"][0]["cells"][1], Some("exact_unit_v1"), cm),
            Some(25.0),
        );
    }
    #[test]
    fn observations_inside_root_hooks_supply_axes() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "xy-hook.ddn", Some(3), Some("v1-core-v25"));
        let points = |source: &str| {
            let result = run(source).unwrap();
            result["bogae_projection"]["candidates"][0]["artifact"]["view"]["elements"].as_array().unwrap()
                .iter().filter(|element| element["kind"] == "circle").count()
        };
        let head = "채비 { 수 := 0. }.\n";
        let view = "점 := (가로=관찰.앞, 세로=관찰.뒤) 표준보기.흩어진점.";
        assert_eq!(points(&format!("{head}(매마디)마다 {{ 수 <- 수 + 1. (앞:수, 뒤:수 * 2) 내보임. }}.\n{view}")), 3);
        assert_eq!(points(&format!("{head}(매마디)마다 {{ 수 <- 수 + 1. (수 > 0)이면 {{ (앞:수, 뒤:수 * 2) 내보임. }}. }}.\n{view}")), 3);
        // One emission still owns both axes, and a repeated name inside hooks stays ambiguous.
        for source in [
            format!("{head}(매마디)마다 {{ 수 <- 수 + 1. (앞:수) 내보임. (뒤:수) 내보임. }}.\n{view}"),
            format!("{head}(매마디)마다 {{ (앞:수, 뒤:수) 내보임. 수 <- 수 + 1. (앞:수, 뒤:수) 내보임. }}.\n{view}"),
        ] { assert!(run(&source).unwrap_err().to_string().contains("E_CHECK_XY_SELECTION"), "{source}"); }
        // Before the first emission the views are empty and the run goes on.
        let late = |view: &str| format!("{head}(매마디)마다 {{ 수 <- 수 + 1. (수 > 5)이면 {{ (앞:수, 뒤:수 * 2, 갈래:\"가나\", 길이:수 * 1@m) 내보임. }}. }}.\n{view}");
        assert_eq!(points(&late(view)), 0);
        for view in ["표 := (열들=차림[관찰.뒤]) 표준보기.결과표.",
            "막 := (열들=차림[관찰.갈래, 관찰.길이], 단위=\"m\", 이름=\"길이\") 표준보기.막대."] {
            assert!(run(&late(view)).is_ok(), "{view}: {:?}", run(&late(view)).err());
        }
        // A root declaration keeps its name when a hook reuses it.
        assert_eq!(points(&format!("{head}(앞:수, 뒤:수) 내보임.\n(매마디)마다 {{ 수 <- 수 + 1. (앞:수) 내보임. }}.\n{view}")), 3);
    }
    #[test]
    fn a_linked_gaji_leaves_selected_columns_with_the_written_source() {
        let run = |source: &str| crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "xy-gaji.ddn", Some(1), Some("v1-core-v25"));
        let emitted = "(번호) 1..=3에 대해 { (때:번호 * 1@s, 자리:번호 * 2@m, 갈래:차림[\"가\", \"나\", \"다\"][번호 - 1]) 내보임. }.\n";
        for view in [
            "보기 := (가로=관찰.때, 세로=관찰.자리) 표준보기.좌표선.",
            "보기 := (가로=관찰.때, 세로=관찰.자리) 표준보기.흩어진점.",
            "보기 := (열들=차림[관찰.때, 관찰.자리], 단위=차림[\"s\", \"m\"]) 표준보기.시간선.",
            "보기 := (열들=차림[관찰.갈래, 관찰.자리], 단위=\"m\", 이름=\"자리\") 표준보기.막대.",
            "보기 := (열들=차림[관찰.자리]) 표준보기.결과표.",
        ] {
            let alone = run(&format!("중력 := 9.8@m/s^2.\n{emitted}{view}")).unwrap();
            let linked = run(&format!("중력 := () 상수.표준중력.\n{emitted}{view}"));
            assert!(linked.is_ok(), "{view}: {:?}", linked.err());
            // Only the source name and its places differ. What is shown is the same.
            let shown = |result: &serde_json::Value| {
                let view = &result["bogae_projection"]["candidates"][0]["artifact"]["view"];
                let cells = view["table_projection"]["tables"][0]["rows"].as_array().into_iter().flatten()
                    .map(|row| row["cells"].clone()).collect::<Vec<_>>();
                (view["elements"].as_array().cloned().unwrap_or_default(), cells)
            };
            let expected = shown(&alone);
            assert!(!expected.0.is_empty() || !expected.1.is_empty(), "{view}: nothing was shown");
            assert_eq!(expected, shown(&linked.unwrap()), "{view}");
        }
    }
    #[test]
    fn refuse_non_numeric_other_emissions_and_unresolved_axes() {
        assert!(axes(SOURCE,"관찰.완료","관찰.위치").is_err());
        assert!(axes(SOURCE,"관찰.미공급","관찰.위치").is_err());
        assert!(axes("(가: 1) 내보임. (나: 2) 내보임.","관찰.가","관찰.나").is_err());
    }
    #[test]
    fn refuse_wrong_run_source_and_unbound_branch() {
        let trace=trace();let axes=axes(SOURCE,"관찰.경과","관찰.위치").unwrap();
        assert!(produce_joint_candidate(&axes,&trace,"wrong",None).is_err());
        let mut other=trace.clone();other["source_identity"]=serde_json::json!("sha256:other");
        assert!(produce_joint_candidate(&axes,&other,trace["run_id"].as_str().unwrap(),None).is_err());
        let branch=BranchContext{parent_run_id:"parent".into(),madi:0,state_hash:"state".into()};
        assert!(produce_joint_candidate(&axes,&trace,trace["run_id"].as_str().unwrap(),Some(&branch)).is_err());
        let mut branch_trace=trace.clone();branch_trace["parent_run_id"]=serde_json::json!("parent");branch_trace["branch_madi"]=serde_json::json!(0);branch_trace["branch_state_hash"]=serde_json::json!("state");
        assert!(produce_joint_candidate(&axes,&branch_trace,trace["run_id"].as_str().unwrap(),None).is_err());
        assert_eq!(produce_joint_candidate(&axes,&branch_trace,trace["run_id"].as_str().unwrap(),Some(&branch)).unwrap().branch,Some(branch));
    }
    #[test]
    fn sparse_status_is_preserved_and_separate_emissions_are_not_zipped() {
        let mut trace=trace();let run=trace["run_id"].as_str().unwrap().to_owned();let axes=axes(SOURCE,"관찰.경과","관찰.위치").unwrap();
        // Deliberate contract mutation, not a real sparse-source execution.
        let cell=trace["samples"][0]["cells"][1].as_object_mut().unwrap();
        cell.remove("value_canon");cell.remove("value_text");cell.insert("status".into(),serde_json::json!("missing"));cell.insert("reason".into(),serde_json::json!("#원천없음"));
        let joint=produce_joint_candidate(&axes,&trace,&run,None).unwrap();
        assert_eq!(joint.samples[0].cells[1]["status"],"missing");assert_eq!(joint.samples[0].cells[1]["reason"],"#원천없음");
        assert!(joint.samples[0].cells[1].get("value_canon").is_none());
        let mut split=trace.clone();let cells=split["samples"][0]["cells"].as_array().unwrap().clone();
        let mut first=split["samples"][0].clone();first["cells"]=serde_json::json!([cells[0]]);
        let mut second=first.clone();second["cells"]=serde_json::json!([cells[1]]);
        split["samples"]=serde_json::json!([first,second]);
        assert!(produce_joint_candidate(&axes,&split,&run,None).is_err());
    }

    #[test]
    fn supplied_sparse_status_breaks_sealed_polyline_without_fabricating_values() {
        use ddonirang_lang::stdlib::xy_registration_r1::{checked_descriptor,XyMode};
        // Real dense source/trace and registered typed axes. Sparse states below
        // are deliberate producer-contract mutations, not public sparse syntax.
        let source="채비 { 계수 := 0. }. (매마디)마다 { 계수 <- 계수 + 1. }. (경과:계수 * 1@s,위치:계수 * 2@m) 내보임.";
        let original=crate::runtime_surface::run_summary_from_supported_source_profile(source,"xy.ddn",Some(5),Some("v1-core-v25"))
            .unwrap()["public_observation_trace"].clone();
        let selection=axes(source,"관찰.경과","관찰.위치").unwrap()
            .into_typed(&checked_descriptor(XyMode::Polyline).unwrap()).unwrap();
        let run=original["run_id"].as_str().unwrap();
        for status in ["gap","missing","pruned"] {
            let mut trace=original.clone();
            let cell=trace["samples"][2]["cells"][1].as_object_mut().unwrap();
            cell.remove("value_canon");cell.remove("value_text");
            cell.insert("status".into(),serde_json::json!(status));
            if status=="missing" {cell.insert("reason".into(),serde_json::json!("#원천없음"));}
            let before=trace.clone();
            let (scene,table)=crate::deterministic_debug::build_xy_public_observation_projection(&trace,run,&selection,None).unwrap();
            assert_eq!(trace,before);
            let circles=scene.elements.iter().filter(|e|matches!(e,ddonirang_lang::runtime::PlaneElement::Circle{..})).count();
            let segments:Vec<_>=scene.elements.iter().filter_map(|e|match e {
                ddonirang_lang::runtime::PlaneElement::Polygon{vertices}=>Some(vertices),_=>None,
            }).collect();
            assert_eq!(circles,4);assert_eq!(segments.len(),2);
            for segment in segments {
                let xs:Vec<_>=segment.iter().map(|p|p[0].raw_i64()).collect();
                let middle=ddonirang_core::Fixed64::ONE_RAW/2;
                assert!(xs.iter().all(|x|*x<middle)||xs.iter().all(|x|*x>middle),"line bridged supplied sparse sample");
            }
            let rows=table["tables"][0]["rows"].as_array().unwrap();
            assert_eq!(rows.len(),5);
            // Trace cells carry identity; v2 tables put it on the column.
            let mut expected=trace["samples"][2]["cells"][1].as_object().unwrap().clone();
            let identity=expected.remove("identity").unwrap();
            assert_eq!(table["tables"][0]["columns"][1]["identity"],identity);
            assert_eq!(rows[2]["cells"][1],Value::Object(expected));
            assert!(rows[2]["cells"][1].get("value_canon").is_none());
            assert!(table["projection_hash"].as_str().is_some_and(|hash|!hash.is_empty()));
        }
    }

    #[test]
    fn supplied_branch_context_cannot_be_sealed_as_an_unbound_xy_view() {
        use ddonirang_lang::stdlib::xy_registration_r1::{checked_descriptor,XyMode};
        let mut trace=trace();
        let selection=axes(SOURCE,"관찰.경과","관찰.위치").unwrap()
            .into_typed(&checked_descriptor(XyMode::Polyline).unwrap()).unwrap();
        // This fixture checks the final projection gate, not a real branch run.
        trace["parent_run_id"]=serde_json::json!("UI_TEST_PARENT_NOT_A_REAL_BRANCH");
        trace["branch_madi"]=serde_json::json!(0);
        trace["branch_state_hash"]=trace["samples"][0]["state_hash"].clone();
        let before=trace.clone();let run=trace["run_id"].as_str().unwrap();
        let error=crate::deterministic_debug::build_xy_public_observation_projection(&trace,run,&selection,None).err().unwrap();
        assert!(error.contains("branch 표본에는 명시된 부모 문맥이 필요합니다"),"{error}");
        assert_eq!(trace,before);
    }
}

#[cfg(test)]
#[path = "xy/point_link_projection_tests.rs"]
mod point_link_projection_tests;
