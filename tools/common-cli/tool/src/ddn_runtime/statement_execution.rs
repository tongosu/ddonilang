//! Existing evaluator methods moved without changing their bodies.
use num_traits::ToPrimitive;
use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;
use ddonirang_core::platform::ResourceValue;
use sha2::{Digest, Sha256};
use super::evaluation_context::{decode_binding_type_scope, encode_binding_type_scope};
use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as SliceFailure;
use crate::unit_wire::resumable_complete_state::{
    check_paused_locals_supply, encode_paused_locals_supply, FrameIntegerPositions, FrameLocalValues,
};
use super::expression_execution::SelectionEvaluation;
use super::slice_source::SliceSource;
use super::value_bridge::restore_paused_runtime_value_with_source;
use super::paused_view::PausedViewSource;
use crate::work_cost::WorkSliceBudget;
use super::{
    BindingTypeScope, StorageProducer, ValueBindings,
    BigInt,
    BigRational,
    Body,
    CallableResultPlaceFrame,
    EvalContext,
    EvalError,
    EvalFrameSnapshot,
    Expr,
    ExprKind,
    Fixed64,
    FlowControl,
    HashMap,
    HashSet,
    EvaluatedIndexedSelection,
    IndexedSelectionExpr,
    Integer,
    Literal,
    LocalBodyScope,
    MessageTransfer,
    NodeId,
    ParamPin,
    Rc,
    ResultPlace,
    SeedDef,
    SeedKind,
    Stmt,
    ThunkResult,
    TypeRef,
    Value,
    check_value_type,
    expression_preserves_local_bindings,
    func,
    inferred_binding_type,
    internal_hash_text,
    is_truthy,
    literal_to_value,
    make_big_int_pack_from_bigint,
    make_integer_value,
    make_rational_pack_from_big_rational,
    pow,
    restore_local_binding,
    root_binding_type_key,
    statement_cannot_abort,
    stmt_registry_key,
    tuple_position_type_equal,
    type_mismatch_error,
};

/// The body that a name first written in a branch or loop belongs to.
fn simultaneous_cell(expr: &Expr) -> Result<(&Expr, &Expr), EvalError> {
    match &expr.kind {
        ExprKind::SelectionPlace { target, index } => return Ok((target, index)),
        ExprKind::MultiAxisSelection(selection) => {
            if let [ddonirang_lang::ast::TensorAxisSelector::Index(index)] = selection.selectors.as_slice() {
                return Ok((&selection.target, index));
            }
        }
        _ => {}
    }
    Err(EvalError::from("한꺼번에는 차림의 한 칸을 지정하세요.".to_owned()))
}

fn check_simultaneous_index(expr: &Expr, item: &str) -> Result<(), EvalError> {
    match &expr.kind {
        ExprKind::Literal(_) => Ok(()),
        ExprKind::Var(name) if name == item => Ok(()),
        ExprKind::Infix { left, right, .. } => {
            check_simultaneous_index(left, item)?;
            check_simultaneous_index(right, item)
        }
        _ => Err(EvalError::from("한꺼번에의 칸 번호는 차례 번호와 수로 먼저 정하세요.".to_owned())),
    }
}

fn check_simultaneous_value(expr: &Expr) -> Result<(), EvalError> {
    match &expr.kind {
        ExprKind::Var(_) | ExprKind::Literal(_) => Ok(()),
        ExprKind::Infix { left, right, .. } => {
            check_simultaneous_value(left)?;
            check_simultaneous_value(right)
        }
        ExprKind::FieldAccess { target, .. } => check_simultaneous_value(target),
        ExprKind::MultiAxisSelection(_) | ExprKind::SelectionPlace { .. } => {
            let (base, index) = simultaneous_cell(expr)?;
            check_simultaneous_value(base)?;
            check_simultaneous_value(index)
        }
        _ => Err(EvalError::from("한꺼번에 안의 추첨과 부름은 아직 정하지 않았습니다.".to_owned())),
    }
}

enum BranchNameOwner { Root, Body(usize) }

struct SeedInvocationScope {
    previous_seed: Option<String>,
    previous_callable: Option<String>,
    previous_owner: Option<String>,
    previous_source_read_scope: Option<Arc<()>>,
    caller_pattern_bindings: Vec<String>,
    result_frame_depth: usize,
    pure_callable: bool,
}

enum PreparedSeedBody<'seed> {
    Ready(Value),
    Statements { body: &'seed Body, locals: ValueBindings },
    Piecewise { expression: Box<Expr>, locals: ValueBindings },
}

enum BodyLoop<'body> {
    Repeat(&'body Body),
    While { condition: &'body Expr, body: &'body Body },
    ForEach(Box<BodyForEach<'body>>),
}

struct BodyForEach<'body> {
    item: &'body str,
    iterable: &'body Expr,
    body: &'body Body,
    items: ForEachItems,
    previous: Option<Value>,
    previous_types: Rc<BindingTypeScope>,
    previous_root_type: Option<String>,
    iteration_locals: HashSet<String>,
}

struct ForEachScope {
    previous_types: Rc<BindingTypeScope>,
    previous_root_type: Option<String>,
    iteration_locals: HashSet<String>,
}

impl ForEachScope {
    fn decode(bytes: &[u8]) -> Result<Self, SliceFailure> {
        let invalid = SliceFailure::InvalidInput;
        let [frame] = <[FrameLocalValues; 1]>::try_from(
            check_paused_locals_supply(bytes, &Sha256::digest(bytes).into(), 1)?,
        ).map_err(|_| invalid)?;
        if frame.len() != 3 { return Err(invalid); }
        let previous_types = Rc::new(decode_binding_type_scope(frame.get("types").ok_or(invalid)?)?);
        let previous_root_type = match frame.get("root") {
            Some(ResourceValue::None) => None,
            Some(ResourceValue::String(kind)) if !kind.is_empty() => Some(kind.clone()),
            _ => return Err(invalid),
        };
        let Some(ResourceValue::List(locals)) = frame.get("locals") else { return Err(invalid); };
        let mut previous = None;
        let mut iteration_locals = HashSet::with_capacity(locals.len());
        for local in locals {
            let ResourceValue::String(name) = local else { return Err(invalid); };
            if name.is_empty() || previous.is_some_and(|previous: &str| previous >= name.as_str()) {
                return Err(invalid);
            }
            previous = Some(name.as_str());
            iteration_locals.insert(name.clone());
        }
        Ok(Self { previous_types, previous_root_type, iteration_locals })
    }
}

impl BodyForEach<'_> {
    fn paused_scope(&self) -> Result<Vec<u8>, SliceFailure> {
        let root = self.previous_root_type.as_ref().map(|kind| ResourceValue::String(kind.clone()))
            .unwrap_or(ResourceValue::None);
        let ordered = self.iteration_locals.iter().collect::<BTreeSet<_>>();
        let locals = ordered.into_iter().map(|name| ResourceValue::String(name.clone())).collect();
        encode_paused_locals_supply(&[FrameLocalValues::from([
            ("types".into(), encode_binding_type_scope(&self.previous_types)?),
            ("root".into(), root),
            ("locals".into(), ResourceValue::List(locals)),
        ])])
    }

    fn paused_position(&self) -> LoopPosition {
        LoopPosition::ForEach {
            cursor: self.items.position, scope: self.paused_scope().ok(), previous: self.previous.is_some(),
        }
    }

    fn operand_slots(&mut self, owner: &str) -> Vec<(String, &mut Value)> {
        let position = self.items.position;
        let cursor = position.operand_prefix(owner);
        let mut slots = Vec::with_capacity(self.items.remaining.len() + usize::from(self.previous.is_some()));
        if let Some(previous) = &mut self.previous {
            slots.push((format!("{cursor}/previous"), previous));
        }
        slots.extend(self.items.remaining.iter_mut().enumerate().map(|(offset, value)| {
            (format!("{cursor}/item/{}", position.next_item + offset as u64), value)
        }));
        slots
    }
}

// Only a range consumed directly by a loop uses a compact cursor. Named
// lists, sets, maps and expression results retain their ordinary values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct DirectRange {
    first: i64,
    last: i64,
    step: i64,
    include_end: bool,
}

impl DirectRange {
    fn count(self) -> Option<u64> {
        if self.step == 0 { return None; }
        let distance = (i128::from(self.last) - i128::from(self.first)) * i128::from(self.step.signum());
        if distance < 0 { return None; }
        let stride = i128::from(self.step).abs();
        let count = if self.include_end { distance / stride + 1 }
            else { (distance + stride - 1) / stride };
        u64::try_from(count).ok()
    }

    fn value(self, index: u64) -> Value {
        let value = i128::from(self.first) + i128::from(self.step) * i128::from(index);
        make_integer_value(&BigInt::from(value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct ForEachPosition {
    statement: NodeId,
    item_count: u64,
    next_item: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    range: Option<DirectRange>,
}

impl ForEachPosition {
    fn operand_prefix(self, owner: &str) -> String {
        format!("{owner}/{}/{}/{}", self.statement, self.next_item, self.item_count)
    }
}

struct ForEachItems {
    remaining: VecDeque<Value>,
    position: ForEachPosition,
}

impl ForEachItems {
    fn start(statement: &Stmt, items: Vec<Value>) -> Self {
        let position = ForEachPosition {
            statement: statement.id(),
            item_count: items.len() as u64,
            next_item: 0,
            range: None,
        };
        Self::bind(statement, position, items.into(), false)
            .expect("a new iteration starts with all its admitted items")
    }

    fn bind(
        statement: &Stmt, position: ForEachPosition, remaining: VecDeque<Value>,
        declared_progression: bool,
    ) -> Option<Self> {
        let Stmt::ForEach { id, iterable, .. } = statement else { return None; };
        if *id != position.statement || position.next_item > position.item_count { return None; }
        if let Some(range) = position.range {
            let direct = matches!(&iterable.kind, ExprKind::Call { func, .. } if func == "표준.범위");
            // A progression is always exclusive. A name or another expression
            // must have been checked as a range by the source program.
            let progression = !range.include_end && (declared_progression
                || matches!(&iterable.kind, ExprKind::Call { func, .. }
                    if func == ddonirang_lang::ast::PROGRESSION_RANGE_FORM));
            if !remaining.is_empty() || range.count() != Some(position.item_count)
                || !(direct || progression)
            {
                return None;
            }
        } else if position.item_count - position.next_item != remaining.len() as u64 {
            return None;
        }
        Some(Self { remaining, position })
    }

    fn next(&mut self) -> Option<Value> {
        if self.is_empty() { return None; }
        let value = match self.position.range {
            Some(range) => range.value(self.position.next_item),
            None => self.remaining.pop_front()?,
        };
        self.position.next_item += 1;
        Some(value)
    }

    fn is_empty(&self) -> bool {
        self.position.next_item == self.position.item_count
    }
}

struct SumPatternScope {
    previous: Vec<(String, Option<Value>)>,
    pattern_depth: usize,
}

pub(super) struct DeferredContract<'body> {
    kind: ddonirang_lang::ContractKind,
    mode: ddonirang_lang::ContractMode,
    condition: &'body Expr,
    then_body: Option<&'body Body>,
    else_body: &'body Body,
    snapshot: Box<EvalFrameSnapshot>,
}

enum ContractBranch<'body> {
    Success,
    Recovery(Box<DeferredContract<'body>>),
}

enum ContractRoute<'body> {
    Complete,
    Success(&'body Body),
    Recover(Box<DeferredContract<'body>>),
}

enum ValueStatementCompletion<'body> {
    ContractRecovery(Box<DeferredContract<'body>>),
    Guard(Option<Box<EvalFrameSnapshot>>),
    Sum {
        pattern: Option<SumPatternScope>,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
}

pub(super) struct ValueStatementBody<'body> {
    completion: ValueStatementCompletion<'body>,
    jobs: BodyJobs<'body>,
    has_scope: bool,
}

/// The node is resolved within the same admitted program before rebinding.
/// A single statement and a body are distinct even when their IDs match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum StatementOwner {
    Body(NodeId),
    Single(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct StatementPosition {
    owner: StatementOwner,
    next_statement: u64,
}

impl StatementPosition {
    fn resolve<'a>(self, source: &SliceSource<'a>) -> Option<BodyCursor<'a>> {
        let owner = match self.owner {
            StatementOwner::Body(id) => StatementSource::Body(source.body(id)?),
            StatementOwner::Single(id) => StatementSource::Single(source.statement(id)?),
        };
        BodyCursor::bind(owner, self)
    }
}

#[derive(Clone, Copy)]
enum StatementSource<'body> {
    Body(&'body Body),
    Single(&'body Stmt),
}

impl<'body> StatementSource<'body> {
    fn owner(self) -> StatementOwner {
        match self {
            Self::Body(body) => StatementOwner::Body(body.id),
            Self::Single(statement) => StatementOwner::Single(statement.id()),
        }
    }

    fn statements(self) -> &'body [Stmt] {
        match self {
            Self::Body(body) => &body.stmts,
            Self::Single(statement) => std::slice::from_ref(statement),
        }
    }
}

struct BodyCursor<'body> {
    statements: &'body [Stmt],
    position: StatementPosition,
    change_depth: Option<(usize, usize)>,
    old_values: std::collections::BTreeMap<NodeId, Value>,
}

impl<'body> BodyCursor<'body> {
    fn new(body: &'body Body) -> Self {
        Self::start(StatementSource::Body(body))
    }

    fn single(statement: &'body Stmt) -> Self {
        Self::start(StatementSource::Single(statement))
    }

    fn start(source: StatementSource<'body>) -> Self {
        Self::bind(source, StatementPosition { owner: source.owner(), next_statement: 0 })
            .expect("a new cursor starts at the beginning of its admitted statements")
    }

    fn bind(source: StatementSource<'body>, position: StatementPosition) -> Option<Self> {
        let statements = source.statements();
        let next_statement = usize::try_from(position.next_statement).ok()?;
        if source.owner() != position.owner || next_statement > statements.len() {
            return None;
        }
        Some(Self { statements, position, change_depth: None, old_values: Default::default() })
    }

    // Binding a source position reconstructs statements, not entry-time
    // values. Carry the live contract through re-addressing of this frame.
    fn rebind(&mut self, mut cursor: Self) {
        debug_assert_eq!(self.position.owner, cursor.position.owner);
        debug_assert_eq!(self.position.next_statement, cursor.position.next_statement);
        cursor.change_depth = self.change_depth.take();
        cursor.old_values = std::mem::take(&mut self.old_values);
        *self = cursor;
    }

    fn next(&mut self) -> Option<&'body Stmt> {
        let statement = self.peek()?;
        self.position.next_statement += 1;
        Some(statement)
    }

    fn peek(&self) -> Option<&'body Stmt> {
        self.statements.get(usize::try_from(self.position.next_statement).ok()?)
    }

    fn previous(&self) -> Option<&'body Stmt> {
        self.statements.get(usize::try_from(self.position.next_statement.checked_sub(1)?).ok()?)
    }
}

struct BranchContinuation<'body> {
    remaining: BodyCursor<'body>,
    has_scope: bool,
    previous_try_value: Option<Option<Value>>,
    contract: Option<ContractBranch<'body>>,
    sum_pattern_scope: Option<SumPatternScope>,
    iteration: Option<BodyLoop<'body>>,
    snapshot: Option<Box<EvalFrameSnapshot>>,
}

pub(super) struct PreparedAssignment<'stmt> {
    id: NodeId,
    target: &'stmt Expr,
    value: &'stmt Expr,
    target_name: &'stmt String,
    selection_indices: Vec<IndexedSelectionExpr<'stmt>>,
    selection_producer: Option<StorageProducer>,
    keep_on_failure: bool,
    expected: Option<TypeRef>,
    snapshot: Box<EvalFrameSnapshot>,
}

#[cfg(test)]
std::thread_local! {
    pub(super) static LOCAL_APPEND_COMMITS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(Some(0)) };
    pub(super) static LOCAL_CELL_COMMITS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(Some(0)) };
}

std::thread_local! {
    static REQUIRED_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct RequiredDepth;

impl Drop for RequiredDepth {
    fn drop(&mut self) {
        REQUIRED_DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}

enum IndexedWritePhase<'stmt> {
    ReadRoot,
    Selector(SelectionEvaluation<'stmt>),
    Replacement(EvaluatedIndexedSelection),
}

pub(super) struct IndexedWrite<'stmt> {
    statement: &'stmt Stmt,
    assignment: PreparedAssignment<'stmt>,
    outer_snapshot: Option<Box<EvalFrameSnapshot>>,
    phase: Option<IndexedWritePhase<'stmt>>,
    next_index: usize,
    collection: Value,
    shared_local: Option<Arc<Value>>,
    collection_producer: Option<StorageProducer>,
    parents: Vec<(Value, EvaluatedIndexedSelection, Option<StorageProducer>)>,
}

impl<'stmt> IndexedWrite<'stmt> {
    fn new(
        statement: &'stmt Stmt, assignment: PreparedAssignment<'stmt>, outer_snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Box<Self> {
        Box::new(Self {
            statement, assignment, outer_snapshot, phase: Some(IndexedWritePhase::ReadRoot),
            next_index: 0, collection: Value::None, shared_local: None, collection_producer: None, parents: Vec::new(),
        })
    }
}

pub(super) struct IndexedResultFlow<'stmt> {
    statement: &'stmt Stmt,
    destination: &'stmt Expr,
    target: &'stmt Expr,
    root_name: &'stmt String,
    snapshot: Box<EvalFrameSnapshot>,
    outer_snapshot: Option<Box<EvalFrameSnapshot>>,
    evaluation: Option<SelectionEvaluation<'stmt>>,
    operands: Option<(Value, Value)>,
    collection_producer: Option<StorageProducer>,
    replacement_producer: Option<StorageProducer>,
}

enum IndexedWriteStep<'stmt> {
    Evaluate(&'stmt Expr, Option<TypeRef>),
    Complete(Value),
    LocalCell { position: usize, replacement: Value },
    ResourceCell { position: usize, replacement: Fixed64, stored: Option<ResourceValue> },
}

fn indexed_write_result(step: Result<IndexedWriteStep<'_>, EvalError>) -> Result<Value, EvalError> {
    step.map(|step| match step {
        IndexedWriteStep::Complete(value) => value,
        IndexedWriteStep::Evaluate(..) | IndexedWriteStep::LocalCell { .. }
        | IndexedWriteStep::ResourceCell { .. } =>
            unreachable!("only an ordinary value can be published here"),
    })
}

struct DeclItemPlan<'stmt> {
    item: &'stmt ddonirang_lang::ast::DeclItem,
    is_top_level_decl: bool,
    body_local: bool,
    resource_exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeclarationPosition {
    statement: NodeId,
    next_item: u64,
}

pub(super) struct DeclBlockWork<'stmt> {
    items: &'stmt [ddonirang_lang::ast::DeclItem],
    position: DeclarationPosition,
    pending: Option<DeclItemPlan<'stmt>>,
    snapshot: Option<Box<EvalFrameSnapshot>>,
}

impl<'stmt> DeclBlockWork<'stmt> {
    fn new(statement: &'stmt Stmt, snapshot: Option<Box<EvalFrameSnapshot>>) -> Self {
        Self::bind_between_items(statement, DeclarationPosition { statement: statement.id(), next_item: 0 }, snapshot)
            .expect("a declaration cursor starts at the beginning of its admitted block")
    }

    // In-flight initializers also need their separate pending plan and result.
    fn bind_between_items(
        statement: &'stmt Stmt, position: DeclarationPosition,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Option<Self> {
        let Stmt::DeclBlock { id, items, .. } = statement else { return None; };
        if *id != position.statement || usize::try_from(position.next_item).ok()? > items.len() {
            return None;
        }
        Some(Self { items, position, pending: None, snapshot })
    }

    fn next(&mut self) -> Option<&'stmt ddonirang_lang::ast::DeclItem> {
        let item = self.items.get(usize::try_from(self.position.next_item).ok()?)?;
        self.position.next_item += 1;
        Some(item)
    }
}

pub(super) struct DefinitionPlan<'stmt> {
    id: NodeId,
    name: &'stmt String,
    type_ref: &'stmt TypeRef,
    value: &'stmt Expr,
    is_top_level_decl: bool,
    resource_exists: bool,
}

enum PendingBodyWork<'body> {
    DeclBlock(Box<DeclBlockWork<'body>>),
    IndexedWrite(Box<IndexedWrite<'body>>),
    IndexedResultFlow(Box<IndexedResultFlow<'body>>),
    GuardCondition {
        condition: NodeId,
        body: &'body Body,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    ContractTest { contract: Box<DeferredContract<'body>>, after_recovery: bool },
    TryAction {
        statement: &'body Stmt,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    Condition {
        then_body: &'body Body,
        else_body: Option<&'body Body>,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    WhileCondition {
        condition: &'body Expr,
        body: &'body Body,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    ChooseCondition {
        remaining: std::slice::Iter<'body, ddonirang_lang::ast::ChooseBranch>,
        body: &'body Body,
        else_body: &'body Body,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    SumSubject {
        arms: &'body [ddonirang_lang::ast::SumMatchArm],
        default_body: Option<&'body Body>,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    Definition {
        statement: &'body Stmt,
        plan: DefinitionPlan<'body>,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    Display { expression: &'body Expr, snapshot: Option<Box<EvalFrameSnapshot>> },
    Discard { snapshot: Option<Box<EvalFrameSnapshot>> },
    ForEachIterable {
        statement: &'body Stmt,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    Return(&'body Expr),
    Assignment {
        statement: &'body Stmt,
        assignment: Box<PreparedAssignment<'body>>,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    Statement {
        owns_abort_frame: bool,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
}

enum PendingIteration<'body> {
    Repeat { body: &'body Body, snapshot: Option<Box<EvalFrameSnapshot>> },
    ForEach { state: Box<BodyForEach<'body>>, snapshot: Option<Box<EvalFrameSnapshot>> },
}

#[derive(serde::Serialize, serde::Deserialize)]
enum LoopPosition {
    Repeat(NodeId),
    While { condition: NodeId, body: NodeId },
    ForEach { cursor: ForEachPosition, scope: Option<Vec<u8>>, previous: bool },
}

enum ReboundLoop<'body> {
    Repeat(&'body Body),
    While { condition: &'body Expr, body: &'body Body },
    ForEach(ReboundForEach<'body>),
    RestoredForEach(Box<BodyForEach<'body>>),
}

struct ReboundForEach<'body> {
    statement: &'body Stmt,
    cursor: ForEachPosition,
    previous: bool,
    scope: ForEachScope,
}

/// An axis after the first of a several-axis loop: its source is held under a
/// name the parser made. When it stops, the axes outside it stop with it.
fn is_inner_joined_axis(iterable: &Expr) -> bool {
    matches!(&iterable.kind, ExprKind::Var(name)
        if name.strip_prefix(ddonirang_lang::ast::JOINED_AXIS_SOURCE).is_some_and(|rest| !rest.ends_with("#0")))
}

fn foreach_item_kind<'program>(program: &'program super::DdnProgram, statement: NodeId, iterable: &Expr, index: u64) -> Option<&'program TypeRef> {
    let plan = program.numeric_constraint_plan.as_ref()?;
    let uniform = plan.foreach_item_types.get(&statement);
    if uniform.is_some() { return uniform; }
    // A literal 차림 has stable source order even if the element kinds vary.
    // Dynamic collections and sets cannot be mapped back by numerical index.
    let ExprKind::CollectionConstructor { elements } = &iterable.kind else { return None; };
    let child = elements.get(usize::try_from(index).ok()?)?;
    plan.expressions.get(&child.id)
}

impl<'body> ReboundForEach<'body> {
    fn source_integer_positions(&self, program: &super::DdnProgram, owner: &str, frame: &FrameLocalValues,
        roles: &mut FrameIntegerPositions) -> Result<(), SliceFailure> {
        let Stmt::ForEach { item, iterable, .. } = self.statement else { return Err(SliceFailure::CustodyConflict); };
        super::evaluation_context::validate_binding_storage_producers(program, &self.scope.previous_types)?;
        let Some(plan) = program.numeric_constraint_plan.as_ref() else { return Ok(()); };
        let prefix = self.cursor.operand_prefix(owner);
        if self.previous && self.scope.previous_types.producer(item).is_some() {
            let key = format!("{prefix}/previous");
            if let Some(value) = frame.get(&key) {
                let leaves = super::evaluation_context::binding_paused_integer_positions(program, value, &self.scope.previous_types, item)?;
                if !leaves.is_empty() && roles.insert(key, leaves).is_some() { return Err(SliceFailure::CustodyConflict); }
            }
        }
        let mut mark = |key: String, kind: &TypeRef| -> Result<(), SliceFailure> {
            if let Some(value) = frame.get(&key) {
                let leaves = super::expression_execution::declared_paused_integer_positions(program, value, kind);
                if !leaves.is_empty() && roles.insert(key, leaves).is_some() { return Err(SliceFailure::CustodyConflict); }
            }
            Ok(())
        };
        if self.previous && self.scope.previous_types.producer(item).is_none() {
            if let Some(kind) = plan.foreach_previous_types.get(&self.cursor.statement) {
                mark(format!("{prefix}/previous"), kind)?;
            }
        }
        // Visit only the supplied queue keys before validating the whole queue.
        let item_prefix = format!("{prefix}/item/");
        if self.cursor.range.is_some() && frame.keys().any(|key| key.starts_with(&item_prefix)) {
            return Err(SliceFailure::CustodyConflict);
        }
        for key in frame.keys().filter(|key| key.starts_with(&item_prefix)) {
            let index = key[item_prefix.len()..].parse::<u64>().map_err(|_| SliceFailure::CustodyConflict)?;
            if !(self.cursor.next_item..self.cursor.item_count).contains(&index) || key != &format!("{item_prefix}{index}") {
                return Err(SliceFailure::CustodyConflict);
            }
            if let Some(kind) = foreach_item_kind(program, self.cursor.statement, iterable, index) {
                mark(key.clone(), kind)?;
            }
        }
        Ok(())
    }

    fn restore(self, frame: &mut FrameLocalValues, owner: &str, value_source: PausedViewSource<'_>) -> Result<Box<BodyForEach<'body>>, SliceFailure> {
        let Stmt::ForEach { item, iterable, body, .. } = self.statement else { return Err(SliceFailure::InvalidInput); };
        let prefix = self.cursor.operand_prefix(owner);
        let count = self.cursor.item_count.checked_sub(self.cursor.next_item).ok_or(SliceFailure::InvalidInput)?;
        let slots = if self.cursor.range.is_some() { 0 } else { count };
        if slots.checked_add(u64::from(self.previous)).is_none_or(|needed| needed > frame.len() as u64) {
            return Err(SliceFailure::CustodyConflict);
        }
        let mut take = |suffix: &str| {
            let value = frame.remove(&format!("{prefix}/{suffix}")).ok_or(SliceFailure::CustodyConflict)?;
            restore_paused_runtime_value_with_source(&value, value_source)
        };
        let previous = self.previous.then(|| take("previous")).transpose()?;
        let mut remaining = VecDeque::new();
        if self.cursor.range.is_none() {
            for index in self.cursor.next_item..self.cursor.item_count {
                remaining.push_back(take(&format!("item/{index}"))?);
            }
        }
        let declared_progression = value_source.program
            .and_then(|program| program.numeric_constraint_plan.as_ref())
            .and_then(|plan| plan.expressions.get(&iterable.id))
            .is_some_and(|kind| matches!(kind, TypeRef::Named(name) if name == "범위값"));
        let items = ForEachItems::bind(self.statement, self.cursor, remaining, declared_progression)
            .ok_or(SliceFailure::CustodyConflict)?;
        Ok(Box::new(BodyForEach {
            item, iterable, body, items, previous,
            previous_types: self.scope.previous_types,
            previous_root_type: self.scope.previous_root_type,
            iteration_locals: self.scope.iteration_locals,
        }))
    }
}

impl LoopPosition {
    fn resolve<'body>(&self, source: &SliceSource<'body>) -> Option<ReboundLoop<'body>> {
        Some(match self {
            Self::Repeat(body) => ReboundLoop::Repeat(source.body(*body)?),
            Self::While { condition, body } => ReboundLoop::While {
                condition: source.expression(*condition)?,
                body: source.body(*body)?,
            },
            Self::ForEach { cursor, scope, previous } => {
                cursor.item_count.checked_sub(cursor.next_item)?;
                let statement @ Stmt::ForEach { .. } = source.statement(cursor.statement)? else {
                    return None;
                };
                let scope = ForEachScope::decode(scope.as_deref()?).ok()?;
                ReboundLoop::ForEach(ReboundForEach { statement, cursor: *cursor, previous: *previous, scope })
            }
        })
    }
}

impl<'body> ReboundLoop<'body> {
    fn into_active(self) -> Result<BodyLoop<'body>, SliceFailure> {
        match self {
            Self::Repeat(body) => Ok(BodyLoop::Repeat(body)),
            Self::While { condition, body } => Ok(BodyLoop::While { condition, body }),
            Self::RestoredForEach(state) => Ok(BodyLoop::ForEach(state)),
            Self::ForEach(_) => Err(SliceFailure::CustodyConflict),
        }
    }

    fn into_scheduled(self, snapshot: Option<Box<EvalFrameSnapshot>>) -> Result<PendingIteration<'body>, SliceFailure> {
        match self {
            Self::Repeat(body) => Ok(PendingIteration::Repeat { body, snapshot }),
            Self::RestoredForEach(state) => Ok(PendingIteration::ForEach { state, snapshot }),
            Self::While { .. } | Self::ForEach(_) => Err(SliceFailure::CustodyConflict),
        }
    }

    fn restore_foreach(self, frame: &mut FrameLocalValues, owner: &str, value_source: PausedViewSource<'_>) -> Result<Self, SliceFailure> {
        match self {
            Self::ForEach(rebound) => Ok(Self::RestoredForEach(rebound.restore(frame, owner, value_source)?)),
            other => Ok(other),
        }
    }

    fn install_active(self, active: &mut BodyLoop<'body>) {
        match (self, active) {
            (Self::Repeat(rebound), BodyLoop::Repeat(body)) => *body = rebound,
            (Self::While { condition, body }, BodyLoop::While { condition: old_condition, body: old_body }) => {
                *old_condition = condition;
                *old_body = body;
            }
            (Self::RestoredForEach(rebound), BodyLoop::ForEach(state)) => *state = rebound,
            _ => unreachable!("matched active iteration"),
        }
    }

    fn install_scheduled(self, scheduled: &mut PendingIteration<'body>) {
        match (self, scheduled) {
            (Self::Repeat(rebound), PendingIteration::Repeat { body, .. }) => *body = rebound,
            (Self::RestoredForEach(rebound), PendingIteration::ForEach { state, .. }) => *state = rebound,
            _ => unreachable!("matched scheduled iteration"),
        }
    }
}

impl BodyLoop<'_> {
    fn position(&self) -> LoopPosition {
        match self {
            Self::Repeat(body) => LoopPosition::Repeat(body.id),
            Self::While { condition, body } => LoopPosition::While { condition: condition.id, body: body.id },
            Self::ForEach(state) => state.paused_position(),
        }
    }
}

impl PendingIteration<'_> {
    fn snapshot(&self) -> Option<&EvalFrameSnapshot> {
        match self {
            Self::Repeat { snapshot, .. } | Self::ForEach { snapshot, .. } => snapshot.as_deref(),
        }
    }

    fn position(&self) -> LoopPosition {
        match self {
            Self::Repeat { body, .. } => LoopPosition::Repeat(body.id),
            Self::ForEach { state, .. } => state.paused_position(),
        }
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
enum PriorTryBinding {
    Untouched,
    Absent,
    Value,
}

impl PriorTryBinding {
    fn from_binding(previous: &Option<Option<Value>>) -> Self {
        match previous {
            None => Self::Untouched,
            Some(None) => Self::Absent,
            Some(Some(_)) => Self::Value,
        }
    }

    fn restore(self, frame: &mut FrameLocalValues, prefix: &str, value_source: PausedViewSource<'_>) -> Result<Option<Option<Value>>, SliceFailure> {
        match self {
            Self::Untouched => Ok(None),
            Self::Absent => Ok(Some(None)),
            Self::Value => read_branch_operand(frame, &format!("{prefix}try"), value_source).map(|value| Some(Some(value))),
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PatternScopePosition {
    previous: Vec<(String, bool)>,
    pattern_depth: usize,
}

impl PatternScopePosition {
    fn from_scope(scope: &SumPatternScope) -> Self {
        Self {
            previous: scope.previous.iter().map(|(name, value)| (name.clone(), value.is_some())).collect(),
            pattern_depth: scope.pattern_depth,
        }
    }

    fn restore(&self, frame: &mut FrameLocalValues, prefix: &str, value_source: PausedViewSource<'_>) -> Result<SumPatternScope, SliceFailure> {
        let previous = self.previous.iter().enumerate().map(|(index, (name, saved))| {
            if name.is_empty() { return Err(SliceFailure::InvalidInput); }
            let value = saved.then(|| read_branch_operand(frame, &format!("{prefix}pattern/{index}"), value_source)).transpose()?;
            Ok((name.clone(), value))
        }).collect::<Result<_, _>>()?;
        Ok(SumPatternScope { previous, pattern_depth: self.pattern_depth })
    }
}

fn read_branch_operand(frame: &mut FrameLocalValues, key: &str, value_source: PausedViewSource<'_>) -> Result<Value, SliceFailure> {
    restore_paused_runtime_value_with_source(&frame.remove(key).ok_or(SliceFailure::CustodyConflict)?, value_source)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct BranchPosition {
    return_to: StatementPosition,
    iteration: Option<LoopPosition>,
    has_scope: bool,
    prior_try: PriorTryBinding,
    pattern: Option<PatternScopePosition>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct BodyControlPosition {
    next: StatementPosition,
    #[serde(default)]
    value_last_source: Option<NodeId>,
    branches: Vec<BranchPosition>,
    scheduled: Option<LoopPosition>,
    awaiting_operand: bool,
    pending_request: Option<BodyRequestPosition>,
    has_contract: bool,
    rollback_branches: Vec<bool>,
    rollback_scheduled: bool,
}

struct ReboundAssignment<'body> {
    statement: &'body Stmt,
    target: &'body Expr,
    value: &'body Expr,
    target_name: &'body String,
    keep_on_failure: bool,
}

impl<'body> ReboundAssignment<'body> {
    fn resolve(statement: &'body Stmt) -> Option<Self> {
        let (target, value, keep_on_failure) = match statement {
            Stmt::Mutate { target, value, keep_on_failure, .. } => (target, value, keep_on_failure.is_some()),
            Stmt::ResultFlow { destination, producer, .. } => (destination, producer, false),
            _ => return None,
        };
        let ExprKind::Var(target_name) = &target.kind else { return None; };
        Some(Self { statement, target, value, target_name, keep_on_failure })
    }

    fn rebuild(self, snapshot: EvalFrameSnapshot) -> PreparedAssignment<'body> {
        PreparedAssignment {
            id: self.statement.id(), target: self.target, value: self.value, target_name: self.target_name,
            selection_indices: Vec::new(), selection_producer: None, keep_on_failure: self.keep_on_failure, expected: None,
            snapshot: Box::new(snapshot),
        }
    }
}

struct ReboundBranch<'body> {
    cursor: BodyCursor<'body>,
    iteration: Option<ReboundLoop<'body>>,
    has_scope: bool,
    prior_try: PriorTryBinding,
    pattern: Option<PatternScopePosition>,
    unwind: Option<BranchUnwind>,
}

struct BranchUnwind {
    previous_try_value: Option<Option<Value>>,
    pattern: Option<SumPatternScope>,
}

pub(super) struct ReboundBodyCursors<'body> {
    next: BodyCursor<'body>,
    value_last_source: Option<&'body Expr>,
    returns: Vec<ReboundBranch<'body>>,
    scheduled: Option<ReboundLoop<'body>>,
    requires_live_body: bool,
    awaiting_unresolved: bool,
    pending_request: Option<ReboundBodyRequest<'body>>,
    rollback_branches: Vec<bool>,
    rollback_scheduled: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound(deserialize = "T: serde::Deserialize<'de>"))]
pub(super) struct BodyRollbackFrames<T> {
    pub(super) branches: Vec<Option<T>>,
    pub(super) scheduled: Option<T>,
    #[serde(default)]
    pub(super) pending: Option<T>,
    #[serde(default)]
    pub(super) assignment: Option<T>,
}

impl<T> BodyRollbackFrames<T> {
    pub(super) fn try_map<U, E>(self, mut convert: impl FnMut(T) -> Result<U, E>) -> Result<BodyRollbackFrames<U>, E> {
        let branches = self.branches.into_iter().map(|frame| frame.map(&mut convert).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        let scheduled = self.scheduled.map(&mut convert).transpose()?;
        let pending = self.pending.map(&mut convert).transpose()?;
        let assignment = self.assignment.map(convert).transpose()?;
        Ok(BodyRollbackFrames { branches, scheduled, pending, assignment })
    }
}

// Only held by the VM that paused, never encoded as a saved position.
pub(super) struct LivePromises {
    frames: Vec<(StatementPosition, std::collections::BTreeMap<NodeId, Value>)>,
}

impl<'body> ReboundBodyCursors<'body> {
    pub(super) fn restore_live_promises(&mut self, saved: &LivePromises) -> Option<()> {
        if self.awaiting_unresolved || saved.frames.len() != self.returns.len() + 1 {
            return None;
        }
        for (cursor, (position, values)) in std::iter::once(&mut self.next)
            .chain(self.returns.iter_mut().map(|branch| &mut branch.cursor)).zip(&saved.frames) {
            if cursor.position != *position { return None; }
            cursor.old_values = values.clone();
        }
        self.requires_live_body = false;
        Some(())
    }

    pub(super) fn can_rebuild<T>(&self, frames: Option<&BodyRollbackFrames<T>>) -> bool {
        let pending = frames.and_then(|frames| frames.pending.as_ref());
        let assignment = frames.and_then(|frames| frames.assignment.as_ref());
        let request_ready = match &self.pending_request {
            Some(request) => request.can_rebuild(pending, assignment),
            None => pending.is_none() && assignment.is_none(),
        };
        !self.requires_live_body && request_ready && match frames {
            Some(frames) => self.rollback_branches.iter().copied().eq(frames.branches.iter().map(Option::is_some))
                && self.rollback_scheduled == frames.scheduled.is_some(),
            None => !self.rollback_scheduled && !self.rollback_branches.iter().any(|present| *present),
        }
    }

    pub(super) fn rebuild(self, frames: Option<BodyRollbackFrames<EvalFrameSnapshot>>) -> Result<BodyJobs<'body>, SliceFailure> {
        if !self.can_rebuild(frames.as_ref()) { return Err(SliceFailure::UnsupportedDurability); }
        let (mut snapshots, scheduled, pending_snapshot, assignment_snapshot) = frames.map_or((Vec::new().into_iter(), None, None, None),
            |frames| (frames.branches.into_iter(), frames.scheduled, frames.pending, frames.assignment));
        let mut branches = Vec::with_capacity(self.returns.len());
        for branch in self.returns {
            let unwind = branch.unwind.ok_or(SliceFailure::CustodyConflict)?;
            branches.push(BranchContinuation {
                remaining: branch.cursor, has_scope: branch.has_scope,
                previous_try_value: unwind.previous_try_value, sum_pattern_scope: unwind.pattern,
                contract: None, snapshot: snapshots.next().flatten().map(Box::new),
                iteration: branch.iteration.map(ReboundLoop::into_active).transpose()?,
            });
        }
        let pending = self.pending_request.map(|request| request.rebuild_statement(pending_snapshot, assignment_snapshot)).transpose()?;
        Ok(BodyJobs {
            remaining: self.next, branches, pending,
            next_iteration: self.scheduled.map(|iteration| iteration.into_scheduled(scheduled.map(Box::new))).transpose()?,
        })
    }

    pub(super) fn has_pending_operand(&self) -> bool {
        self.pending_request.is_some()
    }

    pub(super) fn rebuild_value(
        self, frames: Option<BodyRollbackFrames<EvalFrameSnapshot>>, last: Value, has_scope: bool,
    ) -> Result<ValueBodyJobs<'body>, SliceFailure> {
        if self.has_pending_operand() || self.returns.iter().any(|branch| branch.pattern.is_some()) {
            return Err(SliceFailure::UnsupportedDurability);
        }
        let last_source = self.value_last_source.map(|expr| expr.id);
        let body = self.rebuild(frames)?;
        let branches = body.branches.into_iter().map(|branch| ValueBranch {
            remaining: branch.remaining, has_scope: branch.has_scope,
            previous_try_value: branch.previous_try_value, contract: branch.contract,
            iteration: branch.iteration, snapshot: branch.snapshot,
        }).collect();
        Ok(ValueBodyJobs { remaining: body.remaining, branches, last, last_source, has_scope,
            next_iteration: body.next_iteration, paused_statement: None })
    }

    pub(super) fn source_body_integer_positions(&self, program: &super::DdnProgram, prefix: &str,
        frame: &FrameLocalValues, roles: &mut FrameIntegerPositions) -> Result<(), SliceFailure> {
        let Some(plan) = program.numeric_constraint_plan.as_ref() else { return Ok(()); };
        let add = |roles: &mut FrameIntegerPositions, key: String, kind: &TypeRef| -> Result<(), SliceFailure> {
            if let Some(value) = frame.get(&key) {
                let leaves = super::expression_execution::declared_paused_integer_positions(program, value, kind);
                if !leaves.is_empty() && roles.insert(key, leaves).is_some() { return Err(SliceFailure::CustodyConflict); }
            }
            Ok(())
        };
        if let Some(kind) = self.value_last_source.and_then(|expr| plan.expressions.get(&expr.id)) {
            add(roles, format!("{prefix}last"), kind)?;
        }
        for (index, branch) in self.returns.iter().enumerate() {
            if matches!(branch.prior_try, PriorTryBinding::Value) || branch.pattern.is_some() {
                let statement = branch.cursor.previous().ok_or(SliceFailure::CustodyConflict)?;
                if matches!(branch.prior_try, PriorTryBinding::Value) {
                    if !matches!(statement, Stmt::Try { mode: ddonirang_lang::TryMode::Probe, .. }) { return Err(SliceFailure::CustodyConflict); }
                    if let Some(kind) = plan.branch_previous_types.get(&(statement.id(), "그것".into())) {
                        add(roles, format!("{prefix}branch/{index}/rollback/try"), kind)?;
                        add(roles, format!("{prefix}try/{index}"), kind)?;
                    }
                }
                if let Some(pattern) = &branch.pattern {
                    for (slot, (name, saved)) in pattern.previous.iter().enumerate() {
                        if !*saved { continue; }
                        let declared = match statement {
                            Stmt::Try { mode: ddonirang_lang::TryMode::Recovery { cause_span: Some(_) }, .. } => name == "까닭",
                            Stmt::SumMatch { arms, .. } => arms.iter().any(|arm| arm.binder.iter().any(|binder| &binder.pin == name)),
                            _ => false,
                        };
                        if !declared { return Err(SliceFailure::CustodyConflict); }
                        if let Some(kind) = plan.branch_previous_types.get(&(statement.id(), name.clone())) {
                            add(roles, format!("{prefix}branch/{index}/rollback/pattern/{slot}"), kind)?;
                        }
                    }
                }
            }
            if let Some(ReboundLoop::ForEach(iteration)) = &branch.iteration {
                iteration.source_integer_positions(program, &format!("{prefix}branch/{index}"), frame, roles)?;
            }
        }
        if let Some(ReboundLoop::ForEach(iteration)) = &self.scheduled {
            iteration.source_integer_positions(program, &format!("{prefix}scheduled"), frame, roles)?;
        }
        Ok(())
    }

    pub(super) fn restore_branch_state(&mut self, frame: &mut FrameLocalValues, prefix: &str, value_source: PausedViewSource<'_>) -> Result<(), SliceFailure> {
        for (index, branch) in self.returns.iter_mut().enumerate() {
            let owner = format!("{prefix}branch/{index}");
            if let Some(iteration) = branch.iteration.take() {
                branch.iteration = Some(iteration.restore_foreach(frame, &owner, value_source)?);
            }
            let rollback = format!("{owner}/rollback/");
            let previous_try_value = branch.prior_try.restore(frame, &rollback, value_source)?;
            let pattern = branch.pattern.as_ref().map(|scope| scope.restore(frame, &rollback, value_source)).transpose()?;
            branch.unwind = Some(BranchUnwind { previous_try_value, pattern });
        }
        if let Some(iteration) = self.scheduled.take() {
            self.scheduled = Some(iteration.restore_foreach(frame, &format!("{prefix}scheduled"), value_source)?);
        }
        Ok(())
    }
}

