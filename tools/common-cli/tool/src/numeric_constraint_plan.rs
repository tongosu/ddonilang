//! Compilation-local numeric constraints. These keys are not stored identities.
//! Projection and consumers must use source owners, never runtime Value shapes.
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::Arc;
use crate::ddn_runtime::DdnProgram;
use ddonirang_core::platform::RecordFieldType;
use ddonirang_lang::{CanonProgram, Expr, ExprKind, Literal, NodeId, SeedDef, Stmt, TopLevelItem, TypeRef};
mod generic_application;
pub(crate) use generic_application::source_diagnostic as generic_source_diagnostic;

// Internal candidate only. D1 definition/pin admission must precede any
// public dispatch. No Deserialize, public TypeRef, or saved identity is issued.
pub(crate) struct TableSelectionCandidate {
    pub(crate) source: String,
    pub(crate) fields: Vec<TableSelectionField>,
}
pub(crate) struct TableSelectionField {
    pub(crate) declaration: NodeId,
    pub(crate) observation: NodeId,
    pub(crate) name: String,
    pub(crate) source_ref: String,
    pub(crate) kind: TableColumnKind,
}
#[derive(Clone, Debug)]
pub(crate) enum TableColumnKind { Existing(TypeRef), Unit(ddonirang_core::UnitDim) }

impl TableSelectionCandidate {
    /// Internal transport only: calling this does not admit a source callable.
    /// D1 callable/pin admission must be checked before any public evaluation.
    pub(crate) fn into_typed(self, registration:&ddonirang_lang::stdlib::CheckedResultTableDescriptor)
        ->Result<ddonirang_lang::runtime::ResultTableSelection,String> {
        use ddonirang_lang::runtime::{ResultTableColumn,ResultTableColumnType,ResultTableSelection};
        let columns=self.fields.into_iter().map(|field|ResultTableColumn {
            declaration:field.declaration,observation:field.observation,name:field.name,source_ref:field.source_ref,
            kind:match field.kind {TableColumnKind::Existing(ty)=>ResultTableColumnType::Existing(ty),
                TableColumnKind::Unit(unit)=>ResultTableColumnType::Unit(unit)},
        }).collect();
        ResultTableSelection::from_resolved_source(registration,self.source,columns)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ObservationSource<'a> {
    Analysis(&'a CanonProgram),
    Runtime(&'a DdnProgram),
}

impl<'a> ObservationSource<'a> {
    pub(crate) fn program(self) -> &'a CanonProgram {
        match self {
            Self::Analysis(program) => program,
            Self::Runtime(program) => program.canonical_program(),
        }
    }

    fn field_ref(
        self,
        declaration: NodeId,
        span: ddonirang_lang::Span,
    ) -> Result<String, String> {
        match self {
            Self::Analysis(program) => Ok(format!(
                "{}#bytes={}:{}", program.origin.file_path, span.start, span.end
            )),
            Self::Runtime(program) => program.public_observation_source_ref(declaration)
                .map(|(source_ref, _, _)| source_ref),
        }
    }
}

impl<'a> From<&'a CanonProgram> for ObservationSource<'a> {
    fn from(program: &'a CanonProgram) -> Self {
        Self::Analysis(program)
    }
}

/// Resolve direct selectors against actual root public declarations. Nested /
/// imported scopes require their existing owner supplier; never guess by name.
pub(crate) fn table_selection_candidate<'a>(source: impl Into<ObservationSource<'a>>, selection: &Expr)
    -> Result<TableSelectionCandidate, String> {
    let fail = |message: &str| format!("E_AUTHORED_BOGAE: {message}");
    let ExprKind::CollectionConstructor { elements } = &selection.kind else {
        return Err(fail("열 선택 후보는 직접 관찰 참조의 차림이어야 합니다"));
    };
    direct_observation_columns(source.into(), elements.iter(), false)
}

/// Resolve two roles against one source plan. Some views deliberately let
/// both roles name the same observation column.
pub(crate) fn direct_observation_pair(
    source: ObservationSource<'_>,
    first: &Expr,
    second: &Expr,
    allow_same_column: bool,
) -> Result<(String, [TableSelectionField; 2]), String> {
    let selection = direct_observation_columns(source, [first, second].into_iter(), allow_same_column)?;
    let fields: [TableSelectionField; 2] = selection.fields.try_into()
        .map_err(|_| "E_AUTHORED_BOGAE: 두 관측 열이 필요합니다".to_string())?;
    if fields[0].observation != fields[1].observation {
        return Err("E_AUTHORED_BOGAE: 두 축은 같은 공개 관측 emission에 속해야 합니다; 자동 결합하지 않습니다".into());
    }
    Ok((selection.source, fields))
}

/// Each direct reference keeps its declaration, emission owner and source location.
fn direct_observation_columns<'a>(
    source: ObservationSource<'_>,
    elements: impl ExactSizeIterator<Item = &'a Expr>,
    allow_same_column: bool,
) -> Result<TableSelectionCandidate, String> {
    let fail = |message: &str| format!("E_AUTHORED_BOGAE: {message}");
    let program = source.program();
    if elements.len() == 0 { return Err(fail("열 선택 후보는 비어 있을 수 없습니다")); }
    // This helper deliberately supports only the root scope. A local binding
    // named 관찰 must not silently fall back to the builtin namespace.
    if program.root_stmts.iter().any(|stmt| match stmt {
        Stmt::Definition { name, .. } => name == "관찰",
        Stmt::DeclBlock { items, .. } => items.iter().any(|item| item.name == "관찰"),
        Stmt::Mutate { target, .. } => matches!(&target.kind, ExprKind::Var(name) if name == "관찰"),
        _ => false,
    }) || program.items.iter().any(|item| matches!(item, TopLevelItem::SeedDef(seed) if seed.canonical_name == "관찰")) {
        return Err(fail("가려진 관찰 이름은 공개 관측 참조가 아닙니다"));
    }
    // Reuse the source admission's actual top-level declaration ownership.
    // A selector over a declared world value must receive that same static
    // initializer/type supply; runtime Value shapes are not a substitute.
    let world_decls=crate::ddn_runtime::authored_top_level_decl_names(program,&program.origin.source);
    let plan = NumericConstraintPlan::compile(program, &world_decls)?;
    let declarations: Vec<_> = program.root_stmts.iter().filter_map(|stmt| {
        if let Stmt::PublicObservation { fields, .. } = stmt { Some(fields) } else { None }
    }).flatten().collect();
    let mut seen = BTreeSet::new();
    let mut fields = Vec::with_capacity(elements.len());
    for expression in elements {
        let ExprKind::FieldAccess { target, field, .. } = &expression.kind else {
            return Err(fail("직접 관찰 필드 외의 열 선택은 지원하지 않습니다"));
        };
        if !matches!(&target.kind, ExprKind::Var(name) if name == "관찰") {
            return Err(fail("열 선택의 공개 관측 소유자가 해소되지 않았습니다"));
        }
        let matching: Vec<_> = declarations.iter().filter(|item| item.name == *field).collect();
        if matching.len() != 1 { return Err(fail("공개 관측 선언이 없거나 모호합니다")); }
        let declaration = matching[0];
        if !allow_same_column && !seen.insert(declaration.id) { return Err(fail("같은 공개 관측을 중복 선택했습니다")); }
        let kind = plan.expressions.get(&declaration.value.id).cloned().map(TableColumnKind::Existing)
            .or_else(|| plan.table_unit_dimensions.get(&declaration.value.id).copied().map(TableColumnKind::Unit))
            .ok_or_else(|| fail("공개 관측의 정적 타입 공급이 없습니다"))?;
        let observation = program.root_stmts.iter().find_map(|stmt| match stmt {
            Stmt::PublicObservation { id, fields, .. } if fields.iter().any(|item| item.id==declaration.id) => Some(*id),
            _=>None,
        }).ok_or_else(||fail("공개 관측의 선언 소유를 해소하지 못했습니다"))?;
        fields.push(TableSelectionField { declaration:declaration.id, observation, name: field.clone(), kind,
            source_ref: source.field_ref(declaration.id, declaration.name_span)? });
    }
    Ok(TableSelectionCandidate {
        source: format!("sha256:{}", crate::runtime_surface::sha256_hex(program.origin.source.as_bytes())),
        fields,
    })
}

/// Checked physical material + one source-local call. This is not a public
/// admission switch; the reviewed registration must be enabled separately.
pub(crate) struct ResolvedResultTableCall {
    registration:ddonirang_lang::stdlib::CheckedResultTableDescriptor,
    source:String,
    file:String,
    call:NodeId,
    span:(usize,usize),
    time_argument:Option<usize>,
    selection:Option<ddonirang_lang::runtime::ResultTableSelection>,
}
impl ResolvedResultTableCall {
    pub(crate) fn into_parts(self,program:&CanonProgram,call:&Expr)
        ->Result<(Option<usize>,Option<ddonirang_lang::runtime::ResultTableSelection>),String> {
        // NodeId is only a coordinate inside this exact source, never a
        // DefinitionIdentity/PinIdentity or a saved capability.
        let source=format!("sha256:{}",crate::runtime_surface::sha256_hex(program.origin.source.as_bytes()));
        if source!=self.source || program.origin.file_path!=self.file || call.id!=self.call
            || (call.span.start,call.span.end)!=self.span {
            return Err("E_AUTHORED_BOGAE: 결과표 호출의 원문 소유나 판본이 다릅니다".into());
        }
        use ddonirang_lang::stdlib::ResultTablePinRole as R;
        if !self.registration.check_owned_pin(self.registration.definition(),self.registration.pin(R::Columns),R::Columns) {
            return Err("E_AUTHORED_BOGAE: 결과표 받는자리의 등록 소유가 다릅니다".into());
        }
        Ok((self.time_argument,self.selection))
    }
}

pub(crate) fn resolve_registered_result_table_call<'a>(source:impl Into<ObservationSource<'a>>,call:&Expr,
    registration:&ddonirang_lang::stdlib::CheckedResultTableDescriptor,shadowed:bool)
    ->Result<Option<ResolvedResultTableCall>,String> {
    use ddonirang_lang::stdlib::ResultTablePinRole as R;
    let source = source.into();
    let program = source.program();
    let ExprKind::Call {func,args}=&call.kind else {return Ok(None)};
    if func!="표준보기.결과표" {return Ok(None);}
    let shadow_name=|name:&str|name==func || name=="표준보기";
    if shadowed || program.items.iter().any(|TopLevelItem::SeedDef(seed)|
        seed.callable_surface_names().iter().any(|name|shadow_name(name)))
        || program.root_stmts.iter().any(|stmt|match stmt {
            Stmt::Definition{name,..}=>shadow_name(name),
            Stmt::DeclBlock{items,..}=>items.iter().any(|item|shadow_name(&item.name)),
            Stmt::Mutate{target,..}=>matches!(&target.kind,ExprKind::Var(name) if shadow_name(name)),
            _=>false,
        }) {return Ok(None);}
    // The name selects an entry in the checked immutable descriptor. Neither
    // FunctionSig nor a spelling-derived ID supplies the registration owner.
    if args.len()>2 {return Err("E_CALL_ARGUMENT_COUNT: 결과표 인자가 너무 많습니다".into());}
    let mut roles=Vec::with_capacity(args.len());
    for arg in args {
        let role=match arg.resolved_pin.as_deref() {
            Some("열들")=>R::Columns,
            Some("시간")|None=>R::Time, // preserve the existing sole positional time
            Some(name)=>return Err(format!("E_CALL_PIN_UNKNOWN: 결과표에 `{name}` 받는자리가 없습니다")),
        };
        if roles.contains(&role) {return Err("E_CALL_PIN_DUPLICATE: 결과표의 같은 받는자리가 겹칩니다".into());}
        roles.push(role);
    }
    let slots=registration.argument_slots(&roles)?;
    let selection=slots[1].map(|index|table_selection_candidate(source,&args[index].expr)
        .and_then(|candidate|candidate.into_typed(registration))).transpose()?;
    Ok(Some(ResolvedResultTableCall {registration:registration.clone(),
        source:format!("sha256:{}",crate::runtime_surface::sha256_hex(program.origin.source.as_bytes())),
        file:program.origin.file_path.clone(),call:call.id,span:(call.span.start,call.span.end),
        time_argument:slots[0],selection}))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumericKind { Integer, Approximate, Rational, BigInteger, Factor, Binary64 }

// F4: call-only constraint scratch must not occupy every recursive infix frame.
// Break preserves the original successful early return before literal/shape post-recording.
#[inline(never)]
fn projection_call_frame<F>(arm: F) -> Result<std::ops::ControlFlow<Shape, Shape>, String>
where
    F: FnOnce() -> Result<std::ops::ControlFlow<Shape, Shape>, String>,
{
    arm()
}

impl NumericKind {
    fn bit(self) -> u8 { 1 << self as u8 }

    fn all() -> [Self; 6] { [Self::Integer, Self::Approximate, Self::Rational, Self::BigInteger, Self::Factor, Self::Binary64] }
    pub(crate) fn from_type(kind: &TypeRef) -> Option<Self> {
        let TypeRef::Named(name) = kind else { return None; };
        Some(match ddonirang_lang::stdlib::canonicalize_type_alias(name) {
            "바른수" => Self::Integer, "셈수" => Self::Approximate, "8셈수" => Self::Binary64,
            "나눔수" => Self::Rational, "큰바른수" => Self::BigInteger, "곱수" => Self::Factor,
            // A coarse 수 label is deliberately not a canonical 셈수 supplier.
            _ => return None,
        })
    }
    pub(crate) fn type_ref(self) -> TypeRef {
        TypeRef::Named(match self {
            Self::Integer => "바른수", Self::Approximate => "셈수", Self::Binary64 => "8셈수",
            Self::Rational => "나눔수", Self::BigInteger => "큰바른수", Self::Factor => "곱수",
        }.into())
    }
}

#[derive(Clone, Copy, Debug)]
enum ScalarResultRule { Atan2, FixedAbsolute, OrderedSelection, CollectionTotal { exact: bool }, ExactMean }

#[derive(Clone, Debug)]
enum Shape {
    // Output-only source projection. No public TypeRef or assignability rule
    // is issued from this leaf; only an admitted local-atom source enables it.
    RegisteredAtom,
    // Private projection of the admitted input-event producer, not a public
    // record type, saved tag, or inference from a runtime Pack's field names.
    InputEvent,
    // Compilation-local facts from actual formula/relation constructors and
    // the resolved solver call. These are not public numeric type identities.
    MathFormula,
    EquationRelation,
    EquationSolution,
    EquationAnswer,
    EquationInputs,
    FormulaInjection(Arc<BTreeMap<String, Shape>>),
    T24PairResult(Arc<BTreeMap<String, TypeRef>>),
    T24PairRecord(Arc<BTreeMap<String, TypeRef>>),
    FormulaResult(Variable),
    Numeric(Variable),
    Unit(ddonirang_core::UnitDim),
    ExactUnit(ddonirang_core::UnitDim),
    Binary64Unit(ddonirang_core::UnitDim),
    // Aliases share immutable source structure. Copying a binding must not
    // recursively duplicate every nested candidate before execution starts.
    Tuple(Arc<[Shape]>),
    Collection(Arc<[Shape]>),
    CollectionSlice(Arc<[Shape]>),
    SelectionCandidates(Arc<[Shape]>),
    // Resolve after the input's element type has settled. A result consumer
    // must not select the registered PURE target or supply its input type.
    Vc17Transform { input: Arc<Shape>, target: String },
    OptionalCollectionElement(Arc<Shape>),
    Declared(TypeRef),
    ConditionalScalar {site:NodeId,rule:ScalarResultRule,args:Vec<Shape>},
    Bag(BagVariable),
    BagDraw(BagVariable),
    BagElement(BagVariable),
    BagPreview(BagVariable),
    // Binding-local source flow stays live across branches, loops and cached
    // reads. A collection's first initializer is not its complete supplier.
    CollectionFlow(BagVariable),
    // A range's homogeneous source element, distinct from a random bag draw.
    // Its actual source variables remain in the compile-wide constraint graph.
    CollectionRangeElement(BagVariable),
    DeferredSelection { target: Arc<Shape>, index: Option<usize> },
    BagOperation(usize),
    Unknown(NodeId),
}

#[derive(Clone,Copy,Debug)]
struct BagVariable(usize);
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
enum StaticNumericProjection { Position(usize,usize), CollectionElement(usize), Operation(usize) }
#[derive(Debug)]
struct BagNode {parent:usize,rank:u8,seeds:Vec<Shape>,unknown:bool,collection_signature:bool,source_collection:bool}
#[derive(Default,Debug)]
struct BagConstraints {nodes:Vec<BagNode>,operations:Vec<BagOperation>,comparisons:Vec<BagOperation>,static_numeric:BTreeMap<StaticNumericProjection,Variable>}
#[derive(Clone,Debug)]
struct BagOperation {left:Shape,right:Shape,op:String,site:NodeId,literals:[bool;2]}
impl BagConstraints {
    // F5-GA[BAG-ID]: private IDs come from this append-only graph; joins link distinct roots, and rank is bounded by log2(nodes.len()).
    fn variable(&mut self,seed:Option<Shape>)->BagVariable {
        let id=self.nodes.len();self.nodes.push(BagNode{parent:id,rank:0,seeds:seed.into_iter().collect(),unknown:false,collection_signature:false,source_collection:false});BagVariable(id)
    }
    fn root(&self,id:BagVariable)->usize {let mut root=id.0;while self.nodes[root].parent!=root {root=self.nodes[root].parent;}root}
    fn join(&mut self,a:BagVariable,b:BagVariable) {
        let (mut a,mut b)=(self.root(a),self.root(b));if a==b {return;}
        if self.nodes[a].rank<self.nodes[b].rank {std::mem::swap(&mut a,&mut b);}
        self.nodes[b].parent=a;
        if self.nodes[a].rank==self.nodes[b].rank {self.nodes[a].rank+=1;}
        let seeds=std::mem::take(&mut self.nodes[b].seeds);self.nodes[a].seeds.extend(seeds);
        self.nodes[a].unknown|=self.nodes[b].unknown;
        self.nodes[a].collection_signature|=self.nodes[b].collection_signature;
        self.nodes[a].source_collection&=self.nodes[b].source_collection;
    }
    fn reject(&mut self,id:BagVariable) {let root=self.root(id);self.nodes[root].unknown=true;}
}

type Scope = BTreeMap<String, (BindingOwner, Shape)>;

pub(crate) struct ResolvedSourceBuiltinRoles {
    pub(crate) arg_for_role:BTreeMap<&'static str,usize>,
    pub(crate) canonical_order:Vec<usize>,
    pub(crate) appended_value_role:Option<&'static str>,
}

/// Shared source admission and execution binding for the registered builtin roles.
/// This is the actual role producer, not a numeric consumer's ordinal guess.
pub(crate) fn resolve_source_builtin_roles(program:&CanonProgram,call_node:NodeId,func:&str,args:&[ddonirang_lang::ArgBinding],shadowed:bool)->Result<Option<ResolvedSourceBuiltinRoles>,String> {
    let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
    if !shadowed && program.source_epoch == ddonirang_lang::SourceEpoch::V25
        && !program.items.iter().any(|TopLevelItem::SeedDef(seed)|seed.callable_surface_names().iter().any(|name|name==func || name==canonical))
    {
        if let Some(order) = ddonirang_lang::stdlib::fixed_named_builtin_order(canonical, args).map_err(|error|error.message)? {
            let pins = ddonirang_lang::stdlib::fixed_named_builtin_pins(canonical, args).expect("checked pin order");
            return Ok(Some(ResolvedSourceBuiltinRoles { arg_for_role:pins.iter().copied().zip(order.iter().copied()).collect(), canonical_order:order, appended_value_role:None }));
        }
    }
    let assertion = canonical == ddonirang_lang::stdlib::builtin_registry::살피기
        && program.source_epoch == ddonirang_lang::SourceEpoch::V25;
    if shadowed || (!assertion && !matches!(canonical,"추가"|"토막내기"|"묶음값"|"표준장면.선분"|"표준장면.원"|"표준장면.다각형"|"표준장면.글"|"표준장면.평면"|"표준장면.그림"|"표준장면.면"|"표준장면.카메라"|"표준장면.입체"))
        || program.items.iter().any(|TopLevelItem::SeedDef(seed)|seed.callable_surface_names().iter().any(|name|name==func || name==canonical))
        || !crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {return Ok(None);}
    let signature=ddonirang_lang::stdlib::minimal_stdlib_sigs().into_iter().find(|signature|signature.name==canonical)
        .ok_or_else(||format!("E_CALL_SIGNATURE_REQUIRED: {canonical}의 기존 서명이 없습니다"))?;
    let typed_owner=program.origin.vc17_named_calls.get(&call_node).copied();
    let params=if let Some(definition)=typed_owner {
        let export=ddonirang_lang::stdlib::vc17::EXPORTS.iter().find(|row|row.definition==definition)
            .ok_or_else(||"E_VC17_ADMISSION: actual definition is not registered".to_string())?;
        if export.surface!=canonical {return Err("E_VC17_ADMISSION: source callable owner differs".into());}
        export.pins.iter().map(|pin|pin.name).collect::<Vec<_>>()
    }else{signature.params.to_vec()};
    if assertion && args.iter().any(|arg| arg.resolved_pin.is_some())
        && args.iter().any(|arg| arg.resolved_pin.is_none())
    {
        return Err(format!("E_CALL_PIN_MIXED: {canonical}에서 이름 있는 받는자리와 위치 인자를 섞을 수 없습니다"));
    }
    let appended_value_role=(canonical=="추가").then_some(if typed_owner==Some(ddonirang_lang::stdlib::vc17::Definition::Chuga){"값"}else{"요소"});
    let mut slots=vec![None;params.len()];
    for (input,arg) in args.iter().enumerate() {
        let slot=if let Some(role)=arg.resolved_pin.as_deref() {
            // Existing parser normalization emits 처음 for the accepted 시작
            // source role (also preserved by lang's fixed-pin regression).
            // This does not add a source alias or rename the VC17 START pin.
            let role=if canonical=="토막내기" && role=="처음" {"시작"}else{role};
            params.iter().position(|name|*name==role).ok_or_else(||format!("E_CALL_PIN_UNKNOWN: {canonical}의 `{role}` 받는자리가 없습니다"))?
        }else{slots.iter().position(Option::is_none).ok_or_else(||format!("E_CALL_ARGUMENT_COUNT: {canonical}의 인자가 너무 많습니다"))?};
        if slots[slot].replace(input).is_some() {return Err(format!("E_CALL_PIN_DUPLICATE: {canonical}의 {} 받는자리가 겹칩니다",params[slot]));}
    }
    if let Some(missing)=slots.iter().position(Option::is_none) {
        if canonical=="표준장면.그림" && params[missing]=="그림쓸감" {
            return Err("E_CALL_REQUIRED_PIN_MISSING: 표준장면.그림에는 그림쓸감= 받는자리가 필요합니다".into());
        }
        return Err(format!("E_CALL_REQUIRED_PIN_MISSING: {canonical}의 받는자리가 부족합니다"));
    }
    // F5-GA[ROLE-SLOTS]: both position searches are within params.len(); the preceding missing-slot guard excludes None before unwrap.
    let canonical_order=slots.into_iter().map(Option::unwrap).collect::<Vec<_>>();
    Ok(Some(ResolvedSourceBuiltinRoles{arg_for_role:params.iter().copied().zip(canonical_order.iter().copied()).collect(),canonical_order,appended_value_role}))
}

fn admitted_collection_signature_kind(kind:&TypeRef)->bool {
    let mut pending=vec![kind];
    while let Some(kind)=pending.pop() {match kind {
        TypeRef::Named(name) if matches!(name.as_str(),"글"|"바른수"|"셈수"|"참거짓")=>{},
        TypeRef::Applied{name,args} if matches!(name.as_str(),"차림"|"있없") && args.len()==1=>pending.push(&args[0]),
        _=>return false,
    }}
    true
}

fn source_collection_owner(shape:&Shape)->bool {
    matches!(shape,Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::CollectionFlow(_)|Shape::BagPreview(_))
        || matches!(shape,Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1)
}

/// The existing sealed numeric constructor and its signature own the result.
/// A runtime Pack, spelling alone or an ordinary source declaration cannot.
pub(crate) fn sealed_numeric_constructor_result(spelling:&str)->Option<TypeRef> {
    let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(spelling);
    if !matches!(canonical,"큰바른수"|"나눔수"|"곱수")
        || !crate::work_cost::builtin_work_cost_rule(canonical).ok()?.is_some() {return None;}
    let mut result=None;
    for sig in ddonirang_lang::stdlib::minimal_stdlib_sigs() {
        if ddonirang_lang::stdlib::canonicalize_stdlib_alias(sig.name)!=canonical {continue;}
        let kind=TypeRef::Named(ddonirang_lang::stdlib::canonicalize_type_alias(sig.ret).into());
        NumericKind::from_type(&kind)?;
        if result.as_ref().is_some_and(|previous|previous!=&kind) {return None;}
        result=Some(kind);
    }
    result
}

pub(crate) fn numeric_operation_result_type(left:&TypeRef,right:&TypeRef,op:&str)->Option<TypeRef> {
    let (left,right)=(NumericKind::from_type(left)?,NumericKind::from_type(right)?);
    // This projection also serves the legacy exact-number bridge. Do not
    // apply V25's new default division owner to legacy Fixed64 arithmetic.
    if ![left,right].iter().any(|kind|matches!(kind,NumericKind::Rational|NumericKind::BigInteger|NumericKind::Factor)) {return None;}
    numeric_signature_result(left,right,op)
}
fn numeric_signature_result(left:NumericKind,right:NumericKind,op:&str)->Option<TypeRef> {
    let mut graph=NumericConstraints::default();
    let a=graph.variable(DefaultPreference::Integer);let b=graph.variable(DefaultPreference::Integer);
    graph.require(a,left,0).ok()?;graph.require(b,right,0).ok()?;
    let result=graph.operation(a,b,op,0);graph.finish().ok()?;
    (graph.components[graph.root(result)].allowed.count_ones()==1).then(||graph.resolved(result).type_ref())
}

fn numeric_comparison_conflict(left:&TypeRef,right:&TypeRef)->Option<(NumericKind,NumericKind)> {
    let mut pairs=vec![(left,right)];
    while let Some((left,right))=pairs.pop() {
        if let Some((a,b))=NumericKind::from_type(left).zip(NumericKind::from_type(right)) {
            if a!=b {return Some((a,b));}
        }else if let (TypeRef::Applied{name:a,args:left},TypeRef::Applied{name:b,args:right})=(left,right) {
            if a==b && left.len()==right.len() {pairs.extend(left.iter().zip(right));}
        }
    }
    None
}

fn precollectable_initializer(root:&Expr,scope:&Scope,callables:&BTreeMap<String,Vec<&SeedDef>>)->bool {
    let mut pending=vec![root];
    while let Some(expr)=pending.pop() {match &expr.kind {
        ExprKind::Literal(_)=>{},
        ExprKind::Var(name) if scope.contains_key(name) || matches!(name.as_str(),"참"|"거짓"|"없음")=>{},
        ExprKind::TupleConstructor{elements}|ExprKind::CollectionConstructor{elements}=>pending.extend(elements),
        ExprKind::Pack{fields}=>pending.extend(fields.iter().map(|(_,value)|value)),
        ExprKind::Infix{left,right,..}=>{pending.push(left);pending.push(right);},
        ExprKind::Suffix{value,at:ddonirang_lang::AtSuffix::Unit(_)}=>pending.push(value),
        ExprKind::SelectionPlace{target,index}=>{pending.push(target);pending.push(index);},
        ExprKind::Call{func,args} if func=="표준.범위"=>pending.extend(args.iter().map(|arg|&arg.expr)),
        ExprKind::Call{func,args} if !scope.contains_key(func)
            && crate::work_cost::builtin_work_cost_rule(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)).is_ok_and(|rule|rule.is_none())
            && callables.get(func).is_some_and(|seeds|seeds.len()==1 && seeds[0].seed_kind==ddonirang_lang::SeedKind::Semssi)
            =>pending.extend(args.iter().map(|arg|&arg.expr)),
        ExprKind::MultiAxisSelection(selection)=>{
            pending.push(&selection.target);
            for selector in &selection.selectors {if let ddonirang_lang::TensorAxisSelector::Index(index)=selector {pending.push(index);}}
        }
        _=>return false,
    }}
    true
}

fn has_concrete_numeric_element_owner(mut kind: &TypeRef) -> bool {
    loop {
        if NumericKind::from_type(kind).is_some() { return true; }
        match kind {
            TypeRef::Applied { name, args }
                if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "차림" && args.len() == 1 => kind = &args[0],
            _ => return false,
        }
    }
}

