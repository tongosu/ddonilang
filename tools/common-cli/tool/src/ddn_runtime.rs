use ddonirang_lang::lexer::lesson_words::{JA, KO};
use ddonirang_lang::runtime::{StorageFunctionTarget, StorageMapEntry, StorageProducer, StorageRead, StorageSequenceEdit};
use ddonirang_core::deterministic_mix::splitmix64_next;
#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;
mod phase_diagnostics;
mod parse_error_display;
mod source_position;
use source_position::position_to_line_col;
pub(crate) use parse_error_display::format_parse_error;
pub(crate) mod persistent_dependencies;

use crate::fixed64_boundary::Fixed64FloatBoundary;
fn manipulation_phase_text(phase: ddonirang_core::input::ValueEventPhase) -> &'static str {
    use ddonirang_core::input::ValueEventPhase;
    match phase { ValueEventPhase::Set => "설정", ValueEventPhase::Begin => "시작",
        ValueEventPhase::Move => "이동", ValueEventPhase::End => "끝" }
}
use crate::gate0_registry;
use crate::geoul_snapshot::{input_action_key_aliases, project_keyboard_state, SnapshotStateValue};
use crate::input_tape::runtime_keys_to_tape_mask;
use crate::preprocess::{
    preprocess_source_for_parse, split_file_meta, validate_no_legacy_boim_surface,
    validate_no_legacy_header, FileMeta,
};
use crate::result_place::ResultPlace;
use crate::sealed_domain_dataset::{
    DatasetCell, DatasetColumn, DatasetDtype, DatasetRow, DatasetScalar, DatasetSource,
    MissingReason,
};
use crate::work_cost::{
    builtin_work_cost_rule, expr_registry_key, literal_registry_key, stmt_registry_key,
    verify_stdlib_registry_totality, BuiltinWorkCostRule, StandardResourceLimitsV1,
    WorkCostFailure, WorkCostMeter, WorkCostReceipt, WorkSliceBudget,
};
use ddonirang_core::platform::{
    EntityId, NuriWorld, Origin, Patch, PatchOp, ResourceMapEntry, ResourceValue,
};
use ddonirang_core::signals::DiagEvent;
use ddonirang_core::{
    unit_spec_from_symbol, ArithmeticFaultKind, ExprTrace, FaultContext, Fixed64, InputSnapshot,
    ResourceHandle, Signal, SourceSpan, UnitDim, UnitError, UnitValue,
};
use ddonirang_lang::runtime::{
    check_value_type, input_just_pressed, input_pressed, list_len, list_new, list_nth,
    list_remove, map_get, map_key_canon, string_contains, string_ends, string_join,
    string_len, string_split, string_starts, string_to_number, value_type_name, InputState,
    LambdaValue, MapEntry, RuntimeError, Value,
};
use ddonirang_lang::{
    age_not_available_error, canonicalize, normalize_expression_identity, parse_v25_with_mode,
    parse_with_mode, plan_internal_delivery_occurrence, AgeTarget, Assertion, AtSuffix, Body,
    CanonProgram, DeliveryOccurrenceIdentity, EndpointRoute, EndpointRouteFailure,
    EndpointRouteSemantic, ExecutionInstanceIdentity, Expr, ExprKind, Formula, FormulaDialect,
    InternalDeliveryEnvelopeSemantic, InternalDeliveryOccurrenceFailure, Lexer, Literal,
    LogicalAsyncQueue, LogicalWaitReceipt, MessageTransfer, NodeId, ParamPin, ParseError,
    ParseMode, ProviderRegistrationIdentity, QueueAdmission, ReactionProviderRegistry,
    RegexLiteral, SeedDef, SeedKind, SenderIdentityPredicate, StagedDeliveryOutbox, StateMachine,
    StateTransition, Stmt, SumBranchDecl, TemplateFormat, TemplatePart, Token, TokenKind, TopLevelItem, TypeRef,
};
use libm;
use num_bigint::{BigInt, Sign};
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};
use regex::RegexBuilder;

static LAMBDA_SEQ: AtomicU64 = AtomicU64::new(1);
static DEFAULT_PARSE_MODE: AtomicU64 = AtomicU64::new(1);
static DEFAULT_AGE_TARGET: AtomicU64 = AtomicU64::new(3);
pub const V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY: &str = KO.source_profile;
pub const E_SOURCE_PROFILE_REQUIRED: &str = "E_SOURCE_PROFILE_REQUIRED";
pub const E_SOURCE_PROFILE_UNSUPPORTED: &str = "E_SOURCE_PROFILE_UNSUPPORTED";

// Current Bogae defaults are Q31.32 values, not host floating-point inputs.
// These raw values preserve the former truncating values exactly while keeping
// the active runtime inside the canonical Fixed64 representation.
const BOGAE_DEFAULT_STROKE_WIDTH: Fixed64 = Fixed64::from_raw_i64(85_899_345);
const BOGAE_DEFAULT_CIRCLE_RADIUS: Fixed64 = Fixed64::from_raw_i64(343_597_383);
const BOGAE_DEFAULT_POINT_SIZE: Fixed64 = Fixed64::from_raw_i64(193_273_528);
const BOGAE_DEFAULT_RECT_WIDTH: Fixed64 = Fixed64::from_raw_i64(858_993_459);
const BOGAE_DEFAULT_RECT_HEIGHT: Fixed64 = Fixed64::from_raw_i64(515_396_075);
const BOGAE_DEFAULT_TEXT_SIZE: Fixed64 = Fixed64::from_raw_i64(343_597_383);

/// Numeric rules used by this runtime when admitting a saved execution.
pub(crate) const EXECUTION_NUMERIC_PROFILE: &str = "ddn.runtime.numeric.v1.2.libm-0.2.16-generic-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportedSourceProfile {
    V1CoreV25,
    V1CoreV25JaBaseR1,
}

// Only the runtime test can select the trial. No public profile ID is assigned.
#[derive(Clone, Copy)]
enum StandaloneLesson {
    Registered,
    #[cfg(test)]
    EnglishShowTrial,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportedSourceProfileError {
    pub code: &'static str,
    pub message: String,
}

pub fn resolve_supported_source_profile(
    identity: Option<&str>,
) -> Result<SupportedSourceProfile, SupportedSourceProfileError> {
    if identity.is_some_and(|raw|raw.trim()==ddonirang_lang::ddl::J1_SOURCE_PROFILE&&raw!=ddonirang_lang::ddl::J1_SOURCE_PROFILE){
        return Err(SupportedSourceProfileError{code:E_SOURCE_PROFILE_UNSUPPORTED,message:"J1 source profile의 정확한 철자가 필요합니다".into()});
    }
    let identity = identity.map(str::trim).filter(|value| !value.is_empty());
    match identity {
        None => Err(SupportedSourceProfileError {
            code: E_SOURCE_PROFILE_REQUIRED,
            message: "supported source profile을 명시해야 합니다.".to_string(),
        }),
        Some(V1_CORE_SUPPORTED_SOURCE_PROFILE_IDENTITY) => Ok(SupportedSourceProfile::V1CoreV25),
        Some(ddonirang_lang::ddl::J1_SOURCE_PROFILE) => Ok(SupportedSourceProfile::V1CoreV25JaBaseR1),
        Some(other) => Err(SupportedSourceProfileError {
            code: E_SOURCE_PROFILE_UNSUPPORTED,
            message: format!("지원하지 않는 source profile입니다: {other}"),
        }),
    }
}

/// A header alone supplies no callable/DDL/profile ownership. Both ordinary
/// Native and WASM frontdoors must refuse it without the explicit producer.
pub(crate) fn first_callable_header_requires_context(source: &str) -> bool {
    source.split('\n').next().unwrap_or("").trim_end_matches('\r') == JA.header
}
const STATE_MACHINE_RESOURCE_KIND: &str = "ddn.state_machine.v1";
const ASSERTION_RESOURCE_KIND: &str = "ddn.assertion.v1";
const FORMULA_RESOURCE_KIND: &str = "ddn.formula.v1";
const NUMERIC_PACK_KIND_KEY: &str = "__수타입";
const NUMERIC_PACK_APPROX_KEY: &str = "__근사";
const NUMERIC_KIND_BIG_INT: &str = "큰바른수";
const NUMERIC_KIND_INTEGER: &str = "바른수";
const NUMERIC_KIND_RATIONAL: &str = "나눔수";
const NUMERIC_KIND_FACTOR: &str = "곱수";
const RELATION_KIND_FIELD: &str = "__관계종류";
const RELATION_KIND_EQUATION: &str = "방정식";
const RELATION_LEFT_FIELD: &str = "왼쪽";
const RELATION_RIGHT_FIELD: &str = "오른쪽";
const RELATION_SOLVE_RESULT_KIND_FIELD: &str = "__풀이결과종류";
const RELATION_SOLVE_RESULT_SUCCESS: &str = "성공";
const RELATION_SOLVE_RESULT_FAILURE: &str = "실패";
const RELATION_SOLVE_VAR_FIELD: &str = "미지수";
const RELATION_SOLVE_VALUE_FIELD: &str = "값";
const RELATION_SOLVE_BINDINGS_FIELD: &str = "해";
const RELATION_SOLVE_REASON_FIELD: &str = "사유";
const NUMERIC_DIAG_RULE_ID_FACTOR_DECOMP_DEFERRED: &str = "L1-NUMERIC-01";
const NUMERIC_DIAG_REASON_FACTOR_DECOMP_DEFERRED: &str = "NUMERIC_FACTOR_DECOMP_DEFERRED";
const NUMERIC_DIAG_TAG_FACTOR_DECOMP_DEFERRED: &str = "numeric:factor:deferred";
const NUMERIC_DIAG_RULE_ID_FACTOR_ROUTE_SUMMARY: &str = "L1-NUMERIC-02";
const NUMERIC_DIAG_REASON_FACTOR_ROUTE_SUMMARY: &str = "NUMERIC_FACTOR_ROUTE_SUMMARY";
const NUMERIC_DIAG_TAG_FACTOR_ROUTE_SUMMARY: &str = "numeric:factor:routes";
const NUMERIC_FACTOR_ROUTE_SUMMARY_RESOURCE_KEY: &str = "수진단.곱수경로집계";
const NUMERIC_FACTOR_ROUTE_TOTAL_RESOURCE_KEY: &str = "수진단.곱수호출수";
const NUMERIC_FACTOR_BITS_MIN_RESOURCE_KEY: &str = "수진단.곱수비트최소";
const NUMERIC_FACTOR_BITS_MAX_RESOURCE_KEY: &str = "수진단.곱수비트최대";
const NUMERIC_FACTOR_BITS_SUM_RESOURCE_KEY: &str = "수진단.곱수비트합";
const NUMERIC_FACTOR_POLICY_RESOURCE_KEY: &str = "수진단.곱수정책";
const FACTOR_DECOMP_STATUS_KEY: &str = "분해상태";
const FACTOR_DECOMP_ROUTE_KEY: &str = "분해경로";
const FACTOR_DECOMP_BITS_KEY: &str = "분해비트수";
const FACTOR_DECOMP_STATUS_DONE: &str = "완료";
const FACTOR_DECOMP_STATUS_DEFERRED: &str = "지연";
const FACTOR_DECOMP_DEFERRED_REASON_KEY: &str = "지연사유";
const FACTOR_DECOMP_DEFERRED_REASON_BIT_LIMIT: &str = "비트한계초과";
const FACTOR_DECOMP_DEFERRED_REASON_FACTOR_FAILED: &str = "분해실패";
const FACTOR_DECOMP_ROUTE_ZERO: &str = "zero";
const FACTOR_DECOMP_ROUTE_I64: &str = "i64";
const FACTOR_DECOMP_ROUTE_BIGINT: &str = "bigint";
const FACTOR_DECOMP_ROUTE_BIGINT_SMALL_PRIME: &str = "bigint:smallprime";
const FACTOR_DECOMP_ROUTE_BIGINT_POLLARD: &str = "bigint:pollard";
const FACTOR_DECOMP_ROUTE_BIGINT_FALLBACK: &str = "bigint:fallback";
const FACTOR_DECOMP_ROUTE_BIGINT_MIXED: &str = "bigint:mixed";
const FACTOR_DECOMP_ROUTE_DEFERRED_BIT_LIMIT: &str = "deferred:bitlimit";
const FACTOR_DECOMP_ROUTE_DEFERRED_FACTOR_FAILED: &str = "deferred:factorfailed";
const FACTOR_BIGINT_FACTOR_BITS_LIMIT: usize = 512;
const FACTOR_POLLARD_MAX_ITERS: usize = 200_000;
const FACTOR_POLLARD_C_SEED_LIMIT: u64 = 64;
const FACTOR_POLLARD_X0_SEEDS: [u64; 6] = [2, 3, 5, 7, 11, 13];
const FACTOR_TRIAL_FALLBACK_LIMIT: u64 = 1_000_000;
const FACTOR_SMALL_PRIMES: [u64; 25] = [
    3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97,
    101,
];
#[cfg(test)]
thread_local! {
    static FACTOR_POLLARD_MAX_ITERS_OVERRIDE: Cell<Option<usize>> = const { Cell::new(None) };
    static FACTOR_TRIAL_FALLBACK_LIMIT_OVERRIDE: Cell<Option<u64>> = const { Cell::new(None) };
}

#[cfg(test)]
mod w1c2_i2_ddnrunner_dispatch_tests {
    include!("../tests/ddn_execution_concurrency_w1c2_ddnrunner_dispatch.rs");
    w1c2_i2_ddnrunner_dispatch_tests!();
}
mod grid_game_values;
use grid_game_values::{
    moved_grid_cells, moved_grid_coordinate, std_falling_piece_placement,
    STD_GRID_KIND,
    STD_BLOCK_PIECE_KIND,
    STD_RANDOM_BAG_KIND,
    STD_RANDOM_BAG_DRAW_KIND,
    STD_RANDOM_BAG_KIND_FIELD,
    STD_RANDOM_BAG_REMAINING_FIELD,
    STD_RANDOM_BAG_VALUE_FIELD,
    STD_RANDOM_BAG_BAG_FIELD,
    STD_GRID_GAME_STATE_KIND,
    STD_GRID_LINE_CLEAR_KIND,
    STD_FALLING_PIECE_KIND,
    STD_GRID_GAME_SCORE_KIND,
    STD_GRID_GAME_SESSION_KIND,
    STD_GRID_GAME_TICK_KIND,
    STD_GRID_GAME_NEXT_PIECE_KIND,
    STD_GRID_GAME_VIEW_SUMMARY_KIND,
    STD_GRID_GAME_HOLD_KIND,
    STD_GRID_GAME_HOLD_SWAP_KIND,
    STD_GRID_GAME_ROTATION_TRY_KIND,
    make_std_grid,
    std_grid_fields,
    std_grid_dims,
    std_grid_cells,
    std_grid_index,
    std_grid_inside,
    std_block_piece_cells_value,
    std_block_piece_cells_from_value,
    make_std_block_piece,
    std_block_piece_cells,
    std_block_piece_collides,
    std_block_piece_lock,
    make_std_random_bag,
    std_random_bag_fields,
    std_random_bag_list_field,
    std_random_bag_draw_once,
    is_allowed_grid_game_state,
    value_to_grid_game_state_name,
    make_std_grid_game_state,
    std_grid_game_state_fields,
    std_grid_game_state_state,
    std_grid_game_state_previous,
    std_grid_game_state_tick,
    tetromino_names,
    tetromino_cells,
    value_to_tetromino_name,
    std_grid_line_full_rows,
    std_grid_line_clear,
    make_std_falling_piece,
    std_falling_piece_parts,
    std_falling_piece_block,
    std_falling_piece_rotate,
    make_std_grid_game_score,
    std_grid_game_score_fields,
    std_score_int_field,
    std_grid_game_score_add,
    make_std_grid_game_session,
    std_grid_game_session_fields,
    std_session_field,
    std_grid_game_next_piece,
    make_std_grid_game_hold,
    std_grid_game_hold_fields,
    std_grid_game_hold_piece,
    std_grid_game_hold_used,
    std_grid_game_hold_swap,
    std_grid_game_placeable,
    std_grid_game_rotation_try,
    std_grid_game_apply_input,
    std_grid_game_tick,
    std_grid_game_view_cells,
    std_grid_game_ghost_piece,
    std_grid_game_view_text,
    std_grid_game_view_summary,
    std_grid_game_bogae_drawlist,
    std_grid_game_ghost_bogae_drawlist,
    std_grid_game_bogae_size,
    value_matches_any,
    std_grid_pathfind,
};

const STD_INPUT_MAP_KIND: &str = "표준.입력사상";
fn fixed_value(value: i64) -> Value {
    Value::Fixed64(Fixed64::from_i64(value))
}


fn expect_unit_value(value: &Value) -> Result<UnitValue, EvalError> {
    match value {
        Value::Fixed64(raw) => Ok(UnitValue {
            value: *raw,
            dim: UnitDim::NONE,
        }),
        Value::Unit(unit) => Ok(*unit),
        _ => Err("수 값이 필요합니다".to_string().into()),
    }
}

fn unit_value_to_runtime_value(value: UnitValue) -> Value {
    if value.dim == UnitDim::NONE {
        Value::Fixed64(value.value)
    } else {
        Value::Unit(value)
    }
}

fn ensure_same_unit_dim(left: &UnitValue, right: &UnitValue) -> Result<(), EvalError> {
    if left.dim != right.dim {
        return Err("단위 차원이 맞지 않습니다".to_string().into());
    }
    Ok(())
}

fn ensure_dimensionless_unit(value: &UnitValue) -> Result<(), EvalError> {
    if value.dim != UnitDim::NONE {
        return Err("무차원 수가 필요합니다".to_string().into());
    }
    Ok(())
}

fn checked_unit_mul(left: UnitValue, right: UnitValue) -> Result<UnitValue, EvalError> {
    if !left.is_dimensionless() || !right.is_dimensionless() {
        return left.checked_mul(right).map_err(unit_error);
    }
    Ok(UnitValue {
        value: left.value.checked_mul(right.value)?,
        dim: left.dim.add(right.dim),
    })
}

fn checked_unit_add(left: UnitValue, right: UnitValue) -> Result<UnitValue, EvalError> {
    if !left.is_dimensionless() || !right.is_dimensionless() {
        return left.add(right).map_err(unit_error);
    }
    Ok(UnitValue {
        value: left.value.checked_add(right.value)?,
        dim: left.dim,
    })
}

fn checked_unit_sub(left: UnitValue, right: UnitValue) -> Result<UnitValue, EvalError> {
    if !left.is_dimensionless() || !right.is_dimensionless() {
        return left.sub(right).map_err(unit_error);
    }
    Ok(UnitValue {
        value: left.value.checked_sub(right.value)?,
        dim: left.dim,
    })
}

fn checked_unit_div(left: UnitValue, right: UnitValue) -> Result<UnitValue, EvalError> {
    if !left.is_dimensionless() || !right.is_dimensionless() {
        return left.div(right).map_err(unit_error);
    }
    Ok(UnitValue { value: left.value.try_div(right.value)?, dim: UnitDim::NONE })
}

fn make_std_input_map(bindings: BTreeMap<String, Value>) -> Value {
    let mut fields = BTreeMap::new();
    fields.insert(
        "__kind".to_string(),
        Value::String(STD_INPUT_MAP_KIND.to_string()),
    );
    for (key, value) in bindings {
        fields.insert(key, value);
    }
    Value::Pack(fields)
}

fn std_input_map_fields(value: &Value) -> Result<BTreeMap<String, Value>, EvalError> {
    let Value::Pack(fields) = value else {
        return Err(EvalError::from("입력사상 인자가 필요합니다".to_string()));
    };
    if matches!(fields.get("__kind"), Some(Value::String(kind)) if kind == STD_INPUT_MAP_KIND) {
        return Ok(fields.clone());
    }
    Ok(fields.clone())
}

fn input_map_value_keys(map: &BTreeMap<String, Value>, action: &str) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(value) = map
        .get(action)
        .or_else(|| map.get(&format!("동작.{action}")))
        .or_else(|| map.get(&format!("키.{action}")))
    {
        match value {
            Value::String(text) => keys.push(text.clone()),
            Value::List(items) => {
                keys.extend(
                    items
                        .iter()
                        .map(value_to_string)
                        .filter(|key| !key.is_empty()),
                );
            }
            other => {
                let rendered = value_to_string(other);
                if !rendered.is_empty() {
                    keys.push(rendered);
                }
            }
        }
    }
    if keys.is_empty() {
        keys.extend(
            input_action_key_aliases(action)
                .iter()
                .map(|key| key.to_string()),
        );
    }
    keys
}

