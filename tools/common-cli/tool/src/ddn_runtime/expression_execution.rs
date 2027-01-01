//! Existing evaluator methods moved without changing their bodies.
// F5-GA[선택·인자]: 범위는 checked_selection_range가 주소 변환과 시작≤끝≤길이를 확인한다.
// 같은 immutable items에서 clone까지 길이가 바뀌지 않으며 범위 교체는 같은 길이를 요구한다.
// 단일 Tuple 위치는 items.get 성공 뒤 복제하고, Map은 같은 key의 존재 확인 뒤 복제한다.
// 조작단계·가리키기·논리 이항 호출은 인자 개수 검사 실패 시 즉시 반환한 뒤에만 인덱싱한다.
// 돋의 기본 인자 0·1은 길이2~3 검사 뒤, 시간2는 길이3 분기 안에서만 읽는다.
// 보기법 params[0]은 동일 seed에 대한 bogae_recipe::seal의 단일 필수 매개변수 검증 뒤 읽는다.
// F5-GA[역할재배열]: resolve_source_builtin_roles는 enumerate 순번을 빈 slot에 한 번씩만 넣는다.
// 중복·누락을 거부한 canonical_order는 values 길이 안의 서로 다른 순번이며 각 take는 한 번뿐이다.
// F5-GA[보기슬롯]: 이 분기의 다섯 이름은 고정 view_function_sigs에 모두 있고 params는 비어 있지 않다.
// slot과 params는 같은 길이이며 position으로 얻은 index만 쓴다. required는 그 길이에서1을 뺀 값이다.
// 위 경계와 아래 literal 공급 증명은 해당 expect·인덱스에만 적용한다. 메모리·산술 상한은 별도 감사한다.
use ddonirang_lang::ast::{NodeId, Stmt, SumBranchPayload, SumPayloadArgument, TensorAxisSelector};
use crate::unit_wire::TensorSelector;
use std::cell::RefCell;
use unicode_segmentation::UnicodeSegmentation;
use super::builtin_calls::{FunctionMapExecution, PreparedRuntimeCall};
use super::statement_execution::{
    BodyControlPosition, BodyInput, BodyJobs, BodyRollbackFrames, BodyStep, EnteredSeedBody, OpenAnonymousBody, OpenAnonymousPosition,
    OpenEffectBody, OpenSeedBody, OpenSeedPosition, ReboundBodyCursors,
    ReboundBodyRequest, ValueBodyJobs, ValueBodyPending, BodyRequestPosition, ValueBodyStep,
};
use crate::work_cost::WorkSliceBudget;
use ddonirang_numeric::exact_work::{ExactWorkError, MagnitudeProduct, MagnitudeProductCheckpoint, Progress as ExactProgress,
    RationalProduct, RationalProductCheckpoint, RationalProgress};
use ddonirang_core::saved_rational::ExactDisplayIntent;
use crate::snapshot_v2_durable_transaction::SnapshotV2DurabilityFailureV1 as SnapshotFailure;
use crate::unit_wire::resumable_complete_state::{
    check_live_slice_payload, check_live_slice_payload_for, check_paused_locals_supply, check_paused_locals_supply_for, check_paused_work_supply,
    encode_live_slice_payload, encode_live_slice_payload_for, encode_live_position, encode_ordinary_live_slice_payload, encode_paused_locals_supply, encode_paused_locals_supply_for, encode_paused_work_supply,
    FrameLocalValues, FrameIntegerPositions, check_paused_locals_positions, encode_paused_locals_with_positions,
    LiveSliceAdmission, LiveSlicePartDigests, LiveSliceParts, ordinary_capsule_size,
};
use super::FlowControl;
use super::evaluation_context::{decode_scope_type, encode_scope_type};
use sha2::{Digest, Sha256};
use super::paused_view::PausedViewSource;
use super::value_bridge::{
    resource_value_from_frame_value, save_paused_runtime_value, paused_integer_positions,
    try_value_from_resource_value,
};
use super::{
    Arc,
    Assertion,
    Body,
    CallableResultPlaceFrame,
    AtSuffix,
    BTreeMap,
    BigInt,
    BigRational,
    EvalContext,
    EvalError, EvalFrameSnapshot, InputState,
    EvaluatedIndexedSelection,
    Expr,
    ExprKind,
    Fixed64,
    Formula,
    HashMap,
    IndexedSelectionExpr,
    LambdaValue,
    Literal,
    LiveMadiSlice,
    NUMERIC_KIND_RATIONAL,
    Rc,
    ResourceHandle,
    ResultPlace,
    StateMachine,
    StorageProducer,
    StorageRead,
    SourceSpan,
    SeedDef,
    ParamPin,
    PatchLog,
    PatchOp,
    TypeRef,
    Value,
    ValueBindings,
    WorkCostMeter,
    apply_suffix_value,
    builtin_work_cost_rule,
    check_value_type,
    checked_selection_range,
    exact_numeric_from_value,
    expr_registry_key,
    func,
    inferred_binding_type,
    is_truthy,
    literal_registry_key,
    literal_to_value,
    make_rational_pack_from_big_rational,
    manipulation_phase_text,
    map_get,
    next_lambda_id,
    numeric_pack_kind,
    resource_value_from_typed_value,
    root_binding_type_key,
    tuple_position_type_equal,
    type_mismatch_error,
    value_from_resource_value,
    value_to_i64,
    value_to_tensor_index,
};

#[derive(Clone, Copy)]
struct InfixOperation<'expr> {
    expression: &'expr Expr,
    left: &'expr Expr,
    operator: &'expr str,
    right: &'expr Expr,
}

enum PendingExpression<'expr> {
    Left { operation: InfixOperation<'expr>, right_expected: Option<TypeRef> },
    Right { operation: InfixOperation<'expr>, left: Value, producer: Option<StorageProducer> },
    Argument { call: Box<CallArguments<'expr>>, slot: usize },
    BuiltinArgument { call: Box<BuiltinArguments<'expr>>, slot: usize },
    NumberConversion { expression: &'expr Expr, binary64: bool },
    BarArgument { call: Box<BarArguments<'expr>>, index: usize },
    MagnifierTarget(Box<MagnifierArguments<'expr>>),
    MagnifierTime {
        expression: &'expr Expr,
        relation: Box<Value>,
    },
    ResultTableTime {
        expression: &'expr Expr,
        selection: Option<Box<ddonirang_lang::runtime::ResultTableSelection>>,
    },
    XyDisplay {
        expression: &'expr Expr,
        display: &'expr Expr,
        selection: Box<ddonirang_lang::runtime::XySelection>,
    },
    CollectionTransform { expression: &'expr Expr, input: &'expr Expr, name: &'expr str },
    ProgressionArgument {
        expression: &'expr Expr,
        call: Box<ProgressionArguments<'expr>>,
        pin: Option<&'expr str>,
    },
    SumPayload { sum: Box<SumArguments<'expr>>, slot: usize },
    AggregatePayload {
        expression: &'expr Expr,
        aggregate: Box<AggregateArguments<'expr>>,
        key: Option<&'expr str>,
        producers: Vec<(usize, StorageProducer)>,
    },
    CallReturned {
        expression: &'expr Expr,
        refresh: Option<(Vec<String>, Option<SourceSpan>)>,
    },
    SelectionTarget { expression: &'expr Expr, selectors: &'expr [TensorAxisSelector] },
    SelectionIndex { expression: &'expr Expr, target: Arc<Value>, evaluation: Box<SelectionEvaluation<'expr>>, producer: Option<StorageProducer> },
    ProductField { product: Box<ProductArguments<'expr>>, slot: usize },
    PipeStage {
        expression: &'expr Expr,
        remaining: std::slice::Iter<'expr, Expr>,
        flow_slot: usize,
        last_value_source: Option<NodeId>,
    },
    ValueBody {
        expression: &'expr Expr,
        mode: ddonirang_lang::ThunkEvalMode,
        jobs: Box<ValueBodyJobs<'expr>>,
        request: Box<ValueBodyPending<'expr>>,
    },
    BlockReturned { expression: &'expr Expr },
    WidenInteger { expression: &'expr Expr },
    /// `(조건)이면 값1 아니면 값2`: waiting for the condition, then for the chosen side.
    ChoiceCondition { expression: &'expr Expr },
    ChoiceValue { expression: &'expr Expr },
}

#[derive(Default)]
pub(super) struct ExpressionJobs<'expr> {
    pending: Vec<PendingExpression<'expr>>,
}

pub(super) enum ExpressionInput<'expr> {
    Evaluate(&'expr Expr, Option<TypeRef>),
    Returned(Result<Value, EvalError>, Option<(NodeId, StorageProducer)>),
    IntegerProduct { expression: &'expr Expr, product: Box<IntegerProduct> },
    RationalProduct { expression: &'expr Expr, product: Box<ExactRationalProduct> },
    ValueBody {
        expression: &'expr Expr,
        mode: ddonirang_lang::ThunkEvalMode,
        jobs: Box<ValueBodyJobs<'expr>>,
        input: Option<(Box<ValueBodyPending<'expr>>, Result<Value, EvalError>)>,
    },
}

pub(super) struct IntegerProduct {
    negative: bool,
    cursor: MagnitudeProduct,
}

impl IntegerProduct {
    fn binding(expression: NodeId, negative: bool) -> String {
        let mut digest = Sha256::new();
        digest.update(b"ddn.integer_product.expression.v1");
        digest.update(expression.to_be_bytes());
        digest.update([u8::from(negative)]);
        format!("{:x}", digest.finalize())
    }

    fn checkpoint(&self, expression: NodeId) -> Option<MagnitudeProductCheckpoint> {
        self.cursor.checkpoint(&Self::binding(expression, self.negative), crate::work_cost::WORK_COST_TABLE.content_sha256).ok()
    }

    fn resume(expression: NodeId, negative: bool, checkpoint: &MagnitudeProductCheckpoint) -> Option<Self> {
        let cursor = MagnitudeProduct::resume(checkpoint, &Self::binding(expression, negative),
            crate::work_cost::WORK_COST_TABLE.content_sha256).ok()?;
        Some(Self { negative, cursor })
    }
}

// A power uses the same resumable product cursor for each multiplication.
// The saved factor is canonical signed numerator and positive denominator.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct UnitPower {
    numerator: Vec<u8>,
    denominator: Vec<u8>,
    dimension: [i8; ddonirang_core::UnitDim::AXIS_COUNT],
    remaining: u8,
    completed_work: u64,
}

impl UnitPower {
    fn factor(&self) -> Option<BigRational> {
        let numerator = BigInt::from_signed_bytes_le(&self.numerator);
        let denominator = BigInt::from_signed_bytes_le(&self.denominator);
        if denominator <= BigInt::from(0) || self.remaining == 0 || self.remaining > 127
            || self.completed_work > crate::work_cost::StandardResourceLimitsV1::CANDIDATE.slice_work_cost
        {
            return None;
        }
        Some(BigRational::new_raw(numerator, denominator))
    }
}

pub(super) struct ExactRationalProduct {
    intent: ExactDisplayIntent,
    cursor: RationalProduct,
    power: Option<UnitPower>,
}

impl ExactRationalProduct {
    fn binding(expression: NodeId, intent: ExactDisplayIntent) -> String {
        let mut digest = Sha256::new();
        digest.update(b"ddn.rational_product.expression.v1");
        digest.update(expression.to_be_bytes());
        digest.update([match intent { ExactDisplayIntent::Legacy => 0, ExactDisplayIntent::Neutral => 1,
            ExactDisplayIntent::Decimal => 2, ExactDisplayIntent::Fraction => 3 }]);
        format!("{:x}",digest.finalize())
    }
    fn checkpoint(&self, expression: NodeId) -> Option<RationalProductCheckpoint> {
        self.cursor.checkpoint(&Self::bound_product(expression, self.intent, &self.power)?,
            crate::work_cost::WORK_COST_TABLE.content_sha256).ok()
    }
    fn bound_product(expression: NodeId, intent: ExactDisplayIntent, power: &Option<UnitPower>) -> Option<String> {
        let binding = Self::binding(expression, intent);
        let Some(power) = power else { return Some(binding); };
        let mut digest = Sha256::new();
        digest.update(b"ddn.unit_power.expression.v1");
        digest.update(binding.as_bytes());
        digest.update(serde_json::to_vec(power).ok()?);
        Some(format!("{:x}", digest.finalize()))
    }
    fn resume(expression: NodeId, intent: ExactDisplayIntent, checkpoint: &RationalProductCheckpoint,
        power: &Option<UnitPower>) -> Option<Self> {
        if let Some(power) = power { power.factor()?; }
        let cursor = RationalProduct::resume(checkpoint, &Self::bound_product(expression, intent, power)?,
            crate::work_cost::WORK_COST_TABLE.content_sha256).ok()?;
        Some(Self { intent, cursor, power: power.clone() })
    }
}

enum PendingResume<'expr> {
    Value(Result<Value, EvalError>),
    Evaluate(ExpressionInput<'expr>),
    Step(ExpressionStep<'expr>),
}

pub(super) enum ExpressionStep<'expr> {
    Paused(ExpressionInput<'expr>),
    Invoke(Box<PreparedRuntimeCall>),
    EffectBody(&'expr Body),
    AnonymousBody(&'expr Body, &'expr Expr),
    Complete(Result<Value, EvalError>),
}

enum ExpressionWork<'expr> {
    Expression(ExpressionInput<'expr>),
    Body(BodyInput),
}
enum ExpressionRunProgress {
    Advanced,
    Paused,
    Complete(Result<Value, EvalError>),
    BodyComplete(Result<FlowControl, EvalError>),
}

enum ActiveBody<'expr> {
    Seed(Box<OpenSeedBody<'expr>>),
    Effect(Box<OpenEffectBody<'expr>>),
    Anonymous(Box<OpenAnonymousBody<'expr>>),
}

impl<'expr> ActiveBody<'expr> {
    fn parts(&mut self) -> (&mut ValueBindings, &mut BodyJobs<'expr>) {
        match self {
            Self::Seed(body) => (&mut body.locals, &mut body.jobs),
            Self::Effect(body) => (&mut body.locals, &mut body.jobs),
            Self::Anonymous(body) => (&mut body.locals, &mut body.jobs),
        }
    }
}

struct ExpressionActivation<'expr> {
    body: ActiveBody<'expr>,
    caller: ExpressionJobs<'expr>,
    binding_scope_start: Option<usize>,
}

// Keep the driver state on the run so stopping between driver steps retains
// both the pending expression and any open body scopes.
struct ExpressionRun<'expr> {
    stack: Vec<ExpressionActivation<'expr>>,
    root_binding_floor: Option<usize>,
    root_body: Option<BodyJobs<'expr>>,
    jobs: ExpressionJobs<'expr>,
    work: Option<ExpressionWork<'expr>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum NextEvaluation {
    Expression { expression: u64, expected: ExpectedTypePosition },
    Statement,
    ValueBody { expression: u64, body: BodyControlPosition, statement: Option<BodyControlPosition>,
        #[serde(default)] has_scope: bool },
    IntegerProduct { expression: u64, negative: bool, checkpoint: Box<MagnitudeProductCheckpoint> },
    RationalProduct { expression: u64, intent: ExactDisplayIntent, checkpoint: Box<RationalProductCheckpoint>,
        #[serde(default, skip_serializing_if = "Option::is_none")] power: Option<UnitPower> },
}

#[derive(serde::Serialize, serde::Deserialize)]
enum ExpectedTypePosition {
    Infer,
    Sealed(Vec<u8>),
    RuntimeOnly,
}

impl ExpectedTypePosition {
    fn capture(expected: Option<&TypeRef>) -> Self {
        let Some(expected) = expected else { return Self::Infer; };
        let encoded = encode_scope_type(expected).and_then(|value| {
            encode_paused_locals_supply(&[FrameLocalValues::from([("type".into(), value)])])
        });
        encoded.map_or(Self::RuntimeOnly, Self::Sealed)
    }

    fn resolve(&self) -> Option<Option<TypeRef>> {
        match self {
            Self::Infer => Some(None),
            Self::RuntimeOnly => None,
            Self::Sealed(bytes) => {
                let [frame] = <[FrameLocalValues; 1]>::try_from(
                    check_paused_locals_supply(bytes, &Sha256::digest(bytes).into(), 1).ok()?,
                ).ok()?;
                if frame.len() != 1 { return None; }
                decode_scope_type(frame.get("type")?).ok().map(Some)
            }
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
enum ActivationOwner {
    Seed(u64),
    Effect,
    Anonymous { tail: Option<u64> },
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ActivationPosition {
    owner: ActivationOwner,
    body: BodyControlPosition,
    return_to: Option<u64>,
    caller_jobs: u64,
    seed_scope: Option<OpenSeedPosition>,
    #[serde(default)]
    effect_scope: Option<bool>,
    #[serde(default)]
    anonymous_scope: Option<OpenAnonymousPosition>,
    #[serde(default)]
    binding_scope_start: Option<usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct EvaluationPosition {
    next: NextEvaluation,
    #[serde(default)]
    root_binding_floor: Option<usize>,
    root: Option<BodyControlPosition>,
    activations: Vec<ActivationPosition>,
    current_jobs: u64,
    pipes: Vec<PipePosition>,
    pending_value_bodies: Vec<PendingValueBodyPosition>,
    selections: Vec<PendingSelectionPosition>,
    arithmetic: Vec<ArithmeticPosition>,
    operands: Vec<OperandPosition>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ArithmeticPosition {
    frame: usize,
    job: usize,
    expression: u64,
    phase: ArithmeticPhase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    producer: Option<StorageProducer>,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum ArithmeticPhase {
    Left(ExpectedTypePosition),
    Right,
    NumberConversion,
    CallReturned { refresh: Option<CallRefreshPosition> },
    BlockReturned,
    SelectionTarget,
    CollectionTransform,
    WidenInteger,
    ChoiceCondition,
    ChoiceValue,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CallRefreshPosition {
    resources: Vec<String>,
    location: Option<(String, u32, Option<u32>, u32, Option<u32>)>,
}

impl CallRefreshPosition {
    fn capture(resources: &[String], location: Option<&SourceSpan>) -> Self {
        Self {
            resources: resources.to_vec(),
            location: location.map(|span| (span.file.clone(), span.start_line, span.start_col, span.end_line, span.end_col)),
        }
    }

    fn restore(&self) -> (Vec<String>, Option<SourceSpan>) {
        (self.resources.clone(), self.location.as_ref().map(|(file, start_line, start_col, end_line, end_col)| SourceSpan {
            file: file.clone(), start_line: *start_line, start_col: *start_col, end_line: *end_line, end_col: *end_col,
        }))
    }
}

struct ReboundArithmetic<'expr> {
    frame: usize,
    job: usize,
    state: ReboundArithmeticState<'expr>,
}

enum ReboundArithmeticState<'expr> {
    Ready(PendingExpression<'expr>),
    NeedsLeft(InfixOperation<'expr>, Option<StorageProducer>),
}

impl ArithmeticPosition {
    fn resolve<'expr>(&self, source: &super::slice_source::SliceSource<'expr>) -> Option<ReboundArithmetic<'expr>> {
        let expression = source.expression(self.expression)?;
        if self.producer.is_some() && !matches!(self.phase, ArithmeticPhase::Right) { return None; }
        let state = match (&self.phase, &expression.kind) {
            (ArithmeticPhase::Left(right_expected), ExprKind::Infix { left, op, right }) => {
                let operation = InfixOperation { expression, left, operator: op, right };
                ReboundArithmeticState::Ready(PendingExpression::Left { operation, right_expected: right_expected.resolve()? })
            }
            (ArithmeticPhase::Right, ExprKind::Infix { left, op, right }) =>
                ReboundArithmeticState::NeedsLeft(InfixOperation { expression, left, operator: op, right }, self.producer.clone()),
            (ArithmeticPhase::NumberConversion, ExprKind::Call { func, args }) => {
                let binary64 = func == ddonirang_lang::ast::BINARY64_CONVERSION_FORM;
                if args.len() != 1 || !(binary64 || matches!(func.as_str(), ddonirang_lang::ast::RATIONAL_CONVERSION_FORM | ddonirang_lang::ast::INTEGER_CONVERSION_FORM | ddonirang_lang::ast::EXACT_SQRT_FORM)) {
                    return None;
                }
                ReboundArithmeticState::Ready(PendingExpression::NumberConversion { expression, binary64 })
            }
            (ArithmeticPhase::CallReturned { refresh }, ExprKind::Call { .. }) =>
                ReboundArithmeticState::Ready(PendingExpression::CallReturned {
                    expression, refresh: refresh.as_ref().map(CallRefreshPosition::restore),
                }),
            (ArithmeticPhase::BlockReturned, ExprKind::FunctionBlock { .. }
                | ExprKind::Eval { mode: ddonirang_lang::ThunkEvalMode::Do, .. }) =>
                ReboundArithmeticState::Ready(PendingExpression::BlockReturned { expression }),
            (ArithmeticPhase::SelectionTarget, ExprKind::MultiAxisSelection(selection)) if !selection.writable =>
                ReboundArithmeticState::Ready(PendingExpression::SelectionTarget {
                    expression, selectors: &selection.selectors,
                }),
            (ArithmeticPhase::CollectionTransform, ExprKind::Call { args, .. }) => {
                let [input, target] = args.as_slice() else { return None; };
                let ExprKind::Var(name) = &target.expr.kind else { return None; };
                if input.resolved_pin.as_deref() != Some("차림")
                    || target.resolved_pin.as_deref() != Some("바꿀셈씨")
                    || args.iter().any(|arg| arg.josa.is_some()) { return None; }
                ReboundArithmeticState::Ready(PendingExpression::CollectionTransform {
                    expression, input: &input.expr, name,
                })
            }
            (ArithmeticPhase::WidenInteger, _) =>
                ReboundArithmeticState::Ready(PendingExpression::WidenInteger { expression }),
            (ArithmeticPhase::ChoiceCondition, ExprKind::Choice { .. }) =>
                ReboundArithmeticState::Ready(PendingExpression::ChoiceCondition { expression }),
            (ArithmeticPhase::ChoiceValue, ExprKind::Choice { .. }) =>
                ReboundArithmeticState::Ready(PendingExpression::ChoiceValue { expression }),
            _ => return None,
        };
        Some(ReboundArithmetic { frame: self.frame, job: self.job, state })
    }
}

// Evaluated children are stored separately from their source positions. A
// continuation restores the already evaluated prefix and the next child,
// never replays argument admission or the earlier children.
#[derive(serde::Serialize, serde::Deserialize)]
struct OperandPosition {
    frame: usize,
    job: usize,
    expression: NodeId,
    kind: OperandPositionKind,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum OperandPositionKind {
    Call { slot: usize, remaining: Vec<usize>, expected: Vec<ExpectedTypePosition>, pinned: Option<NodeId>, generic: Option<NodeId>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        producers: Vec<(usize, StorageProducer)> },
    Builtin { slot: usize, remaining: Vec<usize>, source_reference: Option<super::source_snapshot_calls::PendingSnapshotReference> },
    Aggregate { remaining: usize, key: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        producers: Vec<(usize, StorageProducer)> },
    Progression { remaining: usize, values: Vec<(Option<String>, i64)> },
    Sum { slot: usize, remaining: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        producers: Vec<(usize, StorageProducer)> },
    Product { slot: usize, remaining: usize,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        producers: Vec<(usize, StorageProducer)> },
    Bar { index: usize, unit: Option<String>, title: Option<String> },
    ResultTableTime,
    XyDisplay,
    MagnifierTarget,
    MagnifierTime,
}

struct ReboundOperand<'expr> {
    frame: usize,
    job: usize,
    expression: &'expr Expr,
    kind: ReboundOperandKind,
}

enum ReboundOperandKind {
    Call { slot: usize, remaining: Vec<usize>, expected: Vec<TypeRef>, pinned: Option<NodeId>, generic: Option<NodeId>, producers: Vec<(usize, StorageProducer)> },
    Builtin { slot: usize, remaining: Vec<usize>, source_reference: Option<super::source_snapshot_calls::PendingSnapshotReference> },
    Aggregate { remaining: usize, key: Option<String>, producers: Vec<(usize, StorageProducer)> },
    Progression { remaining: usize, values: Vec<(Option<String>, i64)> },
    Sum { slot: usize, remaining: usize,
        producers: Vec<(usize, StorageProducer)> },
    Product { slot: usize, remaining: usize,
        producers: Vec<(usize, StorageProducer)> },
    Bar { index: usize, unit: Option<String>, title: Option<String> },
    ResultTableTime,
    XyDisplay,
    MagnifierTarget,
    MagnifierTime,
}

impl OperandPosition {
    fn capture(frame: usize, job: usize, pending: &PendingExpression<'_>) -> Option<Self> {
        let (expression, kind) = match pending {
            PendingExpression::Argument { call, slot } => (call.expression, OperandPositionKind::Call {
                slot: *slot, remaining: call.order.as_slice().to_vec(),
                expected: call.expected_types.iter().map(|kind| ExpectedTypePosition::capture(Some(kind))).collect(),
                pinned: call.pinned_function.as_ref().map(|binding| binding.definition().id),
                generic: call.generic_application.as_ref().map(|seed| seed.id),
                producers: call.producers.iter().enumerate().filter_map(|(index, producer)|
                    producer.clone().map(|producer| (index, producer))).collect(),
            }),
            PendingExpression::BuiltinArgument { call, slot } => (call.expression, OperandPositionKind::Builtin {
                slot: *slot, remaining: call.order.as_slice().to_vec(), source_reference: call.source_reference,
            }),
            PendingExpression::AggregatePayload { expression, aggregate, key, producers } => {
                let remaining = match aggregate.as_ref() {
                    AggregateArguments::List { remaining, .. } | AggregateArguments::Tuple { remaining, .. } => remaining.len(),
                    AggregateArguments::Pack { remaining, .. } | AggregateArguments::Injection { remaining, .. } => remaining.len(),
                };
                (*expression, OperandPositionKind::Aggregate { remaining, key: key.map(str::to_owned), producers: producers.clone() })
            }
            PendingExpression::ProgressionArgument { expression, call, .. } => (*expression,
                OperandPositionKind::Progression {
                    remaining: call.remaining.len(),
                    values: call.values.iter().map(|(pin, value)| (pin.map(str::to_owned), *value)).collect(),
                }),
            PendingExpression::SumPayload { sum, slot } => (sum.expression, OperandPositionKind::Sum {
                slot: *slot, remaining: sum.remaining.len(), producers: sum.producers.clone(),
            }),
            PendingExpression::ProductField { product, slot } => (product.expression, OperandPositionKind::Product {
                slot: *slot, remaining: product.remaining.len(), producers: product.producers.clone(),
            }),
            PendingExpression::BarArgument { call, index } => (call.expression, OperandPositionKind::Bar {
                index: *index, unit: call.unit.clone(), title: call.title.clone(),
            }),
            PendingExpression::ResultTableTime { expression, .. } => (*expression, OperandPositionKind::ResultTableTime),
            PendingExpression::XyDisplay { expression, .. } => (*expression, OperandPositionKind::XyDisplay),
            PendingExpression::MagnifierTarget(call) => (call.expression, OperandPositionKind::MagnifierTarget),
            PendingExpression::MagnifierTime { expression, .. } => (*expression, OperandPositionKind::MagnifierTime),
            _ => return None,
        };
        Some(Self { frame, job, expression: expression.id, kind })
    }

    fn resolve<'expr>(&self, source: &super::slice_source::SliceSource<'expr>) -> Option<ReboundOperand<'expr>> {
        let expression = source.expression(self.expression)?;
        let kind = match (&self.kind, &expression.kind) {
            (OperandPositionKind::Call { slot, remaining, expected, pinned, generic, producers }, ExprKind::Call { args, .. })
                if expected.len() == args.len() && *slot < args.len() => ReboundOperandKind::Call {
                    slot: *slot, remaining: remaining.clone(),
                    expected: expected.iter().map(|kind| kind.resolve().flatten()).collect::<Option<_>>()?,
                    pinned: *pinned, generic: *generic, producers: producers.clone(),
                },
            (OperandPositionKind::Builtin { slot, remaining, source_reference }, ExprKind::Call { func, .. })
                if named_builtin_argument_pins(func).is_some_and(|pins| *slot < pins.len()) =>
                ReboundOperandKind::Builtin { slot: *slot, remaining: remaining.clone(), source_reference: *source_reference },
            (OperandPositionKind::Aggregate { remaining, key, producers }, ExprKind::CollectionConstructor { .. } | ExprKind::TupleConstructor { .. }
                | ExprKind::Pack { .. } | ExprKind::TemplateRender { .. } | ExprKind::FormulaEval { .. }) =>
                ReboundOperandKind::Aggregate { remaining: *remaining, key: key.clone(), producers: producers.clone() },
            (OperandPositionKind::Progression { remaining, values }, ExprKind::Call { func, args })
                if func == ddonirang_lang::ast::PROGRESSION_RANGE_FORM && *remaining < args.len() =>
                    ReboundOperandKind::Progression { remaining: *remaining, values: values.clone() },
            (OperandPositionKind::Sum { slot, remaining, producers }, ExprKind::SumBranchValue { payload, .. })
                if *remaining < payload.len() => ReboundOperandKind::Sum { slot: *slot, remaining: *remaining, producers: producers.clone() },
            (OperandPositionKind::Product { slot, remaining, producers }, ExprKind::ProductConstruction { fields, .. })
                if *remaining < fields.len() => ReboundOperandKind::Product { slot: *slot, remaining: *remaining, producers: producers.clone() },
            (OperandPositionKind::Bar { index, unit, title }, ExprKind::Call { func, args })
                if func == "표준보기.막대" && *index < args.len() =>
                    ReboundOperandKind::Bar { index: *index, unit: unit.clone(), title: title.clone() },
            (OperandPositionKind::ResultTableTime, ExprKind::Call { func, .. }) if func == "표준보기.결과표" =>
                ReboundOperandKind::ResultTableTime,
            (OperandPositionKind::XyDisplay, ExprKind::Call { func, .. })
                if matches!(func.as_str(), "표준보기.흩어진점" | "표준보기.시간선") =>
                    ReboundOperandKind::XyDisplay,
            (OperandPositionKind::MagnifierTarget, ExprKind::Call { func, .. }) if func == "표준보개.돋" =>
                ReboundOperandKind::MagnifierTarget,
            (OperandPositionKind::MagnifierTime, ExprKind::Call { func, .. }) if func == "표준보개.돋" =>
                ReboundOperandKind::MagnifierTime,
            _ => return None,
        };
        Some(ReboundOperand { frame: self.frame, job: self.job, expression, kind })
    }
}

fn projected_field_producer(
    program: &super::DdnProgram, expression: &Expr, producers: Vec<(usize, StorageProducer)>,
) -> Option<StorageProducer> {
    let fields = &program.numeric_constraint_plan.as_ref()?.field_sources.get(&expression.id)?.fields;
    if fields.is_empty() { return None; }
    let names: Vec<&str> = match &expression.kind {
        ExprKind::SumBranchValue { payload, .. } => payload.iter().map(|arg| arg.pin.as_str()).collect(),
        ExprKind::ProductConstruction { category: None, fields, .. } =>
            fields.iter().map(|arg| arg.resolved_pin.as_deref()).collect::<Option<_>>()?,
        ExprKind::Pack { fields } => fields.iter().map(|(name, _)| name.as_str()).collect(),
        _ => return None,
    };
    let mut children = Vec::with_capacity(producers.len());
    for (index, proof) in producers {
        children.push((names.get(index)?.to_string(), Arc::new(proof)));
    }
    children.sort_by(|left, right| left.0.cmp(&right.0));
    Some(StorageProducer::Fields { fields: expression.id, children })
}

fn verify_completed_producers<'expr>(
    program: &super::DdnProgram,
    children: impl Iterator<Item = &'expr Expr>,
    producers: &[(usize, StorageProducer)],
) -> Result<(), SnapshotFailure> {
    let mut supplied = producers.iter().peekable();
    for (index, expression) in children.enumerate() {
        if supplied.peek().is_some_and(|(child, _)| *child == index) {
            let (_, producer) = supplied.next().ok_or(SnapshotFailure::CustodyConflict)?;
            if (producer.source() != expression.id && !matches!(expression.kind, ExprKind::Var(_)))
                || !super::evaluation_context::storage_producer_valid(program, producer) {
                return Err(SnapshotFailure::CustodyConflict);
            }
        }
    }
    if supplied.next().is_some() { return Err(SnapshotFailure::CustodyConflict); }
    Ok(())
}

fn evaluated_argument_prefix(
    program: &super::DdnProgram, expression: &Expr, args: &[ddonirang_lang::ast::ArgBinding], remaining: &[usize], named_builtin: bool,
) -> Result<Vec<usize>, SnapshotFailure> {
    let order = if named_builtin || program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
        program.program.origin.argument_evaluation_order(expression.id, args).map_err(|_| SnapshotFailure::CustodyConflict)?
    } else { (0..args.len()).collect() };
    let count = order.len().checked_sub(remaining.len()).ok_or(SnapshotFailure::CustodyConflict)?;
    if count == 0 || order.get(count..) != Some(remaining) { return Err(SnapshotFailure::CustodyConflict); }
    Ok(order[..count].to_vec())
}

fn restore_argument_values(
    frame: &mut FrameLocalValues, prefix: &str, count: usize, evaluated: &[usize], value_source: PausedViewSource<'_>,
) -> Result<Vec<Option<Value>>, SnapshotFailure> {
    let mut values = vec![None; count];
    for slot in evaluated {
        let value = values.get_mut(*slot).ok_or(SnapshotFailure::CustodyConflict)?;
        if value.is_some() { return Err(SnapshotFailure::CustodyConflict); }
        *value = Some(value_source.restore(&frame.remove(&format!("{prefix}/{slot}")).ok_or(SnapshotFailure::CustodyConflict)?)?);
    }
    Ok(values)
}

fn restore_named_operand_values<'expr>(
    frame: &mut FrameLocalValues, key: &str, pins: impl Iterator<Item = &'expr str>, value_source: PausedViewSource<'_>,
) -> Result<BTreeMap<String, Value>, SnapshotFailure> {
    let mut values = BTreeMap::new();
    for pin in pins {
        let resource = frame.remove(&format!("{key}/{pin}")).ok_or(SnapshotFailure::CustodyConflict)?;
        if values.insert(pin.to_owned(), value_source.restore(&resource)?).is_some() {
            return Err(SnapshotFailure::CustodyConflict);
        }
    }
    Ok(values)
}

fn root_sum_branches<'program>(program: &'program super::DdnProgram, owner: &str) -> Option<&'program [ddonirang_lang::ast::SumBranchDecl]> {
    program.program.root_stmts.iter().rev().find_map(|statement| match statement {
        Stmt::SumDefinition { name, branches, .. } if name == owner => Some(branches.as_slice()),
        _ => None,
    })
}

fn static_sum_definitions_match(program: &super::DdnProgram, definitions: &HashMap<String, Vec<ddonirang_lang::ast::SumBranchDecl>>) -> bool {
    let root_names = program.program.root_stmts.iter().filter_map(|statement| match statement {
        Stmt::SumDefinition { name, .. } => Some(name), _ => None,
    }).collect::<std::collections::BTreeSet<_>>();
    definitions.len() == root_names.len() && definitions.iter().all(|(name, branches)| {
        root_sum_branches(program, name).is_some_and(|root| root.len() == branches.len()
            && root.iter().zip(branches).all(|(source, active)| source.id == active.id
                && source.name == active.name && source.payload.len() == active.payload.len()
                && source.payload.iter().zip(&active.payload).all(|(source, active)|
                    source.binder == active.binder && source.type_ref == active.type_ref)))
    })
}

impl<'expr> ReboundOperand<'expr> {
    // Bind the evaluated prefix to the same original child nodes used to
    // reconstruct the operation. Argument order is source order, even for
    // named builtins whose stored slots follow the canonical pin list.
    fn source_value_owners(&self, program: &super::DdnProgram) -> Result<Vec<(String, &'expr Expr)>, SnapshotFailure> {
        let expression = self.expression;
        let conflict = SnapshotFailure::CustodyConflict;
        let prior_count = |count: usize, remaining: usize| count.checked_sub(remaining).and_then(|after| after.checked_sub(1)).ok_or(conflict);
        let mut owners = Vec::new();
        match (&self.kind, &expression.kind) {
            (ReboundOperandKind::Call { slot, remaining, .. }, ExprKind::Call { args, .. }) => {
                let prefix = evaluated_argument_prefix(program, expression, args, remaining, false)?;
                let (current, evaluated) = prefix.split_last().ok_or(conflict)?;
                if current != slot { return Err(conflict); }
                let key = format!("{}/call/{}/{slot}/{remaining:?}", self.job, expression.id);
                for index in evaluated {
                    owners.push((format!("{key}/{index}"), &args.get(*index).ok_or(conflict)?.expr));
                }
            }
            (ReboundOperandKind::Builtin { slot, remaining, .. }, ExprKind::Call { func, args }) => {
                let pins = named_builtin_argument_pins(func).ok_or(conflict)?;
                let prefix = evaluated_argument_prefix(program, expression, args, remaining, true)?;
                let (current, evaluated) = prefix.split_last().ok_or(conflict)?;
                if builtin_argument_slot(func, pins, args, *current) != Some(*slot) { return Err(conflict); }
                let key = format!("{}/builtin/{}/{slot}/{remaining:?}", self.job, expression.id);
                for index in evaluated {
                    let pin = builtin_argument_slot(func, pins, args, *index).ok_or(conflict)?;
                    owners.push((format!("{key}/{pin}"), &args.get(*index).ok_or(conflict)?.expr));
                }
            }
            (ReboundOperandKind::Aggregate { remaining, key, .. }, ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements }) => {
                let prior = prior_count(elements.len(), *remaining)?;
                if key.is_some() { return Err(conflict); }
                let owner = format!("{}/aggregate/{}/{:?}/{remaining}", self.job, expression.id, key.as_deref());
                owners.extend(elements[..prior].iter().enumerate().map(|(index, child)| (format!("{owner}/{index}"), child)));
            }
            (ReboundOperandKind::Aggregate { remaining, key, .. }, ExprKind::Pack { fields } | ExprKind::TemplateRender { inject: fields, .. } | ExprKind::FormulaEval { inject: fields, .. }) => {
                let prior = prior_count(fields.len(), *remaining)?;
                if key.as_deref() != Some(fields[prior].0.as_str()) { return Err(conflict); }
                let owner = format!("{}/aggregate/{}/{:?}/{remaining}", self.job, expression.id, key.as_deref());
                owners.extend(fields[..prior].iter().map(|(name, child)| (format!("{owner}/{name}"), child)));
            }
            (ReboundOperandKind::Sum { slot, remaining, .. }, ExprKind::SumBranchValue { payload, .. }) => {
                let prior = prior_count(payload.len(), *remaining)?;
                let owner = format!("{}/sum/{}/{slot}/{remaining}", self.job, expression.id);
                owners.extend(payload[..prior].iter().map(|arg| (format!("{owner}/{}", arg.pin), &arg.value)));
            }
            (ReboundOperandKind::Product { slot, remaining, .. }, ExprKind::ProductConstruction { fields, .. }) => {
                let prior = prior_count(fields.len(), *remaining)?;
                let owner = format!("{}/product/{}/{slot}/{remaining}", self.job, expression.id);
                for arg in &fields[..prior] {
                    owners.push((format!("{owner}/{}", arg.resolved_pin.as_deref().ok_or(conflict)?), &arg.expr));
                }
            }
            _ => {}
        }
        Ok(owners)
    }

    fn rebuild(self, program: &super::DdnProgram, frame: &mut FrameLocalValues, value_source: PausedViewSource<'_>) -> Result<PendingExpression<'expr>, SnapshotFailure> {
        let expression = self.expression;
        let pending = match self.kind {
            ReboundOperandKind::Bar { index, unit, title } => {
                let ExprKind::Call { args, .. } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let admitted = crate::authored_bogae::bar::resolve_call(
                    crate::numeric_constraint_plan::ObservationSource::Runtime(program), expression, false,
                ).map_err(|_| SnapshotFailure::CustodyConflict)?.ok_or(SnapshotFailure::CustodyConflict)?;
                if index == admitted.columns_index
                    || unit.is_some() != (admitted.unit_index < index)
                    || title.is_some() != (admitted.title_index < index) {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                let mut arguments = args.iter().enumerate();
                arguments.nth(index).ok_or(SnapshotFailure::CustodyConflict)?;
                PendingExpression::BarArgument { call: Box::new(BarArguments {
                    expression, admitted, arguments, unit, title,
                }), index }
            }
            ReboundOperandKind::ResultTableTime => {
                let admitted = resolve_result_table(program, expression, false).map_err(|_| SnapshotFailure::CustodyConflict)?
                    .ok_or(SnapshotFailure::CustodyConflict)?;
                let (time, selection) = admitted.into_parts(&program.program, expression).map_err(|_| SnapshotFailure::CustodyConflict)?;
                time.ok_or(SnapshotFailure::CustodyConflict)?;
                PendingExpression::ResultTableTime { expression, selection: selection.map(Box::new) }
            }
            ReboundOperandKind::XyDisplay => {
                let (selection, display) = crate::authored_bogae::xy::resolve_call(
                    crate::numeric_constraint_plan::ObservationSource::Runtime(program), expression, false,
                ).map_err(|_| SnapshotFailure::CustodyConflict)?.ok_or(SnapshotFailure::CustodyConflict)?;
                let display = display.ok_or(SnapshotFailure::CustodyConflict)?;
                PendingExpression::XyDisplay { expression, display, selection: Box::new(selection) }
            }
            ReboundOperandKind::MagnifierTarget => {
                let (_, call) = resolve_magnifier(program, expression).map_err(|_| SnapshotFailure::CustodyConflict)?;
                PendingExpression::MagnifierTarget(Box::new(call))
            }
            ReboundOperandKind::MagnifierTime => {
                let (_, call) = resolve_magnifier(program, expression).map_err(|_| SnapshotFailure::CustodyConflict)?;
                call.time.ok_or(SnapshotFailure::CustodyConflict)?;
                let key = format!("{}/magnifier/{}", self.job, expression.id);
                let relation = value_source.restore(
                    &frame.remove(&key).ok_or(SnapshotFailure::CustodyConflict)?
                )?;
                let Value::BogaeRelation(ddonirang_lang::runtime::BogaeRelationValue::Magnifier { recipe, time_override, .. }) = &relation
                    else { return Err(SnapshotFailure::CustodyConflict); };
                if recipe != &call.recipe || time_override.is_some() {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                PendingExpression::MagnifierTime { expression, relation: Box::new(relation) }
            }
            ReboundOperandKind::Call { slot, remaining, expected, pinned, generic, producers } => {
                let ExprKind::Call { func, args } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let prefix = evaluated_argument_prefix(program, expression, args, &remaining, false)?;
                let (current, evaluated) = prefix.split_last().ok_or(SnapshotFailure::CustodyConflict)?;
                if *current != slot { return Err(SnapshotFailure::CustodyConflict); }
                let key = format!("{}/call/{}/{slot}/{remaining:?}", self.job, expression.id);
                let values = restore_argument_values(frame, &key, args.len(), evaluated, value_source)?;
                let mut argument_producers = vec![None; args.len()];
                for (index, producer) in producers {
                    if !evaluated.contains(&index)
                        || (producer.source() != args[index].expr.id && !matches!(args[index].expr.kind, ExprKind::Var(_)))
                        || !super::evaluation_context::storage_producer_valid(program, &producer)
                        || argument_producers[index].replace(producer).is_some() {
                        return Err(SnapshotFailure::CustodyConflict);
                    }
                }
                let plan = program.numeric_constraint_plan.as_ref();
                let pinned_function = plan.and_then(|plan| plan.source_calls.get(&expression.id))
                    .filter(|binding| binding.definition().params.iter().any(|pin| matches!(pin.type_ref, TypeRef::Function { .. }))).cloned();
                let generic_application = plan.and_then(|plan| plan.generic_calls.get(&expression.id)).cloned();
                if let Some(binding) = static_ordinary_overload_call(program, expression.id, func) {
                    if binding.verify(expression).is_err()
                        || expected != CallArguments::expected_types(args, Some(&binding.definition().params)) {
                        return Err(SnapshotFailure::CustodyConflict);
                    }
                }
                if pinned != pinned_function.as_ref().map(|binding| binding.definition().id)
                    || generic != generic_application.as_ref().map(|seed| seed.id)
                    || pinned_function.as_ref().is_some_and(|binding| binding.verify(expression).is_err()) {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                PendingExpression::Argument { call: Box::new(CallArguments { expression, arguments: args, name: func,
                    order: remaining.into_iter(), values, producers: argument_producers, expected_types: expected, pinned_function, generic_application }), slot }
            }
            ReboundOperandKind::Builtin { slot, remaining, source_reference } => {
                let ExprKind::Call { func, args } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let pins = named_builtin_argument_pins(func).ok_or(SnapshotFailure::CustodyConflict)?;
                let prefix = evaluated_argument_prefix(program, expression, args, &remaining, true)?;
                let positions = prefix.iter().map(|index| builtin_argument_slot(func, pins, args, *index))
                    .collect::<Option<Vec<_>>>().ok_or(SnapshotFailure::CustodyConflict)?;
                let (current, evaluated) = positions.split_last().ok_or(SnapshotFailure::CustodyConflict)?;
                if *current != slot || evaluated.contains(&slot) { return Err(SnapshotFailure::CustodyConflict); }
                let key = format!("{}/builtin/{}/{slot}/{remaining:?}", self.job, expression.id);
                let values = restore_argument_values(frame, &key, pins.len(), evaluated, value_source)?;
                if let Some(reference) = source_reference {
                    if ddonirang_lang::stdlib::source_snapshot::resolve(func).is_none()
                        || !evaluated.contains(&0) || !matches!(values.first(), Some(Some(Value::None)))
                        || !reference.verify(program) {
                        return Err(SnapshotFailure::CustodyConflict);
                    }
                }
                PendingExpression::BuiltinArgument { call: Box::new(BuiltinArguments { expression, arguments: args, name: func,
                    pins, order: remaining.into_iter(), values, source_reference }), slot }
            }
            ReboundOperandKind::Aggregate { remaining, key, producers } => {
                let owner = format!("{}/aggregate/{}/{:?}", self.job, expression.id, key.as_deref());
                let (mut aggregate, prior, current_key) = match &expression.kind {
                    ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => {
                        let after = elements.len().checked_sub(remaining).filter(|after| *after > 0).ok_or(SnapshotFailure::CustodyConflict)?;
                        let tail = elements.get(after..).ok_or(SnapshotFailure::CustodyConflict)?.iter();
                        let aggregate = if matches!(&expression.kind, ExprKind::CollectionConstructor { .. }) {
                            AggregateArguments::List { remaining: tail, values: Vec::new(), element_type: None }
                        } else { AggregateArguments::Tuple { remaining: tail, values: Vec::new() } };
                        (aggregate, vec![None; after - 1], None)
                    }
                    ExprKind::Pack { fields } | ExprKind::TemplateRender { inject: fields, .. } | ExprKind::FormulaEval { inject: fields, .. } => {
                        let after = fields.len().checked_sub(remaining).filter(|after| *after > 0).ok_or(SnapshotFailure::CustodyConflict)?;
                        let tail = fields.get(after..).ok_or(SnapshotFailure::CustodyConflict)?.iter();
                        let aggregate = if matches!(&expression.kind, ExprKind::Pack { .. }) {
                            AggregateArguments::Pack { remaining: tail, values: BTreeMap::new() }
                        } else { AggregateArguments::Injection { remaining: tail, values: BTreeMap::new() } };
                        let keys = fields[..after].iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>();
                        if keys.iter().copied().collect::<std::collections::BTreeSet<_>>().len() != keys.len() { return Err(SnapshotFailure::CustodyConflict); }
                        let current = Some(keys[after - 1]);
                        (aggregate, keys[..after-1].iter().copied().map(Some).collect(), current)
                    }
                    _ => return Err(SnapshotFailure::InvalidInput),
                };
                if current_key != key.as_deref() { return Err(SnapshotFailure::CustodyConflict); }
                if !producers.is_empty() {
                    match &expression.kind {
                        ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } =>
                            verify_completed_producers(program, elements.iter().take(prior.len()), &producers)?,
                        ExprKind::Pack { fields } =>
                            verify_completed_producers(program, fields.iter().take(prior.len()).map(|(_, expr)| expr), &producers)?,
                        _ => return Err(SnapshotFailure::CustodyConflict),
                    }
                }
                let scene_pair = program.numeric_constraint_plan.as_ref()
                    .is_some_and(|plan| plan.scene_pairs.contains(&expression.id));
                for (index, key) in prior.into_iter().enumerate() {
                    let slot = key.map_or_else(|| index.to_string(), str::to_owned);
                    let value = value_source.restore(&frame.remove(&format!("{owner}/{remaining}/{slot}")).ok_or(SnapshotFailure::CustodyConflict)?)?;
                    aggregate.push(key, value, scene_pair).map_err(|_| SnapshotFailure::CustodyConflict)?;
                }
                PendingExpression::AggregatePayload { expression, aggregate: Box::new(aggregate), key: current_key, producers }
            }
            ReboundOperandKind::Progression { remaining, values } => {
                let ExprKind::Call { args, .. } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let after = args.len().checked_sub(remaining).filter(|count| *count > 0)
                    .ok_or(SnapshotFailure::CustodyConflict)?;
                let (current, prior) = args[..after].split_last().ok_or(SnapshotFailure::CustodyConflict)?;
                let pins = prior.iter().map(|argument| argument.resolved_pin.as_deref())
                    .collect::<std::collections::BTreeSet<_>>();
                let supplied = values.iter().map(|(pin, value)| (pin.as_deref(), *value)).collect::<BTreeMap<_, _>>();
                if supplied.len() != values.len() || !pins.iter().copied().eq(supplied.keys().copied()) {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                let values = pins.into_iter().map(|pin| (pin, supplied[&pin])).collect();
                PendingExpression::ProgressionArgument { expression, pin: current.resolved_pin.as_deref(),
                    call: Box::new(ProgressionArguments { remaining: args[after..].iter(), values }) }
            }
            ReboundOperandKind::Sum { slot, remaining, producers } => {
                let ExprKind::SumBranchValue { owner, applied_owner, branch, payload } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let schema = if let Some(kind) = applied_owner {
                    let resolved = ddonirang_lang::sum_owner::resolve_applied_sum_owner(kind, expression.span)
                        .map_err(|_| SnapshotFailure::CustodyConflict)?;
                    if &resolved.key != owner { return Err(SnapshotFailure::CustodyConflict); }
                    resolved.branches.into_iter().find(|declaration| &declaration.name == branch).map(|declaration| declaration.payload)
                } else {
                    root_sum_branches(program, owner).and_then(|branches| branches.iter().find(|declaration| &declaration.name == branch))
                        .map(|declaration| declaration.payload.clone())
                }.ok_or(SnapshotFailure::CustodyConflict)?;
                let after = payload.len().checked_sub(remaining).filter(|count| *count > 0).ok_or(SnapshotFailure::CustodyConflict)?;
                let (current, prior) = payload[..after].split_last().ok_or(SnapshotFailure::CustodyConflict)?;
                if schema.len() != payload.len() || schema.get(slot).is_none_or(|field| field.binder != current.pin) {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                let key = format!("{}/sum/{}/{slot}/{remaining}", self.job, expression.id);
                verify_completed_producers(program, prior.iter().map(|argument| &argument.value), &producers)?;
                let values = restore_named_operand_values(frame, &key, prior.iter().map(|argument| argument.pin.as_str()), value_source)?;
                PendingExpression::SumPayload { slot, sum: Box::new(SumArguments { expression, owner, branch,
                    remaining: payload[after..].iter(), schema, values, producers }) }
            }
            ReboundOperandKind::Product { slot, remaining, producers } => {
                let ExprKind::ProductConstruction { owner, definition, fields, category } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let registered = if category.is_some() {
                    Some(program.nominal_constructors.get(definition).filter(|resolved| resolved.category != 1)
                        .cloned().ok_or(SnapshotFailure::CustodyConflict)?)
                } else { None };
                let schema = program.products.get(owner).filter(|schema| schema.id == *definition).ok_or(SnapshotFailure::CustodyConflict)?;
                let after = fields.len().checked_sub(remaining).filter(|count| *count > 0).ok_or(SnapshotFailure::CustodyConflict)?;
                let (current, prior) = fields[..after].split_last().ok_or(SnapshotFailure::CustodyConflict)?;
                if schema.params.len() != fields.len() || schema.params.get(slot).is_none_or(|field| Some(field.pin_name.as_str()) != current.resolved_pin.as_deref()) {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                let key = format!("{}/product/{}/{slot}/{remaining}", self.job, expression.id);
                let pins = prior.iter().map(|argument| argument.resolved_pin.as_deref()).collect::<Option<Vec<_>>>().ok_or(SnapshotFailure::CustodyConflict)?;
                verify_completed_producers(program, prior.iter().map(|argument| &argument.expr), &producers)?;
                let values = restore_named_operand_values(frame, &key, pins.into_iter(), value_source)?;
                PendingExpression::ProductField { slot, product: Box::new(ProductArguments { expression, owner,
                    registered, params: schema.params.clone(), remaining: fields[after..].iter(), values, producers }) }
            }
        };
        Ok(pending)
    }
}

fn infix_left_key(job: usize, expression: u64) -> String {
    format!("{job}/infix/{expression}")
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PipePosition {
    frame: usize,
    job: usize,
    expression: u64,
    remaining: Vec<u64>,
    flow_slot: usize,
    #[serde(default)]
    last_value_source: Option<NodeId>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PendingValueBodyPosition {
    frame: usize,
    job: usize,
    expression: u64,
    body: BodyControlPosition,
    statement: Option<BodyControlPosition>,
    request_statement: Option<BodyControlPosition>,
    #[serde(default)]
    has_scope: bool,
    #[serde(default)]
    request: Option<BodyRequestPosition>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct PendingSelectionPosition {
    frame: usize,
    job: usize,
    expression: u64,
    selector: SelectionPosition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    producer: Option<StorageProducer>,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum SelectionPosition {
    Single { remaining: Option<u64>, static_index: Option<usize>, evaluated: bool },
    FixedRange { start: u64, end: u64 },
    DynamicRange { remaining: Vec<u64>, evaluated_bounds: usize },
    Axes { remaining: Vec<SelectionAxisPosition>, evaluated: Vec<SelectionAxisPosition> },
}

#[derive(serde::Serialize, serde::Deserialize)]
enum SelectionAxisPosition {
    Expression(u64),
    Index(u64),
    Range { start: u64, end: u64 },
    Full,
}

struct ReboundValueBodyCursors<'expr> {
    body: ReboundBodyCursors<'expr>,
    statement: Option<ReboundBodyCursors<'expr>>,
}

struct ReboundPendingBodyCursors<'expr> {
    frame: usize,
    job: usize,
    expression: &'expr Expr,
    value: ReboundValueBodyCursors<'expr>,
    request_statement: Option<ReboundBodyCursors<'expr>>,
    has_scope: bool,
    request: Option<ReboundBodyRequest<'expr>>,
}

enum ReboundNext<'expr> {
    Expression(&'expr Expr, Option<TypeRef>),
    Statement,
    ValueBody { expression: &'expr Expr, cursors: ReboundValueBodyCursors<'expr>, has_scope: bool },
    IntegerProduct(&'expr Expr, Box<IntegerProduct>),
    RationalProduct(&'expr Expr, Box<ExactRationalProduct>),
}

struct ReboundPipe<'expr> {
    frame: usize,
    job: usize,
    expression: &'expr Expr,
    remaining: std::slice::Iter<'expr, Expr>,
    flow_slot: usize,
    last_value_source: Option<&'expr Expr>,
}

impl PipePosition {
    fn resolve<'expr>(&self, source: &super::slice_source::SliceSource<'expr>) -> Option<ReboundPipe<'expr>> {
        let expression = source.expression(self.expression)?;
        let ExprKind::Pipe { stages } = &expression.kind else { return None; };
        let start = stages.len().checked_sub(self.remaining.len())?;
        let remaining = stages.get(start..)?;
        if start == 0 || !remaining.iter().map(|expr| expr.id).eq(self.remaining.iter().copied()) {
            return None;
        }
        let last_value_source = match self.last_value_source {
            Some(id) => Some(stages[..start - 1].iter().find(|stage| stage.id == id)?),
            None => None,
        };
        Some(ReboundPipe { frame: self.frame, job: self.job, expression, remaining: remaining.iter(), flow_slot: self.flow_slot, last_value_source })
    }
}

struct ReboundSelection<'expr> {
    frame: usize,
    job: usize,
    expression: &'expr Expr,
    evaluation: SelectionEvaluation<'expr>,
    evaluated_bounds: usize,
    target: Option<Value>,
    producer: Option<StorageProducer>,
}

impl PendingSelectionPosition {
    fn resolve<'expr>(&self, source: &super::slice_source::SliceSource<'expr>) -> Option<ReboundSelection<'expr>> {
        let expression = source.expression(self.expression)?;
        let ExprKind::MultiAxisSelection(owner) = &expression.kind else { return None; };
        if owner.writable { return None; }
        let mut evaluation = SelectionEvaluation::new(&IndexedSelectionExpr::Axes(&owner.selectors),source.source_epoch());
        let evaluated_bounds = match (&self.selector, &mut evaluation) {
            (SelectionPosition::Single { remaining: None, static_index, evaluated: false },
             SelectionEvaluation::Single { expression, static_index: canonical_index, .. })
                if *static_index == *canonical_index => {
                    expression.take()?;
                    0
                }
            (SelectionPosition::DynamicRange { remaining: saved, evaluated_bounds },
             SelectionEvaluation::DynamicRange { remaining, .. }) => {
                if saved.len().checked_add(*evaluated_bounds) != Some(1) { return None; }
                for _ in 0..=*evaluated_bounds { remaining.next()?; }
                if !remaining.as_slice().iter().map(|expr| expr.id).eq(saved.iter().copied()) { return None; }
                *evaluated_bounds
            }
            (SelectionPosition::Axes { remaining: saved, evaluated },
             SelectionEvaluation::Axes { remaining, values }) => {
                let waiting = evaluated.len();
                let first_remaining = waiting.checked_add(1)?;
                let suffix = owner.selectors.get(first_remaining..)?;
                if saved.len() != suffix.len()
                    || !matches!(owner.selectors.get(waiting), Some(TensorAxisSelector::Index(_)))
                    || !suffix.iter().zip(saved).all(|(axis, saved)| saved.matches_pending(axis))
                {
                    return None;
                }
                for (axis, saved) in owner.selectors[..waiting].iter().zip(evaluated) {
                    values.push(saved.restore_axis(axis)?);
                }
                *remaining = suffix.iter();
                0
            }
            // A constant range completes without scheduling an operand.
            _ => return None,
        };
        Some(ReboundSelection {
            frame: self.frame, job: self.job, expression, evaluation, evaluated_bounds, target: None, producer: self.producer.clone(),
        })
    }
}

impl SelectionAxisPosition {
    fn matches_pending(&self, axis: &TensorAxisSelector) -> bool {
        match (self, axis) {
            (Self::Expression(id), TensorAxisSelector::Index(expr)) => *id == expr.id,
            (Self::Range { start, end }, TensorAxisSelector::Range { start: a, end: b }) => start == a && end == b,
            (Self::Full, TensorAxisSelector::Full) => true,
            _ => false,
        }
    }

    fn restore_axis(&self, axis: &TensorAxisSelector) -> Option<TensorSelector> {
        match (self, axis) {
            (Self::Index(index), TensorAxisSelector::Index(_)) => Some(TensorSelector::Index(*index)),
            (Self::Range { start, end }, TensorAxisSelector::Range { start: a, end: b }) if start == a && end == b =>
                Some(TensorSelector::Range { start: *start, end: *end }),
            (Self::Full, TensorAxisSelector::Full) => Some(TensorSelector::Full),
            _ => None,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SealedRollbackFrame {
    subject_stage: Option<crate::unit_wire::subject_execution::SealedSubjectStage>,
    start_occurrences: Option<u64>,
    lifecycle_active: (Option<usize>, Option<usize>),
    derived_initialized: bool,
    guard_rejected: bool,
    routes: BTreeMap<String, u64>,
    factor_bits_total: u128,
    factor_bits_min: Option<u64>,
    factor_bits_max: u64,
    bindings: Vec<u8>,
    has_locals: bool,
    #[serde(default)]
    local_binding_floor: Option<usize>,
    staged: Vec<u8>,
    outputs: Vec<u8>,
    lexical: Vec<u8>,
    result_emissions: Vec<u8>,
    #[serde(default)]
    public_observations: Vec<super::PublicObservationEvent>,
}

type PausedEvaluationPosition = (
    EvaluationPosition, bool, usize, Option<BodyRollbackFrames<SealedRollbackFrame>>, Option<Vec<u8>>,
    Option<SealedInvocationStack>, Option<HostEvaluationState>,
);

#[derive(serde::Serialize, serde::Deserialize)]
struct SealedRootStatement {
    id: NodeId,
    snapshot: SealedRollbackFrame,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound(deserialize = "T: serde::Deserialize<'de>"))]
struct PendingValueRollback<T> {
    frame: usize,
    job: usize,
    expression: NodeId,
    body: BodyRollbackFrames<T>,
    request: Option<T>,
    assignment: Option<T>,
}

impl<T> PendingValueRollback<T> {
    fn try_map<U, E>(self, mut convert: impl FnMut(T) -> Result<U, E>) -> Result<PendingValueRollback<U>, E> {
        Ok(PendingValueRollback {
            frame: self.frame, job: self.job, expression: self.expression,
            body: self.body.try_map(&mut convert)?,
            request: self.request.map(&mut convert).transpose()?,
            assignment: self.assignment.map(convert).transpose()?,
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HostEvaluationState {
    subject_stage: Option<crate::unit_wire::subject_execution::SealedSubjectStage>,
    root_statement: Option<SealedRootStatement>,
    #[serde(default)]
    value_body_rollback: Option<BodyRollbackFrames<SealedRollbackFrame>>,
    #[serde(default)]
    pending_value_rollbacks: Vec<PendingValueRollback<SealedRollbackFrame>>,
    invocation_ordinal: u64,
    lambda_next_id: u64,
    source_root_values: Vec<u8>,
    rng_state: u64,
    input_reads: std::collections::BTreeSet<String>,
    pending_declarations: std::collections::BTreeSet<String>,
    root_program_active: bool,
    start_occurrences: Option<u64>,
    lifecycle_active: (Option<usize>, Option<usize>),
    derived_initialized: bool,
    guard_rejected: bool,
    factor_route_counts: BTreeMap<String, u64>,
    factor_bits_total: u128,
    factor_bits_min: Option<u64>,
    factor_bits_max: u64,
    #[serde(default)]
    public_observations: Vec<super::PublicObservationEvent>,
}

// A paused ordinary VM may carry entry-time values in memory. These are
// deliberately outside the packet. Export must reject such a pause.
pub(super) struct LiveBodyPromises {
    root: Option<super::statement_execution::LivePromises>,
    activations: Vec<Option<super::statement_execution::LivePromises>>,
}

impl LiveBodyPromises {
    fn capture(run: &ExpressionRun<'_>) -> Option<Self> {
        let root = run.root_body.as_ref().and_then(BodyJobs::live_promises);
        let activations: Vec<_> = run.stack.iter().map(|activation| match &activation.body {
            ActiveBody::Seed(frame) => frame.jobs.live_promises(),
            ActiveBody::Effect(frame) => frame.jobs.live_promises(),
            ActiveBody::Anonymous(frame) => frame.jobs.live_promises(),
        }).collect();
        if root.is_none() && activations.iter().all(Option::is_none) { return None; }
        Some(Self { root, activations })
    }

    fn restore(&self, cursors: &mut ReboundEvaluationCursors<'_>) -> Option<()> {
        if self.activations.len() != cursors.activations.len() { return None; }
        if let Some(root) = &self.root {
            cursors.root.as_mut()?.restore_live_promises(root)?;
        }
        for (saved, cursor) in self.activations.iter().zip(&mut cursors.activations) {
            if let Some(saved) = saved { cursor.restore_live_promises(saved)?; }
        }
        Some(())
    }
}

pub(super) struct SealedEvaluatorPause {
    pub(super) live_promises: Option<LiveBodyPromises>,
    pub(super) bytes: Vec<u8>,
    pub(super) seal: [u8; 32],
    pub(super) depth: u64,
}

pub(super) enum SeedSliceOutcome {
    Complete,
    Paused(SealedEvaluatorPause),
}

enum HostEvaluationStep {
    Progress(ExpressionRunProgress),
    RetainedPause,
    SealedPause(SealedEvaluatorPause),
    CapsuleTooLarge(usize),
}

fn ordinary_capsule_size_error(actual: usize) -> EvalError {
    EvalError::Lifecycle { code: "E_WORK_SLICE_RESUME_STATE", message: format!(
        "이어가기 자료 전체 크기 {actual}바이트가 {}바이트 한도를 넘었습니다", crate::logical_input_tape::ORDINARY_CAPSULE_LIMIT) }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SealedInvocationStack {
    rollbacks: Vec<BodyRollbackFrames<SealedRollbackFrame>>,
    current_seed: Option<String>,
    active_callable: Option<String>,
    current_owner: Option<String>,
    invocation_ordinal: u64,
    places: Vec<SealedResultPlace>,
    #[serde(default)]
    anonymous_places: Vec<(usize, Vec<SealedResultPlace>)>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SealedResultPlace {
    #[serde(default)]
    definition_id: Option<NodeId>,
    canonical_name: String,
    identity: String,
    kind: ExpectedTypePosition,
    value: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    producer: Option<StorageProducer>,
}

pub(super) fn declared_paused_integer_positions(program: &super::DdnProgram, saved: &ddonirang_core::platform::ResourceValue, kind: &TypeRef)
    -> std::collections::BTreeSet<usize> {
    let kind = ddonirang_lang::runtime::record_type_identity(kind, &program.record_schemas).ok();
    let result = paused_integer_positions(program, saved, kind.as_ref());
    if let Some(kind) = kind { kind.drop_stack_safe(); }
    result
}

fn lexical_paused_integer_positions(program: &super::DdnProgram, frame: &FrameLocalValues, scopes: &[Rc<super::BindingTypeScope>])
    -> Result<FrameIntegerPositions, SnapshotFailure> {
    let mut roles = FrameIntegerPositions::new();
    for (name, saved) in frame {
        let leaves = match scopes.iter().rev().find(|scope| scope.contains_key(name)) {
            Some(scope) => super::evaluation_context::binding_paused_integer_positions(program, saved, scope, name)?,
            None => paused_integer_positions(program, saved, None),
        };
        if !leaves.is_empty() { roles.insert(name.clone(), leaves); }
    }
    Ok(roles)
}

// Rollback holds the historical lexical scopes for these values. The floor
// belongs to the source-bound expression/statement frame that owns the
// checkpoint, not the deepest frame currently evaluating a child call.
fn rollback_integer_positions(context: &EvalContext<'_>, rows: &FrameLocalValues, floor: Option<usize>)
    -> Result<FrameIntegerPositions, SnapshotFailure> {
    let Some(floor) = floor else { return lexical_paused_integer_positions(context.program, rows, &[]); };
    let scopes = context.binding_type_scopes.get(floor..).filter(|scopes| !scopes.is_empty()).ok_or(SnapshotFailure::CustodyConflict)?;
    lexical_paused_integer_positions(context.program, rows, scopes)
}

// Captured root values are keyed by the exact declaration node, not by a
// spelling or by whatever type happens to be visible in the current call.
fn source_root_integer_positions(program: &super::DdnProgram, roots: &FrameLocalValues)
    -> Result<FrameIntegerPositions, SnapshotFailure> {
    let mut roles = FrameIntegerPositions::new();
    for (key, saved) in roots {
        let id = key.parse::<NodeId>().ok().filter(|id| id.to_string() == *key).ok_or(SnapshotFailure::InvalidInput)?;
        let binding = program.numeric_constraint_plan.as_ref().and_then(|plan| plan.source_capture_bindings.get(&id))
            .filter(|binding| binding.scope == program.program.id && binding.declaration == id)
            .ok_or(SnapshotFailure::CustodyConflict)?;
        let leaves = declared_paused_integer_positions(program, saved, &binding.kind);
        if !leaves.is_empty() { roles.insert(key.clone(), leaves); }
    }
    Ok(roles)
}

// Result place identity includes the actual source definition, even where
// several definitions share a callable spelling. A runtime-only definition
// must retain its existing carrier unless its checked source is available.
fn result_place_integer_positions(program: Option<&super::DdnProgram>, definition_id: Option<NodeId>, name: &str,
    declared: Option<&TypeRef>, saved: &ddonirang_core::platform::ResourceValue,
    producer: Option<&StorageProducer>) -> Result<FrameIntegerPositions, SnapshotFailure> {
    let mut roles = FrameIntegerPositions::new();
    let (Some(program), Some(id)) = (program, definition_id) else {
        return if producer.is_some() { Err(SnapshotFailure::CustodyConflict) } else { Ok(roles) };
    };
    let mut matches = program.program.items.iter().map(|item| {
        let ddonirang_lang::TopLevelItem::SeedDef(seed) = item;
        seed
    }).filter(|seed| seed.id == id);
    let Some(seed) = matches.next() else {
        return if producer.is_some() { Err(SnapshotFailure::CustodyConflict) } else { Ok(roles) };
    };
    if matches.next().is_some() || seed.canonical_name != name || seed.result_type.as_ref() != declared {
        return Err(SnapshotFailure::CustodyConflict);
    }
    if let Some(kind) = declared {
        let mut leaves = declared_paused_integer_positions(program, saved, kind);
        if let Some(producer) = producer {
            if !matches!(producer, StorageProducer::Result { definition, call: None, .. } if *definition == id)
                || !super::evaluation_context::broad_storage_binding(program, kind) {
                return Err(SnapshotFailure::CustodyConflict);
            }
            leaves.extend(super::evaluation_context::storage_producer_positions(program, saved, producer)?);
        }
        if !leaves.is_empty() { roles.insert("value".into(), leaves); }
    } else if producer.is_some() { return Err(SnapshotFailure::CustodyConflict); }
    Ok(roles)
}

struct RestoredInvocationStack {
    pure_seed_depth: usize,
    rollbacks: Vec<BodyRollbackFrames<EvalFrameSnapshot>>,
    current_seed: Option<String>,
    active_callable: Option<String>,
    current_owner: Option<String>,
    invocation_ordinal: u64,
    places: Vec<CallableResultPlaceFrame>,
    anonymous_places: BTreeMap<usize, Vec<CallableResultPlaceFrame>>,
}

impl RestoredInvocationStack {
    fn install(self, context: &mut EvalContext<'_>) {
        context.current_seed_name = self.current_seed;
        context.pure_seed_depth = self.pure_seed_depth;
        context.active_callable_name = self.active_callable;
        context.current_owner_identity = self.current_owner;
        context.invocation_ordinal = self.invocation_ordinal;
        context.result_place_frames = self.places;
    }
}

struct PausedEvaluationSupply {
    position: Vec<u8>,
    locals: Vec<u8>,
    outputs: Vec<u8>,
    operands: Vec<u8>,
    staged: Vec<u8>,
    lexical: Vec<u8>,
    work: Vec<u8>,
}

impl PausedEvaluationSupply {
    fn parts(&self) -> LiveSliceParts<'_> {
        LiveSliceParts {
            position: &self.position, locals: &self.locals, outputs: &self.outputs,
            operands: &self.operands, staged: &self.staged, lexical: &self.lexical,
        }
    }
}

struct ReboundEvaluationCursors<'expr> {
    next: ReboundNext<'expr>,
    root_binding_floor: Option<usize>,
    root: Option<ReboundBodyCursors<'expr>>,
    activations: Vec<ReboundBodyCursors<'expr>>,
    frames: Option<Vec<ReboundActivation<'expr>>>,
    pending: Vec<ReboundPendingBodyCursors<'expr>>,
    pipes: Vec<ReboundPipe<'expr>>,
    selections: Vec<ReboundSelection<'expr>>,
    arithmetic: Vec<ReboundArithmetic<'expr>>,
    operands: Vec<ReboundOperand<'expr>>,
}

struct ReboundActivation<'expr> {
    kind: ReboundActivationKind<'expr>,
    caller_jobs: u64,
    binding_scope_start: Option<usize>,
}

enum ReboundActivationKind<'expr> {
    Seed { definition: &'expr SeedDef, scope: OpenSeedPosition },
    Effect { has_scope: bool },
    Anonymous { scope: OpenAnonymousPosition, tail: Option<&'expr Expr> },
}

impl ActivationPosition {
    fn resolve<'expr>(&self, source: &super::slice_source::SliceSource<'expr>) -> Option<ReboundActivation<'expr>> {
        let kind = match (&self.owner, &self.seed_scope, self.effect_scope, &self.anonymous_scope) {
            (ActivationOwner::Seed(id), Some(scope), None, None) =>
                ReboundActivationKind::Seed { definition: source.seed(*id)?, scope: scope.clone() },
            (ActivationOwner::Effect, None, Some(has_scope), None) => {
                let expression = source.expression(self.return_to?)?;
                if !matches!(&expression.kind, ExprKind::Eval { mode: ddonirang_lang::ThunkEvalMode::Do, .. }) {
                    return None;
                }
                ReboundActivationKind::Effect { has_scope }
            }
            (ActivationOwner::Anonymous { tail }, None, None, Some(scope)) => {
                let expression = source.expression(self.return_to?)?;
                let ExprKind::FunctionBlock { result, .. } = &expression.kind else { return None; };
                let tail = match tail {
                    Some(id) if result.id == *id => Some(result.as_ref()),
                    Some(_) => return None,
                    None => None,
                };
                ReboundActivationKind::Anonymous { scope: scope.clone(), tail }
            }
            _ => return None,
        };
        Some(ReboundActivation { kind, caller_jobs: self.caller_jobs, binding_scope_start: self.binding_scope_start })
    }
}

fn resolve_optional_body<'expr>(
    position: Option<&BodyControlPosition>, source: &super::slice_source::SliceSource<'expr>,
) -> Option<Option<ReboundBodyCursors<'expr>>> {
    match position {
        Some(position) => Some(Some(position.resolve_cursors(source)?)),
        None => Some(None),
    }
}

impl ReboundValueBodyCursors<'_> {
    fn restore_branch_state(&mut self, frame: &mut FrameLocalValues, prefix: &str, value_source: PausedViewSource<'_>) -> Result<(), SnapshotFailure> {
        self.body.restore_branch_state(frame, prefix, value_source)?;
        if let Some(statement) = &mut self.statement {
            statement.restore_branch_state(frame, &format!("{prefix}statement/"), value_source)?;
        }
        Ok(())
    }
}

impl<'expr> ReboundPendingBodyCursors<'expr> {
    fn can_rebuild<T>(&self, saved: &PendingValueRollback<T>) -> bool {
        self.frame == saved.frame && self.job == saved.job && self.expression.id == saved.expression
            && self.value.statement.is_none() && self.request_statement.is_none()
            && self.value.body.can_rebuild(Some(&saved.body))
            && self.request.as_ref().is_some_and(|request| request.can_rebuild(saved.request.as_ref(), saved.assignment.as_ref()))
    }

    fn rebuild(self, saved: PendingValueRollback<EvalFrameSnapshot>, last: Value) -> Result<PendingExpression<'expr>, SnapshotFailure> {
        if !self.can_rebuild(&saved) { return Err(SnapshotFailure::CustodyConflict); }
        let ExprKind::Eval { mode, .. } = &self.expression.kind else { return Err(SnapshotFailure::InvalidInput); };
        if matches!(mode, ddonirang_lang::ThunkEvalMode::Do) { return Err(SnapshotFailure::InvalidInput); }
        let jobs = self.value.body.rebuild_value(Some(saved.body), last, self.has_scope)?;
        let request = self.request.ok_or(SnapshotFailure::CustodyConflict)?.rebuild(saved.request, saved.assignment)?;
        Ok(PendingExpression::ValueBody { expression: self.expression, mode: *mode, jobs: Box::new(jobs), request })
    }
}

impl<'expr> ReboundEvaluationCursors<'expr> {
    fn source_operand_integer_positions(&self, program: &super::DdnProgram, frames: &[FrameLocalValues])
        -> Result<Vec<FrameIntegerPositions>, SnapshotFailure> {
        let mut roles = vec![FrameIntegerPositions::new(); frames.len()];
        let flow = frames.last().ok_or(SnapshotFailure::CustodyConflict)?;
        for pipe in &self.pipes {
            // The owner is a completed stage, and a source without a value
            // (or a value without a source) is an inconsistent continuation.
            if flow.contains_key(&format!("flow/{}", pipe.flow_slot)) != pipe.last_value_source.is_some() {
                return Err(SnapshotFailure::CustodyConflict);
            }
        }
        let Some(plan) = program.numeric_constraint_plan.as_ref() else { return Ok(roles); };
        let mut mark = |frame: usize, key: String, expr: &Expr, producer: Option<&StorageProducer>| -> Result<(), SnapshotFailure> {
            let supplied = frames.get(frame).ok_or(SnapshotFailure::CustodyConflict)?;
            // A retained continuation may omit source-bound slots. The full
            // reopen path subsequently enforces the complete operand shape.
            let Some(value) = supplied.get(&key) else { return Ok(()); };
            let leaves = if let Some(producer) = producer {
                if producer.source() != expr.id && !matches!(expr.kind, ExprKind::Var(_)) {
                    return Err(SnapshotFailure::CustodyConflict);
                }
                super::evaluation_context::storage_producer_positions(program, value, producer)?
            } else if let Some(kind) = plan.expressions.get(&expr.id) {
                declared_paused_integer_positions(program, value, kind)
            } else { return Ok(()); };
            if !leaves.is_empty() && roles[frame].insert(key, leaves).is_some() {
                return Err(SnapshotFailure::CustodyConflict);
            }
            Ok(())
        };
        for operand in &self.arithmetic {
            if let ReboundArithmeticState::NeedsLeft(operation, producer) = &operand.state {
                mark(operand.frame, infix_left_key(operand.job, operation.expression.id), operation.left, producer.as_ref())?;
            }
        }
        for operand in &self.operands {
            let owners = operand.source_value_owners(program)?;
            if let ReboundOperandKind::Call { producers, .. } = &operand.kind {
                let ExprKind::Call { args, .. } = &operand.expression.kind else { return Err(SnapshotFailure::CustodyConflict); };
                let mut remaining = BTreeMap::new();
                for (index, producer) in producers {
                    let arg = args.get(*index).ok_or(SnapshotFailure::CustodyConflict)?;
                    if remaining.insert(arg.expr.id, producer).is_some()
                        || !owners.iter().any(|(_, expr)| expr.id == arg.expr.id) {
                        return Err(SnapshotFailure::CustodyConflict);
                    }
                }
                for (key, expr) in owners { mark(operand.frame, key, expr, remaining.remove(&expr.id))?; }
            } else if let ReboundOperandKind::Aggregate { producers, .. } | ReboundOperandKind::Sum { producers, .. }
                | ReboundOperandKind::Product { producers, .. } = &operand.kind {
                if !producers.is_empty() {
                    if !matches!(operand.expression.kind, ExprKind::CollectionConstructor { .. } | ExprKind::TupleConstructor { .. }
                        | ExprKind::Pack { .. } | ExprKind::SumBranchValue { .. }
                        | ExprKind::ProductConstruction { category: None, .. }) {
                        return Err(SnapshotFailure::CustodyConflict);
                    }
                    verify_completed_producers(program, owners.iter().map(|(_, expr)| *expr), producers)?;
                }
                let mut proofs = producers.iter().peekable();
                for (index, (key, expr)) in owners.into_iter().enumerate() {
                    let producer = if proofs.peek().is_some_and(|(child, _)| *child == index) {
                        proofs.next().map(|(_, proof)| proof)
                    } else { None };
                    mark(operand.frame, key, expr, producer)?;
                }
            } else {
                for (key, expr) in owners { mark(operand.frame, key, expr, None)?; }
            }
        }
        for selection in &self.selections {
            let ExprKind::MultiAxisSelection(owner) = &selection.expression.kind else { return Err(SnapshotFailure::CustodyConflict); };
            let key = format!("{}/selection/{}", selection.job, selection.expression.id);
            mark(selection.frame, format!("{key}/target"), &owner.target, selection.producer.as_ref())?;
            if let [ddonirang_lang::ast::TensorAxisSelector::Index(index)] = owner.selectors.as_slice() {
                if let ExprKind::Call { func, args } = &index.kind {
                    if func == "표준.범위" && args.len() == 3 {
                        for (bound, arg) in args.iter().take(selection.evaluated_bounds).enumerate() {
                            mark(selection.frame, format!("{key}/bound/{bound}"), &arg.expr, None)?;
                        }
                    }
                }
            }
        }
        for pipe in &self.pipes {
            if let Some(source) = pipe.last_value_source {
                mark(frames.len() - 1, format!("flow/{}", pipe.flow_slot), source, None)?;
            }
        }
        let mut visit = |index: usize, body: &ReboundBodyCursors<'_>, prefix: &str| -> Result<(), SnapshotFailure> {
            let frame = frames.get(index).ok_or(SnapshotFailure::CustodyConflict)?;
            let role = roles.get_mut(index).ok_or(SnapshotFailure::CustodyConflict)?;
            body.source_body_integer_positions(program, prefix, frame, role)
        };
        for (index, body) in self.activations.iter().enumerate() { visit(index, body, "")?; }
        let root_index = self.activations.len() + 1;
        if let Some(root) = &self.root {
            visit(root_index, root, "")?;
        }
        for pending in &self.pending {
            let index = pending.frame;
            let prefix = format!("{}/body/{}/", pending.job, pending.expression.id);
            visit(index, &pending.value.body, &prefix)?;
            if let Some(statement) = &pending.value.statement {
                visit(index, statement, &format!("{prefix}statement/"))?;
            }
            if let Some(request) = &pending.request_statement {
                visit(index, request, &format!("{prefix}request/"))?;
            }
        }
        if let ReboundNext::ValueBody { expression, cursors, .. } = &self.next {
            let index = root_index + usize::from(self.root.is_some());
            let prefix = format!("next/body/{}/", expression.id);
            visit(index, &cursors.body, &prefix)?;
            if let Some(statement) = &cursors.statement {
                visit(index, statement, &format!("{prefix}statement/"))?;
            }
        }
        for (frame, roles) in frames.iter().zip(&mut roles) {
            for (key, saved) in frame {
                // Marked source operands were already scanned with their
                // declared type. Remaining values may contain a function
                // whose own source supplies the capture contract.
                if !roles.contains_key(key) {
                    let leaves = paused_integer_positions(program, saved, None);
                    if !leaves.is_empty() { roles.insert(key.clone(), leaves); }
                }
            }
        }
        Ok(roles)
    }

    fn restore_source_bound_state(
        &mut self, frames: &mut [FrameLocalValues], flow_depth: usize, value_source: PausedViewSource<'_>,
    ) -> Result<(), SnapshotFailure> {
        if self.pipes.iter().any(|pipe| pipe.flow_slot >= flow_depth) {
            return Err(SnapshotFailure::CustodyConflict);
        }
        for job in &mut self.arithmetic {
            if let ReboundArithmeticState::NeedsLeft(operation, ref producer) = job.state {
                let frame = frames.get_mut(job.frame).ok_or(SnapshotFailure::CustodyConflict)?;
                let value = frame.remove(&infix_left_key(job.job, operation.expression.id))
                    .ok_or(SnapshotFailure::CustodyConflict)?;
                let left = value_source.restore(&value)?;
                job.state = ReboundArithmeticState::Ready(PendingExpression::Right { operation, left, producer: producer.clone() });
            }
        }
        for selection in &mut self.selections {
            let frame = frames.get_mut(selection.frame).ok_or(SnapshotFailure::CustodyConflict)?;
            let key = format!("{}/selection/{}", selection.job, selection.expression.id);
            let mut take = |suffix: &str| {
                let value = frame.remove(&format!("{key}/{suffix}")).ok_or(SnapshotFailure::CustodyConflict)?;
                value_source.restore(&value)
            };
            selection.target = Some(take("target")?);
            for index in 0..selection.evaluated_bounds {
                let value = take(&format!("bound/{index}"))?;
                selection.evaluation.accept(value).map_err(|_| SnapshotFailure::InvalidInput)?;
            }
        }
        for (index, activation) in self.activations.iter_mut().enumerate() {
            let frame = frames.get_mut(index).ok_or(SnapshotFailure::CustodyConflict)?;
            activation.restore_branch_state(frame, "", value_source)?;
        }
        let root_index = self.activations.len() + 1;
        if let Some(root) = &mut self.root {
            root.restore_branch_state(frames.get_mut(root_index).ok_or(SnapshotFailure::CustodyConflict)?, "", value_source)?;
        }
        for pending in &mut self.pending {
            let frame = frames.get_mut(pending.frame).ok_or(SnapshotFailure::CustodyConflict)?;
            let prefix = format!("{}/body/{}/", pending.job, pending.expression.id);
            pending.value.restore_branch_state(frame, &prefix, value_source)?;
            if let Some(statement) = &mut pending.request_statement {
                statement.restore_branch_state(frame, &format!("{prefix}request/"), value_source)?;
            }
        }
        if let ReboundNext::ValueBody { expression, cursors, .. } = &mut self.next {
            let index = root_index + usize::from(self.root.is_some());
            let frame = frames.get_mut(index).ok_or(SnapshotFailure::CustodyConflict)?;
            cursors.restore_branch_state(frame, &format!("next/body/{}/", expression.id), value_source)?;
        }
        Ok(())
    }

    fn can_rebuild_run<T>(
        &self, jobs: u64, flow_depth: usize, frames: Option<&BodyRollbackFrames<T>>,
        calls: Option<&[BodyRollbackFrames<T>]>, value_frames: Option<&BodyRollbackFrames<T>>,
        pending_frames: &[PendingValueRollback<T>],
    ) -> bool {
        let value_body_valid = match &self.next {
            ReboundNext::ValueBody { cursors, .. } => cursors.statement.is_none()
                && value_frames.is_some_and(|frames| cursors.body.can_rebuild(Some(frames))),
            _ => value_frames.is_none(),
        };
        if !value_body_valid || self.pending.len() != pending_frames.len()
            || !self.pending.iter().zip(pending_frames).all(|(pending, saved)| pending.can_rebuild(saved))
        { return false; }
        let (complete, caller_jobs) = match (&self.next, &self.root, calls) {
            (ReboundNext::Expression(..) | ReboundNext::IntegerProduct(..) | ReboundNext::RationalProduct(..) | ReboundNext::ValueBody { .. }, None, None) if self.activations.is_empty() => (frames.is_none(), 0),
            (ReboundNext::Statement, Some(body), None) if self.activations.is_empty() =>
                (jobs == 0 && flow_depth == 0 && !body.has_pending_operand() && body.can_rebuild(frames), 0),
            (ReboundNext::Expression(..) | ReboundNext::IntegerProduct(..) | ReboundNext::RationalProduct(..) | ReboundNext::ValueBody { .. }, Some(body), None) if self.activations.is_empty() =>
                (body.has_pending_operand() && body.can_rebuild(frames), 0),
            (ReboundNext::Statement | ReboundNext::Expression(..) | ReboundNext::IntegerProduct(..) | ReboundNext::RationalProduct(..) | ReboundNext::ValueBody { .. }, root, Some(calls)) => {
                let Some(activations) = &self.frames else { return false; };
                if calls.len() != self.activations.len() || calls.is_empty() { return false; }
                let root_ready = match root {
                    Some(body) => body.has_pending_operand() && body.can_rebuild(frames),
                    None => frames.is_none(),
                };
                let complete = root_ready && self.activations.iter().zip(calls).all(|(body, rollback)| {
                    body.can_rebuild(Some(rollback))
                });
                let Some(caller_jobs) = activations.iter().try_fold(0u64, |sum, activation| sum.checked_add(activation.caller_jobs))
                    else { return false; };
                (complete, caller_jobs)
            }
            _ => (false, 0),
        };
        complete && jobs.checked_add(caller_jobs) == Some((self.pipes.len() + self.selections.len() + self.arithmetic.len() + self.pending.len() + self.operands.len()) as u64)
            && flow_depth == self.pipes.len()
    }

    fn rebuild_run(
        mut self, jobs: u64, flow_depth: usize, operands: &[u8], seal: &[u8; 32],
        rollback: Option<BodyRollbackFrames<EvalFrameSnapshot>>, calls: Option<&mut RestoredInvocationStack>,
        value_frames: Option<BodyRollbackFrames<EvalFrameSnapshot>>,
        pending_frames: Vec<PendingValueRollback<EvalFrameSnapshot>>, program: &super::DdnProgram,
        value_source: PausedViewSource<'_>,
    ) -> Result<(ExpressionRun<'expr>, Vec<Option<Value>>), SnapshotFailure> {
        if !self.can_rebuild_run(jobs, flow_depth, rollback.as_ref(), calls.as_ref().map(|calls| calls.rollbacks.as_slice()), value_frames.as_ref(), &pending_frames) {
            return Err(SnapshotFailure::UnsupportedDurability);
        }
        let has_value = matches!(self.next, ReboundNext::ValueBody { .. });
        let (mut frames, roles) = check_paused_locals_positions(operands, seal, self.activations.len() + 2
            + usize::from(self.root.is_some()) + usize::from(has_value), value_source.ordinary, true)?;
        if self.source_operand_integer_positions(program, &frames)? != roles { return Err(SnapshotFailure::CustodyConflict); }
        self.restore_source_bound_state(&mut frames, flow_depth, value_source)?;
        let flow = frames.pop().ok_or(SnapshotFailure::InvalidInput)?;
        let value = if let ReboundNext::ValueBody { expression, .. } = &self.next {
            let mut frame = frames.pop().ok_or(SnapshotFailure::InvalidInput)?;
            let last = frame.remove(&format!("next/body/{}/last", expression.id)).ok_or(SnapshotFailure::CustodyConflict)?;
            if !frame.is_empty() { return Err(SnapshotFailure::CustodyConflict); }
            Some(value_source.restore(&last)?)
        } else { None };
        let mut value_jobs = Vec::with_capacity(self.pending.len());
        for (pending, saved) in self.pending.into_iter().zip(pending_frames) {
            let frame = frames.get_mut(pending.frame).ok_or(SnapshotFailure::CustodyConflict)?;
            let key = format!("{}/body/{}/last", pending.job, pending.expression.id);
            let last = value_source.restore(&frame.remove(&key).ok_or(SnapshotFailure::CustodyConflict)?)?;
            let owner = (pending.frame, pending.job);
            value_jobs.push((owner, pending.rebuild(saved, last)?));
        }
        for operand in self.operands {
            let frame = frames.get_mut(operand.frame).ok_or(SnapshotFailure::CustodyConflict)?;
            let owner = (operand.frame, operand.job);
            value_jobs.push((owner, operand.rebuild(program, frame, value_source)?));
        }
        if frames.iter().any(|frame| !frame.is_empty()) { return Err(SnapshotFailure::CustodyConflict); }
        let root_body = self.root.map(|body| body.rebuild(rollback)).transpose()?;
        let mut flow_values = vec![None; flow_depth];
        for (key, value) in flow {
            let index = key.strip_prefix("flow/").and_then(|digits| digits.parse::<usize>().ok())
                .filter(|index| key == format!("flow/{index}")).ok_or(SnapshotFailure::InvalidInput)?;
            *flow_values.get_mut(index).ok_or(SnapshotFailure::CustodyConflict)? = Some(value_source.restore(&value)?);
        }

        let mut pending = BTreeMap::new();
        let mut push = |frame, index, state| {
            if frame > self.activations.len() || pending.insert((frame, index), state).is_some() {
                return Err(SnapshotFailure::CustodyConflict);
            }
            Ok(())
        };
        let mut pipe_slots = std::collections::BTreeSet::new();
        for pipe in self.pipes {
            if !pipe_slots.insert(pipe.flow_slot) { return Err(SnapshotFailure::CustodyConflict); }
            push(pipe.frame, pipe.job, PendingExpression::PipeStage {
                expression: pipe.expression, remaining: pipe.remaining, flow_slot: pipe.flow_slot,
                last_value_source: pipe.last_value_source.map(|source| source.id),
            })?;
        }
        for selection in self.selections {
            push(selection.frame, selection.job, PendingExpression::SelectionIndex {
                expression: selection.expression,
                target: Arc::new(selection.target.ok_or(SnapshotFailure::CustodyConflict)?),
                evaluation: Box::new(selection.evaluation), producer: selection.producer,
            })?;
        }
        for job in self.arithmetic {
            let ReboundArithmeticState::Ready(state) = job.state else { return Err(SnapshotFailure::CustodyConflict); };
            push(job.frame, job.job, state)?;
        }
        for ((frame, job), value) in value_jobs { push(frame, job, value)?; }
        let mut jobs_for = |frame, count| {
            let mut jobs = ExpressionJobs::default();
            for slot in 0..usize::try_from(count).map_err(|_| SnapshotFailure::LimitExceeded)? {
                let state = pending.remove(&(frame, slot)).ok_or(SnapshotFailure::CustodyConflict)?;
                jobs.pending.push(state);
            }
            Ok::<_, SnapshotFailure>(jobs)
        };
        let mut stack = Vec::new();
        if let Some(calls) = calls {
            let activations = self.frames.ok_or(SnapshotFailure::CustodyConflict)?;
            for (index, ((activation, body), rollback)) in activations.into_iter()
                .zip(self.activations).zip(std::mem::take(&mut calls.rollbacks)).enumerate()
            {
                let caller = jobs_for(index, activation.caller_jobs)?;
                let jobs = body.rebuild(Some(rollback))?;
                let body = match activation.kind {
                    ReboundActivationKind::Seed { definition, scope } => {
                        let places = calls.anonymous_places.range((index + 1)..).next()
                            .map_or(calls.places.as_slice(), |(_, places)| places.as_slice());
                        ActiveBody::Seed(scope.rebuild(definition, jobs, places)?)
                    }
                    ReboundActivationKind::Effect { has_scope } =>
                        ActiveBody::Effect(OpenEffectBody::rebuild(jobs, has_scope)),
                    ReboundActivationKind::Anonymous { scope, tail } => {
                        let places = calls.anonymous_places.remove(&index).ok_or(SnapshotFailure::CustodyConflict)?;
                        ActiveBody::Anonymous(scope.rebuild(jobs, tail, places))
                    }
                };
                stack.push(ExpressionActivation { body, caller, binding_scope_start: activation.binding_scope_start });
            }
            if !calls.anonymous_places.is_empty() { return Err(SnapshotFailure::CustodyConflict); }
            // The protected source cursor rebinds each actual selected definition.
            // Never infer purity from a name shared by overloads.
            calls.pure_seed_depth = stack.iter().filter(|activation|
                matches!(&activation.body, ActiveBody::Seed(body) if body.is_pure_callable())).count();
        }
        let jobs = jobs_for(stack.len(), jobs)?;
        if !pending.is_empty() { return Err(SnapshotFailure::CustodyConflict); }
        let work = match self.next {
            ReboundNext::Expression(expression, expected) =>
                ExpressionWork::Expression(ExpressionInput::Evaluate(expression, expected)),
            ReboundNext::IntegerProduct(expression, product) =>
                ExpressionWork::Expression(ExpressionInput::IntegerProduct { expression, product }),
            ReboundNext::RationalProduct(expression, product) =>
                ExpressionWork::Expression(ExpressionInput::RationalProduct { expression, product }),
            ReboundNext::Statement if !stack.is_empty() || root_body.is_some() => ExpressionWork::Body(BodyInput::Start),
            ReboundNext::ValueBody { expression, cursors, has_scope } => {
                let ExprKind::Eval { mode, .. } = &expression.kind else { return Err(SnapshotFailure::InvalidInput); };
                let body = cursors.body.rebuild_value(value_frames, value.ok_or(SnapshotFailure::CustodyConflict)?, has_scope)?;
                ExpressionWork::Expression(ExpressionInput::ValueBody { expression, mode: *mode, jobs: Box::new(body), input: None })
            }
            _ => return Err(SnapshotFailure::InvalidInput),
        };
        let run = ExpressionRun { stack, root_binding_floor: self.root_binding_floor, root_body, jobs, work: Some(work) };
        Ok((run, flow_values))
    }

    fn install(self, run: &mut ExpressionRun<'expr>) {
        debug_assert_eq!(self.activations.len(), run.stack.len());
        for (activation, cursors) in run.stack.iter_mut().zip(self.activations) {
            activation.body.parts().1.replace_cursors(cursors);
        }
        if let Some(cursors) = self.root {
            run.root_body.as_mut().expect("matched root body").replace_cursors(cursors);
        }
        for pending in self.pending {
            let jobs = if pending.frame == run.stack.len() {
                &mut run.jobs
            } else {
                &mut run.stack[pending.frame].caller
            };
            let PendingExpression::ValueBody { jobs, request, .. } = &mut jobs.pending[pending.job] else {
                unreachable!("matched pending value body");
            };
            jobs.replace_cursors(pending.value.body, pending.value.statement);
            if let Some(cursors) = pending.request_statement {
                request.replace_statement_cursors(cursors);
            }
        }
        for pipe in self.pipes {
            let slot = run.pending_slot(pipe.frame, pipe.job);
            debug_assert!(matches!(slot, PendingExpression::PipeStage { .. }));
            *slot = PendingExpression::PipeStage {
                expression: pipe.expression, remaining: pipe.remaining, flow_slot: pipe.flow_slot,
                last_value_source: pipe.last_value_source.map(|source| source.id),
            };
        }
        for selection in self.selections {
            let slot = run.pending_slot(selection.frame, selection.job);
            debug_assert!(matches!(slot, PendingExpression::SelectionIndex { .. }));
            *slot = PendingExpression::SelectionIndex {
                expression: selection.expression,
                target: Arc::new(selection.target.expect("admitted selection target")),
                evaluation: Box::new(selection.evaluation), producer: selection.producer,
            };
        }
        for job in self.arithmetic {
            let ReboundArithmeticState::Ready(rebound) = job.state else { unreachable!("admitted arithmetic operand"); };
            *run.pending_slot(job.frame, job.job) = rebound;
        }
        match (self.next, run.work.as_mut()) {
            (ReboundNext::Expression(rebound, expected), Some(ExpressionWork::Expression(ExpressionInput::Evaluate(expr, kind)))) => {
                *expr = rebound;
                *kind = expected;
            }
            (ReboundNext::IntegerProduct(rebound, product), Some(ExpressionWork::Expression(ExpressionInput::IntegerProduct { expression, product: current }))) => {
                *expression = rebound;
                *current = product;
            }
            (ReboundNext::RationalProduct(rebound, product), Some(ExpressionWork::Expression(ExpressionInput::RationalProduct { expression, product: current }))) => {
                *expression = rebound;
                *current = product;
            }
            (ReboundNext::Statement, Some(ExpressionWork::Body(BodyInput::Start))) => {}
            (ReboundNext::ValueBody { cursors, .. }, Some(ExpressionWork::Expression(ExpressionInput::ValueBody { jobs, .. }))) =>
                jobs.replace_cursors(cursors.body, cursors.statement),
            _ => unreachable!("matched next evaluation"),
        }
    }
}

fn next_frame_binding_floor(previous: Option<usize>, start: Option<usize>, inherits: bool) -> Option<usize> {
    start.and_then(|start| if inherits { previous.or(Some(start)) } else { Some(start) })
}

impl EvaluationPosition {
    fn frame_binding_floors(&self) -> Vec<Option<usize>> {
        let mut floors = vec![self.root_binding_floor];
        for activation in &self.activations {
            let inherits = matches!(activation.owner, ActivationOwner::Effect) && activation.effect_scope == Some(true);
            floors.push(next_frame_binding_floor(*floors.last().unwrap(), activation.binding_scope_start, inherits));
        }
        floors
    }

    fn valid_for_source(&self, source: &super::slice_source::SliceSource<'_>) -> bool {
        let expression = |id| source.expression(id).is_some();
        let body = |position: &BodyControlPosition| position.valid_for_source(source);
        let expr_exists = |id: Option<u64>| id.is_none_or(expression);
        let next_valid = match &self.next {
            NextEvaluation::Expression { expression: id, expected } => expression(*id) && expected.resolve().is_some(),
            NextEvaluation::IntegerProduct { expression: id, .. } =>
                matches!(source.expression(*id).map(|expr| &expr.kind), Some(ExprKind::Infix { op, .. }) if op == "*"),
            NextEvaluation::RationalProduct { expression: id, power, .. } =>
                matches!(source.expression(*id).map(|expr| &expr.kind), Some(ExprKind::Infix { op, .. })
                    if (power.is_some() && op == "^") || (power.is_none() && matches!(op.as_str(), "*" | "/"))),
            NextEvaluation::Statement => self.root.is_some() || !self.activations.is_empty(),
            NextEvaluation::ValueBody { expression: id, body: value_body, statement, .. } =>
                matches!(source.expression(*id).map(|expr| &expr.kind), Some(ExprKind::Eval { .. }))
                    && body(value_body) && statement.as_ref().is_none_or(body),
        };
        let valid_slot = |frame: usize, slot: usize| {
            let count = if frame == self.activations.len() {
                Some(self.current_jobs)
            } else {
                self.activations.get(frame).map(|activation| activation.caller_jobs)
            };
            count.is_some_and(|count| (slot as u64) < count)
        };
        next_valid && self.root.as_ref().is_none_or(body)
            && self.activations.iter().all(|activation| {
                let owner = match activation.owner {
                    ActivationOwner::Seed(id) => source.seed(id).is_some_and(|seed| seed.body.is_some()),
                    ActivationOwner::Anonymous { tail } => expr_exists(tail),
                    ActivationOwner::Effect => true,
                };
                owner && body(&activation.body) && expr_exists(activation.return_to)
            })
            && self.pipes.iter().all(|pipe| valid_slot(pipe.frame, pipe.job) && pipe.resolve(source).is_some())
            && self.pending_value_bodies.iter().all(|pending|
                valid_slot(pending.frame, pending.job)
                    && matches!(source.expression(pending.expression).map(|expr| &expr.kind), Some(ExprKind::Eval { .. }))
                    && body(&pending.body) && pending.statement.as_ref().is_none_or(body)
                    && pending.request_statement.as_ref().is_none_or(body))
            && self.selections.iter().all(|pending|
                valid_slot(pending.frame, pending.job) && pending.resolve(source).is_some())
            && self.arithmetic.iter().all(|pending|
                valid_slot(pending.frame, pending.job) && pending.resolve(source).is_some())
            && self.operands.iter().all(|pending| valid_slot(pending.frame, pending.job) && pending.resolve(source).is_some())
    }

    fn resolve_cursors<'expr>(
        &self, source: &super::slice_source::SliceSource<'expr>,
    ) -> Option<ReboundEvaluationCursors<'expr>> {
        if !self.valid_for_source(source) { return None; }
        let next = match &self.next {
            NextEvaluation::Expression { expression, expected } =>
                ReboundNext::Expression(source.expression(*expression)?, expected.resolve()?),
            NextEvaluation::IntegerProduct { expression, negative, checkpoint } =>
                ReboundNext::IntegerProduct(source.expression(*expression)?, Box::new(IntegerProduct::resume(*expression, *negative, checkpoint)?)),
            NextEvaluation::RationalProduct { expression, intent, checkpoint, power } =>
                ReboundNext::RationalProduct(source.expression(*expression)?,
                    Box::new(ExactRationalProduct::resume(*expression, *intent, checkpoint, power)?)),
            NextEvaluation::Statement => ReboundNext::Statement,
            NextEvaluation::ValueBody { expression, body, statement, has_scope } =>
                ReboundNext::ValueBody {
                    expression: source.expression(*expression)?, has_scope: *has_scope,
                    cursors: ReboundValueBodyCursors {
                        body: body.resolve_cursors(source)?,
                        statement: resolve_optional_body(statement.as_ref(), source)?,
                    },
                },
        };
        let activations = self.activations.iter().map(|activation| activation.body.resolve_cursors(source))
            .collect::<Option<_>>()?;
        let pending = self.pending_value_bodies.iter().map(|pending| {
            let body = pending.body.resolve_cursors(source)?;
            let request = match &pending.request {
                Some(request) => Some(request.resolve(&body)?),
                None => None,
            };
            Some(ReboundPendingBodyCursors {
                frame: pending.frame, job: pending.job, expression: source.expression(pending.expression)?,
                value: ReboundValueBodyCursors { body, statement: resolve_optional_body(pending.statement.as_ref(), source)? },
                request_statement: resolve_optional_body(pending.request_statement.as_ref(), source)?,
                has_scope: pending.has_scope, request,
            })
        }).collect::<Option<_>>()?;
        Some(ReboundEvaluationCursors {
            next, root_binding_floor: self.root_binding_floor, root: resolve_optional_body(self.root.as_ref(), source)?, activations, pending,
            frames: self.activations.iter().map(|activation| activation.resolve(source)).collect(),
            pipes: self.pipes.iter().map(|pipe| pipe.resolve(source)).collect::<Option<_>>()?,
            selections: self.selections.iter().map(|selection| selection.resolve(source)).collect::<Option<_>>()?,
            arithmetic: self.arithmetic.iter().map(|job| job.resolve(source)).collect::<Option<_>>()?,
            operands: self.operands.iter().map(|job| job.resolve(source)).collect::<Option<_>>()?,
        })
    }
}

impl ExpressionActivation<'_> {
    fn locals(&self) -> &ValueBindings {
        match &self.body {
            ActiveBody::Seed(frame) => &frame.locals,
            ActiveBody::Effect(frame) => &frame.locals,
            ActiveBody::Anonymous(frame) => &frame.locals,
        }
    }

    fn control_position(&self) -> ActivationPosition {
        let (owner, body) = match &self.body {
            ActiveBody::Seed(frame) => (ActivationOwner::Seed(frame.definition_id()), &frame.jobs),
            ActiveBody::Effect(frame) => (ActivationOwner::Effect, &frame.jobs),
            ActiveBody::Anonymous(frame) => (ActivationOwner::Anonymous { tail: frame.tail.map(|expr| expr.id) }, &frame.jobs),
        };
        let return_to = self.caller.pending.iter().rev().find_map(|job| match job {
            PendingExpression::CallReturned { expression, .. } | PendingExpression::BlockReturned { expression } => Some(expression.id),
            _ => None,
        });
        let seed_scope = match &self.body {
            ActiveBody::Seed(body) => body.paused_scope(),
            _ => None,
        };
        ActivationPosition {
            owner, body: body.control_position(), return_to,
            caller_jobs: self.caller.pending.len() as u64, seed_scope,
            effect_scope: match &self.body { ActiveBody::Effect(frame) => Some(frame.has_scope()), _ => None },
            anonymous_scope: match &self.body { ActiveBody::Anonymous(frame) => Some(frame.paused_scope()), _ => None },
            binding_scope_start: self.binding_scope_start,
        }
    }
}

impl EvalContext<'_> {


    fn encode_staged_resources(&self) -> Result<Vec<u8>, SnapshotFailure> {
        use ddonirang_core::platform::ResourceValue as Saved;

        let full = self.output_log_for_export();
        if self.patch_ops.output_start.is_some() && full.is_none() {
            return Err(SnapshotFailure::InvalidInput);
        }
        let bindings = self.resources.iter().map(|(name, value)| {
            let value = if name == "output_log" {
                full.as_ref().map_or(value, |(log, _)| log)
            } else { value };
            Ok((name.clone(), save_paused_runtime_value(value)?))
        }).collect::<Result<FrameLocalValues, SnapshotFailure>>()?;
        let patch = full.as_ref().map_or(&self.patch_ops, |(_, patch)| patch);
        let mut settled;
        let patch = if patch.fixed_cells.is_empty() {
            patch
        } else {
            settled = patch.clone();
            settled.settle_fixed_cells(&self.resources).map_err(|_| SnapshotFailure::InvalidInput)?;
            &settled
        };
        let operations = patch.iter().map(|op| {
            let (kind, tag, value) = match op {
                PatchOp::RemoveResource { tag } => ("remove", tag, Saved::None),
                PatchOp::SetResourceFixed64 { tag, value } => ("fixed64", tag, Saved::Fixed64(*value)),
                PatchOp::SetResourceValue { tag, value } if super::value_bridge::paused_resource_requires_registration(value) =>
                    ("registered-value", tag, super::value_bridge::encode_paused_registered_resource(value)?),
                PatchOp::SetResourceValue { tag, value } => ("value", tag, value.clone()),
                PatchOp::SetResourceJson { tag, json } => ("json", tag, Saved::String(json.clone())),
                // Other owners require their own admission (e.g. handles and
                // Subject custody) or effects (e.g. signal delivery).
                _ => return Err(SnapshotFailure::UnsupportedDurability),
            };
            Ok(Saved::List(vec![Saved::String(kind.into()), Saved::String(tag.clone()), value]))
        }).collect::<Result<Vec<_>, _>>()?;
        let mut patch = FrameLocalValues::from([("patch".into(), Saved::List(operations))]);
        // A request belongs to this unfinished update. It takes effect only
        // when the rest of the body has completed, even across several pauses.
        if self.work_end_requested {
            patch.insert("work_end_requested".into(), Saved::Bool(true));
        }
        encode_paused_locals_supply_for(&[bindings, patch], self.live_slice.is_some_and(|slice| slice.ordinary))
    }

    fn restore_staged_resources(&mut self, bytes: &[u8], seal: &[u8; 32]) -> Result<(), SnapshotFailure> {
        use ddonirang_core::platform::ResourceValue as Saved;

        let invalid = SnapshotFailure::InvalidInput;
        let [bindings, patch] = <[FrameLocalValues; 2]>::try_from(check_paused_locals_supply_for(bytes, seal, 2, self.live_slice.is_some_and(|slice| slice.ordinary))?)
            .map_err(|_| invalid)?;
        let work_end_requested = match patch.get("work_end_requested") {
            None if patch.len() == 1 => false,
            Some(Saved::Bool(true)) if patch.len() == 2
                && self.program.program.origin.has_work_end_request => true,
            _ => return Err(invalid),
        };
        let Some(Saved::List(operations)) = patch.get("patch") else { return Err(invalid); };
        let mut restored_patch = PatchLog::default();
        restored_patch.coalesce_logical_cells = self.patch_ops.coalesce_logical_cells;
        let value_source = PausedViewSource::context(self);
        for row in operations {
            let Saved::List(fields) = row else { return Err(invalid); };
            let [Saved::String(kind), Saved::String(tag), value] = fields.as_slice() else { return Err(invalid); };
            let tag = tag.clone();
            let operation = match (kind.as_str(), value) {
                ("remove", Saved::None) => PatchOp::RemoveResource { tag },
                ("fixed64", Saved::Fixed64(value)) => PatchOp::SetResourceFixed64 { tag, value: *value },
                ("registered-value", Saved::Bytes(bytes)) => {
                    let value = value_source.restore_registered_resource(bytes.as_slice())?;
                    if !super::value_bridge::paused_resource_requires_registration(&value) {
                        return Err(invalid);
                    }
                    PatchOp::SetResourceValue { tag, value }
                }
                ("value", value) => PatchOp::SetResourceValue { tag, value: value.clone() },
                ("json", Saved::String(json)) => PatchOp::SetResourceJson { tag, json: json.clone() },
                _ => return Err(invalid),
            };
            restored_patch.push(operation);
        }
        let bindings = bindings.into_iter().map(|(name, saved)| {
            let value = value_source.restore(&saved)?;
            Ok((name, value))
        }).collect::<Result<HashMap<_, _>, SnapshotFailure>>()?;
        // The shadow and ordered operations are installed together. This does
        // not apply the patch to the committed world.
        self.resources = ValueBindings::from(bindings);
        self.patch_ops = restored_patch;
        self.work_end_requested = work_end_requested;
        Ok(())
    }

    /// The formatted history is presentation data, never a replayed numeric
    /// value. Its row identity is bound to the structured output already in
    /// the same sealed component.
    fn paused_output_row_identity(row: &crate::output_display::OutputDisplay, composite: bool) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"ddn.paused-output-display-row.v1\0");
        hash.update(row.madi.to_be_bytes());
        hash.update(row.line_no.to_be_bytes());
        hash.update([u8::from(composite)]);
        hash.update(row.text.as_bytes());
        hash.finalize().into()
    }
    /// Capture the staged display projection and its resource entry together.
    /// The pending patch log belongs to the transaction continuation.
    fn encode_paused_outputs(&self) -> Result<Vec<u8>, SnapshotFailure> {
        use crate::output_display::CapturedExactNumber;
        use ddonirang_core::platform::ResourceValue as Saved;

        let current_wire = self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25;
        let rows = self.display_outputs.iter().map(|row| {
            let number = match &row.rational {
                Some(CapturedExactNumber::Scalar(value)) => Saved::RationalV1(Arc::clone(value)),
                Some(CapturedExactNumber::Quantity(value)) => Saved::ExactUnitV1(value.clone()),
                Some(CapturedExactNumber::Approximate(value)) => Saved::Binary64V1(*value),
                // Compound output history is bound separately below. It must
                // never take the place of a typed scalar or a world value.
                Some(CapturedExactNumber::Composite(_)) if current_wire =>
                    Saved::List(vec![Saved::String("ddn.output-composite-display-ref.v1".into())]),
                Some(CapturedExactNumber::Composite(_)) | None => Saved::None,
            };
            Saved::List(vec![
                Saved::Bytes(ddonirang_core::bytes::ByteSequence::new(row.structured.madi.to_be_bytes().to_vec())),
                Saved::Bytes(ddonirang_core::bytes::ByteSequence::new(row.structured.line_no.to_be_bytes().to_vec())),
                Saved::String(row.structured.text.clone()),
                number,
            ])
        }).collect();
        let mut output = FrameLocalValues::from([("display".into(), Saved::List(rows))]);
        if current_wire {
            let entries = self.display_outputs.iter().map(|row| {
                let presentation = match &row.rational {
                    Some(CapturedExactNumber::Composite(text)) => Saved::String(text.clone()),
                    _ => Saved::None,
                };
                Saved::List(vec![
                    Saved::Bytes(ddonirang_core::bytes::ByteSequence::new(Self::paused_output_row_identity(&row.structured, matches!(&row.rational, Some(CapturedExactNumber::Composite(_)))).to_vec())),
                    presentation,
                ])
            }).collect();
            // One entry per row, including explicit absence and empty history.
            // The existing outer output digest binds both parts and also counts
            // the added bytes against the replay capsule's transport limit.
            output.insert("display_history".into(), Saved::List(vec![
                Saved::String("ddn.paused-output-display-history.v1".into()),
                Saved::List(entries),
            ]));
        }
        let full = self.output_log_for_export();
        if self.patch_ops.output_start.is_some() && full.is_none() {
            return Err(SnapshotFailure::InvalidInput);
        }
        let log = full.as_ref().map(|(log, _)| log).or_else(|| self.resources.get("output_log"));
        if let Some(log @ Value::List(_)) = log {
            let log = resource_value_from_frame_value(log).map_err(|_| SnapshotFailure::InvalidInput)?;
            output.insert("output_log".into(), log);
        } else if self.resources.contains_key("output_log") {
            return Err(SnapshotFailure::InvalidInput);
        }
        encode_paused_locals_supply_for(&[output], self.live_slice.is_some_and(|slice| slice.ordinary))
    }

    fn restore_paused_outputs(&mut self, bytes: &[u8], seal: &[u8; 32]) -> Result<(), SnapshotFailure> {
        use crate::output_display::{CapturedExactNumber, CapturedOutput, OutputDisplay};
        use ddonirang_core::platform::ResourceValue as Saved;

        let invalid = SnapshotFailure::InvalidInput;
        let [mut output] = <[FrameLocalValues; 1]>::try_from(check_paused_locals_supply_for(bytes, seal, 1, self.live_slice.is_some_and(|slice| slice.ordinary))?)
            .map_err(|_| invalid)?;
        let display = output.remove("display").ok_or(invalid)?;
        let Saved::List(rows) = &display else { return Err(invalid); };
        let current_wire = self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25;
        let mut requires_composite = Vec::with_capacity(rows.len());
        let mut restored = Vec::with_capacity(rows.len());
        for row in rows {
            let Saved::List(fields) = row else { return Err(invalid); };
            let [Saved::Bytes(madi), Saved::Bytes(line), Saved::String(text), number] =
                fields.as_slice() else { return Err(invalid); };
            let madi = u64::from_be_bytes(madi.as_slice().try_into().map_err(|_| invalid)?);
            let line_no = i64::from_be_bytes(line.as_slice().try_into().map_err(|_| invalid)?);
            if line_no <= 0 { return Err(invalid); }
            let composite = current_wire && matches!(number, Saved::List(marker) if matches!(marker.as_slice(), [Saved::String(schema)] if schema == "ddn.output-composite-display-ref.v1"));
            requires_composite.push(composite);
            let rational = match number {
                Saved::RationalV1(value) => Some(CapturedExactNumber::Scalar(Arc::clone(value))),
                Saved::ExactUnitV1(value) => Some(CapturedExactNumber::Quantity(value.clone())),
                Saved::Binary64V1(value) => Some(CapturedExactNumber::Approximate(*value)),
                Saved::None => None,
                Saved::List(_) if composite => None,
                _ => return Err(invalid),
            };
            restored.push(CapturedOutput { structured: OutputDisplay { madi, line_no, text: text.clone() }, rational });
        }
        if current_wire {
            let history_value = output.remove("display_history").ok_or(invalid)?;
            let Saved::List(history) = &history_value else { return Err(invalid); };
            let [Saved::String(schema), Saved::List(entries)] = history.as_slice() else { return Err(invalid); };
            if schema != "ddn.paused-output-display-history.v1" || entries.len() != restored.len() { return Err(invalid); }
            for ((entry, row), composite) in entries.iter().zip(&mut restored).zip(requires_composite) {
                let Saved::List(fields) = entry else { return Err(invalid); };
                let [Saved::Bytes(identity), presentation] = fields.as_slice() else { return Err(invalid); };
                if identity.as_slice() != Self::paused_output_row_identity(&row.structured, composite) { return Err(invalid); }
                match (presentation, composite) {
                    (Saved::None, false) => {},
                    (Saved::String(text), true) if row.rational.is_none() && text != &row.structured.text => {
                        row.rational = Some(CapturedExactNumber::Composite(text.clone()));
                    }
                    _ => return Err(invalid),
                }
            }
        }
        let log = match output.remove("output_log") {
            Some(value @ Saved::List(_)) => Some(try_value_from_resource_value(&value).map_err(|_| invalid)?),
            Some(_) => return Err(invalid),
            None => None,
        };
        if !output.is_empty() { return Err(invalid); }
        self.display_outputs = restored;
        match log {
            Some(value) => self.resources.insert("output_log".into(), value),
            None => self.resources.discard("output_log"),
        }
        Ok(())
    }
}

impl<'expr> ExpressionRun<'expr> {
    fn pending_slot(&mut self, frame: usize, job: usize) -> &mut PendingExpression<'expr> {
        if frame == self.stack.len() {
            &mut self.jobs.pending[job]
        } else {
            &mut self.stack[frame].caller.pending[job]
        }
    }

    /// Control locations only. The local values, pending operands, rollback
    /// frames and uncommitted effects still require their own sealed state.
    fn control_position(&self) -> Option<EvaluationPosition> {
        let next = match self.work.as_ref()? {
            ExpressionWork::Expression(ExpressionInput::Evaluate(expr, expected)) => NextEvaluation::Expression {
                expression: expr.id, expected: ExpectedTypePosition::capture(expected.as_ref()),
            },
            ExpressionWork::Expression(ExpressionInput::IntegerProduct { expression, product }) => NextEvaluation::IntegerProduct {
                expression: expression.id, negative: product.negative, checkpoint: Box::new(product.checkpoint(expression.id)?),
            },
            ExpressionWork::Expression(ExpressionInput::RationalProduct { expression, product }) => NextEvaluation::RationalProduct {
                expression: expression.id, intent: product.intent, checkpoint: Box::new(product.checkpoint(expression.id)?),
                power: product.power.clone(),
            },
            ExpressionWork::Body(BodyInput::Start) => NextEvaluation::Statement,
            ExpressionWork::Expression(ExpressionInput::ValueBody { expression, jobs, input: None, .. }) => {
                let (body, statement) = jobs.control_position();
                NextEvaluation::ValueBody { expression: expression.id, body, statement, has_scope: jobs.has_scope() }
            }
            _ => return None,
        };
        Some(EvaluationPosition {
            next, root_binding_floor: self.root_binding_floor, root: self.root_body.as_ref().map(BodyJobs::control_position),
            activations: self.stack.iter().map(ExpressionActivation::control_position).collect(),
            current_jobs: self.jobs.pending.len() as u64,
            pipes: self.stack.iter().map(|frame| &frame.caller).chain(std::iter::once(&self.jobs))
                .enumerate().flat_map(|(frame, jobs)| {
                    jobs.pending.iter().enumerate().filter_map(move |(job, pending)| {
                        let PendingExpression::PipeStage { expression, remaining, flow_slot, last_value_source } = pending else {
                            return None;
                        };
                        Some(PipePosition {
                            frame, job, expression: expression.id, flow_slot: *flow_slot,
                            last_value_source: *last_value_source,
                            remaining: remaining.as_slice().iter().map(|expr| expr.id).collect(),
                        })
                    })
                }).collect(),
            pending_value_bodies: self.stack.iter().map(|frame| &frame.caller)
                .chain(std::iter::once(&self.jobs)).enumerate()
                .flat_map(|(frame, jobs)| jobs.pending.iter().enumerate().filter_map(move |(job, pending)| {
                    let PendingExpression::ValueBody { expression, jobs, request, .. } = pending else { return None; };
                    let (body, statement) = jobs.control_position();
                    Some(PendingValueBodyPosition {
                        frame, job, expression: expression.id, body, statement,
                        request_statement: request.statement_control_position(),
                        has_scope: jobs.has_scope(), request: request.checkpoint_position(),
                    })
                })).collect(),
            arithmetic: self.stack.iter().map(|frame| &frame.caller)
                .chain(std::iter::once(&self.jobs)).enumerate()
                .flat_map(|(frame, jobs)| jobs.pending.iter().enumerate().filter_map(move |(job, pending)| {
                    let (expression, phase) = match pending {
                        PendingExpression::Left { operation, right_expected } =>
                            (operation.expression, ArithmeticPhase::Left(ExpectedTypePosition::capture(right_expected.as_ref()))),
                        PendingExpression::Right { operation, .. } => (operation.expression, ArithmeticPhase::Right),
                        PendingExpression::NumberConversion { expression, .. } => (*expression, ArithmeticPhase::NumberConversion),
                        PendingExpression::CallReturned { expression, refresh } => (*expression, ArithmeticPhase::CallReturned {
                            refresh: refresh.as_ref().map(|(resources, location)| CallRefreshPosition::capture(resources, location.as_ref())),
                        }),
                        PendingExpression::BlockReturned { expression } => (*expression, ArithmeticPhase::BlockReturned),
                        PendingExpression::SelectionTarget { expression, .. } => (*expression, ArithmeticPhase::SelectionTarget),
                        PendingExpression::CollectionTransform { expression, .. } => (*expression, ArithmeticPhase::CollectionTransform),
                        PendingExpression::WidenInteger { expression } => (*expression, ArithmeticPhase::WidenInteger),
                        PendingExpression::ChoiceCondition { expression } => (*expression, ArithmeticPhase::ChoiceCondition),
                        PendingExpression::ChoiceValue { expression } => (*expression, ArithmeticPhase::ChoiceValue),
                        _ => return None,
                    };
                    let producer = match pending { PendingExpression::Right { producer, .. } => producer.clone(), _ => None };
                    Some(ArithmeticPosition { frame, job, expression: expression.id, phase, producer })
                })).collect(),
            operands: self.stack.iter().map(|frame| &frame.caller).chain(std::iter::once(&self.jobs)).enumerate()
                .flat_map(|(frame, jobs)| jobs.pending.iter().enumerate().filter_map(move |(job, pending)|
                    OperandPosition::capture(frame, job, pending))).collect(),
            selections: self.stack.iter().map(|frame| &frame.caller)
                .chain(std::iter::once(&self.jobs)).enumerate()
                .flat_map(|(frame, jobs)| jobs.pending.iter().enumerate().filter_map(move |(job, pending)| {
                    let PendingExpression::SelectionIndex { expression, evaluation, producer, .. } = pending else {
                        return None;
                    };
                    Some(PendingSelectionPosition {
                        frame, job, expression: expression.id, selector: evaluation.paused_position(), producer: producer.clone(),
                    })
                })).collect(),
        })
    }


    fn operand_slots<'value>(
        &'value mut self, flow: &'value mut [Option<Value>], include_foreach: bool,
    ) -> Result<Vec<Vec<(String, &'value mut Value)>>, SnapshotFailure> {
        self.operand_slots_for(flow, include_foreach, !include_foreach)
    }

    fn operand_slots_for<'value>(
        &'value mut self, flow: &'value mut [Option<Value>], include_foreach: bool, include_local_try: bool,
    ) -> Result<Vec<Vec<(String, &'value mut Value)>>, SnapshotFailure> {
        let frames = self.stack.iter_mut().map(|frame| (&mut frame.caller, Some(&mut frame.body)))
            .chain(std::iter::once((&mut self.jobs, None)));
        let mut slots_by_frame = Vec::new();
        for (frame, body) in frames {
            let mut slots = Vec::new();
            for (index, job) in frame.pending.iter_mut().enumerate() {
                match job {
                    PendingExpression::Right { operation, left, .. } if include_foreach || include_local_try => {
                        slots.push((infix_left_key(index, operation.expression.id), left));
                    }
                    PendingExpression::Argument { call, slot } => {
                        let owner = format!("{index}/call/{}/{slot}/{:?}", call.expression.id, call.order.as_slice());
                        slots.extend(call.values.iter_mut().enumerate().filter_map(|(pin, value)| {
                            value.as_mut().map(|value| (format!("{owner}/{pin}"), value))
                        }));
                    }
                    PendingExpression::BuiltinArgument { call, slot } => {
                        let owner = format!("{index}/builtin/{}/{slot}/{:?}", call.expression.id, call.order.as_slice());
                        slots.extend(call.values.iter_mut().enumerate().filter_map(|(pin, value)| {
                            value.as_mut().map(|value| (format!("{owner}/{pin}"), value))
                        }));
                    }
                    PendingExpression::SumPayload { sum, slot } => {
                        let owner = format!("{index}/sum/{}/{slot}/{}", sum.expression.id, sum.remaining.len());
                        slots.extend(sum.values.iter_mut().map(|(pin, value)| (format!("{owner}/{pin}"), value)));
                    }
                    PendingExpression::ProductField { product, slot } => {
                        let owner = format!("{index}/product/{}/{slot}/{}", product.expression.id, product.remaining.len());
                        slots.extend(product.values.iter_mut().map(|(pin, value)| (format!("{owner}/{pin}"), value)));
                    }
                    PendingExpression::AggregatePayload { expression, aggregate, key, .. } => {
                        let owner = format!("{index}/aggregate/{}/{key:?}", expression.id);
                        match aggregate.as_mut() {
                            AggregateArguments::List { remaining, values, .. }
                            | AggregateArguments::Tuple { remaining, values } => {
                                slots.extend(values.iter_mut().enumerate().map(|(slot, value)| {
                                    (format!("{owner}/{}/{slot}", remaining.len()), value)
                                }));
                            }
                            AggregateArguments::Pack { remaining, values }
                            | AggregateArguments::Injection { remaining, values } => {
                                slots.extend(values.iter_mut().map(|(slot, value)| {
                                    (format!("{owner}/{}/{slot}", remaining.len()), value)
                                }));
                            }
                        }
                    }
                    PendingExpression::ValueBody { expression, jobs, request, .. } => {
                        let owner = format!("{index}/body/{}", expression.id);
                        slots.extend(jobs.operand_slots(include_foreach, include_local_try).into_iter()
                            .map(|(key, value)| (format!("{owner}/{key}"), value)));
                        if include_foreach {
                            slots.extend(request.source_bound_operand_slots().into_iter()
                                .map(|(key, value)| (format!("{owner}/request/{key}"), value)));
                        }
                    }
                    PendingExpression::SelectionIndex { expression, target, evaluation, .. }
                        if include_foreach || include_local_try => {
                        let owner = format!("{index}/selection/{}", expression.id);
                        // A saved run edits its own copy, never the value the name still holds.
                        slots.push((format!("{owner}/target"), Arc::make_mut(target)));
                        match evaluation.as_mut() {
                            SelectionEvaluation::Single { value: Some(value), .. } => {
                                slots.push((format!("{owner}/index"), value));
                            }
                            SelectionEvaluation::DynamicRange { bounds, .. } => {
                                slots.extend(bounds.iter_mut().enumerate().map(|(bound, value)| {
                                    (format!("{owner}/bound/{bound}"), value)
                                }));
                            }
                            _ => {}
                        }
                    }
                    PendingExpression::Left { .. } | PendingExpression::Right { .. }
                    | PendingExpression::NumberConversion { .. }
                    | PendingExpression::PipeStage { .. }
                    | PendingExpression::CallReturned { .. } | PendingExpression::BlockReturned { .. }
                    | PendingExpression::SelectionTarget { .. } | PendingExpression::SelectionIndex { .. }
                    | PendingExpression::CollectionTransform { .. }
                    | PendingExpression::WidenInteger { .. } | PendingExpression::ProgressionArgument { .. }
                    | PendingExpression::ChoiceCondition { .. } | PendingExpression::ChoiceValue { .. }
                    | PendingExpression::BarArgument { .. } | PendingExpression::MagnifierTarget(_)
                    | PendingExpression::ResultTableTime { .. } | PendingExpression::XyDisplay { .. } => {}
                    PendingExpression::MagnifierTime { expression, relation } => {
                        slots.push((format!("{index}/magnifier/{}", expression.id), relation.as_mut()));
                    }
                }
            }
            if let Some(body) = body.filter(|_| include_foreach) {
                slots.extend(body.parts().1.source_bound_operand_slots());
            }
            slots_by_frame.push(slots);
        }
        if let Some(body) = self.root_body.as_mut().filter(|_| include_foreach) {
            slots_by_frame.push(body.source_bound_operand_slots());
        }
        if let Some(ExpressionWork::Expression(ExpressionInput::ValueBody { expression, jobs, .. })) = &mut self.work {
            let owner = format!("next/body/{}", expression.id);
            slots_by_frame.push(jobs.operand_slots(include_foreach, include_local_try).into_iter()
                .map(|(key, value)| (format!("{owner}/{key}"), value)).collect());
        }
        slots_by_frame.push(flow.iter_mut().enumerate().filter_map(|(index, value)| {
            value.as_mut().map(|value| (format!("flow/{index}"), value))
        }).collect());
        Ok(slots_by_frame)
    }

    #[cfg(test)]
    fn encode_pending_operands(&mut self, flow: &mut [Option<Value>], include_foreach: bool) -> Result<Vec<u8>, SnapshotFailure> {
        self.encode_pending_operands_for(flow, include_foreach, false, None)
    }

    fn encode_pending_operands_for(
        &mut self, flow: &mut [Option<Value>], include_foreach: bool, ordinary: bool,
        source: Option<(&super::DdnProgram, Option<&ReboundEvaluationCursors<'_>>)>,
    ) -> Result<Vec<u8>, SnapshotFailure> {
        let frames = self.operand_slots(flow, include_foreach)?.into_iter().map(|slots| {
            slots.into_iter().map(|(name, value)| Ok((name, save_paused_runtime_value(value)?)))
                .collect::<Result<FrameLocalValues, SnapshotFailure>>()
        }).collect::<Result<Vec<_>, _>>()?;
        let positions = match source {
            Some((program, Some(cursors))) => cursors.source_operand_integer_positions(program, &frames)?,
            Some((program, None)) => frames.iter().map(|frame| lexical_paused_integer_positions(program, frame, &[])).collect::<Result<Vec<_>, _>>()?,
            None => Vec::new(),
        };
        encode_paused_locals_with_positions(&frames, &positions, ordinary)
    }

    fn restore_pending_operands(
        &mut self, flow: &mut [Option<Value>], bytes: &[u8], seal: &[u8; 32], include_foreach: bool,
        value_source: PausedViewSource<'_>,
    ) -> Result<(), SnapshotFailure> {
        let position = self.control_position();
        let source = value_source.program.map(|program| super::slice_source::SliceSource::new(&program.program));
        let rebound = position.as_ref().zip(source.as_ref()).and_then(|(position, source)| position.resolve_cursors(source));
        let slots = self.operand_slots(flow, include_foreach)?;
        let (frames, roles) = check_paused_locals_positions(bytes, seal, slots.len(), value_source.ordinary, true)?;
        let expected = match (value_source.program, rebound.as_ref()) {
            (Some(program), Some(cursors)) => cursors.source_operand_integer_positions(program, &frames)?,
            (Some(program), None) => frames.iter().map(|frame| lexical_paused_integer_positions(program, frame, &[])).collect::<Result<Vec<_>, _>>()?,
            _ => vec![FrameIntegerPositions::new(); frames.len()],
        };
        if roles != expected { return Err(SnapshotFailure::CustodyConflict); }
        Self::restore_operand_slots(slots, frames, value_source)
    }

    fn restore_source_bound_operands(
        &mut self, flow: &mut [Option<Value>], bytes: &[u8], seal: &[u8; 32],
        rebound: &mut ReboundEvaluationCursors<'expr>, value_source: PausedViewSource<'_>,
    ) -> Result<(), SnapshotFailure> {
        // The sealed branch shape names the unwind values and iteration operands
        // independently of the currently open evaluation frames.
        let flow_depth = flow.len();
        let slots = self.operand_slots_for(flow, false, false)?;
        let (mut frames, roles) = check_paused_locals_positions(bytes, seal, slots.len() + usize::from(rebound.root.is_some()), value_source.ordinary, true)?;
        let expected = value_source.program.map(|program| rebound.source_operand_integer_positions(program, &frames))
            .transpose()?.unwrap_or_else(|| vec![FrameIntegerPositions::new(); frames.len()]);
        if roles != expected { return Err(SnapshotFailure::CustodyConflict); }
        rebound.restore_source_bound_state(&mut frames, flow_depth, value_source)?;
        if rebound.root.is_some() && !frames.remove(rebound.activations.len() + 1).is_empty() {
            return Err(SnapshotFailure::CustodyConflict);
        }
        Self::restore_operand_slots(slots, frames, value_source)
    }

    fn restore_operand_slots(
        slots: Vec<Vec<(String, &mut Value)>>, frames: Vec<FrameLocalValues>, value_source: PausedViewSource<'_>,
    ) -> Result<(), SnapshotFailure> {
        let mut restored = Vec::new();
        for (destinations, mut frame) in slots.into_iter().zip(frames) {
            for (key, destination) in destinations {
                let value = frame.remove(&key).ok_or(SnapshotFailure::CustodyConflict)?;
                let value = value_source.restore(&value)?;
                restored.push((destination, value));
            }
            if !frame.is_empty() { return Err(SnapshotFailure::CustodyConflict); }
        }
        for (destination, value) in restored {
            *destination = value;
        }
        Ok(())
    }

    #[cfg(test)]
    fn encode_frame_locals(&self, root: &ValueBindings) -> Result<Vec<u8>, SnapshotFailure> {
        self.encode_frame_locals_for(root, false)
    }

    fn encode_frame_locals_for(&self, root: &ValueBindings, ordinary: bool) -> Result<Vec<u8>, SnapshotFailure> {
        encode_paused_locals_supply_for(&self.saved_frame_locals(root)?, ordinary)
    }

    fn saved_frame_locals(&self, root: &ValueBindings) -> Result<Vec<FrameLocalValues>, SnapshotFailure> {
        let frames = std::iter::once(root).chain(self.stack.iter().map(ExpressionActivation::locals));
        let mut owned = Vec::new();
        for bindings in frames {
            let frame = bindings.iter().map(|(name, value)| {
                Ok((name.clone(), save_paused_runtime_value(value)?))
            }).collect::<Result<FrameLocalValues, SnapshotFailure>>()?;
            owned.push(frame);
        }
        Ok(owned)
    }

    fn frame_binding_floors(&self) -> Vec<Option<usize>> {
        let mut floors = vec![self.root_binding_floor];
        for activation in &self.stack {
            let inherits = matches!(&activation.body, ActiveBody::Effect(body) if body.has_scope());
            floors.push(next_frame_binding_floor(*floors.last().unwrap(), activation.binding_scope_start, inherits));
        }
        floors
    }

    // The root and callable floors are captured when their evaluator owns the
    // lexical bindings. A seed or anonymous callable starts a new floor; an
    // effect block moves its caller's locals and inherits the caller's floor.
    // Never fall back to a world declaration for an identically named local.
    fn frame_integer_positions(&self, frames: &[FrameLocalValues], context: &EvalContext<'_>)
        -> Result<Vec<FrameIntegerPositions>, SnapshotFailure> {
        if frames.len() != self.stack.len() + 1 { return Err(SnapshotFailure::CustodyConflict); }
        let scope_count = context.binding_type_scopes.len();
        let mut result = vec![FrameIntegerPositions::new(); frames.len()];
        let floors = self.frame_binding_floors();
        for (index, frame) in frames.iter().enumerate() {
            let start = if index == 0 { self.root_binding_floor } else { self.stack[index - 1].binding_scope_start };
            let (Some(floor), Some(start)) = (floors[index], start) else {
                result[index] = lexical_paused_integer_positions(context.program, frame, &[])?;
                continue;
            };
            let end = match self.stack.get(index) {
                Some(next) => match next.binding_scope_start { Some(start) => start, None => {
                    result[index] = lexical_paused_integer_positions(context.program, frame, &[])?;
                    continue;
                } },
                None => scope_count,
            };
            if floor > start || start >= scope_count || end > scope_count || start > end {
                return Err(SnapshotFailure::CustodyConflict);
            }
            // In the root's unscoped case there is no LocalBodyScope. Other
            // floors must be represented by the restored lexical ownership.
            // If the caller is an opaque expression owner (for example a
            // separately captured lambda), an effect can prove only its own
            // declaration scope, above the inherited lexical floor.
            let effect_own_only = floor == start && index.checked_sub(1).and_then(|index| self.stack.get(index))
                .is_some_and(|activation| matches!(&activation.body, ActiveBody::Effect(_)));
            if index != 0 && floor != 0 && !effect_own_only
                && !context.local_body_scopes.iter().any(|scope| scope.type_floor == floor) {
                return Err(SnapshotFailure::CustodyConflict);
            }
            result[index] = lexical_paused_integer_positions(context.program, frame, &context.binding_type_scopes[floor..end])?;
        }
        Ok(result)
    }

    fn encode_owned_frame_locals(&self, root: &ValueBindings, context: &EvalContext<'_>, ordinary: bool) -> Result<Vec<u8>, SnapshotFailure> {
        let owned = self.saved_frame_locals(root)?;
        let positions = self.frame_integer_positions(&owned, context)?;
        encode_paused_locals_with_positions(&owned, &positions, ordinary)
    }

    fn restore_frame_locals(
        &mut self, root: &mut ValueBindings, bytes: &[u8], sealed_sha256: &[u8; 32], value_source: PausedViewSource<'_>,
    ) -> Result<(), SnapshotFailure> {
        let frames = check_paused_locals_supply_for(bytes, sealed_sha256, self.stack.len() + 1, value_source.ordinary)?;
        self.install_frame_locals(root, frames, value_source)
    }

    fn restore_owned_frame_locals(&mut self, root: &mut ValueBindings, bytes: &[u8], sealed_sha256: &[u8; 32], context: &EvalContext<'_>)
        -> Result<(), SnapshotFailure> {
        let value_source = PausedViewSource::context(context);
        let (frames, actual) = check_paused_locals_positions(bytes, sealed_sha256, self.stack.len() + 1, value_source.ordinary, true)?;
        if self.frame_integer_positions(&frames, context)? != actual { return Err(SnapshotFailure::CustodyConflict); }
        self.install_frame_locals(root, frames, value_source)
    }

    fn install_frame_locals(&mut self, root: &mut ValueBindings, frames: Vec<FrameLocalValues>, value_source: PausedViewSource<'_>) -> Result<(), SnapshotFailure> {
        let mut verified = Vec::new();
        for frame in frames {
            let locals = frame.into_iter().map(|(name, saved)| {
                let value = value_source.restore(&saved)?;
                Ok((name, value))
            }).collect::<Result<HashMap<_, _>, SnapshotFailure>>()?;
            verified.push(ValueBindings::from(locals));
        }
        // All frame values must be admitted before replacing any live map.
        let destinations = std::iter::once(root).chain(self.stack.iter_mut().map(|frame| frame.body.parts().0));
        for (destination, restored) in destinations.zip(verified) {
            *destination = restored;
        }
        Ok(())
    }

    fn new(initial: &'expr Expr) -> Self {
        Self {
            stack: Vec::new(),
            root_binding_floor: None,
            root_body: None,
            jobs: ExpressionJobs::default(),
            work: Some(ExpressionWork::Expression(ExpressionInput::Evaluate(initial, None))),
        }
    }

    fn from_body(body: BodyJobs<'expr>) -> Self {
        Self {
            stack: Vec::new(),
            root_binding_floor: None,
            root_body: Some(body),
            jobs: ExpressionJobs::default(),
            work: Some(ExpressionWork::Body(BodyInput::Start)),
        }
    }

    fn from_seed(body: Box<OpenSeedBody<'expr>>) -> Self {
        Self {
            stack: vec![ExpressionActivation {
                binding_scope_start: body.binding_scope_start,
                body: ActiveBody::Seed(body),
                caller: ExpressionJobs::default(),
            }],
            root_binding_floor: None,
            root_body: None,
            jobs: ExpressionJobs::default(),
            work: Some(ExpressionWork::Body(BodyInput::Start)),
        }
    }
}

struct CallArguments<'expr> {
    expression: &'expr Expr,
    arguments: &'expr [ddonirang_lang::ast::ArgBinding],
    name: &'expr str,
    order: std::vec::IntoIter<usize>,
    values: Vec<Option<Value>>,
    // Source identities are retained at the evaluation boundary, before later
    // argument expressions can change a binding read by an earlier argument.
    producers: Vec<Option<StorageProducer>>,
    expected_types: Vec<TypeRef>,
    pinned_function: Option<crate::function_call_graph::SourceCall>,
    generic_application: Option<SeedDef>,
}

fn static_ordinary_overload_call<'a>(program: &'a super::DdnProgram, call: NodeId, surface: &str)
    -> Option<&'a crate::function_call_graph::SourceCall>
{
    if program.ordinary_overloads.get(surface).is_none_or(|family| family.len() < 2) { return None; }
    program.numeric_constraint_plan.as_ref()?.source_calls.get(&call)
}
impl<'expr> CallArguments<'expr> {
    fn expected_types(arguments: &[ddonirang_lang::ast::ArgBinding], pins: Option<&[ParamPin]>) -> Vec<TypeRef> {
        arguments.iter().enumerate().map(|(slot, argument)| {
            pins.and_then(|pins| {
                if let Some(pin) = argument.resolved_pin.as_deref() {
                    pins.iter().find(|p| p.pin_name == pin)
                } else if arguments.len() == pins.len() { pins.get(slot) } else { None }
            }).map_or(TypeRef::Infer, |pin| pin.type_ref.clone())
        }).collect()
    }

    fn next(&mut self) -> Option<(usize, &'expr Expr, TypeRef)> {
        let slot = self.order.next()?;
        let argument = &self.arguments[slot];
        Some((slot, &argument.expr, self.expected_types[slot].clone()))
    }
}

struct BuiltinArguments<'expr> {
    expression: &'expr Expr,
    arguments: &'expr [ddonirang_lang::ast::ArgBinding],
    name: &'expr str,
    pins: &'static [&'static str],
    order: std::vec::IntoIter<usize>,
    values: Vec<Option<Value>>,
    source_reference: Option<super::source_snapshot_calls::PendingSnapshotReference>,
}

fn named_builtin_argument_pins(name: &str) -> Option<&'static [&'static str]> {
    use ddonirang_lang::stdlib::builtin_registry::{씨에스브이_읽기, 씨에스브이_쓰기, 제이슨_읽기, 제이슨_쓰기};
    let name = ddonirang_lang::stdlib::canonicalize_stdlib_alias(name);
    if let Some(export) = ddonirang_lang::stdlib::source_snapshot::resolve(name) {
        return Some(export.signature.params);
    }
    match name {
        씨에스브이_읽기 => Some(&["글", "열들"]),
        씨에스브이_쓰기 => Some(&["열들", "행들"]),
        제이슨_읽기 => Some(&["글", "씨"]),
        제이슨_쓰기 => Some(&["값"]),
        _ if name.starts_with("결정난수.") => ddonirang_lang::stdlib::deterministic_random_function_sigs()
            .into_iter().find(|signature| signature.name == name).map(|signature| signature.params),
        _ => None,
    }
}

fn builtin_argument_slot(name: &str, pins: &[&str], arguments: &[ddonirang_lang::ast::ArgBinding], index: usize) -> Option<usize> {
    let argument = arguments.get(index)?;
    if ddonirang_lang::stdlib::source_snapshot::resolve(name).is_some()
        && arguments.iter().all(|argument| argument.resolved_pin.is_none()) {
        return (index < pins.len()).then_some(index);
    }
    let pin = if ddonirang_lang::stdlib::canonicalize_stdlib_alias(name) == ddonirang_lang::stdlib::builtin_registry::제이슨_읽기 {
        ddonirang_lang::stdlib::json_read_argument_pin(argument)
    } else { argument.resolved_pin.as_deref() };
    pins.iter().position(|name| Some(*name) == pin)
}

impl<'expr> BuiltinArguments<'expr> {
    fn next(&mut self) -> Result<Option<(usize, &'expr Expr)>, EvalError> {
        use ddonirang_lang::stdlib::builtin_registry::제이슨_읽기;
        for index in self.order.by_ref() {
            let argument = &self.arguments[index];
            let slot = builtin_argument_slot(self.name, self.pins, self.arguments, index)
                .ok_or_else(|| EvalError::from(format!(
                    "E_CALL_PIN_UNKNOWN: {} 받는자리 이름이 필요합니다", self.name
                )))?;
            if self.values[slot].is_some() {
                return Err(format!("E_CALL_PIN_DUPLICATE: {}에 중복 받는자리가 있습니다", self.name).into());
            }
            if ddonirang_lang::stdlib::canonicalize_stdlib_alias(self.name) == 제이슨_읽기 && self.pins[slot] == "씨" {
                let ExprKind::Var(name) = &argument.expr.kind else {
                    return Err("E_DATA_TEXT_TYPE: 씨 받는자리에는 정적으로 해소할 씨 이름이 필요합니다".to_string().into());
                };
                self.values[slot] = Some(Value::String(name.clone()));
            } else {
                return Ok(Some((slot, &argument.expr)));
            }
        }
        Ok(None)
    }
}

struct MagnifierArguments<'expr> {
    expression: &'expr Expr,
    seed: SeedDef,
    recipe: ddonirang_lang::runtime::SealedViewRecipe,
    time: Option<&'expr Expr>,
}

fn resolve_result_table(
    program: &super::DdnProgram, expression: &Expr, shadowed: bool,
) -> Result<Option<crate::numeric_constraint_plan::ResolvedResultTableCall>, EvalError> {
    let registration = super::paused_view::checked_result_table_descriptor().map_err(EvalError::from)?;
    crate::numeric_constraint_plan::resolve_registered_result_table_call(
        crate::numeric_constraint_plan::ObservationSource::Runtime(program), expression, &registration, shadowed,
    ).map_err(EvalError::from)
}

fn resolve_magnifier<'expr>(
    program: &super::DdnProgram, expression: &'expr Expr,
) -> Result<(&'expr Expr, MagnifierArguments<'expr>), EvalError> {
    let ExprKind::Call { args, .. } = &expression.kind else {
        return Err("E_BOGAE_RECIPE_TYPE: 돋 호출이 필요합니다".to_string().into());
    };
    if !(2..=3).contains(&args.len()) {
        return Err("E_BOGAE_RECIPE_TYPE: 돋은 대상·보기법과 선택 시간 인자를 받습니다".to_string().into());
    }
    let target_arg = args.iter().find(|arg| arg.resolved_pin.as_deref() == Some("대상")).unwrap_or(&args[0]);
    let recipe_arg = args.iter().find(|arg| arg.resolved_pin.as_deref() == Some("보기법")).unwrap_or(&args[1]);
    let ExprKind::Var(name) = &recipe_arg.expr.kind else {
        return Err("E_BOGAE_RECIPE_UNSEALED: 보기법은 봉인 가능한 이름 있는 셈씨여야 합니다".to_string().into());
    };
    let seed = program.functions.get(name).cloned().ok_or_else(|| EvalError::from(
        "E_BOGAE_RECIPE_UNSEALED: 보기법 정의를 해소할 수 없습니다".to_string()))?;
    let overloaded = program.ordinary_overloads.iter().filter(|(_, rows)| rows.len() != 1)
        .map(|(name, _)| name.clone()).collect();
    let recipe = crate::bogae_recipe::seal(&seed, &program.source_identity, &program.functions, &overloaded)
        .map_err(EvalError::from)?;
    let time = if args.len() == 3 {
        Some(&args.iter().find(|arg| arg.resolved_pin.as_deref() == Some("시간")).unwrap_or(&args[2]).expr)
    } else { None };
    Ok((&target_arg.expr, MagnifierArguments { expression, seed, recipe, time }))
}

struct BarArguments<'expr> {
    expression: &'expr Expr,
    admitted: crate::authored_bogae::bar::BarCall,
    arguments: std::iter::Enumerate<std::slice::Iter<'expr, ddonirang_lang::ast::ArgBinding>>,
    unit: Option<String>,
    title: Option<String>,
}

impl<'expr> BarArguments<'expr> {
    fn next(&mut self) -> Option<(usize, &'expr Expr)> {
        let columns = self.admitted.columns_index;
        self.arguments.find(|(index, _)| *index != columns)
            .map(|(index, argument)| (index, &argument.expr))
    }

    fn accept(&mut self, index: usize, mut actual: Value) -> Result<(), EvalError> {
        let Value::String(value) = &mut actual else {
            return Err("E_CALL_TYPE_MISMATCH: 막대 단위·이름에는 글 값이 필요합니다".to_string().into());
        };
        let value = std::mem::take(value);
        if index == self.admitted.unit_index {
            self.unit = Some(value);
        } else if index == self.admitted.title_index {
            self.title = Some(value);
        }
        Ok(())
    }
}

struct SumArguments<'expr> {
    expression: &'expr Expr,
    owner: &'expr str,
    branch: &'expr str,
    remaining: std::slice::Iter<'expr, SumPayloadArgument>,
    schema: Vec<SumBranchPayload>,
    values: BTreeMap<String, Value>,
    producers: Vec<(usize, StorageProducer)>,
}

impl<'expr> SumArguments<'expr> {
    fn next(&mut self) -> Result<Option<(usize, &'expr Expr)>, EvalError> {
        let Some(argument) = self.remaining.next() else { return Ok(None) };
        let slot = self.schema.iter().position(|field| field.binder == argument.pin)
            .ok_or_else(|| EvalError::from(format!(
                "E_SUM_BRANCH_PAYLOAD_PIN: `{}.${}` 값 이름이 일치하지 않습니다",
                self.owner, self.branch,
            )))?;
        if self.values.contains_key(&argument.pin) {
            return Err("E_SUM_BRANCH_PAYLOAD_DUPLICATE: 값 이름이 중복되었습니다".to_string().into());
        }
        Ok(Some((slot, &argument.value)))
    }

    fn finish(self) -> Value {
        Value::SumBranch {
            owner: self.owner.to_owned(),
            branch: self.branch.to_owned(),
            payload: self.values.into(),
        }
    }
}

enum AggregateArguments<'expr> {
    List {
        remaining: std::slice::Iter<'expr, Expr>,
        values: Vec<Value>,
        element_type: Option<String>,
    },
    Tuple { remaining: std::slice::Iter<'expr, Expr>, values: Vec<Value> },
    Pack {
        remaining: std::slice::Iter<'expr, (String, Expr)>,
        values: BTreeMap<String, Value>,
    },
    Injection {
        remaining: std::slice::Iter<'expr, (String, Expr)>,
        values: BTreeMap<String, Value>,
    },
}

impl<'expr> AggregateArguments<'expr> {
    fn next(
        &mut self, context: &EvalContext<'_>,
    ) -> Result<Option<(Option<&'expr str>, &'expr Expr)>, EvalError> {
        match self {
            Self::List { remaining, .. } | Self::Tuple { remaining, .. } => {
                let Some(child) = remaining.next() else { return Ok(None) };
                context.work_cost.borrow_mut().charge_element_visits(1)?;
                Ok(Some((None, child)))
            }
            Self::Pack { remaining, values } => {
                let Some((key, child)) = remaining.next() else { return Ok(None) };
                context.work_cost.borrow_mut().charge_element_visits(1)?;
                if values.contains_key(key) {
                    return Err(format!("묶음 키 '{}'{particle} 중복되었습니다", key, particle = ddonirang_lang::name_particle(&key, "가")).into());
                }
                Ok(Some((Some(key), child)))
            }
            Self::Injection { remaining, values } => {
                let Some((key, child)) = remaining.next() else { return Ok(None) };
                if values.contains_key(key) {
                    return Err(format!("주입 키 '{}'{particle} 중복되었습니다", key, particle = ddonirang_lang::name_particle(&key, "가")).into());
                }
                Ok(Some((Some(key), child)))
            }
        }
    }

    /// `scene_pair` lets the members of a pair written inside a scene call keep
    /// their own kinds. The scene projects each of them by itself.
    fn push(&mut self, key: Option<&str>, value: Value, scene_pair: bool) -> Result<(), EvalError> {
        match self {
            Self::List { values, .. } if scene_pair => values.push(value),
            Self::List { values, element_type, .. } => {
                let actual = super::collection_element_type_key(&value);
                if let Some(expected) = element_type {
                    if expected != &actual {
                        return Err(EvalError::TypeMismatch {
                            pin: "차림 원소".to_string(),
                            expected: values.first().map_or_else(|| expected.clone(), super::collection_element_type_label),
                            actual: super::collection_element_type_label(&value),
                            original_span: None,
                        });
                    }
                } else {
                    *element_type = Some(actual);
                }
                values.push(value);
            }
            Self::Tuple { values, .. } => values.push(value),
            Self::Pack { values, .. } | Self::Injection { values, .. } => {
                values.insert(key.expect("pack job supplies a field key").to_owned(), value);
            }
        }
        Ok(())
    }

    fn finish(self) -> Value {
        match self {
            Self::List { values, .. } => Value::List(values),
            Self::Tuple { values, .. } => Value::Tuple(values),
            Self::Pack { values, .. } | Self::Injection { values, .. } => Value::Pack(values),
        }
    }
}

pub(super) enum SelectionEvaluation<'expr> {
    Single {
        expression: Option<&'expr Expr>,
        static_index: Option<usize>,
        value: Option<Value>,
    },
    FixedRange { start: u64, end: u64 },
    DynamicRange { remaining: std::array::IntoIter<&'expr Expr, 2>, bounds: Vec<Value> },
    Axes { remaining: std::slice::Iter<'expr, TensorAxisSelector>, values: Vec<TensorSelector> },
}

impl<'expr> SelectionEvaluation<'expr> {
    fn paused_position(&self) -> SelectionPosition {
        match self {
            Self::Single { expression, static_index, value } => SelectionPosition::Single {
                remaining: expression.map(|expression| expression.id),
                static_index: *static_index,
                evaluated: value.is_some(),
            },
            Self::FixedRange { start, end } => SelectionPosition::FixedRange { start: *start, end: *end },
            Self::DynamicRange { remaining, bounds } => SelectionPosition::DynamicRange {
                remaining: remaining.as_slice().iter().map(|expression| expression.id).collect(),
                evaluated_bounds: bounds.len(),
            },
            Self::Axes { remaining, values } => SelectionPosition::Axes {
                remaining: remaining.as_slice().iter().map(|axis| match axis {
                    TensorAxisSelector::Index(expression) => SelectionAxisPosition::Expression(expression.id),
                    TensorAxisSelector::Range { start, end } => SelectionAxisPosition::Range { start: *start, end: *end },
                    TensorAxisSelector::Full => SelectionAxisPosition::Full,
                }).collect(),
                evaluated: values.iter().map(|axis| match axis {
                    TensorSelector::Index(index) => SelectionAxisPosition::Index(*index),
                    TensorSelector::Range { start, end } => SelectionAxisPosition::Range { start: *start, end: *end },
                    TensorSelector::Full => SelectionAxisPosition::Full,
                }).collect(),
            },
        }
    }

    pub(super) fn new(selection: &IndexedSelectionExpr<'expr>, epoch: ddonirang_lang::SourceEpoch) -> Self {
        let expression = match *selection {
            IndexedSelectionExpr::Single(expression) => expression,
            IndexedSelectionExpr::Axes([TensorAxisSelector::Index(expression)]) => expression.as_ref(),
            IndexedSelectionExpr::Axes([TensorAxisSelector::Range { start, end }]) => {
                return Self::FixedRange { start: *start, end: *end };
            }
            IndexedSelectionExpr::Axes(axes) => {
                return Self::Axes { remaining: axes.iter(), values: Vec::with_capacity(axes.len()) };
            }
        };
        if let ExprKind::Call { func, args } = &expression.kind {
            if let [first, second, _] = args.as_slice() {
                if func == "표준.범위" {
                    return Self::DynamicRange {
                        remaining: [&first.expr, &second.expr].into_iter(),
                        bounds: Vec::with_capacity(2),
                    };
                }
            }
        }
        Self::Single {
            expression: Some(expression),
            static_index: crate::source_analysis::static_tuple_index(expression, epoch),
            value: None,
        }
    }

    pub(super) fn next(&mut self) -> Option<&'expr Expr> {
        match self {
            Self::Single { expression, .. } => expression.take(),
            Self::FixedRange { .. } => None,
            Self::DynamicRange { remaining, .. } => remaining.next(),
            Self::Axes { remaining, values } => {
                for axis in remaining {
                    match axis {
                        TensorAxisSelector::Index(expression) => return Some(expression.as_ref()),
                        TensorAxisSelector::Range { start, end } => {
                            values.push(TensorSelector::Range { start: *start, end: *end });
                        }
                        TensorAxisSelector::Full => values.push(TensorSelector::Full),
                    }
                }
                None
            }
        }
    }

    pub(super) fn accept(&mut self, evaluated: Value) -> Result<(), EvalError> {
        match self {
            Self::Single { value, .. } => *value = Some(evaluated),
            Self::DynamicRange { bounds, .. } => bounds.push(evaluated),
            Self::Axes { values, .. } => {
                values.push(TensorSelector::Index(value_to_tensor_index(&evaluated)? as u64));
            }
            Self::FixedRange { .. } => unreachable!("constant range has no expression"),
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<EvaluatedIndexedSelection, EvalError> {
        Ok(match self {
            Self::Single { static_index, value, .. } => EvaluatedIndexedSelection::Single {
                value: value.expect("single selection evaluated its expression"), static_index,
            },
            Self::FixedRange { start, end } => EvaluatedIndexedSelection::Range {
                start, end, dynamic: false,
            },
            Self::DynamicRange { bounds, .. } => {
                let [start, end] = bounds.as_slice() else {
                    unreachable!("dynamic range evaluated two endpoints");
                };
                EvaluatedIndexedSelection::Range {
                    start: value_to_tensor_index(start)? as u64,
                    end: value_to_tensor_index(end)? as u64,
                    dynamic: true,
                }
            }
            Self::Axes { values, .. } => EvaluatedIndexedSelection::Axes(values),
        })
    }
}

struct ProductArguments<'expr> {
    expression: &'expr Expr,
    owner: &'expr str,
    registered: Option<crate::authored_project::registration::ResolvedConstructorV1>,
    params: Vec<ParamPin>,
    remaining: std::slice::Iter<'expr, ddonirang_lang::ArgBinding>,
    values: BTreeMap<String, Value>,
    producers: Vec<(usize, StorageProducer)>,
}

impl<'expr> ProductArguments<'expr> {
    fn next(&mut self) -> Result<Option<(usize, &'expr Expr)>, EvalError> {
        let Some(field) = self.remaining.next() else { return Ok(None) };
        let name = field.resolved_pin.as_deref().ok_or_else(|| EvalError::from(
            "E_PRODUCT_NAMED_FIELD_REQUIRED: 구성 필드 이름이 없습니다".to_string(),
        ))?;
        let slot = self.params.iter().position(|candidate| candidate.pin_name == name)
            .ok_or_else(|| EvalError::from("E_PRODUCT_FIELD_UNKNOWN: 알려지지 않은 구성 필드입니다".to_string()))?;
        if self.values.contains_key(name) {
            return Err("E_PRODUCT_FIELD_DUPLICATE: 구성 필드가 중복되었습니다".to_string().into());
        }
        Ok(Some((slot, &field.expr)))
    }

    fn accept(&mut self, context: &EvalContext<'_>, slot: usize, value: Value) -> Result<(), EvalError> {
        let expected = &self.params[slot];
        let name = &expected.pin_name;
        if let Some(registered) = &self.registered {
            let field = registered.slots.iter().find(|field| &field.label == name)
                .ok_or_else(|| EvalError::from("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 붙이 정체가 없습니다".to_string()))?;
            resource_value_from_typed_value(&value, &field.kind)?;
        } else if let Err(detail) = context.check_value_type(&value, &expected.type_ref) {
            return Err(type_mismatch_error(name, &detail.expected, &detail.actual));
        }
        self.values.insert(name.clone(), value);
        Ok(())
    }
}

struct ProgressionArguments<'expr> {
    remaining: std::slice::Iter<'expr, ddonirang_lang::ast::ArgBinding>,
    values: BTreeMap<Option<&'expr str>, i64>,
}

impl<'expr> ProgressionArguments<'expr> {
    fn add(&mut self, pin: Option<&'expr str>, value: Value) -> Result<(), EvalError> {
        let invalid = || EvalError::from("E_PROGRESSION_RANGE_TYPE: 범위에는 바른수만 쓸 수 있습니다".to_string());
        let whole = super::numeric_values::whole_range_bound(&value).ok_or_else(invalid)?;
        let integer = num_traits::ToPrimitive::to_i64(&whole).ok_or_else(|| EvalError::from(
            "E_PROGRESSION_RANGE_LIMIT: 범위의 시작·끝앞·간격은 64비트 정수 범위 안에서 적으세요.".to_owned()
        ))?;
        self.values.insert(pin, integer);
        Ok(())
    }
}

enum ExpressionCallStart<'expr> {
    Prepared(PreparedExpressionCall),
    Arguments(Box<CallArguments<'expr>>),
    Builtin(Box<BuiltinArguments<'expr>>),
    NumberConversion { source: &'expr Expr, binary64: bool },
    Bar(Box<BarArguments<'expr>>),
    Magnifier { target: &'expr Expr, call: Box<MagnifierArguments<'expr>> },
    ResultTableTime {
        source: &'expr Expr,
        selection: Option<Box<ddonirang_lang::runtime::ResultTableSelection>>,
    },
    XyDisplay { display: &'expr Expr, selection: Box<ddonirang_lang::runtime::XySelection> },
    CollectionTransform { input: &'expr Expr, name: &'expr str },
    Progression(Box<ProgressionArguments<'expr>>),
}

impl ExpressionCallStart<'_> {
    fn ready(value: Value) -> Self {
        Self::Prepared(PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(value)))
    }

    fn direct(call: PreparedRuntimeCall) -> Self {
        Self::Prepared(PreparedExpressionCall::Direct(call))
    }
}

// F4: only the selected expression arm owns its scratch frame.
// The authored match is a tail result: early return and ? still return the same result.
#[inline(never)]
fn in_expression_frame<F>(arm: F) -> Result<Value, EvalError>
where
    F: FnOnce() -> Result<Value, EvalError>,
{
    arm()
}

enum PreparedExpressionCall {
    Direct(PreparedRuntimeCall),
    RefreshCaller {
        call: PreparedRuntimeCall,
        resource_backed_names: Vec<String>,
        location: Option<SourceSpan>,
    },
}

impl<'a> EvalContext<'a> {
    fn compatibility_keyboard_value(&mut self,locals:&ValueBindings,expr:&Expr)
        ->Result<Option<Value>,EvalError> {
        if self.program.program.source_epoch!=ddonirang_lang::SourceEpoch::PreV25{return Ok(None);}
        let Some((kind,key))=crate::geoul_snapshot::legacy_keyboard_query(expr)else{return Ok(None);};
        // A real local/committed value keeps its ordinary typed field path.
        if locals.contains_key("샘") || self.resources.contains_key("샘") || self.committed_resource_exists("샘"){return Ok(None);}
        if self.logical_input.is_some(){return Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 논리 입력 원문은 물리 입력 자원을 읽지 않습니다".to_string().into());}
        let held=crate::input_tape::runtime_keys_to_tape_mask(self.input.keys_pressed);
        let previous=crate::input_tape::runtime_keys_to_tape_mask(self.input.prev_keys_pressed);
        let pressed=self.control_pressed.map(crate::input_tape::runtime_keys_to_tape_mask).unwrap_or((!previous)&held);
        let released=self.control_released.map(crate::input_tape::runtime_keys_to_tape_mask).unwrap_or(previous&(!held));
        let path=format!("샘.키보드.{kind}.{key}");
        let entries=crate::geoul_snapshot::project_keyboard_state(held,pressed,released);
        self.work_cost.borrow_mut().charge_element_visits(entries.len())?;
        let Some(entry)=entries.iter().find(|entry|entry.key==path)else{
            return Err(EvalError::FieldAccess{code:"E_INPUT_KEY_UNSUPPORTED",message:format!("등록된 키보드 입력을 찾을 수 없습니다: {key}"),span:(expr.span.start,expr.span.end)});
        };
        self.input_reads.borrow_mut().insert("keys_pressed".into());
        if kind!="누르고있음" && self.control_pressed.is_some(){self.input_reads.borrow_mut().insert("control_events".into());}
        match entry.value {
            crate::geoul_snapshot::SnapshotStateValue::Number(value)=>Ok(Some(Value::Fixed64(Fixed64::from_i64(value)))),
            _=>Err("E_INPUT_PROJECTION_TYPE: 키보드 입력의 실제 형식이 다릅니다".to_string().into()),
        }
    }
    fn freeze_function_sources(&mut self,graph:&crate::function_call_graph::CheckedGraph)->Result<Arc<BTreeMap<ddonirang_lang::NodeId,Value>>,EvalError>{
        let mut captured=BTreeMap::new();
        for binding in graph.globals(){
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            let value=self.source_root_values.borrow().get(&binding.declaration).cloned()
                .ok_or_else(||EvalError::from("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 실제 원문 선언이 아직 값을 공급하지 않았습니다".to_string()))?;
            ddonirang_lang::runtime::check_value_type(&value,&binding.kind).map_err(|_|EvalError::from("E_FUNCTION_CALLEE_CAPTURE_SOURCE_REQUIRED: 실제 선언 씨와 갈무리 값이 다릅니다".to_string()))?;
            if value.contains_transient_subject_view()||!anonymous_capture_data_allowed(&value){return Err("E_FUNCTION_CAPTURE_AUTHORITY_REQUIRED: 바깥 원문의 자원·권한·읽기 문맥을 암묵 복사할 수 없습니다".to_string().into());}
            captured.insert(binding.declaration,value);
        }
        Ok(Arc::new(captured))
    }

    // Shared argument evaluation only. This is not DDL/source admission.
    // Public B1 dispatch stays disabled until reviewed material and a real
    // source-owned Bool/Definition/Pin binding supply this private consumer.
    fn eval_logic_arguments(
        &mut self,locals:&mut ValueBindings,args:&[&Expr],
        policy:ddonirang_lang::stdlib::logic_callable_registration_r1::LogicEvaluationPolicy,
        slots:&[usize], locate_operand: bool,
    )->Result<Result<Vec<Value>,bool>,EvalError>{
        use ddonirang_lang::stdlib::logic_callable_registration_r1::LogicEvaluationPolicy as P;
        let count=if policy==P::UnaryEager{1}else{2};
        if args.len()!=count||slots.len()!=count||slots.iter().any(|&i|i>=args.len())
            ||slots.iter().copied().collect::<std::collections::BTreeSet<_>>().len()!=count {
            return Err("E_LOGIC_ARGUMENT_BINDING: 받는자리 결속이 다릅니다".to_string().into());
        }
        let left_expr = args[slots[0]];
        let left = self.eval_expr(locals, left_expr)?;
        let truth = is_truthy(&left).map_err(|error| {
            if locate_operand { self.locate_logic_operand(error, left_expr) } else { error }
        })?;
        if (policy==P::AndShortCircuit&&!truth)||(policy==P::OrShortCircuit&&truth){return Ok(Err(truth));}
        let mut values=vec![left];
        if count==2{values.push(self.eval_expr(locals,args[slots[1]])?);}
        Ok(Ok(values))
    }

    fn locate_logic_operand(&self, error: EvalError, operand: &Expr) -> EvalError {
        if matches!(error, EvalError::ConditionType) {
            if let Some(location) = self.source_span_for_expr(operand) {
                return EvalError::SourceLocated {
                    error: Box::new(error),
                    span: (operand.span.start, operand.span.end),
                    line: location.start_line,
                    column: location.start_col.unwrap_or(1),
                };
            }
        }
        error
    }

    fn eval_registered_logic_operands(
        &mut self,locals:&mut ValueBindings,expr:&Expr,args:&[&Expr],
        source_scope:&crate::authored_project::registration::CheckedLogicSourceScope,
        definition:&[u8;32],pins:&[[u8;32]],
    )->Result<Value,EvalError>{
        // Actual retained source/Bool context must agree before evaluating input.
        // This still does not supply DDL activation or resolve a source target.
        source_scope.verify_program(self.program,expr).map_err(EvalError::from)?;
        let descriptor=source_scope.definition(definition).map_err(EvalError::from)?;
        let slots=descriptor.argument_slots(definition,pins).map_err(EvalError::from)?;
        // The qualified call already carries an exact builtin Definition/Pin
        // binding. An unrelated local or user definition with the canonical
        // selector's spelling cannot shadow that owner. eval_call's fixed Bool
        // intrinsic arm runs before user-function fallback; lexical alias
        // collisions remain checked by the common source resolver above.
        match self.eval_logic_arguments(locals,args,descriptor.evaluation_policy(),&slots,true)?{
            Err(truth)=>{self.work_cost.borrow_mut().charge_dispatch()?;Ok(Value::Bool(truth))},
            // Reuse the real existing Bool intrinsic, limits and work meter.
            // The canonical name is a dispatch selector after checked identity,
            // never Japanese spelling/string substitution as authority.
            Ok(values) => self.eval_call(locals, descriptor.name(), values, self.source_span_for_expr(expr))
                .map_err(|error| match slots.get(1) {
                    // The left operand was already checked. Intrinsic dispatch
                    // preserves its metering and only checks a reached RHS.
                    Some(&index) => self.locate_logic_operand(error, args[index]),
                    None => error,
                }),
        }
    }

    /// Columns are checked source references. Only the optional time is evaluated.
    fn start_checked_result_table<'expr>(
        &mut self,
        expr: &'expr Expr,
        admitted: crate::numeric_constraint_plan::ResolvedResultTableCall,
    ) -> Result<ExpressionCallStart<'expr>, EvalError> {
        let (time, selection) = admitted.into_parts(&self.program.program, expr)
            .map_err(EvalError::from)?;
        let ExprKind::Call { args, .. } = &expr.kind else {
            return Err("E_AUTHORED_BOGAE: 검사한 결과표 호출이 아닙니다".to_string().into());
        };
        if let Some(index) = time {
            let argument = args.get(index).ok_or_else(|| EvalError::from(
                "E_AUTHORED_BOGAE: 검사한 시간 받는자리가 없습니다".to_string()
            ))?;
            return Ok(ExpressionCallStart::ResultTableTime {
                source: &argument.expr,
                selection: selection.map(Box::new),
            });
        }
        self.finish_checked_result_table(selection, None).map(ExpressionCallStart::ready)
    }

    fn finish_checked_result_table(
        &mut self,
        selection: Option<ddonirang_lang::runtime::ResultTableSelection>,
        policy: Option<ddonirang_lang::runtime::BogaeTimePolicy>,
    ) -> Result<Value, EvalError> {
        use ddonirang_lang::runtime::ViewValue;
        self.work_cost.borrow_mut().charge_dispatch()?;
        builtin_work_cost_rule("표준보기.결과표")?;
        if let Some(selected)=selection.as_ref() {
            self.work_cost.borrow_mut().charge_element_visits(selected.columns().len())?;
        }
        let view=match selection {
            Some(selected)=>ViewValue::SelectedResultTable(selected),
            None=>ViewValue::ResultTable,
        };
        Ok(Value::View(match policy {
            Some(policy)=>ViewValue::Timed {view:Box::new(view),policy},
            None=>view,
        }))
    }

    fn eval_admitted_exact_formula_call(&mut self,locals:&ValueBindings,expr:&Expr,args:&[Value])->Result<Value,EvalError> {
        let integer_inputs=self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan|plan.exact_formula_calls.get(&expr.id))
            .ok_or_else(||EvalError::from("정확 수식의 정적 평가 문맥이 없습니다".to_string()))?.clone();
        // Keep builtin registration, input validation, metering and diagnostic
        // handling on the same product dispatch path as ordinary evaluation.
        self.eval_call_with_context(locals,"풀기",args.to_vec(),self.source_span_for_expr(expr),
            Some(super::formula_values::FormulaCallKind::Required(integer_inputs)),None,None)
    }

    fn settled_formula_use(&self, expr: &Expr) -> Option<super::formula_values::FormulaCallKind> {
        self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.formula_uses.get(&expr.id))
            .cloned().map(super::formula_values::FormulaCallKind::Settled)
    }
    pub(super) fn eval_expr_expected(
        &mut self, locals: &mut ValueBindings, expr: &Expr, expected: &TypeRef,
    ) -> Result<Value, EvalError> {
        if let (TypeRef::Function{..},ExprKind::SeedLiteral{..})=(expected,&expr.kind) {
            if self.program.program.source_epoch!=ddonirang_lang::SourceEpoch::V25{return self.eval_expr(locals,expr);}
            let mut value=self.eval_expr(locals,expr)?;
            if let Value::Lambda(lambda)=&mut value {
                lambda.anonymous_target=Some(std::sync::Arc::new(ddonirang_lang::runtime::AnonymousFunctionTarget::from_expected(&self.program.source_identity,expr,expected)?));
            }
            return Ok(value);
        }
        if let (TypeRef::Function{..},ExprKind::Var(name))=(expected,&expr.kind) {
            if !locals.contains_key(name) && self.get_resource(name).is_none() {
                // Seal from the actual authored canonical definition once.
                // No ordinary callable name lookup takes place at application.
                for _ in &self.program.program.items {self.work_cost.borrow_mut().charge_dispatch()?;}
                let target=ddonirang_lang::runtime::NamedFunctionTarget::from_expected(
                    &self.program.program,&self.program.source_identity,name,expected)?;
                if target.definition().body.is_some() && self.program.numeric_constraint_plan.as_ref()
                    .and_then(|plan|plan.function_graphs.get(target.definition().id)).is_none(){
                    return Err("E_FUNCTION_CALL_SOURCE: 실제 이름 있는 함수의 원문·효과 그래프가 필요합니다".to_string().into());
                }
                self.work_cost.borrow_mut().note_created_identity()?;
                let graph=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.function_graphs.get(target.definition().id));
                let captured_sources=graph.as_ref().map(|graph|self.freeze_function_sources(graph)).transpose()?.unwrap_or_default();
                return Ok(Value::Lambda(LambdaValue { captured_sources,captured_storage:Default::default(),anonymous_target:None,id:next_lambda_id(),
                    param:target.definition().params.iter().map(|pin|pin.pin_name.as_str()).collect::<Vec<_>>().join(","),
                    body:expr.clone(),captured:HashMap::new(),named_target:Some(std::sync::Arc::new(target))}));
            }
        }
        if let Some(plan) = &self.program.numeric_constraint_plan {
            // The admitted compilation owns literal goals and RD-083 uses.
            let widen = plan.integer_widenings.contains(&expr.id)
                && matches!(expected, TypeRef::Named(name)
                    if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "나눔수");
            let value = self.eval_expr(locals, expr)?;
            if widen {
                return Self::widen_integer_value(value);
            }
            return Ok(value);
        }
        let rational = matches!(expected, TypeRef::Named(name)
            if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "나눔수");
        if !rational || !Self::source_numeric_literal_tree(expr) { return self.eval_expr(locals, expr); }
        // F5-GA[LITERAL-JOBS]: 닫힌 literal 트리만 들어오며, 자식 완료 뒤 부모 Job가 실행된다.
        // F5-GA[LITERAL-JOBS]: leaf 1값, 이항 2값→1값, 음수 1값→1값이므로 pop은 충분하다.
        // F5-GA[LITERAL-KIND]: leaf와 음수의 성공 결과는 make_rational_pack_from_big_rational의 Rational이다.
        // F5-GA[LITERAL-KIND]: 허용 이항 +,-,*,/는 Rational을 exact 경로에서 처리하고 Rational로 반환한다.
        // F5-GA[LITERAL-KIND]: 이 성공 경로의 exact_numeric_from_value는 항상 Some이다.
        // F5-GA[LITERAL-JOBS]: ? 오류는 즉시 반환한다. 내부 생성자·할당·산술 실패까지 안전하다는 뜻은 아니다.
        enum Job<'a> { Expr(&'a Expr), Op(&'a str), Negate }
        let mut jobs = vec![Job::Expr(expr)];
        let mut values = Vec::new();
        while let Some(job) = jobs.pop() {
            match job {
                Job::Expr(node) => {
                    self.work_cost.borrow_mut().charge_dispatch()?;
                    if let Some(operand) = node.source_negated_operand() {
                        jobs.push(Job::Negate); jobs.push(Job::Expr(operand));
                    } else if let ExprKind::Infix { left, op, right } = &node.kind {
                        jobs.push(Job::Op(op)); jobs.push(Job::Expr(right)); jobs.push(Job::Expr(left));
                    } else {
                        values.push(super::numeric_values::make_rational_with_intent(
                            &self.source_literal_exact(node)?, super::numeric_values::literal_display_intent(node)));
                    }
                }
                Job::Op(op) => {
                    let right = values.pop().expect("right operand");
                    let left = values.pop().expect("left operand");
                    values.push(self.eval_infix(op, left, right)?);
                }
                Job::Negate => {
                    let operand = values.pop().expect("negative operand");
                    let exact = exact_numeric_from_value(&operand)?.expect("exact negative operand");
                    values.push(super::numeric_values::make_rational_with_intent(
                        &-exact.value, super::numeric_values::value_display_intent(&operand)));
                }
            }
        }
        let value = values.pop().expect("exact expression root");
        let exact = exact_numeric_from_value(&value)?.expect("exact expression result");
        // Denominator one still has the expected rational owner (RD-076).
        Ok(super::numeric_values::make_rational_with_intent(
            &exact.value, super::numeric_values::value_display_intent(&value)))
    }

    /// The one use that asked for another numeric kind reads it here. The
    /// producer's own value is unchanged.
    fn convert_numeric_use(value: Value, kind: crate::numeric_constraint_plan::NumericKind) -> Result<Value, EvalError> {
        use crate::numeric_constraint_plan::NumericKind;
        match (kind, &value) {
            (NumericKind::Rational, Value::Rational(_)) => Ok(value),
            (NumericKind::Rational, _) => Self::widen_integer_value(value),
            // The name's saved form is a fraction; this read needs the integer
            // that its own block wrote.
            (NumericKind::Integer, Value::Rational(rational)) if rational.ratio().is_integer() =>
                Ok(super::numeric_values::make_integer_value(&rational.ratio().to_integer())),
            (NumericKind::Integer, Value::Rational(_)) =>
                Err("E_TYPE_MISMATCH: 바른수로 읽는 이름에 정수가 아닌 나눔수가 들어 있습니다".to_string().into()),
            (NumericKind::Exact, _) => super::numeric_values::bind_declared_exact_number(value, &kind.type_ref()),
            (NumericKind::Approximate, Value::ExactNumber(exact)) => crate::scene_value::exact_number_to_fixed64(exact).map(Value::Fixed64)
                .ok_or_else(|| "E_NUMERIC_CONVERSION_RANGE: 이 정확수는 수로 나타낼 수 있는 범위를 벗어났습니다".to_string().into()),
            // The nearest 수, as a written 3/5 and a 수 quotient already give.
            (NumericKind::Approximate, Value::Rational(rational)) =>
                ddonirang_numeric::round_scaled_ratio_to_i64(rational.ratio(), Fixed64::ONE_RAW as u64)
                    .map(|raw| Value::Fixed64(Fixed64::from_raw_i64(raw)))
                    .ok_or_else(|| ddonirang_core::ArithmeticFaultKind::Overflow.into()),
            (NumericKind::Approximate, Value::Integer(_)) =>
                super::numeric_values::value_to_fixed64_coerce(&value).map(Value::Fixed64),
            _ => Ok(value),
        }
    }

    fn widen_integer_value(value: Value) -> Result<Value, EvalError> {
        let integer = match value {
            Value::Fixed64(integer) if integer.frac_part() == 0 => BigInt::from(integer.int_part()),
            Value::Integer(ref integer) => integer.integer().clone(),
            _ => return Err("E_TYPE_MISMATCH: 바른수 넓히기의 원래 값이 바른수 표현과 다릅니다".to_string().into()),
        };
        Ok(super::numeric_values::make_rational_with_intent(&BigRational::from_integer(integer),
            ddonirang_core::saved_rational::ExactDisplayIntent::Neutral))
    }

    // Resolve authored type owners, never guess a numeric kind from an
    // integral Fixed64 payload. Literal-only division remains undecided.
    pub(super) fn comparison_operand_type(&self, locals: &ValueBindings, expr: &Expr) -> Option<ddonirang_core::platform::RecordFieldType> {
        if let Some(plan) = &self.program.numeric_constraint_plan {
            return plan.position_types.get(&expr.id).cloned();
        }
        use ddonirang_lang::runtime::record_type_identity;
        let mut bare = expr;
        while let Some(operand) = bare.source_negated_operand() { bare = operand; }
        if matches!(bare.kind, ExprKind::Literal(_)) { return None; }
        let mut bindings = std::collections::BTreeMap::new();
        let mut calls = std::collections::BTreeMap::new();
        let mut pending = vec![expr];
        while let Some(node) = pending.pop() {
            match &node.kind {
                ExprKind::Var(name) => {
                    let local = self.binding_type_scopes.last().and_then(|scope| scope.get(name));
                    let owner = local.or_else(|| (!locals.contains_key(name)).then(||
                        self.binding_type_scopes.first().and_then(|scope| scope.get(name))).flatten());
                    let kind = owner.and_then(|(kind, _)| record_type_identity(kind, &self.program.record_schemas).ok())
                        .or_else(|| (self.binding_type_scopes.len() == 1 || !locals.contains_key(name))
                            .then(|| self.tuple_type_plan.expected(name).cloned()).flatten());
                    if let Some(kind) = kind { bindings.insert(name.clone(), kind); }
                }
                ExprKind::Call { func, .. } if !locals.contains_key(func) && !self.resources.contains_key(func) => {
                    let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                    if crate::work_cost::builtin_work_cost_rule(canonical).is_ok_and(|rule| rule.is_none()) {
                        let kind = self.program.functions.get(func).and_then(|seed| seed.result_type.as_ref())
                            .and_then(|kind| record_type_identity(kind, &self.program.record_schemas).ok());
                        calls.insert(func.clone(), kind);
                    }
                }
                ExprKind::Infix { left, right, .. } => { pending.push(left); pending.push(right); }
                ExprKind::SelectionPlace { target, .. } => pending.push(target),
                ExprKind::MultiAxisSelection(selection) => pending.push(&selection.target),
                ExprKind::TupleConstructor { elements } => pending.extend(elements),
                _ => {}
            }
        }
        crate::tuple_saved_type_plan::expression_type_from_owners(expr, bindings, &calls, self.program.program.source_epoch)
    }

    pub(super) fn inferred_expression_binding_type(&self, locals: &ValueBindings, expr: &Expr, value: &Value) -> TypeRef {
        // Absence initializes no inferred payload type. Keep the existing
        // inferred_binding_type rule before considering a source projection.
        if matches!(value,Value::None) {return TypeRef::Infer;}
        // Inferred 차림 keeps its existing coarse runtime category. Private
        // homogeneous source evidence authorizes numeric consumers, not a
        // permanent List<T> declaration that bans ordinary heterogeneous use.
        // Explicitly declared List<T> still uses its separate declaration gate.
        if matches!(value,Value::List(_)) {return inferred_binding_type(value);}
        if let Some(kind) = self.program.numeric_constraint_plan.as_ref().and_then(|plan| plan.expressions.get(&expr.id)) {
            return kind.clone();
        }
        // Copy an already-issued owner through a binding, not a default for a
        // literal nor a guess from Fixed64 bits. R2 monomorphic inference is not
        // implemented here. A caller's same-spelled local is never consulted.
        if let Some(ddonirang_core::platform::RecordFieldType::Named { ref name }) = self.comparison_operand_type(locals, expr) {
            let canonical = ddonirang_lang::stdlib::canonicalize_type_alias(name);
            if matches!(canonical, "바른수" | "셈수" | "8셈수" | "나눔수" | "큰바른수" | "곱수") {
                let kind = TypeRef::Named(canonical.into());
                if check_value_type(value, &kind).is_ok() { return kind; }
            }
        }
        inferred_binding_type(value)
    }

    fn formula_answer_type(&self, expr: &Expr) -> Option<&ddonirang_core::platform::RecordFieldType> {
        self.program.numeric_constraint_plan.as_ref()?.formula_answer_types.get(&expr.id)
    }

    /// Order the answer of a formula by value. It is read as a fraction beside
    /// other exact numbers, and as the nearest 수 beside a 수.
    fn align_formula_answers(&self, operands: &mut [(&Expr, &mut Value)]) -> Result<(), EvalError> {
        use crate::numeric_constraint_plan::NumericKind;
        if !operands.iter().any(|(expr, _)| self.formula_answer_type(expr).is_some())
            || !operands.iter().any(|(_, value)| matches!(value, Value::Rational(_)))
            || !operands.iter().all(|(_, value)| matches!(value, Value::Fixed64(_) | Value::Integer(_) | Value::Rational(_))) { return Ok(()); }
        let exact = operands.iter().all(|(expr, value)| match &**value {
            Value::Fixed64(number) => self.formula_answer_type(expr).is_some()
                || number.frac_part() == 0 && !self.program.numeric_constraint_plan.as_ref()
                    .and_then(|plan| plan.expressions.get(&expr.id)).and_then(NumericKind::from_type).is_some_and(NumericKind::is_approximate),
            _ => true,
        });
        for (_, value) in operands {
            if !exact {
                **value = Self::convert_numeric_use(std::mem::replace(*value, Value::None), NumericKind::Approximate)?;
            } else if !matches!(&**value, Value::Rational(_)) {
                let ratio = exact_numeric_from_value(value)?.expect("exact operand").value;
                **value = super::make_rational_pack_from_big_rational(&ratio);
            }
        }
        Ok(())
    }

    /// Choose among written operands when one of them is the answer of a
    /// formula. The kind does not depend on which operand is chosen.
    fn select_formula_answer(&self, func: &str, args: &[ddonirang_lang::ast::ArgBinding], values: &mut [Value]) -> Result<Option<Value>, EvalError> {
        use ddonirang_lang::stdlib::builtin_registry as builtin;
        if args.len() != values.len() || !args.iter().any(|arg| self.formula_answer_type(&arg.expr).is_some()) { return Ok(None); }
        self.align_formula_answers(&mut args.iter().map(|arg| &arg.expr).zip(values.iter_mut()).collect::<Vec<_>>())?;
        if func == builtin::CLAMP || !values.iter().all(|value| matches!(value, Value::Rational(_))) { return Ok(None); }
        self.ordered_number_selection(func, values)
    }

    pub(super) fn check_numeric_comparison_owners(&self, locals: &ValueBindings, left: &Expr, right: &Expr, op: &str, values: Option<(&Value, &Value)>) -> Result<(), EvalError> {
        use ddonirang_core::platform::RecordFieldType as R;
        let known_value = |value: Option<&Value>| value.and_then(numeric_pack_kind)
            .map(|name| R::Named { name: name.into() });
        let mut left_kind = self.comparison_operand_type(locals, left).or_else(|| known_value(values.map(|v| v.0)));
        let mut right_kind = self.comparison_operand_type(locals, right).or_else(|| known_value(values.map(|v| v.1)));
        let rational = |kind: &Option<R>| matches!(kind,Some(R::Named {name})
            if ddonirang_lang::stdlib::canonicalize_type_alias(name)=="나눔수");
        // Only the authored, statically issued owner supplies expectation.
        // Runtime pack discovery alone does not authorize literal reissuance.
        if rational(&self.comparison_operand_type(locals,left)) && Self::source_numeric_literal_tree(right) {
            right_kind=Some(R::Named {name:"나눔수".into()});
        }
        if rational(&self.comparison_operand_type(locals,right)) && Self::source_numeric_literal_tree(left) {
            left_kind=Some(R::Named {name:"나눔수".into()});
        }
        let mut pending = match (&left_kind, &right_kind) {
            (Some(left), Some(right)) => vec![(left, right)],
            _ => Vec::new(),
        };
        while let Some((left, right)) = pending.pop() {
            match (left, right) {
                (R::Named { name: left }, R::Named { name: right }) => {
                    let left = ddonirang_lang::stdlib::canonicalize_type_alias(&left);
                    let right = ddonirang_lang::stdlib::canonicalize_type_alias(&right);
                    let numeric = |name: &str| matches!(name, "바른수" | "셈수" | "8셈수" | "나눔수" | "큰바른수" | "곱수");
                    let exact = |name: &str| matches!(name, "바른수" | "나눔수" | "정확수");
                    if numeric(left) && numeric(right) && left != right
                        && !(self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                            && exact(left) && exact(right)) {
                        return Err(format!("E_NUMERIC_COMPARISON_TYPE_MISMATCH: {op} 비교의 왼쪽은 {left}, 오른쪽은 {right}입니다. 형식이 정해진 서로 다른 수 종류는 자동 변환하여 비교하지 않습니다. 같은 수 종류로 명시적으로 맞춰 주세요").into());
                    }
                }
                (R::Tuple { items: left }, R::Tuple { items: right }) => pending.extend(left.iter().zip(right)),
                _ => {}
            }
        }
        Ok(())
    }

    fn capture_legacy_literal_values(
        &mut self,
        param: &str,
        body: &Expr,
        locals: &ValueBindings,
    ) -> Result<HashMap<String, Value>, EvalError> {
        let bound = super::lambda_param_names(param).into_iter().collect();
        let mut names = std::collections::HashSet::new();
        anonymous_free_names(body, &bound, &mut names, locals)?;
        let names: std::collections::BTreeSet<_> = names.into_iter().collect();
        let mut captured = HashMap::with_capacity(names.len());
        for name in names {
            if name == "입력키" || name.starts_with("샘.")
                || self.result_place_frames.iter().any(|frame| frame.canonical_name == name)
            {
                return Err("E_FUNCTION_CAPTURE_AUTHORITY_REQUIRED: 입력·결과 자리를 갈무리할 수 없습니다".to_string().into());
            }
            let value = locals.get(&name).cloned().or_else(|| self.get_resource(&name))
                .ok_or_else(|| EvalError::from(format!(
                "E_FUNCTION_CAPTURE_SOURCE_REQUIRED: 자유변수 '{name}'의 생성 시점 값이 없습니다"
            )))?;
            if !anonymous_capture_data_allowed(&value) {
                return Err("E_FUNCTION_CAPTURE_AUTHORITY_REQUIRED: 자원·권한·실행 문맥을 갈무리할 수 없습니다".to_string().into());
            }
            captured.insert(name, value);
        }
        Ok(captured)
    }

    pub(super) fn eval_expr(
        &mut self,
        locals: &mut ValueBindings,
        expr: &Expr,
    ) -> Result<Value, EvalError> {
        self.eval_expression_jobs(locals, expr)
    }

    #[inline(never)]
    pub(super) fn finish_expression_evaluation(
        &mut self,
        expr: &Expr,
        result: Result<Value, EvalError>,
    ) -> Result<Value, EvalError> {
        let conversion = self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.use_conversions.get(&expr.id)).copied();
        let result = match conversion {
            Some(kind) => result.and_then(|value| Self::convert_numeric_use(value, kind)),
            None => result,
        };
        if expr.required_call
            && matches!(&result, Ok(Value::SumBranch { owner, branch, payload })
                if owner.starts_with('(') && owner.ends_with(")맺음")
                    && branch == "안됨" && payload.len() == 1
                    && payload.contains_key(ddonirang_lang::sum_owner::RESULT_FAILURE_PIN))
        {
            return Err(EvalError::RequiredCallRejected {
                original_span: self.program.legacy_span_in_original(expr.span),
            });
        }
        if matches!(&expr.kind, ExprKind::Call { func, .. }
            if matches!(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func),
                "번째" | "차림.값" | "차림.바꾼값"))
        {
            return result.map_err(|error| self.locate_charim_index(error, expr, false));
        }
        if self.program.legacy_unit_diagnostic {
            if let ExprKind::Call { func, .. } = &expr.kind {
                let func = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
                let original_span = || {
                    self.program.legacy_span_in_original(expr.span).or_else(|| {
                        let source = self.program.compatibility_source_text.as_deref()?;
                        crate::source_analysis::static_span_in_original_source(
                            &self.program.program, source, expr.span.start, expr.span.end,
                        )
                    })
                };
                match (func, &result) {
                    ("범위", Err(EvalError::RangeZeroStep { original_span: None })) => {
                        let original_span = original_span().or_else(|| {
                            self.program.legacy_comment_locations.as_ref()?.project(expr.span)
                        });
                        return Err(EvalError::RangeZeroStep { original_span });
                    }
                    ("범위", Err(EvalError::UnitMismatch { left, right, legacy_span: None })) => {
                        let legacy_span = original_span().or_else(|| {
                            self.program.legacy_comment_locations.as_ref()?.project(expr.span)
                        });
                        return Err(EvalError::UnitMismatch { left: *left, right: *right, legacy_span });
                    }
                    ("격자.값" | "격자.바꾼값" | "격자.길찾기",
                     Err(EvalError::GridOutOfBounds { original_span: None })) => {
                        let original_span = original_span().or_else(|| {
                            self.program.legacy_span_in_original(ddonirang_lang::Span::new(
                                expr.span.start, expr.span.start,
                            ))
                        });
                        return Err(EvalError::GridOutOfBounds { original_span });
                    }
                    _ => {}
                }
            }
        }
        if let (ExprKind::Call { func, .. }, Err(EvalError::QuantileDomain { message, original_span: None })) =
            (&expr.kind, &result)
        {
            if matches!(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func), "분위수" | "백분위수") {
                if let Some(span) = self.program.legacy_span_in_original(expr.span) {
                    return Err(EvalError::QuantileDomain { message, original_span: Some(span) });
                }
            }
        }
        if let (ExprKind::Call { func, .. }, Err(EvalError::NumericStepDomain { label, reason, original_span: None })) =
            (&expr.kind, &result)
        {
            if func == label {
                let original_span = self.program.legacy_span_in_original(expr.span).or_else(|| {
                    let source = self.program.compatibility_source_text.as_deref()?;
                    crate::source_analysis::static_span_in_original_source(
                        &self.program.program, source, expr.span.start, expr.span.end)
                });
                return Err(EvalError::NumericStepDomain { label, reason, original_span });
            }
        }
        if let (ExprKind::Call { func, .. }, Err(EvalError::NumericBracketDomain { original_span: None })) =
            (&expr.kind, &result)
        {
            if func == "수치해.이분법" {
                let original_span = self.program.legacy_span_in_original(expr.span).or_else(|| {
                    let source = self.program.compatibility_source_text.as_deref()?;
                    crate::source_analysis::static_span_in_original_source(
                        &self.program.program, source, expr.span.start, expr.span.end)
                });
                // A negative bound may be expanded inside the original call.
                // The byte-identical prefix still proves its start, but not its end.
                let original_span = original_span.or_else(|| {
                    self.program.legacy_span_in_original(ddonirang_lang::Span::new(
                        expr.span.start, expr.span.start,
                    ))
                });
                return Err(EvalError::NumericBracketDomain { original_span });
            }
        }
        // Preserve the innermost real call in the authored definition. A
        // map application points at its actual call, not a guessed list row
        // or the displayed spelling of the function value.
        if matches!(&expr.kind,ExprKind::Call{..})
            && matches!(&result,Err(EvalError::PiecewiseApplication{..})) {
            if let Some(location)=self.source_span_for_expr(expr) {
                return result.map_err(|error|EvalError::SourceLocated{
                    error:Box::new(error),span:(expr.span.start,expr.span.end),
                    line:location.start_line,column:location.start_col.unwrap_or(1),
                });
            }
        }
        // 풀기 오류의 기존 분류와 가장 안쪽 위치를 보존한다. 원문 위치가
        // 없는 오류에만 현재 수식 평가/방정식 호출 범위를 붙인다.
        let formula_call = matches!(&expr.kind, ExprKind::FormulaEval { .. })
            || matches!(&expr.kind, ExprKind::Call { func, .. }
                if matches!(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func), "풀기" | "방정식풀기"));
        if formula_call && result.as_ref().err().is_some_and(|error| error.diagnostic_parts().2.is_none()) {
            if let Some(location) = self.source_span_for_expr(expr) {
                return result.map_err(|error| EvalError::SourceLocated {
                    error: Box::new(error), span: (expr.span.start, expr.span.end),
                    line: location.start_line, column: location.start_col.unwrap_or(1),
                });
            }
        }
        if let (ExprKind::Call { func, .. }, Err(EvalError::InputKeyMissing { original_span: None })) =
            (&expr.kind, &result)
        {
            if func == "입력키!" {
                let original_span = self.program.legacy_span_in_original(expr.span).or_else(|| {
                    let source = self.program.compatibility_source_text.as_deref()?;
                    crate::source_analysis::static_span_in_original_source(
                        &self.program.program, source, expr.span.start, expr.span.end)
                });
                return Err(EvalError::InputKeyMissing { original_span });
            }
        }
        if matches!(&result,Err(EvalError::Lifecycle{..})|Err(EvalError::FieldAccess{code:"E_INPUT_KEY_UNSUPPORTED",..})) {
            if let Some(source)=self.program.compatibility_source_text.as_deref() {
                if let Some((start,end))=crate::source_analysis::static_span_in_original_source(
                    &self.program.program,source,expr.span.start,expr.span.end) {
                    let prefix=&source[..start];
                    let line=prefix.bytes().filter(|byte|*byte==b'\n').count()+1;
                    let column=prefix[prefix.rfind('\n').map_or(0,|offset|offset+1)..].chars().count()+1;
                    return result.map_err(|error|EvalError::SourceLocated{error:Box::new(error),
                        span:(start,end),line:line as u32,column:column as u32});
                }
            }
            // A transformed source without an exact raw mapping cannot supply
            // a guessed location. Keep the typed rejection itself intact.
            return result;
        }
        // These typed constructors validate at runtime. Preserve the error's
        // existing code and the innermost failing call, but do not lose its
        // authored source location at the shared CLI/WASM boundary.
        if let Err(EvalError::Message(message)) = &result {
            if matches!(&expr.kind, ExprKind::Tensor(_) | ExprKind::MultiAxisSelection(_) | ExprKind::MathematicalSet(_) | ExprKind::StateMachineSpec(_))
                || message.starts_with("E_NUMERIC_COMPARISON_TYPE_MISMATCH:")
                || message.starts_with("E_NUMERIC_COMPARISON_TYPE_UNRESOLVED:") {
                if let Some(location) = self.source_span_for_expr(expr) {
                    return result.map_err(|error| EvalError::SourceLocated {
                        error: Box::new(error), span: (expr.span.start,expr.span.end),
                        line: location.start_line, column: location.start_col.unwrap_or(1),
                    });
                }
            }
            if matches!(&expr.kind, ExprKind::Call { func, .. }
                if func.starts_with("표준보개.") || func.starts_with("표준보기.")
                    || func.starts_with("표준장면.") || func.starts_with("표준시간."))
                && (message.starts_with("E_BOGAE_") || message.starts_with("E_SCENE_"))
            {
                if let Some(location) = self.source_span_for_expr(expr) {
                    return result.map_err(|error| EvalError::SourceLocated {
                        error: Box::new(error),
                        span: (expr.span.start, expr.span.end),
                        line: location.start_line,
                        column: location.start_col.unwrap_or(1),
                    });
                }
            }
        }
        result
    }

    pub(super) fn eval_indexed_selection(&mut self, locals: &mut ValueBindings, selection: &IndexedSelectionExpr<'_>) -> Result<EvaluatedIndexedSelection, EvalError> {
        let mut evaluation = SelectionEvaluation::new(selection,self.program.program.source_epoch);
        while let Some(expression) = evaluation.next() {
            evaluation.accept(self.eval_expr(locals, expression)?)?;
        }
        evaluation.finish()
    }

    pub(super) fn original_expression_span(&self, span: ddonirang_lang::Span) -> Option<(usize, usize)> {
        let program = self.program;
        if program.embedded_gaji_canonical_source.is_some() {
            let (path, span, _) = program.embedded_original_site(span)?;
            return (path == program.program.origin.file_path).then_some((span.start, span.end));
        }
        program.legacy_span_in_original(span).or_else(|| {
            let parsed = &program.program;
            let source = if let Some(source) = program.compiler_source_text() {
                source
            } else if let Some(source) = program.compatibility_source_text.as_deref() {
                source
            } else {
                let source = parsed.origin.source.as_str();
                if program.source_identity != format!("sha256:{}", crate::runtime_surface::sha256_hex(source.as_bytes())) {
                    return None;
                }
                source
            };
            crate::source_analysis::static_span_in_original_source(parsed, source, span.start, span.end)
        })
    }

    pub(super) fn locate_charim_index(&self, error: EvalError, expression: &Expr, indexed: bool) -> EvalError {
        let EvalError::CharimIndexOutOfRange { original_span: None, bounds } = error else {
            return error;
        };
        let expression = match &expression.kind {
            ExprKind::MultiAxisSelection(selection) if indexed => match selection.selectors.as_slice() {
                [TensorAxisSelector::Index(index)] => index.as_ref(),
                _ => expression,
            },
            _ => expression,
        };
        let original_span = self.original_expression_span(expression.span);
        let error = EvalError::CharimIndexOutOfRange { original_span, bounds };
        if let (true, Some(span), Some(display)) = (
            indexed,
            original_span,
            self.source_span_for_expr(expression),
        ) {
            EvalError::SourceLocated {
                error: Box::new(error),
                span,
                line: display.start_line,
                column: display.start_col.unwrap_or(1),
            }
        } else {
            error
        }
    }

    fn storage_selection(&self, target: &Value, selection: &EvaluatedIndexedSelection) -> Option<StorageRead> {
        match (target, selection) {
            (Value::Map(entries), EvaluatedIndexedSelection::Single { value, .. }) =>
                self.stored_key_name(entries, value).map(StorageRead::MapKey),
            (Value::Tuple(_), EvaluatedIndexedSelection::Single { static_index, .. }) => static_index.map(StorageRead::Index),
            (Value::List(_), EvaluatedIndexedSelection::Single { value, .. }) =>
                value_to_tensor_index(value).ok().map(StorageRead::Index),
            (Value::Tuple(items) | Value::List(items), EvaluatedIndexedSelection::Range { start, end, .. }) =>
                checked_selection_range(*start, *end, items.len()).ok().map(|(start, end)| StorageRead::Range { start, end }),
            _ => None,
        }
    }

    /// The collection a name holds, shared for one selection instead of copied.
    /// Everything `eval_other_expression` treats specially, or that finishing the
    /// name would change, answers `None` and takes that path.
    fn shared_selection_target(&self, locals: &ValueBindings, selection: &Expr, target: &Expr, name: &str) -> Option<Arc<Value>> {
        let ExprKind::MultiAxisSelection(source) = &selection.kind else { return None; };
        if self.aborted || source.target.id != target.id
            || !matches!(source.selectors.as_slice(), [TensorAxisSelector::Index(_)])
            || self.program.numeric_constraint_plan.as_ref().is_some_and(|plan| plan.use_conversions.contains_key(&target.id))
        {
            return None;
        }
        let own_binding = self.current_seed_name.as_deref() != Some(name) && locals.contains_key(name);
        if !own_binding && self.result_place_frames.iter().any(|frame| frame.canonical_name == name) {
            return None;
        }
        let value = match locals.lookup(name) {
            Some(value) => value,
            None if matches!(name, "프레임수" | "입력키" | "참" | "거짓" | "없음") || name.starts_with("샘.키보드.") => return None,
            None => self.resources.lookup(name)?,
        };
        matches!(value.as_ref(), Value::List(_) | Value::Map(_) | Value::Tuple(_)).then(|| Arc::clone(value))
    }

    pub(super) fn read_indexed_selection(&mut self, locals: &mut ValueBindings, collection: &Value, selection: &EvaluatedIndexedSelection, location: &Expr) -> Result<Value, EvalError> {
        match selection {
            EvaluatedIndexedSelection::Range {start,end,dynamic} => {
                if let Value::Tuple(items)=&collection {
                    if *dynamic {return Err("E_TUPLE_STATIC_SELECTION: 위치형 범위는 정적이어야 합니다".to_string().into());}
                    let (start,end)=checked_selection_range(*start,*end,items.len())?;
                    let selected = &items[start..end];
                    self.charge_value_walk(selected.iter())?;
                    return Ok(Value::Tuple(selected.to_vec()));
                }
                if let Value::List(items)=&collection {
                    let (start,end)=checked_selection_range(*start,*end,items.len())?;
                    let selected = &items[start..end];
                    self.charge_value_walk(selected.iter())?;
                    return Ok(Value::List(selected.to_vec()));
                }
                if let Value::Tensor(tensor)=&collection {
                    if *dynamic {return Err("E_TENSOR_STATIC_RANGE: 텐서 축 범위는 정적이어야 합니다".to_string().into());}
                    self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
                    return crate::unit_wire::tensor_select(tensor,&[crate::unit_wire::TensorSelector::Range {start:*start,end:*end}]).map_err(Into::into);
                }
                Err("E_SELECTION_RANGE_TARGET: 범위 선택 대상은 차림 또는 텐서여야 합니다".to_string().into())
            }
            EvaluatedIndexedSelection::Single{value:index,static_index} => {
                if let Value::Tuple(items)=&collection {
                    let index=static_index.ok_or_else(||"E_TUPLE_STATIC_SELECTION: 위치형 위치는 정적이어야 합니다".to_string())?;
                    let selected = items.get(index).ok_or_else(|| {
                        EvalError::from("E_SELECTION_BOUNDS: 위치형 위치가 범위를 벗어났습니다".to_string())
                    })?;
                    self.charge_value_walk([selected])?;
                    return Ok(selected.clone());
                }
                if let Value::Map(entries) = &collection {
                    self.work_cost.borrow_mut().charge_element_visits(1)?;
                    let key = self.metered_stored_key(entries, index)?;
                    let entry = entries.get(&key).ok_or_else(|| EvalError::MapSelectionKeyMissing {
                        original_span: self.original_expression_span(location.span),
                    })?;
                    self.charge_value_walk([&entry.value])?;
                    return Ok(entry.value.clone());
                }
                if let Value::String(text) = &collection {
                    let position = value_to_tensor_index(index).map_err(|_| EvalError::from(
                        "E_SELECTION_TEXT_INDEX: 글 위치는 0 이상의 정수여야 합니다".to_string()))?;
                    // RD354: 기존 글 bytes를 보존하고 고정 Unicode 확장 글자 경계만 읽는다.
                    // 선택 때문에 NFC를 다시 적용하거나 code point로 대체하지 않는다.
                    for (ordinal, grapheme) in text.graphemes(true).enumerate() {
                        {
                            let mut meter = self.work_cost.borrow_mut();
                            meter.charge_element_visits(1)?;
                            meter.charge_canonical_utf8_bytes(grapheme)?;
                        }
                        if ordinal == position { return Ok(Value::String(grapheme.to_string())); }
                    }
                    return Err("E_SELECTION_TEXT_BOUNDS: 글 위치가 글자 수 범위를 벗어났습니다".to_string().into());
                }
                self.read_collection_item(locals, collection, index, self.source_span_for_expr(location))
                    .map_err(|error| self.locate_charim_index(error, location, true))
            }
            EvaluatedIndexedSelection::Axes(selectors) => {
                let Value::Tensor(tensor) = &collection else { return Err("E_TENSOR_SELECTION_TARGET: 다축 선택 대상은 텐서여야 합니다".to_string().into()); };
                self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
                crate::unit_wire::tensor_select(&tensor,selectors).map_err(Into::into)
            }
        }
    }

    pub(super) fn replace_indexed_selection(&mut self, locals: &mut ValueBindings, mut collection: Value, selection: &EvaluatedIndexedSelection, replacement: Value, location: &Expr) -> Result<Value, EvalError> {
        match selection {
            EvaluatedIndexedSelection::Range {start,end,dynamic} => {
                if let Value::Tuple(items)=&mut collection {
                    if *dynamic {return Err("E_TUPLE_STATIC_SELECTION: 위치형 범위는 정적이어야 합니다".to_string().into());}
                    let (start,end)=checked_selection_range(*start,*end,items.len())?;
                    let Value::Tuple(values)=&replacement else {return Err("E_TUPLE_REPLACEMENT: 위치형 범위는 같은 위치씨의 위치형 값으로 교체해야 합니다".to_string().into());};
                    if values.len()!=end-start || items[start..end].iter().zip(values).any(|(a,b)|!tuple_position_type_equal(a,b)) {
                        return Err("E_TUPLE_REPLACEMENT: 위치형 범위의 길이 또는 위치씨가 다릅니다".to_string().into());
                    }
                    self.charge_value_walk(items.iter().chain(values))?;
                    items[start..end].clone_from_slice(values);
                    return Ok(collection);
                }
                if let Value::List(items)=&mut collection {
                    let (start,end)=checked_selection_range(*start,*end,items.len())?;
                    let Value::List(values)=&replacement else {return Err("E_SELECTION_RANGE_REPLACEMENT: 차림 범위는 같은 길이의 차림으로 교체해야 합니다".to_string().into());};
                    if values.len()!=end-start {return Err("E_SELECTION_RANGE_REPLACEMENT: 범위 교체로 차림 길이를 바꿀 수 없습니다".to_string().into());}
                    self.charge_value_walk(items.iter().chain(values))?;
                    items[start..end].clone_from_slice(values);
                    return Ok(collection);
                }
                if let Value::Tensor(tensor)=&collection {
                    if *dynamic {return Err("E_TENSOR_STATIC_RANGE: 텐서 축 범위는 정적이어야 합니다".to_string().into());}
                    self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
                    return crate::unit_wire::tensor_replace(tensor,&[crate::unit_wire::TensorSelector::Range {start:*start,end:*end}],&replacement).map(Value::Tensor).map_err(Into::into);
                }
                Err("E_SELECTION_RANGE_TARGET: 범위 교체 대상은 차림 또는 텐서여야 합니다".to_string().into())
            }
            EvaluatedIndexedSelection::Single{value:index,static_index} => {
                if let Value::Tuple(items)=&mut collection {
                    let index=static_index.ok_or_else(||"E_TUPLE_STATIC_SELECTION: 위치형 위치는 정적이어야 합니다".to_string())?;
                    let old=items.get(index).ok_or_else(||EvalError::from("E_SELECTION_BOUNDS: 위치형 위치가 범위를 벗어났습니다".to_string()))?;
                    if !tuple_position_type_equal(old,&replacement){return Err("E_TUPLE_REPLACEMENT: 위치씨가 다릅니다".to_string().into());}
                    self.charge_value_walk(items.iter())?;
                    items[index]=replacement;
                    return Ok(collection);
                }
                if let Value::Map(entries) = &mut collection {
                    let key = self.metered_stored_key(entries, index)?;
                    if !entries.contains_key(&key) {
                        return Err(EvalError::MapSelectionKeyMissing {
                            original_span: self.original_expression_span(location.span),
                        });
                    }
                    self.work_cost.borrow_mut().charge_element_visits(entries.len())?;
                    self.charge_map_entry_copies(entries)?;
                    entries.get_mut(&key).expect("existing map entry").value = replacement;
                    return Ok(collection);
                }
                if let Value::String(text)=&collection {
                    let position=value_to_tensor_index(index).map_err(|_| EvalError::from(
                        "E_SELECTION_TEXT_INDEX: 글 위치는 0 이상의 정수여야 합니다".to_string()))?;
                    let Value::String(value)=&replacement else {
                        return Err("E_SELECTION_TEXT_REPLACEMENT: 글 위치는 글자 하나를 담은 글로 교체해야 합니다".to_string().into());
                    };
                    let mut replacement_letters=value.graphemes(true);
                    self.work_cost.borrow_mut().charge_element_visits(2)?;
                    if replacement_letters.next().is_none() || replacement_letters.next().is_some() {
                        return Err("E_SELECTION_TEXT_REPLACEMENT: 글 위치 교체로 글자 수를 바꿀 수 없습니다".to_string().into());
                    }
                    let mut selected=None;
                    for (ordinal,(start,letter)) in text.grapheme_indices(true).enumerate() {
                        self.work_cost.borrow_mut().charge_element_visits(1)?;
                        if ordinal==position { selected=Some((start,start+letter.len()));break; }
                    }
                    let Some((start,end))=selected else {
                        return Err("E_SELECTION_TEXT_BOUNDS: 글 위치가 글자 수 범위를 벗어났습니다".to_string().into());
                    };
                    let length=text.len().checked_sub(end-start).and_then(|n|n.checked_add(value.len()))
                        .ok_or_else(|| EvalError::from("E_SELECTION_TEXT_REPLACEMENT: 글 크기 범위를 벗어났습니다".to_string()))?;
                    let mut updated=String::new();
                    updated.try_reserve_exact(length).map_err(|_| EvalError::from(
                        "E_SELECTION_TEXT_REPLACEMENT: 글 교체 메모리를 확보할 수 없습니다".to_string()))?;
                    updated.push_str(&text[..start]);updated.push_str(value);updated.push_str(&text[end..]);
                    // RD355 replaces one existing item, never merges neighbours
                    // or inserts new items. Preserve the exact nonselected bytes.
                    let mut actual=updated.graphemes(true);
                    for (ordinal,letter) in text.graphemes(true).enumerate() {
                        self.work_cost.borrow_mut().charge_element_visits(2)?;
                        let expected=if ordinal==position {value.as_str()} else {letter};
                        if actual.next()!=Some(expected) {
                            return Err("E_SELECTION_TEXT_REPLACEMENT: 교체로 주변 글자의 경계를 바꿀 수 없습니다".to_string().into());
                        }
                    }
                    if actual.next().is_some() {
                        return Err("E_SELECTION_TEXT_REPLACEMENT: 글 위치 교체로 글자 수를 바꿀 수 없습니다".to_string().into());
                    }
                    return Ok(Value::String(updated));
                }
                self.eval_call(
                    locals, "차림.바꾼값", vec![collection, index.clone(), replacement],
                    self.source_span_for_expr(location),
                ).map_err(|error| self.locate_charim_index(error, location, true))
            }
            EvaluatedIndexedSelection::Axes(selectors) => {
                let Value::Tensor(tensor) = &collection else { return Err("E_TENSOR_SELECTION_TARGET: 다축 선택 대상은 텐서여야 합니다".to_string().into()); };
                self.work_cost.borrow_mut().charge_element_visits(tensor.elements().len())?;
                crate::unit_wire::tensor_replace(&tensor,selectors,&replacement).map(Value::Tensor).map_err(Into::into)
            }
        }
    }


    // F4: 호출 전용 임시 값이 모든 재귀 식 프레임을 차지하지 않게 한다.
    #[inline(never)]
    fn eval_subject_filter(&mut self, expr: &Expr, args: &[ddonirang_lang::ast::ArgBinding]) -> Result<Value, EvalError> {
        let [_, predicate] = args else { return Err("임자 조건제시 입력이 다릅니다".to_owned().into()); };
        let ExprKind::SeedLiteral { param, body } = &predicate.expr.kind else {
            return Err("임자 조건제시 판정식이 필요합니다".to_owned().into());
        };
        let plan = self.program.numeric_constraint_plan.as_deref()
            .ok_or_else(|| EvalError::from("E_SUBJECT_FILTER_OWNER: 정적 임자씨 결속이 필요합니다".to_owned()))?;
        let (subject, predicate_id) = plan.subject_filters.get(&expr.id).copied()
            .ok_or_else(|| EvalError::from("E_SUBJECT_FILTER_OWNER: 실제 임자 선언과 판정식이 필요합니다".to_owned()))?;
        let graph = plan.function_graphs.get(predicate_id).filter(|graph| graph.root() == body.id)
            .ok_or_else(|| EvalError::from("E_SUBJECT_FILTER_PREDICATE: 순수 판정 그래프가 필요합니다".to_owned()))?;
        let schema = self.program.nominal_constructors.get(&subject).filter(|schema| schema.category == 1)
            .ok_or_else(|| EvalError::from("E_SUBJECT_FILTER_OWNER: 실제 임자 등록 정체가 필요합니다".to_owned()))?;
        let stage = self.subject_stage.as_ref()
            .ok_or_else(|| EvalError::from("E_VC04_SUBJECT_CONTEXT_REQUIRED: 임자 조건제시 실행 소유자가 필요합니다".to_owned()))?;
        self.work_cost.borrow_mut().charge_dispatch()?;
        let rows = stage.borrow().filter_rows(self.world.subject_world(), &schema.name_type, &mut self.work_cost.borrow_mut())?;
        let graph_before = self.active_function_graph.replace(graph);
        let sources_before = self.active_function_sources.replace(Arc::new(BTreeMap::new()));
        let result = (|| {
            let mut result = BTreeMap::new();
            for (reference, view) in rows {
                let mut bindings = ValueBindings::from([(param.clone(), Value::FrozenSubjectViewV1(view))]);
                match self.eval_expr(&mut bindings, body)? {
                    Value::Bool(true) => {
                        let value = Value::IdentityReference(Box::new(reference));
                        result.insert(super::value_canon(&value), value);
                    }
                    Value::Bool(false) => {}
                    _ => return Err("E_SUBJECT_FILTER_PREDICATE: 임자 판정 결과는 참거짓이어야 합니다".to_owned().into()),
                }
            }
            Ok(Value::Set(result))
        })();
        self.active_function_graph = graph_before;
        self.active_function_sources = sources_before;
        result
    }

    fn collection_transform_rejection(expr: &Expr, error: ddonirang_lang::stdlib::vc17::AdmissionError) -> EvalError {
        EvalError::FieldAccess {
            code: "E_VC17_ADMISSION",
            message: error.to_string(),
            span: (expr.span.start, expr.span.end),
        }
    }

    fn start_collection_transform<'expr>(
        &self,
        locals: &ValueBindings,
        expr: &Expr,
        args: &'expr [ddonirang_lang::ast::ArgBinding],
    ) -> Result<ExpressionCallStart<'expr>, EvalError> {
        use ddonirang_lang::stdlib::vc17;
        let reject = |error| Self::collection_transform_rejection(expr, error);
        let [input, target] = args else { return Err(reject(vc17::AdmissionError::PinSet)); };
        if input.resolved_pin.as_deref() != Some("차림")
            || target.resolved_pin.as_deref() != Some("바꿀셈씨")
            || args.iter().any(|arg| arg.josa.is_some())
        {
            return Err(reject(vc17::AdmissionError::PinSet));
        }
        let ExprKind::Var(name) = &target.expr.kind else {
            return Err(reject(vc17::AdmissionError::Type));
        };
        if self.program.functions.contains_key(name)
            && !locals.contains_key(name) && !self.resource_exists(name)
            && !locals.contains_key("바꾸기") && !self.resource_exists("바꾸기")
            && !self.program.functions.contains_key("바꾸기")
        {
            return Err(EvalError::FieldAccess {
                code: "E_VC17_ADMISSION",
                message: if self.program.source_j1_profile.is_some() {
                    format!("직접 만든 셈씨(‘{name}’)는 `変換する`에 넣으세요. 예: `(列[1, 2], {name}) 変換する`")
                } else {
                    format!("직접 만든 셈씨(‘{name}’)는 이름표 없이 차례로 넣으세요. 예: `(차림[1, 2], {name}) 바꾸기`")
                },
                span: (expr.span.start, expr.span.end),
            });
        }
        if [name.as_str(), "바꾸기"].into_iter().any(|name|
            locals.contains_key(name) || self.resource_exists(name) || self.program.functions.contains_key(name))
        {
            return Err(reject(vc17::AdmissionError::Ambiguous));
        }
        Ok(ExpressionCallStart::CollectionTransform { input: &input.expr, name })
    }

    fn finish_collection_transform(
        &mut self,
        locals: &mut ValueBindings,
        expr: &Expr,
        input: &Expr,
        name: &str,
        sequence: Value,
    ) -> Result<Value, EvalError> {
        use ddonirang_lang::stdlib::{vc17, vc17_callable_ref::ConcreteType};
        let reject = |error| Self::collection_transform_rejection(expr, error);
        vc17::check_operand(&sequence).map_err(reject)?;
        let declared = if let ExprKind::Var(name) = &input.kind {
            self.visible_binding_type(name)
                .and_then(|(kind, _)| ConcreteType::from_resolved_type(kind).ok())
        } else {
            None
        };
        let list_type = declared.map(Ok).unwrap_or_else(|| ConcreteType::of_value(&sequence))
            .map_err(|_| reject(vc17::AdmissionError::Type))?;
        if !list_type.admits(&sequence) {
            return Err(reject(vc17::AdmissionError::Type));
        }
        let ConcreteType::List(element) = list_type else {
            return Err(reject(vc17::AdmissionError::Type));
        };
        let binding = vc17::resolve_named_pure(name, *element).map_err(reject)?;
        let invocation = vc17::admit_transform(sequence, binding, expr.id).map_err(reject)?;
        let binding = invocation.transform().ok_or_else(|| reject(vc17::AdmissionError::Type))?;
        binding.reverify().map_err(reject)?;
        let [sequence @ Value::List(items)] = invocation.arguments() else {
            return Err(reject(vc17::AdmissionError::Type));
        };
        let target = vc17::EXPORTS.iter().find(|export| export.definition == binding.definition())
            .ok_or_else(|| reject(vc17::AdmissionError::Definition))?;
        self.work_cost.borrow_mut().charge_dispatch()?;
        let outer_rule = crate::work_cost::builtin_work_cost_rule("바꾸기")?;
        let mut output = Vec::with_capacity(items.len());
        for item in items {
            self.work_cost.borrow_mut().charge_element_visits(1)?;
            let call = vc17::admit(vc17::PROVIDER, vc17::VERSION, target.identity,
                &[(target.pins[0].identity, item.clone())], Some(invocation.call_node()))
                .map_err(reject)?;
            // REQUIRED transform retains the registered selector's empty-input failure.
            if matches!(binding.definition(), vc17::Definition::Cheotbeonjje | vc17::Definition::Majimak)
                && matches!(item, Value::List(values) if values.is_empty())
            {
                return Err(super::runtime_error(super::RuntimeError::IndexOutOfRange));
            }
            let value = self.eval_call(locals, target.surface, call.arguments().to_vec(),
                self.source_span_for_expr(expr))?;
            if !binding.result().admits(&value) {
                return Err(reject(vc17::AdmissionError::Type));
            }
            vc17::check_operand(&value).map_err(reject)?;
            output.push(value);
        }
        if let Some(rule) = outer_rule {
            self.charge_builtin_value_visits(sequence, rule)?;
        }
        Ok(Value::List(output))
    }

    fn finish_magnifier_target(
        &mut self,
        expr: &Expr,
        seed: SeedDef,
        recipe: ddonirang_lang::runtime::SealedViewRecipe,
        target: Value,
    ) -> Result<ddonirang_lang::runtime::BogaeRelationValue, EvalError> {
        use ddonirang_lang::runtime::BogaeRelationValue;
        let (_,visits)=crate::bogae_recipe::project_target_with_visits(&target).map_err(EvalError::from)?;
        self.work_cost.borrow_mut().charge_element_visits(visits.checked_mul(2).ok_or_else(||
            EvalError::from("E_BOGAE_TARGET_UNSUPPORTED: 대상 검사 비용이 범위를 넘습니다".to_string()))?)?;
        self.check_param_type(&seed.params[0],&target)?;
        let mut result=self.eval_seed(&seed,vec![target.clone()])?;
        let Value::View(view)=&mut result else {return Err("E_BOGAE_RECIPE_TYPE: 보기법 결과는 보기값이어야 합니다".to_string().into());};
        let view=std::mem::replace(view,ddonirang_lang::runtime::ViewValue::ResultTable);
        let source_location=self.source_span_for_expr(expr).map(|span|
            [span.start_line,span.start_col.unwrap_or(0),span.end_line,span.end_col.unwrap_or(0)]);
        Ok(BogaeRelationValue::Magnifier {
            target: Box::new(target), recipe, view, source_location, time_override: None,
        })
    }

    fn finish_bar_arguments(&mut self, arguments: BarArguments<'_>) -> Result<Value, EvalError> {
        let selection = arguments.admitted.bind(
            arguments.unit.ok_or("막대 단위가 없습니다".to_string())?,
            arguments.title.ok_or("막대 이름이 없습니다".to_string())?,
        ).map_err(EvalError::from)?;
        self.work_cost.borrow_mut().charge_dispatch()?;
        builtin_work_cost_rule(ddonirang_lang::stdlib::builtin_registry::표준보기_막대)?;
        self.work_cost.borrow_mut().charge_element_visits(2)?;
        Ok(Value::View(ddonirang_lang::runtime::ViewValue::SelectedBar(selection)))
    }

    fn locate_xy_error(&self, failure: crate::authored_bogae::xy::XyCallError) -> EvalError {
        let span = self.original_expression_span(failure.span).unwrap_or((failure.span.start, failure.span.end));
        EvalError::FieldAccess { code: "E_CHECK_XY_SELECTION", message: failure.message, span }
    }

    fn finish_aggregate_evaluation(
        &mut self, locals: &mut ValueBindings, expression: &Expr, arguments: AggregateArguments<'_>,
    ) -> Result<Value, EvalError> {
        let value = arguments.finish();
        match &expression.kind {
            ExprKind::TemplateRender { template, .. } => self.eval_call(
                locals, "채우기", vec![Value::Template(template.clone()), value],
                self.source_span_for_expr(expression),
            ),
            ExprKind::FormulaEval { formula, .. } => {
                let args = [Value::Formula(formula.clone()), value];
                if self.program.numeric_constraint_plan.as_ref()
                    .is_some_and(|plan| plan.exact_formula_calls.contains_key(&expression.id))
                {
                    return self.eval_admitted_exact_formula_call(locals, expression, &args);
                }
                let settled = self.settled_formula_use(expression);
                self.eval_call_with_context(locals, "풀기", Vec::from(args), self.source_span_for_expr(expression), settled, None, None)
            }
            _ => Ok(value),
        }
    }

    #[inline(never)]
    fn finish_progression_range(
        &self, expr: &Expr, mut values: BTreeMap<Option<&str>, i64>,
    ) -> Result<Value, EvalError> {
        use ddonirang_lang::runtime::ProgressionRange;
        let invalid = || EvalError::from("E_PROGRESSION_RANGE_SHAPE: 시작과 끝앞이 필요합니다".to_string());
        let start = values.remove(&Some("시작")).ok_or_else(invalid)?;
        let end = values.remove(&Some("끝앞")).ok_or_else(invalid)?;
        let step = values.remove(&Some("간격")).unwrap_or(1);
        ProgressionRange::barunsu(start, end, step).map(Value::ProgressionRange)
            .map_err(|message| {
                let error = EvalError::from(message.to_string());
                match self.source_span_for_expr(expr) {
                    Some(location) => EvalError::SourceLocated {
                        error: Box::new(error), span: (expr.span.start, expr.span.end),
                        line: location.start_line, column: location.start_col.unwrap_or(1),
                    },
                    None => error,
                }
            })
    }

    fn start_call_expression<'expr>(
        &mut self,
        locals: &mut ValueBindings,
        expr: &'expr Expr,
        args: &'expr Vec<ddonirang_lang::ast::ArgBinding>,
        func: &'expr String,
    ) -> Result<ExpressionCallStart<'expr>, EvalError> {
        let binary64 = func == ddonirang_lang::ast::BINARY64_CONVERSION_FORM;
        if binary64 || matches!(func.as_str(), ddonirang_lang::ast::RATIONAL_CONVERSION_FORM | ddonirang_lang::ast::INTEGER_CONVERSION_FORM | ddonirang_lang::ast::EXACT_SQRT_FORM) {
            let [arg] = args.as_slice() else {
                return Err("수 변환은 값 하나를 받습니다".to_string().into());
            };
            return Ok(ExpressionCallStart::NumberConversion { source: &arg.expr, binary64 });
        }
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && !locals.contains_key(func) && !self.resource_exists(func) && !self.program.functions.contains_key(func)
        {
            if let Some(export) = ddonirang_lang::stdlib::source_snapshot::resolve(func) {
                let order = self.prepare_source_snapshot_call(expr, args, export)?;
                let pins = export.signature.params;
                return Ok(ExpressionCallStart::Builtin(Box::new(BuiltinArguments {
                    expression: expr, arguments: args, name: func, pins, order: order.into_iter(),
                    values: vec![None; pins.len()], source_reference: None,
                })));
            }
        }
        if func == ddonirang_lang::ast::PROGRESSION_RANGE_FORM {
            self.work_cost.borrow_mut().charge_dispatch()?;
            return Ok(ExpressionCallStart::Progression(Box::new(ProgressionArguments {
                remaining: args.iter(),
                values: BTreeMap::new(),
            })));
        }
        if let Some(TypeRef::Function{params,..})=self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan|plan.value_applications.get(&expr.id)) {
            let order=self.program.program.origin.argument_evaluation_order(expr.id,args).map_err(EvalError::from)?;
            return Ok(ExpressionCallStart::Arguments(Box::new(CallArguments {
                expression: expr, arguments: args, name: func, order: order.into_iter(),
                values: (0..args.len()).map(|_| None).collect(), producers: vec![None; args.len()],
                expected_types: params.clone(), pinned_function: None, generic_application: None,
            })));
        }
        if func == ddonirang_lang::ast::SUBJECT_FILTER_FORM && self.active_function_graph.is_none() {
            return self.eval_subject_filter(expr, args).map(ExpressionCallStart::ready);
        }
        // A pure builtin answers from its arguments alone, inside a function value too.
        if let Some(graph)=self.active_function_graph.as_ref().filter(|graph|!graph.is_builtin(expr.id)) {
            let target=graph.call(expr.id).ok_or_else(||EvalError::from("E_FUNCTION_CALL_GRAPH_UNSUPPORTED: 봉인된 실제 원문 호출이 아닙니다".to_string()))?;
            target.verify(expr).map_err(EvalError::from)?;
            let expected_types=target.authored_types().map_err(EvalError::from)?.into_iter().cloned().collect();
            // Evaluate once in parser-retained source order, then move values
            // into the actual sealed ParamPin order without reevaluation. The
            // arguments and the body run on the evaluator's own stack, so a
            // definition which calls itself meets the call limit, not the host's.
            return Ok(ExpressionCallStart::Arguments(Box::new(CallArguments {
                expression: expr, arguments: args, name: func, order: target.evaluation_order().to_vec().into_iter(),
                values: (0..args.len()).map(|_| None).collect(), producers: vec![None; args.len()],
                expected_types, pinned_function: Some(target), generic_application: None,
            })));
        }
        // The common source resolver has already admitted the authored owner.
        // Do not enter a spelling-based special builtin before that owner.
        if !locals.contains_key(func) && !self.resource_exists(func)
            && self.program.program.origin.authored_call_candidates.get(&expr.id).is_some_and(|candidates|!candidates.is_empty())
            && crate::work_cost::builtin_work_cost_rule(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)).is_ok_and(|rule|rule.is_some())
        {
            return self.start_ordinary_call_arguments(locals,expr,args,func);
        }
        if func == "자료글스칼라" && self.owns_data_text_scalar_provider() {
            let [arg] = args.as_slice() else {
                return Err("E_DATA_TEXT_PRODUCER: 유니코드 코드점 하나가 필요합니다".to_string().into());
            };
            if arg.resolved_pin.as_deref() != Some("번호") {
                return Err("E_DATA_TEXT_PRODUCER: 유니코드 코드점의 번호 받는자리가 필요합니다".to_string().into());
            }
            let value = self.eval_expr_expected(locals, &arg.expr, &TypeRef::Named("바른수".into()))?;
            return self.data_text_scalar(&value).map(ExpressionCallStart::ready);
        }
        use ddonirang_lang::stdlib::builtin_registry::제이슨_읽기;
        if let Some(pins) = named_builtin_argument_pins(func).filter(|_| {
            ddonirang_lang::stdlib::source_snapshot::resolve(func).is_none()
                && (ddonirang_lang::stdlib::canonicalize_stdlib_alias(func) != 제이슨_읽기 || (!self.program.program.origin.authored_call_candidates.contains_key(&expr.id)
                && !self.program.program.origin.registered_call_candidates.contains_key(&expr.id)))
                && !self.program.functions.contains_key(func) && !locals.contains_key(func) && !self.resource_exists(func)
        }) {
            let order = self.program.program.origin.argument_evaluation_order(expr.id, args)
                .map_err(EvalError::from)?;
            return Ok(ExpressionCallStart::Builtin(Box::new(BuiltinArguments {
                expression: expr,
                arguments: args,
                name: func,
                pins,
                order: order.into_iter(),
                values: vec![None; pins.len()],
                source_reference: None,
            })));
        }
        if func == ddonirang_lang::stdlib::builtin_registry::표준보기_막대 {
            let shadowed = [func.as_str(), "표준보기"].iter()
                .any(|name| locals.contains_key(*name) || self.get_resource(name).is_some());
            if let Some(admitted) = crate::authored_bogae::bar::resolve_call(
                crate::numeric_constraint_plan::ObservationSource::Runtime(self.program), expr, shadowed,
            ).map_err(EvalError::from)? {
                if locals.contains_key("관찰") {
                    return Err("E_AUTHORED_BOGAE: 가려진 관찰 참조입니다".to_string().into());
                }
                return Ok(ExpressionCallStart::Bar(Box::new(BarArguments {
                    expression: expr,
                    admitted,
                    arguments: args.iter().enumerate(),
                    unit: None,
                    title: None,
                })));
            }
        }
        if matches!(func.as_str(),"표준보기.흩어진점"|"표준보기.좌표선"|"표준보기.시간선") {
            if locals.contains_key("관찰") {return Err("E_AUTHORED_BOGAE: 가려진 관찰 참조입니다".to_string().into());}
            let shadowed=[func.as_str(),"표준보기"].iter().any(|name|locals.contains_key(*name)||self.get_resource(name).is_some());
            if let Some((selection, display)) = crate::authored_bogae::xy::resolve_call(
                crate::numeric_constraint_plan::ObservationSource::Runtime(self.program), expr, shadowed,
            ).map_err(|failure| self.locate_xy_error(failure))? {
                self.work_cost.borrow_mut().charge_dispatch()?;
                builtin_work_cost_rule(func)?;
                self.work_cost.borrow_mut().charge_element_visits(2)?;
                if let Some(display) = display {
                    return Ok(ExpressionCallStart::XyDisplay {
                        display, selection: Box::new(selection),
                    });
                }
                return Ok(ExpressionCallStart::ready(Value::View(
                    ddonirang_lang::runtime::ViewValue::SelectedXy(selection),
                )));
            }
        }
        let actual_program=self.program;
        if let Some(binding)=actual_program.program.resolved_logic_call(expr).map_err(|e|EvalError::from(e.to_string()))?{
            let scope=actual_program.logic_source_scopes.as_ref().and_then(|scopes|scopes.get(&expr.id))
                .ok_or_else(||EvalError::from("E_LOGIC_CALL_ADMISSION_REQUIRED: 실제 원문·Bool 공급의 입학 검사가 필요합니다".to_string()))?;
            let operands=args.iter().map(|arg|&arg.expr).collect::<Vec<_>>();
            return self.eval_registered_logic_operands(locals,expr,&operands,scope,binding.descriptor().definition(),binding.pin_identities()).map(ExpressionCallStart::ready);
        }
        // D1 SOURCE28336fed / manifest0168cdc4 physical review accepted.
        // The immutable descriptor supplies identity; spelling only selects
        // this resolver. Columns are admitted before ordinary value evaluation.
        if func=="표준보기.결과표" && args.iter().any(|arg|arg.resolved_pin.as_deref()==Some("열들")) {
            let shadowed=[func.as_str(),"표준보기"].iter().any(|name|
                locals.contains_key(*name)||self.get_resource(name).is_some());
            if let Some(admitted) = resolve_result_table(self.program, expr, shadowed)? {
                return self.start_checked_result_table(expr, admitted);
            }
        }
        if let Some(binding)=self.program.program.origin.manipulation_phase_calls.get(&expr.id){
            if binding.definition!="B1.DEF.INPUT_PHASE.R1"||binding.ordinal_pin!="B1.PIN.INPUT_PHASE.ORDINAL.R1"
                ||args.len()!=1||args[0].resolved_pin.as_deref()!=Some("순서")||locals.contains_key(func){
                return Err("E_INPUT_PHASE_BINDING: 조작단계의 정의·순서 받는자리 결속이 다릅니다".to_string().into());
            }
            let value=self.eval_expr(locals,&args[0].expr)?;
            let ordinal=value_to_i64(&value)?;
            if !(0..4096).contains(&ordinal){return Err("E_LOGICAL_INPUT_ORDER: 사건 순서는 0~4095의 원순번이어야 합니다".to_string().into());}
            let input=self.logical_input.as_ref().ok_or_else(||EvalError::from("E_LOGICAL_INPUT_PROFILE_REQUIRED: 조작단계에는 결속된 입력 마디가 필요합니다".to_string()))?;
            self.work_cost.borrow_mut().charge_element_visits(input.events().len())?;
            let event=input.events().iter().find(|event|event.receive_ordinal==ordinal as u64)
                .ok_or_else(||EvalError::from("E_LOGICAL_INPUT_ORDER: 현재 마디에 그 원순번 사건이 없습니다".to_string()))?;
            let phase=match event.kind {
                ddonirang_core::input::LogicalInputEventKind::Number(_,phase)
                |ddonirang_core::input::LogicalInputEventKind::Coordinate(_,phase)=>phase,
                _=>return Err("E_LOGICAL_INPUT_CHANNEL: 조작단계는 수·좌표 사건만 조회합니다".to_string().into()),
            };
            self.input_reads.borrow_mut().insert(format!("logical.phase:{ordinal}"));
            self.work_cost.borrow_mut().charge_dispatch()?;
            return Ok(ExpressionCallStart::ready(Value::String(manipulation_phase_text(phase).into())));
        }
        if let Some(binding)=self.program.program.origin.subject_reference_calls.get(&expr.id){
            let read=binding.definition=="VC04.DEF.ILGI.R1"&&binding.receiver_pin=="VC04.PIN.ILGI.REFERENCE.R1";
            if (!read&&(binding.definition!="VC04.DEF.GARIKIGI.R1"||binding.receiver_pin!="VC04.PIN.GARIKIGI.TARGET.R1"))||args.len()!=1 {
                return Err("E_VC04_REFERENCE_BINDING: 가리키기의 정의·받는자리 정체가 다릅니다".to_string().into());
            }
            let definition=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.subject_reference_targets.get(&expr.id)).copied()
                .ok_or_else(||EvalError::from("E_VC04_REFERENCE_STATIC_TARGET: 원 임자 선언이 결속되지 않았습니다".to_string()))?;
            let schema=self.program.nominal_constructors.get(&definition).filter(|schema|schema.category==1)
                .ok_or_else(||EvalError::from("E_VC04_REGISTERED_CONTEXT: 원 임자 등록 정체가 없습니다".to_string()))?;
            let expected=schema.name_type;
            let stage=self.subject_stage.as_ref().map(Rc::clone).ok_or_else(||EvalError::from("E_VC04_SUBJECT_CONTEXT_REQUIRED".to_string()))?;
            let value=self.eval_expr(locals,&args[0].expr)?;
            if read {
                let Value::IdentityReference(reference)=&value else {return Err("E_VC04_READ_RECEIVER: 발급된 가리킴이 필요합니다".to_string().into())};
                let seed=self.program.products.values().find(|seed|seed.id==definition).ok_or_else(||EvalError::from("E_VC04_READ_STATIC_TARGET".to_string()))?;
                let kind=TypeRef::Applied{name:"맺음".into(),args:vec![TypeRef::Named(seed.canonical_name.clone()),TypeRef::Named("가리킴안됨".into())]};
                let owner=ddonirang_lang::sum_owner::resolve_applied_sum_owner(&kind,expr.span).map_err(EvalError::from)?;
                let outcome=stage.borrow().read(reference,&expected).map_err(EvalError::from)?;
                let (branch,pin,payload)=match outcome {
                    crate::unit_wire::subject_execution::SubjectReadOutcome::Snapshot(view)=>("잘됨","값",Value::FrozenSubjectViewV1(view)),
                    crate::unit_wire::subject_execution::SubjectReadOutcome::Broken=>("안됨",ddonirang_lang::sum_owner::RESULT_FAILURE_PIN,Value::SumBranch{owner:"가리킴안됨".into(),branch:"끊김".into(),payload:Arc::default()}),
                };
                return Ok(ExpressionCallStart::ready(Value::SumBranch{owner:owner.key,branch:branch.into(),payload:BTreeMap::from([(pin.into(),payload)]).into()}));
            }
            let Value::SubjectHandleV1(handle)=&value else {return Err("E_VC04_REFERENCE_RECEIVER: 실제 임자 값이 필요합니다".to_string().into())};
            if handle.name_type_identity!=expected{return Err("E_VC04_REFERENCE_TARGET_TYPE: 정적 원 임자와 실제 대상 씨가 다릅니다".to_string().into())}
            let reference=stage.borrow().acquire(&handle).map_err(EvalError::from)?;
            return Ok(ExpressionCallStart::ready(Value::IdentityReference(Box::new(reference))));
        }
        if func == "표준보개.돋" {
            if !(2..=3).contains(&args.len()) {return Err("E_BOGAE_RECIPE_TYPE: 돋은 대상·보기법과 선택 시간 인자를 받습니다".to_string().into());}
            let recipe_arg=args.iter().find(|arg|arg.resolved_pin.as_deref()==Some("보기법")).unwrap_or(&args[1]);
            let ExprKind::Var(name)=&recipe_arg.expr.kind else {
                return Err("E_BOGAE_RECIPE_UNSEALED: 보기법은 봉인 가능한 이름 있는 셈씨여야 합니다".to_string().into());
            };
            // Local values/closures cannot impersonate a source definition.
            if locals.contains_key(name) || self.get_resource(name).is_some() {
                return Err("E_BOGAE_RECIPE_UNSEALED: 지역 값이나 세계 자원은 보기법 정체가 아닙니다".to_string().into());
            }
            let (target, call) = resolve_magnifier(self.program, expr)?;
            self.work_cost.borrow_mut().charge_dispatch()?;
            self.work_cost.borrow_mut().charge_element_visits(call.recipe.validation_visits)?;
            return Ok(ExpressionCallStart::Magnifier { target, call: Box::new(call) });
        }
        if matches!(func.as_str(), "그리고" | "또는") {
            if args.len() != 2 {
                return Err(format!("{func}{particle} 인자 2개를 받습니다", particle = ddonirang_lang::name_particle(&func, "는")).into());
            }
            use ddonirang_lang::stdlib::logic_callable_registration_r1::LogicEvaluationPolicy as P;
            let policy=if func=="그리고"{P::AndShortCircuit}else{P::OrShortCircuit};
            return match self.eval_logic_arguments(locals,&args.iter().map(|arg|&arg.expr).collect::<Vec<_>>(),policy,&[0,1],false)?{
                Err(truth)=>{self.work_cost.borrow_mut().charge_dispatch()?;Ok(Value::Bool(truth))},
                Ok(values)=>self.eval_call(locals,func,values,self.source_span_for_expr(expr)),
            }.map(ExpressionCallStart::ready);
        }
        if let Some(admission)=self.program.identity_calculations.call(expr.id)? {
            if locals.contains_key(func) || self.resources.contains_key(func)
                || !admission.seed.callable_surface_names().iter().any(|name|name==func) {
                return Err("E_PROOF_STRUCTURE_CONSUMPTION: 정적 소비와 실제 호출 정의가 다릅니다".to_string().into());
            }
            let value=self.eval_expr_expected(locals,&admission.value,&TypeRef::Named("바른수".into()))?;
            return self.prepare_authored_call(admission.seed.clone(), vec![value]).map(ExpressionCallStart::direct);
        }
        if self.program.program.origin.vc17_named_calls.get(&expr.id)
            == Some(&ddonirang_lang::stdlib::vc17::Definition::CollectionTransform)
        {
            return self.start_collection_transform(locals, expr, args);
        }
        self.start_ordinary_call_arguments(locals,expr,args,func)
    }

    fn start_ordinary_call_arguments<'expr>(
        &mut self,
        locals:&mut ValueBindings,
        expr:&'expr Expr,
        args:&'expr [ddonirang_lang::ast::ArgBinding],
        func:&'expr str,
    )->Result<ExpressionCallStart<'expr>,EvalError>{
        let pinned_function_call=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.source_calls.get(&expr.id))
            .filter(|binding|binding.definition().params.iter().any(|pin|matches!(pin.type_ref,TypeRef::Function{..}))).cloned();
        if let Some(binding)=&pinned_function_call{
            binding.verify(expr).map_err(EvalError::from)?;
            if self.program.numeric_constraint_plan.as_ref().is_some_and(|plan|plan.source_call_rejections.contains_key(&expr.id))
                ||locals.contains_key(func)||self.resource_exists(func){return Err("E_FUNCTION_CALL_OWNER: 기대 함수씨를 공급한 실제 정의 문맥이 다릅니다".to_string().into());}
        }
        let typed_overload = static_ordinary_overload_call(self.program, expr.id, func);
        if let Some(binding) = typed_overload {
            binding.verify(expr).map_err(EvalError::from)?;
            if locals.contains_key(func) || self.resource_exists(func)
                || self.program.numeric_constraint_plan.as_ref().is_some_and(|plan| plan.source_call_rejections.contains_key(&expr.id)) {
                return Err("E_ORDINARY_CALLABLE_NO_MATCH: 정적 정의·핀 결속과 실행 문맥이 다릅니다".to_owned().into());
            }
        }        let generic_application = self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan|plan.generic_calls.get(&expr.id)).cloned();
        let builtin_selected=self.program.numeric_constraint_plan.as_ref()
            .is_some_and(|plan|plan.disjoint_builtin_calls.contains(&expr.id));
        let math_is_declared=matches!(ddonirang_lang::ordinary_callable::resolve_scalar_math_callable(&self.program.program,func),
            Some(ddonirang_lang::ordinary_callable::ScalarMathCallableOwner::Declared(_)));
        let authored_owner=self.program.program.origin.authored_call_candidates.get(&expr.id).is_some_and(|candidates|!candidates.is_empty());
        let declared_pins = if builtin_selected {None} else if let Some(binding)=pinned_function_call.as_ref().or(typed_overload){Some(binding.definition().params.clone())}else if !locals.contains_key(func)
            && (authored_owner || math_is_declared || crate::work_cost::builtin_work_cost_rule(
                ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)).is_ok_and(|rule| rule.is_none())) {
            generic_application.as_ref().or_else(||self.program.functions.get(func)).map(|seed| seed.params.clone())
        } else { None };
        let evaluation_order=if self.program.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
            self.program.program.origin.argument_evaluation_order(expr.id,args).map_err(EvalError::from)?
        }else{(0..args.len()).collect()};
        let mut expected_types = CallArguments::expected_types(args, declared_pins.as_deref());
        if let Some(plan) = self.program.numeric_constraint_plan.as_ref() {
            for (arg, expected) in args.iter().zip(&mut expected_types) {
                if let Some(kind) = plan.named_function_arguments.get(&arg.expr.id) { *expected = kind.clone(); }
            }
        }
        let mut evaluation_order=evaluation_order;
        let mut values:Vec<Option<Value>>=(0..args.len()).map(|_| None).collect();
        if let Some((slot,_))=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.sort_number_orders.get(&expr.id)) {
            // `작은순` and `큰순` name an order, not a value to read.
            evaluation_order.retain(|index|index!=slot);
            values[*slot]=Some(Value::None);
        }
        Ok(ExpressionCallStart::Arguments(Box::new(CallArguments {
            expression: expr,
            arguments: args,
            name: func,
            order: evaluation_order.into_iter(),
            values,
            producers: vec![None; args.len()],
            expected_types,
            pinned_function: pinned_function_call,
            generic_application,
        })))
    }

    fn finish_builtin_arguments(
        &mut self, locals: &mut ValueBindings, call: BuiltinArguments<'_>,
    ) -> Result<Value, EvalError> {
        let values = call.values.into_iter().collect::<Option<Vec<_>>>()
            .ok_or_else(|| EvalError::from(format!(
                "E_CALL_ARGUMENT_COUNT: {}에는 받는자리 {}개가 필요합니다", call.name, call.pins.len()
            )))?;
        if let Some(export) = ddonirang_lang::stdlib::source_snapshot::resolve(call.name) {
            return self.finish_source_snapshot_call(export, &values, call.source_reference);
        }
        self.eval_call(locals, call.name, values, self.source_span_for_expr(call.expression))
    }

    fn check_empty_append_element(
        &self, args: &[ddonirang_lang::ast::ArgBinding],
        owner: &crate::numeric_constraint_plan::ResolvedSourceBuiltinRoles,
        values: &[Value],
    ) -> Result<(), EvalError> {
        let [Value::List(items), item] = values else { return Ok(()) };
        if !items.is_empty() || self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25 {
            return Ok(());
        }
        let Some(role) = owner.appended_value_role else { return Ok(()) };
        let collection = &args[owner.arg_for_role["차림"]].expr;
        let source_type = self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.expressions.get(&collection.id))
            .or_else(|| match &collection.kind {
                ExprKind::Var(name) => self.visible_binding_type(name).map(|(kind, _)| kind),
                _ => None,
            });
        let Some(TypeRef::Applied { name, args: types }) = source_type else { return Ok(()) };
        let [element] = types.as_slice() else { return Ok(()) };
        if ddonirang_lang::stdlib::canonicalize_type_alias(name) != "차림" {
            return Ok(());
        }
        self.check_value_type(item, element).map_err(|detail| EvalError::TypeMismatch {
            pin: role.into(),
            expected: detail.expected,
            actual: detail.actual,
            original_span: self.original_expression_span(args[owner.arg_for_role[role]].expr.span),
        })
    }

    fn turn_list_round(&self, value: &mut Value) -> Result<(), EvalError> {
        if let Value::List(items) = value {
            self.work_cost.borrow_mut().charge_element_visits(items.len())?;
            items.reverse();
        }
        Ok(())
    }

    fn sealed_body_owner(&self, surface: &str, definition: NodeId) -> Option<super::builtin_calls::OrdinaryBodyOwner> {
        use super::builtin_calls::OrdinaryBodyOwner;
        [OrdinaryBodyOwner::Definition(surface.to_owned()), OrdinaryBodyOwner::Overload { surface: surface.to_owned(), definition }]
            .into_iter().find(|owner| self.ordinary_body_for_owner(owner).is_some_and(|seed| seed.id == definition))
    }

    #[inline(never)]
    fn finish_call_arguments(
        &mut self, locals: &mut ValueBindings, call: CallArguments<'_>,
    ) -> Result<PreparedExpressionCall, EvalError> {
        let CallArguments {
            expression: expr, arguments: args, name: func, values, mut producers,
            pinned_function: pinned_function_call, generic_application, ..
        } = call;
        let typed_overload_id = static_ordinary_overload_call(self.program, expr.id, func).map(|binding| binding.definition().id);
        let func = self.program.numeric_constraint_plan.as_ref()
            .filter(|plan| plan.disjoint_builtin_calls.contains(&expr.id))
            .map(|_| crate::numeric_constraint_plan::builtin_candidate_name(
                &self.program.program, expr.id, func))
            .unwrap_or(func);
        let mut values = values.into_iter().collect::<Option<Vec<_>>>()
            .ok_or_else(|| EvalError::from("E_CALL_ARGUMENT_SOURCE: 실제 평가한 인자가 없습니다".to_string()))?;
        if self.program.numeric_constraint_plan.as_ref().is_some_and(|plan|plan.value_applications.contains_key(&expr.id)) {
            // The static check admitted a held function value, never a spelling.
            let held=match locals.get(func) { Some(value)=>Some(value.clone()), None=>self.get_resource(func) };
            let Some(Value::Lambda(lambda))=&held else {
                return Err(format!("E_FUNCTION_CALL_SOURCE: '{func}'에 부를 함수값이 없습니다").into());
            };
            return self.eval_lambda_with_producers(lambda,&values,&producers)
                .map(|value|PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(value)));
        }
        if let Some((slot,larger_first))=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.sort_number_orders.get(&expr.id)).copied() {
            // Turning the list round before and after a stable sort gives what
            // a negated key gives: larger first, equal ones as written.
            let mut list=values.swap_remove(1-slot);
            if larger_first {self.turn_list_round(&mut list)?;}
            let mut sorted=self.eval_call(locals,func,vec![list],self.source_span_for_expr(expr))?;
            if larger_first {self.turn_list_round(&mut sorted)?;}
            return Ok(PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(sorted)));
        }
        // A source declaration already selected by the common resolver owns
        // this call, even when a builtin has the same displayed name. Reuse
        // ordinary overload/type admission for the resolved source owner.
        if crate::work_cost::builtin_work_cost_rule(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)).is_ok_and(|rule|rule.is_some())
            && pinned_function_call.is_none() && generic_application.is_none()
            && !self.program.numeric_constraint_plan.as_ref().is_some_and(|plan|plan.disjoint_builtin_calls.contains(&expr.id))
            && !locals.contains_key(func) && !self.resource_exists(func) {
            if let Some(candidates)=self.program.program.origin.authored_call_candidates.get(&expr.id) {
                if !candidates.is_empty() {
                    let candidates=candidates.clone();
                    let (seed, owner) = self.select_ordinary_call_body(
                        func, self.resolve_ordinary_callable_overload(func, &values)?,
                    ).ok_or_else(|| EvalError::from(
                        "E_ORDINARY_CALLABLE_NO_MATCH: 해소된 원문 정의를 실행할 수 없습니다".to_string(),
                    ))?;
                    if !candidates.contains(&seed.id) || typed_overload_id.is_some_and(|expected| expected != seed.id) {
                        return Err("E_ORDINARY_CALLABLE_NO_MATCH: 실제 호출 정의의 소유 문맥이 다릅니다".to_string().into());
                    }
                    return self.prepare_owned_authored_call(seed, values, Some(owner)).map(|call| call.with_argument_producers(producers)).map(PreparedExpressionCall::Direct);
                }
            }
        }
        if let Some(definition) = self.program.program.origin.vc17_named_calls.get(&expr.id).copied() {
            use ddonirang_lang::stdlib::vc17;
            let reject = |error:vc17::AdmissionError| EvalError::FieldAccess {
                code:"E_VC17_ADMISSION",message:error.to_string(),
                span:(expr.span.start,expr.span.end),
            };
            let export = vc17::EXPORTS.iter().find(|export| export.definition == definition)
                .ok_or_else(|| reject(vc17::AdmissionError::Definition))?;
            let finite_phrase = vc17::course_export(func).is_some_and(|owner| owner.definition == definition);
            if (!finite_phrase && func != export.surface)
                || locals.contains_key(func) || self.resource_exists(func)
                || (finite_phrase && (locals.contains_key(export.surface)||self.resource_exists(export.surface))) {
                return Err(reject(vc17::AdmissionError::Ambiguous));
            }
            if definition == vc17::Definition::TextJoin {
                if let Some((separator, actual)) = args.iter().zip(&values).find(|(arg, value)| {
                    arg.resolved_pin.as_deref() == Some("사이글") && !matches!(value, Value::String(_))
                }) {
                    return Err(EvalError::TypeMismatch {
                        pin: "사이글".into(),
                        expected: "글".into(),
                        actual: root_binding_type_key(actual),
                        original_span: self.original_expression_span(separator.expr.span),
                    });
                }
            }
            let bound = args.iter().zip(values.into_iter()).map(|(arg, value)|
                (arg.resolved_pin.as_deref(), value)).collect::<Vec<_>>();
            let invocation = vc17::resolve(export.surface, &bound, expr.id).map_err(|error| {
                if error != vc17::AdmissionError::NoCandidate {
                    return reject(error);
                }
                let Some(index) = vc17::named_argument_type_mismatch(export, &bound) else {
                    return reject(error);
                };
                let Some(pin) = export.pins.iter().find(|pin| Some(pin.name) == bound[index].0) else {
                    return reject(error);
                };
                let Some(original_span) = self.original_expression_span(args[index].expr.span) else {
                    return reject(error);
                };
                use vc17::InputType;
                let expected = match pin.input {
                    InputType::Any => return reject(error),
                    InputType::Text => "글",
                    InputType::Sequence => "차림",
                    InputType::TextSequence => "(글)차림",
                    InputType::TextOrSequence => "글 또는 차림",
                    InputType::Index => "0 이상의 바른수",
                    InputType::Callable => "이름 있는 순수 함수",
                };
                EvalError::Vc17ArgumentTypeMismatch {
                    pin: pin.name,
                    expected,
                    actual: root_binding_type_key(&bound[index].1),
                    original_span,
                }
            })?;
            if invocation.definition() != definition {
                return Err(reject(vc17::AdmissionError::Ambiguous));
            }
            if definition == vc17::Definition::Chuga {
                if let Some(owner) = crate::numeric_constraint_plan::resolve_source_builtin_roles(
                    &self.program.program, expr.id, func, args, false,
                ).map_err(EvalError::from)? {
                    self.check_empty_append_element(args, &owner, invocation.arguments())?;
                }
            }
            if matches!(definition, vc17::Definition::Cheotbeonjje | vc17::Definition::Majimak)
                && matches!(invocation.arguments(), [Value::List(items)] if items.is_empty())
            {
                use ddonirang_core::platform::RecordFieldType;
                // An empty value has no element witness of its own. Use the
                // input descriptor from source analysis, not the result consumer.
                let input_type = args.first().and_then(|arg| {
                    self.program.numeric_constraint_plan.as_ref()?.position_types.get(&arg.expr.id)
                });
                if !matches!(input_type, Some(RecordFieldType::Applied { name, args })
                    if name == "차림" && args.len() == 1)
                {
                    return Err(super::runtime_error(super::RuntimeError::IndexOutOfRange));
                }
            }
            // Explicit registered operations supply their definition to the existing charged kernel.
            let use_definition = finite_phrase || matches!(definition,
                vc17::Definition::TextReplace | vc17::Definition::Jareugi
                    | vc17::Definition::Chuga | vc17::Definition::SequenceConcat | vc17::Definition::Chajabogi);
            return self.prepare_contextual_call(
                locals, export.surface, invocation.arguments().to_vec(), self.source_span_for_expr(expr),
                None, None, use_definition.then_some(definition), None, None, None, Some(expr.id),
            ).map(PreparedExpressionCall::Direct);
        }
        if let Some(binding)=pinned_function_call{
            let mut supplied=values.into_iter().map(Some).collect::<Vec<_>>();
            let ordered=binding.parameter_order().iter().map(|index|supplied.get_mut(*index).and_then(Option::take)
                .ok_or_else(||EvalError::from("E_FUNCTION_CALL_PIN_OWNER: 이미 평가한 실제 인자 결속이 다릅니다".to_string())))
                .collect::<Result<Vec<_>,_>>()?;
            let producers = binding.parameter_order().iter().map(|&index| producers[index].clone()).collect();
            // Only a sealed function value's calls name their body here: its
            // evaluation is never paused, so no saved position has to hold it.
            let owner = self.active_function_graph.as_ref().and_then(|_| self.sealed_body_owner(func, binding.definition().id));
            return self.prepare_owned_authored_call(binding.definition().clone(), ordered, owner)
                .map(|call| call.with_argument_producers(producers)).map(PreparedExpressionCall::Direct);
        }
        if let Some(operation) = self.program.program.origin.bytes_calls.get(&expr.id).copied() {
            use ddonirang_lang::bytes::BytesConversion;
            self.work_cost.borrow_mut().charge_dispatch()?;
            return match (operation, values.as_slice()) {
                (BytesConversion::EncodeUtf8Exact, [Value::String(text)]) => {
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(text)?;
                    Ok(Value::Bytes(ddonirang_core::bytes::ByteSequence::encode_utf8_exact(text)))
                }
                (BytesConversion::DecodeUtf8Nfc, [Value::Bytes(bytes)]) => {
                    self.work_cost.borrow_mut().charge_element_visits(bytes.len())?;
                    let provenance = bytes.decode_utf8_nfc_with_provenance()
                        .map_err(|error| {
                            use ddonirang_core::bytes::BytesError;
                            let code = match error {
                                BytesError::Utf8 => "E_BYTES_UTF8_INVALID",
                                BytesError::UnicodeVersion => "E_UNICODE_DATA_VERSION_MISMATCH",
                                _ => return EvalError::Message(error.to_string()),
                            };
                            EvalError::FieldAccess {
                                code,
                                message: error.to_string(),
                                span: (expr.span.start, expr.span.end),
                            }
                        })?;
                    let text = provenance.decoded_text.clone();
                    self.explicit_nfc_provenance.push((expr.id, provenance));
                    Ok(Value::String(text))
                }
                _ => Err(EvalError::Message("E_TYPE_MISMATCH: UTF-8 변환의 인자 타입이 일치하지 않습니다".into())),
            }.map(|value| PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(value)));
        }
        // Evaluation is in source order. Dispatch and the assertion input
        // type owner must both use the same resolved receiving pins.
        let builtin_roles = crate::numeric_constraint_plan::resolve_source_builtin_roles(
            &self.program.program, expr.id, func, args, locals.contains_key(func),
        ).map_err(EvalError::from)?;
        if let Some(owner) = &builtin_roles {
            let mut source_values=values.into_iter().map(Some).collect::<Vec<_>>();
            values=owner.canonical_order.iter().map(|&index|source_values[index].take().expect("unique admitted source role")).collect();
            producers=owner.canonical_order.iter().map(|&index|producers[index].clone()).collect();
            if ddonirang_lang::stdlib::canonicalize_stdlib_alias(func) == "반올림" {
                let has_places = owner.arg_for_role.contains_key("소수아래");
                let has_mode = owner.arg_for_role.contains_key("방식");
                if values.iter().skip(1).any(|value| matches!(value, Value::None)) {
                    return Err("E_TYPE_MISMATCH: 반올림의 소수아래·방식 받는자리에는 없음 대신 실제 값을 넣어 주세요".to_owned().into());
                }
                if !has_places { values.insert(1, Value::None); producers.insert(1, None); }
                if !has_mode { values.push(Value::None); producers.push(None); }
            }
            if owner.appended_value_role.is_some() && !self.resource_exists(func) {
                self.check_empty_append_element(args, owner, &values)?;
            }
        }
        if matches!(func,"표준보기.결과표"|"표준보기.장면"|"표준보개.으뜸"|"표준보개.곁"|"표준보개.겹")
            && args.iter().any(|arg|arg.resolved_pin.is_some()) {
            let signature=ddonirang_lang::stdlib::view_function_sigs().into_iter().find(|sig|sig.name==func).expect("view signature");
            let mut slots:Vec<Option<Value>>=vec![None;signature.params.len()];
            for (arg,value) in args.iter().zip(values) {
                let index=if let Some(pin)=arg.resolved_pin.as_deref() {
                    signature.params.iter().position(|name|*name==pin)
                        .ok_or_else(||EvalError::from(format!("E_CALL_PIN_UNKNOWN: {func}에 `{pin}` 받는자리가 없습니다")))?
                }else{slots.iter().position(Option::is_none)
                    .ok_or_else(||EvalError::from(format!("E_CALL_ARGUMENT_COUNT: {func} 인자가 너무 많습니다")))?};
                if slots[index].is_some() {return Err(format!("E_CALL_PIN_DUPLICATE: {} 받는자리가 겹칩니다",signature.params[index]).into());}
                slots[index]=Some(value);
            }
            let required=signature.params.len()-1;
            if slots[..required].iter().any(Option::is_none) {
                return Err(format!("E_CALL_REQUIRED_PIN_MISSING: {func}의 필수 받는자리가 없습니다").into());
            }
            values=slots.into_iter().flatten().collect();
            // This path assembles a builtin view signature.
            producers.clear();
        }
        let resource_backed_names = self.resource_backed_caller_names(locals);
        if let Some(seed) = generic_application {
            if locals.contains_key(func) || self.resources.contains_key(func)
                || !seed.callable_surface_names().iter().any(|name|name==func) {
                return Err("E_GENERIC_APPLICATION_OWNER: 호출의 정적 정의와 실행 소유자가 다릅니다".to_string().into());
            }
            let mut ordered: Vec<Option<Value>> = vec![None; seed.params.len()];
            let mut ordered_producers = vec![None; seed.params.len()];
            for (ordinal, (arg, value)) in args.iter().zip(values).enumerate() {
                let index = match arg.resolved_pin.as_ref() {
                    Some(name) => seed.params.iter().position(|pin|&pin.pin_name==name),
                    None if arg.josa.is_none() => Some(ordinal),
                    _ => None,
                }.filter(|index|*index < ordered.len())
                    .ok_or_else(||EvalError::from("E_GENERIC_APPLICATION_OWNER: 받는자리 결속이 없습니다".to_string()))?;
                ordered_producers[index] = producers.get(ordinal).cloned().flatten();
                if ordered[index].replace(value).is_some() {
                    return Err("E_CALL_PIN_DUPLICATE: 제네릭 받는자리가 겹칩니다".to_string().into());
                }
            }
            let ordered = ordered.into_iter().collect::<Option<Vec<_>>>()
                .ok_or_else(||EvalError::from("E_GENERIC_REQUIRED_INPUT: 필수 입력이 누락됐습니다".to_string()))?;
            return self.prepare_authored_call(seed, ordered).map(|call| call.with_argument_producers(ordered_producers))
                .map(PreparedExpressionCall::Direct);
        }
        if self.program.numeric_constraint_plan.as_ref().is_some_and(|plan|plan.exact_formula_calls.contains_key(&expr.id)) {
            if locals.contains_key(func) || self.resources.contains_key(func)
                || ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)!="풀기" {
                return Err("정확 수식 호출의 정적 결속과 실행 대상이 다릅니다".to_string().into());
            }
            return self.eval_admitted_exact_formula_call(locals,expr,&values)
                .map(|value| PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(value)));
        }
        if let Some(settled) = self.settled_formula_use(expr).filter(|_| !locals.contains_key(func)
            && !self.resources.contains_key(func)
            && ddonirang_lang::stdlib::canonicalize_stdlib_alias(func) == "풀기") {
            return self.eval_call_with_context(locals, "풀기", values, self.source_span_for_expr(expr), Some(settled), None, None)
                .map(|value| PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(value)));
        }
        if !locals.contains_key(func) && !self.resources.contains_key(func) && !self.program.functions.contains_key(func) {
            use ddonirang_lang::stdlib::builtin_registry as builtin;
            let canonical = ddonirang_lang::stdlib::canonicalize_stdlib_alias(func);
            if matches!(canonical, builtin::MIN | builtin::MAX | builtin::CLAMP) {
                if let Some(value) = self.select_formula_answer(canonical, args, &mut values)? {
                    return Ok(PreparedExpressionCall::Direct(PreparedRuntimeCall::Ready(value)));
                }
            }
        }
        // PreV25 input maps also accepted explicit authored key assignments
        // as one pack argument. Keep the existing builtin and input gate.
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::PreV25
            && func == "입력사상.만들기"
            && !locals.contains_key(func) && !self.resource_exists(func)
            && !self.program.functions.contains_key(func)
            && args.iter().any(|arg| arg.binding_reason == ddonirang_lang::BindingReason::UserFixed)
        {
            let mut fields = BTreeMap::new();
            for (arg, value) in args.iter().zip(values) {
                let pin = arg.resolved_pin.as_ref()
                    .filter(|_| arg.josa.is_none() && arg.binding_reason == ddonirang_lang::BindingReason::UserFixed)
                    .ok_or_else(|| EvalError::from("E_CALL_PIN_MIXED: 입력사상 키 지정에는 이름이 필요합니다".to_owned()))?;
                if fields.insert(pin.clone(), value).is_some() {
                    return Err(format!("E_CALL_PIN_DUPLICATE: 입력사상 키 지정이 겹칩니다: {pin}").into());
                }
            }
            values = vec![Value::Pack(fields)];
            producers.clear();
        }
        let location = self.source_span_for_expr(expr);
        let no_input_types = BTreeMap::new();
        let assertion_input_types = builtin_roles.as_ref()
            .filter(|_| ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)
                == ddonirang_lang::stdlib::builtin_registry::살피기)
            .and_then(|owner| {
                let arg = &args[*owner.arg_for_role.get("값들")?];
                let plan = self.program.numeric_constraint_plan.as_deref()?;
                Some(plan.pack_field_types.get(&arg.expr.id).unwrap_or(&no_input_types))
            });
        // Fixed64 also carries results from the older approximate math
        // producers. Select collection arithmetic using the independently
        // issued source element type whenever it is available.
        let collection_numeric_kind = if matches!(
            ddonirang_lang::stdlib::canonicalize_stdlib_alias(func),
            ddonirang_lang::stdlib::builtin_registry::평균 | ddonirang_lang::stdlib::builtin_registry::합계
        ) {
            args.first().and_then(|arg| {
                let kind = self.program.numeric_constraint_plan.as_ref()?.expressions.get(&arg.expr.id)?;
                let TypeRef::Applied { name, args } = kind else { return None; };
                if name != "차림" { return None; }
                let [element] = args.as_slice() else { return None; };
                crate::numeric_constraint_plan::NumericKind::from_type(element)
            })
        } else {
            None
        };
        // The same carrier holds 바른수 and legacy 셈수. Only a proven 바른수
        // input has an exact root.
        let collection_numeric_kind = if ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)
            == ddonirang_lang::stdlib::builtin_registry::SQRT {
            args.first().and_then(|arg| crate::numeric_constraint_plan::NumericKind::from_type(
                self.program.numeric_constraint_plan.as_ref()?.expressions.get(&arg.expr.id)?))
        } else { collection_numeric_kind };
        let collection_numeric_kind = if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && matches!(ddonirang_lang::stdlib::canonicalize_stdlib_alias(func),
                ddonirang_lang::stdlib::builtin_registry::지니
                | ddonirang_lang::stdlib::builtin_registry::지니계수
                | ddonirang_lang::stdlib::builtin_registry::필터_이동평균
                | ddonirang_lang::stdlib::builtin_registry::물리1D_탄성충돌1D
                | ddonirang_lang::stdlib::builtin_registry::미분_중앙차분)
        {
            use crate::numeric_constraint_plan::NumericKind;
            let integer = |value: &ddonirang_lang::Expr| {
                match self.program.numeric_constraint_plan.as_ref().and_then(|plan| plan.expressions.get(&value.id)) {
                    Some(ty) => NumericKind::from_type(ty) == Some(NumericKind::Integer),
                    None => value.numeric_literal_source.as_ref().is_some_and(|source| !source.is_decimal()),
                }
            };
            let scalar_args = if ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)
                == ddonirang_lang::stdlib::builtin_registry::미분_중앙차분
            {
                args.get(2..).unwrap_or_default()
            } else { args };
            let exact = scalar_args.iter().all(|arg| match &arg.expr.kind {
                ExprKind::CollectionConstructor { elements } => elements.iter().all(|element| integer(element)),
                _ => match self.program.numeric_constraint_plan.as_ref().and_then(|plan| plan.expressions.get(&arg.expr.id)) {
                    Some(TypeRef::Applied { name, args }) if name == "차림" =>
                        matches!(args.as_slice(), [element] if NumericKind::from_type(element) == Some(NumericKind::Integer)),
                    _ => integer(&arg.expr),
                },
            });
            exact.then_some(NumericKind::Integer)
        } else { collection_numeric_kind };
        let collection_numeric_kind = if ddonirang_lang::stdlib::canonicalize_stdlib_alias(func)
            == ddonirang_lang::stdlib::builtin_registry::들어있나
        {
            use crate::numeric_constraint_plan::NumericKind;
            args.first().and_then(|arg| {
                let plan = self.program.numeric_constraint_plan.as_ref()?;
                let integer = |node: &Expr| match plan.expressions.get(&node.id) {
                    Some(kind) => NumericKind::from_type(kind) == Some(NumericKind::Integer),
                    None => node.numeric_literal_source.as_ref().is_some_and(|s| !s.is_decimal()),
                };
                let proven = match &arg.expr.kind {
                    ExprKind::CollectionConstructor { elements } => elements.iter().all(integer),
                    _ => matches!(plan.expressions.get(&arg.expr.id),
                        Some(TypeRef::Applied { name, args }) if name == "차림"
                            && matches!(args.as_slice(), [kind] if NumericKind::from_type(kind) == Some(NumericKind::Integer))),
                };
                proven.then_some(NumericKind::Integer)
            })
        } else { collection_numeric_kind };
        let t24_plan = self.program.numeric_constraint_plan.as_ref().and_then(|plan| plan.t24_calls.get(&expr.id)).cloned();
        let function_map = self.program.numeric_constraint_plan.as_ref()
            .filter(|plan| plan.function_map_sources.contains_key(&expr.id))
            .filter(|_| !locals.contains_key(func) && !self.resource_exists(func))
            .map(|_| FunctionMapExecution { call: expr.id, input: producers.first().cloned().flatten() });
        let call = self.prepare_contextual_call(
            locals, func, values, location.clone(), None, assertion_input_types, None,
            collection_numeric_kind, t24_plan.as_ref(), function_map.as_ref(), Some(expr.id),
        );
        let call = match call {
            Ok(call) => call,
            Err(error) => return Err(self.locate_call_result_error(expr, location, error)),
        };
        if let Some(expected) = typed_overload_id {
            if !matches!(&call, PreparedRuntimeCall::Authored { seed, .. } if seed.id == expected) {
                return Err("E_ORDINARY_CALLABLE_NO_MATCH: 정적 정의와 실행 정의가 다릅니다".to_owned().into());
            }
        }        Ok(PreparedExpressionCall::RefreshCaller { call: call.with_argument_producers(producers), resource_backed_names, location })
    }

    fn locate_call_result_error(
        &self, expr: &Expr, location: Option<SourceSpan>, error: EvalError,
    ) -> EvalError {
        let error = match error {
            EvalError::MapDotKeyMissing { field, original_span: None } =>
                EvalError::MapDotKeyMissing { field, original_span: self.original_expression_span(expr.span) },
            other => other,
        };
        if self.program.public_callable_authored_owner().is_some()
            && matches!(error, EvalError::RationalZeroDenominator)
        {
            if let Some(location) = location {
                return EvalError::SourceLocated {
                    error: Box::new(error), span: (expr.span.start, expr.span.end),
                    line: location.start_line, column: location.start_col.unwrap_or(1),
                };
            }
        }
        error
    }

    fn original_divisor_location(&self, span: ddonirang_lang::Span) -> Option<((usize, usize), Option<String>)> {
        let program = self.program;
        let map = |source: &str| crate::source_analysis::static_span_in_original_source(
            &program.program, source, span.start, span.end,
        );
        if let Some(saved) = program.sealed_project_sources() {
            let preparation = saved.preparation();
            let (start, end) = map(&preparation.source)?;
            let (path, original) = preparation.original_span(ddonirang_lang::Span::new(start, end)).ok()?;
            let (_, capture) = saved.captures().iter().find(|(owner, _)| owner == &path)?;
            capture.text().get(original.start..original.end)?;
            Some(((original.start, original.end), Some(path)))
        } else if program.embedded_gaji_canonical_source.is_some() {
            let (path, span, _) = program.embedded_original_site(span)?;
            Some(((span.start, span.end), Some(path)))
        } else {
            Some((map(program.compiler_source_text()?)?, None))
        }
    }

    /// The one comparison of two 셈수, alone or inside a collection.
    pub(super) fn binary64_order(&self, left: ddonirang_core::binary64::Binary64Value,
        right: ddonirang_core::binary64::Binary64Value) -> Result<std::cmp::Ordering, EvalError> {
        let left_ratio = left.exact_ratio();
        let right_ratio = right.exact_ratio();
        self.work_cost.borrow_mut().charge_bigint_rational_primitive(
            &[left_ratio.numer(), left_ratio.denom(), right_ratio.numer(), right_ratio.denom()], &[],
        )?;
        if left.dim() != right.dim() {
            return Err(EvalError::Binary64Arithmetic(ddonirang_core::binary64::Binary64ArithmeticError::DimensionMismatch {
                left: left.dim(), right: right.dim(),
            }));
        }
        Ok(left_ratio.cmp(&right_ratio))
    }

    // F4: 이항식 전용 임시 값은 해당 경로에서만 스택에 둔다.
    fn eval_binary64_infix(&self, expr: &Expr, left: &Expr, l: &Value, op: &str, right: &Expr, r: &Value) -> Result<Value, EvalError> {
        use ddonirang_core::binary64::{Binary64Operation as Op, Binary64Value};
        if expr.source_negated_operand().is_some() {
            if let Value::Binary64(value) = r {
                return Ok(Value::Binary64(value.negate()));
            }
        }
        let operation = match op {
            "+" => Some(Op::Add), "-" => Some(Op::Subtract),
            "*" => Some(Op::Multiply), "/" => Some(Op::Divide),
            "==" | "!=" | "<" | "<=" | ">" | ">=" => None,
            _ => return Err("이 연산에는 8셈수 실행 규칙이 없습니다".to_owned().into()),
        };
        let operand = |source: &Expr, runtime: &Value| -> Result<Binary64Value, EvalError> { match runtime {
            Value::Binary64(value) => Ok(*value),
            Value::Fixed64(integer) if operation.is_some() && integer.frac_part() == 0
                && self.program.numeric_constraint_plan.as_ref()
                    .and_then(|plan| plan.expressions.get(&source.id))
                    .is_some_and(|kind| *kind == TypeRef::Named("바른수".into())) => {
                    let exact = BigRational::from_integer(BigInt::from(integer.int_part()));
                    let approximated = Binary64Value::from_exact(&exact, ddonirang_core::UnitDim::NONE)
                        .map_err(EvalError::Binary64Conversion)?;
                    if approximated.exact_ratio() != exact {
                        return Err("바른수를 8셈수로 정확히 넓힐 수 없습니다".to_owned().into());
                    }
                    Ok(approximated)
                }
            Value::Integer(integer) if operation.is_some() && self.program.numeric_constraint_plan.as_ref()
                .and_then(|plan| plan.expressions.get(&source.id))
                .is_some_and(|kind| *kind == TypeRef::Named("바른수".into())) => {
                let approximated = Binary64Value::from_exact(integer.ratio(), ddonirang_core::UnitDim::NONE)
                    .map_err(EvalError::Binary64Conversion)?;
                if &approximated.exact_ratio() != integer.ratio() {
                    return Err("바른수를 8셈수로 정확히 넓힐 수 없습니다".to_owned().into());
                }
                Ok(approximated)
            }
            _ => Err("8셈수와 다른 수의 씨를 함께 쓰려면 먼저 명시 변환하세요".to_owned().into()),
        }};
        let left = operand(left, l)?;
        let right = operand(right, r)?;
        if let Some(operation) = operation {
            let left_ratio = left.exact_ratio();
            let right_ratio = right.exact_ratio();
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                &[left_ratio.numer(), left_ratio.denom(), right_ratio.numer(), right_ratio.denom()], &[],
            )?;
            let value = left.arithmetic(right, operation).map_err(EvalError::Binary64Arithmetic)?;
            let ratio = value.exact_ratio();
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(&[], &[ratio.numer(), ratio.denom()])?;
            return Ok(Value::Binary64(value));
        }
        let order = self.binary64_order(left, right)?;
        Ok(Value::Bool(match op {
            "==" => order.is_eq(), "!=" => order.is_ne(),
            "<" => order.is_lt(), "<=" => order.is_le(),
            ">" => order.is_gt(), ">=" => order.is_ge(),
            _ => unreachable!("checked 8셈수 operator"),
        }))
    }

    fn eval_expression_jobs<'expr>(
        &mut self, root_locals: &mut ValueBindings, initial: &'expr Expr,
    ) -> Result<Value, EvalError>
    where
        'a: 'expr,
    {
        self.complete_expression_run(root_locals, ExpressionRun::new(initial))
    }

    pub(super) fn run_seed_body<'seed>(
        &mut self, body: Box<OpenSeedBody<'seed>>,
    ) -> Result<Value, EvalError>
    where
        'a: 'seed,
    {
        self.complete_expression_run(&mut ValueBindings::default(), ExpressionRun::from_seed(body))
    }

    pub(super) fn run_statement_body(
        &mut self, locals: &mut ValueBindings, body: BodyJobs<'_>,
    ) -> Result<FlowControl, EvalError> {
        let mut run = ExpressionRun::from_body(body);
        loop {
            match self.drive_expression_step(locals, &mut run)? {
                ExpressionRunProgress::BodyComplete(result) => return result,
                ExpressionRunProgress::Advanced => continue,
                _ => unreachable!("a statement body returns flow control"),
            }
        }
    }

    pub(super) fn poll_seed_madi(
        &mut self, seed: &'a SeedDef, project_entry: bool, slice: LiveMadiSlice<'_>,
        resume: Option<&SealedEvaluatorPause>,
    ) -> Result<SeedSliceOutcome, EvalError> {
        let invalid = |(stage, cause)| EvalError::Lifecycle {
            code: "E_WORK_SLICE_RESUME_STATE",
            message: format!("일시정지한 마디를 확인할 수 없습니다. 확인 항목 {stage} ({cause:?})"),
        };
        let (mut run, mut locals) = if let Some(pause) = resume {
            let (run, locals, meter, budget, root) = self.open_host_evaluation(pause, &slice.execution, &slice.parent).map_err(invalid)?;
            if root.is_some() { return Err(invalid(("최상위 실행 위치", SnapshotFailure::CustodyConflict))); }
            slice.budget.resume_verified(budget, &meter);
            *self.work_cost.borrow_mut() = meter;
            (run, locals)
        } else {
            match self.begin_seed_execution(seed, Vec::new(), project_entry)? {
                EnteredSeedBody::Open(body) => (ExpressionRun::from_seed(body), ValueBindings::default()),
                EnteredSeedBody::Ready(_) => return Ok(SeedSliceOutcome::Complete),
            }
        };
        loop {
            match self.poll_host_evaluation(&mut locals, &mut run, slice, None).map_err(invalid)? {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(result)) => {
                    result?;
                    return Ok(SeedSliceOutcome::Complete);
                }
                HostEvaluationStep::RetainedPause => self.resume_checked_live_slice(&mut locals, &mut run, slice).map_err(invalid)?,
                HostEvaluationStep::SealedPause(pause) => return Ok(SeedSliceOutcome::Paused(pause)),
                HostEvaluationStep::CapsuleTooLarge(actual) => return Err(ordinary_capsule_size_error(actual)),
                _ => unreachable!("an update seed returns a value"),
            }
        }
    }

    pub(super) fn poll_root_madi(
        &mut self, locals: &mut ValueBindings, statements: &[&'a Stmt], slice: LiveMadiSlice<'_>,
        resume: Option<&SealedEvaluatorPause>,
    ) -> Result<SeedSliceOutcome, EvalError> {
        let invalid = |(stage, cause)| EvalError::Lifecycle {
            code: "E_WORK_SLICE_RESUME_STATE",
            message: format!("일시정지한 최상위 문장을 확인할 수 없습니다. 확인 항목 {stage} ({cause:?})"),
        };
        let (start, mut restored) = if let Some(pause) = resume {
            let (run, previous, meter, budget, root) = self.open_host_evaluation(pause, &slice.execution, &slice.parent).map_err(invalid)?;
            let (id, snapshot) = root.ok_or_else(|| invalid(("최상위 실행 위치", SnapshotFailure::CustodyConflict)))?;
            let index = statements.iter().position(|statement| statement.id() == id)
                .ok_or_else(|| invalid(("최상위 실행 위치", SnapshotFailure::CustodyConflict)))?;
            slice.budget.resume_verified(budget, &meter);
            *self.work_cost.borrow_mut() = meter;
            *locals = previous;
            (index, Some((run, snapshot)))
        } else {
            (0, None)
        };
        for statement in statements.iter().skip(start) {
            let (mut run, snapshot) = restored.take().unwrap_or_else(|| {
                (ExpressionRun::from_body(BodyJobs::root(statement)), self.capture_frame_snapshot(locals))
            });
            let result = loop {
                match self.poll_host_evaluation(locals, &mut run, slice, Some((statement.id(), &snapshot))) {
                    Ok(HostEvaluationStep::Progress(ExpressionRunProgress::Advanced)) => continue,
                    Ok(HostEvaluationStep::Progress(ExpressionRunProgress::BodyComplete(result))) => break result,
                    Ok(HostEvaluationStep::RetainedPause) => {
                        if let Err(error) = self.resume_checked_live_slice(locals, &mut run, slice) { break Err(invalid(error)); }
                    }
                    Ok(HostEvaluationStep::SealedPause(pause)) => return Ok(SeedSliceOutcome::Paused(pause)),
                    Ok(HostEvaluationStep::CapsuleTooLarge(actual)) => break Err(ordinary_capsule_size_error(actual)),
                    Ok(_) => unreachable!("a root statement returns flow control"),
                    Err(error) => break Err(invalid(error)),
                }
            };
            if let Err(error) = result {
                self.restore_frame_snapshot(locals, &snapshot);
                return Err(error);
            }
            if self.aborted {
                self.restore_frame_snapshot_preserving_abort_contract_diag(locals, &snapshot);
                return Err(self.root_abort_error());
            }
            if let Err(error) = self.finish_root_turn(locals, statement) {
                self.restore_frame_snapshot(locals, &snapshot);
                return Err(error);
            }
        }
        Ok(SeedSliceOutcome::Complete)
    }

    fn complete_expression_run<'expr>(
        &mut self, root_locals: &mut ValueBindings, mut run: ExpressionRun<'expr>,
    ) -> Result<Value, EvalError>
    where
        'a: 'expr,
    {
        loop {
            match self.drive_expression_step(root_locals, &mut run)? {
                ExpressionRunProgress::Advanced => continue,
                ExpressionRunProgress::Complete(result) => return result,
                _ => unreachable!("an expression run returns a value"),
            }
        }
    }

    fn drive_expression_step<'expr>(
        &mut self, locals: &mut ValueBindings, run: &mut ExpressionRun<'expr>,
    ) -> Result<ExpressionRunProgress, EvalError>
    where
        'a: 'expr,
    {
        let Some(slice) = self.live_slice else {
            return Ok(self.advance_expression_run(locals, run, None));
        };
        let step = self.poll_host_evaluation(locals, run, slice, None);
        if let Ok(HostEvaluationStep::CapsuleTooLarge(actual)) = &step { return Err(ordinary_capsule_size_error(*actual)); }
        let progress = step.and_then(|progress| match progress {
                HostEvaluationStep::Progress(progress) => Ok(progress),
                HostEvaluationStep::CapsuleTooLarge(_) => unreachable!("handled before resuming"),
                HostEvaluationStep::RetainedPause => {
                    self.resume_checked_live_slice(locals, run, slice)?;
                    Ok(ExpressionRunProgress::Advanced)
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let (rebuilt, restored, meter, budget, root) = self.open_host_evaluation(&pause, &slice.execution, &slice.parent)?;
                    if root.is_some() { return Err(("최상위 실행 위치", SnapshotFailure::CustodyConflict)); }
                    *locals = restored;
                    *run = rebuilt;
                    slice.budget.resume_verified(budget, &meter);
                    *self.work_cost.borrow_mut() = meter;
                    Ok(ExpressionRunProgress::Advanced)
                }
            });
        progress.map_err(|(stage, cause)| {
            let mut message = format!("일시정지한 실행조각을 확인할 수 없습니다. 확인 항목 {stage} ({cause:?})");
            if stage == "자원 변경" && matches!(cause, SnapshotFailure::LimitExceeded) {
                message = "자원 변경 기록이 보관 한도를 넘었습니다 (LimitExceeded). 이 마디는 끝나지 않았습니다. 한 마디에 바꾸는 칸을 줄이거나 여러 마디로 나누세요. 감기 예제의 첫 마디는 2,470명에서 완료됐고 2,480명에서 멈췄습니다. 작품마다 한도에 닿는 인원은 다릅니다.".into();
                let fraction = self.resources.iter().filter_map(|(name, value)| match value {
                    Value::Rational(ratio) => Some((name, ratio.ratio().denom().bits())),
                    _ => None,
                }).max_by_key(|(_, bits)| *bits);
                if let Some((name, bits)) = fraction {
                    let mut lines = self.program.program.origin.source.lines().enumerate().filter_map(|(i, line)| {
                        let (before, _) = line.split_once("<-")?;
                        (before.split_whitespace().last()? == name.as_str()).then_some(i + 1)
                    });
                    let place = match (lines.next(), lines.next()) {
                        (Some(row), None) => format!(" {row}줄의 대입을 확인하세요."),
                        _ => String::new(),
                    };
                    message.push_str(&format!(" 변경값에 `{name}`의 분수(분모 {bits}비트)가 있습니다.{place} 분수가 계속 길어지면 마디마다 필요한 자리에서 반올림해 보세요."));
                }
            }
            EvalError::Lifecycle { code: "E_WORK_SLICE_RESUME_STATE", message }
        })
    }

    fn poll_host_evaluation<'expr>(
        &mut self, locals: &mut ValueBindings, run: &mut ExpressionRun<'expr>, slice: LiveMadiSlice<'_>,
        root: Option<(NodeId, &EvalFrameSnapshot)>,
    ) -> Result<HostEvaluationStep, (&'static str, SnapshotFailure)>
    where 'a: 'expr {
        let progress = self.advance_expression_run(locals, run, Some(slice.budget));
        if !matches!(progress, ExpressionRunProgress::Paused) {
            return Ok(HostEvaluationStep::Progress(progress));
        }
        let Some(host) = self.capture_host_state(run, root) else { return Ok(HostEvaluationStep::RetainedPause); };
        let execution = self.live_evaluator_identity(&slice.execution);
        let receipt = self.work_cost.borrow().receipt();
        let admission = LiveSliceAdmission {
            execution: &execution, parent: &slice.parent, limits: receipt.limits,
            depth: receipt.counters.call_depth_current, rd206_resource_capability: receipt.rd206_resource_capability,
            slice_limits_enforced: receipt.slice_limits_enforced,
        };
        let supply = self.capture_paused_evaluation_with_host(locals, run, slice.budget, admission, Some(host))?;
        let (position, complete, flow_depth, rollback, results, calls, host): PausedEvaluationPosition =
            serde_json::from_slice(&supply.position).map_err(|_| ("실행 위치", SnapshotFailure::InvalidInput))?;
        let source = self.slice_source.get_or_init(|| super::slice_source::SliceSource::new(&self.program.program));
        let live_promises = if slice.ordinary { LiveBodyPromises::capture(run) } else { None };
        if !complete || results.is_none() || !position.resolve_cursors(source).is_some_and(|mut cursors|
            {
                if let Some(live) = &live_promises {
                    if live.restore(&mut cursors).is_none() { return false; }
                }
            cursors.can_rebuild_run(position.current_jobs, flow_depth, rollback.as_ref(),
                calls.as_ref().map(|calls| calls.rollbacks.as_slice()),
                host.as_ref().and_then(|host| host.value_body_rollback.as_ref()),
                host.as_ref().map_or(&[], |host| host.pending_value_rollbacks.as_slice())) })
        {
            return Ok(HostEvaluationStep::RetainedPause);
        }
        let encoded = if slice.ordinary {
            let actual = ordinary_capsule_size(supply.parts(), &supply.work).map_err(|error| ("실행조각 묶음", error))?;
            if actual > crate::logical_input_tape::ORDINARY_CAPSULE_LIMIT { return Ok(HostEvaluationStep::CapsuleTooLarge(actual)); }
            encode_ordinary_live_slice_payload(supply.parts(), &supply.work, admission, &self.work_cost.borrow(), slice.budget)
        } else { encode_live_slice_payload_for(supply.parts(), &supply.work, false) };
        let bytes = match encoded {
            Ok(bytes) => bytes,
            Err(SnapshotFailure::LimitExceeded) if !slice.ordinary => return Ok(HostEvaluationStep::RetainedPause),
            Err(error) => return Err(("실행조각 묶음", error)),
        };
        let seal = Sha256::digest(&bytes).into();
        Ok(HostEvaluationStep::SealedPause(SealedEvaluatorPause { bytes, seal, depth: admission.depth, live_promises }))
    }

    fn open_host_evaluation(
        &mut self, pause: &SealedEvaluatorPause, execution: &[u8; 32], parent: &[u8; 32],
    ) -> Result<(ExpressionRun<'a>, ValueBindings, WorkCostMeter, WorkSliceBudget, Option<(NodeId, EvalFrameSnapshot)>), (&'static str, SnapshotFailure)> {
        let identity = self.live_evaluator_identity(execution);
        let receipt = self.work_cost.borrow().receipt();
        let admission = LiveSliceAdmission {
            execution: &identity, parent, limits: receipt.limits, depth: pause.depth,
            rd206_resource_capability: receipt.rd206_resource_capability,
            // A reopened product slice must carry the admitted flag. The
            // committed parent can still contain the initial false marker.
            slice_limits_enforced: self.live_slice.is_some() || receipt.slice_limits_enforced,
        };
        let (parts, digests, meter, budget) = check_live_slice_payload_for(&pause.bytes, &pause.seal, admission, self.live_slice.is_some_and(|slice| slice.ordinary))
            .map_err(|error| ("실행조각 묶음", error))?;
        let (position, complete, flow_depth, rollback, results, calls, host): PausedEvaluationPosition =
            serde_json::from_slice(parts.position).map_err(|_| ("실행 위치", SnapshotFailure::InvalidInput))?;
        let Some(mut host) = host.filter(|_| complete) else { return Err(("호스트 실행 상태", SnapshotFailure::InvalidInput)); };
        self.subject_stage = self.reopen_subject_stage(host.subject_stage.take())
            .map_err(|error| ("임자 상태 복원", error))?;
        if position.activations.iter().filter(|activation| matches!(activation.owner, ActivationOwner::Seed(_))).count() as u64 != pause.depth {
            return Err(("호출 깊이", SnapshotFailure::CustodyConflict));
        }
        let results = results.as_deref().and_then(crate::replay_evidence::StagedResultEmissionsV1::decode_paused)
            .ok_or(("임시 결과 증거", SnapshotFailure::InvalidInput))?;
        let floors = position.frame_binding_floors();
        let rollback = rollback.map(|frames| frames.try_map(|frame| self.decode_rollback_frame(frame, floors[0]))).transpose()
            .map_err(|error| ("되돌리기 상태 복원", error))?;
        let mut calls = calls.map(|calls| self.decode_invocations(calls, &floors)).transpose()
            .map_err(|error| ("호출 문맥 복원", error))?;
        if calls.as_ref().is_some_and(|calls| calls.invocation_ordinal != host.invocation_ordinal) {
            return Err(("호출 순번", SnapshotFailure::CustodyConflict));
        }
        let value_frames = host.value_body_rollback.take().map(|frames| frames.try_map(|frame| self.decode_rollback_frame(frame, *floors.last().unwrap()))).transpose()
            .map_err(|error| ("안은문장 되돌리기", error))?;
        let pending_frames = std::mem::take(&mut host.pending_value_rollbacks).into_iter()
            .map(|saved| {
                let floor = *floors.get(saved.frame).ok_or(SnapshotFailure::CustodyConflict)?;
                saved.try_map(|frame| self.decode_rollback_frame(frame, floor))
            }).collect::<Result<Vec<_>, _>>()
            .map_err(|error| ("안은문장 자식 계산 되돌리기", error))?;
        let source = self.slice_source.get_or_init(|| super::slice_source::SliceSource::new(&self.program.program));
        let mut rebound = position.resolve_cursors(source).ok_or(("실행 위치", SnapshotFailure::CustodyConflict))?;
        if let Some(live) = &pause.live_promises {
            live.restore(&mut rebound).ok_or(("옛값 보관", SnapshotFailure::CustodyConflict))?;
        }
        let (mut run, flow) = rebound.rebuild_run(
            position.current_jobs, flow_depth, parts.operands, &digests.operands, rollback, calls.as_mut(), value_frames, pending_frames, self.program, PausedViewSource::context(self),
        ).map_err(|error| ("식 실행 상태 복원", error))?;
        let mut locals = ValueBindings::default();
        self.restore_paused_evaluation_state(&mut locals, &mut run, parts, &digests)?;
        self.flow_stack = flow;
        self.result_emissions = results;
        if let Some(calls) = calls { calls.install(self); }
        let root = host.root_statement.take().map(|root| {
            self.decode_rollback_frame(root.snapshot, floors[0]).map(|snapshot| (root.id, snapshot))
        }).transpose().map_err(|error| ("최상위 문장 되돌리기", error))?;
        self.install_host_state(host).map_err(|error| ("호스트 실행 상태", error))?;
        Ok((run, locals, meter, budget, root))
    }

    fn capture_host_state(&self, run: &ExpressionRun<'_>, root: Option<(NodeId, &EvalFrameSnapshot)>) -> Option<HostEvaluationState> {
        let eligible_job = |job: &PendingExpression<'_>| matches!(job,
            PendingExpression::Left { .. } | PendingExpression::Right { .. } | PendingExpression::NumberConversion { .. }
            | PendingExpression::CallReturned { .. } | PendingExpression::BlockReturned { .. } | PendingExpression::PipeStage { .. }
            | PendingExpression::SelectionIndex { .. } | PendingExpression::ValueBody { .. }
            | PendingExpression::Argument { .. } | PendingExpression::BuiltinArgument { .. } | PendingExpression::AggregatePayload { .. }
            | PendingExpression::SelectionTarget { .. } | PendingExpression::CollectionTransform { .. }
            | PendingExpression::WidenInteger { .. } | PendingExpression::ProgressionArgument { .. }
            | PendingExpression::ChoiceCondition { .. } | PendingExpression::ChoiceValue { .. }
            | PendingExpression::SumPayload { .. } | PendingExpression::ProductField { .. }
            | PendingExpression::BarArgument { .. } | PendingExpression::MagnifierTarget(_)
            | PendingExpression::MagnifierTime { .. }
            | PendingExpression::ResultTableTime { .. } | PendingExpression::XyDisplay { .. });
        if !run.jobs.pending.iter().all(eligible_job)
            || run.root_body.as_ref().is_some_and(|body| body.rollback_frames().is_none())
            || run.stack.iter().any(|activation| {
                let jobs = match &activation.body {
                    ActiveBody::Seed(body) if body.paused_scope().is_some() => &body.jobs,
                    ActiveBody::Seed(_) => return true,
                    ActiveBody::Effect(body) => &body.jobs,
                    ActiveBody::Anonymous(body) => &body.jobs,
                };
                jobs.rollback_frames().is_none() || !activation.caller.pending.iter().all(eligible_job)
            })
        {
            return None;
        }
        if self.aborted || self.source_read_scope.is_some()
            || !self.explicit_nfc_provenance.is_empty()
            || !self.pending_async_signals.is_empty() || self.async_outbox.is_staging() || !self.async_wait_receipts.is_empty()
            || self.active_function_sources.is_some() || self.active_function_graph.is_some()
            || !static_sum_definitions_match(self.program, &self.sum_definitions)
            || self.compatibility_lifecycle.has_units()
            || (run.stack.is_empty() && (self.pure_seed_depth != 0 || self.current_seed_name.is_some() || self.active_callable_name.is_some()
                || self.current_owner_identity.is_some() || !self.result_place_frames.is_empty()))
            || self.contract_condition_spans.as_ref().is_some_and(|spans| !spans.borrow().is_empty())
        {
            return None;
        }
        let floors = run.frame_binding_floors();
        let value_body_rollback = match &run.work {
            Some(ExpressionWork::Expression(ExpressionInput::ValueBody { jobs, input: None, .. })) => {
                Some(jobs.rollback_frames()?.try_map(|snapshot| self.encode_rollback_frame(snapshot, *floors.last().unwrap())).ok()?)
            }
            _ => None,
        };
        let mut pending_value_rollbacks = Vec::new();
        for (frame, jobs) in run.stack.iter().map(|activation| &activation.caller).chain(std::iter::once(&run.jobs)).enumerate() {
            for (job, pending) in jobs.pending.iter().enumerate() {
                let PendingExpression::ValueBody { expression, jobs, request, .. } = pending else { continue; };
                request.checkpoint_position()?;
                let (snapshot, assignment) = request.checkpoint_rollbacks()?;
                let frames = PendingValueRollback { frame, job, expression: expression.id,
                    body: jobs.rollback_frames()?, request: snapshot, assignment };
                pending_value_rollbacks.push(frames.try_map(|snapshot| self.encode_rollback_frame(snapshot, floors[frame])).ok()?);
            }
        }
        let root_statement = match root {
            Some((id, snapshot)) => Some(SealedRootStatement { id, snapshot: self.encode_rollback_frame(snapshot, floors[0]).ok()? }),
            None => None,
        };
        let roots = self.source_root_values.borrow().iter().map(|(id, value)| {
            Ok((id.to_string(), save_paused_runtime_value(value)?))
        }).collect::<Result<FrameLocalValues, SnapshotFailure>>().ok()?;
        let roles = source_root_integer_positions(self.program, &roots).ok()?;
        let source_root_values = encode_paused_locals_with_positions(&[roots], &[roles], self.live_slice.is_some_and(|slice| slice.ordinary)).ok()?;
        let subject_stage = self.subject_stage.as_ref().map(|stage| stage.borrow().seal_for_pause()).transpose().ok()?;
        Some(HostEvaluationState {
            subject_stage, root_statement, value_body_rollback, pending_value_rollbacks, source_root_values,
            invocation_ordinal: self.invocation_ordinal,
            lambda_next_id: super::LAMBDA_SEQ.load(std::sync::atomic::Ordering::Relaxed),
            rng_state: self.rng_state, input_reads: self.input_reads.borrow().clone(),
            pending_declarations: self.pending_top_level_decl_names.iter().cloned().collect(),
            root_program_active: self.root_program_active, start_occurrences: self.start_occurrences,
            lifecycle_active: self.compatibility_lifecycle.active, derived_initialized: self.derived_initialized,
            guard_rejected: self.guard_rejected, factor_route_counts: self.factor_route_counts.clone(),
            factor_bits_total: self.factor_bits_total, factor_bits_min: self.factor_bits_min, factor_bits_max: self.factor_bits_max,
            public_observations: self.public_observations.clone(),
        })
    }

    fn reopen_subject_stage(&self, sealed: Option<crate::unit_wire::subject_execution::SealedSubjectStage>)
        -> Result<Option<Rc<RefCell<crate::unit_wire::subject_execution::SubjectExecutionStage>>>, SnapshotFailure>
    {
        match (&self.subject_stage, sealed) {
            (None, None) => Ok(None),
            (Some(stage), Some(sealed)) => Ok(Some(Rc::new(RefCell::new(stage.borrow().reopen_for_pause(sealed)?)))),
            _ => Err(SnapshotFailure::CustodyConflict),
        }
    }

    fn install_host_state(&mut self, host: HostEvaluationState) -> Result<(), SnapshotFailure> {
        if host.lambda_next_id == 0 || host.lambda_next_id == u64::MAX { return Err(SnapshotFailure::InvalidInput); }
        let (frames, actual) = check_paused_locals_positions(
            &host.source_root_values, &Sha256::digest(&host.source_root_values).into(), 1, self.live_slice.is_some_and(|slice| slice.ordinary), true,
        )?;
        let [roots] = <[FrameLocalValues; 1]>::try_from(frames).map_err(|_| SnapshotFailure::InvalidInput)?;
        let expected = source_root_integer_positions(self.program, &roots)?;
        if actual.as_slice() != [expected] { return Err(SnapshotFailure::CustodyConflict); }
        let value_source = PausedViewSource::context(self);
        let roots = roots.into_iter().map(|(key, value)| {
            let id = key.parse::<u64>().ok().filter(|id| id.to_string() == key).ok_or(SnapshotFailure::InvalidInput)?;
            Ok((id, value_source.restore(&value)?))
        }).collect::<Result<BTreeMap<_, _>, SnapshotFailure>>()?;
        *self.source_root_values.borrow_mut() = roots;
        self.rng_state = host.rng_state;
        self.invocation_ordinal = host.invocation_ordinal;
        *self.input_reads.borrow_mut() = host.input_reads;
        self.pending_top_level_decl_names = host.pending_declarations.into_iter().collect();
        self.root_program_active = host.root_program_active;
        self.start_occurrences = host.start_occurrences;
        self.compatibility_lifecycle.active = host.lifecycle_active;
        self.derived_initialized = host.derived_initialized;
        self.guard_rejected = host.guard_rejected;
        self.factor_route_counts = host.factor_route_counts;
        self.factor_bits_total = host.factor_bits_total;
        self.factor_bits_min = host.factor_bits_min;
        self.factor_bits_max = host.factor_bits_max;
        self.public_observations = host.public_observations;
        // A cold process must not issue an identity already used before the pause.
        // Other live contexts keep their existing monotonically increasing sequence.
        super::LAMBDA_SEQ.fetch_max(host.lambda_next_id, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn resume_checked_live_slice<'expr>(
        &mut self,
        locals: &mut ValueBindings,
        run: &mut ExpressionRun<'expr>,
        slice: LiveMadiSlice<'_>,
    ) -> Result<(), (&'static str, SnapshotFailure)>
    where
        'a: 'expr,
    {
        let execution = self.live_evaluator_identity(&slice.execution);
        let receipt = self.work_cost.borrow().receipt();
        let admission = LiveSliceAdmission {
            execution: &execution, parent: &slice.parent, limits: receipt.limits,
            depth: receipt.counters.call_depth_current,
            rd206_resource_capability: receipt.rd206_resource_capability,
            slice_limits_enforced: receipt.slice_limits_enforced,
        };
        let supply = self.capture_paused_evaluation(locals, run, slice.budget, admission)?;
        let parts = supply.parts();
        let digests = parts.digests();
        let binding = digests.bind(admission);
        let work = &supply.work;
        let (decoded_position, recorded_foreach, flow_depth, rollback, results, calls, _): PausedEvaluationPosition =
            serde_json::from_slice(parts.position).map_err(|_| ("실행 위치", SnapshotFailure::InvalidInput))?;
        let include_foreach = recorded_foreach;
        // Runtime-only nodes can still run in this invocation. They cannot
        // yet supply a source address for a newly constructed evaluator.
        let mut rebound = if recorded_foreach {
            decoded_position.resolve_cursors(
                self.slice_source.get_or_init(|| super::slice_source::SliceSource::new(&self.program.program)),
            )
        } else {
            None
        };
        let payload = if rebound.is_some() {
            let encoded = if slice.ordinary {
                encode_ordinary_live_slice_payload(parts, work, admission, &self.work_cost.borrow(), slice.budget)
            } else { encode_live_slice_payload_for(parts, work, false) };
            match encoded {
                Ok(bytes) => Some(bytes),
                // Separate local supplies remain usable in this open evaluator.
                Err(SnapshotFailure::LimitExceeded) if !slice.ordinary => None,
                Err(error) => return Err(("실행조각 묶음", error)),
            }
        } else {
            None
        };
        let (restored_parts, restored_digests, restored_meter, _) = match &payload {
            Some(bytes) => {
                let restored = check_live_slice_payload_for(bytes, &Sha256::digest(bytes).into(), admission, slice.ordinary)
                    .map_err(|error| ("실행조각 묶음", error))?;
                if restored.0.position != parts.position {
                    return Err(("실행 위치", SnapshotFailure::CustodyConflict));
                }
                restored
            }
            None => {
                let (meter, budget) = check_paused_work_supply(
                    work, &Sha256::digest(work).into(), binding, admission.limits, admission.depth,
                ).map_err(|error| ("작업량 봉인", error))?;
                (parts, digests, meter, budget)
            }
        };

        if payload.is_none() {
            rebound = None;
        }
        // A complete expression continuation can replace the previous evaluator
        // state while retaining the surrounding transaction and its admission.
        if let Some(results) = results.as_deref().filter(|_| rebound.as_ref().is_some_and(|cursors|
            cursors.can_rebuild_run(decoded_position.current_jobs, flow_depth, rollback.as_ref(),
                calls.as_ref().map(|calls| calls.rollbacks.as_slice()), None, &[]))) {
            let results = crate::replay_evidence::StagedResultEmissionsV1::decode_paused(results)
                .ok_or(("임시 결과 증거 복원", SnapshotFailure::InvalidInput))?;
            let floors = decoded_position.frame_binding_floors();
            let rollback = rollback.map(|frames| frames.try_map(|frame| self.decode_rollback_frame(frame, floors[0]))).transpose()
                .map_err(|error| ("되돌리기 상태 복원", error))?;
            let mut calls = calls.map(|calls| self.decode_invocations(calls, &floors)).transpose()
                .map_err(|error| ("호출 문맥 복원", error))?;
            let (rebuilt, flow) = rebound.take().expect("complete source continuation")
                .rebuild_run(decoded_position.current_jobs, flow_depth, restored_parts.operands, &restored_digests.operands,
                    rollback, calls.as_mut(), None, Vec::new(), self.program, PausedViewSource::context(self))
                .map_err(|error| ("식 실행 상태 복원", error))?;
            *run = rebuilt;
            self.flow_stack = flow;
            self.result_emissions = results;
            if let Some(calls) = calls { calls.install(self); }
            Ok(())
        } else if let Some(cursors) = rebound.as_mut() {
            let value_source = PausedViewSource { program: Some(self.program), ordinary: slice.ordinary, assets: self.source_bound_binary_assets, subject: self.subject_stage.as_deref() };
            run.restore_source_bound_operands(
                &mut self.flow_stack, restored_parts.operands, &restored_digests.operands, cursors, value_source,
            )
        } else {
            let value_source = PausedViewSource { program: Some(self.program), ordinary: slice.ordinary, assets: self.source_bound_binary_assets, subject: self.subject_stage.as_deref() };
            run.restore_pending_operands(
                &mut self.flow_stack, restored_parts.operands, &restored_digests.operands, include_foreach, value_source,
            )
        }.map_err(|error| ("피연산자 복원", error))?;
        self.restore_paused_evaluation_state(locals, run, restored_parts, &restored_digests)?;
        if let Some(cursors) = rebound {
            cursors.install(run);
        }
        slice.budget.renew(&restored_meter);
        *self.work_cost.borrow_mut() = restored_meter;
        Ok(())
    }

    fn live_evaluator_identity(&self, execution: &[u8; 32]) -> [u8; 32] {
        let mut digest = Sha256::new();
        digest.update(b"ddn.resume.local-evaluator.v1\0");
        digest.update(execution);
        digest.update(self.program.source_identity.as_bytes());
        digest.finalize().into()
    }

    fn capture_paused_evaluation(
        &mut self, locals: &ValueBindings, run: &mut ExpressionRun<'_>, budget: &WorkSliceBudget,
        admission: LiveSliceAdmission<'_>,
    ) -> Result<PausedEvaluationSupply, (&'static str, SnapshotFailure)> {
        self.capture_paused_evaluation_with_host(locals, run, budget, admission, None)
    }

    fn capture_paused_evaluation_with_host(
        &mut self, locals: &ValueBindings, run: &mut ExpressionRun<'_>, budget: &WorkSliceBudget,
        admission: LiveSliceAdmission<'_>, host: Option<HostEvaluationState>,
    ) -> Result<PausedEvaluationSupply, (&'static str, SnapshotFailure)> {
        let position = run.control_position().ok_or(("실행 위치", SnapshotFailure::InvalidInput))?;
        let ordinary = self.live_slice.is_some_and(|slice| slice.ordinary);
        let source = self.slice_source.get_or_init(|| super::slice_source::SliceSource::new(&self.program.program));
        let rebound = position.resolve_cursors(source);
        let operand_source = Some((self.program, rebound.as_ref()));
        let (operands, include_foreach) = match run.encode_pending_operands_for(&mut self.flow_stack, true, ordinary, operand_source) {
            Ok(operands) => (operands, true),
            // This fallback still needs the opened transaction's large pending queue.
            Err(_) => (run.encode_pending_operands_for(&mut self.flow_stack, false, ordinary, operand_source)
                .map_err(|error| ("피연산자", error))?, false),
        };
        let rollback = if include_foreach {
            run.root_body.as_ref().and_then(BodyJobs::rollback_frames)
                .and_then(|frames| frames.try_map(|snapshot| self.encode_rollback_frame(snapshot, run.root_binding_floor)).ok())
        } else {
            None
        };
        let calls = if include_foreach && !run.stack.is_empty()
            && run.stack.iter().filter(|activation| matches!(&activation.body, ActiveBody::Seed(_))).count() as u64 == admission.depth
        {
            self.encode_invocations(run).ok()
        } else {
            None
        };
        let results = if include_foreach && (run.stack.is_empty() || calls.is_some()) {
            self.result_emissions.encode_paused()
        } else {
            None
        };
        let position_value = (position, include_foreach, self.flow_stack.len(), rollback, results, calls, host);
        let position = if ordinary { encode_live_position(&position_value, true) }
            else { serde_json::to_vec(&position_value).map_err(|_| SnapshotFailure::InvalidInput) }
            .map_err(|error| ("실행 위치", error))?;
        let mut supply = PausedEvaluationSupply {
            position, operands,
            locals: run.encode_owned_frame_locals(locals, self, ordinary).map_err(|error| ("지역값", error))?,
            outputs: self.encode_paused_outputs().map_err(|error| ("임시 출력", error))?,
            staged: self.encode_staged_resources().map_err(|error| {
                let stage = if ordinary && matches!(error, SnapshotFailure::LimitExceeded) {
                    "자원 변경: 마디 중간의 자원과 변경 목록을 보관할 한도를 넘었습니다. 한 마디에 바꾸는 칸 수를 줄이거나, 여러 마디로 나누어 보세요"
                } else {
                    "자원 변경"
                };
                (stage, error)
            })?,
            lexical: self.encode_paused_lexical_scopes().map_err(|error| ("이름의 씨와 범위", error))?,
            work: Vec::new(),
        };
        let digests = supply.parts().digests();
        supply.work = encode_paused_work_supply(digests.bind(admission), &self.work_cost.borrow(), budget)
            .map_err(|error| ("작업량 봉인", error))?;
        Ok(supply)
    }

    fn encode_invocations(&self, run: &ExpressionRun<'_>) -> Result<SealedInvocationStack, SnapshotFailure> {
        if self.source_read_scope.is_some() {
            return Err(SnapshotFailure::UnsupportedDurability);
        }
        let pure_depth = run.stack.iter().filter(|activation|
            matches!(&activation.body, ActiveBody::Seed(body) if body.is_pure_callable())).count();
        if pure_depth != self.pure_seed_depth { return Err(SnapshotFailure::CustodyConflict); }
        let floors = run.frame_binding_floors();
        let rollbacks = run.stack.iter().enumerate().map(|(index, activation)| {
            let jobs = match &activation.body {
                ActiveBody::Seed(seed) if seed.paused_scope().is_some() => &seed.jobs,
                ActiveBody::Seed(_) => return Err(SnapshotFailure::UnsupportedDurability),
                ActiveBody::Effect(body) => &body.jobs,
                ActiveBody::Anonymous(body) => &body.jobs,
            };
            jobs.rollback_frames().ok_or(SnapshotFailure::UnsupportedDurability)?
                .try_map(|snapshot| self.encode_rollback_frame(snapshot, floors[index + 1]))
        }).collect::<Result<Vec<_>, _>>()?;
        let places = self.encode_result_places(&self.result_place_frames, self.live_slice.is_some_and(|slice| slice.ordinary))?;
        let mut anonymous_places = Vec::new();
        for (index, activation) in run.stack.iter().enumerate() {
            if let ActiveBody::Anonymous(body) = &activation.body {
                anonymous_places.push((index, self.encode_result_places(body.suspended_result_places(), self.live_slice.is_some_and(|slice| slice.ordinary))?));
            }
        }
        Ok(SealedInvocationStack {
            rollbacks,
            current_seed: self.current_seed_name.clone(), active_callable: self.active_callable_name.clone(),
            current_owner: self.current_owner_identity.clone(), invocation_ordinal: self.invocation_ordinal, places,
            anonymous_places,
        })
    }

    fn encode_result_places(&self, places: &[CallableResultPlaceFrame], ordinary: bool) -> Result<Vec<SealedResultPlace>, SnapshotFailure> {
        places.iter().map(|place| {
            let kind = ExpectedTypePosition::capture(place.result_type.as_ref());
            if matches!(kind, ExpectedTypePosition::RuntimeOnly) { return Err(SnapshotFailure::UnsupportedDurability); }
            if place.place.value().is_none() && place.producer.is_some() { return Err(SnapshotFailure::CustodyConflict); }
            let value = place.place.value().map(|value| {
                let value = save_paused_runtime_value(value)?;
                let roles = result_place_integer_positions(Some(self.program), place.definition_id, &place.canonical_name, place.result_type.as_ref(), &value, place.producer.as_ref())?;
                let row = FrameLocalValues::from([("value".into(), value)]);
                encode_paused_locals_with_positions(&[row], &[roles], ordinary)
            }).transpose()?;
            Ok(SealedResultPlace {
                definition_id: place.definition_id,
                canonical_name: place.canonical_name.clone(), identity: place._invocation_identity.clone(), kind, value,
                producer: place.producer.clone(),
            })
        }).collect()
    }

    fn decode_invocations(&self, calls: SealedInvocationStack, floors: &[Option<usize>]) -> Result<RestoredInvocationStack, SnapshotFailure> {
        if floors.len() != calls.rollbacks.len() + 1 { return Err(SnapshotFailure::CustodyConflict); }
        let rollbacks = calls.rollbacks.into_iter().enumerate()
            .map(|(index, frames)| frames.try_map(|frame| self.decode_rollback_frame(frame, floors[index + 1])))
            .collect::<Result<Vec<_>, _>>()?;
        let places = Self::decode_result_places(calls.places, PausedViewSource::context(self))?;
        let mut anonymous_places = BTreeMap::new();
        for (index, saved) in calls.anonymous_places {
            if anonymous_places.insert(index, Self::decode_result_places(saved, PausedViewSource::context(self))?).is_some() {
                return Err(SnapshotFailure::CustodyConflict);
            }
        }
        Ok(RestoredInvocationStack {
            pure_seed_depth: 0, // populated from the rebound source definitions
            rollbacks, current_seed: calls.current_seed, active_callable: calls.active_callable,
            current_owner: calls.current_owner, invocation_ordinal: calls.invocation_ordinal, places,
            anonymous_places,
        })
    }

    fn decode_result_places(saved: Vec<SealedResultPlace>, value_source: PausedViewSource<'_>) -> Result<Vec<CallableResultPlaceFrame>, SnapshotFailure> {
        saved.into_iter().map(|saved| {
            let invalid = SnapshotFailure::InvalidInput;
            if saved.identity.len() != 64 || !saved.identity.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid);
            }
            let result_type = saved.kind.resolve().ok_or(invalid)?;
            let mut place = ResultPlace::new();
            if saved.value.is_none() && saved.producer.is_some() { return Err(SnapshotFailure::CustodyConflict); }
            if let Some(bytes) = saved.value {
                let (frames, actual) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), 1, value_source.ordinary, true)?;
                let [frame] = <[FrameLocalValues; 1]>::try_from(frames).map_err(|_| invalid)?;
                if frame.len() != 1 { return Err(invalid); }
                let value = frame.get("value").ok_or(invalid)?;
                let expected = result_place_integer_positions(value_source.program, saved.definition_id, &saved.canonical_name, result_type.as_ref(), value, saved.producer.as_ref())?;
                if actual.as_slice() != [expected] { return Err(SnapshotFailure::CustodyConflict); }
                place.assign_sequential(value_source.restore(value)?);
            }
            Ok(CallableResultPlaceFrame {
                definition_id: saved.definition_id,
                canonical_name: saved.canonical_name, _invocation_identity: saved.identity, result_type, place, producer: saved.producer,
            })
        }).collect()
    }

    fn rollback_context(&self) -> EvalContext<'a> {
        let mut context = EvalContext::new(
            self.program, self.world, self.defaults, self.param_overrides, InputState::new(0, 0),
            0, self.tick_id, self.project_asset_registry,
        );
        context.source_bound_binary_assets = self.source_bound_binary_assets;
        context.live_slice = self.live_slice;
        context
    }

    fn encode_rollback_frame(&self, snapshot: &EvalFrameSnapshot, local_binding_floor: Option<usize>) -> Result<SealedRollbackFrame, SnapshotFailure> {
        // A one-name frame cannot reconstruct the remaining resources in a fresh context.
        if snapshot.changed_name.is_some() || !snapshot.resources.1.is_empty()
            || snapshot.locals.as_ref().is_some_and(|locals| !locals.1.is_empty())
            || !snapshot.explicit_nfc_provenance.is_empty()
            || !static_sum_definitions_match(self.program, &snapshot.sum_definitions)
        {
            return Err(SnapshotFailure::UnsupportedDurability);
        }

        let subject_stage = snapshot.subject_stage.as_ref().map(|stage| stage.seal_for_pause()).transpose()?;
        let mut context = self.rollback_context();
        context.subject_stage = snapshot.subject_stage.as_ref().map(|stage| Rc::new(RefCell::new(stage.clone())));
        let mut locals = ValueBindings::default();
        context.restore_frame_snapshot(&mut locals, snapshot);
        let rows = locals.iter().map(|(name, value)| Ok((name.clone(), save_paused_runtime_value(value)?)))
            .collect::<Result<FrameLocalValues, SnapshotFailure>>()?;
        let roots = snapshot.source_root_values.iter().map(|(id, value)| Ok((id.to_string(), save_paused_runtime_value(value)?)))
            .collect::<Result<FrameLocalValues, SnapshotFailure>>()?;
        let root_roles = source_root_integer_positions(self.program, &roots)?;
        let local_roles = rollback_integer_positions(&context, &rows, local_binding_floor)?;
        Ok(SealedRollbackFrame {
            subject_stage,
            start_occurrences: snapshot.start_occurrences, lifecycle_active: snapshot.lifecycle_active,
            derived_initialized: snapshot.derived_initialized, guard_rejected: snapshot.guard_rejected,
            routes: snapshot.factor_route_counts.clone(), factor_bits_total: snapshot.factor_bits_total,
            factor_bits_min: snapshot.factor_bits_min, factor_bits_max: snapshot.factor_bits_max,
            bindings: encode_paused_locals_with_positions(&[rows, roots], &[local_roles, root_roles], self.live_slice.is_some_and(|slice| slice.ordinary))?,
            has_locals: snapshot.locals.is_some(), local_binding_floor,
            staged: context.encode_staged_resources()?, outputs: context.encode_paused_outputs()?,
            lexical: context.encode_paused_lexical_scopes()?,
            result_emissions: snapshot.result_emissions.encode_paused().ok_or(SnapshotFailure::LimitExceeded)?,
            public_observations: snapshot.public_observations.clone(),
        })
    }

    fn decode_rollback_frame(&self, frame: SealedRollbackFrame, local_binding_floor: Option<usize>) -> Result<EvalFrameSnapshot, SnapshotFailure> {
        if frame.local_binding_floor != local_binding_floor { return Err(SnapshotFailure::CustodyConflict); }
        let mut context = self.rollback_context();
        context.subject_stage = self.reopen_subject_stage(frame.subject_stage)?;
        let ordinary = self.live_slice.is_some_and(|slice| slice.ordinary);
        let (frames, actual) = check_paused_locals_positions(&frame.bindings, &Sha256::digest(&frame.bindings).into(), 2, ordinary, true)?;
        let [locals, roots] = <[FrameLocalValues; 2]>::try_from(frames).map_err(|_| SnapshotFailure::InvalidInput)?;
        let root_roles = source_root_integer_positions(self.program, &roots)?;
        context.restore_paused_lexical_scopes(&frame.lexical, &Sha256::digest(&frame.lexical).into())?;
        let local_roles = rollback_integer_positions(&context, &locals, local_binding_floor)?;
        if actual.as_slice() != [local_roles, root_roles] { return Err(SnapshotFailure::CustodyConflict); }
        if !frame.has_locals && !locals.is_empty() { return Err(SnapshotFailure::InvalidInput); }
        let value_source = PausedViewSource::context(&context);
        let locals = locals.into_iter().map(|(name, value)| Ok((name, value_source.restore(&value)?)))
            .collect::<Result<HashMap<_, _>, SnapshotFailure>>()?;
        let roots = roots.into_iter().map(|(key, value)| {
            let id = key.parse::<u64>().ok().filter(|id| id.to_string() == key).ok_or(SnapshotFailure::InvalidInput)?;
            Ok((id, value_source.restore(&value)?))
        }).collect::<Result<BTreeMap<_, _>, SnapshotFailure>>()?;
        context.restore_staged_resources(&frame.staged, &Sha256::digest(&frame.staged).into())?;
        context.restore_paused_outputs(&frame.outputs, &Sha256::digest(&frame.outputs).into())?;
        let mut snapshot = context.capture_frame_snapshot_with_locals(&ValueBindings::from(locals), frame.has_locals);
        snapshot.start_occurrences = frame.start_occurrences;
        snapshot.lifecycle_active = frame.lifecycle_active;
        snapshot.derived_initialized = frame.derived_initialized;
        snapshot.guard_rejected = frame.guard_rejected;
        snapshot.factor_route_counts = frame.routes;
        snapshot.factor_bits_total = frame.factor_bits_total;
        snapshot.factor_bits_min = frame.factor_bits_min;
        snapshot.factor_bits_max = frame.factor_bits_max;
        snapshot.source_root_values = roots;
        snapshot.public_observations = frame.public_observations;
        snapshot.result_emissions = crate::replay_evidence::StagedResultEmissionsV1::decode_paused(&frame.result_emissions)
            .ok_or(SnapshotFailure::InvalidInput)?;
        Ok(snapshot)
    }

    fn restore_paused_evaluation_state(
        &mut self, locals: &mut ValueBindings, run: &mut ExpressionRun<'_>, parts: LiveSliceParts<'_>,
        digests: &LiveSlicePartDigests,
    ) -> Result<(), (&'static str, SnapshotFailure)> {
        let previous_lexical = (self.const_scopes.clone(), self.binding_type_scopes.clone(), self.local_body_scopes.clone(),
            self.root_binding_types.clone(), self.sum_pattern_bindings.clone());
        self.restore_paused_lexical_scopes(parts.lexical, &digests.lexical)
            .map_err(|error| ("이름의 씨와 범위 복원", error))?;
        if let Err(error) = run.restore_owned_frame_locals(locals, parts.locals, &digests.locals, self) {
            (self.const_scopes, self.binding_type_scopes, self.local_body_scopes, self.root_binding_types, self.sum_pattern_bindings) = previous_lexical;
            return Err(("지역값 복원", error));
        }
        self.restore_staged_resources(parts.staged, &digests.staged)
            .map_err(|error| ("자원 변경 복원", error))?;
        self.restore_paused_outputs(parts.outputs, &digests.outputs)
            .map_err(|error| ("임시 출력 복원", error))
    }

    fn advance_expression_run<'expr>(
        &mut self, root_locals: &mut ValueBindings, run: &mut ExpressionRun<'expr>,
        budget: Option<&WorkSliceBudget>,
    ) -> ExpressionRunProgress
    where
        'a: 'expr,
    {
        // A statement driver owns its supplied locals. An expression driver
        // may have been entered with an independent lambda capture map; that
        // map must not inherit the surrounding evaluator's name declarations.
        if run.root_binding_floor.is_none() && run.stack.is_empty() && run.root_body.is_some()
            && (self.program.compiler_source_text().is_some() || self.program.sealed_project_sources().is_some()) {
            run.root_binding_floor = Some(self.local_body_scopes.last().map_or(self.binding_type_scopes.len() - 1, |scope| scope.type_floor));
        }
        let work = run.work.take().expect("an expression run is advanced only while it is active");
        let next = match work {
            ExpressionWork::Expression(input) => {
                let locals = match run.stack.last_mut() {
                    Some(activation) => activation.body.parts().0,
                    None => &mut *root_locals,
                };
                match self.resume_expression_jobs(locals, &mut run.jobs, input, budget) {
                    ExpressionStep::Paused(pending_input) => {
                        run.work = Some(ExpressionWork::Expression(pending_input));
                        return ExpressionRunProgress::Paused;
                    }
                    ExpressionStep::Complete(result) => {
                        if run.stack.is_empty() && run.root_body.is_none() {
                            return ExpressionRunProgress::Complete(result);
                        }
                        ExpressionWork::Body(BodyInput::Expression(result))
                    }
                    ExpressionStep::AnonymousBody(body, tail) => {
                        let body = self.enter_anonymous_body(locals, body, tail);
                        let binding_scope_start = body.has_scope().then_some(self.binding_type_scopes.len() - 1);
                        run.stack.push(ExpressionActivation { body: ActiveBody::Anonymous(Box::new(body)), caller: std::mem::take(&mut run.jobs), binding_scope_start });
                        ExpressionWork::Body(BodyInput::Start)
                    }
                    ExpressionStep::EffectBody(body) => {
                        let body = self.enter_effect_body(locals, body);
                        let binding_scope_start = body.has_scope().then_some(self.binding_type_scopes.len() - 1);
                        run.stack.push(ExpressionActivation { body: ActiveBody::Effect(Box::new(body)), caller: std::mem::take(&mut run.jobs), binding_scope_start });
                        ExpressionWork::Body(BodyInput::Start)
                    }
                    ExpressionStep::Invoke(call) => {
                        let static_seed = match &*call {
                            PreparedRuntimeCall::Authored { ordinary_body_owner: Some(owner), result_rule: None, .. } => {
                                self.ordinary_body_for_owner(owner).filter(|seed| seed.body.is_some())
                            }
                            _ => None,
                        };
                        if let Some(seed) = static_seed {
                            let PreparedRuntimeCall::Authored { arguments, argument_producers, .. } = *call else {
                                unreachable!("a static seed is resolved only for an authored call");
                            };
                            match self.enter_static_seed_body(seed, arguments, &argument_producers) {
                                Ok(EnteredSeedBody::Open(body)) => {
                                    run.stack.push(ExpressionActivation { binding_scope_start: body.binding_scope_start, body: ActiveBody::Seed(body), caller: std::mem::take(&mut run.jobs) });
                                    ExpressionWork::Body(BodyInput::Start)
                                }
                                Ok(EnteredSeedBody::Ready(value)) => {
                                    ExpressionWork::Expression(ExpressionInput::Returned(Ok(value), self.completed_storage_producer.take()))
                                }
                                Err(error) => ExpressionWork::Expression(ExpressionInput::Returned(Err(error), None)),
                            }
                        } else {
                            let result = self.complete_prepared_call(*call);
                            let producer = self.completed_storage_producer.take();
                            ExpressionWork::Expression(ExpressionInput::Returned(result, producer))
                        }
                    }
                }
            }
            ExpressionWork::Body(input) => {
                let active = run.stack.last_mut().map(|activation| &mut activation.body);
                if matches!(&active, Some(ActiveBody::Anonymous(body)) if body.tail.is_none()) {
                    let BodyInput::Expression(result) = input else {
                        unreachable!("anonymous tail receives its expression result");
                    };
                    self.finish_anonymous_activation(root_locals, run, result);
                    return ExpressionRunProgress::Advanced;
                }
                let (locals, body_jobs) = match active {
                    Some(active) => active.parts(),
                    None => (&mut *root_locals, run.root_body.as_mut().expect("active root body")),
                };
                match self.resume_body_jobs(locals, body_jobs, input, budget) {
                    BodyStep::Paused => {
                        run.work = Some(ExpressionWork::Body(BodyInput::Start));
                        return ExpressionRunProgress::Paused;
                    }
                    BodyStep::Expression(expression, expected) => {
                        run.jobs = ExpressionJobs::default();
                        ExpressionWork::Expression(ExpressionInput::Evaluate(expression, expected))
                    }
                    BodyStep::Statement(stmt) => {
                        ExpressionWork::Body(BodyInput::Statement(self.eval_stmt(locals, stmt)))
                    }
                    BodyStep::Complete(result) => {
                        let Some(active) = run.stack.last_mut().map(|activation| &mut activation.body) else {
                            run.root_body = None;
                            return ExpressionRunProgress::BodyComplete(result);
                        };
                        if let ActiveBody::Anonymous(body) = active {
                            match self.anonymous_body_tail(result) {
                                Ok(()) => {
                                    let tail = body.tail.take().expect("unstarted anonymous tail");
                                    run.jobs = ExpressionJobs::default();
                                    run.work = Some(ExpressionWork::Expression(ExpressionInput::Evaluate(tail, None)));
                                }
                                Err(error) => self.finish_anonymous_activation(root_locals, run, Err(error)),
                            }
                            return ExpressionRunProgress::Advanced;
                        }
                        let ExpressionActivation { body, caller, .. } = run.stack.pop().expect("active statement body");
                        run.jobs = caller;
                        let result = match body {
                            ActiveBody::Seed(body) => self.leave_static_seed_body(*body, result),
                            ActiveBody::Anonymous(_) => unreachable!("anonymous body completion is handled with its tail"),
                            ActiveBody::Effect(body) => {
                                let caller_locals = match run.stack.last_mut() {
                                    Some(parent) => parent.body.parts().0,
                                    None => &mut *root_locals,
                                };
                                *caller_locals = self.leave_effect_body(*body);
                                result.map(|_| Value::None)
                            }
                        };
                        let producer = self.completed_storage_producer.take();
                        ExpressionWork::Expression(ExpressionInput::Returned(result, producer))
                    }
                }
            }
        };
        run.work = Some(next);
        ExpressionRunProgress::Advanced
    }

    fn finish_anonymous_activation<'expr>(
        &mut self, root_locals: &mut ValueBindings, run: &mut ExpressionRun<'expr>,
        result: Result<Value, EvalError>,
    ) {
        let ExpressionActivation { body: ActiveBody::Anonymous(body), caller, .. } =
            run.stack.pop().expect("active anonymous body")
        else { unreachable!("only anonymous bodies have a pending tail") };
        let caller_locals = match run.stack.last_mut() {
            Some(parent) => parent.body.parts().0,
            None => root_locals,
        };
        let producer = if result.is_ok() {
            match caller.pending.last() {
                Some(PendingExpression::BlockReturned { expression }) => match &expression.kind {
                    ExprKind::FunctionBlock { result: tail, .. } =>
                        self.block_result_storage_producer(&body.locals, expression.id, tail)
                            .map(|proof| (expression.id, proof)),
                    _ => None,
                },
                _ => None,
            }
        } else { None };
        *caller_locals = self.leave_anonymous_body(*body);
        run.jobs = caller;
        run.work = Some(ExpressionWork::Expression(ExpressionInput::Returned(result, producer)));
    }

    // Release node evaluation temporaries before resuming pending calls.
    #[inline(never)]
    fn evaluate_expression_nodes<'expr>(
        &mut self, locals: &mut ValueBindings, pending: &mut Vec<PendingExpression<'expr>>,
        mut input: ExpressionInput<'expr>, budget: Option<&WorkSliceBudget>,
    ) -> ExpressionStep<'expr> {
        'evaluate: loop {
            if matches!(input, ExpressionInput::Evaluate(..))
                && budget.is_some_and(|budget| budget.reached(&self.work_cost.borrow()))
            {
                return ExpressionStep::Paused(input);
            }
            let result = 'node: {
                let (expression, expected) = match input {
                    ExpressionInput::Evaluate(expression, expected) => {
                        self.completed_storage_producer = None;
                        (expression, expected)
                    }
                    ExpressionInput::Returned(result, producer) => {
                        self.completed_storage_producer = producer;
                        break 'node result;
                    }
                    ExpressionInput::IntegerProduct { expression, mut product } => {
                        let answer = match self.resume_integer_product(&mut product, budget) {
                            Ok(Some(value)) => Ok(value),
                            Ok(None) => return ExpressionStep::Paused(ExpressionInput::IntegerProduct { expression, product }),
                            Err(error) => Err(error),
                        };
                        self.completed_storage_producer = None;
                        break 'node self.finish_expression_evaluation(expression, answer);
                    }
                    ExpressionInput::RationalProduct { expression, mut product } => {
                        let answer = match self.resume_rational_product(&mut product, budget) {
                            Ok(Some(value)) => Ok(value),
                            Ok(None) => return ExpressionStep::Paused(ExpressionInput::RationalProduct { expression, product }),
                            Err(error) => Err(error),
                        };
                        self.completed_storage_producer = None;
                        break 'node self.finish_expression_evaluation(expression, answer);
                    }
                    ExpressionInput::ValueBody { expression, mode, mut jobs, input: completed } => {
                        let answer = match self.resume_value_body_jobs(locals, &mut jobs, completed, budget) {
                            ValueBodyStep::Paused => {
                                return ExpressionStep::Paused(ExpressionInput::ValueBody {
                                    expression, mode, jobs, input: None,
                                });
                            }
                            ValueBodyStep::Evaluate(child, expected, request) => {
                                pending.push(PendingExpression::ValueBody { expression, mode, jobs, request });
                                input = ExpressionInput::Evaluate(child, expected);
                                continue 'evaluate;
                            }
                            ValueBodyStep::Complete(result) => result.and_then(|value| {
                                let value = self.finish_value_body_result(value)?;
                                Self::finish_value_body_expression(mode, value)
                            }),
                        };
                        self.completed_storage_producer = None;
                        break 'node self.finish_expression_evaluation(expression, answer);
                    }
                };
                if let Some(kind) = expected {
                    let Some(plan) = self.program.numeric_constraint_plan.as_ref() else {
                        break 'node self.eval_expr_expected(locals, expression, &kind);
                    };
                    if matches!(kind, TypeRef::Function { .. }) {
                        break 'node self.eval_expr_expected(locals, expression, &kind);
                    }
                    if plan.integer_widenings.contains(&expression.id)
                        && matches!(&kind, TypeRef::Named(name)
                            if ddonirang_lang::stdlib::canonicalize_type_alias(name) == "나눔수")
                    {
                        pending.push(PendingExpression::WidenInteger { expression });
                    }
                }
                let _registry_key = expr_registry_key(&expression.kind);
                let charge = self.work_cost.borrow_mut().charge_dispatch();
                if let Err(error) = charge {
                    break 'node self.finish_expression_evaluation(expression, Err(error.into()));
                }
                if let Some(value) = self.promise_values.get(&expression.id) {
                    break 'node self.finish_expression_evaluation(expression, Ok(value.clone()));
                }
                let answer = match &expression.kind {
                    // 연구92: the condition is read once and only the chosen side is evaluated.
                    // The condition and the chosen side wait in `pending` like the
                    // sides of `+`, so a long calculation inside may rest and resume.
                    ExprKind::Choice { condition, .. } => {
                        pending.push(PendingExpression::ChoiceCondition { expression });
                        input = ExpressionInput::Evaluate(condition, None);
                        continue 'evaluate;
                    }
                    ExprKind::Infix { left, op, right } => {
                        match self.infix_operand_expectations(locals, left, op, right) {
                            Ok((left_expected, right_expected)) => {
                                let operation = InfixOperation { expression, left, operator: op, right };
                                pending.push(PendingExpression::Left { operation, right_expected });
                                input = ExpressionInput::Evaluate(left, left_expected);
                                continue 'evaluate;
                            }
                            Err(error) => Err(error),
                        }
                    }
                    ExprKind::Call { args, func } => {
                        match self.start_call_expression(locals, expression, args, func) {
                            Ok(ExpressionCallStart::Prepared(prepared)) => {
                                match self.prepare_expression_return(locals, pending, expression, prepared) {
                                    Ok((value, proof)) => {
                                        self.completed_storage_producer = proof.map(|producer| (expression.id, producer));
                                        Ok(value)
                                    },
                                    Err(step) => return step,
                                }
                            }
                            Ok(ExpressionCallStart::NumberConversion { source, binary64 }) => {
                                pending.push(PendingExpression::NumberConversion { expression, binary64 });
                                input = ExpressionInput::Evaluate(source, None);
                                continue 'evaluate;
                            }
                            Ok(ExpressionCallStart::ResultTableTime { source, selection }) => {
                                pending.push(PendingExpression::ResultTableTime { expression, selection });
                                input = ExpressionInput::Evaluate(source, None);
                                continue 'evaluate;
                            }
                            Ok(ExpressionCallStart::Magnifier { target, call }) => {
                                pending.push(PendingExpression::MagnifierTarget(call));
                                input = ExpressionInput::Evaluate(target, None);
                                continue 'evaluate;
                            }
                            Ok(ExpressionCallStart::Bar(mut call)) => {
                                if let Some((index, argument)) = call.next() {
                                    pending.push(PendingExpression::BarArgument { call, index });
                                    input = ExpressionInput::Evaluate(argument, None);
                                    continue 'evaluate;
                                }
                                self.finish_bar_arguments(*call)
                            }
                            Ok(ExpressionCallStart::XyDisplay { display, selection }) => {
                                pending.push(PendingExpression::XyDisplay { expression, display, selection });
                                input = ExpressionInput::Evaluate(display, None);
                                continue 'evaluate;
                            }
                            Ok(ExpressionCallStart::CollectionTransform { input: argument, name }) => {
                                pending.push(PendingExpression::CollectionTransform {
                                    expression, input: argument, name,
                                });
                                input = ExpressionInput::Evaluate(argument, None);
                                continue 'evaluate;
                            }
                            Ok(ExpressionCallStart::Progression(mut call)) => {
                                if let Some(argument) = call.remaining.next() {
                                    let pin = argument.resolved_pin.as_deref();
                                    pending.push(PendingExpression::ProgressionArgument { expression, call, pin });
                                    input = ExpressionInput::Evaluate(&argument.expr, Some(TypeRef::Named("바른수".into())));
                                    continue 'evaluate;
                                }
                                self.finish_progression_range(expression, call.values)
                            }
                            Ok(ExpressionCallStart::Builtin(mut call)) => match call.next() {
                                Ok(Some((slot, argument))) => {
                                    pending.push(PendingExpression::BuiltinArgument { call, slot });
                                    input = ExpressionInput::Evaluate(argument, None);
                                    continue 'evaluate;
                                }
                                Ok(None) => self.finish_builtin_arguments(locals, *call),
                                Err(error) => Err(error),
                            },
                            Ok(ExpressionCallStart::Arguments(mut call)) => {
                                if let Some((slot, argument, expected)) = call.next() {
                                    pending.push(PendingExpression::Argument { call, slot });
                                    input = ExpressionInput::Evaluate(argument, Some(expected));
                                    continue 'evaluate;
                                }
                                let proof = if call.pinned_function.is_none() && call.generic_application.is_none()
                                    && !locals.contains_key(call.name) && !self.resource_exists(call.name) {
                                    self.map_call_storage_producer(expression.id, &call.values, &call.producers)
                                } else { None };
                                match self.finish_call_arguments(locals, *call) {
                                    Ok(prepared) => {
                                        match self.prepare_expression_return(locals, pending, expression, prepared) {
                                            Ok((value, produced)) => {
                                                self.completed_storage_producer = proof.or(produced).map(|producer| (expression.id, producer));
                                                Ok(value)
                                            },
                                            Err(step) => return step,
                                        }
                                    }
                                    Err(error) => Err(error),
                                }
                            }
                            Err(error) => Err(error),
                        }
                    }
                    ExprKind::SumBranchValue { owner, applied_owner, branch, payload } => {
                        match self.start_sum_arguments(expression, owner, applied_owner.as_ref(), branch, payload) {
                            Ok(mut sum) => match sum.next() {
                                Ok(Some((slot, argument))) => {
                                    pending.push(PendingExpression::SumPayload { sum: Box::new(sum), slot });
                                    input = ExpressionInput::Evaluate(argument, None);
                                    continue 'evaluate;
                                }
                                Ok(None) => Ok(sum.finish()),
                                Err(error) => Err(error),
                            },
                            Err(error) => Err(error),
                        }
                    }
                    ExprKind::CollectionConstructor { .. } | ExprKind::TupleConstructor { .. }
                    | ExprKind::Pack { .. }
                    | ExprKind::TemplateRender { .. } | ExprKind::FormulaEval { .. } => {
                        let mut aggregate = match &expression.kind {
                            ExprKind::CollectionConstructor { elements } => AggregateArguments::List {
                                remaining: elements.iter(),
                                values: Vec::with_capacity(elements.len()),
                                element_type: None,
                            },
                            ExprKind::TupleConstructor { elements } => AggregateArguments::Tuple {
                                remaining: elements.iter(),
                                values: Vec::with_capacity(elements.len()),
                            },
                            ExprKind::Pack { fields } => AggregateArguments::Pack {
                                remaining: fields.iter(),
                                values: BTreeMap::new(),
                            },
                            ExprKind::TemplateRender { inject, .. }
                            | ExprKind::FormulaEval { inject, .. } => AggregateArguments::Injection {
                                remaining: inject.iter(), values: BTreeMap::new(),
                            },
                            _ => unreachable!("aggregate variants are matched above"),
                        };
                        match aggregate.next(self) {
                            Ok(Some((key, argument))) => {
                                pending.push(PendingExpression::AggregatePayload {
                                    expression, aggregate: Box::new(aggregate), key, producers: Vec::new(),
                                });
                                input = ExpressionInput::Evaluate(argument, None);
                                continue 'evaluate;
                            }
                            Ok(None) => self.finish_aggregate_evaluation(locals, expression, aggregate),
                            Err(error) => Err(error),
                        }
                    }
                    ExprKind::MultiAxisSelection(selection) => {
                        if selection.writable {
                            Err("E_TENSOR_SELECTION_PLACE: 쓰기 위치는 값으로 읽을 수 없습니다".to_string().into())
                        } else {
                            pending.push(PendingExpression::SelectionTarget {
                                expression, selectors: &selection.selectors,
                            });
                            input = ExpressionInput::Evaluate(&selection.target, None);
                            continue 'evaluate;
                        }
                    }
                    ExprKind::ProductConstruction { owner, definition, fields, category } => {
                        match self.start_product_arguments(expression, owner, *definition, fields, category.is_some()) {
                            Ok(mut product) => match product.next() {
                                Ok(Some((slot, field))) => {
                                    pending.push(PendingExpression::ProductField { product: Box::new(product), slot });
                                    input = ExpressionInput::Evaluate(field, None);
                                    continue 'evaluate;
                                }
                                Ok(None) => self.finish_product_arguments(product),
                                Err(error) => Err(error),
                            },
                            Err(error) => Err(error),
                        }
                    }
                    ExprKind::Pipe { stages } => {
                        let mut remaining = stages.iter();
                        if let Some(stage) = remaining.next() {
                            let flow_slot = self.flow_stack.len();
                            self.flow_stack.push(None);
                            pending.push(PendingExpression::PipeStage { expression, remaining, flow_slot, last_value_source: None });
                            input = ExpressionInput::Evaluate(stage, None);
                            continue 'evaluate;
                        }
                        Ok(Value::None)
                    }
                    ExprKind::Eval { thunk, mode } => {
                        use ddonirang_lang::ThunkEvalMode;
                        let ExprKind::Thunk(body) = &thunk.kind else {
                            break 'node self.finish_expression_evaluation(expression, Err(
                                "평가 표지는 안은문장에만 붙일 수 있습니다".to_string().into(),
                            ));
                        };
                        if matches!(mode, ThunkEvalMode::Do) {
                            pending.push(PendingExpression::BlockReturned { expression });
                            return ExpressionStep::EffectBody(body);
                        }
                        input = ExpressionInput::ValueBody {
                            expression,
                            mode: *mode,
                            jobs: Box::new(self.enter_value_body_jobs(locals, body)),
                            input: None,
                        };
                        continue 'evaluate;
                    }
                    ExprKind::FunctionBlock { statements, result } => {
                        pending.push(PendingExpression::BlockReturned { expression });
                        return ExpressionStep::AnonymousBody(statements, result);
                    }
                    ExprKind::Var(name) => {
                        let shared = match pending.last() {
                            Some(PendingExpression::SelectionTarget { expression: selection, .. }) =>
                                self.shared_selection_target(locals, selection, expression, name),
                            _ => None,
                        };
                        match shared {
                            Some(target) => {
                                let Some(PendingExpression::SelectionTarget { expression: selection, selectors }) = pending.pop() else {
                                    unreachable!("a shared target waits for its selection")
                                };
                                let producer = self.evaluated_storage_producer(locals, expression);
                                let mut evaluation = SelectionEvaluation::new(&IndexedSelectionExpr::Axes(selectors), self.program.program.source_epoch);
                                let index = evaluation.next().expect("one index expression");
                                pending.push(PendingExpression::SelectionIndex {
                                    expression: selection, target, evaluation: Box::new(evaluation), producer,
                                });
                                input = ExpressionInput::Evaluate(index, None);
                                continue 'evaluate;
                            }
                            None => self.eval_other_expression(locals, expression),
                        }
                    }
                    _ => self.eval_other_expression(locals, expression),
                };
                self.finish_expression_evaluation(expression, answer)
            };

            return ExpressionStep::Complete(result);
        }
    }

    fn resume_expression_jobs<'expr>(
        &mut self, locals: &mut ValueBindings, jobs: &mut ExpressionJobs<'expr>,
        mut input: ExpressionInput<'expr>, budget: Option<&WorkSliceBudget>,
    ) -> ExpressionStep<'expr> {
        let pending = &mut jobs.pending;
        'evaluate: loop {
            let mut result = match self.evaluate_expression_nodes(locals, pending, input, budget) {
                ExpressionStep::Complete(result) => result,
                step => return step,
            };
            // A short promise already owns the failure. Do not consume its
            // placeholder as an operand or evaluate the remaining operands.
            if self.aborted && self.short_promise_abort.is_some() {
                self.completed_storage_producer = None;
                while let Some(frame) = pending.pop() {
                    match frame {
                        PendingExpression::PipeStage { flow_slot, .. } => self.flow_stack.truncate(flow_slot),
                        PendingExpression::ValueBody { expression, mode, jobs, request } => {
                            input = ExpressionInput::ValueBody {
                                expression, mode, jobs, input: Some((request, Ok(Value::None))),
                            };
                            continue 'evaluate;
                        }
                        _ => {}
                    }
                }
                return ExpressionStep::Complete(Ok(Value::None));
            }
            while let Some(frame) = pending.pop() {
                let (expression, answer) = match frame {
                    PendingExpression::BuiltinArgument { mut call, slot } => {
                        let expression = call.expression;
                        let answer = match result {
                            Ok(value) => {
                                let value = if ddonirang_lang::stdlib::source_snapshot::resolve(call.name).is_some() {
                                    if let Some(reference) = self.bind_source_snapshot_operand(&value) {
                                        if slot == 0 { call.source_reference = Some(reference); }
                                        Value::None
                                    } else { value }
                                } else { value };
                                call.values[slot] = Some(value);
                                match call.next() {
                                    Ok(Some((slot, argument))) => {
                                        pending.push(PendingExpression::BuiltinArgument { call, slot });
                                        input = ExpressionInput::Evaluate(argument, None);
                                        continue 'evaluate;
                                    }
                                    Ok(None) => self.finish_builtin_arguments(locals, *call),
                                    Err(error) => Err(error),
                                }
                            }
                            Err(error) => Err(error),
                        };
                        (expression, answer)
                    }
                    frame => match self.resume_pending_frame(locals, pending, frame, result) {
                        PendingResume::Value(value) => {
                            result = value;
                            continue;
                        }
                        PendingResume::Evaluate(next) => {
                            input = next;
                            continue 'evaluate;
                        }
                        PendingResume::Step(step) => return step,
                    },
                };
                result = self.finish_expression_evaluation(expression, answer);
                self.completed_storage_producer = None;
            }
            return ExpressionStep::Complete(result);
        }
    }

    #[inline(never)]
    fn resume_pending_frame<'expr>(
        &mut self, locals: &mut ValueBindings, pending: &mut Vec<PendingExpression<'expr>>,
        frame: PendingExpression<'expr>, mut result: Result<Value, EvalError>,
    ) -> PendingResume<'expr> {
        let mut storage_override = None;
        let (expression, answer) = match frame {
            PendingExpression::BuiltinArgument { .. } => unreachable!("builtins are handled by the caller"),
            PendingExpression::Left { operation, right_expected } => {
                let answer = match result {
                    Ok(left) => match Self::short_circuit_infix(operation.operator, &left) {
                        Ok(None) => {
                            let producer = self.evaluated_storage_producer(locals, operation.left);
                            pending.push(PendingExpression::Right { operation, left, producer });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(operation.right, right_expected));
                        }
                        Ok(Some(value)) => Ok(value),
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                (operation.expression, answer)
            }
            PendingExpression::Right { operation, left, .. } => {
                let answer = match result {
                    Ok(right) => match self.begin_integer_product(operation.expression, operation.operator, &left, &right) {
                        Ok(Some(product)) => {
                            return PendingResume::Evaluate(ExpressionInput::IntegerProduct { expression: operation.expression, product: Box::new(product) });
                        }
                        Ok(None) => match self.begin_rational_product(operation.expression, operation.operator, &left, &right) {
                            Ok(Some(product)) => {
                                return PendingResume::Evaluate(ExpressionInput::RationalProduct { expression: operation.expression, product: Box::new(product) });
                            }
                            Ok(None) => self.finish_infix_evaluation(locals, operation.expression, operation.left,
                                operation.operator, operation.right, left, right),
                            Err(error) => Err(error),
                        },
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                (operation.expression, answer)
            }
            PendingExpression::Argument { mut call, slot } => {
                let expression = call.expression;
                let answer = match result {
                    Ok(value) => {
                        call.producers[slot] = self.evaluated_storage_producer(locals, &call.arguments[slot].expr);
                        call.values[slot] = Some(value);
                        if let Some((slot, argument, expected)) = call.next() {
                            pending.push(PendingExpression::Argument { call, slot });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(argument, Some(expected)));
                        }
                        let proof = if call.pinned_function.is_none() && call.generic_application.is_none()
                            && !locals.contains_key(call.name) && !self.resource_exists(call.name) {
                            self.map_call_storage_producer(expression.id, &call.values, &call.producers)
                        } else { None };
                        match self.finish_call_arguments(locals, *call) {
                            Ok(prepared) => {
                                match self.prepare_expression_return(locals, pending, expression, prepared) {
                                    Ok((value, produced)) => {
                                        storage_override = proof.or(produced);
                                        Ok(value)
                                    },
                                    Err(step) => return PendingResume::Step(step),
                                }
                            }
                            Err(error) => Err(error),
                        }
                    }
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::NumberConversion { expression, binary64 } => {
                (expression, result.and_then(|value| {
                    if matches!(&expression.kind, ExprKind::Call { func, .. } if func == ddonirang_lang::ast::EXACT_SQRT_FORM) {
                        self.evaluate_exact_root(&value)
                    } else if matches!(&expression.kind, ExprKind::Call { func, .. } if func == ddonirang_lang::ast::INTEGER_CONVERSION_FORM) {
                        self.convert_exact_integer(&value)
                    } else { self.convert_number(&value, binary64) }
                }))
            }
            PendingExpression::ResultTableTime { expression, selection } => {
                let answer = result.and_then(|value| {
                    let Value::TimePolicy(policy) = value else {
                        return Err("E_BOGAE_TIME_POLICY_INVALID: 시간은 보개시간값이어야 합니다".to_string().into());
                    };
                    self.finish_checked_result_table(selection.map(|selection| *selection), Some(policy))
                });
                (expression, answer)
            }
            PendingExpression::MagnifierTarget(call) => {
                let MagnifierArguments { expression, seed, recipe, time } = *call;
                let answer = match result.and_then(|value|
                    self.finish_magnifier_target(expression, seed, recipe, value)
                ) {
                    Ok(relation) => {
                        if let Some(argument) = time {
                            pending.push(PendingExpression::MagnifierTime {
                                expression, relation: Box::new(Value::BogaeRelation(relation)),
                            });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(argument, None));
                        }
                        Ok(Value::BogaeRelation(relation))
                    }
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::MagnifierTime { expression, mut relation } => {
                let answer = result.and_then(|value| {
                    let Value::TimePolicy(policy) = value else {
                        return Err("E_BOGAE_TIME_POLICY_INVALID: 시간은 보개시간값이어야 합니다".to_string().into());
                    };
                    let Value::BogaeRelation(ddonirang_lang::runtime::BogaeRelationValue::Magnifier { time_override, .. }) = relation.as_mut() else {
                        unreachable!("only magnifier relations wait for this time argument");
                    };
                    *time_override = Some(policy);
                    Ok(*relation)
                });
                (expression, answer)
            }
            PendingExpression::BarArgument { mut call, index } => {
                let expression = call.expression;
                let answer = match result.and_then(|value| call.accept(index, value)) {
                    Ok(()) => {
                        if let Some((index, argument)) = call.next() {
                            pending.push(PendingExpression::BarArgument { call, index });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(argument, None));
                        }
                        self.finish_bar_arguments(*call)
                    }
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::XyDisplay { expression, display, selection } => {
                let answer = result.and_then(|value| {
                    self.work_cost.borrow_mut().charge_element_visits(2)?;
                    let selection = crate::authored_bogae::xy::bind_display_units(*selection, display, &value)
                        .map_err(|failure| self.locate_xy_error(failure))?;
                    Ok(Value::View(ddonirang_lang::runtime::ViewValue::SelectedXy(selection)))
                });
                (expression, answer)
            }
            PendingExpression::CollectionTransform { expression, input, name } => {
                let answer = result.and_then(|sequence|
                    self.finish_collection_transform(locals, expression, input, name, sequence)
                );
                (expression, answer)
            }
            PendingExpression::ProgressionArgument { expression, mut call, pin } => {
                let answer = match result.and_then(|value| call.add(pin, value)) {
                    Ok(()) => {
                        if let Some(argument) = call.remaining.next() {
                            let pin = argument.resolved_pin.as_deref();
                            pending.push(PendingExpression::ProgressionArgument { expression, call, pin });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(&argument.expr, Some(TypeRef::Named("바른수".into()))));
                        }
                        self.finish_progression_range(expression, call.values)
                    }
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::SumPayload { mut sum, slot } => {
                let expression = sum.expression;
                let answer = result.and_then(|value| {
                    let expected = &sum.schema[slot];
                    if let Err(detail) = self.check_value_type(&value, &expected.type_ref) {
                        return Err(type_mismatch_error(
                            &expected.binder, &detail.expected, &detail.actual,
                        ));
                    }
                    let ExprKind::SumBranchValue { payload, .. } = &expression.kind else { unreachable!("sum source") };
                    let index = payload.len() - sum.remaining.len() - 1;
                    let child = &payload[index].value;
                    if let Some(producer) = self.evaluated_storage_producer(locals, child) {
                        if !matches!(&producer, StorageProducer::Source(node) if *node == child.id) {
                            sum.producers.push((index, producer));
                        }
                    }
                    sum.values.insert(expected.binder.clone(), value);
                    Ok(())
                });
                let answer = match answer {
                    Ok(()) => match sum.next() {
                        Ok(Some((slot, argument))) => {
                            pending.push(PendingExpression::SumPayload { sum, slot });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(argument, None));
                        }
                        Ok(None) => {
                            storage_override = projected_field_producer(self.program, expression, std::mem::take(&mut sum.producers));
                            Ok(sum.finish())
                        },
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::AggregatePayload { expression, mut aggregate, key, mut producers } => {
                // Only positional containers use this projection. The child
                // is captured before the next expression can change locals.
                let position = match (&*aggregate, &expression.kind) {
                    (AggregateArguments::List { values, .. }, ExprKind::CollectionConstructor { elements })
                    | (AggregateArguments::Tuple { values, .. }, ExprKind::TupleConstructor { elements }) =>
                        Some((values.len(), elements.as_slice())),
                    _ => None,
                };
                let child = position.map(|(index, elements)| (index, &elements[index])).or_else(|| {
                    if let (AggregateArguments::Pack { remaining, .. }, ExprKind::Pack { fields }) = (&*aggregate, &expression.kind) {
                        let index = fields.len() - remaining.len() - 1;
                        Some((index, &fields[index].1))
                    } else { None }
                });
                if result.is_ok() {
                    if let Some((index, child)) = child {
                        if let Some(producer) = self.evaluated_storage_producer(locals, child) {
                            if !matches!(&producer, StorageProducer::Source(node) if *node == child.id) {
                                producers.push((index, producer));
                            }
                        }
                    }
                }
                let scene_pair = self.program.numeric_constraint_plan.as_ref()
                    .is_some_and(|plan| plan.scene_pairs.contains(&expression.id));
                let answer = match result.and_then(|value| aggregate.push(key, value, scene_pair)
                    .map_err(|error| {
                        let span = child.and_then(|(_, item)| self.original_expression_span(item.span));
                        self.program.name_nominal_mismatch(error).with_type_span(span)
                    })) {
                    Ok(()) => match aggregate.next(self) {
                        Ok(Some((key, argument))) => {
                            pending.push(PendingExpression::AggregatePayload {
                                expression, aggregate, key, producers,
                            });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(argument, None));
                        }
                        Ok(None) => {
                            if let Some((_, elements)) = position {
                                let has_source = self.program.numeric_constraint_plan.as_ref()
                                    .is_some_and(|plan| plan.sequence_sources.contains_key(&expression.id));
                                if has_source && (!producers.is_empty()
                                    || (!elements.is_empty() && self.source_storage_producer(locals, expression).is_none())) {
                                    storage_override = Some(StorageProducer::Sequence {
                                        sequence: expression.id,
                                        children: producers.into_iter().map(|(index, proof)| (index, Arc::new(proof))).collect(),
                                    });
                                }
                            } else if matches!(expression.kind, ExprKind::Pack { .. }) {
                                storage_override = projected_field_producer(self.program, expression, producers);
                            }
                            self.finish_aggregate_evaluation(locals, expression, *aggregate)
                        }
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::SelectionTarget { expression, selectors } => {
                let answer = match result {
                    Ok(target) => {
                        let ExprKind::MultiAxisSelection(source) = &expression.kind else { unreachable!("selection source") };
                        let producer = self.evaluated_storage_producer(locals, &source.target);
                        let mut evaluation = SelectionEvaluation::new(&IndexedSelectionExpr::Axes(selectors),self.program.program.source_epoch);
                        if let Some(index) = evaluation.next() {
                            pending.push(PendingExpression::SelectionIndex {
                                expression, target: Arc::new(target), evaluation: Box::new(evaluation), producer,
                            });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(index, None));
                        }
                        evaluation.finish().and_then(|selection| {
                            let selected = producer.as_ref().and_then(|_| self.storage_selection(&target, &selection));
                            let answer = self.read_indexed_selection(locals, &target, &selection, expression);
                            if answer.is_ok() {
                                storage_override = selected.and_then(|selector| self.read_storage_producer(expression.id, selector, producer));
                            }
                            answer
                        })
                    }
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::SelectionIndex { expression, target, mut evaluation, producer } => {
                let answer = match result.and_then(|value| evaluation.accept(value)) {
                    Ok(()) => {
                        if let Some(index) = evaluation.next() {
                            pending.push(PendingExpression::SelectionIndex {
                                expression, target, evaluation, producer,
                            });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(index, None));
                        }
                        evaluation.finish().and_then(|selection| {
                            let selected = producer.as_ref().and_then(|_| self.storage_selection(&target, &selection));
                            let answer = self.read_indexed_selection(locals, &target, &selection, expression);
                            if answer.is_ok() {
                                storage_override = selected.and_then(|selector| self.read_storage_producer(expression.id, selector, producer));
                            }
                            answer
                        })
                    }
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::ProductField { mut product, slot } => {
                let expression = product.expression;
                if result.is_ok() && product.registered.is_none() {
                    let ExprKind::ProductConstruction { fields, .. } = &expression.kind else { unreachable!("product source") };
                    let index = fields.len() - product.remaining.len() - 1;
                    let child = &fields[index].expr;
                    if let Some(producer) = self.evaluated_storage_producer(locals, child) {
                        if !matches!(&producer, StorageProducer::Source(node) if *node == child.id) {
                            product.producers.push((index, producer));
                        }
                    }
                }
                let answer = match result.and_then(|value| product.accept(self, slot, value)) {
                    Ok(()) => match product.next() {
                        Ok(Some((slot, field))) => {
                            pending.push(PendingExpression::ProductField { product, slot });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(field, None));
                        }
                        Ok(None) => {
                            storage_override = projected_field_producer(self.program, expression, std::mem::take(&mut product.producers));
                            self.finish_product_arguments(*product)
                        },
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                (expression, answer)
            }
            PendingExpression::PipeStage { expression, mut remaining, flow_slot, mut last_value_source } => {
                let answer = match result {
                    Ok(value) => {
                        let ExprKind::Pipe { stages } = &expression.kind else { unreachable!("pipe stage source") };
                        let current = &stages[stages.len() - remaining.len() - 1];
                        if !matches!(value, Value::None) || self.pipe_stage_has_answer(current) {
                            last_value_source = Some(current.id);
                            self.flow_stack[flow_slot] = Some(value);
                        }
                        if let Some(stage) = remaining.next() {
                            pending.push(PendingExpression::PipeStage { expression, remaining, flow_slot, last_value_source });
                            return PendingResume::Evaluate(ExpressionInput::Evaluate(stage, None));
                        }
                        let last = self.flow_stack[flow_slot].take().unwrap_or(Value::None);
                        self.flow_stack.truncate(flow_slot);
                        Ok(last)
                    }
                    Err(error) => {
                        self.flow_stack.truncate(flow_slot);
                        Err(error)
                    }
                };
                (expression, answer)
            }
            PendingExpression::ValueBody { expression, mode, jobs, request } => {
                return PendingResume::Evaluate(ExpressionInput::ValueBody {
                    expression, mode, jobs, input: Some((request, result)),
                });
            }
            PendingExpression::BlockReturned { expression } => {
                if result.is_ok() {
                    storage_override = self.completed_storage_producer.as_ref()
                        .filter(|(source, _)| *source == expression.id).map(|(_, producer)| producer.clone());
                }
                (expression, result)
            },
            PendingExpression::CallReturned { expression, refresh } => {
                if result.is_ok() {
                    storage_override = self.completed_storage_producer.as_ref()
                        .and_then(|(_, producer)| self.call_result_storage_producer(expression.id, producer));
                }
                let answer = match refresh {
                    Some((resource_names, location)) => match result {
                        Ok(value) => {
                            self.refresh_caller_resource_bindings(locals, &resource_names);
                            Ok(value)
                        }
                        Err(error) => Err(self.locate_call_result_error(expression, location, error)),
                    },
                    None => result,
                };
                (expression, answer)
            }
            PendingExpression::ChoiceCondition { expression } => {
                let ExprKind::Choice { then_value, else_value, .. } = &expression.kind else { unreachable!("choice job") };
                let chosen = match result {
                    Ok(Value::Bool(true)) => Ok(then_value),
                    Ok(Value::Bool(false)) => Ok(else_value),
                    Ok(_) => Err("E_CHOICE_CONDITION: 값을 고르는 조건은 참거짓이어야 합니다".to_string().into()),
                    Err(error) => Err(error),
                };
                match chosen {
                    Ok(side) => {
                        pending.push(PendingExpression::ChoiceValue { expression });
                        return PendingResume::Evaluate(ExpressionInput::Evaluate(side, None));
                    }
                    Err(error) => (expression, Err(error)),
                }
            }
            PendingExpression::ChoiceValue { expression } => (expression, result),
            PendingExpression::WidenInteger { .. } => {
                result = result.and_then(Self::widen_integer_value);
                self.completed_storage_producer = None;
                return PendingResume::Value(result);
            }
        };
        result = self.finish_expression_evaluation(expression, answer);
        self.completed_storage_producer = if result.is_ok() {
            storage_override.map(|producer| (expression.id, producer))
        } else { None };
        PendingResume::Value(result)
    }

    fn finish_value_body_expression(
        mode: ddonirang_lang::ThunkEvalMode, value: Value,
    ) -> Result<Value, EvalError> {
        use ddonirang_lang::ThunkEvalMode;
        match mode {
            ThunkEvalMode::Value | ThunkEvalMode::Pipe => Ok(value),
            ThunkEvalMode::Bool => is_truthy(&value).map(Value::Bool),
            ThunkEvalMode::Not => is_truthy(&value).map(|condition| Value::Bool(!condition)),
            ThunkEvalMode::Do => unreachable!("side-effect mode does not produce a value body"),
        }
    }

    fn start_product_arguments<'expr>(
        &self, expression: &'expr Expr, owner: &'expr str, definition: ddonirang_lang::NodeId,
        fields: &'expr [ddonirang_lang::ArgBinding], nominal: bool,
    ) -> Result<ProductArguments<'expr>, EvalError> {
        let registered = if nominal {
            let resolved = self.program.nominal_constructors.get(&definition).cloned()
                .ok_or_else(|| EvalError::from(
                    "E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 봉인된 명목 정체와 생성 권한의 실행 공급이 필요합니다".to_string(),
                ))?;
            if resolved.category == 1 && self.subject_stage.is_none() {
                return Err("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 임자 생성에는 실제 Subject 수명 owner가 필요합니다".to_string().into());
            }
            Some(resolved)
        } else { None };
        let schema = self.program.products.get(owner).filter(|schema| schema.id == definition)
            .ok_or_else(|| EvalError::from(format!("E_PRODUCT_OWNER_MISMATCH: `{owner}`의 구성 schema가 일치하지 않습니다")))?;
        if schema.params.len() != fields.len() {
            return Err("E_PRODUCT_FIELD_MISSING: 구성 필드 수가 일치하지 않습니다".to_string().into());
        }
        Ok(ProductArguments {
            expression, owner, registered, params: schema.params.clone(),
            remaining: fields.iter(), values: BTreeMap::new(), producers: Vec::new(),
        })
    }

    fn finish_product_arguments(&mut self, product: ProductArguments<'_>) -> Result<Value, EvalError> {
        let ProductArguments { owner, registered, values, .. } = product;
        if let Some(registered)=registered {
            let slots=registered.slots.iter().map(|slot| {
                let value=values.get(&slot.label).ok_or_else(||EvalError::from("E_PRODUCT_FIELD_MISSING: 붙이가 없습니다".to_string()))?;
                Ok((slot.identity,slot.kind.clone(),resource_value_from_typed_value(value,&slot.kind)?))
            }).collect::<Result<Vec<_>,EvalError>>()?;
            let saved=ddonirang_core::nominal::NominalSlotTableV1::from_slots(registered.name_type,&slots,2_000_000,1_000_000)
                .map_err(|_|EvalError::from("E_SCHEMA_VALUE_LIMIT: 명목값의 크기 또는 붙이 결속이 잘못되었습니다".to_string()))?;
            let saved=Arc::new(saved);
            return if registered.category==1 {
                let handle=self.subject_stage.as_ref().ok_or_else(||EvalError::from("E_VC04_SUBJECT_CONTEXT_REQUIRED".to_string()))?
                    .borrow_mut().create(saved).map_err(EvalError::from)?;
                Ok(Value::SubjectHandleV1(Box::new(handle)))
            } else {Ok(Value::NominalValueV1(saved))};
        }
        let mut identity = ddonirang_lang::runtime::record_type_identity(
            &TypeRef::Named(owner.to_owned()), &self.program.record_schemas)?;
        let ddonirang_core::platform::RecordFieldType::Record { fields: field_types } = &mut identity else {
            return Err("E_PRODUCT_TYPE_IDENTITY: 묶음 타입이 필요합니다".to_string().into());
        };
        Ok(Value::Record { field_types: std::mem::take(field_types), fields: values })
    }

    fn start_sum_arguments<'expr>(
        &self, expression: &'expr Expr, owner: &'expr str, applied_owner: Option<&TypeRef>,
        branch: &'expr str, payload: &'expr [SumPayloadArgument],
    ) -> Result<SumArguments<'expr>, EvalError> {
        let schema = if let Some(kind) = applied_owner {
            let resolved = ddonirang_lang::sum_owner::resolve_applied_sum_owner(kind, expression.span)
                .map_err(EvalError::from)?;
            if resolved.key != owner {
                return Err("E_SUM_MATCH_OWNER_MISMATCH: 적용 고름씨 정체가 일치하지 않습니다".to_string().into());
            }
            resolved.branches.into_iter().find(|declaration| declaration.name == branch)
                .map(|declaration| declaration.payload)
        } else {
            self.sum_definitions.get(owner)
                .and_then(|branches| branches.iter().find(|declaration| declaration.name == branch))
                .map(|declaration| declaration.payload.clone())
        }.ok_or_else(|| EvalError::from(format!(
            "E_SUM_BRANCH_UNKNOWN: `{owner}.${branch}` 갈래가 선언되지 않았습니다",
        )))?;
        if schema.len() != payload.len() {
            return Err(format!(
                "E_SUM_BRANCH_PAYLOAD_REQUIRED: `{owner}.${branch}`의 값 개수가 일치하지 않습니다",
            ).into());
        }
        Ok(SumArguments {
            expression, owner, branch, remaining: payload.iter(), schema, values: BTreeMap::new(), producers: Vec::new(),
        })
    }

    fn prepare_expression_return<'expr>(
        &mut self, locals: &mut ValueBindings, pending: &mut Vec<PendingExpression<'expr>>,
        expression: &'expr Expr, prepared: PreparedExpressionCall,
    ) -> Result<(Value, Option<StorageProducer>), ExpressionStep<'expr>> {
        let (call, refresh) = match prepared {
            PreparedExpressionCall::Direct(call) => (call, None),
            PreparedExpressionCall::RefreshCaller { call, resource_backed_names, location } => {
                (call, Some((resource_backed_names, location)))
            }
        };
        match call {
            PreparedRuntimeCall::Ready(value) => {
                if let Some((resource_names, _)) = refresh {
                    self.refresh_caller_resource_bindings(locals, &resource_names);
                }
                Ok((value, None))
            }
            PreparedRuntimeCall::ReadyStorage(value, producer) => {
                if let Some((resource_names, _)) = refresh {
                    self.refresh_caller_resource_bindings(locals, &resource_names);
                }
                Ok((value, Some(producer)))
            }
            call @ PreparedRuntimeCall::Authored { .. } => {
                pending.push(PendingExpression::CallReturned { expression, refresh });
                Err(ExpressionStep::Invoke(Box::new(call)))
            }
        }
    }

    pub(super) fn infix_operand_expectations(
        &self,
        locals: &ValueBindings,
        left: &Expr,
        op: &str,
        right: &Expr,
    ) -> Result<(Option<TypeRef>, Option<TypeRef>), EvalError> {
        let comparison = matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=");
        if comparison {
            self.check_numeric_comparison_owners(locals, left, right, op, None)?;
        }
        // A statically issued rational operand supplies the unique
        // operator expectation to a source literal tree. This reuses
        // the typed declaration/pin path before rounding, not a cast
        // of an evaluated Fixed64 or a default for standalone (3/10).
        let (left_expected,right_expected) = if comparison {
            let rational = |expr: &Expr| match self.comparison_operand_type(locals,expr) {
                Some(ddonirang_core::platform::RecordFieldType::Named { ref name })
                    if ddonirang_lang::stdlib::canonicalize_type_alias(&name)=="나눔수" => Some(TypeRef::Named("나눔수".into())),
                _ if self.formula_answer_type(expr).is_some_and(|kind| matches!(kind,
                    ddonirang_core::platform::RecordFieldType::Named { name } if name == "나눔수")) => Some(TypeRef::Named("나눔수".into())),
                _ => None,
            };
            (rational(right),rational(left))
        } else { (None,None) };
        Ok((left_expected, right_expected))
    }

    pub(super) fn short_circuit_infix(op: &str, l: &Value) -> Result<Option<Value>, EvalError> {
        if matches!(op, "그리고" | "또는" | "&&" | "||") {
            let truth = is_truthy(l)?;
            if (matches!(op, "그리고" | "&&") && !truth)
                || (matches!(op, "또는" | "||") && truth)
            {
                return Ok(Some(Value::Bool(truth)));
            }
        }
        Ok(None)
    }

    fn integer_product_error(&self, error: ExactWorkError) -> EvalError {
        match error {
            ExactWorkError::HostMemory => self.work_cost.borrow().host_preflight_rejected("exact_number_host_allocation").into(),
            _ => format!("정확수 계산 진행 기록 오류: {error:?}").into(),
        }
    }

    fn begin_integer_product(&self, expression: &Expr, operator: &str, left: &Value, right: &Value)
        -> Result<Option<IntegerProduct>, EvalError>
    {
        if operator != "*" || !self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.expressions.get(&expression.id))
            .is_some_and(|kind| *kind == TypeRef::Named("바른수".into())) { return Ok(None); }
        fn integer(value: &Value) -> Option<std::borrow::Cow<'_, BigInt>> {
            match value {
                Value::Integer(value) => Some(std::borrow::Cow::Borrowed(value.integer())),
                Value::Fixed64(value) if value.frac_part() == 0 => Some(std::borrow::Cow::Owned(BigInt::from(value.int_part()))),
                _ => None,
            }
        }
        let (Some(left), Some(right)) = (integer(left), integer(right)) else { return Ok(None); };
        let negative = (left.sign() == num_bigint::Sign::Minus) != (right.sign() == num_bigint::Sign::Minus);
        let required = MagnitudeProduct::required_bytes(left.magnitude(), right.magnitude()).map_err(|error| self.integer_product_error(error))?;
        self.work_cost.borrow().preflight_exact_number_memory(required)?;
        let cursor = MagnitudeProduct::new(left.magnitude(), right.magnitude()).map_err(|error| self.integer_product_error(error))?;
        Ok(Some(IntegerProduct { negative, cursor }))
    }

    fn resume_integer_product(&self, product: &mut IntegerProduct, budget: Option<&WorkSliceBudget>) -> Result<Option<Value>, EvalError> {
        loop {
            let next = product.cursor.next_work_batch();
            let Some(amount) = self.meter_exact_product_batch(next, budget)? else { return Ok(None); };
            match product.cursor.advance(amount, u64::MAX).map_err(|error| self.integer_product_error(error))? {
                ExactProgress::Pending => continue,
                ExactProgress::Done(magnitude) => {
                    let sign = if product.negative { num_bigint::Sign::Minus } else { num_bigint::Sign::Plus };
                    let result = BigInt::from_biguint(sign, magnitude);
                    return Ok(Some(super::numeric_values::make_integer_value(&result)));
                }
            }
        }
    }

    fn meter_exact_product_batch(&self, next: u64, budget: Option<&WorkSliceBudget>) -> Result<Option<u64>, EvalError> {
        let mut meter = self.work_cost.borrow_mut();
        let remaining = budget.map_or(crate::work_cost::StandardResourceLimitsV1::CANDIDATE.slice_work_cost,
            |budget| budget.remaining_work(&meter));
        if next != 0 && remaining == 0 { return Ok(None); }
        let amount = next.min(remaining);
        meter.charge_exact_magnitude_visits(amount)?;
        Ok(Some(amount))
    }

    fn begin_rational_product(&self, expression: &Expr, operator: &str, left: &Value, right: &Value)
        -> Result<Option<ExactRationalProduct>, EvalError>
    {
        if let ("^", Value::ExactUnit(unit)) = (operator, left) {
            let exponent = super::value_to_i64_strict(right)?;
            let dimension = unit.dim().checked_whole_power(exponent)
                .ok_or_else(|| EvalError::from("단위 차원 지수 범위를 넘었습니다".to_owned()))?;
            // A dimensionless base has no axis bound. Large powers use the
            // ordinary scalar path instead of an unbounded chain of products.
            if exponent < 2 || (dimension.is_dimensionless() && exponent > 128) { return Ok(None); }
            let base = unit.magnitude();
            let bits = base.numer().bits().max(base.denom().bits()).saturating_sub(1);
            self.work_cost.borrow().preflight_exact_primitive_work(bits.saturating_mul(exponent as u64) / 8)?;
            let cursor = self.unit_power_product(base, base)?;
            let power = UnitPower {
                numerator: base.numer().to_signed_bytes_le(),
                denominator: base.denom().to_signed_bytes_le(),
                dimension: dimension.exponents(),
                remaining: u8::try_from(exponent - 1).map_err(|_| ddonirang_core::ArithmeticFaultKind::Overflow)?,
                completed_work: 0,
            };
            let intent = unit.saved_magnitude().display_intent()
                .combine(super::numeric_values::value_display_intent(right), false);
            return Ok(Some(ExactRationalProduct { intent, cursor, power: Some(power) }));
        }
        if !matches!(operator, "*" | "/") || !self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.expressions.get(&expression.id))
            .is_some_and(|kind| *kind == TypeRef::Named("나눔수".into())) { return Ok(None); }
        fn rational(value: &Value) -> Option<std::borrow::Cow<'_, BigRational>> {
            match value {
                Value::Rational(value) => Some(std::borrow::Cow::Borrowed(value.ratio())),
                Value::Integer(value) => Some(std::borrow::Cow::Borrowed(value.ratio())),
                Value::Fixed64(value) if value.frac_part() == 0 => Some(std::borrow::Cow::Owned(BigRational::from_integer(BigInt::from(value.int_part())))),
                _ => None,
            }
        }
        let (Some(a), Some(b)) = (rational(left), rational(right)) else { return Ok(None); };
        let division = operator == "/";
        // Keep the existing source-located zero-division diagnostic path.
        if division && b.numer().bits() == 0 { return Ok(None); }
        let intent = super::numeric_values::value_display_intent(left).combine(super::numeric_values::value_display_intent(right), division);
        let required = RationalProduct::required_bytes(&a,&b,division).map_err(|error|self.integer_product_error(error))?;
        self.work_cost.borrow().preflight_exact_number_memory(required)?;
        let cursor = RationalProduct::new(&a,&b,division).map_err(|error|self.integer_product_error(error))?;
        Ok(Some(ExactRationalProduct { intent, cursor, power: None }))
    }

    fn unit_power_product(&self, left: &BigRational, factor: &BigRational) -> Result<RationalProduct, EvalError> {
        let required = RationalProduct::required_bytes(left, factor, false)
            .map_err(|error| self.integer_product_error(error))?;
        let retained = factor.numer().bits().saturating_add(factor.denom().bits()) / 8 + 4;
        self.work_cost.borrow().preflight_exact_number_memory(required.saturating_add(retained))?;
        RationalProduct::new(left, factor, false).map_err(|error| self.integer_product_error(error))
    }

    fn resume_rational_product(&self, product: &mut ExactRationalProduct, budget: Option<&WorkSliceBudget>) -> Result<Option<Value>, EvalError> {
        loop {
            let next = product.cursor.next_work_batch();
            if let Some(power) = &product.power {
                let total = power.completed_work.saturating_add(product.cursor.work()).saturating_add(next);
                self.work_cost.borrow().preflight_exact_primitive_work(total)?;
            }
            let Some(amount) = self.meter_exact_product_batch(next,budget)? else { return Ok(None); };
            match product.cursor.advance(amount,u64::MAX).map_err(|error|self.integer_product_error(error))? {
                RationalProgress::Pending => continue,
                RationalProgress::Done(ratio) => {
                    if let Some(power) = &mut product.power {
                        power.remaining -= 1;
                        if power.remaining > 0 {
                            power.completed_work = power.completed_work.saturating_add(product.cursor.work());
                            let factor = power.factor().ok_or_else(|| EvalError::from("단위 거듭제곱의 진행 기록 오류".to_owned()))?;
                            product.cursor = self.unit_power_product(&ratio.into_ratio(), &factor)?;
                            continue;
                        }
                        let magnitude = ddonirang_core::saved_rational::NormalizedRationalValueV1::from_reduced_ratio(
                            ratio, product.intent,
                        );
                        if power.dimension.iter().all(|axis| *axis == 0) {
                            return Ok(Some(Value::Rational(magnitude)));
                        }
                        let unit = ddonirang_core::exact_unit::ExactUnitValue::from_saved(
                            magnitude, ddonirang_core::UnitDim::from_exponents(power.dimension),
                        ).map_err(super::numeric_analysis::exact_unit_error)?;
                        return Ok(Some(Value::ExactUnit(unit)));
                    }
                    return Ok(Some(Value::Rational(
                        ddonirang_core::saved_rational::NormalizedRationalValueV1::from_reduced_ratio(ratio,product.intent))));
                }
            }
        }
    }

    fn scale_tuple(&self, expr: &Expr, left: &Expr, right: &Expr, l: Value, r: Value) -> Result<Value, EvalError> {
        use crate::numeric_constraint_plan::NumericKind;
        let (items, scalar, vector_first) = match (&l, &r) {
            (Value::Tuple(_), Value::Tuple(_)) =>
                return Err("벡터끼리는 *로 곱할 수 없습니다. 내적은 이름으로 부르세요".to_string().into()),
            (Value::Tuple(items), scalar) => (items, scalar, true),
            (scalar, Value::Tuple(items)) => (items, scalar, false),
            _ => unreachable!("tuple operand"),
        };
        let Some(TypeRef::Tuple(kinds)) = self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.expressions.get(&expr.id)) else {
            return Err("벡터의 각 칸과 배율에 단위 없는 수의 씨가 필요합니다".to_string().into());
        };
        if !matches!(items.len(), 2 | 3) || items.len() != kinds.len()
            || kinds.iter().any(|kind| kind != &kinds[0]) {
            return Err("벡터는 같은 씨의 수 두 개 또는 세 개로 적으세요".to_string().into());
        }
        let kind = NumericKind::from_type(&kinds[0]).ok_or_else(|| EvalError::from("벡터의 씨를 알 수 없습니다".to_string()))?;
        self.work_cost.borrow_mut().charge_element_visits(items.len())?;
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            let (a, b) = if vector_first { (item, scalar) } else { (scalar, item) };
            let result = match kind {
                NumericKind::Integer => self.eval_barunsu_infix("*", a, b)?,
                NumericKind::Exact => self.eval_exact_numeric_infix("*", a, b)?,
                NumericKind::Binary64 => self.eval_binary64_infix(expr, left, a, "*", right, b)?,
                _ => self.eval_infix("*", a.clone(), b.clone())?,
            };
            values.push(result);
        }
        Ok(Value::Tuple(values))
    }

    pub(super) fn finish_infix_evaluation(
        &mut self,
        locals: &mut ValueBindings,
        expr: &Expr,
        left: &Expr,
        op: &str,
        right: &Expr,
        mut l: Value,
        mut r: Value,
    ) -> Result<Value, EvalError> {
        if op == "%" && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            use super::numeric_values::bigint_from_value;
            if let (Ok(a), Ok(b)) = (bigint_from_value(&l), bigint_from_value(&r)) {
                if a.sign() == num_bigint::Sign::Minus && b.sign() == num_bigint::Sign::Plus
                    && (&a % &b).bits() != 0 {
                    self.notice_math_advice("W_NEGATIVE_REMAINDER",
                        "음수를 나눈 나머지는 음수입니다. 시계처럼 0 이상으로 쓰려면 ((값 % 12) + 12) % 12처럼 적으세요.",
                        self.source_span_for_expr(expr));
                }
            }
        }
        if let Some(value) = super::numeric_analysis::degree_infix(
            &l, &r, op, expr.source_negated_operand().is_some(),
        )? { return Ok(value); }
        if op == "*" && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && (matches!(l, Value::Tuple(_)) || matches!(r, Value::Tuple(_)))
        {
            return self.scale_tuple(expr, left, right, l, r);
        }
        if op == "^" && matches!(&l, Value::Unit(_))
            && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 {
            return Err(crate::numeric_constraint_plan::unit_power_advice(
                &self.program.program.origin.source, left, right).into());
        }
        let comparison = matches!(op, "==" | "!=" | "<" | "<=" | ">" | ">=");
        if comparison && [&l,&r].iter().any(|value|matches!(value,Value::Lambda(lambda) if self.program.program.source_epoch==ddonirang_lang::SourceEpoch::V25 || lambda.named_target.is_some())) {
            return Err("봉인된 함수값은 일반 비교·정렬 대상이 아닙니다".to_string().into());
        }
        if l.contains_source_read_ref() || r.contains_source_read_ref() { return Err(super::source_snapshot_calls::reference_escape()); }
        if l.contains_transient_subject_view()||r.contains_transient_subject_view(){return Err("E_VC04_READ_SNAPSHOT_OPERATION_UNSUPPORTED: 읽기값 자체의 연산 대신 붙이를 조회하세요".to_string().into());}
        if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
            && op == "+"
            && super::numeric_analysis::is_offset_temperature(&l)
            && super::numeric_analysis::is_offset_temperature(&r)
        {
            return Err(super::numeric_analysis::offset_temperature_addition_error());
        }
        if op == "^" {
            if let Value::ExactNumber(number) = &l {
                if !number.dim().is_dimensionless() {
                    let exponent = super::value_to_i64_strict(&r)?;
                    number.dim().checked_whole_power(exponent)
                        .ok_or_else(|| EvalError::from("단위 차원 지수 범위를 넘었습니다".to_owned()))?;
                    if exponent == 0 {
                        if number.number().to_rational().is_ok_and(|ratio| ratio.numer().bits() == 0) {
                            return Err("0의 0제곱은 정의되지 않습니다".to_owned().into());
                        }
                        return self.eval_exact_numeric_infix("/", &l, &l);
                    }
                    return self.eval_exact_number_power(&l, exponent);
                }
            }
        }
        if matches!(&l, Value::ExactNumber(_)) || matches!(&r, Value::ExactNumber(_)) {
            return self.eval_exact_numeric_infix(op, &l, &r);
        }
        if matches!(&l, Value::Binary64(_)) || matches!(&r, Value::Binary64(_)) {
            return self.eval_binary64_infix(expr, left, &l, op, right, &r);
        }
        // Source unary minus preserves the unit; the parser's zero is structural.
        if expr.source_negated_operand().is_some() {
            if let Value::ExactUnit(unit) = &r {
                return ddonirang_core::exact_unit::ExactUnitValue::from_canonical_with_intent(
                    -unit.magnitude(), unit.dim(), unit.saved_magnitude().display_intent(),
                ).map(Value::ExactUnit).map_err(super::numeric_analysis::exact_unit_error);
            }
        }
        if expr.source_negated_operand().is_some() {
            if let Value::Unit(unit) = &mut r {
                let raw = unit.value.raw_i64().checked_neg()
                    .ok_or(ddonirang_core::units::UnitError::Overflow)?;
                unit.value = Fixed64::from_raw_i64(raw);
                return Ok(r);
            }
        }
        if comparison {
            self.align_formula_answers(&mut [(left, &mut l), (right, &mut r)])?;
            self.check_numeric_comparison_owners(locals, left, right, op, Some((&l, &r)))?;
        }
        if matches!(op, "+"|"-"|"*"|"/") && self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.expressions.get(&expr.id)).is_some_and(|kind| *kind == TypeRef::Named("나눔수".into())) {
            // RD083: only statically issued integer operands may be
            // widened here. An approximate Fixed64 is never reversed.
            for (operand, value) in [(left, &mut l), (right, &mut r)] {
                let integer = self.program.numeric_constraint_plan.as_ref().and_then(|plan| plan.expressions.get(&operand.id))
                    .is_some_and(|kind| *kind == TypeRef::Named("바른수".into()));
                if integer {
                    let integer = match value {
                        Value::Fixed64(fixed) if fixed.frac_part() == 0 => BigInt::from(fixed.int_part()),
                        Value::Integer(value) => value.integer().clone(),
                        _ => return Err("E_TYPE_MISMATCH: 바른수 연산 carrier가 맞지 않습니다".to_string().into()),
                    };
                    *value = super::numeric_values::make_rational_with_intent(&BigRational::from_integer(integer),
                        ddonirang_core::saved_rational::ExactDisplayIntent::Neutral);
                }
            }
        }
        if (matches!(&l, Value::ExactUnit(_)) || matches!(&r, Value::ExactUnit(_)))
            && matches!(op, "+" | "-" | "*" | "/" | "==" | "!=" | "<" | "<=" | ">" | ">=")
        {
            use ddonirang_core::exact_unit::ExactUnitValue;
            use super::numeric_analysis::exact_unit_error;
            let exact = |operand: &Expr, value: &Value| -> Result<ExactUnitValue, EvalError> {
                match value {
                    Value::ExactUnit(unit) => Ok(unit.clone()),
                    Value::Rational(value) => ExactUnitValue::from_saved(value.clone(), ddonirang_core::UnitDim::NONE)
                        .map_err(exact_unit_error),
                    Value::Integer(value) => ExactUnitValue::from_canonical_with_intent(value.ratio().clone(), ddonirang_core::UnitDim::NONE,
                        ddonirang_core::saved_rational::ExactDisplayIntent::Neutral)
                        .map_err(exact_unit_error),
                    Value::Fixed64(value) if value.frac_part() == 0 && self.program.numeric_constraint_plan.as_ref()
                        .and_then(|plan| plan.expressions.get(&operand.id))
                        .is_some_and(|kind| *kind == TypeRef::Named("바른수".into())) =>
                        ExactUnitValue::from_canonical_with_intent(
                            BigRational::from_integer(BigInt::from(value.int_part())), ddonirang_core::UnitDim::NONE,
                            ddonirang_core::saved_rational::ExactDisplayIntent::Neutral,
                        ).map_err(exact_unit_error),
                    _ => Err("정확한 단위량과 근삿값은 명시 변환 없이 함께 계산할 수 없습니다".to_string().into()),
                }
            };
            let divisor_span = right.span;
            let located = |error| match exact_unit_error(error) {
                EvalError::UnitMismatch { left, right, legacy_span: None } =>
                    EvalError::UnitMismatch { left, right, legacy_span: self.original_expression_span(expr.span) },
                other => other,
            };
            let left = exact(left, &l)?;
            let right = exact(right, &r)?;
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                &[left.magnitude().numer(), left.magnitude().denom(),
                  right.magnitude().numer(), right.magnitude().denom()], &[],
            )?;
            let result = match op {
                "+" => left.add(&right),
                "-" => left.sub(&right),
                "*" => left.mul(&right),
                "/" => left.div(&right),
                comparison => {
                    let order = left.compare(&right).map_err(located)?;
                    return Ok(Value::Bool(match comparison {
                        "==" => order.is_eq(), "!=" => order.is_ne(),
                        "<" => order.is_lt(), "<=" => order.is_le(),
                        ">" => order.is_gt(), ">=" => order.is_ge(),
                        _ => unreachable!("checked exact unit operator"),
                    }));
                }
            }.map_err(|error| {
                let error = located(error);
                if op == "/" && matches!(error, EvalError::DivisionByZero) {
                    if let Some((original_span, authored_path)) = self.original_divisor_location(divisor_span) {
                        return EvalError::LocatedDivisionByZero { original_span, authored_path };
                    }
                }
                error
            })?;
            self.work_cost.borrow_mut().charge_bigint_rational_primitive(
                &[], &[result.magnitude().numer(), result.magnitude().denom()],
            )?;
            return Ok(if result.dim().is_dimensionless() {
                super::numeric_values::make_rational_with_intent(result.magnitude(), result.saved_magnitude().display_intent())
            } else {
                Value::ExactUnit(result)
            });
        }
        if op == "^" {
            if let Value::ExactUnit(unit) = &l {
                let exponent = super::value_to_i64_strict(&r)?;
                if exponent == 1 && !unit.dim().is_dimensionless() { return Ok(l); }
                if exponent == 0 || unit.dim().is_dimensionless() {
                    let power = self.eval_exact_rational_power(unit.magnitude().clone(), exponent)?;
                    let intent = unit.saved_magnitude().display_intent()
                        .combine(super::numeric_values::value_display_intent(&r), false);
                    return Ok(super::numeric_values::make_rational_with_intent(&power, intent));
                }
                return Err("단위량 거듭제곱의 진행 기록이 없습니다".to_owned().into());
            }
            let base = exact_numeric_from_value(&l)?.ok_or_else(||
                EvalError::from("거듭제곱은 단위 없는 정확한 수가 필요합니다".to_string()))?;
            let Value::Fixed64(_) = r else {
                return Err("거듭제곱은 바른수 지수가 필요합니다".to_string().into());
            };
            let exponent = super::value_to_i64_strict(&r)?;
            let power = self.eval_exact_rational_power(base.value, exponent)?;
            return Ok(super::numeric_values::make_rational_with_intent(&power,
                super::numeric_values::value_display_intent(&l).combine(super::numeric_values::value_display_intent(&r), false)));
        }
        // Small, statically issued integers keep the existing fast carrier.
        // Crossing its representable range is an exact representation change,
        // not an overflow of the mathematical integer type.
        let integer_result = self.program.numeric_constraint_plan.as_ref()
            .and_then(|plan| plan.expressions.get(&expr.id))
            .is_some_and(|kind| *kind == TypeRef::Named("바른수".into()));
        if integer_result && matches!(op, "+" | "-" | "*" | "%") {
            let large = matches!(&l, Value::Integer(_)) || matches!(&r, Value::Integer(_));
            let small_overflow = match (&l, &r) {
                (Value::Fixed64(a), Value::Fixed64(b)) if a.frac_part() == 0 && b.frac_part() == 0 => {
                    let (a, b) = (a.int_part(), b.int_part());
                    match op { "+" => i32::try_from(a + b).is_err(), "-" => i32::try_from(a - b).is_err(),
                        "*" => i32::try_from(a * b).is_err(), "%" => a == i32::MIN as i64 && b == -1,
                        _ => false }
                }
                _ => false,
            };
            if large || small_overflow {
                return self.eval_barunsu_infix(op, &l, &r);
            }
        }
        // A division planned as 바른수 must be whole. Its Fixed64 quotient would
        // otherwise pass on as an approximate value that no source asked for.
        if integer_result && op == "/" {
            if let (Value::Fixed64(a), Value::Fixed64(b)) = (&l, &r) {
                if a.raw_i64().checked_rem(b.raw_i64()).is_some_and(|rest| rest != 0) {
                    return Err("E_TYPE_MISMATCH: 바른수가 필요한 나눗셈의 몫이 정수가 아닙니다. 정확한 몫에는 나눔수를, 근삿값에는 (값 셈수로)를 쓰세요".to_string().into());
                }
            }
        }
        let negated_rational = expr.source_negated_operand().is_some()
            && numeric_pack_kind(&r) == Some(NUMERIC_KIND_RATIONAL);
        let text_operand = if matches!(op, "<" | "<=" | ">" | ">=") {
            if matches!(&l, Value::String(_)) { Some(left) }
            else if matches!(&r, Value::String(_)) { Some(right) }
            else { None }
        } else { None };
        // The source can rule out an approximate operand. For an unresolved
        // answer the numeric representation is available only after evaluation.
        let selected_integer = |operand: &Expr, value: &Value, other: &Value| {
            if !matches!(op, "<" | "<=" | ">" | ">=" | "==" | "!=")
                || numeric_pack_kind(other) != Some(NUMERIC_KIND_RATIONAL)
                || self.program.program.source_epoch != ddonirang_lang::SourceEpoch::V25
            {
                return None;
            }
            let plan = self.program.numeric_constraint_plan.as_ref()?;
            if matches!(plan.expressions.get(&operand.id), Some(TypeRef::Named(name))
                if matches!(ddonirang_lang::stdlib::canonicalize_type_alias(name), "셈수" | "8셈수"))
            {
                return None;
            }
            let Value::Fixed64(number) = value else { return None };
            if number.frac_part() != 0 { return None; }
            let exact = BigRational::from_integer(BigInt::from(number.int_part()));
            Some(super::make_rational_pack_from_big_rational(&exact))
        };
        let left_exact = selected_integer(left, &l, &r);
        let right_exact = selected_integer(right, &r, &l);
        let result = self.eval_infix(op, left_exact.unwrap_or(l), right_exact.unwrap_or(r)).map_err(|error| {
            if let Some(operand) = text_operand {
                if matches!(&error, EvalError::Message(message) if message == "수치가 필요합니다") {
                    let message = "글은 크기 비교에 쓸 수 없습니다. 비교할 양쪽에 수를 쓰세요.";
                    if let (Some(span), Some(display)) = (
                        self.original_expression_span(operand.span), self.source_span_for_expr(operand),
                    ) {
                        return EvalError::SourceLocated {
                            error: Box::new(EvalError::Message(message.to_owned())), span,
                            line: display.start_line, column: display.start_col.unwrap_or(1),
                        };
                    }
                    return EvalError::Message(message.to_owned());
                }
            }
            if let EvalError::UnitMismatch { left, right, legacy_span: None } = error {
                if self.program.legacy_unit_diagnostic
                    || self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                {
                    let legacy_span = self.original_expression_span(expr.span);
                    return EvalError::UnitMismatch { left, right, legacy_span };
                }
            }
            if op == "/" && matches!(error, EvalError::DivisionByZero
                    | EvalError::ArithmeticFault(ddonirang_core::ArithmeticFaultKind::DivByZero))
            {
                if self.program.logic_source_scopes.is_some()
                    || self.program.public_callable_authored_owner().is_some()
                {
                    if let Some(location) = self.source_span_for_expr(expr) {
                        return EvalError::SourceLocated {
                            error: Box::new(error), span: (expr.span.start, expr.span.end),
                            line: location.start_line, column: location.start_col.unwrap_or(1),
                        };
                    }
                } else if let Some((original_span, authored_path)) = self.original_divisor_location(right.span) {
                    return EvalError::LocatedDivisionByZero { original_span, authored_path };
                }
            }
            error
        })?;
        if negated_rational {
            // The old generic 0-rhs path can choose an integer carrier
            // for n/1. Negating an issued rational must not erase its
            // owner. No approximate value is admitted as exact here.
            let exact = exact_numeric_from_value(&result)?
                .ok_or_else(|| EvalError::from("E_NUMERIC_NEGATION_OWNER: 나눔수 부호 결과를 보존하지 못했습니다".to_string()))?;
            return Ok(super::numeric_values::make_rational_with_intent(&exact.value,
                super::numeric_values::value_display_intent(&result)));
        }
        Ok(result)
    }

    #[inline(never)]
    fn eval_other_expression(
        &mut self,
        locals: &mut ValueBindings,
        expr: &Expr,
    ) -> Result<Value, EvalError> {
        match &expr.kind {
            ExprKind::MathematicalSet(_) => Err("E_MATH_SET_MATERIALIZATION: 수학 집합을 실행값으로 쓰려면 명시 유한 전개가 필요합니다".to_owned().into()),
            ExprKind::Tensor(provider) => in_expression_frame(|| {
                use ddonirang_lang::ast::TensorProviderExpr;
                match provider {
                    TensorProviderExpr::FromCollection { input, element_type, shape } => {
                        crate::basic_tensor_element_type_identity::issue(element_type)
                            .map_err(|error| EvalError::from(format!("E_TENSOR_TYPE: 원소씨 검증 실패: {error:?}")))?;
                        let count = if shape.contains(&0) { Some(0) } else {
                            shape.iter().try_fold(1u64, |count, axis| count.checked_mul(*axis))
                        }.ok_or_else(|| EvalError::from("E_TENSOR_SHAPE: 원소 수 overflow".to_string()))?;
                        let count = usize::try_from(count).map_err(|_| EvalError::from("E_TENSOR_SHAPE: 원소 수 범위 초과".to_string()))?;
                        self.work_cost.borrow_mut().charge_element_visits(count)?;
                        let input = self.eval_expr(locals, input)?;
                        crate::unit_wire::tensor_from_collection(element_type, shape, &input)
                            .map(Value::Tensor).map_err(|failure| EvalError::TensorConversion {
                                failure,
                                original_span: self.original_expression_span(expr.span),
                            })
                    }
                    TensorProviderExpr::ToCollection { input } => {
                        let evaluated = self.eval_expr(locals, input)?;
                        let Value::Tensor(value) = &evaluated else {
                            return Err("E_TENSOR_TYPE: 차림으로 입력은 Tensor여야 합니다".to_string().into());
                        };
                        crate::unit_wire::verify_runtime_tensor(&value).map_err(EvalError::from)?;
                        crate::unit_wire::preflight_tensor_collection(value.shape()).map_err(EvalError::from)?;
                        fn rebuild(shape: &[u64], values: &mut std::slice::Iter<'_, Fixed64>, meter: &mut WorkCostMeter) -> Result<Value, EvalError> {
                            match shape.split_first() {
                                None => values.next().copied().map(Value::Fixed64)
                                    .ok_or_else(|| EvalError::from("E_TENSOR_SHAPE: 원소 누락".to_string())),
                                Some((axis, rest)) => {
                                    let count = usize::try_from(*axis).map_err(|_| EvalError::from("E_TENSOR_SHAPE: 축 범위 초과".to_string()))?;
                                    meter.charge_element_visits(count)?;
                                    let mut out = Vec::new();
                                    out.try_reserve_exact(count).map_err(|_| EvalError::from("E_TENSOR_SHAPE: 차림 용량 초과".to_string()))?;
                                    for _ in 0..count { out.push(rebuild(rest, values, meter)?); }
                                    Ok(Value::List(out))
                                }
                            }
                        }
                        rebuild(value.shape(), &mut value.elements().iter(), &mut self.work_cost.borrow_mut())
                    }
                }
            }),
            ExprKind::Literal(Literal::Resource(path)) => in_expression_frame(|| {
                let handle = self.resolve_asset_handle(path)?;
                Ok(Value::ResourceHandle(handle))
            }),
            ExprKind::Literal(lit) => in_expression_frame(|| {
                let _registry_key = literal_registry_key(lit);
                if let Some(occurrence)=self.program.program.origin.atom_value_occurrences.get(&expr.id)
                    .filter(|_|self.program.program.source_epoch==ddonirang_lang::ast::SourceEpoch::V25){
                    if let ddonirang_lang::ast::AtomValueRole::StandardBogaeSide{selector}=&occurrence.role{
                        let side=ddonirang_lang::runtime::SidePlacement::from_authored(selector)
                            .ok_or_else(||EvalError::from("E_ATOM_POLICY_OWNER_REQUIRED: 곁 위치 policy 결속이 다릅니다".to_owned()))?;
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(side.authored_name())?;
                        return Ok(Value::String(side.authored_name().into()));
                    }
                    if matches!(occurrence.role,ddonirang_lang::ast::AtomValueRole::StandardSpaceProjectionR1) {
                        if occurrence.label!="원근" {return Err(EvalError::from("E_ATOM_POLICY_OWNER_REQUIRED: 원근 policy 결속이 다릅니다".to_owned()));}
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes("원근")?;
                        return Ok(Value::String("원근".into()));
                    }
                    if matches!(occurrence.role,ddonirang_lang::ast::AtomValueRole::StandardRoundingModeR1) {
                        if occurrence.label!="가까운짝수" {return Err(EvalError::from("E_ATOM_POLICY_OWNER_REQUIRED: 반올림 방식 결속이 다릅니다".to_owned()));}
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes("가까운짝수")?;
                        return Ok(Value::String("가까운짝수".into()));
                    }
                    let atom=self.program.registered_atom_literals.get(&expr.id)
                        .ok_or_else(||EvalError::from("E_VC04_ATOM_SOURCE_CONTEXT_REQUIRED: 원자 값의 기록된 원문 등록이 필요합니다".to_owned()))?;
                    self.work_cost.borrow_mut().charge_canonical_utf8_bytes(&occurrence.label)?;
                    return Ok(Value::RegisteredAtom(Box::new(atom.clone())));
                }
                if let Some(plan) = &self.program.numeric_constraint_plan {
                    if expr.numeric_literal_source.is_some() {
                        let kind = plan.literals.get(&expr.id).copied().ok_or_else(||EvalError::from(
                            "E_TYPE_MISMATCH: 원문 수 리터럴의 정적 발급 계획이 없습니다".to_string()))?;
                        return self.issue_planned_numeric_literal(expr, kind);
                    }
                }
                match lit {
                    Literal::Bytes(bytes) => {
                        self.work_cost.borrow_mut().charge_element_visits(bytes.len())?;
                    }
                    Literal::String(text) | Literal::Atom(text) | Literal::Resource(text) => {
                        self.work_cost
                            .borrow_mut()
                            .charge_canonical_utf8_bytes(text)?;
                    }
                    Literal::Regex(regex) => {
                        let mut meter = self.work_cost.borrow_mut();
                        meter.charge_canonical_utf8_bytes(&regex.pattern)?;
                        meter.charge_canonical_utf8_bytes(&regex.flags)?;
                    }
                    Literal::ExactDecimal { spelling, .. } | Literal::ExactInteger { spelling, .. } | Literal::Binary64 { spelling, .. } => {
                        self.work_cost.borrow_mut().charge_canonical_utf8_bytes(spelling)?;
                    }
                    Literal::Int(_) | Literal::Fixed64(_) | Literal::Bool(_) | Literal::None => {}
                }
                Ok(literal_to_value(lit))
            }),
            ExprKind::Var(name) => in_expression_frame(|| {
                if name=="프레임수" && self.program.host_numeric_supply.is_some()
                    && !locals.contains_key(name) && !self.resources.contains_key(name) && !self.committed_resource_exists(name) {
                    let expected=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.expressions.get(&expr.id));
                    if expected!=Some(&TypeRef::Named("바른수".into()))
                        || !matches!(self.defaults.get(name),Some(Value::Fixed64(value)) if *value==Fixed64::ZERO) {
                        return Err("E_TYPE_MISMATCH: 프레임수 host 원천은 바른수 초기 0이며 source 씨/초기화와 충돌합니다".to_string().into());
                    }
                }
                // A callee's own binding is not the result place of a waiting caller.
                let own_binding = self.current_seed_name.as_deref() != Some(name.as_str())
                    && locals.contains_key(name);
                if !own_binding && self
                    .result_place_frames
                    .iter()
                    .any(|frame| frame.canonical_name == *name)
                {
                    Err(format!(
                        "E_RESULTPLACE_READ_FORBIDDEN: '{}' 결과 자리는 쓰기 전용입니다",
                        name
                    )
                    .into())
                } else if let Some(value) = locals.get(name) {
                    self.copy_value(value)
                } else if name == "참" {
                    Ok(Value::Bool(true))
                } else if name == "거짓" {
                    Ok(Value::Bool(false))
                } else if name == "없음" {
                    Ok(Value::None)
                } else if self.logical_input.is_some() && (name == "입력키" || name.starts_with("샘.키보드.")) {
                    Err("E_LOGICAL_INPUT_PHYSICAL_UNSUPPORTED: 논리 입력 원문은 물리 입력 자원을 읽지 않습니다".to_string().into())
                } else if let Some(value @ Value::String(_)) = self.resources.get(name).filter(|_| name != "입력키") {
                    // get_resource의 첫 갈래와 같은 값이다. 글은 메모리를 먼저 잡고 복사한다.
                    self.copy_value(value)
                } else if let Some(value) = self.get_resource(name) {
                    Ok(value)
                } else {
                    // 정본 v25.171.0 4절: 옛 되풀이 말은 실행하지 않고 새 이름만 알려 준다.
                    let renamed=match name.as_str() {
                        "그침" => " (되풀이를 끝내는 말 `그침`은 `멈추기`로 바뀌었습니다)",
                        "건너뜀" => " (되풀이의 이번 차례를 넘기는 말 `건너뜀`은 `건너뛰기`로 바뀌었습니다)",
                        _ => "",
                    };
                    if self.declared_without_initial_value(name) {
                        return Err(format!("`{name}`에 아직 값을 담지 않았습니다. 먼저 값을 담으세요.").into());
                    }
                    Err(format!("정의되지 않은 변수: {name}{renamed}").into())
                }
            }),
            ExprKind::FieldAccess {
                target,
                field,
                field_span,
            } => in_expression_frame(|| {
                if let Some(value)=self.compatibility_keyboard_value(locals,expr)?{return Ok(value);}
                let base = self.eval_expr(locals, target)?;
                match &base {
                    Value::NominalValueV1(value)=>{
                        let catalog=self.program.registered_nominal_catalog.as_ref().ok_or_else(||EvalError::from("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 이름씨 붙이의 등록 정보가 없습니다".to_string()))?;
                        let schema=catalog.schema(value.name_type_identity()).filter(|s|s.category==2)
                            .ok_or_else(||EvalError::from("E_SCHEMA_REGISTERED_CONTEXT_REQUIRED: 다른 원문의 이름씨입니다".to_string()))?;
                        let slot=schema.slots.iter().find(|s|s.label==*field).ok_or_else(||EvalError::FieldAccess{code:"E_FIELD_MISSING",message:format!("이름씨에 `{field}` 붙이가 없습니다"),span:(field_span.start,field_span.end)})?;
                        let stage=self.subject_stage.as_ref().map(|s|s.borrow());
                        let refs=stage.as_ref().map(|s|s.reference_context()).transpose().map_err(EvalError::from)?;
                        let values=crate::unit_wire::read_registered_nominal_slots(value,catalog,refs.as_ref(),&self.program.registered_atom_contracts)
                            .map_err(|cause|EvalError::from(format!("E_SCHEMA_VALUE_BINDING: 이름씨 붙이 결속이 다릅니다 ({cause:?})")))?;
                        Ok(value_from_resource_value(values.get(&slot.identity).ok_or_else(||EvalError::from("E_FIELD_MISSING: 붙이 값이 없습니다".to_string()))?))
                    }
                    Value::FrozenSubjectViewV1(view)=>{
                        let schema=self.program.nominal_constructors.values().find(|schema|schema.category==1&&&schema.name_type==view.name_type_identity())
                            .ok_or_else(||EvalError::from("E_VC04_READ_CATALOG: 읽기값의 원 등록 씨가 없습니다".to_string()))?;
                        let slot=schema.slots.iter().find(|slot|slot.label==*field)
                            .ok_or_else(||EvalError::from("E_FIELD_MISSING: 읽기값의 붙이가 없습니다".to_string()))?;
                        let value=view.slot(&slot.identity).ok_or_else(||EvalError::from("E_VC04_READ_SLOT: 고정 붙이 값이 없습니다".to_string()))?;
                        Ok(value_from_resource_value(value))
                    }
                    Value::Pack(pack) | Value::Record { fields: pack, .. } => {
                        let Some(value) = pack.get(field) else {
                            // This hint accompanies an already missing field; it supplies no value.
                            let message = if field == "원시값" && pack.len() == 4
                                && matches!(pack.get("값"), Some(Value::Binary64(_)))
                                && ["문제", "평가수", "작업수"].iter().all(|key| pack.contains_key(*key))
                            {
                                "적분.심프슨의 새 판에는 원시값이 없습니다. 옛 원시값은 옛 실행기와 가지 판에서 확인해 주세요.".to_owned()
                            } else if let Some(name) = field.strip_suffix('에').filter(|name| pack.contains_key(*name)) {
                                // `장터[0].떡에 대해` reads the particle as part of the field name.
                                format!("묶음에 `{field}` 필드가 없습니다. `{name}` 필드를 쓰려면 `(묶음.{name})에`처럼 괄호로 싸세요")
                            } else {
                                let line = self.source_span_from_span(&field_span)
                                    .map(|place| format!("{}줄: ", place.start_line)).unwrap_or_default();
                                format!("{line}묶음에 `{field}` 필드가 없습니다. A.B의 B 이름을 확인하세요.")
                            };
                            return Err(EvalError::FieldAccess {
                                code: "E_FIELD_MISSING",
                                message,
                                span: (field_span.start, field_span.end),
                            });
                        };
                        if matches!(value, Value::None) {
                            return Err(EvalError::FieldAccess {
                                code: "E_FIELD_VALUE_NONE",
                                message: format!("`{field}` 필드에 값이 없습니다"),
                                span: (field_span.start, field_span.end),
                            });
                        }
                        let parent = self.evaluated_storage_producer(locals, target);
                        self.completed_storage_producer = self.read_storage_producer(expr.id, StorageRead::Field(field.clone()), parent)
                            .map(|producer| (expr.id, producer));
                        Ok(value.clone())
                    }
                    Value::Map(entries) => {
                        let key = Value::String(field.clone());
                        let value = map_get(&entries, &key);
                        if matches!(value, Value::None) {
                            let original_span = self.original_expression_span(*field_span);
                            return Err(EvalError::MapDotKeyMissing { field: field.clone(), original_span });
                        }
                        let parent = self.evaluated_storage_producer(locals, target);
                        self.completed_storage_producer = self.read_storage_producer(expr.id, StorageRead::Field(field.clone()), parent)
                            .map(|producer| (expr.id, producer));
                        Ok(value)
                    }
                    _ => Err(EvalError::FieldAccess {
                        code: "E_FIELD_TARGET_TYPE",
                        message: format!("`{field}` 앞의 값은 이름형 값꾸러미가 아닙니다"),
                        span: (field_span.start, field_span.end),
                    }),
                }
            }),
            ExprKind::Call { .. } | ExprKind::Infix { .. } | ExprKind::SumBranchValue { .. } | ExprKind::Choice { .. }
            | ExprKind::CollectionConstructor { .. } | ExprKind::TupleConstructor { .. }
            | ExprKind::Pack { .. } | ExprKind::MultiAxisSelection(_)
            | ExprKind::TemplateRender { .. } | ExprKind::FormulaEval { .. }
            | ExprKind::ProductConstruction { .. } | ExprKind::Pipe { .. }
            | ExprKind::Eval { .. } => {
                unreachable!("suspended expressions use the charged expression dispatcher")
            }
            ExprKind::SelectionPlace { .. } => in_expression_frame(|| Err("E_SELECTION_PLACE_VALUE_CONTEXT: 선택 위치는 `<-` 대입 대상에서만 사용할 수 있습니다".to_string().into())),
            ExprKind::SeedLiteral { param, body } => in_expression_frame(|| {
                let captured=if self.program.program.source_epoch==ddonirang_lang::SourceEpoch::V25 {
                // Every v25 function with calls requires the typed compile-time
                // graph before a value can escape, including untyped paths.
                let inventory_bound=param.split(',').map(str::trim).filter(|n|!n.is_empty()).map(str::to_owned).collect();
                let (_,calls)=crate::source_analysis::function_expression_inventory(body,&inventory_bound).map_err(EvalError::from)?;
                if !calls.is_empty() && self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.function_graphs.get(body.id)).is_none(){
                    return Err("E_FUNCTION_CALL_SOURCE: 기대 함수씨와 실제 원문 호출 그래프가 필요합니다".to_string().into());
                }
                let bound=param.split(',').map(str::trim).filter(|n|!n.is_empty()).map(str::to_owned).collect();
                let mut names=std::collections::HashSet::new();anonymous_free_names(body,&bound,&mut names,locals)?;
                if let Some(plan)=self.program.numeric_constraint_plan.as_ref() {
                    names.extend(crate::source_analysis::applied_free_names(body,&bound,|site,_|plan.value_applications.contains_key(&site)).map_err(EvalError::from)?);
                }
                let captured:HashMap<_,_>=names.into_iter().map(|name|locals.get(&name).cloned().map(|value|(name,value)).ok_or_else(||EvalError::from("E_FUNCTION_CAPTURE_SOURCE_REQUIRED: 자유변수의 생성 시점 값이 없습니다".to_string()))).collect::<Result<_,_>>()?;
                captured
                } else {
                    self.capture_legacy_literal_values(param, body, locals)?
                };
                if captured.values().any(Value::contains_source_read_ref) { return Err(super::source_snapshot_calls::reference_escape()); }
                if captured.values().any(Value::contains_transient_subject_view){return Err("E_VC04_READ_SNAPSHOT_ESCAPE: 임자 읽기값을 함수 캡처에 보존할 수 없습니다".to_string().into());}
                if self.program.program.source_epoch==ddonirang_lang::SourceEpoch::V25 && !captured.values().all(anonymous_capture_data_allowed){return Err("E_FUNCTION_CAPTURE_AUTHORITY_REQUIRED: 자원·권한·실행 문맥을 암묵적으로 갈무리할 수 없습니다".to_string().into());}
                self.work_cost.borrow_mut().note_created_identity()?;
                let graph=self.program.numeric_constraint_plan.as_ref().and_then(|plan|plan.function_graphs.get(body.id));
                let captured_sources=graph.as_ref().map(|graph|self.freeze_function_sources(graph)).transpose()?.unwrap_or_default();
                let captured_storage = self.freeze_local_storage(body.id, &captured);
                Ok(Value::Lambda(LambdaValue { captured_sources,captured_storage,anonymous_target:None,
                    named_target: None,
                    id: next_lambda_id(),
                    param: param.clone(),
                    body: (*body.clone()),
                    captured,
                }))
            }),
            ExprKind::Suffix { value, at } => in_expression_frame(|| {
                let base = self.eval_expr(locals, value)?;
                match at {
                    AtSuffix::Asset(path) => {
                        let handle = self.resolve_asset_handle(path)?;
                        Ok(Value::ResourceHandle(handle))
                    }
                    AtSuffix::Unit(symbol) if symbol == "도" => super::numeric_analysis::degree_value(&base),
                    AtSuffix::Unit(symbol) => match base {
                        Value::ExactUnit(_) | Value::Unit(_) if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 =>
                            Err(EvalError::from("E_UNIT_ALREADY_ATTACHED: 이미 단위가 있는 값에는 단위를 다시 붙일 수 없습니다".to_owned())),
                        Value::ExactNumber(ref number) if !number.dim().is_dimensionless()
                            && self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25 =>
                            Err(EvalError::from("E_UNIT_ALREADY_ATTACHED: 이미 단위가 있는 값에는 단위를 다시 붙일 수 없습니다".to_owned())),
                        Value::ExactNumber(ref number) => self.apply_exact_number_suffix(number, symbol),
                        Value::Fixed64(number) if self.program.program.source_epoch == ddonirang_lang::SourceEpoch::V25
                            && self.program.numeric_constraint_plan.as_ref()
                                .is_some_and(|plan| plan.integer_unit_operand(value.id)) =>
                            super::numeric_analysis::apply_integer_unit_suffix(number, symbol),
                        _ => apply_suffix_value(base, at),
                    },
                }
            }),
            ExprKind::FunctionBlock { .. } => unreachable!("function blocks run in the expression driver"),
            ExprKind::Thunk(_) => in_expression_frame(|| Err("Thunk는 즉시 평가 표지가 필요합니다".to_string().into())),
            ExprKind::FlowValue => in_expression_frame(|| {
                if let Some(Some(value)) = self.flow_stack.last() {
                    Ok(value.clone())
                } else {
                    Ok(Value::None)
                }
            }),
            ExprKind::Assertion(assertion) => in_expression_frame(|| Ok(Value::Assertion(assertion.clone()))),
            ExprKind::StateMachineSpec(spec) => {
                let bindings = self.program.numeric_constraint_plan.as_ref()
                    .and_then(|plan| plan.state_machine_bindings.get(&expr.id));
                if !bindings.is_some_and(|rows| rows.len() == spec.transitions().len()
                    && rows.iter().zip(spec.transitions()).all(|(row, source)| row.matches(&self.program.program, source)))
                {
                    return Err("E_STATE_SPEC_BINDING_REQUIRED: 상태머신 원문 선언과 결속이 일치해야 합니다".to_owned().into());
                }
                Err("E_STATE_SPEC_INSTANCE_REQUIRED: 구조형 상태머신 명세를 실행하려면 사건과 실행건 결속이 필요합니다".to_owned().into())
            },
            ExprKind::StateMachine(machine) => in_expression_frame(|| Ok(Value::StateMachine(machine.clone()))),
            ExprKind::Formula(formula) => in_expression_frame(|| Ok(Value::Formula(formula.clone()))),
            ExprKind::Template(template) => in_expression_frame(|| {
                self.work_cost
                    .borrow_mut()
                    .charge_canonical_utf8_bytes(&template.raw)?;
                Ok(Value::Template(template.clone()))
            }),
            ExprKind::Nuance { expr, .. } => in_expression_frame(|| self.eval_expr(locals, expr)),
        }
    }

}

#[cfg(test)]
mod checked_table_consumer_tests {
    use super::*;
    use crate::ddn_runtime::{DdnProgram,InputState};
    use ddonirang_lang::Stmt;
    use ddonirang_core::platform::NuriWorld;
    fn descriptor()->ddonirang_lang::stdlib::CheckedResultTableDescriptor {
        use ddonirang_lang::stdlib::*;
        let (raw,digest)=result_table_registration_material(1).unwrap();
        let value:serde_json::Value=serde_json::from_str(raw).unwrap();
        let id=|key:&str| {let s=value[key].as_str().unwrap();
            std::array::from_fn(|i|u8::from_str_radix(&s[2*i..2*i+2],16).unwrap())};
        lookup_result_table_registration(&id("owner"),&id("definition"),1,digest,&[]).unwrap()
    }
    // Exercise the product's checked dispatch without fabricating observation values.
    fn execute(arguments:&str)->Result<Value,String> {
        let source=format!("(거리: 2@m, 완료: 참) 내보임. 보기 := {arguments} 표준보기.결과표.");
        let program=DdnProgram::from_v25_source(&source,"checked-table.ddn")?;
        let call=program.program.root_stmts.iter().find_map(|s|match s {
            Stmt::Definition{name,value,..} if name=="보기"=>Some(value.clone()),_=>None,
        }).unwrap();
        assert!(crate::numeric_constraint_plan::resolve_registered_result_table_call(
            crate::numeric_constraint_plan::ObservationSource::Runtime(&program), &call, &descriptor(), false,
        )?.is_some());
        let world=NuriWorld::default();let defaults=HashMap::new();
        let mut context=EvalContext::new(&program,&world,&defaults,None,InputState::new(0,0),0,0,None);
        // The public observation statement has not executed. Reading its
        // fields as ordinary values cannot stand in for source references.
        assert!(context.public_observations.is_empty());
        let result=context.eval_expr(&mut ValueBindings::default(), &call)
            .map_err(|error|error.to_string());
        assert!(context.public_observations.is_empty());
        result
    }
    #[test]
    fn checked_table_consumer_evaluates_only_time_and_preserves_selection() {
        use ddonirang_lang::runtime::{ViewValue,BogaeTimePolicy};
        let Value::View(ref view)=execute("(열들=차림[관찰.완료, 관찰.거리], 시간=((0) 표준시간.고정마디))").unwrap() else {panic!("view")};
        assert_eq!(view.time_policy(),BogaeTimePolicy::Fixed(0));
        assert_eq!(view.table_selection().unwrap().columns().iter().map(|c|c.name.as_str()).collect::<Vec<_>>(),vec!["완료","거리"]);
        assert_eq!(execute("()").unwrap(),Value::View(ViewValue::ResultTable));
    }
    #[test]
    fn checked_table_consumer_rejects_non_time_value() {
        assert!(execute("(열들=차림[관찰.거리], 시간=3)").unwrap_err().contains("E_BOGAE_TIME_POLICY_INVALID"));
    }
}

#[cfg(test)]
mod expression_run_tests {
    use super::*;
    use crate::ddn_runtime::{DdnProgram, InputState};
    use ddonirang_core::platform::NuriWorld;
    use std::collections::HashMap;

    #[test]
    fn anonymous_block_slice_keeps_locals_through_tail_and_restores_them_after_error() {
        for tail in ["지역 + 2", "지역 % 0"] {
            let source = format!("실행:움직씨 := {{ 계산기:(바른수 --> 바른수) := 값 |-> {{ 지역 := 값 + 1. {tail} }}. }}.");
            let program = DdnProgram::from_v25_source(&source, "anonymous-block-slice.ddn").unwrap();
            let seed = program.functions.get("실행").unwrap();
            let [ddonirang_lang::Stmt::Definition { value: expr, .. }] = seed.body.as_ref().unwrap().stmts.as_slice() else {
                panic!("one function declaration");
            };
            let ExprKind::SeedLiteral { body, .. } = &expr.kind else { panic!("anonymous function") };
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let new_context = || {
                let mut ctx = EvalContext::new(
                    &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
                );
                ctx.current_seed_name = Some("실행".to_owned());
                *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 1,
                    ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                ctx
            };
            let new_locals = || ValueBindings::from(HashMap::from([
                ("값".to_owned(), Value::Fixed64(Fixed64::from_i64(4))),
            ]));
            let mut whole = new_context();
            let mut whole_locals = new_locals();
            let expected = whole.eval_expr(&mut whole_locals, body).map_err(|error| error.to_string());
            if tail.ends_with('2') {
                assert_eq!(expected, Ok(Value::Fixed64(Fixed64::from_i64(7))));
            } else {
                assert!(expected.is_err());
            }
            let mut sliced = new_context();
            let mut locals = new_locals();
            let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
            let mut run = ExpressionRun::new(body);
            let mut tail_paused = false;
            let mut finished = None;
            for _ in 0..80 {
                match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Advanced => {}
                    ExpressionRunProgress::Paused => {
                        if let Some(ExpressionActivation { body: ActiveBody::Anonymous(frame), .. }) = run.stack.last() {
                            if frame.tail.is_none() {
                                assert_eq!(frame.locals.get("지역"), Some(&Value::Fixed64(Fixed64::from_i64(5))));
                                tail_paused = true;
                            }
                        }
                        budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
                    }
                    ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                    ExpressionRunProgress::Complete(result) => {
                        finished = Some(result.map_err(|error| error.to_string()));
                        break;
                    }
                }
            }
            assert_eq!(finished, Some(expected));
            assert!(tail_paused && run.stack.is_empty());
            assert_eq!(locals.get("지역"), None);
            assert_eq!(locals.get("값"), whole_locals.get("값"));
            assert_eq!(sliced.current_seed_name.as_deref(), Some("실행"));
            assert_eq!(sliced.work_cost.borrow().receipt(), whole.work_cost.borrow().receipt());
        }
    }

    #[test]
    fn anonymous_body_seals_and_reopens_through_its_tail() {
        for tail in ["지역 + 2", "지역 % 0"] {
            let source = format!("실행:움직씨 := {{ 계산기:(바른수 --> 바른수) := 값 |-> {{ 지역:바른수 := 값 + 1. {tail} }}. }}.");
            let program = DdnProgram::from_v25_source(&source, "anonymous-host-pause.ddn").unwrap();
            let seed = program.functions.get("실행").unwrap();
            let [ddonirang_lang::Stmt::Definition { value, .. }] = seed.body.as_ref().unwrap().stmts.as_slice()
                else { panic!("anonymous declaration"); };
            let ExprKind::SeedLiteral { body, .. } = &value.kind else { panic!("anonymous body"); };
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let new_context = || {
                let mut ctx = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
                ctx.declare_binding_type("값", &TypeRef::Named("바른수".into()));
                *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                ctx
            };
            let new_locals = || ValueBindings::from(HashMap::from([
                ("값".to_owned(), Value::Fixed64(Fixed64::from_i64(4))),
            ]));
            let mut whole = new_context();
            let mut whole_locals = new_locals();
            let expected = whole.eval_expr(&mut whole_locals, body).map_err(|error| error.to_string());
            let mut context = new_context();
            let mut locals = new_locals();
            let mut run = ExpressionRun::new(body);
            let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
            let execution = [1; 32];
            let parent = [2; 32];
            let mut sealed_anonymous = false;
            let mut sealed_integer = false;
            let mut result = None;
            for _ in 0..80 {
                let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
                match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                    HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                    HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                        result = Some(value.map_err(|error| error.to_string())); break;
                    }
                    HostEvaluationStep::SealedPause(pause) => {
                        sealed_anonymous |= run.stack.iter().any(|activation| matches!(&activation.body, ActiveBody::Anonymous(_)));
                        let frames = run.saved_frame_locals(&locals).unwrap();
                        let roles = run.frame_integer_positions(&frames, &context).unwrap();
                        assert!(roles[0].is_empty(), "independent expression locals cannot borrow a caller declaration");
                        if let Some(index) = run.stack.iter().position(|activation| matches!(&activation.body, ActiveBody::Anonymous(_))) {
                            if frames[index + 1].contains_key("지역") {
                                assert_eq!(roles[index + 1].get("지역"), Some(&std::collections::BTreeSet::from([0])));
                                assert!(!roles[index + 1].contains_key("값"), "inherited runtime-only value has no declaration proof");
                                sealed_integer = true;
                            }
                        }
                        let mut reopened = new_context();
                        let (next_run, next_locals, meter, _, root) =
                            reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                        assert!(root.is_none());
                        *reopened.work_cost.borrow_mut() = meter;
                        run = next_run;
                        locals = next_locals;
                        context = reopened;
                        budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                    }
                    HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                    _ => panic!("unexpected anonymous progress"),
                }
            }
            assert!(sealed_anonymous && sealed_integer, "anonymous integer local must cross host boundary");
            assert_eq!(result, Some(expected));
            assert_eq!(context.work_cost.borrow().receipt(), whole.work_cost.borrow().receipt());
            assert_eq!(locals.get("지역"), None);
            assert_eq!(locals.get("값"), whole_locals.get("값"));
        }
    }

    #[test]
    fn paused_result_place_binds_integer_role_to_selected_definition() {
        let source = "(값:바른수) 보탠값:바른수:셈씨 := { 보탠값 <- 값. 지역:바른수 := 값 + 1. 보탠값 <- 지역 + 1. }. (값:글) 보탠값:글:셈씨 := { 보탠값 <- 값. }. (7) 보탠값 보여주기.";
        let program = DdnProgram::from_v25_source(source, "result-place-role.ddn").unwrap();
        let seeds = program.program.items.iter().map(|item| {
            let ddonirang_lang::TopLevelItem::SeedDef(seed) = item; seed
        }).filter(|seed| seed.canonical_name == "보탠값").collect::<Vec<_>>();
        let numeric = seeds.iter().copied().find(|seed| seed.result_type == Some(TypeRef::Named("바른수".into()))).unwrap();
        let text = seeds.iter().copied().find(|seed| seed.result_type == Some(TypeRef::Named("글".into()))).unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        });
        let EnteredSeedBody::Open(body) = context.enter_static_seed_body(numeric, vec![Value::Fixed64(Fixed64::from_i64(7))], &[]).unwrap() else { panic!("source callable") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let mut checked = false;
        let mut completed = false;
        for _ in 0..100 {
            match context.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {},
                ExpressionRunProgress::Paused => {
                    if context.result_place_frames.last().and_then(|frame| frame.place.value()).is_some() {
                        for ordinary in [false, true] {
                            let saved = context.encode_result_places(&context.result_place_frames, ordinary).unwrap();
                            let bytes = saved.last().unwrap().value.as_ref().unwrap();
                            let (frames, roles) = check_paused_locals_positions(bytes, &Sha256::digest(bytes).into(), 1, ordinary, true).unwrap();
                            assert_eq!(roles[0].get("value"), Some(&std::collections::BTreeSet::from([0])));
                            let mut source = PausedViewSource::context(&context);
                            source.ordinary = ordinary;
                            let restored = EvalContext::decode_result_places(saved, source).unwrap();
                            assert_eq!(restored[0].place.value(), context.result_place_frames[0].place.value());
                            let mut omitted = context.encode_result_places(&context.result_place_frames, ordinary).unwrap();
                            omitted[0].value = Some(encode_paused_locals_supply_for(&frames, ordinary).unwrap());
                            assert!(matches!(EvalContext::decode_result_places(omitted, source), Err(SnapshotFailure::CustodyConflict)));
                            let mut swapped = context.encode_result_places(&context.result_place_frames, ordinary).unwrap();
                            swapped[0].definition_id = Some(text.id);
                            assert!(matches!(EvalContext::decode_result_places(swapped, source), Err(SnapshotFailure::CustodyConflict)));
                            checked = true;
                        }
                    }
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                ExpressionRunProgress::Complete(result) => {
                    assert_eq!(result.unwrap(), Value::Fixed64(Fixed64::from_i64(9)));
                    completed = true;
                    break;
                }
                _ => panic!("expected callable result"),
            }
        }
        assert!(checked && completed);
    }

    #[test]
    fn paused_source_captures_use_the_exact_root_declaration_in_host_and_rollback() {
        let source = "바깥값:바른수 := 7. 계산기:(바른수 --> 바른수) := 값 |-> 값 + 바깥값. ((차림[4], 계산기) 바꾸기) 보여주기.";
        let mut program = DdnProgram::from_v25_source(source, "root-capture-role.ddn").unwrap();
        // A direct anonymous capture uses its own map in the current product.
        // Exercise the separate source-root carrier with a fixture supplied
        // from the actual solved declaration type, not guessed value bits.
        let Stmt::Definition { id, name, .. } = &program.program.root_stmts[0] else { panic!("root declaration") };
        let plan = Arc::get_mut(program.numeric_constraint_plan.as_mut().unwrap()).expect("unit fixture owns its plan");
        let kind = plan.source_binding_type(program.program.id, *id).unwrap().clone();
        plan.source_capture_bindings.insert(*id, crate::function_call_graph::SourceCaptureBinding {
            scope: program.program.id, declaration: *id, name: name.clone(), kind,
        });
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        context.root_program_active = true;
        let mut locals = ValueBindings::default();
        let (last, setup) = program.program.root_stmts.split_last().unwrap();
        context.eval_root_stmt(&mut locals, &setup[0]).unwrap();
        let expected = context.source_root_values.borrow().clone();
        assert_eq!(expected.len(), 1);
        let declaration = expected.keys().next().unwrap().to_string();
        let run = ExpressionRun::from_body(BodyJobs::root(last));
        let host = context.capture_host_state(&run, None).unwrap();
        let bytes = &host.source_root_values;
        let (frames, roles) = check_paused_locals_positions(bytes, &Sha256::digest(bytes).into(), 1, false, true).unwrap();
        assert_eq!(roles[0].get(&declaration), Some(&std::collections::BTreeSet::from([0])));
        let mut reopened = context.rollback_context();
        reopened.install_host_state(host).unwrap();
        assert_eq!(*reopened.source_root_values.borrow(), expected);
        let mut omitted = context.capture_host_state(&run, None).unwrap();
        omitted.source_root_values = encode_paused_locals_supply_for(&frames, false).unwrap();
        assert!(matches!(reopened.install_host_state(omitted), Err(SnapshotFailure::CustodyConflict)));
        let snapshot = context.capture_frame_snapshot(&locals);
        let sealed = context.encode_rollback_frame(&snapshot, None).unwrap();
        let (rows, roles) = check_paused_locals_positions(&sealed.bindings, &Sha256::digest(&sealed.bindings).into(), 2, false, true).unwrap();
        assert!(roles[0].is_empty());
        assert_eq!(roles[1].get(&declaration), Some(&std::collections::BTreeSet::from([0])));
        let restored = context.decode_rollback_frame(sealed, None).unwrap();
        assert_eq!(restored.source_root_values, expected);
        let mut omitted = context.encode_rollback_frame(&snapshot, None).unwrap();
        omitted.bindings = encode_paused_locals_supply_for(&rows, false).unwrap();
        assert!(matches!(context.decode_rollback_frame(omitted, None), Err(SnapshotFailure::CustodyConflict)));
    }

    #[test]
    fn paused_rollback_keeps_caller_integer_roles_across_failed_child_call() {
        let source = "(값:바른수) 시도값:(바른수,글)맺음:셈씨 := { 기존:셈수 := 7 셈수로. 지역:바른수 := 값 + 1. 시도값 <- (바른수,글)맺음.$안됨(까닭=\"실패\"). }. 실행:움직씨 := { 기존:바른수 := 7. 근사:셈수 := 7 셈수로. 기존 <- ((값=기존) 시도값) 안되면 그대로둠. 기존 보여주기. 근사 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "rollback-local-roles.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut continuous = new_context();
        let direct = continuous.eval_project_entry(seed).map_err(|err| err.to_string());
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let mut checked = false;
        let mut result = None;
        for _ in 0..150 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    if run.stack.len() >= 2 {
                        let ActiveBody::Seed(caller) = &run.stack[0].body else { panic!("caller seed") };
                        let frames = caller.jobs.rollback_frames().unwrap();
                        if let Some(snapshot) = frames.assignment.or(frames.pending).filter(|snapshot| snapshot.locals.as_ref().is_some_and(|locals| locals.contains_key("기존"))) {
                            let floors = run.frame_binding_floors();
                            let sealed = context.encode_rollback_frame(snapshot, floors[1]).unwrap();
                            let (rows, roles) = check_paused_locals_positions(&sealed.bindings, &Sha256::digest(&sealed.bindings).into(), 2, false, true).unwrap();
                            assert_eq!(roles[0].get("기존"), Some(&std::collections::BTreeSet::from([0])));
                            assert!(!roles[0].contains_key("근사"));
                            assert!(matches!(context.decode_rollback_frame(sealed, floors[2]), Err(SnapshotFailure::CustodyConflict)));
                            let mut omitted = context.encode_rollback_frame(snapshot, floors[1]).unwrap();
                            omitted.bindings = encode_paused_locals_supply_for(&rows, false).unwrap();
                            assert!(matches!(context.decode_rollback_frame(omitted, floors[1]), Err(SnapshotFailure::CustodyConflict)));
                            checked = true;
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected rollback progress"),
            }
        }
        assert!(checked, "caller assignment snapshot must cross the host boundary");
        assert_eq!(result, Some(direct));
        assert_eq!(context.work_cost.borrow().receipt(), continuous.work_cost.borrow().receipt());
        let outputs = context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["7", "7.0"]);
    }

    #[test]
    fn paused_broad_local_bindings_retain_the_actual_whole_value_producer() {
        let source = r#"
            실행:움직씨 := {
                넓은:값 := 7. 복사:값 := 넓은.
                묶은:값 := 차림[2,3]. 복사차림:값 := 묶은.
                (참)이면 { 넓은:값 := 7 셈수로. 넓은 보여주기. 복사 보여주기. }.
                넓은 <- (7 셈수로). 넓은 보여주기.
                묶은 <- 차림[7 셈수로,8 셈수로]. 묶은 보여주기.
                넓은 <- 9. (넓은) 차림[1,2]에 대해 { 넓은 보여주기. }.
                넓은 보여주기. 복사 보여주기. 복사차림 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-local-producer.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let mut checked = std::collections::BTreeSet::new();
        let mut tampered = false;
        let mut result = None;
        let execution = [1;32]; let parent = [2;32];
        for _ in 0..260 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let roles = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, positions) in frames.iter().zip(&roles) {
                        for name in ["넓은", "복사", "묶은", "복사차림"] {
                            if let Some(saved) = frame.get(name) {
                                let (count, _) = saved.saved_small_integer_layout(None);
                                let expected: std::collections::BTreeSet<usize> = (0..count).collect();
                                assert_eq!(positions.get(name).cloned().unwrap_or_default(), expected, "{name}: {saved:?}; scopes={:?}", context.binding_type_scopes);
                                checked.insert((name, count));
                            }
                        }
                    }
                    if !tampered && checked.contains(&("복사", 1)) {
                        let bytes = context.encode_paused_lexical_scopes().unwrap();
                        let (mut scopes, scope_roles) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), 1, false, true).unwrap();
                        use ddonirang_core::platform::ResourceValue as R;
                        let Some(R::List(types)) = scopes[0].get_mut("types") else { panic!("types") };
                        'rows: for scope in types {
                            let R::List(rows) = scope else { panic!("scope") };
                            for row in rows {
                                let R::List(pair) = row else { panic!("row") };
                                if pair[0] != R::String("복사".into()) { continue; }
                                let R::List(fields) = &mut pair[1] else { panic!("declaration") };
                                assert_eq!(fields.len(), 3);
                                fields[2] = R::Bytes(ddonirang_core::bytes::ByteSequence::new(u64::MAX.to_be_bytes().to_vec()));
                                tampered = true; break 'rows;
                            }
                        }
                        assert!(tampered);
                        let changed = encode_paused_locals_with_positions(&scopes, &scope_roles, false).unwrap();
                        assert!(matches!(new_context().restore_paused_lexical_scopes(&changed, &Sha256::digest(&changed).into()), Err(SnapshotFailure::CustodyConflict)));
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected broad local progress"),
            }
        }
        assert!(tampered && checked.contains(&("넓은", 0)) && checked.contains(&("넓은", 1))
            && checked.contains(&("복사", 1)) && checked.contains(&("묶은", 0)) && checked.contains(&("묶은", 2))
            && checked.contains(&("복사차림", 2)), "{checked:?}");
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            direct.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>());
    }

    #[test]
    fn paused_broad_arguments_keep_the_evaluated_pin_and_prefix_producers() {
        use std::collections::BTreeSet;
        let source = r#"
            잠깐:바른수:셈씨 := { 잠깐 <- 9. }.
            (첫:값, 둘:값) 나란히:움직씨 := {
                사본:값 := 첫.
                첫 보여주기. 둘 보여주기. 사본 보여주기.
            }.
            실행:움직씨 := {
                넓은:값 := 7.
                (첫=넓은, 둘=(() 잠깐)) 나란히하기.
                넓은 <- (7 셈수로).
                (둘=9, 첫=넓은) 나란히하기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-argument-producers.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let source_index = super::super::slice_source::SliceSource::new(&program.program);
        let mut checked = BTreeSet::new();
        let mut saved_prefix = false;
        let mut rejected_wrong_prefix = false;
        let mut result = None;
        let execution = [1; 32]; let parent = [2; 32];
        for _ in 0..300 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|error| error.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, positions) in frames.iter().zip(&positions) {
                        for name in ["첫", "둘", "사본"] {
                            if let Some(value) = frame.get(name) {
                                let (count, _) = value.saved_small_integer_layout(None);
                                assert_eq!(positions.get(name).cloned().unwrap_or_default(), (0..count).collect(), "{name}: {value:?}; {:?}", context.binding_type_scopes);
                                checked.insert((name, count));
                            }
                        }
                    }
                    let position = run.control_position().unwrap();
                    let rebound = position.resolve_cursors(&source_index).unwrap();
                    let count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let bytes = run.encode_pending_operands_for(&mut context.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let (pending, positions) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), count, false, true).unwrap();
                    if !rejected_wrong_prefix {
                        let mut altered = position.resolve_cursors(&source_index).unwrap();
                        for operand in &mut altered.operands {
                            if let ReboundOperandKind::Call { producers, .. } = &mut operand.kind {
                                if let Some((index, _)) = producers.first_mut() {
                                    *index = usize::MAX;
                                    rejected_wrong_prefix = true;
                                    break;
                                }
                            }
                        }
                        if rejected_wrong_prefix {
                            assert!(matches!(altered.source_operand_integer_positions(&program, &pending), Err(SnapshotFailure::CustodyConflict)));
                        }
                    }
                    for (frame, roles) in pending.iter().zip(&positions) {
                        for (key, value) in frame.iter().filter(|(key, _)| key.contains("/call/")) {
                            let (count, _) = value.saved_small_integer_layout(None);
                            if count == 1 {
                                assert_eq!(roles.get(key), Some(&BTreeSet::from([0])), "{key}: {value:?}");
                                saved_prefix = true;
                            }
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected broad argument progress"),
            }
        }
        assert!(saved_prefix, "the earlier broad argument must be sealed before the nested call completes");
        assert!(rejected_wrong_prefix, "a producer outside the completed argument prefix must be rejected");
        assert_eq!(checked, BTreeSet::from([("첫", 0), ("첫", 1), ("둘", 1), ("사본", 0), ("사본", 1)]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            ["7", "9", "7", "7.0", "9", "7.0"]);
    }
    #[test]
    fn paused_composite_and_success_values_preserve_actual_numeric_leaf_producers() {
        use std::collections::BTreeSet;
        let mut deep = StorageProducer::Source(1);
        for sequence in 2..514 {
            deep = if sequence % 2 == 0 {
                StorageProducer::Sequence { sequence, children: vec![(0, Arc::new(deep))] }
            } else {
                StorageProducer::Fields { fields: sequence, children: vec![("앞".into(), Arc::new(deep))] }
            };
        }
        let encoded = serde_json::to_vec(&deep).unwrap();
        let restored: StorageProducer = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(serde_json::to_vec(&restored).unwrap(), encoded);
        let source = r#"
            잠깐:바른수:셈씨 := { 잠깐 <- 9. }.
            포장씨:고름씨 := { $값(앞:값, 뒤:바른수). }.
            (앞:값, 뒤:바른수) 포장기록:묶음씨 := {}.
            실행:움직씨 := {
                정확:값 := 7. 근사:값 := 7 셈수로.
                묶은:값 := (정확, 근사).
                차림값:값 := 차림[정확, (() 잠깐)].
                중첩:값 := 차림[차림[정확,9], 차림[9,정확]].
                넓은:값 := 7 셈수로.
                넓은 <- ((바른수,글)맺음.$잘됨(값=7)) 안되면 그대로둠.
                넓은 <- ((바른수,글)맺음.$안됨(까닭="실패")) 안되면 그대로둠.
                사본:값 := 넓은.
                맺은:값 := (값,글)맺음.$잘됨(값=정확).
                넓은맺음:값 := 7 셈수로.
                넓은맺음 <- ((값,글)맺음.$잘됨(값=정확)) 안되면 그대로둠.
                넓은맺음 <- ((값,글)맺음.$안됨(까닭="실패")) 안되면 그대로둠.
                갈래:포장씨 := 포장씨.$값(앞=정확, 뒤=(() 잠깐)).
                자료:포장기록 := (앞=정확, 뒤=(() 잠깐)) 포장기록.
                꾸러미:값 := (앞:정확, 뒤:(() 잠깐)).
                (정확 == (() 잠깐)) 보여주기.
                묶은 보여주기. 차림값 보여주기. 중첩 보여주기. 넓은 보여주기. 사본 보여주기.
                맺은 보여주기. 넓은맺음 보여주기. 갈래 보여주기. 자료 보여주기. 꾸러미 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-composite-producers.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let source_index = super::super::slice_source::SliceSource::new(&program.program);
        let mut checked = BTreeSet::new();
        let mut pending_checked = BTreeSet::new();
        let mut rejected_shape = false;
        let mut rejected_field = false;
        let mut result = None;
        let execution = [1; 32]; let parent = [2; 32];
        for _ in 0..800 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|error| error.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, positions) in frames.iter().zip(&positions) {
                        for name in ["묶은", "차림값", "중첩", "넓은", "사본", "맺은", "넓은맺음", "갈래", "자료", "꾸러미"] {
                            if let Some(value) = frame.get(name) {
                                let (count, _) = value.saved_small_integer_layout(None);
                                assert_eq!(positions.get(name).cloned().unwrap_or_default(), (0..count).collect(), "{name}: {value:?}; {:?}", context.binding_type_scopes);
                                checked.insert((name, count));
                            }
                        }
                        if !rejected_shape {
                            if let Some(value) = frame.get("묶은") {
                                let producer = context.binding_type_scopes.iter().rev().find_map(|scope| scope.producer("묶은")).unwrap();
                                use ddonirang_core::platform::ResourceValue as R;
                                assert!(matches!(producer, StorageProducer::Sequence { .. }), "actual tuple component proofs");
                                assert!(super::super::evaluation_context::storage_producer_positions(&program, &R::None, producer).is_err());
                                assert!(super::super::evaluation_context::storage_producer_positions(&program, value, producer).is_ok());
                                rejected_shape = true;
                            }
                        }
                        if !rejected_field {
                            if let Some(value) = frame.get("갈래") {
                                let producer = context.binding_type_scopes.iter().rev().find_map(|scope| scope.producer("갈래")).unwrap();
                                let StorageProducer::Fields { fields, children } = producer else { panic!("named proof"); };
                                let mut altered = children.clone();
                                altered[0].0 = "없는핀".into();
                                let altered = StorageProducer::Fields { fields: *fields, children: altered };
                                assert!(super::super::evaluation_context::storage_producer_positions(&program, value, &altered).is_err());
                                assert!(super::super::evaluation_context::storage_producer_positions(&program, value, producer).is_ok());
                                rejected_field = true;
                            }
                        }
                    }
                    let position = run.control_position().unwrap();
                    let rebound = position.resolve_cursors(&source_index).unwrap();
                    let count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let bytes = run.encode_pending_operands_for(&mut context.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let (pending, positions) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), count, false, true).unwrap();
                    for (frame, roles) in pending.iter().zip(&positions) {
                        for (key, value) in frame {
                            for category in ["infix", "aggregate", "sum", "product"] {
                                if key.contains(&format!("/{category}/")) && value.saved_small_integer_layout(None).0 == 1 {
                                    assert_eq!(roles.get(key), Some(&BTreeSet::from([0])), "{key}: {value:?}");
                                    pending_checked.insert(category);
                                }
                            }
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected composite progress"),
            }
        }
        assert!(rejected_shape && rejected_field);
        assert_eq!(checked, BTreeSet::from([("묶은", 1), ("차림값", 2), ("중첩", 4), ("넓은", 0), ("넓은", 1), ("사본", 1), ("맺은", 1), ("넓은맺음", 0), ("넓은맺음", 1),
            ("갈래", 2), ("자료", 2), ("꾸러미", 2)]));
        assert_eq!(pending_checked, BTreeSet::from(["infix", "aggregate", "sum", "product"]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            ["거짓", "(7, 7.0)", "차림[7, 9]", "차림[차림[7, 9], 차림[9, 7]]", "7", "7",
                "(값, 글)맺음.$잘됨(7)", "7", "포장씨.$값(뒤=9, 앞=7)", "(뒤: 9, 앞: 7)", "(뒤: 9, 앞: 7)"]);
    }
    #[test]
    fn split_sequence_edits_share_the_range_producer_in_the_sealed_wire() {
        use ddonirang_lang::runtime::StorageSequenceEdit;
        let value = Arc::new(StorageProducer::Sequence {
            sequence: 2, children: vec![(0, Arc::new(StorageProducer::Source(3)))],
        });
        let edit = StorageSequenceEdit {
            write: 4, depth: 0, selector: StorageRead::Range { start: 0, end: 3 },
            start: 0, end: 1, value: value.clone(),
        };
        let original = StorageProducer::EditedSequence {
            base: Arc::new(StorageProducer::Source(1)), tuple: false, length: 3,
            edits: vec![edit.clone(), StorageSequenceEdit { start: 2, end: 3, ..edit }],
        };
        let bytes = serde_json::to_vec(&original).unwrap();
        let decoded: StorageProducer = serde_json::from_slice(&bytes).unwrap();
        let StorageProducer::EditedSequence { edits, .. } = &decoded else { panic!("edited sequence"); };
        assert!(Arc::ptr_eq(&edits[0].value, &edits[1].value));
        assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
        let mut wire: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(wire["nodes"].as_array().unwrap().len(), 4);
        wire["nodes"][0]["edits"][1]["value"] = serde_json::json!(1);
        assert!(serde_json::from_value::<StorageProducer>(wire).is_err());
    }

    #[test]
    fn paused_broad_sequence_replacements_keep_unmodified_and_written_storage_roles() {
        use std::collections::BTreeSet;
        let source = r#"
            실행:움직씨 := {
                공급:값 := 7. 근사:값 := 7 셈수로.
                자리묶음:값 := (공급, 근사).
                자리묶음[0] <- 공급.
                항목들:값 := 차림[공급, 공급, 공급].
                항목들[0..2] <- 차림[공급, 공급].
                항목들[1] <- 근사.
                상자:값 := 차림[차림[공급, 공급], 차림[공급, 공급]].
                상자[0][1] <- 근사.
                (횟수) 차림[1,2,3,4,5]에 대해 { 항목들[2] <- 공급. }.
                공급 -> 항목들[2].
                마지막:바른수 := 1.
                자리묶음 보여주기. 항목들 보여주기. 상자 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-sequence-edit.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32]; let parent = [2; 32];
        let mut checked = false;
        let mut result = None;
        for _ in 0..600 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => { result = Some(value.map_err(|error| error.to_string())); break; }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, roles) in frames.iter().zip(&positions) {
                        if frame.contains_key("마지막") {
                            for (name, expected) in [("자리묶음", BTreeSet::from([0])), ("항목들", BTreeSet::from([0, 1])), ("상자", BTreeSet::from([0, 1, 2]))] {
                                assert_eq!(roles.get(name).cloned().unwrap_or_default(), expected, "{name}");
                            }
                            let mut proof = context.local_storage_producer("항목들").cloned().expect("actual edited source");
                            let StorageProducer::EditedSequence { edits, .. } = &mut proof else { panic!("edited sequence"); };
                            assert_eq!(edits.len(), 3, "repeated writes retain only the live intervals");
                            edits[0].write = 0;
                            assert!(!super::super::evaluation_context::storage_producer_valid(&program, &proof));
                            checked = true;
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected edit progress"),
            }
        }
        assert!(checked, "written collection must cross a sealed boundary");
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            ["(7, 7.0)", "차림[7, 7.0, 7]", "차림[차림[7, 7.0], 차림[7, 7]]"]);
    }

    #[test]
    fn paused_broad_map_replacements_keep_actual_key_and_value_storage_roles() {
        use std::collections::BTreeSet;
        let source = r#"
            실행:움직씨 := {
                공급:값 := 7. 근사:값 := 8 셈수로.
                자료:값 := ("행", 차림[공급, 9]) 짝맞춤.
                자료["행"][1] <- 공급.
                숫자지도:값 := (공급, 차림[공급, 공급], 근사, 차림[근사, 근사], 공급, 차림[공급, 9]) 짝맞춤.
                숫자지도[공급][1] <- 공급.
                골라낸:값 := 숫자지도[공급][1].
                바뀐:값 := (자료, "새", 공급) 짝맞춤.바꾼값.
                필수:값 := (열쇠="새", 짝맞춤=바뀐) 짝맞춤.필수값.
                선택:값 := (바뀐, "새") 짝맞춤.값.
                점선택:값 := 바뀐.새.
                (횟수) 차림[1,2,3]에 대해 {
                    이전:값 := (바뀐, "새") 짝맞춤.필수값.
                    바뀐 <- (바뀐, 횟수, 이전) 짝맞춤.바꾼값.
                }.
                마지막:바른수 := 1.
                (자료["행"]) 보여주기. 골라낸 보여주기. 필수 보여주기. 선택 보여주기. 점선택 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-map-edit.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32]; let parent = [2; 32];
        let mut checked = false;
        let mut result = None;
        for _ in 0..600 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            let step = context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap_or_else(|error| {
                if let Ok(frames) = run.saved_frame_locals(&locals) {
                    for frame in &frames {
                        for (name, saved) in frame.iter() {
                            if let Some(proof) = context.local_storage_producer(name) {
                                eprintln!("{name}: {:?} proof={proof:?} saved={saved:?}",
                                    super::super::evaluation_context::storage_producer_positions(&program, saved, proof));
                            }
                        }
                    }
                }
                panic!("pause failed: {error:?}");
            });
            match step {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => { result = Some(value.map_err(|error| error.to_string())); break; }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, roles) in frames.iter().zip(&positions) {
                        if frame.contains_key("마지막") {
                            for (name, expected) in [("자료", BTreeSet::from([0, 1])), ("숫자지도", BTreeSet::from([0, 1, 2])),
                                ("골라낸", BTreeSet::from([0])), ("바뀐", (0..9).collect()), ("필수", BTreeSet::from([0])),
                                ("선택", BTreeSet::from([0])), ("점선택", BTreeSet::from([0]))] {
                                assert_eq!(roles.get(name).cloned().unwrap_or_default(), expected, "{name}");
                            }
                            let repeated = context.local_storage_producer("바뀐").expect("actual repeated map source");
                            let wire = serde_json::to_value(repeated).unwrap();
                            let nodes = wire["nodes"].as_array().unwrap();
                            assert!(nodes.len() < 40, "a selected read must not retain its whole past map");
                            assert!(nodes.iter().any(|node| node["selected_only"] == true));
                            let mut proof = context.local_storage_producer("숫자지도").cloned().expect("actual map source");
                            let StorageProducer::Map { entries, .. } = &mut proof else { panic!("map proof"); };
                            assert_eq!(entries.len(), 2, "only surviving keys remain");
                            assert!(entries.iter().any(|entry| entry.write.is_some() && entry.pair == 2));
                            entries[0].pair = usize::MAX;
                            assert!(!super::super::evaluation_context::storage_producer_valid(&program, &proof));
                            checked = true;
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected edit progress"),
            }
        }
        assert!(checked, "written collection must cross a sealed boundary");
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            ["차림[7, 7]", "7", "7", "7", "7"]);
    }

    #[test]
    fn paused_broad_callable_result_preserves_actual_storage_at_both_owners() {
        use std::collections::BTreeSet;
        let source = r#"
            (입력값:값) 반환값:값:셈씨 := {
                반환값 <- 입력값.
                일감:바른수 := 1.
                일감 <- 일감 + 1.
            }.
            (입력값:글) 같은결과:값:셈씨 := {
                같은결과 <- 7.
                일감:바른수 := 1.
            }.
            (입력값:바른수) 같은결과:값:셈씨 := {
                같은결과 <- 7 셈수로.
                일감:바른수 := 1.
            }.
            실행:움직씨 := {
                공급:값 := 7.
                받은:값 := (입력값=공급) 반환값.
                공급 <- 7 셈수로.
                근사:값 := (입력값=공급) 반환값.
                첫째:값 := ("글") 같은결과.
                둘째:값 := (1) 같은결과.
                마지막:바른수 := 1.
                받은 보여주기. 근사 보여주기.
                첫째 보여주기. 둘째 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-result-role.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let mut result_roles = BTreeSet::new();
        let mut caller_roles = BTreeSet::new();
        let mut rejected = false;
        let mut overload_bound = false;
        let mut result = None;
        let execution = [1; 32]; let parent = [2; 32];
        for _ in 0..400 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|error| error.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    for frame in &context.result_place_frames {
                        if !matches!(frame.canonical_name.as_str(), "반환값" | "같은결과") || frame.place.value().is_none() { continue; }
                        let mut sealed = context.encode_result_places(std::slice::from_ref(frame), false).unwrap();
                        let bytes = sealed[0].value.as_ref().unwrap();
                        let (rows, roles) = check_paused_locals_positions(bytes, &Sha256::digest(bytes).into(), 1, false, true).unwrap();
                        let saved = rows[0].get("value").unwrap();
                        let count = saved.saved_small_integer_layout(None).0;
                        assert_eq!(roles[0].get("value").cloned().unwrap_or_default(), (0..count).collect());
                        assert!(matches!(frame.producer, Some(StorageProducer::Result { call: None, .. })));
                        result_roles.insert(count);
                        if !rejected {
                            let Some(StorageProducer::Result { write, .. }) = &mut sealed[0].producer else { unreachable!() };
                            *write = 0;
                            assert!(EvalContext::decode_result_places(sealed, PausedViewSource::context(&context)).is_err());
                            rejected = true;
                        }
                    }
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, roles) in frames.iter().zip(&positions) {
                        for (name, count) in [("받은", 1), ("근사", 0), ("첫째", 1), ("둘째", 0)] {
                            if let Some(saved) = frame.get(name) {
                                assert_eq!(saved.saved_small_integer_layout(None).0, count, "{name}");
                                assert_eq!(roles.get(name).cloned().unwrap_or_default(), (0..count).collect(), "{name}");
                                caller_roles.insert(name);
                            }
                        }
                        if frame.contains_key("마지막") {
                            let mut first = context.local_storage_producer("첫째").cloned().expect("first actual overload");
                            let second = context.local_storage_producer("둘째").expect("second actual overload");
                            let StorageProducer::Result { definition: second_definition, call: Some(second_call), .. } = second else { panic!("second call proof"); };
                            let StorageProducer::Result { definition, call: Some(call), .. } = &mut first else { panic!("first call proof"); };
                            assert_ne!(*definition, *second_definition);
                            assert_ne!(*call, *second_call);
                            let origin = &program.program.origin;
                            assert!(origin.authored_call_candidates.get(call).is_some_and(|owners| owners.contains(definition)));
                            let Some(StorageProducer::Result { call: Some(unrelated_call), .. }) = context.local_storage_producer("받은") else { panic!("unique call proof"); };
                            *call = *unrelated_call;
                            assert!(!super::super::evaluation_context::storage_producer_valid(&program, &first));
                            overload_bound = true;
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected result progress"),
            }
        }
        assert!(rejected && overload_bound);
        assert_eq!(result_roles, BTreeSet::from([0, 1]));
        assert_eq!(caller_roles, BTreeSet::from(["받은", "근사", "첫째", "둘째"]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(), ["7", "7.0", "7", "7.0"]);
    }

    #[test]
    fn paused_root_anonymous_capture_keeps_actual_compact_values() {
        use std::collections::BTreeSet;
        let source = r#"
            넓은:값 := 7.
            계산기:(바른수 --> 값) := 입력값 |-> 넓은.
            넓은 <- 7 셈수로.
            근사기:(바른수 --> 값) := 입력값 |-> 넓은.
        "#;
        let program = DdnProgram::from_v25_source(source, "root-broad-capture.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        context.root_program_active = true;
        let mut locals = ValueBindings::default();
        for statement in &program.program.root_stmts {
            context.eval_root_stmt(&mut locals, statement).unwrap();
        }
        let snapshot = context.capture_frame_snapshot(&locals);
        let sealed = context.encode_rollback_frame(&snapshot, None).unwrap();
        let (rows, roles) = check_paused_locals_positions(&sealed.bindings,
            &Sha256::digest(&sealed.bindings).into(), 2, false, true).unwrap();
        for (name, expected) in [("계산기", BTreeSet::from([0])), ("근사기", BTreeSet::new())] {
            let saved = rows[0].get(name).expect("actual root capture");
            assert_eq!(roles[0].get(name).cloned().unwrap_or_default(), expected, "{name}");
            assert_eq!(saved.saved_small_integer_layout(None).0, expected.len(), "{name}");
            let restored = PausedViewSource::context(&context).restore(saved).unwrap();
            let Value::Lambda(lambda) = &restored else { panic!("root closure"); };
            assert!(lambda.captured_storage.contains_key("넓은"));
        }
        let restored = context.decode_rollback_frame(sealed, None).unwrap();
        assert_eq!(restored.locals.as_ref().map(|locals| &locals.0), snapshot.locals.as_ref().map(|locals| &locals.0));
    }
    #[test]
    fn paused_anonymous_capture_keeps_actual_compact_values_across_rebinding() {
        use std::collections::BTreeSet;
        use ddonirang_core::platform::ResourceValue;
        let source = r#"
            (입력값:바른수) 이름결과:값:셈씨 := { 이름결과 <- 7. }.
            실행:움직씨 := {
                넓은:값 := 7.
                계산기:(바른수 --> 값) := 입력값 |-> 넓은.
                차림기:(바른수 --> (값)차림) := 입력값 |-> 차림[넓은].
                넓은 <- 7 셈수로.
                근사기:(바른수 --> 값) := 입력값 |-> 넓은.
                이름기:(바른수 --> 값) := 이름결과.
                입력기:(값 --> 값) := 입력값 |-> { 지역:값 := 입력값. 지역 }.
                첫째:값 := (차림[4,5], 계산기) 바꾸기.
                둘째:값 := (차림[4,5], 근사기) 바꾸기.
                셋째:값 := (차림[4,5], 차림기) 바꾸기.
                넷째:값 := (차림[4,5], 이름기) 바꾸기.
                다섯째:값 := (차림[7,8], 입력기) 바꾸기.
                여섯째:값 := (차림[넓은], 입력기) 바꾸기.
                고른:값 := 첫째[1].
                이어자료:값 := 첫째.
                (횟수) 차림[1,2,3,4,5,6]에 대해 {
                    읽어낸:값 := 이어자료[1].
                    새계산기:(바른수 --> 값) := 입력값 |-> 읽어낸.
                    이어자료 <- (차림[4,5], 새계산기) 바꾸기.
                }.
                첫째[0] <- 넓은.
                마지막:바른수 := 1.
                첫째 보여주기. 둘째 보여주기. 셋째 보여주기.
                넷째 보여주기. 다섯째 보여주기. 여섯째 보여주기. 고른 보여주기. 이어자료 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-capture-producers.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let mut checked = BTreeSet::new();
        let mut rejected_capture = false;
        let mut mapped_checked = false;
        let mut verified_invocation = false;
        let mut result = None;
        let execution = [1; 32]; let parent = [2; 32];
        for _ in 0..400 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|error| error.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, roles) in frames.iter().zip(&positions) {
                        if frame.contains_key("마지막") {
                            for (name, expected) in [
                                ("첫째", BTreeSet::from([0])), ("둘째", BTreeSet::new()),
                                ("셋째", BTreeSet::from([0,1])), ("넷째", BTreeSet::from([0,1])),
                                ("다섯째", BTreeSet::from([0,1])), ("여섯째", BTreeSet::new()),
                                ("고른", BTreeSet::from([0])), ("이어자료", BTreeSet::from([0,1])),
                            ] {
                                assert_eq!(roles.get(name).cloned().unwrap_or_default(), expected, "{name}: {:?}", context.local_storage_producer(name));
                            }
                            let repeated = context.local_storage_producer("이어자료").expect("actual repeated function result");
                            let wire = serde_json::to_value(repeated).unwrap();
                            let nodes = wire["nodes"].as_array().unwrap();
                            assert!(nodes.len() < 100, "read-map cycles must retain only the selected result");
                            assert!(nodes.iter().any(|node| node["kind"] == "MappedMember"));
                            let mut proof = context.local_storage_producer("넷째").cloned().expect("actual named function results");
                            let StorageProducer::MappedSequence { target, children, .. } = &mut proof else { panic!("mapped sequence"); };
                            assert!(matches!(target, ddonirang_lang::runtime::StorageFunctionTarget::Named(_)));
                            assert_eq!(children.len(), 2);
                            assert!(children.iter().all(Option::is_some));
                            *target = ddonirang_lang::runtime::StorageFunctionTarget::Named(0);
                            assert!(!super::super::evaluation_context::storage_producer_valid(&program, &proof));
                            mapped_checked = true;
                        }
                        for (name, count) in [("계산기", 1), ("차림기", 1), ("근사기", 0)] {
                            if let Some(saved) = frame.get(name) {
                                assert_eq!(saved.saved_small_integer_layout(None).0, count, "{name}");
                                assert_eq!(roles.get(name).cloned().unwrap_or_default(), (0..count).collect(), "{name}");
                                let ResourceValue::List(wrapper) = saved else { panic!("lambda wrapper"); };
                                let [ResourceValue::String(tag), ResourceValue::List(parts)] = wrapper.as_slice() else { panic!("lambda shape"); };
                                assert_eq!(tag, "lambda");
                                assert_eq!(parts.len(), 7, "actual capture provenance");
                                let restored_value = PausedViewSource::context(&context).restore(saved).unwrap();
                                let Value::Lambda(restored) = &restored_value else { panic!("restored closure"); };
                                assert!(restored.captured_storage.contains_key("넓은"));
                                checked.insert(name);
                                if !verified_invocation && name == "차림기" {
                                    if let Some(approximate) = frame.get("근사기") {
                                        let caller_value = PausedViewSource::context(&context).restore(approximate).unwrap();
                                        let Value::Lambda(caller_lambda) = &caller_value else { panic!("caller proof"); };
                                        let mut invocation = new_context();
                                        invocation.declare_binding_type("넓은", &TypeRef::Named("값".into()));
                                        invocation.set_local_storage_producer("넓은", caller_lambda.captured_storage.get("넓은").cloned());
                                        let answer = invocation.eval_lambda_after_dispatch(restored, &[Value::Fixed64(Fixed64::from_i64(4))]).unwrap();
                                        let (source, producer) = invocation.completed_storage_producer.as_ref().expect("actual body producer");
                                        assert_eq!(*source, restored.body.id);
                                        let saved = super::super::value_bridge::save_paused_runtime_value(&answer).unwrap();
                                        assert_eq!(super::super::evaluation_context::storage_producer_positions(&program, &saved, producer).unwrap(),
                                            BTreeSet::from([0]), "caller rebinding must not change the producer");
                                        verified_invocation = true;
                                    }
                                }
                                if !rejected_capture && name == "계산기" {
                                    let mut altered = saved.clone();
                                    let ResourceValue::List(wrapper) = &mut altered else { unreachable!() };
                                    let ResourceValue::List(parts) = &mut wrapper[1] else { unreachable!() };
                                    let ResourceValue::List(storage) = &mut parts[6] else { unreachable!() };
                                    let ResourceValue::List(row) = &mut storage[0] else { unreachable!() };
                                    row[0] = ResourceValue::String("다른값".into());
                                    assert!(PausedViewSource::context(&context).restore(&altered).is_err());
                                    rejected_capture = true;
                                }
                            }
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected capture progress"),
            }
        }
        assert!(rejected_capture && verified_invocation && mapped_checked);
        assert_eq!(checked, BTreeSet::from(["계산기", "근사기", "차림기"]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            ["차림[7.0, 7]", "차림[7.0, 7.0]", "차림[차림[7], 차림[7]]", "차림[7, 7]", "차림[7, 8]", "차림[7.0]", "7", "차림[7, 7]"]);
    }
    #[test]
    fn paused_selection_and_field_reads_keep_the_actual_value_producer() {
        use std::collections::BTreeSet;
        let mut deep = StorageProducer::Source(1);
        for read in 2..514 {
            deep = StorageProducer::Read { read, selector: StorageRead::Index(0), target: Arc::new(deep), window: None };
        }
        let encoded = serde_json::to_vec(&deep).unwrap();
        let restored: StorageProducer = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(serde_json::to_vec(&restored).unwrap(), encoded);
        let source = r#"
            위치값:바른수:셈씨 := { 위치값 <- 2. }.
            (앞:값, 뒤:바른수) 포장기록:묶음씨 := {}.
            실행:움직씨 := {
                정확:값 := 7. 근사:값 := 7 셈수로.
                자료:포장기록 := (앞=정확, 뒤=9) 포장기록.
                꾸러미:값 := (앞:정확, 뒤:근사).
                필드값:값 := 자료.앞.
                꾸러미값:값 := 꾸러미.앞.
                근사필드:값 := 꾸러미.뒤.
                항목들:값 := 차림[정확,9,정확].
                고른값:값 := 항목들[(() 위치값)].
                자른값:값 := 항목들[1..3].
                (항목) 차림[1,2,3,4,5,6,7,8,9,10,11,12]에 대해 {
                    자른값 <- 자른값[0..2].
                }.
                다시고른값:값 := 자른값[1].
                자리묶음:값 := (정확, 근사).
                자리값:값 := 자리묶음[0].
                근사자리:값 := 자리묶음[1].
                필드값 보여주기. 꾸러미값 보여주기. 근사필드 보여주기.
                고른값 보여주기. 자른값 보여주기. 다시고른값 보여주기.
                자리값 보여주기. 근사자리 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "broad-read-producers.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|error| error.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let source_index = super::super::slice_source::SliceSource::new(&program.program);
        let mut checked = BTreeSet::new();
        let mut pending_checked = false;
        let mut rejected_selector = false;
        let mut bounded_range = false;
        let mut result = None;
        let execution = [1; 32]; let parent = [2; 32];
        for _ in 0..800 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|error| error.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let positions = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, positions) in frames.iter().zip(&positions) {
                        for (name, count) in [("필드값", 1), ("꾸러미값", 1), ("근사필드", 0), ("고른값", 1),
                            ("자른값", 2), ("다시고른값", 1), ("자리값", 1), ("근사자리", 0)] {
                            if let Some(value) = frame.get(name) {
                                assert_eq!(value.saved_small_integer_layout(None).0, count, "{name}");
                                assert_eq!(positions.get(name).cloned().unwrap_or_default(), (0..count).collect(), "{name}");
                                let producer = context.binding_type_scopes.iter().rev().find_map(|scope| scope.producer(name)).unwrap();
                                assert!(matches!(producer, StorageProducer::Read { .. }), "{name} must retain the read owner");
                                if name == "자른값" {
                                    if let StorageProducer::Read { window: Some(window), target, .. } = producer {
                                        assert_eq!(*window, (1,3));
                                        assert!(matches!(target.as_ref(), StorageProducer::Sequence { .. }), "range history must be collapsed");
                                        bounded_range = true;
                                    }
                                }
                                if !rejected_selector && name == "다시고른값" {
                                    let StorageProducer::Read { read, target, window, .. } = producer else { unreachable!() };
                                    let altered = StorageProducer::Read { read: *read, selector: StorageRead::Index(20), target: target.clone(), window: *window };
                                    assert!(super::super::evaluation_context::storage_producer_positions(&program, value, &altered).is_err());
                                    rejected_selector = true;
                                }
                                checked.insert(name);
                            }
                        }
                    }
                    let position = run.control_position().unwrap();
                    let rebound = position.resolve_cursors(&source_index).unwrap();
                    let count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let bytes = run.encode_pending_operands_for(&mut context.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let (pending, positions) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), count, false, true).unwrap();
                    for (frame, roles) in pending.iter().zip(&positions) {
                        for (key, value) in frame {
                            if key.contains("/selection/") && key.ends_with("/target")
                                && value.saved_small_integer_layout(None).0 == 3 {
                                assert_eq!(roles.get(key), Some(&BTreeSet::from([0,1,2])));
                                pending_checked = true;
                            }
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run; locals = next_locals; context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected read progress"),
            }
        }
        assert!(pending_checked && rejected_selector && bounded_range);
        assert_eq!(checked, BTreeSet::from(["필드값", "꾸러미값", "근사필드", "고른값", "자른값", "다시고른값", "자리값", "근사자리"]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            ["7", "7", "7.0", "7", "차림[9, 7]", "7", "7", "7.0"]);
    }
    #[test]
    fn paused_records_and_sums_keep_their_source_owned_integer_fields() {
        let source = r#"
            명찰:이름씨 := { 이름:글. }.
            (명찰값:명찰, 수:바른수, 근사:셈수) 등록포장:묶음씨 := {}.
            포장씨:고름씨 := { $값(앞:바른수, 뒤:셈수). }.
            (앞:바른수, 뒤:셈수) 포장기록:묶음씨 := {}.
            실행:움직씨 := {
                갈래:값 := 포장씨.$값(앞=7, 뒤=(7 셈수로)).
                자료:값 := (앞=7, 뒤=(7 셈수로)) 포장기록.
                맺은:값 := (바른수,글)맺음.$잘됨(값=7).
                표:명찰 := (이름="철수")인 명찰.
                등록물 := (명찰값=표, 수=7, 근사=(7 셈수로)) 등록포장.
                등록물.수 보여주기. 갈래 보여주기. 자료 보여주기. 맺은 보여주기.
            }.
        "#;
        let mut program = DdnProgram::from_v25_source(source, "record-sum-roles.ddn").unwrap();
        program.prepare_temporary_source_execution().unwrap();
        let foreign = DdnProgram::from_v25_source("7 보여주기.", "foreign.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let mut checked = std::collections::BTreeSet::new();
        let mut result = None;
        for _ in 0..200 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let roles = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, positions) in frames.iter().zip(&roles) {
                        for (name, wrapper) in [("갈래", "sum"), ("자료", "value"), ("맺은", "sum"), ("등록물", "registered-record")] {
                            if let Some(saved) = frame.get(name) {
                                let ddonirang_core::platform::ResourceValue::List(parts) = saved else { panic!("wrapper") };
                                assert_eq!(parts[0], ddonirang_core::platform::ResourceValue::String(wrapper.into()));
                                assert_eq!(positions.get(name), Some(&std::collections::BTreeSet::from([0])), "{name}");
                                if name != "맺은" {
                                    assert!(paused_integer_positions(&foreign, saved, None).is_empty(), "foreign record or sum schema must not issue roles");
                                }
                                checked.insert(name);
                            }
                        }
                    }
                    if checked.len() == 4 {
                        let untyped = encode_paused_locals_supply_for(&frames, false).unwrap();
                        assert!(matches!(run.restore_owned_frame_locals(&mut locals, &untyped, &Sha256::digest(&untyped).into(), &context), Err(SnapshotFailure::CustodyConflict)));
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected record/sum progress"),
            }
        }
        assert_eq!(checked.len(), 4);
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            direct.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>());
    }

    #[test]
    fn paused_function_values_keep_their_actual_capture_roles() {
        let source = "실행:움직씨 := { 바깥값:바른수 := 7. 계산기:(바른수 --> 바른수) := 값 |-> 값 + 바깥값. (참)이면 { 바깥값:셈수 := 7 셈수로. 근사기:(셈수 --> 셈수) := 값 |-> 값 + 바깥값. ((차림[4 셈수로], 근사기) 바꾸기) 보여주기. }. ((차림[4], 계산기) 바꾸기) 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "lambda-capture-roles.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        assert!(expected.is_ok(), "{expected:?}");
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let mut checked = [false; 2];
        let mut result = None;
        for _ in 0..200 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let roles = run.frame_integer_positions(&frames, &context).unwrap();
                    for (frame, roles) in frames.iter().zip(&roles) {
                        if frame.contains_key("계산기") {
                            assert_eq!(roles.get("계산기"), Some(&std::collections::BTreeSet::from([0])));
                            checked[0] = true;
                        }
                        if frame.contains_key("근사기") {
                            assert!(!roles.contains_key("근사기"));
                            checked[1] = true;
                        }
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected lambda progress"),
            }
        }
        assert_eq!(checked, [true, true]);
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
            direct.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>());
    }

    #[test]
    fn paused_shadowed_locals_keep_their_previous_integer_roles() {
        use ddonirang_core::platform::ResourceValue as Saved;
        let source = "실행:움직씨 := { 기존:바른수 := 7. 근사:셈수 := 7 셈수로. (참)이면 { 기존:셈수 := 9 셈수로. 근사:바른수 := 9. 기존 보여주기. 근사 보여주기. }. 기존 보여주기. 근사 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "shadowed-local-roles.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let mut checked = false;
        let mut result = None;
        for _ in 0..150 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    if context.local_body_scopes.last().is_some_and(|scope| {
                        scope.previous.get("기존").is_some_and(Option::is_some)
                            && scope.previous.get("근사").is_some_and(Option::is_some)
                    }) {
                        let bytes = context.encode_paused_lexical_scopes().unwrap();
                        let (mut frames, roles) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), 1, false, true).unwrap();
                        let Some(Saved::List(bodies)) = frames[0].get("bodies") else { panic!("bodies") };
                        let Some(Saved::List(fields)) = bodies.last() else { panic!("scope") };
                        let Saved::List(rows) = &fields[2] else { panic!("previous") };
                        let mut offset = 0;
                        let mut expected_positions = std::collections::BTreeSet::new();
                        for row in rows {
                            let Saved::List(pair) = row else { panic!("row") };
                            if pair[0] == Saved::String("기존".into()) { expected_positions.insert(offset); }
                            offset += pair[1].saved_small_integer_layout(None).0;
                        }
                        assert_eq!(roles[0].get("bodies"), Some(&expected_positions));
                        let untyped = encode_paused_locals_supply_for(&frames, false).unwrap();
                        let mut reopened = new_context();
                        assert!(matches!(reopened.restore_paused_lexical_scopes(&untyped, &Sha256::digest(&untyped).into()), Err(SnapshotFailure::CustodyConflict)));
                        let Some(Saved::List(bodies)) = frames[0].get_mut("bodies") else { panic!("bodies") };
                        let previous_index = match &bodies[bodies.len()-2] { Saved::List(fields) => fields[1].clone(), _ => panic!("scope") };
                        let Some(Saved::List(fields)) = bodies.last_mut() else { panic!("scope") };
                        fields[1] = previous_index;
                        let tampered = encode_paused_locals_with_positions(&frames, &roles, false).unwrap();
                        assert!(matches!(reopened.restore_paused_lexical_scopes(&tampered, &Sha256::digest(&tampered).into()), Err(SnapshotFailure::CustodyConflict)));
                        checked = true;
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected lexical progress"),
            }
        }
        assert!(checked, "the displaced values must cross an actual pause");
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        let outputs = context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["9.0", "9", "7", "7.0"]);
    }

    #[test]
    fn root_and_effect_frames_keep_declared_integer_roles() {
        let source = "근거값:바른수 := 7. (참)이면 { 바깥값:바른수 := 8. (참)이면 { 같은:셈수 := 7 셈수로. (근거값 + 바깥값) 보여주기. }. 바깥값 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "root-effect-integer-roles.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        context.root_program_active = true;
        *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        });
        let mut locals = ValueBindings::default();
        let (statement, setup) = program.program.root_stmts.split_last().unwrap();
        for item in setup { context.eval_root_stmt(&mut locals, item).unwrap(); }
        assert!(locals.contains_key("근거값"));
        let mut run = ExpressionRun::from_body(BodyJobs::root(statement));
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let mut checked_root = false;
        let mut checked_inner = false;
        let mut completed = false;
        for _ in 0..200 {
            match context.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {},
                ExpressionRunProgress::Paused => {
                    let frames = run.saved_frame_locals(&locals).unwrap();
                    let roles = run.frame_integer_positions(&frames, &context).unwrap();
                    if frames[0].contains_key("근거값") {
                        assert_eq!(roles[0].get("근거값"), Some(&std::collections::BTreeSet::from([0])));
                        checked_root = true;
                    }
                    if let Some(inner) = frames.iter().position(|frame| frame.contains_key("같은")) {
                        assert_eq!(roles[inner].get("근거값"), Some(&std::collections::BTreeSet::from([0])));
                        assert_eq!(roles[inner].get("바깥값"), Some(&std::collections::BTreeSet::from([0])));
                        assert!(!roles[inner].contains_key("같은"));
                        let bytes = run.encode_owned_frame_locals(&locals, &context, false).unwrap();
                        let hash = Sha256::digest(&bytes).into();
                        run.restore_owned_frame_locals(&mut locals, &bytes, &hash, &context).unwrap();
                        assert_eq!(run.encode_owned_frame_locals(&locals, &context, false).unwrap(), bytes);
                        checked_inner = true;
                    }
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                ExpressionRunProgress::BodyComplete(result) => {
                    assert!(matches!(result, Ok(FlowControl::Continue)));
                    completed = true;
                    break;
                }
                _ => panic!("expected root statement"),
            }
        }
        assert!(checked_root && checked_inner && completed);
        let outputs = context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["15", "8"]);
    }

    #[test]
    fn paused_output_history_preserves_composite_intentions_and_rejects_missing_rows() {
        use crate::output_display::{record_rational_overrides, CapturedExactNumber};
        use ddonirang_core::platform::ResourceValue as Saved;
        let source = "실행:움직씨 := { 0.5 보여주기. 차림[0.5,1/2] 보여주기. (차림[1/2,0.5],0.5) 보여주기. 9 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "display-history.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || EvalContext::new(&program, &world, &defaults, None, InputState::new(0,0), 0, 0, None);
        let mut original = new_context();
        original.eval_project_entry(seed).unwrap();
        assert!(matches!(&original.display_outputs[1].rational, Some(CapturedExactNumber::Composite(text)) if text == "차림[0.5, 1/2]"));
        let bytes = original.encode_paused_outputs().unwrap();
        let seal = Sha256::digest(&bytes).into();
        let mut reopened = new_context();
        reopened.restore_paused_outputs(&bytes, &seal).unwrap();
        assert_eq!(reopened.display_outputs, original.display_outputs);
        let (rows, values): (Vec<_>, Vec<_>) = reopened.display_outputs.iter().map(|row| (row.structured.clone(), row.rational.clone())).unzip();
        let mut human = BTreeMap::new();
        record_rational_overrides(&mut human, &rows, &values, true, |_| None);
        assert_eq!(human.get(&(0,1)).map(String::as_str), Some("0.5"));
        assert_eq!(human.get(&(0,2)).map(String::as_str), Some("차림[0.5, 1/2]"));
        assert_eq!(human.get(&(0,3)).map(String::as_str), Some("(차림[1/2, 0.5], 0.5)"));
        let frames = check_paused_locals_supply_for(&bytes, &seal, 1, false).unwrap();
        for fault in 0..7 {
            let mut forged = frames.clone();
            if fault == 0 {
                forged[0].remove("display_history");
            } else {
                let Saved::List(history) = forged[0].get_mut("display_history").unwrap() else { panic!("history") };
                if fault == 1 { history[0] = Saved::String("unknown".into()); }
                let Saved::List(entries) = &mut history[1] else { panic!("entries") };
                match fault {
                    2 => { entries.pop(); },
                    3 => { entries.push(entries[0].clone()); },
                    4 => { entries.swap(1, 2); },
                    5 => {
                        let Saved::List(fields) = &mut entries[1] else { panic!("row") };
                        fields[1] = Saved::None;
                    }
                    6 => {
                        let Saved::List(fields) = &mut entries[0] else { panic!("row") };
                        fields[1] = Saved::String("가짜".into());
                    }
                    _ => {},
                }
            }
            let corrupt = encode_paused_locals_supply_for(&forged, false).unwrap();
            assert!(reopened.restore_paused_outputs(&corrupt, &Sha256::digest(&corrupt).into()).is_err(), "fault {fault}");
            assert_eq!(reopened.encode_paused_outputs().unwrap(), bytes, "fault {fault} changed output");
        }
        let empty = new_context().encode_paused_outputs().unwrap();
        reopened.restore_paused_outputs(&empty, &Sha256::digest(&empty).into()).unwrap();
        assert!(reopened.display_outputs.is_empty());
    }
    #[test]
    fn root_seed_slice_resumes_staged_outputs_and_nested_calls() {
        use crate::unit_wire::resumable_complete_state::{
            check_paused_work_supply, encode_paused_work_supply, LiveSliceWorkBinding,
        };
        use sha2::{Digest, Sha256};

        let ordinary = "(7 / 3) 보여주기. ((왼쪽=11, 오른쪽=((남은=4) 내려가기)) 보탠합) 보여주기. 9 보여주기.";
        let hooked = format!("(시작)할때 {{ 5 보여주기. }}. (매마디)마다 {{ {ordinary} }}.");
        for (base, tick, hook) in [
            ("0", 0, false), ("1 / 0", 0, false),
            ("0", 0, true), ("1 / 0", 0, true), ("0", 1, true),
        ] {
            let body = if hook { hooked.as_str() } else { ordinary };
            let source = format!(
                "(남은:바른수) 내려가기:바른수:셈씨 := {{ \
                   (남은 > 0)이면 {{ 내려가기 <- 남은 + ((남은=(남은 - 1)) 내려가기). }} \
                   아니면 {{ 내려가기 <- {base}. }}. }}. \
                 (왼쪽:바른수, 오른쪽:바른수) 보탠합:바른수:셈씨 := {{ 보탠합 <- 왼쪽 + 오른쪽. }}. \
                 실행:움직씨 := {{ {body} }}."
            );
            let program = DdnProgram::from_v25_source(&source, "root-seed-slice.ddn").unwrap();
            let execution: [u8; 32] = Sha256::digest(source.as_bytes()).into();
            let parent: [u8; 32] = Sha256::digest(b"root-seed-slice test parent").into();
            let seed = program.functions.get("실행").unwrap();
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let new_context = || {
                let mut ctx = EvalContext::new(
                    &program, &world, &defaults, None, InputState::new(0, 0), 0, tick, None,
                );
                ctx.project_entry_seed = Some(seed);
                *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 5,
                    ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                ctx
            };
            let mut continuous = new_context();
            let whole = continuous.eval_project_entry(seed).map_err(|error| error.to_string());
            assert_eq!(whole.is_ok(), base == "0");
            let start_output = usize::from(hook && tick == 0);
            assert_eq!(continuous.display_outputs.len(), start_output + if base == "0" { 3 } else { 1 });
            let mut sliced = new_context();
            let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
            let EnteredSeedBody::Open(body) = sliced.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
                panic!("execution entry has a body");
            };
            let mut run = ExpressionRun::from_seed(body);
            let mut locals = ValueBindings::default();
            let mut paused_with_output = false;
            let mut paused_inside_call = false;
            let mut result = None;
            for _ in 0..300 {
                match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Advanced => {}
                    ExpressionRunProgress::Paused => {
                        paused_with_output |= sliced.display_outputs.len() == start_output + 1;
                        if !paused_inside_call && run.stack.len() > 2 {
                            let depth = run.stack.iter()
                                .filter(|activation| matches!(activation.body, ActiveBody::Seed(_)))
                                .count() as u64;
                            let local_bytes = run.encode_frame_locals(&locals).unwrap();
                            let locals_sha256 = Sha256::digest(&local_bytes).into();
                            // Product frame storage must preserve concrete integer roles through
                            // nested recursive frames, even when names and bits coincide.
                            for ordinary in [false, true] {
                                let owned_bytes = run.encode_owned_frame_locals(&locals, &sliced, ordinary).unwrap();
                                let owned_hash = Sha256::digest(&owned_bytes).into();
                                let (_, roles) = check_paused_locals_positions(&owned_bytes, &owned_hash,
                                    run.stack.len() + 1, ordinary, true).unwrap();
                                assert!(roles.iter().filter(|frame| frame.contains_key("남은")).count() >= 2);
                                assert!(check_paused_locals_supply_for(&owned_bytes, &owned_hash,
                                    run.stack.len() + 1, ordinary).is_err());
                                if !ordinary {
                                    run.restore_owned_frame_locals(&mut locals, &owned_bytes, &owned_hash, &sliced).unwrap();
                                    assert_eq!(run.encode_owned_frame_locals(&locals, &sliced, ordinary).unwrap(), owned_bytes);
                                    assert!(run.restore_owned_frame_locals(&mut locals, &local_bytes, &locals_sha256, &sliced).is_err());
                                    assert_eq!(run.encode_owned_frame_locals(&locals, &sliced, ordinary).unwrap(), owned_bytes);
                                }
                            }
                            let output_bytes = sliced.encode_paused_outputs().unwrap();
                            let outputs_sha256 = Sha256::digest(&output_bytes).into();
                            let operand_bytes = run.encode_pending_operands(&mut sliced.flow_stack, true).unwrap();
                            let operands_sha256 = Sha256::digest(&operand_bytes).into();
                            let staged_bytes = sliced.encode_staged_resources().unwrap();
                            let staged_sha256 = Sha256::digest(&staged_bytes).into();
                            sliced.declare_const("검증붙박이");
                            let scope_bytes = sliced.encode_paused_lexical_scopes().unwrap();
                            let lexical_sha256 = Sha256::digest(&scope_bytes).into();
                            let (meter, restored) = {
                                let control = run.control_position().unwrap();
                                assert!(control.activations.iter().any(|frame| frame.return_to.is_some()));
                                let position_sha256 = Sha256::digest(&serde_json::to_vec(&control).unwrap()).into();
                                let binding = LiveSliceWorkBinding {
                                    execution: &execution, parent: &parent, position_sha256: &position_sha256,
                                    locals_sha256: &locals_sha256, outputs_sha256: &outputs_sha256, operands_sha256: &operands_sha256,
                                    staged_sha256: &staged_sha256, lexical_sha256: &lexical_sha256,
                                    rd206_resource_capability: false,
                                    slice_limits_enforced: false,
                                };
                                let meter = sliced.work_cost.borrow();
                                let bytes = encode_paused_work_supply(binding, &meter, &budget).unwrap();
                                let seal = Sha256::digest(&bytes).into();
                                let mut moved = control;
                                moved.activations.swap(0, 1);
                                let wrong_position = Sha256::digest(&serde_json::to_vec(&moved).unwrap()).into();
                                assert!(check_paused_work_supply(
                                    &bytes, &seal, LiveSliceWorkBinding { position_sha256: &wrong_position, ..binding },
                                    meter.receipt().limits, depth,
                                ).is_err());
                                check_paused_work_supply(&bytes, &seal, binding, meter.receipt().limits, depth).unwrap()
                            };
                            let mut altered = local_bytes.clone();
                            *altered.last_mut().unwrap() ^= 1;
                            assert!(matches!(run.restore_frame_locals(&mut locals, &altered, &locals_sha256, PausedViewSource::default()),
                                Err(SnapshotFailure::SnapshotHashMismatch)));
                            assert_eq!(run.encode_frame_locals(&locals).unwrap(), local_bytes);
                            locals = ValueBindings::default();
                            for frame in &mut run.stack {
                                *frame.body.parts().0 = ValueBindings::default();
                            }
                            run.restore_frame_locals(&mut locals, &local_bytes, &locals_sha256, PausedViewSource::default()).unwrap();
                            assert_eq!(run.encode_frame_locals(&locals).unwrap(), local_bytes);
                            assert!(sliced.display_outputs.iter().any(|row| row.rational.is_some()));
                            let mut altered = output_bytes.clone();
                            *altered.last_mut().unwrap() ^= 1;
                            assert!(matches!(sliced.restore_paused_outputs(&altered, &outputs_sha256),
                                Err(SnapshotFailure::SnapshotHashMismatch)));
                            assert_eq!(sliced.encode_paused_outputs().unwrap(), output_bytes);
                            sliced.display_outputs.clear();
                            sliced.resources.discard("output_log");
                            sliced.restore_paused_outputs(&output_bytes, &outputs_sha256).unwrap();
                            assert_eq!(sliced.encode_paused_outputs().unwrap(), output_bytes);
                            let mut altered = operand_bytes.clone();
                            *altered.last_mut().unwrap() ^= 1;
                            assert!(matches!(run.restore_pending_operands(&mut sliced.flow_stack, &altered, &operands_sha256, true, PausedViewSource::default()),
                                Err(SnapshotFailure::SnapshotHashMismatch)));
                            assert_eq!(run.encode_pending_operands(&mut sliced.flow_stack, true).unwrap(), operand_bytes);
                            let mut infix = false;
                            let mut call = false;
                            for (key, value) in run.operand_slots(&mut sliced.flow_stack, true).unwrap().into_iter().flatten() {
                                infix |= key.contains("/infix/");
                                call |= key.contains("/call/");
                                *value = Value::None;
                            }
                            assert!(infix && call);
                            run.restore_pending_operands(&mut sliced.flow_stack, &operand_bytes, &operands_sha256, true, PausedViewSource::default()).unwrap();
                            assert_eq!(run.encode_pending_operands(&mut sliced.flow_stack, true).unwrap(), operand_bytes);
                            assert!(!sliced.patch_ops.is_empty());
                            let mut altered = staged_bytes.clone();
                            *altered.last_mut().unwrap() ^= 1;
                            assert!(matches!(sliced.restore_staged_resources(&altered, &staged_sha256),
                                Err(SnapshotFailure::SnapshotHashMismatch)));
                            assert_eq!(sliced.encode_staged_resources().unwrap(), staged_bytes);
                            sliced.resources = ValueBindings::default();
                            sliced.patch_ops.clear();
                            sliced.restore_staged_resources(&staged_bytes, &staged_sha256).unwrap();
                            assert_eq!(sliced.encode_staged_resources().unwrap(), staged_bytes);
                            let visible = sliced.visible_binding_type("남은").cloned().unwrap();
                            let mut altered = scope_bytes.clone();
                            *altered.last_mut().unwrap() ^= 1;
                            assert!(matches!(sliced.restore_paused_lexical_scopes(&altered, &lexical_sha256),
                                Err(SnapshotFailure::SnapshotHashMismatch)));
                            assert_eq!(sliced.encode_paused_lexical_scopes().unwrap(), scope_bytes);
                            sliced.const_scopes.clear();
                            sliced.binding_type_scopes.clear();
                            sliced.local_body_scopes.clear();
                            sliced.root_binding_types.clear();
                            sliced.sum_pattern_bindings.clear();
                            sliced.restore_paused_lexical_scopes(&scope_bytes, &lexical_sha256).unwrap();
                            assert_eq!(sliced.visible_binding_type("남은"), Some(&visible));
                            assert!(sliced.const_scopes.last().unwrap().contains("검증붙박이"));
                            assert_eq!(sliced.encode_paused_lexical_scopes().unwrap(), scope_bytes);
                            *sliced.work_cost.borrow_mut() = meter;
                            budget = restored;
                            paused_inside_call = true;
                        }
                        budget.renew(&sliced.work_cost.borrow());
                    }
                    ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                    ExpressionRunProgress::Complete(value) => {
                        result = Some(value.map_err(|error| error.to_string()));
                        break;
                    }
                }
            }
            assert_eq!(result.expect("the entry must terminate"), whole);
            assert!(paused_with_output && paused_inside_call);
            assert!(run.stack.is_empty());
            assert_eq!(sliced.start_occurrences, hook.then_some(start_output as u64));
            assert_eq!(sliced.start_occurrences, continuous.start_occurrences);
            assert_eq!(sliced.work_cost.borrow().receipt(), continuous.work_cost.borrow().receipt());
            assert_eq!(sliced.display_outputs, continuous.display_outputs);
            assert_eq!(sliced.resources.get("output_log"), continuous.resources.get("output_log"));
            assert_eq!(sliced.patch_ops, continuous.patch_ops);
            assert_eq!(
                serde_json::to_value(sliced.display_outputs.iter().map(|row| &row.structured).collect::<Vec<_>>()).unwrap(),
                serde_json::to_value(continuous.display_outputs.iter().map(|row| &row.structured).collect::<Vec<_>>()).unwrap(),
            );
            assert_eq!(sliced.work_cost.borrow().receipt().counters.committed_madi, 0);
        }
    }

    #[test]
    fn sealed_seed_returns_to_its_caller_after_the_old_context_is_dropped() {
        let text = r#"
            (값:바른수) 보태기:바른수:셈씨 := { 보태기 <- 값 + 1. 보태기 <- 값 + 3. }.
            실행:움직씨 := { (5 + ((값=3) 보태기)) 보여주기. }.
        "#;
        let make_program = || DdnProgram::from_v25_source(text, "fresh-seed-resume.ddn").unwrap();
        fn call(program: &DdnProgram) -> &Expr {
            let [ddonirang_lang::Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
                else { panic!("expected show"); };
            expr
        }
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let limits = crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 1,
            ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        };
        let execution = [23; 32];
        let parent = [29; 32];
        let (bytes, seal) = {
            let program = make_program();
            let mut old = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *old.work_cost.borrow_mut() = WorkCostMeter::new(limits);
            let mut locals = ValueBindings::default();
            let mut run = ExpressionRun::new(call(&program));
            let budget = WorkSliceBudget::begin(&old.work_cost.borrow());
            let identity = old.live_evaluator_identity(&execution);
            let mut sealed = None;
            for _ in 0..120 {
                match old.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Paused => {
                        let assigned = old.result_place_frames.last().and_then(|frame| frame.place.value());
                        if matches!(run.work, Some(ExpressionWork::Body(BodyInput::Start)))
                            && assigned == Some(&Value::Fixed64(Fixed64::from_i64(4)))
                        {
                            let receipt = old.work_cost.borrow().receipt();
                            assert_eq!(receipt.counters.call_depth_current, 1);
                            let admission = LiveSliceAdmission {
                                execution: &identity, parent: &parent, limits, depth: 1,
                                rd206_resource_capability: receipt.rd206_resource_capability,
                                slice_limits_enforced: receipt.slice_limits_enforced,
                            };
                            let supply = old.capture_paused_evaluation(&locals, &mut run, &budget, admission).unwrap();
                            let bytes = encode_live_slice_payload(supply.parts(), &supply.work).unwrap();
                            let seal: [u8; 32] = Sha256::digest(&bytes).into();
                            sealed = Some((bytes, seal));
                            break;
                        }
                        budget.renew(&old.work_cost.borrow());
                    }
                    ExpressionRunProgress::Advanced => {}
                    _ => panic!("call completed before its result slot could be captured"),
                }
            }
            sealed.expect("stopped with an open result slot")
        };
        let program = make_program();
        let source = super::super::slice_source::SliceSource::new(&program.program);
        let mut fresh = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        let identity = fresh.live_evaluator_identity(&execution);
        let admission = LiveSliceAdmission {
            execution: &identity, parent: &parent, limits, depth: 1,
            rd206_resource_capability: WorkCostMeter::new(limits).receipt().rd206_resource_capability,
            slice_limits_enforced: false,
        };
        let (parts, digests, meter, _) = check_live_slice_payload(&bytes, &seal, admission).unwrap();
        let (position, complete, flow_depth, rollback, results, calls, _): PausedEvaluationPosition =
            serde_json::from_slice(parts.position).unwrap();
        assert!(complete && rollback.is_none());
        let mut calls = fresh.decode_invocations(calls.unwrap(), &position.frame_binding_floors()).unwrap();
        assert_eq!(calls.places[0].place.value(), Some(&Value::Fixed64(Fixed64::from_i64(4))));
        let (mut run, flow) = position.resolve_cursors(&source).unwrap()
            .rebuild_run(position.current_jobs, flow_depth, parts.operands, &digests.operands, None, Some(&mut calls), None, Vec::new(), &program, PausedViewSource::default()).unwrap();
        let mut locals = ValueBindings::default();
        fresh.restore_paused_evaluation_state(&mut locals, &mut run, parts, &digests).unwrap();
        fresh.flow_stack = flow;
        fresh.result_emissions = crate::replay_evidence::StagedResultEmissionsV1::decode_paused(&results.unwrap()).unwrap();
        calls.install(&mut fresh);
        *fresh.work_cost.borrow_mut() = meter;
        assert_eq!(fresh.current_seed_name.as_deref(), Some("보태기"));
        let resumed = fresh.complete_expression_run(&mut locals, run).unwrap();
        assert!(fresh.result_place_frames.is_empty());
        assert!(fresh.current_seed_name.is_none());

        let mut direct = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *direct.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let expected = direct.complete_expression_run(&mut ValueBindings::default(), ExpressionRun::new(call(&program))).unwrap();
        assert_eq!(resumed, expected);
        assert_eq!(resumed, Value::Fixed64(Fixed64::from_i64(11)));
        assert_eq!(fresh.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
    }

    #[test]
    fn sealed_root_body_resumes_a_foreach_after_its_evaluator_is_dropped() {
        let text = r#"실행:움직씨 := {
            항목:바른수 := 99.
            (항목) 차림[2, 3, 4]에 대해 { 항목 보여주기. }.
            항목 보여주기.
        }."#;
        let make_program = || DdnProgram::from_v25_source(text, "fresh-body-resume.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let limits = crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 1,
            ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        };
        let execution = [13; 32];
        let parent = [19; 32];
        let pause = {
            let program = make_program();
            let mut old = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *old.work_cost.borrow_mut() = WorkCostMeter::new(limits);
            old.rng_state = 199;
            old.input_reads.borrow_mut().insert("시험 입력".into());
            let mut locals = ValueBindings::default();
            let mut run = ExpressionRun::from_body(BodyJobs::new(program.functions["실행"].body.as_ref().unwrap()));
            let budget = WorkSliceBudget::begin(&old.work_cost.borrow());
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            let mut sealed = None;
            for _ in 0..120 {
                match old.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                    HostEvaluationStep::SealedPause(pause) => {
                        let suspended_loop = run.root_body.as_ref().and_then(BodyJobs::rollback_frames)
                            .is_some_and(|frames| frames.scheduled.is_some() || frames.branches.iter().any(Option::is_some));
                        if old.display_outputs.len() == 1 && suspended_loop {
                            sealed = Some(pause);
                            break;
                        }
                        budget.renew(&old.work_cost.borrow());
                    }
                    HostEvaluationStep::RetainedPause => budget.renew(&old.work_cost.borrow()),
                    HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                    _ => panic!("body completed before a pause inside the loop"),
                }
            }
            sealed.expect("host received a pause after the first item")
        };

        let program = make_program();
        let mut fresh = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *fresh.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        assert!(fresh.open_host_evaluation(&pause, &execution, &[17; 32]).is_err());
        let (mut run, mut locals, meter, _, _) = fresh.open_host_evaluation(&pause, &execution, &parent).unwrap();
        assert_eq!(fresh.rng_state, 199);
        assert!(fresh.input_reads.borrow().contains("시험 입력"));
        *fresh.work_cost.borrow_mut() = meter;
        assert_eq!(fresh.display_outputs[0].structured.text, "2");
        loop {
            match fresh.advance_expression_run(&mut locals, &mut run, None) {
                ExpressionRunProgress::Advanced => {}
                ExpressionRunProgress::BodyComplete(result) => { result.unwrap(); break; }
                _ => panic!("expected root body completion"),
            }
        }

        let mut direct = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *direct.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let mut original_locals = ValueBindings::default();
        direct.run_statement_body(&mut original_locals, BodyJobs::new(program.functions["실행"].body.as_ref().unwrap())).unwrap();
        assert_eq!(fresh.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(), ["2", "3", "4", "99"]);
        assert_eq!(fresh.display_outputs, direct.display_outputs);
        assert_eq!(fresh.result_emissions.encode_paused(), direct.result_emissions.encode_paused());
        assert_eq!(locals.get("항목"), original_locals.get("항목"));
        assert_eq!(fresh.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
    }

    #[test]
    fn sealed_integer_product_resumes_after_the_evaluator_is_dropped() {
        check_sealed_product("실행:움직씨 := { (2147483648 * 2147483648) 보여주기. }.", false);
    }

    #[test]
    fn sealed_unit_power_resumes_after_the_evaluator_is_dropped() {
        check_sealed_product("실행:움직씨 := { (2@m ^ 5) 보여주기. }.", true);
        check_sealed_product("실행:움직씨 := { (2@m/m ^ 2) 보여주기. }.", true);
        check_sealed_product("실행:움직씨 := { (2@m/m ^ 3) 보여주기. }.", true);
    }

    fn check_sealed_product(text: &str, unit_power: bool) {
        let make_program = || DdnProgram::from_v25_source(text, "exact-product-resume.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let limits = crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 8, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        };
        let execution = [1; 32];
        let parent = [2; 32];
        let (bytes, seal) = {
            let program = make_program();
            let [Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
                else { panic!("expected show"); };
            let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(limits);
            let mut run = ExpressionRun::new(expr);
            let mut locals = ValueBindings::default();
            let budget = WorkSliceBudget::begin(&context.work_cost.borrow());
            let mut captured = None;
            for _ in 0..32 {
                match context.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Paused => {
                        let in_product = match &run.work {
                            Some(ExpressionWork::Expression(ExpressionInput::IntegerProduct { product, .. })) =>
                                !unit_power && product.cursor.work() > 0,
                            Some(ExpressionWork::Expression(ExpressionInput::RationalProduct { product, .. })) =>
                                unit_power && product.power.is_some() && product.cursor.work() > 0,
                            _ => false,
                        };
                        if in_product {
                            let identity = context.live_evaluator_identity(&execution);
                            let receipt = context.work_cost.borrow().receipt();
                            let admission = LiveSliceAdmission { execution: &identity, parent: &parent, limits, depth: 0,
                                rd206_resource_capability: receipt.rd206_resource_capability, slice_limits_enforced: receipt.slice_limits_enforced };
                            let supply = context.capture_paused_evaluation(&locals, &mut run, &budget, admission).unwrap();
                            let bytes = encode_live_slice_payload(supply.parts(), &supply.work).unwrap();
                            let seal: [u8; 32] = Sha256::digest(&bytes).into();
                            captured = Some((bytes, seal));
                            break;
                        }
                        budget.renew(&context.work_cost.borrow());
                    }
                    ExpressionRunProgress::Advanced => {},
                    _ => panic!("expected a paused exact product"),
                }
            }
            captured.expect("product continuation")
        };
        let program = make_program();
        let source = super::super::slice_source::SliceSource::new(&program.program);
        let mut fresh = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *fresh.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let identity = fresh.live_evaluator_identity(&execution);
        let receipt = fresh.work_cost.borrow().receipt();
        let admission = LiveSliceAdmission { execution: &identity, parent: &parent, limits, depth: 0,
            rd206_resource_capability: receipt.rd206_resource_capability, slice_limits_enforced: receipt.slice_limits_enforced };
        let (parts, digests, meter, _) = check_live_slice_payload(&bytes, &seal, admission).unwrap();
        let (position, complete_operands, flow_depth, rollback, _, _, _): PausedEvaluationPosition = serde_json::from_slice(parts.position).unwrap();
        assert!(complete_operands);
        if unit_power {
            let NextEvaluation::RationalProduct { expression, intent, checkpoint, power: Some(power) } = &position.next
                else { panic!("expected unit power continuation"); };
            let mut changed = power.clone();
            changed.remaining += 1;
            assert!(ExactRationalProduct::resume(*expression, *intent, checkpoint, &Some(changed)).is_none());
            let mut limited = ExactRationalProduct::resume(*expression, *intent, checkpoint, &Some(power.clone())).unwrap();
            limited.power.as_mut().unwrap().completed_work =
                crate::work_cost::StandardResourceLimitsV1::CANDIDATE.slice_work_cost;
            let before = fresh.work_cost.borrow().receipt().counters;
            assert!(fresh.resume_rational_product(&mut limited, None).is_err());
            assert_eq!(fresh.work_cost.borrow().receipt().counters, before);
        } else {
            assert!(matches!(&position.next, NextEvaluation::IntegerProduct { .. }));
        }
        let rollback = rollback.map(|frames| frames.try_map(|frame| fresh.decode_rollback_frame(frame, position.root_binding_floor))).transpose().unwrap();
        let (mut run, flow) = position.resolve_cursors(&source).unwrap().rebuild_run(position.current_jobs, flow_depth,
            parts.operands, &digests.operands, rollback, None, None, Vec::new(), &program, PausedViewSource::default()).unwrap();
        let mut locals = ValueBindings::default();
        fresh.restore_paused_evaluation_state(&mut locals, &mut run, parts, &digests).unwrap();
        fresh.flow_stack = flow;
        *fresh.work_cost.borrow_mut() = meter;
        let resumed = fresh.complete_expression_run(&mut locals, run).unwrap();
        let [Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
            else { panic!("expected show"); };
        let mut reference = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *reference.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let direct = reference.eval_expression_jobs(&mut ValueBindings::default(), expr).unwrap();
        if unit_power {
            if text.contains("m/m") {
                let Value::Rational(value) = &resumed else { panic!("expected dimensionless rational"); };
                let expected = if text.contains("^ 2") { 4 } else { 8 };
                assert_eq!(value.ratio(), &BigRational::from_integer(BigInt::from(expected)));
            } else {
                let Value::ExactUnit(value) = &resumed else { panic!("expected quantity"); };
                assert_eq!(value.canonical_text(), "32@m^5");
            }
        } else {
            assert_eq!(super::super::numeric_values::bigint_from_value(&resumed).unwrap(), BigInt::from(4611686018427387904i64));
        }
        assert_eq!(resumed, direct);
        assert_eq!(fresh.work_cost.borrow().receipt().counters, reference.work_cost.borrow().receipt().counters);
    }

    #[test]
    fn sealed_expression_resumes_in_a_fresh_context_after_drop() {
        let text = "실행:움직씨 := { (((2 + 3) * 2) 셈수로) 보여주기. }.";
        let make_program = || DdnProgram::from_v25_source(text, "fresh-resume.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let limits = crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 4,
            ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        };
        let execution = [1; 32];
        let parent = [2; 32];
        let make_locals = || ValueBindings::from(HashMap::from([
            ("보관".into(), Value::String("봉인된 지역값".into())),
        ]));

        let (bytes, seal) = {
            let program = make_program();
            let [ddonirang_lang::Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
                else { panic!("expected show"); };
            let mut old = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *old.work_cost.borrow_mut() = WorkCostMeter::new(limits);
            let mut locals = make_locals();
            let mut run = ExpressionRun::new(expr);
            let budget = WorkSliceBudget::begin(&old.work_cost.borrow());
            assert!(matches!(old.advance_expression_run(&mut locals, &mut run, Some(&budget)),
                ExpressionRunProgress::Paused));
            assert!(run.jobs.pending.iter().any(|job| matches!(job, PendingExpression::Right { .. })));
            let identity = old.live_evaluator_identity(&execution);
            let receipt = old.work_cost.borrow().receipt();
            let admission = LiveSliceAdmission {
                execution: &identity, parent: &parent, limits, depth: 0,
                rd206_resource_capability: receipt.rd206_resource_capability,
                slice_limits_enforced: receipt.slice_limits_enforced,
            };
            let supply = old.capture_paused_evaluation(&locals, &mut run, &budget, admission).unwrap();
            let bytes = encode_live_slice_payload(supply.parts(), &supply.work).unwrap();
            let seal: [u8; 32] = Sha256::digest(&bytes).into();
            (bytes, seal)
        };

        let program = make_program();
        let source = super::super::slice_source::SliceSource::new(&program.program);
        let mut fresh = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *fresh.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let identity = fresh.live_evaluator_identity(&execution);
        let receipt = fresh.work_cost.borrow().receipt();
        let admission = LiveSliceAdmission {
            execution: &identity, parent: &parent, limits, depth: 0,
            rd206_resource_capability: receipt.rd206_resource_capability,
            slice_limits_enforced: receipt.slice_limits_enforced,
        };
        assert!(check_live_slice_payload(&bytes, &seal, LiveSliceAdmission { parent: &[3; 32], ..admission }).is_err());
        let (parts, digests, meter, _) = check_live_slice_payload(&bytes, &seal, admission).unwrap();
        let (position, complete_operands, flow_depth, rollback, _, _, _): PausedEvaluationPosition =
            serde_json::from_slice(parts.position).unwrap();
        let rollback = rollback.map(|frames| frames.try_map(|frame| fresh.decode_rollback_frame(frame, position.root_binding_floor))).transpose().unwrap();
        assert!(complete_operands);
        let (mut run, flow) = position.resolve_cursors(&source).unwrap()
            .rebuild_run(position.current_jobs, flow_depth, parts.operands, &digests.operands, rollback, None, None, Vec::new(), &program, PausedViewSource::default()).unwrap();
        let mut locals = ValueBindings::default();
        fresh.restore_paused_evaluation_state(&mut locals, &mut run, parts, &digests).unwrap();
        fresh.flow_stack = flow;
        *fresh.work_cost.borrow_mut() = meter;
        assert_eq!(locals.get("보관"), Some(&Value::String("봉인된 지역값".into())));
        let resumed = fresh.complete_expression_run(&mut locals, run).unwrap();

        let mut reference = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *reference.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let [ddonirang_lang::Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
            else { panic!("expected show"); };
        let direct = reference.complete_expression_run(&mut make_locals(), ExpressionRun::new(expr)).unwrap();
        assert_eq!(resumed, direct);
        assert_eq!(fresh.work_cost.borrow().receipt(), reference.work_cost.borrow().receipt());
    }

    #[test]
    /// `(조건)이면 값1 아니면 값2`: a pause while the condition or the chosen
    /// side is being worked out is handed to a fresh evaluator and gives the
    /// same answer and the same work receipt as an unbroken run.
    fn a_value_choice_paused_in_its_condition_or_chosen_side_resumes_after_drop() {
        let (mut in_condition, mut in_chosen_side) = (false, false);
        let (mut value_body, mut resumed_runs) = (0, 0);
        // One unit of work a slice: the run is stopped at its first, second, … pause.
        let slice_work_cost = 1;
        for pauses in 1..=80 {
        let text = "실행:움직씨 := { ((((1 + 1) * 2) == (2 + 2))이면 (((2 + 3) * 2) + 1) 아니면 (((7 + 1) * 3) + 1)) 보여주기. }.";
        let make_program = || DdnProgram::from_v25_source(text, "fresh-resume.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let limits = crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost,
            ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        };
        let execution = [1; 32];
        let parent = [2; 32];
        let make_locals = || ValueBindings::from(HashMap::from([
            ("보관".into(), Value::String("봉인된 지역값".into())),
        ]));

        let (bytes, seal, waiting_condition, waiting_side) = {
            let program = make_program();
            let [ddonirang_lang::Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
                else { panic!("expected show"); };
            let mut old = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *old.work_cost.borrow_mut() = WorkCostMeter::new(limits);
            let mut locals = make_locals();
            let mut run = ExpressionRun::new(expr);
            let mut budget = WorkSliceBudget::begin(&old.work_cost.borrow());
            let mut finished = false;
            for pause in 0..pauses {
                if pause > 0 { budget = WorkSliceBudget::begin(&old.work_cost.borrow()); }
                if !matches!(old.advance_expression_run(&mut locals, &mut run, Some(&budget)), ExpressionRunProgress::Paused) { finished = true; break; }
            }
            if finished { break; }
            let waiting_condition = run.jobs.pending.iter().any(|job| matches!(job, PendingExpression::ChoiceCondition { .. }));
            let waiting_side = run.jobs.pending.iter().any(|job| matches!(job, PendingExpression::ChoiceValue { .. }));
            if !(waiting_condition || waiting_side) { continue; }
            let identity = old.live_evaluator_identity(&execution);
            let receipt = old.work_cost.borrow().receipt();
            let admission = LiveSliceAdmission {
                execution: &identity, parent: &parent, limits, depth: 0,
                rd206_resource_capability: receipt.rd206_resource_capability,
                slice_limits_enforced: receipt.slice_limits_enforced,
            };
            let supply = old.capture_paused_evaluation(&locals, &mut run, &budget, admission).unwrap();
            let bytes = encode_live_slice_payload(supply.parts(), &supply.work).unwrap();
            let seal: [u8; 32] = Sha256::digest(&bytes).into();
            (bytes, seal, waiting_condition, waiting_side)
        };

        let program = make_program();
        let source = super::super::slice_source::SliceSource::new(&program.program);
        let mut fresh = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *fresh.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let identity = fresh.live_evaluator_identity(&execution);
        let receipt = fresh.work_cost.borrow().receipt();
        let admission = LiveSliceAdmission {
            execution: &identity, parent: &parent, limits, depth: 0,
            rd206_resource_capability: receipt.rd206_resource_capability,
            slice_limits_enforced: receipt.slice_limits_enforced,
        };
        assert!(check_live_slice_payload(&bytes, &seal, LiveSliceAdmission { parent: &[3; 32], ..admission }).is_err());
        let (parts, digests, meter, _) = check_live_slice_payload(&bytes, &seal, admission).unwrap();
        let (position, complete_operands, flow_depth, rollback, _, _, _): PausedEvaluationPosition =
            serde_json::from_slice(parts.position).unwrap();
        let rollback = rollback.map(|frames| frames.try_map(|frame| fresh.decode_rollback_frame(frame, position.root_binding_floor))).transpose().unwrap();
        assert!(complete_operands);
        let rebound = position.resolve_cursors(&source).unwrap();
        // A pause inside the condition's own value body needs the body frames,
        // which this small harness does not carry; `paused_value_body` tests own that.
        if matches!(rebound.next, ReboundNext::ValueBody { .. }) { value_body += 1; continue; }
        let (mut run, flow) = match rebound
            .rebuild_run(position.current_jobs, flow_depth, parts.operands, &digests.operands, rollback, None, None, Vec::new(), &program, PausedViewSource::default()) {
            Ok(rebuilt) => rebuilt,
            Err(SnapshotFailure::UnsupportedDurability) => { value_body += 1; continue; }
            Err(error) => panic!("{pauses}: {error:?}"),
        };
        let mut locals = ValueBindings::default();
        fresh.restore_paused_evaluation_state(&mut locals, &mut run, parts, &digests).unwrap();
        fresh.flow_stack = flow;
        *fresh.work_cost.borrow_mut() = meter;
        assert_eq!(locals.get("보관"), Some(&Value::String("봉인된 지역값".into())));
        let resumed = fresh.complete_expression_run(&mut locals, run).unwrap();

        let mut reference = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
        *reference.work_cost.borrow_mut() = WorkCostMeter::new(limits);
        let [ddonirang_lang::Stmt::Show { expr, .. }] = program.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
            else { panic!("expected show"); };
        let direct = reference.complete_expression_run(&mut make_locals(), ExpressionRun::new(expr)).unwrap();
        assert_eq!(resumed, direct);
        assert_eq!(fresh.work_cost.borrow().receipt(), reference.work_cost.borrow().receipt());
        resumed_runs += 1;
        in_condition |= waiting_condition;
        in_chosen_side |= waiting_side;
        }
        assert!(in_condition && in_chosen_side, "조건에서 멈춤 {in_condition}, 고른 쪽에서 멈춤 {in_chosen_side}, 이은 횟수 {resumed_runs}, 값 몸에서 멈춤 {value_body}");
        assert!(resumed_runs >= 8, "이은 횟수 {resumed_runs}, 값 몸에서 멈춰 건너뜀 {value_body}");
    }

    #[test]
    fn paused_expression_children_keep_solved_integer_roles() {
        let source = "(값:바른수) 보태기:바른수:셈씨 := { 보태기 <- 값 + 1. }. (앞:바른수, 뒤:바른수) 합산값:바른수:셈씨 := { 합산값 <- 앞 + 뒤. }. 포장씨:고름씨 := { $값(앞:바른수, 뒤:바른수). }. (앞:바른수, 뒤:바른수) 포장값:묶음씨 := {}. 실행:움직씨 := { (7 + ((값=3) 보태기)) 보여주기. ((앞=7, 뒤=((값=3) 보태기)) 합산값) 보여주기. 차림[7, ((값=3) 보태기)] 보여주기. 포장씨.$값(앞=7, 뒤=((값=3) 보태기)) 보여주기. ((앞=7, 뒤=((값=3) 보태기)) 포장값) 보여주기. 자료:(바른수)차림 := 차림[7,8,9]. 자료[((값=1) 보태기)] 보여주기. 씨앗값:바른수 := 7. 난수값 := (흐름=((값=3) 보태기), 씨앗=씨앗값, 예산=((값=99) 보태기)) 결정난수.만들기. }.";
        let program = DdnProgram::from_v25_source(source, "operand-source-roles.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let index = super::super::slice_source::SliceSource::new(&program.program);
        let mut checked = std::collections::BTreeSet::new();
        let mut result = None;
        for _ in 0..450 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let position = run.control_position().unwrap();
                    let mut rebound = position.resolve_cursors(&index).unwrap();
                    let frame_count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let bytes = run.encode_pending_operands_for(&mut context.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let (frames, roles) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), frame_count, false, true).unwrap();
                    if roles.iter().any(|frame| !frame.is_empty()) {
                        for key in roles.iter().flat_map(|frame| frame.keys()) {
                            for category in ["infix", "call", "aggregate", "sum", "product", "selection", "builtin"] {
                                if key.contains(&format!("/{category}/")) { checked.insert(category); }
                            }
                        }
                        let omitted = encode_paused_locals_supply_for(&frames, false).unwrap();
                        assert!(matches!(run.restore_source_bound_operands(&mut context.flow_stack, &omitted, &Sha256::digest(&omitted).into(), &mut rebound,
                            PausedViewSource { program: Some(&program), ..PausedViewSource::default() }), Err(SnapshotFailure::CustodyConflict)));
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected operand progress"),
            }
        }
        assert_eq!(checked, std::collections::BTreeSet::from(["infix", "call", "aggregate", "sum", "product", "selection", "builtin"]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        let outputs = context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["11", "11", "차림[7, 4]", "포장씨.$값(뒤=4, 앞=7)", "(뒤: 4, 앞: 7)", "9"]);
    }

    #[test]
    fn paused_arithmetic_restores_a_sealed_left_value_and_expected_type() {
        let text = "실행:움직씨 := { (2 + 3) 보여주기. }.";
        let original = DdnProgram::from_v25_source(text, "infix-pause.ddn").unwrap();
        let rebuilt = DdnProgram::from_v25_source(text, "infix-pause.ddn").unwrap();
        let index = super::super::slice_source::SliceSource::new(&rebuilt.program);
        let [ddonirang_lang::Stmt::Show { expr, .. }] = original.functions["실행"].body.as_ref().unwrap().stmts.as_slice()
            else { panic!("expected show"); };
        let ExprKind::Infix { left, op, right } = &expr.kind else { panic!("expected addition"); };
        let operation = InfixOperation { expression: expr, left, operator: op, right };
        let mut run = ExpressionRun::new(right);
        let expected = TypeRef::Named("바른수".into());
        run.work = Some(ExpressionWork::Expression(ExpressionInput::Evaluate(right, Some(expected.clone()))));
        let left_value = Value::Fixed64(Fixed64::from_i64(2));
        run.jobs.pending.push(PendingExpression::Right { operation, left: left_value.clone(), producer: None });
        let wire = serde_json::to_vec(&run.control_position().unwrap()).unwrap();
        let position: EvaluationPosition = serde_json::from_slice(&wire).unwrap();
        let mut flow = [];
        let operands = run.encode_pending_operands(&mut flow, true).unwrap();
        let pending = &mut run.jobs.pending[0];
        *pending = PendingExpression::Right { operation, left: Value::None, producer: None };
        run.work = Some(ExpressionWork::Expression(ExpressionInput::Evaluate(left, None)));

        let missing = encode_paused_locals_supply(&[FrameLocalValues::new(), FrameLocalValues::new()]).unwrap();
        let mut rebound = position.resolve_cursors(&index).unwrap();
        assert_eq!(
            run.restore_source_bound_operands(&mut flow, &missing, &Sha256::digest(&missing).into(), &mut rebound, PausedViewSource::default()),
            Err(SnapshotFailure::CustodyConflict),
        );
        run.restore_source_bound_operands(&mut flow, &operands, &Sha256::digest(&operands).into(), &mut rebound, PausedViewSource::default()).unwrap();
        rebound.install(&mut run);

        let [PendingExpression::Right { operation, left, .. }] = run.jobs.pending.as_slice() else {
            panic!("expected right-side evaluation");
        };
        assert_eq!(left, &left_value);
        assert!(std::ptr::eq(operation.expression, index.expression(expr.id).unwrap()));
        let Some(ExpressionWork::Expression(ExpressionInput::Evaluate(next, kind))) = run.work else {
            panic!("expected next expression");
        };
        assert!(std::ptr::eq(next, index.expression(right.id).unwrap()));
        assert_eq!(kind, Some(expected));
    }

    #[test]
    fn pipe_passes_a_none_answer_and_skips_a_stage_without_an_answer() {
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        for (stages, expected) in [
            ("7 해서 (값표, \"빵\") 찾기", "3"),
            ("7 해서 (값표, \"떡\") 찾기", ""),
            ("7 해서 (값표, \"떡\") 찾기 해서 () 빈일", ""),
            ("7 해서 (값표, \"떡\") 찾기 해서 (값표, \"빵\") 찾기", "3"),
            ("7 해서 () 빈일", "7"),
            ("7 해서 () 아홉내다", "9"),
        ] {
            let stages = stages.replacen('7', "(() 일곱)", 1);
            let source = format!("일곱:바른수:셈씨 := {{ 일곱 <- 7. }}. 아홉내다:바른수:움직씨 := {{ 아홉내다 <- 9. }}. 빈일:움직씨 := {{ }}. 실행:움직씨 := {{ 값표 := (\"빵\", 3) 짝맞춤. ({stages}) 보여주기. }}.");
            let program = DdnProgram::from_v25_source(&source, "pipe-none.ddn").unwrap_or_else(|error| panic!("{stages}: {error}"));
            let seed = program.functions.get("실행").unwrap();
            let new_context = || {
                let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
                *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                context
            };
            let shown = |context: &EvalContext| context.display_outputs.iter()
                .map(|row| row.structured.text.clone()).collect::<Vec<_>>();
            let mut direct = new_context();
            direct.eval_project_entry(seed).unwrap_or_else(|error| panic!("{stages}: {}", error.to_string()));
            assert_eq!(shown(&direct), [expected], "{stages}");

            // The answer survives a save at every pause.
            let mut context = new_context();
            let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
            let mut run = ExpressionRun::from_seed(body);
            let mut locals = ValueBindings::default();
            let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
            let (execution, parent) = ([1; 32], [2; 32]);
            let (mut pauses, mut finished) = (0, false);
            for _ in 0..300 {
                let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
                match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                    HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {}
                    HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                        value.unwrap_or_else(|error| panic!("{stages}: {}", error.to_string()));
                        finished = true;
                        break;
                    }
                    HostEvaluationStep::SealedPause(pause) => {
                        pauses += 1;
                        let mut reopened = new_context();
                        let (next_run, next_locals, meter, _, _) = reopened.open_host_evaluation(&pause, &execution, &parent)
                            .unwrap_or_else(|error| panic!("{stages} pause {pauses}: {error:?}"));
                        *reopened.work_cost.borrow_mut() = meter;
                        run = next_run;
                        locals = next_locals;
                        context = reopened;
                        budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                    }
                    HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                    _ => panic!("unexpected pipe progress"),
                }
            }
            assert!(finished && pauses > 3, "{stages}: {pauses}");
            assert_eq!(shown(&context), [expected], "{stages}");
        }
    }

    #[test]
    fn paused_pipe_keeps_actual_nonempty_stage_source() {
        let source = "정수값:바른수:셈씨 := { 정수값 <- 7. }. 근사값:셈수:셈씨 := { 근사값 <- 9 셈수로. }. 빈일:움직씨 := { }. 실행:움직씨 := { ((() 근사값) 해서 (() 정수값) 해서 (() 빈일) 해서 (() 빈일)) 보여주기. ((() 정수값) 해서 (() 근사값) 해서 (() 빈일) 해서 (() 빈일)) 보여주기. }.";
        let program = DdnProgram::from_v25_source(source, "mixed-pipe-role.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let index = super::super::slice_source::SliceSource::new(&program.program);
        let mut checked_integer = false;
        let mut checked_approximate = false;
        let mut result = None;
        for _ in 0..300 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let mut position = run.control_position().unwrap();
                    let rebound = position.resolve_cursors(&index).unwrap();
                    let frame_count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let bytes = run.encode_pending_operands_for(&mut context.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let (frames, roles) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), frame_count, false, true).unwrap();
                    let view = PausedViewSource { program: Some(&program), ..PausedViewSource::default() };
                    for pipe in &mut position.pipes {
                        let ExprKind::Pipe { stages } = &index.expression(pipe.expression).unwrap().kind else { panic!("pipe") };
                        let current = stages.len() - pipe.remaining.len() - 1;
                        if current != 3 { continue; }
                        // Stage 2 returned no value. Stage 1 supplies the
                        // retained value even though stage 0 had another kind.
                        assert_eq!(pipe.last_value_source, Some(stages[1].id));
                        let key = format!("flow/{}", pipe.flow_slot);
                        let value = frames.last().unwrap().get(&key).unwrap();
                        match view.restore(value).unwrap() {
                            Value::Fixed64(value) => {
                                assert_eq!(value, Fixed64::from_i64(7));
                                assert_eq!(roles.last().unwrap().get(&key), Some(&std::collections::BTreeSet::from([0])));
                                checked_integer = true;
                            }
                            Value::Binary64(_) => {
                                assert!(!roles.last().unwrap().contains_key(&key));
                                checked_approximate = true;
                            }
                            other => panic!("unexpected pipe value {other:?}"),
                        }
                        pipe.last_value_source = Some(stages[current].id);
                    }
                    if position.pipes.iter().any(|pipe| pipe.last_value_source == index.expression(pipe.expression).and_then(|expression| {
                        if let ExprKind::Pipe { stages } = &expression.kind { stages.last().map(|stage| stage.id) } else { None }
                    })) {
                        assert!(position.resolve_cursors(&index).is_none(), "a current-stage source is not completed");
                        for pipe in &mut position.pipes { pipe.last_value_source = None; }
                        let missing = position.resolve_cursors(&index).unwrap();
                        assert!(matches!(missing.source_operand_integer_positions(&program, &frames), Err(SnapshotFailure::CustodyConflict)), "a retained flow value without its source is invalid");
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected pipe progress"),
            }
        }
        assert!(checked_integer && checked_approximate);
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        let outputs = context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["7", "9.0"]);
    }

    #[test]
    fn paused_pipe_and_selection_rebuild_from_source_and_operands() {
        use ddonirang_lang::{Stmt, ast::MultiAxisSelection};

        let program = DdnProgram::from_v25_source(
            "실행:움직씨 := { 1 보여주기. 2 보여주기. 3 보여주기. 4 보여주기. 5 보여주기. }.",
            "pipe-selection.ddn",
        ).unwrap();
        let body = program.functions["실행"].body.as_ref().unwrap();
        let leaf = |index| match &body.stmts[index] {
            Stmt::Show { expr, .. } => expr.clone(),
            _ => panic!("expected canonical show"),
        };
        let mut pipe = leaf(3);
        pipe.kind = ExprKind::Pipe { stages: vec![leaf(0), leaf(1), leaf(2)] };
        let pipe_id = pipe.id;
        let mut select = leaf(4);
        select.kind = ExprKind::MultiAxisSelection(MultiAxisSelection {
            target: Box::new(leaf(0)), writable: false,
            selectors: vec![
                TensorAxisSelector::Index(Box::new(leaf(1))), TensorAxisSelector::Full,
                TensorAxisSelector::Index(Box::new(leaf(2))),
            ],
        });
        let select_id = select.id;
        let mut canonical = program.program.clone();
        canonical.items.clear();
        canonical.root_stmts = vec![body.stmts[3].clone(), body.stmts[4].clone()];
        for (statement, rewritten) in canonical.root_stmts.iter_mut().zip([pipe, select]) {
            let Stmt::Show { expr, .. } = statement else { panic!("expected show statement") };
            *expr = rewritten;
        }
        let source = super::super::slice_source::SliceSource::new(&canonical);
        let pipe = PipePosition { frame: 0, job: 0, expression: pipe_id, remaining: vec![leaf(2).id], flow_slot: 0, last_value_source: None };
        let rebound_pipe = pipe.resolve(&source).unwrap();
        let mut wrong_pipe = pipe;
        wrong_pipe.remaining = vec![leaf(1).id];
        assert!(wrong_pipe.resolve(&source).is_none());
        let select = PendingSelectionPosition {
            frame: 0, job: 1, expression: select_id, producer: None,
            selector: SelectionPosition::Axes {
                remaining: Vec::new(), evaluated: vec![SelectionAxisPosition::Index(3), SelectionAxisPosition::Full],
            },
        };
        let rebound_select = select.resolve(&source).unwrap();
        let wrong_select = PendingSelectionPosition {
            selector: SelectionPosition::Axes {
                remaining: Vec::new(), evaluated: vec![SelectionAxisPosition::Index(3), SelectionAxisPosition::Index(0)],
            },
            ..select
        };
        assert!(wrong_select.resolve(&source).is_none());
        let mut rebound = ReboundEvaluationCursors {
            next: ReboundNext::Expression(source.expression(select_id).unwrap(), None),
            root_binding_floor: None, root: None, activations: Vec::new(), frames: None, pending: Vec::new(),
            pipes: vec![rebound_pipe], selections: vec![rebound_select], arithmetic: Vec::new(), operands: Vec::new(),
        };
        let key = format!("1/selection/{select_id}/target");
        let target = Value::List(vec![Value::String("봉인값".into())]);
        let mut frames = [FrameLocalValues::from([(key, save_paused_runtime_value(&target).unwrap())])];
        assert_eq!(rebound.restore_source_bound_state(&mut frames, 0, PausedViewSource::default()), Err(SnapshotFailure::CustodyConflict));
        rebound.restore_source_bound_state(&mut frames, 1, PausedViewSource::default()).unwrap();
        assert!(frames[0].is_empty());
        let mut remaining = rebound.pipes.pop().unwrap().remaining;
        let ExprKind::Pipe { stages } = &source.expression(pipe_id).unwrap().kind else { panic!("expected rebuilt pipe") };
        assert!(std::ptr::eq(remaining.next().unwrap(), &stages[2]));
        assert!(remaining.next().is_none());
        let rebound = rebound.selections.pop().unwrap();
        assert_eq!(rebound.target, Some(target));
        let SelectionEvaluation::Axes { remaining, values } = rebound.evaluation else { panic!("expected axes") };
        assert!(remaining.as_slice().is_empty());
        assert!(matches!(values.as_slice(), [TensorSelector::Index(3), TensorSelector::Full]));
    }

    #[test]
    fn paused_source_positions_bind_against_a_newly_parsed_program() {
        let source = r#"
            (값:바른수) 보태기:바른수:셈씨 := { 보태기 <- 값 + 1. }.
            실행:움직씨 := {
                (항목) 차림[2, 4, 6]에 대해 {
                    ((값=항목) 보태기) 보여주기.
                }.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "slice-program.ddn").unwrap();
        let rebuilt = DdnProgram::from_v25_source(source, "slice-program.ddn").unwrap();
        let index = super::super::slice_source::SliceSource::new(&rebuilt.program);
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let seed = &program.functions["실행"];
        let mut context = EvalContext::new(
            &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
        );
        *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 1,
            ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        });
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
            panic!("expected an open entry");
        };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let mut bound = 0;
        let mut bound_nested_call = false;
        let mut completed = false;
        for _ in 0..160 {
            match context.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {}
                ExpressionRunProgress::Paused => {
                    let position = run.control_position().unwrap();
                    let wire = serde_json::to_vec(&position).unwrap();
                    let mut decoded: EvaluationPosition = serde_json::from_slice(&wire).unwrap();
                    assert!(decoded.valid_for_source(&index));
                    bound += 1;
                    bound_nested_call |= decoded.activations.len() > 1;
                    let mut cursors = decoded.resolve_cursors(&index).expect("reconstructible source cursors");
                    let operands = run.encode_pending_operands(&mut context.flow_stack, true).unwrap();
                    use sha2::{Digest, Sha256};
                    run.restore_source_bound_operands(
                        &mut context.flow_stack, &operands, &Sha256::digest(&operands).into(), &mut cursors, PausedViewSource::default(),
                    ).unwrap();
                    cursors.install(&mut run);
                    if let NextEvaluation::Expression { expression: id, .. } = decoded.next {
                        let rebound = index.expression(id).unwrap();
                        let Some(ExpressionWork::Expression(ExpressionInput::Evaluate(next, _))) = &run.work else {
                            panic!("expected rebound expression");
                        };
                        assert!(std::ptr::eq(*next, rebound));
                        decoded.next = NextEvaluation::Expression {
                            expression: u64::MAX, expected: ExpectedTypePosition::Infer,
                        };
                        assert!(decoded.resolve_cursors(&index).is_none());
                    }
                    budget.renew(&context.work_cost.borrow());
                }
                ExpressionRunProgress::Complete(result) => {
                    result.unwrap();
                    completed = true;
                    break;
                }
                ExpressionRunProgress::BodyComplete(_) => panic!("expected an entry result"),
            }
        }
        assert!(completed && bound > 5 && bound_nested_call);
        assert_eq!(context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>(),
                   ["3", "5", "7"]);
    }

    #[test]
    fn paused_branch_unwind_and_value_tail_keep_source_integer_roles() {
        let source = r#"(대상:바른수) 실패값:(바른수,글)맺음:셈씨 := { 실패값 <- (바른수,글)맺음.$안됨(까닭="실패"). }.
            선택씨:고름씨 := { $값(받은값:글). }.
            실행:움직씨 := { 바깥값:바른수 := 99. ((대상=3) 실패값) 안되면 { 까닭 보여주기. }. 바깥값 보여주기.
                선택씨.$값(받은값="갈래") 에 따라 { 선택씨.$값(받은값)이면 { 받은값 보여주기. }. }.
                그것:바른수 := 7. (9 셈수로) 해보고: { 그것 보여주기. }. 그것 보여주기.
                (참)이면 { 그것:셈수 := 7 셈수로. 9 해보고: { 그것 보여주기. }. 그것 보여주기. }.
                ({ (참)이면 { 11. }. 12. }한것) 보여주기. }."#;
        // A bound pattern may not capture an existing outer name in V25.
        let shadowed = source.replace("바깥값", "받은값");
        let rejected = DdnProgram::from_v25_source(&shadowed, "shadowed.ddn").err().unwrap();
        assert!(rejected.contains("E_SUM_MATCH_BINDER_CAPTURE"), "{rejected}");
        let program = DdnProgram::from_v25_source(source, "branch-value-tail-roles.ddn").unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
            *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1, ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            context
        };
        let mut direct = new_context();
        let expected = direct.eval_project_entry(seed).map_err(|err| err.to_string());
        let mut context = new_context();
        let EnteredSeedBody::Open(body) = context.begin_seed_execution(seed, Vec::new(), true).unwrap() else { panic!("entry body") };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&context.work_cost.borrow());
        let execution = [1; 32];
        let parent = [2; 32];
        let index = super::super::slice_source::SliceSource::new(&program.program);
        let mut checked = std::collections::BTreeSet::new();
        let mut result = None;
        for _ in 0..400 {
            let slice = LiveMadiSlice { budget: &budget, execution, parent, ordinary: false };
            match context.poll_host_evaluation(&mut locals, &mut run, slice, None).unwrap() {
                HostEvaluationStep::Progress(ExpressionRunProgress::Advanced) => {},
                HostEvaluationStep::Progress(ExpressionRunProgress::Complete(value)) => {
                    result = Some(value.map_err(|err| err.to_string())); break;
                }
                HostEvaluationStep::SealedPause(pause) => {
                    let position = run.control_position().unwrap();
                    let mut rebound = position.resolve_cursors(&index).unwrap();
                    let frame_count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let bytes = run.encode_pending_operands_for(&mut context.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let (frames, roles) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), frame_count, false, true).unwrap();
                    let view = PausedViewSource { program: Some(&program), ..PausedViewSource::default() };
                    for (frame, positions) in frames.iter().zip(&roles) {
                        for (key, value) in frame {
                            assert!(!key.contains("/rollback/pattern/"), "fresh pattern binding has no previous value");
                            if key.ends_with("/rollback/try") {
                                if positions.contains_key(key) { checked.insert("prior-probe"); }
                                if matches!(view.restore(value).unwrap(), Value::Binary64(_)) {
                                    assert!(!positions.contains_key(key)); checked.insert("approx-probe");
                                }
                            }
                            if key.ends_with("/last") && positions.contains_key(key) { checked.insert("last"); }
                        }
                    }
                    if roles.iter().any(|frame| !frame.is_empty()) {
                        let omitted = encode_paused_locals_supply_for(&frames, false).unwrap();
                        assert!(matches!(run.restore_source_bound_operands(&mut context.flow_stack, &omitted, &Sha256::digest(&omitted).into(), &mut rebound, view), Err(SnapshotFailure::CustodyConflict)));
                    }
                    let saved = run.saved_frame_locals(&locals).unwrap();
                    let local_roles = run.frame_integer_positions(&saved, &context).unwrap();
                    if local_roles.iter().zip(&saved).any(|(roles, values)| roles.contains_key("그것") && values.get("그것").is_some_and(|value| view.restore(value).ok() == Some(Value::Fixed64(Fixed64::from_i64(9))))) {
                        checked.insert("active-probe");
                    }
                    let mut reopened = new_context();
                    let (next_run, next_locals, meter, _, root) = reopened.open_host_evaluation(&pause, &execution, &parent).unwrap();
                    assert!(root.is_none());
                    *reopened.work_cost.borrow_mut() = meter;
                    run = next_run;
                    locals = next_locals;
                    context = reopened;
                    budget = WorkSliceBudget::begin(&context.work_cost.borrow());
                }
                HostEvaluationStep::RetainedPause => budget = WorkSliceBudget::begin(&context.work_cost.borrow()),
                _ => panic!("unexpected branch progress"),
            }
        }
        assert_eq!(checked, std::collections::BTreeSet::from(["prior-probe", "approx-probe", "active-probe", "last"]));
        assert_eq!(result, Some(expected));
        assert_eq!(context.work_cost.borrow().receipt(), direct.work_cost.borrow().receipt());
        let outputs = context.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["실패", "99", "갈래", "9.0", "7", "9", "7.0", "12"]);
    }

    #[test]
    fn foreach_work_slice_restores_remaining_items_and_the_outer_binding() {
        use sha2::{Digest, Sha256};

        let source = r#"
            실행:움직씨 := {
                항목:바른수 := 99. 근사:셈수 := 7 셈수로.
                (항목) 차림[2, 4, 6]에 대해 {
                    (속항목) 차림[1, 2]에 대해 { (항목 + 속항목) 보여주기. }.
                }.
                (근사) 차림[2, 4]에 대해 { 근사 보여주기. }.
                항목 보여주기. 근사 보여주기.
            }.
        "#;
        let program = DdnProgram::from_v25_source(source, "foreach-slice.ddn").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let ctx = EvalContext::new(
                &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
            );
            *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1,
                ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            ctx
        };
        let seed = &program.functions["실행"];
        let mut whole = new_context();
        whole.eval_project_entry(seed).unwrap();
        let mut sliced = new_context();
        let EnteredSeedBody::Open(body) = sliced.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
            panic!("expected an open entry");
        };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
        let slice = LiveMadiSlice { budget: &budget, execution: [1; 32], parent: [2; 32], ordinary: false };
        let mut scheduled = false;
        let mut active = false;
        let mut restored_outer_value = false;
        let mut completed = false;
        let index = super::super::slice_source::SliceSource::new(&program.program);
        let mut prior_role = false;
        let mut queue_role = false;
        let mut active_role = false;
        let mut approximate_prior = false;
        let view = PausedViewSource { program: Some(&program), ..PausedViewSource::default() };
        for _ in 0..350 {
            match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {}
                ExpressionRunProgress::Paused => {
                    let position = run.control_position().unwrap();
                    let rebound = position.resolve_cursors(&index).unwrap();
                    let bytes = run.encode_pending_operands_for(&mut sliced.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap();
                    let frame_count = position.activations.len() + 2 + usize::from(position.root.is_some())
                        + usize::from(matches!(position.next, NextEvaluation::ValueBody { .. }));
                    let (frames, roles) = check_paused_locals_positions(&bytes, &Sha256::digest(&bytes).into(), frame_count, false, true).unwrap();
                    for (frame, positions) in frames.iter().zip(&roles) {
                        for (key, value) in frame {
                            if key.ends_with("/previous") && positions.contains_key(key) { prior_role = true; }
                            if key.contains("/item/") && positions.contains_key(key) { queue_role = true; }
                            if key.ends_with("/previous") && matches!(view.restore(value).unwrap(), Value::Binary64(_)) {
                                assert!(!positions.contains_key(key)); approximate_prior = true;
                            }
                        }
                    }
                    if roles.iter().any(|frame| !frame.is_empty()) {
                        let omitted = encode_paused_locals_supply_for(&frames, false).unwrap();
                        assert!(matches!(run.restore_pending_operands(&mut sliced.flow_stack, &omitted, &Sha256::digest(&omitted).into(), true, view), Err(SnapshotFailure::CustodyConflict)));
                    }
                    let saved = run.saved_frame_locals(&locals).unwrap();
                    let local_roles = run.frame_integer_positions(&saved, &sliced).unwrap();
                    if local_roles.iter().any(|role| role.contains_key("속항목")) { active_role = true; }
                    let seal = Sha256::digest(&bytes).into();
                    let mut altered = bytes.clone();
                    *altered.last_mut().unwrap() ^= 1;
                    assert!(matches!(
                        run.restore_pending_operands(&mut sliced.flow_stack, &altered, &seal, true, view),
                        Err(SnapshotFailure::SnapshotHashMismatch)
                    ));
                    assert_eq!(run.encode_pending_operands_for(&mut sliced.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap(), bytes);
                    for (key, value) in run.operand_slots(&mut sliced.flow_stack, true).unwrap().into_iter().flatten() {
                        if key.starts_with("scheduled/") {
                            scheduled = true;
                        } else if key.starts_with("branch/") {
                            active = true;
                        } else {
                            continue;
                        }
                        if key.ends_with("/previous") && *value == Value::Fixed64(Fixed64::from_i64(99)) {
                            restored_outer_value = true;
                        }
                        *value = Value::None;
                    }
                    run.restore_pending_operands(&mut sliced.flow_stack, &bytes, &seal, true, view).unwrap();
                    assert_eq!(run.encode_pending_operands_for(&mut sliced.flow_stack, true, false, Some((&program, Some(&rebound)))).unwrap(), bytes);
                    sliced.resume_checked_live_slice(&mut locals, &mut run, slice).unwrap();
                }
                ExpressionRunProgress::Complete(result) => {
                    result.unwrap();
                    completed = true;
                    break;
                }
                ExpressionRunProgress::BodyComplete(_) => panic!("expected an entry result"),
            }
        }
        assert!(completed && scheduled && active && restored_outer_value);
        assert!(prior_role && queue_role && active_role && approximate_prior);
        let output: Vec<_> = sliced.display_outputs.iter().map(|row| row.structured.text.as_str()).collect();
        assert_eq!(output, ["3", "4", "5", "6", "7", "8", "2", "4", "99", "7.0"]);
        assert_eq!(sliced.display_outputs, whole.display_outputs);
        assert_eq!(sliced.patch_ops, whole.patch_ops);
        assert_eq!(sliced.work_cost.borrow().receipt(), whole.work_cost.borrow().receipt());
    }

    #[test]
    fn unscoped_statement_body_resumes_an_open_call_without_replaying_output() {
        for base in ["0", "1 / 0"] {
            let source = format!(
                "(남은:바른수) 내려가기:바른수:셈씨 := {{ \
                   (남은 > 0)이면 {{ 내려가기 <- ((남은=(남은 - 1)) 내려가기) + 남은. }} \
                   아니면 {{ 내려가기 <- {base}. }}. }}. \
                 실행:움직씨 := {{ 7 보여주기. ((남은=4) 내려가기) 보여주기. 9 보여주기. }}."
            );
            let program = DdnProgram::from_v25_source(&source, "unscoped-slice.ddn").unwrap();
            let body = program.functions.get("실행").unwrap().body.as_ref().unwrap();
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let context = || {
                let ctx = EvalContext::new(
                    &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
                );
                *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 5,
                    ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                ctx
            };
            let outcome = |result| match result {
                Ok(FlowControl::Continue) => Ok(()),
                Ok(_) => panic!("the body has no explicit transfer"),
                Err(error) => Err(error),
            };
            let mut whole = context();
            let expected = outcome(whole.eval_body_unscoped(&mut ValueBindings::default(), body))
                .map_err(|error| error.to_string());
            assert_eq!(expected.is_ok(), base == "0");

            let mut sliced = context();
            let mut locals = ValueBindings::default();
            let mut run = ExpressionRun::from_body(BodyJobs::new(body));
            let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
            let mut paused_in_call = false;
            let mut result = None;
            for _ in 0..300 {
                match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Advanced => {}
                    ExpressionRunProgress::Paused => {
                        paused_in_call |= !run.stack.is_empty();
                        budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
                    }
                    ExpressionRunProgress::BodyComplete(flow) => {
                        result = Some(outcome(flow).map_err(|error| error.to_string()));
                        break;
                    }
                    ExpressionRunProgress::Complete(_) => panic!("expected statement flow"),
                }
            }
            assert_eq!(result.expect("the statement body must terminate"), expected);
            assert!(paused_in_call);
            assert!(run.stack.is_empty() && run.root_body.is_none());
            assert_eq!(sliced.work_cost.borrow().receipt(), whole.work_cost.borrow().receipt());
            let outputs = sliced.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
            assert_eq!(outputs, if base == "0" { vec!["7", "10", "9"] } else { vec!["7"] });
        }
    }

    #[test]
    fn a_sliced_root_statement_retains_the_pending_output() {
        let source = "(남은:바른수) 합:바른수:셈씨 := { \
            (남은 > 0)이면 { 합 <- ((남은=(남은 - 1)) 합) + 남은. } \
            아니면 { 합 <- 0. }. }. ((남은=4) 합) 보여주기.";
        let program = DdnProgram::from_v25_source(source, "sliced-root-statement.ddn").unwrap();
        let statement = program.program.root_stmts.last().unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let context = || {
            let mut ctx = EvalContext::new(
                &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
            );
            ctx.root_program_active = true;
            *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1,
                ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            ctx
        };
        let mut whole = context();
        assert!(matches!(whole.eval_root_stmt(&mut ValueBindings::default(), statement), Ok(FlowControl::Continue)));

        let mut sliced = context();
        let mut locals = ValueBindings::default();
        let mut run = ExpressionRun::from_body(BodyJobs::root(statement));
        let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
        let mut paused_inside_call = false;
        let mut completed = false;
        for _ in 0..300 {
            match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {}
                ExpressionRunProgress::Paused => {
                    paused_inside_call |= !run.stack.is_empty();
                    assert!(sliced.display_outputs.is_empty());
                    budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
                }
                ExpressionRunProgress::BodyComplete(Ok(FlowControl::Continue)) => {
                    completed = true;
                    break;
                }
                _ => panic!("expected the root statement to finish normally"),
            }
        }
        assert!(completed && paused_inside_call);
        let outputs = sliced.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(outputs, ["10"]);
        assert_eq!(sliced.work_cost.borrow().receipt(), whole.work_cost.borrow().receipt());
    }

    #[test]
    fn value_contract_slice_resumes_recovery_once_and_preserves_diagnostic() {
        use ddonirang_core::platform::PatchOp;
        use ddonirang_core::signals::Signal;
        for mode in ["알림", "물림"] {
            let source = format!(
                "실행:움직씨 := {{ ({{ {{ 거짓 }}인것 보장하고({mode}) 아니면 {{ \
                   7 보여주기. 되풀이 {{ 멈추기. }}. 8 보여주기. }}. 3. }}한것) 보여주기. }}."
            );
            let program = DdnProgram::from_v25_source(&source, "value-contract-recovery.ddn").unwrap();
            let seed = program.functions.get("실행").unwrap();
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let new_context = || {
                let mut ctx = EvalContext::new(
                    &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
                );
                *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 1,
                    ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                ctx
            };
            let diagnostics = |ctx: &EvalContext<'_>| {
                ctx.patch_ops.iter().filter_map(|op| match op {
                    PatchOp::EmitSignal { signal: Signal::Diag { event }, .. } if event.reason == "CONTRACT_POST" =>
                        Some(event.clone()),
                    _ => None,
                }).collect::<Vec<_>>()
            };
            let output = |ctx: &EvalContext<'_>| {
                ctx.display_outputs.iter().map(|row| row.structured.text.clone()).collect::<Vec<_>>()
            };
            let mut continuous = new_context();
            let expected = continuous.eval_project_entry(seed).map_err(|err| err.to_string());
            assert_eq!(diagnostics(&continuous).len(), 1);
            assert_eq!(continuous.aborted, mode == "물림");
            let mut sliced = new_context();
            let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
            let EnteredSeedBody::Open(body) = sliced.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
                panic!("entry has a body");
            };
            let mut run = ExpressionRun::from_seed(body);
            let mut locals = ValueBindings::default();
            let mut result = None;
            let mut paused_after_recovery_output = false;
            for _ in 0..150 {
                match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Advanced => {}
                    ExpressionRunProgress::Paused => {
                        let before = sliced.work_cost.borrow().receipt();
                        if let Some(ExpressionWork::Expression(ExpressionInput::ValueBody { jobs, .. })) = &run.work {
                            if jobs.has_paused_statement() && output(&sliced) == ["7"] {
                                paused_after_recovery_output = true;
                                assert!(diagnostics(&sliced).is_empty());
                            }
                        }
                        assert!(matches!(
                            sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)),
                            ExpressionRunProgress::Paused,
                        ));
                        assert_eq!(before, sliced.work_cost.borrow().receipt());
                        budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
                    }
                    ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                    ExpressionRunProgress::Complete(outcome) => {
                        result = Some(outcome.map_err(|err| err.to_string()));
                        break;
                    }
                }
            }
            assert!(paused_after_recovery_output);
            assert_eq!(result, Some(expected));
            assert_eq!(sliced.aborted, continuous.aborted);
            assert_eq!(output(&sliced), output(&continuous));
            assert_eq!(diagnostics(&sliced), diagnostics(&continuous));
            assert_eq!(sliced.work_cost.borrow().receipt(), continuous.work_cost.borrow().receipt());
        }
    }

    #[test]
    fn value_body_slice_keeps_loop_progress_without_restarting_the_expression() {
        for (code, finite) in [
            ("되풀이 { 멈추기. }. 3.", true),
            ("(항목) 차림[1, 2]에 대해 { 건너뛰기. }. 3.", true),
            ("되풀이 { }.", false),
        ] {
            let source = format!("실행:움직씨 := {{ ({{ {code} }}한것) 보여주기. }}.");
            let program = DdnProgram::from_v25_source(&source, "value-body-slice.ddn").unwrap();
            let seed = program.functions.get("실행").unwrap();
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let new_context = || {
                let mut ctx = EvalContext::new(
                    &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
                );
                *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost: 2,
                    ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                ctx
            };
            let mut sliced = new_context();
            let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
            let EnteredSeedBody::Open(body) = sliced.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
                panic!("entry has a body");
            };
            let mut run = ExpressionRun::from_seed(body);
            let mut locals = ValueBindings::default();
            let mut value_body_pauses = 0;
            let mut result = None;
            for _ in 0..150 {
                match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::Advanced => {}
                    ExpressionRunProgress::Paused => {
                        let receipt = sliced.work_cost.borrow().receipt();
                        if matches!(run.work, Some(ExpressionWork::Expression(ExpressionInput::ValueBody { .. }))) {
                            value_body_pauses += 1;
                        }
                        assert!(matches!(
                            sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)),
                            ExpressionRunProgress::Paused,
                        ));
                        assert_eq!(receipt, sliced.work_cost.borrow().receipt());
                        if !finite && value_body_pauses == 3 {
                            assert!(sliced.display_outputs.is_empty());
                            break;
                        }
                        budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
                    }
                    ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                    ExpressionRunProgress::Complete(outcome) => {
                        result = Some(outcome.unwrap());
                        break;
                    }
                }
            }
            if finite {
                let mut continuous = new_context();
                assert_eq!(result, Some(continuous.eval_project_entry(seed).unwrap()));
                assert_eq!(sliced.display_outputs.len(), 1);
                assert_eq!(sliced.display_outputs[0].structured.text, "3");
                assert_eq!(sliced.work_cost.borrow().receipt(), continuous.work_cost.borrow().receipt());
                assert!(value_body_pauses > 0);
            } else {
                assert_eq!(result, None);
                assert_eq!(value_body_pauses, 3);
            }
        }
    }

    #[test]
    fn foreach_slice_pauses_before_consuming_or_rebinding_the_next_item() {
        let program = DdnProgram::from_v25_source(
            r#"실행:움직씨 := { 항목:글 := "바깥". (항목) 차림["첫", "둘"]에 대해 {
             항목 보여주기. 건너뛰기. }. 항목 보여주기. }."#,
            "foreach-slice.ddn",
        ).unwrap();
        let seed = program.functions.get("실행").unwrap();
        let iteration = seed.body.as_ref().unwrap().stmts.iter()
            .find(|stmt| matches!(stmt, ddonirang_lang::Stmt::ForEach { .. })).unwrap().id();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let mut ctx = EvalContext::new(
                &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
            );
            *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1,
                ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            ctx
        };
        let mut continuous = new_context();
        let expected = continuous.eval_project_entry(seed).unwrap();
        let mut sliced = new_context();
        let EnteredSeedBody::Open(body) = sliced.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
            panic!("foreach entry has a body");
        };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
        let mut result = None;
        let mut paused_before_items = Vec::new();
        for _ in 0..150 {
            match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {}
                ExpressionRunProgress::Paused => {
                    let before = sliced.work_cost.borrow().receipt();
                    let outputs = sliced.display_outputs.len();
                    if let Some(frame) = run.stack.last_mut() {
                        let (bindings, jobs) = frame.body.parts();
                        if let Some((statement, next_item, remaining)) = jobs.scheduled_foreach_position() {
                            paused_before_items.push((statement, outputs, next_item, remaining, bindings.get("항목").cloned()));
                        }
                    }
                    assert!(matches!(
                        sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)),
                        ExpressionRunProgress::Paused
                    ));
                    assert_eq!(before, sliced.work_cost.borrow().receipt());
                    assert_eq!(outputs, sliced.display_outputs.len());
                    budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
                }
                ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                ExpressionRunProgress::Complete(value) => {
                    result = Some(value.unwrap());
                    break;
                }
            }
        }
        assert_eq!(result, Some(expected));
        assert_eq!(paused_before_items, [
            (iteration, 0, 0, 2, Some(Value::String("바깥".into()))),
            (iteration, 1, 1, 1, Some(Value::String("첫".into()))),
        ]);
        let strings = sliced.display_outputs.iter().map(|row| row.structured.text.as_str()).collect::<Vec<_>>();
        assert_eq!(strings, ["첫", "둘", "바깥"]);
        assert_eq!(sliced.work_cost.borrow().receipt(), continuous.work_cost.borrow().receipt());
    }

    #[test]
    fn repeat_slice_spends_budget_even_when_the_body_is_empty() {
        let program = DdnProgram::from_v25_source(
            "실행:움직씨 := { 되풀이 { }. }.", "empty-repeat-slice.ddn",
        ).unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let mut ctx = EvalContext::new(
            &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
        );
        *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
            slice_work_cost: 5,
            ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
        });
        let mut budget = WorkSliceBudget::begin(&ctx.work_cost.borrow());
        let EnteredSeedBody::Open(body) = ctx.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
            panic!("repeat entry has a body");
        };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        for slice in 1..=3 {
            assert!(matches!(
                ctx.advance_expression_run(&mut locals, &mut run, Some(&budget)),
                ExpressionRunProgress::Paused,
            ));
            let observed = ctx.work_cost.borrow().receipt();
            assert_eq!(observed.counters.base_dispatches, 5 * slice);
            assert_eq!(observed.counters.work_cost, 5 * slice);
            assert_eq!(observed.counters.committed_madi, 0);
            assert!(matches!(
                ctx.advance_expression_run(&mut locals, &mut run, Some(&budget)),
                ExpressionRunProgress::Paused,
            ));
            assert_eq!(observed, ctx.work_cost.borrow().receipt());
            budget = WorkSliceBudget::begin(&ctx.work_cost.borrow());
        }
    }

    #[test]
    fn repeat_slice_keeps_continue_and_break_order() {
        let program = DdnProgram::from_v25_source(
            "실행:움직씨 := { 횟수:바른수 := 0. 되풀이 { 횟수 <- 횟수 + 1. \
             (횟수 < 3)이면 { 건너뛰기. }. 멈추기. }. 횟수 보여주기. }.",
            "finite-repeat-slice.ddn",
        ).unwrap();
        let seed = program.functions.get("실행").unwrap();
        let world = NuriWorld::default();
        let defaults = HashMap::new();
        let new_context = || {
            let mut ctx = EvalContext::new(
                &program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None,
            );
            *ctx.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                slice_work_cost: 1,
                ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
            });
            ctx
        };
        let mut continuous = new_context();
        let whole = continuous.eval_project_entry(seed).unwrap();
        let mut sliced = new_context();
        let mut budget = WorkSliceBudget::begin(&sliced.work_cost.borrow());
        let EnteredSeedBody::Open(body) = sliced.begin_seed_execution(seed, Vec::new(), true).unwrap() else {
            panic!("repeat entry has a body");
        };
        let mut run = ExpressionRun::from_seed(body);
        let mut locals = ValueBindings::default();
        let mut result = None;
        for _ in 0..200 {
            match sliced.advance_expression_run(&mut locals, &mut run, Some(&budget)) {
                ExpressionRunProgress::Advanced => {}
                ExpressionRunProgress::Paused => budget = WorkSliceBudget::begin(&sliced.work_cost.borrow()),
                ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                ExpressionRunProgress::Complete(value) => {
                    result = Some(value.unwrap());
                    break;
                }
            }
        }
        assert_eq!(result, Some(whole));
        assert_eq!(sliced.display_outputs.len(), 1);
        assert_eq!(sliced.display_outputs[0].structured.text, "3");
        assert_eq!(sliced.work_cost.borrow().receipt(), continuous.work_cost.borrow().receipt());
    }

    #[test]
    fn expression_slice_pauses_and_resumes_open_calls_once() {
        let mut expression_pauses = 0;
        let mut body_pauses = 0;
        let mut value_body_pauses = 0;
        for (base, slice_work_cost) in [("0", 1), ("1 / 0", 1), ("0", 7), ("1 / 0", 7)] {
            let source = format!(
                "(남은:바른수) 내려가기:바른수:셈씨 := {{ \
                 (남은 > 0)이면 {{ 내려가기 <- ((남은=(남은 - 1)) 내려가기) + 남은. }} \
                 아니면 {{ 내려가기 <- {base}. }}. }}. \
                 ((남은=4) 내려가기) 보여주기."
            );
            let program = DdnProgram::from_v25_source(&source, "expression-run.ddn").unwrap();
            let expression = program.program.root_stmts.iter().find_map(|stmt| match stmt {
                ddonirang_lang::Stmt::Show { expr, .. } => Some(expr),
                _ => None,
            }).unwrap();
            let world = NuriWorld::default();
            let defaults = HashMap::new();
            let new_context = || {
                let mut context = EvalContext::new(&program, &world, &defaults, None, InputState::new(0, 0), 0, 0, None);
                *context.work_cost.borrow_mut() = WorkCostMeter::new(crate::work_cost::StandardResourceLimitsV1 {
                    slice_work_cost,
                    ..crate::work_cost::StandardResourceLimitsV1::CANDIDATE
                });
                context
            };
            let mut whole = new_context();
            let mut whole_locals = ValueBindings::default();
            let result = whole.eval_expression_jobs(&mut whole_locals, expression);

            let mut stepped = new_context();
            let mut stepped_locals = ValueBindings::default();
            let mut run = ExpressionRun::new(expression);
            let mut budget = WorkSliceBudget::begin(&stepped.work_cost.borrow());
            let mut steps = 0;
            let mut peak_paused = 0;
            let resumed = loop {
                steps += 1;
                assert!(steps < 300, "the expression must terminate");
                match stepped.advance_expression_run(&mut stepped_locals, &mut run, Some(&budget)) {
                    ExpressionRunProgress::BodyComplete(_) => panic!("expected expression result"),
                    ExpressionRunProgress::Complete(result) => break result,
                    ExpressionRunProgress::Advanced => {}
                    ExpressionRunProgress::Paused => {
                        peak_paused = peak_paused.max(run.stack.len());
                        match run.work {
                            Some(ExpressionWork::Expression(ExpressionInput::Evaluate(..))) => expression_pauses += 1,
                            Some(ExpressionWork::Body(BodyInput::Start)) => body_pauses += 1,
                            Some(ExpressionWork::Expression(ExpressionInput::ValueBody { .. })) => value_body_pauses += 1,
                            _ => panic!("pause retains the next unit of work"),
                        }
                        let at_pause = stepped.work_cost.borrow().receipt();
                        assert!(matches!(stepped.advance_expression_run(&mut stepped_locals, &mut run, Some(&budget)), ExpressionRunProgress::Paused));
                        assert_eq!(at_pause, stepped.work_cost.borrow().receipt());
                        budget = WorkSliceBudget::begin(&stepped.work_cost.borrow());
                    }
                }
            };
            assert!(peak_paused > 1, "slice exhaustion must preserve nested open calls");
            assert!(run.work.is_none() && run.stack.is_empty());
            assert_eq!(result.map_err(|e| e.to_string()), resumed.map_err(|e| e.to_string()));
            assert_eq!(whole.work_cost.borrow().receipt(), stepped.work_cost.borrow().receipt());
            assert_eq!(whole_locals.len(), stepped_locals.len());
            assert_eq!(stepped.work_cost.borrow().receipt().counters.call_depth_current, 0);
        }
        assert!(
            expression_pauses > 0 && body_pauses > 0 && value_body_pauses > 0,
            "expression: {expression_pauses}, body: {body_pauses}, value body: {value_body_pauses}",
        );
    }
}

#[cfg(test)]
mod r31_logic_execution_consumer_tests {
    use super::*;
    use crate::ddn_runtime::{DdnProgram,InputState};
    use ddonirang_core::platform::NuriWorld;
    use ddonirang_lang::stdlib::logic_callable_registration_r1 as logic;
    fn descriptor(index:usize)->logic::CheckedLogicDefinition{
        let (raw,digest)=logic::material(1).unwrap();let v:serde_json::Value=serde_json::from_str(raw).unwrap();
        let id=|s:&str|-> [u8;32]{hex::decode(s).unwrap().try_into().unwrap()};
        logic::lookup(&id(v["owner"].as_str().unwrap()),&id(v["definitions"][index]["definition"].as_str().unwrap()),1,digest,&[]).unwrap()
    }
    // Real product AST operands; no synthetic AST or replacement source.
    // Reordering the private binding list tests pin identity, not admission
    // of a Japanese/named source surface. That public gate is still closed.
    fn execute(index:usize,expression:&str,reorder:bool,tamper:bool,ordinary:bool)->Result<Value,String>{
        use ddonirang_lang::{Stmt,TopLevelItem};
        let d=descriptor(index);let source=format!("위험하다:참거짓:셈씨 := {{ 위험하다 <- 1 / 0 > 0. }}. 실행:움직씨 := {{ {expression} 보여주기. }}.");
        use crate::authored_project::{ProjectArtifact,SourceSnapshot,SourceFile};
        let project=ProjectArtifact::create("v1-core-v25".into(),SourceSnapshot{root_path:Some("root.ddn".into()),entry_path:"main.ddn".into(),files:vec![
            SourceFile{path:"root.ddn".into(),text:"(글판=\"v25\", 모듬=차림[(이름=앱,머리=\"main.ddn\",원문=\"main.ddn\")], 시작=(모듈=앱,정의=실행)) 얽음.".into()},
            SourceFile{path:"main.ddn".into(),text:source}
        ]},String::new())?;
        let owned=crate::project_revision_envelope_supply::admit_fresh_precanon_authored_source(project.save()?.as_bytes())?;
        let program=DdnProgram::from_saved_v25_project_with_mode(owned.sources().clone(),ddonirang_lang::ParseMode::Strict,crate::ddn_runtime::default_age_target())?;
        let seed=program.program.items.iter().map(|TopLevelItem::SeedDef(seed)|seed).find(|seed|seed.canonical_name=="실행").unwrap();
        let Stmt::Show{expr,..}=&seed.body.as_ref().unwrap().stmts[0] else{panic!("show")};
        let mut operands=match &expr.kind {
            ExprKind::Infix{left,right,..}=>vec![left.as_ref(),right.as_ref()],
            ExprKind::Call{args,..}=>args.iter().map(|arg|&arg.expr).collect(),
            _=>panic!("actual Boolean product expression required"),
        };
        let roles=if index<2{vec![logic::LogicPinRole::Left,logic::LogicPinRole::Right]}else{vec![logic::LogicPinRole::Value]};
        let mut pins=roles.iter().map(|role|*d.pin(*role).unwrap()).collect::<Vec<_>>();
        if reorder{operands.reverse();pins.reverse();}
        if tamper{pins[0]=[0;32];}
        let world=NuriWorld::default();let defaults=HashMap::new();
        let mut ctx=EvalContext::new(&program,&world,&defaults,None,InputState::new(0,0),0,0,None);
        if ordinary{ctx.eval_expr(&mut ValueBindings::default(),expr)}else{
            let scope=crate::authored_project::registration::prepare_logic_source_scope_for_test(&owned,expr.span)?;
            assert!(!scope.bool_type().is_empty());
            let actual_module:[u8;32]=hex::decode(owned.entry_module().id.as_str()).unwrap().try_into().unwrap();
            assert_eq!(scope.module(),&actual_module);
            ctx.eval_registered_logic_operands(&mut ValueBindings::default(),expr,&operands,&scope,d.definition(),&pins)
        }.map_err(|e|e.to_string())
    }
    #[test]fn r31_logic_consumer_short_circuits_by_owned_pin_even_reordered(){
        assert_eq!(execute(0,"거짓 그리고 (() 위험하다)",true,false,false).unwrap(),Value::Bool(false));
        assert_eq!(execute(1,"참 또는 (() 위험하다)",true,false,false).unwrap(),Value::Bool(true));
    }
    #[test]fn r31_logic_consumer_evaluates_needed_rhs_and_both_negations(){
        for (index,expression) in [(0,"참 그리고 (() 위험하다)"),(1,"거짓 또는 (() 위험하다)")] {
            let error=execute(index,expression,false,false,false).unwrap_err();
            assert!(error.contains("0으로 나눌 수 없습니다"),"actual runtime division required: {error}");
        }
        assert_eq!(execute(2,"((값=거짓) 아님)",false,false,false).unwrap(),Value::Bool(true));
        assert_eq!(execute(3,"((값=참) 아니다)",false,false,false).unwrap(),Value::Bool(false));
    }
    #[test]fn r31_logic_consumer_rejects_foreign_pin_before_any_argument_evaluation(){
        let error=execute(0,"(() 위험하다) 그리고 참",false,true,false).unwrap_err();
        assert!(error.contains("E_LOGIC_PIN_OWNER"),"{error}");
    }
    #[test]fn r31_logic_consumer_existing_ordinary_product_path_keeps_short_circuit(){
        assert_eq!(execute(0,"거짓 그리고 (() 위험하다)",false,false,true).unwrap(),Value::Bool(false));
        assert_eq!(execute(1,"참 또는 (() 위험하다)",false,false,true).unwrap(),Value::Bool(true));
        let error=execute(0,"참 그리고 (() 위험하다)",false,false,true).unwrap_err();
        assert!(error.contains("0으로 나눌 수 없습니다"),"{error}");
    }
}

fn anonymous_free_names(expr:&Expr,bound:&std::collections::HashSet<String>,out:&mut std::collections::HashSet<String>,_available:&ValueBindings)->Result<(),String>{
    crate::source_analysis::anonymous_capture_free_names(expr,bound,out)
}

pub(super) fn anonymous_capture_data_allowed(value:&Value)->bool{
 let mut seen_sources=std::collections::HashSet::new();
 let mut pending=vec![value];while let Some(v)=pending.pop(){match v{
  Value::None|Value::Bool(_)|Value::Fixed64(_)|Value::Unit(_)|Value::ExactUnit(_)|Value::Binary64(_)|Value::String(_)|Value::Bytes(_)|Value::Rational(_)|Value::RegisteredAtom(_)|Value::NominalValueV1(_)|Value::Tensor(_)=>{},
  Value::List(items)|Value::Tuple(items)=>pending.extend(items),
  Value::SumBranch{payload,..}=>pending.extend(payload.values()),
  Value::Record{fields:payload,..}|Value::Pack(payload)|Value::Set(payload)=>pending.extend(payload.values()),
  Value::Map(items)=>for item in items.values(){pending.push(&item.key);pending.push(&item.value);},
  Value::Lambda(lambda)=>{pending.extend(lambda.captured.values());if seen_sources.insert(Arc::as_ptr(&lambda.captured_sources)){pending.extend(lambda.captured_sources.values());}},
  _=>return false,
 }}true
}

#[cfg(test)]
mod numeric_use_tests {
    use super::*;

    /// A held fraction and a written one reach the same 수.
    #[test]
    fn a_fraction_read_as_an_approximation_takes_the_nearest_value() {
        use crate::numeric_constraint_plan::NumericKind;
        for (numer, denom, raw) in [(3_i64, 5_i64, 2_576_980_378_i64), (2, 3, 2_863_311_531), (-2, 3, -2_863_311_531), (1, 3, 1_431_655_765)] {
            let held = super::super::numeric_values::make_rational_with_intent(
                &BigRational::new(numer.into(), denom.into()), ddonirang_core::saved_rational::ExactDisplayIntent::Neutral);
            let read = EvalContext::convert_numeric_use(held, NumericKind::Approximate).unwrap();
            assert!(matches!(read, Value::Fixed64(value) if value.raw_i64() == raw), "{numer}/{denom}");
        }
    }
}