pub(crate) fn literal_arithmetic_tree(expression: &Expr) -> bool {
    let mut pending = vec![expression];
    while let Some(expression) = pending.pop() {
        if let Some(operand) = expression.source_negated_operand() { pending.push(operand); continue; }
        match &expression.kind {
            ExprKind::Literal(_) if expression.numeric_literal_source.is_some() => {},
            ExprKind::Infix { left, op, right } if matches!(op.as_str(), "+" | "-" | "*" | "/") => {
                pending.push(right); pending.push(left);
            }
            _ => return false,
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct T24CallPlan {
    pub(crate) dimensions: Vec<ddonirang_core::UnitDim>,
    pub(crate) result: TypeRef,
    pub(crate) pair_fields: Option<BTreeMap<String, TypeRef>>,
}

/// Checked source owner for an actual write to a callable result.
#[derive(Clone, Debug)]
pub(crate) struct StorageResultWrite {
    pub(crate) definition: NodeId,
    pub(crate) value: NodeId,
    pub(crate) variable: bool,
    pub(crate) conditional: bool,
}

/// A producer owns this plan for exactly one admitted compilation. Neither
/// NodeIds nor the private BindingOwner may escape into saved TypeIdentity.
#[derive(Default, Debug)]
pub(crate) struct NumericConstraintPlan {
    pub(crate) integer_widenings: BTreeSet<NodeId>,
    // Read-only table candidate sidecar from existing solved Unit shapes.
    // Does not create a public TypeRef or change any numeric constraints.
    table_unit_dimensions: BTreeMap<NodeId, ddonirang_core::UnitDim>,
    // Compilation-local result owners for the actual piecewise declarations.
    // These node keys select facts in this plan; they are not saved identities.
    pub(crate) piecewise_results: BTreeMap<NodeId, TypeRef>,
    pub(crate) exact_formula_calls: BTreeMap<NodeId, BTreeSet<String>>,
    pub(crate) t24_calls: BTreeMap<NodeId, T24CallPlan>,
    pub(crate) generic_calls: BTreeMap<NodeId, SeedDef>,
    pub(crate) source_calls:BTreeMap<NodeId,crate::function_call_graph::SourceCall>,
    pub(crate) result_writes: BTreeMap<NodeId, StorageResultWrite>,
    pub(crate) source_capture_bindings:BTreeMap<NodeId,crate::function_call_graph::SourceCaptureBinding>,
    pub(crate) root_capture_writes:BTreeMap<NodeId,NodeId>,
    pub(crate) source_capture_reads:BTreeMap<NodeId,Option<(NodeId,NodeId)>>,
    pub(crate) source_call_rejections:BTreeMap<NodeId,String>,
    pub(crate) function_roots:BTreeMap<NodeId,crate::function_call_graph::FunctionRoot>,
    pub(crate) named_function_roots:BTreeMap<NodeId,SeedDef>,
    pub(crate) function_graphs:crate::function_call_graph::FunctionGraphs,
    pub(crate) subject_reference_targets:BTreeMap<NodeId,NodeId>,
    pub(crate) subject_filters: BTreeMap<NodeId, (NodeId, NodeId)>,
    pub(crate) state_machine_bindings: BTreeMap<NodeId, Vec<crate::state_machine_binding::BoundTransition>>,
    pub(crate) pack_field_types: BTreeMap<NodeId, BTreeMap<String, TypeRef>>,
    pub(crate) expressions: BTreeMap<NodeId, TypeRef>,
    pub(crate) literals: BTreeMap<NodeId, NumericKind>,
    pub(crate) bindings: BTreeMap<BindingOwner, TypeRef>,
    pub(crate) foreach_item_types: BTreeMap<NodeId, TypeRef>,
    pub(crate) foreach_previous_types: BTreeMap<NodeId, TypeRef>,
    pub(crate) branch_previous_types: BTreeMap<(NodeId, String), TypeRef>,
    pub(crate) lambda_capture_types: BTreeMap<NodeId, BTreeMap<String, RecordFieldType>>,
    pub(crate) lambda_capture_bindings: BTreeMap<NodeId, BTreeMap<String, BindingOwner>>,
    pub(crate) lambda_source_types: BTreeMap<NodeId, RecordFieldType>,
    pub(crate) position_types: BTreeMap<NodeId, RecordFieldType>,
    // Original list/tuple child positions used only to validate retained value proofs.
    pub(crate) sequence_sources: BTreeMap<NodeId, (bool, Vec<(NodeId, bool)>)>,
    pub(crate) field_sources: BTreeMap<NodeId, StorageFieldSources>,
    pub(crate) storage_reads: BTreeMap<NodeId, StorageReadSource>,
    pub(crate) map_sources: BTreeMap<NodeId, StorageMapSource>,
    pub(crate) function_map_sources: BTreeMap<NodeId, TypeRef>,
    pub(crate) block_result_sources: BTreeMap<NodeId, (NodeId, bool)>,
    pub(crate) storage_writes: BTreeMap<NodeId, StorageWriteSource>,
    pub(crate) implicit_world_hook_bindings: BTreeSet<NodeId>,
    pub(crate) equation_results: BTreeSet<NodeId>,
}

#[derive(Debug)]
pub(crate) enum StorageFieldCarrier {
    Sum { owner: String, branch: String },
    Record { owner: String },
    Pack,
}

#[derive(Debug)]
pub(crate) struct StorageFieldSources {
    pub(crate) carrier: StorageFieldCarrier,
    pub(crate) fields: BTreeMap<String, (NodeId, bool)>,
}

#[derive(Debug)]
pub(crate) struct StorageMapSource {
    pub(crate) update: bool,
    pub(crate) pairs: Vec<StorageMapPair>,
}

#[derive(Debug)]
pub(crate) struct StorageMapPair {
    pub(crate) key: (NodeId, bool),
    pub(crate) value: (NodeId, bool),
    pub(crate) canonical: Option<String>,
}

#[derive(Debug)]
pub(crate) enum StorageReadSelector {
    Field(String),
    Index(Option<usize>, Option<String>),
    MapLookup { canonical: Option<String>, target_slot: usize, key_slot: usize },
    Range(Option<(usize, usize)>),
}

#[derive(Debug)]
pub(crate) struct StorageWriteSource {
    pub(crate) selectors: Vec<StorageReadSelector>,
    pub(crate) value: NodeId,
    pub(crate) variable: bool,
}

#[derive(Debug)]
pub(crate) struct StorageReadSource {
    pub(crate) target: NodeId,
    pub(crate) variable: bool,
    pub(crate) selector: StorageReadSelector,
}

fn vc17_data_type(kind: &ddonirang_lang::stdlib::vc17_callable_ref::ConcreteType) -> Option<TypeRef> {
    use ddonirang_lang::stdlib::vc17_callable_ref::ConcreteType as T;
    let applied = |name: &str, inner: &T| Some(TypeRef::Applied {
        name: name.into(),
        args: vec![vc17_data_type(inner)?],
    });
    match kind {
        T::Text => Some(TypeRef::Named("글".into())),
        T::Natural => Some(TypeRef::Named("바른수".into())),
        T::Number => Some(TypeRef::Named("셈수".into())),
        T::Bool => Some(TypeRef::Named("참거짓".into())),
        T::List(inner) => applied("차림", inner),
        T::Optional(inner) => applied("있없", inner),
        T::Callable(_, _) => None,
    }
}

struct Projection<'a> {
    integer_widenings: BTreeSet<NodeId>,
    function_failures:Option<&'a std::cell::RefCell<BTreeMap<String,crate::preprocess::ExecutionDiagnostic>>>,
    equation_result_calls: BTreeSet<NodeId>,
    subject_filters: BTreeMap<NodeId, (NodeId, NodeId)>,
    state_machine_bindings: BTreeMap<NodeId, Vec<crate::state_machine_binding::BoundTransition>>,
    formula_calls: BTreeMap<NodeId, (Variable, BTreeSet<String>)>,
    formula_flow: Vec<Shape>,
    generic_calls: BTreeMap<NodeId, SeedDef>,
    source_calls:BTreeMap<NodeId,crate::function_call_graph::SourceCall>,
    result_writes: BTreeMap<NodeId, StorageResultWrite>,
    root_capture_writes:BTreeMap<NodeId,NodeId>,
    source_capture_reads:BTreeMap<NodeId,Option<(NodeId,NodeId)>>,
    source_call_rejections:BTreeMap<NodeId,String>,
    function_roots:BTreeMap<NodeId,crate::function_call_graph::FunctionRoot>,
    named_function_roots:BTreeMap<NodeId,SeedDef>,
    program: &'a CanonProgram,
    output_atoms:Option<&'a crate::authored_project::registration::ResolvedRegisteredAtomResultTypeV1>,
    graph: NumericConstraints,
    bags:BagConstraints,
    shapes: BTreeMap<NodeId, Shape>,
    sequence_sources: BTreeMap<NodeId, (bool, Vec<(NodeId, bool)>)>,
    field_sources: BTreeMap<NodeId, StorageFieldSources>,
    storage_reads: BTreeMap<NodeId, StorageReadSource>,
    map_sources: BTreeMap<NodeId, StorageMapSource>,
    function_map_sources: BTreeMap<NodeId, TypeRef>,
    block_result_sources: BTreeMap<NodeId, (NodeId, bool)>,
    storage_writes: BTreeMap<NodeId, StorageWriteSource>,
    literal_sites: BTreeMap<NodeId, Variable>,
    exact_integer_literals:BTreeMap<NodeId,bool>,
    bindings: BTreeMap<BindingOwner, Shape>,
    foreach_sources: BTreeMap<NodeId, Vec<(Shape, Option<(BindingOwner, Shape)>)>>,
    branch_previous_sources: BTreeMap<(NodeId, String), Vec<Option<(BindingOwner, Shape)>>>,
    lambda_capture_sources: BTreeMap<(NodeId, String), Vec<Option<(BindingOwner, Shape)>>>,
    callables: BTreeMap<String, Vec<&'a SeedDef>>,
    literal_trees: BTreeSet<NodeId>,
    records: ddonirang_lang::runtime::RecordSchemas,
    payload_fields:BTreeMap<String,Option<BTreeMap<String,TypeRef>>>,
    nominal_fields:BTreeMap<String,BTreeMap<String,TypeRef>>,
    selected_nominal_field_sites: BTreeSet<NodeId>,
    selected_nominal_field_bindings: BTreeSet<BindingOwner>,
    sums:BTreeMap<String,Vec<ddonirang_lang::SumBranchDecl>>,
    builtin_results: BTreeMap<String, Vec<TypeRef>>,
    callable_globals: Scope,
    analyzed_callables: BTreeSet<NodeId>,
    active_callables: BTreeSet<NodeId>,
    active_result_owners: BTreeSet<NodeId>,
    callable_returns: BTreeMap<NodeId, Shape>,
    source_sites:BTreeMap<NodeId,ddonirang_lang::Span>,
    lexical_locals:BTreeSet<BindingOwner>,
    pattern_binding_types:BTreeMap<BindingOwner,TypeRef>,
    inferred_absences:BTreeSet<BindingOwner>,
    issued_numeric_variables:BTreeSet<usize>,
    consumed_conditionals:Vec<(NodeId,Shape,Variable)>,
    exact_unit_collection_proofs: Vec<(NodeId, Shape, ddonirang_core::UnitDim)>,
    t24_calls: BTreeMap<NodeId, T24CallPlan>,
    t24_proofs: Vec<(NodeId, Shape, ddonirang_core::UnitDim)>,
    selection_equalities:Vec<(NodeId,Shape,Shape)>,
    scene_proofs:Vec<(NodeId,Shape,bool,bool)>,
    root_world_hook:bool,
    implicit_world_hook_bindings: BTreeSet<NodeId>,
}

impl NumericConstraintPlan {
    pub(crate) fn compile(program: &CanonProgram, world_decls: &HashSet<String>) -> Result<Self, String> {
        Self::compile_with_host(program,world_decls,None)
    }

    pub(crate) fn compile_with_host(program:&CanonProgram,world_decls:&HashSet<String>,host:Option<&crate::runtime_surface::BogaeHostNumericSupply>)->Result<Self,String> {
        Self::compile_projection(program,world_decls,host,None,None)
    }
    pub(crate) fn compile_output_with_atoms(program:&CanonProgram,world_decls:&HashSet<String>,host:Option<&crate::runtime_surface::BogaeHostNumericSupply>,
        atoms:&crate::authored_project::registration::ResolvedRegisteredAtomResultTypeV1)->Result<Self,String>{
        if !atoms.matches_program(program){return Err("E_UNSUPPORTED_RESULT_EVIDENCE: 원자 출력 원문 증거가 다릅니다".into());}
        Self::compile_projection(program,world_decls,host,Some(atoms),None)
    }
    /// Preserve the exact failed expected-function check, not a second source
    /// analysis or a location reconstructed from its human-readable message.
    pub(crate) fn compile_with_host_diagnostic(program:&CanonProgram,world_decls:&HashSet<String>,host:Option<&crate::runtime_surface::BogaeHostNumericSupply>,
        diagnostic:&mut Option<crate::preprocess::ExecutionDiagnostic>)->Result<Self,String>{
        *diagnostic=None;
        let failures=std::cell::RefCell::new(BTreeMap::new());
        let result=Self::compile_projection(program,world_decls,host,None,Some(&failures));
        // Failed speculative contexts cannot become the final diagnosis. Only
        // the actual returned failure from this attempt can consume its site.
        if let Err(message)=&result{*diagnostic=failures.borrow_mut().remove(message);}
        result
    }
    fn compile_projection<'a>(program:&'a CanonProgram,world_decls:&HashSet<String>,host:Option<&crate::runtime_surface::BogaeHostNumericSupply>,
        output_atoms:Option<&'a crate::authored_project::registration::ResolvedRegisteredAtomResultTypeV1>,
        function_failures:Option<&'a std::cell::RefCell<BTreeMap<String,crate::preprocess::ExecutionDiagnostic>>>)->Result<Self,String>{
        let mut projection = Projection {
            equation_result_calls:BTreeSet::new(),
            subject_filters: BTreeMap::new(),
            state_machine_bindings: BTreeMap::new(),
            formula_calls: BTreeMap::new(), formula_flow:Vec::new(), generic_calls: BTreeMap::new(),source_calls:BTreeMap::new(),result_writes:BTreeMap::new(),root_capture_writes:BTreeMap::new(),source_capture_reads:BTreeMap::new(),source_call_rejections:BTreeMap::new(),function_roots:BTreeMap::new(),named_function_roots:BTreeMap::new(),
            program, output_atoms, function_failures, graph: NumericConstraints::default(), bags:BagConstraints::default(), shapes: BTreeMap::new(), sequence_sources: BTreeMap::new(), field_sources: BTreeMap::new(), storage_reads: BTreeMap::new(), map_sources: BTreeMap::new(), function_map_sources: BTreeMap::new(), block_result_sources: BTreeMap::new(), storage_writes: BTreeMap::new(),
            literal_sites: BTreeMap::new(), exact_integer_literals:BTreeMap::new(), bindings: BTreeMap::new(), foreach_sources: BTreeMap::new(), branch_previous_sources: BTreeMap::new(), lambda_capture_sources: BTreeMap::new(), callables: BTreeMap::new(),
            literal_trees: BTreeSet::new(), records: BTreeMap::new(), payload_fields:BTreeMap::new(),nominal_fields:BTreeMap::new(),
            selected_nominal_field_sites: BTreeSet::new(), selected_nominal_field_bindings: BTreeSet::new(),
            sums:program.root_stmts.iter().filter_map(|stmt|match stmt {
                Stmt::SumDefinition{name,branches,..}=>Some((name.clone(),branches.clone())),_=>None,
            }).collect(),builtin_results:BTreeMap::new(),
            callable_globals:Scope::new(),analyzed_callables:BTreeSet::new(),active_callables:BTreeSet::new(),active_result_owners:BTreeSet::new(),callable_returns:BTreeMap::new(),
            source_sites:BTreeMap::new(),
            lexical_locals:BTreeSet::new(),pattern_binding_types:BTreeMap::new(),inferred_absences:BTreeSet::new(),issued_numeric_variables:BTreeSet::new(),integer_widenings:BTreeSet::new(),
            consumed_conditionals:Vec::new(),exact_unit_collection_proofs:Vec::new(),t24_calls:BTreeMap::new(),t24_proofs:Vec::new(),selection_equalities:Vec::new(),scene_proofs:Vec::new(),root_world_hook:false,implicit_world_hook_bindings:BTreeSet::new(),
        };
        for signature in ddonirang_lang::stdlib::minimal_stdlib_sigs() {
            let name=ddonirang_lang::stdlib::canonicalize_stdlib_alias(signature.name);
            let result=ddonirang_lang::stdlib::canonicalize_type_alias(signature.ret);
            let numeric=NumericKind::from_type(&TypeRef::Named(result.into())).is_some();
            if numeric || matches!(result,ddonirang_lang::stdlib::source_snapshot::SNAPSHOT_TYPE|ddonirang_lang::stdlib::source_snapshot::RANGE_TYPE|"바이트열"|"글"|"참거짓"|"없음"|"보기값"|"장면값"|"장면요소값"|"보개짜임값"|"으뜸보개관계값"|"겹보개관계값"|"곁보개관계값"|"돋보개관계값"|"보개시간값") {
                let rows=projection.builtin_results.entry(name.into()).or_default();
                let result=TypeRef::Named(result.into());
                if !rows.contains(&result) {rows.push(result);}
            }
        }
        for TopLevelItem::SeedDef(seed) in &program.items {
            for name in seed.callable_surface_names() { projection.callables.entry(name).or_default().push(seed); }
            if !seed.type_params.is_empty() { generic_application::validate_body(seed)?; }
            if seed.seed_kind == ddonirang_lang::SeedKind::Product {
                projection.records.insert(seed.canonical_name.clone(), seed.params.iter().map(|pin| (pin.pin_name.clone(), pin.type_ref.clone())).collect());
            }
            if matches!(seed.seed_kind,ddonirang_lang::SeedKind::Schema(_)){
                projection.nominal_fields.insert(seed.canonical_name.clone(),seed.params.iter().map(|pin|(pin.pin_name.clone(),pin.type_ref.clone())).collect());
            }
            if matches!(&seed.seed_kind,ddonirang_lang::SeedKind::Named(kind) if kind=="알림씨") {
                let fields=seed.params.iter().map(|pin|(pin.pin_name.clone(),pin.type_ref.clone())).collect();
                projection.payload_fields.entry(seed.canonical_name.clone()).and_modify(|value|*value=None).or_insert(Some(fields));
            }
        }
        // The existing source admission supplies these names from authored
        // top-level 채비, not from runtime resources or a caller's locals.
        let mut globals = Scope::new();
        for TopLevelItem::SeedDef(seed) in &program.items {
            if let Some(body) = &seed.body {
                for statement in &body.stmts {
                    if let Stmt::DeclBlock {items,..}=statement {
                        for item in items.iter().filter(|item|world_decls.contains(&item.name)) {
                            projection.declaration_item(program.id,&mut globals,item)?;
                        }
                    }
                    if let Stmt::Definition {name,..}=statement {
                        if world_decls.contains(name) { projection.statements(program.id,&mut globals,std::slice::from_ref(statement),None)?; }
                    }
                }
            }
        }
        // Collect literal initializer owners before world-writing entry bodies
        // and authored observation expressions. This is constraint collection,
        // not an execution-order change or a second evaluation of initializers.
        for statement in &program.root_stmts {
            projection.callable_globals.extend(globals.clone());
            if let Stmt::DeclBlock{items,..}=statement {
                for item in items {projection.declaration_item(program.id,&mut globals,item)?;}
                continue;
            }
            let value=match statement {
                Stmt::Definition{value,..}=>Some(value),
                Stmt::Mutate{target,value,..} if matches!(target.kind,ExprKind::Var(_))=>Some(value),
                _=>None,
            };
            if value.is_some_and(|value|precollectable_initializer(value,&globals,&projection.callables)) {
                projection.statements(program.id,&mut globals,std::slice::from_ref(statement),None)?;
            }
        }
        projection.callable_globals.extend(globals.clone());
        // Root lifecycle hooks own world writes too. Collect their source
        // owners before root observation definitions, without running them.
        if host.is_some() && !globals.contains_key("프레임수") {
            let shape=projection.declared(&NumericKind::Integer.type_ref(),program.id)?;
            let owner=BindingOwner{scope:program.id,declaration:program.id};
            globals.insert("프레임수".into(),(owner,shape.clone()));
            projection.callable_globals.insert("프레임수".into(),(owner,shape));
        }
        for start in [true,false] {
            if start {
                let derived=crate::ddn_runtime::persistent_dependencies::DerivedPlan::compile(program)?;
                for binding in &derived.bindings {
                    let statement=program.root_stmts.iter().find(|statement|matches!(statement,Stmt::DerivedBinding{id,..} if *id==binding.id))
                        .ok_or("E_DERIVED_SOURCE_OWNER: 파생 선언의 원문 소유자가 없습니다")?;
                    projection.statements(program.id,&mut globals,std::slice::from_ref(statement),None)?;
                }
                projection.callable_globals.extend(globals.clone());
            }
            for statement in &program.root_stmts {
                if matches!(statement,Stmt::Hook{kind,..} if (*kind==ddonirang_lang::HookKind::Start)==start) {
                    projection.statements(program.id,&mut globals,std::slice::from_ref(statement),None)?;
                }
            }
        }
        globals.extend(projection.callable_globals.clone());
        // Parameterless 움직씨 can initialize an implicit world slot which
        // another named 움직씨 reads. Collect literal-only writes across all
        // such declarations before analyzing bodies: source declaration order
        // must not decide whether that slot has a static numeric owner.
        // Local definitions/declared locals and result places are excluded.
        let no_scope=Scope::new();let no_calls=BTreeMap::new();
        for TopLevelItem::SeedDef(seed) in &program.items {
            if seed.seed_kind!=ddonirang_lang::SeedKind::Umjikssi || !seed.params.is_empty() {continue;}
            let Some(body)=&seed.body else {continue;};
            let mut local_names=BTreeSet::new();
            for statement in &body.stmts {match statement {
                Stmt::Definition{name,..}=>{local_names.insert(name.clone());},
                Stmt::DeclBlock{items,..}=>local_names.extend(items.iter().map(|item|item.name.clone())),
                _=>{},
            }}
            let mut scope=globals.clone();
            for statement in &body.stmts {
                if let Stmt::Mutate{target,value,..}=statement {
                    if let ExprKind::Var(name)=&target.kind {
                        if name!=&seed.canonical_name && !local_names.contains(name) && precollectable_initializer(value,&no_scope,&no_calls) {
                            projection.statements(seed.id,&mut scope,std::slice::from_ref(statement),Some(seed))?;
                        }
                    }
                }
            }
            globals.extend(projection.callable_globals.clone());
        }
        for TopLevelItem::SeedDef(seed) in &program.items {
            if seed.type_params.is_empty() && seed.seed_kind==ddonirang_lang::SeedKind::Umjikssi && seed.params.is_empty() {
                projection.analyze_callable(seed,None,None)?;
            }
        }
        globals.extend(projection.callable_globals.clone());
        let mut root = globals.clone();
        projection.statements(program.id, &mut root, &program.root_stmts, None)?;
        for statement in &program.root_stmts {
            if let Stmt::Definition{name,..}=statement {
                if let Some(binding)=root.get(name) {globals.insert(name.clone(),binding.clone());}
            }
            if let Stmt::Mutate {target,..}=statement {
                if let ExprKind::Var(name)=&target.kind {
                    if let Some(binding)=root.get(name) {
                        if matches!(&binding.1,Shape::Numeric(_)|Shape::Tuple(_)|Shape::Collection(_)|Shape::CollectionFlow(_)|Shape::DeferredSelection{..}) {globals.insert(name.clone(),binding.clone());}
                    }
                }
            }
        }
        projection.callable_globals=globals.clone();
        // Callable locals are not cloned from the caller or root locals. Only
        // explicit static pin/result owners are supplied at this boundary.
        for TopLevelItem::SeedDef(seed) in &program.items {
            // Coarse collection pins require an actual source call supplier.
            // Do not execute a body with a fabricated homogeneous element type.
            if seed.type_params.is_empty() && !seed.params.iter().any(|pin|matches!(&pin.type_ref,TypeRef::Named(name) if matches!(name.as_str(),"차림"|"무작위가방"))) {
                projection.analyze_callable(seed,None,None)?;
            }
        }
        // Static positions are scalar source paths, not homogeneous T issued
        // by a result consumer. Build their existing numeric equations before
        // solving: seeded state updates (RK4 etc.) may refer to earlier reads
        // of the same position. Every incoming source still participates.
        for (site, input, dimension) in projection.t24_proofs.clone() {
            if projection.t24_column_dimension(&input, site)? != dimension {
                return Err(projection.failure(site, "T24 자료의 단위 씨가 실행 경로에 따라 달라집니다"));
            }
        }
        for (site, input, dimension) in &projection.exact_unit_collection_proofs {
            if projection.exact_unit_collection_dimension(input) != Some(*dimension) {
                return Err(projection.failure(*site, "단위 집계의 모든 원문 공급은 비어 있지 않고 같은 정확 단위 차원이어야 합니다"));
            }
        }
        let scalar_uses=projection.consumed_conditionals.clone();
        for (_,shape,result) in scalar_uses {
            let mut anchors=0;
            if projection.static_numeric_sources(&shape,&mut BTreeSet::new(),&mut anchors) && anchors>0 {
                let source=projection.project_static_numeric(&shape)?;
                projection.graph.same(source,result)?;
            }
        }
        // Statically supplied range elements are part of the same arithmetic
        // constraint component even when the result is printed directly.
        // Project the whole supported operation before independent defaulting;
        // unknown/random-bag evidence still cannot acquire a consumer's type.
        for index in 0..projection.bags.operations.len() {
            let operation=Shape::BagOperation(index);
            let mut anchors=0;
            if projection.static_numeric_sources(&operation,&mut BTreeSet::new(),&mut anchors) && anchors>0 {
                projection.project_static_numeric(&operation)?;
            }
        }
        for operation in projection.bags.operations.clone() {
            for shape in [operation.left,operation.right] {
                let mut anchors=0;
                if projection.static_numeric_sources(&shape,&mut BTreeSet::new(),&mut anchors) && anchors>0 {projection.project_static_numeric(&shape)?;}
            }
        }
        let mut independent_bag_owners=Vec::new();
        if !projection.consumed_conditionals.is_empty() || !projection.selection_equalities.is_empty() || !projection.bags.operations.is_empty() || !projection.bags.comparisons.is_empty() || !projection.scene_proofs.is_empty() {
            // Resolve the inputs without the conditional builtin's output
            // requirement. A self-assignment must not certify its own pins.
            let mut independent=projection.graph.clone();independent.finish()?;
            for (site,shape,pair,allow_binary64) in &projection.scene_proofs {
                let resolved=Projection::finish_shape_in(shape,&independent,&projection.bags);
                let scalar=if *pair {
                    match resolved.as_ref() {Some(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(&args[0]),_=>None}
                }else{resolved.as_ref()};
                if !Projection::scene_numeric_kind(scalar.and_then(NumericKind::from_type), *allow_binary64) {
                    return Err(projection.located_type_failure(*site,"장면은 독립적으로 발급된 바른수/셈수 좌표만 받습니다; 선택·연산 결과를 암묵 변환하지 않습니다"));
                }
            }
            for id in 0..projection.bags.nodes.len() {
                independent_bag_owners.push((BagVariable(id),Projection::finish_shape_in(&Shape::BagElement(BagVariable(id)),&independent,&projection.bags)));
            }
            for (index,operation) in projection.bags.operations.iter().enumerate() {
                if Projection::finish_shape_in(&Shape::BagOperation(index),&independent,&projection.bags).is_none() {
                    return Err(projection.failure(operation.site,"가방 연산에는 독립 동일 후보씨와 지원된 연산 서명이 필요합니다"));
                }
            }
            for operation in projection.bags.operations.iter().chain(&projection.bags.comparisons) {
                let operands=[&operation.left,&operation.right];
                let kinds=operands.map(|shape|Projection::finish_shape_in(shape,&independent,&projection.bags));
                for index in 0..2 {
                    if operation.literals[index] {
                        if let (Shape::Numeric(variable),Some(kind))=(operands[index],kinds[1-index].as_ref().and_then(NumericKind::from_type)) {
                            projection.graph.require(*variable,kind,operation.site)?;
                        }
                    }
                }
            }
            for operation in &projection.bags.comparisons {
                let mut active=BTreeSet::new();
                let (left,right)=Projection::bag_operation_operands(operation,&independent,&projection.bags,&mut active);
                if let Some((a,b))=left.as_ref().zip(right.as_ref()).and_then(|(left,right)|numeric_comparison_conflict(left,right)) {
                    return Err(format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: {} 비교의 가방 원소 씨는 {:?}/{:?}입니다. 자동 변환하지 않습니다",operation.op,a.type_ref(),b.type_ref()));
                }
                if left.is_none() || right.is_none() {return Err(projection.failure(operation.site,"가방 비교에 독립적으로 동일한 원 후보씨가 필요합니다"));}
            }
            for (site,left_shape,right_shape) in &projection.selection_equalities {
                let left=Projection::finish_shape_in(left_shape,&independent,&projection.bags);
                let right=Projection::finish_shape_in(right_shape,&independent,&projection.bags);
                if left.is_none() || left!=right {
                    let label=|shape:&Shape,kind:&Option<TypeRef>|match kind {
                        Some(TypeRef::Named(name))=>format!("씨 {name}"),
                        Some(TypeRef::Applied{name,args})=>format!("적용씨 {name}/{}",args.len()),
                        Some(_)=>"구조씨".into(),
                        None=>match shape {Shape::Unknown(site)=>format!("미공급 노드 {site}"),Shape::SelectionCandidates(items)=>format!("미해소 원후보 {}개",items.len()),_=>"미해소".into()},
                    };
                    return Err(projection.failure(*site,&format!("선택 결과의 원후보 씨가 독립적으로 같아야 합니다 ({}/{}). 차림 선택을 수 값으로 간주하거나 소비자의 결과씨로 원후보를 바꾸지 않습니다",label(left_shape,&left),label(right_shape,&right))));
                }
            }
            for (site,shape,_) in &projection.consumed_conditionals {
                if Projection::finish_shape_in(shape,&independent,&projection.bags).as_ref().and_then(NumericKind::from_type).is_none() {
                    if let Shape::DeferredSelection{target,index:Some(index)}=shape {
                        if projection.source_index_always_outside(target,*index,&mut BTreeSet::new()) {
                            return Err(format!("E_SELECTION_BOUNDS: CHARIM_INDEX_OUT_OF_RANGE: 원문의 모든 차림 공급에서 위치 {index}가 범위 밖입니다"));
                        }
                    }
                    let detail=match shape {
                        Shape::BagElement(id)=>{let root=projection.bags.root(*id);let node=&projection.bags.nodes[root];format!("가방 원후보 owner={root}, 공급 {}개, 미해소={}",node.seeds.len(),node.unknown)},
                        Shape::SelectionCandidates(items)=>format!("선택 원후보 {}개",items.len()),
                        Shape::ConditionalScalar{site,..}=>format!("조건부 수학 호출 노드 {site}"),
                        _=>"파생 수 연산".into(),
                    };
                    return Err(projection.failure(*site,&format!("수 결과씨에는 독립적으로 해소된 원문 입력 owner가 필요합니다 ({detail}). 선택 후보 또는 등록 함수의 입력 씨를 확인하세요. 자동 변환은 없습니다")));
                }
            }
            for (site,shape,result) in &projection.consumed_conditionals {
                // F5-GA[INDEPENDENT-OWNER]: the preceding pass checked every same shape against the unchanged independent graph and bags.
                let kind=Projection::finish_shape_in(shape,&independent,&projection.bags).as_ref().and_then(NumericKind::from_type).expect("checked independent owner");
                projection.graph.require(*result,kind,*site)?;
            }
        }
        projection.graph.finish()?;
        for (owner,independent) in independent_bag_owners {
            if projection.finish_shape(&Shape::BagElement(owner))!=independent {
                return Err("E_TYPE_MISMATCH: 가방 결과의 소비자 제약으로 원 후보씨를 역발급할 수 없습니다".into());
            }
        }
        for (site,shape,result) in &projection.consumed_conditionals {
            if projection.finish_shape(shape)!=Some(projection.graph.resolved(*result).type_ref()) {return Err(projection.failure(*site,"독립 입력 owner가 결과 해소 뒤 변경됐습니다"));}
        }
        let mut result = Self::default();
        result.integer_widenings = projection.integer_widenings.clone();
        result.implicit_world_hook_bindings = projection.implicit_world_hook_bindings.clone();
        for (site,(variable,integer_inputs)) in &projection.formula_calls {
            if projection.graph.explicit_kind(*variable)==Some(NumericKind::Rational) {
                result.exact_formula_calls.insert(*site,integer_inputs.clone());
            }
        }
        result.generic_calls = projection.generic_calls.clone();
        result.t24_calls = projection.t24_calls.clone();
        result.sequence_sources = std::mem::take(&mut projection.sequence_sources);
        result.field_sources = std::mem::take(&mut projection.field_sources);
        result.storage_reads = std::mem::take(&mut projection.storage_reads);
        result.map_sources = std::mem::take(&mut projection.map_sources);
        result.function_map_sources = std::mem::take(&mut projection.function_map_sources);
        result.block_result_sources = std::mem::take(&mut projection.block_result_sources);
        result.storage_writes = std::mem::take(&mut projection.storage_writes);
        result.result_writes=std::mem::take(&mut projection.result_writes);
        result.source_calls=projection.source_calls.clone();result.root_capture_writes=projection.root_capture_writes.clone();result.source_capture_reads=projection.source_capture_reads.clone();
        result.source_call_rejections=projection.source_call_rejections.clone();
        result.function_roots=projection.function_roots.clone();result.named_function_roots=projection.named_function_roots.clone();
        result.equation_results.extend(projection.equation_result_calls.iter().copied());
        for (site, shape) in &projection.shapes {
            if let Shape::Unit(dim) | Shape::ExactUnit(dim) | Shape::Binary64Unit(dim) = shape { result.table_unit_dimensions.insert(*site, *dim); }
            if let Shape::FormulaInjection(fields) = shape {
                let types = fields.iter().filter_map(|(name, shape)| {
                    projection.finish_shape(shape).map(|kind| (name.clone(), kind))
                }).collect();
                result.pack_field_types.insert(*site, types);
            }
            if matches!(shape, Shape::EquationSolution) { result.equation_results.insert(*site); }
            if let Some(kind) = projection.finish_shape(shape) { result.expressions.insert(*site, kind); }
            if let Some(kind) = projection.finish_descriptor(shape) { result.position_types.insert(*site, kind); }
        }
        for site in program.origin.subject_reference_calls.keys(){
            let Some(TypeRef::Applied{name,args})=result.expressions.get(site) else {continue};
            if !matches!(name.as_str(),"가리킴"|"맺음"){return Err(projection.failure(*site,"참조 동작의 결과 씨가 다릅니다"));}
            let Some(TypeRef::Named(owner))=args.first() else {return Err(projection.failure(*site,"임자 씨가 해소되지 않았습니다"));};
            let seed=program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed).find(|seed|
                seed.canonical_name==*owner&&seed.seed_kind==ddonirang_lang::SeedKind::Schema(ddonirang_lang::SchemaCategory::Subject))
                .ok_or_else(||projection.failure(*site,"임자 선언 owner가 없습니다"))?;
            result.subject_reference_targets.insert(*site,seed.id);
        }
        for (site, variable) in &projection.literal_sites {
            let kind=projection.graph.resolved(*variable);
            if kind==NumericKind::Integer && projection.exact_integer_literals.get(site)==Some(&false) {
                return Err(projection.failure(*site,"바른수 상수가 기존 Q32 운반에 정확히 표현되지 않습니다; 포화하지 않습니다"));
            }
            result.literals.insert(*site,kind);
        }
        for (owner, shape) in &projection.bindings {
            if let Some(kind) = projection.finish_shape(shape) { result.bindings.insert(*owner, kind); }
        }
        // A loop site can be visited by more than one source specialization.
        // Publish a storage role only when all of its checked visits agree.
        for (id, sources) in &projection.foreach_sources {
            if let Some(kind) = projection.finish_shape(&sources[0].0) {
                if sources.iter().all(|(shape, _)| projection.finish_shape(shape).as_ref() == Some(&kind)) {
                    result.foreach_item_types.insert(*id, kind);
                }
            }
            if let Some((owner, shape)) = &sources[0].1 {
                if let Some(kind) = projection.finish_shape(shape) {
                    if sources.iter().all(|(_, previous)| previous.as_ref().is_some_and(|(candidate, shape)|
                        candidate == owner && projection.finish_shape(shape).as_ref() == Some(&kind))) {
                        result.foreach_previous_types.insert(*id, kind);
                    }
                }
            }
        }
        for (site, sources) in &projection.branch_previous_sources {
            if let Some((owner, shape)) = &sources[0] {
                if let Some(kind) = projection.finish_shape(shape) {
                    if sources.iter().all(|previous| previous.as_ref().is_some_and(|(candidate, shape)|
                        candidate == owner && projection.finish_shape(shape).as_ref() == Some(&kind))) {
                        result.branch_previous_types.insert(site.clone(), kind);
                    }
                }
            }
        }
        for ((body, name), sources) in &projection.lambda_capture_sources {
            if let Some((owner, shape)) = &sources[0] {
                if let Some(kind) = projection.finish_shape(shape) {
                    if sources.iter().all(|capture| capture.as_ref().is_some_and(|(candidate, shape)|
                        candidate == owner && projection.finish_shape(shape).as_ref() == Some(&kind))) {
                        result.lambda_capture_bindings.entry(*body).or_default().insert(name.clone(), *owner);
                        if let Ok(identity) = ddonirang_lang::runtime::record_type_identity(&kind, &projection.records) {
                            result.lambda_capture_types.entry(*body).or_default().insert(name.clone(), identity);
                        }
                    }
                }
            }
        }
        for id in program.origin.piecewise_definitions.keys() {
            if let Some(shape)=projection.callable_returns.get(id) {
                if let Some(kind)=projection.finish_shape(shape) {result.piecewise_results.insert(*id,kind);}
            }
        }
        // Exact root declarations are data owners; persistent/world declarations
        // and source names without a resolved TypeRef are not implicit captures.
        for stmt in &program.root_stmts{
            if let Stmt::Definition{id,name,reaction:None,..}=stmt{
                if world_decls.contains(name){continue;}
                if let Some(kind)=result.source_binding_type(program.id,*id).filter(|kind|!matches!(kind,TypeRef::Infer)).cloned(){
                    result.source_capture_bindings.insert(*id,crate::function_call_graph::SourceCaptureBinding{scope:program.id,declaration:*id,name:name.clone(),kind});
                }
            }
        }
        result.function_graphs=crate::function_call_graph::FunctionGraphs::compile(program,&result)?;
        for (_, body) in projection.subject_filters.values() {
            let graph = result.function_graphs.get(*body)
                .ok_or_else(|| projection.failure(*body, "임자 조건제시 판정식에 순수 함수 결속이 필요합니다"))?;
            if graph.globals().next().is_some() {
                return Err(projection.failure(*body, "임자 조건제시 판정식은 바깥 값을 갈무리할 수 없습니다"));
            }
        }
        result.subject_filters = projection.subject_filters.clone();
        let bindings = std::mem::take(&mut projection.state_machine_bindings);
        for transition in bindings.values().flatten() {
            transition.check_guard(program, &result)
                .map_err(|error| projection.state_spec_failure(error))?;
        }
        result.state_machine_bindings = bindings;
        let captures=result.function_graphs.source_capture_owners();
        result.source_capture_bindings.retain(|id,_|captures.contains(id));
        for (declaration, binding) in &result.source_capture_bindings {
            if let Ok(identity) = ddonirang_lang::runtime::record_type_identity(&binding.kind, &projection.records) {
                result.lambda_source_types.insert(*declaration, identity);
            }
        }
        result.root_capture_writes.retain(|_,owner|captures.contains(owner));
        Ok(result)
    }
    pub(crate) fn source_binding_type(&self,scope:NodeId,declaration:NodeId)->Option<&TypeRef>{self.bindings.get(&BindingOwner{scope,declaration})}
}

impl Projection<'_> {
    fn subject_filter_shape(&mut self, scope_id: NodeId, expression: &Expr, args: &[ddonirang_lang::ArgBinding]) -> Result<Shape, String> {
        let [subject, predicate] = args else { return Err(self.failure(expression.id, "임자 조건제시 입력이 다릅니다")); };
        let ExprKind::Literal(Literal::String(name)) = &subject.expr.kind else {
            return Err(self.failure(subject.expr.id, "원문에 선언된 임자씨가 필요합니다"));
        };
        self.source_sites.insert(subject.expr.id, subject.expr.span);
        let subject_id = self.program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
            .find(|seed| seed.canonical_name == *name && seed.seed_kind == ddonirang_lang::SeedKind::Schema(ddonirang_lang::SchemaCategory::Subject))
            .map(|seed| seed.id)
            .ok_or_else(|| self.failure(subject.expr.id, "원문에 선언된 임자씨가 필요합니다"))?;
        let ExprKind::SeedLiteral { param, body } = &predicate.expr.kind else {
            return Err(self.failure(predicate.expr.id, "임자 조건제시 판정식이 필요합니다"));
        };
        self.source_sites.insert(body.id, body.span);
        let (free, _) = crate::source_analysis::function_expression_inventory(body, &HashSet::from([param.clone()]))
            .map_err(|message| self.failure(body.id, &message))?;
        if !free.is_empty() {
            return Err(self.failure(body.id, "임자 조건제시 판정식은 바깥 값을 갈무리할 수 없습니다"));
        }
        let subject_type = TypeRef::Named(name.clone());
        let kind = TypeRef::Function {
            params: vec![subject_type.clone()],
            result: Box::new(TypeRef::Named("참거짓".into())),
        };
        self.expression_expected(scope_id, &mut Scope::new(), &predicate.expr, &kind).map_err(|error| {
            if error.contains("E_CHECK_FUNCTION_RESULT_TYPE") {
                self.failure(body.id, "임자 조건제시 판정식은 참거짓이어야 합니다")
            } else {
                error
            }
        })?;
        if !matches!(self.shapes.get(&body.id), Some(Shape::Declared(TypeRef::Named(name))) if name == "참거짓") {
            return Err(self.failure(body.id, "임자 조건제시 판정식은 참거짓이어야 합니다"));
        }
        self.subject_filters.insert(expression.id, (subject_id, body.id));
        Ok(Shape::Declared(TypeRef::Applied { name:"모음".into(), args:vec![
            TypeRef::Applied { name:"가리킴".into(), args:vec![subject_type] },
        ] }))
    }

    fn record_lambda_capture_sources(&mut self, body: NodeId, free: HashSet<String>, scope: &Scope) {
        for name in free {
            let binding = scope.get(&name).or_else(|| self.callable_globals.get(&name)).cloned();
            self.lambda_capture_sources.entry((body, name)).or_default().push(binding);
        }
    }

    fn expression_expected(&mut self,scope_id:NodeId,scope:&mut Scope,value:&Expr,kind:&TypeRef)->Result<Shape,String>{
        let TypeRef::Function { params, result } = kind else {
            let actual = self.expression(scope_id, scope, value)?;
            if matches!(actual, Shape::Unknown(site) if site == value.id)
                && (NumericKind::from_type(kind).is_some()
                    || matches!(kind, TypeRef::Named(name) if name == "수"))
            {
                if let ExprKind::Call { func, args } = &value.kind {
                    use ddonirang_lang::stdlib::{builtin_registry, canonicalize_stdlib_alias};
                    if args.len() == 1 && canonicalize_stdlib_alias(func) == builtin_registry::숫자로
                        && !scope.contains_key(func) && !self.callables.contains_key(func)
                        && !self.callables.contains_key(builtin_registry::숫자로)
                    {
                        return Err(self.located_source_failure(value.id, "E_TYPE_MISMATCH",
                            "E_TYPE_MISMATCH: 숫자로의 결과는 수 또는 없음입니다. 값이 없음인지 먼저 확인한 뒤 필요한 수 씨로 바꾸세요.".into()));
                    }
                }
            }
            return Ok(actual);
        };
        let shape=match &value.kind{
            ExprKind::SeedLiteral{param,body}=>{
                if self.program.source_epoch==ddonirang_lang::SourceEpoch::V25{
                    let bound=param.split(',').map(str::trim).filter(|n|!n.is_empty()).map(str::to_owned).collect();
                    let mut free = HashSet::new();
                    crate::source_analysis::anonymous_capture_free_names(body,&bound,&mut free)
                        .map_err(|message|self.failure(body.id,&message))?;
                    self.record_lambda_capture_sources(body.id, free, scope);
                }
                let names:Vec<_>=param.split(',').map(str::trim).filter(|n|!n.is_empty()).collect();
                if names.len()!=params.len(){return Err(self.failure(value.id,"함수씨와 받는자리 수가 다릅니다"));}
                if self.function_roots.get(&body.id).is_some_and(|root|root.function_type!=*kind){
                    return Err(self.failure(value.id,"E_FUNCTION_CALL_CONTEXT: 같은 함수 원문의 기대씨가 문맥마다 다릅니다"));
                }
                let mut nested=scope.clone();
                for (name,kind) in names.iter().zip(params){
                    let owner=BindingOwner{scope:value.id,declaration:value.id};
                    nested.insert((*name).into(),(owner,self.declared(kind,value.id)?));
                }
                self.function_roots.insert(body.id,crate::function_call_graph::FunctionRoot{
                    body:(**body).clone(),parameter_names:names.iter().map(|name|(*name).to_owned()).collect(),function_type:kind.clone(),
                });
                let actual=self.expression(value.id,&mut nested,body)?;
                let expected=self.declared(result,value.id)?;
                if matches!((&expected,&actual),(Shape::Numeric(_),Shape::Declared(kind)) if NumericKind::from_type(kind).is_none())
                    || matches!((&expected,&actual),(Shape::Declared(kind),Shape::Numeric(_)) if NumericKind::from_type(kind).is_none()){
                    let site=if let ExprKind::FunctionBlock{result,..}=&body.kind{result.id}else{body.id};
                    return Err(self.failure(site,"E_CHECK_FUNCTION_RESULT_TYPE: 함수 결과씨가 다릅니다"));
                }
                self.same_shape(&expected,&actual,body.id)?;
                Shape::Declared(kind.clone())
            },
            ExprKind::Var(target) if !scope.contains_key(target)=>{
                let definition=ddonirang_lang::runtime::resolve_source_function_definition(self.program,target,kind)
                    .map_err(|message|self.failure(value.id,&message))?;
                if definition.body.is_some(){self.named_function_roots.insert(definition.id,definition.clone());}
                Shape::Declared(kind.clone())
            },
            _=>{
                let actual=self.expression(scope_id,scope,value)?;
                if !matches!(&actual,Shape::Declared(actual_kind @ TypeRef::Function{..}) if actual_kind==kind){
                    return Err(self.located_type_failure(value.id,"E_CHECK_FUNCTION_SOURCE: 실제 함수의 입력·결과씨가 받는자리 기대씨와 다릅니다"));
                }
                let expected=self.declared(kind,value.id)?;self.same_shape(&expected,&actual,value.id)?;actual
            },
        };
        self.shapes.insert(value.id,shape.clone());Ok(shape)
    }

    fn record_storage_write(&mut self, scope: &Scope, write: NodeId, target: &Expr, value: &Expr) {
        use ddonirang_lang::TensorAxisSelector as Axis;
        let from_expr = |index: &Expr| {
            if matches!(&index.kind, ExprKind::Call { func, args } if func == "표준.범위" && args.len() == 3) {
                StorageReadSelector::Range(None)
            } else {
                StorageReadSelector::Index(crate::source_analysis::static_tuple_index(index, self.program.source_epoch), Self::literal_map_key(scope, index))
            }
        };
        let mut selectors = Vec::new();
        let mut root = target;
        loop {
            let (next, selector) = match &root.kind {
                ExprKind::Var(_) if !selectors.is_empty() => break,
                ExprKind::SelectionPlace { target, index } => (target.as_ref(), from_expr(index)),
                ExprKind::Call { func, args } if func == "차림.값" && args.len() == 2 => (&args[0].expr, from_expr(&args[1].expr)),
                ExprKind::MultiAxisSelection(selection) if selection.selectors.len() == 1 => {
                    let selector = match &selection.selectors[0] {
                        Axis::Index(index) => from_expr(index),
                        Axis::Range { start, end } => {
                            let Some(bounds) = usize::try_from(*start).ok().zip(usize::try_from(*end).ok()) else { return; };
                            StorageReadSelector::Range(Some(bounds))
                        }
                        _ => return,
                    };
                    (selection.target.as_ref(), selector)
                }
                _ => return,
            };
            selectors.push(selector);
            root = next;
        }
        selectors.reverse();
        self.storage_writes.insert(write, StorageWriteSource { selectors, value: value.id, variable: matches!(value.kind, ExprKind::Var(_)) });
    }

    fn record_root_capture_write(&mut self,id:NodeId,target:&Expr,scope:&Scope,callable:Option<&SeedDef>){
        if callable.is_some()||self.root_world_hook{return;}
        let mut root=target;
        loop{match &root.kind{
            ExprKind::SelectionPlace{target,..}=>root=target,
            ExprKind::MultiAxisSelection(selection)=>root=&selection.target,
            ExprKind::Call{func,args} if func=="차림.값"&&args.len()==2=>root=&args[0].expr,
            ExprKind::Var(name)=>{if let Some((owner,_))=scope.get(name).filter(|(owner,_)|owner.scope==self.program.id){self.root_capture_writes.insert(id,owner.declaration);}break;},
            _=>break,
        }}
    }

    fn admitted_input_event(&self, shape: &Shape) -> bool {
        match shape {
            Shape::InputEvent => true,
            Shape::SelectionCandidates(items) => !items.is_empty() && items.iter().all(|item| self.admitted_input_event(item)),
            Shape::DeferredSelection { target, index } => self.source_selections(target, *index, &mut BTreeSet::new())
                .is_some_and(|items| !items.is_empty() && items.iter().all(|item| matches!(item, Shape::InputEvent))),
            _ => false,
        }
    }
    fn position_source(&self,shape:&Shape,index:usize)->Option<Shape> {
        match shape {
            Shape::Collection(items)=>items.get(index).cloned(),
            // Slice items carry possible element owners, not the runtime
            // slice's length or ordinal positions. One homogeneous owner is
            // valid at every admitted index; runtime owns the actual bounds.
            Shape::CollectionSlice(items)=>match items.as_ref() {
                [only]=>Some(only.clone()),
                []=>None,
                _=>Some(Shape::SelectionCandidates(items.clone())),
            },
            Shape::CollectionFlow(_)=>Some(Shape::DeferredSelection{target:Arc::new(shape.clone()),index:Some(index)}),
            Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(Shape::Declared(args[0].clone())),
            _=>None,
        }
    }

    fn static_numeric_sources(&self,shape:&Shape,active:&mut BTreeSet<StaticNumericProjection>,anchors:&mut usize)->bool {
        match shape {
            Shape::Numeric(_)=>{*anchors+=1;true},
            Shape::Declared(kind) if NumericKind::from_type(kind).is_some()=>{*anchors+=1;true},
            Shape::SelectionCandidates(items)=>!items.is_empty()
                && items.iter().all(|item|self.static_numeric_sources(item,active,anchors)),
            Shape::CollectionRangeElement(owner)=>{
                let root=self.bags.root(*owner);
                // A bag preview can be aliased as a collection too. Its
                // independently issued candidate kind is not a source literal
                // constraint that a range consumer may change.
                if !self.bags.nodes[root].source_collection {return false;}
                let key=StaticNumericProjection::CollectionElement(root);
                if !active.insert(key) {return true;}
                let sources=self.source_selections(&Shape::CollectionFlow(*owner),None,&mut BTreeSet::new());
                let valid=sources.is_some_and(|values|!values.is_empty()
                    && values.iter().all(|value|self.static_numeric_sources(value,active,anchors)));
                active.remove(&key);valid
            },
            Shape::BagOperation(index)=>{
                let key=StaticNumericProjection::Operation(*index);
                if !active.insert(key) {return true;}
                let op=&self.bags.operations[*index];
                let valid=self.static_numeric_sources(&op.left,active,anchors) && self.static_numeric_sources(&op.right,active,anchors);
                active.remove(&key);valid
            },
            Shape::DeferredSelection{target,index:Some(index)}=>{
                let Shape::CollectionFlow(owner)=target.as_ref() else {return false;};
                let root=self.bags.root(*owner);let node=&self.bags.nodes[root];
                if node.unknown || node.collection_signature || node.seeds.is_empty() {return false;}
                let key=StaticNumericProjection::Position(root,*index);
                if !active.insert(key) {return true;}
                let valid=node.seeds.iter().all(|seed|self.position_source(seed,*index).is_some_and(|source|self.static_numeric_sources(&source,active,anchors)));
                active.remove(&key);valid
            },
            _=>false,
        }
    }

    fn project_static_numeric(&mut self,shape:&Shape)->Result<Variable,String> {
        // F5-GA[STATIC-PREFLIGHT]: callers first validate these immutable source shapes; recursion changes numeric constraints/cache only, not bag seeds or operation indices.
        match shape {
            Shape::Numeric(variable)=>Ok(*variable),
            Shape::Declared(kind)=>match self.declared(kind,self.program.id)? {Shape::Numeric(variable)=>Ok(variable),_=>unreachable!("preflight source")},
            Shape::SelectionCandidates(items)=>{
                let result=self.graph.variable(DefaultPreference::Integer);
                for item in items.iter() {
                    let actual=self.project_static_numeric(item)?;
                    self.graph.same(result,actual)?;
                }
                Ok(result)
            },
            Shape::CollectionRangeElement(owner)=>{
                let key=StaticNumericProjection::CollectionElement(self.bags.root(*owner));
                if let Some(variable)=self.bags.static_numeric.get(&key) {return Ok(*variable);}
                let result=self.graph.variable(DefaultPreference::Integer);
                self.bags.static_numeric.insert(key,result);
                let sources=self.source_selections(&Shape::CollectionFlow(*owner),None,&mut BTreeSet::new()).expect("preflight range element sources");
                for source in sources {
                    let actual=self.project_static_numeric(&source)?;
                    self.graph.same(result,actual)?;
                }
                Ok(result)
            },
            Shape::DeferredSelection{target,index:Some(index)}=>{
                let Shape::CollectionFlow(owner)=target.as_ref() else {unreachable!("preflight static target")};
                let root=self.bags.root(*owner);let key=StaticNumericProjection::Position(root,*index);
                if let Some(variable)=self.bags.static_numeric.get(&key) {return Ok(*variable);}
                let result=self.graph.variable(DefaultPreference::Integer);self.bags.static_numeric.insert(key,result);
                for seed in self.bags.nodes[root].seeds.clone() {
                    let source=self.position_source(&seed,*index).expect("preflight source position");
                    let actual=self.project_static_numeric(&source)?;self.graph.same(result,actual)?;
                }
                Ok(result)
            },
            Shape::BagOperation(index)=>{
                let key=StaticNumericProjection::Operation(*index);
                if let Some(variable)=self.bags.static_numeric.get(&key) {return Ok(*variable);}
                let result=self.graph.variable(DefaultPreference::Integer);self.bags.static_numeric.insert(key,result);
                let op=&self.bags.operations[*index];let (left,right,operator,site,literals)=(op.left.clone(),op.right.clone(),op.op.clone(),op.site,op.literals);
                let left=self.project_static_numeric(&left)?;let right=self.project_static_numeric(&right)?;
                if literals.iter().any(|literal|*literal) {self.graph.same(left,right)?;}
                let output=self.graph.operation(left,right,&operator,site);self.graph.same(result,output)?;Ok(result)
            },
            _=>unreachable!("preflight numeric source"),
        }
    }

    fn direct_numeric_position(&self,shape:&Shape)->bool {
        let Shape::DeferredSelection{target,index:Some(index)}=shape else {return false;};
        let Some(values)=self.source_selections(target,Some(*index),&mut BTreeSet::new()) else {return false;};
        let Some(Shape::Numeric(variable))=values.first() else {return false;};
        values.iter().all(|value|matches!(value,Shape::Numeric(other) if other.0==variable.0))
    }

    fn source_selections(&self,target:&Shape,index:Option<usize>,active:&mut BTreeSet<usize>)->Option<Vec<Shape>> {
        self.source_selections_for(target,index,active,false)
    }

    // Only refine an already failing deferred-owner diagnostic. Unknown
    // length, collection signatures and cyclic/opaque producers prove no
    // bounds. No missing element is replaced or assigned a guessed type.
    fn source_index_always_outside(&self,target:&Shape,index:usize,active:&mut BTreeSet<usize>)->bool {
        match target {
            Shape::Collection(items)=>index>=items.len(),
            Shape::CollectionFlow(owner)=>{
                let root=self.bags.root(*owner);let node=&self.bags.nodes[root];
                if node.unknown || node.collection_signature || node.seeds.is_empty() || !active.insert(root) {return false;}
                let outside=node.seeds.iter().all(|seed|self.source_index_always_outside(seed,index,active));
                active.remove(&root);outside
            },
            Shape::DeferredSelection{target,index:Some(previous)}=>self.source_selections(target,Some(*previous),&mut BTreeSet::new())
                .is_some_and(|values|!values.is_empty() && values.iter().all(|value|self.source_index_always_outside(value,index,active))),
            _=>false,
        }
    }

    fn source_selections_for(&self,target:&Shape,index:Option<usize>,active:&mut BTreeSet<usize>,scene:bool)->Option<Vec<Shape>> {
        match target {
            Shape::CollectionSlice(items)=>(!items.is_empty()).then(||items.to_vec()),
            Shape::Collection(items)=>match index {
                Some(index)=>match items.get(index)? {
                    Shape::DeferredSelection{target,index}=>self.source_selections_for(target,*index,active,scene),
                    item=>Some(vec![item.clone()]),
                },
                None=>(!items.is_empty()).then(||items.to_vec()),
            },
            Shape::CollectionFlow(owner)|Shape::BagPreview(owner)=>{
                let root=self.bags.root(*owner);let node=&self.bags.nodes[root];
                if node.unknown || (!scene && node.collection_signature) || node.seeds.is_empty() || !active.insert(root) {return None;}
                let result=node.seeds.iter().map(|seed|self.source_selections_for(seed,index,active,scene)).collect::<Option<Vec<_>>>().map(|rows|rows.into_iter().flatten().collect());
                active.remove(&root);result
            },
            Shape::DeferredSelection{target, index:previous}=>{
                self.source_selections_for(target,*previous,active,scene)?.iter().map(|item|self.source_selections_for(item,index,active,scene)).collect::<Option<Vec<_>>>().map(|rows|rows.into_iter().flatten().collect())
            },
            Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(vec![Shape::Declared(args[0].clone())]),
            _=>None,
        }
    }

    fn collection_binding(&mut self, owner:BindingOwner, actual:Shape)->Shape {
        if !matches!(actual,Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::BagPreview(_)|Shape::CollectionFlow(_)) {return actual;}
        if let Some(Shape::CollectionFlow(previous))=self.bindings.get(&owner).cloned() {
            match &actual {
                Shape::CollectionFlow(next)|Shape::BagPreview(next)=>self.bags.join(previous,*next),
                _=>{let root=self.bags.root(previous);self.bags.nodes[root].seeds.push(actual);},
            }
            return Shape::CollectionFlow(previous);
        }
        let root=match actual {
            Shape::CollectionFlow(root)|Shape::BagPreview(root)=>root,
            actual=>{
                let root=self.bags.variable(Some(actual));
                self.bags.nodes[root.0].source_collection=true;
                root
            },
        };
        Shape::CollectionFlow(root)
    }

    fn scene_numeric_kind(kind: Option<NumericKind>, allow_binary64: bool) -> bool {
        matches!(kind, Some(NumericKind::Integer | NumericKind::Approximate))
            || (allow_binary64 && kind == Some(NumericKind::Binary64))
    }

    fn scene_scalar(&mut self,shape:&Shape,site:NodeId,allow_binary64:bool)->Result<(),String> {
        match shape {
            Shape::BagElement(_)|Shape::BagOperation(_)|Shape::SelectionCandidates(_)=>{
                self.scene_proofs.push((site,shape.clone(),false,allow_binary64));Ok(())
            },
            Shape::DeferredSelection{target,index}=>{
                if let Some(values)=self.source_selections_for(target,*index,&mut BTreeSet::new(),true) {
                    for value in values {self.scene_scalar(&value,site,allow_binary64)?;}
                }else{self.scene_proofs.push((site,shape.clone(),false,allow_binary64));} Ok(())
            },
            Shape::Numeric(variable) if self.issued_numeric_variables.contains(&variable.0)=>{
                if Self::scene_numeric_kind(self.graph.explicit_kind(*variable),allow_binary64) {Ok(())}
                else {Err(self.failure(site,"장면은 이미 발급된 나눔수·큰바른수·곱수를 암묵 변환하지 않습니다"))}
            },
            Shape::Numeric(variable)
                if allow_binary64 && self.graph.explicit_kind(*variable) == Some(NumericKind::Binary64) => Ok(()),
            Shape::Numeric(variable)=>self.graph.require(*variable,NumericKind::Approximate,site),
            Shape::Declared(kind) if Self::scene_numeric_kind(NumericKind::from_type(kind),allow_binary64)=>Ok(()),
            _=>Err(self.failure(site,"장면 scalar에는 독립 바른수/셈수 또는 미결 숫자 source가 필요합니다")),
        }
    }

    fn scene_pair(&mut self,shape:&Shape,site:NodeId)->Result<(),String> {
        match shape {
            Shape::CollectionFlow(owner)=>{
                let node=&self.bags.nodes[self.bags.root(*owner)];
                if node.unknown || node.seeds.is_empty() {return Err(self.failure(site,"장면 좌표 쌍의 모든 source가 필요합니다"));}
                let seeds=node.seeds.clone();for seed in seeds {self.scene_pair(&seed,site)?;} Ok(())
            },
            Shape::DeferredSelection{target,index}=>{
                if let Some(values)=self.source_selections_for(target,*index,&mut BTreeSet::new(),true) {
                    for value in values {self.scene_pair(&value,site)?;}
                }else{self.scene_proofs.push((site,shape.clone(),true,true));} Ok(())
            },
            Shape::BagPreview(_)|Shape::BagElement(_)|Shape::SelectionCandidates(_)=>{
                self.scene_proofs.push((site,shape.clone(),true,true));Ok(())
            },
            Shape::Collection(items)|Shape::CollectionSlice(items) if items.len()==2=>{
                for scalar in items.iter() {self.scene_scalar(scalar,site,true)?;} Ok(())
            },
            Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>self.scene_scalar(&Shape::Declared(args[0].clone()),site,true),
            _=>Err(self.failure(site,"장면 좌표 쌍의 원문 위치별 source owner가 없습니다")),
        }
    }

    fn range_selection(&mut self,scope_id:NodeId,scope:&mut Scope,target:&Shape,index:&Expr,site:NodeId)->Result<Option<Shape>,String> {
        let ExprKind::Call{func,args}=&index.kind else {return Ok(None);};
        if func!="표준.범위" || args.len()!=3 {return Ok(None);}
        self.expression(scope_id,scope,index)?;
        for arg in &args[..2] {
            let bound=self.expression(scope_id,scope,&arg.expr)?;
            let integer=self.declared(&NumericKind::Integer.type_ref(),arg.expr.id)?;
            self.same_shape(&integer,&bound,arg.expr.id)?;
        }
        Ok(Some(match target {
            // A range retains the source collection's homogeneous element
            // owner, not its unsliced positional indices. Keep the live flow
            // so later aliases/assignments participate before defaulting.
            Shape::CollectionFlow(owner)=>Shape::CollectionSlice(Arc::from([Shape::CollectionRangeElement(*owner)])),
            Shape::Collection(items)|Shape::CollectionSlice(items)=>Shape::CollectionSlice(items.clone()),
            shape @ Shape::Declared(TypeRef::Applied{name,..}) if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림"=>shape.clone(),
            _=>Shape::Unknown(site),
        }))
    }
    fn sum_payload(&self,owner:&str,applied:&Option<TypeRef>,branch:&str,span:ddonirang_lang::Span)->Option<Vec<ddonirang_lang::SumBranchPayload>> {
        if let Some(kind)=applied {
            let resolved=ddonirang_lang::sum_owner::resolve_applied_sum_owner(kind,span).ok()?;
            if resolved.key!=owner {return None;}
            resolved.branches.into_iter().find(|decl|decl.name==branch).map(|decl|decl.payload)
        } else {self.sums.get(owner)?.iter().find(|decl|decl.name==branch).map(|decl|decl.payload.clone())}
    }

    fn select_one(&mut self,target:Shape,index:Option<usize>,site:NodeId)->Result<Shape,String> {
        match target {
            target @ (Shape::CollectionFlow(_)|Shape::DeferredSelection{..})=>Ok(Shape::DeferredSelection{target:Arc::new(target),index}),
            Shape::BagPreview(owner)=>Ok(Shape::BagElement(owner)),
            Shape::Tuple(items)=>match index {
                Some(index)=>items.get(index).cloned().ok_or_else(||self.failure(site,"위치형 위치가 범위를 벗어났습니다").replacen("E_TYPE_MISMATCH","E_SELECTION_BOUNDS",1)),
                None=>Err(self.failure(site,"위치형 위치는 기존 정적 상수식으로 해소해야 합니다").replacen("E_TYPE_MISMATCH","E_TUPLE_STATIC_SELECTION",1)),
            },
            Shape::Collection(items)=>Ok(match index {
                Some(index)=>items.get(index).cloned().unwrap_or(Shape::Unknown(site)),
                None=>Shape::SelectionCandidates(items),
            }),
            Shape::CollectionSlice(items)=>Ok(Shape::SelectionCandidates(items)),
            Shape::SelectionCandidates(items)=>{
                let selected=items.iter().cloned().map(|item|self.select_one(item,index,site)).collect::<Result<Vec<_>,_>>()?;
                Ok(Shape::SelectionCandidates(selected.into()))
            }
            Shape::Declared(TypeRef::Tensor{element,shape})=>{
                if shape.is_empty() {return Ok(Shape::Unknown(site));}
                if shape.len()==1 {self.declared(&element,site)}
                else {Ok(Shape::Declared(TypeRef::Tensor{element,shape:shape[1..].to_vec()}))}
            }
            Shape::Declared(TypeRef::Applied{name,args}) if args.len()==1 && ddonirang_lang::stdlib::canonicalize_type_alias(&name)=="차림"=>self.declared(&args[0],site),
            Shape::Declared(TypeRef::Applied{name,args}) if args.len()==2 && ddonirang_lang::stdlib::canonicalize_type_alias(&name)=="짝맞춤"=>self.declared(&args[1],site),
            Shape::Declared(TypeRef::Named(name)) if name=="글"=>Ok(Shape::Declared(TypeRef::Named(name))),
            _=>Ok(Shape::Unknown(site)),
        }
    }

    fn integer_selection_target(target:&Shape)->bool {
        match target {
            Shape::Tuple(_)|Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::BagPreview(_)|Shape::CollectionFlow(_)|Shape::DeferredSelection{..}=>true,
            Shape::SelectionCandidates(items)=>!items.is_empty() && items.iter().all(Self::integer_selection_target),
            Shape::Declared(TypeRef::Tensor{..})=>true,
            Shape::Declared(TypeRef::Applied{name,..})=>ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림",
            Shape::Declared(TypeRef::Named(name))=>name=="글",
            _=>false,
        }
    }

    fn static_tuple_target(target:&Shape)->bool {
        match target {
            Shape::Tuple(_)=>true,
            Shape::SelectionCandidates(items)=>!items.is_empty() && items.iter().all(Self::static_tuple_target),
            _=>false,
        }
    }

    fn require_integer_index(&mut self,target:&Shape,actual:&Shape,index:&Expr)->Result<(),String> {
        let expected=self.declared(&NumericKind::Integer.type_ref(),index.id)?;
        self.same_shape(&expected,actual,index.id).map_err(|error| {
            // Earlier static rejection must retain the target owner's
            // registered diagnostic family, not become an unrelated generic
            // numeric failure. Neither branch converts the index value.
            let code=match target {
                Shape::Declared(TypeRef::Named(name)) if name=="글"=>"E_SELECTION_TEXT_INDEX",
                Shape::Declared(TypeRef::Tensor{..})=>"E_TENSOR_SELECTION",
                shape if Self::static_tuple_target(shape)=>"E_TUPLE_STATIC_SELECTION",
                _=>"E_TYPE_MISMATCH",
            };
            self.failure(index.id,&format!("선택 위치의 씨는 바른수여야 합니다: {error}")).replacen("E_TYPE_MISMATCH",code,1)
        })
    }

    fn literal_selection_position(index: &Expr) -> Option<i64> {
        let negated = index.source_negated_operand();
        let operand = negated.unwrap_or(index);
        if !matches!(operand.kind, ExprKind::Literal(_)) {
            return None;
        }
        let raw = operand.numeric_literal_source.as_ref()?.raw();
        let (integer, fraction) = raw.split_once('.').unwrap_or((raw, ""));
        if fraction.bytes().any(|digit| digit != b'0') {
            return None;
        }
        let position = integer.parse::<i64>().ok()?;
        if negated.is_some() { position.checked_neg() } else { Some(position) }
    }

    fn check_known_selection_index(&self, expression: &Expr, target: &Shape, index: &Expr, site: NodeId) -> Result<(), String> {
        use unicode_segmentation::UnicodeSegmentation;

        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
            return Ok(());
        }
        if let Shape::Collection(items) = target {
            if let ExprKind::Call { func, args } = &index.kind {
                if func == "표준.범위" && args.len() == 3 {
                    let start = Self::literal_selection_position(&args[0].expr);
                    let end = Self::literal_selection_position(&args[1].expr);
                    if start.is_some_and(|start| start < 0 || start as u64 > items.len() as u64)
                        || end.is_some_and(|end| end < 0 || end as u64 > items.len() as u64)
                        || start.zip(end).is_some_and(|(start,end)| start > end)
                    {
                        return Err(self.charim_range_failure(site));
                    }
                    return Ok(());
                }
            }
            if Self::literal_selection_position(index)
                .is_some_and(|position| position < 0 || position as u64 >= items.len() as u64)
            {
                return Err(self.located_source_failure(
                    site, "E_SELECTION_BOUNDS", "E_SELECTION_BOUNDS: CHARIM_INDEX_OUT_OF_RANGE: 차림 위치가 범위를 벗어났습니다".into(),
                ));
            }
            return Ok(());
        }
        let ExprKind::Literal(Literal::String(text)) = &expression.kind else { return Ok(()); };
        let Some(position) = Self::literal_selection_position(index) else { return Ok(()); };
        if position < 0 {
            return Err(self.located_source_failure(
                site, "E_SELECTION_TEXT_INDEX", "E_SELECTION_TEXT_INDEX: 글 위치는 0 이상의 정수여야 합니다".into(),
            ));
        }
        if usize::try_from(position).ok().and_then(|position| text.graphemes(true).nth(position)).is_none() {
            return Err(self.located_source_failure(
                site, "E_SELECTION_TEXT_BOUNDS", "E_SELECTION_TEXT_BOUNDS: 글 위치가 글자 수 범위를 벗어났습니다".into(),
            ));
        }
        Ok(())
    }

    fn charim_range_failure(&self, site: NodeId) -> String {
        self.located_source_failure(
            site, "E_SELECTION_RANGE_BOUNDS", "E_SELECTION_RANGE_BOUNDS: 차림 범위는 시작 ≤ 끝 ≤ 길이여야 합니다".into(),
        )
    }

    fn literal_map_key(scope: &Scope, expression: &Expr) -> Option<String> {
        use ddonirang_lang::runtime::{map_key_canon, Value};

        let key = match &expression.kind {
            ExprKind::Literal(Literal::String(value)) => Value::String(value.clone()),
            ExprKind::Literal(Literal::Bool(value)) => Value::Bool(*value),
            ExprKind::Literal(Literal::Bytes(value)) => Value::Bytes(value.clone()),
            ExprKind::Literal(Literal::None) => Value::None,
            ExprKind::Var(name) if !scope.contains_key(name) => match name.as_str() {
                "참" => Value::Bool(true),
                "거짓" => Value::Bool(false),
                "없음" => Value::None,
                _ => return None,
            },
            // Numeric literals have not received their runtime carrier here.
            _ => return None,
        };
        Some(map_key_canon(&key))
    }

    fn check_literal_map_key(&self, scope: &Scope, target: &Expr, selector: &Expr, site: NodeId) -> Result<(), String> {
        use ddonirang_lang::stdlib::{builtin_registry as builtin, canonicalize_stdlib_alias};

        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
            return Ok(());
        }
        let ExprKind::Call { func, args } = &target.kind else { return Ok(()); };
        let canonical = canonicalize_stdlib_alias(func);
        if canonical != builtin::짝맞춤 || args.len() % 2 != 0
            || args.iter().any(|arg| arg.josa.is_some())
            || scope.contains_key(func) || scope.contains_key(canonical)
            || self.callables.contains_key(func) || self.callables.contains_key(canonical)
            || self.program.origin.registered_call_candidates.contains_key(&target.id)
        {
            return Ok(());
        }
        let Some(selector) = Self::literal_map_key(scope, selector) else { return Ok(()); };
        // A computed key can still be the selected key. Only a closed set
        // of proven keys can establish absence.
        for pair in args.chunks_exact(2) {
            match Self::literal_map_key(scope, &pair[0].expr) {
                Some(key) if key != selector => {}
                _ => return Ok(()),
            }
        }
        Err(self.located_source_failure(
            site, "E_SELECTION_KEY_MISSING", "E_SELECTION_KEY_MISSING: 짝맞춤에 선택한 열쇠가 없습니다".into(),
        ))
    }

    fn replacement_failure(&self,target:&Expr,actual:&Shape,error:String)->String {
        if matches!(actual,Shape::Unknown(_)) {return error;}
        let range_key=|key:&Expr|matches!(&key.kind,ExprKind::Call{func,args} if func=="표준.범위" && args.len()==3);
        let (base,range)=match &target.kind {
            ExprKind::SelectionPlace{target,index}=>(target.as_ref(),range_key(index)),
            ExprKind::MultiAxisSelection(selection) if selection.selectors.len()==1=>{
                let range=match &selection.selectors[0] {
                    ddonirang_lang::TensorAxisSelector::Range{..}=>true,
                    ddonirang_lang::TensorAxisSelector::Index(index)=>range_key(index),
                    _=>false,
                };
                (selection.target.as_ref(),range)
            }
            _=>return error,
        };
        let Some(owner)=self.shapes.get(&base.id) else {return error;};
        let code=if Self::static_tuple_target(owner) {"E_TUPLE_REPLACEMENT"}
            else if range && matches!(owner,Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::CollectionFlow(_)|Shape::Declared(TypeRef::Applied{..})) {"E_SELECTION_RANGE_REPLACEMENT"}
            else {return error;};
        self.failure(target.id,&error).replacen("E_TYPE_MISMATCH",code,1)
    }

    fn unit_result(&mut self,dim:ddonirang_core::UnitDim,site:NodeId)->Result<Shape,String> {
        if dim.is_dimensionless() {self.declared(&NumericKind::Approximate.type_ref(),site)}
        else {Ok(Shape::Unit(dim))}
    }

    fn unit_operation(&mut self,left:&Shape,right:&Shape,op:&str,site:NodeId)->Result<Option<Shape>,String> {
        use ddonirang_core::UnitDim;
        let unit_dimension = |shape: &Shape| match shape {
            Shape::Unit(dim) | Shape::ExactUnit(dim) | Shape::Binary64Unit(dim) => Some(*dim),
            Shape::Declared(TypeRef::Applied { name, args })
                if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "수" =>
            {
                match args.as_slice() {
                    [TypeRef::Named(symbol)] =>
                        ddonirang_core::unit_spec_from_symbol(symbol).map(|spec| spec.dim),
                    _ => None,
                }
            }
            _ => None,
        };
        let (a, b) = match (unit_dimension(left), unit_dimension(right)) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) if matches!(right, Shape::Numeric(_)) => (a, UnitDim::NONE),
            (None, Some(b)) if matches!(left, Shape::Numeric(_)) => (UnitDim::NONE, b),
            _ => return Ok(None),
        };
        let dim=if matches!(op,"+"|"-") {
            if a!=b {return Ok(Some(Shape::Unknown(site)));} a
        } else {
            let mut exponents=[0;UnitDim::AXIS_COUNT];
            for ((result,a),b) in exponents.iter_mut().zip(a.exponents()).zip(b.exponents()) {
                *result=if op=="*" {a.checked_add(b)} else {a.checked_sub(b)}
                    .ok_or_else(||self.failure(site,"기존 단위 차원 표현 범위를 벗어났습니다"))?;
            }
            UnitDim::from_exponents(exponents)
        };
        if matches!(left, Shape::Binary64Unit(_)) || matches!(right, Shape::Binary64Unit(_))
            || [left, right].iter().any(|shape| matches!(shape, Shape::Numeric(v)
                if self.graph.explicit_kind(*v) == Some(NumericKind::Binary64)))
        {
            if dim.is_dimensionless() {
                self.declared(&NumericKind::Binary64.type_ref(), site).map(Some)
            } else {
                Ok(Some(Shape::Binary64Unit(dim)))
            }
        } else if matches!(left, Shape::ExactUnit(_)) || matches!(right, Shape::ExactUnit(_)) {
            if dim.is_dimensionless() {
                self.declared(&NumericKind::Rational.type_ref(), site).map(Some)
            } else {
                Ok(Some(Shape::ExactUnit(dim)))
            }
        } else {
            self.unit_result(dim,site).map(Some)
        }
    }

    fn tensor_selection(&mut self,element:&TypeRef,shape:&[u64],selectors:&[ddonirang_lang::TensorAxisSelector],site:NodeId)->Result<Shape,String> {
        use ddonirang_lang::TensorAxisSelector as S;
        if selectors.len()>shape.len() {return Ok(Shape::Unknown(site));}
        let mut result=Vec::new();
        for (axis,&length) in shape.iter().enumerate() {match selectors.get(axis) {
            Some(S::Index(_))=>{},
            Some(S::Range{start,end}) if start<=end && *end<=length=>result.push(end-start),
            Some(S::Range{..})=>return Ok(Shape::Unknown(site)),
            Some(S::Full)|None=>result.push(length),
        }}
        if result.is_empty() {self.declared(element,site)}
        else {Ok(Shape::Declared(TypeRef::Tensor{element:Box::new(element.clone()),shape:result}))}
    }

    fn analyze_callable(&mut self,seed:&SeedDef,actuals:Option<&[(NodeId,Shape)]>,call_site:Option<NodeId>) -> Result<Shape,String> {
        // Body projection recursively retains expression and statement frames.
        // Bound unresolved dependencies before entering another body. Already
        // active recursive calls use their declared result and do not expand.
        // Temporary stack protection, not a language or project size grade.
        // The 16 MiB reserve and the previously measured ~325 KiB per active analysis
        // body bound this 44-body emergency limit; result writes have separate scratch.
        const MAX_STATIC_CALL_DEPTH: usize = 44;
        if self.active_callables.len() >= MAX_STATIC_CALL_DEPTH
            && !self.analyzed_callables.contains(&seed.id)
            && !self.active_callables.contains(&seed.id)
        {
            let message = format!(
                "실행 전 함수 본문 검사에서 활성 호출 깊이 {}가 보호 한도({MAX_STATIC_CALL_DEPTH})를 넘었습니다. 호출 사슬을 나누어 주세요.", self.active_callables.len() + 1
            );
            return Err(self.located_source_failure(call_site.unwrap_or(seed.id), "E_STATIC_CALL_DEPTH_LIMIT", message));
        }
        let mut scope=self.callable_globals.clone();
        for (index,pin) in seed.params.iter().enumerate() {
            let owner=BindingOwner{scope:seed.id,declaration:pin.id};
            let actual=actuals.and_then(|items|items.get(index));
            let shape=if let Some(shape)=self.bindings.get(&owner) {shape.clone()}
                else if matches!(&pin.type_ref,TypeRef::Named(name) if name=="차림") {
                    match actual.map(|(_,shape)|shape) {
                        Some(shape @ (Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::CollectionFlow(_)|Shape::BagPreview(_)))=>self.collection_binding(owner,shape.clone()),
                        Some(Shape::Declared(kind @ TypeRef::Applied{..}))=>Shape::Declared(kind.clone()),
                        _=>self.declared(&pin.type_ref,pin.id)?,
                    }
                }else if matches!(&pin.type_ref,TypeRef::Named(name) if name=="묶음")
                    && matches!(actual.map(|(_,shape)|shape),Some(Shape::EquationRelation)) {
                    Shape::EquationRelation
                }else{self.declared(&pin.type_ref,pin.id)?};
            if let Some((site,actual))=actual {self.same_shape(&shape,actual,*site)?;}
            self.bindings.insert(owner,shape.clone());
            self.lexical_locals.insert(owner);
            scope.insert(pin.pin_name.clone(),(owner,shape));
        }
        if !self.analyzed_callables.contains(&seed.id) && self.active_callables.insert(seed.id) {
            self.active_result_owners.insert(seed.id);
            if let Some(body)=&seed.body {
                let old=self.sums.clone();let result=self.statements(seed.id,&mut scope,&body.stmts,Some(seed));
                self.sums=old;result?;
            } else if let Some(body)=self.program.origin.piecewise_definitions.get(&seed.id).cloned() {
                let result_type=seed.result_type.as_ref().ok_or_else(||self.failure(seed.id,"조건별의 실제 결과씨가 없습니다"))?;
                let expected=self.declared(result_type,seed.id)?;
                self.callable_returns.insert(seed.id,expected.clone());
                self.piecewise_condition_shapes(seed.id,&mut scope,&body.domain,&expected)?;
                for row in &body.rows {
                    self.piecewise_condition_shapes(seed.id,&mut scope,&row.condition,&expected)?;
                    let actual=self.expression(seed.id,&mut scope,&row.value)?;
                    self.same_shape(&expected,&actual,row.value.id)?;
                    self.record_result_write(seed.id, row.value.id, &row.value, false);
                }
            }
            self.active_result_owners.remove(&seed.id);
            self.active_callables.remove(&seed.id);
            self.analyzed_callables.insert(seed.id);
        }
        // An explicit result owner is the callable contract. A coarse body
        // supplier (for example a legacy collection operation) must not erase
        // it at the call site. The body still passes callable_return checks
        // and the existing runtime result gate; no runtime shape issues a type.
        if let Some(kind)=seed.result_type.as_ref().filter(|kind|has_concrete_numeric_element_owner(kind)||matches!(kind,TypeRef::Function{..})) {
            return self.declared(kind,seed.id);
        }
        if let Some(shape)=self.callable_returns.get(&seed.id) {return Ok(shape.clone());}
        if let Some(kind)=&seed.result_type {self.declared(kind,seed.id)}else{Ok(Shape::Unknown(seed.id))}
    }

    fn piecewise_condition_shapes(&mut self, owner:NodeId, scope:&mut Scope,
        condition:&ddonirang_lang::PiecewiseCondition, expected:&Shape)->Result<(),String> {
        use ddonirang_lang::PiecewiseCondition as C;
        match condition {
            C::ExplicitEmpty(_)=>Ok(()),
            C::Relations{terms,..}=>{
                for term in terms {
                    let actual=self.expression(owner,scope,term)?;
                    self.same_shape(expected,&actual,term.id)?;
                }
                Ok(())
            }
            C::And(a,b)|C::Or(a,b)=>{
                self.piecewise_condition_shapes(owner,scope,a,expected)?;
                self.piecewise_condition_shapes(owner,scope,b,expected)
            }
            C::Not(a)=>self.piecewise_condition_shapes(owner,scope,a,expected),
        }
    }

    fn value_use(
        &mut self, expected: &Shape, actual: &Shape, site: NodeId, value_site: NodeId,
    ) -> Result<Shape, String> {
        // RD-083 is one direction at a scalar use. Keep the producer's
        // independently issued kind out of the destination's equality group.
        if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            if let (Shape::Numeric(to), Shape::Numeric(from)) = (expected, actual) {
                match (self.graph.explicit_kind(*to), self.graph.explicit_kind(*from)) {
                    (Some(NumericKind::Rational), Some(NumericKind::Integer))
                        if self.issued_numeric_variables.contains(&from.0) =>
                    {
                        self.integer_widenings.insert(value_site);
                        return Ok(expected.clone());
                    }
                    (Some(NumericKind::Integer), Some(NumericKind::Rational)) => {
                        return Err(self.located_type_failure(
                            value_site,
                            "나눔수를 바른수로 암묵 변환할 수 없습니다",
                        ));
                    }
                    _ => {}
                }
            }
        }
        self.same_shape(expected, actual, site)?;
        Ok(actual.clone())
    }

    fn record_result_write(&mut self, definition: NodeId, write: NodeId, value: &Expr, conditional: bool) {
        self.result_writes.insert(write, StorageResultWrite {
            definition, value: value.id, variable: matches!(value.kind, ExprKind::Var(_)), conditional,
        });
    }

    fn callable_return(
        &mut self, seed: &SeedDef, actual: &Shape, site: NodeId, value_site: NodeId,
    ) -> Result<(), String> {
        let supplied = if let Some(kind)=&seed.result_type {
            let expected=self.declared(kind,seed.id)?;
            self.value_use(&expected,actual,site,value_site)?
        } else {
            actual.clone()
        };
        if let Some(previous)=self.callable_returns.get(&seed.id).cloned() {self.same_shape(&previous,&supplied,site)?;}
        else {self.callable_returns.insert(seed.id,supplied);}
        Ok(())
    }
    fn declaration_item(&mut self, scope_id:NodeId, scope:&mut Scope, item:&ddonirang_lang::DeclItem) -> Result<(),String> {
        let actual=item.value.as_ref().map(|value|self.expression(scope_id,scope,value)).transpose()?;
        let source_collection=matches!(&item.type_ref,TypeRef::Named(name) if name=="차림")
            && actual.as_ref().is_some_and(source_collection_owner);
        let mut shape=if matches!(item.type_ref,TypeRef::Infer) {actual.unwrap_or(Shape::Unknown(item.id))}
            else {
                let expected=self.declared(&item.type_ref,item.id)?;
                if let (Some(value), Some(actual)) = (&item.value, &actual) {
                    self.value_use(&expected, actual, item.id, value.id)?;
                }
                if source_collection {actual.unwrap()}else{expected}
            };
        let owner=scope.get(&item.name).filter(|(owner,_)|owner.declaration==item.id).map(|(owner,_)|*owner)
            .unwrap_or(BindingOwner{scope:scope_id,declaration:item.id});
        if matches!(item.type_ref,TypeRef::Infer) || source_collection {shape=self.collection_binding(owner,shape);}
        if matches!(item.type_ref,TypeRef::Infer) && matches!(&shape,Shape::Declared(TypeRef::Named(name)) if name=="없음") {
            self.inferred_absences.insert(owner);
        }
        if item.value.as_ref().is_some_and(|value| self.selected_nominal_field_sites.contains(&value.id)) {
            self.selected_nominal_field_bindings.insert(owner);
        }
        self.bindings.insert(owner,shape.clone());scope.insert(item.name.clone(),(owner,shape));
        Ok(())
    }
    fn state_spec_failure(&self, error:crate::state_machine_binding::BindingError)->String {
        let message = format!("{}: {}; 원문 {}..{}",error.code,error.message,error.span.start,error.span.end);
        if let Some(failures) = self.function_failures {
            failures.borrow_mut().insert(message.clone(), crate::preprocess::ExecutionDiagnostic {
                code:error.code, message:message.clone(), source_path:self.program.origin.file_path.clone(),
                span:Some((error.span.start,error.span.end)), phase:"source_type_check", cause:None,
                offending_field:None, expected:None, actual:None,
            });
        }
        message
    }

    fn located_type_failure(&self,site:NodeId,reason:&str)->String{
        self.located_source_failure(site, "E_TYPE_MISMATCH", self.failure(site, reason))
    }

    fn located_source_failure(&self, site: NodeId, code: &'static str, message: String) -> String {
        if let Some(failures)=self.function_failures{
            let span=self.source_sites.get(&site).or_else(||self.program.origin.node_spans.get(&site)).copied();
            failures.borrow_mut().insert(message.clone(),crate::preprocess::ExecutionDiagnostic{
                code,message:message.clone(),source_path:self.program.origin.file_path.clone(),
                span:span.map(|span|(span.start,span.end)),phase:"source_type_check",cause:None,
                offending_field:None,expected:None,actual:None,
            });
        }
        message
    }
    /// A failed numeric operand can be an unresolved source name. Report the
    /// existing binding fact at its spelling, before a downstream consumer
    /// (such as an authored view) rechecks the failed numeric projection.
    fn unresolved_operand_failure(&self, operands: &[&Shape]) -> Option<String> {
        use ddonirang_lang::name_resolution::{BindingState, Issue};
        let facts = self.program.origin.name_resolution()?;
        let usage = operands.iter().filter_map(|operand| {
            let Shape::Unknown(node) = operand else { return None; };
            let failed = facts.uses().iter().find(|usage| usage.node() == *node
                && matches!(usage.state(),BindingState::Unresolved(Issue::UnknownName)))?;
            // An earlier read of the same undeclared spelling may not have
            // needed a numeric type yet. Keep the first unresolved use.
            facts.uses().iter().filter(|usage| usage.spelling() == failed.spelling()
                && matches!(usage.state(),BindingState::Unresolved(Issue::UnknownName)))
                .min_by_key(|usage| usage.name_span().start)
        }).min_by_key(|usage| usage.name_span().start)?;
        let span = usage.name_span();
        let message = format!("E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: {}",usage.spelling());
        let failure = format!("{message} (원문 {}..{})",span.start,span.end);
        if let Some(failures) = self.function_failures {
            failures.borrow_mut().insert(failure.clone(),crate::preprocess::ExecutionDiagnostic {
                code:"E_CHECK_UNKNOWN_NAME",message,source_path:self.program.origin.file_path.clone(),
                span:Some((span.start,span.end)),phase:"source_type_check",cause:None,
                offending_field:Some(usage.spelling().to_owned()),expected:None,actual:None,
            });
        }
        Some(failure)
    }

    fn failure(&self, site: NodeId, reason: &str) -> String {
        let span = self.source_sites.get(&site).or_else(||self.program.origin.node_spans.get(&site)).copied()
            .or_else(||self.program.items.iter().find_map(|TopLevelItem::SeedDef(seed)|(seed.id==site).then_some(seed.span)));
        let source=span.and_then(|span|self.program.origin.source.get(span.start..span.end)).unwrap_or("");
        format!("E_TYPE_MISMATCH: 수 종류의 정적 공급을 확정할 수 없습니다: {reason} ({}:{:?}; 노드={site}; 원문={source:?})",
            self.program.origin.file_path, span)
    }

    fn contains_function_shape(&self, root:&Shape)->bool {
        let mut pending=vec![root.clone()];let mut flows=BTreeSet::new();
        while let Some(shape)=pending.pop() {
            // Inspect authored function kinds directly; do not finish or
            // repeatedly reconstruct a deep numeric/container type here.
            if let Shape::Declared(kind)=&shape {
                let mut kinds=vec![kind];
                while let Some(kind)=kinds.pop() {match kind {
                    TypeRef::Function{..}=>return true,
                    TypeRef::Tuple(items)|TypeRef::Applied{args:items,..}=>kinds.extend(items),
                    TypeRef::Tensor{element,..}=>kinds.push(element),_=>{},
                }}
            }
            match &shape {
                Shape::Tuple(items)|Shape::Collection(items)|Shape::CollectionSlice(items)|Shape::SelectionCandidates(items)=>pending.extend(items.iter().cloned()),
                Shape::CollectionFlow(owner)|Shape::BagPreview(owner) if flows.insert(owner.0)=>{
                    if let Some(items)=self.source_selections(&shape,None,&mut BTreeSet::new()){pending.extend(items);}
                },_=>{},
            }
        }
        false
    }

    fn source_shape_label(&self,shape:&Shape)->String {
        match shape {
            Shape::Numeric(variable)=>self.graph.explicit_kind(*variable).map(|kind|format!("{:?}",kind.type_ref())).unwrap_or_else(||"미결 수 제약".into()),
            Shape::Declared(TypeRef::Named(name))=>format!("선언씨 {name}"),
            Shape::Declared(TypeRef::Applied{name,..})=>format!("적용씨 {name}"),
            Shape::Unknown(site)=>format!("미공급 원문 노드 {site}"),
            Shape::Tuple(_)=>"위치형".into(),Shape::Collection(_)|Shape::CollectionSlice(_)=>"차림".into(),
            _=>"복합 원문 공급".into(),
        }
    }

    fn nominal_value_owner(&self, kind: &TypeRef) -> Option<NodeId> {
        let TypeRef::Named(name) = kind else { return None; };
        let mut declarations = self.program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)| {
            (seed.canonical_name == *name
                && seed.seed_kind == ddonirang_lang::SeedKind::Schema(ddonirang_lang::SchemaCategory::NominalValue))
                .then_some(seed.id)
        });
        let owner = declarations.next()?;
        declarations.next().is_none().then_some(owner)
    }

    // Infer only from actual nominal element declarations. The selection
    // equality retained by the caller rechecks every source after collection
    // flow has been collected, including later writes to the input 차림.
    fn selected_nominal_field(&self, target: &Shape, field: &str) -> Option<(TypeRef, TypeRef)> {
        let candidates = match target {
            Shape::SelectionCandidates(items) => items.to_vec(),
            Shape::DeferredSelection { target, index } => self.source_selections(target, *index, &mut BTreeSet::new())?,
            _ => return None,
        };
        let Shape::Declared(kind @ TypeRef::Named(name)) = candidates.first()? else { return None; };
        self.nominal_value_owner(kind)?;
        if !candidates.iter().skip(1).all(|candidate| matches!(candidate,
            Shape::Declared(candidate_kind) if candidate_kind == kind)) {
            return None;
        }
        Some((kind.clone(), self.nominal_fields.get(name)?.get(field)?.clone()))
    }

    fn declared(&mut self, kind: &TypeRef, site: NodeId) -> Result<Shape, String> {
        if let TypeRef::Tuple(items) = kind {
            return Ok(Shape::Tuple(items.iter().map(|item|self.declared(item,site)).collect::<Result<Vec<_>,_>>()?.into()));
        }
        if let Some(kind) = NumericKind::from_type(kind) {
            let variable = self.graph.variable(DefaultPreference::Integer);
            self.graph.require(variable, kind, site)?;
            self.issued_numeric_variables.insert(variable.0);
            Ok(Shape::Numeric(variable))
        } else if matches!(kind, TypeRef::Infer) { Ok(Shape::Unknown(site)) }
        else if matches!(kind,TypeRef::Named(name) if name=="무작위가방") {Ok(Shape::Bag(self.bags.variable(None)))}
        else { Ok(Shape::Declared(kind.clone())) }
    }

    fn consume_conditional(&mut self,shape:Shape,site:NodeId)->Result<Shape,String> {
        if matches!(shape,Shape::ConditionalScalar{..}|Shape::SelectionCandidates(_)|Shape::BagElement(_)|Shape::BagOperation(_)|Shape::DeferredSelection{..}) {
            // A statically selected position transports that source token's
            // existing constraints, not a guessed homogeneous collection T.
            // Keep the deferred proof too, so later incoming sources cannot
            // be hidden by this early/cached positional read.
            if let Shape::DeferredSelection{target,index:Some(index)}=&shape {
                if let Some(values)=self.source_selections(target,Some(*index),&mut BTreeSet::new()) {
                    if let Some(Shape::Numeric(variable))=values.first() {
                        if values.iter().all(|value|matches!(value,Shape::Numeric(other) if other.0==variable.0)) {
                            let result=*variable;self.consumed_conditionals.push((site,shape,result));return Ok(Shape::Numeric(result));
                        }
                    }
                }
            }
            let result=self.graph.variable(DefaultPreference::Integer);
            self.consumed_conditionals.push((site,shape,result));
            Ok(Shape::Numeric(result))
        }else{Ok(shape)}
    }

    fn same_shape(&mut self, left: &Shape, right: &Shape, site: NodeId) -> Result<(), String> {
        // An ordinary declared collection pin constrains the actual source
        // elements through aliases just as it constrains a direct literal.
        // This is not a selected result or an opaque collection signature:
        // source_selections refuses those owners rather than inventing T.
        if let (Shape::Declared(TypeRef::Applied{name,args}),Shape::CollectionFlow(_))=(left,right) {
            if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림" && args.len()==1 {
                if let Some(items)=self.source_selections(right,None,&mut BTreeSet::new()) {
                    for item in items {
                        let expected=self.declared(&args[0],site)?;
                        self.same_shape(&expected,&item,site)?;
                    }
                    return Ok(());
                }
            }
        }
        // A selection may produce a collection, not only a scalar number.
        // Compare independently resolved owners without letting a consumer
        // expectation change the possible source elements.
        if matches!(left,Shape::SelectionCandidates(_)|Shape::DeferredSelection{..}) || matches!(right,Shape::SelectionCandidates(_)|Shape::DeferredSelection{..}) {
            let other=if matches!(left,Shape::SelectionCandidates(_)|Shape::DeferredSelection{..}) {right}else{left};
            if !matches!(other,Shape::Numeric(_)|Shape::ConditionalScalar{..}|Shape::BagElement(_)|Shape::BagOperation(_)) {
                self.selection_equalities.push((site,left.clone(),right.clone()));return Ok(());
            }
        }
        // Bag evidence unifies possible source inputs only. It never connects
        // a result consumer's numeric variable back to the candidate literals.
        match (left,right) {
            (Shape::CollectionFlow(a),Shape::CollectionFlow(b)|Shape::BagPreview(b))|(Shape::BagPreview(a),Shape::CollectionFlow(b))=>{
                self.bags.join(*a,*b);return Ok(());
            }
            (Shape::CollectionFlow(a),actual)=>{
                let root=self.bags.root(*a);self.bags.nodes[root].seeds.push(actual.clone());return Ok(());
            }
            (Shape::Bag(a),Shape::Bag(b))|(Shape::BagDraw(a),Shape::BagDraw(b))|(Shape::BagPreview(a),Shape::BagPreview(b))=>{
                self.bags.join(*a,*b);return Ok(());
            }
            (Shape::BagPreview(a),actual @ (Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::Declared(TypeRef::Applied{..})))=>{
                let root=self.bags.root(*a);self.bags.nodes[root].seeds.push(actual.clone());return Ok(());
            }
            (Shape::Bag(a)|Shape::BagDraw(a)|Shape::BagPreview(a),_)=>{self.bags.reject(*a);return Ok(());}
            _=>{},
        }
        if matches!((left,right),(Shape::BagElement(_)|Shape::BagOperation(_)|Shape::DeferredSelection{..},Shape::Numeric(_)|Shape::BagElement(_)|Shape::BagOperation(_)|Shape::DeferredSelection{..})|(Shape::Numeric(_),Shape::BagElement(_)|Shape::BagOperation(_)|Shape::DeferredSelection{..})) {
            let left=self.consume_conditional(left.clone(),site)?;let right=self.consume_conditional(right.clone(),site)?;
            return self.same_shape(&left,&right,site);
        }
        if matches!((left,right),(Shape::ConditionalScalar{..}|Shape::SelectionCandidates(_),Shape::Numeric(_)|Shape::ConditionalScalar{..}|Shape::SelectionCandidates(_))
            |(Shape::Numeric(_),Shape::ConditionalScalar{..}|Shape::SelectionCandidates(_))) {
            let left=self.consume_conditional(left.clone(),site)?;
            let right=self.consume_conditional(right.clone(),site)?;
            return self.same_shape(&left,&right,site);
        }
        match (left, right) {
            (Shape::T24PairResult(a), Shape::T24PairResult(b)) | (Shape::T24PairRecord(a), Shape::T24PairRecord(b)) if a == b => Ok(()),
            (Shape::T24PairResult(_)|Shape::T24PairRecord(_), _) => Err(self.failure(site,"통계 묶음의 고정 필드 씨가 다른 공급으로 바뀔 수 없습니다")),
            (Shape::EquationRelation,Shape::EquationRelation)=>Ok(()),
            (Shape::EquationRelation,_)=>Err(self.located_type_failure(site,"방정식 생성자의 실제 원문 결속이 다른 호출/대입에서 보존되지 않습니다")),
            (Shape::EquationSolution,Shape::EquationSolution) | (Shape::EquationAnswer,Shape::EquationAnswer)
                | (Shape::EquationInputs,Shape::EquationInputs)=>Ok(()),
            (Shape::EquationSolution|Shape::EquationAnswer|Shape::EquationInputs,_)=>Err(self.failure(site,"풀이 결과의 실제 원문 공급자가 다른 대입에서 보존되지 않습니다")),
            (Shape::FormulaResult(a),Shape::FormulaResult(b))=>self.graph.same(*a,*b),
            (Shape::FormulaResult(a),Shape::Numeric(b)) | (Shape::Numeric(b),Shape::FormulaResult(a))
                if self.graph.explicit_kind(*b)==Some(NumericKind::Rational)=>self.graph.require(*a,NumericKind::Rational,site),
            (Shape::Declared(TypeRef::Named(name)), Shape::Numeric(variable)) if name == "정확수" => {
                self.graph.restrict(*variable, NumericKind::Integer.bit() | NumericKind::Rational.bit(), site)?;
                Ok(())
            }
            (Shape::Numeric(_), Shape::Declared(TypeRef::Named(name))) if name == "정확수" =>
                Err(self.failure(site, "정확수를 바른수나 나눔수로 쓰려면 명시적으로 변환해야 합니다")),
            // Non-numeric category/pin failures retain the existing checker
            // and runtime's structured diagnostic/atomicity contract. A
            // successful declared value must still pass that owner's gate.
            (Shape::Numeric(_),Shape::Declared(_)|Shape::Unit(_)|Shape::ExactUnit(_)|Shape::Binary64Unit(_))
            | (Shape::Declared(_)|Shape::Unit(_)|Shape::ExactUnit(_)|Shape::Binary64Unit(_),Shape::Numeric(_))=>Ok(()),
            (Shape::Numeric(a), Shape::Numeric(b)) => self.graph.same(*a, *b),
            (Shape::Tuple(a), Shape::Tuple(b)) if a.len() == b.len() => {
                for (a, b) in a.iter().zip(b.iter()) { self.same_shape(a, b, site)?; } Ok(())
            }
            (Shape::Declared(a), Shape::Declared(b)) if a == b => Ok(()),
            (Shape::Declared(TypeRef::Applied{name:left,args:from}),
             Shape::Declared(TypeRef::Applied{name:right,args:to}))
                if ddonirang_lang::stdlib::canonicalize_type_alias(left) == "차림"
                    && ddonirang_lang::stdlib::canonicalize_type_alias(right) == "차림"
                    && from.len() == 1 && to.len() == 1
                    && matches!((NumericKind::from_type(&from[0]), NumericKind::from_type(&to[0])),
                        (Some(NumericKind::Integer), Some(NumericKind::Rational))
                        | (Some(NumericKind::Rational), Some(NumericKind::Integer))) =>
                Err(self.failure(site, "차림 전체는 원소의 정확 수 씨를 암묵적으로 바꿀 수 없습니다")),
            (Shape::Declared(TypeRef::Applied{name,args}),Shape::Collection(items))
                if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림" && args.len()==1 => {
                for item in items.iter() {
                    let expected=self.declared(&args[0],site)?;
                    self.same_shape(&expected,item,site)?;
                }
                Ok(())
            }
            (Shape::Collection(a), Shape::Collection(b)) => {
                for (a,b) in a.iter().zip(b.iter()) {self.same_shape(a,b,site)?;} Ok(())
            }
            (Shape::Numeric(_), Shape::Unknown(source)) | (Shape::Unknown(source), Shape::Numeric(_)) =>
                Err(self.unresolved_operand_failure(&[left,right]).unwrap_or_else(||
                    self.failure(*source, &format!("수 피연산자 원문 노드 {source}의 owner가 없습니다")))),
            (Shape::Numeric(_), _) | (_, Shape::Numeric(_)) => Err(self.failure(site, "서로 다른 정적 수/값 씨입니다")),
            _ => Ok(()),
        }
    }

    fn finish_shape(&self, shape: &Shape) -> Option<TypeRef> {
        Self::finish_shape_in(shape,&self.graph,&self.bags)
    }
    fn finish_shape_in(shape:&Shape,graph:&NumericConstraints,bags:&BagConstraints)->Option<TypeRef> {
        Self::finish_shape_inner(shape,graph,bags,&mut BTreeSet::new())
    }
    // The optional mean has a scalar result only when every reachable
    // source collection is known to be nonempty. A declared element type,
    // slice or opaque collection producer does not establish that fact.
    fn source_collection_nonempty(
        shape: &Shape,
        bags: &BagConstraints,
        active: &mut BTreeSet<usize>,
    ) -> bool {
        match shape {
            Shape::Collection(items) => !items.is_empty(),
            Shape::CollectionFlow(owner) => {
                let root = bags.root(*owner);
                let node = &bags.nodes[root];
                if node.unknown || node.collection_signature || node.seeds.is_empty() || !active.insert(root) {
                    return false;
                }
                let known = node.seeds.iter().all(|seed| Self::source_collection_nonempty(seed, bags, active));
                active.remove(&root);
                known
            }
            _ => false,
        }
    }

    // A result consumer cannot manufacture the unit of its collection input.
    // Every known source must contain at least one item of the same exact dimension.
    fn exact_unit_collection_dimension(&self, input: &Shape) -> Option<ddonirang_core::UnitDim> {
        if !Self::source_collection_nonempty(input, &self.bags, &mut BTreeSet::new()) {
            return None;
        }
        let values = self.source_selections(input, None, &mut BTreeSet::new())?;
        let Shape::ExactUnit(dimension) = values.first()? else { return None; };
        values.iter().all(|value| matches!(value, Shape::ExactUnit(other) if other == dimension))
            .then_some(*dimension)
    }

    fn exact_quantity_dimension(&self, shape: &Shape) -> Option<ddonirang_core::UnitDim> {
        use ddonirang_core::{UnitDim, units::unit_spec_from_symbol};
        match shape {
            Shape::Declared(TypeRef::Named(name)) if name == "정확수" => Some(UnitDim::NONE),
            Shape::Declared(TypeRef::Named(name)) if name.starts_with("정확수@") =>
                name.split_once('@').and_then(|(_, unit)| unit_spec_from_symbol(unit).map(|spec| spec.dim).or_else(|| UnitDim::parse_canonical(unit))),
            Shape::Declared(TypeRef::Applied { name, args }) if name == "정확수" && args.len() == 1 => {
                let TypeRef::Named(unit) = &args[0] else { return None; };
                unit_spec_from_symbol(unit).map(|spec| spec.dim).or_else(|| UnitDim::parse_canonical(unit))
            }
            _ => None,
        }
    }

    fn exact_operand_dimension(&mut self, shape: &Shape, site: NodeId) -> Result<ddonirang_core::UnitDim, String> {
        use ddonirang_core::UnitDim;
        if let Some(dim) = self.exact_quantity_dimension(shape) { return Ok(dim); }
        match shape {
            Shape::ExactUnit(dim) => Ok(*dim),
            Shape::Numeric(variable) => {
                self.graph.restrict(*variable, NumericKind::Integer.bit() | NumericKind::Rational.bit(), site)?;
                Ok(UnitDim::NONE)
            }
            _ => Err(self.failure(site, "정확수 연산에는 정확한 수 또는 정확한 단위량이 필요합니다")),
        }
    }

    fn t24_column_shapes(&self, shape: &Shape, active: &mut BTreeSet<usize>) -> Option<Vec<Shape>> {
        match shape {
            Shape::Collection(items) | Shape::CollectionSlice(items) => Some(items.to_vec()),
            Shape::Declared(TypeRef::Applied { name, args }) if name == "차림" && args.len() == 1 =>
                Some(vec![Shape::Declared(args[0].clone())]),
            Shape::CollectionFlow(owner) => {
                let root = self.bags.root(*owner);
                let node = &self.bags.nodes[root];
                if node.unknown || node.seeds.is_empty() || !active.insert(root) { return None; }
                let result = node.seeds.iter().map(|seed| self.t24_column_shapes(seed, active))
                    .collect::<Option<Vec<_>>>().map(|rows| rows.into_iter().flatten().collect());
                active.remove(&root);
                result
            }
            _ => self.source_selections_for(shape, None, active, true),
        }
    }

    fn t24_column_dimension(&mut self, shape: &Shape, site: NodeId) -> Result<ddonirang_core::UnitDim, String> {
        use ddonirang_core::{UnitDim, units::unit_spec_from_symbol};
        let values = self.t24_column_shapes(shape, &mut BTreeSet::new())
            .ok_or_else(|| self.failure(site, "통계 자료의 원소 씨와 단위를 확인할 수 없습니다. 정확한 수의 차림을 넘겨 주세요"))?;
        let mut dimension = None;
        for item in &values {
            let dim = match item {
                Shape::Declared(kind) if matches!(NumericKind::from_type(kind), Some(NumericKind::Integer | NumericKind::Rational)) => UnitDim::NONE,
                Shape::Declared(TypeRef::Named(name)) if name.starts_with("수@") => {
                    let unit = name.strip_prefix("수@").expect("checked prefix");
                    unit_spec_from_symbol(unit).map(|spec| spec.dim).or_else(|| UnitDim::parse_canonical(unit))
                        .ok_or_else(|| self.failure(site, "통계 자료의 단위를 확인할 수 없습니다"))?
                }
                _ => self.exact_operand_dimension(item, site)?,
            };
            if dimension.is_some_and(|previous| previous != dim) {
                return Err(self.failure(site, "통계 자료 한 열의 단위 차원이 다릅니다"));
            }
            dimension = Some(dim);
        }
        Ok(dimension.unwrap_or(UnitDim::NONE))
    }

    fn t24_result_shape(&mut self, name: &str, actuals: &[Shape], site: NodeId) -> Result<Shape, String> {
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        use ddonirang_core::{UnitDim, exact_number::exact_number_type_name};
        let arity = if matches!(name, builtin::표본분산 | builtin::표준편차 | builtin::표준편차셈수) { 1 } else { 2 };
        if actuals.len() != arity { return Err(self.failure(site, "통계 호출의 필수 자료 받는자리 수가 다릅니다")); }
        let mut dimensions = Vec::with_capacity(arity);
        for input in actuals {
            let dim = self.t24_column_dimension(input, site)?;
            self.t24_proofs.push((site, input.clone(), dim));
            dimensions.push(dim);
        }
        let dim = dimensions[0];
        let quantity_type = |base: &str, dim: UnitDim| if dim.is_dimensionless() { base.into() }
            else { format!("{base}@{}", dim.format()) };
        let value_type = match name {
            builtin::표본분산 => {
                let variance_dim = dim.checked_combine(dim, false).ok_or_else(|| self.failure(site, "표본분산 단위 지수 범위를 넘었습니다"))?;
                if variance_dim.is_dimensionless() { "나눔수".into() } else { quantity_type("수", variance_dim) }
            }
            builtin::표준편차 => exact_number_type_name(dim),
            builtin::표준편차셈수 => quantity_type("8셈수", dim),
            builtin::상관계수 => "정확수".into(),
            builtin::상관계수셈수 => "8셈수".into(),
            builtin::짝자료통계 | builtin::짝자료통계셈수 => "묶음".into(),
            _ => unreachable!("registered T24 name"),
        };
        let result = TypeRef::Applied { name: "맺음".into(), args: vec![TypeRef::Named(value_type), TypeRef::Named("글".into())] };
        let pair_fields = if matches!(name, builtin::짝자료통계 | builtin::짝자료통계셈수) {
            let approximate = name == builtin::짝자료통계셈수;
            let mut fields = BTreeMap::new();
            for (prefix, dimension) in [("왼", dimensions[0]), ("오른", dimensions[1])] {
                let square = dimension.checked_combine(dimension, false)
                    .ok_or_else(|| self.failure(site, "표본분산 단위 지수 범위를 넘었습니다"))?;
                let variance = if square.is_dimensionless() { "나눔수".into() } else { quantity_type("수", square) };
                fields.insert(format!("{prefix}표본분산"), TypeRef::Named(variance));
                let deviation = if approximate { quantity_type("8셈수", dimension) } else { exact_number_type_name(dimension) };
                fields.insert(format!("{prefix}표준편차"), TypeRef::Named(deviation));
            }
            fields.insert("상관계수".into(), TypeRef::Named(if approximate { "8셈수".into() } else { "정확수".into() }));
            Some(fields)
        } else { None };
        let shape = pair_fields.as_ref().map(|fields| Shape::T24PairResult(Arc::new(fields.clone())))
            .unwrap_or_else(|| Shape::Declared(result.clone()));
        let plan = T24CallPlan { dimensions, result, pair_fields };
        if self.t24_calls.get(&site).is_some_and(|old| old != &plan) {
            return Err(self.failure(site, "통계 호출의 결과 씨가 실행 문맥마다 달라집니다"));
        }
        self.t24_calls.insert(site, plan);
        Ok(shape)
    }

    fn exact_unit_collection_result(&mut self, input: &Shape, site: NodeId) -> Option<Shape> {
        let dimension = self.exact_unit_collection_dimension(input)?;
        if dimension.is_dimensionless() { return None; }
        // CollectionFlow can acquire additional source candidates later in compilation.
        self.exact_unit_collection_proofs.push((site, input.clone(), dimension));
        Some(Shape::ExactUnit(dimension))
    }

    fn finish_shape_inner(shape:&Shape,graph:&NumericConstraints,bags:&BagConstraints,active:&mut BTreeSet<usize>)->Option<TypeRef> {
        match shape {
            Shape::DeferredSelection{target,index}=>{
                if let Shape::CollectionFlow(owner)=target.as_ref() {
                    let root=bags.root(*owner);let node=&bags.nodes[root];
                    if let Some(variable)=index.and_then(|index|bags.static_numeric.get(&StaticNumericProjection::Position(root,index))) {return Some(graph.resolved(*variable).type_ref());}
                    if node.collection_signature {return Self::finish_shape_inner(&Shape::BagElement(*owner),graph,bags,active);}
                    if node.unknown || node.seeds.is_empty() || !active.insert(root) {return None;}
                    let mut resolved=None;let mut valid=true;
                    for seed in &node.seeds {
                        let candidate=Self::finish_selected(seed,*index,graph,bags,active);
                        match candidate {Some(kind) if resolved.as_ref().is_none_or(|previous|previous==&kind)=>resolved=Some(kind),_=>{valid=false;break;}}
                    }
                    active.remove(&root);return if valid {resolved}else{None};
                }
                Self::finish_selected(target,*index,graph,bags,active)
            }
            Shape::CollectionFlow(owner)=>Self::finish_shape_inner(&Shape::BagPreview(*owner),graph,bags,active),
            Shape::CollectionRangeElement(owner)=>{
                let key=StaticNumericProjection::CollectionElement(bags.root(*owner));
                match bags.static_numeric.get(&key) {
                    Some(variable)=>Some(graph.resolved(*variable).type_ref()),
                    None=>Self::finish_shape_inner(&Shape::BagElement(*owner),graph,bags,active),
                }
            },
            Shape::BagOperation(index)=>{
                if let Some(variable)=bags.static_numeric.get(&StaticNumericProjection::Operation(*index)) {return Some(graph.resolved(*variable).type_ref());}
                let operation=&bags.operations[*index];
                let (left,right)=Self::bag_operation_operands(operation,graph,bags,active);
                let (left,right)=(left?,right?);
                if operation.op=="+" && left==TypeRef::Named("글".into()) && left==right {return Some(left);}
                numeric_signature_result(NumericKind::from_type(&left)?,NumericKind::from_type(&right)?,&operation.op)
            }
            Shape::Vc17Transform { input, target } => {
                use ddonirang_lang::stdlib::{vc17, vc17_callable_ref::ConcreteType};
                let input = Self::finish_shape_inner(input, graph, bags, active)?;
                let ConcreteType::List(element) = ConcreteType::from_resolved_type(&input).ok()? else {
                    return None;
                };
                let binding = vc17::resolve_named_pure(target, *element).ok()?;
                Some(TypeRef::Applied { name: "차림".into(), args: vec![vc17_data_type(binding.result())?] })
            }
            Shape::OptionalCollectionElement(collection) => {
                let TypeRef::Applied { name, args } = Self::finish_shape_inner(collection, graph, bags, active)? else {
                    return None;
                };
                if name != "차림" || args.len() != 1 { return None; }
                Some(TypeRef::Applied { name: "있없".into(), args })
            }
            Shape::Numeric(variable) => Some(graph.resolved(*variable).type_ref()),
            Shape::Declared(kind) => Some(kind.clone()),
            Shape::T24PairResult(_) => Some(TypeRef::Applied { name:"맺음".into(), args:vec![TypeRef::Named("묶음".into()),TypeRef::Named("글".into())] }),
            Shape::T24PairRecord(_) => Some(TypeRef::Named("묶음".into())),
            Shape::ConditionalScalar { rule, args, .. } => match (rule, args.as_slice()) {
                (ScalarResultRule::Atan2, [left, right]) if [left, right].iter().all(|arg|
                    Self::finish_shape_inner(arg, graph, bags, active) == Some(NumericKind::Approximate.type_ref())) =>
                    Some(NumericKind::Approximate.type_ref()),
                (ScalarResultRule::Atan2, [left, right]) if [left, right].iter().all(|arg|
                    Self::finish_shape_inner(arg, graph, bags, active) == Some(NumericKind::Binary64.type_ref())) =>
                    Some(NumericKind::Binary64.type_ref()),
                (ScalarResultRule::FixedAbsolute, [input]) => {
                    let kind = Self::finish_shape_inner(input, graph, bags, active)?;
                    matches!(NumericKind::from_type(&kind), Some(NumericKind::Integer | NumericKind::Approximate)).then_some(kind)
                }
                (ScalarResultRule::OrderedSelection, [first, rest @ ..]) if !rest.is_empty() => {
                    let kind = Self::finish_shape_inner(first, graph, bags, active)?;
                    if !matches!(NumericKind::from_type(&kind), Some(NumericKind::Integer | NumericKind::Rational
                        | NumericKind::Approximate | NumericKind::Binary64)) { return None; }
                    rest.iter().all(|input| Self::finish_shape_inner(input, graph, bags, active) == Some(kind.clone()))
                        .then_some(kind)
                }
                (ScalarResultRule::ExactMean, [input]) if Self::source_collection_nonempty(input, bags, &mut BTreeSet::new()) => {
                    let TypeRef::Applied { name, args } = Self::finish_shape_inner(input, graph, bags, active)? else { return None; };
                    let [kind] = args.as_slice() else { return None; };
                    (name == "차림" && matches!(NumericKind::from_type(kind),
                        Some(NumericKind::Integer | NumericKind::Rational | NumericKind::BigInteger | NumericKind::Factor)))
                        .then(|| NumericKind::Rational.type_ref())
                }
                (ScalarResultRule::CollectionTotal { exact }, [input]) => {
                    let TypeRef::Applied { name, args } = Self::finish_shape_inner(input, graph, bags, active)? else { return None; };
                    let [kind] = args.as_slice() else { return None; };
                    let numeric = NumericKind::from_type(kind);
                    (name == "차림" && (matches!(numeric, Some(NumericKind::Integer | NumericKind::Approximate))
                        || *exact && numeric == Some(NumericKind::Rational)
                            && Self::source_collection_nonempty(input, bags, &mut BTreeSet::new())))
                        .then(|| kind.clone())
                }
                _ => None,
            },
            Shape::SelectionCandidates(items)=>{
                let first=Self::finish_shape_inner(items.first()?,graph,bags,active)?;
                items.iter().skip(1).all(|item|Self::finish_shape_inner(item,graph,bags,active).as_ref()==Some(&first)).then_some(first)
            }
            Shape::Collection(items)|Shape::CollectionSlice(items)=>{
                let first=Self::finish_shape_inner(items.first()?,graph,bags,active)?;
                items.iter().skip(1).all(|item|Self::finish_shape_inner(item,graph,bags,active).as_ref()==Some(&first))
                    .then_some(TypeRef::Applied{name:"차림".into(),args:vec![first]})
            }
            // Tuple positional shape is retained privately until the existing
            // RecordFieldType owner composes it; do not invent a TypeRef tag.
            Shape::BagElement(id)|Shape::BagPreview(id)=>{
                let root=bags.root(*id);let node=&bags.nodes[root];
                if node.unknown || node.seeds.is_empty() || !active.insert(root) {return None;}
                let mut kind=None;let mut valid=true;
                for seed in &node.seeds {
                    let candidate=match seed {
                        Shape::Collection(items)|Shape::CollectionSlice(items)=>{
                            let mut values=items.iter();
                            values.next().and_then(|first|Self::finish_shape_inner(first,graph,bags,active)).filter(|first|
                                values.all(|value|Self::finish_shape_inner(value,graph,bags,active).as_ref()==Some(first)))
                        }
                        Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(args[0].clone()),
                        Shape::CollectionFlow(_)|Shape::DeferredSelection{..}=>match Self::finish_shape_inner(seed,graph,bags,active) {
                            Some(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(args[0].clone()),
                            _=>None,
                        },
                        _=>None,
                    };
                    match candidate {Some(candidate) if kind.as_ref().is_none_or(|prior|prior==&candidate)=>kind=Some(candidate),_=>{valid=false;break;}}
                }
                active.remove(&root);
                if !valid {return None;}
                if node.collection_signature && !kind.as_ref().is_some_and(admitted_collection_signature_kind) {return None;}
                kind.map(|kind|if matches!(shape,Shape::BagPreview(_)){TypeRef::Applied{name:"차림".into(),args:vec![kind]}}else{kind})
            }
            Shape::Tuple(items) => Some(TypeRef::Tuple(items.iter().map(|item|Self::finish_shape_inner(item,graph,bags,active)).collect::<Option<_>>()?)),
            Shape::FormulaResult(variable)=> (graph.explicit_kind(*variable)==Some(NumericKind::Rational)).then(||NumericKind::Rational.type_ref()),
            Shape::FormulaInjection(_) | Shape::EquationRelation | Shape::EquationSolution | Shape::EquationInputs=>Some(TypeRef::Named("묶음".into())),
            Shape::MathFormula | Shape::EquationAnswer=>None,
            Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_) | Shape::Unknown(_) |Shape::Bag(_)|Shape::BagDraw(_) | Shape::InputEvent | Shape::RegisteredAtom => None,
        }
    }

    fn finish_selected(target:&Shape,index:Option<usize>,graph:&NumericConstraints,bags:&BagConstraints,active:&mut BTreeSet<usize>)->Option<TypeRef> {
        match target {
            Shape::CollectionSlice(items)=>Self::finish_shape_inner(&Shape::SelectionCandidates(items.clone()),graph,bags,active),
            Shape::Collection(items)=>{
                if let Some(index)=index {return Self::finish_shape_inner(items.get(index)?,graph,bags,active);}
                Self::finish_shape_inner(&Shape::SelectionCandidates(items.clone()),graph,bags,active)
            }
            _=>match Self::finish_shape_inner(target,graph,bags,active)? {
                TypeRef::Applied{name,args} if name=="차림" && args.len()==1=>Some(args[0].clone()),
                TypeRef::Named(name) if name=="글"=>Some(TypeRef::Named(name)),
                _=>None,
            }
        }
    }

    fn bag_operation_operands(operation:&BagOperation,graph:&NumericConstraints,bags:&BagConstraints,active:&mut BTreeSet<usize>)->(Option<TypeRef>,Option<TypeRef>) {
        let mut left=Self::finish_shape_inner(&operation.left,graph,bags,active);
        let mut right=Self::finish_shape_inner(&operation.right,graph,bags,active);
        if operation.literals[0] && right.as_ref().and_then(NumericKind::from_type).is_some() {left=right.clone();}
        if operation.literals[1] && left.as_ref().and_then(NumericKind::from_type).is_some() {right=left.clone();}
        (left,right)
    }

    fn finish_descriptor(&self, shape: &Shape) -> Option<RecordFieldType> {
        match shape {
            Shape::RegisteredAtom => Some(RecordFieldType::RegisteredAtomV1),
            Shape::Unit(dimension) | Shape::ExactUnit(dimension) => Some(RecordFieldType::Applied {
                name: "수".into(),
                args: vec![RecordFieldType::Named { name: dimension.format() }],
            }),
            Shape::T24PairRecord(fields) => Some(RecordFieldType::Record { fields:fields.iter().map(|(name,kind)| {
                ddonirang_lang::runtime::record_type_identity(kind,&self.records).ok().map(|identity|(name.clone(),identity))
            }).collect::<Option<_>>()? }),
            Shape::SelectionCandidates(items) if self.output_atoms.is_some()=>{
                let mut kinds=items.iter().map(|item|self.finish_descriptor(item));
                let first=kinds.next()??;
                kinds.all(|kind|kind.as_ref()==Some(&first)).then_some(first)
            },
            Shape::Tuple(items) => Some(RecordFieldType::Tuple {
                items: items.iter().map(|item| self.finish_descriptor(item)).collect::<Option<_>>()?,
            }),
            Shape::Collection(items) => {
                let mut descriptors = items.iter().map(|item| self.finish_descriptor(item));
                let first = descriptors.next()??;
                if descriptors.any(|kind| kind.as_ref() != Some(&first)) { return None; }
                Some(RecordFieldType::Applied { name: "차림".into(), args: vec![first] })
            }
            Shape::Declared(TypeRef::Named(name)) if matches!(name.as_str(), "수" | "값" | "차림") => None,
            _ => ddonirang_lang::runtime::record_type_identity(&self.finish_shape(shape)?, &self.records).ok(),
        }
    }

    fn formula_result(&mut self,site:NodeId,inputs:&BTreeMap<String,Shape>)->Result<Shape,String> {
        let mut exact=false;
        let mut integer_inputs=BTreeSet::new();
        for (name,input) in inputs {
            match input {
                // The solver is an exact rational producer. Its legacy
                // integral carrier is admitted only for this source field.
                Shape::EquationAnswer=>{exact=true;integer_inputs.insert(name.clone());}
                Shape::Numeric(variable) if self.graph.explicit_kind(*variable)==Some(NumericKind::Rational)=>exact=true,
                Shape::Numeric(variable) if self.graph.explicit_kind(*variable)==Some(NumericKind::Integer)=>{integer_inputs.insert(name.clone());}
                _=>return Ok(Shape::Unknown(site)),
            }
        }
        if !exact && !inputs.is_empty() {return Ok(Shape::Unknown(site));}
        let variable=self.graph.variable(DefaultPreference::Decimal);
        if exact {self.graph.require(variable,NumericKind::Rational,site)?;}
        // A constant expression has no exact default. It enters the exact
        // path only when an actual rational comparison supplies that context.
        self.formula_calls.insert(site,(variable,integer_inputs));
        Ok(Shape::FormulaResult(variable))
    }

    fn expression(&mut self, scope_id: NodeId, scope: &mut Scope, expression: &Expr) -> Result<Shape, String> {
        // F5-GA[EXPRESSION-SLOTS]: actuals is an unfiltered map of args; successful role resolution returns original arg indices, and local arity guards precede fixed indexing.
        self.source_sites.insert(expression.id,expression.span);
        if let Some(shape)=self.shapes.get(&expression.id) {return Ok(shape.clone());}
        let shape = if let Some(operand) = expression.source_negated_operand() {
            self.expression(scope_id, scope, operand)?
        } else { match &expression.kind {
            // Canon shares this plan builder with execution. The static set
            // supplies no numeric value, slot, or ordinary declared type.
            ExprKind::MathematicalSet(_) => Shape::Unknown(expression.id),
            ExprKind::StateMachineSpec(spec) => {
                let bindings = crate::state_machine_binding::bind(self.program, spec, |name| scope.contains_key(name))
                    .map_err(|error| self.state_spec_failure(error))?;
                self.state_machine_bindings.insert(expression.id, bindings);
                Shape::Unknown(expression.id)
            }
            ExprKind::Literal(Literal::Binary64 { value, .. }) => {
                if value.dim().is_dimensionless() {
                    self.declared(&NumericKind::Binary64.type_ref(), expression.id)?
                } else {
                    Shape::Binary64Unit(value.dim())
                }
            }
            ExprKind::Literal(Literal::ExactDecimal { .. }) => {
                let variable = self.graph.variable(DefaultPreference::Decimal);
                self.graph.require(variable, NumericKind::Rational, expression.id)?;
                Shape::Numeric(variable)
            }
            ExprKind::Literal(Literal::ExactInteger { .. }) => {
                let variable = self.graph.variable(DefaultPreference::Integer);
                self.graph.restrict(variable, NumericKind::Integer.bit() | NumericKind::Rational.bit(), expression.id)?;
                self.literal_sites.insert(expression.id, variable);
                self.exact_integer_literals.insert(expression.id, true);
                Shape::Numeric(variable)
            }
            ExprKind::Literal(_) if expression.numeric_literal_source.is_some() => {
                let source = expression.numeric_literal_source.as_ref().expect("source token");
                let preference = if source.is_decimal() { DefaultPreference::Decimal } else { DefaultPreference::Integer };
                let variable = self.graph.variable(preference);
                // A fractional token cannot satisfy an integer expectation
                // merely because the fixed-point parser rounded its bits.
                if source.raw().split_once('.').is_some_and(|(_, fraction)| fraction.chars().any(|digit| digit != '0')) {
                    self.graph.restrict(variable, NumericKind::Approximate.bit() | NumericKind::Rational.bit(), expression.id)?;
                }
                self.literal_sites.insert(expression.id, variable);
                let (whole,fraction)=source.raw().split_once('.').unwrap_or((source.raw(),""));
                self.exact_integer_literals.insert(expression.id,fraction.chars().all(|digit|digit=='0')
                    && whole.trim_start_matches(['+','-']).chars().all(|digit|digit.is_ascii_digit()));
                Shape::Numeric(variable)
            }
            ExprKind::Formula(_)=>Shape::MathFormula,
            ExprKind::Literal(Literal::Bool(_)) => Shape::Declared(TypeRef::Named("참거짓".into())),
            ExprKind::Literal(Literal::String(_)) => Shape::Declared(TypeRef::Named("글".into())),
            ExprKind::Literal(Literal::None) => Shape::Declared(TypeRef::Named("없음".into())),
            ExprKind::Literal(Literal::Atom(_)) if self.output_atoms.is_some_and(|proof|proof.supplies(self.program,expression.id))=>Shape::RegisteredAtom,
            ExprKind::SumBranchValue{owner,applied_owner,branch,payload}=>{
                let schema=self.sum_payload(owner,applied_owner,branch,expression.span);
                for arg in payload {
                    let actual=self.expression(scope_id,scope,&arg.value)?;
                    if let Some(pin)=schema.as_ref().and_then(|pins|pins.iter().find(|pin|pin.binder==arg.pin)) {
                        let expected=self.declared(&pin.type_ref,arg.value.id)?;
                        self.same_shape(&expected,&actual,arg.value.id)?;
                    }
                }
                if let Some(schema) = schema {
                    let fields: BTreeMap<_, _> = payload.iter().map(|arg| (arg.pin.clone(),
                        (arg.value.id, matches!(arg.value.kind, ExprKind::Var(_))))).collect();
                    if fields.len() == payload.len() && schema.len() == fields.len()
                        && schema.iter().all(|pin| fields.contains_key(&pin.binder)) {
                        self.field_sources.insert(expression.id, StorageFieldSources {
                            carrier: StorageFieldCarrier::Sum { owner: owner.clone(), branch: branch.clone() }, fields,
                        });
                    }
                    Shape::Declared(applied_owner.clone().unwrap_or_else(||TypeRef::Named(owner.clone())))
                }
                else {Shape::Unknown(expression.id)}
            }
            // Match the runtime result-place frame rule before numeric
            // inference reports an unrelated missing operand owner. The
            // actual active SeedDef, not a matching global spelling, owns it.
            ExprKind::Var(name) if self.program.items.iter().any(|TopLevelItem::SeedDef(seed)|
                self.active_result_owners.contains(&seed.id) && seed.canonical_name==*name
                && (seed.result_type.is_some() || matches!(seed.seed_kind,ddonirang_lang::SeedKind::ValueFunc))) => {
                return Err(self.located_source_failure(expression.id, "E_RESULTPLACE_READ_FORBIDDEN",
                    format!("E_RESULTPLACE_READ_FORBIDDEN: '{}' 결과 자리는 쓰기 전용입니다", name)));
            }
            ExprKind::Var(name) => {
                if let Some((owner,shape))=scope.get(name).or_else(||self.callable_globals.get(name)).cloned(){
                    let resolved=(owner.scope,owner.declaration);
                    self.source_capture_reads.entry(expression.id).and_modify(|previous|{if *previous!=Some(resolved){*previous=None;}}).or_insert(Some(resolved));
                    if self.selected_nominal_field_bindings.contains(&owner) {
                        self.selected_nominal_field_sites.insert(expression.id);
                    }
                    shape
                }else{match name.as_str(){
                    "참"|"거짓"=>Shape::Declared(TypeRef::Named("참거짓".into())),
                    "없음"=>Shape::Declared(TypeRef::Named("없음".into())),
                    _=>Shape::Unknown(expression.id),
                }}
            },
            ExprKind::Infix { left: left_expr, op, right: right_expr } => {
                let child_ids = (left_expr.id, right_expr.id);
                let left = self.expression(scope_id, scope, left_expr)?;
                let right = self.expression(scope_id, scope, right_expr)?;
                if self.exact_quantity_dimension(&left).is_some() || self.exact_quantity_dimension(&right).is_some() {
                    let a = self.exact_operand_dimension(&left, child_ids.0)?;
                    let b = self.exact_operand_dimension(&right, child_ids.1)?;
                    let dimension = if matches!(op.as_str(), "*" | "/") {
                        a.checked_combine(b, op == "/").ok_or_else(|| self.failure(expression.id, "단위 차원 지수 범위를 넘었습니다"))?
                    } else {
                        if a != b { return Err(self.failure(expression.id, "정확수의 단위 차원이 다릅니다")); }
                        a
                    };
                    if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") {
                        Shape::Declared(TypeRef::Named("참거짓".into()))
                    } else if matches!(op.as_str(), "+" | "-" | "*" | "/") {
                        Shape::Declared(TypeRef::Named(ddonirang_core::exact_number::exact_number_type_name(dimension)))
                    } else {
                        return Err(self.failure(expression.id, "이 정확수 연산은 아직 정의되지 않았습니다"));
                    }
                } else if op == "^" {
                    let (Shape::Numeric(base), Shape::Numeric(exponent)) = (&left, &right) else {
                        return Err(self.failure(expression.id, "거듭제곱은 단위 없는 정확한 수와 바른수 지수가 필요합니다"));
                    };
                    self.graph.restrict(*base, NumericKind::Integer.bit() | NumericKind::Rational.bit(), child_ids.0)?;
                    self.graph.require(*exponent, NumericKind::Integer, child_ids.1)?;
                    let result = self.graph.variable(DefaultPreference::IntegerDivision);
                    self.graph.require(result, NumericKind::Rational, expression.id)?;
                    Shape::Numeric(result)
                } else if matches!(op.as_str(), "+" | "-" | "*" | "/") {
                    if matches!(left,Shape::BagElement(_)|Shape::BagOperation(_)) || matches!(right,Shape::BagElement(_)|Shape::BagOperation(_))
                        || matches!(left,Shape::DeferredSelection{..}) && !self.direct_numeric_position(&left)
                        || matches!(right,Shape::DeferredSelection{..}) && !self.direct_numeric_position(&right) {
                        let index=self.bags.operations.len();
                        self.bags.operations.push(BagOperation{left,right,op:op.clone(),site:expression.id,
                            literals:[self.literal_trees.contains(&child_ids.0),self.literal_trees.contains(&child_ids.1)]});
                        Shape::BagOperation(index)
                    }else{
                    let left=self.consume_conditional(left,expression.id)?;
                    let right=self.consume_conditional(right,expression.id)?;
                    if let Some(result)=self.unit_operation(&left,&right,op,expression.id)? {result}
                    else if let (Shape::Numeric(a), Shape::Numeric(b)) = (&left, &right) {
                        if self.literal_trees.contains(&child_ids.0) && self.literal_trees.contains(&child_ids.1) {
                            self.graph.same(*a, *b)?;
                            if op == "/" {
                                let division = self.graph.variable(DefaultPreference::IntegerDivision);
                                self.graph.same(*a, division)?;
                            }
                            left
                        } else {
                            // An issued operand's unique expectation is given
                            // to raw literal trees, not recovered from values.
                            // RD083's issued integer widening is not a reason
                            // to default these unissued literals to integers.
                            if self.literal_trees.contains(&child_ids.0) {
                                if let Some(kind) = self.graph.explicit_kind(*b).filter(|kind| *kind != NumericKind::Binary64) { self.graph.require(*a, kind, child_ids.0)?; }
                            }
                            if self.literal_trees.contains(&child_ids.1) {
                                if let Some(kind) = self.graph.explicit_kind(*a).filter(|kind| *kind != NumericKind::Binary64) { self.graph.require(*b, kind, child_ids.1)?; }
                            }
                            let result=self.graph.operation(*a,*b,op,expression.id);
                            if let Some(kind)=(self.issued_numeric_variables.contains(&a.0)||self.issued_numeric_variables.contains(&b.0))
                                .then(||self.graph.explicit_kind(*a).zip(self.graph.explicit_kind(*b))).flatten()
                                .and_then(|(a,b)|numeric_signature_result(a,b,op)).as_ref().and_then(NumericKind::from_type) {
                                self.graph.require(result,kind,expression.id)?;
                                self.issued_numeric_variables.insert(result.0);
                            }
                            Shape::Numeric(result)
                        }
                    } else if matches!(op.as_str(), "+") && matches!((&left, &right), (Shape::Declared(a), Shape::Declared(b)) if a==b && a==&TypeRef::Named("글".into())) { left }
                    else { return Err(self.unresolved_operand_failure(&[&left,&right]).unwrap_or_else(||
                        self.failure(expression.id, &format!("연산의 유일한 수 서명/원소 owner가 없습니다 (왼쪽: {}, 오른쪽: {})",self.source_shape_label(&left),self.source_shape_label(&right))))); }
                    }
                } else if op == "%" {
                    let operands = [left_expr.as_ref(), right_expr.as_ref()].map(|operand| {
                        operand.source_negated_operand().unwrap_or(operand)
                    });
                    match (&left, &right) {
                        (Shape::Numeric(a), Shape::Numeric(b)) if [*a, *b].into_iter().zip(operands)
                            .all(|(variable, operand)| match self.graph.explicit_kind(variable) {
                                Some(kind) => kind == NumericKind::Integer,
                                None => operand.numeric_literal_source.as_ref().map_or_else(
                                    || self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                                        && self.graph.components[self.graph.root(variable)].preference == DefaultPreference::Integer,
                                    |source| !source.is_decimal()
                                        && self.exact_integer_literals.get(&operand.id) == Some(&true),
                                ),
                            }) =>
                        {
                            // Connect the existing Fixed64 integer remainder.
                            // Other carriers need their own declared result owner.
                            self.graph.require(*a, NumericKind::Integer, child_ids.0)?;
                            self.graph.require(*b, NumericKind::Integer, child_ids.1)?;
                            left
                        }
                        _ => Shape::Unknown(expression.id),
                    }
                } else if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && matches!(op.as_str(), "그리고" | "또는" | "&&" | "||")
                {
                    let boolean = TypeRef::Named("참거짓".into());
                    if [&left, &right].into_iter().all(|operand|
                        matches!(operand, Shape::Declared(kind) if kind == &boolean))
                    {
                        Shape::Declared(boolean)
                    } else {
                        // A short-circuit path is not evidence that an
                        // unproved operand belongs to a pure Bool predicate.
                        Shape::Unknown(expression.id)
                    }
                } else if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") {
                    // A known field declaration supplies its scalar family.
                    // Preserve that check for a local alias of the same field
                    // without changing unrelated heterogeneous equality rules.
                    if [child_ids.0, child_ids.1].iter().any(|id| self.selected_nominal_field_sites.contains(id)) {
                        let primitive = |shape: &Shape| match shape {
                            Shape::Numeric(_) => Some("수"),
                            Shape::Declared(TypeRef::Named(name)) => match name.as_str() {
                                "글" => Some("글"), "참거짓" => Some("참거짓"), "바이트열" => Some("바이트열"),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let (Some(a), Some(b)) = (primitive(&left), primitive(&right)) {
                            if a != b {
                                return Err(self.located_source_failure(expression.id, "E_CHECK_TYPE_MISMATCH",
                                    format!("E_CHECK_TYPE_MISMATCH: 이름씨 필드 비교의 씨가 서로 다릅니다: {a} {op} {b}")));
                            }
                        }
                    }
                    if matches!(left,Shape::BagElement(_)|Shape::BagOperation(_)|Shape::BagPreview(_)|Shape::DeferredSelection{..}) || matches!(right,Shape::BagElement(_)|Shape::BagOperation(_)|Shape::BagPreview(_)|Shape::DeferredSelection{..}) {
                        self.bags.comparisons.push(BagOperation{left,right,op:op.clone(),site:expression.id,
                            literals:[self.literal_trees.contains(&child_ids.0),self.literal_trees.contains(&child_ids.1)]});
                    } else if !matches!(left,Shape::Bag(_)|Shape::BagDraw(_)) && !matches!(right,Shape::Bag(_)|Shape::BagDraw(_)) {
                    self.same_shape(&left, &right, expression.id).map_err(|error| {
                        let kinds=match (&left,&right) {
                            (Shape::Numeric(a),Shape::Numeric(b))=>self.graph.explicit_kind(*a).zip(self.graph.explicit_kind(*b)),
                            _=>None,
                        };
                        if let Some((a,b))=kinds.filter(|(a,b)|a!=b) {
                            format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: {op} 비교의 왼쪽은 {:?}, 오른쪽은 {:?}입니다. 서로 다른 수 종류는 자동 변환하지 않습니다. {error}",a.type_ref(),b.type_ref())
                        } else {error}
                    })?;
                    }
                    Shape::Declared(TypeRef::Named("참거짓".into()))
                } else if matches!(op.as_str(),"relation_eq"|"=:=") && matches!((&left,&right),(Shape::MathFormula,Shape::MathFormula)) {
                    Shape::EquationRelation
                } else { Shape::Unknown(expression.id) }
            }
            ExprKind::TupleConstructor { elements } | ExprKind::CollectionConstructor { elements } => {
                self.sequence_sources.entry(expression.id).or_insert_with(|| (
                    matches!(expression.kind, ExprKind::TupleConstructor { .. }),
                    elements.iter().map(|expr| (expr.id, matches!(expr.kind, ExprKind::Var(_)))).collect(),
                ));
                let values = elements.iter().map(|expr| self.expression(scope_id, scope, expr)).collect::<Result<Vec<_>, _>>()?;
                if matches!(expression.kind, ExprKind::TupleConstructor { .. }) { Shape::Tuple(values.into()) } else { Shape::Collection(values.into()) }
            }
            ExprKind::SelectionPlace { target, index } => {
                let target_shape = self.expression(scope_id, scope, target)?;
                self.check_known_selection_index(target, &target_shape, index, expression.id)?;
                self.check_literal_map_key(scope, target, index, expression.id)?;
                let target = target_shape;
                let selected = crate::source_analysis::static_tuple_index(index,self.program.source_epoch);
                let index_shape = self.expression(scope_id, scope, index)?;
                if let ExprKind::Call{func,args}=&index.kind {
                    if func=="표준.범위" && args.len()==3 {
                        for arg in &args[..2] {
                            let bound=self.expression(scope_id,scope,&arg.expr)?;
                            let integer=self.declared(&NumericKind::Integer.type_ref(),arg.expr.id)?;
                            self.same_shape(&integer,&bound,arg.expr.id)?;
                        }
                        match target {
                            Shape::CollectionFlow(owner)=>Shape::CollectionSlice(Arc::from([Shape::CollectionRangeElement(owner)])),
                            Shape::Collection(items)|Shape::CollectionSlice(items)=>Shape::CollectionSlice(items),
                            shape @ Shape::Declared(TypeRef::Applied{..})=>shape,
                            _=>Shape::Unknown(expression.id),
                        }
                    } else {self.select_one(target,selected,expression.id)?}
                } else {
                    // RD-352's tuple position is a compile-time key. Its
                    // existing closed constant-expression owner is distinct
                    // from the runtime 바른수 index of a collection.
                    if Self::integer_selection_target(&target) && !(selected.is_some() && Self::static_tuple_target(&target)) {
                        self.require_integer_index(&target,&index_shape,index)?;
                    }
                    self.select_one(target,selected,expression.id)?
                }
            }
            ExprKind::MultiAxisSelection(selection) => {
                use ddonirang_lang::TensorAxisSelector as Axis;
                if !selection.writable {
                    let selector = match selection.selectors.as_slice() {
                        [Axis::Index(index)] => {
                            if matches!(&index.kind, ExprKind::Call { func, args } if func == "표준.범위" && args.len() == 3) {
                                Some(StorageReadSelector::Range(None))
                            } else {
                                Some(StorageReadSelector::Index(crate::source_analysis::static_tuple_index(index, self.program.source_epoch), Self::literal_map_key(scope, index)))
                            }
                        }
                        [Axis::Range { start, end }] => usize::try_from(*start).ok().zip(usize::try_from(*end).ok())
                            .map(|bounds| StorageReadSelector::Range(Some(bounds))),
                        _ => None,
                    };
                    if let Some(selector) = selector {
                        self.storage_reads.insert(expression.id, StorageReadSource {
                            target: selection.target.id, variable: matches!(selection.target.kind, ExprKind::Var(_)), selector,
                        });
                    }
                }
                let target = self.expression(scope_id, scope, &selection.target)?;
                if let [ddonirang_lang::TensorAxisSelector::Index(index)] = selection.selectors.as_slice() {
                    self.check_known_selection_index(&selection.target, &target, index, expression.id)?;
                    self.check_literal_map_key(scope, &selection.target, index, expression.id)?;
                }
                let range=match selection.selectors.as_slice() {
                    [ddonirang_lang::TensorAxisSelector::Index(index)]=>self.range_selection(scope_id,scope,&target,index,expression.id)?,
                    _=>None,
                };
                if let Some(result)=range {result} else {
                for selector in &selection.selectors {
                    if let ddonirang_lang::TensorAxisSelector::Index(index) = selector {
                        let actual = self.expression(scope_id, scope, index)?;
                        if Self::integer_selection_target(&target) && !(Self::static_tuple_target(&target) && crate::source_analysis::static_tuple_index(index,self.program.source_epoch).is_some()) {
                            self.require_integer_index(&target,&actual,index)?;
                        }
                    }
                }
                if let Shape::Declared(TypeRef::Tensor{element,shape})=&target {
                    self.tensor_selection(element,shape,&selection.selectors,expression.id)?
                } else if selection.selectors.len() == 1 {
                    match (&target, &selection.selectors[0]) {
                        (_,ddonirang_lang::TensorAxisSelector::Index(index))=>self.select_one(target.clone(),crate::source_analysis::static_tuple_index(index,self.program.source_epoch),expression.id)?,
                        (Shape::Tuple(items), ddonirang_lang::TensorAxisSelector::Range { start, end }) =>
                            usize::try_from(*start).ok().zip(usize::try_from(*end).ok()).and_then(|(start,end)|items.get(start..end)).map(|items|Shape::Tuple(Arc::from(items))).unwrap_or(Shape::Unknown(expression.id)),
                        (Shape::Collection(items), ddonirang_lang::TensorAxisSelector::Range { start, end }) => {
                            let slice=usize::try_from(*start).ok().zip(usize::try_from(*end).ok())
                                .and_then(|(start,end)|items.get(start..end))
                                .ok_or_else(||self.charim_range_failure(expression.id))?;
                            Shape::Collection(Arc::from(slice))
                        }
                        (Shape::CollectionFlow(owner), ddonirang_lang::TensorAxisSelector::Range { .. }) =>
                            Shape::CollectionSlice(Arc::from([Shape::CollectionRangeElement(*owner)])),
                        (Shape::Declared(TypeRef::Applied { name, args }), selector)
                            if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "차림" && args.len() == 1 => {
                                match selector {
                                    ddonirang_lang::TensorAxisSelector::Index(_) => self.declared(&args[0], expression.id)?,
                                    ddonirang_lang::TensorAxisSelector::Range { .. } => target.clone(),
                                    ddonirang_lang::TensorAxisSelector::Full => Shape::Unknown(expression.id),
                                }
                            }
                        _ => Shape::Unknown(expression.id),
                    }
                } else { Shape::Unknown(expression.id) }
                }
            }
            ExprKind::ProductConstruction { owner, definition, fields, category } => {
                let schema = self.program.items.iter().find_map(|TopLevelItem::SeedDef(seed)|
                    (seed.id == *definition && seed.canonical_name == *owner && match category {
                        Some(category)=>seed.seed_kind==ddonirang_lang::SeedKind::Schema(*category),
                        None=>seed.seed_kind==ddonirang_lang::SeedKind::Product,
                    }).then_some(seed))
                    .ok_or_else(||self.failure(expression.id,"묶음 구성의 실제 선언 owner가 없습니다"))?;
                for field in fields {
                    let actual = self.expression(scope_id, scope, &field.expr)?;
                    let pin = field.resolved_pin.as_ref().and_then(|name|schema.params.iter().find(|pin|&pin.pin_name==name))
                        .ok_or_else(||self.failure(field.id,"묶음 필드의 실제 받는자리 owner가 없습니다"))?;
                    let expected = self.declared(&pin.type_ref,pin.id)?;
                    self.same_shape(&expected,&actual,field.id)?;
                }
                if category.is_none() {
                    let sources: BTreeMap<_, _> = fields.iter().filter_map(|field| field.resolved_pin.clone()
                        .map(|name| (name, (field.expr.id, matches!(field.expr.kind, ExprKind::Var(_)))))).collect();
                    if sources.len() == fields.len() && sources.len() == schema.params.len() {
                        self.field_sources.insert(expression.id, StorageFieldSources {
                            carrier: StorageFieldCarrier::Record { owner: owner.clone() }, fields: sources,
                        });
                    }
                }
                Shape::Declared(TypeRef::Named(owner.clone()))
            }
            ExprKind::Pack { fields } => {
                let mut inputs=BTreeMap::new();
                for (name, value) in fields { inputs.insert(name.clone(),self.expression(scope_id,scope,value)?); }
                if inputs.len() == fields.len() {
                    self.field_sources.insert(expression.id, StorageFieldSources {
                        carrier: StorageFieldCarrier::Pack,
                        fields: fields.iter().map(|(name, value)| (name.clone(),
                            (value.id, matches!(value.kind, ExprKind::Var(_))))).collect(),
                    });
                }
                Shape::FormulaInjection(Arc::new(inputs))
            }
            ExprKind::Tensor(tensor) => {
                let actual=self.expression(scope_id,scope,tensor.input())?;
                match tensor {
                    ddonirang_lang::TensorProviderExpr::FromCollection{element_type,shape,..} => {
                        let expected=self.declared(element_type,expression.id)?;
                        let mut pending=vec![&actual];
                        while let Some(value)=pending.pop() {
                            if let Shape::Collection(items)=value {pending.extend(items.iter());}
                            else {self.same_shape(&expected,value,expression.id)?;}
                        }
                        Shape::Declared(TypeRef::Tensor{element:Box::new(element_type.clone()),shape:shape.clone()})
                    }
                    ddonirang_lang::TensorProviderExpr::ToCollection{..} => match actual {
                        Shape::Declared(TypeRef::Tensor{element,shape})=>{
                            let mut kind=*element;
                            for _ in shape {kind=TypeRef::Applied{name:"차림".into(),args:vec![kind]};}
                            self.declared(&kind,expression.id)?
                        }
                        _=>Shape::Unknown(expression.id),
                    },
                }
            }
            ExprKind::SeedLiteral { param, body } => {
                if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                    let bound = param.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
                    let mut free = HashSet::new();
                    if crate::source_analysis::anonymous_capture_free_names(body, &bound, &mut free).is_ok() {
                        self.record_lambda_capture_sources(body.id, free, scope);
                    }
                }
                let mut nested = scope.clone();
                nested.insert(param.clone(),(BindingOwner{scope:expression.id,declaration:expression.id},Shape::Unknown(expression.id)));
                self.expression(expression.id,&mut nested,body)?;
                Shape::Unknown(expression.id)
            }
            ExprKind::Pipe { stages } => {
                // `해서` is already a common Pipe/FlowValue expression. Carry
                // its actual predecessor source through the same nested flow
                // boundary that runtime eval_pipe uses; never read values to
                // infer the formula owner.
                let mut prior=Shape::Unknown(expression.id);
                for stage in stages {
                    self.formula_flow.push(prior);
                    let result=self.expression(scope_id,scope,stage);
                    self.formula_flow.pop();
                    prior=result?;
                }
                if matches!(prior,Shape::FormulaResult(_)) {prior}else{Shape::Unknown(expression.id)}
            }
            ExprKind::FlowValue=>match self.formula_flow.last() {
                Some(Shape::MathFormula)=>Shape::MathFormula,
                _=>Shape::Unknown(expression.id),
            },
            ExprKind::SumBranchValue { payload, owner, .. } => {
                for argument in payload { self.expression(scope_id,scope,&argument.value)?; }
                Shape::Declared(TypeRef::Named(owner.clone()))
            }
            ExprKind::TemplateRender { inject, .. } => {
                for (_, value) in inject { self.expression(scope_id,scope,value)?; }
                Shape::Unknown(expression.id)
            }
            ExprKind::FormulaEval { inject, .. } => {
                let mut inputs=BTreeMap::new();
                for (name,value) in inject {inputs.insert(name.clone(),self.expression(scope_id,scope,value)?);}
                self.formula_result(expression.id,&inputs)?
            }
            ExprKind::Call { args, func } if func == ddonirang_lang::ast::EXACT_SQRT_FORM => {
                let [arg] = args.as_slice() else { return Err(self.failure(expression.id, "정확 제곱근은 값 하나를 받습니다")); };
                let input = self.expression(scope_id, scope, &arg.expr)?;
                let input_dim = self.exact_operand_dimension(&input, arg.expr.id)?;
                let dimension = input_dim.sqrt().ok_or_else(|| self.failure(arg.expr.id, "단위 차원의 제곱근 지수가 정수가 아닙니다"))?;
                Shape::Declared(TypeRef::Named(ddonirang_core::exact_number::exact_number_type_name(dimension)))
            }
            ExprKind::Call { args, func } if func == ddonirang_lang::ast::INTEGER_CONVERSION_FORM => {
                let [arg] = args.as_slice() else { return Err(self.failure(expression.id, "바른수로 변환에는 값 하나가 필요합니다")); };
                let input = self.expression(scope_id, scope, &arg.expr)?;
                match input {
                    Shape::Numeric(variable) => { self.graph.restrict(variable, NumericKind::Integer.bit() | NumericKind::Rational.bit(), arg.expr.id)?; }
                    Shape::Declared(TypeRef::Named(name)) if name == "정확수" => {}
                    _ => return Err(self.failure(arg.expr.id, "바른수로 변환에는 정확한 수가 필요합니다")),
                }
                self.declared(&NumericKind::Integer.type_ref(), expression.id)?
            }
            ExprKind::Call { args, func } if matches!(func.as_str(),
                ddonirang_lang::ast::BINARY64_CONVERSION_FORM | ddonirang_lang::ast::RATIONAL_CONVERSION_FORM) => {
                let [arg] = args.as_slice() else { return Err(self.failure(expression.id, "수 변환은 값 하나를 받습니다")); };
                let input = self.expression(scope_id, scope, &arg.expr)?;
                let forward = func == ddonirang_lang::ast::BINARY64_CONVERSION_FORM;
                if let Some(dim) = self.exact_quantity_dimension(&input).filter(|dim| !dim.is_dimensionless()) {
                    if forward { Shape::Binary64Unit(dim) } else { Shape::ExactUnit(dim) }
                } else { match input {
                    Shape::Unit(dim) | Shape::ExactUnit(dim) | Shape::Binary64Unit(dim) if forward => Shape::Binary64Unit(dim),
                    Shape::Unit(dim) | Shape::ExactUnit(dim) | Shape::Binary64Unit(dim) => Shape::ExactUnit(dim),
                    _ => {
                        let kind = if forward { NumericKind::Binary64 } else { NumericKind::Rational };
                        self.declared(&kind.type_ref(), expression.id)?
                    }
                }}
            }
            ExprKind::Call { args, func } => {
                match projection_call_frame(|| {
                    let shape = {
                if func == ddonirang_lang::ast::PROGRESSION_RANGE_FORM {
                    let kind = NumericKind::Integer.type_ref();
                    for arg in args {
                        let actual = self.expression_expected(scope_id, scope, &arg.expr, &kind)?;
                        let expected = self.declared(&kind, arg.expr.id)?;
                        self.same_shape(&expected, &actual, arg.expr.id)?;
                    }
                    let shape = Shape::Declared(TypeRef::Named("범위값".into()));
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                if func == ddonirang_lang::ast::SUBJECT_FILTER_FORM {
                    let shape = self.subject_filter_shape(scope_id, expression, args)?;
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                let builtin_name = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                let named_builtin_order = if !scope.contains_key(func) && !scope.contains_key(builtin_name)
                    && !self.callables.contains_key(func) && !self.callables.contains_key(builtin_name)
                    && self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                {
                    match ddonirang_lang::stdlib::fixed_named_builtin_order(builtin_name, args) {
                        Ok(order) => order,
                        Err(error) => {
                            let (site, span) = error.argument.and_then(|index| args.get(index))
                                .map(|arg| (arg.id, self.program.origin.authored_pin_label_span(arg.id)
                                    .unwrap_or(arg.expr.span)))
                                .unwrap_or((expression.id, expression.span));
                            self.source_sites.insert(site, span);
                            return Err(self.located_source_failure(site, error.code, error.message));
                        }
                    }
                } else { None };
                let expected_call=crate::function_call_graph::SourceCall::expected_arguments(self.program,expression,scope.contains_key(func))
                    .map_err(|message|self.failure(expression.id,&message))?;
                let actuals=if let Some(binding)=&expected_call{
                    let mut actuals=Vec::with_capacity(args.len());
                    for (arg,kind) in args.iter().zip(binding.authored_types()?){actuals.push(self.expression_expected(scope_id,scope,&arg.expr,kind)?);}
                    actuals
                }else{args.iter().map(|arg|self.expression(scope_id,scope,&arg.expr)).collect::<Result<Vec<_>,_>>()?};
                let actuals = if let Some(order) = named_builtin_order {
                    order.into_iter().map(|index| actuals[index].clone()).collect::<Vec<_>>()
                } else { actuals };
                if let Some(definition) = self.program.origin.vc17_named_calls.get(&expression.id) {
                    use ddonirang_lang::stdlib::vc17::{Definition as D, Scheme};
                    if *definition == D::CollectionTransform {
                        let shape = match (args.as_slice(), actuals.as_slice()) {
                            ([input, reference], [collection, _])
                                if func == "바꾸기"
                                    && input.resolved_pin.as_deref() == Some("차림")
                                    && reference.resolved_pin.as_deref() == Some("바꿀셈씨") =>
                            {
                                match &reference.expr.kind {
                                    ExprKind::Var(name) if !scope.contains_key(name) && !self.callables.contains_key(name) =>
                                        Shape::Vc17Transform { input: Arc::new(collection.clone()), target: name.clone() },
                                    _ => Shape::Unknown(expression.id),
                                }
                            }
                            _ => Shape::Unknown(expression.id),
                        };
                        self.shapes.insert(expression.id, shape.clone());
                        return Ok(std::ops::ControlFlow::Break(shape));
                    }
                    let (_, result, _) = ddonirang_lang::stdlib::vc17::signature(*definition);
                    let declared = |name: &str| TypeRef::Named(name.into());
                    let optional = |name: &str| TypeRef::Applied {
                        name: "있없".into(), args: vec![declared(name)],
                    };
                    let supplied = match (definition, result, actuals.as_slice()) {
                        (_, Scheme::Text, _) => Some(self.declared(&declared("글"), expression.id)?),
                        (_, Scheme::Natural, _) => Some(self.declared(&declared("바른수"), expression.id)?),
                        (_, Scheme::Bool, _) => Some(self.declared(&declared("참거짓"), expression.id)?),
                        (D::Sujaro, Scheme::Optional(_), _) => Some(self.declared(&optional("셈수"), expression.id)?),
                        (D::Chajabogi, Scheme::Optional(_), _) => Some(self.declared(&optional("바른수"), expression.id)?),
                        (D::Majimak | D::Cheotbeonjje, Scheme::Optional(_), [collection]) =>
                            Some(Shape::OptionalCollectionElement(Arc::new(collection.clone()))),
                        _ => None,
                    };
                    if let Some(shape) = supplied {
                        self.shapes.insert(expression.id, shape.clone());
                        return Ok(std::ops::ControlFlow::Break(shape));
                    }
                }
                if let Some(binding)=self.program.origin.manipulation_phase_calls.get(&expression.id){
                    if binding.definition!="B1.DEF.INPUT_PHASE.R1"||binding.ordinal_pin!="B1.PIN.INPUT_PHASE.ORDINAL.R1"
                        ||scope.contains_key(func)||actuals.len()!=1 {
                        return Err(self.failure(expression.id,"조작단계의 실제 정의·순서 받는자리 결속이 없습니다"));
                    }
                    let expected=self.declared(&TypeRef::Named("바른수".into()),expression.id)?;
                    self.same_shape(&expected,&actuals[0],args[0].expr.id)?;
                    let shape=Shape::Declared(TypeRef::Named("글".into()));
                    self.shapes.insert(expression.id,shape.clone());return Ok(std::ops::ControlFlow::Break(shape));
                }
                if let Some(binding)=self.program.origin.subject_reference_calls.get(&expression.id){
                    let read=binding.definition=="VC04.DEF.ILGI.R1"&&binding.receiver_pin=="VC04.PIN.ILGI.REFERENCE.R1";
                    if (!read&&(binding.definition!="VC04.DEF.GARIKIGI.R1"||binding.receiver_pin!="VC04.PIN.GARIKIGI.TARGET.R1"))||scope.contains_key(func){
                        return Err(self.failure(expression.id,"가리키기의 정의·받는자리 정체가 다릅니다"));
                    }
                    let receiver=if read {match actuals.first(){Some(Shape::Declared(TypeRef::Applied{name,args})) if name=="가리킴"&&args.len()==1=>args.first(),_=>None}}
                        else {match actuals.first(){Some(Shape::Declared(kind))=>Some(kind),_=>None}};
                    let Some(TypeRef::Named(owner))=receiver else {
                        return Err(self.failure(expression.id,"가리키기는 정적으로 해소된 임자 값을 받습니다"));
                    };
                    if !self.program.items.iter().any(|TopLevelItem::SeedDef(seed)|seed.canonical_name==*owner&&seed.seed_kind==ddonirang_lang::SeedKind::Schema(ddonirang_lang::SchemaCategory::Subject)){
                        return Err(self.failure(expression.id,"가리키기의 실제 임자 선언이 없습니다"));
                    }
                    let shape=Shape::Declared(if read {TypeRef::Applied{name:"맺음".into(),args:vec![TypeRef::Named(owner.clone()),TypeRef::Named("가리킴안됨".into())]}}
                        else {TypeRef::Applied{name:"가리킴".into(),args:vec![TypeRef::Named(owner.clone())]}});
                    self.shapes.insert(expression.id,shape.clone());return Ok(std::ops::ControlFlow::Break(shape));
                }
                for arg in args {self.source_sites.insert(arg.id,arg.expr.span);}
                let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                if matches!(canonical, ddonirang_lang::stdlib::builtin_registry::있는가 | ddonirang_lang::stdlib::builtin_registry::없는가)
                    && args.len() == 1 && !scope.contains_key(func)
                    && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_some())
                {
                    let shape = self.declared(&TypeRef::Named("참거짓".into()), expression.id)?;
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                let authored_owner=self.program.origin.authored_call_candidates.get(&expression.id).is_some_and(|candidates|!candidates.is_empty());
                // RD086: a function target is not data equality/order/key authority.
                let key_indices:Vec<usize>=match canonical {
                    _ if authored_owner=>vec![],
                    "모음"=>(0..actuals.len()).collect(),
                    "짝맞춤"=>(0..actuals.len()).step_by(2).collect(),
                    "짝맞춤.값"|"짝맞춤.필수값"|"짝맞춤.바꾼값"=>vec![1],
                    "정렬"=>vec![0],_=>vec![],
                };
                if key_indices.into_iter().any(|index|actuals.get(index).is_some_and(|shape|self.contains_function_shape(shape))) {
                    return Err(self.failure(expression.id,"함수값은 모음 원소·짝맞춤 열쇠·일반 정렬 대상이 아닙니다"));
                }
                if canonical=="바꾸기" && !scope.contains_key(func) && !self.callables.contains_key(func) {
                    if let [source,Shape::Declared(TypeRef::Function{params,result})]=actuals.as_slice() {
                        if params.len()!=1 {return Err(self.failure(expression.id,"차림 변환은 실제 입력 받는자리 하나가 필요합니다"));}
                        let input=self.declared(&params[0],expression.id)?;
                        if let Some(items)=self.source_selections(source,None,&mut BTreeSet::new()) {
                            for item in &items {self.same_shape(&input,item,expression.id)?;}
                        }else if let Shape::Declared(TypeRef::Applied{name,args})=source {
                            if name!="차림" || args.len()!=1 {return Err(self.failure(expression.id,"함수 변환의 실제 차림 원소씨가 필요합니다"));}
                            let item=self.declared(&args[0],expression.id)?;
                            self.same_shape(&input,&item,expression.id)?;
                        }else{return Err(self.failure(expression.id,"함수 변환의 원소 owner를 해소할 수 없습니다"));}
                        if !authored_owner && !self.callables.contains_key(canonical)
                            && !self.program.origin.registered_call_candidates.contains_key(&expression.id) {
                            self.function_map_sources.insert(expression.id, TypeRef::Function {
                                params: params.clone(), result: result.clone(),
                            });
                        }
                        let shape=Shape::Declared(TypeRef::Applied{name:"차림".into(),args:vec![*result.clone()]});
                        self.shapes.insert(expression.id,shape.clone());return Ok(std::ops::ControlFlow::Break(shape));
                    }
                }
                if !scope.contains_key(func) && !self.callables.contains_key(func)
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    // 반환 저장 씨는 실제 sealed 생산자에 결속한다. 입력 관계의
                    // 정밀 추론 실패를 성공 판정으로 바꾸지는 않으며, 호출 실행은
                    // 기존 인자 검사를 통과해야만 값을 생산한다.
                    if matches!(canonical,"방정식풀기"|"다항식.풀기") {
                        self.equation_result_calls.insert(expression.id);
                    }
                    use ddonirang_lang::stdlib::builtin_registry as builtin;
                    let supplied=match (canonical,actuals.as_slice()) {
                        // The existing `..` range materializes a list of Q31.32
                        // values for dimensionless bounds. Preserve that carrier
                        // as the loop's source element, rather than guessing from a value.
                        (builtin::표준_범위, [Shape::Numeric(_), Shape::Numeric(_), _]) => {
                            let element = self.declared(&NumericKind::Approximate.type_ref(), expression.id)?;
                            Some(Shape::CollectionSlice(Arc::from([element])))
                        }
                        (builtin::TAN | builtin::ASIN | builtin::ACOS | builtin::ATAN, [Shape::Numeric(input)])
                            if self.graph.explicit_kind(*input)==Some(NumericKind::Binary64) =>
                                Some(self.declared(&NumericKind::Binary64.type_ref(), expression.id)?),
                        (builtin::TAN, [Shape::Binary64Unit(dim)]) if dim.is_dimensionless() || *dim==ddonirang_core::UnitDim::ANGLE =>
                            Some(self.declared(&NumericKind::Binary64.type_ref(),expression.id)?),
                        (builtin::ATAN2, [Shape::Binary64Unit(left),Shape::Binary64Unit(right)]) if left==right =>
                            Some(self.declared(&NumericKind::Binary64.type_ref(),expression.id)?),
                        (builtin::POWI,[Shape::Numeric(base),_]) | (builtin::제곱,[Shape::Numeric(base)])
                            if self.graph.explicit_kind(*base)==Some(NumericKind::Rational) =>
                                Some(self.declared(&NumericKind::Rational.type_ref(),expression.id)?),
                        // These sealed transforms return a formula value, even when
                        // their exact rational coefficients are rendered as division.
                        (builtin::정리하기 | builtin::전개하기 | builtin::인수분해하기, [Shape::MathFormula])
                        | (builtin::미분하기 | builtin::적분하기, [Shape::MathFormula] | [Shape::MathFormula, _]) =>
                            Some(Shape::MathFormula),
                        ("방정식풀기",[Shape::EquationRelation])=>Some(Shape::EquationSolution),
                        ("다항식.풀기",[Shape::MathFormula,_])=>Some(Shape::EquationSolution),
                        ("풀기",[Shape::MathFormula,Shape::FormulaInjection(inputs)])=>Some(self.formula_result(expression.id,inputs)?),
                        ("풀기",[Shape::MathFormula,Shape::EquationInputs])=>{
                            let variable=self.graph.variable(DefaultPreference::Decimal);
                            self.graph.require(variable,NumericKind::Rational,expression.id)?;
                            // This producer supplies Rational values even for
                            // integral answers. No runtime-name widening gate.
                            self.formula_calls.insert(expression.id,(variable,BTreeSet::new()));
                            Some(Shape::FormulaResult(variable))
                        },
                        _=>None,
                    };
                    if let Some(shape)=supplied {
                        self.shapes.insert(expression.id,shape.clone());
                        return Ok(std::ops::ControlFlow::Break(shape));
                    }
                }
                if canonical == "입력사상.사건들" && args.is_empty() && !scope.contains_key(func)
                    && !self.callables.contains_key(func)
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_some()) {
                    let shape = Shape::CollectionSlice(Arc::from([Shape::InputEvent]));
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                use ddonirang_lang::ordinary_callable::{resolve_scalar_math_callable,ScalarMathCallableOwner};
                let math_owner=(!scope.contains_key(func)).then(||resolve_scalar_math_callable(self.program,func)).flatten();
                // Only a proven standard map operation supplies these storage sources.
                if !authored_owner && !self.program.origin.registered_call_candidates.contains_key(&expression.id)
                    && !scope.contains_key(func) && !scope.contains_key(canonical)
                    && !self.callables.contains_key(func) && !self.callables.contains_key(canonical) {
                    use ddonirang_lang::stdlib::builtin_registry as builtin;
                    let source = |expr: &Expr| (expr.id, matches!(expr.kind, ExprKind::Var(_)));
                    let map_pair = |pair: &[ddonirang_lang::ast::ArgBinding]| StorageMapPair {
                        key: source(&pair[0].expr), value: source(&pair[1].expr),
                        canonical: Self::literal_map_key(scope, &pair[0].expr),
                    };
                    let positional = args.iter().all(|argument| argument.josa.is_none() && argument.resolved_pin.is_none());
                    if canonical == builtin::짝맞춤 && positional && args.len() % 2 == 0 {
                        self.map_sources.insert(expression.id, StorageMapSource {
                            update: false, pairs: args.chunks_exact(2).map(map_pair).collect(),
                        });
                    } else if canonical == builtin::짝맞춤_바꾼값 && positional && args.len() == 3 {
                        self.map_sources.insert(expression.id, StorageMapSource {
                            update: true, pairs: vec![map_pair(&args[1..])],
                        });
                    } else if matches!(canonical, builtin::짝맞춤_값 | builtin::짝맞춤_필수값) && args.len() == 2 {
                        let order = if positional { Some(vec![0, 1]) } else {
                            resolve_source_builtin_roles(self.program, expression.id, func, args, false).ok().flatten().map(|roles| roles.canonical_order)
                        };
                        if let Some([target_slot, key_slot]) = order.as_deref() {
                            let (target, variable) = source(&args[*target_slot].expr);
                            self.storage_reads.insert(expression.id, StorageReadSource {
                                target, variable, selector: StorageReadSelector::MapLookup {
                                    canonical: Self::literal_map_key(scope, &args[*key_slot].expr),
                                    target_slot: *target_slot, key_slot: *key_slot,
                                },
                            });
                        }
                    }
                }
                let ordinary = !scope.contains_key(func) && (authored_owner || matches!(math_owner,Some(ScalarMathCallableOwner::Declared(_)))
                    || crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_none()));
                let candidates = ordinary.then(|| self.callables.get(func)).flatten();
                if let Some(candidates) = candidates {
                    let overloaded = candidates.len() > 1;
                    let seed = if !overloaded {
                        candidates[0]
                    } else {
                        // Independent input domains, never the result consumer,
                        // select the admitted definition and its declared pins.
                        let input_types = actuals.iter().map(|shape| match shape {
                            Shape::Numeric(_) => Some(TypeRef::Named("수".into())),
                            Shape::Declared(kind) => Some(kind.clone()),
                            Shape::Tuple(_) | Shape::Collection(_) | Shape::CollectionSlice(_) => self.finish_shape(shape),
                            _ => None,
                        }).collect::<Vec<_>>();
                        let selected = crate::function_call_graph::SourceCall::resolve_typed_overload(
                            self.program, expression, &input_types, false);
                        let Some(seed) = selected.as_ref().and_then(|binding| candidates.iter().find(|seed| seed.id == binding.definition().id)).copied() else {
                            let shape=Shape::Unknown(expression.id);
                            self.shapes.insert(expression.id,shape.clone());return Ok(std::ops::ControlFlow::Break(shape));
                        };
                        seed
                    };
                    let mut supplied=BTreeMap::new();
                    for (ordinal, (arg, actual)) in args.iter().zip(&actuals).enumerate() {
                        let pin = if let Some(name) = &arg.resolved_pin { seed.params.iter().find(|pin| &pin.pin_name == name) }
                            else if arg.josa.is_none() { seed.params.get(ordinal) } else { None };
                        if pin.is_none() { return Err(self.failure(arg.id, "호출 인자의 유일 받는자리 owner가 없습니다")); }
                        if let Some(pin) = pin {
                            let mut supplied_value = actual.clone();
                            // An admitted, unique callable cannot accept a value from a
                            // different nominal declaration, even with identical fields.
                            // Unknown shapes and generic pins retain their own checks.
                            if let Shape::Declared(actual_type) = actual {
                                if seed.type_params.is_empty() && actual_type != &pin.type_ref {
                                    if let (Some(expected), Some(actual_owner)) = (
                                        self.nominal_value_owner(&pin.type_ref),
                                        self.nominal_value_owner(actual_type),
                                    ) {
                                        if expected != actual_owner {
                                            let expected = ddonirang_lang::runtime::format_type_ref(&pin.type_ref);
                                            let actual = ddonirang_lang::runtime::format_type_ref(actual_type);
                                            return Err(self.located_source_failure(arg.expr.id, "E_CHECK_TYPE_MISMATCH",
                                                format!("E_CHECK_TYPE_MISMATCH: 받는자리 '{}'의 기대 이름씨는 '{}'이지만 '{}' 값이 주어졌습니다.",
                                                    pin.pin_name, expected, actual)));
                                        }
                                    }
                                }
                            }
                            if has_concrete_numeric_element_owner(&pin.type_ref) {
                                let expected = self.declared(&pin.type_ref, pin.id)?;
                                if let (Shape::Numeric(_),Shape::Declared(actual_type))=(&expected,actual) {
                                    // Preserve the established argument-type diagnostic identity.
                                    // Parser field checks already use this code before execution;
                                    // a static rejection must not become a different teaching error.
                                    let expected_text = ddonirang_lang::runtime::format_type_ref(&pin.type_ref);
                                    let actual_text = ddonirang_lang::runtime::format_type_ref(actual_type);
                                    let mut summary = format!("E_RUNTIME_TYPE_MISMATCH: 핀={} 기대={} 실제={}",
                                        pin.pin_name, expected_text, actual_text);
                                    if let Some(declaration) = self.program.origin.source.get(pin.span.start..pin.span.end)
                                        .filter(|text| text.contains(&pin.pin_name) && text.contains(':')) {
                                        summary.push_str(&format!(" 선언 `{declaration}`"));
                                    }
                                    let span = arg.expr.span;
                                    let path = &self.program.origin.file_path;
                                    let message = format!("{summary}; 실행 전 원문 {path}:{}..{}", span.start, span.end);
                                    if let Some(failures) = self.function_failures {
                                        failures.borrow_mut().insert(message.clone(), crate::preprocess::ExecutionDiagnostic {
                                            code: "E_RUNTIME_TYPE_MISMATCH",
                                            message: summary,
                                            source_path: path.clone(),
                                            span: Some((span.start, span.end)),
                                            phase: "source_type_check",
                                            cause: None,
                                            offending_field: Some(pin.pin_name.clone()),
                                            expected: Some(format!("{:?}", pin.type_ref)),
                                            actual: Some(format!("{actual_type:?}")),
                                        });
                                    }
                                    return Err(message);
                                }
                                supplied_value = self.value_use(&expected, actual, arg.id, arg.expr.id)?;
                            }
                            supplied.insert(pin.id,(arg.id,supplied_value));
                        }
                    }
                    let ordered=seed.params.iter().map(|pin|supplied.get(&pin.id).cloned()
                        .unwrap_or((pin.id,Shape::Unknown(pin.id)))).collect::<Vec<_>>();
                    if seed.type_params.is_empty() {
                        match crate::function_call_graph::SourceCall::bind(self.program,expression,seed.id){
                            Ok(binding)=>{
                                if self.source_calls.get(&expression.id).is_some_and(|old|!old.same_binding(&binding)){
                                    self.source_call_rejections.insert(expression.id,"E_FUNCTION_CALL_CONTEXT: 원문 호출의 정의·핀 결속이 문맥마다 다릅니다".into());
                                }else{self.source_calls.insert(expression.id,binding);}
                            },
                            Err(reason)=>{self.source_call_rejections.insert(expression.id,reason);},
                        }
                        let result = self.analyze_callable(seed,Some(&ordered),Some(expression.id))?;
                        // The overload's declared result is the interface, even
                        // when its body happens to produce a narrower value.
                        if overloaded {
                            if let Some(kind) = seed.result_type.as_ref().filter(|kind| !has_concrete_numeric_element_owner(kind) && !matches!(kind, TypeRef::Function { .. })) {
                                self.declared(kind, expression.id)?
                            } else { result }
                        } else { result }
                    } else {
                        // Resolve required inputs independently of the result
                        // consumer, and freeze those source numeric owners.
                        let mut independent = self.graph.clone();
                        independent.finish()?;
                        let mut inputs = Vec::new();
                        for (site, shape) in &ordered {
                            let kind = Self::finish_shape_in(shape, &independent, &self.bags)
                                .ok_or_else(||format!("E_GENERIC_INPUT_UNRESOLVED: 필수 입력의 씨를 확정할 수 없습니다; {}", self.failure(*site,"미결 입력")))?;
                            let span = self.source_sites.get(site).or_else(||self.program.origin.node_spans.get(site))
                                .copied().unwrap_or(seed.span);
                            inputs.push((span, kind));
                        }
                        let applied = generic_application::instantiate(seed, &inputs)?;
                        for ((site, actual), (_, kind)) in ordered.iter().zip(&inputs) {
                            let fixed = self.declared(kind,*site)?;
                            self.same_shape(actual,&fixed,*site)?;
                        }
                        let result = self.declared(applied.result_type.as_ref()
                            .ok_or_else(||self.failure(expression.id,"제네릭 결과 선언 누락"))?, expression.id)?;
                        self.generic_calls.insert(expression.id,applied);
                        result
                    }
                } else if !scope.contains_key(func) && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && matches!(canonical,"표준장면.선분"|"표준장면.원"|"표준장면.다각형"|"표준장면.글"|"표준장면.평면"|"표준장면.그림"|"표준장면.면"|"표준장면.카메라"|"표준장면.입체")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    let owner=resolve_source_builtin_roles(self.program,expression.id,func,args,false)?.ok_or_else(||self.failure(expression.id,"장면 builtin의 실제 source 역할 owner가 없습니다"))?;
                    let roles=owner.arg_for_role.iter().map(|(role,index)|(*role,&actuals[*index])).collect::<BTreeMap<_,_>>();
                    match canonical {
                        "표준장면.면"|"표준장면.카메라"|"표준장면.입체"=>{
                            if canonical!="표준장면.입체" {
                                for arg in args {
                                    let role=arg.resolved_pin.as_deref().ok_or_else(||self.failure(expression.id,"공간 R1의 명시 받는자리가 필요합니다"))?;
                                    if role=="투영" && !matches!(&arg.expr.kind,ExprKind::Literal(Literal::Atom(atom)) if atom=="원근") {return Err(self.failure(arg.expr.id,"E_SPACE3_PROJECTION_UNSUPPORTED: 명시 #원근만 지원합니다"));}
                                    if matches!(role,"위"|"시야각") {
                                        let value=roles.get(role).ok_or_else(||self.failure(expression.id,"공간 숫자 역할 owner가 없습니다"))?;
                                        if role=="시야각" {self.scene_scalar(value,expression.id,false)?;} else {
                                            let Shape::Collection(items)=value else{return Err(self.failure(expression.id,"E_SPACE3_SOURCE_PROFILE: 위 벡터는 직접 무단위 차림이어야 합니다"))};
                                            if items.len()!=3{return Err(self.failure(expression.id,"E_SPACE3_COORDINATE: 위 벡터는 성분3개입니다"))}
                                            for item in items.iter(){self.scene_scalar(item,expression.id,false)?;}
                                        }
                                    }
                                    if matches!(role,"자리"|"바라봄"|"꼭짓점들") {
                                        fn point(expr:&Expr)->bool {
                                            matches!(&expr.kind,ExprKind::CollectionConstructor{elements} if elements.len()==3 && elements.iter().all(|e|matches!(&e.kind,ExprKind::Suffix{at:ddonirang_lang::AtSuffix::Unit(unit),..} if unit=="m")))
                                        }
                                        let ok=if role=="꼭짓점들" {matches!(&arg.expr.kind,ExprKind::CollectionConstructor{elements} if elements.iter().all(point))}else{point(&arg.expr)};
                                        if !ok {return Err(self.failure(arg.expr.id,"E_SPACE3_SOURCE_PROFILE: 첫 공간 R1은 명시 @m 성분3개의 직접 차림 원문을 받습니다"));}
                                    }
                                }
                            }
                        },
                        "표준장면.선분"=>for role in ["처음","끝"] {
                            if let Some(endpoint)=roles.get(role) {
                                let location=&args[owner.arg_for_role[role]].expr;
                                self.scene_pair(endpoint,location.id)?;
                            }
                        },
                        "표준장면.원"=>{
                            if let Some(center)=roles.get("중심") {self.scene_pair(center,expression.id)?;}
                            if let Some(radius)=roles.get("반지름") {self.scene_scalar(radius,expression.id,true)?;}
                        },
                        "표준장면.글"=>if let Some(position)=roles.get("자리") {self.scene_pair(position,expression.id)?;},
                        "표준장면.평면"|"표준장면.그림"=>for role in ["가로범위","세로범위"] {if let Some(bounds)=roles.get(role) {self.scene_pair(bounds,expression.id)?;}},
                        "표준장면.다각형"=>if let Some(vertices)=roles.get("꼭짓점들") {match vertices {
                            Shape::Collection(items)|Shape::CollectionSlice(items)=>for pair in items.iter() {self.scene_pair(pair,expression.id)?;},
                            Shape::CollectionFlow(_)|Shape::DeferredSelection{..}=>{
                                let pairs=self.source_selections(vertices,None,&mut BTreeSet::new()).ok_or_else(||self.failure(expression.id,"장면 꼭짓점의 모든 원문 공급이 필요합니다"))?;
                                for pair in pairs {self.scene_pair(&pair,expression.id)?;}
                            },
                            Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>self.scene_pair(&Shape::Declared(args[0].clone()),expression.id)?,
                            _=>return Err(self.failure(expression.id,"장면 꼭짓점의 독립 source 좌표씨가 없습니다")),
                        }},
                        _=>unreachable!(),
                    }
                    self.declared(&TypeRef::Named(if matches!(canonical,"표준장면.평면"|"표준장면.입체") {"장면값"}else{"장면요소값"}.into()),expression.id)?
                } else if !scope.contains_key(func) && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && matches!(canonical,"토막내기"|"추가")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    // R1.2 §5's explicit private bridge. The parser's actual
                    // admitted role mapping is required; never infer a role
                    // from ordinal or re-resolve a user callable by spelling.
                    let owner=resolve_source_builtin_roles(self.program,expression.id,func,args,false)?.ok_or_else(||self.failure(expression.id,"collection builtin의 실제 source 역할 owner가 없습니다"))?;
                    let appended_value_role=owner.appended_value_role.unwrap_or("요소");
                    let roles=owner.arg_for_role.iter().map(|(role,index)|(*role,&actuals[*index])).collect::<BTreeMap<_,_>>();
                    let expected=if canonical=="토막내기" {&["차림","시작","끝"][..]}else{&["차림",appended_value_role][..]};
                    if roles.len()!=args.len() || args.len()!=expected.len() || expected.iter().any(|role|!roles.contains_key(role)) {Shape::Unknown(expression.id)}
                    else {
                        if canonical=="토막내기" {for role in ["시작","끝"] {
                            let expected=self.declared(&NumericKind::Integer.type_ref(),expression.id)?;
                            self.same_shape(&expected,roles[role],expression.id)?;
                        }}
                        let owner=match roles["차림"] {
                            Shape::BagPreview(owner)|Shape::CollectionFlow(owner)=>{
                                // 추가/토막내기 return a new immutable value.
                                // Only an actual binding write joins it back;
                                // computing and discarding a result must not
                                // add candidate elements to its input owner.
                                let source=&self.bags.nodes[self.bags.root(*owner)];
                                let seeds=source.seeds.clone();let unknown=source.unknown;
                                let fresh=self.bags.variable(None);let root=self.bags.root(fresh);
                                self.bags.nodes[root].seeds=seeds;self.bags.nodes[root].unknown=unknown;fresh
                            },
                            original=>self.bags.variable(Some(original.clone())),
                        };
                        let root=self.bags.root(owner);self.bags.nodes[root].collection_signature=true;
                        if canonical=="추가" {self.bags.nodes[root].seeds.push(Shape::Collection(vec![roles[appended_value_role].clone()].into()));}
                        // The original source T survives a zero-length slice;
                        // no runtime element or length grants that T.
                        Shape::BagPreview(owner)
                    }
                } else if !scope.contains_key(func) && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && matches!(canonical,"무작위가방.만들기"|"무작위가방.꺼내기"|"무작위가방.미리보기"|"무작위가방.남은것")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    match (canonical,actuals.as_slice()) {
                        ("무작위가방.만들기",[_,candidates])=>Shape::Bag(self.bags.variable(Some(candidates.clone()))),
                        ("무작위가방.꺼내기",[Shape::Bag(owner)])=>Shape::BagDraw(*owner),
                        ("무작위가방.미리보기",[Shape::Bag(owner),_])|("무작위가방.남은것",[Shape::Bag(owner)])=>Shape::BagPreview(*owner),
                        _=>Shape::Unknown(expression.id),
                    }
                } else if !scope.contains_key(func) && matches!(canonical,"차림"|"목록")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    Shape::Collection(actuals.into())
                } else if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && !scope.contains_key(func) && !authored_owner
                    && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && ddonirang_lang::stdlib::is_t24_statistics(canonical)
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    self.t24_result_shape(canonical, &actuals, expression.id)?
                } else if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && !scope.contains_key(func) && !authored_owner
                    && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && canonical == "평균"
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    match actuals.as_slice() {
                        [input] => match self.exact_unit_collection_result(input, expression.id) {
                            Some(result) => result,
                            None => Shape::ConditionalScalar { site: expression.id, rule: ScalarResultRule::ExactMean, args: actuals },
                        },
                        _ => Shape::Unknown(expression.id),
                    }
                } else if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && !scope.contains_key(func) && !authored_owner
                    && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && matches!(canonical, "최솟값" | "최댓값" | "범위에맞추기")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    let arity = if canonical == "범위에맞추기" { 3 } else { 2 };
                    if actuals.len() == arity {
                        match actuals.as_slice() {
                            [first @ Shape::Unit(dim), rest @ ..] if rest.iter().all(|arg| matches!(arg, Shape::Unit(other) if other == dim)) => first.clone(),
                            [first @ Shape::ExactUnit(dim), rest @ ..] if rest.iter().all(|arg| matches!(arg, Shape::ExactUnit(other) if other == dim)) => first.clone(),
                            [first @ Shape::Binary64Unit(dim), rest @ ..] if rest.iter().all(|arg| matches!(arg, Shape::Binary64Unit(other) if other == dim)) => first.clone(),
                            _ => Shape::ConditionalScalar { site: expression.id, rule: ScalarResultRule::OrderedSelection, args: actuals },
                        }
                    } else { Shape::Unknown(expression.id) }
                } else if !scope.contains_key(func) && !authored_owner
                    && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                    && matches!(canonical,"반올림"|"바닥"|"천장"|"절댓값"|"합계")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    // These registered implementations have a coarse `수` result
                    // signature. Supply only the result that the actual producer
                    // proves, without constraining an input from the consumer.
                    match (canonical, actuals.as_slice()) {
                        ("반올림", [Shape::Numeric(_), ..]) if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 =>
                            self.declared(&if args.iter().any(|arg|arg.resolved_pin.as_deref()==Some("소수아래")){
                                NumericKind::Rational.type_ref()
                            }else{NumericKind::Integer.type_ref()}, expression.id)?,
                        ("반올림", [Shape::Unit(dim) | Shape::ExactUnit(dim), ..]) if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 => Shape::ExactUnit(*dim),
                        ("반올림", [Shape::Binary64Unit(dim), ..]) => Shape::Binary64Unit(*dim),
                        ("반올림"|"바닥"|"천장", [Shape::Numeric(_)]) =>
                            self.declared(&NumericKind::Integer.type_ref(), expression.id)?,
                        ("반올림"|"바닥"|"천장", [input @ (Shape::Unit(_) | Shape::ExactUnit(_))]) => input.clone(),
                        ("절댓값", [input @ Shape::Unit(_)]) => input.clone(),
                        ("절댓값", [_]) => Shape::ConditionalScalar {site:expression.id,rule:ScalarResultRule::FixedAbsolute,args:actuals},
                        ("합계", [input]) => {
                            let exact = self.program.source_epoch == ddonirang_lang::SourceEpoch::V25;
                            match exact.then(|| self.exact_unit_collection_result(input, expression.id)).flatten() {
                                Some(result) => result,
                                None => Shape::ConditionalScalar {site:expression.id,rule:ScalarResultRule::CollectionTotal { exact },args:actuals},
                            }
                        },
                        _ => Shape::Unknown(expression.id),
                    }
                } else if let Some(ScalarMathCallableOwner::Builtin(builtin))=math_owner {
                    use ddonirang_lang::ordinary_callable::ScalarMathBuiltin as B;
                    if let (B::Sqrt | B::Sin | B::Cos, [Shape::Numeric(input)]) = (builtin, actuals.as_slice()) {
                        if self.graph.explicit_kind(*input) == Some(NumericKind::Binary64) {
                            Shape::Numeric(*input)
                        } else {
                            let expected = self.declared(&NumericKind::Approximate.type_ref(), expression.id)?;
                            self.same_shape(&expected,&actuals[0],args[0].id)?;
                            expected
                        }
                    } else if let (B::Sqrt, [Shape::Binary64Unit(dim)]) = (builtin, actuals.as_slice()) {
                        match dim.sqrt() {
                            Some(dim) if dim.is_dimensionless() => self.declared(&NumericKind::Binary64.type_ref(), expression.id)?,
                            Some(dim) => Shape::Binary64Unit(dim),
                            None => Shape::Unknown(expression.id),
                        }
                    } else if let (B::Sin | B::Cos, [Shape::Binary64Unit(dim)]) = (builtin, actuals.as_slice()) {
                        if dim.is_dimensionless() || *dim == ddonirang_core::UnitDim::ANGLE {
                            self.declared(&NumericKind::Binary64.type_ref(), expression.id)?
                        } else {
                            Shape::Unknown(expression.id)
                        }
                    } else if let [Shape::Unit(dim) | Shape::ExactUnit(dim)]=actuals.as_slice() {
                        // Existing UnitDim/registered unit owner, not the
                        // dimensionless scalar pin profile or runtime bits.
                        match builtin {
                            B::Sin|B::Cos if dim.is_dimensionless() || *dim==ddonirang_core::UnitDim::ANGLE=>self.declared(&NumericKind::Approximate.type_ref(),expression.id)?,
                            B::Sqrt=>match dim.sqrt() {Some(dim)=>self.unit_result(dim,expression.id)?,None=>Shape::Unknown(expression.id)},
                            _=>Shape::Unknown(expression.id),
                        }
                    } else if let Some(pin)=builtin.scalar_pin_type() {
                        if actuals.len()!=1 {return Err(self.failure(expression.id,"수학 함수 scalar overload는 받는자리 하나가 필요합니다"));}
                        let expected=self.declared(&pin,expression.id)?;
                        self.same_shape(&expected,&actuals[0],args[0].id)?;
                        expected
                    }else{
                        if actuals.len()!=2 {return Err(self.failure(expression.id,"atan2는 인자 두 개를 받습니다"));}
                        // A conditional result, never a constraint on the pins.
                        // Resolve source defaults first; numeric consumers must
                        // then prove both input owners independently canonical.
                        Shape::ConditionalScalar{site:expression.id,rule:ScalarResultRule::Atan2,args:actuals}
                    }
                } else if !scope.contains_key(func) && canonical == "셈수" && actuals.len() == 1 {
                    self.declared(&NumericKind::Approximate.type_ref(), expression.id)?
                } else if !scope.contains_key(func) && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    let result=self.builtin_results.get(canonical).filter(|results|results.len()==1).and_then(|results|results.first()).cloned();
                    if let Some(kind)=result {self.declared(&kind,expression.id)?}else{Shape::Unknown(expression.id)}
                } else { Shape::Unknown(expression.id) }
                    };
                    Ok(std::ops::ControlFlow::Continue(shape))
                })? {
                    std::ops::ControlFlow::Break(shape) => return Ok(shape),
                    std::ops::ControlFlow::Continue(shape) => shape,
                }
            }
            ExprKind::FunctionBlock{statements,result}=>{
                self.block_result_sources.insert(expression.id, (result.id, matches!(result.kind, ExprKind::Var(_))));
                // A function owns a new result context, not the caller's named
                // ResultPlace. Keep call-graph recursion tracking independent.
                let caller_results=std::mem::take(&mut self.active_result_owners);
                let checked=(||{
                    let mut nested=scope.clone();self.statements(statements.id,&mut nested,&statements.stmts,None)?;
                    self.expression(statements.id,&mut nested,result)
                })();
                self.active_result_owners=caller_results;checked?
            }
            ExprKind::Thunk(body) => {
                self.statements(body.id, &mut scope.clone(), &body.stmts, None)?;
                Shape::Unknown(expression.id)
            }
            ExprKind::FieldAccess { target, field, .. } => {
                self.storage_reads.insert(expression.id, StorageReadSource {
                    target: target.id, variable: matches!(target.kind, ExprKind::Var(_)),
                    selector: StorageReadSelector::Field(field.clone()),
                });
                let target = self.expression(scope_id, scope, target)?;
                if matches!(&target,Shape::EquationRelation) && matches!(field.as_str(),"왼쪽"|"오른쪽") {
                    self.shapes.insert(expression.id,Shape::MathFormula);
                    return Ok(Shape::MathFormula);
                } else if matches!(&target,Shape::EquationSolution) && field=="값" {
                    self.shapes.insert(expression.id,Shape::EquationAnswer);
                    return Ok(Shape::EquationAnswer);
                } else if matches!(&target,Shape::EquationSolution) && matches!(field.as_str(),"왼쪽입력"|"오른쪽입력") {
                    self.shapes.insert(expression.id,Shape::EquationInputs);
                    return Ok(Shape::EquationInputs);
                } else if self.admitted_input_event(&target) {
                    // The existing typed projection supplies these values:
                    // receive_ordinal is an integer; Number/Coordinate raw is
                    // Fixed64. Runtime still rejects a field absent on the
                    // selected event kind; a Pack with the same names is not
                    // this source owner.
                    let kind = match field.as_str() {
                        "순서" => Some(TypeRef::Named("바른수".into())),
                        "수값" => Some(TypeRef::Named("셈수".into())),
                        "좌표값" => Some(TypeRef::Applied {name:"차림".into(),args:vec![TypeRef::Named("셈수".into())]}),
                        "채널" | "종류" => Some(TypeRef::Named("글".into())),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        let shape = self.declared(&kind, expression.id)?;
                        self.shapes.insert(expression.id, shape.clone());
                        return Ok(shape);
                    }
                }
                if let Shape::BagDraw(owner)=target {
                    let shape=match field.as_str() {"값"=>Shape::BagElement(owner),"가방"=>Shape::Bag(owner),_=>Shape::Unknown(expression.id)};
                    self.shapes.insert(expression.id,shape.clone());return Ok(shape);
                }
                // A source Pack already carries independently analyzed field
                // expressions (also used by formula injection). Project only
                // from that actual receiver fact, never a runtime map or a
                // global name that happens to spell the same field.
                if let Shape::FormulaInjection(fields)=&target {
                    let shape=fields.get(field).cloned().unwrap_or(Shape::Unknown(expression.id));
                    self.shapes.insert(expression.id,shape.clone());return Ok(shape);
                }
                // The field's declaration supplies its type. Neither the
                // field spelling alone nor an evaluated Pack is an owner.
                if let Some((owner_type, field_type)) = self.selected_nominal_field(&target, field) {
                    self.selection_equalities.push((expression.id, target.clone(), Shape::Declared(owner_type)));
                    let shape = self.declared(&field_type, expression.id)?;
                    self.selected_nominal_field_sites.insert(expression.id);
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(shape);
                }
                let field_type = match target {
                    Shape::T24PairRecord(fields) => {
                        if let Some(TypeRef::Named(name)) = fields.get(field) {
                            if let Some((base, unit)) = name.split_once('@') {
                                if let Some(dim) = ddonirang_core::UnitDim::parse_canonical(unit) {
                                    let shape = match base {
                                        "수" => Some(Shape::ExactUnit(dim)),
                                        "8셈수" => Some(Shape::Binary64Unit(dim)),
                                        _ => None,
                                    };
                                    if let Some(shape) = shape {
                                        self.shapes.insert(expression.id, shape.clone()); return Ok(shape);
                                    }
                                }
                            }
                        }
                        fields.get(field).cloned()
                    },
                    Shape::Declared(TypeRef::Named(owner)) => self.records.get(&owner)
                        .or_else(||self.nominal_fields.get(&owner))
                        .or_else(||self.payload_fields.get(&owner).and_then(Option::as_ref))
                        .and_then(|fields| fields.get(field)).cloned(),
                    _ => None,
                };
                if let Some(kind) = field_type { self.declared(&kind, expression.id)? }
                else { Shape::Unknown(expression.id) }
            }
            ExprKind::Suffix { value: target, at:ddonirang_lang::AtSuffix::Unit(symbol) }=>{
                let input = self.expression(scope_id,scope,target)?;
                let exact = matches!(input, Shape::ExactUnit(_)) || matches!(input, Shape::Numeric(variable)
                    if self.graph.explicit_kind(variable) == Some(NumericKind::Rational));
                match ddonirang_core::units::unit_spec_from_symbol(symbol) {
                    Some(spec) if self.exact_quantity_dimension(&input).is_some() => {
                        let previous = self.exact_quantity_dimension(&input).unwrap();
                        if !previous.is_dimensionless() && previous != spec.dim { return Err(self.failure(expression.id, "정확수의 단위 차원이 다릅니다")); }
                        Shape::Declared(TypeRef::Named(ddonirang_core::exact_number::exact_number_type_name(spec.dim)))
                    }
                    Some(spec) if exact => Shape::ExactUnit(spec.dim),
                    Some(spec) => Shape::Unit(spec.dim),
                    None => Shape::Unknown(expression.id),
                }
            }
            ExprKind::Suffix { value: target, .. }
            | ExprKind::Eval { thunk: target, .. } | ExprKind::Nuance { expr: target, .. } => {
                self.expression(scope_id, scope, target)?; Shape::Unknown(expression.id)
            }
            _ => Shape::Unknown(expression.id),
        }};
        let literal_tree = if expression.numeric_literal_source.is_some() { true }
            else if let Some(operand) = expression.source_negated_operand() { self.literal_trees.contains(&operand.id) }
            else if let ExprKind::Infix {left,op,right} = &expression.kind {
                matches!(op.as_str(), "+"|"-"|"*"|"/") && self.literal_trees.contains(&left.id) && self.literal_trees.contains(&right.id)
            } else { false };
        if literal_tree { self.literal_trees.insert(expression.id); }
        self.shapes.insert(expression.id, shape.clone());
        Ok(shape)
    }

    fn statements(&mut self, scope_id: NodeId, scope: &mut Scope, statements: &[Stmt], callable: Option<&SeedDef>) -> Result<(), String> {
        for statement in statements {
            match statement {
                Stmt::Mutate { id, target, value, .. }
                | Stmt::ResultFlow { id, destination: target, producer: value, .. } => {
                    self.project_write_statement(scope_id, scope, statement, id, target, value, callable)?;
                }
                _ => self.project_nonwrite_statement(scope_id, scope, statement, callable)?,
            }
        }
        Ok(())
    }

    // The static call chain often enters a result write in each body. Keep
    // unrelated statement scratch outside that recursion frame.
    #[inline(never)]
    fn project_write_statement(&mut self, scope_id: NodeId, scope: &mut Scope, statement: &Stmt,
        id: &NodeId, target: &Expr, value: &Expr, callable: Option<&SeedDef>) -> Result<(), String> {
        self.record_root_capture_write(*id,target,scope,callable);
        self.record_storage_write(scope, *id, target, value);
        let expected_function=if let ExprKind::Var(name)=&target.kind{
            callable.filter(|seed|seed.canonical_name==*name).and_then(|seed|seed.result_type.as_ref())
                .filter(|kind|matches!(kind,TypeRef::Function{..})).cloned()
                .or_else(||scope.get(name).and_then(|(_,shape)|match shape{Shape::Declared(kind @ TypeRef::Function{..})=>Some(kind.clone()),_=>None}))
        }else{None};
        let actual=if let Some(kind)=&expected_function{self.expression_expected(scope_id,scope,value,kind)?}else{self.expression(scope_id,scope,value)?};
        let actual = if matches!(statement, Stmt::Mutate { keep_on_failure: Some(_), .. }) {
            match &actual {
                Shape::T24PairResult(fields) => Shape::T24PairRecord(fields.clone()),
                Shape::Declared(TypeRef::Applied { name, args }) => {
                    let (success, _) = ddonirang_lang::sum_owner::resolve_result_type_arguments(name, args)
                        .map_err(|_| self.failure(value.id, "E_CONDITIONAL_REBINDING_RESULT: 해보고에는 공급된 맺음 씨가 필요합니다"))?;
                    self.declared(success, value.id)?
                }
                _ => return Err(self.failure(value.id, "E_CONDITIONAL_REBINDING_RESULT: 해보고에는 공급된 맺음 씨가 필요합니다")),
            }
        } else { actual };
        if let ExprKind::Var(name) = &target.kind {
            if let Some(seed) = callable.filter(|seed| seed.canonical_name == *name) {
                self.callable_return(seed,&actual,*id,value.id)?;
                self.record_result_write(seed.id, *id, value, matches!(statement, Stmt::Mutate { keep_on_failure: Some(_), .. }));
            } else if let Some((owner, expected)) = scope.get(name).cloned() {
                // An inferred absence does not issue a payload
                // type. Adopt the first independently supplied
                // source owner, as the existing runtime does;
                // an explicit `:없음` declaration is not widened.
                if self.inferred_absences.contains(&owner)
                    && !matches!(&actual,Shape::Unknown(_))
                    && !matches!(&actual,Shape::Declared(TypeRef::Named(name)) if name=="없음") {
                    self.bindings.insert(owner,actual.clone());
                    scope.insert(name.clone(),(owner,actual.clone()));
                    self.inferred_absences.remove(&owner);
                } else {
                self.value_use(&expected,&actual,*id,value.id).map_err(|error| {
                    if let Some(kind)=self.pattern_binding_types.get(&owner) {
                        format!("E_RUNTIME_TYPE_MISMATCH: 핀={name} 기대={kind:?}; 실행 전 {}",self.failure(value.id,&error))
                    }else{error}
                })?;
                }
            }
            else {
                let owner = BindingOwner { scope: scope_id, declaration: *id };
                if self.root_world_hook && callable.is_none() {
                    self.implicit_world_hook_bindings.insert(*id);
                }
                let actual=self.collection_binding(owner,actual);
                if matches!(&actual,Shape::Declared(TypeRef::Named(name)) if name=="없음") {self.inferred_absences.insert(owner);}
                self.bindings.insert(owner, actual.clone()); scope.insert(name.clone(), (owner, actual));
            }
            if let Some((owner,shape))=scope.get(name) {
                if self.selected_nominal_field_sites.contains(&value.id) {
                    self.selected_nominal_field_bindings.insert(*owner);
                }
                self.shapes.insert(target.id,shape.clone());
            }
            if callable.is_some_and(|seed|seed.seed_kind==ddonirang_lang::SeedKind::Umjikssi && seed.canonical_name!=*name)
                || self.root_world_hook && callable.is_none() {
                if let Some((owner,shape))=scope.get(name).cloned().filter(|(owner,_)|!self.lexical_locals.contains(owner)) {
                    if let Some((_,previous))=self.callable_globals.get(name).cloned() {self.same_shape(&previous,&shape,*id)?;}
                    else {self.callable_globals.insert(name.clone(),(owner,shape));}
                }
            }
        } else {
            let expected = self.expression(scope_id, scope, target)?;
            // The existing non-scalar place owner still checks
            // writes. Unknown grants no numeric saved descriptor.
            if !matches!(expected,Shape::Unknown(_)) {
                self.value_use(&expected,&actual,*id,value.id).map_err(|error|self.replacement_failure(target,&actual,error))?;
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn project_nonwrite_statement(&mut self, scope_id: NodeId, scope: &mut Scope, statement: &Stmt,
        callable: Option<&SeedDef>) -> Result<(), String> {
        match statement {
            Stmt::DerivedBinding {id,name,value,..} => {
                let actual=self.expression(scope_id,scope,value)?;
                if let Some((_,expected))=scope.get(name).cloned() {self.same_shape(&expected,&actual,*id)?;}
                let owner=BindingOwner {scope:scope_id,declaration:*id};
                self.bindings.insert(owner,actual.clone());
                scope.insert(name.clone(),(owner,actual.clone()));
                if scope_id==self.program.id {self.callable_globals.insert(name.clone(),(owner,actual));}
            }
            Stmt::SumDefinition{name,branches,..}=>{self.sums.insert(name.clone(),branches.clone());}
            Stmt::Definition { id, name, type_ref, value, reaction, .. } => {
                if self.program.source_epoch==ddonirang_lang::SourceEpoch::V25 && matches!(type_ref,TypeRef::Infer) && matches!(value.kind,ExprKind::SeedLiteral{..}) {
                    return Err(self.failure(value.id,"E_CHECK_FUNCTION_TYPE_REQUIRED: 보관할 함수값의 함수씨를 명시하세요"));
                }
                let actual = if let (Some(registration),ExprKind::Thunk(body))=(reaction,&value.kind) {
                    // A registered provider has its own declared payload
                    // pin. Analyze its body under that source scope, not
                    // the receiver's ambient locals or runtime Pack shape.
                    let pin=&registration.payload;
                    let shape=self.declared(&pin.type_ref,pin.id)?;
                    let owner=BindingOwner{scope:body.id,declaration:pin.id};
                    let mut nested=scope.clone();
                    self.lexical_locals.insert(owner);
                    nested.insert(pin.pin_name.clone(),(owner,shape));
                    self.statements(body.id,&mut nested,&body.stmts,None)?;
                    Shape::Unknown(value.id)
                }else{self.expression_expected(scope_id,scope,value,type_ref)?};
                // Bare 차림 validates the collection category; it must
                // not erase the element owners supplied by authored AST.
                // Use the same source-binding path as inferred lists and
                // bare collection parameters, never runtime value shape.
                let source_collection=matches!(type_ref,TypeRef::Named(name) if name=="차림")
                    && source_collection_owner(&actual);
                let mut shape = if matches!(type_ref, TypeRef::Infer) { actual } else {
                    let expected = self.declared(type_ref, *id)?;
                    self.value_use(&expected, &actual, *id, value.id)?;
                    if source_collection {actual}else{expected}
                };
                let owner = scope.get(name).filter(|(owner,_)|owner.declaration==*id).map(|(owner,_)|*owner)
                    .unwrap_or(BindingOwner { scope: scope_id, declaration: *id });
                if matches!(type_ref,TypeRef::Infer) || source_collection {shape=self.collection_binding(owner,shape);}
                if matches!(type_ref,TypeRef::Infer) && matches!(&shape,Shape::Declared(TypeRef::Named(name)) if name=="없음") {
                    self.inferred_absences.insert(owner);
                }
                if self.selected_nominal_field_sites.contains(&value.id) {
                    self.selected_nominal_field_bindings.insert(owner);
                }
                self.bindings.insert(owner, shape.clone()); scope.insert(name.clone(), (owner, shape.clone()));
                self.lexical_locals.insert(owner);
                if scope_id==self.program.id {self.callable_globals.insert(name.clone(),(owner,shape));}
            }
            Stmt::DeclBlock { items, .. } => for item in items {
                self.declaration_item(scope_id,scope,item)?;
                if item.name=="프레임수" && item.value.is_some()
                    && (scope_id==self.program.id || callable.is_some_and(|seed|seed.seed_kind==ddonirang_lang::SeedKind::Umjikssi)) {
                    if let (Some((_,previous)),Some((_,current)))=(self.callable_globals.get(&item.name).cloned(),scope.get(&item.name).cloned()) {
                        self.same_shape(&previous,&current,item.id)?;
                    }
                }
                // Initialized 채비 already publishes a resource in the
                // runtime's 움직씨 path. Supply that authored owner to
                // callees too; do not derive it from a saved/default value.
                if item.value.is_some() && callable.is_some_and(|seed|seed.seed_kind==ddonirang_lang::SeedKind::Umjikssi) {
                    if let Some(binding)=scope.get(&item.name) {
                        self.callable_globals.insert(item.name.clone(),binding.clone());
                    }
                }
            },
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => { self.expression(scope_id, scope, expr)?; }
            Stmt::Return { value, .. } => {
                let actual=self.expression(scope_id,scope,value)?;
                if let Some(seed)=callable {
                    self.callable_return(seed,&actual,value.id,value.id)?;
                    self.record_result_write(seed.id, value.id, value, false);
                }
            }
            Stmt::If { condition, then_body, else_body, .. } => {
                self.expression(scope_id, scope, condition)?;
                self.statements(scope_id, &mut scope.clone(), &then_body.stmts, callable)?;
                if let Some(body) = else_body { self.statements(scope_id, &mut scope.clone(), &body.stmts, callable)?; }
            }
            Stmt::Hook{body,..}=>{
                let old=self.root_world_hook;
                if callable.is_none() && scope_id==self.program.id {self.root_world_hook=true;}
                let result=self.statements(scope_id,&mut scope.clone(),&body.stmts,callable);
                self.root_world_hook=old;result?;
            }
            Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => {
                self.statements(scope_id, &mut scope.clone(), &body.stmts, callable)?;
            }
            Stmt::While { condition, body, .. } | Stmt::Guard { condition, body, .. }
            | Stmt::HookWhenBecomes { condition, body, .. } | Stmt::HookWhile { condition, body, .. } => {
                self.expression(scope_id, scope, condition)?;
                self.statements(scope_id, &mut scope.clone(), &body.stmts, callable)?;
            }
            Stmt::Choose {branches,else_body,..} => {
                for branch in branches {
                    self.expression(scope_id,scope,&branch.condition)?;
                    self.statements(scope_id,&mut scope.clone(),&branch.body.stmts,callable)?;
                }
                self.statements(scope_id,&mut scope.clone(),&else_body.stmts,callable)?;
            }
            Stmt::ForEach {id,span,item,item_type,iterable,body,..} => {
                self.source_sites.insert(*id,*span);
                let iterable=self.expression(scope_id,scope,iterable)?;
                // The parser represents an omitted element annotation
                // with Some(Infer) too. It is not a declared type owner.
                let shape=if let Some(kind)=item_type.as_ref().filter(|kind|!matches!(kind,TypeRef::Infer)) {
                    let expected=self.declared(kind,*id)?;
                    if let Shape::Collection(items)=&iterable {for actual in items.iter() {self.same_shape(&expected,actual,*id)?;}}
                    else if matches!(&iterable, Shape::Declared(TypeRef::Named(name)) if name == "범위값") {
                        let actual = self.declared(&NumericKind::Integer.type_ref(), *id)?;
                        self.same_shape(&expected, &actual, *id)?;
                    }
                    else if matches!(iterable,Shape::CollectionFlow(_)|Shape::DeferredSelection{..}) {
                        let actual=self.select_one(iterable.clone(),None,*id)?;
                        self.same_shape(&expected,&actual,*id)?;
                    }
                    expected
                } else if matches!(&iterable, Shape::Declared(TypeRef::Named(name)) if name == "범위값") {
                    self.declared(&NumericKind::Integer.type_ref(), *id)?
                } else if let Shape::BagPreview(owner)=&iterable {Shape::BagElement(*owner)
                } else if matches!(iterable,Shape::CollectionFlow(_)|Shape::DeferredSelection{..}) {
                    self.select_one(iterable.clone(),None,*id)?
                } else if let Shape::Declared(TypeRef::Applied{name,args})=&iterable {
                    if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림" && args.len()==1 {self.declared(&args[0],*id)?}
                    else {Shape::Unknown(*id)}
                } else if let Shape::Collection(items)|Shape::CollectionSlice(items)=iterable {
                    Shape::SelectionCandidates(items)
                } else {Shape::Unknown(*id)};
                self.foreach_sources.entry(*id).or_default().push((shape.clone(), scope.get(item).cloned()));
                let mut nested=scope.clone();
                let owner=BindingOwner{scope:body.id,declaration:*id};self.lexical_locals.insert(owner);
                nested.insert(item.clone(),(owner,shape));
                self.statements(body.id,&mut nested,&body.stmts,callable)?;
            }
            Stmt::Quantifier {id,variable,domain,body,..} => {
                let shape=self.declared(domain,*id)?;
                let mut nested=scope.clone();
                nested.insert(variable.clone(),(BindingOwner{scope:body.id,declaration:*id},shape));
                self.statements(body.id,&mut nested,&body.stmts,callable)?;
            }
            Stmt::Try {id,action,mode,body,..} => {
                let shape=self.expression(scope_id,scope,action)?;
                let mut nested=scope.clone();
                let owner = BindingOwner { scope: body.id, declaration: *id };
                match mode {
                    ddonirang_lang::TryMode::Probe => {
                        self.branch_previous_sources.entry((*id, "그것".into())).or_default().push(scope.get("그것").cloned());
                        nested.insert("그것".into(), (owner, shape));
                    }
                    ddonirang_lang::TryMode::Recovery { cause_span } => {
                        let Shape::Declared(TypeRef::Applied { name, args }) = &shape else {
                            return Err(self.failure(action.id, "해보고 안되면에는 맺음 씨의 값이 필요합니다"));
                        };
                        let (_, failure) = ddonirang_lang::sum_owner::resolve_result_type_arguments(name, args)
                            .map_err(|_| self.failure(action.id, "해보고 안되면에는 맺음 씨의 값이 필요합니다"))?;
                        if cause_span.is_some() {
                            let default_failure = TypeRef::Named("글".into());
                            let cause = self.declared(failure.unwrap_or(&default_failure), *id)?;
                            self.lexical_locals.insert(owner);
                            self.branch_previous_sources.entry((*id, "까닭".into())).or_default().push(scope.get("까닭").cloned());
                            nested.insert("까닭".into(), (owner, cause));
                        }
                    }
                }
                self.statements(body.id,&mut nested,&body.stmts,callable)?;
            }
            Stmt::Receive {id,sender,binding,payload_type,condition,body,..} => {
                if let Some(sender)=sender {self.expression(scope_id,scope,sender)?;}
                let mut nested=scope.clone();
                if let Some(name)=binding {
                    let shape=if let Some(kind)=payload_type {self.declared(&TypeRef::Named(kind.clone()),*id)?}else{Shape::Unknown(*id)};
                    nested.insert(name.clone(),(BindingOwner{scope:body.id,declaration:*id},shape));
                }
                if let Some(condition)=condition {self.expression(body.id,&mut nested,condition)?;}
                self.statements(body.id,&mut nested,&body.stmts,callable)?;
            }
            Stmt::Send {sender,payload,receiver,..} => {
                if let Some(sender)=sender {self.expression(scope_id,scope,sender)?;}
                self.expression(scope_id,scope,payload)?;self.expression(scope_id,scope,receiver)?;
            }
            Stmt::Contract {condition,then_body,else_body,..} => {
                self.expression(scope_id,scope,condition)?;
                if let Some(body)=then_body {self.statements(scope_id,&mut scope.clone(),&body.stmts,callable)?;}
                self.statements(scope_id,&mut scope.clone(),&else_body.stmts,callable)?;
            }
            Stmt::SumMatch {id,subject,arms,default_body,..} => {
                let subject_shape=self.expression(scope_id,scope,subject)?;
                for arm in arms {
                    let mut nested=scope.clone();
                    let schema=self.sum_payload(&arm.owner,&arm.applied_owner,&arm.branch,arm.span);
                    for binding in &arm.binder {
                        let kind=schema.as_ref().and_then(|pins|pins.iter().find(|pin|pin.binder==binding.pin)).map(|pin|pin.type_ref.clone());
                        let shape=match (&subject_shape,&kind) {
                            (Shape::T24PairResult(fields),Some(TypeRef::Named(name))) if name == "묶음" && arm.branch=="잘됨" => Shape::T24PairRecord(fields.clone()),
                            (_,Some(kind))=>self.declared(kind,binding.id)?,
                            _=>Shape::Unknown(binding.id),
                        };
                        let owner=BindingOwner{scope:arm.id,declaration:binding.id};self.lexical_locals.insert(owner);
                        if let Some(kind)=kind {self.pattern_binding_types.insert(owner,kind);}
                        self.branch_previous_sources.entry((*id, binding.pin.clone())).or_default().push(scope.get(&binding.pin).cloned());
                        nested.insert(binding.pin.clone(),(owner,shape));
                    }
                    self.statements(arm.id,&mut nested,&arm.body.stmts,callable)?;
                }
                if let Some(body)=default_body {self.statements(scope_id,&mut scope.clone(),&body.stmts,callable)?;}
            }
            Stmt::PublicObservation { fields, .. } => for field in fields { self.expression(scope_id, scope, &field.value)?; },
            Stmt::MetaBlock { .. } | Stmt::Pragma { .. } | Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } | Stmt::SumDefinition { .. } => {},
            Stmt::Mutate { .. } | Stmt::ResultFlow { .. } => unreachable!("write handled by statements"),
        }
        Ok(())
    }

}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BindingOwner { pub scope: NodeId, pub declaration: NodeId }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Variable(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DefaultPreference { Integer, IntegerDivision, Decimal }

impl DefaultPreference {
    fn kind(self) -> NumericKind {
        match self {
            Self::Integer => NumericKind::Integer,
            Self::IntegerDivision => NumericKind::Rational,
            Self::Decimal => NumericKind::Approximate,
        }
    }
}

#[derive(Clone, Debug)]
struct Component {
    parent: usize,
    size: usize,
    required: Option<(NumericKind, NodeId)>,
    preference: DefaultPreference,
    allowed: u8,
}

#[derive(Clone, Debug)]
struct Operation { left: Variable, right: Variable, result: Variable, op: String, site: NodeId }

/// Pending projection state; no evaluated values or process-wide registry.
#[derive(Default, Debug, Clone)]
pub(crate) struct NumericConstraints {
    components: Vec<Component>,
    bindings: BTreeMap<BindingOwner, Variable>,
    operations: Vec<Operation>,
}

impl NumericConstraints {
    // F5-GA[NUMERIC-ID]: compilation-local IDs come from this append-only graph (or its index-preserving clone); only distinct roots are joined.
    pub(crate) fn variable(&mut self, preference: DefaultPreference) -> Variable {
        let index = self.components.len();
        self.components.push(Component { parent: index, size: 1, required: None, preference, allowed: 0b11_1111 });
        Variable(index)
    }

    pub(crate) fn binding(&mut self, owner: BindingOwner) -> Variable {
        if let Some(variable) = self.bindings.get(&owner) { return *variable; }
        let variable = self.variable(DefaultPreference::Integer);
        self.bindings.insert(owner, variable);
        variable
    }

    fn root(&self, variable: Variable) -> usize {
        let mut index = variable.0;
        while self.components[index].parent != index { index = self.components[index].parent; }
        index
    }

    fn explicit_kind(&self, variable: Variable) -> Option<NumericKind> {
        self.components[self.root(variable)].required.map(|(kind, _)| kind)
    }

    fn conflict(left: (NumericKind, NodeId), right: (NumericKind, NodeId)) -> String {
        let conversion = match (left.0, right.0) {
            (NumericKind::Rational, NumericKind::Approximate | NumericKind::Binary64)
            | (NumericKind::Approximate | NumericKind::Binary64, NumericKind::Rational) =>
                " 근삿값이 필요한 자리에는 (값 셈수로)를 쓰세요. 정확한 수가 필요한 자리에는 같은 수 씨를 쓰거나 (값 나눔수로)로 현재 값을 명시적으로 바꾸세요.",
            _ => "",
        };
        format!("E_TYPE_MISMATCH: 하나의 수 결속에 서로 다른 씨가 요구됩니다: {:?} (원문 노드 {}) / {:?} (원문 노드 {}){conversion}",
            left.0.type_ref(), left.1, right.0.type_ref(), right.1)
    }

    pub(crate) fn require(&mut self, variable: Variable, kind: NumericKind, site: NodeId) -> Result<(), String> {
        let root = self.root(variable);
        if let Some(previous) = self.components[root].required {
            if previous.0 != kind { return Err(Self::conflict(previous, (kind, site))); }
        }
        self.restrict(variable, kind.bit(), site)?;
        self.components[root].required.get_or_insert((kind, site));
        Ok(())
    }

    /// Equality of unresolved constraints, not a conversion of issued values.
    /// Check conflicts before publishing a union so an error leaves it intact.
    pub(crate) fn same(&mut self, left: Variable, right: Variable) -> Result<(), String> {
        let (left, right) = (self.root(left), self.root(right));
        if left == right { return Ok(()); }
        // Union by size bounds root walks without recursion or an unbounded
        // cycle/fixed-point search. Index is only the deterministic tie break.
        let left_size = self.components[left].size;
        let right_size = self.components[right].size;
        let (parent, child) = if left_size > right_size || left_size == right_size && left < right {
            (left, right)
        } else { (right, left) };
        let (a, b) = (&self.components[parent], &self.components[child]);
        if let (Some(a), Some(b)) = (a.required, b.required) {
            if a.0 != b.0 { return Err(Self::conflict(a, b)); }
        }
        let required = a.required.or(b.required);
        let preference = a.preference.max(b.preference);
        let allowed = a.allowed & b.allowed;
        if allowed == 0 { return Err("E_TYPE_MISMATCH: 같은 수 결속의 정적 제약이 충돌합니다".into()); }
        // F5-GA[NUMERIC-SIZE]: disjoint root sizes sum to at most the number of allocated components, so usize addition cannot overflow.
        let size = a.size.checked_add(b.size).expect("disjoint component count fits allocated nodes");
        self.components[parent].required = required;
        self.components[parent].preference = preference;
        self.components[parent].size = size;
        self.components[parent].allowed = allowed;
        self.components[child].parent = parent;
        Ok(())
    }

    /// Called only after the complete compilation's constraints are collected.
    pub(crate) fn resolved(&self, variable: Variable) -> NumericKind {
        // F5-GA[NUMERIC-DOMAIN]: initial five-bit domains are nonempty; same/restrict reject zero before publishing, and never add bits.
        let component = &self.components[self.root(variable)];
        let preferred = component.required.map(|(kind, _)| kind).unwrap_or_else(|| component.preference.kind());
        if component.allowed & preferred.bit() != 0 { preferred }
        else { NumericKind::all().into_iter().find(|kind| component.allowed & kind.bit() != 0).expect("nonempty numeric domain") }
    }

    fn restrict(&mut self, variable: Variable, allowed: u8, site: NodeId) -> Result<bool, String> {
        let root = self.root(variable);
        let previous = self.components[root].allowed;
        let next = previous & allowed;
        if next == 0 { return Err(format!("E_TYPE_MISMATCH: 원문 노드 {site}의 수 연산 제약을 만족하는 씨가 없습니다")); }
        self.components[root].allowed = next;
        Ok(previous != next)
    }

    fn operation(&mut self, left: Variable, right: Variable, op: &str, site: NodeId) -> Variable {
        let preference = if op == "/" { DefaultPreference::IntegerDivision } else { DefaultPreference::Integer };
        let result = self.variable(preference);
        self.operations.push(Operation { left, right, result, op: op.into(), site });
        result
    }

    fn propagate(&mut self, incidence: &[Vec<usize>], initial: impl IntoIterator<Item=usize>) -> Result<(), String> {
        // F5-GA[NUMERIC-QUEUE]: finish builds incidence from enumerate(); propagation changes domains only, not graph or operation lengths.
        // Each domain shrinks at most five times. An operation is requeued
        // only when a participating component shrinks, not by full rescans.
        let mut pending = VecDeque::new();
        let mut queued = vec![false; self.operations.len()];
        for index in initial { if !queued[index] { pending.push_back(index); queued[index] = true; } }
        while let Some(index) = pending.pop_front() {
                queued[index] = false;
                let operation = self.operations[index].clone();
                use NumericKind::{Approximate as A, BigInteger as B, Factor as F, Integer as I, Rational as R};
                let binary64 = NumericKind::Binary64;
                let mut signatures = vec![(I,I,if operation.op == "/" { R } else { I }), (A,A,A), (R,R,R), (I,R,R), (R,I,R),
                    (binary64, binary64, binary64), (I, binary64, binary64), (binary64, I, binary64)];
                match operation.op.as_str() {
                    "+" | "-" => signatures.extend([(B,B,B),(F,F,R)]),
                    "*" => signatures.extend([(B,B,B),(F,F,F)]),
                    "/" => signatures.push((B,B,R)),
                    _ => return Err("E_TYPE_MISMATCH: 정적 수 연산 서명이 없습니다".into()),
                }
                let domains = [operation.left, operation.right, operation.result].map(|variable| self.components[self.root(variable)].allowed);
                let mut supported = [0_u8; 3];
                for (left, right, result) in signatures {
                    let signature = [left, right, result].map(NumericKind::bit);
                    if signature.iter().zip(domains).all(|(kind, domain)| kind & domain != 0) {
                        for (supported, kind) in supported.iter_mut().zip(signature) { *supported |= kind; }
                    }
                }
                for (variable, allowed) in [operation.left, operation.right, operation.result].into_iter().zip(supported) {
                    if self.restrict(variable, allowed, operation.site)? {
                        for next in &incidence[self.root(variable)] {
                            if !queued[*next] { pending.push_back(*next); queued[*next] = true; }
                        }
                    }
                }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), String> {
        let mut incidence = vec![Vec::new(); self.components.len()];
        for (index, operation) in self.operations.iter().enumerate() {
            for variable in [operation.left, operation.right, operation.result] { incidence[self.root(variable)].push(index); }
        }
        self.propagate(&incidence, 0..self.operations.len())?;
        let mut roots = (0..self.components.len()).filter(|index| self.components[*index].parent == *index).collect::<Vec<_>>();
        roots.sort_by_key(|index| (std::cmp::Reverse(self.components[*index].preference), *index));
        for root in roots {
            let variable = Variable(root);
            let kind = self.resolved(variable);
            if self.restrict(variable, kind.bit(), 0)? { self.propagate(&incidence, incidence[root].iter().copied())?; }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projection(source: &str) -> Result<(CanonProgram, NumericConstraintPlan), String> {
        let mut program = ddonirang_lang::parse_v25(source, "numeric-plan.ddn").map_err(|error| format!("{error:?}"))?;
        ddonirang_lang::canonicalize(&mut program).map_err(|error| format!("{error:?}"))?;
        let plan = NumericConstraintPlan::compile(&program,&HashSet::new())?;
        Ok((program, plan))
    }

    #[test]
    fn projection_disjoint_overload_result_is_owned_by_selected_input_domain() {
        let integer = "(값:바른수) 두배:바른수:셈씨 := { 두배 <- 값 * 2. }.\n";
        let text = "(값:글) 두배:글:셈씨 := { 두배 <- 값. }.\n";
        for definitions in [format!("{integer}{text}"), format!("{text}{integer}")] {
            let source = format!("{definitions}((3) 두배 + 1) 보여주기.\n(\"가\") 두배 보여주기.");
            let (program, plan) = projection(&source).unwrap();
            let Stmt::Show { expr, .. } = &program.root_stmts[0] else { panic!("output") };
            let ExprKind::Infix { left, .. } = &expr.kind else { panic!("arithmetic") };
            let numeric = &plan.source_calls[&left.id];
            assert_eq!(numeric.definition().result_type, Some(TypeRef::Named("바른수".into())));
            let Stmt::Show { expr, .. } = &program.root_stmts[1] else { panic!("output") };
            assert_eq!(plan.source_calls[&expr.id].definition().result_type, Some(TypeRef::Named("글".into())));
            assert_ne!(numeric.definition().id, plan.source_calls[&expr.id].definition().id);
        }
    }
    #[test]
    fn projection_keeps_broad_overload_result_contract() {
        let source = "(입력값:글) 같은결과:값:셈씨 := { 같은결과 <- 7. }.\n(입력값:바른수) 같은결과:값:셈씨 := { 같은결과 <- 7 셈수로. }.\n";
        assert!(projection(&format!("{source}((\"글\") 같은결과 + 1) 보여주기.")).is_err());
        let (program, plan) = projection(&format!("{source}(\"글\") 같은결과 보여주기.")).unwrap();
        let Stmt::Show { expr, .. } = &program.root_stmts[0] else { panic!("output") };
        assert_eq!(plan.expressions.get(&expr.id), Some(&TypeRef::Named("값".into())));
    }
    #[test]
    fn projection_actual_linear_composition_keeps_loop_source_owners() {
        let source=include_str!("../../../../solutions/seamgrim_ui_mvp/samples/alpha2_linear_composition.ddn");
        let mut program=ddonirang_lang::parse_v25(source,"linear-source.ddn").unwrap();
        ddonirang_lang::canonicalize(&mut program).unwrap();
        NumericConstraintPlan::compile(&program,&HashSet::new()).unwrap();
    }

    #[test]
    fn projection_collects_future_assignment_without_retyping() {
        let (program, plan) = projection("시간 <- 0. 간격 <- 0.02. 시간 <- 시간+간격. 위치 <- 0.").unwrap();
        let first = match &program.root_stmts[0] { Stmt::Mutate { value, .. } => value.id, _ => panic!("initial assignment") };
        let index = match program.root_stmts.last().unwrap() { Stmt::Mutate { value, .. } => value.id, _ => panic!("index assignment") };
        assert_eq!(plan.literals[&first], NumericKind::Approximate);
        assert_eq!(plan.literals[&index], NumericKind::Integer);
    }

    #[test]
    fn projection_aliases_share_immutable_aggregate_structure() {
        let constructors:[fn(Arc<[Shape]>)->Shape;4]=[
            Shape::Tuple,Shape::Collection,Shape::CollectionSlice,Shape::SelectionCandidates,
        ];
        for constructor in constructors {
            let mut shape=Shape::Numeric(Variable(0));
            for _ in 0..64 {shape=constructor(Arc::from([shape.clone(),shape]));}
            let copy=shape.clone();
            let children=|shape:&Shape|match shape {
                Shape::Tuple(items)|Shape::Collection(items)|Shape::CollectionSlice(items)|Shape::SelectionCandidates(items)=>Some(items.clone()),
                _=>None,
            };
            assert!(Arc::ptr_eq(&children(&shape).unwrap(),&children(&copy).unwrap()));
            let mut cursor=shape;let mut count=0;
            while let Some(items)=children(&cursor) {
                if let (Some(a),Some(b))=(children(&items[0]),children(&items[1])) {assert!(Arc::ptr_eq(&a,&b));}
                count+=1;cursor=items[0].clone();
            }
            assert_eq!(count,64);
        }
        // This tests alias copying only. Descriptor materialization and
        // constraint traversal still need their own bounded product evidence.
    }

    #[test]
    fn projection_preserves_scoped_pin_owners_and_detects_conflict() {
        let (_, plan) = projection("(입력값:셈수) 근사값:셈수:셈씨 := { 근사값 <- 입력값+1. }. (입력값:나눔수) 정확값:나눔수:셈씨 := { 정확값 <- 입력값+1. }.").unwrap();
        assert!(plan.literals.values().any(|kind| *kind == NumericKind::Approximate));
        assert!(plan.literals.values().any(|kind| *kind == NumericKind::Rational));
        let failure = projection("(입력값:셈수) 근사값:셈수:셈씨 := { 근사값 <- 입력값. }. (입력값:나눔수) 정확값:나눔수:셈씨 := { 정확값 <- 입력값. }. 변수 <- 1. (변수) 근사값 보여주기. (변수) 정확값 보여주기.").unwrap_err();
        assert!(failure.contains("서로 다른 씨"), "{failure}");
    }

    #[test]
    fn projection_original_literal_expectation_is_one_plan() {
        let (_, plan) = projection("값:나눔수 := 0.1+0.2. (값 == (3/10)) 보여주기.").unwrap();
        assert_eq!(plan.literals.len(), 4);
        assert!(plan.literals.values().all(|kind| *kind == NumericKind::Rational));
    }

    #[test]
    fn projection_tuple_constant_keys_do_not_retype_runtime_indexes() {
        for key in ["2 / 2","1.5 - 0.5","0.5 * 2"] {
            projection(&format!("자료 <- (1,\"가\"). (자료[({key})]+\"나\") 보여주기.")).unwrap();
        }
        assert!(projection("위치:셈수 := 1. 자료 <- (1,\"가\"). 자료[위치] 보여주기.").is_err());
        assert!(projection("위치:셈수 := 1. 자료 <- 차림[1,2]. 자료[위치] 보여주기.").is_err());
        projection("계산:움직씨 := { 값 := 없음. 값 <- 1. }.").unwrap();
    }

    #[test]
    fn projection_integer_bindings_divide_to_rational_not_integer() {
        let (program, plan) = projection("분자값 <- 3. 분모값 <- 10. 몫값 <- 분자값/분모값.").unwrap();
        let id = match program.root_stmts.last().unwrap() { Stmt::Mutate { value, .. } => value.id, _ => panic!("division") };
        assert_eq!(plan.expressions[&id], NumericKind::Rational.type_ref());
        assert!(plan.literals.values().all(|kind| *kind == NumericKind::Integer));
    }

    #[test]
    fn selected_nominal_fields_supply_comparison_types_without_retyping_candidates() {
        let source = r#"작은건:이름씨 := { 대상:바른수. 별명:글. 점등:참거짓. }.
첫건 := (대상=71,별명="등불",점등=참)인 작은건.
차림[첫건] -> 요청들."#;
        for body in [
            r#"{ 요청들.대상 == 71 }이면 { "확인" 보여주기. }."#,
            r#"요청들.대상 -> 옮긴값. { 옮긴값 == 71 }이면 { "확인" 보여주기. }."#,
            r#"{ 요청들.별명 == "등불" }이면 { "확인" 보여주기. }."#,
            r#"{ 요청들.점등 == 참 }이면 { "확인" 보여주기. }."#,
        ] {
            projection(&format!("{source} 요청들마다 {{ {body} }}.")).unwrap();
        }
        for body in [
            r#"{ 요청들.대상 == "71" }이면 { "틀림" 보여주기. }."#,
            r#"{ 요청들.별명 == 71 }이면 { "틀림" 보여주기. }."#,
            r#"{ 요청들.점등 == 71 }이면 { "틀림" 보여주기. }."#,
            r#"요청들.별명 -> 옮긴값. { 옮긴값 == 71 }이면 { "틀림" 보여주기. }."#,
        ] {
            let error = projection(&format!("{source} 요청들마다 {{ {body} }}.")).unwrap_err();
            assert!(error.contains("E_CHECK_TYPE_MISMATCH"), "{error}");
        }
        let later = r#"다른건:이름씨 := { 대상:바른수. 별명:글. 점등:참거짓. }.
다음건 := (대상=71,별명="등불",점등=참)인 다른건."#;
        let failure = projection(&format!(r#"{source} {later} 요청들마다 {{ {{ 요청들.대상 == 71 }}이면 {{ "확인" 보여주기. }}. }}. 요청들 <- 차림[다음건]."#));
        assert!(failure.is_err());
    }

    #[test]
    fn admitted_nominal_pin_rejects_the_wrong_declaration_before_execution() {
        let declarations = "눈금자:이름씨 := { 칸수:바른수. }. 수위계:이름씨 := { 칸수:바른수. }. 미리 := (칸수=6)인 눈금자. 다솜 := (칸수=49)인 수위계. (도구:눈금자) 막대읽기:바른수:셈씨 := { 막대읽기 <- 도구.칸수. }.";
        for call in ["(다솜) 막대읽기", "(도구=다솜) 막대읽기"] {
            let failure = projection(&format!("{declarations} {call} -> 결과.")).unwrap_err();
            assert!(failure.contains("E_CHECK_TYPE_MISMATCH") && failure.contains("도구")
                && failure.contains("눈금자") && failure.contains("수위계"), "{failure}");
        }
        for call in ["(미리) 막대읽기", "(도구=미리) 막대읽기"] {
            projection(&format!("{declarations} {call} -> 결과.")).unwrap();
        }
    }

    #[test]
    fn collection_pin_source_owner_through_alias_issues_literal_kind() {
        let (_,plan)=projection("(자료:(나눔수)차림) 소비:나눔수:셈씨 := { 소비 <- 0. }. 입력들 <- [0,3,4,6]. 사본 <- 입력들. 결과 <- (자료=사본) 소비.").unwrap();
        // Four authored list elements and the callable's declared result.
        assert_eq!(plan.literals.len(),5);
        assert!(plan.literals.values().all(|kind|*kind==NumericKind::Rational));
    }

    #[test]
    fn collection_pin_source_owner_keeps_conflicting_declared_kind_rejected() {
        let source="(자료:(나눔수)차림) 나눔소비:나눔수:셈씨 := { 나눔소비 <- 0. }. (자료:(바른수)차림) 정수소비:바른수:셈씨 := { 정수소비 <- 0. }. 입력들 <- [0,3]. 첫값 <- (자료=입력들) 나눔소비. 둘값 <- (자료=입력들) 정수소비.";
        assert!(projection(source).is_err());
    }

    #[test]
    fn tuple_position_descriptor_does_not_unify_distinct_children() {
        let (program, plan) = projection("묶음값 := (1, 0.5, 참).").unwrap();
        let id = match &program.root_stmts[0] { Stmt::Definition { value, .. } => value.id, _ => panic!("tuple") };
        assert_eq!(plan.position_types[&id], RecordFieldType::Tuple { items: vec![
            RecordFieldType::Named { name: "바른수".into() }, RecordFieldType::Named { name: "셈수".into() }, RecordFieldType::Named { name: "참거짓".into() },
        ] });
    }

    #[test]
    fn declared_record_field_supplies_its_own_numeric_owner() {
        let (_, plan) = projection("(가로:셈수, 세로:나눔수) 좌표:묶음씨 := {}. (점:좌표) 가로계산:셈수:셈씨 := { 가로계산 <- 점.가로 + 1. }. (점:좌표) 세로계산:나눔수:셈씨 := { 세로계산 <- 점.세로 + 1. }.").unwrap();
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Approximate).count(), 1);
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Rational).count(), 1);
        let failure = projection("(가로:셈수) 좌표:묶음씨 := {}. (점:좌표) 계산:셈수:셈씨 := { 계산 <- 점.없는필드 + 1. }.").unwrap_err();
        assert!(failure.contains("owner"), "{failure}");
    }

    #[test]
    fn declared_collection_element_not_index_supplies_numeric_owner() {
        let (_, plan) = projection("(값들:(셈수)차림, 번호:바른수) 계산:셈수:셈씨 := { 계산 <- 값들[번호] + 1. }.").unwrap();
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Approximate).count(), 1);
        let failure = projection("(값들:(나눔수)차림, 번호:셈수) 계산:나눔수:셈씨 := { 계산 <- 값들[번호] + 1. }.").unwrap_err();
        assert!(failure.contains("서로 다른 씨"), "{failure}");
    }

    #[test]
    fn declared_collection_pin_supplies_raw_children_before_default() {
        let (_, plan) = projection("(값들:(셈수)차림, 번호:바른수) 계산:셈수:셈씨 := { 계산 <- 값들[번호] + 1. }. (값들=차림[1,2],번호=0) 계산 보여주기.").unwrap();
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Approximate).count(), 3);
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Integer).count(), 1);
        let failure = projection("(값들:(셈수)차림) 계산:셈수:셈씨 := { 계산 <- 값들[0] + 1. }. 정수:바른수 := 1. (값들=차림[정수]) 계산 보여주기.").unwrap_err();
        assert!(failure.contains("서로 다른 씨"), "{failure}");
    }

    #[test]
    fn constraints_solve_before_defaults_and_ignore_collection_order() {
        for reversed in [false, true] {
            let mut graph = NumericConstraints::default();
            let initial = graph.variable(DefaultPreference::Integer);
            let step = graph.variable(DefaultPreference::Decimal);
            let binding = graph.binding(BindingOwner { scope: 1, declaration: 4 });
            let pairs = if reversed { [(binding, step), (initial, binding)] } else { [(initial, binding), (binding, step)] };
            for (a, b) in pairs { graph.same(a, b).unwrap(); }
            assert_eq!(graph.resolved(initial), NumericKind::Approximate);
            graph.require(binding, NumericKind::Rational, 99).unwrap();
            assert_eq!(graph.resolved(step), NumericKind::Rational);
        }
    }

    #[test]
    fn scoped_bindings_positions_and_conflicts_do_not_leak() {
        let mut graph = NumericConstraints::default();
        let outer = graph.binding(BindingOwner { scope: 1, declaration: 3 });
        let inner = graph.binding(BindingOwner { scope: 2, declaration: 3 });
        let division = graph.variable(DefaultPreference::IntegerDivision);
        graph.require(outer, NumericKind::Integer, 11).unwrap();
        graph.require(inner, NumericKind::Approximate, 12).unwrap();
        assert!(graph.same(outer, inner).unwrap_err().contains("서로 다른 씨"));
        assert_eq!(graph.resolved(outer), NumericKind::Integer);
        assert_eq!(graph.resolved(inner), NumericKind::Approximate);
        assert_eq!(graph.resolved(division), NumericKind::Rational);
        assert_eq!(graph.binding(BindingOwner { scope: 1, declaration: 3 }), outer);
    }

    #[test]
    fn reverse_alias_chain_has_bounded_root_walks() {
        let mut graph = NumericConstraints::default();
        let variables = (0..1024).map(|_| graph.variable(DefaultPreference::Integer)).collect::<Vec<_>>();
        for pair in variables.windows(2).rev() { graph.same(pair[1], pair[0]).unwrap(); }
        graph.require(variables[0], NumericKind::Rational, 11).unwrap();
        for variable in variables {
            let mut index = variable.0;
            let mut depth = 0;
            while graph.components[index].parent != index {
                depth += 1;
                index = graph.components[index].parent;
            }
            assert!(depth <= 10);
            assert_eq!(graph.resolved(variable), NumericKind::Rational);
        }
    }
}


