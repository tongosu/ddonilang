//! Compilation-local numeric constraints. These keys are not stored identities.
//! Projection and consumers must use source owners, never runtime Value shapes.
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::sync::Arc;
use crate::ddn_runtime::DdnProgram;
use ddonirang_core::platform::RecordFieldType;
use ddonirang_lang::{CanonProgram, Expr, ExprKind, Literal, NodeId, SeedDef, Stmt, TopLevelItem, TypeRef};

/// The rejection is already decided. Both the constraint and execution
/// paths name the operation without treating every non-degree value as rad.
pub(crate) fn degree_infix_advice(op: &str, has_radian: bool) -> &'static str {
    match op {
        "*" => "도 단위의 값에는 아직 수를 곱할 수 없습니다. 수를 먼저 계산하고 (각@도)로 단위를 붙이세요.",
        "/" => "도 단위가 있는 값은 아직 나눌 수 없습니다. 수를 먼저 계산하고 (각@도)로 단위를 붙이세요.",
        "<" | "<=" | ">" | ">=" => "도 단위가 있는 값의 크기는 견줄 수 없습니다.",
        "+" | "-" if has_radian => "도와 라디안은 바로 더하거나 뺄 수 없습니다. 도끼리 계산하세요.",
        "+" | "-" => "도 단위의 값은 도 단위의 값끼리만 더하거나 뺄 수 있습니다.",
        "==" | "!=" => "도 단위의 값은 도 단위의 값끼리만 같은지 확인할 수 있습니다.",
        _ => "도 단위에 이 연산을 쓸 수 없습니다.",
    }
}

/// v1.8 refuses unit powers. Explain the spelling without evaluating it.
pub(crate) fn unit_power_advice(source: &str, left: &Expr, right: &Expr) -> String {
    let written = |expr: &Expr| source.get(expr.span.start..expr.span.end).map(str::trim);
    let head = "단위가 있는 값은 아직 거듭제곱할 수 없습니다.";
    if written(right) == Some("2") {
        if let Some(base) = written(left).filter(|s| !s.is_empty() && s.chars().count() <= 60
            && !s.contains(['`', '\n', '\r'])) {
            let base = if matches!(&left.kind, ExprKind::Var(_) | ExprKind::Suffix { .. }) {
                base.to_owned()
            } else { format!("({base})") };
            return format!("{head} 제곱은 `{base} * {base}`처럼 곱해서 적으세요.");
        }
    }
    format!("{head} 같은 값을 여러 번 곱해서 적으세요.")
}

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

    /// Runs, traces and saved views name the source by what the author wrote.
    /// A linked gaji joins its own text to `origin.source`, so only the
    /// compiled program can supply that name once something is linked.
    fn identity(self) -> String {
        match self {
            Self::Analysis(program) => format!(
                "sha256:{}", crate::runtime_surface::sha256_hex(program.origin.source.as_bytes())
            ),
            Self::Runtime(program) => program.observation_source_identity().to_owned(),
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
        return Err("E_AUTHORED_BOGAE: 그래프의 가로와 세로에 쓸 값은 한 번의 내보임으로 함께 남겨야 합니다".into());
    }
    Ok((selection.source, fields))
}

/// Public observations written at the root or inside root hooks and blocks,
/// each with the statement that emits it. Callable bodies are not followed.
fn root_observation_fields(program: &CanonProgram)
    -> Vec<(NodeId, &ddonirang_lang::PublicObservationField)> {
    let mut found = Vec::new();
    let mut pending: Vec<&Stmt> = program.root_stmts.iter().rev().collect();
    while let Some(stmt) = pending.pop() {
        if let Stmt::PublicObservation { id, fields, .. } = stmt {
            found.extend(fields.iter().map(|field| (*id, field)));
        }
        for body in crate::ddn_runtime::nested_bodies(stmt).into_iter().rev() {
            pending.extend(body.stmts.iter().rev());
        }
    }
    found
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
    let declarations = root_observation_fields(program);
    let mut seen = BTreeSet::new();
    let mut fields = Vec::with_capacity(elements.len());
    for expression in elements {
        let ExprKind::FieldAccess { target, field, .. } = &expression.kind else {
            return Err(fail("직접 관찰 필드 외의 열 선택은 지원하지 않습니다"));
        };
        if !matches!(&target.kind, ExprKind::Var(name) if name == "관찰") {
            return Err(fail("열 선택의 공개 관측 소유자가 해소되지 않았습니다"));
        }
        let mut matching: Vec<_> = declarations.iter().filter(|(_, item)| item.name == *field).collect();
        // A root declaration keeps owning its name when a hook reuses it.
        let is_root = |id: NodeId| program.root_stmts.iter().any(|stmt|
            matches!(stmt, Stmt::PublicObservation { id: root, .. } if *root == id));
        if matching.iter().any(|(id, _)| is_root(*id)) { matching.retain(|(id, _)| is_root(*id)); }
        if matching.len() != 1 { return Err(fail("공개 관측 선언이 없거나 모호합니다")); }
        let (observation, declaration) = *matching[0];
        if !allow_same_column && !seen.insert(declaration.id) { return Err(fail("같은 공개 관측을 중복 선택했습니다")); }
        let kind = plan.expressions.get(&declaration.value.id).cloned().map(TableColumnKind::Existing)
            .or_else(|| plan.table_unit_dimensions.get(&declaration.value.id).copied().map(TableColumnKind::Unit))
            .ok_or_else(|| fail("공개 관측의 정적 타입 공급이 없습니다"))?;
        fields.push(TableSelectionField { declaration:declaration.id, observation, name: field.clone(), kind,
            source_ref: source.field_ref(declaration.id, declaration.name_span)? });
    }
    Ok(TableSelectionCandidate {
        source: source.identity(),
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
pub(crate) enum NumericKind { Integer, Approximate, Rational, BigInteger, Factor, Binary64, Exact }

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

    fn all() -> [Self; 7] { [Self::Integer, Self::Approximate, Self::Rational, Self::BigInteger, Self::Factor, Self::Binary64, Self::Exact] }
    pub(crate) fn from_type(kind: &TypeRef) -> Option<Self> {
        let TypeRef::Named(name) = kind else { return None; };
        Some(match ddonirang_lang::stdlib::canonicalize_type_alias(name) {
            "바른수" => Self::Integer, "셈수" => Self::Approximate, "8셈수" => Self::Binary64,
            "나눔수" => Self::Rational, "큰바른수" => Self::BigInteger, "곱수" => Self::Factor,
            "정확수" => Self::Exact,
            // A coarse 수 label is deliberately not a canonical 셈수 supplier.
            _ => return None,
        })
    }
    pub(crate) fn is_approximate(self) -> bool { matches!(self, Self::Approximate | Self::Binary64) }

    /// The kind a literal takes beside an operand of this kind. A fraction
    /// beside 바른수 stays exact instead of being read as 바른수.
    fn for_literal(self, fraction: bool) -> Self {
        if fraction && self == Self::Integer { Self::Rational } else { self }
    }

    pub(crate) fn type_ref(self) -> TypeRef {
        TypeRef::Named(self.type_name().into())
    }

    fn type_name(self) -> &'static str {
        match self {
            Self::Integer => "바른수", Self::Approximate => "셈수", Self::Binary64 => "8셈수",
            Self::Rational => "나눔수", Self::BigInteger => "큰바른수", Self::Factor => "곱수",
            Self::Exact => "정확수",
        }
    }
}

/// What the written source settles about a formula call that asks for no kind.
#[derive(Clone, Debug)]
pub(crate) enum FormulaUse {
    /// Every input is 바른수 or 나눔수. `integers` names the 바른수 inputs.
    /// A `widened` answer is 나눔수 because its name also receives one.
    Exact { integers: BTreeSet<String>, widened: bool },
    /// The formula is not evaluated exactly. These inputs are exact answers of
    /// other formulas, and are read here as the nearest 수.
    Approximate { rounded: BTreeSet<String> },
}

#[derive(Clone, Debug)]
struct FormulaSource {
    site: NodeId,
    inputs: BTreeMap<String, Shape>,
    /// `None` when the formula is not written at the call.
    body: Option<crate::ddn_runtime::FormulaArithmetic>,
    /// The inputs that have to be 바른수 for an exact power.
    exponents: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug)]
enum ScalarResultRule { Atan2, FixedAbsolute, OrderedSelection, ListExtremum, LinearInterpolation, StepInterpolation, SquareRoot, Quantile { nearest: bool }, CollectionTotal { exact: bool }, ExactMean }

/// RD-071: a list sorts by itself only when it holds numbers.
pub(crate) const SORT_NEEDS_KEY:&str="`기준` 없는 정렬과 `작은순`·`큰순`은 수와 단위 붙은 수의 차림만 받습니다. 다른 값은 `(차림=값들, 기준=수를 내는 셈씨) 정렬`처럼 무엇으로 견줄지 `기준`에 적으세요";

/// Only what is surely not a number. An unknown element is left to the run.
fn has_no_order_of_its_own(shape:&Shape)->bool {
    match shape {
        Shape::Tuple(_)|Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::FormulaInjection(_)|Shape::MathFormula=>true,
        Shape::Declared(TypeRef::Named(name))=>matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name),"글"|"참거짓"|"묶음"),
        Shape::Declared(TypeRef::Applied{name,..})=>matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name),"차림"|"짝맞춤"),
        Shape::Declared(TypeRef::Function{..})=>true,
        _=>false,
    }
}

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
    // The declared field of an element that is known only by its supply.
    SuppliedField { owner: BagVariable, field: String },
    /// The branches gave this name different units, so no value of it
    /// continues after them. Only a read is refused.
    Unjoined,
    Unknown(NodeId),
}

#[derive(Clone,Copy,Debug)]
struct BagVariable(usize);
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
enum StaticNumericProjection { Position(usize,usize), CollectionElement(usize), Operation(usize) }
#[derive(Debug)]
struct BagNode {parent:usize,rank:u8,seeds:Vec<Shape>,unknown:bool,collection_signature:bool,source_collection:bool,passive:bool}
/// What an otherwise unresolved producer is known to hold. The value itself
/// stays `Shape::Unknown`; only a consumer that needs an owner reads this.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum SupplyRole { Collection, Element, Map }
#[derive(Default,Debug)]
struct BagConstraints {formula_kinds_visible:bool,formula_results:BTreeMap<NodeId,NumericKind>,constant_formulas:Vec<(Variable,NumericKind)>,fields:BTreeMap<String,BTreeMap<String,TypeRef>>,nodes:Vec<BagNode>,operations:Vec<BagOperation>,comparisons:Vec<BagOperation>,static_numeric:BTreeMap<StaticNumericProjection,Variable>}
#[derive(Clone,Debug)]
struct BagOperation {left:Shape,right:Shape,op:String,site:NodeId,sites:[NodeId;2],literals:[bool;2],fractions:[bool;2]}
impl BagConstraints {
    // F5-GA[BAG-ID]: private IDs come from this append-only graph; joins link distinct roots, and rank is bounded by log2(nodes.len()).
    fn variable(&mut self,seed:Option<Shape>)->BagVariable {
        let id=self.nodes.len();self.nodes.push(BagNode{parent:id,rank:0,seeds:seed.into_iter().collect(),unknown:false,collection_signature:false,source_collection:false,passive:false});BagVariable(id)
    }
    fn root(&self,id:BagVariable)->usize {let mut root=id.0;while self.nodes[root].parent!=root {root=self.nodes[root].parent;}root}
    fn join(&mut self,a:BagVariable,b:BagVariable) {
        let (mut a,mut b)=(self.root(a),self.root(b));if a==b {return;}
        if self.nodes[a].rank<self.nodes[b].rank {std::mem::swap(&mut a,&mut b);}
        self.nodes[b].parent=a;
        if self.nodes[a].rank==self.nodes[b].rank {self.nodes[a].rank+=1;}
        // A preview copies immutable collection sources. Alternating writes
        // can bring the same source back at a different position. Keep the
        // first occurrence, never compare values or reorder distinct sources.
        let seeds = std::mem::take(&mut self.nodes[b].seeds);
        let mut seen = HashSet::new();
        for seed in &self.nodes[a].seeds {
            if let Shape::Collection(items) = seed {
                seen.insert(Arc::as_ptr(items) as *const Shape);
            }
        }
        self.nodes[a].seeds.extend(seeds.into_iter().filter(|seed| match seed {
            Shape::Collection(items) => seen.insert(Arc::as_ptr(items) as *const Shape),
            _ => true,
        }));
        self.nodes[a].unknown|=self.nodes[b].unknown;
        self.nodes[a].collection_signature|=self.nodes[b].collection_signature;
        self.nodes[a].source_collection&=self.nodes[b].source_collection;
        self.nodes[a].passive&=self.nodes[b].passive;
    }
    // Every ultimate seed reachable through whole-collection links. A cycle
    // such as `값들 <- (값들) 뒤집기` adds no new element source.
    fn linked_seeds(&self,root:usize)->Option<(Vec<&Shape>,BTreeSet<usize>)> {
        let mut seen=BTreeSet::from([root]);let mut pending=vec![root];let mut seeds=Vec::new();
        while let Some(root)=pending.pop() {
            let node=&self.nodes[root];
            if node.unknown || node.seeds.is_empty() {return None;}
            for seed in &node.seeds {match seed {
                Shape::BagPreview(next)|Shape::CollectionFlow(next)=>{
                    let next=self.root(*next);if seen.insert(next) {pending.push(next);}
                },
                seed=>seeds.push(seed),
            }}
        }
        (!seeds.is_empty()).then_some((seeds,seen))
    }
    fn reject(&mut self,id:BagVariable) {let root=self.root(id);self.nodes[root].unknown=true;}
}

type Scope = BTreeMap<String, (BindingOwner, Shape)>;

/// Whether two branch values already have one known type.
fn settled_alike(left: &Shape, right: &Shape) -> bool {
    match (left, right) {
        (Shape::Numeric(left), Shape::Numeric(right)) => left.0 == right.0,
        (Shape::Declared(left), Shape::Declared(right)) => left == right,
        (Shape::Unit(left), Shape::Unit(right)) | (Shape::ExactUnit(left), Shape::ExactUnit(right))
        | (Shape::Binary64Unit(left), Shape::Binary64Unit(right)) => left == right,
        _ => false,
    }
}

/// The unit of every known scalar this shape can hold, or `None` when unknown.
fn scalar_units(shape: &Shape, units: &mut Vec<Option<ddonirang_core::UnitDim>>) -> Option<()> {
    match shape {
        Shape::Numeric(_) => units.push(None),
        Shape::Unit(unit) | Shape::ExactUnit(unit) | Shape::Binary64Unit(unit) =>
            units.push((!unit.is_dimensionless()).then_some(*unit)),
        Shape::SelectionCandidates(items) => for item in items.iter() { scalar_units(item, units)?; },
        _ => return None,
    }
    Some(())
}

/// Whether branch values are all known scalars whose units cannot be one kind.
fn units_differ<'a>(shapes: impl Iterator<Item = &'a Shape>) -> bool {
    let mut units = Vec::new();
    for shape in shapes { if scalar_units(shape, &mut units).is_none() { return false; } }
    units.windows(2).any(|pair| pair[0] != pair[1])
}

pub(crate) struct ResolvedSourceBuiltinRoles {
    pub(crate) arg_for_role:BTreeMap<&'static str,usize>,
    pub(crate) canonical_order:Vec<usize>,
    pub(crate) appended_value_role:Option<&'static str>,
}