fn value_expression(statement: &Stmt) -> Option<&Expr> {
    match statement {
        Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => Some(expr),
        _ => None,
    }
}

// A completed value branch may have returned to its parent cursor. Only
// final expressions of value-producing branches of the preceding statement
// can then own the saved last value. Loops reset it on exit.
fn statement_admits_last_source(statement: &Stmt, id: NodeId) -> bool {
    let mut pending = vec![statement];
    while let Some(statement) = pending.pop() {
        if value_expression(statement).is_some_and(|expr| expr.id == id) { return true; }
        match statement {
            Stmt::If { then_body, else_body, .. } => {
                pending.extend(then_body.stmts.last());
                pending.extend(else_body.as_ref().and_then(|body| body.stmts.last()));
            }
            Stmt::Choose { branches, else_body, .. } => {
                pending.extend(branches.iter().filter_map(|branch| branch.body.stmts.last()));
                pending.extend(else_body.stmts.last());
            }
            Stmt::RequiredBlock { body, .. } | Stmt::Try { mode: ddonirang_lang::TryMode::Probe, body, .. } => {
                pending.extend(body.stmts.last());
            }
            _ => {}
        }
    }
    false
}

impl BodyControlPosition {
    pub(super) fn valid_for_source(&self, source: &SliceSource<'_>) -> bool {
        self.rollback_branches.len() == self.branches.len()
            && (!self.rollback_scheduled || self.scheduled.is_some())
            && (self.pending_request.is_none() || self.awaiting_operand)
            && self.next.resolve(source).is_some()
            && self.branches.iter().all(|branch| branch.return_to.resolve(source).is_some()
                && branch.iteration.as_ref().is_none_or(|position| position.resolve(source).is_some()))
            && self.scheduled.as_ref().is_none_or(|position| {
                !matches!(position, LoopPosition::While { .. }) && position.resolve(source).is_some()
            })
    }

    pub(super) fn resolve_cursors<'body>(
        &self, source: &SliceSource<'body>,
    ) -> Option<ReboundBodyCursors<'body>> {
        let scheduled = match &self.scheduled {
            Some(LoopPosition::While { .. }) => return None,
            Some(position) => Some(position.resolve(source)?),
            None => None,
        };
        let next = self.next.resolve(source)?;
        let pending_request = match &self.pending_request {
            Some(request) => Some(request.resolve_statement(next.previous()?)?),
            None => None,
        };
        let value_last_source = match self.value_last_source {
            Some(id) => {
                if !statement_admits_last_source(next.previous()?, id) { return None; }
                Some(source.expression(id)?)
            }
            None => None,
        };
        Some(ReboundBodyCursors {
            next, value_last_source,
            returns: self.branches.iter().map(|branch| {
                let iteration = match &branch.iteration {
                    Some(position) => Some(position.resolve(source)?),
                    None => None,
                };
                Some(ReboundBranch {
                    cursor: branch.return_to.resolve(source)?, iteration, has_scope: branch.has_scope,
                    prior_try: branch.prior_try, pattern: branch.pattern.clone(), unwind: None,
                })
            }).collect::<Option<_>>()?,
            scheduled,
            requires_live_body: (self.awaiting_operand && pending_request.is_none()) || self.has_contract,
            awaiting_unresolved: self.awaiting_operand && pending_request.is_none(),
            pending_request,
            rollback_branches: self.rollback_branches.clone(),
            rollback_scheduled: self.rollback_scheduled,
        })
    }
}

pub(super) struct BodyJobs<'body> {
    remaining: BodyCursor<'body>,
    branches: Vec<BranchContinuation<'body>>,
    pending: Option<PendingBodyWork<'body>>,
    next_iteration: Option<PendingIteration<'body>>,
}

impl<'body> BodyJobs<'body> {
    pub(super) fn new(body: &'body Body) -> Self {
        Self::with_cursor(BodyCursor::new(body))
    }

    pub(super) fn root(statement: &'body Stmt) -> Self {
        Self::with_cursor(BodyCursor::single(statement))
    }

    fn with_cursor(remaining: BodyCursor<'body>) -> Self {
        Self { remaining, branches: Vec::new(), pending: None, next_iteration: None }
    }

    pub(super) fn live_promises(&self) -> Option<LivePromises> {
        if self.branches.iter().any(|branch| branch.contract.is_some())
            || (self.remaining.old_values.is_empty()
                && self.branches.iter().all(|branch| branch.remaining.old_values.is_empty())) {
            return None;
        }
        let frames = std::iter::once(&self.remaining)
            .chain(self.branches.iter().map(|branch| &branch.remaining))
            .map(|cursor| (cursor.position, cursor.old_values.clone())).collect();
        Some(LivePromises { frames })
    }

    pub(super) fn control_position(&self) -> BodyControlPosition {
        BodyControlPosition {
            next: self.remaining.position,
            value_last_source: None,
            branches: self.branches.iter().map(|branch| BranchPosition {
                return_to: branch.remaining.position,
                iteration: branch.iteration.as_ref().map(BodyLoop::position),
                has_scope: branch.has_scope,
                prior_try: PriorTryBinding::from_binding(&branch.previous_try_value),
                pattern: branch.sum_pattern_scope.as_ref().map(PatternScopePosition::from_scope),
            }).collect(),
            scheduled: self.next_iteration.as_ref().map(PendingIteration::position),
            awaiting_operand: self.pending.is_some(),
            pending_request: self.pending.as_ref().and_then(PendingBodyWork::checkpoint).map(|capture| capture.position),
            // A source position alone cannot rebuild an open promise.
            has_contract: !self.remaining.old_values.is_empty()
                || self.branches.iter().any(|branch| branch.contract.is_some()
                    || !branch.remaining.old_values.is_empty()),
            rollback_branches: self.branches.iter().map(|branch| branch.snapshot.is_some()).collect(),
            rollback_scheduled: self.next_iteration.as_ref().and_then(PendingIteration::snapshot).is_some(),
        }
    }

    pub(super) fn rollback_frames(&self) -> Option<BodyRollbackFrames<&EvalFrameSnapshot>> {
        if self.branches.iter().any(|branch| branch.contract.is_some()) { return None; }
        let (pending, assignment) = match &self.pending {
            Some(request) => { let capture = request.checkpoint()?; (capture.snapshot, capture.assignment) }
            None => (None, None),
        };
        Some(BodyRollbackFrames {
            branches: self.branches.iter().map(|branch| branch.snapshot.as_deref()).collect(),
            scheduled: self.next_iteration.as_ref().and_then(PendingIteration::snapshot), pending, assignment,
        })
    }

    pub(super) fn source_bound_operand_slots(&mut self) -> Vec<(String, &mut Value)> {
        let mut slots = Vec::new();
        for (index, branch) in self.branches.iter_mut().enumerate() {
            let key = format!("branch/{index}");
            slots.extend(branch_operand_slots(&key, &mut branch.iteration, &mut branch.previous_try_value));
            if let Some(scope) = &mut branch.sum_pattern_scope {
                slots.extend(scope.previous.iter_mut().enumerate().filter_map(|(slot, (_, value))| {
                    value.as_mut().map(|value| (format!("{key}/rollback/pattern/{slot}"), value))
                }));
            }
        }
        if let Some(PendingIteration::ForEach { state, .. }) = &mut self.next_iteration {
            slots.extend(state.operand_slots("scheduled"));
        }
        slots
    }

    pub(super) fn replace_cursors(&mut self, cursors: ReboundBodyCursors<'body>) {
        debug_assert_eq!(self.branches.len(), cursors.returns.len());
        self.remaining.rebind(cursors.next);
        for (branch, rebound) in self.branches.iter_mut().zip(cursors.returns) {
            branch.remaining.rebind(rebound.cursor);
            branch.has_scope = rebound.has_scope;
            let unwind = rebound.unwind.expect("admitted branch unwind");
            branch.previous_try_value = unwind.previous_try_value;
            branch.sum_pattern_scope = unwind.pattern;
            if let Some(iteration) = rebound.iteration {
                iteration.install_active(branch.iteration.as_mut().expect("matched active iteration"));
            }
        }
        if let Some(iteration) = cursors.scheduled {
            iteration.install_scheduled(self.next_iteration.as_mut().expect("matched scheduled iteration"));
        }
    }

    #[cfg(test)]
    pub(super) fn scheduled_foreach_position(&self) -> Option<(NodeId, u64, usize)> {
        match &self.next_iteration {
            Some(PendingIteration::ForEach { state, .. }) => Some((
                state.items.position.statement, state.items.position.next_item, (state.items.position.item_count - state.items.position.next_item) as usize,
            )),
            _ => None,
        }
    }
}

fn branch_operand_slots<'value>(
    key: &str, iteration: &'value mut Option<BodyLoop<'_>>, previous: &'value mut Option<Option<Value>>,
) -> Vec<(String, &'value mut Value)> {
    let mut slots = match iteration {
        Some(BodyLoop::ForEach(state)) => state.operand_slots(key),
        _ => Vec::new(),
    };
    if let Some(Some(value)) = previous {
        slots.push((format!("{key}/rollback/try"), value));
    }
    slots
}

pub(super) struct ValueBodyJobs<'body> {
    remaining: BodyCursor<'body>,
    branches: Vec<ValueBranch<'body>>,
    last: Value,
    last_source: Option<NodeId>,
    has_scope: bool,
    next_iteration: Option<PendingIteration<'body>>,
    paused_statement: Option<Box<ValueStatementBody<'body>>>,
}

impl<'body> ValueBodyJobs<'body> {
    pub(super) fn has_scope(&self) -> bool { self.has_scope }

    fn at_result_position(&self) -> bool {
        self.remaining.peek().is_none() && self.branches.iter()
            .all(|branch| branch.iteration.is_none() && branch.remaining.peek().is_none())
    }

    pub(super) fn rollback_frames(&self) -> Option<BodyRollbackFrames<&EvalFrameSnapshot>> {
        if self.paused_statement.is_some() || self.branches.iter().any(|branch| branch.contract.is_some()) {
            return None;
        }
        Some(BodyRollbackFrames {
            branches: self.branches.iter().map(|branch| branch.snapshot.as_deref()).collect(),
            scheduled: self.next_iteration.as_ref().and_then(PendingIteration::snapshot), pending: None, assignment: None,
        })
    }

    pub(super) fn operand_slots(&mut self, include_foreach: bool, include_local_try: bool) -> Vec<(String, &mut Value)> {
        let mut slots = vec![("last".into(), &mut self.last)];
        for (index, branch) in self.branches.iter_mut().enumerate() {
            if include_foreach {
                slots.extend(branch_operand_slots(
                    &format!("branch/{index}"), &mut branch.iteration, &mut branch.previous_try_value,
                ));
            } else if let Some(Some(value)) = branch.previous_try_value.as_mut().filter(|_| include_local_try) {
                slots.push((format!("try/{index}"), value));
            }
        }
        if let Some(PendingIteration::ForEach { state, .. }) = self.next_iteration.as_mut().filter(|_| include_foreach) {
            slots.extend(state.operand_slots("scheduled"));
        }
        if let Some(statement) = self.paused_statement.as_mut().filter(|_| include_foreach) {
            slots.extend(statement.jobs.source_bound_operand_slots().into_iter()
                .map(|(key, value)| (format!("statement/{key}"), value)));
        }
        slots
    }

    pub(super) fn control_position(&self) -> (BodyControlPosition, Option<BodyControlPosition>) {
        let body = BodyControlPosition {
            next: self.remaining.position,
            value_last_source: self.last_source,
            branches: self.branches.iter().map(|branch| BranchPosition {
                return_to: branch.remaining.position,
                iteration: branch.iteration.as_ref().map(BodyLoop::position),
                has_scope: branch.has_scope,
                prior_try: PriorTryBinding::from_binding(&branch.previous_try_value),
                pattern: None,
            }).collect(),
            scheduled: self.next_iteration.as_ref().map(PendingIteration::position),
            awaiting_operand: false,
            pending_request: None,
            // A source position alone cannot rebuild an open promise.
            has_contract: !self.remaining.old_values.is_empty()
                || self.branches.iter().any(|branch| branch.contract.is_some()
                    || !branch.remaining.old_values.is_empty()),
            rollback_branches: self.branches.iter().map(|branch| branch.snapshot.is_some()).collect(),
            rollback_scheduled: self.next_iteration.as_ref().and_then(PendingIteration::snapshot).is_some(),
        };
        (body, self.paused_statement.as_ref().map(|statement| statement.jobs.control_position()))
    }

    pub(super) fn replace_cursors(
        &mut self, cursors: ReboundBodyCursors<'body>, statement: Option<ReboundBodyCursors<'body>>,
    ) {
        debug_assert_eq!(self.branches.len(), cursors.returns.len());
        self.last_source = cursors.value_last_source.map(|expr| expr.id);
        self.remaining.rebind(cursors.next);
        for (branch, rebound) in self.branches.iter_mut().zip(cursors.returns) {
            branch.remaining.rebind(rebound.cursor);
            branch.has_scope = rebound.has_scope;
            let unwind = rebound.unwind.expect("admitted value branch unwind");
            debug_assert!(unwind.pattern.is_none());
            branch.previous_try_value = unwind.previous_try_value;
            if let Some(iteration) = rebound.iteration {
                iteration.install_active(branch.iteration.as_mut().expect("matched active iteration"));
            }
        }
        if let Some(iteration) = cursors.scheduled {
            iteration.install_scheduled(self.next_iteration.as_mut().expect("matched scheduled iteration"));
        }
        if let Some(cursors) = statement {
            self.paused_statement.as_mut().expect("matched paused statement").jobs.replace_cursors(cursors);
        }
    }

    #[cfg(test)]
    pub(super) fn has_paused_statement(&self) -> bool {
        self.paused_statement.is_some()
    }
}

struct ValueBranch<'body> {
    remaining: BodyCursor<'body>,
    has_scope: bool,
    previous_try_value: Option<Option<Value>>,
    contract: Option<ContractBranch<'body>>,
    iteration: Option<BodyLoop<'body>>,
    snapshot: Option<Box<EvalFrameSnapshot>>,
}

pub(super) enum ValueBodyPending<'body> {
    DeclBlock(Box<DeclBlockWork<'body>>),
    IndexedWrite(Box<IndexedWrite<'body>>),
    IndexedResultFlow(Box<IndexedResultFlow<'body>>),
    SumSubject {
        arms: &'body [ddonirang_lang::ast::SumMatchArm],
        default_body: Option<&'body Body>,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    GuardCondition {
        condition: NodeId,
        body: &'body Body,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    StatementBody(Box<ValueStatementBody<'body>>),
    ContractTest { contract: Box<DeferredContract<'body>>, after_recovery: bool },
    TryAction {
        statement: &'body Stmt,
        snapshot: Option<Box<EvalFrameSnapshot>>,
    },
    Expression { snapshot: Option<Box<EvalFrameSnapshot>> },
    Return(&'body Expr),
    If { then_body: &'body Body, else_body: Option<&'body Body>, snapshot: Option<Box<EvalFrameSnapshot>> },
    Choose { next: std::slice::Iter<'body, ddonirang_lang::ast::ChooseBranch>, body: &'body Body,
        else_body: &'body Body, snapshot: Option<Box<EvalFrameSnapshot>> },
    While { condition: &'body Expr, body: &'body Body, snapshot: Option<Box<EvalFrameSnapshot>> },
    ForEach { statement: &'body Stmt, snapshot: Option<Box<EvalFrameSnapshot>> },
    Definition { statement: &'body Stmt, plan: DefinitionPlan<'body>, snapshot: Option<Box<EvalFrameSnapshot>> },
    Assignment { statement: &'body Stmt, assignment: Box<PreparedAssignment<'body>>, snapshot: Option<Box<EvalFrameSnapshot>> },
}

// A paused child returns into an already admitted source statement. Restore
// its exact request and rollback frames without charging or evaluating it again.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct BodyRequestPosition {
    kind: BodyRequestKind,
    snapshot: bool,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum BodyRequestKind {
    Expression,
    Return,
    If,
    Choose { remaining: usize },
    While,
    ForEach,
    TryAction,
    SumSubject,
    GuardCondition,
    ContractTest { after_recovery: bool },
    Definition { top_level: bool, resource_exists: bool },
    Declaration { next_item: u64, top_level: bool, body_local: bool, resource_exists: bool },
    Assignment,
}

pub(super) struct ReboundBodyRequest<'body> {
    statement: &'body Stmt,
    kind: ReboundBodyRequestKind<'body>,
    snapshot: bool,
}

enum ReboundBodyRequestKind<'body> {
    Expression,
    Return(&'body Expr),
    If { then_body: &'body Body, else_body: Option<&'body Body> },
    Choose { next: std::slice::Iter<'body, ddonirang_lang::ast::ChooseBranch>, body: &'body Body, else_body: &'body Body },
    While { condition: &'body Expr, body: &'body Body },
    ForEach(&'body Stmt),
    TryAction(&'body Stmt),
    SumSubject { arms: &'body [ddonirang_lang::ast::SumMatchArm], default_body: Option<&'body Body> },
    GuardCondition { condition: NodeId, body: &'body Body },
    ContractTest { kind: ddonirang_lang::ContractKind, mode: ddonirang_lang::ContractMode,
        condition: &'body Expr, then_body: Option<&'body Body>, else_body: &'body Body, after_recovery: bool },
    Definition { statement: &'body Stmt, plan: DefinitionPlan<'body> },
    Declaration(DeclBlockWork<'body>),
    Assignment(ReboundAssignment<'body>),
}

impl BodyRequestPosition {
    pub(super) fn resolve<'body>(&self, body: &ReboundBodyCursors<'body>) -> Option<ReboundBodyRequest<'body>> {
        self.resolve_statement(body.next.previous()?)
    }

    fn resolve_statement<'body>(&self, statement: &'body Stmt) -> Option<ReboundBodyRequest<'body>> {
        use ReboundBodyRequestKind as Bound;
        use BodyRequestKind as Kind;
        let kind = match (&self.kind, statement) {
            (Kind::Expression, Stmt::Expr { .. } | Stmt::Show { .. } | Stmt::Inspect { .. }) => Bound::Expression,
            (Kind::Return, Stmt::Return { value, .. }) if !self.snapshot => Bound::Return(value),
            (Kind::If, Stmt::If { then_body, else_body, .. }) => Bound::If { then_body, else_body: else_body.as_ref() },
            (Kind::Choose { remaining }, Stmt::Choose { branches, else_body, .. }) => {
                let after = branches.len().checked_sub(*remaining)?;
                let current = branches.get(after.checked_sub(1)?)?;
                Bound::Choose { next: branches.get(after..)?.iter(), body: &current.body, else_body }
            }
            (Kind::While, Stmt::While { condition, body, .. }) => Bound::While { condition, body },
            (Kind::ForEach, Stmt::ForEach { .. }) => Bound::ForEach(statement),
            (Kind::TryAction, Stmt::Try { .. }) => Bound::TryAction(statement),
            (Kind::SumSubject, Stmt::SumMatch { arms, default_body, .. }) => Bound::SumSubject { arms, default_body: default_body.as_ref() },
            (Kind::GuardCondition, Stmt::Guard { condition, body, .. }) => Bound::GuardCondition { condition: condition.id, body },
            (Kind::ContractTest { after_recovery }, Stmt::Contract { kind, mode, condition, then_body, else_body, .. }) if self.snapshot =>
                Bound::ContractTest { kind: kind.clone(), mode: *mode, condition, then_body: then_body.as_ref(), else_body, after_recovery: *after_recovery },
            (Kind::Definition { top_level, resource_exists }, Stmt::Definition { id, name, type_ref, value, .. }) =>
                Bound::Definition { statement, plan: DefinitionPlan { id: *id, name, type_ref, value,
                    is_top_level_decl: *top_level, resource_exists: *resource_exists } },
            (Kind::Declaration { next_item, top_level, body_local, resource_exists }, Stmt::DeclBlock { id, items, .. }) => {
                let index = usize::try_from(next_item.checked_sub(1)?).ok()?;
                let item = items.get(index)?;
                item.value.as_ref()?;
                let mut block = DeclBlockWork::bind_between_items(statement, DeclarationPosition { statement: *id, next_item: *next_item }, None)?;
                block.pending = Some(DeclItemPlan { item, is_top_level_decl: *top_level, body_local: *body_local, resource_exists: *resource_exists });
                Bound::Declaration(block)
            }
            (Kind::Assignment, _) => Bound::Assignment(ReboundAssignment::resolve(statement)?),
            _ => return None,
        };
        Some(ReboundBodyRequest { statement, kind, snapshot: self.snapshot })
    }
}

impl<'body> ReboundBodyRequest<'body> {
    pub(super) fn can_rebuild<T>(&self, snapshot: Option<&T>, assignment: Option<&T>) -> bool {
        self.snapshot == snapshot.is_some() && matches!(self.kind, ReboundBodyRequestKind::Assignment(_)) == assignment.is_some()
    }

    pub(super) fn rebuild(self, snapshot: Option<EvalFrameSnapshot>, assignment: Option<EvalFrameSnapshot>) -> Result<Box<ValueBodyPending<'body>>, SliceFailure> {
        use ReboundBodyRequestKind as Bound;
        use ValueBodyPending as Pending;
        if !self.can_rebuild(snapshot.as_ref(), assignment.as_ref()) { return Err(SliceFailure::CustodyConflict); }
        let snapshot = snapshot.map(Box::new);
        let request = match self.kind {
            Bound::Expression => Pending::Expression { snapshot },
            Bound::Return(value) => Pending::Return(value),
            Bound::If { then_body, else_body } => Pending::If { then_body, else_body, snapshot },
            Bound::Choose { next, body, else_body } => Pending::Choose { next, body, else_body, snapshot },
            Bound::While { condition, body } => Pending::While { condition, body, snapshot },
            Bound::ForEach(statement) => Pending::ForEach { statement, snapshot },
            Bound::TryAction(statement) => Pending::TryAction { statement, snapshot },
            Bound::SumSubject { arms, default_body } => Pending::SumSubject { arms, default_body, snapshot },
            Bound::GuardCondition { condition, body } => Pending::GuardCondition { condition, body, snapshot },
            Bound::ContractTest { kind, mode, condition, then_body, else_body, after_recovery } => Pending::ContractTest {
                contract: Box::new(DeferredContract { kind, mode, condition, then_body, else_body,
                    snapshot: snapshot.ok_or(SliceFailure::CustodyConflict)? }), after_recovery,
            },
            Bound::Definition { statement, plan } => Pending::Definition { statement, plan, snapshot },
            Bound::Declaration(mut block) => { block.snapshot = snapshot; Pending::DeclBlock(Box::new(block)) }
            Bound::Assignment(rebound) => {
                let statement = rebound.statement;
                let assignment = rebound.rebuild(assignment.ok_or(SliceFailure::CustodyConflict)?);
                Pending::Assignment { statement, assignment: Box::new(assignment), snapshot }
            }
        };
        Ok(Box::new(request))
    }

    fn rebuild_statement(self, snapshot: Option<EvalFrameSnapshot>, assignment: Option<EvalFrameSnapshot>) -> Result<PendingBodyWork<'body>, SliceFailure> {
        use PendingBodyWork as Body;
        use ValueBodyPending as Value;
        let statement = self.statement;
        let work = match *self.rebuild(snapshot, assignment)? {
            Value::Expression { snapshot } => match statement {
                Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => Body::Display { expression: expr, snapshot },
                Stmt::Expr { .. } => Body::Discard { snapshot },
                _ => return Err(SliceFailure::CustodyConflict),
            },
            Value::Return(value) => Body::Return(value),
            Value::If { then_body, else_body, snapshot } => Body::Condition { then_body, else_body, snapshot },
            Value::Choose { next, body, else_body, snapshot } => Body::ChooseCondition { remaining: next, body, else_body, snapshot },
            Value::While { condition, body, snapshot } => Body::WhileCondition { condition, body, snapshot },
            Value::ForEach { statement, snapshot } => Body::ForEachIterable { statement, snapshot },
            Value::TryAction { statement, snapshot } => Body::TryAction { statement, snapshot },
            Value::SumSubject { arms, default_body, snapshot } => Body::SumSubject { arms, default_body, snapshot },
            Value::GuardCondition { condition, body, snapshot } => Body::GuardCondition { condition, body, snapshot },
            Value::ContractTest { contract, after_recovery } => Body::ContractTest { contract, after_recovery },
            Value::Definition { statement, plan, snapshot } => Body::Definition { statement, plan, snapshot },
            Value::DeclBlock(block) => Body::DeclBlock(block),
            Value::Assignment { statement, assignment, snapshot } => Body::Assignment { statement, assignment, snapshot },
            _ => return Err(SliceFailure::UnsupportedDurability),
        };
        Ok(work)
    }
}

struct BodyRequestCapture<'a> {
    position: BodyRequestPosition,
    snapshot: Option<&'a EvalFrameSnapshot>,
    assignment: Option<&'a EvalFrameSnapshot>,
}

impl<'a> BodyRequestCapture<'a> {
    fn new(kind: BodyRequestKind, snapshot: Option<&'a EvalFrameSnapshot>, assignment: Option<&'a EvalFrameSnapshot>) -> Self {
        Self { position: BodyRequestPosition { kind, snapshot: snapshot.is_some() }, snapshot, assignment }
    }

    fn declaration(block: &'a DeclBlockWork<'_>) -> Option<Self> {
        let item = block.pending.as_ref()?;
        Some(Self::new(BodyRequestKind::Declaration { next_item: block.position.next_item, top_level: item.is_top_level_decl,
            body_local: item.body_local, resource_exists: item.resource_exists }, block.snapshot.as_deref(), None))
    }

    fn assignment(assignment: &'a PreparedAssignment<'_>, snapshot: Option<&'a EvalFrameSnapshot>) -> Option<Self> {
        (assignment.selection_indices.is_empty() && assignment.expected.is_none()).then(||
            Self::new(BodyRequestKind::Assignment, snapshot, Some(assignment.snapshot.as_ref())))
    }
}

impl PendingBodyWork<'_> {
    fn checkpoint(&self) -> Option<BodyRequestCapture<'_>> {
        use BodyRequestKind as Kind;
        let (kind, snapshot) = match self {
            Self::Display { snapshot, .. } | Self::Discard { snapshot } => (Kind::Expression, snapshot.as_deref()),
            Self::Return(_) => (Kind::Return, None),
            Self::Condition { snapshot, .. } => (Kind::If, snapshot.as_deref()),
            Self::ChooseCondition { remaining, snapshot, .. } => (Kind::Choose { remaining: remaining.len() }, snapshot.as_deref()),
            Self::WhileCondition { snapshot, .. } => (Kind::While, snapshot.as_deref()),
            Self::ForEachIterable { snapshot, .. } => (Kind::ForEach, snapshot.as_deref()),
            Self::TryAction { snapshot, .. } => (Kind::TryAction, snapshot.as_deref()),
            Self::SumSubject { snapshot, .. } => (Kind::SumSubject, snapshot.as_deref()),
            Self::GuardCondition { snapshot, .. } => (Kind::GuardCondition, snapshot.as_deref()),
            Self::ContractTest { contract, after_recovery } => (Kind::ContractTest { after_recovery: *after_recovery }, Some(contract.snapshot.as_ref())),
            Self::Definition { plan, snapshot, .. } => (Kind::Definition { top_level: plan.is_top_level_decl, resource_exists: plan.resource_exists }, snapshot.as_deref()),
            Self::DeclBlock(block) => return BodyRequestCapture::declaration(block),
            Self::Assignment { assignment, snapshot, .. } => return BodyRequestCapture::assignment(assignment, snapshot.as_deref()),
            _ => return None,
        };
        Some(BodyRequestCapture::new(kind, snapshot, None))
    }
}

impl<'body> ValueBodyPending<'body> {
    fn checkpoint(&self) -> Option<BodyRequestCapture<'_>> {
        use BodyRequestKind as Kind;
        let (kind, snapshot) = match self {
            Self::Expression { snapshot } => (Kind::Expression, snapshot.as_deref()),
            Self::Return(_) => (Kind::Return, None),
            Self::If { snapshot, .. } => (Kind::If, snapshot.as_deref()),
            Self::Choose { next, snapshot, .. } => (Kind::Choose { remaining: next.len() }, snapshot.as_deref()),
            Self::While { snapshot, .. } => (Kind::While, snapshot.as_deref()),
            Self::ForEach { snapshot, .. } => (Kind::ForEach, snapshot.as_deref()),
            Self::TryAction { snapshot, .. } => (Kind::TryAction, snapshot.as_deref()),
            Self::SumSubject { snapshot, .. } => (Kind::SumSubject, snapshot.as_deref()),
            Self::GuardCondition { snapshot, .. } => (Kind::GuardCondition, snapshot.as_deref()),
            Self::ContractTest { contract, after_recovery } => (Kind::ContractTest { after_recovery: *after_recovery }, Some(contract.snapshot.as_ref())),
            Self::Definition { plan, snapshot, .. } => (Kind::Definition { top_level: plan.is_top_level_decl, resource_exists: plan.resource_exists }, snapshot.as_deref()),
            Self::DeclBlock(block) => return BodyRequestCapture::declaration(block),
            Self::Assignment { assignment, snapshot, .. } => return BodyRequestCapture::assignment(assignment, snapshot.as_deref()),
            _ => return None,
        };
        Some(BodyRequestCapture::new(kind, snapshot, None))
    }

    pub(super) fn checkpoint_position(&self) -> Option<BodyRequestPosition> {
        self.checkpoint().map(|capture| capture.position)
    }

    pub(super) fn checkpoint_rollbacks(&self) -> Option<(Option<&EvalFrameSnapshot>, Option<&EvalFrameSnapshot>)> {
        self.checkpoint().map(|capture| (capture.snapshot, capture.assignment))
    }

    pub(super) fn source_bound_operand_slots(&mut self) -> Vec<(String, &mut Value)> {
        match self {
            Self::StatementBody(statement) => statement.jobs.source_bound_operand_slots(),
            _ => Vec::new(),
        }
    }

    pub(super) fn statement_control_position(&self) -> Option<BodyControlPosition> {
        match self {
            Self::StatementBody(statement) => Some(statement.jobs.control_position()),
            _ => None,
        }
    }

    pub(super) fn replace_statement_cursors(&mut self, cursors: ReboundBodyCursors<'body>) {
        let Self::StatementBody(statement) = self else { unreachable!("matched pending statement body") };
        statement.jobs.replace_cursors(cursors);
    }
}

pub(super) enum ValueBodyStep<'body> {
    Paused,
    Evaluate(&'body Expr, Option<TypeRef>, Box<ValueBodyPending<'body>>),
    Complete(Result<ThunkResult, EvalError>),
}

pub(super) struct OpenSeedBody<'seed> {
    seed: &'seed SeedDef,
    scope: SeedInvocationScope,
    resultful: bool,
    has_local_scope: bool,
    pub(super) locals: ValueBindings,
    pub(super) jobs: BodyJobs<'seed>,
    pub(super) binding_scope_start: Option<usize>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct OpenSeedPosition {
    previous_seed: Option<String>,
    previous_callable: Option<String>,
    previous_owner: Option<String>,
    caller_pattern_bindings: Vec<String>,
    result_frame_depth: usize,
    resultful: bool,
    has_local_scope: bool,
}

impl OpenSeedPosition {
    pub(super) fn rebuild<'seed>(
        self, seed: &'seed SeedDef, jobs: BodyJobs<'seed>, result_places: &[CallableResultPlaceFrame],
    ) -> Result<Box<OpenSeedBody<'seed>>, SliceFailure> {
        let resultful = seed.result_type.is_some() || matches!(seed.seed_kind, SeedKind::ValueFunc);
        if self.resultful != resultful
            || self.result_frame_depth.checked_add(usize::from(resultful)).is_none_or(|depth| depth > result_places.len())
        {
            return Err(SliceFailure::CustodyConflict);
        }
        if resultful {
            let place = &result_places[self.result_frame_depth];
            if place.definition_id.is_some_and(|id| id != seed.id)
                || place.canonical_name != seed.canonical_name || place.result_type != seed.result_type {
                return Err(SliceFailure::CustodyConflict);
            }
        }
        Ok(Box::new(OpenSeedBody {
            seed, jobs, resultful, has_local_scope: self.has_local_scope, locals: ValueBindings::default(),
            binding_scope_start: None,
            scope: SeedInvocationScope {
                previous_seed: self.previous_seed,
                previous_callable: self.previous_callable,
                previous_owner: self.previous_owner,
                previous_source_read_scope: None,
                caller_pattern_bindings: self.caller_pattern_bindings,
                result_frame_depth: self.result_frame_depth,
                pure_callable: matches!(seed.seed_kind, SeedKind::Semssi | SeedKind::ValueFunc),
            },
        }))
    }
}

impl OpenSeedBody<'_> {
    pub(super) fn definition_id(&self) -> NodeId {
        self.seed.id
    }

    pub(super) fn is_pure_callable(&self) -> bool {
        self.scope.pure_callable
    }

    pub(super) fn paused_scope(&self) -> Option<OpenSeedPosition> {
        if self.scope.previous_source_read_scope.is_some() { return None; }
        Some(OpenSeedPosition {
            previous_seed: self.scope.previous_seed.clone(),
            previous_callable: self.scope.previous_callable.clone(),
            previous_owner: self.scope.previous_owner.clone(),
            caller_pattern_bindings: self.scope.caller_pattern_bindings.clone(),
            result_frame_depth: self.scope.result_frame_depth,
            resultful: self.resultful,
            has_local_scope: self.has_local_scope,
        })
    }
}

pub(super) struct OpenEffectBody<'body> {
    pub(super) locals: ValueBindings,
    pub(super) jobs: BodyJobs<'body>,
    has_scope: bool,
}

impl<'body> OpenEffectBody<'body> {
    pub(super) fn has_scope(&self) -> bool { self.has_scope }

    pub(super) fn rebuild(jobs: BodyJobs<'body>, has_scope: bool) -> Box<Self> {
        Box::new(Self { locals: ValueBindings::default(), jobs, has_scope })
    }
}

pub(super) struct OpenAnonymousBody<'body> {
    pub(super) locals: ValueBindings,
    pub(super) jobs: BodyJobs<'body>,
    pub(super) tail: Option<&'body Expr>,
    has_scope: bool,
    previous_seed: Option<String>,
    previous_callable: Option<String>,
    previous_owner: Option<String>,
    result_places: Vec<CallableResultPlaceFrame>,
    patterns: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct OpenAnonymousPosition {
    has_scope: bool,
    previous_seed: Option<String>,
    previous_callable: Option<String>,
    previous_owner: Option<String>,
    patterns: Vec<String>,
}