/// Read existing numeric analysis for the very same parsed proof source.
/// This is an untrusted candidate view, not a replacement type checker.
pub(crate) fn coordinate_proof_candidate(prepared:&ddonirang_lang::proof_authoring::PreparedProofSource)
    ->Result<ddonirang_lang::proof_authoring::NumericSourceCandidate<'_>,(String,Option<ddonirang_lang::Span>)> {
    fn collect<'a>(expr:&'a Expr,out:&mut Vec<&'a Expr>)->Result<(),String> {
        if out.len()>4096 {return Err("E_PROOF_BUDGET: 좌표 숫자 공급 한도를 넘었습니다".into())}
        match &expr.kind {
            ExprKind::Infix{left,right,..}=>{out.push(expr);collect(left,out)?;collect(right,out)?;},
            ExprKind::TupleConstructor{elements}=>for e in elements {collect(e,out)?;},
            ExprKind::Call{args,..}=>for a in args {collect(&a.expr,out)?;},
            _=>{},
        }
        Ok(())
    }
    let program=prepared.program();
    let plan=NumericConstraintPlan::compile(program,&HashSet::new()).map_err(|message|(message,None))?;
    let mut nodes=Vec::new();
    for TopLevelItem::SeedDef(seed) in &program.items {
        if let Some(body)=&seed.body {
            for stmt in &body.stmts {
                if let Stmt::Mutate{value,..}=stmt {collect(value,&mut nodes).map_err(|message|(message,Some(value.span)))?;}
            }
        }
    }
    let mut expressions=plan.expressions.clone();
    for (id,kind) in &plan.literals {expressions.entry(*id).or_insert_with(||kind.type_ref());}
    let mut operations=Vec::new();
    for expr in nodes {
        let role=crate::ddn_runtime::coordinate_numeric_contract(expr,&expressions)
            .ok_or_else(||("E_PROOF_NUMERIC_CONTRACT: 연산의 실제 숫자 실행 계약을 공급할 수 없습니다".into(),Some(expr.span)))?;
        operations.push((expr.id,role));
    }
    Ok(ddonirang_lang::proof_authoring::NumericSourceCandidate{program,expressions:expressions.into_iter().collect(),operations})
}