fn input_map_action_pressed(
    input: &InputState,
    map: &BTreeMap<String, Value>,
    action: &str,
) -> bool {
    input_map_value_keys(map, action)
        .iter()
        .any(|key| matches!(input_pressed(input, key), Value::Bool(true)))
}

fn seed_keyboard_state_resources(
    resources: &mut ValueBindings,
    prev_mask: u64,
    next_mask: u64,
) {
    let held = runtime_keys_to_tape_mask(next_mask);
    let previous = runtime_keys_to_tape_mask(prev_mask);
    for entry in project_keyboard_state(held, (!previous) & held, previous & !held) {
        if let SnapshotStateValue::Number(value) = entry.value {
            resources.insert(entry.key, Value::Fixed64(Fixed64::from_i64(value)));
        }
    }
}

#[derive(Clone, Debug)]
pub struct DdnParseWarning {
    pub code: String,
    pub message: String,
    pub span_start: usize,
    pub span_end: usize,
}

fn next_lambda_id() -> u64 {
    LAMBDA_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn encode_parse_mode(mode: ParseMode) -> u64 {
    match mode {
        ParseMode::SuccessorDefault => 1,
        ParseMode::HistoricalMigrationEvidence => 2,
    }
}

fn decode_parse_mode(value: u64) -> ParseMode {
    match value {
        1 => ParseMode::SuccessorDefault,
        2 => ParseMode::HistoricalMigrationEvidence,
        _ => ParseMode::SuccessorDefault,
    }
}

fn encode_age_target(age: AgeTarget) -> u64 {
    match age {
        AgeTarget::Age0 => 0,
        AgeTarget::Age1 => 1,
        AgeTarget::Age2 => 2,
        AgeTarget::Age3 => 3,
        AgeTarget::Age4 => 4,
        AgeTarget::Age5 => 5,
        AgeTarget::Age6 => 6,
        AgeTarget::Age7 => 7,
    }
}

fn decode_age_target(value: u64) -> AgeTarget {
    match value {
        0 => AgeTarget::Age0,
        1 => AgeTarget::Age1,
        2 => AgeTarget::Age2,
        3 => AgeTarget::Age3,
        4 => AgeTarget::Age4,
        5 => AgeTarget::Age5,
        6 => AgeTarget::Age6,
        7 => AgeTarget::Age7,
        _ => AgeTarget::Age3,
    }
}

pub fn default_parse_mode() -> ParseMode {
    decode_parse_mode(DEFAULT_PARSE_MODE.load(Ordering::Relaxed))
}

pub fn set_default_parse_mode(mode: ParseMode) {
    DEFAULT_PARSE_MODE.store(encode_parse_mode(mode), Ordering::Relaxed);
}

pub fn default_age_target() -> AgeTarget {
    decode_age_target(DEFAULT_AGE_TARGET.load(Ordering::Relaxed))
}

pub fn set_default_age_target(age: AgeTarget) {
    DEFAULT_AGE_TARGET.store(encode_age_target(age), Ordering::Relaxed);
}

#[derive(Clone)]
pub struct DdnProgram {
    legacy_replay_display_only: bool,
    legacy_pack_display: bool,
    legacy_unit_diagnostic: bool,
    legacy_recording_root_once: bool,
    legacy_original_prefix: Option<(usize, usize)>,
    compatibility_source_text: Option<Arc<str>>,
    legacy_comment_locations: Option<Arc<crate::preprocess::LegacyCommentLocations>>,
    source_identity: String,
    source_capture: Option<crate::source_snapshot_admission::SourceCapture>,
    temporary_source_profile: [&'static str; 2],
    source_j1_profile: Option<ddonirang_lang::ddl::CheckedJ1Profile>,
    #[cfg(test)]
    english_trial: bool,
    linked_entry_source: Option<Arc<crate::local_project::LinkedEntrySource>>,
    // Linked compiler text is used for location projection and lexical scope.
    // It carries no source admission ordinal or provider read authority.
    linked_compiler_text: Option<Arc<str>>,
    embedded_gaji_canonical_source: Option<String>,
    embedded_gaji_reparseable_source: Option<String>,
    public_callable_context: Option<Arc<ddonirang_lang::parser::RegisteredPublicCallableContext>>,
    public_callable_authored_owner: Option<Arc<crate::authored_project::PublicCallableAuthoredContext>>,
    public_callable_canonical_source: Option<String>,
    first_callable_context: Option<Arc<ddonirang_lang::parser::RegisteredFirstCallableContext>>,
    first_callable_authored_owner: Option<Arc<crate::authored_project::FirstCallableAuthoredContext>>,
    first_callable_canonical_source: Option<String>,
    saved_project_sources: Option<Arc<crate::project_revision_envelope_supply::VerifiedSavedV25Sources>>,
    logic_source_scopes:Option<Arc<BTreeMap<ddonirang_lang::NodeId,crate::authored_project::registration::CheckedLogicSourceScope>>>,
    /// Present only when the executed program differs from the written one.
    authored_program: Option<Arc<CanonProgram>>,
    #[allow(dead_code)]
    program: CanonProgram,
    functions: HashMap<String, SeedDef>,
    products: HashMap<String, SeedDef>,
    record_schemas: ddonirang_lang::runtime::RecordSchemas,
    nominal_constructors:BTreeMap<NodeId,crate::authored_project::registration::ResolvedConstructorV1>,
    registered_atom_literals:BTreeMap<NodeId,ddonirang_core::platform::RegisteredAtomValueV1>,
    result_output_type_plan:Option<Arc<crate::registered_atom_contract::output_evidence::OutputTypePlanV1>>,
    temporary_registration:Option<Arc<crate::authored_project::registration::temporary::TemporaryRegisteredSource>>,
    nominal_source_registration:Option<Arc<crate::authored_project::registration::nominal_source::RegisteredNominalSource>>,
    temporary_subject_bootstrap:Option<crate::unit_wire::subject_execution::SubjectExecutionStage>,
    registered_nominal_catalog:Option<Arc<crate::authored_project::registration::SavedNominalCatalogV1>>,
    registered_atom_contracts:Arc<Vec<crate::registered_atom_contract::RecordedAtomContract>>,
    ordinary_overloads: HashMap<String, Vec<SeedDef>>,
    ordinary_callable_admission_evidence:
        Vec<ddonirang_lang::OrdinaryCallableAdmissionEvidence>,
    root_stmts: Vec<ddonirang_lang::Stmt>,
    derived_plan: Arc<persistent_dependencies::DerivedPlan>,
    top_level_decl_names: HashSet<String>,
    root_world_names: std::sync::OnceLock<Arc<std::collections::BTreeSet<String>>>,
    hooked_seeds: std::sync::OnceLock<Arc<Vec<(String, bool)>>>,
    root_branch_names: std::sync::OnceLock<Arc<crate::branch_names::BranchNames>>,
    #[allow(dead_code)]
    file_meta: FileMeta,
    parse_warnings: Vec<DdnParseWarning>,
    configured_madi: Option<u64>,
    public_observation_source_refs: HashMap<NodeId, OriginalObservationFieldRef>,
    public_observation_logical_path: String,
    numeric_constraint_plan: Option<Arc<crate::numeric_constraint_plan::NumericConstraintPlan>>,
    piecewise_calculations: Arc<piecewise_calculation::CheckedCalculations>,
    identity_calculations: Arc<structure_identity_calculation::IdentityCalculations>,
    host_numeric_supply:Option<crate::runtime_surface::BogaeHostNumericSupply>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalObservationFieldRef {
    name: String,
    /// The file that holds the field, when it is not the program's own path.
    path: Option<String>,
    start: usize,
    end: usize,
}

mod lifecycle_execution;
use lifecycle_execution::{CompatibilityLifecycle, PendingLifecycleCommit};
mod program_lifecycle;
mod structure_identity_calculation;
pub(crate) use program_lifecycle::verify_piecewise_saved_definition;
mod saved_program_rebuild;
pub(crate) use saved_program_rebuild::RequestScope as SavedProgramRebuildScope;
pub(crate) use saved_program_rebuild::canonical_definition_program;

mod source_validation;
pub use source_validation::{extract_setting_madi};
pub(crate) use source_validation::{authored_top_level_decl_names, first_lifecycle_hook, source_calls};
pub(crate) use persistent_dependencies::{nested_bodies, read_names, target_root};
use source_validation::{validate_v25_known_infix_operand_types, scan_original_public_observation_fields, token_observation_name, collect_public_observation_fields, collect_top_level_decl_names, enforce_regex_age_gate, enforce_assertion_age_gate, enforce_state_machine_age_gate, enforce_quantifier_age_gate};

mod internal_reactions;
pub use internal_reactions::{InternalReactionProgram, InternalReactionOperation, InternalEffectIntent, ReactionProviderPatchCandidate, ReactionGroupCommitCandidate, InternalReactionFailure, InternalReactionSuccess, InternalReactionPrepared, InternalTypedReactionRuntime};
use internal_reactions::{map_internal_occurrence_failure, internal_reaction_failure_to_eval, evaluate_internal_program, merge_internal_candidates, internal_hash_text, internal_world_digest, internal_reaction_group_digest};

#[derive(Debug, Clone)]
struct InternalDdnRunnerDispatchState {
    provider_registry: ReactionProviderRegistry<InternalReactionProgram>,
    reached_registration_override: Option<Vec<ProviderRegistrationIdentity>>,
    runtime: InternalTypedReactionRuntime,
    execution_identity: ExecutionInstanceIdentity,
    occurrence_counter: u64,
    last_success: Option<InternalReactionSuccess>,
    commit_events: Vec<String>,
    effect_sink_observations: Rc<Vec<InternalEffectSinkObservation>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InternalEffectSinkObservation {
    identity: String,
    committed_world: BTreeMap<String, String>,
    committed_revision: u64,
    route_frame_committed: bool,
}

impl Default for InternalDdnRunnerDispatchState {
    fn default() -> Self {
        Self {
            provider_registry: ReactionProviderRegistry::default(),
            reached_registration_override: None,
            runtime: InternalTypedReactionRuntime::default(),
            execution_identity: ExecutionInstanceIdentity::derive(
                "ddn-runner-default-empty-provider-registry",
            ),
            occurrence_counter: 0,
            last_success: None,
            commit_events: Vec::new(),
            effect_sink_observations: Rc::new(Vec::new()),
        }
    }
}

pub struct DdnRunner {
    capture_contract_conditions: bool,
    coalesce_logical_cells: bool,
    final_cells_for_step: bool,
    subject_bootstrap:Option<crate::unit_wire::subject_execution::SubjectExecutionStage>,
    tuple_type_plan: Rc<crate::tuple_saved_type_plan::TupleSavedTypePlan>,
    program: DdnProgram,
    update_name: String,
    named_entry_after_definitions: bool,
    bogae_activation_requested: bool,
    bogae_entry: Option<String>,
    authored_bogae: Option<crate::authored_bogae::Activation>,
    authored_bogae_archive_digest: Option<[u8; 32]>,
    bogae_history: crate::bogae_time::SceneHistory,
    table_selection_history: Option<crate::bogae_time::TableSelectionTimeline>,
    prev_keys_pressed: u64,
    project_asset_registry: Option<Arc<gate0_registry::ProjectAssetRegistry>>,
    source_bound_binary_assets: Option<Arc<crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets>>,
    work_cost: Rc<RefCell<WorkCostMeter>>,
    ordinary_slice_budget: Option<Rc<WorkSliceBudget>>,
    ordinary_pending_pause: Option<expression_execution::SealedEvaluatorPause>,
    ordinary_pause_parent: Option<[u8; 32]>,
    ordinary_handed_off: bool,
    async_queue_capacity: usize,
    internal_dispatch: InternalDdnRunnerDispatchState,
    lifecycle_active: (Option<usize>,Option<usize>),
    lifecycle_pending: Option<PendingLifecycleCommit>,
    // Present only for the finite PreV25 closed-project executor.
    legacy_condition_edges: Option<BTreeSet<NodeId>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTransitionRecord {
    pub madi: u64,
    pub origin: String,
    pub from: String,
    pub to: String,
    pub message: String,
    pub guard_name: Option<String>,
    pub action_name: Option<String>,
}

type ContractConditionSpans = Vec<(SourceSpan, SourceSpan)>;

pub struct DdnRunOutput {
    pub(crate) start_occurrences: Option<u64>,
    pub(crate) contract_condition_spans: ContractConditionSpans,
    pub(crate) result_emissions: crate::replay_evidence::StagedResultEmissionsV1,
    /// Explicit UTF-8 decoding provenance, separate from display and world state.
    pub explicit_nfc_provenance: Vec<(NodeId, ddonirang_core::bytes::NfcDecodeProvenance)>,
    /// A3-P1: typed display sidecar; never a world resource or input authority.
    pub display_outputs: Vec<crate::output_display::OutputDisplay>,
    /// Display only, in cancellation order. Never replay into the world or output log.
    pub cancelled_output_texts: Vec<Vec<String>>,
    /// Indexed like display_outputs. It is for the current human presenter,
    /// never for a structured response, receipt or restored state.
    pub(crate) rational_outputs: Vec<Option<crate::output_display::CapturedExactNumber>>,
    pub bogae_projection: Option<serde_json::Value>,
    pub(crate) table_selections: crate::bogae_projection::BoundTableSelections,
    pub patch: Patch,
    /// 실제 실행 중 읽은 입력 필드. 세계 상태에는 넣지 않는다.
    pub input_reads: BTreeSet<String>,
    pub resources: HashMap<String, Value>,
    /// 성공적으로 commit된 현재 마디의 공개 관찰 event.
    ///
    /// 선언 순서는 곧 wire 순서다. state resource에 넣지 않으므로 state hash에는
    /// 참여하지 않으며, 이후 trace/view hash 계층이 이 값을 소비한다.
    pub public_observations: Vec<PublicObservationEvent>,
    #[allow(dead_code)]
    pub state_transitions: Vec<StateTransitionRecord>,
    pub work_cost: WorkCostReceipt,
}

pub(crate) struct PreparedDdnUpdate {
    pub(crate) output: DdnRunOutput,
    keys_pressed: u64,
    commit: Option<PreparedDdnCommit>,
}

struct PreparedDdnCommit {
    madi: u64,
    scene: Option<(serde_json::Value, usize)>,
    table_selection_history: Option<crate::bogae_time::TableSelectionTimeline>,
    internal_dispatch: InternalDdnRunnerDispatchState,
    legacy_condition_edges: Option<BTreeSet<NodeId>>,
    lifecycle: Option<PendingLifecycleCommit>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PublicObservationEvent {
    pub committed_madi: u64,
    /// 같은 committed 마디 안에서 새 공개 관찰문이 시작되는 경계.
    ///
    /// 배열 순번이나 사용자 의미 ID가 아니라 AST 문장 실행 경계다. trace는
    /// 이 경계를 사용해 서로 다른 필드 집합을 한 행으로 임의 병합하지 않는다.
    pub starts_observation_event: bool,
    pub name: String,
    /// DDN 이름과 함께 의미 정체성을 이루는 정확한 원문 위치.
    pub source_ref: String,
    pub source_start: usize,
    pub source_end: usize,
    pub dtype: String,
    pub unit: String,
    pub format: String,
    pub value_canon: String,
    pub value_text: String,
    /// 봉인 dataset scalar에서 직접 이어진 경우에만 존재하는 Rust provenance.
    ///
    /// UI는 이 target과 검증된 evidence inspection을 결합할 수 있지만 값이나
    /// 과목 이름으로 target을 추정해서는 안 된다.
    pub dataset_target: Option<PublicObservationDatasetTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PublicObservationDatasetTarget {
    pub dataset_content_sha256: String,
    pub row_source_ordinal: u64,
    pub column_name: String,
}

fn parse_state_transition_tag(tag: &str) -> Option<(String, String)> {
    let body = tag.strip_prefix("state_transition:")?;
    let (from, to) = body.split_once("->")?;
    Some((from.to_string(), to.to_string()))
}

fn parse_state_transition_text(text: Option<&str>) -> (Option<String>, Option<String>) {
    let mut guard_name = None;
    let mut action_name = None;
    let Some(text) = text else {
        return (None, None);
    };
    for part in text.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("guard=") {
            let value = value.trim();
            if !value.is_empty() && value != "-" {
                guard_name = Some(value.to_string());
            }
        } else if let Some(value) = part.strip_prefix("action=") {
            let value = value.trim();
            if !value.is_empty() && value != "-" {
                action_name = Some(value.to_string());
            }
        }
    }
    (guard_name, action_name)
}

fn collect_state_transition_records(ops: &[PatchOp]) -> Vec<StateTransitionRecord> {
    ops.iter()
        .filter_map(|op| match op {
            PatchOp::EmitSignal {
                signal: Signal::Diag { event },
                ..
            } if event.rule_id == "L1-STATE-01" && event.reason == "STATE_TRANSITION" => {
                let expr = event.expr.as_ref()?;
                let (from, to) = parse_state_transition_tag(&expr.tag)?;
                let (guard_name, action_name) = parse_state_transition_text(expr.text.as_deref());
                Some(StateTransitionRecord {
                    madi: event.madi,
                    origin: event.origin.clone(),
                    from,
                    to,
                    message: event.message.clone().unwrap_or_default(),
                    guard_name,
                    action_name,
                })
            }
            _ => None,
        })
        .collect()
}

// Internal, non-identifier resource. Only a completed transaction publishes it.
const WORK_ENDED: &str = "#ddn.work.ended.v1";

pub(crate) fn work_ended(world: &NuriWorld) -> bool {
    matches!(world.get_resource_value(WORK_ENDED), Some(ResourceValue::Bool(true)))
}

pub(crate) struct SavedTupleRestorePlan {
    plan: crate::tuple_saved_type_plan::TupleSavedTypePlan,
    source_records: Vec<ddonirang_core::platform::RecordFieldType>,
    allows_work_end: bool,
    ordinary_scalar_only: bool,
}

impl SavedTupleRestorePlan {
    pub(crate) fn small_integer_positions(&self, world: &NuriWorld) -> std::collections::BTreeMap<String,std::collections::BTreeSet<usize>> {
        let mut positions = std::collections::BTreeMap::new();
        // A standalone JSON snapshot has no saved-project small-integer
        // position table. The scalar-only plan is for value admission only.
        if self.ordinary_scalar_only { return positions; }
        for (name, value) in world.resource_fixed64_entries() {
            if let Some(kind) = self.plan.integer_storage_kind(&name) {
                let leaves = ResourceValue::Fixed64(value).saved_small_integer_positions(kind);
                if !leaves.is_empty() { positions.insert(name, leaves); }
            }
        }
        for (name, value) in world.resource_value_iter() {
            // Root fixed64 resources have their own logical lane. Never
            // move a raw value-lane scalar into it based on magnitude.
            if !matches!(value,ResourceValue::Fixed64(_)) {
                if let Some(kind) = self.plan.integer_storage_kind(name) {
                    let leaves = value.saved_small_integer_layout_with_records(Some(kind), |fields| {
                        self.source_records.iter().any(|schema| matches!(schema,
                            ddonirang_core::platform::RecordFieldType::Record { fields: source } if source == fields))
                    }).1;
                    if !leaves.is_empty() { positions.insert(name.to_owned(), leaves); }
                }
            }
        }
        positions
    }
    pub(crate) fn restore_ordinary_display(&self, tag: &str, value: &mut ResourceValue) -> bool {
        self.ordinary_scalar_only && self.plan.restore_read_display(tag, value)
    }

    pub(crate) fn admit_resource(&self, tag: &str, value: &ResourceValue) -> Result<(), String> {
        if self.ordinary_scalar_only {
            if self.plan.admits_read_numbers(tag, value) { return Ok(()); }
            if matches!(value, ResourceValue::List(_)) {
                use ddonirang_core::platform::RecordFieldType as R;
                let kind = self.plan.storage_expected(tag)
                    .filter(|kind| matches!(kind, R::Applied { name, args } if name == "차림" && args.len() == 1))
                    .ok_or("E_TUPLE_PERSISTENCE_UNBOUND: 차림의 원문 위치씨가 없습니다")?;
                return crate::unit_wire::validate_saved_value_type(value, kind)
                    .map_err(|_| "E_TUPLE_PERSISTENCE_UNBOUND: 차림의 칸과 원문 위치씨가 다릅니다".to_owned());
            }
            if !matches!(value, ResourceValue::RationalV1(_) | ResourceValue::ExactNumberV1(_)) {
                return Err("E_TUPLE_PERSISTENCE_UNBOUND: 단일 원문은 나눔수·정확수 값만 복원할 수 있습니다".into());
            }
            if let Some(kind) = self.plan.storage_expected(tag) {
                // A successful optional number call stores the actual scalar,
                // not an optional container. Keep the source owner narrow.
                use ddonirang_core::platform::RecordFieldType as R;
                if matches!(value, ResourceValue::RationalV1(_))
                    && matches!(kind, R::Applied { name, args } if name == "있없"
                        && matches!(args.as_slice(), [R::Named { name }] if name == "수"))
                {
                    return Ok(());
                }
                return crate::unit_wire::validate_saved_value_type(value, kind)
                    .map_err(|_| "E_TUPLE_PERSISTENCE_UNBOUND: 복원 값이 원문의 수 종류와 다릅니다".to_owned());
            }
            if self.plan.written_without_kind(tag) && crate::unit_wire::saved_exact_only_in_entries(value) {
                return Ok(());
            }
            return Err("E_TUPLE_PERSISTENCE_UNBOUND: 원문의 자원 결속을 확인할 수 없습니다".into());
        }
        if tag == WORK_ENDED {
            return if self.allows_work_end && matches!(value, ResourceValue::Bool(true)) {
                Ok(())
            } else { Err("E_WORK_END_STATE: 작품 종료 기록이 맞지 않습니다".into()) };
        }
        if self.plan.equation_result(tag) { return equation_saved_value::validate_saved(value); }
        if (self.plan.written_without_kind(tag) || tag == BOGAE_DRAWLIST_RESOURCE) && crate::unit_wire::saved_exact_only_in_entries(value) { return Ok(()); }
        let kind = self.plan.storage_expected(tag).ok_or("E_TUPLE_PERSISTENCE_UNBOUND: 저장 원문의 유일한 자원 결속·위치씨를 확인할 수 없습니다")?;
        crate::unit_wire::validate_saved_value_type(value, kind)
            .map_err(|_| "E_TUPLE_PERSISTENCE_UNBOUND: 복원 값이 원문에 결속된 위치씨와 다릅니다".to_owned())
    }
}

mod runner_execution;

// Entries are immutable once appended. Snapshots share their payloads while
// retaining independent prefix membership and the existing rollback flow.
// Every statement takes a snapshot, and a loop appends a change each time a
// world name is stored. Full parts are therefore shared whole, so a snapshot
// copies only the short last part however long the log has become.
#[derive(Clone, Debug, Default, PartialEq)]
struct PatchLog {
    // A plain output log can borrow the committed prefix for one madi.
    // The first operation and prefix length travel with rollback snapshots.
    output_start: Option<(usize, usize)>,
    full: Arc<Vec<Arc<Vec<Arc<PatchOp>>>>>,
    last: Vec<Arc<PatchOp>>,
    /// How each resource name was changed, so that storing a name again does
    /// not have to read the log from its end.
    changed: Arc<HashMap<String, u8>>,
    coalesce_logical_cells: bool,
    fixed_cells: BTreeMap<String, BTreeMap<usize, Fixed64>>,
}

impl PatchLog {
    const PART: usize = 64;
    // Lanes written since the newest removal of the name.
    const FIXED: u8 = 1;
    const HANDLE: u8 = 2;
    const VALUE: u8 = 4;
    const JSON: u8 = 8;
    // Seen anywhere in the log.
    const REMOVED: u8 = 16;
    const STORED: u8 = 32;

    fn note(&mut self, op: &PatchOp) {
        let (tag, lane) = match op {
            PatchOp::SetResourceFixed64 { tag, .. } => (tag, Self::FIXED | Self::STORED),
            PatchOp::SetResourceHandle { tag, .. } => (tag, Self::HANDLE | Self::STORED),
            PatchOp::SetResourceValue { tag, .. } => (tag, Self::VALUE | Self::STORED),
            PatchOp::SetResourceJson { tag, .. } => (tag, Self::JSON),
            PatchOp::RemoveResource { tag } => (tag, Self::REMOVED),
            _ => return,
        };
        self.fixed_cells.remove(tag);
        self.note_lane(tag, lane);
    }
    fn note_lane(&mut self, tag: &str, lane: u8) {
        let old = self.marks(tag);
        let new = if lane == Self::REMOVED { (old & Self::STORED) | Self::REMOVED } else { old | lane };
        // A name keeps its lane through a loop, so the shared table is rarely copied.
        if new != old { Arc::make_mut(&mut self.changed).insert(tag.to_owned(), new); }
    }
    fn marks(&self, name: &str) -> u8 { self.changed.get(name).copied().unwrap_or(0) }
    /// Whether `name` was stored in another lane after its newest removal.
    /// The lanes are 0 for fixed64, 1 for a handle and 2 for a value.
    fn stored_in_other_lane(&self, name: &str, lane: u8) -> bool {
        self.marks(name) & (Self::FIXED | Self::HANDLE | Self::VALUE | Self::JSON) & !(1 << lane) != 0
    }
    fn removed(&self, name: &str) -> bool { self.marks(name) & Self::REMOVED != 0 }
    fn stored(&self, name: &str) -> bool { self.marks(name) & Self::STORED != 0 }

    fn push(&mut self, op: PatchOp) {
        self.note(&op);
        self.last.push(Arc::new(op));
        if self.last.len() == Self::PART {
            Arc::make_mut(&mut self.full).push(Arc::new(std::mem::take(&mut self.last)));
        }
    }
    // Only the private single-file logical owner may omit intermediate
    // resource payloads. A regular write supersedes any pending cells.
    fn stage_fixed_cell(&mut self, name: &str, index: usize, value: Fixed64) {
        self.note_lane(name, Self::VALUE | Self::STORED);
        self.fixed_cells.entry(name.to_owned()).or_default().insert(index, value);
    }

    fn settle_fixed_cells(&mut self, resources: &ValueBindings) -> Result<(), String> {
        if self.fixed_cells.is_empty() {
            return Ok(());
        }
        let mut complete = Vec::with_capacity(self.fixed_cells.len());
        for (name, cells) in &self.fixed_cells {
            let Some(Value::List(items)) = resources.get(name) else {
                return Err("E_LOGICAL_CELL_STATE: 차림의 현재 값이 없습니다".into());
            };
            for (&index, &number) in cells {
                if !matches!(items.get(index), Some(Value::Fixed64(actual)) if *actual == number) {
                    return Err("E_LOGICAL_CELL_STATE: 바뀐 칸과 현재 값이 다릅니다".into());
                }
            }
            let mut stored = Vec::with_capacity(items.len());
            for item in items {
                let Value::Fixed64(number) = item else {
                    return Err("E_LOGICAL_CELL_STATE: 차림의 원소 씨가 바뀌었습니다".into());
                };
                stored.push(ResourceValue::Fixed64(*number));
            }
            complete.push((name.clone(), ResourceValue::List(stored)));
        }
        self.fixed_cells.clear();
        for (tag, value) in complete {
            if let Some(at) = self.last_value_at(&tag) {
                self.replace_value_at(at, &tag, value);
            } else {
                self.push(PatchOp::SetResourceValue { tag, value });
            }
        }
        Ok(())
    }
    fn clear(&mut self) { *self = Self::default(); }
    fn len(&self) -> usize { self.full.len() * Self::PART + self.last.len() }
    fn is_empty(&self) -> bool { self.len() == 0 && self.fixed_cells.is_empty() }
    fn iter(&self) -> impl DoubleEndedIterator<Item = &PatchOp> {
        self.full.iter().flat_map(|part| part.iter()).chain(self.last.iter()).map(Arc::as_ref)
    }
    /// Where the newest staged change of `name` is, if it stored a value.
    fn last_value_at(&self, name: &str) -> Option<usize> {
        let (back, op) = self.iter().rev().enumerate().find(|(_, op)| matches!(op,
            PatchOp::SetResourceValue { tag, .. } | PatchOp::RemoveResource { tag }
            | PatchOp::SetResourceFixed64 { tag, .. } | PatchOp::SetResourceHandle { tag, .. }
            | PatchOp::SetResourceJson { tag, .. } if tag == name))?;
        matches!(op, PatchOp::SetResourceValue { .. }).then(|| self.len() - 1 - back)
    }
    /// Give the newest stored value of `name` another value in the same place.
    fn replace_last_value(&mut self, name: &str, value: ResourceValue) {
        let Some(at) = self.last_value_at(name) else { return; };
        self.replace_value_at(at, name, value);
    }
    fn replace_value_at(&mut self, at: usize, name: &str, value: ResourceValue) {
        let op = Arc::new(PatchOp::SetResourceValue { tag: name.to_owned(), value });
        match at.checked_sub(self.full.len() * Self::PART) {
            Some(place) => self.last[place] = op,
            None => {
                let part = &mut Arc::make_mut(&mut self.full)[at / Self::PART];
                Arc::make_mut(part)[at % Self::PART] = op;
            }
        }
    }
    fn last_value(&self, name: &str) -> Option<&ResourceValue> {
        let at = self.last_value_at(name)?;
        let op = match at.checked_sub(self.full.len() * Self::PART) {
            Some(place) => &self.last[place],
            None => &self.full[at / Self::PART][at % Self::PART],
        };
        match op.as_ref() { PatchOp::SetResourceValue { value, .. } => Some(value), _ => None }
    }
    fn extend(&mut self, ops: impl IntoIterator<Item = PatchOp>) {
        for op in ops { self.push(op); }
    }
    fn into_owned(self) -> Vec<PatchOp> {
        debug_assert!(self.fixed_cells.is_empty());
        Arc::unwrap_or_clone(self.full).into_iter().flat_map(Arc::unwrap_or_clone).chain(self.last)
            .map(Arc::unwrap_or_clone).collect()
    }
}

#[cfg(test)]
mod shared_patch_log {
    use super::*;

    fn lane(op: &PatchOp, name: &str) -> Option<u8> {
        match op {
            PatchOp::SetResourceFixed64 { tag, .. } if tag == name => Some(0),
            PatchOp::SetResourceValue { tag, .. } if tag == name => Some(2),
            PatchOp::SetResourceJson { tag, .. } if tag == name => Some(9),
            _ => None,
        }
    }
    fn is_removal(op: &PatchOp, name: &str) -> bool {
        matches!(op, PatchOp::RemoveResource { tag } if tag == name)
    }

    /// The same steps on the log and on a plain list, with snapshots taken and
    /// put back on both sides of a full part.
    #[test]
    fn a_long_log_reads_and_rolls_back_like_one_list() {
        let names = ["가", "나", "output_log"];
        let step = |n: usize| {
            let tag = names[n % 3].to_string();
            match n * 7 % 11 {
                0 => PatchOp::RemoveResource { tag },
                1 | 2 => PatchOp::SetResourceJson { tag, json: n.to_string() },
                3..=5 => PatchOp::SetResourceValue { tag, value: ResourceValue::String(n.to_string()) },
                _ => PatchOp::SetResourceFixed64 { tag, value: Fixed64::from_i64(n as i64) },
            }
        };
        let same = |log: &PatchLog, plain: &[PatchOp]| {
            assert_eq!(log.len(), plain.len());
            assert_eq!(log.is_empty(), plain.is_empty());
            assert!(log.iter().eq(plain.iter()));
            assert!(log.iter().rev().eq(plain.iter().rev()));
            for name in names {
                for mine in 0..3u8 {
                    let other = plain.iter().rev().take_while(|op| !is_removal(op, name))
                        .any(|op| lane(op, name).is_some_and(|lane| lane != mine));
                    assert_eq!(log.stored_in_other_lane(name, mine), other, "{name} {mine}");
                }
                assert_eq!(log.removed(name), plain.iter().any(|op| is_removal(op, name)));
                assert_eq!(log.stored(name), plain.iter().any(|op| matches!(lane(op, name), Some(0 | 2))));
                let newest = plain.iter().rev().find(|op| is_removal(op, name) || lane(op, name).is_some());
                let value = newest.and_then(|op| match op { PatchOp::SetResourceValue { value, .. } => Some(value), _ => None });
                assert_eq!(log.last_value(name), value);
            }
        };
        let (mut log, mut plain) = (PatchLog::default(), Vec::new());
        let mut kept = vec![(log.clone(), plain.clone())];
        for n in 0..5 * PatchLog::PART {
            log.push(step(n));
            plain.push(step(n));
            if n % 13 == 0 {
                let value = ResourceValue::String(format!("새 {n}"));
                log.replace_last_value("output_log", value.clone());
                if let Some(at) = plain.iter().rposition(|op| is_removal(op, "output_log") || lane(op, "output_log").is_some()) {
                    if let PatchOp::SetResourceValue { value: old, .. } = &mut plain[at] { *old = value; }
                }
            }
            if n % 31 == 0 { kept.push((log.clone(), plain.clone())); }
            if n % 97 == 96 { (log, plain) = kept[kept.len() - 2].clone(); }
            same(&log, &plain);
        }
        assert!(log.len() > 2 * PatchLog::PART);
        for (log, plain) in &kept { same(log, plain); }
        assert_eq!(log.clone().into_owned(), plain);
        log.clear();
        assert_eq!(log, PatchLog::default());
    }
}

// Binding payloads are immutable. Snapshots share their values while
// replacement and removal change only the owning map.
// The last part holds names stored before the madi's first statement, such as
// every key's state. All snapshots share it; a newer value in the first part
// comes before it, and a removal takes the name out of both.
#[derive(Clone, Debug, Default)]
struct ValueBindings(
    HashMap<String, Arc<Value>>, Vec<HashMap<String, Option<Arc<Value>>>>, Option<Arc<HashMap<String, Arc<Value>>>>,
);

impl ValueBindings {
    /// Everything stored so far becomes the part that snapshots share.
    fn share_current(&mut self) {
        // Taking the table, not draining it: a drained one keeps its room, and
        // every copy of it would be as large as before.
        let stored = std::mem::take(&mut self.0);
        if !stored.is_empty() { Arc::make_mut(self.2.get_or_insert_with(Arc::default)).extend(stored); }
    }

    fn lookup(&self, name: &str) -> Option<&Arc<Value>> {
        self.0.get(name).or_else(|| self.2.as_ref()?.get(name))
    }

    fn entries(&self) -> impl Iterator<Item = (&String, &Arc<Value>)> {
        self.0.iter().chain(self.2.iter().flat_map(|shared| shared.iter())
            .filter(move |(name, _)| !self.0.contains_key(name.as_str())))
    }

    fn take(&mut self, name: &str) -> Option<Arc<Value>> {
        let shared = self.2.as_mut().filter(|shared| shared.contains_key(name))
            .and_then(|shared| Arc::make_mut(shared).remove(name));
        self.0.remove(name).or(shared)
    }

    /// Put a rolled-back name exactly as it was, without recording a change.
    fn put_back(&mut self, name: String, old: Option<Arc<Value>>) {
        if let Some(value) = old { self.0.insert(name, value); } else { self.take(&name); }
    }

    /// One plain table again, for the rare walks that may drop any name.
    fn flatten(&mut self) {
        if let Some(shared) = self.2.take() {
            for (name, value) in Arc::unwrap_or_clone(shared) { self.0.entry(name).or_insert(value); }
        }
    }

    fn begin_changes(&mut self) {
        self.1.push(HashMap::new());
    }

    fn record_change(&mut self, name: &str) {
        if self.1.last().is_some_and(|changes| !changes.contains_key(name)) {
            let old = self.lookup(name).cloned();
            self.1.last_mut().expect("a change boundary is open").insert(name.to_owned(), old);
        }
    }

    fn finish_changes(&mut self, undo: bool) {
        let changes = self.1.pop().expect("a change boundary must be open");
        if undo {
            for (name, old) in changes { self.put_back(name, old); }
        } else if let Some(parent) = self.1.last_mut() {
            for (name, old) in changes {
                parent.entry(name).or_insert(old);
            }
        }
    }

    fn get(&self, name: &str) -> Option<&Value> { self.lookup(name).map(Arc::as_ref) }
    fn contains_key(&self, name: &str) -> bool { self.lookup(name).is_some() }
    fn insert(&mut self, name: String, value: Value) {
        self.record_change(&name);
        self.0.insert(name, Arc::new(value));
    }
    fn replace(&mut self, name: String, value: Value) -> Option<Value> {
        self.record_change(&name);
        let old = self.lookup(&name).cloned();
        self.0.insert(name, Arc::new(value));
        old.map(Arc::unwrap_or_clone)
    }
    fn remove(&mut self, name: &str) -> Option<Value> {
        self.record_change(name);
        self.take(name).map(Arc::unwrap_or_clone)
    }
    fn discard(&mut self, name: &str) {
        self.record_change(name);
        self.take(name);
    }
    fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.entries().map(|(name, value)| (name, value.as_ref()))
    }
    fn keys(&self) -> impl Iterator<Item = &String> { self.entries().map(|(name, _)| name) }
    fn retain(&mut self, mut keep: impl FnMut(&String, &Value) -> bool) {
        self.flatten();
        let mut changes = self.1.last_mut();
        self.0.retain(|name, value| {
            let kept = keep(name, value.as_ref());
            if !kept {
                if let Some(changes) = changes.as_deref_mut() {
                    changes.entry(name.clone()).or_insert_with(|| Some(Arc::clone(value)));
                }
            }
            kept
        });
    }
    #[cfg(test)]
    fn len(&self) -> usize { self.entries().count() }
    fn into_owned(mut self) -> HashMap<String, Value> {
        self.flatten();
        self.0.into_iter().map(|(name, value)|
            (name, Arc::try_unwrap(value).unwrap_or_else(|value| (*value).clone()))).collect()
    }
}

impl From<HashMap<String, Value>> for ValueBindings {
    fn from(values: HashMap<String, Value>) -> Self {
        Self(values.into_iter().map(|(name, value)| (name, Arc::new(value))).collect(), Vec::new(), None)
    }
}

impl<const N: usize> From<[(String, Value); N]> for ValueBindings {
    fn from(values: [(String, Value); N]) -> Self {
        Self::from(HashMap::from(values))
    }
}

#[cfg(test)]
mod shared_bindings {
    use super::*;

    /// The same steps on a table with a shared part and on a plain one.
    #[test]
    fn a_shared_part_reads_and_rolls_back_like_one_table() {
        let text = |value: &str| Value::String(value.into());
        let start = || ValueBindings::from([("가".to_string(), text("1")), ("나".to_string(), text("2")), ("다".to_string(), text("3"))]);
        let seen = |bindings: &ValueBindings| {
            let mut rows = bindings.iter().map(|(name, value)| (name.clone(), format!("{value:?}"))).collect::<Vec<_>>();
            rows.sort();
            assert_eq!(rows.len(), bindings.len());
            assert_eq!(rows.len(), bindings.keys().count());
            for (name, value) in &rows {
                assert!(bindings.contains_key(name));
                assert_eq!(&format!("{:?}", bindings.get(name).unwrap()), value);
            }
            rows
        };
        let steps: [fn(&mut ValueBindings) -> Option<Value>; 8] = [
            |all| all.remove("가"),
            |all| all.replace("나".into(), Value::Bool(true)),
            |all| { all.insert("라".into(), Value::Bool(false)); None },
            |all| all.remove("나"),
            |all| { all.discard("다"); None },
            |all| { all.insert("가".into(), Value::Bool(true)); None },
            |all| { all.retain(|name, _| name != "가"); None },
            |all| all.remove("없음"),
        ];
        for first in 0..steps.len() {
            for undo in [true, false] {
                let (mut plain, mut shared) = (start(), start());
                shared.share_current();
                shared.insert("나".into(), Value::Bool(false));
                plain.insert("나".into(), Value::Bool(false));
                let (kept, before) = (shared.clone(), seen(&shared));
                assert_eq!(before, seen(&plain));
                plain.begin_changes();
                shared.begin_changes();
                for at in 0..steps.len() {
                    let step = steps[(first + at) % steps.len()];
                    assert_eq!(step(&mut plain), step(&mut shared), "{first} {at}");
                    assert_eq!(seen(&plain), seen(&shared), "{first} {at}");
                }
                plain.finish_changes(undo);
                shared.finish_changes(undo);
                assert_eq!(seen(&plain), seen(&shared), "{first} {undo}");
                if undo { assert_eq!(seen(&shared), before); }
                assert_eq!(seen(&kept), before, "a snapshot must not move");
                assert_eq!(plain.into_owned(), shared.into_owned());
            }
        }
    }
}

struct EvalContext<'a> {
    work_end_requested: bool,
    source_read_scope: Option<Arc<()>>,
    contract_condition_spans: Option<Rc<RefCell<ContractConditionSpans>>>,
    source_root_values:Rc<RefCell<BTreeMap<NodeId,Value>>>,
    active_function_sources:Option<Arc<BTreeMap<NodeId,Value>>>,
    active_function_graph:Option<Arc<crate::function_call_graph::CheckedGraph>>,
    result_emissions: crate::replay_evidence::StagedResultEmissionsV1,
    subject_stage:Option<Rc<RefCell<crate::unit_wire::subject_execution::SubjectExecutionStage>>>,
    tuple_type_plan: Rc<crate::tuple_saved_type_plan::TupleSavedTypePlan>,
    explicit_nfc_provenance: Vec<(NodeId, ddonirang_core::bytes::NfcDecodeProvenance)>,
    program: &'a DdnProgram,
    // Bound to this immutable program; shared only by its child contexts.
    source_span_cache: Rc<RefCell<HashMap<(usize, usize), SourceSpan>>>,
    world: &'a NuriWorld,
    defaults: &'a HashMap<String, Value>,
    param_overrides: Option<&'a BTreeMap<String, Value>>,
    resources: ValueBindings,
    input: InputState,
    logical_input: Option<ddonirang_core::input::LogicalInputQuery<String>>,
    input_reads: Rc<RefCell<BTreeSet<String>>>,
    control_pressed: Option<u64>,
    control_released: Option<u64>,
    patch_ops: PatchLog,
    guard_rejected: bool,
    aborted: bool,
    short_promise_abort: Option<Value>,
    promise_values: std::collections::BTreeMap<NodeId, Value>,
    cancelled_outputs: Vec<std::collections::VecDeque<crate::output_display::CapturedOutput>>,
    current_seed_name: Option<String>,
    // Actual invocation owners, including pure callers hidden by nested calls.
    pure_seed_depth: usize,
    /// Real callable invocation, distinct from synthetic periodic hook context.
    active_callable_name: Option<String>,
    project_entry_seed: Option<&'a SeedDef>,
    start_occurrences: Option<u64>,
    invocation_ordinal: u64,
    result_place_frames: Vec<CallableResultPlaceFrame>,
    /// Lexical/delivery owner context. Ordinary functions inherit it; top-level
    /// movement seeds do not become an implicit sender identity.
    current_owner_identity: Option<String>,
    pending_async_signals: LogicalAsyncQueue<PendingAsyncSignal>,
    async_outbox: StagedDeliveryOutbox<PendingAsyncSignal>,
    async_wait_receipts: Vec<LogicalWaitReceipt>,
    rng_state: u64,
    flow_stack: Vec<Option<Value>>,
    tick_id: u64,
    const_scopes: Vec<Rc<HashSet<String>>>,
    binding_type_scopes: Vec<Rc<BindingTypeScope>>,
    completed_storage_producer: Option<(NodeId, StorageProducer)>,
    local_body_scopes: Vec<Rc<LocalBodyScope>>,
    pending_top_level_decl_names: HashSet<String>,
    factor_route_counts: BTreeMap<String, u64>,
    factor_bits_total: u128,
    factor_bits_min: Option<u64>,
    factor_bits_max: u64,
    public_observations: Vec<PublicObservationEvent>,
    display_outputs: Vec<crate::output_display::CapturedOutput>,
    /// Root-program `<-` bindings are ordinary mutable bindings, but they must
    /// not silently change their runtime value category on a later rebind.
    root_program_active: bool,
    compatibility_lifecycle: CompatibilityLifecycle,
    derived_initialized: bool,
    root_binding_types: HashMap<String, String>,
    sum_definitions: HashMap<String, Vec<SumBranchDecl>>,
    // Pattern payloads are lexical bindings, never world slots by spelling.
    // A named call starts its own binding owner and restores this stack.
    sum_pattern_bindings: Vec<String>,
    project_asset_registry: Option<&'a gate0_registry::ProjectAssetRegistry>,
    source_bound_binary_assets: Option<&'a crate::authored_bogae::xy::binary_assets::PreparedBinaryAssets>,
    work_cost: Rc<RefCell<WorkCostMeter>>,
    live_slice: Option<LiveMadiSlice<'a>>,
    slice_source: std::cell::OnceCell<slice_source::SliceSource<'a>>,
    internal_dispatch: InternalDdnRunnerDispatchState,
}

pub(crate) struct LogicalMadiPause(expression_execution::SealedEvaluatorPause);

impl LogicalMadiPause {
    pub(crate) fn sealed_parts(&self) -> (&[u8], [u8; 32], u64) {
        (&self.0.bytes, self.0.seal, self.0.depth)
    }

    /// Only the enclosing verified handoff admission may rebuild this owner.
    pub(crate) fn from_verified_handoff(bytes: Vec<u8>, seal: [u8; 32], depth: u64) -> Self {
        Self(expression_execution::SealedEvaluatorPause { bytes, seal, depth, live_promises: None })
    }
}

pub(crate) enum LogicalMadiPoll {
    Complete(Box<(DdnRunOutput, serde_json::Value, InputSnapshot)>),
    Paused(LogicalMadiPause),
}

#[derive(Clone, Copy)]
struct RequestedWorkSlice<'a> {
    budget: &'a WorkSliceBudget,
    logical_digest: Option<[u8; 32]>,
}

#[derive(Clone, Copy)]
struct LiveMadiSlice<'a> {
    budget: &'a WorkSliceBudget,
    execution: [u8; 32],
    parent: [u8; 32],
    ordinary: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct BindingTypeScope {
    declarations: HashMap<String, (TypeRef, bool)>,
    storage_producers: HashMap<String, StorageProducer>,
}

impl BindingTypeScope {
    fn new() -> Self { Self::default() }
    fn get(&self, name: &str) -> Option<&(TypeRef, bool)> { self.declarations.get(name) }
    fn contains_key(&self, name: &str) -> bool { self.declarations.contains_key(name) }
    fn iter(&self) -> impl Iterator<Item = (&String, &(TypeRef, bool))> { self.declarations.iter() }
    fn insert(&mut self, name: String, declaration: (TypeRef, bool)) {
        self.storage_producers.remove(&name);
        self.declarations.insert(name, declaration);
    }
    fn retain(&mut self, keep: impl FnMut(&String, &mut (TypeRef, bool)) -> bool) {
        self.declarations.retain(keep);
        self.storage_producers.retain(|name, _| self.declarations.contains_key(name));
    }
    fn producer(&self, name: &str) -> Option<&StorageProducer> { self.storage_producers.get(name) }
    fn set_producer(&mut self, name: &str, producer: Option<StorageProducer>) {
        self.storage_producers.remove(name);
        if let Some(producer) = producer { self.storage_producers.insert(name.to_owned(), producer); }
    }
}

impl<const N: usize> From<[(String, (TypeRef, bool)); N]> for BindingTypeScope {
    fn from(declarations: [(String, (TypeRef, bool)); N]) -> Self {
        Self { declarations: HashMap::from(declarations), storage_producers: HashMap::new() }
    }
}

#[derive(Clone)]
struct LocalBodyScope {
    // Capture at successful declaration, not block entry: earlier outer writes survive.
    previous: HashMap<String, Option<Value>>,
    type_floor: usize,
    scope_index: usize,
}

#[derive(Clone)]
struct CallableResultPlaceFrame {
    definition_id: Option<NodeId>,
    canonical_name: String,
    _invocation_identity: String,
    result_type: Option<TypeRef>,
    place: ResultPlace<Value>,
    producer: Option<StorageProducer>,
}

#[derive(Clone)]
struct PendingAsyncSignal {
    receiver_name: String,
    event_kind: String,
    sender_name: String,
    event_payload: Value,
    source_span: ddonirang_lang::Span,
    /// 1 for a message from a hook, one more for each reaction it came through.
    reaction: u32,
}

/// How far the messages reached, so that work taken back takes its own along.
#[derive(Clone, Copy)]
struct AsyncMarks {
    queue_tail: u64,
    outbox: (usize, usize),
    wait_receipts: usize,
}

enum ThunkResult {
    Value(Value),
    Return(Option<Value>, Option<StorageProducer>),
    ContinueLoop(ddonirang_lang::Span),
    Break(ddonirang_lang::Span),
}

enum FlowControl {
    Continue,
    Return(Option<Value>, Option<StorageProducer>),
    ContinueLoop(ddonirang_lang::Span),
    Break(ddonirang_lang::Span),
}

fn restore_local_binding(locals: &mut ValueBindings, name: &str, previous: Option<Value>) {
    if let Some(value) = previous {
        locals.insert(name.to_string(), value);
    } else {
        locals.discard(name);
    }
}

#[derive(Clone)]
struct EvalFrameSnapshot {
    work_end_requested: bool,
    changed_name: Option<(String, Option<Arc<Value>>, Option<Arc<Value>>)>,
    start_occurrences: Option<u64>,
    lifecycle_active: (Option<usize>,Option<usize>),
    source_root_values:BTreeMap<NodeId,Value>,
    result_emissions: crate::replay_evidence::StagedResultEmissionsV1,
    derived_initialized: bool,
    subject_stage:Option<crate::unit_wire::subject_execution::SubjectExecutionStage>,
    explicit_nfc_provenance: Vec<(NodeId, ddonirang_core::bytes::NfcDecodeProvenance)>,
    locals: Option<ValueBindings>,
    resources: ValueBindings,
    patch_ops: PatchLog,
    guard_rejected: bool,
    const_scopes: Vec<Rc<HashSet<String>>>,
    binding_type_scopes: Vec<Rc<BindingTypeScope>>,
    local_body_scopes: Vec<Rc<LocalBodyScope>>,
    factor_route_counts: BTreeMap<String, u64>,
    factor_bits_total: u128,
    factor_bits_min: Option<u64>,
    factor_bits_max: u64,
    public_observations: Vec<PublicObservationEvent>,
    display_outputs: Vec<crate::output_display::CapturedOutput>,
    root_binding_types: HashMap<String, String>,
    sum_definitions: HashMap<String, Vec<SumBranchDecl>>,
    sum_pattern_bindings: Vec<String>,
    async_marks: AsyncMarks,
}

// This is an implementation proof of no local writes, not a language purity
// inference. Calls, thunks, flows and all future expression kinds fall back.
// A collection/pack allocates values, and a field lookup reads a value; neither
// can write locals when every evaluated child has the same bounded proof.
fn expression_preserves_local_bindings(expr: &Expr) -> bool {
    fn check(expr: &Expr, depth: usize, visits: &mut usize) -> bool {
        // This optimization must not walk a skipped deep subtree without a
        // bound. Beyond this CPU-only budget, retain the original snapshot.
        if depth == 0 || *visits == 0 { return false; }
        *visits -= 1;
        match &expr.kind {
            ExprKind::Literal(Literal::Int(_) | Literal::Fixed64(_) | Literal::Bool(_)
                | Literal::String(_) | Literal::Atom(_) | Literal::None)
            | ExprKind::Var(_) => true,
            ExprKind::Infix { left, right, .. } => {
                check(left, depth - 1, visits) && check(right, depth - 1, visits)
            }
            ExprKind::FieldAccess { target, .. } => check(target, depth - 1, visits),
            ExprKind::CollectionConstructor { elements } | ExprKind::TupleConstructor { elements } => elements.iter()
                .all(|element| check(element, depth - 1, visits)),
            ExprKind::Pack { fields } => fields.iter()
                .all(|(_, value)| check(value, depth - 1, visits)),
            _ => false,
        }
    }
    check(expr, 32, &mut 128)
}

// Body snapshots restore a successful statement only when an abort contract
// fired. These bounded, call-free statements cannot evaluate a contract. An
// ordinary error still follows the existing outer candidate rejection path.
// Calls, indexed writes, deferred writes and all compound/future statements
// retain their full rollback snapshot. This does not infer language purity.
fn statement_cannot_abort(stmt: &Stmt) -> bool {
    match stmt {
        // A bare name only reads a binding. The display path can reject the
        // candidate, but it cannot run a contract and return an aborted value.
        // Keeping a snapshot here would share output_log with its next append
        // and copy all previous rows and captured outputs on every iteration.
        Stmt::Show { expr, .. } => matches!(&expr.kind, ExprKind::Var(_)),
        Stmt::Definition {value,..} | Stmt::Expr {expr:value,..}
            | Stmt::Return {value,..} => expression_preserves_local_bindings(value),
        Stmt::Mutate {target,value,deferred:false,..} =>
            matches!(&target.kind,ExprKind::Var(_)) && expression_preserves_local_bindings(value),
        // A single immediate assignment has its own failure snapshot.
        // Do not recurse through nested branches or skip a callable condition.
        Stmt::If { condition, then_body, else_body, .. } => {
            let single_write = |body: &Body| match body.stmts.as_slice() {
                [write @ Stmt::Mutate { .. }] => statement_cannot_abort(write),
                _ => false,
            };
            expression_preserves_local_bindings(condition)
                && single_write(then_body)
                && else_body.as_ref().map_or(true, single_write)
        }
        _ => false,
    }
}

fn root_binding_type_key(value: &Value) -> String {
    match value {
        Value::Record { field_types, .. } => {
            let mut bytes = Vec::new();
            ddonirang_core::platform::RecordFieldType::Record { fields: field_types.clone() }.encode_canon(&mut bytes);
            format!("record-v1:{}", bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
        }
        Value::Tensor(tensor) => {
            let mut axes = tensor.shape().iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
            if tensor.shape().len() == 1 { axes.push(','); }
            format!("(원소씨=셈수, 모양=({axes})) 텐서씨")
        }
        // Integer-valued and fractional Fixed64 values are one current numeric
        // category; `value_type_name` deliberately distinguishes their display
        // labels, which is not a rebinding-type distinction.
        Value::Fixed64(_) | Value::Integer(_) => "수".to_string(),
        Value::Unit(unit) if unit.is_dimensionless() => "수".to_string(),
        Value::Unit(unit) => format!("수@{}", unit.dim.format()),
        Value::ExactUnit(unit) => format!("수@{}", unit.dim().format()),
        Value::Binary64(unit) => unit.canonical_unit().map_or_else(|| "8셈수".into(), |name| format!("8셈수@{name}")),
        _ => value_type_name(value),
    }
}

/// 이름씨 값의 원소 씨 열쇠 머리. 뒤에 씨의 지문이 붙어 이름씨마다 다른 원소 씨가 된다.
/// 사람에게 보일 때는 `DdnProgram::name_nominal_mismatch`가 적은 이름으로 바꾼다.
const NOMINAL_ELEMENT_KEY: &str = "이름씨 값:";

/// The name a person reads when collection elements differ. The key keeps one numeric category under the
/// retired word `수`; the message names what was written (RD-083: no common supertype is invented).
fn collection_element_type_label(value: &Value) -> String {
    let key = collection_element_type_key(value);
    if key != "수" { return key; }
    match value_type_name(value).as_str() { "수" => "옛 셈수".to_string(), name => name.to_string() }
}

fn collection_element_type_key(value: &Value) -> String {
    // RD-130 gives authored relation roles a shared collection element kind.
    if matches!(value, Value::Rational(_) | Value::ExactNumber(_)) {
        // Exact numeric values share the integer element category. The source
        // planner still checks explicit element declarations separately.
        "수".to_owned()
    } else if matches!(value, Value::BogaeRelation(_)) {
        "보개관계값".to_owned()
    } else if let Value::NominalValueV1(value) = value {
        format!("{NOMINAL_ELEMENT_KEY}{}", value.name_type_identity().iter().map(|byte| format!("{byte:02x}")).collect::<String>())
    } else {
        root_binding_type_key(value)
    }
}

fn inferred_binding_type(value: &Value) -> TypeRef {
    if let Value::Tensor(tensor) = value {
        return TypeRef::Tensor { element: Box::new(TypeRef::Named("셈수".into())), shape: tensor.shape().to_vec() };
    }
    // Reuse only types already understood by the runtime checker. None has
    // no inferred payload type; its policy remains a separate decision.
    if matches!(value, Value::None) {
        return TypeRef::Infer;
    }
    let candidate = TypeRef::Named(root_binding_type_key(value));
    if check_value_type(value, &candidate).is_ok() {
        candidate
    } else {
        TypeRef::Infer
    }
}

#[cfg(test)]
mod alpha3_unit_binding_tests {
    use super::*;

    // A3-P2 provisional: retain the existing dimension, not a display unit.
    #[test]
    fn a3_p2_derived_unit_binding_retains_dimension() {
        let dimension = UnitDim::LENGTH.add(UnitDim::LENGTH);
        let area = Value::Unit(UnitValue { value: Fixed64::from_i64(2), dim: dimension });
        let inferred = inferred_binding_type(&area);
        assert!(!matches!(inferred, TypeRef::Infer));
        assert!(check_value_type(&area, &inferred).is_ok());
        let distance = Value::Unit(UnitValue { value: Fixed64::from_i64(2), dim: UnitDim::LENGTH });
        assert!(check_value_type(&distance, &inferred).is_err());
        assert!(check_value_type(&Value::Fixed64(Fixed64::from_i64(2)), &inferred).is_err());
    }

    #[test]
    fn a3_p2_known_scaled_unit_binding_uses_same_dimension() {
        let length = Value::Unit(UnitValue { value: Fixed64::from_i64(1), dim: UnitDim::LENGTH });
        let inferred = inferred_binding_type(&length);
        assert!(check_value_type(&length, &inferred).is_ok());
        assert!(check_value_type(&length, &TypeRef::Named("수@cm".into())).is_ok());
        let time = Value::Unit(UnitValue { value: Fixed64::from_i64(1), dim: UnitDim::TIME });
        assert!(check_value_type(&time, &inferred).is_err());
    }
}

#[cfg(test)]
mod alpha3_chaebi_lifetime_tests {
    // A3-P3 PROVISIONAL: initialization is not a per-madi recalculation.
    #[test]
    fn a3_p3_root_chaebi_initial_expression_runs_once() {
        let source = include_str!("../tests/fixtures/lib/solutions/seamgrim_ui_mvp/samples/alpha3_chaebi_once.ddn");
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "chaebi-once.ddn", Some(3), Some("v1-core-v25"),
        ).expect("a retained initial value must not re-evaluate division on madi two");
        assert_eq!(result["output_display"]["texts"], serde_json::json!(["1/1", "1/1", "1/1"]));
        // The denominator is a 나눔수 now; this is the saved form of 0/1.
        assert_eq!(result["resources"]["value"]["분모"], "rational-v1:EERETi1SQVRJT05BTC1TQVZFRC1WMQAAAQAAAAAAAAAAAAAAAAAAAAABAQ");
    }

    #[test]
    fn a3_p3_root_chaebi_without_initial_value_reads_retained_slot() {
        let source = include_str!("../tests/fixtures/lib/solutions/seamgrim_ui_mvp/samples/alpha3_chaebi_empty.ddn");
        let result = crate::runtime_surface::run_summary_from_supported_source_profile(
            source, "chaebi-empty.ddn", Some(3), Some("v1-core-v25"),
        ).expect("a declaration without an initializer must not mask a retained slot with None");
        assert_eq!(result["output_display"]["texts"], serde_json::json!(["4", "5", "6"]));
    }
}

enum IndexedSelectionExpr<'a> {
    Single(&'a Expr),
    Axes(&'a [ddonirang_lang::ast::TensorAxisSelector]),
}

enum EvaluatedIndexedSelection {
    Single {value:Value, static_index:Option<usize>},
    Range {start:u64,end:u64,dynamic:bool},
    Axes(Vec<crate::unit_wire::TensorSelector>),
}

fn tuple_position_type_equal(left:&Value,right:&Value)->bool {
    let mut pending=vec![(left,right)];
    while let Some((left,right))=pending.pop() {
        match (left,right) {
            (Value::Tuple(a),Value::Tuple(b))=>{
                if a.len()!=b.len(){return false;}
                pending.extend(a.iter().zip(b));
            }
            (Value::Record{field_types:a,..},Value::Record{field_types:b,..})=>if a!=b{return false;},
            (Value::List(a),Value::List(b))=>{
                if let Some(first)=a.first(){pending.extend(b.iter().map(|item|(first,item)));}
            }
            _=>if root_binding_type_key(left)!=root_binding_type_key(right){return false;},
        }
    }
    true
}

fn checked_selection_range(start:u64,end:u64,len:usize) -> Result<(usize,usize),EvalError> {
    let convert=|| {Some((usize::try_from(start).ok()?,usize::try_from(end).ok()?))};
    let Some((start,end))=convert() else {return Err("E_SELECTION_RANGE_BOUNDS: 범위가 주소 크기를 넘습니다".to_string().into());};
    if start>end || end>len {return Err(selection_range_bounds_message(len).into());}
    Ok((start,end))
}

/// The range end is exclusive, so the length itself is the largest end.
pub(crate) fn selection_range_bounds_message(len: usize) -> String {
    if len == 0 {
        return "E_SELECTION_RANGE_BOUNDS: 빈 차림이라 고를 칸이 없습니다. 값을 먼저 넣으세요".to_owned();
    }
    format!("E_SELECTION_RANGE_BOUNDS: 칸이 {len}개라 범위의 끝에는 {len}까지만 적을 수 있습니다. 시작은 0 이상이어야 하고 끝보다 클 수 없습니다. 예: `[0..<{len}]`")
}

pub(crate) const RANGE_ZERO_STEP_MESSAGE: &str = "범위 간격은 0이 될 수 없습니다";

#[derive(Debug)]
pub(crate) enum EvalError {
    RequiredCallRejected { original_span: Option<(usize, usize)> },
    Lifecycle { code: &'static str, message: String },
    ExactNumeric { code: &'static str, message: String },
    Message(String),
    QuantileDomain {
        message: &'static str,
        original_span: Option<(usize, usize)>,
    },
    // Raised by the checked piecewise owner. The nearest authored call
    // supplies its location; a higher-order collection value supplies none.
    PiecewiseApplication { error: Box<EvalError> },
    NumericStepDomain {
        label: &'static str,
        reason: &'static str,
        original_span: Option<(usize, usize)>,
    },
    NumericBracketDomain { original_span: Option<(usize, usize)> },
    GridOutOfBounds { original_span: Option<(usize, usize)> },
    CharimIndexOutOfRange {
        original_span: Option<(usize, usize)>,
        bounds: Option<CharimIndexBounds>,
    },
    RangeZeroStep { original_span: Option<(usize, usize)> },
    ForeachIterableRequired { original_span: Option<(usize, usize)> },
    ConditionType,
    InputKeyMissing { original_span: Option<(usize, usize)> },
    MapDotKeyMissing { field: String, original_span: Option<(usize, usize)> },
    MapSelectionKeyMissing { original_span: Option<(usize, usize)> },
    ContinueOutsideForeach { original_span: Option<(usize, usize)> },
    SourceLocated {
        error: Box<EvalError>,
        span: (usize, usize),
        line: u32,
        column: u32,
    },
    TypeMismatch {
        pin: String,
        expected: String,
        actual: String,
        original_span: Option<(usize, usize)>,
    },
    Vc17ArgumentTypeMismatch {
        pin: &'static str,
        expected: &'static str,
        actual: String,
        original_span: (usize, usize),
    },
    AsyncCandidate {
        code: &'static str,
        phase: &'static str,
        message: String,
        span: (usize, usize),
    },
    UnitMismatch {
        left: UnitDim,
        right: UnitDim,
        legacy_span: Option<(usize, usize)>,
    },
    UnitValueRange { too_small: bool },
    ArithmeticFault(ArithmeticFaultKind),
    DivisionByZero,
    LocatedDivisionByZero { original_span: (usize, usize), authored_path: Option<String> },
    RationalZeroDenominator,
    FormulaValueTooSmall,
    FormulaPrecisionLoss,
    Binary64Conversion(ddonirang_core::binary64::Binary64ConversionError),
    Binary64Arithmetic(ddonirang_core::binary64::Binary64ArithmeticError),
    FieldAccess {
        code: &'static str,
        message: String,
        span: (usize, usize),
    },
    TensorConversion { failure: crate::unit_wire::TensorConversionFailure, original_span: Option<(usize, usize)> },
    WorkCost(WorkCostFailure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BogaeShapeKind {
    Line,
    Circle,
    Point,
    Rect,
    Text,
    Polyline,
    Polygon,
}

#[derive(Debug, Clone)]
struct BogaeShapeCall {
    kind: BogaeShapeKind,
    positional: Vec<String>,
    named: BTreeMap<String, String>,
}

const GRAVITATIONAL_CONSTANT_MIGRATION: &str =
    " 새 판의 뉴턴중력상수는 m³/(kg·s²) 단위량입니다. 무차원 계수가 필요하면 같은 차원의 기준값 ((1@m * 1@m * 1@m) / (1@kg * 1@s * 1@s))으로 명시해 나누세요.";

impl EvalError {
    fn with_type_span(mut self, span: Option<(usize, usize)>) -> Self {
        if let Self::TypeMismatch { original_span, .. } = &mut self {
            if original_span.is_none() {
                *original_span = span;
            }
        }
        self
    }

    fn async_candidate(
        code: &'static str,
        phase: &'static str,
        message: impl Into<String>,
        span: ddonirang_lang::Span,
    ) -> Self {
        Self::AsyncCandidate {
            code,
            phase,
            message: message.into(),
            span: (span.start, span.end),
        }
    }

    fn message(&self) -> String {
        match self {
            EvalError::Message(message) => message.clone(),
            EvalError::QuantileDomain { message, .. } => (*message).to_owned(),
            EvalError::NumericStepDomain { label, reason, .. } =>
                format!("E_CALC_NUMERIC_BAD_STEP: {label} {reason}"),
            EvalError::RequiredCallRejected { .. } => "부른 일이 안됨을 돌려주어 아직 밖에 내보내지 않은 변경을 되돌렸습니다".to_string(),
            EvalError::Lifecycle {code,message} | EvalError::ExactNumeric {code,message} => format!("{code}: {message}"),
            EvalError::PiecewiseApplication { error } => error.message(),
            EvalError::NumericBracketDomain { .. } => crate::fixed_trapezoid::BISECTION_BRACKET_MESSAGE.to_owned(),
            EvalError::GridOutOfBounds { .. } => "격자 좌표가 범위를 벗어났습니다".into(),
            EvalError::CharimIndexOutOfRange { .. } => "FATAL:CHARIM_INDEX_OUT_OF_RANGE".into(),
            EvalError::RangeZeroStep { .. } => RANGE_ZERO_STEP_MESSAGE.into(),
            EvalError::ForeachIterableRequired { .. } => "순회 대상은 차림/모음/짝맞춤이어야 합니다".into(),
            EvalError::ConditionType => "E_RUNTIME_CONDITION_TYPE: 조건은 참거짓이어야 합니다".into(),
            EvalError::InputKeyMissing { .. } => "입력키!를 평가했지만 현재 입력키가 없습니다".into(),
            EvalError::MapDotKeyMissing { field, .. } => format!("E_FIELD_MISSING: 짝맞춤에 `{field}` 열쇠가 없습니다"),
            EvalError::MapSelectionKeyMissing { .. } => "E_SELECTION_KEY_MISSING: 짝맞춤에 선택한 열쇠가 없습니다".into(),
            EvalError::Vc17ArgumentTypeMismatch { .. } =>
                ddonirang_lang::stdlib::vc17::AdmissionError::Type.to_string(),
            EvalError::SourceLocated { error, line, column, .. } => {
                format!("{} ({line}:{column})", error.message())
            }
            EvalError::ContinueOutsideForeach { .. } =>
                "건너뛰기는 `~에 대해` 반복 안에서만 사용할 수 있습니다".to_string(),
            EvalError::TypeMismatch {
                pin,
                expected,
                actual,
                ..
            } => {
                let mut message = if matches!(pin.as_str(), "더하기 왼쪽 피연산자" | "더하기 오른쪽 피연산자") {
                    let side = if pin.contains("왼쪽") { "왼쪽" } else { "오른쪽" };
                    let found = if actual == "없음" { "찾은 값이 없습니다".to_owned() }
                        else { format!("들어온 값은 {actual}입니다") };
                    format!("[E_RUNTIME_TYPE_MISMATCH] 더하기의 {side}에는 {expected} 값이 필요한데 {found}.")
                } else {
                    format!("[E_RUNTIME_TYPE_MISMATCH] 핀={} 기대={} 실제={}", pin, expected, actual)
                };
                if pin == "차림 원소" && matches!((expected.as_str(), actual.as_str()), ("바른수", "나눔수") | ("나눔수", "바른수")) {
                    message.push_str(". 차림의 원소는 모두 같은 씨여야 합니다. 분수를 담으려면 처음부터 `값들:(나눔수)차림 := 차림[(1 나눔수로), (2 나눔수로)].`처럼 씨를 적으세요");
                }
                if let Some((_, unit)) = expected.split_once('@') {
                    if let Some((_, found)) = actual.split_once('@') {
                        if unit != found {
                            message.push_str(&format!(". {pin}에는 {unit} 단위가 필요합니다. 입력한 {found} 단위를 확인하세요"));
                        }
                    } else if matches!(actual.as_str(), "바른수" | "나눔수" | "수" | "셈수") {
                        let shown = ddonirang_core::units::unit_for_display(unit);
                        message.push_str(&format!(". {pin}의 단위가 빠졌습니다. 값 뒤에 @{shown}{particle} 붙이세요",
                            particle = ddonirang_lang::name_particle(&shown, "을")));
                    }
                }
                if expected == "나눔수" && actual == "수@m^3/kg*s^2" {
                    message.push_str(GRAVITATIONAL_CONSTANT_MIGRATION);
                }
                if let (Some(unit), Some(found)) = (expected.strip_prefix("바른수@"), actual.strip_prefix("수@")) {
                    let dim = ddonirang_core::units::unit_expression_dim(unit);
                    if dim.is_some() && dim == ddonirang_core::units::unit_expression_dim(found) {
                        message.push_str(&format!(
                            ". `{unit}`로 세면 정수가 아닙니다. `나눔수@{unit}`로 적거나 더 작은 단위의 바른수로 적으세요"));
                        if unit == "kg" { message.push_str("(예: `바른수@g`)"); }
                    }
                }
                message
            },
            EvalError::AsyncCandidate { code, message, .. } => format!("{code}: {message}"),
            EvalError::UnitMismatch { left, right, .. } => {
                let left_dim = left.format();
                let right_dim = right.format();
                let mut message = format!("단위 차원이 다릅니다: {left_dim} vs {right_dim}");
                if (left_dim == "m^3/kg*s^2" && right.is_dimensionless())
                    || (right_dim == "m^3/kg*s^2" && left.is_dimensionless())
                {
                    message.push_str(GRAVITATIONAL_CONSTANT_MIGRATION);
                }
                message
            }
            EvalError::DivisionByZero | EvalError::LocatedDivisionByZero { .. } => "0으로 나눌 수 없습니다".to_string(),
            EvalError::UnitValueRange { too_small } => {
                let text = if *too_small { ddonirang_core::units::UNIT_VALUE_TOO_SMALL }
                    else { ddonirang_core::units::UNIT_VALUE_TOO_LARGE };
                text.split_once(": ").map_or(text, |(_, message)| message).to_string()
            }
            EvalError::RationalZeroDenominator => "나눔수의 분모는 0일 수 없습니다".to_string(),
            EvalError::FormulaValueTooSmall =>
                "수식의 0이 아닌 값이 현재 수 표현에서 0이 될 만큼 작습니다. 입력값을 (값 셈수로)로 바꿔 다시 계산해 주세요.".to_string(),
            EvalError::FormulaPrecisionLoss =>
                "수식의 나눗셈 결과를 현재 수 표현에 정확히 담을 수 없습니다. 입력값을 (값 셈수로)로 바꿔 다시 계산해 주세요.".to_owned(),
            EvalError::Binary64Arithmetic(error) => {
                use ddonirang_core::binary64::Binary64ArithmeticError as Cause;
                match error {
                    Cause::Overflow => "8셈수 계산 결과가 범위를 넘었습니다.".to_string(),
                    Cause::DivisionByZero => "0으로 나눌 수 없습니다.".to_string(),
                    Cause::Domain => "8셈수 함수의 값 또는 단위 차원이 정의역을 벗어났습니다.".to_string(),
                    Cause::DimensionMismatch { left, right } => format!("단위 차원이 다릅니다: {} vs {}", left.format(), right.format()),
                    Cause::DimensionOverflow => "단위 차원 지수 범위를 넘었습니다.".to_string(),
                }
            }
            EvalError::Binary64Conversion(error) => {
                use ddonirang_core::binary64::Binary64ConversionError as Cause;
                match error {
                    Cause::Overflow => "셈수로 담을 수 있는 크기를 넘었습니다.",
                    Cause::NonzeroRoundedToZero => "0이 아닌 값이 셈수 범위에서 0이 됩니다.",
                    Cause::NonFiniteBits => "유한한 셈수 값이 필요합니다.",
                }.into()
            }
            EvalError::ArithmeticFault(ArithmeticFaultKind::Overflow) => {
                "Fixed64 계산 범위를 벗어났습니다".to_string()
            }
            EvalError::ArithmeticFault(ArithmeticFaultKind::DivByZero) => {
                "0으로 나눌 수 없습니다".to_string()
            }
            EvalError::ArithmeticFault(ArithmeticFaultKind::DimensionMismatch { left, right }) => {
                format!("단위 차원이 다릅니다: {} vs {}", left.format(), right.format())
            }
            EvalError::FieldAccess { code, message, .. } => format!("{code}: {message}"),
            EvalError::TensorConversion { failure, .. } => failure.message.clone(),
            EvalError::WorkCost(failure) => {
                let receipt = serde_json::to_string(&failure.receipt)
                    .unwrap_or_else(|_| "{\"receipt_error\":true}".to_string());
                if failure.resource == "exact_rational_primitive_work" {
                    format!("분자·분모 값이 커져 작업량 한도에 도달했습니다. {failure}; work_cost_receipt={receipt}")
                } else {
                    format!("{}; work_cost_receipt={receipt}", failure)
                }
            }
        }
    }

    pub(crate) fn diagnostic_parts(&self) -> (&'static str, String, Option<(usize, usize)>) {
        match self {
            EvalError::SourceLocated { error, span, .. } => {
                let message = if matches!(error.as_ref(), EvalError::ConditionType | EvalError::PiecewiseApplication { .. }) {
                    error.message()
                } else {
                    self.message()
                };
                (error.diagnostic_parts().0, message, Some(*span))
            }
            EvalError::PiecewiseApplication { error } => error.diagnostic_parts(),
            EvalError::InputKeyMissing { original_span } => ("E_INPUTKEY_MISSING", self.message(), *original_span),
            EvalError::MapSelectionKeyMissing { original_span } =>
                ("E_SELECTION_KEY_MISSING", self.message(), *original_span),
            EvalError::MapDotKeyMissing { field, original_span } =>
                ("E_FIELD_MISSING", format!("짝맞춤에 `{field}` 열쇠가 없습니다"), *original_span),
            EvalError::TypeMismatch { original_span, .. } =>
                ("E_RUNTIME_TYPE_MISMATCH", self.message(), *original_span),
            EvalError::Vc17ArgumentTypeMismatch { original_span, .. } =>
                ("E_VC17_ADMISSION", self.message(), Some(*original_span)),
            EvalError::QuantileDomain { message, original_span: Some(span) } =>
                ("E_MATH_DOMAIN", (*message).to_owned(), Some(*span)),
            EvalError::NumericStepDomain { original_span: Some(span), .. } =>
                ("E_CALC_NUMERIC_BAD_STEP", self.message(), Some(*span)),
            EvalError::NumericBracketDomain { original_span } =>
                ("E_MATH_DOMAIN", self.message(), *original_span),
            EvalError::CharimIndexOutOfRange { original_span, .. } =>
                ("E_RUNTIME_EXECUTION", self.message(), *original_span),
            EvalError::GridOutOfBounds { original_span: Some(span) } =>
                ("E_PACK", self.message(), Some(*span)),
            EvalError::RangeZeroStep { original_span: Some(span) } =>
                ("E_MATH_DOMAIN", self.message(), Some(*span)),
            EvalError::ForeachIterableRequired { original_span } =>
                ("E_RUNTIME_ITERABLE_REQUIRED", self.message(), *original_span),
            EvalError::ContinueOutsideForeach { original_span } =>
                ("E_RUNTIME_CONTINUE_OUTSIDE_FOREACH", self.message(), *original_span),
            EvalError::AsyncCandidate {
                code,
                message,
                span,
                ..
            } => (*code, message.clone(), Some(*span)),
            EvalError::FieldAccess {
                code,
                message,
                span,
            } => (*code, message.clone(), Some(*span)),
            EvalError::Lifecycle {code,message} | EvalError::ExactNumeric {code,message} => (*code,message.clone(),None),
            EvalError::LocatedDivisionByZero { original_span, .. } =>
                ("E_RUNTIME_EXECUTION", self.message(), Some(*original_span)),
            EvalError::UnitMismatch { legacy_span, .. } =>
                ("E_UNIT_MISMATCH", self.message(), *legacy_span),
            EvalError::UnitValueRange { too_small } => {
                let code = if *too_small { "E_UNIT_VALUE_TOO_SMALL" } else { "E_UNIT_VALUE_TOO_LARGE" };
                (code, self.message(), None)
            }
            EvalError::TensorConversion { failure, original_span } =>
                (failure.code, failure.message.clone(), *original_span),
            EvalError::FormulaValueTooSmall => ("E_FORMULA_VALUE_TOO_SMALL", self.message(), None),
            EvalError::FormulaPrecisionLoss => ("E_FORMULA_PRECISION_LOSS", self.message(), None),
            EvalError::Binary64Arithmetic(error) => {
                use ddonirang_core::binary64::Binary64ArithmeticError as Cause;
                let code = match error {
                    Cause::Overflow => "E_BINARY64_ARITH_OVERFLOW",
                    Cause::DivisionByZero => "E_BINARY64_DIVISION_BY_ZERO",
                    Cause::Domain => "E_BINARY64_DOMAIN",
                    Cause::DimensionMismatch { .. } => "E_UNIT_MISMATCH",
                    Cause::DimensionOverflow => "E_UNIT_DIMENSION_OVERFLOW",
                };
                (code, self.message(), None)
            }
            EvalError::Binary64Conversion(error) => {
                use ddonirang_core::binary64::Binary64ConversionError as Cause;
                let code = match error {
                    Cause::Overflow => "E_BINARY64_CONVERSION_RANGE",
                    Cause::NonzeroRoundedToZero => "E_BINARY64_CONVERSION_ZERO",
                    Cause::NonFiniteBits => "E_BINARY64_NONFINITE",
                };
                (code, self.message(), None)
            }
            EvalError::WorkCost(failure) => (failure.code, self.message(), None),
            EvalError::RequiredCallRejected { original_span } => (
                ddonirang_core::atomic_commit::AtomicCommitError::GuardViolation.code(),
                self.message(),
                *original_span,
            ),
            EvalError::ArithmeticFault(ArithmeticFaultKind::Overflow) => {
                ("E_RUNTIME_ARITH_OVERFLOW", self.message(), None)
            }
            EvalError::ArithmeticFault(ArithmeticFaultKind::DimensionMismatch { .. }) => {
                ("E_UNIT_MISMATCH", self.message(), None)
            }
            _ => ("E_RUNTIME_EXECUTION", self.message(), None),
        }
    }

    pub(crate) fn diagnostic_phase(&self) -> &'static str {
        match self {
            EvalError::SourceLocated { error, .. } => error.diagnostic_phase(),
            EvalError::PiecewiseApplication { error } => error.diagnostic_phase(),
            EvalError::AsyncCandidate { phase, .. } => phase,
            _ => "runtime_execution",
        }
    }

    pub(crate) fn diagnostic_authored_path(&self) -> Option<&str> {
        match self {
            EvalError::LocatedDivisionByZero { authored_path, .. } => authored_path.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn charim_index_bounds(&self) -> Option<&CharimIndexBounds> {
        match self {
            Self::CharimIndexOutOfRange { bounds, .. } => bounds.as_ref(),
            Self::SourceLocated { error, .. } | Self::PiecewiseApplication { error } => error.charim_index_bounds(),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct CharimIndexBounds {
    pub(crate) operation: &'static str,
    pub(crate) position: i64,
    pub(crate) length: usize,
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl From<String> for EvalError {
    fn from(message: String) -> Self {
        EvalError::Message(message)
    }
}

impl From<WorkCostFailure> for EvalError {
    fn from(failure: WorkCostFailure) -> Self {
        EvalError::WorkCost(failure)
    }
}

impl From<UnitError> for EvalError {
    fn from(err: UnitError) -> Self {
        match err {
            UnitError::DimensionMismatch { left, right } => EvalError::UnitMismatch { left, right, legacy_span: None },
            UnitError::DivisionByZero => EvalError::DivisionByZero,
            UnitError::Overflow => EvalError::UnitValueRange { too_small: false },
            UnitError::Underflow => EvalError::UnitValueRange { too_small: true },
        }
    }
}

impl From<ArithmeticFaultKind> for EvalError {
    fn from(kind: ArithmeticFaultKind) -> Self {
        Self::ArithmeticFault(kind)
    }
}

impl From<RuntimeError> for EvalError {
    fn from(err: RuntimeError) -> Self {
        match err {
            RuntimeError::TypeMismatch { expected } => Self::Message(format!("타입 오류: {expected}")),
            RuntimeError::NumberOutOfRange => Self::Message("E_NUMBER_RANGE: 숫자로가 읽을 수 있는 범위를 넘는 수입니다. 큰 소수는 따옴표 없이 수로 직접 적어 보세요.".to_string()),
            RuntimeError::IndexOutOfRange => Self::CharimIndexOutOfRange { original_span: None, bounds: None },
        }
    }
}

mod evaluation_context;

fn receive_stmt_matches_rank(
    rank: u8,
    kind: Option<&str>,
    binding: Option<&String>,
    condition: Option<&Expr>,
    event_kind: &str,
) -> bool {
    let kind_matches = match kind {
        Some(kind_name) => kind_name == event_kind,
        None => true,
    };
    if !kind_matches {
        return false;
    }
    match rank {
        0 => kind.is_some() && binding.is_some() && condition.is_some(),
        1 => kind.is_some() && binding.is_none() && condition.is_none(),
        2 => kind.is_none() && binding.is_some() && condition.is_some(),
        3 => kind.is_none() && binding.is_none() && condition.is_none(),
        _ => false,
    }
}

fn literal_to_value(lit: &Literal) -> Value {
    match lit {
        Literal::Int(n) => Value::Fixed64(Fixed64::from_i64(*n)),
        Literal::Fixed64(n) => Value::Fixed64(*n),
        Literal::ExactDecimal { value, .. } => Value::Rational(value.clone()),
        Literal::ExactInteger { value, .. } => make_integer_value(value.ratio().numer()),
        Literal::Binary64 { value, .. } => Value::Binary64(*value),
        Literal::String(s) => Value::String(s.clone()),
        Literal::Bytes(bytes) => Value::Bytes(bytes.clone()),
        Literal::Bool(b) => Value::Bool(*b),
        Literal::Atom(a) => Value::String(a.clone()),
        Literal::Regex(regex) => Value::Regex(regex.clone()),
        Literal::Resource(path) => Value::ResourceHandle(ResourceHandle::from_path(path)),
        Literal::None => Value::None,
    }
}

fn sealed_dataset_runtime_value(opened: &gate0_registry::OpenedSealedDataset) -> Value {
    let dataset = &opened.dataset;
    dataset_pack(vec![
        ("schema", Value::String(dataset.schema.clone())),
        ("artifact_id", Value::String(dataset.artifact_id.clone())),
        (
            "artifact_version",
            Value::String(dataset.artifact_version.clone()),
        ),
        (
            "content_sha256",
            Value::String(dataset.content_sha256.clone()),
        ),
        (
            "schema_sha256",
            Value::String(dataset.schema_sha256.clone()),
        ),
        (
            "payload_sha256",
            Value::String(opened.payload_sha256.clone()),
        ),
        (
            "asset_manifest_sha256",
            Value::String(opened.asset_manifest_sha256.clone()),
        ),
        (
            "envelope_asset_blake3",
            Value::String(opened.envelope_asset_blake3.clone()),
        ),
        (
            "envelope_sha256",
            Value::String(opened.envelope_sha256.clone()),
        ),
        (
            "recipe_sha256",
            opened
                .recipe_sha256
                .as_ref()
                .map(|value| Value::String(value.clone()))
                .unwrap_or(Value::None),
        ),
        (
            "derived_artifact_sha256",
            opened
                .derived_artifact_sha256
                .as_ref()
                .map(|value| Value::String(value.clone()))
                .unwrap_or(Value::None),
        ),
        ("source", dataset_source_runtime_value(&dataset.source)),
        (
            "열",
            Value::List(
                dataset
                    .ordered_columns
                    .iter()
                    .map(dataset_column_runtime_value)
                    .collect(),
            ),
        ),
        (
            "행",
            Value::List(
                dataset
                    .ordered_rows
                    .iter()
                    .map(|row| {
                        dataset_row_runtime_value(
                            row,
                            &dataset.ordered_columns,
                            &dataset.content_sha256,
                        )
                    })
                    .collect(),
            ),
        ),
    ])
}

fn dataset_source_runtime_value(source: &DatasetSource) -> Value {
    match source {
        DatasetSource::ProjectAuthored {
            project_revision_ref,
            source_ref,
            author_label,
        } => dataset_pack(vec![
            ("kind", Value::String("project_authored".to_string())),
            (
                "project_revision_ref",
                Value::String(project_revision_ref.clone()),
            ),
            ("source_ref", Value::String(source_ref.clone())),
            ("author_label", Value::String(author_label.clone())),
        ]),
        DatasetSource::ExternalSnapshot {
            provider,
            title,
            canonical_uri,
            published_or_version,
            retrieved_at,
            license_id,
            attribution,
        } => dataset_pack(vec![
            ("kind", Value::String("external_snapshot".to_string())),
            ("provider", Value::String(provider.clone())),
            ("title", Value::String(title.clone())),
            ("canonical_uri", Value::String(canonical_uri.clone())),
            (
                "published_or_version",
                Value::String(published_or_version.clone()),
            ),
            ("retrieved_at", Value::String(retrieved_at.clone())),
            ("license_id", Value::String(license_id.clone())),
            ("attribution", Value::String(attribution.clone())),
        ]),
    }
}

fn dataset_column_runtime_value(column: &DatasetColumn) -> Value {
    dataset_pack(vec![
        ("name", Value::String(column.name.clone())),
        (
            "dtype",
            Value::String(
                match column.dtype {
                    DatasetDtype::Integer => "integer",
                    DatasetDtype::Fixed64 => "fixed64",
                    DatasetDtype::String => "string",
                    DatasetDtype::Boolean => "boolean",
                }
                .to_string(),
            ),
        ),
        (
            "unit",
            column
                .unit
                .as_ref()
                .map(|unit| Value::String(unit.clone()))
                .unwrap_or(Value::None),
        ),
        (
            "source_locator",
            Value::String(column.source_locator.clone()),
        ),
    ])
}

fn dataset_row_runtime_value(
    row: &DatasetRow,
    columns: &[DatasetColumn],
    content_sha256: &str,
) -> Value {
    dataset_pack(vec![
        (
            "source_ordinal",
            Value::String(row.source_ordinal.to_string()),
        ),
        (
            "cells",
            Value::List(
                row.cells
                    .iter()
                    .zip(columns)
                    .map(|(cell, column)| {
                        dataset_cell_runtime_value(cell, column, content_sha256, row.source_ordinal)
                    })
                    .collect(),
            ),
        ),
    ])
}

fn dataset_cell_runtime_value(
    cell: &DatasetCell,
    column: &DatasetColumn,
    content_sha256: &str,
    row_source_ordinal: u64,
) -> Value {
    match cell {
        DatasetCell::Present { value } => dataset_pack(vec![
            ("status", Value::String("present".to_string())),
            (
                "value",
                dataset_scalar_runtime_value(value, column, content_sha256, row_source_ordinal),
            ),
        ]),
        DatasetCell::Gap => dataset_pack(vec![("status", Value::String("gap".to_string()))]),
        DatasetCell::Missing { reason } => dataset_pack(vec![
            ("status", Value::String("missing".to_string())),
            (
                "reason",
                Value::String(
                    match reason {
                        MissingReason::CalculationFailed => "#계산실패",
                        MissingReason::SourceUnavailable => "#원천없음",
                        MissingReason::RecordDamaged => "#기록손상",
                    }
                    .to_string(),
                ),
            ),
        ]),
        DatasetCell::Pruned => dataset_pack(vec![("status", Value::String("pruned".to_string()))]),
    }
}

fn dataset_scalar_runtime_value(
    value: &DatasetScalar,
    column: &DatasetColumn,
    content_sha256: &str,
    row_source_ordinal: u64,
) -> Value {
    let (kind, value) = match value {
        DatasetScalar::Integer { value } => ("integer", Value::String(value.to_string())),
        DatasetScalar::Fixed64 { value } => ("fixed64", Value::String(value.clone())),
        DatasetScalar::String { value } => ("string", Value::String(value.clone())),
        DatasetScalar::Boolean { value } => ("boolean", Value::Bool(*value)),
    };
    dataset_pack(vec![
        ("name", Value::String(column.name.clone())),
        ("kind", Value::String(kind.to_string())),
        ("value", value),
        (
            "unit",
            column
                .unit
                .as_ref()
                .map(|unit| Value::String(unit.clone()))
                .unwrap_or(Value::None),
        ),
        (
            "source_locator",
            Value::String(column.source_locator.clone()),
        ),
        ("content_sha256", Value::String(content_sha256.to_string())),
        (
            "row_source_ordinal",
            Value::String(row_source_ordinal.to_string()),
        ),
    ])
}

fn dataset_pack(fields: Vec<(&str, Value)>) -> Value {
    Value::Pack(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

fn build_regex(regex: &RegexLiteral) -> Result<regex::Regex, EvalError> {
    validate_regex_flags(&regex.flags)?;
    let mut builder = RegexBuilder::new(&regex.pattern);
    for ch in regex.flags.chars() {
        match ch {
            'i' => builder.case_insensitive(true),
            'm' => builder.multi_line(true),
            's' => builder.dot_matches_new_line(true),
            _ => {
                return Err(format!(
                    "E_REGEX_FLAGS_INVALID: 지원하지 않는 깃발 '{}'",
                    regex.flags
                )
                .into())
            }
        };
    }
    builder
        .build()
        .map_err(|e| format!("E_REGEX_PATTERN_INVALID: {}", e).into())
}

mod state_assertions;
mod source_snapshot_calls;
use state_assertions::*;

fn build_regex_full_match(regex: &RegexLiteral) -> Result<regex::Regex, EvalError> {
    validate_regex_flags(&regex.flags)?;
    let wrapped = format!(r"\A(?:{})\z", regex.pattern);
    let mut builder = RegexBuilder::new(&wrapped);
    for ch in regex.flags.chars() {
        match ch {
            'i' => builder.case_insensitive(true),
            'm' => builder.multi_line(true),
            's' => builder.dot_matches_new_line(true),
            _ => {
                return Err(format!(
                    "E_REGEX_FLAGS_INVALID: 지원하지 않는 깃발 '{}'",
                    regex.flags
                )
                .into())
            }
        };
    }
    builder
        .build()
        .map_err(|e| format!("E_REGEX_PATTERN_INVALID: {}", e).into())
}

fn validate_regex_flags(flags: &str) -> Result<(), EvalError> {
    let mut seen_i = false;
    let mut seen_m = false;
    let mut seen_s = false;
    for ch in flags.chars() {
        match ch {
            'i' if !seen_i => seen_i = true,
            'm' if !seen_m => seen_m = true,
            's' if !seen_s => seen_s = true,
            _ => {
                return Err(format!("E_REGEX_FLAGS_INVALID: 지원하지 않는 깃발 '{}'", flags).into())
            }
        }
    }
    Ok(())
}

fn regex_is_full_match(text: &str, regex: &RegexLiteral) -> Result<bool, EvalError> {
    let re = build_regex_full_match(regex)?;
    Ok(re.is_match(text))
}

fn regex_find_first(text: &str, regex: &RegexLiteral) -> Result<Option<String>, EvalError> {
    let re = build_regex(regex)?;
    Ok(re.find(text).map(|m| m.as_str().to_string()))
}

fn regex_capture_first(text: &str, regex: &RegexLiteral) -> Result<Vec<String>, EvalError> {
    let re = build_regex(regex)?;
    let Some(captures) = re.captures(text) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(captures.len());
    for idx in 0..captures.len() {
        if let Some(hit) = captures.get(idx) {
            out.push(hit.as_str().to_string());
        } else {
            out.push(String::new());
        }
    }
    Ok(out)
}

fn regex_named_capture_first(
    text: &str,
    regex: &RegexLiteral,
) -> Result<BTreeMap<String, MapEntry>, EvalError> {
    let re = build_regex(regex)?;
    let Some(captures) = re.captures(text) else {
        return Ok(BTreeMap::new());
    };
    let mut out = BTreeMap::new();
    for name in re.capture_names().flatten() {
        let key = Value::String(name.to_string());
        let value = Value::String(
            captures
                .name(name)
                .map(|item| item.as_str().to_string())
                .unwrap_or_default(),
        );
        out.insert(map_key_canon(&key), MapEntry { key, value });
    }
    Ok(out)
}

fn regex_replacement_ref_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn validate_regex_replacement(re: &regex::Regex, replacement: &str) -> Result<(), EvalError> {
    let names: BTreeSet<&str> = re.capture_names().flatten().collect();
    let chars: Vec<char> = replacement.chars().collect();
    let mut idx = 0usize;
    while idx < chars.len() {
        if chars[idx] != '$' {
            idx += 1;
            continue;
        }
        if idx + 1 >= chars.len() {
            return Err(
                "E_REGEX_REPLACEMENT_INVALID: 치환 참조가 '$'에서 끝났습니다"
                    .to_string()
                    .into(),
            );
        }
        let next = chars[idx + 1];
        if next == '$' {
            idx += 2;
            continue;
        }
        if next == '{' {
            let mut end = idx + 2;
            while end < chars.len() && chars[end] != '}' {
                end += 1;
            }
            if end >= chars.len() {
                return Err(
                    "E_REGEX_REPLACEMENT_INVALID: 치환 참조의 닫는 '}'가 없습니다"
                        .to_string()
                        .into(),
                );
            }
            let token: String = chars[idx + 2..end].iter().collect();
            if token.is_empty() {
                return Err(
                    "E_REGEX_REPLACEMENT_INVALID: 빈 치환 참조는 사용할 수 없습니다"
                        .to_string()
                        .into(),
                );
            }
            if token.chars().all(|ch| ch.is_ascii_digit()) {
                let capture_index = token.parse::<usize>().unwrap_or(usize::MAX);
                if capture_index >= re.captures_len() {
                    return Err(format!(
                        "E_REGEX_REPLACEMENT_INVALID: 알 수 없는 캡처 번호입니다: {}",
                        token
                    )
                    .into());
                }
            } else if !names.contains(token.as_str()) {
                return Err(format!(
                    "E_REGEX_REPLACEMENT_INVALID: 알 수 없는 이름 캡처입니다: {}",
                    token
                )
                .into());
            }
            idx = end + 1;
            continue;
        }
        if next.is_ascii_digit() {
            let mut end = idx + 1;
            while end < chars.len() && chars[end].is_ascii_digit() {
                end += 1;
            }
            let token: String = chars[idx + 1..end].iter().collect();
            let capture_index = token.parse::<usize>().unwrap_or(usize::MAX);
            if capture_index >= re.captures_len() {
                return Err(format!(
                    "E_REGEX_REPLACEMENT_INVALID: 알 수 없는 캡처 번호입니다: {}",
                    token
                )
                .into());
            }
            idx = end;
            continue;
        }
        if regex_replacement_ref_name_char(next) {
            let mut end = idx + 1;
            while end < chars.len() && regex_replacement_ref_name_char(chars[end]) {
                end += 1;
            }
            let token: String = chars[idx + 1..end].iter().collect();
            if !names.contains(token.as_str()) {
                return Err(format!(
                    "E_REGEX_REPLACEMENT_INVALID: 알 수 없는 이름 캡처입니다: {}",
                    token
                )
                .into());
            }
            idx = end;
            continue;
        }
        return Err(format!(
            "E_REGEX_REPLACEMENT_INVALID: 지원하지 않는 치환 참조 시작입니다: ${}",
            next
        )
        .into());
    }
    Ok(())
}

fn regex_replace_all(
    text: &str,
    regex: &RegexLiteral,
    replacement: &str,
) -> Result<String, EvalError> {
    let re = build_regex(regex)?;
    validate_regex_replacement(&re, replacement)?;
    Ok(re.replace_all(text, replacement).to_string())
}

fn lambda_param_names(param: &str) -> Vec<String> {
    let names: Vec<String> = param
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToString::to_string)
        .collect();
    if names.is_empty() {
        vec![param.trim().to_string()]
    } else {
        names
    }
}

fn regex_split(text: &str, regex: &RegexLiteral) -> Result<Vec<String>, EvalError> {
    let re = build_regex(regex)?;
    Ok(re.split(text).map(ToString::to_string).collect())
}

fn contains_unresolved_bogae_relation<'a>(
    value: &'a Value,
    meter: &mut WorkCostMeter,
) -> Result<bool, EvalError> {
    contains_unresolved_bogae_relation_for_builtin(value, meter, false)
}

fn contains_unresolved_bogae_relation_for_builtin<'a>(
    value: &'a Value,
    meter: &mut WorkCostMeter,
    ordered_scene_carrier: bool,
) -> Result<bool, EvalError> {
    // 원소 방문은 실패·조기 종료에서도 누적한다. 반복자 스택은 폭만큼의
    // 임시 목록이나 Rust 재귀 호출 없이 작성 순서대로 중첩 값을 방문한다.
    let mut stack: Vec<Box<dyn Iterator<Item = &'a Value> + 'a>> =
        vec![Box::new(std::iter::once(value))];
    while let Some(frame) = stack.last_mut() {
        let Some(value) = frame.next() else {
            stack.pop();
            continue;
        };
        meter.charge_element_visits(1)?;
        match value {
            Value::BogaeRelation(_) | Value::BogaeComposition(_) => return Ok(true),
            Value::Scene(_) | Value::SpaceScene(_) | Value::SceneElement(_) | Value::View(ddonirang_lang::runtime::ViewValue::Scene(_) | ddonirang_lang::runtime::ViewValue::SpaceScene(_)) =>
                if !ordered_scene_carrier { return Err("E_SCENE_OPERATION_UNSUPPORTED: 장면 값의 비교·열쇠 사용은 아직 지원하지 않습니다".to_string().into()); },
            Value::View(view) if matches!(view.without_time(), ddonirang_lang::runtime::ViewValue::Scene(_) | ddonirang_lang::runtime::ViewValue::SpaceScene(_)) =>
                if !ordered_scene_carrier { return Err("E_SCENE_OPERATION_UNSUPPORTED: 장면 값의 비교·열쇠 사용은 아직 지원하지 않습니다".to_string().into()); },
            Value::List(items) | Value::Tuple(items) => stack.push(Box::new(items.iter())),
            Value::Set(items) | Value::Pack(items) => stack.push(Box::new(items.values())),
            Value::Map(items) => stack.push(Box::new(items.values()
                .flat_map(|entry| [&entry.key, &entry.value]))),
            _ => {}
        }
    }
    Ok(false)
}

fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Rational(a), Value::Rational(b)) => a == b,
        (Value::Integer(a), Value::Integer(b)) => a == b,
        (Value::ExactNumber(a), Value::ExactNumber(b)) => a == b,
        (Value::Binary64(a), Value::Binary64(b)) => a.dim() == b.dim() && a.exact_ratio() == b.exact_ratio(),
        (Value::ExactUnit(a), Value::ExactUnit(b)) => a.compare(b).is_ok_and(|order| order.is_eq()),
        (Value::SumBranch {..},Value::SumBranch {..}) => left==right,
        (Value::Tuple(_),Value::Tuple(_)) => left == right,
        (Value::Tensor(a), Value::Tensor(b)) => a == b,
        (Value::Fixed64(a), Value::Fixed64(b)) => a.raw_i64() == b.raw_i64(),
        (Value::Fixed64(a), Value::Unit(b)) if b.is_dimensionless() => {
            a.raw_i64() == b.value.raw_i64()
        }
        (Value::Unit(a), Value::Fixed64(b)) if a.is_dimensionless() => {
            a.value.raw_i64() == b.raw_i64()
        }
        (Value::Unit(a), Value::Unit(b)) => {
            a.dim == b.dim && a.value.raw_i64() == b.value.raw_i64()
        }
        (Value::String(a), Value::String(b)) => a == b,
        (Value::RegisteredAtom(a), Value::RegisteredAtom(b)) => a.owner_registry_identity == b.owner_registry_identity && a.registered_atom_identity == b.registered_atom_identity,
        (Value::IdentityReference(a),Value::IdentityReference(b)) => a==b,
        (Value::NominalValueV1(a),Value::NominalValueV1(b)) => a==b,
        (Value::FrozenSubjectViewV1(a),Value::FrozenSubjectViewV1(b)) => a==b,
        (Value::SubjectHandleV1(a),Value::SubjectHandleV1(b)) => a==b,
        (Value::Bytes(a), Value::Bytes(b)) => a == b,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::ResourceHandle(a), Value::ResourceHandle(b)) => a == b,
        (Value::None, Value::None) => true,
        (Value::Pack(a), Value::Pack(b)) => a == b,
        (Value::Record { field_types: a, fields: av }, Value::Record { field_types: b, fields: bv }) => a == b && av == bv,
        (Value::Assertion(a), Value::Assertion(b)) => a.canon == b.canon,
        (Value::StateMachine(a), Value::StateMachine(b)) => a == b,
        (Value::Formula(a), Value::Formula(b)) => a == b,
        (Value::Template(a), Value::Template(b)) => a.raw == b.raw && a.tag == b.tag,
        (Value::Regex(a), Value::Regex(b)) => a == b,
        (Value::Lambda(a), Value::Lambda(b)) => a.id == b.id,
        (Value::View(a), Value::View(b)) => a == b,
        (Value::TimePolicy(a),Value::TimePolicy(b))=>a==b,
        (Value::ProgressionRange(a), Value::ProgressionRange(b)) => a == b,
        _ => false,
    }
}

fn value_rank(value: &Value) -> u8 {
    match value {
        Value::SourceReadRef(_) => 32,
        Value::FrozenSubjectViewV1(_) => 30,
        Value::SumBranch {..} => 27,
        Value::Tuple(_) => 26,
        Value::RegisteredAtom(_) => 24,
        Value::IdentityReference(_) => 25,
        Value::NominalValueV1(_) => 28,
        Value::SubjectHandleV1(_) => 29,
        Value::Bytes(_) => 23,
        Value::Record { .. } => 22,
        Value::Tensor(_) => 21,
        Value::None => 0,
        Value::Bool(_) => 1,
        Value::Fixed64(_) | Value::Unit(_) | Value::Rational(_) | Value::Integer(_) | Value::ExactUnit(_) | Value::Binary64(_) | Value::ExactNumber(_) => 2,
        Value::String(_) => 3,
        Value::ResourceHandle(_) => 4,
        Value::Formula(_) => 5,
        Value::Template(_) => 6,
        Value::Regex(_) => 7,
        Value::Assertion(_) => 8,
        Value::StateMachine(_) => 9,
        Value::Lambda(_) => 10,
        Value::View(_) => 15,
        Value::TimePolicy(_) => 20,
        Value::ProgressionRange(_) => 31,
        Value::SceneElement(_) => 18,
        Value::Scene(_) | Value::SpaceScene(_) => 19,
        Value::BogaeRelation(_) => 16,
        Value::BogaeComposition(_) => 17,
        Value::Pack(_) => {
            if numeric_pack_kind(value).is_some() {
                2
            } else {
                11
            }
        }
        Value::List(_) => 12,
        Value::Set(_) => 13,
        Value::Map(_) => 14,
    }
}

fn value_cmp(left: &Value, right: &Value) -> std::cmp::Ordering {
    let rank_left = value_rank(left);
    let rank_right = value_rank(right);
    if rank_left != rank_right {
        return rank_left.cmp(&rank_right);
    }
    match (left, right) {
        (Value::None, Value::None) => std::cmp::Ordering::Equal,
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        (Value::Fixed64(a), Value::Fixed64(b)) => a.raw_i64().cmp(&b.raw_i64()),
        (Value::Unit(a), Value::Unit(b)) => {
            if a.dim != b.dim {
                return a.dim.format().cmp(&b.dim.format());
            }
            a.value.raw_i64().cmp(&b.value.raw_i64())
        }
        (Value::Fixed64(a), Value::Unit(b)) if b.is_dimensionless() => {
            a.raw_i64().cmp(&b.value.raw_i64())
        }
        (Value::Unit(a), Value::Fixed64(b)) if a.is_dimensionless() => {
            a.value.raw_i64().cmp(&b.raw_i64())
        }
        (Value::String(a), Value::String(b)) => a.cmp(b),
        (Value::RegisteredAtom(a), Value::RegisteredAtom(b)) => (&a.owner_registry_identity, &a.registered_atom_identity).cmp(&(&b.owner_registry_identity, &b.registered_atom_identity)),
        (Value::IdentityReference(a),Value::IdentityReference(b)) => (&a.target_type_identity,&a.owner_space_identity,&a.target_identity,a.generation).cmp(&(&b.target_type_identity,&b.owner_space_identity,&b.target_identity,b.generation)),
        (Value::NominalValueV1(a),Value::NominalValueV1(b)) => a.canonical_body().cmp(b.canonical_body()),
        (Value::FrozenSubjectViewV1(a),Value::FrozenSubjectViewV1(b)) => a.canonical_body().cmp(b.canonical_body()),
        (Value::SubjectHandleV1(a),Value::SubjectHandleV1(b)) => (&a.name_type_identity,&a.world_identity,&a.subject_identity).cmp(&(&b.name_type_identity,&b.world_identity,&b.subject_identity)),
        (Value::Bytes(a), Value::Bytes(b)) => a.as_slice().cmp(b.as_slice()),
        (Value::ResourceHandle(a), Value::ResourceHandle(b)) => a.cmp(b),
        (Value::Formula(a), Value::Formula(b)) => a.raw.cmp(&b.raw),
        (Value::ProgressionRange(a), Value::ProgressionRange(b)) => a.cmp(b),
        (Value::Template(a), Value::Template(b)) => a.raw.cmp(&b.raw),
        (Value::Regex(a), Value::Regex(b)) => a
            .pattern
            .cmp(&b.pattern)
            .then_with(|| a.flags.cmp(&b.flags)),
        (Value::Assertion(a), Value::Assertion(b)) => a.canon.cmp(&b.canon),
        (Value::StateMachine(a), Value::StateMachine(b)) => {
            state_machine_canon(a).cmp(&state_machine_canon(b))
        }
        (Value::Lambda(a), Value::Lambda(b)) => a.id.cmp(&b.id),
        (Value::Record { .. }, Value::Record { .. }) => map_key_canon(left).cmp(&map_key_canon(right)),
        _ => value_canon(left).cmp(&value_canon(right)),
    }
}

mod numeric_analysis;
pub(crate) use numeric_analysis::degree_trig_coefficients;
use numeric_analysis::*;

mod numeric_values;
mod piecewise_calculation;
/// The 정확수 that a declaration would hold for this written number.
#[cfg_attr(not(feature = "wasm"), allow(dead_code))]
pub(crate) fn bind_param_exact_number(ratio: &num_rational::BigRational) -> Result<Value, String> {
    numeric_values::bind_declared_exact_number(
        numeric_values::make_rational_with_intent(ratio, ddonirang_core::saved_rational::ExactDisplayIntent::Neutral), &TypeRef::Named("정확수".into()))
        .map_err(|error| error.to_string())
}
use numeric_values::{make_integer_value, make_numeric_pack, numeric_pack_kind, numeric_pack_approx, value_to_fixed64_coerce, value_to_i64_strict, parse_bigint_text, factor_policy_summary_text, make_big_int_value, make_rational_value, make_factor_value, eval_exact_numeric_infix, eval_exact_numeric_compare_infix, is_exact_numeric_family_value, exact_numeric_from_value, exact_cmp, make_big_int_pack_from_bigint, make_rational_pack_from_big_rational};
#[cfg(test)]
use numeric_values::{swap_factor_pollard_max_iters_for_test, swap_factor_trial_fallback_limit_for_test};

mod relation_endpoints;
use relation_endpoints::{make_relation_pack, eval_endpoint_relation_list, eval_endpoint_relation_normalize, eval_endpoint_formula_relation_list, eval_endpoint_formula_relation_set, eval_endpoint_boundary_value_relation_list, eval_endpoint_boundary_value_injection, eval_endpoint_explicit_solve_with_meter, eval_endpoint_explicit_solve_range_violation_list_with_meter, eval_endpoint_explicit_solve_range_check_with_meter, eval_endpoint_solve_range_report_rows_with_meter, eval_endpoint_solve_range_report_with_meter, eval_endpoint_solve_range_text_report, eval_endpoint_explicit_solve_range_text_report_with_meter, eval_endpoint_solve_range_case_with_meter, eval_endpoint_solve_range_case_suite_with_meter, eval_endpoint_solve_range_case_suite_text, eval_endpoint_solve_range_case_suite_detail_text, eval_endpoint_solve_range_case_suite_run_detail_text_with_meter, eval_endpoint_solve_range_case_suite_summary, eval_endpoint_solve_range_case_suite_run_summary_with_meter, eval_endpoint_solve_range_case_suite_check, eval_endpoint_solve_range_case_suite_run_check_with_meter, endpoint_solve_range_case_suite_pack, endpoint_solve_range_case_suite_summary, endpoint_solve_range_case_suite_check, eval_endpoint_solve_result_value_list, eval_endpoint_solve_result_remap, endpoint_boundary_value_number, eval_endpoint_boundary_range_violation_list, eval_endpoint_boundary_range_check, expect_single_equation_relation, expect_equation_relations, relation_formula_text, eval_relation_solve_result_with_meter};
#[cfg(test)]
use relation_endpoints::{eval_endpoint_explicit_solve, eval_endpoint_explicit_solve_range_check, eval_endpoint_solve_range_report, eval_endpoint_solve_range_report_rows, eval_endpoint_explicit_solve_range_text_report, eval_endpoint_solve_range_case, eval_endpoint_solve_range_case_suite, eval_endpoint_solve_range_case_suite_run_detail_text, eval_relation_solve_result};

fn value_to_i64(value: &Value) -> Result<i64, EvalError> {
    match value {
        Value::Fixed64(n) => {
            if n.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(n.int_part())
        }
        Value::Unit(unit) if unit.is_dimensionless() => {
            if unit.value.frac_part() != 0 {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            Ok(unit.value.int_part())
        }
        Value::Pack(_) | Value::Integer(_) => {
            let Some(exact) = exact_numeric_from_value(value)? else {
                return Err("정수 값이 필요합니다".to_string().into());
            };
            if !exact.is_integer() {
                return Err("정수 값이 필요합니다".to_string().into());
            }
            let integer = exact.value.to_integer();
            integer
                .to_i64()
                .ok_or_else(|| EvalError::from("정수 값(i64 범위)이 필요합니다".to_string()))
        }
        _ => Err("정수 값이 필요합니다".to_string().into()),
    }
}

fn value_to_index(value: &Value) -> Result<usize, EvalError> {
    match value {
        Value::Fixed64(n) if n.frac_part() != 0 => Err("인덱스는 정수여야 합니다".to_string().into()),
        Value::Unit(unit) if unit.value.frac_part() != 0 => Err("인덱스는 정수여야 합니다".to_string().into()),
        Value::Fixed64(n) => {
            let idx = n.int_part();
            if idx < 0 {
                Err("인덱스는 0 이상이어야 합니다".to_string().into())
            } else {
                Ok(idx as usize)
            }
        }
        Value::Unit(unit) if unit.is_dimensionless() => {
            let idx = unit.value.int_part();
            if idx < 0 {
                Err("인덱스는 0 이상이어야 합니다".to_string().into())
            } else {
                Ok(idx as usize)
            }
        }
        _ => Err("인덱스는 정수여야 합니다".to_string().into()),
    }
}

fn value_to_tensor_index(value: &Value) -> Result<usize, EvalError> {
    // RD-388: never silently truncate a fractional or negative coordinate.
    let number = match value {
        Value::Fixed64(n) => *n,
        Value::Unit(n) if n.is_dimensionless() => n.value,
        _ => return Err("E_TENSOR_SELECTION: 축 번호는 0 이상의 정수여야 합니다".to_string().into()),
    };
    if number.raw_i64() < 0 || number.frac_part() != 0 {
        return Err("E_TENSOR_SELECTION: 축 번호는 0 이상의 정수여야 합니다".to_string().into());
    }
    usize::try_from(number.int_part()).map_err(|_| "E_TENSOR_SELECTION: 축 번호 초과".to_string().into())
}

const STREAM_V1_SCHEMA: &str = "ddn.stream.v1";
const STREAM_CAPACITY_MAX: usize = 1_000_000;
const STREAM_VALUE_LABEL: &str = "흐름(흐름.만들기 결과)";

#[derive(Clone)]
struct RuntimeStream {
    capacity: usize,
    head: usize,
    len: usize,
    buffer: Vec<Value>,
}

fn stream_map_lookup<'a>(entries: &'a BTreeMap<String, MapEntry>, key: &str) -> Option<&'a Value> {
    let key_canon = map_key_canon(&Value::String(key.to_string()));
    entries.get(&key_canon).map(|entry| &entry.value)
}

fn stream_parse_u64(value: &Value, field: &str) -> Result<u64, EvalError> {
    match value {
        Value::Fixed64(n) => {
            if n.frac_part() != 0 {
                return Err(format!("흐름.{}{particle} 정수여야 합니다", field, particle = ddonirang_lang::name_particle(&field, "는")).into());
            }
            let v = n.int_part();
            if v < 0 {
                return Err(format!("흐름.{}{particle} 0 이상이어야 합니다", field, particle = ddonirang_lang::name_particle(&field, "는")).into());
            }
            Ok(v as u64)
        }
        Value::Unit(unit) if unit.is_dimensionless() => {
            if unit.value.frac_part() != 0 {
                return Err(format!("흐름.{}{particle} 정수여야 합니다", field, particle = ddonirang_lang::name_particle(&field, "는")).into());
            }
            let v = unit.value.int_part();
            if v < 0 {
                return Err(format!("흐름.{}{particle} 0 이상이어야 합니다", field, particle = ddonirang_lang::name_particle(&field, "는")).into());
            }
            Ok(v as u64)
        }
        Value::Bool(v) => Ok(if *v { 1 } else { 0 }),
        Value::String(v) => v
            .parse::<u64>()
            .map_err(|_| format!("흐름.{}{particle} 정수 문자열이어야 합니다", field, particle = ddonirang_lang::name_particle(&field, "는")).into()),
        _ => Err(format!("흐름.{}{particle} 정수 값이어야 합니다", field, particle = ddonirang_lang::name_particle(&field, "는")).into()),
    }
}

fn stream_from_value(value: &Value) -> Result<RuntimeStream, EvalError> {
    let Value::Map(entries) = value else {
        return Err(format!("{} 인자가 필요합니다", STREAM_VALUE_LABEL).into());
    };
    let Some(Value::String(schema)) = stream_map_lookup(entries, "__schema") else {
        return Err(format!("{}에 __schema가 없습니다", STREAM_VALUE_LABEL).into());
    };
    if schema != STREAM_V1_SCHEMA {
        return Err(format!(
            "지원하지 않는 흐름 schema: {} (기대값: {})",
            schema, STREAM_V1_SCHEMA
        )
        .into());
    }
    let capacity_raw = match stream_map_lookup(entries, "capacity") {
        Some(value) => stream_parse_u64(value, "용량")?,
        None => 0,
    };
    let head_raw = match stream_map_lookup(entries, "head") {
        Some(value) => Some(stream_parse_u64(value, "머리")?),
        None => None,
    };
    let Some(Value::List(buffer_raw)) = stream_map_lookup(entries, "buffer") else {
        return Err(format!("{}에 buffer 차림이 없습니다", STREAM_VALUE_LABEL).into());
    };
    let len_raw = match stream_map_lookup(entries, "len") {
        Some(value) => stream_parse_u64(value, "길이")?,
        None => buffer_raw.len() as u64,
    };
    if capacity_raw == 0 {
        return Err("흐름 용량은 1 이상이어야 합니다".to_string().into());
    }
    if head_raw.is_some_and(|head| head >= capacity_raw) {
        return Err("흐름 머리는 0 이상이고 용량보다 작아야 합니다".to_string().into());
    }
    if len_raw > capacity_raw {
        return Err("흐름 길이는 용량을 넘을 수 없습니다".to_string().into());
    }
    let mut capacity_u64 = capacity_raw.max(buffer_raw.len() as u64);
    if capacity_u64 > STREAM_CAPACITY_MAX as u64 {
        return Err(format!(
            "흐름 용량이 너무 큽니다 (최대 {}): {}",
            STREAM_CAPACITY_MAX, capacity_u64
        )
        .into());
    }
    let capacity = capacity_u64 as usize;
    let mut buffer = buffer_raw.clone();
    if buffer.len() < capacity {
        buffer.resize(capacity, Value::None);
    } else if buffer.len() > capacity {
        buffer.truncate(capacity);
        capacity_u64 = capacity as u64;
    }
    let len = len_raw.min(capacity_u64) as usize;
    let head = if capacity == 0 {
        0
    } else {
        let default_head = len.saturating_sub(1) as u64;
        head_raw
            .unwrap_or(default_head)
            .min(capacity_u64.saturating_sub(1)) as usize
    };
    Ok(RuntimeStream {
        capacity,
        head,
        len,
        buffer,
    })
}

fn stream_to_value(stream: &RuntimeStream) -> Value {
    let mut entries = BTreeMap::new();
    let insert = |entries: &mut BTreeMap<String, MapEntry>, key: &str, value: Value| {
        let key_value = Value::String(key.to_string());
        entries.insert(
            map_key_canon(&key_value),
            MapEntry {
                key: key_value,
                value,
            },
        );
    };
    insert(
        &mut entries,
        "__schema",
        Value::String(STREAM_V1_SCHEMA.to_string()),
    );
    insert(
        &mut entries,
        "capacity",
        Value::Fixed64(Fixed64::from_i64(
            stream.capacity.min(i64::MAX as usize) as i64
        )),
    );
    insert(
        &mut entries,
        "head",
        Value::Fixed64(Fixed64::from_i64(stream.head.min(i64::MAX as usize) as i64)),
    );
    insert(
        &mut entries,
        "len",
        Value::Fixed64(Fixed64::from_i64(stream.len.min(i64::MAX as usize) as i64)),
    );
    insert(&mut entries, "buffer", Value::List(stream.buffer.clone()));
    Value::Map(entries)
}

fn stream_new(capacity: i64) -> Result<RuntimeStream, EvalError> {
    if capacity <= 0 {
        return Err("흐름 용량은 1 이상이어야 합니다".to_string().into());
    }
    // Compare before narrowing: usize has 32 bits on the web target.
    if capacity > STREAM_CAPACITY_MAX as i64 {
        return Err(format!(
            "흐름 용량이 너무 큽니다 (최대 {}): {}",
            STREAM_CAPACITY_MAX, capacity
        )
        .into());
    }
    let capacity = capacity as usize;
    Ok(RuntimeStream {
        capacity,
        head: 0,
        len: 0,
        buffer: vec![Value::None; capacity],
    })
}

fn stream_push(mut stream: RuntimeStream, value: Value) -> RuntimeStream {
    if stream.capacity == 0 {
        return stream;
    }
    let next_head = if stream.len == 0 {
        0
    } else {
        (stream.head + 1) % stream.capacity
    };
    if stream.buffer.len() < stream.capacity {
        stream.buffer.resize(stream.capacity, Value::None);
    }
    stream.buffer[next_head] = value;
    stream.head = next_head;
    stream.len = stream.len.saturating_add(1).min(stream.capacity);
    stream
}

fn stream_clear(mut stream: RuntimeStream) -> RuntimeStream {
    if stream.buffer.len() < stream.capacity {
        stream.buffer.resize(stream.capacity, Value::None);
    }
    for slot in &mut stream.buffer {
        *slot = Value::None;
    }
    stream.head = 0;
    stream.len = 0;
    stream
}

fn stream_oldest_to_newest(stream: &RuntimeStream) -> Vec<Value> {
    if stream.capacity == 0 || stream.len == 0 {
        return Vec::new();
    }
    let oldest = (stream.head + stream.capacity + 1 - stream.len) % stream.capacity;
    let mut out = Vec::with_capacity(stream.len);
    for offset in 0..stream.len {
        let idx = (oldest + offset) % stream.capacity;
        out.push(stream.buffer.get(idx).cloned().unwrap_or(Value::None));
    }
    out
}

mod value_bridge;
mod paused_view;
mod equation_saved_value;
pub(crate) use value_bridge::{value_to_string, value_to_display_text, formula_from_resource_value, formula_summary_parts, formula_display_string, resource_value_from_typed_value, resource_value_from_typed_value_with_output, value_from_resource_value};
use value_bridge::{format_value_text, format_value_leaf_text, state_machine_canon, resource_map_to_state_machine, runtime_value_contains_tuple, resource_value_from_value, public_observation_type, dataset_public_observation_scalar, canonical_dataset_observation_name, value_canon, render_template};

#[cfg(test)]
#[test]
fn rd694_saved_display_heap_jobs_preserve_existing_spellings() {
    let fields = BTreeMap::from([("a".into(),Value::Fixed64(Fixed64::from_ratio(1,3))),
        ("b".into(),Value::List(vec![Value::Bool(true),Value::String("한글".into())]))]);
    let cases = vec![Value::List(fields.values().cloned().collect()),Value::Pack(fields.clone()),
        Value::Record{field_types:BTreeMap::new(),fields},
        Value::Pack(BTreeMap::from([(RELATION_KIND_FIELD.into(),Value::String(RELATION_KIND_EQUATION.into())),
            (RELATION_LEFT_FIELD.into(),Value::List(vec![Value::Fixed64(Fixed64::ONE)])),
            (RELATION_RIGHT_FIELD.into(),Value::Bool(false))])),
        Value::Pack(BTreeMap::from([(RELATION_SOLVE_RESULT_KIND_FIELD.into(),Value::String(RELATION_SOLVE_RESULT_SUCCESS.into())),
            (RELATION_SOLVE_VAR_FIELD.into(),Value::String("x".into())),
            (RELATION_SOLVE_VALUE_FIELD.into(),Value::List(vec![Value::Fixed64(Fixed64::ONE)]))])),
        Value::Pack(BTreeMap::from([(RELATION_SOLVE_RESULT_KIND_FIELD.into(),Value::String(RELATION_SOLVE_RESULT_SUCCESS.into())),
            (RELATION_SOLVE_BINDINGS_FIELD.into(),Value::Pack(BTreeMap::from([("x".into(),Value::Bool(true))])))])),
        Value::Pack(BTreeMap::from([(RELATION_SOLVE_RESULT_KIND_FIELD.into(),Value::String(RELATION_SOLVE_RESULT_FAILURE.into()))]))];
    for value in cases {for display in [false,true] {
        assert_eq!(format_value_text(&value,display),format_value_leaf_text(&value,display));
    }}
}

#[cfg(test)]
#[test]
fn rd694_saved_conversion_and_automatic_cleanup_use_heap_traversal() {
    std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
        use ddonirang_core::platform::RecordFieldType as R;
        let mut key = ResourceValue::None;
        let mut kind = R::Named { name: "셈수".into() };
        let mut field = ResourceValue::Fixed64(Fixed64::ZERO);
        for _ in 0..20_000 {
            key = ResourceValue::List(vec![key]);
            field = ResourceValue::List(vec![field]);
            kind = R::Applied { name: "차림".into(), args: vec![kind] };
        }
        let saved = ResourceValue::Map(BTreeMap::from([("stored-index".into(), ResourceMapEntry {
            key, value: ResourceValue::Record {
                field_types: BTreeMap::from([("a".into(), kind)]),
                fields: BTreeMap::from([("a".into(), field)]),
            },
        })]));
        let restored = value_from_resource_value(&saved);
        let Value::Map(entries) = &restored else { panic!("map") };
        let entry = &entries["stored-index"];
        let admitted = ddonirang_lang::runtime::validate_record_value(&entry.value);
        let shown_key = value_to_display_text(&entry.key);
        let shown_field = value_to_display_text(&entry.value);
        assert_eq!(shown_key.matches("차림[").count(),20_000);
        assert_eq!(shown_field.matches("차림[").count(),20_000);
        assert!(shown_field.starts_with("(a: 차림["));
        let mut leaf = &entry.key;
        let mut depth = 0;
        while let Value::List(items) = leaf { depth += 1; leaf = &items[0]; }
        let none = matches!(leaf, Value::None);
        // Real restored runtime values must remain safe when project staging
        // copies them before saving again, including record type identities.
        let copied = restored.clone();
        let same_runtime = restored == copied;
        let serialized = resource_value_from_value(&copied);
        let identical = serialized.as_ref().is_ok_and(|value| value == &saved);
        drop(serialized);
        drop(copied);
        drop(restored);
        drop(saved);
        assert!(admitted.is_ok());
        assert_eq!(depth, 20_000);
        assert!(none);
        assert!(same_runtime);
        assert!(identical);
    }).unwrap().join().unwrap();
}

#[cfg(test)]
#[test]
fn rd694_failed_save_cleans_completed_siblings_and_pending_map_keys() {
    std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
        for map in [false, true] {
            let mut deep = Value::None;
            for _ in 0..20_000 { deep = Value::List(vec![deep]); }
            let value = if map {
                Value::Map(BTreeMap::from([("index".into(), MapEntry {
                    key: deep, value: Value::View(ddonirang_lang::runtime::ViewValue::ResultTable),
                })]))
            } else {
                Value::List(vec![deep, Value::View(ddonirang_lang::runtime::ViewValue::ResultTable)])
            };
            let rejected = resource_value_from_value(&value).err().map(|error| error.to_string());
            drop(value);
            assert_eq!(rejected.as_deref(), Some("보기값은 세계 자원에 대입할 수 없습니다"));
        }
        let value = Value::Map(BTreeMap::from([("index".into(), MapEntry {
            key: Value::View(ddonirang_lang::runtime::ViewValue::ResultTable),
            value: Value::TimePolicy(ddonirang_lang::runtime::BogaeTimePolicy::Common),
        })]));
        assert_eq!(resource_value_from_value(&value).err().map(|error| error.to_string()).as_deref(),
            Some("보기값은 세계 자원에 대입할 수 없습니다"));
    }).unwrap().join().unwrap();
}

#[cfg(test)]
#[test]
fn rd694_malformed_state_machine_does_not_clone_deep_rejected_members() {
    std::thread::Builder::new().stack_size(128 * 1024).spawn(|| {
        for field in ["states", "checks", "transitions"] {
            let mut entries = BTreeMap::new();
            for (name, value) in [
                ("__ddn_kind", ResourceValue::String(STATE_MACHINE_RESOURCE_KIND.into())),
                ("states", ResourceValue::List(vec![ResourceValue::String("ready".into())])),
                ("initial", ResourceValue::String("ready".into())),
                ("checks", ResourceValue::List(vec![])),
                ("transitions", ResourceValue::List(vec![])),
            ] {
                entries.insert(name.into(), ResourceMapEntry { key: ResourceValue::String(name.into()), value });
            }
            let valid = resource_map_to_state_machine(&entries).is_some();
            let mut deep = ResourceValue::None;
            for _ in 0..20_000 { deep = ResourceValue::List(vec![deep]); }
            entries.get_mut(field).unwrap().value = ResourceValue::List(vec![deep]);
            let rejected = resource_map_to_state_machine(&entries).is_none();
            let saved = ResourceValue::Map(entries);
            let restored = value_from_resource_value(&saved);
            let map = matches!(&restored, Value::Map(_));
            drop(restored);
            drop(saved);
            assert!(valid && rejected && map);
        }
    }).unwrap().join().unwrap();
}

#[cfg(test)]
#[test]
fn grid_standard_records_survive_committed_resource_roundtrip() {
    let nested = Value::Pack(BTreeMap::from([
        ("__종류".into(), Value::String(STD_FALLING_PIECE_KIND.into())),
        ("위치".into(), Value::List(vec![fixed_value(3), fixed_value(2)])),
    ]));
    let session = Value::Pack(BTreeMap::from([
        ("__종류".into(), Value::String(STD_GRID_GAME_SESSION_KIND.into())),
        ("낙하조각".into(), nested),
    ]));
    let restored = value_from_resource_value(&resource_value_from_value(&session).unwrap());
    assert_eq!(value_canon(&restored), value_canon(&session));
    assert!(matches!(restored, Value::Pack(_)));
    let ordinary = Value::Pack(BTreeMap::from([("__종류".into(), Value::String("unknown".into()))]));
    assert!(matches!(value_from_resource_value(&resource_value_from_value(&ordinary).unwrap()), Value::Map(_)));
    for (key, kind) in [("__종류", STD_GRID_KIND), ("__kind", STD_GRID_GAME_SESSION_KIND)] {
        let wrong = Value::Pack(BTreeMap::from([(key.into(), Value::String(kind.into()))]));
        assert!(matches!(value_from_resource_value(&resource_value_from_value(&wrong).unwrap()), Value::Map(_)));
    }
}

// F4: one selected builtin branch owns its scratch, not every authored call.
// Successful early-return arms stay outside this helper to preserve post-charge bypass.
#[inline(never)]
fn in_call_arm_frame<F>(arm: F) -> Result<Value, EvalError>
where
    F: FnOnce() -> Result<Value, EvalError>,
{
    arm()
}

mod builtin_calls;
mod data_text;
mod deterministic_random;
mod expression_execution;
pub(crate) mod role_evidence;
mod slice_source;
mod signal_execution;
mod bogae_projection;
/// The picture of one madi. The engine writes it, no source line does, so the
/// source gives it no kind; each entry of a drawn shape carries its own.
pub(crate) const BOGAE_DRAWLIST_RESOURCE: &str = "보개_그림판_목록";
mod statement_execution;
mod formula_values;
pub(crate) use formula_values::{closed_public_binary64_formula, formula_arithmetic, formula_exponents, FormulaArithmetic};
use formula_values::{
    ParsedFormula,
    FormulaTransformOptions,
    FormulaExpr,
    FormulaOp,
    parse_formula_value,
    analyze_formula_for_transform,
    format_formula_body,
    format_formula_expr,
    expect_formula_transform,
    expect_single_formula,
    expect_two_formulas,
    expect_int_strict,
    transform_formula_value,
    symbolic_formula_error,
    symbolic_formulas_equivalent,
    verify_symbolic_assertion,
    parse_symbolic_equivalence_assertion,
    parse_symbolic_relation_assertion,
    solve_bindings_from_hashmap,
    eval_symbolic_proof_tactic_with_meter,
    num_ln10,
    num_ln2,
    func,
    add,
    sub,
    mul,
    div,
    pow,
    is_zero,
    ensure_formula_ident,
    eval_formula_expr,
    eval_formula_func,
    eval_formula_pow,
};

fn is_truthy(value: &Value) -> Result<bool, EvalError> {
    match value {
        Value::Bool(b) => Ok(*b),
        _ => Err(EvalError::ConditionType),
    }
}

fn parse_bogae_shape_call(entry: &str) -> Option<BogaeShapeCall> {
    let raw = entry.trim().trim_end_matches('.').trim();
    if raw.is_empty() {
        return None;
    }
    let open = raw.find('(')?;
    let close = raw.rfind(')')?;
    if close <= open || !raw[close + 1..].trim().is_empty() {
        return None;
    }
    let name = raw[..open].trim();
    let kind = match name {
        "선" | "line" => BogaeShapeKind::Line,
        "원" | "circle" => BogaeShapeKind::Circle,
        "점" | "point" => BogaeShapeKind::Point,
        "사각형" | "rect" => BogaeShapeKind::Rect,
        "글" | "text" => BogaeShapeKind::Text,
        "꺾은선" | "polyline" => BogaeShapeKind::Polyline,
        "다각형" | "polygon" => BogaeShapeKind::Polygon,
        _ => return None,
    };

    let mut positional = Vec::new();
    let mut named = BTreeMap::new();
    for token in split_top_level_args(&raw[open + 1..close]) {
        if let Some((key, value)) = split_named_arg(&token) {
            let lower = key.to_lowercase();
            named.insert(key, value.clone());
            if !lower.is_empty() {
                named.insert(lower, value);
            }
        } else {
            positional.push(token);
        }
    }

    Some(BogaeShapeCall {
        kind,
        positional,
        named,
    })
}

fn bogae_pick_arg<'a>(shape: &'a BogaeShapeCall, keys: &[&str], idx: usize) -> Option<&'a str> {
    for key in keys {
        if let Some(value) = shape.named.get(*key) {
            return Some(value.as_str());
        }
        let lower = key.to_lowercase();
        if let Some(value) = shape.named.get(&lower) {
            return Some(value.as_str());
        }
    }
    if idx == usize::MAX {
        return None;
    }
    shape.positional.get(idx).map(|value| value.as_str())
}

fn split_top_level_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(active) = quote {
            if ch == active && (i == 0 || chars[i - 1] != '\\') {
                quote = None;
            }
            i += 1;
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                let token: String = chars[start..i].iter().collect();
                let trimmed = token.trim();
                if !trimmed.is_empty() {
                    out.push(trimmed.to_string());
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let token: String = chars[start..].iter().collect();
    let trimmed = token.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    out
}

fn split_named_arg(token: &str) -> Option<(String, String)> {
    let chars: Vec<char> = token.chars().collect();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for (i, ch) in chars.iter().enumerate() {
        if let Some(active) = quote {
            if *ch == active && (i == 0 || chars[i - 1] != '\\') {
                quote = None;
            }
            continue;
        }
        match *ch {
            '"' | '\'' => quote = Some(*ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => {
                let key: String = chars[..i].iter().collect();
                let value: String = chars[i + 1..].iter().collect();
                let key = key.trim().to_string();
                let value = value.trim().to_string();
                if key.is_empty() || value.is_empty() {
                    return None;
                }
                return Some((key, value));
            }
            _ => {}
        }
    }
    None
}

fn strip_wrapping_quotes(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.len() < 2 {
        return None;
    }
    if (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
    {
        return Some(trimmed[1..trimmed.len() - 1].to_string());
    }
    None
}

fn bogae_point_value(x: Value, y: Value) -> Value {
    let mut map = BTreeMap::new();
    let x_key = Value::String("x".to_string());
    map.insert(
        map_key_canon(&x_key),
        MapEntry {
            key: x_key,
            value: x,
        },
    );
    let y_key = Value::String("y".to_string());
    map.insert(
        map_key_canon(&y_key),
        MapEntry {
            key: y_key,
            value: y,
        },
    );
    Value::Map(map)
}

fn bogae_points_from_positional(
    shape: &BogaeShapeCall,
    locals: &mut ValueBindings,
    ctx: &mut EvalContext<'_>,
) -> Option<Value> {
    if shape.positional.len() < 4 || shape.positional.len() % 2 != 0 {
        return None;
    }
    let mut points = Vec::new();
    let mut idx = 0usize;
    while idx + 1 < shape.positional.len() {
        let x = ctx.parse_bogae_value_token(locals, &shape.positional[idx])?;
        let y = ctx.parse_bogae_value_token(locals, &shape.positional[idx + 1])?;
        points.push(bogae_point_value(x, y));
        idx += 2;
    }
    Some(Value::List(points))
}

fn bogae_read_arg(
    ctx: &mut EvalContext<'_>,
    locals: &mut ValueBindings,
    shape: &BogaeShapeCall,
    keys: &[&str],
    idx: usize,
    default: Value,
) -> Value {
    bogae_pick_arg(shape, keys, idx)
        .and_then(|text| ctx.parse_bogae_value_token(locals, text))
        .unwrap_or(default)
}

fn runtime_error(err: RuntimeError) -> EvalError {
    err.into()
}

fn type_mismatch_error(pin: &str, expected: &str, actual: &str) -> EvalError {
    EvalError::TypeMismatch {
        pin: pin.to_string(),
        expected: expected.to_string(),
        actual: actual.to_string(),
        original_span: None,
    }
}




#[cfg(test)]
mod tests;


/// Read-only role for the existing eval_infix fallback: no exact-family operand,
/// dimensionless scalar conversion, then checked_unit_add/sub -> Fixed64 checked.
/// This accessor neither evaluates an expression nor asserts its success.
pub(crate) fn coordinate_numeric_contract(expr:&ddonirang_lang::Expr,
    kinds:&std::collections::BTreeMap<ddonirang_lang::NodeId,ddonirang_lang::TypeRef>)
    ->Option<ddonirang_symbolic::typed_math::NumericRole> {
    let ddonirang_lang::ExprKind::Infix{left,op,right}=&expr.kind else {return None};
    // Rational/BigInteger/Factor select the earlier exact-family branch;
    // approximate/unit/unknown operands must not fall back to this contract.
    let integer=ddonirang_lang::TypeRef::Named("바른수".into());
    if [expr.id,left.id,right.id].iter().any(|id|kinds.get(id)!=Some(&integer)) {return None}
    match op.as_str() {
        "+"=>Some(ddonirang_symbolic::typed_math::NumericRole::CheckedDimensionlessIntegerAdd),
        "-"=>Some(ddonirang_symbolic::typed_math::NumericRole::CheckedDimensionlessIntegerSubtract),
        _=>None,
    }
}