impl OpenAnonymousPosition {
    pub(super) fn rebuild<'body>(self, jobs: BodyJobs<'body>, tail: Option<&'body Expr>,
        result_places: Vec<CallableResultPlaceFrame>) -> Box<OpenAnonymousBody<'body>> {
        Box::new(OpenAnonymousBody { locals: ValueBindings::default(), jobs, tail,
            has_scope: self.has_scope, previous_seed: self.previous_seed, previous_callable: self.previous_callable,
            previous_owner: self.previous_owner, patterns: self.patterns, result_places })
    }
}

impl OpenAnonymousBody<'_> {
    pub(super) fn has_scope(&self) -> bool { self.has_scope }

    pub(super) fn paused_scope(&self) -> OpenAnonymousPosition {
        OpenAnonymousPosition { has_scope: self.has_scope, previous_seed: self.previous_seed.clone(),
            previous_callable: self.previous_callable.clone(), previous_owner: self.previous_owner.clone(),
            patterns: self.patterns.clone() }
    }

    pub(super) fn suspended_result_places(&self) -> &[CallableResultPlaceFrame] { &self.result_places }
}

pub(super) enum EnteredSeedBody<'seed> {
    Open(Box<OpenSeedBody<'seed>>),
    Ready(Value),
}

pub(super) enum BodyInput {
    Start,
    Expression(Result<Value, EvalError>),
    Statement(Result<FlowControl, EvalError>),
}