/// Shared source admission and execution binding for the registered builtin roles.
/// This is the actual role producer, not a numeric consumer's ordinal guess.
pub(crate) fn resolve_source_builtin_roles(program:&CanonProgram,call_node:NodeId,func:&str,args:&[ddonirang_lang::ArgBinding],shadowed:bool)->Result<Option<ResolvedSourceBuiltinRoles>,String> {
    let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
    // A positional J1 overload carries a provisional pin from the authored
    // signature, while `func` already names the selected builtin. That pin was
    // never written, so neither the fixed-pin gate nor the slot loop may read it.
    // An authored label or particle keeps its owner and still fails closed.
    let positional_j1 = matches!(args, [arg]
        if program.origin.j1_basic_overload_targets.get(&call_node) == Some(&func)
            && arg.binding_reason == ddonirang_lang::BindingReason::Positional
            && arg.josa.is_none()
            && program.origin.authored_pin_label_span(arg.id).is_none());
    if !positional_j1 && !shadowed && program.source_epoch == ddonirang_lang::SourceEpoch::V25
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
        let role = if positional_j1 { None } else { arg.resolved_pin.as_deref() };
        let slot=if let Some(role)=role {
            // Existing parser normalization emits 처음 for the accepted 시작
            // source role (also preserved by lang's fixed-pin regression).
            // This does not add a source alias or rename the VC17 START pin.
            let role=if canonical=="토막내기" && role=="처음" {"시작"}else{role};
            params.iter().position(|name|*name==role).ok_or_else(||{
                let guide=if canonical=="표준장면.그림" && matches!(role,"쓸감"|"자산") {". 첫 받는자리는 `그림쓸감=`입니다"}else{""};
                format!("E_CALL_PIN_UNKNOWN: {canonical}의 `{role}` 받는자리가 없습니다{guide}")
            })?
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
        // A coarse category is not an element owner. Every other name is a
        // primitive or a declaration that this source already resolved.
        TypeRef::Named(name) if !matches!(name.as_str(),"수"|"값"|"차림"|"묶음"|"짝맞춤"|"모음"|"없음")=>{},
        TypeRef::Applied{name,args} if matches!(name.as_str(),"차림"|"있없") && args.len()==1=>pending.push(&args[0]),
        TypeRef::Applied{name,args} if name=="짝맞춤" && args.len()==2=>pending.extend(args),
        TypeRef::Applied{name,args} if name=="정확수" && args.len()==1=>{},
        TypeRef::Tuple(items)=>pending.extend(items),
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
/// `나눔수@U` and `바른수@U` hold an exact quantity and `셈수@U` a binary64 one.
fn declared_unit_shape(kind: &TypeRef) -> Option<Shape> {
    let TypeRef::Named(name) = kind else { return None; };
    let (base, unit) = name.split_once('@')?;
    let dim = ddonirang_core::units::unit_expression_dim(unit).filter(|dim| !dim.is_dimensionless())?;
    match base { "나눔수" | "바른수" => Some(Shape::ExactUnit(dim)), "8셈수" => Some(Shape::Binary64Unit(dim)), _ => None }
}

fn exact_type_dimension(kind:&TypeRef)->Option<ddonirang_core::UnitDim> {
    use ddonirang_core::{UnitDim, units::unit_spec_from_symbol};
    match kind {
        TypeRef::Named(name) if name == "정확수" => Some(UnitDim::NONE),
        TypeRef::Named(name) if name.starts_with("정확수@") =>
            name.split_once('@').and_then(|(_, unit)| ddonirang_core::units::unit_expression_dim(unit)),
        TypeRef::Applied { name, args } if name == "정확수" && args.len() == 1 => {
            let TypeRef::Named(unit) = &args[0] else { return None; };
            unit_spec_from_symbol(unit).map(|spec| spec.dim).or_else(|| UnitDim::parse_canonical(unit))
        }
        _ => None,
    }
}

/// The deferred form of the direct exact operation. `Some(None)` means that an
/// exact operand takes part but the operation has no exact result.
fn exact_operation_result(left:&TypeRef,right:&TypeRef,op:&str)->Option<Option<TypeRef>> {
    if exact_type_dimension(left).is_none() && exact_type_dimension(right).is_none() {return None;}
    let dimension=|kind:&TypeRef|exact_type_dimension(kind).or_else(||
        matches!(NumericKind::from_type(kind),Some(NumericKind::Integer|NumericKind::Rational)).then_some(ddonirang_core::UnitDim::NONE));
    Some(dimension(left).zip(dimension(right)).and_then(|(a,b)|match op {
        "+"|"-"=>(a==b).then_some(a),
        "*"|"/"=>a.checked_combine(b,op=="/"),
        _=>None,
    }).map(|dimension|TypeRef::Named(ddonirang_core::exact_number::exact_number_type_name(dimension))))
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
            let exact = |kind| matches!(kind, NumericKind::Integer | NumericKind::Rational | NumericKind::Exact);
            let exact = exact(a) && exact(b);
            if a!=b && !exact {return Some((a,b));}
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
        // Collect the numeric owner only. The regular expression pass still
        // validates the argument and decides the result kind, without evaluation.
        ExprKind::Call{func,args} if args.len()==1 && (
            matches!(func.as_str(),ddonirang_lang::ast::INTEGER_CONVERSION_FORM
                | ddonirang_lang::ast::BINARY64_CONVERSION_FORM
                | ddonirang_lang::ast::RATIONAL_CONVERSION_FORM)
            || ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)==ddonirang_lang::stdlib::builtin_registry::COS
        ) && {
            let canonical=ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
            !scope.contains_key(func) && !scope.contains_key(canonical)
                && !callables.contains_key(func) && !callables.contains_key(canonical)
        }=>pending.push(&args[0].expr),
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

/// 나눗셈의 답을 바른수 자리에 쓸 때의 안내.
const QUOTIENT_INTO_INTEGER: &str = "나눗셈의 답은 나누어떨어져도 나눔수입니다. 바른수 자리에 쓰려면 `(6 / 2) 바른수로`처럼 `바른수로`를 붙이세요";
/// 소수나 나눗셈이 든 셈과 바른수 자리가 부딪힐 때의 안내. 자리를 모르는 곳에서 쓴다.
const FRACTION_INTO_INTEGER: &str = "소수나 나눗셈이 든 셈의 답은 정수로 떨어져도 나눔수입니다. 바른수 자리에 쓰려면 `(6 / 2) 바른수로`처럼 `바른수로`를 붙이세요";

/// One side takes only whole numbers and the other can be a fraction but not a whole number.
/// RD-682 keeps Basic Tensor elements on the fixed-point 셈수, and the old integer entry of 사인/코사인 (v25.172.0, 1586)
/// still answers in it. It shares its spelling with the binary64 default, so the conflict text has to tell them apart.
const OLD_REAL_APART: &str = "여기서 `셈수`로 적힌 쪽은 옛 셈수입니다. 텐서에서 꺼낸 값과, 정수를 바로 넣은 `사인`·`코사인`의 답이 옛 셈수이고, 보통 셈수(8셈수)나 소수와 바로 섞어 쓸 수 없습니다. 그 값을 `(값) 셈수로`로 바꿔 쓰세요. 텐서에 넣는 값은 정수나 `1/10` 같은 분수로 바로 적으세요.";

fn old_real_meets_other(left: u8, right: u8) -> bool {
    let old = NumericKind::Approximate.bit();
    let meets = |only: u8, other: u8| only == old && other != 0 && other & old == 0;
    meets(left, right) || meets(right, left)
}

const POWER_EXPONENT_IS_FRACTION: &str = "`^`의 지수 자리에는 바른수만 씁니다. `^`나 나눗셈의 답은 정수로 떨어져도 나눔수이니, 지수에 쓰려면 `2 ^ ((3 ^ 2) 바른수로)`처럼 `바른수로`를 붙이세요.";

fn fraction_meets_integer(left: u8, right: u8) -> bool {
    let (whole, fraction) = (NumericKind::Integer.bit(), NumericKind::Rational.bit());
    let meets = |only: u8, other: u8| only == whole && other & whole == 0 && other & fraction != 0;
    meets(left, right) || meets(right, left)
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

/// Whether a literal tree passes through a number that is not whole or
/// divides at all: `1/3`, `0.5`, `1/3*3` and `4/2` do, `2.0` does not. An integer carrier cannot
/// hold the value in between. A tree without a value is left to the exact path.
fn literal_tree_is_fraction(expression: &Expr) -> bool {
    use ddonirang_numeric::exact_decimal::{parse_exact_decimal, ExactDecimalLimits};
    fn value(expression: &Expr) -> Option<num_rational::BigRational> {
        whole_steps(expression).filter(|value| value.is_integer())
    }
    fn whole_steps(expression: &Expr) -> Option<num_rational::BigRational> {
        if let Some(operand) = expression.source_negated_operand() { return Some(-value(operand)?); }
        let ExprKind::Infix { left, op, right } = &expression.kind else {
            return parse_exact_decimal(expression.numeric_literal_source.as_ref()?.raw(), ExactDecimalLimits::arbitrary_precision()).ok();
        };
        let (left, right) = (value(left)?, value(right)?);
        match op.as_str() {
            "+" => Some(left + right), "-" => Some(left - right), "*" => Some(left * right),
            // 수체계 v25.169.0 §나눗셈, RD-083: a quotient of two literals is a
            // fraction even when it comes out whole. `6 / 2` is 나눔수 3, not 바른수 3.
            _ => None,
        }
    }
    // `1 / 0` has no value at all. It keeps its failure for when it runs.
    fn divides_by_zero(expression: &Expr) -> bool {
        if let Some(operand) = expression.source_negated_operand() { return divides_by_zero(operand); }
        let ExprKind::Infix { left, op, right } = &expression.kind else { return false; };
        op == "/" && whole_steps(right).is_some_and(|value| num_traits::Zero::is_zero(&value))
            || divides_by_zero(left) || divides_by_zero(right)
    }
    literal_arithmetic_tree(expression) && value(expression).is_none() && !divides_by_zero(expression)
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
    /// Values read as another numeric kind at one use only. The producer keeps
    /// its own kind everywhere else.
    pub(crate) use_conversions: BTreeMap<NodeId, NumericKind>,
    /// Pairs written inside a scene call. Their members may differ in kind.
    pub(crate) scene_pairs: BTreeSet<NodeId>,
    /// `==`·`!=`의 두 쪽이 서로 다른 이름씨로 적힌 자리(자리, 왼쪽 씨, 오른쪽 씨).
    /// 검사가 안내에만 쓴다. 실행, 출력, 상태 해시는 읽지 않는다.
    pub(crate) distinct_nominal_comparisons: Vec<(ddonirang_lang::Span, String, String)>,
    pub(crate) inferred_exact_storage: BTreeSet<NodeId>,
    pub(crate) integer_widenings: BTreeSet<NodeId>,
    // Read-only table candidate sidecar from existing solved Unit shapes.
    // Does not create a public TypeRef or change any numeric constraints.
    table_unit_dimensions: BTreeMap<NodeId, ddonirang_core::UnitDim>,
    // Compilation-local result owners for the actual piecewise declarations.
    // These node keys select facts in this plan; they are not saved identities.
    pub(crate) piecewise_results: BTreeMap<NodeId, TypeRef>,
    pub(crate) exact_formula_calls: BTreeMap<NodeId, BTreeSet<String>>,
    /// The kinds of formula answers, and of values made from them, that no use
    /// asks for. Saving and comparing read these. Nothing is refused for them,
    /// because an answer that the 수 carrier holds exactly keeps that carrier.
    pub(crate) formula_answer_types: BTreeMap<NodeId, RecordFieldType>,
    /// Also the answers of formulas that are not written at the call. Only
    /// saving reads these.
    pub(crate) formula_saved_types: BTreeMap<NodeId, RecordFieldType>,
    /// The declarations whose kind comes from a formula answer.
    pub(crate) formula_bindings: BTreeSet<NodeId>,
    /// Integer literals that share a 차림 with a 나눔수 formula answer.
    formula_neighbors: BTreeSet<NodeId>,
    /// Formula calls whose result kind is not asked for.
    pub(crate) formula_uses: BTreeMap<NodeId, FormulaUse>,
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
    /// Calls whose callee is a held function value, with that value's type.
    pub(crate) value_applications:BTreeMap<NodeId,TypeRef>,
    /// Calls in any body which a pure builtin answers.
    pub(crate) pure_builtin_calls:BTreeSet<NodeId>,
    pub(crate) disjoint_builtin_calls:BTreeSet<NodeId>,
    /// Calls of a builtin with an effect, with why a function value cannot make them.
    pub(crate) effect_builtin_calls:BTreeMap<NodeId,String>,
    /// Bare definition names in the function argument of a builtin.
    pub(crate) named_function_arguments:BTreeMap<NodeId,TypeRef>,
    /// `정렬` calls ordered by `작은순` or `큰순`: the place, and larger first.
    pub(crate) sort_number_orders:BTreeMap<NodeId,(usize,bool)>,
    /// Where those names are written: an order, which no declaration supplies.
    pub(crate) sort_order_names:BTreeSet<NodeId>,
    pub(crate) function_graphs:crate::function_call_graph::FunctionGraphs,
    pub(crate) subject_reference_targets:BTreeMap<NodeId,NodeId>,
    pub(crate) subject_filters: BTreeMap<NodeId, (NodeId, NodeId)>,
    pub(crate) state_machine_bindings: BTreeMap<NodeId, Vec<crate::state_machine_binding::BoundTransition>>,
    pub(crate) pack_field_types: BTreeMap<NodeId, BTreeMap<String, TypeRef>>,
    pub(crate) expressions: BTreeMap<NodeId, TypeRef>,
    pub(crate) literals: BTreeMap<NodeId, NumericKind>,
    // Diagnostics only. A literal inside a first value can be several
    // arithmetic nodes below its named initializer.
    pub(crate) literal_initializers: BTreeMap<NodeId, String>,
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
    /// Targets of writes that only ever reach a name of their own callable or block.
    pub(crate) local_write_targets: BTreeSet<NodeId>,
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

/// The name that a write or a read starts from.
fn place_name(mut place: &Expr) -> Option<&str> {
    loop {
        match &place.kind {
            ExprKind::Var(name) => return Some(name),
            ExprKind::SelectionPlace { target, .. } => place = target,
            ExprKind::MultiAxisSelection(selection) => place = &selection.target,
            _ => return None,
        }
    }
}

/// A quotient stored in a name before anything decided its kind.
struct StoredQuotient {
    result: Shape,
    site: NodeId,
    sources: Vec<Variable>,
    /// Elements that the quotient is computed from.
    elements: Vec<Shape>,
    /// Reads, whose kinds are settled later, that the name was holding.
    unsettled: Vec<usize>,
    /// The name was already read as 셈수 here, perhaps from a later write.
    held_approximate: bool,
    /// The name's own earlier value, when the quotient is computed from it.
    own: Vec<Shape>,
    /// The name that is written, when its first write is known.
    name: Option<String>,
    /// Stored inside a collection, which has no kind of its own to compare.
    inside: bool,
    at: WritePlace,
}

/// Where a write stands. The body of a hook or a 움직씨 is read more than once,
/// so the order of reading does not tell which write runs first.
#[derive(Clone, Copy, PartialEq, Eq)]
struct WritePlace { body: WriteBody, start: usize }

#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteBody { Root, EveryMadi(NodeId), Callable(NodeId) }

impl WritePlace {
    /// Whether this write can already have run when `other` first runs.
    fn precedes(self, other: Self) -> bool {
        match (self.body, other.body) {
            (a, b) if a == b => self.start < other.start,
            (WriteBody::EveryMadi(_), WriteBody::Root) => false,
            (WriteBody::EveryMadi(_), WriteBody::EveryMadi(_)) => self.start < other.start,
            _ => true,
        }
    }
}

/// What one write offered before it was joined with the name.
struct NamedWrite { at: WritePlace, shapes: Vec<Shape>, approximate: bool, reads: BTreeSet<String> }

/// The values written inside a 차림, a 짝 or a 묶음.
fn constructed_values(expression: &Expr) -> Option<Vec<&Expr>> {
    match &expression.kind {
        ExprKind::TupleConstructor { elements } | ExprKind::CollectionConstructor { elements } => Some(elements.iter().collect()),
        ExprKind::Pack { fields } => Some(fields.iter().map(|(_, value)| value).collect()),
        _ => None,
    }
}

/// The names that a value is computed from, or nothing for another expression.
fn read_names(value: &Expr) -> Option<BTreeSet<String>> {
    let (mut names, mut pending) = (BTreeSet::new(), vec![value]);
    while let Some(expression) = pending.pop() {
        if let Some(operand) = expression.source_negated_operand() { pending.push(operand); continue; }
        match &expression.kind {
            ExprKind::Literal(_) => {}
            ExprKind::Var(name) => { names.insert(name.clone()); }
            ExprKind::Infix { left, right, .. } => pending.extend([left.as_ref(), right.as_ref()]),
            ExprKind::TupleConstructor { elements } | ExprKind::CollectionConstructor { elements } => pending.extend(elements),
            ExprKind::Pack { fields } => pending.extend(fields.iter().map(|(_, value)| value)),
            ExprKind::Suffix { value, .. } => pending.push(value),
            ExprKind::FieldAccess { target, .. } => pending.push(target),
            ExprKind::SelectionPlace { target, .. } => pending.push(target),
            ExprKind::MultiAxisSelection(selection) => pending.push(&selection.target),
            ExprKind::Call { args, .. } => pending.extend(args.iter().map(|arg| &arg.expr)),
            _ => return None,
        }
    }
    Some(names)
}

/// One comparison of two scalar values whose kinds are decided apart.
#[derive(Clone, Copy)]
struct ScalarComparison { values:[Variable;2], sites:[NodeId;2], literals:[bool;2], fractions:[bool;2], site:NodeId }

struct Projection<'a> {
    // Bound in the actual lexical scope before a value block's tail is inspected.
    resultless_movements: BTreeSet<NodeId>,
    // (destination, value, value site): read at the use, never joined.
    scalar_uses: Vec<(Variable, Variable, NodeId)>,
    /// Arguments of sine and cosine. A fraction is never read as 셈수 there.
    trigonometric_reads: BTreeMap<NodeId, String>,
    scalar_comparisons: Vec<ScalarComparison>,
    scene_uses: Vec<(Variable, NodeId)>,
    /// Coordinates written inside a scene call, and the pairs that hold them.
    scene_reads: BTreeSet<NodeId>,
    scene_pairs: BTreeSet<NodeId>,
    distinct_nominal_comparisons: Vec<(ddonirang_lang::Span, String, String)>,
    /// Quotients stored in a name before anything decided its kind, with the
    /// values that they are computed from and the reads, whose kinds are settled
    /// later, that the name was holding at that moment.
    stored_quotients: Vec<StoredQuotient>,
    /// Items that became 셈수 only because a result computed from them did.
    followed_items: BTreeSet<usize>,
    /// Every write to a name, as it was when it was first read.
    csv_tables: BTreeMap<BindingOwner, BTreeMap<String, TypeRef>>,
    named_writes: BTreeMap<String, BTreeMap<NodeId, NamedWrite>>,
    /// Owners whose first write is in `named_writes`.
    noted_owners: BTreeSet<BindingOwner>,
    every_madi: Option<NodeId>,
    integer_widenings: BTreeSet<NodeId>,
    function_failures:Option<&'a std::cell::RefCell<BTreeMap<String,crate::preprocess::ExecutionDiagnostic>>>,
    equation_result_calls: BTreeSet<NodeId>,
    subject_filters: BTreeMap<NodeId, (NodeId, NodeId)>,
    state_machine_bindings: BTreeMap<NodeId, Vec<crate::state_machine_binding::BoundTransition>>,
    formula_calls: BTreeMap<NodeId, (Variable, BTreeSet<String>)>,
    /// In source order, so an inner formula precedes its use.
    formula_sources: Vec<FormulaSource>,
    degree_formula_sites: BTreeSet<NodeId>,
    written_collections: Vec<(NodeId, Vec<NodeId>)>,
    /// The two shapes that one name is written with.
    written_twice: Vec<(Shape, Shape)>,
    fraction_literals: BTreeSet<NodeId>,
    formula_flow: Vec<Shape>,
    generic_calls: BTreeMap<NodeId, SeedDef>,
    source_calls:BTreeMap<NodeId,crate::function_call_graph::SourceCall>,
    result_writes: BTreeMap<NodeId, StorageResultWrite>,
    root_capture_writes:BTreeMap<NodeId,NodeId>,
    source_capture_reads:BTreeMap<NodeId,Option<(NodeId,NodeId)>>,
    source_call_rejections:BTreeMap<NodeId,String>,
    function_roots:BTreeMap<NodeId,crate::function_call_graph::FunctionRoot>,
    value_applications:BTreeMap<NodeId,TypeRef>,
    pure_builtin_calls:BTreeSet<NodeId>,
    disjoint_builtin_calls:BTreeSet<NodeId>,
    effect_builtin_calls:BTreeMap<NodeId,String>,
    named_function_arguments:BTreeMap<NodeId,TypeRef>,
    sort_number_orders:BTreeMap<NodeId,(usize,bool)>,
    sort_order_names:BTreeSet<NodeId>,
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
    literal_initializers: BTreeMap<NodeId, String>,
    records: ddonirang_lang::runtime::RecordSchemas,
    payload_fields:BTreeMap<String,Option<BTreeMap<String,TypeRef>>>,
    nominal_fields:BTreeMap<String,BTreeMap<String,TypeRef>>,
    selected_nominal_field_sites: BTreeSet<NodeId>,
    selected_nominal_field_bindings: BTreeSet<BindingOwner>,
    sums:BTreeMap<String,Vec<ddonirang_lang::SumBranchDecl>>,
    builtin_results: BTreeMap<String, Vec<TypeRef>>,
    builtin_pins: BTreeMap<String, Vec<&'static [&'static str]>>,
    supplies: BTreeMap<NodeId, (SupplyRole, BagVariable)>,
    callable_globals: Scope,
    block_depth: usize,
    block_locals: BTreeSet<BindingOwner>,
    local_write_targets: BTreeSet<NodeId>,
    world_write_targets: BTreeSet<NodeId>,
    analyzed_callables: BTreeSet<NodeId>,
    active_callables: BTreeSet<NodeId>,
    active_result_owners: BTreeSet<NodeId>,
    callable_returns: BTreeMap<NodeId, Shape>,
    source_sites:BTreeMap<NodeId,ddonirang_lang::Span>,
    lexical_locals:BTreeSet<BindingOwner>,
    // Names read before their outer definition was analyzed, and the world
    // writes to look at again once those definitions are known.
    unresolved_names:BTreeMap<NodeId,String>,
    /// Calls outside the standard registry, by the callable that they write.
    unmade_calls:BTreeMap<NodeId,String>,
    world_writes:Vec<(NodeId,Option<String>,Shape)>,
    pattern_binding_types:BTreeMap<BindingOwner,TypeRef>,
    inferred_absences:BTreeSet<BindingOwner>,
    issued_numeric_variables:BTreeSet<usize>,
    range_elements:BTreeSet<usize>,
    range_reads:Vec<Variable>,
    consumed_conditionals:Vec<(NodeId,Shape,Variable)>,
    /// Values read out of a collection, and results computed from them. Their
    /// kind is settled by the collection, possibly after they are used.
    element_values:BTreeSet<usize>,
    exact_unit_collection_proofs: Vec<(NodeId, Shape, ddonirang_core::UnitDim)>,
    t24_calls: BTreeMap<NodeId, T24CallPlan>,
    t24_proofs: Vec<(NodeId, Shape, ddonirang_core::UnitDim)>,
    selection_equalities:Vec<(NodeId,Shape,Shape)>,
    scene_proofs:Vec<(NodeId,Shape,bool,bool)>,
    root_world_hook:bool,
    implicit_world_hook_bindings: BTreeSet<NodeId>,
    // First writes of root names, one per block that does not see another.
    slot_owners: Vec<(String, BindingOwner)>,
    // Only the first, unannotated decimal of a new binding can be promoted.
    decimal_initializers: BTreeMap<BindingOwner, NodeId>,
    promoted_decimals: BTreeSet<BindingOwner>,
    widened_slots: &'a BTreeSet<String>,
    // Saved names whose blocks write different exact kinds. The world holds a
    // 나눔수; every block reads the kind that it wrote itself.
    split_slots: &'a BTreeSet<String>,
    branch_names: crate::branch_names::BranchNames,
    split_writes: Vec<SplitWrite>,
    split_reads: Vec<(NodeId, Variable)>,
}

struct SplitWrite { name: String, variable: Variable, owner: BindingOwner, target: NodeId, value: NodeId }

/// Undeclared world names that several statements write, at least one of them
/// inside a block and at least one with a fraction. Tried one at a time first.
fn split_slot_candidates(program: &CanonProgram, world_decls: &HashSet<String>) -> Vec<BTreeSet<String>> {
    const MAX_SPLIT_NAMES: usize = 8;
    if program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Vec::new(); }
    fn quotient(expression: &Expr) -> bool {
        match &expression.kind {
            ExprKind::Infix { left, op, right } => op == "/" || quotient(left) || quotient(right),
            _ => literal_tree_is_fraction(expression),
        }
    }
    let mut found = BTreeMap::<&str, (usize, bool, bool)>::new();
    let mut defined = BTreeSet::new();
    let mut pending: Vec<(&Stmt, bool)> = program.root_stmts.iter().map(|stmt| (stmt, false)).collect();
    for TopLevelItem::SeedDef(seed) in &program.items {
        if seed.seed_kind == ddonirang_lang::SeedKind::Umjikssi {
            if let Some(body) = &seed.body { pending.extend(body.stmts.iter().map(|stmt| (stmt, false))); }
        }
    }
    while let Some((stmt, inner)) = pending.pop() {
        match stmt {
            Stmt::Mutate { target, value, .. } => if let ExprKind::Var(name) = &target.kind {
                let row = found.entry(name.as_str()).or_default();
                row.0 += 1; row.1 |= inner; row.2 |= quotient(value);
            },
            Stmt::Definition { name, .. } => { defined.insert(name.as_str()); },
            Stmt::If { then_body, else_body, .. } => {
                pending.extend(then_body.stmts.iter().map(|stmt| (stmt, true)));
                if let Some(body) = else_body { pending.extend(body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::Choose { branches, else_body, .. } => {
                pending.extend(else_body.stmts.iter().map(|stmt| (stmt, true)));
                for branch in branches { pending.extend(branch.body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::SumMatch { arms, default_body, .. } => {
                for arm in arms { pending.extend(arm.body.stmts.iter().map(|stmt| (stmt, true))); }
                if let Some(body) = default_body { pending.extend(body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::Try { body, .. } => pending.extend(body.stmts.iter().map(|stmt| (stmt, true))),
            Stmt::Contract { then_body, else_body, .. } => {
                pending.extend(else_body.stmts.iter().map(|stmt| (stmt, true)));
                if let Some(body) = then_body { pending.extend(body.stmts.iter().map(|stmt| (stmt, true))); }
            }
            Stmt::Hook { body, .. } => pending.extend(body.stmts.iter().map(|stmt| (stmt, false))),
            Stmt::ForEach { body, .. } | Stmt::While { body, .. } | Stmt::Repeat { body, .. } | Stmt::RequiredBlock { body, .. } =>
                pending.extend(body.stmts.iter().map(|stmt| (stmt, true))),
            _ => {},
        }
    }
    let names: Vec<_> = found.into_iter()
        .filter(|(name, (writes, inner, fraction))| *writes > 1 && *inner && *fraction && !defined.contains(name) && !world_decls.contains(*name))
        .map(|(name, _)| name.to_owned()).take(MAX_SPLIT_NAMES).collect();
    let mut tries: Vec<BTreeSet<String>> = names.iter().map(|name| BTreeSet::from([name.clone()])).collect();
    if names.len() > 1 { tries.push(names.into_iter().collect()); }
    tries
}

/// Expression sites where a fraction with an integer value behaves like the
/// integer: direct output, arithmetic, comparison, and a plain write to a name
/// (whose own reads are checked the same way). Anything not listed is not ready.
/// The second set holds names also written where the saved type plan does not
/// follow blocks; those keep their first plan.
fn fraction_ready_places(program:&CanonProgram)->(BTreeSet<NodeId>,BTreeSet<String>) {
    use crate::tuple_saved_type_plan::{block_supported,reject_statement_writes};
    let block=|stmt:&Stmt|matches!(stmt,Stmt::ForEach{..}|Stmt::If{..}|Stmt::While{..}|Stmt::Repeat{..}|Stmt::Choose{..}|Stmt::SumMatch{..}|Stmt::Try{..}|Stmt::Contract{..}|Stmt::RequiredBlock{..}) && block_supported(std::slice::from_ref(stmt));
    let plain=|stmt:&Stmt|matches!(stmt,Stmt::Mutate{..}|Stmt::Show{..}|Stmt::Inspect{..});
    let mut ready=BTreeSet::new();let mut unplanned=BTreeSet::new();
    let mut statements=Vec::new();let mut expressions=Vec::new();
    for stmt in program.items.iter().filter_map(|TopLevelItem::SeedDef(seed)|seed.body.as_ref())
        .flat_map(|body|body.stmts.iter()).chain(program.root_stmts.iter()) {
        match stmt {
            Stmt::Hook{kind:ddonirang_lang::HookKind::EveryMadi|ddonirang_lang::HookKind::EveryNMadi(_)|ddonirang_lang::HookKind::Start,body,..} if body.stmts.iter().all(|child|plain(child) || block(child))=>
                statements.extend(body.stmts.iter()),
            _ if plain(stmt) || block(stmt)=>statements.push(stmt),
            // Declarations write their own typed name, not a block slot.
            Stmt::DeclBlock{..}|Stmt::Definition{..}|Stmt::DerivedBinding{..}|Stmt::Expr{..}=>{},
            _=>reject_statement_writes(stmt,&mut unplanned),
        }
    }
    while let Some(stmt)=statements.pop() {
        match stmt {
            Stmt::Mutate{target,value,deferred:false,keep_on_failure:None,..}=>{
                if matches!(target.kind,ExprKind::Var(_)) {ready.insert(target.id);ready.insert(value.id);}
                expressions.push(value);
            },
            Stmt::Show{expr,..}|Stmt::Inspect{expr,..}=>{ready.insert(expr.id);expressions.push(expr);},
            Stmt::Expr{expr,..}=>expressions.push(expr),
            Stmt::If{condition,then_body,else_body,..}=>{
                expressions.push(condition);
                statements.extend(then_body.stmts.iter().chain(else_body.iter().flat_map(|body|body.stmts.iter())));
            },
            Stmt::Try{action,body,..}=>{expressions.push(action);statements.extend(body.stmts.iter());},
            Stmt::Contract{condition,then_body,else_body,..}=>{
                expressions.push(condition);
                statements.extend(else_body.stmts.iter().chain(then_body.iter().flat_map(|body|body.stmts.iter())));
            },
            Stmt::SumMatch{subject,arms,default_body,..}=>{
                expressions.push(subject);
                statements.extend(arms.iter().flat_map(|arm|arm.body.stmts.iter()).chain(default_body.iter().flat_map(|body|body.stmts.iter())));
            },
            Stmt::Choose{branches,else_body,..}=>{
                for branch in branches {expressions.push(&branch.condition);statements.extend(branch.body.stmts.iter());}
                statements.extend(else_body.stmts.iter());
            },
            Stmt::While{condition,body,..}=>{expressions.push(condition);statements.extend(body.stmts.iter());},
            Stmt::ForEach{iterable,body,..}=>{expressions.push(iterable);statements.extend(body.stmts.iter());},
            Stmt::Repeat{body,..}|Stmt::RequiredBlock{body,..}=>statements.extend(body.stmts.iter()),
            _=>{},
        }
    }
    while let Some(expr)=expressions.pop() {
        match &expr.kind {
            ExprKind::Infix{left,op,right}=>{
                if matches!(op.as_str(),"+"|"-"|"*"|"/"|"=="|"!="|"<"|"<="|">"|">=") {ready.insert(left.id);ready.insert(right.id);}
                expressions.push(left);expressions.push(right);
            },
            ExprKind::Choice{condition,then_value,else_value}=>expressions.extend([condition.as_ref(),then_value.as_ref(),else_value.as_ref()]),
            ExprKind::FunctionBlock{result,..}=>expressions.push(result),
            ExprKind::Thunk(body)=>if let [Stmt::Expr{expr,..}]=body.stmts.as_slice() {expressions.push(expr);},
            ExprKind::Eval{thunk,..}=>expressions.push(thunk),
            ExprKind::Call{args,..}=>expressions.extend(args.iter().map(|arg|&arg.expr)),
            ExprKind::TupleConstructor{elements}|ExprKind::CollectionConstructor{elements}|ExprKind::Pipe{stages:elements}=>expressions.extend(elements.iter()),
            _=>{},
        }
    }
    (ready,unplanned)
}

impl NumericConstraintPlan {
    /// Use the expression's own kind, falling back to the stored position
    /// only where the original expression had no resolved numeric kind.
    pub(crate) fn integer_unit_operand(&self, site: NodeId) -> bool {
        if let Some(kind) = self.expressions.get(&site).and_then(NumericKind::from_type) {
            return kind == NumericKind::Integer;
        }
        matches!(self.stored_type(&site), Some(RecordFieldType::Named { name })
            if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "바른수")
    }

    /// The kind that a saved value of this expression has.
    pub(crate) fn stored_type(&self, site: &NodeId) -> Option<&RecordFieldType> {
        self.position_types.get(site).or_else(|| self.formula_answer_types.get(site))
            .or_else(|| self.formula_saved_types.get(site))
    }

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
        let (plan,mixed)=match Self::compile_projection_with_slots(program,world_decls,host,output_atoms,function_failures,&BTreeSet::new(),&BTreeSet::new(),&BTreeSet::new()) {
            // The literals beside a formula answer are read as fractions from the start.
            Ok((plan,mixed)) if !plan.formula_neighbors.is_empty()=>Self::compile_projection_with_slots(program,world_decls,host,output_atoms,None,
                &BTreeSet::new(),&BTreeSet::new(),&plan.formula_neighbors).unwrap_or((plan,mixed)),
            Ok(result)=>result,
            // One name written with an integer in one block and a fraction in
            // another has no single kind. Read each block's own write instead.
            Err(error)=>return split_slot_candidates(program,world_decls).into_iter().find_map(|slots|
                Self::compile_projection_with_slots(program,world_decls,host,output_atoms,None,&BTreeSet::new(),&slots,&BTreeSet::new()).ok())
                .map(|(plan,_)|plan).ok_or(error),
        };
        if mixed.is_empty() {return Ok(plan);}
        let before=mixed.clone();
        // Blocks that do not see each other write one saved name, some with an
        // integer and some with a fraction. Widen the integers as consecutive
        // writes of one name already do, but only while every value that becomes
        // a fraction is used where a fraction works like the integer did. A name
        // needed as an integer elsewhere (range end, argument, element) keeps
        // its first plan, even when the fraction sits in a branch that never runs.
        let (places,unplanned)=fraction_ready_places(program);
        // A name joined from an integer and a fraction has no kind at its reads
        // until the integer is widened.
        let joined=crate::branch_names::BranchNames::of_program(program).any_merged();
        let mixed:BTreeSet<_>=mixed.into_iter().filter(|name|!unplanned.contains(name) && !unplanned.contains("*")).collect();
        let widen=|slots:&BTreeSet<String>|Self::compile_projection_with_slots(program,world_decls,host,output_atoms,None,slots,&BTreeSet::new(),&plan.formula_neighbors).ok()
            .filter(|(widened,left)|left.iter().all(|name|before.contains(name) && !slots.contains(name)) && plan.widens_only_at(widened,&places,joined))
            .map(|(widened,_)|widened);
        if let Some(widened)=widen(&mixed) {return Ok(widened);}
        if mixed.len()<=1 {return Ok(plan);}
        let mut slots=BTreeSet::new();let mut best=None;
        for name in mixed {
            slots.insert(name.clone());
            match widen(&slots) {Some(widened)=>best=Some(widened),None=>{slots.remove(&name);}}
        }
        Ok(best.unwrap_or(plan))
    }
    fn widens_only_at(&self,widened:&Self,places:&BTreeSet<NodeId>,joined:bool)->bool {
        let is=|kind:&RecordFieldType,name:&str|matches!(kind,RecordFieldType::Named{name:own} if own==name);
        (joined || self.position_types.len()==widened.position_types.len()) && self.position_types.iter().all(|(site,kind)|
            widened.position_types.get(site).is_some_and(|other|other==kind
                || places.contains(site) && is(kind,"바른수") && is(other,"나눔수")))
    }
    fn compile_projection_with_slots<'a>(program:&'a CanonProgram,world_decls:&HashSet<String>,host:Option<&crate::runtime_surface::BogaeHostNumericSupply>,
        output_atoms:Option<&'a crate::authored_project::registration::ResolvedRegisteredAtomResultTypeV1>,
        function_failures:Option<&'a std::cell::RefCell<BTreeMap<String,crate::preprocess::ExecutionDiagnostic>>>,
        widened_slots:&'a BTreeSet<String>,split_slots:&'a BTreeSet<String>,fraction_literals:&BTreeSet<NodeId>)->Result<(Self,BTreeSet<String>),String>{
        let mut projection = Projection {
            resultless_movements: BTreeSet::new(),
            scalar_uses:Vec::new(),trigonometric_reads:BTreeMap::new(),scalar_comparisons:Vec::new(),scene_uses:Vec::new(),scene_reads:BTreeSet::new(),scene_pairs:BTreeSet::new(),distinct_nominal_comparisons:Vec::new(),stored_quotients:Vec::new(),followed_items:BTreeSet::new(),csv_tables:BTreeMap::new(),named_writes:BTreeMap::new(),noted_owners:BTreeSet::new(),every_madi:None,
            equation_result_calls:BTreeSet::new(),
            subject_filters: BTreeMap::new(),
            state_machine_bindings: BTreeMap::new(),
            formula_calls: BTreeMap::new(), formula_sources: Vec::new(), degree_formula_sites: BTreeSet::new(), written_collections: Vec::new(), written_twice: Vec::new(), fraction_literals: fraction_literals.clone(), formula_flow:Vec::new(), generic_calls: BTreeMap::new(),source_calls:BTreeMap::new(),result_writes:BTreeMap::new(),root_capture_writes:BTreeMap::new(),source_capture_reads:BTreeMap::new(),source_call_rejections:BTreeMap::new(),function_roots:BTreeMap::new(),named_function_roots:BTreeMap::new(), named_function_arguments: BTreeMap::new(), sort_number_orders: BTreeMap::new(), sort_order_names: BTreeSet::new(), value_applications: BTreeMap::new(), pure_builtin_calls: BTreeSet::new(),disjoint_builtin_calls:BTreeSet::new(),effect_builtin_calls:BTreeMap::new(),
            program, output_atoms, function_failures, graph: NumericConstraints::default(), bags:BagConstraints::default(), shapes: BTreeMap::new(), sequence_sources: BTreeMap::new(), field_sources: BTreeMap::new(), storage_reads: BTreeMap::new(), map_sources: BTreeMap::new(), function_map_sources: BTreeMap::new(), block_result_sources: BTreeMap::new(), storage_writes: BTreeMap::new(),
            literal_sites: BTreeMap::new(), exact_integer_literals:BTreeMap::new(), bindings: BTreeMap::new(), foreach_sources: BTreeMap::new(), branch_previous_sources: BTreeMap::new(), lambda_capture_sources: BTreeMap::new(), callables: BTreeMap::new(),
            literal_initializers: BTreeMap::new(),
            literal_trees: BTreeSet::new(), records: BTreeMap::new(), payload_fields:BTreeMap::new(),nominal_fields:BTreeMap::new(),
            selected_nominal_field_sites: BTreeSet::new(), selected_nominal_field_bindings: BTreeSet::new(),
            sums:program.root_stmts.iter().filter_map(|stmt|match stmt {
                Stmt::SumDefinition{name,branches,..}=>Some((name.clone(),branches.clone())),_=>None,
            }).collect(),builtin_results:BTreeMap::new(),builtin_pins:BTreeMap::new(),supplies:BTreeMap::new(),
            callable_globals:Scope::new(),block_depth:0,block_locals:BTreeSet::new(),local_write_targets:BTreeSet::new(),world_write_targets:BTreeSet::new(),
            analyzed_callables:BTreeSet::new(),active_callables:BTreeSet::new(),active_result_owners:BTreeSet::new(),callable_returns:BTreeMap::new(),
            source_sites:BTreeMap::new(),
            lexical_locals:BTreeSet::new(),unresolved_names:BTreeMap::new(),unmade_calls:BTreeMap::new(),world_writes:Vec::new(),pattern_binding_types:BTreeMap::new(),inferred_absences:BTreeSet::new(),issued_numeric_variables:BTreeSet::new(),range_elements:BTreeSet::new(),range_reads:Vec::new(),integer_widenings:BTreeSet::new(),
            consumed_conditionals:Vec::new(),element_values:BTreeSet::new(),exact_unit_collection_proofs:Vec::new(),t24_calls:BTreeMap::new(),t24_proofs:Vec::new(),selection_equalities:Vec::new(),scene_proofs:Vec::new(),root_world_hook:false,implicit_world_hook_bindings:BTreeSet::new(),
            slot_owners:Vec::new(),widened_slots,split_slots,split_writes:Vec::new(),split_reads:Vec::new(),
            decimal_initializers: BTreeMap::new(),
            promoted_decimals: BTreeSet::new(),
            branch_names:crate::branch_names::BranchNames::of_program(program),
        };
        for signature in ddonirang_lang::stdlib::minimal_stdlib_sigs() {
            let name=ddonirang_lang::stdlib::canonicalize_stdlib_alias(signature.name);
            projection.builtin_pins.entry(name.into()).or_default().push(signature.params);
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
        projection.bags.fields=projection.records.iter().chain(&projection.nominal_fields)
            .map(|(name,fields)|(name.clone(),fields.clone())).collect();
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
                    // A := written inside a callable is its own name, even when it is
                    // spelled like a 채비 name. Only relocated setup lies outside it.
                    if let Stmt::Definition {name,span,..}=statement {
                        let own=seed.span!=body.span && seed.span.start<=span.start && span.end<=seed.span.end;
                        if !own && world_decls.contains(name) { projection.statements(program.id,&mut globals,std::slice::from_ref(statement),None)?; }
                    }
                }
            }
        }
        for name in split_slots {
            let slot=projection.declared(&NumericKind::Rational.type_ref(),program.id)?;
            globals.insert(name.clone(),(BindingOwner{scope:program.id,declaration:program.id},slot));
        }
        // Hooks and 움직씨 are analyzed before the root definitions. The authored
        // function type of an outer name is already known without its value.
        if program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
            for statement in &program.root_stmts {
                if let Stmt::Definition{id,name,type_ref:type_ref @ TypeRef::Function{..},..}=statement {
                    if globals.contains_key(name) {continue;}
                    let shape=projection.declared(type_ref,*id)?;
                    globals.insert(name.clone(),(BindingOwner{scope:program.id,declaration:*id},shape));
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
                Stmt::Mutate{target,value,..} if matches!(&target.kind,ExprKind::Var(name) if !split_slots.contains(name))=>Some(value),
                _=>None,
            };
            // A value read from a split name waits until the block that wrote it is known.
            let known=(!split_slots.is_empty()).then(|| {
                let mut known=globals.clone();
                known.retain(|name,_|!split_slots.contains(name));
                known
            });
            if value.is_some_and(|value|precollectable_initializer(value,known.as_ref().unwrap_or(&globals),&projection.callables)) {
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
                    if let Some(binding)=root.get(name).filter(|_|!split_slots.contains(name)) {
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
        // Hooks and 움직씨 are analyzed before the outer definitions they read.
        for (site,name,shape) in &projection.world_writes {
            if projection.contains_function_shape(shape) {
                return Err(projection.located_source_failure(*site,"E_FUNCTION_WORLD_STORE",crate::function_call_graph::world_store_message(name.as_deref())));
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
        // A coordinate that is itself a root of an earlier state is part of the
        // same component as the state.
        for (_,shape,pair,_) in projection.scene_proofs.clone() {
            let mut anchors=0;
            if !pair && matches!(shape,Shape::BagElement(_)) && projection.static_numeric_sources(&shape,&mut BTreeSet::new(),&mut anchors) && anchors>0 {
                projection.project_static_numeric(&shape)?;
            }
        }
        let mut independent_bag_owners=Vec::new();
        // 바른수 elements compared with a fraction literal, read as 나눔수 there.
        let mut exact_element_reads=Vec::new();
        if !projection.consumed_conditionals.is_empty() || !projection.selection_equalities.is_empty() || !projection.bags.operations.is_empty() || !projection.bags.comparisons.is_empty() || !projection.scene_proofs.is_empty() {
            // Resolve the inputs without the conditional builtin's output
            // requirement. A self-assignment must not certify its own pins.
            let mut independent=projection.graph.clone();independent.finish()?;
            for (site,shape,pair,allow_binary64) in &projection.scene_proofs {
                let resolved=Projection::finish_shape_in(shape,&independent,&projection.bags);
                let scalar=if *pair {
                    match resolved.as_ref() {Some(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(&args[0]),_=>None}
                }else{resolved.as_ref()};
                if !scalar.is_some_and(|kind| Projection::scene_kind(kind, *allow_binary64)) {
                    return Err(projection.located_type_failure(*site,"장면 좌표의 수 씨를 하나로 정할 수 없습니다. 갈래마다 다른 씨를 담았다면 `이름:나눔수 := 0.`처럼 씨를 먼저 적으세요"));
                }
            }
            for id in 0..projection.bags.nodes.len() {
                if projection.bags.nodes[projection.bags.root(BagVariable(id))].passive {continue;}
                independent_bag_owners.push((BagVariable(id),Projection::finish_shape_in(&Shape::BagElement(BagVariable(id)),&independent,&projection.bags)));
            }
            for (index,operation) in projection.bags.operations.iter().enumerate() {
                if Projection::finish_shape_in(&Shape::BagOperation(index),&independent,&projection.bags).is_none() {
                    return Err(projection.failure(operation.site,"차림이나 짝맞춤에서 꺼낸 값의 씨를 정할 수 없어 이 셈을 할 수 없습니다. 정수와 분수를 함께 썼다면 정수도 1/1처럼 분수로 적어 보세요. 그 밖에는 담는 이름에 원소의 씨를 적으세요. 예: `x:(바른수)차림`, 단위가 붙은 수는 `x:(바른수@m)차림`"));
                }
            }
            for operation in projection.bags.operations.iter().chain(&projection.bags.comparisons) {
                let operands=[&operation.left,&operation.right];
                let kinds=operands.map(|shape|Projection::finish_shape_in(shape,&independent,&projection.bags));
                for index in 0..2 {
                    if operation.literals[index] {
                        if let (Shape::Numeric(variable),Some(kind))=(operands[index],kinds[1-index].as_ref().and_then(NumericKind::from_type)) {
                            projection.graph.require(*variable,kind.for_literal(operation.fractions[index]),operation.site)?;
                        }
                    }
                }
            }
            for operation in &projection.bags.comparisons {
                let mut active=BTreeSet::new();
                let (left,right)=Projection::bag_operation_operands(operation,&independent,&projection.bags,&mut active);
                let scalars=[&left,&right].map(|kind|kind.as_ref().and_then(NumericKind::from_type));
                if let Some(index)=(0..2).find(|&index|operation.fractions[index] && !operation.literals[1-index]
                    && scalars[index]==Some(NumericKind::Rational) && scalars[1-index]==Some(NumericKind::Integer)) {
                    exact_element_reads.push(operation.sites[1-index]);
                    continue;
                }
                if let Some((a,b))=left.as_ref().zip(right.as_ref()).and_then(|(left,right)|numeric_comparison_conflict(left,right)) {
                    return Err(format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: {} 비교의 가방 원소 씨는 {:?}/{:?}입니다. 자동 변환하지 않습니다",operation.op,a.type_ref(),b.type_ref()));
                }
                if left.is_none() || right.is_none() {return Err(projection.failure(operation.site,"차림에서 꺼낸 값의 비교에 필요한 씨를 정하지 못했습니다. 분수와 그 내림을 비교하려면 (값 - ((값) 내림) > 0)처럼 차이를 0과 비교해 보세요"));}
            }
            for (site,left_shape,right_shape) in &projection.selection_equalities {
                // Unit-bearing candidates do not have a scalar TypeRef. Compare
                // their independently supplied dimensions before scalar fallback.
                if projection.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                    if let Some(dim) = projection.selected_exact_unit_dimension(left_shape) {
                        if projection.selected_exact_unit_dimension(right_shape) == Some(dim) {
                            continue;
                        }
                    }
                }
                let left=Projection::finish_shape_in(left_shape,&independent,&projection.bags);
                let right=Projection::finish_shape_in(right_shape,&independent,&projection.bags);
                if left.is_none() || left!=right {
                    let label=|shape:&Shape,kind:&Option<TypeRef>|match kind {
                        Some(TypeRef::Named(name))=>format!("씨 {name}"),
                        Some(TypeRef::Applied{name,args})=>format!("적용씨 {name}/{}",args.len()),
                        Some(_)=>"구조씨".into(),
                        None=>match shape {Shape::Unknown(_)=>"미공급".into(),Shape::SelectionCandidates(items)=>format!("미해소 원후보 {}개",items.len()),_=>"미해소".into()},
                    };
                    let advice = match (&left, &right) {
                        (Some(TypeRef::Named(kind)), None) | (None, Some(TypeRef::Named(kind)))
                            if matches!(kind.as_str(), "바른수" | "나눔수") =>
                            format!("꺼낸 값을 담는 이름에 씨를 적어 보세요. 예: 값:{kind} := 차림이름[번호]."),
                        (Some(TypeRef::Named(a)), Some(TypeRef::Named(b)))
                            if matches!((a.as_str(), b.as_str()), ("바른수", "나눔수") | ("나눔수", "바른수")) =>
                            "차림을 만들 때 정수도 분수로 적어 보세요. 예: 차림[1/1, 1/2].".into(),
                        _ => "차림에서 꺼낸 값과 다시 담는 값의 씨를 확인하세요.".into(),
                    };
                    let place = projection.source_sites.get(site).or_else(|| projection.program.origin.node_spans.get(site))
                        .and_then(|span| projection.program.origin.source.get(..span.start))
                        .map(|prefix| format!("{}줄: ", prefix.bytes().filter(|byte| *byte == b'\n').count()+1))
                        .unwrap_or_default();
                    return Err(projection.located_type_failure(*site, &format!(
                        "{place}선택 결과의 원후보 씨가 독립적으로 같아야 합니다 ({}/{}). {advice}",
                        label(left_shape,&left),label(right_shape,&right))));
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
                        Shape::ConditionalScalar{..}=>"조건부 수학 호출".into(),
                        _=>"파생 수 연산".into(),
                    };
                    return Err(projection.located_type_failure(*site,&format!("수 결과씨에는 독립적으로 해소된 원문 입력 owner가 필요합니다 ({detail}). 선택 후보 또는 등록 함수의 입력 씨를 확인하세요. 자동 변환은 없습니다")));
                }
            }
            for (site,shape,result) in &projection.consumed_conditionals {
                // F5-GA[INDEPENDENT-OWNER]: the preceding pass checked every same shape against the unchanged independent graph and bags.
                let kind=Projection::finish_shape_in(shape,&independent,&projection.bags).as_ref().and_then(NumericKind::from_type).expect("checked independent owner");
                // An item read in place was asked for no kind of its own. It only follows its reader.
                if kind.is_approximate() && projection.graph.explicit_kind(*result).is_none()
                    && matches!(shape,Shape::DeferredSelection{index:Some(_),..}|Shape::SelectionCandidates(_)|Shape::BagElement(_))
                    && projection.element_sources(shape).is_some_and(|items|items.iter().all(|item|projection.graph.root(*item)==projection.graph.root(*result))) {
                    projection.followed_items.insert(result.0);
                }
                projection.graph.require(*result,kind,*site)?;
            }
        }
        projection.settle_compared_literals()?;
        projection.graph.finish()?;
        let mut use_conversions=projection.use_conversions()?;
        use_conversions.extend(exact_element_reads.into_iter().map(|site|(site,NumericKind::Rational)));
        let split_owners=projection.split_conversions(&mut use_conversions)?;
        for (owner,independent) in independent_bag_owners {
            if projection.finish_shape(&Shape::BagElement(owner))!=independent {
                return Err("E_TYPE_MISMATCH: 가방 결과의 소비자 제약으로 원 후보씨를 역발급할 수 없습니다".into());
            }
        }
        for (site,shape,result) in &projection.consumed_conditionals {
            if projection.finish_shape(shape)!=Some(projection.graph.resolved(*result).type_ref()) {return Err(projection.failure(*site,"독립 입력 owner가 결과 해소 뒤 변경됐습니다"));}
        }
        let mut result = Self::default();
        result.literal_initializers = std::mem::take(&mut projection.literal_initializers);
        result.integer_widenings = projection.integer_widenings.clone();
        result.use_conversions = use_conversions;
        result.scene_pairs = std::mem::take(&mut projection.scene_pairs);
        result.distinct_nominal_comparisons = std::mem::take(&mut projection.distinct_nominal_comparisons);
        result.implicit_world_hook_bindings = projection.implicit_world_hook_bindings.clone();
        result.local_write_targets = projection.local_write_targets.difference(&projection.world_write_targets).copied().collect();
        for (site,(variable,integer_inputs)) in &projection.formula_calls {
            if projection.graph.explicit_kind(*variable)==Some(NumericKind::Rational) {
                result.exact_formula_calls.insert(*site,integer_inputs.clone());
            }
        }
        let unwritten_formulas;
        (result.formula_uses, unwritten_formulas) = projection.settle_formula_uses();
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
        result.function_roots=projection.function_roots.clone();result.named_function_roots=projection.named_function_roots.clone();result.named_function_arguments=projection.named_function_arguments.clone();result.sort_number_orders=projection.sort_number_orders.clone();result.sort_order_names=projection.sort_order_names.clone();result.value_applications=projection.value_applications.clone();result.pure_builtin_calls=projection.pure_builtin_calls.clone();result.disjoint_builtin_calls=projection.disjoint_builtin_calls.clone();result.effect_builtin_calls=projection.effect_builtin_calls.clone();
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
        projection.bags.formula_kinds_visible = true;
        for (site, shape) in &projection.shapes {
            if result.position_types.contains_key(site) { continue; }
            if let Some(kind) = projection.finish_descriptor(shape) { result.formula_answer_types.insert(*site, kind); }
        }
        // The elements of one written 차림 share a kind. A formula answer
        // among them has none of its own to ask for, so it is matched here.
        for (collection, elements) in &projection.written_collections {
            if !elements.iter().any(|site| result.formula_answer_types.contains_key(site)) { continue; }
            let kinds: Vec<_> = elements.iter().map(|site| match projection.shapes.get(site) {
                Some(Shape::Numeric(variable)) => Some(projection.graph.resolved(*variable)),
                Some(shape) => projection.finish_shape(shape).as_ref().and_then(NumericKind::from_type),
                None => None,
            }).collect();
            if !kinds.contains(&Some(NumericKind::Rational)) { continue; }
            let exact = kinds.iter().all(|kind| matches!(kind, Some(NumericKind::Integer | NumericKind::Rational)));
            if exact {
                result.formula_answer_types.insert(*collection, RecordFieldType::Applied {
                    name: "차림".into(), args: vec![RecordFieldType::Named { name: "나눔수".into() }],
                });
            }
            for (site, kind) in elements.iter().zip(kinds) {
                if exact && kind == Some(NumericKind::Integer) { result.use_conversions.insert(*site, NumericKind::Rational); }
                else if !exact && result.formula_answer_types.contains_key(site) { result.use_conversions.insert(*site, NumericKind::Approximate); }
            }
        }
        if !unwritten_formulas.is_empty() {
            for (site, variable) in unwritten_formulas {
                match variable {
                    Some(variable) => projection.bags.constant_formulas.push((variable, NumericKind::Rational)),
                    None => { projection.bags.formula_results.insert(site, NumericKind::Rational); }
                }
            }
            for (site, shape) in &projection.shapes {
                if result.stored_type(site).is_some() { continue; }
                if let Some(kind) = projection.finish_descriptor(shape) { result.formula_saved_types.insert(*site, kind); }
            }
        }
        result.formula_bindings = projection.bindings.iter()
            .filter(|(_, shape)| projection.finish_shape(shape).is_some()).map(|(owner, _)| owner.declaration).collect();
        result.formula_neighbors = projection.formula_neighbors();
        projection.bags.formula_kinds_visible = false;
        for write in projection.split_writes.iter().filter(|write|split_owners.contains(&write.owner)) {
            result.expressions.insert(write.target,NumericKind::Rational.type_ref());
            if let TypeRef::Named(name)=NumericKind::Rational.type_ref() {result.position_types.insert(write.target,RecordFieldType::Named{name});}
        }
        for (site, kind) in &result.use_conversions {
            if let TypeRef::Named(name) = kind.type_ref() { result.position_types.insert(*site, RecordFieldType::Named { name }); }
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
        result.inferred_exact_storage.extend(
            projection.promoted_decimals.iter().map(|owner| owner.declaration),
        );
        for (owner, shape) in &projection.bindings {
            if split_owners.contains(owner) { result.bindings.insert(*owner, NumericKind::Rational.type_ref()); continue; }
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
        let mut integers=BTreeSet::new();let mut fractions=BTreeSet::new();
        for (name,owner) in &projection.slot_owners {
            match result.bindings.get(owner).and_then(NumericKind::from_type) {
                Some(NumericKind::Integer)=>{integers.insert(name.clone());},
                Some(NumericKind::Rational)=>{fractions.insert(name.clone());},
                _=>{},
            }
        }
        let mixed=integers.intersection(&fractions).cloned().collect();
        Ok((result,mixed))
    }
    pub(crate) fn source_binding_type(&self,scope:NodeId,declaration:NodeId)->Option<&TypeRef>{self.bindings.get(&BindingOwner{scope,declaration})}
}

// A module-local declaration can be relocated to protect a free
// builtin in a different module. Only its candidate spelling changes.
pub(crate) fn builtin_candidate_name<'a>(program: &CanonProgram, site: NodeId, surface: &'a str) -> &'a str {
    if let Some(&original) = program.origin.j1_basic_overload_targets.get(&site) {
        return original;
    }
    if program.origin.authored_call_candidates.get(&site).is_some_and(|owners| !owners.is_empty()) {
        if let Some((address, name)) = surface.strip_prefix("__ddn_mod_").and_then(|tail| tail.split_once('_')) {
            if address.len() == 24 && address.bytes().all(|c| c.is_ascii_hexdigit()) {
                return ddonirang_lang::stdlib::canonicalize_stdlib_alias(name);
            }
        }
    }
    ddonirang_lang::stdlib::canonicalize_stdlib_alias(surface)
}

impl Projection<'_> {
    // Use only settled argument kinds. An unbound numeric literal cannot
    // exclude the authored owner and must not be forced by the result type.
    // Compare the producer's own domain, before a candidate pin can
    // constrain it. A missing proof never sends an argument to a builtin.
    fn excludes_authored_pin(pin: &TypeRef, actual: &TypeRef) -> bool {
        use ddonirang_lang::ordinary_callable::proven_disjoint_input_domain;
        if let (Some(required), Some(found)) = (NumericKind::from_type(pin), NumericKind::from_type(actual)) {
            return required != found
                && !(required.is_approximate() && found.is_approximate())
                && !(required == NumericKind::Rational && found == NumericKind::Integer)
                && !(required == NumericKind::Exact && matches!(found, NumericKind::Integer | NumericKind::Rational));
        }
        // The ordinary family groups numbers together. Binary64 still
        // belongs to that family for a disjointness proof against text.
        if NumericKind::from_type(actual).is_some() {
            return proven_disjoint_input_domain(pin, &TypeRef::Named("수".into()));
        }
        if let (TypeRef::Applied { name: left, args: a }, TypeRef::Applied { name: right, args: b }) = (pin, actual) {
            if left == "차림" && right == left && a.len() == 1 && b.len() == 1 {
                return Self::excludes_authored_pin(&a[0], &b[0]);
            }
        }
        proven_disjoint_input_domain(pin, actual)
    }

    /// A 묶음씨, 이름씨 or 고름씨 that this source declares.
    fn is_declared_value_kind(&self, kind: &TypeRef) -> bool {
        let TypeRef::Named(name) = kind else { return false; };
        self.records.contains_key(name) || self.sums.contains_key(name)
            || self.nominal_value_owner(kind).is_some()
    }

    // Such a pin never takes a bare number, text or list. Only a settled
    // actual kind can show this; an unknown one keeps the authored owner.
    fn declared_pin_excludes(&self, pin: &TypeRef, actual: &TypeRef) -> bool {
        if let (TypeRef::Applied { name: left, args: a }, TypeRef::Applied { name: right, args: b }) = (pin, actual) {
            if let ([wanted], [found]) = (a.as_slice(), b.as_slice()) {
                return left == "차림" && right == "차림" && self.declared_pin_excludes(wanted, found);
            }
        }
        self.is_declared_value_kind(pin)
            && (NumericKind::from_type(actual).is_some()
                || matches!(actual, TypeRef::Named(name) | TypeRef::Applied { name, .. } if name == "글" || name == "차림"))
    }

    fn disjoint_builtin(&self, site: NodeId, func: &str, canonical: &str,
        args: &[ddonirang_lang::ArgBinding], actuals: &[Shape]) -> bool {
        use ddonirang_lang::ordinary_callable::{is_v1_ordinary_callable, proven_disjoint_input_domain, scalar_math_builtin};
        let scalar = scalar_math_builtin(canonical);
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25
            || args.len() != actuals.len() || args.is_empty() { return false; }
        let unary = args.len() == 1;
        // Resolved positions are not written labels. A single particle
        // has no permutation, but an explicit pin must retain its owner.
        if args.iter().any(|arg| {
            self.program.origin.authored_pin_label_span(arg.id).is_some()
                || (arg.josa.is_some() && !unary)
                || (arg.resolved_pin.is_some() && arg.josa.is_none()
                    && arg.binding_reason != ddonirang_lang::BindingReason::Positional)
        }) { return false; }
        let Some(seeds) = self.callables.get(func) else { return false; };
        let owners = self.program.origin.authored_call_candidates.get(&site);
        let admitted = |seed: &ddonirang_lang::SeedDef| owners.is_none_or(|ids| ids.contains(&seed.id));
        if !seeds.iter().any(|seed| admitted(seed)) { return false; }
        let types = actuals.iter().map(|shape| self.finish_shape(shape)).collect::<Vec<_>>();
        let quantity = |shape: &Shape| matches!(shape, Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_));
        let number = |kind: &Option<TypeRef>| kind.as_ref().and_then(NumericKind::from_type);
        let builtin_accepts = if unary && matches!(canonical, "절댓값" | "반올림") {
            quantity(&actuals[0]) || number(&types[0]).is_some()
        } else if unary && matches!(canonical, "길이" | "합계" | "평균") {
            match types[0].as_ref() {
                Some(TypeRef::Named(name)) => canonical == "길이" && matches!(name.as_str(), "글" | "차림"),
                Some(TypeRef::Applied { name, args }) if name == "차림" =>
                    canonical == "길이" || matches!(args.as_slice(), [element] if NumericKind::from_type(element).is_some()),
                _ => false,
            }
        } else if let Some(math) = scalar {
            let arity = if math == ddonirang_lang::ordinary_callable::ScalarMathBuiltin::Atan2 { 2 } else { 1 };
            types.len() == arity && types.iter().all(|ty| number(ty).is_some())
        } else {
            self.builtin_pins.get(canonical).is_some_and(|signatures| signatures.iter().any(|pins| {
                pins.len() == types.len() && pins.iter().zip(&types).all(|(pin, ty)| {
                    ty.as_ref().is_some_and(|kind| TypeRef::Named((*pin).into()) == *kind
                        || (*pin == "수" && NumericKind::from_type(kind).is_some()))
                })
            }))
        };
        builtin_accepts && seeds.iter().filter(|seed| admitted(seed)).all(|seed| {
            is_v1_ordinary_callable(seed)
                && seed.type_params.is_empty() && seed.params.iter().all(|pin| !pin.optional && pin.default_value.is_none())
                && (seed.params.len() != actuals.len()
                    || seed.params.iter().zip(&types).zip(actuals).any(|((pin, ty), shape)| {
                    // A declared value kind has its own name, not a built-in tag.
                    if ty.as_ref().is_some_and(|kind| self.declared_pin_excludes(&pin.type_ref, kind)) {
                        return true;
                    }
                    if quantity(shape) {
                        return self.is_declared_value_kind(&pin.type_ref)
                            || NumericKind::from_type(&pin.type_ref).is_some()
                            || proven_disjoint_input_domain(&pin.type_ref, &TypeRef::Named("수".into()));
                    }
                    ty.as_ref().is_some_and(|kind| Self::excludes_authored_pin(&pin.type_ref, kind))
                }))
        })
    }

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

    /// The type of a function value held by a local name or a pin.
    fn held_function(scope:&Scope,name:&str)->Option<TypeRef>{
        match scope.get(name){
            Some((_,Shape::Declared(kind @ TypeRef::Function{..})))=>Some(kind.clone()),
            _=>None,
        }
    }

    /// `(값) 이름`: apply a held function value. Its own type, not a definition
    /// of the same spelling, supplies the pins and the result.
    fn apply_held_function(&mut self,scope_id:NodeId,scope:&mut Scope,expression:&Expr,name:&str,
        args:&[ddonirang_lang::ast::ArgBinding],kind:TypeRef)->Result<Shape,String>{
        let TypeRef::Function{params,result}=&kind else{unreachable!("held_function returns a function type")};
        if args.len()!=params.len()||args.iter().any(|arg|arg.josa.is_some()||arg.resolved_pin.is_some()){
            return Err(self.located_source_failure(expression.id,"E_CHECK_FUNCTION_ARITY",
                format!("E_CHECK_FUNCTION_ARITY: 함수값 '{name}'{particle} 값 {}개를 차례로 받습니다. 이름표나 조사는 붙이지 않습니다",params.len(),
                    particle = ddonirang_lang::name_particle(&name, "은"))));
        }
        for (arg,kind) in args.iter().zip(params){
            let actual=self.expression_expected(scope_id,scope,&arg.expr,kind)?;
            let expected=self.declared(kind,arg.id)?;
            if matches!((&expected,&actual),(Shape::Numeric(_),Shape::Declared(_)))
                ||matches!((&expected,&actual),(Shape::Declared(expected),Shape::Numeric(_)) if NumericKind::from_type(expected).is_none()){
                return Err(self.located_source_failure(arg.expr.id,"E_CHECK_TYPE_MISMATCH",
                    format!("E_CHECK_TYPE_MISMATCH: 함수값 '{name}'에 넘긴 값의 씨가 맞지 않습니다: 기대 {}",ddonirang_lang::runtime::format_type_ref(kind))));
            }
            if has_concrete_numeric_element_owner(kind){self.value_use(&expected,&actual,arg.id,arg.expr.id)?;}
            else{self.same_shape(&expected,&actual,arg.expr.id)?;}
        }
        if self.value_applications.insert(expression.id,kind.clone()).is_some_and(|old|old!=kind){
            return Err(self.failure(expression.id,"E_FUNCTION_CALL_CONTEXT: 같은 원문의 함수값 씨가 문맥마다 다릅니다"));
        }
        let shape=self.declared(result,expression.id)?;
        self.shapes.insert(expression.id,shape.clone());Ok(shape)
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
                    free.extend(crate::source_analysis::applied_free_names(body,&bound,|_,name|Self::held_function(scope,name).is_some()).unwrap_or_default());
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
            Shape::BagElement(owner)=>self.supplied_roots(*owner)
                .is_some_and(|roots|roots.into_iter().all(|(input,_)|self.static_numeric_sources(input,active,anchors))),
            Shape::Unknown(_)=>self.supplied(shape).is_some_and(|(role,owner)|role==SupplyRole::Element
                && self.static_numeric_sources(&Shape::BagElement(owner),active,anchors)),
            _=>false,
        }
    }

    /// Every square root written to this name. A callable and a block may
    /// both store one under the same name. Arithmetic stored beside a root has
    /// no root site of its own.
    fn supplied_roots(&self,owner:BagVariable)->Option<Vec<(&Shape,Option<NodeId>)>> {
        let mut roots:Vec<(&Shape,Option<NodeId>)>=Vec::new();
        let mut seen=BTreeSet::new();let mut pending=vec![self.bags.root(owner)];
        while let Some(bag)=pending.pop() {
            if !seen.insert(bag) {continue;}
            for seed in &self.bags.nodes[bag].seeds {
                let items=match seed {
                    Shape::BagPreview(linked)|Shape::CollectionFlow(linked)=>{pending.push(self.bags.root(*linked));continue;}
                    Shape::Collection(items)=>items,
                    _=>return None,
                };
                match items.as_ref() {
                    [Shape::ConditionalScalar{site,rule:ScalarResultRule::SquareRoot,args}]=>{
                        let input=args.first()?;
                        if !roots.iter().any(|(_,known)|*known==Some(*site)) {roots.push((input,Some(*site)));}
                    }
                    [value @ Shape::BagOperation(index)]=>{
                        if !roots.iter().any(|(known,site)|site.is_none() && matches!(known,Shape::BagOperation(other) if other==index)) {roots.push((value,None));}
                    }
                    _=>return None,
                }
            }
        }
        roots.iter().any(|(_,site)|site.is_some()).then_some(roots)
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
                let op=&self.bags.operations[*index];let (left,right,operator,site,literals,fractions)=(op.left.clone(),op.right.clone(),op.op.clone(),op.site,op.literals,op.fractions);
                let left=self.project_static_numeric(&left)?;let right=self.project_static_numeric(&right)?;
                let fraction=if literals==[true,false] && fractions[0] {Some((left,right))}
                    else if literals==[false,true] && fractions[1] {Some((right,left))} else {None};
                match fraction.map(|(literal,other)|(literal,self.graph.explicit_kind(other))) {
                    // The operation's own signatures settle the literal, as
                    // they do beside a plain name.
                    Some((_,None))=>{},
                    Some((literal,Some(NumericKind::Integer)))=>self.graph.require(literal,NumericKind::Rational,site)?,
                    _=>if literals.iter().any(|literal|*literal) {self.graph.same(left,right)?;},
                }
                let output=self.graph.operation(left,right,&operator,site);self.graph.same(result,output)?;Ok(result)
            },
            Shape::BagElement(owner)=>{
                let roots=self.supplied_roots(*owner).expect("preflight square root").into_iter()
                    .map(|(input,site)|(input.clone(),site)).collect::<Vec<_>>();
                let mut result=None;
                for (input,site) in roots {
                    let value=self.project_static_numeric(&input)?;
                    let root=match site {Some(site)=>self.graph.square_root(value,site),None=>value};
                    match result {Some(first)=>self.graph.same(first,root)?,None=>result=Some(root)}
                }
                Ok(result.expect("preflight square root"))
            },
            Shape::Unknown(_)=>{
                let (_,owner)=self.supplied(shape).expect("preflight element supply");
                self.project_static_numeric(&Shape::BagElement(owner))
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

    // An iteration item or a selected element stays deferred: the square only
    // carries its sources on, and arithmetic settles them as it does for `x * x`.
    fn square_keeps_kind(&self,base:&Shape)->bool {
        let sources=match base {
            Shape::Numeric(value)=>return matches!(self.graph.explicit_kind(*value),None|Some(NumericKind::Integer)),
            Shape::SelectionCandidates(items)=>Some(items.to_vec()),
            Shape::DeferredSelection{target,index}=>self.source_selections(target,*index,&mut BTreeSet::new()),
            _=>None,
        };
        sources.is_some_and(|items|!items.is_empty() && items.iter().all(|item|matches!(item,Shape::Numeric(value)
            if matches!(self.graph.explicit_kind(*value),None|Some(NumericKind::Integer|NumericKind::Rational|NumericKind::Approximate)))))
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
        matches!(kind, Some(NumericKind::Integer | NumericKind::Rational | NumericKind::Approximate | NumericKind::Exact))
            || (allow_binary64 && kind == Some(NumericKind::Binary64))
    }

    /// A plane accepts quantities; space3 keeps the original unitless contract.
    fn scene_kind(kind: &TypeRef, allow_binary64: bool) -> bool {
        (allow_binary64 && declared_unit_shape(kind).is_some())
            || exact_type_dimension(kind).is_some_and(|dimension| dimension.is_dimensionless() || allow_binary64)
            || Self::scene_numeric_kind(NumericKind::from_type(kind), allow_binary64)
    }

    /// A coordinate written inside the scene call is read as 셈수 right there,
    /// so an exact name and a literal can share one pair. A name keeps its kind.
    /// The scene projects each member by itself, so the members of a written
    /// pair may hold different kinds.
    fn scene_literals(&mut self, root: &Expr) -> Result<(), String> {
        let mut pending = vec![root];
        while let Some(expr) = pending.pop() {
            if self.literal_trees.contains(&expr.id) {
                if let Some(Shape::Numeric(variable)) = self.shapes.get(&expr.id).cloned() {
                    if self.graph.explicit_kind(variable).is_none() { self.graph.require(variable, NumericKind::Approximate, expr.id)?; }
                }
            } else if let ExprKind::CollectionConstructor { elements } = &expr.kind {
                if elements.iter().all(|element| self.scene_member(element.id)) { self.scene_pairs.insert(expr.id); }
                pending.extend(elements);
            }
            // The scene reads an exact kind as it is, and its literal neighbours with it.
            else if self.shapes.get(&expr.id).is_some_and(|shape| matches!(self.shape_kind(shape), Some(NumericKind::Exact | NumericKind::Rational))) {}
            else if let Some(actual @ Shape::Numeric(_)) = self.shapes.get(&expr.id).cloned() {
                let expected = self.declared(&NumericKind::Approximate.type_ref(), expr.id)?;
                if self.separate_use(&expected, &actual, expr.id) { self.scene_reads.insert(expr.id); }
            }
        }
        Ok(())
    }

    fn scene_member(&self, site: NodeId) -> bool {
        match self.shapes.get(&site) {
            Some(Shape::Numeric(_) | Shape::BagElement(_) | Shape::BagOperation(_) | Shape::SelectionCandidates(_) | Shape::DeferredSelection { .. } | Shape::Unknown(_)) => true,
            Some(Shape::Declared(kind)) => Self::scene_kind(kind, true),
            _ => false,
        }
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
                else {Err(self.failure(site,"장면은 큰바른수와 곱수를 저절로 바꾸지 않습니다. 바른수·나눔수·정확수·셈수로 적으세요"))}
            },
            Shape::Numeric(variable)
                if allow_binary64 && self.graph.explicit_kind(*variable) == Some(NumericKind::Binary64) => Ok(()),
            // The coordinate is projected where the scene is built. The value
            // that supplied it keeps its own kind.
            Shape::Numeric(variable)=>{self.scene_uses.push((*variable,site));Ok(())},
            Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_) if allow_binary64 => Ok(()),
            Shape::Declared(kind) if Self::scene_kind(kind,allow_binary64)=>Ok(()),
            Shape::Unknown(_) if matches!(self.supplied(shape),Some((SupplyRole::Element,_)))=>{
                let value=self.supplied_operand(shape.clone());
                self.scene_proofs.push((site,value,false,allow_binary64));Ok(())
            },
            _=>Err(self.failure(site,"장면의 수 자리에는 단위 없는 바른수·나눔수·정확수·셈수를 넣으세요")),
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
            let error=error.strip_prefix("E_TYPE_MISMATCH: ").unwrap_or(&error);
            let text=self.failure(index.id,&format!("선택 위치의 씨는 바른수여야 합니다: {error}")).replacen("E_TYPE_MISMATCH",code,1);
            // A text position is read by a learner; the site that `failure`
            // appends in its debug form is not part of that advice.
            if code=="E_TYPE_MISMATCH" {
                return self.located_source_failure(index.id, "E_TYPE_MISMATCH", text);
            }
            if code!="E_SELECTION_TEXT_INDEX" { return text; }
            let site=format!(" ({}:",self.program.origin.file_path);
            match text.rfind(&site) { Some(at)=>text[..at].to_string(), None=>text }
        })
    }

    // A quantity's result type needs the exponent before execution. Only fold
    // side-effect-free integer literals and checked arithmetic on those literals.
    fn unit_power_exponent(expr: &Expr, depth: u8) -> Option<i64> {
        if let Some(value) = Self::literal_selection_position(expr) {
            let literal = expr.source_negated_operand().unwrap_or(expr);
            if literal.numeric_literal_source.as_ref()?.raw().contains('.') { return None; }
            return Some(value);
        }
        let depth = depth.checked_sub(1)?;
        let ExprKind::Infix { left, op, right } = &expr.kind else { return None; };
        let a = Self::unit_power_exponent(left, depth)?;
        let b = Self::unit_power_exponent(right, depth)?;
        match op.as_str() {
            "+" => a.checked_add(b),
            "-" => a.checked_sub(b),
            "*" => a.checked_mul(b),
            _ => None,
        }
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
                        return Err(self.charim_range_failure(site, items.len()));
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

    fn charim_range_failure(&self, site: NodeId, len: usize) -> String {
        self.located_source_failure(
            site, "E_SELECTION_RANGE_BOUNDS", crate::ddn_runtime::selection_range_bounds_message(len),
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

    // A tuple is a scale operand only after all of its position owners agree.
    fn vector_scale(&mut self, left: &Shape, right: &Shape, site: NodeId) -> Result<Shape, String> {
        let (items, scalar) = match (left, right) {
            (Shape::Tuple(_), Shape::Tuple(_)) => return Err(self.failure(site,
                "벡터끼리는 *로 곱할 수 없습니다. 내적은 선형.내적2처럼 이름으로 부르세요")),
            (Shape::Tuple(items), scalar) | (scalar, Shape::Tuple(items)) => (items, scalar),
            _ => unreachable!("tuple operand"),
        };
        if !matches!(items.len(), 2 | 3) {
            return Err(self.failure(site, "벡터의 배율은 두 칸이나 세 칸의 위치형에만 씁니다"));
        }
        let number = |shape: &Shape| self.finish_shape(shape).as_ref().and_then(NumericKind::from_type);
        let component = number(&items[0]).ok_or_else(|| self.failure(site,
            "벡터의 각 칸은 단위 없는 수여야 합니다. 단위가 있는 값은 단위를 지키는 계산을 따로 쓰세요"))?;
        for item in items.iter().skip(1) {
            match number(item) {
                Some(kind) if kind == component => {}
                Some(_) => return Err(self.failure(site, "벡터의 각 칸은 같은 수의 씨로 맞추세요")),
                None => return Err(self.failure(site, "벡터의 각 칸은 단위 없는 수여야 합니다")),
            }
        }
        let scalar_kind = number(scalar).ok_or_else(|| self.failure(site,
            "배율은 단위 없는 수여야 합니다. 빠르기와 시간을 곱할 때는 각 칸의 단위를 따로 계산하세요"))?;
        if scalar_kind != component && scalar_kind != NumericKind::Integer {
            return Err(self.failure(site, "배율은 바른수 또는 벡터의 각 칸과 같은 씨의 수로 적으세요"));
        }
        let result = if component == NumericKind::Exact {
            component.type_ref()
        } else {
            numeric_signature_result(component, scalar_kind, "*")
                .ok_or_else(|| self.failure(site, "이 수의 씨에는 벡터 배율을 쓸 수 없습니다"))?
        };
        for item in items.iter().chain(std::iter::once(scalar)) {
            if let Shape::Numeric(variable) = item {
                self.graph.require(*variable, self.graph.resolved(*variable), site)?;
            }
        }
        self.declared(&TypeRef::Tuple(vec![result; items.len()]), site)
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

    /// Whether a value without a declared kind is already known to be a fraction.
    fn holds_fraction(&self, variable: Variable) -> bool {
        let allowed = self.graph.components[self.graph.root(variable)].allowed;
        self.graph.explicit_kind(variable).is_none()
            && allowed & NumericKind::Integer.bit() == 0 && allowed & NumericKind::Rational.bit() != 0
    }

    fn reads_range_element(&self, variable: Variable) -> bool {
        self.range_reads.iter().any(|read| self.graph.root(*read) == self.graph.root(variable))
    }

    /// The operands that unsettled arithmetic starts from. A literal offers none.
    fn operation_elements(&self, index: usize) -> Vec<Shape> {
        let (mut found, mut seen, mut pending) = (Vec::new(), BTreeSet::new(), vec![index]);
        while let Some(index) = pending.pop() {
            if !seen.insert(index) { continue; }
            let operation = &self.bags.operations[index];
            for (side, literal) in [&operation.left, &operation.right].into_iter().zip(operation.literals) {
                match side {
                    _ if literal => {}
                    Shape::BagOperation(inner) => pending.push(*inner),
                    side => found.push(side.clone()),
                }
            }
        }
        found
    }

    /// The number held by every item that an element can come from.
    fn element_sources(&self, element: &Shape) -> Option<Vec<Variable>> {
        let items = match element {
            Shape::DeferredSelection { target, index } => self.source_selections(target, *index, &mut BTreeSet::new())?,
            Shape::BagElement(owner) => self.source_selections(&Shape::CollectionFlow(*owner), None, &mut BTreeSet::new())?,
            Shape::SelectionCandidates(items) => items.to_vec(),
            Shape::Numeric(_) => vec![element.clone()],
            _ => return None,
        };
        if items.is_empty() { return None; }
        items.iter().map(|item| match item { Shape::Numeric(variable) => Some(*variable), _ => None }).collect()
    }

    /// Whether every source of a selected value is one range element.
    fn selects_range_element(&self, shape: &Shape) -> bool {
        let values = match shape {
            Shape::DeferredSelection { target, index } => self.source_selections(target, *index, &mut BTreeSet::new()),
            Shape::SelectionCandidates(items) => Some(items.to_vec()),
            _ => None,
        };
        values.is_some_and(|values| matches!(values.first(), Some(Shape::Numeric(first)) if self.range_elements.contains(&first.0)
            && values.iter().all(|value| matches!(value, Shape::Numeric(other) if other.0 == first.0))))
    }

    /// A use that only needs an approximate value reads one at that place.
    /// Joining it with the name would turn every earlier exact step of the
    /// name into an approximate one. Issued kinds keep their own rules, and a
    /// literal written at the use still takes the expected kind.
    fn separate_use(&mut self, expected: &Shape, actual: &Shape, value_site: NodeId) -> bool {
        let (Shape::Numeric(to), Shape::Numeric(from)) = (expected, actual) else { return false; };
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 || self.literal_trees.contains(&value_site)
            || self.graph.root(*to) == self.graph.root(*from) { return false; }
        let separate = match (self.graph.explicit_kind(*to), self.graph.explicit_kind(*from)) {
            // 정확수 receives 바른수 and 나눔수; a use that declares 수 reads one there.
            (Some(NumericKind::Exact), None | Some(NumericKind::Integer | NumericKind::Rational)) => true,
            (Some(NumericKind::Approximate), Some(NumericKind::Exact)) => true,
            (Some(NumericKind::Approximate), None) => true,
            // A name that holds a fraction keeps it; the integer is widened.
            (None, Some(NumericKind::Integer)) => {
                self.holds_fraction(*to)
            }
            // A range element is an integer until another use asks for 수.
            (Some(NumericKind::Rational), None) => self.reads_range_element(*from),
            (None, None) => (self.element_values.contains(&from.0) || self.reads_range_element(*from)) && self.holds_fraction(*to)
                && self.graph.components[self.graph.root(*from)].allowed & NumericKind::Integer.bit() != 0,
            _ => false,
        };
        if separate { self.scalar_uses.push((*to, *from, value_site)); }
        separate
    }

    /// A comparison reads both sides as they are. It never decides the kind of
    /// a name. Only a literal written beside the operator adapts to the other.
    fn separate_comparison(&mut self, left: &Shape, right: &Shape, sites: [NodeId; 2], fractions: [bool; 2], site: NodeId) -> bool {
        let (Shape::Numeric(a), Shape::Numeric(b)) = (left, right) else { return false; };
        let literals = sites.map(|site| self.literal_trees.contains(&site));
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 || literals == [true; 2] { return false; }
        let kinds = [*a, *b].map(|variable| self.graph.explicit_kind(variable));
        // A binary64 comparison must never issue a literal or a name as binary64.
        // Keep its operands independent until their source kinds are settled.
        // A comparison keeps the two exact producers independent. The use
        // plan already widens an integer read next to a rational.
        let mixed_exact = matches!(kinds,
            [Some(NumericKind::Integer), Some(NumericKind::Rational | NumericKind::Exact)]
            | [Some(NumericKind::Rational | NumericKind::Exact), Some(NumericKind::Integer)]
            | [Some(NumericKind::Rational), Some(NumericKind::Exact)]
            | [Some(NumericKind::Exact), Some(NumericKind::Rational)]);
        if !mixed_exact && !kinds.contains(&Some(NumericKind::Binary64))
            && (kinds.iter().all(Option::is_some) || kinds.iter().flatten().any(|kind| !Self::plain_kind(*kind))) {
            return false;
        }
        self.scalar_comparisons.push(ScalarComparison { values: [*a, *b], sites, literals, fractions, site });
        true
    }

    fn plain_kind(kind: NumericKind) -> bool {
        matches!(kind, NumericKind::Integer | NumericKind::Rational | NumericKind::Approximate | NumericKind::Exact)
    }

    fn settle_compared_literals(&mut self) -> Result<(), String> {
        if !self.scalar_comparisons.iter().any(|row| row.literals.contains(&true)) { return Ok(()); }
        let mut settled = self.graph.clone(); settled.finish()?;
        for row in self.scalar_comparisons.clone() {
            for index in 0..2 {
                if row.literals[index] {
                    let other = settled.resolved(row.values[1 - index]);
                    if other == NumericKind::Binary64 { continue; }
                    let kind = other.for_literal(row.fractions[index]);
                    self.graph.require(row.values[index], kind, row.sites[index])?;
                }
            }
        }
        Ok(())
    }

    fn write_place(&self, value: &Expr, callable: Option<&SeedDef>) -> WritePlace {
        let body = match (callable, self.every_madi) {
            (Some(seed), _) => WriteBody::Callable(seed.id),
            (None, Some(hook)) => WriteBody::EveryMadi(hook),
            (None, None) => WriteBody::Root,
        };
        WritePlace { body, start: value.span.start }
    }

    /// Whether a value is approximate by itself, before a name joins it.
    fn offers_approximate(&self, shape: &Shape) -> bool {
        match shape {
            Shape::Numeric(variable) => self.shape_kind(shape).map_or_else(
                || self.graph.computed_from_approximate(&[*variable], &self.graph.operands_by_result()), NumericKind::is_approximate),
            Shape::Collection(items) | Shape::Tuple(items) => items.iter().any(|item| self.offers_approximate(item)),
            _ => false,
        }
    }

    /// The values that a constructor stores, or the value itself.
    fn stored_shapes(&self, value: &Expr, actual: &Shape) -> Vec<Shape> {
        let (mut shapes, mut pending) = (Vec::new(), vec![(value, actual.clone())]);
        while let Some((expression, shape)) = pending.pop() {
            let Some(elements) = constructed_values(expression) else { shapes.push(shape); continue; };
            pending.extend(elements.into_iter().map(|element| (element, self.shapes.get(&element.id).cloned().unwrap_or(Shape::Unknown(element.id)))));
        }
        shapes
    }

    /// Whether a stored value whose kind is settled later asks for 셈수.
    fn later_shape_approximate(&self, shape: &Shape, followed: &BTreeSet<usize>, operands: &BTreeMap<usize, Vec<usize>>) -> bool {
        let elements = match shape {
            Shape::Numeric(_) | Shape::Collection(_) | Shape::Tuple(_) => return false,
            Shape::Declared(kind) => {
                let mut pending = vec![kind];
                while let Some(kind) = pending.pop() {
                    if NumericKind::from_type(kind).is_some_and(NumericKind::is_approximate) { return true; }
                    if let TypeRef::Applied { args, .. } = kind { pending.extend(args); }
                }
                return false;
            }
            Shape::BagOperation(index) => self.operation_elements(*index),
            Shape::CollectionFlow(_) => vec![Shape::DeferredSelection { target: Arc::new(shape.clone()), index: None }],
            shape => vec![shape.clone()],
        };
        elements.iter().any(|element| self.element_sources(element).is_none_or(|sources| self.asked_approximate(&sources, followed, operands)))
    }

    /// Every way to store a value under a name passes here before the join.
    fn note_named_write(&mut self, name: &str, value: &Expr, actual: &Shape, held: Option<&(BindingOwner, Shape)>, inside: bool, at: WritePlace) {
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return; }
        // A mixed expression with an already approximate operand is not
        // a literal tree. Keep the operand-specific advice for that case.
        if !inside && held.is_none() && self.literal_trees.contains(&value.id) {
            let mut pending = vec![value];
            while let Some(expr) = pending.pop() {
                if expr.numeric_literal_source.is_some() {
                    self.literal_initializers.insert(expr.id, name.to_owned());
                } else if let ExprKind::Infix { left, right, .. } = &expr.kind {
                    pending.extend([left.as_ref(), right.as_ref()]);
                }
            }
        }
        let known = self.named_writes.get(name).and_then(|writes| writes.get(&value.id))
            .is_some_and(|write| !write.shapes.iter().any(|shape| matches!(shape, Shape::Unknown(_))));
        if !known {
            let (reads, shapes) = (read_names(value), self.stored_shapes(value, actual));
            let approximate = reads.is_none() || self.offers_approximate(actual) || shapes.iter().any(|shape| self.offers_approximate(shape));
            let write = NamedWrite { at, shapes, approximate, reads: reads.unwrap_or_default() };
            self.named_writes.entry(name.to_owned()).or_default().insert(value.id, write);
        }
        let noted = held.is_none_or(|(owner, _)| self.noted_owners.contains(owner));
        self.note_stored_quotient(value, actual, held.map(|(_, shape)| shape), noted.then_some(name), inside, at);
        let mut pending = vec![value];
        while let Some(expression) = pending.pop() {
            let Some(elements) = constructed_values(expression) else { continue; };
            for element in elements {
                if let Some(shape) = self.shapes.get(&element.id).cloned() {
                    let at = WritePlace { start: element.span.start, ..at };
                    self.note_stored_quotient(element, &shape, None, noted.then_some(name), true, at);
                }
                pending.push(element);
            }
        }
    }

    /// Remember an exact quotient that is stored in a name. A later write that
    /// needs 셈수 must not turn the stored fraction into an approximation.
    fn note_stored_quotient(&mut self, value: &Expr, actual: &Shape, held: Option<&Shape>, name: Option<&str>, inside: bool, at: WritePlace) {
        if self.shape_kind(actual).is_some_and(NumericKind::is_approximate) {
            // A body read again meets the kind that its own later write left.
            for row in self.stored_quotients.iter_mut().filter(|row| row.site == value.id) { row.held_approximate = true; }
            return;
        }
        // A statement read again, now with its loops known, replaces its first reading.
        self.stored_quotients.retain(|row| row.site != value.id);
        // Arithmetic on an element of a collection settles as an operation.
        if !matches!(actual, Shape::Numeric(_) | Shape::BagOperation(_)) || self.shape_kind(actual).is_some()
            || self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return; }
        let (mut quotient, mut sources, mut elements, mut own, mut pending) = (false, Vec::new(), Vec::new(), Vec::new(), vec![value]);
        while let Some(expression) = pending.pop() {
            if let Some(operand) = expression.source_negated_operand() { pending.push(operand); continue; }
            match &expression.kind {
                ExprKind::Infix { left, op, right } if matches!(op.as_str(), "+" | "-" | "*" | "/") => {
                    if op == "/" { quotient |= !literal_arithmetic_tree(expression) || literal_tree_is_fraction(expression); }
                    pending.extend([left.as_ref(), right.as_ref()]);
                }
                // A literal has no kind of its own to offer.
                _ if self.literal_trees.contains(&expression.id) => {}
                _ => match self.shapes.get(&expression.id) {
                    Some(shape @ (Shape::Numeric(_) | Shape::DeferredSelection { .. } | Shape::SelectionCandidates(_) | Shape::BagElement(_)))
                        if name.is_some() && place_name(expression) == name => own.push(shape.clone()),
                    Some(Shape::Numeric(source)) => sources.push(*source),
                    // The items behind an element are complete only at the end.
                    Some(element @ (Shape::DeferredSelection { .. } | Shape::SelectionCandidates(_) | Shape::BagElement(_))) => elements.push(element.clone()),
                    // A name that holds unsettled arithmetic brings what it was computed from.
                    Some(Shape::BagOperation(index)) => elements.extend(self.operation_elements(*index)),
                    // Another kind of source keeps its own rules.
                    _ => return,
                },
            }
        }
        if !quotient { return; }
        // A name that already holds 셈수 takes the fraction as 셈수.
        let (mut unsettled, mut held_approximate) = (Vec::new(), false);
        if let Some(Shape::Numeric(held)) = held {
            let operands = self.graph.operands_by_result();
            held_approximate = self.graph.computed_from_approximate(&[*held], &operands);
            let holding = self.graph.computed_from(&[*held], &operands);
            unsettled = (0..self.consumed_conditionals.len())
                .filter(|index| holding.contains(&self.graph.root(self.consumed_conditionals[*index].2))).collect();
        }
        self.stored_quotients.push(StoredQuotient { result: actual.clone(), site: value.id, sources, elements, unsettled,
            held_approximate, own, name: name.map(str::to_owned), inside, at });
    }

    /// Whether no write that can run before this one offers 셈수 to the name.
    /// Then only a later write, or a reader of the name, asks for it.
    fn approximate_only_later(&self, row: &StoredQuotient, followed: &BTreeSet<usize>, operands: &BTreeMap<usize, Vec<usize>>) -> bool {
        let Some((name, writes)) = row.name.as_ref().and_then(|name| Some((name, self.named_writes.get(name)?))) else { return false; };
        !writes.values().any(|write| write.at.precedes(row.at)
            && self.write_offers_approximate(write, &mut BTreeSet::from([name.as_str()]), followed, operands))
    }

    /// A write offers 셈수 by itself or through a name that it reads.
    fn write_offers_approximate<'b>(&'b self, write: &'b NamedWrite, seen: &mut BTreeSet<&'b str>, followed: &BTreeSet<usize>, operands: &BTreeMap<usize, Vec<usize>>) -> bool {
        let mut pending = vec![write];
        while let Some(write) = pending.pop() {
            if write.approximate { return true; }
            if write.shapes.iter().any(|shape| self.later_shape_approximate(shape, followed, operands)) { return true; }
            for name in &write.reads {
                if seen.insert(name) { pending.extend(self.named_writes.get(name).into_iter().flat_map(BTreeMap::values)); }
            }
        }
        false
    }

    /// Whether a source asked for 셈수, rather than only following its reader.
    fn asked_approximate(&self, sources: &[Variable], followed: &BTreeSet<usize>, operands: &BTreeMap<usize, Vec<usize>>) -> bool {
        self.graph.computed_from(sources, operands).into_iter().any(|root| !followed.contains(&root)
            && self.graph.components[root].required.is_some_and(|(kind, _)| kind.is_approximate()))
    }

    /// An integer that a split name takes is saved as 나눔수 and read back as
    /// the integer it was. The reader checks the value again when it runs.
    fn split_conversions(&self, conversions: &mut BTreeMap<NodeId, NumericKind>) -> Result<BTreeSet<BindingOwner>, String> {
        let mut kinds = BTreeMap::<&str, u8>::new();
        for write in &self.split_writes {
            *kinds.entry(write.name.as_str()).or_default() |= self.graph.resolved(write.variable).bit();
        }
        let mixed = NumericKind::Integer.bit() | NumericKind::Rational.bit();
        if !self.split_slots.iter().all(|name| kinds.get(name.as_str()) == Some(&mixed)) {
            return Err("E_TYPE_MISMATCH: 갈래마다 다른 수를 담는 이름이 아닙니다".into());
        }
        let mut read = BTreeMap::new();
        for (site, variable) in &self.split_reads {
            let kind = self.graph.resolved(*variable);
            if read.insert(*site, kind).is_some_and(|other| other != kind) {
                return Err(self.failure(*site, "갈래마다 다른 수를 담는 이름의 씨를 정할 수 없습니다"));
            }
        }
        for (site, kind) in read {
            if kind == NumericKind::Integer { conversions.entry(site).or_insert(kind); }
        }
        let mut owners = BTreeSet::new();
        for write in self.split_writes.iter().filter(|write| self.graph.resolved(write.variable) == NumericKind::Integer) {
            conversions.insert(write.value, NumericKind::Rational);
            owners.insert(write.owner);
        }
        Ok(owners)
    }

    /// The kind each separate use reads. A value whose source declared or issued
    /// 나눔수 is never narrowed; an undeclared one is read as 셈수 there only.
    fn use_conversions(&self) -> Result<BTreeMap<NodeId, NumericKind>, String> {
        use NumericKind::{Approximate as A, Exact as E, Integer as I, Rational as R};
        let mut conversions = BTreeMap::new();
        for (to, from, site) in &self.scalar_uses {
            let (to, kind) = (self.graph.resolved(*to), self.graph.resolved(*from));
            match (to, kind) {
                _ if to == kind => {}
                // A value issued as 나눔수 after this use was read keeps the
                // refusal that it has when the kind is known in advance.
                (A, R) if self.trigonometric_reads.contains_key(site) =>
                    return Err(self.fraction_in_trigonometry(&self.trigonometric_reads[site], *site)),
                (A, R) if self.graph.explicit_kind(*from) == Some(R) && !self.scene_reads.contains(site) =>
                    return Err(NumericConstraints::conflict((A, *site), (R, *site))),
                (A, I | R | E) | (R, I) | (E, I | R) => { conversions.insert(*site, to); }
                _ => return Err(NumericConstraints::conflict((to, *site), (kind, *site))),
            }
        }
        let mut operands = None;
        let followed = self.followed_items.iter().map(|item| self.graph.root(Variable(*item))).collect::<BTreeSet<_>>();
        for row in &self.stored_quotients {
            let StoredQuotient { result, site, sources, elements, unsettled, held_approximate, own, inside, .. } = row;
            let Some(kind) = self.finish_shape(result).as_ref().and_then(NumericKind::from_type) else { continue; };
            if !kind.is_approximate() { continue; }
            let operands = operands.get_or_insert_with(|| self.graph.operands_by_result());
            let mut sources = sources.clone();
            let mut elements = elements.clone();
            if !self.approximate_only_later(row, &followed, operands) {
                if *inside || *held_approximate || unsettled.iter().any(|index| !followed.contains(&self.graph.root(self.consumed_conditionals[*index].2))
                    && self.finish_shape(&self.consumed_conditionals[*index].1).as_ref().and_then(NumericKind::from_type).is_some_and(NumericKind::is_approximate)) { continue; }
                elements.extend(own.iter().cloned());
            }
            // An element that is not one plain number keeps its own rules.
            if !elements.iter().all(|element| self.element_sources(element).map(|found| sources.extend(found)).is_some()) { continue; }
            if !self.asked_approximate(&sources, &followed, operands) {
                let variable = match result {
                    Shape::Numeric(variable) => Some(*variable),
                    Shape::BagOperation(index) => self.bags.static_numeric.get(&StaticNumericProjection::Operation(*index)).copied(),
                    _ => None,
                };
                let required = variable.and_then(|variable| self.graph.components[self.graph.root(variable)].required);
                return Err(NumericConstraints::conflict((kind, required.map_or(*site, |(_, site)| site)), (R, *site)));
            }
        }
        for row in &self.scalar_comparisons {
            let kinds = row.values.map(|variable| self.graph.resolved(variable));
            let explicit = row.values.map(|variable| self.graph.explicit_kind(variable).is_some());
            let (index, kind) = match kinds {
                [a, b] if a == b => continue,
                [a, b] if a == NumericKind::Binary64 || b == NumericKind::Binary64 => {
                    let other = usize::from(a == NumericKind::Binary64);
                    let kind = kinds[other];
                    let name = match kind {
                        I => "바른수",
                        R => "나눔수",
                        E => "정확수",
                        A => "옛 셈수",
                        _ => "다른 수",
                    };
                    let message = format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: 셈수와 {name}{particle} 자동 변환 없이 바로 비교할 수 없습니다. 두 값의 씨를 맞추세요. 예: (크기 < (1 셈수로)) 보여주기.",
                        particle = ddonirang_lang::name_particle(&name, "는"));
                    return Err(self.located_source_failure(row.sites[other], "E_NUMERIC_COMPARISON_TYPE_MISMATCH", message));
                }
                // Exact kinds compare as they are.
                [E, I | R] | [I | R, E] => continue,
                [I, R] => (0, R), [R, I] => (1, R),
                [I | R, A] if !explicit[0] => (0, A),
                [A, I | R] if !explicit[1] => (1, A),
                [a, b] => return Err(format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: 비교의 왼쪽은 {:?}, 오른쪽은 {:?}입니다. 서로 다른 수 종류는 자동 변환하지 않습니다. {}",
                    a.type_ref(), b.type_ref(), NumericConstraints::conflict((a, row.sites[0]), (b, row.sites[1])))),
            };
            conversions.insert(row.sites[index], kind);
        }
        for (variable, site) in &self.scene_uses {
            if !matches!(self.graph.resolved(*variable), I | A | R | E | NumericKind::Binary64) {
                return Err(self.failure(*site, "장면은 큰바른수와 곱수를 저절로 바꾸지 않습니다. 바른수·나눔수·정확수·셈수로 적으세요"));
            }
        }
        Ok(conversions)
    }

    fn value_use(
        &mut self, expected: &Shape, actual: &Shape, site: NodeId, value_site: NodeId,
    ) -> Result<Shape, String> {
        // RD-083 is one direction at a scalar use. Keep the producer's
        // independently issued kind out of the destination's equality group.
        if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            if let (Shape::Numeric(to), Shape::Numeric(from)) = (expected, actual) {
                // 수체계 v25.169.0, RD-083: a quotient stays 나눔수 even when it comes
                // out whole. Say how to store it instead of the bare conflict.
                if self.graph.explicit_kind(*to) == Some(NumericKind::Integer) && self.holds_fraction(*from) {
                    return Err(self.located_type_failure(value_site, QUOTIENT_INTO_INTEGER));
                }
                match (self.graph.explicit_kind(*to), self.graph.explicit_kind(*from)) {
                    (Some(NumericKind::Rational), Some(NumericKind::Integer))
                        if self.issued_numeric_variables.contains(&from.0) =>
                    {
                        self.integer_widenings.insert(value_site);
                        return Ok(expected.clone());
                    }
                    (Some(NumericKind::Integer | NumericKind::Rational), Some(NumericKind::Exact)) =>
                        return Err(self.failure(value_site, "정확수를 바른수나 나눔수로 쓰려면 명시적으로 변환해야 합니다")),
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
        // A value read out of a collection keeps the collection's kind. Joining
        // it with a name that holds a fraction would ask both for one kind.
        let read;
        let actual = match (expected, actual) {
            (Shape::Numeric(to), Shape::SelectionCandidates(_) | Shape::DeferredSelection {..} | Shape::BagElement(_) | Shape::BagOperation(_) | Shape::ConditionalScalar {..})
                if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && (self.holds_fraction(*to) || self.graph.explicit_kind(*to) == Some(NumericKind::Exact)
                        || self.graph.explicit_kind(*to) == Some(NumericKind::Rational) && self.selects_range_element(actual)
                        || self.graph.explicit_kind(*to) == Some(NumericKind::Approximate) && self.reads_supplied_root(actual)) =>
            {
                read = self.consume_conditional(actual.clone(), value_site)?;
                &read
            }
            _ => actual,
        };
        if self.separate_use(expected, actual, value_site) { return Ok(expected.clone()); }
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
        if let Some(value) = &item.value {
            if matches!(&value.kind, ExprKind::Eval { .. } | ExprKind::Choice { .. }) { self.require_result(scope_id, scope, value)?; }
        }
        let actual=item.value.as_ref().map(|value|self.expression(scope_id,scope,value)).transpose()?;
        let source_collection=matches!(&item.type_ref,TypeRef::Named(name) if name=="차림")
            && actual.as_ref().is_some_and(source_collection_owner);
        let written=actual.clone();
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
        if let (Some(value),Some(written))=(&item.value,written) {
            let stored=if matches!(item.type_ref,TypeRef::Infer) {written} else {shape.clone()};
            let at=self.write_place(value,None);
            self.note_named_write(&item.name,value,&stored,None,false,at);self.noted_owners.insert(owner);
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

    fn source_position_label(&self, site: NodeId) -> String {
        let span = self.source_sites.get(&site).or_else(|| self.program.origin.node_spans.get(&site));
        span.and_then(|s| self.program.origin.source.get(..s.start))
            .map(|prefix| format!(" ({}:{})", prefix.bytes().filter(|b| *b == b'\n').count()+1,
                prefix.rsplit('\n').next().unwrap_or_default().chars().count()+1))
            .unwrap_or_default()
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
    // The kind of a 수식 answer is settled when it runs. Say how to give it
    // a kind where it meets a number whose kind is already written.
    fn formula_answer_hint(&self, operands: &[&Shape]) -> Option<&'static str> {
        if operands.iter().any(|operand| matches!(operand, Shape::Unknown(node)
            if self.degree_formula_sites.contains(node))) {
            return Some("도 단위의 삼각함수 값은 식으로 남을 수 있습니다. 어림값이 필요하면 각도를 라디안으로 바꾼 뒤 셈수로를 붙여 계산하세요. 예: ((22.5 * 3.141592653589793 / 180) 셈수로) 사인.");
        }
        operands.iter().any(|operand| matches!(operand, Shape::Unknown(node) if self.formula_sources.iter().any(|formula| formula.site == *node)))
            .then_some("수식의 답은 돌릴 때 씨가 정해져서, 씨가 정해진 수에 바로 담거나 함께 셈할 수 없습니다. 답에 `나눔수로`를 붙여 씨를 정하세요. 예: `답 <- ((x=번) 수식{x/3}) 나눔수로.`")
    }

    fn unresolved_operand_failure(&self, operands: &[&Shape]) -> Option<String> {
        use ddonirang_lang::name_resolution::{BindingState, Issue};
        let facts = self.program.origin.name_resolution()?;
        let name = operands.iter().filter_map(|operand| {
            let Shape::Unknown(node) = operand else { return None; };
            let failed = facts.uses().iter().find(|usage| usage.node() == *node
                && matches!(usage.state(),BindingState::Unresolved(Issue::UnknownName)))?;
            // An earlier read of the same undeclared spelling may not have
            // needed a numeric type yet. Keep the first unresolved use.
            facts.uses().iter().filter(|usage| usage.spelling() == failed.spelling()
                && matches!(usage.state(),BindingState::Unresolved(Issue::UnknownName)))
                .min_by_key(|usage| usage.name_span().start)
        }).min_by_key(|usage| usage.name_span().start)
            .map(|usage| (usage.spelling().to_owned(), usage.name_span()));
        let callable = operands.iter().filter_map(|operand| match operand {
            Shape::Unknown(node) => self.unmade_callable(*node), _ => None,
        }).min_by_key(|(_, span)| span.start);
        let (spelling, span) = name.into_iter().chain(callable).min_by_key(|(_, span)| span.start)?;
        let message = format!("E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: {spelling}");
        let failure = format!("{message} (원문 {}..{})",span.start,span.end);
        if let Some(failures) = self.function_failures {
            failures.borrow_mut().insert(failure.clone(),crate::preprocess::ExecutionDiagnostic {
                code:"E_CHECK_UNKNOWN_NAME",message,source_path:self.program.origin.file_path.clone(),
                span:Some((span.start,span.end)),phase:"source_type_check",cause:None,
                offending_field:Some(spelling),expected:None,actual:None,
            });
        }
        Some(failure)
    }

    /// A call whose callable nobody made: not the source, a package, or the
    /// standard registry. Anything less certain keeps the ordinary refusal.
    fn unmade_callable(&self, node: NodeId) -> Option<(String, ddonirang_lang::Span)> {
        let origin = &self.program.origin;
        let func = self.unmade_calls.get(&node)?;
        if func.contains('.') || origin.authored_call_candidates.contains_key(&node)
            || origin.registered_call_candidates.contains_key(&node)
            || origin.name_resolution()?.definitions().iter().any(|made| made.name() == func.as_str())
            || self.program.items.iter().any(|TopLevelItem::SeedDef(seed)|
                seed.callable_surface_names().iter().any(|name| name == func))
        { return None; }
        let span = self.source_sites.get(&node).or_else(|| origin.node_spans.get(&node)).copied()?;
        // `(ㄱ) 없는셈` is written with the callable last.
        let start = origin.source.get(span.start..span.end).filter(|text| text.ends_with(func.as_str()))
            .map_or(span.start, |_| span.end - func.len());
        // An input that nobody made either is written first, so it is named first.
        origin.name_resolution()?.uses().iter().filter(|usage| matches!(usage.state(),
                ddonirang_lang::name_resolution::BindingState::Unresolved(ddonirang_lang::name_resolution::Issue::UnknownName))
                && usage.name_span().start >= span.start && usage.name_span().end <= start)
            .min_by_key(|usage| usage.name_span().start)
            .map(|usage| (usage.spelling().to_owned(), usage.name_span()))
            .or_else(|| Some((func.clone(), ddonirang_lang::Span::new(start, span.end))))
    }

    /// The refusal the other approximate callables give, with the written value.
    fn fraction_in_trigonometry(&self, name: &str, site: NodeId) -> String {
        let span = self.source_sites.get(&site).or_else(|| self.program.origin.node_spans.get(&site)).copied();
        let written = span.and_then(|span| self.program.origin.source.get(span.start..span.end)).map(str::trim)
            .filter(|text| !text.is_empty() && text.chars().count() <= 40 && !text.contains('\n')).unwrap_or("값");
        // The span of an expression leaves out the parentheses at its two ends.
        let (lowest, last) = written.chars().fold((0i32, 0i32), |(lowest, depth), ch| {
            let depth = depth + match ch { '(' => 1, ')' => -1, _ => 0 };
            (lowest.min(depth), depth)
        });
        let written = format!("{}{written}{}", "(".repeat(-lowest as usize), ")".repeat((last - lowest) as usize));
        let closes_at_end = written.char_indices().scan(0i32, |depth, (at, ch)| {
            *depth += match ch { '(' => 1, ')' => -1, _ => 0 };
            Some((at, *depth))
        }).find(|(_, depth)| *depth == 0).is_some_and(|(at, _)| at + 1 == written.len());
        let value = if written.chars().all(|ch| ch.is_alphanumeric() || ch == '_') || (written.starts_with('(') && closes_at_end) {
            written.clone()
        } else { format!("({written})") };
        format!("E_TYPE_MISMATCH: {name}에는 셈수가 필요합니다. 나눔수는 저절로 바꾸지 않습니다. `(({value} 셈수로) {name})`처럼 쓰고, 답을 담는 이름도 `높이 := (0) 셈수로.`처럼 셈수로 시작하세요.")
    }

    fn is_resultless_movement(&self, scope: &Scope, func: &str) -> bool {
        self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && !scope.contains_key(func)
            && self.callables.get(func).is_some_and(|seeds| !seeds.is_empty() && seeds.iter().all(|seed|
                seed.seed_kind == ddonirang_lang::SeedKind::Umjikssi && seed.result_type.is_none()))
    }

    // Follow only the result of an already projected value block. An earlier
    // movement may have effects, but it cannot supply the block's last value.
    fn resultless_block_tail(&self, value: &Expr) -> Option<(NodeId, String)> {
        enum Tail<'a> { Value(&'a Expr), Body(&'a [Stmt]) }
        let mut pending = vec![Tail::Value(value)];
        while let Some(tail) = pending.pop() {
            match tail {
                Tail::Value(expr) => match &expr.kind {
                    ExprKind::Eval { thunk, mode: ddonirang_lang::ast::ThunkEvalMode::Value } => {
                        if let ExprKind::Thunk(body) = &thunk.kind {
                            pending.push(Tail::Body(&body.stmts));
                        }
                    }
                    ExprKind::Choice { then_value, else_value, .. } => {
                        pending.push(Tail::Value(else_value));
                        pending.push(Tail::Value(then_value));
                    }
                    ExprKind::Call { func, .. } if self.resultless_movements.contains(&expr.id)
                        && !self.disjoint_builtin_calls.contains(&expr.id) => {
                        return Some((expr.id, func.clone()));
                    }
                    _ => {}
                },
                Tail::Body(stmts) => match stmts.last() {
                    Some(Stmt::Expr { expr, .. }) => pending.push(Tail::Value(expr)),
                    Some(Stmt::If { then_body, else_body, .. }) => {
                        if let Some(other) = else_body { pending.push(Tail::Body(&other.stmts)); }
                        pending.push(Tail::Body(&then_body.stmts));
                    }
                    Some(Stmt::Choose { branches, else_body, .. }) => {
                        pending.push(Tail::Body(&else_body.stmts));
                        for branch in branches.iter().rev() { pending.push(Tail::Body(&branch.body.stmts)); }
                    }
                    Some(Stmt::SumMatch { arms, default_body, .. }) => {
                        if let Some(other) = default_body { pending.push(Tail::Body(&other.stmts)); }
                        for arm in arms.iter().rev() { pending.push(Tail::Body(&arm.body.stmts)); }
                    }
                    _ => {}
                },
            }
        }
        None
    }

    /// The movement without a result that would supply `value`. Both sides of a
    /// choice count. A built-in function of the same name is told apart by the
    /// inputs, so the call is resolved first; anything undecided stays refused.
    fn movement_without_result(&mut self, scope_id: NodeId, scope: &mut Scope, value: &Expr) -> Result<Option<(NodeId, String)>, String> {
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Ok(None); }
        match &value.kind {
            ExprKind::Choice { then_value, else_value, .. } => {
                if let Some(found) = self.movement_without_result(scope_id, scope, then_value)? { return Ok(Some(found)); }
                self.movement_without_result(scope_id, scope, else_value)
            }
            ExprKind::Eval { mode: ddonirang_lang::ast::ThunkEvalMode::Value, .. } => {
                // Resolve calls in their real block scopes, including a local
                // function shadowing a movement and a disjoint built-in.
                self.expression(scope_id, scope, value)?;
                Ok(self.resultless_block_tail(value))
            }
            ExprKind::Call { func, .. } if self.is_resultless_movement(scope, func) => {
                self.expression(scope_id, scope, value)?;
                Ok((!self.disjoint_builtin_calls.contains(&value.id)).then(|| {
                    self.source_sites.insert(value.id, value.span);
                    (value.id, func.clone())
                }))
            }
            _ => Ok(None),
        }
    }

    fn require_result(&mut self, scope_id: NodeId, scope: &mut Scope, value: &Expr) -> Result<(), String> {
        let Some((site, func)) = self.movement_without_result(scope_id, scope, value)? else { return Ok(()); };
        Err(self.failure(site, &format!(
            "E_MOVEMENT_NO_RESULT: 움직씨 `{func}`: 답을 내지 않는 일이라 값이 있어야 하는 자리에 쓸 수 없습니다. 부르는 줄을 따로 적고, 바뀐 값은 다음 줄에서 그 이름으로 보세요.")))
    }

    /// Only direct children that must supply a value are named here. A body, a
    /// pipe stage, the subject of `안되면` or a choice may still run a movement;
    /// a choice is looked into only where its own value is needed.
    fn require_child_results(&mut self, scope_id: NodeId, scope: &mut Scope, expression: &Expr) -> Result<(), String> {
        match &expression.kind {
            ExprKind::Call { args, .. } => for arg in args { self.require_result(scope_id, scope, &arg.expr)?; },
            ExprKind::ProductConstruction { fields, .. } => for field in fields { self.require_result(scope_id, scope, &field.expr)?; },
            ExprKind::SumBranchValue { payload, .. } => for field in payload { self.require_result(scope_id, scope, &field.value)?; },
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } =>
                for element in elements { self.require_result(scope_id, scope, element)?; },
            ExprKind::Pack { fields } => for (_, field) in fields { self.require_result(scope_id, scope, field)?; },
            ExprKind::TemplateRender { inject, .. } | ExprKind::FormulaEval { inject, .. } =>
                for (_, value) in inject { self.require_result(scope_id, scope, value)?; },
            ExprKind::Infix { left, right, .. } => {
                self.require_result(scope_id, scope, left)?;
                self.require_result(scope_id, scope, right)?;
            }
            ExprKind::Suffix { value, .. } => self.require_result(scope_id, scope, value)?,
            _ => {}
        }
        Ok(())
    }

    fn failure(&self, site: NodeId, reason: &str) -> String {
        let message = format!("E_TYPE_MISMATCH: 이 식에 어떤 씨의 값을 써야 하는지 정할 수 없습니다: {reason}");
        self.located_source_failure(site, "E_TYPE_MISMATCH", message)
    }

    fn contains_function_shape(&self, root:&Shape)->bool {
        let mut pending=vec![root.clone()];let mut flows=BTreeSet::new();let mut names=BTreeSet::new();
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
                Shape::Unknown(site) if names.insert(*site)=>{
                    if let Some((_,shape))=self.unresolved_names.get(site).and_then(|name|self.callable_globals.get(name)) {pending.push(shape.clone());}
                },
                Shape::Tuple(items)|Shape::Collection(items)|Shape::CollectionSlice(items)|Shape::SelectionCandidates(items)=>pending.extend(items.iter().cloned()),
                Shape::CollectionFlow(owner)|Shape::BagPreview(owner) if flows.insert(owner.0)=>{
                    if let Some(items)=self.source_selections(&shape,None,&mut BTreeSet::new()){pending.extend(items);}
                },_=>{},
            }
        }
        false
    }

    // Prove the selected literal is nonempty, then use the same selection
    // path as brackets. The value is still optional for a possibly empty list.
    fn fixed_element_index(&self, scope_id: NodeId, scope: &Scope, input: &Expr, last: bool) -> Option<usize> {
        let literal = match &input.kind {
            ExprKind::Var(name) => {
                if scope_id != self.program.id || !self.program.items.iter().all(|item| matches!(item,
                    TopLevelItem::SeedDef(seed) if seed.seed_kind == ddonirang_lang::SeedKind::Product))
                    || !self.program.root_stmts.iter().all(|stmt| matches!(stmt,
                        Stmt::Definition { reaction: None, .. } | Stmt::Show { .. } | Stmt::Inspect { .. })) {
                    return None;
                }
                let (owner, _) = scope.get(name)?;
                if owner.scope != scope_id { return None; }
                self.program.root_stmts.iter().find_map(|stmt| match stmt {
                    Stmt::Definition { id, value, .. } if *id == owner.declaration => Some(value),
                    _ => None,
                })?
            }
            _ => input,
        };
        let ExprKind::CollectionConstructor { elements } = &literal.kind else { return None; };
        let end = elements.len().checked_sub(1)?;
        Some(if last { end } else { 0 })
    }

    fn optional_selection_failure(&self, site: NodeId) -> String {
        let place = self.source_sites.get(&site).or_else(|| self.program.origin.node_spans.get(&site))
            .and_then(|span| self.program.origin.source.get(..span.start))
            .map(|prefix| format!("{}줄: ", prefix.bytes().filter(|byte| *byte == b'\n').count() + 1))
            .unwrap_or_default();
        self.located_source_failure(site, "E_TYPE_MISMATCH", format!(
            "E_TYPE_MISMATCH: {place}첫번째·마지막의 답은 없음일 수 있습니다. 빈 차림이 아닌지 먼저 확인하고 `이름[번호]`로 꺼내세요. 마지막은 `이름[(이름) 길이 - 1]`입니다."
        ))
    }

    fn arithmetic_type_failure(&self, site: NodeId, op: &str, left: &Shape, right: &Shape) -> Option<String> {
        if matches!(left, Shape::OptionalCollectionElement(_)) || matches!(right, Shape::OptionalCollectionElement(_)) {
            return Some(self.optional_selection_failure(site));
        }
        use ddonirang_lang::source_types::{infix_result, type_ref_kind, InfixTypeMismatch, StaticType};
        let kind = |shape: &Shape| match shape {
            Shape::Numeric(_) => StaticType::Number,
            Shape::Declared(ty) => type_ref_kind(ty),
            Shape::Collection(_) | Shape::CollectionSlice(_) => StaticType::Collection(Box::new(StaticType::Unknown)),
            Shape::Tuple(_) => StaticType::Tuple(Vec::new()),
            _ => StaticType::Unknown,
        };
        let (left, right) = (kind(left), kind(right));
        if !matches!(infix_result(&left, op, &right), Err(InfixTypeMismatch::Arithmetic)) {
            return None;
        }
        let message = crate::source_analysis::arithmetic_type_message(op, &left, &right);
        Some(self.located_source_failure(site, "E_CHECK_TYPE_MISMATCH", message))
    }

    fn source_shape_label(&self,shape:&Shape)->String {
        match shape {
            Shape::Numeric(variable) => match self.graph.explicit_kind(*variable).map(NumericKind::type_ref) {
                Some(TypeRef::Named(name)) => name,
                _ => "미결 수 제약".into(),
            },
            Shape::Declared(TypeRef::Named(name))=>format!("선언씨 {name}"),
            Shape::Declared(TypeRef::Applied{name,..})=>format!("적용씨 {name}"),
            Shape::Unknown(_)=>"미공급".into(),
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
        else if let Some(shape) = declared_unit_shape(kind) { Ok(shape) }
        else if matches!(kind,TypeRef::Named(name) if name=="무작위가방") {Ok(Shape::Bag(self.bags.variable(None)))}
        else { Ok(Shape::Declared(kind.clone())) }
    }

    fn consume_conditional(&mut self,shape:Shape,site:NodeId)->Result<Shape,String> {
        // The candidates of a literal 차림 are final, so 글 is not read as a number.
        if let Shape::SelectionCandidates(items)=&shape {
            let text=|item:&Shape|matches!(item,Shape::Declared(TypeRef::Named(name)) if name=="글");
            if !items.is_empty() && items.iter().all(text) {return Ok(items[0].clone());}
        }
        if matches!(shape,Shape::ConditionalScalar{..}|Shape::SelectionCandidates(_)|Shape::BagElement(_)|Shape::BagOperation(_)|Shape::DeferredSelection{..}) {
            // A statically selected position transports that source token's
            // existing constraints, not a guessed homogeneous collection T.
            // Keep the deferred proof too, so later incoming sources cannot
            // be hidden by this early/cached positional read.
            let sources=match &shape {
                Shape::DeferredSelection{target,index}=>self.source_selections(target,*index,&mut BTreeSet::new()),
                Shape::SelectionCandidates(items)=>Some(items.to_vec()),
                _=>None,
            };
            {
                if let Some(values)=sources {
                    if let Some(Shape::Numeric(variable))=values.first() {
                        // A range element beside a legacy 셈수 is read as 셈수 at
                        // that use alone; both kinds share one carrier.
                        if self.range_elements.contains(&variable.0)
                            && values.iter().all(|value|matches!(value,Shape::Numeric(other) if other.0==variable.0)) {
                            let view=self.graph.variable(DefaultPreference::Integer);
                            self.graph.restrict(view,NumericKind::Integer.bit()|NumericKind::Approximate.bit(),site)?;
                            self.issued_numeric_variables.insert(view.0);
                            self.range_reads.push(view);
                            return Ok(Shape::Numeric(view));
                        }
                        if (matches!(shape,Shape::DeferredSelection{index:Some(_),..}))
                            && values.iter().all(|value|matches!(value,Shape::Numeric(other) if other.0==variable.0)) {
                            let result=*variable;self.element_values.insert(result.0);self.consumed_conditionals.push((site,shape,result));return Ok(Shape::Numeric(result));
                        }
                    }
                }
            }
            let preference=if self.reads_supplied_root(&shape) {DefaultPreference::Root} else {DefaultPreference::Integer};
            let result=self.graph.variable(preference);
            self.element_values.insert(result.0);
            self.consumed_conditionals.push((site,shape,result));
            Ok(Shape::Numeric(result))
        }else{Ok(shape)}
    }

    fn square_root_shape(&mut self,input:&Shape,source:&Expr,site:NodeId)->Result<Shape,String> {
        if let Shape::Binary64Unit(dim)|Shape::Unit(dim)=input {
            return Ok(match (input,dim.sqrt()) {
                (_,None)=>Shape::Unknown(site),
                (Shape::Unit(_),Some(dim))=>self.unit_result(dim,site)?,
                (_,Some(dim)) if dim.is_dimensionless()=>self.declared(&NumericKind::Binary64.type_ref(),site)?,
                (_,Some(dim))=>Shape::Binary64Unit(dim),
            });
        }
        let explicit=match input {Shape::Numeric(variable)=>self.graph.explicit_kind(*variable),_=>None};
        // An approximate input keeps its own kind: `수` stays `수`, 셈수 stays 셈수.
        if let Some(kind@(NumericKind::Binary64|NumericKind::Approximate))=explicit {
            return self.declared(&kind.type_ref(),site);
        }
        let exact=matches!(explicit,Some(NumericKind::Integer|NumericKind::Rational)) || matches!(input,Shape::ExactUnit(_))
            || self.exact_quantity_dimension(input).is_some()
            || matches!(input,Shape::Numeric(_)) && self.literal_trees.contains(&source.id);
        if exact {
            let dimension=self.exact_operand_dimension(input,source.id)?.sqrt()
                .ok_or_else(||self.failure(source.id,"단위 차원의 제곱근 지수가 정수가 아닙니다"))?;
            return self.exact_result(dimension, site);
        }
        if let Shape::Numeric(variable)=input {
            // Arithmetic on a declared 수 has only a 수 result, so its root is 수.
            let operands=self.graph.operands_by_result();
            let approximate=self.graph.computed_from(&[*variable],&operands).into_iter()
                .any(|root|self.graph.components[root].required.is_some_and(|(kind,_)|kind==NumericKind::Approximate));
            if approximate {return self.declared(&NumericKind::Approximate.type_ref(),site);}
            return Ok(Shape::Numeric(self.graph.square_root(*variable,site)));
        }
        let input=self.supplied_operand(input.clone());
        let root=Shape::ConditionalScalar{site,rule:ScalarResultRule::SquareRoot,args:vec![input]};
        Ok(self.supply(site,SupplyRole::Element,vec![Shape::Collection(vec![root].into())]))
    }

    /// A range between whole bounds holds 바른수.
    fn range_element(&mut self,start:Variable,end:Variable,site:NodeId)->Result<Shape,String> {
        let whole=[start,end].iter().all(|bound|matches!(self.graph.explicit_kind(*bound),None|Some(NumericKind::Integer)));
        if !whole {return self.declared(&NumericKind::Approximate.type_ref(),site);}
        let variable=self.graph.variable(DefaultPreference::Integer);
        self.graph.require(variable,NumericKind::Integer,site)?;
        self.issued_numeric_variables.insert(variable.0);
        self.range_elements.insert(variable.0);
        Ok(Shape::Numeric(variable))
    }

    fn supply(&mut self,site:NodeId,role:SupplyRole,seeds:Vec<Shape>)->Shape {
        let owner=self.bags.variable(None);
        self.bags.nodes[owner.0].seeds=seeds;self.bags.nodes[owner.0].passive=true;
        self.supplies.insert(site,(role,owner));
        Shape::Unknown(site)
    }

    fn supplied(&self,shape:&Shape)->Option<(SupplyRole,BagVariable)> {
        let Shape::Unknown(site)=shape else {return None;};
        self.supplies.get(site).copied()
    }

    /// Read a known supply where the unresolved value would have been refused.
    fn use_supply(&mut self,shape:&Shape,role:SupplyRole)->Option<Shape> {
        let (found,owner)=self.supplied(shape)?;
        if found!=role {return None;}
        let root=self.bags.root(owner);self.bags.nodes[root].passive=false;
        match role {
            SupplyRole::Collection=>Some(Shape::BagPreview(owner)),
            SupplyRole::Element=>Some(Shape::BagElement(owner)),
            SupplyRole::Map=>None,
        }
    }

    fn supplied_operand(&mut self,shape:Shape)->Shape {
        self.use_supply(&shape,SupplyRole::Element).unwrap_or(shape)
    }

    fn collection_seed(&self,shape:&Shape)->Option<Shape> {
        match shape {
            Shape::Collection(_)|Shape::CollectionSlice(_)|Shape::CollectionFlow(_)|Shape::BagPreview(_)|Shape::DeferredSelection{..}=>Some(shape.clone()),
            Shape::Declared(TypeRef::Applied{name,args}) if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림" && args.len()==1=>
                Some(Shape::Declared(TypeRef::Applied{name:"차림".into(),args:args.clone()})),
            Shape::Unknown(_)=>match self.supplied(shape) {Some((SupplyRole::Collection,owner))=>Some(Shape::BagPreview(owner)),_=>None},
            _=>None,
        }
    }

    fn element_seed(&self,shape:&Shape)->Shape {
        match self.supplied(shape) {
            Some((SupplyRole::Element,owner))=>Shape::BagPreview(owner),
            _=>Shape::Collection(vec![shape.clone()].into()),
        }
    }

    fn map_seeds(&mut self,shape:&Shape,site:NodeId)->Result<Option<Vec<Shape>>,String> {
        Ok(match shape {
            Shape::Declared(TypeRef::Applied{name,args}) if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="짝맞춤" && args.len()==2=>
                Some(vec![Shape::Collection(vec![self.declared(&args[1],site)?].into())]),
            _=>match self.supplied(shape) {Some((SupplyRole::Map,owner))=>Some(vec![Shape::BagPreview(owner)]),_=>None},
        })
    }

    fn reads_supply(&self,shape:&Shape,owner:BagVariable)->bool {
        let target=self.bags.root(owner);
        let mut pending=vec![shape];let mut roots=BTreeSet::new();let mut operations=BTreeSet::new();
        while let Some(shape)=pending.pop() {match shape {
            Shape::BagElement(next)|Shape::BagPreview(next)|Shape::CollectionFlow(next)|Shape::CollectionRangeElement(next)=>{
                let root=self.bags.root(*next);
                if root==target {return true;}
                if roots.insert(root) {pending.extend(&self.bags.nodes[root].seeds);}
            },
            Shape::BagOperation(index)=>if operations.insert(*index) {
                let operation=&self.bags.operations[*index];pending.extend([&operation.left,&operation.right]);
            },
            Shape::DeferredSelection{target,..}=>pending.push(target),
            Shape::SuppliedField{owner:next,..}=>{
                let root=self.bags.root(*next);
                if root==target {return true;}
                if roots.insert(root) {pending.extend(&self.bags.nodes[root].seeds);}
            },
            Shape::Collection(items)|Shape::CollectionSlice(items)|Shape::SelectionCandidates(items)|Shape::Tuple(items)=>pending.extend(items.iter()),
            Shape::ConditionalScalar{args,..}=>pending.extend(args),
            _=>{},
        }}
        false
    }

    /// A later write joins the supply; one whose owner is not known ends it.
    fn write_supply(&mut self,role:SupplyRole,owner:BagVariable,actual:&Shape,site:NodeId)->Result<(),String> {
        // `표[열쇠] <- 표[열쇠] + 1` is not another source of its own element.
        // The other sources issue the kind, which the operation must keep.
        if role==SupplyRole::Element && matches!(actual,Shape::BagOperation(_)) && self.reads_supply(actual,owner) {
            let root=self.bags.root(owner);self.bags.nodes[root].passive=false;
            self.selection_equalities.push((site,Shape::BagElement(owner),actual.clone()));
            return Ok(());
        }
        let seeds=match role {
            SupplyRole::Collection=>self.collection_seed(actual).map(|seed|vec![seed]),
            SupplyRole::Element=>Some(vec![self.element_seed(actual)]),
            SupplyRole::Map=>self.map_seeds(actual,site)?,
        };
        match seeds {
            Some(seeds)=>{let root=self.bags.root(owner);self.bags.nodes[root].seeds.extend(seeds);},
            None=>self.bags.reject(owner),
        }
        Ok(())
    }

    /// Element results of registered collection and map producers whose value
    /// owner follows from their inputs. No value or result consumer is read.
    fn supplied_result(&mut self,canonical:&str,args:&[ddonirang_lang::ArgBinding],actuals:&[Shape],site:NodeId)->Result<Option<Shape>,String> {
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        let named_result=|this:&Self,index:usize|->Option<TypeRef> {
            match (&actuals[index],&args[index].expr.kind) {
                (Shape::Declared(TypeRef::Function{result,..}),_)=>Some((**result).clone()),
                (_,ExprKind::Literal(Literal::String(name)))=>match this.callables.get(name).map(Vec::as_slice) {
                    Some([seed]) if seed.type_params.is_empty()=>seed.result_type.clone(),
                    _=>None,
                },
                _=>None,
            }
        };
        let list=|kind:TypeRef|Shape::Declared(TypeRef::Applied{name:"차림".into(),args:vec![kind]});
        let replaced=match (canonical,actuals) {
            (builtin::차림_바꾼값,[source,_,value])=>Some(self.settle_appended(source,value.clone(),args[2].expr.id)?),
            _=>None,
        };
        let supplied=match (canonical,actuals) {
            (builtin::범위,[Shape::Numeric(start),Shape::Numeric(end),step @ ..]) if step.len()<2
                && step.iter().all(|step|matches!(step,Shape::Numeric(step) if matches!(self.graph.explicit_kind(*step),None|Some(NumericKind::Integer))))=> {
                let element=self.range_element(*start,*end,site)?;
                Some((SupplyRole::Collection,vec![Shape::CollectionSlice(Arc::from([element]))]))
            }
            (builtin::뒤집기|builtin::정렬,[source])|(builtin::제거|builtin::거르기|builtin::정렬,[source,_])=>
                self.collection_seed(source).map(|seed|(SupplyRole::Collection,vec![seed])),
            (builtin::차림_바꾼값,[source,_,value])=>self.collection_seed(source)
                .map(|seed|(SupplyRole::Collection,vec![seed,self.element_seed(replaced.as_ref().unwrap_or(value))])),
            (builtin::붙이기,[left,right])=>{
                let sources = self.collection_seed(left).zip(self.collection_seed(right));
                if let Some((first, second)) = &sources {
                    self.check_collection_mix(self.collection_families(first), self.collection_families(second), args[1].expr.id)?;
                }
                sources.map(|(left,right)|(SupplyRole::Collection,vec![left,right]))
            },
            (builtin::펼치기,[source])=>self.collection_seed(source)
                .map(|seed|(SupplyRole::Collection,vec![Shape::DeferredSelection{target:Arc::new(seed),index:None}])),
            (builtin::변환|builtin::바꾸기,[_,_])=>named_result(self,1).map(|kind|(SupplyRole::Collection,vec![list(kind)])),
            (builtin::합치기,[_,initial,_])=>named_result(self,2)
                .map(|kind|(SupplyRole::Element,vec![self.element_seed(initial),list(kind)])),
            (builtin::무작위선택,[source])=>self.collection_seed(source).map(|seed|(SupplyRole::Element,vec![seed])),
            (builtin::자르기,[_,_])|(builtin::키목록,[_])=>
                Some((SupplyRole::Collection,vec![list(TypeRef::Named("글".into()))])),
            (builtin::값목록,[Shape::FormulaInjection(fields)])=>
                Some((SupplyRole::Collection,fields.values().map(|value|self.element_seed(value)).collect())),
            (builtin::짝맞춤,pairs) if !pairs.is_empty() && pairs.len()%2==0=>
                Some((SupplyRole::Map,pairs.chunks_exact(2).map(|pair|self.element_seed(&pair[1])).collect())),
            (builtin::짝맞춤_바꾼값,[source,_,value])=>self.map_seeds(source,site)?.map(|mut seeds|{
                seeds.push(self.element_seed(value));(SupplyRole::Map,seeds)
            }),
            (builtin::짝맞춤_필수값,[source,_])=>self.map_seeds(source,site)?.map(|seeds|(SupplyRole::Element,seeds)),
            _=>None,
        };
        Ok(supplied.map(|(role,seeds)|self.supply(site,role,seeds)))
    }

    fn select_supplied(&mut self,target:&Shape,site:NodeId)->Option<Shape> {
        match self.supplied(target) {
            Some((SupplyRole::Collection|SupplyRole::Map,owner))=>Some(self.supply(site,SupplyRole::Element,vec![Shape::BagPreview(owner)])),
            // The selected element may itself be a 차림.
            Some((SupplyRole::Element,owner))=>Some(self.supply(site,SupplyRole::Element,
                vec![Shape::DeferredSelection{target:Arc::new(Shape::BagPreview(owner)),index:None}])),
            None=>None,
        }
    }

    fn write_place_supply(&mut self,target:&Expr,actual:&Shape,site:NodeId)->Result<(),String> {
        let mut root=target;let mut depth=0;
        loop {
            let next=match &root.kind {
                ExprKind::SelectionPlace{target,..}|ExprKind::FieldAccess{target,..}=>target.as_ref(),
                ExprKind::MultiAxisSelection(selection)=>&selection.target,
                ExprKind::Call{func,args} if func=="차림.값" && args.len()==2=>&args[0].expr,
                _=>return Ok(()),
            };
            depth+=1;
            if let Some((role,owner))=self.shapes.get(&next.id).and_then(|shape|self.supplied(shape)) {
                if depth==1 && role!=SupplyRole::Element {return self.write_supply(SupplyRole::Element,owner,actual,site);}
                self.bags.reject(owner);
            }
            root=next;
        }
    }

    /// `(조건)이면 값1 아니면 값2`: the side that is not chosen must not change
    /// what the chosen one is. An approximate number beside an exact one, and
    /// two values of different named kinds, are refused before the run.
    fn choice_sides_agree(&mut self, left: &Shape, left_source: &Expr, right: &Shape, right_source: &Expr, site: NodeId) -> Result<(), String> {
        let _ = site;
        let approximate = |plan: &Self, shape: &Shape, source: &Expr| match shape {
            Shape::Numeric(variable) => match plan.graph.explicit_kind(*variable) {
                Some(kind) => Some(kind.is_approximate()),
                None if plan.literal_trees.contains(&source.id) => Some(false),
                None => None,
            },
            Shape::Binary64Unit(_) => Some(true),
            Shape::ExactUnit(_) => Some(false),
            _ => None,
        };
        let label = |plan: &Self, shape: &Shape| match shape {
            Shape::Numeric(variable) => match plan.graph.explicit_kind(*variable) {
                Some(kind) => match kind.type_ref() { TypeRef::Named(name) => name, _ => "수".to_string() },
                None => "정확한 수".to_string(),
            },
            Shape::Declared(TypeRef::Named(name)) => name.clone(),
            Shape::Declared(TypeRef::Applied { name, .. }) => name.clone(),
            Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_) => "단위 있는 수".to_string(),
            _ => "다른 씨".to_string(),
        };
        // `셈수로` answers 8셈수, so the advice names every side that needs it:
        // following the message once must be enough.
        let older = |plan: &Self, shape: &Shape| matches!(shape, Shape::Numeric(variable) if matches!(plan.graph.explicit_kind(*variable), Some(NumericKind::Approximate)));
        if let (Some(one), Some(other)) = (approximate(self, left, left_source), approximate(self, right, right_source)) {
            let names = format!("{} / {}", label(self, left), label(self, right));
            if one != other {
                let (loose, exact_side) = if one { (left, "뒤") } else { (right, "앞") };
                let advice = if older(self, loose) {
                    "어림한 수로 고르려면 앞 값과 뒤 값에 모두 `(값 셈수로)`처럼 `셈수로`를 붙이세요. 한쪽에만 붙이면 셈수와 8셈수가 달라 다시 막힙니다".to_string()
                } else {
                    format!("어림한 수로 고르려면 {exact_side} 값에 `(값 셈수로)`처럼 `셈수로`를 붙이세요")
                };
                return Err(format!("E_CHOICE_KIND: 값을 고르는 식에서 어림한 수와 정확한 수를 함께 고를 수 없습니다: {names}. {advice}"));
            }
            if one && older(self, left) != older(self, right) {
                let side = if older(self, left) { "앞" } else { "뒤" };
                return Err(format!("E_CHOICE_KIND: 값을 고르는 식의 두 값이 셈수와 8셈수로 서로 다릅니다: {names}. {side} 값에 `(값 셈수로)`처럼 `셈수로`를 붙여 8셈수로 맞추세요"));
            }
        }
        let numeric = |shape: &Shape| matches!(shape, Shape::Numeric(_) | Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_));
        let differ = match (left, right) {
            (Shape::Declared(one), Shape::Declared(other)) => one != other,
            (Shape::Declared(_), other) | (other, Shape::Declared(_)) => numeric(other),
            _ => false,
        };
        if differ {
            return Err(format!("E_CHOICE_KIND: 값을 고르는 식의 두 값은 씨가 같아야 합니다: {} / {}", label(self, left), label(self, right)));
        }
        Ok(())
    }

    // An explicit element kind is a boundary, not a request to widen
    // integer literals or scalar assignments into fractions.
    fn check_declared_list_element(&self, kind: &TypeRef, item: &Shape, site: NodeId) -> Result<(), String> {
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25
            || NumericKind::from_type(kind) != Some(NumericKind::Rational) {
            return Ok(());
        }
        if let Shape::Numeric(variable) = item {
            let integer = self.graph.explicit_kind(*variable) == Some(NumericKind::Integer)
                || (self.graph.explicit_kind(*variable).is_none()
                    && self.graph.components[self.graph.root(*variable)].preference == DefaultPreference::Integer
                    && !self.holds_fraction(*variable)
                    && self.literal_sites.values().any(|literal| literal.0 == variable.0));
            if integer {
                return Err(self.located_type_failure(site, &format!(
                    "나눔수 차림에는 바른수를 그대로 담을 수 없습니다. 1은 1/1로, 5는 5.0으로 적어 보세요{}",
                    self.source_position_label(site))));
            }
        }
        Ok(())
    }

    fn same_shape(&mut self, left: &Shape, right: &Shape, site: NodeId) -> Result<(), String> {
        let selected=|shape:&Shape|matches!(shape,Shape::SelectionCandidates(_)|Shape::DeferredSelection{..});
        if let Some((role,owner))=self.supplied(left) {
            if role==SupplyRole::Element && (matches!(right,Shape::Numeric(_)) || selected(right)) {
                let left=self.use_supply(left,role).expect("known element supply");
                if selected(right) {self.selection_equalities.push((site,left,right.clone()));return Ok(());}
                return self.same_shape(&left,right,site);
            }
            self.write_supply(role,owner,right,site)?;
        } else if let Some((role,owner))=self.supplied(right) {
            match (left,role) {
                (Shape::Numeric(_),SupplyRole::Element)=>{
                    let right=self.use_supply(right,role).expect("known element supply");
                    return self.same_shape(left,&right,site);
                },
                (_,SupplyRole::Element) if selected(left)=>{
                    let right=self.use_supply(right,role).expect("known element supply");
                    self.selection_equalities.push((site,left.clone(),right));return Ok(());
                },
                (Shape::CollectionFlow(target)|Shape::BagPreview(target),SupplyRole::Collection)=>{
                    let root=self.bags.root(*target);self.bags.nodes[root].seeds.push(Shape::BagPreview(owner));return Ok(());
                },
                _=>{},
            }
        }
        // An ordinary declared collection pin constrains the actual source
        // elements through aliases just as it constrains a direct literal.
        // This is not a selected result or an opaque collection signature:
        // source_selections refuses those owners rather than inventing T.
        if let (Shape::Declared(TypeRef::Applied{name,args}),Shape::CollectionFlow(_))=(left,right) {
            if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="차림" && args.len()==1 {
                if let Some(items)=self.source_selections(right,None,&mut BTreeSet::new()) {
                    for item in items {
                        self.check_declared_list_element(&args[0], &item, site)?;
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
                    self.check_declared_list_element(&args[0], &item, site)?;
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
                    match self.formula_answer_hint(&[left,right]) {
                        Some(hint)=>self.failure(*source, hint),
                        None=>self.located_type_failure(*source, "두 값의 씨를 함께 쓸 수 없습니다. 수와 단위가 맞는지 확인하세요"),
                    })),
            (Shape::Numeric(_), Shape::OptionalCollectionElement(_))
            | (Shape::OptionalCollectionElement(_), Shape::Numeric(_)) => Err(self.optional_selection_failure(site)),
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
    fn selected_exact_unit_dimension(&self, shape: &Shape) -> Option<ddonirang_core::UnitDim> {
        let candidates = match shape {
            Shape::ExactUnit(dim) => return Some(*dim),
            Shape::SelectionCandidates(items) => items.to_vec(),
            Shape::DeferredSelection { target, index } =>
                self.source_selections(target, *index, &mut BTreeSet::new())?,
            Shape::BagElement(owner) =>
                self.source_selections(&Shape::BagPreview(*owner), None, &mut BTreeSet::new())?,
            _ => return None,
        };
        let Shape::ExactUnit(dim) = candidates.first()? else { return None; };
        candidates.iter().all(|candidate| matches!(candidate, Shape::ExactUnit(other) if other == dim))
            .then_some(*dim)
    }

    fn exact_unit_collection_dimension(&self, input: &Shape) -> Option<ddonirang_core::UnitDim> {
        if let Shape::Vc17Transform { input: source, target } = input {
            let [seed] = self.callables.get(target)?.as_slice() else { return None; };
            let [pin] = seed.params.as_slice() else { return None; };
            if !seed.type_params.is_empty() || !matches!(seed.seed_kind, ddonirang_lang::SeedKind::Semssi | ddonirang_lang::SeedKind::ValueFunc) {
                return None;
            }
            let values = self.source_selections(source, None, &mut BTreeSet::new())?;
            if values.is_empty() || !values.iter().all(|value| matches!(value,
                Shape::Declared(kind) if kind == &pin.type_ref)) {
                return None;
            }
            let Shape::ExactUnit(dimension) = declared_unit_shape(seed.result_type.as_ref()?)? else { return None; };
            return Some(dimension);
        }

        if !Self::source_collection_nonempty(input, &self.bags, &mut BTreeSet::new()) {
            return None;
        }
        let values = self.source_selections(input, None, &mut BTreeSet::new())?;
        let Shape::ExactUnit(dimension) = values.first()? else { return None; };
        values.iter().all(|value| matches!(value, Shape::ExactUnit(other) if other == dimension))
            .then_some(*dimension)
    }

    // Follow only known element suppliers, including immutable append previews.
    // A nested collection is one element, not a source of sibling elements.
    fn collection_families(&self, source: &Shape) -> (bool, bool) {
        let mut text = false;
        let mut number = false;
        let mut pending = vec![source];
        let mut seen = BTreeSet::new();
        while let Some(seed) = pending.pop() {
            match seed {
                Shape::CollectionFlow(owner) | Shape::BagPreview(owner) => {
                    let root = self.bags.root(*owner);
                    let node = &self.bags.nodes[root];
                    if !node.unknown && seen.insert(root) { pending.extend(node.seeds.iter()); }
                }
                Shape::Collection(items) | Shape::CollectionSlice(items) => {
                    for item in items.iter() {
                        match item {
                            Shape::Numeric(_) => number = true,
                            Shape::Declared(kind) => {
                                text |= matches!(kind, TypeRef::Named(name) if name == "글");
                                number |= NumericKind::from_type(kind).is_some();
                            }
                            _ => {}
                        }
                    }
                }
                Shape::Declared(TypeRef::Applied { name, args }) if name == "차림" && args.len() == 1 => {
                    text |= matches!(&args[0], TypeRef::Named(name) if name == "글");
                    number |= NumericKind::from_type(&args[0]).is_some();
                }
                _ => {}
            }
        }
        (text, number)
    }

    fn check_collection_mix(&self, left: (bool, bool), right: (bool, bool), site: NodeId) -> Result<(), String> {
        if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && (left.0 && right.1 || left.1 && right.0) {
            return Err(self.located_type_failure(site, "한 차림에 글과 수를 함께 담을 수 없습니다. 글과 수를 다른 차림에 담으세요"));
        }
        Ok(())
    }

    fn settle_appended(&mut self, collection: &Shape, value: Shape, site: NodeId) -> Result<Shape, String> {
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Ok(value); }
        // A declared element kind belongs to the input even when the new
        // collection is discarded. Check it before building the preview.
        if let Shape::Declared(TypeRef::Applied { name, args }) = collection {
            if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "차림" && args.len() == 1 {
                let kind = &args[0];
                self.check_declared_list_element(kind, &value, site)?;
                let expected = self.declared(kind, site)?;
                if matches!(&expected, Shape::Numeric(_))
                    && matches!(&value, Shape::Declared(TypeRef::Named(name)) if name == "글")
                {
                    return Err(self.located_type_failure(site, &format!(
                        "수 차림에는 글을 추가할 수 없습니다. {} 값을 넣거나 글은 따로 담으세요",
                        self.source_shape_label(&expected))));
                }
                if let (Shape::Numeric(_), Shape::Numeric(variable)) = (&expected, &value) {
                    if NumericKind::from_type(kind) == Some(NumericKind::Integer) && self.holds_fraction(*variable) {
                        return Err(self.located_type_failure(site, "바른수 차림에 나눔수를 추가할 수 없습니다. 나눔수 차림을 쓰세요"));
                    }
                }
                if let (Shape::Declared(a), Shape::Declared(b)) = (&expected, &value) {
                    if a != b {
                        return Err(self.located_type_failure(site, &format!("차림에 추가할 원소의 씨가 다릅니다. 기대: {}, 실제: {}",
                            self.source_shape_label(&expected), self.source_shape_label(&value))));
                    }
                }
                self.same_shape(&expected, &value, site).map_err(|_| self.located_type_failure(site,
                    &format!("차림에 추가할 원소의 씨가 다릅니다. 기대: {}, 실제: {}",
                        self.source_shape_label(&expected), self.source_shape_label(&value))))?;
                return Ok(value);
            }
        }
        let item = Shape::Collection(vec![value.clone()].into());
        self.check_collection_mix(self.collection_families(collection), self.collection_families(&item), site)?;
        let Some(items) = self.source_selections(collection, None, &mut BTreeSet::new()) else { return Ok(value); };
        // Only an unissued literal item adapts; an issued item keeps its kind.
        if items.is_empty() || !items.iter().all(|item| matches!(item, Shape::Numeric(_))) { return Ok(value); }
        let kinds = items.iter().map(|item| self.shape_kind(item)).collect::<Vec<_>>();
        // A quotient or a root of an element settles later. The literal items
        // that it joins follow whatever kind it gets.
        let quotient = matches!(&value, Shape::BagOperation(index) if self.bags.operations[*index].op == "/");
        let read = match self.supplied(&value) {
            Some((SupplyRole::Element, owner)) => self.reads_supplied_root(&Shape::BagElement(owner)),
            _ => self.reads_supplied_root(&value),
        };
        if kinds.iter().all(Option::is_none) && (quotient || read) {
            let value = if read { self.supplied_operand(value) } else { value };
            let value = self.consume_conditional(value, site)?;
            if let Shape::Numeric(variable) = &value {
                for item in &items { if let Shape::Numeric(item) = item { self.graph.same(*item, *variable)?; } }
            }
            return Ok(value);
        }
        if let Shape::Numeric(variable) = &value {
            let undecided = self.holds_fraction(*variable) || self.graph.explicit_kind(*variable).is_none()
                && self.graph.components[self.graph.root(*variable)].preference == DefaultPreference::Root;
            // A quotient of 셈수 is 셈수, as any other 셈수 result is.
            let undecided = undecided && !self.graph.computed_from_approximate(&[*variable], &self.graph.operands_by_result());
            if undecided && kinds.iter().all(Option::is_none) {
                for item in &items { if let Shape::Numeric(item) = item { self.graph.same(*item, *variable)?; } }
                return Ok(value);
            }
        }
        if self.shape_kind(&value) == Some(NumericKind::Exact) {
            if kinds.contains(&Some(NumericKind::Approximate)) { return self.read_exact_as_approximate(value, site); }
            for item in &items {
                if let (Shape::Numeric(variable), None) = (item, self.shape_kind(item)) { self.graph.require(*variable, NumericKind::Exact, site)?; }
            }
        } else if kinds.contains(&Some(NumericKind::Exact)) {
            let mut one = [value];
            let wide = self.declared(&NumericKind::Exact.type_ref(), site)?;
            if let Shape::Numeric(variable) = &one[0] {
                if self.literal_trees.contains(&site) { self.graph.require(*variable, NumericKind::Exact, site)?; }
                else if self.separate_use(&wide, &one[0], site) { one[0] = wide; }
            }
            let [value] = one;
            return Ok(value);
        }
        Ok(value)
    }

    /// Whether this unread position holds a square root of an element.
    fn reads_supplied_root(&self, shape: &Shape) -> bool {
        let root = |items: &[Shape]| !items.is_empty() && items.iter().all(|item|
            matches!(item, Shape::ConditionalScalar { rule: ScalarResultRule::SquareRoot, .. })
                || self.shape_kind(item) == Some(NumericKind::Exact));
        match shape {
            Shape::ConditionalScalar { rule: ScalarResultRule::SquareRoot, .. } => true,
            Shape::SelectionCandidates(items) => root(items),
            Shape::DeferredSelection { target, index } => self.source_selections(target, *index, &mut BTreeSet::new()).is_some_and(|items| root(&items)),
            Shape::BagElement(owner) => self.supplied_roots(*owner).is_some_and(|roots| roots.iter().all(|(_, site)| site.is_some())),
            // Arithmetic on a root is as undecided as the root itself.
            Shape::BagOperation(index) => {
                let operation = &self.bags.operations[*index];
                [&operation.left, &operation.right].into_iter().any(|side| self.reads_supplied_root(side))
            }
            _ => false,
        }
    }

    fn shape_kind(&self, shape: &Shape) -> Option<NumericKind> {
        match shape { Shape::Numeric(variable) => self.graph.explicit_kind(*variable), _ => None }
    }

    /// The root of a range or 차림 element arrives as a supply; read its element.
    fn supplied_root_operand(&mut self, shape: Shape) -> Shape {
        let root = self.supplied(&shape).filter(|(role, _)| *role == SupplyRole::Element)
            .is_some_and(|(_, owner)| self.reads_supplied_root(&Shape::BagElement(owner)));
        if root { self.supplied_operand(shape) } else { shape }
    }

    fn read_exact_as_approximate(&mut self, shape: Shape, site: NodeId) -> Result<Shape, String> {
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Ok(shape); }
        let shape = if self.reads_supplied_root(&shape) { self.consume_conditional(shape, site)? } else { shape };
        let Shape::Numeric(variable) = &shape else { return Ok(shape); };
        match self.graph.explicit_kind(*variable) {
            Some(NumericKind::Exact) => {}
            // A root whose radicand is not known yet becomes 정확수 or stays 수.
            None if self.graph.components[self.graph.root(*variable)].preference == DefaultPreference::Root => {}
            _ => return Ok(shape),
        }
        let read = self.declared(&NumericKind::Approximate.type_ref(), site)?;
        self.separate_use(&read, &shape, site);
        Ok(read)
    }

    /// The items of one 차림 share a kind. Beside a 정확수, a literal and an
    /// exact item are 정확수; beside an item declared 수, the 정확수 is read as 수.
    fn settle_exact_siblings(&mut self, values: &mut [Shape], sites: &[NodeId]) -> Result<(), String> {
        if self.program.source_epoch != ddonirang_lang::SourceEpoch::V25 { return Ok(()); }
        // An element is read as a number here only beside a root. Elsewhere its
        // own source still decides what it is, for instance 글.
        let supplied = values.iter().map(|value| match self.supplied(value) {
            Some((SupplyRole::Element, owner)) => Some(Shape::BagElement(owner)),
            _ if matches!(value, Shape::SelectionCandidates(_) | Shape::DeferredSelection { .. })
                && self.reads_supplied_root(value) => Some(value.clone()),
            _ => None,
        }).collect::<Vec<_>>();
        if values.iter().any(|value| self.shape_kind(value) == Some(NumericKind::Exact))
            || supplied.iter().flatten().any(|read| self.reads_supplied_root(read)) {
            for ((value, read), site) in values.iter_mut().zip(supplied).zip(sites) {
                if read.is_some() {
                    let read = self.supplied_operand(value.clone());
                    *value = self.consume_conditional(read, *site)?;
                }
            }
        }
        let root = values.iter().find_map(|shape| match shape {
            Shape::Numeric(variable) if self.graph.explicit_kind(*variable) == Some(NumericKind::Exact)
                || self.graph.components[self.graph.root(*variable)].preference == DefaultPreference::Root => Some(*variable),
            _ => None,
        });
        let Some(root) = root else { return Ok(()); };
        if values.iter().any(|shape| self.shape_kind(shape) == Some(NumericKind::Approximate)) {
            for (value, site) in values.iter_mut().zip(sites) { *value = self.read_exact_as_approximate(value.clone(), *site)?; }
            return Ok(());
        }
        let exact = self.graph.explicit_kind(root) == Some(NumericKind::Exact);
        for (value, site) in values.iter_mut().zip(sites) {
            let Shape::Numeric(variable) = value else { continue; };
            if self.literal_trees.contains(site) { self.graph.same(*variable, root)?; }
            else if exact && matches!(self.graph.explicit_kind(*variable), None | Some(NumericKind::Integer | NumericKind::Rational)) {
                let wide = self.declared(&NumericKind::Exact.type_ref(), *site)?;
                self.separate_use(&wide, value, *site);
                *value = wide;
            }
        }
        Ok(())
    }

    /// The kind of an exact result: 정확수 in the numeric graph, 정확수@단위 outside it.
    fn exact_result(&mut self, dimension: ddonirang_core::UnitDim, site: NodeId) -> Result<Shape, String> {
        self.declared(&TypeRef::Named(ddonirang_core::exact_number::exact_number_type_name(dimension)), site)
    }

    fn exact_quantity_dimension(&self, shape: &Shape) -> Option<ddonirang_core::UnitDim> {
        if let Shape::Numeric(variable) = shape {
            return (self.graph.explicit_kind(*variable) == Some(NumericKind::Exact)).then_some(ddonirang_core::UnitDim::NONE);
        }
        let Shape::Declared(kind)=shape else {return None;};
        exact_type_dimension(kind)
    }

    fn exact_operand_dimension(&mut self, shape: &Shape, site: NodeId) -> Result<ddonirang_core::UnitDim, String> {
        use ddonirang_core::UnitDim;
        if let Some(dim) = self.exact_quantity_dimension(shape) { return Ok(dim); }
        match shape {
            Shape::ExactUnit(dim) => Ok(*dim),
            Shape::Numeric(variable) => {
                self.graph.restrict(*variable, NumericKind::Integer.bit() | NumericKind::Rational.bit() | NumericKind::Exact.bit(), site)?;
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

    /// The result of `a + (b - a) * t` for the operands' own numeric types.
    fn interpolated_kind(kinds: &[TypeRef]) -> Option<NumericKind> {
        let mut result = NumericKind::Integer;
        for kind in kinds {
            result = match (result, NumericKind::from_type(kind)?) {
                (NumericKind::Integer, kind @ (NumericKind::Integer | NumericKind::Rational | NumericKind::Binary64 | NumericKind::Approximate)) => kind,
                (kind, NumericKind::Integer) => kind,
                (kind, other) if kind == other => kind,
                _ => return None,
            };
        }
        Some(result)
    }

    fn exact_unit_collection_result(&mut self, input: &Shape, site: NodeId) -> Option<Shape> {
        // The items of a literal 차림 cannot change later, so their kind is final here.
        if let Shape::Collection(items) = input {
            let dimension = items.first().and_then(|item| self.exact_quantity_dimension(item));
            if dimension.is_some() && items.iter().all(|item| self.exact_quantity_dimension(item) == dimension) {
                return items.first().cloned();
            }
        }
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
                    // A linked whole collection has no authored positions.
                    if node.collection_signature || node.seeds.iter().any(|seed|matches!(seed,Shape::BagPreview(_))) {
                        return Self::finish_shape_inner(&Shape::BagElement(*owner),graph,bags,active);
                    }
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
                if let Some(result)=exact_operation_result(&left,&right,&operation.op) {return result;}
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
            Shape::SuppliedField{owner,field}=>{
                let TypeRef::Named(owner)=Self::finish_shape_inner(&Shape::BagElement(*owner),graph,bags,active)? else {return None;};
                let kind=bags.fields.get(&owner)?.get(field)?;
                Some(NumericKind::from_type(kind).map_or_else(||kind.clone(),NumericKind::type_ref))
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
                    (exact_type_dimension(&kind).is_some() || matches!(NumericKind::from_type(&kind), Some(NumericKind::Integer
                        | NumericKind::Rational | NumericKind::Approximate | NumericKind::Binary64))).then_some(kind)
                }
                // An exact radicand has a 정확수 root; an approximate one keeps its kind.
                (ScalarResultRule::SquareRoot, [input]) => {
                    let kind = Self::finish_shape_inner(input, graph, bags, active)?;
                    if let Some(dimension) = exact_type_dimension(&kind) {
                        return dimension.sqrt().map(|dimension| TypeRef::Named(ddonirang_core::exact_number::exact_number_type_name(dimension)));
                    }
                    match NumericKind::from_type(&kind)? {
                        NumericKind::Integer | NumericKind::Rational | NumericKind::Exact => Some(NumericKind::Exact.type_ref()),
                        kind @ (NumericKind::Approximate | NumericKind::Binary64) => Some(kind.type_ref()),
                        _ => None,
                    }
                }
                (ScalarResultRule::LinearInterpolation, [_, _, _]) => {
                    let kinds = args.iter().map(|input| Self::finish_shape_inner(input, graph, bags, active)).collect::<Option<Vec<_>>>()?;
                    Self::interpolated_kind(&kinds).map(NumericKind::type_ref)
                }
                (ScalarResultRule::StepInterpolation, [start, end, _, _]) => {
                    let kind = Self::finish_shape_inner(start, graph, bags, active)?;
                    (matches!(NumericKind::from_type(&kind), Some(NumericKind::Integer | NumericKind::Rational
                        | NumericKind::Approximate | NumericKind::Binary64))
                        && Self::finish_shape_inner(end, graph, bags, active) == Some(kind.clone())).then_some(kind)
                }
                // An empty 차림 has no quantile, so only a nonempty source proves a number.
                (ScalarResultRule::Quantile { nearest }, [input, position]) if Self::source_collection_nonempty(input, bags, &mut BTreeSet::new()) => {
                    let TypeRef::Applied { name, args } = Self::finish_shape_inner(input, graph, bags, active)? else { return None; };
                    let [kind] = args.as_slice() else { return None; };
                    if name != "차림" { return None; }
                    let position = Self::finish_shape_inner(position, graph, bags, active)?;
                    let joined = Self::interpolated_kind(&[kind.clone(), position])?;
                    Some(if *nearest { kind.clone() } else { joined.type_ref() })
                }
                (ScalarResultRule::ListExtremum, [input]) => {
                    let TypeRef::Applied { name, args } = Self::finish_shape_inner(input, graph, bags, active)? else { return None; };
                    let [kind] = args.as_slice() else { return None; };
                    (name == "차림" && (exact_type_dimension(kind).is_some()
                        || matches!(NumericKind::from_type(kind), Some(NumericKind::Integer | NumericKind::Rational
                            | NumericKind::Exact | NumericKind::Approximate | NumericKind::Binary64))))
                        .then(|| kind.clone())
                }
                (ScalarResultRule::OrderedSelection, [first, rest @ ..]) if !rest.is_empty() => {
                    let kind = Self::finish_shape_inner(first, graph, bags, active)?;
                    // Exact inputs beside a 정확수 are ordered as 정확수.
                    let kinds = args.iter().map(|input| Self::finish_shape_inner(input, graph, bags, active)
                        .as_ref().and_then(NumericKind::from_type)).collect::<Option<Vec<_>>>()?;
                    if kinds.contains(&NumericKind::Exact) {
                        return kinds.iter().all(|kind| matches!(kind, NumericKind::Integer | NumericKind::Rational | NumericKind::Exact))
                            .then(|| NumericKind::Exact.type_ref());
                    }
                    if !matches!(NumericKind::from_type(&kind), Some(NumericKind::Integer | NumericKind::Rational
                        | NumericKind::Approximate | NumericKind::Binary64)) { return None; }
                    if kinds.contains(&NumericKind::Rational) && kinds.contains(&NumericKind::Integer) {
                        return Self::formula_element_kind(args,graph,bags,active);
                    }
                    rest.iter().all(|input| Self::finish_shape_inner(input, graph, bags, active) == Some(kind.clone()))
                        .then_some(kind)
                }
                (ScalarResultRule::ExactMean, [input]) if Self::source_collection_nonempty(input, bags, &mut BTreeSet::new()) => {
                    let TypeRef::Applied { name, args } = Self::finish_shape_inner(input, graph, bags, active)? else { return None; };
                    let [kind] = args.as_slice() else { return None; };
                    if name == "차림" && exact_type_dimension(kind).is_some() { return Some(kind.clone()); }
                    (name == "차림" && matches!(NumericKind::from_type(kind),
                        Some(NumericKind::Integer | NumericKind::Rational | NumericKind::BigInteger | NumericKind::Factor)))
                        .then(|| NumericKind::Rational.type_ref())
                }
                (ScalarResultRule::CollectionTotal { exact }, [input]) => {
                    let TypeRef::Applied { name, args } = Self::finish_shape_inner(input, graph, bags, active)? else { return None; };
                    let [kind] = args.as_slice() else { return None; };
                    let numeric = NumericKind::from_type(kind);
                    (name == "차림" && (matches!(numeric, Some(NumericKind::Integer | NumericKind::Approximate))
                        || *exact && (numeric == Some(NumericKind::Rational) || exact_type_dimension(kind).is_some())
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
                if items.iter().skip(1).all(|item|Self::finish_shape_inner(item,graph,bags,active).as_ref()==Some(&first)) {
                    return Some(TypeRef::Applied{name:"차림".into(),args:vec![first]});
                }
                Self::formula_element_kind(items,graph,bags,active).map(|kind|TypeRef::Applied{name:"차림".into(),args:vec![kind]})
            }
            // Tuple positional shape is retained privately until the existing
            // RecordFieldType owner composes it; do not invent a TypeRef tag.
            Shape::BagElement(id)|Shape::BagPreview(id)=>{
                let (seeds,roots)=bags.linked_seeds(bags.root(*id))?;
                if roots.iter().any(|root|active.contains(root)) {return None;}
                active.extend(roots.iter().copied());
                let mut kind=None;let mut valid=true;
                for seed in seeds {
                    let candidate=match seed {
                        Shape::Collection(items)|Shape::CollectionSlice(items)=>{
                            let mut values=items.iter();
                            values.next().and_then(|first|Self::finish_shape_inner(first,graph,bags,active)).filter(|first|
                                values.all(|value|Self::finish_shape_inner(value,graph,bags,active).as_ref()==Some(first)))
                                .or_else(||Self::formula_element_kind(items,graph,bags,active))
                        }
                        Shape::Declared(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(args[0].clone()),
                        Shape::DeferredSelection{..}=>match Self::finish_shape_inner(seed,graph,bags,active) {
                            Some(TypeRef::Applied{name,args}) if name=="차림" && args.len()==1=>Some(args[0].clone()),
                            _=>None,
                        },
                        _=>None,
                    };
                    match candidate {Some(candidate) if kind.as_ref().is_none_or(|prior|prior==&candidate)=>kind=Some(candidate),_=>{valid=false;break;}}
                }
                for root in &roots {active.remove(root);}
                if !valid {return None;}
                if roots.iter().any(|root|bags.nodes[*root].collection_signature)
                    && !kind.as_ref().is_some_and(admitted_collection_signature_kind) {return None;}
                kind.map(|kind|if matches!(shape,Shape::BagPreview(_)){TypeRef::Applied{name:"차림".into(),args:vec![kind]}}else{kind})
            }
            Shape::Tuple(items) => Some(TypeRef::Tuple(items.iter().map(|item|Self::finish_shape_inner(item,graph,bags,active)).collect::<Option<_>>()?)),
            Shape::FormulaResult(variable)=> (graph.explicit_kind(*variable)==Some(NumericKind::Rational)).then(||NumericKind::Rational.type_ref())
                .or_else(|| bags.constant_formulas.iter().filter(|_| bags.formula_kinds_visible).find(|(known, _)| known == variable).map(|(_, kind)| kind.type_ref())),
            Shape::Unknown(site) if bags.formula_kinds_visible && bags.formula_results.contains_key(site) => Some(bags.formula_results[site].type_ref()),
            Shape::FormulaInjection(_) | Shape::EquationRelation | Shape::EquationSolution | Shape::EquationInputs=>Some(TypeRef::Named("묶음".into())),
            Shape::MathFormula | Shape::EquationAnswer=>None,
            Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_) | Shape::Unjoined | Shape::Unknown(_) |Shape::Bag(_)|Shape::BagDraw(_) | Shape::InputEvent | Shape::RegisteredAtom => None,
        }
    }

    /// The integer literals in one 차림 value with a 나눔수 formula answer.
    fn formula_neighbors(&self)->BTreeSet<NodeId> {
        let mut variables=BTreeSet::new();
        for index in (0..self.bags.nodes.len()).filter(|index|self.bags.nodes[*index].parent==*index) {
            let Some((seeds,_))=self.bags.linked_seeds(index) else {continue};
            let Some(items)=seeds.iter().map(|seed|match seed {Shape::Collection(items)|Shape::CollectionSlice(items)=>Some(items.iter()),_=>None})
                .collect::<Option<Vec<_>>>() else {continue};
            let items:Vec<_>=items.into_iter().flatten().cloned().collect();
            if Self::formula_element_kind(&items,&self.graph,&self.bags,&mut BTreeSet::new()).is_none() {continue;}
            for item in &items {
                if let Shape::Numeric(variable)=item {
                    if self.graph.resolved(*variable)==NumericKind::Integer {variables.insert(self.graph.root(*variable));}
                }
            }
        }
        for (answer,literal) in &self.written_twice {
            if let (Shape::Unknown(site),Shape::Numeric(variable))=(answer,literal) {
                if self.bags.formula_results.get(site)==Some(&NumericKind::Rational) && self.graph.explicit_kind(*variable).is_none() {
                    variables.insert(self.graph.root(*variable));
                }
            }
        }
        self.literal_sites.iter().filter(|(_,variable)|variables.contains(&self.graph.root(**variable))).map(|(site,_)|*site).collect()
    }

    /// Whether this value is, or is chosen from, the answer of a formula.
    fn reads_formula(shape:&Shape,bags:&BagConstraints)->bool {
        match shape {
            Shape::Unknown(site)=>bags.formula_kinds_visible && bags.formula_results.contains_key(site),
            Shape::ConditionalScalar{args,..}=>args.iter().any(|arg|Self::reads_formula(arg,bags)),
            _=>false,
        }
    }

    /// 바른수 and 나눔수 elements share 나눔수 when one is a formula answer. The
    /// written 차림 converts its other elements.
    fn formula_element_kind(items:&[Shape],graph:&NumericConstraints,bags:&BagConstraints,active:&mut BTreeSet<usize>)->Option<TypeRef> {
        if !bags.formula_kinds_visible || !items.iter().any(|item|Self::reads_formula(item,bags)) {return None;}
        items.iter().all(|item|matches!(Self::finish_shape_inner(item,graph,bags,active).as_ref().and_then(NumericKind::from_type),
            Some(NumericKind::Integer|NumericKind::Rational))).then(||NumericKind::Rational.type_ref())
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
                TypeRef::Applied{name,args} if name=="짝맞춤" && args.len()==2=>Some(args[1].clone()),
                TypeRef::Named(name) if name=="글"=>Some(TypeRef::Named(name)),
                _=>None,
            }
        }
    }

    fn bag_operation_operands(operation:&BagOperation,graph:&NumericConstraints,bags:&BagConstraints,active:&mut BTreeSet<usize>)->(Option<TypeRef>,Option<TypeRef>) {
        let mut left=Self::finish_shape_inner(&operation.left,graph,bags,active);
        let mut right=Self::finish_shape_inner(&operation.right,graph,bags,active);
        if operation.literals[0] {
            if let Some(kind)=right.as_ref().and_then(NumericKind::from_type) {left=Some(kind.for_literal(operation.fractions[0]).type_ref());}
        }
        if operation.literals[1] {
            if let Some(kind)=left.as_ref().and_then(NumericKind::from_type) {right=Some(kind.for_literal(operation.fractions[1]).type_ref());}
        }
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
                if descriptors.any(|kind| kind.as_ref() != Some(&first)) {
                    let kind = Self::formula_element_kind(items, &self.graph, &self.bags, &mut BTreeSet::new())?;
                    return ddonirang_lang::runtime::record_type_identity(&TypeRef::Applied { name: "차림".into(), args: vec![kind] }, &self.records).ok();
                }
                Some(RecordFieldType::Applied { name: "차림".into(), args: vec![first] })
            }
            Shape::Declared(TypeRef::Named(name)) if matches!(name.as_str(), "수" | "값" | "차림") => None,
            // A name that only receives square roots is saved as 정확수 once
            // every radicand is known to be exact.
            Shape::Unknown(site) if !(self.bags.formula_kinds_visible && self.bags.formula_results.contains_key(site)) => {
                let (role, owner) = self.supplied(shape)?;
                if role == SupplyRole::Collection {
                    // A 차림 of exact numbers can only be saved with their kind.
                    // Other 차림 values keep the form that they already had.
                    let kind = self.finish_shape(&Shape::BagPreview(owner))?;
                    let TypeRef::Applied { args, .. } = &kind else { return None; };
                    if !matches!(args.first().and_then(NumericKind::from_type), Some(NumericKind::Rational | NumericKind::Exact)) { return None; }
                    return ddonirang_lang::runtime::record_type_identity(&kind, &self.records).ok();
                }
                if role != SupplyRole::Element { return None; }
                let mut kinds = self.bags.nodes[self.bags.root(owner)].seeds.iter().map(|seed| match seed {
                    Shape::Collection(items) => match items.as_ref() {
                        [root @ Shape::ConditionalScalar { rule: ScalarResultRule::SquareRoot, .. }] => self.finish_shape(root),
                        _ => None,
                    },
                    _ => None,
                });
                let first = kinds.next()??;
                exact_type_dimension(&first)?;
                if !kinds.all(|kind| kind.as_ref() == Some(&first)) { return None; }
                ddonirang_lang::runtime::record_type_identity(&first, &self.records).ok()
            }
            _ => ddonirang_lang::runtime::record_type_identity(&self.finish_shape(shape)?, &self.records).ok(),
        }
    }

    /// Settle the kind of each formula answer from its source, after every other
    /// kind is decided. This admits and refuses nothing.
    fn settle_formula_uses(&mut self) -> (BTreeMap<NodeId, FormulaUse>, Vec<(NodeId, Option<Variable>)>) {
        use crate::ddn_runtime::FormulaArithmetic;
        let sources = std::mem::take(&mut self.formula_sources);
        self.bags.formula_kinds_visible = true;
        let kind = |this: &Self, input: &Shape| {
            let known = this.finish_shape(input).as_ref().and_then(NumericKind::from_type);
            if known.is_some() { return known; }
            let Shape::SelectionCandidates(items) = input else { return None; };
            // A mixed exact collection is still an exact formula input. Do
            // not change the individual elements or the collection's type.
            (!items.is_empty() && items.iter().all(|item| matches!(
                this.finish_shape(item).as_ref().and_then(NumericKind::from_type),
                Some(NumericKind::Integer | NumericKind::Rational)
            ))).then_some(NumericKind::Rational)
        };
        let known: Vec<BTreeSet<String>> = sources.iter().map(|source| source.inputs.iter()
            .filter(|(_, input)| kind(self, input).is_some()).map(|(name, _)| name.clone()).collect()).collect();
        // A name keeps one kind, so formulas that are written to the same name
        // agree on it. A wider answer can reach another formula: settle again.
        let mut widened = BTreeSet::new();
        loop {
            let mut uses = BTreeMap::new();
            let mut unwritten = Vec::new();
            for (source, known) in sources.iter().zip(&known) {
                let variable = self.formula_calls.get(&source.site).map(|(variable, _)| *variable);
                if variable.is_some_and(|variable| self.graph.explicit_kind(variable).is_some()) { continue; }
                let kinds: BTreeMap<_, _> = source.inputs.iter().map(|(name, input)| (name, kind(self, input))).collect();
                let exact = kinds.values().all(|kind| matches!(kind, Some(NumericKind::Integer | NumericKind::Rational)));
                if !exact || source.body == Some(FormulaArithmetic::Other)
                    || source.exponents.iter().any(|name| kinds.get(name) != Some(&Some(NumericKind::Integer))) {
                    let rounded: BTreeSet<_> = kinds.iter()
                        .filter(|(name, kind)| **kind == Some(NumericKind::Rational) && !known.contains(**name))
                        .map(|(name, _)| (*name).clone()).collect();
                    if !rounded.is_empty() { uses.insert(source.site, FormulaUse::Approximate { rounded }); }
                    continue;
                }
                let integers: BTreeSet<String> = kinds.iter().filter(|(_, kind)| **kind == Some(NumericKind::Integer))
                    .map(|(name, _)| (*name).clone()).collect();
                let result = source.body.map(|body| if body == FormulaArithmetic::Integral && integers.len() == kinds.len() && !widened.contains(&source.site) {
                    NumericKind::Integer
                } else { NumericKind::Rational });
                if let Some(result) = result {
                    match variable {
                        Some(variable) => self.bags.constant_formulas.push((variable, result)),
                        None => { self.bags.formula_results.insert(source.site, result); }
                    }
                } else { unwritten.push((source.site, variable)); }
                uses.insert(source.site, FormulaUse::Exact { integers, widened: widened.contains(&source.site) });
            }
            let wider: Vec<_> = self.written_twice.iter().filter_map(|(left, right)| {
                let answer = |shape: &Shape| match shape {
                    Shape::Unknown(site) => self.bags.formula_results.get(site).map(|kind| (*site, *kind)), _ => None,
                };
                match (answer(left), answer(right)) {
                    (Some((site, NumericKind::Integer)), Some((_, NumericKind::Rational)))
                        | (Some((_, NumericKind::Rational)), Some((site, NumericKind::Integer))) => Some(site),
                    _ => None,
                }
            }).collect();
            if wider.is_empty() {
                self.bags.formula_kinds_visible = false;
                return (uses, unwritten);
            }
            widened.extend(wider);
            self.bags.formula_results.clear();
            self.bags.constant_formulas.clear();
        }
    }

    // Use only the actual, unmodified root declaration of the reader and
    // its literal column schema. Never guess a field type from its spelling.
    fn csv_columns_for(&self, scope: &Scope, source: &Expr) -> Option<BTreeMap<String, TypeRef>> {
        let ExprKind::Var(reader) = &source.kind else { return None; };
        let owner = scope.get(reader)?.0;
        let root = &self.program.root_stmts;
        let definition = |name: &str, id: NodeId| root.iter().find_map(|stmt| match stmt {
            Stmt::Definition { id: site, name: declared, value, .. }
                if *site == id && declared == name => Some(value),
            _ => None,
        });
        let ExprKind::Call { func, args } = &definition(reader, owner.declaration)?.kind else { return None; };
        if func != "씨에스브이.읽기" || scope.contains_key(func) || self.callables.contains_key(func) {
            return None;
        }
        let columns = args.iter().find(|arg| arg.resolved_pin.as_deref() == Some("열들"))?;
        let ExprKind::Var(name) = &columns.expr.kind else { return None; };
        let schema = definition(name, scope.get(name)?.0.declaration)?;
        let mut writes = BTreeSet::new();
        for stmt in root.iter().chain(self.program.items.iter()
            .filter_map(|TopLevelItem::SeedDef(seed)| seed.body.as_ref())
            .flat_map(|body| body.stmts.iter())) {
            crate::tuple_saved_type_plan::reject_statement_writes(stmt, &mut writes);
        }
        if writes.contains(name) || writes.contains(reader) { return None; }
        let ExprKind::CollectionConstructor { elements } = &schema.kind else { return None; };
        let mut types = BTreeMap::new();
        for column in elements {
            let ExprKind::Pack { fields } = &column.kind else { return None; };
            let get = |key: &str| fields.iter().find(|(field, _)| field == key).map(|(_, value)| &value.kind);
            let ExprKind::Literal(ddonirang_lang::ast::Literal::String(label)) = get("이름")? else { return None; };
            let ExprKind::Literal(ddonirang_lang::ast::Literal::String(kind)) = get("씨이름")? else { return None; };
            if !matches!(get("비울수있음")?, ExprKind::Literal(ddonirang_lang::ast::Literal::Bool(false)))
                || !matches!(kind.as_str(), "바른수" | "글")
                || types.insert(label.clone(), TypeRef::Named(kind.clone())).is_some() {
                return None;
            }
        }
        (!types.is_empty()).then_some(types)
    }

    fn formula_result(&mut self,site:NodeId,inputs:&BTreeMap<String,Shape>,formula:Option<&ddonirang_lang::Formula>)->Result<Shape,String> {
        self.formula_sources.push(FormulaSource {
            site, inputs: inputs.clone(),
            body: formula.map(|formula| if crate::ddn_runtime::formula_exponents(formula).is_some() {
                crate::ddn_runtime::formula_arithmetic(formula)
            } else { crate::ddn_runtime::FormulaArithmetic::Other }),
            exponents: formula.and_then(crate::ddn_runtime::formula_exponents).unwrap_or_default(),
        });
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

    #[inline(never)]
    fn project_infix_expression(
        &mut self, scope_id: NodeId, scope: &mut Scope, expression: &Expr,
    ) -> Result<std::ops::ControlFlow<Shape, Shape>, String> {
        let shape = match &expression.kind {
            ExprKind::Infix { left: left_expr, op, right: right_expr } => {
                let child_ids = (left_expr.id, right_expr.id);
                let left = self.expression(scope_id, scope, left_expr)?;
                let right = self.expression(scope_id, scope, right_expr)?;
                let degree = |shape: &Shape| matches!(shape, Shape::Declared(TypeRef::Named(name)) if name == "도");
                if degree(&left) || degree(&right) {
                    let shape = match op.as_str() {
                        "-" if expression.source_negated_operand().is_some() && degree(&right) => right,
                        "+" | "-" if degree(&left) && degree(&right) => left,
                        "==" | "!=" if degree(&left) && degree(&right) =>
                            self.declared(&TypeRef::Named("참거짓".into()), expression.id)?,
                        _ => {
                            let has_radian = [&left, &right].iter().any(|shape| matches!(shape,
                                Shape::Unit(dim) | Shape::ExactUnit(dim) | Shape::Binary64Unit(dim)
                                    if *dim == ddonirang_core::UnitDim::ANGLE));
                            return Err(self.failure(expression.id, degree_infix_advice(op, has_radian)));
                        }
                    };
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                // An unresolved operand is refused below. Read its known
                // element supply only where that refusal would have happened.
                let (left,right) = {
                    let unit=|shape:&Shape|matches!(shape,Shape::Unit(_)|Shape::ExactUnit(_)|Shape::Binary64Unit(_));
                    let arithmetic=matches!(op.as_str(),"+"|"-"|"*"|"/") && !unit(&left) && !unit(&right);
                    let ordered=matches!(op.as_str(),"=="|"!="|"<"|"<="|">"|">=");
                    let numeric=|shape:&Shape|matches!(shape,Shape::Numeric(_)|Shape::DeferredSelection{..}|Shape::SelectionCandidates(_))
                        || self.exact_quantity_dimension(shape).is_some();
                    let (read_left,read_right)=(arithmetic||ordered&&numeric(&right),arithmetic||ordered&&numeric(&left));
                    (if read_left {self.supplied_operand(left)} else {left},if read_right {self.supplied_operand(right)} else {right})
                };
                if op == "*" && self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && (matches!(left, Shape::Tuple(_)) || matches!(right, Shape::Tuple(_)))
                {
                    let result = self.vector_scale(&left, &right, expression.id)?;
                    self.shapes.insert(expression.id, result.clone());
                    return Ok(std::ops::ControlFlow::Break(result));
                }
                // A name declared 수 reads the 정확수 beside it as 수 at this place.
                let (left,right) = if matches!(op.as_str(), "+" | "-" | "*" | "/" | "==" | "!=" | "<" | "<=" | ">" | ">=") {
                    let approximate=[&left,&right].map(|shape|self.shape_kind(shape)==Some(NumericKind::Approximate));
                    (if approximate[1] {self.read_exact_as_approximate(left,child_ids.0)?} else {left},
                     if approximate[0] {self.read_exact_as_approximate(right,child_ids.1)?} else {right})
                } else {(left,right)};
                // A selected 정확수 beside a direct one is decided after every source is known.
                let deferred_exact = matches!(op.as_str(), "+" | "-" | "*" | "/" | "==" | "!=" | "<" | "<=" | ">" | ">=") && [&left, &right].iter().any(|shape|
                    matches!(shape, Shape::BagElement(_) | Shape::BagOperation(_) | Shape::DeferredSelection { .. }));
                let unit_power = if op == "^" {
                    match &left {
                        Shape::ExactUnit(dim) => Some(*dim),
                        _ => self.exact_quantity_dimension(&left).filter(|dim| !dim.is_dimensionless()),
                    }
                } else { None };
                if let Some(dim) = unit_power {
                    let right = self.consume_conditional(right, expression.id)?;
                    let Shape::Numeric(exponent) = right else {
                        return Err(self.failure(child_ids.1, "단위량의 지수는 단위 없는 바른수여야 합니다"));
                    };
                    self.graph.require(exponent, NumericKind::Integer, child_ids.1)
                        .map_err(|error| format!("{error} {POWER_EXPONENT_IS_FRACTION}"))?;
                    let power = Self::unit_power_exponent(right_expr, 64)
                        .filter(|value| *value >= 0)
                        .ok_or_else(|| self.failure(child_ids.1, "단위량의 지수는 차원을 미리 정할 수 있는 0 이상의 바른수 상수식이어야 합니다"))?;
                    let result = dim.checked_whole_power(power)
                        .ok_or_else(|| self.failure(expression.id, "단위 차원 지수 범위를 넘었습니다"))?;
                    if matches!(left, Shape::ExactUnit(_)) {
                        if result.is_dimensionless() {
                            self.declared(&NumericKind::Rational.type_ref(), expression.id)?
                        } else { Shape::ExactUnit(result) }
                    } else { self.exact_result(result, expression.id)? }
                } else if !deferred_exact && (self.exact_quantity_dimension(&left).is_some() || self.exact_quantity_dimension(&right).is_some()) {
                    let left = if self.exact_quantity_dimension(&left).is_none() { self.consume_conditional(left, expression.id)? } else { left };
                    let right = if self.exact_quantity_dimension(&right).is_none() { self.consume_conditional(right, expression.id)? } else { right };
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
                    } else if matches!(op.as_str(), "+" | "-" | "*" | "/" | "%") {
                        self.exact_result(dimension, expression.id)?
                    } else {
                        return Err(self.failure(expression.id, "이 정확수 연산은 아직 정의되지 않았습니다"));
                    }
                } else if op == "^" {
                    let left = self.consume_conditional(left, expression.id)?;
                    let right = self.consume_conditional(right, expression.id)?;
                    let (Shape::Numeric(base), Shape::Numeric(exponent)) = (&left, &right) else {
                        if matches!(&left, Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_)) {
                            return Err(self.failure(expression.id,
                                &unit_power_advice(&self.program.origin.source, left_expr, right_expr)));
                        }
                        return Err(self.failure(expression.id, "거듭제곱은 단위 없는 정확한 수와 바른수 지수가 필요합니다"));
                    };
                    self.graph.restrict(*base, NumericKind::Integer.bit() | NumericKind::Rational.bit(), child_ids.0)?;
                    // v25.169.0: `^` returns 나눔수 even for whole operands, so `2 ^ (3 ^ 2)` meets a fraction here.
                    self.graph.require(*exponent, NumericKind::Integer, child_ids.1)
                        .map_err(|error| format!("{error} {POWER_EXPONENT_IS_FRACTION}"))?;
                    let result = self.graph.variable(DefaultPreference::IntegerDivision);
                    self.graph.require(result, NumericKind::Rational, expression.id)?;
                    Shape::Numeric(result)
                } else if matches!(op.as_str(), "+" | "-" | "*" | "/") {
                    if matches!(left,Shape::BagElement(_)|Shape::BagOperation(_)) || matches!(right,Shape::BagElement(_)|Shape::BagOperation(_))
                        || matches!(left,Shape::DeferredSelection{..}) && !self.direct_numeric_position(&left)
                        || matches!(right,Shape::DeferredSelection{..}) && !self.direct_numeric_position(&right) {
                        let index=self.bags.operations.len();
                        self.bags.operations.push(BagOperation{left,right,op:op.clone(),site:expression.id,sites:[child_ids.0,child_ids.1],
                            literals:[self.literal_trees.contains(&child_ids.0),self.literal_trees.contains(&child_ids.1)],
                            fractions:[literal_tree_is_fraction(left_expr),literal_tree_is_fraction(right_expr)]});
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
                                // A fraction is never a whole-number carrier,
                                // whatever a later use of its name expects.
                                if literal_tree_is_fraction(expression) {
                                    self.graph.restrict(*a, !NumericKind::Integer.bit(), expression.id)?;
                                }
                            }
                            left
                        } else {
                            // An issued operand's unique expectation is given
                            // to raw literal trees, not recovered from values.
                            // RD083's issued integer widening is not a reason
                            // to default these unissued literals to integers.
                            if self.literal_trees.contains(&child_ids.0) {
                                if let Some(kind) = self.graph.explicit_kind(*b).filter(|kind| *kind != NumericKind::Binary64) { self.graph.require(*a, kind.for_literal(literal_tree_is_fraction(left_expr)), child_ids.0)?; }
                            }
                            if self.literal_trees.contains(&child_ids.1) {
                                if let Some(kind) = self.graph.explicit_kind(*a).filter(|kind| *kind != NumericKind::Binary64) { self.graph.require(*b, kind.for_literal(literal_tree_is_fraction(right_expr)), child_ids.1)?; }
                            }
                            let result=self.graph.operation(*a,*b,op,expression.id);
                            // Every arithmetic signature accepting a binary64 operand
                            // issues binary64, even when the integer is still pending.
                            if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                                && [*a, *b].iter().any(|side| self.graph.explicit_kind(*side) == Some(NumericKind::Binary64)) {
                                self.graph.require(result, NumericKind::Binary64, expression.id)?;
                                self.issued_numeric_variables.insert(result.0);
                            }
                            if [a,b].iter().any(|side|self.element_values.contains(&side.0)) {self.element_values.insert(result.0);}
                            // Whole-number arithmetic on a range element widens as the element does.
                            if op != "/" && [a, b].iter().any(|side| self.reads_range_element(**side)) && [a, b].iter()
                                .all(|side| self.reads_range_element(**side) || self.graph.explicit_kind(**side) == Some(NumericKind::Integer)) {
                                self.range_reads.push(result);
                            }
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
                        match self.formula_answer_hint(&[&left,&right]) {
                            Some(hint)=>self.failure(expression.id, hint),
                            None => {
                                let optional = [(left_expr.as_ref(), &left), (right_expr.as_ref(), &right)]
                                    .into_iter().find_map(|(operand, shape)| {
                                        let ExprKind::Call { func, .. } = &operand.kind else { return None };
                                        if !matches!(shape, Shape::Unknown(_) | Shape::OptionalCollectionElement(_))
                                            || scope.contains_key(func) || self.callables.contains_key(func) {
                                            return None;
                                        }
                                        let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                                        if self.callables.contains_key(canonical)
                                            || !matches!(canonical, "첫번째" | "마지막" | "묶음값" | "숫자로") {
                                            return None;
                                        }
                                        if matches!(canonical, "첫번째" | "마지막") {
                                            return Some(self.optional_selection_failure(expression.id));
                                        }
                                        Some(self.located_source_failure(expression.id, "E_TYPE_MISMATCH", format!(
                                            "E_TYPE_MISMATCH: `{func}`의 답은 없음일 수 있습니다. 먼저 값이 있는지 확인하세요. 값이 수라면 `(값) 나눔수로`로 바꾼 뒤 함께 셈하세요."
                                        )))
                                    });
                                optional.or_else(|| self.arithmetic_type_failure(expression.id, op, &left, &right))
                                    .unwrap_or_else(|| self.failure(expression.id, &format!(
                                        "두 값으로 어떤 셈을 할 수 있는지 정할 수 없습니다 (왼쪽: {}, 오른쪽: {})",
                                        self.source_shape_label(&left), self.source_shape_label(&right)
                                    )))
                            }
                        })); }
                    }
                } else if op == "%" {
                    // An element taken from a range or a collection is read here first.
                    let (left, right) = if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                        (self.consume_conditional(left, child_ids.0)?, self.consume_conditional(right, child_ids.1)?)
                    } else { (left, right) };
                    // A root whose radicand settles later decides the literal beside it.
                    let root = |shape: &Shape| matches!(shape, Shape::Numeric(variable) if self.graph.explicit_kind(*variable).is_none()
                        && self.graph.components[self.graph.root(*variable)].preference == DefaultPreference::Root);
                    let remainder_of_root = match (&left, &right) {
                        (Shape::Numeric(a), Shape::Numeric(b))
                            if root(&left) && self.literal_trees.contains(&child_ids.1)
                                || root(&right) && self.literal_trees.contains(&child_ids.0) => Some((*a, *b)),
                        _ => None,
                    };
                    let operands = [left_expr.as_ref(), right_expr.as_ref()].map(|operand| {
                        operand.source_negated_operand().unwrap_or(operand)
                    });
                    match (&left, &right) {
                        _ if remainder_of_root.is_some() => {
                            let (a, b) = remainder_of_root.expect("root beside a literal");
                            self.graph.same(a, b)?;
                            Shape::Numeric(a)
                        }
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
                            // The remainder is a new 바른수, not another name for the left side.
                            let result = self.graph.variable(DefaultPreference::Integer);
                            self.graph.require(result, NumericKind::Integer, expression.id)?;
                            self.issued_numeric_variables.insert(result.0);
                            Shape::Numeric(result)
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
                    // 서로 다른 이름씨의 같음은 거짓 그대로다. 검사가 안내할 자리만 적어 둔다.
                    if let (true, Shape::Declared(TypeRef::Named(a)), Shape::Declared(TypeRef::Named(b))) = (matches!(op.as_str(), "==" | "!="), &left, &right) {
                        if a != b && self.nominal_fields.contains_key(a) && self.nominal_fields.contains_key(b) {
                            self.distinct_nominal_comparisons.push((expression.span, a.clone(), b.clone()));
                        }
                    }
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
                        self.bags.comparisons.push(BagOperation{left,right,op:op.clone(),site:expression.id,sites:[child_ids.0,child_ids.1],
                            literals:[self.literal_trees.contains(&child_ids.0),self.literal_trees.contains(&child_ids.1)],
                            fractions:[literal_tree_is_fraction(left_expr),literal_tree_is_fraction(right_expr)]});
                    } else if !matches!(left,Shape::Bag(_)|Shape::BagDraw(_)) && !matches!(right,Shape::Bag(_)|Shape::BagDraw(_)) {
                    let scalar=|shape:&Shape|matches!(shape,Shape::Numeric(_)|Shape::ConditionalScalar{..}|Shape::SelectionCandidates(_));
                    let (left,right)=if scalar(&left) && scalar(&right) {
                        (self.consume_conditional(left,expression.id)?,self.consume_conditional(right,expression.id)?)
                    } else {(left,right)};
                    let fractions=[literal_tree_is_fraction(left_expr),literal_tree_is_fraction(right_expr)];
                    if !self.separate_comparison(&left,&right,[child_ids.0,child_ids.1],fractions,expression.id) {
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
                    }
                    Shape::Declared(TypeRef::Named("참거짓".into()))
                } else if matches!(op.as_str(),"relation_eq"|"=:=") && matches!((&left,&right),(Shape::MathFormula,Shape::MathFormula)) {
                    Shape::EquationRelation
                } else { Shape::Unknown(expression.id) }
            }
            _ => unreachable!("only the selected form reaches this projection"),
        };
        Ok(std::ops::ControlFlow::Continue(shape))
    }

    #[inline(never)]
    fn project_field_expression(
        &mut self, scope_id: NodeId, scope: &mut Scope, expression: &Expr,
    ) -> Result<std::ops::ControlFlow<Shape, Shape>, String> {
        let shape = match &expression.kind {
            ExprKind::FieldAccess { target, field, .. } => {
                self.storage_reads.insert(expression.id, StorageReadSource {
                    target: target.id, variable: matches!(target.kind, ExprKind::Var(_)),
                    selector: StorageReadSelector::Field(field.clone()),
                });
                let target = self.expression(scope_id, scope, target)?;
                if matches!(&target,Shape::EquationRelation) && matches!(field.as_str(),"왼쪽"|"오른쪽") {
                    self.shapes.insert(expression.id,Shape::MathFormula);
                    return Ok(std::ops::ControlFlow::Break(Shape::MathFormula));
                } else if matches!(&target,Shape::EquationSolution) && field=="값" {
                    self.shapes.insert(expression.id,Shape::EquationAnswer);
                    return Ok(std::ops::ControlFlow::Break(Shape::EquationAnswer));
                } else if matches!(&target,Shape::EquationSolution) && matches!(field.as_str(),"왼쪽입력"|"오른쪽입력") {
                    self.shapes.insert(expression.id,Shape::EquationInputs);
                    return Ok(std::ops::ControlFlow::Break(Shape::EquationInputs));
                } else if field == "분해비트수" && self.shape_kind(&target) == Some(NumericKind::Factor) {
                    let shape = self.declared(&TypeRef::Named("바른수".into()), expression.id)?;
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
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
                        return Ok(std::ops::ControlFlow::Break(shape));
                    }
                }
                if let Shape::BagDraw(owner)=target {
                    let shape=match field.as_str() {"값"=>Shape::BagElement(owner),"가방"=>Shape::Bag(owner),_=>Shape::Unknown(expression.id)};
                    self.shapes.insert(expression.id,shape.clone());return Ok(std::ops::ControlFlow::Break(shape));
                }
                // A source Pack already carries independently analyzed field
                // expressions (also used by formula injection). Project only
                // from that actual receiver fact, never a runtime map or a
                // global name that happens to spell the same field.
                if let Shape::FormulaInjection(fields)=&target {
                    let shape=fields.get(field).cloned().unwrap_or(Shape::Unknown(expression.id));
                    self.shapes.insert(expression.id,shape.clone());return Ok(std::ops::ControlFlow::Break(shape));
                }
                // The field's declaration supplies its type. Neither the
                // field spelling alone nor an evaluated Pack is an owner.
                // Anonymous records in a collection carry the shapes of their
                // original field expressions. Never look up the field as a name.
                let sources = match &target {
                    Shape::SelectionCandidates(items) => Some(items.to_vec()),
                    Shape::DeferredSelection { target, index } =>
                        self.source_selections(target, *index, &mut BTreeSet::new()),
                    _ => None,
                };
                if let Some(sources) = sources {
                    let projected = sources.iter().map(|item| match item {
                        Shape::FormulaInjection(fields) => fields.get(field).cloned(),
                        _ => None,
                    }).collect::<Option<Vec<_>>>();
                    if let Some(mut fields) = projected.filter(|fields| !fields.is_empty()) {
                        let homogeneous_unit = fields.iter().all(|field| match (&fields[0], field) {
                            (Shape::Unit(a), Shape::Unit(b))
                            | (Shape::ExactUnit(a), Shape::ExactUnit(b))
                            | (Shape::Binary64Unit(a), Shape::Binary64Unit(b)) => a == b,
                            _ => false,
                        });
                        let shape = if fields.len() == 1 || homogeneous_unit {
                            fields.pop().expect("nonempty selected fields")
                        } else {
                            Shape::SelectionCandidates(fields.into())
                        };
                        self.shapes.insert(expression.id, shape.clone());
                        return Ok(std::ops::ControlFlow::Break(shape));
                    }
                }
                if let Some((owner_type, field_type)) = self.selected_nominal_field(&target, field) {
                    self.selection_equalities.push((expression.id, target.clone(), Shape::Declared(owner_type)));
                    let shape = self.declared(&field_type, expression.id)?;
                    self.selected_nominal_field_sites.insert(expression.id);
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                if let Shape::Declared(TypeRef::Named(owner)) = &target {
                    if let Some(fields) = self.records.get(owner).or_else(|| self.nominal_fields.get(owner)) {
                        if !fields.contains_key(field) && field.strip_suffix('에').is_some_and(|base| fields.contains_key(base)) {
                            let position = self.source_position_label(expression.id);
                            return Err(self.located_source_failure(expression.id, "E_FIELD_MISSING",
                                format!("E_FIELD_MISSING: 묶음에 `{field}` 필드가 없습니다. 칸 이름 뒤의 조사는 띄거나 소괄호로 묶으세요.{position}")));
                        }
                    }
                }
                // Inferred list elements may be deferred. Only recover a unit
                // from one proved record owner, never from the spelling alone.
                let candidates = match &target {
                    Shape::DeferredSelection { target, index } =>
                        self.source_selections(target, *index, &mut BTreeSet::new()),
                    Shape::SelectionCandidates(items) => Some(items.to_vec()),
                    Shape::BagElement(owner) =>
                        self.source_selections(&Shape::BagPreview(*owner), None, &mut BTreeSet::new()),
                    _ => None,
                };
                if let Some(items) = candidates {
                    if let Some(Shape::Declared(TypeRef::Named(owner))) = items.first() {
                        if items.iter().all(|item| matches!(item, Shape::Declared(TypeRef::Named(name)) if name == owner)) {
                            if let Some(shape @ Shape::ExactUnit(_)) = self.records.get(owner)
                                .or_else(|| self.nominal_fields.get(owner))
                                .and_then(|fields| fields.get(field)).and_then(declared_unit_shape) {
                                self.selection_equalities.push((expression.id, target.clone(), items[0].clone()));
                                self.shapes.insert(expression.id, shape.clone());
                                return Ok(std::ops::ControlFlow::Break(shape));
                            }
                        }
                    }
                }
                let supplied=match self.supplied(&target) {
                    Some((SupplyRole::Element,owner))=>Some(owner),
                    None if matches!(target,Shape::DeferredSelection{..})=>{
                        self.supply(expression.id,SupplyRole::Element,vec![Shape::Collection(vec![target.clone()].into())]);
                        self.supplies.get(&expression.id).map(|(_,owner)|*owner)
                    }
                    _=>None,
                };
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
                                        self.shapes.insert(expression.id, shape.clone()); return Ok(std::ops::ControlFlow::Break(shape));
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
                else if let Some(owner) = supplied {
                    self.supply(expression.id,SupplyRole::Element,vec![Shape::Collection(vec![Shape::SuppliedField{owner,field:field.clone()}].into())])
                } else { Shape::Unknown(expression.id) }
            }
            _ => unreachable!("only the selected form reaches this projection"),
        };
        Ok(std::ops::ControlFlow::Continue(shape))
    }

    // A callable can recurse through another expression. Do not reserve the
    // space for non-call forms on every such level.
    #[inline(never)]
    fn project_non_call_expression(
        &mut self, scope_id: NodeId, scope: &mut Scope, expression: &Expr,
    ) -> Result<std::ops::ControlFlow<Shape, Shape>, String> {
        let shape = match &expression.kind {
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
                // Too wide for the fixed grid, but every exact kind can hold it.
                self.graph.restrict(variable, NumericKind::Integer.bit() | NumericKind::Rational.bit() | NumericKind::Exact.bit(), expression.id)?;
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
                if self.fraction_literals.contains(&expression.id) { self.graph.require(variable, NumericKind::Rational, expression.id)?; }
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
                // A callee's own binding is not the result place of a waiting caller.
                && !scope.get(name).is_some_and(|(owner,_)|self.callable_globals.get(name).is_none_or(|(global,_)|global!=owner))
                && (seed.result_type.is_some() || matches!(seed.seed_kind,ddonirang_lang::SeedKind::ValueFunc))) => {
                return Err(self.located_source_failure(expression.id, "E_RESULTPLACE_READ_FORBIDDEN",
                    format!("E_RESULTPLACE_READ_FORBIDDEN: '{}' 결과 자리는 쓰기 전용입니다", name)));
            }
            ExprKind::Var(name) => {
                if let Some((owner,shape))=scope.get(name).or_else(||self.callable_globals.get(name)).cloned(){
                    if matches!(shape, Shape::Unjoined) {
                        return Err(format!("E_CHECK_UNKNOWN_NAME: 정의되지 않은 이름입니다: {name} ({})",
                            crate::branch_names::advice(crate::branch_names::InnerPlace::Branch)));
                    }
                    if let Shape::Numeric(variable)=&shape {
                        if self.split_slots.contains(name) && owner.declaration!=self.program.id && !self.lexical_locals.contains(&owner) {self.split_reads.push((expression.id,*variable));}
                    }
                    let resolved=(owner.scope,owner.declaration);
                    self.source_capture_reads.entry(expression.id).and_modify(|previous|{if *previous!=Some(resolved){*previous=None;}}).or_insert(Some(resolved));
                    if self.selected_nominal_field_bindings.contains(&owner) {
                        self.selected_nominal_field_sites.insert(expression.id);
                    }
                    shape
                }else{match name.as_str(){
                    "참"|"거짓"=>Shape::Declared(TypeRef::Named("참거짓".into())),
                    "없음"=>Shape::Declared(TypeRef::Named("없음".into())),
                    _=>{self.unresolved_names.insert(expression.id,name.clone());Shape::Unknown(expression.id)},
                }}
            },
            ExprKind::Infix { .. } => return self.project_infix_expression(scope_id, scope, expression),
            ExprKind::TupleConstructor { elements } | ExprKind::CollectionConstructor { elements } => {
                self.sequence_sources.entry(expression.id).or_insert_with(|| (
                    matches!(expression.kind, ExprKind::TupleConstructor { .. }),
                    elements.iter().map(|expr| (expr.id, matches!(expr.kind, ExprKind::Var(_)))).collect(),
                ));
                let mut values = elements.iter().map(|expr| self.expression(scope_id, scope, expr)).collect::<Result<Vec<_>, _>>()?;
                if matches!(expression.kind, ExprKind::CollectionConstructor { .. }) {
                    self.written_collections.push((expression.id, elements.iter().map(|element| element.id).collect()));
                    let sites = elements.iter().map(|expr| expr.id).collect::<Vec<_>>();
                    let mut families = (false, false);
                    for (item, site) in values.iter().zip(&sites) {
                        let next = self.collection_families(&Shape::Collection(vec![item.clone()].into()));
                        self.check_collection_mix(families, next, *site)?;
                        families = (families.0 || next.0, families.1 || next.1);
                    }
                    self.settle_exact_siblings(&mut values, &sites)?;
                }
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
                    match self.select_supplied(&target,expression.id) {Some(shape)=>shape,None=>self.select_one(target,selected,expression.id)?}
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
                        (Shape::Unknown(_),ddonirang_lang::TensorAxisSelector::Index(_)) if self.supplied(&target).is_some()=>
                            self.select_supplied(&target,expression.id).expect("known selection supply"),
                        (_,ddonirang_lang::TensorAxisSelector::Index(index))=>self.select_one(target.clone(),crate::source_analysis::static_tuple_index(index,self.program.source_epoch),expression.id)?,
                        (Shape::Tuple(items), ddonirang_lang::TensorAxisSelector::Range { start, end }) =>
                            usize::try_from(*start).ok().zip(usize::try_from(*end).ok()).and_then(|(start,end)|items.get(start..end)).map(|items|Shape::Tuple(Arc::from(items))).unwrap_or(Shape::Unknown(expression.id)),
                        (Shape::Collection(items), ddonirang_lang::TensorAxisSelector::Range { start, end }) => {
                            let slice=usize::try_from(*start).ok().zip(usize::try_from(*end).ok())
                                .and_then(|(start,end)|items.get(start..end))
                                .ok_or_else(||self.charim_range_failure(expression.id, items.len()))?;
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
                        free.extend(crate::source_analysis::applied_free_names(body,&bound,|_,name|Self::held_function(scope,name).is_some()).unwrap_or_default());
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
                if matches!(prior,Shape::FormulaResult(_)) || matches!(prior,Shape::Unknown(site)
                    if self.formula_sources.iter().any(|source|source.site==site)) {prior}else{Shape::Unknown(expression.id)}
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
            ExprKind::FormulaEval { inject, formula, .. } => {
                let mut inputs=BTreeMap::new();
                for (name,value) in inject {inputs.insert(name.clone(),self.expression(scope_id,scope,value)?);}
                self.formula_result(expression.id,&inputs,Some(formula))?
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
            ExprKind::FieldAccess { .. } => return self.project_field_expression(scope_id, scope, expression),
            ExprKind::Suffix { value: target, at:ddonirang_lang::AtSuffix::Unit(symbol) }=>{
                let mut input = self.expression(scope_id,scope,target)?;
                if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                    // A map lookup supplies its element through a passive bag.
                    // Read that supply here, as for an ordinary arithmetic operand.
                    if let Some(element) = self.use_supply(&input, SupplyRole::Element) {
                        self.shapes.insert(target.id, element.clone());
                        input = element;
                    }
                }
                if symbol == "도" && self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                    let shape = Shape::Declared(TypeRef::Named("도".into()));
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                let exact = matches!(input, Shape::ExactUnit(_))
                    || matches!(input, Shape::Numeric(variable)
                        if self.graph.explicit_kind(variable) == Some(NumericKind::Rational))
                    || (self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && matches!(self.finish_shape(&input).as_ref().and_then(NumericKind::from_type),
                            Some(NumericKind::Integer | NumericKind::Rational)));
                match ddonirang_core::units::unit_literal_dim(symbol) {
                    Some(dim) if self.exact_quantity_dimension(&input).is_some() => {
                        let previous = self.exact_quantity_dimension(&input).unwrap();
                        if !previous.is_dimensionless() && previous != dim { return Err(self.failure(expression.id, "정확수의 단위 차원이 다릅니다")); }
                        self.exact_result(dim, expression.id)?
                    }
                    Some(dim) if exact => Shape::ExactUnit(dim),
                    Some(dim) => Shape::Unit(dim),
                    None => Shape::Unknown(expression.id),
                }
            }
            // 연구92: both sides are checked, and they must agree on one kind and unit.
            ExprKind::Choice { condition, then_value, else_value } => {
                self.expression(scope_id, scope, condition)?;
                let chosen = self.expression(scope_id, scope, then_value)?;
                let other = self.expression(scope_id, scope, else_value)?;
                self.choice_sides_agree(&chosen, then_value, &other, else_value, expression.id)?;
                self.same_shape(&chosen, &other, expression.id)?;
                chosen
            }
            ExprKind::Suffix { value: target, .. }
            | ExprKind::Eval { thunk: target, .. } | ExprKind::Nuance { expr: target, .. } => {
                self.expression(scope_id, scope, target)?; Shape::Unknown(expression.id)
            }
            _ => Shape::Unknown(expression.id),
        };
        Ok(std::ops::ControlFlow::Continue(shape))
    }

    fn expression(&mut self, scope_id: NodeId, scope: &mut Scope, expression: &Expr) -> Result<Shape, String> {
        // F5-GA[EXPRESSION-SLOTS]: actuals is an unfiltered map of args; successful role resolution returns original arg indices, and local arity guards precede fixed indexing.
        self.source_sites.insert(expression.id,expression.span);
        if let Some(shape)=self.shapes.get(&expression.id) {return Ok(shape.clone());}
        if let ExprKind::Call { func, .. } = &expression.kind {
            if self.is_resultless_movement(scope, func) {
                self.resultless_movements.insert(expression.id);
            }
        }
        self.require_child_results(scope_id, scope, expression)?;
        match crate::function_call_graph::builtin_call(self.program,expression,|name|scope.contains_key(name)) {
            Some(Ok(())) => { self.pure_builtin_calls.insert(expression.id); }
            Some(Err(reason)) => { self.effect_builtin_calls.insert(expression.id,reason); }
            None => {}
        }
        let shape = if let Some(operand) = expression.source_negated_operand() {
            self.expression(scope_id, scope, operand)?
        } else { match &expression.kind {
            ExprKind::Call { args, func } if func == ddonirang_lang::ast::EXACT_SQRT_FORM => {
                let [arg] = args.as_slice() else { return Err(self.failure(expression.id, "정확 제곱근은 값 하나를 받습니다")); };
                let input = self.expression(scope_id, scope, &arg.expr)?;
                let input_dim = self.exact_operand_dimension(&input, arg.expr.id)?;
                let dimension = input_dim.sqrt().ok_or_else(|| self.failure(arg.expr.id, "단위 차원의 제곱근 지수가 정수가 아닙니다"))?;
                self.exact_result(dimension, expression.id)?
            }
            ExprKind::Call { args, func } if func == ddonirang_lang::ast::INTEGER_CONVERSION_FORM => {
                let [arg] = args.as_slice() else { return Err(self.failure(expression.id, "바른수로 변환에는 값 하나가 필요합니다")); };
                let input = self.expression(scope_id, scope, &arg.expr)?;
                match input {
                    Shape::Numeric(variable) => { self.graph.restrict(variable, NumericKind::Integer.bit() | NumericKind::Rational.bit() | NumericKind::Exact.bit(), arg.expr.id)?; }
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
                if !scope.contains_key(func) && matches!(crate::work_cost::builtin_work_cost_rule(
                    ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)), Ok(None)) {
                    self.unmade_calls.insert(expression.id, func.clone());
                }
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
                if self.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
                    if let Some(kind)=Self::held_function(scope,func) {
                        // A named body does not see a root `:=` value, whatever its kind.
                        if !self.active_callables.is_empty() && scope.get(func).is_some_and(|(owner,_)|owner.scope==self.program.id) {
                            return Err(self.located_source_failure(expression.id,"E_CHECK_UNKNOWN_NAME",
                                format!("E_CHECK_UNKNOWN_NAME: 이 정의에서 바깥 실행값 '{func}'{particle} 직접 부를 수 없습니다. 정의 안에서 정하거나 핀으로 넘기세요",
                                    particle = ddonirang_lang::name_particle(&func, "을"))));
                        }
                        return self.apply_held_function(scope_id,scope,expression,func,args,kind).map(std::ops::ControlFlow::Break);
                    }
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
                }else{
                    let function=crate::function_call_graph::named_builtin_function(self.program,expression,|name|scope.contains_key(name)||self.callable_globals.contains_key(name))
                        .map_err(|message|self.located_source_failure(expression.id,"E_CHECK_FUNCTION_SOURCE",format!("E_CHECK_FUNCTION_SOURCE: {message}")))?;
                    let order=crate::function_call_graph::sort_number_order(self.program,expression,|name|scope.contains_key(name)||self.callable_globals.contains_key(name));
                    if let Some(order)=order{self.sort_number_orders.insert(expression.id,order);self.sort_order_names.insert(args[order.0].expr.id);}
                    let mut actuals=Vec::with_capacity(args.len());
                    for (index,arg) in args.iter().enumerate(){
                        actuals.push(match &function{
                            _ if order.is_some_and(|(slot,_)|slot==index)=>{
                                let number=TypeRef::Named("수".into());
                                Shape::Declared(TypeRef::Function{params:vec![number.clone()],result:Box::new(number)})
                            },
                            Some((slot,kind)) if *slot==index=>{
                                self.named_function_arguments.insert(arg.expr.id,kind.clone());
                                self.expression_expected(scope_id,scope,&arg.expr,kind)?
                            },
                            _=>self.expression(scope_id,scope,&arg.expr)?,
                        });
                    }
                    actuals
                };
                let named_order=named_builtin_order.as_ref().is_some_and(|order|order.iter().enumerate().all(|(slot,index)|slot==*index));
                let index_slot = named_builtin_order.as_ref().and_then(|order| order.get(1).copied()).unwrap_or(1);
                let actuals = if let Some(order) = named_builtin_order {
                    order.into_iter().map(|index| actuals[index].clone()).collect::<Vec<_>>()
                } else { actuals };
                if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && builtin_name == ddonirang_lang::stdlib::builtin_registry::차림_값
                    && !scope.contains_key(func) && !scope.contains_key(builtin_name)
                    && !self.callables.contains_key(func) && !self.callables.contains_key(builtin_name)
                    && !self.program.origin.authored_call_candidates.contains_key(&expression.id) {
                    if let ([_, _], [collection, number]) = (args.as_slice(), actuals.as_slice()) {
                        if let Some(slot) = args.get(index_slot).map(|_| index_slot) {
                            let position = &args[slot].expr;
                            if Self::integer_selection_target(collection) {
                                self.require_integer_index(collection, number, position)?;
                            }
                            let selected = crate::source_analysis::static_tuple_index(position, self.program.source_epoch);
                            let shape = match self.select_supplied(collection, expression.id) {
                                Some(shape) => shape,
                                None => self.select_one(collection.clone(), selected, expression.id)?,
                            };
                            self.shapes.insert(expression.id, shape.clone());
                            return Ok(std::ops::ControlFlow::Break(shape));
                        }
                    }
                }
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
                        (D::Sujaro, Scheme::Optional(_), _) => Some(self.declared(&optional("수"), expression.id)?),
                        (D::Chajabogi, Scheme::Optional(_), _) => Some(self.declared(&optional("바른수"), expression.id)?),
                        (D::Majimak | D::Cheotbeonjje, Scheme::Optional(_), [collection]) => {
                            let index = args.first().and_then(|input| self.fixed_element_index(
                                scope_id, scope, &input.expr, *definition == D::Majimak));
                            Some(match index {
                                Some(index) => self.select_one(collection.clone(), Some(index), expression.id)?,
                                None => Shape::OptionalCollectionElement(Arc::new(collection.clone())),
                            })
                        },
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
                let candidate = builtin_candidate_name(self.program, expression.id, func);
                let builtin_selected = !scope.contains_key(func) && !scope.contains_key(candidate)
                    && self.disjoint_builtin(expression.id,func,candidate,args,&actuals);
                let canonical = if builtin_selected { candidate } else { canonical };
                if builtin_selected {
                    if self.source_calls.contains_key(&expression.id) {
                        return Err(self.failure(expression.id, "E_FUNCTION_CALL_CONTEXT: 같은 부름의 정의가 문맥마다 다릅니다"));
                    }
                    self.disjoint_builtin_calls.insert(expression.id);
                }
                let authored_owner=!builtin_selected && self.program.origin.authored_call_candidates.get(&expression.id).is_some_and(|candidates|!candidates.is_empty());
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
                if canonical=="정렬" && !authored_owner && !scope.contains_key(func) && !self.callables.contains_key(func) {
                    let by_number=self.sort_number_orders.contains_key(&expression.id);
                    if let Some(source)=actuals.first().filter(|_|actuals.len()==1||by_number) {
                        let elements=match self.collection_seed(source) {
                            Some(Shape::Declared(TypeRef::Applied{args,..}))=>args.into_iter().map(Shape::Declared).collect(),
                            Some(seed)=>self.source_selections(&seed,None,&mut BTreeSet::new()).unwrap_or_default(),
                            None=>vec![],
                        };
                        if elements.iter().any(has_no_order_of_its_own) {
                            return Err(self.failure(expression.id,SORT_NEEDS_KEY));
                        }
                    }
                }
                if canonical=="바꾸기" && !scope.contains_key(func) && !self.callables.contains_key(func) {
                    if let [source,Shape::Declared(TypeRef::Function{params,result})]=actuals.as_slice() {
                        if params.len()!=1 {return Err(self.failure(expression.id,"차림 변환은 실제 입력 받는자리 하나가 필요합니다"));}
                        let input=self.declared(&params[0],expression.id)?;
                        // A list issued by another builtin is known by its supply.
                        let supplied=self.use_supply(source,SupplyRole::Collection);
                        let source=supplied.as_ref().unwrap_or(source);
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
                    if matches!(canonical, builtin::SIN | builtin::COS | builtin::TAN)
                        && matches!(actuals.as_slice(), [Shape::Declared(TypeRef::Named(name))] if name == "도")
                    {
                        // A dynamic angle may still produce a formula. Only a
                        // literal angle with a known coefficient issues 정확수.
                        let exact = match &args[0].expr.kind {
                            ExprKind::Suffix { value, at: ddonirang_lang::AtSuffix::Unit(symbol) }
                                if symbol == "도" => {
                                // Ordinary V25 integer tokens can already be ExactInteger.
                                // Use their source spelling, as for integer indices.
                                let angle = Self::literal_selection_position(value).or_else(|| match &value.kind {
                                    // A number immediately followed by @도 is parsed as
                                    // ExactDecimal even for an integer token. Its value,
                                    // not a rounded conversion or its spelling, decides.
                                    ExprKind::Literal(Literal::ExactDecimal { value, .. }
                                        | Literal::ExactInteger { value, .. }) if value.ratio().is_integer() =>
                                        i64::try_from(value.ratio().numer() % 360i32).ok(),
                                    ExprKind::Literal(Literal::Int(number)) => Some(*number),
                                    ExprKind::Literal(Literal::Fixed64(number)) if number.frac_part() == 0 =>
                                        Some(number.int_part()),
                                    _ => None,
                                });
                                angle.is_some_and(|number| {
                                    crate::ddn_runtime::degree_trig_coefficients(
                                        canonical, Some(number.rem_euclid(360) as u16),
                                    ).is_ok_and(|coefficients| coefficients.is_some())
                                })
                            }
                            _ => false,
                        };
                        let shape = if exact {
                            self.declared(&NumericKind::Exact.type_ref(), expression.id)?
                        } else {
                            self.degree_formula_sites.insert(expression.id);
                            Shape::Unknown(expression.id)
                        };
                        self.shapes.insert(expression.id, shape.clone());
                        return Ok(std::ops::ControlFlow::Break(shape));
                    }
                    // An element that is a square root is read here as its name is.
                    let mut actuals=actuals.clone();
                    if matches!(canonical,builtin::POWI|builtin::제곱) && self.program.source_epoch==ddonirang_lang::SourceEpoch::V25
                        && actuals.first().is_some_and(|base|self.reads_supplied_root(base)) {
                        actuals[0]=self.consume_conditional(actuals[0].clone(),args[0].expr.id)?;
                    }
                    // These read a root as sine does. A fraction still needs 셈수로.
                    if matches!(canonical,builtin::TAN|builtin::ASIN|builtin::ACOS|builtin::ATAN) && actuals.len()==1
                        && self.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
                        let actual=self.supplied_root_operand(actuals[0].clone());
                        actuals[0]=self.read_exact_as_approximate(actual,args[0].expr.id)?;
                    }
                    // A bound that is the name of an outer loop over whole numbers
                    // (`(ㄱ) 1..=3에 대해 { (ㄴ) 1..=ㄱ에 대해 … }`) is one numeric candidate.
                    if canonical==builtin::표준_범위 {
                        for actual in actuals.iter_mut() {
                            // Several candidates (`(ㄱ) 차림[1, 2, 3]에 대해`) stand for one
                            // whole number only when none of them is declared otherwise.
                            let single=match &*actual {
                                Shape::SelectionCandidates(items)=>match &items[..] {
                                    [Shape::Numeric(variable)]=>Some(*variable),
                                    [Shape::Numeric(first),rest @ ..] if rest.iter().all(|item|matches!(item,Shape::Numeric(_)))
                                        && items.iter().all(|item|matches!(item,Shape::Numeric(variable)
                                            if matches!(self.graph.explicit_kind(*variable),None|Some(NumericKind::Integer))))
                                        =>Some(*first),
                                    _=>None,
                                },
                                _=>None,
                            };
                            if let Some(variable)=single {*actual=Shape::Numeric(variable);}
                        }
                    }
                    let supplied=match (canonical,actuals.as_slice()) {
                        (builtin::표준_범위, [Shape::Numeric(start), Shape::Numeric(end), _])
                        | (builtin::표준_범위, [Shape::Numeric(start), _, Shape::Numeric(end), _])
                        | (builtin::표준_범위, [Shape::Numeric(start), Shape::Numeric(end), _, _, _]) => {
                            let element = self.range_element(*start, *end, expression.id)?;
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
                        (builtin::POWI,[Shape::Numeric(base),_]) | (builtin::제곱,[Shape::Numeric(base)])
                            if self.graph.explicit_kind(*base)==Some(NumericKind::Exact) =>
                                Some(self.declared(&NumericKind::Exact.type_ref(),expression.id)?),
                        // A square, or a nonnegative literal power, keeps the kind of its base.
                        // An undecided base shares its constraint with the result, as in `x * x`.
                        // Leave other exponent and numeric carriers to their existing contracts.
                        (builtin::POWI,[base,_]) | (builtin::제곱,[base])
                            if self.square_keeps_kind(base)
                                && (canonical == builtin::제곱
                                    || (args.iter().all(|arg| arg.resolved_pin.is_none() && arg.josa.is_none())
                                        && Self::literal_selection_position(&args[1].expr).is_some_and(|value| value >= 0))) =>
                            Some(base.clone()),
                        // These sealed transforms return a formula value, even when
                        // their exact rational coefficients are rendered as division.
                        (builtin::정리하기 | builtin::전개하기 | builtin::인수분해하기, [Shape::MathFormula])
                        | (builtin::미분하기 | builtin::적분하기, [Shape::MathFormula] | [Shape::MathFormula, _]) =>
                            Some(Shape::MathFormula),
                        ("방정식풀기",[Shape::EquationRelation])=>Some(Shape::EquationSolution),
                        ("다항식.풀기",[Shape::MathFormula,_])=>Some(Shape::EquationSolution),
                        ("풀기",[Shape::MathFormula,Shape::FormulaInjection(inputs)])=>{
                            let formula=match &args[0].expr.kind {ExprKind::Formula(formula)=>Some(formula),_=>None};
                            Some(self.formula_result(expression.id,inputs,formula)?)
                        },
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
                if canonical == "누른키들" && args.is_empty() && !scope.contains_key(func)
                    && !self.callables.contains_key(func)
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_some()) {
                    let shape = Shape::CollectionSlice(Arc::from([Shape::Declared(TypeRef::Named("글".into()))]));
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                if canonical == "입력사상.사건들" && args.is_empty() && !scope.contains_key(func)
                    && !self.callables.contains_key(func)
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_some()) {
                    let shape = Shape::CollectionSlice(Arc::from([Shape::InputEvent]));
                    self.shapes.insert(expression.id, shape.clone());
                    return Ok(std::ops::ControlFlow::Break(shape));
                }
                use ddonirang_lang::ordinary_callable::{resolve_scalar_math_callable,ScalarMathCallableOwner};
                let math_owner=if builtin_selected {
                    ddonirang_lang::ordinary_callable::scalar_math_builtin(canonical).map(ScalarMathCallableOwner::Builtin)
                } else { (!scope.contains_key(func)).then(||resolve_scalar_math_callable(self.program,func)).flatten() };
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
                let candidates = (ordinary && !builtin_selected).then(|| self.callables.get(func)).flatten();
                if let Some(candidates) = candidates {
                    if self.disjoint_builtin_calls.contains(&expression.id) {
                        return Err(self.failure(expression.id, "E_FUNCTION_CALL_CONTEXT: 같은 부름의 정의가 문맥마다 다릅니다"));
                    }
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
                        if pin.is_none() { return Err(self.failure(arg.id, "이 값을 어느 받는자리에 넣을지 정할 수 없습니다. 이름과 조사를 확인하세요")); }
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
                                    let message = summary.clone();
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
                    for arg in args { self.scene_literals(&arg.expr)?; }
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
                        let mut appended=(canonical=="추가").then(||roles[appended_value_role].clone());
                        let supplied=roles["차림"].clone();
                        let supplied=self.use_supply(&supplied,SupplyRole::Collection).unwrap_or(supplied);
                        let owner_index=if canonical=="추가" {owner.arg_for_role[appended_value_role]} else {0};
                        let items_of=supplied.clone();
                        let owner=match &supplied {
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
                        if let Some(value)=appended.take() {
                            let site=args[owner_index].expr.id;
                            let value=self.settle_appended(&items_of,value,site)?;
                            self.bags.nodes[root].seeds.push(Shape::Collection(vec![value].into()));
                        }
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
                    && (builtin_selected || (!self.callables.contains_key(func) && !self.callables.contains_key(canonical)))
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
                    if arity == 2 && actuals.len() == 1 {
                        self.exact_unit_collection_result(&actuals[0], expression.id)
                            .unwrap_or_else(|| Shape::ConditionalScalar {
                                site: expression.id, rule: ScalarResultRule::ListExtremum, args: actuals,
                            })
                    } else if actuals.len() == arity {
                        let actuals=actuals.into_iter().map(|actual|self.supplied_operand(actual)).collect::<Vec<_>>();
                        match actuals.as_slice() {
                            [first @ Shape::Unit(dim), rest @ ..] if rest.iter().all(|arg| matches!(arg, Shape::Unit(other) if other == dim)) => first.clone(),
                            [first @ Shape::ExactUnit(dim), rest @ ..] if rest.iter().all(|arg| matches!(arg, Shape::ExactUnit(other) if other == dim)) => first.clone(),
                            [first @ Shape::Binary64Unit(dim), rest @ ..] if rest.iter().all(|arg| matches!(arg, Shape::Binary64Unit(other) if other == dim)) => first.clone(),
                            _ => Shape::ConditionalScalar { site: expression.id, rule: ScalarResultRule::OrderedSelection, args: actuals },
                        }
                    } else { Shape::Unknown(expression.id) }
                } else if !scope.contains_key(func) && !authored_owner
                    && (builtin_selected || (!self.callables.contains_key(func) && !self.callables.contains_key(canonical)))
                    && matches!(canonical,"반올림"|"바닥"|"천장"|"절댓값"|"합계"|"보간.선형"|"보간.계단"|"분위수")
                    && crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule|rule.is_some()) {
                    // These registered implementations have a coarse `수` result
                    // signature. Supply only the result that the actual producer
                    // proves, without constraining an input from the consumer.
                    let actuals=if matches!(canonical,"합계"|"분위수") {
                        actuals.into_iter().map(|actual|self.use_supply(&actual,SupplyRole::Collection).unwrap_or(actual)).collect::<Vec<_>>()
                    }else{actuals.into_iter().map(|actual|self.supplied_operand(actual)).collect()};
                    // The root of a loop or 차림 element is decided later, but
                    // rounding it already gives a whole number.
                    let mut actuals=actuals;
                    if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25 && matches!(canonical,"반올림"|"바닥"|"천장") {
                        if let (Some(input),Some(arg))=(actuals.first().cloned(),args.first()) {
                            if self.reads_supplied_root(&input) {actuals[0]=self.consume_conditional(input,arg.expr.id)?;}
                        }
                    }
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
                        ("절댓값", [input @ (Shape::Unit(_) | Shape::ExactUnit(_) | Shape::Binary64Unit(_))]) => input.clone(),
                        ("절댓값", [input]) if self.exact_quantity_dimension(input).is_some() => input.clone(),
                        ("보간.선형", [input @ Shape::ExactUnit(dim), Shape::ExactUnit(end), Shape::Numeric(_)]) if dim == end => input.clone(),
                        ("보간.계단", [input @ (Shape::ExactUnit(dim) | Shape::Binary64Unit(dim)), end, _, _])
                            if matches!((input, end), (Shape::ExactUnit(_), Shape::ExactUnit(end)) | (Shape::Binary64Unit(_), Shape::Binary64Unit(end)) if dim == end) => input.clone(),
                        ("보간.선형", [_, _, _]) if named_order || args.iter().all(|arg| arg.resolved_pin.is_none()) =>
                            Shape::ConditionalScalar {site:expression.id,rule:ScalarResultRule::LinearInterpolation,args:actuals},
                        ("보간.계단", [_, _, _, _]) if named_order || args.iter().all(|arg| arg.resolved_pin.is_none()) =>
                            Shape::ConditionalScalar {site:expression.id,rule:ScalarResultRule::StepInterpolation,args:actuals},
                        ("분위수", [input, position, mode @ ..]) if mode.len() < 2 && (named_order || args.iter().all(|arg| arg.resolved_pin.is_none())) => {
                            let nearest = match args.get(2).map(|arg| &arg.expr.kind) {
                                None => Some(false),
                                Some(ExprKind::Literal(Literal::String(mode))) => match mode.trim() {
                                    "선형보간" => Some(false), "최근순위" => Some(true), _ => None,
                                },
                                _ => None,
                            };
                            match nearest {
                                Some(nearest) => Shape::ConditionalScalar {site:expression.id,rule:ScalarResultRule::Quantile { nearest },args:vec![input.clone(), position.clone()]},
                                None => Shape::Unknown(expression.id),
                            }
                        }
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
                    let mut actuals=actuals;
                    if !matches!(builtin,B::Sqrt) && self.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
                        for (actual,arg) in actuals.iter_mut().zip(args) {
                            *actual=self.supplied_root_operand(actual.clone());
                            if self.reads_supplied_root(actual) {*actual=self.consume_conditional(actual.clone(),arg.expr.id)?;}
                        }
                        // Two pins read as 셈수 when one of them holds a root.
                        let root=|shape:&Shape|matches!(shape,Shape::Numeric(variable) if self.graph.explicit_kind(*variable)==Some(NumericKind::Exact)
                            || self.graph.components[self.graph.root(*variable)].preference==DefaultPreference::Root);
                        if actuals.len()==2 && actuals.iter().any(root) {
                            for (actual,arg) in actuals.iter_mut().zip(args) {
                                if let (Shape::Numeric(variable),true)=(&*actual,self.literal_trees.contains(&arg.expr.id)) {
                                    self.graph.require(*variable,NumericKind::Approximate,arg.expr.id)?;
                                } else {*actual=self.read_exact_as_approximate(actual.clone(),arg.expr.id)?;}
                            }
                        }
                    }
                    if let (B::Sqrt, [input]) = (builtin, actuals.as_slice()) {
                        self.square_root_shape(input, &args[0].expr, expression.id)?
                    } else if let (B::Sin | B::Cos, [Shape::Numeric(input)]) = (builtin, actuals.as_slice()) {
                        if self.graph.explicit_kind(*input) == Some(NumericKind::Binary64) {
                            Shape::Numeric(*input)
                        } else {
                            let expected = self.declared(&NumericKind::Approximate.type_ref(), expression.id)?;
                            let site = args[0].expr.id;
                            if self.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
                                // SSOT v25.172.0: no silent change from 나눔수 to 셈수.
                                if self.literal_trees.contains(&site) && self.holds_fraction(*input) {
                                    return Err(self.fraction_in_trigonometry(func, site));
                                }
                                self.trigonometric_reads.insert(site, func.to_string());
                            }
                            if !self.separate_use(&expected,&actuals[0],site) {
                                let fraction = self.program.source_epoch==ddonirang_lang::SourceEpoch::V25
                                    && self.graph.explicit_kind(*input) == Some(NumericKind::Rational);
                                if let Err(error) = self.same_shape(&expected,&actuals[0],args[0].id) {
                                    return Err(if fraction { self.fraction_in_trigonometry(func, site) } else { error });
                                }
                            }
                            expected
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
                            _=>Shape::Unknown(expression.id),
                        }
                    } else if let Some(pin)=builtin.scalar_pin_type() {
                        if actuals.len()!=1 {return Err(self.failure(expression.id,"수학 함수 scalar overload는 받는자리 하나가 필요합니다"));}
                        let expected=self.declared(&pin,expression.id)?;
                        if !self.separate_use(&expected,&actuals[0],args[0].expr.id) {self.same_shape(&expected,&actuals[0],args[0].id)?;}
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
                    let ordered=named_order || args.iter().all(|arg|arg.resolved_pin.is_none() && (arg.josa.is_none() || args.len()==1));
                    let supplied=if ordered && !authored_owner && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                        && !self.program.origin.registered_call_candidates.contains_key(&expression.id) {
                        self.supplied_result(canonical,args,&actuals,expression.id)?
                    } else {None};
                    let result=self.builtin_results.get(canonical).filter(|results|results.len()==1).and_then(|results|results.first()).cloned();
                    if let Some(shape)=supplied {shape}
                    else if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && canonical == ddonirang_lang::stdlib::builtin_registry::찾아보기
                        && actuals.len() == 2 && !authored_owner
                        && !scope.contains_key(canonical)
                        && !self.callables.contains_key(func) && !self.callables.contains_key(canonical)
                        && !self.program.origin.registered_call_candidates.contains_key(&expression.id) {
                        // The successful search returns an integer position.
                        self.declared(&NumericKind::Integer.type_ref(), expression.id)?
                    }
                    else if let Some(kind)=result {self.declared(&kind,expression.id)?}else{Shape::Unknown(expression.id)}
                } else { Shape::Unknown(expression.id) }
                    };
                    Ok(std::ops::ControlFlow::Continue(shape))
                })? {
                    std::ops::ControlFlow::Break(shape) => return Ok(shape),
                    std::ops::ControlFlow::Continue(shape) => shape,
                }
            }
            _ => match self.project_non_call_expression(scope_id, scope, expression)? {
                std::ops::ControlFlow::Break(shape) => return Ok(shape),
                std::ops::ControlFlow::Continue(shape) => shape,
            },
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
                    if !matches!(target.kind, ExprKind::Var(_)) { self.pure_builtin_calls.insert(*id); }
                    self.project_write_statement(scope_id, scope, statement, id, target, value, callable)?;
                }
                _ => self.project_nonwrite_statement(scope_id, scope, statement, callable)?,
            }
        }
        Ok(())
    }

    /// A 셈씨 writes copies of outer names, and a defined name hides an outer
    /// one of the same spelling. Neither write reaches a world value.
    fn note_write_owner(&mut self, scope: &Scope, target: &Expr, callable: Option<&SeedDef>) {
        let Some(name) = place_name(target) else { return; };
        let local = callable.is_some_and(|seed| seed.seed_kind == ddonirang_lang::SeedKind::Semssi)
            || scope.get(name).is_some_and(|(owner, _)| self.lexical_locals.contains(owner)
                && (owner.scope != self.program.id || self.block_locals.contains(owner)));
        if local { self.local_write_targets.insert(target.id); } else { self.world_write_targets.insert(target.id); }
    }

    /// A block sees its enclosing names; the names it defines end with it.
    fn block_statements(&mut self, scope_id: NodeId, scope: &Scope, statements: &[Stmt], callable: Option<&SeedDef>) -> Result<(), String> {
        self.branch_scope(scope_id, scope, statements, callable).map(drop)
    }

    fn branch_scope(&mut self, scope_id: NodeId, scope: &Scope, statements: &[Stmt], callable: Option<&SeedDef>) -> Result<Scope, String> {
        let mut nested = scope.clone();
        self.block_depth += 1;
        let result = self.statements(scope_id, &mut nested, statements, callable);
        self.block_depth -= 1;
        result.map(|()| nested)
    }

    /// Names that every normally ending branch writes continue after the
    /// condition. The branches stay separate candidates until a read needs one
    /// kind, so differing kinds that nothing reads are not joined here.
    fn joined_formula(&self, written: &[&(BindingOwner, Shape)]) -> Option<Shape> {
        let formula = |shape: &Shape| matches!(shape, Shape::Unknown(site) if self.formula_sources.iter().any(|source| source.site == *site));
        let literal = |shape: &Shape| matches!(shape, Shape::Numeric(variable) if self.literal_sites.values().any(|known| known == variable));
        let answer = written.iter().find(|(_, shape)| formula(shape))?;
        written.iter().all(|(_, shape)| formula(shape) || literal(shape)).then(|| answer.1.clone())
    }

    fn join_branch_names(&mut self, condition: NodeId, branches: &[Scope], scope: &mut Scope, callable: Option<&SeedDef>) {
        // Hooks and 움직씨 already publish their writes as world values.
        if self.root_world_hook || callable.is_some_and(|seed| seed.seed_kind != ddonirang_lang::SeedKind::Semssi) { return; }
        for name in self.branch_names.merged(condition) {
            if scope.contains_key(name) || callable.is_some_and(|seed| seed.canonical_name == *name) { continue; }
            let written: Option<Vec<_>> = branches.iter().enumerate()
                .filter(|(branch, _)| self.branch_names.branch_ends(condition, *branch))
                .map(|(_, branch)| branch.get(name)).collect();
            let Some(written) = written else { continue; };
            let Some((owner, first)) = written.first() else { continue; };
            let shape = if written.iter().any(|(_, shape)| matches!(shape, Shape::Unjoined))
                || units_differ(written.iter().map(|(_, shape)| shape)) { Shape::Unjoined }
                else if written.iter().all(|(_, shape)| settled_alike(first, shape)) { first.clone() }
                else if let Some(answer) = self.joined_formula(&written) {
                    // The formulas that the branches write agree on one kind,
                    // and a literal beside them takes it.
                    self.written_twice.extend(written.iter().map(|(_, shape)| (answer.clone(), shape.clone())));
                    answer
                }
                else if written.iter().all(|(_, shape)| matches!(shape,
                    Shape::Numeric(_) | Shape::SelectionCandidates(_) | Shape::Collection(_) | Shape::Declared(_))) {
                    Shape::SelectionCandidates(written.iter().map(|(_, shape)| shape.clone()).collect())
                } else { continue; };
            scope.insert(name.clone(), (*owner, shape));
        }
    }

    // The static call chain often enters a result write in each body. Keep
    // unrelated statement scratch outside that recursion frame.
    #[inline(never)]
    fn project_write_statement(&mut self, scope_id: NodeId, scope: &mut Scope, statement: &Stmt,
        id: &NodeId, target: &Expr, value: &Expr, callable: Option<&SeedDef>) -> Result<(), String> {
        self.source_sites.entry(*id).or_insert(value.span);
        if matches!(&value.kind, ExprKind::Eval { .. } | ExprKind::Choice { .. }) {
            self.require_result(scope_id, scope, value)?;
        }
        self.record_root_capture_write(*id,target,scope,callable);
        self.record_storage_write(scope, *id, target, value);
        let expected_function=if let ExprKind::Var(name)=&target.kind{
            callable.filter(|seed|seed.canonical_name==*name).and_then(|seed|seed.result_type.as_ref())
                .filter(|kind|matches!(kind,TypeRef::Function{..})).cloned()
                .or_else(||scope.get(name).and_then(|(_,shape)|match shape{Shape::Declared(kind @ TypeRef::Function{..})=>Some(kind.clone()),_=>None}))
        }else{None};
        let actual=if let Some(kind)=&expected_function{self.expression_expected(scope_id,scope,value,kind)?}else{self.expression(scope_id,scope,value)?};
        if self.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
            // Result places and lexical names pass a function value along. Any
            // other place is world state, which outlives this run's values.
            let mut place=target;
            let name=loop {match &place.kind {
                ExprKind::Var(name)=>break Some(name.as_str()),
                ExprKind::SelectionPlace{target,..}|ExprKind::FieldAccess{target,..}=>place=target,
                ExprKind::MultiAxisSelection(selection)=>place=&selection.target,
                _=>break None,
            }};
            let held=name.is_some_and(|name|callable.is_some_and(|seed|seed.canonical_name==name)
                ||scope.get(name).is_some_and(|(owner,_)|self.lexical_locals.contains(owner)));
            if !held && !callable.is_some_and(|seed|matches!(seed.seed_kind,ddonirang_lang::SeedKind::Semssi|ddonirang_lang::SeedKind::ValueFunc)) {
                if self.contains_function_shape(&actual) {
                    return Err(self.located_source_failure(value.id,"E_FUNCTION_WORLD_STORE",crate::function_call_graph::world_store_message(name)));
                }
                let name=name.map(str::to_owned);
                self.world_writes.push((value.id,name,actual.clone()));
            }
        }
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
            // A 셈씨 writes its own copy of an outer name. An unconditional write
            // starts that copy, so its kind never reaches the outer value.
            if callable.is_some_and(|seed| seed.seed_kind == ddonirang_lang::SeedKind::Semssi
                    && seed.id == scope_id && seed.canonical_name != *name)
                && self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                && matches!(actual, Shape::Numeric(_) | Shape::Collection(_))
                && matches!((scope.get(name), self.callable_globals.get(name)),
                    (Some((held, Shape::Numeric(_) | Shape::Collection(_) | Shape::CollectionFlow(_) | Shape::BagPreview(_))), Some((outer, _))) if held == outer) {
                scope.remove(name);
            }
        }
        let split = matches!(&target.kind, ExprKind::Var(name) if self.split_slots.contains(name))
            && !callable.is_some_and(|seed| seed.seed_kind == ddonirang_lang::SeedKind::Semssi);
        if let (true, ExprKind::Var(name)) = (split, &target.kind) {
            if scope.get(name).is_some_and(|(owner, _)| owner.declaration == self.program.id) { scope.remove(name); }
        }
        if let ExprKind::Var(name) = &target.kind {
            // Nothing continued from the branches, so this is a first write.
            if matches!(scope.get(name), Some((_, Shape::Unjoined))) { scope.remove(name); }
            let (held, at) = (scope.get(name).cloned(), self.write_place(value, callable));
            self.note_named_write(name, value, &actual, held.as_ref(), false, at);
        }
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
                let mut expected = expected;
                if self.shape_kind(&actual) == Some(NumericKind::Exact) {
                    if let (Some(initial), Shape::Numeric(from)) =
                        (self.decimal_initializers.get(&owner).copied(), &expected)
                    {
                        // Keep the decimal literal rational. Convert only its use
                        // at the binding, before the later exact write is checked.
                        self.graph.require(*from, NumericKind::Rational, initial)?;
                        let wide = self.declared(&NumericKind::Exact.type_ref(), *id)?;
                        let Shape::Numeric(to) = &wide else { unreachable!() };
                        self.scalar_uses.push((*to, *from, initial));
                        self.bindings.insert(owner, wide.clone());
                        scope.insert(name.clone(), (owner, wide.clone()));
                        self.decimal_initializers.remove(&owner);
                        self.promoted_decimals.insert(owner);
                        expected = wide;
                    }
                } else {
                    self.decimal_initializers.remove(&owner);
                }
                // The initial numeric literal may still be unclassified at
                // this site. A later explicit approximation cannot issue it
                // as binary64 retroactively.
                let initial_literal = self.shape_kind(&expected).is_none()
                    && matches!(&expected, Shape::Numeric(var)
                        if self.literal_sites.values().any(|literal| literal == var));
                if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && self.shape_kind(&actual) == Some(NumericKind::Binary64)
                    && (initial_literal || matches!(self.shape_kind(&expected),
                        Some(NumericKind::Integer | NumericKind::Rational | NumericKind::Exact))) {
                    return Err(self.located_source_failure(value.id, "E_TYPE_MISMATCH", format!(
                        "E_TYPE_MISMATCH: `{name}`의 첫 값은 정확한 수입니다. 셈수를 담으려면 처음부터 `{name}:셈수 := (3) 셈수로.`처럼 적으세요."
                    )));
                }
                self.written_twice.push((expected.clone(), actual.clone()));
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
                let mut actual=self.collection_binding(owner,actual);
                if callable.is_none() {
                    if self.widened_slots.contains(name) {
                        let widened=self.declared(&NumericKind::Rational.type_ref(),*id)?;
                        self.value_use(&widened,&actual,*id,value.id)?;
                        actual=widened;
                    }
                    self.slot_owners.push((name.clone(),owner));
                    if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && matches!(&actual, Shape::Numeric(_))
                        && matches!(&value.kind, ExprKind::Literal(_))
                        && (value.numeric_literal_source.as_ref().is_some_and(|source| source.is_decimal())
                            || matches!(&value.kind, ExprKind::Literal(Literal::ExactDecimal { .. })))
                    {
                        self.decimal_initializers.insert(owner, value.id);
                    }
                }
                if matches!(&actual,Shape::Declared(TypeRef::Named(name)) if name=="없음") {self.inferred_absences.insert(owner);}
                self.noted_owners.insert(owner);
                self.bindings.insert(owner, actual.clone()); scope.insert(name.clone(), (owner, actual));
            }
            if !callable.is_some_and(|seed| seed.canonical_name == *name) { self.note_write_owner(scope, target, callable); }
            if split {
                match scope.get(name) {
                    Some((owner,Shape::Numeric(variable))) if !self.lexical_locals.contains(owner)=>
                        self.split_writes.push(SplitWrite{name:name.clone(),variable:*variable,owner:*owner,target:target.id,value:value.id}),
                    _=>return Err(self.failure(target.id,"갈래마다 다른 수를 담는 이름의 씨를 정할 수 없습니다")),
                }
            }
            if let Some((owner,shape))=scope.get(name) {
                if self.selected_nominal_field_sites.contains(&value.id) {
                    self.selected_nominal_field_bindings.insert(*owner);
                }
                self.shapes.insert(target.id,shape.clone());
            }
            if callable.is_some_and(|seed|seed.seed_kind==ddonirang_lang::SeedKind::Umjikssi && seed.canonical_name!=*name)
                || self.root_world_hook && callable.is_none() {
                if let Some((owner,shape))=scope.get(name).cloned().filter(|(owner,_)|!split && !self.lexical_locals.contains(owner)) {
                    if let Some((_,previous))=self.callable_globals.get(name).cloned() {self.written_twice.push((previous.clone(), shape.clone()));self.same_shape(&previous,&shape,*id)?;}
                    else {self.callable_globals.insert(name.clone(),(owner,shape));}
                }
            }
        } else {
            self.note_write_owner(scope, target, callable);
            // A field write to this callable's own record result gets its
            // type from the declaration. Evaluating the base would instead
            // read a write-only result place, even if already initialized.
            let result_field = match (statement, callable, &target.kind) {
                (Stmt::Mutate { deferred: false, right_arrow: false, keep_on_failure: None, .. },
                    Some(seed), ExprKind::FieldAccess { target: base, field, .. })
                    if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                        && self.active_result_owners.contains(&seed.id)
                        && matches!(&base.kind, ExprKind::Var(name) if name == &seed.canonical_name
                            && !scope.get(name).is_some_and(|(owner, _)|
                                self.callable_globals.get(name).is_none_or(|(global, _)| global != owner))) =>
                {
                    match &seed.result_type {
                        Some(TypeRef::Named(record)) => self.records.get(record)
                            .and_then(|fields| fields.get(field)).cloned(),
                        _ => None,
                    }
                }
                _ => None,
            };
            let expected = if let Some(kind) = result_field {
                let shape = self.declared(&kind, target.id)?;
                // The generic shape join admits unresolved non-scalar owners.
                // Here the record declaration is already known at the write.
                if matches!(&shape, Shape::Numeric(_))
                    && matches!(&actual, Shape::Declared(TypeRef::Named(name)) if name == "글")
                {
                    return Err(self.located_type_failure(value.id,
                        "수로 정한 결과 칸에 글을 담을 수 없습니다"));
                }
                self.shapes.insert(target.id, shape.clone());
                shape
            } else {
                self.expression(scope_id, scope, target)?
            };
            // A root written to one position decides the literal items beside
            // it, as an appended root does.
            let actual = match &target.kind {
                ExprKind::SelectionPlace { target: list, .. }
                    if self.shape_kind(&actual) == Some(NumericKind::Exact) || self.reads_supplied_root(&actual) =>
                    match self.shapes.get(&list.id).cloned() {
                        Some(list) => self.settle_appended(&list, actual, value.id)?,
                        None => actual,
                    },
                _ => actual,
            };
            if let Some(name) = place_name(target) {
                let (held, at) = (scope.get(name).cloned(), self.write_place(value, callable));
                self.note_named_write(name, value, &actual, held.as_ref(), true, at);
            }
            let collection = match &target.kind {
                ExprKind::SelectionPlace { target, .. } => Some(target.as_ref()),
                ExprKind::MultiAxisSelection(selection) if selection.selectors.len() == 1 => Some(&*selection.target),
                _ => None,
            };
            if let Some(Shape::Declared(TypeRef::Applied { name, args })) =
                collection.and_then(|list| self.shapes.get(&list.id))
            {
                if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "차림" && args.len() == 1 {
                    self.check_declared_list_element(&args[0], &actual, value.id)?;
                }
            }
            // The existing non-scalar place owner still checks
            // writes. Unknown grants no numeric saved descriptor.
            if !matches!(expected,Shape::Unknown(_)) {
                self.value_use(&expected,&actual,*id,value.id).map_err(|error|self.replacement_failure(target,&actual,error))?;
            }
            self.write_place_supply(target,&actual,*id)?;
        }
        Ok(())
    }

    #[inline(never)]
    fn project_nonwrite_statement(&mut self, scope_id: NodeId, scope: &mut Scope, statement: &Stmt,
        callable: Option<&SeedDef>) -> Result<(), String> {
        match statement {
            Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                self.require_result(scope_id, scope, expr)?;
                self.expression(scope_id, scope, expr)?;
            }
            Stmt::Expr { expr, .. } => { self.expression(scope_id, scope, expr)?; }
            Stmt::If { id, condition, then_body, else_body, .. } => {
                self.expression(scope_id, scope, condition)?;
                let mut branches = vec![self.branch_scope(scope_id, scope, &then_body.stmts, callable)?];
                if let Some(body) = else_body { branches.push(self.branch_scope(scope_id, scope, &body.stmts, callable)?); }
                self.join_branch_names(*id, &branches, scope, callable);
            }
            _ => return self.project_other_statement(scope_id, scope, statement, callable),
        }
        Ok(())
    }

    #[inline(never)]
    fn project_other_statement(&mut self, scope_id: NodeId, scope: &mut Scope, statement: &Stmt,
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
                if let Some((site, func)) = self.movement_without_result(scope_id, scope, value)? {
                    return Err(self.failure(site, &format!(
                        "E_MOVEMENT_NO_RESULT: 움직씨 `{func}`{particle} 답을 돌려주지 않습니다. 이름에 담지 말고 호출만 적으세요.",
                        particle = ddonirang_lang::name_particle(&func, "는"))));
                }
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
                let write=(actual.clone(),self.write_place(value,callable));
                let mut shape = if matches!(type_ref, TypeRef::Infer) { actual } else {
                    let expected = self.declared(type_ref, *id)?;
                    self.value_use(&expected, &actual, *id, value.id)?;
                    if source_collection {actual}else{expected}
                };
                let owner = scope.get(name).filter(|(owner,_)|owner.declaration==*id).map(|(owner,_)|*owner)
                    .unwrap_or(BindingOwner { scope: scope_id, declaration: *id });
                if matches!(type_ref,TypeRef::Infer) || source_collection {shape=self.collection_binding(owner,shape);}
                // A := definition is visited both during root collection and
                // in the full pass. Keep the storage owner issued in the first
                // pass, but issue and convert each literal use independently.
                if self.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                    && matches!(type_ref, TypeRef::Infer)
                    && matches!(&shape, Shape::Numeric(_))
                    && matches!(&value.kind, ExprKind::Literal(_))
                    && (value.numeric_literal_source.as_ref().is_some_and(|source| source.is_decimal())
                        || matches!(&value.kind, ExprKind::Literal(Literal::ExactDecimal { .. })))
                {
                    if self.promoted_decimals.contains(&owner) {
                        let Shape::Numeric(from) = &shape else { unreachable!() };
                        self.graph.require(*from, NumericKind::Rational, value.id)?;
                        let wide = self.declared(&NumericKind::Exact.type_ref(), *id)?;
                        self.value_use(&wide, &shape, *id, value.id)?;
                        shape = wide;
                    } else {
                        self.decimal_initializers.insert(owner, value.id);
                    }
                }
                if matches!(type_ref,TypeRef::Infer) && matches!(&shape,Shape::Declared(TypeRef::Named(name)) if name=="없음") {
                    self.inferred_absences.insert(owner);
                }
                if self.selected_nominal_field_sites.contains(&value.id) {
                    self.selected_nominal_field_bindings.insert(owner);
                }
                let stored=if matches!(type_ref,TypeRef::Infer) {write.0} else {shape.clone()};
                self.note_named_write(name,value,&stored,None,false,write.1);self.noted_owners.insert(owner);
                self.bindings.insert(owner, shape.clone()); scope.insert(name.clone(), (owner, shape.clone()));
                self.lexical_locals.insert(owner);
                if scope_id==self.program.id {
                    if self.block_depth==0 {self.callable_globals.insert(name.clone(),(owner,shape));}
                    else {self.block_locals.insert(owner);}
                }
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
            Stmt::Return { value, .. } => {
                if matches!(&value.kind, ExprKind::Eval { .. } | ExprKind::Choice { .. }) { self.require_result(scope_id, scope, value)?; }
                let actual=self.expression(scope_id,scope,value)?;
                if let Some(seed)=callable {
                    self.callable_return(seed,&actual,value.id,value.id)?;
                    self.record_result_write(seed.id, value.id, value, false);
                }
            }
            Stmt::Hook{id,kind,body,..}=>{
                let outer=self.every_madi;
                if matches!(kind,ddonirang_lang::HookKind::EveryMadi) {self.every_madi=Some(*id);}
                let old=self.root_world_hook;
                if callable.is_none() && scope_id==self.program.id {self.root_world_hook=true;}
                let result=self.block_statements(scope_id, scope, &body.stmts,callable);
                self.root_world_hook=old;self.every_madi=outer;result?;
            }
            Stmt::RequiredBlock { body, recovery, .. } => {
                self.block_statements(scope_id, scope, &body.stmts, callable)?;
                if let Some(recovery) = recovery {
                    self.block_statements(scope_id, scope, &recovery.stmts, callable)?;
                }
            }
            Stmt::Repeat { body, .. } | Stmt::BeatBlock { body, .. } | Stmt::LifecycleBlock { body, .. } => {
                self.block_statements(scope_id, scope, &body.stmts, callable)?;
            }
            Stmt::While { condition, body, .. } | Stmt::Guard { condition, body, .. }
            | Stmt::HookWhenBecomes { condition, body, .. } | Stmt::HookWhile { condition, body, .. } => {
                self.expression(scope_id, scope, condition)?;
                self.block_statements(scope_id, scope, &body.stmts, callable)?;
            }
            Stmt::Choose {id,branches,else_body,..} => {
                let mut scopes = Vec::with_capacity(branches.len() + 1);
                for branch in branches {
                    self.expression(scope_id,scope,&branch.condition)?;
                    scopes.push(self.branch_scope(scope_id, scope, &branch.body.stmts,callable)?);
                }
                scopes.push(self.branch_scope(scope_id, scope, &else_body.stmts,callable)?);
                self.join_branch_names(*id, &scopes, scope, callable);
            }
            Stmt::ForEach {id,span,item,item_type,iterable,body,..} => {
                self.source_sites.insert(*id,*span);
                let iterable=self.expression(scope_id,scope,iterable)?;
                // The parser represents an omitted element annotation
                // with Some(Infer) too. It is not a declared type owner.
                let shape=if let Some(kind)=item_type.as_ref().filter(|kind|!matches!(kind,TypeRef::Infer)) {
                    let expected=self.declared(kind,*id)?;
                    if let Shape::Collection(items)=&iterable {for actual in items.iter() {self.same_shape(&expected,actual,*id)?;}}
                    else if let Shape::Declared(TypeRef::Applied { name, args }) = &iterable {
                        if name == "차림" && args.len() == 1 {
                            let actual = self.declared(&args[0], *id)?;
                            self.same_shape(&expected, &actual, *id)?;
                        }
                    }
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
                    match items.as_ref() {
                        [row @ Shape::FormulaInjection(_)] => row.clone(),
                        _ => Shape::SelectionCandidates(items),
                    }
                } else if let Shape::SelectionCandidates(rows) = &iterable {
                    let cells = rows.iter().map(|row| match row {
                        Shape::Collection(items) | Shape::CollectionSlice(items) => Some(items.iter().cloned()),
                        _ => None,
                    }).collect::<Option<Vec<_>>>();
                    match cells {
                        Some(cells) => Shape::SelectionCandidates(cells.into_iter().flatten().collect::<Vec<_>>().into()),
                        None => self.select_supplied(&iterable, *id).unwrap_or(Shape::Unknown(*id)),
                    }
                } else {self.select_supplied(&iterable,*id).unwrap_or(Shape::Unknown(*id))};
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
                        let movement = matches!(&action.kind, ExprKind::Call { func, .. }
                            if !scope.contains_key(func) && self.callables.get(func).is_some_and(|seeds|
                                matches!(seeds.as_slice(), [seed] if seed.seed_kind == ddonirang_lang::SeedKind::Umjikssi && seed.result_type.is_none())));
                        let promised = matches!(&action.kind, ExprKind::Call { func, .. }
                            if !scope.contains_key(func) && self.callables.get(func).is_some_and(|seeds|
                                matches!(seeds.as_slice(), [seed] if self.program.origin.returns_promised_cause(seed, |name|
                                    self.callables.get(name).and_then(|candidates| match candidates.as_slice() {
                                        [only] => Some(*only),
                                        _ => None,
                                    })))));
                        if movement || promised {
                            if !movement && !matches!(&shape, Shape::Declared(TypeRef::Applied { name, args })
                                if ddonirang_lang::sum_owner::resolve_result_type_arguments(name, args).is_ok())
                            {
                                return Err(self.failure(action.id, "안되면에는 맺음 씨의 값이나 움직씨 호출이 필요합니다"));
                            }
                            self.lexical_locals.insert(owner);
                            self.branch_previous_sources.entry((*id, "까닭".into())).or_default().push(scope.get("까닭").cloned());
                            nested.insert("까닭".into(), (owner, Shape::Unknown(*id)));
                        } else {
                            let Shape::Declared(TypeRef::Applied { name, args }) = &shape else {
                                return Err(self.failure(action.id, "안되면에는 맺음 씨의 값이나 움직씨 호출이 필요합니다"));
                            };
                            let (_, failure) = ddonirang_lang::sum_owner::resolve_result_type_arguments(name, args)
                                .map_err(|_| self.failure(action.id, "안되면에는 맺음 씨의 값이나 움직씨 호출이 필요합니다"))?;
                            if cause_span.is_some() {
                                let default_failure = TypeRef::Named("글".into());
                                let cause = self.declared(failure.unwrap_or(&default_failure), *id)?;
                                self.lexical_locals.insert(owner);
                                self.branch_previous_sources.entry((*id, "까닭".into())).or_default().push(scope.get("까닭").cloned());
                                nested.insert("까닭".into(), (owner, cause));
                            }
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
            Stmt::Contract {id,condition,then_body,else_body,..} => {
                if self.program.origin.promise_reads_answer(*id) {
                    if scope.contains_key("답") || self.callable_globals.contains_key("답") {
                        return Err(self.failure(*id, "마치면의 답과 이미 있는 이름 답이 겹칩니다."));
                    }
                    let kind = callable.and_then(|seed| seed.result_type.as_ref())
                        .ok_or_else(|| self.failure(*id, "답을 돌려주는 셈씨의 마치면에서만 답을 읽으세요."))?;
                    let mut condition_scope = scope.clone();
                    let owner = BindingOwner { scope: scope_id, declaration: *id };
                    condition_scope.insert("답".into(), (owner, self.declared(kind, *id)?));
                    self.expression(scope_id, &mut condition_scope, condition)?;
                } else {
                    self.expression(scope_id,scope,condition)?;
                }
                if let Some(body)=then_body {self.block_statements(scope_id, scope, &body.stmts,callable)?;}
                self.block_statements(scope_id, scope, &else_body.stmts,callable)?;
            }
            Stmt::SumMatch {id,subject,arms,default_body,..} => {
                self.pure_builtin_calls.insert(*id);
                let subject_shape=self.expression(scope_id,scope,subject)?;
                let csv_read = self.csv_columns_for(scope, subject);
                let csv_table = match &subject.kind {
                    ExprKind::Var(name) => scope.get(name).and_then(|(owner, _)| self.csv_tables.get(owner)).cloned(),
                    _ => None,
                };
                for arm in arms {
                    let mut nested=scope.clone();
                    let schema=self.sum_payload(&arm.owner,&arm.applied_owner,&arm.branch,arm.span);
                    for binding in &arm.binder {
                        let kind=schema.as_ref().and_then(|pins|pins.iter().find(|pin|pin.binder==binding.pin)).map(|pin|pin.type_ref.clone());
                        let mut shape=match (&subject_shape,&kind) {
                            (Shape::T24PairResult(fields),Some(TypeRef::Named(name))) if name == "묶음" && arm.branch=="잘됨" => Shape::T24PairRecord(fields.clone()),
                            (_,Some(kind))=>self.declared(kind,binding.id)?,
                            _=>Shape::Unknown(binding.id),
                        };
                        let owner=BindingOwner{scope:arm.id,declaration:binding.id};self.lexical_locals.insert(owner);
                        if arm.branch == "잘됨" && matches!(&kind, Some(TypeRef::Named(name)) if name == "씨에스브이읽기씨") {
                            if let Some(columns) = &csv_read {
                                self.csv_tables.insert(owner, columns.clone());
                            }
                        }
                        if arm.owner == "씨에스브이읽기씨" && arm.branch == "표" && arm.binder.len() == 1 {
                            if let Some(columns) = &csv_table {
                                let mut fields = BTreeMap::new();
                                for (label, ty) in columns {
                                    fields.insert(label.clone(), self.declared(ty, binding.id)?);
                                }
                                shape = Shape::Collection(vec![Shape::FormulaInjection(Arc::new(fields))].into());
                            }
                        }
                        if let Some(kind)=kind {self.pattern_binding_types.insert(owner,kind);}
                        self.branch_previous_sources.entry((*id, binding.pin.clone())).or_default().push(scope.get(&binding.pin).cloned());
                        nested.insert(binding.pin.clone(),(owner,shape));
                    }
                    self.statements(arm.id,&mut nested,&arm.body.stmts,callable)?;
                }
                if let Some(body)=default_body {self.block_statements(scope_id, scope, &body.stmts,callable)?;}
            }
            Stmt::PublicObservation { fields, .. } => for field in fields {
                self.require_result(scope_id, scope, &field.value)?;
                self.expression(scope_id, scope, &field.value)?;
            },
            Stmt::MetaBlock { .. } | Stmt::Pragma { .. } | Stmt::Finish { .. } | Stmt::Break { .. } | Stmt::ContinueLoop { .. } | Stmt::SumDefinition { .. } => {},
            Stmt::Show { .. } | Stmt::Inspect { .. } | Stmt::Expr { .. } | Stmt::If { .. } =>
                unreachable!("handled by project_nonwrite_statement"),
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
pub(crate) enum DefaultPreference { Integer, IntegerDivision, Decimal, Root }

impl DefaultPreference {
    fn kind(self) -> NumericKind {
        match self {
            Self::Integer => NumericKind::Integer,
            Self::IntegerDivision => NumericKind::Rational,
            Self::Decimal => NumericKind::Approximate,
            Self::Root => NumericKind::Exact,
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
        self.components.push(Component { parent: index, size: 1, required: None, preference, allowed: 0b111_1111 });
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

    /// The operands that each computed value comes from, by component.
    fn operands_by_result(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut operands = BTreeMap::<usize, Vec<usize>>::new();
        for operation in &self.operations {
            operands.entry(self.root(operation.result)).or_default().extend([self.root(operation.left), self.root(operation.right)]);
        }
        operands
    }

    /// Every component that takes part in computing `sources`.
    fn computed_from(&self, sources: &[Variable], operands: &BTreeMap<usize, Vec<usize>>) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut pending: Vec<usize> = sources.iter().map(|source| self.root(*source)).collect();
        while let Some(root) = pending.pop() {
            if seen.insert(root) { pending.extend(operands.get(&root).into_iter().flatten()); }
        }
        seen
    }

    /// Whether a source asked for an approximate kind anywhere in computing `sources`.
    fn computed_from_approximate(&self, sources: &[Variable], operands: &BTreeMap<usize, Vec<usize>>) -> bool {
        self.computed_from(sources, operands).into_iter()
            .any(|root| self.components[root].required.is_some_and(|(kind, _)| kind.is_approximate()))
    }

    fn explicit_kind(&self, variable: Variable) -> Option<NumericKind> {
        self.components[self.root(variable)].required.map(|(kind, _)| kind)
    }

    fn conflict(left: (NumericKind, NodeId), right: (NumericKind, NodeId)) -> String {
        let conversion = match (left.0, right.0) {
            (NumericKind::Rational, NumericKind::Approximate | NumericKind::Binary64)
            | (NumericKind::Approximate | NumericKind::Binary64, NumericKind::Rational) =>
                " 근삿값이 필요한 자리에는 (값 셈수로)를 쓰세요. 정확한 수가 필요한 자리에는 같은 수 씨를 쓰거나 (값 나눔수로)로 현재 값을 명시적으로 바꾸세요. 한 이름에 두 값을 차례로 담으려면 처음 값부터 모두 (값 셈수로)로 담거나 다른 이름을 쓰세요.",
            (NumericKind::Approximate, NumericKind::Binary64) | (NumericKind::Binary64, NumericKind::Approximate) =>
                return format!("E_TYPE_MISMATCH: 같은 자리에 서로 다른 수의 씨가 필요합니다: {} / {} `셈수로`의 답은 8셈수입니다. 함께 쓰는 다른 값도 (값 셈수로)로 바꾸세요. 결과를 `수`로 적은 셈씨에는 `셈수로` 없이 담으세요. {OLD_REAL_APART}",
                    left.0.type_name(), right.0.type_name()),
            (NumericKind::Exact, NumericKind::Binary64) | (NumericKind::Binary64, NumericKind::Exact) =>
                " 이미 셈수로 바꾼 값은 정확수에 그대로 담을 수 없습니다. 처음부터 셈수로 담으려면 `물 := (3) 셈수로.`처럼 적으세요.",
            _ => "",
        };
        let old_real = if matches!((left.0, right.0), (NumericKind::Rational, NumericKind::Approximate) | (NumericKind::Approximate, NumericKind::Rational)) {
            format!(" {OLD_REAL_APART}")
        } else { String::new() };
        format!("E_TYPE_MISMATCH: 같은 자리에 서로 다른 수의 씨가 필요합니다: {} / {}{conversion}{old_real}",
            left.0.type_name(), right.0.type_name())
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
        if allowed == 0 && fraction_meets_integer(a.allowed, b.allowed) { return Err(format!("E_TYPE_MISMATCH: {FRACTION_INTO_INTEGER}")); }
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
        if next == 0 { return Err(format!("E_TYPE_MISMATCH: 이 수 연산 제약을 만족하는 씨가 없습니다")); }
        self.components[root].allowed = next;
        Ok(previous != next)
    }

    /// The kind of a root follows its radicand: exact kinds give 정확수.
    fn square_root(&mut self, input: Variable, site: NodeId) -> Variable {
        let result = self.variable(DefaultPreference::Root);
        self.operations.push(Operation { left: input, right: input, result, op: "√".into(), site });
        result
    }

    fn operation(&mut self, left: Variable, right: Variable, op: &str, site: NodeId) -> Variable {
        let rooted = [left, right].iter().any(|side| self.components[self.root(*side)].preference == DefaultPreference::Root);
        let preference = if rooted { DefaultPreference::Root } else if op == "/" { DefaultPreference::IntegerDivision } else { DefaultPreference::Integer };
        let result = self.variable(preference);
        // No division signature issues 바른수. Say so before the final solve,
        // so that a later write to the same name already sees a fraction.
        if op == "/" { self.components[result.0].allowed &= !NumericKind::Integer.bit(); }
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
                let exact = NumericKind::Exact;
                let mut signatures = vec![(I,I,if operation.op == "/" { R } else { I }), (A,A,A), (R,R,R), (I,R,R), (R,I,R),
                    (binary64, binary64, binary64), (I, binary64, binary64), (binary64, I, binary64),
                    // 정확수 is the widest exact kind and receives 바른수 and 나눔수.
                    (exact, exact, exact), (I, exact, exact), (exact, I, exact), (R, exact, exact), (exact, R, exact)];
                match operation.op.as_str() {
                    "+" | "-" => signatures.extend([(B,B,B),(F,F,R)]),
                    "*" => signatures.extend([(B,B,B),(F,F,F)]),
                    "/" => signatures.push((B,B,R)),
                    "√" => signatures = vec![(I,I,exact), (R,R,exact), (exact,exact,exact), (A,A,A), (binary64,binary64,binary64)],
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
                // `ㄱ:바른수 := 1.5 * 2.` fits no signature because an operand is a fraction.
                if supported[2] == 0 && domains[..2].iter().any(|operand| fraction_meets_integer(domains[2], *operand)) {
                    return Err(format!("E_TYPE_MISMATCH: {FRACTION_INTO_INTEGER}"));
                }
                // `텐서[0] + (2 셈수로)` and `(1) 사인 + 0.5` fit no signature: one operand is the fixed-point 셈수 only.
                if supported.contains(&0) && old_real_meets_other(domains[0], domains[1]) {
                    return Err(format!("E_TYPE_MISMATCH: 이 셈의 두 값은 씨가 달라 함께 셈할 수 없습니다. {OLD_REAL_APART}"));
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

    #[test]
    fn conflict_shows_names_without_rust_debug() {
        let text = NumericConstraints::conflict((NumericKind::Rational, 1), (NumericKind::Exact, 2));
        assert!(text.contains("나눔수 / 정확수") && !text.contains("Named("));
    }

    fn projection(source: &str) -> Result<(CanonProgram, NumericConstraintPlan), String> {
        let mut program = ddonirang_lang::parse_v25(source, "numeric-plan.ddn").map_err(|error| format!("{error:?}"))?;
        ddonirang_lang::canonicalize(&mut program).map_err(|error| format!("{error:?}"))?;
        let plan = NumericConstraintPlan::compile(&program,&HashSet::new())?;
        Ok((program, plan))
    }

    #[test]
    fn selectors_use_the_same_declared_element_as_brackets() {
        for (prefix, items, kind) in [
            ("", "3, 5, 8", "바른수"),
            ("", "1/2, 2/3", "나눔수"),
            ("", "1@km, 2@km", "나눔수@km"),
            ("", "\"가\", \"나\"", "글"),
            ("(값:바른수) 항:묶음씨 := { }.", "(값=3) 항, (값=5) 항", "항"),
        ] {
            for select in ["몸[1]", "(몸) 마지막", "(몸) 첫번째", "(몸, 1) 차림.값"] {
                let source = format!("{prefix} 몸 := 차림[{items}]. ㄱ:{kind} := {select}. ㄱ 보여주기.");
                projection(&source).unwrap_or_else(|error| panic!("{source}: {error}"));
            }
        }
        projection("몸 := 차림[3, 5, 8]. ㄱ := (몸) 마지막. (ㄱ + 1) 보여주기.").unwrap();
        assert!(projection("몸:(바른수)차림 := 차림[]. ㄱ:바른수 := (몸) 첫번째. ㄱ 보여주기.").is_err());
    }

    #[test]
    fn a_return_consumes_the_result_of_a_choice_around_a_value_block() {
        // V25 no longer accepts the old 돌려줘 spelling. Exercise the
        // internal Return node without enabling a retired source form.
        for choice in [
            "((물 > 3)이면 ({ (2) 붓기. }한것) 아니면 7)",
            "((물 > 3)이면 7 아니면 { (2) 붓기. }한것)",
        ] {
            let source = format!("채비 {{ 물:바른수 := 5. }}. (얼마:바른수) 붓기:움직씨 := {{ 물 <- 물 + 얼마. }}. {choice} 보여주기.");
            let mut program = ddonirang_lang::parse_v25(&source, "return-choice.ddn").unwrap();
            ddonirang_lang::canonicalize(&mut program).unwrap();
            let statement = program.root_stmts.last_mut().unwrap();
            let Stmt::Show { id, span, mood, expr } = statement.clone() else { panic!("expected show"); };
            *statement = Stmt::Return { id, span, mood, value: expr };
            let error = NumericConstraintPlan::compile(&program, &HashSet::new()).err().expect(&source);
            assert!(error.contains("E_MOVEMENT_NO_RESULT") && error.contains("붓기"), "{source}: {error}");
        }
    }

    #[test]
    fn binary64_comparison_does_not_retype_integer_operands() {
        for op in ["<", "<=", ">", ">=", "==", "!="] {
            for (left, right) in [("크기", "1"), ("1", "크기"), ("크기", "다른")] {
                let source = format!("크기 := (0.5 셈수로). 다른 := 1. ({left} {op} {right}) 보여주기.");
                let error = projection(&source).err().expect(&source);
                assert!(error.contains("E_NUMERIC_COMPARISON_TYPE_MISMATCH"), "{source}: {error}");
            }
        }
        projection("크기 := (0.5 셈수로). (크기 < (1 셈수로)) 보여주기.").unwrap();
    }

    #[test]
    fn mixed_arithmetic_issues_binary64_before_trigonometry() {
        for op in ["+", "-", "*", "/"] {
            for name in ["사인", "코사인"] {
                let source = format!("때 := (6 셈수로) {op} 20. ((때) {name}) 보여주기.");
                projection(&source).unwrap_or_else(|error| panic!("{source}: {error}"));
            }
        }
        assert!(projection("((1/2) 코사인) 보여주기.").is_err());
    }

    #[test]
    fn append_checks_declared_elements_even_without_a_write() {
        for source in [
            "ㄱ들:(나눔수)차림 := 차림[0/1]. ㄱ들 <- (ㄱ들, 0) 추가.",
            "ㄱ들:(바른수)차림 := 차림[0]. ㄱ들 <- (ㄱ들, 1/2) 추가.",
            "ㄱ들:(나눔수)차림 := 차림[0/1]. (ㄱ들, \"글\") 추가.",
            "ㄱ들:(나눔수)차림 := 차림[0/1]. (ㄱ들, 0) 추가.",
        ] {
            assert!(projection(source).is_err(), "{source}");
        }
        projection("ㄱ들:(나눔수)차림 := 차림[0/1]. ㄱ들 <- (ㄱ들, 0/1) 추가.").unwrap();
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
    fn projection_declared_value_pin_keeps_the_builtin_for_other_kinds() {
        let kinds = [
            "과일:이름씨 := { 이름:글. 값:바른수. }.\n",
            "(이름:글, 값:바른수) 과일:묶음씨 := { }.\n",
            "과일:고름씨 := { $감. $배. }.\n",
        ];
        for kind in kinds {
            for (name, value) in [("길이", "\"하늘\""), ("길이", "차림[1, 2]"), ("합계", "차림[3, 1, 2]"), ("제곱근", "9"), ("절댓값", "-3@m")] {
                let source = format!("{kind}(무엇:과일) {name}:바른수:셈씨 := {{ {name} <- 7. }}.\n(({value}) {name}) 보여주기.");
                let (program, plan) = projection(&source).unwrap();
                let Some(Stmt::Show { expr, .. }) = program.root_stmts.last() else { panic!("output") };
                assert!(plan.disjoint_builtin_calls.contains(&expr.id), "{source}");
            }
        }
        let source = format!("{}(무엇:과일) 길이:바른수:셈씨 := {{ 길이 <- 7. }}.\n감 := (이름=\"감\", 값=5)인 과일.\n((감) 길이) 보여주기.", kinds[0]);
        let (program, plan) = projection(&source).unwrap();
        let Some(Stmt::Show { expr, .. }) = program.root_stmts.last() else { panic!("output") };
        assert!(!plan.disjoint_builtin_calls.contains(&expr.id));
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
        // SSOT_수체계정확수반올림_v25.169.0.md 130: a decimal literal such as 0.02 is 나눔수, so `시간+간격`
        // is 나눔수; 132: an integer in a 나눔수 target widens exactly. A later
        // line never turns the first 0 into an approximate number.
        assert_eq!(plan.literals[&first], NumericKind::Rational);
        // SSOT_수체계정확수반올림_v25.169.0.md 129: an integer literal is 바른수.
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
        // SSOT_정확수계산표시후속_v25.168.0.md 83: in 셈수 arithmetic an integer operand stays 바른수 and
        // joins by the lossless exception; it is not rewritten as 셈수.
        assert!(plan.literals.values().any(|kind| *kind == NumericKind::Integer));
        assert!(!plan.literals.values().any(|kind| matches!(kind, NumericKind::Approximate | NumericKind::Binary64)));
        // SSOT_수체계정확수반올림_v25.169.0.md 132: in a 나눔수 target the integer widens exactly.
        assert!(plan.literals.values().any(|kind| *kind == NumericKind::Rational));
        // SSOT_정확수계산표시후속_v25.168.0.md 83: 나눔수 and 셈수 are not mixed silently.
        let failure = projection("(입력값:셈수) 근사값:셈수:셈씨 := { 근사값 <- 입력값. }. (입력값:나눔수) 정확값:나눔수:셈씨 := { 정확값 <- 입력값. }. 변수 <- 1. (변수) 근사값 보여주기. (변수) 정확값 보여주기.").unwrap_err();
        assert!(failure.contains("서로 다른 씨"), "{failure}");
    }

    #[test]
    fn projection_original_literal_expectation_is_one_plan() {
        let (_, plan) = projection("값:나눔수 := 0.1+0.2. (값 == (3/10)) 보여주기.").unwrap();
        // Which literals the plan lists is the engine's own bookkeeping, not
        // a rule of the language: today it lists the two integers of `3/10`
        // and leaves the decimals, whose kind is fixed, out. The count pins
        // that bookkeeping. The product answers `참` with the same state hash
        // in v1.4.1, v1.5.0 and this train.
        assert_eq!(plan.literals.len(), 2);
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
            r#"(요청들.대상 == 71)이면 { "확인" 보여주기. }."#,
            r#"요청들.대상 -> 옮긴값. (옮긴값 == 71)이면 { "확인" 보여주기. }."#,
            r#"(요청들.별명 == "등불")이면 { "확인" 보여주기. }."#,
            r#"(요청들.점등 == 참)이면 { "확인" 보여주기. }."#,
        ] {
            projection(&format!("{source} 요청들마다 {{ {body} }}.")).unwrap();
        }
        for body in [
            r#"(요청들.대상 == "71")이면 { "틀림" 보여주기. }."#,
            r#"(요청들.별명 == 71)이면 { "틀림" 보여주기. }."#,
            r#"(요청들.점등 == 71)이면 { "틀림" 보여주기. }."#,
            r#"요청들.별명 -> 옮긴값. (옮긴값 == 71)이면 { "틀림" 보여주기. }."#,
        ] {
            let error = projection(&format!("{source} 요청들마다 {{ {body} }}.")).unwrap_err();
            assert!(error.contains("E_CHECK_TYPE_MISMATCH"), "{error}");
        }
        let later = r#"다른건:이름씨 := { 대상:바른수. 별명:글. 점등:참거짓. }.
다음건 := (대상=71,별명="등불",점등=참)인 다른건."#;
        let failure = projection(&format!(r#"{source} {later} 요청들마다 {{ (요청들.대상 == 71)이면 {{ "확인" 보여주기. }}. }}. 요청들 <- 차림[다음건]."#));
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
        let (program,plan)=projection("(자료:(나눔수)차림) 소비:나눔수:셈씨 := { 소비 <- 0.0. }. 입력들 := 차림[0.0,3.0,4.0,6.0]. 사본 := 입력들. 결과 := (자료=사본) 소비.").unwrap();
        // Preserve the declared rational element kind through the alias.
        let input = program.root_stmts.iter().find_map(|stmt| match stmt {
            Stmt::Definition { name, value, .. } if name == "입력들" => Some(value),
            _ => None,
        }).expect("input list");
        let ExprKind::CollectionConstructor { elements } = &input.kind else { panic!("list") };
        assert_eq!(elements.len(), 4);
        for element in elements {
            assert_eq!(plan.position_types[&element.id], RecordFieldType::Named { name: "나눔수".into() });
        }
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
            // SSOT_수체계정확수반올림_v25.169.0.md 129·130: 1 is 바른수 and 0.5 is 나눔수.
            RecordFieldType::Named { name: "바른수".into() }, RecordFieldType::Named { name: "나눔수".into() }, RecordFieldType::Named { name: "참거짓".into() },
        ] });
    }

    #[test]
    fn result_record_field_write_is_not_a_result_read() {
        let source = r#"(등불:바른수, 이름:글) 인물:묶음씨 := {}.
            (값:바른수) 새인물:인물:셈씨 := {
                새인물 <- (등불=1, 이름="샘") 인물.
                새인물.등불 <- 값.
            }.
            결과 := (3) 새인물. 결과.등불 보여주기."#;
        let (program, plan) = projection(source).unwrap();
        let seed = program.items.iter().map(|TopLevelItem::SeedDef(seed)| seed)
            .find(|seed| seed.canonical_name == "새인물").unwrap();
        let Stmt::Mutate { target, .. } = &seed.body.as_ref().unwrap().stmts[1] else {
            panic!("field assignment");
        };
        assert_eq!(plan.expressions.get(&target.id), Some(&NumericKind::Integer.type_ref()));
        // A result read must reach the owner check without an earlier output effect.
        let read = source.replace("새인물.등불 <- 값.", "새인물.등불 <- 새인물.등불.");
        let error = projection(&read).err().unwrap();
        assert!(error.contains("E_RESULTPLACE_READ_FORBIDDEN"), "{error}");
        let output = source.replace("새인물.등불 <- 값.", "새인물.등불 보여주기.");
        let error = projection(&output).err().unwrap();
        assert!(error.contains("E_SEMSSI_OUTPUT_EFFECT"), "{error}");
        assert!(projection(&source.replace("새인물.등불 <- 값.", "새인물.등불 <- \"글\".")).is_err());
    }

    #[test]
    fn declared_record_field_supplies_its_own_numeric_owner() {
        let (_, plan) = projection("(가로:셈수, 세로:나눔수) 좌표:묶음씨 := {}. (점:좌표) 가로계산:셈수:셈씨 := { 가로계산 <- 점.가로 + 1. }. (점:좌표) 세로계산:나눔수:셈씨 := { 세로계산 <- 점.세로 + 1. }.").unwrap();
        // SSOT_정확수계산표시후속_v25.168.0.md 83: the 1 added to the 셈수 field stays 바른수.
        assert_eq!(plan.literals.values().filter(|kind| matches!(kind, NumericKind::Approximate | NumericKind::Binary64)).count(), 0);
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Integer).count(), 1);
        // SSOT_수체계정확수반올림_v25.169.0.md 132: the 1 added to the 나눔수 field widens exactly.
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Rational).count(), 1);
        let failure = projection("(가로:셈수) 좌표:묶음씨 := {}. (점:좌표) 계산:셈수:셈씨 := { 계산 <- 점.없는필드 + 1. }.").unwrap_err();
        assert!(failure.contains("owner"), "{failure}");
    }

    #[test]
    fn a_fraction_stored_in_a_repeated_body_keeps_its_kind() {
        let compile = |source: &str| {
            let mut program = ddonirang_lang::parse_v25(source, "numeric-plan.ddn").unwrap();
            ddonirang_lang::canonicalize(&mut program).unwrap();
            NumericConstraintPlan::compile(&program, &["ㄱ", "ㄴ", "ㅁ"].map(str::to_owned).into())
        };
        for source in [
            "채비 { ㄴ := 1. ㄱ := 0. }. (매마디)마다 { ㄱ <- ㄴ / 3. ㄱ <- (1) 사인. }.",
            "채비 { ㄴ := 차림[1, 2]. ㄱ := 0. }. (매마디)마다 { ㄱ <- ㄴ[0] / 3. ㄱ <- (1) 사인. }.",
            "채비 { ㄴ := 1. ㄱ := ㄴ / 3. }. (매마디)마다 { ㄱ <- (1) 사인. }.",
            "채비 { ㄴ := 1. ㄱ := 0. }. (매마디)마다 { ㄱ <- ㄱ + ㄴ / 3. ㄱ <- (1) 사인. }.",
            "채비 { ㄴ := 1. ㅁ := 차림[0]. }. (매마디)마다 { ㅁ[0] <- ㄴ / 3. ㅁ[0] <- (1) 사인. }.",
            "ㄴ := 1. ㅁ := 차림[0]. ㅁ[0] <- ㄴ / 3. ㅁ[0] <- (1) 사인.",
            "ㄴ := 차림[1, 2]. ㅁ := 차림[0]. ㅁ <- 차림[ㄴ[0] / 3]. (ㅁ[0] * 3 == 1) 보여주기. ㅁ <- 차림[(1) 사인].",
            "ㄴ := 1. ㄷ := (칸: ㄴ / 3). ㄱ <- ㄷ.칸. (ㄱ * 3 == 1) 보여주기. ㄱ <- (1) 사인.",
            "ㄴ := 1. ㅁ := 차림[ㄴ / 3]. ㄱ <- ㅁ[0]. (ㄱ * 3 == 1) 보여주기. ㄱ <- (1) 사인.",
            "채비 { ㄴ := 1. ㄱ := 0. }. (시작)할때 { ㄱ <- ㄴ / 3. }. (매마디)마다 { ㄱ <- (1) 사인. }.",
            "채비 { ㄴ := 1. ㄱ := 0. }. (매마디)마다 { ㄴ <- 1 / 3. ㄱ <- ㄴ. ㄱ <- (1) 사인. }.",
        ] {
            let error = compile(source).err().unwrap_or_else(|| panic!("{source}: accepted"));
            assert!(error.contains("서로 다른 씨가 요구됩니다") && error.contains("(값 셈수로)"), "{source}: {error}");
        }
        for source in [
            "채비 { ㄴ := 1. ㄱ := 0. }. (매마디)마다 { ㄱ <- ㄴ / 3. }.",
            // The name holds 셈수 before the division runs.
            "채비 { ㄴ := 1. ㄱ := (1) 사인. }. (매마디)마다 { ㄱ <- ㄴ / 3. ㄱ <- (1) 사인. }.",
            "채비 { ㄴ := 1. ㄱ := 0. }. (매마디)마다 { ㄱ <- (1) 사인. ㄱ <- ㄴ / 3. }.",
            "채비 { ㄱ := 0. ㄴ := 0. }. (매마디)마다 { ㄴ <- ㄴ + (1) 사인. ㄱ <- ㄱ + ㄴ / 2. }.",
            "ㄴ := 1. ㅁ := 차림[ㄴ / 4, (1) 사인]. ㅁ[0] <- (2) 사인.",
            // It reads the 셈수 that another name holds from the last 마디.
            "채비 { ㄴ := 0. ㄱ := 0. }. (매마디)마다 { ㄱ <- ㄴ. ㄱ <- ㄱ / 2. ㄴ <- ㄴ + (1) 사인. }.",
        ] {
            if let Err(error) = compile(source) { panic!("{source}: {error}"); }
        }
    }

    #[test]
    fn a_fraction_of_an_element_is_not_turned_into_an_approximation_later() {
        for source in [
            "ㄴ := 차림[1, 2]. ㄱ <- ㄴ[0] / 3. ㄱ <- (1) 사인.",
            "ㄴ := 차림[1, 2]. ㄷ <- ㄴ[0]. ㄱ <- ㄷ / 3. ㄱ <- (1) 사인.",
            "ㄴ := 차림[1, 2]. ㄱ <- (ㄴ[0] + ㄴ[1]) / 7. ㄱ <- (1) 사인.",
            "ㄱ <- (차림[1, 2])[0] / 3. ㄱ <- (1) 사인.",
            "(번) (1)..=(2)에 대해 { ㄱ <- 번 / 3. ㄱ <- (1) 사인. }.",
            "(번) (1)..=(2)에 대해 { ㄱ <- (번 * 번) / 3. ㄱ <- (1) 사인. }.",
            "(번) 차림[1]에 대해 { ㄱ <- 번 / 3. ㄱ <- (1) 사인. }.",
        ] {
            let error = projection(source).err().unwrap_or_else(|| panic!("{source}: accepted"));
            assert!(error.contains("서로 다른 씨가 요구됩니다") && error.contains("(값 셈수로)"), "{source}: {error}");
        }
        for source in [
            "ㄴ := 차림[1, 2]. ㄱ <- ㄴ[0] / 3.",
            "(번) (1)..=(2)에 대해 { ㄱ <- 번 / 3. }.",
            // A name that holds 셈수, or arithmetic with 셈수, stays approximate.
            "ㄴ := 차림[1, 2]. ㄱ := (1) 사인. ㄱ <- ㄴ[0] / 4.",
            "ㄱ := (1) 사인. (번) (1)..=(2)에 대해 { ㄱ <- 번 / 4. }.",
            "(번) (1)..=(2)에 대해 { ㄱ <- 번 / 4 + ((1) 사인). ㄱ <- (번) 사인. }.",
        ] {
            if let Err(error) = projection(source) { panic!("{source}: {error}"); }
        }
    }

    #[test]
    fn a_range_element_widens_where_a_fraction_is_expected() {
        for source in [
            "ㄴ:나눔수 := 1/2. (번) (2)..=(4)에 대해 { ㄴ <- 번. }.",
            "ㄴ := 1/2. (번) (2)..=(4)에 대해 { ㄴ <- 번. }.",
            "ㄴ := 0.5. (번) (2)..=(4)에 대해 { ㄷ <- 번. ㄴ <- ㄷ. }.",
            "(값:나눔수) 셋째:나눔수:셈씨 := { 셋째 <- 값 / 3. }. (번) (2)..=(4)에 대해 { ((번) 셋째) 보여주기. }.",
            "ㄴ := 1/2. (번) (2)..=(4)에 대해 { ㄴ <- 번 * 번. }.",
            "ㄴ:나눔수 := 1/2. 셋:바른수 := 3. (번) (2)..=(4)에 대해 { ㄴ <- 번 * 번 - 셋 * 번. }.",
            "ㄴ := (1) 사인. (번) (2)..=(4)에 대해 { ㄴ <- 번 * 번. }.",
            // An approximate name still reads the element as 수, and an integer name keeps it.
            "ㄴ := (1) 사인. (번) (2)..=(4)에 대해 { ㄴ <- 번. }.",
            "ㄴ:바른수 := 0. (번) (2)..=(4)에 대해 { ㄴ <- 번. }.",
        ] {
            if let Err(error) = projection(source) { panic!("{source}: {error}"); }
        }
    }

    #[test]
    fn declared_collection_element_not_index_supplies_numeric_owner() {
        let (_, plan) = projection("(값들:(셈수)차림, 번호:바른수) 계산:셈수:셈씨 := { 계산 <- 값들[번호] + 1. }.").unwrap();
        // SSOT_정확수계산표시후속_v25.168.0.md 83: the 1 added to a 셈수 element stays 바른수.
        assert_eq!(plan.literals.values().filter(|kind| matches!(kind, NumericKind::Approximate | NumericKind::Binary64)).count(), 0);
        assert_eq!(plan.literals.values().filter(|kind| **kind == NumericKind::Integer).count(), 1);
        // SSOT_정확수계산표시후속_v25.168.0.md 89: an integer index is outside any silent turn to 셈수.
        let failure = projection("(값들:(나눔수)차림, 번호:셈수) 계산:나눔수:셈씨 := { 계산 <- 값들[번호] + 1. }.").unwrap_err();
        assert!(failure.contains("서로 다른 씨"), "{failure}");
    }

    // Left failing on purpose (2026-12-27). It expects the integers of
    // `차림[1,2]`, handed to a `(셈수)차림` place, to become 셈수. The plan
    // does list them as 8셈수, yet the product refuses the same source when
    // it runs: "셈수 리터럴에는 명시 셈수로가 필요합니다". That refusal agrees
    // with SSOT_정확수계산표시후속_v25.168.0.md line 83 (only an integer
    // operand of 셈수 arithmetic joins without loss). No line says whether
    // the refusal must come before the run, so the expectation is not
    // rewritten here; it is decided together with the taint root design.
    #[test]
    fn exact_storage_and_binary64_conflict_shows_the_first_binding() {
        let source = "채비 { 물 := 4. }. 물 <- √(2). 물 <- (2 셈수로). 물 보여주기.";
        let error = projection(source).err().expect("incompatible kinds");
        assert!(error.contains("물 := (3) 셈수로."), "{error}");
        projection("물 := (3) 셈수로. 물 보여주기.").unwrap();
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

#[cfg(test)]
mod whole_quotient_tests {
    fn refused(source: &str) -> Option<String> {
        crate::ddn_runtime::DdnProgram::from_v25_source(source, "분수.ddn").err()
    }

    #[test]
    fn a_quotient_that_comes_out_whole_is_not_stored_as_an_integer() {
        for source in [
            "ㄱ:바른수 := 6 / 2.\nㄱ 보여주기.",
            "채비 { ㄱ:바른수 := 0. }.\nㄱ <- 6 / 2.\nㄱ 보여주기.",
            "ㄱ:바른수 := 2 * (6 / 2).\nㄱ 보여주기.",
            "(ㄱ:바른수~을~를) 두배:바른수:셈씨 := { 두배 <- ㄱ * 2. }.\n((6 / 2)을 두배) 보여주기.",
        ] {
            let message = refused(source).unwrap_or_else(|| panic!("거부되지 않았다: {source}"));
            assert!(message.contains("바른수로"), "{source}: {message}");
        }
    }

    #[test]
    fn an_element_an_index_and_a_decimal_sum_also_say_how_to_make_an_integer() {
        for source in [
            "줄:(바른수)차림 := 차림[6 / 2, 1].\n줄 보여주기.",
            "줄:(바른수)차림 := 차림[1, 2].\n줄 <- 차림[1, 6 / 2].\n줄 보여주기.",
            "(ㄱ:(바른수)차림) 첫:바른수:셈씨 := { 첫 <- ㄱ[0]. }.\n((차림[6 / 2]) 첫) 보여주기.",
            "줄 := 차림[4, 5, 6].\n(줄[4 / 2]) 보여주기.",
            "ㅁ := 4. 줄 := 차림[4, 5, 6].\n(줄[ㅁ / 2]) 보여주기.",
            "((\"가나다\")[4 / 2]) 보여주기.",
            "ㄱ:바른수 := 1.5 * 2.\nㄱ 보여주기.",
        ] {
            let message = refused(source).unwrap_or_else(|| panic!("거부되지 않았다: {source}"));
            assert!(message.contains("바른수로"), "{source}: {message}");
            assert_eq!(message.matches("E_TYPE_MISMATCH").count() + message.matches("E_SELECTION_TEXT_INDEX").count(), 1, "{source}: {message}");
            if message.contains("E_SELECTION_TEXT_INDEX") {
                assert!(message.ends_with("`바른수로`를 붙이세요"), "{source}: {message}");
                for inner in ["Some(", "Span", "노드=", "원문="] { assert!(!message.contains(inner), "{source}: {message}"); }
            }
        }
        let text = refused("줄:(바른수)차림 := 차림[\"가\", 1].\n줄 보여주기.").unwrap_or_default();
        assert!(!text.contains("바른수로"), "{text}");
    }

    #[test]
    fn a_whole_quotient_is_still_a_fraction_an_exact_number_or_a_converted_integer() {
        for source in [
            "ㄱ:바른수 := (6 / 2) 바른수로.\nㄱ 보여주기.",
            "ㄱ:나눔수 := 6 / 2.\nㄱ 보여주기.",
            "ㄱ:정확수 := 6 / 2.\nㄱ 보여주기.",
            "ㄱ := 6 / 2.\nㄱ 보여주기.",
            "((6 / 2) == 3) 보여주기.",
        ] {
            assert_eq!(refused(source), None, "{source}");
        }
    }
}