pub(super) enum BodyStep<'body> {
    Paused,
    Expression(&'body Expr, Option<TypeRef>),
    Statement(&'body Stmt),
    Complete(Result<FlowControl, EvalError>),
}

// F4: statement-specific scratch exists only for the selected tail-match arm.
#[inline(never)]
fn in_statement_frame<F>(arm: F) -> Result<FlowControl, EvalError>
where
    F: FnOnce() -> Result<FlowControl, EvalError>,
{
    arm()
}

impl<'a> EvalContext<'a> {
    fn eval_replacement_value(
        &mut self, locals: &mut ValueBindings, destination: &Expr, producer: &Expr,
    ) -> Result<Value, EvalError> {
        // Only a source-admitted scalar use can request widening. Selection
        // evaluation and the existing atomic write remain in their caller.
        if let Some(expected) = self.replacement_expected_type(destination, producer) {
            self.eval_expr_expected(locals, producer, &expected)
        } else {
            self.eval_expr(locals, producer)
        }
    }


    fn replacement_expected_type(&self, destination: &Expr, producer: &Expr) -> Option<TypeRef> {
        self.program.numeric_constraint_plan.as_ref()
            .filter(|plan| plan.integer_widenings.contains(&producer.id))
            .and_then(|plan| plan.expressions.get(&destination.id))
            .cloned()
    }

    pub(super) fn eval_seed(&mut self, seed: &SeedDef, args: Vec<Value>) -> Result<Value, EvalError> {
        self.eval_seed_invocation(seed, args, false)
    }

    pub(super) fn eval_project_entry(&mut self, seed: &SeedDef) -> Result<Value, EvalError> {
        self.eval_seed_invocation(seed, Vec::new(), true)
    }

    fn eval_seed_invocation(
        &mut self, seed: &SeedDef, args: Vec<Value>, project_entry: bool,
    ) -> Result<Value, EvalError> {
        match self.begin_seed_execution(seed, args, project_entry)? {
            EnteredSeedBody::Open(body) => self.run_seed_body(body),
            EnteredSeedBody::Ready(value) => Ok(value),
        }
    }

    pub(super) fn begin_seed_execution<'seed>(
        &mut self, seed: &'seed SeedDef, args: Vec<Value>, project_entry: bool,
    ) -> Result<EnteredSeedBody<'seed>, EvalError> {
        self.work_cost.borrow_mut().charge_dispatch()?;
        self.enter_seed_body(seed, args, project_entry, &[])
    }

    pub(super) fn eval_seed_after_dispatch(
        &mut self,
        seed: &SeedDef,
        args: Vec<Value>,
    ) -> Result<Value, EvalError> {
        self.eval_seed_after_dispatch_with_producers(seed, args, &[])
    }

    pub(super) fn eval_seed_after_dispatch_with_producers(
        &mut self, seed: &SeedDef, args: Vec<Value>, producers: &[Option<StorageProducer>],
    ) -> Result<Value, EvalError> {
        self.validate_ordinary_seed_entry(seed)?;
        self.eval_seed_body(seed, args, producers)
    }

    fn validate_ordinary_seed_entry(&self, seed: &SeedDef) -> Result<(), EvalError> {
        if self.project_entry_seed.is_some_and(|entry| {
            entry.id == seed.id && entry.canonical_name == seed.canonical_name
                && entry.body.as_ref().and_then(super::first_lifecycle_hook).is_some()
        }) {
            return Err(EvalError::Lifecycle {
                code: "E_PROJECT_HOOK_START_ORDINARY_CALL",
                message: "실행 훅이 있는 시작 정의는 얽음의 시작으로만 실행할 수 있습니다".into(),
            });
        }
        Ok(())
    }

    pub(super) fn enter_static_seed_body<'seed>(
        &mut self, seed: &'seed SeedDef, args: Vec<Value>, producers: &[Option<StorageProducer>],
    ) -> Result<EnteredSeedBody<'seed>, EvalError> {
        self.enter_seed_body(seed, args, false, producers)
    }

    fn enter_seed_body<'seed>(
        &mut self, seed: &'seed SeedDef, args: Vec<Value>, project_entry: bool, producers: &[Option<StorageProducer>],
    ) -> Result<EnteredSeedBody<'seed>, EvalError> {
        self.work_cost.borrow_mut().enter_call()?;
        let result = self.enter_seed_body_with_cost(seed, args, project_entry, producers);
        if !matches!(result, Ok(EnteredSeedBody::Open(_))) {
            self.work_cost.borrow_mut().exit_call();
        }
        result
    }

    fn enter_seed_body_with_cost<'seed>(
        &mut self, seed: &'seed SeedDef, args: Vec<Value>, project_entry: bool, producers: &[Option<StorageProducer>],
    ) -> Result<EnteredSeedBody<'seed>, EvalError> {
        if !project_entry {
            self.validate_ordinary_seed_entry(seed)?;
        }
        let resultful = seed.result_type.is_some() || matches!(seed.seed_kind, SeedKind::ValueFunc);
        let scope = self.begin_seed_invocation(seed, &args, resultful)?;
        match self.prepare_seed_body(seed, args, resultful, producers) {
            Ok(PreparedSeedBody::Statements { body, locals }) => {
                let has_local_scope = self.enter_local_body_scope(&locals, true);
                Ok(EnteredSeedBody::Open(Box::new(OpenSeedBody {
                    seed, scope, resultful, has_local_scope, locals, jobs: BodyJobs::new(body),
                    binding_scope_start: has_local_scope.then_some(self.binding_type_scopes.len() - 1),
                })))
            }
            outcome => {
                let result = match outcome {
                    Ok(PreparedSeedBody::Ready(value)) => { self.completed_storage_producer = None; Ok(value) },
                    Ok(PreparedSeedBody::Piecewise { expression, mut locals }) => {
                        self.eval_expr(&mut locals, &expression).and_then(|value| {
                            let producer = self.result_storage_producer(&locals, expression.id, &expression, false);
                            self.finish_seed_invocation(seed, resultful, FlowControl::Return(Some(value), producer))
                        })
                    }
                    Err(error) => Err(error),
                    Ok(PreparedSeedBody::Statements { .. }) => unreachable!(),
                };
                self.end_seed_invocation(scope);
                let result = result.and_then(Self::check_seed_result_escape);
                if result.is_err() { self.completed_storage_producer = None; }
                result.map(EnteredSeedBody::Ready)
            }
        }
    }

    pub(super) fn leave_static_seed_body(
        &mut self, mut body: OpenSeedBody<'_>, result: Result<FlowControl, EvalError>,
    ) -> Result<Value, EvalError> {
        if body.has_local_scope {
            self.exit_local_body_scope(&mut body.locals, true);
        }
        let result = result.and_then(|flow| self.finish_seed_invocation(body.seed, body.resultful, flow));
        self.end_seed_invocation(body.scope);
        self.work_cost.borrow_mut().exit_call();
        let result = result.and_then(Self::check_seed_result_escape);
        if result.is_err() { self.completed_storage_producer = None; }
        result
    }

    fn eval_seed_body(&mut self, seed: &SeedDef, args: Vec<Value>, producers: &[Option<StorageProducer>]) -> Result<Value, EvalError> {
        let resultful =
            seed.result_type.is_some() || matches!(seed.seed_kind, SeedKind::ValueFunc);
        let scope = self.begin_seed_invocation(seed, &args, resultful)?;
        let result = self.eval_seed_in_scope(seed, args, resultful, producers);
        self.end_seed_invocation(scope);
        let result = result.and_then(Self::check_seed_result_escape);
        if result.is_err() { self.completed_storage_producer = None; }
        result
    }

    fn check_seed_result_escape(value: Value) -> Result<Value, EvalError> {
        if value.contains_source_read_ref() {
            Err("E_SOURCE_SNAPSHOT_ESCAPE: 원문 참조를 호출 밖으로 반환할 수 없습니다".to_string().into())
        } else {
            Ok(value)
        }
    }

    fn begin_seed_invocation(
        &mut self, seed: &SeedDef, args: &[Value], resultful: bool,
    ) -> Result<SeedInvocationScope, EvalError> {
        if self.program.identity_calculations.is_erased_seed(seed) {
            if args.len()!=1 {return Err("E_PROOF_STRUCTURE_CONSUMPTION: 실제 값 입력 하나가 필요합니다".to_string().into());}
            self.check_param_type(&seed.params[0],&args[0])?;
        }
        if !seed.type_params.is_empty() {
            return Err("E_GENERIC_RESOLUTION_UNSUPPORTED: 호출별 정적 씨자리 결속이 아직 공급되지 않았습니다"
                .to_string().into());
        }
        if args.iter().any(Value::contains_source_read_ref) {
            return Err("E_SOURCE_SNAPSHOT_ESCAPE: 다른 호출에 원문 참조를 넘길 수 없습니다".to_string().into());
        }
        self.completed_storage_producer = None;
        let previous_seed = self.current_seed_name.clone();
        let previous_callable = self.active_callable_name.clone();
        let previous_owner = self.current_owner_identity.clone();
        let result_frame_depth = self.result_place_frames.len();
        if resultful {
            self.invocation_ordinal = self
                .invocation_ordinal
                .checked_add(1)
                .ok_or_else(|| EvalError::Message("E_INVOCATION_IDENTITY_OVERFLOW".to_string()))?;
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"ddonirang.resultplace.invocation.v1");
            internal_hash_text(&mut hasher, &seed.canonical_name);
            hasher.update(&seed.id.to_le_bytes());
            hasher.update(&self.invocation_ordinal.to_le_bytes());
            self.result_place_frames.push(CallableResultPlaceFrame {
                definition_id: Some(seed.id),
                canonical_name: seed.canonical_name.clone(),
                _invocation_identity: hasher.finalize().to_hex().to_string(),
                result_type: seed.result_type.clone(),
                place: ResultPlace::new(),
                producer: None,
            });
        }
        let pure_callable = matches!(seed.seed_kind, SeedKind::Semssi | SeedKind::ValueFunc);
        self.pure_seed_depth += usize::from(pure_callable);
        self.current_seed_name = Some(seed.canonical_name.clone());
        self.active_callable_name = Some(seed.canonical_name.clone());
        let previous_source_read_scope = self.source_read_scope.take();
        if matches!(&seed.seed_kind, SeedKind::Named(kind) if kind == "임자") {
            self.current_owner_identity = Some(seed.canonical_name.clone());
        }
        self.enter_const_scope();
        let caller_pattern_bindings = std::mem::take(&mut self.sum_pattern_bindings);
        Ok(SeedInvocationScope {
            previous_seed,
            previous_callable,
            previous_owner,
            previous_source_read_scope,
            caller_pattern_bindings,
            result_frame_depth,
            pure_callable,
        })
    }

    fn end_seed_invocation(&mut self, scope: SeedInvocationScope) {
        self.pure_seed_depth -= usize::from(scope.pure_callable);
        self.result_place_frames.truncate(scope.result_frame_depth);
        self.exit_const_scope();
        self.sum_pattern_bindings = scope.caller_pattern_bindings;
        self.current_seed_name = scope.previous_seed;
        self.active_callable_name = scope.previous_callable;
        self.current_owner_identity = scope.previous_owner;
        self.source_read_scope = scope.previous_source_read_scope;
    }

    fn bind_seed_invocation_arguments(
        &mut self, seed: &SeedDef, args: Vec<Value>, producers: &[Option<StorageProducer>],
    ) -> Result<ValueBindings, EvalError> {
        let mut locals = ValueBindings::default();
        if let Some(graph)=&self.active_function_graph{
            let bindings=graph.callee_globals(seed.id).ok_or_else(||EvalError::from("E_FUNCTION_CALL_OWNER: 봉인한 함수 정의의 갈무리 문맥이 없습니다".to_string()))?;
            let values=self.active_function_sources.as_ref().ok_or_else(||EvalError::from("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 실제 갈무리 값 공급이 없습니다".to_string()))?;
            for binding in bindings{
                let value=values.get(&binding.declaration).ok_or_else(||EvalError::from("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 실제 선언의 갈무리 값이 없습니다".to_string()))?;
                ddonirang_lang::runtime::check_value_type(value,&binding.kind).map_err(|_|EvalError::from("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 갈무리 입력씨가 다릅니다".to_string()))?;
                locals.insert(binding.name.clone(),value.clone());
            }
        }

        if seed.params.len() != args.len() {
            return Err(format!(
                "함수 '{}' 인자 수 불일치: 기대 {}, 실제 {}",
                seed.canonical_name,
                seed.params.len(),
                args.len()
            )
            .into());
        }
        for (index, (param, arg)) in seed.params.iter().zip(args).enumerate() {
            self.check_param_type(param, &arg)?;
            let arg = super::numeric_values::bind_declared_exact_number(arg, &param.type_ref)?;
            self.current_binding_types_mut().insert(
                param.pin_name.clone(), (param.type_ref.clone(), param.optional),
            );
            if super::evaluation_context::broad_storage_binding(self.program, &param.type_ref) {
                if let Some(producer) = producers.get(index).cloned().flatten() {
                    self.current_binding_types_mut().set_producer(&param.pin_name, Some(producer));
                }
            }
            locals.insert(param.pin_name.clone(), arg);
        }
        super::role_evidence::bound(seed, &locals);
        Ok(locals)
    }

    fn eval_seed_in_scope(
        &mut self, seed: &SeedDef, args: Vec<Value>, resultful: bool, producers: &[Option<StorageProducer>],
    ) -> Result<Value, EvalError> {
        let out = match self.prepare_seed_body(seed, args, resultful, producers)? {
            PreparedSeedBody::Ready(value) => { self.completed_storage_producer = None; return Ok(value); },
            PreparedSeedBody::Statements { body, mut locals } => {
                self.with_local_body_scope(&mut locals, true, |context, locals| {
                    context.eval_body_unscoped(locals, body)
                })?
            }
            PreparedSeedBody::Piecewise { expression, mut locals } => {
                let value = self.eval_expr(&mut locals, &expression)?;
                let producer = self.result_storage_producer(&locals, expression.id, &expression, false);
                FlowControl::Return(Some(value), producer)
            }
        };
        self.finish_seed_invocation(seed, resultful, out)
    }

    fn prepare_seed_body<'seed>(
        &mut self, seed: &'seed SeedDef, args: Vec<Value>, resultful: bool, producers: &[Option<StorageProducer>],
    ) -> Result<PreparedSeedBody<'seed>, EvalError> {
        if self.aborted {
            return if resultful {
                Err("E_RESULTPLACE_ABORTED: 중단된 결과 호출은 성공 결과를 게시할 수 없습니다"
                    .to_string()
                    .into())
            } else {
                Ok(PreparedSeedBody::Ready(Value::None))
            };
        }
        let locals = self.bind_seed_invocation_arguments(seed, args, producers)?;
        if self.program.program.origin.piecewise_definitions.contains_key(&seed.id) {
            let input = seed.params.first().and_then(|pin| locals.get(&pin.pin_name))
                .ok_or_else(|| EvalError::Message("조건별 계산: 실제 입력이 없습니다".into()))?;
            let expression = self.program.piecewise_calculations
                .selected_expression(&self.program.source_identity, seed, input)
                .map_err(|message| EvalError::PiecewiseApplication {
                    error: Box::new(EvalError::from(message)),
                })?;
            if let Some(expression) = expression {
                // Only the selected expression reaches the common evaluator.
                return Ok(PreparedSeedBody::Piecewise { expression: Box::new(expression), locals });
            }
        }
        if let Some(body) = &seed.body {
            return Ok(PreparedSeedBody::Statements { body, locals });
        }
        if resultful {
            Err(format!(
                "E_RESULTPLACE_UNASSIGNED: 결과 호출 '{}'의 본문이 없습니다",
                seed.canonical_name
            ).into())
        } else {
            Ok(PreparedSeedBody::Ready(Value::None))
        }
    }

    fn finish_seed_invocation(
        &mut self, seed: &SeedDef, resultful: bool, out: FlowControl,
    ) -> Result<Value, EvalError> {
        self.completed_storage_producer = None;
        let (out_value, producer) = match out {
            FlowControl::Continue => (None, None),
            FlowControl::Return(value, producer) => (value, producer),
            FlowControl::ContinueLoop(span) => return Err(self.continue_outside_loop(span)),
            FlowControl::Break(_) => {
                return Err("멈추기는 반복 안에서만 사용할 수 있습니다"
                    .to_string()
                    .into())
            }
        };
        if resultful {
            // Unwind to the recovery statement without publishing a result place.
            // The abort flag stays set until that statement restores the call boundary.
            if self.aborted && self.short_promise_abort.is_some() {
                return Ok(Value::None);
            }
            if self.aborted || self.guard_rejected {
                return Err("E_RESULTPLACE_ABORTED: 중단된 호출은 성공 결과를 게시할 수 없습니다"
                    .to_string()
                    .into());
            }
            if let Some(value) = out_value {
                self.assign_current_result_place(value, producer)?;
            }
            if let Some(producer) = self.result_place_frames.last().and_then(|frame| frame.producer.clone()) {
                self.completed_storage_producer = Some((seed.id, producer));
            }
            self.result_place_frames
                .last()
                .and_then(|frame| frame.place.value())
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "E_RESULTPLACE_UNASSIGNED: 결과 호출 '{}'의 결과 자리가 배정되지 않았습니다",
                        seed.canonical_name
                    )
                    .into()
                })
        } else if matches!(seed.seed_kind, SeedKind::Umjikssi) {
            Ok(Value::None)
        } else {
            let mut value = out_value.unwrap_or(Value::None);
            if let Some(result_type) = &seed.result_type {
                if let Err(detail) = self.check_value_type(&value, result_type) {
                    return Err(type_mismatch_error(
                        &format!("{} 결과", seed.canonical_name),
                        &detail.expected,
                        &detail.actual,
                    ));
                }
                value = super::numeric_values::bind_declared_exact_number(value, result_type)?;
            }
            Ok(value)
        }
    }

    pub(super) fn owns_pure_local_bindings(&self) -> bool {
        if self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
            return false;
        }
        self.active_callable_name.as_ref()
            .filter(|name| self.current_seed_name.as_ref() == Some(*name))
            .and_then(|name| self.program.functions.get(name))
            .is_some_and(|seed| matches!(seed.seed_kind, SeedKind::Semssi | SeedKind::ValueFunc))
    }

    pub(super) fn assign_current_result_place(&mut self, mut value: Value, producer: Option<StorageProducer>) -> Result<(), EvalError> {
        let current_name = self
            .current_seed_name
            .as_deref()
            .ok_or_else(|| EvalError::Message("E_RESULTPLACE_ABSENT".to_string()))?;
        let frame = self
            .result_place_frames
            .last_mut()
            .filter(|frame| frame.canonical_name == current_name)
            .ok_or_else(|| {
                EvalError::Message(
                    "E_RESULTPLACE_CAPTURE_FORBIDDEN: 바깥 호출의 결과 자리를 쓸 수 없습니다"
                        .to_string(),
                )
            })?;
        if let Some(result_type) = &frame.result_type {
            if let Err(detail) = self.program.check_value_type(&value, result_type) {
                return Err(type_mismatch_error(
                    &format!("{} 결과", frame.canonical_name),
                    &detail.expected,
                    &detail.actual,
                ));
            }
            value = super::numeric_values::bind_declared_exact_number(value, result_type)?;
        }
        frame.place.assign_sequential(value);
        frame.producer = producer;
        Ok(())
    }

    pub(super) fn check_value_type(&self, value: &Value, type_ref: &TypeRef) -> Result<(), ddonirang_lang::runtime::TypeMismatchDetail> {
        self.program.check_value_type(value,type_ref)
    }

    pub(super) fn check_param_type(&self, param: &ParamPin, value: &Value) -> Result<(), EvalError> {
        if matches!(param.type_ref, TypeRef::Infer) {
            return Ok(());
        }
        if param.optional && matches!(value, Value::None) {
            return Ok(());
        }
        match self.check_value_type(value, &param.type_ref) {
            Ok(()) => Ok(()),
            Err(detail) => {
                let expected = if param.optional {
                    format!("{}?", detail.expected)
                } else {
                    detail.expected
                };
                Err(type_mismatch_error(
                    &param.pin_name,
                    &expected,
                    &detail.actual,
                ))
            }
        }
    }

    /// The runner evaluates a root program once per committed madi.  A periodic
    /// hook therefore selects whether its body participates in this madi; it is
    /// not a declaration to be silently discarded by the generic statement
    /// evaluator. End is dispatched by the runner's explicit finish entry;
    /// it must not execute during an ordinary compatibility update.
    pub(super) fn periodic_hook_is_due(&self, kind: ddonirang_lang::HookKind) -> Result<bool, EvalError> {
        match kind {
            ddonirang_lang::HookKind::Start => Ok(self.tick_id == 0),
            ddonirang_lang::HookKind::EveryMadi => Ok(true),
            ddonirang_lang::HookKind::EveryNMadi(interval) if interval > 0 => {
                Ok(self.tick_id % interval == 0)
            }
            ddonirang_lang::HookKind::EveryNMadi(_) => Err(
                "E_RUNTIME_HOOK_INTERVAL: 마디 간격은 0보다 커야 합니다"
                    .to_string()
                    .into(),
            ),
            ddonirang_lang::HookKind::End => Ok(false),
        }
    }

    /// `이 될때` compares one madi with the next. A 움직씨 that is called can
    /// run any number of times in a madi, so only the start of a work has one.
    fn prepare_rewritten_hook(&mut self, id: NodeId, locals: &mut ValueBindings) -> Result<(), EvalError> {
        if !crate::condition_hooks::is_rewritten(id) { return Ok(()); }
        if self.active_callable_name.as_deref().is_some_and(|active|
            self.project_entry_seed.is_none_or(|entry| entry.canonical_name != active)) {
            return Err("E_RUNTIME_UNSUPPORTED_STMT: `(조건)이 될때`는 원문의 맨 바깥이나 작품의 시작 움직씨 바로 안에만 쓸 수 있습니다"
                .to_string().into());
        }
        if !crate::condition_hooks::settles_first(id) { return Ok(()); }
        // The sample and the last look see what the receivers did.
        self.drain_async_queue(locals)?;
        self.settle_derived(locals)
    }

    fn count_selected_start_hook(&mut self, kind: ddonirang_lang::HookKind, due: bool) {
        if kind == ddonirang_lang::HookKind::Start
            && self.project_entry_seed.is_some_and(|entry| {
                self.active_callable_name.as_deref() == Some(entry.canonical_name.as_str())
            })
        {
            *self.start_occurrences.get_or_insert(0) += u64::from(due);
        }
    }

    fn enter_local_body_scope(&mut self, locals: &ValueBindings, callable: bool) -> bool {
        // Legacy frontdoors keep their established callable/setup lifetime.
        if self.program.compiler_source_text().is_none()
            && self.program.sealed_project_sources().is_none()
        {
            return false;
        }
        let current_floor = self.binding_type_scopes.len() - 1;
        let mut previous = HashMap::new();
        let type_floor = if callable {
            previous.extend(locals.keys().map(|name| (name.clone(), None)));
            current_floor
        } else {
            self.enter_const_scope();
            self.local_body_scopes.last().map_or(current_floor, |scope| scope.type_floor)
        };
        let scope_index = self.binding_type_scopes.len() - 1;
        self.local_body_scopes.push(Rc::new(LocalBodyScope { previous, type_floor, scope_index }));
        true
    }

    /// Whether the running call bound this name itself. The bodies of its
    /// callers stay on the stack, but their names belong to the callers.
    pub(super) fn current_call_binds(&self, name: &str) -> bool {
        let Some(floor) = self.local_body_scopes.last().map(|scope| scope.type_floor) else { return false; };
        self.local_body_scopes.iter().rev()
            .take_while(|scope| scope.type_floor == floor)
            .any(|scope| scope.previous.contains_key(name))
    }

    /// A receiver starts with no names of its sender. World values that the
    /// sender also holds are read again after the receiver may have written them.
    pub(super) fn with_receiver_frame<T>(
        &mut self, sender: &mut ValueBindings,
        run: impl FnOnce(&mut Self, &mut ValueBindings) -> Result<T, EvalError>,
    ) -> Result<T, EvalError> {
        let world_names = self.resource_backed_caller_names(sender);
        let patterns = std::mem::take(&mut self.sum_pattern_bindings);
        self.enter_const_scope();
        let outcome = self.with_local_body_scope(&mut ValueBindings::default(), true, run);
        self.exit_const_scope();
        self.sum_pattern_bindings = patterns;
        self.refresh_caller_resource_bindings(sender, &world_names);
        outcome
    }

    fn exit_local_body_scope(&mut self, locals: &mut ValueBindings, callable: bool) {
        let scope = self.local_body_scopes.pop().expect("active local body scope");
        for (name, previous) in Rc::unwrap_or_clone(scope).previous {
            restore_local_binding(locals, &name, previous);
        }
        if !callable {
            self.exit_const_scope();
        }
    }

    fn with_local_body_scope<T>(
        &mut self, locals: &mut ValueBindings, callable: bool,
        execute: impl FnOnce(&mut Self, &mut ValueBindings) -> Result<T, EvalError>,
    ) -> Result<T, EvalError> {
        let entered = self.enter_local_body_scope(locals, callable);
        let outcome = execute(self, locals);
        if entered {
            self.exit_local_body_scope(locals, callable);
        }
        outcome
    }

    pub(super) fn enter_anonymous_body<'body>(
        &mut self, caller: &mut ValueBindings, body: &'body Body, result: &'body Expr,
    ) -> OpenAnonymousBody<'body> {
        // The body and its result share an isolated callable scope.
        let previous_seed = self.current_seed_name.take();
        let previous_callable = self.active_callable_name.take();
        let previous_owner = self.current_owner_identity.take();
        let result_places = std::mem::take(&mut self.result_place_frames);
        let patterns = std::mem::take(&mut self.sum_pattern_bindings);
        // The body receives the actual lambda locals, not an unrelated
        // caller's declaration of the same spelling. Its isolated type scope
        // must likewise receive their current declarations and source proofs.
        let inherited = if self.active_function_graph.is_some() {
            let floor = self.local_body_scopes.last().map_or(self.binding_type_scopes.len() - 1, |scope| scope.type_floor);
            caller.keys().filter_map(|name| {
                let scope = self.binding_type_scopes[floor..].iter().rev().find(|scope| scope.contains_key(name))?;
                Some((name.clone(), scope.get(name)?.clone(), scope.producer(name).cloned()))
            }).collect::<Vec<_>>()
        } else {
            // Independent expression evaluation may supply runtime-only locals.
            // A surrounding declaration of the same name is not their owner.
            Vec::new()
        };
        self.enter_const_scope();
        for (name, kind, producer) in inherited {
            let scope = self.current_binding_types_mut();
            scope.insert(name.clone(), kind);
            scope.set_producer(&name, producer);
        }
        // The parser lowers an absence default to one private definition and
        // a choice. Its caller's bindings are borrowed, not callable parameters
        // to remove on exit. Only the private definition belongs to this scope.
        let absence_default = matches!(body.stmts.as_slice(),
            [Stmt::Definition { name, .. }] if name.starts_with("없으면#"))
            && matches!(&result.kind, ExprKind::Choice { .. });
        let has_scope = if absence_default {
            self.enter_local_body_scope(&ValueBindings::default(), true)
        } else {
            self.enter_local_body_scope(caller, true)
        };
        OpenAnonymousBody {
            locals: std::mem::take(caller), jobs: BodyJobs::new(body), tail: Some(result),
            has_scope, previous_seed, previous_callable, previous_owner, result_places, patterns,
        }
    }

    pub(super) fn anonymous_body_tail(
        &self, flow: Result<FlowControl, EvalError>,
    ) -> Result<(), EvalError> {
        if !matches!(flow?, FlowControl::Continue) {
            return Err("E_FUNCTION_EARLY_FLOW: 익명 함수 결과는 마지막 식으로 지정하세요".to_string().into());
        }
        if self.aborted {
            return Err("E_FUNCTION_ABORTED: 중단한 익명 함수는 결과를 만들지 않습니다".to_string().into());
        }
        Ok(())
    }

    pub(super) fn leave_anonymous_body(&mut self, mut frame: OpenAnonymousBody<'_>) -> ValueBindings {
        if frame.has_scope {
            self.exit_local_body_scope(&mut frame.locals, true);
        }
        self.exit_const_scope();
        self.current_seed_name = frame.previous_seed;
        self.active_callable_name = frame.previous_callable;
        self.current_owner_identity = frame.previous_owner;
        self.result_place_frames = frame.result_places;
        self.sum_pattern_bindings = frame.patterns;
        frame.locals
    }

    pub(super) fn enter_effect_body<'body>(
        &mut self, caller: &mut ValueBindings, body: &'body Body,
    ) -> OpenEffectBody<'body> {
        let has_scope = self.enter_local_body_scope(caller, false);
        OpenEffectBody { locals: std::mem::take(caller), jobs: BodyJobs::new(body), has_scope }
    }

    pub(super) fn leave_effect_body(&mut self, mut frame: OpenEffectBody<'_>) -> ValueBindings {
        if frame.has_scope { self.exit_local_body_scope(&mut frame.locals, false); }
        frame.locals
    }

    pub(super) fn eval_body(
        &mut self,
        locals: &mut ValueBindings,
        body: &Body,
    ) -> Result<FlowControl, EvalError> {
        self.with_local_body_scope(locals,false,|context,locals|context.eval_body_unscoped(locals,body))
    }

    pub(super) fn eval_body_unscoped(
        &mut self, locals: &mut ValueBindings, body: &Body,
    ) -> Result<FlowControl, EvalError> {
        self.run_statement_body(locals, BodyJobs::new(body))
    }

    fn eval_required_group(
        &mut self, locals: &mut ValueBindings, body: &Body, recovery: Option<&Body>,
    ) -> Result<FlowControl, EvalError> {
        let _depth = REQUIRED_DEPTH.with(|depth| {
            if depth.get() >= 3 {
                return Err(EvalError::from("꼭 묶음은 한 번에 세 겹까지 실행할 수 있습니다. 안쪽 묶음을 나누세요.".to_owned()));
            }
            depth.set(depth.get() + 1);
            Ok(RequiredDepth)
        })?;
        let before = Box::new(self.capture_frame_snapshot(locals));
        let result = self.eval_body(locals, body);
        if result.is_ok() && !self.aborted { return result; }
        self.restore_frame_snapshot(locals, &before);
        let rejected = matches!(&result, Err(EvalError::RequiredCallRejected { .. }))
            || (self.aborted && self.short_promise_abort.is_some());
        if let Some(recovery) = recovery.filter(|_| rejected) {
            self.short_promise_abort = None;
            self.aborted = false;
            return self.eval_body(locals, recovery);
        }
        result
    }

    // Trial: short promises belong to the whole body, not to individual writes.
    fn check_short_promises(
        &mut self, locals: &mut ValueBindings, statements: &[Stmt],
        timing: ddonirang_lang::ShortPromise,
    ) -> Result<(), EvalError> {
        let origin = &self.program.program.origin;
        for statement in statements {
            let Stmt::Contract { id, span, condition, kind, mode, else_body, .. } = statement else { break };
            let Some(when) = origin.short_promise(*id) else { break };
            if when != timing { continue; }
            self.charge_statement_dispatch(statement)?;
            let value = self.eval_expr(locals, condition)?;
            if self.aborted { break; }
            if !is_truthy(&value)? {
                let message = match timing {
                    ddonirang_lang::ShortPromise::Before => "먼저 조건이 맞지 않습니다",
                    ddonirang_lang::ShortPromise::After => "마치면 조건이 맞지 않습니다",
                    ddonirang_lang::ShortPromise::Invariant => "내내 조건이 맞지 않습니다",
                };
                let reason = if let [Stmt::Expr { expr, .. }] = else_body.stmts.as_slice() {
                    let value = self.eval_expr(locals, expr)?;
                    if self.aborted { break; }
                    if !matches!(value, Value::String(_) | Value::SumBranch { .. }) {
                        return Err(EvalError::from("물림의 이유는 글이나 고름의 갈래여야 합니다".to_owned()));
                    }
                    Some(value)
                } else { None };
                let answer_message = if origin.promise_reads_answer(*id) {
                    let answer = locals.get("답").ok_or_else(|| {
                        EvalError::from("마치면에서 확인할 답이 없습니다.".to_owned())
                    })?;
                    let promise = origin.source.get(span.start..span.end)
                        .ok_or_else(|| EvalError::from("물린 약속의 원문 위치를 찾을 수 없습니다".to_owned()))?;
                    Some(format!("{} 답은 {}입니다. 약속은 {}", message,
                        super::value_bridge::value_to_display_text(answer), promise.trim()))
                } else {
                    None
                };
                let message = answer_message.as_deref().unwrap_or(message);
                let message = if matches!(mode, ddonirang_lang::ContractMode::Alert) {
                    let owner = self.current_seed_name.as_deref();
                    let line = self.source_span_from_span(span).map(|source| source.start_line);
                    match (owner, line) {
                        (Some(name), Some(line)) => format!("{name} {line}줄: {message}"),
                        (Some(name), None) => format!("{name}: {message}"),
                        (None, Some(line)) => format!("{line}줄: {message}"),
                        (None, None) => message.to_owned(),
                    }
                } else {
                    message.to_owned()
                };
                self.emit_contract_violation(kind.clone(), *mode, condition, message);
                if self.aborted {
                    self.short_promise_abort = Some(match reason {
                        Some(value) => value,
                        None if answer_message.is_some() => Value::String(answer_message.unwrap()),
                        None => Value::String(origin.source.get(span.start..span.end)
                            .ok_or_else(|| EvalError::from("물린 약속의 원문 위치를 찾을 수 없습니다".to_owned()))?.to_owned()),
                    });
                    self.cancelled_outputs.push(std::collections::VecDeque::new());
                    break;
                }
            }
        }
        Ok(())
    }

    fn finish_short_promises(
        &mut self, locals: &mut ValueBindings, cursor: &mut BodyCursor<'_>, answer: Option<&Value>,
    ) -> Result<(), EvalError> {
        let statements = cursor.statements;
        use ddonirang_lang::ShortPromise;
        if matches!(statements.first(), Some(Stmt::Contract { .. })) {
            let origin = &self.program.program.origin;
            let reads_answer = statements.iter().take_while(|stmt| origin.short_promise(stmt.id()).is_some())
                .any(|stmt| origin.promise_reads_answer(stmt.id()));
            if reads_answer {
                if locals.contains_key("답") || self.resources.contains_key("답") {
                    return Err("마치면의 답과 이미 있는 이름 답이 겹칩니다.".to_string().into());
                }
                // An explicit return takes precedence. A named assignment already
                // lives in the result place of this invocation, including recursion.
                let result = self.result_place_frames.last().filter(|frame| {
                    self.current_seed_name.as_deref() == Some(frame.canonical_name.as_str())
                        && self.active_callable_name.as_deref() == Some(frame.canonical_name.as_str())
                });
                let value = answer.or_else(|| result.and_then(|frame| frame.place.value()))
                    .ok_or_else(|| match result {
                        Some(frame) => EvalError::from(format!(
                            "E_RESULTPLACE_UNASSIGNED: '{}'의 마치면에서 답을 읽으려면 먼저 결과 이름에 값을 담으세요.",
                            frame.canonical_name
                        )),
                        None => EvalError::from("답을 돌려주는 셈씨의 마치면에서만 답을 읽으세요.".to_owned()),
                    })?;
                locals.insert("답".to_owned(), value.clone());
            }
            let previous = std::mem::replace(&mut self.promise_values, std::mem::take(&mut cursor.old_values));
            let checked = self.check_short_promises(locals, statements, ShortPromise::After);
            self.promise_values = previous;
            if reads_answer { locals.discard("답"); }
            checked?;
            if !self.aborted {
                self.check_short_promises(locals, statements, ShortPromise::Invariant)?;
            }
        }
        Ok(())
    }

    fn close_short_changes(
        &mut self, locals: &mut ValueBindings, cursor: &mut BodyCursor<'_>, undo: bool,
    ) -> Result<(), EvalError> {
        let Some(depth) = cursor.change_depth.take() else { return Ok(()) };
        if depth != (self.resources.1.len(), locals.1.len()) {
            return Err(EvalError::from("약속의 변경 기록이 호출 경계와 맞지 않습니다".to_owned()));
        }
        locals.finish_changes(undo);
        self.resources.finish_changes(undo);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn resume_body_jobs<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>, input: BodyInput,
        budget: Option<&WorkSliceBudget>,
    ) -> BodyStep<'body> {
        match self.advance_body_jobs(locals, jobs, input, budget) {
            Ok(step @ (BodyStep::Paused | BodyStep::Expression(..) | BodyStep::Statement(_))) => step,
            done => {
                let mut done = done;
                // A nested return leaves each scope before the owning body checks its promises.
                for mut branch in jobs.branches.drain(..).rev() {
                    if let Err(error) = self.close_short_changes(locals, &mut jobs.remaining, self.aborted || done.is_err()) {
                        done = Err(error);
                    }
                    self.leave_body_branch_scope(locals, &mut branch);
                    self.finish_body_loop_binding(locals, branch.iteration);
                    jobs.remaining = branch.remaining;
                }
                if matches!(&done, Ok(BodyStep::Complete(Ok(FlowControl::Continue | FlowControl::Return(..)))))
                    && !self.aborted
                {
                    let answer = match &done {
                        Ok(BodyStep::Complete(Ok(FlowControl::Return(value, _)))) => value.as_ref(),
                        _ => None,
                    };
                    if let Err(error) = self.finish_short_promises(locals, &mut jobs.remaining, answer) {
                        done = Err(error);
                    }
                }
                if let Err(error) = self.close_short_changes(locals, &mut jobs.remaining, self.aborted || done.is_err()) {
                    done = Err(error);
                }
                match done {
                    Ok(step) => step,
                    Err(error) => BodyStep::Complete(Err(error)),
                }
            }
        }
    }

    #[inline(never)]
    fn resume_pending_body_work<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>, input: BodyInput,
    ) -> Result<Option<BodyStep<'body>>, EvalError> {
        match (jobs.pending.take(), input) {
            (None, BodyInput::Start) => {}
            (Some(PendingBodyWork::Condition { snapshot, .. }
                | PendingBodyWork::WhileCondition { snapshot, .. }
                | PendingBodyWork::ChooseCondition { snapshot, .. }
                | PendingBodyWork::ForEachIterable { snapshot, .. }
                | PendingBodyWork::SumSubject { snapshot, .. }), BodyInput::Expression(_))
                if self.aborted && self.short_promise_abort.is_some() =>
            {
                self.restore_aborted_statement(locals, snapshot)?;
            }
            (Some(PendingBodyWork::GuardCondition { condition, body, snapshot }), BodyInput::Expression(result)) => {
                if self.apply_guard_condition(condition, result?)? {
                    self.enter_body_branch(locals, jobs, body, None, snapshot);
                } else {
                    self.restore_aborted_statement(locals, snapshot)?;
                }
            }
            (Some(PendingBodyWork::ContractTest { contract, after_recovery }), BodyInput::Expression(result)) => {
                match self.route_deferred_contract(locals, contract, result?, after_recovery)? {
                    ContractRoute::Complete => {}
                    ContractRoute::Success(body) => {
                        self.enter_body_branch(locals, jobs, body, None, None);
                        jobs.branches.last_mut().expect("contract success branch").contract = Some(ContractBranch::Success);
                    }
                    ContractRoute::Recover(contract) => {
                        self.enter_body_branch(locals, jobs, contract.else_body, None, None);
                        jobs.branches.last_mut().expect("contract recovery branch").contract = Some(ContractBranch::Recovery(contract));
                    }
                }
            }
            (Some(PendingBodyWork::TryAction { statement, snapshot }), BodyInput::Expression(result)) => {
                let Stmt::Try { action, mode, body, .. } = statement else { unreachable!("try statement") };
                if matches!(&result, Err(EvalError::RequiredCallRejected { .. }))
                    && matches!(mode, ddonirang_lang::TryMode::Recovery { .. })
                {
                    let before = snapshot.as_deref().ok_or_else(|| EvalError::from(
                        "안되면의 호출 전 복원 지점이 필요합니다".to_owned()))?;
                    self.restore_frame_snapshot(locals, before);
                    self.enter_body_branch(locals, jobs, body, None, snapshot);
                } else {
                    let result = result?;
                    match mode {
                        ddonirang_lang::TryMode::Probe => {
                            let previous = locals.replace("그것".to_owned(), result);
                            self.enter_body_branch(locals, jobs, body, None, snapshot);
                            let branch = jobs.branches.last_mut().expect("new try body");
                            branch.previous_try_value = Some(previous);
                            if branch.has_scope { self.bind_probe_source_type(action); }
                        }
                        ddonirang_lang::TryMode::Recovery { cause_span } => {
                            if let Some(pattern) = self.prepare_recovery_branch(locals, action, result, cause_span.is_some(), snapshot.as_deref())? {
                                self.enter_body_branch(locals, jobs, body, None, snapshot);
                                jobs.branches.last_mut().expect("new recovery body").sum_pattern_scope = pattern;
                            } else { self.restore_aborted_statement(locals, snapshot)?; }
                        }
                    }
                }
            }
            (Some(PendingBodyWork::Condition { then_body, else_body, snapshot }),
                BodyInput::Expression(result)) =>
            {
                let selected = if is_truthy(&result?)? { Some(then_body) } else { else_body };
                if let Some(body) = selected {
                    self.enter_body_branch(locals, jobs, body, None, snapshot);
                } else {
                    self.restore_aborted_statement(locals, snapshot)?;
                }
            }
            (Some(PendingBodyWork::WhileCondition { condition, body, snapshot }),
                BodyInput::Expression(result)) =>
            {
                if is_truthy(&result?)? {
                    self.enter_body_branch(locals, jobs, body, Some(BodyLoop::While { condition, body }), snapshot);
                } else {
                    self.restore_aborted_statement(locals, snapshot)?;
                }
            }
            (Some(PendingBodyWork::ChooseCondition { mut remaining, body, else_body, snapshot }),
                BodyInput::Expression(result)) =>
            {
                if is_truthy(&result?)? {
                    self.enter_body_branch(locals, jobs, body, None, snapshot);
                } else if let Some(branch) = remaining.next() {
                    jobs.pending = Some(PendingBodyWork::ChooseCondition {
                        remaining, body: &branch.body, else_body, snapshot,
                    });
                    return Ok(Some(BodyStep::Expression(&branch.condition, None)));
                } else {
                    self.enter_body_branch(locals, jobs, else_body, None, snapshot);
                }
            }
            (Some(PendingBodyWork::SumSubject { arms, default_body, snapshot }), BodyInput::Expression(result)) => {
                let (body, pattern_scope) = self.prepare_sum_branch(locals, result?, arms, default_body)?;
                self.enter_body_branch(locals, jobs, body, None, snapshot);
                jobs.branches.last_mut().expect("new sum branch").sum_pattern_scope = pattern_scope;
            }
            (Some(PendingBodyWork::DeclBlock(mut block)), BodyInput::Expression(result)) => {
                if let Some((expr, expected)) = self.advance_decl_block(locals, &mut block, Some(result))? {
                    jobs.pending = Some(PendingBodyWork::DeclBlock(block));
                    return Ok(Some(BodyStep::Expression(expr, Some(expected))));
                }
                self.restore_aborted_statement(locals, block.snapshot)?;
            }
            (Some(PendingBodyWork::Definition { statement, plan, snapshot }), BodyInput::Expression(result)) => {
                self.finish_definition(locals, plan, result?)?;
                self.capture_written_root_value(locals, statement);
                self.restore_aborted_statement(locals, snapshot)?;
            }
            (Some(PendingBodyWork::Display { expression, snapshot }), BodyInput::Expression(result)) => {
                self.emit_expression_display(expression, result?)?;
                self.restore_aborted_statement(locals, snapshot)?;
            }
            (Some(PendingBodyWork::Discard { snapshot }), BodyInput::Expression(result)) => {
                self.notice_discarded_result(&result?);
                self.restore_aborted_statement(locals, snapshot)?;
            }
            (Some(PendingBodyWork::ForEachIterable { statement, snapshot }),
                BodyInput::Expression(result)) =>
            {
                let state = self.begin_foreach(locals, statement, result?)?;
                self.schedule_body_foreach(locals, jobs, state, snapshot)?;
            }
            (Some(PendingBodyWork::Return(value)), BodyInput::Expression(result)) => {
                let result = result?;
                let producer = self.result_storage_producer(locals, value.id, value, false);
                return Ok(Some(BodyStep::Complete(Ok(FlowControl::Return(Some(result), producer)))));
            }
            (Some(PendingBodyWork::IndexedResultFlow(mut flow)), BodyInput::Expression(result)) => {
                match self.advance_indexed_result_flow(locals, &mut flow, result) {
                    Ok(IndexedWriteStep::Evaluate(expr, expected)) => {
                        jobs.pending = Some(PendingBodyWork::IndexedResultFlow(flow));
                        return Ok(Some(BodyStep::Expression(expr, expected)));
                    }
                    done => self.finish_deferred_result_flow(locals, *flow, done)?,
                }
            }
            (Some(PendingBodyWork::IndexedWrite(write)), BodyInput::Expression(result)) => {
                if let Some((pending, step)) = self.resume_indexed_write_in_body(locals, write, Some(result))? {
                    jobs.pending = Some(pending);
                    return Ok(Some(step));
                }
            }
            (Some(PendingBodyWork::Assignment { statement, assignment, snapshot }),
                BodyInput::Expression(result)) =>
            {
                self.finish_assignment(locals, *assignment, result)?;
                self.capture_written_root_value(locals, statement);
                self.restore_aborted_statement(locals, snapshot)?;
            }
            (Some(PendingBodyWork::Statement { owns_abort_frame, snapshot }),
                BodyInput::Statement(result)) =>
            {
                let flow = result?;
                if matches!(flow, FlowControl::Continue) {
                    if !owns_abort_frame {
                        self.restore_aborted_statement(locals, snapshot)?;
                    }
                } else {
                    let loop_index = jobs.branches.iter().rposition(|frame| frame.iteration.is_some());
                    match (flow, loop_index) {
                        (FlowControl::ContinueLoop(span), Some(index)) => {
                            let frame = self.leave_inner_loop(locals, jobs, index);
                            if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25
                                && !matches!(frame.iteration, Some(BodyLoop::ForEach(_)))
                            {
                                return Err(self.continue_outside_loop(span));
                            }
                            if let Some(step) = self.resume_body_loop(locals, jobs, frame)? {
                                return Ok(Some(step));
                            }
                        }
                        (FlowControl::Break(_), Some(mut index)) => {
                            // An inner axis of a several-axis loop takes the outer axes with it.
                            loop {
                                let frame = self.leave_inner_loop(locals, jobs, index);
                                let joined = matches!(&frame.iteration, Some(BodyLoop::ForEach(state)) if is_inner_joined_axis(state.iterable));
                                self.finish_body_loop_binding(locals, frame.iteration);
                                self.restore_aborted_statement(locals, frame.snapshot)?;
                                jobs.remaining = frame.remaining;
                                let outer = jobs.branches.iter().rposition(|frame| frame.iteration.is_some());
                                match outer { Some(outer) if joined => index = outer, _ => break }
                            }
                        }
                        (flow, _) => return Ok(Some(BodyStep::Complete(Ok(flow)))),
                    }
                }
            }
            _ => unreachable!("the body resumes with the result of its pending work"),
        }

        Ok(None)
    }

    fn advance_body_jobs<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>, input: BodyInput,
        budget: Option<&WorkSliceBudget>,
    ) -> Result<BodyStep<'body>, EvalError> {
        if let Some(step) = self.resume_pending_body_work(locals, jobs, input)? {
            return Ok(step);
        }
        loop {
            if !self.aborted {
                if jobs.remaining.position.next_statement == 0 {
                    let statements = jobs.remaining.statements;
                    while let Some(Stmt::Contract { id, .. }) = jobs.remaining.peek() {
                        if self.program.program.origin.short_promise(*id).is_none() { break; }
                        jobs.remaining.next();
                    }
                    if jobs.remaining.position.next_statement != 0 {
                        if budget.is_none() && self.live_slice.is_none() {
                            self.resources.begin_changes();
                            locals.begin_changes();
                            jobs.remaining.change_depth = Some((self.resources.1.len(), locals.1.len()));
                        }
                        let origin = &self.program.program.origin;
                        for statement in statements.iter().take_while(|stmt| origin.short_promise(stmt.id()).is_some()) {
                            for expression in origin.promise_old(statement.id()) {
                                let value = self.eval_expr(locals, expression)?;
                                jobs.remaining.old_values.insert(expression.id, value);
                            }
                        }
                        self.check_short_promises(locals, statements, ddonirang_lang::ShortPromise::Before)?;
                        if self.aborted { continue; }
                    }
                }
                let has_work = jobs.next_iteration.is_some() || jobs.remaining.peek().is_some();
                if has_work && budget.is_some_and(|budget| budget.reached(&self.work_cost.borrow())) {
                    return Ok(BodyStep::Paused);
                }
                if let Some(iteration) = jobs.next_iteration.take() {
                    match iteration {
                        PendingIteration::Repeat { body, snapshot } => {
                            self.work_cost.borrow_mut().charge_dispatch()?;
                            self.enter_body_branch(locals, jobs, body, Some(BodyLoop::Repeat(body)), snapshot);
                        }
                        PendingIteration::ForEach { state, snapshot } => {
                            self.enter_body_foreach(locals, jobs, state, snapshot)?;
                        }
                    }
                    continue;
                }
                if let Some(stmt) = jobs.remaining.next() {
                    self.charge_statement_dispatch(stmt)?;
                    // A contract owns its rollback. The enclosing statement
                    // still owns its separate snapshot.
                    // Only an ordinary slice may finish an eligible append in one step.
                    if (budget.is_none() || self.live_slice.is_some_and(|slice| slice.ordinary))
                        && self.try_local_append(locals, stmt)?
                    {
                        continue;
                    }
                    let owns_abort_frame = matches!(stmt, Stmt::Contract { .. });
                    let snapshot = (!owns_abort_frame && !statement_cannot_abort(stmt))
                        .then(|| Box::new(self.capture_frame_snapshot(locals)));
                    let (work, step) = match stmt {
                        Stmt::If { condition, then_body, else_body, .. } => (
                            PendingBodyWork::Condition { then_body, else_body: else_body.as_ref(), snapshot },
                            BodyStep::Expression(condition, None),
                        ),
                        Stmt::Repeat { body, .. } => {
                            jobs.next_iteration = Some(PendingIteration::Repeat { body, snapshot });
                            continue;
                        }
                        Stmt::While { condition, body, .. } => (
                            PendingBodyWork::WhileCondition { condition, body, snapshot },
                            BodyStep::Expression(condition, None),
                        ),
                        Stmt::Choose { branches, else_body, .. } => {
                            let mut remaining = branches.iter();
                            let Some(branch) = remaining.next() else {
                                self.enter_body_branch(locals, jobs, else_body, None, snapshot);
                                continue;
                            };
                            (
                                PendingBodyWork::ChooseCondition { remaining, body: &branch.body, else_body, snapshot },
                                BodyStep::Expression(&branch.condition, None),
                            )
                        }
                        Stmt::RequiredBlock { body, recovery, single: false, .. } => {
                            match self.eval_required_group(locals, body, recovery.as_ref())? {
                                FlowControl::Continue => continue,
                                flow => return Ok(BodyStep::Complete(Ok(flow))),
                            }
                        }
                        Stmt::RequiredBlock { body, single, .. } => {
                            if *single {
                                jobs.branches.push(BranchContinuation {
                                    remaining: std::mem::replace(&mut jobs.remaining, BodyCursor::new(body)),
                                    has_scope: false,
                                    sum_pattern_scope: None,
                                    previous_try_value: None,
                                    contract: None,
                                    iteration: None,
                                    snapshot,
                                });
                            } else {
                                self.enter_body_branch(locals, jobs, body, None, snapshot);
                            }
                            continue;
                        }
                        Stmt::Hook { id, kind, body, .. } if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 => {
                            self.finish_entry_hook_turn(locals, *id)?;
                            self.prepare_rewritten_hook(*id, locals)?;
                            let due = self.periodic_hook_is_due(*kind)?;
                            self.count_selected_start_hook(*kind, due);
                            if due {
                                self.enter_body_branch(locals, jobs, body, None, snapshot);
                            }
                            continue;
                        }
                        Stmt::SumMatch { subject, arms, default_body, .. } => (
                            PendingBodyWork::SumSubject { arms, default_body: default_body.as_ref(), snapshot },
                            BodyStep::Expression(subject, None),
                        ),
                        Stmt::DeclBlock { .. } => {
                            let mut block = Box::new(DeclBlockWork::new(stmt, snapshot));
                            if let Some((expr, expected)) = self.advance_decl_block(locals, &mut block, None)? {
                                jobs.pending = Some(PendingBodyWork::DeclBlock(block));
                                return Ok(BodyStep::Expression(expr, Some(expected)));
                            }
                            self.restore_aborted_statement(locals, block.snapshot)?;
                            continue;
                        }
                        Stmt::Definition { id, name, type_ref, value, .. } => {
                            let Some(plan) = self.prepare_definition(locals, *id, name, type_ref, value)? else {
                                continue;
                            };
                            (
                                PendingBodyWork::Definition { statement: stmt, plan, snapshot },
                                BodyStep::Expression(value, Some(type_ref.clone())),
                            )
                        }
                        Stmt::Show { expr, span, .. } | Stmt::Inspect { expr, span, .. } => {
                            self.check_display_effect(*span)?;
                            (
                                PendingBodyWork::Display { expression: expr, snapshot },
                                BodyStep::Expression(expr, None),
                            )
                        }
                        Stmt::Expr { expr, .. } if !expr.is_work_end_request()
                            && !self.program.program.origin.retirement_commands.contains_key(&expr.id) => (
                            PendingBodyWork::Discard { snapshot },
                            BodyStep::Expression(expr, None),
                        ),
                        Stmt::Guard { condition, body, .. } => (
                            PendingBodyWork::GuardCondition { condition: condition.id, body, snapshot },
                            BodyStep::Expression(condition, None),
                        ),
                        Stmt::Contract { kind, mode, condition, then_body, else_body, .. } => (
                            PendingBodyWork::ContractTest {
                                contract: Box::new(DeferredContract {
                                    kind: kind.clone(), mode: *mode, condition, then_body: then_body.as_ref(), else_body,
                                    snapshot: Box::new(self.capture_frame_snapshot(locals)),
                                }),
                                after_recovery: false,
                            },
                            BodyStep::Expression(condition, None),
                        ),
                        Stmt::Try { action, .. } => (
                            PendingBodyWork::TryAction { statement: stmt, snapshot },
                            BodyStep::Expression(action, None),
                        ),
                        Stmt::ForEach { iterable, .. } => {
                            if self.program.program.origin.is_simultaneous(stmt.id()) {
                                self.eval_simultaneous(locals, stmt)?;
                                continue;
                            }
                            if let Some(items) = self.direct_range_items(locals, stmt, iterable)? {
                                let state = self.bind_foreach(locals, stmt, items);
                                self.schedule_body_foreach(locals, jobs, state, snapshot)?;
                                continue;
                            }
                            (
                                PendingBodyWork::ForEachIterable { statement: stmt, snapshot },
                                BodyStep::Expression(iterable, None),
                            )
                        },
                        Stmt::Return { value, .. } => (
                            PendingBodyWork::Return(value),
                            BodyStep::Expression(value, Some(self.expected_return_type())),
                        ),
                        Stmt::ResultFlow { destination, producer, .. } if !matches!(destination.kind, ExprKind::Var(_)) => {
                            let Some(flow) = self.prepare_indexed_result_flow(locals, stmt, destination, snapshot)? else {
                                continue;
                            };
                            (
                                PendingBodyWork::IndexedResultFlow(flow),
                                BodyStep::Expression(producer, self.replacement_expected_type(destination, producer)),
                            )
                        }
                        Stmt::Mutate { id, target, value, .. }
                        | Stmt::ResultFlow { id, destination: target, producer: value, .. } => {
                            let Some(mut assignment) = self.prepare_assignment(locals, stmt, *id, target, value)? else {
                                continue;
                            };
                            if !assignment.selection_indices.is_empty() {
                                let write = IndexedWrite::new(stmt, assignment, snapshot);
                                if let Some((pending, step)) = self.resume_indexed_write_in_body(locals, write, None)? {
                                    jobs.pending = Some(pending);
                                    return Ok(step);
                                }
                                continue;
                            }
                            let expected = assignment.expected.take();
                            (
                                PendingBodyWork::Assignment { statement: stmt, assignment: Box::new(assignment), snapshot },
                                BodyStep::Expression(value, expected),
                            )
                        }
                        _ => (
                            PendingBodyWork::Statement { owns_abort_frame, snapshot },
                            BodyStep::Statement(stmt),
                        ),
                    };
                    jobs.pending = Some(work);
                    return Ok(step);
                }
            }
            let Some(mut branch) = jobs.branches.pop() else {
                return Ok(BodyStep::Complete(Ok(FlowControl::Continue)));
            };
            let checked = if self.aborted { Ok(()) } else {
                self.finish_short_promises(locals, &mut jobs.remaining, None)
            };
            self.close_short_changes(locals, &mut jobs.remaining, self.aborted || checked.is_err())?;
            self.leave_body_branch_scope(locals, &mut branch);
            checked?;
            if branch.iteration.is_some() {
                if let Some(step) = self.resume_body_loop(locals, jobs, branch)? {
                    return Ok(step);
                }
            } else {
                jobs.remaining = branch.remaining;
                match branch.contract {
                    Some(ContractBranch::Success) => {}
                    Some(ContractBranch::Recovery(contract)) => {
                        if self.after_deferred_contract_recovery(locals, &contract) {
                            let condition = contract.condition;
                            jobs.pending = Some(PendingBodyWork::ContractTest { contract, after_recovery: true });
                            return Ok(BodyStep::Expression(condition, None));
                        }
                    }
                    None => self.restore_aborted_statement(locals, branch.snapshot)?,
                }
                if let Some(Stmt::Hook { id, .. }) = jobs.remaining.previous() {
                    self.finish_entry_hook_turn(locals, *id)?;
                }
            }
        }
    }

    fn enter_body_branch<'body>(
        &mut self, locals: &ValueBindings, jobs: &mut BodyJobs<'body>, body: &'body Body,
        iteration: Option<BodyLoop<'body>>, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) {
        jobs.branches.push(BranchContinuation {
            remaining: std::mem::replace(&mut jobs.remaining, BodyCursor::new(body)),
            has_scope: self.enter_local_body_scope(locals, false),
            sum_pattern_scope: None,
            previous_try_value: None,
            contract: None,
            iteration,
            snapshot,
        });
    }

    fn leave_body_branch_scope(&mut self, locals: &mut ValueBindings, frame: &mut BranchContinuation<'_>) {
        if frame.has_scope {
            self.exit_local_body_scope(locals, false);
        }
        self.close_sum_pattern_scope(locals, frame.sum_pattern_scope.take());
        if let Some(previous) = frame.previous_try_value.take() {
            restore_local_binding(locals, "그것", previous);
        }
        if let Some(BodyLoop::ForEach(state)) = &frame.iteration {
            locals.retain(|name, _| state.iteration_locals.contains(name));
            // World values are not locals, but their declared types outlive an iteration.
            self.current_binding_types_mut()
                .retain(|name, _| state.iteration_locals.contains(name) || state.previous_types.contains_key(name));
        }
    }

    // The iteration restores its displaced binder and the previous declaration
    // scope. Values assigned to other surviving bindings keep their new storage
    // producers, just as their values survive the iteration.
    fn restore_foreach_binding_types(&mut self, item: &str, mut previous: Rc<BindingTypeScope>) {
        let current = self.binding_type_scopes.last_mut().expect("iteration scope");
        let changes = previous.iter().filter_map(|(name, kind)| {
            if name == item || current.get(name) != Some(kind) { return None; }
            let producer = current.producer(name);
            (previous.producer(name) != producer).then(|| (name.clone(), producer.cloned()))
        }).collect::<Vec<_>>();
        for (name, producer) in changes {
            Rc::make_mut(&mut previous).set_producer(&name, producer);
        }
        *current = previous;
    }

    fn finish_body_loop_binding(&mut self, locals: &mut ValueBindings, iteration: Option<BodyLoop<'_>>) {
        if let Some(BodyLoop::ForEach(state)) = iteration {
            if state.items.position.next_item > 0 { self.leave_loop_name(state.item); }
            restore_local_binding(locals, state.item, state.previous);
            self.restore_foreach_binding_types(state.item, state.previous_types);
            self.root_binding_types.remove(state.item);
            if let Some(previous) = state.previous_root_type {
                self.root_binding_types.insert(state.item.to_owned(), previous);
            }
        }
    }

    fn leave_inner_loop<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>, index: usize,
    ) -> BranchContinuation<'body> {
        let mut exiting = jobs.branches.drain(index..);
        for mut frame in exiting.by_ref().rev() {
            self.leave_body_branch_scope(locals, &mut frame);
            if frame.iteration.is_some() {
                return frame;
            }
        }
        unreachable!("the enclosing loop frame was selected before unwinding")
    }

    fn resume_body_loop<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>,
        frame: BranchContinuation<'body>,
    ) -> Result<Option<BodyStep<'body>>, EvalError> {
        jobs.remaining = frame.remaining;
        if self.aborted {
            self.finish_body_loop_binding(locals, frame.iteration);
            self.restore_aborted_statement(locals, frame.snapshot)?;
            return Ok(None);
        }
        match frame.iteration.expect("a loop frame has a repetition policy") {
            BodyLoop::Repeat(body) => {
                jobs.next_iteration = Some(PendingIteration::Repeat { body, snapshot: frame.snapshot });
                Ok(None)
            }
            BodyLoop::While { condition, body } => {
                jobs.pending = Some(PendingBodyWork::WhileCondition { condition, body, snapshot: frame.snapshot });
                Ok(Some(BodyStep::Expression(condition, None)))
            }
            BodyLoop::ForEach(state) => {
                self.schedule_body_foreach(locals, jobs, state, frame.snapshot)?;
                Ok(None)
            }
        }
    }

    fn schedule_body_foreach<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>,
        state: Box<BodyForEach<'body>>, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Result<(), EvalError> {
        if !self.aborted && !state.items.is_empty() {
            jobs.next_iteration = Some(PendingIteration::ForEach { state, snapshot });
            return Ok(());
        }
        self.finish_body_loop_binding(locals, Some(BodyLoop::ForEach(state)));
        self.restore_aborted_statement(locals, snapshot)
    }

    fn enter_body_foreach<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut BodyJobs<'body>,
        mut state: Box<BodyForEach<'body>>, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Result<(), EvalError> {
        let charge = self.work_cost.borrow_mut().charge_element_visits(1);
        if let Err(error) = charge {
            self.finish_body_loop_binding(locals, Some(BodyLoop::ForEach(state)));
            return Err(error.into());
        }
        self.bind_foreach_item(locals, &mut state);
        self.enter_body_branch(locals, jobs, state.body, Some(BodyLoop::ForEach(state)), snapshot);
        Ok(())
    }

    // The loop name is lexical for the whole iteration, like a pattern binder:
    // assigning it must not reach a world value with the same spelling.
    fn enter_loop_name(&mut self, item: &str) {
        self.sum_pattern_bindings.push(item.to_owned());
    }

    fn leave_loop_name(&mut self, item: &str) {
        if self.sum_pattern_bindings.last().is_some_and(|name| name == item) {
            self.sum_pattern_bindings.pop();
        }
    }

    fn bind_foreach_item(&mut self, locals: &mut ValueBindings, state: &mut BodyForEach<'_>) {
        let value = state.items.next().expect("a scheduled iteration retains its next item");
        if state.items.position.next_item == 1 { self.enter_loop_name(state.item); }
        self.root_binding_types.remove(state.item);
        let kind = foreach_item_kind(self.program, state.items.position.statement, state.iterable, state.items.position.next_item - 1)
            .filter(|kind| self.check_value_type(&value, kind).is_ok()).cloned()
            .unwrap_or_else(|| inferred_binding_type(&value));
        self.declare_binding_type(state.item, &kind);
        locals.insert(state.item.to_owned(), value);
        state.iteration_locals = locals.keys().cloned().collect();
    }

    fn begin_foreach<'body>(
        &mut self, locals: &ValueBindings, statement: &'body Stmt, iterable_value: Value,
    ) -> Result<Box<BodyForEach<'body>>, EvalError> {
        let Stmt::ForEach { iterable, .. } = statement else {
            unreachable!("only a collection iteration requests its iterable")
        };
        let items = self.iterable_items(statement, iterable, iterable_value)?;
        Ok(self.bind_foreach(locals, statement, items))
    }

    fn bind_foreach<'body>(
        &self, locals: &ValueBindings, statement: &'body Stmt, items: ForEachItems,
    ) -> Box<BodyForEach<'body>> {
        let Stmt::ForEach { item, iterable, body, .. } = statement else {
            unreachable!("only a collection iteration requests its iterable")
        };
        let state = Box::new(BodyForEach {
            item, iterable, body, items, previous: locals.get(item).cloned(),
            previous_types: self.binding_type_scopes.last().unwrap().clone(),
            previous_root_type: self.root_binding_types.get(item).cloned(),
            iteration_locals: HashSet::new(),
        });
        // Scheduling the queue does not replace the local yet. A pause before
        // the first item must keep the previous binding's actual type and
        // producer until bind_foreach_item installs the next value.
        state
    }

    fn route_deferred_contract<'body>(
        &mut self, locals: &mut ValueBindings, contract: Box<DeferredContract<'body>>,
        value: Value, after_recovery: bool,
    ) -> Result<ContractRoute<'body>, EvalError> {
        if self.aborted {
            self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &contract.snapshot);
            return Ok(ContractRoute::Complete);
        }
        if is_truthy(&value)? {
            return Ok(contract.then_body.map_or(ContractRoute::Complete, ContractRoute::Success));
        }
        if after_recovery {
            self.fail_deferred_contract(locals, &contract);
            return Ok(ContractRoute::Complete);
        }
        Ok(ContractRoute::Recover(contract))
    }

    fn after_deferred_contract_recovery(
        &mut self, locals: &mut ValueBindings, contract: &DeferredContract<'_>,
    ) -> bool {
        if self.aborted {
            self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &contract.snapshot);
            return false;
        }
        if matches!(contract.kind, ddonirang_lang::ContractKind::Post) {
            return true;
        }
        self.fail_deferred_contract(locals, contract);
        false
    }

    fn fail_deferred_contract(&mut self, locals: &mut ValueBindings, contract: &DeferredContract<'_>) {
        if matches!(contract.mode, ddonirang_lang::ContractMode::Abort) {
            self.restore_frame_snapshot(locals, &contract.snapshot);
        }
        let message = match contract.kind {
            ddonirang_lang::ContractKind::Pre => "전제하에 조건이 실패했습니다",
            ddonirang_lang::ContractKind::Post => "보장하고 조건이 실패했습니다",
        };
        self.emit_contract_violation(contract.kind.clone(), contract.mode, contract.condition, message.to_owned());
    }

    fn restore_aborted_statement(
        &mut self, locals: &mut ValueBindings, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Result<(), EvalError> {
        if self.aborted {
            let snapshot = snapshot.ok_or_else(|| {
                EvalError::from("E_RUNTIME_ABORT_PROOF: 중단 복원 경로를 증명할 수 없습니다".to_string())
            })?;
            self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
        }
        Ok(())
    }

    fn select_if_body<'body>(
        &mut self,
        locals: &mut ValueBindings,
        condition: &Expr,
        then_body: &'body Body,
        else_body: Option<&'body Body>,
    ) -> Result<Option<&'body Body>, EvalError> {
        let value = self.eval_expr(locals, condition)?;
        if is_truthy(&value)? {
            Ok(Some(then_body))
        } else {
            Ok(else_body)
        }
    }

    fn direct_range_items(
        &mut self, locals: &mut ValueBindings, statement: &Stmt, iterable: &Expr,
    ) -> Result<Option<ForEachItems>, EvalError> {
        let ExprKind::Call { func, args } = &iterable.kind else { return Ok(None); };
        if func != "표준.범위" || !matches!(args.len(), 3..=5) { return Ok(None); }

        // Read each bound once, in source order. Never re-evaluate it on resume.
        let mut values = Vec::with_capacity(args.len());
        for arg in args { values.push(self.eval_expr(locals, &arg.expr)?); }
        let whole = |index: usize| super::numeric_values::whole_range_bound(&values[index])
            .and_then(|n| n.to_i64());
        let (end, step, flag) = match args.len() {
            3 => (1, Some(1), 2),
            4 => (2, whole(1), 3),
            5 => (1, whole(3), 2),
            _ => unreachable!(),
        };
        let range = match (whole(0), whole(end), step, &values[flag]) {
            (Some(first), Some(last), Some(step), Value::Fixed64(flag))
                if flag.frac_part() == 0 && matches!(flag.int_part(), 0 | 1) =>
                Some(DirectRange { first, last, step, include_end: flag.int_part() == 1 }),
            _ => None,
        };
        if let Some((range, count)) = range.and_then(|r| r.count().map(|n| (r, n))) {
            let mut meter = self.work_cost.borrow_mut();
            meter.charge_dispatch()?;
            if args.len() != 3 || values[..2].iter().any(|v| !matches!(v, Value::Fixed64(_))) {
                meter.charge_element_visits(usize::try_from(count).unwrap_or(usize::MAX))?;
            }
            return Ok(Some(ForEachItems {
                remaining: VecDeque::new(),
                position: ForEachPosition { statement: statement.id(), item_count: count, next_item: 0, range: Some(range) },
            }));
        }
        // Invalid bounds, dimensioned values and integers outside the cursor
        // carrier keep the original builtin's diagnostics and value semantics.
        let result = self.eval_call(locals, func, values, self.source_span_for_expr(iterable));
        let value = self.finish_expression_evaluation(iterable, result)?;
        Ok(Some(ForEachItems::start(statement, self.foreach_items_from_value(iterable, value)?)))
    }

    fn snapshot_foreach_items(
        &mut self, locals: &mut ValueBindings, statement: &Stmt, iterable: &Expr,
    ) -> Result<ForEachItems, EvalError> {
        if let Some(items) = self.direct_range_items(locals, statement, iterable)? { return Ok(items); }
        let value = self.eval_expr(locals, iterable)?;
        self.iterable_items(statement, iterable, value)
    }

    fn iterable_items(&self, statement: &Stmt, iterable: &Expr, value: Value) -> Result<ForEachItems, EvalError> {
        let Value::ProgressionRange(bounds) = value else {
            return Ok(ForEachItems::start(statement, self.foreach_items_from_value(iterable, value)?));
        };
        let (first, last, step) = bounds.bounds();
        let range = DirectRange {
            first: first.into(), last: last.into(), step: step.into(), include_end: false,
        };
        let count = range.count().ok_or_else(|| EvalError::from("E_PROGRESSION_RANGE_STEP: 범위의 간격을 확인하세요".to_owned()))?;
        self.work_cost.borrow_mut().charge_element_visits(usize::try_from(count).unwrap_or(usize::MAX))?;
        Ok(ForEachItems {
            remaining: VecDeque::new(),
            position: ForEachPosition { statement: statement.id(), item_count: count, next_item: 0, range: Some(range) },
        })
    }

    fn foreach_items_from_value(&self, iterable: &Expr, mut value: Value) -> Result<Vec<Value>, EvalError> {
        match &mut value {
            Value::List(items) => Ok(std::mem::take(items)),
            Value::Set(items) => Ok(std::mem::take(items).into_values().collect()),
            Value::Map(entries) => Ok(std::mem::take(entries).into_values()
                .map(|entry| Value::List(vec![entry.key, entry.value]))
                .collect()),
            _ => {
                let original_span = self.program.legacy_span_in_original(iterable.span)
                    .or_else(|| self.program.legacy_comment_locations.as_ref()?.project(iterable.span))
                    .or_else(|| {
                        let source = self.program.compiler_source_text()?;
                        crate::source_analysis::static_span_in_original_source(
                            &self.program.program, source, iterable.span.start, iterable.span.end,
                        )
                    });
                Err(EvalError::ForeachIterableRequired { original_span })
            }
        }
    }

    pub(super) fn continue_outside_loop(&self, span: ddonirang_lang::Span) -> EvalError {
        if self.program.program.source_epoch != ddonirang_lang::SourceEpoch::PreV25 {
            return "건너뛰기는 반복 안에서만 사용할 수 있습니다".to_string().into();
        }
        let original_span = self.program.legacy_span_in_original(span);
        EvalError::ContinueOutsideForeach { original_span }
    }

    pub(super) fn enter_value_body_jobs<'body>(
        &mut self, locals: &ValueBindings, body: &'body Body,
    ) -> ValueBodyJobs<'body> {
        ValueBodyJobs {
            remaining: BodyCursor::new(body), branches: Vec::new(),
            last: Value::None,
            last_source: None,
            has_scope: self.enter_local_body_scope(locals, false),
            next_iteration: None,
            paused_statement: None,
        }
    }

    pub(super) fn resume_value_body_jobs<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>,
        input: Option<(Box<ValueBodyPending<'body>>, Result<Value, EvalError>)>,
        budget: Option<&WorkSliceBudget>,
    ) -> ValueBodyStep<'body> {
        match self.advance_value_body_jobs(locals, jobs, input, budget) {
            Ok(next @ (ValueBodyStep::Paused | ValueBodyStep::Evaluate(..))) => next,
            done => {
                for mut branch in jobs.branches.drain(..).rev() {
                    self.leave_value_branch_scope(locals, &mut branch);
                    self.finish_body_loop_binding(locals, branch.iteration);
                }
                if std::mem::take(&mut jobs.has_scope) {
                    self.exit_local_body_scope(locals, false);
                }
                match done {
                    Ok(step) => step,
                    Err(error) => ValueBodyStep::Complete(Err(error)),
                }
            }
        }
    }

    fn enter_value_branch<'body>(
        &mut self, locals: &ValueBindings, jobs: &mut ValueBodyJobs<'body>,
        body: &'body Body, iteration: Option<BodyLoop<'body>>, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) {
        let has_scope = self.enter_local_body_scope(locals, false);
        let remaining = std::mem::replace(&mut jobs.remaining, BodyCursor::new(body));
        jobs.branches.push(ValueBranch { remaining, has_scope, previous_try_value: None, contract: None, iteration, snapshot });
        jobs.last = Value::None;
        jobs.last_source = None;
    }

    fn advance_value_body_jobs<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>,
        input: Option<(Box<ValueBodyPending<'body>>, Result<Value, EvalError>)>,
        budget: Option<&WorkSliceBudget>,
    ) -> Result<ValueBodyStep<'body>, EvalError> {
        use ValueBodyPending as Pending;
        if let Some(body) = jobs.paused_statement.take() {
            debug_assert!(input.is_none(), "a paused statement has no unfinished child expression");
            if let Some(step) = self.advance_value_statement_body(locals, jobs, body, BodyInput::Start, budget)? {
                return Ok(step);
            }
        }
        if let Some((pending, result)) = input {
            match *pending {
                Pending::SumSubject { arms, default_body, snapshot } => {
                    let (selected, pattern) = self.prepare_sum_branch(locals, result?, arms, default_body)?;
                    let body = Box::new(ValueStatementBody {
                        completion: ValueStatementCompletion::Sum { pattern, snapshot },
                        jobs: BodyJobs::new(selected),
                        has_scope: self.enter_local_body_scope(locals, false),
                    });
                    if let Some(step) = self.advance_value_statement_body(locals, jobs, body, BodyInput::Start, budget)? {
                        return Ok(step);
                    }
                }
                Pending::GuardCondition { condition, body, snapshot } => {
                    if self.apply_guard_condition(condition, result?)? {
                        let body = Box::new(ValueStatementBody {
                            completion: ValueStatementCompletion::Guard(snapshot),
                            jobs: BodyJobs::new(body),
                            has_scope: self.enter_local_body_scope(locals, false),
                        });
                        if let Some(step) = self.advance_value_statement_body(locals, jobs, body, BodyInput::Start, budget)? {
                            return Ok(step);
                        }
                    } else {
                        self.restore_aborted_statement(locals, snapshot)?;
                    }
                }
                Pending::ContractTest { contract, after_recovery } => {
                    match self.route_deferred_contract(locals, contract, result?, after_recovery)? {
                        ContractRoute::Complete => {}
                        ContractRoute::Success(body) => {
                            self.enter_value_branch(locals, jobs, body, None, None);
                            jobs.branches.last_mut().expect("contract success branch").contract = Some(ContractBranch::Success);
                        }
                        ContractRoute::Recover(contract) => {
                            let body = contract.else_body;
                            let recovery = Box::new(ValueStatementBody {
                                completion: ValueStatementCompletion::ContractRecovery(contract),
                                jobs: BodyJobs::new(body),
                                has_scope: self.enter_local_body_scope(locals, false),
                            });
                            if let Some(step) = self.advance_value_statement_body(locals, jobs, recovery, BodyInput::Start, budget)? {
                                return Ok(step);
                            }
                        }
                    }
                }
                Pending::StatementBody(body) => {
                    if let Some(step) = self.advance_value_statement_body(
                        locals, jobs, body, BodyInput::Expression(result), budget,
                    )? {
                        return Ok(step);
                    }
                }
                Pending::TryAction { statement, snapshot } => {
                    let Stmt::Try { action, mode, body, .. } = statement else { unreachable!("try statement") };
                    if matches!(&result, Err(EvalError::RequiredCallRejected { .. }))
                        && matches!(mode, ddonirang_lang::TryMode::Recovery { .. })
                    {
                        let before = snapshot.as_deref().ok_or_else(|| EvalError::from(
                            "안되면의 호출 전 복원 지점이 필요합니다".to_owned()))?;
                        self.restore_frame_snapshot(locals, before);
                        self.enter_value_branch(locals, jobs, body, None, snapshot);
                    } else {
                        let result = result?;
                        match mode {
                            ddonirang_lang::TryMode::Probe => {
                                let previous = locals.replace("그것".to_owned(), result);
                                self.enter_value_branch(locals, jobs, body, None, snapshot);
                                let branch = jobs.branches.last_mut().expect("new try body");
                                branch.previous_try_value = Some(previous);
                                if branch.has_scope { self.bind_probe_source_type(action); }
                            }
                            ddonirang_lang::TryMode::Recovery { cause_span } => {
                                if let Some(pattern) = self.prepare_recovery_branch(locals, action, result, cause_span.is_some(), snapshot.as_deref())? {
                                    let body = Box::new(ValueStatementBody {
                                        completion: ValueStatementCompletion::Sum { pattern, snapshot },
                                        jobs: BodyJobs::new(body),
                                        has_scope: self.enter_local_body_scope(locals, false),
                                    });
                                    if let Some(step) = self.advance_value_statement_body(locals, jobs, body, BodyInput::Start, budget)? {
                                        return Ok(step);
                                    }
                                } else { self.restore_aborted_statement(locals, snapshot)?; }
                            }
                        }
                    }
                }
                Pending::Return(value) => {
                    let result = result?;
                    let producer = self.result_storage_producer(locals, value.id, value, false);
                    return Ok(ValueBodyStep::Complete(Ok(ThunkResult::Return(Some(result), producer))));
                }
                Pending::Expression { snapshot } => {
                    let value = result?;
                    // Only the final display supplies the body's value. An
                    // earlier one would otherwise be overwritten unseen.
                    if !self.aborted && !jobs.at_result_position() {
                        if let Some(Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. }) = jobs.remaining.previous() {
                            self.emit_expression_display(expr, value.clone())?;
                        }
                    }
                    jobs.last = value;
                    jobs.last_source = jobs.remaining.previous().and_then(value_expression).map(|expr| expr.id);
                    self.restore_aborted_statement(locals, snapshot)?;
                }
                Pending::If { then_body, else_body, snapshot } => {
                    let selected = if is_truthy(&result?)? { Some(then_body) } else { else_body };
                    if let Some(body) = selected {
                        self.enter_value_branch(locals, jobs, body, None, snapshot);
                    } else {
                        self.restore_aborted_statement(locals, snapshot)?;
                    }
                }
                Pending::Choose { mut next, body, else_body, snapshot } => {
                    if is_truthy(&result?)? {
                        self.enter_value_branch(locals, jobs, body, None, snapshot);
                    } else if let Some(branch) = next.next() {
                        return Ok(ValueBodyStep::Evaluate(&branch.condition, None, Box::new(Pending::Choose {
                            next, body: &branch.body, else_body, snapshot,
                        })));
                    } else {
                        self.enter_value_branch(locals, jobs, else_body, None, snapshot);
                    }
                }
                Pending::While { condition, body, snapshot } => {
                    let test = is_truthy(&result?)?;
                    if !self.aborted && test {
                        self.enter_value_branch(locals, jobs, body, Some(BodyLoop::While { condition, body }), snapshot);
                    } else {
                        self.restore_aborted_statement(locals, snapshot)?;
                    }
                }
                Pending::ForEach { statement, snapshot } => {
                    let state = self.begin_foreach(locals, statement, result?)?;
                    self.schedule_value_foreach(locals, jobs, state, snapshot)?;
                }
                Pending::DeclBlock(mut block) => {
                    if let Some((expr, expected)) = self.advance_decl_block(locals, &mut block, Some(result))? {
                        return Ok(ValueBodyStep::Evaluate(
                            expr, Some(expected), Box::new(Pending::DeclBlock(block)),
                        ));
                    }
                    self.restore_aborted_statement(locals, block.snapshot)?;
                }
                Pending::Definition { statement, plan, snapshot } => {
                    self.finish_definition(locals, plan, result?)?;
                    self.capture_written_root_value(locals, statement);
                    self.restore_aborted_statement(locals, snapshot)?;
                }
                Pending::IndexedResultFlow(mut flow) => {
                    match self.advance_indexed_result_flow(locals, &mut flow, result) {
                        Ok(IndexedWriteStep::Evaluate(expr, expected)) => {
                            return Ok(ValueBodyStep::Evaluate(expr, expected, Box::new(Pending::IndexedResultFlow(flow))));
                        }
                        done => self.finish_deferred_result_flow(locals, *flow, done)?,
                    }
                }
                Pending::IndexedWrite(write) => {
                    if let Some(step) = self.resume_indexed_write_in_value_body(locals, write, Some(result))? {
                        return Ok(step);
                    }
                }
                Pending::Assignment { statement, assignment, snapshot } => {
                    self.finish_assignment(locals, *assignment, result)?;
                    self.capture_written_root_value(locals, statement);
                    self.restore_aborted_statement(locals, snapshot)?;
                }
            }
        }
        loop {
            if !self.aborted {
                let has_work = jobs.next_iteration.is_some() || jobs.remaining.peek().is_some();
                if has_work && budget.is_some_and(|budget| budget.reached(&self.work_cost.borrow())) {
                    return Ok(ValueBodyStep::Paused);
                }
                if let Some(iteration) = jobs.next_iteration.take() {
                    match iteration {
                        PendingIteration::Repeat { body, snapshot } => {
                            self.work_cost.borrow_mut().charge_dispatch()?;
                            self.enter_value_branch(locals, jobs, body, Some(BodyLoop::Repeat(body)), snapshot);
                        }
                        PendingIteration::ForEach { state, snapshot } => {
                            self.enter_value_foreach(locals, jobs, state, snapshot)?;
                        }
                    }
                    continue;
                }
                if let Some(stmt) = jobs.remaining.next() {
                    jobs.last = Value::None;
                    jobs.last_source = None;
                    self.charge_statement_dispatch(stmt)?;
                    // Only an ordinary slice may finish an eligible append in one step.
                    if (budget.is_none() || self.live_slice.is_some_and(|slice| slice.ordinary))
                        && self.try_local_append(locals, stmt)?
                    {
                        continue;
                    }
                    let owns_abort_frame = matches!(stmt, Stmt::Contract { .. });
                    let snapshot = (!owns_abort_frame && !statement_cannot_abort(stmt))
                        .then(|| Box::new(self.capture_frame_snapshot(locals)));
                    match stmt {
                        Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                            return Ok(ValueBodyStep::Evaluate(expr, None, Box::new(Pending::Expression { snapshot })));
                        }
                        Stmt::Return { value, .. } => {
                            return Ok(ValueBodyStep::Evaluate(value, None, Box::new(Pending::Return(value))));
                        }
                        Stmt::If { condition, then_body, else_body, .. } => {
                            return Ok(ValueBodyStep::Evaluate(condition, None, Box::new(Pending::If {
                                then_body, else_body: else_body.as_ref(), snapshot,
                            })));
                        }
                        Stmt::Choose { branches, else_body, .. } => {
                            let mut next = branches.iter();
                            if let Some(branch) = next.next() {
                                return Ok(ValueBodyStep::Evaluate(&branch.condition, None, Box::new(Pending::Choose {
                                    next, body: &branch.body, else_body, snapshot,
                                })));
                            }
                            self.enter_value_branch(locals, jobs, else_body, None, snapshot);
                            continue;
                        }
                        Stmt::SumMatch { subject, arms, default_body, .. } => {
                            return Ok(ValueBodyStep::Evaluate(subject, None, Box::new(Pending::SumSubject {
                                arms, default_body: default_body.as_ref(), snapshot,
                            })));
                        }
                        Stmt::Guard { condition, body, .. } => {
                            return Ok(ValueBodyStep::Evaluate(condition, None, Box::new(Pending::GuardCondition {
                                condition: condition.id, body, snapshot,
                            })));
                        }
                        Stmt::Contract { kind, mode, condition, then_body, else_body, .. } => {
                            return Ok(ValueBodyStep::Evaluate(condition, None, Box::new(Pending::ContractTest {
                                contract: Box::new(DeferredContract {
                                    kind: kind.clone(), mode: *mode, condition, then_body: then_body.as_ref(), else_body,
                                    snapshot: Box::new(self.capture_frame_snapshot(locals)),
                                }),
                                after_recovery: false,
                            })));
                        }
                        Stmt::Try { action, .. } => {
                            return Ok(ValueBodyStep::Evaluate(action, None, Box::new(
                                Pending::TryAction { statement: stmt, snapshot },
                            )));
                        }
                        Stmt::Repeat { body, .. } => {
                            jobs.next_iteration = Some(PendingIteration::Repeat { body, snapshot });
                            continue;
                        }
                        Stmt::While { condition, body, .. } => {
                            return Ok(ValueBodyStep::Evaluate(condition, None, Box::new(Pending::While {
                                condition, body, snapshot,
                            })));
                        }
                        Stmt::ForEach { iterable, .. } => {
                            if self.program.program.origin.is_simultaneous(stmt.id()) {
                                self.eval_simultaneous(locals, stmt)?;
                                continue;
                            }
                            if let Some(items) = self.direct_range_items(locals, stmt, iterable)? {
                                let state = self.bind_foreach(locals, stmt, items);
                                self.schedule_value_foreach(locals, jobs, state, snapshot)?;
                                continue;
                            }
                            return Ok(ValueBodyStep::Evaluate(iterable, None, Box::new(Pending::ForEach {
                                statement: stmt, snapshot,
                            })));
                        }
                        Stmt::RequiredBlock { body, .. } => {
                            self.enter_value_branch(locals, jobs, body, None, snapshot);
                            continue;
                        }
                        Stmt::DeclBlock { .. } => {
                            let mut block = Box::new(DeclBlockWork::new(stmt, snapshot));
                            if let Some((expr, expected)) = self.advance_decl_block(locals, &mut block, None)? {
                                return Ok(ValueBodyStep::Evaluate(
                                    expr, Some(expected), Box::new(Pending::DeclBlock(block)),
                                ));
                            }
                            self.restore_aborted_statement(locals, block.snapshot)?;
                            continue;
                        }
                        Stmt::Definition { id, name, type_ref, value, .. } => {
                            if let Some(plan) = self.prepare_definition(locals, *id, name, type_ref, value)? {
                                return Ok(ValueBodyStep::Evaluate(value, Some(type_ref.clone()), Box::new(
                                    Pending::Definition { statement: stmt, plan, snapshot },
                                )));
                            }
                        }
                        Stmt::ResultFlow { destination, producer, .. } if !matches!(destination.kind, ExprKind::Var(_)) => {
                            if let Some(flow) = self.prepare_indexed_result_flow(locals, stmt, destination, snapshot)? {
                                return Ok(ValueBodyStep::Evaluate(
                                    producer, self.replacement_expected_type(destination, producer),
                                    Box::new(Pending::IndexedResultFlow(flow)),
                                ));
                            }
                            continue;
                        }
                        Stmt::Mutate { id, target, value, .. }
                        | Stmt::ResultFlow { id, destination: target, producer: value, .. } => {
                            if let Some(mut assignment) = self.prepare_assignment(locals, stmt, *id, target, value)? {
                                if !assignment.selection_indices.is_empty() {
                                    let write = IndexedWrite::new(stmt, assignment, snapshot);
                                    if let Some(step) = self.resume_indexed_write_in_value_body(locals, write, None)? {
                                        return Ok(step);
                                    }
                                    continue;
                                }
                                let expected = assignment.expected.take();
                                return Ok(ValueBodyStep::Evaluate(value, expected, Box::new(Pending::Assignment {
                                    statement: stmt, assignment: Box::new(assignment), snapshot,
                                })));
                            }
                        }
                        _ => match self.eval_stmt_for_value(locals, stmt)? {
                            ThunkResult::Value(value) => {
                                jobs.last = value;
                                jobs.last_source = value_expression(stmt).map(|expr| expr.id);
                            }
                            transfer @ (ThunkResult::ContinueLoop(_) | ThunkResult::Break(_)) => {
                                if let Some(step) = self.apply_value_transfer(locals, jobs, transfer)? {
                                    return Ok(step);
                                }
                                continue;
                            }
                            terminal => return Ok(ValueBodyStep::Complete(Ok(terminal))),
                        },
                    }
                    if self.aborted && !owns_abort_frame {
                        self.restore_aborted_statement(locals, snapshot)?;
                    }
                    continue;
                }
            }
            let Some(mut branch) = jobs.branches.pop() else {
                let value = if self.aborted { Value::None } else { std::mem::replace(&mut jobs.last, Value::None) };
                return Ok(ValueBodyStep::Complete(Ok(ThunkResult::Value(value))));
            };
            self.leave_value_branch_scope(locals, &mut branch);
            if branch.iteration.is_some() {
                if let Some(step) = self.resume_value_loop(locals, jobs, branch)? {
                    return Ok(step);
                }
            } else {
                if branch.contract.is_none() {
                    self.restore_aborted_statement(locals, branch.snapshot)?;
                }
                jobs.remaining = branch.remaining;
            }
        }
    }

    fn advance_value_statement_body<'body>(
        &mut self, locals: &mut ValueBindings, value_jobs: &mut ValueBodyJobs<'body>,
        mut body: Box<ValueStatementBody<'body>>, mut input: BodyInput,
        budget: Option<&WorkSliceBudget>,
    ) -> Result<Option<ValueBodyStep<'body>>, EvalError> {
        loop {
            match self.resume_body_jobs(locals, &mut body.jobs, input, budget) {
                BodyStep::Paused => {
                    value_jobs.paused_statement = Some(body);
                    return Ok(Some(ValueBodyStep::Paused));
                }
                BodyStep::Expression(expr, expected) => {
                    return Ok(Some(ValueBodyStep::Evaluate(expr, expected, Box::new(
                        ValueBodyPending::StatementBody(body),
                    ))));
                }
                BodyStep::Statement(stmt) => input = BodyInput::Statement(self.eval_stmt(locals, stmt)),
                BodyStep::Complete(result) => {
                    if body.has_scope { self.exit_local_body_scope(locals, false); }
                    if let ValueStatementCompletion::Sum { pattern, .. } = &mut body.completion {
                        self.close_sum_pattern_scope(locals, pattern.take());
                    }
                    return match result? {
                        FlowControl::Continue => match body.completion {
                            ValueStatementCompletion::ContractRecovery(contract) => {
                                if self.after_deferred_contract_recovery(locals, &contract) {
                                    Ok(Some(ValueBodyStep::Evaluate(contract.condition, None, Box::new(
                                        ValueBodyPending::ContractTest { contract, after_recovery: true },
                                    ))))
                                } else {
                                    Ok(None)
                                }
                            }
                            ValueStatementCompletion::Guard(snapshot)
                            | ValueStatementCompletion::Sum { snapshot, .. } => {
                                self.restore_aborted_statement(locals, snapshot)?;
                                Ok(None)
                            }
                        },
                        FlowControl::Return(value, producer) => Ok(Some(ValueBodyStep::Complete(Ok(ThunkResult::Return(value, producer))))),
                        FlowControl::ContinueLoop(span) => self.apply_value_transfer(locals, value_jobs, ThunkResult::ContinueLoop(span)),
                        FlowControl::Break(span) => self.apply_value_transfer(locals, value_jobs, ThunkResult::Break(span)),
                    };
                }
            }
        }
    }

    fn apply_value_transfer<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>, transfer: ThunkResult,
    ) -> Result<Option<ValueBodyStep<'body>>, EvalError> {
        let Some(index) = jobs.branches.iter().rposition(|branch| branch.iteration.is_some()) else {
            return Ok(Some(ValueBodyStep::Complete(Ok(transfer))));
        };
        let frame = self.leave_value_loop(locals, jobs, index);
        let joined = matches!(&frame.iteration, Some(BodyLoop::ForEach(state)) if is_inner_joined_axis(state.iterable));
        match transfer {
            ThunkResult::ContinueLoop(span) => {
                if !matches!(frame.iteration, Some(BodyLoop::ForEach(_)))
                    && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25
                {
                    self.finish_body_loop_binding(locals, frame.iteration);
                    return Err(self.continue_outside_loop(span));
                }
                self.resume_value_loop(locals, jobs, frame)
            }
            _ => {
                jobs.remaining = frame.remaining;
                jobs.last = Value::None;
                jobs.last_source = None;
                self.finish_body_loop_binding(locals, frame.iteration);
                self.restore_aborted_statement(locals, frame.snapshot)?;
                if joined && matches!(transfer, ThunkResult::Break(_)) {
                    // An inner axis of a several-axis loop takes the outer axes with it.
                    return self.apply_value_transfer(locals, jobs, transfer);
                }
                Ok(None)
            }
        }
    }

    fn leave_value_branch_scope(&mut self, locals: &mut ValueBindings, branch: &mut ValueBranch<'_>) {
        if branch.has_scope { self.exit_local_body_scope(locals, false); }
        if let Some(previous) = branch.previous_try_value.take() {
            restore_local_binding(locals, "그것", previous);
        }
        if let Some(BodyLoop::ForEach(state)) = &branch.iteration {
            locals.retain(|name, _| state.iteration_locals.contains(name));
            self.current_binding_types_mut().retain(|name, _| state.iteration_locals.contains(name));
        }
    }

    fn leave_value_loop<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>, index: usize,
    ) -> ValueBranch<'body> {
        for mut branch in jobs.branches.drain(index..).rev() {
            self.leave_value_branch_scope(locals, &mut branch);
            if branch.iteration.is_some() { return branch; }
        }
        unreachable!("the nearest loop was selected before leaving its scopes")
    }

    fn resume_value_loop<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>, frame: ValueBranch<'body>,
    ) -> Result<Option<ValueBodyStep<'body>>, EvalError> {
        jobs.remaining = frame.remaining;
        jobs.last = Value::None;
        jobs.last_source = None;
        if self.aborted {
            self.finish_body_loop_binding(locals, frame.iteration);
            self.restore_aborted_statement(locals, frame.snapshot)?;
            return Ok(None);
        }
        match frame.iteration.expect("a value loop frame has a repetition policy") {
            BodyLoop::Repeat(body) => {
                jobs.next_iteration = Some(PendingIteration::Repeat { body, snapshot: frame.snapshot });
            }
            BodyLoop::While { condition, body } => {
                return Ok(Some(ValueBodyStep::Evaluate(condition, None, Box::new(ValueBodyPending::While {
                    condition, body, snapshot: frame.snapshot,
                }))));
            }
            BodyLoop::ForEach(state) => self.schedule_value_foreach(locals, jobs, state, frame.snapshot)?,
        }
        Ok(None)
    }

    fn schedule_value_foreach<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>,
        state: Box<BodyForEach<'body>>, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Result<(), EvalError> {
        if !self.aborted && !state.items.is_empty() {
            jobs.next_iteration = Some(PendingIteration::ForEach { state, snapshot });
            return Ok(());
        }
        self.finish_body_loop_binding(locals, Some(BodyLoop::ForEach(state)));
        self.restore_aborted_statement(locals, snapshot)
    }

    fn enter_value_foreach<'body>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ValueBodyJobs<'body>,
        mut state: Box<BodyForEach<'body>>, snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Result<(), EvalError> {
        let charge = self.work_cost.borrow_mut().charge_element_visits(1);
        if let Err(error) = charge {
            self.finish_body_loop_binding(locals, Some(BodyLoop::ForEach(state)));
            return Err(error.into());
        }
        self.bind_foreach_item(locals, &mut state);
        self.enter_value_branch(locals, jobs, state.body, Some(BodyLoop::ForEach(state)), snapshot);
        Ok(())
    }

    pub(super) fn eval_body_for_value(
        &mut self,
        locals: &mut ValueBindings,
        body: &Body,
    ) -> Result<Value, EvalError> {
        let result = self.eval_body_for_value_inner(locals, body)?;
        self.finish_value_body_result(result)
    }

    pub(super) fn finish_value_body_result(&self, result: ThunkResult) -> Result<Value, EvalError> {
        match result {
            ThunkResult::Value(v) | ThunkResult::Return(Some(v), _) => Ok(v),
            ThunkResult::Return(None, _) => Err("E_RESULTPLACE_TERMINAL_SCOPE: 익명 값 본문은 마침으로 끝낼 수 없습니다".to_string().into()),
            ThunkResult::ContinueLoop(span) => Err(self.continue_outside_loop(span)),
            ThunkResult::Break(_) => Err("멈추기는 반복 안에서만 사용할 수 있습니다"
                .to_string()
                .into()),
        }
    }

    pub(super) fn eval_body_for_value_inner(
        &mut self,
        locals: &mut ValueBindings,
        body: &Body,
    ) -> Result<ThunkResult, EvalError> {
        self.with_local_body_scope(locals,false,|context,locals|context.eval_body_for_value_unscoped(locals,body))
    }

    fn eval_body_for_value_unscoped(
        &mut self, locals: &mut ValueBindings, body: &Body,
    ) -> Result<ThunkResult, EvalError> {
        let mut jobs = ValueBodyJobs {
            remaining: BodyCursor::new(body), branches: Vec::new(), last: Value::None, last_source: None, has_scope: false,
            next_iteration: None,
            paused_statement: None,
        };
        let mut input = None;
        loop {
            input = match self.resume_value_body_jobs(locals, &mut jobs, input, None) {
                ValueBodyStep::Paused => unreachable!("no slice budget in this value body evaluation"),
                ValueBodyStep::Evaluate(expression, expected, pending) => Some((pending, match expected {
                    Some(kind) => self.eval_expr_expected(locals, expression, &kind),
                    None => self.eval_expr(locals, expression),
                })),
                ValueBodyStep::Complete(result) => return result,
            };
        }
    }

    pub(super) fn eval_stmt_for_value(
        &mut self,
        locals: &mut ValueBindings,
        stmt: &Stmt,
    ) -> Result<ThunkResult, EvalError> {
        if self.aborted {
            return Ok(ThunkResult::Value(Value::None));
        }
        match stmt {
            Stmt::LifecycleBlock { .. } => Ok(ThunkResult::Value(Value::None)),
            Stmt::DeclBlock { .. } | Stmt::Definition { .. } | Stmt::DerivedBinding {..} | Stmt::SumDefinition {..} => match self.eval_stmt(locals, stmt)? {
                FlowControl::Continue => Ok(ThunkResult::Value(Value::None)),
                FlowControl::Return(value, producer) => Ok(ThunkResult::Return(value, producer)),
                FlowControl::ContinueLoop(span) => Ok(ThunkResult::ContinueLoop(span)),
                FlowControl::Break(span) => Ok(ThunkResult::Break(span)),
            },
            Stmt::Mutate { .. } | Stmt::ResultFlow { .. } | Stmt::SumMatch {..} => match self.eval_stmt(locals, stmt)? {
                FlowControl::Continue => Ok(ThunkResult::Value(Value::None)),
                FlowControl::Return(value, producer) => Ok(ThunkResult::Return(value, producer)),
                FlowControl::ContinueLoop(span) => Ok(ThunkResult::ContinueLoop(span)),
                FlowControl::Break(span) => Ok(ThunkResult::Break(span)),
            },
            Stmt::Receive { .. } => Ok(ThunkResult::Value(Value::None)),
            Stmt::Send { .. } => match self.eval_stmt(locals, stmt)? {
                FlowControl::Continue => Ok(ThunkResult::Value(Value::None)),
                FlowControl::Return(value, producer) => Ok(ThunkResult::Return(value, producer)),
                FlowControl::ContinueLoop(span) => Ok(ThunkResult::ContinueLoop(span)),
                FlowControl::Break(span) => Ok(ThunkResult::Break(span)),
            },
            Stmt::Expr { expr, .. } | Stmt::Show { expr, .. } | Stmt::Inspect { expr, .. } => {
                Ok(ThunkResult::Value(self.eval_expr(locals, expr)?))
            }
            Stmt::MetaBlock { .. } => match self.eval_stmt(locals, stmt)? {
                FlowControl::Continue => Ok(ThunkResult::Value(Value::None)),
                FlowControl::Return(value, producer) => Ok(ThunkResult::Return(value, producer)),
                FlowControl::ContinueLoop(span) => Ok(ThunkResult::ContinueLoop(span)),
                FlowControl::Break(span) => Ok(ThunkResult::Break(span)),
            },
            Stmt::PublicObservation { .. } => match self.eval_stmt(locals, stmt)? {
                FlowControl::Continue => Ok(ThunkResult::Value(Value::None)),
                FlowControl::Return(value, producer) => Ok(ThunkResult::Return(value, producer)),
                FlowControl::ContinueLoop(span) => Ok(ThunkResult::ContinueLoop(span)),
                FlowControl::Break(span) => Ok(ThunkResult::Break(span)),
            },
            Stmt::Pragma { name, args, .. } if name == crate::condition_hooks::CLASH =>
                Err(crate::condition_hooks::clash_message(args).into()),
            Stmt::Pragma { .. } => Ok(ThunkResult::Value(Value::None)),
            Stmt::Finish { .. } => Ok(ThunkResult::Return(None, None)),
            Stmt::Return { value, .. } => {
                let result = self.eval_expr(locals, value)?;
                let producer = self.result_storage_producer(locals, value.id, value, false);
                Ok(ThunkResult::Return(Some(result), producer))
            }
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => {
                let cond = self.eval_expr(locals, condition)?;
                if is_truthy(&cond)? {
                    self.eval_body_for_value_inner(locals, then_body)
                } else if let Some(body) = else_body {
                    self.eval_body_for_value_inner(locals, body)
                } else {
                    Ok(ThunkResult::Value(Value::None))
                }
            }
            Stmt::Try { action, mode, body, .. } => {
                let before = matches!(mode, ddonirang_lang::TryMode::Recovery { .. })
                    .then(|| self.capture_frame_snapshot(locals));
                let result = self.eval_expr(locals, action);
                if matches!(&result, Err(EvalError::RequiredCallRejected { .. })) {
                    if let Some(before) = before {
                        self.restore_frame_snapshot(locals, &before);
                        return self.eval_body_for_value_inner(locals, body);
                    }
                }
                let value = result?;
                if let ddonirang_lang::TryMode::Recovery { cause_span } = mode {
                    let Some(pattern) = self.prepare_recovery_branch(locals, action, value, cause_span.is_some(), None)? else {
                        return Ok(ThunkResult::Value(Value::None));
                    };
                    let result = self.eval_body_for_value_inner(locals, body);
                    self.close_sum_pattern_scope(locals, pattern);
                    return result;
                }
                let prev = locals.replace("그것".to_string(), value);
                let out = self.eval_body_for_value_inner(locals, body);
                if let Some(prev) = prev {
                    locals.insert("그것".to_string(), prev);
                } else {
                    locals.discard("그것");
                }
                out
            }
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => {
                for branch in branches {
                    let cond = self.eval_expr(locals, &branch.condition)?;
                    if is_truthy(&cond)? {
                        return self.eval_body_for_value_inner(locals, &branch.body);
                    }
                }
                self.eval_body_for_value_inner(locals, else_body)
            }
            Stmt::Repeat { body, .. } => {
                loop {
                    if self.aborted {
                        break;
                    }
                    self.work_cost.borrow_mut().charge_dispatch()?;
                    match self.eval_body_for_value_inner(locals, body)? {
                        ThunkResult::Value(_) => {}
                        ThunkResult::Return(value, producer) => return Ok(ThunkResult::Return(value, producer)),
                        ThunkResult::ContinueLoop(span) => {
                            if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25 {
                                return Err(self.continue_outside_loop(span));
                            }
                            continue;
                        }
                        ThunkResult::Break(_) => break,
                    }
                }
                Ok(ThunkResult::Value(Value::None))
            }
            Stmt::While {
                condition, body, ..
            } => {
                loop {
                    if self.aborted {
                        break;
                    }
                    let cond = self.eval_expr(locals, condition)?;
                    if !is_truthy(&cond)? {
                        break;
                    }
                    match self.eval_body_for_value_inner(locals, body)? {
                        ThunkResult::Value(_) => {}
                        ThunkResult::Return(value, producer) => return Ok(ThunkResult::Return(value, producer)),
                        ThunkResult::ContinueLoop(span) => {
                            if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25 {
                                return Err(self.continue_outside_loop(span));
                            }
                            continue;
                        }
                        ThunkResult::Break(_) => break,
                    }
                }
                Ok(ThunkResult::Value(Value::None))
            }
            Stmt::ForEach {
                item,
                iterable,
                body,
                ..
            } => {
                if self.program.program.origin.is_simultaneous(stmt.id()) {
                    self.eval_simultaneous(locals, stmt)?;
                    return Ok(ThunkResult::Value(Value::None));
                }
                let mut items = self.snapshot_foreach_items(locals, stmt, iterable)?;
                let previous = locals.get(item).cloned();
                let previous_types = self.binding_type_scopes.last().unwrap().clone();
                let previous_root_type = self.root_binding_types.remove(item);
                self.declare_binding_type(item, &TypeRef::Infer);
                self.enter_loop_name(item);
                let outcome = (|| -> Result<ThunkResult, EvalError> {
                    while let Some(value) = items.next() {
                        if self.aborted {
                            break;
                        }
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        self.root_binding_types.remove(item);
                        self.declare_binding_type(item, &inferred_binding_type(&value));
                        locals.insert(item.clone(), value);
                        let iteration_locals = locals.keys().cloned().collect::<HashSet<_>>();
                        let step = self.eval_body_for_value_inner(locals, body);
                        locals.retain(|name, _| iteration_locals.contains(name));
                        self.current_binding_types_mut().retain(|name, _| iteration_locals.contains(name));
                        match step? {
                            ThunkResult::Value(_) => {}
                            ThunkResult::Return(value, producer) => {
                                return Ok(ThunkResult::Return(value, producer));
                            }
                            ThunkResult::ContinueLoop(_) => continue,
                            ThunkResult::Break(span) if is_inner_joined_axis(iterable) => return Ok(ThunkResult::Break(span)),
                            ThunkResult::Break(_) => break,
                        }
                        if self.aborted {
                            break;
                        }
                    }
                    Ok(ThunkResult::Value(Value::None))
                })();
                self.leave_loop_name(item);
                restore_local_binding(locals, item, previous);
                self.restore_foreach_binding_types(item, previous_types);
                self.root_binding_types.remove(item);
                if let Some(previous) = previous_root_type {
                    self.root_binding_types.insert(item.clone(), previous);
                }
                outcome
            }
            Stmt::Hook { id, kind, body, .. } => {
                self.prepare_rewritten_hook(*id, locals)?;
                let due = self.periodic_hook_is_due(*kind)?;
                self.count_selected_start_hook(*kind, due);
                if due {
                    self.eval_body_for_value_inner(locals, body)
                } else {
                    Ok(ThunkResult::Value(Value::None))
                }
            }
            Stmt::RequiredBlock { body, .. } => self.eval_body_for_value_inner(locals, body),
            Stmt::HookWhile { .. } => Err(
                "E_RUNTIME_UNSUPPORTED_STMT: `(조건)인 동안`은 여기서 쓸 수 없습니다. 되풀이는 `(조건)인 동안 { ... }.`으로 적으세요"
                    .to_string()
                    .into(),
            ),
            Stmt::HookWhenBecomes { .. } => Err(
                "E_RUNTIME_UNSUPPORTED_STMT: `(조건)이 될때`는 다른 블록 안에 쓸 수 없습니다. 원문의 맨 바깥이나 작품의 시작 움직씨 바로 안에 적으세요"
                    .to_string()
                    .into(),
            ),
            Stmt::BeatBlock { .. } => Err(
                "E_RUNTIME_UNSUPPORTED_STMT: 현재 ddonirang-tool 실행기에서는 박자/훅 문장을 지원하지 않습니다"
                    .to_string()
                    .into(),
            ),
            Stmt::Quantifier { .. } => Ok(ThunkResult::Value(Value::None)),
            Stmt::Break { span, .. } => Ok(ThunkResult::Break(*span)),
            Stmt::ContinueLoop { span, .. } => Ok(ThunkResult::ContinueLoop(*span)),
            Stmt::Contract {
                kind,
                mode,
                condition,
                then_body,
                else_body,
                ..
            } => {
                let snapshot = self.capture_frame_snapshot(locals);
                let cond_value = self.eval_expr(locals, condition)?;
                if self.aborted {
                    self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
                    return Ok(ThunkResult::Value(Value::None));
                }
                let ok = is_truthy(&cond_value)?;
                match kind {
                    ddonirang_lang::ContractKind::Pre => {
                        if ok {
                            if let Some(body) = then_body {
                                let out = self.eval_body_for_value_inner(locals, body)?;
                                Ok(out)
                            } else {
                                Ok(ThunkResult::Value(Value::None))
                            }
                        } else {
                            match self.eval_body(locals, else_body)? {
                                FlowControl::Continue => {}
                                FlowControl::Return(value, producer) => {
                                    return Ok(ThunkResult::Return(value, producer))
                                }
                                FlowControl::ContinueLoop(span) => {
                                    return Ok(ThunkResult::ContinueLoop(span))
                                }
                                FlowControl::Break(span) => return Ok(ThunkResult::Break(span)),
                            }
                            if self.aborted {
                                self.restore_frame_snapshot_preserving_abort_contract_diag(
                                    locals, &snapshot,
                                );
                                return Ok(ThunkResult::Value(Value::None));
                            }
                            if matches!(mode, ddonirang_lang::ContractMode::Abort) {
                                self.restore_frame_snapshot(locals, &snapshot);
                            }
                            self.emit_contract_violation(
                                ddonirang_lang::ContractKind::Pre,
                                *mode,
                                condition,
                                "전제하에 조건이 실패했습니다".to_string(),
                            );
                            Ok(ThunkResult::Value(Value::None))
                        }
                    }
                    ddonirang_lang::ContractKind::Post => {
                        if !ok {
                            match self.eval_body(locals, else_body)? {
                                FlowControl::Continue => {}
                                FlowControl::Return(value, producer) => {
                                    return Ok(ThunkResult::Return(value, producer))
                                }
                                FlowControl::ContinueLoop(span) => {
                                    return Ok(ThunkResult::ContinueLoop(span))
                                }
                                FlowControl::Break(span) => return Ok(ThunkResult::Break(span)),
                            }
                            if self.aborted {
                                self.restore_frame_snapshot_preserving_abort_contract_diag(
                                    locals, &snapshot,
                                );
                                return Ok(ThunkResult::Value(Value::None));
                            }
                            let cond_value = self.eval_expr(locals, condition)?;
                            if self.aborted {
                                self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
                                return Ok(ThunkResult::Value(Value::None));
                            }
                            if !is_truthy(&cond_value)? {
                                if matches!(mode, ddonirang_lang::ContractMode::Abort) {
                                    self.restore_frame_snapshot(locals, &snapshot);
                                }
                                self.emit_contract_violation(
                                    ddonirang_lang::ContractKind::Post,
                                    *mode,
                                    condition,
                                    "보장하고 조건이 실패했습니다".to_string(),
                                );
                                return Ok(ThunkResult::Value(Value::None));
                            }
                        }
                        if let Some(body) = then_body {
                            let out = self.eval_body_for_value_inner(locals, body)?;
                            Ok(out)
                        } else {
                            Ok(ThunkResult::Value(Value::None))
                        }
                    }
                }
            }
            Stmt::Guard { .. } => match self.eval_stmt(locals, stmt)? {
                FlowControl::Continue => Ok(ThunkResult::Value(Value::None)),
                FlowControl::Return(value, producer) => Ok(ThunkResult::Return(value, producer)),
                FlowControl::ContinueLoop(span) => Ok(ThunkResult::ContinueLoop(span)),
                FlowControl::Break(span) => Ok(ThunkResult::Break(span)),
            },
        }
    }

    pub(super) fn charge_statement_dispatch(&self, statement: &Stmt) -> Result<(), EvalError> {
        let _registry_key = stmt_registry_key(statement);
        self.work_cost.borrow_mut().charge_dispatch()?;
        Ok(())
    }

    pub(super) fn eval_root_stmt(
        &mut self, locals: &mut ValueBindings, statement: &Stmt,
    ) -> Result<FlowControl, EvalError> {
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            return self.run_statement_body(locals, BodyJobs::root(statement));
        }
        if !self.aborted {
            self.charge_statement_dispatch(statement)?;
        }
        self.eval_stmt(locals, statement)
    }

    // The body sequencer charges before it hands the statement to this executor.
    pub(super) fn eval_stmt(&mut self,locals:&mut ValueBindings,stmt:&Stmt)->Result<FlowControl,EvalError>{
        let result=self.eval_stmt_inner(locals,stmt);
        if result.is_ok() {
            self.capture_written_root_value(locals, stmt);
        }
        result
    }

    fn capture_written_root_value(&self, locals: &ValueBindings, stmt: &Stmt) {
        if !self.aborted&&!self.guard_rejected{
            if let Some(plan)=&self.program.numeric_constraint_plan{
                let owner=match stmt{
                    Stmt::Definition{id,..}=>Some(*id),
                    Stmt::Mutate{id,..}|Stmt::ResultFlow{id,..}=>plan.root_capture_writes.get(id).copied(),
                    _=>None,
                };
                if let Some(binding)=owner.and_then(|id|plan.source_capture_bindings.get(&id)){
                    if let Some(value)=locals.get(&binding.name){self.source_root_values.borrow_mut().insert(binding.declaration,value.clone());}
                }
            }
        }
    }

    fn advance_decl_block<'stmt>(
        &mut self, locals: &mut ValueBindings, block: &mut DeclBlockWork<'stmt>,
        input: Option<Result<Value, EvalError>>,
    ) -> Result<Option<(&'stmt Expr, TypeRef)>, EvalError> {
        if let Some(plan) = block.pending.take() {
            self.finish_decl_item(locals, plan, input.expect("an initializer was requested")?)?;
        }
        while let Some(item) = block.next() {
            let Some((plan, value)) = self.prepare_decl_item(item)? else { continue; };
            if let Some(value) = value {
                self.finish_decl_item(locals, plan, value)?;
            } else {
                block.pending = Some(plan);
                return Ok(Some((
                    item.value.as_ref().expect("the item needs its initializer"), item.type_ref.clone(),
                )));
            }
        }
        Ok(None)
    }

    // Only called after normal local and world lookup failed. A declared
    // empty slot is not a missing name or an explicitly stored 없음.
    pub(super) fn declared_without_initial_value(&self, name: &str) -> bool {
        if !self.program.top_level_decl_names.contains(name) { return false; }
        let empty = |stmt: &Stmt| matches!(stmt, Stmt::DeclBlock { items, .. }
            if items.iter().any(|item| item.name == name && item.value.is_none()));
        let program = &self.program.program;
        program.root_stmts.iter().any(empty) || program.items.iter().any(|item| {
            let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
            seed.body.as_ref().is_some_and(|body| body.stmts.iter().any(|stmt| {
                seed.is_relocated_top_level_setup(stmt) && empty(stmt)
            }))
        })
    }

    fn prepare_decl_item<'stmt>(
        &mut self, item: &'stmt ddonirang_lang::ast::DeclItem,
    ) -> Result<Option<(DeclItemPlan<'stmt>, Option<Value>)>, EvalError> {
        if self.program.derived_plan.declaration_ids.contains(&item.id) {
            self.pending_top_level_decl_names.remove(&item.name);
            self.declare_binding_type(&item.name,&item.type_ref);
            return Ok(None);
        }
        if self.local_body_scopes.last().is_some_and(|scope|scope.previous.contains_key(&item.name)) {
            return Err(format!("E_V25_DEFINITION_DUPLICATE: 이미 정의된 이름을 다시 정의할 수 없습니다: {}",item.name).into());
        }
        let is_top_level_decl = !self.owns_pure_local_bindings()
            && self.pending_top_level_decl_names.remove(&item.name);
        let body_local = !is_top_level_decl && !self.local_body_scopes.is_empty();
        let resource_exists = if body_local { false } else if is_top_level_decl {
            self.committed_resource_exists(&item.name)
        } else {
            self.resource_exists(&item.name)
        };
        // Reopened top-level setup reuses its committed slot and cannot
        // evaluate the original initializer again.
        let value = if is_top_level_decl && resource_exists {
            Some(self.get_resource(&item.name).ok_or_else(|| EvalError::Message(
                format!("E_CHAEBI_RESOURCE_UNRESOLVED: 채비의 저장 값을 읽을 수 없습니다: {}", item.name),
            ))?)
        } else if item.value.is_some() {
            None
        } else if matches!(item.kind, ddonirang_lang::DeclKind::Butbak) {
            return Err(format!("채비에서 '=' 항목은 초기값이 필요합니다: {}", item.name).into());
        } else {
            Some(Value::None)
        };
        Ok(Some((DeclItemPlan { item, is_top_level_decl, body_local, resource_exists }, value)))
    }

    // Compare against the source value before a parameter can replace it.
    // An inferred number may change carrier, but a scalar must not erase a
    // unit or cross between text, truth values and numbers.
    fn check_inferred_parameter(
        &self, name: &str, initial: &Value, supplied: &Value,
    ) -> Result<(), EvalError> {
        let scalar = |v: &Value| matches!(v, Value::Fixed64(_) | Value::Integer(_)
            | Value::Rational(_) | Value::ExactNumber(_))
            || matches!(v, Value::Binary64(n) if n.canonical_unit().is_none());
        if scalar(initial) && scalar(supplied) {
            return Ok(());
        }
        let expected = root_binding_type_key(initial);
        let actual = root_binding_type_key(supplied);
        if expected != actual {
            return Err(type_mismatch_error(name, &expected, &actual));
        }
        Ok(())
    }

    fn finish_decl_item(
        &mut self, locals: &mut ValueBindings, plan: DeclItemPlan<'_>, value: Value,
    ) -> Result<(), EvalError> {
        let DeclItemPlan { item, is_top_level_decl, body_local, resource_exists } = plan;
        if is_top_level_decl && !resource_exists && matches!(item.type_ref, TypeRef::Infer) {
            if let Some(supplied) = self.param_overrides.and_then(|params| params.get(&item.name)) {
                self.check_inferred_parameter(&item.name, &value, supplied)?;
            }
        }
        let value = if is_top_level_decl && !resource_exists {
            self.param_overrides
                .and_then(|overrides| overrides.get(&item.name))
                .cloned()
                .unwrap_or(value)
        } else {
            value
        };
        if item.value.is_some() {
            if let Err(detail) = self.check_value_type(&value, &item.type_ref) {
                return Err(EvalError::TypeMismatch {
                    pin: item.name.clone(),
                    expected: detail.expected,
                    actual: detail.actual,
                    original_span: item.value.as_ref().and_then(|expr| self.original_expression_span(expr.span))
                        .or_else(|| self.program.legacy_span_in_original(item.span)),
                });
            }
        }
        let value = super::numeric_values::bind_declared_exact_number(value, &item.type_ref)?;
        let value = if !is_top_level_decl && item.value.is_some() && resource_exists {
            self.get_resource(&item.name).unwrap_or(value)
        } else {
            value
        };
        let binding_type = if matches!(item.type_ref, TypeRef::Infer) {
            if self.program.numeric_constraint_plan.as_ref()
                .is_some_and(|plan| plan.inferred_exact_storage.contains(&item.id)) {
                TypeRef::Named("정확수".into())
            } else {
                item.value.as_ref().map(|expr| self.inferred_expression_binding_type(locals, expr, &value))
                    .unwrap_or_else(|| inferred_binding_type(&value))
            }
        } else { item.type_ref.clone() };
        let producer = if body_local && !resource_exists && super::evaluation_context::broad_storage_binding(self.program, &binding_type) {
            item.value.as_ref().and_then(|expr| self.evaluated_storage_producer(locals, expr))
        } else { None };
        self.declare_binding_type(&item.name, &binding_type);
        self.set_local_storage_producer(&item.name, producer);
        if is_top_level_decl {
            Rc::make_mut(&mut self.binding_type_scopes[0]).insert(item.name.clone(), (binding_type, false));
        }
        let initialize_resource = !body_local && item.value.is_some() && !resource_exists
            && !matches!(value, Value::None);
        // A persistent setup binding in a scoped v25 body is read
        // through its world slot, including after a reaction commits.
        let reads_world_slot = is_top_level_decl && !self.local_body_scopes.is_empty()
            && !matches!(value, Value::None);
        let local_value = (!reads_world_slot).then(|| value.clone());
        if initialize_resource {
            self.set_source_resource(&item.name, value, item.id)?;
        }
        if let Some(value) = local_value {
            if let Some(scope) = self.local_body_scopes.last_mut() {
                Rc::make_mut(scope).previous.insert(item.name.clone(), locals.get(&item.name).cloned());
            }
            locals.insert(item.name.clone(), value);
        }
        if matches!(item.kind, ddonirang_lang::DeclKind::Butbak) {
            self.declare_const(&item.name);
        }
        Ok(())
    }

    // Only the direct local update can borrow the old list. No read,
    // suspension or fallible check may follow publishing the new tail.
    fn try_local_append(
        &mut self, locals: &mut ValueBindings, stmt: &Stmt,
    ) -> Result<bool, EvalError> {
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        #[cfg(test)]
        if LOCAL_APPEND_COMMITS.with(|counter| counter.get().is_none()) {
            return Ok(false);
        }
        let Stmt::Mutate { id, target, value, deferred: false, keep_on_failure: None, .. } = stmt else {
            return Ok(false);
        };
        let ExprKind::Var(name) = &target.kind else { return Ok(false) };
        let ExprKind::Call { func, args } = &value.kind else { return Ok(false) };
        let [first, second] = args.as_slice() else { return Ok(false) };
        let origin = &self.program.program.origin;
        if func != builtin::추가 || self.is_const(name)
            || !matches!(&first.expr.kind, ExprKind::Var(read) if read == name)
            || !matches!(&second.expr.kind, ExprKind::Literal(Literal::Int(_) | Literal::ExactInteger { .. } | Literal::Fixed64(_)))
            || value.required_call || first.expr.required_call || second.expr.required_call
            || args.iter().any(|arg| arg.josa.is_some() || origin.authored_pin_label_span(arg.id).is_some())
            || self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25
            || self.aborted || self.guard_rejected || self.current_seed_name.is_none()
            || self.current_seed_name.as_deref() == Some(name.as_str()) || !self.current_call_binds(name)
            || self.resource_exists(name) || self.resource_exists(func) || locals.contains_key(func)
            || !locals.1.is_empty() || self.active_function_graph.is_some()
            || !self.result_place_frames.is_empty() || self.program.functions.contains_key(func)
            || self.program.ordinary_overloads.contains_key(func)
            || !origin.registered_call_candidates.is_empty()
            || origin.authored_call_candidates.contains_key(&value.id)
            || origin.vc17_named_calls.contains_key(&value.id)
            || !matches!(self.visible_binding_type(name), Some((TypeRef::Named(kind), _)) if kind == "차림")
        {
            return Ok(false);
        }
        let Some(slot) = locals.0.get_mut(name) else { return Ok(false) };
        let Some(Value::List(items)) = Arc::get_mut(slot) else { return Ok(false) };
        if items.is_empty() { return Ok(false); }
        if let Some(slice) = self.live_slice {
            // No nested walks, conversions or unbounded text charges in a slice.
            // Count call, name, literal and builtin dispatch, token bytes, and
            // reserve a visit for each of the relation, copy and argument walks.
            let Some(token) = second.expr.numeric_literal_source.as_ref() else { return Ok(false) };
            if !slice.ordinary || !items.iter().all(|item| matches!(item, Value::Fixed64(_)))
                || !token.raw().bytes().all(|byte| byte.is_ascii_digit())
                || token.raw().parse::<i32>().is_err()
            {
                return Ok(false);
            }
            let work = (items.len() as u64).saturating_mul(3)
                .saturating_add(token.raw().len() as u64)
                .saturating_add(4 * crate::work_cost::WORK_COST_BASE_DISPATCH);
            if slice.budget.remaining_work(&self.work_cost.borrow()) < work {
                return Ok(false);
            }
        }
        if slot.contains_source_read_ref() { return Ok(false); }
        if self.program.numeric_constraint_plan.as_ref().is_some_and(|plan| {
            plan.root_capture_writes.contains_key(id) || plan.source_calls.contains_key(&value.id) || plan.source_call_rejections.contains_key(&value.id)
                || plan.generic_calls.contains_key(&value.id) || plan.disjoint_builtin_calls.contains(&value.id)
                || plan.use_conversions.contains_key(&value.id)
                || args.iter().any(|arg| plan.use_conversions.contains_key(&arg.expr.id)
                    || plan.named_function_arguments.contains_key(&arg.expr.id))
        }) || !crate::work_cost::builtin_work_cost_rule(func).is_ok_and(|rule| {
            rule.is_some_and(|rule| !rule.bigint_rational_operand_and_result_bytes)
        }) {
            return Ok(false);
        }
        let Ok(order) = origin.argument_evaluation_order(value.id, args) else { return Ok(false) };
        if order != [0, 1] {
            return Ok(false);
        }
        let Ok(roles) = crate::numeric_constraint_plan::resolve_source_builtin_roles(
            &self.program.program, value.id, func, args, false,
        ) else { return Ok(false) };
        if roles.is_some_and(|owner| owner.canonical_order != [0, 1]) {
            return Ok(false);
        }
        // Charge the call and the name read in source order. The second
        // operand is a numeric literal, so it cannot observe or change the list.
        self.work_cost.borrow_mut().charge_dispatch()?;
        self.work_cost.borrow_mut().charge_dispatch()?;
        let added = self.eval_expr(locals, &second.expr)?;
        let list = locals.get(name).expect("checked local binding");
        self.check_local_append(list, &added)?;
        self.check_binding_type(name, list)?;
        let producer = self.evaluated_storage_producer(locals, value);
        let Some(Value::List(items)) = locals.0.get_mut(name).and_then(Arc::get_mut) else {
            return Err("E_LOCAL_APPEND_OWNERSHIP: 지역 차림 소유가 바뀌었습니다".to_owned().into());
        };
        items.push(added);
        self.set_local_storage_producer(name, producer);
        #[cfg(test)]
        LOCAL_APPEND_COMMITS.with(|counter| counter.set(counter.get().map(|n| n + 1)));
        Ok(true)
    }

    fn prepare_assignment<'stmt>(
        &mut self, locals: &ValueBindings, stmt: &'stmt Stmt, id: NodeId,
        target: &'stmt Expr, value: &'stmt Expr,
    ) -> Result<Option<PreparedAssignment<'stmt>>, EvalError> {
        if self.guard_rejected {
            return Ok(None);
        }
        let mut selection_indices = Vec::new();
        let mut field_write = false;
        let mut root = target;
        let target_name = loop {
            match &root.kind {
                ExprKind::Var(name) => break name,
                ExprKind::SelectionPlace { target, index } => {
                    selection_indices.push(IndexedSelectionExpr::Single(index.as_ref()));
                    root = target;
                }
                ExprKind::Call { func, args } if func == "차림.값" && args.len() == 2 => {
                    selection_indices.push(IndexedSelectionExpr::Single(&args[1].expr));
                    root = &args[0].expr;
                }
                ExprKind::FieldAccess { target: base, .. } => {
                    field_write = true;
                    root = base;
                }
                ExprKind::MultiAxisSelection(selection) => {
                    selection_indices.push(IndexedSelectionExpr::Axes(&selection.selectors));
                    root = &selection.target;
                }
                _ => return Err("값을 담을 이름을 먼저 적으세요. 차림의 한 칸을 바꾸려면 이름 뒤에 칸 번호를 적으세요".to_string().into()),
            }
        };
        if field_write {
            if self.sum_pattern_bindings.contains(target_name) {
                let program = &self.program.program;
                let statements = program.root_stmts.iter().chain(program.items.iter().flat_map(|item| {
                    let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
                    seed.body.iter().flat_map(|body| body.stmts.iter())
                }));
                let source = statements.filter_map(|line| {
                    let Stmt::ForEach { item, iterable, body, .. } = line else { return None };
                    if item != target_name || !body.stmts.iter().any(|line| line.id() == id) {
                        return None;
                    }
                    let ExprKind::Var(name) = &iterable.kind else { return None };
                    Some(name.as_str())
                }).next().unwrap_or("차림이름");
                let ExprKind::FieldAccess { field, .. } = &target.kind else {
                    return Err("되풀이에서 꺼낸 값 대신 원래 차림의 칸을 쓰세요.".to_owned().into());
                };
                return Err(format!("E_LOOP_ITEM_FIELD_WRITE: 되풀이에서 꺼낸 ‘{target_name}’은 복사한 값입니다. 원래 차림의 칸을 쓰세요. 예: {source}[번째].{field} <- 값.").into());
            }
            selection_indices.clear();
        }
        selection_indices.reverse();
        if matches!(stmt, Stmt::ResultFlow { .. })
            && (self.current_seed_name.as_deref() != Some(target_name.as_str())
                || !self.result_place_frames.last().is_some_and(|frame| frame.canonical_name == *target_name))
        {
            return Err("E_RESULT_FLOW_DESTINATION_PLACE_REQUIRED".to_string().into());
        }
        if self.is_const(target_name) {
            return Err(format!("붙박이는 재대입할 수 없습니다: {}", target_name).into());
        }
        let keep_on_failure = matches!(stmt, Stmt::Mutate { keep_on_failure: Some(_), .. });
        if keep_on_failure && !locals.contains_key(target_name) &&
            !self.resources.contains_key(target_name) && !self.committed_resource_exists(target_name)
        {
            return Err("E_CONDITIONAL_REBINDING_UNASSIGNED: 그대로둠에는 기존 값이 필요합니다".to_string().into());
        }
        // A simple-name assignment to a lexical binding publishes the
        // local only after the fallible checks. These RHS kinds cannot
        // write locals, so rollback needs metadata but no local copy.
        let local_only_destination = self.owns_pure_local_bindings()
            || self.current_call_binds(target_name);
        let keep_locals = !(!field_write && local_only_destination && selection_indices.is_empty()
            && expression_preserves_local_bindings(value));
        // An active synchronous promise boundary already records the first write.
        // Only the single-name, call-free statement may omit both name tables.
        let one_name = (!field_write && !self.resources.1.is_empty() && !locals.1.is_empty()
            && !keep_on_failure && selection_indices.is_empty() && statement_cannot_abort(stmt))
            .then_some(target_name.as_str());
        // Root declarations may have filled the mutable overlay after the
        // initial share. Move the stable bindings once before a scalar write
        // so subsequent rollback snapshots share them instead of cloning them.
        if one_name.is_none() && !local_only_destination && !field_write
            && !keep_on_failure && selection_indices.is_empty()
            && self.resources.1.is_empty() && self.resources.0.len() >= 32
            && statement_cannot_abort(stmt)
            && matches!(self.resources.get(target_name), Some(Value::Fixed64(_)))
        {
            self.resources.share_current();
        }
        let snapshot = Box::new(self.capture_frame_for_name(locals, keep_locals, one_name));
        let expected = (!keep_on_failure && selection_indices.is_empty()).then(|| {
            if field_write {
                return self.program.numeric_constraint_plan.as_ref()
                    .and_then(|plan| plan.expressions.get(&target.id))
                    .cloned().unwrap_or(TypeRef::Infer);
            }
            self.result_place_frames.last()
                .filter(|frame| frame.canonical_name == *target_name)
                .and_then(|frame| frame.result_type.clone())
                .or_else(|| self.visible_binding_type(target_name).map(|(kind, _)| kind.clone()))
                .unwrap_or(TypeRef::Infer)
        });
        Ok(Some(PreparedAssignment {
            id, target, value, target_name, selection_indices, selection_producer: None, keep_on_failure, expected, snapshot,
        }))
    }

    fn prepare_indexed_result_flow<'stmt>(
        &self, locals: &ValueBindings, statement: &'stmt Stmt, destination: &'stmt Expr,
        outer_snapshot: Option<Box<EvalFrameSnapshot>>,
    ) -> Result<Option<Box<IndexedResultFlow<'stmt>>>, EvalError> {
        if self.guard_rejected {
            return Ok(None);
        }
        let (target, index) = match &destination.kind {
            ExprKind::SelectionPlace {target,index} => (target.as_ref(),IndexedSelectionExpr::Single(index)),
            ExprKind::MultiAxisSelection(selection) if selection.writable => (selection.target.as_ref(),IndexedSelectionExpr::Axes(&selection.selectors)),
            _ => return Err("E_RESULT_FLOW_DESTINATION_PLACE_REQUIRED".to_string().into()),
        };
        let ExprKind::Var(root_name) = &target.kind else {
            return Err("E_RESULT_FLOW_ROOT_REQUIRED".to_string().into());
        };
        if self.is_const(root_name) {
            return Err(format!("붙박이는 재대입할 수 없습니다: {}", root_name).into());
        }
        Ok(Some(Box::new(IndexedResultFlow {
            statement, destination, target, root_name, snapshot: Box::new(self.capture_frame_snapshot(locals)),
            outer_snapshot, evaluation: Some(SelectionEvaluation::new(&index, self.program.program.source_epoch)), operands: None,
            collection_producer: None, replacement_producer: None,
        })))
    }

    fn advance_indexed_result_flow<'stmt>(
        &mut self, locals: &mut ValueBindings, flow: &mut IndexedResultFlow<'stmt>, input: Result<Value, EvalError>,
    ) -> Result<IndexedWriteStep<'stmt>, EvalError> {
        let evaluated = input?;
        let selectors = flow.evaluation.as_mut().expect("result flow has pending selectors");
        if flow.operands.is_some() {
            selectors.accept(evaluated)?;
        } else {
            let Stmt::ResultFlow { producer, .. } = flow.statement else { unreachable!("indexed result flow") };
            flow.replacement_producer = self.evaluated_storage_producer(locals, producer);
            let collection = self.eval_expr(locals, flow.target)?;
            flow.collection_producer = self.evaluated_storage_producer(locals, flow.target);
            flow.operands = Some((collection, evaluated));
        }
        if let Some(expr) = selectors.next() {
            return Ok(IndexedWriteStep::Evaluate(expr, None));
        }
        let index = flow.evaluation.take().expect("result flow selectors were evaluated").finish()?;
        let (collection, produced) = flow.operands.take().expect("producer and collection were evaluated");
        let producer = self.rebuilt_sequence_producer(flow.statement.id(), 0, &collection, &index,
            flow.collection_producer.take(), flow.replacement_producer.take());
        let updated = self.replace_indexed_selection(locals, collection, &index, produced, flow.destination)?;
        flow.replacement_producer = producer;
        Ok(IndexedWriteStep::Complete(updated))
    }

    fn finish_direct_indexed_result_flow(
        &mut self, locals: &mut ValueBindings, mut flow: IndexedResultFlow<'_>, produced: Result<Value, EvalError>,
    ) -> Result<FlowControl, EvalError> {
        let mut step = self.advance_indexed_result_flow(locals, &mut flow, produced);
        while let Ok(IndexedWriteStep::Evaluate(expr, _)) = step {
            let value = self.eval_expr(locals, expr);
            step = self.advance_indexed_result_flow(locals, &mut flow, value);
        }
        self.publish_indexed_result_flow(locals, flow.root_name, &flow.snapshot, indexed_write_result(step), flow.replacement_producer)
    }

    fn finish_deferred_result_flow(
        &mut self, locals: &mut ValueBindings, flow: IndexedResultFlow<'_>, step: Result<IndexedWriteStep<'_>, EvalError>,
    ) -> Result<(), EvalError> {
        self.publish_indexed_result_flow(locals, flow.root_name, &flow.snapshot, indexed_write_result(step), flow.replacement_producer)?;
        self.capture_written_root_value(locals, flow.statement);
        self.restore_aborted_statement(locals, flow.outer_snapshot)
    }

    fn publish_indexed_result_flow(
        &mut self, locals: &mut ValueBindings, root_name: &String,
        assignment_snapshot: &EvalFrameSnapshot, replacement: Result<Value, EvalError>,
        producer: Option<StorageProducer>,
    ) -> Result<FlowControl, EvalError> {
        let replacement = match replacement {
            Ok(value) => value,
            Err(err) => {
                self.restore_frame_snapshot(locals, assignment_snapshot);
                return Err(err);
            }
        };

        let pattern_local = self.sum_pattern_bindings.iter().any(|name|name==root_name);
        let pure_local = self.owns_pure_local_bindings() || pattern_local
            || self.current_call_binds(root_name);
        if let Err(error) = self.check_binding_type(root_name, &replacement) {
            self.restore_frame_snapshot(locals, assignment_snapshot);
            return Err(error);
        }
        if self.root_program_active && self.current_seed_name.is_none() && !pure_local {
            let actual = root_binding_type_key(&replacement);
            if let Some(expected) = self.root_binding_types.get(root_name).cloned() {
                if expected != actual && !self.exact_answer_may_alternate(&expected, &replacement) {
                    self.restore_frame_snapshot(locals, assignment_snapshot);
                    return Err(format!(
                        "E_ROOT_BINDING_TYPE_MISMATCH: '{}'의 결과흐름 값 형식이 다릅니다 (기대: {}, 실제: {})",
                        root_name, expected, actual
                    )
                    .into());
                }
            } else {
                self.root_binding_types.insert(root_name.clone(), actual);
            }
        }
        if self.visible_binding_type(root_name).is_some_and(|(kind, _)| super::evaluation_context::broad_storage_binding(self.program, kind))
            && (pure_local || (locals.contains_key(root_name) && !self.resource_exists(root_name))) {
            self.set_local_storage_producer(root_name, producer);
        } else {
            self.set_local_storage_producer(root_name, None);
        }
        if pure_local && locals.contains_key(root_name) {
            locals.insert(root_name.clone(), replacement);
        } else if locals.contains_key(root_name) {
            locals.insert(root_name.clone(), replacement.clone());
            if self.resource_exists(root_name) {
                if let Err(err) = self.set_resource(root_name, replacement) {
                    self.restore_frame_snapshot(locals, assignment_snapshot);
                    return Err(err);
                }
            }
        } else if self.resource_exists(root_name) {
            if let Err(err) = self.set_resource(root_name, replacement) {
                self.restore_frame_snapshot(locals, assignment_snapshot);
                return Err(err);
            }
        } else {
            self.restore_frame_snapshot(locals, assignment_snapshot);
            return Err(format!("E_RESULT_FLOW_ROOT_UNBOUND: {}", root_name).into());
        }
        Ok(FlowControl::Continue)
    }

    fn resume_indexed_write_in_body<'stmt>(
        &mut self, locals: &mut ValueBindings, mut write: Box<IndexedWrite<'stmt>>,
        input: Option<Result<Value, EvalError>>,
    ) -> Result<Option<(PendingBodyWork<'stmt>, BodyStep<'stmt>)>, EvalError> {
        match self.advance_indexed_write(locals, &mut write, input) {
            Ok(IndexedWriteStep::Evaluate(expr, expected)) => {
                Ok(Some((PendingBodyWork::IndexedWrite(write), BodyStep::Expression(expr, expected))))
            }
            done => {
                self.finish_indexed_write(locals, *write, done)?;
                Ok(None)
            }
        }
    }

    fn resume_indexed_write_in_value_body<'stmt>(
        &mut self, locals: &mut ValueBindings, mut write: Box<IndexedWrite<'stmt>>,
        input: Option<Result<Value, EvalError>>,
    ) -> Result<Option<ValueBodyStep<'stmt>>, EvalError> {
        match self.advance_indexed_write(locals, &mut write, input) {
            Ok(IndexedWriteStep::Evaluate(expr, expected)) => Ok(Some(ValueBodyStep::Evaluate(
                expr, expected, Box::new(ValueBodyPending::IndexedWrite(write)),
            ))),
            done => {
                self.finish_indexed_write(locals, *write, done)?;
                Ok(None)
            }
        }
    }

    fn finish_indexed_write(
        &mut self, locals: &mut ValueBindings, write: IndexedWrite<'_>,
        outcome: Result<IndexedWriteStep<'_>, EvalError>,
    ) -> Result<(), EvalError> {
        if let Ok(IndexedWriteStep::ResourceCell { position, replacement, stored }) = outcome {
            // All checks including the original builtin work charges have
            // succeeded. The patch owns its immutable stored list. Release
            // only the snapshots of this statement, never a surrounding one.
            let name = write.assignment.target_name;
            let statement = write.statement;
            drop(write.assignment.snapshot);
            drop(write.outer_snapshot);
            drop(write.shared_local);
            self.resources.record_change(name);
            let slot = self.resources.0.get_mut(name).expect("checked resource slot");
            let Value::List(items) = Arc::make_mut(slot) else { unreachable!("checked list") };
            items[position] = Value::Fixed64(replacement);
            if let Some(stored) = stored {
                self.patch_ops.push(ddonirang_core::platform::PatchOp::SetResourceValue {
                    tag: name.to_owned(), value: stored,
                });
            } else {
                self.patch_ops.stage_fixed_cell(name, position, replacement);
            }
            self.capture_written_root_value(locals, statement);
            return Ok(());
        }
        if let Ok(IndexedWriteStep::LocalCell { position, replacement }) = outcome {
            // All fallible work is finished. Release only this statement's
            // snapshots. A surrounding rollback or a saved alias still owns
            // its previous value and forces detachment on the first edit.
            let name = write.assignment.target_name;
            let statement = write.statement;
            let proof = write.assignment.selection_producer;
            drop(write.assignment.snapshot);
            drop(write.outer_snapshot);
            drop(write.shared_local);
            self.set_local_storage_producer(name, proof);
            locals.record_change(name);
            let slot = locals.0.get_mut(name).expect("checked local slot");
            let Value::List(items) = Arc::make_mut(slot) else { unreachable!("checked local list") };
            items[position] = replacement;
            #[cfg(test)]
            LOCAL_CELL_COMMITS.with(|counter| counter.set(counter.get().map(|count| count + 1)));
            self.capture_written_root_value(locals, statement);
            return Ok(());
        }
        self.finish_assignment(locals, write.assignment, indexed_write_result(outcome))?;
        self.capture_written_root_value(locals, write.statement);
        self.restore_aborted_statement(locals, write.outer_snapshot)
    }

    // A world list keeps a separate immutable patch. Only the live root
    // may be reused, and only when no other owner holds its previous value.
    fn shared_local_list(&self, locals: &ValueBindings, write: &IndexedWrite<'_>) -> Option<Arc<Value>> {
        #[cfg(test)]
        if LOCAL_CELL_COMMITS.with(|counter| counter.get().is_none()) { return None; }
        let assignment = &write.assignment;
        let name = assignment.target_name;
        if self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25
            || !matches!(write.statement, Stmt::Mutate { deferred: false, .. })
            || assignment.keep_on_failure || assignment.selection_indices.len() != 1
            || self.aborted || self.guard_rejected
            || self.current_seed_name.as_deref() == Some(name.as_str())
            || !self.program.program.origin.registered_call_candidates.is_empty()
            || self.program.numeric_constraint_plan.as_ref().is_some_and(|plan|
                plan.use_conversions.contains_key(&assignment.target.id))
            || !matches!(self.visible_binding_type(name), Some((TypeRef::Named(kind), _)) if kind == "차림")
        {
            return None;
        }
        if self.resource_exists(name) {
            let value = self.resources.0.get(name)?;
            if !self.can_reuse_fixed_resource(locals, write, value) {
                return None;
            }
            return Some(Arc::clone(value));
        }
        if self.root_program_active && self.current_seed_name.is_none() {
            return None;
        }
        let value = locals.0.get(name)?;
        matches!(value.as_ref(), Value::List(_)).then(|| Arc::clone(value))
    }

    // The narrow equivalent of an ordinary, untyped fixed-number list
    // write. A name with a second owner, a conversion, or any other lane
    // needs the complete assignment and storage path.
    fn can_reuse_fixed_resource(
        &self, locals: &ValueBindings, write: &IndexedWrite<'_>, value: &Arc<Value>,
    ) -> bool {
        let assignment = &write.assignment;
        let name = assignment.target_name;
        if self.aborted || self.guard_rejected || locals.contains_key(name)
            || self.current_seed_name.as_deref() == Some(name.as_str())
            || self.owns_pure_local_bindings() || self.current_call_binds(name)
            || self.sum_pattern_bindings.iter().any(|item| item == name)
            || self.result_place_frames.iter().any(|frame| frame.canonical_name == *name)
            || self.is_const(name)
            || self.program.derived_plan.contains(name)
            || self.tuple_type_plan.equation_write(assignment.id, name)
            || self.tuple_type_plan.for_write(assignment.id, name).is_some()
            || super::numeric_analysis::parse_resource_unit_tag(name).is_some()
            || self.world.get_resource_fixed64(name).is_some()
            || self.world.get_resource_handle(name).is_some()
            || self.patch_ops.stored_in_other_lane(name, 2)
            || self.program.numeric_constraint_plan.as_ref().is_some_and(|plan|
                plan.inferred_exact_storage.contains(&assignment.id)
                || plan.use_conversions.contains_key(&assignment.target.id))
            || !matches!(self.visible_binding_type(name), Some((TypeRef::Named(kind), _)) if kind == "차림")
        {
            return false;
        }
        if self.root_program_active && self.current_seed_name.is_none()
            && !self.root_binding_types.get(name).is_some_and(|kind| kind == &root_binding_type_key(value))
        {
            return false;
        }
        matches!(value.as_ref(), Value::List(items) if items.iter().all(|item| matches!(item, Value::Fixed64(_))))
    }

    fn advance_indexed_write<'stmt>(
        &mut self, locals: &mut ValueBindings, write: &mut IndexedWrite<'stmt>,
        mut input: Option<Result<Value, EvalError>>,
    ) -> Result<IndexedWriteStep<'stmt>, EvalError> {
        let target = write.assignment.target;
        loop {
            match write.phase.take().expect("an indexed write is resumed only while pending") {
                IndexedWritePhase::ReadRoot => {
                    let root = Expr::new(target.id, target.span, ExprKind::Var(write.assignment.target_name.clone()));
                    if let Some(shared) = self.shared_local_list(locals, write) {
                        // The ordinary variable read has one dispatch and no conversion.
                        self.work_cost.borrow_mut().charge_dispatch()?;
                        self.completed_storage_producer = None;
                        write.shared_local = Some(shared);
                    } else {
                        write.collection = self.eval_expr(locals, &root)?;
                    }
                    write.collection_producer = locals.contains_key(write.assignment.target_name)
                        .then(|| self.local_storage_producer(write.assignment.target_name).cloned()).flatten();
                    write.phase = Some(IndexedWritePhase::Selector(SelectionEvaluation::new(
                        &write.assignment.selection_indices[0], self.program.program.source_epoch,
                    )));
                }
                IndexedWritePhase::Selector(mut evaluation) => {
                    if let Some(result) = input.take() {
                        evaluation.accept(result?)?;
                    }
                    if let Some(expr) = evaluation.next() {
                        write.phase = Some(IndexedWritePhase::Selector(evaluation));
                        return Ok(IndexedWriteStep::Evaluate(expr, None));
                    }
                    let index = evaluation.finish()?;
                    write.next_index += 1;
                    if let Some(next) = write.assignment.selection_indices.get(write.next_index) {
                        let child_producer = self.selected_write_producer(write.assignment.id, write.next_index - 1, &write.collection, &index, write.collection_producer.as_ref());
                        let child = self.read_indexed_selection(locals, &write.collection, &index, target)?;
                        write.parents.push((std::mem::replace(&mut write.collection, child), index, write.collection_producer.take()));
                        write.collection_producer = child_producer;
                        write.phase = Some(IndexedWritePhase::Selector(SelectionEvaluation::new(next, self.program.program.source_epoch)));
                    } else {
                        let producer = write.assignment.value;
                        write.phase = Some(IndexedWritePhase::Replacement(index));
                        return Ok(IndexedWriteStep::Evaluate(producer, self.replacement_expected_type(target, producer)));
                    }
                }
                IndexedWritePhase::Replacement(index) => {
                    let replacement = input.take().expect("a replacement expression was requested")?;
                    let rhs = self.evaluated_storage_producer(locals, write.assignment.value);
                    if let Some(shared) = write.shared_local.take() {
                        let name = write.assignment.target_name;
                        let unchanged = locals.0.get(name).is_some_and(|current| Arc::ptr_eq(current, &shared));
                        if let EvaluatedIndexedSelection::Single { value: position, .. } = &index {
                            if let Value::Fixed64(number) = &replacement {
                                if self.resources.0.get(name).is_some_and(|current| Arc::ptr_eq(current, &shared))
                                    && self.can_reuse_fixed_resource(locals, write, &shared)
                                {
                                    let position = self.checked_local_list_write(&shared, position, &replacement)
                                        .map_err(|error| self.locate_charim_index(error, target, true))?;
                                    self.check_binding_type(name, &shared)?;
                                    if self.patch_ops.coalesce_logical_cells
                                        && !self.async_outbox.is_staging() && name != "output_log"
                                    {
                                        return Ok(IndexedWriteStep::ResourceCell {
                                            position, replacement: *number, stored: None,
                                        });
                                    }
                                    let Value::List(items) = shared.as_ref() else { unreachable!("checked list") };
                                    // The public patch and saved format still require one
                                    // complete, independent list. Build just that list.
                                    let mut stored = Vec::with_capacity(items.len());
                                    for (i, item) in items.iter().enumerate() {
                                        let Value::Fixed64(old) = item else { unreachable!("checked numbers") };
                                        stored.push(ResourceValue::Fixed64(if i == position { *number } else { *old }));
                                    }
                                    return Ok(IndexedWriteStep::ResourceCell {
                                        position, replacement: *number, stored: Some(ResourceValue::List(stored)),
                                    });
                                }
                            }
                            if unchanged && !self.aborted && !self.guard_rejected && !self.resource_exists(name)
                                && matches!(self.visible_binding_type(name), Some((TypeRef::Named(kind), _)) if kind == "차림")
                                && matches!(&replacement, Value::Fixed64(_) | Value::Integer(_))
                                && matches!(shared.as_ref(), Value::List(items) if items.iter().all(|item|
                                    matches!(item, Value::Fixed64(_) | Value::Integer(_))))
                            {
                                let proof = self.rebuilt_sequence_producer(write.assignment.id, 0,
                                    &shared, &index, write.collection_producer.take(), rhs);
                                let position = self.checked_local_list_write(&shared, position, &replacement)
                                    .map_err(|error| self.locate_charim_index(error, target, true))?;
                                self.check_binding_type(name, &shared)?;
                                write.assignment.selection_producer = proof;
                                return Ok(IndexedWriteStep::LocalCell { position, replacement });
                            }
                        }
                        // A selector or RHS may have written the name. Use the
                        // value observed before either operand, as before.
                        write.collection = Arc::unwrap_or_clone(shared);
                    }
                    let mut proof = self.rebuilt_sequence_producer(write.assignment.id, write.next_index - 1, &write.collection, &index, write.collection_producer.take(), rhs);
                    let mut updated = self.replace_indexed_selection(
                        locals, std::mem::replace(&mut write.collection, Value::None), &index, replacement, target,
                    )?;
                    for (depth, (parent, index, parent_proof)) in write.parents.drain(..).enumerate().rev() {
                        proof = self.rebuilt_sequence_producer(write.assignment.id, depth, &parent, &index, parent_proof, proof);
                        updated = self.replace_indexed_selection(locals, parent, &index, updated, target)?;
                    }
                    write.assignment.selection_producer = proof;
                    return Ok(IndexedWriteStep::Complete(updated));
                }
            }
        }
    }

    fn eval_assignment_rhs(
        &mut self, locals: &mut ValueBindings, assignment: &mut PreparedAssignment<'_>,
    ) -> Result<Value, EvalError> {
        let PreparedAssignment {
            id, target, value, target_name, selection_indices, selection_producer, keep_on_failure, expected, ..
        } = assignment;
        if !selection_indices.is_empty() {
            // Keep all selection evaluation inside the assignment result so every
            // error flows through the snapshot restore below.
            (|| {
                let root = Expr::new(target.id, target.span, ExprKind::Var((*target_name).clone()));
                let mut collection = self.eval_expr(locals, &root)?;
                let mut collection_proof = locals.contains_key(target_name)
                    .then(|| self.local_storage_producer(target_name).cloned()).flatten();
                let mut parents = Vec::new();
                let last = selection_indices.len() - 1;
                for (depth, index_expr) in selection_indices[..last].iter().enumerate() {
                    let index = self.eval_indexed_selection(locals, index_expr)?;
                    let child_proof = self.selected_write_producer(*id, depth, &collection, &index, collection_proof.as_ref());
                    let child = self.read_indexed_selection(locals, &collection, &index, target)?;
                    parents.push((collection, index, collection_proof));
                    collection = child;
                    collection_proof = child_proof;
                }
                let index = self.eval_indexed_selection(locals, &selection_indices[last])?;
                let replacement = self.eval_replacement_value(locals, target, value)?;
                let rhs = self.evaluated_storage_producer(locals, value);
                let mut proof = self.rebuilt_sequence_producer(*id, last, &collection, &index, collection_proof, rhs);
                let mut updated = self.replace_indexed_selection(locals, collection, &index, replacement, target)?;
                // Rebuild immutable parents; publish only the final root.
                for (depth, (parent, index, parent_proof)) in parents.into_iter().enumerate().rev() {
                    proof = self.rebuilt_sequence_producer(*id, depth, &parent, &index, parent_proof, proof);
                    updated = self.replace_indexed_selection(locals, parent, &index, updated, target)?;
                }
                *selection_producer = proof;
                Ok(updated)
            })()
        } else if *keep_on_failure {
            self.eval_expr(locals, value)
        } else {
            self.eval_expr_expected(locals, value, expected.as_ref().expect("unconditional assignment has an expected type"))
        }
    }

    fn replace_record_field(
        &mut self, locals: &mut ValueBindings, target: &Expr, name: &str, value: Value,
    ) -> Result<Value, EvalError> {
        let mut path = Vec::new();
        let mut current = target;
        while !matches!(current.kind, ExprKind::Var(_)) {
            path.push(current);
            current = match &current.kind {
                ExprKind::FieldAccess { target, .. } | ExprKind::SelectionPlace { target, .. } => target,
                ExprKind::MultiAxisSelection(selection) => &selection.target,
                ExprKind::Call { func, args } if func == "차림.값" && args.len() == 2 => &args[0].expr,
                _ => return Err("E_PARSE_EXPECTED_TARGET: 이름부터 이어진 자리를 써 주세요".to_owned().into()),
            };
        }
        let mut record = if self.current_seed_name.as_deref() == Some(name) {
            self.result_place_frames.last().filter(|frame| frame.canonical_name == name)
                .and_then(|frame| frame.place.value()).cloned()
                .ok_or_else(|| EvalError::from("E_RESULTPLACE_UNASSIGNED: 답 자리에 묶음 전체를 먼저 담으세요".to_owned()))?
        } else {
            locals.get(name).cloned().or_else(|| self.get_resource(name))
                .ok_or_else(|| EvalError::from(format!("E_CHECK_UNKNOWN_NAME: {name}")))?
        };
        let mut parents = Vec::new();
        while let Some(place) = path.pop() {
            let index = match &place.kind {
                ExprKind::FieldAccess { field, field_span, .. } => {
                    if !path.is_empty() {
                        let child = self.read_write_field(locals, place, &record)?;
                        parents.push((record, place, None));
                        record = child;
                        continue;
                    }
                    parents.push((record, place, None));
                    break;
                }
                ExprKind::SelectionPlace { index, .. } => IndexedSelectionExpr::Single(index),
                ExprKind::MultiAxisSelection(selection) => IndexedSelectionExpr::Axes(&selection.selectors),
                ExprKind::Call { args, .. } => IndexedSelectionExpr::Single(&args[1].expr),
                _ => unreachable!(),
            };
            let index = self.eval_indexed_selection(locals, &index)?;
            if path.is_empty() {
                parents.push((record, place, Some(index)));
                break;
            }
            let child = self.read_indexed_selection(locals, &record, &index, place)?;
            parents.push((record, place, Some(index)));
            record = child;
        }
        let mut updated = value;
        for (parent, place, index) in parents.into_iter().rev() {
            updated = if let Some(index) = index {
                self.replace_indexed_selection(locals, parent, &index, updated, place)?
            } else {
                self.replace_field_value(locals, place, parent, updated)?
            };
        }
        Ok(updated)
    }

    fn read_write_field(&self, locals: &ValueBindings, target: &Expr, record: &Value) -> Result<Value, EvalError> {
        let ExprKind::FieldAccess { field, field_span, .. } = &target.kind else { unreachable!() };
        match record {
            Value::Record { fields, .. } | Value::Pack(fields) => fields.get(field).cloned(),
            Value::NominalValueV1(saved) => Some(self.nominal_field_change(locals, target, saved, None)?),
            _ => None,
        }.ok_or_else(|| EvalError::FieldAccess {
            code: "E_FIELD_MISSING", span: (field_span.start, field_span.end),
            message: format!("묶음에 `{field}` 칸이 없습니다"),
        })
    }

    fn nominal_field_change(&self, locals: &ValueBindings, target: &Expr,
        saved: &Arc<ddonirang_core::nominal::NominalSlotTableV1>, replacement: Option<Value>,
    ) -> Result<Value, EvalError> {
        let ExprKind::FieldAccess { field, field_span, .. } = &target.kind else { unreachable!() };
        let span = (field_span.start, field_span.end);
        let catalog = self.program.registered_nominal_catalog.as_ref()
            .ok_or("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 이름씨 등록 정보가 필요합니다".to_owned())?;
        let schema = catalog.schema(saved.name_type_identity()).filter(|s| s.category == 2)
            .ok_or("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 다른 원문의 이름씨입니다".to_owned())?;
        let slot = schema.slots.iter().find(|s| s.label == *field)
            .ok_or_else(|| EvalError::FieldAccess {
                code: "E_FIELD_MISSING", span, message: format!("이름씨에 `{field}` 칸이 없습니다"),
            })?;
        let stage = self.subject_stage.as_ref().map(|s| s.borrow());
        let refs = stage.as_ref().map(|s| s.reference_context()).transpose().map_err(EvalError::from)?;
        let mut fields = crate::unit_wire::read_registered_nominal_slots(
            saved, catalog, refs.as_ref(), &self.program.registered_atom_contracts,
        ).map_err(|_| EvalError::from("E_SCHEMA_VALUE_BINDING: 이름씨의 칸 결속이 다릅니다".to_owned()))?;
        let old = super::value_bridge::value_from_resource_value(fields.get(&slot.identity)
            .ok_or("E_FIELD_MISSING: 이름씨의 칸이 없습니다".to_owned())?);
        let Some(value) = replacement else { return Ok(old) };
        let kind = self.inferred_expression_binding_type(locals, target, &old);
        let value = super::numeric_values::bind_declared_exact_number(value, &kind)?;
        if !matches!(kind, TypeRef::Infer) {
            self.check_value_type(&value, &kind).map_err(|detail| type_mismatch_error(field, &detail.expected, &detail.actual))?;
        }
        let replacement = super::value_bridge::resource_value_from_typed_value(&value, &slot.kind)?;
        fields.insert(slot.identity, replacement);
        let slots = schema.slots.iter().map(|s| {
            let value = fields.remove(&s.identity).ok_or("E_FIELD_MISSING: 이름씨의 칸이 없습니다".to_owned())?;
            Ok((s.identity, s.kind.clone(), value))
        }).collect::<Result<Vec<_>, EvalError>>()?;
        let updated = ddonirang_core::nominal::NominalSlotTableV1::from_slots(
            *saved.name_type_identity(), &slots, 2_000_000, 1_000_000,
        ).map_err(|_| EvalError::from("E_SCHEMA_VALUE_LIMIT: 이름씨의 칸 결속이 다릅니다".to_owned()))?;
        let updated = Arc::new(updated);
        crate::unit_wire::read_registered_nominal_slots(
            &updated, catalog, refs.as_ref(), &self.program.registered_atom_contracts,
        ).map_err(|_| EvalError::from("E_SCHEMA_VALUE_BINDING: 새 값이 이름씨의 약속에 맞지 않습니다".to_owned()))?;
        Ok(Value::NominalValueV1(updated))
    }

    fn replace_field_value(&mut self, locals: &ValueBindings, target: &Expr, mut record: Value, value: Value)
        -> Result<Value, EvalError> {
        let ExprKind::FieldAccess { field, field_span, .. } = &target.kind else { unreachable!() };
        let span = (field_span.start, field_span.end);
        if let Value::NominalValueV1(saved) = &record {
            return self.nominal_field_change(locals, target, saved, Some(value));
        }
        let numeric = super::numeric_values::numeric_pack_kind(&record).is_some();
        let (fields, schema) = match &mut record {
            Value::Record { fields, field_types } => (fields, field_types.get(field)),
            Value::Pack(fields) if !numeric => (fields, None),
            _ => return Err(EvalError::FieldAccess {
                code: "E_FIELD_TARGET_TYPE", span,
                message: "묶음의 칸만 바꿀 수 있습니다".into(),
            }),
        };
        let old = fields.get_mut(field).ok_or_else(|| EvalError::FieldAccess {
            code: "E_FIELD_MISSING", span,
            message: format!("묶음에 `{field}` 칸이 없습니다"),
        })?;
        let kind = self.inferred_expression_binding_type(locals, target, old);
        let value = super::numeric_values::bind_declared_exact_number(value, &kind)?;
        if !matches!(kind, TypeRef::Infer) {
            self.check_value_type(&value, &kind).map_err(|detail| type_mismatch_error(field, &detail.expected, &detail.actual))?;
        }
        if let Some(schema) = schema {
            super::value_bridge::resource_value_from_typed_value(&value, schema)?;
        } else if root_binding_type_key(old) != root_binding_type_key(&value) {
            return Err(format!("E_TYPE_MISMATCH: {field} 칸의 씨가 다릅니다").into());
        }
        *old = value;
        Ok(record)
    }

    fn finish_assignment(
        &mut self, locals: &mut ValueBindings, assignment: PreparedAssignment<'_>,
        evaluated_value: Result<Value, EvalError>,
    ) -> Result<FlowControl, EvalError> {
        let PreparedAssignment {
            id, target, value, target_name, selection_indices, selection_producer, keep_on_failure, snapshot: assignment_snapshot, ..
        } = assignment;
        let has_selection = !selection_indices.is_empty();
        if self.aborted {
            if keep_on_failure && self.short_promise_abort.is_some() {
                self.restore_frame_snapshot(locals, &assignment_snapshot);
                self.short_promise_abort = None;
                self.aborted = false;
            }
            return Ok(FlowControl::Continue);
        }
        let mut val = match evaluated_value {
            Ok(val) => val,
            Err(err) => {
                self.restore_frame_snapshot(locals, &assignment_snapshot);
                return Err(err.with_type_span(self.original_expression_span(value.span)));
            }
        };
        if keep_on_failure {
            let expected_owner = self.program.numeric_constraint_plan.as_deref()
                .and_then(|plan| plan.expressions.get(&value.id))
                .and_then(|kind| ddonirang_lang::sum_owner::resolve_applied_sum_owner(kind, value.span).ok());
            val = match (&mut val, expected_owner) {
                (Value::SumBranch { owner, branch, payload }, Some(expected)) if *owner == expected.key => {
                    match branch.as_str() {
                        "안됨" if payload.len() == 1 && payload.contains_key(ddonirang_lang::sum_owner::RESULT_FAILURE_PIN) => return Ok(FlowControl::Continue),
                        "잘됨" if payload.len() == 1 => Arc::make_mut(payload).remove("값").ok_or(()),
                        _ => Err(()),
                    }
                }
                _ => Err(()),
            }.map_err(|()| {
                self.restore_frame_snapshot(locals, &assignment_snapshot);
                EvalError::from("E_CONDITIONAL_REBINDING_RESULT: 해보고에는 같은 맺음 소유자의 값이 필요합니다".to_string())
            })?;
        }
        let field_write = !has_selection && !matches!(&target.kind, ExprKind::Var(_));
        if field_write {
            val = self.replace_record_field(locals, target, target_name, val).map_err(|error| {
                self.restore_frame_snapshot(locals, &assignment_snapshot);
                error.with_type_span(self.original_expression_span(value.span))
            })?;
        }
        let own_binding = self.current_seed_name.as_deref() != Some(target_name.as_str())
            && locals.contains_key(target_name);
        if !has_selection && !own_binding
            && self
                .result_place_frames
                .iter()
                .any(|frame| frame.canonical_name == *target_name)
        {
            if self.current_seed_name.as_deref() != Some(target_name.as_str()) {
                self.restore_frame_snapshot(locals, &assignment_snapshot);
                return Err(
                    "E_RESULTPLACE_CAPTURE_FORBIDDEN: 바깥 호출의 결과 자리를 쓸 수 없습니다"
                        .to_string()
                        .into(),
                );
            }
            let producer = if field_write {
                // The old proof and the scalar RHS are neither a proof of the new record.
                None
            } else {
                self.result_storage_producer(locals, id, value, keep_on_failure)
            };
            if let Err(error) = self.assign_current_result_place(val, producer) {
                self.restore_frame_snapshot(locals, &assignment_snapshot);
                return Err(error.with_type_span(self.original_expression_span(value.span)));
            }
            return Ok(FlowControl::Continue);
        }
        if !has_selection
            && self.current_seed_name.as_deref() == Some(target_name.as_str())
        {
            self.restore_frame_snapshot(locals, &assignment_snapshot);
            return Err(
                "E_RESULTPLACE_ABSENT: 결과씨 없는 호출에는 결과 자리가 없습니다. 답을 돌려주는 셈씨라면 이름 뒤에 답의 씨를 적으세요. 예: `(ㄱ:바른수) 둘배:바른수:셈씨`"
                    .to_string()
                    .into(),
            );
        }
        // Pure named callables own their ordinary bindings. A local
        // pin/temp with the same spelling as a world resource must not
        // acquire a world write merely because that resource exists.
        let pattern_local = self.sum_pattern_bindings.iter().any(|name|name==target_name);
        let mut pure_local = self.owns_pure_local_bindings() || pattern_local
            || self.current_call_binds(target_name);
        if !pure_local && !has_selection && !keep_on_failure {
            if let Some(owner) = self.begins_branch_name(locals, target_name, id) {
                let kind = self.inferred_expression_binding_type(locals, value, &val);
                // The name and its type outlive the branches it passes through.
                let types = match owner {
                    BranchNameOwner::Body(owner) => {
                        let scope = Rc::make_mut(&mut self.local_body_scopes[owner]);
                        scope.previous.insert(target_name.clone(), None);
                        pure_local = true;
                        scope.scope_index
                    }
                    // Later branches and loops must find it like a plain root write.
                    BranchNameOwner::Root => self.local_body_scopes[0].scope_index - 1,
                };
                Rc::make_mut(&mut self.binding_type_scopes[types])
                    .insert(target_name.clone(), (kind, false));
            }
        }
        // A whole write in a pure callable begins its own binding. The type of
        // an outer name with the same spelling does not constrain it.
        let begins_own = !field_write && !has_selection && self.owns_pure_local_bindings()
            && self.current_seed_name.as_deref() != Some(target_name.as_str())
            && !self.current_call_types(target_name);
        if pure_local && (begins_own || self.visible_binding_type(target_name).is_none()) {
            self.declare_binding_type(target_name, &self.inferred_expression_binding_type(locals, value, &val));
        }
        if let Some(old @ Value::Tuple(_))=locals.get(target_name) {
            if !tuple_position_type_equal(old,&val) {
                self.restore_frame_snapshot(locals,&assignment_snapshot);
                return Err("E_TUPLE_REPLACEMENT: 위치형 재결속의 위치씨가 다릅니다".to_string().into());
            }
        }
        if !has_selection {
            if let Some((kind, _)) = self.visible_binding_type(target_name) {
                val = match super::numeric_values::bind_declared_exact_number(val, kind) {
                    Ok(value) => value,
                    Err(error) => { self.restore_frame_snapshot(locals, &assignment_snapshot); return Err(error); }
                };
            }
        }
        if let Err(error) = self.check_binding_type(target_name, &val) {
            self.restore_frame_snapshot(locals, &assignment_snapshot);
            if self.root_program_active && self.current_seed_name.is_none() && !pure_local {
                if let Some(expected) = self.root_binding_types.get(target_name) {
                    return Err(format!(
                        "E_ROOT_BINDING_TYPE_MISMATCH: '{}'의 재결속 값 형식이 다릅니다 (기대: {}, 실제: {})",
                        target_name, expected, root_binding_type_key(&val)
                    ).into());
                }
            }
            return Err(error);
        }
        if self.root_program_active && self.current_seed_name.is_none() && !pure_local {
            let actual = root_binding_type_key(&val);
            if let Some(expected) = self.root_binding_types.get(target_name).cloned() {
                if expected != actual && !self.exact_answer_may_alternate(&expected, &val) {
                    self.restore_frame_snapshot(locals, &assignment_snapshot);
                    return Err(format!(
                        "E_ROOT_BINDING_TYPE_MISMATCH: '{}'의 재결속 값 형식이 다릅니다 (기대: {}, 실제: {})",
                        target_name, expected, actual
                    )
                    .into());
                }
            } else {
                self.root_binding_types.insert(target_name.clone(), actual);
            }
        }
        // Preserve the RHS identity across broad whole-value replacement.
        // A selection publishes the rebuilt proof only after the value and
        // all parent replacements have succeeded.
        if self.visible_binding_type(target_name).is_none()
        {
            self.declare_binding_type(target_name, &self.inferred_expression_binding_type(locals, value, &val));
        }
        if (pure_local || (locals.contains_key(target_name) && !self.resource_exists(target_name)))
            && self.visible_binding_type(target_name).is_some_and(|(kind, _)| super::evaluation_context::broad_storage_binding(self.program, kind)) {
            let producer = if field_write { None } else if has_selection { selection_producer } else if keep_on_failure {
                self.success_storage_producer(locals, value)
            } else {
                self.evaluated_storage_producer(locals, value)
            };
            self.set_local_storage_producer(target_name, producer);
        }
        if pure_local {
            locals.insert(target_name.clone(), val);
        } else if locals.contains_key(target_name) {
            if !self.resource_exists(target_name) {
                locals.insert(target_name.clone(), val);
            } else if has_selection && matches!(&val, Value::List(_)) {
                // A list is stored unchanged. The world patch keeps its own
                // recorded value; the two live tables can share one root.
                if let Err(err) = self.set_source_resource(target_name, val, id) {
                    self.restore_frame_snapshot(locals, &assignment_snapshot);
                    return Err(err);
                }
                let stored = self.resources.lookup(target_name).expect("stored list");
                locals.record_change(target_name);
                locals.0.insert(target_name.clone(), Arc::clone(stored));
            } else {
                locals.insert(target_name.clone(), val.clone());
                if let Err(err) = self.set_source_resource(target_name, val, id) {
                    self.restore_frame_snapshot(locals, &assignment_snapshot);
                    return Err(err);
                }
            }
        } else if matches!(val,Value::SumBranch {..}) {
            // Existing VC08 contract: branch values are lexical only;
            // do not create a resource carrier or a JSON fallback.
            locals.insert(target_name.clone(),val);
        } else if self.current_seed_name.is_some() && !self.resource_exists(target_name)
            && self.names_root_definition(target_name) {
            self.restore_frame_snapshot(locals, &assignment_snapshot);
            return Err(format!(
                "E_ROOT_DEFINITION_WRITE: '{}'의 값은 맨 위에서 :=로 정했으므로 다른 씨 안에서 바꿀 수 없습니다. 함께 바꿀 값이면 채비에 적으세요",
                target_name
            ).into());
        } else {
            match self.set_source_resource(target_name, val, id) {
                Ok(()) => {}
                Err(err) => {
                    self.restore_frame_snapshot(locals, &assignment_snapshot);
                    return Err(err);
                }
            }
        }
        Ok(FlowControl::Continue)
    }

    /// Whether a plain write in a branch or loop of the root body creates a name
    /// of that body. Lifecycle bodies, `채비` and the host still own world values.
    /// The answer comes from the source alone: a world value of this spelling
    /// left by an earlier step or by a callee must not change it.
    /// A name that every branch of a top-level condition writes belongs to the
    /// root body and stays a world value.
    fn begins_branch_name(&self, locals: &ValueBindings, name: &str, write: NodeId) -> Option<BranchNameOwner> {
        if !self.root_program_active || self.current_seed_name.is_some()
            || self.local_body_scopes.is_empty() || locals.contains_key(name)
            || self.visible_binding_type(name).is_some()
            || self.program.top_level_decl_names.contains(name)
            || self.defaults.contains_key(name)
            || self.program.root_world_names().contains(name) {
            return None;
        }
        let levels = self.program.root_branch_names().owner_levels(write);
        Some(self.local_body_scopes.len().checked_sub(levels + 1)
            .map_or(BranchNameOwner::Root, BranchNameOwner::Body))
    }

    // A top-level `:=` outside `채비` belongs to the root body alone. Creating a
    // world value with that spelling from a callee would split the name in two.
    fn names_root_definition(&self, target: &str) -> bool {
        !self.program.top_level_decl_names.contains(target)
            && self.program.program.root_stmts.iter()
                .any(|statement| matches!(statement, Stmt::Definition { name, .. } if name == target))
    }

    fn expected_return_type(&self) -> TypeRef {
        self.result_place_frames.last().and_then(|frame| frame.result_type.clone())
            .unwrap_or(TypeRef::Infer)
    }

    fn prepare_definition<'stmt>(
        &mut self, locals: &ValueBindings, id: NodeId, name: &'stmt String,
        type_ref: &'stmt TypeRef, value: &'stmt Expr,
    ) -> Result<Option<DefinitionPlan<'stmt>>, EvalError> {
        if self.guard_rejected {
            return Ok(None);
        }
        if self.local_body_scopes.last().map(|scope|scope.previous.contains_key(name))
            .unwrap_or_else(||locals.contains_key(name)) {
            return Err(format!(
                "E_V25_DEFINITION_DUPLICATE: 이미 정의된 이름을 다시 정의할 수 없습니다: {}",
                name
            )
            .into());
        }
        // The V25 public frontdoor admits `:=` for first bindings in
        // a top-level `채비` block.  That surface reaches this AST
        // variant (rather than `DeclBlock`), but it has the same
        // persistent-state obligation: a later hook must see the
        // initialized resource on this and following madis.
        let is_top_level_decl = !self.owns_pure_local_bindings()
            && self.pending_top_level_decl_names.remove(name);
        let resource_exists = if is_top_level_decl {
            self.committed_resource_exists(name)
        } else {
            self.resource_exists(name)
        };
        // `이름 <- 값` in this same scope already created the world value.
        // A later `:=` would leave one name with a local and a world value.
        // A `채비` name shares that scope inside `매마디`, but there `:=` only
        // hides it for the body, as in any other callable.
        if !is_top_level_decl && resource_exists
            && !self.program.top_level_decl_names.contains(name)
            && self.binding_type_scopes.last().is_some_and(|scope| scope.contains_key(name)) {
            return Err(format!(
                "E_V25_DEFINITION_DUPLICATE: 이미 값을 넣은 이름을 다시 정의할 수 없습니다: {}", name
            ).into());
        }
        Ok(Some(DefinitionPlan { id, name, type_ref, value, is_top_level_decl, resource_exists }))
    }

    fn finish_definition(
        &mut self, locals: &mut ValueBindings, plan: DefinitionPlan<'_>, evaluated: Value,
    ) -> Result<FlowControl, EvalError> {
        let DefinitionPlan { id, name, type_ref, value, is_top_level_decl, resource_exists } = plan;
        if self.aborted {
            return Ok(FlowControl::Continue);
        }
        if let Err(detail) = self.check_value_type(&evaluated, type_ref) {
            return Err(type_mismatch_error(name, &detail.expected, &detail.actual)
                .with_type_span(self.original_expression_span(value.span)));
        }
        if is_top_level_decl && matches!(type_ref, TypeRef::Infer) {
            if let Some(supplied) = self.param_overrides.and_then(|params| params.get(name)) {
                self.check_inferred_parameter(name, &evaluated, supplied)?;
            }
        }
        let evaluated = if is_top_level_decl && !resource_exists {
            self.param_overrides
                .and_then(|overrides| overrides.get(name))
                .cloned()
                .unwrap_or(evaluated)
        } else if is_top_level_decl && resource_exists {
            self.get_resource(name).unwrap_or(evaluated)
        } else {
            evaluated
        };
        if let Err(detail) = self.check_value_type(&evaluated, type_ref) {
            return Err(type_mismatch_error(name, &detail.expected, &detail.actual));
        }
        let binding_type = if matches!(type_ref, TypeRef::Infer) {
            if self.program.numeric_constraint_plan.as_ref()
                .is_some_and(|plan| plan.inferred_exact_storage.contains(&id)) {
                TypeRef::Named("정확수".into())
            } else {
                self.inferred_expression_binding_type(locals, value, &evaluated)
            }
        } else { type_ref.clone() };
        let producer = (!is_top_level_decl && super::evaluation_context::broad_storage_binding(self.program, &binding_type))
            .then(|| self.evaluated_storage_producer(locals, value)).flatten();
        self.declare_binding_type(name, &binding_type);
        self.set_local_storage_producer(name, producer);
        if is_top_level_decl {
            Rc::make_mut(&mut self.binding_type_scopes[0]).insert(name.clone(), (binding_type, false));
        }
        if let Some(scope)=self.local_body_scopes.last_mut() {
            Rc::make_mut(scope).previous.insert(name.clone(),locals.get(name).cloned());
        }
        locals.insert(name.clone(), evaluated);
        if is_top_level_decl && !resource_exists {
            let initial = locals.get(name).cloned().unwrap_or(Value::None);
            if !matches!(initial, Value::None) {
                self.set_source_resource(name, initial, id)?;
            }
        }
        Ok(FlowControl::Continue)
    }

    fn bind_probe_source_type(&mut self, action: &Expr) {
        if let Some(kind) = self.program.numeric_constraint_plan.as_ref().and_then(|plan| plan.expressions.get(&action.id)).cloned() {
            self.declare_binding_type("그것", &kind);
        }
    }

    /// RD-401 uses the same typed result owner as conditional rebinding.
    /// None skips a successful result; a failure creates only its lexical cause scope.
    fn prepare_recovery_branch(
        &mut self, locals: &mut ValueBindings, action: &Expr, mut value: Value, bind_cause: bool,
        snapshot: Option<&EvalFrameSnapshot>,
    ) -> Result<Option<Option<SumPatternScope>>, EvalError> {
        if self.aborted {
            if self.short_promise_abort.is_none() { return Ok(None); }
            let saved = snapshot.ok_or_else(|| EvalError::from("물림을 받으려면 호출 전 복원 지점이 필요합니다".to_owned()))?;
            self.restore_frame_snapshot(locals, saved);
            let reason = self.short_promise_abort.take().expect("unwinding a short promise");
            self.aborted = false;
            if !bind_cause { return Ok(Some(None)); }
            return Ok(Some(Some(self.bind_recovery_cause(locals, Self::trial_cause("물림", reason), TypeRef::Infer))));
        }
        if matches!(value, Value::None) && matches!(&action.kind, ExprKind::Call {func, ..}
            if self.program.functions.get(func).is_some_and(|seed| seed.seed_kind == SeedKind::Umjikssi && seed.result_type.is_none()))
        {
            return Ok(None);
        }
        use ddonirang_lang::sum_owner::{resolve_applied_sum_owner, resolve_result_type_arguments, RESULT_FAILURE_PIN};
        let invalid = || EvalError::from("E_SUM_MATCH_SUBJECT_TYPE: 안되면에는 맺음 씨의 값이나 움직씨 호출이 필요합니다".to_owned());
        let kind = self.program.numeric_constraint_plan.as_deref()
            .and_then(|plan| plan.expressions.get(&action.id)).ok_or_else(invalid)?;
        let TypeRef::Applied { name, args } = kind else { return Err(invalid()); };
        let (_, cause_type) = resolve_result_type_arguments(name, args).map_err(|_| invalid())?;
        let expected = resolve_applied_sum_owner(kind, action.span).map_err(EvalError::from)?;
        let Value::SumBranch { owner, branch, payload } = &mut value else { return Err(invalid()); };
        if *owner != expected.key || payload.len() != 1 { return Err(invalid()); }
        match branch.as_str() {
            "잘됨" if payload.contains_key("값") => Ok(None),
            "안됨" if payload.contains_key(RESULT_FAILURE_PIN) => {
                if !bind_cause { return Ok(Some(None)); }
                let cause_type = cause_type.cloned().unwrap_or_else(|| TypeRef::Named("글".into()));
                let cause = Arc::make_mut(payload).remove(RESULT_FAILURE_PIN).ok_or_else(invalid)?;
                let promised = matches!(&action.kind, ExprKind::Call { func, .. }
                    if self.program.functions.get(func).is_some_and(|seed|
                        self.program.program.origin.returns_promised_cause(seed, |name| self.program.functions.get(name))));
                let (cause, cause_type) = if promised {
                    (Self::trial_cause("안됨", cause), TypeRef::Infer)
                } else {
                    (cause, cause_type)
                };
                Ok(Some(Some(self.bind_recovery_cause(locals, cause, cause_type))))
            }
            _ => Err(invalid()),
        }
    }

    // Private trial only. The branch name is kept independently of its payload.
    fn trial_cause(branch: &str, cause: Value) -> Value {
        Value::SumBranch {
            owner: "까닭".into(),
            branch: branch.into(),
            payload: Arc::new([("까닭".into(), cause)].into_iter().collect()),
        }
    }

    fn bind_recovery_cause(&mut self, locals: &mut ValueBindings, cause: Value, kind: TypeRef) -> SumPatternScope {
        let name = "까닭".to_owned();
        let previous = locals.get(&name).cloned();
        let pattern_depth = self.sum_pattern_bindings.len();
        self.enter_const_scope();
        self.declare_binding_type(&name, &kind);
        self.sum_pattern_bindings.push(name.clone());
        locals.insert(name.clone(), cause);
        SumPatternScope { previous: vec![(name, previous)], pattern_depth }
    }

    fn prepare_sum_branch<'stmt>(
        &mut self, locals: &mut ValueBindings, mut subject: Value,
        arms: &'stmt [ddonirang_lang::ast::SumMatchArm], default_body: Option<&'stmt Body>,
    ) -> Result<(&'stmt Body, Option<SumPatternScope>), EvalError> {
        let Value::SumBranch {owner,branch,payload,..}=&mut subject else {
            return Err("E_SUM_MATCH_SUBJECT_TYPE: `에 따라`의 값은 고름씨 갈래여야 합니다".to_string().into());
        };
        if arms.first().map(|arm|arm.owner.as_str())!=Some(owner.as_str()) {
            return Err("E_SUM_MATCH_OWNER_MISMATCH: `에 따라`의 갈래 소유자가 값의 고름씨와 다릅니다".to_string().into());
        }
        if let Some(arm)=arms.iter().find(|arm|arm.owner==*owner&&arm.branch==*branch) {
            // Resolve every selection before entering the arm. A missing
            // pin must not publish a partial group of local bindings.
            // The subject is consumed here, so its fields can move into scope.
            let mut bindings=Vec::new();
            for binder in &arm.binder {
                let name=&binder.pin;
                let recovery = arm.owner == "까닭" && !self.sum_definitions.contains_key(&arm.owner);
                // The existing cause payload is stored under 까닭. Only the
                // recovery pattern exposes it to the arm as 이유.
                let schema_pin = if recovery && arm.is_recovery_pattern()
                    && self.program.source_j1_profile.is_some() && name == "理由" {
                    "이유"
                } else { name.as_str() };
                let key = if recovery && schema_pin == "이유" { "까닭" } else { schema_pin };
                let value=Arc::make_mut(payload).remove(key).ok_or_else(||EvalError::from(
                    "E_SUM_MATCH_PAYLOAD_MISSING: 값 갈래 payload가 없습니다".to_string()))?;
                let schema=if let Some(kind)=&arm.applied_owner {
                    ddonirang_lang::sum_owner::resolve_applied_sum_owner(kind,arm.span)
                        .map_err(EvalError::from)?.branches.into_iter().find(|declaration|declaration.name==arm.branch)
                        .map(|declaration|declaration.payload)
                } else if recovery {
                    ddonirang_lang::sum_owner::recovery_cause_branches().into_iter()
                        .find(|declaration| declaration.name == arm.branch)
                        .map(|declaration| declaration.payload)
                } else {
                    self.sum_definitions.get(&arm.owner)
                        .and_then(|branches|branches.iter().find(|declaration|declaration.name==arm.branch))
                        .map(|declaration|declaration.payload.clone())
                        .or_else(|| ddonirang_lang::sum_owner::resolve_named_builtin_sum_owner(&arm.owner)
                            .and_then(|owner| owner.branches.into_iter()
                                .find(|declaration| declaration.name == arm.branch))
                            .map(|declaration| declaration.payload))
                };
                let binder_type=schema.as_ref().and_then(|payload|payload.iter().find(|schema|schema.binder==schema_pin))
                    .map(|schema|schema.type_ref.clone())
                    .ok_or_else(||EvalError::from("E_SUM_MATCH_BINDER_UNKNOWN: 받는 이름을 해소할 수 없습니다".to_string()))?;
                bindings.push((name.clone(),value,binder_type,locals.get(name).cloned()));
            }
            let pattern_depth=self.sum_pattern_bindings.len();
            self.enter_const_scope();
            let mut previous = Vec::with_capacity(bindings.len());
            for (name, value, binder_type, prior) in bindings {
                self.declare_binding_type(&name, &binder_type);
                self.sum_pattern_bindings.push(name.clone());
                locals.insert(name.clone(), value);
                previous.push((name, prior));
            }
            Ok((&arm.body, Some(SumPatternScope { previous, pattern_depth })))
        } else if let Some(body) = default_body {
            Ok((body, None))
        } else {
            Err("E_SUM_MATCH_BRANCH_UNCOVERED: 선언된 갈래에 대응하는 문장이 없습니다".to_string().into())
        }
    }

    fn close_sum_pattern_scope(&mut self, locals: &mut ValueBindings, scope: Option<SumPatternScope>) {
        if let Some(scope) = scope {
            for (name, previous) in scope.previous {
                restore_local_binding(locals, &name, previous);
            }
            self.sum_pattern_bindings.truncate(scope.pattern_depth);
            self.exit_const_scope();
        }
    }

    fn check_display_effect(&self, span: ddonirang_lang::Span) -> Result<(), EvalError> {
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 && self.pure_seed_depth != 0 {
            return Err(EvalError::FieldAccess {
                code: "E_SEMSSI_OUTPUT_EFFECT",
                message: "셈씨 안에서는 보여주기를 직접 또는 다른 호출을 통해 실행할 수 없습니다. 계산한 값을 결과자리에 쓰고 호출한 곳에서 보여주세요".into(),
                span: (span.start, span.end),
            });
        }
        Ok(())
    }

    fn emit_expression_display(&mut self, expression: &Expr, value: Value) -> Result<(), EvalError> {
        // Also enforce the guard after a protected continuation has reopened.
        self.check_display_effect(expression.span)?;
        self.result_emissions.stage(
            self.tick_id,
            self.program.result_output_type_plan.as_deref().and_then(|plan| plan.kind(expression.id))
                .or_else(|| self.program.numeric_constraint_plan.as_deref()
                    .and_then(|plan| plan.position_types.get(&expression.id))),
            &self.program.nominal_type_ids(), &value,
            self.program.result_output_type_plan.as_deref().map(|plan| plan.source()),
            &self.program.registered_atom_contracts,
        );
        super::role_evidence::shown(expression, &value);
        self.append_output_log(value)?;
        Ok(())
    }

    fn eval_simultaneous(
        &mut self, locals: &mut ValueBindings, stmt: &Stmt,
    ) -> Result<FlowControl, EvalError> {
        let Stmt::ForEach { item, iterable, body, .. } = stmt else { unreachable!() };
        let before = self.capture_frame_snapshot(locals);
        let previous = locals.get(item).cloned();
        let result = (|| {
            let mut items = self.snapshot_foreach_items(locals, stmt, iterable)?;
            let mut owners = Vec::new();
            while let Some(value) = items.next() {
                self.work_cost.borrow_mut().charge_element_visits(1)?;
                owners.push(value);
            }
            if let [Stmt::Mutate { target, value, .. }] = body.stmts.as_slice() {
                if let ExprKind::FieldAccess { target: cell, .. } = &target.kind {
                    let (root, index) = simultaneous_cell(cell)?;
                    let ExprKind::Var(name) = &root.kind else {
                        return Err("한꺼번에에는 이름 붙은 차림을 쓰세요.".to_owned().into());
                    };
                    if self.is_const(name) || name == item {
                        return Err("한꺼번에에서 바꿀 차림의 이름을 확인하세요.".to_owned().into());
                    }
                    check_simultaneous_index(index, item)?;
                    check_simultaneous_value(value)?;
                    let Some(Value::List(cells)) = locals.get(name).or_else(|| self.resources.get(name)) else {
                        return Err("한꺼번에에는 차림의 칸을 쓰세요.".to_owned().into());
                    };
                    let mut staged = cells.clone();
                    let ExprKind::FieldAccess { field, .. } = &target.kind else { unreachable!() };
                    let mut positions = std::collections::BTreeMap::new();
                    let mut deltas = std::collections::BTreeMap::<usize, i128>::new();
                    for owner in owners {
                        self.charge_statement_dispatch(&body.stmts[0])?;
                        locals.insert(item.clone(), owner.clone());
                        let position = super::value_to_index(&self.eval_expr(locals, index)?)?;
                        let own = position == super::value_to_index(&owner)?;
                        if positions.insert(position, own).is_some_and(|prior| prior || own) {
                            return Err("같은 칸의 지정과 남의 증감은 두 줄로 나누세요.".to_owned().into());
                        }
                        let old = staged.get(position).cloned().ok_or_else(|| EvalError::from(
                            "한꺼번에에서 차림의 칸 번호가 범위를 벗어났습니다.".to_owned()))?;
                        if own {
                            let updated = self.eval_replacement_value(locals, target, value)?;
                            staged[position] = self.replace_field_value(locals, target, old, updated)?;
                            continue;
                        }
                        let ExprKind::Infix { left, op, right } = &value.kind else {
                            return Err("남의 칸에는 더하거나 빼기만 하세요.".to_owned().into());
                        };
                        let sign = match op.as_str() {
                            "+" => 1_i128,
                            "-" => -1_i128,
                            _ => return Err("남의 칸에는 더하거나 빼기만 하세요.".to_owned().into()),
                        };
                        let ExprKind::FieldAccess { target: left_cell, field: left_field, .. } = &left.kind else {
                            return Err("남의 칸은 같은 칸에서 더하거나 빼세요.".to_owned().into());
                        };
                        let (base, at) = simultaneous_cell(left_cell)?;
                        check_simultaneous_index(at, item)?;
                        if left_field != field || !matches!(&base.kind, ExprKind::Var(other) if other == name)
                            || super::value_to_index(&self.eval_expr(locals, at)?)? != position {
                            return Err("남의 칸은 같은 칸에서 더하거나 빼세요.".to_owned().into());
                        }
                        let Value::Fixed64(number) = self.eval_expr(locals, right)? else {
                            return Err("수 칸에는 수를 넣으세요.".to_owned().into());
                        };
                        *deltas.entry(position).or_default() += sign * i128::from(number.to_raw());
                    }
                    for (position, delta) in deltas {
                        let old = staged[position].clone();
                        let Value::Fixed64(slot) = self.read_write_field(locals, target, &old)? else {
                            return Err("한꺼번에는 차림 안의 수 칸만 바꿀 수 있습니다.".to_owned().into());
                        };
                        let total = i128::from(slot.to_raw()) + delta;
                        if total < 0 {
                            return Err("합쳐서 모자랄 때의 처리는 아직 정하지 않았습니다.".to_owned().into());
                        }
                        let raw = i64::try_from(total).map_err(|_| EvalError::from("한꺼번에 수의 범위를 넘었습니다.".to_owned()))?;
                        staged[position] = self.replace_field_value(locals, target, old, Value::Fixed64(Fixed64::from_raw_i64(raw)))?;
                    }
                    if locals.contains_key(name) {
                        locals.insert(name.clone(), Value::List(staged));
                    } else {
                        self.set_resource(name, Value::List(staged))?;
                    }
                    return Ok(FlowControl::Continue);
                }
            }
            let mut table = None;
            let mut plans = Vec::new();
            // Resolve each destination and its writer before evaluating any right-hand side.
            for line in &body.stmts {
                let Stmt::Mutate { target, value, .. } = line else {
                    return Err(EvalError::from("한꺼번에 안의 갈래와 여러 차례는 아직 정하지 않았습니다.".to_owned()));
                };
                let (root, index) = simultaneous_cell(target)?;
                let ExprKind::Var(name) = &root.kind else {
                    return Err(EvalError::from("한꺼번에는 이름 붙은 차림 한 개만 씁니다.".to_owned()));
                };
                if table.is_some_and(|prior| prior != name) {
                    return Err(EvalError::from("한꺼번에에서 다른 표의 칸을 맡는 법은 아직 정하지 않았습니다.".to_owned()));
                }
                table = Some(name);
                check_simultaneous_value(value)?;
                check_simultaneous_index(index, item)?;
                let mut writes = Vec::with_capacity(owners.len());
                let mut changed = std::collections::BTreeMap::new();
                for owner in &owners {
                    self.charge_statement_dispatch(line)?;
                    locals.insert(item.clone(), owner.clone());
                    let position = super::value_to_index(&self.eval_expr(locals, index)?)?;
                    let own = position == super::value_to_index(owner)?;
                    if changed.insert(position, own).is_some_and(|prior| prior != own) {
                        return Err(EvalError::from("같은 칸의 지정과 남의 증감은 두 줄로 나누세요.".to_owned()));
                    }
                    writes.push((position, own));
                }
                let mut changes = Vec::with_capacity(writes.len());
                for (owner, (position, own)) in owners.iter().zip(writes) {
                    if own {
                        changes.push((position, value, None));
                        continue;
                    }
                    let ExprKind::Infix { left, op, right } = &value.kind else {
                        return Err(EvalError::from("남의 칸에는 더하거나 빼기만 하세요.".to_owned()));
                    };
                    let sign = match op.as_str() {
                        "+" => 1_i128,
                        "-" => -1_i128,
                        _ => return Err(EvalError::from("남의 칸에는 더하거나 빼기만 하세요.".to_owned())),
                    };
                    let (base, at) = simultaneous_cell(left)?;
                    check_simultaneous_index(at, item)?;
                    locals.insert(item.clone(), owner.clone());
                    if !matches!(&base.kind, ExprKind::Var(other) if other == name)
                        || super::value_to_index(&self.eval_expr(locals, at)?)? != position
                    {
                        return Err(EvalError::from("남의 칸은 같은 칸에서 더하거나 빼세요.".to_owned()));
                    }
                    changes.push((position, right.as_ref(), Some(sign)));
                }
                plans.push((name, changes));
            }
            for (name, changes) in plans {
                let source = locals.get(name).or_else(|| self.resources.get(name));
                let Some(Value::List(cells)) = source else {
                    return Err(EvalError::from("한꺼번에는 차림의 칸을 바꿉니다.".to_owned()));
                };
                let mut staged = cells.clone();
                let mut deltas = std::collections::BTreeMap::<usize, i128>::new();
                for (owner, (position, expr, sign)) in owners.iter().zip(changes) {
                    locals.insert(item.clone(), owner.clone());
                    let Some(Value::Fixed64(slot)) = staged.get_mut(position) else {
                        return Err(EvalError::from("한꺼번에는 차림 안의 수 칸만 바꿀 수 있습니다.".to_owned()));
                    };
                    let Value::Fixed64(number) = self.eval_expr(locals, expr)? else {
                        return Err(EvalError::from("수 칸에는 수를 넣으세요.".to_owned()));
                    };
                    if let Some(sign) = sign {
                        *deltas.entry(position).or_default() += sign * i128::from(number.to_raw());
                    } else {
                        *slot = number;
                    }
                }
                for (position, delta) in deltas {
                    let Value::Fixed64(slot) = &mut staged[position] else { unreachable!() };
                    let total = i128::from(slot.to_raw()) + delta;
                    if total < 0 {
                        return Err(EvalError::from("합쳐서 모자랄 때의 처리는 아직 정하지 않았습니다.".to_owned()));
                    }
                    let raw = i64::try_from(total).map_err(|_| EvalError::from("한꺼번에 수의 범위를 넘었습니다.".to_owned()))?;
                    *slot = Fixed64::from_raw_i64(raw);
                }
                if locals.contains_key(name) {
                    locals.insert(name.clone(), Value::List(staged));
                } else {
                    self.set_resource(name, Value::List(staged))?;
                }
            }
            Ok(FlowControl::Continue)
        })();
        restore_local_binding(locals, item, previous);
        if result.is_err() { self.restore_frame_snapshot(locals, &before); }
        result
    }

    fn eval_stmt_inner(
        &mut self,
        locals: &mut ValueBindings,
        stmt: &Stmt,
    ) -> Result<FlowControl, EvalError> {
        if self.aborted {
            return Ok(FlowControl::Continue);
        }
        match stmt {
            Stmt::LifecycleBlock { .. } => Ok(FlowControl::Continue),
            Stmt::DerivedBinding {..} => in_statement_frame(|| {
                if !self.root_program_active{return Err("E_DERIVED_SCOPE: 파생 관계는 맨 바깥에서만 활성화합니다".to_string().into());}
                if !self.derived_initialized{self.settle_derived(locals)?;}
                Ok(FlowControl::Continue)
            }),
            Stmt::SumDefinition {name,branches,..} => in_statement_frame(|| {
                self.sum_definitions.insert(name.clone(),branches.clone());
                Ok(FlowControl::Continue)
            }),
            Stmt::SumMatch { subject, arms, default_body, .. } => in_statement_frame(|| {
                let subject = self.eval_expr(locals, subject)?;
                let (body, scope) = self.prepare_sum_branch(locals, subject, arms, default_body.as_ref())?;
                let outcome = self.eval_body(locals, body);
                self.close_sum_pattern_scope(locals, scope);
                outcome
            }),
            Stmt::DeclBlock { .. } => in_statement_frame(|| {
                let mut block = DeclBlockWork::new(stmt, None);
                let mut input = None;
                while let Some((expr, expected)) = self.advance_decl_block(locals, &mut block, input.take())? {
                    input = Some(self.eval_expr_expected(locals, expr, &expected));
                }
                Ok(FlowControl::Continue)
            }),
            Stmt::Definition { id, name, type_ref, value, .. } => in_statement_frame(|| {
                let Some(plan) = self.prepare_definition(locals, *id, name, type_ref, value)? else {
                    return Ok(FlowControl::Continue);
                };
                let evaluated = self.eval_expr_expected(locals, value, type_ref)?;
                self.finish_definition(locals, plan, evaluated)
            }),
            Stmt::Mutate { id, target, value, .. }
            | Stmt::ResultFlow {
                id, destination: target @ Expr { kind: ExprKind::Var(_), .. }, producer: value, ..
            } => in_statement_frame(|| {
                if self.try_local_append(locals, stmt)? {
                    return Ok(FlowControl::Continue);
                }
                let Some(mut prepared) = self.prepare_assignment(locals, stmt, *id, target, value)? else {
                    return Ok(FlowControl::Continue);
                };
                let result = self.eval_assignment_rhs(locals, &mut prepared);
                self.finish_assignment(locals, prepared, result)
            }),
            Stmt::ResultFlow { producer, destination, .. } => in_statement_frame(|| {
                let Some(flow) = self.prepare_indexed_result_flow(locals, stmt, destination, None)? else {
                    return Ok(FlowControl::Continue);
                };
                let result = self.eval_replacement_value(locals, destination, producer);
                self.finish_direct_indexed_result_flow(locals, *flow, result)
            }),
            Stmt::Receive { .. } => in_statement_frame(|| Ok(FlowControl::Continue)),
            Stmt::Send {
                transfer,
                sender,
                payload,
                receiver,
                span,
                ..
            } => in_statement_frame(|| {
                match transfer {
                    MessageTransfer::HistoricalAsync(_) => {
                        self.dispatch_signal_send(locals, sender.as_ref(), payload, receiver)?;
                    }
                    MessageTransfer::Async(_) => {
                        self.dispatch_async_send(
                            locals,
                            sender.as_ref(),
                            payload,
                            receiver,
                            *span,
                        )?;
                    }
                    MessageTransfer::Rendezvous(_) => {
                        return Err("E_RENDEZVOUS_PRODUCT_OPEN: 동기 알림(<~~, ~~>)은 실행할 수 없습니다.".to_string().into());
                    }
                }
                Ok(FlowControl::Continue)
            }),
            Stmt::Expr { expr, .. } => in_statement_frame(|| {
                if expr.is_work_end_request() && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
                    if self.owns_pure_local_bindings() {
                        return Err("E_WORK_END_PURE: 셈씨에서는 작품을 끝낼 수 없습니다".to_string().into());
                    }
                    self.work_end_requested = true;
                    return Ok(FlowControl::Continue);
                }
                if self.program.program.origin.retirement_commands.contains_key(&expr.id) {
                    let stage=self.subject_stage.as_ref().map(Rc::clone).ok_or_else(||EvalError::from(
                        "E_VC04_RETIRE_CONTEXT_REQUIRED: 봉인된 대상·가리킴과 폐기 권한의 실행 공급이 필요합니다".to_string()))?;
                    let ExprKind::Call{args,..}=&expr.kind else{return Err("E_VC04_RETIRE_PIN".to_string().into())};
                    let target=args.first().ok_or_else(||EvalError::from("E_VC04_RETIRE_PIN".to_string()))?;
                    let target_value=self.eval_expr(locals,&target.expr)?;
                    let Value::IdentityReference(reference)=&target_value else {
                        return Err("E_VC04_RETIRE_TARGET: 임자를 가리키는 가리킴이 필요합니다".to_string().into());
                    };
                    stage.borrow_mut().retire(&reference).map_err(EvalError::from)?;
                    return Ok(FlowControl::Continue);
                }
                let result = self.eval_expr(locals, expr)?;
                self.notice_discarded_result(&result);
                Ok(FlowControl::Continue)
            }),
            Stmt::Show { expr, span, .. } | Stmt::Inspect { expr, span, .. } => in_statement_frame(|| {
                self.check_display_effect(*span)?;
                let value = self.eval_expr(locals, expr)?;
                self.emit_expression_display(expr, value)?;
                Ok(FlowControl::Continue)
            }),
            Stmt::PublicObservation { fields, .. } => in_statement_frame(|| {
                self.emit_public_observation(locals, fields)?;
                Ok(FlowControl::Continue)
            }),
            Stmt::MetaBlock { kind, entries, .. } => in_statement_frame(|| {
                if matches!(kind, ddonirang_lang::MetaBlockKind::Bogae) {
                    self.apply_bogae_meta_block(locals, entries)?;
                }
                Ok(FlowControl::Continue)
            }),
            Stmt::Pragma { name, args, .. } if name == crate::condition_hooks::CLASH =>
                in_statement_frame(|| Err(crate::condition_hooks::clash_message(args).into())),
            Stmt::Pragma { .. } => in_statement_frame(|| Ok(FlowControl::Continue)),
            Stmt::Finish { .. } => Ok(FlowControl::Return(None, None)),
            Stmt::Return { value, .. } => in_statement_frame(|| {
                let expected = self.expected_return_type();
                let val = self.eval_expr_expected(locals, value, &expected)?;
                let producer = self.result_storage_producer(locals, value.id, value, false);
                Ok(FlowControl::Return(Some(val), producer))
            }),
            Stmt::If {
                condition,
                then_body,
                else_body,
                ..
            } => in_statement_frame(|| {
                match self.select_if_body(locals, condition, then_body, else_body.as_ref())? {
                    Some(body) => self.eval_body(locals, body),
                    None => Ok(FlowControl::Continue),
                }
            }),
            Stmt::Try { action, mode, body, .. } => in_statement_frame(|| {
                let before = matches!(mode, ddonirang_lang::TryMode::Recovery { .. })
                    .then(|| self.capture_frame_snapshot(locals));
                let result = self.eval_expr(locals, action);
                if matches!(&result, Err(EvalError::RequiredCallRejected { .. })) {
                    if let Some(before) = before {
                        self.restore_frame_snapshot(locals, &before);
                        return self.eval_body(locals, body);
                    }
                }
                let value = result?;
                if let ddonirang_lang::TryMode::Recovery { cause_span } = mode {
                    let Some(pattern) = self.prepare_recovery_branch(locals, action, value, cause_span.is_some(), None)? else {
                        return Ok(FlowControl::Continue);
                    };
                    let result = self.eval_body(locals, body);
                    self.close_sum_pattern_scope(locals, pattern);
                    return result;
                }
                let prev = locals.replace("그것".to_string(), value);
                let out = self.eval_body(locals, body)?;
                if let Some(prev) = prev {
                    locals.insert("그것".to_string(), prev);
                } else {
                    locals.discard("그것");
                }
                Ok(out)
            }),
            Stmt::Choose {
                branches,
                else_body,
                ..
            } => in_statement_frame(|| {
                for branch in branches {
                    let cond = self.eval_expr(locals, &branch.condition)?;
                    if is_truthy(&cond)? {
                        return Ok(self.eval_body(locals, &branch.body)?);
                    }
                }
                Ok(self.eval_body(locals, else_body)?)
            }),
            Stmt::Repeat { body, .. } => in_statement_frame(|| {
                loop {
                    if self.aborted {
                        break;
                    }
                    self.work_cost.borrow_mut().charge_dispatch()?;
                    match self.eval_body(locals, body)? {
                        FlowControl::Continue => {}
                        FlowControl::Return(value, producer) => return Ok(FlowControl::Return(value, producer)),
                        FlowControl::ContinueLoop(span) => {
                            if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25 {
                                return Err(self.continue_outside_loop(span));
                            }
                            continue;
                        }
                        FlowControl::Break(_) => break,
                    }
                }
                Ok(FlowControl::Continue)
            }),
            Stmt::While {
                condition, body, ..
            } => in_statement_frame(|| {
                loop {
                    if self.aborted {
                        break;
                    }
                    let cond = self.eval_expr(locals, condition)?;
                    if !is_truthy(&cond)? {
                        break;
                    }
                    match self.eval_body(locals, body)? {
                        FlowControl::Continue => {}
                        FlowControl::Return(value, producer) => return Ok(FlowControl::Return(value, producer)),
                        FlowControl::ContinueLoop(span) => {
                            if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25 {
                                return Err(self.continue_outside_loop(span));
                            }
                            continue;
                        }
                        FlowControl::Break(_) => break,
                    }
                }
                Ok(FlowControl::Continue)
            }),
            Stmt::ForEach {
                item,
                iterable,
                body,
                ..
            } => in_statement_frame(|| {
                if self.program.program.origin.is_simultaneous(stmt.id()) {
                    return self.eval_simultaneous(locals, stmt);
                }
                let mut items = self.snapshot_foreach_items(locals, stmt, iterable)?;
                let previous = locals.get(item).cloned();
                let previous_types = self.binding_type_scopes.last().unwrap().clone();
                let previous_root_type = self.root_binding_types.remove(item);
                self.declare_binding_type(item, &TypeRef::Infer);
                self.enter_loop_name(item);
                let outcome = (|| -> Result<FlowControl, EvalError> {
                    while let Some(value) = items.next() {
                        if self.aborted {
                            break;
                        }
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        self.root_binding_types.remove(item);
                        self.declare_binding_type(item, &inferred_binding_type(&value));
                        locals.insert(item.clone(), value);
                        let iteration_locals = locals.keys().cloned().collect::<HashSet<_>>();
                        let step = self.eval_body(locals, body);
                        locals.retain(|name, _| iteration_locals.contains(name));
                        self.current_binding_types_mut().retain(|name, _| iteration_locals.contains(name));
                        match step? {
                            FlowControl::Continue => {}
                            FlowControl::Return(value, producer) => {
                                return Ok(FlowControl::Return(value, producer));
                            }
                            FlowControl::ContinueLoop(_) => continue,
                            FlowControl::Break(span) if is_inner_joined_axis(iterable) => return Ok(FlowControl::Break(span)),
                            FlowControl::Break(_) => break,
                        }
                        if self.aborted {
                            break;
                        }
                    }
                    Ok(FlowControl::Continue)
                })();
                self.leave_loop_name(item);
                restore_local_binding(locals, item, previous);
                self.restore_foreach_binding_types(item, previous_types);
                self.root_binding_types.remove(item);
                if let Some(previous) = previous_root_type {
                    self.root_binding_types.insert(item.clone(), previous);
                }
                outcome
            }),
            Stmt::Hook { id, kind, body, .. } => in_statement_frame(|| {
                self.prepare_rewritten_hook(*id, locals)?;
                let due = self.periodic_hook_is_due(*kind)?;
                self.count_selected_start_hook(*kind, due);
                if due {
                    let flow = self.eval_body(locals, body)?;
                    if let FlowControl::ContinueLoop(span) = flow {
                        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25 {
                            return Err(self.continue_outside_loop(span));
                        }
                    }
                    Ok(flow)
                } else {
                    Ok(FlowControl::Continue)
                }
            }),
            Stmt::RequiredBlock { body, single, recovery, .. } => in_statement_frame(|| {
                if *single { self.eval_body_unscoped(locals, body) }
                else { self.eval_required_group(locals, body, recovery.as_ref()) }
            }),
            Stmt::HookWhile { .. } => in_statement_frame(|| Err(
                "E_RUNTIME_UNSUPPORTED_STMT: `(조건)인 동안`은 여기서 쓸 수 없습니다. 되풀이는 `(조건)인 동안 { ... }.`으로 적으세요"
                    .to_string()
                    .into(),
            )),
            Stmt::HookWhenBecomes { .. } => in_statement_frame(|| Err(
                "E_RUNTIME_UNSUPPORTED_STMT: `(조건)이 될때`는 다른 블록 안에 쓸 수 없습니다. 원문의 맨 바깥이나 작품의 시작 움직씨 바로 안에 적으세요"
                    .to_string()
                    .into(),
            )),
            Stmt::BeatBlock { .. } => in_statement_frame(|| Err(
                "E_RUNTIME_UNSUPPORTED_STMT: 현재 ddonirang-tool 실행기에서는 박자/훅 문장을 지원하지 않습니다"
                    .to_string()
                    .into(),
            )),
            Stmt::Quantifier { .. } => in_statement_frame(|| Ok(FlowControl::Continue)),
            Stmt::Break { span, .. } => in_statement_frame(|| Ok(FlowControl::Break(*span))),
            Stmt::ContinueLoop { span, .. } => in_statement_frame(|| Ok(FlowControl::ContinueLoop(*span))),
            Stmt::Contract {
                kind,
                mode,
                condition,
                then_body,
                else_body,
                ..
            } => in_statement_frame(|| {
                let snapshot = self.capture_frame_snapshot(locals);
                let cond_value = self.eval_expr(locals, condition)?;
                if self.aborted {
                    self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
                    return Ok(FlowControl::Continue);
                }
                let ok = is_truthy(&cond_value)?;
                match kind {
                    ddonirang_lang::ContractKind::Pre => {
                        if ok {
                            if let Some(body) = then_body {
                                let out = self.eval_body(locals, body)?;
                                return Ok(out);
                            }
                            Ok(FlowControl::Continue)
                        } else {
                            match self.eval_body(locals, else_body)? {
                                FlowControl::Continue => {}
                                other => return Ok(other),
                            }
                            if self.aborted {
                                self.restore_frame_snapshot_preserving_abort_contract_diag(
                                    locals, &snapshot,
                                );
                                return Ok(FlowControl::Continue);
                            }
                            if matches!(mode, ddonirang_lang::ContractMode::Abort) {
                                self.restore_frame_snapshot(locals, &snapshot);
                            }
                            self.emit_contract_violation(
                                ddonirang_lang::ContractKind::Pre,
                                *mode,
                                condition,
                                "전제하에 조건이 실패했습니다".to_string(),
                            );
                            Ok(FlowControl::Continue)
                        }
                    }
                    ddonirang_lang::ContractKind::Post => {
                        if !ok {
                            match self.eval_body(locals, else_body)? {
                                FlowControl::Continue => {}
                                other => return Ok(other),
                            }
                            if self.aborted {
                                self.restore_frame_snapshot_preserving_abort_contract_diag(
                                    locals, &snapshot,
                                );
                                return Ok(FlowControl::Continue);
                            }
                            let cond_value = self.eval_expr(locals, condition)?;
                            if self.aborted {
                                self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
                                return Ok(FlowControl::Continue);
                            }
                            if !is_truthy(&cond_value)? {
                                if matches!(mode, ddonirang_lang::ContractMode::Abort) {
                                    self.restore_frame_snapshot(locals, &snapshot);
                                }
                                self.emit_contract_violation(
                                    ddonirang_lang::ContractKind::Post,
                                    *mode,
                                    condition,
                                    "보장하고 조건이 실패했습니다".to_string(),
                                );
                                return Ok(FlowControl::Continue);
                            }
                        }
                        if let Some(body) = then_body {
                            let out = self.eval_body(locals, body)?;
                            return Ok(out);
                        }
                        Ok(FlowControl::Continue)
                    }
                }
            }),
            Stmt::Guard {
                condition, body, ..
            } => in_statement_frame(|| {
                let cond_value = self.eval_expr(locals, condition)?;
                if self.apply_guard_condition(condition.id, cond_value)? {
                    return self.eval_body(locals, body);
                }
                Ok(FlowControl::Continue)
            }),
        }
    }

    fn apply_guard_condition(&mut self, condition: NodeId, value: Value) -> Result<bool, EvalError> {
        let rejected = is_truthy(&value)?;
        if rejected {
            self.guard_rejected = true;
            self.patch_ops.clear();
            self.emit_guard_violation(condition);
        }
        Ok(rejected)
    }

    pub(super) fn source_numeric_literal_tree(expr: &Expr) -> bool {
        crate::numeric_constraint_plan::literal_arithmetic_tree(expr)
    }

    pub(super) fn source_literal_exact(&mut self, expr: &Expr) -> Result<BigRational, EvalError> {
        let source = expr.numeric_literal_source.as_ref().ok_or_else(|| EvalError::from(
            "E_TYPE_MISMATCH: 수 리터럴의 원 token 근거가 없습니다".to_string()))?;
        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(source.raw())?;
        use ddonirang_numeric::exact_decimal::{parse_exact_decimal, ExactDecimalError, ExactDecimalLimits};
        parse_exact_decimal(source.raw(), ExactDecimalLimits::arbitrary_precision()
        ).map_err(|error| {
            let message = match error {
                ExactDecimalError::Syntax => "E_TYPE_MISMATCH: 정확한 수 리터럴이 아닙니다",
                ExactDecimalError::ResourceLimit =>
                    "E_EXACT_DECIMAL_RESOURCE_LIMIT: 정확한 수 리터럴 입력 분석·전개 작업 한도를 넘었습니다",
            };
            EvalError::from(message.to_string())
        })
    }

    pub(super) fn issue_planned_numeric_literal(&mut self, expr: &Expr, kind: crate::numeric_constraint_plan::NumericKind) -> Result<Value, EvalError> {
        use crate::numeric_constraint_plan::NumericKind as K;
        let ExprKind::Literal(literal) = &expr.kind else {
            return Err("E_TYPE_MISMATCH: 정적 수 발급 위치가 리터럴이 아닙니다".to_string().into());
        };
        match kind {
            K::Approximate => Ok(literal_to_value(literal)),
            K::Binary64 => {
                let first = self.program.numeric_constraint_plan.as_ref()
                    .and_then(|plan| plan.literal_initializers.get(&expr.id));
                let advice = match first {
                    Some(name) => format!("E_TYPE_MISMATCH: 셈수를 담으려면 이름의 처음 값부터 셈수로 바꾸세요. '{name}'에 처음 담는 값이나 계산식 전체에 셈수로를 붙이세요. 예: {name} := (3) 셈수로."),
                    None => "E_TYPE_MISMATCH: 셈수로 계산할 때는 함께 쓰는 수도 셈수로 바꾸세요. 예: ((5/3) 셈수로).".to_owned(),
                };
                Err(advice.into())
            }
            K::Rational => Ok(super::numeric_values::make_rational_with_intent(
                &self.source_literal_exact(expr)?, super::numeric_values::literal_display_intent(expr))),
            K::BigInteger => {
                let exact = self.source_literal_exact(expr)?;
                if !exact.is_integer() { return Err("E_TYPE_MISMATCH: 큰바른수 리터럴은 정수여야 합니다".to_string().into()); }
                Ok(make_big_int_pack_from_bigint(&exact.to_integer()))
            }
            K::Integer => {
                let exact = self.source_literal_exact(expr)?;
                if !exact.is_integer() {
                    return Err("E_TYPE_MISMATCH: 바른수 리터럴의 정확한 정수 범위를 벗어났습니다".to_string().into());
                }
                Ok(make_integer_value(exact.numer()))
            }
            K::Exact => super::numeric_values::bind_declared_exact_number(
                super::numeric_values::make_rational_with_intent(&self.source_literal_exact(expr)?, super::numeric_values::literal_display_intent(expr)),
                &kind.type_ref()),
            K::Factor => Err("E_TYPE_MISMATCH: 곱수 리터럴의 정적 발급 계약이 공급되지 않았습니다".to_string().into()),
        }
    }




}

#[cfg(test)]
mod lexical_body_scope_tests {
    use super::*;

    #[test]
    fn body_cursor_rebinds_only_the_same_body_at_a_valid_offset() {
        let span = ddonirang_lang::ast::Span::new(0, 1);
        let body = Body {
            id: 42,
            span: span.clone(),
            stmts: vec![
                Stmt::Break { id: 3, span: span.clone(), mood: ddonirang_lang::ast::Mood::Declarative },
                Stmt::ContinueLoop { id: 4, span, mood: ddonirang_lang::ast::Mood::Declarative },
            ],
        };
        let mut cursor = BodyCursor::new(&body);
        assert!(matches!(cursor.next(), Some(Stmt::Break { id: 3, .. })));
        let position = cursor.position;
        assert_eq!(position, StatementPosition { owner: StatementOwner::Body(42), next_statement: 1 });
        let rebound_body = body.clone();
        let source = StatementSource::Body(&rebound_body);
        assert!(BodyCursor::bind(source, StatementPosition { owner: StatementOwner::Body(43), ..position }).is_none());
        assert!(BodyCursor::bind(source, StatementPosition { next_statement: 3, ..position }).is_none());
        let mut restored = BodyCursor::bind(source, position).unwrap();
        assert!(matches!(restored.next(), Some(Stmt::ContinueLoop { id: 4, .. })));
        assert!(restored.next().is_none());
        assert!(BodyCursor::bind(source, restored.position).unwrap().next().is_none());
    }

    #[test]
    fn singleton_cursor_rebinds_only_the_same_statement_without_replaying_it() {
        let statement = Stmt::Break {
            id: 42, span: ddonirang_lang::ast::Span::new(0, 1),
            mood: ddonirang_lang::ast::Mood::Declarative,
        };
        let mut cursor = BodyCursor::single(&statement);
        let initial = cursor.position;
        assert_eq!(initial.owner, StatementOwner::Single(42));
        assert!(matches!(cursor.next(), Some(Stmt::Break { id: 42, .. })));
        let after = cursor.position;
        let rebound_statement = statement.clone();
        let source = StatementSource::Single(&rebound_statement);
        assert!(BodyCursor::bind(source, after).unwrap().next().is_none());
        assert!(BodyCursor::bind(source, StatementPosition { owner: StatementOwner::Single(43), ..after }).is_none());
        assert!(BodyCursor::bind(source, StatementPosition { owner: StatementOwner::Body(42), ..after }).is_none());
        assert!(BodyCursor::bind(source, StatementPosition { next_statement: u64::MAX, ..after }).is_none());
    }

    #[test]
    fn declaration_cursor_rebinds_at_the_next_item_of_the_same_block() {
        use ddonirang_lang::ast::{DeclItem, DeclKind, Mood, Span};
        let span = Span::new(0, 1);
        let item = |id, name: &str| DeclItem {
            id, span, name: name.into(), kind: DeclKind::Gureut,
            type_ref: TypeRef::Named("바른수".into()), value: None,
        };
        let statement = Stmt::DeclBlock {
            id: 42, span, mood: Mood::Declarative, kind: DeclKind::Gureut,
            items: vec![item(43, "처음"), item(44, "다음")],
        };
        let rebound = statement.clone();
        let mut cursor = DeclBlockWork::new(&statement, None);
        assert_eq!(cursor.next().unwrap().id, 43);
        let position = cursor.position;
        let mut restored = DeclBlockWork::bind_between_items(&rebound, position, None).unwrap();
        assert_eq!(restored.next().unwrap().id, 44);
        assert!(restored.next().is_none());
        for wrong in [DeclarationPosition { statement: 99, ..position }, DeclarationPosition { next_item: u64::MAX, ..position }] {
            assert!(DeclBlockWork::bind_between_items(&rebound, wrong, None).is_none());
        }
    }

    #[test]
    fn foreach_cursor_rebinds_only_the_unconsumed_suffix_of_its_statement() {
        let program = DdnProgram::from_v25_source(
            r#"실행:움직씨 := { (항목) 차림["첫", "둘", "셋"]에 대해 { 항목 보여주기. }. }."#,
            "foreach-position.ddn",
        ).unwrap();
        let owner = program.functions["실행"].body.as_ref().unwrap().stmts.iter()
            .find(|stmt| matches!(stmt, Stmt::ForEach { .. })).unwrap();
        let original = vec!["첫", "둘", "셋"].into_iter()
            .map(|item| Value::String(item.to_owned())).collect::<Vec<_>>();
        let mut items = ForEachItems::start(owner, original.clone());
        assert_eq!(items.next(), Some(Value::String("첫".into())));
        let position = items.position;
        assert_eq!(position, ForEachPosition { statement: owner.id(), item_count: 3, next_item: 1, range: None });
        let owner = owner.clone();
        assert!(ForEachItems::bind(&owner, position, original.into(), false).is_none());
        for wrong in [
            ForEachPosition { statement: owner.id().wrapping_add(1), ..position },
            ForEachPosition { next_item: 4, ..position },
            ForEachPosition { item_count: 2, ..position },
        ] {
            assert!(ForEachItems::bind(&owner, wrong, items.remaining.clone(), false).is_none());
        }
        let mut rebuilt = ForEachItems::bind(&owner, position, items.remaining, false).unwrap();
        assert_eq!(rebuilt.next(), Some(Value::String("둘".into())));
        assert_eq!(rebuilt.next(), Some(Value::String("셋".into())));
        assert!(rebuilt.next().is_none());
        assert_eq!(rebuilt.position.next_item, rebuilt.position.item_count);
    }
    #[test]
    fn active_and_scheduled_foreach_restore_source_without_consuming_items() {
        let text = r#"실행:움직씨 := { (항목) 차림["첫", "둘"]에 대해 { 항목 보여주기. }. }."#;
        let program = DdnProgram::from_v25_source(text, "foreach-resume.ddn").unwrap();
        let rebuilt = DdnProgram::from_v25_source(text, "foreach-resume.ddn").unwrap();
        let source = SliceSource::new(&rebuilt.program);
        let root = program.functions["실행"].body.as_ref().unwrap();
        let statement = &root.stmts[0];
        let Stmt::ForEach { item, iterable, body, .. } = statement else { panic!("expected foreach statement"); };
        let setup = || Box::new(BodyForEach {
            item, iterable, body,
            items: ForEachItems::start(statement, vec![Value::String("첫".into()), Value::String("둘".into())]),
            previous: Some(Value::String("바깥".into())),
            previous_types: Rc::new(BindingTypeScope::from([("항목".into(), (TypeRef::Named("글".into()), true))])),
            previous_root_type: Some("글".into()),
            iteration_locals: HashSet::new(),
        });
        let mut active = setup();
        active.iteration_locals.insert("반복안".into());
        assert_eq!(active.items.next(), Some(Value::String("첫".into())));
        let mut jobs = BodyJobs::new(root);
        jobs.branches.push(BranchContinuation {
            remaining: BodyCursor::new(root), has_scope: false, previous_try_value: None,
            contract: None, sum_pattern_scope: None, iteration: Some(BodyLoop::ForEach(active)), snapshot: None,
        });
        jobs.next_iteration = Some(PendingIteration::ForEach { state: setup(), snapshot: None });

        let wire = serde_json::to_vec(&jobs.control_position()).unwrap();
        let mut saved = jobs.source_bound_operand_slots().into_iter().map(|(name, value)| {
            (name, super::super::value_bridge::save_paused_runtime_value(value).unwrap())
        }).collect::<FrameLocalValues>();
        let position: BodyControlPosition = serde_json::from_slice(&wire).unwrap();
        let mut damaged: BodyControlPosition = serde_json::from_slice(&wire).unwrap();
        let Some(LoopPosition::ForEach { scope: Some(scope), .. }) = damaged.scheduled.as_mut() else {
            panic!("expected encoded iteration scope");
        };
        scope.truncate(2);
        assert!(damaged.resolve_cursors(&source).is_none());

        let Some(BodyLoop::ForEach(active)) = &mut jobs.branches[0].iteration else { panic!("expected active loop"); };
        let Some(PendingIteration::ForEach { state: scheduled, .. }) = &mut jobs.next_iteration else {
            panic!("expected scheduled loop");
        };
        let consumed = active.items.position.operand_prefix("branch/0");
        for state in [active, scheduled] {
            state.previous_types = Rc::new(BindingTypeScope::new());
            state.previous_root_type = None;
            state.iteration_locals.clear();
            state.items.remaining.clear();
            state.previous = None;
        }
        let mut incomplete = saved.clone();
        assert!(incomplete.remove(&format!("{consumed}/previous")).is_some());
        assert_eq!(
            position.resolve_cursors(&source).unwrap().restore_branch_state(&mut incomplete, "", PausedViewSource::default()),
            Err(SliceFailure::CustodyConflict),
        );
        let mut cursors = position.resolve_cursors(&source).unwrap();
        cursors.restore_branch_state(&mut saved, "", PausedViewSource::default()).unwrap();
        assert!(saved.is_empty());
        jobs.replace_cursors(cursors);
        let Stmt::ForEach { item, body, .. } = source.statement(statement.id()).unwrap() else {
            panic!("expected rebound foreach statement");
        };
        let Some(BodyLoop::ForEach(active)) = &mut jobs.branches[0].iteration else { panic!("expected active loop"); };
        let Some(PendingIteration::ForEach { state: scheduled, .. }) = &mut jobs.next_iteration else {
            panic!("expected scheduled loop");
        };
        for state in [&*active, &*scheduled] {
            assert!(std::ptr::eq(state.body, body));
            assert!(std::ptr::eq(state.item, item.as_str()));
            assert_eq!(state.previous, Some(Value::String("바깥".into())));
            assert_eq!(state.previous_types.get("항목"), Some(&(TypeRef::Named("글".into()), true)));
            assert_eq!(state.previous_root_type.as_deref(), Some("글"));
        }
        assert!(active.iteration_locals.contains("반복안"));
        assert!(scheduled.iteration_locals.is_empty());
        assert_eq!(active.items.next(), Some(Value::String("둘".into())));
        assert_eq!(scheduled.items.next(), Some(Value::String("첫".into())));
    }

    #[test]
    fn restored_branch_unwinds_previous_try_and_pattern_names() {
        let text = "실행:움직씨 := { 1 보여주기. }.";
        let program = DdnProgram::from_v25_source(text, "branch-resume.ddn").unwrap();
        let rebuilt = DdnProgram::from_v25_source(text, "branch-resume.ddn").unwrap();
        let source = SliceSource::new(&rebuilt.program);
        let root = program.functions["실행"].body.as_ref().unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(
            &program, &world, &defaults, None, super::super::InputState::new(0, 0), 0, 0, None,
        );
        let mut locals = ValueBindings::from(HashMap::from([
            ("그것".into(), Value::String("현재 시도".into())),
            ("이름".into(), Value::String("현재 패턴".into())),
            ("새이름".into(), Value::String("패턴 지역".into())),
        ]));
        let original_const_depth = context.const_scopes.len();
        context.enter_const_scope();
        context.sum_pattern_bindings = vec!["바깥".into(), "이름".into(), "새이름".into()];
        let has_scope = context.enter_local_body_scope(&locals, false);
        assert!(has_scope);
        let mut jobs = BodyJobs::new(root);
        jobs.branches.push(BranchContinuation {
            remaining: BodyCursor::new(root), has_scope, previous_try_value: Some(Some(Value::String("이전 시도".into()))),
            contract: None, sum_pattern_scope: Some(SumPatternScope {
                previous: vec![("이름".into(), Some(Value::String("이전 이름".into()))), ("새이름".into(), None)],
                pattern_depth: 1,
            }), iteration: None, snapshot: None,
        });
        let wire = serde_json::to_vec(&jobs.control_position()).unwrap();
        let position: BodyControlPosition = serde_json::from_slice(&wire).unwrap();
        let mut saved = jobs.source_bound_operand_slots().into_iter().map(|(name, value)| {
            (name, super::super::value_bridge::save_paused_runtime_value(value).unwrap())
        }).collect::<FrameLocalValues>();
        let mut missing = saved.clone();
        assert!(missing.remove("branch/0/rollback/pattern/0").is_some());
        assert_eq!(
            position.resolve_cursors(&source).unwrap().restore_branch_state(&mut missing, "", PausedViewSource::default()),
            Err(SliceFailure::CustodyConflict),
        );

        let branch = &mut jobs.branches[0];
        branch.has_scope = false;
        branch.previous_try_value = None;
        branch.sum_pattern_scope = None;
        let mut cursors = position.resolve_cursors(&source).unwrap();
        cursors.restore_branch_state(&mut saved, "", PausedViewSource::default()).unwrap();
        assert!(saved.is_empty());
        jobs.replace_cursors(cursors);
        context.leave_body_branch_scope(&mut locals, &mut jobs.branches[0]);
        assert_eq!(locals.get("그것"), Some(&Value::String("이전 시도".into())));
        assert_eq!(locals.get("이름"), Some(&Value::String("이전 이름".into())));
        assert!(locals.get("새이름").is_none());
        assert_eq!(context.sum_pattern_bindings, ["바깥"]);
        assert_eq!(context.const_scopes.len(), original_const_depth);
    }

    use crate::ddn_runtime::{DdnProgram,DdnRunner,NuriWorld};
    use crate::runtime_surface::DEFAULT_UPDATE_NAME;

    fn output(source:&str)->Result<Vec<String>,String> {
        let program=DdnProgram::from_v25_source(source,"lexical-body.ddn")?;
        let summary=DdnRunner::new(program,DEFAULT_UPDATE_NAME)
            .run_update(&NuriWorld::new(),&ddonirang_core::InputSnapshot { tick_id:0,dt:Fixed64::from_i64(1),keys_pressed:0,last_key_name:String::new(),pointer_x_i32:0,pointer_y_i32:0,ai_injections:Vec::new(),net_events:Vec::new(),frame_source:ddonirang_core::InputSource::Person,rng_seed:0 },&HashMap::new())?;
        Ok(summary.display_outputs.into_iter().map(|out|out.text).collect())
    }

    #[test]
    fn inner_definition_reads_outer_and_restores_only_its_declaration() {
        for (body,expected) in [
            ("(참)이면 { 지역:바른수 := 지역 + 1. }.","1"),
            ("(참)이면 { 지역 <- 지역 + 1. 지역:바른수 := 지역 + 10. }.","2"),
            ("(참)이면 { 임시:바른수 := 9. 지역 <- 지역 + 1. }.","2"),
            ("(참)이면 { 지역:바른수 := 지역 + 1. (참)이면 { 지역:바른수 := 지역 + 10. }. }.","1"),
        ] {
            let source=format!("(입력값:바른수~을) 범위값:바른수:셈씨 := {{ 지역:바른수 := 입력값. {body} 범위값 <- 지역. }}.\n((입력값=1) 범위값) 보여주기.");
            assert_eq!(output(&source).unwrap(),vec![expected.to_string()],"{source}");
        }
    }

    #[test]
    fn inner_definition_does_not_escape_and_same_scope_duplicate_stays_rejected() {
        let missing="(입력값:수~을) 범위값:수:셈씨 := { (참)이면 { 임시:수 := 9. }. 범위값 <- 임시. }. ((입력값=1) 범위값) 보여주기.";
        assert!(output(missing).is_err());
        let duplicate="(입력값:수~을) 범위값:수:셈씨 := { 입력값:수 := 9. 범위값 <- 입력값. }. ((입력값=1) 범위값) 보여주기.";
        assert!(output(duplicate).is_err());
    }
    #[test]
    fn lexical_types_restore_and_outer_assignment_keeps_its_type() {
        let good="(입력값:바른수~을) 범위값:바른수:셈씨 := { 지역:바른수 := 입력값. (참)이면 { 지역:글 := \"안\". 지역 <- \"녕\". }. 범위값 <- 지역. }. ((입력값=1) 범위값) 보여주기.";
        assert_eq!(output(good).unwrap(),vec!["1".to_string()]);
        let bad="(입력값:바른수~을) 범위값:바른수:셈씨 := { 지역:바른수 := 입력값. (참)이면 { 지역 <- \"글\". }. 범위값 <- 지역. }. ((입력값=1) 범위값) 보여주기.";
        assert!(output(bad).is_err());
    }

    #[test]
    fn runtime_error_unwinds_only_successfully_shadowed_bindings() {
        let source="정리:셈수:셈씨 := { 지역:셈수 := (1 셈수로). (참)이면 { 지역 <- 지역 + 1. 지역:셈수 := 지역 + 10. 지역 <- 지역 / (0 셈수로). }. 정리 <- 지역. }.";
        let program=DdnProgram::from_v25_source(source,"scope-error.ddn").unwrap();
        let body=program.functions.get("정리").unwrap().body.as_ref().unwrap();
        let Stmt::If {then_body,..}=&body.stmts[1] else {panic!("if body")};
        let world=NuriWorld::new();let defaults=HashMap::new();
        let mut context=crate::ddn_runtime::EvalContext::new(&program,&world,&defaults,None,
            ddonirang_lang::InputState::new(0,0),0,0,None);
        let mut locals=ValueBindings::from([("지역".to_string(),Value::Binary64(ddonirang_core::binary64::Binary64Value::from_bits((1f64).to_bits(), ddonirang_core::UnitDim::NONE).unwrap()))]);
        assert!(context.eval_body(&mut locals,then_body).is_err());
        assert_eq!(locals.get("지역"),Some(&Value::Binary64(ddonirang_core::binary64::Binary64Value::from_bits((2f64).to_bits(), ddonirang_core::UnitDim::NONE).unwrap())));
        assert_eq!(locals.len(),1);assert!(context.local_body_scopes.is_empty());
        assert_eq!(context.binding_type_scopes.len(),1);
    }

}
